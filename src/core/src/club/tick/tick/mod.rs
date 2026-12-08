//! The club's daily tick, stated as a plan.
//!
//! The entry point is [`Club::simulate`], which delegates to [`ClubTick::run`].
//! The orchestrator has three visible steps:
//!
//! ```text
//! ClubTickContext::prepare(club, ctx)
//! ClubSchedule::standard().run(club, &tick, &mut result)
//! result.finish(club)
//! ```
//!
//! **Context preparation** belongs in [`ClubTickContext::prepare`]. It reads
//! the board context, staff qualities, facility multipliers and the club-scoped
//! reputation context once.
//!
//! **Cadence and order** belong to [`ClubSchedule`] and the systems it holds.
//! A system declares its cadence and dependencies through
//! [`crate::system::SystemMeta`]; the schedule gates and orders it. The
//! entry point never branches on the calendar.
//!
//! **Ranking and mutation** belong inside a system or its named decision and
//! apply steps. The entry point contains no loop over players, no
//! `sort_by`/`min_by`/`max_by`, no roster mutation and no cadence branch.
//! [`crate::system::SystemSchedule`] validates the plan before any system
//! runs.
//!
//! The tick result is assembled by [`ClubTickResult`] and folded into the
//! existing [`crate::club::ClubResult`] by `finish`, so public result shapes
//! stay unchanged.

mod system;

#[cfg(test)]
pub(crate) use system::ClubSchedule;
pub(crate) use system::ClubTickResult;
pub use system::{ClubSystem, ClubTick, ClubTickContext};

use crate::Club;
use crate::club::ClubResult;
use crate::context::GlobalContext;

impl Club {
    pub fn simulate(&mut self, ctx: GlobalContext<'_>) -> ClubResult {
        ClubTick::run(self, ctx)
    }
}
