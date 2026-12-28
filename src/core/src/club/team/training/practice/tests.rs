use super::super::{TeamTraining, TrainingIntensity};
use super::*;
use crate::club::player::happiness::Arrival;
use crate::club::player::mind::objective::{Action, Measure, Objective};
use crate::club::player::mind::{GoalKind, MindSituation, SpellChange};
use crate::club::player::statistics::TestDisplay;
use crate::club::staff::perception::{CoachProfile, FootballObserver, RoleAssessment};
use crate::r#match::PlayerMatchEndStats;
use crate::r#match::squad::selection::TacticalDuty;
use crate::transfers::tests::kit::{TestDate, TestPlayer, TestTeam};
use crate::{PlayerPositionType, PrivateTalkReason};
use chrono::Duration;

#[test]
fn borrowed_players_work_and_socialise_only_at_the_host() {
    use crate::PlayerClubContract;
    use crate::club::team::TeamSocialSnapshot;
    let mut group = Camp::outfield();
    let day = TestDate::today();
    group.players.find_mut(1).unwrap().contract_loan = Some(PlayerClubContract::new_loan(
        10_000,
        day + Duration::days(60),
        99,
        1,
        group.club_id,
    ));
    assert_eq!(TeamSocialSnapshot::squad_size(&group), 2);
    assert_eq!(
        Camp::work(&group, TrainingType::TeamShape, &[], day).len(),
        2
    );
    group.club_id = 99;
    assert_eq!(TeamSocialSnapshot::squad_size(&group), 1);
    assert_eq!(
        Camp::work(&group, TrainingType::TeamShape, &[], day).len(),
        1
    );
}

#[test]
fn the_specialist_takes_only_the_work_he_teaches() {
    use crate::{StaffClubContract, StaffCollection, StaffPosition, StaffStatus, StaffStub};
    let day = TestDate::today();
    let mut team = Camp::team(12, PlayerPositionType::Goalkeeper);
    let staff = |id, role| {
        let mut s = StaffStub::build();
        s.id = id;
        s.contract = Some(StaffClubContract::new(
            30_000,
            day + Duration::days(50),
            role,
            StaffStatus::Active,
        ));
        s
    };
    team.staffs = StaffCollection::new(vec![
        staff(41, StaffPosition::Coach),
        staff(42, StaffPosition::FitnessCoach),
        staff(43, StaffPosition::GoalkeeperCoach),
    ]);
    let took = |team: &Team, kind| {
        Camp::work(team, kind, &[1], day)[0]
            .report
            .as_ref()
            .unwrap()
            .coach
    };
    for kind in [
        TrainingType::Endurance,
        TrainingType::Strength,
        TrainingType::Speed,
    ] {
        assert_eq!(took(&team, kind), 42);
    }
    assert_eq!(took(&team, TrainingType::GoalkeeperTraining), 43);
    for kind in [
        TrainingType::TeamShape,
        TrainingType::Passing,
        TrainingType::Recovery,
    ] {
        assert_eq!(took(&team, kind), 41);
    }
    team.staffs = StaffCollection::new(vec![staff(41, StaffPosition::Coach)]);
    assert_eq!(took(&team, TrainingType::Speed), 41);
    assert_eq!(took(&team, TrainingType::GoalkeeperTraining), 41);
}

struct Camp;

impl Camp {
    fn player(id: u32, craft: f32, role: PlayerPositionType) -> Player {
        let mut p = TestPlayer::new(id)
            .age(if id == 1 { 19 } else { 31 })
            .ability(115)
            .skills_match_ability()
            .position(role)
            .fit()
            .build();
        p.skills.technical.crossing = craft;
        p.skills.technical.technique = craft;
        p.skills.goalkeeping.kicking = craft;
        p.skills.goalkeeping.handling = craft;
        p.skills.goalkeeping.reflexes = craft;
        p.skills.physical.agility = craft;
        p.attributes.professionalism = 13.0;
        p.attributes.ambition = 14.0;
        p.happiness.morale = 65.0;
        p
    }

    fn team(club: u32, role: PlayerPositionType) -> Team {
        TestTeam::new(21)
            .club_id(club)
            .reputation(1800)
            .players(vec![
                Self::player(1, 8.0, role),
                Self::player(2, 20.0, role),
            ])
            .build()
    }

    fn outfield() -> Team {
        Self::team(12, PlayerPositionType::DefenderRight)
    }

    fn work(
        team: &Team,
        kind: TrainingType,
        ids: &[u32],
        day: NaiveDate,
    ) -> Vec<PlayerTrainingResult> {
        let session = TrainingSession {
            session_type: kind,
            intensity: TrainingIntensity::Moderate,
            duration_minutes: 60,
            focus_positions: Vec::new(),
            participants: ids.to_vec(),
        };
        TeamTraining::execute_training_session(
            team,
            &session,
            0,
            day.and_hms_opt(9, 0, 0).unwrap(),
            0.6,
        )
    }

    fn work_with(team: &mut Team, kind: TrainingType, day: NaiveDate) {
        let results = Self::work(team, kind, &[], day);
        let result = results.iter().find(|r| r.player_id == 1).unwrap();
        let p = team.players.find_mut(1).unwrap();
        result.apply_to_player(p, day);
        result.apply_to_player(p, day);
    }

    fn scores(team: &Team, kind: TrainingType, date: NaiveDate) -> (f32, f32, f32) {
        let r = Self::work(team, kind, &[1], date);
        let score = r[0].outcome.as_ref().unwrap();
        (score.effort_score, score.focus_score, score.execution_score)
    }

    fn learn(team: &mut Team, day: NaiveDate) {
        Self::work_with(team, TrainingType::Crossing, day);
    }

    fn aim(p: &mut Player, day: NaiveDate, left: i64) {
        p.mind.career.objective = Some(Objective {
            reason: GoalKind::KeepImproving,
            plan: None,
            club: 12,
            action: Action::Practise(SkillKey::Crossing),
            measure: Measure::Work(SkillKey::Crossing),
            target: 4,
            baseline: 0,
            progress: 0,
            chosen: day,
            review: day + Duration::days(left),
            strength: 0.85,
            fallback: None,
        });
    }
}

#[test]
fn shared_work_t01() {
    let day = TestDate::today();
    let mut group = Camp::outfield();
    Camp::learn(&mut group, day);
    let next = day + Duration::days(7);
    let player = group.players.find_mut(1).unwrap();
    player.on_spell_change(SpellChange::loan_out(false), 80, next);
    player.begin_registration();
    player.reset_on_club_change();
    assert_eq!(player.statistics.total_games(), 0);
    assert_eq!(player.example_for(next).unwrap().teammate, 2);
    let focus = Camp::scores(&group, TrainingType::Crossing, next).1;
    group
        .players
        .find_mut(1)
        .unwrap()
        .mind
        .professional
        .examples = [None; 3];
    assert!(focus > Camp::scores(&group, TrainingType::Crossing, next).1);
}

#[test]
fn shared_work_t02() {
    let day = TestDate::today();
    let mut group = Camp::team(80, PlayerPositionType::DefenderRight);
    Camp::learn(&mut group, day);
    let player = group.players.find_mut(1).unwrap();
    let back = day + Duration::days(30);
    player.on_spell_change(SpellChange::loan_return(80, false), 12, back);
    player.begin_registration();
    player.reset_on_club_change();
    assert_eq!(player.example_for(back).unwrap().club, 80);
    assert_eq!(player.mind.career.football.minutes, 0);
    assert_eq!(player.statistics.total_games(), 0);
    assert!(player.decision_history.assurance_outcomes.is_empty());
    assert!(player.promises().is_empty());
}

#[test]
fn shared_work_t03() {
    let date = TestDate::today();
    let mut team = Camp::outfield();
    let apart = Camp::work(&team, TrainingType::Crossing, &[1], date);
    assert!(apart[0].example.is_none());
    team.players
        .find_mut(2)
        .unwrap()
        .player_attributes
        .is_injured = true;
    let absent = Camp::work(&team, TrainingType::Crossing, &[], date);
    assert_eq!(absent.len(), 1);
    assert!(absent[0].example.is_none());
}

#[test]
fn shared_work_t04() {
    let date = TestDate::today();
    let mut team = Camp::outfield();
    let mut forward = Camp::player(3, 10.0, PlayerPositionType::Striker);
    forward.player_attributes.world_reputation = 9800;
    forward.skills.technical.finishing = 20.0;
    team.players.add(forward);
    Camp::aim(team.players.find_mut(1).unwrap(), date, 28);
    let first = Camp::work(&team, TrainingType::Crossing, &[1, 2, 3], date);
    let reversed = Camp::work(&team, TrainingType::Crossing, &[1, 3, 2], date);
    assert_eq!(first[0].example.unwrap().teammate, 2);
    assert_eq!(first[0].example, reversed[0].example);
    assert!(first[1].example.is_none());
}

#[test]
fn shared_work_t05() {
    let day = TestDate::today();
    let mut group = Camp::team(12, PlayerPositionType::Goalkeeper);
    Camp::work_with(&mut group, TrainingType::GoalkeeperTraining, day);
    let p = group.players.find_mut(1).unwrap();
    p.review_objective(&MindSituation::neutral(), day, 12);
    assert_eq!(
        p.mind.career.objective.unwrap().measure,
        Measure::Work(SkillKey::GkKicking)
    );
}

#[test]
fn shared_work_t06() {
    let day = TestDate::today();
    let mut group = Camp::outfield();
    for offset in [0, 7] {
        let date = day + Duration::days(offset);
        group
            .players
            .find_mut(1)
            .unwrap()
            .decision_history
            .last_mentoring_session = Some((date, 2, true));
        Camp::learn(&mut group, date);
    }
    let p = group.players.find(1).unwrap();
    let today = day + Duration::days(7);
    assert_eq!(p.example_for(today).unwrap().help, 2);
    assert!(p.mind.professional.seek_help(2, today) > 0.0);
    assert!(p.relations.get_player(2).is_none());
}

#[test]
fn shared_work_t07() {
    let mut group = Camp::outfield();
    let day = TestDate::today();
    Camp::learn(&mut group, day);
    let peer = group.players.find_mut(2).unwrap();
    let position = peer.position();
    let line = PlayerMatchEndStats::neutral(position.position_group(), 90, 7.3);
    for week in 1..=3 {
        TestDisplay::record_for_team(
            peer,
            day + Duration::weeks(week),
            position,
            &line,
            TeamType::Main,
        );
    }
    let review = day + Duration::weeks(4);
    let mut squads = TeamCollection::new(vec![group]);
    squads.notice_peer_progress(12, review);
    let learner = squads.players_mut().find(|p| p.id == 1).unwrap();
    assert!(learner.same_route(12, review));
    learner.review_objective(&MindSituation::neutral(), review, 12);
    assert_eq!(
        learner.mind.career.objective.unwrap().action,
        Action::SeekAssessment
    );
    assert_eq!(
        learner.objective_request(review),
        Some(PrivateTalkReason::Development)
    );
    assert_eq!(learner.example_for(review).unwrap().observed, day);
}

#[test]
fn shared_work_t08() {
    let day = TestDate::today();
    let mut group = Camp::outfield();
    let mut strength = Vec::new();
    for week in 0..4 {
        let date = day + Duration::weeks(week);
        Camp::learn(&mut group, date);
        let p = group.players.find(1).unwrap();
        let seen = p.example_for(date).unwrap();
        assert_eq!(seen.contacts, week as u8 + 1);
        strength.push(i32::from(seen.salience));
    }
    assert!(strength[3] - strength[2] <= strength[1] - strength[0]);
    let p = group.players.find_mut(1).unwrap();
    p.skills.technical.crossing = 20.0;
    assert!(p.example_for(day + Duration::weeks(4)).is_none());
}

#[test]
fn shared_work_t09() {
    let day = TestDate::today();
    let mut group = Camp::outfield();
    Camp::learn(&mut group, day);
    let p = group.players.find_mut(1).unwrap();
    let example = p.example_for(day).unwrap();
    for (from, to, offset) in [(12, 80, 40), (80, 90, 90)] {
        p.on_spell_change(
            SpellChange::transfer(from, false),
            to,
            day + Duration::days(offset),
        );
        p.begin_registration();
        p.reset_on_club_change();
    }
    let later = day + Duration::days(120);
    assert_eq!(p.example_for(later), Some(example));
    assert!(example.remaining(later) < example.remaining(day));
    assert!(p.example_for(day + Duration::days(650)).is_none());
}

#[test]
fn shared_work_t10() {
    let day = TestDate::today();
    let mut group = Camp::outfield();
    Camp::aim(group.players.find_mut(1).unwrap(), day, 20);
    let ordinary = Camp::scores(&group, TrainingType::Crossing, day);
    group.players.find_mut(1).unwrap().happiness.arrival = Some(Arrival::sole_offer(12, day));
    let grateful = Camp::scores(&group, TrainingType::Crossing, day);
    assert!(grateful.0 > ordinary.0 && grateful.1 > ordinary.1);
    assert_eq!(grateful.2, ordinary.2);
}

#[test]
fn shared_work_t11() {
    let day = TestDate::today();
    let mut group = Camp::outfield();
    let scores = |team: &Team| {
        (
            Camp::scores(team, TrainingType::Crossing, day).1,
            Camp::scores(team, TrainingType::Shooting, day).1,
        )
    };
    Camp::aim(group.players.find_mut(1).unwrap(), day, 35);
    let far = scores(&group);
    Camp::aim(group.players.find_mut(1).unwrap(), day, 3);
    let near = scores(&group);
    assert!(near.0 > far.0);
    assert_eq!(near.1, far.1);
}

#[test]
fn shared_work_t12() {
    let day = TestDate::today();
    let mut group = Camp::outfield();
    Camp::learn(&mut group, day);
    let next = day + Duration::days(7);
    let before = Camp::work(&group, TrainingType::Crossing, &[1], next);
    let player = group.players.find_mut(1).unwrap();
    Camp::aim(player, day, 10);
    player.happiness.arrival = Some(Arrival::sole_offer(12, day));
    let after = Camp::work(&group, TrainingType::Crossing, &[1], next);
    let a = &before[0];
    let b = &after[0];
    assert_eq!(a.effects.physical_load_units, b.effects.physical_load_units);
    assert_eq!(a.effects.work.total_reps(), b.effects.work.total_reps());
    let a = a.outcome.as_ref().unwrap();
    let b = b.outcome.as_ref().unwrap();
    assert!((0.0..=2.0).contains(&(b.effort_score - a.effort_score)));
    assert!((0.0..=2.0).contains(&(b.focus_score - a.focus_score)));
    assert_eq!(b.execution_score, a.execution_score);
}

#[test]
fn shared_work_t13() {
    let day = TestDate::today();
    let mut group = Camp::outfield();
    for week in 0..3 {
        Camp::learn(&mut group, day + Duration::weeks(week));
    }
    let next = day + Duration::weeks(3);
    group.players.find_mut(1).unwrap().happiness.morale = 22.0;
    let discouraged = Camp::scores(&group, TrainingType::Crossing, next);
    assert!(discouraged.1 < discouraged.2);
    Camp::aim(group.players.find_mut(1).unwrap(), next, 14);
    let supported = Camp::scores(&group, TrainingType::Crossing, next);
    assert!(supported.1 > supported.2);
}

#[test]
fn shared_work_t14() {
    let day = TestDate::today();
    let mut group = Camp::outfield();
    let learner = group.players.find_mut(1).unwrap();
    learner.attributes.professionalism = 20.0;
    learner.skills.mental.work_rate = 20.0;
    learner.skills.mental.determination = 20.0;
    learner.skills.technical.crossing = 3.0;
    learner.skills.technical.technique = 5.0;
    Camp::aim(learner, day, 14);
    Camp::learn(&mut group, day);
    let learner = group.players.find(1).unwrap();
    let report = learner.training_history.session_reports().last().unwrap();
    let drill = report.drill.unwrap();
    assert!(drill.effort > 15.0 && drill.execution < 6.0);
    assert_eq!(learner.mind.career.objective.unwrap().progress, 1);
}

#[test]
fn shared_work_t15() {
    let day = TestDate::today();
    let mut group = Camp::outfield();
    let before = Camp::scores(&group, TrainingType::LightRecovery, day);
    let player = group.players.find_mut(1).unwrap();
    player.happiness.arrival = Some(Arrival::sole_offer(12, day));
    Camp::aim(player, day, 21);
    assert_eq!(
        before,
        Camp::scores(&group, TrainingType::LightRecovery, day)
    );
    group
        .players
        .find_mut(1)
        .unwrap()
        .player_attributes
        .condition = 1500;
    let limited = Camp::work(&group, TrainingType::Crossing, &[], day);
    assert_eq!(limited.len(), 1);
    assert!(limited[0].example.is_none());
    assert_eq!(
        group
            .players
            .find(1)
            .unwrap()
            .training_history
            .session_reports()
            .count(),
        0
    );
}

#[test]
fn shared_work_t16() {
    let day = TestDate::today();
    let profile = CoachProfile::neutral();
    let assessment = |group: &Team| {
        let player = group.players.find(1).unwrap();
        RoleAssessment::read(
            player,
            player.position(),
            TacticalDuty::Attack,
            FootballObserver::Staff {
                profile: &profile,
                club: Some(12),
                team: Some(21),
            },
            day,
        )
    };
    let mut one = Camp::outfield();
    let mut two = Camp::outfield();
    Camp::aim(two.players.find_mut(1).unwrap(), day, 14);
    assert_eq!(assessment(&one), assessment(&two));
    Camp::learn(&mut one, day);
    Camp::learn(&mut two, day);
    assert!(assessment(&two).duty.unwrap().level > assessment(&one).duty.unwrap().level);
    let observed = assessment(&two);
    two.players.find_mut(1).unwrap().mind.career.objective = None;
    assert_eq!(assessment(&two), observed);
}
