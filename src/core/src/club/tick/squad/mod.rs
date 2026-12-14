//! Squad management across every team the club owns.
//!
//! A player's squad is the club's decision, not the team's: the first team's
//! succession problem routinely sits in the under-eighteens, and the
//! under-eighteens' surplus keeper is routinely the reserve side's answer. So
//! the passes here all read the whole club and write back into whichever
//! roster is right — promotion and demotion, the season-start positional
//! trim, the monthly utilization audit, the loan sweep, the goalkeeping
//! department's review of the one queue that runs through every squad, and
//! what the club does with a listed man a whole window would not buy.
//!
//! [`SquadSystem`] is the club tick's one squad entry. Its [`SquadSchedule`]
//! owns the sub-systems and their cadence:
//!
//! | System | Owner | Cadence |
//! | --- | --- | --- |
//! | rotation | [`rotation::RotationSystem`] | daily / on demand |
//! | rebalance | `RebalanceSystem` | weekly |
//! | critical moves | `CriticalMoveSystem` | daily, non-week days |
//! | emergency call-ups | `EmergencyCallupSystem` | weekly |
//! | promotion | `PromotionSystem` | weekly |
//! | pathway | `PathwaySystem` | monthly / on demand |
//! | utilization | `UtilizationSystem` | monthly |
//! | goalkeeping | `GoalkeepingSystem` | monthly |
//! | departure | `DepartureSystem` | daily |
//! | trim | `TrimSystem` | season start |
//! | loans | `LoanSystem` | on demand |
//! | stranded | `StrandedSystem` | on demand |
//!
//! A system that decides about a player another system owns emits a typed
//! [`action::SquadAction`]; [`apply::SquadApply`] applies the set in one
//! declared order. Decision tests need no club, and a repeated application on
//! unchanged state is a no-op.

pub mod action;
pub mod apply;
mod decision;
pub mod departure;
mod depth;
mod goalkeeping;
pub(crate) use goalkeeping::SeniorKeeperRoles;
mod loans;
pub(crate) mod opportunity;
mod ownership;
mod parked;
mod pathway;
mod promotion;
mod rebalance;
mod returning;
pub(crate) use returning::ReturnBid;
pub mod rotation;
pub mod stranded;
mod system;
pub use system::{SquadSchedule, SquadSystem};
mod trim;
mod utilization;

pub use departure::{
    DepartedPlayer, DepartureKind, KeyDeparture, ReplacementReadiness, SellerCover, SquadDepartures,
};
pub use stranded::{StrandedEffect, StrandedListing, StrandedMarket};
