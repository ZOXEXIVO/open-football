mod distributions;
use super::cohorts::{ArrivalCase, Snapshot};
use super::market::Markets;
use super::pathways::Pathways;
use super::{Run, SimulatorData};
use chrono::{Datelike, NaiveDate};
pub(super) use distributions::Survey;
use flate2::{Compression, write::GzEncoder};
use simulator_core::club::player::mind::{GoalKind, objective::Action};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::env::var;
use std::fs::{File, create_dir_all, write};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{BufWriter, Write};
use std::path::Path;
use std::time::Duration;
use sysinfo::{ProcessesToUpdate, System, get_current_pid};

type GoalState = (
    u32,
    Option<GoalKind>,
    Option<(Action, NaiveDate, NaiveDate)>,
);
#[derive(Default)]
pub(super) struct Rate {
    pub count: u64,
    pub base: u64,
}
impl Rate {
    pub fn per_hundred(&self) -> Option<f64> {
        if self.base > 0 {
            Some(100.0 * self.count as f64 / self.base as f64)
        } else {
            None
        }
    }
}
#[derive(Default)]
pub(super) struct Report {
    trail: Option<GzEncoder<BufWriter<File>>>,
    issues: Option<BufWriter<File>>,
    system: Option<System>,
    bytes: u64,
    peak: u64,
    fingerprint: u64,
    pub survey: Survey,
    pub tick_time: Duration,
    pub failures: u64,
    pub matches: u64,
    pub lines: usize,
    pub missing_games: u64,
    pub sessions: u64,
    pub scored: u64,
    pub effort: f64,
    pub unpaired: usize,
    pub exposure: HashMap<u32, [u32; 3]>,
    pub goals: HashMap<u32, GoalState>,
    pub answers: HashSet<String>,
    pub current: HashMap<u32, Snapshot>,
    pub cohort: HashMap<u32, &'static str>,
    pub arrivals: HashMap<u32, ArrivalCase>,
    pub flagged: HashSet<u32>,
    pub market: Markets,
    pub paths: Pathways,
    pub rates: BTreeMap<(&'static str, String), Rate>,
    pub annual: Vec<String>,
    pub residents: Vec<u64>,
    pub cases: Vec<(NaiveDate, String, u32, i64)>,
    pub rows: Vec<(NaiveDate, u32, String, String)>,
    pub followups: HashSet<(u32, u32)>,
}
impl Report {
    /// Compare the simulated decisions in separate seeded processes. Do not
    /// include observer IDs, wall time or iteration order of market maps.
    pub fn decision_signature(world: &SimulatorData) -> u64 {
        let mut state = DefaultHasher::new();
        for country in world.continents.iter().flat_map(|area| &area.countries) {
            let market = &country.transfer_market;
            let mut talks = market.negotiations.values().collect::<Vec<_>>();
            talks.sort_unstable_by_key(|n| n.id);
            for n in talks {
                (
                    n.id,
                    n.player_id,
                    n.buying_club_id,
                    n.selling_club_id,
                    n.is_loan,
                )
                    .hash(&mut state);
                format!("{:?} {:?}", n.status, n.current_offer).hash(&mut state);
            }
            for club in &country.clubs {
                for team in club.teams.iter() {
                    for p in team.players.iter() {
                        (
                            team.id,
                            p.id,
                            p.statuses.get(),
                            p.contract.as_ref().map(|c| (c.expiration, c.salary)),
                        )
                            .hash(&mut state);
                        format!("{:?} {:?}", p.mind.career.objective, p.mind.career.plan)
                            .hash(&mut state);
                    }
                }
            }
        }
        state.finish()
    }

    pub fn open(run: &Run) -> Self {
        create_dir_all(&run.output).unwrap();
        let file = |name: &str| {
            BufWriter::with_capacity(256 * 1024, File::create(run.output.join(name)).unwrap())
        };
        let mut result = Self {
            survey: Survey::new(run),
            trail: Some(GzEncoder::new(file("events.tsv.gz"), Compression::fast())),
            issues: Some(file("issues.tsv")),
            paths: Pathways::open(file("pathways.tsv")),
            ..Self::default()
        };
        writeln!(result.trail.as_mut().unwrap(), "date\tplayer\ttype\tfacts").unwrap();
        writeln!(
            result.issues.as_mut().unwrap(),
            "date\tplayer\tseverity\ttype\tfacts"
        )
        .unwrap();
        write(
            run.output.join("status.txt"),
            "incomplete: starting world generation\n",
        )
        .unwrap();
        result
    }
    pub fn opening(&mut self, world: &SimulatorData) {
        let mut hash = DefaultHasher::new();
        let mut clubs = 0;
        let mut players = 0;
        for country in world.continents.iter().flat_map(|c| &c.countries) {
            country.id.hash(&mut hash);
            country.code.hash(&mut hash);
            for club in &country.clubs {
                clubs += 1;
                club.id.hash(&mut hash);
                club.name.hash(&mut hash);
                for team in club.teams.iter() {
                    team.id.hash(&mut hash);
                    team.reputation.world.hash(&mut hash);
                    for p in team.players.iter() {
                        players += 1;
                        p.id.hash(&mut hash);
                        p.birth_date.hash(&mut hash);
                        p.player_attributes.current_ability.hash(&mut hash);
                    }
                }
            }
        }
        self.fingerprint = hash.finish();
        self.survey.census(world);
        println!(
            "opened {} continents {} clubs data={:016x} registered={players} free={}",
            world.continents.len(),
            clubs,
            self.fingerprint,
            world.free_agents.len()
        );
        self.memory();
    }
    pub fn focused(&self, id: u32) -> bool {
        id.is_multiple_of(257) || self.flagged.contains(&id) || self.cohort.contains_key(&id)
    }
    pub fn rate(&mut self, name: &'static str, band: &str, hit: bool) {
        self.survey.rate(name, band, hit);
        let row = self.rates.entry((name, band.to_owned())).or_default();
        row.count += u64::from(hit);
        row.base += 1;
    }
    pub fn event(&mut self, day: NaiveDate, id: u32, kind: &str, detail: String) {
        if let Some(file) = &mut self.trail {
            let row = format!(
                "{day}\t{id}\t{kind}\t{}\n",
                detail.replace(['\n', '\t', '\r'], " ")
            );
            self.bytes += row.len() as u64;
            file.write_all(row.as_bytes()).unwrap();
        } else {
            self.rows.push((day, id, kind.to_owned(), detail));
        }
    }
    pub fn failure(&mut self, day: NaiveDate, id: u32, kind: &str, detail: String) {
        self.failures += 1;
        if let Some(file) = &mut self.issues {
            writeln!(file, "{day}\t{id}\thard\t{kind}\t{detail}").unwrap();
        }
        self.flagged.insert(id);
        self.event(day, id, kind, detail);
    }
    pub fn unusual(&mut self, day: NaiveDate, id: u32, kind: &str, score: i64, detail: String) {
        self.cases.push((day, kind.to_owned(), id, score));
        if let Some(file) = &mut self.issues {
            writeln!(file, "{day}\t{id}\treview\t{kind}\t{detail}").unwrap();
        }
        self.flagged.insert(id);
        self.event(day, id, kind, detail);
    }
    fn memory(&mut self) -> u64 {
        let pid = get_current_pid().unwrap();
        let system = self.system.get_or_insert_with(|| System::new().unwrap());
        system.refresh_processes(ProcessesToUpdate::Some(&[pid]), true);
        let resident = system.process(pid).map_or(0, |p| p.memory());
        self.peak = self.peak.max(resident);
        self.residents.push(resident);
        resident
    }
    fn metadata(&self, run: &Run, world: &SimulatorData, elapsed: Duration) -> String {
        let days = (world.date.date() - run.start).num_days();
        let build = var("JOURNEY_BUILD").unwrap_or_else(|_| "unknown".to_owned());
        let arm = if run.control { "control" } else { "changed" };
        let profile = if cfg!(debug_assertions) {
            "debug"
        } else {
            "optimized"
        };
        let mode = Run::mode();
        let effort = if self.scored == 0 {
            String::from("unknown")
        } else {
            format!("{:.3}", self.effort / self.scored as f64)
        };
        format!(
            "seed={} generated={} workers={} coordinator=1 match_workers={} arm={arm} observer={} mode={mode} profile={profile} build={build} data={:016x} continents={} requested={} horizon={} through_exclusive={} days={days} seconds={:.3} tick_seconds={:.3} tick_seconds_per_day={:.5} seconds_per_day={:.4} resident_bytes={} peak_sampled_bytes={} trail_bytes={} population={} games={} missing_games={} player_lines={} unmatched_sheets={} sessions={} unscored={} effort={effort} failed={} pending={} sampling=weekly_and_events",
            run.seed,
            run.start,
            run.workers,
            run.workers,
            run.observe,
            self.fingerprint,
            world.continents.len(),
            run.through,
            run.horizon,
            world.date.date(),
            elapsed.as_secs_f64(),
            self.tick_time.as_secs_f64(),
            self.tick_time.as_secs_f64() / days.max(1) as f64,
            elapsed.as_secs_f64() / days.max(1) as f64,
            self.residents.last().unwrap_or(&0),
            self.peak,
            self.bytes,
            self.survey.population,
            self.matches,
            self.missing_games,
            self.lines,
            self.unpaired,
            self.sessions,
            self.sessions - self.scored,
            self.failures,
            self.market.pending()
        )
    }
    pub fn checkpoint(&mut self, run: &Run, world: &SimulatorData, elapsed: Duration, day: u32) {
        if world.date.date() == run.through
            || run.start.with_year(world.date.year()) == Some(world.date.date())
        {
            self.survey.census(world);
            self.survey.tables(&run.output);
        }
        self.memory();
        self.trail.as_mut().unwrap().flush().unwrap();
        self.issues.as_mut().unwrap().flush().unwrap();
        let text = self.metadata(run, world, elapsed);
        write(
            run.output.join("status.txt"),
            format!("incomplete\n{text}\n"),
        )
        .unwrap();
        if day <= 7 || day.is_multiple_of(28) || world.date.date() == run.through {
            println!("{text}");
            self.tables(&run.output);
        }
    }
    fn tables(&self, place: &Path) {
        let mut rows = String::from("measure\tpopulation\tcount\tdenominator\tper_100\tcoverage\n");
        for ((metric, band), rate) in &self.rates {
            let value = rate
                .per_hundred()
                .map_or_else(|| "NA".to_string(), |n| format!("{n:.4}"));
            let coverage = if rate.base == 0 {
                "unobserved"
            } else if rate.base < 30 {
                "small"
            } else {
                "observed"
            };
            rows.push_str(&format!(
                "{metric}\t{band}\t{}\t{}\t{value}\t{coverage}\n",
                rate.count, rate.base
            ));
        }
        write(place.join("rates.tsv"), rows).unwrap();
        write(place.join("annual.tsv"), self.annual.join("\n")).unwrap();
    }
    pub fn finish(&mut self, run: &Run, world: &SimulatorData, elapsed: Duration) {
        self.memory();
        self.reconcile(world);
        self.paths.finish(world.date.date());
        self.trail
            .take()
            .unwrap()
            .finish()
            .unwrap()
            .flush()
            .unwrap();
        self.issues.as_mut().unwrap().flush().unwrap();
        self.tables(&run.output);
        self.survey.tables(&run.output);
        self.samples(&run.output, run.seed, run.start);
        let complete = self.complete(world.date.date(), run.horizon, run.observe);
        let status = if complete {
            "horizon observed, review required"
        } else {
            "incomplete"
        };
        let text = self.metadata(run, world, elapsed);
        let record = format!("{status}\n{text}\n{}\n", self.market.balance());
        write(run.output.join("status.txt"), &record).unwrap();
        println!("{record}");
    }
}
