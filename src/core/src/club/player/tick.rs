//! The player's daily and weekly pipeline, stated as a schedule.
//!
//! The entry point is [`crate::Player::simulate_with_options`], which delegates
//! to [`PlayerTick::run`]. The tick prepares a
//! [`crate::club::player::PlayerTickContext`], runs [`PlayerSchedule`] and
//! folds the systems into the existing [`crate::PlayerResult`].
//!
//! Daily systems: workload, birthday, assignment expiry, transfer shock,
//! injury, condition, readiness, contract, mailbox, transfer desire and
//! assurances. Weekly systems: mind, development and life.
//!
//! [`crate::club::player::PlayerTickOptions`] carries the run's options. The
//! academy uses the same schedule with `natural_development: false`, so its
//! prospects still recover, sign and live while natural skill development is
//! owned by the academy training tick.

// The player tick: entry point, schedule and ordered systems.
//
// [`PlayerTick`] prepares once, runs [`PlayerSchedule`] and folds the systems
// into the existing [`PlayerResult`]. Daily systems: workload, birthday,
// assignment expiry, transfer shock, injury, condition, readiness, contract,
// mailbox, transfer desire and assurances. Weekly systems: mind, development
// and life.

use std::sync::OnceLock;

use chrono::NaiveDate;

use crate::Player;
use crate::PlayerResult;
use crate::club::player::injury::processing::MedicalStaffQuality;
use crate::club::player::transfer::processing::TransferDesireContext;
use crate::context::GlobalContext;
use crate::league::SeasonPhase;
use crate::system::{
    Cadence, SystemId, SystemMeta, SystemOutcome, SystemSchedule, SystemScheduleError, SystemTrace,
    TickCalendar, TickContext,
};
use crate::utils::DateUtils;

/// A system that runs against one player.
pub trait PlayerSystem: SystemMeta + Send + Sync {
    fn run(
        &self,
        player: &mut Player,
        ctx: &PlayerTickContext<'_>,
        out: &mut PlayerResult,
    ) -> SystemOutcome;
}

/// Prepared inputs for a player tick.
///
/// The context is built once per tick and handed to systems read-only. The
/// mutable player is passed separately.
pub struct PlayerTickContext<'gc> {
    trace: bool,
    global: GlobalContext<'gc>,
    calendar: TickCalendar,
    player_id: u32,
    team_reputation: f32,
    options: PlayerTickOptions,
}

impl<'gc> PlayerTickContext<'gc> {
    pub(crate) fn new(
        global: GlobalContext<'gc>,
        calendar: TickCalendar,
        player_id: u32,
        team_reputation: f32,
        options: PlayerTickOptions,
    ) -> Self {
        Self {
            trace: true,
            global,
            calendar,
            player_id,
            team_reputation,
            options,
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

    pub fn player_id(&self) -> u32 {
        self.player_id
    }

    pub fn team_reputation(&self) -> f32 {
        self.team_reputation
    }

    pub fn options(&self) -> PlayerTickOptions {
        self.options
    }

    pub(crate) fn prepare(
        player: &Player,
        ctx: GlobalContext<'gc>,
        options: PlayerTickOptions,
    ) -> Self {
        let season = ctx
            .country
            .as_ref()
            .map(|country| country.season_dates)
            .unwrap_or_default();
        let calendar = TickCalendar::from_simulation(&ctx.simulation, &season);
        let team_reputation = ctx.team.as_ref().map(|team| team.reputation).unwrap_or(0.0);

        Self::new(ctx, calendar, player.id, team_reputation, options)
    }
}

impl TickContext for PlayerTickContext<'_> {
    fn trace_systems(&self) -> bool {
        self.trace
    }

    fn calendar(&self) -> TickCalendar {
        self.calendar
    }
}

/// Schedule options for one player run. Replaces positional booleans so a
/// call site reads as intent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlayerTickOptions {
    pub natural_development: bool,
}

impl PlayerTickOptions {
    pub const fn new() -> Self {
        Self {
            natural_development: true,
        }
    }

    pub const fn without_natural_development() -> Self {
        Self {
            natural_development: false,
        }
    }

    pub const fn with_natural_development(mut self, enabled: bool) -> Self {
        self.natural_development = enabled;
        self
    }
}

impl Default for PlayerTickOptions {
    fn default() -> Self {
        Self::new()
    }
}

/// The player tick orchestrator: prepare, run, finish.
pub struct PlayerTick;

impl PlayerTick {
    pub(crate) fn run(
        player: &mut Player,
        ctx: GlobalContext<'_>,
        options: PlayerTickOptions,
    ) -> PlayerResult {
        Self::execute(player, ctx, options, false).0
    }

    #[cfg(test)]
    pub(crate) fn run_with_trace(
        player: &mut Player,
        ctx: GlobalContext<'_>,
        options: PlayerTickOptions,
    ) -> (PlayerResult, SystemTrace) {
        Self::execute(player, ctx, options, true)
    }

    fn execute(
        player: &mut Player,
        ctx: GlobalContext<'_>,
        options: PlayerTickOptions,
        trace: bool,
    ) -> (PlayerResult, SystemTrace) {
        let mut tick = PlayerTickContext::prepare(player, ctx, options);
        tick.trace = trace;
        let mut result = PlayerResult::new(tick.player_id());
        let trace = PlayerSchedule::standard().run(player, &tick, &mut result);
        (result, trace)
    }
}

/// The player's ordered system plan.
pub struct PlayerSchedule {
    systems: SystemSchedule<Box<dyn PlayerSystem>>,
}

impl PlayerSchedule {
    pub fn new(systems: Vec<Box<dyn PlayerSystem>>) -> Result<Self, SystemScheduleError> {
        Ok(Self {
            systems: SystemSchedule::new(systems)?,
        })
    }

    pub fn standard() -> &'static Self {
        static STANDARD: OnceLock<PlayerSchedule> = OnceLock::new();
        STANDARD.get_or_init(|| {
            Self::new(StandardPlayerSystems::systems()).expect("standard player schedule is valid")
        })
    }

    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "schedule order tests read the plan")
    )]
    pub fn ids(&self) -> Vec<SystemId> {
        self.systems.iter().map(|system| system.id()).collect()
    }

    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "schedule order tests read the plan")
    )]
    pub fn due_ids(&self, calendar: &TickCalendar) -> Vec<SystemId> {
        self.systems
            .due(calendar)
            .map(|system| system.id())
            .collect()
    }

    pub fn run(
        &self,
        player: &mut Player,
        ctx: &PlayerTickContext<'_>,
        out: &mut PlayerResult,
    ) -> SystemTrace {
        self.systems
            .run_with(player, ctx, out, |system, player, ctx, out| {
                system.run(player, ctx, out)
            })
    }
}

impl Player {
    /// Contractless players have no club tick. Reuse its daily medical and
    /// fitness paths, with no club physio, training or attendance credit.
    pub(crate) fn recover_unattached(&mut self, day: NaiveDate) {
        self.load
            .daily_decay_with_form_target(day, self.training.form_recovery_baseline());
        let medical = MedicalStaffQuality {
            physio: 0.0,
            sports_science: 0.0,
        };
        if self.player_attributes.is_injured || self.player_attributes.is_in_recovery() {
            self.process_injury(&mut PlayerResult::new(self.id), day, &medical, None);
        }
        self.recover_for_phase(day, SeasonPhase::from_date(day));
        self.process_match_readiness_decay(day);
    }
}

pub struct WorkloadSystem;

impl SystemMeta for WorkloadSystem {
    fn id(&self) -> SystemId {
        SystemId::new("player.workload")
    }

    fn cadence(&self) -> Cadence {
        Cadence::Daily
    }
}

impl PlayerSystem for WorkloadSystem {
    fn run(
        &self,
        player: &mut Player,
        ctx: &PlayerTickContext<'_>,
        _out: &mut PlayerResult,
    ) -> SystemOutcome {
        // Age the rolling workload windows before anything reads them today.
        let form_target = player.training.form_recovery_baseline();
        player
            .load
            .daily_decay_with_form_target(ctx.date(), form_target);
        SystemOutcome::new(0, 1)
    }
}

pub struct BirthdaySystem;

impl SystemMeta for BirthdaySystem {
    fn id(&self) -> SystemId {
        SystemId::new("player.birthday")
    }

    fn cadence(&self) -> Cadence {
        Cadence::Daily
    }
}

impl PlayerSystem for BirthdaySystem {
    fn run(
        &self,
        player: &mut Player,
        ctx: &PlayerTickContext<'_>,
        _out: &mut PlayerResult,
    ) -> SystemOutcome {
        if DateUtils::is_birthday(player.birth_date, ctx.date()) {
            player.behaviour.try_increase();
            SystemOutcome::new(0, 1)
        } else {
            SystemOutcome::unchanged()
        }
    }
}

pub struct AssignmentExpirySystem;

impl SystemMeta for AssignmentExpirySystem {
    fn id(&self) -> SystemId {
        SystemId::new("player.assignment_expiry")
    }

    fn cadence(&self) -> Cadence {
        Cadence::Daily
    }
}

impl PlayerSystem for AssignmentExpirySystem {
    fn run(
        &self,
        player: &mut Player,
        ctx: &PlayerTickContext<'_>,
        _out: &mut PlayerResult,
    ) -> SystemOutcome {
        if player
            .matchday_assignment
            .is_some_and(|assignment| assignment.date <= ctx.date())
        {
            player.matchday_assignment = None;
            SystemOutcome::new(0, 1)
        } else {
            SystemOutcome::unchanged()
        }
    }
}

pub struct TransferShockSystem;

impl SystemMeta for TransferShockSystem {
    fn id(&self) -> SystemId {
        SystemId::new("player.transfer_shock")
    }

    fn cadence(&self) -> Cadence {
        Cadence::Daily
    }
}

impl PlayerSystem for TransferShockSystem {
    fn run(
        &self,
        player: &mut Player,
        ctx: &PlayerTickContext<'_>,
        _out: &mut PlayerResult,
    ) -> SystemOutcome {
        if player.pending_signing.is_none() {
            return SystemOutcome::unchanged();
        }
        let global = ctx.global();
        let country_code = global
            .country
            .as_ref()
            .map(|c| c.code.as_str())
            .unwrap_or("");
        let club_rep = global.team.as_ref().map(|t| t.reputation).unwrap_or(0.0);
        let league_rep = global
            .club
            .as_ref()
            .map(|c| c.league_reputation)
            .unwrap_or(0);
        let formation = global.team.as_ref().and_then(|t| t.formation);
        player.process_transfer_shock(
            ctx.date(),
            club_rep,
            league_rep,
            country_code,
            formation.as_ref(),
        );
        SystemOutcome::new(0, 1)
    }
}

pub struct InjurySystem;

impl SystemMeta for InjurySystem {
    fn id(&self) -> SystemId {
        SystemId::new("player.injury")
    }

    fn cadence(&self) -> Cadence {
        Cadence::Daily
    }
}

impl PlayerSystem for InjurySystem {
    fn run(
        &self,
        player: &mut Player,
        ctx: &PlayerTickContext<'_>,
        out: &mut PlayerResult,
    ) -> SystemOutcome {
        let medical = MedicalStaffQuality {
            physio: ctx.global().club_medical_quality(),
            sports_science: ctx.global().club_sports_science_quality(),
        };
        player.process_injury(
            out,
            ctx.date(),
            &medical,
            ctx.global().club.as_ref().map(|club| club.id),
        );
        SystemOutcome::new(0, 1)
    }
}

pub struct ConditionSystem;

impl SystemMeta for ConditionSystem {
    fn id(&self) -> SystemId {
        SystemId::new("player.condition")
    }

    fn cadence(&self) -> Cadence {
        Cadence::Daily
    }
}

impl PlayerSystem for ConditionSystem {
    fn run(
        &self,
        player: &mut Player,
        ctx: &PlayerTickContext<'_>,
        _out: &mut PlayerResult,
    ) -> SystemOutcome {
        player.recover_for_phase(ctx.date(), ctx.global().season_phase);
        SystemOutcome::new(0, 1)
    }
}

pub struct ReadinessSystem;

impl SystemMeta for ReadinessSystem {
    fn id(&self) -> SystemId {
        SystemId::new("player.readiness")
    }

    fn cadence(&self) -> Cadence {
        Cadence::Daily
    }
}

impl PlayerSystem for ReadinessSystem {
    fn run(
        &self,
        player: &mut Player,
        ctx: &PlayerTickContext<'_>,
        _out: &mut PlayerResult,
    ) -> SystemOutcome {
        player.process_match_readiness_decay(ctx.date());
        SystemOutcome::new(0, 1)
    }
}

pub struct MindSystem;

impl SystemMeta for MindSystem {
    fn id(&self) -> SystemId {
        SystemId::new("player.mind")
    }

    fn cadence(&self) -> Cadence {
        Cadence::Weekly
    }
}

impl PlayerSystem for MindSystem {
    fn run(
        &self,
        player: &mut Player,
        ctx: &PlayerTickContext<'_>,
        out: &mut PlayerResult,
    ) -> SystemOutcome {
        player.process_weekly_mind(
            ctx.global(),
            ctx.global().simulation.date,
            out,
            ctx.team_reputation(),
        );
        SystemOutcome::new(0, 1)
    }
}

pub struct DevelopmentSystem;

impl SystemMeta for DevelopmentSystem {
    fn id(&self) -> SystemId {
        SystemId::new("player.development")
    }

    fn cadence(&self) -> Cadence {
        Cadence::Weekly
    }
}

impl PlayerSystem for DevelopmentSystem {
    fn run(
        &self,
        player: &mut Player,
        ctx: &PlayerTickContext<'_>,
        _out: &mut PlayerResult,
    ) -> SystemOutcome {
        if !ctx.options().natural_development {
            return SystemOutcome::unchanged();
        }
        player.process_development(ctx.date());
        SystemOutcome::new(0, 1)
    }
}

pub struct LifeSystem;

impl SystemMeta for LifeSystem {
    fn id(&self) -> SystemId {
        SystemId::new("player.life")
    }

    fn cadence(&self) -> Cadence {
        Cadence::Weekly
    }
}

impl PlayerSystem for LifeSystem {
    fn run(
        &self,
        player: &mut Player,
        ctx: &PlayerTickContext<'_>,
        _out: &mut PlayerResult,
    ) -> SystemOutcome {
        player.process_weekly_life(ctx.global(), ctx.global().simulation.date);
        SystemOutcome::new(0, 1)
    }
}

pub struct ContractSystem;

impl SystemMeta for ContractSystem {
    fn id(&self) -> SystemId {
        SystemId::new("player.contract")
    }

    fn cadence(&self) -> Cadence {
        Cadence::Daily
    }
}

impl PlayerSystem for ContractSystem {
    fn run(
        &self,
        player: &mut Player,
        ctx: &PlayerTickContext<'_>,
        out: &mut PlayerResult,
    ) -> SystemOutcome {
        player.process_contract(out, ctx.global().simulation.date);
        SystemOutcome::new(0, 1)
    }
}

pub struct MailboxSystem;

impl SystemMeta for MailboxSystem {
    fn id(&self) -> SystemId {
        SystemId::new("player.mailbox")
    }

    fn cadence(&self) -> Cadence {
        Cadence::Daily
    }
}

impl PlayerSystem for MailboxSystem {
    fn run(
        &self,
        player: &mut Player,
        ctx: &PlayerTickContext<'_>,
        out: &mut PlayerResult,
    ) -> SystemOutcome {
        player.process_mailbox(out, ctx.date());
        SystemOutcome::new(0, 1)
    }
}

pub struct TransferDesireSystem;

impl SystemMeta for TransferDesireSystem {
    fn id(&self) -> SystemId {
        SystemId::new("player.transfer_desire")
    }

    fn cadence(&self) -> Cadence {
        Cadence::Daily
    }
}

impl PlayerSystem for TransferDesireSystem {
    fn run(
        &self,
        player: &mut Player,
        ctx: &PlayerTickContext<'_>,
        _out: &mut PlayerResult,
    ) -> SystemOutcome {
        if !player.may_seek_transfer(ctx.date()) {
            return SystemOutcome::unchanged();
        }
        let desire_ctx = TransferDesireContext::from_global(player, ctx.global());
        player.process_transfer_desire(ctx.date(), &desire_ctx);
        SystemOutcome::new(0, 1)
    }
}

pub struct AssuranceSystem;

impl SystemMeta for AssuranceSystem {
    fn id(&self) -> SystemId {
        SystemId::new("player.assurances")
    }

    fn cadence(&self) -> Cadence {
        Cadence::Daily
    }
}

impl PlayerSystem for AssuranceSystem {
    fn run(
        &self,
        player: &mut Player,
        _ctx: &PlayerTickContext<'_>,
        out: &mut PlayerResult,
    ) -> SystemOutcome {
        out.assurance_outcomes = player.claim_assurances(None);
        SystemOutcome::new(out.assurance_outcomes.len() as u32, 0)
    }
}

pub(crate) struct StandardPlayerSystems;

impl StandardPlayerSystems {
    pub(crate) fn systems() -> Vec<Box<dyn PlayerSystem>> {
        vec![
            Box::new(WorkloadSystem),
            Box::new(BirthdaySystem),
            Box::new(AssignmentExpirySystem),
            Box::new(TransferShockSystem),
            Box::new(InjurySystem),
            Box::new(ConditionSystem),
            Box::new(ReadinessSystem),
            Box::new(MindSystem),
            Box::new(DevelopmentSystem),
            Box::new(LifeSystem),
            Box::new(ContractSystem),
            Box::new(MailboxSystem),
            Box::new(TransferDesireSystem),
            Box::new(AssuranceSystem),
        ]
    }
}

#[cfg(test)]
mod player_tick_tests {
    use chrono::NaiveDate;

    use super::{PlayerSchedule, PlayerTickContext, PlayerTickOptions};
    use crate::PlayerResult;
    use crate::club::player::model::builder::PlayerBuilder;
    use crate::context::{GlobalContext, SimulationContext};
    use crate::shared::fullname::FullName;
    use crate::{
        PersonAttributes, PlayerAttributes, PlayerPosition, PlayerPositionType, PlayerPositions,
        PlayerSkills,
    };

    #[test]
    fn an_empty_player_schedule_returns_an_empty_outcome() {
        let date = NaiveDate::from_ymd_opt(2026, 6, 1).expect("valid date");
        let mut player = PlayerBuilder::new()
            .id(4)
            .full_name(FullName::new("P".to_string(), "Four".to_string()))
            .birth_date(NaiveDate::from_ymd_opt(2000, 1, 1).expect("valid date"))
            .country_id(1)
            .attributes(PersonAttributes::default())
            .skills(PlayerSkills::flat_for_ability(100))
            .positions(PlayerPositions {
                positions: vec![PlayerPosition {
                    position: PlayerPositionType::MidfielderCenter,
                    level: 20,
                }],
            })
            .player_attributes(PlayerAttributes {
                current_ability: 100,
                ..Default::default()
            })
            .build()
            .expect("player builds");
        let simulation = SimulationContext::new(date.and_hms_opt(0, 0, 0).expect("valid midnight"));
        let global = GlobalContext::new(simulation).with_club(1, "Player FC");
        let tick = PlayerTickContext::prepare(&player, global, PlayerTickOptions::new());
        let mut result = PlayerResult::new(player.id);
        let schedule = PlayerSchedule::new(Vec::new()).expect("empty schedule is valid");

        let trace = schedule.run(&mut player, &tick, &mut result);

        assert!(trace.is_empty());
        assert_eq!(result.player_id, 4);
    }
}

#[cfg(test)]
mod schedule_tests {
    use chrono::NaiveDate;

    use super::{PlayerSchedule, StandardPlayerSystems};
    use crate::system::{SystemId, TickCalendar};

    fn calendar(week: bool) -> TickCalendar {
        TickCalendar::new(
            NaiveDate::from_ymd_opt(2026, 6, 1).expect("valid date"),
            week,
            false,
            false,
        )
    }

    fn expected_all() -> Vec<SystemId> {
        vec![
            SystemId::new("player.workload"),
            SystemId::new("player.birthday"),
            SystemId::new("player.assignment_expiry"),
            SystemId::new("player.transfer_shock"),
            SystemId::new("player.injury"),
            SystemId::new("player.condition"),
            SystemId::new("player.readiness"),
            SystemId::new("player.mind"),
            SystemId::new("player.development"),
            SystemId::new("player.life"),
            SystemId::new("player.contract"),
            SystemId::new("player.mailbox"),
            SystemId::new("player.transfer_desire"),
            SystemId::new("player.assurances"),
        ]
    }

    #[test]
    fn the_standard_schedule_keeps_the_pipeline_order() {
        let schedule =
            PlayerSchedule::new(StandardPlayerSystems::systems()).expect("schedule is valid");

        assert_eq!(schedule.ids(), expected_all());
    }

    #[test]
    fn a_week_beginning_runs_daily_and_weekly_systems_in_order() {
        let schedule =
            PlayerSchedule::new(StandardPlayerSystems::systems()).expect("schedule is valid");

        assert_eq!(schedule.due_ids(&calendar(true)), expected_all());
        assert_eq!(
            schedule.due_ids(&calendar(false)),
            vec![
                SystemId::new("player.workload"),
                SystemId::new("player.birthday"),
                SystemId::new("player.assignment_expiry"),
                SystemId::new("player.transfer_shock"),
                SystemId::new("player.injury"),
                SystemId::new("player.condition"),
                SystemId::new("player.readiness"),
                SystemId::new("player.contract"),
                SystemId::new("player.mailbox"),
                SystemId::new("player.transfer_desire"),
                SystemId::new("player.assurances"),
            ]
        );
    }
}

#[cfg(test)]
mod systems_tests {
    use chrono::NaiveDate;

    use super::{DevelopmentSystem, PlayerSystem, PlayerTickContext, PlayerTickOptions};
    use crate::Player;
    use crate::PlayerResult;
    use crate::club::player::model::builder::PlayerBuilder;
    use crate::context::{GlobalContext, SimulationContext};
    use crate::shared::fullname::FullName;
    use crate::system::{SystemMeta, SystemOutcome};
    use crate::{
        PersonAttributes, PlayerAttributes, PlayerPosition, PlayerPositionType, PlayerPositions,
        PlayerSkills,
    };

    fn player() -> Player {
        PlayerBuilder::new()
            .id(1)
            .full_name(FullName::new("P".to_string(), "One".to_string()))
            .birth_date(NaiveDate::from_ymd_opt(2000, 1, 1).expect("valid date"))
            .country_id(1)
            .attributes(PersonAttributes::default())
            .skills(PlayerSkills::flat_for_ability(100))
            .positions(PlayerPositions {
                positions: vec![PlayerPosition {
                    position: PlayerPositionType::MidfielderCenter,
                    level: 20,
                }],
            })
            .player_attributes(PlayerAttributes {
                current_ability: 100,
                potential_ability: 150,
                ..Default::default()
            })
            .build()
            .expect("player builds")
    }

    #[test]
    fn the_development_option_skips_only_development() {
        let date = NaiveDate::from_ymd_opt(2026, 6, 1).expect("valid date");
        let mut player = player();
        let simulation = SimulationContext::new(date.and_hms_opt(0, 0, 0).expect("valid midnight"));
        let global = GlobalContext::new(simulation).with_club(1, "Player FC");
        let ctx = PlayerTickContext::prepare(
            &player,
            global,
            PlayerTickOptions::without_natural_development(),
        );
        let before = player.player_attributes.current_ability;
        let mut result = PlayerResult::new(player.id);

        let outcome = DevelopmentSystem.run(&mut player, &ctx, &mut result);

        assert_eq!(outcome, SystemOutcome::unchanged());
        assert_eq!(player.player_attributes.current_ability, before);
        assert_eq!(DevelopmentSystem.id().as_str(), "player.development");
    }
}

#[cfg(test)]
mod context_tests {
    use chrono::NaiveDate;

    use super::{PlayerTickContext, PlayerTickOptions, TickCalendar};
    use crate::club::player::model::builder::PlayerBuilder;
    use crate::context::{GlobalContext, SimulationContext};
    use crate::shared::fullname::FullName;
    use crate::{
        PersonAttributes, PlayerAttributes, PlayerPosition, PlayerPositionType, PlayerPositions,
        PlayerSkills,
    };

    #[test]
    fn prepare_reads_the_player_and_the_options() {
        let date = NaiveDate::from_ymd_opt(2026, 6, 1).expect("valid date");
        let player = PlayerBuilder::new()
            .id(9)
            .full_name(FullName::new("P".to_string(), "Nine".to_string()))
            .birth_date(NaiveDate::from_ymd_opt(2000, 1, 1).expect("valid date"))
            .country_id(1)
            .attributes(PersonAttributes::default())
            .skills(PlayerSkills::flat_for_ability(100))
            .positions(PlayerPositions {
                positions: vec![PlayerPosition {
                    position: PlayerPositionType::MidfielderCenter,
                    level: 20,
                }],
            })
            .player_attributes(PlayerAttributes {
                current_ability: 100,
                ..Default::default()
            })
            .build()
            .expect("player builds");
        let simulation = SimulationContext::new(date.and_hms_opt(0, 0, 0).expect("valid midnight"));
        let global = GlobalContext::new(simulation).with_club(1, "Player FC");

        let tick = PlayerTickContext::prepare(
            &player,
            global,
            PlayerTickOptions::without_natural_development(),
        );

        assert_eq!(tick.player_id(), 9);
        assert_eq!(tick.date(), date);
        assert_eq!(tick.calendar(), TickCalendar::new(date, true, true, false));
        assert!(!tick.options().natural_development);
    }
}
