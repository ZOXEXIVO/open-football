//! Rotation ownership: club side assignment and team match-squad selection.
//!
//! These are two different decisions and this module keeps them apart:
//!
//! - **Club side assignment** is [`RotationSystem`]. It decides which of the
//!   club's teams each player is with on a given matchday: goalkeeper cover,
//!   outfield shortfall cover, releasing a first-team man short of football,
//!   and re-settling the day when a fixture moves. It changes players'
//!   `matchday_assignment` only; it never picks a starting XI and never plays
//!   a match.
//! - **Team match-squad selection** is [`RotationPolicy`]. It asks a side for
//!   its rotation/development XI through the selection layer. It reads a
//!   side in isolation and does not move players between rosters.
//!
//! The assignment pass produces [`assignment::SideAssignment`] decisions and
//! [`system::RotationApply`] applies them. Application is idempotent: applying
//! the same decisions twice leaves one side per player and no second change.

mod assignment;
mod policy;
mod system;

#[cfg(test)]
mod tests;

pub use policy::{RotationOptions, RotationPolicy};
pub use system::RotationSystem;
