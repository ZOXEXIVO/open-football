//! An owner's authorisation to keep paying an existing salary for a real job.
use super::observation::{LoanCheck, LoanLook};
use crate::Player;
use crate::club::player::calculators::WageCalculator;
use crate::transfers::pipeline::LoanOutReason;
use chrono::{Duration, NaiveDate};

#[derive(Debug, Clone, Copy, Default)]
pub struct LoanSupport {
    minimum: u32,
    through: Option<NaiveDate>,
    failed_at: Option<u32>,
    keeper: bool,
}

impl Player {
    pub(crate) fn loan_support(&self, date: NaiveDate) -> LoanSupport {
        let Some(contract) = &self.contract else {
            return LoanSupport::default();
        };
        let limit = self.plan().and_then(|p| p.loan_subsidy);
        let purpose = self.loan_purpose();
        let minutes = purpose.is_some_and(|p| p.expects_guaranteed_minutes());
        let approve = (minutes || self.needs_loan_minutes())
            && !matches!(
                purpose,
                Some(LoanOutReason::FinancialRelief | LoanOutReason::Surplus)
            )
            && limit.is_none_or(|s| s >= 1.0)
            && !contract.is_transfer_listed
            && self.open_to_placement(date);
        LoanSupport {
            minimum: limit.map_or(0, |share| {
                contract
                    .salary
                    .saturating_sub((contract.salary as f32 * share.clamp(0.0, 1.0)).round() as u32)
            }),
            through: approve
                .then_some(contract.expiration)
                .and_then(|expiry| expiry.checked_sub_signed(Duration::days(91))),
            failed_at: self
                .mind
                .career
                .history
                .last_loan
                .filter(|s| s.unused() && (date - s.ended).num_days() < 365)
                .map(|s| s.club),
            keeper: self.position().is_goalkeeper(),
        }
    }
}

impl LoanSupport {
    pub(crate) fn split(self, salary: u32, reputation: f32, subsidy: f32) -> (u32, u32) {
        let (wage, fee) = WageCalculator::loan_wage_split_v2(salary, reputation, subsidy);
        (wage.max(self.minimum).min(salary), fee)
    }

    pub(crate) fn possible(self, borrower: u32, fee: f64) -> bool {
        fee == 0.0 && self.through.is_some() && self.failed_at != Some(borrower)
    }

    pub(crate) fn available(self, borrower: u32, fee: f64, end: NaiveDate) -> bool {
        self.possible(borrower, fee) && self.through.is_some_and(|last| end <= last)
    }

    pub(crate) fn regular(self, away: f32, home: f32) -> bool {
        away > home && away >= if self.keeper { 0.50 } else { 0.45 }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Contribution {
    pub wage: u32,
    pub per_start: u32,
    pub parent: Option<LoanSupport>,
}

impl Contribution {
    pub(crate) fn check(self, away: f32, home: f32, look: LoanLook) -> Option<Self> {
        if self
            .parent
            .is_some_and(|support| !support.regular(away, home))
        {
            look.record(LoanCheck::WageBudget);
            return None;
        }
        Some(self)
    }
}
