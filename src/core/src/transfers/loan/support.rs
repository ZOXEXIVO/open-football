//! An owner's authorisation to keep paying an existing salary for a real job.
use super::observation::{LoanCheck, LoanLook};
use crate::Player;
use crate::club::player::calculators::WageCalculator;
use crate::club::player::mind::access::Obstacle;
use crate::club::player::mind::objective::loans::{LoanDuty, LoanPreference};
use crate::transfers::pipeline::LoanOutReason;
use chrono::{Duration, NaiveDate};

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct LoanSupport {
    minimum: u32,
    through: Option<NaiveDate>,
    failed_at: Option<u32>,
    keeper: bool,
    waive: bool,
    funded_below: Option<u16>,
    duties: Option<LoanPreference>,
}

impl Player {
    pub(crate) fn loan_support(&self, date: NaiveDate) -> LoanSupport {
        if !self.open_to_placement(date) {
            return LoanSupport::default();
        }
        self.agreed_support(date)
    }

    pub(crate) fn agreed_support(&self, date: NaiveDate) -> LoanSupport {
        let Some(contract) = &self.contract else {
            return LoanSupport::default();
        };
        let approval = self
            .plan()
            .filter(|_| self.released_for_minutes(date))
            .and_then(|plan| plan.release);
        let limit = match (
            self.plan().and_then(|p| p.loan_subsidy),
            approval.and_then(|a| a.subsidy),
        ) {
            (Some(current), Some(original)) => Some(current.min(original)),
            (current, original) => current.or(original),
        };
        let purpose = self.loan_purpose();
        let history = &self.mind.career.history;
        let duties = history.preference.filter(|v| {
            v.offered <= date
                && v.expires >= date
                && (self.needs_loan_minutes() || approval.is_some())
                && approval
                    .and_then(|a| a.duties)
                    .is_none_or(|first| first.expires < date || first.preferred == v.preferred)
                && self
                    .mind
                    .career
                    .objective
                    .is_some_and(|o| o.accepts_placement() && o.review >= date)
        });
        let minutes = purpose.is_some_and(|p| p.expects_guaranteed_minutes());
        let approve = (minutes || self.needs_loan_minutes())
            && !matches!(
                purpose,
                Some(LoanOutReason::FinancialRelief | LoanOutReason::Surplus)
            )
            && limit.is_none_or(|s| s >= 1.0)
            && self.placement_authorised(date);
        let funded_below = approval.filter(|_| approve).and_then(|r| r.funded_below);
        LoanSupport {
            funded_below,
            waive: funded_below.is_some()
                || approve
                    && duties.is_some()
                    && (approval.is_some()
                        || history.follow_up.is_some_and(|r| r.gap >= 3)
                        || history.campaign.is_some_and(|c| c.needs_games())
                        || history
                            .outreach
                            .is_some_and(|r| r.obstacle == Obstacle::Cost && r.due <= date)),
            duties,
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
                .filter(|s| s.disappointed() && (date - s.ended).num_days() < 365)
                .map(|s| s.club),
            keeper: self.position().is_goalkeeper(),
        }
    }
}

impl LoanSupport {
    pub(crate) fn advertised_retention(self) -> bool {
        self.waive && self.funded_below.is_some() && self.through.is_some()
    }

    /// A concession belongs to this recipient. The market keeps advertising
    /// the original price, including any independent sale price.
    pub(crate) fn quote(self, borrower: u32, fee: f64, end: NaiveDate) -> f64 {
        if self.waive
            && self.available(borrower, 0., end)
            && self.duties.is_none_or(|p| end <= p.through)
        {
            0.
        } else {
            fee
        }
    }

    pub(crate) fn offers_retention(self, world: u16) -> bool {
        self.funded_below.is_some_and(|limit| world < limit)
    }

    /// Smaller clubs can take the authorised offer even if they still
    /// have some budget. A negotiated subsidy ceiling and a refused
    /// destination still bind, as does the actual term of the job.
    pub(crate) fn funded(self, borrower: u32, world: u16, fee: f64, end: NaiveDate) -> bool {
        self.offers_retention(world)
            && self.available(borrower, fee, end)
            && self.duties.is_none_or(|p| end <= p.through)
    }

    pub(crate) fn permits(self, wage: u32, salary: u32) -> bool {
        (self.minimum..=salary).contains(&wage)
    }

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
        let alternative = self.duties.is_some_and(|d| {
            if self.keeper {
                d.alternative == Some(LoanDuty::Deputy) || d.short_cover && away >= 0.25
            } else {
                away >= 0.25
                    && (d.preferred == LoanDuty::Rotation
                        || d.alternative == Some(LoanDuty::Rotation)
                        || d.short_cover)
            }
        });
        let rotation =
            !self.keeper && self.funded_below.is_some() && self.duties.is_none() && away >= 0.25;
        away > home && (alternative || rotation || away >= if self.keeper { 0.50 } else { 0.45 })
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Contribution {
    pub wage: u32,
    pub per_start: u32,
    pub parent: Option<LoanSupport>,
}

impl Contribution {
    // A verified place in the rotation has value in its own right when
    // there is no loan fee, salary or appearance charge to budget for.
    pub(super) fn interest(self, need: f32, away: f32) -> f32 {
        if self.parent.is_some() && self.wage == 0 && self.per_start == 0 {
            need.max((away / 0.60).clamp(0.0, 1.0))
        } else {
            need
        }
    }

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
