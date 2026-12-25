use chrono::NaiveDate;
use simulator_core::club::staff::perception::AbilityEstimator;
use simulator_core::r#match::MatchResult;
use simulator_core::transfers::pool::PoolEvent;
use simulator_core::world::SimulatorData;
use simulator_core::{Person, Player};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;

#[derive(Default)]
struct Spell {
    id: u32,
    start: usize,
    release: Option<NaiveDate>,
    age: u8,
    level: u8,
    position: String,
    first_block: Option<&'static str>,
    reviews: BTreeMap<&'static str, usize>,
    missed: usize,
    offers: Vec<(usize, u32, &'static str)>,
    refused: usize,
    failures: usize,
    end: Option<usize>,
    buyer: Option<u32>,
    appearances: u32,
    minutes: u32,
}

impl Spell {
    fn event(&mut self, day: usize, event: PoolEvent) {
        match event {
            PoolEvent::Review(_, _, route) => *self.reviews.entry(route).or_default() += 1,
            PoolEvent::Miss(..) => self.missed += 1,
            PoolEvent::Terms { buyer, route, .. } => self.offers.push((day, buyer, route)),
            PoolEvent::Refused(..) => self.refused += 1,
            PoolEvent::Settlement(_, _, false) => self.failures += 1,
            PoolEvent::Settlement(_, buyer, true) => {
                assert!(self.end.replace(day).is_none());
                self.buyer = Some(buyer);
            }
            PoolEvent::Retired(_) => assert!(self.end.replace(day).is_none()),
        }
    }

    fn bidders(&self) -> usize {
        self.offers
            .iter()
            .map(|o| o.1)
            .collect::<HashSet<_>>()
            .len()
    }

    fn follow_up(&self, through: usize, horizon: usize) -> Option<bool> {
        (through >= self.start + horizon).then(|| self.end.is_none_or(|d| d > self.start + horizon))
    }

    fn write(&self, out: &mut BufWriter<File>, through: usize, pending: bool) {
        let first = self.offers.first().map_or(0, |o| o.0);
        let routes = self
            .offers
            .iter()
            .map(|o| o.2)
            .collect::<Vec<_>>()
            .join(",");
        let status = if self.buyer.is_some() {
            "signed"
        } else if self.end.is_some() {
            "retired"
        } else {
            "open"
        };
        writeln!(out,"{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{:?}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{:?}\t{:?}",
            self.id, self.start, self.release.map_or_else(|| "unknown".into(), |d| d.to_string()),
            self.age, self.level, self.position, self.first_block.unwrap_or("none"),
            self.reviews.values().sum::<usize>(), self.reviews, self.missed, first, self.offers.len(),
            self.bidders(), routes, self.refused, self.failures, status, self.end.unwrap_or(0),
            self.buyer.unwrap_or(0), self.appearances, self.minutes, pending, self.follow_up(through, 365)).unwrap();
    }
}

pub(super) struct Census {
    spells: Vec<Spell>,
    pool: HashMap<u32, usize>,
    signed: HashMap<u32, (u32, usize)>,
    log: BufWriter<File>,
    balance: (usize, usize, usize),
    previous: usize,
}

impl Census {
    pub fn open(world: &SimulatorData, path: &Path) -> Self {
        let mut census = Self {
            spells: Vec::new(),
            pool: HashMap::new(),
            signed: HashMap::new(),
            log: BufWriter::new(File::create(path.join("events.tsv")).unwrap()),
            balance: (world.free_agents.len(), 0, 0),
            previous: 0,
        };
        writeln!(
            census.log,
            "day\tid\tbuyer\tevent\troute\twage\tyears\trole"
        )
        .unwrap();
        for player in world.free_agents.iter() {
            census.enter(player, world.date.date(), 0);
        }
        census
    }

    fn enter(&mut self, player: &Player, date: NaiveDate, day: usize) {
        self.signed.remove(&player.id);
        assert!(self.pool.insert(player.id, self.spells.len()).is_none());
        self.spells.push(Spell {
            id: player.id,
            start: day,
            age: player.age(date),
            release: player
                .free_agent_state()
                .and_then(|s| s.confirmed_release()),
            level: AbilityEstimator::level_on(player, date),
            position: format!("{:?}", player.position().position_group()),
            ..Spell::default()
        });
    }

    fn games(&mut self, games: &[MatchResult]) {
        for game in games {
            let Some(raw) = &game.details else { continue };
            if raw.fixture.is_none_or(|f| f.is_friendly()) {
                continue;
            }
            for side in [&raw.left_team_players, &raw.right_team_players] {
                for &id in side.main.iter().chain(&side.substitutes_used) {
                    if let Some(&(team, index)) = self.signed.get(&id)
                        && team == side.team_id
                    {
                        self.spells[index].appearances += 1;
                        self.spells[index].minutes += raw
                            .player_stats
                            .get(&id)
                            .map(|p| p.minutes_played)
                            .or_else(|| raw.minutes_from_sheet(team, id, side.main.contains(&id)))
                            .map_or(0, u32::from);
                    }
                }
            }
        }
    }

    fn process(&mut self, day: usize, event: PoolEvent) {
        let (id, buyer, kind, route, wage, years, role) = match event {
            PoolEvent::Review(id, ..) | PoolEvent::Miss(id, _) => {
                self.spells[self.pool[&id]].event(day, event);
                return;
            }
            PoolEvent::Terms {
                player,
                buyer,
                route,
                wage,
                years,
                role,
            } => (player, buyer, "terms", route, wage, years, role),
            PoolEvent::Refused(id, buyer) => (id, buyer, "refused", "", 0, 0, ""),
            PoolEvent::Retired(id) => (id, 0, "retired", "", 0, 0, ""),
            PoolEvent::Settlement(id, buyer, ok) => (
                id,
                buyer,
                if ok { "signed" } else { "failed" },
                "",
                0,
                0,
                "",
            ),
        };
        // A negotiation can finish after a rival has registered the player.
        if !self.pool.contains_key(&id)
            && matches!(
                event,
                PoolEvent::Refused(..) | PoolEvent::Settlement(_, _, false)
            )
        {
            return;
        }
        self.spells[self.pool[&id]].event(day, event);
        writeln!(
            self.log,
            "{day}\t{id}\t{buyer}\t{kind}\t{route}\t{wage}\t{years}\t{role}"
        )
        .unwrap();
    }

    fn pool_move(pool: &HashMap<u32, usize>, player: u32, from: u32) -> bool {
        from == 0 && pool.contains_key(&player)
    }

    pub fn tick(
        &mut self,
        world: &SimulatorData,
        date: NaiveDate,
        day: usize,
        games: &[MatchResult],
    ) {
        self.games(games);
        let mut exits = Vec::new();
        for event in PoolEvent::drain() {
            self.process(day, event);
            if let PoolEvent::Retired(id) | PoolEvent::Settlement(id, _, true) = event {
                exits.push(id);
            }
        }
        let mut rows = HashMap::new();
        if !exits.is_empty() {
            for country in world.continents.iter().flat_map(|c| &c.countries) {
                for deal in country
                    .transfer_market
                    .transfer_history
                    .iter()
                    .rev()
                    .take_while(|r| r.transfer_date >= date)
                {
                    if deal.transfer_date == date
                        && Self::pool_move(&self.pool, deal.player_id, deal.from_club_id)
                    {
                        assert!(rows.insert(deal.player_id, deal.to_club_id).is_none());
                    }
                }
            }
        }
        for id in exits {
            let index = self.pool.remove(&id).unwrap();
            let spell = &self.spells[index];
            if let Some(buyer) = spell.buyer {
                assert_eq!(
                    rows.remove(&id),
                    Some(buyer),
                    "missing history for {id} on {date}"
                );
                let team = world.club(buyer).unwrap().teams.main().unwrap().id;
                self.signed.insert(id, (team, index));
                self.balance.1 += 1;
            } else {
                self.balance.2 += 1;
            }
        }
        assert!(rows.is_empty());
        for player in world.free_agents.iter() {
            if let Some(&i) = self.pool.get(&player.id) {
                if self.spells[i].first_block.is_none()
                    && let Some((when, reason)) =
                        player.free_agent_state().and_then(|s| s.last_block)
                    && when == date
                {
                    self.spells[i].first_block = Some(reason.label());
                }
            } else {
                self.enter(player, date, day);
            }
        }
        assert_eq!(
            world.free_agents.len(),
            self.pool.len(),
            "unexplained exit on {date}"
        );
    }

    pub fn report(&mut self, world: &SimulatorData, day: usize, path: &Path) {
        let pending: HashSet<_> = world
            .continents
            .iter()
            .flat_map(|c| &c.countries)
            .flat_map(|c| c.transfer_market.negotiations.values())
            .filter(|n| n.selling_club_id == 0 && n.status.is_active())
            .map(|n| n.player_id)
            .collect();
        let mut out = BufWriter::new(File::create(path.join(format!("spells-{day}.tsv"))).unwrap());
        writeln!(out,"id\tstart\trelease\tage\tlevel\tposition\tblock\treviews\tby_route\tmisses\tfirst\toffers\tbidders\troutes\trefused\tfailed\tstatus\tend\tbuyer\tgames\tminutes\tpending\topen365").unwrap();
        for s in &self.spells {
            s.write(&mut out, day, s.end.is_none() && pending.contains(&s.id));
        }
        self.log.flush().unwrap();
        let (open, signed, retired) = self.balance;
        let close = self.pool.len();
        let entries = self
            .spells
            .iter()
            .filter(|s| s.start > self.previous)
            .count();
        println!(
            "flow through={day} open={open} entries={entries} signed={signed} retired={retired} close={close}"
        );
        assert_eq!(open + entries, close + signed + retired);
        self.balance = (close, 0, 0);
        self.previous = day;
    }
}

#[test]
fn three_reviews_two_bidders_one_job() {
    let mut spell = Spell::default();
    for buyer in 1..=3 {
        spell.event(1, PoolEvent::Review(7, buyer, "request"));
        if buyer != 1 {
            spell.event(
                1,
                PoolEvent::Terms {
                    player: 7,
                    buyer,
                    route: "request",
                    wage: 10000,
                    years: 1,
                    role: "backup",
                },
            );
        }
    }
    spell.event(1, PoolEvent::Settlement(7, 2, false));
    spell.event(1, PoolEvent::Settlement(7, 3, true));
    assert_eq!(spell.reviews["request"], 3);
    assert_eq!(spell.bidders(), 2);
    assert_eq!(spell.buyer, Some(3));
}

#[test]
fn waits_begin_at_observation_and_restart_after_release() {
    let mut spell = Spell::default();
    assert!(spell.release.is_none() && spell.offers.is_empty());
    assert_eq!(spell.follow_up(364, 365), None);
    assert_eq!(spell.follow_up(365, 365), Some(true));
    spell.event(366, PoolEvent::Settlement(1, 3, true));
    let mut second = Spell {
        start: 500,
        ..Spell::default()
    };
    second.event(700, PoolEvent::Retired(1));
    assert_eq!(second.follow_up(730, 365), None);
    assert_eq!(second.follow_up(865, 365), Some(false));
    assert!(second.buyer.is_none());
}

#[test]
fn no_credit_for_precontracts_or_domestic_moves_before_the_sweep() {
    let entered = HashMap::from([(1, 0)]);
    assert!(!Census::pool_move(&entered, 2, 0));
    assert!(!Census::pool_move(&entered, 3, 10));
    assert!(!Census::pool_move(&entered, 1, 10));
    assert!(Census::pool_move(&entered, 1, 0));
}
