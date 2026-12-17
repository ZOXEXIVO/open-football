use super::season::{Place, Season};
use super::{Player, Run, SimulatorData, SkillKey, Skills, Table};
use chrono::{Duration, NaiveDate};
use simulator_core::PlayerSkills;
use simulator_core::club::player::development::{
    FootballFit, MatchFootball, PositionalSkillCeilings, SessionWork, SkillBlueprint,
};
use simulator_core::utils::DateUtils;
use std::io::Write;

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

    pub fn run(run: &Run, world: &SimulatorData) {
        let mut table = run.table(
            "paired.txt",
            "id age position pa scored stored mode week end minutes key initial value delta \
             visible target cap training final_score",
        );
        let mut n = 0;
        for (p, _, _, place) in Season::players(world) {
            let age = DateUtils::age_in_years(p.birth_date, run.start);
            let pos = p.position();
            let score = p.skills.calculate_ability_for_position(pos);
            if !(17.0..23.0).contains(&age)
                || p.is_generated()
                || !matches!(place, Place::Squad(_))
                || p.player_attributes.potential_ability.saturating_sub(score) < 15
            {
                continue;
            }
            let key = Self::choose(
                &Season::values(p),
                PlayerSkills::ability_weights(pos),
                pos.is_goalkeeper(),
            )
            .unwrap();
            for treatment in Self::WORK {
                Self::play(&mut table, p, key, run.start, treatment);
            }
            n += 1;
        }
        println!("paired={n}");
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
