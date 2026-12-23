use super::{baseline_skills, d, gk_skills, make_player, person_pro, regular};
use crate::club::player::development::{
    PositionalSkillCeilings, SessionWork, SkillBlueprint, SkillKey,
};
use crate::{IndividualTrainingPlan, PlayerPositionType, TrainingFocus};
use chrono::Duration;

#[test]
fn the_same_work_and_potential_preserve_different_bodies() {
    use SkillKey::*;
    let start = d(2026, 8, 1);
    for (pos, skills) in [
        (PlayerPositionType::Goalkeeper, gk_skills()),
        (PlayerPositionType::MidfielderCenter, baseline_skills()),
    ] {
        let mut peaks = Vec::new();
        for pace in [4., 13.] {
            let mut s = skills;
            s.physical.pace = pace;
            s.physical.stamina = pace;
            let mut p = make_player(d(2008, 8, 1), pos, s, 180, person_pro(18., 18.));
            let original = p.skills_to_array();
            p.draw_blueprint(start);
            assert_eq!(original, p.skills_to_array());
            let limits = p.development.physical;
            let target = SkillBlueprint::targets(&p.development.weights(&p), pos, 180);
            assert!((SkillBlueprint::score(pos, &target) - 180.).abs() <= 1.);
            assert!(limits.limit(Pace.idx()) < limits.limit(Stamina.idx()));
            p.individual_training = Some(IndividualTrainingPlan {
                player_id: p.id,
                focus_areas: vec![TrainingFocus::FitnessBuilding],
                intensity_modifier: 1.,
                special_instructions: vec![],
                started: None,
            });
            regular(&mut p);
            let mut session = SessionWork::default();
            for key in [Pace, Stamina] {
                session.practise(key, 0.3);
            }
            for week in 0..(9 * 52) {
                let day = start + Duration::weeks(week);
                if week == 104 {
                    p.seed_development(day);
                    assert_eq!(limits, p.development.physical);
                }
                p.on_training_session(&session, day);
                p.process_development(day);
                for key in [Pace, Stamina] {
                    assert!(p.skill_level(key) <= limits.limit(key.idx()));
                }
                assert!(p.skills.calculate_ability_for_position(pos) <= 180);
            }
            let peak = p.skill_level(Pace);
            assert!(
                peak > pace && p.skill_level(Stamina) > pace,
                "{pos:?} {pace} {peak}"
            );
            if pace == 4. {
                assert!(peak < 7. && p.skill_level(Stamina) < 8.);
            }
            peaks.push(peak);
        }
        assert!(peaks[1] > peaks[0] + 6.);
    }
}

#[test]
fn speed_peaks_before_strength_and_ageing_is_gradual() {
    use SkillKey::*;
    let pos = PlayerPositionType::Goalkeeper;
    let mut p = make_player(d(2008, 8, 1), pos, gk_skills(), 180, person_pro(16., 16.));
    p.draw_blueprint(d(2026, 8, 1));
    regular(&mut p);
    let at = |age, k| PositionalSkillCeilings::for_player(&p, age).get(k);
    assert!(at(18., Pace) < at(23., Pace));
    assert!(at(20., Strength) < at(27., Strength));
    assert!(at(27., Pace) > at(30., Pace));
    assert!(at(30., Pace) > at(35., Pace));
    assert!(at(27., Pace) - at(30., Pace) < at(30., Pace) - at(35., Pace));
    assert!((at(30., Strength) - at(27., Strength)).abs() < 0.01);
    assert!(at(35., Strength) < at(30., Strength));
    assert!(at(35., Strength) > at(30., Strength) - 1.);
    assert!(at(27., Pace) - at(35., Pace) > at(27., Strength) - at(35., Strength));
    for k in [Pace, Stamina, Strength] {
        assert!((at(30., k) - at(30. - 1. / 365., k)).abs() < 0.01);
    }
}
