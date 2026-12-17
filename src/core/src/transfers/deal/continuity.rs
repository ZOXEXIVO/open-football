//! Check the same package at the decision date and at the earliest delivery.
//! A foreign owner can decide only when the ordered handoff reaches it.
use crate::transfers::deal::{ArrivalTerm, NegotiationPhase, TransferNegotiation};
use crate::transfers::loan::LoanTerm;
use crate::transfers::loan::observation::{LoanCheck, LoanCondition, LoanPhase, LoanReview};
use crate::transfers::squad::arrival::{ArrivalProjection, LoanPromise};
use crate::transfers::view::club::{ArrivalObstacle, ArrivalRoom};
use crate::transfers::view::player::PlayerView;
use crate::{Club, Country, Player};
use chrono::{Duration, NaiveDate};

impl LoanReview {
    pub(crate) fn read(
        country: &Country,
        n: &TransferNegotiation,
        date: NaiveDate,
        completion: NaiveDate,
        phase: LoanPhase,
        source: Option<&Country>,
    ) -> Self {
        use LoanCondition::*;
        let offer = &n.current_offer;
        let terms = offer.personal_terms.as_ref();
        let candidate = terms.and_then(|t| t.arrival_assessment);
        let owner = source.and_then(|m| m.club(n.selling_club_id));
        let player = owner.and_then(|c| PlayerView::find_player_in_club(c, n.player_id));
        let term = LoanTerm::from_offer(offer, country.club_league(n.buying_club_id), completion);
        let charges = if !offer.honours_retention() {
            Charges
        } else if completion >= n.expiry_date || term.is_none() {
            Deadline
        } else {
            Pass
        };
        let parent = if Self::sold(country, n)
            || source.is_some_and(|m| m.id != country.id && Self::sold(m, n))
        {
            Commitment
        } else {
            Self::release(n, date, completion, phase, owner, player, term)
                .err()
                .unwrap_or(Pass)
        };
        let role = match terms {
            Some(t)
                if t.loan_job.is_some() && (candidate.is_none() || t.playing_time.is_none()) =>
            {
                Position
            }
            Some(t) if t.playing_time.is_some() && candidate.is_some() => {
                ArrivalProjection::role_check(country, n.buying_club_id, t, date, completion)
                    .err()
                    .unwrap_or(Pass)
            }
            _ => Unknown,
        };
        let capacity = country.club(n.buying_club_id).map_or(Squad, |buyer| {
            let room = ArrivalRoom::read(
                country,
                buyer,
                n.player_id,
                ArrivalTerm::offer(offer, true, completion),
            );
            let passport = player.map_or_else(
                || candidate.map_or(n.target_nationality.unwrap_or_default(), |c| c.nationality),
                |p| p.country_id,
            );
            match room.obstacle(
                passport,
                offer.base_fee.amount,
                terms.and_then(|t| t.borrower_wage).unwrap_or_default(),
            ) {
                Some(ArrivalObstacle::Squad) => Squad,
                Some(ArrivalObstacle::Foreign) => ForeignLimit,
                Some(ArrivalObstacle::Fee) => Fee,
                Some(ArrivalObstacle::Wage) => Wage,
                None => Pass,
            }
        });
        Self {
            date,
            completion,
            phase,
            market: country.id,
            id: n.id,
            version: n.counter_offers.len(),
            player: n.player_id,
            owner: n.selling_club_id,
            buyer: n.buying_club_id,
            offered: candidate.map(|c| c.registration),
            registration: player.map(|p| p.registration),
            charges,
            parent,
            role,
            capacity,
        }
    }

    /// Trn also protects the current loan. Look for an independent agreement
    /// instead of interpreting any approach as a conflicting sale.
    fn sold(country: &Country, n: &TransferNegotiation) -> bool {
        country.transfer_market.negotiations.values().any(|other| {
            !other.is_loan
                && other.player_id == n.player_id
                && other.selling_club_id == n.selling_club_id
                && (other.registration_fee.is_some()
                    || other.delivery_pending()
                    || other.status.is_active()
                        && matches!(other.phase, NegotiationPhase::MedicalAndFinalization { .. }))
        })
    }

    fn release(
        n: &TransferNegotiation,
        date: NaiveDate,
        completion: NaiveDate,
        phase: LoanPhase,
        owner: Option<&Club>,
        player: Option<&Player>,
        term: Option<LoanTerm>,
    ) -> Result<(), LoanCondition> {
        use LoanCondition::*;
        let terms = n.current_offer.personal_terms.as_ref();
        if let Some(job) = terms.and_then(|t| t.loan_job) {
            let request = terms.and_then(|t| t.placement_request).ok_or(Consent)?;
            let permission = request.preference.ok_or(Consent)?;
            if permission.expires < completion || job.term.end <= completion {
                return Err(Expired);
            }
            if !request.approved(job.duty, job.term) {
                return Err(Preference);
            }
        }
        let Some(parent) = owner else {
            return Err(
                if phase != LoanPhase::Registration && n.selling_country_id.is_some() {
                    Pending
                } else {
                    Control
                },
            );
        };
        let p = player.ok_or(Control)?;
        let contract = p.contract.as_ref().ok_or(Control)?;
        if p.is_on_loan()
            || p.pending_pre_contract().is_some()
            || contract.expiration <= completion
            || terms
                .and_then(|t| t.arrival_assessment)
                .is_some_and(|c| c.id != p.id || c.registration != p.registration)
        {
            return Err(Control);
        }
        if let Some(t) = terms {
            if t.development_loan
                && !n
                    .current_offer
                    .loan_future_fee()
                    .is_some_and(|(_, binding)| binding)
                && term.is_some_and(|span| contract.expiration <= span.end + Duration::days(90))
            {
                return Err(Control);
            }
            if t.playing_time.is_some() || t.full_retention {
                LoanPromise::parent_check(parent, n.buying_club_id, n.player_id, t, date)?;
                if t.loan_job.is_some()
                    && p.mind
                        .career
                        .history
                        .preference
                        .is_some_and(|v| v.expires < completion)
                {
                    return Err(Expired);
                }
            }
        }
        Ok(())
    }

    pub(crate) fn veto(&self) -> Option<(LoanCheck, &'static str, LoanCondition)> {
        [
            (LoanCheck::TermsUnavailable, "terms", self.charges),
            (LoanCheck::ParentRightsLost, "parent", self.parent),
            (LoanCheck::RoleChanged, "borrower", self.role),
            (LoanCheck::ReservationFailed, "capacity", self.capacity),
        ]
        .into_iter()
        .find(|(_, _, condition)| {
            !matches!(
                condition,
                LoanCondition::Pass | LoanCondition::Unknown | LoanCondition::Pending
            )
        })
    }
}
