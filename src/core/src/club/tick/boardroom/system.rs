//! The boardroom's own operations as named systems.
//!
//! The manager's weekly think, the monthly judgement audit, the
//! newly-appointed-coach review window and the live budget recompute each get
//! their own system so the club tick reads as a plan.

use crate::Club;
use crate::club::team::squad::ContractRenewalManager;
use crate::club::tick::tick::{ClubSystem, ClubTickContext, ClubTickResult};
use crate::system::{Cadence, SystemId, SystemMeta, SystemOutcome};

const TEAMS_BOARD_ACADEMY: SystemId = SystemId::new("club.teams_board_academy");
const COACH_STATE: SystemId = SystemId::new("club.coach_state");
pub(crate) const MONTHLY_FINANCE: SystemId = SystemId::new("club.monthly_finance");

/// Refresh the head coach's state and open his review window when he is new.
pub struct CoachStateSystem;

impl SystemMeta for CoachStateSystem {
    fn id(&self) -> SystemId {
        COACH_STATE
    }

    fn cadence(&self) -> Cadence {
        Cadence::WeeklyOrMonthly
    }

    fn dependencies(&self) -> &'static [SystemId] {
        &[TEAMS_BOARD_ACADEMY]
    }
}

impl ClubSystem for CoachStateSystem {
    fn run(
        &self,
        club: &mut Club,
        ctx: &ClubTickContext<'_>,
        _out: &mut ClubTickResult,
    ) -> SystemOutcome {
        let date = ctx.date();
        if club.teams.ensure_coach_state(date) {
            club.open_manager_review_window(date);
            SystemOutcome::new(1, 1)
        } else {
            SystemOutcome::unchanged()
        }
    }
}

/// The weekly dressing-room mind and the manager's situated think.
pub struct WeeklyMindSystem;

impl SystemMeta for WeeklyMindSystem {
    fn id(&self) -> SystemId {
        SystemId::new("club.weekly_mind")
    }

    fn cadence(&self) -> Cadence {
        Cadence::Weekly
    }

    fn dependencies(&self) -> &'static [SystemId] {
        &[COACH_STATE]
    }
}

impl ClubSystem for WeeklyMindSystem {
    fn run(
        &self,
        club: &mut Club,
        ctx: &ClubTickContext<'_>,
        _out: &mut ClubTickResult,
    ) -> SystemOutcome {
        let date = ctx.date();
        club.teams.update_all_impressions(date);

        // Runs after the coach state is refreshed, so the dressing-room
        // reading it takes is this week's rather than last week's.
        club.run_manager_mind(date, ctx.table());
        SystemOutcome::new(0, 1)
    }
}

/// Which of the manager's views the careers in front of him have answered.
pub struct ManagerJudgementAuditSystem;

impl SystemMeta for ManagerJudgementAuditSystem {
    fn id(&self) -> SystemId {
        SystemId::new("club.manager_judgement_audit")
    }

    fn cadence(&self) -> Cadence {
        Cadence::Monthly
    }
}

impl ClubSystem for ManagerJudgementAuditSystem {
    fn run(
        &self,
        club: &mut Club,
        ctx: &ClubTickContext<'_>,
        _out: &mut ClubTickResult,
    ) -> SystemOutcome {
        club.audit_manager_judgements(ctx.date());
        SystemOutcome::new(0, 1)
    }
}

/// Re-derive the live budgets from the board's mandate and standing.
pub struct BudgetRecomputeSystem;

impl SystemMeta for BudgetRecomputeSystem {
    fn id(&self) -> SystemId {
        SystemId::new("club.budget_recompute")
    }

    fn cadence(&self) -> Cadence {
        Cadence::Monthly
    }

    fn dependencies(&self) -> &'static [SystemId] {
        &[MONTHLY_FINANCE]
    }
}

impl ClubSystem for BudgetRecomputeSystem {
    fn run(
        &self,
        club: &mut Club,
        _ctx: &ClubTickContext<'_>,
        _out: &mut ClubTickResult,
    ) -> SystemOutcome {
        club.recompute_budgets();
        SystemOutcome::new(0, 1)
    }
}

/// Apply team-level contract clauses to the sides that carry them.
pub struct TeamClauseSystem;

impl SystemMeta for TeamClauseSystem {
    fn id(&self) -> SystemId {
        SystemId::new("club.team_clauses")
    }

    fn cadence(&self) -> Cadence {
        Cadence::Monthly
    }

    fn dependencies(&self) -> &'static [SystemId] {
        &[MONTHLY_FINANCE]
    }
}

impl ClubSystem for TeamClauseSystem {
    fn run(
        &self,
        club: &mut Club,
        ctx: &ClubTickContext<'_>,
        _out: &mut ClubTickResult,
    ) -> SystemOutcome {
        let date = ctx.date();
        for idx in [club.teams.main_index(), club.teams.reserve_index()]
            .into_iter()
            .flatten()
        {
            ContractRenewalManager::apply_team_level_clauses(&mut club.teams.teams[idx], date);
        }
        SystemOutcome::new(0, 1)
    }
}

/// Re-read the club's trading philosophy from the board and the academy.
pub struct PhilosophyReviewSystem;

impl SystemMeta for PhilosophyReviewSystem {
    fn id(&self) -> SystemId {
        SystemId::new("club.philosophy_review")
    }

    fn cadence(&self) -> Cadence {
        Cadence::Monthly
    }

    fn dependencies(&self) -> &'static [SystemId] {
        &[MONTHLY_FINANCE]
    }
}

impl ClubSystem for PhilosophyReviewSystem {
    fn run(
        &self,
        club: &mut Club,
        _ctx: &ClubTickContext<'_>,
        _out: &mut ClubTickResult,
    ) -> SystemOutcome {
        club.review_philosophy();
        SystemOutcome::new(0, 1)
    }
}
