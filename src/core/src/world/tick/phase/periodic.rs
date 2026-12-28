use crate::context::SimulationContext;
use crate::continent::{ContinentAwardOutcome, ContinentResult};
use crate::transfers::pipeline::approach::ApproachPass;
use crate::utils::{DateUtils, SimulationProfiler};
use crate::world::SimulatorData;
use crate::world::tick::phase::MatchdayOutcome;
use crate::world::tick::{SimulationResult, WorldMatchdayResult};
use rayon::prelude::*;
use rustc_hash::FxHashSet;

/// Everything the matchday deferred, plus the calendar's own work.
///
/// The passes here are ordered by what they must see: the free-agent
/// bumps read the deferred ops *before* the drain commits them, and the
/// season snapshot freezes a borrowing club's loanees
/// *before* the drain's loan returns move them home.
pub struct PeriodicPasses;

impl PeriodicPasses {
    pub fn run(
        data: &mut SimulatorData,
        outcome: MatchdayOutcome<'_>,
        result: &mut SimulationResult,
    ) {
        let today = data.date.date();
        let MatchdayOutcome {
            matchday,
            world_pool,
            free_agents,
            ..
        } = outcome;

        // The matchday's parallel pass read these snapshots directly; we
        // republish the same view here so any caller that reaches for the
        // `daily_*` caches (test harnesses, continental-cup paths) finds
        // it. Cleared at the end of the phase so the next tick rebuilds.
        data.daily_world_player_pool = Some(world_pool);
        data.daily_global_free_agents = Some(free_agents);

        Self::continent_periodic(data, today);
        Self::free_agent_bumps(data, &matchday, today);
        Self::free_agent_development(data);
        Self::season_snapshot(data, &matchday, today);

        let _phase = SimulationProfiler::phase_scope("Apply results and transfers", 0);
        matchday.drain_into(data, result);

        // Freeing a whole world of summaries is serial work nothing waits
        // on, so a pool worker does it while the tick carries on.
        let pool = data.daily_world_player_pool.take();
        let free_agents = data.daily_global_free_agents.take();
        rayon::spawn(move || drop((pool, free_agents)));
    }

    /// Monthly rankings, quarterly economic zone, yearly regulations and
    /// the year-end continental award. Each closure mutates only its own
    /// continent, so they run in parallel — these are the four heaviest
    /// periodic walks (rankings and economics aggregate every club; the
    /// award walks every player in every team in every league), which is
    /// why they are not left inside the serial drain.
    ///
    /// Applying the award is serial: `data.player_mut` resolves against
    /// every continent. Small N — three nominees and a winner per
    /// continent per year.
    fn continent_periodic(data: &mut SimulatorData, today: chrono::NaiveDate) {
        let phase = SimulationProfiler::phase_scope("Run periodic continent updates", 0);
        let award_outcomes: Vec<ContinentAwardOutcome> = data
            .continents
            .par_iter_mut()
            .filter_map(|continent| {
                if DateUtils::is_month_beginning(today) {
                    ContinentResult::update_continental_rankings(continent);
                }
                if DateUtils::is_quarter_start(today) {
                    ContinentResult::update_economic_zone(continent);
                }
                if DateUtils::is_year_start(today) {
                    ContinentResult::update_continental_regulations(continent, today);
                }
                DateUtils::is_year_end(today)
                    .then(|| ContinentResult::build_continental_award_outcome(continent, today))
            })
            .collect();
        drop(phase);

        let _phase = SimulationProfiler::phase_scope("Apply continent awards", 0);
        for outcome in award_outcomes {
            ContinentResult::apply_continental_award_outcome(data, outcome, today);
        }
    }

    /// The free-agent bumps the matchday staged rather than ran. They used
    /// to fire per country and walk the whole pool each time —
    /// `O(countries × pool)`; aggregating first turns them into one pass.
    fn free_agent_bumps(
        data: &mut SimulatorData,
        matchday: &WorldMatchdayResult<'_>,
        today: chrono::NaiveDate,
    ) {
        let _phase = SimulationProfiler::phase_scope("Update free agent interest", 0);
        let bumps = matchday.collect_free_agent_bumps();
        ApproachPass::apply_free_agent_market_bumps_batch(data, &bumps, today);
    }

    /// Unattached players still age: the same weekly tick as everyone's.
    /// With no club there is no session and no match, so nothing grows
    /// but a body still maturing.
    fn free_agent_development(data: &mut SimulatorData) {
        let _phase = SimulationProfiler::phase_scope("Develop free agents", 0);
        let weekly = SimulationContext::new(data.date).is_week_beginning();
        let today = data.date.date();
        data.free_agents
            .par_iter_mut()
            .filter(|p| !p.retired)
            .for_each(|p| {
                p.recover_unattached(today);
                if weekly {
                    p.process_development(today);
                }
            });
    }

    /// Season-start career-history snapshot, fanned out across countries
    /// × clubs in one pass. Runs BEFORE the drain so borrowing clubs
    /// freeze their loanees' stats before the cross-country loan returns
    /// inside the drain move them home. Country-local mutation only ⇒
    /// safe in `countries.par_iter_mut`.
    fn season_snapshot(
        data: &mut SimulatorData,
        matchday: &WorldMatchdayResult<'_>,
        today: chrono::NaiveDate,
    ) {
        let _phase = SimulationProfiler::phase_scope("Save season histories", 0);
        let new_season: FxHashSet<u32> = matchday
            .collect_new_season_country_ids()
            .into_iter()
            .collect();
        if new_season.is_empty() {
            return;
        }
        data.continents
            .par_iter_mut()
            .flat_map(|c| c.countries.par_iter_mut())
            .for_each(|country| {
                if new_season.contains(&country.id) {
                    country.snapshot_season_statistics(today);
                }
            });
    }
}
