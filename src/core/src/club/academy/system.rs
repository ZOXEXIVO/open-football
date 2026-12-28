//! The academy's day as an ordered schedule.
//!
//! The per-prospect player pass, pathway review, training, annual intake and
//! minimum-player top-up each get a named system with a declared cadence.
//! [`AcademySchedule`] is the only place their order lives.

use std::sync::OnceLock;

use chrono::NaiveDate;

use crate::club::academy::academy::ClubAcademy;
use crate::club::academy::result::ClubAcademyResult;
use crate::club::player::tick::PlayerTickOptions;
use crate::context::GlobalContext;
use crate::system::{
    Cadence, SystemId, SystemMeta, SystemOutcome, SystemSchedule, SystemScheduleError, SystemTrace,
    TickCalendar, TickContext,
};

/// A system that runs against one academy.
pub trait AcademySystem: SystemMeta + Send + Sync {
    fn run(
        &self,
        academy: &mut ClubAcademy,
        ctx: &AcademyTickContext<'_>,
        out: &mut ClubAcademyResult,
    ) -> SystemOutcome;
}

/// Prepared inputs for an academy tick.
///
/// The context owns the club-scoped global context and one calendar, so every
/// academy system reads the same day.
pub struct AcademyTickContext<'gc> {
    global: GlobalContext<'gc>,
    calendar: TickCalendar,
}

impl<'gc> AcademyTickContext<'gc> {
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
}

impl TickContext for AcademyTickContext<'_> {
    // The simulation consumes the result and discards the system reports.
    fn trace_systems(&self) -> bool {
        cfg!(feature = "profile-simulation")
    }

    fn calendar(&self) -> TickCalendar {
        self.calendar
    }
}

/// The academy's ordered system plan.
pub struct AcademySchedule {
    systems: SystemSchedule<Box<dyn AcademySystem>>,
}

impl AcademySchedule {
    pub fn new(systems: Vec<Box<dyn AcademySystem>>) -> Result<Self, SystemScheduleError> {
        Ok(Self {
            systems: SystemSchedule::new(systems)?,
        })
    }

    pub fn standard() -> &'static Self {
        static STANDARD: OnceLock<AcademySchedule> = OnceLock::new();
        STANDARD.get_or_init(|| {
            Self::new(StandardAcademySystems::systems())
                .expect("standard academy schedule is valid")
        })
    }

    pub fn ids(&self) -> Vec<SystemId> {
        self.systems.iter().map(|system| system.id()).collect()
    }

    pub fn run(
        &self,
        academy: &mut ClubAcademy,
        ctx: &AcademyTickContext<'_>,
        out: &mut ClubAcademyResult,
    ) -> SystemTrace {
        self.systems
            .run_with(academy, ctx, out, |system, academy, ctx, out| {
                system.run(academy, ctx, out)
            })
    }
}

const PROSPECT: SystemId = SystemId::new("academy.prospect");
const PATHWAY_REVIEW: SystemId = SystemId::new("academy.pathway_review");
const TRAINING: SystemId = SystemId::new("academy.training");
const INTAKE: SystemId = SystemId::new("academy.intake");
const MINIMUM_PLAYERS: SystemId = SystemId::new("academy.minimum_players");

/// Every prospect's own lifecycle, with natural development left to training.
pub struct AcademyProspectSystem;

impl SystemMeta for AcademyProspectSystem {
    fn id(&self) -> SystemId {
        PROSPECT
    }

    fn cadence(&self) -> Cadence {
        Cadence::Daily
    }
}

impl AcademySystem for AcademyProspectSystem {
    fn run(
        &self,
        academy: &mut ClubAcademy,
        ctx: &AcademyTickContext<'_>,
        out: &mut ClubAcademyResult,
    ) -> SystemOutcome {
        out.players = academy.players.simulate_with_options(
            ctx.global(),
            PlayerTickOptions::without_natural_development(),
        );
        SystemOutcome::new(0, 1)
    }
}

/// Monthly review of the pathway's health, reputation and recruitment needs.
pub struct AcademyPathwayReviewSystem;

impl SystemMeta for AcademyPathwayReviewSystem {
    fn id(&self) -> SystemId {
        PATHWAY_REVIEW
    }

    fn cadence(&self) -> Cadence {
        Cadence::Monthly
    }
}

impl AcademySystem for AcademyPathwayReviewSystem {
    fn run(
        &self,
        academy: &mut ClubAcademy,
        ctx: &AcademyTickContext<'_>,
        _out: &mut ClubAcademyResult,
    ) -> SystemOutcome {
        academy.run_pathway_review(ctx.global());
        SystemOutcome::new(0, 1)
    }
}

/// The weekly academy training that drives prospect development.
pub struct AcademyTrainingSystem;

impl SystemMeta for AcademyTrainingSystem {
    fn id(&self) -> SystemId {
        TRAINING
    }

    fn cadence(&self) -> Cadence {
        Cadence::Weekly
    }
}

impl AcademySystem for AcademyTrainingSystem {
    fn run(
        &self,
        academy: &mut ClubAcademy,
        ctx: &AcademyTickContext<'_>,
        _out: &mut ClubAcademyResult,
    ) -> SystemOutcome {
        for prospect in &mut academy.players.players {
            prospect.process_development(ctx.date());
        }
        academy.train_academy_players(ctx.global());
        SystemOutcome::new(0, 1)
    }
}

/// The annual intake: one morning a year, gated by the academy's own clock.
pub struct AcademyIntakeSystem;

impl SystemMeta for AcademyIntakeSystem {
    fn id(&self) -> SystemId {
        INTAKE
    }

    fn cadence(&self) -> Cadence {
        Cadence::Daily
    }

    fn dependencies(&self) -> &'static [SystemId] {
        &[PATHWAY_REVIEW]
    }
}

impl AcademySystem for AcademyIntakeSystem {
    fn run(
        &self,
        academy: &mut ClubAcademy,
        ctx: &AcademyTickContext<'_>,
        out: &mut ClubAcademyResult,
    ) -> SystemOutcome {
        let produced = academy.produce_youth_players(ctx.global().clone());
        out.intake = produced.players.len() as u16;
        out.golden_intake = produced.golden;
        let intake = produced.players.len();
        for player in produced.players {
            academy.players.add(player);
        }
        SystemOutcome::new(0, intake as u32)
    }
}

/// Keep the academy at its configured floor with paced trialists.
pub struct AcademyMinimumPlayersSystem;

impl SystemMeta for AcademyMinimumPlayersSystem {
    fn id(&self) -> SystemId {
        MINIMUM_PLAYERS
    }

    fn cadence(&self) -> Cadence {
        Cadence::Daily
    }

    fn dependencies(&self) -> &'static [SystemId] {
        &[INTAKE]
    }
}

impl AcademySystem for AcademyMinimumPlayersSystem {
    fn run(
        &self,
        academy: &mut ClubAcademy,
        ctx: &AcademyTickContext<'_>,
        _out: &mut ClubAcademyResult,
    ) -> SystemOutcome {
        academy.ensure_minimum_players(ctx.global().clone());
        SystemOutcome::new(0, 1)
    }
}

pub(crate) struct StandardAcademySystems;

impl StandardAcademySystems {
    pub(crate) fn systems() -> Vec<Box<dyn AcademySystem>> {
        vec![
            Box::new(AcademyProspectSystem),
            Box::new(AcademyPathwayReviewSystem),
            Box::new(AcademyTrainingSystem),
            Box::new(AcademyIntakeSystem),
            Box::new(AcademyMinimumPlayersSystem),
        ]
    }
}

#[cfg(test)]
mod schedule_tests {
    use chrono::NaiveDate;

    use super::{AcademySchedule, StandardAcademySystems};
    use crate::system::{SystemId, TickCalendar};

    fn date() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 7, 1).expect("valid date")
    }

    fn due_ids(calendar: TickCalendar) -> Vec<SystemId> {
        let schedule = AcademySchedule::new(StandardAcademySystems::systems())
            .expect("standard academy schedule is valid");
        schedule
            .systems
            .due(&calendar)
            .map(|system| system.id())
            .collect()
    }

    #[test]
    fn the_standard_schedule_lists_the_academy_in_declared_order() {
        let schedule = AcademySchedule::new(StandardAcademySystems::systems())
            .expect("standard academy schedule is valid");

        assert_eq!(
            schedule.ids(),
            vec![
                SystemId::new("academy.prospect"),
                SystemId::new("academy.pathway_review"),
                SystemId::new("academy.training"),
                SystemId::new("academy.intake"),
                SystemId::new("academy.minimum_players"),
            ]
        );
    }

    #[test]
    fn an_ordinary_day_runs_the_player_and_intake_passes_only() {
        assert_eq!(
            due_ids(TickCalendar::new(date(), false, false, false)),
            vec![
                SystemId::new("academy.prospect"),
                SystemId::new("academy.intake"),
                SystemId::new("academy.minimum_players"),
            ]
        );
    }

    #[test]
    fn an_intake_month_morning_adds_the_pathway_review_before_intake() {
        assert_eq!(
            due_ids(TickCalendar::new(date(), false, true, false)),
            vec![
                SystemId::new("academy.prospect"),
                SystemId::new("academy.pathway_review"),
                SystemId::new("academy.intake"),
                SystemId::new("academy.minimum_players"),
            ]
        );
    }

    #[test]
    fn a_week_beginning_adds_training_between_the_review_and_intake() {
        assert_eq!(
            due_ids(TickCalendar::new(date(), true, true, true)),
            vec![
                SystemId::new("academy.prospect"),
                SystemId::new("academy.pathway_review"),
                SystemId::new("academy.training"),
                SystemId::new("academy.intake"),
                SystemId::new("academy.minimum_players"),
            ]
        );
    }
}
