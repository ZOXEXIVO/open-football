//! The `profile-simulation` feature measures the daily world tick.
//!
//! Phases run on the driving thread. Process CPU time divided by wall time
//! estimates average busy cores. A background sampler also records the time
//! spent at each level of parallelism.
//!
//! Stages run on Rayon workers. Their elapsed time is summed across items,
//! so the longest item helps identify work that limits parallelism.
//! The simulation runner supplies an [`AllocationProbe`] for heap traffic.
//! The separate `profile-match` feature measures the match engine.

#[cfg(feature = "profile-simulation")]
mod clock;
#[cfg(feature = "profile-simulation")]
mod profiler;
#[cfg(feature = "profile-simulation")]
mod sampler;

#[cfg(not(feature = "profile-simulation"))]
mod disabled;

#[cfg(not(feature = "profile-simulation"))]
pub use disabled::{PhaseScope, SimulationProfiler, StageScope};
#[cfg(feature = "profile-simulation")]
pub use profiler::{PhaseScope, SimulationProfiler, StageScope};

impl SimulationProfiler {
    pub const fn enabled() -> bool {
        cfg!(feature = "profile-simulation")
    }

    /// Measure a region on the thread driving the day.
    #[inline(always)]
    pub fn phase<R>(name: &'static str, depth: u8, work: impl FnOnce() -> R) -> R {
        let _phase = Self::phase_scope(name, depth);
        work()
    }

    /// Measure one item of work on a worker thread.
    #[inline(always)]
    pub fn stage<R>(name: &'static str, depth: u8, work: impl FnOnce() -> R) -> R {
        let _stage = Self::stage_scope(name, depth);
        work()
    }

    /// Retain the slowest item's label. Only build labels when profiling.
    #[inline(always)]
    pub fn stage_labelled<R>(
        name: &'static str,
        depth: u8,
        label: impl FnOnce() -> String,
        work: impl FnOnce() -> R,
    ) -> R {
        let _stage = Self::stage_scope(name, depth).labelled(label);
        work()
    }

    /// Keep a name across stages that take an exclusive borrow of its
    /// owner. An empty String needs no heap storage when tracing is off.
    #[inline]
    pub(crate) fn capture_label(name: &str) -> String {
        if Self::enabled() {
            name.to_owned()
        } else {
            String::new()
        }
    }
}

/// Heap traffic as the host binary's allocator counted it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AllocationCount {
    pub allocations: u64,
    pub reallocations: u64,
    pub bytes: u64,
}

impl AllocationCount {
    pub fn since(self, earlier: AllocationCount) -> AllocationCount {
        AllocationCount {
            allocations: self.allocations.saturating_sub(earlier.allocations),
            reallocations: self.reallocations.saturating_sub(earlier.reallocations),
            bytes: self.bytes.saturating_sub(earlier.bytes),
        }
    }
}

/// The host supplies the allocator. Phases read the whole process while
/// stages read the current thread.
#[derive(Clone, Copy)]
pub struct AllocationProbe {
    pub process: fn() -> AllocationCount,
    pub thread: fn() -> AllocationCount,
}
