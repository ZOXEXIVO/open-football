use super::*;
use crate::club::player::mind::access::campaign::{CampaignDates, NextAction};
use crate::club::player::model::usage::DevelopmentGame;
use crate::club::team::fitness::fixture_window::FixtureRun;
use crate::transfers::tests::kit::TestClub;
use crate::transfers::tests::kit::{TestDate, TestPlayer, TestTeam};
use crate::{Club, PlayerClubContract};
use crate::{PlayerPositionType as Shirt, TeamType};
use chrono::Duration;

struct Academy;
impl Academy {
    fn unused(p: &mut Player, owner: u32) {
        // The general squad fixture supplies eight senior displays.
        p.statistics = Default::default();
        let last = TestDate::today() - Duration::days(7);
        let first = last - Duration::days(280);
        let mut run = CampaignDates::first(2025, first);
        p.contract.as_mut().unwrap().started = Some(first);
        p.account_for_season(owner, first, run, true, false);
        run.played(last, true);
        run.closed = true;
        p.account_for_season(owner, last, run, true, false);
    }

    fn player(id: u32, shirt: Shirt, age: u8, level: u8) -> Player {
        TestPlayer::new(id)
            .age(age)
            .position(shirt)
            .ability(level)
            .proven()
            .condition(10000)
            .contract_until(12000, TestDate::on(2029, 6, 30))
            .build()
    }
    fn side(id: u32, kind: TeamType, players: Vec<Player>, plays: bool) -> Team {
        let mut team = TestTeam::new(id)
            .club_id(1)
            .league_id(plays.then_some(id))
            .team_type(kind)
            .players(players)
            .build();
        if plays {
            team.fixture_window.development =
                FixtureRun::dated(&[TestDate::today() + Duration::days(1)], &[], 0.1);
        }
        team
    }
    fn game(days: i64, minutes: u16) -> DevelopmentGame {
        DevelopmentGame {
            date: TestDate::today() - Duration::days(days),
            team: 18,
            club: 1,
            guest: true,
            started: minutes >= 45,
            minutes,
        }
    }
}

#[test]
fn owner_reopens_an_advertised_keeper_and_a_youth_regular_once() {
    let day = TestDate::today();
    let mut club = Academy::crowded();
    let team = &mut club.teams.teams[1];
    let keeper = team.players.find_mut(23).unwrap();
    keeper.last_transfer_date = Some(day - Duration::days(300));
    keeper.statuses.add(day, PlayerStatusType::Loa);
    Academy::unused(keeper, 1);
    let mut wide = Academy::player(71, Shirt::MidfielderLeft, 19, 84);
    Academy::unused(&mut wide, 1);
    wide.mind
        .career
        .history
        .campaign
        .as_mut()
        .unwrap()
        .usage
        .youth = 25;
    for i in 1..=8 {
        wide.record_development_match(Academy::game(i * 7, 90));
    }
    team.players.add(wide);
    for _ in 0..2 {
        club.review_career_access(day);
    }
    for id in [23, 71] {
        let p = club.teams.find(20).unwrap().players.find(id).unwrap();
        let c = p.mind.career.history.campaign.unwrap();
        if id == 23 {
            // The coach is finding a game for an idle youngster. He has
            // neither demanded first-team football nor relaxed his terms.
            assert!(p.mind.career.history.preference.is_none());
            assert!(
                !p.mind
                    .career
                    .objective
                    .is_some_and(|o| o.accepts_placement())
            );
            assert_eq!(p.mind.career.history.waiting_days, 0);
        }
        assert_eq!(c.reviewed, Some(day));
        assert_eq!(
            c.decision.unwrap().action,
            NextAction::SeekLoan,
            "{id} {:?} {:?}",
            p.mind.career.objective,
            p.mind.career.history.home
        );
        assert_eq!(
            club.transfer_plan
                .loan_out_candidates
                .iter()
                .filter(|c| c.player_id == id)
                .count(),
            1
        );
    }
}

#[test]
fn campaign_checks_recovery_control_and_an_existing_loan_before_staging() {
    let day = TestDate::today();
    let mut club = Academy::crowded();
    for (id, owner) in [(22, 9), (23, 1), (24, 1)] {
        let p = club.teams.teams[1].players.find_mut(id).unwrap();
        Academy::unused(p, owner);
        if id == 23 {
            p.player_attributes.is_injured = true;
        }
        if id == 24 {
            p.contract.as_mut().unwrap().expiration = day + Duration::days(45);
        }
    }
    club.review_career_access(day);
    for (id, expected) in [
        (22, NextAction::ReviewSpell),
        (23, NextAction::Recover),
        (24, NextAction::ReviewContract),
    ] {
        let p = club.teams.find(20).unwrap().players.find(id).unwrap();
        let d = p.mind.career.history.campaign.unwrap().decision.unwrap();
        assert_eq!(d.action, expected);
        assert!(d.due > day);
        assert!(
            !club
                .transfer_plan
                .loan_out_candidates
                .iter()
                .any(|r| r.player_id == id)
        );
    }
    club.teams.teams[1]
        .players
        .find_mut(23)
        .unwrap()
        .player_attributes
        .is_injured = false;
    club.review_career_access(day + Duration::days(7));
    assert!(
        club.transfer_plan
            .loan_out_candidates
            .iter()
            .any(|r| r.player_id == 23)
    );
}

#[test]
fn access_requires_a_settled_available_player_and_an_established_programme() {
    let day = TestDate::today();
    let mut p = Academy::player(71, Shirt::Goalkeeper, 19, 92);
    p.contract.as_mut().unwrap().started = Some(day);
    let mut team = Academy::side(20, TeamType::U20, vec![], false);
    let since = day - Duration::days(90);
    assert_eq!(team.career_access(&p, day, day).cause, None);
    assert_eq!(
        team.career_access(&p, day, since).cause,
        Some(Blockage::NoProgramme)
    );
    team.league_id = Some(17);
    assert_eq!(team.career_access(&p, day, since).fixtures, None);
    assert_eq!(team.career_access(&p, day, since).cause, None);
    team.league_id = None;
    p.player_attributes.is_injured = true;
    assert_eq!(team.career_access(&p, day, since).cause, None);
    p.player_attributes.is_injured = false;
    p.player_attributes.is_banned = true;
    assert_eq!(team.career_access(&p, day, since).cause, None);
    p.player_attributes.is_banned = false;
    p.statuses.add(day, PlayerStatusType::Int);
    assert_eq!(team.career_access(&p, day, since).cause, None);
    p.statuses.remove(PlayerStatusType::Int);
    p.contract.as_mut().unwrap().started = Some(since);
    let before = p.happiness.factors.playing_time;
    team.players.add(p);
    let mut club = TestClub::new(1).teams(vec![team]).build();
    club.review_career_access(day);
    let p = club.teams.find(20).unwrap().players.find(71).unwrap();
    let s = p.mind_situation(day, 1, "");
    assert_eq!(s.access.cause, Some(Blockage::NoProgramme));
    assert!(!s.has_playing_view());
    assert_eq!(p.happiness.factors.playing_time, before);
    assert_eq!(p.happiness.eligible_official_matches_since_join, 0);
    assert!(!p.statuses.has(PlayerStatusType::Req));
}

#[test]
fn an_injured_keeper_does_not_count_as_cover_but_his_return_reopens_the_request() {
    let day = TestDate::today();
    let mut deputy = Academy::player(71, Shirt::Goalkeeper, 26, 90);
    Academy::unused(&mut deputy, 1);
    deputy.happiness.starter_ratio = 0.0;
    deputy.happiness.appearances_tracked = 12;
    deputy.happiness.eligible_official_matches_since_join = 12;
    let starter = Academy::player(72, Shirt::Goalkeeper, 28, 115);
    let mut injured = Academy::player(73, Shirt::Goalkeeper, 25, 95);
    injured.player_attributes.is_injured = true;
    let mut team = Academy::side(10, TeamType::Main, vec![deputy, starter, injured], true);
    team.fixture_window.domestic = FixtureRun::dated(&[day + Duration::days(10)], &[], 0.5);
    let mut club = TestClub::new(1).teams(vec![team]).build();
    club.review_career_access(day);
    let players = &mut club.teams.main_mut().unwrap().players;
    let p = players.find(71).unwrap();
    assert!(p.mind.career.history.home.cover);
    assert_eq!(
        p.mind
            .career
            .history
            .campaign
            .unwrap()
            .decision
            .unwrap()
            .action,
        NextAction::Cover(Shirt::Goalkeeper, Some(73))
    );
    assert!(!p.open_to_placement(day));
    assert_eq!(p.mind.career.history.unresolved, Some(day));
    players.find_mut(73).unwrap().player_attributes.is_injured = false;
    let next = day + Duration::days(7);
    club.review_career_access(next);
    let p = club.teams.main().unwrap().players.find(71).unwrap();
    assert!(!p.mind.career.history.home.cover);
    assert!(p.open_to_placement(next));
    assert!(
        club.transfer_plan
            .loan_out_candidates
            .iter()
            .any(|r| r.player_id == 71)
    );
    assert_eq!(p.mind.career.history.unresolved, Some(day));
}

#[test]
fn a_delivered_trial_survives_the_weekly_review_after_expiry() {
    let day = TestDate::today();
    let mut club = Academy::crowded();
    club.teams.main_mut().unwrap().fixture_window.domestic =
        FixtureRun::dated(&[day + Duration::days(10)], &[], 0.5);
    let p = club.teams.teams[1].players.find_mut(23).unwrap();
    Academy::unused(p, 1);
    p.mind.career.football.role_trial = Some((Shirt::Goalkeeper, day + Duration::days(21)));
    club.review_career_access(day);
    let p = club.teams.teams[1].players.find_mut(23).unwrap();
    p.mind.career.history.home.trial.as_mut().unwrap().starts = 2;
    club.review_career_access(day + Duration::days(22));
    let h = club.teams.teams[1]
        .players
        .find(23)
        .unwrap()
        .mind
        .career
        .history;
    assert_eq!(
        h.campaign.unwrap().decision.unwrap().action,
        NextAction::Played
    );
    assert!(h.home.trial.is_none() && h.missed_trial.is_none());
}

#[test]
fn losing_the_only_home_fixture_ends_a_trial_without_recycling_it() {
    let day = TestDate::today();
    let mut club = Academy::crowded();
    let team = club.teams.main_mut().unwrap();
    team.fixture_window.domestic = FixtureRun::dated(&[day + Duration::days(10)], &[], 0.5);
    let p = club.teams.teams[1].players.find_mut(23).unwrap();
    Academy::unused(p, 1);
    p.mind.career.football.role_trial = Some((Shirt::Goalkeeper, day + Duration::days(21)));
    club.review_career_access(day);
    let decision = |c: &Club| {
        c.teams.teams[1]
            .players
            .find(23)
            .unwrap()
            .mind
            .career
            .history
            .campaign
            .unwrap()
            .decision
            .unwrap()
    };
    assert_eq!(decision(&club).action, NextAction::Trial(Shirt::Goalkeeper));
    club.teams.main_mut().unwrap().fixture_window = Default::default();
    for week in [1, 2, 3] {
        club.review_career_access(day + Duration::weeks(week));
        assert_eq!(decision(&club).action, NextAction::SeekLoan);
    }
}

#[test]
fn regular_senior_b_starts_justify_a_dated_review() {
    let day = TestDate::today();
    let mut club = Academy::crowded();
    let team = &mut club.teams.teams[1];
    team.team_type = TeamType::B;
    team.league_reputation = 4000;
    team.league_id = Some(2);
    team.fixture_window.domestic = FixtureRun::dated(&[day + Duration::days(5)], &[], 0.5);
    let p = team.players.find_mut(23).unwrap();
    Academy::unused(p, 1);
    let record = p.mind.career.history.campaign.as_mut().unwrap();
    record.fixtures = 30;
    record.usage.other.starts = 20;
    club.review_career_access(day);
    let h = club.teams.teams[1]
        .players
        .find(23)
        .unwrap()
        .mind
        .career
        .history;
    let decision = h.campaign.unwrap().decision.unwrap();
    assert_eq!(decision.action, NextAction::SeniorReserve);
    assert!(decision.due > day && h.unresolved.is_some());
}

#[test]
fn eligible_omissions_and_a_dated_trial_are_visible_but_do_not_invent_starts() {
    let day = TestDate::today();
    let mut p = Academy::player(71, Shirt::MidfielderLeft, 28, 99);
    let since = day - Duration::days(120);
    p.contract.as_mut().unwrap().started = Some(since);
    let mut team = Academy::side(10, TeamType::Main, vec![], true);
    p.happiness.starter_ratio = 0.0;
    p.happiness.appearances_tracked = 5;
    p.happiness.eligible_official_matches_since_join = 5;
    assert_eq!(team.career_access(&p, day, since).cause, None);
    p.happiness.appearances_tracked = 6;
    p.happiness.eligible_official_matches_since_join = 6;
    assert_eq!(
        team.career_access(&p, day, since).cause,
        Some(Blockage::SeniorOmissions)
    );
    let until = day + Duration::days(21);
    p.mind.career.football.role_trial = Some((Shirt::MidfielderRight, until));
    team.fixture_window.domestic = FixtureRun::dated(&[day + Duration::days(3)], &[], 0.5);
    team.players.add(p);
    let mut club = TestClub::new(1).teams(vec![team]).build();
    club.review_career_access(day);
    let p = club.teams.teams[0].players.find_mut(71).unwrap();
    let view = p.mind_situation(day, 1, "");
    assert!(view.has_playing_view());
    assert_eq!(view.access.trial.unwrap().until, until);
    p.happiness.eligible_official_matches_since_join += 2;
    club.review_career_access(until);
    let p = club.teams.main().unwrap().players.find(71).unwrap();
    assert_eq!(p.mind.career.history.cause, Some(Blockage::TrialMissed));
    assert_eq!(p.mind.career.history.home.starts, 0);
}

#[test]
fn history_belongs_to_the_owner_across_assignments_contracts_and_loans() {
    let day = TestDate::today();
    let mut p = Academy::player(71, Shirt::Goalkeeper, 19, 92);
    let mut access = CareerAccess {
        club: 1,
        team: 20,
        available: true,
        settled: true,
        fixtures: Some(0),
        cause: Some(Blockage::NoProgramme),
        ..Default::default()
    };
    p.mind.career.history.observe(1, day, access);
    p.begin_registration();
    p.contract.as_mut().unwrap().expiration += Duration::days(365);
    access.team = 10;
    access.cause = None;
    access.internal = true;
    p.mind
        .career
        .history
        .observe(1, day + Duration::days(365), access);
    p.begin_registration();
    p.contract_loan = Some(PlayerClubContract::new_loan(
        5000,
        day + Duration::days(500),
        1,
        10,
        2,
    ));
    p.happiness.starts_since_join = 8;
    p.happiness.official_minutes_since_join = 720;
    p.happiness.eligible_official_matches_since_join = 9;
    access.club = 2;
    access.minutes = 720;
    p.mind
        .career
        .history
        .observe(1, day + Duration::days(440), access);
    assert_eq!(p.mind_situation(day, 1, "").access.minutes, 720);
    let end = day + Duration::days(500);
    p.close_loan_evidence(2, end).unwrap();
    p.contract_loan = None;
    p.begin_registration();
    let h = p.mind.career.history;
    assert_eq!(h.home.minutes, 0);
    assert_eq!(h.last_loan.unwrap().minutes, 720);
    assert_eq!((h.first, h.latest), (Some(day), Some(day)));
    p.mind.career.on_club_change();
    assert_eq!(p.mind.career.history.first, None);
    assert_eq!(p.mind.career.history.last_loan, None);
    assert_eq!(p.mind.career.history.cause, None);
}

#[test]
fn no_calendar_is_distinct_from_an_idle_side_and_only_eligible_fixtures_count() {
    let date = TestDate::today();
    let mut team = Academy::side(20, TeamType::U20, vec![], false);
    let mut p = Academy::player(71, Shirt::Goalkeeper, 18, 98);
    assert_eq!(Programme::of(&team, date), Programme::Inactive);
    team.league_id = Some(20);
    assert_eq!(Programme::of(&team, date), Programme::AwaitingDates);
    p.player_attributes.is_injured = true;
    assert!(!Opportunity::read(&team, &p, date).blocked(Programme::of(&team, date)));
    p.player_attributes.is_injured = false;
    for day in [21, 14, 7, 7] {
        p.record_development_match(Academy::game(day, 0));
    }
    let idle = Opportunity::read(&team, &p, date);
    assert_eq!((idle.eligible, idle.starts, idle.unused_guests), (3, 0, 3));
    assert!(idle.blocked(Programme::of(&team, date)));
    p.record_development_match(Academy::game(1, 90));
    let played = Opportunity::read(&team, &p, date);
    assert_eq!((played.minutes, played.starts), (90, 1));
    assert!(played.shortfall() < idle.shortfall());
}

impl Academy {
    fn crowded() -> Club {
        let date = TestDate::today();
        let mut incoming = Self::player(22, Shirt::Goalkeeper, 18, 98);
        incoming.contract_loan = Some(PlayerClubContract::new_loan(
            5000,
            date + Duration::days(120),
            9,
            90,
            1,
        ));
        let senior = (1..=3)
            .map(|id| Self::player(id, Shirt::Goalkeeper, 26, 150))
            .collect();
        let prospects = vec![
            Self::player(21, Shirt::Goalkeeper, 19, 109),
            incoming,
            Self::player(23, Shirt::Goalkeeper, 17, 71),
            Self::player(24, Shirt::Goalkeeper, 18, 65),
        ];
        TestClub::new(1)
            .teams(vec![
                Self::side(10, TeamType::Main, senior, true),
                Self::side(20, TeamType::U20, prospects, false),
                Self::side(18, TeamType::U18, vec![], true),
            ])
            .build()
    }
}

#[test]
fn the_only_opening_goes_to_the_best_eligible_keeper_even_on_loan() {
    let mut club = Academy::crowded();
    for _ in 0..2 {
        club.rebalance_squads(TestDate::today());
        let side = club.teams.find(18).unwrap();
        assert_eq!(side.players.len(), 1);
        assert!(side.players.find(22).unwrap().is_on_loan());
        assert_eq!(club.teams.find(20).unwrap().players.len(), 3);
        assert_eq!(club.teams.main().unwrap().players.len(), 3);
    }
}

#[test]
fn a_wide_opening_in_the_second_team_is_allocated_once() {
    let mut club = Academy::crowded();
    let wingers = vec![
        Academy::player(41, Shirt::MidfielderRight, 20, 91),
        Academy::player(42, Shirt::MidfielderRight, 20, 70),
    ];
    club.teams
        .teams
        .push(Academy::side(21, TeamType::U21, wingers, false));
    club.teams
        .teams
        .push(Academy::side(30, TeamType::Second, vec![], true));
    let moves = club.development_moves(TestDate::today(), &mut Default::default());
    let wide: Vec<_> = moves.iter().filter(|m| m.from == 3).collect();
    assert_eq!(wide.len(), 1);
    assert_eq!((wide[0].player_id, wide[0].to), (41, 4));
}

#[test]
fn unused_guests_rotate_only_after_an_eligible_match_and_release_on_reschedule() {
    use crate::club::tick::squad::rotation::RotationSystem;
    let mut club = Academy::crowded();
    let day = TestDate::today() + Duration::days(1);
    club.teams.teams[0].fixture_window = Default::default();
    for p in &mut club.teams.teams[1].players.players {
        p.player_attributes.days_since_last_match = 55;
    }
    club.teams.teams[2]
        .players
        .add(Academy::player(19, Shirt::Goalkeeper, 17, 88));
    let assignments = |club: &Club, day| {
        club.teams
            .find(20)
            .unwrap()
            .players
            .iter()
            .filter(|p| p.assigned_side_on(day) == Some(18))
            .map(|p| p.id)
            .collect::<Vec<_>>()
    };
    let rotation = RotationSystem::on_demand();
    for _ in 0..2 {
        rotation.run_on_demand(&mut club, day);
    }
    assert_eq!(assignments(&club, day), vec![21]);
    let first = club.teams.teams[1].players.find_mut(21).unwrap();
    first.record_development_match(Academy::game(-1, 0));
    let next = day + Duration::days(7);
    club.teams.teams[2].fixture_window.development = FixtureRun::dated(&[next], &[day], 0.1);
    rotation.run_on_demand(&mut club, next);
    assert_eq!(assignments(&club, next), vec![22]);
    club.teams.teams[1].fixture_window.development = FixtureRun::dated(&[next], &[], 0.1);
    rotation.run_on_demand(&mut club, next);
    assert!(assignments(&club, next).is_empty());
    assert_eq!(
        Opportunity::read(
            &club.teams.teams[1],
            club.teams.teams[1].players.find(21).unwrap(),
            next
        )
        .minutes,
        0
    );
}

#[test]
fn unused_invitations_leave_a_dated_home_plan_and_an_owner_search() {
    use crate::club::player::squad::plan::PlanReason;
    use crate::transfers::pipeline::LoanOutStatus;
    let date = TestDate::today();
    let mut club = Academy::crowded();
    club.teams.teams[2]
        .players
        .add(Academy::player(19, Shirt::Goalkeeper, 17, 88));
    for p in &mut club.teams.teams[1].players.players {
        for days in [21, 14, 7] {
            p.record_development_match(Academy::game(days, 0));
        }
    }
    for _ in 0..2 {
        club.review_development(date);
    }
    let candidates = &club.transfer_plan.loan_out_candidates;
    assert!(!candidates.iter().any(|c| c.player_id == 22));
    assert_eq!(candidates.iter().filter(|c| c.player_id == 23).count(), 1);
    let p = club.teams.find(20).unwrap().players.find(23).unwrap();
    let plan = p.plan.as_ref().unwrap();
    assert_eq!(plan.intention.reason, PlanReason::MissedOpportunity);
    assert!(plan.review_on > date);
    assert!(
        club.teams
            .find(20)
            .unwrap()
            .players
            .find(22)
            .unwrap()
            .is_on_loan()
    );
    club.transfer_plan
        .loan_out_candidates
        .iter_mut()
        .find(|c| c.player_id == 23)
        .unwrap()
        .status = LoanOutStatus::Negotiating;
    let mut player = club.teams.teams[1].players.take_player(&23).unwrap();
    club.restore_home_role(&mut player, date);
    assert!(
        club.transfer_plan
            .loan_out_candidates
            .iter()
            .any(|c| c.player_id == 23)
    );
    club.transfer_plan
        .loan_out_candidates
        .iter_mut()
        .find(|c| c.player_id == 23)
        .unwrap()
        .status = LoanOutStatus::Listed;
    club.restore_home_role(&mut player, date);
    assert!(
        !club
            .transfer_plan
            .loan_out_candidates
            .iter()
            .any(|c| c.player_id == 23)
    );
    assert_eq!(club.transfer_plan.loan_withdrawals, vec![23]);
}

impl Academy {
    fn scheduled(club: &mut Club, day: NaiveDate) {
        use crate::club::tick::squad::pathway::PathwaySystem;
        use crate::club::tick::squad::rebalance::RebalanceSystem;
        use crate::club::tick::tick::{ClubSchedule, ClubTickContext, ClubTickResult};
        use crate::context::{GlobalContext, SimulationContext};
        let simulation = SimulationContext::new(day.and_hms_opt(0, 0, 0).unwrap());
        let tick = ClubTickContext::prepare(
            club,
            GlobalContext::new(simulation).with_club(club.id, "Academy"),
        );
        let mut out = ClubTickResult::new(club.id);
        let schedule =
            ClubSchedule::new(vec![Box::new(RebalanceSystem), Box::new(PathwaySystem)]).unwrap();
        assert_eq!(schedule.run(club, &tick, &mut out).ids().count(), 1);
    }
}

#[test]
fn scheduled_weekly_and_monthly_reviews_keep_one_role_and_a_plan_for_the_others() {
    use crate::utils::random::engine::RandomEngine;
    let _seed = RandomEngine::hold_seed_for_test(17);
    let monday = TestDate::on(2026, 7, 6);
    let monthly = TestDate::on(2026, 8, 1);
    let fixture = monday + Duration::days(1);
    let mut club = Academy::crowded();
    club.teams.teams[2].fixture_window.development = FixtureRun::dated(&[fixture], &[], 0.1);
    for _ in 0..2 {
        Academy::scheduled(&mut club, monday);
        assert_eq!(club.teams.find(18).unwrap().players.len(), 1);
    }
    let keeper = club.teams.teams[2].players.find_mut(22).unwrap();
    assert!(keeper.is_on_loan());
    let game = DevelopmentGame {
        date: fixture,
        guest: false,
        ..Academy::game(0, 90)
    };
    keeper.record_development_match(game.clone());
    keeper.record_development_match(game);
    assert_eq!(
        Opportunity::read(
            &club.teams.teams[2],
            club.teams.teams[2].players.find(22).unwrap(),
            monthly
        )
        .minutes,
        90
    );
    for _ in 0..2 {
        Academy::scheduled(&mut club, monthly);
    }
    let plan = club
        .teams
        .find(20)
        .unwrap()
        .players
        .find(23)
        .unwrap()
        .plan
        .as_ref()
        .unwrap();
    assert!(plan.review_on > monthly);
    let candidates: Vec<_> = club
        .transfer_plan
        .loan_out_candidates
        .iter()
        .filter(|c| c.player_id == 23)
        .collect();
    assert_eq!(candidates.len(), 1);
    assert!(candidates[0].placement.is_some());
    assert!(
        !club
            .transfer_plan
            .loan_out_candidates
            .iter()
            .any(|c| c.player_id == 22)
    );
}

#[test]
fn a_second_club_gives_a_blocked_winger_a_scheduled_second_team_start() {
    use crate::utils::random::engine::RandomEngine;
    let _seed = RandomEngine::hold_seed_for_test(17);
    let monday = TestDate::on(2026, 7, 6);
    let fixture = monday + Duration::days(1);
    let seniors = (101..=122)
        .map(|id| {
            let shirt = match id {
                101..=102 => Shirt::Goalkeeper,
                103..=106 => Shirt::DefenderCenter,
                107..=108 => Shirt::DefenderLeft,
                109..=110 => Shirt::DefenderRight,
                111..=114 => Shirt::MidfielderCenter,
                115..=116 => Shirt::MidfielderRight,
                117..=118 => Shirt::MidfielderLeft,
                _ => Shirt::Striker,
            };
            Academy::player(id, shirt, 26, 145)
        })
        .collect();
    let mut club = TestClub::new(8)
        .teams(vec![
            Academy::side(80, TeamType::Main, seniors, true),
            Academy::side(
                81,
                TeamType::U21,
                vec![Academy::player(41, Shirt::MidfielderRight, 20, 91)],
                false,
            ),
            Academy::side(82, TeamType::Second, vec![], true),
        ])
        .build();
    for t in &mut club.teams.teams {
        t.club_id = 8;
    }
    club.teams.teams[2].fixture_window.development = FixtureRun::dated(&[fixture], &[], 0.1);
    Academy::scheduled(&mut club, monday);
    let second = &mut club.teams.teams[2];
    let winger = second.players.find_mut(41).unwrap();
    winger.record_development_match(DevelopmentGame {
        date: fixture,
        team: 82,
        club: 8,
        guest: false,
        ..Academy::game(0, 77)
    });
    let usage = Opportunity::read(second, second.players.find(41).unwrap(), fixture);
    assert_eq!((usage.minutes, usage.starts), (77, 1));
    assert!(
        !club
            .transfer_plan
            .loan_out_candidates
            .iter()
            .any(|c| c.player_id == 41)
    );
}
