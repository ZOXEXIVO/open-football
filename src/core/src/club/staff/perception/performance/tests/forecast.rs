use super::*;
use crate::StaffStub;
use crate::club::staff::perception::{CoachEye, EstimationContext, PotentialEstimator};
use PlayerPositionType::DefenderLeft;
use chrono::Duration;
use std::sync::Arc;

impl Fixtures {
    fn period(p: &mut Player, day: NaiveDate, grade: f32, rep: u16, youth: bool) {
        for week in 0..8 {
            let mut r = Self::game(DefenderLeft, day - Duration::days(5 * week), grade, rep);
            let line = r.performance.as_mut().unwrap();
            line.pressures = [
                if grade > 7.3 {
                    8
                } else if grade < 6.0 {
                    1
                } else {
                    4
                },
                10,
            ];
            if youth {
                Self::youth(&mut r);
            }
            p.statistics.add_appearance_evidence(r);
        }
    }

    fn prospect(age: u8) -> Player {
        TestPlayer::new(401)
            .on(Self::at(28))
            .age(age)
            .position(DefenderLeft)
            .build()
    }

    fn public(p: &Player, date: NaiveDate) -> RoleAssessment {
        RoleAssessment::read(
            p,
            DefenderLeft,
            TacticalDuty::Defend,
            FootballObserver::Public,
            date,
        )
    }
}

#[test]
fn separate_periods_survive_breaks_and_credit_real_progress_even_late() {
    let date = Fixtures::at(28);
    for gap in [40, 160] {
        let read = |grade, rep| {
            let mut p = Fixtures::prospect(31);
            Fixtures::period(&mut p, date - Duration::days(gap), 6.6, 7000, false);
            Fixtures::period(&mut p, date, grade, rep, false);
            Fixtures::public(&p, date)
        };
        let flat = read(6.6, 7000);
        let rise = read(7.5, 7000);
        let step = read(6.6, 9000);
        let easier = read(7.0, 3000);
        for r in [flat, rise, step, easier] {
            let now = r.for_shirt().unwrap();
            let peak = r.projection().unwrap();
            assert!(peak.level >= now.level);
            assert_ne!(peak.confidence, now.confidence);
        }
        assert!(flat.supported_growth() < 0.01 && easier.supported_growth() < 0.01);
        assert!(rise.supported_growth() > 2.0 && step.supported_growth() > 0.0);
    }
}

#[test]
fn youth_can_forecast_an_exceptional_peak_then_lose_it() {
    let date = Fixtures::at(28);
    let mut p = Fixtures::prospect(17);
    Fixtures::period(&mut p, date - Duration::days(40), 5.6, 700, true);
    Fixtures::period(&mut p, date, 8.35, 700, true);
    let high = Fixtures::public(&p, date);
    assert!(
        high.for_shirt().unwrap().level < 100.0 && high.projection().unwrap().level > 175.0,
        "{high:?}"
    );
    let later = date + Duration::days(40);
    Fixtures::period(&mut p, later, 5.4, 700, true);
    let low = Fixtures::public(&p, later);
    assert!(
        low.trend.unwrap().level < 0.0
            && low.for_shirt().unwrap().level < high.for_shirt().unwrap().level
    );
    assert_eq!(
        low.projection().unwrap().level,
        low.for_shirt().unwrap().level
    );
}

#[test]
fn one_reversal_moves_form_more_and_absence_erodes_confidence() {
    let date = Fixtures::at(28);
    let mut p = Fixtures::prospect(24);
    Fixtures::period(&mut p, date - Duration::days(45), 6.4, 6500, false);
    let low = Fixtures::public(&p, date);
    Fixtures::period(&mut p, date, 7.8, 6500, false);
    let high = Fixtures::public(&p, date);
    assert!(high.for_shirt().unwrap().level > low.for_shirt().unwrap().level);
    let next = date + Duration::days(5);
    p.statistics
        .add_appearance_evidence(Fixtures::game(DefenderLeft, next, 5.1, 6500));
    let dipped = Fixtures::public(&p, next);
    let drop = high.for_shirt().unwrap().level - dipped.for_shirt().unwrap().level;
    assert!(drop > 0.0 && drop < high.form.unwrap().level - dipped.form.unwrap().level);
    let idle = Fixtures::public(&p, next + Duration::days(180));
    assert!(idle.for_shirt().unwrap().confidence < dipped.for_shirt().unwrap().confidence);
    assert!((idle.established.unwrap().level - dipped.established.unwrap().level).abs() < 0.01);
    assert!(idle.projection().unwrap().confidence < dipped.projection().unwrap().confidence);
}

#[test]
fn priorities_familiarity_and_judgement_are_independent() {
    let date = Fixtures::at(28);
    let mut p = Fixtures::prospect(19);
    Fixtures::period(&mut p, date, 5.9, 6000, false);
    for row in Arc::make_mut(p.statistics.appearances.as_mut().unwrap()) {
        row.performance.as_mut().unwrap().chances_created = 5;
    }
    let public = Fixtures::public(&p, date);
    let mut a = CoachProfile::neutral();
    a.perception_lens.creativity_focus = 0.0;
    let mut b = a.clone();
    b.perception_lens.creativity_focus = 1.0;
    let observe =
        |profile: &CoachProfile| public.observed_by(FootballObserver::External(profile), p.id);
    assert!(observe(&a).for_shirt().unwrap().level < observe(&b).for_shirt().unwrap().level);
    assert_eq!(
        observe(&b),
        Fixtures::read(&p, TacticalDuty::Defend, FootballObserver::External(&b))
    );
    assert_eq!(public, Fixtures::public(&p, date));
    let original = observe(&a);
    a.potential_accuracy = 1.0;
    assert_eq!(original.for_shirt(), observe(&a).for_shirt());
    assert!(
        original.projection().unwrap().confidence < observe(&a).projection().unwrap().confidence
    );
    let estimate = |count| {
        PotentialEstimator::estimate_from_profile(
            &p,
            &b,
            &EstimationContext {
                observation_count: count,
                ..Default::default()
            },
            date,
        )
    };
    assert!(estimate(32).uncertainty < estimate(0).uncertainty);
}

#[test]
fn guesses_do_not_establish_a_peak_and_training_is_private() {
    let mut p = Fixtures::prospect(17);
    let date = Fixtures::at(28);
    let mut coach = StaffStub::build();
    coach.id = 12;
    let ctx = coach.mind_context(date, 12);
    coach
        .mind
        .form_judgement(ActorRef::player(p.id), 0.38, 0.82, &ctx);
    let mut successor = StaffStub::build();
    successor.id = 14;
    let view = |p: &Player, s: &Staff| CoachEye::ratings(p, s, Some(12), Some(21), date);
    let first = view(&p, &coach);
    assert_ne!(first, view(&p, &successor));
    assert!(first.1.unwrap().confidence == 0.0);
    assert_eq!(
        CoachEye::read(&p, &coach, &EstimationContext::default(), date),
        0
    );
    let public = Fixtures::public(&p, date);
    for i in 0..18 {
        let session = Fixtures::session(
            DefenderLeft,
            date - Duration::days(i),
            if i < 9 { 15.0 } else { 8.0 },
        );
        p.training_history.record_session(&session);
    }
    assert!(view(&p, &successor).1.unwrap().confidence > 0.0);
    assert_eq!(public, Fixtures::public(&p, date));
    assert_eq!(
        public,
        Fixtures::read(
            &p,
            TacticalDuty::Defend,
            FootballObserver::External(&CoachProfile::neutral())
        )
    );
    assert_eq!(CoachEye::ratings(&p, &coach, None, None, date), first);
    p.statistics
        .add_appearance_evidence(Fixtures::game(DefenderLeft, date, 6.6, 6000));
    assert_eq!(PotentialEstimator::observable_ceiling(&p, date), 0);
    Fixtures::period(&mut p, date, 6.6, 6000, false);
    let flat = PotentialEstimator::estimate(Fixtures::public(&p, date));
    assert!(flat.estimated_potential > 0 && flat.upside_gap == 0);
}
