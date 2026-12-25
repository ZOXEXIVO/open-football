//! A single weekly observation supplies the score and all its skills.
//! Only keep first crossings, the first best week and requested anniversaries.
use super::*;
use serde::{Deserialize, Serialize};
use serde_json::{json, to_vec};
use std::fs::OpenOptions;
use std::io::Write;
use std::sync::Mutex;

type Values = [f32; SKILL_COUNT];

/// Keep the original target with each index so a later fit cannot change
/// either the denominator or the gap used for the ordinary comparison.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub(super) struct Judgement(pub Vec<(usize, f32)>);

impl Judgement {
    fn select(opening: &Values, targets: &Values, prices: &Values) -> Self {
        let count = prices.iter().filter(|&&w| w > 0.).count();
        let mean = prices.iter().sum::<f32>() / count.max(1) as f32;
        Self(
            SkillKey::JUDGEMENT
                .into_iter()
                .filter_map(|k| {
                    let i = k.idx();
                    let gap = targets[i] - opening[i];
                    (prices[i] > mean
                        && opening[i] > 0.
                        && opening[i] < 9.
                        && gap > 0.
                        && gap <= 1.)
                        .then_some((i, targets[i]))
                })
                .collect(),
        )
    }

    pub(super) fn mean(&self, opening: &Values, actual: &Values) -> Option<f32> {
        (!self.0.is_empty()).then(|| {
            self.0
                .iter()
                .map(|&(i, _)| actual[i] - opening[i])
                .sum::<f32>()
                / self.0.len() as f32
        })
    }
}

struct Snapshot {
    groups: Option<Amounts>,
    pace: Option<Amounts>,
    date: NaiveDate,
    position: PlayerPositionType,
    score: u8,
    minutes: u32,
    skills: Values,
    targets: Values,
    training: Values,
    matches: Values,
}

impl Snapshot {
    /// Quote the allowance on a copy. Reading an anniversary cannot
    /// advance a group's last training day or consume its carry.
    fn allowance(p: &Player, date: NaiveDate) -> Option<Amounts> {
        let a = p.development.allocation.as_ref()?;
        let total: f64 = a.initial.iter().sum();
        let football = p.development.football.share();
        Some(array::from_fn(|i| {
            let mut pace = a.pace[i];
            let share = if total > 0. { a.initial[i] / total } else { 0. };
            pace.allowance(date, share, a.remaining[i], football)
        }))
    }

    fn read(p: &Player, date: NaiveDate, minutes: u32) -> Self {
        let age = DateUtils::age_in_years(p.birth_date, date);
        let position = p.position();
        let targets = p.development.targets(p);
        let training = PositionalSkillCeilings::for_training(p, age);
        let matches = PositionalSkillCeilings::for_player(p, age);
        Self {
            groups: p.development.remaining(),
            pace: Self::allowance(p, date),
            date,
            position,
            minutes,
            targets,
            score: p.skills.calculate_ability_for_position(position),
            skills: p.skills_to_array(),
            training: SkillKey::ALL.map(|k| training.get(k)),
            matches: SkillKey::ALL.map(|k| matches.get(k)),
        }
    }

    fn fraction(opening: f32, actual: f32, target: f32) -> Option<f32> {
        (target > opening && opening > 0.)
            .then(|| ((actual - opening) / (target - opening)).clamp(0., 1.))
    }

    fn report(&self, opening: &Self, eligible: &[usize]) -> Value {
        let gain: Values = array::from_fn(|i| self.skills[i] - opening.skills[i]);
        let displayed: Values =
            array::from_fn(|i| self.skills[i].floor() - opening.skills[i].floor());
        let closed = SkillKey::ALL.map(|k| {
            let i = k.idx();
            Self::fraction(opening.skills[i], self.skills[i], opening.targets[i])
        });
        let sum: f32 = eligible.iter().map(|&i| closed[i].unwrap()).sum();
        let half = eligible
            .iter()
            .filter(|&&i| closed[i].unwrap() >= 0.5)
            .count();
        let count = (!eligible.is_empty()).then_some(eligible.len() as f32);
        let mean = |v| count.map(|n| v / n);
        json!({
            "date":self.date,"position":self.position,"minutes":self.minutes,
            "groups":self.groups,"pace":self.pace,"score":self.score,"values":&self.skills[..],"targets":&self.targets[..],
            "training":&self.training[..],"matches":&self.matches[..],
            "gain":&gain[..],"displayed":&displayed[..],"closed":&closed[..],
            "mean":mean(sum),"half":mean(half as f32)
        })
    }
}

pub(super) struct Milestones {
    opening: Snapshot,
    pa: u8,
    pub(super) judgement: Judgement,
    keys: Vec<usize>,
    eligible: Vec<usize>,
    observed: usize,
    next: NaiveDate,
    missing: usize,
    best: Option<Snapshot>,
    crossed: [Option<Snapshot>; 3],
    years: BTreeMap<i32, Snapshot>,
}

impl Milestones {
    pub(super) fn observe(player: &Player, start: NaiveDate) -> Option<Box<Self>> {
        var_os("SKILL_MILESTONES").map(|_| Box::new(Self::new(player, start)))
    }

    fn new(player: &Player, start: NaiveDate) -> Self {
        let opening = Snapshot::read(player, start, 0);
        let position = opening.position;
        let prices = PlayerSkills::ability_weights(position);
        let judgement = Judgement::select(&opening.skills, &opening.targets, prices);
        let mean = prices.iter().sum::<f32>() / prices.iter().filter(|&&w| w > 0.).count() as f32;
        let keys: Vec<_> = SkillKey::ALL
            .into_iter()
            .filter(|&k| {
                let i = k.idx();
                let relevant = match PositionalSkillCeilings::maturation_group(i) {
                    MaturationGroup::Mental => SkillKey::JUDGEMENT.contains(&k),
                    MaturationGroup::Technical => !position.is_goalkeeper(),
                    MaturationGroup::Goalkeeping => position.is_goalkeeper(),
                    _ => i != SK_MATCH_READINESS,
                };
                relevant && opening.skills[i] > 0. && prices[i] > mean
            })
            .map(|k| k.idx())
            .collect();
        let eligible = keys
            .iter()
            .copied()
            .filter(|&i| opening.targets[i] - opening.skills[i] >= 1.)
            .collect();
        let mut next = start;
        while next.weekday() != Weekday::Mon {
            next = next.succ_opt().unwrap();
        }
        Self {
            opening,
            judgement,
            keys,
            eligible,
            pa: player.player_attributes.potential_ability,
            next,
            observed: 0,
            missing: 0,
            best: None,
            crossed: [None, None, None],
            years: BTreeMap::new(),
        }
    }

    pub(super) fn week(&mut self, player: &Player, today: NaiveDate, minutes: u32) {
        assert!(today >= self.next && today.weekday() == Weekday::Mon);
        self.missing += (today - self.next).num_weeks() as usize;
        self.next = today + Duration::weeks(1);
        self.observed += 1;
        let score = player
            .skills
            .calculate_ability_for_position(player.position());
        if self.best.as_ref().is_none_or(|peak| score > peak.score) {
            self.best = Some(Snapshot::read(player, today, minutes));
        }
        for (threshold, mark) in [90, 98, 100].into_iter().zip(&mut self.crossed) {
            if mark.is_none() && u16::from(score) * 100 >= u16::from(self.pa) * threshold {
                *mark = Some(Snapshot::read(player, today, minutes));
            }
        }
    }

    pub(super) fn anniversary(
        &mut self,
        player: &Player,
        today: NaiveDate,
        minutes: u32,
        year: i32,
    ) {
        assert!(
            self.years
                .insert(year, Snapshot::read(player, today, minutes))
                .is_none()
        );
    }

    pub(super) fn write(&self, path: &str, career: &Career) {
        static OUTPUT: Mutex<()> = Mutex::new(());
        let report = |s: &Snapshot| {
            let mut row = s.report(&self.opening, &self.eligible);
            row["judgement_mean"] = json!(self.judgement.mean(&self.opening.skills, &s.skills));
            row
        };
        let x = &self.opening;
        let mut retained = x.targets;
        for (v, initial) in retained.iter_mut().zip(x.skills) {
            *v = v.max(initial);
        }
        let score = |v| SkillBlueprint::score(x.position, v);
        let row = json!({
            "groups":x.groups,"pace":x.pace,"timing":career.player.development.timing.years(),"id":career.player.id, "pa":self.pa, "path":path, "role":format!("{:?}",career.role),
            "position":x.position, "start":x.date, "opening":&x.skills[..],"targets":&x.targets[..],
            "raw":score(&x.skills), "target_score":score(&x.targets), "retained":score(&retained),
            "judgement":self.judgement, "keys":self.keys, "eligible":self.eligible, "weeks":self.observed, "missing":self.missing,
            "at90":self.crossed[0].as_ref().map(report),"at98":self.crossed[1].as_ref().map(report),
            "at_pa":self.crossed[2].as_ref().map(report),"peak":self.best.as_ref().map(report),
            "years":self.years.iter().map(|(year,s)| (*year,report(s))).collect::<BTreeMap<_,_>>(),
            "official":career.official_minutes,"work":&career.repetitions[..],
        });
        let mut bytes = to_vec(&row).unwrap();
        bytes.push(b'\n');
        let _lock = OUTPUT.lock().unwrap();
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(var_os("SKILL_MILESTONES").unwrap())
            .unwrap();
        file.write_all(&bytes).unwrap();
    }
}

#[test]
fn an_unmeasured_balance_is_unknown_and_keeps_raw_movement() {
    let _seed = RandomEngine::hold_seed_for_test(17);
    let date = Cohort::start();
    let mut p = Prospect::academy(818, PlayerPositionType::Striker, 150, 80, 20.);
    p.development.allocation = None;
    let opening = Snapshot::read(&p, date, 0);
    p.skills.mental.decisions += 0.2;
    let later = Snapshot::read(&p, date + Duration::weeks(2), 0);
    let row = later.report(&opening, &[]);
    assert!(row["groups"].is_null() && row["pace"].is_null());
    assert!((row["gain"][SkillKey::Decisions.idx()].as_f64().unwrap() - 0.2).abs() < 0.0001);
    p.draw_blueprint(date);
    let before = p.development.allocation.clone();
    assert!(Snapshot::allowance(&p, date + Duration::weeks(8)).is_some());
    assert_eq!(p.development.allocation, before);
}

#[test]
fn narrow_gaps_use_strict_prices_and_the_original_target() {
    let [a, b, c, d, e, f, g, h] = SkillKey::JUDGEMENT.map(|k| k.idx());
    let mut prices = [0.; SKILL_COUNT];
    let mut opening = [6.; SKILL_COUNT];
    let mut targets = [7.; SKILL_COUNT];
    for i in [a, b, c, d, e, f, g, h] {
        prices[i] = 3.;
    }
    prices[a] = 2.;
    for price in &mut prices[..7] {
        *price = 1.;
    }
    targets[b] = 6.;
    opening[c] = 9.;
    targets[c] = 10.;
    opening[d] = 0.;
    targets[d] = 1.;
    targets[e] = 7.01;
    targets[f] = 5.;
    let fixed = Judgement::select(&opening, &targets, &prices);
    assert_eq!(fixed.0, [(g, 7.), (h, 7.)]);
    targets[g] = 10.;
    assert_ne!(Judgement::select(&opening, &targets, &prices), fixed);
    let mut end = opening;
    end[g] += 0.1;
    end[h] += 0.5;
    assert!((fixed.mean(&opening, &end).unwrap() - 0.3).abs() < 1e-6);
    assert_eq!(Judgement::default().mean(&opening, &end), None);
}

#[test]
fn gap_closed_is_individual_and_retains_flat_and_declining_skills() {
    assert_eq!(Snapshot::fraction(8., 11., 12.), Some(0.75));
    assert_eq!(Snapshot::fraction(8., 8., 8.), None);
    assert_eq!(Snapshot::fraction(8., 8., 12.), Some(0.));
    assert_eq!(Snapshot::fraction(10., 7., 12.), Some(0.));
    assert_eq!(Snapshot::fraction(0., 7., 12.), None);
    assert_eq!(Snapshot::fraction(8., 13., 12.), Some(1.));
}

#[test]
fn a_jump_crosses_two_milestones_together_and_a_tie_keeps_the_first_week() {
    let _seed = RandomEngine::hold_seed_for_test(17);
    let date = Cohort::start();
    let mut p = Prospect::academy(818, PlayerPositionType::Striker, 150, 80, 20.);
    p.draw_blueprint(date);
    let mut m = Milestones::new(&p, date);
    let eligible = m.eligible.clone();
    let first = m.next;
    m.week(&p, first, 0);
    assert!(m.crossed.iter().all(Option::is_none));
    p.skills = PlayerSkills::flat_for_ability(148);
    let second = first + Duration::weeks(2);
    m.week(&p, second, 90);
    m.week(&p, second + Duration::weeks(1), 180);
    assert_eq!(m.best.as_ref().unwrap().date, second);
    assert_eq!(m.missing, 1);
    for mark in &m.crossed[..2] {
        assert_eq!(mark.as_ref().unwrap().date, second);
    }
    assert!(m.crossed[2].is_none());
    p.positions.positions[0].position = PlayerPositionType::DefenderCenter;
    p.skills.physical.pace = 1.;
    let later = Snapshot::read(&p, second + Duration::weeks(2), 270);
    assert_ne!(later.position, m.opening.position);
    assert_ne!(later.targets, m.opening.targets);
    assert_eq!(m.eligible, eligible);
    let row = later.report(&m.opening, &[]);
    assert!(row["mean"].is_null() && row["half"].is_null());
    assert!(row["gain"][SkillKey::Pace.idx()].as_f64().unwrap() < 0.);
}
