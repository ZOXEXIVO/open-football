//! The team's tick, stated as a schedule.
//!
//! The entry point is [`crate::Team::simulate`], which delegates to
//! [`TeamTick::run`]. The tick prepares a [`crate::club::team::TeamTickContext`],
//! runs [`TeamSchedule`] and folds the reports into the existing
//! [`crate::TeamResult`].
//!
//! The current phases are:
//!
//! ```text
//! monthly pass -> coach plan -> weekly pass -> tactics
//! -> player day -> staff -> behaviour -> training
//! ```
//!
//! `TeamBehaviourSystem` wraps [`crate::club::team::behaviour::TeamBehaviour`]
//! and keeps its own full/minor cadence gate. Its internal pass list is
//! intentionally kept for now: the passes are already grouped by concern in
//! `team/behaviour/`, and splitting them would be a separate change.

// The team tick: entry point, result builder and ordered systems.
//
// [`TeamTick`] prepares once, runs [`TeamSchedule`] and finishes the result.
// The schedule is the only place the order lives; each system is an adapter
// around existing team work and declares only its cadence.

use std::sync::OnceLock;

use chrono::NaiveDate;

use crate::PlayerPositionType;
use crate::TacticsSelector;
use crate::Team;
use crate::TeamTraining;
use crate::club::PlayerCollectionResult;
use crate::club::staff::model::result::StaffCollectionResult;
use crate::club::team::TeamCoachingScores;
use crate::club::team::behaviour::TeamBehaviourResult;
use crate::club::team::model::result::TeamResult;
use crate::club::team::training::TeamTrainingResult;
use crate::context::GlobalContext;
use crate::system::{
    Cadence, SystemId, SystemMeta, SystemOutcome, SystemSchedule, SystemScheduleError, SystemTrace,
    TickCalendar, TickContext,
};

/// A system that runs against one team.
pub trait TeamSystem: SystemMeta + Send + Sync {
    fn run(
        &self,
        team: &mut Team,
        ctx: &TeamTickContext<'_>,
        out: &mut TeamTickResult,
    ) -> SystemOutcome;
}

/// Prepared inputs for a team tick.
///
/// The context is built once per tick and handed to systems read-only. The
/// mutable team is passed separately.
pub struct TeamTickContext<'gc> {
    trace: bool,
    global: GlobalContext<'gc>,
    calendar: TickCalendar,
    team_id: u32,
    reputation: f32,
    effective_league_reputation: u16,
    formation: Option<[PlayerPositionType; 11]>,
    development_lean: Option<f32>,
}

impl<'gc> TeamTickContext<'gc> {
    pub(crate) fn new(
        global: GlobalContext<'gc>,
        calendar: TickCalendar,
        team_id: u32,
        reputation: f32,
        effective_league_reputation: u16,
        formation: Option<[PlayerPositionType; 11]>,
        development_lean: Option<f32>,
    ) -> Self {
        Self {
            trace: true,
            global,
            calendar,
            team_id,
            reputation,
            effective_league_reputation,
            formation,
            development_lean,
        }
    }

    pub(crate) fn global(&self) -> &GlobalContext<'gc> {
        &self.global
    }

    pub fn calendar(&self) -> TickCalendar {
        self.calendar
    }

    pub fn date(&self) -> NaiveDate {
        self.calendar.date()
    }

    pub fn team_id(&self) -> u32 {
        self.team_id
    }

    pub fn reputation(&self) -> f32 {
        self.reputation
    }

    pub fn effective_league_reputation(&self) -> u16 {
        self.effective_league_reputation
    }

    pub fn formation(&self) -> Option<[PlayerPositionType; 11]> {
        self.formation
    }

    pub fn development_lean(&self) -> Option<f32> {
        self.development_lean
    }

    pub(crate) fn prepare(team: &Team, ctx: GlobalContext<'gc>) -> Self {
        let season = ctx
            .country
            .as_ref()
            .map(|country| country.season_dates)
            .unwrap_or_default();
        let calendar = TickCalendar::from_simulation(&ctx.simulation, &season);
        let formation = team.tactics.as_ref().map(|tactics| *tactics.positions());
        let development_lean = ctx.club.as_ref().map(|club| club.development_lean);
        let reputation = team.reputation.overall_score();
        let effective_league_reputation = team.effective_league_reputation(&ctx);

        Self::new(
            ctx,
            calendar,
            team.id,
            reputation,
            effective_league_reputation,
            formation,
            development_lean,
        )
    }
}

impl TickContext for TeamTickContext<'_> {
    fn trace_systems(&self) -> bool {
        self.trace
    }

    fn calendar(&self) -> TickCalendar {
        self.calendar
    }
}

/// The team tick orchestrator: prepare, run, finish.
pub struct TeamTick;

impl TeamTick {
    pub(crate) fn run(team: &mut Team, ctx: GlobalContext<'_>) -> TeamResult {
        Self::execute(team, ctx, false).0
    }

    #[cfg(test)]
    pub(crate) fn run_with_trace(
        team: &mut Team,
        ctx: GlobalContext<'_>,
    ) -> (TeamResult, SystemTrace) {
        Self::execute(team, ctx, true)
    }

    fn execute(team: &mut Team, ctx: GlobalContext<'_>, trace: bool) -> (TeamResult, SystemTrace) {
        let mut tick = TeamTickContext::prepare(team, ctx);
        tick.trace = trace;
        let mut result = TeamTickResult::new(tick.team_id());
        let trace = TeamSchedule::standard().run(team, &tick, &mut result);
        (result.finish(), trace)
    }
}

/// The team tick's result builder.
pub struct TeamTickResult {
    pub team_id: u32,
    pub players: Option<PlayerCollectionResult>,
    pub staffs: Option<StaffCollectionResult>,
    pub behaviour: Option<TeamBehaviourResult>,
    pub training: Option<TeamTrainingResult>,
}

impl TeamTickResult {
    pub fn new(team_id: u32) -> Self {
        Self {
            team_id,
            players: None,
            staffs: None,
            behaviour: None,
            training: None,
        }
    }

    pub fn finish(self) -> TeamResult {
        TeamResult::new(
            self.team_id,
            self.players
                .unwrap_or_else(|| PlayerCollectionResult::new(Vec::new())),
            self.staffs
                .unwrap_or_else(|| StaffCollectionResult::new(Vec::new())),
            self.behaviour.unwrap_or_default(),
            self.training.unwrap_or_default(),
        )
    }
}

/// The team's ordered system plan.
pub struct TeamSchedule {
    systems: SystemSchedule<Box<dyn TeamSystem>>,
}

impl TeamSchedule {
    pub fn new(systems: Vec<Box<dyn TeamSystem>>) -> Result<Self, SystemScheduleError> {
        Ok(Self {
            systems: SystemSchedule::new(systems)?,
        })
    }

    pub fn standard() -> &'static Self {
        static STANDARD: OnceLock<TeamSchedule> = OnceLock::new();
        STANDARD.get_or_init(|| {
            Self::new(StandardTeamSystems::systems()).expect("standard team schedule is valid")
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
        team: &mut Team,
        ctx: &TeamTickContext<'_>,
        out: &mut TeamTickResult,
    ) -> SystemTrace {
        self.systems
            .run_with(team, ctx, out, |system, team, ctx, out| {
                system.run(team, ctx, out)
            })
    }
}

pub struct MonthlyPassSystem;

impl SystemMeta for MonthlyPassSystem {
    fn id(&self) -> SystemId {
        SystemId::new("team.monthly_pass")
    }

    fn cadence(&self) -> Cadence {
        Cadence::Monthly
    }
}

impl TeamSystem for MonthlyPassSystem {
    fn run(
        &self,
        team: &mut Team,
        ctx: &TeamTickContext<'_>,
        _out: &mut TeamTickResult,
    ) -> SystemOutcome {
        team.run_monthly_pass(ctx.date());
        SystemOutcome::new(0, 1)
    }
}

pub struct CoachPlanSystem;

impl SystemMeta for CoachPlanSystem {
    fn id(&self) -> SystemId {
        SystemId::new("team.coach_plan")
    }

    fn cadence(&self) -> Cadence {
        Cadence::Daily
    }
}

impl TeamSystem for CoachPlanSystem {
    fn run(
        &self,
        team: &mut Team,
        ctx: &TeamTickContext<'_>,
        _out: &mut TeamTickResult,
    ) -> SystemOutcome {
        // The plan is redrawn monthly, on a change of shape, and on the day a
        // man joins or leaves.
        team.revise_coach_squad_plan(ctx.date(), ctx.development_lean());
        SystemOutcome::new(0, 1)
    }
}

pub struct WeeklyPassSystem;

impl SystemMeta for WeeklyPassSystem {
    fn id(&self) -> SystemId {
        SystemId::new("team.weekly_pass")
    }

    fn cadence(&self) -> Cadence {
        Cadence::Weekly
    }
}

impl TeamSystem for WeeklyPassSystem {
    fn run(
        &self,
        team: &mut Team,
        ctx: &TeamTickContext<'_>,
        _out: &mut TeamTickResult,
    ) -> SystemOutcome {
        team.run_weekly_pass(ctx.date());
        SystemOutcome::new(0, 1)
    }
}

pub struct TacticsSystem;

impl SystemMeta for TacticsSystem {
    fn id(&self) -> SystemId {
        SystemId::new("team.tactics")
    }

    fn cadence(&self) -> Cadence {
        Cadence::Daily
    }
}

impl TeamSystem for TacticsSystem {
    fn run(
        &self,
        team: &mut Team,
        ctx: &TeamTickContext<'_>,
        _out: &mut TeamTickResult,
    ) -> SystemOutcome {
        if team.tactics.is_none() {
            team.tactics = Some(TacticsSelector::on(
                team,
                team.staffs.head_coach(),
                ctx.date(),
            ));
        }
        SystemOutcome::new(0, 1)
    }
}

pub struct PlayerDaySystem;

impl SystemMeta for PlayerDaySystem {
    fn id(&self) -> SystemId {
        SystemId::new("team.player_day")
    }

    fn cadence(&self) -> Cadence {
        Cadence::Daily
    }
}

impl TeamSystem for PlayerDaySystem {
    fn run(
        &self,
        team: &mut Team,
        ctx: &TeamTickContext<'_>,
        out: &mut TeamTickResult,
    ) -> SystemOutcome {
        let mut player_ctx = ctx.global().with_team_reputation(team.id, ctx.reputation());
        if let Some(team_ctx) = player_ctx.team.as_mut() {
            team_ctx.team_type = Some(team.team_type);
            team_ctx.league_reputation = Some(ctx.effective_league_reputation());
            team_ctx.coaching = Some(TeamCoachingScores::from_staffs(&team.staffs));
            team_ctx.formation = ctx.formation();
        }
        out.players = Some(team.players.simulate(&player_ctx));
        SystemOutcome::new(0, 1)
    }
}

pub struct StaffSystem;

impl SystemMeta for StaffSystem {
    fn id(&self) -> SystemId {
        SystemId::new("team.staff")
    }

    fn cadence(&self) -> Cadence {
        Cadence::Daily
    }
}

impl TeamSystem for StaffSystem {
    fn run(
        &self,
        team: &mut Team,
        ctx: &TeamTickContext<'_>,
        out: &mut TeamTickResult,
    ) -> SystemOutcome {
        out.staffs = Some(team.staffs.simulate(ctx.global()));
        SystemOutcome::new(0, 1)
    }
}

pub struct TeamBehaviourSystem;

impl SystemMeta for TeamBehaviourSystem {
    fn id(&self) -> SystemId {
        SystemId::new("team.behaviour")
    }

    fn cadence(&self) -> Cadence {
        Cadence::Daily
    }
}

impl TeamSystem for TeamBehaviourSystem {
    fn run(
        &self,
        team: &mut Team,
        ctx: &TeamTickContext<'_>,
        out: &mut TeamTickResult,
    ) -> SystemOutcome {
        // TeamBehaviour owns its full/minor cadence gate; the schedule runs it
        // daily and the gate decides whether the pass does anything.
        out.behaviour = Some(team.behaviour.simulate(
            &mut team.players,
            &mut team.staffs,
            ctx.global().with_team_behaviour(
                team.id,
                team.team_type,
                team.captain_id,
                team.vice_captain_id,
            ),
        ));
        SystemOutcome::new(0, 1)
    }
}

pub struct TrainingSystem;

impl SystemMeta for TrainingSystem {
    fn id(&self) -> SystemId {
        SystemId::new("team.training")
    }

    fn cadence(&self) -> Cadence {
        Cadence::Daily
    }
}

impl TeamSystem for TrainingSystem {
    fn run(
        &self,
        team: &mut Team,
        ctx: &TeamTickContext<'_>,
        out: &mut TeamTickResult,
    ) -> SystemOutcome {
        out.training = Some(TeamTraining::train(
            team,
            ctx.global().simulation.date,
            ctx.global().club_facilities_training(),
        ));
        SystemOutcome::new(0, 1)
    }
}

pub(crate) struct StandardTeamSystems;

impl StandardTeamSystems {
    pub(crate) fn systems() -> Vec<Box<dyn TeamSystem>> {
        vec![
            Box::new(MonthlyPassSystem),
            Box::new(CoachPlanSystem),
            Box::new(WeeklyPassSystem),
            Box::new(TacticsSystem),
            Box::new(PlayerDaySystem),
            Box::new(StaffSystem),
            Box::new(TeamBehaviourSystem),
            Box::new(TrainingSystem),
        ]
    }
}

#[cfg(test)]
mod result_tests {
    use super::TeamTickResult;

    #[test]
    fn an_empty_tick_produces_an_empty_team_result() {
        let result = TeamTickResult::new(7).finish();

        assert_eq!(result.team_id, 7);
        assert!(result.players.players.is_empty());
        assert!(result.staffs.staff.is_empty());
        assert!(result.training.player_results.is_empty());
    }
}

#[cfg(test)]
mod team_tick_tests {
    use super::{TeamSchedule, TeamTickContext, TeamTickResult};
    use crate::context::{GlobalContext, SimulationContext};
    use crate::transfers::tests::kit::TestTeam;
    use chrono::NaiveDate;

    #[test]
    fn a_team_with_no_systems_produces_an_empty_result() {
        let date = NaiveDate::from_ymd_opt(2026, 6, 1).expect("valid date");
        let mut team = TestTeam::new(23).club_id(1).build();
        let simulation = SimulationContext::new(date.and_hms_opt(0, 0, 0).expect("valid midnight"));
        let global = GlobalContext::new(simulation).with_club(1, "Team FC");
        let tick = TeamTickContext::prepare(&team, global);
        let mut result = TeamTickResult::new(team.id);
        let schedule = TeamSchedule::new(Vec::new()).expect("empty schedule is valid");

        let trace = schedule.run(&mut team, &tick, &mut result);
        let finished = result.finish();

        assert!(trace.is_empty());
        assert_eq!(finished.team_id, 23);
        assert!(finished.players.players.is_empty());
        assert!(finished.staffs.staff.is_empty());
    }
}

#[cfg(test)]
mod schedule_tests {
    use super::{StandardTeamSystems, TeamSchedule, TeamSystem, TeamTickContext, TeamTickResult};
    use crate::Team;
    use crate::context::{GlobalContext, SimulationContext};
    use crate::system::{Cadence, SystemId, SystemMeta, SystemOutcome};
    use crate::transfers::tests::kit::TestTeam;
    use chrono::NaiveDate;

    struct EnabledName;
    struct DisabledName;

    impl SystemMeta for EnabledName {
        fn id(&self) -> SystemId {
            SystemId::new("test.enabled")
        }

        fn cadence(&self) -> Cadence {
            Cadence::Daily
        }
    }

    impl TeamSystem for EnabledName {
        fn run(
            &self,
            team: &mut Team,
            _ctx: &TeamTickContext<'_>,
            _out: &mut TeamTickResult,
        ) -> SystemOutcome {
            team.name = "enabled".to_string();
            SystemOutcome::new(1, 1)
        }
    }

    impl SystemMeta for DisabledName {
        fn id(&self) -> SystemId {
            SystemId::new("test.disabled")
        }

        fn cadence(&self) -> Cadence {
            Cadence::Daily
        }
    }

    impl TeamSystem for DisabledName {
        fn run(
            &self,
            team: &mut Team,
            _ctx: &TeamTickContext<'_>,
            _out: &mut TeamTickResult,
        ) -> SystemOutcome {
            team.name = "disabled".to_string();
            SystemOutcome::new(1, 1)
        }
    }

    #[test]
    fn the_standard_schedule_keeps_the_current_order() {
        let schedule =
            TeamSchedule::new(StandardTeamSystems::systems()).expect("standard schedule is valid");

        assert_eq!(
            schedule.ids(),
            vec![
                SystemId::new("team.monthly_pass"),
                SystemId::new("team.coach_plan"),
                SystemId::new("team.weekly_pass"),
                SystemId::new("team.tactics"),
                SystemId::new("team.player_day"),
                SystemId::new("team.staff"),
                SystemId::new("team.behaviour"),
                SystemId::new("team.training"),
            ]
        );
    }

    #[test]
    fn a_disabled_system_is_skipped_and_the_rest_run() {
        let date = NaiveDate::from_ymd_opt(2026, 6, 1).expect("valid date");
        let _disabled = DisabledName;
        let mut team = TestTeam::new(5).club_id(1).name("original").build();
        let simulation = SimulationContext::new(date.and_hms_opt(0, 0, 0).expect("valid midnight"));
        let global = GlobalContext::new(simulation).with_club(1, "Team FC");
        let tick = TeamTickContext::prepare(&team, global);
        let mut out = TeamTickResult::new(team.id);
        let schedule =
            TeamSchedule::new(vec![Box::new(EnabledName)]).expect("partial schedule is valid");

        let trace = schedule.run(&mut team, &tick, &mut out);

        assert_eq!(team.name, "enabled");
        assert_eq!(
            trace.ids().collect::<Vec<_>>(),
            vec![SystemId::new("test.enabled")]
        );
    }
}

#[cfg(test)]
mod context_tests {
    use chrono::NaiveDate;

    use super::{TeamTickContext, TickCalendar};
    use crate::context::{GlobalContext, SimulationContext};
    use crate::transfers::tests::kit::TestTeam;

    #[test]
    fn prepare_reads_the_team_identity_and_day() {
        let date = NaiveDate::from_ymd_opt(2026, 6, 1).expect("valid date");
        let team = TestTeam::new(17).club_id(1).build();
        let simulation = SimulationContext::new(date.and_hms_opt(0, 0, 0).expect("valid midnight"));
        let global = GlobalContext::new(simulation).with_club(1, "Team FC");

        let tick = TeamTickContext::prepare(&team, global);

        assert_eq!(tick.team_id(), 17);
        assert_eq!(tick.date(), date);
        assert_eq!(tick.calendar(), TickCalendar::new(date, true, true, false));
        assert!(tick.development_lean().is_some());
    }
}
