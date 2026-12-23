//! Run one census per process. Generation, the random seed and observers are global.
mod comparison;
mod detail;
mod profiles;
mod season;

use chrono::{Datelike, Days, NaiveDate};
use database::{DatabaseGenerator, DatabaseLoader, WorldStart};
use rayon::ThreadPoolBuilder;
use season::Season;
use simulator_core::club::player::development::SkillKey;
use simulator_core::utils::random::engine::RandomEngine;
use simulator_core::world::{CountryWorkers, SimulatorData};
use simulator_core::{FootballSimulator, MatchRuntime, Player, TeamType};
use std::env::{current_exe, var};
use std::fs::{File, create_dir_all, read};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{BufWriter, Write};
use std::mem::size_of;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use sysinfo::{ProcessesToUpdate, System, get_current_pid};

type Table = BufWriter<File>;
type Skills = [f32; SkillKey::ALL.len()];

struct Run {
    start: NaiveDate,
    seed: u64,
    workers: usize,
    country: Option<u32>,
    output: PathBuf,
    days: u64,
    mode: String,
}

impl Run {
    fn settings() -> Self {
        let start = NaiveDate::from_ymd_opt(2026, 8, 1).unwrap();
        let country = var("SKILL_COUNTRY").ok().map(|s| s.parse().unwrap());
        let output =
            var("SKILL_OUT").map_or_else(|_| PathBuf::from("target/development"), PathBuf::from);
        create_dir_all(&output).unwrap();
        Self {
            start,
            seed: var("SKILL_SEED").map_or(17, |s| s.parse().unwrap()),
            workers: var("SKILL_WORKERS").map_or(if country.is_some() { 4 } else { 16 }, |s| {
                s.parse().unwrap()
            }),
            country,
            output,
            days: var("SKILL_DAYS").map_or(1461, |s| s.parse().unwrap()),
            mode: var("SKILL_MODE").unwrap_or_else(|_| "detail".into()),
        }
    }

    fn table(&self, name: &str, header: &str) -> Table {
        let mut file =
            BufWriter::with_capacity(256 * 1024, File::create(self.output.join(name)).unwrap());
        writeln!(file, "{header}").unwrap();
        file
    }

    fn world(&self) -> SimulatorData {
        ThreadPoolBuilder::new()
            .num_threads(1)
            .build_global()
            .unwrap();
        RandomEngine::set_seed(self.seed);
        CountryWorkers::configure(self.workers.try_into().unwrap()).unwrap();
        WorldStart::pin_generation_date(self.start).unwrap();
        MatchRuntime::set_recordings_mode(false);
        MatchRuntime::init_engine_pool(self.workers);
        let mut db = DatabaseLoader::load();
        if let Some(id) = self.country {
            db.countries.retain(|c| c.id == id);
            assert_eq!(db.countries.len(), 1);
        }
        let world = DatabaseGenerator::generate(&db);
        assert_eq!(world.date.date(), self.start);
        world
    }

    fn metadata(&self, world: &SimulatorData) {
        let fingerprint = |bytes: &[u8]| {
            let mut hasher = DefaultHasher::new();
            bytes.hash(&mut hasher);
            hasher.finish()
        };
        let build = fingerprint(&read(current_exe().unwrap()).unwrap());
        let data = fingerprint(include_bytes!("../database/src/data/database.db"));
        let countries = world
            .continents
            .iter()
            .flat_map(|c| &c.countries)
            .collect::<Vec<_>>();
        let clubs: usize = countries.iter().map(|c| c.clubs.len()).sum();
        let ids = countries
            .iter()
            .map(|c| c.id.to_string())
            .collect::<Vec<_>>()
            .join(",");
        let scope = if self.country.is_some() {
            "restricted"
        } else {
            "world"
        };
        let mut log = self.table(
            "run.txt",
            "match-stub (binary and embedded database fingerprints)",
        );
        writeln!(
            log,
            "build={build:016x} database={data:016x} mode={} start={} days={} seed={} workers={} \
             rayon=1 scope={scope} countries={ids} clubs={clubs} players={} player_bytes={}",
            self.mode,
            self.start,
            self.days,
            self.seed,
            self.workers,
            Season::players(world).count(),
            size_of::<Player>()
        )
        .unwrap();
    }
}

struct Progress {
    file: Table,
    start: Instant,
    simulation: Duration,
    system: System,
    peak: u64,
}

impl Progress {
    fn new(run: &Run) -> Self {
        Self {
            file: run.table(
                "ticks.txt",
                "day date through games missing seconds tick_seconds peak_bytes",
            ),
            start: Instant::now(),
            simulation: Duration::ZERO,
            system: System::new().unwrap(),
            peak: 0,
        }
    }

    fn validate(date: NaiveDate, through: NaiveDate, failures: usize) {
        assert_eq!(failures, 0, "continent panic on {date}");
        assert_eq!(date.succ_opt(), Some(through), "incomplete tick on {date}");
    }

    fn completed(&mut self, run: &Run, day: u64, through: NaiveDate, season: &Season) {
        let date = run.start + Days::new(day - 1);
        assert_eq!(date.succ_opt(), Some(through));
        let check = day == 1 || day.is_multiple_of(7) || day == run.days;
        if check {
            let pid = get_current_pid().unwrap();
            self.system.refresh_memory();
            self.system
                .refresh_processes(ProcessesToUpdate::Some(&[pid]), true);
            self.peak = self.peak.max(self.system.process(pid).unwrap().memory());
        }
        writeln!(
            self.file,
            "{day} {date} {through} {} {} {:.3} {:.3} {}",
            season.games,
            season.missing,
            self.start.elapsed().as_secs_f64(),
            self.simulation.as_secs_f64(),
            self.peak
        )
        .unwrap();
        self.file.flush().unwrap();
        if check {
            assert!(
                self.peak < 30_000_000_000 && self.system.available_memory() > 1_000_000_000,
                "memory limit at {through}, see ticks.txt"
            );
        }
    }
}

#[tokio::test]
#[ignore = "four seasons with process-wide worker pools"]
async fn development_census() {
    let run = Run::settings();
    let mut world = run.world();
    run.metadata(&world);
    if run.mode == "profiles" {
        profiles::Profiles::run(&run, &world);
        return;
    }
    if run.mode == "paired" {
        comparison::Comparison::run(&run, &world);
        return;
    }
    assert!(matches!(run.mode.as_str(), "detail" | "annual"));
    let mut progress = Progress::new(&run);
    let mut season = Season::new(&run);
    season.snapshot(&world);
    for day in 1..=run.days {
        let date = world.date.date();
        if let Some(reader) = &mut season.detail {
            reader.before(&world);
        }
        let tick = Instant::now();
        let result = FootballSimulator::simulate(&mut world).await;
        progress.simulation += tick.elapsed();
        let through = world.date.date();
        Progress::validate(date, through, result.panicked_continents as usize);
        season.matches(&world, date, &result.match_results);
        if day.is_multiple_of(7) {
            season.week(&world);
        }
        if through == run.start.with_year(through.year()).unwrap() || day == run.days {
            season.snapshot(&world);
        }
        progress.completed(&run, day, through, &season);
    }
    season.finish(&world);
    if run.days == 0 {
        println!("next_draw={}", RandomEngine::gen_f32());
    }
}

#[test]
#[should_panic(expected = "incomplete tick")]
fn skipped_day_fails() {
    Progress::validate(NaiveDate::MIN, NaiveDate::MIN, 0);
}

#[test]
#[should_panic(expected = "continent panic")]
fn continent_panic_fails() {
    Progress::validate(NaiveDate::MIN, NaiveDate::MIN.succ_opt().unwrap(), 1);
}
