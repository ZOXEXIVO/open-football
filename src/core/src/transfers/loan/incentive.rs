//! The parent funds a limited number of real first-team starts. Forecast
//! income changes a borrower's choice, never the gross arrival checks.
use crate::Club;
use crate::transfers::deal::offer::PersonalTermsOffer;
use crate::transfers::squad::arrival::LoanPromise;
use chrono::NaiveDate;
use rustc_hash::FxHashSet;
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct StartBonus {
    pub per_start: u32,
    pub limit: u32,
}

impl StartBonus {
    pub(crate) fn funds(owner: &Club) -> u32 {
        let finance = &owner.finance;
        if finance.debt.standing.blocks_transfer_spending() {
            return 0;
        }
        let plan = &owner.transfer_plan;
        let cash = finance.balance.balance.max(0) as f64;
        let board = finance.transfer_budget.as_ref().map_or(cash, |b| b.amount);
        let room = board.min(cash) - plan.loan_commitments as f64 - plan.reserved;
        room.min(plan.available_budget()).max(0.0) as u32
    }

    fn quote(base: u32, salary: u32, days: u32, funds: u32) -> Option<Self> {
        let limit = (u64::from(salary) * u64::from(days) / 3650).min(u64::from(funds)) as u32;
        let per_start = (base / 4).min(limit);
        (per_start > 0).then_some(Self { per_start, limit })
    }
}

/// A signed spell keeps its own receipts even if its league or season changes.
#[derive(Clone, Debug, Default)]
pub struct LoanPayments {
    /// Annual wage and years separately agreed for a compulsory purchase.
    pub(crate) purchase: Option<(u32, u8)>,
    pub bonus: Option<StartBonus>,
    pub earned: u32,
    pub(crate) fixtures: FxHashSet<Arc<str>>,
}

impl LoanPayments {
    pub(crate) fn remaining(&self) -> u32 {
        self.bonus
            .map_or(0, |b| b.limit.saturating_sub(self.earned))
    }

    pub(crate) fn record(&mut self, fixture: &str, first_start: bool) -> Option<u32> {
        if self.fixtures.contains(fixture) {
            return None;
        }
        self.fixtures.insert(Arc::from(fixture));
        let extra = self
            .bonus
            .filter(|_| first_start)
            .map_or(0, |b| b.per_start.min(self.remaining()));
        self.earned += extra;
        Some(extra)
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Quote {
    pub bonus: Option<StartBonus>,
    pub ordinary: u32,
    pub expected: u64,
    pub net: f64,
}

impl Quote {
    pub fn read(
        terms: &PersonalTermsOffer,
        day: NaiveDate,
        salary: u32,
        fee: f64,
        funds: u32,
    ) -> Self {
        let ordinary = terms.loan_match_fee.unwrap_or_default();
        let days = terms
            .loan_end
            .map_or(0, |end| (end - day).num_days().max(0) as u32);
        let starts = u32::from(terms.loan_min_appearances.unwrap_or(0));
        let bonus = if starts > 0
            && terms.placement_request.is_some()
            && terms.playing_time.as_ref().is_some_and(|r| r.share >= 0.5)
        {
            StartBonus::quote(ordinary, salary, days, funds)
        } else {
            None
        };
        let expected = u64::from(ordinary) * u64::from(starts)
            + u64::from(bonus.map_or(0, |b| b.limit.min(b.per_start.saturating_mul(starts))));
        let net =
            LoanPromise::net_cost(fee, terms.borrower_wage.unwrap_or_default(), days, expected);
        Self {
            ordinary,
            expected,
            bonus,
            net,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::club::finance::DebtStanding;
    use crate::transfers::tests::kit::TestClub;

    #[test]
    fn only_a_funded_share_of_the_ordinary_fee_is_available() {
        let mut parent = TestClub::new(1).balance(40_000).build();
        parent.transfer_plan.total_budget = 20_000.0;
        parent.transfer_plan.reserved = 1_000.0;
        assert_eq!(StartBonus::funds(&parent), 19_000);
        let full = StartBonus::quote(1_003, 100_000, 365, 19_000).unwrap();
        assert_eq!((full.per_start, full.limit), (250, 10_000));
        assert_eq!(
            StartBonus::quote(1_003, 100_000, 100, 19_000)
                .unwrap()
                .limit,
            2739
        );
        parent.transfer_plan.loan_commitments = 18_930;
        let small = StartBonus::quote(1_003, 100_000, 365, StartBonus::funds(&parent)).unwrap();
        assert_eq!((small.per_start, small.limit), (70, 70));
        parent.finance.debt.standing = DebtStanding::Administration;
        assert_eq!(StartBonus::funds(&parent), 0);
        for (fee, pay, days, room) in [
            (0, 100_000, 365, 1_000),
            (1_000, 0, 365, 1_000),
            (1_000, 100_000, 0, 1_000),
            (1_000, 100_000, 365, 0),
        ] {
            assert!(StartBonus::quote(fee, pay, days, room).is_none());
        }
    }

    #[test]
    fn an_extra_start_requires_new_first_team_evidence_with_money_left() {
        let mut ledger = LoanPayments {
            bonus: Some(StartBonus {
                per_start: 300,
                limit: 600,
            }),
            ..Default::default()
        };
        for fixture in [
            "youth",
            "bench",
            "friendly",
            "international",
            "reserve",
            "sub",
        ] {
            assert_eq!(ledger.record(fixture, false), Some(0));
        }
        assert_eq!(ledger.record("league", true), Some(300));
        assert_eq!(ledger.record("league", true), None);
        assert_eq!(ledger.record("cup", true), Some(300));
        assert_eq!(ledger.record("second season", true), Some(0));
        assert_eq!(ledger.earned, 600);
    }
}
