use crate::club::staff::perception::SeniorRole;
use crate::club::staff::perception::SeniorStandard;
mod opening;
mod opportunities;
mod replay;

use super::scoring::ScoringEngine;
use super::*;
use crate::PlayerPositions;
use crate::StaffStub;
use crate::Team;
use crate::club::player::skills::{Goalkeeping, Mental, Physical, Technical};
use crate::club::player::statistics::TestDisplay;
use crate::r#match::PlayerMatchEndStats;
use crate::r#match::engine::result::player_stats::AerialDuels;
use crate::{
    ChangeType, IntegerUtils, MatchTacticType, PeopleNameGeneratorData, PlayerClubContract,
    PlayerCollection, PlayerGenerator, PlayerPosition, PlayerSkills, PlayerSquadStatus,
    PlayerStatusType, RelationshipChange, StaffCollection, TeamBuilder, TeamReputation, TeamType,
    TrainingSchedule,
};
use chrono::NaiveDate;
use chrono::{Datelike, Duration, NaiveTime, Utc};

/// The bench of a competition that says nothing else.
const BENCH: usize = 7;

fn starting_pool<'a>(
    team: &Team,
    available: &[&'a Player],
    ctx: &SelectionContext,
    tactics: &Tactics,
) -> Vec<&'a Player> {
    let mut engine = ScoringEngine::for_fixture(team.staffs.head_coach(), team, ctx);
    engine.prepare(
        available,
        team.staffs.head_coach(),
        team.club_id,
        team.id,
        ctx.date,
    );
    FixtureCandidates::read(team, available, ctx, tactics, &engine).starters(tactics)
}

fn call_up_fixture() -> (Team, Player) {
    let date = Utc::now().date_naive();
    let tactics = Tactics::new(MatchTacticType::T442);
    let players = tactics
        .positions()
        .iter()
        .enumerate()
        .map(|(i, &slot)| make_test_player(i as u32 + 1, &[(slot, 18)], 160, date))
        .collect();
    let team = cup_team(players);
    let mut youth = make_test_player(900, &[(PlayerPositionType::MidfielderRight, 20)], 80, date);
    youth.birth_date = date - Duration::days(18 * 365);
    let mut contract = PlayerClubContract::new(1000, date + Duration::days(365));
    contract.squad_status = PlayerSquadStatus::KeyPlayer;
    youth.contract = Some(contract);
    youth.load.form_rating = 9.0;
    youth.training.training_performance = 20.0;
    (team, youth)
}

#[test]
fn academy_key_player_is_cover_not_an_automatic_senior_starter() {
    let (team, mut youth) = call_up_fixture();
    let staff = TestCoach::good_youth();
    let ctx = SelectionContext {
        match_importance: 1.0,
        ..Default::default()
    };
    for status in [PlayerSquadStatus::KeyPlayer, PlayerSquadStatus::NotNeeded] {
        youth.contract.as_mut().unwrap().squad_status = status;
        let result = SquadSelector::select_with_context(&team, &staff, &[&youth], &ctx);
        assert_eq!(result.main_squad.len(), 11);
        assert!(!result.main_squad.iter().any(|p| p.id == youth.id));
        assert!(result.substitutes.iter().any(|p| p.id == youth.id));
        assert!(!result.omissions.iter().any(|p| p.player_id == youth.id));
    }
}

#[test]
fn senior_call_up_gate_preserves_ready_players_pins_and_emergency_starts() {
    let (mut team, mut youth) = call_up_fixture();
    let staff = TestCoach::good_youth();
    let ctx = SelectionContext {
        match_importance: 1.0,
        ..Default::default()
    };
    let mut available = team.players.players();
    available.push(&youth);
    assert!(
        !starting_pool(&team, &available, &ctx, team.tactics.as_ref().unwrap())
            .iter()
            .any(|p| p.id == youth.id)
    );
    TestDisplay::at_level(&mut youth, ctx.date, 173);
    let ready = SquadSelector::select_with_context(&team, &staff, &[&youth], &ctx);
    assert!(ready.main_squad.iter().any(|p| p.id == youth.id));
    TestDisplay::at_level(&mut youth, ctx.date, 80);
    youth.is_force_match_selection = true;
    youth.on_matchday_assigned(ctx.date, team.id);
    let ctx = SelectionContext {
        eligibility: FixtureEligibility {
            team_id: team.id,
            ..ctx.eligibility
        },
        ..ctx
    };
    let pinned = SquadSelector::select_with_context(&team, &staff, &[&youth], &ctx);
    assert!(pinned.main_squad.iter().any(|p| p.id == youth.id));
    youth.is_force_match_selection = false;
    team.players
        .players
        .retain(|p| p.position() != PlayerPositionType::MidfielderRight);
    let emergency = SquadSelector::select_with_context(&team, &staff, &[&youth], &ctx);
    assert_eq!(emergency.main_squad.len(), 11);
    assert!(emergency.main_squad.iter().any(|p| p.id == youth.id));
}

#[test]
fn call_up_readiness_does_not_use_a_weak_fringe_player_or_empty_group_as_a_pass() {
    let date = Utc::now().date_naive();
    let seniors: Vec<Player> = [160, 150, 60]
        .into_iter()
        .enumerate()
        .map(|(i, level)| {
            make_test_player(
                i as u32,
                &[(PlayerPositionType::MidfielderCenter, 18)],
                level,
                date,
            )
        })
        .collect();
    let main = cup_team(seniors);
    let standard = SeniorStandard::of(&main, date);
    let admits =
        |p: &Player| standard.admits(&main, p, SeniorRole::read(p, p.position(), &main, date), 25);
    let mut youth = make_test_player(900, &[(PlayerPositionType::MidfielderCenter, 18)], 80, date);
    assert!(!admits(&youth));
    youth.positions = PlayerPositions {
        positions: vec![PlayerPosition {
            position: PlayerPositionType::Striker,
            level: 18,
        }],
    };
    assert!(!admits(&youth));
}

#[test]
fn stronger_adult_reserve_competes_for_the_bench() {
    let (mut team, mut youth) = call_up_fixture();
    let date = Utc::now().date_naive();
    let shirt = PlayerPositionType::Striker;
    for (id, level) in [(901, 90), (902, 120)] {
        let mut player = make_test_player(id, &[(shirt, 20)], level, date);
        player.birth_date = date - Duration::days(27 * 365);
        team.players.add(player);
    }
    let reserve = team.players.take_player(&902).unwrap();
    youth.positions = reserve.positions.clone();
    let ctx = SelectionContext {
        date,
        bench_size: 1,
        match_importance: 1.0,
        ..Default::default()
    };
    let staff = TestCoach::good_youth();
    let squad = SquadSelector::select_with_context(&team, &staff, &[&reserve, &youth], &ctx);
    assert_eq!(
        squad.substitutes.iter().map(|p| p.id).collect::<Vec<_>>(),
        vec![reserve.id]
    );
}

#[test]
fn an_expired_loan_blocks_selection_even_with_a_manager_pin() {
    let (mut team, _) = call_up_fixture();
    let player = &mut team.players.players[1];
    let id = player.id;
    let date = Utc::now().date_naive();
    player.is_force_match_selection = true;
    player.contract_loan = Some(PlayerClubContract::new_loan(
        100,
        date,
        20,
        200,
        team.club_id,
    ));
    let mut ctx = SelectionContext {
        date,
        eligibility: FixtureEligibility {
            club_id: Some(team.club_id),
            ..Default::default()
        },
        ..Default::default()
    };
    let staff = TestCoach::good_youth();
    let selected = |ctx: &SelectionContext| {
        let squad = SquadSelector::select_with_context(&team, &staff, &[], ctx);
        squad
            .main_squad
            .iter()
            .chain(&squad.substitutes)
            .any(|p| p.id == id)
    };
    assert!(selected(&ctx));
    ctx.date += Duration::days(1);
    assert!(!selected(&ctx));
}

#[test]
fn call_up_starting_standard_tightens_for_important_matches() {
    let (team, mut youth) = call_up_fixture();
    // A 20-level gap in observed form passes the routine band (24), but not the must-win
    // band (10), independently of the attribute-to-ability calibration.
    let reference = 160;
    TestDisplay::at_level(&mut youth, Utc::now().date_naive(), reference - 20);
    let mut available = team.players.players();
    available.push(&youth);
    let pool_contains = |importance, friendly| {
        let ctx = SelectionContext {
            match_importance: importance,
            is_friendly: friendly,
            ..Default::default()
        };
        starting_pool(&team, &available, &ctx, team.tactics.as_ref().unwrap())
            .iter()
            .any(|p| p.id == youth.id)
    };
    assert!(pool_contains(0.1, false));
    assert!(!pool_contains(1.0, false));
    assert!(pool_contains(1.0, true));
}

#[test]
fn call_up_emergency_count_includes_an_outfielder_covering_goal() {
    let (mut team, youth) = call_up_fixture();
    team.players
        .players
        .retain(|p| !p.positions.is_goalkeeper());
    let staff = TestCoach::good_youth();
    let result =
        SquadSelector::select_with_context(&team, &staff, &[&youth], &SelectionContext::default());
    assert_eq!(result.main_squad.len(), 11);
    assert!(result.main_squad.iter().any(|p| p.id == youth.id));
}

#[test]
fn a_fixture_block_excludes_pins_and_emergency_candidates() {
    let date = Utc::now().date_naive();
    let mut team = generate_test_team();
    let staff = generate_test_staff();
    let blocked: Vec<u32> = team.players.iter().take(2).map(|p| p.id).collect();
    for player in team.players.players.iter_mut().take(2) {
        player.is_force_match_selection = true;
        player.contract_loan = Some(PlayerClubContract::new_loan(
            1000,
            date + Duration::days(200),
            77,
            770,
            1,
        ));
    }
    let ctx = SelectionContext {
        eligibility: model::FixtureEligibility {
            opponent_club_id: Some(77),
            ..Default::default()
        },
        ..Default::default()
    };
    for result in [
        SquadSelector::select_with_context(&team, &staff, &[], &ctx),
        SquadSelector::select_for_rotation_with_context(&team, &staff, &[], &ctx),
    ] {
        assert!(
            result
                .main_squad
                .iter()
                .chain(&result.substitutes)
                .all(|p| !blocked.contains(&p.id))
        );
        assert!(result.overlooked.iter().all(|id| !blocked.contains(id)));
    }
    let elsewhere = SelectionContext {
        eligibility: model::FixtureEligibility {
            opponent_club_id: Some(78),
            ..Default::default()
        },
        ..Default::default()
    };
    let result = SquadSelector::select_with_context(&team, &staff, &[], &elsewhere);
    assert!(
        blocked.iter().all(|id| result
            .main_squad
            .iter()
            .chain(&result.substitutes)
            .any(|p| p.id == *id)),
        "against anybody else the pinned loanees are named"
    );
}

#[test]
fn selection_social_preference_does_not_punish_missing_minutes_or_count_memory_twice() {
    let date = Utc::now().date_naive();
    let mut p = make_test_player(1, &[(PlayerPositionType::MidfielderCenter, 18)], 140, date);
    let staff = generate_test_staff();
    let engine = ScoringEngine::from_staff(&staff);
    p.happiness.factors.role_clarity = 0.0;
    let neutral = engine.relationship_score(&p, &staff, date);
    p.happiness.factors.role_clarity = -8.0;
    assert_eq!(engine.relationship_score(&p, &staff, date), neutral);
}

fn test_names() -> PeopleNameGeneratorData {
    PeopleNameGeneratorData {
        first_names: vec!["Test".to_string()],
        last_names: vec!["Player".to_string()],
        nicknames: Vec::new(),
    }
}

/// Uniform skill stamp for synthetic fixture players. Selection
/// perception reads observable skills (`observable_level` /
/// `observable_ceiling`), not the CA digit — `PlayerGenerator` ignores
/// the level argument for skills, so without this stamp a "weak" and a
/// "strong" fixture player carry the same random academy skills and are
/// indistinguishable to any skill-based term.
struct FixtureSkills;

impl FixtureSkills {
    fn stamp(player: &mut Player, level: f32) {
        let v = level.clamp(1.0, 20.0);
        player.skills.technical = Technical {
            corners: v,
            crossing: v,
            dribbling: v,
            finishing: v,
            first_touch: v,
            free_kicks: v,
            heading: v,
            long_shots: v,
            long_throws: v,
            marking: v,
            passing: v,
            penalty_taking: v,
            tackling: v,
            technique: v,
        };
        player.skills.mental = Mental {
            aggression: v,
            anticipation: v,
            bravery: v,
            composure: v,
            concentration: v,
            decisions: v,
            determination: v,
            flair: v,
            leadership: v,
            off_the_ball: v,
            positioning: v,
            teamwork: v,
            vision: v,
            work_rate: v,
        };
        let match_readiness = player.skills.physical.match_readiness;
        player.skills.physical = Physical {
            acceleration: v,
            agility: v,
            balance: v,
            jumping: v,
            natural_fitness: v,
            pace: v,
            stamina: v,
            strength: v,
            match_readiness,
        };
        if player.positions.is_goalkeeper() {
            player.skills.goalkeeping = Goalkeeping {
                aerial_reach: v,
                command_of_area: v,
                communication: v,
                eccentricity: v,
                first_touch: v,
                handling: v,
                kicking: v,
                one_on_ones: v,
                passing: v,
                punching: v,
                reflexes: v,
                rushing_out: v,
                throwing: v,
            };
        }
    }
}

#[test]
fn test_squad_selection_always_produces_11() {
    let team = generate_test_team();
    let staff = generate_test_staff();

    let result = SquadSelector::select(&team, &staff);

    assert_eq!(result.main_squad.len(), 11);
    assert!(!result.substitutes.is_empty());
    assert!(result.substitutes.len() <= BENCH);
}

#[test]
fn test_squad_always_has_goalkeeper() {
    let team = generate_test_team();
    let staff = generate_test_staff();

    let result = SquadSelector::select(&team, &staff);

    let has_gk = result
        .main_squad
        .iter()
        .any(|p| p.tactical_position.current_position == PlayerPositionType::Goalkeeper);
    assert!(has_gk, "Starting 11 must always have a goalkeeper");
}

#[test]
fn test_squad_no_duplicate_players() {
    let team = generate_test_team();
    let staff = generate_test_staff();

    let result = SquadSelector::select(&team, &staff);

    let mut all_ids: Vec<u32> = result.main_squad.iter().map(|p| p.id).collect();
    all_ids.extend(result.substitutes.iter().map(|p| p.id));

    let unique_count = {
        let mut sorted = all_ids.clone();
        sorted.sort();
        sorted.dedup();
        sorted.len()
    };
    assert_eq!(all_ids.len(), unique_count, "No player should appear twice");
}

#[test]
fn test_position_group_matching() {
    let score = SlotFit::position_fit_score(
        &generate_defender_center(),
        PlayerPositionType::DefenderCenterLeft,
    );
    assert!(
        score > 5.0,
        "Same-group player should score well: {}",
        score
    );
}

#[test]
fn test_global_assignment_preserves_specialists() {
    let mut team = generate_test_team();
    let staff = generate_test_staff();
    let date = Utc::now().date_naive();

    let mut players = vec![
        make_test_player(1, &[(PlayerPositionType::Goalkeeper, 20)], 120, date),
        make_test_player(
            2,
            &[
                (PlayerPositionType::DefenderLeft, 20),
                (PlayerPositionType::DefenderCenterLeft, 20),
            ],
            180,
            date,
        ),
        make_test_player(3, &[(PlayerPositionType::DefenderLeft, 18)], 135, date),
        make_test_player(4, &[(PlayerPositionType::DefenderCenterLeft, 5)], 80, date),
    ];

    let filler_positions = [
        PlayerPositionType::DefenderCenterRight,
        PlayerPositionType::DefenderRight,
        PlayerPositionType::MidfielderLeft,
        PlayerPositionType::MidfielderCenterLeft,
        PlayerPositionType::MidfielderCenterRight,
        PlayerPositionType::MidfielderRight,
        PlayerPositionType::ForwardLeft,
        PlayerPositionType::ForwardRight,
    ];
    for (idx, pos) in filler_positions.iter().enumerate() {
        players.push(make_test_player(10 + idx as u32, &[(*pos, 16)], 120, date));
    }

    team.players = PlayerCollection::new(players);
    team.tactics = Some(Tactics::new(MatchTacticType::T442));

    let result = SquadSelector::select(&team, &staff);
    let elite_pos = result
        .main_squad
        .iter()
        .find(|p| p.id == 2)
        .map(|p| p.tactical_position.current_position);
    let specialist_pos = result
        .main_squad
        .iter()
        .find(|p| p.id == 3)
        .map(|p| p.tactical_position.current_position);

    assert_eq!(elite_pos, Some(PlayerPositionType::DefenderCenterLeft));
    assert_eq!(specialist_pos, Some(PlayerPositionType::DefenderLeft));
}

#[test]
fn score_player_for_slot_with_breakdown_total_matches_legacy() {
    let team = generate_test_team();
    let staff = generate_test_staff();
    let tactics = Tactics::new(MatchTacticType::T442);
    let engine = scoring::ScoringEngine::from_staff(&staff);
    let date = Utc::now().date_naive();
    for player in team.players.players() {
        for slot in [
            PlayerPositionType::DefenderLeft,
            PlayerPositionType::MidfielderCenter,
            PlayerPositionType::Striker,
        ] {
            let group = slot.position_group();
            let total_legacy = engine.score_player_for_slot(
                player,
                slot,
                group,
                &staff,
                &tactics,
                date,
                false,
                &[],
            );
            let (total_new, breakdown) = engine.score_player_for_slot_with_breakdown(
                player,
                slot,
                group,
                &staff,
                &tactics,
                date,
                false,
                &[],
            );
            assert!(
                (total_legacy - total_new).abs() < 1e-3,
                "breakdown total {} must match legacy total {}",
                total_new,
                total_legacy
            );
            assert!(
                (breakdown.total() - total_new).abs() < 1e-3,
                "summed breakdown {} must match returned total {}",
                breakdown.total(),
                total_new
            );
        }
    }
}

// ========== Want-away / transfer-status selection tests ==========

#[test]
fn transfer_status_does_not_block_match_availability() {
    // Requirement 1/2: Lst, Req and Unh are soft signals, not hard
    // availability blocks — a want-away contracted player is still selectable.
    let date = Utc::now().date_naive();
    let mut p = make_test_player(1, &[(PlayerPositionType::MidfielderCenter, 16)], 130, date);
    p.statuses.add(date, PlayerStatusType::Lst);
    p.statuses.add(date, PlayerStatusType::Req);
    p.statuses.add(date, PlayerStatusType::Unh);
    assert!(
        helpers::PlayerAvailability::is_available(&p, false),
        "a transfer-listed, transfer-requested, unhappy player must still be available"
    );
}

#[test]
fn hard_availability_blocks_still_apply() {
    // Requirement 8: the genuine availability gates are untouched.
    let date = Utc::now().date_naive();

    let mut injured = make_test_player(1, &[(PlayerPositionType::MidfielderCenter, 16)], 130, date);
    injured.player_attributes.is_injured = true;
    assert!(!helpers::PlayerAvailability::is_available(&injured, false));

    let mut banned = make_test_player(2, &[(PlayerPositionType::MidfielderCenter, 16)], 130, date);
    banned.player_attributes.is_banned = true;
    assert!(!helpers::PlayerAvailability::is_available(&banned, false));
    assert!(
        helpers::PlayerAvailability::is_available(&banned, true),
        "a ban does not apply in a friendly"
    );

    let mut intl = make_test_player(3, &[(PlayerPositionType::MidfielderCenter, 16)], 130, date);
    intl.statuses.add(date, PlayerStatusType::Int);
    assert!(!helpers::PlayerAvailability::is_available(&intl, false));

    let mut low = make_test_player(4, &[(PlayerPositionType::MidfielderCenter, 16)], 130, date);
    low.player_attributes.condition = 500; // ~5% — below HARD_CONDITION_FLOOR
    assert!(!helpers::PlayerAvailability::is_available(&low, false));
}

#[test]
fn listed_unhappy_player_gets_bounded_penalty_not_exclusion() {
    // Requirement 4: a listed player with poor morale AND a poor manager
    // relationship takes only a small, bounded penalty — never a hard exclusion.
    let date = Utc::now().date_naive();
    let staff = generate_test_staff();
    let engine = ScoringEngine::from_staff(&staff);

    let mut p = make_test_player(1, &[(PlayerPositionType::MidfielderCenter, 16)], 130, date);
    p.statuses.add(date, PlayerStatusType::Lst);
    p.statuses.add(date, PlayerStatusType::Req);
    p.statuses.add(date, PlayerStatusType::Unh);
    p.happiness.morale = 5.0;
    p.player_attributes.days_since_last_match = 2;
    // Poor manager relationship.
    let neg = RelationshipChange::negative(ChangeType::TacticalDisagreement, 2.0);
    p.relations.update_staff_relationship(staff.id, neg, date);

    let adj = engine.want_away_adjustment(&p, &staff, date, false);
    assert!(
        adj < 0.0,
        "a disaffected want-away player should take a penalty, got {adj}"
    );
    assert!(adj >= -2.0, "the penalty must stay bounded, got {adj}");
    // ...and he is never excluded from the available pool by it.
    assert!(helpers::PlayerAvailability::is_available(&p, false));
}

#[test]
fn settled_player_has_zero_want_away_adjustment() {
    // The modifier is dormant for the overwhelming majority of players, so it
    // never perturbs normal selection.
    let date = Utc::now().date_naive();
    let staff = generate_test_staff();
    let engine = ScoringEngine::from_staff(&staff);
    let p = make_test_player(1, &[(PlayerPositionType::MidfielderCenter, 16)], 130, date);
    assert_eq!(engine.want_away_adjustment(&p, &staff, date, false), 0.0);
}

/// The paired cup roster with its right-back star's move at `status`.
fn roster_with_move(status: PlayerStatusType, date: NaiveDate) -> (Team, u32) {
    let mut roster = paired_cup_roster();
    let leaving = 9u32;
    for p in roster.iter_mut().filter(|p| p.id == leaving) {
        p.statuses.add(date, status);
    }
    (cup_team(roster), leaving)
}

#[test]
fn an_agreed_move_keeps_a_starter_out_of_a_must_win() {
    let date = Utc::now().date_naive();
    let staff = generate_test_staff();
    let ctx = SelectionContext {
        match_importance: 1.0,
        ..SelectionContext::default()
    };
    for status in [PlayerStatusType::Bid, PlayerStatusType::Trn] {
        let (team, leaving) = roster_with_move(status, date);
        for result in [
            SquadSelector::select_with_context(&team, &staff, &[], &ctx),
            SquadSelector::select_for_rotation_with_context(&team, &staff, &[], &ctx),
        ] {
            assert_eq!(result.main_squad.len(), 11);
            assert!(
                result
                    .main_squad
                    .iter()
                    .chain(&result.substitutes)
                    .all(|mp| mp.id != leaving),
                "{status:?}: a player whose move is agreed was named"
            );
        }
    }
}

#[test]
fn an_agreed_move_gives_way_when_the_side_cannot_name_eleven() {
    let date = Utc::now().date_naive();
    let staff = generate_test_staff();
    let tactics = Tactics::new(MatchTacticType::T442);
    let mut players: Vec<Player> = tactics
        .positions()
        .iter()
        .enumerate()
        .map(|(i, &slot)| make_test_player(i as u32 + 1, &[(slot, 18)], 140, date))
        .collect();
    let leaving = players[5].id;
    players[5].statuses.add(date, PlayerStatusType::Trn);
    let team = cup_team(players);

    let result =
        SquadSelector::select_with_context(&team, &staff, &[], &SelectionContext::default());
    assert_eq!(result.main_squad.len(), 11);
    assert!(
        result.main_squad.iter().any(|mp| mp.id == leaving),
        "with ten others, the side names the man whose move is agreed"
    );
}

#[test]
fn an_offered_keeper_can_cover_an_agreed_move_emergency() {
    let date = NaiveDate::from_ymd_opt(2028, 6, 24).unwrap();
    let ctx = SelectionContext {
        date,
        ..Default::default()
    };
    let staff = generate_test_staff();
    let mut roster = paired_cup_roster();
    let mut keepers = roster.iter_mut().filter(|p| p.positions.is_goalkeeper());
    keepers.next().unwrap().player_attributes.is_injured = true;
    keepers
        .next()
        .unwrap()
        .statuses
        .add(date, PlayerStatusType::Int);
    let mut team = cup_team(roster);
    let position = [(PlayerPositionType::Goalkeeper, 20)];
    let mut reserve = make_test_player(900, &position, 140, date);
    reserve.birth_date = NaiveDate::from_ymd_opt(2007, 8, 29).unwrap();
    reserve.statuses.add(date, PlayerStatusType::Bid);
    let mut other = make_test_player(901, &position, 120, date);
    let mut leaving_forward =
        make_test_player(902, &[(PlayerPositionType::Striker, 20)], 180, date);
    leaving_forward.statuses.add(date, PlayerStatusType::Trn);
    let picks = |side: &Team, offered: &[&Player]| {
        [
            SquadSelector::select_with_context(side, &staff, offered, &ctx),
            SquadSelector::select_for_rotation_with_context(side, &staff, offered, &ctx),
        ]
        .map(|sheet| starting_goalkeeper_id(&sheet))
    };

    assert_eq!(picks(&team, &[&reserve]), [Some(reserve.id); 2]);
    let offered = [&leaving_forward, &reserve, &reserve];
    let full = SquadSelector::available_pool(&team, &offered, &ctx);
    let (rotation, guests) = SquadSelector::rotation_available_pool(&team, &offered, &ctx, true);
    for pool in [full, rotation] {
        assert_eq!(pool.iter().filter(|p| p.id == reserve.id).count(), 1);
        assert!(pool.iter().all(|p| p.id != leaving_forward.id));
    }
    assert_eq!(guests, [reserve.id]);
    assert_eq!(picks(&team, &[&reserve, &other]), [Some(other.id); 2]);
    other.player_attributes.condition = 1200;
    assert_eq!(
        picks(&team, &[&reserve, &other]),
        [Some(other.id), Some(reserve.id)]
    );
    reserve.player_attributes.is_injured = true;
    assert!(!picks(&team, &[&reserve]).contains(&Some(reserve.id)));
    reserve.player_attributes.is_injured = false;
    team.team_type = TeamType::U18;
    reserve.birth_date = NaiveDate::from_ymd_opt(2001, 8, 29).unwrap();
    assert!(!picks(&team, &[&reserve]).contains(&Some(reserve.id)));
    reserve.birth_date = NaiveDate::from_ymd_opt(2011, 8, 29).unwrap();
    reserve.is_force_match_selection = true;
    assert_eq!(picks(&team, &[&reserve]), [Some(reserve.id); 2]);
    reserve.is_force_match_selection = false;
    assert_eq!(picks(&team, &[&reserve]), [Some(reserve.id); 2]);
}

#[test]
fn a_borrowed_keeper_remains_eligible_until_his_twenty_fourth_birthday() {
    use super::observation::{CandidateEligibility, SelectionPool};

    let birth = NaiveDate::from_ymd_opt(2002, 9, 30).unwrap();
    let on = |day| NaiveDate::from_ymd_opt(2026, 9, day).unwrap();
    let staff = generate_test_staff();
    let mut team = cup_team(gk_outfield(8));
    let mut keeper = make_test_player(
        34044739,
        &[(PlayerPositionType::Goalkeeper, 20)],
        130,
        on(25),
    );
    keeper.birth_date = birth;
    let mut defender =
        make_test_player(901, &[(PlayerPositionType::DefenderRight, 20)], 130, on(25));
    defender.birth_date = birth;
    let offered = [&keeper, &defender];
    let plan = CoachSquadPlan::default();
    for (side, day, expected) in [
        (TeamType::U18, 25, true),
        (TeamType::U18, 29, true),
        (TeamType::U18, 30, false),
        (TeamType::Main, 30, true),
    ] {
        team.team_type = side;
        let ctx = SelectionContext {
            date: on(day),
            development_guest_ids: vec![defender.id],
            ..Default::default()
        };
        let sheets = [
            SquadSelector::select_with_context(&team, &staff, &offered, &ctx),
            SquadSelector::select_for_rotation_with_context(&team, &staff, &offered, &ctx),
        ];
        let picks = sheets.each_ref().map(starting_goalkeeper_id);
        assert_eq!(
            picks.map(|id| id == Some(keeper.id)),
            [expected; 2],
            "{side:?} on {day} September: {picks:?}"
        );
        let competitive = SquadSelector::available_pool(&team, &offered, &ctx);
        let (available, _) =
            SquadSelector::rotation_available_pool(&team, &offered, &ctx, side == TeamType::Main);
        for candidates in [&competitive, &available] {
            assert_eq!(
                candidates.iter().any(|p| p.id == defender.id),
                expected,
                "an offered outfielder follows the same registration rule"
            );
        }
        let pool = SelectionPool {
            team: &team,
            staff: &staff,
            context: &ctx,
            plan: &plan,
            offered: &offered,
            available: &available,
            contest: None,
        };
        let accepted = available.iter().any(|p| p.id == keeper.id);
        assert_eq!(
            CandidateEligibility::of(&pool, &keeper, false, accepted),
            if expected {
                CandidateEligibility::Available
            } else {
                CandidateEligibility::AboveRegistrationAge
            }
        );
    }
}

#[test]
fn a_domestic_suspension_allows_a_keeper_to_play_a_youth_friendly() {
    use crate::club::player::events::discipline::CompetitionFamily;

    let date = NaiveDate::from_ymd_opt(2030, 3, 8).unwrap();
    let staff = generate_test_staff();
    let keeper = |id| {
        let mut p = make_test_player(id, &[(PlayerPositionType::Goalkeeper, 18)], 110, date);
        p.birth_date = NaiveDate::from_ymd_opt(2012, 9, 1).unwrap();
        p.on_match_disciplinary_result(0, 1, 5, CompetitionFamily::Domestic);
        assert!(p.player_attributes.is_banned);
        p
    };
    let picks = |team: &Team, offered: &[&Player], is_friendly| {
        let ctx = SelectionContext {
            date,
            is_friendly,
            ..Default::default()
        };
        [
            SquadSelector::select_with_context(team, &staff, offered, &ctx),
            SquadSelector::select_for_rotation_with_context(team, &staff, offered, &ctx),
        ]
    };
    let mut roster = gk_outfield(8);
    roster.push(keeper(900));
    let mut team = cup_team(roster);
    team.team_type = TeamType::U18;
    assert_eq!(
        picks(&team, &[], true)
            .each_ref()
            .map(starting_goalkeeper_id),
        [Some(900); 2]
    );
    for sheet in picks(&team, &[], false) {
        assert!(
            sheet
                .main_squad
                .iter()
                .chain(&sheet.substitutes)
                .all(|p| p.id != 900)
        );
    }

    // Both keepers may figure in the friendly. Only one can start in goal.
    team.players.add(keeper(901));
    let [_, rotation] = picks(&team, &[], true);
    assert!(matches!(starting_goalkeeper_id(&rotation), Some(900 | 901)));
    assert_eq!(bench_goalkeeper_count(&rotation), 1);
    assert!(
        team.players
            .iter()
            .filter(|p| p.positions.is_goalkeeper())
            .all(|p| p.is_suspended_in(CompetitionFamily::Domestic))
    );

    // A move-agreed, offered keeper may cover the emergency only in a fixture he can play.
    let mut offered = keeper(902);
    offered.statuses.add(date, PlayerStatusType::Bid);
    let mut short = cup_team(gk_outfield(8));
    short.team_type = TeamType::U18;
    assert_eq!(
        picks(&short, &[&offered], true)
            .each_ref()
            .map(starting_goalkeeper_id),
        [Some(902); 2]
    );
    for sheet in picks(&short, &[&offered], false) {
        assert!(
            sheet
                .main_squad
                .iter()
                .chain(&sheet.substitutes)
                .all(|p| p.id != 902)
        );
    }
}

#[test]
fn a_second_keeper_completes_the_eleven_in_a_vacant_outfield_shirt() {
    let date = NaiveDate::from_ymd_opt(2026, 8, 1).unwrap();
    let staff = generate_test_staff();
    let tactics = Tactics::new(MatchTacticType::T442);
    let ctx = SelectionContext {
        date,
        ..Default::default()
    };
    for all_outfielders_are_strikers in [false, true] {
        let mut players: Vec<_> = tactics
            .positions()
            .iter()
            .enumerate()
            .filter(|(index, _)| *index != 2)
            .map(|(index, &slot)| {
                let position =
                    if all_outfielders_are_strikers && slot != PlayerPositionType::Goalkeeper {
                        PlayerPositionType::Striker
                    } else {
                        slot
                    };
                make_test_player(index as u32 + 1, &[(position, 18)], 120, date)
            })
            .collect();
        players.push(make_test_player(
            99,
            &[(PlayerPositionType::Goalkeeper, 18)],
            130,
            date,
        ));
        let team = cup_team(players);
        for sheet in [
            SquadSelector::select_with_context(&team, &staff, &[], &ctx),
            SquadSelector::select_for_rotation_with_context(&team, &staff, &[], &ctx),
        ] {
            assert_eq!(sheet.main_squad.len(), 11);
            assert_eq!(
                sheet
                    .main_squad
                    .iter()
                    .filter(
                        |p| p.tactical_position.current_position == PlayerPositionType::Goalkeeper
                    )
                    .count(),
                1
            );
            let mut vacant = tactics.positions().to_vec();
            for starter in sheet.main_squad {
                let shirt = starter.tactical_position.current_position;
                let index = vacant
                    .iter()
                    .position(|&slot| slot == shirt)
                    .unwrap_or_else(|| {
                        panic!("shirt {shirt:?} already filled, remaining positions {vacant:?}")
                    });
                vacant.remove(index);
            }
            assert!(vacant.is_empty());
        }
    }
}

#[test]
fn a_listed_player_is_as_eligible_as_an_unlisted_one() {
    let date = Utc::now().date_naive();
    let mut p = make_test_player(1, &[(PlayerPositionType::Striker, 16)], 150, date);
    let fixture = model::FixtureEligibility::default();
    let unlisted = model::EligibilityEvaluator::evaluate(&p, &fixture, date, false);
    p.statuses.add(date, PlayerStatusType::Lst);
    p.statuses.add(date, PlayerStatusType::Req);
    p.statuses.add(date, PlayerStatusType::Unh);
    let listed = model::EligibilityEvaluator::evaluate(&p, &fixture, date, false);
    assert!(matches!(unlisted, model::EligibilityDecision::Eligible));
    assert!(matches!(listed, model::EligibilityDecision::Eligible));
}

#[test]
fn friendly_drops_disaffection_penalty() {
    // A friendly is exactly where a manager hands a disaffected listed player
    // minutes to stay sharp — the disaffection penalty is dropped.
    let date = Utc::now().date_naive();
    let staff = generate_test_staff();
    let engine = ScoringEngine::from_staff(&staff);
    let mut p = make_test_player(1, &[(PlayerPositionType::MidfielderCenter, 16)], 130, date);
    p.statuses.add(date, PlayerStatusType::Req);
    p.statuses.add(date, PlayerStatusType::Unh);
    p.happiness.morale = 5.0;
    let neg = RelationshipChange::negative(ChangeType::TacticalDisagreement, 2.0);
    p.relations.update_staff_relationship(staff.id, neg, date);

    let competitive = engine.want_away_adjustment(&p, &staff, date, false);
    let friendly = engine.want_away_adjustment(&p, &staff, date, true);
    assert!(
        friendly > competitive,
        "a friendly must not pile a disaffection penalty on a listed player \
         (friendly {friendly}, competitive {competitive})"
    );
}

#[test]
fn status_census_separates_market_from_unavailable() {
    // Diagnostics: market / near-transfer status is reported separately from
    // genuine unavailability, and never counted as a selection block.
    let date = Utc::now().date_naive();
    let mut injured = make_test_player(1, &[(PlayerPositionType::MidfielderCenter, 16)], 130, date);
    injured.player_attributes.is_injured = true;
    let mut listed = make_test_player(2, &[(PlayerPositionType::MidfielderCenter, 16)], 130, date);
    listed.statuses.add(date, PlayerStatusType::Lst);
    let mut requested = make_test_player(3, &[(PlayerPositionType::Striker, 16)], 130, date);
    requested.statuses.add(date, PlayerStatusType::Req);
    let mut near_transfer = make_test_player(4, &[(PlayerPositionType::Striker, 16)], 130, date);
    near_transfer.statuses.add(date, PlayerStatusType::Trn);
    let healthy = make_test_player(5, &[(PlayerPositionType::DefenderCenter, 16)], 130, date);

    let players: Vec<&Player> = vec![&injured, &listed, &requested, &near_transfer, &healthy];
    let census = helpers::SelectionStatusCensus::of(&players, false);

    assert_eq!(census.injured, 1);
    assert_eq!(census.listed, 1);
    assert_eq!(census.requested, 1);
    assert_eq!(census.agreed_transfer, 1);
    assert_eq!(
        census.unavailable_total(),
        1,
        "only the injured player genuinely blocks selection"
    );
    assert_eq!(
        census.market_total(),
        3,
        "listed + requested + agreed-transfer are market statuses, not unavailability"
    );
}

#[test]
fn rotation_keeps_listed_player_benches_near_transfer() {
    // Rotation/friendly selection keeps a listed player sharp but protects a
    // near-transfer one from a meaningless game.
    let date = Utc::now().date_naive();
    let staff = generate_test_staff();

    let mut players = Vec::new();
    // A real keeper so the GK slot doesn't pull an outfielder.
    players.push(make_test_player(
        99,
        &[(PlayerPositionType::Goalkeeper, 16)],
        130,
        date,
    ));
    // Twelve otherwise-identical midfielders for ten outfield rotation spots.
    for id in 1..=12u32 {
        players.push(make_test_player(
            id,
            &[(PlayerPositionType::MidfielderCenter, 16)],
            130,
            date,
        ));
    }
    if let Some(p) = players.iter_mut().find(|p| p.id == 1) {
        p.statuses.add(date, PlayerStatusType::Trn); // near transfer — protect
    }
    if let Some(p) = players.iter_mut().find(|p| p.id == 2) {
        p.statuses.add(date, PlayerStatusType::Lst); // listed — keep sharp
    }

    let mut team = generate_test_team();
    team.players = PlayerCollection::new(players);
    team.tactics = Some(Tactics::new(MatchTacticType::T442));

    let ctx = SelectionContext {
        is_friendly: true,
        ..SelectionContext::default()
    };
    let result = SquadSelector::select_for_rotation_with_context(&team, &staff, &[], &ctx);
    let starters: Vec<u32> = result.main_squad.iter().map(|p| p.id).collect();

    assert!(
        !starters.contains(&1),
        "a near-transfer player should be protected from a meaningless friendly"
    );
    assert!(
        starters.contains(&2),
        "a listed player should be kept match-sharp in rotation"
    );
}

// ========== Test helpers ==========

fn generate_test_team() -> Team {
    let mut team = TeamBuilder::new()
        .id(1)
        .league_id(Some(1))
        .club_id(1)
        .name("Test Team".to_string())
        .slug("test-team".to_string())
        .team_type(TeamType::Main)
        .training_schedule(TrainingSchedule::new(
            NaiveTime::from_hms_opt(10, 0, 0).unwrap(),
            NaiveTime::from_hms_opt(17, 0, 0).unwrap(),
        ))
        .reputation(TeamReputation::new(100, 100, 100))
        .players(PlayerCollection::new(generate_test_players()))
        .staffs(StaffCollection::new(Vec::new()))
        .tactics(Some(Tactics::new(MatchTacticType::T442)))
        .build()
        .expect("Failed to build test team");

    team.tactics = Some(Tactics::new(MatchTacticType::T442));
    team
}

fn generate_test_staff() -> Staff {
    StaffStub::build()
}

fn generate_test_players() -> Vec<Player> {
    let mut players = Vec::new();
    let names = test_names();

    for &position in &[
        PlayerPositionType::Goalkeeper,
        PlayerPositionType::DefenderLeft,
        PlayerPositionType::DefenderCenter,
        PlayerPositionType::DefenderRight,
        PlayerPositionType::MidfielderLeft,
        PlayerPositionType::MidfielderCenter,
        PlayerPositionType::MidfielderRight,
        PlayerPositionType::Striker,
    ] {
        for _ in 0..3 {
            let level = IntegerUtils::random(15, 20) as u8;
            let player =
                PlayerGenerator::generate(1, Utc::now().date_naive(), position, level, &names);
            players.push(player);
        }
    }

    players
}

fn generate_defender_center() -> Player {
    let names = test_names();
    PlayerGenerator::generate(
        1,
        Utc::now().date_naive(),
        PlayerPositionType::DefenderCenter,
        18,
        &names,
    )
}

fn make_test_player(
    id: u32,
    positions: &[(PlayerPositionType, u8)],
    current_ability: u8,
    date: NaiveDate,
) -> Player {
    let mut player =
        PlayerGenerator::generate(1, date, positions[0].0, positions[0].1, &test_names());
    player.id = id;
    player.positions = PlayerPositions {
        positions: positions
            .iter()
            .map(|(position, level)| PlayerPosition {
                position: *position,
                level: *level,
            })
            .collect(),
    };
    player.player_attributes.current_ability = current_ability;
    player.player_attributes.condition = 9500;
    player.player_attributes.fitness = 9000;
    player.player_attributes.days_since_last_match = 7;
    FixtureSkills::stamp(&mut player, current_ability as f32 / 10.0);
    TestDisplay::at_level(&mut player, date, current_ability);
    player
}

// ========== Domestic cup selection tests ==========

#[allow(clippy::too_many_arguments)]
fn make_cup_player(
    id: u32,
    position: PlayerPositionType,
    level: u8,
    status: PlayerSquadStatus,
    age_years: i32,
    days_idle: u16,
    played: u16,
    physical_load_7: f32,
) -> Player {
    let date = Utc::now().date_naive();
    let mut player = PlayerGenerator::generate(1, date, position, level, &test_names());
    player.id = id;
    player.positions = PlayerPositions {
        positions: vec![PlayerPosition { position, level }],
    };
    player.player_attributes.current_ability = (level as u16 * 10).min(255) as u8;
    player.player_attributes.condition = 9500;
    player.player_attributes.fitness = 9000;
    player.player_attributes.days_since_last_match = days_idle;
    player.statistics.played = played;
    player.load.physical_load_7 = physical_load_7;
    player.birth_date = NaiveDate::from_ymd_opt(date.year() - age_years, 1, 1).unwrap();

    let mut contract = PlayerClubContract::new(
        10_000,
        NaiveDate::from_ymd_opt(date.year() + 2, 6, 1).unwrap(),
    );
    contract.squad_status = status;
    player.contract = Some(contract);
    // What a coach sees is the level asked for, not the generator's draw.
    FixtureSkills::stamp(&mut player, level as f32);
    player
}

fn cup_team(players: Vec<Player>) -> Team {
    let mut team = TeamBuilder::new()
        .id(1)
        .league_id(Some(1))
        .club_id(1)
        .name("Cup Team".to_string())
        .slug("cup-team".to_string())
        .team_type(TeamType::Main)
        .training_schedule(TrainingSchedule::new(
            NaiveTime::from_hms_opt(10, 0, 0).unwrap(),
            NaiveTime::from_hms_opt(17, 0, 0).unwrap(),
        ))
        .reputation(TeamReputation::new(100, 100, 100))
        .players(PlayerCollection::new(players))
        .staffs(StaffCollection::new(Vec::new()))
        .tactics(Some(Tactics::new(MatchTacticType::T442)))
        .build()
        .expect("Failed to build cup team");
    team.tactics = Some(Tactics::new(MatchTacticType::T442));
    team
}

/// Registration, not selection.
///
/// An age-limited competition refuses a senior however short the side is
/// and whichever squad he was borrowed from — which is how a 27-year-old
/// goalkeeper came to be named in a Serie A U18 fixture. The cap is the
/// oldest age-limited band there is, so the overage rules that already
/// lend a twenty-three-year-old to an academy side are untouched.
#[test]
fn an_age_limited_side_refuses_a_borrowed_senior() {
    let date = Utc::now().date_naive();
    let staff = generate_test_staff();
    // A side too thin to fill a bench from its own roster, so the borrowed
    // pool is genuinely the only place a second keeper can come from.
    let mut thin: Vec<Player> = paired_cup_roster();
    thin.retain(|p| !p.positions.is_goalkeeper() || p.id == 1);
    thin.truncate(12);
    let mut youth = cup_team(thin);
    youth.team_type = TeamType::U18;

    let senior = make_cup_player(
        900,
        PlayerPositionType::Goalkeeper,
        18,
        PlayerSquadStatus::KeyPlayer,
        27,
        30,
        0,
        0.0,
    );
    let overage = make_cup_player(
        901,
        PlayerPositionType::Goalkeeper,
        18,
        PlayerSquadStatus::KeyPlayer,
        22,
        30,
        0,
        0.0,
    );
    let reserves: Vec<&Player> = vec![&senior, &overage];
    let ctx = SelectionContext {
        date,
        match_importance: 0.9,
        ..SelectionContext::default()
    };

    let result = SquadSelector::select_with_context(&youth, &staff, &reserves, &ctx);
    let named = |id: u32| {
        result.main_squad.iter().any(|p| p.id == id)
            || result.substitutes.iter().any(|p| p.id == id)
    };
    assert!(
        !named(900),
        "a 27-year-old may not be registered in an U18 side"
    );
    assert!(
        named(901),
        "and the overage keeper the competition does allow still is"
    );

    // …while a senior side borrowing the same man is untouched.
    let mut senior_side = cup_team(paired_cup_roster());
    senior_side.team_type = TeamType::Main;
    let result = SquadSelector::select_with_context(&senior_side, &staff, &reserves, &ctx);
    assert!(
        result.main_squad.len() + result.substitutes.len() > 11,
        "the senior side still assembles a full matchday squad"
    );
}

fn domestic_cup_ctx(round: u8, total: u8, own: u16, opp: u16, importance: f32) -> SelectionContext {
    SelectionContext {
        match_importance: importance,
        competition: SelectionCompetition::DomesticCup {
            round,
            total_rounds: total,
            own_reputation: own,
            opponent_reputation: opp,
        },
        ..SelectionContext::default()
    }
}

/// A starter (high status, fresh, heavily loaded) plus a fringe alternative
/// (rotation/backup/prospect, idle, no minutes) for each formation slot.
/// Starters get odd ids, fringe players even ids — so the tests can count
/// which group started without re-deriving squad status.
fn paired_cup_roster() -> Vec<Player> {
    let positions = [
        PlayerPositionType::Goalkeeper,
        PlayerPositionType::DefenderLeft,
        PlayerPositionType::DefenderCenterLeft,
        PlayerPositionType::DefenderCenterRight,
        PlayerPositionType::DefenderRight,
        PlayerPositionType::MidfielderLeft,
        PlayerPositionType::MidfielderCenterLeft,
        PlayerPositionType::MidfielderCenterRight,
        PlayerPositionType::MidfielderRight,
        PlayerPositionType::ForwardLeft,
        PlayerPositionType::ForwardRight,
    ];
    let mut players = Vec::new();
    let mut id = 1u32;
    for (i, pos) in positions.iter().enumerate() {
        let star_status = if i % 2 == 0 {
            PlayerSquadStatus::KeyPlayer
        } else {
            PlayerSquadStatus::FirstTeamRegular
        };
        // Established starter: high status, fresh, recently overloaded.
        players.push(make_cup_player(id, *pos, 16, star_status, 27, 2, 25, 320.0));
        id += 1;

        let (fringe_status, fringe_age) = match i % 4 {
            0 => (PlayerSquadStatus::MainBackupPlayer, 24),
            1 => (PlayerSquadStatus::FirstTeamSquadRotation, 22),
            2 => (PlayerSquadStatus::HotProspectForTheFuture, 18),
            _ => (PlayerSquadStatus::DecentYoungster, 20),
        };
        // Fringe alternative: idle, no minutes this season.
        players.push(make_cup_player(
            id,
            *pos,
            15,
            fringe_status,
            fringe_age,
            21,
            0,
            0.0,
        ));
        id += 1;
    }
    players
}

#[test]
fn a_pinned_player_starts_an_early_cup_tie() {
    // A force-selected player starts even when the football owed to the
    // man behind him would otherwise take the shirt.
    let staff = generate_test_staff();
    let mut players = paired_cup_roster();
    // id 3 is an outfield starter (odd id). Pin him to the senior XI.
    let forced_id = 3;
    for p in players.iter_mut() {
        if p.id == forced_id {
            p.is_force_match_selection = true;
        }
    }
    let team = cup_team(players);
    let ctx = domestic_cup_ctx(1, 5, 1000, 600, 0.30);

    let result = SquadSelector::select_with_context(&team, &staff, &[], &ctx);
    assert!(
        result.main_squad.iter().any(|p| p.id == forced_id),
        "force-selected player must start regardless of cup rotation"
    );
}

#[test]
fn cup_selection_keeps_safety_guarantees() {
    // Injured / banned / international-duty players stay unavailable, the XI
    // still fields a goalkeeper, and no id appears twice across XI and bench.
    let staff = generate_test_staff();
    let mut players = paired_cup_roster();
    let date = Utc::now().date_naive();
    for p in players.iter_mut() {
        match p.id {
            5 => p.player_attributes.is_injured = true,
            7 => p.player_attributes.is_banned = true,
            9 => p.statuses.add(date, PlayerStatusType::Int),
            _ => {}
        }
    }
    let team = cup_team(players);
    let ctx = domestic_cup_ctx(1, 5, 1000, 600, 0.30);

    let result = SquadSelector::select_with_context(&team, &staff, &[], &ctx);

    let mut all_ids: Vec<u32> = result.main_squad.iter().map(|p| p.id).collect();
    all_ids.extend(result.substitutes.iter().map(|p| p.id));
    for unavailable in [5u32, 7, 9] {
        assert!(
            !all_ids.contains(&unavailable),
            "unavailable player {unavailable} must not be selected"
        );
    }

    let unique = {
        let mut s = all_ids.clone();
        s.sort_unstable();
        s.dedup();
        s.len()
    };
    assert_eq!(all_ids.len(), unique, "no player may appear twice");

    assert!(
        result
            .main_squad
            .iter()
            .any(|p| p.tactical_position.current_position == PlayerPositionType::Goalkeeper),
        "starting XI must contain a goalkeeper"
    );
}

/// Two keepers — an established #1 and a rested backup a notch below — plus
/// one outfielder per outfield slot, so a full XI forms and the only real
/// contest is in goal.
fn two_keeper_roster() -> Vec<Player> {
    let mut players = vec![
        make_cup_player(
            1,
            PlayerPositionType::Goalkeeper,
            16,
            PlayerSquadStatus::KeyPlayer,
            27,
            3,
            25,
            0.0,
        ),
        make_cup_player(
            2,
            PlayerPositionType::Goalkeeper,
            15,
            PlayerSquadStatus::MainBackupPlayer,
            24,
            21,
            0,
            0.0,
        ),
    ];
    let outfield = [
        PlayerPositionType::DefenderLeft,
        PlayerPositionType::DefenderCenterLeft,
        PlayerPositionType::DefenderCenterRight,
        PlayerPositionType::DefenderRight,
        PlayerPositionType::MidfielderLeft,
        PlayerPositionType::MidfielderCenterLeft,
        PlayerPositionType::MidfielderCenterRight,
        PlayerPositionType::MidfielderRight,
        PlayerPositionType::ForwardLeft,
        PlayerPositionType::ForwardRight,
    ];
    for (i, pos) in outfield.iter().enumerate() {
        players.push(make_cup_player(
            10 + i as u32,
            *pos,
            15,
            PlayerSquadStatus::FirstTeamRegular,
            24,
            5,
            10,
            100.0,
        ));
    }
    players
}

fn starting_goalkeeper_id(result: &PlayerSelectionResult) -> Option<u32> {
    result
        .main_squad
        .iter()
        .find(|p| p.tactical_position.current_position == PlayerPositionType::Goalkeeper)
        .map(|p| p.id)
}

#[test]
fn a_club_with_no_declared_order_fields_its_best_keeper_by_eye_in_every_competition() {
    // No goalkeeping department has reviewed this room: the better keeper
    // to the eye (id 1) plays the league, an early cup tie and the final.
    let staff = generate_test_staff();
    let team = cup_team(two_keeper_roster());
    for ctx in [
        league_ctx(0.66),
        domestic_cup_ctx(1, 5, 1000, 1000, 0.30),
        domestic_cup_ctx(5, 5, 1000, 1000, 0.95),
    ] {
        let result = SquadSelector::select_with_context(&team, &staff, &[], &ctx);
        assert_eq!(starting_goalkeeper_id(&result), Some(1));
    }
}

/// The brief of a club whose order is keeper 1 then keeper 2, with the
/// domestic cup declared as the deputy's up to `reach` of the bracket.
fn declared_order(reach: Option<f32>) -> KeeperSelectionBrief {
    KeeperSelectionBrief {
        number_one: Some(1),
        deputy: Some(2),
        third: None,
        nominated: None,
        authority: 0.8,
        nominee_assurance: None,
        fixture_standard: None,
        rested: None,
        deputy_cup_reach: reach,
    }
}

fn with_brief(mut ctx: SelectionContext, brief: KeeperSelectionBrief) -> SelectionContext {
    ctx.keeper_brief = Some(brief);
    ctx
}

#[test]
fn a_crowded_week_does_not_rest_the_number_one() {
    // Three matches in eight days, a fixture that leaves all its room, and
    // a ledger that owes the deputy a month of football: the gloves do not
    // move.
    use crate::club::staff::PlanReading;
    use crate::club::team::ClubWeek;
    let mut staff = generate_test_staff();
    staff.id = 7;
    let mut team = cup_team(two_keeper_roster());
    staff.squad_plan.revise(&PlanReading::of(
        &team.players,
        &Tactics::new(MatchTacticType::T442),
        Utc::now().date_naive(),
    ));
    for player in team.players.players.iter_mut() {
        match player.id {
            1 => {
                for _ in 0..12 {
                    player.happiness.note_official_appearance(true);
                    player.happiness.official_minutes_since_join += 90;
                }
            }
            2 => {
                for _ in 0..12 {
                    player.on_match_overlooked(false);
                }
            }
            _ => {}
        }
    }
    let ctx = SelectionContext {
        match_importance: 0.45,
        room: Some(1.0),
        week: ClubWeek {
            since_last: Some(3),
            to_next: Some(3),
            next_importance: 0.9,
        },
        ..SelectionContext::default()
    };
    let result = SquadSelector::select_with_context(
        &team,
        &staff,
        &[],
        &with_brief(ctx, declared_order(Some(0.5))),
    );
    assert_eq!(starting_goalkeeper_id(&result), Some(1));
    assert!(benched_as_goalkeeper(&result, 2));
}

#[test]
fn the_deputy_keeps_the_cup_to_the_declared_round_whoever_the_opponent_is() {
    let staff = generate_test_staff();
    let team = cup_team(two_keeper_roster());
    // Declared to the quarter-final of a five-round cup.
    let brief = declared_order(Some(0.5));
    for (own, opponent) in [(3000, 900), (1000, 1000), (900, 3000)] {
        let third_round = with_brief(domestic_cup_ctx(3, 5, own, opponent, 0.5), brief);
        let result = SquadSelector::select_with_context(&team, &staff, &[], &third_round);
        assert_eq!(
            starting_goalkeeper_id(&result),
            Some(2),
            "a third-round tie against {opponent} is the deputy's"
        );
        assert!(benched_as_goalkeeper(&result, 1));
    }
    let semi_final = with_brief(domestic_cup_ctx(4, 5, 1000, 1000, 0.8), brief);
    let result = SquadSelector::select_with_context(&team, &staff, &[], &semi_final);
    assert_eq!(
        starting_goalkeeper_id(&result),
        Some(1),
        "past the declared round the number one starts"
    );
}

#[test]
fn an_injured_number_one_hands_every_fixture_to_the_declared_deputy() {
    let staff = generate_test_staff();
    let mut players = two_keeper_roster();
    players[0].player_attributes.is_injured = true;
    let team = cup_team(players);
    let brief = declared_order(None);
    for ctx in [
        league_ctx(0.66),
        league_ctx(1.0),
        domestic_cup_ctx(5, 5, 1000, 1000, 0.95),
    ] {
        let result =
            SquadSelector::select_with_context(&team, &staff, &[], &with_brief(ctx, brief));
        assert_eq!(starting_goalkeeper_id(&result), Some(2));
    }
}

// ========== Cup rotation strength tests ==========
//
// All use `paired_cup_roster` (one established star + one idle fringe per
// slot) and count non-established starters via id parity — odd = star,
// even = fringe.

#[test]
fn a_pinned_player_is_not_swapped_out_of_an_early_cup_tie() {
    // Stronger version of the existing force-selection test: even after
    // the swap pass runs in early/weak conditions, a force-selected
    // established player still starts.
    let staff = generate_test_staff();
    let mut players = paired_cup_roster();
    let forced_id = 3u32; // an established outfielder
    for p in players.iter_mut() {
        if p.id == forced_id {
            p.is_force_match_selection = true;
        }
    }
    let team = cup_team(players);
    // Heavy-rotation context: weak opponent, early round.
    let ctx = domestic_cup_ctx(1, 5, 3000, 900, 0.30);

    let result = SquadSelector::select_with_context(&team, &staff, &[], &ctx);
    assert!(
        result.main_squad.iter().any(|p| p.id == forced_id),
        "force-selected player must survive the swap pass and remain in XI"
    );
}

// ========== Force-selection hard placement ==========
//
// A competitive side starts its assigned, eligible forced players when its
// XI has room. Friendlies use ordinary rotation.

/// Squads and formations for forced selection cases.
struct ForceFixture;

impl ForceFixture {
    fn reserve_team(players: Vec<Player>) -> Team {
        let mut team = TeamBuilder::new()
            .id(2)
            .league_id(Some(1))
            .club_id(1)
            .name("Reserve Team".to_string())
            .slug("reserve-team".to_string())
            .team_type(TeamType::B)
            .training_schedule(TrainingSchedule::new(
                NaiveTime::from_hms_opt(10, 0, 0).unwrap(),
                NaiveTime::from_hms_opt(17, 0, 0).unwrap(),
            ))
            .reputation(TeamReputation::new(100, 100, 100))
            .players(PlayerCollection::new(players))
            .staffs(StaffCollection::new(Vec::new()))
            .tactics(Some(Tactics::new(MatchTacticType::T442)))
            .build()
            .expect("Failed to build reserve team");
        team.tactics = Some(Tactics::new(MatchTacticType::T442));
        team
    }

    /// A full T442 outfield of established specialists (one per non-`FL` slot)
    /// plus a goalkeeper — ids 1..=10. The `ForwardLeft` slot is left open for a
    /// test to contest. Specialists sit at `level` with a flat, deterministic
    /// skill of 16.0 so a cross-position fill never out-scores a slot's own
    /// specialist (and the contest doesn't hinge on the generator's random
    /// skill scatter).
    fn specialists_minus_forward_left(level: u8) -> Vec<Player> {
        let slots = [
            PlayerPositionType::Goalkeeper,
            PlayerPositionType::DefenderLeft,
            PlayerPositionType::DefenderCenterLeft,
            PlayerPositionType::DefenderCenterRight,
            PlayerPositionType::DefenderRight,
            PlayerPositionType::MidfielderLeft,
            PlayerPositionType::MidfielderCenterLeft,
            PlayerPositionType::MidfielderCenterRight,
            PlayerPositionType::MidfielderRight,
            PlayerPositionType::ForwardRight,
        ];
        let mut players = Vec::new();
        for (id, &pos) in (1u32..).zip(slots.iter()) {
            players.push(DevPlayer::with_skill(
                make_cup_player(
                    id,
                    pos,
                    level,
                    PlayerSquadStatus::FirstTeamRegular,
                    26,
                    5,
                    12,
                    100.0,
                ),
                16.0,
            ));
        }
        players
    }
}

#[test]
fn force_selected_weak_outfielder_starts_over_stronger_rival() {
    // A weak pinned forward must take the contested ForwardLeft slot off a
    // clearly stronger, non-pinned rival in a competitive match.
    let staff = generate_test_staff();
    // Specialists sit a level above the rival so the rival can never escape the
    // contested ForwardLeft slot by displacing one of them at another position —
    // his only natural home is FL, the slot the pin claims.
    let mut players = ForceFixture::specialists_minus_forward_left(18);

    // The rival (skill 12 — would beat the pin for FL on merit) and the weak
    // pin (skill 8). The rival is below the 16.0 specialists, so FL is his only
    // home; the pin claims it and he drops out.
    players.push(DevPlayer::with_skill(
        make_cup_player(
            100,
            PlayerPositionType::ForwardLeft,
            17,
            PlayerSquadStatus::FirstTeamRegular,
            27,
            4,
            20,
            100.0,
        ),
        12.0,
    ));
    let mut weak = DevPlayer::with_skill(
        make_cup_player(
            101,
            PlayerPositionType::ForwardLeft,
            9,
            PlayerSquadStatus::DecentYoungster,
            24,
            6,
            2,
            80.0,
        ),
        8.0,
    );
    weak.is_force_match_selection = true;
    players.push(weak);

    let team = cup_team(players);
    // BestEleven, high importance: on merit the strong forward starts.
    let result = SquadSelector::select_with_context(&team, &staff, &[], &league_ctx(0.9));

    assert!(
        result.main_squad.iter().any(|p| p.id == 101),
        "a force-selected outfielder must start even when much weaker than a rival"
    );
    assert!(
        !result.main_squad.iter().any(|p| p.id == 100),
        "the stronger non-pinned rival yields the contested slot to the pin"
    );
}

#[test]
fn an_offered_pin_starts_for_the_first_team() {
    // The first team honours the pin whether or not the day's assignment
    // pass has run: direct callers that build a side by hand still get the
    // manager's start, and the assignment changes nothing about it.
    let staff = generate_test_staff();
    let slots = [
        PlayerPositionType::Goalkeeper,
        PlayerPositionType::DefenderLeft,
        PlayerPositionType::DefenderCenterLeft,
        PlayerPositionType::DefenderCenterRight,
        PlayerPositionType::DefenderRight,
        PlayerPositionType::MidfielderLeft,
        PlayerPositionType::MidfielderCenterLeft,
        PlayerPositionType::MidfielderCenterRight,
        PlayerPositionType::MidfielderRight,
        PlayerPositionType::ForwardLeft,
        PlayerPositionType::ForwardRight,
    ];
    let mut players = Vec::new();
    for (id, &pos) in (1u32..).zip(slots.iter()) {
        players.push(make_cup_player(
            id,
            pos,
            16,
            PlayerSquadStatus::FirstTeamRegular,
            26,
            5,
            12,
            100.0,
        ));
    }
    let team = cup_team(players);

    let mut reserve = make_cup_player(
        500,
        PlayerPositionType::MidfielderCenter,
        12,
        PlayerSquadStatus::DecentYoungster,
        19,
        10,
        0,
        0.0,
    );
    reserve.is_force_match_selection = true;
    let mut ctx = league_ctx(0.9);
    ctx.eligibility.team_id = team.id;
    let unassigned = SquadSelector::select_with_context(&team, &staff, &[&reserve], &ctx);
    assert!(
        unassigned.main_squad.iter().any(|p| p.id == 500),
        "the first team starts an offered pin without an assignment record"
    );
    reserve.on_matchday_assigned(ctx.date, team.id);
    let result = SquadSelector::select_with_context(&team, &staff, &[&reserve], &ctx);
    assert!(
        result.main_squad.iter().any(|p| p.id == 500),
        "the settled assignment still starts the pin"
    );
}

#[test]
fn force_selected_backup_goalkeeper_starts() {
    // The pin reaches the goalkeeper slot too: a force-selected backup keeper
    // takes the gloves off the stronger #1 (who used to keep them because the
    // force bonus never touched `goalkeeper_score`).
    let staff = generate_test_staff();
    let mut players = two_keeper_roster();
    for p in players.iter_mut() {
        if p.id == 2 {
            p.is_force_match_selection = true;
        }
    }
    use crate::club::player::events::discipline::CompetitionFamily;
    let mut team = cup_team(players);
    team.team_type = TeamType::Main;
    // Must-win league game — no cup rotation, so on merit the #1 (id 1) keeps.
    let result = SquadSelector::select_with_context(&team, &staff, &[], &league_ctx(0.95));

    assert_eq!(
        starting_goalkeeper_id(&result),
        Some(2),
        "a force-selected backup keeper must take the gloves over the #1"
    );
    assert!(
        result.substitutes.iter().any(|p| p.id == 1),
        "the displaced #1 keeper should be benched, not dropped"
    );

    // The same engine no longer forces him into another club side's XI.
    for tier in [TeamType::B, TeamType::U20] {
        team.team_type = tier;
        let sheet = SquadSelector::select_with_context(&team, &staff, &[], &league_ctx(0.95));
        assert_eq!(
            starting_goalkeeper_id(&sheet),
            Some(1),
            "the pin is a first-team pin, not a {tier:?} one"
        );
    }

    team.team_type = TeamType::Main;
    team.players
        .find_mut(2)
        .unwrap()
        .on_match_disciplinary_result(0, 1, 5, CompetitionFamily::Domestic);
    let next = SquadSelector::select_with_context(&team, &staff, &[], &league_ctx(0.95));
    assert_eq!(starting_goalkeeper_id(&next), Some(1));
    assert!(next.substitutes.iter().all(|p| p.id != 2));
}

#[test]
fn a_pinned_visiting_keeper_starts_for_the_first_team_only() {
    // An academy keeper offered to the first team starts over a stronger
    // senior when the manager has pinned him; the same man is not forced
    // into a B or U20 XI, even when the club has put him with that side.
    let staff = generate_test_staff();
    let mut team = cup_team(two_keeper_roster());
    let mut keeper = make_cup_player(
        900,
        PlayerPositionType::Goalkeeper,
        12,
        PlayerSquadStatus::DecentYoungster,
        19,
        6,
        2,
        80.0,
    );
    keeper.is_force_match_selection = true;
    let mut ctx = league_ctx(0.95);
    ctx.eligibility.team_id = team.id;
    let result = SquadSelector::select_with_context(&team, &staff, &[&keeper], &ctx);
    assert_eq!(
        starting_goalkeeper_id(&result),
        Some(900),
        "the first team starts the pinned academy keeper over its stronger #1"
    );

    let mut assigned = keeper.clone();
    for tier in [TeamType::B, TeamType::U20] {
        team.team_type = tier;
        assigned.on_matchday_assigned(ctx.date, team.id);
        let sheet = SquadSelector::select_with_context(&team, &staff, &[&assigned], &ctx);
        assert_ne!(
            starting_goalkeeper_id(&sheet),
            Some(900),
            "the pin is not a forced start for a {tier:?} XI"
        );
    }
}

#[test]
fn a_visiting_pin_uses_the_actual_competition_on_the_pitch_and_the_bench() {
    use super::model::EligibilityEvaluator;
    use crate::club::player::events::discipline::CompetitionFamily;
    let staff = generate_test_staff();
    let team = cup_team(two_keeper_roster());
    let mut ctx = league_ctx(0.9);
    ctx.eligibility.team_id = team.id;
    ctx.eligibility.club_id = Some(team.club_id);
    let mut visitor = make_test_player(
        500,
        &[(PlayerPositionType::MidfielderCenter, 18)],
        120,
        ctx.date,
    );
    visitor.is_force_match_selection = true;
    visitor.on_next_fixture_family(CompetitionFamily::Continental);
    visitor.on_match_disciplinary_result(0, 1, 5, CompetitionFamily::Continental);
    assert!(visitor.player_attributes.is_banned);
    for family in [CompetitionFamily::Domestic, CompetitionFamily::Continental] {
        ctx.eligibility.family = family;
        let admitted = family == CompetitionFamily::Domestic;
        let sheet = SquadSelector::select_with_context(&team, &staff, &[&visitor], &ctx);
        assert_eq!(
            sheet.main_squad.iter().any(|p| p.id == visitor.id),
            admitted
        );
        assert!(sheet.substitutes.iter().all(|p| p.id != visitor.id));
        assert_eq!(
            EligibilityEvaluator::loan_opportunity(&visitor, &ctx.eligibility, ctx.date, false),
            admitted
        );
    }
    let short = cup_team(gk_outfield(10));
    let mut keeper = make_test_player(501, &[(PlayerPositionType::Goalkeeper, 18)], 100, ctx.date);
    keeper.on_next_fixture_family(CompetitionFamily::Continental);
    keeper.on_match_disciplinary_result(0, 1, 5, CompetitionFamily::Continental);
    keeper.player_attributes.condition = 50;
    for family in [CompetitionFamily::Domestic, CompetitionFamily::Continental] {
        ctx.eligibility.family = family;
        let sheet = SquadSelector::select_with_context(&short, &staff, &[&keeper], &ctx);
        assert_eq!(
            starting_goalkeeper_id(&sheet) == Some(501),
            family == CompetitionFamily::Domestic
        );
    }
}

#[test]
fn a_pinned_prospect_with_a_future_agreement_still_starts_only_for_his_current_club() {
    use crate::club::player::transfer::PreContractAgreement;
    let staff = generate_test_staff();
    let team = cup_team(paired_cup_roster());
    let mut ctx = league_ctx(0.9);
    ctx.eligibility.team_id = team.id;
    ctx.eligibility.club_id = Some(team.club_id);
    let mut p = make_cup_player(
        500,
        PlayerPositionType::MidfielderCenter,
        12,
        PlayerSquadStatus::DecentYoungster,
        19,
        10,
        0,
        0.,
    );
    p.is_force_match_selection = true;
    p.stage_pre_contract(
        PreContractAgreement {
            mandate: None,
            signing_reason: None,
            request_id: None,
            pitch: None,
            pitch_eligible: None,
            playing_time: None,
            to_club_id: 200,
            to_country_id: 1,
            annual_wage: 80000,
            contract_years: 2,
            promised_status: None,
            agreed_on: ctx.date,
        },
        ctx.date,
    );
    assert!(p.move_is_agreed() && !p.immediate_departure());
    let starts = |p: &Player, ctx: &SelectionContext| {
        SquadSelector::select_with_context(&team, &staff, &[p], ctx)
            .main_squad
            .iter()
            .any(|s| s.id == p.id)
    };
    assert!(starts(&p, &ctx));
    ctx.eligibility.club_id = Some(200);
    assert!(!starts(&p, &ctx));
    ctx.eligibility.club_id = Some(team.club_id);
    p.player_attributes.condition = 100;
    assert!(!starts(&p, &ctx));
    p.player_attributes.condition = 9800;
    p.clear_pre_contract();
    p.statuses.add(ctx.date, PlayerStatusType::Bid);
    assert!(p.immediate_departure());
    assert!(!starts(&p, &ctx));
}

#[test]
fn unavailable_force_selected_players_stay_excluded() {
    // Hard availability beats the pin: injured / banned / international-duty
    // pinned players never make the squad.
    let staff = generate_test_staff();
    let date = Utc::now().date_naive();
    let mut players = paired_cup_roster();
    for p in players.iter_mut() {
        match p.id {
            3 => {
                p.is_force_match_selection = true;
                p.player_attributes.is_injured = true;
            }
            5 => {
                p.is_force_match_selection = true;
                p.player_attributes.is_banned = true;
            }
            7 => {
                p.is_force_match_selection = true;
                p.statuses.add(date, PlayerStatusType::Int);
            }
            _ => {}
        }
    }
    let team = cup_team(players);
    let result = SquadSelector::select_with_context(&team, &staff, &[], &league_ctx(0.7));

    for id in [3u32, 5, 7] {
        assert!(
            !result.main_squad.iter().any(|p| p.id == id)
                && !result.substitutes.iter().any(|p| p.id == id),
            "unavailable force-selected player {id} must stay excluded — availability overrides the pin"
        );
    }
}

#[test]
fn force_selection_overflow_no_duplicates_and_deterministic() {
    // More pins than XI slots: the best feasible eleven are fielded, the
    // surplus pins are benched ahead of ordinary players, and the result is
    // deterministic with no duplicate ids.
    let staff = generate_test_staff();
    let mut players = Vec::new();
    // One ordinary keeper.
    players.push(make_cup_player(
        1,
        PlayerPositionType::Goalkeeper,
        16,
        PlayerSquadStatus::FirstTeamRegular,
        27,
        4,
        20,
        0.0,
    ));
    // Thirteen pinned outfielders — more than the ten outfield places.
    let forced_slots = [
        PlayerPositionType::DefenderLeft,
        PlayerPositionType::DefenderCenterLeft,
        PlayerPositionType::DefenderCenterRight,
        PlayerPositionType::DefenderRight,
        PlayerPositionType::MidfielderLeft,
        PlayerPositionType::MidfielderCenterLeft,
        PlayerPositionType::MidfielderCenterRight,
        PlayerPositionType::MidfielderRight,
        PlayerPositionType::ForwardLeft,
        PlayerPositionType::ForwardRight,
        PlayerPositionType::DefenderCenter,
        PlayerPositionType::MidfielderCenter,
        PlayerPositionType::Striker,
    ];
    for (id, &pos) in (100u32..).zip(forced_slots.iter()) {
        let mut p = make_cup_player(
            id,
            pos,
            15,
            PlayerSquadStatus::FirstTeamRegular,
            25,
            5,
            10,
            100.0,
        );
        p.is_force_match_selection = true;
        players.push(p);
    }
    // Four ordinary outfielders who must yield to the pins.
    for ord_id in 200..204u32 {
        players.push(make_cup_player(
            ord_id,
            PlayerPositionType::MidfielderCenter,
            16,
            PlayerSquadStatus::FirstTeamRegular,
            26,
            5,
            12,
            100.0,
        ));
    }

    let mut team = cup_team(players);
    let ctx = league_ctx(0.7);
    for kind in [TeamType::Main, TeamType::B, TeamType::U20] {
        team.team_type = kind;
        if kind == TeamType::U20 {
            for p in &mut team.players.players {
                p.birth_date = ctx.date - Duration::weeks(19 * 52);
            }
        }
        let select = || {
            if kind == TeamType::U20 {
                SquadSelector::select_for_rotation_with_context(&team, &staff, &[], &ctx)
            } else {
                SquadSelector::select_with_context(&team, &staff, &[], &ctx)
            }
        };
        let r1 = select();
        let r2 = select();
        assert_eq!(r1.main_squad.len(), 11, "XI is always eleven");

        let mut all: Vec<u32> = r1.main_squad.iter().map(|p| p.id).collect();
        all.extend(r1.substitutes.iter().map(|p| p.id));
        let unique = {
            let mut s = all.clone();
            s.sort_unstable();
            s.dedup();
            s.len()
        };
        assert_eq!(
            all.len(),
            unique,
            "no id may appear twice across XI and bench"
        );

        let xi1: Vec<u32> = r1.main_squad.iter().map(|p| p.id).collect();
        let xi2: Vec<u32> = r2.main_squad.iter().map(|p| p.id).collect();
        assert_eq!(xi1, xi2, "overflow XI must be deterministic");
        let b1: Vec<u32> = r1.substitutes.iter().map(|p| p.id).collect();
        let b2: Vec<u32> = r2.substitutes.iter().map(|p| p.id).collect();
        assert_eq!(b1, b2, "overflow bench must be deterministic");

        let pinned_in_xi = r1
            .main_squad
            .iter()
            .filter(|p| (100..113).contains(&p.id))
            .count();
        if kind == TeamType::Main {
            assert_eq!(
                pinned_in_xi, 10,
                "all ten outfield places go to pinned players"
            );
            let pinned_on_bench = r1
                .substitutes
                .iter()
                .filter(|p| (100..113).contains(&p.id))
                .count();
            assert_eq!(pinned_on_bench, 3, "the three surplus pins are benched");
            assert!(
                !r1.main_squad.iter().any(|p| (200..204).contains(&p.id)),
                "ordinary players never start ahead of pins in the overflow case"
            );
        } else {
            assert!(
                pinned_in_xi <= 10,
                "a {kind:?} side fields eleven men, pinned or not"
            );
        }
    }
    // A side without a specialist keeper uses one outfielder in goal.
    team.players
        .players
        .retain(|p| !p.positions.is_goalkeeper());
    let sheet = SquadSelector::select_for_rotation_with_context(&team, &staff, &[], &ctx);
    let mut ids: Vec<_> = sheet.main_squad.iter().map(|p| p.id).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), 11);
}

#[test]
fn friendly_rotation_ignores_force_selection() {
    // The pin is a competitive-only override: a weak pinned player who would
    // start a competitive match must NOT be forced into a friendly, where the
    // squad is rotated on merit/rest.
    let staff = generate_test_staff();
    let slots = [
        PlayerPositionType::Goalkeeper,
        PlayerPositionType::DefenderLeft,
        PlayerPositionType::DefenderCenterLeft,
        PlayerPositionType::DefenderCenterRight,
        PlayerPositionType::DefenderRight,
        PlayerPositionType::MidfielderLeft,
        PlayerPositionType::MidfielderCenterLeft,
        PlayerPositionType::MidfielderCenterRight,
        PlayerPositionType::MidfielderRight,
        PlayerPositionType::ForwardLeft,
        PlayerPositionType::ForwardRight,
    ];
    let mut players = Vec::new();
    for (id, &pos) in (1u32..).zip(slots.iter()) {
        let mut regular = make_cup_player(
            id,
            pos,
            16,
            PlayerSquadStatus::FirstTeamRegular,
            26,
            6,
            12,
            80.0,
        );
        // The rotation path judges players on observable skills, so the
        // strength gap must live in the skills, not just the CA digit.
        FixtureSkills::stamp(&mut regular, 16.0);
        players.push(regular);
    }
    // A weak pinned midfielder: forced in a competitive match, ignored here.
    let mut weak = make_cup_player(
        500,
        PlayerPositionType::MidfielderCenterLeft,
        8,
        PlayerSquadStatus::DecentYoungster,
        24,
        6,
        2,
        80.0,
    );
    FixtureSkills::stamp(&mut weak, 6.0);
    weak.is_force_match_selection = true;
    players.push(weak);

    let team = cup_team(players);
    let ctx = SelectionContext {
        is_friendly: true,
        ..SelectionContext::default()
    };

    // Sanity: the same weak pin DOES start the equivalent competitive fixture.
    let competitive = SquadSelector::select_with_context(&team, &staff, &[], &league_ctx(0.9));
    assert!(
        competitive.main_squad.iter().any(|p| p.id == 500),
        "the pin must start a competitive match (control for the friendly check)"
    );

    let friendly = SquadSelector::select_for_rotation_with_context(&team, &staff, &[], &ctx);
    assert!(
        !friendly.main_squad.iter().any(|p| p.id == 500),
        "a friendly must not honour the force-selection pin"
    );
}

#[test]
fn a_forced_starters_pin_is_first_team_only() {
    // The same weak pin that takes the first team's ForwardLeft shirt is not
    // forced into a B or U20 XI: those sides select him on merit alone.
    let staff = generate_test_staff();
    let mut players = ForceFixture::specialists_minus_forward_left(18);
    players.push(DevPlayer::with_skill(
        make_cup_player(
            100,
            PlayerPositionType::ForwardLeft,
            17,
            PlayerSquadStatus::FirstTeamRegular,
            27,
            4,
            20,
            100.0,
        ),
        12.0,
    ));
    let mut pinned = DevPlayer::with_skill(
        make_cup_player(
            101,
            PlayerPositionType::ForwardLeft,
            9,
            PlayerSquadStatus::DecentYoungster,
            24,
            6,
            2,
            80.0,
        ),
        8.0,
    );
    pinned.is_force_match_selection = true;
    players.push(pinned);

    let mut team = ForceFixture::reserve_team(players);
    for tier in [TeamType::B, TeamType::U20] {
        team.team_type = tier;
        let ctx = league_ctx(0.9);
        for sheet in [
            SquadSelector::select_with_context(&team, &staff, &[], &ctx),
            SquadSelector::select_for_rotation_with_context(&team, &staff, &[], &ctx),
        ] {
            assert!(
                !sheet.main_squad.iter().any(|p| p.id == 101),
                "the pin is not a forced start for a {tier:?} XI"
            );
            assert!(
                sheet.main_squad.iter().any(|p| p.id == 100),
                "the {tier:?} side picks the stronger man on merit"
            );
        }
    }

    // Control: the first team honours the same pin.
    team.team_type = TeamType::Main;
    let sheet = SquadSelector::select_with_context(&team, &staff, &[], &league_ctx(0.9));
    assert!(
        sheet.main_squad.iter().any(|p| p.id == 101),
        "the first team still starts the manager's pin"
    );
}

#[test]
fn a_pinned_player_left_out_of_the_first_team_is_still_reported() {
    // More pins than the first team can name: the surplus men are left out
    // of the matchday squad, and the feed must still explain their absence
    // as the manager's own pin, even at a low squad status.
    let staff = generate_test_staff();
    let slots = [
        PlayerPositionType::Goalkeeper,
        PlayerPositionType::DefenderLeft,
        PlayerPositionType::DefenderCenterLeft,
        PlayerPositionType::DefenderCenterRight,
        PlayerPositionType::DefenderRight,
        PlayerPositionType::MidfielderLeft,
        PlayerPositionType::MidfielderCenterLeft,
        PlayerPositionType::MidfielderCenterRight,
        PlayerPositionType::MidfielderRight,
        PlayerPositionType::ForwardLeft,
        PlayerPositionType::ForwardRight,
    ];
    let mut players = Vec::new();
    for id in 100u32..119 {
        let slot = slots[(id as usize - 100) % slots.len()];
        let mut pinned = make_cup_player(
            id,
            slot,
            12,
            PlayerSquadStatus::DecentYoungster,
            24,
            6,
            0,
            0.0,
        );
        pinned.is_force_match_selection = true;
        players.push(pinned);
    }
    let team = cup_team(players);
    let result = SquadSelector::select_with_context(&team, &staff, &[], &league_ctx(0.9));

    let named: Vec<u32> = result
        .main_squad
        .iter()
        .chain(&result.substitutes)
        .map(|p| p.id)
        .collect();
    let left_out: Vec<u32> = (100u32..119).filter(|id| !named.contains(id)).collect();
    assert!(!left_out.is_empty(), "the test needs more pins than shirts");
    for id in left_out {
        assert!(
            result.omissions.iter().any(|o| o.player_id == id),
            "the first team still reports the pinned man {id} it could not name"
        );
    }
}

#[test]
fn a_lower_side_does_not_report_the_first_team_pin_as_its_omission() {
    // The same weak pin that the first team would force into its XI is
    // merely a squad man for the B side. Left out there, he is not a
    // force-selected oversight of the B side's selector.
    let staff = generate_test_staff();
    let mut players = ForceFixture::specialists_minus_forward_left(18);
    players.push(DevPlayer::with_skill(
        make_cup_player(
            100,
            PlayerPositionType::ForwardLeft,
            17,
            PlayerSquadStatus::FirstTeamRegular,
            27,
            4,
            20,
            100.0,
        ),
        12.0,
    ));
    let mut weak = DevPlayer::with_skill(
        make_cup_player(
            101,
            PlayerPositionType::ForwardLeft,
            9,
            PlayerSquadStatus::DecentYoungster,
            24,
            6,
            2,
            80.0,
        ),
        8.0,
    );
    weak.is_force_match_selection = true;
    players.push(weak);
    for id in 200u32..207 {
        players.push(make_cup_player(
            id,
            PlayerPositionType::MidfielderCenter,
            15,
            PlayerSquadStatus::FirstTeamSquadRotation,
            25,
            6,
            10,
            90.0,
        ));
    }

    let mut team = ForceFixture::reserve_team(players);
    team.team_type = TeamType::B;
    let ctx = SelectionContext {
        bench_size: 0,
        ..league_ctx(0.9)
    };
    let result = SquadSelector::select_with_context(&team, &staff, &[], &ctx);

    assert!(
        !result.main_squad.iter().any(|p| p.id == 101)
            && !result.substitutes.iter().any(|p| p.id == 101),
        "the B side does not force the first-team pin into its squad"
    );
    assert!(
        !result.omissions.iter().any(|o| o.player_id == 101),
        "a lower side does not describe the first-team pin as a forced oversight"
    );
}

#[test]
fn an_early_cup_tie_keeps_the_teams_shape() {
    // The rotation pass must not corrupt the XI: no duplicate ids across
    // XI and bench, exactly one goalkeeper, all 11 tactical slots filled.
    let staff = generate_test_staff();
    let team = cup_team(paired_cup_roster());
    let ctx = domestic_cup_ctx(1, 5, 3000, 900, 0.30);

    let result = SquadSelector::select_with_context(&team, &staff, &[], &ctx);

    assert_eq!(result.main_squad.len(), 11, "XI must always be 11");

    let mut all_ids: Vec<u32> = result.main_squad.iter().map(|p| p.id).collect();
    all_ids.extend(result.substitutes.iter().map(|p| p.id));
    let unique = {
        let mut s = all_ids.clone();
        s.sort_unstable();
        s.dedup();
        s.len()
    };
    assert_eq!(all_ids.len(), unique, "no player may appear twice");

    let gk_count = result
        .main_squad
        .iter()
        .filter(|p| p.tactical_position.current_position == PlayerPositionType::Goalkeeper)
        .count();
    assert_eq!(gk_count, 1, "exactly one starting goalkeeper");
}

// ========== Future-aware squad management ==========
//
// Fixtures for the future-aware pathway layer. Grouped into namespace
// structs (a coach factory, a development-player factory, and a single-slot
// contest builder) so the tests read as squad-management scenarios rather
// than a wall of loose helpers.

/// Coach factory: turns staff attribute dials into a `Staff` so a test can
/// pin exactly the youth-development / judgement traits it cares about.
struct TestCoach;

impl TestCoach {
    #[allow(clippy::too_many_arguments)]
    fn build(
        working_with_youngsters: u8,
        judging_potential: u8,
        judging_ability: u8,
        adaptability: u8,
        man_management: u8,
        motivating: u8,
        determination: u8,
        discipline: u8,
    ) -> Staff {
        let mut staff = StaffStub::build();
        let coaching = &mut staff.staff_attributes.coaching;
        coaching.working_with_youngsters = working_with_youngsters;
        // Give a credible fitness/mental read so match-readiness noise stays
        // small and the scenarios are stable.
        coaching.fitness = 16;
        coaching.mental = 16;
        coaching.tactical = 12;
        let knowledge = &mut staff.staff_attributes.knowledge;
        knowledge.judging_player_potential = judging_potential;
        knowledge.judging_player_ability = judging_ability;
        knowledge.tactical_knowledge = 12;
        let mental = &mut staff.staff_attributes.mental;
        mental.adaptability = adaptability;
        mental.man_management = man_management;
        mental.motivating = motivating;
        mental.determination = determination;
        mental.discipline = discipline;
        staff
    }

    /// Strong with youngsters: reads potential well, adaptable, man-manages,
    /// low conservatism.
    fn good_youth() -> Staff {
        Self::build(18, 17, 15, 16, 16, 15, 8, 6)
    }
}

/// Development-player factory: a fit player at a chosen slot with explicit
/// current/potential ability and a controlled training/readiness profile, so
/// credibility maths is deterministic.
struct DevPlayer;

impl DevPlayer {
    /// Flatten every outfield skill to `value` so perceived quality is
    /// deterministic. The generator scatters skills regardless of the
    /// position level, so quality contrasts have to be set explicitly here
    /// rather than inferred from the `level` argument.
    fn with_skill(mut player: Player, value: f32) -> Player {
        TestDisplay::at_level(&mut player, Utc::now().date_naive(), (value * 10.0) as u8);
        let technical = &mut player.skills.technical;
        technical.corners = value;
        technical.crossing = value;
        technical.dribbling = value;
        technical.finishing = value;
        technical.first_touch = value;
        technical.free_kicks = value;
        technical.heading = value;
        technical.long_shots = value;
        technical.long_throws = value;
        technical.marking = value;
        technical.passing = value;
        technical.penalty_taking = value;
        technical.tackling = value;
        technical.technique = value;
        let mental = &mut player.skills.mental;
        mental.aggression = value;
        mental.anticipation = value;
        mental.bravery = value;
        mental.composure = value;
        mental.concentration = value;
        mental.decisions = value;
        mental.determination = value;
        mental.flair = value;
        mental.leadership = value;
        mental.off_the_ball = value;
        mental.positioning = value;
        mental.teamwork = value;
        mental.vision = value;
        mental.work_rate = value;
        let physical = &mut player.skills.physical;
        physical.acceleration = value;
        physical.agility = value;
        physical.balance = value;
        physical.jumping = value;
        physical.natural_fitness = value;
        physical.pace = value;
        physical.stamina = value;
        physical.strength = value;
        player
    }
}

// ========== Backup-goalkeeper coverage ==========
//
// Every matchday bench should name a substitute keeper whenever one is
// available anywhere — on the team, in the reserve pool the matchday builder
// supplies (which may itself have borrowed a youth keeper), or, on a full
// bench, by displacing the most expendable outfield substitute. These tests
// drive the selector side of that guarantee through the public API and through
// `ensure_backup_goalkeeper` directly; the matchday-pool side (borrowing a
// youth keeper into the reserve list) is covered in `league::simulation::matchday`.

/// Ten established senior outfielders, one at each T442 outfield slot, plus
/// `extra_bench` rotation-grade midfield options so a realistic bench forms.
/// Keepers are supplied by each test. Outfield ids start at 300, extras at 400.
fn gk_outfield(extra_bench: usize) -> Vec<Player> {
    let slots = [
        PlayerPositionType::DefenderLeft,
        PlayerPositionType::DefenderCenterLeft,
        PlayerPositionType::DefenderCenterRight,
        PlayerPositionType::DefenderRight,
        PlayerPositionType::MidfielderLeft,
        PlayerPositionType::MidfielderCenterLeft,
        PlayerPositionType::MidfielderCenterRight,
        PlayerPositionType::MidfielderRight,
        PlayerPositionType::ForwardLeft,
        PlayerPositionType::ForwardRight,
    ];
    let mut players = Vec::new();
    for (id, &pos) in (300u32..).zip(slots.iter()) {
        players.push(make_cup_player(
            id,
            pos,
            15,
            PlayerSquadStatus::FirstTeamRegular,
            26,
            5,
            12,
            100.0,
        ));
    }
    for extra_id in (400u32..).take(extra_bench) {
        players.push(make_cup_player(
            extra_id,
            PlayerPositionType::MidfielderCenter,
            13,
            PlayerSquadStatus::FirstTeamSquadRotation,
            24,
            8,
            5,
            60.0,
        ));
    }
    players
}

fn league_ctx(importance: f32) -> SelectionContext {
    SelectionContext {
        match_importance: importance,
        ..SelectionContext::default()
    }
}

fn benched_as_goalkeeper(result: &PlayerSelectionResult, id: u32) -> bool {
    result.substitutes.iter().any(|p| {
        p.id == id && p.tactical_position.current_position == PlayerPositionType::Goalkeeper
    })
}

fn bench_goalkeeper_count(result: &PlayerSelectionResult) -> usize {
    result
        .substitutes
        .iter()
        .filter(|p| p.tactical_position.current_position == PlayerPositionType::Goalkeeper)
        .count()
}

#[test]
fn bench_includes_same_team_backup_goalkeeper_when_available() {
    let staff = generate_test_staff();
    let mut players = gk_outfield(6);
    let mut first_choice = make_cup_player(
        1,
        PlayerPositionType::Goalkeeper,
        16,
        PlayerSquadStatus::KeyPlayer,
        27,
        3,
        25,
        0.0,
    );
    FixtureSkills::stamp(&mut first_choice, 16.0);
    let mut backup = make_cup_player(
        2,
        PlayerPositionType::Goalkeeper,
        15,
        PlayerSquadStatus::MainBackupPlayer,
        24,
        10,
        4,
        0.0,
    );
    FixtureSkills::stamp(&mut backup, 15.0);
    players.push(first_choice);
    players.push(backup);
    let team = cup_team(players);

    let result = SquadSelector::select_with_context(&team, &staff, &[], &league_ctx(0.7));

    assert_eq!(
        starting_goalkeeper_id(&result),
        Some(1),
        "the #1 keeper starts"
    );
    assert!(
        benched_as_goalkeeper(&result, 2),
        "the second keeper is named on the bench"
    );
}

#[test]
fn bench_borrows_u21_goalkeeper_when_first_team_has_only_one_gk() {
    // The first team carries a single keeper; the matchday builder offers a
    // U21 keeper through the reserve pool. The selector must bench it.
    let staff = generate_test_staff();
    let mut players = gk_outfield(6);
    players.push(make_cup_player(
        1,
        PlayerPositionType::Goalkeeper,
        16,
        PlayerSquadStatus::KeyPlayer,
        27,
        3,
        25,
        0.0,
    ));
    let team = cup_team(players);
    let u21_keeper = make_cup_player(
        50,
        PlayerPositionType::Goalkeeper,
        12,
        PlayerSquadStatus::HotProspectForTheFuture,
        20,
        14,
        0,
        0.0,
    );
    let reserves: Vec<&Player> = vec![&u21_keeper];

    let result = SquadSelector::select_with_context(&team, &staff, &reserves, &league_ctx(0.7));

    assert_eq!(
        starting_goalkeeper_id(&result),
        Some(1),
        "the senior keeper still starts ahead of the youngster"
    );
    assert!(
        benched_as_goalkeeper(&result, 50),
        "the borrowed U21 keeper is benched as the backup"
    );
}

#[test]
fn bench_borrows_u19_goalkeeper_when_no_senior_reserve_gk_available() {
    let staff = generate_test_staff();
    let mut players = gk_outfield(6);
    players.push(make_cup_player(
        1,
        PlayerPositionType::Goalkeeper,
        16,
        PlayerSquadStatus::KeyPlayer,
        27,
        3,
        25,
        0.0,
    ));
    let team = cup_team(players);
    let u19_keeper = make_cup_player(
        60,
        PlayerPositionType::Goalkeeper,
        10,
        PlayerSquadStatus::DecentYoungster,
        18,
        21,
        0,
        0.0,
    );
    let reserves: Vec<&Player> = vec![&u19_keeper];

    let result = SquadSelector::select_with_context(&team, &staff, &reserves, &league_ctx(0.7));

    assert_eq!(starting_goalkeeper_id(&result), Some(1));
    assert!(
        benched_as_goalkeeper(&result, 60),
        "the borrowed U19 keeper is benched when no senior reserve keeper exists"
    );
}

#[test]
fn bench_does_not_borrow_injured_or_banned_youth_goalkeeper() {
    let staff = generate_test_staff();
    let mut players = gk_outfield(6);
    players.push(make_cup_player(
        1,
        PlayerPositionType::Goalkeeper,
        16,
        PlayerSquadStatus::KeyPlayer,
        27,
        3,
        25,
        0.0,
    ));
    let team = cup_team(players);
    let mut injured = make_cup_player(
        70,
        PlayerPositionType::Goalkeeper,
        12,
        PlayerSquadStatus::HotProspectForTheFuture,
        19,
        14,
        0,
        0.0,
    );
    injured.player_attributes.is_injured = true;
    let mut banned = make_cup_player(
        71,
        PlayerPositionType::Goalkeeper,
        12,
        PlayerSquadStatus::HotProspectForTheFuture,
        19,
        14,
        0,
        0.0,
    );
    banned.player_attributes.is_banned = true;
    let reserves: Vec<&Player> = vec![&injured, &banned];

    let result = SquadSelector::select_with_context(&team, &staff, &reserves, &league_ctx(0.7));

    assert_eq!(starting_goalkeeper_id(&result), Some(1));
    assert_eq!(
        bench_goalkeeper_count(&result),
        0,
        "an injured or banned youth keeper must not be benched"
    );
    let all_ids: Vec<u32> = result
        .main_squad
        .iter()
        .chain(result.substitutes.iter())
        .map(|p| p.id)
        .collect();
    assert!(
        !all_ids.contains(&70) && !all_ids.contains(&71),
        "unavailable keepers are not selected anywhere"
    );
}

#[test]
fn bench_backup_gk_does_not_duplicate_starting_gk() {
    let staff = generate_test_staff();
    let mut players = gk_outfield(6);
    players.push(make_cup_player(
        1,
        PlayerPositionType::Goalkeeper,
        16,
        PlayerSquadStatus::KeyPlayer,
        27,
        3,
        25,
        0.0,
    ));
    players.push(make_cup_player(
        2,
        PlayerPositionType::Goalkeeper,
        15,
        PlayerSquadStatus::MainBackupPlayer,
        24,
        10,
        4,
        0.0,
    ));
    let team = cup_team(players);

    let result = SquadSelector::select_with_context(&team, &staff, &[], &league_ctx(0.7));

    let starter = starting_goalkeeper_id(&result).expect("a keeper starts");
    assert!(
        !result.substitutes.iter().any(|p| p.id == starter),
        "the starting keeper must not also appear on the bench"
    );
    assert_eq!(
        bench_goalkeeper_count(&result),
        1,
        "exactly one backup keeper is benched"
    );
}

/// Build a competitive scoring context for the unit-level keeper-guarantee
/// tests — a normal league fixture, no cup bias.
fn gk_unit_ctx<'a>(
    staff: &'a Staff,
    tactics: &'a Tactics,
    engine: &'a ScoringEngine,
) -> super::competitive::SelectionScoringContext<'a> {
    super::competitive::SelectionScoringContext {
        staff,
        tactics,
        engine,
        date: Utc::now().date_naive(),
        is_friendly: false,
        match_importance: 0.7,
        stakes: 0.7,
        room: 0.3,
        bench_size: BENCH,
        coach: None,
        competition: super::SelectionCompetition::League,
        game_model: None,
        succession_heirs: &[],
        keeper_brief: None,
    }
}

/// A first-team engine for the unit-level tests that exercise the manager's
/// pin. `from_staff` is deliberately a non-first-team engine, so a pin test
/// has to build the engine the selector builds for a first-team fixture.
fn first_team_engine(staff: &Staff) -> ScoringEngine {
    let team = cup_team(Vec::new());
    let ctx = league_ctx(0.7);
    ScoringEngine::for_fixture(staff, &team, &ctx)
}

#[test]
fn full_bench_replaces_lowest_outfield_sub_with_backup_gk() {
    let staff = generate_test_staff();
    let tactics = Tactics::new(MatchTacticType::T442);
    let engine = ScoringEngine::from_staff(&staff);
    let scx = gk_unit_ctx(&staff, &tactics, &engine);

    // A full bench of seven outfielders, no keeper, with a keeper available in
    // the remaining pool.
    let outfield: Vec<Player> = (0..BENCH as u32)
        .map(|i| {
            make_cup_player(
                100 + i,
                PlayerPositionType::MidfielderCenter,
                13,
                PlayerSquadStatus::FirstTeamSquadRotation,
                24,
                6,
                6,
                70.0,
            )
        })
        .collect();
    let keeper = make_cup_player(
        9,
        PlayerPositionType::Goalkeeper,
        14,
        PlayerSquadStatus::MainBackupPlayer,
        23,
        12,
        0,
        0.0,
    );
    let mut remaining: Vec<&Player> = outfield.iter().collect();
    remaining.push(&keeper);

    let mut subs: Vec<MatchPlayer> = outfield
        .iter()
        .map(|p| MatchPlayer::from_player(1, p, PlayerPositionType::MidfielderCenter, false, None))
        .collect();
    let mut used_ids: Vec<u32> = subs.iter().map(|s| s.id).collect();
    assert_eq!(subs.len(), BENCH);

    scx.ensure_backup_goalkeeper(1, &mut subs, &mut used_ids, &remaining);

    assert_eq!(subs.len(), BENCH, "bench size stays at the cap");
    assert!(
        subs.iter()
            .any(|s| s.id == 9
                && s.tactical_position.current_position == PlayerPositionType::Goalkeeper),
        "the keeper replaced an outfield substitute on the full bench"
    );
    let outfield_left = subs.iter().filter(|s| s.id >= 100).count();
    assert_eq!(
        outfield_left,
        BENCH - 1,
        "exactly one outfield sub was dropped for the keeper"
    );
}

#[test]
fn force_selected_outfield_sub_is_not_dropped_for_backup_gk() {
    let staff = generate_test_staff();
    let tactics = Tactics::new(MatchTacticType::T442);
    let engine = first_team_engine(&staff);
    let scx = gk_unit_ctx(&staff, &tactics, &engine);

    let mut outfield: Vec<Player> = (0..BENCH as u32)
        .map(|i| {
            make_cup_player(
                100 + i,
                PlayerPositionType::MidfielderCenter,
                13,
                PlayerSquadStatus::FirstTeamSquadRotation,
                24,
                6,
                6,
                70.0,
            )
        })
        .collect();
    // Pin every outfield sub except the last to the matchday squad — the lone
    // non-pinned sub (id 106) is the only one the keeper may displace.
    let last = 100 + BENCH as u32 - 1;
    for p in outfield.iter_mut() {
        if p.id != last {
            p.is_force_match_selection = true;
        }
    }
    let keeper = make_cup_player(
        9,
        PlayerPositionType::Goalkeeper,
        14,
        PlayerSquadStatus::MainBackupPlayer,
        23,
        12,
        0,
        0.0,
    );
    let mut remaining: Vec<&Player> = outfield.iter().collect();
    remaining.push(&keeper);

    let mut subs: Vec<MatchPlayer> = outfield
        .iter()
        .map(|p| MatchPlayer::from_player(1, p, PlayerPositionType::MidfielderCenter, false, None))
        .collect();
    let mut used_ids: Vec<u32> = subs.iter().map(|s| s.id).collect();

    scx.ensure_backup_goalkeeper(1, &mut subs, &mut used_ids, &remaining);

    assert!(
        subs.iter()
            .any(|s| s.id == 9
                && s.tactical_position.current_position == PlayerPositionType::Goalkeeper),
        "the keeper is benched on the full bench"
    );
    for id in 100..last {
        assert!(
            subs.iter().any(|s| s.id == id),
            "force-selected sub {id} must not be dropped for the keeper"
        );
    }
    assert!(
        !subs.iter().any(|s| s.id == last),
        "the only non-pinned outfield sub is the one displaced"
    );
}

#[test]
fn no_backup_gk_available_keeps_existing_emergency_behavior() {
    let staff = generate_test_staff();
    let mut players = gk_outfield(8);
    players.push(make_cup_player(
        1,
        PlayerPositionType::Goalkeeper,
        16,
        PlayerSquadStatus::KeyPlayer,
        27,
        3,
        25,
        0.0,
    ));
    let team = cup_team(players);

    let result = SquadSelector::select_with_context(&team, &staff, &[], &league_ctx(0.7));

    assert_eq!(starting_goalkeeper_id(&result), Some(1));
    assert_eq!(
        result.substitutes.len(),
        BENCH,
        "the bench still fills with outfielders"
    );
    assert_eq!(
        bench_goalkeeper_count(&result),
        0,
        "no keeper is invented when none is available"
    );
}

// ========== Keeper-availability fallback (competitive) ==========

#[test]
fn keeper_fallback_skips_injured_and_int_duty_keepers() {
    // Every roster keeper is unavailable (one injured, one on international
    // duty). The fallback must NOT press them back in — an outfielder takes the
    // emergency keeper slot instead, and neither unavailable keeper appears.
    let staff = generate_test_staff();
    let date = Utc::now().date_naive();
    let mut players = gk_outfield(3);
    let mut injured = make_cup_player(
        1,
        PlayerPositionType::Goalkeeper,
        16,
        PlayerSquadStatus::KeyPlayer,
        27,
        3,
        25,
        0.0,
    );
    injured.player_attributes.is_injured = true;
    let mut on_duty = make_cup_player(
        2,
        PlayerPositionType::Goalkeeper,
        16,
        PlayerSquadStatus::FirstTeamRegular,
        26,
        3,
        20,
        0.0,
    );
    on_duty.statuses.add(date, PlayerStatusType::Int);
    players.push(injured);
    players.push(on_duty);
    let team = cup_team(players);

    let result = SquadSelector::select_with_context(&team, &staff, &[], &league_ctx(0.7));

    assert_eq!(result.main_squad.len(), 11);
    let all_ids: Vec<u32> = result
        .main_squad
        .iter()
        .chain(result.substitutes.iter())
        .map(|p| p.id)
        .collect();
    assert!(
        !all_ids.contains(&1),
        "an injured keeper must not be re-added by the fallback"
    );
    assert!(
        !all_ids.contains(&2),
        "an international-duty keeper must not be re-added by the fallback"
    );
    let gk = starting_goalkeeper_id(&result).expect("the XI still fields a keeper");
    assert!(
        gk >= 300,
        "with no available keeper an outfielder takes the gloves, got id {gk}"
    );
}

#[test]
fn keeper_fallback_admits_low_condition_keeper_over_outfielder() {
    // The only keeper is below the hard condition floor (12%). A real keeper —
    // even a tired one — still belongs in goal over an outfielder, so the
    // fallback re-admits him.
    let staff = generate_test_staff();
    let mut players = gk_outfield(3);
    let mut tired = make_cup_player(
        1,
        PlayerPositionType::Goalkeeper,
        16,
        PlayerSquadStatus::KeyPlayer,
        27,
        3,
        25,
        0.0,
    );
    tired.player_attributes.condition = 1200; // 12% — below HARD_CONDITION_FLOOR
    players.push(tired);
    let team = cup_team(players);

    let result = SquadSelector::select_with_context(&team, &staff, &[], &league_ctx(0.7));

    assert_eq!(
        starting_goalkeeper_id(&result),
        Some(1),
        "a low-condition real keeper starts over an outfielder"
    );
}

// ========== Rotation goalkeeper selection ==========

#[test]
fn rotation_starts_low_condition_keeper_over_outfielder() {
    // Rotation match, single keeper at 17% — below the rotation preferred
    // condition (20) but at the hard floor (15). A real keeper still starts
    // ahead of an emergency outfielder.
    let staff = generate_test_staff();
    let mut players = gk_outfield(4);
    let mut keeper = make_cup_player(
        1,
        PlayerPositionType::Goalkeeper,
        15,
        PlayerSquadStatus::FirstTeamRegular,
        24,
        5,
        5,
        0.0,
    );
    keeper.player_attributes.condition = 1700; // 17%
    players.push(keeper);
    let team = cup_team(players);

    let result = SquadSelector::select_for_rotation(&team, &staff);

    assert_eq!(
        starting_goalkeeper_id(&result),
        Some(1),
        "a 17% real keeper starts over an outfielder in rotation"
    );
}

#[test]
fn rotation_skips_unavailable_keepers_for_real_keeper() {
    // Injured / international-duty / banned keepers are never handed a rotation
    // start; the one available keeper plays.
    let staff = generate_test_staff();
    let date = Utc::now().date_naive();
    let mut players = gk_outfield(4);
    let mut injured = make_cup_player(
        1,
        PlayerPositionType::Goalkeeper,
        16,
        PlayerSquadStatus::KeyPlayer,
        27,
        3,
        25,
        0.0,
    );
    injured.player_attributes.is_injured = true;
    let mut on_duty = make_cup_player(
        2,
        PlayerPositionType::Goalkeeper,
        16,
        PlayerSquadStatus::FirstTeamRegular,
        26,
        3,
        20,
        0.0,
    );
    on_duty.statuses.add(date, PlayerStatusType::Int);
    let mut banned = make_cup_player(
        3,
        PlayerPositionType::Goalkeeper,
        16,
        PlayerSquadStatus::FirstTeamRegular,
        26,
        3,
        20,
        0.0,
    );
    banned.player_attributes.is_banned = true;
    let valid = make_cup_player(
        4,
        PlayerPositionType::Goalkeeper,
        15,
        PlayerSquadStatus::FirstTeamRegular,
        24,
        5,
        10,
        0.0,
    );
    players.push(injured);
    players.push(on_duty);
    players.push(banned);
    players.push(valid);
    let team = cup_team(players);

    let result =
        SquadSelector::select_for_rotation_with_context(&team, &staff, &[], &league_ctx(0.7));

    assert_eq!(
        starting_goalkeeper_id(&result),
        Some(4),
        "rotation fields the only available keeper, not an unavailable one or an outfielder"
    );
    let all_ids: Vec<u32> = result
        .main_squad
        .iter()
        .chain(result.substitutes.iter())
        .map(|p| p.id)
        .collect();
    assert!(!all_ids.contains(&1), "injured keeper not selected");
    assert!(
        !all_ids.contains(&2),
        "international-duty keeper not selected"
    );
}

// ========== Bench role coverage ==========

#[test]
fn bench_role_prefers_fit_specialist_over_high_quality_misfit() {
    let staff = generate_test_staff();
    let tactics = Tactics::new(MatchTacticType::T442);
    let engine = ScoringEngine::from_staff(&staff);
    let scx = gk_unit_ctx(&staff, &tactics, &engine);

    // A high-CA forward wins the raw defensive-cover *score* (quality
    // dominates) but has zero defensive-cover fit; a lower-CA centre-back fits.
    // With a surplus of options the role must go to the fitting defender rather
    // than being skipped entirely.
    let forward = make_cup_player(
        1,
        PlayerPositionType::ForwardCenter,
        18,
        PlayerSquadStatus::FirstTeamRegular,
        25,
        5,
        10,
        100.0,
    );
    let defender = make_cup_player(
        2,
        PlayerPositionType::DefenderCenter,
        14,
        PlayerSquadStatus::FirstTeamRegular,
        25,
        5,
        10,
        100.0,
    );
    let mids: Vec<Player> = (0..6)
        .map(|i| {
            make_cup_player(
                10 + i,
                PlayerPositionType::MidfielderCenter,
                13,
                PlayerSquadStatus::FirstTeamRegular,
                25,
                5,
                10,
                100.0,
            )
        })
        .collect();

    let mut pool: Vec<&Player> = vec![&forward, &defender];
    pool.extend(mids.iter());
    assert!(
        pool.len() > BENCH,
        "the test needs a surplus to exercise the fit filter"
    );

    let subs = scx.select_substitutes(1, &pool);

    assert!(
        subs.iter().any(|s| s.id == 2),
        "the fitting centre-back must be selected for defensive cover, not skipped for the high-CA misfit"
    );
}

// ========== Prospect bench role uses the simulation date ==========

// ========== Post-assignment cohesion swap ==========

/// One outfielder at every T442 slot (ids 1..=11, GK is id 1), all identical
/// `level`, so the only contest the DP can't settle on merit is at DCR — where
/// the test adds an equally-rated alternative with real back-line rapport.
fn cohesion_t442_starters() -> Vec<Player> {
    let slots = [
        (1u32, PlayerPositionType::Goalkeeper),
        (2, PlayerPositionType::DefenderLeft),
        (3, PlayerPositionType::DefenderCenterLeft),
        (4, PlayerPositionType::DefenderCenterRight),
        (5, PlayerPositionType::DefenderRight),
        (6, PlayerPositionType::MidfielderLeft),
        (7, PlayerPositionType::MidfielderCenterLeft),
        (8, PlayerPositionType::MidfielderCenterRight),
        (9, PlayerPositionType::MidfielderRight),
        (10, PlayerPositionType::ForwardLeft),
        (11, PlayerPositionType::ForwardRight),
    ];
    slots
        .iter()
        .map(|(id, pos)| {
            make_cup_player(
                *id,
                *pos,
                15,
                PlayerSquadStatus::FirstTeamRegular,
                27,
                5,
                15,
                100.0,
            )
        })
        .collect()
}

fn dcr_starter_id(xi: &[MatchPlayer]) -> Option<u32> {
    xi.iter()
        .find(|mp| mp.tactical_position.current_position == PlayerPositionType::DefenderCenterRight)
        .map(|mp| mp.id)
}

#[test]
fn cohesion_swap_prefers_close_candidate_with_better_unit_rapport() {
    let staff = generate_test_staff();
    let tactics = Tactics::new(MatchTacticType::T442);
    let engine = ScoringEngine::from_staff(&staff);
    let scx = gk_unit_ctx(&staff, &tactics, &engine);
    let date = Utc::now().date_naive();

    let starters = cohesion_t442_starters();
    // The challenger is an exact clone of the DCR incumbent (id 4) — identical
    // base slot score, so the swap turns purely on cohesion — but he has built
    // real rapport with the rest of the back line and the keeper.
    let mut challenger = starters[3].clone();
    challenger.id = 12;
    for mate in [1u32, 2, 3, 5] {
        challenger.relations.update(mate, 100.0, date);
    }

    let mut available: Vec<&Player> = starters.iter().collect();
    available.push(&challenger);

    let xi = scx.select_starting_eleven(1, &available);

    assert_eq!(
        dcr_starter_id(&xi),
        Some(12),
        "the equally-rated candidate with better back-line cohesion should take the DCR slot"
    );
    assert!(
        !xi.iter().any(|mp| mp.id == 4),
        "the rapport-less incumbent is the one dropped"
    );
}

#[test]
fn cohesion_swap_never_drops_force_selected_starter() {
    let staff = generate_test_staff();
    let tactics = Tactics::new(MatchTacticType::T442);
    let engine = first_team_engine(&staff);
    let scx = gk_unit_ctx(&staff, &tactics, &engine);
    let date = Utc::now().date_naive();

    let mut starters = cohesion_t442_starters();
    // Pin the DCR incumbent (id 4) to the XI.
    starters[3].is_force_match_selection = true;

    // The challenger has the better unit rapport and would otherwise be swapped
    // in, but the incumbent is manager-pinned and must stay.
    let mut challenger = starters[3].clone();
    challenger.id = 12;
    challenger.is_force_match_selection = false;
    for mate in [1u32, 2, 3, 5] {
        challenger.relations.update(mate, 100.0, date);
    }

    let mut available: Vec<&Player> = starters.iter().collect();
    available.push(&challenger);

    let xi = scx.select_starting_eleven(1, &available);

    assert_eq!(
        dcr_starter_id(&xi),
        Some(4),
        "a force-selected starter is never swapped out by the cohesion pass"
    );
    assert!(
        !xi.iter().any(|mp| mp.id == 12),
        "the cohesion candidate does not displace the pinned incumbent"
    );
}

// ========== MatchSelectionGameModel + new layered terms ==========

mod game_model_tests {
    use super::super::balance::{LineupBalanceReading, LineupBalanceScorer, LineupBalanceWeights};
    use super::super::bench_scenarios::{BenchScenario, BenchScenarioPlan, BenchScenarioScorer};
    use super::super::model::{
        EligibilityDecision, EligibilityEvaluator, FixtureEligibility, MatchSelectionGameModel,
        MatchTypeClassifier, MatchTypeSignal, OpponentSelectionProfile, TacticalObjective,
    };
    use super::super::role_duty::{
        OpponentMatchupScorer, RoleDutyFitScorer, RoleProfileResolver, SelectionRoleProfile,
        TacticalDuty,
    };
    use super::super::{SelectionCompetition, SelectionContext};
    use super::*;
    use chrono::NaiveDate;

    fn date() -> NaiveDate {
        Utc::now().date_naive()
    }

    fn slow_cb(id: u32) -> Player {
        let mut p = make_test_player(id, &[(PlayerPositionType::DefenderCenter, 18)], 150, date());
        p.skills.physical.pace = 6.0;
        p.skills.physical.acceleration = 6.0;
        p.skills.mental.positioning = 17.0;
        p.skills.technical.tackling = 17.0;
        p.skills.technical.marking = 17.0;
        p
    }

    fn fast_cb(id: u32) -> Player {
        let mut p = make_test_player(id, &[(PlayerPositionType::DefenderCenter, 16)], 130, date());
        p.skills.physical.pace = 18.0;
        p.skills.physical.acceleration = 17.0;
        p.skills.mental.positioning = 14.0;
        p.skills.technical.tackling = 14.0;
        p.skills.technical.marking = 14.0;
        p
    }

    #[test]
    fn opponent_matchup_rewards_pace_against_fast_front_line() {
        let slow = slow_cb(1);
        let mut fast = fast_cb(2);
        let slot = PlayerPositionType::DefenderCenter;
        let mut line = PlayerMatchEndStats::neutral(slot.position_group(), 90, 7.0);
        line.pressures = 15;
        line.successful_pressures = 12;
        TestDisplay::record_line(&mut fast, date(), slot, &line);
        let mut opponent = OpponentSelectionProfile::neutral();
        opponent.pace_threat = 0.95;

        let slow_bonus =
            OpponentMatchupScorer::score(&slow, PlayerPositionType::DefenderCenter, &opponent);
        let fast_bonus =
            OpponentMatchupScorer::score(&fast, PlayerPositionType::DefenderCenter, &opponent);

        assert!(
            fast_bonus > slow_bonus,
            "fast CB must outscore slow CB against high pace threat: fast={} slow={}",
            fast_bonus,
            slow_bonus
        );
    }

    #[test]
    fn role_profile_resolver_picks_stopper_for_defend_duty() {
        let role =
            RoleProfileResolver::resolve(PlayerPositionType::DefenderCenter, TacticalDuty::Defend);
        assert_eq!(role, SelectionRoleProfile::StopperCentreBack);
    }

    #[test]
    fn role_profile_resolver_picks_ball_playing_for_attack_duty() {
        let role =
            RoleProfileResolver::resolve(PlayerPositionType::DefenderCenter, TacticalDuty::Attack);
        assert_eq!(role, SelectionRoleProfile::BallPlayingCentreBack);
    }

    #[test]
    fn role_duty_fit_separates_playmaker_from_destroyer() {
        let mut playmaker = make_test_player(
            10,
            &[(PlayerPositionType::MidfielderCenter, 18)],
            150,
            date(),
        );
        playmaker.skills.mental.vision = 18.0;
        playmaker.skills.technical.passing = 18.0;
        playmaker.skills.technical.technique = 17.0;
        playmaker.skills.mental.composure = 17.0;

        let mut destroyer = make_test_player(
            11,
            &[(PlayerPositionType::MidfielderCenter, 18)],
            150,
            date(),
        );
        destroyer.skills.technical.tackling = 18.0;
        destroyer.skills.mental.aggression = 18.0;
        destroyer.skills.mental.bravery = 17.0;

        let playmaker_fit = RoleDutyFitScorer::score(
            &playmaker,
            PlayerPositionType::MidfielderCenter,
            TacticalDuty::Attack,
        );
        let destroyer_fit = RoleDutyFitScorer::score(
            &destroyer,
            PlayerPositionType::MidfielderCenter,
            TacticalDuty::Defend,
        );

        assert!(
            playmaker_fit > 0.45,
            "playmaker fits playmaker duty: {}",
            playmaker_fit
        );
        assert!(
            destroyer_fit > 0.45,
            "destroyer fits destroyer duty: {}",
            destroyer_fit
        );
    }

    /// A striker who played `apps` times in "the-cup" for another club
    /// earlier in the campaign he is now in.
    fn player_with_cup_record(apps: u16) -> Player {
        use crate::league::Season;
        use crate::{PlayerStatCompetitionKind, PlayerStatLedgerEntry, PlayerStatistics};
        let mut player = make_test_player(99, &[(PlayerPositionType::Striker, 16)], 130, date());
        player
            .statistics_history
            .season_ledger
            .push(PlayerStatLedgerEntry {
                seq_id: 0,
                season_start_year: Season::from_date(date()).start_year,
                team_slug: "old-club".into(),
                team_name: "Old Club".into(),
                team_reputation: 5_000,
                league_slug: "l".into(),
                league_name: "L".into(),
                competition_kind: PlayerStatCompetitionKind::DomesticCup,
                competition_slug: "the-cup".into(),
                is_loan: false,
                transfer_fee: None,
                coverage_days: None,
                spell_end: None,
                statistics: PlayerStatistics {
                    played: apps,
                    ..Default::default()
                },
            });
        player
    }

    fn fixture(cup: Option<&str>) -> FixtureEligibility {
        FixtureEligibility {
            cup_slug: cup.map(str::to_string),
            team_slug: "new-club".into(),
            ..Default::default()
        }
    }

    #[test]
    fn a_cup_tied_player_sits_that_cup_out_and_no_other_competition() {
        let player = player_with_cup_record(2);
        let evaluate = |cup: Option<&str>| {
            EligibilityEvaluator::evaluate(&player, &fixture(cup), date(), false)
        };
        assert!(matches!(
            evaluate(Some("the-cup")),
            EligibilityDecision::HardBlocked { .. }
        ));
        assert!(matches!(
            evaluate(Some("another-cup")),
            EligibilityDecision::Eligible
        ));
        assert!(matches!(evaluate(None), EligibilityDecision::Eligible));
        assert!(player.cup_tied_in("the-cup", "new-club", date()));
        assert!(
            !player.cup_tied_in("the-cup", "old-club", date()),
            "the club he played for is not another club"
        );
    }

    #[test]
    fn a_player_with_no_loan_and_no_cup_record_answers_no() {
        let unused = player_with_cup_record(0);
        assert!(
            !unused.cup_tied_in("the-cup", "new-club", date()),
            "named and never used"
        );
        let player = make_test_player(98, &[(PlayerPositionType::Striker, 16)], 130, date());
        assert!(!player.cup_tied_in("the-cup", "new-club", date()));
        assert!(!player.barred_against(77));
        assert!(!player.move_is_agreed());
    }

    #[test]
    fn a_loanee_is_barred_against_his_parent_club_only() {
        use crate::PlayerClubContract;
        let mut player = make_test_player(97, &[(PlayerPositionType::Striker, 16)], 130, date());
        player.contract_loan = Some(PlayerClubContract::new_loan(
            1000,
            date() + chrono::Duration::days(200),
            77,
            770,
            1,
        ));
        assert!(player.barred_against(77));
        assert!(!player.barred_against(78));
        let against = |club: u32| {
            EligibilityEvaluator::evaluate(
                &player,
                &FixtureEligibility {
                    opponent_club_id: Some(club),
                    ..Default::default()
                },
                date(),
                false,
            )
        };
        assert!(matches!(
            against(77),
            EligibilityDecision::HardBlocked { .. }
        ));
        assert!(matches!(against(78), EligibilityDecision::Eligible));
    }

    #[test]
    fn an_agreed_move_is_withheld_and_a_suspension_follows_its_family() {
        use crate::club::player::events::discipline::CompetitionFamily;
        let mut leaving = make_test_player(96, &[(PlayerPositionType::Striker, 16)], 130, date());
        leaving.statuses.add(date(), PlayerStatusType::Bid);
        assert!(leaving.move_is_agreed());
        assert!(matches!(
            EligibilityEvaluator::evaluate(&leaving, &FixtureEligibility::default(), date(), true),
            EligibilityDecision::Withheld { .. }
        ));

        let mut sent_off = make_test_player(95, &[(PlayerPositionType::Striker, 16)], 130, date());
        sent_off.on_match_disciplinary_result(0, 1, 5, CompetitionFamily::Continental);
        let in_family = |family: CompetitionFamily, friendly: bool| {
            EligibilityEvaluator::evaluate(
                &sent_off,
                &FixtureEligibility {
                    family,
                    ..Default::default()
                },
                date(),
                friendly,
            )
        };
        assert!(matches!(
            in_family(CompetitionFamily::Domestic, false),
            EligibilityDecision::Eligible
        ));
        assert!(matches!(
            in_family(CompetitionFamily::Continental, false),
            EligibilityDecision::HardBlocked { .. }
        ));
        assert!(matches!(
            in_family(CompetitionFamily::Continental, true),
            EligibilityDecision::Eligible
        ));
    }

    #[test]
    fn match_type_classifier_maps_friendly() {
        let ctx = SelectionContext {
            is_friendly: true,
            ..SelectionContext::default()
        };
        assert_eq!(
            MatchTypeClassifier::classify(&ctx),
            MatchTypeSignal::Friendly
        );
    }

    #[test]
    fn match_type_classifier_maps_cup_final() {
        let ctx = SelectionContext {
            competition: SelectionCompetition::DomesticCup {
                round: 5,
                total_rounds: 5,
                own_reputation: 100,
                opponent_reputation: 100,
            },
            match_importance: 1.0,
            ..SelectionContext::default()
        };
        assert_eq!(
            MatchTypeClassifier::classify(&ctx),
            MatchTypeSignal::CupFinal
        );
    }

    #[test]
    fn bench_scenario_plan_for_cup_final_includes_shootout() {
        let plan =
            BenchScenarioPlan::build(MatchTypeSignal::CupFinal, TacticalObjective::WinNowBalanced);
        let has_shootout = plan
            .weights
            .iter()
            .any(|(s, w)| matches!(s, BenchScenario::PenaltyShootout) && *w >= 0.10);
        assert!(has_shootout, "knockout final must carry shootout weight");
    }

    #[test]
    fn bench_scenario_plan_for_underdog_away_protects_lead() {
        let plan = BenchScenarioPlan::build(
            MatchTypeSignal::LeagueRoutine,
            TacticalObjective::UnderdogAway,
        );
        let protect = plan
            .weights
            .iter()
            .find(|(s, _)| matches!(s, BenchScenario::ProtectLead))
            .map(|(_, w)| *w)
            .unwrap_or(0.0);
        assert!(
            protect >= 0.18,
            "underdog plan must weight ProtectLead heavily: {}",
            protect
        );
    }

    #[test]
    fn bench_scenario_coverage_rewards_aerial_target() {
        let mut p = make_test_player(40, &[(PlayerPositionType::Striker, 16)], 130, date());
        p.skills.technical.heading = 19.0;
        p.skills.physical.jumping = 18.0;
        p.skills.physical.strength = 17.0;
        let mut coach = generate_test_staff();
        coach.staff_attributes.knowledge.judging_player_ability = 20;
        let engine = ScoringEngine::from_staff(&coach);
        let slot = p.position();
        let mut line = PlayerMatchEndStats::neutral(slot.position_group(), 90, 7.0);
        assert_eq!(
            BenchScenarioScorer::coverage(
                &p,
                BenchScenario::AerialPlanB,
                &engine,
                Default::default()
            ),
            0.0
        );
        line.aerial_duels = Some(AerialDuels {
            wins: 13,
            attempts: 13,
        });
        // Sustained dominance with known opportunities.
        for i in 1..=24 {
            TestDisplay::record_line(&mut p, date() - chrono::Duration::days(i), slot, &line);
        }
        let cover = BenchScenarioScorer::coverage(
            &p,
            BenchScenario::AerialPlanB,
            &engine,
            Default::default(),
        );
        assert!(
            cover >= 0.8,
            "aerial target should cover AerialPlanB: {}",
            cover
        );
    }

    #[test]
    fn a_birthday_alone_does_not_make_a_cameo_case() {
        let young = NaiveDate::from_ymd_opt(date().year() - 18, 1, 1).unwrap();
        let mut p = make_test_player(45, &[(PlayerPositionType::Striker, 14)], 120, date());
        p.birth_date = young;
        assert_eq!(
            BenchScenarioScorer::coverage(
                &p,
                BenchScenario::YouthCameo,
                &ScoringEngine::from_staff(&generate_test_staff()),
                Default::default()
            ),
            0.0
        );
    }

    #[test]
    fn game_model_builds_neutral_defaults_from_context() {
        let staff = generate_test_staff();
        let ctx = SelectionContext::default();
        let model = MatchSelectionGameModel::build(&ctx, &staff, 22);
        // Neutral opponent profile: strength_ratio 1.0.
        assert!((model.opponent_profile.strength_ratio - 1.0).abs() < 1e-6);
        // Squad depth tracks the available pool size.
        assert!(model.squad_state.depth >= 0.0 && model.squad_state.depth <= 1.0);
        // The coach's tendencies are clamped to 0..1.
        let p = &model.coach_tendencies;
        assert!((0.0..=1.0).contains(&p.rotation_discipline));
        assert!((0.0..=1.0).contains(&p.medical_caution));
    }

    #[test]
    fn lineup_balance_score_changes_with_objective() {
        // End-to-end smoke: a real selected XI scores in-range under both
        // objectives via the public scoring path (no RNG-dependent inequality).
        let team = generate_test_team();
        let staff = generate_test_staff();
        let result = SquadSelector::select(&team, &staff);
        let player_by_id: rustc_hash::FxHashMap<u32, &Player> =
            team.players.players().iter().map(|p| (p.id, *p)).collect();
        for objective in [TacticalObjective::ProtectLead, TacticalObjective::ChaseGame] {
            let s = LineupBalanceScorer::score(
                &result.main_squad,
                &player_by_id,
                objective,
                &ScoringEngine::from_staff(&staff),
            );
            assert!(
                (0.0..=100.0).contains(&s),
                "balance score out of range: {} ({:?})",
                s,
                objective
            );
        }

        // Deterministic core of the contract: the per-objective weight tables
        // must reorder the same reading. A defence-heavy XI rates higher under
        // ProtectLead; an attack-heavy XI does the reverse.
        let defensive = LineupBalanceReading {
            defensive_security: 90.0,
            aerial_security: 85.0,
            leadership_spine: 80.0,
            pace_recovery: 70.0,
            ball_progression: 35.0,
            chance_creation: 20.0,
            pressing_capacity: 40.0,
            set_piece_quality: 35.0,
            left_right_symmetry: 60.0,
        };
        let attacking = LineupBalanceReading {
            defensive_security: 25.0,
            aerial_security: 20.0,
            leadership_spine: 35.0,
            pace_recovery: 40.0,
            ball_progression: 85.0,
            chance_creation: 90.0,
            pressing_capacity: 80.0,
            set_piece_quality: 75.0,
            left_right_symmetry: 60.0,
        };

        let protect = LineupBalanceWeights::for_objective(TacticalObjective::ProtectLead);
        let chase = LineupBalanceWeights::for_objective(TacticalObjective::ChaseGame);

        assert!(
            protect.fold(&defensive) - chase.fold(&defensive) > 5.0,
            "defensive XI should rate higher under ProtectLead: protect={} chase={}",
            protect.fold(&defensive),
            chase.fold(&defensive)
        );
        assert!(
            chase.fold(&attacking) - protect.fold(&attacking) > 5.0,
            "attacking XI should rate higher under ChaseGame: protect={} chase={}",
            protect.fold(&attacking),
            chase.fold(&attacking)
        );
    }
}

// ========== National-team constraints ==========

mod national_callup_tests {
    use crate::CallUpWindowType;
    use crate::country::{
        NationalCallupConstraints, NationalEligibilityIssue, NationalSquadStage,
        NationalTournamentRequirements,
    };

    #[test]
    fn national_constraints_block_cap_tied_player() {
        let mut c = NationalCallupConstraints::empty();
        c.cap_tied_elsewhere.push(42);
        assert_eq!(
            c.is_blocked(42),
            Some(NationalEligibilityIssue::CapTiedToAnotherCountry)
        );
    }

    #[test]
    fn national_constraints_block_refusal() {
        let mut c = NationalCallupConstraints::empty();
        c.refused_callup.push(7);
        assert_eq!(
            c.is_blocked(7),
            Some(NationalEligibilityIssue::DeclinedCallup)
        );
    }

    #[test]
    fn national_squad_stage_preliminary_then_final() {
        let preliminary =
            NationalSquadStage::target_size(CallUpWindowType::TournamentFinals, false);
        let near_deadline =
            NationalSquadStage::target_size(CallUpWindowType::TournamentFinals, true);
        assert!(preliminary > near_deadline);
        assert_eq!(near_deadline, NationalSquadStage::FINAL_TOURNAMENT);
    }

    #[test]
    fn tournament_window_requires_three_goalkeepers() {
        let req = NationalTournamentRequirements::for_window(CallUpWindowType::TournamentFinals);
        assert_eq!(req.min_goalkeepers, 3);
        assert!(req.min_left_flank >= 2 && req.min_right_flank >= 2);
    }
}

// ========== Development minutes economy (youth-league rotation) ==========

/// One development-league matchday: run the rotation selector, book each
/// starter's appearance into the friendly bucket (development leagues are
/// friendly-flagged) and advance the idle-days clock a week — the same
/// state the real weekly matchday loop leaves behind.
fn play_development_round(team: &mut Team, staff: &Staff) -> Vec<u32> {
    let ctx = SelectionContext {
        is_friendly: true,
        match_importance: 0.1,
        ..SelectionContext::default()
    };
    let result = SquadSelector::select_for_rotation_with_context(team, staff, &[], &ctx);
    let starters: Vec<u32> = result.main_squad.iter().map(|p| p.id).collect();
    for player in team.players.players.iter_mut() {
        if starters.contains(&player.id) {
            player.friendly_statistics.played += 1;
            player.player_attributes.days_since_last_match = 0;
        }
        player.player_attributes.days_since_last_match += 7;
    }
    starters
}

#[test]
fn development_league_shares_goalkeeper_starts_in_blocks() {
    // Two identical keepers in a U19 side playing a weekly development
    // league: both must get a real share of starts, handed over in
    // multi-match blocks — not a season-long monopoly (the old
    // condition-first pick) and not per-match alternation (keepers need
    // runs to build rhythm).
    let staff = generate_test_staff();
    let mut players = gk_outfield(4);
    let keeper_a = make_cup_player(
        1,
        PlayerPositionType::Goalkeeper,
        14,
        PlayerSquadStatus::FirstTeamRegular,
        18,
        30,
        0,
        0.0,
    );
    let mut keeper_b = keeper_a.clone();
    keeper_b.id = 2;
    players.push(keeper_a);
    players.push(keeper_b);
    let mut team = cup_team(players);
    team.team_type = TeamType::U19;

    let mut gloves: Vec<u32> = Vec::new();
    for _ in 0..20 {
        let starters = play_development_round(&mut team, &staff);
        let gk = starters
            .iter()
            .find(|id| **id == 1 || **id == 2)
            .copied()
            .expect("a real keeper must start every development match");
        gloves.push(gk);
    }

    let starts_a = gloves.iter().filter(|&&id| id == 1).count();
    let starts_b = gloves.iter().filter(|&&id| id == 2).count();
    assert!(
        starts_a >= 6 && starts_b >= 6,
        "both keepers must get real starts over a season: A={} B={} ({:?})",
        starts_a,
        starts_b,
        gloves
    );

    let switches = gloves.windows(2).filter(|w| w[0] != w[1]).count();
    assert!(
        switches >= 2,
        "the gloves must change hands during the season: {:?}",
        gloves
    );
    assert!(
        switches <= 9,
        "keeper rotation must come in blocks, not per-match alternation: {:?}",
        gloves
    );
}

#[test]
fn development_league_minutes_deficit_rotates_the_squad() {
    // A U19 squad with two identical players per outfield slot plus two
    // keepers, playing 16 weekly rounds. The minutes plan must hand every
    // outfielder real starts — nobody rots on 0 appearances (the old
    // rest-signal selector fielded the same XI all season) and nobody
    // monopolises a slot.
    let staff = generate_test_staff();
    let slots = [
        PlayerPositionType::DefenderLeft,
        PlayerPositionType::DefenderCenterLeft,
        PlayerPositionType::DefenderCenterRight,
        PlayerPositionType::DefenderRight,
        PlayerPositionType::MidfielderLeft,
        PlayerPositionType::MidfielderCenterLeft,
        PlayerPositionType::MidfielderCenterRight,
        PlayerPositionType::MidfielderRight,
        PlayerPositionType::ForwardLeft,
        PlayerPositionType::ForwardRight,
    ];
    let mut players = Vec::new();
    for (id, &pos) in (100u32..).zip(slots.iter()) {
        let first = make_cup_player(
            id,
            pos,
            15,
            PlayerSquadStatus::FirstTeamRegular,
            18,
            14,
            0,
            0.0,
        );
        let mut twin = first.clone();
        twin.id = id + 50;
        players.push(first);
        players.push(twin);
    }
    let keeper = make_cup_player(
        1,
        PlayerPositionType::Goalkeeper,
        14,
        PlayerSquadStatus::FirstTeamRegular,
        18,
        14,
        0,
        0.0,
    );
    let mut backup_keeper = keeper.clone();
    backup_keeper.id = 2;
    players.push(keeper);
    players.push(backup_keeper);
    let mut team = cup_team(players);
    team.team_type = TeamType::U19;

    for _ in 0..16 {
        play_development_round(&mut team, &staff);
    }

    for player in team.players.players.iter() {
        if player.positions.is_goalkeeper() {
            continue;
        }
        let starts = player.friendly_statistics.played;
        assert!(
            starts >= 3,
            "player {} rotted on {} starts of 16 — the minutes plan must reach everyone",
            player.id,
            starts
        );
        assert!(
            starts <= 13,
            "player {} started {} of 16 — no outfielder monopolises a development slot",
            player.id,
            starts
        );
    }
}

#[test]
fn high_stakes_youth_fixture_fields_strongest_goalkeeper() {
    // A must-win youth fixture (cup final semantics): the stakes slider
    // overrides the minutes plan and the club's best keeper starts, even
    // though the backup is owed starts and held the gloves last match.
    let staff = generate_test_staff();
    let mut players = gk_outfield(4);
    let mut first_choice = make_cup_player(
        1,
        PlayerPositionType::Goalkeeper,
        16,
        PlayerSquadStatus::FirstTeamRegular,
        18,
        14,
        0,
        0.0,
    );
    TestDisplay::at_level(&mut first_choice, Utc::now().date_naive(), 160);
    first_choice.friendly_statistics.played = 12;
    let mut backup = make_cup_player(
        2,
        PlayerPositionType::Goalkeeper,
        10,
        PlayerSquadStatus::FirstTeamRegular,
        17,
        7,
        0,
        0.0,
    );
    TestDisplay::at_level(&mut backup, Utc::now().date_naive(), 100);
    backup.friendly_statistics.played = 2;
    players.push(first_choice);
    players.push(backup);
    let mut team = cup_team(players);
    team.team_type = TeamType::U19;

    let ctx = SelectionContext {
        is_friendly: false,
        match_importance: 0.95,
        ..SelectionContext::default()
    };
    let result = SquadSelector::select_for_rotation_with_context(&team, &staff, &[], &ctx);

    assert_eq!(
        starting_goalkeeper_id(&result),
        Some(1),
        "a must-win fixture reverts to the strongest keeper"
    );
}

// ========== Development guests (overage match-practice visitors) ==========

/// Development-fixture context carrying one guest id — the shape the
/// matchday assembler passes when `collect_overage_development_players`
/// sweeps an idle player down from a fixture-less older squad.
fn guest_ctx(guest_id: u32) -> SelectionContext {
    SelectionContext {
        is_friendly: true,
        match_importance: 0.1,
        development_guest_ids: vec![guest_id],
        ..SelectionContext::default()
    }
}

/// Twenty own outfielders (two per T442 slot) + two own keepers, every
/// one stamped to the same observable level so quality terms stay flat
/// unless a test deliberately creates a gap. `friendly_played` books the
/// same appearance count on every outfielder — on plan, ahead, or behind
/// as the test needs.
fn guest_test_roster(outfield_played: u16, keeper_played: u16) -> Vec<Player> {
    let slots = [
        PlayerPositionType::DefenderLeft,
        PlayerPositionType::DefenderCenterLeft,
        PlayerPositionType::DefenderCenterRight,
        PlayerPositionType::DefenderRight,
        PlayerPositionType::MidfielderLeft,
        PlayerPositionType::MidfielderCenterLeft,
        PlayerPositionType::MidfielderCenterRight,
        PlayerPositionType::MidfielderRight,
        PlayerPositionType::ForwardLeft,
        PlayerPositionType::ForwardRight,
    ];
    let mut players = Vec::new();
    for (id, &pos) in (100u32..).zip(slots.iter()) {
        for twin in 0..2u32 {
            let mut p = make_cup_player(
                id + twin * 50,
                pos,
                13,
                PlayerSquadStatus::FirstTeamRegular,
                17,
                7,
                0,
                0.0,
            );
            FixtureSkills::stamp(&mut p, 13.0);
            // Pin assessed upside: the generator's random PA would feed
            // the plan's ceiling norm and jitter the target shares.
            p.player_attributes.potential_ability = p.player_attributes.current_ability;
            p.friendly_statistics.played = outfield_played;
            players.push(p);
        }
    }
    for (gk_id, idle) in [(1u32, 5u16), (2u32, 12u16)] {
        let mut gk = make_cup_player(
            gk_id,
            PlayerPositionType::Goalkeeper,
            12,
            PlayerSquadStatus::FirstTeamRegular,
            17,
            idle,
            0,
            0.0,
        );
        FixtureSkills::stamp(&mut gk, 12.0);
        gk.player_attributes.potential_ability = gk.player_attributes.current_ability;
        gk.friendly_statistics.played = keeper_played;
        players.push(gk);
    }
    players
}

fn make_guest(id: u32, position: PlayerPositionType, level: f32) -> Player {
    let mut guest = make_cup_player(
        id,
        position,
        level as u8,
        PlayerSquadStatus::NotYetSet,
        21,
        40,
        0,
        0.0,
    );
    FixtureSkills::stamp(&mut guest, level);
    guest
}

#[test]
fn development_guest_outfielder_starts_when_own_squad_is_ahead_of_plan() {
    // A full 22-man U18 roster (no shortfall borrowing possible) whose
    // outfielders are all ahead of their planned appearances, offered an
    // idle U20 visitor: the guest's fixed practice pull must put him in
    // the XI — the old shortfall-only gate silently dropped him here.
    let staff = generate_test_staff();
    let mut team = cup_team(guest_test_roster(8, 4));
    team.team_type = TeamType::U18;

    let guest = make_guest(999, PlayerPositionType::MidfielderCenterLeft, 15.0);
    let result =
        SquadSelector::select_for_rotation_with_context(&team, &staff, &[&guest], &guest_ctx(999));

    assert!(
        result.main_squad.iter().any(|p| p.id == 999),
        "an idle guest must crack the XI of a squad running ahead of its minutes plan"
    );
}

#[test]
fn development_guest_outfielder_does_not_displace_underplayed_own_players() {
    // Same roster, but the team's own outfielders are all behind their
    // plan (0 appearances into a 10-match season). Their deficits outrank
    // the guest's fixed pull — the visit never eats the academy's own
    // development minutes.
    let staff = generate_test_staff();
    let mut players = guest_test_roster(0, 5);
    // One busy player sets the season length the deficits are measured
    // against without disturbing the others.
    players[0].friendly_statistics.played = 10;
    let mut team = cup_team(players);
    team.team_type = TeamType::U18;

    let guest = make_guest(999, PlayerPositionType::MidfielderCenterLeft, 13.0);
    let result =
        SquadSelector::select_for_rotation_with_context(&team, &staff, &[&guest], &guest_ctx(999));

    assert!(
        !result.main_squad.iter().any(|p| p.id == 999),
        "a guest must not start over own players who are behind their minutes plan"
    );
}

#[test]
fn development_guest_keeper_gets_run_out_when_gloves_unsettled() {
    // Both own keepers sit on their planned share and neither holds a
    // fresh incumbency (a fixture break has passed): the guest's practice
    // pull takes the gloves — the occasional run-out the sweep exists for.
    let staff = generate_test_staff();
    let mut players = guest_test_roster(8, 4);
    for p in players.iter_mut() {
        if p.positions.is_goalkeeper() {
            // Past the incumbency window for both own keepers.
            p.player_attributes.days_since_last_match = if p.id == 1 { 12 } else { 15 };
        }
    }
    let mut team = cup_team(players);
    team.team_type = TeamType::U18;

    let guest = make_guest(999, PlayerPositionType::Goalkeeper, 16.0);
    let result =
        SquadSelector::select_for_rotation_with_context(&team, &staff, &[&guest], &guest_ctx(999));

    assert_eq!(
        starting_goalkeeper_id(&result),
        Some(999),
        "with own keepers on plan and no settled incumbent, the guest keeper gets a start"
    );
}

#[test]
fn development_guest_keeper_never_displaces_settled_incumbent() {
    // A settled own incumbent at or behind his plan must keep the gloves
    // even against a clearly stronger visitor: guest quality is pegged to
    // the middle of the own hierarchy, so an open-ended supply of strong
    // idle U20 keepers can't take the U18 gloves week after week.
    let staff = generate_test_staff();
    let mut players = guest_test_roster(8, 4);
    for p in players.iter_mut() {
        if p.id == 1 {
            // The incumbent is a touch behind his season share.
            p.friendly_statistics.played = 2;
        }
    }
    let mut team = cup_team(players);
    team.team_type = TeamType::U18;

    let guest = make_guest(999, PlayerPositionType::Goalkeeper, 16.0);
    let result =
        SquadSelector::select_for_rotation_with_context(&team, &staff, &[&guest], &guest_ctx(999));

    assert_eq!(
        starting_goalkeeper_id(&result),
        Some(1),
        "the settled own incumbent holds the gloves against a stronger guest"
    );
}

#[test]
fn development_guest_outfielder_defers_to_rested_on_plan_squad() {
    // The whole own squad is on plan and properly rested; the visitor is
    // stronger, maximally idle, and transfer-listed (keep-sharp bait).
    // None of those edges may count for a guest — rest is zeroed, quality
    // is pegged mid-hierarchy, keep-sharp is gated — so the roster's own
    // players keep their minutes and the guest waits for genuine slack.
    let staff = generate_test_staff();
    let mut players = guest_test_roster(4, 3);
    players[0].friendly_statistics.played = 8; // sets the season length
    for p in players.iter_mut() {
        if !p.positions.is_goalkeeper() {
            p.player_attributes.days_since_last_match = 14;
        }
    }
    let mut team = cup_team(players);
    team.team_type = TeamType::U18;

    let mut guest = make_guest(999, PlayerPositionType::MidfielderCenterLeft, 16.0);
    guest
        .statuses
        .add(Utc::now().date_naive(), PlayerStatusType::Lst);
    let result =
        SquadSelector::select_for_rotation_with_context(&team, &staff, &[&guest], &guest_ctx(999));

    assert!(
        !result.main_squad.iter().any(|p| p.id == 999),
        "a guest must not start over a rested, on-plan own squad"
    );
}

#[test]
fn development_guests_take_only_a_minor_share_of_a_season() {
    // Season-scale regression for the guest over-serving bug: a U20
    // dead-zone corps (ten keepers, eight stronger outfielders) cycles a
    // fresh idle visitor into every matchday's guest quota. Over a
    // 20-round season the U18's own players must keep the large majority
    // of starts — visitors absorb slack, they don't run the fixture list.
    let staff = generate_test_staff();
    let mut team = cup_team(guest_test_roster(0, 0));
    team.team_type = TeamType::U18;

    let mut visitors: Vec<Player> = Vec::new();
    for k in 0..10u32 {
        let mut gk = make_guest(900 + k, PlayerPositionType::Goalkeeper, 15.0);
        gk.player_attributes.days_since_last_match = 60 + k as u16;
        visitors.push(gk);
    }
    for k in 0..8u32 {
        let mut of = make_guest(950 + k, PlayerPositionType::MidfielderCenterLeft, 15.0);
        of.player_attributes.days_since_last_match = 40 + k as u16;
        visitors.push(of);
    }

    const ROUNDS: usize = 20;
    let mut guest_starts = 0usize;
    let mut guest_gk_starts = 0usize;
    for round in 0..ROUNDS {
        // The matchday collector's quota: longest-idle first, one keeper
        // slot + three outfield slots, 21-day idle floor.
        let mut idle: Vec<&Player> = visitors
            .iter()
            .filter(|p| p.player_attributes.days_since_last_match >= 21)
            .collect();
        idle.sort_by(|a, b| {
            b.player_attributes
                .days_since_last_match
                .cmp(&a.player_attributes.days_since_last_match)
        });
        let mut offered: Vec<&Player> = Vec::new();
        let (mut gk_slots, mut of_slots) = (1usize, 3usize);
        for p in idle {
            if p.positions.is_goalkeeper() {
                if gk_slots > 0 {
                    offered.push(p);
                    gk_slots -= 1;
                }
            } else if of_slots > 0 {
                offered.push(p);
                of_slots -= 1;
            }
        }

        let ctx = SelectionContext {
            is_friendly: true,
            match_importance: 0.1,
            development_guest_ids: offered.iter().map(|p| p.id).collect(),
            // The matchday caller supplies the exact table read.
            season_matches_played: Some(round as f32),
            ..SelectionContext::default()
        };
        let result = SquadSelector::select_for_rotation_with_context(&team, &staff, &offered, &ctx);
        let starters: Vec<u32> = result.main_squad.iter().map(|p| p.id).collect();
        let starter_gk = starting_goalkeeper_id(&result);

        for player in team.players.players.iter_mut() {
            if starters.contains(&player.id) {
                player.friendly_statistics.played += 1;
                player.player_attributes.days_since_last_match = 0;
            }
            player.player_attributes.days_since_last_match += 7;
        }
        for v in visitors.iter_mut() {
            if starters.contains(&v.id) {
                guest_starts += 1;
                if starter_gk == Some(v.id) {
                    guest_gk_starts += 1;
                }
                v.friendly_statistics.played += 1;
                v.player_attributes.days_since_last_match = 0;
            }
            v.player_attributes.days_since_last_match += 7;
        }
    }

    let total_starts = ROUNDS * 11;
    assert!(
        guest_starts * 4 <= total_starts,
        "guests took {guest_starts} of {total_starts} starts — visitors must stay a minor share"
    );
    assert!(
        guest_gk_starts * 3 <= ROUNDS,
        "guest keepers took {guest_gk_starts} of {ROUNDS} gloves — own keepers must keep the large majority"
    );
    for keeper_id in [1u32, 2u32] {
        let starts = team
            .players
            .players
            .iter()
            .find(|p| p.id == keeper_id)
            .unwrap()
            .friendly_statistics
            .played;
        assert!(
            starts >= 4,
            "own keeper {keeper_id} got only {starts} starts of {ROUNDS} — guests must not eat the gloves"
        );
    }
    for player in team.players.players.iter() {
        if player.positions.is_goalkeeper() {
            continue;
        }
        let starts = player.friendly_statistics.played;
        assert!(
            starts >= 4,
            "own outfielder {} rotted on {starts} starts of {ROUNDS} with guests visiting",
            player.id
        );
    }
}

#[test]
fn development_guest_keeper_yields_to_own_keeper_behind_plan() {
    // The backup own keeper has been starved (0 starts against a 12-start
    // season split): his deficit must beat the guest's fixed pull, so the
    // guest visit never deepens an own keeper's drought.
    let staff = generate_test_staff();
    let mut players = guest_test_roster(8, 0);
    for p in players.iter_mut() {
        if p.id == 1 {
            p.friendly_statistics.played = 12; // incumbent, far ahead of plan
        }
    }
    let mut team = cup_team(players);
    team.team_type = TeamType::U18;

    let guest = make_guest(999, PlayerPositionType::Goalkeeper, 12.0);
    let result =
        SquadSelector::select_for_rotation_with_context(&team, &staff, &[&guest], &guest_ctx(999));

    assert_eq!(
        starting_goalkeeper_id(&result),
        Some(2),
        "the starved own keeper reclaims the gloves ahead of the guest"
    );
}

// ========== The goalkeeping department at the team sheet ==========
//
// The department's whole reach into a matchday is one signed term inside
// `pick_best_goalkeeper`. These are A/B tests around it: the same squad and
// the same fixture, run once with the department silent and once with it
// speaking, so nothing but the brief can explain the difference.

/// A realistic senior keeper room with a boy behind it: a number one, a
/// deputy who is if anything rated a shade higher, an experienced third,
/// and an academy keeper a long way back — the shape a real club carries,
/// and the shape the department is built to manage.
fn keeper_room_roster() -> Vec<Player> {
    let date = Utc::now().date_naive();
    let mut players = vec![
        make_test_player(1, &[(PlayerPositionType::Goalkeeper, 20)], 142, date),
        make_test_player(2, &[(PlayerPositionType::Goalkeeper, 20)], 144, date),
        make_test_player(3, &[(PlayerPositionType::Goalkeeper, 19)], 130, date),
        make_test_player(4, &[(PlayerPositionType::Goalkeeper, 17)], 115, date),
    ];
    let outfield = [
        PlayerPositionType::DefenderLeft,
        PlayerPositionType::DefenderCenterLeft,
        PlayerPositionType::DefenderCenterRight,
        PlayerPositionType::DefenderRight,
        PlayerPositionType::MidfielderLeft,
        PlayerPositionType::MidfielderCenterLeft,
        PlayerPositionType::MidfielderCenterRight,
        PlayerPositionType::MidfielderRight,
        PlayerPositionType::ForwardLeft,
        PlayerPositionType::Striker,
        PlayerPositionType::ForwardRight,
    ];
    for (idx, position) in outfield.iter().enumerate() {
        players.push(make_test_player(
            20 + idx as u32,
            &[(*position, 16)],
            130,
            date,
        ));
    }
    // `make_test_player` stamps skills but leaves the generator's random
    // reputation and match sharpness alone, and `goalkeeper_score` reads
    // both. Pin them across the keeper room so these tests measure the
    // department's word and nothing else.
    for player in players.iter_mut().filter(|p| p.positions.is_goalkeeper()) {
        player.player_attributes.current_reputation = 2000;
        player.player_attributes.home_reputation = 2000;
        player.player_attributes.world_reputation = 2000;
        player.skills.physical.match_readiness = 15.0;
    }
    players
}

fn brief_ctx(importance: f32, brief: Option<KeeperSelectionBrief>) -> SelectionContext {
    SelectionContext {
        match_importance: importance,
        keeper_brief: brief,
        ..SelectionContext::default()
    }
}

fn settled_room_brief(nominated: Option<u32>) -> KeeperSelectionBrief {
    KeeperSelectionBrief {
        number_one: Some(1),
        deputy: Some(2),
        third: Some(3),
        nominated,
        authority: 0.85,
        nominee_assurance: None,
        fixture_standard: None,
        rested: None,
        deputy_cup_reach: None,
    }
}

#[test]
fn the_declared_number_one_keeps_his_place_over_a_marginally_better_deputy() {
    let staff = generate_test_staff();
    let team = cup_team(keeper_room_roster());

    // With no department, the argmax simply takes the higher-rated keeper.
    let unadvised = SquadSelector::select_with_context(&team, &staff, &[], &brief_ctx(0.70, None));
    assert_eq!(
        starting_goalkeeper_id(&unadvised),
        Some(2),
        "without a declared order the shirt follows the score"
    );

    // With one, the number one keeps the shirt he was given.
    let advised = SquadSelector::select_with_context(
        &team,
        &staff,
        &[],
        &brief_ctx(0.70, Some(settled_room_brief(None))),
    );
    assert_eq!(
        starting_goalkeeper_id(&advised),
        Some(1),
        "a keeper does not lose his place to a handful of ability points"
    );
}

#[test]
fn the_goalkeeping_coach_gets_his_prospect_a_start_in_a_dead_rubber() {
    let staff = generate_test_staff();
    let team = cup_team(keeper_room_roster());

    // The prospect is fifty ability points off the number one. Nothing in
    // the ordinary scoring will ever pick him.
    let unadvised = SquadSelector::select_with_context(&team, &staff, &[], &brief_ctx(0.18, None));
    assert_ne!(
        starting_goalkeeper_id(&unadvised),
        Some(4),
        "on merit alone a boy that far behind never plays"
    );

    // The department asks for him, in a fixture where the club can afford it.
    let advised = SquadSelector::select_with_context(
        &team,
        &staff,
        &[],
        &brief_ctx(0.18, Some(settled_room_brief(Some(4)))),
    );
    assert_eq!(
        starting_goalkeeper_id(&advised),
        Some(4),
        "the nomination is a decision, not a preference"
    );
}

#[test]
fn the_nomination_is_worth_nothing_when_the_result_matters() {
    let staff = generate_test_staff();
    let team = cup_team(keeper_room_roster());

    let result = SquadSelector::select_with_context(
        &team,
        &staff,
        &[],
        &brief_ctx(0.88, Some(settled_room_brief(Some(4)))),
    );
    assert_eq!(
        starting_goalkeeper_id(&result),
        Some(1),
        "the number one plays the games that matter, whoever is being groomed"
    );
    assert!(
        benched_as_goalkeeper(&result, 2),
        "and the deputy is the man on the bench"
    );
}

#[test]
fn a_manager_who_does_not_listen_picks_his_own_keeper() {
    let staff = generate_test_staff();
    let team = cup_team(keeper_room_roster());

    // The same request from a department the manager has no time for.
    let mut brief = settled_room_brief(Some(4));
    brief.authority = 0.0;

    let result =
        SquadSelector::select_with_context(&team, &staff, &[], &brief_ctx(0.18, brief.into()));
    assert_ne!(
        starting_goalkeeper_id(&result),
        Some(4),
        "advice nobody acts on changes nothing"
    );
}

// ========== Scenarios the selection and replacement change turns green ==========

/// A 4-4-2 first team with two spare keepers as good as the first and a
/// reserve of centre-backs, so the bench's role list runs out of fits.
fn three_keeper_squad(date: NaiveDate) -> Team {
    let tactics = Tactics::new(MatchTacticType::T442);
    let mut players: Vec<Player> = tactics
        .positions()
        .iter()
        .enumerate()
        .map(|(i, &slot)| make_test_player(i as u32 + 1, &[(slot, 18)], 150, date))
        .collect();
    players.push(make_test_player(
        50,
        &[(PlayerPositionType::Goalkeeper, 20)],
        150,
        date,
    ));
    players.push(make_test_player(
        51,
        &[(PlayerPositionType::Goalkeeper, 20)],
        148,
        date,
    ));
    for i in 0..8 {
        players.push(make_test_player(
            60 + i,
            &[(PlayerPositionType::DefenderCenter, 18)],
            90,
            date,
        ));
    }
    cup_team(players)
}

#[test]
fn a_bench_of_seven_names_one_keeper_when_three_are_fit() {
    let date = Utc::now().date_naive();
    let team = three_keeper_squad(date);
    let staff = TestCoach::good_youth();
    let result =
        SquadSelector::select_with_context(&team, &staff, &[], &SelectionContext::default());

    let bench_keepers = result
        .substitutes
        .iter()
        .filter(|sub| {
            team.players
                .find(sub.id)
                .is_some_and(|p| p.positions.is_goalkeeper())
        })
        .count();
    assert_eq!(result.substitutes.len(), 7);
    assert_eq!(
        bench_keepers, 1,
        "a bench of seven carries one keeper and six outfield options"
    );
}

/// The selection spec's rotation scenarios: how much of a first-choice XI a
/// side fields follows the stakes, the week and the football the plan owes.
mod rotation_scenarios {
    use super::*;
    use crate::PlayerAttributes;
    use crate::club::staff::PlanReading;
    use crate::club::team::ClubWeek;
    use crate::league::{KnockoutStakes, KnockoutTieReading, TableStakes};
    use crate::r#match::squad::selection::model::CoachSelectionTendencies;
    use crate::shared::fullname::FullName;

    /// A 4-4-2 squad with a first choice (ids 1..=11) and a man behind him
    /// (ids 21..=31) for every shirt, a coach whose plan is drawn on it,
    /// and a ledger that moves as fixtures are played.
    struct Season {
        team: Team,
        staff: Staff,
        date: NaiveDate,
    }

    impl Season {
        /// How far each second stands behind his first choice, shirt by
        /// shirt, so the shirts do not all turn over on the same night.
        const BEHIND: [u8; 11] = [34, 22, 28, 38, 24, 30, 23, 36, 26, 32, 29];

        /// Both candidates for a shirt have the same default foot. A random
        /// advantage on the flank can outweigh the minutes owed to a reserve.
        fn candidate(
            id: u32,
            position: PlayerPositionType,
            ability: u8,
            date: NaiveDate,
        ) -> Player {
            let mut player = Player::skeleton(
                id,
                FullName::new("Test".to_owned(), format!("P{id}")),
                NaiveDate::from_ymd_opt(date.year() - 26, 1, 1).unwrap(),
                1,
                PlayerSkills::default(),
                PlayerPositions {
                    positions: vec![PlayerPosition {
                        position,
                        level: 20,
                    }],
                },
                PlayerAttributes {
                    current_ability: ability,
                    potential_ability: ability,
                    condition: 9500,
                    fitness: 9000,
                    days_since_last_match: 7,
                    current_reputation: 2000,
                    home_reputation: 2000,
                    world_reputation: 2000,
                    ..Default::default()
                },
            );
            FixtureSkills::stamp(&mut player, f32::from(ability) / 10.0);
            player.skills.physical.match_readiness = 15.0;
            TestDisplay::at_level(&mut player, date, ability);
            player
        }

        fn new() -> Self {
            let date = NaiveDate::from_ymd_opt(2026, 8, 1).unwrap();
            let shape = Tactics::new(MatchTacticType::T442);
            let mut players = Vec::new();
            for (i, &slot) in shape.positions().iter().enumerate() {
                players.push(Self::candidate(i as u32 + 1, slot, 150, date));
                players.push(Self::candidate(
                    i as u32 + 21,
                    slot,
                    150 - Self::BEHIND[i],
                    date,
                ));
            }
            let team = cup_team(players);
            let mut staff = generate_test_staff();
            staff.id = 7;
            staff
                .squad_plan
                .revise(&PlanReading::of(&team.players, &shape, date));
            Season { team, staff, date }
        }

        /// One fixture: the named men play ninety minutes, the rest of a
        /// fit squad watch.
        fn play(&mut self, starters: &[u32]) {
            for player in self.team.players.players.iter_mut() {
                if starters.contains(&player.id) {
                    player.happiness.note_official_appearance(true);
                    player.happiness.official_minutes_since_join += 90;
                    player.player_attributes.days_since_last_match = 0;
                } else {
                    player.on_match_overlooked(false);
                }
                player.player_attributes.days_since_last_match += 7;
            }
        }

        /// A run of fixtures in which the first choices played everything.
        fn after_a_settled_run(matches: usize) -> Self {
            let mut season = Self::new();
            let firsts: Vec<u32> = (1..=11).collect();
            for _ in 0..matches {
                season.play(&firsts);
            }
            season
        }

        fn context(
            &self,
            stakes: f32,
            week: ClubWeek,
            competition: SelectionCompetition,
        ) -> SelectionContext {
            SelectionContext {
                date: self.date,
                match_importance: stakes,
                room: Some(FixtureRoom::of(
                    stakes,
                    &week,
                    &CoachSelectionTendencies::neutral(),
                )),
                week,
                competition,
                ..SelectionContext::default()
            }
        }

        fn league(&self, stakes: f32) -> SelectionContext {
            self.context(stakes, ClubWeek::free(), SelectionCompetition::League)
        }

        fn pick(&self, ctx: &SelectionContext) -> Vec<u32> {
            let result = SquadSelector::select_with_context(&self.team, &self.staff, &[], ctx);
            let mut ids: Vec<u32> = result.main_squad.iter().map(|p| p.id).collect();
            ids.sort_unstable();
            ids
        }

        fn owed(&self, id: u32) -> f32 {
            let player = self
                .team
                .players
                .players
                .iter()
                .find(|p| p.id == id)
                .unwrap();
            self.staff.squad_plan.entry(id).unwrap().owed(player)
        }

        fn first_choices_in(xi: &[u32]) -> usize {
            xi.iter().filter(|id| **id <= 11).count()
        }

        fn changes(a: &[u32], b: &[u32]) -> usize {
            b.iter().filter(|id| !a.contains(id)).count()
        }
    }

    #[test]
    fn a_must_win_leaves_no_room() {
        let season = Season::after_a_settled_run(20);
        assert!(
            season.owed(5) < -1.0,
            "a first choice is well ahead of his share"
        );
        assert!(
            season.owed(25) > 1.0,
            "and the man behind him is owed football"
        );

        let must_win = season.pick(&season.league(1.0));
        assert_eq!(
            must_win,
            (1..=11).collect::<Vec<u32>>(),
            "nobody starts because he is owed"
        );

        let dead_rubber = season.pick(&season.league(0.1));
        assert!(
            Season::first_choices_in(&dead_rubber) < 8,
            "the same ledger decides a fixture with nothing on it: {dead_rubber:?}"
        );
    }

    #[test]
    fn two_near_equal_fixtures_are_picked_alike() {
        let season = Season::after_a_settled_run(4);
        for stakes in [0.30_f32, 0.45, 0.58, 0.70, 0.85] {
            let one = season.pick(&season.league(stakes));
            let other = season.pick(&season.league(stakes + 0.02));
            assert!(
                Season::changes(&one, &other) <= 1,
                "stakes {stakes}: {one:?} against {other:?}"
            );
        }
    }

    #[test]
    fn a_small_club_hosts_a_giant_in_the_cup() {
        let season = Season::after_a_settled_run(10);
        let stakes = KnockoutStakes::of(KnockoutTieReading {
            round: 1,
            total_rounds: 6,
            opponent_ratio: 3.0,
            aggregate_lead: None,
        });
        let ctx = season.context(
            stakes,
            ClubWeek::free(),
            SelectionCompetition::DomesticCup {
                round: 1,
                total_rounds: 6,
                own_reputation: 1000,
                opponent_reputation: 3000,
            },
        );
        let xi = season.pick(&ctx);
        assert!(
            Season::first_choices_in(&xi) >= 10,
            "its strongest side for the night of its season: {xi:?}"
        );
    }

    #[test]
    fn a_giant_visits_a_small_club_in_an_early_round() {
        let mut season = Season::new();
        let firsts: Vec<u32> = (1..=11).collect();
        // One first choice has been out of the side for half the run.
        let without_six: Vec<u32> = firsts.iter().copied().filter(|id| *id != 6).collect();
        for round in 0..10 {
            season.play(if round < 5 { &firsts } else { &without_six });
        }
        assert!(season.owed(6) > 0.0, "he is himself behind his share");

        let stakes = KnockoutStakes::of(KnockoutTieReading {
            round: 1,
            total_rounds: 6,
            opponent_ratio: 0.3,
            aggregate_lead: None,
        });
        let league_in_three_days = ClubWeek {
            since_last: Some(4),
            to_next: Some(3),
            next_importance: TableStakes::ROUTINE,
        };
        let ctx = season.context(
            stakes,
            league_in_three_days,
            SelectionCompetition::DomesticCup {
                round: 1,
                total_rounds: 6,
                own_reputation: 3000,
                opponent_reputation: 900,
            },
        );
        let xi = season.pick(&ctx);
        let owed: usize = xi.iter().filter(|id| season.owed(**id) > 0.0).count();
        assert!(
            owed >= 6,
            "most of the side are men behind their share: {xi:?}"
        );
        assert!(
            xi.contains(&6),
            "a first choice who is behind his share may still start"
        );
    }

    #[test]
    fn the_league_match_before_a_decisive_european_night() {
        let season = Season::after_a_settled_run(10);
        let tie_in_three_days = ClubWeek {
            since_last: Some(4),
            to_next: Some(3),
            next_importance: 0.97,
        };
        let league = season.pick(&season.context(
            TableStakes::ROUTINE,
            tie_in_three_days,
            SelectionCompetition::League,
        ));
        assert!(
            Season::first_choices_in(&league) <= 8,
            "several first choices are rested for the league match: {league:?}"
        );

        let tie = season.pick(&season.context(
            0.97,
            ClubWeek::free(),
            SelectionCompetition::ContinentalCup,
        ));
        assert!(
            Season::first_choices_in(&tie) >= 10,
            "and the strongest side plays the tie: {tie:?}"
        );
    }

    #[test]
    fn a_group_match_with_nothing_on_it_is_picked_like_a_league_match_with_nothing_on_it() {
        let season = Season::after_a_settled_run(6);
        let stakes = TableStakes::PROFESSIONAL_FLOOR;
        let group = season.pick(&season.context(
            stakes,
            ClubWeek::free(),
            SelectionCompetition::ContinentalCup,
        ));
        let league = season.pick(&season.league(stakes));
        assert_eq!(group, league);
    }

    #[test]
    fn a_full_week_between_league_matches_changes_the_xi_little() {
        let mut season = Season::new();
        let mut previous: Option<Vec<u32>> = None;
        let mut changes = Vec::new();
        for _ in 0..16 {
            let xi = season.pick(&season.league(TableStakes::ROUTINE));
            if let Some(previous) = &previous {
                changes.push(Season::changes(previous, &xi));
            }
            season.play(&xi);
            previous = Some(xi);
        }
        let mean = changes.iter().sum::<usize>() as f32 / changes.len() as f32;
        assert!(
            mean <= 3.0,
            "changes from one match to the next: {changes:?}"
        );
        assert!(
            changes.iter().all(|c| *c <= 5),
            "no night turns the side over: {changes:?}"
        );
        assert!(
            changes.iter().sum::<usize>() > 0,
            "and over sixteen matches the men behind do get football"
        );
    }
}

/// Every side of a club picks from a plan: the same chart, shares and
/// ledger, with one weight for how far the side exists to develop players.
mod development_sides {
    use super::*;
    use crate::club::staff::perception::{AbilityEstimator, PotentialEstimator};
    use crate::club::staff::{PlanReading, ShareClimate};
    use crate::club::team::ClubWeek;
    use crate::league::TableStakes;
    use crate::r#match::squad::selection::model::CoachSelectionTendencies;

    /// The 26-year-old left forward of the eleven, and the teenager behind
    /// him the staff believe in.
    const SENIOR: u32 = 10;
    const PROSPECT: u32 = 50;

    struct Side {
        team: Team,
        staff: Staff,
        date: NaiveDate,
    }

    impl Side {
        /// What the staff read growth from: how a man applies himself and
        /// how he reads the game.
        fn believed_in(mut player: Player) -> Player {
            let date = Utc::now().date_naive();
            TestDisplay::growing(&mut player, date, 100, 144);
            player.skills.mental.determination = 18.0;
            player.skills.mental.work_rate = 18.0;
            player.attributes.professionalism = 18.0;
            player.attributes.ambition = 18.0;
            player.skills.mental.composure = 16.0;
            player.skills.mental.decisions = 16.0;
            player.skills.mental.anticipation = 16.0;
            player.skills.mental.concentration = 16.0;
            player
        }

        fn settled(mut player: Player, date: NaiveDate, age: i32) -> Player {
            player.player_attributes.current_reputation = 2000;
            player.player_attributes.home_reputation = 2000;
            player.player_attributes.world_reputation = 2000;
            player.player_attributes.international_apps = 0;
            player.skills.physical.match_readiness = 15.0;
            player.birth_date = NaiveDate::from_ymd_opt(date.year() - age, 1, 1).unwrap();
            player
        }

        fn new(team_type: TeamType, prospect_age: i32) -> Self {
            let date = Utc::now().date_naive();
            let shape = Tactics::new(MatchTacticType::T442);
            let mut players: Vec<Player> = shape
                .positions()
                .iter()
                .enumerate()
                .map(|(i, slot)| {
                    Self::settled(
                        make_test_player(i as u32 + 1, &[(*slot, 20)], 130, date),
                        date,
                        26,
                    )
                })
                .collect();
            players.push(Self::settled(
                Self::believed_in(make_test_player(
                    PROSPECT,
                    &[(PlayerPositionType::ForwardLeft, 20)],
                    121,
                    date,
                )),
                date,
                prospect_age,
            ));
            let mut team = cup_team(players);
            team.team_type = team_type;
            let mut side = Side {
                team,
                staff: generate_test_staff(),
                date,
            };
            side.staff.id = 7;
            side.staff.squad_plan = side.plan();
            side
        }

        fn plan(&self) -> CoachSquadPlan {
            let weight = self.team.team_type.development_weight();
            let mut plan = CoachSquadPlan::new();
            plan.revise(&PlanReading {
                climate: ShareClimate {
                    development: weight,
                    side: weight,
                    ..ShareClimate::ONE_COMPETITION
                },
                ..PlanReading::of(
                    &self.team.players,
                    &Tactics::new(MatchTacticType::T442),
                    self.date,
                )
            });
            plan
        }

        fn player(&self, id: u32) -> &Player {
            self.team
                .players
                .players
                .iter()
                .find(|p| p.id == id)
                .unwrap()
        }

        fn league(&self, stakes: f32) -> SelectionContext {
            let room = FixtureRoom::of(
                stakes,
                &ClubWeek::free(),
                &CoachSelectionTendencies::neutral(),
            );
            SelectionContext {
                date: self.date,
                match_importance: stakes,
                room: Some(FixtureRoom::for_side(
                    room,
                    self.team.team_type.development_weight(),
                )),
                ..SelectionContext::default()
            }
        }

        fn pick(&self, staff: &Staff, stakes: f32) -> Vec<u32> {
            let result =
                SquadSelector::select_with_context(&self.team, staff, &[], &self.league(stakes));
            let mut ids: Vec<u32> = result.main_squad.iter().map(|p| p.id).collect();
            ids.sort_unstable();
            ids
        }

        fn play(&mut self, starters: &[u32]) {
            for player in self.team.players.players.iter_mut() {
                if starters.contains(&player.id) {
                    player.happiness.note_official_appearance(true);
                    player.happiness.official_minutes_since_join += 90;
                    player.player_attributes.days_since_last_match = 0;
                } else {
                    player.on_match_overlooked(false);
                }
                player.player_attributes.days_since_last_match += 7;
            }
        }
    }

    #[test]
    fn a_b_team_in_a_real_league_starts_the_teenager_it_believes_in_more_often() {
        let mut side = Side::new(TeamType::B, 19);
        let today = AbilityEstimator::observable_level(side.player(SENIOR)) as i32
            - AbilityEstimator::observable_level(side.player(PROSPECT)) as i32;
        assert!(
            (1..=6).contains(&today),
            "the 26-year-old is slightly better today: {today} levels"
        );
        assert!(
            PotentialEstimator::believed_growth(side.player(PROSPECT), side.date) > 0.4,
            "and the staff rate the teenager highly"
        );

        let (mut senior, mut prospect) = (0, 0);
        for _ in 0..30 {
            let xi = side.pick(&side.staff, TableStakes::ROUTINE);
            senior += usize::from(xi.contains(&SENIOR));
            prospect += usize::from(xi.contains(&PROSPECT));
            side.play(&xi);
        }
        assert!(
            prospect > senior,
            "over a season the teenager starts more: {prospect} against {senior}"
        );
        assert!(senior > 0, "and the senior man is still used");
    }

    #[test]
    fn the_same_pair_at_a_first_team_is_led_by_the_man_who_is_better_today() {
        let mut side = Side::new(TeamType::Main, 19);
        let (mut senior, mut prospect) = (0, 0);
        for _ in 0..30 {
            let xi = side.pick(&side.staff, TableStakes::ROUTINE);
            senior += usize::from(xi.contains(&SENIOR));
            prospect += usize::from(xi.contains(&PROSPECT));
            side.play(&xi);
        }
        assert!(senior > prospect, "{senior} against {prospect}");
    }

    #[test]
    fn a_b_teams_decider_is_picked_on_the_day_alone() {
        let mut side = Side::new(TeamType::B, 19);
        for _ in 0..12 {
            let xi = side.pick(&side.staff, TableStakes::ROUTINE);
            side.play(&xi);
        }
        // The same coach with no plan picks on fit and nothing else.
        let mut no_plan = side.staff.clone();
        no_plan.squad_plan.clear();
        assert_eq!(
            side.pick(&side.staff, 1.0),
            side.pick(&no_plan, 1.0),
            "nobody starts a decider because football is owed to him"
        );
    }

    #[test]
    fn an_under_18_side_shares_its_minutes_by_how_much_the_club_believes_in_each_player() {
        let staff = generate_test_staff();
        let date = Utc::now().date_naive();
        let shape = Tactics::new(MatchTacticType::T442);
        let mut players = Vec::new();
        for (i, slot) in shape.positions().iter().enumerate() {
            let first = Side::settled(
                make_test_player(i as u32 + 1, &[(*slot, 20)], 100, date),
                date,
                17,
            );
            let mut twin = first.clone();
            twin.id = i as u32 + 21;
            players.push(first);
            players.push(twin);
        }
        // One of the two left forwards is the boy the staff believe in.
        let believed = players.iter().position(|p| p.id == SENIOR).unwrap();
        players[believed] = Side::believed_in(players[believed].clone());
        let mut team = cup_team(players);
        team.team_type = TeamType::U18;

        for _ in 0..20 {
            play_development_round(&mut team, &staff);
        }
        let starts = |id: u32| {
            team.players
                .players
                .iter()
                .find(|p| p.id == id)
                .unwrap()
                .friendly_statistics
                .played
        };
        assert!(
            starts(SENIOR) > starts(SENIOR + 20),
            "the believed-in boy plays more: {} against {}",
            starts(SENIOR),
            starts(SENIOR + 20)
        );
        assert!(starts(SENIOR + 20) >= 4, "and his twin is not left to rot");
        for player in team
            .players
            .players
            .iter()
            .filter(|p| !p.positions.is_goalkeeper())
        {
            assert!(
                player.friendly_statistics.played >= 4,
                "player {} has {} starts of 20",
                player.id,
                player.friendly_statistics.played
            );
        }
    }
}

/// Selection reads only what a coach can observe.
mod observable_only {
    use super::*;

    fn outfield(date: NaiveDate) -> Vec<Player> {
        Tactics::new(MatchTacticType::T442)
            .positions()
            .iter()
            .enumerate()
            .filter(|(_, slot)| **slot != PlayerPositionType::Goalkeeper)
            .map(|(i, slot)| make_test_player(100 + i as u32, &[(*slot, 20)], 130, date))
            .collect()
    }

    #[test]
    fn two_keepers_who_look_alike_are_treated_alike() {
        let date = Utc::now().date_naive();
        let staff = generate_test_staff();
        let keeper = make_test_player(1, &[(PlayerPositionType::Goalkeeper, 20)], 140, date);
        let pick = |hidden: [u8; 2]| {
            let mut one = keeper.clone();
            let mut other = keeper.clone();
            other.id = 2;
            one.player_attributes.current_ability = hidden[0];
            one.player_attributes.potential_ability = hidden[0];
            other.player_attributes.current_ability = hidden[1];
            other.player_attributes.potential_ability = hidden[1];
            let engine = ScoringEngine::from_staff(&staff);
            let scores = (
                engine.goalkeeper_score(&one, &staff, false, date),
                engine.goalkeeper_score(&other, &staff, false, date),
            );
            let mut players = outfield(date);
            players.push(one);
            players.push(other);
            let team = cup_team(players);
            let result = SquadSelector::select_with_context(&team, &staff, &[], &league_ctx(0.7));
            (scores, starting_goalkeeper_id(&result))
        };
        // The coach's eye is his own, so two men he sees the same may still
        // score a shade apart. What is hidden moves neither score.
        let (scores, first) = pick([180, 100]);
        let (swapped, second) = pick([100, 180]);
        assert_eq!(
            scores, swapped,
            "each keeper scores the same whatever is hidden"
        );
        assert_eq!(
            first, second,
            "and what is hidden does not choose between them"
        );
    }

    #[test]
    fn an_emergency_fill_takes_the_best_by_what_the_staff_can_see() {
        let date = Utc::now().date_naive();
        let staff = generate_test_staff();
        // No goalkeeper at the club: somebody has to go in goal.
        let mut players = outfield(date);
        players.push(make_test_player(
            200,
            &[(PlayerPositionType::MidfielderCenter, 20)],
            130,
            date,
        ));
        // One man is the best player to the eye and the worst on paper,
        // another the reverse.
        let seen = players.iter().position(|p| p.id == 104).unwrap();
        TestDisplay::at_level(&mut players[seen], date, 170);
        players[seen].player_attributes.current_ability = 60;
        let hidden = players.iter().position(|p| p.id == 107).unwrap();
        players[hidden].player_attributes.current_ability = 199;

        let team = cup_team(players);
        let result = SquadSelector::select_with_context(&team, &staff, &[], &league_ctx(0.7));
        assert_eq!(
            starting_goalkeeper_id(&result),
            Some(104),
            "the fill is chosen on perceived level"
        );
    }
}

#[test]
fn a_friendly_plays_the_man_in_the_shop_window_from_its_first_fixture() {
    use crate::club::staff::{PlanReading, PlannedRole};

    const FOR_SALE: u32 = 40;
    let date = NaiveDate::from_ymd_opt(2026, 7, 10).unwrap();
    let tactics = Tactics::new(MatchTacticType::T442);
    let squad = |listed: bool| {
        let mut players: Vec<Player> = tactics
            .positions()
            .iter()
            .enumerate()
            .map(|(i, &slot)| make_test_player(i as u32 + 1, &[(slot, 20)], 150, date))
            .collect();
        let mut second = make_test_player(
            FOR_SALE,
            &[(PlayerPositionType::MidfielderCenterLeft, 20)],
            140,
            date,
        );
        if listed {
            second.statuses.add(date, PlayerStatusType::Lst);
        }
        players.push(second);
        let team = cup_team(players);
        let mut staff = generate_test_staff();
        staff.id = 7;
        staff
            .squad_plan
            .revise(&PlanReading::of(&team.players, &tactics, date));
        (team, staff)
    };
    let ctx = SelectionContext {
        is_friendly: true,
        match_importance: 0.1,
        date,
        season_matches_played: Some(0.0),
        ..SelectionContext::default()
    };
    let starts = |listed: bool| {
        let (team, staff) = squad(listed);
        assert_eq!(
            staff.squad_plan.role_of(FOR_SALE) == Some(PlannedRole::ShopWindow),
            listed
        );
        SquadSelector::select_for_rotation_with_context(&team, &staff, &[], &ctx)
            .main_squad
            .iter()
            .any(|p| p.id == FOR_SALE)
    };
    assert!(!starts(false), "behind a better man, he waits");
    assert!(starts(true), "for sale, he is shown in the first friendly");
}

/// The bench: one goalkeeper, a man for each line on the pitch, a
/// prospect's seat when the fixture leaves room, then the rest.
mod bench_order {
    use super::*;
    use crate::club::staff::{PlanReading, PlannedRole};

    /// A 4-4-2 eleven (ids 1..=11) and whoever the test adds behind it.
    fn eleven(date: NaiveDate) -> Vec<Player> {
        Tactics::new(MatchTacticType::T442)
            .positions()
            .iter()
            .enumerate()
            .map(|(i, &slot)| make_test_player(i as u32 + 1, &[(slot, 20)], 150, date))
            .collect()
    }

    fn bench_of(team: &Team, staff: &Staff, ctx: &SelectionContext) -> Vec<u32> {
        SquadSelector::select_with_context(team, staff, &[], ctx)
            .substitutes
            .iter()
            .map(|p| p.id)
            .collect()
    }

    fn keepers_among(team: &Team, ids: &[u32]) -> usize {
        ids.iter()
            .filter(|id| {
                team.players
                    .find(**id)
                    .is_some_and(|p| p.positions.is_goalkeeper())
            })
            .count()
    }

    /// Twenty fit outfield players and three goalkeepers behind an eleven.
    fn deep_squad(date: NaiveDate) -> Team {
        let mut players = eleven(date);
        players.push(make_test_player(
            50,
            &[(PlayerPositionType::Goalkeeper, 20)],
            140,
            date,
        ));
        players.push(make_test_player(
            51,
            &[(PlayerPositionType::Goalkeeper, 20)],
            130,
            date,
        ));
        let spare = [
            PlayerPositionType::DefenderCenter,
            PlayerPositionType::DefenderLeft,
            PlayerPositionType::MidfielderCenter,
            PlayerPositionType::MidfielderRight,
            PlayerPositionType::Striker,
        ];
        for i in 0..10u32 {
            players.push(make_test_player(
                60 + i,
                &[(spare[i as usize % spare.len()], 18)],
                130,
                date,
            ));
        }
        cup_team(players)
    }

    #[test]
    fn a_competition_with_nine_places_names_nine() {
        let date = Utc::now().date_naive();
        let team = deep_squad(date);
        let staff = generate_test_staff();
        let ctx = SelectionContext {
            bench_size: 9,
            ..SelectionContext::default()
        };
        let bench = bench_of(&team, &staff, &ctx);
        assert_eq!(bench.len(), 9);
        assert_eq!(
            keepers_among(&team, &bench),
            1,
            "nine places still name one goalkeeper"
        );
    }

    #[test]
    fn a_bench_of_twelve_may_name_a_second_goalkeeper_and_a_shorter_one_never_does() {
        let date = Utc::now().date_naive();
        // Two spare keepers and only ten spare outfielders: twelve places
        // have room for both keepers, nine do not take the second.
        let team = deep_squad(date);
        let staff = generate_test_staff();
        let twelve = bench_of(
            &team,
            &staff,
            &SelectionContext {
                bench_size: 12,
                ..SelectionContext::default()
            },
        );
        assert_eq!(twelve.len(), 12);
        assert_eq!(keepers_among(&team, &twelve), 2);

        let mut thin = team;
        thin.players.players.retain(|p| p.id < 66);
        let nine = bench_of(
            &thin,
            &staff,
            &SelectionContext {
                bench_size: 9,
                ..SelectionContext::default()
            },
        );
        assert_eq!(
            keepers_among(&thin, &nine),
            1,
            "a seat left empty is not given to a second keeper: {nine:?}"
        );
    }

    #[test]
    fn every_line_on_the_pitch_has_cover_before_a_seat_goes_on_quality() {
        let date = Utc::now().date_naive();
        let mut players = eleven(date);
        players.push(make_test_player(
            50,
            &[(PlayerPositionType::Goalkeeper, 20)],
            140,
            date,
        ));
        // Eight strikers better than anything else on the bench, and one
        // modest man for each of the other lines.
        for i in 0..8u32 {
            players.push(make_test_player(
                60 + i,
                &[(PlayerPositionType::Striker, 20)],
                148,
                date,
            ));
        }
        let cover = [
            (80, PlayerPositionType::DefenderCenter),
            (81, PlayerPositionType::DefenderLeft),
            (82, PlayerPositionType::MidfielderCenter),
            (83, PlayerPositionType::MidfielderRight),
        ];
        for (id, position) in cover {
            players.push(make_test_player(id, &[(position, 18)], 110, date));
        }
        let team = cup_team(players);
        let bench = bench_of(&team, &generate_test_staff(), &SelectionContext::default());
        for (id, position) in cover {
            assert!(
                bench.contains(&id),
                "no cover for {position:?} on {bench:?}"
            );
        }
        assert_eq!(bench.len(), BENCH);
    }

    /// A deep squad whose coach's plan holds one man on a development
    /// path, a clear step below the seniors he competes with for a seat.
    fn squad_with_a_prospect(date: NaiveDate) -> (Team, Staff) {
        let team = deep_squad(date);
        let mut staff = generate_test_staff();
        staff.id = 7;
        staff.squad_plan.revise(&PlanReading::of(
            &team.players,
            &Tactics::new(MatchTacticType::T442),
            date,
        ));
        (team, staff)
    }

    const PROSPECT: u32 = 99;

    fn with_prospect(date: NaiveDate) -> (Team, Staff) {
        let (mut team, mut staff) = squad_with_a_prospect(date);
        // Every line already has better cover than him.
        let prospect = make_test_player(
            PROSPECT,
            &[(PlayerPositionType::MidfielderCenter, 18)],
            125,
            date,
        );
        team.players.players.push(prospect);
        // The generator's draw of age, name and sharpness is not what a
        // seat is decided on here: one boy, and men who are what they
        // will be.
        for player in team.players.players.iter_mut() {
            let age = if player.id == PROSPECT { 18 } else { 28 };
            player.birth_date = NaiveDate::from_ymd_opt(date.year() - age, 1, 1).unwrap();
            player.player_attributes.current_reputation = 2000;
            player.player_attributes.home_reputation = 2000;
            player.player_attributes.world_reputation = 2000;
            player.player_attributes.international_apps = 0;
            player.skills.physical.match_readiness = 15.0;
        }
        staff.squad_plan.revise(&PlanReading::of(
            &team.players,
            &Tactics::new(MatchTacticType::T442),
            date,
        ));
        staff
            .squad_plan
            .force_role(PROSPECT, PlannedRole::DevelopmentPathway, date);
        (team, staff)
    }

    #[test]
    fn a_prospect_is_given_a_seat_on_a_quiet_night_and_none_on_a_night_that_matters() {
        let date = Utc::now().date_naive();
        let (team, staff) = with_prospect(date);

        let quiet = bench_of(
            &team,
            &staff,
            &SelectionContext {
                match_importance: 0.1,
                ..SelectionContext::default()
            },
        );
        assert!(
            quiet.contains(&PROSPECT),
            "a fixture with room names him: {quiet:?}"
        );

        let must_win = bench_of(
            &team,
            &staff,
            &SelectionContext {
                match_importance: 1.0,
                ..SelectionContext::default()
            },
        );
        assert!(
            !must_win.contains(&PROSPECT),
            "every place is filled for the match in front of the team: {must_win:?}"
        );
    }
}
