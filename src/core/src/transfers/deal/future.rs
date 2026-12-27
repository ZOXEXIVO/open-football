//! A paid transfer for delivery after an existing loan. The negotiation
//! owns the offer throughout. Signing freezes it and replaces the 45-day
//! negotiation clock with the agreed registration interval.
mod approach;
mod recruitment;
mod retention;

use super::TransferClause;
use super::offer::ArrivalTerm;
use super::{NegotiationPhase, NegotiationStatus, TransferNegotiation};
use crate::club::player::model::registration::LoanSpellId;
use crate::transfers::gate::TransferPlausibilityReason;
use crate::transfers::view::club::ClubView;
use crate::transfers::view::player::LoanMarket;
use crate::{Country, SimulatorData};
use chrono::NaiveDate;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PurchaseId {
    pub country: u32,
    pub negotiation: u32,
    pub spell: LoanSpellId,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PurchaseCommitment {
    pub id: PurchaseId,
    pub buyer: u32,
    pub arrival: NaiveDate,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PurchaseEnd {
    OptionExercised,
    PriorCommitment,
    LoanChanged,
    OwnerLostRights,
    Retired,
    Deadline,
    RegistrationRefused,
    OtherOffer,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PurchaseState {
    Negotiating,
    Cleared,
    Conditional,
    Agreed,
    Waiting {
        returned: NaiveDate,
        registration: u32,
    },
    Completed(NaiveDate),
    Cancelled(NaiveDate, PurchaseEnd),
}

impl PurchaseState {
    pub fn pending(self) -> bool {
        matches!(
            self,
            Self::Agreed | Self::Conditional | Self::Waiting { .. }
        )
    }
    pub fn terminal(self) -> bool {
        matches!(self, Self::Completed(_) | Self::Cancelled(..))
    }
}

#[derive(Clone, Debug)]
pub struct LoanPurchase {
    pub id: PurchaseId,
    pub seller_country: u32,
    pub borrower_country: u32,
    pub earliest: NaiveDate,
    pub deadline: NaiveDate,
    pub prior_option: Option<u32>,
    pub asking: f64,
    pub speaker: Option<u32>,
    pub signed: Option<NaiveDate>,
    pub state: PurchaseState,
    pub preference: Option<f32>,
    pub parent_opening: Option<f32>,
    pub borrower_shortfall: f32,
    pub injured: bool,
}

impl LoanPurchase {
    pub(crate) fn propose(
        talk: &TransferNegotiation,
        country: &Country,
        loan: &LoanMarket,
        start: NaiveDate,
    ) -> Result<Self, TransferPlausibilityReason> {
        use TransferPlausibilityReason as Reason;
        let owner = loan.authority.as_ref().ok_or(Reason::MissingSeller)?;
        if owner.club != talk.selling_club_id
            || loan.spell.owner != Some(owner.club)
            || talk.is_loan
            || loan.spell.player != talk.player_id
            || talk.created_date != loan.date
        {
            return Err(Reason::MissingSeller);
        }
        let buyer = talk.buying_club_id;
        if buyer == owner.club {
            return Err(Reason::OwnRegistration);
        }
        if loan.obligation
            || loan.committed
            || (buyer == loan.spell.borrower && loan.option_price.is_some())
        {
            return Err(Reason::ExistingCommitment);
        }
        if owner.protected
            && !owner
                .valuation
                .is_some_and(|v| v.qualifies(loan.spell, talk.current_offer.base_fee.amount))
        {
            return Err(Reason::ProtectedByOwner);
        }
        let (earliest, deadline) = loan.delivery(country, start.max(talk.created_date))?;
        let speaker = country
            .club(buyer)
            .and_then(|club| club.teams.main())
            .map(|team| team.staffs.head_coach().id)
            .filter(|id| *id != 0);
        Ok(Self {
            id: PurchaseId {
                country: country.id,
                negotiation: talk.id,
                spell: loan.spell,
            },
            seller_country: owner.country,
            borrower_country: loan.country,
            earliest,
            deadline,
            prior_option: loan.option_price,
            asking: owner.price,
            speaker,
            signed: None,
            state: PurchaseState::Negotiating,
            preference: None,
            parent_opening: loan.parent_opening,
            borrower_shortfall: if buyer == loan.spell.borrower {
                loan.borrower_shortfall
            } else {
                0.0
            },
            injured: loan.injured,
        })
    }

    pub(crate) fn close(&mut self, date: NaiveDate, reason: PurchaseEnd) -> bool {
        if self.state.terminal() {
            return false;
        }
        self.state = PurchaseState::Cancelled(date, reason);
        true
    }

    pub fn due(&self, date: NaiveDate) -> bool {
        self.state.pending() && (self.earliest..=self.deadline).contains(&date)
    }
}

impl TransferNegotiation {
    pub fn delivery_pending(&self) -> bool {
        self.after_loan
            .as_deref()
            .is_some_and(|p| p.state.pending())
    }
    pub(crate) fn registration_start(&self) -> NaiveDate {
        self.after_loan
            .as_deref()
            .map_or(self.current_offer.offered_date, |p| p.earliest)
    }
    pub(crate) fn shirt_term(&self) -> ArrivalTerm {
        if self.after_loan.is_some() {
            ArrivalTerm::offer(&self.current_offer, false, self.registration_start())
        } else {
            ArrivalTerm::playing_time(&self.current_offer, self.is_loan)
        }
    }
    pub(crate) fn sign_after_loan(&mut self, date: NaiveDate) -> bool {
        let Some(p) = self.after_loan.as_deref_mut() else {
            return false;
        };
        if !self.status.is_active()
            || !matches!(self.phase, NegotiationPhase::MedicalAndFinalization { .. })
            || p.state != PurchaseState::Cleared
            || p.preference.is_none()
            || self.seller_agreement.is_none()
            || date >= self.expiry_date
            || self
                .current_offer
                .resolved_annual_wage()
                .is_none_or(|w| w == 0)
            || self
                .current_offer
                .resolved_contract_years()
                .is_none_or(|y| y == 0)
            || self.current_offer.base_fee.amount <= 0.0
            || date > p.deadline
        {
            return false;
        }
        p.state = if p.prior_option.is_some() {
            PurchaseState::Conditional
        } else {
            PurchaseState::Agreed
        };
        p.signed = Some(date);
        self.accept();
        true
    }
    pub(crate) fn cancel_purchase(&mut self, date: NaiveDate, reason: PurchaseEnd) -> bool {
        if self
            .after_loan
            .as_deref_mut()
            .is_some_and(|p| p.close(date, reason))
        {
            self.status = NegotiationStatus::Rejected;
            return true;
        }
        false
    }
}

impl TransferNegotiation {
    pub(crate) fn funded_at_delivery(&self, country: &Country) -> bool {
        let term = self.shirt_term();
        let offer = &self.current_offer;
        let upfront = TransferClause::upfront_after_installments(
            offer.base_fee.amount,
            self.selling_country_id.is_some(),
            &offer.clauses,
        );
        let funded = ClubView::can_reserve_offer_during(
            country,
            self.buying_club_id,
            self.player_id,
            self.target_nationality,
            upfront,
            offer.resolved_annual_wage().unwrap_or(0),
            term,
            offer.youth_team(),
        );
        if !funded {
            return false;
        }
        let Some(role) = offer
            .personal_terms
            .as_ref()
            .and_then(|t| t.playing_time.as_ref())
        else {
            return true;
        };
        let reserved: f32 = country
            .transfer_market
            .incoming_for(self.buying_club_id, self.player_id)
            .filter(|t| term.overlaps(t.shirt_term()))
            .filter_map(|t| {
                t.current_offer
                    .personal_terms
                    .as_ref()?
                    .playing_time
                    .as_ref()
            })
            .filter(|r| r.position == role.position && r.position_slot == role.position_slot)
            .map(|r| r.share)
            .sum();
        reserved + role.share <= 1.001
    }
}

impl SimulatorData {
    pub fn post_loan_negotiations(
        &self,
        player: u32,
    ) -> impl Iterator<Item = (&TransferNegotiation, &LoanPurchase)> {
        self.continents
            .iter()
            .flat_map(|area| &area.countries)
            .flat_map(|country| country.transfer_market.negotiations.values())
            .filter(move |talk| talk.player_id == player)
            .filter_map(|talk| Some((talk, talk.after_loan.as_deref()?)))
    }
}
