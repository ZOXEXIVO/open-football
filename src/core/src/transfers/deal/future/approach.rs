use super::retention::Retention;
use super::{LoanPurchase, TransferNegotiation, TransferPlausibilityReason as Reason};
use crate::Country;
use crate::club::staff::coach::projection::ArrivalCandidate;
use crate::transfers::MarketMap;
use crate::transfers::deal::{PromisedSquadStatus, TransferOffer, TransferReason};
use crate::transfers::gate::build::Suitor;
use crate::transfers::gate::{
    Appraisal, MoveTerms, PlayerStanceBuilder, PursuitAction, TransferMovePlausibility,
};
use crate::transfers::market::TransferWindowManager;
use crate::transfers::pipeline::PlayerSummary;
use chrono::NaiveDate;

impl LoanPurchase {
    pub(crate) fn appraise(&mut self, appraisal: &mut Appraisal, share: f32) {
        let home = self
            .parent_opening
            .map_or(0.0, |opening| (opening - share).max(0.0));
        let trust = self.borrower_shortfall * share;
        // One comparison against promises the player has actually received.
        let adjustment = 1.5 * home + 0.9 * trust;
        appraisal.role -= adjustment;
        appraisal.utility -= adjustment;
        self.preference = Some(appraisal.utility + appraisal.disposition);
    }
}

impl Country {
    pub(crate) fn bid_after_loan(
        &mut self,
        target: &PlayerSummary,
        mut offer: TransferOffer,
        retention: Option<Retention>,
        reason: TransferReason,
        map: &MarketMap,
        date: NaiveDate,
    ) -> Result<u32, Reason> {
        let loan = target.loan.as_deref().ok_or(Reason::MissingSeller)?;
        let owner = target.authority().ok_or(Reason::MissingSeller)?;
        let buyer = offer.offering_club_id;
        let club = self.club(buyer).ok_or(Reason::RegistrationUnavailable)?;
        let window = TransferWindowManager::for_country(self.id, &self.code, date);
        if !window.is_agreement_window_open(self.id, date)
            || loan.spell.expires <= date
            || offer.offered_date != date
        {
            return Err(Reason::RegistrationUnavailable);
        }
        let market = &self.transfer_market;
        if market.has_active_negotiation_for(target.player_id, buyer)
            || market
                .negotiations
                .values()
                .any(|n| n.player_id == target.player_id && n.delivery_pending())
        {
            return Err(Reason::ExistingCommitment);
        }
        let id = market.next_negotiation_id;
        let suitor = Suitor::of(self, club, date);
        let mut terms = MoveTerms::purchase(!owner.listed).when_available(target);
        terms.fee = Some(offer.base_fee.amount);
        let assessment = TransferMovePlausibility::read(&suitor, target, terms, map);
        if !assessment.reaches(PursuitAction::Negotiate.needs()) {
            return Err(assessment
                .blocking_reason
                .unwrap_or(Reason::NoSportingUpside));
        }
        let (start, _) = loan.delivery(self, date)?;
        let (role, ceiling) = match retention {
            Some(review) => (review.role, review.limit),
            None => (
                suitor
                    .post_loan_role(target, start)
                    .filter(|r| r.share > 0.0)
                    .ok_or(Reason::NoSportingUpside)?,
                suitor.spend(),
            ),
        };
        let proposed = offer.personal_terms.get_or_insert_with(Default::default);
        let wage = *proposed
            .annual_wage
            .get_or_insert_with(|| target.asking_wage.max(f64::from(target.salary)).ceil() as u32);
        if wage == 0 || !suitor.can_hold(target, f64::from(wage)) {
            return Err(Reason::UnaffordableWages);
        }
        proposed
            .contract_years
            .get_or_insert(offer.contract_length_years.unwrap_or(3));
        proposed.arrival_assessment = Some(ArrivalCandidate::from_market(target));
        proposed.squad_status_promise = PromisedSquadStatus::of_status(&role.status);
        proposed.playing_time = Some(role);
        let mut talk = TransferNegotiation::new(
            id,
            target.player_id,
            u32::MAX,
            owner.club,
            buyer,
            offer,
            date,
            owner.seller.club_reputation_score,
            suitor.standing,
            target.age,
            target.negotiating_ambition,
        );
        let delivery = LoanPurchase::propose(&talk, self, loan, start)?;
        talk.after_loan = Some(Box::new(delivery));
        talk.review_loan_fee(owner.valuation, date);
        talk.selling_country_id = (self.id != owner.country).then_some(owner.country);
        talk.selling_country_code = owner.code.clone();
        talk.selling_club_name = owner.name.clone();
        talk.selling_league_reputation = owner.seller.league_reputation;
        talk.buying_league_reputation = suitor.division;
        talk.target_nationality = Some(target.nationality_country_id);
        talk.offered_salary = Some(wage);
        talk.opening_salary = Some(wage);
        talk.reason = reason;
        talk.player_name = target.player_name.clone();
        talk.is_unsolicited = !owner.listed;
        talk.staged_sporting_drop = Some(assessment.diagnostics.sporting_drop);
        talk.staged_stance = Some(PlayerStanceBuilder::for_buyer(
            target,
            assessment.diagnostics.importance,
            target.region,
            buyer,
        ));
        talk.buyer_ceiling_fee = Some(ceiling);
        talk.foreign_seller_floor = Some(owner.price);
        self.transfer_market.negotiations.insert(id, talk);
        self.transfer_market.next_negotiation_id += 1;
        Ok(id)
    }
}
