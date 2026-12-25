use super::*;
use crate::club::player::statistics::TestDisplay;
use crate::club::player::training::observation::TrainingPlace;
use crate::club::player::training::{DrillReport, SessionReport};
use crate::club::staff::coach::projection::ArrivalCandidate;
use crate::club::staff::perception::AbilityEstimator;
use crate::transfers::LoanOutReason;
use crate::transfers::tests::kit::{TestClub, TestDate, TestPlayer, TestTeam};
use crate::{StaffClubContract, StaffPosition, StaffStatus, StaffStub};

struct Trip;

#[test]
fn match_watches_reserve_the_actual_games_and_protect_unknown_dates() {
    use crate::club::team::fitness::fixture_window::FixtureRun;
    use crate::transfers::pipeline::ScoutMatchAssignment;
    use crate::transfers::tests::kit::TestCountry;
    let (mut buyer, origin, first) = Trip::setup();
    let day = first.invited;
    let date = first.scheduled;
    buyer.transfer_plan.loan_visits.clear();
    buyer
        .transfer_plan
        .scout_match_assignments
        .push(ScoutMatchAssignment {
            scout_staff_id: first.observer,
            target_team_id: 55,
            target_club_id: 5,
            linked_assignment_ids: vec![11],
            last_attended: None,
        });
    let mut watched = TestClub::new(5)
        .teams(vec![TestTeam::new(55).club_id(5).build()])
        .build();
    let window = &mut watched.teams.teams[0].fixture_window;
    window.refreshed = Some(day);
    let fixtures = [0, 7, 14, 21].map(|n| date + Duration::days(n));
    window.development = FixtureRun::dated(&fixtures, &[], 0.1);
    window.domestic = FixtureRun::dated(&[date + Duration::days(2)], &[], 0.7);
    window.continental = FixtureRun::dated(&[date + Duration::days(3)], &[], 0.7);
    let world = TestCountry::new(1)
        .clubs(vec![buyer.clone(), watched])
        .build();
    let diary = ScoutFixtures::for_club(&world, buyer.id, day);
    for (days, free) in [
        (0, false),
        (1, true),
        (2, false),
        (3, false),
        (20, true),
        (21, false),
        (22, false),
    ] {
        assert_eq!(
            diary.free(
                &buyer.transfer_plan,
                first.observer,
                date + Duration::days(days)
            ),
            free
        );
    }
    let stale = ScoutFixtures::for_club(&world, buyer.id, day + Duration::days(2));
    assert!(!stale.free(
        &buyer.transfer_plan,
        first.observer,
        date + Duration::days(4)
    ));
    assert!(!first.clone().book(&diary, &mut buyer, 85).accepted());
    let p = origin.players.find(first.player).unwrap();
    let later = first.later_drill(&diary, &buyer, p, &origin).unwrap();
    assert!(
        later.scheduled > date && diary.free(&buyer.transfer_plan, later.observer, later.scheduled)
    );
    assert!(later.book_free(&diary, &mut buyer));
    assert_eq!(buyer.transfer_plan.scout_match_assignments.len(), 1);
    assert_eq!(buyer.transfer_plan.loan_visits.len(), 1);
}

impl VisitBooking {
    fn accepted(&self) -> bool {
        !matches!(self, Self::Deferred(_))
    }
}

impl LoanVisit {
    pub(crate) fn deliver_for_test(&self, player: &mut Player, execution: f32) {
        let mut row = Trip::session(self);
        row.drill.as_mut().unwrap().execution = execution;
        player.training_history.record_session(&row);
    }
}

impl Trip {
    fn setup() -> (Club, Team, LoanVisit) {
        let today = TestDate::today();
        let p = TestPlayer::new(1)
            .age(19)
            .position(PlayerPositionType::Goalkeeper)
            .fit()
            .contract_until(30_000, today + Duration::days(700))
            .build();
        let origin = TestTeam::new(5).club_id(1).players(vec![p]).build();
        let p = origin.players.find(1).unwrap();
        let job =
            PlacementRequest::recommend(&origin, p, LoanOutReason::BlockedByDepth, today).unwrap();
        let visit = LoanVisit::proposed(p, &origin, job, today, 0, 40_000).unwrap();
        let mut buyer = TestClub::new(2).build();
        let mut manager = StaffStub::build();
        manager.id = 42;
        manager.contract = Some(StaffClubContract::new(
            80_000,
            today + Duration::days(700),
            StaffPosition::Manager,
            StaffStatus::Active,
        ));
        buyer.teams.main_mut().unwrap().staffs.staffs.push(manager);
        assert!(
            visit
                .clone()
                .book(&ScoutFixtures::default(), &mut buyer, 60)
                .accepted()
        );
        let visit = buyer.transfer_plan.loan_visits[0].clone();
        (buyer, origin, visit)
    }

    fn session(v: &LoanVisit) -> SessionReport {
        let Work::Drill(ordinal, drill) = &v.work else {
            panic!("no matches scheduled")
        };
        SessionReport {
            date: v.scheduled,
            ordinal: *ordinal,
            session: drill.clone(),
            position: v.position,
            registration: v.registration,
            coach: 12,
            grade: 1.0,
            place: TrainingPlace {
                club: Some(v.owner),
                team: Some(v.team),
            },
            drill: Some(DrillReport {
                execution: 12.0,
                focus: 4.0,
                effort: 3.0,
            }),
        }
    }
}

#[test]
fn a_sparse_development_record_still_needs_a_report_for_every_position() {
    let (buyer, team, visit) = Trip::setup();
    let day = visit.invited;
    let p = team.players.find(1).unwrap();
    let mut candidate = ArrivalCandidate::observed(p, day);
    candidate.access.developmental = true;
    candidate.level = 88;
    let record = |confidence| {
        Some(
            [RoleAssessment {
                development_share: 1.,
                established: Some(RoleReading {
                    level: 88.,
                    confidence,
                }),
                ..Default::default()
            }; 3],
        )
    };
    candidate.evidence = record(0.1);
    assert!(candidate.needs_observation());
    assert!(candidate.for_loan(&buyer, day, None, None).is_err());
    candidate.position = PlayerPositionType::DefenderRight;
    assert!(candidate.needs_observation());
    assert!(candidate.for_loan(&buyer, day, None, None).is_err());
    candidate.evidence = record(0.2);
    assert!(!candidate.needs_observation());
    assert_eq!(
        candidate.for_loan(&buyer, day, None, None).unwrap().level,
        88
    );
    candidate.level = 0;
    assert!(candidate.needs_observation());
}

#[test]
fn one_reserve_appearance_still_allows_the_borrower_to_observe_the_player() {
    use crate::TeamType;
    use crate::r#match::PlayerMatchEndStats;
    let (_, team, visit) = Trip::setup();
    let day = visit.invited;
    for kind in [
        TeamType::B,
        TeamType::Second,
        TeamType::Reserve,
        TeamType::Main,
    ] {
        let mut p = team.players.find(1).unwrap().clone();
        let shirt = p.position();
        let stats = PlayerMatchEndStats::neutral(shirt.position_group(), 90, 5.2);
        TestDisplay::record_for_team(&mut p, day, shirt, &stats, kind);
        let candidate = ArrivalCandidate::observed(&p, day);
        assert!(candidate.level > 0);
        assert_eq!(
            candidate.needs_observation(),
            kind != TeamType::Main,
            "{kind:?}"
        );
    }
}

#[test]
fn a_single_youth_match_does_not_replace_a_witnessed_loan_assessment() {
    use crate::TeamType;
    use crate::r#match::PlayerMatchEndStats;
    let (mut buyer, team, mut visit) = Trip::setup();
    let mut p = team.players.find(1).unwrap().clone();
    let day = visit.scheduled + Duration::days(1);
    visit.deliver_for_test(&mut p, 13.0);
    assert!(visit.attend(&buyer, &p, &team, day));
    let level = visit.initial_level().unwrap();
    buyer.transfer_plan.loan_visits[0] = visit;
    let shirt = p.position();
    let stats = PlayerMatchEndStats::neutral(shirt.position_group(), 90, 4.0);
    TestDisplay::record_for_team(&mut p, day, shirt, &stats, TeamType::U18);
    let public = ArrivalCandidate::observed(&p, day);
    assert!(public.level > 0 && public.level < level);
    let seen = public.for_loan(&buyer, day, None, None).unwrap();
    assert_eq!(seen.level, level);
    assert!(seen.access.private);
    assert!(seen.evidence.is_none());
    buyer.transfer_plan.loan_visits.clear();
    assert!(public.for_loan(&buyer, day, None, None).is_err());
    TestDisplay::at_level(&mut p, day, 65);
    let established = ArrivalCandidate::observed(&p, day);
    assert_eq!(
        established.for_loan(&buyer, day, None, None).unwrap().level,
        established.level
    );
}

#[test]
fn a_timely_competitive_match_precedes_the_training_invitation() {
    use crate::club::team::fitness::fixture_window::FixtureRun;
    let (_, mut team, first) = Trip::setup();
    let day = first.invited;
    team.fixture_window.development = FixtureRun::dated(&[day + Duration::days(4)], &[], 0.1);
    let player = team.players.find(1).unwrap();
    let job =
        PlacementRequest::recommend(&team, player, LoanOutReason::NeedsGameTime, day).unwrap();
    let next = LoanVisit::proposed(player, &team, job, day, 0, 0).unwrap();
    assert!(next.match_visit());
    assert_eq!(next.scheduled, day + Duration::days(4));
}

#[test]
fn after_an_unused_reserve_game_the_parent_can_offer_a_drill_before_the_next_fixture() {
    use crate::club::player::model::usage::DevelopmentGame;
    use crate::club::team::fitness::fixture_window::FixtureRun;
    let (_, mut team, first) = Trip::setup();
    let day = first.invited;
    let game = day + Duration::days(7);
    team.fixture_window.development = FixtureRun::dated(&[game], &[], 0.1);
    let player = team.players.find(1).unwrap();
    let job =
        PlacementRequest::recommend(&team, player, LoanOutReason::NeedsGameTime, day).unwrap();
    let omission = DevelopmentGame {
        date: day - Duration::days(4),
        club: team.club_id,
        team: team.id,
        started: false,
        minutes: 0,
        guest: false,
    };
    let propose = |p: &Player| LoanVisit::proposed(p, &team, job, day, 0, 0).unwrap();
    let mut p = player.clone();
    p.record_development_match(DevelopmentGame {
        team: team.id + 1,
        ..omission.clone()
    });
    assert!(propose(&p).match_visit());
    p.record_development_match(omission.clone());
    let visit = propose(&p);
    assert!(!visit.match_visit() && visit.scheduled > day && visit.scheduled < game);
    assert!(!visit.assessed());
    p.last_transfer_date = Some(day - Duration::days(2));
    assert!(propose(&p).match_visit());
    p.last_transfer_date = None;
    p.record_development_match(DevelopmentGame {
        date: day - Duration::days(1),
        minutes: 36,
        ..omission
    });
    assert!(propose(&p).match_visit());
}

#[test]
fn one_missed_match_gets_one_real_drill_with_the_original_deadline() {
    let (mut buyer, mut team, mut v) = Trip::setup();
    buyer.transfer_plan.loan_visits.clear();
    let start = v.invited;
    v.work = Work::Match;
    v.scheduled = start + Duration::days(1);
    let day = v.scheduled + Duration::days(1);
    let p = team.players.find(1).unwrap();
    assert!(v.attend(&buyer, p, &team, day));
    assert!(!v.assessed());
    let close = start + Duration::days(45);
    assert!(!v.replace_miss(
        &ScoutFixtures::default(),
        &buyer,
        p,
        &team,
        day,
        day + Duration::days(1)
    ));
    assert!(!v.replace_miss(
        &ScoutFixtures::default(),
        &buyer,
        p,
        &team,
        start + Duration::days(27),
        close
    ));
    assert!(v.replace_miss(&ScoutFixtures::default(), &buyer, p, &team, day, close));
    assert_eq!(v.invited, start);
    assert_eq!(v.observer, 42);
    assert!(matches!(
        v.work,
        Work::Drill(_, TrainingType::GoalkeeperTraining)
    ));
    let review = v.scheduled + Duration::days(1);
    let mut second_miss = v.clone();
    assert!(second_miss.attend(&buyer, p, &team, review));
    assert!(!second_miss.replace_miss(&ScoutFixtures::default(), &buyer, p, &team, review, close));
    assert!(!second_miss.assessed());
    v.deliver_for_test(team.players.find_mut(1).unwrap(), 15.);
    assert!(v.attend(&buyer, team.players.find(1).unwrap(), &team, review));
    assert!(v.assessed());
    assert!(!v.live(start + Duration::days(29)));
}

#[test]
fn a_current_enquiry_breaks_a_tie_without_overriding_price_or_workload() {
    let (mut buyer, team, booked) = Trip::setup();
    let day = booked.invited;
    let request = PlacementRequest::recommend(
        &team,
        team.players.find(1).unwrap(),
        LoanOutReason::BlockedByDepth,
        day,
    )
    .unwrap();
    let question = LoanEnquiry::for_request(
        None,
        request,
        (team.club_id, 2),
        (3, buyer.id),
        day,
        day + Duration::days(120),
        60,
        booked.wage,
    );
    let mut asked = booked.clone();
    asked.player = 2;
    let plan = &mut buyer.transfer_plan;
    assert!(question.matches_visit(plan, &asked));
    let mut stale = question;
    stale.day -= Duration::days(7);
    assert!(!stale.matches_visit(plan, &asked));
    let mut costlier = asked.clone();
    costlier.wage += 1;
    assert!(!question.matches_visit(plan, &costlier));
    plan.recent_enquiries.push(question);
    assert!(
        !costlier
            .book(&ScoutFixtures::default(), &mut buyer, 60)
            .accepted()
    );
    assert!(
        !asked
            .clone()
            .book(&ScoutFixtures::default(), &mut buyer, 59)
            .accepted()
    );
    assert!(
        asked
            .book(&ScoutFixtures::default(), &mut buyer, 60)
            .accepted()
    );
    assert_eq!(buyer.transfer_plan.loan_visits.len(), 1);
    assert_eq!(buyer.transfer_plan.loan_visits[0].player, 2);
    assert!(!buyer.transfer_plan.loan_visits[0].assessed());
    assert!(
        !booked
            .clone()
            .book(&ScoutFixtures::default(), &mut buyer, 60)
            .accepted()
    );
    assert!(
        booked
            .book(&ScoutFixtures::default(), &mut buyer, 61)
            .accepted()
    );
}

#[test]
fn a_blocked_player_from_a_stronger_side_can_win_an_observation_but_gets_no_grade() {
    let (mut buyer, _, visit) = Trip::setup();
    let mut other = visit.clone();
    other.player = 2;
    for (top, days, parent) in [(true, 20, 0.9), (false, 250, 0.9), (true, 250, 0.4)] {
        assert!(
            !other
                .clone()
                .with_parent_context(top, days, parent, 0.5)
                .book(&ScoutFixtures::default(), &mut buyer, 60)
                .accepted()
        );
    }
    let mut priority = other.with_parent_context(true, 240, 0.9, 0.5);
    assert!(
        !priority
            .clone()
            .book(&ScoutFixtures::default(), &mut buyer, 59)
            .accepted()
    );
    priority.fee = 10;
    assert!(
        !priority
            .clone()
            .book(&ScoutFixtures::default(), &mut buyer, 60)
            .accepted()
    );
    priority.fee = 0;
    assert!(
        priority
            .book(&ScoutFixtures::default(), &mut buyer, 60)
            .accepted()
    );
    let observed = &buyer.transfer_plan.loan_visits[0];
    assert_eq!(observed.player, 2);
    assert!(!observed.assessed());
    assert!(buyer.transfer_plan.known_player(2).is_none());
    assert!(buyer.transfer_plan.appearance_interest.is_empty());
}

#[test]
fn a_prior_match_assignment_and_a_closing_window_prevent_double_booking() {
    use crate::transfers::pipeline::ScoutMatchAssignment;
    let (mut buyer, origin, mut first) = Trip::setup();
    let player = origin.players.find(first.player).unwrap();
    assert!(first.clone().by(first.scheduled).is_none());
    let until = first.scheduled + Duration::days(1);
    let limited = first.clone().by(until).unwrap();
    assert!(limited.live(until));
    assert!(!limited.live(until + Duration::days(1)));
    buyer.transfer_plan.loan_visits.clear();
    buyer
        .transfer_plan
        .scout_match_assignments
        .push(ScoutMatchAssignment {
            scout_staff_id: first.observer,
            target_team_id: 55,
            target_club_id: 5,
            linked_assignment_ids: vec![11],
            last_attended: None,
        });
    assert!(
        !first
            .clone()
            .book(&ScoutFixtures::default(), &mut buyer, 90)
            .accepted()
    );
    assert!(buyer.transfer_plan.loan_visits.is_empty());
    buyer.transfer_plan.scout_match_assignments.clear();
    let day = first.scheduled + Duration::days(1);
    first.reviewed = true;
    assert!(!first.replace_miss(
        &ScoutFixtures::default(),
        &buyer,
        player,
        &origin,
        day,
        day + Duration::days(1)
    ));
    assert!(!first.assessed());
    assert!(buyer.transfer_plan.appearance_interest.is_empty());
}

#[test]
fn the_manager_can_answer_only_one_question_and_a_repeat_cannot_extend_it() {
    let (mut buyer, _, visit) = Trip::setup();
    assert!(buyer.transfer_plan.scouting_assignments.is_empty());
    assert!(buyer.transfer_plan.visiting(42, visit.scheduled));
    assert!(buyer.transfer_plan.known_player(1).is_none());
    assert!(buyer.transfer_plan.appearance_interest.is_empty());
    let mut other = visit.clone();
    other.player = 2;
    assert!(
        !other
            .clone()
            .book(&ScoutFixtures::default(), &mut buyer, 58)
            .accepted()
    );
    other.wage = 10_000;
    assert!(
        other
            .clone()
            .book(&ScoutFixtures::default(), &mut buyer, 60)
            .accepted()
    );
    other.invited += Duration::days(7);
    assert!(
        !other
            .book(&ScoutFixtures::default(), &mut buyer, 80)
            .accepted()
    );
    let visits = &buyer.transfer_plan.loan_visits;
    assert_eq!(visits.len(), 1);
    assert_eq!((visits[0].player, visits[0].invited), (2, visit.invited));
    assert!(!visits[0].live(visit.invited + Duration::days(29)));
}

#[test]
fn the_specific_session_yields_one_private_reading_and_a_match_supersedes_it() {
    let (mut buyer, origin, mut v) = Trip::setup();
    let mut p = origin.players.find(1).unwrap().clone();
    let day = v.scheduled + Duration::days(1);
    let mut report = Trip::session(&v);
    p.training_history.record_session(&report);
    let mut wrong = v.clone();
    wrong.observer += 1;
    assert!(!wrong.attend(&buyer, &p, &origin, day));
    assert!(!v.attend(&buyer, &p, &origin, v.scheduled));
    let mut replay = v.clone();
    assert!(v.attend(&buyer, &p, &origin, day));
    assert!(!v.attend(&buyer, &p, &origin, day));
    let reading = v
        .reading(buyer.id, p.id, p.registration, v.position, None, day)
        .unwrap();
    assert!(reading.confidence > 0.0 && reading.confidence < 0.03);
    assert!(
        v.reading(77, p.id, p.registration, v.position, None, day)
            .is_none()
    );
    assert!(
        v.reading(buyer.id, p.id, p.registration + 1, v.position, None, day)
            .is_none()
    );
    assert_eq!(AbilityEstimator::level_on(&p, day), 0);
    assert_eq!(p.statistics.total_games(), 0);
    let mut changed = origin.players.find(1).unwrap().clone();
    changed.player_attributes.current_ability = 199;
    changed.skills = Default::default();
    report.grade = 20.0;
    report.drill.as_mut().unwrap().effort = 20.0;
    changed.training_history.record_session(&report);
    assert!(replay.attend(&buyer, &changed, &origin, day));
    assert_eq!(v.reading, replay.reading);
    buyer.transfer_plan.loan_visits[0] = v;
    let assess = |p: &Player| {
        ArrivalCandidate::observed(p, day)
            .for_loan(&buyer, day, None, None)
            .unwrap()
    };
    assert_eq!(assess(&p).level, reading.level.round() as u8);
    assert!(assess(&p).evidence.is_none());
    TestDisplay::at_level(&mut p, day, 65);
    assert_eq!(assess(&p).level, AbilityEstimator::level_on(&p, day));
}

#[test]
fn losing_the_first_slot_preserves_a_real_invitation_with_its_original_deadline() {
    let (mut buyer, mut team, first) = Trip::setup();
    let mut urgent = first.clone();
    urgent.player = 2;
    let VisitBooking::Displaced(previous) = urgent.book(&ScoutFixtures::default(), &mut buyer, 85)
    else {
        panic!("the urgent request had priority");
    };
    assert_eq!(previous.player, 1);
    let player = team.players.find(1).unwrap();
    let mut match_only = previous.clone();
    match_only.work = Work::Match;
    assert!(
        match_only
            .later_drill(&ScoutFixtures::default(), &buyer, player, &team)
            .is_none()
    );
    let mut changed = previous.clone();
    changed.registration += 1;
    assert!(
        changed
            .later_drill(&ScoutFixtures::default(), &buyer, player, &team)
            .is_none()
    );
    let later = previous
        .clone()
        .later_drill(&ScoutFixtures::default(), &buyer, player, &team)
        .unwrap();
    assert!(later.scheduled > first.scheduled);
    assert_eq!((later.priority, later.deadline), (60, first.deadline));
    assert_eq!(
        (later.owner, later.borrower, later.wage),
        (1, 2, first.wage)
    );
    assert!(!later.assessed());
    assert!(!previous.book_free(&ScoutFixtures::default(), &mut buyer));
    assert!(
        later
            .clone()
            .book_free(&ScoutFixtures::default(), &mut buyer)
    );
    assert!(
        !later
            .clone()
            .book_free(&ScoutFixtures::default(), &mut buyer)
    );
    assert_eq!(buyer.transfer_plan.loan_visits.len(), 2);
    assert_eq!(buyer.transfer_plan.loan_visits[0].player, 2);
    later.deliver_for_test(team.players.find_mut(1).unwrap(), 11.);
    let mut filed = later.clone();
    assert!(filed.attend(
        &buyer,
        team.players.find(1).unwrap(),
        &team,
        later.scheduled + Duration::days(1)
    ));
    assert!(filed.assessed() && !filed.confirmed());
}

#[test]
fn a_second_candidate_uses_a_free_drill_and_respects_the_original_deadline() {
    let (mut buyer, team, v) = Trip::setup();
    let player = team.players.find(1).unwrap();
    assert!(
        v.clone()
            .later_drill(&ScoutFixtures::default(), &buyer, player, &team)
            .is_none()
    );
    buyer.transfer_plan.loan_visits[0].player = 2;
    assert!(
        !v.clone()
            .book(&ScoutFixtures::default(), &mut buyer, 59)
            .accepted()
    );
    let later = v
        .clone()
        .later_drill(&ScoutFixtures::default(), &buyer, player, &team)
        .unwrap();
    assert!(later.scheduled > v.scheduled);
    assert_eq!(later.deadline, v.deadline);
    assert!(!later.assessed());
    assert!(
        v.clone()
            .by(later.scheduled)
            .unwrap()
            .later_drill(&ScoutFixtures::default(), &buyer, player, &team)
            .is_none()
    );
    assert!(
        later
            .book(&ScoutFixtures::default(), &mut buyer, 59)
            .accepted()
    );
    assert_eq!(buyer.transfer_plan.loan_visits.len(), 2);
    assert_eq!(buyer.transfer_plan.loan_visits[0].scheduled, v.scheduled);
    for id in 3..=4 {
        let mut extra = v.clone();
        extra.player = id;
        extra.scheduled = v.scheduled + Duration::days(id as i64 + 14);
        buyer.transfer_plan.loan_visits.push(extra);
    }
    buyer.transfer_plan.loan_visits[1].player = 5;
    assert!(
        v.later_drill(&ScoutFixtures::default(), &buyer, player, &team)
            .is_none()
    );
}

#[test]
fn a_completed_assessment_releases_capacity_but_keeps_its_original_answer() {
    let (mut buyer, mut team, mut first) = Trip::setup();
    first.deliver_for_test(team.players.find_mut(first.player).unwrap(), 11.);
    let player = team.players.find(first.player).unwrap();
    let mut next = first.clone();
    next.player = 5;
    next.scheduled += Duration::days(10);
    assert!(first.attend(&buyer, player, &team, first.scheduled + Duration::days(1)));
    let week = first.scheduled + Duration::weeks(1);
    buyer.transfer_plan.loan_visits[0] = first.clone();
    for id in 2..=4 {
        let mut pending = next.clone();
        pending.player = id;
        pending.scheduled += Duration::days(i64::from(id));
        buyer.transfer_plan.loan_visits.push(pending);
    }
    // An assessment awaiting a decision still has a claim on the scout.
    next.invited = week;
    assert!(!LoanVisit::can_book(&buyer, week));
    assert!(
        !next
            .clone()
            .book(&ScoutFixtures::default(), &mut buyer, 70)
            .accepted()
    );
    buyer.transfer_plan.loan_visits[0].answered = true;
    next.invited = week - Duration::days(1);
    assert!(!LoanVisit::can_book(&buyer, next.invited));
    assert!(
        !next
            .clone()
            .book(&ScoutFixtures::default(), &mut buyer, 70)
            .accepted()
    );
    next.invited = week;
    assert!(LoanVisit::can_book(&buyer, week));
    assert!(
        next.clone()
            .book(&ScoutFixtures::default(), &mut buyer, 70)
            .accepted()
    );
    let file = &buyer.transfer_plan.loan_visits[0];
    // The full diary still admits a challenge to today's new booking.
    assert!(LoanVisit::can_book(&buyer, week));
    assert!(file.answered && file.live(week));
    assert!(
        file.reading(
            buyer.id,
            player.id,
            player.registration,
            first.position,
            None,
            week
        )
        .is_some()
    );
    let mut sixth = next;
    sixth.player = 6;
    sixth.scheduled += Duration::days(1);
    assert!(
        !sixth
            .clone()
            .book(&ScoutFixtures::default(), &mut buyer, 70)
            .accepted()
    );
    buyer.transfer_plan.loan_visits.pop();
    sixth.player = first.player;
    assert!(
        !sixth
            .book(&ScoutFixtures::default(), &mut buyer, 70)
            .accepted()
    );
}

#[test]
fn a_scout_can_use_distinct_dates_but_a_follow_up_must_skip_a_reserved_session() {
    let (mut buyer, mut team, mut v) = Trip::setup();
    let day = v.scheduled + Duration::days(1);
    v.deliver_for_test(team.players.find_mut(1).unwrap(), 12.);
    let p = team.players.find(1).unwrap();
    assert!(v.attend(&buyer, p, &team, day));
    let mut next = v.clone();
    let close = day + Duration::days(14);
    assert!(next.confirm(&ScoutFixtures::default(), &buyer, p, &team, day, close));
    let mut other = buyer.transfer_plan.loan_visits[0].clone();
    other.player = 2;
    other.scheduled = next.scheduled;
    assert!(
        other
            .book(&ScoutFixtures::default(), &mut buyer, 55)
            .accepted()
    );
    assert_eq!(buyer.transfer_plan.loan_visits.len(), 2);
    assert!(!v.confirm(
        &ScoutFixtures::default(),
        &buyer,
        p,
        &team,
        day,
        next.scheduled + Duration::days(1)
    ));
    if v.confirm(&ScoutFixtures::default(), &buyer, p, &team, day, close) {
        assert!(v.scheduled > next.scheduled);
    }
}

#[test]
fn corroboration_requires_another_witnessed_date_and_respects_the_weaker_reading() {
    let (mut buyer, mut team, mut v) = Trip::setup();
    assert!(!v.keep_without_vacancy());
    buyer.transfer_plan.loan_visits.clear();
    let day = v.scheduled + Duration::days(1);
    v.deliver_for_test(team.players.find_mut(1).unwrap(), 15.);
    assert!(v.attend(&buyer, team.players.find(1).unwrap(), &team, day));
    let first = v.initial_level().unwrap();
    let deadline = day + Duration::days(14);
    let p = team.players.find(1).unwrap();
    assert!(!v.confirm(
        &ScoutFixtures::default(),
        &buyer,
        p,
        &team,
        day,
        day + Duration::days(1)
    ));
    assert!(v.confirm(&ScoutFixtures::default(), &buyer, p, &team, day, deadline));
    assert!(!v.confirmed() && v.scheduled > day && v.scheduled < deadline);
    assert!(v.keep_without_vacancy() && !v.assessed());
    let next = v.scheduled + Duration::days(1);
    let mut missed = v.clone();
    assert!(missed.attend(&buyer, p, &team, next));
    assert!(!missed.confirmed() && !missed.assessed());
    assert!(!missed.keep_without_vacancy());
    assert!(!missed.replace_miss(&ScoutFixtures::default(), &buyer, p, &team, next, deadline));
    v.deliver_for_test(team.players.find_mut(1).unwrap(), 4.);
    let p = team.players.find(1).unwrap();
    assert!(v.attend(&buyer, p, &team, next));
    assert!(v.confirmed());
    assert!(v.reading.unwrap().level < f32::from(first));
    assert!(!v.confirm(&ScoutFixtures::default(), &buyer, p, &team, next, deadline));
    assert!(!v.attend(&buyer, p, &team, next));
}

#[test]
fn a_missed_or_unrelated_drill_never_supplies_a_grade() {
    let (buyer, origin, v) = Trip::setup();
    for error in 0..9 {
        let mut p = origin.players.find(1).unwrap().clone();
        let mut r = Trip::session(&v);
        match error {
            0 => r.registration += 1,
            1 => r.place.club = Some(10),
            2 => r.place.team = Some(10),
            3 => r.ordinal += 1,
            4 => r.date = v.invited,
            5 => r.drill = None,
            6 => r.session = TrainingType::Passing,
            7 => r.position = PlayerPositionType::Striker,
            _ => {}
        }
        if error < 8 {
            p.training_history.record_session(&r);
        }
        let mut missed = v.clone();
        assert!(missed.attend(&buyer, &p, &origin, v.scheduled + Duration::days(1)));
        assert!(!missed.assessed());
    }
}
