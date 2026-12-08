//! The squad façade and its ordered sub-schedule.

use std::sync::OnceLock;
use std::time::Instant;

use crate::Club;
use crate::club::tick::tick::ClubTickResult;
use crate::club::tick::tick::{ClubSystem, ClubTickContext};
use crate::system::{
    Cadence, SystemId, SystemMeta, SystemOutcome, SystemReport, SystemSchedule,
    SystemScheduleError, SystemTrace, TickCalendar,
};

use super::departure::DepartureSystem;
use super::goalkeeping::GoalkeepingSystem;
use super::loans::LoanSystem;
use super::pathway::PathwaySystem;
use super::promotion::PromotionSystem;
use super::rebalance::RebalanceSystem;
use super::rotation::RotationSystem;
use super::stranded::StrandedSystem;
use super::trim::TrimSystem;
use super::utilization::UtilizationSystem;
use crate::club::tick::AcademyCallUpSystem;

pub struct SquadSystem;

impl SystemMeta for SquadSystem {
    fn id(&self) -> SystemId {
        SystemId::new("club.squad")
    }

    fn cadence(&self) -> Cadence {
        Cadence::Daily
    }
}

impl ClubSystem for SquadSystem {
    fn run(
        &self,
        club: &mut Club,
        ctx: &ClubTickContext<'_>,
        out: &mut ClubTickResult,
    ) -> SystemOutcome {
        let trace = SquadSchedule::standard().run(club, ctx, out);
        SystemOutcome::new(trace.total_decisions(), trace.total_state_changes())
    }
}

pub struct SquadSchedule {
    systems: SystemSchedule<Box<dyn ClubSystem>>,
}

impl SquadSchedule {
    pub fn new(systems: Vec<Box<dyn ClubSystem>>) -> Result<Self, SystemScheduleError> {
        Ok(Self {
            systems: SystemSchedule::new(systems)?,
        })
    }

    pub fn standard() -> &'static Self {
        static STANDARD: OnceLock<SquadSchedule> = OnceLock::new();
        STANDARD.get_or_init(|| {
            Self::new(StandardSquadSystems::systems()).expect("standard squad schedule is valid")
        })
    }

    pub fn ids(&self) -> Vec<SystemId> {
        self.systems.iter().map(|system| system.id()).collect()
    }

    pub fn due_ids(&self, calendar: &TickCalendar) -> Vec<SystemId> {
        self.systems
            .due(calendar)
            .map(|system| system.id())
            .collect()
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

    /// Run one registered system outside the calendar. Used by the market,
    /// loan-return and stranded paths, which own their own trigger.
    pub fn run_on_demand(
        &self,
        id: SystemId,
        club: &mut Club,
        ctx: &ClubTickContext<'_>,
        out: &mut ClubTickResult,
    ) -> SystemTrace {
        let mut trace = SystemTrace::new();
        if let Some(system) = self.systems.iter().find(|system| system.id() == id) {
            let started = Instant::now();
            let outcome = system.run(club, ctx, out);
            trace.record(SystemReport::new(
                system.id(),
                system.cadence(),
                started.elapsed(),
                outcome,
            ));
        }
        trace
    }
}

struct CriticalMoveSystem;

impl SystemMeta for CriticalMoveSystem {
    fn id(&self) -> SystemId {
        SystemId::new("squad.critical_moves")
    }

    fn cadence(&self) -> Cadence {
        Cadence::Daily
    }
}

impl ClubSystem for CriticalMoveSystem {
    fn run(
        &self,
        club: &mut Club,
        ctx: &ClubTickContext<'_>,
        _out: &mut ClubTickResult,
    ) -> SystemOutcome {
        if ctx.calendar().is_week_beginning() {
            return SystemOutcome::unchanged();
        }
        club.teams.manage_critical_squad_moves(ctx.date());
        SystemOutcome::new(0, 1)
    }
}

struct StandardSquadSystems;

impl StandardSquadSystems {
    fn systems() -> Vec<Box<dyn ClubSystem>> {
        vec![
            Box::new(RotationSystem::daily()),
            Box::new(RebalanceSystem),
            Box::new(CriticalMoveSystem),
            Box::new(AcademyCallUpSystem),
            Box::new(PromotionSystem),
            Box::new(PathwaySystem),
            Box::new(UtilizationSystem),
            Box::new(GoalkeepingSystem),
            Box::new(DepartureSystem),
            Box::new(TrimSystem),
            Box::new(LoanSystem),
            Box::new(StrandedSystem),
        ]
    }
}

#[cfg(test)]
mod tests {
    use chrono::NaiveDate;

    use super::{SquadSchedule, SquadSystem, StandardSquadSystems};
    use crate::club::tick::tick::ClubTickContext;
    use crate::club::tick::tick::ClubTickResult;
    use crate::context::{GlobalContext, SimulationContext};
    use crate::system::{Cadence, SystemId, SystemMeta, TickCalendar};
    use crate::transfers::tests::kit::TestClub;

    fn date() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 6, 1).expect("valid date")
    }

    #[test]
    fn the_squad_facade_has_one_daily_entry() {
        let system = SquadSystem;

        assert_eq!(system.id(), SystemId::new("club.squad"));
        assert_eq!(system.cadence(), Cadence::Daily);
    }

    #[test]
    fn the_standard_schedule_lists_weekly_monthly_and_season_systems_in_order() {
        let schedule = SquadSchedule::new(StandardSquadSystems::systems())
            .expect("standard squad schedule is valid");
        let calendar = TickCalendar::new(date(), true, true, true);

        assert_eq!(
            schedule.due_ids(&calendar),
            vec![
                SystemId::new("club.rotation"),
                SystemId::new("squad.rebalance"),
                SystemId::new("squad.critical_moves"),
                SystemId::new("academy.emergency_call_ups"),
                SystemId::new("squad.promotion"),
                SystemId::new("squad.pathway"),
                SystemId::new("squad.utilization"),
                SystemId::new("squad.goalkeeping"),
                SystemId::new("squad.departure"),
                SystemId::new("squad.trim"),
            ]
        );
    }

    #[test]
    fn an_empty_schedule_runs_and_leaves_the_club_unchanged() {
        let mut club = TestClub::new(41).build();
        let before = club.teams.main().expect("main team").players.len();
        let simulation =
            SimulationContext::new(date().and_hms_opt(0, 0, 0).expect("valid midnight"));
        let global = GlobalContext::new(simulation).with_club(41, "Squad FC");
        let tick = ClubTickContext::prepare(&club, global);
        let mut out = ClubTickResult::new(41);
        let schedule = SquadSchedule::new(Vec::new()).expect("empty schedule is valid");

        let trace = schedule.run(&mut club, &tick, &mut out);

        assert!(trace.is_empty());
        assert_eq!(club.teams.main().expect("main team").players.len(), before);
    }

    #[test]
    fn on_demand_systems_report_their_trace_entry_without_a_daily_tick() {
        let mut club = TestClub::new(42).build();
        let simulation =
            SimulationContext::new(date().and_hms_opt(0, 0, 0).expect("valid midnight"));
        let global = GlobalContext::new(simulation).with_club(42, "Squad FC");
        let tick = ClubTickContext::prepare(&club, global);
        let mut out = ClubTickResult::new(42);
        let schedule = SquadSchedule::standard();

        for id in [
            SystemId::new("squad.pathway"),
            SystemId::new("squad.loans"),
            SystemId::new("squad.stranded"),
        ] {
            let trace = schedule.run_on_demand(id, &mut club, &tick, &mut out);

            assert_eq!(trace.ids().collect::<Vec<_>>(), vec![id]);
        }
    }
}
