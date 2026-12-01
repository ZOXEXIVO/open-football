//! Career census. Follows cohorts of different kinds of player through whole
//! careers in a stubbed world: a biography per man, and counts of the moves a
//! reader would question, each read against what they should be read against.
//!
//! Usage:
//!   cargo build --release
//!   ./target/release/dev_careers [days] [--every N] [--bios N] [--seed S] [--parallel] [--threads N]
//!
//!   days        simulated days after cohorts are chosen (default 730)
//!   --every N   report every N days as well as at the end
//!   --bios N    biographies printed per cohort (default 6)
//!   --seed S    pin the simulation seed before the world is generated
//!   --parallel  simulate countries concurrently using a separate stream per country (default seed 7)
//!   --threads N country worker count with --parallel (defaults to available CPUs), otherwise size both world and match pools
//!   --transfers-through N collect the full transfer census through opening day N;
//!                        --every also reports transfers on opening-day multiples
//!
//! Set `OF_CAREER_ANCHORS_OFF=1` to read the same rows from a world whose
//! decisions ignore the career anchors.

mod biography;
mod census;
mod cohort;
mod judgement;
mod listing_watch;
mod memory;
#[path = "../../census/opening.rs"]
mod opening;
#[path = "../../census/pathways.rs"]
mod pathways;
mod reading;
#[path = "../../census/run.rs"]
mod run;

use biography::Biographies;
use census::Census;
use chrono::Duration;
use cohort::Cohort;
use core::{FootballSimulator, SimulationResult, SimulatorData};
use database::{DatabaseGenerator, DatabaseLoader};
use dev_transfers::TransferCensus;
use judgement::ClubJudgement;
use listing_watch::ListingWatch;
use memory::ResidentMemory;
use mimalloc::MiMalloc;
use opening::OpeningLoans;
use pathways::{PathwayCensus, RetirementWatch};
use reading::{ClubRanks, MarketWatch, MoveKind, Snap, WorldWalk};
use run::CensusRun;
use std::collections::HashSet;
use std::env::args;
use std::future::Future;
use std::mem::take;
use std::pin::pin;
use std::task::{Context, Poll, Waker};
use std::time::Instant;

#[global_allocator]
static GLOBAL: MiMalloc = MiMalloc;

/// Clubs first assign squad status on a monthly pass, so a man reads as
/// `NotYetSet` on day 0 and a regulars' cohort would be empty.
const SELECT_AFTER_DAYS: u32 = 40;
/// A match result is kept this long. A career census reads no match after
/// the day it was played, and three seasons of results cost tens of GB.
const MATCH_RETENTION_DAYS: i64 = 40;
const YEAR: u32 = 365;
/// Seasons fold their history at their start: mid-August every statistic a
/// club reads about the season before is in place in most of the world.
const FIRST_SEASON_READING: u32 = 330;

struct Sim;

impl Sim {
    fn tick(data: &mut SimulatorData) -> SimulationResult {
        let day = data.date.date();
        let started = Instant::now();
        let mut future = pin!(FootballSimulator::simulate(data));
        let waker = Waker::noop();
        let mut cx = Context::from_waker(waker);
        loop {
            if let Poll::Ready(result) = future.as_mut().poll(&mut cx) {
                log::debug!(target: "recruitment_census",
                    "world_tick day={day} micros={} panicked_continents={}",
                    started.elapsed().as_micros(), result.panicked_continents);
                return result;
            }
            std::hint::spin_loop();
        }
    }
}

struct Options {
    days: u32,
    every: u32,
    bios: usize,
    transfers_through: Option<u32>,
}

impl Options {
    fn parse(args: &[String]) -> Self {
        let mut options = Options {
            days: 730,
            every: 0,
            bios: 6,
            transfers_through: None,
        };
        let mut args = args.iter();
        while let Some(arg) = args.next() {
            let mut value = || args.next().and_then(|v| v.parse::<u64>().ok());
            match arg.as_str() {
                "--every" => options.every = value().unwrap_or(0) as u32,
                "--bios" => options.bios = value().unwrap_or(6) as usize,
                "--transfers-through" => {
                    let day = value()
                        .and_then(|n| u32::try_from(n).ok())
                        .expect("--transfers-through requires a day count");
                    options.transfers_through = Some(day);
                }
                other => {
                    if let Ok(days) = other.parse() {
                        options.days = days;
                    }
                }
            }
        }
        assert!(
            options
                .transfers_through
                .is_none_or(|day| day > 0 && day <= SELECT_AFTER_DAYS + options.days),
            "--transfers-through must fall inside the simulated days"
        );
        options
    }
}

struct TransferPeriod {
    through: u32,
    every: u32,
    reader: Option<TransferCensus>,
}

impl TransferPeriod {
    fn observe(&mut self, data: &mut SimulatorData, pathways: &PathwayCensus, day: u32) {
        let Some(reader) = &mut self.reader else {
            return;
        };
        reader.observe(data, day);
        if day == self.through {
            println!("paired transfer report day={day} begin");
            pathways.report();
            reader.report(data, day);
            println!("paired transfer report day={day} end");
            self.reader = None;
            data.match_store =
                take(&mut data.match_store).with_retention_days(MATCH_RETENTION_DAYS);
        } else if self.every > 0 && day.is_multiple_of(self.every) {
            println!("paired transfer report day={day} begin");
            reader.report(data, day);
            pathways.report();
            println!("paired transfer report day={day} end");
        }
    }
}

#[derive(Default)]
struct CareerCensus {
    ranks: ClubRanks,
    market: MarketWatch,
    retirements: RetirementWatch,
    census: Census,
    judgement: ClubJudgement,
    biographies: Biographies,
    listing_watch: ListingWatch,
}

impl CareerCensus {
    fn observe(&mut self, data: &SimulatorData, day: u32) {
        // A tick ends by advancing the calendar. What it did is dated the
        // day it just simulated, and a reader compares against that.
        let date = data.date.date() - Duration::days(1);
        let yearly = day % YEAR == 1;
        if yearly {
            self.ranks = ClubRanks::read(data);
        }
        let rows = self.market.new_rows(data);
        self.census.on_market_rows(day, &rows, &self.ranks);

        let CareerCensus {
            ranks,
            census,
            judgement,
            biographies,
            listing_watch,
            ..
        } = self;
        WorldWalk::players(data, ranks, |p, place| {
            let now = Snap::read(p, date, place);
            let today = rows.get(&p.id);
            let before = census.snaps.get(&p.id).copied();
            let sold_today = today
                .is_some_and(|r| r.iter().any(|x| x.kind != MoveKind::Loan && x.fee > 0.0))
                && before.is_some_and(|b| b.club_id != now.club_id);
            judgement.on_player(p, before.as_ref(), &now, sold_today);
            if let Some(before) = before.as_ref() {
                listing_watch.on_player(p, before, &now, day, date, today, place.main_team);
            }
            if day % 7 == 0 && place.main_team {
                listing_watch.on_value(p, &now, date);
            }
            census.on_player(p, &now, place, day, date, today, data);
            biographies.on_day(p, &now, place, date, yearly, today);
        });

        for p in self.retirements.new_since(data) {
            self.biographies.on_retired(p, date);
            self.census.on_retired(p, date);
        }
        self.listing_watch.on_day(data, &self.ranks, date);
        if day % 7 == 0 {
            self.listing_watch.on_week(data, &self.ranks, date);
            self.census.observe_wants(data, day);
        }
        if yearly {
            self.census.observe_year(data, &self.ranks, day);
        }
        if day >= FIRST_SEASON_READING && (day - FIRST_SEASON_READING) % YEAR == 0 {
            self.judgement.on_season(data, &self.census.snaps);
        }
    }

    fn report(&self, data: &SimulatorData, day: u32, bios: usize, started: &Instant) {
        println!(
            "\n================ CAREER CENSUS day {day} ({}) after {:.0}s, resident {:.1} GB ================",
            data.date.date(),
            started.elapsed().as_secs_f64(),
            ResidentMemory::gigabytes(),
        );
        self.census.report(data, day);
        self.listing_watch.report(data, day);
        self.judgement.report();
        self.biographies.report(bios);
        println!(
            "\nend of report: resident {:.1} GB",
            ResidentMemory::gigabytes()
        );
    }
}

fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("error")).init();
    let run = CensusRun::parse(args().skip(1)).unwrap_or_else(|e| panic!("{e}"));
    if run
        .arguments
        .iter()
        .any(|arg| matches!(arg.as_str(), "-h" | "--help"))
    {
        println!(
            "dev_careers [days] [--every N] [--bios N] [--transfers-through N] [--seed S] [--parallel] [--threads N]"
        );
        println!(
            "  --parallel   simulate countries concurrently with country-specific random streams (default seed 7)"
        );
        println!(
            "  --threads N  country workers with --parallel (default: available CPUs), otherwise world and match workers"
        );
        println!(
            "  --opening-positions  print the starting roster's primary position groups and exit"
        );
        println!(
            "  OF_CENSUS_HEAP_DIR  use a temporary Windows heap file in this directory (OF_CENSUS_HEAP_GIB defaults to 64)"
        );
        return;
    }
    run.apply();
    let options = Options::parse(&run.arguments);

    eprintln!("generating world...");
    let database = DatabaseLoader::load();
    let mut data = DatabaseGenerator::generate(&database);
    run.report(data.date.date());
    let positions_only = run.arguments.iter().any(|arg| arg == "--opening-positions");
    OpeningLoans::report(&data, positions_only);
    if positions_only {
        return;
    }
    let mut transfers = TransferPeriod {
        through: options.transfers_through.unwrap_or(0),
        every: options.every,
        reader: options
            .transfers_through
            .map(|_| TransferCensus::at_opening(&data, &database)),
    };
    if let Some(reader) = &transfers.reader {
        reader.opening_report(&data);
    } else {
        data.match_store = take(&mut data.match_store).with_retention_days(MATCH_RETENTION_DAYS);
    }
    drop(database);

    let started = Instant::now();
    let mut pathways = PathwayCensus::at_opening(&data);
    for day in 1..=SELECT_AFTER_DAYS {
        let date = data.date.date();
        let result = Sim::tick(&mut data);
        pathways.observe(&data, date, &result);
        transfers.observe(&mut data, &pathways, day);
    }

    let mut lab = CareerCensus {
        ranks: ClubRanks::read(&data),
        ..Default::default()
    };
    let chosen = Cohort::select(&data, &lab.ranks);
    lab.biographies = Biographies::follow(&data, &lab.ranks, &chosen);
    let unique: HashSet<u32> = chosen.keys().copied().collect();
    println!(
        "following {} men in {} cohorts; found {} of them",
        unique.len(),
        Cohort::ALL.len(),
        lab.biographies.men()
    );
    lab.observe(&data, 0);

    for day in 1..=options.days {
        let date = data.date.date();
        let result = Sim::tick(&mut data);
        pathways.observe(&data, date, &result);
        transfers.observe(&mut data, &pathways, SELECT_AFTER_DAYS + day);
        lab.census.on_results(&result);
        lab.observe(&data, day);
        if day % 30 == 0 {
            eprintln!(
                "day {day} {:.0}s, resident {:.1} GB",
                started.elapsed().as_secs_f64(),
                ResidentMemory::gigabytes()
            );
        }
        if options.every > 0 && day % options.every == 0 && day != options.days {
            lab.report(&data, day, options.bios, &started);
            pathways.report();
        }
    }
    lab.report(&data, options.days, options.bios, &started);
    pathways.report();
    PathwayCensus::report_recruitment(&data);
}
