//! Root-level matchday result.
//!
//! `WorldMatchdayResult` is the single value the simulator carries
//! through one matchday tick. The per-continent `Continent::simulate`
//! pass ONLY builds `Match::make` objects and adds its
//! `ContinentBuildOutput` here — no engine dispatch happens during
//! "simulate". The dispatch is then performed once globally by
//! `WorldMatchdayResult::process`, which aggregates every continent's
//! matches into ONE batch, calls `MatchRuntime::engine_pool().play(..)`
//! exactly once, and fans the results back through each continent's
//! post-match pass.
//!
//! Why this layering: the previous shape had `engine_pool().play` per
//! continent — small continents dispatched half-empty batches, and
//! the worker fleet was fanned out one continent at a time. With one
//! global batch the DistributedDispatcher round-robins the entire
//! world's matches across every worker simultaneously, so the fleet
//! stays saturated through the whole matchday.
//!
//! Lifecycle in `FootballSimulator::simulate_with`:
//!   1. Per-continent parallel `Continent::simulate` → fills
//!      `WorldMatchdayResult::builds` with `Option<ContinentBuildOutput>`
//!      (None for build panics).
//!   2. `WorldMatchdayResult::process(continents, world)` — root
//!      dispatch + per-continent fan-out, populates
//!      `self.continents` with `Vec<ContinentResult>`.
//!   3. `drain_into` consumes the wrapper and routes every
//!      `ContinentResult::process` into `data` and the tick's
//!      `SimulationResult`, then ends the transfer drain with one
//!      world-wide interest sweep for everyone signed or moved.

use std::any::Any;
use std::cmp::Reverse;
use std::mem::take;
use std::ops::Range;
use std::panic::{self, AssertUnwindSafe};
use std::thread;

use log::info;
use rayon::iter::{ParallelBridge, ParallelIterator};

use super::country_workers::{CountryPhase, CountryWorkers};
use crate::MatchRuntime;
use crate::club::player::model::settlement::AssuranceOutcome;
use crate::continent::{
    Continent, ContinentBuildOutput, ContinentBuildState, ContinentResult, CountryWork,
};
use crate::country::CountryResult;
use crate::country::result::transfers::{TransferTail, TransferTick};
use crate::league::result::WorldSnapshot;
use crate::r#match::{Match, MatchResult};
use crate::transfers::pool::FreeAgentBumpBatch;
use crate::utils::PerformanceProfiler;
use crate::utils::random::engine::RandomEngine;
use crate::world::SimulatorData;

use super::{ContinentPanicMetrics, SimulationResult};

#[derive(Default)]
pub struct WorldMatchdayResult<'gc> {
    /// Per-continent build outputs in `data.continents` order.
    /// Populated by the simulate phase; drained by `process`. `None`
    /// for continents whose build panicked.
    pub builds: Vec<Option<ContinentBuildOutput<'gc>>>,
    /// Per-continent results. Empty before `process`; one entry per
    /// continent (in `data.continents` order) afterwards.
    pub continents: Vec<ContinentResult>,
    /// Number of matches dispatched in this tick's GLOBAL engine_pool
    /// batch. `0` before `process` runs, and on idle days.
    pub dispatched: usize,
}

impl<'gc> WorldMatchdayResult<'gc> {
    pub fn new() -> Self {
        WorldMatchdayResult {
            builds: Vec::new(),
            continents: Vec::new(),
            dispatched: 0,
        }
    }

    /// Construct from a pre-collected build list. Used by the
    /// simulator after its per-continent parallel `simulate` pass.
    pub fn from_builds(builds: Vec<Option<ContinentBuildOutput<'gc>>>) -> Self {
        WorldMatchdayResult {
            builds,
            continents: Vec::new(),
            dispatched: 0,
        }
    }

    /// Append a single continent's build output. Available so non-
    /// parallel callers (tests, ad-hoc tools) can drive the same
    /// pipeline one continent at a time.
    pub fn add(&mut self, output: ContinentBuildOutput<'gc>) {
        self.builds.push(Some(output));
    }

    /// Record a panicked continent so the index alignment with
    /// `data.continents` is preserved through `process`.
    pub fn add_panicked(&mut self) {
        self.builds.push(None);
    }

    /// Total `Match::make` count across every continent's build —
    /// the size of the single global batch `process` will dispatch.
    pub fn match_total(&self) -> usize {
        self.builds.iter().flatten().map(|b| b.matches.len()).sum()
    }

    /// Root-level dispatch + per-continent process. Aggregates EVERY
    /// continent's `Match::make` outputs into ONE global `Vec<Match>`,
    /// calls `MatchRuntime::engine_pool().play(..)` exactly once
    /// (so the DistributedDispatcher round-robins the whole tick's
    /// matchday across the worker fleet), then fans the resulting
    /// `Vec<MatchResult>` back through each continent's post-match
    /// pass in parallel.
    ///
    /// After this returns, `self.builds` is empty (its matches and
    /// resume state were consumed) and `self.continents` holds one
    /// `ContinentResult` per slot in build order — the caller drains
    /// AI requests, runs the periodic sub-phases, batches the
    /// cross-country signing-interest cleanup, and finally calls
    /// `drain_into` to fan results into `data` + the tick result.
    ///
    /// `continents` is `&mut data.continents` — taken as a split
    /// borrow alongside the immutable `world` snapshot.
    pub fn process(&mut self, continents: &mut [Continent], world: WorldSnapshot<'_>) {
        let builds = take(&mut self.builds);

        // 1. Flatten every continent's matches into one global Vec
        //    while remembering each continent's slice as a `Range`
        //    so we can split results back without re-grouping by id.
        let mut global_matches: Vec<Match> = Vec::new();
        let mut continent_ranges: Vec<Range<usize>> = Vec::with_capacity(builds.len());
        let mut build_states: Vec<Option<ContinentBuildState<'gc>>> =
            Vec::with_capacity(builds.len());
        for build in builds {
            let start = global_matches.len();
            match build {
                Some(ContinentBuildOutput { matches, state, .. }) => {
                    global_matches.extend(matches);
                    continent_ranges.push(start..global_matches.len());
                    build_states.push(Some(state));
                }
                None => {
                    continent_ranges.push(start..start);
                    build_states.push(None);
                }
            }
        }

        // 2. ONE global engine_pool dispatch. The DistributedDispatcher
        //    sees a single batch covering the whole world's matchday
        //    and round-robins it across every connected worker —
        //    no per-continent fan-out, no half-empty batches.
        self.dispatched = global_matches.len();
        let phase = PerformanceProfiler::phase_scope("A2a_engine_dispatch", 1);
        let global_results: Vec<MatchResult> = if self.dispatched == 0 {
            Vec::new()
        } else {
            info!(
                "world matchday: dispatching {} matches in one global batch",
                self.dispatched
            );
            MatchRuntime::engine_pool().play(global_matches)
        };
        drop(phase);

        // 3. Hand each continent its share of the results, in the order
        //    the ranges were captured — consecutive, so draining the
        //    global batch front to back moves every result exactly once.
        let phase = PerformanceProfiler::phase_scope("A2a_result_split", 1);
        let mut played = global_results.into_iter();
        let per_continent: Vec<Vec<MatchResult>> = continent_ranges
            .iter()
            .map(|r| played.by_ref().take(r.len()).collect())
            .collect();
        drop(phase);

        // 4. Every country of every continent in one queue, heaviest
        //    first, so the countries that set the tail start first and
        //    the light ones fill in behind them. A panic still costs its
        //    whole continent: recorded once on the global counter and
        //    substituted with an empty result, same shape as the
        //    simulate-side guard.
        let phase = PerformanceProfiler::phase_scope("A2b_continent_fanout", 1);
        let identities: Vec<(u32, String, bool)> = continents
            .iter()
            .zip(&build_states)
            .map(|(continent, state)| (continent.id, continent.name.clone(), state.is_some()))
            .collect();
        let mut queue: Vec<(usize, usize, CountryWork<'_, 'gc>)> = Vec::new();
        for (continent_idx, ((continent, state), results)) in continents
            .iter_mut()
            .zip(build_states)
            .zip(per_continent)
            .enumerate()
        {
            if let Some(state) = state {
                for (country_idx, work) in continent
                    .country_work(state, results)
                    .into_iter()
                    .enumerate()
                {
                    queue.push((continent_idx, country_idx, work));
                }
            }
        }
        queue.sort_by_key(|(_, _, work)| Reverse(work.weight()));
        let mut done = Self::run_countries(queue, world);
        done.sort_unstable_by_key(|(continent_idx, country_idx, _)| (*continent_idx, *country_idx));

        let mut countries: Vec<Vec<CountryResult>> =
            identities.iter().map(|_| Vec::new()).collect();
        let mut panics: Vec<Option<Box<dyn Any + Send>>> =
            identities.iter().map(|_| None).collect();
        for (continent_idx, _, outcome) in done {
            match outcome {
                Ok(result) => countries[continent_idx].push(result),
                Err(payload) => {
                    panics[continent_idx].get_or_insert(payload);
                }
            }
        }
        self.continents = identities
            .into_iter()
            .zip(countries)
            .zip(panics)
            .map(|(((id, name, built), countries), panic)| match panic {
                Some(payload) => {
                    ContinentPanicMetrics::swallow(&payload, "process", id, &name);
                    ContinentResult::new(id, Vec::new(), Vec::new())
                }
                None if built => ContinentResult::new(id, countries, Vec::new()),
                None => ContinentResult::new(id, Vec::new(), Vec::new()),
            })
            .collect();
        drop(phase);
    }

    fn run_countries(
        queue: Vec<(usize, usize, CountryWork<'_, '_>)>,
        world: WorldSnapshot<'_>,
    ) -> Vec<(usize, usize, thread::Result<CountryResult>)> {
        let Some(workers) = CountryWorkers::configured() else {
            return queue
                .into_iter()
                .par_bridge()
                .map(|(continent_idx, country_idx, work)| {
                    let outcome = panic::catch_unwind(AssertUnwindSafe(|| work.run(world)));
                    (continent_idx, country_idx, outcome)
                })
                .collect();
        };
        // Each phase can allocate from the real ordered person ID sequences.
        // Complete the club phase world-wide before asking clubs to scout:
        // one country's academy then never queues behind another's loan scan.
        let date = world.date.date();
        let clubs = workers.map(
            queue,
            date,
            CountryPhase::Matchday,
            |(_, _, work)| work.country_id(),
            |(continent_idx, country_idx, work)| {
                let id = work.country_id();
                let prepared = panic::catch_unwind(AssertUnwindSafe(|| work.process_clubs(world)))
                    .map(|market| (market, RandomEngine::pause_country_stream()));
                (continent_idx, country_idx, id, prepared)
            },
        );
        workers.map(
            clubs,
            date,
            CountryPhase::Matchday,
            |(_, _, id, _)| *id,
            |(continent_idx, country_idx, _, prepared)| {
                let outcome = prepared.and_then(|(market, stream)| {
                    panic::catch_unwind(AssertUnwindSafe(|| {
                        RandomEngine::resume_country_stream(stream);
                        market.run(world)
                    }))
                });
                (continent_idx, country_idx, outcome)
            },
        )
    }

    /// Collect every domestically-signed player id staged on each
    /// country's `DeferredTransferOps`, for the drain's world-wide
    /// interest sweep.
    fn collect_domestic_signed_ids(&self) -> Vec<u32> {
        self.continents
            .iter()
            .flat_map(|cr| cr.countries.iter())
            .filter_map(|country_r| country_r.deferred_transfer_ops.as_ref())
            .flat_map(|ops| ops.domestic_signed_ids.iter().copied())
            .collect()
    }

    /// Aggregate every country's free-agent market bumps (offer / reject
    /// / block-reason) into one [`FreeAgentBumpBatch`]. Fed to the
    /// world-wide `apply_free_agent_market_bumps_batch` pass so the
    /// `data.free_agents` pool is walked ONCE per tick instead of once
    /// per country (the per-country drain was `O(countries × pool)`).
    pub fn collect_free_agent_bumps(&self) -> FreeAgentBumpBatch<'_> {
        let mut batch = FreeAgentBumpBatch::default();
        for ops in self
            .continents
            .iter()
            .flat_map(|cr| cr.countries.iter())
            .filter_map(|country_r| country_r.deferred_transfer_ops.as_ref())
        {
            batch.offered_ids.push(&ops.global_offered_ids);
            batch.rejected_ids.push(&ops.global_rejected_ids);
            batch.block_reasons.push(&ops.global_block_reasons);
        }
        batch
    }

    /// Country ids whose season just rolled over this tick (any of their
    /// leagues flagged `new_season_started`). Fed to the parallel
    /// season-start career-history snapshot so every just-ended-season
    /// country is snapshotted in one fan-out before the serial drain
    /// runs the cross-country loan returns.
    pub fn collect_new_season_country_ids(&self) -> Vec<u32> {
        self.continents
            .iter()
            .flat_map(|cr| cr.countries.iter())
            .filter(|country_r| country_r.leagues.iter().any(|l| l.new_season_started))
            .map(|country_r| country_r.country_id)
            .collect()
    }

    /// Final drain. Consumes `self` and routes every continent's
    /// post-match work back into `data` and the tick's
    /// `SimulationResult` (match storage, transfer execution, league
    /// result push, continental cup matchday, etc.). After this
    /// returns there is no per-continent matchday state left for the
    /// rest of the tick.
    pub fn drain_into(mut self, data: &mut SimulatorData, result: &mut SimulationResult) {
        let date = data.date.date();
        PerformanceProfiler::phase("C7_confirm_purchases", 1, || {
            data.confirm_future_purchases(date)
        });
        let signed = self.collect_domestic_signed_ids();
        let moving_coaches = self.take_promises_for_departing_staff();
        let drain = PerformanceProfiler::phase_scope("C7_continent_results", 1);
        let tails: Vec<TransferTail> = self
            .continents
            .into_iter()
            .flat_map(|continent_result| continent_result.process(data, result))
            .collect();
        drop(drain);
        for promise in moving_coaches {
            promise.deliver(data);
        }
        PerformanceProfiler::phase("C7_settle_purchases", 1, || {
            data.settle_future_purchases(date)
        });
        PerformanceProfiler::phase("C7_finish_transfers", 1, || {
            TransferTick::conclude(data, signed, tails, date)
        });
    }

    fn take_promises_for_departing_staff(&mut self) -> Vec<AssuranceOutcome> {
        // A dismissed coach has already left the team. His country still holds
        // him until its results place him in the pool or a new job.
        let moving: rustc_hash::FxHashSet<_> = self
            .continents
            .iter()
            .flat_map(|continent| &continent.countries)
            .flat_map(|country| &country.deferred_global_ops.free_agent_staff)
            .map(|staff| staff.id)
            .collect();
        let mut promises = Vec::new();
        if !moving.is_empty() {
            for country in self.continents.iter_mut().flat_map(|c| &mut c.countries) {
                promises.extend(
                    country
                        .deferred_global_ops
                        .football_assurances
                        .extract_if(.., |receipt| {
                            receipt.id.speaker.is_some_and(|id| moving.contains(&id))
                        }),
                );
            }
        }
        promises
    }
}
