//! Two synthetic sides play seeded matches or restart from independent passages.
//! Set MATCH_KEEPER_REVIEW to a directory to keep the 10 ms traces. Run the
//! ignored matches with --profile fast for regulation halves. The grid exercises
//! the boundary between a first touch, a pickup and a pass that goes wide.
//!
//! cargo test -p core --lib --profile fast synthetic_keeper_ -- --include-ignored --nocapture
use super::goal_celebration_tests::squad;
use super::recording_globals::RecordingGlobals;
use crate::MatchRuntime;
use crate::r#match::engine::ball::ball::KeeperResult;
use crate::r#match::engine::engine::FootballEngine;
use crate::r#match::engine::result::Score;
use crate::r#match::events::EventCollection;
use crate::r#match::goalkeepers::states::state::GoalkeeperState;
use crate::r#match::midfielders::states::MidfielderState;
use crate::r#match::player::keeper_motion::{KeeperActionKind, KeeperIntent};
use crate::r#match::player::state::PlayerState;
use crate::r#match::player::strategies::passing::CrossType;
use crate::r#match::player::transition::TransitionSource;
use crate::r#match::{
    Ball, GameTickContext, MatchContext, MatchField, MatchPlayerCollection, MatchRng, MatchSquad,
    PassOriginRestart, PlayerSide, RecordingScope, ResultMatchPositionData, SaveOutcome,
    ShotTarget,
};
use nalgebra::Vector3;
use serde::{Serialize, Serializer};
use std::env::var_os;
use std::fs::{create_dir_all, write};
use std::path::PathBuf;

type Engine = FootballEngine<840, 545>;

fn teams() -> (MatchSquad, MatchSquad) {
    let mut home = squad(1, 100);
    let mut away = squad(2, 200);
    for team in [&mut home, &mut away] {
        for p in &mut team.main_squad {
            p.skills.mental.raise_floor(12.);
            p.skills.technical.raise_floor(12.);
            p.skills.physical.raise_floor(12.);
            if p.tactical_position.current_position.is_goalkeeper() {
                p.skills.goalkeeping.raise_floor(12.);
            }
        }
    }
    (home, away)
}

fn export(name: &str, data: &impl Serialize) {
    if let Some(path) = var_os("MATCH_KEEPER_REVIEW") {
        let dir = PathBuf::from(path);
        create_dir_all(&dir).unwrap();
        write(
            dir.join(format!("{name}.json")),
            serde_json::to_vec(data).unwrap(),
        )
        .unwrap();
    }
}

#[test]
#[ignore = "play and optionally record three full seeded matches"]
fn synthetic_keeper_match() {
    let _guard = RecordingGlobals::lock();
    for seed in [1967, 42, 1703] {
        let (mut home, mut away) = teams();
        // Otherwise all eleven tie on penalty skill and the lowest id
        // sends both keepers upfield to take every penalty.
        for team in [&mut home, &mut away] {
            team.main_squad[9].skills.technical.penalty_taking = 18.;
        }
        let previous = (MatchRuntime::recording_scope(), MatchRuntime::events_mode());
        MatchRuntime::set_recording_scope(RecordingScope::Full);
        MatchRuntime::set_events_mode(true);
        let result = Engine::play_seeded(home, away, true, false, false, Some(seed));
        MatchRuntime::set_recording_scope(previous.0);
        MatchRuntime::set_events_mode(previous.1);
        let data = result.position_data;
        println!(
            "Seed {seed} recorded {} ball samples",
            data.ball_track().len()
        );
        for id in [100, 200] {
            let stats = &result.player_stats[&id];
            println!(
                "GK {id} saved {} of {} shots on target",
                stats.saves, stats.shots_faced
            );
            assert!(data.player_track(id).is_some());
        }
        export(&format!("match-{seed}"), &data);
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Play {
    Loose,
    Through,
    Shot,
    Cross,
    LowCross,
    Corner,
    BackPass,
    Retreat,
    Run,
    Spill,
}

#[derive(Clone, Copy)]
struct Passage {
    name: &'static str,
    play: Play,
    keeper: (f32, f32),
    origin: (f32, f32, f32),
    velocity: (f32, f32, f32),
    runner: Option<(f32, f32)>,
}

impl Passage {
    // Depth and lateral offset are in eighths of a metre from the middle
    // of the goal. Heights are metres. Velocities are per physics tick.
    #[rustfmt::skip]
    fn cases() -> Vec<Self> {
        use Play::*;
        let mut plays = Vec::new();
        let mut add = |name, play, keeper, origin, velocity, runner| {
            plays.push(Self { name, play, keeper, origin, velocity, runner });
        };
        let set = (26., 0.);

        add("central", Shot, set, (142., 0., 0.11), (-2.25, 0., 0.024), None);
        add("driven", Shot, set, (166., 38., 0.12), (-2.65, -0.97, 0.023), None);
        add("high", Shot, set, (192., 0., 0.12), (-2.38, 0.18, 0.064), None);
        add("header", Shot, set, (71., 12., 2.05), (-1.9, -0.22, -0.027), None);
        add("near_post", Shot, (14., 27.), (83., 105., 0.12), (-1.7, -1.64, 0.019), None);
        add("far_post", Shot, (19., 22.), (116., 96., 0.12), (-2., -2.03, 0.027), None);
        add("wide_miss", Shot, set, (165., 0., 0.11), (-2.4, 1.3, 0.021), None);
        add("tame_shot", Shot, set, (124., -17., 0.11), (-1.35, 0.18, 0.014), None);

        add("breakaway", Run, (44., 0.), (138., 3., 0.11), (-0.46, 0., 0.), Some((140., 3.)));
        add("wing", Run, (41., 19.), (119., 106., 0.11), (-0.34, -0.24, 0.), Some((121., 107.)));
        add("through", Through, (32., 0.), (160., 25., 0.), (-0.97, -0.16, 0.), Some((183., 30.)));
        add("race", Through, (35., 0.), (129., 29., 0.), (-0.52, 0., 0.), Some((150., 34.)));
        add("pressure", Through, (39.3, 8.5), (58.6, 22.4, 0.), (-0.38, -0.28, 0.), Some((124., 61.)));
        add("beyond_box", Through, (109., 1.), (185., 18., 0.), (-0.23, -0.014, 0.), Some((295., 19.)));
        add("cutback", Through, (13., 24.), (15., 124., 0.), (0.32, -1.38, 0.), Some((80., 6.)));
        add("square_pass", Through, (15., 12.), (25., 117., 0.), (-0.045, -1.34, 0.), Some((55., -21.)));

        add("floated", Cross, set, (63., 106., 3.5), (-0.36, -1.2, 0.009), None);
        add("corner", Corner, (10., 0.), (10., 182., 3.1), (0.29, -1.56, 0.031), Some((61., -31.)));
        add("low_cross", LowCross, (12., 22.), (30., 138., 0.11), (-0.2, -1.68, 0.), None);
        add("lofted", Cross, (37., 0.), (61., 80., 4.25), (-0.3, -1.06, 0.01), None);
        add("six_yard", Cross, (20., 0.), (49., 130., 3.1), (-0.33, -1.46, 0.004), None);

        add("spill", Spill, set, (35., 10., 0.), (0.14, 0.07, 0.), None);
        add("rebound", Spill, set, (41., 14., 0.), (0.16, 0.06, 0.), Some((83., 37.)));
        add("bouncing", Loose, set, (98., 2., 1.1), (-0.77, -0.04, -0.031), None);
        add("loose", Loose, set, (57., 24., 0.), (0., 0., 0.), None);
        add("slow", Loose, set, (87., 7., 0.), (-0.3, 0., 0.), None);
        add("diagonal", Loose, set, (99., 50., 0.), (-0.68, -0.24, 0.), None);
        add("across", Loose, set, (38., 75., 0.), (-0.07, -0.59, 0.), None);
        add("post_roll", Loose, (25., -14.), (108., 25., 0.), (-1.1, 0., 0.), None);
        add("wide_roll", Loose, (86., -51.), (167., -182., 0.), (-0.62, 0.26, 0.), None);
        add("high_sweep", Loose, (130., -23.), (213., -59., 1.86), (-0.37, -0.014, -0.034), None);

        add("early_sweep", Loose, (133.7, -32.7), (285., -38.5, 0.), (-0.56, 0.263, 0.), None);
        add("dropping_sweep", Loose, (112.7, 17.5), (211.9, 61.5, 1.64), (-0.39, 0.003, -0.043), None);
        add("diagonal_sweep", Loose, (101., -32.), (285., -38.5, 0.), (-0.56, 0.263, 0.), None);
        add("backpass", BackPass, set, (130., 32., 0.), (-1., -0.21, 0.), None);
        add("stray_backpass", BackPass, (20., -13.), (101., 26., 0.), (-0.82, 0., 0.), None);
        add("retreating_teammate", Retreat, (49., 9.), (78.4, 13.6, 0.), (-0.3, -0.02, 0.), Some((80.8, 10.1)));
        add("retreat_wide", Retreat, (36., -11.), (72., 12., 0.), (-0.37, 0.01, 0.), Some((73., 11.)));
        plays
    }

    fn trace(self, side: PlayerSide, seed: u64) -> Vec<Frame> {
        let (home, away) = teams();
        let players = MatchPlayerCollection::from_squads(&home, &away);
        let mut field = MatchField::new(840, 545, home, away);
        let mut ctx = MatchContext::new(&field, players, Score::new(1, 2), false, false);
        // A live phase, far enough past kickoff for all recency checks.
        ctx.total_match_time = 900_000;
        ctx.rng = MatchRng::from_seed(seed);
        let (keeper, opponent) = if side == PlayerSide::Left {
            (100, 209)
        } else {
            (200, 109)
        };
        let runner = if self.play == Play::Retreat {
            keeper + 8
        } else {
            opponent
        };
        let dir = side.forward_dir_x();
        let goal = side.own_goal_x(840.);
        let at = |d: f32, y: f32, z: f32| Vector3::new(goal + dir * d, 272.5 + dir * y, z);
        let v = |(x, y, z)| Vector3::new(dir * x, dir * y, z);
        // Both elevens are active. Start the supporting players upfield so
        // the intended duel gets the first chance at the ball.
        for (i, p) in field.players.iter_mut().enumerate() {
            p.velocity = Vector3::zeros();
            p.position = at(305. + (i % 4) as f32 * 27., -205. + i as f32 * 20., 0.);
            if p.id == keeper {
                p.position = at(self.keeper.0, self.keeper.1, 0.);
                p.transition_to(
                    PlayerState::Goalkeeper(GoalkeeperState::Standing),
                    TransitionSource::Reset,
                );
            } else if p.id == runner
                && let Some((x, y)) = self.runner
            {
                p.position = at(x, y, 0.);
                p.velocity = if self.play == Play::Retreat {
                    p.transition_to(
                        PlayerState::Midfielder(MidfielderState::Running),
                        TransitionSource::Reset,
                    );
                    v((-0.35, 0.08, 0.))
                } else if self.play == Play::Run {
                    v(self.velocity)
                } else {
                    v((-0.41, 0., 0.))
                };
            } else if p.tactical_position.current_position.is_goalkeeper() {
                p.position = at(800., 0., 0.);
            }
        }
        let b = &mut field.ball;
        b.kickoff_taker = None;
        b.position = at(self.origin.0, self.origin.1, self.origin.2);
        b.velocity = v(self.velocity);
        b.current_tick_cached = ctx.current_tick();
        let passer = if self.play == Play::BackPass {
            keeper + 2
        } else {
            opponent - 1
        };
        b.previous_owner = Some(passer);
        if self.play == Play::BackPass {
            b.note_deliberate_kick(passer, keeper / 100, ctx.current_tick() - 50);
        } else {
            b.record_touch(passer, passer / 100, ctx.current_tick() - 50, true);
        }
        match self.play {
            Play::Shot => {
                let (y, z, _) =
                    Ball::ballistic_crossing(b.position, b.velocity, b.spin, goal).unwrap();
                b.last_shot_struck_tick = ctx.current_tick();
                b.flags.in_flight_state = 120;
                b.cached_shot_target = Some(ShotTarget {
                    goal_line_y: y,
                    goal_line_z: z,
                    defending_side: side,
                    save_rolled: false,
                    block_rolled: true,
                    blocked_by: None,
                    deflected: false,
                    shooter_threat: 0.5,
                    struck_from: b.position,
                    seen_from: b.position,
                });
            }
            Play::Run | Play::Retreat => {
                b.current_owner = Some(runner);
                b.controlled_by = Some(runner);
                b.carry_owner = Some(runner);
                b.carry_start_tick = ctx.current_tick() - 25;
                b.record_touch(runner, runner / 100, ctx.current_tick(), true);
            }
            Play::Through => {
                b.pass_target_player_id = Some(runner);
                b.flags.in_flight_state = 60;
            }
            Play::Cross | Play::Corner | Play::LowCross => {
                if self.play == Play::Corner {
                    b.pass_origin_restart = PassOriginRestart::Corner;
                }
                b.pending_cross_type = Some(if self.play == Play::LowCross {
                    CrossType::DrivenLowCross
                } else {
                    CrossType::FloatedFarPost
                });
                b.pending_pass_was_cross = true;
                b.flags.in_flight_state = 95;
            }
            Play::BackPass => {
                b.pass_target_player_id = Some(keeper);
                b.flags.in_flight_state = 60;
            }
            Play::Spill => {
                b.record_touch(keeper, keeper / 100, ctx.current_tick(), false);
                field.get_player_mut(keeper).unwrap().pending_save = Some(SaveOutcome::Loose);
            }
            Play::Loose => {}
        }
        self.run(field, ctx, side, keeper, runner)
    }

    fn run(
        self,
        mut field: MatchField,
        mut ctx: MatchContext,
        side: PlayerSide,
        keeper: u32,
        runner: u32,
    ) -> Vec<Frame> {
        let dir = side.forward_dir_x();
        let goal = side.own_goal_x(840.);
        let mut tick = GameTickContext::new(&field, &ctx.players);
        let mut events = EventCollection::new();
        let mut data = ResultMatchPositionData::empty();
        // A retreating player can take longer to reach the goal line.
        let ticks = if self.play == Play::Retreat { 420 } else { 340 };
        let mut frames = Vec::with_capacity(ticks);
        for t in 0..ticks {
            let play = if t % 2 == 0 {
                Engine::game_tick_inner
            } else {
                Engine::game_tick_light
            };
            play(&mut field, &mut ctx, &mut data, &mut tick, &mut events);
            let p = field.get_player(keeper).unwrap();
            let b = &field.ball;
            let motion = p.keeper_motion.unwrap();
            let PlayerState::Goalkeeper(state) = p.state else {
                panic!("keeper left role")
            };
            let pos = |a: Vector3<f32>| [(a.x - goal) * dir, (a.y - 272.5) * dir, a.z];
            frames.push(Frame {
                at: pos(p.recorded_position()),
                ball: pos(b.position),
                runner: self
                    .runner
                    .map(|_| pos(field.get_player(runner).unwrap().position)),
                state,
                intent: motion.intent,
                action: motion.action.filter(|a| a.launched).map(|a| a.kind),
                hands: b.held_in_hands && b.current_owner == Some(keeper),
                owner: b.current_owner,
                controlled: b.controlled_by,
                released: b.current_owner != Some(keeper) && b.previous_owner == Some(keeper),
                contact: b
                    .keeper_contacts
                    .iter()
                    .find(|c| c.id == keeper)
                    .map(|c| c.result),
                shot: b.cached_shot_target.is_some(),
                goal: b.in_net.is_some(),
            });
            if b.in_net.is_some()
                || b.restart_in_progress().is_some()
                || (b.held_in_hands && b.current_owner == Some(keeper))
            {
                break;
            }
            ctx.increment_time();
        }
        frames
    }
}

#[derive(Serialize)]
struct Frame {
    at: [f32; 3],
    ball: [f32; 3],
    runner: Option<[f32; 3]>,
    #[serde(serialize_with = "Frame::write_state")]
    state: GoalkeeperState,
    intent: KeeperIntent,
    action: Option<KeeperActionKind>,
    hands: bool,
    owner: Option<u32>,
    controlled: Option<u32>,
    released: bool,
    contact: Option<KeeperResult>,
    shot: bool,
    goal: bool,
}

impl Frame {
    fn write_state<S: Serializer>(
        state: &GoalkeeperState,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        serializer.collect_str(state)
    }

    fn distance(&self, other: &Self) -> f32 {
        (self.at[0] - other.at[0]).hypot(self.at[1] - other.at[1])
    }
}

fn check_trace(name: &str, frames: &[Frame]) {
    let mut pickup_ticks = 0;
    for (tick, frame) in frames.iter().enumerate() {
        assert!(
            frame.at.iter().chain(&frame.ball).all(|n| n.is_finite()),
            "{name} tick {tick}"
        );
        if tick > 0 {
            let step = frame.distance(&frames[tick - 1]);
            assert!(
                step < 1.,
                "{name} moved {step} units in 10 ms at tick {tick}"
            );
        }
        // An unobstructed, controlled roll must not strand him between
        // first-touch range and hand reach. Allow time for braking.
        if frame.state == GoalkeeperState::PickingUpBall
            && matches!(frame.controlled, Some(100 | 200))
            && frame.ball[2] <= 0.7
        {
            pickup_ticks += 1;
            assert!(
                pickup_ticks <= 50,
                "{name} stuck over the ball at tick {tick}"
            );
        } else {
            pickup_ticks = 0;
        }
    }
}

fn check_pursuit(name: &str, frames: &[Frame]) {
    let chases = frames
        .chunk_by(|a, b| a.state == b.state)
        .filter(|run| run[0].state == GoalkeeperState::TakeBall)
        .count();
    assert!(chases <= 1, "{name} repeatedly restarted the same pursuit");
}

fn check_backpass(name: &str, frames: &[Frame]) {
    assert!(
        !frames.iter().any(|f| f.hands || f.goal),
        "{name} handled or conceded"
    );
    let mut first_touch = None;
    for frame in frames.iter().take_while(|f| !f.released) {
        if matches!(frame.controlled, Some(100 | 200)) {
            let at = first_touch.get_or_insert(frame);
            // Give him two metres to run out the momentum of a first touch.
            assert!(
                frame.distance(at) < 16.,
                "{name} carried the ball away from goal"
            );
        } else {
            assert!(first_touch.is_none(), "{name} lost control before release");
        }
    }
    assert!(
        !frames
            .windows(2)
            .any(|p| p[0].state == GoalkeeperState::Distributing
                && p[1].state == GoalkeeperState::TakeBall),
        "{name} went back to chasing his own touch"
    );
}

#[test]
fn synthetic_keeper_respects_a_teammates_touch() {
    // All rolls start within the keeper's reach. Only the first one
    // should take priority over a teammate following his own touch.
    for (vx, vy, gap, controlled, expected) in [
        (-0.2, 0., 7., false, 100),
        (-0.2, 0., 7., true, 108),
        (-0.2, 0., 4., false, 108),
        (-0.2, 0.4, 7., false, 108), // heading wide
        (-0.06, 0., 7., false, 108), // stopping short
        (0.2, 0., 7., false, 108),   // moving upfield
    ] {
        let (home, away) = teams();
        let players = MatchPlayerCollection::from_squads(&home, &away);
        let mut field = MatchField::new(840, 545, home, away);
        let ctx = MatchContext::new(&field, players, Score::new(1, 2), false, false);
        let at = Vector3::new(20., 272.5, 0.);
        field.get_player_mut(100).unwrap().position = at - Vector3::x() * 3.;
        field.get_player_mut(108).unwrap().position = at + Vector3::x() * gap;
        let ball = &mut field.ball;
        ball.kickoff_taker = None;
        ball.position = at;
        ball.velocity = Vector3::new(vx, vy, 0.);
        ball.current_owner = Some(108);
        ball.controlled_by = controlled.then_some(108);
        ball.process_ownership(&ctx, &field.players, &mut EventCollection::new());
        assert_eq!(
            ball.current_owner,
            Some(expected),
            "{vx} {vy} {gap} {controlled}"
        );
        assert!(!ball.held_in_hands);
    }
}

#[test]
#[ignore = "exercise 270 rolling balls across the goalmouth"]
fn synthetic_keeper_grid() {
    for play in [Play::Loose, Play::BackPass] {
        let mut held = 0;
        let mut played = 0;
        let mut conceded = 0;
        for pace in [0.52, 0.8, 1.1] {
            for y in [-25., -14., 0., 14., 25.] {
                for dy in [-0.32, 0., 0.32] {
                    for start in [-14., 0., 14.] {
                        // Cross the line at the keeper's initial depth at y,
                        // varying where he starts and how quickly it gets there.
                        let p = Passage {
                            name: "grid",
                            play,
                            keeper: (25., start),
                            origin: (108., y - 83. * dy / pace, 0.),
                            velocity: (-pace, dy, 0.),
                            runner: None,
                        };
                        let frames = p.trace(PlayerSide::Left, 1703);
                        let name = format!("grid_{play:?}_{pace}_{y}_{dy}_{start}");
                        export(&name, &frames);
                        check_trace(&name, &frames);
                        let last = frames.last().unwrap();
                        let controlled = frames.iter().any(|f| f.controlled == Some(100));
                        if play == Play::BackPass {
                            check_backpass(&name, &frames);
                        } else if controlled {
                            assert!(last.hands, "{name} did not finish the pickup");
                        }
                        check_pursuit(&name, &frames);
                        held += usize::from(last.hands);
                        played += usize::from(
                            frames
                                .iter()
                                .any(|f| f.controlled == Some(100) || f.released),
                        );
                        conceded += usize::from(last.goal);
                    }
                }
            }
        }
        println!(
            "{play:?} in 135 trials, {held} held, {played} controlled or released, {conceded} goals"
        );
    }
}

#[test]
fn synthetic_keeper_passages() {
    for play in Passage::cases() {
        let mut held = 0;
        let mut goals = 0;
        for side in [PlayerSide::Left, PlayerSide::Right] {
            for seed in [11, 42, 1703] {
                let frames = play.trace(side, seed);
                let name = format!("{}-{side:?}-{seed}", play.name);
                export(&name, &frames);
                check_trace(&name, &frames);
                let last = frames.last().unwrap();
                held += usize::from(last.hands);
                goals += usize::from(last.goal);
                let entered = |state| frames.iter().any(|f| f.state == state);
                if play.name == "lofted" {
                    assert!(
                        entered(GoalkeeperState::Jumping),
                        "{name} never attacked the cross"
                    );
                }
                match play.name {
                    "through" | "race" | "diagonal" | "pressure" | "loose" | "slow" | "across"
                    | "bouncing" | "spill" | "lofted" | "low_cross" | "six_yard" => {
                        assert!(last.hands, "{name} failed to gather the ball");
                    }
                    "early_sweep" | "diagonal_sweep" => {
                        check_pursuit(&name, &frames);
                        assert!(frames.iter().any(|f| f.released), "{name} failed to clear");
                        assert!(!last.hands, "{name} used hands outside the area");
                    }
                    "dropping_sweep" => {
                        check_pursuit(&name, &frames);
                        assert!(
                            last.at[0] < frames[0].at[0],
                            "{name} followed a ball beyond reach"
                        );
                    }
                    "backpass" | "stray_backpass" | "beyond_box" => {
                        check_backpass(&name, &frames);
                        assert!(
                            frames.iter().any(|f| f.released),
                            "{name} never played the ball away"
                        );
                    }
                    "post_roll" | "square_pass" => assert!(
                        frames
                            .iter()
                            .any(|f| f.action == Some(KeeperActionKind::Smother)),
                        "{name} failed to attempt a reachable low save"
                    ),
                    "wide_miss" | "wide_roll" | "high_sweep" | "floated" => assert!(
                        !entered(GoalkeeperState::Diving),
                        "{name} went down for a ball out of reach"
                    ),
                    _ if play.play == Play::Retreat => {
                        // Give ground before the carrier loses his first touch.
                        let early = &frames[..=50];
                        assert!(
                            early[0].at[0] - early[50].at[0] > 6.,
                            "{name} stayed high while his teammate ran at goal"
                        );
                        assert!(
                            early
                                .iter()
                                .all(|f| matches!(f.controlled, Some(108 | 208)) && !f.hands),
                            "{name} challenged his own teammate"
                        );
                        let covered = frames
                            .iter()
                            .any(|f| matches!(f.controlled, Some(100 | 200)));
                        assert_eq!(covered, play.name == "retreating_teammate", "{name}");
                        assert!(!last.goal, "{name} let the loose touch roll through him");
                    }
                    _ if play.play == Play::Shot => assert!(
                        entered(GoalkeeperState::Catching) || entered(GoalkeeperState::Diving),
                        "{name} did not try to save"
                    ),
                    _ if play.play == Play::Run => assert!(
                        entered(GoalkeeperState::OneOnOne),
                        "{name} did not close the attacker"
                    ),
                    _ => {}
                }
            }
        }
        if play.name == "post_roll" {
            assert!(
                held > 0,
                "a roll crossing the extended gloves was never caught"
            );
        }
        println!("{} in 6 trials, {held} held, {goals} goals", play.name);
    }
}
