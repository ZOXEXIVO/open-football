//! The offside restart, end to end.
//!
//! The rule itself is pinned by `OffsideLine`'s own tests; what is pinned
//! here is what the flag DOES to the pitch, and the bug is a visual one.
//! The award used to relocate two things on every one of the 9-12 offsides
//! a match: the ball, written back to where the receiver stood when the
//! pass was played — the whole length of his run onto a through-ball — and
//! the defender taking it, staged onto the spot by
//! `pending_set_piece_teleport`. Between them that was the largest ball
//! teleport left in a match.
//!
//! So the assertions are about what MOVES, not about whether the offside
//! was given. A test on the final state alone would pass against the
//! teleport.

#![cfg(test)]

use super::goal_celebration_tests::squad;
use crate::r#match::engine::ball::ball::{AwaitedRestart, OffsideSnapshot, PassOriginRestart};
use crate::r#match::engine::result::Score;
use crate::r#match::player::events::{PassingEventContext, PlayerEvent, PlayerEventDispatcher};
use crate::r#match::player::strategies::passing::CrossType;
use crate::r#match::{
    MatchContext, MatchField, MatchPlayerCollection, PlayerSide, ResultMatchPositionData,
    ShotTarget, events::EventCollection,
};
use nalgebra::Vector3;

const KICKOFF_MS: u64 = 10 * 60 * 1000;

fn kickoff() -> (MatchField, MatchContext) {
    let home = squad(1, 100);
    let away = squad(2, 200);
    let players = MatchPlayerCollection::from_squads(&home, &away);
    let field = MatchField::new(840, 545, home, away);
    let mut context = MatchContext::new(&field, players, Score::new(1, 2), false, false);
    context.total_match_time = KICKOFF_MS;
    (field, context)
}

/// How far behind the reception the receiver was standing when the pass was
/// played — i.e. the length of his run, and exactly what the old restart
/// dragged the ball back by.
const RUN_LENGTH: f32 = 160.0; // 20 m

/// Stage a through-ball that is about to be flagged: the Left side's
/// forward has run 20 m beyond the line and the ball has just reached him.
/// Returns `(receiver_id, ball_position)`.
fn a_through_ball_about_to_be_flagged(
    field: &mut MatchField,
    context: &MatchContext,
) -> (u32, Vector3<f32>) {
    let receiver = field
        .players
        .iter()
        .find(|p| {
            p.side == Some(PlayerSide::Left)
                && !p.tactical_position.current_position.is_goalkeeper()
        })
        .map(|p| p.id)
        .expect("the home side has outfielders");
    let passer = field
        .players
        .iter()
        .find(|p| {
            p.side == Some(PlayerSide::Left)
                && p.id != receiver
                && !p.tactical_position.current_position.is_goalkeeper()
        })
        .map(|p| p.id)
        .expect("the home side has more than one outfielder");

    // Left attacks the right-hand goal, so "beyond" is larger x. He is on
    // 700; everybody else is well behind him, so the second-last defender
    // is nowhere near.
    let reception = Vector3::new(700.0, 300.0, 0.30);
    for player in field.players.iter_mut() {
        player.position = match player.id {
            id if id == receiver => Vector3::new(reception.x, reception.y, 0.0),
            id if id == passer => Vector3::new(400.0, 300.0, 0.0),
            // The defence, and the man who will end up taking the free
            // kick: near enough to walk, far enough that a teleport shows.
            _ if player.side == Some(PlayerSide::Right) => Vector3::new(600.0, 260.0, 0.0),
            _ => Vector3::new(380.0, 200.0, 0.0),
        };
    }

    field.ball.position = reception;
    field.ball.velocity = Vector3::new(1.2, 0.0, 0.0);
    field.ball.current_owner = None;
    field.ball.previous_owner = Some(passer);
    field.ball.pass_target_player_id = Some(receiver);
    // The claim that carries the offside check only runs for a LIVE pass
    // — see the `in_flight_state` gate at the top of `process_ownership`.
    field.ball.flags.in_flight_state = 30;
    field.ball.pass_origin_restart = PassOriginRestart::OpenPlay;
    // Where he WAS when it was played — 20 m back up the pitch, beyond a
    // line at 520 with the ball at 400. That spot is the one the old restart
    // used, and the distance the ball used to be dragged.
    field.ball.offside_snapshot = OffsideSnapshot::at_kick(
        PassOriginRestart::OpenPlay,
        passer,
        PlayerSide::Left,
        400.0,
        520.0,
        420.0,
        [(receiver, reception.x - RUN_LENGTH)].into_iter(),
        context.current_tick(),
    );
    assert!(field.ball.offside_snapshot.is_some());
    (receiver, reception)
}

#[test]
fn the_defenders_winning_header_cannot_erase_the_challenge() {
    let (mut field, mut context) = kickoff();
    let (receiver, at) = a_through_ball_about_to_be_flagged(&mut field, &context);
    let defender = field
        .players
        .iter_mut()
        .find(|p| {
            p.side == Some(PlayerSide::Right)
                && !p.tactical_position.current_position.is_goalkeeper()
        })
        .unwrap();
    defender.position = Vector3::new(at.x + 1.0, at.y, 0.0);
    field.ball.aerial_challengers = Some([defender.id, receiver]);
    field.ball.position.z = 1.85;
    field.ball.velocity.z = -0.02;
    let mut events = EventCollection::with_capacity(8);
    field
        .ball
        .update_light(&mut context, &field.players, &mut events);
    let award = field
        .ball
        .awaiting_restart
        .expect("challenging for the header");
    assert_eq!(award.origin, PassOriginRestart::IndirectFreeKick);
    assert_eq!(award.spot, Vector3::new(at.x, at.y, 0.0));
    assert_ne!(field.ball.last_touch_player_id, Some(receiver));
}

#[test]
fn a_screen_blocks_the_goalkeeper_but_passive_presence_leaves_play_live() {
    for offset in [0.0, 15.0] {
        let (mut field, mut context) = kickoff();
        let (receiver, _) = a_through_ball_about_to_be_flagged(&mut field, &context);
        field.get_player_mut(receiver).unwrap().position = Vector3::new(789.0, 272.5 + offset, 0.0);
        let keeper = field
            .players
            .iter_mut()
            .find(|p| {
                p.side == Some(PlayerSide::Right)
                    && p.tactical_position.current_position.is_goalkeeper()
            })
            .unwrap();
        keeper.position = Vector3::new(810.0, 272.5, 0.0);
        field.ball.position = Vector3::new(735.0, 272.5, 0.4);
        field.ball.velocity = Vector3::new(2.0, 0.0, 0.0);
        field.ball.pass_target_player_id = None;
        let mut events = EventCollection::with_capacity(8);
        field
            .ball
            .update_light(&mut context, &field.players, &mut events);
        if offset == 0.0 {
            let restart = field.ball.awaiting_restart.expect("keeper screened");
            assert_eq!(restart.origin, PassOriginRestart::IndirectFreeKick);
            assert_eq!(restart.spot, Vector3::new(789.0, 272.5, 0.0));
        } else {
            assert!(field.ball.awaiting_restart.is_none());
        }
        field.ball.position.x = 841.0;
        field.ball.check_goal(&context, &mut events);
        assert_eq!(field.ball.goal_scored, offset != 0.0);
    }
}

#[test]
fn direct_receipt_and_an_own_half_break_are_exempt_in_either_direction() {
    for side in [PlayerSide::Left, PlayerSide::Right] {
        let x = |v| {
            if side == PlayerSide::Left {
                v
            } else {
                840.0 - v
            }
        };
        for origin in [
            PassOriginRestart::OpenPlay,
            PassOriginRestart::ThrowIn,
            PassOriginRestart::GoalKick,
            PassOriginRestart::Corner,
        ] {
            let snapshot = OffsideSnapshot::at_kick(
                origin,
                1,
                side,
                x(280.0),
                x(360.0),
                420.0,
                [(2, x(390.0)), (3, x(430.0)), (4, x(421.0))].into_iter(),
                1,
            );
            if origin == PassOriginRestart::OpenPlay {
                let snapshot = snapshot.unwrap();
                assert!(!snapshot.flags(2) && !snapshot.flags(4));
                assert!(snapshot.flags(3));
            } else {
                assert!(snapshot.is_none());
            }
        }
    }
}

/// **The flag does not move the ball.**
#[test]
fn the_free_kick_is_where_the_offence_was_and_the_ball_does_not_travel_to_it() {
    let (mut field, mut context) = kickoff();
    let (receiver, reception) = a_through_ball_about_to_be_flagged(&mut field, &context);

    let players = field.players.clone();
    let mut events = EventCollection::with_capacity(8);
    field.ball.update_light(&mut context, &players, &mut events);

    let moved = (field.ball.position - reception).magnitude();
    assert!(
        moved < 4.0,
        "the flag moved the ball {moved:.1} units — it is dead where the offence happened, \
         and the old restart dragged it {RUN_LENGTH} back to where the run started"
    );
    let waiting = field
        .ball
        .awaiting_restart
        .expect("the offside must set an awaited restart up");
    assert_eq!(waiting.origin, PassOriginRestart::IndirectFreeKick);
    assert_ne!(
        waiting.taker_id, receiver,
        "the offside player cannot take his own free kick"
    );
    assert!(
        (waiting.spot - reception).magnitude() < 4.0,
        "the restart spot must be where the offence was"
    );
}

/// **And it does not move the defender either.**
///
/// `handle_offside_event` used to stage `pending_set_piece_teleport` so the
/// nearest opponent — routinely tens of metres away — appeared on the spot.
/// He walks now, on the same `AwaitedRestart` the throw-in uses, and the
/// teleport survives only as the patience timeout.
#[test]
fn the_taker_walks_to_the_offside_free_kick() {
    let (mut field, mut context) = kickoff();
    a_through_ball_about_to_be_flagged(&mut field, &context);

    let players = field.players.clone();
    let mut events = EventCollection::with_capacity(8);
    field.ball.update_light(&mut context, &players, &mut events);

    let waiting = field
        .ball
        .awaiting_restart
        .expect("the offside must set an awaited restart up");
    let taker_start = players
        .iter()
        .find(|p| p.id == waiting.taker_id)
        .map(|p| p.position)
        .expect("the taker is on the pitch");
    assert!(
        (taker_start - waiting.spot).magnitude() > AwaitedRestart::REACH,
        "the fixture must place the taker far enough away for a teleport to be visible"
    );
    assert!(
        field.ball.pending_set_piece_teleport.is_none(),
        "the taker was teleported onto the spot instead of walking to it"
    );
    assert!(
        field.ball.current_owner.is_none(),
        "the ball is out of play until he gets there"
    );

    // …and it stays that way while he is on his way. He is not moved by
    // this test, so the ball has to sit there until the patience bound.
    for _ in 0..40 {
        context.total_match_time += 10;
        field.ball.update_light(&mut context, &players, &mut events);
        assert!(
            field.ball.pending_set_piece_teleport.is_none(),
            "the taker was teleported while the ball was still waiting"
        );
        assert!(field.ball.current_owner.is_none());
    }
}

/// Two Left attackers when a team-mate plays the ball from 400: one onside
/// on 500, one beyond a line on 520 on 700. Returns `(onside, offside)`.
fn two_runners_one_offside(field: &mut MatchField, context: &MatchContext) -> (u32, u32) {
    let mut attackers = field.players.iter().filter(|p| {
        p.side == Some(PlayerSide::Left) && !p.tactical_position.current_position.is_goalkeeper()
    });
    let passer = attackers.next().unwrap().id;
    let onside = attackers.next().unwrap().id;
    let offside = attackers.next().unwrap().id;
    field.ball.offside_snapshot = OffsideSnapshot::at_kick(
        PassOriginRestart::OpenPlay,
        passer,
        PlayerSide::Left,
        400.0,
        520.0,
        420.0,
        [(onside, 500.0), (offside, 700.0)].into_iter(),
        context.current_tick(),
    );
    (onside, offside)
}

/// `player` has just gained the ball where he stands.
fn gains_it(field: &mut MatchField, context: &mut MatchContext, player: u32) {
    let at = field.get_player(player).unwrap().position;
    field.ball.position = Vector3::new(at.x, at.y, 0.1);
    field.ball.velocity = Vector3::zeros();
    field.ball.current_owner = Some(player);
    let players = field.players.clone();
    let mut events = EventCollection::with_capacity(8);
    field.ball.update_light(context, &players, &mut events);
}

#[test]
fn a_first_time_cross_after_a_corner_has_its_own_offside_line() {
    let (mut field, mut context) = kickoff();
    for p in &mut field.players {
        p.position.x = match p.id {
            200 => 800.,
            109 => 750.,
            105 => 690.,
            _ if p.team_id == 2 => 650.,
            _ => 250.,
        };
    }
    let from = field.get_player(105).unwrap().position;
    field.ball.kickoff_taker = None;
    field.ball.position = from;
    field.ball.current_owner = Some(105);
    field.ball.pass_origin_restart = PassOriginRestart::Corner;
    field
        .ball
        .note_release(108, Vector3::zeros(), context.current_tick() - 150);
    let cross = PassingEventContext {
        from_player_id: 105,
        to_player_id: 109,
        pass_target: field.get_player(109).unwrap().position,
        pass_force: 1.0,
        reason: "second delivery",
        cross_type: Some(CrossType::DrivenLowCross),
        target_is_space: false,
    };
    PlayerEventDispatcher::dispatch(
        PlayerEvent::PassTo(cross),
        &mut field,
        &mut context,
        &mut ResultMatchPositionData::empty(),
    );
    assert_eq!(field.ball.pass_origin_restart, PassOriginRestart::OpenPlay);
    assert!(field.ball.offside_snapshot.is_some_and(|s| s.flags(109)));
    assert_eq!(field.ball.check_invariants(), Ok(()));
}

#[test]
fn a_clearance_punt_or_flick_on_judges_the_run_when_struck() {
    for (striker, origin, from_hands, receiver, flagged) in [
        (102, PassOriginRestart::OpenPlay, false, 109, true),
        (102, PassOriginRestart::OpenPlay, false, 110, false),
        (100, PassOriginRestart::OpenPlay, true, 109, true),
        (105, PassOriginRestart::Corner, false, 109, true),
        (100, PassOriginRestart::GoalKick, false, 109, false),
    ] {
        let (mut field, mut context) = kickoff();
        let from = if striker == 105 { 480. } else { 80. };
        for p in &mut field.players {
            p.position.x = match p.id {
                200 => 800.,
                109 => 570.,
                110 => 510.,
                id if id == striker => from,
                _ if p.team_id == 2 => 520.,
                _ => 250.,
            };
        }
        let velocity = Vector3::new(1.7, 0., 0.05);
        let event = if striker == 105 {
            PlayerEvent::KnockDown(striker, velocity)
        } else {
            PlayerEvent::ClearBall(striker, velocity)
        };
        field.ball.position = field.get_player(striker).unwrap().position;
        field.ball.kickoff_taker = None;
        field.ball.current_owner = (striker != 105).then_some(striker);
        field.ball.held_in_hands = from_hands;
        field.ball.pass_origin_restart = origin;
        if striker == 105 {
            field
                .ball
                .note_release(108, Vector3::zeros(), context.current_tick() - 150);
        }
        PlayerEventDispatcher::dispatch(
            event,
            &mut field,
            &mut context,
            &mut ResultMatchPositionData::empty(),
        );
        assert_eq!(field.ball.last_release_player_id, Some(striker));
        assert_eq!(
            field.ball.offside_snapshot.is_some(),
            origin != PassOriginRestart::GoalKick,
            "{striker} {origin:?}"
        );
        assert!(!field.ball.offside_snapshot.is_some_and(|s| s.flags(110)));
        assert!(field.ball.awaiting_restart.is_none());
        // One drops back, the other outruns the defence while the ball travels.
        field.get_player_mut(109).unwrap().position.x = 490.;
        field.get_player_mut(110).unwrap().position.x = 720.;
        gains_it(&mut field, &mut context, receiver);
        assert_eq!(field.ball.awaiting_restart.is_some(), flagged);
    }
}

#[test]
fn an_offside_receiver_cannot_clear_it_in_the_tick_he_is_given_the_ball() {
    let (mut field, mut context) = kickoff();
    let (_, receiver) = two_runners_one_offside(&mut field, &context);
    field.ball.kickoff_taker = None;
    field.ball.current_owner = Some(receiver);
    field.ball.controlled_by = Some(receiver);
    field.ball.position = field.get_player(receiver).unwrap().position;
    let events = PlayerEventDispatcher::dispatch(
        PlayerEvent::ClearBall(receiver, Vector3::new(1.3, 0., 0.)),
        &mut field,
        &mut context,
        &mut ResultMatchPositionData::empty(),
    );
    assert!(field.ball.awaiting_restart.is_some());
    assert!(field.ball.controlled_by.is_none());
    assert_eq!(field.ball.last_release_player_id, None);
    assert!(!events.is_empty());
}

#[test]
fn whoever_was_offside_is_flagged_not_only_the_intended_man() {
    let (mut field, mut context) = kickoff();
    let (_, offside) = two_runners_one_offside(&mut field, &context);
    gains_it(&mut field, &mut context, offside);
    let restart = field.ball.awaiting_restart.expect("flagged");
    assert_eq!(restart.origin, PassOriginRestart::IndirectFreeKick);
}

#[test]
fn a_long_ball_in_the_air_is_still_judged_from_the_kick() {
    let (mut field, mut context) = kickoff();
    let (_, offside) = two_runners_one_offside(&mut field, &context);
    // Four seconds later — the old snapshot was gone after 2.2.
    context.total_match_time += 4_000;
    gains_it(&mut field, &mut context, offside);
    assert!(field.ball.awaiting_restart.is_some());
}

#[test]
fn a_rebound_off_the_keeper_to_the_offside_man_is_offside() {
    let (mut field, mut context) = kickoff();
    let (_, offside) = two_runners_one_offside(&mut field, &context);
    let keeper = field
        .players
        .iter()
        .find(|p| {
            p.side == Some(PlayerSide::Right)
                && p.tactical_position.current_position.is_goalkeeper()
        })
        .map(|p| p.id)
        .unwrap();
    field.ball.kickoff_taker = None;
    field.ball.position = field.get_player(keeper).unwrap().position;
    let from = Vector3::new(700., 272., 0.);
    field.ball.cached_shot_target = Some(ShotTarget {
        goal_line_y: 272.,
        goal_line_z: 0.5,
        defending_side: PlayerSide::Right,
        save_rolled: true,
        block_rolled: true,
        blocked_by: None,
        deflected: false,
        shooter_threat: 0.5,
        struck_from: from,
        seen_from: from,
    });
    PlayerEventDispatcher::dispatch(
        PlayerEvent::ClearBall(keeper, Vector3::new(-1., 0., 0.)),
        &mut field,
        &mut context,
        &mut ResultMatchPositionData::empty(),
    );
    assert_eq!(field.ball.last_release_player_id, Some(keeper));
    gains_it(&mut field, &mut context, offside);
    assert!(field.ball.awaiting_restart.is_some());
}

#[test]
fn a_defender_playing_it_deliberately_ends_the_offside() {
    let (mut field, mut context) = kickoff();
    let (_, offside) = two_runners_one_offside(&mut field, &context);
    let defender = field
        .players
        .iter()
        .find(|p| {
            p.side == Some(PlayerSide::Right)
                && !p.tactical_position.current_position.is_goalkeeper()
        })
        .map(|p| p.id)
        .unwrap();
    gains_it(&mut field, &mut context, defender);
    assert!(field.ball.offside_snapshot.is_none());
    gains_it(&mut field, &mut context, offside);
    assert!(field.ball.awaiting_restart.is_none());
}

#[test]
fn the_onside_man_gaining_it_is_play_on() {
    let (mut field, mut context) = kickoff();
    let (onside, _) = two_runners_one_offside(&mut field, &context);
    gains_it(&mut field, &mut context, onside);
    assert!(field.ball.awaiting_restart.is_none());
    assert!(field.ball.offside_snapshot.is_none());
}
