//! Freeze the profile, then run the ordinary calendar. Unlike prescribed
//! repetitions this includes what the squad actually gives each player.
mod keepers;

use super::milestones::Judgement;
use super::*;
use crate::club::player::development::{SessionWork, SkillCategory};
use rayon::prelude::*;
use serde::Deserialize;
use serde_json::from_str;
use std::collections::HashSet;
use std::env::current_exe;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::Read;

#[derive(Deserialize)]
struct Profile {
    country: u32,
    seed: u64,
    start: NaiveDate,
    birth: NaiveDate,
    id: u32,
    position: PlayerPositionType,
    positions: Vec<(PlayerPositionType, u8)>,
    character: PersonAttributes,
    skills: PlayerSkills,
    bank: [f32; MaturationGroup::COUNT],
    timing: f32,
    score: u8,
    stored: u8,
    potential: u8,
}

#[test]
fn the_revised_winger_reserves_his_own_unfocused_profile_once() {
    let input: Profile = from_str(include_str!("raipan.json")).unwrap();
    let mut p = input.build();
    let start = p.skills_to_array();
    assert_eq!((input.score, input.potential), (90, 123));
    for (key, value) in [
        (SkillKey::OffTheBall, 6.572),
        (SkillKey::Decisions, 8.033),
        (SkillKey::Dribbling, 9.860),
    ] {
        assert!((start[key.idx()] - value).abs() < 0.001);
    }
    p.player_attributes.current_ability = 1;
    p.draw_blueprint(input.start);
    let initial = p.development.remaining().unwrap();
    for (amount, expected) in initial
        .into_iter()
        .zip([18.229, 0., 6.584, 3.726, 2.292, 2.307])
    {
        assert!((amount - expected).abs() < 0.001, "{initial:?}");
    }
    assert_eq!(p.skills_to_array(), start);
    assert_eq!(p.player_attributes.current_ability, 1);
    let mut stale = input.build();
    stale.player_attributes.current_ability = 200;
    stale.draw_blueprint(input.start);
    assert_eq!(stale.development.remaining(), Some(initial));
}

impl Profile {
    fn build(&self) -> Player {
        let age = u32::from(DateUtils::age(self.birth, self.start));
        let mut p = Prospect::build(
            self.id,
            self.position,
            self.start,
            age,
            self.potential,
            self.score,
            12.,
        );
        p.generated = false;
        p.birth_date = self.birth;
        p.attributes = self.character;
        p.skills = self.skills;
        p.positions.positions = self
            .positions
            .iter()
            .map(|&(position, level)| PlayerPosition { position, level })
            .collect();
        p.player_attributes.current_ability = self.stored;
        p.development.timing = MaturationTiming::new(self.timing);
        for (f, v) in MaturationGroup::ALL.into_iter().zip(self.bank) {
            p.development.football.set(f, v);
        }
        assert_eq!(p.position(), self.position);
        assert_eq!(
            p.skills.calculate_ability_for_position(p.position()),
            self.score
        );
        assert_eq!(p.development.timing.years(), self.timing);
        assert_eq!(
            MaturationGroup::ALL.map(|f| p.development.football.of(f)),
            self.bank
        );
        assert!(!p.development.blueprint.is_drawn());
        p
    }

    fn careers(&self, frozen: Option<&Judgement>) -> Vec<Reading> {
        let p = self.build();
        let readings: Vec<_> = [Role::Starter, Role::Substitute, Role::Unused]
            .into_iter()
            .flat_map(|role| {
                RandomEngine::with_country_stream(u64::from(self.id), || {
                    Reading::follow(p.clone(), role, self.start, frozen)
                })
            })
            .collect();
        Panel::check(self.id, &readings);
        readings
    }
}

type Values = [f32; SKILL_COUNT];

struct Reading {
    id: u32,
    pos: PlayerPositionType,
    role: Role,
    year: i32,
    age: u8,
    gap: u8,
    minutes: u32,
    official: u32,
    start: Values,
    end: Values,
    work: Values,
    narrow: usize,
    mean: Option<f32>,
}

impl Reading {
    fn follow(p: Player, role: Role, start: NaiveDate, frozen: Option<&Judgement>) -> Vec<Self> {
        let pos = p.position();
        let initial = p.skills_to_array();
        let pa = p.player_attributes.potential_ability;
        let gap = pa.saturating_sub(p.skills.calculate_ability_for_position(pos));
        let age = DateUtils::age(p.birth_date, start);
        let mut c = Career::new(p, Club::AVERAGE, role, start);
        c.milestones = Milestones::observe(&c.player, start);
        if let Some(sample) = frozen {
            c.milestones
                .as_mut()
                .expect("SKILL_JUDGEMENT requires SKILL_MILESTONES")
                .judgement = sample.clone();
        }
        assert_eq!(c.player.skills_to_array(), initial);
        c.fitting_opposition = true;
        c.rating = 7.;
        let mut rows = Vec::new();
        for year in [1, 4] {
            c = c.run_until(start.with_year(start.year() + year).unwrap());
            if let Some(milestones) = &mut c.milestones {
                milestones.anniversary(&c.player, c.date, c.development_minutes, year);
            }
            let end = c.player.skills_to_array();
            assert!(end.iter().all(|v| (0.0..=20.).contains(v)));
            assert!(c.player.skills.calculate_ability_for_position(pos) <= pa);
            rows.push(Self {
                id: c.player.id,
                pos,
                role,
                year,
                age,
                gap,
                minutes: c.development_minutes,
                official: c.official_minutes,
                start: initial,
                end,
                work: c.repetitions,
                narrow: c.milestones.as_ref().map_or(0, |m| m.judgement.0.len()),
                mean: c
                    .milestones
                    .as_ref()
                    .and_then(|m| m.judgement.mean(&initial, &end)),
            });
        }
        if let Some(milestones) = &c.milestones {
            milestones.write("ordinary", &c);
        }
        rows
    }

    fn gain(&self, key: SkillKey) -> f32 {
        self.end[key.idx()] - self.start[key.idx()]
    }

    fn groups(&self) -> [SkillCategory; 3] {
        use SkillCategory::*;
        [
            if self.pos.is_goalkeeper() {
                Goalkeeping
            } else {
                Technical
            },
            Mental,
            Physical,
        ]
    }

    fn compare(&self, group: SkillCategory) -> Pair {
        let mut pair = Pair::default();
        for key in SkillKey::ALL {
            let i = key.idx();
            if i == SK_MATCH_READINESS
                || SkillCategory::of(i) != group
                || (group == SkillCategory::Mental && !SkillKey::JUDGEMENT.contains(&key))
            {
                continue;
            }
            let v = self.start[i];
            if v > 0. && v < 6. {
                pair.weak += 1;
                pair.worked += usize::from(self.work[i] > 0.);
                pair.unpriced += usize::from(PlayerSkills::ability_weights(self.pos)[i] == 0.);
                pair.improved += usize::from(self.gain(key) + f32::EPSILON * v >= 0.1);
                pair.stalled += usize::from(self.end[i] == v);
                pair.visible += usize::from(self.end[i].floor() > v.floor());
                pair.low += self.gain(key);
            } else if (14.0..17.).contains(&v) {
                pair.strong += 1;
                pair.high += self.gain(key);
            }
        }
        pair.low /= pair.weak.max(1) as f32;
        pair.high /= pair.strong.max(1) as f32;
        pair
    }
}

#[derive(Default)]
struct Pair {
    weak: usize,
    worked: usize,
    unpriced: usize,
    improved: usize,
    stalled: usize,
    visible: usize,
    strong: usize,
    low: f32,
    high: f32,
}

impl Pair {
    fn difference(&self) -> Option<f32> {
        (self.weak > 0 && self.strong > 0).then_some(self.low - self.high)
    }
}
#[derive(Deserialize)]
struct Reference {
    id: u32,
    role: String,
    judgement: Judgement,
}

struct Panel;
impl Panel {
    fn check(id: u32, readings: &[Reading]) {
        for role in [Role::Starter, Role::Substitute, Role::Unused] {
            for year in [1, 4] {
                let count = readings
                    .iter()
                    .filter(|r| r.id == id && r.role == role && r.year == year)
                    .count();
                assert_eq!(
                    count, 1,
                    "missing or duplicate reading {id} {role:?} year {year}"
                );
            }
        }
    }

    fn median(mut values: Vec<f32>) -> Option<f32> {
        values.sort_by(f32::total_cmp);
        let n = values.len();
        (n > 0).then(|| (values[(n - 1) / 2] + values[n / 2]) * 0.5)
    }

    fn print(readings: &[Reading], country: u32) {
        use SkillCategory::*;
        println!(
            "# recorded squad players. balance country id position age gap role year official development group weak worked unpriced improved stalled visible strong mean_weak mean_strong difference"
        );
        println!(
            "# wing country id position role year marking dribbling marking_gain dribbling_gain"
        );
        for r in readings {
            let pos = r.pos;
            if let Some(mean) = r.mean {
                println!(
                    "judgement {country} {} {pos:?} {:?} {} {} {mean}",
                    r.id, r.role, r.year, r.narrow
                );
            }
            for g in r.groups() {
                let p = r.compare(g);
                let delta = p
                    .difference()
                    .map_or_else(|| "-".to_string(), |d| d.to_string());
                println!(
                    "balance {country} {} {pos:?} {} {} {:?} {} {} {} {g:?} {} {} {} {} {} {} {} {} {} {delta}",
                    r.id,
                    r.age,
                    r.gap,
                    r.role,
                    r.year,
                    r.official,
                    r.minutes,
                    p.weak,
                    p.worked,
                    p.unpriced,
                    p.improved,
                    p.stalled,
                    p.visible,
                    p.strong,
                    p.low,
                    p.high
                );
            }
            use SkillKey::*;
            if (0.0..6.).contains(&r.start[Marking.idx()])
                && r.start[Marking.idx()] > 0.
                && (14.0..17.).contains(&r.start[Dribbling.idx()])
                && !pos.is_goalkeeper()
            {
                println!(
                    "wing {country} {} {pos:?} {:?} {} {} {} {} {}",
                    r.id,
                    r.role,
                    r.year,
                    r.start[Marking.idx()],
                    r.start[Dribbling.idx()],
                    r.gain(Marking),
                    r.gain(Dribbling)
                );
            }
        }
        for y in [1, 4] {
            for role in [Role::Starter, Role::Substitute, Role::Unused] {
                for keeper in [false, true] {
                    let sample = readings.iter().filter(|r| {
                        r.year == y && r.role == role && r.pos.is_goalkeeper() == keeper
                    });
                    let n: usize = sample.clone().map(|r| r.narrow).sum();
                    let values: Vec<_> = sample.filter_map(|r| r.mean).collect();
                    println!(
                        "narrow {country} {role:?} {y} keeper={keeper} players={} skills={n} median={:?}",
                        values.len(),
                        Self::median(values)
                    );
                }
                for g in [Technical, Mental, Physical, Goalkeeping] {
                    let delta: Vec<_> = readings
                        .iter()
                        .filter(|r| r.year == y && r.role == role && r.groups().contains(&g))
                        .filter_map(|r| r.compare(g).difference())
                        .collect();
                    let n = delta.len();
                    let ahead = delta.iter().filter(|d| **d > 0.).count();
                    let median = Self::median(delta);
                    println!("summary {country} {role:?} {y} {g:?} {n} {ahead} {median:?}");
                }
            }
        }
    }

    fn measured(players: &[Profile]) -> Vec<Reading> {
        let frozen = var_os("SKILL_JUDGEMENT").map(|path| {
            let mut reference = BTreeMap::new();
            for line in BufReader::new(File::open(path).unwrap()).lines() {
                let r: Reference = from_str(&line.unwrap()).unwrap();
                if r.role == "Starter" {
                    assert!(reference.insert(r.id, r.judgement).is_none());
                }
            }
            assert_eq!(reference.len(), players.len(), "reference panel size");
            reference
        });
        players
            .par_iter()
            .flat_map_iter(|p| p.careers(frozen.as_ref().map(|m| &m[&p.id])))
            .collect()
    }
}

#[test]
#[ignore = "four years of scheduled work on each frozen country panel"]
fn ordinary_balance_table() {
    let profiles = Panel::openings();
    let first = &profiles[0];
    let _seed = RandomEngine::hold_seed_for_test(first.seed);
    let readings = Panel::measured(&profiles);
    assert_eq!(readings.len(), profiles.len() * 6);
    Panel::print(&readings, first.country);
}

impl Panel {
    fn openings() -> Vec<Profile> {
        let path = var_os("SKILL_OPENINGS").expect("path to openings.jsonl");
        let profiles: Vec<Profile> = BufReader::new(File::open(path).unwrap())
            .lines()
            .map(|s| from_str(&s.unwrap()).unwrap())
            .collect();
        let first = profiles.first().unwrap();
        let mut ids = HashSet::new();
        for p in &profiles {
            assert_eq!(
                (p.country, p.seed, p.start),
                (first.country, first.seed, first.start)
            );
            assert!(ids.insert(p.id));
        }
        let mut bytes = Vec::new();
        File::open(current_exe().unwrap())
            .unwrap()
            .read_to_end(&mut bytes)
            .unwrap();
        let mut h = DefaultHasher::new();
        bytes.hash(&mut h);
        println!(
            "build={:016x} country={} seed={} profiles={} start={}",
            h.finish(),
            first.country,
            first.seed,
            profiles.len(),
            first.start
        );
        profiles
    }
}

struct Fixtures;
impl Fixtures {
    fn start() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 8, 1).unwrap()
    }

    fn example(id: u32) -> Player {
        include_str!("balance.jsonl")
            .lines()
            .map(|s| from_str::<Profile>(s).unwrap())
            .find(|p| p.id == id)
            .unwrap()
            .build()
    }

    fn typical(pos: PlayerPositionType) -> Player {
        let mut p = Prospect::build(103, pos, Self::start(), 18, 150, 90, 12.);
        let mut a = [11.; SKILL_COUNT];
        if pos.is_goalkeeper() {
            a[..SkillKey::Aggression.idx()].fill(0.);
            a[SkillKey::GkPassing.idx()] = 3.;
            a[SkillKey::Positioning.idx()] = 4.;
            a[SkillKey::Strength.idx()] = 5.;
        } else {
            a[SK_GK_AERIAL_REACH..].fill(0.);
            a[SkillKey::LongThrows.idx()] = 3.;
            a[SkillKey::Crossing.idx()] = 15.;
        }
        p.skills.write_from_array(&a);
        p.player_attributes.current_ability = p.skills.calculate_ability_for_position(pos);
        p
    }

    fn winger(dribbling: f32) -> Player {
        let mut p = Self::example(2000487699);
        assert_eq!(
            (
                p.skills.technical.marking,
                p.skills.technical.dribbling,
                p.skills.calculate_ability_for_position(p.position())
            ),
            (3., 14., 81)
        );
        if dribbling != 14. {
            p.skills.technical.dribbling = dribbling;
            p.player_attributes.current_ability =
                p.skills.calculate_ability_for_position(p.position());
        }
        p
    }
}

#[test]
fn any_trainable_skill_can_be_the_missing_part_of_a_drill() {
    for (pos, expected) in [
        (PlayerPositionType::Goalkeeper, 29),
        (PlayerPositionType::DefenderLeft, 30),
    ] {
        let mut p = Fixtures::typical(pos);
        let mut covered = 0;
        for key in SkillKey::ALL {
            let mut values = [12.; SKILL_COUNT];
            values[key.idx()] = 3.;
            p.skills.write_from_array(&values);
            let mut drill = SessionWork::default();
            for other in SkillKey::ALL {
                if key != other {
                    drill.practise(other, 0.01);
                }
            }
            let total = drill.total_reps();
            drill.distribute(&p, None);
            let eligible = match SkillCategory::of(key.idx()) {
                SkillCategory::Technical => !pos.is_goalkeeper(),
                SkillCategory::Goalkeeping => pos.is_goalkeeper(),
                SkillCategory::Mental => SkillKey::JUDGEMENT.contains(&key),
                SkillCategory::Physical => key != SkillKey::MatchReadiness,
            };
            assert_eq!(drill.reps(key) > 0., eligible, "{pos:?} {key:?}");
            assert!((drill.total_reps() - total).abs() < 1e-6);
            covered += usize::from(drill.reps(key) > 0.);
        }
        assert_eq!(covered, expected);
    }
}

#[test]
fn the_fit_keeps_the_players_shape_and_budget() {
    use SkillKey::*;
    let slot = PlayerPositionType::DefenderLeft;
    let mut p = Fixtures::typical(slot);
    p.skills.technical.marking = 5.;
    p.skills.technical.tackling = 2.;
    p.skills.technical.corners = 0.;
    p.skills.mental.aggression = 2.;
    let opening = p.skills_to_array();
    let ca = p.skills.calculate_ability_for_position(slot);
    let held = PositionalSkillCeilings::held_shares(
        &p,
        DateUtils::age_in_years(p.birth_date, Fixtures::start()),
    );
    let original = SkillBlueprint::project(&opening, &held);
    for gap in [0, 37, 69] {
        let pa = ca + gap;
        let mut copy = p.clone();
        copy.player_attributes.potential_ability = pa;
        copy.draw_blueprint(Fixtures::start());
        assert_eq!(copy.skills_to_array(), opening);
        let shape = copy.development.blueprint;
        if gap == 0 {
            assert_eq!(shape, original);
            continue;
        }
        let targets = SkillBlueprint::targets(&shape.weights(), slot, pa);
        assert!((SkillBlueprint::score(slot, &targets) - f32::from(pa)).abs() < 1.);
        for k in [LongThrows, Marking, Tackling] {
            assert!(targets[k.idx()] > opening[k.idx()], "{k:?} gap {gap}");
        }
        assert_eq!(targets[Corners.idx()], 0.);
        assert_eq!(
            shape.weights()[Aggression.idx()],
            original.weights()[Aggression.idx()]
        );
        for a in SkillKey::ALL {
            for b in SkillKey::ALL {
                let (i, j) = (a.idx(), b.idx());
                if PositionalSkillCeilings::maturation_group(i)
                    == PositionalSkillCeilings::maturation_group(j)
                    && opening[i] < opening[j]
                    && a != MatchReadiness
                    && b != MatchReadiness
                {
                    assert!(targets[i] <= targets[j], "{a:?} {b:?} gap {gap}");
                }
            }
        }
    }
}

#[test]
fn several_weaknesses_can_use_early_work_and_football_still_matters() {
    use SkillKey::*;
    for mut p in [
        Fixtures::example(2000332435),
        Fixtures::winger(14.),
        Fixtures::winger(15.),
    ] {
        let start = Fixtures::start();
        p.draw_blueprint(start);
        let age = DateUtils::age_in_years(p.birth_date, start) + 0.75;
        let mut idle = p.clone();
        for f in MaturationGroup::ALL {
            idle.development.football.set(f, 0.);
            p.development.football.set(f, 1.);
        }
        let practice = PositionalSkillCeilings::for_training(&p, age);
        let full = PositionalSkillCeilings::for_player(&p, age);
        let no_games = PositionalSkillCeilings::for_player(&idle, age);
        for k in [Marking, Tackling] {
            assert!(practice.get(k) > p.skill_level(k), "{k:?} {}", p.id);
            assert!(full.get(k) > practice.get(k) && practice.get(k) > no_games.get(k));
        }
        let before = p.skills_to_array();
        let initial = p.development.opening.clone();
        p.seed_development(start + Duration::days(365));
        assert_eq!(p.development.opening, initial);
        assert_eq!(p.skills_to_array(), before);
    }
}

#[test]
fn a_zero_weight_skill_needs_both_practice_and_spare_potential() {
    use SkillKey::*;
    let pos = PlayerPositionType::DefenderLeft;
    let mut p = Fixtures::typical(pos);
    assert_eq!(PlayerSkills::ability_weights(pos)[LongThrows.idx()], 0.);
    let coach = Club::AVERAGE.coach();
    let mut playing = p.clone();
    let session = TrainingSession {
        session_type: TrainingType::Crossing,
        intensity: TrainingIntensity::Moderate,
        duration_minutes: 60,
        focus_positions: vec![],
        participants: vec![],
    };
    for week in 0..52 {
        let date = Fixtures::start() + Duration::weeks(week);
        let at = date.and_hms_opt(10, 0, 0).unwrap();
        let work = PlayerTraining::train(&p, &coach, &session, at, 0.5)
            .effects
            .work;
        assert!(work.reps(LongThrows) > 0.);
        p.on_training_session(&work, date);
        let match_day = MatchFootball {
            minutes: 90.,
            standard: FootballFit::own_standard(playing.player_attributes.current_ability),
            slot: pos,
            season_rating: 7.,
            season_games: 0,
        };
        playing.bank_football(&match_day, date);
    }
    assert!(
        p.skill_level(LongThrows) >= 3.10,
        "{}",
        p.skill_level(LongThrows)
    );
    assert_eq!(playing.skill_level(LongThrows), 3.);
    let mut work = SessionWork::default();
    work.practise(LongThrows, 1.);
    let date = Fixtures::start() + Duration::weeks(52);
    let mut exhausted = p.clone();
    exhausted.player_attributes.potential_ability =
        exhausted.skills.calculate_ability_for_position(pos);
    exhausted.player_attributes.current_ability = 1;
    let before = exhausted.skills_to_array();
    exhausted.on_training_session(&work, date);
    assert_eq!(before, exhausted.skills_to_array());
    p.on_training_session(&work, date);
    assert!(p.skill_level(LongThrows) > before[LongThrows.idx()]);
}

#[test]
fn mixed_work_respects_each_pace_limit_and_reconciles_every_family() {
    let mut p = Fixtures::winger(14.);
    let date = Fixtures::start();
    let before = p.skills_to_array();
    let mut work = SessionWork::default();
    for key in SkillKey::ALL {
        work.practise(key, 1.);
    }
    work.distribute(&p, None);
    p.draw_blueprint(date);
    let balances = p.development.remaining().unwrap();
    for _ in 0..6 {
        p.on_training_session(&work, date);
    }
    let game = MatchFootball {
        minutes: 90.,
        standard: FootballFit::own_standard(81),
        slot: p.position(),
        season_rating: 7.,
        season_games: 0,
    };
    p.bank_football(&game, date);
    let ledger = p.development.ledger.this_season();
    assert_eq!(ledger.minutes(), 90.);
    let after = p.skills_to_array();
    let ability = SkillBlueprint::score(p.position(), &after);
    for (opening, remaining) in balances.into_iter().zip(p.development.remaining().unwrap()) {
        let share = opening / balances.iter().sum::<f64>();
        assert!(opening - remaining <= 42. * 30. * share / 365.25 + 0.0001);
    }
    assert!(ability < SkillBlueprint::score(p.position(), &before) + 4.);
    for family in MaturationGroup::ALL {
        let change = (0..SKILL_COUNT)
            .filter(|&i| PositionalSkillCeilings::maturation_group(i) == family)
            .map(|i| after[i] - before[i])
            .sum::<f32>();
        let sources = ledger.change(GrowthSource::Sessions, family)
            + ledger.change(GrowthSource::Matches, family);
        assert!((change - sources).abs() < 0.0001);
    }
}

#[test]
fn balance_fixtures() {
    use SkillKey::*;
    let _seed = RandomEngine::hold_seed_for_test(17);
    for p in [
        Fixtures::winger(14.),
        Fixtures::winger(15.),
        Fixtures::example(2000332435),
        Fixtures::typical(PlayerPositionType::Goalkeeper),
        Fixtures::typical(PlayerPositionType::DefenderLeft),
    ] {
        let run = || {
            RandomEngine::with_country_stream(u64::from(p.id), || {
                Reading::follow(p.clone(), Role::Starter, Fixtures::start(), None)
            })
        };
        let rows = run();
        for (r, repeat) in rows.iter().zip(run()) {
            assert_eq!(r.end, repeat.end);
            for (&opening, &value) in r.start.iter().zip(&r.end) {
                if opening > 0. {
                    assert!((1.0..=20.).contains(&value));
                }
            }
            if p.id == 2000487699 {
                for weak in [Tackling, Marking, Heading, Positioning] {
                    assert!(r.end[Dribbling.idx()] > r.end[weak.idx()]);
                    assert!(r.gain(weak) >= 0.10, "{weak:?} {}", r.gain(weak));
                }
                if r.year == 1 {
                    assert!(r.end[Marking.idx()] >= 4.);
                    assert!(r.gain(Marking) > r.gain(Dribbling) && r.gain(Dribbling) > 0.);
                }
            } else if p.position().is_goalkeeper() {
                assert!(r.end[GkHandling.idx()] > r.end[GkPassing.idx()]);
                assert_eq!(r.gain(Passing), 0.);
                for k in [GkPassing, Strength, Positioning] {
                    assert!(
                        r.work[k.idx()] > 0. && r.gain(k) >= 0.10,
                        "{k:?} {}",
                        r.gain(k)
                    );
                }
            }
            println!(
                "fixture {} {:?} {} year {} gap {} minutes {}",
                p.id,
                r.pos,
                r.start[Dribbling.idx()],
                r.year,
                r.gap,
                r.minutes
            );
            for k in [
                Tackling,
                Marking,
                Heading,
                LongThrows,
                Dribbling,
                Positioning,
                Strength,
                GkPassing,
                GkHandling,
            ] {
                let i = k.idx();
                if r.start[i] > 0. {
                    println!("{k:?} {} {} {}", r.start[i], r.end[i], r.work[i]);
                }
            }
        }
    }
}

#[test]
fn narrow_sample_keeps_stalls_and_counts_each_player_once() {
    let a = SkillKey::Decisions.idx();
    let b = SkillKey::Vision.idx();
    let initial = [6.; SKILL_COUNT];
    let mut end = initial;
    end[a] += 0.1;
    end[b] += 0.5;
    let first = Judgement(vec![(a, 7.), (b, 7.)])
        .mean(&initial, &end)
        .unwrap();
    let second = Judgement(vec![(a, 7.)]).mean(&initial, &initial).unwrap();
    assert!((Panel::median(vec![first, second]).unwrap() - 0.15).abs() < 1e-6);
    assert_eq!(Panel::median(vec![]), None);
}

#[test]
#[should_panic(expected = "missing or duplicate reading 42 Starter year 1")]
fn missing_anniversary_is_not_a_zero_gain() {
    Panel::check(42, &[]);
}

#[test]
fn comparisons_keep_the_opening_set() {
    use SkillKey::*;
    let p = Fixtures::typical(PlayerPositionType::DefenderLeft);
    let mut r = Reading::follow(p, Role::Unused, Fixtures::start(), None).remove(0);
    r.start[Marking.idx()] = 5.;
    r.start[Heading.idx()] = 3.;
    r.end = r.start;
    r.end[Marking.idx()] += 1.2;
    r.end[Heading.idx()] += 0.2;
    r.end[Crossing.idx()] += 0.3;
    let pair = r.compare(SkillCategory::Technical);
    assert_eq!(
        (pair.weak, pair.improved, pair.stalled, pair.visible),
        (3, 2, 1, 1)
    );
    assert!(pair.unpriced > 0);
    assert!((pair.difference().unwrap() - 1. / 6.).abs() < 1e-5);
    assert_eq!(r.compare(SkillCategory::Mental).difference(), None);
    r.start[Marking.idx()] = 3.;
    r.end[Marking.idx()] = 3.0668466;
    r.start[Dribbling.idx()] = 14.;
    r.end[Dribbling.idx()] = 15.104;
    assert!((r.gain(Marking) - r.gain(Dribbling) + 1.0371534).abs() < 0.00001);
    assert_eq!(r.compare(SkillCategory::Technical).improved, 1);
}

#[test]
fn reported_profiles_draw_once_with_the_opening_history() {
    use SkillKey::*;
    let _seed = RandomEngine::hold_seed_for_test(17);
    for line in include_str!("reported.jsonl").lines() {
        let input: Profile = from_str(line).unwrap();
        let mut player = input.build();
        let skills = player.skills_to_array();
        let position = player.position();
        let pa = input.potential;
        let fallback = player.development.weights(&player);
        assert!(fallback.iter().any(|w| *w > 0.));
        assert!(!player.development.blueprint.is_drawn());
        player.seed_development(input.start);
        let shape = player.development.blueprint;
        let opening = player.development.opening.clone();
        let targets = SkillBlueprint::targets(&shape.weights(), position, pa);
        let retained = SkillKey::ALL.map(|k| targets[k.idx()].max(skills[k.idx()]));
        for profile in [targets, retained] {
            assert!((SkillBlueprint::score(position, &profile) - f32::from(pa)).abs() <= 1.);
        }
        if input.id == 2000588349 {
            let [cross, dribble, off] = [Crossing, Dribbling, OffTheBall].map(|k| targets[k.idx()]);
            assert!(
                dribble >= 11. && cross > dribble && cross - dribble <= 8.,
                "{cross} {dribble}"
            );
            assert!(off >= skills[OffTheBall.idx()] + 0.25, "{off}");
        }
        let july = NaiveDate::from_ymd_opt(2027, 7, 1).unwrap();
        player.seed_development(july);
        player.begin_development(july);
        player.positions.positions[0].position = PlayerPositionType::DefenderCenter;
        player.individual_training = Some(IndividualTrainingPlan {
            player_id: player.id,
            focus_areas: vec![TrainingFocus::SpecificSkill(SkillType::Dribbling)],
            intensity_modifier: 1.,
            special_instructions: Vec::new(),
            started: Some(july),
        });
        player.seed_development(july);
        let tilted = player.development.weights(&player);
        let w = shape.weights()[Dribbling.idx()];
        assert!((tilted[Dribbling.idx()] - w - (0.25 * w).min(0.3)).abs() < 0.00001);
        player.individual_training = None;
        player.positions.positions[0].position = position;
        assert_eq!(player.development.weights(&player), shape.weights());
        assert_eq!(player.development.blueprint, shape);
        assert_eq!(player.development.opening, opening);
        assert_eq!(player.development.timing.years(), input.timing);
        assert_eq!(
            MaturationGroup::ALL.map(|g| player.development.football.of(g)),
            input.bank
        );
        assert_eq!(player.skills_to_array(), skills);
        assert_eq!(player.player_attributes.current_ability, input.stored);
    }
}

#[test]
fn reported_starters_earn_their_improvements() {
    use SkillKey::*;
    let _seed = RandomEngine::hold_seed_for_test(17);
    for line in include_str!("reported.jsonl").lines() {
        let input: Profile = from_str(line).unwrap();
        let careers = input.careers(None);
        let row = careers
            .iter()
            .find(|r| r.role == Role::Starter && r.year == 4)
            .unwrap();
        if input.id == 2000588349 {
            assert!(
                row.gain(Dribbling) >= 0.5 && row.gain(OffTheBall) >= 0.10,
                "dribbling={} off the ball={}",
                row.gain(Dribbling),
                row.gain(OffTheBall)
            );
            assert!(row.end[Crossing.idx()] > row.end[Dribbling.idx()]);
        } else {
            for k in [LongThrows, Marking] {
                assert!(row.gain(k) >= 1. && row.end[k.idx()] < row.end[Technique.idx()]);
            }
        }
    }
}

#[test]
fn the_revised_winger_learns_movement_without_losing_his_speciality() {
    use SkillKey::*;
    let _seed = RandomEngine::hold_seed_for_test(17);
    let input: Profile = from_str(include_str!("raipan.json")).unwrap();
    let rows = input.careers(None);
    let at_four = |role| rows.iter().find(|r| r.year == 4 && r.role == role).unwrap();
    let starter = at_four(Role::Starter);
    let sub = at_four(Role::Substitute);
    let unused = at_four(Role::Unused);
    assert_eq!(
        (starter.official, sub.official, unused.official),
        (14490, 4025, 0)
    );
    assert!(
        starter.gain(OffTheBall) >= 0.45
            && starter.gain(Decisions) >= 0.8
            && starter.gain(Dribbling) >= 1.5
    );
    assert!(starter.end[Crossing.idx()] > starter.end[Dribbling.idx()]);
    assert!(
        starter.gain(OffTheBall) > sub.gain(OffTheBall)
            && sub.gain(OffTheBall) > unused.gain(OffTheBall)
    );
    assert_eq!(starter.end[OffTheBall.idx()].floor(), 7.);
}
