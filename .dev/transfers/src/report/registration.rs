use super::event::{Event, Result};
use chrono::NaiveDate;
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

#[derive(Clone, Copy, Hash, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(super) enum Deal {
    Free,
    Loan,
    Permanent,
}

impl Deal {
    pub fn parse(s: &str) -> Result<Self> {
        match s {
            "free" => Ok(Self::Free),
            "loan" => Ok(Self::Loan),
            "permanent" => Ok(Self::Permanent),
            _ => Err(format!("invalid history type {s}").into()),
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Free => "free",
            Self::Loan => "loan",
            Self::Permanent => "permanent",
        }
    }
}

#[derive(Clone, Copy, Hash, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(super) struct Movement {
    pub day: NaiveDate,
    pub player: u32,
    pub seller: u32,
    pub buyer: u32,
    pub deal: Deal,
}

pub(super) struct Terms {
    pub fee: f64,
    pub reason: String,
}

impl Movement {
    pub fn from_event(e: &Event<'_>, deal: Deal) -> Result<Self> {
        Ok(Self {
            day: e.date("day")?,
            player: e.id("player")?,
            seller: e.id("seller")?,
            buyer: e.id("buyer")?,
            deal,
        })
    }
    pub fn acquisition(self, terms: &Terms) -> bool {
        self.buyer != 0
            && self.buyer != self.seller
            && !terms.reason.starts_with("signing_reason_academy_")
    }
}

pub(super) struct Imported {
    pub owner: u32,
    pub birth: Option<NaiveDate>,
    pub expiry: Option<NaiveDate>,
    pub borrower: bool,
}

pub(super) struct OpeningPlayer {
    pub club: u32,
    pub parent: Option<u32>,
    pub due: Option<NaiveDate>,
    pub expiry: Option<NaiveDate>,
}

#[derive(Default)]
pub(super) struct Registry {
    pub associations: HashMap<u32, u32>,
    pub codes: BTreeMap<u32, String>,
    pub locations: HashMap<u32, u32>,
    pub moves: BTreeMap<Movement, Terms>,
    pub imports: HashMap<u32, Imported>,
    pub opening: HashMap<u32, OpeningPlayer>,
}

impl Registry {
    pub fn observe(&mut self, e: &Event<'_>) -> Result<()> {
        match e.kind {
            "association" => {
                let association = e.id("country")?;
                self.associations.insert(e.id("club")?, association);
                self.codes
                    .entry(association)
                    .or_insert(e.get("code")?.to_owned());
            }
            "import" => {
                self.imports.insert(
                    e.id("player")?,
                    Imported {
                        owner: e.id("owner")?,
                        birth: e.option_date("birth")?,
                        expiry: e.option_date("expiry")?,
                        borrower: e.get("borrower")? != "None",
                    },
                );
            }
            "opening_player" => {
                let id = e.id("player")?;
                let club = e.id("club")?;
                self.locations.insert(id, club);
                let parent = e.option_id("parent")?;
                self.opening.insert(
                    id,
                    OpeningPlayer {
                        club,
                        parent,
                        due: e.option_date("due")?,
                        expiry: e.option_date("expiry")?,
                    },
                );
            }
            "placement" => {
                self.locations.insert(e.id("player")?, e.id("club")?);
            }
            "registration" => {
                let key = Movement::from_event(e, Deal::parse(e.get("kind")?)?)?;
                let terms = Terms {
                    fee: e.number("fee")?,
                    reason: e.get("reason")?.to_owned(),
                };
                self.moves.insert(key, terms);
            }
            _ => {}
        }
        Ok(())
    }

    pub fn route(&self, buyer: u32, seller: u32) -> &'static str {
        match (
            self.associations.get(&buyer),
            self.associations.get(&seller),
        ) {
            (Some(a), Some(b)) if a == b => "domestic",
            (Some(_), Some(_)) => "foreign",
            _ => "unknown",
        }
    }

    pub fn association(&self, buyer: u32) -> String {
        self.associations
            .get(&buyer)
            .map_or_else(|| "unknown".to_owned(), u32::to_string)
    }
}

#[derive(Default)]
pub(super) struct Counts(pub BTreeMap<Vec<String>, u64>);

impl Counts {
    pub fn add<const N: usize>(&mut self, keys: [&str; N], n: u64) {
        *self
            .0
            .entry(keys.iter().map(|s| (*s).to_string()).collect())
            .or_default() += n;
    }

    pub fn write(&self, dir: &Path, file: &str, headers: &[&str]) -> Result<()> {
        let mut writer = Event::writer(dir, file, headers)?;
        for (keys, n) in &self.0 {
            let count = n.to_string();
            writer.write_record(keys.iter().map(String::as_str).chain([count.as_str()]))?;
        }
        writer.flush()?;
        Ok(())
    }
}
