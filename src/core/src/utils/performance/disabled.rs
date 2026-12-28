//! Uninstrumented builds run the same closures with no accounting.

use super::AllocationProbe;

pub struct SimulationProfiler;
pub struct PhaseScope;
pub struct StageScope;

impl SimulationProfiler {
    #[inline]
    pub fn install_allocation_probe(_: AllocationProbe) {}

    #[inline]
    pub fn report(_: &str) {}

    #[inline]
    pub fn phase_scope(_: &'static str, _: u8) -> PhaseScope {
        PhaseScope
    }

    #[inline]
    pub fn stage_scope(_: &'static str, _: u8) -> StageScope {
        StageScope
    }
}

impl StageScope {
    #[inline]
    pub fn labelled(self, _: impl FnOnce() -> String) -> Self {
        self
    }
}

// Keep explicit drop(scope) boundaries valid in both configurations.
impl Drop for PhaseScope {
    #[inline]
    fn drop(&mut self) {}
}

impl Drop for StageScope {
    #[inline]
    fn drop(&mut self) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::size_of;

    #[test]
    fn disabled_scopes_run_work_once_without_reading_counters_or_labels() {
        assert_eq!(size_of::<PhaseScope>(), 0);
        assert_eq!(size_of::<StageScope>(), 0);
        assert!(!SimulationProfiler::enabled());
        assert_eq!(SimulationProfiler::capture_label("country").capacity(), 0);
        SimulationProfiler::install_allocation_probe(AllocationProbe {
            process: || panic!("read process allocations"),
            thread: || panic!("read thread allocations"),
        });
        let label = || panic!("formatted a label");
        let _phase = SimulationProfiler::phase_scope("outer", 0);
        let _stage = SimulationProfiler::stage_scope("inner", 1).labelled(label);
        let mut calls = 0;
        let result = SimulationProfiler::phase("a", 0, || {
            SimulationProfiler::stage("b", 1, || {
                SimulationProfiler::stage_labelled("c", 2, label, || {
                    calls += 1;
                    42
                })
            })
        });
        assert_eq!((calls, result), (1, 42));
        SimulationProfiler::report("unused");
    }
}
