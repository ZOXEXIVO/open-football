//! Use --profile fast synthetic_outfield_ -- --include-ignored --nocapture.
//! MATCH_POSITION can select one short name (e.g. MR). MATCH_OUTFIELD_REVIEW
//! records the passage summaries and full match tracks in a directory.
use super::synthetic_match::{Engine, export, full_match, squads};
use crate::club::team::tactics::MatchTacticType;
use crate::r#match::defenders::states::DefenderState;
use crate::r#match::engine::ball::ball::{Ball, FlightProtection};
use crate::r#match::engine::result::Score;
use crate::r#match::events::EventCollection;
use crate::r#match::forwarders::states::ForwardState;
use crate::r#match::midfielders::states::MidfielderState;
use crate::r#match::player::state::PlayerState;
use crate::r#match::player::strategies::passing::CrossType;
use crate::r#match::player::transition::TransitionSource;
use crate::r#match::{
    GameTickContext, MatchContext, MatchField, MatchPlayerCollection, MatchRng, PassOriginRestart,
    PlayerSide, ResultMatchPositionData,
};
use crate::{PlayerPositionType, Tactics};
use nalgebra::Vector3;
use serde::Serialize;
use std::env::var;

const REVIEW: &str = "MATCH_OUTFIELD_REVIEW";
const SHAPES: [MatchTacticType; 4] = [
    MatchTacticType::T442,
    MatchTacticType::T4231,
    MatchTacticType::T352,
    MatchTacticType::T1333,
];

fn roles() -> Vec<PlayerPositionType> {
    let selected = var("MATCH_POSITION").ok();
    let roles: Vec<_> = PlayerPositionType::ALL
        .into_iter()
        .filter(|role| {
            !role.is_goalkeeper() && selected.as_ref().is_none_or(|s| s == role.get_short_name())
        })
        .collect();
    assert!(!roles.is_empty(), "No outfield role matches {selected:?}");
    roles
}

fn shape_for(role: PlayerPositionType) -> MatchTacticType {
    SHAPES
        .into_iter()
        .find(|&shape| Tactics::new(shape).positions().contains(&role))
        .unwrap()
}

#[test]
#[ignore = "three regulation matches for each of four formations"]
fn synthetic_outfield_matches() {
    let roles = roles();
    for shape in SHAPES {
        if !roles.iter().any(|&role| shape_for(role) == shape) {
            continue;
        }
        let tactics = Tactics::new(shape);
        for seed in [1967, 42, 1703] {
            let data = full_match(shape, seed).position_data;
            for (slot, &role) in tactics.positions().iter().enumerate().skip(1) {
                for base in [100, 200] {
                    let track = data.player_track(base + slot as u32).unwrap();
                    assert!(
                        track.len() > 1
                            && track
                                .iter()
                                .all(|f| f.position.iter().all(|v| v.is_finite())),
                        "{shape:?} {seed} {role}"
                    );
                }
            }
            println!(
                "{shape:?} {seed} recorded {} ball samples",
                data.ball_track().len()
            );
            export(REVIEW, &format!("{shape:?}-{seed}"), &data);
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Play {
    Loose,
    Pass,
    Cross,
    Corner,
    Carry,
    Breakaway,
    Race,
}

#[derive(Clone, Copy)]
struct Passage {
    name: &'static str,
    play: Play,
    player: (f32, f32),
    ball: (f32, f32, f32),
    velocity: (f32, f32, f32),
    rival: Option<(f32, f32)>,
}

impl Passage {
    // Measured from the centre of the player's own goal, in eighths of
    // a metre, with height in metres. Rotate the whole scene for the return leg.
    #[rustfmt::skip]
    fn cases() -> Vec<Self> {
        use Play::*;
        let mut plays = Vec::new();
        let mut add = |name,play,player,ball,velocity,rival| plays.push(Self{name,play,player,ball,velocity,rival});
        let stopped = (0.,0.,0.);
        add("loose", Loose, (182.,0.), (204.,0.,0.), stopped, None);
        add("spill", Loose, (740.,10.), (766.,9.,0.), (-0.12,0.,0.), None);
        add("behind", Loose, (200.,15.), (176.,19.,0.), stopped, None);
        add("diagonal", Loose, (150.,31.), (232.,-25.,0.), (-0.68,0.44,0.), None);
        add("bouncing", Loose, (708.,-8.), (615.,5.,1.1), (0.77,-0.1,-0.031), None);
        add("rolling", Loose, (196.,40.), (244.,54.,0.), (-0.31,0.,0.), None);
        add("touchline", Loose, (232.,-216.), (202.,-245.,0.), stopped, None);
        add("rebound", Race, (745.,14.), (775.,17.,0.), (-0.22,0.,0.), Some((715.,27.)));
        add("duel", Race, (156.,6.), (195.,-6.,0.), stopped, Some((238.,-7.)));
        add("chase", Race, (218.,-32.), (194.,-50.,0.), (-0.28,0.08,0.), Some((235.,-60.)));
        add("short_pass", Pass, (234.,0.), (154.,0.,0.), (0.75,0.,0.), None);
        add("backpass", Pass, (174.,24.), (279.,36.,0.), (-1.,-0.11,0.), None);
        add("through", Pass, (663.,-35.), (586.,-60.,0.), (1.12,0.25,0.), None);
        add("square", Pass, (743.,0.), (743.,126.,0.), (0.,-1.1,0.), None);
        add("cutback", Pass, (748.,15.), (818.,167.,0.), (-0.51,-1.16,0.), Some((771.,-45.)));
        add("pressure", Pass, (204.,-33.), (282.,-49.,0.), (-0.86,0.16,0.), Some((247.,6.)));
        add("switch", Pass, (630.,178.), (495.,-92.,1.8), (0.75,1.49,0.042), None);
        add("wide_pass", Pass, (611.,-195.), (518.,-193.,0.), (0.96,0.07,0.), None);
        add("high_cross", Cross, (774.,0.), (770.,165.,2.8), (0.05,-1.44,0.052), Some((789.,-29.)));
        add("low_cross", Cross, (758.,0.), (760.,-126.,0.11), (-0.02,1.34,0.), None);
        add("corner", Corner, (777.,-6.), (831.,205.,3.), (-0.4,-1.55,0.037), Some((782.,22.)));
        add("defend_corner", Corner, (63.,6.), (9.,-205.,3.), (0.4,1.55,0.037), Some((58.,-22.)));
        add("defend_cross", Cross, (72.,-4.), (67.,158.,3.), (0.04,-1.35,0.04), Some((92.,-8.)));
        add("intercept", Loose, (97.,12.), (142.,104.,0.), (-0.42,-1.,0.), Some((124.,-44.)));
        add("block", Breakaway, (79.,3.), (129.,1.,0.), (-0.42,0.,0.), Some((131.,1.)));
        add("recover", Breakaway, (178.,19.), (154.,7.,0.), (-0.38,0.,0.), Some((156.,7.)));
        add("wing", Breakaway, (103.,121.), (142.,169.,0.), (-0.38,-0.18,0.), Some((144.,170.)));
        add("finish", Carry, (730.,2.), (732.,2.,0.), (0.36,0.,0.), None);
        add("one_on_one", Carry, (686.,-23.), (688.,-22.,0.), (0.43,0.06,0.), Some((654.,-41.)));
        add("dribble", Carry, (630.,33.), (632.,33.,0.), (0.34,0.,0.), Some((687.,24.)));
        add("byline", Carry, (786.,162.), (788.,161.,0.), (0.31,-0.08,0.), Some((800.,114.)));
        add("under_pressure", Carry, (128.,-27.), (130.,-27.,0.), (0.13,0.,0.), Some((151.,-26.)));
        add("turn", Carry, (163.,48.), (161.,48.,0.), (-0.31,0.,0.), None);
        add("retreat", Carry, (80.8,10.1), (78.4,13.6,0.), (-0.30,-0.02,0.), None);
        add("near_post", Carry, (14.4,30.2), (12.8,28.7,0.), (-0.35,-0.087,0.), Some((28.,39.)));
        add("toward_goal", Carry, (30.,0.), (28.,0.,0.), (-0.35,0.,0.), None);
        add("away_from_goal", Carry, (30.,0.), (32.,0.,0.), (0.35,0.,0.), None);
        add("wide_retreat", Carry, (52.,130.), (50.,130.,0.), (-0.36,0.,0.), None);
        plays
    }

    fn run(self, role: PlayerPositionType, side: PlayerSide, seed: u64) -> Trace {
        let (home, away) = squads(shape_for(role));
        let players = MatchPlayerCollection::from_squads(&home, &away);
        let mut field = MatchField::new(840, 545, home, away);
        let mut ctx = MatchContext::new(&field, players, Score::new(1, 2), false, false);
        ctx.total_match_time = 900_000;
        ctx.rng = MatchRng::from_seed(seed);
        let player = field
            .players
            .iter()
            .find(|p| p.side == Some(side) && p.tactical_position.current_position == role)
            .unwrap();
        let id = player.id;
        let team = id / 100 * 100;
        let other = 300 - team;
        let dir = side.forward_dir_x();
        let goal = side.own_goal_x(840.);
        let at = |x: f32, y: f32, z: f32| Vector3::new(goal + dir * x, 272.5 + dir * y, z);
        let v = |(x, y, z)| Vector3::new(dir * x, dir * y, z);
        let velocity = v(self.velocity);
        let carrier = match self.play {
            Play::Breakaway => Some(other + 10),
            Play::Carry => Some(id),
            _ => None,
        };
        // Open a lane for the first touch. Both elevens remain active.
        for p in &mut field.players {
            p.velocity = Vector3::zeros();
            if p.id == id {
                p.position = at(self.player.0, self.player.1, 0.);
            } else if p.id == team {
                let (x, y) = if self.name == "retreat" {
                    (49., 9.)
                } else {
                    (17., 0.)
                };
                p.position = at(x, y, 0.);
            } else if p.id == other {
                p.position = at(813., 0., 0.);
            } else if p.id == other + 10
                && let Some((x, y)) = self.rival
            {
                p.position = at(x, y, 0.);
                p.velocity = v((-0.32, 0., 0.));
            } else {
                let slot = (p.id % 100 - 1) as f32;
                let x = if p.team_id == id / 100 { 352. } else { 488. };
                p.position = at(x + slot % 2. * 25., -216. + 48. * slot, 0.);
            }
            if carrier == Some(p.id) {
                let state = if p.tactical_position.current_position.is_defender() {
                    PlayerState::Defender(DefenderState::Running)
                } else if p.tactical_position.current_position.is_midfielder() {
                    PlayerState::Midfielder(MidfielderState::Running)
                } else {
                    PlayerState::Forward(ForwardState::Running)
                };
                p.transition_to(state, TransitionSource::Reset);
                p.velocity = match self.name {
                    "retreat" => v((-0.35, 0.08, 0.)),
                    "near_post" => v((-0.32, -0.12, 0.)),
                    _ => velocity,
                };
            }
        }
        let b = &mut field.ball;
        b.kickoff_taker = None;
        b.position = at(self.ball.0, self.ball.1, self.ball.2);
        b.velocity = velocity;
        b.current_tick_cached = ctx.current_tick();
        let delivery = matches!(self.play, Play::Pass | Play::Cross | Play::Corner);
        let coming_from_own = self.play == Play::Pass || (delivery && self.player.0 > 420.);
        let passer = if coming_from_own {
            team + if id == team + 1 { 2 } else { 1 }
        } else {
            other + 2
        };
        b.previous_owner = Some(passer);
        b.record_touch(passer, passer / 100, ctx.current_tick() - 50, true);
        if let Some(owner) = carrier {
            b.current_owner = Some(owner);
            b.controlled_by = Some(owner);
            b.carry_owner = Some(owner);
            b.carry_start_tick = ctx.current_tick() - 25;
            b.record_touch(owner, owner / 100, ctx.current_tick(), true);
        } else if delivery {
            b.record_passer(passer, passer / 100, ctx.current_tick() - 50);
            b.flags.in_flight_state = 60;
            if self.play == Play::Pass {
                b.pass_target_player_id = Some(id);
            } else {
                if self.play == Play::Corner {
                    b.pass_origin_restart = PassOriginRestart::Corner;
                }
                // Mirror a struck cross. Only a lofted delivery opens the aerial contest.
                let low = self.ball.2 < 0.5;
                b.cross_contest_resolved = low;
                b.pending_cross_type = Some(if low {
                    CrossType::DrivenLowCross
                } else {
                    CrossType::FloatedFarPost
                });
                b.pending_pass_was_cross = true;
                b.on_cross_struck(passer, passer / 100);
                let (receiver, (x, y)) = if coming_from_own {
                    (id, self.player)
                } else {
                    (other + 10, self.rival.unwrap())
                };
                let target = at(x, y, 0.);
                b.pass_target_player_id = Some(receiver);
                b.pending_pass_origin = Some(b.position);
                b.pending_pass_target = Some(target);
                b.pending_pass_aim = Some(target);
                b.flags.in_flight_state =
                    FlightProtection::for_pass(velocity, (target - b.position).xy().norm());
            }
        }
        Trace::simulate(self, field, ctx, id, side, seed)
    }
}

type Sample = (usize, [f32; 2], [f32; 3], Option<u32>, Option<u32>);

#[derive(Serialize)]
struct Trace {
    name: &'static str,
    id: u32,
    seed: u64,
    states: Vec<(usize, String)>,
    // Tick, player x/y, ball x/y/z, owner and controlling player. x is
    // always measured from the player's own line. Sample every 100 ms.
    path: Vec<Sample>,
    first_control: Option<usize>,
    released: bool,
    lost: usize,
    conceded: bool,
    scored: bool,
    taken_off: bool,
    closest: f32,
}

impl Trace {
    fn simulate(
        play: Passage,
        mut field: MatchField,
        mut ctx: MatchContext,
        id: u32,
        side: PlayerSide,
        seed: u64,
    ) -> Self {
        let mut trace = Self {
            name: play.name,
            id,
            seed,
            states: Vec::new(),
            path: Vec::new(),
            first_control: None,
            released: false,
            lost: 0,
            conceded: false,
            scored: false,
            taken_off: false,
            closest: f32::MAX,
        };
        let mut tick = GameTickContext::new(&field, &ctx.players);
        let mut events = EventCollection::new();
        let mut data = ResultMatchPositionData::empty();
        let dir = side.forward_dir_x();
        let depth = |x: f32| (x - side.own_goal_x(840.)) * dir;
        let mut previous = None;
        for t in 0..420 {
            let step = if t % 2 == 0 {
                Engine::game_tick_inner
            } else {
                Engine::game_tick_light
            };
            let controlled = field.ball.controlled_by;
            let position = field.get_player(id).unwrap().position;
            step(&mut field, &mut ctx, &mut data, &mut tick, &mut events);
            let p = field.get_player(id).unwrap();
            let b = &field.ball;
            let at = p.position;
            let ball = b.position;
            assert!(
                at.iter().chain(ball.iter()).all(|n| n.is_finite()),
                "{} {id} {seed} {t}",
                play.name
            );
            // Dismissals and injury removals park the player off the pitch.
            // That bookkeeping move ends his run and is not a step.
            if p.off_pitch {
                trace.taken_off = true;
                break;
            }
            let movement = (at - position).xy().norm();
            assert!(
                movement < 1.,
                "{} {id} {seed} moved {movement} in tick {t}",
                play.name
            );
            if previous != Some(p.state) {
                trace.states.push((t, p.state.to_string()));
                previous = Some(p.state);
            }
            if b.controlled_by == Some(id) {
                trace.first_control.get_or_insert(t);
            } else if controlled == Some(id) && b.current_owner == Some(id) {
                trace.lost += 1;
            }
            trace.closest = trace.closest.min((at - ball).xy().norm());
            trace.released |=
                b.last_release_player_id == Some(id) || b.last_shot_shooter_id == Some(id);
            let end = b.in_net.is_some() || b.restart_in_progress().is_some() || b.held_in_hands;
            if t % 10 == 0 || end || t == 419 {
                trace.path.push((
                    t,
                    [depth(at.x), (at.y - 272.5) * dir],
                    [depth(ball.x), (ball.y - 272.5) * dir, ball.z],
                    b.current_owner,
                    b.controlled_by,
                ));
            }
            if end {
                trace.conceded = b.in_net.is_some() && depth(ball.x) < 420.;
                trace.scored = b.in_net.is_some() && depth(ball.x) > 420.;
                break;
            }
            ctx.increment_time();
        }
        trace
    }

    fn check_control(&self, role: PlayerPositionType, side: PlayerSide) {
        let case = || format!("{role} {side:?} {} seed {}", self.name, self.seed);
        match self.name {
            "short_pass" | "through" => {
                assert!(
                    self.first_control.is_some() && self.closest <= Ball::AT_FEET,
                    "{} never settled the pass",
                    case()
                );
                assert_eq!(self.lost, 0, "{} chased his own touch", case());
            }
            "near_post" => assert!(
                self.released && !self.conceded,
                "{} failed to play the ball away from goal",
                case()
            ),
            "turn" => {
                // Starting at 0.31 units/tick, this uncontested turn has
                // four metres to brake before a further retreat is a fault.
                let limit = self.path[0].1[0] - 4. * 8.;
                assert!(
                    self.lost == 0
                        && self.path.iter().all(|(_, p, _, _, control)| {
                            *control != Some(self.id) || p[0] >= limit
                        }),
                    "{} kept pushing the ball backwards while turning",
                    case()
                );
            }
            // He starts directly under the incoming cross. He need not
            // win, but must be close enough to challenge for the ball.
            "high_cross" | "corner" if role == PlayerPositionType::Striker => assert!(
                self.closest < 8.,
                "{} left the dropping ball to return to formation",
                case()
            ),
            "low_cross" => assert!(
                self.first_control.is_some() || self.released,
                "{} missed the unopposed cross",
                case()
            ),
            _ => {}
        }
    }
}

#[test]
fn synthetic_outfield_control() {
    // All roles use real formation slots and both orientations. The
    // short pass requires a turn after receiving against the run.
    for role in roles() {
        for play in Passage::cases() {
            let aerial =
                role == PlayerPositionType::Striker && matches!(play.name, "high_cross" | "corner");
            if !aerial && !matches!(play.name, "short_pass" | "near_post" | "turn") {
                continue;
            }
            for side in [PlayerSide::Left, PlayerSide::Right] {
                play.run(role, side, 11).check_control(role, side);
            }
        }
    }
}

#[test]
#[ignore = "mirror all outfield passages across three seeds"]
fn synthetic_outfield_passages() {
    for role in roles() {
        let mut runs = Vec::new();
        for play in Passage::cases() {
            for side in [PlayerSide::Left, PlayerSide::Right] {
                for seed in [11, 42, 1703] {
                    let run = play.run(role, side, seed);
                    run.check_control(role, side);
                    runs.push(run);
                }
            }
        }
        export(REVIEW, &format!("{}-plays", role.get_short_name()), &runs);
        println!(
            "{role} {} plays, {} controlled, {} released, {} loose touches, {} goals against",
            runs.len(),
            runs.iter().filter(|r| r.first_control.is_some()).count(),
            runs.iter().filter(|r| r.released).count(),
            runs.iter().map(|r| r.lost).sum::<usize>(),
            runs.iter().filter(|r| r.conceded).count()
        );
    }
}

#[test]
#[ignore = "270 moving balls per role, varying speed, offset and angle"]
fn synthetic_outfield_grid() {
    for role in roles() {
        let mut results = Vec::new();
        for play in [Play::Loose, Play::Pass] {
            let mut controlled = 0;
            let mut lost = 0;
            for pace in [0.52, 0.8, 1.1] {
                for y in [-25., -14., 0., 14., 25.] {
                    for dy in [-0.32, 0., 0.32] {
                        for start in [-14., 0., 14.] {
                            let x = if role.is_defender() { 176. } else { 656. };
                            let passage = Passage {
                                name: "grid",
                                play,
                                player: (x, start),
                                ball: (x - 83., y - 83. * dy / pace, 0.),
                                velocity: (pace, dy, 0.),
                                rival: None,
                            };
                            let run = passage.run(role, PlayerSide::Left, 1703);
                            assert!(
                                run.lost <= 1,
                                "{role} {play:?} repeatedly lost the same touch at {pace} {y} {dy} {start}"
                            );
                            let took = run.first_control.is_some() || run.released;
                            controlled += usize::from(took);
                            lost += run.lost;
                            results.push((
                                format!("{play:?}"),
                                pace,
                                y,
                                dy,
                                start,
                                took,
                                run.lost,
                                run.closest,
                                run.states.len(),
                            ));
                        }
                    }
                }
            }
            println!(
                "{role} {play:?} controlled or released {controlled}/135, {lost} loose touches"
            );
        }
        export(REVIEW, &format!("{}-grid", role.get_short_name()), &results);
    }
}
