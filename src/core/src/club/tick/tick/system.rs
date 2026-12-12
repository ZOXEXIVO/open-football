//! The club tick: entry point, result builder and ordered systems.
//!
//! [`ClubTick`] prepares once, runs [`ClubSchedule`] and finishes the result.
//! The schedule is the only place the order lives. Club-wide operations are
//! named systems with declared cadence and dependencies; the team, board and
//! academy still run as one parallel group, and finance, treasury, the
//! boardroom and the season reset run in the sequential phase.

use std::sync::OnceLock;

use chrono::NaiveDate;

use crate::Club;
use crate::Player;
use crate::TeamResult;
use crate::club::ClubResult;
use crate::club::LeagueStanding;
use crate::club::academy::result::ClubAcademyResult;
use crate::club::academy::{AcademySchedule, AcademyTickContext};
use crate::club::board::{BoardContext, BoardResult, BoardSchedule, BoardTickContext, FfpStatus};
use crate::club::finance::ClubFinanceResult;
use crate::club::news::ClubAffair;
use crate::club::player::model::result::PlayerCollectionResult;
use crate::club::tick::boardroom::context::StaffQualitySnapshot;
use crate::club::tick::squad::SquadSystem;
use crate::club::tick::{
    AcademyGraduationSystem, BudgetRecomputeSystem, CoachStateSystem, MONTHLY_FINANCE,
    ManagerJudgementAuditSystem, PhilosophyReviewSystem, TeamClauseSystem, WeeklyMindSystem,
};
use crate::context::GlobalContext;
use crate::system::{
    Cadence, SystemId, SystemMeta, SystemOutcome, SystemSchedule, SystemScheduleError, SystemTrace,
    TickCalendar, TickContext,
};
use crate::transfers::CompletedTransfer;

/// A system that runs against the whole club.
pub trait ClubSystem: SystemMeta + Send + Sync {
    fn run(
        &self,
        club: &mut Club,
        ctx: &ClubTickContext<'_>,
        out: &mut ClubTickResult,
    ) -> SystemOutcome;
}

/// Prepared inputs for a club tick.
///
/// The context is built once per tick and handed to systems read-only. A
/// system that needs mutable club state receives it separately, so a context
/// never becomes a second mutable view of the world.
pub struct ClubTickContext<'gc> {
    global: GlobalContext<'gc>,
    club_global: GlobalContext<'gc>,
    calendar: TickCalendar,
    board: BoardContext,
    table: LeagueStanding,
}

impl<'gc> ClubTickContext<'gc> {
    pub(crate) fn new(
        global: GlobalContext<'gc>,
        club_global: GlobalContext<'gc>,
        calendar: TickCalendar,
        board: BoardContext,
        table: LeagueStanding,
    ) -> Self {
        Self {
            global,
            club_global,
            calendar,
            board,
            table,
        }
    }

    pub(crate) fn global(&self) -> &GlobalContext<'gc> {
        &self.global
    }

    pub(crate) fn club_global(&self) -> &GlobalContext<'gc> {
        &self.club_global
    }

    pub fn calendar(&self) -> TickCalendar {
        self.calendar
    }

    pub fn date(&self) -> NaiveDate {
        self.calendar.date()
    }

    pub(crate) fn board(&self) -> &BoardContext {
        &self.board
    }

    pub fn table(&self) -> LeagueStanding {
        self.table
    }

    /// Build the club tick's inputs once. The original global context is kept
    /// for finance and board work; a club-scoped copy carries the facility,
    /// staff and reputation facts the team and academy passes read.
    pub(crate) fn prepare(club: &Club, ctx: GlobalContext<'gc>) -> Self {
        let date = ctx.simulation.date.date();
        let season = ctx
            .country
            .as_ref()
            .map(|country| country.season_dates)
            .unwrap_or_default();
        let calendar = TickCalendar::from_simulation(&ctx.simulation, &season);
        let board = club.board_context_for_tick(&ctx, date);
        let staff = club.compute_staff_qualities();
        let club_global = club.prepare_club_global(&ctx, &staff);
        let table = club_global
            .club
            .as_ref()
            .map(LeagueStanding::from_context)
            .unwrap_or_default();

        Self::new(ctx, club_global, calendar, board, table)
    }
}

impl TickContext for ClubTickContext<'_> {
    fn calendar(&self) -> TickCalendar {
        self.calendar
    }
}

impl Club {
    fn prepare_club_global<'gc>(
        &self,
        ctx: &GlobalContext<'gc>,
        staff: &StaffQualitySnapshot,
    ) -> GlobalContext<'gc> {
        let preserved = ctx.club.as_ref().cloned();
        let club_name = ctx.club.as_ref().map(|club| club.name).unwrap_or("");
        let mut club_global = ctx.with_club(self.id, club_name);

        if let Some(ref mut prepared) = club_global.club {
            let mut next = prepared
                .clone()
                .with_facilities(
                    self.facilities.training.multiplier(),
                    self.facilities.youth.multiplier(),
                    self.facilities.academy.multiplier(),
                    self.facilities.recruitment.multiplier(),
                )
                .with_staff_quality(staff.medical, staff.sports_science, staff.youth)
                .with_coach_scores(
                    staff.coach_technical,
                    staff.coach_mental,
                    staff.coach_fitness,
                    staff.coach_goalkeeping,
                )
                .with_pathway_reputation(self.academy.pathway_reputation)
                .with_development_lean(self.philosophy.development_lean());

            if let Some(previous) = preserved {
                next.promotion_until = previous.promotion_until;
                next = next
                    .with_league_position(
                        previous.league_position,
                        previous.league_size,
                        previous.total_league_matches,
                        previous.league_matches_played,
                    )
                    .with_main_league_tier(previous.main_league_tier)
                    .with_reputations(
                        previous.main_team_reputation,
                        previous.main_team_world_reputation,
                        previous.league_reputation,
                        previous.country_reputation,
                    );
            }

            *prepared = next;
        }

        club_global
    }

    fn board_context_for_tick(&self, ctx: &GlobalContext<'_>, date: NaiveDate) -> BoardContext {
        let country_economic_factor = ctx
            .country
            .as_ref()
            .map(|country| country.tv_revenue_multiplier)
            .unwrap_or(1.0);
        let country_price_level = ctx
            .country
            .as_ref()
            .map(|country| country.price_level)
            .unwrap_or(1.0);
        let (league_pos, league_sz, league_played, total_matches, league_tier) = ctx
            .club
            .as_ref()
            .map(|club| {
                (
                    club.league_position,
                    club.league_size,
                    club.league_matches_played,
                    club.total_league_matches,
                    club.main_league_tier,
                )
            })
            .unwrap_or((0, 0, 0, 0, 1));

        let mut board = self.build_board_context(
            country_economic_factor,
            country_price_level,
            league_played,
            date,
        );
        board.league_position = league_pos;
        board.league_size = league_sz;
        board.total_matches = total_matches;
        board.league_tier = league_tier.max(1);

        self.add_board_finance_signals(&mut board, ctx, date);
        self.add_board_league_distances(&mut board, league_pos, league_sz);
        self.add_board_supporter_mood(&mut board, league_pos, league_sz);
        board
    }

    fn add_board_finance_signals(
        &self,
        board: &mut BoardContext,
        ctx: &GlobalContext<'_>,
        date: NaiveDate,
    ) {
        // Annualised by funded months: in a world's first year the raw
        // trailing sums cover only the months lived so far, and budgets or
        // debt ratios sized off them read every young club as broke.
        board.trailing_annual_income = self.finance.estimated_annual_income(date);
        board.trailing_annual_outcome = self.finance.estimated_annual_outcome(date);
        // …and a figure that exists even before the first month closes, so
        // the ratios whose denominator is a year of revenue fail closed
        // instead of dividing by nothing.
        board.projected_annual_income = self.projected_annual_income(ctx, board.league_tier, date);
        board.ffp_status = if self.finance.is_ffp_breach(date) {
            FfpStatus::Breach
        } else if self.finance.is_ffp_watchlist(date) {
            FfpStatus::Watchlist
        } else {
            FfpStatus::Clean
        };

        // Derived finance signals for the board's component scoring.
        board.profit_loss_12m = board.trailing_annual_income - board.trailing_annual_outcome;
        let debt = (-board.balance).max(0) as f64;
        let revenue = board.trailing_annual_income.max(1) as f64;
        board.debt_ratio = (debt / revenue) as f32;
    }

    fn add_board_league_distances(&self, board: &mut BoardContext, league_pos: u8, league_sz: u8) {
        // League-position-relative distances (top-tier conventions: bottom
        // 3 relegate, top ~5 reach Europe / a playoff spot).
        if league_sz > 0 && league_pos > 0 {
            let relegation_edge = league_sz.saturating_sub(3);
            board.distance_to_relegation = relegation_edge as i16 - league_pos as i16 + 1;
            let europe_edge: u8 = 5.min(league_sz);
            board.distance_to_europe_or_playoff = league_pos as i16 - europe_edge as i16;
        }
    }

    fn add_board_supporter_mood(&self, board: &mut BoardContext, league_pos: u8, league_sz: u8) {
        // Attendance demand + supporter mood from recent form and standing.
        let win_ratio = self
            .teams
            .main()
            .map(|team| team.match_history.recent_wins_ratio(5))
            .unwrap_or(0.5);
        board.attendance_ratio = self.facilities.dynamic_attendance_multiplier(
            win_ratio,
            league_pos as u16,
            league_sz as u16,
        );
        let standing = if league_sz > 0 && league_pos > 0 {
            1.0 - (league_pos as f32 / league_sz as f32)
        } else {
            0.5
        };
        board.supporter_mood = (win_ratio * 0.55 + standing * 0.45).clamp(0.0, 1.0);
    }
}

/// The club tick orchestrator: prepare, run, finish.
pub struct ClubTick;

impl ClubTick {
    pub fn run(club: &mut Club, ctx: GlobalContext<'_>) -> ClubResult {
        Self::run_with_trace(club, ctx).0
    }

    /// Same tick, with the diagnostic trace returned to the caller. Game
    /// logic uses [`Self::run`]; tests and diagnostics use this.
    pub fn run_with_trace(club: &mut Club, ctx: GlobalContext<'_>) -> (ClubResult, SystemTrace) {
        let tick = ClubTickContext::prepare(club, ctx);
        let mut result = ClubTickResult::new(club.id);
        let trace = ClubSchedule::standard().run(club, &tick, &mut result);
        (result.finish(club), trace)
    }
}

/// The club tick's result builder.
///
/// Systems write their reports here; [`ClubTickResult::finish`] folds them
/// into the existing [`ClubResult`] and records tick-level affairs on the
/// club. No game logic reads this type after the tick has finished.
pub struct ClubTickResult {
    pub club_id: u32,
    pub finance: Option<ClubFinanceResult>,
    pub teams: Vec<TeamResult>,
    pub board: Option<BoardResult>,
    pub academy: Option<ClubAcademyResult>,
    pub academy_transfers: Vec<CompletedTransfer>,
    pub academy_released_players: Vec<Player>,
    affairs: Vec<(ClubAffair, NaiveDate)>,
}

impl ClubTickResult {
    pub fn new(club_id: u32) -> Self {
        Self {
            club_id,
            finance: None,
            teams: Vec::new(),
            board: None,
            academy: None,
            academy_transfers: Vec::new(),
            academy_released_players: Vec::new(),
            affairs: Vec::new(),
        }
    }

    /// File a dated affair the club diary should keep. The tick records it in
    /// [`Self::finish`], when the club is mutable again.
    pub fn record_affair(&mut self, affair: ClubAffair, date: NaiveDate) {
        self.affairs.push((affair, date));
    }

    pub fn finish(mut self, club: &mut Club) -> ClubResult {
        for (affair, date) in self.affairs.drain(..) {
            club.record_affair(affair, date);
        }
        let academy = self
            .academy
            .unwrap_or_else(|| ClubAcademyResult::new(PlayerCollectionResult::new(Vec::new())));
        let mut result = ClubResult::new(
            club.id,
            self.finance.unwrap_or_default(),
            self.teams,
            self.board.unwrap_or_default(),
            academy,
        );
        result.academy_transfers = self.academy_transfers;
        result.academy_released_players = self.academy_released_players;
        result
    }
}

/// The club's ordered system plan.
pub struct ClubSchedule {
    systems: SystemSchedule<Box<dyn ClubSystem>>,
}

impl ClubSchedule {
    pub fn new(systems: Vec<Box<dyn ClubSystem>>) -> Result<Self, SystemScheduleError> {
        Ok(Self {
            systems: SystemSchedule::new(systems)?,
        })
    }

    /// The standard tick, built once. Systems are stateless, so one plan is
    /// shared by every club.
    pub fn standard() -> &'static Self {
        static STANDARD: OnceLock<ClubSchedule> = OnceLock::new();
        STANDARD.get_or_init(|| {
            Self::new(StandardClubSystems::systems()).expect("standard club schedule is valid")
        })
    }

    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "trace and order tests read the plan")
    )]
    pub fn ids(&self) -> Vec<SystemId> {
        self.systems.iter().map(|system| system.id()).collect()
    }

    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "schedule order tests read the due plan")
    )]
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
}

const TEAMS_BOARD_ACADEMY: SystemId = SystemId::new("club.teams_board_academy");

pub struct FinanceSystem;

impl SystemMeta for FinanceSystem {
    fn id(&self) -> SystemId {
        SystemId::new("club.finance")
    }

    fn cadence(&self) -> Cadence {
        Cadence::Monthly
    }
}

impl ClubSystem for FinanceSystem {
    fn run(
        &self,
        club: &mut Club,
        ctx: &ClubTickContext<'_>,
        out: &mut ClubTickResult,
    ) -> SystemOutcome {
        out.finance = Some(club.finance.simulate(ctx.global()));
        SystemOutcome::new(0, 1)
    }
}

pub struct TeamsBoardAcademySystem;

impl SystemMeta for TeamsBoardAcademySystem {
    fn id(&self) -> SystemId {
        SystemId::new("club.teams_board_academy")
    }

    fn cadence(&self) -> Cadence {
        Cadence::Daily
    }
}

impl ClubSystem for TeamsBoardAcademySystem {
    fn run(
        &self,
        club: &mut Club,
        ctx: &ClubTickContext<'_>,
        out: &mut ClubTickResult,
    ) -> SystemOutcome {
        let club_global = ctx.club_global().clone();
        let teams_global = club_global.clone();
        let board_global = ctx.global().with_board_data(ctx.board().clone());
        let board_tick = BoardTickContext::prepare(board_global);
        let academy_tick = AcademyTickContext::prepare(club_global);
        let mut board_result = BoardResult::new();
        board_result.club_id = club.id;
        let mut academy_result = ClubAcademyResult::new(PlayerCollectionResult::new(Vec::new()));
        let teams = &mut club.teams;
        let board = &mut club.board;
        let academy = &mut club.academy;
        let (team_results, (board_result, academy_result)) = rayon::join(
            || teams.simulate(teams_global),
            || {
                BoardSchedule::standard().run(board, &board_tick, &mut board_result);
                AcademySchedule::standard().run(academy, &academy_tick, &mut academy_result);
                (board_result, academy_result)
            },
        );
        out.teams = team_results;
        out.board = Some(board_result);
        out.academy = Some(academy_result);
        SystemOutcome::new(0, 3)
    }
}

pub struct AcademyIntakeAffairSystem;

impl SystemMeta for AcademyIntakeAffairSystem {
    fn id(&self) -> SystemId {
        SystemId::new("club.academy_intake_affair")
    }

    fn cadence(&self) -> Cadence {
        Cadence::Daily
    }

    fn dependencies(&self) -> &'static [SystemId] {
        &[TEAMS_BOARD_ACADEMY]
    }
}

impl ClubSystem for AcademyIntakeAffairSystem {
    fn run(
        &self,
        _club: &mut Club,
        ctx: &ClubTickContext<'_>,
        out: &mut ClubTickResult,
    ) -> SystemOutcome {
        // Intake day. The academy takes boys in on one morning a year and
        // then the only evidence is a longer squad list, so the club writes
        // the day down while it still has a number.
        let Some(academy) = out.academy.as_ref() else {
            return SystemOutcome::unchanged();
        };
        if academy.intake == 0 {
            return SystemOutcome::unchanged();
        }
        out.record_affair(
            ClubAffair::AcademyIntake {
                count: academy.intake,
                golden: academy.golden_intake,
            },
            ctx.date(),
        );
        SystemOutcome::new(0, 1)
    }
}

pub struct OwnershipRefreshSystem;

impl SystemMeta for OwnershipRefreshSystem {
    fn id(&self) -> SystemId {
        SystemId::new("club.ownership_refresh")
    }

    fn cadence(&self) -> Cadence {
        Cadence::Daily
    }
}

impl ClubSystem for OwnershipRefreshSystem {
    fn run(
        &self,
        club: &mut Club,
        ctx: &ClubTickContext<'_>,
        _out: &mut ClubTickResult,
    ) -> SystemOutcome {
        club.refresh_ownership(ctx.date());
        SystemOutcome::new(0, 1)
    }
}

/// The monthly money pass, run through the treasury schedule.
pub struct MonthlyFinanceSystem;

impl SystemMeta for MonthlyFinanceSystem {
    fn id(&self) -> SystemId {
        MONTHLY_FINANCE
    }

    fn cadence(&self) -> Cadence {
        Cadence::Monthly
    }
}

impl ClubSystem for MonthlyFinanceSystem {
    fn run(
        &self,
        club: &mut Club,
        ctx: &ClubTickContext<'_>,
        out: &mut ClubTickResult,
    ) -> SystemOutcome {
        let money = club.process_monthly_finances(ctx, out);
        SystemOutcome::new(money.total_decisions(), money.total_state_changes())
    }
}

/// A new campaign opens: clear the season guards, recompute the mandate and
/// send every player to pre-season.
pub struct SeasonResetSystem;

impl SystemMeta for SeasonResetSystem {
    fn id(&self) -> SystemId {
        SystemId::new("club.season_reset")
    }

    fn cadence(&self) -> Cadence {
        Cadence::SeasonStart
    }
}

impl ClubSystem for SeasonResetSystem {
    fn run(
        &self,
        club: &mut Club,
        _ctx: &ClubTickContext<'_>,
        _out: &mut ClubTickResult,
    ) -> SystemOutcome {
        // A new campaign's trading starts from nothing, and so do the board's
        // one-shot guards on the money it may move. The budgets are then the
        // board's new mandate and nothing else.
        club.finance.season_fees.reset();
        club.board.budget_moves.on_new_season();
        club.recompute_budgets();

        Self::reset_players_for_pre_season(club);
        SystemOutcome::new(0, 1)
    }
}

impl SeasonResetSystem {
    /// A new season opens. Every player reports to pre-season; what that does
    /// to him is his own business.
    fn reset_players_for_pre_season(club: &mut Club) {
        for team in club.teams.teams.iter_mut() {
            for player in team.players.players.iter_mut() {
                player.on_pre_season();
            }
        }
    }
}

/// The current club tick, composed from the club-wide systems.
pub(crate) struct StandardClubSystems;

impl StandardClubSystems {
    pub(crate) fn systems() -> Vec<Box<dyn ClubSystem>> {
        vec![
            Box::new(FinanceSystem),
            Box::new(TeamsBoardAcademySystem),
            Box::new(AcademyIntakeAffairSystem),
            Box::new(CoachStateSystem),
            Box::new(OwnershipRefreshSystem),
            Box::new(WeeklyMindSystem),
            Box::new(ManagerJudgementAuditSystem),
            Box::new(MonthlyFinanceSystem),
            Box::new(BudgetRecomputeSystem),
            Box::new(TeamClauseSystem),
            Box::new(PhilosophyReviewSystem),
            Box::new(SeasonResetSystem),
            Box::new(AcademyGraduationSystem),
            Box::new(SquadSystem),
        ]
    }
}

#[cfg(test)]
mod result_tests {
    use chrono::NaiveDate;

    use super::ClubTickResult;
    use crate::club::academy::result::ClubAcademyResult;
    use crate::club::board::BoardResult;
    use crate::club::finance::ClubFinanceResult;
    use crate::club::news::ClubAffair;
    use crate::club::player::model::result::PlayerCollectionResult;
    use crate::shared::{Currency, CurrencyValue};
    use crate::transfers::deal::{CompletedTransfer, TransferType};
    use crate::transfers::tests::kit::TestClub;

    #[test]
    fn finish_maps_every_report_and_records_affairs() {
        let date = NaiveDate::from_ymd_opt(2026, 6, 1).expect("valid date");
        let mut club = TestClub::new(11).name("Result Club").build();
        let mut result = ClubTickResult::new(11);
        result.finance = Some(ClubFinanceResult::new().with_club(11));
        let mut board = BoardResult::new();
        board.club_id = 11;
        result.board = Some(board);
        result.academy = Some(ClubAcademyResult::new(PlayerCollectionResult::new(
            Vec::new(),
        )));
        result.academy_transfers.push(CompletedTransfer::new(
            7,
            "Prospect".to_string(),
            11,
            110,
            "Youth".to_string(),
            11,
            "First".to_string(),
            date,
            CurrencyValue::new(0.0, Currency::Usd),
            TransferType::Free,
        ));
        result.record_affair(
            ClubAffair::AcademyIntake {
                count: 3,
                golden: true,
            },
            date,
        );

        let finished = result.finish(&mut club);

        assert_eq!(finished.club_id, 11);
        assert_eq!(finished.finance.club_id, 11);
        assert_eq!(finished.board.club_id, 11);
        assert_eq!(finished.academy.intake, 0);
        assert_eq!(finished.academy_transfers.len(), 1);
        assert!(finished.teams.is_empty());
        assert!(finished.academy_released_players.is_empty());
        assert_eq!(
            club.affairs
                .between(date, date.succ_opt().expect("next day"))
                .count(),
            1
        );
    }
}

#[cfg(test)]
mod schedule_tests {
    use chrono::NaiveDate;

    use super::{
        ClubSchedule, ClubSystem, ClubTick, ClubTickContext, ClubTickResult, StandardClubSystems,
    };
    use crate::Club;
    use crate::club::player::tick::{PlayerTick, PlayerTickOptions};
    use crate::club::team::tick::TeamTick;
    use crate::context::{GlobalContext, SimulationContext};
    use crate::system::{Cadence, SystemId, SystemMeta, SystemOutcome, SystemTrace, TickCalendar};
    use crate::transfers::tests::kit::{TestClub, TestPlayer};

    struct FakeA;
    struct FakeB;

    const FAKE_A: SystemId = SystemId::new("fake.a");

    impl SystemMeta for FakeA {
        fn id(&self) -> SystemId {
            SystemId::new("fake.a")
        }

        fn cadence(&self) -> Cadence {
            Cadence::Daily
        }
    }

    impl ClubSystem for FakeA {
        fn run(
            &self,
            _club: &mut Club,
            _ctx: &ClubTickContext<'_>,
            _out: &mut ClubTickResult,
        ) -> SystemOutcome {
            SystemOutcome::new(1, 2)
        }
    }

    impl SystemMeta for FakeB {
        fn id(&self) -> SystemId {
            SystemId::new("fake.b")
        }

        fn cadence(&self) -> Cadence {
            Cadence::Daily
        }

        fn dependencies(&self) -> &'static [SystemId] {
            &[FAKE_A]
        }
    }

    impl ClubSystem for FakeB {
        fn run(
            &self,
            _club: &mut Club,
            _ctx: &ClubTickContext<'_>,
            _out: &mut ClubTickResult,
        ) -> SystemOutcome {
            SystemOutcome::new(0, 1)
        }
    }

    #[test]
    fn a_partial_schedule_traces_its_order_and_counts() {
        let date = NaiveDate::from_ymd_opt(2026, 6, 1).expect("valid date");
        let mut club = TestClub::new(31).build();
        let simulation = SimulationContext::new(date.and_hms_opt(0, 0, 0).expect("valid midnight"));
        let global = GlobalContext::new(simulation).with_club(31, "Schedule FC");
        let tick = ClubTickContext::prepare(&club, global);
        let mut out = ClubTickResult::new(31);
        let schedule =
            ClubSchedule::new(vec![Box::new(FakeA), Box::new(FakeB)]).expect("plan is valid");

        let trace = schedule.run(&mut club, &tick, &mut out);

        assert_eq!(trace.total_decisions(), 1);
        assert_eq!(trace.total_state_changes(), 3);
        assert_eq!(trace.reports()[0].order, 0);
        assert_eq!(trace.reports()[1].order, 1);
    }

    #[test]
    fn the_standard_schedule_keeps_the_old_order() {
        let schedule =
            ClubSchedule::new(StandardClubSystems::systems()).expect("standard schedule is valid");

        assert_eq!(
            schedule.ids(),
            vec![
                SystemId::new("club.finance"),
                SystemId::new("club.teams_board_academy"),
                SystemId::new("club.academy_intake_affair"),
                SystemId::new("club.coach_state"),
                SystemId::new("club.ownership_refresh"),
                SystemId::new("club.weekly_mind"),
                SystemId::new("club.manager_judgement_audit"),
                SystemId::new("club.monthly_finance"),
                SystemId::new("club.budget_recompute"),
                SystemId::new("club.team_clauses"),
                SystemId::new("club.philosophy_review"),
                SystemId::new("club.season_reset"),
                SystemId::new("club.academy_graduation"),
                SystemId::new("club.squad"),
            ]
        );
    }

    #[test]
    fn the_operations_plan_is_gated_by_the_calendar() {
        let schedule =
            ClubSchedule::new(StandardClubSystems::systems()).expect("standard schedule is valid");
        let date = NaiveDate::from_ymd_opt(2026, 6, 1).expect("valid date");
        let due = |week: bool, month: bool, season: bool| {
            schedule
                .due_ids(&TickCalendar::new(date, week, month, season))
                .into_iter()
                .map(|id| id.as_str())
                .collect::<Vec<_>>()
        };

        assert_eq!(
            due(false, false, false),
            vec![
                "club.teams_board_academy",
                "club.academy_intake_affair",
                "club.ownership_refresh",
                "club.squad",
            ]
        );
        assert_eq!(
            due(true, false, false),
            vec![
                "club.teams_board_academy",
                "club.academy_intake_affair",
                "club.coach_state",
                "club.ownership_refresh",
                "club.weekly_mind",
                "club.squad",
            ]
        );
        assert_eq!(
            due(false, true, false),
            vec![
                "club.finance",
                "club.teams_board_academy",
                "club.academy_intake_affair",
                "club.coach_state",
                "club.ownership_refresh",
                "club.manager_judgement_audit",
                "club.monthly_finance",
                "club.budget_recompute",
                "club.team_clauses",
                "club.philosophy_review",
                "club.squad",
            ]
        );
        assert_eq!(
            due(false, true, true),
            vec![
                "club.finance",
                "club.teams_board_academy",
                "club.academy_intake_affair",
                "club.coach_state",
                "club.ownership_refresh",
                "club.manager_judgement_audit",
                "club.monthly_finance",
                "club.budget_recompute",
                "club.team_clauses",
                "club.philosophy_review",
                "club.season_reset",
                "club.academy_graduation",
                "club.squad",
            ]
        );
    }

    #[test]
    fn the_month_opens_before_the_operations_pass_bills_it() {
        let schedule =
            ClubSchedule::new(StandardClubSystems::systems()).expect("standard schedule is valid");
        let ids = schedule.ids();
        let position = |id: &str| {
            ids.iter()
                .position(|entry| entry.as_str() == id)
                .expect("system is registered")
        };

        assert!(position("club.finance") < position("club.monthly_finance"));
        assert!(position("club.monthly_finance") < position("club.budget_recompute"));
        assert!(position("club.budget_recompute") < position("club.season_reset"));
        assert!(position("club.season_reset") < position("club.squad"));
    }

    #[test]
    fn one_club_tick_traces_club_team_and_player_scopes_in_order() {
        let date = NaiveDate::from_ymd_opt(2026, 6, 1).expect("valid date");
        let mut club = TestClub::new(51)
            .players(vec![TestPlayer::new(1).on(date).age(25).build()])
            .build();
        let simulation = SimulationContext::new(date.and_hms_opt(0, 0, 0).expect("valid midnight"));
        let global = GlobalContext::new(simulation).with_club(51, "Scope FC");

        let (_, club_trace) = ClubTick::run_with_trace(&mut club, global.clone());
        let team = &mut club.teams.teams[0];
        let (_, team_trace) = TeamTick::run_with_trace(team, global.with_team(team.id));
        let player = &mut team.players.players[0];
        let (_, player_trace) =
            PlayerTick::run_with_trace(player, global.with_team(team.id), PlayerTickOptions::new());

        let scope = |trace: &SystemTrace| {
            trace
                .ids()
                .next()
                .and_then(|id| id.as_str().split('.').next())
                .unwrap_or("")
                .to_string()
        };
        assert_eq!(scope(&club_trace), "club");
        assert_eq!(scope(&team_trace), "team");
        assert_eq!(scope(&player_trace), "player");
    }
}

#[cfg(test)]
mod context_tests {
    use chrono::NaiveDate;

    use super::{ClubTickContext, TickCalendar};
    use crate::club::LeagueStanding;
    use crate::club::board::BoardContext;
    use crate::context::{GlobalContext, SimulationContext};
    use crate::transfers::tests::kit::TestClub;

    #[test]
    fn prepare_matches_the_values_the_inline_tick_built() {
        let date = NaiveDate::from_ymd_opt(2026, 6, 1).expect("valid date");
        let club = TestClub::new(21)
            .name("Prepared FC")
            .reputation(6_500)
            .build();
        let simulation = SimulationContext::new(date.and_hms_opt(0, 0, 0).expect("valid midnight"));
        let global = GlobalContext::new(simulation).with_club(21, "Prepared FC");

        let prepared = ClubTickContext::prepare(&club, global);

        assert_eq!(prepared.date(), date);
        assert_eq!(prepared.global().simulation.date.date(), date);
        assert_eq!(
            prepared.calendar(),
            TickCalendar::new(date, true, true, false)
        );
        let club_context = prepared
            .club_global()
            .club
            .as_ref()
            .expect("prepared club context");
        assert_eq!(club_context.id, 21);
        assert_eq!(
            club_context.training_facility_quality,
            club.facilities.training.multiplier()
        );
        assert_eq!(prepared.board().league_position, 0);
    }

    #[test]
    fn the_context_is_read_only_about_the_board_and_the_table() {
        let date = NaiveDate::from_ymd_opt(2026, 6, 1).expect("valid date");
        let context = ClubTickContext::new(
            GlobalContext::new(SimulationContext::new(
                date.and_hms_opt(0, 0, 0).expect("valid midnight"),
            ))
            .with_club(7, "Minimal"),
            GlobalContext::new(SimulationContext::new(
                date.and_hms_opt(0, 0, 0).expect("valid midnight"),
            ))
            .with_club(7, "Minimal"),
            TickCalendar::new(date, true, true, false),
            BoardContext::new(),
            LeagueStanding::default(),
        );

        assert_eq!(context.date(), date);
        assert!(context.calendar().is_week_beginning());
        assert!(context.calendar().is_month_beginning());
        assert_eq!(context.global().club.as_ref().map(|club| club.id), Some(7));
    }
}
