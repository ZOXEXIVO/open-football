use super::super::DevelopmentGroup;
use super::*;

#[test]
fn spending_groups_cover_the_registry_without_changing_training_or_maturity() {
    use DevelopmentGroup as G;
    use MaturationGroup as M;
    let mut count = [0; G::COUNT];
    for key in SkillKey::ALL {
        let Some(g) = G::of(key) else {
            assert_eq!(key, SkillKey::MatchReadiness);
            continue;
        };
        count[g as usize] += 1;
        let (practice, maturity) = match g {
            G::Technical => (SkillCategory::Technical, M::Technical),
            G::Goalkeeping => (SkillCategory::Goalkeeping, M::Goalkeeping),
            G::Judgement | G::OtherMental => (SkillCategory::Mental, M::Mental),
            G::Explosive => (SkillCategory::Physical, M::Explosive),
            G::StrengthAndStamina => (SkillCategory::Physical, M::Physical),
        };
        assert_eq!(SkillCategory::of(key.idx()), practice);
        assert_eq!(
            PositionalSkillCeilings::maturation_group(key.idx()),
            maturity
        );
        assert_eq!(g == G::Judgement, SkillKey::JUDGEMENT.contains(&key));
    }
    assert_eq!(count, [14, 13, 8, 6, 6, 2]);
    for (outfield, keeper) in [
        (SkillKey::Passing, SkillKey::GkPassing),
        (SkillKey::FirstTouch, SkillKey::GkFirstTouch),
    ] {
        assert_eq!(G::of(outfield), Some(G::Technical));
        assert_eq!(G::of(keeper), Some(G::Goalkeeping));
    }
}

struct Budget;

impl Budget {
    fn flat(value: f32, pa: u8) -> Player {
        let mut skills = baseline_skills();
        skills.write_from_array(&[value; SKILL_COUNT]);
        let mut p = make_player(
            d(2007, 1, 1),
            PlayerPositionType::MidfielderCenter,
            skills,
            pa,
            person_pro(14., 14.),
        );
        p.draw_blueprint(d(2026, 1, 1));
        p
    }

    fn spend(p: &mut Player, requests: &[(SkillKey, f64)]) {
        use super::super::allocation::Prices;
        let prices = Prices::new(p.position());
        let before = p.skills_to_array();
        let mut proposed = before;
        for &(key, amount) in requests {
            let i = key.idx();
            proposed[i] += (amount / prices.at(i)) as f32;
            assert!(proposed[i] <= 20.);
        }
        p.settle(before, proposed, GrowthSource::Sessions, d(2026, 1, 1));
        assert!(p.development.remaining().unwrap().iter().all(|v| *v >= 0.));
    }
}

#[test]
fn overspending_is_local_and_charges_the_rating_that_was_stored() {
    use SkillKey::*;
    let mut p = Budget::flat(10., 150);
    p.development.allocation.as_mut().unwrap().remaining = [2., 0., 3., 0., 1., 0.];
    let mut isolated = p.clone();
    Budget::spend(&mut isolated, &[(Decisions, 0.6)]);
    Budget::spend(&mut p, &[(Passing, 4.), (Decisions, 0.6)]);
    assert_eq!(p.skill_level(Decisions), isolated.skill_level(Decisions));
    let balance = p.development.remaining().unwrap();
    assert!(balance[0] < 0.0001 && (balance[2] - 2.4).abs() < 0.0001 && balance[4] == 1.);
    let score = p.skills.ability_score_for_position(p.position());
    assert!((score - 82.6).abs() < 0.0001);
    Budget::spend(&mut p, &[(Passing, 2.), (Decisions, 2.4)]);
    let final_amount = p.development.remaining().unwrap();
    assert_eq!(final_amount[0], balance[0]);
    assert!(final_amount[2] < 0.0001 && final_amount[4] == 1.);
    assert!((p.skills.ability_score_for_position(p.position()) - 85.).abs() < 0.0001);
}

#[test]
fn the_last_fraction_at_two_hundred_cannot_be_charged_twice() {
    use super::super::allocation::Prices;
    use SkillKey::*;
    let mut p = Budget::flat(309.2 / 19., 200);
    let prices = Prices::new(p.position());
    let room = 200. - prices.score(&p.skills_to_array());
    p.development.allocation.as_mut().unwrap().remaining = [room / 2., 0., room / 2., 0., 0., 0.];
    for key in [Passing, Decisions, Passing, Decisions] {
        Budget::spend(&mut p, &[(key, 0.5)]);
        assert!(prices.score(&p.skills_to_array()) <= 200.);
    }
    assert!(prices.score(&p.skills_to_array()) > 199.9999);
    assert_eq!(p.player_attributes.current_ability, 200);
}

#[test]
fn repricing_protects_the_other_six_points_even_after_switching_back() {
    use super::super::allocation::Prices;
    use super::super::settlement::Valuation;
    use SkillKey::*;
    let mut p = Budget::flat(10., 86);
    let date = d(2026, 1, 2);
    let opening = p.position();
    let balance = [0., 6., 4., 0., 0., 0.];
    p.development.allocation.as_mut().unwrap().remaining = balance;
    p.positions = positions(PlayerPositionType::Goalkeeper);
    p.seed_development(date);
    assert_eq!(p.development.remaining(), Some(balance));
    let a = p.development.allocation.as_ref().unwrap();
    let valuation = Valuation::of(a, p.position(), 86);
    assert!((valuation.fraction - 0.6).abs() < 0.0001);
    assert_eq!(a.prices.at(GkReflexes.idx()), 0.);
    assert!(valuation.price(GkReflexes.idx()) > 0.);
    Budget::spend(&mut p, &[(Decisions, 1.2)]);
    assert!((p.development.remaining().unwrap()[2] - 2.).abs() < 0.0001);
    Budget::spend(&mut p, &[(Decisions, 3.)]);
    let score = Prices::new(p.position()).score(&p.skills_to_array());
    assert!((score - 82.4).abs() < 0.0001);
    let rest = p.development.remaining().unwrap();
    assert!(rest[2] < 0.0001 && rest[1] == 6.);
    for pos in [opening, PlayerPositionType::Goalkeeper, opening] {
        p.positions = positions(pos);
        p.begin_development(date);
        assert_eq!(p.development.remaining(), Some(rest));
        assert_eq!(p.player_attributes.potential_ability, 86);
    }
}

#[test]
fn imports_over_the_limit_retain_their_ratings_without_positive_growth() {
    let mut p = Budget::flat(12., 80);
    let before = p.skills_to_array();
    let mut proposed = before;
    proposed[SK_PASSING] += 1.;
    proposed[SK_CORNERS] += 1.;
    p.settle(before, proposed, GrowthSource::Sessions, d(2026, 1, 1));
    assert_eq!(p.skills_to_array(), before);
    assert_eq!(p.player_attributes.current_ability, 80);
    assert_eq!(p.player_attributes.potential_ability, 80);
    assert!(p.skills.calculate_ability_for_position(p.position()) > 80);
}

#[test]
fn a_common_proposal_reports_pace_and_lifetime_limits_separately() {
    use super::super::settlement::Settlement;
    let mut p = Budget::flat(10., 150);
    let pos = p.position();
    let before = p.skills_to_array();
    let date = d(2026, 1, 1);
    let mut proposed = before;
    let a = p.development.allocation.as_mut().unwrap();
    for i in [SK_PASSING, SK_DECISIONS] {
        proposed[i] += (0.2 / a.prices.at(i)) as f32;
    }
    a.pace[0].last = Some(date);
    a.pace[0].available = 0.05;
    let mut event = Settlement::new(a, pos, 150, 80.);
    let settled = event.limit(
        a,
        &before,
        &proposed,
        GrowthSource::Sessions,
        Some((date, 1.)),
    );
    event.charge(a, &settled);
    assert!((event.groups[0].charged - 0.05).abs() < 0.0001);
    assert!((event.groups[2].charged - 0.2).abs() < 0.0001);
    assert!(event.groups[0].paced() && !event.groups[2].paced());
    a.remaining[0] = 0.;
    a.remaining[2] = 2.4;
    let mut next = Settlement::new(a, pos, 150, 80.);
    let stopped = next.limit(
        a,
        &settled,
        &proposed,
        GrowthSource::Sessions,
        Some((date, 1.)),
    );
    next.charge(a, &stopped);
    assert_eq!(stopped, settled);
    assert!(next.groups[0].paced() && next.groups[0].before == 0.);
    assert!(!next.over && !next.at_limit);
    assert_eq!(next.groups[2].after, 2.4);
}

#[test]
fn existing_history_protects_layoff_and_divides_pace_credit_once() {
    use super::super::SkillBlueprint;
    use super::super::work::DevelopmentPace;
    let date = d(2026, 6, 30);
    let mut p = make_player(
        d(2007, 6, 1),
        PlayerPositionType::MidfielderCenter,
        baseline_skills(),
        180,
        person_pro(14., 14.),
    );
    p.development.football.set(MaturationGroup::Mental, 0.43);
    p.on_training_session(&passing_work(0.01), date);
    p.development.allocation = None;
    p.development.pace = DevelopmentPace {
        last: Some(date),
        available: 0.72,
        saturated: false,
    };
    p.development
        .layoff
        .record(MaturationGroup::Explosive, 0.02);
    let before = p.clone();
    p.seed_development(date);
    let a = p.development.allocation.as_ref().unwrap();
    let expected = SkillBlueprint::ZERO + (p.skills.physical.pace - SkillBlueprint::ZERO) / 0.98;
    assert_eq!(a.high[SK_PACE], expected);
    assert!(a.pace.iter().all(|credit| credit.last == Some(date)));
    assert!((a.pace.iter().map(|x| x.available).sum::<f64>() - 0.72).abs() < 0.00001);
    assert_eq!(
        before.development_comparison(date),
        p.development_comparison(date)
    );
    let history = p.development.allocation.clone();
    p.begin_development(date.succ_opt().unwrap());
    assert_eq!(p.development.allocation, history);
    assert_eq!(p.development.physical, before.development.physical);
    assert_eq!(p.development.ledger, before.development.ledger);
    assert_eq!(p.development.football, before.development.football);
    assert_eq!(p.skills_to_array(), before.skills_to_array());
}

#[test]
fn positive_attainable_demand_is_scaled_only_when_needed() {
    use super::super::allocation::{Allocation, Prices};
    use SkillKey::*;
    let prices = Prices::new(PlayerPositionType::Goalkeeper);
    let mut opening = [6.; SKILL_COUNT];
    let mut targets = opening;
    for (k, cost) in [(GkReflexes, 6.), (Decisions, 4.)] {
        targets[k.idx()] += (cost / prices.at(k.idx())) as f32;
    }
    targets[Pace.idx()] = 3.;
    targets[Passing.idx()] = 20.;
    targets[FirstTouch.idx()] = 20.;
    targets[MatchReadiness.idx()] = 20.;
    opening[GkHandling.idx()] = 0.;
    let amounts = Allocation::reserve(&opening, &targets, prices, 8.);
    for (actual, expected) in amounts.into_iter().zip([0., 4.8, 3.2, 0., 0., 0.]) {
        assert!((actual - expected).abs() < 0.0001);
    }
    let full = Allocation::reserve(&opening, &targets, prices, 150.);
    assert!((full.iter().sum::<f64>() - 10.).abs() < 0.0001);
    assert_eq!(Allocation::reserve(&opening, &targets, prices, 0.), [0.; 6]);
}

#[test]
fn both_ends_of_the_display_scale_use_unrounded_room() {
    use super::super::allocation::Prices;
    let pos = PlayerPositionType::MidfielderCenter;
    for (rating, pa) in [
        (4., 200),
        ((199.2 + 110.) / 19., 200),
        ((199.6 + 110.) / 19., 200),
        (10., 80),
        (12., 80),
    ] {
        let mut skills = baseline_skills();
        skills.write_from_array(&[rating; SKILL_COUNT]);
        let mut p = make_player(d(2008, 1, 1), pos, skills, pa, person_pro(14., 14.));
        p.draw_blueprint(d(2026, 1, 1));
        let raw = Prices::new(pos).score(&p.skills_to_array());
        let room: f64 = p.development.remaining().unwrap().iter().sum();
        if raw.round() >= f64::from(pa) {
            assert_eq!(room, 0.);
        } else {
            assert!(room > 0. && raw + room <= f64::from(pa) + 1e-8);
            if raw < 1. {
                assert!(room > 199., "{room}");
            }
        }
        let a = p.development.allocation.as_ref().unwrap();
        let physical: f64 = (SK_ACCELERATION..SK_MATCH_READINESS)
            .map(|i| a.prices.at(i) * f64::from((p.development.physical.limit(i) - rating).max(0.)))
            .sum();
        assert!(a.initial[4] + a.initial[5] <= physical + 1e-6);
    }
}

#[test]
fn a_focus_refits_only_its_groups_and_cannot_reopen_potential() {
    use crate::{IndividualTrainingPlan, SkillType, TrainingFocus};
    use DevelopmentGroup as G;
    use SkillKey::*;
    let date = d(2026, 8, 1);
    let mut p = make_player(
        d(2008, 8, 1),
        PlayerPositionType::MidfielderCenter,
        baseline_skills(),
        180,
        person_pro(18., 18.),
    );
    p.draw_blueprint(date);
    let targets = p.development.targets(&p);
    let limits = PositionalSkillCeilings::for_player(&p, 21.);
    let session = PositionalSkillCeilings::for_training(&p, 21.);
    let initial = p.development.allocation.clone();
    for (focus, groups, key) in [
        (
            TrainingFocus::SpecificSkill(SkillType::Dribbling),
            vec![G::Technical],
            Dribbling,
        ),
        (
            TrainingFocus::MentalDevelopment,
            vec![G::Judgement],
            Decisions,
        ),
        (
            TrainingFocus::FitnessBuilding,
            vec![G::Explosive, G::StrengthAndStamina],
            Stamina,
        ),
    ] {
        p.individual_training = Some(IndividualTrainingPlan {
            player_id: p.id,
            focus_areas: vec![focus],
            intensity_modifier: 1.,
            special_instructions: vec![],
            started: Some(date),
        });
        let proposed = p.development.targets(&p);
        let full = PositionalSkillCeilings::for_player(&p, 21.);
        let practice = PositionalSkillCeilings::for_training(&p, 21.);
        for k in SkillKey::ALL {
            if G::of(k).is_some_and(|g| groups.contains(&g)) {
                continue;
            }
            assert_eq!(targets[k.idx()], proposed[k.idx()]);
            assert_eq!(limits.get(k), full.get(k));
            assert_eq!(session.get(k), practice.get(k));
        }
        assert!(
            proposed[key.idx()] > targets[key.idx()],
            "{key:?} {} {}",
            proposed[key.idx()],
            targets[key.idx()]
        );
        p.individual_training = None;
        assert_eq!(targets, p.development.targets(&p));
        assert_eq!(p.development.allocation, initial);
    }
}
