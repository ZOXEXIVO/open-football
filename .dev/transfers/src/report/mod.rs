//! Offline reports for the transfer census event stream and dated world checkpoints.
mod conversion;
mod development;
mod event;
mod loans;
mod outcomes;
mod pursuit;
mod reference;
mod registration;
mod world;

#[cfg(test)]
mod tests;

use chrono::NaiveDate;
use development::Development;
use event::{Event, Result};
use loans::Loans;
use outcomes::Outcomes;
use pursuit::Pursuits;
use reference::Reference;
use registration::{Counts, Registry};
use std::fs::{self, File};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use world::WorldReport;

#[derive(Default)]
pub(super) struct TransferCensusReport {
    registry: Registry,
    pursuits: Pursuits,
    development: Development,
    loans: Loans,
    outcomes: Outcomes,
    supply: Counts,
    slates: Counts,
    day: Option<NaiveDate>,
}

struct Inputs {
    dir: PathBuf,
    control: Option<PathBuf>,
    archive: Option<PathBuf>,
    inventory: Option<PathBuf>,
}

impl Inputs {
    fn parse(args: &[String]) -> Result<Self> {
        let (dir, options) = args.split_first().ok_or(
            "expected --report CAPTURE [--control CAPTURE --archive DIRECTORY] [--inventory WORLD.TXT]",
        )?;
        let mut inputs = Self {
            dir: PathBuf::from(dir),
            control: None,
            archive: None,
            inventory: None,
        };
        let mut args = options.iter();
        while let Some(k) = args.next() {
            let v = PathBuf::from(args.next().ok_or("missing report option value")?);
            match k.as_str() {
                "--control" => inputs.control = Some(v),
                "--archive" => inputs.archive = Some(v),
                "--inventory" => inputs.inventory = Some(v),
                _ => return Err(format!("unknown report option {k}").into()),
            }
        }
        if inputs.archive.is_some() != inputs.control.is_some() {
            return Err("--archive and --control must be supplied together".into());
        }
        if inputs.inventory.is_some() && inputs.archive.is_none() {
            return Err(
                "--inventory needs --archive and --control for the history comparison".into(),
            );
        }
        Ok(inputs)
    }
}

impl TransferCensusReport {
    pub fn run(args: &[String]) -> Result<()> {
        let inputs = Inputs::parse(args)?;
        let reference = inputs
            .archive
            .as_deref()
            .zip(inputs.control.as_deref())
            .map(|(a, c)| Reference::read(a, c))
            .transpose()?;
        let mut report = Self::default();
        report.read(&inputs.dir.join("events.log"))?;
        let world = WorldReport::read(&inputs.dir)?;
        report.write(&inputs, reference.as_ref(), &world)
    }

    fn read(&mut self, path: &Path) -> Result<()> {
        let mut f = BufReader::new(File::open(path)?);
        let mut line = String::new();
        while f.read_line(&mut line)? != 0 {
            if let Some(e) = Event::from_log(&line) {
                self.observe(&e)?;
            }
            line.clear();
        }
        if let Some(day) = self.day {
            self.pursuits.close_day(day, &self.registry);
        }
        Ok(())
    }

    fn observe(&mut self, e: &Event<'_>) -> Result<()> {
        match e.kind {
            "association" | "import" | "opening_player" => return self.registry.observe(e),
            "placement" | "registration" | "development_case" | "loan_end" | "spell_closed"
            | "unresolved_loan" | "membership" | "supply" | "advice" | "intake" | "shortlist"
            | "hearing" | "approach" | "talk" | "settlement" => {}
            _ => return Ok(()),
        }
        let day = e.date("day")?;
        if self.day != Some(day) {
            if let Some(previous) = self.day {
                self.pursuits.close_day(previous, &self.registry);
            }
            self.day = Some(day);
        }
        match e.kind {
            "placement" | "registration" => self.registry.observe(e)?,
            "development_case" => self.development.observe(e)?,
            "loan_end" | "spell_closed" | "unresolved_loan" => self.loans.observe(e)?,
            "membership" => self.outcomes.membership(e)?,
            "supply" => self.supply(e, day)?,
            _ => {
                self.pursuits.observe(e, &self.registry)?;
                if e.kind == "talk" {
                    self.development.observe(e)?;
                }
            }
        }
        Ok(())
    }

    fn supply(&mut self, e: &Event<'_>, day: NaiveDate) -> Result<()> {
        let channel = e.get("channel")?;
        let association = e.get("association")?;
        let season = Event::season(day).to_string();
        for scope in ["home", "foreign"] {
            self.supply.add(
                [&season, association, channel, scope],
                u64::from(e.id(scope)?),
            );
        }
        if channel == "watch_slate" {
            let month = day.format("%Y-%m").to_string();
            let foreign = e.id("foreign")?;
            self.slates.add([&month, association, "evaluations"], 1);
            self.slates.add(
                [&month, association, "with_foreign_candidates"],
                u64::from(foreign > 0),
            );
            self.slates.add(
                [&month, association, "foreign_candidates"],
                u64::from(foreign),
            );
        }
        Ok(())
    }

    fn write(
        &self,
        inputs: &Inputs,
        reference: Option<&Reference>,
        world: &WorldReport,
    ) -> Result<()> {
        let dir = &inputs.dir;
        let day = self.day.ok_or("no dated recruitment events")?;
        let first = self
            .registry
            .moves
            .keys()
            .next()
            .ok_or("no registrations")?
            .day;
        let (daily, history, missing, extra) = world
            .history
            .ok_or("missing final registration checkpoint")?;
        if missing != 0 || extra != 0 || daily != history || daily != self.registry.moves.len() {
            let observed = self.registry.moves.len();
            return Err(format!("registration totals differ: {observed} observed, {daily} daily, {history} in history, {missing} missing, {extra} extra").into());
        }
        let mut lines = vec![format!(
            "registration_reconciliation daily={daily} history={history} missing={missing} extra={extra}"
        )];
        if let (Some(baseline), Some(control)) = (reference, &inputs.control) {
            if dir.canonicalize()? == control.canonicalize()? {
                lines.push(baseline.compare(&self.registry)?);
            }
            if let Some(inventory) = &inputs.inventory {
                lines.push(baseline.inventory(inventory)?);
            }
        }
        self.pursuits.write(dir, &self.registry, day)?;
        self.supply.write(
            dir,
            "supply.csv",
            &["season", "association", "channel", "scope", "count"],
        )?;
        self.slates.write(
            dir,
            "buyer-slates.csv",
            &["month", "association", "measure", "count"],
        )?;
        let mut w = Event::writer(dir, "associations.csv", &["association", "country"])?;
        for (c, code) in &self.registry.codes {
            w.write_record([&c.to_string(), code])?;
        }
        w.flush()?;
        world.write(dir)?;
        lines.extend(Outcomes::opening(dir, &self.registry, first, reference)?);
        lines.extend(
            self.outcomes
                .write(dir, &self.registry, world, first, reference)?,
        );
        lines.push(self.development.write(dir, &self.registry)?);
        lines.extend(self.loans.write(dir, world, &self.registry, reference)?);
        let text = lines.join("\n") + "\n";
        fs::write(dir.join("audit.txt"), &text)?;
        print!("{text}");
        Ok(())
    }
}
