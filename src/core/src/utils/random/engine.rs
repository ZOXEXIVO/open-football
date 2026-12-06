//! Seedable RNG for the sim utilities. Call sites go through
//! `IntegerUtils::random` / `FloatUtils::random` and draw from a thread-local
//! `SmallRng` seeded from a global seed. Callers pin reproducibility by
//! calling [`RandomEngine::set_seed`] before building `SimulatorData`.
//!
//! Parallelism caveat: Rayon worker scheduling is non-deterministic, so
//! seeding alone does not guarantee bit-identical runs — it guarantees a
//! *per-thread* reproducible stream and eliminates OS-entropy drift. Good
//! enough for regression bisection; not a replay tool.

use rand::rngs::SmallRng;
use rand::{RngExt, SeedableRng};
use std::cell::RefCell;
#[cfg(test)]
use std::sync::Mutex;
#[cfg(test)]
use std::sync::MutexGuard;
use std::sync::atomic::{AtomicU64, Ordering};

/// Global sim seed. Generation bumps whenever `RandomEngine::set_seed` is called so
/// thread-local RNGs notice and rebuild from the new base.
static SIM_SEED: AtomicU64 = AtomicU64::new(0);
static SEED_GENERATION: AtomicU64 = AtomicU64::new(0);
static THREAD_ID_COUNTER: AtomicU64 = AtomicU64::new(1);
/// Starting point when no explicit seed has been pinned. Picked once per
/// process and mixed with a per-thread id so threads don't share streams.
const UNSEEDED_BASE: u64 = 0x4F5A_4558_455F_4F46_u64; // "ZOXEXO_OF" — stable
/// Multiplicative mixer for combining seed with thread id.
const GOLDEN_RATIO_ODD: u64 = 0x9E3779B97F4A7C15;

thread_local! {
    static TL_RNG: RefCell<ThreadRng> = RefCell::new(ThreadRng::new());
    static TL_ID: u64 = THREAD_ID_COUNTER.fetch_add(1, Ordering::Relaxed);
}

struct ThreadRng {
    rng: SmallRng,
    known_generation: u64,
}

impl ThreadRng {
    fn new() -> Self {
        ThreadRng {
            rng: SmallRng::seed_from_u64(UNSEEDED_BASE),
            // Sentinel: not equal to any real generation, forces initial seed.
            known_generation: u64::MAX,
        }
    }

    fn ensure_fresh(&mut self) {
        let generation = SEED_GENERATION.load(Ordering::Relaxed);
        if generation == self.known_generation {
            return;
        }
        // `generation == 0` means unseeded — pick a per-thread base so
        // different threads don't share the same stream. Otherwise use
        // the current sim seed.
        let base = if generation == 0 {
            UNSEEDED_BASE
        } else {
            SIM_SEED.load(Ordering::Relaxed)
        };
        let mixed = TL_ID.with(|id| base.wrapping_mul(GOLDEN_RATIO_ODD).wrapping_add(*id));
        self.rng = SmallRng::seed_from_u64(mixed);
        self.known_generation = generation;
    }
}

/// Process-global seedable RNG facade. Wraps the sim seed and the
/// per-thread `SmallRng` streams behind associated functions so call sites
/// read `RandomEngine::set_seed(..)` / `RandomEngine::gen_f32()` rather than
/// touching the module-level statics directly.
pub struct RandomEngine;

impl RandomEngine {
    /// Pin the sim RNG to a specific seed. Takes effect lazily on each
    /// thread's next draw. Pass 0 to return to OS-entropy seeding (i.e.
    /// disable pinning).
    pub fn set_seed(seed: u64) {
        SIM_SEED.store(seed, Ordering::Relaxed);
        SEED_GENERATION.fetch_add(1, Ordering::Relaxed);
    }

    /// Current sim seed. Zero means unseeded (process-unique base).
    pub fn current_seed() -> u64 {
        SIM_SEED.load(Ordering::Relaxed)
    }

    /// A seed for one keyed consumer — a fixture, a generator stream —
    /// derived from the pinned seed, so it is the same whichever thread or
    /// machine asks and in whatever order. `None` while unpinned: the caller
    /// keeps drawing from entropy.
    pub fn pinned_stream(key: u64) -> Option<u64> {
        let seed = SIM_SEED.load(Ordering::Relaxed);
        (seed != 0).then(|| Self::split_mix(seed ^ Self::split_mix(key)))
    }

    /// SplitMix64's finaliser: one well-mixed word out of any input.
    fn split_mix(mut z: u64) -> u64 {
        z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Carry a country's stream across a scheduler barrier. Both sides run in
    /// a country stream scope, so a later job restores its worker's parent.
    pub(crate) fn pause_country_stream() -> SmallRng {
        TL_RNG.with_borrow(|stream| stream.rng.clone())
    }

    pub(crate) fn resume_country_stream(rng: SmallRng) {
        TL_RNG.with_borrow_mut(|stream| stream.rng = rng);
    }

    pub fn gen_f32() -> f32 {
        Self::with_rng(|rng| rng.random::<f32>())
    }

    pub fn gen_f64() -> f64 {
        Self::with_rng(|rng| rng.random::<f64>())
    }

    /// Give a country tick its own stream on a single-threaded Rayon pool.
    /// Restoring the parent on unwind also keeps subsequent jobs independent.
    pub(crate) fn with_country_stream<R>(key: u64, f: impl FnOnce() -> R) -> R {
        struct Restore(Option<ThreadRng>);
        impl Drop for Restore {
            fn drop(&mut self) {
                TL_RNG.set(self.0.take().expect("a country stream restores once"));
            }
        }
        let seed = Self::pinned_stream(key).expect("country simulation requires a pinned seed");
        let previous = TL_RNG.replace(ThreadRng {
            rng: SmallRng::seed_from_u64(seed),
            known_generation: SEED_GENERATION.load(Ordering::Relaxed),
        });
        let _restore = Restore(Some(previous));
        f()
    }

    fn with_rng<R>(f: impl FnOnce(&mut SmallRng) -> R) -> R {
        TL_RNG.with(|cell| {
            let mut guard = cell.borrow_mut();
            guard.ensure_fresh();
            f(&mut guard.rng)
        })
    }
}

#[cfg(test)]
static HELD_SEED: Mutex<()> = Mutex::new(());

/// The process-global sim seed, held for one test. Tests that pin a seed,
/// or that depend on none being pinned, take it so a sibling running
/// alongside cannot change the seed underneath them. Dropping it unpins.
#[cfg(test)]
pub struct HeldSeed {
    _lock: MutexGuard<'static, ()>,
}

#[cfg(test)]
impl RandomEngine {
    /// Pin `seed` (0 for unpinned) until the returned guard drops.
    /// Poisoning is ignored: every holder pins the value it needs after
    /// taking the lock.
    pub fn hold_seed_for_test(seed: u64) -> HeldSeed {
        let lock = HELD_SEED
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        Self::set_seed(seed);
        HeldSeed { _lock: lock }
    }
}

#[cfg(test)]
impl Drop for HeldSeed {
    fn drop(&mut self) {
        RandomEngine::set_seed(0);
    }
}
