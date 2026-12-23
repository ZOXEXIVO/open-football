use super::season::{Place, Season};
use super::{Player, Run, SimulatorData, SkillKey, Skills, Table};
use chrono::{Duration, NaiveDate};
use serde_json::{json, to_writer};
use simulator_core::PlayerSkills;
use simulator_core::club::player::development::{
    FootballFit, MatchFootball, PositionalSkillCeilings, SessionWork, SkillBlueprint,
};
use simulator_core::club::player::maturation::MaturationGroup;
use simulator_core::utils::DateUtils;
use std::collections::HashSet;
use std::env::var_os;
use std::fs::{File, read_to_string};
use std::io::BufWriter;
use std::io::Write;
use std::path::PathBuf;

pub(super) struct Comparison;

impl Comparison {
    const WORK: [(&'static str, u16, f32); 5] = [
        ("train", 0, 0.04),
        ("match", 90, 0.),
        ("short", 15, 0.04),
        ("both", 90, 0.04),
        ("double", 90, 0.08),
    ];

    fn choose(values: &Skills, weights: &Skills, keeper: bool) -> Option<SkillKey> {
        SkillKey::ALL
            .into_iter()
            .filter(|k| {
                let i = k.idx();
                let relevant = if keeper {
                    i >= SkillKey::GkAerialReach.idx()
                } else {
                    i <= SkillKey::Technique.idx()
                };
                relevant && values[i] > 0. && weights[i] > 0.
            })
            .max_by(|a, b| weights[a.idx()].total_cmp(&weights[b.idx()]))
    }

    fn mental(values: &Skills, weights: &Skills) -> Option<SkillKey> {
        SkillKey::JUDGEMENT
            .into_iter()
            .filter(|k| values[k.idx()] > 0. && weights[k.idx()] > 0.)
            .max_by(|a, b| weights[a.idx()].total_cmp(&weights[b.idx()]))
    }

    fn eligibility(initial: f32, target: f32) -> &'static str {
        if initial >= 18. {
            "rating"
        } else if initial >= target {
            "at_target"
        } else if target - initial < 0.5 {
            "little_room"
        } else {
            "eligible"
        }
    }

    /// Keep the inputs to the projection, never the projected targets. A
    /// replay must be able to fit the same person under different rules.
    pub(super) fn export(out: &mut Table, run: &Run, p: &Player, score: u8) {
        let positions: Vec<_> = p
            .positions
            .positions
            .iter()
            .map(|slot| (slot.position, slot.level))
            .collect();
        let bank = MaturationGroup::ALL.map(|group| p.development.football.of(group));
        let row = json!({
            "country": run.country.unwrap_or_default(), "seed": run.seed, "start": run.start,
            "id": p.id, "birth": p.birth_date, "position": p.position(), "positions": positions,
            "skills": p.skills, "character": p.attributes, "timing": p.development.timing.years(),
            "bank": bank, "score": score, "stored": p.player_attributes.current_ability,
            "potential": p.player_attributes.potential_ability,
        });
        to_writer(&mut *out, &row).unwrap();
        writeln!(out).unwrap();
    }

    /// A different estimate can move a player across the 15-point gap
    /// boundary. Use the original membership for the paired comparison.
    fn frozen(run: &Run) -> Option<HashSet<u32>> {
        let path = PathBuf::from(var_os("SKILL_PANEL")?);
        let meta = read_to_string(path.join("run.txt")).expect("missing original panel");
        let country = run.country.unwrap();
        assert!(meta.contains("database=c2a6a9a6173bda56 mode=paired start=2026-08-01"));
        assert!(meta.contains(&format!(
            "seed={} workers=4 rayon=1 scope=restricted countries={country} ",
            run.seed
        )));
        let mut ids = HashSet::new();
        for line in read_to_string(path.join("panel.txt"))
            .unwrap()
            .lines()
            .skip(1)
        {
            assert!(ids.insert(line.split_whitespace().next().unwrap().parse().unwrap()));
        }
        assert!(!ids.is_empty());
        Some(ids)
    }

    pub fn run(run: &Run, world: &SimulatorData) {
        let mut frozen = Self::frozen(run);
        let mut openings = BufWriter::new(File::create(run.output.join("openings.jsonl")).unwrap());
        let header = "id age position pa scored stored mode week end minutes key initial value delta \
             visible target cap training final_score";
        let mut table = run.table("paired.txt", header);
        let mut mental = run.table("paired-mental.txt", header);
        let mut panel = run.table(
            "panel.txt",
            "id age position pa scored stored key initial target reason",
        );
        let mut n = 0;
        for (p, _, _, place) in Season::players(world) {
            let age = DateUtils::age_in_years(p.birth_date, run.start);
            let pos = p.position();
            let score = p.skills.calculate_ability_for_position(pos);
            if !(17.0..23.0).contains(&age)
                || p.is_generated()
                || !matches!(place, Place::Squad(_))
                || match &mut frozen {
                    Some(ids) => !ids.remove(&p.id),
                    None => p.player_attributes.potential_ability.saturating_sub(score) < 15,
                }
            {
                continue;
            }
            Self::export(&mut openings, run, p, score);
            let key = Self::choose(
                &Season::values(p),
                PlayerSkills::ability_weights(pos),
                pos.is_goalkeeper(),
            )
            .unwrap();
            for treatment in Self::WORK {
                Self::play(&mut table, p, key, run.start, treatment);
            }
            let values = Season::values(p);
            let pa = p.player_attributes.potential_ability;
            let stored = p.player_attributes.current_ability;
            write!(panel, "{} {age} {pos:?} {pa} {score} {stored} ", p.id).unwrap();
            if let Some(key) = Self::mental(&values, PlayerSkills::ability_weights(pos)) {
                let initial = values[key.idx()];
                let weights = p.development.weights(p);
                let level = SkillBlueprint::level(pos, f32::from(pa), &weights);
                let target = (level * weights[key.idx()]).clamp(1., 20.);
                let reason = Self::eligibility(initial, target);
                writeln!(panel, "{key:?} {initial} {target} {reason}").unwrap();
                for treatment in Self::WORK {
                    Self::play(&mut mental, p, key, run.start, treatment);
                }
            } else {
                writeln!(panel, "? ? ? no_key").unwrap();
            }
            n += 1;
        }
        println!("paired={n}");
        assert!(
            frozen.is_none_or(|ids| ids.is_empty()),
            "missing original panel members"
        );
        assert!(n > 0);
    }

    fn play(
        table: &mut Table,
        opening: &Player,
        key: SkillKey,
        start: NaiveDate,
        (mode, minutes, reps): (&str, u16, f32),
    ) {
        let mut p = opening.clone();
        let pos = opening.position();
        let age = DateUtils::age(opening.birth_date, start);
        let score = opening.skills.calculate_ability_for_position(pos);
        let pa = opening.player_attributes.potential_ability;
        let initial = Season::values(opening)[key.idx()];
        let mut practice = SessionWork::default();
        practice.practise(key, reps);
        let mut played = 0;
        for week in 0..208 {
            let date = start + Duration::weeks(week);
            if reps > 0. {
                p.on_training_session(&practice, date);
            }
            if minutes > 0 && week % 52 < 34 {
                p.bank_football(
                    &MatchFootball {
                        minutes: f32::from(minutes),
                        standard: FootballFit::own_standard(p.player_attributes.current_ability),
                        slot: pos,
                        season_rating: 7.,
                        season_games: 0,
                    },
                    date + Duration::days(1),
                );
                played += u32::from(minutes);
            }
            if !matches!(week, 51 | 207) {
                continue;
            }
            let end = date + Duration::days(2);
            let now = DateUtils::age_in_years(p.birth_date, end);
            let values = Season::values(&p);
            let value = values[key.idx()];
            let cap = PositionalSkillCeilings::for_player(&p, now).get(key);
            let training = PositionalSkillCeilings::for_training(&p, now).get(key);
            let weights = p.development.weights(&p);
            let target = (SkillBlueprint::level(pos, f32::from(pa), &weights) * weights[key.idx()])
                .clamp(1., 20.);
            let final_score = p.skills.calculate_ability_for_position(pos);
            assert!(values.iter().all(|v| *v <= 20.0) && final_score <= pa);
            assert_eq!(played, u32::from(minutes) * 34 * ((week + 1) / 52) as u32);
            writeln!(
                table,
                "{} {age} {pos:?} {pa} {score} {} {mode} {} {end} {played} {key:?} \
                 {initial} {value} {} {} {target} {cap} {training} {final_score}",
                p.id,
                opening.player_attributes.current_ability,
                week + 1,
                value - initial,
                value.floor() - initial.floor()
            )
            .unwrap();
        }
    }
}

#[test]
fn selection_uses_the_last_positive_tie_and_present_skills() {
    let mut values = [1.; SkillKey::ALL.len()];
    let prices = values;
    assert_eq!(Comparison::mental(&values, &prices), Some(SkillKey::Vision));
    values[SkillKey::Vision.idx()] = 0.;
    assert_eq!(
        Comparison::mental(&values, &prices),
        Some(SkillKey::Teamwork)
    );
    assert_eq!(
        Comparison::mental(&values, &[0.; SkillKey::ALL.len()]),
        None
    );
    assert_eq!(Comparison::eligibility(18., 20.), "rating");
    assert_eq!(Comparison::eligibility(12., 12.), "at_target");
    assert_eq!(Comparison::eligibility(12., 12.49), "little_room");
    assert_eq!(Comparison::eligibility(12., 12.5), "eligible");
    values[SkillKey::Technique.idx()] = 0.;
    assert_eq!(
        Comparison::choose(&values, &prices, false),
        Some(SkillKey::Tackling)
    );
    assert_eq!(
        Comparison::choose(&values, &prices, true),
        Some(SkillKey::GkThrowing)
    );
    assert_eq!(
        Comparison::choose(&values, &[0.; SkillKey::ALL.len()], true),
        None
    );
}
