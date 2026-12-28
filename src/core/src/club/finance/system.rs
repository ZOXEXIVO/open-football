//! The club's month boundary as a named system.
//!
//! The ledger's only tick-time decision is whether a new month opens. That
//! branch lives in [`FinanceMonthOpenSystem`]; [`FinanceSchedule`] is the plan
//! that runs it, and [`super::ClubFinances::simulate`] is the thin façade.

use std::sync::OnceLock;

use chrono::NaiveDate;

use crate::club::finance::balance::{ClubFinances, DistressLevel};
use crate::club::finance::result::ClubFinanceResult;
use crate::context::GlobalContext;
use crate::system::{
    Cadence, SystemId, SystemMeta, SystemOutcome, SystemSchedule, SystemScheduleError, SystemTrace,
    TickCalendar, TickContext,
};

/// A system that runs against one club's ledger.
pub trait FinanceSystem: SystemMeta + Send + Sync {
    fn run(
        &self,
        finances: &mut ClubFinances,
        ctx: &FinanceTickContext<'_>,
        out: &mut ClubFinanceResult,
    ) -> SystemOutcome;
}

/// Prepared inputs for a finance tick.
pub struct FinanceTickContext<'gc> {
    global: GlobalContext<'gc>,
    calendar: TickCalendar,
}

impl<'gc> FinanceTickContext<'gc> {
    pub(crate) fn prepare(global: GlobalContext<'gc>) -> Self {
        let season = global
            .country
            .as_ref()
            .map(|country| country.season_dates)
            .unwrap_or_default();
        let calendar = TickCalendar::from_simulation(&global.simulation, &season);
        Self { global, calendar }
    }

    pub fn global(&self) -> &GlobalContext<'gc> {
        &self.global
    }

    pub fn calendar(&self) -> TickCalendar {
        self.calendar
    }

    pub fn date(&self) -> NaiveDate {
        self.calendar.date()
    }

    pub fn club_name(&self) -> &str {
        self.global
            .club
            .as_ref()
            .map(|club| club.name)
            .unwrap_or("")
    }

    pub fn club_id(&self) -> u32 {
        self.global.club.as_ref().map(|club| club.id).unwrap_or(0)
    }
}

impl TickContext for FinanceTickContext<'_> {
    // The simulation consumes the result and discards the system reports.
    fn trace_systems(&self) -> bool {
        cfg!(feature = "profile-simulation")
    }

    fn calendar(&self) -> TickCalendar {
        self.calendar
    }
}

/// The ledger's ordered system plan.
pub struct FinanceSchedule {
    systems: SystemSchedule<Box<dyn FinanceSystem>>,
}

impl FinanceSchedule {
    pub fn new(systems: Vec<Box<dyn FinanceSystem>>) -> Result<Self, SystemScheduleError> {
        Ok(Self {
            systems: SystemSchedule::new(systems)?,
        })
    }

    pub fn standard() -> &'static Self {
        static STANDARD: OnceLock<FinanceSchedule> = OnceLock::new();
        STANDARD.get_or_init(|| {
            Self::new(StandardFinanceSystems::systems())
                .expect("standard finance schedule is valid")
        })
    }

    pub fn ids(&self) -> Vec<SystemId> {
        self.systems.iter().map(|system| system.id()).collect()
    }

    pub fn run(
        &self,
        finances: &mut ClubFinances,
        ctx: &FinanceTickContext<'_>,
        out: &mut ClubFinanceResult,
    ) -> SystemTrace {
        self.systems
            .run_with(finances, ctx, out, |system, finances, ctx, out| {
                system.run(finances, ctx, out)
            })
    }
}

/// Close the book on the month just ended, classify distress and expire
/// sponsorship deals.
pub struct FinanceMonthOpenSystem;

impl SystemMeta for FinanceMonthOpenSystem {
    fn id(&self) -> SystemId {
        SystemId::new("finance.month_open")
    }

    fn cadence(&self) -> Cadence {
        Cadence::Monthly
    }
}

impl FinanceSystem for FinanceMonthOpenSystem {
    fn run(
        &self,
        finances: &mut ClubFinances,
        ctx: &FinanceTickContext<'_>,
        out: &mut ClubFinanceResult,
    ) -> SystemOutcome {
        if !ctx.calendar().is_month_beginning() {
            return SystemOutcome::unchanged();
        }

        // Distress is read from the trailing wage average BEFORE the
        // in-progress month is cleared: after the clear the wage line is
        // zero and every club would look one dollar from administration.
        let date = ctx.date();
        let avg_wages = finances.trailing_avg_monthly_wages(date);
        let level = DistressLevel::classify(finances.balance.balance, avg_wages);
        out.is_in_distress = !matches!(level, DistressLevel::None);
        out.distress_level = level;
        finances.distress_level = level;

        finances.start_new_month(ctx.club_name(), date);

        out.expired_sponsorships = finances.sponsorship.remove_expired(date);
        // Signal the result stage that the sponsorship book should be
        // reconciled this tick.
        out.is_month_start = true;
        SystemOutcome::new(0, 1)
    }
}

pub(crate) struct StandardFinanceSystems;

impl StandardFinanceSystems {
    pub(crate) fn systems() -> Vec<Box<dyn FinanceSystem>> {
        vec![Box::new(FinanceMonthOpenSystem)]
    }
}

#[cfg(test)]
mod schedule_tests {
    use chrono::NaiveDate;

    use super::{FinanceMonthOpenSystem, FinanceSchedule, StandardFinanceSystems};
    use crate::system::{Cadence, SystemId, SystemMeta};

    #[test]
    fn the_standard_schedule_opens_the_month_once() {
        let schedule = FinanceSchedule::new(StandardFinanceSystems::systems())
            .expect("standard finance schedule is valid");

        assert_eq!(schedule.ids(), vec![SystemId::new("finance.month_open")]);
        assert_eq!(FinanceMonthOpenSystem.id().as_str(), "finance.month_open");
        assert_eq!(FinanceMonthOpenSystem.cadence(), Cadence::Monthly);
    }

    #[test]
    fn a_month_opening_date_is_the_only_due_date() {
        use crate::system::TickCalendar;

        let schedule = FinanceSchedule::new(StandardFinanceSystems::systems())
            .expect("standard finance schedule is valid");
        let date = NaiveDate::from_ymd_opt(2026, 7, 1).expect("valid date");

        let month = TickCalendar::new(date, false, true, false);
        let plain = TickCalendar::new(date, false, false, false);
        assert_eq!(schedule.systems.due(&month).count(), 1);
        assert_eq!(schedule.systems.due(&plain).count(), 0);
    }
}
