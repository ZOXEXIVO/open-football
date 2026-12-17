//! Reduce complete shipped-market logs after the simulation has exited.
//! The baseline enrolment file is read only after the comparison's last tick.
use chrono::NaiveDate as Day;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::env::var;
use std::fs::{File, write};
use std::io::{BufRead, BufReader};
use std::path::Path;
mod population;
use population::{Population, Tables};

type Key = (i32, u32, u32);
type Spell = (u32, u32, u32, u32);
type Pair = (u32, u32);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Entry {
    key: Key,
    keeper: bool,
    route: &'static str,
    exposure: &'static str,
    close: Day,
    absent: bool,
}

#[derive(Clone, Copy, Default)]
struct Follow {
    close: Day,
    left: bool,
    released: bool,
    home: u32,
    loan: u32,
    other: u32,
    apps: u32,
    starts: u32,
    times: [i64; 3],
}

#[derive(Clone, Copy)]
enum Event {
    Plan,
    Review,
    Contact(u32),
    Visit(u32, bool),
    Talk(u32, u32, u32),
    Registration(u32, bool),
}

#[derive(Default)]
struct Delivery {
    start: Day,
    early: bool,
    closed: bool,
    eligible: bool,
    unused: bool,
    target: Option<bool>,
    starts: u32,
    minutes: u64,
}

#[derive(Default)]
struct Run {
    state: Vec<String>,
    summary: Vec<String>,
    entrants: BTreeMap<u32, Entry>,
    follow: HashMap<(Key, usize), Follow>,
    matched: HashMap<(Key, usize), Follow>,
    events: HashMap<Pair, Vec<(Day, Event)>>,
    deliveries: BTreeMap<Spell, Delivery>,
    coverage: BTreeMap<(&'static str, String), usize>,
    diagnostics: BTreeMap<String, usize>,
}

impl Run {
    fn read(path: &Path) -> Self {
        let mut reader = BufReader::with_capacity(1024 * 1024, File::open(path).unwrap());
        let mut line = String::new();
        let mut run = Self::default();
        let mut finished = false;
        loop {
            line.clear();
            if reader.read_line(&mut line).unwrap() == 0 {
                break;
            }
            if line.starts_with("check ") {
                continue;
            }
            let row = line.trim_end();
            if row.starts_with("test result: ok.") {
                finished = true;
            }
            run.row(row);
        }
        assert!(finished, "unfinished log {path:?}");
        run.state.sort_unstable();
        run.summary.sort_unstable();
        run
    }

    fn row(&mut self, line: &str) {
        let Some((kind, _)) = line.split_once(' ') else {
            return;
        };
        match kind {
            "move" | "contract" | "registration" | "balance" | "roster" | "free" | "draws"
            | "end" => {
                self.state.push(line.to_owned());
                if kind != "registration" {
                    return;
                }
            }
            "run" | "population" | "count" | "distinct" | "distinct_lower_bounds" | "reconcile" => {
                self.summary.push(line.to_owned());
                return;
            }
            "campaign" | "follow" | "matched" | "plan" | "reply" | "visit" | "talk" | "search"
            | "outcome" | "delivery" => {}
            _ => return,
        }
        let fields: Vec<_> = line.split_ascii_whitespace().collect();
        let f = &fields[..];
        let number = |i: usize| f[i].parse::<u32>().unwrap();
        let date = |i: usize| f[i].parse::<Day>().unwrap();
        match kind {
            "campaign" => self.enrol(f),
            "matched" | "follow" => {
                if f[5] != "complete" {
                    return;
                }
                let key = (
                    (f[1].parse().unwrap(), number(2), number(3)),
                    f[4].parse().unwrap(),
                );
                let follow = if kind == "matched" {
                    &mut self.matched
                } else {
                    &mut self.follow
                };
                follow.insert(
                    key,
                    Follow {
                        close: date(7),
                        left: f[9] == "true",
                        released: f[10] == "true",
                        home: number(11),
                        loan: number(12),
                        other: number(13),
                        apps: number(14),
                        starts: number(15),
                        times: [16, 17, 18].map(|i| f[i].parse().unwrap()),
                    },
                );
            }
            "outcome" => {
                let key = (number(1), number(3), number(4), number(2));
                self.deliveries.entry(key).or_default().early = f[9] == "true";
            }
            "delivery" => {
                let key = (number(3), number(4), number(5), number(6));
                let d = self.deliveries.entry(key).or_default();
                d.start = date(1);
                d.closed = f[7] != "open";
                d.eligible = matches!(f[7], "played" | "unused");
                d.unused = f[7] == "unused";
                d.starts = number(11);
                d.minutes = f[12].parse().unwrap();
                d.target = match f[15] {
                    "Some(true)" => Some(true),
                    "Some(false)" => Some(false),
                    _ => None,
                };
                *self
                    .diagnostics
                    .entry(format!("delivery {}", f[7]))
                    .or_default() += 1;
            }
            _ => self.event(kind, f),
        }
    }

    fn event(&mut self, kind: &str, f: &[&str]) {
        let number = |i: usize| f[i].parse::<u32>().unwrap();
        let mut codes = |reason: &str| {
            *self
                .diagnostics
                .entry(format!("{kind} {reason}"))
                .or_default() += 1
        };
        if kind == "talk" {
            if f[1] != f[4] {
                return;
            }
            codes(f[8]);
            self.events
                .entry((number(5), number(6)))
                .or_default()
                .push((
                    f[1].parse().unwrap(),
                    Event::Talk(number(2), number(3), number(7)),
                ));
            return;
        }
        let event = match kind {
            "plan" => {
                codes(f[10]);
                Event::Plan
            }
            "search" => {
                codes(f[6]);
                Event::Review
            }
            "visit" => Event::Visit(number(4), f[6] == "true"),
            "reply" => {
                let reply = if f.len() > 6 { f[6] } else { f[5] };
                codes(reply);
                if !matches!(
                    reply,
                    "booked" | "scouting" | "no_evidence" | "alternative" | "opened" | "declined"
                ) {
                    return;
                }
                Event::Contact(number(4))
            }
            "registration" => Event::Registration(
                number(4),
                f[8] == "0"
                    && f[10] == "0"
                    && matches!(f[11], "None" | "Some(0)")
                    && f[12] == "false",
            ),
            _ => return,
        };
        self.events
            .entry((number(2), number(3)))
            .or_default()
            .push((f[1].parse().unwrap(), event));
    }

    fn enrol(&mut self, f: &[&str]) {
        let keeper = f[6] == "true";
        let role = if keeper { "keeper" } else { "outfield" };
        let exposure = if f[14] != "0" {
            "senior_reserves"
        } else {
            match f[15].parse::<u32>().unwrap() {
                0 => "idle",
                1..=9 => "youth_1_9",
                _ => "youth_10_plus",
            }
        };
        let route = match f[7] {
            "initial" => "initial",
            "automatic" => "automatic",
            "manual" => "manual",
            _ => panic!("unrecognised route"),
        };
        let coverage = if f[10] != "complete" {
            f[10]
        } else if f[13] == "0" {
            "unused"
        } else {
            "played"
        };
        *self
            .coverage
            .entry((role, format!("{coverage} {route} {exposure}")))
            .or_default() += 1;
        if coverage != "unused" {
            return;
        }
        let entry = Entry {
            key: (
                f[1].parse().unwrap(),
                f[2].parse().unwrap(),
                f[3].parse().unwrap(),
            ),
            keeper,
            route,
            exposure,
            close: f[9].parse().unwrap(),
            absent: f[12] == "0",
        };
        self.entrants
            .entry(entry.key.2)
            .and_modify(|previous| {
                if (entry.close, entry.key) < (previous.close, previous.key) {
                    *previous = entry;
                }
            })
            .or_insert(entry);
    }

    fn compare(&self, control: &Self, tag: &str, seed: u32) -> String {
        let run = |sample: &Self, mode: &str| {
            assert!(
                sample
                    .summary
                    .iter()
                    .any(|r| r == "population 216 13136 4184")
            );
            let header = sample
                .summary
                .iter()
                .find(|r| r.starts_with("run "))
                .unwrap();
            let build = header
                .strip_prefix(&format!("run 2026-08-01 {seed} 8 match-stub "))
                .and_then(|r| r.strip_suffix(&format!(" 765,771,776 {mode}")))
                .unwrap();
            assert_eq!(build.len(), 64);
            assert!(
                sample
                    .state
                    .iter()
                    .any(|r| r.starts_with("end 2031-08-01 "))
            );
            build.to_owned()
        };
        assert_eq!(run(self, "full"), run(control, "off"));
        let mut rows = String::new();
        for kind in [
            "move",
            "contract",
            "registration",
            "roster",
            "balance",
            "free",
            "draws",
            "end",
        ] {
            let extract = |state: &[String]| {
                state
                    .iter()
                    .filter(|s| s.split_once(' ').is_some_and(|(k, _)| k == kind))
                    .cloned()
                    .collect::<Vec<_>>()
            };
            let a = extract(&self.state);
            let b = extract(&control.state);
            assert!(!a.is_empty(), "missing {tag} {seed} {kind}");
            let same = a == b;
            let checksum = a
                .iter()
                .flat_map(|s| s.bytes().chain([10]))
                .fold(0xcbf29ce484222325u64, |acc, b| {
                    (acc ^ u64::from(b)).wrapping_mul(0x100000001b3)
                });
            rows.push_str(&format!(
                "{tag}\t{seed}\t{kind}\t{}\t{}\t{same}\t{checksum:016x}\n",
                a.len(),
                b.len()
            ));
            assert!(
                same,
                "{tag} {seed} {kind} disagrees with observer off at {:?}",
                a.iter().zip(&b).find(|(x, y)| x != y)
            );
        }
        rows
    }
}

#[test]
fn each_player_enters_once_and_only_known_consecutive_years_count() {
    let mut run = Run::default();
    for row in [
        "campaign 2026 1 77 2026-08-01 2030-07-01 true initial 2026-08-12 2027-05-22 complete 30 30 0 0 1",
        "campaign 2027 1 77 2026-08-01 2030-07-01 true initial 2027-08-12 2028-05-22 complete 30 30 0 0 2",
        "campaign 2026 2 79 2027-01-01 2030-07-01 false manual 2026-08-12 2027-05-22 partial 30 15 0 0 0",
        "follow 2026 1 77 1 complete 2027-08-12 2028-05-22 true false false 0 0 0 0 0 -1 -1 -1",
        "follow 2026 1 77 2 unknown",
        "reply 2027-06-02 77 1 3 NoRole role Goalkeeper 40 2",
        "reply 2027-06-04 77 1 4 opened",
        "registration 2027-06-06 77 1 4 765 Some(3) 2 0 100000 0 Some(0) false None None",
        "delivery 2027-06-06 2028-05-01 77 1 4 2 unused 13 0 0 0 0 None None Some(false)",
    ] {
        run.row(row);
    }
    assert_eq!(run.entrants.len(), 1);
    assert_eq!(run.entrants[&77].key, (2026, 1, 77));
    assert!(run.deliveries[&(77, 1, 4, 2)].unused);
    Tables::check_sample(&run);
}

#[test]
#[ignore = "reads completed logs from separate processes"]
fn compare_shipped_runs() {
    let dir = var("LOAN_LOG_DIR").unwrap_or_else(|_| "target".to_owned());
    let dir = Path::new(&dir);
    let after = var("LOAN_AFTER").ok();
    let mut tables = Tables::default();
    let mut controls = String::from("build\tseed\trecord\tobserved\tcontrol\tequal\tfnv1a64\n");
    let mut summary = String::new();
    for seed in [17, 29] {
        let mut baseline = BTreeMap::new();
        for name in ["unused-baseline"].into_iter().chain(after.as_deref()) {
            let prefix = format!("{name}-{seed}");
            let read = |mode| Run::read(&dir.join(format!("{prefix}-{mode}.log")));
            let run = read("full");
            controls.push_str(&run.compare(&read("off"), name, seed));
            if name == "unused-baseline" {
                baseline.clone_from(&run.entrants);
                let keys = baseline
                    .values()
                    .map(|e| format!("{} {} {}\n", e.key.0, e.key.1, e.key.2))
                    .collect::<String>();
                write(dir.join(format!("{prefix}-entrants.tsv")), keys).unwrap();
            }
            for line in &run.summary {
                summary.push_str(&format!("{name}\t{seed}\t{line}\n"));
            }
            for ((role, group), n) in &run.coverage {
                summary.push_str(&format!("{name}\t{seed}\tcoverage {role} {group} {n}\n"));
            }
            for (key, n) in &run.diagnostics {
                summary.push_str(&format!("{name}\t{seed}\t{key} {n}\n"));
            }
            for source in [Population::Own, Population::Baseline] {
                tables.add(name, seed, &run, &baseline, source);
            }
        }
    }
    write(dir.join("unused-controls.tsv"), controls).unwrap();
    write(dir.join("unused-summary.tsv"), summary).unwrap();
    tables.write(dir);
}
