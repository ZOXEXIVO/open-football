use super::event::{Event, Result};
use super::reference::Reference;
use super::registration::Registry;
use super::world::{Spell, WorldReport};
use chrono::NaiveDate;
use std::collections::{BTreeMap, HashMap};
use std::fs::File;
use std::path::Path;

struct OutsideReturn {
    day: NaiveDate,
    spell: Spell,
    employment_end: Option<NaiveDate>,
}

#[derive(Default)]
pub(super) struct Loans {
    returns: HashMap<u32, Vec<OutsideReturn>>,
    closed: HashMap<(u32, Spell), Vec<(NaiveDate, u32)>>,
    unresolved: Vec<(NaiveDate, u32, Spell)>,
}

impl Loans {
    pub fn observe(&mut self, e: &Event<'_>) -> Result<()> {
        let player = e.id("player")?;
        let day = e.date("day")?;
        let spell = (e.id("borrower")?, e.id("owner")?, e.date("due")?);
        match e.kind {
            "loan_end" => self.returns.entry(player).or_default().push(OutsideReturn {
                day,
                spell,
                employment_end: e.option_date("expiry")?,
            }),
            "spell_closed" => self
                .closed
                .entry((player, spell))
                .or_default()
                .push((day, e.id("destination")?)),
            "unresolved_loan" => self.unresolved.push((day, player, spell)),
            _ => {}
        }
        Ok(())
    }

    pub fn write(
        &self,
        dir: &Path,
        world: &WorldReport,
        reg: &Registry,
        reference: Option<&Reference>,
    ) -> Result<Vec<String>> {
        let mut w = Event::writer(
            dir,
            "unresolved-loans.csv",
            &["scan", "player", "borrower", "owner", "due"],
        )?;
        for (day, p, (b, o, due)) in &self.unresolved {
            w.write_record([
                day.to_string(),
                p.to_string(),
                b.to_string(),
                o.to_string(),
                due.to_string(),
            ])?;
        }
        w.flush()?;
        let scan = if world.lines.contains_key("inventory") {
            format!("scheduled loan scans unresolved={}", self.unresolved.len())
        } else {
            "Scheduled loan scans were not recorded in this capture.".to_owned()
        };
        let mut lines = vec![scan];
        let Some((first, initial)) = world.outside.first_key_value() else {
            return Ok(lines);
        };
        let last = world
            .population
            .keys()
            .next_back()
            .map_or(first, |(day, _)| day);
        let current = world.outside.get(last);
        let mut w = Event::writer(
            dir,
            "outside-loans.csv",
            &[
                "player",
                "borrower",
                "owner",
                "due",
                "cohort",
                "outcome",
                "as_of",
                "destination",
            ],
        )?;
        let mut counts = BTreeMap::new();
        let mut players: Vec<_> = initial.iter().collect();
        players.sort_by_key(|(id, _)| **id);
        for (&p, &spell) in players {
            let (borrower, owner, due) = spell;
            if due < *first {
                continue;
            }
            let (outcome, day, destination) =
                if current.and_then(|players| players.get(&p)) == Some(&spell) {
                    ("same spell", *last, borrower)
                } else if let Some(closed) = self.closed.get(&(p, spell)).and_then(|v| v.first()) {
                    ("closed spell", closed.0, closed.1)
                } else {
                    ("unexplained", *last, 0)
                };
            *counts.entry(outcome).or_insert(0_u32) += 1;
            w.write_record([
                &p.to_string(),
                &borrower.to_string(),
                &owner.to_string(),
                &due.to_string(),
                "in date",
                outcome,
                &day.to_string(),
                &destination.to_string(),
            ])?;
        }
        if let Some(r) = reference {
            self.write_stuck(&mut w, reg, r, (*first, *last), &mut counts)?;
        }
        w.flush()?;
        for (name, n) in counts {
            lines.push(format!("outside loan {name}={n}"));
        }
        Ok(lines)
    }

    fn write_stuck(
        &self,
        w: &mut csv::Writer<File>,
        reg: &Registry,
        r: &Reference,
        dates: (NaiveDate, NaiveDate),
        counts: &mut BTreeMap<&str, u32>,
    ) -> Result<()> {
        let (first, last) = dates;
        let mut ids: Vec<_> = r.stuck.iter().copied().collect();
        ids.sort_unstable();
        for p in ids {
            let player = reg.opening.get(&p);
            let spell = player.and_then(|a| Some((a.club, a.parent.unwrap_or(0), a.due?)));
            let mut ends = self
                .returns
                .get(&p)
                .into_iter()
                .flatten()
                .filter(|end| Some(end.spell) == spell);
            if let Some(end) = ends.next() {
                let (b, o, due) = end.spell;
                let day = end.day;
                let outcome = if end.employment_end.is_some_and(|end| end > day) {
                    "external employment"
                } else {
                    "expired to pool"
                };
                *counts.entry(outcome).or_insert(0) += 1;
                *counts.entry("repeat outside returns").or_insert(0) += ends.count() as u32;
                w.write_record([
                    &p.to_string(),
                    &b.to_string(),
                    &o.to_string(),
                    &due.to_string(),
                    "stuck",
                    outcome,
                    &day.to_string(),
                    "",
                ])?;
            } else if let Some(owned) = player.filter(|a| a.due.is_none() && a.parent.is_none()) {
                *counts.entry("owned at import").or_insert(0) += 1;
                w.write_record([
                    &p.to_string(),
                    &owned.club.to_string(),
                    "0",
                    "",
                    "stuck",
                    "owned at import",
                    &first.to_string(),
                    "",
                ])?;
            } else {
                *counts.entry("no recorded settlement").or_insert(0) += 1;
                w.write_record([
                    &p.to_string(),
                    "",
                    "",
                    "",
                    "stuck",
                    "no recorded settlement",
                    &last.to_string(),
                    "",
                ])?;
            }
        }
        Ok(())
    }
}
