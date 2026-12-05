//! Coach decision / coach memory system.
//!
//! Encapsulates the persistent coach lens previously scattered across
//! squad selection, substitutions, player happiness, morale, and
//! training. Splits cleanly into four concepts:
//!
//! * [`memory`] — persistent per-coach record of player observations.
//! * [`strategy`] — high-level approach the coach takes to a fixture.
//! * [`reason`] — closed catalog of structured decision reasons.
//! * [`assessment`] — computed read of one player at one decision point.
//! * [`engine`] — the [`CoachDecisionEngine`] service the selection /
//!   substitution layers consume.
//!
//! The engine never replaces the existing scoring engine — it returns
//! small signed adjustments and structured reasons the caller folds
//! into its own decision. This makes the system additive and removable:
//! turning the coach engine off would collapse the assessment to a
//! neutral 0.0 adjustment and leave the existing scoring intact.

pub mod assessment;
pub mod bond;
pub mod chart;
pub mod dossier;
pub mod engine;
pub mod intent;
pub mod plan;
pub mod projection;
pub mod reason;
pub mod shares;
pub mod snapshot;
pub mod standing;
pub mod strategy;

#[cfg(test)]
mod tests;

// The per-player memory moved under the judgements organ — it is one of
// the two things a coach thinks about a player, and it belongs beside
// the other. Re-exported so `staff::coach::memory::…` and every
// `crate::club::staff::CoachMemory` path resolve unchanged.
pub use crate::club::staff::mind::organs::judgements::coach_memory as memory;

pub use assessment::{CoachDecisionScore, CoachPlayerAssessment};
pub use bond::{CoachPlayerBond, CoachPlayerBondBreakdown};
pub use chart::{ChartPlace, ShirtDepth, SquadDepthChart};
pub use dossier::{
    CoachDossierStore, DossierCensus, DossierTuning, Dossiers, MedalFlags, PartingReport,
    PlayerDossier, ReunionPrior, ReunionSeed, ReunionSeeder, ScarFlags, SeparationCause,
    SpellCloser, SpellOpening,
};
pub use engine::{CoachDecisionEngine, CoachLiveMatchContext, CoachSelectionContext};
pub use intent::PlayerMatchIntent;
pub use memory::{
    CoachMatchObservation, CoachMemory, CoachMemoryFlags, CoachMemoryStore, MemoryEngine,
};
pub use plan::{CoachSquadPlan, PlanReading, PlannedRole, PlayerPlanEntry};
pub use reason::CoachDecisionReason;
pub use shares::{PlanFloor, PlanFloorKind, ShareClimate, ShirtCandidate, ShirtShares};
pub use snapshot::{BenchAssessment, CoachMatchSnapshot};
pub use standing::{
    CoachStanding, EvidenceLens, GrievanceFlags, LadderContext, StandingEvidence, StandingLadder,
    StandingOutcome, StandingRead, StandingRung, StandingTuning,
};
pub use strategy::{CoachStrategy, StrategyDeriver, StrategyInputs};
