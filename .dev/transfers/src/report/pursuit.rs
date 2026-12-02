use super::event::{Event, Result};
use super::registration::{Counts, Deal, Movement, Registry};
use chrono::{Datelike, NaiveDate};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

type Pair = (u32, u32);
type Binding = (u32, u32, Option<u32>);
type Episode = (u32, u32, u32, NaiveDate);
type Filing = (u32, u32, NaiveDate, String, u32);

pub(super) struct Lead {
    pub buyer: u32,
    pub player: u32,
    pub seller: u32,
    pub day: NaiveDate,
    pub source: String,
    pub staff: u32,
    pub kind: String,
    pub route: &'static str,
    pub stages: BTreeMap<String, NaiveDate>,
    pub decisions: BTreeMap<String, String>,
    pub last_day: NaiveDate,
    pub outcome: String,
    pub registration: Option<Movement>,
}

impl Lead {
    fn observe(&mut self, stage: &str, day: NaiveDate, outcome: &str) {
        self.stages.entry(stage.to_owned()).or_insert(day);
        self.decisions.insert(stage.to_owned(), outcome.to_owned());
        if self.registration.is_none() {
            self.last_day = day;
            self.outcome = outcome.to_owned();
        }
    }
}

pub(super) struct Talk {
    pub opened: NaiveDate,
    pub buyer: u32,
    pub route: &'static str,
    pub lead: Option<usize>,
    pub stages: BTreeSet<String>,
    active: bool,
    failed: bool,
}

#[derive(Default)]
pub(super) struct Pursuits {
    pub leads: Vec<Lead>,
    filings: HashMap<Filing, usize>,
    latest: HashMap<(Pair, NaiveDate), usize>,
    bindings: HashMap<Binding, usize>,
    shortlist: HashMap<Binding, String>,
    pub talks: HashMap<Episode, Talk>,
    opened: HashMap<(u32, u32, u32), NaiveDate>,
    failed_today: HashSet<(u32, u32, u32)>,
    accepted: Vec<(Movement, Episode)>,
    pub registered: HashMap<Movement, Option<usize>>,
    last_decision: HashMap<(usize, Option<u32>, String), String>,
    pub decisions: Counts,
    pub outstanding: Counts,
}

impl Pursuits {
    pub fn observe(&mut self, e: &Event<'_>, registry: &Registry) -> Result<()> {
        let pair = (e.id("buyer")?, e.id("player")?);
        let day = e.date("day")?;
        let request = e.request()?;
        let binding = (pair.0, pair.1, request);
        let mut lead = self.bindings.get(&binding).copied();
        match e.kind {
            "advice" if e.get("filed")? == "true" => {
                self.file(e, registry, pair, day)?;
            }
            "intake" => {
                let filed = e.date("filed")?;
                let specific = e.optional("source").and_then(|source| {
                    let staff = e.optional("staff")?.parse().ok()?;
                    self.filings
                        .get(&(pair.0, pair.1, filed, source.to_owned(), staff))
                        .copied()
                });
                lead = specific.or_else(|| self.latest.get(&(pair, filed)).copied());
                if let Some(id) = lead {
                    let decision = e.get("decision")?;
                    self.leads[id].observe("intake", day, decision);
                    if matches!(decision, "attach" | "open" | "seed" | "already_shortlisted") {
                        self.bindings.insert(binding, id);
                        if decision == "already_shortlisted" {
                            self.leads[id].observe("shortlist", day, decision);
                        }
                    }
                }
            }
            "shortlist" => {
                let decision = e.get("decision")?;
                if matches!(decision, "Available" | "CurrentlyPursuing") {
                    self.shortlist.insert(binding, decision.to_owned());
                } else {
                    self.shortlist.remove(&binding);
                }
                if let Some(id) = lead {
                    self.leads[id].observe("shortlist", day, decision);
                    if decision == "closed" {
                        self.bindings.remove(&binding);
                    }
                }
            }
            "hearing" | "approach" | "settlement" => {
                if e.kind == "settlement"
                    && e.get("decision")? == "execution_failed"
                    && let Some(negotiation) = e.option_id("negotiation")?
                {
                    self.failed_today.insert((pair.0, pair.1, negotiation));
                    return Ok(());
                }
                if let Some(id) = lead {
                    let stage = match e.kind {
                        "hearing" => "board",
                        "approach" => "approach_review",
                        _ => "settlement",
                    };
                    self.leads[id].observe(stage, day, e.get("decision")?);
                }
            }
            "talk" if e.get("loan")? == "false" => {
                self.talk(e, registry, pair, day, lead)?;
            }
            _ => {}
        }
        if let (Some(id), Some(decision)) = (lead, e.optional("decision")) {
            let previous = self
                .last_decision
                .insert((id, request, e.kind.to_owned()), decision.to_owned());
            if previous.as_deref() != Some(decision) {
                self.decisions.add(
                    [
                        &Event::season(day).to_string(),
                        self.leads[id].route,
                        e.kind,
                        decision,
                    ],
                    1,
                );
            }
        }
        Ok(())
    }

    fn file(
        &mut self,
        e: &Event<'_>,
        registry: &Registry,
        (buyer, player): Pair,
        day: NaiveDate,
    ) -> Result<()> {
        let source = e.get("source")?;
        let staff = e.id("staff")?;
        let key = (buyer, player, day, source.to_owned(), staff);
        let id = if let Some(&known) = self.filings.get(&key) {
            known
        } else {
            let seller = registry.locations.get(&player).copied().unwrap_or_default();
            let id = self.leads.len();
            self.leads.push(Lead {
                buyer,
                player,
                seller,
                day,
                source: source.to_owned(),
                staff,
                kind: e.get("kind")?.to_owned(),
                route: registry.route(buyer, seller),
                stages: BTreeMap::new(),
                decisions: BTreeMap::new(),
                last_day: day,
                outcome: String::new(),
                registration: None,
            });
            self.filings.insert(key, id);
            id
        };
        self.latest.insert(((buyer, player), day), id);
        self.leads[id].observe("filed", day, "filed");
        Ok(())
    }

    fn talk(
        &mut self,
        e: &Event<'_>,
        registry: &Registry,
        pair: Pair,
        day: NaiveDate,
        lead: Option<usize>,
    ) -> Result<()> {
        let opened = e.date("opened")?;
        let negotiation = e.id("negotiation")?;
        let episode = (pair.0, pair.1, negotiation, opened);
        self.opened.insert((pair.0, pair.1, negotiation), opened);
        let seller = e.id("seller")?;
        let status = e.get("status")?;
        let phase = e.get("phase")?;
        let talk = self.talks.entry(episode).or_insert_with(|| Talk {
            opened,
            buyer: pair.0,
            route: registry.route(pair.0, seller),
            lead,
            stages: BTreeSet::new(),
            active: false,
            failed: false,
        });
        talk.active = matches!(status, "Pending" | "Countered");
        talk.stages.insert("approach".to_owned());
        talk.stages.insert(phase.to_owned());
        if let Some(id) = talk.lead {
            let lead = &mut self.leads[id];
            lead.observe("approach", day, status);
            lead.observe(
                phase,
                day,
                if status == "Rejected" {
                    e.get("rejection")?
                } else {
                    status
                },
            );
        }
        if status == "Accepted" {
            self.accepted.push((
                Movement {
                    day,
                    player: pair.1,
                    seller,
                    buyer: pair.0,
                    deal: Deal::Permanent,
                },
                episode,
            ));
        }
        Ok(())
    }

    pub fn close_day(&mut self, day: NaiveDate, registry: &Registry) {
        // The execution receipt can precede the end-of-tick negotiation snapshot.
        for (buyer, player, negotiation) in self.failed_today.drain() {
            let Some(&opened) = self.opened.get(&(buyer, player, negotiation)) else {
                continue;
            };
            let Some(talk) = self.talks.get_mut(&(buyer, player, negotiation, opened)) else {
                continue;
            };
            if talk.failed {
                continue;
            }
            talk.failed = true;
            talk.active = false;
            if let Some(id) = talk.lead {
                let lead = &mut self.leads[id];
                lead.observe("settlement", day, "execution_failed");
                self.decisions.add(
                    [
                        &Event::season(day).to_string(),
                        lead.route,
                        "settlement",
                        "execution_failed",
                    ],
                    1,
                );
            }
        }
        for (movement, episode) in self.accepted.drain(..) {
            if registry.moves.get(&movement).is_none_or(|t| t.fee <= 0.0) {
                continue;
            }
            let talk = self.talks.get_mut(&episode).expect("observed negotiation");
            if talk.failed {
                continue;
            }
            let std::collections::hash_map::Entry::Vacant(receipt) =
                self.registered.entry(movement)
            else {
                continue;
            };
            receipt.insert(talk.lead);
            talk.stages.insert("registered".to_owned());
            if let Some(id) = talk.lead {
                self.leads[id].observe("registered", movement.day, "registered");
                self.leads[id].registration = Some(movement);
            }
        }
        if day.month() != 7 || day.day() != 31 {
            return;
        }
        let mut open = HashMap::new();
        for (id, lead) in self.leads.iter().enumerate() {
            if lead.registration.is_none()
                && !lead.stages.contains_key("intake")
                && (day - lead.day).num_days() <= 7
            {
                open.insert(id, "awaiting_intake");
            }
        }
        for (binding, status) in &self.shortlist {
            if let Some(&id) = self.bindings.get(binding)
                && self.leads[id].registration.is_none()
            {
                open.insert(id, status);
            }
        }
        for talk in self.talks.values() {
            if talk.active
                && let Some(id) = talk.lead
                && self.leads[id].registration.is_none()
            {
                open.insert(id, "in_negotiation");
            }
        }
        for (id, status) in open {
            self.outstanding.add(
                [
                    &Event::season(day).to_string(),
                    self.leads[id].route,
                    status,
                ],
                1,
            );
        }
    }
}
