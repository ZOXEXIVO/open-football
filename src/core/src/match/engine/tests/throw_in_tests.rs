//! The touchline restart, end to end.
//!
//! Two things are being pinned here and they are different in kind.
//!
//! **Who gets it** is a rule, and rules get tested by construction: the
//! side that did NOT put the ball out throws it in. A player can control
//! the ball across the line, or be assigned a pass he never touched.
//!
//! **How it is taken** is behaviour, and the bug it exists to catch is a
//! visual one: the taker used to be TELEPORTED onto the ball, measured at
//! 100% of throw-ins and a mean of 21.5 m, so a player materialised on the
//! touchline every forty seconds of watched football. The assertions are
//! therefore about where he is over TIME — a test on the final state alone
//! would pass against the teleport.

#![cfg(test)]

use super::goal_celebration_tests::squad;
use crate::r#match::engine::ball::ball::{AwaitedRestart, RunOff, ThrowIn};
use crate::r#match::engine::result::Score;
use crate::r#match::player::events::{PlayerEvent, PlayerEventDispatcher};
use crate::r#match::{
    MatchContext, MatchField, MatchPlayerCollection, PlayerSide, ResultMatchPositionData,
    events::EventCollection,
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

/// An outfielder of `side`, for staging a touch.
fn outfielder(field: &MatchField, side: PlayerSide) -> u32 {
    field
        .players
        .iter()
        .find(|p| p.side == Some(side) && !p.tactical_position.current_position.is_goalkeeper())
        .map(|p| p.id)
        .expect("a side has outfielders")
}

/// Roll the ball over the top touchline with `toucher` as the last man on
/// it, and run the restart check the engine runs.
fn put_it_out(field: &mut MatchField, context: &MatchContext, toucher: u32, owner: Option<u32>) {
    let team = field
        .players
        .iter()
        .find(|p| p.id == toucher)
        .map(|p| p.team_id)
        .unwrap();
    field.ball.position = Vector3::new(420.0, -1.0, 0.0);
    field.ball.velocity = Vector3::new(0.0, -1.4, 0.0);
    field.ball.current_owner = None;
    field.ball.previous_owner = owner;
    field
        .ball
        .record_touch(toucher, team, context.current_tick(), true);

    let mut events = EventCollection::with_capacity(4);
    let players = field.players.clone();
    field.ball.check_throw_in(context, &players, &mut events);
}

/// Whose throw is it?
fn awarded_to(field: &MatchField) -> Option<PlayerSide> {
    let taker = field.ball.awaiting_restart?.taker_id;
    field
        .players
        .iter()
        .find(|p| p.id == taker)
        .and_then(|p| p.side)
}

/// **The rule.** Whoever put it out does not get it back.
#[test]
fn the_throw_goes_to_the_side_that_did_not_put_it_out() {
    for (out_by, expected) in [
        (PlayerSide::Left, PlayerSide::Right),
        (PlayerSide::Right, PlayerSide::Left),
    ] {
        let (mut field, context) = kickoff();
        let toucher = outfielder(&field, out_by);
        put_it_out(&mut field, &context, toucher, None);
        assert_eq!(
            awarded_to(&field),
            Some(expected),
            "{out_by:?} put it out, so {expected:?} throws it in"
        );
    }
}

#[test]
fn a_defender_putting_an_interception_out_concedes_the_throw() {
    let (mut field, mut context) = kickoff();
    let attacker = outfielder(&field, PlayerSide::Right);
    let defender = outfielder(&field, PlayerSide::Left);
    let team = field.get_player(attacker).unwrap().team_id;
    field.ball.kickoff_taker = None;
    field
        .ball
        .record_touch(attacker, team, context.current_tick() - 10, true);

    // The scan assigned the defender the ball before he kicked it.
    let near_line = Vector3::new(145.0, 0.8, 0.0);
    field.get_player_mut(defender).unwrap().position = near_line;
    field.ball.position = near_line;
    field.ball.current_owner = Some(defender);
    field.ball.controlled_by = Some(defender);
    PlayerEventDispatcher::dispatch(
        PlayerEvent::PutOut(defender, Vector3::new(1.28, -0.96, 0.03)),
        &mut field,
        &mut context,
        &mut ResultMatchPositionData::empty(),
    );
    assert_eq!(field.ball.last_touch_player_id, Some(defender));
    field.ball.apply_movement();
    field
        .ball
        .check_throw_in(&context, &field.players, &mut EventCollection::new());
    assert_eq!(awarded_to(&field), Some(PlayerSide::Right));
}

/// **The deflection.** A defender who blocks a cross out concedes the
/// throw, even though the ball was the attacking side's a moment earlier —
/// `previous_owner` still names the crosser and `last_touch_player_id` is
/// the only field that knows what actually happened last. This is the same
/// distinction the corner-vs-goal-kick resolver documents, and getting it
/// backwards is precisely "the throw-in is for the team that put it out".
#[test]
fn a_deflection_off_the_defender_is_the_attackers_throw() {
    let (mut field, context) = kickoff();
    let attacker = outfielder(&field, PlayerSide::Right);
    let defender = outfielder(&field, PlayerSide::Left);
    // The attacking side had it; the DEFENDER got the last touch.
    put_it_out(&mut field, &context, defender, Some(attacker));
    assert_eq!(
        awarded_to(&field),
        Some(PlayerSide::Right),
        "the defender deflected it out — the throw is the attackers'"
    );
}

#[test]
fn a_carry_across_either_touchline_ends_in_a_throw_without_a_snap_infield() {
    for (y, speed) in [(0.1, -0.3), (544.9, 0.3)] {
        let (mut field, context) = kickoff();
        let defender = outfielder(&field, PlayerSide::Left);
        let passer = outfielder(&field, PlayerSide::Right);
        let team = field.get_player(passer).unwrap().team_id;
        // The defender has intercepted and his last push is still rolling.
        field.get_player_mut(defender).unwrap().position = Vector3::new(423., y, 0.);
        let ball = &mut field.ball;
        ball.record_touch(passer, team, context.current_tick() - 10, true);
        ball.current_owner = Some(defender);
        ball.controlled_by = Some(defender);
        ball.position = Vector3::new(420., y, 0.);
        ball.velocity = Vector3::new(0., speed, 0.);
        let mut events = EventCollection::new();
        ball.tick_carry_tracker(&mut events);
        assert_eq!(ball.carry_owner, Some(defender));
        ball.move_to_with_players(&field.players);
        let crossed = ball.position;
        ball.check_throw_in(&context, &field.players, &mut events);
        ball.check_boundary_collision(&context);
        if RunOff::armed() {
            assert_eq!(ball.position, crossed);
        }
        assert!(ball.current_owner.is_none() && ball.controlled_by.is_none());
        assert!(ball.carry_owner.is_none());
        assert_eq!(awarded_to(&field), Some(PlayerSide::Right));
    }
}

#[test]
fn an_assignment_without_control_preserves_the_last_deflection() {
    let (mut field, context) = kickoff();
    let runner = outfielder(&field, PlayerSide::Left);
    let defender = outfielder(&field, PlayerSide::Right);
    let team = field.get_player(defender).unwrap().team_id;
    let ball = &mut field.ball;
    ball.record_touch(defender, team, context.current_tick(), false);
    ball.current_owner = Some(runner);
    ball.previous_owner = Some(runner);
    ball.position = Vector3::new(420., -0.2, 0.);
    ball.check_throw_in(&context, &field.players, &mut EventCollection::new());
    assert_eq!(awarded_to(&field), Some(PlayerSide::Left));
}

#[test]
fn a_ball_outside_the_line_during_a_restart_is_not_awarded_again() {
    let (mut field, context) = kickoff();
    let taker = outfielder(&field, PlayerSide::Left);
    let team = field.get_player(taker).unwrap().team_id;
    let ball = &mut field.ball;
    ball.position = Vector3::new(420., -2., 0.);
    ball.current_owner = Some(taker);
    ball.record_touch(taker, team, context.current_tick(), true);
    for (held, thrower) in [(true, None), (false, Some(taker))] {
        ball.held_in_hands = held;
        ball.throw_in_taker = thrower;
        ball.check_throw_in(&context, &field.players, &mut EventCollection::new());
        assert!(ball.awaiting_restart.is_none());
    }
    // The second-touch bar persists after release. Play is live again.
    ball.current_owner = None;
    ball.check_throw_in(&context, &field.players, &mut EventCollection::new());
    assert_eq!(awarded_to(&field), Some(PlayerSide::Right));
}

/// **The taker walks.** The ball waits on the line, unowned, while he runs
/// to it; he does not appear beside it.
///
/// Asserted as a sequence rather than an end state, because a teleport
/// produces the same end state one tick later — which is exactly how the
/// original behaviour passed for as long as it did.
#[test]
fn the_ball_waits_on_the_line_and_nobody_owns_it() {
    let (mut field, context) = kickoff();
    let toucher = outfielder(&field, PlayerSide::Left);
    put_it_out(&mut field, &context, toucher, None);

    let awaited = field
        .ball
        .awaiting_restart
        .expect("a throw-in is a restart somebody has to come and take");
    assert!(
        field.ball.current_owner.is_none(),
        "an out-of-play ball belongs to nobody until it is picked up"
    );

    let taker = field
        .players
        .iter()
        .find(|p| p.id == awaited.taker_id)
        .expect("the taker is on the pitch");
    assert!(
        (taker.position - awaited.spot).magnitude() > AwaitedRestart::REACH,
        "the taker was placed ON the ball — that is the teleport this \
         restart exists to remove"
    );
    assert_eq!(
        taker.side,
        Some(PlayerSide::Right),
        "and he is one of the side that gets the throw"
    );
}

/// …but a restart that never happens would stall the match, so the walk is
/// bounded. Past the patience window the taker is placed, exactly as he
/// always was — the teleport survives as the backstop, not the behaviour.
#[test]
fn a_taker_who_never_arrives_is_placed_rather_than_waited_for() {
    let (mut field, mut context) = kickoff();
    let toucher = outfielder(&field, PlayerSide::Left);
    put_it_out(&mut field, &context, toucher, None);
    let awaited = field.ball.awaiting_restart.expect("armed");
    // The throw is taken from the touchline whatever the ball does next —
    // the backstop consumes `take_from` first, so this is the placement,
    // not the run-out's resting place. With the run-out off there is no
    // second leg and `spot` is that same point.
    let throw_from = awaited.take_from.unwrap_or(awaited.spot);

    // Nobody moves. Run past the patience bound — which is no longer a
    // constant: the ball spends the first fraction of a second running out
    // of play, and `tick_run_out` re-derives the wait against the distance
    // the taker is left with once it stops.
    let mut events = EventCollection::with_capacity(4);
    let bound = AwaitedRestart::CEILING + AwaitedRestart::PATIENCE_TICKS;
    for _ in 0..bound {
        if field.ball.awaiting_restart.is_none() {
            break;
        }
        context.increment_time();
        let players = field.players.clone();
        field
            .ball
            .tick_awaited_restart(&mut context, &players, &mut events);
    }

    assert!(
        field.ball.awaiting_restart.is_none(),
        "the restart must resolve rather than hold the match up"
    );
    assert_eq!(field.ball.current_owner, Some(awaited.taker_id));
    assert_eq!(
        field.ball.pending_set_piece_teleport,
        Some((awaited.taker_id, throw_from)),
        "and the backstop is the placement it always was — on the line, \
         not out in the run-off where the ball came to rest"
    );
}

/// **The ball goes OUT, comes to rest out there, and then does not move
/// again** — and nothing may take it off the man it was awarded to at any
/// point.
///
/// The reported artefact is in the first tick: the award used to write the
/// ball 2 u back INSIDE the touchline and zero its velocity, so a ball
/// that had gone out of play stopped dead on the line. It now keeps the
/// pace it crossed with, runs across the run-off, and is stopped by the
/// hoardings — which is where a real one goes and where the thrower has to
/// go and get it.
#[test]
fn a_ball_put_out_runs_off_the_pitch_and_stays_there() {
    if !RunOff::armed() {
        // `OF_RUN_OUT=off` restores the snap onto the spot, which is the
        // behaviour this test exists to catch. Its own arm is
        // `run_out_tests::the_off_arm_still_places_the_ball_on_the_spot`.
        return;
    }
    let (mut field, mut context) = kickoff();
    let toucher = outfielder(&field, PlayerSide::Left);
    put_it_out(&mut field, &context, toucher, None);

    let mut events = EventCollection::with_capacity(4);
    let mut furthest = field.ball.position.y;
    let mut settled_at: Option<Vector3<f32>> = None;
    for _ in 0..300 {
        let before = field.ball.position;
        context.increment_time();
        let players = field.players.clone();
        field.ball.update_light(&mut context, &players, &mut events);
        let step = (field.ball.position - before).magnitude();
        assert!(
            step < 3.0,
            "the ball jumped {step:.1}u in one tick — a run-out is travel, not a teleport"
        );
        assert!(
            field.ball.current_owner.is_none(),
            "somebody claimed a ball that is out of play"
        );
        furthest = furthest.min(field.ball.position.y);
        if let Some(rest) = settled_at {
            assert!(
                (field.ball.position - rest).magnitude() < 1.0e-3,
                "the ball moved again after coming to rest"
            );
        } else if field
            .ball
            .awaiting_restart
            .is_some_and(|restart| restart.settled)
        {
            settled_at = Some(field.ball.position);
        }
    }

    let rest = settled_at.expect("the run-out has to finish inside three seconds");
    assert!(
        rest.y < 0.0,
        "the ball has to end up OFF the pitch, got y={:.1}",
        rest.y
    );
    assert!(
        furthest >= -RunOff::SIDE - 1.0e-3,
        "and the hoardings have to stop it, got y={furthest:.1} against a \
         perimeter at {:.1}",
        -RunOff::SIDE
    );
}

/// …while the throw itself is still taken from the touchline, where the
/// ball crossed. Law 15, and the reason the restart carries two points
/// rather than one.
///
/// Deliberately arm-agnostic: with the run-out off there is only one
/// point, and `spot` IS the touchline point, so the same assertions hold
/// against `take_from.unwrap_or(spot)` in both.
#[test]
fn the_throw_is_still_taken_from_the_point_it_crossed() {
    let (mut field, context) = kickoff();
    let toucher = outfielder(&field, PlayerSide::Left);
    put_it_out(&mut field, &context, toucher, None);

    let awaited = field.ball.awaiting_restart.expect("armed");
    let take_from = awaited.take_from.unwrap_or(awaited.spot);
    assert!(
        take_from.y > 0.0 && take_from.y < 8.0,
        "the throw is taken on the touchline, got y={:.1}",
        take_from.y
    );
    assert!(
        (take_from.x - 420.0).abs() < 8.0,
        "and at the point the ball crossed it, got x={:.1} against 420",
        take_from.x
    );
}

/// Drive the restart to the moment the taker actually has the ball, and
/// hand back his id. `None` if the walk timed out — the backstop places
/// him and the test wanted the real thing.
fn take_the_throw(field: &mut MatchField, context: &mut MatchContext) -> Option<u32> {
    let taker = field.ball.awaiting_restart?.taker_id;
    let mut events = EventCollection::with_capacity(4);
    let bound = AwaitedRestart::CEILING + AwaitedRestart::PATIENCE_TICKS;
    for _ in 0..bound {
        if field.ball.awaiting_restart.is_none() {
            break;
        }
        // Walk him onto the spot himself, one stride at a time, so the
        // restart resolves through the ARRIVAL rather than through the
        // patience backstop — the backstop skips the second leg and this
        // is a test about what happens once he is holding the ball.
        let spot = field.ball.awaiting_restart.map(|r| r.spot)?;
        if let Some(p) = field.players.iter_mut().find(|p| p.id == taker) {
            let gap = spot - p.position;
            let step = gap.magnitude().min(4.0);
            if step > 0.0 {
                p.position += gap.normalize() * step;
            }
        }
        context.increment_time();
        let players = field.players.clone();
        field
            .ball
            .tick_awaited_restart(context, &players, &mut events);
    }
    (field.ball.pending_set_piece_teleport.is_none()).then_some(taker)
}

/// **He picks it up.** A throw-in is taken by hand, and until this the
/// engine put the ball at the taker's feet and let him dribble it in —
/// measured at 99.7% of every throw-in in the match.
///
/// `held_in_hands` is what makes it a throw rather than a dribble: it is
/// read by the claim paths (nobody takes it off him), by the press (there
/// is nothing to close down yet) and by the viewer, which draws a ball at
/// carry height in a man's arms and one on the grass at his boots quite
/// differently.
#[test]
fn the_thrower_holds_the_ball_rather_than_standing_on_it() {
    if !ThrowIn::armed() {
        return;
    }
    let (mut field, mut context) = kickoff();
    let toucher = outfielder(&field, PlayerSide::Left);
    put_it_out(&mut field, &context, toucher, None);
    let taker = take_the_throw(&mut field, &mut context).expect("the taker reached the ball");

    assert_eq!(field.ball.current_owner, Some(taker));
    assert!(
        field.ball.held_in_hands,
        "a throw-in is taken with both hands — the ball is not at his feet"
    );
    assert_eq!(
        field.ball.throw_in_taker,
        Some(taker),
        "and the throw is his until somebody else plays it"
    );
}

/// **Law 15: he may not touch it again.**
///
/// This is the reported defect. The throw was an ordinary pass by an
/// ordinary carrier, so nothing stopped the thrower — the man nearest the
/// touchline by construction — running onto his own delivery, and measured
/// over 60 matches he was the FIRST player to touch it again on 100% of
/// the throws that were thrown at all.
///
/// The bar has to outlast the general self-recollect one, which lifts as
/// soon as the ball has gone five metres. A throw that has gone five
/// metres is precisely the one he must not chase.
#[test]
fn the_thrower_may_not_be_first_to_touch_his_own_throw() {
    if !ThrowIn::armed() {
        return;
    }
    let (mut field, mut context) = kickoff();
    let toucher = outfielder(&field, PlayerSide::Left);
    put_it_out(&mut field, &context, toucher, None);
    let taker = take_the_throw(&mut field, &mut context).expect("the taker reached the ball");

    // He throws it. `note_release` is what the pass handler calls, and it
    // is the whole of what arms the bar.
    let from = field.ball.position;
    let tick = context.current_tick();
    field.ball.current_tick_cached = tick;
    field.ball.note_release(taker, from, tick);
    field.ball.current_owner = None;

    // Ten metres down the line — twice the general bar's travel escape.
    field.ball.position = from + Vector3::new(80.0, 0.0, 0.0);
    assert_eq!(
        field.ball.blocked_recollect_player(),
        Some(taker),
        "the throw is still his: nobody else has played it, so he may not"
    );

    // …and a team-mate meets it. That is the moment the law lifts.
    let receiver = field
        .players
        .iter()
        .find(|p| p.side == Some(PlayerSide::Right) && p.id != taker)
        .map(|p| (p.id, p.team_id))
        .expect("the throwing side has ten other players");
    field
        .ball
        .record_touch(receiver.0, receiver.1, tick + 60, true);
    assert_eq!(
        field.ball.throw_in_taker, None,
        "somebody else is on the ball — the throw is over"
    );
    assert_eq!(
        field.ball.blocked_recollect_player(),
        None,
        "and the thrower is an ordinary player again"
    );
}

/// A throw nobody comes for must not bar its thrower forever. Every other
/// bar in the engine carries a ceiling for the same reason: no rule may
/// become the thing that stalls the match.
#[test]
fn the_second_touch_bar_expires_rather_than_deadlocking() {
    if !ThrowIn::armed() {
        return;
    }
    let (mut field, mut context) = kickoff();
    let toucher = outfielder(&field, PlayerSide::Left);
    put_it_out(&mut field, &context, toucher, None);
    let taker = take_the_throw(&mut field, &mut context).expect("the taker reached the ball");

    let from = field.ball.position;
    let tick = context.current_tick();
    field.ball.current_tick_cached = tick;
    field.ball.note_release(taker, from, tick);
    field.ball.current_owner = None;
    field.ball.position = from + Vector3::new(80.0, 0.0, 0.0);
    assert_eq!(field.ball.blocked_recollect_player(), Some(taker));

    // Ten seconds on, with nobody having gone near it.
    field.ball.current_tick_cached = tick + 1000;
    assert_eq!(
        field.ball.blocked_recollect_player(),
        None,
        "a ball nobody has come for in ten seconds is a loose ball again"
    );
}

/// The men sent to fetch a ball that went out stay on the fetch list, the
/// taker among them, and the list's claim is a claim like any other.
#[test]
fn the_fetch_list_does_not_hand_the_thrower_his_own_throw() {
    if !ThrowIn::armed() {
        return;
    }
    let (mut field, mut context) = kickoff();
    let toucher = outfielder(&field, PlayerSide::Left);
    put_it_out(&mut field, &context, toucher, None);
    let taker = take_the_throw(&mut field, &mut context).expect("the taker reached the ball");

    let at = field.get_player(taker).unwrap().position;
    let tick = context.current_tick();
    field.ball.note_release(taker, field.ball.position, tick);
    field.ball.current_owner = None;
    field.ball.current_tick_cached = tick + 4;
    field.ball.position = Vector3::new(at.x, at.y, 0.0);
    field.ball.velocity = Vector3::zeros();
    field.ball.flags.in_flight_state = 0;
    field.ball.take_ball_notified_players = vec![taker];
    let players = field.players.clone();
    let mut events = EventCollection::with_capacity(4);

    field.ball.try_notify_standing_ball(&players, &mut events);
    assert_eq!(field.ball.current_owner, None, "he claimed his own throw");

    field.ball.current_tick_cached = tick + 1000;
    field.ball.try_notify_standing_ball(&players, &mut events);
    assert_eq!(
        field.ball.current_owner,
        Some(taker),
        "once the bar has lifted the list may hand it to him"
    );
}
