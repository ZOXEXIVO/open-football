//! The early and late views of the run in Russia–Hungary. Inputs are
//! positions and velocities, never future tracks or recorded states.
use super::defender_behavior_tests::setup;
use crate::r#match::FootballEngine;
use crate::r#match::defenders::states::DefenderState;
use crate::r#match::defenders::states::pressing::DefenderPressingState;
use crate::r#match::engine::ball::ball::ShotTarget;
use crate::r#match::engine::teamplay::possession::TeamPossession;
use crate::r#match::events::EventCollection;
use crate::r#match::forwarders::states::ForwardState;
use crate::r#match::midfielders::states::MidfielderState;
use crate::r#match::player::state::PlayerState;
use crate::r#match::player::transition::TransitionSource;
use crate::r#match::shared_states::{ChallengeKind, TackleEngagement};
use crate::r#match::{
    DefenceRefreshInputs, DefensiveDuty, DefensivePlan, GameTickContext, MatchContext, MatchField,
    PlayerSide, StateProcessingContext, StateProcessingHandler,
};
use nalgebra::Vector3;

const TRAILER: u32 = 110;
const FIRST: u32 = 102;
const MARKER: u32 = 103;
const RUNNER: u32 = 210;
const BALL: u32 = 209;

fn assign(field: &MatchField, ctx: &mut MatchContext) {
    DefensivePlan::refresh(
        &mut ctx.defence_home,
        &mut ctx.defence_away,
        &DefenceRefreshInputs {
            field,
            possession_holder: field
                .ball
                .current_owner
                .and_then(|id| field.get_player(id))
                .map(|p| p.team_id)
                .or(Some(2)),
            home_team_id: 1,
            away_team_id: 2,
            home_keeper_voice: 0.5,
            away_keeper_voice: 0.5,
        },
    );
    ctx.record_plans();
}

fn situation(side: PlayerSide, later: bool) -> (MatchField, MatchContext) {
    let (mut f, mut c) = setup(side);
    let direction = -side.forward_dir_x();
    c.defence_home = DefensivePlan::idle();
    f.ball.kickoff_taker = None;
    f.ball.controlled_by = Some(BALL);
    f.ball.current_tick_cached = c.current_tick();
    for p in f.players.iter_mut() {
        let (x, y, pace, vx) = match (p.id, later) {
            (BALL, false) => (49.82, 32.36, 18.0, 27.12 / 4.32),
            (BALL, true) => (38.51, 32.51, 18.0, 27.12 / 4.32),
            (TRAILER, false) => (52.60, 32.49, 10.0, 6.0),
            (TRAILER, true) => (41.77, 32.41, 10.0, 6.0),
            (FIRST, false) => (45.18, 27.05, 16.0, 1.0),
            (FIRST, true) => (43.59, 27.19, 12.0, 1.0),
            (MARKER, false) => (39.08, 41.01, 17.0, 3.0),
            (MARKER, true) => (33.67, 40.95, 17.0, 3.0),
            (RUNNER, false) => (39.30, 42.11, 14.0, 3.0),
            (RUNNER, true) => (33.30, 41.51, 14.0, 3.0),
            _ => (83.0, 5.0, 14.0, 0.0),
        };
        p.position = Vector3::new(
            if side == PlayerSide::Left {
                x
            } else {
                105.0 - x
            },
            y,
            0.0,
        ) * 8.0;
        p.velocity = Vector3::new(direction * vx * 0.08, 0.0, 0.0);
        p.skills.physical.pace = pace;
        p.player_attributes.condition = 9500;
        p.adherence.place = 1.0;
    }
    f.ball.position = f.get_player(BALL).unwrap().position;
    // The carrier had paused. The nearest player is the incumbent.
    let carrier = f.get_player_mut(BALL).unwrap();
    let velocity = carrier.velocity;
    carrier.velocity = Vector3::zeros();
    assign(&f, &mut c);
    assert_eq!(c.defence_home.presser(), Some(TRAILER));
    assert_eq!(c.defence_home.duty_of(MARKER), DefensiveDuty::Mark(RUNNER));
    f.get_player_mut(BALL).unwrap().velocity = velocity;
    c.total_match_time += 250;
    f.ball.current_tick_cached = c.current_tick();
    (f, c)
}

#[test]
fn the_side_hands_a_losing_race_to_a_player_who_can_cut_across() {
    for side in [PlayerSide::Left, PlayerSide::Right] {
        for (later, expected) in [(false, FIRST), (true, MARKER)] {
            let (field, mut ctx) = situation(side, later);
            assign(&field, &mut ctx);
            let plan = &ctx.defence_home;
            assert_eq!(plan.presser(), Some(expected), "{side:?} later={later}");
            assert_eq!(plan.mark_of(expected), None);
            assert_eq!(plan.duty_of(TRAILER), DefensiveDuty::HoldZone);
            assert_eq!(
                field
                    .players
                    .iter()
                    .filter(|p| plan.duty_of(p.id) == DefensiveDuty::Press)
                    .count(),
                1
            );
        }
    }
}

#[test]
fn the_pressure_job_is_stable_when_a_teammate_is_only_a_step_quicker() {
    let (mut f, mut c) = situation(PlayerSide::Left, false);
    assign(&f, &mut c);
    assert_eq!(c.defence_home.presser(), Some(FIRST));
    let first = f.get_player(FIRST).unwrap();
    let (at, v, skills) = (first.position, first.velocity, first.skills);
    let alternative = f.get_player_mut(101).unwrap();
    alternative.position = at;
    alternative.position.y += 2.0;
    alternative.velocity = v;
    alternative.skills = skills;
    for _ in 0..5 {
        assign(&f, &mut c);
        assert_eq!(c.defence_home.presser(), Some(FIRST));
    }
    f.get_player_mut(101).unwrap().position = at;
    c.defence_home = DefensivePlan::idle();
    assign(&f, &mut c);
    assert_eq!(c.defence_home.presser(), Some(101));
    f.get_player_mut(101).unwrap().off_pitch = true;
    assign(&f, &mut c);
    assert_eq!(c.defence_home.presser(), Some(FIRST));
}

#[test]
fn the_current_carrier_controls_the_race_and_only_a_free_player_can_take_it() {
    let (mut f, mut c) = situation(PlayerSide::Left, false);
    let v = f.get_player(BALL).unwrap().velocity;
    f.get_player_mut(BALL).unwrap().velocity = -v;
    assign(&f, &mut c);
    assert_eq!(c.defence_home.presser(), Some(TRAILER));
    f.get_player_mut(BALL).unwrap().velocity = v;
    f.get_player_mut(FIRST).unwrap().tackle_cooldown = 200;
    f.get_player_mut(MARKER).unwrap().off_pitch = true;
    assign(&f, &mut c);
    assert_eq!(c.defence_home.presser(), Some(TRAILER));
    f.get_player_mut(FIRST).unwrap().tackle_cooldown = 0;
    assign(&f, &mut c);
    assert_eq!(c.defence_home.presser(), Some(FIRST));
    f.ball.current_owner = None;
    f.ball.controlled_by = None;
    f.ball.velocity = v;
    assign(&f, &mut c);
    assert_eq!(c.defence_home.carrier, None);
    f.ball.velocity = Vector3::zeros();
    f.ball.current_owner = Some(200);
    f.ball.held_in_hands = true;
    assign(&f, &mut c);
    assert_eq!(c.defence_home.presser(), None);
    f.ball.held_in_hands = false;
    f.ball.current_owner = Some(RUNNER);
    f.ball.controlled_by = Some(RUNNER);
    f.ball.position = f.get_player(RUNNER).unwrap().position;
    assign(&f, &mut c);
    assert_eq!(c.defence_home.carrier, Some(RUNNER));
}

#[test]
fn the_moving_carrier_can_be_met_from_behind_or_at_an_angle() {
    let (mut f, mut c) = situation(PlayerSide::Left, false);
    let at = f.get_player(BALL).unwrap().position;
    let trailer = f.get_player_mut(TRAILER).unwrap();
    trailer.skills.physical.pace = 20.0;
    trailer.player_attributes.condition = 10000;
    trailer.velocity.x = -0.61;
    trailer.position = at + Vector3::x() * 20.0;
    assign(&f, &mut c);
    assert_eq!(c.defence_home.presser(), Some(TRAILER));
    let trailer = f.get_player_mut(TRAILER).unwrap();
    trailer.player_attributes.condition = 1500;
    trailer.velocity.x = 0.25;
    assign(&f, &mut c);
    assert_eq!(c.defence_home.presser(), Some(FIRST));
    // The carrier cuts toward the other flank.
    f.get_player_mut(BALL).unwrap().velocity = Vector3::new(-0.15, 0.5, 0.0);
    f.get_player_mut(TRAILER).unwrap().off_pitch = true;
    f.get_player_mut(MARKER).unwrap().position = at + Vector3::new(-12.0, 65.0, 0.0);
    assign(&f, &mut c);
    assert_eq!(c.defence_home.presser(), Some(MARKER));
}

#[test]
fn no_meeting_outside_the_pitch_or_before_a_player_can_turn() {
    let (mut f, mut c) = situation(PlayerSide::Left, true);
    f.get_player_mut(BALL).unwrap().position.x = 5.0;
    f.get_player_mut(TRAILER).unwrap().position.x = 32.0;
    f.get_player_mut(MARKER).unwrap().position.x = 5.0;
    assign(&f, &mut c);
    assert_eq!(c.defence_home.presser(), Some(TRAILER));
    let (mut f, mut c) = situation(PlayerSide::Left, true);
    let marker = f.get_player_mut(MARKER).unwrap();
    marker.adherence.place = 0.5;
    marker.velocity.y = 0.48;
    assign(&f, &mut c);
    assert_eq!(c.defence_home.presser(), Some(TRAILER));
    let marker = f.get_player_mut(MARKER).unwrap();
    marker.velocity.y = 0.0;
    marker.adherence.place = 1.0;
    assign(&f, &mut c);
    assert_eq!(c.defence_home.presser(), Some(MARKER));
}

#[test]
fn a_new_closer_frees_his_runner_for_a_team_mate() {
    let (mut field, mut ctx) = situation(PlayerSide::Left, true);
    let runner = field.get_player(RUNNER).unwrap().position;
    let next = field.get_player_mut(104).unwrap();
    next.position = runner + Vector3::y() * 40.0;
    next.tackle_cooldown = 200;
    assign(&field, &mut ctx);
    assert_eq!(ctx.defence_home.presser(), Some(MARKER));
    assert_eq!(ctx.defence_home.mark_of(104), Some(RUNNER));
    assert_eq!(ctx.defence_home.cover(), Some(FIRST));
}

fn tick_player(field: &mut MatchField, ctx: &MatchContext, id: u32) {
    let inputs = GameTickContext::new(field, &ctx.players);
    let i = field.players.iter().position(|p| p.id == id).unwrap();
    let mut events = EventCollection::with_capacity(8);
    let p = &mut field.players[i];
    let start = p.position;
    p.update(i, ctx, &inputs, &mut events);
    assert!(
        (p.position - start - p.velocity).norm() < 0.001,
        "double movement for {id}"
    );
}

#[test]
fn the_marker_takes_the_new_line_before_the_shot() {
    for side in [PlayerSide::Left, PlayerSide::Right] {
        let (mut f, mut c) = situation(side, true);
        let marker = f.get_player_mut(MARKER).unwrap();
        marker.transition_to(
            PlayerState::Defender(DefenderState::Marking),
            TransitionSource::Handler,
        );
        marker.in_state_time = 30;
        let start = marker.position;
        assign(&f, &mut c);
        assert_eq!(c.defence_home.presser(), Some(MARKER));
        let mut closest = f32::MAX;
        for i in 0..110 {
            if i % 5 == 0 {
                assign(&f, &mut c);
            }
            if i == 1 {
                let tick = GameTickContext::new(&f, &c.players);
                let input = player_read(&f, &c, &tick, MARKER);
                let request = DefenderPressingState::default().velocity(&input).unwrap();
                assert!(request.y < 0.0, "still steering toward the old runner");
            }
            tick_player(&mut f, &c, MARKER);
            let player = f.get_player_mut(MARKER).unwrap();
            if i == 0 {
                assert!(player.state.is_challenging(), "{:?}", player.state);
            }
            if i == 10 {
                assert!(player.velocity.y < 0.0, "not turning across the carry");
            }
            let before = player.position;
            player.move_to();
            assert!((player.position - before - player.velocity).norm() < 0.001);
            let at = player.position;
            let owner = f.get_player_mut(BALL).unwrap();
            owner.position += 2.0 * owner.velocity;
            f.ball.position = owner.position;
            closest = closest.min((at - f.ball.position).norm());
            c.total_match_time += 20;
            f.ball.current_tick_cached = c.current_tick();
            if closest <= TackleEngagement::COMMIT {
                break;
            }
        }
        let marker = f.get_player(MARKER).unwrap();
        assert_eq!(f.ball.current_owner, Some(BALL));
        assert!(marker.can_attempt_tackle());
        assert!(
            marker.position.y < start.y - 30.0,
            "still parallel to the marked runner"
        );
        assert!(
            closest <= TackleEngagement::COMMIT,
            "{side:?} only reached {} m",
            closest / 8.0
        );
    }
}

fn player_read<'a>(
    f: &'a MatchField,
    c: &'a MatchContext,
    tick: &'a GameTickContext,
    id: u32,
) -> StateProcessingContext<'a> {
    let player = f.get_player(id).unwrap();
    StateProcessingContext {
        player,
        context: c,
        tick_context: tick,
        in_state_time: player.in_state_time,
    }
}

#[test]
fn the_reading_delay_expires_once_even_as_the_plan_refreshes() {
    for old in [
        DefenderState::Marking,
        DefenderState::Covering,
        DefenderState::HoldingLine,
        DefenderState::Returning,
        DefenderState::TrackingBack,
    ] {
        let (mut f, mut c) = situation(PlayerSide::Left, true);
        let marker = f.get_player_mut(MARKER).unwrap();
        marker.transition_to(PlayerState::Defender(old), TransitionSource::Handler);
        marker.in_state_time = 30;
        marker.adherence.place = 0.91;
        let delay = marker.adherence.job_latency();
        assert!(delay > 10);
        assign(&f, &mut c);
        assert_eq!(c.defence_home.presser(), Some(MARKER));
        let duty = |f: &MatchField, c: &MatchContext| {
            let tick = GameTickContext::new(f, &c.players);
            player_read(f, c, &tick, MARKER).team().my_duty()
        };
        assert_eq!(duty(&f, &c), DefensiveDuty::Mark(RUNNER));
        c.total_match_time += 100;
        f.ball.current_tick_cached = c.current_tick();
        assign(&f, &mut c);
        assert_eq!(duty(&f, &c), DefensiveDuty::Mark(RUNNER));
        c.total_match_time += (delay - 10) * 10;
        f.ball.current_tick_cached = c.current_tick();
        assert_eq!(duty(&f, &c), DefensiveDuty::Press);
        tick_player(&mut f, &c, MARKER);
        let p = f.get_player(MARKER).unwrap();
        assert!(p.state.is_challenging(), "{old:?} -> {:?}", p.state);
    }
}

#[test]
fn the_handover_reaches_all_three_outfield_roles_in_either_direction() {
    for side in [PlayerSide::Left, PlayerSide::Right] {
        for (id, old) in [
            (MARKER, PlayerState::Defender(DefenderState::Marking)),
            (106, PlayerState::Midfielder(MidfielderState::Guarding)),
            (109, PlayerState::Forward(ForwardState::Returning)),
        ] {
            let (mut f, mut c) = situation(side, true);
            let marker = f.get_player_mut(MARKER).unwrap();
            let (at, v, skills) = (marker.position, marker.velocity, marker.skills);
            marker.off_pitch = id != MARKER;
            let p = f.get_player_mut(id).unwrap();
            p.position = at;
            p.velocity = v;
            p.skills = skills;
            // Moments ago he was locally closing. He lost that licence
            // and then read a fresh team instruction to go straight back.
            let pressing = match old {
                PlayerState::Defender(_) => PlayerState::Defender(DefenderState::Pressing),
                PlayerState::Midfielder(_) => PlayerState::Midfielder(MidfielderState::Pressing),
                PlayerState::Forward(_) => PlayerState::Forward(ForwardState::Pressing),
                _ => unreachable!(),
            };
            p.transition_to(pressing, TransitionSource::Handler);
            p.transition_to(old, TransitionSource::Handler);
            p.in_state_time = 2;
            assign(&f, &mut c);
            assert_eq!(c.defence_home.presser(), Some(id));
            for i in 0..15 {
                tick_player(&mut f, &c, id);
                let p = f.get_player_mut(id).unwrap();
                assert!(
                    p.state.is_challenging(),
                    "{old:?} tick {i} -> {:?}",
                    p.state
                );
                p.move_to();
                c.total_match_time += 20;
                f.ball.current_tick_cached = c.current_tick();
            }
            let p = f.get_player(id).unwrap();
            assert!(p.position.y < at.y - 1.0, "{old:?} still parallel");
            assert!(p.can_attempt_tackle());
        }
    }
}

#[test]
fn the_old_run_does_not_outlive_a_release_or_a_change_of_side() {
    for (owner, shot) in [(None, false), (None, true), (Some(104), false)] {
        let (mut f, mut c) = situation(PlayerSide::Left, true);
        assign(&f, &mut c);
        assert_eq!(c.defence_home.presser(), Some(MARKER));
        let marker = f.get_player_mut(MARKER).unwrap();
        marker.transition_to(
            PlayerState::Defender(DefenderState::Pressing),
            TransitionSource::Handler,
        );
        marker.in_state_time = 20;
        f.ball.current_owner = owner;
        f.ball.controlled_by = owner;
        f.ball.velocity = Vector3::new(-1.3, 0.2, 0.0);
        f.ball.position += 12.0 * f.ball.velocity;
        // Keep the receiver nearby so moving the old carrier alone
        // cannot flip the loose-ball possession election.
        f.get_player_mut(208).unwrap().position = f.ball.position + Vector3::y() * 4.0;
        if !shot && owner.is_none() {
            f.ball.pass_target_player_id = Some(208);
        }
        if shot {
            f.ball.cached_shot_target = Some(ShotTarget {
                goal_line_y: 275.0,
                goal_line_z: 2.0,
                defending_side: PlayerSide::Left,
                save_rolled: false,
                block_rolled: false,
                blocked_by: None,
                deflected: false,
                shooter_threat: 0.5,
                struck_from: f.ball.position,
                seen_from: f.ball.position,
            });
        }
        let tick = GameTickContext::new(&f, &c.players);
        let input = player_read(&f, &c, &tick, MARKER);
        assert!(input.players().opponents().with_ball().next().is_none());
        let target = input.team().my_duty_anchor();
        assert_eq!(target, owner.is_none().then_some(f.ball.position));
        f.get_player_mut(BALL).unwrap().position.y += 150.0;
        let tick = GameTickContext::new(&f, &c.players);
        let input = player_read(&f, &c, &tick, MARKER);
        assert_eq!(input.team().my_duty_anchor(), target);
        assign(&f, &mut c);
        assert_eq!(c.defence_home.carrier, None);
        tick_player(&mut f, &c, MARKER);
        assert!(f.get_player(MARKER).unwrap().can_attempt_tackle());
        assert_eq!(f.ball.current_owner, owner);
    }
}

#[test]
fn the_next_closer_takes_over_only_when_the_carrier_escapes() {
    for side in [PlayerSide::Left, PlayerSide::Right] {
        let (mut f, mut c) = situation(side, false);
        let at = f.get_player(BALL).unwrap().position;
        let p = f.get_player_mut(TRAILER).unwrap();
        p.position = at - side.forward_dir_x() * 17.0 * Vector3::x();
        p.transition_to(
            PlayerState::Forward(ForwardState::Jockeying),
            TransitionSource::Handler,
        );
        p.start_tackle_cooldown();
        assign(&f, &mut c);
        assert_eq!(c.defence_home.presser(), Some(TRAILER));
        let p = f.get_player_mut(TRAILER).unwrap();
        p.position = at + side.forward_dir_x() * 17.0 * Vector3::x();
        assign(&f, &mut c);
        assert_eq!(c.defence_home.presser(), Some(FIRST));
        f.get_player_mut(FIRST)
            .unwrap()
            .on_challenge_missed(ChallengeKind::Slide);
        assign(&f, &mut c);
        assert_ne!(c.defence_home.presser(), Some(FIRST));
        tick_player(&mut f, &c, FIRST);
        assert_eq!(f.get_player(FIRST).unwrap().state, PlayerState::Recovering);
        assert_eq!(f.ball.current_owner, Some(BALL));
    }
}

#[test]
fn a_box_mark_breaks_only_when_it_is_needed_to_meet_the_run() {
    let (mut f, mut c) = situation(PlayerSide::Left, true);
    // Bring the whole situation close enough to put the runner in the area.
    for p in f.players.iter_mut() {
        p.position.x -= 150.0;
    }
    f.ball.position = f.get_player(BALL).unwrap().position;
    let marker = f.get_player(MARKER).unwrap();
    let (at, v, skills) = (marker.position, marker.velocity, marker.skills);
    let alternative = f.get_player_mut(104).unwrap();
    alternative.position = at + Vector3::y() * 2.0;
    alternative.velocity = v;
    alternative.skills = skills;
    assert!(
        c.penalty_area(true)
            .contains(&f.get_player(RUNNER).unwrap().position)
    );
    assign(&f, &mut c);
    assert_eq!(c.defence_home.presser(), Some(104));
    assert_eq!(c.defence_home.mark_of(MARKER), Some(RUNNER));
    f.get_player_mut(104).unwrap().transition_to(
        PlayerState::Defender(DefenderState::Heading),
        TransitionSource::Handler,
    );
    assign(&f, &mut c);
    assert_eq!(c.defence_home.presser(), Some(MARKER));
    assert_eq!(c.defence_home.mark_of(104), Some(RUNNER));
}

#[test]
fn a_turnover_after_the_last_player_read_uses_the_new_owner_on_the_first_refresh() {
    let (mut f, mut c) = situation(PlayerSide::Left, false);
    f.ball.current_owner = Some(TRAILER);
    f.ball.controlled_by = Some(TRAILER);
    let stale = TeamPossession::read(&f);
    assert_eq!(stale.holder(), Some(1));
    f.ball.current_owner = Some(BALL);
    f.ball.controlled_by = Some(BALL);
    FootballEngine::<840, 545>::refresh_tactical_states(&mut f, &mut c, stale, 10);
    assert_eq!(c.defence_home.carrier, Some(BALL));
    assert_eq!(c.defence_home.presser(), Some(FIRST));
    assert_eq!(c.defence_away.presser(), None);
}

#[test]
fn the_first_decision_after_a_light_tick_uses_the_refresh_clock() {
    let (mut f, mut c) = situation(PlayerSide::Left, true);
    let p = f.get_player_mut(MARKER).unwrap();
    p.transition_to(
        PlayerState::Defender(DefenderState::Pressing),
        TransitionSource::Handler,
    );
    p.transition_to(
        PlayerState::Defender(DefenderState::Marking),
        TransitionSource::Handler,
    );
    p.in_state_time = 2;
    let possession = TeamPossession::read(&f);
    f.ball.current_tick_cached = c.current_tick() - 1;
    FootballEngine::<840, 545>::refresh_tactical_states(&mut f, &mut c, possession, 25);
    assert_eq!(c.defence_home.presser(), Some(MARKER));
    // The full tactical pass also recalculates adherence. Read the
    // assignment on the first full tick following that personal delay.
    let delay = f.get_player(MARKER).unwrap().adherence.job_latency();
    c.total_match_time += 10 * (delay + 1);
    let read_tick = c.current_tick() - delay;
    assert!(c.defence_home.new_pressure(MARKER, BALL, read_tick));
    tick_player(&mut f, &c, MARKER);
    assert!(f.get_player(MARKER).unwrap().state.is_challenging());
    assert!(!c.defence_home.new_pressure(MARKER, BALL, read_tick + 1));
}
