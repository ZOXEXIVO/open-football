//! Isolated runs only. Each configuration owns the process-wide worker pools.
//! Enable `profile-simulation` for the parallel run with per-phase counters.
mod spells;

use self::spells::Census;
use chrono::{Datelike, NaiveDate};
use database::{DatabaseGenerator, DatabaseLoader, WorldStart};
use rayon::{ThreadPoolBuilder, current_num_threads};
use simulator_core::transfers::pool::PoolEvent;
use simulator_core::utils::SimulationProfiler;
use simulator_core::utils::random::engine::RandomEngine;
use simulator_core::world::{CountryWorkers, SimulatorData};
use simulator_core::{FootballSimulator, MatchRuntime};
use std::env::var;
use std::fs::create_dir_all;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::num::NonZeroUsize;
use std::path::PathBuf;
use std::time::Instant;
use sysinfo::{ProcessesToUpdate, System, get_current_pid};

#[derive(Default)]
struct Season {
    ticks: Vec<f64>,
    matches: usize,
    player_days: usize,
    peak: u64,
}

impl Season {
    fn sample(&mut self, system: &mut System) {
        let pid = get_current_pid().unwrap();
        system.refresh_processes(ProcessesToUpdate::Some(&[pid]), true);
        self.peak = self.peak.max(system.process(pid).unwrap().memory());
    }

    fn print(&mut self, label: &str, date: NaiveDate) {
        self.ticks.sort_by(f64::total_cmp);
        let n = self.ticks.len();
        let sum: f64 = self.ticks.iter().sum();
        println!(
            "{label} through={date} ticks={n} seconds={sum:.6} rate={:.4} median_ms={:.3} p95_ms={:.3} games={} pool_days={} peak={}",
            n as f64 / sum,
            self.ticks[(n - 1) / 2] * 1000.,
            self.ticks[(n * 95).div_ceil(100) - 1] * 1000.,
            self.matches,
            self.player_days,
            self.peak
        );
    }

    fn signature(world: &SimulatorData) {
        let mut decisions = DefaultHasher::new();
        let mut finance = DefaultHasher::new();
        let mut clubs = 0;
        let mut players = 0;
        for country in world.continents.iter().flat_map(|area| &area.countries) {
            (country.id, &country.code).hash(&mut decisions);
            let market = &country.transfer_market;
            let mut talks = market.negotiations.values().collect::<Vec<_>>();
            talks.sort_unstable_by_key(|n| n.id);
            for n in talks {
                (n.id, n.player_id, n.buying_club_id, n.selling_club_id).hash(&mut decisions);
                format!("{:?} {:?}", n.status, n.current_offer).hash(&mut decisions);
            }
            for deal in &market.transfer_history {
                (
                    deal.transfer_date,
                    deal.player_id,
                    deal.from_club_id,
                    deal.to_club_id,
                )
                    .hash(&mut decisions);
            }
            for club in &country.clubs {
                clubs += 1;
                (club.id, &club.name).hash(&mut decisions);
                format!(
                    "{} {} {}",
                    club.id, club.finance.balance.balance, club.transfer_plan.reserved
                )
                .hash(&mut finance);
                for team in club.teams.iter() {
                    (team.id, team.reputation.world).hash(&mut decisions);
                    for p in team.players.iter() {
                        players += 1;
                        (
                            p.id,
                            p.birth_date,
                            p.player_attributes.current_ability,
                            p.contract.as_ref().map(|c| (c.expiration, c.salary)),
                        )
                            .hash(&mut decisions);
                    }
                }
            }
        }
        for p in world.free_agents.iter() {
            (
                p.id,
                p.birth_date,
                p.country_id,
                p.player_attributes.current_ability,
            )
                .hash(&mut decisions);
        }
        println!(
            "date={} clubs={clubs} registered={players} pool={} decisions={:016x} finances={:016x}",
            world.date.date(),
            world.free_agents.len(),
            decisions.finish(),
            finance.finish()
        );
    }

    fn generate(country: Option<&str>) -> SimulatorData {
        let mut data = DatabaseLoader::load();
        let Some(code) = country else {
            return DatabaseGenerator::generate(&data);
        };
        data.countries.retain(|c| c.code == code);
        assert_eq!(data.countries.len(), 1, "Unknown country {code}");
        let id = data.countries[0].id;
        let mut world = DatabaseGenerator::generate(&data);
        assert!(!world.country(id).unwrap().clubs.is_empty());
        // The generator imports the entire unattached population even for
        // a single league. Keep domestic players in their original order.
        world.free_agents = world
            .free_agents
            .iter()
            .filter(|player| player.country_id == id)
            .cloned()
            .collect::<Vec<_>>()
            .into();
        world
    }

    fn world(start: NaiveDate, mode: &str, country: Option<&str>) -> SimulatorData {
        let seeded = matches!(mode, "recruitment" | "control");
        assert!(seeded || matches!(mode, "timing" | "profile"));
        ThreadPoolBuilder::new()
            .num_threads(if seeded { 1 } else { 16 })
            .build_global()
            .unwrap();
        RandomEngine::set_seed(17);
        if seeded {
            CountryWorkers::configure(NonZeroUsize::new(16).unwrap()).unwrap();
        }
        assert_eq!(CountryWorkers::count(), seeded.then_some(16));
        WorldStart::pin_generation_date(start).unwrap();
        MatchRuntime::set_recordings_mode(false);
        MatchRuntime::init_engine_pool(16);
        assert_eq!(SimulationProfiler::enabled(), mode == "profile");
        if mode == "recruitment" {
            PoolEvent::enable();
        }
        println!(
            "mode={mode} seed=17 rayon={} lanes={:?} match=16 scope={}",
            current_num_threads(),
            CountryWorkers::count(),
            country.unwrap_or("world")
        );
        ThreadPoolBuilder::new()
            .num_threads(1)
            .build()
            .unwrap()
            .install(|| Self::generate(country))
    }

    async fn run(country: Option<&str>) {
        let default_mode = if SimulationProfiler::enabled() {
            "profile"
        } else {
            "recruitment"
        };
        let mode = var("FA_MODE").unwrap_or_else(|_| default_mode.into());
        let path =
            var("FA_OUT").map_or_else(|_| PathBuf::from("target/free-agents"), PathBuf::from);
        create_dir_all(&path).unwrap();
        let days = var("FA_DAYS").map_or(1096, |s| s.parse::<usize>().unwrap());
        assert!((1..=1096).contains(&days));
        let start = NaiveDate::from_ymd_opt(2026, 8, 1).unwrap();
        let mut world = Season::world(start, &mode, country);
        assert_eq!(world.date.date(), start);
        Season::signature(&world);
        let mut census = (mode == "recruitment").then(|| Census::open(&world, &path));
        let mut system = System::new().unwrap();
        let mut year = Season::default();
        let mut all = Season::default();
        for day in 1..=days {
            let date = world.date.date();
            year.player_days += world.free_agents.len();
            let clock = Instant::now();
            let result = FootballSimulator::simulate(&mut world).await;
            year.ticks.push(clock.elapsed().as_secs_f64());
            assert_eq!(result.panicked_continents, 0, "{date}");
            let through = world.date.date();
            assert_eq!(through, date.succ_opt().unwrap());
            year.matches += result.match_results.len();
            if let Some(census) = &mut census {
                census.tick(&world, date, day, &result.match_results);
            }
            let anniversary = (through.month(), through.day()) == (8, 1) || day == days;
            if day % 7 == 0 || day == 1 || anniversary {
                year.sample(&mut system);
            }
            if day % 30 == 0 || day == 1 {
                println!(
                    "day={day} date={through} pool={} seconds={:.2}",
                    world.free_agents.len(),
                    year.ticks.iter().sum::<f64>()
                );
            }
            if anniversary {
                SimulationProfiler::report(&through.to_string());
                if let Some(census) = &mut census {
                    census.report(&world, day, &path);
                }
                year.print("season", through);
                all.ticks.append(&mut year.ticks);
                all.matches += year.matches;
                all.peak = all.peak.max(year.peak);
                all.player_days += year.player_days;
                year = Season::default();
            }
        }
        assert_eq!(all.ticks.len(), days);
        if days == 1096 {
            assert_eq!(world.date.date(), start.with_year(2029).unwrap());
        }
        all.print("total", world.date.date());
        Season::signature(&world);
        println!("next_draw={}", RandomEngine::gen_f64());
    }
}

#[tokio::test]
#[ignore = "three seasons of the shipped world, run each configuration in a fresh process"]
async fn three_seasons() {
    Season::run(None).await;
}

#[tokio::test]
#[ignore = "short domestic sample for checking annual reports in a fresh process"]
async fn domestic_sample() {
    let country = var("FA_COUNTRY").expect("FA_COUNTRY must identify the sample");
    Season::run(Some(&country)).await;
}
