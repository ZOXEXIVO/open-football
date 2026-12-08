//! The club as the boardroom sees it: what the board is told, what it grants,
//! and where the manager stands.

mod budget;
pub(crate) mod context;
mod manager;
mod option;
mod system;

pub use manager::LeagueStanding;
pub(crate) use system::{
    BudgetRecomputeSystem, CoachStateSystem, MONTHLY_FINANCE, ManagerJudgementAuditSystem,
    PhilosophyReviewSystem, TeamClauseSystem, WeeklyMindSystem,
};
