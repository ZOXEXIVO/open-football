use super::*;
use crate::club::player::development::SessionWork;
use crate::club::player::events::{MatchOutcome, MatchParticipation};
use crate::club::player::mind::GoalKind;
use crate::club::player::mind::objective::{Measure, Objective};
use crate::club::player::statistics::TestDisplay;
use crate::club::player::training::observation::TrainingPlace;
use crate::club::player::training::result::PlayerTrainingResult;
use crate::club::player::training::{DrillReport, SessionReport};
use crate::club::staff::{StaffClubContract, StaffPosition, StaffStatus, StaffStub};
use crate::r#match::PlayerMatchEndStats;
use crate::transfers::tests::kit::{TestCountry, TestDate, TestPlayer, TestTeam};
use crate::{
    MatchSelectionContext, SelectionDecisionScope, SelectionOmissionReason, SelectionRole,
    StaffCollection, TeamType, TrainingType,
};
use PlayerPositionType::*;

struct Trial;

impl Trial {
    fn day(n: i64) -> NaiveDate {
        TestDate::today() + Duration::days(n)
    }

    fn coach(id: u32, position: StaffPosition) -> Staff {
        let mut s = StaffStub::build();
        s.id = id;
        s.contract = Some(StaffClubContract::new(
            1,
            Self::day(730),
            position,
            StaffStatus::Active,
        ));
        s.staff_attributes.coaching.defending = 15;
        s.staff_attributes.coaching.technical = 15;
        s.staff_attributes.coaching.working_with_youngsters = 4;
        s.staff_attributes.goalkeeping.handling = 15;
        s.staff_attributes.mental.man_management = 15;
        s
    }

    fn team() -> Team {
        let mut team = TestTeam::new(70).club_id(7).build();
        team.staffs = StaffCollection::new(vec![Self::coach(8, StaffPosition::Manager)]);
        team
    }

    fn player(id: u32, role: PlayerPositionType) -> Player {
        let mut p = TestPlayer::new(id)
            .age(28)
            .position(role)
            .ability(115)
            .skills_match_ability()
            .fit()
            .build();
        p.attributes.professionalism = 14.0;
        p.attributes.pressure = 12.0;
        p.attributes.adaptability = 13.0;
        p.attributes.ambition = 14.0;
        p.happiness.morale = 70.0;
        p
    }

    fn ask(player: &mut Player, action: Action) {
        player.mind.career.objective = Some(Objective {
            action,
            reason: GoalKind::KeepImproving,
            plan: None,
            club: 7,
            measure: Measure::Minutes,
            target: 30,
            progress: 0,
            baseline: 0,
            chosen: Self::day(0),
            review: Self::day(38),
            strength: 0.9,
            fallback: None,
        });
    }

    fn propose(team: &Team, p: &Player, share: f32) -> CoachingPlan {
        CoachingPlan::propose(
            p,
            team,
            team.staffs.social_head_coach().unwrap(),
            Self::day(0),
            share,
            true,
        )
    }

    fn plan(p: &mut Player) -> CoachingPlan {
        let plan = Self::propose(&Self::team(), p, 0.12);
        assert!(plan.accepted(), "{plan:?}");
        p.agree_coaching(plan);
        plan
    }

    fn drill(day: i64, effort: f32) -> SessionReport {
        SessionReport {
            drill: Some(DrillReport {
                effort,
                execution: 13.0,
                focus: 11.0,
            }),
            date: Self::day(day),
            registration: 0,
            place: TrainingPlace {
                club: Some(7),
                team: Some(70),
            },
            session: TrainingType::Crossing,
            ordinal: 0,
            coach: 8,
            position: DefenderLeft,
            grade: 12.0,
        }
    }

    fn attend(p: &mut Player, effort: f32) {
        let plan = p.current_coaching().unwrap();
        let mut work = SessionWork::default();
        work.practise(plan.focus, 0.5);
        let start = (plan.id.made_on - Self::day(0)).num_days();
        for day in 1..=4 {
            let mut session = Self::drill(start + day, effort);
            session.registration = p.registration;
            p.attended_work(&session, &work);
            p.attended_work(&session, &work);
        }
    }

    fn review(p: &mut Player, share: f32) -> CoachingPlan {
        let plan = *p.current_coaching().unwrap();
        let coach = Self::coach(8, StaffPosition::Manager);
        let decision = p.review_work(plan, &coach, plan.review, share).unwrap();
        p.agree_coaching(decision);
        decision
    }

    fn play(p: &mut Player, role: PlayerPositionType, n: i64, goal: bool) {
        let mut stats = PlayerMatchEndStats::neutral(role.position_group(), 75, 7.3);
        stats.goals = u16::from(goal);
        stats.tackles = 2;
        if role == Goalkeeper {
            stats.zone_stats.gk_failed_claims_to_shot = 1;
        }
        let date = Self::day(n);
        let mut sheet = Self::player(p.id, role);
        TestDisplay::record_for_team(&mut sheet, date, role, &stats, TeamType::Main);
        let game = MatchOutcome {
            appearance: sheet.statistics.appearance_evidence().last().cloned(),
            stats: &stats,
            effective_rating: 7.3,
            participation: MatchParticipation::Starter,
            is_friendly: false,
            is_cup: false,
            competition_slug: "league",
            is_motm: false,
            team_goals_for: 1,
            team_goals_against: 0,
            league_weight: 1.0,
            world_weight: 1.0,
            is_derby: false,
            team_won: true,
            team_lost: false,
            is_continental: false,
            opponent_team_id: Some(999),
            opponent_club_id: None,
            played_for: None,
            club_id: 7,
            team_id: 70,
            standard_of_football: 1.0,
            penalties_saved: 0,
            penalties_missed: 0,
            slot: Some(role),
            won_tie: false,
            match_season_year: 0,
            date,
        };
        p.mind.career.observe_football(&game);
        p.record_plan_game(&game);
    }
}

#[test]
fn coaching_c01() {
    let mut p = Trial::player(1, DefenderRight);
    p.mind.career.football.senior_opening = true;
    Trial::ask(&mut p, Action::SeekAssessment);
    let plan = Trial::plan(&mut p);
    assert!(plan.requested && plan.share < 0.25 && plan.review > Trial::day(0));
    assert_eq!(plan.focus, SkillKey::Crossing);
    assert!(p.promises.is_empty() && !p.can_discuss_work(Trial::day(0)));
}

#[test]
fn coaching_c02() {
    let mut p = Trial::player(1, DefenderLeft);
    let mut coach = Trial::coach(8, StaffPosition::Manager);
    let day = Trial::day(0);
    for n in [-2, -1] {
        let mut s = Trial::drill(n, 11.0);
        s.drill.as_mut().unwrap().execution = 6.0;
        let mut report = PlayerTrainingResult::empty(p.id);
        report.report = Some(s);
        report.apply_to_player(&mut p, Trial::day(n));
    }
    assert!(p.work_priority(&coach, day).is_some());
    coach.staff_attributes.mental.man_management = 4;
    assert!(p.work_priority(&coach, day).is_none());
    assert!(!Trial::propose(&Trial::team(), &p, 0.3).requested);
}

#[test]
fn coaching_c03() {
    for goal in [false, true] {
        let mut p = Trial::player(1, MidfielderLeft);
        Trial::ask(&mut p, Action::Practise(SkillKey::Finishing));
        let plan = Trial::plan(&mut p);
        assert_eq!(plan.reply, Reply::JointTrial);
        Trial::attend(&mut p, 14.0);
        Trial::play(&mut p, DefenderLeft, 7, goal);
        let verdict = Trial::review(&mut p, 0.4).feedback.unwrap();
        assert_eq!(
            verdict.advice,
            if goal {
                Advice::ContinueTrial
            } else {
                Advice::EndTrial
            }
        );
    }
}

#[test]
fn coaching_c04() {
    let mut p = Trial::player(1, MidfielderRight);
    p.attributes.adaptability = 3.0;
    Trial::ask(&mut p, Action::Practise(SkillKey::Crossing));
    let before = p.mind.career.objective;
    let plan = Trial::propose(&Trial::team(), &p, 0.8);
    assert_eq!(plan.reply, Reply::Decline);
    p.agree_coaching(plan);
    assert!(p.current_coaching().is_none() && p.mind.career.football.role_trial.is_none());
    assert_eq!(p.mind.career.objective, before);
}

#[test]
fn coaching_c05() {
    let mut p = Trial::player(1, MidfielderLeft);
    let plan = Trial::plan(&mut p);
    assert_eq!(plan.position, Some(DefenderLeft));
    assert_eq!(
        p.coaching_at(Trial::day(1)).unwrap().focus,
        SkillType::Tackling
    );
    Trial::attend(&mut p, 13.0);
    Trial::play(&mut p, MidfielderLeft, 6, true);
    Trial::play(&mut p, DefenderLeft, 12, false);
    let decision = Trial::review(&mut p, 0.4);
    assert_eq!(decision.work.performances, 1);
    assert_eq!(decision.feedback.unwrap().advice, Advice::ContinueTrial);
}

#[test]
fn coaching_c06() {
    let mut team = Trial::team();
    let mut p = Trial::player(1, DefenderRight);
    p.mind.career.football.weakness = Some((SkillKey::Crossing, 3, Trial::day(-1)));
    assert!(p.has_supported_request(Trial::day(0)));
    let work = Trial::propose(&team, &p, 0.2);
    p.agree_coaching(work);
    team.players.add(p);
    let next = Trial::player(2, DefenderLeft);
    let later = Trial::propose(&team, &next, 0.2);
    assert_eq!(later.reply, Reply::Defer);
    assert!(later.specialist.is_none() && later.review > work.id.made_on);
    assert_eq!(work.specialist, Some(8));
}

#[test]
fn coaching_c07() {
    let mut p = Trial::player(1, DefenderRight);
    let day = Trial::day(1);
    let coach = Trial::coach(8, StaffPosition::Manager);
    Trial::ask(&mut p, Action::PlayForSelection(None));
    p.attributes.ambition = 6.0;
    assert!(p.work_priority(&coach, day).is_none());
    p.attributes.ambition = 16.0;
    p.happiness.starter_ratio = 0.1;
    assert!(p.work_priority(&coach, day).is_some());
    let plan = Trial::plan(&mut p);
    assert!(plan.requested && p.promises.is_empty());
}

#[test]
fn coaching_c08() {
    let mut p = Trial::player(1, DefenderRight);
    let mut q = p.clone();
    for player in [&mut p, &mut q] {
        let plan = Trial::plan(player);
        Trial::attend(player, 13.0);
        assert_eq!(plan.id.speaker, Some(8));
    }
    Trial::review(&mut p, 0.5);
    let first = *q.current_coaching().unwrap();
    q.delay_review(first.id, first.review);
    q.delay_review(first.id, first.review + Duration::days(7));
    p.begin_registration();
    q.begin_registration();
    let day = Trial::day(60);
    assert!(
        p.personal_promise_trust(8, None, Some(day)) > q.personal_promise_trust(8, None, Some(day))
    );
    let coach = Trial::coach(8, StaffPosition::Manager);
    assert!(
        p.receive_feedback(Advice::Compete, &coach, day)
            > q.receive_feedback(Advice::Compete, &coach, day)
    );
}

#[test]
fn coaching_c09() {
    let mut p = Trial::player(1, DefenderRight);
    Trial::plan(&mut p);
    Trial::attend(&mut p, 14.0);
    let plan = Trial::review(&mut p, 0.1);
    assert_eq!(plan.work.applied, 4);
    assert_eq!(plan.work.performances, 0);
    assert_eq!(plan.feedback.unwrap().advice, Advice::ExplainCover);
    assert!(p.decision_history.assurance_outcomes[0].kept);
}

#[test]
fn coaching_c10() {
    let mut p = Trial::player(1, DefenderRight);
    Trial::plan(&mut p);
    Trial::attend(&mut p, 6.0);
    Trial::play(&mut p, DefenderRight, 7, false);
    let plan = Trial::review(&mut p, 0.7);
    assert_eq!(
        (plan.work.executed, plan.work.applied, plan.work.good),
        (4, 0, 1)
    );
    assert_eq!(plan.feedback.unwrap().advice, Advice::ChallengePreparation);
    assert!(p.decision_history.assurance_outcomes[0].kept);
}

#[test]
fn coaching_c11() {
    let mut p = Trial::player(1, DefenderRight);
    p.mind.career.football.weakness = Some((SkillKey::Crossing, 1, Trial::day(-1)));
    Trial::plan(&mut p);
    Trial::attend(&mut p, 14.0);
    let plan = Trial::review(&mut p, 0.5);
    let mut work = SessionWork::default();
    work.practise(SkillKey::Crossing, 0.1);
    assert_eq!(p.work_response(plan.review, &work), 0.0);
    assert!(p.work_response(Trial::day(43), &work) > 0.0);
    assert_eq!(
        p.work_response(Trial::day(43), &SessionWork::default()),
        0.0
    );
    assert_eq!(p.work_response(Trial::day(75), &work), 0.0);
}

#[test]
fn coaching_c12() {
    let mut team = Trial::team();
    let mut p = Trial::player(1, Goalkeeper);
    Trial::play(&mut p, Goalkeeper, -1, false);
    Trial::play(&mut p, Goalkeeper, -1, false);
    team.players.add(p.clone());
    let day = Trial::day(0);
    assert!(!p.claim_problems(day));
    let plan = p.coaching_conversation(&team, 0.0, 8, day, true).unwrap();
    assert_eq!(plan.feedback.unwrap().advice, Advice::ProtectConfidence);
    p.agree_coaching(plan);
    assert!(p.mind.professional.feels_rated() > 0.0);
    assert!(p.decision_history.assurance_outcomes.is_empty());
}

#[test]
fn coaching_c13() {
    let mut team = Trial::team();
    team.staffs = StaffCollection::new(vec![
        Trial::coach(8, StaffPosition::Manager),
        Trial::coach(9, StaffPosition::GoalkeeperCoach),
    ]);
    let mut p = Trial::player(1, Goalkeeper);
    Trial::play(&mut p, Goalkeeper, -8, false);
    Trial::play(&mut p, Goalkeeper, -1, false);
    assert!(p.claim_problems(Trial::day(0)));
    let plan = Trial::propose(&team, &p, 0.6);
    assert_eq!(plan.specialist, Some(9));
    assert_eq!(plan.focus, SkillKey::GkHandling);
    assert!(!p.claim_problems(Trial::day(56)));
}

#[test]
fn coaching_c14() {
    let mut p = Trial::player(1, DefenderRight);
    let mut coach = Trial::coach(8, StaffPosition::Manager);
    coach.staff_attributes.mental.man_management = 4;
    Trial::plan(&mut p);
    Trial::attend(&mut p, 7.0);
    let mut q = p.clone();
    q.attributes.pressure = 1.0;
    q.attributes.professionalism = 3.0;
    let review = |p: &Player| {
        p.review_work(*p.current_coaching().unwrap(), &coach, Trial::day(42), 0.6)
            .unwrap()
    };
    let (a, b) = (review(&p), review(&q));
    assert_eq!(a.work.applied, b.work.applied);
    assert_eq!(a.feedback.unwrap().advice, b.feedback.unwrap().advice);
    assert!(a.feedback.unwrap().response > 0.0 && b.feedback.unwrap().response < 0.0);
}

#[test]
fn coaching_c15() {
    let mut p = Trial::player(1, MidfielderLeft);
    Trial::plan(&mut p);
    Trial::attend(&mut p, 14.0);
    p.player_attributes.is_injured = true;
    let extended = Trial::review(&mut p, 0.2);
    assert_eq!(extended.work.applied, 4);
    assert!(extended.extension && extended.feedback.is_none());
    assert!(p.decision_history.assurance_outcomes.is_empty());
    p.player_attributes.is_injured = false;
    Trial::play(&mut p, DefenderLeft, 53, false);
    let verdict = Trial::review(&mut p, 0.2);
    assert_eq!(verdict.feedback.unwrap().advice, Advice::ContinueTrial);
    p.agree_coaching(verdict);
    assert_eq!(p.decision_history.assurance_outcomes.len(), 1);
}

#[test]
fn coaching_c16() {
    let mut p = Trial::player(1, DefenderRight);
    p.happiness.starter_ratio = 0.95;
    p.happiness.appearances_tracked = 20;
    let ctx = MatchSelectionContext {
        scope: SelectionDecisionScope::DroppedToBench,
        reason: SelectionOmissionReason::TeammatePreferredForTacticalBalance,
        comparison: None,
        role: SelectionRole::Fullback,
        match_importance: 0.92,
        repeated: true,
        is_friendly: false,
        explained_by_coach: false,
    };
    p.on_match_dropped_with_context(ctx.clone());
    assert!(!p.decisive_omissions(Trial::day(0)));
    for e in &mut p.happiness.recent_events {
        e.days_ago = 7;
    }
    p.on_match_dropped_with_context(ctx);
    let mut team = Trial::team();
    team.players.add(p.clone());
    let plan = p
        .coaching_conversation(&team, 0.0, 8, Trial::day(0), true)
        .unwrap();
    assert_eq!(plan.feedback.unwrap().duty, Some(SelectionRole::Fullback));
    p.agree_coaching(plan);
    assert!(p.promises.is_empty() && p.decision_history.assurance_outcomes.is_empty());
}

#[test]
fn coaching_c17() {
    for loyal in [true, false] {
        let mut p = Trial::player(1, DefenderRight);
        p.attributes.loyalty = if loyal { 20.0 } else { 2.0 };
        Trial::plan(&mut p);
        Trial::attend(&mut p, 14.0);
        Trial::review(&mut p, 0.1);
        let team = Trial::team();
        let follow = CoachingPlan::propose(
            &p,
            &team,
            team.staffs.social_head_coach().unwrap(),
            Trial::day(60),
            0.1,
            true,
        );
        p.agree_coaching(follow);
        Trial::attend(&mut p, 14.0);
        let second = Trial::review(&mut p, 0.1);
        assert_eq!(second.feedback.unwrap().advice, Advice::SeekPlacement);
        assert_eq!(p.mind.career.football.closed_on.is_none(), loyal);
    }
}

#[test]
fn coaching_c18() {
    let mut p = Trial::player(1, MidfielderRight);
    let original = Trial::plan(&mut p);
    Trial::attend(&mut p, 15.0);
    p.attributes.adaptability = 3.0;
    let next = Trial::coach(9, StaffPosition::Manager);
    let offer = CoachingPlan::propose(&p, &Trial::team(), &next, Trial::day(9), 0.9, true);
    assert_eq!(offer.target, 1);
    assert_eq!(offer.reply, Reply::Decline);
    p.agree_coaching(offer);
    assert_eq!(p.current_coaching().unwrap().id, original.id);
    assert_eq!(p.current_coaching().unwrap().work.applied, 4);
    assert!(p.decision_history.assurance_outcomes.is_empty());
    let pending = *p.current_coaching().unwrap();
    let review = p.review_work(pending, &next, pending.review, 0.5).unwrap();
    assert_eq!(review.feedback.unwrap().reviewer, Some(next.id));
    assert_eq!(review.id.speaker, original.id.speaker);
}

#[test]
fn coaching_c19() {
    let mut p = Trial::player(1, DefenderLeft);
    let plan = Trial::plan(&mut p);
    p.delay_review(plan.id, plan.review);
    p.delay_review(plan.id, plan.review);
    assert!(p.decision_history.assurance_outcomes.is_empty());
    p.delay_review(plan.id, Trial::day(49));
    p.delay_review(plan.id, Trial::day(56));
    assert_eq!(p.decision_history.assurance_outcomes.len(), 1);
    let result = p.decision_history.assurance_outcomes[0];
    assert_eq!(result.id.subject, AssuranceSubject::Coaching);
    assert!(!result.kept);
    assert!(p.mind.professional.feels_rated() < 0.0);
    assert!(
        p.work_priority(&Trial::coach(8, StaffPosition::Manager), Trial::day(65))
            .is_some()
    );
}

#[test]
fn coaching_survives_the_parallel_club_update() {
    use crate::club::BoardResult;
    use crate::club::academy::result::ClubAcademyResult;
    use crate::context::{GlobalContext, SimulationContext};
    use crate::country::CountryClubFanout;
    use crate::league::result::{DeferredGlobalOps, WorldSnapshot};
    use crate::transfers::market::PlacementReachIndex;
    use crate::transfers::market::map::MarketMap;
    use crate::transfers::tests::kit::TestClub;
    use crate::transfers::view::world::WorldPool;
    use crate::{
        ClubFinanceResult, ClubResult, PlayerCollectionResult, StaffCollectionResult, TeamResult,
        TeamTrainingResult,
    };

    let date = Trial::day(0).and_hms_opt(0, 0, 0).unwrap();
    let mut team = Trial::team();
    let mut player = Trial::player(1, DefenderRight);
    Trial::ask(&mut player, Action::Practise(SkillKey::Crossing));
    team.players.add(player);
    let ctx = GlobalContext::new(SimulationContext::new(date)).with_team_behaviour(
        team.id,
        team.team_type,
        None,
        None,
    );
    let behaviour = team
        .behaviour
        .simulate(&mut team.players, &mut team.staffs, ctx);
    assert_eq!(behaviour.manager_talks.len(), 1);
    let result = TeamResult::new(
        team.id,
        PlayerCollectionResult::new(vec![]),
        StaffCollectionResult::new(vec![]),
        behaviour,
        TeamTrainingResult::empty(),
    );
    let club = TestClub::new(7).teams(vec![team]).build();
    let mut country = TestCountry::new(1).clubs(vec![club]).build();
    let result = ClubResult::new(
        7,
        ClubFinanceResult::new(),
        vec![result],
        BoardResult::new(),
        ClubAcademyResult::new(PlayerCollectionResult::new(vec![])),
    );
    let world = WorldSnapshot {
        date,
        country_info: &Default::default(),
        indexes: None,
        world_pool: WorldPool::empty(),
        global_free_agents: &[],
        market_map: &MarketMap::default(),
        placement_reach: &PlacementReachIndex::default(),
    };
    let lookup = CountryClubFanout::reconcile(&mut country);
    CountryClubFanout::run(
        &mut country,
        world,
        vec![result],
        &lookup,
        &mut DeferredGlobalOps::new(),
    );
    let p = country.clubs[0]
        .teams
        .main()
        .unwrap()
        .players
        .find(1)
        .unwrap();
    let plans = &p.decision_history.coaching_plans;
    assert_eq!(
        plans.len(),
        1,
        "the live club worker lost the coaching conversation"
    );
    assert_eq!(plans[0].id.speaker, Some(8));
    assert_eq!(plans[0].id.made_on, date.date());
}
