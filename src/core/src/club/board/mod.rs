//! The boardroom.
//!
//! One actor per club, running on the club's daily tick. It reads a
//! [`context::BoardContext`] snapshot of the club's money, results, squad
//! and facilities, and answers with a [`result::BoardResult`] the club
//! applies afterwards — the board never mutates the club itself, which is
//! what keeps the daily pass parallel-safe and makes every boardroom effect
//! auditable as a [`decision::BoardDecision`].
//!
//! One submodule per concern:
//!
//! * `board` — the board itself and the passes it runs
//! * [`system`] — the board's ordered tick and the named systems it runs
//! * [`vision`] — the brief the manager is judged against
//! * [`chairman`] — the temperament in the chair
//! * [`ownership`] — who owns the club and how they exercise power
//! * [`targets`] — the season mandate and the budget arithmetic behind it
//! * [`governance`] — the transfer hearing
//! * [`mandate`] — what a signing is FOR, and the money doctrine behind it
//! * [`manager`] — the seat, the search, and the market for head coaches
//! * [`scoring`] — the four component scores of a monthly review
//! * [`pressure`] — supporter, media, dressing-room and regulatory heat
//! * [`relationship`] — the five facets of board-manager trust
//! * [`promise`] — what the board pledged and whether it delivered
//! * [`infrastructure`] — the yearly facility review
//! * [`sale`] — the board telling the manager somebody has to go
//! * [`severance`] — what it costs to end a manager's deal early
//! * [`stranded`] — what it does with a man it listed and could not sell
//! * [`takeover`] — rare ownership change
//! * [`strategy`] — how the board wants the club run, beyond the vision
//! * [`decision`] — the explainable decisions the board emits
//! * [`roll`] — reproducible chance, for a board with no RNG

pub mod chairman;
pub mod context;
pub mod decision;
pub mod demand;
pub mod governance;
pub mod infrastructure;
pub mod manager;
pub mod mandate;
mod mood;
pub mod ownership;
pub mod pressure;
pub mod project;
pub mod promise;
pub mod races;
pub mod relationship;
mod result;
pub mod rivalry;
pub mod roll;
pub mod sale;
pub mod scoring;
pub mod severance;
pub mod stranded;
pub mod strategy;
pub mod style;
pub mod system;
pub mod takeover;
pub mod targets;
pub mod vision;

mod board;
mod estate;
mod personality;
mod promises;
mod review;

#[cfg(test)]
mod tests;

pub use board::*;
pub use chairman::*;
pub use context::*;
pub use decision::*;
pub use demand::*;
pub use governance::*;
pub use infrastructure::*;
pub use manager::*;
pub use mandate::*;
pub use mood::*;
pub use ownership::*;
pub use pressure::*;
pub use project::*;
pub use promise::*;
pub use races::*;
pub use relationship::*;
pub use result::*;
pub use rivalry::*;
pub use roll::*;
pub use sale::*;
pub use scoring::*;
pub use severance::*;
pub use stranded::*;
pub use strategy::*;
pub use style::*;
pub use system::{BoardSchedule, BoardSystem, BoardTickContext};
pub use takeover::*;
pub use targets::*;
pub use vision::*;
