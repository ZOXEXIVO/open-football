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
fn owner_permission_follows_a_keeper_but_a_protected_promise_blocks_the_listing() {
    use crate::PlayerSquadStatus;
    use crate::transfers::loan::LoanAssetGuard;
    let day = TestDate::on(2026, 8, 7);
    for (status, approved) in [
        (PlayerSquadStatus::NotYetSet, true),
        (PlayerSquadStatus::FirstTeamRegular, false),
    ] {
        let mut club = Academy::crowded();
        let p = club.teams.teams[1].players.find_mut(23).unwrap();
        p.last_transfer_date = Some(day);
        p.contract.as_mut().unwrap().squad_status = status;
        p.reconcile_ownership(1, day);
        let p = club.teams.teams[1].players.find(23).unwrap();
        assert!(LoanAssetGuard::committed(&club, p, day, "IT"));
        club.review_development(day);
        let p = club.teams.teams[1].players.find(23).unwrap();
        assert_eq!(p.released_for_minutes(day), approved, "{:?}", p.plan);
        assert_eq!(
            club.transfer_plan
                .loan_out_candidates
                .iter()
                .any(|c| c.player_id == 23),
            approved
        );
        assert_eq!(!LoanAssetGuard::committed(&club, p, day, "IT"), approved);
        assert!(!p.released_for_minutes(day + Duration::days(29)));
        assert!(!p.release_decision(9, day).unwrap().approved());
        if approved {
            club.on_pathway_loan_staged(23, LoanOutReason::NeedsFirstTeamMinutes, day);
            let p = club.teams.teams[1].players.find_mut(23).unwrap();
            assert!(p.released_for_minutes(day));
            p.mind.career.history.home.cover = true;
            assert!(!p.released_for_minutes(day));
        }
    }
}

#[test]
fn a_reserve_rank_and_a_negotiated_senior_commitment_have_different_scopes() {
    use crate::PlayerSquadStatus;
    use crate::club::player::model::player::SquadStandingView;
    use crate::transfers::loan::LoanAssetGuard;

    let day = TestDate::on(2026, 8, 7);
    for (tier, rank) in [
        (TeamType::B, PlayerSquadStatus::KeyPlayer),
        (TeamType::U20, PlayerSquadStatus::MainBackupPlayer),
    ] {
        let mut club = Academy::crowded();
        let side = &mut club.teams.teams[1];
        side.team_type = tier;
        let p = side.players.find_mut(23).unwrap();
        p.squad_standing_view = Some(SquadStandingView {
            squad_tier: tier,
            ..Default::default()
        });
        p.contract.as_mut().unwrap().squad_status = rank;
        assert!(club.decide_release(1, 23, day, ReleaseGround::Blocked));
        club.on_pathway_loan_staged(23, LoanOutReason::NeedsGameTime, day);
        let p = club.teams.teams[1].players.find(23).unwrap();
        assert!(p.released_for_minutes(day));
        assert!(!LoanAssetGuard::committed(&club, p, day, "IT"));

        let p = club.teams.teams[1].players.find_mut(23).unwrap();
        p.contract.as_mut().unwrap().promised_squad_status =
            Some((PlayerSquadStatus::FirstTeamRegular, day));
        assert_eq!(p.release_decision(1, day), Some(ReleaseGround::Promise));
        let tomorrow = day + Duration::days(1);
        assert!(p.released_for_minutes(tomorrow));
        p.squad_standing_view.as_mut().unwrap().squad_tier = TeamType::Main;
        assert_eq!(
            p.release_decision(1, tomorrow),
            Some(ReleaseGround::Promise)
        );
    }
}

#[test]
fn a_closed_window_requires_a_fresh_owner_review_before_or_after_a_cameo() {
    use crate::PlayerSquadStatus;
    use crate::club::board::mandate::{MandateAuthor, MandatePurpose, SigningMandate};
    use crate::club::player::mind::GoalKind;
    use crate::club::player::mind::access::follow_up::Selection;
    use crate::club::player::mind::objective::{Action, Measure, Objective};
    use crate::club::player::squad::plan::PlayerPlan;
    use crate::transfers::loan::LoanAssetGuard;

    let day = TestDate::on(2027, 1, 4);
    let signed = TestDate::on(2026, 8, 1);
    for (cameo, promised, omitted, approved) in [
        (false, false, 9, true),
        (true, false, 9, true),
        (false, true, 9, false),
        (true, true, 9, false),
        (false, false, 2, false),
    ] {
        let shirt = Shirt::MidfielderRight;
        let mut p = Academy::player(71, shirt, 17, 81);
        p.statistics = Default::default();
        p.birth_date = TestDate::birth_on(day, if cameo { 20 } else { 17 });
        p.last_transfer_date = Some(signed);
        let contract = p.contract.as_mut().unwrap();
        contract.started = Some(signed);
        contract.squad_status = PlayerSquadStatus::NotYetSet;
        let mandate = SigningMandate::new(
            MandatePurpose::Prospect,
            shirt.position_group(),
            p.age(signed),
            signed,
            MandateAuthor::Board,
        );
        p.assign_pathway(1, PlayerPlan::from_mandate(mandate, signed), signed);
        let mut players: Vec<_> = (1..=8)
            .map(|id| Academy::player(id, shirt, 25, 136))
            .collect();
        players.push(p);
        let main = Academy::side(10, TeamType::Main, players, false);
        let mut club = TestClub::new(1).teams(vec![main]).build();
        club.on_pathway_loan_staged(71, LoanOutReason::DevelopmentPathway, signed);
        club.transfer_plan.withdraw_placement(71);
        let p = club.teams.teams[0].players.find_mut(71).unwrap();
        assert!(p.released_for_minutes(signed));
        p.on_pathway_loan_lapsed(1, TestDate::on(2026, 9, 1));
        assert!(p.release_decision(1, day).is_none());
        if promised {
            p.contract.as_mut().unwrap().squad_status = PlayerSquadStatus::FirstTeamRegular;
        }
        let h = &mut p.mind.career.history;
        h.owner = 1;
        h.since = Some(signed);
        h.home = CareerAccess {
            club: 1,
            team: 10,
            available: true,
            settled: true,
            eligible: omitted,
            minutes: if cameo { 15 } else { 0 },
            cause: (omitted >= 6).then_some(Blockage::SeniorOmissions),
            ..Default::default()
        };
        if cameo {
            h.senior_selection(
                1,
                day - Duration::days(30),
                Selection::Substitute,
                Some(shirt),
                15,
            );
            for gap in [21, 14, 7] {
                h.senior_selection(1, day - Duration::days(gap), Selection::Omitted, None, 0);
            }
            p.mind.career.objective = Some(Objective {
                reason: GoalKind::PlayFirstTeamFootball,
                plan: None,
                club: 1,
                action: Action::SeekPlacement,
                measure: Measure::Minutes,
                baseline: 15,
                progress: 0,
                target: 90,
                chosen: day,
                review: day + Duration::days(42),
                fallback: None,
                strength: 0.8,
            });
        }
        assert!(LoanAssetGuard::committed(
            &club,
            club.teams.main().unwrap().players.find(71).unwrap(),
            day,
            "IT"
        ));
        club.review_follow_ups(day);
        let p = club.teams.main().unwrap().players.find(71).unwrap();
        assert_eq!(
            p.released_for_minutes(day),
            approved,
            "cameo={cameo} promised={promised} omitted={omitted} {:?}",
            p.plan
        );
        assert_eq!(!LoanAssetGuard::committed(&club, p, day, "IT"), approved);
        assert_eq!(p.mind.career.history.follow_up.is_some(), cameo);
        assert_eq!(
            club.transfer_plan.loan_out_candidates.len(),
            usize::from(approved)
        );
    }
}

#[test]
fn a_short_introduction_can_reopen_an_internal_plan_but_never_a_negotiated_role() {
    use crate::club::board::mandate::{MandateAuthor, MandatePurpose, SigningMandate};
    use crate::club::player::mind::GoalKind;
    use crate::club::player::mind::access::follow_up::Selection;
    use crate::club::player::mind::objective::{Action, Measure, Objective};
    use crate::club::player::model::player::SquadStandingView;
    use crate::{PlayerPlan, PlayerSquadStatus};
    use PlayerSquadStatus::{FirstTeamRegular, FirstTeamSquadRotation, MainBackupPlayer};

    let signed = TestDate::on(2026, 9, 4);
    let day = signed + Duration::days(PlayerPlan::REVIEW_DAYS);
    for (case, expected) in [
        ("backup", true),
        ("unused", true),
        ("unused_short", false),
        ("unused_promised", false),
        ("unused_staying", false),
        ("unused_proposal", true),
        ("unused_other_club", false),
        ("prior_start", true),
        ("resale", false),
        ("rotation", true),
        ("promised", false),
        ("starter", false),
        ("regular", false),
        ("five", false),
        ("early", false),
        ("settled", false),
        ("cover", false),
        ("played", false),
        ("expired", false),
        ("other", false),
    ] {
        let day = if case == "early" {
            day - Duration::days(1)
        } else {
            day
        };
        let shirt = Shirt::MidfielderRight;
        let mut p = Academy::player(71, shirt, 19, 81);
        p.statistics = Default::default();
        p.birth_date = TestDate::birth_on(day, 19);
        p.last_transfer_date = Some(signed);
        p.squad_standing_view = Some(SquadStandingView {
            squad_tier: TeamType::Main,
            ..Default::default()
        });
        let contract = p.contract.as_mut().unwrap();
        contract.started = Some(signed);
        contract.squad_status = match case {
            "regular" => FirstTeamRegular,
            "rotation" => FirstTeamSquadRotation,
            _ => MainBackupPlayer,
        };
        if matches!(case, "promised" | "unused_promised") {
            contract.promised_squad_status = Some((MainBackupPlayer, day));
        }
        let purpose = match case {
            "starter" => MandatePurpose::Starter,
            "resale" => MandatePurpose::Asset,
            "rotation" => MandatePurpose::Rotation,
            _ => MandatePurpose::Heir {
                incumbent_id: 1,
                handover: signed + Duration::days(365),
            },
        };
        let mandate = SigningMandate::new(
            purpose,
            shirt.position_group(),
            p.age(signed),
            signed,
            MandateAuthor::Board,
        );
        p.assign_pathway(1, PlayerPlan::from_mandate(mandate, signed), signed);
        let mut players: Vec<_> = (1..=8)
            .map(|id| Academy::player(id, shirt, 25, 136))
            .collect();
        players.push(p);
        let main = Academy::side(10, TeamType::Main, players, false);
        let mut club = TestClub::new(1).teams(vec![main]).build();
        let p = club.teams.teams[0].players.find_mut(71).unwrap();
        let h = &mut p.mind.career.history;
        h.owner = 1;
        h.since = Some(signed);
        h.home = CareerAccess {
            club: 1,
            team: 10,
            available: true,
            settled: true,
            eligible: 7,
            minutes: 21,
            cause: Some(Blockage::SeniorOmissions),
            cover: case == "cover",
            ..Default::default()
        };
        h.senior_selection(
            1,
            signed + Duration::days(22),
            Selection::Substitute,
            Some(shirt),
            21,
        );
        for offset in 1..=if case == "five" { 5 } else { 6 } {
            h.senior_selection(
                1,
                signed + Duration::days(22 + 7 * offset),
                Selection::Omitted,
                None,
                0,
            );
        }
        if case == "played" {
            h.senior_selection(
                1,
                day - Duration::days(1),
                Selection::Starter,
                Some(shirt),
                90,
            );
        }
        p.mind.career.objective = Some(Objective {
            reason: GoalKind::PlayFirstTeamFootball,
            plan: None,
            club: if case == "other" { 2 } else { 1 },
            action: if case == "settled" {
                Action::Compete
            } else {
                Action::SeekPlacement
            },
            measure: Measure::Minutes,
            baseline: 21,
            progress: 0,
            target: 180,
            chosen: day - Duration::days(8),
            review: if case == "expired" {
                day - Duration::days(1)
            } else {
                day + Duration::days(42)
            },
            fallback: None,
            strength: 0.8,
        });
        if case.starts_with("unused") {
            h.follow_up = None;
            h.home.minutes = 0;
            if case == "unused_short" {
                h.home.eligible = 5;
            }
            if case == "unused_other_club" {
                h.home.club = 2;
            }
            if case == "unused_proposal" {
                p.mind.career.objective = None;
            }
            if case == "unused_staying" {
                p.mind.career.objective.as_mut().unwrap().action = Action::Compete;
            }
        } else if case == "prior_start" {
            let review = h.follow_up.as_mut().unwrap();
            review.starts = 1;
            review.minutes = 90;
            h.home.starts = 1;
            h.home.minutes = 90;
        }
        let released = club.decide_release(0, 71, day, ReleaseGround::Blocked);
        let p = club.teams.teams[0].players.find_mut(71).unwrap();
        assert_eq!(
            released,
            expected,
            "{case} {:?}",
            p.release_decision(1, day)
        );
        assert_eq!(p.released_for_minutes(day), expected, "{case}");
        if expected {
            p.contract.as_mut().unwrap().promised_squad_status =
                Some((FirstTeamSquadRotation, day));
            assert_eq!(p.release_decision(1, day), Some(ReleaseGround::Promise));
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

impl Academy {
    fn trial_side(ids: &[u32], day: NaiveDate) -> Club {
        use crate::club::player::statistics::TestDisplay;
        use crate::r#match::PlayerMatchEndStats;
        let mut main = Self::side(
            10,
            TeamType::Main,
            vec![
                Self::player(71, Shirt::DefenderLeft, 26, 105),
                Self::player(72, Shirt::DefenderRight, 26, 142),
                Self::player(73, Shirt::DefenderCenter, 28, 145),
                Self::player(74, Shirt::DefenderCenter, 27, 149),
                Self::player(75, Shirt::DefenderCenter, 24, 136),
            ],
            true,
        );
        main.club_id = 12;
        main.fixture_window.domestic = FixtureRun::dated(&[day + Duration::days(10)], &[], 0.3);
        let players = ids
            .iter()
            .map(|&id| {
                let shirt = Shirt::DefenderLeft;
                let mut p = Self::player(id, shirt, 20, 120);
                Self::unused(&mut p, 12);
                p.player_attributes.fitness = 10000;
                p.player_attributes.days_since_last_match = 6;
                for i in 0..5 {
                    let performance = PlayerMatchEndStats::neutral(shirt.position_group(), 90, 8.0);
                    TestDisplay::record_for_team(
                        &mut p,
                        day - Duration::days(5 + i * 6),
                        shirt,
                        &performance,
                        TeamType::Reserve,
                    );
                }
                p.mind.career.football.role_trial = Some((shirt, day + Duration::days(21)));
                p
            })
            .collect();
        let mut reserves = Self::side(20, TeamType::Reserve, players, false);
        reserves.club_id = 12;
        TestClub::new(12).teams(vec![main, reserves]).build()
    }
}

#[test]
fn a_four_goal_u18_game_reaches_the_coach_after_the_u20_age_move() {
    use crate::club::player::statistics::youth::tests::YouthRun;
    use std::sync::Arc;
    let day = NaiveDate::from_ymd_opt(2026, 10, 5).unwrap();
    let mut club = Academy::trial_side(&[23], day);
    let reserves = &mut club.teams.teams[1];
    reserves.team_type = TeamType::U20;
    let p = reserves.players.find_mut(23).unwrap();
    p.mind.career.football.role_trial = None;
    p.mind.career.history.campaign = None;
    let played = day - Duration::days(3);
    let mut game = YouthRun::four_goals(played);
    Arc::make_mut(&mut game.context).club_id = Some(12);
    game.is_loan = false;
    p.friendly_statistics.add_appearance_evidence(game);
    club.review_career_access(day);
    club.review_career_access(day + Duration::weeks(1));
    let h = &club.teams.teams[1]
        .players
        .find(23)
        .unwrap()
        .mind
        .career
        .history;
    let (observed, review, _) = h.youth_review.unwrap();
    assert_eq!((observed, review), (played, day));
    assert!(h.follow_up.is_none());
}

#[test]
fn a_short_debut_prompts_a_review_after_return_to_reserves_without_failed_outreach() {
    use crate::club::player::mind::access::follow_up::Selection;
    let day = TestDate::today();
    let mut club = Academy::trial_side(&[23], day);
    let p = club.teams.teams[1].players.find_mut(23).unwrap();
    p.mind.career.football.role_trial = None;
    let h = &mut p.mind.career.history;
    h.campaign = None;
    h.senior_selection(
        12,
        day - Duration::days(1),
        Selection::Substitute,
        Some(Shirt::DefenderLeft),
        7,
    );
    club.review_career_access(day);
    let h = &club.teams.teams[1]
        .players
        .find(23)
        .unwrap()
        .mind
        .career
        .history;
    assert_eq!(
        h.home.trial.unwrap().fixture,
        Some(day + Duration::days(10))
    );
    assert_eq!(h.follow_up.unwrap().reviewed, Some(day));
    assert!(h.campaign.is_none());
}

#[test]
fn one_guest_start_does_not_restore_an_inactive_programme() {
    let mut view = Opportunity {
        starts: 1,
        eligible: 1,
        minutes: 90,
        recent_guest_starts: 1,
        recent_guest_minutes: 90,
        ..Default::default()
    };
    assert!(view.blocked(Programme::Inactive));
    assert!(!view.blocked(Programme::AwaitingDates));
    view.recent_guest_starts += 1;
    assert!(!view.blocked(Programme::Inactive));
}

#[test]
fn a_failed_window_can_prompt_a_supported_trial_but_cannot_recycle_a_recent_miss() {
    let day = TestDate::today();
    for (windows, missed, expected) in [
        (0, None, false),
        (1, None, true),
        (1, Some(day - Duration::days(7)), false),
    ] {
        let mut club = Academy::trial_side(&[23], day);
        let p = club.teams.teams[1].players.find_mut(23).unwrap();
        p.mind.career.football.role_trial = None;
        p.mind.career.history.failed_windows = windows;
        p.mind.career.history.missed_trial = missed;
        club.review_career_access(day);
        let p = club.teams.teams[1].players.find(23).unwrap();
        let offer = p.mind.career.history.home.trial;
        assert_eq!(
            offer.is_some(),
            expected,
            "windows={windows} missed={missed:?}"
        );
        if let Some(t) = offer {
            assert_eq!(t.position, Shirt::DefenderLeft);
            assert_eq!(t.fixture, Some(day + Duration::days(10)));
        }
    }
}

#[test]
fn one_fixture_can_only_hold_one_trial_across_the_club() {
    let day = TestDate::today();
    let mut club = Academy::trial_side(&[23, 24], day);
    club.review_career_access(day);
    let records = |id| {
        club.teams.teams[1]
            .players
            .find(id)
            .unwrap()
            .mind
            .career
            .history
    };
    let active = records(23)
        .home
        .trial
        .expect("the first challenger is ready");
    assert_eq!(active.fixture, Some(day + Duration::days(10)));
    assert_eq!(active.started, Some(day));
    assert!(records(24).home.trial.is_none());
    assert_eq!(
        records(24).campaign.unwrap().decision.unwrap().action,
        NextAction::SeekLoan
    );
}

#[test]
fn a_secondary_position_must_be_open_to_the_actual_candidate() {
    use crate::PlayerPosition;
    let day = TestDate::today();
    let mut club = Academy::trial_side(&[23], day);
    let p = club.teams.teams[1].players.find_mut(23).unwrap();
    p.positions.positions = vec![
        PlayerPosition {
            position: Shirt::WingbackLeft,
            level: 20,
        },
        PlayerPosition {
            position: Shirt::DefenderLeft,
            level: 19,
        },
    ];
    club.review_career_access(day);
    let p = club.teams.teams[1].players.find(23).unwrap();
    assert_eq!(p.position(), Shirt::WingbackLeft);
    assert_eq!(
        p.mind.career.history.home.trial.unwrap().position,
        Shirt::DefenderLeft
    );
}

#[test]
fn one_strong_centre_back_cannot_occupy_both_sides_of_a_back_four() {
    use crate::club::player::statistics::TestDisplay;
    use crate::r#match::PlayerMatchEndStats;
    let day = TestDate::today();
    for strong in [1, 2] {
        let mut club = Academy::trial_side(&[], day);
        let main = &mut club.teams.teams[0];
        for id in 73..=75 {
            let regular = main.players.find_mut(id).unwrap();
            regular.statistics = Default::default();
            TestDisplay::at_level(regular, day, if id - 73 < strong { 185 } else { 75 });
        }
        let shirt = Shirt::DefenderCenter;
        let mut p = Academy::player(23, shirt, 20, 120);
        Academy::unused(&mut p, 12);
        p.player_attributes.fitness = 10000;
        p.player_attributes.days_since_last_match = 6;
        for i in 0..5 {
            TestDisplay::record_for_team(
                &mut p,
                day - Duration::days(5 + i * 6),
                shirt,
                &PlayerMatchEndStats::neutral(shirt.position_group(), 90, 8.0),
                TeamType::Reserve,
            );
        }
        assert!(p.can_trial_at(Shirt::DefenderCenterLeft));
        assert!(!p.can_trial_at(Shirt::DefenderRight));
        p.mind.career.history.failed_windows = 1;
        club.teams.teams[1].players.add(p);
        club.teams.teams[0].fixture_window.domestic.upcoming[0].importance = 0.7;
        club.review_career_access(day);
        let p = club.teams.teams[1].players.find(23).unwrap();
        let trial = p.mind.career.history.home.trial;
        assert_eq!(trial.is_some(), strong == 1, "{strong} {trial:?}");
        if let Some(t) = trial {
            assert!(matches!(
                t.position,
                Shirt::DefenderCenterLeft | Shirt::DefenderCenterRight
            ));
        }
    }
}

#[test]
fn no_trial_for_a_conflict_a_decider_a_pinned_shirt_or_a_protected_keeper() {
    let day = TestDate::today();
    for case in 0..4 {
        let mut club = Academy::trial_side(&[23], day);
        match case {
            0 => {
                club.teams.teams[1].fixture_window.development =
                    FixtureRun::dated(&[day + Duration::days(10)], &[], 0.3)
            }
            1 => club.teams.teams[0].fixture_window.domestic.upcoming[0].importance = 1.0,
            2 => {
                club.teams.teams[0]
                    .players
                    .find_mut(71)
                    .unwrap()
                    .is_force_match_selection = true
            }
            _ => {
                club = Academy::crowded();
                club.teams.teams[0].fixture_window.domestic =
                    FixtureRun::dated(&[day + Duration::days(10)], &[], 0.3);
                let p = club.teams.teams[1].players.find_mut(23).unwrap();
                Academy::unused(p, 1);
                p.mind.career.football.role_trial =
                    Some((Shirt::Goalkeeper, day + Duration::days(21)));
            }
        }
        club.review_career_access(day);
        let h = &club.teams.teams[1]
            .players
            .find(23)
            .unwrap()
            .mind
            .career
            .history;
        assert!(h.home.trial.is_none(), "case {case}");
        assert!(h.missed_trial.is_none());
    }
}

#[test]
fn a_delivered_trial_survives_the_weekly_review_after_expiry() {
    let day = TestDate::today();
    let mut club = Academy::trial_side(&[23], day);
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
    let mut club = Academy::trial_side(&[23], day);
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
    assert_eq!(
        decision(&club).action,
        NextAction::Trial(Shirt::DefenderLeft)
    );
    club.teams.main_mut().unwrap().fixture_window = Default::default();
    for week in [1, 2, 3] {
        club.review_career_access(day + Duration::weeks(week));
        let p = club.teams.teams[1].players.find(23).unwrap();
        assert_eq!(decision(&club).action, NextAction::SeekLoan, "week {week}");
        assert!(p.mind.career.history.missed_trial.is_none());
    }
}

#[test]
fn a_trial_requires_another_action_before_the_window_or_when_the_last_game_goes() {
    let day = TestDate::today();
    let fixture = day + Duration::days(10);
    for scenario in ["cancelled", "suspended", "deadline", "unused", "five"] {
        let mut club = Academy::trial_side(&[23], day);
        club.review_career_access(day);
        let p = club.teams.teams[1].players.find_mut(23).unwrap();
        let decision = p.mind.career.history.campaign.unwrap().decision.unwrap();
        assert_eq!(decision.due, fixture);
        let review = match scenario {
            "deadline" => {
                club.transfer_plan.placement_close = Some(day + Duration::days(12));
                day + Duration::days(7)
            }
            "suspended" => {
                p.player_attributes.is_banned = true;
                day + Duration::days(7)
            }
            "cancelled" => {
                club.teams.teams[0].fixture_window = Default::default();
                day + Duration::days(7)
            }
            _ => {
                p.observe_pledge_fixture(10, fixture, false, None);
                if scenario == "five" {
                    use crate::club::player::statistics::TestDisplay;
                    use crate::r#match::PlayerMatchEndStats;
                    let shirt = Shirt::DefenderLeft;
                    let line = PlayerMatchEndStats::neutral(shirt.position_group(), 5, 6.5);
                    TestDisplay::fixture(
                        p,
                        fixture,
                        shirt,
                        &line,
                        TeamType::Main,
                        "cameo",
                        10,
                        false,
                    );
                    p.mind.career.history.home.trial.as_mut().unwrap().minutes = 5;
                }
                day + Duration::days(14)
            }
        };
        for _ in 0..2 {
            club.review_career_access(review);
            let player = club.teams.teams[1].players.find(23).unwrap();
            let h = &player.mind.career.history;
            assert!(h.home.trial.is_none(), "{scenario}");
            assert_eq!(
                h.missed_trial.is_some(),
                matches!(scenario, "unused" | "five"),
                "{scenario}"
            );
            let d = h.campaign.unwrap().decision.unwrap();
            assert!(
                !matches!(d.action, NextAction::Trial(_) | NextAction::Played),
                "{scenario}"
            );
            assert!(d.due > review);
            assert_eq!(
                player
                    .career_appearance_evidence()
                    .filter(|r| r.minutes == Some(5))
                    .count(),
                usize::from(scenario == "five")
            );
        }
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
fn retaining_resale_rights_allows_a_reviewed_loan_for_an_idle_reserve() {
    use crate::club::player::squad::plan::OwnershipObjective;
    use crate::transfers::loan::LoanAssetGuard;

    let day = TestDate::on(2027, 1, 4);
    for (internal, available) in [(false, true), (true, false)] {
        let mut club = Academy::crowded();
        let p = club.teams.teams[1].players.find_mut(23).unwrap();
        let signed = TestDate::on(2026, 8, 1);
        let mut plan = p.default_plan(PlayerPlanRole::Development, PathwayStage::Prospect, signed);
        plan.intention.objective = OwnershipObjective::DevelopForSale;
        plan.intention.horizon = TestDate::on(2028, 6, 30);
        p.assign_pathway(1, plan, signed);
        let h = &mut p.mind.career.history;
        h.owner = 1;
        h.home = CareerAccess {
            available: true,
            settled: true,
            internal,
            club: 1,
            cause: Some(Blockage::NoProgramme),
            ..Default::default()
        };
        assert!(p.held_for_campaign(day));
        club.review_development(day);
        let p = club.teams.teams[1].players.find(23).unwrap();
        assert!(p.held_for_campaign(day));
        assert_eq!(p.released_for_minutes(day), available);
        assert_eq!(!LoanAssetGuard::committed(&club, p, day, "IT"), available);
        assert_eq!(
            club.transfer_plan
                .loan_out_candidates
                .iter()
                .any(|c| c.player_id == 23),
            available
        );
    }
}

#[test]
fn an_idle_side_does_not_hold_its_last_keeper_as_spare_cover() {
    let day = TestDate::today();
    let mut club = Academy::crowded();
    club.teams.teams[1].players.players.retain(|p| p.id == 23);
    club.review_development(day);
    let p = club.teams.teams[1].players.find(23).unwrap();
    assert!(p.released_for_minutes(day));
    let next = day + Duration::days(7);
    club.teams.teams[1].fixture_window.development =
        FixtureRun::dated(&[next + Duration::days(1)], &[], 0.3);
    assert!(!Club::can_spare(
        &club.teams.teams[1],
        Shirt::Goalkeeper,
        &Default::default(),
        Programme::Playing(1)
    ));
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
fn a_development_squad_move_respects_an_advertised_release_until_the_owner_reconsiders() {
    use crate::PlayerSquadStatus;
    let signed = TestDate::today();
    for (days, cover, advertised, keep) in [
        (2, false, true, true),
        (2, true, true, false),
        (2, false, false, false),
        (29, false, true, false),
    ] {
        let day = signed + Duration::days(days);
        let mut club = Academy::crowded();
        let shirt = Shirt::DefenderRight;
        let mut p = Academy::player(71, shirt, 19, 84);
        p.statistics = Default::default();
        p.last_transfer_date = Some(signed);
        p.contract.as_mut().unwrap().squad_status = PlayerSquadStatus::NotYetSet;
        let plan = p.default_plan(PlayerPlanRole::Development, PathwayStage::Prospect, signed);
        p.assign_pathway(1, plan, signed);
        for id in 31..=34 {
            club.teams.teams[0]
                .players
                .add(Academy::player(id, shirt, 25, 136));
        }
        club.teams.teams[0].players.add(p);
        club.on_pathway_loan_staged(71, LoanOutReason::DevelopmentPathway, signed);
        let mut p = club.teams.teams[0].players.take_player(&71).unwrap();
        assert!(
            p.released_for_minutes(signed),
            "{:?}",
            p.release_decision(1, signed)
        );
        if advertised {
            p.statuses.add(signed, PlayerStatusType::Loa);
            club.transfer_plan.loan_out_candidates[0].status = LoanOutStatus::Listed;
        }
        p.mind.career.history.home.cover = cover;
        club.restore_home_role(&mut p, day);
        club.teams.teams[1].players.add(p);
        assert_eq!(club.active_loan_search(71), keep);
        assert_eq!(club.transfer_plan.loan_withdrawals.contains(&71), !keep);
    }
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

#[test]
fn a_willing_senior_can_get_an_owner_review_without_a_public_sale() {
    use crate::club::player::squad::plan::OwnershipObjective;
    let day = TestDate::today();
    for purpose in [
        None,
        Some(LoanOutReason::Surplus),
        Some(LoanOutReason::FinancialRelief),
    ] {
        let mut club = Academy::trial_side(&[23], day);
        let p = club.teams.teams[1].players.find_mut(23).unwrap();
        p.mind.career.football.role_trial = None;
        p.consider_sale(day);
        assert_eq!(
            p.plan().unwrap().intention.objective,
            OwnershipObjective::Sell
        );
        if let Some(reason) = purpose {
            club.on_pathway_loan_staged(23, reason, day);
        }
        let p = club.teams.teams[1].players.find_mut(23).unwrap();
        p.plan.as_mut().unwrap().loan_subsidy = Some(0.35);
        assert!(!p.statuses.has(PlayerStatusType::Loa));
        club.review_career_access(day);
        let p = club.teams.teams[1].players.find(23).unwrap();
        let decision = p.mind.career.history.campaign.unwrap().decision.unwrap();
        assert!(p.mind.career.objective.unwrap().accepts_placement());
        assert_eq!(
            decision.action == NextAction::SeekLoan,
            purpose != Some(LoanOutReason::FinancialRelief)
        );
        assert_eq!(
            p.plan().unwrap().intention.objective,
            OwnershipObjective::Sell
        );
        assert_eq!(p.loan_subsidy(), 0.35);
        assert_eq!(
            p.loan_purpose(),
            purpose.or(Some(LoanOutReason::NeedsFirstTeamMinutes))
        );
        assert!(!p.statuses.has(PlayerStatusType::Lst));
        assert!(!p.statuses.has(PlayerStatusType::Req));
        assert!(club.transfer_plan.public_sales.is_empty());
    }
}

#[test]
fn a_recent_professional_or_an_explicit_refusal_cannot_be_volunteered_for_a_loan() {
    use crate::club::player::mind::objective::Action;
    let day = TestDate::today();
    for newcomer in [true, false] {
        let mut club = Academy::trial_side(&[23], day);
        let p = club.teams.teams[1].players.find_mut(23).unwrap();
        p.mind.career.football.role_trial = None;
        if newcomer {
            p.mind.career.history.since = Some(day);
            p.contract.as_mut().unwrap().started = Some(day);
            p.last_transfer_date = Some(day);
        } else {
            p.mind.career.history.observe(
                12,
                day,
                CareerAccess {
                    club: 12,
                    available: true,
                    settled: true,
                    cause: Some(Blockage::NoProgramme),
                    ..Default::default()
                },
            );
            p.review_objective(&p.mind_situation(day, 0, ""), day, 12);
            let aim = p.mind.career.objective.as_mut().unwrap();
            aim.action = Action::Move;
            aim.fallback = Some(Action::DiscussRole);
            aim.review = day + Duration::days(30);
        }
        club.review_career_access(day);
        let p = club.teams.teams[1].players.find(23).unwrap();
        let h = &p.mind.career.history;
        assert_eq!(h.home.settled, !newcomer);
        assert_eq!(
            h.campaign.unwrap().decision.unwrap().action,
            NextAction::ReviewChoice
        );
        assert!(!p.statuses.has(PlayerStatusType::Req));
        assert!(club.transfer_plan.loan_out_candidates.is_empty());
        assert!(club.transfer_plan.public_sales.is_empty());
    }
}

#[test]
fn an_undated_youth_calendar_cannot_create_a_cover_obligation() {
    let day = TestDate::today();
    let mut club = Academy::trial_side(&[23], day);
    let team = &mut club.teams.teams[1];
    let p = team.players.find_mut(23).unwrap();
    p.mind.career.football.role_trial = None;
    team.league_id = Some(22);
    club.on_pathway_loan_staged(23, LoanOutReason::NeedsFirstTeamMinutes, day);
    club.review_career_access(day);
    let p = club.teams.teams[1].players.find(23).unwrap();
    assert_eq!(p.mind.career.history.home.fixtures, None);
    assert!(!p.mind.career.history.home.cover);
    assert!(p.open_to_placement(day));
    assert!(
        club.transfer_plan
            .loan_out_candidates
            .iter()
            .any(|c| c.player_id == 23)
    );
    let next = day + Duration::days(7);
    club.teams.teams[1].fixture_window.development =
        FixtureRun::dated(&[next + Duration::days(1)], &[], 0.3);
    club.review_career_access(next);
    let p = club.teams.teams[1].players.find(23).unwrap();
    assert!(p.mind.career.history.home.cover);
    assert!(!p.open_to_placement(next));
}
