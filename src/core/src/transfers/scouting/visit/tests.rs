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
        assert!(visit.clone().book(&mut buyer, 60));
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
    assert!(!v.replace_miss(&buyer, p, &team, day, day + Duration::days(1)));
    assert!(!v.replace_miss(&buyer, p, &team, start + Duration::days(27), close));
    assert!(v.replace_miss(&buyer, p, &team, day, close));
    assert_eq!(v.invited, start);
    assert_eq!(v.observer, 42);
    assert!(matches!(
        v.work,
        Work::Drill(_, TrainingType::GoalkeeperTraining)
    ));
    let review = v.scheduled + Duration::days(1);
    let mut second_miss = v.clone();
    assert!(second_miss.attend(&buyer, p, &team, review));
    assert!(!second_miss.replace_miss(&buyer, p, &team, review, close));
    assert!(!second_miss.assessed());
    v.deliver_for_test(team.players.find_mut(1).unwrap(), 15.);
    assert!(v.attend(&buyer, team.players.find(1).unwrap(), &team, review));
    assert!(v.assessed());
    assert!(!v.live(start + Duration::days(29)));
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
                .book(&mut buyer, 60)
        );
    }
    let mut priority = other.with_parent_context(true, 240, 0.9, 0.5);
    assert!(!priority.clone().book(&mut buyer, 59));
    priority.fee = 10;
    assert!(!priority.clone().book(&mut buyer, 60));
    priority.fee = 0;
    assert!(priority.book(&mut buyer, 60));
    let observed = &buyer.transfer_plan.loan_visits[0];
    assert_eq!(observed.player, 2);
    assert!(!observed.assessed());
    assert!(buyer.transfer_plan.known_player(2).is_none());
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
    assert!(!other.clone().book(&mut buyer, 58));
    other.wage = 10_000;
    assert!(other.clone().book(&mut buyer, 60));
    other.invited += Duration::days(7);
    assert!(!other.book(&mut buyer, 80));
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
