//! Small, mirrored passages of play. Watch the real tick drivers before
//! quantization, independently of event logging and position sampling.
use super::goal_celebration_tests::squad;
use super::recording_globals::RecordingGlobals;
use crate::r#match::engine::ball::ball::contest::body::KeeperBody;
use crate::r#match::engine::ball::ball::{KeeperClaimCall, KeeperResult};
use crate::r#match::engine::engine::FootballEngine;
use crate::r#match::engine::field::ResetReason;
use crate::r#match::engine::result::Score;
use crate::r#match::events::{EventCollection, EventDispatcher};
use crate::r#match::goalkeepers::states::shared::KeeperAerialClaim;
use crate::r#match::goalkeepers::states::state::GoalkeeperState;
use crate::r#match::player::keeper_motion::{KeeperAction, KeeperActionKind, KeeperIntent};
use crate::r#match::player::state::PlayerState;
use crate::r#match::player::strategies::passing::CrossType;
use crate::r#match::player::transition::TransitionSource;
use crate::r#match::result::{RecordingScope, ResultPositionDataItem};
use crate::r#match::{
    ClaimIntent, ClaimOutcome, GameTickContext, MatchContext, MatchField, MatchPlayerCollection,
    MatchRng, PlayerSide, ResultMatchPositionData, ShotTarget, StateProcessingContext,
};
use crate::{MatchRuntime, PlayerPositionType};
use nalgebra::Vector3;
use std::env::var;
use std::fs::write;
use std::path::PathBuf;

type Engine = FootballEngine<840, 545>;
const START: u64 = 270_540;
const Y: f32 = 279.0;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Play {
    Open,
    Turn,
    Retreat,
    Deflection,
    Cross,
    Overhead,
    Shot,
    Quiet,
    Scoop,
    Punch,
    Miss,
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct Frame {
    ms: u64,
    at: Vector3<f32>,
    velocity: Vector3<f32>,
    facing: Vector3<f32>,
    rise: f32,
    action: Option<KeeperAction>,
    state: PlayerState,
    ball: Vector3<f32>,
    held: bool,
    touched: bool,
    result: Option<KeeperResult>,
    saves: u16,
}

impl Play {
    const ALL: [Self; 9] = [
        Self::Retreat,
        Self::Deflection,
        Self::Cross,
        Self::Overhead,
        Self::Shot,
        Self::Quiet,
        Self::Scoop,
        Self::Punch,
        Self::Miss,
    ];

    fn trace(self, side: PlayerSide, data: &mut ResultMatchPositionData) -> Vec<Frame> {
        let home = squad(1, 100);
        let away = squad(2, 200);
        let players = MatchPlayerCollection::from_squads(&home, &away);
        let mut field = MatchField::new(840, 545, home, away);
        let mut context = MatchContext::new(&field, players, Score::new(1, 2), false, false);
        context.total_match_time = if self == Self::Overhead {
            270_570
        } else {
            START
        };
        context.rng = MatchRng::from_seed(1703);
        let keeper = if side == PlayerSide::Right { 200 } else { 100 };
        let direction = side.forward_dir_x();
        let point = |depth, y, z| Vector3::new(side.own_goal_x(840.0) + direction * depth, y, z);
        for (i, p) in field.players.iter_mut().enumerate() {
            p.velocity = Vector3::zeros();
            if p.id == keeper {
                p.position = point(62.0, Y, 0.0);
                p.transition_to(
                    PlayerState::Goalkeeper(GoalkeeperState::Standing),
                    TransitionSource::Reset,
                );
                if self == Self::Turn {
                    p.keeper_motion.as_mut().unwrap().facing *= -1.0;
                }
                if self == Self::Overhead {
                    // With less spring the ball descends into reach after his apex.
                    p.skills.physical.jumping = 1.0;
                }
                if self == Self::Retreat {
                    p.velocity.x = -direction * 0.22;
                }
            } else {
                p.position = point(370.0 + (i % 5) as f32 * 25.0, 40.0 + i as f32 * 20.0, 0.0);
            }
        }
        let ball = &mut field.ball;
        ball.current_owner = None;
        ball.previous_owner = Some(if keeper == 200 { 101 } else { 201 });
        ball.kickoff_taker = None;
        ball.pass_target_player_id = None;
        ball.velocity = Vector3::zeros();
        match self {
            Self::Open | Self::Turn => ball.position = point(110.0, Y, 0.11),
            Self::Retreat => ball.position = point(20.0, Y + 22.0, 0.11),
            Self::Deflection => ball.position = point(115.0, Y, 0.11),
            Self::Quiet => ball.position = point(440.0, Y, 0.11),
            Self::Scoop => {
                ball.position = point(84.0, Y, 0.11);
                ball.velocity.x = -direction * 0.25;
            }
            Self::Cross | Self::Overhead | Self::Punch | Self::Miss => {
                ball.position = point(86.0, Y + 19.2, 4.25);
                ball.velocity = Vector3::new(-direction * 0.64, -0.512, 0.0);
                ball.pending_cross_type = Some(CrossType::FloatedFarPost);
                ball.pending_pass_was_cross = true;
                ball.flags.in_flight_state = 95;
            }
            Self::Shot => {
                let from = point(155.0, Y - 17.0, 0.3);
                ball.position = from;
                ball.velocity = Vector3::new(-direction * 2.45, 0.0, 0.021);
                ball.flags.in_flight_state = 140;
                ball.cached_shot_target = Some(ShotTarget {
                    goal_line_y: Y - 17.0,
                    goal_line_z: 0.6,
                    defending_side: side,
                    save_rolled: false,
                    block_rolled: true,
                    blocked_by: None,
                    deflected: false,
                    shooter_threat: 0.45,
                    struck_from: from,
                    seen_from: from,
                });
            }
        }
        let mut ticks = GameTickContext::new(&field, &context.players);
        let mut events = EventCollection::with_capacity(10);
        let mut frames = Vec::new();
        let mut last_touch = false;
        let mut reserved = false;
        for i in 0..if self == Self::Deflection { 320 } else { 240 } {
            let ms = context.total_match_time;
            if self == Self::Deflection && i == 52 {
                field.ball.position = point(35.0, Y + 12.0, 0.11);
                field.ball.velocity = Vector3::new(-direction * 0.04, 0.0, 0.0);
            }
            if self == Self::Punch || self == Self::Miss {
                let p = field.players.iter_mut().find(|p| p.id == keeper).unwrap();
                if p.claim_intent.is_some() {
                    p.claim_intent = Some(ClaimIntent::Punch);
                    if self == Self::Punch && !reserved {
                        // Start with an awarded contest. The keeper still has to reach it.
                        field.ball.keeper_claim = Some(KeeperClaimCall {
                            keeper_id: keeper,
                            outcome: ClaimOutcome::Punched,
                        });
                        field.ball.aerial_contest_winner = Some(keeper);
                        reserved = true;
                    }
                }
                if self == Self::Miss && !reserved && p.height > 0.12 {
                    reserved = true;
                    field.ball.velocity.y = -1.6;
                }
            }
            if i % 2 == 0 {
                Engine::game_tick_inner(&mut field, &mut context, data, &mut ticks, &mut events);
            } else {
                Engine::game_tick_light(&mut field, &mut context, data, &mut ticks, &mut events);
            }
            let p = field.get_player(keeper).unwrap();
            let held = field.ball.held_in_hands && field.ball.current_owner == Some(keeper);
            let touching = held || field.ball.last_touch_player_id == Some(keeper);
            frames.push(Frame {
                ms,
                at: p.recorded_position(),
                velocity: p.velocity,
                facing: p.keeper_motion.unwrap().facing,
                rise: p.vertical_speed,
                action: p.keeper_motion.unwrap().action,
                state: p.state,
                ball: field.ball.position,
                held,
                touched: touching && !last_touch,
                result: field
                    .ball
                    .keeper_contacts
                    .iter()
                    .find(|t| t.id == keeper)
                    .map(|t| t.result),
                saves: p.statistics.saves,
            });
            last_touch = touching;
            Engine::write_match_positions(&mut field, ms, data);
            context.increment_time();
        }
        frames
    }
}

#[test]
fn keeper_orientation_follows_the_assignment_and_the_end() {
    let mut field = MatchField::new(840, 545, squad(1, 100), squad(2, 200));
    let check = |field: &MatchField, id, dir| {
        let p = field.get_player(id).unwrap();
        let m = p.keeper_motion.unwrap();
        assert_eq!(m.facing, Vector3::x() * dir);
        assert_eq!(m.support.abs(), 1);
        assert_eq!(m.intent, KeeperIntent::Set);
        assert_eq!(m.stand_off, None);
    };
    check(&field, 100, 1.0);
    check(&field, 200, -1.0);
    let p = field.get_player_mut(100).unwrap();
    p.velocity = Vector3::zeros();
    p.keeper_motion.as_mut().unwrap().facing = Vector3::y();
    p.keeper_motion.as_mut().unwrap().stand_off = Some((201, 60.));
    p.move_to();
    assert_eq!(p.keeper_motion.unwrap().facing, Vector3::y());
    field.reset_players_positions(ResetReason::Restart { keep: None });
    check(&field, 100, 1.0);
    field
        .get_player_mut(100)
        .unwrap()
        .keeper_motion
        .as_mut()
        .unwrap()
        .stand_off = Some((201, 60.));
    field.swap_squads();
    check(&field, 100, -1.0);
    check(&field, 200, 1.0);
    let mut sub = field.get_player(102).unwrap().clone();
    sub.id = 150;
    field.substitutes.push(sub);
    assert!(field.substitute_player(100, 150, None));
    check(&field, 150, -1.0);
    field
        .get_player_mut(150)
        .unwrap()
        .take_position(PlayerPositionType::DefenderLeft);
    let p = field.get_player_mut(101).unwrap();
    assert!(p.keeper_motion.is_none());
    let start = p.position;
    p.velocity = Vector3::new(0.1, 0.2, 0.0);
    p.move_to();
    assert_eq!(p.position, start + p.velocity);
    p.take_position(PlayerPositionType::Goalkeeper);
    check(&field, 101, -1.0);
    assert!(field.get_player(150).unwrap().keeper_motion.is_none());
}

#[test]
fn mirrored_keeper_traces_repeat_without_recording() {
    for play in Play::ALL {
        for side in [PlayerSide::Left, PlayerSide::Right] {
            let trace = || play.trace(side, &mut ResultMatchPositionData::empty());
            let frames = trace();
            let again = trace();
            for (a, b) in frames.iter().zip(&again) {
                assert_eq!(a, b, "{play:?} {side:?}");
            }
            let mut states: Vec<_> = frames.iter().map(|f| f.state).collect();
            states.dedup();
            let acted = |state| states.contains(&PlayerState::Goalkeeper(state));
            match play {
                Play::Shot => {
                    assert!(acted(GoalkeeperState::Diving));
                    assert_eq!(frames.last().unwrap().saves, 1);
                }
                Play::Cross | Play::Overhead => {
                    assert!(acted(GoalkeeperState::Jumping));
                    assert!(frames.iter().any(|f| f.held));
                }
                Play::Open | Play::Turn | Play::Retreat | Play::Deflection | Play::Scoop => {
                    assert!(
                        frames.iter().any(|f| f.held),
                        "{play:?} {side:?} {states:?}"
                    )
                }
                Play::Punch => assert!(acted(GoalkeeperState::Punching), "{states:?}"),
                Play::Miss => {
                    assert!(acted(GoalkeeperState::Jumping) && !frames.iter().any(|f| f.touched))
                }
                Play::Quiet => assert!(!frames.iter().any(|f| f.touched)),
            }
            println!(
                "{play:?} {side:?}: {states:?} touched {:?} apex {:.3} saves {}",
                frames
                    .iter()
                    .filter(|f| f.touched)
                    .map(|f| f.ms)
                    .collect::<Vec<_>>(),
                frames.iter().map(|f| f.at.z).fold(0.0, f32::max),
                frames.last().unwrap().saves
            );
        }
    }
}

#[test]
fn keeper_200_cross_over_the_apex() {
    let frames = Play::Overhead.trace(PlayerSide::Right, &mut ResultMatchPositionData::empty());
    let apex = frames
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.at.z.total_cmp(&b.1.at.z))
        .unwrap()
        .0;
    for frame in frames.iter().take(85).step_by(3) {
        println!(
            "{} {:?} {:?} {:?} {:?}",
            frame.ms, frame.at, frame.velocity, frame.ball, frame.state
        );
    }
    assert!(frames[apex].at.z > 0.1);
    let contact = frames.iter().position(|f| f.held).expect("caught");
    assert!(contact > apex + 1, "contact {contact}, apex {apex}");
    let span = (contact - apex - 1).min(6);
    let before = frames[apex].at.xy() - frames[apex - span].at.xy();
    let after = frames[apex + span].at.xy() - frames[apex].at.xy();
    assert!(before.norm() > 0.001 && (after - before).norm() < 0.001);
    println!(
        "apex {}: {before:?} -> {after:?}, catch {}",
        frames[apex].ms, frames[contact].ms
    );
}

#[test]
#[ignore = "writes replay inputs and raw traces to MATCH_KEEPER_REVIEW"]
fn export_keeper_review() {
    let dir = PathBuf::from(var("MATCH_KEEPER_REVIEW").unwrap());
    for play in Play::ALL {
        let mut data = ResultMatchPositionData::new_with_tracking();
        let frames = play.trace(PlayerSide::Right, &mut data);
        write(
            dir.join(format!("{play:?}.json")),
            serde_json::to_vec(&data).unwrap(),
        )
        .unwrap();
        write(dir.join(format!("{play:?}.txt")), format!("{frames:#?}")).unwrap();
    }
}

#[test]
#[ignore = "plays seeded matches and exports replays under MATCH_KEEPER_REVIEW"]
fn keeper_match_review() {
    let dir = PathBuf::from(var("MATCH_KEEPER_REVIEW").unwrap());
    let _guard = RecordingGlobals::lock();
    let previous = (MatchRuntime::recording_scope(), MatchRuntime::events_mode());
    let home = squad(1, 100);
    let away = squad(2, 200);
    let mut baseline = None;
    let mut full: Option<ResultMatchPositionData> = None;
    let check = |original: &[ResultPositionDataItem], captured: &[ResultPositionDataItem]| {
        for point in captured {
            let at = original
                .binary_search_by_key(&point.timestamp, |p| p.timestamp)
                .unwrap();
            assert_eq!(
                point.position, original[at].position,
                "at {}",
                point.timestamp
            );
        }
    };
    for (record, scope) in [
        (true, RecordingScope::Full),
        (true, RecordingScope::Goals),
        (false, RecordingScope::Full),
    ] {
        for events in [false, true] {
            MatchRuntime::set_recording_scope(scope);
            MatchRuntime::set_events_mode(events);
            let result =
                Engine::play_seeded(home.clone(), away.clone(), record, false, false, Some(1703));
            MatchRuntime::set_recording_scope(previous.0);
            MatchRuntime::set_events_mode(previous.1);
            let mut stats: Vec<_> = result
                .player_stats
                .iter()
                .map(|(id, line)| (*id, format!("{line:?}")))
                .collect();
            stats.sort_by_key(|s| s.0);
            let outcome = (format!("{:?}", result.score), stats);
            let data = &result.position_data;
            println!(
                "{scope:?} capture={record}, events={events}: {} ball samples, {} events",
                data.ball_track().len(),
                data.match_events().len()
            );
            assert_eq!(data.ball_track().is_empty(), !record);
            assert_eq!(data.is_tracking_events(), record && events);
            if record && let Some(ref reference) = full {
                check(reference.ball_track(), data.ball_track());
                for id in result.player_stats.keys() {
                    if let Some(track) = data.player_track(*id) {
                        check(reference.player_track(*id).unwrap(), track);
                    }
                }
            }
            assert_eq!(baseline.get_or_insert_with(|| outcome.clone()), &outcome);
            if events || !record {
                continue;
            }
            for (i, chunk) in result
                .position_data
                .split_into_chunks(300_000)
                .into_iter()
                .enumerate()
            {
                if chunk.max_timestamp() > 0 {
                    write(
                        dir.join(format!("{scope:?}-{i}.json")),
                        serde_json::to_vec(&chunk).unwrap(),
                    )
                    .unwrap();
                }
            }
            if scope == RecordingScope::Full {
                full = Some(result.position_data);
            }
        }
    }
}

#[test]
fn keeper_brakes_once_after_a_deflection_behind_the_shoulder() {
    for side in [PlayerSide::Left, PlayerSide::Right] {
        let frames = Play::Deflection.trace(side, &mut ResultMatchPositionData::empty());
        let signed = |f: &Frame| f.velocity.x * side.forward_dir_x();
        assert!(signed(&frames[51]) > 0.16);
        assert!(signed(&frames[52]) > 0.0);
        let mut returning = false;
        for f in frames[52..].iter().take_while(|f| !f.held) {
            returning |= signed(f) < -0.16;
            if returning {
                assert!(signed(f) < 0.16, "{f:?}");
            }
            if f.velocity.norm() > 0.16 {
                assert!(f.facing.dot(&f.velocity) > 0.0, "{f:?}");
            }
            assert!((f.at.x - side.own_goal_x(840.0)).abs() <= 120.0);
        }
        assert!(returning && frames.iter().any(|f| f.held));
    }
}

#[test]
fn six_metres_cost_more_when_the_keeper_has_to_turn() {
    for side in [PlayerSide::Left, PlayerSide::Right] {
        let run = |play: Play| {
            let frames = play.trace(side, &mut ResultMatchPositionData::empty());
            let mut running = 0;
            for (i, f) in frames.iter().enumerate() {
                if f.held {
                    assert!(running > 20);
                    return i;
                }
                if i > 0 {
                    assert!(frames[i - 1].facing.dot(&f.facing) > 0.98);
                }
                if f.velocity.norm() > 0.16 {
                    assert!(f.velocity.dot(&f.facing) > 0.0, "{f:?}");
                    running += 1;
                }
            }
            panic!("no interception: {play:?} {:?}", frames.last());
        };
        let open = run(Play::Open);
        let turn = run(Play::Turn);
        assert!(turn > open, "{turn} <= {open}");
    }
}

#[test]
fn the_push_survives_possession_and_a_change_of_state() {
    for play in [
        Play::Overhead,
        Play::Cross,
        Play::Punch,
        Play::Miss,
        Play::Shot,
    ] {
        let frames = play.trace(PlayerSide::Right, &mut ResultMatchPositionData::empty());
        let push = frames
            .iter()
            .position(|f| f.action.is_some_and(KeeperAction::flying))
            .unwrap_or_else(|| panic!("{play:?} never launched"));
        let first = frames[push];
        let plan = first.action.unwrap();
        assert_eq!(first.ms, plan.push);
        assert!(
            plan.push > plan.start && plan.push < plan.meeting,
            "{play:?} {plan:?}"
        );
        let flight: Vec<_> = frames[push..]
            .iter()
            .take_while(|f| f.action.is_some_and(KeeperAction::flying))
            .collect();
        assert!(first.velocity.norm() > 0.001, "{play:?} {first:?}");
        assert!(first.rise > 0.0 && flight.last().unwrap().rise < 0.0);
        for pair in flight.windows(2) {
            assert_eq!(pair[1].velocity, first.velocity, "{play:?} {pair:?}");
            assert!(pair[1].rise < pair[0].rise);
            assert_eq!(pair[1].action.unwrap().axis, plan.axis);
        }
        let landed = &frames[push + flight.len()];
        assert_eq!(landed.action.unwrap().landed, Some(landed.ms));
        assert_eq!(landed.at.z, 0.0);
        let down = PlayerState::Goalkeeper(GoalkeeperState::GettingUp);
        if play == Play::Shot {
            assert_eq!(landed.state, down);
            assert!(landed.velocity.norm() <= 0.12001);
            let end = landed.action.unwrap().recovered.unwrap();
            for frame in frames.iter().filter(|f| f.ms >= landed.ms && f.ms < end) {
                assert_eq!(frame.state, down, "{frame:?}");
                assert!(frame.velocity.norm() <= 0.12001, "{frame:?}");
            }
        } else {
            assert_ne!(landed.state, down);
            assert_eq!(plan.kind, KeeperActionKind::Jump);
            assert_eq!(flight.iter().any(|f| f.touched), play != Play::Miss);
        }
    }
}

#[test]
fn committed_push_uses_match_time_at_either_decision_rate() {
    let run = |kind: KeeperActionKind, height, ticks, light, shot, agility| {
        let home = squad(1, 100);
        let away = squad(2, 200);
        let players = MatchPlayerCollection::from_squads(&home, &away);
        let mut field = MatchField::new(840, 545, home, away);
        let mut ctx = MatchContext::new(&field, players, Score::new(1, 2), false, false);
        ctx.rng = MatchRng::from_seed(1703);
        ctx.total_match_time = START;
        field.ball.position = Vector3::new(390.0, Y, 0.11);
        field.ball.current_owner = None;
        field.ball.kickoff_taker = None;
        if shot {
            field.ball.velocity.x = -0.7;
            field.ball.cached_shot_target = Some(ShotTarget {
                goal_line_y: Y,
                goal_line_z: 0.2,
                defending_side: PlayerSide::Left,
                save_rolled: false,
                block_rolled: true,
                blocked_by: None,
                deflected: false,
                shooter_threat: 0.4,
                struck_from: field.ball.position,
                seen_from: field.ball.position,
            });
        }
        let p = field.get_player_mut(100).unwrap();
        p.position = Vector3::new(30.0, Y, 0.0);
        p.skills.physical.agility = agility;
        p.skills.physical.balance = agility;
        p.velocity = Vector3::zeros();
        let mut cache = GameTickContext::new(&field, &ctx.players);
        let p = field.get_player_mut(100).unwrap();
        let target = p.position + Vector3::new(0.0, 13.0, height);
        let plan = KeeperAction::plan(
            &StateProcessingContext {
                player: p,
                context: &ctx,
                tick_context: &cache,
                in_state_time: 0,
            },
            kind,
            target,
            ticks,
        );
        if plan.goes_down() {
            p.transition_to(
                PlayerState::Goalkeeper(GoalkeeperState::Diving),
                TransitionSource::Handler,
            );
            if shot {
                let mut m = p.keeper_motion.unwrap();
                p.dive_aim = Some(Y - 25.0);
                let read = |player| StateProcessingContext {
                    player,
                    context: &ctx,
                    tick_context: &cache,
                    in_state_time: 0,
                };
                m.commit(&read(p), None);
                let guess = m.action.unwrap();
                assert!(guess.axis.y < 0.0 && guess.target.y < Y - 20.0);
                p.dive_aim = Some(Y + 25.0);
                m.commit(
                    &StateProcessingContext {
                        player: p,
                        context: &ctx,
                        tick_context: &cache,
                        in_state_time: 0,
                    },
                    None,
                );
                assert_eq!(m.action, Some(guess));
                p.dive_aim = None;
            }
            p.hop(0.04);
        }
        let m = p.keeper_motion.as_mut().unwrap();
        m.action = Some(plan);
        m.now = START;
        if kind == KeeperActionKind::Smother {
            field.ball.position = Vector3::new(30.0, Y + 4.0, 0.11);
            field.ball.current_owner = Some(100);
            field.ball.held_in_hands = true;
        }
        let mut events = EventCollection::with_capacity(8);
        let mut data = ResultMatchPositionData::empty();
        let mut path = Vec::new();
        let mut landing = None;
        for _ in 0..180 {
            if light {
                Engine::game_tick_light(&mut field, &mut ctx, &mut data, &mut cache, &mut events);
            } else {
                Engine::game_tick_inner(&mut field, &mut ctx, &mut data, &mut cache, &mut events);
            }
            let p = field.get_player(100).unwrap();
            let motion = p.keeper_motion.unwrap();
            assert_eq!(motion.now, ctx.total_match_time + 10);
            if let Some(action) = motion.action {
                if action.flying() {
                    assert_eq!(p.hop_apex, 0.0);
                    assert!(landing.is_none());
                    path.push((p.height, p.position.y, p.vertical_speed));
                }
                if let Some(at) = action.landed {
                    landing = Some(action.recovered.unwrap() - at);
                    if kind != KeeperActionKind::Smother {
                        break;
                    }
                }
            } else {
                break;
            }
            if kind == KeeperActionKind::Smother {
                assert!(field.ball.held_in_hands && field.ball.current_owner == Some(100));
            }
            ctx.increment_time();
        }
        (plan, path, landing)
    };
    use KeeperActionKind::{Dive, Jump, Smother, Stand};
    let upright = run(Stand, 2.0, 26.0, true, false, 10.0);
    assert!(upright.1.is_empty() && upright.2.is_none());
    let early = run(Jump, 2.65, 40.0, true, false, 10.0);
    let late = run(Jump, 2.65, 60.0, true, false, 10.0);
    assert_eq!(late.0.push, early.0.push + 200);
    assert!(!early.1.is_empty());
    let high = run(Dive, 2.3, 20.0, false, false, 10.0);
    let low = run(Dive, 0.2, 20.0, false, false, 10.0);
    assert!(high.1.len() > low.1.len());
    for shot in [false, true] {
        let light = run(Dive, 2.3, 20.0, true, shot, 10.0);
        assert_eq!(light.1, high.1);
    }
    let slow = run(Smother, 0.11, 1.0, false, false, 1.0);
    let quick = run(Smother, 0.11, 1.0, false, false, 20.0);
    assert!(slow.2.unwrap() > quick.2.unwrap());
}

#[test]
fn the_keeper_closes_a_breakaway_before_the_runner_reaches_the_box() {
    for side in [PlayerSide::Left, PlayerSide::Right] {
        let run = |covered: bool| {
            let home = squad(1, 100);
            let away = squad(2, 200);
            let players = MatchPlayerCollection::from_squads(&home, &away);
            let mut field = MatchField::new(840, 545, home, away);
            let mut ctx = MatchContext::new(&field, players, Score::new(1, 2), false, false);
            ctx.rng = MatchRng::from_seed(1703);
            let (keeper, runner) = if side == PlayerSide::Left {
                (100, 201)
            } else {
                (200, 101)
            };
            let goal = side.own_goal_x(840.0);
            let dir = side.forward_dir_x();
            let at = |depth: f32| Vector3::new(goal + dir * depth, 272.0, 0.0);
            for p in &mut field.players {
                p.position = at(if p.id == keeper {
                    6.0
                } else if covered && p.id == keeper + 1 {
                    95.0
                } else {
                    320.0
                });
                p.velocity = Vector3::zeros();
            }
            field.ball.kickoff_taker = None;
            field.ball.current_owner = Some(runner);
            field.ball.previous_owner = Some(runner);
            field.ball.controlled_by = Some(runner);
            field.ball.velocity.x = -dir * 0.52;
            let mut events = EventCollection::with_capacity(8);
            let mut tick = GameTickContext::new(&field, &ctx.players);
            let mut stepped = None;
            let mut peak = 0.0_f32;
            for step in 0..200 {
                let depth = 200.0 - step as f32 * 0.52;
                let p = field.get_player_mut(runner).unwrap();
                p.position = at(depth);
                p.velocity.x = -dir * 0.52;
                field.ball.position = at(depth - 2.0);
                if step % 2 == 0 {
                    tick.update(&field, &ctx.players);
                    Engine::play_goalkeepers(&mut field, &mut ctx, &tick, &mut events);
                } else {
                    field.get_player_mut(keeper).unwrap().move_to();
                }
                let p = field.get_player(keeper).unwrap();
                if p.state == PlayerState::Goalkeeper(GoalkeeperState::OneOnOne) {
                    stepped.get_or_insert(depth);
                }
                peak = peak.max((p.position.x - goal).abs());
                assert!(peak < 120.0);
                ctx.increment_time();
            }
            (stepped, peak)
        };
        let open = run(false);
        let covered = run(true);
        assert!(open.0.is_some_and(|depth| depth > 160.0), "{open:?}");
        assert!(covered.0.is_none(), "{covered:?}");
        assert!(
            open.1 > 45.0 && open.1 > covered.1 + 10.0,
            "{side:?}: {open:?} {covered:?}"
        );
    }
}

// Irtysh – Arsenal Tula, 47' (2027-11-17_130556_130501). Bogdanov and
// Bolshakov every 300 ms from 3,019,950 ms to the first-time shot.
// Only the two runners follow the replay. Levashov starts 5.55 m off
// his line, already shuffling across, and the engine plays him from there.
#[test]
fn keeper_covers_bogdanovs_first_time_near_post_shot() {
    let run = [
        (723.9, 213.1, 700.6, 211.1),
        (735.6, 202.2, 712.6, 203.0),
        (747.1, 191.2, 725.5, 196.0),
        (758.5, 180.0, 738.3, 187.4),
        (769.7, 168.6, 751.0, 177.6),
        (780.4, 156.9, 763.7, 167.8),
    ];
    for side in [PlayerSide::Right, PlayerSide::Left] {
        let home = squad(1, 100);
        let away = squad(2, 200);
        let players = MatchPlayerCollection::from_squads(&home, &away);
        let mut field = MatchField::new(840, 545, home, away);
        let mut ctx = MatchContext::new(&field, players, Score::new(1, 2), false, false);
        ctx.total_match_time = 3_019_950;
        ctx.rng = MatchRng::from_seed(47);
        ctx.tactical_home.defensive_line_x = 210.;
        ctx.tactical_away.defensive_line_x = 630.;
        let (keeper, runner, back) = if side == PlayerSide::Right {
            (200, 109, 202)
        } else {
            (100, 209, 102)
        };
        let dir = -side.forward_dir_x();
        let at = |x, y| match side {
            PlayerSide::Right => Vector3::new(x, y, 0.),
            PlayerSide::Left => Vector3::new(840. - x, 545. - y, 0.),
        };
        for (index, p) in field.players.iter_mut().enumerate() {
            p.velocity = Vector3::zeros();
            p.position = at(300. + (index % 4) as f32 * 30., 60. + index as f32 * 18.);
            if p.id == keeper {
                p.position = at(795.6, 250.7);
                p.velocity = Vector3::new(0.033, -0.183, 0.) * dir;
                // Approximate his listed ratings in the test squad.
                p.skills.mental.raise_floor(10.);
                p.skills.mental.positioning = 11.;
                p.skills.mental.anticipation = 13.;
                p.skills.goalkeeping.raise_floor(11.);
                p.skills.goalkeeping.one_on_ones = 9.;
                p.skills.physical.agility = 8.;
                p.skills.physical.acceleration = 7.;
                p.skills.physical.pace = 7.;
                p.transition_to(
                    PlayerState::Goalkeeper(GoalkeeperState::Standing),
                    TransitionSource::Reset,
                );
            }
        }
        field.ball.kickoff_taker = None;
        field.ball.position = at(739.5, 185.);
        field.ball.velocity = Vector3::new(0.31734, -0.23414, 0.) * dir;
        field.get_player_mut(runner).unwrap().position = at(run[0].0, run[0].1);
        field.get_player_mut(back).unwrap().position = at(run[0].2, run[0].3);
        let mut tick = GameTickContext::new(&field, &ctx.players);
        let mut events = EventCollection::new();
        for &(x, y, dx, dy) in &run[1..] {
            for (id, to) in [(runner, at(x, y)), (back, at(dx, dy))] {
                let p = field.get_player_mut(id).unwrap();
                p.velocity = (to - p.position) / 30.;
            }
            for i in 0..30 {
                if i % 2 == 0 {
                    field.ball.current_tick_cached = ctx.current_tick();
                    tick.update(&field, &ctx.players);
                    tick.refresh_ball(&field);
                    Engine::play_goalkeepers(&mut field, &mut ctx, &tick, &mut events);
                    let p = field.get_player(keeper).unwrap();
                    assert_eq!(
                        p.state,
                        PlayerState::Goalkeeper(GoalkeeperState::PreparingForSave)
                    );
                    assert!(p.keeper_motion.unwrap().action.is_none());
                } else {
                    field.get_player_mut(keeper).unwrap().move_to();
                }
                for id in [runner, back] {
                    let p = field.get_player_mut(id).unwrap();
                    p.position += p.velocity;
                }
                field.ball.update_velocity();
                field.ball.apply_movement();
                ctx.increment_time();
            }
        }

        // Within 2.5 m of the near post when the ball is struck.
        let set = field.get_player(keeper).unwrap().position;
        assert!(
            (set - at(840., 243.5)).norm() < 20.,
            "{side:?} set at {set:?}"
        );

        // Launch velocity and spin fitted to the recorded low shot.
        let b = &mut field.ball;
        assert!((b.position - at(781.8, 153.8)).norm() < 0.1);
        b.velocity = Vector3::new(dir * 1.1891, dir * 2.1858, 0.02485);
        b.spin = Vector3::new(0., 0., -0.707);
        b.previous_owner = Some(runner);
        b.flags.in_flight_state = 60;
        b.last_shot_struck_tick = ctx.current_tick();
        b.cached_shot_target = Some(ShotTarget {
            goal_line_y: at(840., 246.).y,
            goal_line_z: 0.,
            defending_side: side,
            save_rolled: false,
            block_rolled: true,
            blocked_by: None,
            deflected: false,
            shooter_threat: 0.5,
            struck_from: b.position,
            seen_from: b.position,
        });
        let mut data = ResultMatchPositionData::empty();
        let dive = (1..=48)
            .find_map(|t| {
                ctx.increment_time();
                let play = if t % 2 == 1 {
                    Engine::game_tick_light
                } else {
                    Engine::game_tick_inner
                };
                play(&mut field, &mut ctx, &mut data, &mut tick, &mut events);
                let p = field.get_player(keeper).unwrap();
                let action = p.keeper_motion.unwrap().action.filter(|a| a.flying())?;
                assert!(
                    (field.ball.position.x - p.position.x) * dir < 0.,
                    "already beaten"
                );
                Some(action)
            })
            .expect("a dive before the ball passes the keeper");
        assert_eq!(dive.kind, KeeperActionKind::Dive);
        assert!(
            (dive.target.y - set.y) * dir < 0.,
            "dive towards the near post"
        );
    }
}

// Spartak v Baltika, 30'. From the end of the keeper's retreat at
// 1,933,050 ms to Ugalde's last touch before shooting, every 150 ms.
// The last pair in each frame is the recovering centre-back.
#[test]
fn keeper_meets_the_diagonal_run_before_the_near_post_shot() {
    let frames = [
        (742.8, 382.3, 694.3, 268.3),
        (748.9, 379.8, 698.9, 273.9),
        (754.8, 377.1, 703.6, 279.7),
        (760.0, 373.9, 708.6, 285.2),
        (765.5, 370.8, 713.9, 290.5),
        (771.3, 367.8, 719.7, 295.2),
        (776.8, 364.0, 726.0, 299.2),
        (781.9, 359.8, 732.8, 302.4),
        (786.8, 355.2, 739.9, 304.5),
        (791.3, 350.1, 747.2, 306.2),
        (795.8, 345.1, 754.6, 307.3),
        (800.3, 340.1, 762.0, 308.2),
        (804.4, 334.8, 769.5, 308.7),
        (808.3, 329.0, 776.9, 308.7),
        (811.8, 323.1, 784.1, 308.1),
    ];
    for side in [PlayerSide::Left, PlayerSide::Right] {
        let home = squad(1, 100);
        let away = squad(2, 200);
        let players = MatchPlayerCollection::from_squads(&home, &away);
        let mut field = MatchField::new(840, 545, home, away);
        let mut ctx = MatchContext::new(&field, players, Score::new(1, 2), false, false);
        ctx.total_match_time = 1_933_050;
        ctx.rng = MatchRng::from_seed(1703);
        let (keeper, runner) = if side == PlayerSide::Left {
            (100, 209)
        } else {
            (200, 109)
        };
        let at = |x, y| match side {
            PlayerSide::Right => Vector3::new(x, y, 0.),
            PlayerSide::Left => Vector3::new(840. - x, 545. - y, 0.),
        };
        for p in &mut field.players {
            p.position = if p.id == keeper {
                at(808.4, 295.9)
            } else {
                at(400., 272.)
            };
            p.velocity = Vector3::zeros();
        }
        field.ball.kickoff_taker = None;
        field.ball.current_owner = Some(runner);
        field.ball.controlled_by = Some(runner);
        field.ball.carry_owner = Some(runner);
        let mut events = EventCollection::new();
        let mut tick = GameTickContext::new(&field, &ctx.players);
        let mut closed = false;
        let mut launched = false;
        let mut closest = f32::INFINITY;
        'run: for pair in frames.windows(2) {
            let (x, y, dx, dy) = pair[0];
            let (nx, ny, ndx, ndy) = pair[1];
            let v = (at(nx, ny) - at(x, y)) / 15.;
            let dv = (at(ndx, ndy) - at(dx, dy)) / 15.;
            for step in 0..15 {
                let p = field.get_player_mut(runner).unwrap();
                p.position = at(x, y) + v * step as f32;
                p.velocity = v;
                field.ball.position = p.position;
                let d = field.get_player_mut(keeper + 2).unwrap();
                d.position = at(dx, dy) + dv * step as f32;
                d.velocity = dv;
                if ctx.total_match_time % 20 == 10 {
                    tick.update(&field, &ctx.players);
                    Engine::play_goalkeepers(&mut field, &mut ctx, &tick, &mut events);
                } else {
                    field.get_player_mut(keeper).unwrap().move_to();
                }
                let p = field.get_player(keeper).unwrap();
                closest = closest.min((field.ball.position - p.position).xy().norm());
                closed |= p.state == PlayerState::Goalkeeper(GoalkeeperState::OneOnOne);
                if let Some(action) = p.keeper_motion.unwrap().action {
                    assert_eq!(action.kind, KeeperActionKind::Smother);
                    assert_eq!(action.challenge.unwrap().id, runner);
                    if action.launched {
                        launched = true;
                        break 'run;
                    }
                }
                ctx.increment_time();
            }
        }
        assert!(
            closed && launched,
            "{side:?}: closed={closed} launched={launched} closest={closest}"
        );
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct DuelFrame {
    ms: u64,
    depth: f32,
    gap: f32,
    live_shot: bool,
    at: Vector3<f32>,
    ball: Vector3<f32>,
    owner: Option<u32>,
    held: bool,
    state: PlayerState,
    intent: KeeperIntent,
    action: Option<KeeperAction>,
    result: Option<KeeperResult>,
    saves: u16,
    tackles: u16,
    cooldown: u16,
    speed: f32,
    last_touch: Option<u32>,
    ball_velocity: Vector3<f32>,
}

#[derive(Clone, Copy, Debug)]
struct Breakaway {
    start: f32,
    keeper_y: f32,
    from: f32,
    runner_y: f32,
    speed: f32,
    shot: Option<usize>,
    seed: u64,
}

impl Breakaway {
    const SET: Self = Self {
        start: 64.,
        keeper_y: 272.,
        from: 104.,
        runner_y: 272.,
        speed: 0.32,
        shot: None,
        seed: 1703,
    };

    fn trace(self, side: PlayerSide, data: &mut ResultMatchPositionData) -> Vec<DuelFrame> {
        let home = squad(1, 100);
        let away = squad(2, 200);
        let players = MatchPlayerCollection::from_squads(&home, &away);
        let mut field = MatchField::new(840, 545, home, away);
        let mut ctx = MatchContext::new(&field, players, Score::new(1, 2), false, false);
        ctx.total_match_time = START;
        ctx.rng = MatchRng::from_seed(self.seed);
        let (keeper, runner) = if side == PlayerSide::Left {
            (100, 201)
        } else {
            (200, 101)
        };
        let goal = side.own_goal_x(840.0);
        let dir = side.forward_dir_x();
        let at = |depth| Vector3::new(goal + dir * depth, 272.0, 0.0);
        for (i, p) in field.players.iter_mut().enumerate() {
            p.position = if p.id == keeper {
                Vector3::new(goal + dir * self.start, self.keeper_y, 0.0)
            } else {
                at(360.0) + Vector3::y() * (i as f32 * 20. - 220.)
            };
            p.velocity = Vector3::zeros();
        }
        field.ball.kickoff_taker = None;
        field.ball.current_owner = Some(runner);
        field.ball.previous_owner = Some(runner);
        field.ball.controlled_by = Some(runner);
        field.ball.carry_owner = Some(runner);
        field.ball.carry_start_tick = 1;
        let mut events = EventCollection::with_capacity(8);
        let mut tick = GameTickContext::new(&field, &ctx.players);
        let mut frames = Vec::new();
        let mut carrying = true;
        let mut pushed = false;
        for step in 0..600 {
            let ms = ctx.total_match_time;
            let depth = self.from - step as f32 * self.speed;
            if carrying {
                let p = field.get_player_mut(runner).unwrap();
                p.position = Vector3::new(goal + dir * depth, self.runner_y, 0.0);
                p.velocity.x = -dir * self.speed;
                field.ball.position = p.position;
                field.ball.velocity = Vector3::zeros();
            }
            if self.shot == Some(step) {
                carrying = false;
                let b = &mut field.ball;
                b.current_owner = None;
                b.controlled_by = None;
                b.velocity = Vector3::new(-dir * 2.45, 0.28, 0.021);
                b.flags.in_flight_state = 140;
                b.cached_shot_target = Some(ShotTarget {
                    goal_line_y: 282.,
                    goal_line_z: 0.6,
                    defending_side: side,
                    save_rolled: false,
                    block_rolled: true,
                    blocked_by: None,
                    deflected: false,
                    shooter_threat: 0.45,
                    struck_from: b.position,
                    seen_from: b.position,
                });
            }
            if step % 2 == 1 {
                Engine::game_tick_light(&mut field, &mut ctx, data, &mut tick, &mut events);
            } else if carrying {
                // Script the carrier instead of letting the striker AI shoot.
                field.ball.keeper_contacts.clear();
                tick.update(&field, &ctx.players);
                Engine::play_goalkeepers(&mut field, &mut ctx, &tick, &mut events);
                EventDispatcher::dispatch(&mut events, &mut field, &mut ctx, data, true);
                Engine::resolve_smother(&mut field, &mut ctx, &tick, &mut events, data);
                data.capture_keepers(&field, ms);
            } else {
                Engine::game_tick_inner(&mut field, &mut ctx, data, &mut tick, &mut events);
            }
            let p = field.get_player(keeper).unwrap();
            let motion = p.keeper_motion.unwrap();
            let distance = (field.ball.position - p.position).xy().norm();
            let b = &field.ball;
            frames.push(DuelFrame {
                ms,
                depth: (p.position.x - goal).abs(),
                gap: distance,
                live_shot: b.cached_shot_target.is_some(),
                at: p.recorded_position(),
                ball: b.position,
                owner: b.current_owner,
                held: b.held_in_hands,
                state: p.state,
                intent: motion.intent,
                action: motion.action,
                saves: p.statistics.saves,
                tackles: p.statistics.tackles,
                cooldown: p.tackle_cooldown,
                speed: p.velocity.xy().norm(),
                last_touch: b.last_touch_player_id,
                ball_velocity: b.velocity,
                result: b
                    .keeper_contacts
                    .iter()
                    .find(|c| c.id == keeper)
                    .map(|c| c.result),
            });
            carrying &=
                b.current_owner == Some(runner) && b.controlled_by == Some(runner) && depth > 3.;
            pushed |= motion.action.is_some();
            Engine::write_match_positions(&mut field, ms, data);
            ctx.increment_time();
            if (pushed && motion.action.is_none())
                || (!pushed && depth < 1.)
                || (self.speed == 0. && step >= 150)
            {
                break;
            }
        }
        frames
    }
}

#[test]
fn keeper_breakaway_through_the_final_metres() {
    for side in [PlayerSide::Left, PlayerSide::Right] {
        for run in [
            Breakaway::SET,
            Breakaway {
                start: 13.81 * 8.,
                from: 21.34 * 8.,
                speed: 0.458,
                ..Breakaway::SET
            },
            Breakaway {
                start: 12.11 * 8.,
                from: 18.65 * 8.,
                speed: 0.401,
                ..Breakaway::SET
            },
            Breakaway {
                speed: 0.,
                ..Breakaway::SET
            },
            Breakaway {
                shot: Some(44),
                ..Breakaway::SET
            },
            Breakaway {
                start: 6.,
                from: 200.,
                speed: 0.52,
                ..Breakaway::SET
            },
        ] {
            let trace = || run.trace(side, &mut ResultMatchPositionData::empty());
            let frames = trace();
            assert_eq!(frames, trace());
            let end = frames
                .iter()
                .find(|f| f.action.is_some())
                .unwrap_or_else(|| frames.last().unwrap());
            let min = frames
                .iter()
                .take_while(|f| f.ms <= end.ms)
                .map(|f| f.depth)
                .fold(run.start, f32::min);
            if run.speed == 0. {
                assert!(frames.iter().all(|f| f.action.is_none()));
            } else {
                assert!(
                    frames
                        .iter()
                        .any(|f| f.state == PlayerState::Goalkeeper(GoalkeeperState::OneOnOne))
                );
            }
            if let Some(step) = run.shot {
                assert!(frames[..step].iter().all(|f| f.action.is_none()));
                assert!(frames[step].live_shot);
                assert!(
                    frames
                        .iter()
                        .filter(|f| f.live_shot)
                        .all(|f| f.action.is_none_or(|a| a.kind != KeeperActionKind::Smother))
                );
            } else if run.speed > 0. {
                let peak = frames
                    .iter()
                    .take_while(|f| f.ms <= end.ms)
                    .map(|f| f.depth)
                    .fold(run.start, f32::max);
                assert!(
                    peak <= 116. && end.depth >= peak - 2.,
                    "{side:?} {run:?} {peak} {end:?}"
                );
                assert!(min >= run.start - 2.);
                if run.start < 10. {
                    assert!(peak > 45.);
                }
                let push = end.action.expect("one push before the runner draws level");
                assert!(push.challenge.is_some());
                assert_eq!(end.cooldown, 500);
                assert!(end.result.is_none() && !end.held);
                assert_eq!(
                    end.owner,
                    Some(if side == PlayerSide::Left { 201 } else { 101 })
                );
                assert_eq!(push.kind, KeeperActionKind::Smother);
                assert!(push.meeting > push.push + 10);
                assert!(end.gap <= 15. && end.depth < (end.ball.x - side.own_goal_x(840.)).abs());
                let actions: Vec<_> = frames.iter().filter_map(|f| f.action).collect();
                let landing = actions.last().unwrap().landed.unwrap();
                assert!(actions.iter().all(|a| a.push == push.push
                    && a.axis == push.axis
                    && a.landed.is_none_or(|t| t == landing)));
            }
        }
    }
}

#[test]
fn keeper_breakaway_recording_agrees_with_the_live_encounter() {
    for side in [PlayerSide::Left, PlayerSide::Right] {
        let (keeper, runner) = if side == PlayerSide::Left {
            (100, 201)
        } else {
            (200, 101)
        };
        let mut outcomes = Vec::new();
        let mut light = false;
        for seed in 1..=64 {
            let run = Breakaway {
                seed,
                ..Breakaway::SET
            };
            let reference = run.trace(side, &mut ResultMatchPositionData::empty());
            let push = reference.iter().find_map(|f| f.action).unwrap();
            let Some(contact) = reference.iter().find(|f| f.result.is_some()) else {
                continue;
            };
            let outcome = contact.result.unwrap();
            if outcomes.contains(&outcome) {
                continue;
            }
            outcomes.push(outcome);
            light |= (contact.ms - START) % 20 == 10;
            assert!(contact.ms > push.push);
            assert!(
                reference
                    .iter()
                    .take_while(|f| f.ms < contact.ms)
                    .all(|f| f.owner == Some(runner) && !f.held && f.tackles == 0)
            );
            let held = outcome == KeeperResult::Scoop;
            assert_eq!(contact.tackles, u16::from(held));
            assert_eq!(contact.held, held);
            if outcome == KeeperResult::Block {
                assert_eq!(contact.last_touch, Some(keeper));
                assert!(contact.ball_velocity.x * side.forward_dir_x() > 0.);
            }
            assert_eq!(
                contact.owner,
                match outcome {
                    KeeperResult::Scoop => Some(keeper),
                    KeeperResult::Block => None,
                    KeeperResult::Miss => Some(runner),
                    other => panic!("unexpected {other:?}"),
                }
            );
            let land = reference.iter().find_map(|f| f.action?.landed).unwrap();
            let recovery = reference.iter().find_map(|f| f.action?.recovered).unwrap();
            assert!(contact.ms <= land && land < recovery);
            for f in reference
                .iter()
                .filter(|f| f.ms > contact.ms && f.ms < recovery)
            {
                assert_eq!(f.saves, 0);
                assert_eq!(f.held, held, "{outcome:?} {f:?}");
                assert_eq!(f.tackles, u16::from(held));
                assert!(f.result.is_none(), "{outcome:?} {f:?}");
                if f.ms >= land {
                    assert!(f.speed <= 0.121);
                }
            }
            for scope in [RecordingScope::Full, RecordingScope::Goals] {
                let mut data = ResultMatchPositionData::new().with_scope(scope);
                data.mark_goal(contact.ms);
                let frames = run.trace(side, &mut data);
                assert_eq!(frames, reference);
                data.finish(START + 6000);
                let doc = serde_json::to_value(&data).unwrap();
                let rows = doc["keeperMotion"]["players"][keeper.to_string()]
                    .as_array()
                    .unwrap();
                let decisions: Vec<_> = rows.iter().filter(|r| r["contact"].is_object()).collect();
                assert_eq!(decisions.len(), 1);
                assert_eq!(decisions[0]["t"], contact.ms);
                assert_eq!(decisions[0]["contact"]["result"], format!("{outcome:?}"));
                assert_eq!(
                    rows.iter().find_map(|r| r["held"].as_u64()),
                    held.then_some(contact.ms)
                );
                assert!(
                    rows.iter()
                        .any(|r| r["action"]["push"] == push.push && r["action"]["land"] == land)
                );
                for sample in data.player_track(keeper).unwrap() {
                    if let Some(frame) = frames.iter().find(|f| f.ms == sample.timestamp) {
                        assert!(
                            (sample.position - frame.at).norm() < 0.2,
                            "{sample:?} {frame:?}"
                        );
                    }
                }
                if let Ok(dir) = var("MATCH_KEEPER_REVIEW") {
                    let name = format!("duel-{keeper}-{outcome:?}-{scope:?}.json");
                    write(
                        PathBuf::from(dir).join(name),
                        serde_json::to_vec(&data).unwrap(),
                    )
                    .unwrap();
                }
            }
            if outcomes.len() == 3 {
                break;
            }
        }
        assert!(
            light,
            "the first reachable tick should include a light step"
        );
        assert_eq!(outcomes.len(), 3, "{side:?}: {outcomes:?}");
    }
}

#[test]
fn hands_and_body_use_the_pose_at_contact() {
    let home = squad(1, 100);
    let away = squad(2, 200);
    let players = MatchPlayerCollection::from_squads(&home, &away);
    let mut field = MatchField::new(840, 545, home, away);
    let ctx = MatchContext::new(&field, players, Score::new(1, 2), false, false);
    let cache = GameTickContext::new(&field, &ctx.players);
    let p = field.get_player_mut(100).unwrap();
    let mut a = KeeperAction::plan(
        &StateProcessingContext {
            player: p,
            context: &ctx,
            tick_context: &cache,
            in_state_time: 0,
        },
        KeeperActionKind::Jump,
        p.position + Vector3::new(0.0, 2.0, 2.48),
        30.0,
    );
    a.launched = true;
    let m = p.keeper_motion.as_mut().unwrap();
    m.now = a.meeting;
    m.action = Some(a);
    p.height = 0.1;
    assert!(!KeeperAerialClaim::within_reach(p, a.target));
    p.height = 0.45;
    assert!(KeeperAerialClaim::within_reach(p, a.target));
    a.kind = KeeperActionKind::Dive;
    a.target.z = 0.34;
    p.keeper_motion.as_mut().unwrap().action = Some(a);
    let next = Vector3::new(-3.0, 0.0, 0.0);
    let from = |y| p.position + Vector3::new(3.0, y, 0.5);
    assert!(KeeperBody::reaches_shot(p, from(8.0), next));
    assert!(!KeeperBody::reaches_shot(p, from(-8.0), next));
    let body = KeeperBody::of(p);
    assert!(body.sweep(from(4.0), from(4.0) + next).is_some());

    // A drive 1.4 metres to the side reaches him just 60 ms after push-off.
    a.meeting = a.push + 60;
    let m = p.keeper_motion.as_mut().unwrap();
    m.now = a.meeting;
    m.action = Some(a);
    assert!(!KeeperBody::reaches_shot(p, from(11.2), next));
    p.keeper_motion.as_mut().unwrap().now = a.push + 160;
    assert!(KeeperBody::reaches_shot(p, from(11.2), next));
}

#[test]
fn the_two_owner_paths_follow_the_same_bounded_hold() {
    let run = |cached: bool| {
        let home = squad(1, 100);
        let away = squad(2, 200);
        let players = MatchPlayerCollection::from_squads(&home, &away);
        let mut field = MatchField::new(840, 545, home, away);
        let mut cache = GameTickContext::new(&field, &players);
        let p = field.get_player_mut(100).unwrap();
        p.velocity = Vector3::zeros();
        let start = p.position + Vector3::new(0.0, 8.0, 2.95);
        field.ball.position = start;
        field.ball.take_into_hands(100, 1, 1);
        assert_eq!(field.ball.position, start);
        let mut path = Vec::new();
        for i in 0..110 {
            let p = field.get_player_mut(100).unwrap();
            p.height = (0.6 - 0.02 * i as f32).max(0.0);
            if i == 40 {
                p.transition_to(
                    PlayerState::Goalkeeper(GoalkeeperState::GettingUp),
                    TransitionSource::Handler,
                );
            }
            if i == 80 {
                p.transition_to(
                    PlayerState::Goalkeeper(GoalkeeperState::HoldingBall),
                    TransitionSource::Handler,
                );
            }
            let before = field.ball.position;
            if cached {
                cache.positions.players.update(&field);
                field.ball.move_to(&cache);
            } else {
                field.ball.move_to_with_players(&field.players);
            }
            let step = field.ball.position - before;
            assert!(step.xy().abs().max() <= 0.4001 && step.z.abs() <= 0.1001);
            assert!(field.ball.held_in_hands && field.ball.current_owner == Some(100));
            path.push(field.ball.position);
        }
        assert!(path[15].z > 1.3 && path[60].z < 0.6 && path[109].z == 1.15);
        field.ball.note_release(100, field.ball.position, 110);
        assert_eq!(
            field
                .ball
                .keeper_contacts
                .iter()
                .filter(|c| c.result == KeeperResult::Throw)
                .count(),
            1
        );
        assert!(!field.ball.held_in_hands && field.ball.awaiting_touch_after_release_by(100));
        path
    };
    assert_eq!(run(true), run(false));
}

#[test]
fn one_resolution_per_attempt() {
    for play in [Play::Shot, Play::Overhead, Play::Punch, Play::Miss] {
        let frames = play.trace(PlayerSide::Right, &mut ResultMatchPositionData::empty());
        let decisions: Vec<_> = frames
            .iter()
            .filter_map(|f| f.result)
            .filter(|r| {
                !matches!(
                    r,
                    KeeperResult::Throw | KeeperResult::Drop | KeeperResult::Lost
                )
            })
            .collect();
        if play == Play::Shot {
            // The spill stays live. Only after getting up can he pick the
            // loose ball up off the turf. That pickup is not a second save.
            assert_eq!(decisions, [KeeperResult::Spill, KeeperResult::Scoop]);
            let spill = frames
                .iter()
                .find(|f| f.result == Some(KeeperResult::Spill))
                .unwrap();
            let pickup = frames
                .iter()
                .find(|f| f.result == Some(KeeperResult::Scoop))
                .unwrap();
            let end = frames.iter().find_map(|f| f.action?.recovered).unwrap();
            assert!(spill.ms < end && end <= pickup.ms);
            assert!(pickup.held && !spill.held && pickup.action.is_none());
            assert_eq!(pickup.saves, 1);
            continue;
        }
        assert_eq!(decisions.len(), 1, "{play:?} {decisions:?}");
        match play {
            Play::Overhead => assert_eq!(decisions[0], KeeperResult::Catch),
            Play::Punch => assert_eq!(decisions[0], KeeperResult::Punch),
            Play::Miss => assert_eq!(decisions[0], KeeperResult::Miss),
            _ => assert_ne!(decisions[0], KeeperResult::Miss),
        }
    }
}

#[test]
fn recorded_ticks_and_decisions_match_without_events() {
    for play in Play::ALL {
        let run = |data: &mut ResultMatchPositionData| play.trace(PlayerSide::Right, data);
        let reference = run(&mut ResultMatchPositionData::empty());
        for mut data in [
            ResultMatchPositionData::new(),
            ResultMatchPositionData::new_with_tracking(),
            ResultMatchPositionData::new().with_scope(RecordingScope::Goals),
        ] {
            if !data.is_tracking_events() {
                data.mark_goal(START + 1500);
            }
            let frames = run(&mut data);
            assert_eq!(frames, reference, "{play:?}");
            data.finish(START + 3300);
            let doc = serde_json::to_value(&data).unwrap();
            let rows = doc["keeperMotion"]["players"]["200"].as_array().unwrap();
            assert_eq!(doc["keeperMotion"]["version"], 1);
            let contacts: Vec<_> = rows
                .iter()
                .filter(|row| row["contact"].is_object())
                .collect();
            for frame in &frames {
                if let Some(result) = frame.result {
                    let matched: Vec<_> = contacts
                        .iter()
                        .filter(|row| {
                            row["t"] == frame.ms
                                && row["contact"]["result"] == format!("{result:?}")
                        })
                        .collect();
                    assert_eq!(matched.len(), 1, "{play:?} {result:?}");
                    if result != KeeperResult::Miss {
                        assert!(data.ball_track().iter().any(|s| s.timestamp == frame.ms));
                        assert!(
                            data.player_track(200)
                                .unwrap()
                                .iter()
                                .any(|s| s.timestamp == frame.ms)
                        );
                    }
                }
            }
            for samples in [data.ball_track(), data.player_track(200).unwrap()] {
                assert!(samples.windows(2).all(|s| s[0].timestamp < s[1].timestamp));
            }
        }
    }
}

#[test]
fn keeper_openings_carry_phase_but_never_a_discarded_touch() {
    let mut field = MatchField::new(840, 545, squad(1, 100), squad(2, 200));
    let flight = Play::Overhead.trace(PlayerSide::Right, &mut ResultMatchPositionData::empty());
    let f = flight
        .iter()
        .find(|f| f.action.is_some_and(KeeperAction::flying))
        .unwrap();
    let mut a = f.action.unwrap();
    a.start = 199_850;
    a.push = 199_880;
    a.meeting = 200_050;
    let mut data = ResultMatchPositionData::new().with_scope(RecordingScope::Goals);
    let at = |field: &MatchField, t, data: &mut ResultMatchPositionData| {
        data.capture_keepers(field, t);
        data.add_ball_positions(t, field.ball.position);
        data.add_player_positions(200, t, field.get_player(200).unwrap().recorded_position());
    };
    at(&field, 0, &mut data);
    data.mark_chance(50_000);
    field.ball.keeper_contact(200, KeeperResult::Spill);
    at(&field, 50_010, &mut data);
    field.ball.keeper_contacts.clear();
    field
        .get_player_mut(200)
        .unwrap()
        .keeper_motion
        .as_mut()
        .unwrap()
        .action = Some(a);
    at(&field, 199_880, &mut data);
    at(&field, 200_000, &mut data);
    field.ball.take_into_hands(200, 2, 20005);
    at(&field, 200_050, &mut data);
    field.ball.keeper_contacts.clear();
    a.landed = Some(200_220);
    a.recovered = Some(200_340);
    field
        .get_player_mut(200)
        .unwrap()
        .keeper_motion
        .as_mut()
        .unwrap()
        .action = Some(a);
    at(&field, 200_220, &mut data);
    field
        .get_player_mut(200)
        .unwrap()
        .keeper_motion
        .as_mut()
        .unwrap()
        .action = None;
    at(&field, 200_350, &mut data);
    for t in (201_000..=205_000).step_by(1000) {
        at(&field, t, &mut data);
    }
    data.mark_goal(205_000);
    field.ball.note_release(200, field.ball.position, 20501);
    at(&field, 205_010, &mut data);
    field.ball.keeper_contacts.clear();
    at(&field, 400_010, &mut data);
    data.finish_retaining(400_010, &[]);
    let doc = serde_json::to_value(&data).unwrap();
    let rows = doc["keeperMotion"]["players"]["200"].as_array().unwrap();
    assert!(rows.iter().all(|r| r["contact"]["result"] != "Spill"));
    assert!(rows.iter().any(|r| r["t"] == 200_000
        && r["action"]["start"] == 199_850
        && r["action"]["launched"] == true));
    let chunks = data.split_into_chunks(100_100);
    assert!(
        chunks[1]
            .ball_track()
            .iter()
            .all(|s| s.timestamp >= 200_000)
    );
    let doc = serde_json::to_value(&chunks[2]).unwrap();
    let rows = doc["keeperMotion"]["players"]["200"].as_array().unwrap();
    assert_eq!(rows[0]["t"], 200_200);
    assert_eq!(rows[0]["held"], 200_050);
    assert!(rows[0].get("contact").is_none());
    assert_eq!(
        rows.iter()
            .filter(|r| r["contact"]["result"] == "Throw")
            .count(),
        1
    );
    assert!(
        chunks[3]
            .ball_track()
            .iter()
            .all(|s| s.timestamp >= 390_010)
    );
    let empty = data.split_into_chunks(50_000);
    assert!(empty[2].is_empty());
    assert!(
        serde_json::to_value(&empty[2])
            .unwrap()
            .get("keeperMotion")
            .is_none()
    );
}

#[test]
fn a_contact_between_samples_and_an_immediate_release_are_ordered() {
    let mut field = MatchField::new(840, 545, squad(1, 100), squad(2, 200));
    let mut data = ResultMatchPositionData::new();
    data.capture_keepers(&field, 0);
    field.ball.take_into_hands(100, 1, 1);
    field.ball.note_release(100, field.ball.position, 1);
    data.capture_keepers(&field, 10);
    let doc = serde_json::to_value(&data).unwrap();
    let rows = doc["keeperMotion"]["players"]["100"].as_array().unwrap();
    assert_eq!(rows[1]["held"], 10);
    assert_eq!(rows[2]["contact"]["result"], "Throw");
    assert_eq!(rows[2]["order"], 2);
    assert!(rows[2].get("held").is_none());
    assert_eq!(data.ball_track().last().unwrap().timestamp, 10);
    assert_eq!(
        data.player_track(100).unwrap().last().unwrap().timestamp,
        10
    );
    assert!(doc.get("events").is_none());
    assert!(
        serde_json::to_value(ResultMatchPositionData::empty())
            .unwrap()
            .get("keeperMotion")
            .is_none()
    );
}

#[test]
fn an_assigned_backpass_still_needs_a_first_touch() {
    for side in [PlayerSide::Left, PlayerSide::Right] {
        let home = squad(1, 100);
        let away = squad(2, 200);
        let players = MatchPlayerCollection::from_squads(&home, &away);
        let mut field = MatchField::new(840, 545, home, away);
        let mut ctx = MatchContext::new(&field, players, Score::new(1, 2), false, false);
        ctx.rng = MatchRng::from_seed(1703);
        let id = if side == PlayerSide::Left { 100 } else { 200 };
        let dir = side.forward_dir_x();
        let goal = side.own_goal_x(840.0);
        let p = field.get_player_mut(id).unwrap();
        p.position = Vector3::new(goal + dir * 55.6, 257.8, 0.0);
        p.velocity = Vector3::zeros();
        p.skills.physical.acceleration = 16.0;
        p.transition_to(
            PlayerState::Goalkeeper(GoalkeeperState::TakeBall),
            TransitionSource::Handler,
        );
        // A diagonal pass across his toes. Standing still leaves it just
        // outside his control radius, with the goal directly behind him.
        field.ball.position = Vector3::new(goal + dir * 67.0, 249.8, 0.0);
        field.ball.velocity = Vector3::new(-dir * 0.78, 0.16, 0.0);
        field.ball.kickoff_taker = None;
        field.ball.previous_owner = Some(id + 1);
        field.ball.current_owner = Some(id);
        field.ball.controlled_by = None;
        let mut events = EventCollection::with_capacity(8);
        let mut cache = GameTickContext::new(&field, &ctx.players);
        for _ in 0..24 {
            cache.update(&field, &ctx.players);
            Engine::play_goalkeepers(&mut field, &mut ctx, &cache, &mut events);
            field.ball.move_to_with_players(&field.players);
            if field.ball.controlled_by == Some(id) {
                break;
            }
            ctx.increment_time();
        }
        assert_eq!(field.ball.controlled_by, Some(id), "{side:?}");
        assert!(!field.ball.held_in_hands);
    }
}

#[test]
fn distant_play_calls_for_a_measured_first_step_from_the_keeper() {
    let home = squad(1, 100);
    let away = squad(2, 200);
    let players = MatchPlayerCollection::from_squads(&home, &away);
    let mut field = MatchField::new(840, 545, home, away);
    let mut ctx = MatchContext::new(&field, players, Score::new(1, 2), false, false);
    ctx.total_match_time = START;
    field.ball.kickoff_taker = None;
    field.ball.current_owner = Some(106);
    field.ball.controlled_by = Some(106);
    field.ball.position = Vector3::new(420.0, 120.0, 0.0);
    let keeper = field.get_player_mut(100).unwrap();
    keeper.position = Vector3::new(32.0, 305.0, 0.0);
    keeper.velocity = Vector3::zeros();
    keeper.transition_to(
        PlayerState::Goalkeeper(GoalkeeperState::Walking),
        TransitionSource::Handler,
    );
    let tick = GameTickContext::new(&field, &ctx.players);
    Engine::play_goalkeepers(&mut field, &mut ctx, &tick, &mut EventCollection::new());
    let step = field.get_player(100).unwrap().velocity.norm();
    assert!(step > 0.0 && step * 12.5 / 0.01 < 4.0, "first step {step}");
}

#[test]
fn lowering_the_set_speed_takes_multiple_strides_at_either_end() {
    let home = squad(1, 100);
    let away = squad(2, 200);
    let players = MatchPlayerCollection::from_squads(&home, &away);
    let mut field = MatchField::new(840, 545, home, away);
    let mut ctx = MatchContext::new(&field, players, Score::new(1, 2), false, false);
    ctx.total_match_time = START;
    field.ball.kickoff_taker = None;
    field.ball.current_owner = Some(106);
    field.ball.controlled_by = Some(106);
    field.ball.position = Vector3::new(420.0, 272.0, 0.0);
    for (id, x, dir) in [(100, 24.0, 1.0), (200, 816.0, -1.0)] {
        let p = field.get_player_mut(id).unwrap();
        p.position = Vector3::new(x, 272.0, 0.0);
        p.velocity = Vector3::y() * 0.68 * dir;
        p.transition_to(
            PlayerState::Goalkeeper(GoalkeeperState::PreparingForSave),
            TransitionSource::Handler,
        );
    }
    let mut tick = GameTickContext::new(&field, &ctx.players);
    let mut events = EventCollection::new();
    for _ in 0..50 {
        tick.update(&field, &ctx.players);
        Engine::play_goalkeepers(&mut field, &mut ctx, &tick, &mut events);
        for id in [100, 200] {
            let p = field.get_player(id).unwrap();
            let change = (p.velocity - tick.positions.players.velocity(id)).norm();
            assert!(
                change <= 0.022,
                "{id} changed speed by {} m/s",
                change * 12.5
            );
        }
        ctx.increment_time();
    }
    for id in [100, 200] {
        assert!(field.get_player(id).unwrap().velocity.norm() <= 0.321);
    }
}

#[test]
fn keeper_turns_back_immediately_after_releasing_a_swept_ball() {
    // At 17:47 against Orenburg the keeper ran past his box and played
    // out with his feet. He was still drifting upfield at the turnover.
    for (side, keeper) in [(PlayerSide::Left, 100), (PlayerSide::Right, 200)] {
        let home = squad(1, 100);
        let away = squad(2, 200);
        let players = MatchPlayerCollection::from_squads(&home, &away);
        let mut field = MatchField::new(840, 545, home, away);
        let mut ctx = MatchContext::new(&field, players, Score::new(1, 2), false, false);
        ctx.total_match_time = START;
        let goal = side.own_goal_x(840.0);
        let dir = side.forward_dir_x();
        let carrier = keeper + 1;
        let ball = Vector3::new(goal + dir * 198.0, 315.0, 0.0);
        field.ball.position = ball;
        field.ball.current_owner = Some(carrier);
        field.ball.controlled_by = Some(carrier);
        field.ball.kickoff_taker = None;
        field.get_player_mut(carrier).unwrap().position = ball;
        let p = field.get_player_mut(keeper).unwrap();
        p.position = Vector3::new(goal + dir * 173.0, 239.0, 0.0);
        p.velocity = Vector3::new(dir * 0.45, -0.1, 0.0);
        p.transition_to(
            PlayerState::Goalkeeper(GoalkeeperState::ReturningToGoal),
            TransitionSource::Handler,
        );
        let mut tick = GameTickContext::new(&field, &ctx.players);
        let mut events = EventCollection::with_capacity(8);
        for _ in 0..180 {
            tick.update(&field, &ctx.players);
            Engine::play_goalkeepers(&mut field, &mut ctx, &tick, &mut events);
            ctx.increment_time();
        }
        let p = field.get_player(keeper).unwrap();
        assert!(
            (p.position.x - goal).abs() < 140.0,
            "{side:?}: {:?}",
            p.position
        );
        assert!(p.velocity.x * dir < 0.0);
        assert_eq!(field.ball.current_owner, Some(carrier));
    }
}

#[test]
fn a_keeper_stranded_wide_recovers_the_angle_before_setting() {
    for side in [PlayerSide::Left, PlayerSide::Right] {
        let home = squad(1, 100);
        let away = squad(2, 200);
        let players = MatchPlayerCollection::from_squads(&home, &away);
        let mut field = MatchField::new(840, 545, home, away);
        let mut ctx = MatchContext::new(&field, players, Score::new(1, 2), false, false);
        ctx.rng = MatchRng::from_seed(1703);
        ctx.total_match_time = START;
        let (keeper, attacker) = if side == PlayerSide::Left {
            (100, 201)
        } else {
            (200, 101)
        };
        let goal = side.own_goal_x(840.0);
        let at = |depth: f32, across: f32| {
            Vector3::new(goal + side.forward_dir_x() * depth, 272.0 + across, 0.0)
        };
        for p in &mut field.players {
            p.position = if p.id == keeper {
                at(56.0, -80.0)
            } else if p.id == attacker {
                at(104.0, 0.0)
            } else if p.id == keeper + 1 {
                at(68.0, 0.0)
            } else {
                at(320.0, 0.0)
            };
            p.velocity = Vector3::zeros();
        }
        field.ball.position = at(104.0, 0.0);
        field.ball.current_owner = Some(attacker);
        field.ball.controlled_by = Some(attacker);
        field.ball.kickoff_taker = None;
        let mut tick = GameTickContext::new(&field, &ctx.players);
        let mut events = EventCollection::with_capacity(8);
        let mut fast_steps = 0;
        for _ in 0..235 {
            tick.update(&field, &ctx.players);
            Engine::play_goalkeepers(&mut field, &mut ctx, &tick, &mut events);
            let player = field.get_player(keeper).unwrap();
            let motion = player.keeper_motion.unwrap();
            if player.velocity.norm() * 12.5 > 4.001 {
                assert_eq!(motion.intent, KeeperIntent::Retreat);
                assert!(motion.facing.dot(&player.velocity) > 0.0);
                fast_steps += 1;
            }
            ctx.increment_time();
        }
        let player = field.get_player(keeper).unwrap();
        assert!(fast_steps > 30, "{fast_steps} fast steps");
        assert!(
            (player.position.y - 272.0).abs() < 8.0,
            "{:?}",
            player.position
        );
        assert!(player.velocity.norm() * 12.5 <= 4.0);
    }
}

#[test]
fn an_early_shot_and_a_carry_to_the_keepers_feet_require_different_responses() {
    // Russia–Hungary at 33:01.170, just before the strike. Continue the
    // observed pace straight ahead in the alternative where he keeps it.
    let scene = Breakaway {
        start: 55.4,
        keeper_y: 269.9,
        from: 181.6,
        runner_y: 261.2,
        speed: 27.12 * 8.0 / 432.0,
        ..Breakaway::SET
    };
    for side in [PlayerSide::Left, PlayerSide::Right] {
        let strike = Breakaway {
            shot: Some(3),
            ..scene
        };
        let early = strike.trace(side, &mut ResultMatchPositionData::empty());
        assert!(early[2].gap > 120.0 && early[3].live_shot);
        assert!(
            early
                .iter()
                .all(|f| f.action.is_none_or(|a| a.kind != KeeperActionKind::Smother))
        );
        let mut gathered = false;
        for seed in 1..=16 {
            let play = Breakaway { seed, ..scene };
            let frames = play.trace(side, &mut ResultMatchPositionData::empty());
            let dive = frames
                .iter()
                .find(|f| {
                    f.action
                        .is_some_and(|a| a.kind == KeeperActionKind::Smother)
                })
                .expect("close a direct carry that reaches the keeper");
            assert!(dive.gap <= 15.0 && !dive.held);
            assert!(dive.depth > scene.start);
            if let Some(touch) = frames.iter().find(|f| f.held) {
                assert!(touch.ms > dive.ms);
                assert_eq!(touch.result, Some(KeeperResult::Scoop));
                assert_eq!(
                    touch.owner,
                    Some(if side == PlayerSide::Left { 100 } else { 200 })
                );
                println!(
                    "{side:?} seed={seed} smother at {} ms gap {:.2} m, gathered at {} ms, depth {:.2} m",
                    dive.ms - START,
                    dive.gap / 8.0,
                    touch.ms - START,
                    touch.depth / 8.0
                );
                gathered = true;
                break;
            }
        }
        assert!(gathered, "the push never leads to possession");
    }
}
