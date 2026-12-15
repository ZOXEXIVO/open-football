use super::*;
use crate::PlayerPositionType::Goalkeeper;
use crate::club::player::mind::access::{CareerAccess, RoleTrial};
use crate::transfers::tests::kit::{TestDate, TestPlayer};

struct Review;

impl Review {
    fn blocked() -> (Player, MindSituation) {
        let p = TestPlayer::new(1)
            .position(Goalkeeper)
            .age(24)
            .contract_until(30_000, TestDate::on(2030, 6, 30))
            .build();
        let s = MindSituation {
            access: CareerAccess {
                club: 9,
                team: 90,
                available: true,
                settled: true,
                cause: Some(Blockage::NoProgramme),
                fixtures: Some(0),
                ..Default::default()
            },
            days_at_club: 185,
            age: 24,
            ambition: 16.0,
            loyalty: 8.0,
            in_first_team: false,
            contract_days_left: 900,
            days_to_main_window_close: 30,
            ..Default::default()
        };
        (p, s)
    }

    fn at(p: &mut Player, s: &MindSituation, days: i64) -> Objective {
        let date = TestDate::today() + Duration::days(days);
        p.mind.career.history.observe(9, date, s.access);
        p.review_objective(s, date, 9);
        let aim = p.mind.career.objective.unwrap();
        assert!(aim.review > date);
        aim
    }
}

#[test]
fn private_ratings_and_club_instructions_cannot_choose_his_objective() {
    let (mut p, s) = Review::blocked();
    let mut other = p.clone();
    p.player_attributes.current_ability = 109;
    other.player_attributes.current_ability = 110;
    other.player_attributes.potential_ability = 190;
    other.reconcile_ownership(9, TestDate::today());
    assert_eq!(Review::at(&mut p, &s, 0), Review::at(&mut other, &s, 0));
}

#[test]
fn the_same_bench_can_be_a_job_or_a_reason_to_leave() {
    let (mut p, mut s) = Review::blocked();
    s.in_first_team = true;
    s.access.cause = Some(Blockage::SeniorOmissions);
    s.access.fixtures = Some(8);
    s.access.cover = true;
    s.starter_ratio = 0.0;
    s.appearances_tracked = 12;
    s.own_expected_start_share = 0.65;
    let aim = Review::at(&mut p, &s, 0);
    assert_eq!(aim.action, Action::SeekPlacement);
    assert_eq!(aim.reason, GoalKind::WinBackMyPlace);
    assert_eq!(aim.measure, Measure::Starts(Goalkeeper));
    assert_eq!(aim.fallback, Some(Action::Move));
    assert_eq!(Review::at(&mut p, &s, 7), aim);
    s.loyalty = 20.0;
    s.ambition = 2.0;
    s.heart_club = 9;
    s.coaching_ceiling = 17.0;
    let cover = Review::at(&mut p, &s, 14);
    assert_eq!(cover.action, Action::Settle);
    assert_eq!(cover.reason, GoalKind::StayAtThisClub);
    assert_eq!(cover.request(), None);
    assert_eq!(cover.priority(), None);
    assert!(p.extension_supported(TestDate::today() + Duration::days(14)));
    s.access.cover = false;
    assert_ne!(Review::at(&mut p, &s, 21).action, Action::Settle);
}

#[test]
fn a_regular_can_concentrate_on_promotion_and_reconsider_after_displacement() {
    let (mut p, mut s) = Review::blocked();
    s.in_first_team = true;
    s.access.cause = None;
    s.starter_ratio = 0.8;
    s.appearances_tracked = 15;
    assert_eq!(Review::at(&mut p, &s, 0).request(), None);
    s.promotion_until = Some(TestDate::today() + Duration::days(60));
    assert_eq!(Review::at(&mut p, &s, 7).action, Action::FinishCampaign);
    s.starter_ratio = 0.0;
    s.access.cause = Some(Blockage::SeniorOmissions);
    assert_eq!(Review::at(&mut p, &s, 14).action, Action::SeekPlacement);
    s.access.trial = Some(RoleTrial {
        position: Goalkeeper,
        until: TestDate::today() + Duration::days(50),
        eligible_at_start: 15,
        starts: 0,
        minutes: 0,
    });
    assert_eq!(
        Review::at(&mut p, &s, 21).action,
        Action::TryRole(Goalkeeper)
    );
}

#[test]
fn only_elapsed_main_windows_count_even_without_a_single_league_row() {
    let (mut p, mut s) = Review::blocked();
    assert_eq!(Review::at(&mut p, &s, 0).action, Action::SeekPlacement);
    s.days_to_main_window_close = 364;
    assert_eq!(Review::at(&mut p, &s, 31).action, Action::SeekPlacement);
    Review::at(&mut p, &s, 31);
    assert_eq!(p.mind.career.history.failed_windows, 1);
    s.days_to_main_window_close = 220;
    s.access.minutes = 7;
    s.access.eligible = 10;
    Review::at(&mut p, &s, 175);
    assert_eq!(p.mind.career.history.failed_windows, 1);
    s.days_to_main_window_close = 364;
    assert_eq!(Review::at(&mut p, &s, 396).action, Action::Move);
    assert_eq!(p.mind.career.history.failed_windows, 2);
    s.access.cover = true;
    s.loyalty = 20.0;
    s.ambition = 1.0;
    assert_eq!(Review::at(&mut p, &s, 403).action, Action::Settle);
    assert_eq!(p.mind.career.history.failed_windows, 2);
}

#[test]
fn even_a_loyal_deputy_reconsiders_during_his_first_idle_season() {
    let (mut p, mut s) = Review::blocked();
    s.loyalty = 20.0;
    s.heart_club = 9;
    s.ambition = 3.0;
    s.access.cause = Some(Blockage::SeniorOmissions);
    s.access.cover = true;
    s.access.fixtures = Some(12);
    s.starter_ratio = 0.0;
    s.appearances_tracked = 6;
    s.in_first_team = true;
    assert_eq!(Review::at(&mut p, &s, 0).action, Action::Settle);
    for week in 1..=34 {
        s.access.eligible = 6 + week;
        s.days_to_main_window_close = 300 - week * 7;
        Review::at(&mut p, &s, i64::from(week) * 7);
    }
    let aim = p.mind.career.objective.unwrap();
    assert!(matches!(aim.action, Action::SeekPlacement | Action::Move));
    assert!(aim.request().is_some());
}

#[test]
fn expiry_can_bring_forward_a_permanent_search_and_recovery_cannot_spend_an_attempt() {
    let (mut p, mut s) = Review::blocked();
    Review::at(&mut p, &s, 0);
    s.access.available = false;
    s.access.cause = None;
    s.days_to_main_window_close = 364;
    let date = TestDate::today() + Duration::days(31);
    p.review_objective(&s, date, 9);
    assert_eq!(p.mind.career.history.failed_windows, 0);
    s.access.available = true;
    s.access.cause = Some(Blockage::NoProgramme);
    s.contract_days_left = 100;
    assert_eq!(Review::at(&mut p, &s, 42).action, Action::Move);
    assert_eq!(p.mind.career.history.failed_windows, 0);
}
