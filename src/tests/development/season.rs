use super::detail::Detail;
use super::{Player, Run, SimulatorData, SkillKey, Skills, Table, TeamType};
use chrono::NaiveDate;
use simulator_core::club::player::development::{GrowthLedger, GrowthSource};
use simulator_core::club::player::maturation::MaturationGroup;
use simulator_core::r#match::{CompetitionKind, MatchResult};
use simulator_core::utils::DateUtils;
use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::Write;

#[derive(Default)]
struct Usage {
    senior: u32,
    league: u32,
    friendlies: u32,
    missing: u32,
    weeks: u32,
    loan: u32,
}

impl Usage {
    fn appearance(&mut self, mins: Option<u16>, official: bool, league: bool, friendly: bool) {
        match mins {
            Some(m) if m > 0 => {
                self.senior += u32::from(m) * u32::from(official);
                self.league += u32::from(official && league);
                self.friendlies += u32::from(friendly);
            }
            None if official => self.missing += 1,
            _ => {}
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) enum Place {
    Squad(TeamType),
    Academy,
    Free,
}

pub(super) struct Season {
    pub detail: Option<Detail>,
    snapshots: Table,
    balances: Table,
    sources: Table,
    games_log: Table,
    decisions: DefaultHasher,
    opening: HashMap<u32, GrowthLedger>,
    date: NaiveDate,
    usage: HashMap<u32, Usage>,
    pub games: usize,
    pub missing: usize,
}

impl Season {
    pub fn new(run: &Run) -> Self {
        let keys = SkillKey::ALL.map(|k| format!("{k:?}")).join(" ");
        Self {
            detail: (run.mode == "detail").then(|| Detail::new(run)),
            snapshots: run.table(
                "players.txt",
                &format!(
                    "date id age position generated club team place loan recorded scored pa \
                     senior league friendly missing weeks loanweeks {keys}"
                ),
            ),
            balances: run.table("balances.txt","date id opening primary [initial] [remaining]"),
            sources: run.table(
                "sources.txt",
                "start end id minutes fitting banked family sessions matches maturation ageing layoff mentoring",
            ),
            games_log: run.table(
                "stints.txt",
                "tick fixture game competition team squad player start used minutes slot standard",
            ),
            decisions: DefaultHasher::new(),
            opening: HashMap::new(),
            date: run.start,
            usage: HashMap::new(),
            games: 0,
            missing: 0,
        }
    }

    pub fn players(world: &SimulatorData) -> impl Iterator<Item = (&Player, u32, u32, Place)> {
        world
            .continents
            .iter()
            .flat_map(|a| &a.countries)
            .flat_map(|c| &c.clubs)
            .flat_map(|c| {
                c.teams
                    .iter()
                    .flat_map(move |t| {
                        t.players
                            .iter()
                            .map(move |p| (p, c.id, t.id, Place::Squad(t.team_type)))
                    })
                    .chain(
                        c.academy
                            .players
                            .players
                            .iter()
                            .map(move |p| (p, c.id, 0, Place::Academy)),
                    )
            })
            .chain(world.free_agents.iter().map(|p| (p, 0, 0, Place::Free)))
    }

    pub fn values(p: &Player) -> Skills {
        let mut skills = [0.; SkillKey::ALL.len()];
        for (slot, (_, value)) in skills.iter_mut().zip(p.skills.iter_all()) {
            *slot = value;
        }
        skills
    }

    pub fn week(&mut self, world: &SimulatorData) {
        for (p, _, _, _) in Self::players(world) {
            let u = self.usage.entry(p.id).or_default();
            u.weeks += 1;
            u.loan += u32::from(p.is_on_loan());
        }
    }

    pub fn snapshot(&mut self, world: &SimulatorData) {
        if let Some(reader) = &mut self.detail {
            reader.annual(world);
        }
        let end = world.date.date();
        let mut next = HashMap::new();
        for (p, club, team, place) in Self::players(world) {
            let id = p.id;
            let position = p.position();
            let attr = &p.player_attributes;
            let u = self.usage.remove(&id).unwrap_or_default();
            let age = DateUtils::age(p.birth_date, end);
            let scored = p.skills.calculate_ability_for_position(position);
            let place = match place {
                Place::Squad(kind) => format!("{kind:?}"),
                Place::Academy => "Academy".into(),
                Place::Free => "Free".into(),
            };
            write!(self.snapshots,
                "{end} {id} {age} {position:?} {} {club} {team} {place} {} {} {scored} {} {} {} {} {} {} {}",
                p.is_generated(),p.is_on_loan(),attr.current_ability,attr.potential_ability,
                u.senior,u.league,u.friendlies,u.missing,u.weeks,u.loan
            ).unwrap();
            for value in Self::values(p) {
                write!(self.snapshots, " {value}").unwrap();
            }
            writeln!(self.snapshots).unwrap();
            if let Some((opening, initial)) = p.development.opening_shares()
                && let Some(remaining) = p.development.remaining()
            {
                write!(self.balances, "{end} {id} {opening:?} {position:?}").unwrap();
                for amount in initial.into_iter().chain(remaining) {
                    write!(self.balances, " {amount}").unwrap();
                }
                writeln!(self.balances).unwrap();
            } else {
                writeln!(self.balances, "{end} {id} ? {position:?} ? ?").unwrap();
            }
            if let Some(before) = self.opening.get(&id) {
                if let Some(g) = p.development.ledger.between(before, self.date, end) {
                    for group in MaturationGroup::ALL {
                        write!(
                            self.sources,
                            "{} {end} {id} {} {} {} {group:?}",
                            self.date,
                            g.minutes(),
                            g.fitting_minutes(),
                            g.banked()
                        )
                        .unwrap();
                        for source in GrowthSource::ALL {
                            write!(self.sources, " {}", g.change(source, group)).unwrap();
                        }
                        writeln!(self.sources).unwrap();
                    }
                } else {
                    writeln!(self.sources, "{} {end} {id} ? ? ? ? ? ? ? ? ? ?", self.date).unwrap();
                }
            }
            next.insert(id, p.development.ledger);
        }
        self.snapshots.flush().unwrap();
        self.balances.flush().unwrap();
        self.sources.flush().unwrap();
        self.games_log.flush().unwrap();
        self.opening = next;
        self.usage.clear();
        self.date = end;
    }

    pub fn matches(&mut self, world: &SimulatorData, date: NaiveDate, games: &[MatchResult]) {
        let mut seen = HashSet::new();
        for game in games {
            let Some(raw) = &game.details else {
                self.missing += 1;
                continue;
            };
            self.games += 1;
            let fixture = raw.fixture.map(|f| f.date).unwrap_or(date);
            let competition = raw
                .fixture
                .map_or_else(|| "unknown".into(), |f| format!("{:?}", f.competition));
            let friendly = raw.fixture.is_some_and(|f| f.is_friendly());
            for side in [&raw.left_team_players, &raw.right_team_players] {
                let team = side.team_id;
                if let Some(reader) = &mut self.detail {
                    reader.fixture(team);
                }
                let squad = world.team(team).map(|t| t.team_type);
                let official = raw.fixture.is_some() && !friendly && squad == Some(TeamType::Main);
                for &id in side
                    .main
                    .iter()
                    .chain(&side.substitutes)
                    .chain(&side.substitutes_used)
                {
                    if !seen.insert((&game.id, team, id)) {
                        continue;
                    }
                    let start = side.main.contains(&id);
                    let used = start || side.substitutes_used.contains(&id);
                    let mins = if used {
                        raw.player_stats
                            .get(&id)
                            .map(|s| s.minutes_played)
                            .or_else(|| raw.minutes_from_sheet(team, id, start))
                    } else {
                        Some(0)
                    };
                    self.usage.entry(id).or_default().appearance(
                        mins,
                        official,
                        raw.fixture
                            .is_some_and(|f| f.competition == CompetitionKind::League),
                        friendly,
                    );
                    if let Some(reader) = &mut self.detail {
                        reader.appearance(date, id, team, mins, official);
                    }
                    let slot = side.played_slot(id);
                    (date, team, id, start, mins).hash(&mut self.decisions);
                    writeln!(
                        self.games_log,
                        "{date} {fixture} {} {competition} {team} {squad:?} {id} \
                         {start} {used} {mins:?} {slot:?} {}",
                        game.id, raw.standard_of_football
                    )
                    .unwrap();
                }
            }
        }
        if let Some(reader) = &mut self.detail {
            reader.after(world, date);
        }
    }

    pub fn finish(mut self, world: &SimulatorData) {
        for (p, club, team, _) in Self::players(world) {
            (
                p.id,
                club,
                team,
                p.player_attributes.current_ability,
                p.contract.as_ref().map(|c| (c.expiration, c.salary)),
            )
                .hash(&mut self.decisions);
        }
        println!("decisions={:016x}", self.decisions.finish());
    }
}

#[test]
fn july_and_a_change_of_club_do_not_end_the_interval() {
    let mut total = Usage::default();
    for (team, days) in [(1, 12), (2, 7)] {
        for _ in 0..days {
            total.appearance(Some(100), true, team == 1, false);
        }
    }
    assert_eq!((total.senior, total.league), (1900, 12));
    let mut bench = Usage::default();
    for _ in 0..40 {
        bench.appearance(Some(5), true, true, false);
    }
    bench.appearance(None, true, true, false);
    bench.appearance(Some(90), false, false, true);
    assert_eq!((bench.senior, bench.missing, bench.friendlies), (200, 1, 1));
}
