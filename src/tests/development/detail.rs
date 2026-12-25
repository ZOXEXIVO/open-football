//! Intervals end on the first morning after the match. The ledger reports
//! families, so no individual skill is credited to a guessed source.
use super::season::Season;
use super::{NaiveDate, Player, Run, SimulatorData, SkillKey, Skills, Table};
use simulator_core::PlayerPositionType;
use simulator_core::club::player::development::{
    DevelopmentGroup, GrowthLedger, GrowthSource, MatchFootball, PositionalSkillCeilings,
    SessionWork,
};
use simulator_core::club::player::maturation::MaturationGroup;
use simulator_core::club::player::training::observation::{
    GrowthObservation, TrainingDelivery, TrainingObservation, TrainingObserver,
    TrainingOpportunity, TrainingPlace,
};
use simulator_core::utils::DateUtils;
use std::collections::{HashMap, HashSet};
use std::env::var;
use std::io::Write;
use std::mem::take;
use std::sync::{Arc, Mutex};

/// Aggregate only observed work. A point-in-time limit is not evidence
/// that the same limit blocked a later drill.
#[derive(Clone, Copy, Default)]
struct Evidence {
    worked: u32,
    blocked: u32,
    at_target: u32,
    at_pa: u32,
    paced: u32,
    proposed: f32,
    gained: f32,
    low: f32,
    high: f32,
    last_target: f32,
    remaining: u8,
}

impl Evidence {
    fn add(&mut self, other: Self) {
        if other.worked == 0 {
            return;
        }
        if self.worked == 0 || other.low < self.low {
            self.low = other.low;
        }
        self.high = self.high.max(other.high);
        self.worked += other.worked;
        self.blocked += other.blocked;
        self.at_target += other.at_target;
        self.at_pa += other.at_pa;
        self.paced += other.paced;
        self.proposed += other.proposed;
        self.gained += other.gained;
        self.last_target = other.last_target;
        self.remaining = other.remaining;
    }

    fn write(self, out: &mut Table) {
        if self.worked == 0 {
            write!(out, ",-").unwrap();
        } else {
            write!(
                out,
                ",{}:{}:{}:{}:{}:{}:{}:{}:{}:{}:{}",
                self.worked,
                self.blocked,
                self.at_target,
                self.at_pa,
                self.proposed,
                self.gained,
                self.low,
                self.high,
                self.last_target,
                self.remaining,
                self.paced
            )
            .unwrap();
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Allocation {
    retained: f32,
    given: f32,
    received: f32,
    individual: f32,
}

impl Allocation {
    fn add(&mut self, other: Self) {
        self.retained += other.retained;
        self.given += other.given;
        self.received += other.received;
        self.individual += other.individual;
    }

    fn delivered(key: SkillKey, reps: f32, delivery: &TrainingDelivery<'_>) -> Self {
        let fraction = |parts: &[(SkillKey, f32)]| {
            parts
                .iter()
                .find(|(k, _)| *k == key)
                .map_or(0., |(_, f)| reps * f)
        };
        let (change, individual) = match delivery {
            TrainingDelivery::Academy(_, ordinary) => (reps - ordinary.reps(key), 0.),
            TrainingDelivery::Squad { attribution, .. } => (
                fraction(&attribution.redirected),
                fraction(&attribution.individual),
            ),
        };
        Self {
            retained: (reps - individual - change.max(0.)).max(0.),
            given: (-change).max(0.),
            received: change.max(0.),
            individual,
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Exposure {
    allocation: Allocation,
    sessions: Evidence,
    matches: Evidence,
    priced: u32,
}

impl Exposure {
    fn observe(&mut self, key: SkillKey, event: &GrowthObservation<'_>) {
        let i = key.idx();
        let evidence = if let Some(prices) = event.prices {
            self.priced += u32::from(prices[i] > 0.);
            &mut self.matches
        } else {
            &mut self.sessions
        };
        if event.work.is_some_and(|w| w[i] > 0.) {
            let limit = event.limits.unwrap().get(key);
            let value = event.before[i];
            evidence.add(Evidence {
                worked: 1,
                blocked: u32::from(value >= limit),
                at_target: u32::from(value >= event.targets[i]),
                at_pa: u32::from(event.over || event.clipped || event.excluded & (1 << i) != 0),
                paced: u32::from(
                    event.proposed[i] > event.prior_high[i]
                        && event.groups[DevelopmentGroup::of(key).unwrap() as usize].paced(),
                ),
                proposed: event.proposed[i] - value,
                gained: event.settled[i] - value,
                low: limit,
                high: limit,
                last_target: event.targets[i],
                remaining: event.remaining,
            });
        }
    }
}

type Observations = [Exposure; SkillKey::ALL.len()];

struct Delivery {
    day: Option<NaiveDate>,
    team: Option<u32>,
    planned_match: Option<bool>,
    sessions: u32,
    specialists: u32,
    quality: f32,
    reps: Skills,
    observations: Observations,
    academy_minutes: f32,
}

impl Default for Delivery {
    fn default() -> Self {
        Self {
            day: None,
            team: None,
            planned_match: None,
            sessions: 0,
            specialists: 0,
            quality: 0.,
            reps: [0.; SkillKey::ALL.len()],
            observations: [Exposure::default(); SkillKey::ALL.len()],
            academy_minutes: 0.,
        }
    }
}

/// Optional per-event trace. Keep the much larger per-skill data off
/// the annual path, and never reconstruct events from interval totals.
struct Trace {
    ids: HashSet<u32>,
    output: Mutex<Table>,
}

impl Trace {
    fn new(run: &Run) -> Option<Self> {
        let selection = var("SKILL_TRACE").ok()?;
        let ids = selection
            .split(',')
            .map(|s| s.trim().parse().expect("SKILL_TRACE player IDs"))
            .collect();
        let output = Mutex::new(run.table("events.txt",
            "date id source opening primary played fraction over clipped group initial before usable pace requested charged after [key,start,work,limit,target,proposal,end,raw,display,restored,new_high,cost,reasons]"));
        Some(Self { ids, output })
    }

    fn observe(&self, p: &Player, event: &GrowthObservation<'_>) {
        if !self.ids.contains(&p.id) {
            return;
        }
        let mut out = self.output.lock().unwrap();
        let played = event
            .played
            .map_or_else(|| "-".into(), |pos| format!("{pos:?}"));
        for group in DevelopmentGroup::ALL {
            let g = event.groups[group as usize];
            let pace = g.pace.map_or_else(|| "?".into(), |v| v.to_string());
            write!(
                out,
                "{} {} {:?} {:?} {:?} {played} {} {} {} {group:?} {} {} {} {pace} {} {} {}",
                event.date,
                p.id,
                event.source,
                event.opening_position,
                p.position(),
                event.position_fraction,
                event.over,
                event.clipped,
                g.initial,
                g.before,
                g.usable,
                g.requested,
                g.charged,
                g.after
            )
            .unwrap();
            for key in SkillKey::ALL {
                if DevelopmentGroup::of(key) == Some(group) {
                    Self::skill(&mut out, event, key);
                }
            }
            writeln!(out).unwrap();
        }
        // The global observer outlives the simulation.
        out.flush().unwrap();
    }

    fn skill(out: &mut Table, e: &GrowthObservation<'_>, k: SkillKey) {
        let i = k.idx();
        let start = e.before[i];
        let end = e.settled[i];
        let earned = (end - e.prior_high[i]).max(0.);
        let restored = (end.min(e.prior_high[i]) - start).max(0.);
        let work = e.work.map_or_else(|| "?".into(), |w| w[i].to_string());
        let limit = e
            .limits
            .filter(|_| e.work.is_some_and(|w| w[i] > 0.))
            .map_or_else(|| "?".into(), |l| l.get(k).to_string());
        let reasons = Self::reasons(e, k);
        write!(
            out,
            " {k:?},{start},{work},{limit},{},{},{end},{},{},{restored},{earned},{},{reasons}",
            e.targets[i],
            e.proposed[i],
            end - start,
            end.floor() - start.floor(),
            e.cost[i]
        )
        .unwrap();
    }

    fn reasons(e: &GrowthObservation<'_>, k: SkillKey) -> String {
        let i = k.idx();
        let start = e.before[i];
        if start <= 0. {
            return "absent".into();
        }
        if e.work.is_some_and(|w| w[i] <= 0.) {
            return "no-work".into();
        }
        let end = e.settled[i];
        let g = e.groups[DevelopmentGroup::of(k).unwrap() as usize];
        let high = e.proposed[i] > e.prior_high[i];
        let mut flags = Vec::new();
        if e.limits.is_some_and(|l| start >= l.get(k)) {
            flags.push("limit");
        }
        if start >= e.targets[i] && e.work.is_some() {
            flags.push("target");
        }
        if high && g.paced() {
            flags.push("pace");
        }
        if high && (g.requested > g.before || (g.initial > 0. && g.before == 0.)) {
            flags.push("group");
        }
        if high && e.position_fraction < 1. {
            flags.push("position");
        }
        if e.over || e.clipped || e.excluded & (1 << i) != 0 {
            flags.push("pa");
        }
        if e.below_precision & (1 << i) != 0 {
            flags.push("precision");
        }
        if end < start {
            flags.push("loss");
        }
        if end > start && start < e.prior_high[i] {
            flags.push("restored");
        }
        if end > e.prior_high[i] {
            flags.push("new");
        }
        if end != start && end.floor() == start.floor() {
            flags.push("sub-rating");
        }
        if flags.is_empty() {
            "-".into()
        } else {
            flags.join("+")
        }
    }
}

#[derive(Default)]
struct Practice {
    rows: Mutex<HashMap<u32, Delivery>>,
    trace: Option<Trace>,
}

impl TrainingObserver for Practice {
    fn trace_changes(&self, id: u32) -> bool {
        self.trace.as_ref().is_some_and(|t| t.ids.contains(&id))
    }

    fn growth(&self, p: &Player, event: GrowthObservation<'_>) {
        if let Some(trace) = &self.trace {
            trace.observe(p, &event);
        }
        if event.work.is_none() {
            return;
        }
        let mut rows = self.rows.lock().unwrap();
        let d = rows.entry(p.id).or_default();
        for key in SkillKey::ALL {
            if key != SkillKey::MatchReadiness && event.before[key.idx()] > 0. {
                d.observations[key.idx()].observe(key, &event);
            }
        }
    }

    fn planned(&self, p: &Player, item: TrainingOpportunity<'_>) {
        self.rows
            .lock()
            .unwrap()
            .entry(p.id)
            .or_default()
            .planned_match = Some(item.day.match_day);
    }
    fn academy_games(&self, p: &Player, _: TrainingPlace, game: &MatchFootball) {
        self.rows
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
        let (place, specialist) = match &delivery {
            TrainingDelivery::Academy(place, _) => (*place, false),
            TrainingDelivery::Squad {
                attribution,
                specialist_delivered,
            } => (attribution.place, *specialist_delivered == Some(true)),
        };
        let mut rows = self.rows.lock().unwrap();
        let d = rows.entry(p.id).or_default();
        d.day = Some(date);
        d.team = place.team;
        d.sessions += 1;
        d.specialists += u32::from(specialist);
        d.quality += work.quality();
        for k in SkillKey::ALL {
            d.reps[k.idx()] += work.reps(k);
            d.observations[k.idx()]
                .allocation
                .add(Allocation::delivered(k, work.reps(k), &delivery));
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
    observations: Observations,
}

impl Reading {
    fn of(p: &Player, date: NaiveDate) -> Self {
        let age = DateUtils::age_in_years(p.birth_date, date);
        Self {
            age: DateUtils::age(p.birth_date, date),
            date,
            pos: p.position(),
            values: Season::values(p),
            ledger: p.development.ledger,
            training: PositionalSkillCeilings::for_training(p, age),
            limit: PositionalSkillCeilings::for_player(p, age),
            target: p.development.targets(p),
            reps: [0.; SkillKey::ALL.len()],
            observations: [Exposure::default(); SkillKey::ALL.len()],
        }
    }

    fn keys(family: MaturationGroup) -> impl Iterator<Item = SkillKey> {
        SkillKey::ALL.into_iter().filter(move |k| {
            *k != SkillKey::MatchReadiness
                && PositionalSkillCeilings::maturation_group(k.idx()) == family
        })
    }

    fn add(&mut self, work: &Delivery) {
        for (total, day) in self.observations.iter_mut().zip(&work.observations) {
            total.sessions.add(day.sessions);
            total.allocation.add(day.allocation);
            total.matches.add(day.matches);
            total.priced += day.priced;
        }
        for (total, reps) in self.reps.iter_mut().zip(work.reps) {
            *total += reps;
        }
    }

    fn report(&self, out: &mut Table, kind: &str, p: &Player, end: NaiveDate) {
        let primary = if self.pos.is_goalkeeper() {
            MaturationGroup::Goalkeeping
        } else {
            MaturationGroup::Technical
        };
        for family in [
            primary,
            MaturationGroup::Mental,
            MaturationGroup::Physical,
            MaturationGroup::Explosive,
        ] {
            self.report_family(out, kind, p, end, family);
        }
    }

    fn report_family(
        &self,
        out: &mut Table,
        kind: &str,
        p: &Player,
        end: NaiveDate,
        family: MaturationGroup,
    ) {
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
            write!(out, " ? ? ? ? ? ? ? ?").unwrap();
        }
        let mut changes = Changes::default();
        for k in Self::keys(family) {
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
                let observation = self.observations[i];
                write!(out, ",{}", observation.priced).unwrap();
                observation.sessions.write(out);
                observation.matches.write(out);
                let a = observation.allocation;
                write!(
                    out,
                    ",{},{},{},{}",
                    a.retained, a.given, a.received, a.individual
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
        let practice = Arc::new(Practice {
            trace: Trace::new(run),
            ..Default::default()
        });
        assert!(TrainingObservation::install(practice.clone()));
        Self {
            practice,
            periods: run.table(
                "intervals.txt",
                "kind start end id age position generated pa family minutes fit sessions matches \
                 maturation ageing layoff mentoring [key,raw0,raw1,floor0,floor1,reps,practice,limit,target,priced,session_work,match_work,retained,given,received,individual] \
                 count flat visible net",
            ),
            training: run.table(
                "practice.txt",
                "tick date id team sessions quality_sum academy_minutes planned_match \
                 team_played appeared_for specialist_sessions",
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
        let daily = take(&mut *self.practice.rows.lock().unwrap());
        for (id, d) in daily {
            for rows in [&mut self.annual, &mut self.previous, &mut self.before] {
                if let Some(r) = rows.get_mut(&id) {
                    r.add(&d);
                }
            }
            if d.sessions == 0 && d.academy_minutes == 0. {
                continue;
            }
            let played = d.team.map(|team| self.fixtures.contains(&team));
            let appearance = self.today.get(&id).map(|t| t.0);
            writeln!(
                self.training,
                "{date} {:?} {id} {:?} {} {} {} {:?} {played:?} {appearance:?} {}",
                d.day,
                d.team,
                d.sessions,
                d.quality,
                d.academy_minutes,
                d.planned_match,
                d.specialists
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
fn transferred_work_is_counted_even_if_the_recipient_is_capped() {
    use SkillKey::{Crossing, LongThrows};
    use simulator_core::TrainingType;
    use simulator_core::club::player::training::observation::SessionAttribution;
    let attribution = SessionAttribution {
        place: TrainingPlace::default(),
        session: TrainingType::Crossing,
        coach: 1,
        coach_quality: 1.,
        individual: vec![(Crossing, 2. / 6.)],
        redirected: vec![(Crossing, -1. / 6.), (LongThrows, 1.)],
    };
    let delivery = TrainingDelivery::Squad {
        attribution: &attribution,
        specialist_delivered: None,
    };
    let donor = Allocation::delivered(Crossing, 0.06, &delivery);
    let receiver = Allocation::delivered(LongThrows, 0.01, &delivery);
    assert!((donor.retained - 0.04).abs() < 1e-7);
    assert!((donor.individual - 0.02).abs() < 1e-7);
    assert!((donor.given - receiver.received).abs() < 1e-7);
    assert_eq!(receiver.retained + receiver.individual, 0.);
    let mut total = Exposure::default();
    total.allocation.add(receiver);
    total.sessions.add(Evidence {
        worked: 1,
        blocked: 1,
        ..Default::default()
    });
    assert_eq!(total.allocation.received, 0.01);
    assert_eq!(total.sessions.gained, 0.);
    assert_eq!(total.matches.worked, 0);
    let mut work = SessionWork::default();
    work.practise(Crossing, 0.05);
    let academy = TrainingDelivery::Academy(TrainingPlace::default(), &work);
    let given = Allocation::delivered(Crossing, 0.04, &academy);
    assert!((given.given - receiver.received).abs() < 1e-7);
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
    assert_eq!(Reading::keys(MaturationGroup::Goalkeeping).count(), 13);
    assert_eq!(Reading::keys(MaturationGroup::Technical).count(), 14);
    assert_eq!(Reading::keys(MaturationGroup::Mental).count(), 14);
    assert_eq!(Reading::keys(MaturationGroup::Physical).count(), 2);
    assert_eq!(Reading::keys(MaturationGroup::Explosive).count(), 6);
    for keeper in [true, false] {
        let family = if keeper {
            MaturationGroup::Goalkeeping
        } else {
            MaturationGroup::Technical
        };
        let keys = Reading::keys(family).collect::<Vec<_>>();
        assert_eq!(keys.contains(&SkillKey::GkPassing), keeper);
        assert_eq!(keys.contains(&SkillKey::Passing), !keeper);
        assert!(!keys.contains(&SkillKey::MatchReadiness));
    }
}

#[test]
fn observed_limits_can_overlap_and_a_recovery_is_not_a_new_high() {
    use simulator_core::club::player::development::GroupChange;
    let key = SkillKey::Decisions;
    let i = key.idx();
    let before = [6.; SkillKey::ALL.len()];
    let proposed = [6.2; SkillKey::ALL.len()];
    let work = [0.1; SkillKey::ALL.len()];
    let group = DevelopmentGroup::Judgement as usize;
    let mut event = GrowthObservation {
        prices: None,
        source: GrowthSource::Sessions,
        work: Some(&work),
        limits: None,
        targets: [8.; SkillKey::ALL.len()],
        remaining: 5,
        before: &before,
        proposed: &proposed,
        date: NaiveDate::from_ymd_opt(2026, 8, 1).unwrap(),
        opening_position: PlayerPositionType::MidfielderCenter,
        played: None,
        groups: [GroupChange::default(); DevelopmentGroup::COUNT],
        prior_high: before,
        cost: [0.; SkillKey::ALL.len()],
        position_fraction: 1.,
        over: false,
        clipped: false,
        excluded: 0,
        below_precision: 0,
        settled: before,
    };
    event.groups[group] = GroupChange {
        initial: 3.,
        before: 0.1,
        after: 0.05,
        requested: 0.2,
        pace: Some(0.05),
        charged: 0.05,
        usable: 0.1,
    };
    event.settled[i] = 6.05;
    let reasons = Trace::reasons(&event, key);
    assert_eq!(reasons, "pace+group+new+sub-rating");
    event.position_fraction = 0.;
    event.over = true;
    event.settled[i] = 6.;
    assert_eq!(Trace::reasons(&event, key), "pace+group+position+pa");
    event.over = false;
    event.position_fraction = 1.;
    event.prior_high[i] = 6.2;
    event.settled[i] = 6.2;
    event.groups[group].charged = 0.;
    assert_eq!(Trace::reasons(&event, key), "restored+sub-rating");
    assert_eq!(event.cost[i], 0.);
    event.settled[i] = 5.9;
    event.work = None;
    assert_eq!(Trace::reasons(&event, key), "loss");
    event.settled[i] = 6.;
    event.below_precision = 1 << i;
    assert_eq!(Trace::reasons(&event, key), "precision");
}
