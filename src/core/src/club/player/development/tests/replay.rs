//! Opening profiles from the German census. Keep the saved work history
//! independent of later changes to the database and squad selection.
use super::super::opening::Opening;
use super::super::physical::PhysicalPotential;
use super::{baseline_skills, d, gk_skills, make_player, person_pro, positions, regular};
use crate::club::player::development::{
    FootballFit, MatchFootball, PositionalSkillCeilings, SessionWork, SkillBlueprint, SkillKey,
};
use crate::club::player::maturation::MaturationGroup;
use crate::utils::DateUtils;
use crate::{Player, PlayerPositionType, PlayerSkills};
use chrono::{Duration, NaiveDate};

struct Replay;

impl Replay {
    fn start() -> NaiveDate {
        d(2026, 8, 1)
    }

    fn recorded(keeper: bool) -> Player {
        let (position, birth, ca, pa, character, bank, values) = if keeper {
            (
                PlayerPositionType::Goalkeeper,
                d(2005, 12, 1),
                126,
                156,
                17.,
                [1., 0.86411464, 1., 1., 0.55117685],
                [
                    8.872698, 6.3412447, 9.27386, 4.456683, 12., 9.970307, 7., 8.325724, 7.8239427,
                    7.3227663, 13., 11., 10.009311, 12., 14., 12., 14., 13., 12., 12., 18., 8.,
                    13., 8., 13., 12., 13., 15., 8., 13., 12., 16., 12., 9., 10., 12., 10.55884,
                    13., 12., 12., 12., 12., 14., 16., 15., 13., 8., 15., 16., 16.,
                ],
            )
        } else {
            (
                PlayerPositionType::DefenderCenter,
                d(2006, 4, 5),
                95,
                116,
                12.,
                [0.29110765, 0.24761905, 0.30205265, 0.29052916, 0.15556881],
                [
                    2., 6., 7., 4., 9., 3., 12., 6., 10., 12., 9., 5., 11., 9., 8., 10., 13., 8.,
                    11., 9., 12., 6., 8., 7., 12., 10., 8., 12., 12., 8., 14., 18., 12., 14., 11.,
                    14., 13.909753, 0., 0., 0., 0., 9., 0., 0., 0., 9., 0., 0., 0., 0.,
                ],
            )
        };
        let mut skills = PlayerSkills::default();
        skills.write_from_array(&values);
        let mut p = make_player(
            birth,
            position,
            skills,
            pa,
            person_pro(character, character),
        );
        p.player_attributes.current_ability = ca;
        for (family, share) in MaturationGroup::ALL.into_iter().zip(bank) {
            p.development.football.set(family, share);
        }
        p.seed_development(Self::start());
        assert_eq!(p.skills_to_array(), values);
        p
    }

    fn match_at(p: &mut Player, day: NaiveDate, minutes: f32) {
        let football = MatchFootball {
            minutes,
            standard: FootballFit::own_standard(p.player_attributes.current_ability),
            slot: p.position(),
            season_rating: 7.,
            season_games: 0,
        };
        p.bank_football(&football, day);
    }

    fn practise(p: &mut Player, day: NaiveDate, key: SkillKey) {
        let mut work = SessionWork::default();
        work.practise(key, 0.04);
        p.on_training_session(&work, day);
    }

    fn season(p: &mut Player, key: SkillKey) {
        for week in 0..52 {
            let day = Self::start() + Duration::weeks(week);
            Self::practise(p, day, key);
            if week < 34 {
                Self::match_at(p, day.succ_opt().unwrap(), 90.);
            }
        }
    }

    fn age(p: &Player) -> f32 {
        DateUtils::age_in_years(p.birth_date, Self::start())
    }
}

#[test]
fn disjoint_drills_agree_in_either_order_across_july_and_a_long_break() {
    use SkillKey::*;
    let date = d(2026, 6, 30);
    let drill = |p: &mut Player, key, date| {
        let mut work = SessionWork::default();
        work.practise(key, 10.);
        p.on_training_session(&work, date);
    };
    for (pos, skills, a, b) in [
        (
            PlayerPositionType::MidfielderCenter,
            baseline_skills(),
            Passing,
            Decisions,
        ),
        (
            PlayerPositionType::Goalkeeper,
            gk_skills(),
            Pace,
            GkHandling,
        ),
    ] {
        let mut p = make_player(d(2007, 1, 1), pos, skills, 200, person_pro(17., 17.));
        p.draw_blueprint(date);
        let mut reverse = p.clone();
        let initial = p.development.remaining().unwrap();
        for day in [date, date.succ_opt().unwrap(), date + Duration::weeks(60)] {
            let start = p.skills_to_array();
            for (one, two, player) in [(a, b, &mut p), (b, a, &mut reverse)] {
                drill(player, one, day);
                let first = player.skill_level(one);
                drill(player, one, day);
                assert!((first - player.skill_level(one)).abs() < 0.0001);
                drill(player, two, day);
                assert_eq!(player.development.ledger.this_season().minutes(), 0.);
            }
            for k in [a, b] {
                assert!(p.skill_level(k) > start[k.idx()], "{day} {k:?}");
                assert!((p.skill_level(k) - reverse.skill_level(k)).abs() < 0.0001);
            }
            for (x, y) in p
                .development
                .remaining()
                .unwrap()
                .into_iter()
                .zip(reverse.development.remaining().unwrap())
            {
                assert!((x - y).abs() < 0.0001);
            }
        }
        let spent =
            initial.iter().sum::<f64>() - p.development.remaining().unwrap().iter().sum::<f64>();
        assert!(spent <= 85. * 21. / 365.25);
    }
}

#[test]
fn the_played_shirt_controls_work_without_changing_the_opening_prices() {
    let mut p = make_player(
        d(2008, 1, 1),
        PlayerPositionType::DefenderLeft,
        baseline_skills(),
        180,
        person_pro(18., 18.),
    );
    let date = Replay::start();
    p.draw_blueprint(date);
    let pos = p.position();
    let mut work = SessionWork::default();
    let key = SkillKey::LongThrows;
    assert_eq!(PlayerSkills::ability_weights(pos)[key.idx()], 0.);
    let start = p.skill_level(key);
    let balance = p.development.remaining();
    work.practise(key, 0.1);
    p.on_training_session(&work, date);
    assert!(p.skill_level(key) > start);
    assert_eq!(p.development.remaining(), balance);
    let trained = p.skill_level(key);
    Replay::match_at(&mut p, date, 90.);
    assert_eq!(p.skill_level(key), trained);
    let game = MatchFootball {
        minutes: 90.,
        standard: FootballFit::own_standard(p.player_attributes.current_ability),
        slot: PlayerPositionType::MidfielderCenter,
        season_rating: 7.,
        season_games: 0,
    };
    let day = date.succ_opt().unwrap();
    p.bank_football(&game, day);
    assert!(p.skill_level(key) > trained);
    assert_eq!(p.development.allocation.as_ref().unwrap().position, pos);
    assert_eq!(p.development.ledger.this_season().minutes(), 180.);
}

#[test]
fn preparation_depends_on_actual_work_and_recent_minutes() {
    let day = Replay::start();
    for (keeper, key) in [(true, SkillKey::GkReflexes), (false, SkillKey::Marking)] {
        let player = Replay::recorded(keeper);
        let prepare = |quality, reps| {
            let mut p = player.clone();
            let mut drill = SessionWork::default();
            drill.practise(key, reps);
            drill.scale_quality(quality);
            p.on_training_session(&drill, day);
            assert_eq!(p.development.preparation.experience(), 0.);
            assert_eq!(p.development.football, player.development.football);
            p
        };
        let play = |mut p: Player, date, minutes| {
            Replay::match_at(&mut p, date, minutes);
            assert_eq!(p.development.ledger.this_season().minutes(), minutes);
            p.development.preparation.experience()
        };
        let prepared = prepare(1.4, 0.2);
        let full = play(prepared.clone(), day, 90.);
        assert!(full > 0.);
        assert_eq!(play(prepared.clone(), day, 0.), 0.);
        assert_eq!(play(prepare(1.4, 0.), day, 90.), 0.);
        assert_eq!(play(prepare(0., 0.2), day, 90.), 0.);
        assert!(play(prepare(1.0, 0.2), day, 90.) < full);
        assert!(play(prepare(1.4, 0.1), day, 90.) < full);
        let short = play(prepared.clone(), day, 15.);
        assert!(0. < short && short < full);
        let rested = play(prepared, day + Duration::weeks(2), 90.);
        assert!(0. < rested && rested < full);
    }
}

#[test]
fn unavailable_attributes_and_readiness_do_not_prepare_a_player() {
    let day = Replay::start();
    let mut p = Replay::recorded(false);
    let mut drill = SessionWork::default();
    drill.practise(SkillKey::MatchReadiness, 0.1);
    drill.practise(SkillKey::GkReflexes, 0.1);
    drill.scale_quality(2.);
    p.on_training_session(&drill, day);
    Replay::match_at(&mut p, day, 90.);
    assert_eq!(p.development.preparation.experience(), 0.);
}

#[test]
fn recorded_strengths_with_remaining_potential() {
    for (keeper, key, ordinary) in [
        (false, SkillKey::Marking, 11.585217),
        (true, SkillKey::GkHandling, 12.9015665),
    ] {
        let mut p = Replay::recorded(keeper);
        let initial = p.skill_level(key);
        let mut old = p.clone();
        old.development.opening = Opening::Ordinary;
        let held = PositionalSkillCeilings::held_shares(&old, Replay::age(&old));
        old.development.blueprint = SkillBlueprint::project(&old.skills_to_array(), &held);
        let limit = PositionalSkillCeilings::for_player(&old, Replay::age(&old)).get(key);
        assert!((limit - ordinary).abs() < 0.001, "{key:?} {limit}");
        Replay::season(&mut old, key);
        assert_eq!(old.skill_level(key), initial);
        let target = SkillBlueprint::targets(
            &p.development.weights(&p),
            p.position(),
            p.player_attributes.potential_ability,
        )[key.idx()];
        assert!(target > initial);
        Replay::season(&mut p, key);
        assert!(p.skill_level(key) > initial && p.skill_level(key) <= target);
    }
}

#[test]
fn no_work_and_spent_potential_give_no_extra_credit() {
    for keeper in [false, true] {
        let mut p = Replay::recorded(keeper);
        let key = if keeper {
            SkillKey::GkHandling
        } else {
            SkillKey::Marking
        };
        let initial = p.skill_level(key);
        for week in 0..52 {
            p.process_development(Replay::start() + Duration::weeks(week));
        }
        assert_eq!(p.skill_level(key), initial);
        let mut full = Replay::recorded(keeper);
        let score = full.skills.calculate_ability_for_position(full.position());
        full.player_attributes.potential_ability = score;
        full.development.opening = Opening::Pending;
        full.draw_blueprint(Replay::start());
        assert_eq!(full.development.opening, Opening::Ordinary);
        Replay::season(&mut full, key);
        assert!(full.skills.calculate_ability_for_position(full.position()) <= score);
        let mut close = Replay::recorded(keeper);
        let pa = close
            .skills
            .calculate_ability_for_position(close.position())
            + 1;
        close.player_attributes.potential_ability = pa;
        Replay::season(&mut close, key);
        assert!(
            close
                .skills
                .calculate_ability_for_position(close.position())
                <= pa
        );
    }
    let mut above = Replay::recorded(false);
    above.skills.technical.marking = 19.;
    Replay::season(&mut above, SkillKey::Marking);
    assert_eq!(above.skills.technical.marking, 19.);
}

#[test]
fn setting_targets_for_a_weak_skill_cannot_give_a_free_point_or_reset_on_a_move() {
    let date = Replay::start();
    let mut skills = baseline_skills();
    skills.mental.decisions = 5.;
    skills.mental.aggression = 3.;
    skills.technical.passing = 5.;
    skills.technical.corners = 0.;
    let pos = PlayerPositionType::MidfielderCenter;
    let mut p = make_player(d(2008, 1, 15), pos, skills, 200, person_pro(20., 20.));
    let before = p.skills_to_array();
    let held = PositionalSkillCeilings::held_shares(&p, Replay::age(&p));
    let original = SkillBlueprint::project(&before, &held);
    p.draw_blueprint(date);
    let shape = p.development.blueprint;
    let targets = SkillBlueprint::targets(&shape.weights(), pos, 200);
    for key in [SkillKey::Passing, SkillKey::Decisions] {
        assert!(
            targets[key.idx()] >= 9.,
            "{key:?} target {}",
            targets[key.idx()]
        );
    }
    assert!(targets[SkillKey::Decisions.idx()] <= targets[SkillKey::Composure.idx()]);
    assert_eq!(targets[SkillKey::Corners.idx()], 0.);
    assert_eq!(targets[SkillKey::MatchReadiness.idx()], 0.);
    for key in [
        SkillKey::Aggression,
        SkillKey::Bravery,
        SkillKey::Determination,
        SkillKey::Flair,
        SkillKey::Leadership,
        SkillKey::WorkRate,
    ] {
        assert_eq!(shape.weights()[key.idx()], original.weights()[key.idx()]);
    }
    assert!((SkillBlueprint::score(pos, &targets) - 200.).abs() < 1.);
    assert_eq!(before, p.skills_to_array());
    let mut idle = p.clone();
    for week in 0..52 {
        idle.process_development(date + Duration::weeks(week));
    }
    assert_eq!(idle.skills.mental.decisions, 5.);
    assert_eq!(idle.skills.technical.passing, 5.);
    Replay::season(&mut p, SkillKey::Decisions);
    assert!(p.skills.mental.decisions > 5.);
    p.seed_development(date + Duration::weeks(53));
    assert_eq!(shape, p.development.blueprint);
}

#[test]
fn a_uniform_profile_and_an_exhausted_one_need_no_redistribution() {
    let pos = PlayerPositionType::MidfielderCenter;
    let p = make_player(
        d(2008, 1, 15),
        pos,
        baseline_skills(),
        200,
        person_pro(20., 20.),
    );
    let mut skills = p.skills_to_array();
    let held = [0.6; MaturationGroup::COUNT];
    let ca = p.skills.calculate_ability_for_position(pos);
    let shape = SkillBlueprint::project(&skills, &held);
    let physical = PhysicalPotential::new(&skills, 18.);
    assert_eq!(shape.fitted(&skills, pos, ca, &physical), shape);
    for x in skills.iter_mut().filter(|x| **x > 0.) {
        *x = 5.;
    }
    let flat = SkillBlueprint::project(&skills, &held);
    assert_eq!(
        flat.fitted(&skills, pos, 200, &PhysicalPotential::default()),
        flat
    );
}

#[test]
fn fitting_a_stalled_profile_preserves_order_identity_and_budget() {
    let pos = PlayerPositionType::Goalkeeper;
    let mut p = make_player(d(2005, 9, 15), pos, gk_skills(), 120, person_pro(14., 14.));
    p.skills.goalkeeping.reflexes = 5.;
    p.skills.goalkeeping.handling = 6.;
    p.skills.goalkeeping.kicking = 13.;
    p.skills.technical.corners = 0.;
    let held = [0.6, 0.44, 0.7, 0.9, 0.5];
    let values = p.skills_to_array();
    let pa = p.player_attributes.potential_ability;
    let original = SkillBlueprint::project(&values, &held);
    let at = |b: SkillBlueprint| SkillBlueprint::targets(&b.weights(), pos, pa);
    let physical = PhysicalPotential::new(&values, 21.);
    let fitted = original.fitted(&values, pos, pa, &physical);
    let targets = at(fitted);
    let reflexes = SkillKey::GkReflexes.idx();
    assert!(at(original)[reflexes] <= values[reflexes]);
    assert!(targets[reflexes] > values[reflexes]);
    assert_eq!(targets[SkillKey::Corners.idx()], 0.);
    assert_eq!(targets[SkillKey::MatchReadiness.idx()], 0.);
    assert!((SkillBlueprint::score(pos, &targets) - f32::from(pa)).abs() < 1.);
    let handling = SkillKey::GkHandling.idx();
    let kicking = SkillKey::GkKicking.idx();
    assert!(targets[kicking] > targets[handling] && targets[handling] >= targets[reflexes]);
    let mut specialist = values;
    specialist.swap(kicking, handling);
    let other =
        at(SkillBlueprint::project(&specialist, &held).fitted(&specialist, pos, pa, &physical));
    assert!(other[handling] > other[kicking]);
    assert_eq!(original, original.fitted(&values, pos, 1, &physical));
}

#[test]
fn sessions_and_games_share_a_rate_based_on_actual_skills_across_registration_and_july() {
    let date = d(2026, 6, 30);
    let pos = PlayerPositionType::MidfielderCenter;
    let mut p = make_player(
        d(2007, 1, 1),
        pos,
        baseline_skills(),
        200,
        person_pro(20., 20.),
    );
    let before = p.skills.ability_score_for_position(pos);
    let mut work = SessionWork::default();
    for key in SkillKey::ALL {
        work.practise(key, 1.);
    }
    let mut stale = p.clone();
    stale.player_attributes.current_ability = 200;
    for player in [&mut p, &mut stale] {
        player.on_training_session(&work, date);
    }
    assert_eq!(stale.skills_to_array(), p.skills_to_array());
    let first = p.skills.ability_score_for_position(pos);
    assert!(first > before && first < before + 4.);
    let trained = p.skills_to_array();
    p.seed_development(date);
    Replay::match_at(&mut p, date, 90.);
    assert_eq!(p.development.ledger.this_season().minutes(), 90.);
    assert_eq!(p.skills_to_array(), trained);
    let next = date.succ_opt().unwrap();
    p.seed_development(next);
    for _ in 0..10 {
        p.on_training_session(&work, next);
    }
    let gain = p.skills.ability_score_for_position(pos) - first;
    assert!(gain > 0. && gain < 0.1, "July gain {gain}");
    assert_eq!(p.development.ledger.this_season().minutes(), 0.);
    assert_eq!(p.development.ledger.last_season().minutes(), 90.);
}

#[test]
fn registration_and_plan_changes_do_not_rebase_the_opening() {
    use crate::{IndividualTrainingPlan, PlayerClubContract, SkillType, TrainingFocus};
    let mut at_home = Replay::recorded(false);
    let initial = at_home.development.opening.clone();
    assert!(matches!(initial, Opening::Ahead(_)));
    let mut moving = at_home.clone();
    for week in 0..65 {
        let day = Replay::start() + Duration::weeks(week);
        if week == 20 {
            moving.contract_loan =
                Some(PlayerClubContract::new_loan(100, d(2027, 7, 1), 10, 10, 20));
        } else if week == 48 {
            moving.contract_loan = None;
            moving.sold_from = Some((10, 100.));
        }
        for p in [&mut at_home, &mut moving] {
            Replay::practise(p, day, SkillKey::Marking);
            Replay::match_at(p, day.succ_opt().unwrap(), 90.);
        }
        if week == 48 {
            moving.seed_development(day);
        }
        assert_eq!(at_home.skills_to_array(), moving.skills_to_array());
        assert_eq!(at_home.development.ledger, moving.development.ledger);
        assert_eq!(
            at_home.development.allocation,
            moving.development.allocation
        );
        let date = day.succ_opt().unwrap();
        assert_eq!(
            moving.development_comparison(date),
            at_home.development_comparison(date)
        );
        if week < 47 {
            assert_eq!(
                moving.development_comparison(date).unwrap().0,
                Replay::start()
            );
        }
        for key in SkillKey::JUDGEMENT {
            let age = DateUtils::age_in_years(moving.birth_date, date);
            assert_eq!(
                PositionalSkillCeilings::for_player(&moving, age).get(key),
                PositionalSkillCeilings::for_player(&at_home, age).get(key)
            );
        }
        assert_eq!(moving.development.opening, initial);
        let age = DateUtils::age_in_years(moving.birth_date, day);
        let limit = |p: &Player| PositionalSkillCeilings::for_player(p, age).get(SkillKey::Marking);
        assert_eq!(limit(&at_home), limit(&moving));
    }
    let history = moving
        .development
        .ledger
        .between(
            &Default::default(),
            Replay::start(),
            Replay::start() + Duration::weeks(65),
        )
        .unwrap();
    assert_eq!(history.minutes(), 65. * 90.);
    moving.positions = positions(PlayerPositionType::DefenderRight);
    moving.individual_training = Some(IndividualTrainingPlan {
        player_id: moving.id,
        focus_areas: vec![TrainingFocus::SpecificSkill(SkillType::Crossing)],
        intensity_modifier: 1.,
        special_instructions: vec![],
        started: None,
    });
    let day = d(2027, 12, 1);
    Replay::practise(&mut moving, day, SkillKey::Crossing);
    assert_eq!(moving.development.opening, initial);
}

#[test]
fn a_missing_opening_is_observed_once_before_work_and_preserves_history() {
    let mut p = Replay::recorded(true);
    p.development.opening = Opening::Pending;
    let skills = p.skills_to_array();
    let football = p.development.football;
    let blueprint = p.development.blueprint;
    let old = p.development.ledger;
    p.draw_blueprint(Replay::start());
    assert_eq!(p.skills_to_array(), skills);
    assert_eq!(p.development.football, football);
    assert_eq!(p.development.blueprint, blueprint);
    assert_eq!(p.development.ledger, old);
    assert!(matches!(p.development.opening, Opening::Ahead(_)));
    let mut generated = make_player(
        d(2007, 1, 1),
        PlayerPositionType::Goalkeeper,
        gk_skills(),
        110,
        person_pro(14., 14.),
    );
    generated.begin_development(Replay::start());
    let saved = generated.development.opening.clone();
    assert_ne!(saved, Opening::Pending);
    Replay::season(&mut generated, SkillKey::GkReflexes);
    generated.begin_development(d(2027, 8, 1));
    assert_eq!(generated.development.opening, saved);
}

#[test]
fn the_adjustment_is_continuous_and_converges_on_the_mature_limit() {
    for (keeper, key, age) in [
        (true, SkillKey::GkHandling, 33.5),
        (false, SkillKey::Marking, 27.),
    ] {
        let p = Replay::recorded(keeper);
        let mut ordinary = p.clone();
        ordinary.development.opening = Opening::Ordinary;
        let ceiling = |p: &Player, age| PositionalSkillCeilings::for_player(p, age);
        let before = ceiling(&p, 21. - 1. / 365.).get(key);
        let after = ceiling(&p, 21.).get(key);
        assert!((before - after).abs() < 0.01);
        for at in [21., 25., 30., 35.] {
            let from = ceiling(&p, at);
            let base = ceiling(&ordinary, at);
            for k in SkillKey::JUDGEMENT {
                assert!(from.get(k) >= base.get(k) - 0.0001);
            }
            for k in [
                SkillKey::Determination,
                SkillKey::Aggression,
                SkillKey::Bravery,
                SkillKey::Flair,
                SkillKey::Leadership,
                SkillKey::WorkRate,
                SkillKey::Stamina,
                SkillKey::Acceleration,
            ] {
                assert_eq!(from.get(k), base.get(k));
            }
        }
        let mut mature = p.clone();
        regular(&mut mature);
        regular(&mut ordinary);
        assert!((ceiling(&mature, age).get(key) - ceiling(&ordinary, age).get(key)).abs() < 0.0001);
        assert!(ceiling(&mature, 37.).get(key) < ceiling(&mature, age).get(key));
    }
}

#[test]
fn established_players_can_still_develop_with_useful_football() {
    for age in [25, 31] {
        for (pos, skills, key) in [
            (
                PlayerPositionType::MidfielderCenter,
                baseline_skills(),
                SkillKey::Passing,
            ),
            (
                PlayerPositionType::Goalkeeper,
                gk_skills(),
                SkillKey::GkHandling,
            ),
        ] {
            let mut p = make_player(d(2026 - age, 8, 1), pos, skills, 106, person_pro(16., 16.));
            p.seed_development(Replay::start());
            let mut ordinary = p.clone();
            ordinary.development.opening = Opening::Ordinary;
            let initial = p.skill_level(key);
            let old = PositionalSkillCeilings::for_player(&ordinary, age as f32).get(key);
            assert!(old < initial, "{pos:?} age {age}: {old}");
            Replay::season(&mut p, key);
            assert!(p.skill_level(key) > initial, "{pos:?} age {age}");
            assert!(p.skills.calculate_ability_for_position(pos) <= 106);
        }
    }
}

#[test]
fn sessions_use_only_a_fraction_of_room_earned_through_football() {
    use crate::club::player::development::GrowthSource;
    for (pos, skills, key, family) in [
        (
            PlayerPositionType::DefenderCenter,
            baseline_skills(),
            SkillKey::Positioning,
            MaturationGroup::Mental,
        ),
        (
            PlayerPositionType::MidfielderCenter,
            baseline_skills(),
            SkillKey::Decisions,
            MaturationGroup::Mental,
        ),
        (
            PlayerPositionType::MidfielderCenter,
            baseline_skills(),
            SkillKey::Passing,
            MaturationGroup::Technical,
        ),
        (
            PlayerPositionType::Goalkeeper,
            gk_skills(),
            SkillKey::GkHandling,
            MaturationGroup::Goalkeeping,
        ),
    ] {
        let mut player = make_player(d(2007, 8, 1), pos, skills, 180, person_pro(14., 14.));
        player.draw_blueprint(Replay::start());
        let age = Replay::age(&player);
        let ordinary = PositionalSkillCeilings::without_football(&player, age).get(key);
        let mut last = ordinary;
        for share in [0., 0.4, 1.] {
            let mut p = player.clone();
            p.development.football.set(family, share);
            let bank = p.development.football;
            let training = PositionalSkillCeilings::for_training(&p, age).get(key);
            let full = PositionalSkillCeilings::for_player(&p, age).get(key);
            if share == 0. {
                assert_eq!(training, ordinary);
            } else {
                assert!(last < training && training < full);
            }
            last = training;
            let mut values = p.skills_to_array();
            values[key.idx()] = (ordinary + training) / 2.;
            p.skills.write_from_array(&values);
            let before = p.skill_level(key);
            let mut unrelated = p.clone();
            Replay::practise(&mut unrelated, Replay::start(), SkillKey::Tackling);
            assert_eq!(unrelated.skill_level(key), before);
            Replay::practise(&mut p, Replay::start(), key);
            let gain = p.skill_level(key) - before;
            assert_eq!(gain > 0., share > 0.);
            let record = p.development.ledger.this_season();
            assert_eq!(record.minutes(), 0.);
            assert_eq!(record.change(GrowthSource::Sessions, family), gain);
            assert_eq!(record.by_source(GrowthSource::Matches), 0.);
            assert_eq!(p.development.football, bank);
            assert!(p.skill_level(key) <= training);
            let after = p.skills_to_array();
            let history = p.development.ledger;
            Replay::match_at(&mut p, Replay::start() + Duration::weeks(1), 0.);
            assert_eq!(p.skills_to_array(), after);
            assert_eq!(p.development.ledger, history);
            assert_eq!(p.development.football, bank);
        }
    }
}

#[test]
fn secondary_opening_strengths_develop_more_slowly_and_converge() {
    let mut seen = [false; 2];
    for keeper in [false, true] {
        let p = Replay::recorded(keeper);
        let Opening::Ahead(start) = &p.development.opening else {
            panic!("expected opening strengths")
        };
        let shares = PositionalSkillCeilings::held_shares(&p, Replay::age(&p));
        let prices = PlayerSkills::ability_weights(p.position());
        let mean = prices.iter().sum::<f32>() / prices.iter().filter(|v| **v > 0.).count() as f32;
        for key in SkillKey::ALL {
            let i = key.idx();
            let value = p.skill_level(key);
            let held = shares[PositionalSkillCeilings::maturation_group(i) as usize];
            let target = (value + 1.).min(20.);
            // Isolate the ordinary delay and also check the actual keeper curve.
            let limit = |share| start.limit(i, share, 0., false, || target);
            if limit(held) == 0. {
                continue;
            }
            assert_eq!(limit(held), value);
            let mid = limit((held + 1.) / 2.);
            assert!(mid > value && mid < target);
            let secondary = prices[i] < mean;
            seen[usize::from(secondary)] = true;
            let share = (mid - value) / (target - value);
            if secondary {
                assert!(share < 0.25);
            } else {
                assert!((share - 0.5).abs() < 0.001);
            }
            assert!((limit(1.) - target).abs() < 0.0001);
            let actual = |share| start.limit(i, share, 0., keeper, || target);
            assert_eq!(actual(held), value);
            let adjusted = actual((held + 1.) / 2.);
            assert!(adjusted >= mid && adjusted < target);
            assert!((actual(1.) - target).abs() < 0.0001);
        }
    }
    assert!(seen.into_iter().all(|v| v));
}

#[test]
fn six_matches_reward_the_actual_position_only_with_minutes() {
    for (pos, skills, key) in [
        (
            PlayerPositionType::MidfielderCenter,
            baseline_skills(),
            SkillKey::FirstTouch,
        ),
        (
            PlayerPositionType::Goalkeeper,
            gk_skills(),
            SkillKey::GkReflexes,
        ),
    ] {
        let mut p = make_player(d(2007, 8, 1), pos, skills, 180, person_pro(14., 14.));
        regular(&mut p);
        p.draw_blueprint(Replay::start());
        let initial = p.skill_level(key);
        assert!(PositionalSkillCeilings::for_player(&p, 19.).get(key) >= initial + 1.);
        let mut unused = p.clone();
        for week in 0..6 {
            let day = Replay::start() + Duration::weeks(week);
            Replay::match_at(&mut p, day, 90.);
            Replay::match_at(&mut unused, day, 0.);
        }
        assert!(p.skill_level(key) >= initial + 0.01);
        assert_eq!(unused.skill_level(key), initial);
        assert_eq!(unused.development.ledger.this_season().minutes(), 0.);
    }
}

#[test]
fn keeper_judgement_with_a_known_mature_target() {
    let pos = PlayerPositionType::Goalkeeper;
    let mut p = make_player(d(2006, 8, 1), pos, gk_skills(), 156, person_pro(18., 18.));
    p.skills.mental.decisions = 12.;
    let key = SkillKey::Decisions;
    // A flat profile scores 156 precisely at 14.
    p.development.blueprint =
        SkillBlueprint::project(&[12.; SkillKey::ALL.len()], &[1.; MaturationGroup::COUNT]);
    let target = SkillBlueprint::targets(&p.development.weights(&p), pos, 156)[key.idx()];
    assert!((target - 14.).abs() < 0.0001);
    assert!(p.skills.calculate_ability_for_position(pos) <= 141);
    p.draw_blueprint(Replay::start());
    let mut ordinary = p.clone();
    ordinary.development.opening = Opening::Ordinary;
    let mut idle = p.clone();
    assert_eq!(p.skill_level(key), 12.);
    assert!(PositionalSkillCeilings::for_player(&ordinary, 20.).get(key) < 12.);
    Replay::season(&mut ordinary, key);
    assert!(PositionalSkillCeilings::for_player(&ordinary, 21.).get(key) < 12.);
    Replay::season(&mut p, key);
    assert!(
        p.skill_level(key) >= 12.1,
        "Decisions {}",
        p.skill_level(key)
    );
    assert_eq!(ordinary.skill_level(key), 12.);
    for week in 0..52 {
        idle.process_development(Replay::start() + Duration::weeks(week));
    }
    assert_eq!(idle.skill_level(key), 12.);
}

#[test]
fn judgement_is_available_at_the_same_rate_regardless_of_origin() {
    let p = Replay::recorded(true);
    let mut academy = p.clone();
    academy.generated = true;
    let mut recorded = p;
    let key = SkillKey::Decisions;
    Replay::season(&mut recorded, key);
    Replay::season(&mut academy, key);
    assert_eq!(recorded.skills_to_array(), academy.skills_to_array());
    assert_eq!(recorded.development.ledger, academy.development.ledger);
}

#[test]
fn experience_does_not_open_extra_practice_for_less_trainable_attributes() {
    let mut p = Replay::recorded(false);
    regular(&mut p);
    let age = Replay::age(&p);
    for key in [
        SkillKey::Aggression,
        SkillKey::Bravery,
        SkillKey::Determination,
        SkillKey::Flair,
        SkillKey::Leadership,
        SkillKey::WorkRate,
    ] {
        assert_eq!(
            PositionalSkillCeilings::for_training(&p, age).get(key),
            PositionalSkillCeilings::without_football(&p, age).get(key)
        );
    }
}

#[test]
fn a_midfielder_can_learn_while_losing_speed() {
    use crate::{IndividualTrainingPlan, TrainingFocus};
    let mut p = make_player(
        d(1999, 8, 1),
        PlayerPositionType::MidfielderCenter,
        baseline_skills(),
        175,
        person_pro(15., 15.),
    );
    regular(&mut p);
    p.draw_blueprint(Replay::start());
    let saved = p.development.opening.clone();
    p.individual_training = Some(IndividualTrainingPlan {
        player_id: p.id,
        focus_areas: vec![TrainingFocus::MentalDevelopment],
        intensity_modifier: 1.,
        special_instructions: vec![],
        started: None,
    });
    let key = SkillKey::Decisions;
    let start = p.skill_level(key);
    assert!(PositionalSkillCeilings::for_training(&p, 27.).get(key) > start + 1.);
    // Already at his speed target, so playing cannot fill an earlier deficit.
    p.skills.physical.pace = SkillBlueprint::targets(
        &p.development.weights(&p),
        p.position(),
        p.player_attributes.potential_ability,
    )[SkillKey::Pace.idx()];
    let speed = p.skills.physical.pace;
    let mut idle = p.clone();
    for week in 0..52 {
        let day = Replay::start() + Duration::weeks(week);
        Replay::practise(&mut p, day, key);
        if week < 34 {
            Replay::match_at(&mut p, day.succ_opt().unwrap(), 90.);
        }
        p.process_development(day);
        idle.process_development(day);
    }
    assert!(p.skill_level(key) > start);
    assert_eq!(idle.skill_level(key), start);
    assert!(p.skills.physical.pace < speed);
    assert_eq!(p.development.opening, saved);
}

#[test]
fn prepared_minutes_continue_to_count_for_keeping_after_other_families_mature() {
    use super::super::work::MatchPreparation;
    let mut history = MatchPreparation::default();
    let date = Replay::start();
    for _ in 0..50 {
        history.train(date, 1., 1.4);
    }
    history.play(date, 330., 1.);
    assert_eq!(history.experience(), 1.);
    let craft = history.keeper_experience();
    assert!(craft > 0. && craft < 1.);
    history.play(date, 30., 1.);
    assert_eq!(history.experience(), 1.);
    assert!(history.keeper_experience() > craft && history.keeper_experience() < 1.);
    history.play(date, 60., 1.);
    assert_eq!(history.experience(), 1.);
    assert!((history.keeper_experience() - 1.).abs() < 0.00001);
}

#[test]
fn relevant_work_is_required_for_all_eight_judgement_skills() {
    use crate::club::player::development::GrowthSource;
    let date = Replay::start();
    let mut p = make_player(
        d(2007, 8, 2),
        PlayerPositionType::MidfielderCenter,
        baseline_skills(),
        185,
        person_pro(14., 14.),
    );
    p.draw_blueprint(date);
    let initial = p.skills_to_array();
    let mut idle = p.clone();
    for week in 0..52 {
        idle.process_development(date + Duration::weeks(week));
    }
    for k in SkillKey::JUDGEMENT {
        assert_eq!(idle.skill_level(k), initial[k.idx()]);
        let mut trained = p.clone();
        Replay::practise(&mut trained, date, k);
        assert!(trained.skill_level(k) > initial[k.idx()], "{k:?}");
        assert_eq!(trained.development.football, p.development.football);
        for other in SkillKey::ALL {
            if k != other {
                assert_eq!(trained.skill_level(other), initial[other.idx()]);
            }
        }
        let ledger = trained.development.ledger.this_season();
        assert_eq!(ledger.minutes(), 0.);
        assert_eq!(
            ledger.by_source(GrowthSource::Sessions),
            trained.skill_level(k) - initial[k.idx()]
        );
    }
    let mut short = p.clone();
    Replay::match_at(&mut short, date, 25.);
    Replay::match_at(&mut p, date, 90.);
    for k in SkillKey::JUDGEMENT {
        assert!(
            p.skill_level(k) > short.skill_level(k) && short.skill_level(k) > initial[k.idx()],
            "{k:?}"
        );
    }
    for (career, minutes) in [(p, 90.), (short, 25.), (idle, 0.)] {
        let ledger = career
            .development
            .ledger
            .between(&Default::default(), date, date + Duration::weeks(52))
            .unwrap();
        assert_eq!(ledger.minutes(), minutes);
    }
}
