use super::event::{Event, Result};
use chrono::NaiveDate;
use std::collections::{BTreeMap, HashMap};
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::Path;

pub(super) type Spell = (u32, u32, NaiveDate);

#[derive(Default)]
pub(super) struct WorldReport {
    pub lines: BTreeMap<String, String>,
    pub population: BTreeMap<(NaiveDate, String), (i32, i32, f64)>,
    pub flows: BTreeMap<(NaiveDate, String, String, i32), (i32, i32)>,
    pub outside: BTreeMap<NaiveDate, HashMap<u32, Spell>>,
    pub retired: HashMap<u32, (NaiveDate, u8)>,
    pub history: Option<(usize, usize, usize, usize)>,
}

impl WorldReport {
    pub fn read(dir: &Path) -> Result<Self> {
        let mut world = Self::default();
        let mut input = BufReader::new(File::open(dir.join("world.txt"))?);
        let mut line = String::new();
        let mut youth = false;
        while input.read_line(&mut line)? != 0 {
            let l = line.trim();
            if l.starts_with("division ")
                || l.starts_with("division_flow ")
                || l.starts_with("outside_loan ")
            {
                if let Some(e) = Event::from_body(l) {
                    world.population_event(&e)?;
                }
            } else if l.starts_with("pathway retirement ") {
                let r = Event::from_body(&l["pathway ".len()..]).expect("retirement fields");
                world
                    .retired
                    .insert(r.id("player")?, (r.date("date")?, r.get("age")?.parse()?));
            } else if l.starts_with("registration_reconciliation ") {
                let r = Event::from_body(l).expect("registration history counts");
                world.history = Some((
                    r.id("daily")? as usize,
                    r.id("history")? as usize,
                    r.id("missing")? as usize,
                    r.id("extra")? as usize,
                ));
                world.lines.insert("history".into(), l.into());
            } else if youth && l.starts_with("players:") {
                world.lines.insert("youth_above_floor".into(), l.into());
            } else {
                world.remember(l);
            }
            youth = l.starts_with("-- trap census:");
            line.clear();
        }
        Ok(world)
    }

    fn remember(&mut self, line: &str) {
        let metrics = [
            ("settings", "census database_sha256="),
            ("arms", "market arms:"),
            ("opening", "opening roster_and_budgets"),
            ("eligible_seniors", "judgeable "),
            ("zero_appearances", "zero-app seniors:"),
            ("unused_no_signal", "of which NO availability"),
            (
                "listing_without_row",
                "is_transfer_listed flag with NO listing row:",
            ),
            ("contracts", "contracted "),
            ("loan_use", "pathway loan-use imported=false "),
            ("inventory", "registration_inventory "),
            ("cross_border_history", "WORLD cross-border moves:"),
            ("opening_loans", "opening loan cohort=imported "),
        ];
        for (name, prefix) in metrics {
            if line.starts_with(prefix) {
                self.lines.insert(name.into(), line.into());
                return;
            }
        }
        if line.starts_with("total ") && line.contains("365+:") {
            self.lines.insert("free_pool".into(), line.into());
        }
    }

    fn population_event(&mut self, e: &Event<'_>) -> Result<()> {
        let day = e.date("day")?;
        if e.kind == "outside_loan" {
            self.outside.entry(day).or_default().insert(
                e.id("player")?,
                (e.id("borrower")?, e.id("owner")?, e.date("due")?),
            );
            return Ok(());
        }
        let cc = e.get("country")?.to_owned();
        let foreign = e.get("foreign")?.parse()?;
        let n = e.get("total")?.parse()?;
        if e.kind == "division" {
            self.population
                .insert((day, cc), (foreign, n, e.number("profile")?));
        } else {
            self.flows.insert(
                (day, cc, e.get("cause")?.to_owned(), e.get("sign")?.parse()?),
                (foreign, n),
            );
        }
        Ok(())
    }

    pub fn write(&self, dir: &Path) -> Result<()> {
        let mut w = Event::writer(dir, "world-metrics.csv", &["measure", "observation"])?;
        for (key, value) in &self.lines {
            w.write_record([key, value])?;
        }
        w.flush()?;
        self.write_divisions(dir)?;
        let mut w = Event::writer(
            dir,
            "division-flows.csv",
            &[
                "checkpoint",
                "country",
                "cause",
                "direction",
                "foreign",
                "total",
            ],
        )?;
        for ((day, cc, cause, sign), (f, n)) in &self.flows {
            w.write_record([
                &day.to_string(),
                cc,
                cause,
                &sign.to_string(),
                &f.to_string(),
                &n.to_string(),
            ])?;
        }
        w.flush()?;
        Ok(())
    }

    fn write_divisions(&self, dir: &Path) -> Result<()> {
        let mut w = Event::writer(
            dir,
            "division-reconciliation.csv",
            &[
                "checkpoint",
                "country",
                "foreign",
                "total",
                "observed_share",
                "profile",
                "within_10_points",
                "net_foreign_and_total_by_cause",
            ],
        )?;
        let mut annual = BTreeMap::new();
        if let Some((opening, _)) = self.population.keys().next() {
            for ((day, cc), (f, n, target)) in &self.population {
                let start = self
                    .population
                    .get(&(*opening, cc.clone()))
                    .ok_or("division missing from opening")?;
                let mut causes = BTreeMap::new();
                for ((date, code, cause, _), (df, dn)) in &self.flows {
                    if day == date && cc == code {
                        let count = causes.entry(cause.as_str()).or_insert((0, 0));
                        count.0 += df;
                        count.1 += dn;
                    }
                }
                let closed = causes
                    .values()
                    .fold((start.0, start.1), |(a, b), (df, dn)| (a + df, b + dn));
                if closed != (*f, *n) {
                    return Err(format!(
                        "division {cc} on {day} closed to {closed:?} instead of {f}/{n}"
                    )
                    .into());
                }
                let observed_share = f64::from(*f) / f64::from(*n);
                let within = (observed_share - target).abs() <= 0.1;
                let coverage = annual.entry(*day).or_insert((0, 0));
                coverage.0 += i32::from(within);
                coverage.1 += 1;
                let net = causes
                    .iter()
                    .map(|(k, (a, b))| format!("{k}={a}/{b}"))
                    .collect::<Vec<_>>()
                    .join(" ");
                w.write_record([
                    &day.to_string(),
                    cc,
                    &f.to_string(),
                    &n.to_string(),
                    &observed_share.to_string(),
                    &target.to_string(),
                    &within.to_string(),
                    &net,
                ])?;
            }
        }
        w.flush()?;
        let mut w = Event::writer(
            dir,
            "profile-coverage.csv",
            &["checkpoint", "within_10_points", "divisions"],
        )?;
        for (day, (count, n)) in annual {
            w.write_record([day.to_string(), count.to_string(), n.to_string()])?;
        }
        w.flush()?;
        Ok(())
    }
}
