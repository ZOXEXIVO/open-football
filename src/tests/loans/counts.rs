//! The detailed census is optional even in the shipped-world harness. Cap the
//! distinct set and retain only a handful of dated examples per decision.
use super::LoanAudit;
use chrono::{Datelike, NaiveDate};
use simulator_core::transfers::loan::observation::{LoanCheck, LoanLook, LoanRoute};
use std::array;
use std::collections::{BTreeMap, HashMap};
use std::io::{BufWriter, Write, stdout};
use std::mem::take;
use std::sync::{LazyLock, Mutex};

type Pair = (u32, u32, u32);
type Stage = (LoanRoute, LoanCheck);
const SHARDS: usize = 64;
static COUNTS: LazyLock<[Mutex<Counts>; SHARDS]> =
    LazyLock::new(|| array::from_fn(|_| Mutex::default()));
static DEALS: Mutex<Vec<(LoanLook, LoanCheck)>> = Mutex::new(Vec::new());

#[derive(Default)]
pub(super) struct Counts {
    totals: BTreeMap<Stage, u64>,
    unique: BTreeMap<LoanCheck, usize>,
    sample: BTreeMap<Stage, Vec<LoanLook>>,
    pairs: HashMap<Pair, u32>,
    /// Month, route and reason identify the check. Bit zero denotes day one.
    dates: HashMap<(Pair, Stage), (u32, u32)>,
    truncated: bool,
}

impl Counts {
    pub fn stage(look: LoanLook, check: LoanCheck) {
        if look.route == LoanRoute::Invitation {
            LoanAudit::invitation_check(look, check);
        }
        if look.deal.is_some() {
            DEALS.lock().unwrap().push((look, check));
        }
    }
    pub fn record(look: LoanLook, check: LoanCheck) {
        Self::stage(look, check);
        let shard = (look.player ^ look.borrower) as usize % SHARDS;
        COUNTS[shard].lock().unwrap().add(look, check);
    }
    pub fn deals() -> Vec<(LoanLook, LoanCheck)> {
        take(&mut *DEALS.lock().unwrap())
    }
    fn add(&mut self, look: LoanLook, check: LoanCheck) {
        let key = (look.route, check);
        *self.totals.entry(key).or_default() += 1;
        let examples = self.sample.entry(key).or_default();
        if examples.len() < 4 && !examples.contains(&look) {
            examples.push(look);
        }
        if look.player == 0 {
            return;
        }
        let pair = (look.player, look.parent, look.borrower);
        let dated = self.dates.entry((pair, key)).or_default();
        dated.0 |= 1 << look.date.day0();
        dated.1 += 1;
        if self.pairs.len() >= 131_072 && !self.pairs.contains_key(&pair) {
            self.truncated = true;
            return;
        }
        let seen = self.pairs.entry(pair).or_default();
        let mask = 1 << check as u32;
        if *seen & mask == 0 {
            *seen |= mask;
            *self.unique.entry(check).or_default() += 1;
        }
    }
    pub fn month(day: NaiveDate, last: bool) {
        if !last && day.succ_opt().unwrap().month() == day.month() {
            return;
        }
        let mut out = BufWriter::new(stdout().lock());
        let month = day.format("%Y-%m").to_string();
        for shard in COUNTS.iter() {
            let mut rows = shard.lock().unwrap();
            for (((p, owner, club), (route, reason)), (mask, n)) in rows.dates.drain() {
                writeln!(
                    out,
                    "check {month} {p} {owner} {club} {route:?} {reason:?} {mask:x} {n}"
                )
                .unwrap();
            }
        }
    }

    pub fn finish() {
        let mut summary = Self::default();
        for shard in COUNTS.iter() {
            let counts = take(&mut *shard.lock().unwrap());
            summary.truncated |= counts.truncated;
            for (key, n) in counts.totals {
                *summary.totals.entry(key).or_default() += n;
            }
            for (key, n) in counts.unique {
                *summary.unique.entry(key).or_default() += n;
            }
            for (key, rows) in counts.sample {
                summary.sample.entry(key).or_default().extend(rows);
            }
        }
        println!("distinct_lower_bounds {}", summary.truncated);
        for (check, n) in summary.unique {
            println!("distinct {check:?} {n}");
        }
        for ((route, check), n) in summary.totals {
            println!("count {route:?} {check:?} {n}");
            let rows = summary.sample.get_mut(&(route, check)).unwrap();
            rows.sort_by_key(|r| (r.date, r.player, r.parent, r.borrower));
            for row in rows.iter().take(6) {
                println!("example {check:?} {row:?}");
            }
        }
    }
}

#[test]
fn daily_looks_share_a_pair_but_do_not_create_talks() {
    let mut counts = Counts::default();
    let mut look = LoanLook {
        date: NaiveDate::from_ymd_opt(2026, 8, 1).unwrap(),
        route: LoanRoute::Listed,
        player: 31,
        parent: 7,
        borrower: 9,
        request: None,
        deal: None,
    };
    for _ in 0..10 {
        counts.add(look, LoanCheck::Evaluated);
        counts.add(look, LoanCheck::NoRole);
        look.date = look.date.succ_opt().unwrap();
    }
    assert_eq!(counts.pairs.len(), 1);
    assert_eq!(
        counts.dates[&((31, 7, 9), (look.route, LoanCheck::NoRole))],
        (1023, 10)
    );
    assert_eq!(counts.totals[&(look.route, LoanCheck::Evaluated)], 10);
    assert_eq!(counts.unique[&LoanCheck::NoRole], 1);
    assert!(!counts.unique.contains_key(&LoanCheck::Opened));
    assert_eq!(counts.sample[&(look.route, LoanCheck::NoRole)].len(), 4);
}
