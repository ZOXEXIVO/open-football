//! The board's day as an ordered schedule.
//!
//! Each responsibility in [`super::ClubBoard::simulate`] is its own named
//! system with a declared cadence. [`BoardSchedule`] is the only place the
//! order lives; the board reads a [`BoardTickContext`] snapshot and writes a
//! [`BoardResult`], so the daily pass stays parallel-safe.

use std::sync::OnceLock;

use chrono::NaiveDate;

use crate::club::board::context::BoardContext;
use crate::club::board::result::BoardResult;
use crate::context::GlobalContext;
use crate::system::{
    Cadence, SystemId, SystemMeta, SystemOutcome, SystemSchedule, SystemScheduleError, SystemTrace,
    TickCalendar, TickContext,
};

use super::ClubBoard;

/// A system that runs against one board.
pub trait BoardSystem: SystemMeta + Send + Sync {
    fn run(
        &self,
        board: &mut ClubBoard,
        ctx: &BoardTickContext<'_>,
        out: &mut BoardResult,
    ) -> SystemOutcome;
}

/// Prepared inputs for a board tick.
///
/// The context owns the club-scoped global context (including the
/// [`BoardContext`] the club assembled) and the calendar built from the same
/// simulation date, so every board system reads one answer.
pub struct BoardTickContext<'gc> {
    global: GlobalContext<'gc>,
    calendar: TickCalendar,
}

impl<'gc> BoardTickContext<'gc> {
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

    pub fn board(&self) -> Option<&BoardContext> {
        self.global.board.as_ref()
    }

    pub fn club_id(&self) -> u32 {
        self.global.club.as_ref().map(|club| club.id).unwrap_or(0)
    }
}

impl TickContext for BoardTickContext<'_> {
    // The simulation consumes the result and discards the system reports.
    fn trace_systems(&self) -> bool {
        cfg!(feature = "profile-simulation")
    }

    fn calendar(&self) -> TickCalendar {
        self.calendar
    }
}

/// The board's ordered system plan.
pub struct BoardSchedule {
    systems: SystemSchedule<Box<dyn BoardSystem>>,
}

impl BoardSchedule {
    pub fn new(systems: Vec<Box<dyn BoardSystem>>) -> Result<Self, SystemScheduleError> {
        Ok(Self {
            systems: SystemSchedule::new(systems)?,
        })
    }

    pub fn standard() -> &'static Self {
        static STANDARD: OnceLock<BoardSchedule> = OnceLock::new();
        STANDARD.get_or_init(|| {
            Self::new(StandardBoardSystems::systems()).expect("standard board schedule is valid")
        })
    }

    pub fn ids(&self) -> Vec<SystemId> {
        self.systems.iter().map(|system| system.id()).collect()
    }

    pub fn run(
        &self,
        board: &mut ClubBoard,
        ctx: &BoardTickContext<'_>,
        out: &mut BoardResult,
    ) -> SystemTrace {
        self.systems
            .run_with(board, ctx, out, |system, board, ctx, out| {
                system.run(board, ctx, out)
            })
    }
}

const INCOME_READ: SystemId = SystemId::new("board.income_read");
const PERSONALITY: SystemId = SystemId::new("board.personality");
const TARGETS_BOOTSTRAP: SystemId = SystemId::new("board.targets_bootstrap");
const DIRECTOR_ELECTION: SystemId = SystemId::new("board.director_election");
const SEASON_START: SystemId = SystemId::new("board.season_start");
const MONTHLY_REVIEW: SystemId = SystemId::new("board.monthly_review");

/// Bank the finance figures the board is about to judge the club on.
pub struct BoardIncomeReadSystem;

impl SystemMeta for BoardIncomeReadSystem {
    fn id(&self) -> SystemId {
        INCOME_READ
    }

    fn cadence(&self) -> Cadence {
        Cadence::Daily
    }
}

impl BoardSystem for BoardIncomeReadSystem {
    fn run(
        &self,
        board: &mut ClubBoard,
        ctx: &BoardTickContext<'_>,
        _out: &mut BoardResult,
    ) -> SystemOutcome {
        let Some(board_ctx) = ctx.board() else {
            return SystemOutcome::unchanged();
        };
        board.record_income_read(board_ctx);
        SystemOutcome::new(0, 1)
    }
}

/// Derive ownership, chairman and opening vision once, from club signals.
pub struct BoardPersonalitySystem;

impl SystemMeta for BoardPersonalitySystem {
    fn id(&self) -> SystemId {
        PERSONALITY
    }

    fn cadence(&self) -> Cadence {
        Cadence::Daily
    }

    fn dependencies(&self) -> &'static [SystemId] {
        &[INCOME_READ]
    }
}

impl BoardSystem for BoardPersonalitySystem {
    fn run(
        &self,
        board: &mut ClubBoard,
        ctx: &BoardTickContext<'_>,
        _out: &mut BoardResult,
    ) -> SystemOutcome {
        if board.personality_initialized {
            return SystemOutcome::unchanged();
        }
        let Some(board_ctx) = ctx.board() else {
            return SystemOutcome::unchanged();
        };
        board.bootstrap_personality(board_ctx, ctx.club_id());
        SystemOutcome::new(0, 1)
    }
}

/// Give every club a mandate from its first tick, not its first season.
pub struct BoardTargetsBootstrapSystem;

impl SystemMeta for BoardTargetsBootstrapSystem {
    fn id(&self) -> SystemId {
        TARGETS_BOOTSTRAP
    }

    fn cadence(&self) -> Cadence {
        Cadence::Daily
    }

    fn dependencies(&self) -> &'static [SystemId] {
        &[PERSONALITY]
    }
}

impl BoardSystem for BoardTargetsBootstrapSystem {
    fn run(
        &self,
        board: &mut ClubBoard,
        ctx: &BoardTickContext<'_>,
        _out: &mut BoardResult,
    ) -> SystemOutcome {
        let Some(board_ctx) = ctx.board() else {
            return SystemOutcome::unchanged();
        };
        let bootstrap = board.season_targets.is_none();
        if bootstrap {
            board.calculate_season_targets(board_ctx);
        }
        if let Some(targets) = &board.season_targets {
            board.project.observe(
                board_ctx,
                targets,
                board.vision.youth_focus,
                board.vision.long_term_goal,
            );
        }
        if bootstrap {
            SystemOutcome::new(0, 1)
        } else {
            SystemOutcome::unchanged()
        }
    }
}

/// Fill the boardroom's own offices and retire the men whose deals expired.
pub struct BoardDirectorElectionSystem;

impl SystemMeta for BoardDirectorElectionSystem {
    fn id(&self) -> SystemId {
        DIRECTOR_ELECTION
    }

    fn cadence(&self) -> Cadence {
        Cadence::Daily
    }

    fn dependencies(&self) -> &'static [SystemId] {
        &[TARGETS_BOOTSTRAP]
    }
}

impl BoardSystem for BoardDirectorElectionSystem {
    fn run(
        &self,
        board: &mut ClubBoard,
        ctx: &BoardTickContext<'_>,
        _out: &mut BoardResult,
    ) -> SystemOutcome {
        let simulation = &ctx.global().simulation;
        let mut changed = false;
        if board.director.is_none() {
            board.run_director_election(simulation);
            changed = true;
        }
        if board.sport_director.is_none() {
            board.run_sport_director_election(simulation);
            changed = true;
        }
        // The expiry flags are read by the boardroom's own reporting; keep
        // the same probe the inline tick made.
        if simulation.check_contract_expiration() {
            let _ = board.is_director_contract_expiring(simulation);
            let _ = board.is_sport_director_contract_expiring(simulation);
        }
        if changed {
            SystemOutcome::new(0, 1)
        } else {
            SystemOutcome::unchanged()
        }
    }
}

/// A new campaign: targets, vision reckoning, owner top-up and facilities.
pub struct BoardSeasonStartSystem;

impl SystemMeta for BoardSeasonStartSystem {
    fn id(&self) -> SystemId {
        SEASON_START
    }

    fn cadence(&self) -> Cadence {
        Cadence::SeasonStart
    }

    fn dependencies(&self) -> &'static [SystemId] {
        &[DIRECTOR_ELECTION]
    }
}

impl BoardSystem for BoardSeasonStartSystem {
    fn run(
        &self,
        board: &mut ClubBoard,
        ctx: &BoardTickContext<'_>,
        out: &mut BoardResult,
    ) -> SystemOutcome {
        let Some(board_ctx) = ctx.board() else {
            return SystemOutcome::unchanged();
        };
        board.run_season_start(board_ctx, ctx.date(), out);
        SystemOutcome::new(0, 1)
    }
}

/// The monthly performance review, takeover watch and promise reckoning.
pub struct BoardMonthlyReviewSystem;

impl SystemMeta for BoardMonthlyReviewSystem {
    fn id(&self) -> SystemId {
        MONTHLY_REVIEW
    }

    fn cadence(&self) -> Cadence {
        Cadence::Monthly
    }

    fn dependencies(&self) -> &'static [SystemId] {
        &[SEASON_START]
    }
}

impl BoardSystem for BoardMonthlyReviewSystem {
    fn run(
        &self,
        board: &mut ClubBoard,
        ctx: &BoardTickContext<'_>,
        out: &mut BoardResult,
    ) -> SystemOutcome {
        if let Some(board_ctx) = ctx.board() {
            board.run_monthly_review(board_ctx, ctx.date(), out);
        }
        if !ctx.calendar().is_season_start() {
            board.season_month_index = board.season_month_index.saturating_add(1);
        }
        SystemOutcome::new(0, 1)
    }
}

/// Ask the result stage to confirm a permanent appointment once the search
/// window has elapsed.
pub struct ManagerSearchSignalSystem;

impl SystemMeta for ManagerSearchSignalSystem {
    fn id(&self) -> SystemId {
        SystemId::new("board.manager_search_signal")
    }

    fn cadence(&self) -> Cadence {
        Cadence::Daily
    }

    fn dependencies(&self) -> &'static [SystemId] {
        &[MONTHLY_REVIEW]
    }
}

impl BoardSystem for ManagerSearchSignalSystem {
    fn run(
        &self,
        board: &mut ClubBoard,
        ctx: &BoardTickContext<'_>,
        out: &mut BoardResult,
    ) -> SystemOutcome {
        board.signal_manager_search_due(ctx.date(), out);
        SystemOutcome::new(0, 1)
    }
}

pub(crate) struct StandardBoardSystems;

impl StandardBoardSystems {
    pub(crate) fn systems() -> Vec<Box<dyn BoardSystem>> {
        vec![
            Box::new(BoardIncomeReadSystem),
            Box::new(BoardPersonalitySystem),
            Box::new(BoardTargetsBootstrapSystem),
            Box::new(BoardDirectorElectionSystem),
            Box::new(BoardSeasonStartSystem),
            Box::new(BoardMonthlyReviewSystem),
            Box::new(ManagerSearchSignalSystem),
        ]
    }
}

#[cfg(test)]
mod schedule_tests {
    use chrono::NaiveDate;

    use super::{BoardSchedule, StandardBoardSystems};
    use crate::system::{SystemId, TickCalendar};

    fn date() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 6, 1).expect("valid date")
    }

    fn due_ids(calendar: TickCalendar) -> Vec<SystemId> {
        let schedule = BoardSchedule::new(StandardBoardSystems::systems())
            .expect("standard board schedule is valid");
        schedule
            .systems
            .due(&calendar)
            .map(|system| system.id())
            .collect()
    }

    #[test]
    fn the_standard_schedule_lists_the_board_in_declared_order() {
        let schedule = BoardSchedule::new(StandardBoardSystems::systems())
            .expect("standard board schedule is valid");

        assert_eq!(
            schedule.ids(),
            vec![
                SystemId::new("board.income_read"),
                SystemId::new("board.personality"),
                SystemId::new("board.targets_bootstrap"),
                SystemId::new("board.director_election"),
                SystemId::new("board.season_start"),
                SystemId::new("board.monthly_review"),
                SystemId::new("board.manager_search_signal"),
            ]
        );
    }

    #[test]
    fn a_plain_day_runs_only_the_daily_board_systems() {
        assert_eq!(
            due_ids(TickCalendar::new(date(), false, false, false)),
            vec![
                SystemId::new("board.income_read"),
                SystemId::new("board.personality"),
                SystemId::new("board.targets_bootstrap"),
                SystemId::new("board.director_election"),
                SystemId::new("board.manager_search_signal"),
            ]
        );
    }

    #[test]
    fn a_month_beginning_adds_the_review_before_the_search_signal() {
        assert_eq!(
            due_ids(TickCalendar::new(date(), false, true, false)),
            vec![
                SystemId::new("board.income_read"),
                SystemId::new("board.personality"),
                SystemId::new("board.targets_bootstrap"),
                SystemId::new("board.director_election"),
                SystemId::new("board.monthly_review"),
                SystemId::new("board.manager_search_signal"),
            ]
        );
    }

    #[test]
    fn a_season_start_adds_the_season_review_before_the_monthly_one() {
        assert_eq!(
            due_ids(TickCalendar::new(date(), false, true, true)),
            vec![
                SystemId::new("board.income_read"),
                SystemId::new("board.personality"),
                SystemId::new("board.targets_bootstrap"),
                SystemId::new("board.director_election"),
                SystemId::new("board.season_start"),
                SystemId::new("board.monthly_review"),
                SystemId::new("board.manager_search_signal"),
            ]
        );
    }
}
