use super::defender_behavior_tests::setup;
use crate::r#match::engine::ball::ball::ShotTarget;
use crate::r#match::player::diagnostics::carry_census::CarryCensus;
use crate::r#match::{
    DefenceRefreshInputs, DefensivePlan, GameTickContext, MatchState, PlayerSide,
    StateProcessingContext,
};

#[test]
fn controlled_play_only_and_distinct_spells_even_when_owner_returns() {
    let (mut field, mut ctx) = setup(PlayerSide::Left);
    let mut census = CarryCensus::default();
    ctx.state.set(MatchState::FirstHalf);
    ctx.total_match_time = 2_760_000;
    field.ball.controlled_by = Some(209);
    field.ball.kickoff_taker = None;
    field.ball.set_piece_kicker = Some(209);
    census.sample(&field, &ctx);
    field.ball.set_piece_kicker = None;
    field.ball.held_in_hands = true;
    census.sample(&field, &ctx);
    field.ball.held_in_hands = false;
    field.ball.cached_shot_target = Some(ShotTarget {
        goal_line_y: 275.0,
        goal_line_z: 2.0,
        defending_side: PlayerSide::Left,
        save_rolled: false,
        block_rolled: false,
        blocked_by: None,
        deflected: false,
        shooter_threat: 0.5,
        struck_from: field.ball.position,
        seen_from: field.ball.position,
    });
    census.sample(&field, &ctx);
    field.ball.cached_shot_target = None;
    field.ball.current_owner = None;
    census.sample(&field, &ctx);
    field.ball.current_owner = Some(209);
    field.ball.controlled_by = None;
    census.sample(&field, &ctx);
    assert!(census.finish().segments.is_empty());
    field.ball.controlled_by = Some(209);
    census.sample(&field, &ctx);
    census.released(209);
    census.sample(&field, &ctx);
    ctx.total_match_time += 10;
    ctx.state.set(MatchState::SecondHalf);
    field.get_player_mut(209).unwrap().side = Some(PlayerSide::Left);
    for _ in 0..250 {
        field.get_player_mut(209).unwrap().position.x += 0.4;
        census.sample(&field, &ctx);
        ctx.total_match_time += 10;
    }
    let report = census.finish();
    assert!(report.peak_frames <= 22);
    assert_eq!(report.segments.len(), 2);
    let mut halves = report.segments.values();
    assert_eq!(halves.next().unwrap().carries, 2);
    assert_eq!(halves.next().unwrap().advancing, 1);
}

#[test]
fn a_trace_shows_the_job_as_read_during_a_handover() {
    let (mut field, mut ctx) = setup(PlayerSide::Left);
    ctx.state.set(MatchState::FirstHalf);
    field.ball.controlled_by = Some(209);
    field.ball.kickoff_taker = None;
    let mut census = CarryCensus::default();
    census.trace = Some((600_000, 601_000));
    ctx.total_match_time = 599_000;
    ctx.record_plans();
    let player = field.get_player_mut(103).unwrap();
    player.adherence.place = 0.7;
    player.position.x = 219.0;
    field.get_player_mut(101).unwrap().position.x = 130.0;
    ctx.total_match_time = 600_010;
    DefensivePlan::refresh(
        &mut ctx.defence_home,
        &mut ctx.defence_away,
        &DefenceRefreshInputs {
            field: &field,
            possession_holder: Some(2),
            home_team_id: 1,
            away_team_id: 2,
            home_keeper_voice: 0.5,
            away_keeper_voice: 0.5,
        },
    );
    ctx.record_plans();
    for step in 0..52 {
        if step % 2 == 0 {
            let tick = GameTickContext::new(&field, &ctx.players);
            let player = field.get_player(103).unwrap();
            let state = StateProcessingContext {
                in_state_time: 10,
                player,
                context: &ctx,
                tick_context: &tick,
            };
            census.decision(&state, player.state, Some(player.velocity), false);
        }
        census.sample(&field, &ctx);
        ctx.total_match_time += 10;
    }
    let report = census.finish();
    let line = |i: usize| {
        report.trace[i]
            .lines()
            .find(|line| line.starts_with("  103 "))
            .unwrap()
    };
    assert!(
        line(0).contains("job=Press") && line(0).contains("read=Mark(210)"),
        "{}",
        line(0)
    );
    assert!(line(1).contains("continued"));
    assert!(line(50).contains("read=Press"));
}
