//! A concession reuses the live negotiation and its original deadline.
use super::{
    ArrivalTerm, NegotiationPhase, PersonalTermsOffer, TransferNegotiation, TransferOffer,
};
use crate::Country;
use crate::transfers::loan::observation::{LoanCondition, LoanPhase, LoanReview};
use crate::transfers::squad::arrival::{ArrivalProjection, LoanPromise};
use crate::transfers::view::club::{ArrivalObstacle, ArrivalRoom};
use crate::transfers::view::player::PlayerView;
use chrono::{Duration, NaiveDate};

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LoanRevision {
    Relief,
    Shorter,
    Duty,
    Minutes,
}

impl TransferNegotiation {
    /// The parent already quoted these terms for a development placement.
    /// A zero asking price alone says nothing about salary or match fees.
    pub(crate) fn funded_placement(&self) -> bool {
        let offer = &self.current_offer;
        self.is_loan
            && offer.personal_terms.as_ref().is_some_and(|t| {
                t.development_loan
                    && t.full_retention
                    && t.placement_request.is_some()
                    && t.playing_time.is_some()
                    && t.loan_min_appearances.is_some_and(|n| n > 0)
                    && t.loan_end.is_some()
            })
            && offer.loan_future_fee().is_none()
            && offer.honours_retention()
    }

    pub(crate) fn negotiated_asking(&self, published: Option<f64>) -> f64 {
        if self.is_loan
            && self.current_offer.base_fee.amount == 0.
            && self.current_offer.personal_terms.as_ref().is_some_and(|t| {
                t.full_retention || t.loan_job.is_some() && t.placement_request.is_some()
            })
        {
            return 0.;
        }
        self.after_loan
            .as_deref()
            .map(|p| p.asking)
            .or(published)
            .unwrap_or_default()
    }

    fn next_loan_round(&self, date: NaiveDate) -> Option<u8> {
        if !self.is_loan
            || self.loan_revision.is_some()
            || !self.status.is_active()
            || self.registration_fee.is_some()
            || self.rejection_reason.is_some()
            || date >= self.expiry_date
            || date < self.created_date
        {
            return None;
        }
        let round = match self.phase {
            NegotiationPhase::InitialApproach { .. }
            | NegotiationPhase::MedicalAndFinalization { .. } => return None,
            NegotiationPhase::ClubNegotiation { round, .. } => round,
            NegotiationPhase::PersonalTerms { .. } => u8::try_from(self.counter_offers.len())
                .ok()?
                .saturating_add(1),
        };
        (round < 3).then_some(round.saturating_add(1))
    }

    fn revise_loan(
        &mut self,
        reason: LoanRevision,
        mut counter: TransferOffer,
        date: NaiveDate,
    ) -> bool {
        let Some(round) = self.next_loan_round(date) else {
            return false;
        };
        let Some(old) = &self.current_offer.personal_terms else {
            return false;
        };
        let Some(terms) = &mut counter.personal_terms else {
            return false;
        };
        let Some(end) = terms.loan_end else {
            return false;
        };
        if end <= date
            || terms.loan_min_appearances.unwrap_or_default() == 0
            || terms.loan_expected_fixtures < terms.loan_min_appearances
            || counter.offering_club_id != self.buying_club_id
        {
            return false;
        }
        let material = if reason == LoanRevision::Minutes {
            terms.development_loan
                && old.development_loan
                && terms.loan_job.is_none()
                && old.loan_job.is_none()
                && old.loan_end == Some(end)
                && old
                    .playing_time
                    .as_ref()
                    .zip(terms.playing_time.as_ref())
                    .is_some_and(|(a, b)| {
                        a.position == b.position
                            && !b.position.is_goalkeeper()
                            && b.share < a.share
                            && b.share >= 0.25
                            && b.share > terms.home_share.unwrap_or_default()
                    })
        } else {
            Self::revised_job(reason, old, terms, self.current_offer.base_fee.amount)
        };
        if !material || !counter.honours_retention() {
            return false;
        }
        counter.offered_date = date;
        counter.loan_duration_months = Some(TransferOffer::remaining_loan_months(date, end));
        // Reopen the clubs' decision before the player sees the changed promise.
        // Leave phase_expiry, expiry_date and the staged player stance untouched.
        self.phase = NegotiationPhase::ClubNegotiation {
            started: date,
            round,
        };
        self.terms_refusal_cause = None;
        self.terms_reservation_wage = None;
        self.seller_decided_on = None;
        self.loan_revision = Some(reason);
        self.counter_offer(counter);
        true
    }

    fn revised_job(
        reason: LoanRevision,
        old: &PersonalTermsOffer,
        terms: &PersonalTermsOffer,
        fee: f64,
    ) -> bool {
        let Some(job) = terms.loan_job else {
            return false;
        };
        if !terms
            .placement_request
            .is_some_and(|r| r.approved(job.duty, job.term))
            || terms.loan_end != Some(job.term.end)
            || terms.playing_time.as_ref().is_none_or(|r| {
                r.share > job.forecast || r.share <= terms.home_share.unwrap_or_default()
            })
        {
            return false;
        }
        match reason {
            LoanRevision::Relief => {
                terms.full_retention && (fee > 0. || old.borrower_wage.unwrap_or_default() > 0)
            }
            LoanRevision::Shorter => old.loan_end.is_some_and(|end| job.term.end < end),
            LoanRevision::Duty => old.loan_job.is_some_and(|j| j.duty != job.duty),
            LoanRevision::Minutes => false,
        }
    }

    /// The actual reply date is known only after the clubs have considered
    /// the first offer. Reopen this negotiation once if the borrower still
    /// has meaningful work. A veto by either club on other grounds stands.
    pub(crate) fn reoffer_minutes(country: &mut Country, review: LoanReview) -> bool {
        use LoanCondition::*;
        let day = review.date;
        let Some(n) = country.transfer_market.negotiations.get(&review.id) else {
            return false;
        };
        if !matches!(review.phase, LoanPhase::Club | LoanPhase::Personal)
            || review.role != Forecast
            || review.capacity != Pass
            || review.charges != Pass
            || !matches!(review.parent, Pass | Pending)
            || n.next_loan_round(day).is_none()
            || !n.is_phase_ready(day)
        {
            return false;
        }
        let mut counter = n.current_offer.clone();
        let Some(terms) = counter.personal_terms.as_mut() else {
            return false;
        };
        let Some(candidate) = terms.arrival_assessment else {
            return false;
        };
        if LoanPromise::reconsider_minutes(country, review.buyer, terms, day, n.expiry_date)
            .is_none()
            || country.club(review.owner).is_some_and(|owner| {
                !LoanPromise::matches_parent(owner, review.buyer, n.player_id, terms, day)
            })
        {
            return false;
        }
        let term = ArrivalTerm {
            start: day + Duration::days(3),
            end: terms.loan_end,
        };
        if !ArrivalProjection::prepare_during(
            country,
            candidate,
            &mut counter,
            true,
            n.selling_country_id.is_some(),
            day,
            term,
        ) {
            return false;
        }
        country
            .transfer_market
            .negotiations
            .get_mut(&review.id)
            .is_some_and(|talk| talk.revise_loan(LoanRevision::Minutes, counter, day))
    }

    /// The borrower may lose its wage room or an incumbent may return before
    /// either the clubs or the player sign. A binding deal is never rewritten.
    pub(crate) fn revisit_loan(country: &mut Country, id: u32, day: NaiveDate) {
        let Some(talk) = country.transfer_market.negotiations.get(&id) else {
            return;
        };
        if talk.next_loan_round(day).is_none() || !talk.is_phase_ready(day) {
            return;
        }
        let Some(soonest) = day.succ_opt().and_then(|d| d.succ_opt()) else {
            return;
        };
        if soonest >= talk.expiry_date {
            return;
        }
        let (phase, delivery) = match talk.phase {
            NegotiationPhase::PersonalTerms { .. } => {
                (LoanPhase::Personal, day.succ_opt().unwrap_or(day))
            }
            _ => (LoanPhase::Club, soonest),
        };
        let Some((reason, counter)) = talk.concession(country, day, delivery) else {
            return;
        };
        let owner = talk.selling_country_id.is_none().then_some(&*country);
        LoanReview::read(country, talk, day, delivery, phase, owner).record();
        if let Some(talk) = country.transfer_market.negotiations.get_mut(&id)
            && talk.revise_loan(reason, counter, day)
        {
            LoanReview::offer(country, id, day);
        }
    }

    fn concession(
        &self,
        country: &Country,
        day: NaiveDate,
        delivery: NaiveDate,
    ) -> Option<(LoanRevision, TransferOffer)> {
        let mut offer = self.current_offer.clone();
        let terms = offer.personal_terms.as_mut()?;
        let job = terms.loan_job?;
        let candidate = terms.arrival_assessment?;
        let buyer = country.club(self.buying_club_id)?;
        let parent = country.club(self.selling_club_id);
        let term = ArrivalTerm {
            start: delivery,
            end: terms.loan_end,
        };
        let room = ArrivalRoom::read(country, buyer, candidate.id, term);
        let obstacle = room.obstacle(
            candidate.nationality,
            offer.base_fee.amount,
            terms.borrower_wage?,
        );
        let viable = ArrivalProjection::role_check(country, buyer.id, terms, day, delivery).is_ok();
        let reason = match obstacle {
            Some(ArrivalObstacle::Fee | ArrivalObstacle::Wage) => {
                let p = PlayerView::find_player_in_club(parent?, self.player_id)?;
                let support = p.agreed_support(day);
                if !support.available(buyer.id, 0., job.term.end)
                    || !support.regular(terms.playing_time.as_ref()?.share, terms.home_share?)
                    || !viable
                {
                    return None;
                }
                offer.base_fee.amount = 0.;
                terms.full_retention = true;
                terms.loan_start_bonus = None;
                terms.loan_match_fee = Some(0);
                terms.borrower_wage = Some(0);
                LoanRevision::Relief
            }
            None if !viable => {
                let mut request = terms.placement_request?;
                if let Some(owner) = parent {
                    let p = PlayerView::find_player_in_club(owner, self.player_id)?;
                    request = request.continuing(owner.id, p, day)?;
                }
                let replacement = LoanPromise::plan(
                    country,
                    buyer.id,
                    candidate,
                    true,
                    job.term.end,
                    day,
                    Some(request),
                    terms.home_share?,
                )?;
                let revised = replacement.loan_job?;
                let reason = if revised.term.end < job.term.end {
                    LoanRevision::Shorter
                } else if revised.duty != job.duty {
                    LoanRevision::Duty
                } else {
                    return None;
                };
                terms.adopt_role(replacement);
                reason
            }
            _ => return None,
        };
        if parent.is_some_and(|owner| {
            !LoanPromise::matches_parent(owner, buyer.id, self.player_id, terms, day)
        }) {
            return None;
        }
        if !ArrivalProjection::prepare(country, candidate, &mut offer, true, parent.is_none(), day)
        {
            return None;
        }
        Some((reason, offer))
    }
}

impl PersonalTermsOffer {
    fn adopt_role(&mut self, plan: Self) {
        self.loan_job = plan.loan_job;
        self.loan_end = plan.loan_end;
        self.placement_request = plan.placement_request;
        self.playing_time = plan.playing_time;
        self.squad_status_promise = plan.squad_status_promise;
        self.loan_expected_fixtures = plan.loan_expected_fixtures;
        self.loan_min_appearances = plan.loan_min_appearances;
    }
}
