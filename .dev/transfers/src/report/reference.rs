use super::event::{Event, Result};
use super::registration::{Deal, Movement, Registry, Terms};
use chrono::NaiveDate;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::Path;

#[derive(Default)]
pub(super) struct Reference {
    pub history: BTreeMap<Movement, Terms>,
    pub missing: HashSet<u32>,
    pub expired: HashSet<u32>,
    pub stuck: HashSet<u32>,
}

impl Reference {
    pub fn read(archive: &Path, control: &Path) -> Result<Self> {
        let history = Self::movements(&archive.join("movements.csv"))?;
        let mut source = HashMap::new();
        let mut line = String::new();
        let mut log = BufReader::new(File::open(control.join("events.log"))?);
        while log.read_line(&mut line)? != 0 {
            if let Some(e) = Event::from_log(&line) {
                if e.kind == "import" {
                    source.insert(e.id("player")?, e.option_date("expiry")?);
                }
                if e.kind == "opening_player" && !source.is_empty() {
                    break;
                }
            }
            line.clear();
        }
        let first = history
            .keys()
            .next()
            .ok_or("archived history is empty")?
            .day;
        let mut missing = HashSet::new();
        let mut expired = HashSet::new();
        for (m, t) in &history {
            if m.day == first && m.buyer == 0 && t.reason == "dec_reason_contract_expired" {
                match source.get(&m.player) {
                    Some(None) => {
                        missing.insert(m.player);
                    }
                    Some(Some(expiry)) if *expiry < first => {
                        expired.insert(m.player);
                    }
                    Some(Some(_)) => {}
                    None => {
                        return Err(
                            format!("missing original source record for {}", m.player).into()
                        );
                    }
                }
            }
        }
        let mut stuck = HashSet::new();
        for line in BufReader::new(File::open(archive.join("loan-returns.log"))?).lines() {
            if let Some((_, tail)) = line?.split_once("not found for player ") {
                let digits: String = tail.chars().take_while(char::is_ascii_digit).collect();
                stuck.insert(digits.parse()?);
            }
        }
        Ok(Self {
            history,
            missing,
            expired,
            stuck,
        })
    }

    fn movements(path: &Path) -> Result<BTreeMap<Movement, Terms>> {
        let mut input = csv::Reader::from_path(path)?;
        let headers = input.headers()?.clone();
        let col = |key: &str| {
            headers
                .iter()
                .position(|v| v == key)
                .ok_or_else(|| format!("missing archive column {key}"))
        };
        let (date, id, seller, buyer, kind) = (
            col("date")?,
            col("player_id")?,
            col("from_club_id")?,
            col("to_club_id")?,
            col("history_type")?,
        );
        let (fee, reason) = (col("fee_usd")?, col("reason")?);
        let mut history = BTreeMap::new();
        for record in input.records() {
            let r = record?;
            let key = Movement {
                day: r[date].parse()?,
                player: r[id].parse()?,
                seller: r[seller].parse()?,
                buyer: r[buyer].parse()?,
                deal: Deal::parse(&r[kind])?,
            };
            history.insert(
                key,
                Terms {
                    fee: r[fee].parse()?,
                    reason: r[reason].to_owned(),
                },
            );
        }
        Ok(history)
    }

    pub fn compare(&self, registry: &Registry) -> Result<String> {
        let missing = self
            .history
            .keys()
            .filter(|k| !registry.moves.contains_key(k))
            .count();
        let extra = registry
            .moves
            .keys()
            .filter(|k| !self.history.contains_key(k))
            .count();
        let changed = registry
            .moves
            .iter()
            .filter(|(k, t)| {
                self.history
                    .get(k)
                    .is_some_and(|a| a.reason != t.reason || (a.fee - t.fee).abs() > 1.0)
            })
            .count();
        if (missing, extra, changed) != (0, 0, 0) {
            return Err(format!("archive comparison: {missing} missing, {extra} extra, {changed} differing fees or reasons").into());
        }
        Ok(format!(
            "All {} archived identities and signing reasons match. All fees agree within one dollar.",
            self.history.len()
        ))
    }

    pub fn inventory(&self, path: &Path) -> Result<String> {
        let mut seen = HashSet::new();
        let mut observation = None;
        for l in BufReader::new(File::open(path)?).lines() {
            let l = l?;
            if l.starts_with("registration_inventory ") {
                observation = Some(l);
                continue;
            }
            if let Some(body) = l.strip_prefix("record ") {
                let f: Vec<_> = body.split_whitespace().collect();
                if let [day, player, seller, buyer, deal] = f.as_slice() {
                    seen.insert(Movement {
                        day: day.parse::<NaiveDate>()?,
                        player: player.parse()?,
                        seller: seller.parse()?,
                        buyer: buyer.parse()?,
                        deal: Deal::parse(deal)?,
                    });
                } else {
                    return Err(format!("invalid inventory registration {l}").into());
                }
            }
        }
        if seen.len() != self.history.len() || !self.history.keys().all(|m| seen.contains(m)) {
            return Err("inventory replay differs from archived registrations".into());
        }
        Ok(format!(
            "All {} archived registrations match.\n{}",
            seen.len(),
            observation.ok_or("missing inventory reading")?
        ))
    }
}
