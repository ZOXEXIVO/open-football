//! **One read of the game for every midfielder without the ball.** The same
//! situation, put to a midfielder in each state he can hold without it, gets
//! one answer; one assignment chooses who closes a carrier; the phase is his
//! readiness on one place; the rungs of the duel hand to one another on the
//! spec's terms.

#![cfg(test)]

use super::goal_celebration_tests::squad;
use crate::r#match::defenders::states::DefenderMarkingState;
use crate::r#match::engine::ball::ball::motion::Reception;
use crate::r#match::engine::ball::ball::{
    AerialReach, AwaitedRestart, OffsideLine, PassOriginRestart, RestartQuiet,
};
use crate::r#match::engine::engine::FootballEngine;
use crate::r#match::engine::result::Score;
use crate::r#match::engine::teamplay::possession::TeamPossession;
use crate::r#match::events::Event;
use crate::r#match::midfielders::states::shared::{CarryHeading, LaneAhead, MidfielderRead};
use crate::r#match::midfielders::states::{
    MidfielderAttackSupportingState, MidfielderCreatingSpaceState, MidfielderDistanceShootingState,
    MidfielderDribblingState, MidfielderGuardingState, MidfielderHeadingState,
    MidfielderHoldingShapeState, MidfielderHoldingWidthState, MidfielderJockeyingState,
    MidfielderPressingState, MidfielderReturningState, MidfielderRunningState,
    MidfielderShootingState, MidfielderStandingState, MidfielderState,
    MidfielderSwitchingPlayState, MidfielderTacklingState, MidfielderTrackingBackState,
    MidfielderWalkingState,
};
use crate::r#match::player::events::{FoulSource, PlayerEvent};
use crate::r#match::player::state::{PlayerMatchState, PlayerState};
use crate::r#match::player::strategies::players::ops::defender_skill::DefenderSkillProfile;
use crate::r#match::player::strategies::players::ops::support::SupportOffer;
use crate::r#match::player::transition::TransitionSource;
use crate::r#match::shared_states::{ChallengeKind, ShapeTempo, StationKeeping, TackleEngagement};
use crate::r#match::{
    ActivityIntensity, ConditionContext, DefenceRefreshInputs, DefensivePlan, GameTickContext,
    MatchContext, MatchField, MatchPlayerCollection, MovementEffort, PlayerSide, StateChangeResult,
    StateProcessingContext, StateProcessingHandler,
};
use nalgebra::Vector3;

const HOME: u32 = 1;
const AWAY: u32 = 2;
const DCL: u32 = 102;
const ML: u32 = 105;
const MCL: u32 = 106;
const MCR: u32 = 107;
const MR: u32 = 108;
const HOME_MIDFIELD: [u32; 4] = [ML, MCL, MCR, MR];
const AWAY_MCL: u32 = 206;
const AWAY_MR: u32 = 208;
const AWAY_FL: u32 = 209;
const AWAY_FR: u32 = 210;

/// Every state a midfielder holds without the ball, below the loose-ball
/// rung.
const OFF_BALL: [MidfielderState; 11] = [
    MidfielderState::Standing,
    MidfielderState::Walking,
    MidfielderState::HoldingShape,
    MidfielderState::Returning,
    MidfielderState::TrackingBack,
    MidfielderState::Guarding,
    MidfielderState::Pressing,
    MidfielderState::Jockeying,
    MidfielderState::AttackSupporting,
    MidfielderState::CreatingSpace,
    MidfielderState::HoldingWidth,
];

/// Home on the left, defending x = 0, ten minutes in. Everyone parked at the
/// far end until a test stands him somewhere.
struct Pitch {
    field: MatchField,
    context: MatchContext,
    /// How long the man asked has been in his state, in AI ticks.
    in_state_time: u64,
}

impl Pitch {
    fn new() -> Self {
        let home = squad(HOME, 100);
        let away = squad(AWAY, 200);
        let players = MatchPlayerCollection::from_squads(&home, &away);
        let mut field = MatchField::new(840, 545, home, away);
        assert_eq!(field.side_of(HOME), PlayerSide::Left);
        field.ball.kickoff_taker = None;
        // Long after the last strike, so every man has read it and the
        // chase election has its rows.
        field.ball.current_tick_cached = 1_000;
        for (index, p) in field.players.iter_mut().enumerate() {
            p.velocity = Vector3::zeros();
            let x = if p.team_id == HOME { 780.0 } else { 820.0 };
            p.position = Vector3::new(x, 20.0 + (index % 11) as f32 * 48.0, 0.0);
        }
        let mut context = MatchContext::new(&field, players, Score::new(HOME, AWAY), false, false);
        context.total_match_time = 600_000;
        Pitch {
            field,
            context,
            in_state_time: 40,
        }
    }

    /// Both sides in a 4-4-2 block, lines 12.5 m apart: home's back four at
    /// `home_back`, the away back four at `away_back`, each keeper on his
    /// line.
    fn blocks(&mut self, home_back: f32, away_back: f32) -> &mut Self {
        const ACROSS: [f32; 4] = [90.0, 210.0, 335.0, 455.0];
        for (team, base, back, ahead) in [
            (HOME, 100, home_back, 100.0),
            (AWAY, 200, away_back, -100.0),
        ] {
            let keeper_x = if team == HOME { 20.0 } else { 820.0 };
            self.stand(base, keeper_x, 272.0);
            for (i, y) in ACROSS.iter().enumerate() {
                self.stand(base + 1 + i as u32, back, *y);
                self.stand(base + 5 + i as u32, back + ahead, *y);
            }
            self.stand(base + 9, back + 2.0 * ahead, ACROSS[1]);
            self.stand(base + 10, back + 2.0 * ahead, ACROSS[2]);
        }
        self
    }

    /// Both sides' tactical states and plans as the engine refreshes them,
    /// ten seconds into the possession: past the transition window.
    fn refresh(&mut self) -> &mut Self {
        for _ in 0..10 {
            self.refresh_after(100);
        }
        self
    }

    /// …and the tick the ball was won.
    fn refresh_won(&mut self) -> &mut Self {
        self.refresh_after(1)
    }

    fn refresh_after(&mut self, ticks: u32) -> &mut Self {
        let possession = TeamPossession::read(&self.field);
        FootballEngine::<840, 545>::refresh_tactical_states(
            &mut self.field,
            &mut self.context,
            possession,
            ticks,
        );
        self
    }

    fn stand(&mut self, id: u32, x: f32, y: f32) -> &mut Self {
        let p = self.field.get_player_mut(id).unwrap();
        p.position = Vector3::new(x, y, 0.0);
        p.velocity = Vector3::zeros();
        self
    }

    fn on_the_ball(&mut self, id: u32) -> &mut Self {
        let at = self.field.get_player(id).unwrap().position;
        self.field.ball.position = at;
        self.field.ball.velocity = Vector3::zeros();
        self.field.ball.current_owner = Some(id);
        self.field.ball.pass_target_player_id = None;
        self
    }

    fn plan(&mut self, holder: u32) -> &mut Self {
        DefensivePlan::refresh(
            &mut self.context.defence_home,
            &mut self.context.defence_away,
            &DefenceRefreshInputs {
                field: &self.field,
                possession_holder: Some(holder),
                home_team_id: HOME,
                away_team_id: AWAY,
                home_keeper_voice: 0.5,
                away_keeper_voice: 0.5,
            },
        );
        self
    }

    fn put_in(&mut self, id: u32, state: MidfielderState) {
        self.field
            .get_player_mut(id)
            .unwrap()
            .transition_to(PlayerState::Midfielder(state), TransitionSource::Reset);
    }

    fn with_ctx<R>(&self, id: u32, read: impl FnOnce(&StateProcessingContext) -> R) -> R {
        let tick = GameTickContext::new(&self.field, &self.context.players);
        let ctx = StateProcessingContext {
            in_state_time: self.in_state_time,
            player: self.field.get_player(id).unwrap(),
            context: &self.context,
            tick_context: &tick,
        };
        read(&ctx)
    }

    fn process(&mut self, id: u32, state: MidfielderState) -> Option<StateChangeResult> {
        self.put_in(id, state);
        self.with_ctx(id, |ctx| match state {
            MidfielderState::Standing => MidfielderStandingState::default().process(ctx),
            MidfielderState::Walking => MidfielderWalkingState::default().process(ctx),
            MidfielderState::HoldingShape => MidfielderHoldingShapeState::default().process(ctx),
            MidfielderState::Returning => MidfielderReturningState::default().process(ctx),
            MidfielderState::TrackingBack => MidfielderTrackingBackState::default().process(ctx),
            MidfielderState::Guarding => MidfielderGuardingState::default().process(ctx),
            MidfielderState::Pressing => MidfielderPressingState::default().process(ctx),
            MidfielderState::Jockeying => MidfielderJockeyingState::default().process(ctx),
            MidfielderState::AttackSupporting => {
                MidfielderAttackSupportingState::default().process(ctx)
            }
            MidfielderState::CreatingSpace => MidfielderCreatingSpaceState::default().process(ctx),
            MidfielderState::HoldingWidth => MidfielderHoldingWidthState::default().process(ctx),
            MidfielderState::Running => MidfielderRunningState::default().process(ctx),
            MidfielderState::Shooting => MidfielderShootingState::default().process(ctx),
            MidfielderState::DistanceShooting => {
                MidfielderDistanceShootingState::default().process(ctx)
            }
            MidfielderState::Tackling => MidfielderTacklingState::default().process(ctx),
            MidfielderState::Heading => MidfielderHeadingState::default().process(ctx),
            other => panic!("no handler wired for {other:?}"),
        })
    }

    fn velocity(&mut self, id: u32, state: MidfielderState) -> Vector3<f32> {
        self.put_in(id, state);
        self.with_ctx(id, |ctx| match state {
            MidfielderState::Walking => MidfielderWalkingState::default().velocity(ctx),
            MidfielderState::HoldingShape => MidfielderHoldingShapeState::default().velocity(ctx),
            MidfielderState::Guarding => MidfielderGuardingState::default().velocity(ctx),
            MidfielderState::Jockeying => MidfielderJockeyingState::default().velocity(ctx),
            MidfielderState::AttackSupporting => {
                MidfielderAttackSupportingState::default().velocity(ctx)
            }
            MidfielderState::CreatingSpace => MidfielderCreatingSpaceState::default().velocity(ctx),
            other => panic!("no handler wired for {other:?}"),
        })
        .expect("a velocity")
    }

    /// Where he goes from `state`: the state handed to, or `state` itself.
    fn answer(&mut self, id: u32, state: MidfielderState) -> MidfielderState {
        match self.process(id, state).and_then(|change| change.state) {
            None => state,
            Some(PlayerState::Midfielder(next)) => next,
            Some(other) => panic!("{state:?} handed a midfielder to {other:?}"),
        }
    }

    /// The read's answer, and every off-ball state's, which must be it.
    fn one_answer(&mut self, id: u32) -> MidfielderState {
        self.put_in(id, MidfielderState::Standing);
        let read = self.with_ctx(id, MidfielderRead::resolve);
        for state in OFF_BALL {
            assert_eq!(self.answer(id, state), read, "from {state:?}");
        }
        read
    }

    fn anchor(&self, id: u32) -> Vector3<f32> {
        self.with_ctx(id, |ctx| ctx.team().my_anchor())
    }
}

#[test]
fn a_midfielder_waits_for_volley_height_before_releasing_his_shot() {
    for (state, x) in [
        (MidfielderState::Shooting, 789.),
        (MidfielderState::DistanceShooting, 675.),
    ] {
        let mut pitch = Pitch::new();
        pitch.stand(MR, x, 247.).on_the_ball(MR);
        pitch.field.get_player_mut(MR).unwrap().pending_shot_reason = Some("MID_SHOOT");
        // The right attacking midfielder in seed 1967 sent four refused
        // shots while the same ball was still dropping from his chest.
        for height in [2.14, 2.02, 1.88, 1.74] {
            pitch.field.ball.position.z = height;
            assert!(pitch.process(MR, state).is_none());
        }
        pitch.field.ball.position.z = AerialReach::VOLLEY;
        let mut strike = pitch.process(MR, state).expect("the ball is playable");
        assert!(strike.events.drain().any(|e| matches!(e,
            Event::PlayerEvent(PlayerEvent::Shoot(shot)) if shot.reason == "MID_SHOOT"
        )));
    }
}

#[test]
fn shared_carry_scan_picks_the_same_heading_as_thirteen_lane_reads() {
    let mut pitch = Pitch::new();
    for (id, forward) in [(MCL, 1.0), (AWAY_MCL, -1.0)] {
        for (x, y) in [
            (420.0, 272.0),
            (110.0, 16.0),
            (685.5, 335.0),
            (740.0, 528.0),
        ] {
            pitch.blocks(180.0, 660.0).stand(id, x, y).on_the_ball(id);
            pitch.with_ctx(id, |ctx| {
                let from = ctx.player.position;
                let delta = ctx.player().opponent_goal_position() - from;
                let to_goal = delta.normalize();
                let turn_in = (1.0 - delta.norm() / 240.0).clamp(0.0, 1.0);
                let mut best = to_goal;
                let mut best_score = f32::MIN;
                for step in -6..=6 {
                    let angle = 1.2 * step as f32 / 6.0;
                    let heading = Vector3::new(forward * angle.cos(), angle.sin(), 0.0);
                    let reach = y + heading.y * 80.0;
                    if !(16.0..=529.0).contains(&reach) {
                        continue;
                    }
                    let gain =
                        (1.0 - turn_in) * heading.x * forward + turn_in * heading.dot(&to_goal);
                    let score = gain.max(0.0) * LaneAhead::read_along(ctx, heading).openness;
                    if score > best_score {
                        best = heading;
                        best_score = score;
                    }
                }
                assert_eq!(CarryHeading::aim(ctx), from + best * 40.0);
            });
        }
    }
}

// ── One answer from every state ─────────────────────────────────────────

#[test]
fn a_carrier_in_reach_is_contained_from_every_state() {
    let mut pitch = Pitch::new();
    pitch
        .stand(AWAY_FL, 300.0, 272.0)
        .on_the_ball(AWAY_FL)
        .stand(MCL, 290.0, 272.0)
        .plan(AWAY);
    assert_eq!(pitch.context.defence_home.presser(), Some(MCL));
    assert_eq!(pitch.one_answer(MCL), MidfielderState::Jockeying);
}

#[test]
fn a_carrier_near_a_midfielder_who_is_not_the_man_for_him_is_left() {
    let mut pitch = Pitch::new();
    pitch
        .stand(AWAY_FL, 300.0, 272.0)
        .on_the_ball(AWAY_FL)
        .stand(DCL, 294.0, 272.0)
        .stand(MCL, 300.0, 336.0)
        .plan(AWAY);
    assert_eq!(pitch.context.defence_home.presser(), Some(DCL));
    for state in OFF_BALL {
        let next = pitch.answer(MCL, state);
        assert!(
            !matches!(
                next,
                MidfielderState::Pressing | MidfielderState::Jockeying | MidfielderState::Tackling
            ),
            "from {state:?} he closed a carrier 8 m away who is not his: {next:?}"
        );
    }
}

#[test]
fn a_recovering_midfielder_needs_space_inside_the_zone_to_mark_again() {
    let mut pitch = Pitch::new();
    pitch.stand(AWAY_MCL, 330.0, 272.0).on_the_ball(AWAY_MCL);
    let anchor = pitch.anchor(MCL);
    let x = anchor.x + MidfielderRead::BOUND - 8.0;
    pitch
        .stand(MCL, x, anchor.y)
        .stand(AWAY_FL, x + 5.0, anchor.y);
    let refuses = |ctx: &StateProcessingContext| {
        let man = ctx
            .players()
            .opponents()
            .nearby(10.0)
            .find(|p| p.id == AWAY_FL)
            .unwrap();
        MidfielderRead::refuses(ctx, &man)
    };
    pitch.put_in(MCL, MidfielderState::Guarding);
    assert!(!pitch.with_ctx(MCL, refuses));
    pitch.put_in(MCL, MidfielderState::TrackingBack);
    assert!(pitch.with_ctx(MCL, refuses));
    pitch
        .stand(MCL, x - 30.0, anchor.y)
        .stand(AWAY_FL, x - 25.0, anchor.y);
    assert!(!pitch.with_ctx(MCL, refuses));
}

#[test]
fn a_presser_slows_for_a_head_on_duel_and_keeps_chasing_a_runner() {
    use crate::r#match::shared_states::ClosingPoint;
    let mut pitch = Pitch::new();
    pitch
        .stand(MCL, 400.0, 272.0)
        .stand(AWAY_MCL, 424.0, 272.0)
        .on_the_ball(AWAY_MCL);
    pitch.put_in(MCL, MidfielderState::Pressing);
    let desired = Vector3::new(0.45, 0.12, 0.0);
    let step = |ctx: &StateProcessingContext| {
        ClosingPoint::contain(ctx.player, ctx.tick_context, desired, 0.5, 10)
    };
    pitch.field.get_player_mut(AWAY_MCL).unwrap().velocity.x = -0.3;
    assert_eq!(pitch.with_ctx(MCL, step), desired);
    pitch.field.ball.controlled_by = Some(AWAY_MCL);
    let close = pitch.with_ctx(MCL, step);
    assert!(close.x < 0.2 && close.x > -0.3);
    assert_eq!(close.y, desired.y);
    pitch.field.get_player_mut(AWAY_MCL).unwrap().velocity.x = 0.3;
    assert_eq!(pitch.with_ctx(MCL, step), desired);
}

#[test]
fn off_ball_players_separate_but_a_loose_ball_race_is_unimpeded() {
    use crate::r#match::shared_states::OffBallSpacing;
    let mut pitch = Pitch::new();
    pitch
        .stand(AWAY_MCL, 680.0, 272.0)
        .on_the_ball(AWAY_MCL)
        .stand(MCL, 400.0, 272.0)
        .stand(AWAY_FL, 400.0, 272.0);
    let movement = |ctx: &StateProcessingContext| {
        OffBallSpacing::adjust(ctx.player, ctx.tick_context, Vector3::y() * 0.1, 0.5)
    };
    pitch.put_in(MCL, MidfielderState::Guarding);
    let step = pitch.with_ctx(MCL, movement);
    assert!(step.x > 0.0);
    assert_eq!(step.y, 0.1);
    pitch.put_in(MCL, MidfielderState::TakeBall);
    pitch.field.ball.current_owner = None;
    assert_eq!(pitch.with_ctx(MCL, movement), Vector3::y() * 0.1);
    pitch.stand(MCR, 399.0, 272.0).on_the_ball(MCR);
    pitch.field.ball.controlled_by = Some(MCR);
    assert!(pitch.with_ctx(MCL, movement).x > 0.0);
}

#[test]
fn a_midfielder_tracks_back_for_depth_and_slides_for_a_switch() {
    use crate::r#match::team::ShapeStation;
    let mut pitch = Pitch::new();
    let anchor = pitch.anchor(MCL);
    let recover = |p: &Pitch| p.with_ctx(MCL, ShapeStation::should_recover);
    pitch.put_in(MCL, MidfielderState::HoldingShape);
    pitch.stand(MCL, anchor.x, anchor.y + 120.0);
    assert!(!recover(&pitch));
    pitch.stand(MCL, anchor.x + 120.0, anchor.y);
    assert!(recover(&pitch));
    pitch.put_in(MCL, MidfielderState::TrackingBack);
    pitch.stand(MCL, anchor.x + 64.0, anchor.y);
    assert!(recover(&pitch));
    pitch.stand(MCL, anchor.x + 40.0, anchor.y);
    assert!(!recover(&pitch));
}

#[test]
fn a_shape_adjustment_eases_with_distance_and_preserves_a_receivers_run() {
    use crate::r#match::player::state::PlayerMatchState;
    let mut pitch = Pitch::new();
    pitch.stand(MCL, 200.0, 272.0);
    pitch.put_in(MCL, MidfielderState::HoldingShape);
    let pace = |ctx: &StateProcessingContext| {
        PlayerMatchState::positioning_speed(ctx.player, ctx.context, ctx.tick_context, 0.5)
    };
    pitch.stand(AWAY_MCL, 700.0, 272.0).on_the_ball(AWAY_MCL);
    let far = pitch.with_ctx(MCL, pace);
    pitch.stand(AWAY_MCL, 400.0, 272.0).on_the_ball(AWAY_MCL);
    let middle = pitch.with_ctx(MCL, pace);
    pitch.stand(AWAY_MCL, 240.0, 272.0).on_the_ball(AWAY_MCL);
    let near = pitch.with_ctx(MCL, pace);
    assert!(far < middle && middle < near, "{far} {middle} {near}");
    pitch.field.ball.pass_target_player_id = Some(MCL);
    assert_eq!(pitch.with_ctx(MCL, pace), 0.5);
}

#[test]
fn a_marked_man_is_marked_from_every_state() {
    let mut pitch = Pitch::new();
    pitch
        .stand(AWAY_MCL, 600.0, 272.0)
        .on_the_ball(AWAY_MCL)
        .stand(MCR, 590.0, 272.0)
        .stand(AWAY_FL, 420.0, 200.0)
        .stand(MCL, 440.0, 230.0)
        .plan(AWAY);
    assert_eq!(pitch.context.defence_home.mark_of(MCL), Some(AWAY_FL));
    assert_eq!(pitch.one_answer(MCL), MidfielderState::Guarding);
}

/// Game units a tick, in metres a second.
const MS: f32 = 12.5;

#[test]
fn the_near_midfielder_tracks_an_incoming_runner_before_backing_up_the_press() {
    let mut pitch = Pitch::new();
    pitch
        .stand(AWAY_MCL, 184.0, 311.0)
        .stand(MCR, 178.0, 316.0)
        .stand(MCL, 183.0, 343.0)
        .stand(AWAY_FL, 175.0, 345.0)
        .on_the_ball(AWAY_MCL);
    pitch.field.get_player_mut(AWAY_FL).unwrap().velocity = Vector3::new(-0.45, -0.1, 0.0);
    pitch.plan(AWAY);
    assert_eq!(pitch.context.defence_home.presser(), Some(MCR));
    assert_eq!(pitch.context.defence_home.mark_of(MCL), Some(AWAY_FL));
    assert_eq!(pitch.one_answer(MCL), MidfielderState::Guarding);
    assert!(pitch.velocity(MCL, MidfielderState::Guarding).x < 0.0);

    pitch.field.get_player_mut(AWAY_FL).unwrap().velocity.x = 0.45;
    pitch.plan(AWAY);
    assert_eq!(pitch.context.defence_home.cover(), Some(MCL));
}

#[test]
fn a_marker_brakes_relative_to_the_runner_without_stopping_the_run() {
    let mut pitch = Pitch::new();
    pitch.stand(MCL, 95.0, 272.0);
    pitch.with_ctx(MCL, |ctx| {
        let run = Vector3::y() * 0.1;
        let step = |gap| StationKeeping::track_runner(ctx, 10, run, Vector3::x() * gap);
        assert_eq!(step(0.0), run);
        let near = step(6.0);
        assert!(near.x > 0.0 && near.x < step(18.0).x);
        assert_eq!(near.y, run.y);
        let brake = MovementEffort::accel_budget(ctx.player, 10, false);
        assert!(near.x * near.x <= brake * 6.0 + 1e-6);
    });
}

#[test]
fn the_marker_of_a_walking_man_walks() {
    let mut pitch = Pitch::new();
    pitch
        .stand(AWAY_MCL, 600.0, 272.0)
        .on_the_ball(AWAY_MCL)
        .stand(MCR, 590.0, 272.0)
        .stand(AWAY_FL, 420.0, 200.0)
        .stand(MCL, 440.0, 230.0)
        .plan(AWAY);
    assert_eq!(pitch.context.defence_home.mark_of(MCL), Some(AWAY_FL));
    // His man strolls across the pitch at 1.25 m/s; the marker is walked
    // along with him until he is in position.
    let stroll = Vector3::new(0.0, 0.1, 0.0);
    pitch.field.get_player_mut(AWAY_FL).unwrap().velocity = stroll;
    let mut speed = 0.0;
    for _ in 0..120 {
        let v = pitch.velocity(MCL, MidfielderState::Guarding);
        speed = v.xy().norm();
        let marker = pitch.field.get_player_mut(MCL).unwrap();
        marker.position += Vector3::new(v.x, v.y, 0.0);
        marker.velocity = v;
        pitch.field.get_player_mut(AWAY_FL).unwrap().position += stroll;
    }
    assert!(
        speed * MS <= 2.0,
        "{} m/s on a man walking at 1.25",
        speed * MS
    );
}

// ── The pace the play asks for ───────────────────────────────────────────

#[test]
fn a_reserved_pass_cannot_pay_for_the_next_pass_before_it_arrives() {
    let mut pitch = Pitch::new();
    pitch.stand(MCL, 350.0, 272.0).on_the_ball(MCL);
    let ball = &mut pitch.field.ball;
    ball.pass_target_player_id = Some(MCL);
    ball.controlled_by = None;
    ball.ownership_duration = 180;
    let read = |p: &Pitch| {
        p.with_ctx(MCL, |ctx| {
            (
                ctx.ball().has_stable_possession(),
                ctx.ball().preparing_to_pass(),
            )
        })
    };
    assert_eq!(read(&pitch), (false, true));

    let ball = &mut pitch.field.ball;
    ball.pass_target_player_id = None;
    ball.controlled_by = Some(MCL);
    ball.carry_owner = Some(MCL);
    ball.carry_start_tick = 1_000;
    ball.current_tick_cached = 1_001;
    ball.reception = Some(Reception {
        by: MCL,
        velocity: Vector3::new(1.0, 0.0, 0.0),
    });
    assert_eq!(read(&pitch), (false, true));
    pitch.field.ball.current_tick_cached = 1_005;
    assert_eq!(read(&pitch), (true, true));
    pitch.field.ball.current_tick_cached = 1_160;
    assert_eq!(read(&pitch), (true, false));
}

#[test]
fn a_pass_in_stride_preserves_speed_and_first_touch_shortens_recovery() {
    let mut pitch = Pitch::new();
    pitch.stand(MCL, 350.0, 272.0).on_the_ball(MCL);
    let ball = &mut pitch.field.ball;
    ball.carry_owner = Some(MCL);
    ball.controlled_by = Some(MCL);
    ball.carry_start_tick = 1_000;
    ball.current_tick_cached = 1_050;
    ball.reception = Some(Reception {
        by: MCL,
        velocity: Vector3::new(1.6, 0.0, 0.0),
    });

    let speed = |p: &Pitch| {
        p.with_ctx(MCL, |ctx| {
            PlayerMatchState::reception_speed(ctx.player, ctx.tick_context, 0.5)
        })
    };
    let runner = pitch.field.get_player_mut(MCL).unwrap();
    runner.velocity = Vector3::new(0.5, 0.0, 0.0);
    runner.skills.physical.agility = 10.0;
    runner.skills.technical.first_touch = 5.0;
    assert_eq!(speed(&pitch), 0.5);

    pitch.field.get_player_mut(MCL).unwrap().velocity = Vector3::new(0.0, 0.5, 0.0);
    let across = speed(&pitch);
    assert!(across < 0.5);
    let skills = &mut pitch.field.get_player_mut(MCL).unwrap().skills;
    skills.technical.first_touch = 18.0;
    assert!(
        speed(&pitch) > across,
        "quicker recovery with agility unchanged"
    );

    pitch.field.ball.current_tick_cached = 1_120;
    assert_eq!(
        speed(&pitch),
        0.5,
        "a past reception no longer slows the carrier"
    );
}

#[test]
fn pressure_cuts_the_scan_short_but_a_moving_receiver_still_has_to_settle() {
    let mut pitch = Pitch::new();
    pitch.stand(MCL, 350.0, 272.0).on_the_ball(MCL);
    let player = pitch.field.get_player_mut(MCL).unwrap();
    player.velocity.x = 0.4;
    player.skills.mental.vision = 14.0;
    player.skills.mental.decisions = 14.0;
    player.skills.technical.first_touch = 14.0;
    player.skills.technical.technique = 14.0;
    let ball = &mut pitch.field.ball;
    ball.carry_owner = Some(MCL);
    ball.controlled_by = Some(MCL);
    ball.carry_start_tick = 1_000;
    ball.current_tick_cached = 1_140;
    ball.reception = Some(Reception {
        by: MCL,
        velocity: Vector3::new(1.6, 0.0, 0.0),
    });
    let preparing = |p: &Pitch| p.with_ctx(MCL, |ctx| ctx.ball().preparing_to_pass());
    assert!(preparing(&pitch));
    pitch.stand(AWAY_MCL, 358.0, 272.0);
    assert!(!preparing(&pitch));
    pitch.field.ball.current_tick_cached = 1_060;
    assert!(preparing(&pitch));
}

#[test]
fn a_clean_first_touch_buys_time_against_a_fast_delivery() {
    let mut pitch = Pitch::new();
    pitch.stand(MCL, 350.0, 272.0).on_the_ball(MCL);
    let ball = &mut pitch.field.ball;
    ball.carry_owner = Some(MCL);
    ball.controlled_by = Some(MCL);
    ball.carry_start_tick = 1_000;
    ball.current_tick_cached = 1_080;
    ball.reception = Some(Reception {
        by: MCL,
        velocity: Vector3::new(1.6, 0.0, 0.0),
    });
    let preparing = |p: &Pitch| p.with_ctx(MCL, |ctx| ctx.ball().preparing_to_pass());
    let skills = &mut pitch.field.get_player_mut(MCL).unwrap().skills;
    skills.mental.vision = 16.0;
    skills.mental.decisions = 16.0;
    skills.technical.first_touch = 19.0;
    skills.technical.technique = 19.0;
    assert!(!preparing(&pitch), "already able to distribute");
    let skills = &mut pitch.field.get_player_mut(MCL).unwrap().skills;
    skills.technical.first_touch = 6.0;
    skills.technical.technique = 6.0;
    assert!(preparing(&pitch), "still bringing the ball under control");
    pitch.field.ball.reception.as_mut().unwrap().velocity.x = 0.3;
    assert!(!preparing(&pitch), "a gentle ball takes less time");
}

#[test]
fn time_to_settle_is_only_taken_when_there_is_room() {
    let mut pitch = Pitch::new();
    let settling = |p: &Pitch| p.with_ctx(MCL, |ctx| ctx.ball().settling_in_space());
    pitch.stand(MCL, 350.0, 272.0).on_the_ball(MCL);
    pitch.field.ball.ownership_duration = 400;
    pitch.field.ball.carry_owner = Some(MCL);
    pitch.field.ball.carry_start_tick = 395;
    pitch.field.ball.current_tick_cached = 400;
    assert!(settling(&pitch));
    pitch.field.ball.current_tick_cached = 700;
    assert!(!settling(&pitch));
    pitch.field.ball.carry_start_tick = 695;
    pitch.stand(AWAY_MCL, 365.0, 272.0);
    assert!(!settling(&pitch), "under pressure");
    pitch.stand(MCL, 750.0, 272.0).on_the_ball(MCL);
    assert!(!settling(&pitch), "in shooting range");
}

#[test]
fn an_adjustment_to_hold_a_lane_is_never_accelerated_to_a_sprint() {
    let mut pitch = Pitch::new();
    pitch
        .stand(MCL, 400.0, 272.0)
        .stand(AWAY_FL, 320.0, 272.0)
        .on_the_ball(AWAY_FL);
    let place = Vector3::new(300.0, 272.0, 0.0);
    let requested = Vector3::new(-0.035, 0.0, 0.0);
    let movement = pitch.with_ctx(MCL, |ctx| {
        ShapeTempo::midfielder(ctx, place).steer(ctx.player.position, place, requested)
    });
    assert_eq!(movement, requested);
}

#[test]
fn far_from_the_play_he_walks() {
    // His own side on the ball 50 m from his place.
    let mut pitch = Pitch::new();
    pitch.stand(109, 700.0, 230.0).on_the_ball(109).refresh();
    let place = pitch.anchor(MCL);
    pitch.field.get_player_mut(109).unwrap().position.x = place.x + 400.0;
    pitch.field.ball.position.x = place.x + 400.0;
    for off in [0.0, 80.0] {
        pitch.stand(MCL, place.x - off, place.y);
        let pace = pitch.with_ctx(MCL, |ctx| ShapeTempo::midfielder(ctx, place).pace());
        assert!(
            pace * MS <= 2.0,
            "{} m/s from {} m off his place",
            pace * MS,
            off / 8.0
        );
    }
}

#[test]
fn with_the_ball_in_behind_him_he_runs_back_at_full_effort() {
    let mut pitch = Pitch::new();
    pitch
        .stand(MCL, 400.0, 272.0)
        .stand(AWAY_FL, 300.0, 272.0)
        .on_the_ball(AWAY_FL)
        .plan(AWAY);
    for state in [
        MidfielderState::Walking,
        MidfielderState::HoldingShape,
        MidfielderState::TrackingBack,
    ] {
        pitch.put_in(MCL, state);
        let place = pitch.anchor(MCL);
        let effort = pitch.with_ctx(MCL, |ctx| ShapeTempo::midfielder(ctx, place).effort());
        assert_eq!(effort, 1.0, "from {state:?}");
    }
}

#[test]
fn with_the_ball_dead_he_walks_into_his_place() {
    let mut pitch = Pitch::new();
    pitch.stand(AWAY_MR, 600.0, 545.0).on_the_ball(AWAY_MR);
    pitch.field.ball.current_owner = None;
    let now = pitch.context.current_tick();
    pitch.field.ball.awaiting_restart = Some(AwaitedRestart {
        taker_id: AWAY_MR,
        spot: Vector3::new(600.0, 545.0, 0.0),
        take_from: None,
        settled: true,
        carrying: false,
        origin: PassOriginRestart::ThrowIn,
        awarded_tick: now,
        patience_ticks: AwaitedRestart::PATIENCE_TICKS,
        settled_tick: None,
        hold: None,
        quiet: RestartQuiet::default(),
    });
    pitch.put_in(MCL, MidfielderState::Returning);
    let place = pitch.anchor(MCL);
    pitch.stand(MCL, place.x + 64.0, place.y);
    let pace = pitch.with_ctx(MCL, |ctx| ShapeTempo::midfielder(ctx, place).pace());
    assert!(
        pace * MS <= 1.6,
        "{} m/s, 8 m from his place with the ball dead",
        pace * MS
    );
}

#[test]
fn out_of_his_place_with_no_job_he_tracks_back_from_every_state() {
    let mut pitch = Pitch::new();
    let place = pitch.anchor(MCL);
    pitch
        .stand(AWAY_MCL, 600.0, 60.0)
        .on_the_ball(AWAY_MCL)
        .stand(MCR, 595.0, 70.0)
        .stand(MCL, place.x + 200.0, place.y)
        .plan(AWAY);
    assert_eq!(pitch.context.defence_home.presser(), Some(MCR));
    assert_eq!(pitch.one_answer(MCL), MidfielderState::TrackingBack);
}

/// The election gives this one to nobody he can beat to it, so it is the
/// other half of the loose-ball rung: a ball in flight coming to him.
#[test]
fn a_ball_coming_to_him_is_met_from_every_state() {
    let mut pitch = Pitch::new();
    pitch
        .stand(AWAY_MR, 600.0, 272.0)
        .on_the_ball(AWAY_MR)
        .stand(MCL, 300.0, 300.0)
        .plan(AWAY);
    let at = pitch.field.get_player(MCL).unwrap().position;
    let (start, end) = (
        at + Vector3::new(60.0, 0.0, 0.0),
        at - Vector3::new(50.0, 0.0, 0.0),
    );
    let ball = &mut pitch.field.ball;
    ball.position = start;
    ball.velocity = (end - start).normalize() * 2.0;
    ball.current_owner = None;
    ball.pass_target_player_id = Some(AWAY_MR);
    ball.cached_landing_position = start;
    ball.flags.in_flight_state = 10;
    ball.pending_pass_aim = Some(end);
    ball.current_tick_cached = 1_000;
    ball.last_release_tick = 0;
    let answer = pitch.one_answer(MCL);
    assert!(
        matches!(
            answer,
            MidfielderState::Intercepting | MidfielderState::TakeBall
        ),
        "{answer:?}"
    );
}

#[test]
fn the_ball_lost_sends_nobody_on_with_his_attacking_job() {
    let mut pitch = Pitch::new();
    pitch
        .stand(AWAY_MCL, 300.0, 272.0)
        .on_the_ball(AWAY_MCL)
        .stand(MCL, 520.0, 200.0);
    for state in [
        MidfielderState::AttackSupporting,
        MidfielderState::CreatingSpace,
        MidfielderState::HoldingWidth,
    ] {
        pitch.put_in(MCL, state);
        let read = pitch.with_ctx(MCL, MidfielderRead::resolve);
        assert_eq!(pitch.answer(MCL, state), read, "from {state:?}");
        assert_ne!(read, state);
    }
}

// ── One assignment ──────────────────────────────────────────────────────

#[test]
fn the_best_chaser_does_not_close_another_mans_carrier() {
    let mut pitch = Pitch::new();
    pitch
        .stand(AWAY_FL, 300.0, 272.0)
        .on_the_ball(AWAY_FL)
        .stand(MCR, 296.0, 290.0)
        .plan(AWAY);
    assert_eq!(pitch.context.defence_home.presser(), Some(MCR));
    pitch.stand(MCL, 300.0, 260.0);
    assert!(
        pitch.with_ctx(MCL, |ctx| ctx.team().is_best_player_to_chase_ball()),
        "he would win the race to the carrier's feet"
    );
    for state in OFF_BALL {
        let next = pitch.answer(MCL, state);
        assert!(
            !matches!(next, MidfielderState::Pressing | MidfielderState::Jockeying),
            "from {state:?} he took the presser's carrier: {next:?}"
        );
    }
}

#[test]
fn nobody_named_the_best_placed_closes_him() {
    let mut pitch = Pitch::new();
    pitch
        .stand(AWAY_FL, 300.0, 272.0)
        .on_the_ball(AWAY_FL)
        .stand(MCL, 330.0, 272.0);
    assert_eq!(pitch.context.defence_home.presser(), None);
    assert_eq!(
        pitch.answer(MCL, MidfielderState::Walking),
        MidfielderState::Pressing
    );
}

// ── Readiness ───────────────────────────────────────────────────────────

#[test]
fn far_from_the_play_he_is_relaxed() {
    let mut pitch = Pitch::new();
    let place = pitch.anchor(MCL);
    pitch
        .stand(AWAY_MCL, place.x + 400.0, 272.0)
        .on_the_ball(AWAY_MCL)
        .stand(MCL, place.x, place.y);
    assert_eq!(
        pitch.with_ctx(MCL, MidfielderRead::resolve),
        MidfielderState::Walking
    );
}

#[test]
fn the_ball_lost_near_him_has_him_alert() {
    let mut pitch = Pitch::new();
    let place = pitch.anchor(MCL);
    pitch
        .stand(AWAY_MCL, place.x + 280.0, place.y)
        .on_the_ball(AWAY_MCL)
        .stand(MCL, place.x, place.y);
    for state in [MidfielderState::Walking, MidfielderState::HoldingShape] {
        assert_eq!(
            pitch.answer(MCL, state),
            MidfielderState::HoldingShape,
            "from {state:?}"
        );
    }
}

#[test]
fn the_same_place_in_both_phases() {
    let mut pitch = Pitch::new();
    let place = pitch.anchor(MCL);
    pitch
        .stand(AWAY_MCL, place.x + 280.0, place.y)
        .on_the_ball(AWAY_MCL)
        .stand(MCL, place.x - 60.0, place.y - 30.0);
    let to_place = (place - Vector3::new(place.x - 60.0, place.y - 30.0, 0.0)).normalize();
    for state in [MidfielderState::Walking, MidfielderState::HoldingShape] {
        let v = pitch.velocity(MCL, state);
        assert!(
            v.normalize().dot(&to_place) > 0.99,
            "{state:?} steers somewhere else: {v:?}"
        );
    }
}

// ── Recovery ────────────────────────────────────────────────────────────

#[test]
fn with_the_ball_behind_him_he_tracks_back() {
    let mut pitch = Pitch::new();
    let place = pitch.anchor(MCL);
    pitch
        .stand(AWAY_MCL, place.x - 40.0, 480.0)
        .on_the_ball(AWAY_MCL)
        .stand(DCL, place.x - 50.0, 470.0)
        .stand(MCL, place.x + 200.0, place.y)
        .plan(AWAY);
    assert_eq!(pitch.context.defence_home.presser(), Some(DCL));
    assert_eq!(
        pitch.with_ctx(MCL, MidfielderRead::resolve),
        MidfielderState::TrackingBack
    );
}

// ── Marking ─────────────────────────────────────────────────────────────

#[test]
fn a_man_given_to_another_player_is_left_to_him() {
    let mut pitch = Pitch::new();
    pitch
        .stand(AWAY_MCL, 600.0, 272.0)
        .on_the_ball(AWAY_MCL)
        .stand(MCR, 590.0, 272.0)
        .stand(AWAY_FL, 420.0, 200.0)
        .stand(DCL, 410.0, 200.0)
        .plan(AWAY);
    assert_eq!(pitch.context.defence_home.mark_of(DCL), Some(AWAY_FL));
    pitch.stand(AWAY_FR, 440.0, 240.0).stand(MCL, 430.0, 225.0);
    assert_eq!(pitch.context.defence_home.mark_of(MCL), None);
    let man = pitch.with_ctx(MCL, MidfielderRead::man).map(|m| m.id);
    assert_eq!(man, Some(AWAY_FR), "he took a man the plan gave to another");
}

#[test]
fn tight_near_goal_off_in_midfield() {
    let pitch = Pitch::new();
    let own_goal = pitch.context.goal_positions.left;
    let tight = pitch.with_ctx(MCL, |ctx| {
        DefenderSkillProfile::from_ctx(ctx).ideal_marking_distance
    });
    let at = |metres: f32| own_goal + Vector3::new(metres * 8.0, 0.0, 0.0);
    let near = DefenderMarkingState::stand_off(own_goal, at(20.0), tight);
    let far = DefenderMarkingState::stand_off(own_goal, at(50.0), tight);
    assert!(near <= 14.0, "{} m off a man 20 m out", near / 8.0);
    assert!(
        far <= 20.0 && far >= near,
        "{} m off a man 50 m out",
        far / 8.0
    );
}

// ── The duel ────────────────────────────────────────────────────────────

/// The carrier `gap` units in front of a goal-side midfielder who is the
/// plan's presser, in midfield.
fn duel(gap: f32) -> Pitch {
    let mut pitch = Pitch::new();
    pitch
        .stand(AWAY_FL, 340.0 + gap, 272.0)
        .on_the_ball(AWAY_FL)
        .stand(MCL, 340.0, 272.0)
        .plan(AWAY);
    assert_eq!(pitch.context.defence_home.presser(), Some(MCL));
    pitch
}

#[test]
fn a_closing_midfielder_on_cooldown_contains() {
    let mut pitch = duel(TackleEngagement::COMMIT - 2.0);
    pitch.field.get_player_mut(MCL).unwrap().tackle_cooldown = 100;
    assert_eq!(
        pitch.answer(MCL, MidfielderState::Pressing),
        MidfielderState::Jockeying
    );
}

#[test]
fn a_midfielder_who_declines_the_challenge_keeps_containing() {
    let mut pitch = duel(TackleEngagement::CONTACT - 2.0);
    pitch.field.get_player_mut(MCL).unwrap().tackle_cooldown = 100;
    for _ in 0..50 {
        let change = pitch.process(MCL, MidfielderState::Jockeying);
        assert!(
            change.and_then(|c| c.state).is_none(),
            "he left his containment"
        );
    }
    let carrier = pitch.field.get_player(AWAY_FL).unwrap().position;
    let me = pitch.field.get_player(MCL).unwrap().position;
    assert!(me.x < carrier.x, "goal-side");
    // Standing on the carrier's goal side, he holds it rather than running
    // into the man and the ball.
    let v = pitch.velocity(MCL, MidfielderState::Jockeying);
    let to_ball = (pitch.field.ball.position - me).normalize();
    assert!(v.dot(&to_ball) <= 0.05, "he runs at the ball: {v:?}");
}

#[test]
fn a_carrier_beyond_disengage_is_closed_down_again() {
    let mut pitch = duel(TackleEngagement::DISENGAGE + 8.0);
    assert_eq!(
        pitch.answer(MCL, MidfielderState::Jockeying),
        MidfielderState::Pressing
    );
}

#[test]
fn a_carrier_who_releases_the_ball_hands_him_to_the_read() {
    let mut pitch = duel(TackleEngagement::CONTACT);
    pitch.field.ball.current_owner = None;
    pitch.field.ball.velocity = Vector3::new(2.0, 0.0, 0.0);
    pitch.put_in(MCL, MidfielderState::Jockeying);
    let read = pitch.with_ctx(MCL, MidfielderRead::resolve);
    assert_eq!(pitch.answer(MCL, MidfielderState::Jockeying), read);
    assert_ne!(read, MidfielderState::Jockeying);
}

#[test]
fn the_licence_passing_to_another_man_sends_him_to_the_read() {
    let mut pitch = Pitch::new();
    pitch
        .stand(AWAY_FL, 300.0, 272.0)
        .on_the_ball(AWAY_FL)
        .stand(DCL, 294.0, 272.0)
        .plan(AWAY)
        .stand(MCL, 380.0, 272.0);
    assert_eq!(pitch.context.defence_home.presser(), Some(DCL));
    pitch.put_in(MCL, MidfielderState::Pressing);
    let read = pitch.with_ctx(MCL, MidfielderRead::resolve);
    assert_ne!(read, MidfielderState::Pressing);
    assert_eq!(pitch.answer(MCL, MidfielderState::Pressing), read);
}

/// A block tackle staged on a midfielder in contact with the carrier, rolled
/// `rolls` times: every roll leaves `Tackling` in the tick it was made, as
/// one of the three outcomes.
fn challenges(rolls: usize, arriving: Vector3<f32>, set_ticks: u16) -> [usize; 3] {
    let mut pitch = duel(TackleEngagement::CONTACT - 2.0);
    let challenger = pitch.field.get_player_mut(MCL).unwrap();
    challenger.velocity = arriving;
    challenger.contact_ticks = set_ticks;
    let mut seen = [0usize; 3];
    for _ in 0..rolls {
        pitch.put_in(MCL, MidfielderState::Tackling);
        pitch.field.get_player_mut(MCL).unwrap().staged_challenge = Some(ChallengeKind::Block);
        let mut change = pitch
            .with_ctx(MCL, |ctx| MidfielderTacklingState::default().process(ctx))
            .expect("a challenge is decided on entry");
        assert!(change.start_tackle_cooldown);
        let events: Vec<Event> = change.events.drain().collect();
        let won = events
            .iter()
            .any(|e| matches!(e, Event::PlayerEvent(PlayerEvent::TacklingBall(MCL))));
        let fouled = events.iter().any(|e| {
            matches!(e, Event::PlayerEvent(PlayerEvent::CommitFoul(foul))
                if foul.fouled == AWAY_FL && foul.source == FoulSource::Tackle)
        });
        let missed = change.missed_challenge == Some(ChallengeKind::Block)
            && change.state.is_none()
            && events.is_empty();
        assert!(
            !events
                .iter()
                .any(|e| matches!(e, Event::PlayerEvent(PlayerEvent::ClaimBall(_)))),
            "the challenge claimed a ball of its own"
        );
        assert_eq!(
            [won, fouled, missed].iter().filter(|o| **o).count(),
            1,
            "a challenge has exactly one outcome"
        );
        seen[[won, fouled, missed].iter().position(|o| *o).unwrap()] += 1;
    }
    seen
}

#[test]
fn a_challenge_is_won_fouled_or_missed_in_the_tick_it_is_made() {
    let [won, fouled, missed] = challenges(3000, Vector3::zeros(), 0);
    assert!(won > 0, "never won");
    assert!(fouled > 0, "never a foul");
    assert!(missed > 0, "never missed");
}

#[test]
fn diving_in_wins_less_and_fouls_more_than_being_set() {
    let [rushed_won, rushed_fouls, _] = challenges(2_000, Vector3::new(0.6, 0.0, 0.0), 0);
    let [set_won, set_fouls, _] = challenges(2_000, Vector3::zeros(), 25);
    assert!(
        set_won > rushed_won,
        "set won {set_won}, at a sprint {rushed_won}"
    );
    assert!(
        set_fouls < rushed_fouls,
        "set fouled {set_fouls}, at a sprint {rushed_fouls}"
    );
}

#[test]
fn pace_can_beat_a_midfielder_backing_off() {
    let mut pitch = duel(TackleEngagement::COMMIT - 2.0);
    let conditions = pitch.context.conditions;
    let midfielder = pitch.field.get_player_mut(MCL).unwrap();
    MidfielderJockeyingState::default().process_conditions(ConditionContext {
        in_state_time: 10,
        player: midfielder,
        conditions: &conditions,
        match_progress: 0.3,
        side_on_ball: false,
        ball_dead: false,
    });
    assert!(matches!(
        midfielder.last_activity_intensity,
        ActivityIntensity::High
    ));
    let carrier = pitch.field.get_player(AWAY_FL).unwrap();
    assert!(
        MovementEffort::speed_fraction(ActivityIntensity::High, 100)
            < MovementEffort::carrier_ceiling(carrier, 30, 100),
        "a man containing keeps up with a carrier at full stride"
    );
}

#[test]
fn a_loose_ball_beside_the_duel_is_the_elections() {
    let mut pitch = duel(TackleEngagement::CONTACT - 2.0);
    // The carrier loses it; a team-mate is nearer the ball than he is.
    pitch.field.ball.current_owner = None;
    pitch.field.ball.position = Vector3::new(352.0, 280.0, 0.0);
    pitch.stand(MCR, 354.0, 282.0);
    pitch.put_in(MCL, MidfielderState::Tackling);
    pitch.field.get_player_mut(MCL).unwrap().staged_challenge = Some(ChallengeKind::Block);
    let mut change = pitch
        .with_ctx(MCL, |ctx| MidfielderTacklingState::default().process(ctx))
        .expect("he leaves");
    let events: Vec<Event> = change.events.drain().collect();
    assert!(events.is_empty(), "{} events", events.len());
    assert_ne!(
        change.state,
        Some(PlayerState::Midfielder(MidfielderState::TakeBall)),
        "he took the chase from the man the election gives it to"
    );
}

// ── The man on the ball ─────────────────────────────────────────────────

#[test]
fn a_midfielder_without_the_ball_is_never_left_in_running() {
    let mut pitch = Pitch::new();
    pitch
        .stand(AWAY_FL, 300.0, 272.0)
        .on_the_ball(AWAY_FL)
        .stand(MCL, 360.0, 300.0)
        .plan(AWAY);
    assert_ne!(
        pitch.answer(MCL, MidfielderState::Running),
        MidfielderState::Running
    );
    pitch.stand(MCR, 360.0, 200.0).on_the_ball(MCR);
    assert_ne!(
        pitch.answer(MCL, MidfielderState::Running),
        MidfielderState::Running
    );
}

// ── The attack's jobs ───────────────────────────────────────────────────

/// Every home midfielder off the ball goes on a run only when the plan gives
/// him one, and does the plan's job when it gives one.
fn runs_only_when_given(pitch: &mut Pitch) {
    let plan = pitch.context.attack_home;
    for id in HOME_MIDFIELD {
        if pitch.field.ball.current_owner == Some(id) {
            continue;
        }
        let given_run = plan.slot_of(id).is_some() || plan.far_runner == Some(id);
        for state in [MidfielderState::Walking, MidfielderState::HoldingShape] {
            pitch.put_in(id, state);
            let read = pitch.with_ctx(id, MidfielderRead::resolve);
            assert_eq!(
                read == MidfielderState::AttackSupporting,
                given_run,
                "{id} from {state:?} answered {read:?}"
            );
            if plan.near_support == Some(id) && plan.wide.flank_of(id).is_none() {
                assert_eq!(read, MidfielderState::CreatingSpace, "the outlet {id}");
            }
        }
    }
}

/// Home attacking the away box: the ball with the left forward at its edge.
fn final_third() -> Pitch {
    let mut pitch = Pitch::new();
    pitch
        .blocks(480.0, 760.0)
        .stand(109, 700.0, 230.0)
        .on_the_ball(109)
        .refresh();
    assert!(pitch.context.attack_home.active, "the attack is on");
    pitch
}

#[test]
fn an_outlet_is_named_in_the_build_up() {
    let mut pitch = Pitch::new();
    pitch.blocks(150.0, 560.0).on_the_ball(DCL).refresh();
    let plan = pitch.context.attack_home;
    assert!(!plan.active, "a build-up commits nobody forward");
    let outlet = plan.near_support.expect("an outlet");
    assert_ne!(outlet, DCL);
    assert!(
        plan.wide.flank_of(outlet).is_none(),
        "{outlet} holds a touchline"
    );
}

#[test]
fn the_man_kept_behind_the_ball_stays() {
    // The ball on the right, the left side pushed on, and the left-centre
    // midfielder a few strides behind his own place: he is one of the men
    // the attack keeps back.
    let mut pitch = Pitch::new();
    pitch
        .blocks(480.0, 760.0)
        .stand(101, 700.0, 90.0)
        .stand(ML, 660.0, 90.0)
        .stand(104, 640.0, 455.0)
        .stand(110, 700.0, 340.0)
        .on_the_ball(110)
        .refresh();
    let place = pitch.with_ctx(MCL, |ctx| {
        ctx.team()
            .shape()
            .anchor_of(MCL)
            .unwrap_or(ctx.player.start_position)
    });
    pitch.stand(MCL, place.x - 100.0, place.y).refresh();
    let plan = pitch.context.attack_home;
    assert!(plan.active, "the attack is on");
    assert!(plan.is_rest_defence(MCL), "kept behind the ball");
    let ball_x = pitch.field.ball.position.x;
    assert!(
        pitch.anchor(MCL).x <= ball_x - 40.0 + 1e-3,
        "his place is {} with the ball at {ball_x}",
        pitch.anchor(MCL).x
    );
    pitch.in_state_time = 10_000;
    for state in [MidfielderState::Walking, MidfielderState::HoldingShape] {
        pitch.put_in(MCL, state);
        let read = pitch.with_ctx(MCL, MidfielderRead::resolve);
        assert!(
            matches!(
                read,
                MidfielderState::Walking | MidfielderState::HoldingShape
            ),
            "kept behind the ball, he answered {read:?}"
        );
    }
    assert_ne!(
        pitch.answer(MCL, MidfielderState::AttackSupporting),
        MidfielderState::AttackSupporting,
        "kept on a run he was not given"
    );
}

#[test]
fn the_runner_runs() {
    // Their back four 18.75 m from their goal line: room behind it for a run
    // (with the line on the edge of their own area nobody is named for one).
    let mut pitch = Pitch::new();
    pitch
        .blocks(480.0, 690.0)
        .stand(109, 700.0, 230.0)
        .on_the_ball(109)
        .refresh();
    assert!(pitch.context.attack_home.active, "the attack is on");
    let plan = pitch.context.attack_home;
    assert!(
        HOME_MIDFIELD
            .iter()
            .any(|id| plan.slot_of(*id).is_some() || plan.far_runner == Some(*id)),
        "a midfielder given a run"
    );
    runs_only_when_given(&mut pitch);
}

#[test]
fn nobody_goes_on_a_clock() {
    let mut pitch = final_third();
    pitch.in_state_time = 10_000;
    runs_only_when_given(&mut pitch);
}

#[test]
fn winning_the_ball_does_not_send_everybody() {
    let mut pitch = Pitch::new();
    pitch
        .blocks(250.0, 600.0)
        .stand(MCR, 360.0, 335.0)
        .on_the_ball(MCR)
        .refresh_won();
    assert!(
        pitch.context.attack_home.active,
        "the transition commits runners"
    );
    runs_only_when_given(&mut pitch);
}

#[test]
fn a_switch_needs_a_free_opposite_flank_and_must_keep_the_attack_alive() {
    let mut pitch = Pitch::new();
    pitch.stand(MCL, 390.0, 98.0).on_the_ball(MCL);
    let available = |p: &Pitch| {
        p.with_ctx(MCL, |ctx| {
            let target = ctx
                .players()
                .teammates()
                .all()
                .find(|t| t.id == MR)
                .unwrap();
            MidfielderSwitchingPlayState::free_flank(ctx, &target)
        })
    };
    pitch.stand(MR, 410.0, 414.0);
    assert!(available(&pitch));
    pitch.stand(AWAY_MR, 415.0, 422.0);
    assert!(!available(&pitch));
    pitch.stand(MR, 205.0, 414.0);
    assert!(!available(&pitch));
    pitch.stand(MR, 430.0, 165.0);
    assert!(!available(&pitch));
}

#[test]
fn the_pass_scan_distinguishes_a_runner_breaking_the_line_from_a_stationary_target() {
    let mut pitch = Pitch::new();
    for player in &mut pitch.field.players {
        if player.team_id == AWAY {
            player.position.x = 510.0;
        }
    }
    pitch.stand(MCL, 440.0, 270.0).on_the_ball(MCL);
    pitch.stand(MR, 514.0, 350.0);
    let seen = |p: &Pitch| {
        p.with_ctx(MCL, |ctx| {
            let target = ctx
                .players()
                .teammates()
                .all()
                .find(|t| t.id == MR)
                .unwrap();
            let side = ctx.player.side.unwrap();
            let passing = ctx.player().passing();
            let line = passing.offside_line(side);
            assert_eq!(line, Some(510.0));
            (
                passing.looks_onside(&target),
                passing.onside_weight(&target, side, line),
            )
        })
    };
    let (available, standing) = seen(&pitch);
    assert!(!available);
    pitch.field.get_player_mut(MR).unwrap().velocity.x = 0.5;
    let (available, breaking) = seen(&pitch);
    assert!(available);
    assert!(standing < breaking && breaking < 1.0);
    pitch.field.get_player_mut(MR).unwrap().velocity.x = -0.5;
    assert_eq!(seen(&pitch), (false, standing));
    pitch.stand(MR, 510.0, 350.0);
    assert_eq!(seen(&pitch), (true, 1.0));
}

#[test]
fn the_passer_reads_the_line_the_ball_and_the_restart() {
    let mut pitch = Pitch::new();
    for p in &mut pitch.field.players {
        if p.team_id == AWAY {
            p.position.x = 510.0;
        }
    }
    pitch.stand(MCL, 440.0, 270.0).on_the_ball(MCL);
    let onside = |p: &Pitch| {
        p.with_ctx(MCL, |ctx| {
            let target = ctx
                .players()
                .teammates()
                .all()
                .find(|t| t.id == MR)
                .unwrap();
            ctx.player().passing().looks_onside(&target)
        })
    };
    pitch.stand(MR, 510.0, 350.0);
    assert!(onside(&pitch));
    pitch.stand(MR, 530.0, 350.0);
    assert!(!onside(&pitch));
    pitch.field.ball.pass_origin_restart = PassOriginRestart::ThrowIn;
    assert!(onside(&pitch));
    pitch.field.ball.pass_origin_restart = PassOriginRestart::OpenPlay;
    pitch.stand(MCL, 540.0, 270.0).on_the_ball(MCL);
    assert!(onside(&pitch));
}

#[test]
fn the_pass_and_the_supporting_run_share_the_halfway_line() {
    use crate::r#match::passing::ThroughBall;
    for (team, passer, runner, side) in [
        (HOME, MCL, MR, PlayerSide::Left),
        (AWAY, AWAY_MCL, AWAY_MR, PlayerSide::Right),
    ] {
        let x = |v| {
            if side == PlayerSide::Left {
                v
            } else {
                840.0 - v
            }
        };
        let mut pitch = Pitch::new();
        for player in &mut pitch.field.players {
            player.position = if player.team_id == team {
                Vector3::new(x(100.0), 180.0, 0.0)
            } else {
                Vector3::new(x(360.0), 100.0, 0.0)
            };
        }
        pitch.stand(passer, x(280.0), 272.5).on_the_ball(passer);
        pitch.stand(runner, x(390.0), 272.5);
        let read = |p: &Pitch| p.with_ctx(passer, |ctx| ThroughBall::find(ctx, 1.0));
        let decision = read(&pitch).expect("a legal break with a clear lane");
        assert_eq!(decision.target_id, runner);
        assert!((decision.aim_point.x - 420.0) * side.forward_dir_x() > 0.0);
        pitch.with_ctx(runner, |ctx| {
            let line = ctx.player().passing().offside_line(side).unwrap();
            assert_eq!(OffsideLine::onside_x(side, x(600.0), x(280.0), line), 420.0);
        });
        pitch.stand(runner, x(430.0), 272.5);
        assert!(read(&pitch).is_none(), "the same player went early");
        for origin in [
            PassOriginRestart::ThrowIn,
            PassOriginRestart::Corner,
            PassOriginRestart::GoalKick,
        ] {
            pitch.field.ball.pass_origin_restart = origin;
            pitch.with_ctx(runner, |ctx| {
                assert_eq!(ctx.player().passing().offside_line(side), None);
            });
        }
    }
}

#[test]
fn a_run_is_held_at_the_offside_line() {
    let mut pitch = Pitch::new();
    pitch.blocks(300.0, 600.0).on_the_ball(DCL).refresh();
    let plan = pitch.context.attack_home;
    let runners: Vec<u32> = HOME_MIDFIELD
        .into_iter()
        .filter(|id| plan.slot_of(*id).is_some() || plan.far_runner == Some(*id))
        .collect();
    assert!(!runners.is_empty(), "a midfielder given a run");
    let line = OffsideLine::second_last(
        pitch
            .field
            .players
            .iter()
            .filter(|p| p.team_id == AWAY)
            .map(|p| p.position.x),
        PlayerSide::Left,
    )
    .expect("a line");
    for id in runners {
        let y = pitch.field.get_player(id).unwrap().position.y;
        pitch.stand(id, line - 1.0, y);
        let v = pitch.velocity(id, MidfielderState::AttackSupporting);
        assert!(
            v.x <= v.norm() * 0.1 + 1e-4,
            "{id} on the line runs beyond it: {v:?}"
        );
    }
}

#[test]
fn onside_is_level_with_the_line_or_the_ball() {
    assert_eq!(
        OffsideLine::onside_x(PlayerSide::Left, 700.0, 400.0, 600.0),
        600.0
    );
    assert_eq!(
        OffsideLine::onside_x(PlayerSide::Left, 700.0, 650.0, 600.0),
        650.0
    );
    assert_eq!(
        OffsideLine::onside_x(PlayerSide::Left, 500.0, 400.0, 600.0),
        500.0
    );
    assert_eq!(
        OffsideLine::onside_x(PlayerSide::Right, 100.0, 400.0, 250.0),
        250.0
    );
    assert_eq!(
        OffsideLine::onside_x(PlayerSide::Right, 100.0, 200.0, 250.0),
        200.0
    );
}

#[test]
fn a_midfielder_runs_onto_a_delivery_instead_of_waiting_at_the_line() {
    use crate::r#match::engine::Adherence;
    let mut pitch = final_third();
    let id = MCL;
    pitch.field.get_player_mut(id).unwrap().adherence = Adherence::NEUTRAL;
    pitch.context.attack_home.box_slots[0] = Some(id);
    let slot = pitch.context.attack_home.slot_of(id).unwrap();
    // Level with the back four, on the line to the near post. The
    // pass is still to come, so he must first check his run.
    pitch.stand(id, 760.0, 238.0);
    assert_eq!(
        pitch.with_ctx(id, |ctx| ctx.team().my_box_slot()),
        Some(slot)
    );
    let waiting = pitch.velocity(id, MidfielderState::AttackSupporting);
    assert!(waiting.x <= 0.0, "{waiting:?}");
    pitch.field.ball.current_owner = None;
    pitch.field.ball.pass_target_player_id = Some(id);
    pitch.field.ball.position = Vector3::new(690.0, 110.0, 1.0);
    pitch.field.ball.velocity = Vector3::new(0.9, 1.1, 0.06);
    let moving = pitch.velocity(id, MidfielderState::AttackSupporting);
    assert!(moving.x > 0.01, "{moving:?}");
}

#[test]
fn a_midfielder_with_no_job_is_never_in_attack_supporting() {
    let mut pitch = final_third();
    let plan = pitch.context.attack_home;
    for id in HOME_MIDFIELD {
        if plan.slot_of(id).is_some() || plan.far_runner == Some(id) {
            continue;
        }
        assert_ne!(
            pitch.answer(id, MidfielderState::AttackSupporting),
            MidfielderState::AttackSupporting,
            "{id}"
        );
    }
}

/// The right-centre midfielder on the ball in his own half, his partner
/// 13 m beside him and nearer than anybody else.
fn outlet_scene() -> Pitch {
    let mut pitch = Pitch::new();
    pitch
        .blocks(120.0, 640.0)
        .stand(109, 420.0, 150.0)
        .stand(110, 420.0, 400.0)
        .stand(MCR, 240.0, 335.0)
        .stand(MCL, 240.0, 230.0)
        .on_the_ball(MCR)
        .refresh();
    pitch
}

#[test]
fn a_midfielder_checks_his_shoulder_when_a_pursuer_matches_his_stride() {
    let mut pitch = Pitch::new();
    pitch
        .stand(MCL, 410.0, 272.0)
        .stand(AWAY_MCL, 404.0, 276.0)
        .on_the_ball(MCL);
    pitch.field.ball.controlled_by = Some(MCL);
    pitch.field.get_player_mut(MCL).unwrap().velocity.x = 0.4;
    pitch.field.get_player_mut(AWAY_MCL).unwrap().velocity.x = 0.4;
    let check = |pitch: &Pitch, ticks| {
        let mut tick = GameTickContext::new(&pitch.field, &pitch.context.players);
        tick.ball.control_ticks = ticks;
        MidfielderRunningState::pressed_in_stride(&StateProcessingContext {
            in_state_time: 0,
            player: pitch.field.get_player(MCL).unwrap(),
            context: &pitch.context,
            tick_context: &tick,
        })
    };
    assert!(!check(&pitch, 50));
    assert!(check(&pitch, 300));
    pitch.field.get_player_mut(AWAY_MCL).unwrap().velocity.x = 0.2;
    assert!(!check(&pitch, 300));
    pitch.stand(AWAY_MCL, 384.0, 272.0);
    pitch.field.get_player_mut(AWAY_MCL).unwrap().velocity.x = 0.4;
    assert!(!check(&pitch, 300));
}

#[test]
fn a_swarmed_carrier_without_an_outlet_can_dribble_out_of_the_pass_scan() {
    let mut pitch = Pitch::new();
    for p in &mut pitch.field.players {
        if p.team_id == HOME {
            p.position.x = 20.0;
        }
    }
    pitch
        .stand(MR, 500.0, 470.0)
        .stand(AWAY_MCL, 510.0, 470.0)
        .stand(AWAY_MR, 493.0, 458.0)
        .on_the_ball(MR);
    pitch.field.ball.controlled_by = Some(MR);
    pitch.put_in(MR, MidfielderState::Dribbling);
    pitch.in_state_time = 0;
    pitch.with_ctx(MR, |ctx| {
        let dribble = MidfielderDribblingState::default();
        assert!(dribble.process(ctx).is_none());
        assert!(dribble.velocity(ctx).unwrap().norm() > 0.0);
    });
}

#[test]
fn a_midfielder_on_the_ball_still_has_an_outlet() {
    let pitch = outlet_scene();
    let outlet = pitch.context.attack_home.near_support.expect("an outlet");
    assert_ne!(outlet, MCR);
    assert_eq!(outlet, MCL);
}

#[test]
fn the_outlet_shows_off_the_carrier_on_his_own_bearing() {
    let mut pitch = outlet_scene();
    assert_eq!(
        pitch.with_ctx(MCL, MidfielderRead::resolve),
        MidfielderState::CreatingSpace
    );
    let carrier = pitch.field.get_player(MCR).unwrap().position;
    let me = pitch.field.get_player(MCL).unwrap().position;
    let offer = pitch
        .with_ctx(MCL, |ctx| SupportOffer::target(ctx, carrier))
        .expect("an offer");
    let gap = (offer - carrier).xy().norm();
    assert!(
        (76.0..=160.0).contains(&gap),
        "{} m off the carrier",
        gap / 8.0
    );
    let own = (me - carrier).xy().normalize();
    assert!(
        (offer - carrier).xy().normalize().dot(&own) > 0.5,
        "off his own bearing"
    );
    let v = pitch.velocity(MCL, MidfielderState::CreatingSpace);
    assert!(
        v.xy().normalize().dot(&(offer - me).xy().normalize()) > 0.99,
        "he steers somewhere else: {v:?}"
    );
}

#[test]
fn a_carrier_who_gets_goal_side_is_chased() {
    // The carrier a stride past him, on the way to his goal.
    let mut pitch = Pitch::new();
    pitch
        .stand(AWAY_FL, 150.0, 272.0)
        .on_the_ball(AWAY_FL)
        .stand(MCL, 162.0, 268.0)
        .plan(AWAY);
    assert_eq!(pitch.context.defence_home.presser(), Some(MCL));
    let chaser = pitch.field.get_player_mut(MCL).unwrap();
    chaser.stretch_ticks = 10;
    chaser.skills.technical.tackling = 15.0;
    chaser.skills.mental.aggression = 14.0;
    chaser.skills.mental.decisions = 12.0;
    let mut stretches = 0;
    for _ in 0..3000 {
        let Some(change) = pitch.process(MCL, MidfielderState::Pressing) else {
            continue;
        };
        assert_eq!(
            change.state,
            Some(PlayerState::Midfielder(MidfielderState::Tackling)),
            "a man gone past stretches for it; he cannot contain"
        );
        assert_eq!(change.staged_challenge, Some(ChallengeKind::Slide));
        stretches += 1;
    }
    assert!(stretches > 0, "he never stretched for it");
}

// ── The high ball ───────────────────────────────────────────────────────

/// A ball at head height beside him that nobody holds.
fn ball_at_his_head(pitch: &mut Pitch, id: u32) {
    let at = pitch.field.get_player(id).unwrap().position;
    let ball = &mut pitch.field.ball;
    ball.current_owner = None;
    ball.position = Vector3::new(at.x + 4.0, at.y, 2.0);
    ball.velocity = Vector3::new(-0.2, 0.0, -0.05);
    ball.pass_target_player_id = None;
}

#[test]
fn an_award_sends_him_up_from_any_state() {
    let mut pitch = Pitch::new();
    pitch.stand(MCL, 300.0, 272.0);
    ball_at_his_head(&mut pitch, MCL);
    pitch.field.ball.aerial_contest_winner = Some(MCL);
    pitch.field.get_player_mut(MCL).unwrap().on_aerial_award();
    assert_eq!(pitch.one_answer(MCL), MidfielderState::Heading);
}

#[test]
fn a_ball_no_contest_gave_him_is_not_headed() {
    let mut pitch = Pitch::new();
    pitch.stand(MCL, 300.0, 272.0);
    ball_at_his_head(&mut pitch, MCL);
    assert_ne!(pitch.one_answer(MCL), MidfielderState::Heading);
}

#[test]
fn a_ball_awarded_to_another_man_is_left() {
    let mut pitch = Pitch::new();
    pitch.stand(MCL, 300.0, 272.0).stand(MCR, 312.0, 272.0);
    ball_at_his_head(&mut pitch, MCL);
    pitch.field.ball.aerial_contest_winner = Some(MCR);
    pitch.field.get_player_mut(MCR).unwrap().on_aerial_award();
    assert_ne!(pitch.one_answer(MCL), MidfielderState::Heading);
    assert_ne!(
        pitch.answer(MCL, MidfielderState::Heading),
        MidfielderState::Heading,
        "up for a ball the contest gave somebody else"
    );
}

#[test]
fn the_winner_goes_up() {
    let mut pitch = Pitch::new();
    pitch.stand(MCL, 400.0, 272.0);
    ball_at_his_head(&mut pitch, MCL);
    pitch.field.ball.aerial_contest_winner = Some(MCL);
    pitch.field.get_player_mut(MCL).unwrap().on_aerial_award();
    let mut change = pitch
        .process(MCL, MidfielderState::Heading)
        .expect("he takes off");
    assert_eq!(
        change.state,
        Some(PlayerState::Midfielder(MidfielderState::Heading)),
        "still up for it"
    );
    let events: Vec<Event> = change.events.drain().collect();
    assert!(
        events
            .iter()
            .any(|e| matches!(e, Event::PlayerEvent(PlayerEvent::Leap(MCL, _)))),
        "he heads it off the ground"
    );
}

#[test]
fn no_second_roll() {
    // Awarded, up for it and in reach: he heads it every time he meets it.
    let mut pitch = Pitch::new();
    pitch.stand(MCL, 400.0, 272.0);
    ball_at_his_head(&mut pitch, MCL);
    pitch.field.ball.aerial_contest_winner = Some(MCL);
    let man = pitch.field.get_player_mut(MCL).unwrap();
    man.on_aerial_award();
    man.height = 0.3;
    for _ in 0..200 {
        let mut change = pitch
            .process(MCL, MidfielderState::Heading)
            .expect("he heads it");
        let events: Vec<Event> = change.events.drain().collect();
        assert!(
            events
                .iter()
                .any(|e| matches!(e, Event::PlayerEvent(PlayerEvent::KnockDown(..)))),
            "a header he won, not played: {}",
            events.len()
        );
    }
}

/// **A midfielder plays the cross he won.** The contest has given him the
/// header; with the ball above the boot and within a head's reach he heads
/// it — at goal or away — rather than letting the award lapse.
#[test]
fn a_midfielder_who_wins_a_cross_heads_it() {
    let mut pitch = Pitch::new();
    pitch.stand(MCL, 755.0, 272.0);
    let man = pitch.field.get_player_mut(MCL).unwrap();
    man.on_aerial_award();
    man.height = 0.3;
    pitch.field.ball.current_owner = None;
    pitch.field.ball.position = Vector3::new(755.4, 272.0, 2.0);
    pitch.field.ball.velocity = Vector3::new(0.1, 0.0, -0.02);
    pitch.field.ball.aerial_contest_winner = Some(MCL);
    let change = pitch
        .with_ctx(MCL, |ctx| MidfielderHeadingState::default().process(ctx))
        .expect("he plays the header");
    let mut events = change.events;
    let events: Vec<Event> = events.drain().collect();
    assert!(
        events.iter().any(|e| matches!(
            e,
            Event::PlayerEvent(
                PlayerEvent::Shoot(_) | PlayerEvent::KnockDown(..) | PlayerEvent::ClearBall(..)
            )
        )),
        "a won header is struck"
    );
}

/// …but not from a stride and a half away: a head does not reach as far as
/// a boot.
#[test]
fn a_midfielder_does_not_head_a_ball_a_stride_and_a_half_away() {
    let mut pitch = Pitch::new();
    pitch.stand(MCL, 755.0, 272.0);
    let man = pitch.field.get_player_mut(MCL).unwrap();
    man.on_aerial_award();
    man.height = 0.3;
    pitch.field.ball.current_owner = None;
    pitch.field.ball.position = Vector3::new(755.0 + 12.0, 272.0, 2.0);
    pitch.field.ball.velocity = Vector3::new(0.1, 0.0, -0.02);
    pitch.field.ball.aerial_contest_winner = Some(MCL);
    let change = pitch.with_ctx(MCL, |ctx| MidfielderHeadingState::default().process(ctx));
    assert!(
        change.is_none_or(|mut c| c.events.drain().next().is_none()),
        "1.5 m is outside a head's reach"
    );
}

/// **A wide midfielder who has tracked back is pinned as a full-back is.**
/// On the ball against his own touchline in his own third, pressed and with
/// the line ahead closed, he puts it out up the line.
#[test]
fn a_wide_midfielder_pinned_in_his_own_half_puts_it_out() {
    let mut pitch = Pitch::new();
    pitch.stand(ML, 150.0, 10.0).on_the_ball(ML);
    pitch.stand(AWAY_FL, 148.0, 12.0);
    pitch.stand(AWAY_FR, 190.0, 12.0);
    let change = pitch
        .with_ctx(ML, |ctx| MidfielderRunningState::default().process(ctx))
        .expect("he plays it");
    let mut events = change.events;
    assert!(
        events
            .drain()
            .any(|e| matches!(e, Event::PlayerEvent(PlayerEvent::PutOut(id, _)) if id == ML)),
        "he puts it out"
    );
}
