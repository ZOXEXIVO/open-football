use super::{MoveTerms, MoveTiming, PlayerSummary, Suitor, TransferMoveAssessment};
use crate::Country;
use crate::club::player::mind::observation::CareerComparison;
use crate::club::player::transfer::LevelFloor;
use crate::club::staff::coach::projection::BorrowerPlayingTime;
use crate::transfers::deal::offer::ArrivalTerm;
use crate::transfers::gate::{TransferMoveStage as Stage, TransferPlausibilityReason as Reason};
use crate::transfers::market::TransferWindowManager;
use crate::transfers::pipeline::TransferRequest;
use crate::transfers::squad::arrival::ArrivalProjection;
use crate::transfers::view::club::ArrivalRoom;
use crate::transfers::view::player::LoanMarket;
use chrono::NaiveDate;

impl Suitor<'_> {
    pub(crate) fn post_loan_role(
        &self,
        target: &PlayerSummary,
        start: NaiveDate,
    ) -> Option<BorrowerPlayingTime> {
        ArrivalProjection::post_loan_role(
            self.country,
            self.club.id,
            target,
            self.date,
            start,
            &self.incumbents,
        )
    }

    pub(crate) fn can_wait_for(&self, request: &TransferRequest, target: &PlayerSummary) -> bool {
        CareerComparison::enabled()
            && target
                .loan
                .as_deref()
                .is_some_and(|loan| request.can_wait_for(loan, self.country, self.date))
    }
}

impl MoveTerms {
    pub fn when_available(mut self, target: &PlayerSummary) -> Self {
        if target.loan.is_some() && CareerComparison::enabled() {
            self.timing = if self.is_loan {
                MoveTiming::LaterLoan
            } else {
                MoveTiming::AfterLoan
            };
        }
        self
    }

    pub(super) fn level_floor(self, target: &PlayerSummary) -> LevelFloor {
        let mut floor = target.level_floor;
        if self.timing == MoveTiming::AfterLoan {
            // Accepting temporary minutes lower down does not waive his
            // established standard for a permanent job in that division.
            floor.plays_in = floor.plays_in.max(floor.standing);
        }
        floor
    }

    pub(super) fn replaced_wage(self, suitor: &Suitor<'_>, target: &PlayerSummary) -> u32 {
        if self.timing == MoveTiming::Immediate || suitor.club.id != target.club_id {
            return 0;
        }
        target.loan.as_ref().map_or(0, |l| l.borrower_wage)
    }
}

impl LoanMarket {
    pub(crate) fn delivery(
        &self,
        buyer: &Country,
        earliest: NaiveDate,
    ) -> Result<(NaiveDate, NaiveDate), Reason> {
        let first = earliest.max(self.spell.expires);
        let calendar = TransferWindowManager::for_country(buyer.id, &buyer.code, first);
        let start = calendar
            .next_registration_open_date(buyer.id, first)
            .ok_or(Reason::RegistrationUnavailable)?;
        let (_, end) = calendar
            .current_window_dates(buyer.id, start)
            .ok_or(Reason::RegistrationUnavailable)?;
        let rights = self.employer_until.ok_or(Reason::MissingSeller)?;
        if start > rights {
            return Err(Reason::RightsExpire);
        }
        Ok((start, end.min(rights)))
    }

    fn terms(&self, suitor: &Suitor<'_>, terms: MoveTerms) -> Result<NaiveDate, Reason> {
        if self.spell.owner == Some(suitor.club.id) {
            return Err(Reason::OwnRegistration);
        }
        if self.date != suitor.date {
            return Err(Reason::MissingSeller);
        }
        let owner = self.authority.as_ref().ok_or(Reason::MissingSeller)?;
        if self.obligation || self.committed {
            return Err(Reason::ExistingCommitment);
        }
        if terms.timing == MoveTiming::Immediate
            || terms.is_loan != (terms.timing == MoveTiming::LaterLoan)
        {
            return Err(Reason::PlayingOnLoan);
        }
        if owner.protected
            && !terms.release_clause_triggered
            && !terms.is_loan
            && !owner
                .valuation
                .is_some_and(|v| v.qualifies(self.spell, terms.fee.unwrap_or_default()))
        {
            return Err(Reason::ProtectedByOwner);
        }
        if terms.is_loan {
            let start = self.spell.expires.max(suitor.date);
            let rights = self.employer_until.ok_or(Reason::MissingSeller)?;
            return (start < rights)
                .then_some(start)
                .ok_or(Reason::RightsExpire);
        }
        self.delivery(suitor.country, suitor.date)
            .map(|(start, _)| start)
    }
}

impl TransferMoveAssessment {
    fn cap(mut self, stage: Stage, reason: Option<Reason>) -> Self {
        if self.stage > stage || self.stage == stage && self.blocking_reason.is_none() {
            self.stage = stage;
            self.blocking_reason = reason;
            self.diagnostics.stage = stage;
            self.diagnostics.blocking_reason = reason;
        }
        self
    }

    pub(super) fn for_timing(
        self,
        suitor: &Suitor<'_>,
        target: &PlayerSummary,
        terms: MoveTerms,
    ) -> Self {
        let Some(loan) = target.loan.as_deref() else {
            return if terms.timing == MoveTiming::Immediate {
                self
            } else {
                self.cap(Stage::CanScoutQuietly, Some(Reason::MissingSeller))
            };
        };
        let start = match loan.terms(suitor, terms) {
            Ok(start) => start,
            Err(reason) => return self.cap(Stage::CanScoutQuietly, Some(reason)),
        };
        if self.stage <= Stage::CanScoutQuietly {
            return self;
        }
        // A later loan can be discussed while the current spell runs.
        // Only a purchase has to wait for a place on the permanent list.
        if terms.is_loan {
            return self.cap(Stage::CanShortlistInternally, Some(Reason::FutureEnquiry));
        }
        let room = ArrivalRoom::read(
            suitor.country,
            suitor.club,
            target.player_id,
            ArrivalTerm::permanent(start, 2),
        );
        let nationality = target.nationality_country_id;
        if !room.admits(nationality, 0.0, 0) {
            return self.cap(
                Stage::CanScoutQuietly,
                Some(Reason::RegistrationUnavailable),
            );
        }
        let wage = target.asking_wage.max(f64::from(target.salary));
        if !room.admits(nationality, 0.0, wage as u32) {
            return self.cap(
                Stage::CanShortlistInternally,
                Some(Reason::UnaffordableWages),
            );
        }
        if !room.admits(nationality, terms.fee.unwrap_or(target.estimated_value), 0) {
            return self.cap(Stage::CanShortlistInternally, Some(Reason::UnaffordableFee));
        }
        if self.stage >= Stage::CanStartNegotiation
            && suitor
                .post_loan_role(target, start)
                .is_none_or(|r| r.share <= 0.0)
        {
            return self.cap(
                Stage::CanShortlistInternally,
                Some(Reason::NoSportingUpside),
            );
        }
        self.cap(Stage::CanAgreePersonalTerms, None)
    }
}
