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
                senior_fixture: true,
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
fn academy_years_cannot_be_cashed_in_for_an_immediate_move_on_a_birthday() {
    let (mut p, mut s) = Review::blocked();
    p.birth_date = TestDate::on(2008, 7, 1);
    s.contract_days_left = 120;
    s.ambition = 20.0;
    s.access.cause = Some(Blockage::SeniorOmissions);
    s.access.fixtures = Some(30);
    s.access.eligible = 30;
    p.mind.career.history.waiting_days = 730;
    p.mind.career.history.failed_windows = 3;
    let day = TestDate::today();
    for offset in [-380, -8, -1, 0] {
        let now = day + Duration::days(offset);
        s.age = p.mind_situation(now, 0, "").age;
        assert_eq!(s.age >= 18, offset >= 0);
        let aim = Review::at(&mut p, &s, offset);
        assert_eq!(aim.reason, GoalKind::KeepImproving);
        assert!(!aim.accepts_placement());
        assert_eq!(aim.priority(), None);
        assert_eq!(p.extension_choice(now), Extension::Ordinary);
        let history = p.mind.career.history;
        assert_eq!((history.waiting_days, history.failed_windows), (0, 0));
        assert!(history.preference.is_none() && history.pending_window.is_none());
    }

    s.contract_days_left = 720;
    s.access.available = false;
    for week in 1..=15 {
        let now = day + Duration::weeks(week);
        p.mind.career.history.observe(9, now, s.access);
        p.review_objective(&s, now, 9);
    }
    assert_eq!(p.mind.career.history.waiting_days, 0);
    s.access.available = true;
    for week in 16..=29 {
        Review::at(&mut p, &s, 7 * week);
    }
    assert_eq!(p.mind.career.history.waiting_days, 91);
    assert_eq!(p.mind.career.objective.unwrap().action, Action::DiscussRole);
    assert!(p.mind.career.history.preference.is_none());
    let mut idle = p.clone();
    let mut without_games = s;
    without_games.access.cause = Some(Blockage::NoProgramme);
    without_games.access.fixtures = Some(0);
    assert!(Review::at(&mut idle, &without_games, 210).accepts_placement());
    for week in 30..=42 {
        Review::at(&mut p, &s, 7 * week);
    }
    assert!(p.mind.career.objective.unwrap().accepts_placement());
    assert!(p.mind.career.history.preference.is_some());
}

#[test]
fn a_leap_day_birthday_and_a_future_loan_do_not_advance_the_review() {
    use crate::PlayerClubContract;

    let (mut player, _) = Review::blocked();
    player.birth_date = TestDate::on(2008, 2, 29);
    let start = TestDate::on(2026, 3, 1);
    let end = TestDate::on(2026, 6, 30);
    player.contract_loan = Some(
        PlayerClubContract::new_loan(5000, end, 9, 90, 12)
            .starting_on(start)
            .with_loan_min_appearances(6),
    );
    let eve = start - Duration::days(1);
    assert_eq!(player.career_age(eve), 17);
    assert!(!player.has_senior_commitment(eve));
    assert!(!player.can_seek_football_move(eve));
    assert_eq!(player.career_age(start), 18);
    assert!(player.has_senior_commitment(start));
    assert!(!player.has_senior_commitment(end));
}

#[test]
fn a_young_regular_or_a_promised_starter_can_ask_for_an_explanation() {
    let (mut p, mut s) = Review::blocked();
    p.birth_date = TestDate::birth_on(TestDate::today(), 17);
    s.age = 17;
    s.access.cause = Some(Blockage::SeniorOmissions);
    p.mind.career.football.minutes = 7;
    assert_eq!(Review::at(&mut p, &s, 0).action, Action::SeekAssessment);
    p.record_promise(ManagerPromiseKind::StartingRole, TestDate::today(), 21);
    let aim = Review::at(&mut p, &s, 7);
    assert_eq!(aim.action, Action::DiscussRole);
    assert_eq!(aim.fallback, None);
    assert_eq!(Review::at(&mut p, &s, 28).action, Action::SeekAssessment);
    p.mind.career.football.starts_in_goal = 3;
    assert_eq!(Review::at(&mut p, &s, 35).action, Action::DiscussRole);
    p.mind.career.new_registration();
    assert_eq!(Review::at(&mut p, &s, 42).reason, GoalKind::KeepImproving);
    assert!(p.mind.career.history.preference.is_none());
}

#[test]
fn an_available_deputy_can_progress_from_clarification_to_a_career_review() {
    let (mut p, mut s) = Review::blocked();
    s.loyalty = 20.0;
    s.heart_club = 9;
    s.ambition = 3.0;
    s.access.cover = true;
    s.access.cause = Some(Blockage::SeniorOmissions);
    s.access.fixtures = Some(12);
    Review::at(&mut p, &s, 0);
    let decide = |p: &mut Player, s: &MindSituation, days| {
        p.mind.career.history.waiting_days = days;
        p.mind.career.objective = None;
        Review::at(p, s, 0)
    };
    assert_eq!(decide(&mut p, &s, 90).action, Action::DiscussRole);
    assert_eq!(decide(&mut p, &s, 180).reason, GoalKind::WinBackMyPlace);
    assert_eq!(decide(&mut p, &s, 365).reason, GoalKind::GoOutOnLoan);
    s.access.cover = false;
    s.ambition = 17.0;
    s.loyalty = 8.0;
    s.heart_club = 0;
    decide(&mut p, &s, 547);
    assert!(
        p.mind
            .career
            .history
            .preference
            .unwrap()
            .lower_division
            .is_none()
    );
    decide(&mut p, &s, 548);
    assert!(
        p.mind
            .career
            .history
            .preference
            .unwrap()
            .lower_division
            .is_some()
    );
    assert_eq!(decide(&mut p, &s, 730).action, Action::Move);
    decide(&mut p, &s, 1095);
    assert_eq!(p.mind.career.history.wait(), FootballWait::ReviewCareer);
    assert_eq!(
        Priorities::read(&p, &s).review_contract(&s),
        Extension::Decline
    );
    s.age = 36;
    s.ambition = 1.0;
    s.loyalty = 20.0;
    s.wage_standing = 1.0;
    assert_eq!(
        Priorities::read(&p, &s).review_contract(&s),
        Extension::OneYear
    );
    assert!(p.contract.is_some());
    s.starter_ratio = 0.9;
    s.appearances_tracked = 16;
    s.in_first_team = true;
    Review::at(&mut p, &s, 1);
    assert_eq!(p.mind.career.history.wait(), FootballWait::Recent);
}

#[test]
fn an_idle_calendar_and_a_cameo_cannot_create_or_erase_a_wait() {
    let (mut p, mut s) = Review::blocked();
    s.access.senior_fixture = false;
    s.access.settled = false;
    let day = TestDate::today();
    p.mind.career.history.observe(9, day, s.access);
    s.access.settled = true;
    Review::at(&mut p, &s, 7);
    s.days_to_main_window_close = 364;
    Review::at(&mut p, &s, 42);
    assert_eq!(
        (
            p.mind.career.history.waiting_days,
            p.mind.career.history.failed_windows
        ),
        (0, 0)
    );
    s.access.senior_fixture = true;
    for week in 7..=16 {
        Review::at(&mut p, &s, week * 7);
        Review::at(&mut p, &s, week * 7);
    }
    let h = &mut p.mind.career.history;
    assert_eq!(h.waiting_days, 70);
    h.played_senior_minutes(5);
    assert_eq!(h.waiting_days, 70);
    s.access.senior_fixture = false;
    s.access.team += 1;
    h.observe(9, day + Duration::weeks(17), s.access);
    assert_eq!(h.waiting_days, 70);
    for _ in 0..3 {
        h.played_senior_minutes(90);
    }
    assert!(h.waiting_days < 70);
    s.in_first_team = true;
    s.appearances_tracked = 10;
    s.starter_ratio = 0.7;
    Review::at(&mut p, &s, 126);
    assert_eq!(p.mind.career.history.waiting_days, 0);
    assert!(p.mind.career.history.unresolved.is_none());
}

#[test]
fn unavailability_and_a_real_internal_assignment_pause_the_clock() {
    let (mut p, mut s) = Review::blocked();
    Review::at(&mut p, &s, 0);
    let history = &mut p.mind.career.history;
    let date = TestDate::today();
    history.observe(9, date + Duration::days(7), s.access);
    s.access.available = false;
    history.observe(9, date + Duration::days(14), s.access);
    s.access.available = true;
    history.observe(9, date + Duration::days(21), s.access);
    s.access.internal = true;
    history.observe(9, date + Duration::days(28), s.access);
    assert_eq!(history.waiting_days, 7);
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
    use crate::club::player::mind::access::Obstacle;
    p.mind
        .career
        .history
        .stalled(Obstacle::Vacancy, TestDate::today());
    let mut permission = None;
    for (ability, potential) in [(25, 45), (25, 185), (110, 125), (110, 195), (185, 195)] {
        let mut candidate = p.clone();
        candidate.player_attributes.current_ability = ability;
        candidate.player_attributes.potential_ability = potential;
        Review::at(&mut candidate, &s, 7);
        let preference = candidate.mind.career.history.preference.unwrap();
        assert!(preference.lower_division.is_some());
        assert_eq!(*permission.get_or_insert(preference), preference);
    }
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
        started: None,
        fixture: None,
        last_fixture: None,
        senior_team: None,
        eligible: false,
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
fn a_failed_round_opens_a_lower_level_before_short_cover() {
    use crate::club::player::mind::access::Obstacle;
    use crate::club::player::mind::objective::loans::LoanDuty;
    use crate::club::player::transfer::LevelFloor;
    use crate::transfers::loan::{LoanTerm, PlacementRequest};
    use crate::transfers::pipeline::LoanOutReason;
    use crate::transfers::tests::kit::TestTeam;
    let (mut p, mut s) = Review::blocked();
    let day = TestDate::today();
    s.division_reputation = 8500;
    s.own_expected_start_share = 0.4;
    Review::at(&mut p, &s, 0);
    let first = p.mind.career.history.preference.unwrap();
    assert_eq!(first.lower_division, None);
    assert!(!first.short_cover);
    p.mind.career.history.stalled(Obstacle::Vacancy, day);
    let mut patient = p.clone();
    Review::at(&mut p, &s, 7);
    let choice = p.mind.career.history.preference.unwrap();
    assert!(choice.lower_division.is_some());
    assert_eq!(choice.alternative, None);
    let level = LevelFloor {
        standing: 9800.,
        tolerance: 1000.,
        plays_in: 9500.,
    };
    let term = LoanTerm {
        start: day + Duration::days(7),
        end: day + Duration::days(82),
    };
    assert_eq!(
        level
            .for_loan(Some(choice), LoanDuty::Starter, term)
            .below(8000.),
        0.
    );
    assert!(level.below(8000.) > 0.);
    assert_eq!(level.for_loan(None, LoanDuty::Starter, term), level);
    assert_eq!(level.for_loan(Some(choice), LoanDuty::Deputy, term), level);
    let late = LoanTerm {
        start: choice.expires + Duration::days(1),
        ..term
    };
    assert_eq!(level.for_loan(Some(choice), LoanDuty::Starter, late), level);
    p.mind.career.history.stalled(Obstacle::Vacancy, term.start);
    Review::at(&mut p, &s, 14);
    let team = TestTeam::new(1).build();
    let mut req = PlacementRequest::recommend(
        &team,
        &p,
        LoanOutReason::NeedsFirstTeamMinutes,
        day + Duration::days(14),
    )
    .unwrap();
    let cover = LoanTerm {
        start: day + Duration::days(14),
        ..term
    };
    assert!(req.approved(LoanDuty::InjuryCover, cover));
    assert!(req.approved(LoanDuty::Deputy, cover));
    assert!(!req.approved(
        LoanDuty::InjuryCover,
        LoanTerm {
            end: day + Duration::days(184),
            ..cover
        }
    ));
    req.owner_allows_alternatives = false;
    assert!(!req.approved(LoanDuty::Deputy, cover));
    assert!(req.preference.unwrap().considers(LoanDuty::Deputy, cover));
    s.ambition = 1.;
    s.loyalty = 20.;
    s.heart_club = 9;
    s.own_expected_start_share = 0.;
    Review::at(&mut patient, &s, 7);
    let strict = patient.mind.career.history.preference.unwrap();
    assert_eq!(strict.lower_division, None);
    assert!(!strict.short_cover);
}

#[test]
fn a_pending_bid_keeps_its_choice_without_extending_the_search() {
    use crate::PlayerStatusType;
    let (mut p, s) = Review::blocked();
    Review::at(&mut p, &s, 0);
    let choice = p.mind.career.history.preference.unwrap();
    for (days, status) in [(1, PlayerStatusType::Bid), (2, PlayerStatusType::Trn)] {
        let day = TestDate::today() + Duration::days(days);
        p.statuses.remove(PlayerStatusType::Bid);
        p.statuses.add(day, status);
        p.review_objective(&s, day, 9);
        assert_eq!(p.mind.career.history.preference, Some(choice));
    }
    let delivery = choice.expires + Duration::days(1);
    p.review_objective(&s, delivery, 9);
    assert_eq!(p.mind.career.history.preference, Some(choice));
    assert!(choice.expires < delivery);
}

#[test]
fn youth_starts_and_an_extension_do_not_resolve_a_missed_window() {
    let (mut p, mut s) = Review::blocked();
    let first = Review::at(&mut p, &s, 0);
    s.access.cause = None;
    s.access.eligible = 12;
    s.access.starts = 11;
    s.access.minutes = 990;
    s.access.team = 91;
    s.days_to_main_window_close = 364;
    p.contract.as_mut().unwrap().expiration += Duration::days(365);
    Review::at(&mut p, &s, 31);
    let history = p.mind.career.history;
    assert_eq!(history.unresolved, Some(first.chosen));
    assert_eq!(history.failed_windows, 1);
    assert_eq!(history.football.anywhere.unwrap().progress, 0);
    assert_eq!(history.home.team, 91);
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
