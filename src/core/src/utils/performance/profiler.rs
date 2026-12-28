//! The profiler itself: the recording API and the report.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::available_parallelism;
use std::time::Instant;

use super::clock::ProcessClock;
use super::sampler::SimulationSampler;
use super::{AllocationCount, AllocationProbe};

static ALLOCATION_PROBE: OnceLock<AllocationProbe> = OnceLock::new();

impl AllocationCount {
    fn add(&mut self, other: AllocationCount) {
        self.allocations += other.allocations;
        self.reallocations += other.reallocations;
        self.bytes += other.bytes;
    }
}

/// A counter reading taken when a region opened, and the counter to read
/// again when it closes.
#[derive(Clone, Copy)]
struct AllocationMark {
    at_open: AllocationCount,
    read: fn() -> AllocationCount,
}

impl AllocationMark {
    fn open(read: fn() -> AllocationCount) -> Self {
        AllocationMark {
            at_open: read(),
            read,
        }
    }

    fn close(self) -> AllocationCount {
        (self.read)().since(self.at_open)
    }
}

/// One profiled region, accumulated across every tick in the run.
struct MeasuredRegion {
    name: &'static str,
    first_seen: usize,
    /// Nesting level, purely for report indentation. A nested row's time is
    /// also counted in its parent — the report is inclusive.
    depth: u8,
    wall_ns: u64,
    cpu_ns: u64,
    /// Longest single call. For a phase this is the worst tick; for a stage
    /// it is the straggler — the one item that alone bounds how short the
    /// enclosing phase can get.
    max_ns: u64,
    /// Who the `max_ns` call was. Only stages that pass a label carry one
    /// — it answers "which country was the straggler", which the number
    /// alone never can.
    max_label: String,
    calls: u32,
    /// Stage rows are recorded from inside the rayon tree, where a
    /// process-CPU delta means nothing. `wall_ns` is then the SUM of every
    /// worker's time in the stage and `max_ns` the single slowest item, so
    /// `wall / max` is the widest that stage could ever run — its
    /// load-balance ceiling. The report calls this ratio `Sum/max`.
    is_stage: bool,
    /// `None` unless an allocation probe was installed. Like `wall_ns`, a
    /// stage's count is summed over its items, so work a worker stole while
    /// waiting inside one is charged to it too.
    allocations: Option<AllocationCount>,
}

impl MeasuredRegion {
    fn merge(&mut self, other: Self) {
        self.first_seen = self.first_seen.min(other.first_seen);
        self.wall_ns += other.wall_ns;
        self.cpu_ns += other.cpu_ns;
        self.calls += other.calls;
        if other.max_ns > self.max_ns {
            self.max_ns = other.max_ns;
            self.max_label = other.max_label;
        }
        if let Some(count) = other.allocations {
            self.allocations.get_or_insert_default().add(count);
        }
    }
}

// Each worker has a single writer. Only reporting needs to read another
// worker's rows. Keep finished workers alive until their last report.
type WorkerRegions = Arc<Mutex<Vec<MeasuredRegion>>>;
static WORKERS: Mutex<Vec<WorkerRegions>> = Mutex::new(Vec::new());
static FIRST_SEEN: AtomicUsize = AtomicUsize::new(0);

thread_local! {
    static REGIONS: WorkerRegions = {
        let rows = WorkerRegions::default();
        WORKERS.lock().expect("performance workers poisoned").push(Arc::clone(&rows));
        rows
    };
}

/// Namespace for the world-tick profiler. Unit struct so the whole API hangs
/// off one type rather than loose module functions.
pub struct SimulationProfiler;

impl SimulationProfiler {
    /// Lend the profiler the binary's allocation counters. First call wins.
    pub fn install_allocation_probe(probe: AllocationProbe) {
        let _ = ALLOCATION_PROBE.set(probe);
    }

    #[inline]
    pub fn phase_scope(name: &'static str, depth: u8) -> PhaseScope {
        Self::open_phase(name, depth, ALLOCATION_PROBE.get())
    }

    fn open_phase(name: &'static str, depth: u8, probe: Option<&AllocationProbe>) -> PhaseScope {
        PhaseScope {
            name,
            depth,
            start_ns: SimulationSampler::now_ns(),
            wall0: Instant::now(),
            cpu0: ProcessClock::cpu_nanos(),
            allocations: probe.map(|p| AllocationMark::open(p.process)),
        }
    }

    #[inline]
    pub fn stage_scope(name: &'static str, depth: u8) -> StageScope {
        Self::open_stage(name, depth, ALLOCATION_PROBE.get())
    }

    fn open_stage(name: &'static str, depth: u8, probe: Option<&AllocationProbe>) -> StageScope {
        StageScope {
            name,
            depth,
            wall0: Instant::now(),
            label: None,
            allocations: probe.map(|p| AllocationMark::open(p.thread)),
        }
    }

    fn record(
        name: &'static str,
        depth: u8,
        wall_ns: u64,
        cpu_ns: u64,
        is_stage: bool,
        label: Option<String>,
        allocations: Option<AllocationCount>,
    ) {
        REGIONS.with(|worker| {
            let mut rows = worker.lock().expect("performance regions poisoned");
            let mut sample = MeasuredRegion {
                name,
                first_seen: usize::MAX,
                depth,
                wall_ns,
                cpu_ns,
                max_ns: wall_ns,
                max_label: label.unwrap_or_default(),
                calls: 1,
                is_stage,
                allocations,
            };
            if let Some(row) = rows.iter_mut().find(|r| r.name == name) {
                row.merge(sample);
            } else {
                sample.first_seen = FIRST_SEEN.fetch_add(1, Ordering::Relaxed);
                rows.push(sample);
            }
        });
    }

    /// Print the accumulated breakdown and clear it. No-op when profiling is
    /// off or nothing was recorded.
    pub fn report(label: &str) {
        let regions = Self::drain(&mut WORKERS.lock().expect("performance workers poisoned"));
        if regions.is_empty() {
            return;
        }

        // Depth-0 phases partition the tick, so their sum is the run's
        // profiled wall time; everything else is already inside one of them.
        let top_wall = Self::top_sum(&regions, |r| r.wall_ns);
        let top_cpu = Self::top_sum(&regions, |r| r.cpu_ns);
        Self::print_summary(label, top_wall, top_cpu);

        let counted = regions.iter().any(|r| r.allocations.is_some());
        if counted {
            Self::print_allocations(&regions);
        }
        Self::print_table(&regions, top_wall, counted, false);
        Self::print_headroom(&regions, top_wall);
        Self::print_table(&regions, top_wall, counted, true);
        SimulationSampler::report();
    }

    /// A depth-0 phase row: the tick's own time, not a stage's.
    fn is_top(region: &MeasuredRegion) -> bool {
        region.depth == 0 && !region.is_stage
    }

    /// Sum `field` over the depth-0 phases.
    fn top_sum(regions: &[MeasuredRegion], field: fn(&MeasuredRegion) -> u64) -> u64 {
        regions.iter().filter(|r| Self::is_top(r)).map(field).sum()
    }

    fn print_summary(label: &str, top_wall: u64, top_cpu: u64) {
        eprintln!(
            "\n[profile-simulation {}] profiled wall {:.2} s   cpu {:.2} s   avg {:.1} cores",
            label,
            top_wall as f64 / 1e9,
            top_cpu as f64 / 1e9,
            Self::ratio(top_cpu, top_wall),
        );
    }

    fn print_allocations(regions: &[MeasuredRegion]) {
        let top_allocations = regions
            .iter()
            .filter(|r| Self::is_top(r))
            .filter_map(|r| r.allocations)
            .fold(AllocationCount::default(), |mut sum, c| {
                sum.add(c);
                sum
            });
        eprintln!(
            "allocations {:.1} M   reallocations {:.1} M   requested {:.1} GiB",
            top_allocations.allocations as f64 / 1e6,
            top_allocations.reallocations as f64 / 1e6,
            top_allocations.bytes as f64 / 1_073_741_824.0,
        );
    }

    fn print_table(regions: &[MeasuredRegion], top_wall: u64, counted: bool, stages: bool) {
        let mut rows = regions
            .iter()
            .filter(|row| row.is_stage == stages)
            .peekable();
        if rows.peek().is_none() {
            return;
        }

        let heap = if counted {
            format!(" {:>10} {:>11} {:>10}", "Alloc (M)", "Realloc (M)", "MiB")
        } else {
            String::new()
        };
        let (name, metrics) = if stages {
            (
                "Worker stage",
                format!("{:>11} {:>8}", "Sum (ms)", "Sum/max"),
            )
        } else {
            (
                "Simulation phase",
                format!(
                    "{:>11} {:>7} {:>11} {:>7}",
                    "Wall (ms)", "Share", "CPU (ms)", "Cores"
                ),
            )
        };
        let slowest = if stages { "  Slowest item" } else { "" };
        eprintln!(
            "\n{name:<46} {metrics} {:>10} {:>8}{heap}{slowest}",
            "Max (ms)", "Calls"
        );
        for row in rows {
            Self::print_region_row(row, top_wall, counted);
        }
    }

    fn print_region_row(row: &MeasuredRegion, top_wall: u64, counted: bool) {
        let wall_ms = row.wall_ns as f64 / 1e6;
        let metrics = if row.is_stage {
            format!(
                "{wall_ms:>11.1} {:>8.2}",
                Self::ratio(row.wall_ns, row.max_ns)
            )
        } else {
            format!(
                "{wall_ms:>11.1} {:>6.1}% {:>11.1} {:>7.2}",
                Self::ratio(row.wall_ns, top_wall) * 100.0,
                row.cpu_ns as f64 / 1e6,
                Self::ratio(row.cpu_ns, row.wall_ns),
            )
        };
        let heap = match (counted, row.allocations) {
            (false, _) => String::new(),
            (true, None) => format!(" {:>10} {:>11} {:>10}", "-", "-", "-"),
            (true, Some(c)) => format!(
                " {:>10.2} {:>11.2} {:>10.1}",
                c.allocations as f64 / 1e6,
                c.reallocations as f64 / 1e6,
                c.bytes as f64 / 1_048_576.0,
            ),
        };
        let indent = "  ".repeat(row.depth as usize);
        eprintln!(
            "{:<46} {metrics} {:>10.1} {:>8}{heap}  {}",
            format!("{indent}{}", row.name),
            row.max_ns as f64 / 1e6,
            row.calls,
            row.max_label,
        );
    }

    /// How much wall time would vanish if every phase ran at the box's full
    /// width — the number this whole module exists to shrink.
    fn print_headroom(regions: &[MeasuredRegion], top_wall: u64) {
        let width = available_parallelism()
            .map(|n| n.get() as f64)
            .unwrap_or(1.0);
        let ideal: f64 = regions
            .iter()
            .filter(|r| Self::is_top(r))
            .map(|r| r.cpu_ns as f64 / 1e9 / width)
            .sum();
        let profiled = top_wall as f64 / 1e9;
        eprintln!(
            "ideal wall at {width:.0} cores {ideal:.2} s  →  headroom {:.2} s ({:.0}% of profiled wall)",
            profiled - ideal,
            (profiled - ideal) / profiled.max(1e-9) * 100.0,
        );
    }

    fn drain(workers: &mut Vec<WorkerRegions>) -> Vec<MeasuredRegion> {
        let mut totals: Vec<MeasuredRegion> = Vec::new();
        workers.retain(|worker| {
            let mut rows = worker.lock().expect("performance regions poisoned");
            for sample in rows.drain(..) {
                if let Some(row) = totals.iter_mut().find(|r| r.name == sample.name) {
                    row.merge(sample);
                } else {
                    totals.push(sample);
                }
            }
            Arc::strong_count(worker) > 1
        });
        totals.sort_unstable_by_key(|row| row.first_seen);
        totals
    }

    /// `numerator / denominator`, or zero when the denominator is.
    #[inline]
    fn ratio(numerator: u64, denominator: u64) -> f64 {
        if denominator == 0 {
            0.0
        } else {
            numerator as f64 / denominator as f64
        }
    }
}

/// RAII form of [`SimulationProfiler::phase`]. Records on drop.
pub struct PhaseScope {
    name: &'static str,
    depth: u8,
    /// Offset from the run origin, so the width sampler's readings can be
    /// joined back to the phase that was running.
    start_ns: u64,
    wall0: Instant,
    cpu0: u64,
    allocations: Option<AllocationMark>,
}

impl Drop for PhaseScope {
    fn drop(&mut self) {
        let wall = self.wall0.elapsed().as_nanos() as u64;
        let cpu = ProcessClock::cpu_nanos().saturating_sub(self.cpu0);
        let allocations = self.allocations.map(AllocationMark::close);
        SimulationProfiler::record(self.name, self.depth, wall, cpu, false, None, allocations);
        SimulationSampler::push_window(self.name, self.start_ns, self.start_ns + wall);
    }
}

/// RAII form of [`SimulationProfiler::stage`]. Records on drop.
pub struct StageScope {
    name: &'static str,
    depth: u8,
    wall0: Instant,
    label: Option<String>,
    allocations: Option<AllocationMark>,
}

impl StageScope {
    /// Name the item this stage is running for, so the report can say WHICH
    /// one was the straggler. Only built when profiling is on.
    pub fn labelled(mut self, label: impl FnOnce() -> String) -> Self {
        self.label = Some(label());
        self
    }
}

impl Drop for StageScope {
    fn drop(&mut self) {
        SimulationProfiler::record(
            self.name,
            self.depth,
            self.wall0.elapsed().as_nanos() as u64,
            0,
            true,
            self.label.take(),
            self.allocations.map(AllocationMark::close),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicU64;
    use std::thread;

    static PHASE_ALLOCATIONS: AtomicU64 = AtomicU64::new(0);
    static STAGE_ALLOCATIONS: AtomicU64 = AtomicU64::new(0);

    fn phase_counter() -> AllocationCount {
        let n = PHASE_ALLOCATIONS.load(Ordering::SeqCst);
        AllocationCount {
            allocations: n,
            reallocations: 0,
            bytes: n * 16,
        }
    }

    fn stage_counter() -> AllocationCount {
        let n = STAGE_ALLOCATIONS.load(Ordering::SeqCst);
        AllocationCount {
            allocations: n,
            reallocations: n,
            bytes: n * 8,
        }
    }

    fn unused_counter() -> AllocationCount {
        AllocationCount::default()
    }

    fn recorded(name: &str) -> Option<Option<AllocationCount>> {
        REGIONS.with(|worker| {
            worker
                .lock()
                .unwrap()
                .iter()
                .find(|r| r.name == name)
                .map(|r| r.allocations)
        })
    }

    #[test]
    fn reporting_combines_worker_counts_and_the_slowest_label_once() {
        let handles: Vec<_> = (1..=4)
            .map(|worker| {
                thread::spawn(move || {
                    for elapsed in [1, worker * 10] {
                        SimulationProfiler::record(
                            "test_parallel",
                            2,
                            elapsed,
                            0,
                            true,
                            Some(worker.to_string()),
                            Some(AllocationCount {
                                allocations: 1,
                                reallocations: 2,
                                bytes: elapsed,
                            }),
                        );
                    }
                    REGIONS.with(Arc::clone)
                })
            })
            .collect();
        let mut workers = handles.into_iter().map(|h| h.join().unwrap()).collect();
        let rows = SimulationProfiler::drain(&mut workers);
        assert_eq!(rows.len(), 1);
        let row = &rows[0];
        assert_eq!((row.wall_ns, row.max_ns, row.calls), (104, 40, 8));
        assert_eq!(row.max_label, "4");
        assert_eq!(
            row.allocations,
            Some(AllocationCount {
                allocations: 8,
                reallocations: 16,
                bytes: 104,
            })
        );
        assert!(SimulationProfiler::drain(&mut workers).is_empty());
    }

    #[test]
    fn a_phase_reports_the_allocations_made_while_it_ran() {
        let probe = AllocationProbe {
            process: phase_counter,
            thread: unused_counter,
        };
        let scope = SimulationProfiler::open_phase("test_phase_allocations", 0, Some(&probe));
        PHASE_ALLOCATIONS.fetch_add(7, Ordering::SeqCst);
        drop(scope);
        assert_eq!(
            recorded("test_phase_allocations"),
            Some(Some(AllocationCount {
                allocations: 7,
                reallocations: 0,
                bytes: 112,
            }))
        );
    }

    #[test]
    fn a_stage_reports_the_allocations_of_the_worker_that_ran_it() {
        let probe = AllocationProbe {
            process: unused_counter,
            thread: stage_counter,
        };
        for _ in 0..2 {
            let scope = SimulationProfiler::open_stage("test_stage_allocations", 1, Some(&probe));
            STAGE_ALLOCATIONS.fetch_add(3, Ordering::SeqCst);
            drop(scope);
        }
        assert_eq!(
            recorded("test_stage_allocations"),
            Some(Some(AllocationCount {
                allocations: 6,
                reallocations: 6,
                bytes: 48,
            }))
        );
    }

    #[test]
    fn without_a_probe_a_region_counts_no_allocations() {
        drop(SimulationProfiler::open_phase(
            "test_phase_without_probe",
            0,
            None,
        ));
        assert_eq!(recorded("test_phase_without_probe"), Some(None));
    }
}
