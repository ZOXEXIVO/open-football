use super::event::{Event, Result};
use super::reference::Reference;
use super::registration::{Counts, Registry};
use super::world::WorldReport;
use chrono::{Days, NaiveDate};
use database::DatabaseLoader;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::Path;

type AcademyDays = BTreeMap<NaiveDate, (u32, u32, HashSet<u32>)>;

#[derive(Default)]
pub(super) struct Outcomes {
    free_entries: HashMap<(NaiveDate, u32, u32), bool>,
}

impl Outcomes {
    pub fn membership(&mut self, e: &Event<'_>) -> Result<()> {
        if e.get("cause")? == "free" && e.get("sign")? == "1" {
            self.free_entries.insert(
                (e.date("day")?, e.id("player")?, e.id("club")?),
                e.get("foreign")? == "true",
            );
        }
        Ok(())
    }

    pub fn opening(
        dir: &Path,
        reg: &Registry,
        date: NaiveDate,
        reference: Option<&Reference>,
    ) -> Result<Vec<String>> {
        let releases: HashSet<_> = reg
            .moves
            .iter()
            .filter(|(m, t)| {
                m.day == date && m.buyer == 0 && t.reason == "dec_reason_contract_expired"
            })
            .map(|(m, _)| m.player)
            .collect();
        let pool = Self::write_opening_players(dir, reg, &releases)?;
        let explicit = releases
            .iter()
            .filter(|id| {
                reg.imports
                    .get(id)
                    .and_then(|i| i.expiry)
                    .is_some_and(|d| d < date)
            })
            .count();
        let self_loans = reg
            .opening
            .values()
            .filter(|p| p.due.is_some() && p.parent == Some(p.club))
            .count();
        let mut lines = vec![format!(
            "opening ids={} roster={} pool={pool} releases={} explicitly_expired={explicit} self_loans={self_loans}",
            reg.imports.len(),
            reg.opening.len(),
            releases.len()
        )];
        if let Some(r) = reference {
            let missing = releases.intersection(&r.missing).count();
            let expired = releases.intersection(&r.expired).count();
            lines.push(format!(
                "opening source missing released={missing}/{} genuine released={expired}/{} other={}",
                r.missing.len(), r.expired.len(), releases.len() - missing - expired
            ));
        }
        Ok(lines)
    }

    fn write_opening_players(dir: &Path, reg: &Registry, releases: &HashSet<u32>) -> Result<usize> {
        let db = DatabaseLoader::load();
        let passports: HashMap<_, _> = db
            .players_odb
            .iter()
            .flat_map(|db| db.records())
            .map(|r| (r.id, r.country_id))
            .collect();
        let mut pool_nations = BTreeMap::new();
        let mut w = Event::writer(
            dir,
            "opening-registrations.csv",
            &[
                "player",
                "source_owner",
                "source_expiry",
                "physical_club",
                "main_expiry",
                "loan_parent",
                "loan_due",
                "free_pool",
                "expired_on_first_tick",
            ],
        )?;
        let mut ids: BTreeSet<_> = reg.imports.keys().copied().collect();
        ids.extend(reg.opening.keys());
        let mut pool = 0;
        for i in ids {
            let src = reg.imports.get(&i);
            let player = reg.opening.get(&i);
            let free = src.is_some_and(|s| s.owner == 0 && !s.borrower) && player.is_none();
            if free {
                pool += 1;
                *pool_nations
                    .entry(passports.get(&i).copied().unwrap_or_default())
                    .or_insert(0_u32) += 1;
            }
            w.write_record([
                i.to_string(),
                src.map(|s| s.owner.to_string()).unwrap_or_default(),
                src.and_then(|s| s.expiry)
                    .map(|d| d.to_string())
                    .unwrap_or_default(),
                player.map(|p| p.club.to_string()).unwrap_or_default(),
                player
                    .and_then(|p| p.expiry)
                    .map(|d| d.to_string())
                    .unwrap_or_default(),
                player
                    .and_then(|p| p.parent)
                    .map(|id| id.to_string())
                    .unwrap_or_default(),
                player
                    .and_then(|p| p.due)
                    .map(|d| d.to_string())
                    .unwrap_or_default(),
                free.to_string(),
                releases.contains(&i).to_string(),
            ])?;
        }
        w.flush()?;
        let mut w = Event::writer(
            dir,
            "opening-pool.csv",
            &["nationality_id", "country", "players"],
        )?;
        for (c, n) in pool_nations {
            w.write_record([
                c.to_string(),
                reg.codes.get(&c).cloned().unwrap_or_default(),
                n.to_string(),
            ])?;
        }
        w.flush()?;
        Ok(pool)
    }

    pub fn write(
        &self,
        dir: &Path,
        reg: &Registry,
        world: &WorldReport,
        first: NaiveDate,
        reference: Option<&Reference>,
    ) -> Result<Vec<String>> {
        let mut same = 0;
        let mut fees = 0.0;
        let mut academy = AcademyDays::new();
        let mut first_move = HashMap::<u32, NaiveDate>::new();
        let mut entries = Counts::default();
        for (m, t) in &reg.moves {
            if m.seller == m.buyer && t.reason == "dec_loan_buyout" {
                same += 1;
                fees += t.fee;
            }
            if t.reason.starts_with("signing_reason_academy_") {
                let v = academy.entry(m.day).or_default();
                v.0 += 1;
                if t.reason == "signing_reason_academy_emergency_callup" {
                    v.1 += 1;
                    v.2.insert(m.buyer);
                }
            }
            if !m.acquisition(t) {
                continue;
            }
            first_move.entry(m.player).or_insert(m.day);
            if let Some(&foreign) = self.free_entries.get(&(m.day, m.player, m.buyer)) {
                let country = reg
                    .associations
                    .get(&m.buyer)
                    .and_then(|c| reg.codes.get(c))
                    .map_or("unknown", String::as_str);
                let source = if m.seller == 0 {
                    "global_pool"
                } else if reg.route(m.buyer, m.seller) == "domestic" {
                    "same_association"
                } else {
                    "other_association"
                };
                entries.add(
                    [
                        &Event::season(m.day).to_string(),
                        country,
                        source,
                        if foreign { "true" } else { "false" },
                        &t.reason,
                    ],
                    1,
                );
            }
        }
        entries.write(
            dir,
            "free-entries.csv",
            &[
                "season",
                "country",
                "source",
                "foreign_national",
                "reason",
                "entries",
            ],
        )?;
        Self::write_academy(dir, &academy, reg.associations.len())?;
        let sums = academy
            .values()
            .fold((0, 0), |(a, b), (all, n, _)| (a + all, b + n));
        let mut lines = vec![
            format!("same-club buyouts={same} fees_usd={fees}"),
            format!(
                "all emergency callups={} academy_promotions={}",
                sums.1, sums.0
            ),
        ];
        if let Some((all, n, clubs)) = academy.get(&(first + Days::new(2))) {
            lines.push(format!(
                "opening third-day emergency callups={n} promotions={all} clubs={}/{}",
                clubs.len(),
                reg.associations.len()
            ));
        }
        if let Some(r) = reference {
            let (mut all, mut unmoved) = (0, 0);
            for (p, (day, age)) in &world.retired {
                if r.missing.contains(p) && *age < 25 {
                    all += 1;
                    unmoved += usize::from(first_move.get(p).is_none_or(|d| d > day));
                }
            }
            lines.push(format!("missing-contract cohort={} retired_under_25={all} retired_before_next_acquisition={unmoved}",r.missing.len()));
        }
        Ok(lines)
    }

    fn write_academy(dir: &Path, days: &AcademyDays, simulated_clubs: usize) -> Result<()> {
        let mut w = Event::writer(
            dir,
            "academy-calls.csv",
            &[
                "date",
                "promotions",
                "emergency",
                "clubs_with_emergency",
                "simulated_clubs",
            ],
        )?;
        for (day, (all, n, clubs)) in days {
            w.write_record([
                day.to_string(),
                all.to_string(),
                n.to_string(),
                clubs.len().to_string(),
                simulated_clubs.to_string(),
            ])?;
        }
        w.flush()?;
        Ok(())
    }
}
