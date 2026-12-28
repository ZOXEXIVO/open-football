//! Run the daily simulation with the shipped data and the stub feature.
//! Run `cargo profile-simulation` from the repository root.
#![cfg_attr(not(test), forbid(clippy::too_many_lines))]
#![cfg_attr(test, allow(clippy::too_many_lines))]

mod heap;

use chrono::{Datelike, Days, NaiveDate};
use core::utils::random::engine::RandomEngine;
use core::{FootballSimulator, MatchRuntime, SimulationProfiler};
use database::{DatabaseGenerator, DatabaseLoader, WorldStart};
use heap::Heap;
use rayon::current_num_threads;
use std::env::var;
use std::time::Instant;
use tokio::runtime::Builder;

fn main() {
    let start = NaiveDate::from_ymd_opt(2026, 8, 1).unwrap();
    let end = var("OF_DAYS").map_or_else(
        |_| start.with_year(start.year() + 5).unwrap(),
        |days| start + Days::new(days.parse().unwrap()),
    );
    assert!(start < end);
    WorldStart::pin_generation_date(start).unwrap();
    RandomEngine::set_seed(17);
    MatchRuntime::set_recordings_mode(false);
    MatchRuntime::init_engine_pool(current_num_threads());
    let mut data = DatabaseLoader::load();
    if let Ok(domestic) = var("OF_DOMESTIC") {
        let ids: Vec<_> = domestic
            .split(',')
            .map(|slug| {
                data.countries
                    .iter()
                    .find(|country| country.slug == slug)
                    .expect("country slug")
                    .id
            })
            .collect();
        data.clubs.retain(|club| ids.contains(&club.country_id));
        data.leagues
            .retain(|league| ids.contains(&league.country_id));
        assert!(
            ids.iter()
                .all(|id| data.clubs.iter().any(|club| club.country_id == *id))
        );
        eprintln!("domestic={domestic}");
    }
    eprintln!(
        "match-stub {start}..{end} threads={} clubs={} associations={}",
        current_num_threads(),
        data.clubs.len(),
        data.countries.len()
    );
    let mut world = DatabaseGenerator::generate(&data);
    drop(data);
    assert_eq!(world.date.date(), start);
    let runtime = Builder::new_current_thread().build().unwrap();
    SimulationProfiler::install_allocation_probe(Heap::probe());
    let mut games = 0;
    let mut elapsed = 0.0;
    let opening = Heap::process();
    while world.date.date() < end {
        let date = world.date.date();
        let tick = Instant::now();
        let result = runtime.block_on(FootballSimulator::simulate(&mut world));
        elapsed += tick.elapsed().as_secs_f64();
        assert_eq!(result.panicked_continents, 0, "{date}");
        let next = world.date.date();
        assert_eq!(next, date.succ_opt().unwrap());
        games += result.match_results.len();
        let days = (next - start).num_days();
        let report = next == end || (next.month(), next.day()) == (8, 1);
        if days == 1 || days % 28 == 0 || report {
            let count = Heap::process().since(opening);
            eprintln!(
                "through={next} days={days} games={games} seconds={elapsed:.3} ms/day={:.2} allocs={} reallocs={} bytes={}",
                elapsed * 1e3 / days as f64,
                count.allocations,
                count.reallocations,
                count.bytes
            );
        }
        if report {
            SimulationProfiler::report(&next.to_string());
        }
    }
}
