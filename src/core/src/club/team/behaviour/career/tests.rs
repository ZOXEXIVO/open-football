use super::*;
use crate::club::player::interaction::InteractionTone;
use crate::club::player::mind::GoalKind;
use crate::club::player::mind::access::{Blockage, CareerAccess};
use crate::club::player::model::player::TransferRequestReason;
use crate::club::team::behaviour::ManagerTalkType;
use crate::transfers::loan::LoanPipeline;

struct FollowUp;

impl FollowUp {
    fn owner(cover: bool) -> (Club, ManagerTalkResult, NaiveDate) {
        let (mut world, day) = LoanPipeline::blocked_keepers();
        let mut club = world.country_mut(1).unwrap().clubs.remove(0);
        let player = club.teams.teams[1].players.find_mut(200).unwrap();
        let mut s = player.mind_situation(day, 1, "");
        s.access = CareerAccess {
            club: 1,
            team: 11,
            available: true,
            settled: true,
            cover,
            cause: Some(Blockage::NoProgramme),
            fixtures: Some(0),
            senior_fixture: true,
            ..Default::default()
        };
        s.ambition = 19.0;
        s.loyalty = 3.0;
        s.contract_days_left = 950;
        player.mind.career.history.observe(1, day, s.access);
        player.review_objective(&s, day, 1);
        assert!(player.statuses.has(PlayerStatusType::Loa));
        assert!(player.career_discussion_due(day));
        let talk = ManagerTalkResult {
            player_id: 200,
            staff_id: 8,
            talk_type: ManagerTalkType::Objective(PrivateTalkReason::TransferStatus),
            success: true,
            morale_change: 2.0,
            relationship_change: 0.1,
            tone: InteractionTone::Calm,
            honest_framing: true,
            mood_before: 50.0,
        };
        (club, talk, day)
    }
}

#[test]
fn a_move_with_a_loan_alternative_has_one_reply_after_a_squad_change() {
    let (mut club, talk, day) = FollowUp::owner(false);
    let p = club.teams.teams[1].players.find_mut(200).unwrap();
    let aim = p.mind.career.objective.as_mut().unwrap();
    aim.action = Action::Move;
    aim.reason = GoalKind::PlayFirstTeamFootball;
    aim.fallback = Some(Action::SeekPlacement);
    p.statuses.add(day, PlayerStatusType::Req);
    p.transfer_request_reasons
        .push(TransferRequestReason::WantsFirstTeamFootball);
    assert!(p.open_to_placement(day));
    assert!(!p.insists_on_sale(1, day));
    club.answer_career_request(&talk, day);
    let mut p = club.teams.teams[1].players.take_player(&200).unwrap();
    let (_, reply, next) = p.mind.career.history.answer.unwrap();
    assert_eq!(reply, CareerAnswer::FindLoan);
    assert!(!p.career_discussion_due(next - Duration::days(1)));
    p.mind.career.history.home.team = club.teams.teams[0].id;
    club.teams.teams[0].players.add(p);
    club.answer_career_request(&talk, next);
    club.answer_career_request(&talk, next);
    let p = club.teams.teams[0].players.find_mut(200).unwrap();
    assert_eq!(p.interactions.entries.len(), 2);
    assert_eq!(p.transfer_request_reasons.len(), 1);
    assert_eq!(p.mind.career.history.answer.unwrap().0, next);
    p.mind.career.objective.as_mut().unwrap().fallback = Some(Action::DiscussRole);
    assert!(!p.open_to_placement(next));
    assert!(p.insists_on_sale(1, next));
    assert!(!p.insists_on_sale(2, next));
    p.statuses.remove(PlayerStatusType::Req);
    assert!(!p.insists_on_sale(1, next));
}

#[test]
fn temporary_cover_does_not_settle_a_players_request_for_games() {
    let (mut club, talk, day) = FollowUp::owner(true);
    club.answer_career_request(&talk, day);
    let p = club.teams.teams[1].players.find_mut(200).unwrap();
    let (answered, reason, review) = p.mind.career.history.answer.unwrap();
    assert_eq!(reason, CareerAnswer::NeedCover);
    assert_eq!(review - answered, Duration::days(21));
    assert!(!p.open_to_placement(day));
    assert_eq!(p.mind.career.history.unresolved, Some(day));
    let mut access = p.mind.career.history.home;
    for week in 1..=4 {
        p.mind
            .career
            .history
            .observe(1, day + Duration::weeks(week), access);
    }
    let mut delayed = p.clone();
    access.cover = false;
    p.mind
        .career
        .history
        .observe(1, day + Duration::days(35), access);
    assert!(p.open_to_placement(day + Duration::days(35)));
    let access = delayed.mind.career.history.home;
    for week in 5..=26 {
        let date = day + Duration::weeks(week);
        delayed.mind.career.history.observe(1, date, access);
        let mut situation = delayed.mind_situation(date, 1, "");
        situation.ambition = 19.0;
        situation.loyalty = 3.0;
        delayed.review_objective(&situation, date, 1);
    }
    assert_eq!(delayed.mind.career.history.waiting_days, 182);
    assert_eq!(delayed.mind.career.objective.unwrap().action, Action::Move);
    assert!(!delayed.extension_supported(day + Duration::weeks(26)));
}

#[test]
fn follow_up_waits_for_the_answer_date_and_revisits_the_failed_step() {
    use crate::club::player::mind::access::Obstacle;
    let (mut club, talk, day) = FollowUp::owner(false);
    let p = club.teams.teams[1].players.find_mut(200).unwrap();
    p.mind.career.history.stalled(Obstacle::Cost, day);
    assert!(!p.career_discussion_due(day));
    let next = day + Duration::days(7);
    for _ in 0..2 {
        club.answer_career_request(&talk, next);
    }
    let p = club.teams.teams[1].players.find(200).unwrap();
    assert_eq!(p.interactions.entries.len(), 1);
    assert_eq!(
        p.mind.career.history.answer.unwrap().2,
        next + Duration::days(14)
    );
    assert!(!p.career_discussion_due(next + Duration::days(7)));
}

#[test]
fn the_loan_listed_keeper_gets_one_reply_and_a_date_without_duplicate_work() {
    for cover in [false, true] {
        let (mut club, talk, day) = FollowUp::owner(cover);
        for _ in 0..2 {
            club.answer_career_request(&talk, day);
        }
        let p = club.teams.teams[1].players.find(200).unwrap();
        assert_eq!(p.interactions.entries.len(), 1);
        assert!(!p.career_discussion_due(day + Duration::days(7)));
        let (_, answer, next) = p.mind.career.history.answer.unwrap();
        assert_eq!(
            answer,
            if cover {
                CareerAnswer::NeedCover
            } else {
                CareerAnswer::FindLoan
            }
        );
        assert!(next > day);
        assert_eq!(p.mind.career.objective.unwrap().review, next);
        assert!(p.promises.is_empty());
        assert_eq!(
            club.transfer_plan
                .loan_out_candidates
                .iter()
                .filter(|c| c.player_id == 200)
                .count(),
            1
        );
    }
}
