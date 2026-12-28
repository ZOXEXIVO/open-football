//! Shipped database, ordinary world ticks. Run separately because generation,
//! worker pools and the observational hooks are process-wide.
mod audit;
mod cohorts;
mod competitions;
mod market;
mod observer;
mod pathways;
mod report;
mod tests;

use self::observer::Witness;
use self::report::Report;
use chrono::{Datelike, Days, NaiveDate};
use database::{DatabaseGenerator, DatabaseLoader, WorldStart};
use rayon::ThreadPoolBuilder;
use simulator_core::club::player::mind::observation::CareerComparison;
use simulator_core::club::player::training::observation::TrainingObservation;
use simulator_core::r#match::squad::selection::observation::SelectionObservation;
use simulator_core::utils::SimulationProfiler;
use simulator_core::utils::random::engine::RandomEngine;
use simulator_core::world::{CountryWorkers, SimulatorData};
use simulator_core::{FootballSimulator, MatchRuntime};
use std::env::var;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::num::NonZeroUsize;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

struct Run {
    start: NaiveDate,
    through: NaiveDate,
    horizon: NaiveDate,
    seed: u64,
    workers: NonZeroUsize,
    control: bool,
    observe: bool,
    output: PathBuf,
}
impl Run {
    const STUB: bool = cfg!(feature = "match-stub");
    fn mode() -> &'static str {
        if Self::STUB { "match-stub" } else { "full" }
    }
    fn settings() -> Self {
        let start = NaiveDate::from_ymd_opt(2026, 8, 1).unwrap();
        let horizon = start
            .with_year(if Self::STUB { 2038 } else { 2027 })
            .unwrap();
        let days = var("JOURNEY_DAYS").map_or((horizon - start).num_days(), |s| s.parse().unwrap());
        assert!(days > 0);
        let workers = var("JOURNEY_WORKERS").map_or(16, |s| s.parse().unwrap());
        Self {
            start,
            horizon,
            through: start.checked_add_days(Days::new(days as u64)).unwrap(),
            seed: var("JOURNEY_SEED").map_or(17, |s| s.parse().unwrap()),
            workers: NonZeroUsize::new(workers).unwrap(),
            control: var("JOURNEY_ARM").as_deref() == Ok("control"),
            observe: var("JOURNEY_OBSERVER").as_deref() != Ok("off"),
            output: var("JOURNEY_OUT").map_or_else(
                |_| PathBuf::from("target/journeys").join(Self::mode()),
                PathBuf::from,
            ),
        }
    }
    fn world(&self, reader: &Arc<Witness>) -> SimulatorData {
        ThreadPoolBuilder::new()
            .num_threads(1)
            .build_global()
            .unwrap();
        RandomEngine::set_seed(self.seed);
        CountryWorkers::configure(self.workers).unwrap();
        WorldStart::pin_generation_date(self.start).unwrap();
        MatchRuntime::set_recordings_mode(false);
        MatchRuntime::init_engine_pool(self.workers.get());
        if self.observe {
            assert!(CareerComparison::install(
                self.control,
                Some(reader.clone())
            ));
            assert!(TrainingObservation::install(reader.clone()));
            assert!(SelectionObservation::install(reader.clone()));
        } else {
            assert!(CareerComparison::install(self.control, None));
        }
        let mut data = DatabaseLoader::load();
        if let Ok(domestic) = var("JOURNEY_DOMESTIC") {
            // Keep every association eligible for internationals. Restrict
            // domestic work by complete pyramids before building the indexes.
            let ids: Vec<_> = domestic
                .split(',')
                .map(|slug| {
                    data.countries
                        .iter()
                        .find(|c| c.slug == slug)
                        .expect("country slug")
                        .id
                })
                .collect();
            data.leagues.retain(|l| ids.contains(&l.country_id));
            data.clubs.retain(|c| ids.contains(&c.country_id));
            assert!(
                ids.iter()
                    .all(|id| data.clubs.iter().any(|c| c.country_id == *id))
            );
            println!(
                "domestic={domestic} clubs={} associations={}",
                data.clubs.len(),
                data.countries.len()
            );
        }
        let world = DatabaseGenerator::generate(&data);
        assert_eq!(world.date.date(), self.start);
        world
    }
}
#[tokio::test]
#[ignore = "runs the shipped world for twelve seasons with match-stub or one season with full matches"]
async fn shipped_world_career_journey() {
    let run = Run::settings();
    let reader = Arc::new(Witness::default());
    let mut report = Report::open(&run);
    let mut world = run.world(&reader);
    let mut competitions = competitions::Audit::open(&run, &world);
    let start = Instant::now();
    report.opening(&world);
    if run.observe {
        report.paths.opening(&world);
    }
    let mut day = 0;
    let mut scores = DefaultHasher::new();
    while world.date.date() < run.through {
        let date = world.date.date();
        let tick = Instant::now();
        let result = FootballSimulator::simulate(&mut world).await;
        report.tick_time += tick.elapsed();
        if result.panicked_continents != 0 || world.date.date() != date.succ_opt().unwrap() {
            report.failure(
                date,
                0,
                "incomplete_tick",
                format!("panicked_continents={}", result.panicked_continents),
            );
            break;
        }
        day += 1;
        let mut played: Vec<_> = result
            .match_results
            .iter()
            .map(|m| {
                let raw = m.details.as_ref();
                (
                    raw.and_then(|r| r.fixture.and_then(|f| f.identity)),
                    m.score.home_team.get(),
                    m.score.away_team.get(),
                    raw.and_then(|r| r.advancing_team()),
                )
            })
            .collect();
        played.sort_unstable();
        (date, played).hash(&mut scores);
        if let Some(audit) = &mut competitions {
            audit.observe(date, &world, &result.match_results, &reader, &mut report);
        }
        report.games(date, &result.match_results, &reader);
        let last = world.date.date() == run.through;
        let anniversary = world.date.date().ordinal()
            == run.start.with_year(world.date.year()).unwrap().ordinal();
        if run.observe {
            report.drain(date, &reader);
            report.market(&world, date);
            if day == 1 || day % 7 == 0 || last || anniversary {
                report.rosters(&world, date, day, anniversary || last);
                report.training(date, &reader);
            }
        }
        if day == 1 || day % 7 == 0 || last || anniversary {
            report.checkpoint(&run, &world, start.elapsed(), day);
        }
    }
    SimulationProfiler::report("career journey");
    if let Some(audit) = &mut competitions {
        audit.close(world.date.date(), &mut report);
    }
    report.finish(&run, &world, start.elapsed());
    println!(
        "scores={:016x} decisions={:016x} next_draw={}",
        scores.finish(),
        Report::decision_signature(&world),
        RandomEngine::gen_f64()
    );
    assert_eq!(world.date.date(), run.through);
    assert_eq!(report.failures, 0);
}
