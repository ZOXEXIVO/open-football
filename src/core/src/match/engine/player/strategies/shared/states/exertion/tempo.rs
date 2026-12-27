//! **How fast a man holding the shape needs to move.** He is priced in
//! time: the pace that has him at his place before the play can come at the
//! space he guards. With time to spare he walks; as it shrinks he jogs, then
//! runs.
//!
//! A defender is priced only while the play waits on his side — his own
//! side on the ball, or the ball dead — and moves at his state's own tier
//! otherwise. A midfielder is priced in every phase: against the
//! opposition's ball the time is how long the play takes to reach his
//! place, and with the ball in behind him he runs at his full effort; with
//! his own side on it he also keeps pace with his place as the shape moves.
//! A forward is priced as a midfielder is, without the run back: nothing
//! behind him is his to recover.

use crate::r#match::player::strategies::RestartHold;
use crate::r#match::{
    ActivityIntensity, ConditionContext, MovementEffort, PassOriginRestart, StateProcessingContext,
};
use nalgebra::Vector3;
use std::env::var;

#[derive(Clone, Copy, Debug)]
pub struct ShapeTempo {
    /// The pace he moves at, u/tick.
    pace: f32,
    /// That pace as a share of his conditioned top speed.
    effort: f32,
    /// Distance used to set this tempo, before the state chooses a heading.
    remaining: f32,
}

impl ShapeTempo {
    /// How fast the play can reach a space it is going for: by a pass, 15
    /// m/s.
    const PLAY_PACE: f32 = 1.2;
    /// The time his own side's ball gives him before it can be won and
    /// played into his space, 3 s.
    const TURNOVER_TICKS: f32 = 300.0;
    /// The time a dead ball gives him, 10 s, which the side the clock is
    /// against shortens by up to 70%.
    const RESTART_TICKS: f32 = 1_000.0;
    const RESTART_HURRY: f32 = 0.7;
    /// Allow a reaction step and a controlled stop at about 4 m/s².
    /// The distance needed to stop a jog is shorter than for a sprint.
    const BRAKE: f32 = 4.0 * 0.01 / 12.5;
    const REACTION_TICKS: f32 = 12.0;

    /// A defender has to move as soon as the ball is within a pass
    /// of his channel. From 16 to 40 metres he has more time to adjust.
    pub(crate) fn cover_urgency(distance: f32) -> f32 {
        ((320.0 - distance) / 192.0).clamp(0.0, 1.0)
    }

    /// A/B control: with `OF_DEFENDER_TEMPO=off` every defender state keeps
    /// the fixed tier it declared before. Read once per process — debug
    /// infrastructure, do not remove.
    pub fn defenders_off() -> bool {
        use std::sync::OnceLock;
        static OFF: OnceLock<bool> = OnceLock::new();
        *OFF.get_or_init(|| var("OF_DEFENDER_TEMPO").is_ok_and(|v| v == "off"))
    }

    /// A/B control: with `OF_MIDFIELDER_TEMPO=off` a midfielder's shape and
    /// recovery states keep their fixed tiers and the recall runs flat out.
    /// Read once per process — debug infrastructure, do not remove.
    pub fn midfielders_off() -> bool {
        use std::sync::OnceLock;
        static OFF: OnceLock<bool> = OnceLock::new();
        *OFF.get_or_init(|| var("OF_MIDFIELDER_TEMPO").is_ok_and(|v| v == "off"))
    }

    /// A/B control: with `OF_FORWARD_TEMPO=off` a forward's shape and
    /// recovery states keep their fixed tiers and the recall runs flat out.
    /// Read once per process — debug infrastructure, do not remove.
    pub fn forwards_off() -> bool {
        use std::sync::OnceLock;
        static OFF: OnceLock<bool> = OnceLock::new();
        *OFF.get_or_init(|| var("OF_FORWARD_TEMPO").is_ok_and(|v| v == "off"))
    }

    /// Does the play wait on a defender's side: his side on the ball, or
    /// the ball dead?
    pub fn applies(ctx: &StateProcessingContext) -> bool {
        !Self::defenders_off()
            && (RestartHold::taker(ctx.tick_context).is_some() || ctx.team().is_control_ball())
    }

    /// The pace to `target` while the play waits on his side.
    pub fn to(ctx: &StateProcessingContext, target: Vector3<f32>) -> Self {
        // When building up, follow the moving line as the midfield
        // advances. At a restart there is time to walk into position.
        let keep_up = if RestartHold::taker(ctx.tick_context).is_none() {
            ctx.team().shape().pace
        } else {
            0.0
        };
        Self::covering(ctx, target, Self::time_to_play(ctx, target), keep_up)
    }

    /// A midfielder's pace to his place, `target`, in every phase.
    pub fn midfielder(ctx: &StateProcessingContext, target: Vector3<f32>) -> Self {
        let dead = RestartHold::taker(ctx.tick_context).is_some();
        if dead || ctx.team().is_control_ball() {
            let keep_up = if dead { 0.0 } else { ctx.team().shape().pace };
            return Self::covering(ctx, target, Self::time_to_play(ctx, target), keep_up);
        }
        Self::defending(ctx, target)
    }

    /// Once the opposition has the ball, be in position by the time
    /// the pass could get there. Recover at pace if the line was broken.
    pub(crate) fn defending(ctx: &StateProcessingContext, target: Vector3<f32>) -> Self {
        if Self::ball_in_behind(ctx) {
            return ShapeTempo {
                pace: ctx.player.max_speed_with_condition_cached(),
                effort: 1.0,
                remaining: (target - ctx.player.position).xy().norm(),
            };
        }
        let ball = ctx.tick_context.positions.ball.position;
        let time = (ball - target).xy().norm() / Self::PLAY_PACE;
        Self::covering(ctx, target, time, 0.0)
    }

    /// A forward's pace to his place, `target`: in time for the play to
    /// reach it against the opposition's ball; with his own side on it the
    /// shape's own pace plus what closing the gap needs; with the ball dead,
    /// in time for the restart. Nothing behind him asks a forward to sprint
    /// back: his place is the front of the block.
    pub fn forward(ctx: &StateProcessingContext, target: Vector3<f32>) -> Self {
        let dead = RestartHold::taker(ctx.tick_context).is_some();
        if dead || ctx.team().is_control_ball() {
            let keep_up = if dead { 0.0 } else { ctx.team().shape().pace };
            return Self::covering(ctx, target, Self::time_to_play(ctx, target), keep_up);
        }
        let ball = ctx.tick_context.positions.ball.position;
        let time = (ball - target).xy().norm() / Self::PLAY_PACE;
        Self::covering(ctx, target, time, 0.0)
    }

    /// The pace the shape's recall runs a man back to `target` at, where
    /// his role's tempo governs it: a midfielder's or a forward's own, in
    /// every phase.
    pub fn recall_pace(ctx: &StateProcessingContext, target: Vector3<f32>) -> Option<f32> {
        let position = &ctx.player.tactical_position.current_position;
        if position.is_midfielder() && !Self::midfielders_off() {
            Some(Self::midfielder(ctx, target).pace)
        } else if position.is_forward() && !Self::forwards_off() {
            Some(Self::forward(ctx, target).pace)
        } else {
            None
        }
    }

    /// His own steering from `position`, at this pace: the direction is the
    /// state's, the speed the tempo's, easing in over the last stretch to
    /// `target`.
    pub fn steer(
        &self,
        position: Vector3<f32>,
        target: Vector3<f32>,
        velocity: Vector3<f32>,
    ) -> Vector3<f32> {
        self.steer_over((target - position).xy().norm(), velocity)
    }

    /// The role already chose the destination when it set the tempo.
    pub(crate) fn steer_to_station(&self, velocity: Vector3<f32>) -> Vector3<f32> {
        self.steer_over(self.remaining, velocity)
    }

    fn steer_over(&self, left: f32, velocity: Vector3<f32>) -> Vector3<f32> {
        // The state may already be matching a runner or braking to
        // hold a lane. A moving team line cannot make him accelerate.
        // Solve distance = v * reaction + v² / (2 * braking).
        let step = Self::BRAKE * Self::REACTION_TICKS;
        let arrival = (step * step + 2.0 * Self::BRAKE * left).sqrt() - step;
        let limit = self.pace.min(arrival);
        let requested = velocity.norm_squared();
        if requested > limit * limit {
            velocity * (limit / requested.sqrt())
        } else {
            velocity
        }
    }

    pub fn pace(&self) -> f32 {
        self.pace
    }

    /// The share of his top speed the effort cap has to allow him.
    pub fn effort(&self) -> f32 {
        self.effort
    }

    /// The tier a defender's shape state declares for his fatigue: while
    /// the play waits on his side, the one that contains the pace he is
    /// moving at; otherwise the state's own `fixed` one.
    pub fn declared(ctx: &ConditionContext, fixed: ActivityIntensity) -> ActivityIntensity {
        if Self::defenders_off() || !(ctx.side_on_ball || ctx.ball_dead) {
            return fixed;
        }
        Self::containing(ctx)
    }

    /// The tier a midfielder's shape or recovery state declares: the one
    /// that contains the pace he is moving at, in every phase.
    pub fn midfielder_declared(
        ctx: &ConditionContext,
        fixed: ActivityIntensity,
    ) -> ActivityIntensity {
        if Self::midfielders_off() {
            return fixed;
        }
        Self::containing(ctx)
    }

    /// The tier a forward's shape or recovery state declares: the one that
    /// contains the pace he is moving at, in every phase.
    pub fn forward_declared(ctx: &ConditionContext, fixed: ActivityIntensity) -> ActivityIntensity {
        if Self::forwards_off() {
            return fixed;
        }
        Self::containing(ctx)
    }

    pub(crate) fn containing(ctx: &ConditionContext) -> ActivityIntensity {
        let player = &ctx.player;
        let top = player.max_speed_with_condition_cached().max(1.0e-3);
        MovementEffort::tier_containing(
            player.velocity.norm() / top,
            player.player_attributes.condition_percentage(),
        )
    }

    /// The pace that covers the distance to `target` in `time` ticks, on
    /// top of `keep_up`, never below a walk.
    fn covering(
        ctx: &StateProcessingContext,
        target: Vector3<f32>,
        time: f32,
        keep_up: f32,
    ) -> Self {
        let full = ctx.player.max_speed_with_condition_cached().max(1.0e-3);
        let distance = (target - ctx.player.position).xy().norm();
        let defender = ctx.player.tactical_position.current_position.is_defender();
        let dead = RestartHold::taker(ctx.tick_context).is_some();
        let (base, stride) = if defender { (0.18, 0.26) } else { (0.13, 0.19) };
        let walk = (full * (base + stride * distance / (distance + 48.0))).min(if dead {
            0.125
        } else {
            0.155
        });

        // Within a pass of play the back line shuffles across at a jog
        // to get goal-side and turn before the next touch. Ease down
        // to a walk as the ball moves beyond a 40 m switch.
        let shift = if defender && !dead {
            let gap = (ctx.tick_context.positions.ball.position - target)
                .xy()
                .norm();
            let nearby = Self::cover_urgency(gap);
            walk + nearby * (full * 0.44 - walk).max(0.0)
        } else {
            walk
        };
        let pace = keep_up
            .max(distance / time.max(1.0))
            .clamp(shift.min(full), full);
        ShapeTempo {
            pace,
            effort: (pace / full).clamp(0.0, 1.0),
            remaining: distance,
        }
    }

    /// The opposition has the ball goal-side of him.
    fn ball_in_behind(ctx: &StateProcessingContext) -> bool {
        let Some(carrier) = ctx.players().opponents().with_ball().next() else {
            return false;
        };
        let forward = ctx.player.side.map_or(1.0, |side| side.forward_dir_x());
        (ctx.player.position.x - carrier.position.x) * forward > 0.0
    }

    /// Ticks until the play can come at `target`: the restart's time with
    /// the ball dead, otherwise the ball's distance at the play's pace plus
    /// the turnover his own side's ball gives him.
    fn time_to_play(ctx: &StateProcessingContext, target: Vector3<f32>) -> f32 {
        if RestartHold::taker(ctx.tick_context).is_some() {
            let hurry = ctx
                .tick_context
                .ball
                .restarting_team
                .map_or(0.0, |team| ctx.context.restart_hurry(team));
            // On a goal kick the keeper can let both lines walk out.
            // He still takes it as soon as the area and outlets are ready.
            let setup = if ctx.tick_context.ball.pass_origin_restart == PassOriginRestart::GoalKick
            {
                1_600.0
            } else {
                Self::RESTART_TICKS
            };
            return setup * (1.0 - Self::RESTART_HURRY * hurry);
        }
        let ball = ctx.tick_context.positions.ball.position;
        // The last line has to be set for the first pass after a loss.
        // Leave the longer transition window to the players ahead of it.
        let turn = if ctx.player.tactical_position.current_position.is_defender() {
            Self::TURNOVER_TICKS * 0.5
        } else {
            Self::TURNOVER_TICKS
        };
        (ball - target).xy().norm() / Self::PLAY_PACE + turn
    }
}
