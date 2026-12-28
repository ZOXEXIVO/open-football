use crate::club::player::mind::observation::CareerComparison;
use crate::context::GlobalContext;
use crate::continent::ContinentBuildOutput;
use crate::country::result::transfers::NegotiationPass;
use crate::country::result::transfers::{GlobalFreeAgentPool, GlobalFreeAgentSummary};
use crate::league::result::WorldSnapshot;
use crate::transfers::gate::options::JobBoard;
use crate::transfers::loan::LoanPipeline;
use crate::transfers::market::knowledge::PlacementReachIndex;
use crate::transfers::pipeline::PlayerSummary;
use crate::transfers::scouting::ScoutingPass;
use crate::transfers::view::world::{WorldPool, WorldPoolIndex};
use crate::utils::SimulationProfiler;
use crate::world::SimulatorData;
use crate::world::tick::CountryPhase;
use crate::world::tick::CountryWorkers;
use crate::world::tick::{ContinentPanicMetrics, PhaseObserver, WorldMatchdayResult};
use rayon::prelude::*;
use std::panic::{self, AssertUnwindSafe};

/// The matchday, in two clearly separated halves.
///
/// **Build** is a parallel pass across continents that ONLY produces
/// `Match::make` objects — no engine dispatch happens inside
/// `Continent::simulate`. **Process** is the root-level accumulator:
/// [`WorldMatchdayResult::process`] flattens every continent's matches
/// into one collection, dispatches them in a single
/// `MatchRuntime::engine_pool().play(..)` call, and fans the results back
/// through each continent's post-match pass.
///
/// Why the layering: with one global batch the dispatcher round-robins
/// the entire world's matches across every worker simultaneously, so the
/// fleet stays saturated through the whole matchday. Fanning out once per
/// continent meant small continents dispatched half-empty batches and big
/// ones pinned slow workers as the matchday's tail latency.
///
/// A panic inside one continent must not kill the whole tick — a single
/// buggy state machine or malformed save row would otherwise unwind the
/// Rayon pool and dump the player's save. `AssertUnwindSafe` is sound
/// here because the closure mutates only its own continent (no shared
/// `&mut` state) and holds no locks, so the worker carries no poisoned
/// state across iterations. A failed build substitutes `None`, which
/// keeps the slot's index alignment with `data.continents` and makes the
/// process half emit an empty `ContinentResult` for it.
pub struct MatchdayPhase;

/// What the matchday leaves behind for the rest of the tick: the
/// per-continent results to drain, and the two world snapshots the
/// parallel pass read — parked so the periodic passes can republish them
/// on `data` without rebuilding.
pub struct MatchdayOutcome<'gc> {
    pub matchday: WorldMatchdayResult<'gc>,
    pub world_pool: Vec<PlayerSummary>,
    pub free_agents: Vec<GlobalFreeAgentSummary>,
    pub panicked_continents: u32,
}

impl MatchdayPhase {
    fn world_player_pool(
        data: &SimulatorData,
        today: chrono::NaiveDate,
        window_open: bool,
    ) -> Vec<PlayerSummary> {
        let summaries = |country: &crate::Country| {
            ScoutingPass::collect_player_pool(country, today, window_open)
        };
        if let Some(workers) = CountryWorkers::configured() {
            let countries = data.continents.iter().flat_map(|c| &c.countries).collect();
            return workers
                .map(
                    countries,
                    today,
                    CountryPhase::Snapshot,
                    |country| country.id,
                    summaries,
                )
                .into_iter()
                .flatten()
                .collect();
        }
        data.continents
            .par_iter()
            .flat_map(|continent| continent.countries.par_iter())
            .flat_map_iter(summaries)
            .collect()
    }

    pub fn run<'gc>(data: &mut SimulatorData, ctx: &GlobalContext<'gc>) -> MatchdayOutcome<'gc> {
        let panicks_before = ContinentPanicMetrics::total();

        let phase = SimulationProfiler::phase_scope("Build world snapshots", 0);
        let today = data.date.date();
        let window_open_somewhere = data.is_transfer_window_open_anywhere(today);
        SimulationProfiler::phase("Decide seller fees", 1, || {
            NegotiationPass::decide_seller_fees(data, today)
        });
        if CareerComparison::enabled() {
            SimulationProfiler::phase("Snapshot the loan market", 1, || {
                data.snapshot_loan_market(today)
            });
        }
        SimulationProfiler::phase("Update the job board", 1, || JobBoard::stage(data, today));
        SimulationProfiler::phase("Share scouting tips", 1, || data.share_scout_tips(today));
        let world_pool = SimulationProfiler::phase("Build the world player pool", 1, || {
            Self::world_player_pool(data, today, window_open_somewhere)
        });
        let world_index = SimulationProfiler::phase("Build the market index", 1, || {
            WorldPoolIndex::build(&world_pool).with_market(data)
        });
        if let Some(market) = WorldPool::new(&world_pool, &world_index).development {
            SimulationProfiler::phase("Reconcile loan incentives", 1, || {
                market.reconcile_incentives(data)
            });
            // Scout appointments and agreed loan searches continue even
            // when the last permanent transfer window has closed.
            LoanPipeline::review_placements(data, market, today);
        }
        let free_agents = SimulationProfiler::phase("Snapshot free agents", 1, || {
            GlobalFreeAgentPool::snapshot(data, today)
        });
        let placement_reach = if window_open_somewhere {
            SimulationProfiler::phase("Collect loan placement options", 1, || {
                data.collect_placement_reach()
            })
        } else {
            PlacementReachIndex::default()
        };
        // At the window boundaries the wage world has moved enough that
        // the money axis of `import_capacity` is stale — the Gulf got
        // richer, a league collapsed. The corridor cards are shipped data
        // and never change; only the facts around them do, so this is the
        // whole of the refresh and it runs twice a year.
        if SimulatorData::is_nationality_reseed_day(today) {
            SimulationProfiler::phase("Rebuild the market map", 1, || data.rebuild_market_map());
        }
        drop(phase);

        // Each worker thread gets a Copy of the snapshot (it holds only
        // references) so the borrow checker sees distinct shared borrows
        // of `data.country_info`, `data.indexes` and `data.market_map`
        // alongside the `&mut data.continents` from `par_iter_mut`.
        // Different fields ⇒ split borrow ⇒ safe, which is also why the
        // struct is built here rather than behind a constructor.
        let world = WorldSnapshot {
            date: data.date,
            country_info: &data.country_info,
            indexes: data.indexes.as_ref(),
            world_pool: WorldPool::new(&world_pool, &world_index),
            global_free_agents: &free_agents,
            market_map: &data.market_map,
            placement_reach: &placement_reach,
        };

        let phase = SimulationProfiler::phase_scope("Prepare matchday", 0);
        let builds: Vec<Option<ContinentBuildOutput<'gc>>> = data
            .continents
            .par_iter_mut()
            .map(|continent| {
                let id = continent.id;
                let name = continent.name.clone();
                panic::catch_unwind(AssertUnwindSafe(|| {
                    continent.simulate(ctx.with_continent(id), world)
                }))
                .map_err(|payload| ContinentPanicMetrics::swallow(&payload, "simulate", id, &name))
                .ok()
            })
            .collect();
        drop(phase);

        PhaseObserver::notify("matchday_build", data);
        let mut matchday = WorldMatchdayResult::from_builds(builds);

        let phase = SimulationProfiler::phase_scope("Process matchday", 0);
        matchday.process(&mut data.continents, world);
        drop(phase);
        SimulationProfiler::phase("Release matchday indexes", 0, || {
            drop((placement_reach, world_index))
        });

        MatchdayOutcome {
            matchday,
            world_pool,
            free_agents,
            panicked_continents: (ContinentPanicMetrics::total() - panicks_before) as u32,
        }
    }
}
