use super::RotationSystem;
use super::assignment::MatchdayAssignmentPass;
use super::system::RotationApply;
use crate::academy::ClubAcademy;
use crate::club::player::events::discipline::CompetitionFamily;
use crate::club::player::model::builder::PlayerBuilder;
use crate::club::player::statistics::TestDisplay;
use crate::club::staff::PlanReading;
use crate::club::team::fitness::fixture_window::FixtureRun;
use crate::r#match::squad::selection::model::{
    EligibilityDecision, EligibilityEvaluator, EligibilityReason, FixtureEligibility,
};
use crate::shared::Location;
use crate::shared::fullname::FullName;
use crate::{
    Club, ClubColors, ClubFacilities, ClubFinances, ClubStatus, MatchTacticType, PersonAttributes,
    Player, PlayerAttributes, PlayerCollection, PlayerPosition, PlayerPositionType,
    PlayerPositions, PlayerSkills, StaffCollection, Tactics, Team, TeamBuilder, TeamCollection,
    TeamReputation, TeamType, TrainingSchedule,
};
use chrono::{Duration, NaiveDate, NaiveTime};

const MAIN: u32 = 1;
const OTHER: u32 = 2;
const THIRD: u32 = 3;

/// A club the evening before a fixture.
struct Eve;

impl Eve {
    fn today() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 10, 9).unwrap()
    }

    fn tomorrow() -> NaiveDate {
        Self::today() + Duration::days(1)
    }

    fn player(id: u32, position: PlayerPositionType, age: i32, level: u8) -> Player {
        let mut player = PlayerBuilder::new()
            .id(id)
            .full_name(FullName::new("P".to_string(), format!("L{id}")))
            .birth_date(NaiveDate::from_ymd_opt(2026 - age, 1, 1).unwrap())
            .country_id(1)
            .attributes(PersonAttributes::default())
            .skills(PlayerSkills::flat_for_ability(level))
            .positions(PlayerPositions {
                positions: vec![PlayerPosition {
                    position,
                    level: 20,
                }],
            })
            .player_attributes(PlayerAttributes {
                current_ability: level,
                condition: 9500,
                ..Default::default()
            })
            .build()
            .unwrap();
        TestDisplay::at_level(&mut player, Self::today(), level);
        player
    }

    fn keeper(id: u32, age: i32, level: u8) -> Player {
        Self::player(id, PlayerPositionType::Goalkeeper, age, level)
    }

    fn injured(mut player: Player) -> Player {
        player.player_attributes.is_injured = true;
        player
    }

    /// Two keepers and `outfield` men of 27 in a 4-4-2's shirts, the
    /// best first.
    fn first_team(outfield: usize) -> Vec<Player> {
        let shirts = Tactics::new(MatchTacticType::T442);
        let shirts: Vec<PlayerPositionType> = shirts
            .positions()
            .iter()
            .copied()
            .filter(|p| *p != PlayerPositionType::Goalkeeper)
            .collect();
        let mut players = vec![Self::keeper(100, 27, 150), Self::keeper(101, 27, 120)];
        for i in 0..outfield {
            let level = 150 - (i as u8) * 2;
            players.push(Self::player(
                110 + i as u32,
                shirts[i % shirts.len()],
                27,
                level,
            ));
        }
        players
    }

    fn team(id: u32, team_type: TeamType, players: Vec<Player>) -> Team {
        TeamBuilder::new()
            .id(id)
            .league_id(Some(id))
            .club_id(1)
            .name(format!("team-{id}"))
            .slug(format!("team-{id}"))
            .team_type(team_type)
            .players(PlayerCollection::new(players))
            .staffs(StaffCollection::new(Vec::new()))
            .reputation(TeamReputation::new(100, 100, 100))
            .training_schedule(TrainingSchedule::new(
                NaiveTime::from_hms_opt(10, 0, 0).unwrap(),
                NaiveTime::from_hms_opt(17, 0, 0).unwrap(),
            ))
            .build()
            .unwrap()
    }

    fn competes(mut team: Team, days_ahead: i64) -> Team {
        let day = Self::today() + Duration::days(days_ahead);
        team.fixture_window.domestic = FixtureRun::dated(&[day], &[], 0.6);
        team
    }

    fn plays_a_development_fixture(mut team: Team) -> Team {
        team.fixture_window.development = FixtureRun::dated(&[Self::tomorrow()], &[], 0.1);
        team
    }

    /// The first team's coach draws his plan, and the season then goes
    /// by without `short` playing a minute of it.
    fn planned(mut main: Team, short: &[u32]) -> Team {
        let shape = Tactics::new(MatchTacticType::T442);
        let reading = PlanReading::of(&main.players, &shape, Self::today());
        main.staffs.squad_planner_mut().squad_plan.revise(&reading);
        for player in main.players.players.iter_mut() {
            if short.contains(&player.id) {
                player.happiness.eligible_official_matches_since_join = 40;
                player.player_attributes.days_since_last_match = 21;
            }
        }
        main
    }

    fn club(teams: Vec<Team>) -> Club {
        Club::new(
            1,
            "Club".to_string(),
            Location::new(1),
            ClubFinances::new(10_000_000, Vec::new()),
            ClubAcademy::new(3),
            ClubStatus::Professional,
            ClubColors::default(),
            TeamCollection::new(teams),
            ClubFacilities::default(),
        )
    }

    fn side_of(club: &Club, player_id: u32) -> Option<u32> {
        club.teams
            .teams
            .iter()
            .flat_map(|t| t.players.iter())
            .find(|p| p.id == player_id)
            .and_then(|p| p.assigned_side_on(Self::tomorrow()))
    }
}

#[test]
fn a_first_team_with_no_fit_keeper_takes_one_and_the_donor_keeps_one() {
    let mut players = Eve::first_team(16);
    players[0].player_attributes.is_injured = true;
    players[1].player_attributes.is_injured = true;
    let main = Eve::competes(Eve::team(MAIN, TeamType::Main, players), 1);
    let u21 = Eve::plays_a_development_fixture(Eve::team(
        OTHER,
        TeamType::U21,
        vec![Eve::keeper(200, 20, 110), Eve::keeper(201, 19, 95)],
    ));
    let mut club = Eve::club(vec![main, u21]);
    club.assign_matchday_sides(Eve::today());

    assert_eq!(
        Eve::side_of(&club, 200),
        Some(MAIN),
        "the better of the two goes up"
    );
    assert_eq!(
        Eve::side_of(&club, 201),
        None,
        "the under-21s keep a keeper of their own"
    );
}

#[test]
fn a_donor_with_one_keeper_and_a_fixture_of_its_own_lends_nobody() {
    let mut players = Eve::first_team(16);
    players[0].player_attributes.is_injured = true;
    players[1].player_attributes.is_injured = true;
    let main = Eve::competes(Eve::team(MAIN, TeamType::Main, players), 1);
    let u21 = Eve::plays_a_development_fixture(Eve::team(
        OTHER,
        TeamType::U21,
        vec![Eve::keeper(200, 20, 110)],
    ));
    let mut club = Eve::club(vec![main, u21]);
    club.assign_matchday_sides(Eve::today());
    assert_eq!(Eve::side_of(&club, 200), None);
}

#[test]
fn a_youth_friendly_is_found_a_keeper_from_the_side_above() {
    let u18 = Eve::plays_a_development_fixture(Eve::team(
        THIRD,
        TeamType::U18,
        vec![
            Eve::injured(Eve::keeper(300, 17, 80)),
            Eve::player(301, PlayerPositionType::DefenderCenter, 17, 80),
        ],
    ));
    let u19 = Eve::team(
        OTHER,
        TeamType::U19,
        vec![Eve::keeper(200, 18, 90), Eve::keeper(201, 18, 85)],
    );
    let main = Eve::team(MAIN, TeamType::Main, Eve::first_team(16));
    let mut club = Eve::club(vec![main, u19, u18]);
    club.assign_matchday_sides(Eve::today());

    assert_eq!(
        Eve::side_of(&club, 201),
        Some(THIRD),
        "the nearest side's keeper, and the lesser of its two"
    );
    assert_eq!(Eve::side_of(&club, 200), None);
    assert_eq!(Eve::side_of(&club, 100), None, "not the first team's");
}

#[test]
fn a_club_with_no_fit_keeper_anywhere_assigns_nobody() {
    let mut players = Eve::first_team(16);
    players[0].player_attributes.is_injured = true;
    players[1].player_attributes.is_injured = true;
    let main = Eve::competes(Eve::team(MAIN, TeamType::Main, players), 1);
    let u21 = Eve::team(
        OTHER,
        TeamType::U21,
        vec![Eve::injured(Eve::keeper(200, 20, 110))],
    );
    let mut club = Eve::club(vec![main, u21]);
    club.assign_matchday_sides(Eve::today());
    assert!(
        club.teams
            .teams
            .iter()
            .flat_map(|t| t.players.iter())
            .all(|p| p.matchday_assignment.is_none())
    );
}

/// The last man of a deep first team: the plan gives him football and
/// he has had none of it.
const SHORT: u32 = 110 + 23;

fn b_side() -> Team {
    Eve::competes(
        Eve::team(
            OTHER,
            TeamType::B,
            vec![Eve::keeper(200, 22, 100), Eve::keeper(201, 21, 90)],
        ),
        1,
    )
}

#[test]
fn a_prospect_short_of_football_goes_to_the_b_side_when_the_first_team_is_idle() {
    let mut players = Eve::first_team(24);
    players
        .iter_mut()
        .find(|p| p.id == SHORT)
        .unwrap()
        .birth_date = NaiveDate::from_ymd_opt(2007, 1, 1).unwrap();
    let main = Eve::planned(Eve::team(MAIN, TeamType::Main, players), &[SHORT]);
    let mut club = Eve::club(vec![main, b_side()]);
    club.assign_matchday_sides(Eve::today());
    assert_eq!(Eve::side_of(&club, SHORT), Some(OTHER));
}

#[test]
fn a_man_back_from_an_absence_plays_for_the_reserves_first() {
    let mut players = Eve::first_team(16);
    let regular = players.iter_mut().find(|p| p.id == 112).unwrap();
    regular.player_attributes.recovery_days_remaining = 14;
    regular.player_attributes.days_since_last_match = 60;
    regular.skills.physical.match_readiness = 6.0;
    // The first team's next fixture is three days off.
    let main = Eve::competes(
        Eve::planned(Eve::team(MAIN, TeamType::Main, players), &[]),
        3,
    );
    let reserves = Eve::competes(
        Eve::team(OTHER, TeamType::Reserve, vec![Eve::keeper(200, 22, 100)]),
        1,
    );
    let mut club = Eve::club(vec![main, reserves]);
    club.assign_matchday_sides(Eve::today());
    assert_eq!(Eve::side_of(&club, 112), Some(OTHER));
}

#[test]
fn a_thin_first_team_playing_the_next_day_releases_nobody_it_would_name() {
    // Eighteen fit men: every one of them is in tomorrow's squad or the
    // day after's.
    let short = 110 + 15;
    let main = Eve::competes(
        Eve::planned(
            Eve::team(MAIN, TeamType::Main, Eve::first_team(16)),
            &[short],
        ),
        2,
    );
    let mut club = Eve::club(vec![main, b_side()]);
    club.assign_matchday_sides(Eve::today());
    assert_eq!(Eve::side_of(&club, short), None);
}

#[test]
fn a_senior_is_released_only_while_he_meets_the_matchday_age_limit() {
    for (birth_month, birth_day, expected) in [(1, 1, None), (10, 10, None), (10, 11, Some(OTHER))]
    {
        let mut players = Eve::first_team(24);
        players
            .iter_mut()
            .find(|p| p.id == SHORT)
            .unwrap()
            .birth_date = NaiveDate::from_ymd_opt(2002, birth_month, birth_day).unwrap();
        let main = Eve::planned(Eve::team(MAIN, TeamType::Main, players), &[SHORT]);
        let u19 = Eve::plays_a_development_fixture(Eve::team(
            OTHER,
            TeamType::U19,
            vec![Eve::keeper(200, 18, 90)],
        ));
        let mut club = Eve::club(vec![main, u19]);
        club.assign_matchday_sides(Eve::today());
        assert_eq!(
            Eve::side_of(&club, SHORT),
            expected,
            "fixture on 10 October, birthday on {birth_day}/{birth_month}"
        );
    }
}

#[test]
fn a_released_man_is_with_one_side_only_on_a_day_both_play() {
    let main = Eve::competes(
        Eve::planned(
            Eve::team(MAIN, TeamType::Main, Eve::first_team(24)),
            &[SHORT],
        ),
        1,
    );
    let mut club = Eve::club(vec![main, b_side()]);
    club.assign_matchday_sides(Eve::today());
    assert_eq!(
        Eve::side_of(&club, SHORT),
        Some(OTHER),
        "outside the first team's twenty"
    );

    let player = club
        .teams
        .teams
        .iter()
        .flat_map(|t| t.players.iter())
        .find(|p| p.id == SHORT)
        .unwrap();
    let asked_by = |team_id: u32| {
        EligibilityEvaluator::evaluate(
            player,
            &FixtureEligibility {
                team_id,
                ..Default::default()
            },
            Eve::tomorrow(),
            false,
        )
    };
    assert!(matches!(
        asked_by(MAIN),
        EligibilityDecision::HardBlocked { .. }
    ));
    assert!(matches!(asked_by(OTHER), EligibilityDecision::Eligible));
}

#[test]
fn a_deputy_keeps_the_senior_bench_when_the_general_plan_prefers_a_third_keeper() {
    let mut players = Eve::first_team(24);
    players.push(Eve::keeper(102, 27, 145));
    let mut main = Eve::planned(Eve::team(MAIN, TeamType::Main, players), &[101]);
    let plan = &main.staffs.head_coach().squad_plan;
    assert!(plan.entry(102).unwrap().place < plan.entry(101).unwrap().place);
    *main.players.find_mut(102).unwrap() = Eve::keeper(102, 27, 60);
    let mut club = Eve::club(vec![Eve::competes(main, 1), b_side()]);
    let pass = MatchdayAssignmentPass::new(&club, Eve::tomorrow());
    assert!(pass.held_by_the_first_team().contains(&101));
    club.assign_matchday_sides(Eve::today());
    assert_eq!(Eve::side_of(&club, 101), None);
}

#[test]
fn the_first_teams_bench_keeper_stays_on_a_day_it_plays() {
    // The deputy has had none of his football, and the first team
    // still names him tomorrow.
    let main = Eve::competes(
        Eve::planned(Eve::team(MAIN, TeamType::Main, Eve::first_team(24)), &[101]),
        1,
    );
    let mut club = Eve::club(vec![main, b_side()]);
    club.assign_matchday_sides(Eve::today());
    assert_eq!(Eve::side_of(&club, 101), None);
}

#[test]
fn a_regular_a_match_behind_is_not_sent_to_the_next_side_in_an_idle_fortnight() {
    let mut main = Eve::planned(Eve::team(MAIN, TeamType::Main, Eve::first_team(24)), &[]);
    let regular = main
        .players
        .players
        .iter_mut()
        .find(|p| p.id == 112)
        .unwrap();
    regular.happiness.eligible_official_matches_since_join = 20;
    regular.happiness.official_minutes_since_join = 15 * 90;
    regular.player_attributes.days_since_last_match = 16;
    let mut club = Eve::club(vec![main, b_side()]);
    club.assign_matchday_sides(Eve::today());
    assert_eq!(
        Eve::side_of(&club, 112),
        None,
        "he has had most of his football"
    );
}

#[test]
fn a_fixture_moved_onto_the_day_takes_back_the_men_the_side_had_let_go() {
    // The first team was idle tomorrow as far as it knew, and its
    // deputy keeper went to the B side. Its cup tie is then moved.
    let main = Eve::competes(
        Eve::planned(Eve::team(MAIN, TeamType::Main, Eve::first_team(24)), &[101]),
        4,
    );
    let mut club = Eve::club(vec![main, b_side()]);
    club.assign_matchday_sides(Eve::today());
    assert_eq!(Eve::side_of(&club, 101), Some(OTHER));

    let nominal = Eve::today() + Duration::days(4);
    club.on_fixture_rearranged(MAIN, nominal, Eve::tomorrow(), Eve::tomorrow());
    assert_eq!(Eve::side_of(&club, 101), None);
}

#[test]
fn a_fixture_moved_off_the_day_sends_back_the_men_lent_for_it() {
    let main = Eve::planned(
        Eve::team(MAIN, TeamType::Main, Eve::first_team(24)),
        &[SHORT],
    );
    let mut club = Eve::club(vec![main, b_side()]);
    club.assign_matchday_sides(Eve::today());
    assert_eq!(Eve::side_of(&club, SHORT), Some(OTHER));

    let later = Eve::tomorrow() + Duration::days(2);
    club.on_fixture_rearranged(OTHER, Eve::tomorrow(), later, Eve::tomorrow());
    assert_eq!(Eve::side_of(&club, SHORT), None);
}

#[test]
fn a_first_team_whose_fixture_is_moved_onto_the_day_chooses_its_keeper_first() {
    let mut players = Eve::first_team(16);
    players.retain(|p| !p.positions.is_goalkeeper());
    let main = Eve::competes(Eve::team(MAIN, TeamType::Main, players), 4);
    let u20 = Eve::team(OTHER, TeamType::U20, vec![Eve::keeper(200, 19, 100)]);
    let u18 = Eve::plays_a_development_fixture(Eve::team(
        THIRD,
        TeamType::U18,
        vec![Eve::player(301, PlayerPositionType::DefenderCenter, 17, 80)],
    ));
    let mut club = Eve::club(vec![main, u20, u18]);
    club.assign_matchday_sides(Eve::today());
    assert_eq!(
        Eve::side_of(&club, 200),
        Some(THIRD),
        "the only side known to play"
    );

    let nominal = Eve::today() + Duration::days(4);
    club.on_fixture_rearranged(MAIN, nominal, Eve::tomorrow(), Eve::tomorrow());
    assert_eq!(Eve::side_of(&club, 200), Some(MAIN));
}

#[test]
fn a_fixture_takes_a_few_first_team_players_at_most() {
    let short: Vec<u32> = (110 + 20..110 + 28).collect();
    let main = Eve::planned(Eve::team(MAIN, TeamType::Main, Eve::first_team(28)), &short);
    let mut club = Eve::club(vec![main, b_side()]);
    club.assign_matchday_sides(Eve::today());
    let released = short
        .iter()
        .filter(|id| Eve::side_of(&club, **id) == Some(OTHER))
        .count();
    assert_eq!(released, MatchdayAssignmentPass::RELEASED_PER_FIXTURE);
}

#[test]
fn applying_the_same_assignments_twice_changes_nothing_the_second_time() {
    let main = Eve::competes(
        Eve::planned(
            Eve::team(MAIN, TeamType::Main, Eve::first_team(24)),
            &[SHORT],
        ),
        1,
    );
    let mut club = Eve::club(vec![main, b_side()]);
    let assignments = MatchdayAssignmentPass::new(&club, Eve::tomorrow()).run();
    let mut player_ids: Vec<u32> = assignments.iter().map(|a| a.player_id).collect();
    player_ids.sort_unstable();
    player_ids.dedup();
    assert_eq!(player_ids.len(), assignments.len(), "one record per player");

    let first = RotationApply::apply(&mut club, Eve::tomorrow(), &assignments);
    assert!(first > 0, "the decisions changed at least one player");
    let second = RotationApply::apply(&mut club, Eve::tomorrow(), &assignments);
    assert_eq!(second, 0, "a second application is a no-op");
    assert_eq!(
        Eve::side_of(&club, SHORT).is_some(),
        assignments.iter().any(|a| a.player_id == SHORT)
    );
}

#[test]
fn rotation_runs_alone_without_finance_board_or_a_match() {
    use crate::club::tick::tick::ClubSchedule;
    use crate::club::tick::tick::ClubTickContext;
    use crate::club::tick::tick::ClubTickResult;
    use crate::context::{GlobalContext, SimulationContext};
    use crate::system::SystemId;

    let main = Eve::competes(
        Eve::planned(
            Eve::team(MAIN, TeamType::Main, Eve::first_team(24)),
            &[SHORT],
        ),
        1,
    );
    let mut club = Eve::club(vec![main, b_side()]);
    let simulation =
        SimulationContext::new(Eve::today().and_hms_opt(0, 0, 0).expect("valid midnight"));
    let global = GlobalContext::new(simulation).with_club(1, "Club");
    let tick = ClubTickContext::prepare(&club, global);
    let mut out = ClubTickResult::new(1);
    let schedule = ClubSchedule::new(vec![Box::new(RotationSystem::daily())])
        .expect("rotation-only schedule is valid");

    let trace = schedule.run(&mut club, &tick, &mut out);

    assert_eq!(
        trace.ids().collect::<Vec<_>>(),
        vec![SystemId::new("club.rotation")]
    );
    assert_eq!(Eve::side_of(&club, SHORT), Some(OTHER));
    assert!(out.finance.is_none(), "no finance pass");
    assert!(out.board.is_none(), "no board pass");
    assert!(out.teams.is_empty(), "no match or team pass");
}

/// A U20 outfielder whose Force Match Selection the manager has set.
fn pinned_u20_player(id: u32) -> Player {
    let mut player = Eve::player(id, PlayerPositionType::MidfielderCenter, 19, 90);
    player.is_force_match_selection = true;
    player
}

/// The U20 side with a keeper of its own and the pinned man.
fn u20_side(pinned: Player) -> Team {
    Eve::plays_a_development_fixture(Eve::team(
        OTHER,
        TeamType::U20,
        vec![Eve::keeper(210, 19, 90), pinned],
    ))
}

#[test]
fn a_pinned_u20_player_is_placed_with_the_first_team_on_a_double_matchday() {
    let main = Eve::competes(Eve::team(MAIN, TeamType::Main, Eve::first_team(16)), 1);
    let u20 = u20_side(pinned_u20_player(200));
    let mut club = Eve::club(vec![main, u20]);
    club.assign_matchday_sides(Eve::today());

    assert_eq!(
        Eve::side_of(&club, 200),
        Some(MAIN),
        "the pin is with the first team, not the side he is registered with"
    );

    let assignments = MatchdayAssignmentPass::new(&club, Eve::tomorrow()).run();
    assert_eq!(
        assignments.iter().filter(|a| a.player_id == 200).count(),
        1,
        "the pin is one record and the other passes leave it alone"
    );
}

#[test]
fn a_pinned_player_stays_with_his_side_when_the_first_team_is_idle() {
    let main = Eve::team(MAIN, TeamType::Main, Eve::first_team(16));
    let u20 = u20_side(pinned_u20_player(200));
    let mut club = Eve::club(vec![main, u20]);
    club.assign_matchday_sides(Eve::today());

    assert_eq!(
        Eve::side_of(&club, 200),
        None,
        "without a first-team fixture the pin moves nobody"
    );
}

#[test]
fn the_pin_is_withdrawn_when_the_first_team_has_no_fixture() {
    let main = Eve::competes(Eve::team(MAIN, TeamType::Main, Eve::first_team(16)), 1);
    let u20 = u20_side(pinned_u20_player(200));
    let mut club = Eve::club(vec![main, u20]);
    club.assign_matchday_sides(Eve::today());
    assert_eq!(Eve::side_of(&club, 200), Some(MAIN));

    let idle = club.teams.teams.iter_mut().find(|t| t.id == MAIN).unwrap();
    idle.fixture_window.domestic = FixtureRun::default();
    club.assign_matchday_sides(Eve::today());
    assert_eq!(
        Eve::side_of(&club, 200),
        None,
        "the next pass clears the pin when the first team no longer plays"
    );
}

#[test]
fn an_assigned_pin_is_blocked_from_his_registered_side() {
    let main = Eve::competes(Eve::team(MAIN, TeamType::Main, Eve::first_team(16)), 1);
    let u20 = u20_side(pinned_u20_player(200));
    let mut club = Eve::club(vec![main, u20]);
    club.assign_matchday_sides(Eve::today());

    let player = club.teams.teams[1].players.find(200).unwrap();
    let asked_by = |team_id: u32| {
        EligibilityEvaluator::evaluate(
            player,
            &FixtureEligibility {
                team_id,
                ..Default::default()
            },
            Eve::tomorrow(),
            false,
        )
    };
    assert!(matches!(
        asked_by(OTHER),
        EligibilityDecision::HardBlocked {
            reason: EligibilityReason::WithAnotherSide
        }
    ));
    assert!(matches!(asked_by(MAIN), EligibilityDecision::Eligible));
}

#[test]
fn a_suspended_pin_reserves_the_day_without_granting_clearance() {
    let mut suspended = pinned_u20_player(200);
    suspended.on_match_disciplinary_result(0, 1, 5, CompetitionFamily::Domestic);
    let main = Eve::competes(Eve::team(MAIN, TeamType::Main, Eve::first_team(16)), 1);
    let u20 = u20_side(suspended);
    let mut club = Eve::club(vec![main, u20]);
    club.assign_matchday_sides(Eve::today());

    assert_eq!(
        Eve::side_of(&club, 200),
        Some(MAIN),
        "a ban in the first team's competition cannot release him to the U20s"
    );
    let player = club.teams.teams[1].players.find(200).unwrap();
    assert!(matches!(
        EligibilityEvaluator::evaluate(
            player,
            &FixtureEligibility {
                team_id: MAIN,
                ..Default::default()
            },
            Eve::tomorrow(),
            false
        ),
        EligibilityDecision::HardBlocked {
            reason: EligibilityReason::SuspendedInCompetition
        }
    ));
}

#[test]
fn two_fit_pinned_keepers_need_no_extra_cover_but_an_injured_one_does() {
    for injured in [false, true] {
        let mut players = Eve::first_team(20);
        players[0].is_force_match_selection = true;
        players[1].is_force_match_selection = true;
        players[1].player_attributes.is_injured = injured;
        let main = Eve::competes(Eve::team(MAIN, TeamType::Main, players), 1);
        let lower = Eve::team(OTHER, TeamType::B, vec![Eve::keeper(200, 19, 80)]);
        let mut club = Eve::club(vec![main, lower]);
        club.assign_matchday_sides(Eve::today());
        assert_eq!(Eve::side_of(&club, 200), injured.then_some(MAIN));
    }
}

#[test]
fn first_team_pins_precede_release_and_emergency_keeper_cover() {
    for (plays, pinned) in [(true, true), (true, false), (false, true)] {
        let mut players = Eve::first_team(24);
        players.push(Eve::keeper(155, 19, 80));
        for p in &mut players {
            if [SHORT, 155].contains(&p.id) {
                p.is_force_match_selection = pinned;
            }
        }
        let mut main = Eve::planned(Eve::team(MAIN, TeamType::Main, players), &[SHORT]);
        if plays {
            main = Eve::competes(main, 1);
        }
        let lower = Eve::competes(Eve::team(OTHER, TeamType::B, vec![]), 1);
        let mut club = Eve::club(vec![main, lower]);
        club.assign_matchday_sides(Eve::today());
        for id in [SHORT, 155] {
            if plays && pinned {
                assert_eq!(Eve::side_of(&club, id), Some(MAIN));
            } else if id == SHORT {
                assert_eq!(Eve::side_of(&club, id), Some(OTHER));
            }
        }
    }
}
