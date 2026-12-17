//! Intervals end on the first morning after the match. The ledger reports
//! families, so no individual skill is credited to a guessed source.
use super::season::Season;
use super::{NaiveDate, Player, Run, SimulatorData, SkillKey, Skills, Table};
use simulator_core::PlayerPositionType;
use simulator_core::club::player::development::{
    GrowthLedger, GrowthSource, MatchFootball, PositionalSkillCeilings, SessionWork, SkillBlueprint,
};
use simulator_core::club::player::maturation::MaturationGroup;
use simulator_core::club::player::training::observation::{
    TrainingDelivery, TrainingObservation, TrainingObserver, TrainingOpportunity, TrainingPlace,
};
use simulator_core::utils::DateUtils;
use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::mem::take;
use std::sync::{Arc, Mutex};

struct Delivery {
    day: Option<NaiveDate>,
    team: Option<u32>,
    planned_match: Option<bool>,
    sessions: u32,
    quality: f32,
    reps: Skills,
    academy_minutes: f32,
}

impl Default for Delivery {
    fn default() -> Self {
        Self {
            day: None,
            team: None,
            planned_match: None,
            sessions: 0,
            quality: 0.,
            reps: [0.; SkillKey::ALL.len()],
            academy_minutes: 0.,
        }
    }
}

#[derive(Default)]
struct Practice(Mutex<HashMap<u32, Delivery>>);

impl TrainingObserver for Practice {
    fn planned(&self, p: &Player, item: TrainingOpportunity<'_>) {
        self.0
            .lock()
            .unwrap()
            .entry(p.id)
            .or_default()
            .planned_match = Some(item.day.match_day);
    }
    fn academy_games(&self, p: &Player, _: TrainingPlace, game: &MatchFootball) {
        self.0
            .lock()
            .unwrap()
            .entry(p.id)
            .or_default()
            .academy_minutes += game.minutes;
    }
    fn delivered(
        &self,
        p: &Player,
        date: NaiveDate,
        work: &SessionWork,
        delivery: TrainingDelivery<'_>,
    ) {
        let place = match delivery {
            TrainingDelivery::Academy(place) => place,
            TrainingDelivery::Squad { attribution, .. } => attribution.place,
        };
        let mut rows = self.0.lock().unwrap();
        let d = rows.entry(p.id).or_default();
        d.day = Some(date);
        d.team = place.team;
        d.sessions += 1;
        d.quality += work.quality();
        for k in SkillKey::ALL {
            d.reps[k.idx()] += work.reps(k);
        }
    }
}

struct Reading {
    date: NaiveDate,
    pos: PlayerPositionType,
    age: u8,
    values: Skills,
    ledger: GrowthLedger,
    training: PositionalSkillCeilings,
    limit: PositionalSkillCeilings,
    target: Skills,
    reps: Skills,
}

impl Reading {
    fn of(p: &Player, date: NaiveDate) -> Self {
        let age = DateUtils::age_in_years(p.birth_date, date);
        let weights = p.development.weights(p);
        let level = SkillBlueprint::level(
            p.position(),
            f32::from(p.player_attributes.potential_ability),
            &weights,
        );
        Self {
            age: DateUtils::age(p.birth_date, date),
            date,
            pos: p.position(),
            values: Season::values(p),
            ledger: p.development.ledger,
            training: PositionalSkillCeilings::for_training(p, age),
            limit: PositionalSkillCeilings::for_player(p, age),
            target: weights.map(|w| (w * level).clamp(1., 20.)),
            reps: [0.; SkillKey::ALL.len()],
        }
    }

    fn keys(keeper: bool) -> impl Iterator<Item = SkillKey> {
        SkillKey::ALL.into_iter().filter(move |k| {
            if keeper {
                k.idx() >= SkillKey::GkAerialReach.idx()
            } else {
                k.idx() <= SkillKey::Technique.idx()
            }
        })
    }

    fn add(&mut self, work: &Delivery) {
        for (total, reps) in self.reps.iter_mut().zip(work.reps) {
            *total += reps;
        }
    }

    fn report(&self, out: &mut Table, kind: &str, p: &Player, end: NaiveDate) {
        let keeper = self.pos.is_goalkeeper();
        let family = if keeper {
            MaturationGroup::Goalkeeping
        } else {
            MaturationGroup::Technical
        };
        let now = Season::values(p);
        let growth = p.development.ledger.between(&self.ledger, self.date, end);
        write!(
            out,
            "{kind} {} {end} {} {} {:?} {} {} {family:?}",
            self.date,
            p.id,
            self.age,
            self.pos,
            p.is_generated(),
            p.player_attributes.potential_ability
        )
        .unwrap();
        if let Some(g) = growth {
            write!(out, " {} {}", g.minutes(), g.mean_fit()).unwrap();
            for source in GrowthSource::ALL {
                write!(out, " {}", g.change(source, family)).unwrap();
            }
        } else {
            write!(out, " ? ? ? ? ? ? ?").unwrap();
        }
        let mut changes = Changes::default();
        for k in Self::keys(keeper) {
            let i = k.idx();
            let a = self.values[i];
            let b = now[i];
            if changes.record(a, b) {
                write!(
                    out,
                    " {k:?},{a},{b},{},{},{},{},{},{}",
                    a.floor(),
                    b.floor(),
                    self.reps[i],
                    self.training.get(k),
                    self.limit.get(k),
                    self.target[i]
                )
                .unwrap();
            }
        }
        writeln!(
            out,
            " {} {} {} {}",
            changes.present, changes.flat, changes.visible, changes.net
        )
        .unwrap();
    }
}

#[derive(Default)]
struct Changes {
    present: u8,
    flat: u8,
    visible: u8,
    net: f32,
}

impl Changes {
    fn record(&mut self, a: f32, b: f32) -> bool {
        if a <= 0. || b <= 0. {
            return false;
        }
        self.present += 1;
        self.flat += u8::from(a == b);
        self.visible += u8::from(b.floor() > a.floor());
        self.net += b - a;
        true
    }
}

pub(super) struct Detail {
    practice: Arc<Practice>,
    periods: Table,
    training: Table,
    missing: Table,
    before: HashMap<u32, Reading>,
    previous: HashMap<u32, Reading>,
    annual: HashMap<u32, Reading>,
    today: HashMap<u32, (u32, u16, bool)>,
    fixtures: HashSet<u32>,
}

impl Detail {
    pub fn new(run: &Run) -> Self {
        let practice = Arc::new(Practice::default());
        assert!(TrainingObservation::install(practice.clone()));
        Self {
            practice,
            periods: run.table(
                "intervals.txt",
                "kind start end id age position generated pa family minutes fit sessions matches \
                 maturation ageing layoff [key,raw0,raw1,floor0,floor1,reps,practice,limit,target] \
                 count flat visible net",
            ),
            training: run.table(
                "practice.txt",
                "tick date id team sessions quality_sum academy_minutes planned_match \
                 team_played appeared_for",
            ),
            missing: run.table("issues.txt", "date id reason"),
            before: HashMap::new(),
            previous: HashMap::new(),
            annual: HashMap::new(),
            today: HashMap::new(),
            fixtures: HashSet::new(),
        }
    }

    pub fn before(&mut self, world: &SimulatorData) {
        self.before.clear();
        for (p, _, _, _) in Season::players(world) {
            self.before.insert(p.id, Reading::of(p, world.date.date()));
        }
    }

    pub fn annual(&mut self, world: &SimulatorData) {
        let date = world.date.date();
        let mut next = HashMap::new();
        for (p, _, _, _) in Season::players(world) {
            if let Some(a) = self.annual.get(&p.id) {
                a.report(&mut self.periods, "annual", p, date);
            }
            next.insert(p.id, Reading::of(p, date));
        }
        self.annual = next;
        self.previous.retain(|id, _| self.annual.contains_key(id));
        self.periods.flush().unwrap();
        self.training.flush().unwrap();
    }

    pub fn fixture(&mut self, team: u32) {
        self.fixtures.insert(team);
    }

    pub fn appearance(
        &mut self,
        date: NaiveDate,
        id: u32,
        team: u32,
        minutes: Option<u16>,
        official: bool,
    ) {
        let Some(m) = minutes else {
            writeln!(self.missing, "{date} {id} missing_minutes").unwrap();
            return;
        };
        if m > 0 && self.today.insert(id, (team, m, official)).is_some() {
            writeln!(self.missing, "{date} {id} multiple_appearances").unwrap();
        }
    }

    pub fn after(&mut self, world: &SimulatorData, date: NaiveDate) {
        let end = world.date.date();
        let daily = take(&mut *self.practice.0.lock().unwrap());
        for (id, d) in daily {
            if d.sessions == 0 && d.academy_minutes == 0. {
                continue;
            }
            for rows in [&mut self.annual, &mut self.previous, &mut self.before] {
                if let Some(r) = rows.get_mut(&id) {
                    r.add(&d);
                }
            }
            let played = d.team.map(|team| self.fixtures.contains(&team));
            let appearance = self.today.get(&id).map(|t| t.0);
            writeln!(
                self.training,
                "{date} {:?} {id} {:?} {} {} {} {:?} {played:?} {appearance:?}",
                d.day, d.team, d.sessions, d.quality, d.academy_minutes, d.planned_match
            )
            .unwrap();
        }
        self.fixtures.clear();
        for (id, (_, minutes, official)) in self.today.drain() {
            let (Some(a), Some(p)) = (self.before.get(&id), world.player(id)) else {
                writeln!(self.missing, "{date} {id} missing_player").unwrap();
                continue;
            };
            a.report(&mut self.periods, "day", p, end);
            if official
                && minutes >= 75
                && let Some(last) = self.previous.insert(id, Reading::of(p, end))
            {
                last.report(&mut self.periods, "since", p, end);
            }
        }
    }
}

#[test]
fn raw_changes_use_present_profile_skills() {
    let mut changes = Changes::default();
    assert!(changes.record(12.1, 12.135));
    assert!((changes.net - 0.035).abs() < 0.00001);
    assert_eq!((changes.flat, changes.visible), (0, 0));
    changes.record(11.9, 12.1);
    changes.record(10., 10.);
    changes.record(15., 14.);
    assert!(!changes.record(0., 2.));
    assert_eq!((changes.present, changes.flat, changes.visible), (4, 1, 1));
    assert!(changes.net < 0.);
    assert_eq!(Reading::keys(true).count(), 13);
    assert_eq!(Reading::keys(false).count(), 14);
    for keeper in [true, false] {
        let keys = Reading::keys(keeper).collect::<Vec<_>>();
        assert_eq!(keys.contains(&SkillKey::GkPassing), keeper);
        assert_eq!(keys.contains(&SkillKey::Passing), !keeper);
        assert!(!keys.contains(&SkillKey::MatchReadiness));
    }
}
