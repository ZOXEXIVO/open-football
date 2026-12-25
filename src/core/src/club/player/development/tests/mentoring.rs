use super::{baseline_skills, d, make_player, passing_work, person_pro, regular};
use crate::club::player::development::{GrowthSource, Mentoring, SessionWork, SkillKey};
use crate::club::player::maturation::MaturationGroup;
use crate::{Player, PlayerPositionType};
use chrono::Duration;

struct Lessons;

impl Lessons {
    fn player(determination: f32) -> Player {
        let mut skills = baseline_skills();
        skills.mental.determination = determination;
        let mut p = make_player(
            d(2001, 1, 1),
            PlayerPositionType::MidfielderCenter,
            skills,
            190,
            person_pro(12., 12.),
        );
        regular(&mut p);
        p
    }

    fn from(determination: f32) -> Mentoring {
        Mentoring {
            professionalism: 18.,
            ambition: 8.,
            determination,
            step: 0.02,
        }
    }
}

#[test]
fn mentor_losses_and_restoration_do_not_recharge_the_same_high() {
    use crate::club::player::development::DevelopmentGroup;
    let date = d(2026, 3, 1);
    let mut p = Lessons::player(10.);
    p.positions.positions[0].position = PlayerPositionType::DefenderCenter;
    p.draw_blueprint(date);
    let before = p.development.remaining().unwrap();
    p.on_mentored(&Lessons::from(18.), date);
    let after = p.development.remaining().unwrap();
    for g in DevelopmentGroup::ALL {
        let i = g as usize;
        if g == DevelopmentGroup::OtherMental {
            assert!(after[i] < before[i]);
        } else {
            assert_eq!(after[i], before[i]);
        }
    }
    for _ in 0..4 {
        p.on_mentored(&Lessons::from(5.), date);
        p.on_mentored(&Lessons::from(18.), date);
        assert_eq!(p.development.remaining(), Some(after));
    }
    let record = p.development.ledger.this_season();
    assert_eq!(record.minutes(), 0.);
    assert!((record.by_source(GrowthSource::Mentoring) - 0.02).abs() < 0.0001);
}

#[test]
fn signed_mentoring_is_bounded_and_separate_from_work() {
    let date = d(2026, 6, 30);
    let mut p = Lessons::player(10.);
    let before = p.skills_to_array();
    let development = p.development.clone();
    p.on_mentored(&Lessons::from(18.), date);
    assert_eq!(p.skills.mental.determination, 10.02);
    assert_eq!(p.attributes.professionalism, 12.02);
    assert_eq!(p.attributes.ambition, 11.98);
    assert_eq!(p.development.football, development.football);
    assert_eq!(p.development.layoff, development.layoff);
    assert_eq!(p.development.preparation.experience(), 0.);
    let record = p.development.ledger.this_season();
    let change = record.change(GrowthSource::Mentoring, MaturationGroup::Mental);
    assert_eq!(change, 10.02 - 10.);
    assert_eq!(record.total(), change);
    assert_eq!(record.minutes(), 0.);
    let mut expected = before;
    expected[SkillKey::Determination.idx()] = 10.02;
    assert_eq!(p.skills_to_array(), expected);
    p.on_mentored(&Lessons::from(10.015), date);
    assert_eq!(p.skills.mental.determination, 10.015);
    p.on_mentored(&Lessons::from(10.017), date);
    assert_eq!(p.skills.mental.determination, 10.017);
    let july = date.succ_opt().unwrap();
    p.on_mentored(&Lessons::from(4.), july);
    let mut session = SessionWork::default();
    session.practise(SkillKey::Decisions, 0.04);
    p.on_training_session(&session, july);
    let current = p.development.ledger.this_season();
    let previous = p.development.ledger.last_season();
    assert!(current.by_source(GrowthSource::Mentoring) < 0.);
    assert!(current.by_source(GrowthSource::Sessions) > 0.);
    assert!((previous.by_source(GrowthSource::Mentoring) - 0.017).abs() < 0.0001);
    let total = p
        .development
        .ledger
        .between(&development.ledger, date, july.succ_opt().unwrap())
        .unwrap();
    let net: f32 = p
        .skills_to_array()
        .into_iter()
        .zip(before)
        .map(|(b, a)| b - a)
        .sum();
    assert!((total.total() - net).abs() < 0.0001);
}

#[test]
fn missing_and_exhausted_determination_cannot_grow() {
    for (value, target, expected) in [
        (0., 18., 0.),
        (20., 21., 20.),
        (1., 0.5, 1.),
        (12., 0., 12.),
    ] {
        let mut p = Lessons::player(value);
        p.on_mentored(&Lessons::from(target), d(2026, 7, 1));
        assert_eq!(p.skills.mental.determination, expected);
        assert_eq!(p.development.ledger.this_season().total(), 0.);
    }
    let mut p = Lessons::player(19.);
    p.player_attributes.potential_ability = p.skills.calculate_ability_for_position(p.position());
    p.on_mentored(&Lessons::from(20.), d(2026, 7, 1));
    assert_eq!(p.skills.mental.determination, 19.);
    assert_eq!(p.development.ledger.this_season().total(), 0.);
    assert!(
        p.skills.calculate_ability_for_position(p.position())
            <= p.player_attributes.potential_ability
    );
}

#[test]
fn first_observation_is_personal_and_separate_from_career_and_ledger() {
    let mut p = Lessons::player(10.);
    let entered = d(2026, 8, 12);
    let july = d(2027, 7, 1);
    assert!(p.development_comparison(entered).is_none());
    p.on_mentored(&Lessons::from(17.), entered);
    let career = p.development.opening.clone();
    let index = SkillKey::Determination.idx();
    let (since, start) = p.development_comparison(entered).unwrap();
    assert_eq!((since, start[index]), (entered, 10.));
    assert!(
        p.development_comparison(entered - Duration::days(1))
            .is_none()
    );
    p.on_training_session(&passing_work(0.04), july.pred_opt().unwrap());
    assert_eq!(
        p.development_comparison(july.pred_opt().unwrap())
            .unwrap()
            .0,
        entered
    );
    assert!(p.development_comparison(july).is_none());
    let last = *p.development.ledger.this_season();
    let june = p.skills_to_array();
    p.process_development(july);
    assert_eq!(p.development_comparison(july), Some((july, &june)));
    assert_eq!(p.development.opening, career);
    assert_eq!(*p.development.ledger.last_season(), last);
    p.retired = true;
    assert!(p.development_comparison(july).is_none());
}
