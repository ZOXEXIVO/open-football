use crate::shared::PersonIdOrder;
use crate::utils::random::engine::RandomEngine;
use chrono::{Datelike, NaiveDate};
use crossbeam_deque::{Injector, Steal};
use rayon::{ThreadPool, ThreadPoolBuilder};
use std::num::NonZeroUsize;
use std::sync::{Arc, OnceLock};

/// Optional seeded census scheduler. Each country owns its mutable data and
/// reads the same world snapshot. A private one-thread registry keeps *all*
/// nested Rayon work (including scouting draws and club ticks) on its stream.
pub struct CountryWorkers {
    lanes: Vec<ThreadPool>,
}

static CONFIGURED: OnceLock<CountryWorkers> = OnceLock::new();

pub(crate) enum CountryPhase {
    Snapshot,
    Matchday,
    Release,
}

impl CountryPhase {
    fn key(&self, date: NaiveDate, country: u32) -> u64 {
        let day = date.num_days_from_ce() as u32;
        let tag = match self {
            Self::Snapshot => 0x534e_4150_5348_4f54,
            Self::Matchday => 0x4d41_5443_4844_4159,
            Self::Release => 0x5245_4c45_4153_4544,
        };
        (u64::from(day) << 32 | u64::from(country)) ^ tag
    }
}

impl CountryWorkers {
    /// Configure before world generation. The serial coordinator retains its
    /// normal random stream for world-level decisions and match preparation.
    pub fn configure(workers: NonZeroUsize) -> Result<(), String> {
        if RandomEngine::current_seed() == 0 || rayon::current_num_threads() != 1 {
            return Err(
                "country workers require a nonzero seed and one global Rayon worker".into(),
            );
        }
        CONFIGURED
            .set(Self::new(workers.get())?)
            .map_err(|_| "country workers have already been configured".into())
    }

    fn new(workers: usize) -> Result<Self, String> {
        let lanes = (0..workers)
            .map(|index| {
                ThreadPoolBuilder::new()
                    .num_threads(1)
                    .thread_name(move |_| format!("country-{index}"))
                    .build()
                    .map_err(|err| err.to_string())
            })
            .collect::<Result<_, _>>()?;
        Ok(Self { lanes })
    }

    pub fn count() -> Option<usize> {
        CONFIGURED.get().map(|scheduler| scheduler.lanes.len())
    }

    pub(crate) fn configured() -> Option<&'static Self> {
        CONFIGURED.get()
    }

    /// FIFO dispatch ensures a job waiting to mint an ID can only depend on
    /// jobs already scheduled. Output is restored to input order for the drain.
    pub(crate) fn map<T: Send, R: Send>(
        &self,
        items: Vec<T>,
        date: NaiveDate,
        phase: CountryPhase,
        country_id: impl Fn(&T) -> u32 + Sync,
        process: impl Fn(T) -> R + Sync,
    ) -> Vec<R> {
        let count = items.len();
        let queue = Injector::new();
        for item in items.into_iter().enumerate() {
            queue.push(item);
        }
        let order = Arc::new(PersonIdOrder::new(count));
        let run = |results: &mut Vec<(usize, R)>| loop {
            let (index, item) = match queue.steal() {
                Steal::Success(job) => job,
                Steal::Retry => continue,
                Steal::Empty => break,
            };
            let key = phase.key(date, country_id(&item));
            let result = order.in_turn(index, || {
                RandomEngine::with_country_stream(key, || process(item))
            });
            results.push((index, result));
        };
        let lanes = &self.lanes[..count.min(self.lanes.len())];
        let mut results: Vec<_> = lanes
            .iter()
            .map(|_| Vec::with_capacity(count.div_ceil(lanes.len())))
            .collect();
        Self::dispatch(lanes, &mut results, &run);
        let mut ordered = Vec::with_capacity(count);
        for lane in results {
            ordered.extend(lane);
        }
        ordered.sort_unstable_by_key(|(index, _)| *index);
        ordered.into_iter().map(|(_, result)| result).collect()
    }

    /// Each scope submits its lane while its caller proceeds to submit the
    /// next. All scopes join their borrowed jobs before this call returns.
    fn dispatch<R: Send>(
        lanes: &[ThreadPool],
        results: &mut [Vec<(usize, R)>],
        run: &(impl Fn(&mut Vec<(usize, R)>) + Sync),
    ) {
        if let (Some((pool, rest)), Some((out, others))) =
            (lanes.split_first(), results.split_first_mut())
        {
            pool.in_place_scope(|scope| {
                scope.spawn(|_| run(out));
                Self::dispatch(rest, others, run);
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rayon::prelude::*;
    use std::panic::AssertUnwindSafe;
    use std::panic::catch_unwind;
    use std::sync::Barrier;
    use std::sync::atomic::{AtomicU32, Ordering};

    #[test]
    fn empty_phase_dispatches_no_country_jobs() {
        let workers = CountryWorkers::new(2).unwrap();
        let date = NaiveDate::from_ymd_opt(2026, 8, 1).unwrap();
        let results = workers.map(
            Vec::<u32>::new(),
            date,
            CountryPhase::Snapshot,
            |id| *id,
            |id| id,
        );
        assert!(results.is_empty());
    }

    #[test]
    fn countries_replay_nested_draws_and_person_ids_across_worker_counts() {
        let _seed = RandomEngine::hold_seed_for_test(17);
        let date = NaiveDate::from_ymd_opt(2026, 8, 1).unwrap();
        let evaluate = |workers| {
            let scheduler = CountryWorkers::new(workers).unwrap();
            let first_wave = Barrier::new(workers);
            let next_id = AtomicU32::new(0);
            scheduler.map(
                (1..=129u32).collect(),
                date,
                CountryPhase::Matchday,
                |id| *id,
                |id| {
                    assert_eq!(rayon::current_num_threads(), 1);
                    if id as usize <= workers {
                        first_wave.wait();
                    }
                    let draws: Vec<_> = (0..12)
                        .into_par_iter()
                        .map(|_| RandomEngine::gen_f64().to_bits())
                        .collect();
                    let mut ids = Vec::new();
                    for _ in 0..id % 3 {
                        PersonIdOrder::before_allocation();
                        ids.push(next_id.fetch_add(1, Ordering::SeqCst));
                    }
                    (id, draws, ids)
                },
            )
        };
        let one = evaluate(1);
        assert!(one.iter().map(|r| r.0).eq(1..=129));
        assert_eq!(one, evaluate(4));
        assert_eq!(one, evaluate(4));
        assert_ne!(one[0].1, one[1].1);
    }

    #[test]
    fn club_and_market_phases_continue_the_stream_and_can_both_mint_people() {
        let _seed = RandomEngine::hold_seed_for_test(7);
        let date = NaiveDate::from_ymd_opt(2026, 8, 1).unwrap();
        let ids = [5u32, 3, 17, 11];
        let run = |workers| {
            let lanes = CountryWorkers::new(workers).unwrap();
            let next = AtomicU32::new(0);
            let mint = || {
                PersonIdOrder::before_allocation();
                next.fetch_add(1, Ordering::SeqCst)
            };
            let clubs = lanes.map(
                ids.to_vec(),
                date,
                CountryPhase::Matchday,
                |id| *id,
                |id| {
                    (
                        id,
                        mint(),
                        RandomEngine::gen_f32(),
                        RandomEngine::pause_country_stream(),
                    )
                },
            );
            lanes.map(
                clubs,
                date,
                CountryPhase::Matchday,
                |row| row.0,
                |(id, first_id, a, rng)| {
                    RandomEngine::resume_country_stream(rng);
                    (id, first_id, mint(), a, RandomEngine::gen_f32())
                },
            )
        };
        let one = run(1);
        assert_eq!(one, run(4));
        for (index, (id, club_id, market_id, a, b)) in one.into_iter().enumerate() {
            assert_eq!(club_id as usize, index);
            assert_eq!(market_id as usize, ids.len() + index);
            let both =
                RandomEngine::with_country_stream(CountryPhase::Matchday.key(date, id), || {
                    (RandomEngine::gen_f32(), RandomEngine::gen_f32())
                });
            assert_eq!((a, b), both);
        }
    }

    #[test]
    fn country_unwind_releases_later_ids_and_restores_the_callers_rng() {
        let _seed = RandomEngine::hold_seed_for_test(37);
        let draw = |panic_inside| {
            RandomEngine::with_country_stream(100, || {
                let first = RandomEngine::gen_f64().to_bits();
                if panic_inside {
                    let _ = catch_unwind(|| {
                        RandomEngine::with_country_stream(200, || {
                            RandomEngine::gen_f32();
                            panic!("failed country");
                        })
                    });
                }
                (first, RandomEngine::gen_f64().to_bits())
            })
        };
        assert_eq!(draw(false), draw(true));
        let workers = CountryWorkers::new(3).unwrap();
        let date = NaiveDate::from_ymd_opt(2026, 8, 1).unwrap();
        let finished = AtomicU32::new(0);
        let result = catch_unwind(AssertUnwindSafe(|| {
            workers.map(
                vec![0, 1, 2],
                date,
                CountryPhase::Release,
                |id| *id,
                |id| {
                    assert_ne!(id, 0, "failed first country");
                    PersonIdOrder::before_allocation();
                    finished.fetch_add(1, Ordering::SeqCst)
                },
            )
        }));
        assert!(result.is_err());
        assert_eq!(finished.load(Ordering::SeqCst), 2);
    }
}
