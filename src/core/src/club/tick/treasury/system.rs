//! The club's monthly money pass as an ordered schedule.
//!
//! Each line of the ledger — wages, lump-sum bonuses, revenue, costs and debt
//! service — is a named [`ClubSystem`] with monthly cadence. The schedule is
//! the only place their order lives; [`super::monthly`] keeps the arithmetic.

use std::sync::OnceLock;

use chrono::NaiveDate;

use crate::Club;
use crate::club::tick::tick::{ClubSystem, ClubTickContext, ClubTickResult};
use crate::system::{
    Cadence, SystemId, SystemMeta, SystemOutcome, SystemSchedule, SystemScheduleError, SystemTrace,
};

use super::monthly::CountryEconomy;

/// The club facts every treasury line reads, gathered once per system.
struct TreasuryFacts {
    date: NaiveDate,
    club_name: String,
    economy: CountryEconomy,
    reputation_score: f32,
    has_main_team: bool,
}

impl TreasuryFacts {
    fn read(club: &Club, ctx: &ClubTickContext<'_>) -> Self {
        Self {
            date: ctx.date(),
            club_name: ctx
                .global()
                .club
                .as_ref()
                .map(|club| club.name.to_string())
                .unwrap_or_default(),
            economy: CountryEconomy::of(ctx.global()),
            reputation_score: club
                .teams
                .main()
                .map(|team| team.reputation.overall_score())
                .unwrap_or(0.0),
            has_main_team: club.teams.main().is_some(),
        }
    }
}

/// The treasury's ordered system plan.
pub struct TreasurySchedule {
    systems: SystemSchedule<Box<dyn ClubSystem>>,
}

impl TreasurySchedule {
    pub fn new(systems: Vec<Box<dyn ClubSystem>>) -> Result<Self, SystemScheduleError> {
        Ok(Self {
            systems: SystemSchedule::new(systems)?,
        })
    }

    pub fn standard() -> &'static Self {
        static STANDARD: OnceLock<TreasurySchedule> = OnceLock::new();
        STANDARD.get_or_init(|| {
            Self::new(StandardTreasurySystems::systems())
                .expect("standard treasury schedule is valid")
        })
    }

    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "schedule order tests read the plan")
    )]
    pub fn ids(&self) -> Vec<SystemId> {
        self.systems.iter().map(|system| system.id()).collect()
    }

    pub fn run(
        &self,
        club: &mut Club,
        ctx: &ClubTickContext<'_>,
        out: &mut ClubTickResult,
    ) -> SystemTrace {
        self.systems
            .run_with(club, ctx, out, |system, club, ctx, out| {
                system.run(club, ctx, out)
            })
    }
}

const WAGES: SystemId = SystemId::new("treasury.wages");
const BONUSES: SystemId = SystemId::new("treasury.bonuses");
const REVENUE: SystemId = SystemId::new("treasury.revenue");
const COSTS: SystemId = SystemId::new("treasury.costs");

/// Player and staff wages, plus the month's sponsorship income.
pub struct TreasuryWageSystem;

impl SystemMeta for TreasuryWageSystem {
    fn id(&self) -> SystemId {
        WAGES
    }

    fn cadence(&self) -> Cadence {
        Cadence::Monthly
    }
}

impl ClubSystem for TreasuryWageSystem {
    fn run(
        &self,
        club: &mut Club,
        ctx: &ClubTickContext<'_>,
        _out: &mut ClubTickResult,
    ) -> SystemOutcome {
        let facts = TreasuryFacts::read(club, ctx);
        club.pay_wages_and_sponsorship(&facts.club_name, facts.date);
        SystemOutcome::new(0, 1)
    }
}

/// Signing, loyalty and international-cap bonuses owed this month.
pub struct TreasuryBonusSystem;

impl SystemMeta for TreasuryBonusSystem {
    fn id(&self) -> SystemId {
        BONUSES
    }

    fn cadence(&self) -> Cadence {
        Cadence::Monthly
    }

    fn dependencies(&self) -> &'static [SystemId] {
        &[WAGES]
    }
}

impl ClubSystem for TreasuryBonusSystem {
    fn run(
        &self,
        club: &mut Club,
        ctx: &ClubTickContext<'_>,
        _out: &mut ClubTickResult,
    ) -> SystemOutcome {
        let payout = club.settle_lump_sum_bonuses(ctx.date());
        if payout > 0 {
            club.finance.balance.push_expense_player_wages(payout);
        }
        SystemOutcome::new(0, 1)
    }
}

/// Broadcast, matchday and commercial income.
pub struct TreasuryRevenueSystem;

impl SystemMeta for TreasuryRevenueSystem {
    fn id(&self) -> SystemId {
        REVENUE
    }

    fn cadence(&self) -> Cadence {
        Cadence::Monthly
    }

    fn dependencies(&self) -> &'static [SystemId] {
        &[BONUSES]
    }
}

impl ClubSystem for TreasuryRevenueSystem {
    fn run(
        &self,
        club: &mut Club,
        ctx: &ClubTickContext<'_>,
        _out: &mut ClubTickResult,
    ) -> SystemOutcome {
        let facts = TreasuryFacts::read(club, ctx);
        club.earn_monthly_revenue(
            ctx.global(),
            &facts.economy,
            facts.reputation_score,
            facts.has_main_team,
        );
        SystemOutcome::new(0, 1)
    }
}

/// Amortization, facility maintenance and operating overhead.
pub struct TreasuryCostSystem;

impl SystemMeta for TreasuryCostSystem {
    fn id(&self) -> SystemId {
        COSTS
    }

    fn cadence(&self) -> Cadence {
        Cadence::Monthly
    }

    fn dependencies(&self) -> &'static [SystemId] {
        &[REVENUE]
    }
}

impl ClubSystem for TreasuryCostSystem {
    fn run(
        &self,
        club: &mut Club,
        ctx: &ClubTickContext<'_>,
        _out: &mut ClubTickResult,
    ) -> SystemOutcome {
        let facts = TreasuryFacts::read(club, ctx);
        club.charge_monthly_costs(facts.has_main_team, facts.reputation_score, ctx.date());
        SystemOutcome::new(0, 1)
    }
}

/// Debt service inside the agreed facility, then excess-cash deployment.
pub struct TreasuryDebtSystem;

impl SystemMeta for TreasuryDebtSystem {
    fn id(&self) -> SystemId {
        SystemId::new("treasury.debt")
    }

    fn cadence(&self) -> Cadence {
        Cadence::Monthly
    }

    fn dependencies(&self) -> &'static [SystemId] {
        &[COSTS]
    }
}

impl ClubSystem for TreasuryDebtSystem {
    fn run(
        &self,
        club: &mut Club,
        ctx: &ClubTickContext<'_>,
        _out: &mut ClubTickResult,
    ) -> SystemOutcome {
        let facts = TreasuryFacts::read(club, ctx);
        let monthly_income = club.finance.balance.income;
        club.service_debt_and_deploy_cash(
            ctx.global(),
            &facts.club_name,
            facts.date,
            monthly_income,
        );
        SystemOutcome::new(0, 1)
    }
}

pub(crate) struct StandardTreasurySystems;

impl StandardTreasurySystems {
    pub(crate) fn systems() -> Vec<Box<dyn ClubSystem>> {
        vec![
            Box::new(TreasuryWageSystem),
            Box::new(TreasuryBonusSystem),
            Box::new(TreasuryRevenueSystem),
            Box::new(TreasuryCostSystem),
            Box::new(TreasuryDebtSystem),
        ]
    }
}

#[cfg(test)]
mod schedule_tests {
    use chrono::NaiveDate;

    use super::{StandardTreasurySystems, TreasurySchedule};
    use crate::system::{SystemId, TickCalendar};

    fn date() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 7, 1).expect("valid date")
    }

    #[test]
    fn the_standard_schedule_bills_the_month_in_order() {
        let schedule = TreasurySchedule::new(StandardTreasurySystems::systems())
            .expect("standard treasury schedule is valid");

        assert_eq!(
            schedule.ids(),
            vec![
                SystemId::new("treasury.wages"),
                SystemId::new("treasury.bonuses"),
                SystemId::new("treasury.revenue"),
                SystemId::new("treasury.costs"),
                SystemId::new("treasury.debt"),
            ]
        );
    }

    #[test]
    fn only_a_month_beginning_is_due() {
        let schedule = TreasurySchedule::new(StandardTreasurySystems::systems())
            .expect("standard treasury schedule is valid");
        let month = TickCalendar::new(date(), false, true, false);
        let plain = TickCalendar::new(date(), false, false, false);

        assert_eq!(schedule.systems.due(&month).count(), 5);
        assert_eq!(schedule.systems.due(&plain).count(), 0);
    }
}
