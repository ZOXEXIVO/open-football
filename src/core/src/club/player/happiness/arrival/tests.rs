use super::*;
use crate::club::player::mailbox::handlers::AcceptContractHandler;
use crate::club::player::mind::MindSituation;
use crate::club::player::model::ManagerPromiseKind;
use crate::club::player::training::observation::TrainingPlace;
use crate::transfers::tests::kit::{TestDate, TestPlayer};
use crate::{PlayerContractProposal, PlayerSquadStatus, TeamInfo};
use chrono::Duration;

fn signing() -> Player {
    let day = TestDate::today();
    let mut p = TestPlayer::new(72)
        .age(24)
        .ability(125)
        .contract_until(35000, day + Duration::days(730))
        .build();
    p.contract.as_mut().unwrap().squad_status = PlayerSquadStatus::MainBackupPlayer;
    let joined = day - Duration::days(90);
    p.last_transfer_date = Some(joined);
    p.happiness.arrival = Some(Arrival::sole_offer(7, joined));
    p
}

fn pledge(p: &mut Player, day: NaiveDate) {
    p.record_promise_full(
        ManagerPromiseKind::PlayingTime,
        day,
        42,
        Some(99),
        Some(3),
        false,
    );
}

fn missed() -> Player {
    let mut p = signing();
    let day = TestDate::today();
    pledge(&mut p, day - Duration::days(42));
    for _ in 0..12 {
        p.happiness.note_official_non_appearance(true);
    }
    p.verify_promises(day, Some(7));
    p.review_treatment(day);
    p
}

#[test]
fn arrival_h04() {
    let mut p = signing();
    let day = TestDate::today();
    let ordinary_status = -4.0;
    assert!(p.response_to_shortfall(ordinary_status, day) > -2.0);
    pledge(&mut p, day - Duration::days(42));
    for _ in 0..3 {
        p.happiness.note_official_appearance(false);
    }
    p.verify_promises(day, Some(7));
    assert!(p.decision_history.assurance_outcomes[0].kept);
    p.review_objective(&MindSituation::neutral(), day, 7);
    assert_eq!(
        p.mind.career.objective.unwrap().reason,
        GoalKind::KeepImproving
    );
    assert!(p.willing_to_wait(day));
}

#[test]
fn arrival_h05() {
    let mut p = signing();
    let day = TestDate::today();
    p.review_objective(&MindSituation::neutral(), day, 7);
    p.happiness.is_established_starter = true;
    for _ in 0..10 {
        p.happiness.note_official_appearance(true);
    }
    let later = day + Duration::days(35);
    p.review_treatment(later);
    p.review_objective(&MindSituation::neutral(), later, 7);
    assert_eq!(
        p.mind.career.objective.unwrap().measure,
        Measure::Starts(p.position())
    );
    assert!(!p.willing_to_wait(later));
    assert!(p.response_to_shortfall(-6.0, later) < -5.0);
}

#[test]
fn arrival_h06() {
    let mut p = missed();
    let day = TestDate::today();
    assert!(p.promises().is_empty());
    assert_eq!(p.response_to_shortfall(-10.0, day), -10.0);
    let review = p.decision_history.assurance_outcomes[0];
    assert_eq!(review.reviewed, day);
    assert!(!review.kept);
    p.verify_promises(day, Some(7));
    assert_eq!(p.decision_history.assurance_outcomes.len(), 1);
}

#[test]
fn arrival_h07() {
    let mut p = signing();
    let day = TestDate::today();
    p.contract.as_mut().unwrap().squad_status = PlayerSquadStatus::FirstTeamRegular;
    let mut absent = p.clone();
    absent.player_attributes.is_injured = true;
    for week in 0..30 {
        p.happiness.note_official_non_appearance(true);
        let date = day + Duration::weeks(week);
        p.review_treatment(date);
        absent.review_treatment(date);
    }
    let later = day + Duration::weeks(30);
    assert_eq!(p.arrival_patience(later), 0.0);
    assert!(!p.willing_to_wait(later));
    assert!(absent.willing_to_wait(later));
}

#[test]
fn arrival_h09() {
    let mut p = signing();
    let day = TestDate::today();
    assert!(p.arrival_patience(day) > 0.5);
    p.reset_on_club_change();
    assert_eq!(p.response_to_shortfall(-10.0, day), -10.0);
    assert!(p.happiness.arrival.is_none());
}

fn recovery(p: &mut Player) {
    let date = TestDate::today();
    let support = SessionReport {
        drill: None,
        registration: p.registration,
        date: date - Duration::days(10),
        place: TrainingPlace {
            club: Some(7),
            team: Some(70),
        },
        coach: 99,
        session: TrainingType::LightRecovery,
        ordinal: 1,
        position: p.position(),
        grade: 9.0,
    };
    let job = p.happiness.arrival.as_mut().unwrap();
    job.protect_return(Some(7), date - Duration::days(40));
    job.note_support(&support);
    job.returned(7, date);
}

#[test]
fn arrival_h10() {
    let mut p = signing();
    let day = TestDate::today();
    let before = p.arrival_patience(day);
    assert_eq!(p.support_at_renewal(day), 0.0);
    recovery(&mut p);
    assert!(p.support_at_renewal(day) > 0.0);
    assert!(p.personal_promise_trust(99, None, Some(day)) > 0.0);
    assert_eq!(p.arrival_patience(day), before);
}

#[test]
fn arrival_h11() {
    let mut p = signing();
    let day = TestDate::today();
    recovery(&mut p);
    assert!(p.personal_promise_trust(99, None, Some(day)) > 0.0);
    assert_eq!(p.personal_promise_trust(98, None, Some(day)), 0.0);
    assert!(p.support_at_renewal(day + Duration::days(120)) > 0.0);
}

#[test]
fn arrival_h12() {
    let mut p = missed();
    let day = TestDate::today();
    let kind = ManagerPromiseKind::PlayingTime;
    assert!(
        p.promise_credibility_on(kind, Some(99), day)
            < p.promise_credibility_on(kind, Some(98), day)
    );
    p.happiness.morale = 40.0;
    p.maybe_emit_asked_for_private_talk(day);
    assert!(
        p.happiness
            .has_recent_event(&HappinessEventType::AskedForPrivateTalk, 1)
    );
}

#[test]
fn arrival_h13() {
    let mut p = missed();
    let day = TestDate::today();
    let kind = ManagerPromiseKind::PlayingTime;
    let low = p.personal_promise_trust(99, Some(kind), Some(day));
    pledge(&mut p, day);
    for _ in 0..5 {
        p.happiness.note_official_appearance(true);
    }
    let later = day + Duration::days(42);
    p.verify_promises(later, Some(7));
    assert!(p.personal_promise_trust(99, Some(kind), Some(later)) > low);
    let reviews = &p.decision_history.assurance_outcomes;
    assert_eq!(reviews.len(), 2);
    assert!(!reviews[0].kept && reviews[1].kept);
    assert_eq!(p.arrival_patience(later), 0.0);
}

#[test]
fn arrival_h14() {
    let mut p = signing();
    let day = TestDate::today();
    let initial = p.happiness.arrival.as_ref().unwrap().registered;
    p.happiness.is_established_starter = true;
    p.review_treatment(day);
    let prior = p.arrival_patience(day);
    let offer = PlayerContractProposal::basic(45000, 2, 10, 0, 0, None);
    AcceptContractHandler::process(&mut p, offer, day);
    let team = |name: &str| TeamInfo {
        name: name.into(),
        slug: name.into(),
        reputation: 3500,
        league_name: "League".into(),
        league_slug: "league".into(),
    };
    p.on_intra_club_move(&team("first"), &team("reserves"), true, false, day);
    p.on_intra_club_move(&team("reserves"), &team("first"), false, true, day);
    assert!(p.arrival_patience(day) < prior);
    assert!(p.arrival_patience(day) < 0.1);
    assert_eq!(p.happiness.arrival.as_ref().unwrap().registered, initial);
}
