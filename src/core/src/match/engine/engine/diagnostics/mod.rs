//! **Instrumentation.** Nothing here changes what the match does; it
//! only reports on it, and the `dev_match` harness reads the numbers —
//! never delete these.
//!
//! * [`profiler`] — tick phase timings for `profile-match` builds.
//! * `census` — the `match-logs` samplers the tick calls: defensive
//!   shape, duel gates, and loose-ball chase geometry.
//! * `spacing` — how much room the twenty-two give each other, and what
//!   the largest clump on the pitch is made of.
//! * `heatmap` — the thermal map: where each slot spends its time, both
//!   sides folded into one frame and split by possession phase.
//! * `teleport_probe` — the per-tick ball relocation probe the driver
//!   threads through its phases.
//! * [`state_counters`] — the tackle-flow, shot-gate and stuck-exit
//!   counters the role states bump.
//!
//! The phase API stays available in every build. The match censuses
//! require `match-logs`.

pub mod profiler;
pub mod state_counters;

#[cfg(feature = "match-logs")]
pub mod census;
#[cfg(feature = "match-logs")]
pub mod heatmap;
#[cfg(feature = "match-logs")]
pub mod spacing;
#[cfg(feature = "match-logs")]
pub mod teleport_probe;
