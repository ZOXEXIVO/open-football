//! The permanent employer needs a current job for the next contract.
use crate::Player;
use crate::club::player::OwnershipObjective;
use crate::club::player::mind::objective::Action;
use chrono::NaiveDate;

impl Player {
    pub(crate) fn extension_supported(&self, date: NaiveDate) -> bool {
        if self.pending_pre_contract().is_some() || self.future_purchase.is_some() {
            return false;
        }
        let history = self.mind.career.history;
        if history.unresolved.is_none() {
            return true;
        }
        if let Some(loan) = self.placement() {
            return !loan.underused(date)
                && loan.id.expires > date
                && (loan.opportunities.starts >= 2
                    || loan.opportunities.minutes >= 180
                    || loan.opportunities.eligible < 6
                        && loan.promised_share.is_some_and(|s| s >= 0.35));
        }
        let access = history.home;
        if access.internal
            || access.trial.is_some_and(|t| t.until > date)
            || self.mentoring_role(date)
            || access.cover
                && self
                    .mind
                    .career
                    .objective
                    .is_some_and(|aim| aim.action == Action::Settle && aim.review >= date)
        {
            return true;
        }
        if let Some(plan) = self.plan() {
            let intention = plan.intention;
            let succession = intention.horizon >= date
                && intention.objective == OwnershipObjective::Succeed
                && plan.succession.is_some_and(|(review, incumbent)| {
                    (0..=14).contains(&(date - review).num_days())
                        && intention.counterpart.is_none_or(|id| id == incumbent)
                });
            let programme = matches!(
                intention.objective,
                OwnershipObjective::DevelopForService | OwnershipObjective::DevelopForSale
            ) && access.fixtures.is_some_and(|n| n > 0)
                && (access.starts >= 2 || access.minutes >= 180)
                && access.cause.is_none();
            if succession || programme {
                return true;
            }
        }
        // Give a newly blocked player a review cycle. An old listing alone
        // does not buy another year, even when the league ledger is empty.
        history.waiting_days < 90 && history.failed_windows == 0 && history.missed_trial.is_none()
    }
}
