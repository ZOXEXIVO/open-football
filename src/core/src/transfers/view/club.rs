//! What the market can read off a club without deciding anything.

use crate::club::academy::ClubAcademy;
use crate::club::player::transfer::PreContractAgreement;
use crate::transfers::deal::negotiation::TransferNegotiation;
use crate::transfers::deal::offer::{ArrivalTerm, TransferClause};
use crate::transfers::gate::fit::SquadRegistrationLimits;
use crate::transfers::market::{PoolArrival, PreContractSources};
use crate::transfers::pipeline::TransferRequest;
use crate::transfers::scouting::config::ScoutingConfig;
use crate::transfers::view::player::PlayerView;
use crate::{Club, Country, Player, PlayerClubContract, ReputationLevel, StaffPosition, TeamType};
use chrono::NaiveDate;

#[derive(Clone, Copy, Default)]
struct RegistrationUse {
    places: i32,
    foreigners: i32,
    payroll: i64,
}

impl RegistrationUse {
    fn add(&mut self, load: Self, sign: i32) {
        self.places += sign * load.places;
        self.foreigners += sign * load.foreigners;
        self.payroll += i64::from(sign) * load.payroll;
    }
}

/// Registration and annual pay must fit on every day of the new commitment.
struct RegistrationCalendar {
    term: ArrivalTerm,
    opening: RegistrationUse,
    changes: Vec<(NaiveDate, RegistrationUse, i32)>,
}

impl RegistrationCalendar {
    fn book(&mut self, term: ArrivalTerm, place: bool, foreign: bool, wage: u32) {
        if !self.term.overlaps(term) {
            return;
        }
        let usage = RegistrationUse {
            places: i32::from(place),
            foreigners: i32::from(foreign),
            payroll: i64::from(wage),
        };
        if term.start <= self.term.start {
            self.opening.add(usage, 1);
        } else {
            self.changes.push((term.start, usage, 1));
        }
        if let Some(end) = term.end
            && self.term.end.is_none_or(|until| end < until)
        {
            self.changes.push((end, usage, -1));
        }
    }

    fn peak(mut self) -> RegistrationUse {
        // Release before addition on the same day: contracts ending today are no longer occupied.
        self.changes
            .sort_unstable_by_key(|(day, _, sign)| (*day, *sign));
        let mut used = self.opening;
        let mut peak = used;
        for (_, change, sign) in self.changes {
            used.add(change, sign);
            peak.places = peak.places.max(used.places);
            peak.foreigners = peak.foreigners.max(used.foreigners);
            peak.payroll = peak.payroll.max(used.payroll);
        }
        peak
    }
}

/// The parent's payroll during a loan and the main-team registration it owes on return.
#[derive(Clone, Copy, Debug)]
pub(crate) struct LoanRegistration {
    pub player: u32,
    passport: u32,
    end: NaiveDate,
    returns: bool,
    sold: Option<NaiveDate>,
    pub retained_wage: u32,
    pub pending_raise: u32,
    full_wage: u32,
}

impl LoanRegistration {
    pub(crate) fn new(player: &Player, loan: &PlayerClubContract) -> Self {
        let salary = player.contract.as_ref().map_or(0, |c| c.salary);
        Self {
            player: player.id,
            passport: player.country_id,
            end: loan.expiration,
            returns: !loan.loan_future_fee_obligation,
            sold: player.future_purchase.map(|p| p.arrival),
            retained_wage: player.owner_wage(),
            pending_raise: player.mailbox.pending_raise(salary),
            full_wage: salary,
        }
    }

    fn book(self, calendar: &mut RegistrationCalendar, home: u32, senior: bool) {
        calendar.book(
            ArrivalTerm {
                start: NaiveDate::MIN,
                end: Some(self.end),
            },
            false,
            false,
            self.retained_wage,
        );
        if self.returns && self.sold.is_none_or(|d| d > self.end) {
            calendar.book(
                ArrivalTerm {
                    start: self.end,
                    end: self.sold,
                },
                senior,
                self.passport != home,
                self.full_wage,
            );
        }
    }
}

/// Remaining fee, wage and registration authority for one borrowing period.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ArrivalRoom {
    home: u32,
    places: Option<i32>,
    foreign_places: Option<i32>,
    upfront: Option<f64>,
    wage: Option<f64>,
}

impl ArrivalRoom {
    /// Loans register immediately outside the ordinary squad and passport
    /// lists. The borrower still pays its share of the fee and wages.
    pub(crate) fn for_loan(mut self) -> Self {
        self.places = None;
        self.foreign_places = None;
        self
    }

    pub(crate) fn read(country: &Country, club: &Club, except: u32, term: ArrivalTerm) -> Self {
        Self::for_team(country, club, except, term, None)
    }

    pub(crate) fn for_team(
        country: &Country,
        club: &Club,
        except: u32,
        term: ArrivalTerm,
        youth: Option<u32>,
    ) -> Self {
        Self::with_loans(
            country,
            club,
            except,
            term,
            ClubView::loans(country, club.id),
            youth,
        )
    }

    pub(crate) fn with_loans(
        country: &Country,
        club: &Club,
        except: u32,
        term: ArrivalTerm,
        loans: impl Iterator<Item = LoanRegistration>,
        youth: Option<u32>,
    ) -> Self {
        Self::with_pending(country, club, except, term, loans, youth, &[])
    }

    pub(crate) fn wage_limit(&self) -> Option<u32> {
        self.wage.map(|room| room.floor() as u32)
    }

    /// The country pass has not published today's accepted offers yet.
    /// Book their exact terms in the same calendar as older commitments.
    pub(crate) fn with_pending(
        country: &Country,
        club: &Club,
        except: u32,
        term: ArrivalTerm,
        loans: impl Iterator<Item = LoanRegistration>,
        youth: Option<u32>,
        pending: &[PoolArrival],
    ) -> Self {
        let mut calendar = RegistrationCalendar {
            term,
            opening: RegistrationUse::default(),
            changes: Vec::new(),
        };
        let immediate = ArrivalTerm {
            start: NaiveDate::MIN,
            end: None,
        };
        let main_team = club.teams.main().map(|team| team.id);
        for team in club.teams.iter() {
            let main = Some(team.id) == main_team;
            for player in team.players.iter() {
                let stay = ArrivalTerm {
                    end: player.committed_departure(),
                    ..immediate
                };
                calendar.book(
                    stay,
                    Some(team.id) == youth.or(main_team),
                    main && !player.is_on_loan() && player.country_id != country.id,
                    player.roster_wage(),
                );
            }
        }
        for loan in loans {
            loan.book(&mut calendar, country.id, youth.is_none());
        }
        let mut fees = 0.0;
        for pool in country
            .transfer_market
            .incoming_from_pool(club.id, except)
            .chain(pending)
        {
            fees += pool.upfront;
            calendar.book(
                pool.term,
                pool.youth_team == youth,
                pool.nationality != 0 && pool.nationality != country.id,
                pool.annual_wage,
            );
        }
        for (player, agreement) in ClubView::incoming_pre_contracts(country, club.id, except) {
            let joining = player
                .contract
                .as_ref()
                .map_or(agreement.agreed_on, |c| c.expiration);
            calendar.book(
                ArrivalTerm::permanent(joining, agreement.contract_years),
                agreement.youth_team() == youth,
                player.country_id != 0 && player.country_id != country.id,
                agreement.annual_wage,
            );
        }
        for talk in country.transfer_market.incoming_for(club.id, except) {
            fees += Self::unreserved_fee(talk);
            let stay =
                ArrivalTerm::offer(&talk.current_offer, talk.is_loan, talk.registration_start());
            if !term.overlaps(stay) {
                continue;
            }
            let passport = talk.target_nationality.or_else(|| {
                PlayerView::find_player_in_country(country, talk.player_id).map(|p| p.country_id)
            });
            calendar.book(
                stay,
                talk.current_offer.youth_team() == youth,
                !talk.is_loan && passport.is_some_and(|id| id != 0 && id != country.id),
                Self::talk_wage(talk),
            );
        }
        let peak = calendar.peak();
        let cap = ClubView::squad_capacity(club, youth);
        // The league's foreign quota applies to the senior registration list;
        // a named youth place is not part of it.
        let foreign_places = if youth.is_some() {
            None
        } else {
            country
                .regulations
                .foreign_player_limit
                .map(|limit| i32::from(limit) - peak.foreigners)
        };
        let wages = club
            .board
            .season_targets
            .as_ref()
            .map(|t| t.adjusted_wage_budget() as f64)
            .or_else(|| club.finance.wage_budget.as_ref().map(|b| b.amount));
        Self {
            home: country.id,
            places: Some(cap as i32 - peak.places),
            foreign_places,
            upfront: club
                .finance
                .transfer_budget
                .as_ref()
                .map(|b| (b.amount - fees).max(0.0)),
            wage: wages.map(|limit| limit - peak.payroll as f64),
        }
    }

    /// The current occupant is sold and re-registered on loan in the same transaction.
    pub(crate) fn retains(&self, player: &Player, borrower_wage: u32) -> bool {
        self.wage
            .is_none_or(|room| room + f64::from(player.roster_wage()) >= f64::from(borrower_wage))
    }

    fn unreserved_fee(talk: &TransferNegotiation) -> f64 {
        if talk.registration_fee.is_some() {
            return 0.0;
        }
        let signing = if talk.selling_club_id == 0 && !talk.is_loan {
            talk.current_offer
                .personal_terms
                .as_ref()
                .map_or(0.0, |terms| terms.signing_costs())
        } else {
            0.0
        };
        signing
            + TransferClause::upfront_after_installments(
                talk.current_offer.base_fee.amount,
                talk.is_loan || talk.selling_country_id.is_some(),
                &talk.current_offer.clauses,
            )
    }

    fn talk_wage(talk: &TransferNegotiation) -> u32 {
        if talk.is_loan {
            talk.current_offer
                .personal_terms
                .as_ref()
                .and_then(|terms| terms.borrower_wage)
        } else {
            talk.current_offer
                .resolved_annual_wage()
                .or(talk.offered_salary)
        }
        .unwrap_or(0)
    }

    pub(crate) fn admits(&self, passport: u32, fee: f64, wage: u32) -> bool {
        self.obstacle(passport, fee, wage).is_none()
    }

    pub(crate) fn obstacle(&self, passport: u32, fee: f64, wage: u32) -> Option<ArrivalObstacle> {
        if self.places.is_some_and(|left| left <= 0) {
            Some(ArrivalObstacle::Squad)
        } else if passport != 0
            && passport != self.home
            && self.foreign_places.is_some_and(|n| n <= 0)
        {
            Some(ArrivalObstacle::Foreign)
        } else if self
            .upfront
            .is_some_and(|room| fee.is_nan() || room.is_nan() || fee > room)
        {
            Some(ArrivalObstacle::Fee)
        } else if !self.funds_wage(wage) {
            Some(ArrivalObstacle::Wage)
        } else {
            None
        }
    }

    fn funds_wage(&self, wage: u32) -> bool {
        wage == 0 || self.wage.is_none_or(|room| f64::from(wage) <= room)
    }
}

pub(crate) enum ArrivalObstacle {
    Squad,
    Foreign,
    Fee,
    Wage,
}

/// Read-only questions the market asks about a club.
///
/// The market layer reads the world constantly — squad size, capacity, who
/// is registered where — and every one of those reads used to live wherever
/// the first caller happened to need it. `can_accept_player` in particular
/// sat in `country::result::transfers::types`, which made `transfers` import
/// `country::result` and closed a module cycle: the country pass calls the
/// pipeline, and the pipeline reached back into the country pass for one
/// predicate.
///
/// Nothing here decides anything. A view answers a question about the world
/// as it stands; the thresholds and the gates live in
/// [`crate::transfers::gate`].
pub struct ClubView;

impl ClubView {
    /// Squad cap for a club whose board has set no season targets.
    const DEFAULT_MAX_SQUAD: usize = 50;

    /// Whether the club has room on its main-team roster for one more
    /// player.
    ///
    /// The cap is the board's own `max_squad_size` season target, defaulting
    /// to [`Self::DEFAULT_MAX_SQUAD`]. Only the MAIN team counts — youth and
    /// reserve rosters are separate registrations — and the main team is
    /// resolved by type rather than by `teams[0]`, because the collection
    /// does not guarantee the main side is first and counting a B squad
    /// against the first-team cap gates the wrong roster.
    ///
    /// Read by every door into a squad: the free-agent matcher, the
    /// emergency fill, the pre-contract stage, the negotiation opener and
    /// the transfer executor, so a club that is full stops fielding
    /// approaches rather than discovering the problem at execution.
    pub fn can_accept_player(club: &Club) -> bool {
        club.finance.registration_embargo.is_none() && Self::registration_places(club) > 0
    }

    pub(crate) fn youth_registration(
        club: &Club,
        id: u32,
        birth: NaiveDate,
        date: NaiveDate,
    ) -> Option<usize> {
        club.teams.iter().position(|team| {
            team.id == id
                && matches!(team.team_type, TeamType::U18 | TeamType::U19)
                && team.team_type.accepts_development_age(birth, date)
        })
    }

    pub(crate) fn can_accept_for(club: &Club, youth: Option<u32>) -> bool {
        if club.finance.registration_embargo.is_some() {
            return false;
        }
        youth.map_or_else(
            || Self::can_accept_player(club),
            |id| {
                club.teams
                    .iter()
                    .find(|t| t.id == id)
                    .is_some_and(|team| team.players.len() < Self::squad_capacity(club, youth))
            },
        )
    }

    fn squad_capacity(club: &Club, youth: Option<u32>) -> usize {
        if let Some(id) = youth {
            return club
                .teams
                .iter()
                .find(|t| t.id == id && matches!(t.team_type, TeamType::U18 | TeamType::U19))
                .map_or(0, |_| ClubAcademy::SOFT_MAX_YOUTH_SIZE);
        }
        club.board
            .season_targets
            .as_ref()
            .map_or(Self::DEFAULT_MAX_SQUAD, |t| t.max_squad_size as usize)
    }

    pub(crate) fn requested_team(club: &Club, request: Option<u32>) -> Option<u32> {
        let id = request?;
        club.transfer_plan
            .transfer_requests
            .iter()
            .find(|r| r.id == id)
            .and_then(TransferRequest::youth_team)
    }

    /// The market processes free signings before the day's physical loan returns.
    pub(crate) fn awaits_loan_departure(
        country: &Country,
        agreement: &PreContractAgreement,
        player: &Player,
        date: NaiveDate,
    ) -> bool {
        if agreement.to_country_id != country.id {
            return false;
        }
        let Some(buyer) = country.clubs.iter().find(|c| c.id == agreement.to_club_id) else {
            return false;
        };
        let Some(team) = buyer.teams.main() else {
            return false;
        };
        let senior = agreement.youth_team().is_none();
        let full = senior && !Self::can_accept_player(buyer);
        let quota = SquadRegistrationLimits::new(country.id, &country.regulations)
            .count(buyer)
            .would_block(player.country_id);
        team.players.iter().any(|p| {
            p.contract_loan
                .as_ref()
                .is_some_and(|loan| loan.loan_from_club_id.is_some())
                && p.committed_departure().is_some_and(|end| end <= date)
                && (full
                    || (quota && p.country_id != country.id)
                    || (senior
                        && p.position().position_group() == player.position().position_group()))
        })
    }

    pub(crate) fn registration_places(club: &Club) -> usize {
        let max_squad = Self::squad_capacity(club, None);
        let main_squad = club.teams.main().map(|t| t.players.len()).unwrap_or(0);
        max_squad.saturating_sub(main_squad)
    }

    #[cfg(test)]
    pub(crate) fn can_reserve_arrival(
        country: &Country,
        buyer: u32,
        player: u32,
        passport: Option<u32>,
        upfront: f64,
    ) -> bool {
        Self::can_reserve_arrival_during(
            country,
            buyer,
            player,
            passport,
            upfront,
            ArrivalTerm {
                start: NaiveDate::MIN,
                end: None,
            },
        )
    }

    pub(crate) fn can_fund_loan(
        country: &Country,
        buyer: u32,
        player: u32,
        upfront: f64,
        wage: u32,
        term: ArrivalTerm,
    ) -> bool {
        country.club(buyer).is_some_and(|club| {
            ArrivalRoom::read(country, club, player, term)
                .for_loan()
                .admits(0, upfront, wage)
        })
    }

    #[cfg(test)]
    pub(crate) fn can_reserve_arrival_during(
        country: &Country,
        buyer: u32,
        player: u32,
        passport: Option<u32>,
        upfront: f64,
        term: ArrivalTerm,
    ) -> bool {
        Self::can_reserve_offer_during(country, buyer, player, passport, upfront, 0, term, None)
    }

    pub(crate) fn can_reserve_offer_during(
        country: &Country,
        buyer: u32,
        player: u32,
        passport: Option<u32>,
        upfront: f64,
        wage: u32,
        term: ArrivalTerm,
        youth: Option<u32>,
    ) -> bool {
        let Some(club) = country.clubs.iter().find(|c| c.id == buyer) else {
            return false;
        };
        let passport = passport
            .or_else(|| PlayerView::find_player_in_country(country, player).map(|p| p.country_id))
            .unwrap_or(0);
        ArrivalRoom::for_team(country, club, player, term, youth).admits(passport, upfront, wage)
    }

    pub(crate) fn available_upfront(country: &Country, buyer: u32, except: u32) -> Option<f64> {
        let budget = country
            .clubs
            .iter()
            .find(|c| c.id == buyer)?
            .finance
            .transfer_budget
            .as_ref()?
            .amount;
        let committed: f64 = country
            .transfer_market
            .incoming_for(buyer, except)
            .map(ArrivalRoom::unreserved_fee)
            .sum();
        Some((budget - committed).max(0.0))
    }

    pub(crate) fn loans(
        country: &Country,
        owner: u32,
    ) -> impl Iterator<Item = LoanRegistration> + '_ {
        let market = &country.transfer_market;
        // The world snapshot includes foreign borrowers. During settlement, overlay
        // registrations opened, returned or bought out since that snapshot.
        let changes = market.loan_changes.get(&owner);
        let indexed = market
            .development
            .iter()
            .flat_map(move |m| m.loans_at(owner));
        let domestic = if market.development.is_none() {
            country.clubs.as_slice()
        } else {
            &[]
        };
        let local = domestic
            .iter()
            .flat_map(|c| c.teams.iter())
            .flat_map(|t| t.players.iter())
            .filter_map(move |player| {
                let loan = player.contract_loan.as_ref()?;
                (loan.loan_from_club_id == Some(owner)).then(|| LoanRegistration::new(player, loan))
            });
        let unchanged = indexed
            .chain(local)
            .filter(move |l| changes.is_none_or(|c| !c.contains_key(&l.player)));
        let updated = changes
            .into_iter()
            .flat_map(|c| c.values().flatten().copied());
        unchanged.chain(updated)
    }

    /// Annual wages already spoken for by arrivals still awaiting registration.
    pub(crate) fn incoming_payroll(country: &Country, buyer: u32, except: u32) -> f64 {
        let talks = country
            .transfer_market
            .incoming_for(buyer, except)
            .map(ArrivalRoom::talk_wage);
        let precontracts = Self::incoming_pre_contracts(country, buyer, except)
            .map(|(_, terms)| terms.annual_wage);
        let pool = country
            .transfer_market
            .incoming_from_pool(buyer, except)
            .map(|row| row.annual_wage);
        talks.chain(precontracts).chain(pool).map(f64::from).sum()
    }

    #[cfg(test)]
    pub(crate) fn can_reserve_wage(country: &Country, buyer: u32, player: u32, wage: u32) -> bool {
        Self::can_reserve_wage_during(
            country,
            buyer,
            player,
            wage,
            ArrivalTerm {
                start: NaiveDate::MIN,
                end: None,
            },
        )
    }

    pub(crate) fn can_reserve_wage_during(
        country: &Country,
        buyer: u32,
        player: u32,
        wage: u32,
        term: ArrivalTerm,
    ) -> bool {
        wage == 0
            || country
                .clubs
                .iter()
                .find(|club| club.id == buyer)
                .is_some_and(|club| ArrivalRoom::read(country, club, player, term).funds_wage(wage))
    }

    pub(crate) fn incoming_pre_contracts(
        country: &Country,
        buyer: u32,
        except_player: u32,
    ) -> impl Iterator<Item = (&Player, &PreContractAgreement)> {
        let sources = country
            .transfer_market
            .pre_contract_sources
            .get_or_init(|| {
                let mut indexed = PreContractSources::default();
                for club in &country.clubs {
                    for player in club.teams.iter().flat_map(|team| team.players.iter()) {
                        if let Some(agreement) = player.pending_pre_contract() {
                            indexed
                                .entry(agreement.to_club_id)
                                .or_default()
                                .push((club.id, player.id));
                        }
                    }
                }
                indexed
            });
        sources
            .get(&buyer)
            .into_iter()
            .flatten()
            .filter_map(move |&(seller, id)| {
                if id == except_player {
                    return None;
                }
                let source = country.clubs.iter().find(|club| club.id == seller)?;
                let player = PlayerView::find_player_in_club(source, id)?;
                let agreement = player.pending_pre_contract()?;
                (agreement.to_country_id == country.id && agreement.to_club_id == buyer)
                    .then_some((player, agreement))
            })
    }

    pub(crate) fn club_world_reputation(club: &Club) -> i16 {
        club.teams
            .iter()
            .find(|t| matches!(t.team_type, TeamType::Main))
            .map(|t| t.reputation.world as i16)
            .unwrap_or(0)
    }

    /// Best `judging_player_data` across the club's scouting staff.
    /// Drives how aggressively the data department narrows the scout pool.
    /// Defaults from `ScoutingConfig::data_prefilter::default_data_skill`
    /// when the club has no scouts at all.
    pub(crate) fn club_data_analysis_skill(club: &Club) -> u8 {
        let default_skill = ScoutingConfig::default().data_prefilter.default_data_skill;
        club.teams
            .iter()
            .flat_map(|t| t.staffs.iter())
            .filter(|s| {
                s.contract
                    .as_ref()
                    .map(
                        |c| matches!(c.position, StaffPosition::Scout | StaffPosition::ChiefScout,),
                    )
                    .unwrap_or(false)
            })
            .map(|s| s.staff_attributes.data_analysis.judging_player_data)
            .max()
            .unwrap_or(default_skill)
    }

    pub(crate) fn get_scout_skills(club: &Club, scout_id: u32) -> (u8, u8) {
        for team in &club.teams.teams {
            if let Some(staff) = team.staffs.find(scout_id) {
                return (
                    staff.staff_attributes.knowledge.judging_player_ability,
                    staff.staff_attributes.knowledge.judging_player_potential,
                );
            }
        }
        // Pointer is stale (staff was removed mid-tick or assignment was
        // never tied to a real scout). Use the configured "missing staff"
        // defaults rather than panic — quality silently downgrades.
        let cfg = ScoutingConfig::default();
        (
            cfg.observation.default_judging_when_staff_missing,
            cfg.observation.default_judging_when_staff_missing,
        )
    }

    pub(crate) fn get_club_reputation(country: &Country, club_id: u32) -> f32 {
        country
            .clubs
            .iter()
            .find(|c| c.id == club_id)
            .and_then(|c| {
                c.first_team().map(|team| {
                    c.board
                        .project
                        .appeal(team.reputation.attractiveness_factor())
                })
            })
            .unwrap_or(0.3)
    }

    pub(crate) fn get_club_reputation_level(country: &Country, club_id: u32) -> ReputationLevel {
        country
            .clubs
            .iter()
            .find(|c| c.id == club_id)
            .and_then(|c| c.first_team())
            .map(|t| t.reputation.level())
            .unwrap_or(ReputationLevel::Amateur)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::club::board::SeasonTargets;
    use crate::shared::{Currency, CurrencyValue};
    use crate::transfers::deal::offer::PersonalTermsOffer;
    use crate::transfers::deal::offer::TransferOffer;
    use crate::transfers::tests::kit::{TestClub, TestCountry, TestDate, TestPlayer, TestTeam};
    use chrono::Duration;

    #[test]
    fn a_named_youth_place_sits_outside_the_senior_foreign_quota() {
        let date = TestDate::today();
        let club = TestClub::new(2)
            .teams(vec![
                TestTeam::new(20)
                    .club_id(2)
                    .team_type(TeamType::Main)
                    .build(),
                TestTeam::new(22)
                    .club_id(2)
                    .team_type(TeamType::U19)
                    .build(),
            ])
            .build();
        let mut country = TestCountry::new(1).clubs(vec![club]).build();
        country.regulations.foreign_player_limit = Some(0);
        let term = ArrivalTerm {
            start: date,
            end: None,
        };
        let club = &country.clubs[0];
        assert!(!ArrivalRoom::read(&country, club, 99, term).admits(9, 0.0, 0));
        assert!(
            ArrivalRoom::for_team(&country, club, 99, term, Some(22)).admits(9, 0.0, 0),
            "a foreign prospect's youth registration is not a senior foreign slot"
        );
    }

    #[test]
    fn loan_and_precontract_use_the_same_place_and_payroll_on_successive_days() {
        let date = TestDate::today();
        let arrival = date + Duration::days(30);
        let end = date + Duration::days(90);
        let mut future = TestPlayer::new(11).country_id(9).build();
        future.contract = Some(PlayerClubContract::new(10_000, arrival));
        future.stage_pre_contract(
            PreContractAgreement {
                mandate: None,
                signing_reason: None,
                request_id: None,
                pitch: None,
                pitch_eligible: None,
                playing_time: None,
                to_club_id: 2,
                to_country_id: 1,
                annual_wage: 10_000,
                contract_years: 2,
                promised_status: None,
                agreed_on: date,
            },
            date,
        );
        let origin = TestClub::new(1).players(vec![future]).build();
        let mut buyer = TestClub::new(2).build();
        buyer.board.season_targets = Some(SeasonTargets {
            max_squad_size: 2,
            wage_budget: 20_000,
            ..Default::default()
        });
        let mut world = TestCountry::new(1).clubs(vec![origin, buyer]).build();
        world.regulations.foreign_player_limit = Some(2);
        // The other foreign player is on a temporary deal on the same payroll.
        for (loan_end, can_fit) in [(arrival, true), (arrival + Duration::days(1), false)] {
            let mut offer = TransferOffer::new(CurrencyValue::new(0.0, Currency::Usd), 2, date);
            offer.personal_terms = Some(PersonalTermsOffer {
                loan_end: Some(loan_end),
                borrower_wage: Some(10_000),
                ..Default::default()
            });
            let mut talk = TransferNegotiation::new(1, 12, 0, 3, 2, offer, date, 0.4, 0.4, 25, 0.5);
            talk.is_loan = true;
            talk.target_nationality = Some(9);
            world.transfer_market.negotiations.insert(1, talk);
            let term = ArrivalTerm {
                start: date,
                end: Some(end),
            };
            assert_eq!(
                ClubView::can_reserve_arrival_during(&world, 2, 33, Some(9), 0.0, term),
                can_fit
            );
            assert_eq!(
                ClubView::can_reserve_wage_during(&world, 2, 33, 10_000, term),
                can_fit
            );
        }
    }

    #[test]
    fn returning_loans_book_the_parent_shirt_passport_and_wages_across_borders() {
        use crate::transfers::squad::development::DevelopmentMarket;
        use std::sync::Arc;

        let date = TestDate::today();
        let end = date + Duration::days(20);
        for foreign_borrower in [false, true] {
            let mut player = TestPlayer::new(11).country_id(9).build();
            player.contract = Some(PlayerClubContract::new(100_000, end + Duration::days(365)));
            player.contract_loan = Some(PlayerClubContract::new_loan(40_000, end, 1, 10, 2));
            let borrower = TestClub::new(2).players(vec![player]).build();
            let mut owner = TestClub::new(1).build();
            owner.board.season_targets = Some(SeasonTargets {
                max_squad_size: 2,
                wage_budget: 120_000,
                ..Default::default()
            });
            let mut home = TestCountry::new(1).clubs(vec![owner]).build();
            home.regulations.foreign_player_limit = Some(1);
            if foreign_borrower {
                let away = TestCountry::new(2).clubs(vec![borrower]).build();
                home.transfer_market.development =
                    Some(Arc::new(DevelopmentMarket::countries([&home, &away], date)));
            } else {
                home.clubs.push(borrower);
            }
            let before = ArrivalRoom::read(
                &home,
                &home.clubs[0],
                12,
                ArrivalTerm {
                    start: date,
                    end: Some(end),
                },
            );
            assert!(before.admits(9, 0.0, 60_000));
            assert!(!before.admits(9, 0.0, 60_001));
            let overlapping = ArrivalTerm {
                start: date,
                end: end.succ_opt(),
            };
            let during = ArrivalRoom::read(&home, &home.clubs[0], 12, overlapping);
            assert!(during.admits(1, 0.0, 20_000));
            assert!(!during.admits(1, 0.0, 20_001));
            assert!(!during.admits(9, 0.0, 1));
            home.clubs[0]
                .board
                .season_targets
                .as_mut()
                .unwrap()
                .max_squad_size = 1;
            assert!(!ArrivalRoom::read(&home, &home.clubs[0], 12, overlapping).admits(1, 0.0, 0));
        }
    }

    #[test]
    fn an_overdrawn_fee_reservation_leaves_a_zero_fee_with_funded_wages_available() {
        let date = TestDate::today();
        let mut buyer = TestClub::new(2).build();
        buyer.finance.transfer_budget = Some(CurrencyValue::new(100.0, Currency::Usd));
        buyer.finance.wage_budget = Some(CurrencyValue::new(10_000.0, Currency::Usd));
        let mut country = TestCountry::new(1).clubs(vec![buyer]).build();
        let first = TransferOffer::new(CurrencyValue::new(101.0, Currency::Usd), 2, date);
        let talk = TransferNegotiation::new(1, 11, 0, 3, 2, first, date, 0.4, 0.4, 25, 0.5);
        country.transfer_market.negotiations.insert(1, talk);
        assert_eq!(ClubView::available_upfront(&country, 2, 22), Some(0.0));
        assert_eq!(ClubView::available_upfront(&country, 2, 11), Some(100.0));
        assert!(ClubView::can_reserve_arrival(&country, 2, 22, Some(1), 0.0));
        assert!(!ClubView::can_reserve_arrival(
            &country,
            2,
            22,
            Some(1),
            1.0
        ));
        assert!(ClubView::can_reserve_wage(&country, 2, 22, 10_000));
        assert!(!ClubView::can_reserve_wage(&country, 2, 22, 10_001));
    }
}
