use super::{DeferredTransfer, MarketWorld, Registration, TransferExecutor};
use crate::Club;
use crate::club::finance::ClubFinances;
use crate::shared::{Currency, CurrencyValue};
use crate::transfers::deal::offer::{ArrivalTerm, PersonalTermsOffer, PromisedSquadStatus};
use crate::transfers::deal::pitch::PitchClaim;
use crate::transfers::deal::retention::LoanBack;
use crate::transfers::view::club::ArrivalRoom;
use crate::transfers::{CompletedTransfer, TransferMarket, TransferType, TransferWindowManager};
use chrono::NaiveDate;

/// Only these clubs and the two markets can change during the paired registration.
struct RegistrationJournal {
    parties: Vec<(u32, Club)>,
    markets: Vec<(u32, TransferMarket)>,
    beneficiaries: Vec<(u32, ClubFinances)>,
}

impl RegistrationJournal {
    fn open<W: MarketWorld>(
        world: &mut W,
        t: &DeferredTransfer,
        recipients: &[u32],
    ) -> Option<Self> {
        let mut parties = Vec::new();
        let mut markets = Vec::new();
        for (country_id, club_id) in [
            (t.selling_country_id, t.selling_club_id),
            (t.buying_country_id, t.buying_club_id),
        ] {
            let country = world.country(country_id)?;
            parties.push((
                country_id,
                country.clubs.iter().find(|c| c.id == club_id)?.clone(),
            ));
            if !markets.iter().any(|(id, _)| *id == country_id) {
                markets.push((country_id, country.transfer_market.clone()));
            }
        }
        let beneficiaries = recipients
            .iter()
            .filter(|id| **id != t.selling_club_id && **id != t.buying_club_id)
            .filter_map(|&id| world.club_mut(id).map(|club| (id, club.finance.clone())))
            .collect();
        Some(Self {
            parties,
            markets,
            beneficiaries,
        })
    }

    fn restore<W: MarketWorld>(self, world: &mut W) {
        for (country, saved) in self.parties {
            if let Some(club) = world
                .country_mut(country)
                .and_then(|c| c.clubs.iter_mut().find(|club| club.id == saved.id))
            {
                *club = saved;
            }
        }
        for (id, market) in self.markets {
            if let Some(country) = world.country_mut(id) {
                country.transfer_market = market;
            }
        }
        for (id, finance) in self.beneficiaries {
            if let Some(club) = world.club_mut(id) {
                club.finance = finance;
            }
        }
    }
}

impl TransferExecutor {
    pub(super) fn register_loan_back<W: MarketWorld>(
        world: &mut W,
        sale: &DeferredTransfer,
        back: &LoanBack,
        day: NaiveDate,
    ) -> bool {
        let Some((loan, mut history, recipients)) = Self::loan_back_terms(world, sale, back, day)
        else {
            return false;
        };
        let Some(journal) = RegistrationJournal::open(world, sale, &recipients) else {
            return false;
        };
        if !Self::complete_permanent(world, Registration::loan_back(sale), day)
            || !Self::loan(world, Registration::loan_back(&loan), day)
        {
            journal.restore(world);
            return false;
        }
        if let Some(country) = world.country_mut(back.country) {
            history.loan_registration = country.player(history.player_id).map(|p| p.registration);
            country.transfer_market.transfer_history.push(history);
        }
        true
    }

    fn loan_back_terms<W: MarketWorld>(
        world: &W,
        sale: &DeferredTransfer,
        back: &LoanBack,
        day: NaiveDate,
    ) -> Option<(DeferredTransfer, CompletedTransfer, Vec<u32>)> {
        let seller_country = world.country(sale.selling_country_id)?;
        let owner_country = world.country(sale.buying_country_id)?;
        let seller = seller_country
            .clubs
            .iter()
            .find(|c| c.id == sale.selling_club_id)?;
        let team = seller.teams.main()?;
        let player = team.players.find(sale.player_id)?;
        let owner = owner_country
            .clubs
            .iter()
            .find(|c| c.id == sale.buying_club_id)?;
        let term = ArrivalTerm {
            start: day,
            end: Some(back.until),
        };
        let purchase = sale.personal_terms.as_ref()?;
        let available_share = LoanBack::available_share(seller_country, seller, player, day);
        // Only the permanent purchase needs a registration window.
        let calendar =
            TransferWindowManager::for_country(owner_country.id, &owner_country.code, day);
        if !calendar.is_window_open(owner_country.id, day)
            || back.agreed_on.is_none_or(|agreed| agreed > day)
            || day >= back.until
            || back.country != seller_country.id
            || back.borrower != seller.id
            || player.is_on_loan()
            || sale.buying_club_id == sale.selling_club_id
            || owner.teams.main().is_none()
            || !ArrivalRoom::read(seller_country, seller, player.id, term)
                .retains(player, back.borrower_wage)
            || available_share + 0.05 < back.role.share
            || back.role.share < 0.50
            || purchase.pitch.is_some_and(|p| {
                matches!(p.claim, PitchClaim::Start { .. }) || p.coaching.is_some()
            })
            || matches!(
                purchase.squad_status_promise,
                Some(PromisedSquadStatus::FirstTeamRegular | PromisedSquadStatus::KeyPlayer)
            )
        {
            return None;
        }
        let mut loan = DeferredTransfer::unnegotiated(
            player.id,
            owner_country.id,
            owner.id,
            seller_country.id,
            seller.id,
            0.0,
            back.league_level,
            None,
        );
        loan.is_loan = true;
        loan.personal_terms = Some(PersonalTermsOffer {
            loan_end: Some(back.until),
            playing_time: Some(back.role.clone()),
            squad_status_promise: PromisedSquadStatus::of_status(&back.role.status),
            borrower_wage: Some(back.borrower_wage),
            home_share: purchase.home_share,
            ..Default::default()
        });
        let history = CompletedTransfer::new(
            player.id,
            player.full_name.to_string(),
            owner.id,
            owner.teams.main()?.id,
            owner.name.clone(),
            seller.id,
            seller.name.clone(),
            day,
            CurrencyValue::new(0.0, Currency::Usd),
            TransferType::Loan(back.until),
        )
        .with_origin_country(owner_country.id);
        let recipients = player
            .sell_on_obligations
            .iter()
            .map(|o| o.beneficiary_club_id)
            .collect();
        Some((loan, history, recipients))
    }
}
