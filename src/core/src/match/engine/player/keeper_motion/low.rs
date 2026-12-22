//! A fall to a low ball. The launch and the read use the same impulse,
//! extension and flight clock. Horizontal distances are in pitch units.
use super::{KeeperAction, KeeperActionKind, KeeperMotion};
use crate::r#match::engine::ball::ball::{BallRoll, GRAVITY_PER_TICK};
use crate::r#match::goalkeepers::states::shared::{KeeperSetPieceStance, KeeperSmother};
use crate::r#match::goalkeepers::states::state::GoalkeeperState;
use crate::r#match::{StateChangeResult, StateProcessingContext};
use nalgebra::Vector3;

#[derive(Clone, Copy, Debug)]
pub(crate) struct LowInterception {
    pub target: Vector3<f32>,
    pub ticks: f32,
    pub carrier: Option<u32>,
}

impl LowInterception {
    pub(crate) fn loose(ctx: &StateProcessingContext) -> Option<StateChangeResult> {
        let ball = &ctx.tick_context.ball;
        if ball.controlled_by.is_some()
            || ball.cached_shot_target.is_some()
            || ball.held_in_hands
            || ball.restart_taker.is_some()
            || ball.kickoff_taker.is_some()
            || ball.aerial_award_for.is_some_and(|id| id != ctx.player.id)
            || ctx.ball().blocked_from_recollecting()
            || KeeperSetPieceStance::pending(ctx).is_some()
        {
            return None;
        }
        let mut change = StateChangeResult::with_goalkeeper_state(GoalkeeperState::Diving);
        change.low = Some(Box::new(Self::find(ctx, None, 0.)?));
        Some(change)
    }

    /// Check the next decision as well as this one. An oblique touch
    /// can leave the forward cone before it crosses the inner threshold.
    pub(crate) fn against(
        ctx: &StateProcessingContext,
        id: u32,
        inner: bool,
        reach: f32,
    ) -> Option<Self> {
        let plan = Self::find(ctx, Some(id), 0.)?;
        let v = ctx.tick_context.positions.players.velocity(id);
        let next = ctx.tick_context.positions.ball.position - ctx.player.position
            + (v - ctx.player.velocity) * 2.;
        if !inner && next.xy().norm() <= reach && Self::find(ctx, Some(id), 2.).is_some() {
            return None;
        }
        Some(plan)
    }

    fn find(ctx: &StateProcessingContext, carrier: Option<u32>, wait: f32) -> Option<Self> {
        let p = ctx.player;
        let motion = p.keeper_motion?;
        if motion.action.is_some_and(|a| {
            a.kind != KeeperActionKind::Stand
                && a.recovered
                    .is_none_or(|end| end > ctx.context.total_match_time)
        }) {
            return None;
        }
        let ball = &ctx.tick_context.positions.ball;
        let velocity = carrier.map_or(ball.velocity, |id| {
            ctx.tick_context.positions.players.velocity(id)
        });
        let origin = p.position + p.velocity * wait;
        let start = ball.position + velocity * wait;
        let dir = p.side?.forward_dir_x();
        let delta = KeeperMotion::flat(start - origin);
        if carrier.is_some() && (delta.x * dir < 0. || delta.dot(&motion.facing) < 0.) {
            return None;
        }
        let hands = ctx.ball().handling_verdict().is_legal();
        let limit = (2. * (2. * KeeperAction::LOW_APEX / GRAVITY_PER_TICK).sqrt()).floor() as u32;
        for step in 1..=limit {
            let ticks = step as f32;
            let mut target = start + velocity * ticks;
            if carrier.is_none() {
                target.z = (target.z - 0.5 * GRAVITY_PER_TICK * ticks * ticks).max(0.11);
                if start.z <= 0.12 && velocity.z <= 0. {
                    let v = KeeperMotion::flat(velocity);
                    let speed = v.norm();
                    target = start + v * (BallRoll::distance(speed, ticks) / speed.max(0.001));
                    target.z = 0.11;
                }
            }
            if target.z > KeeperSmother::FEET_HEIGHT {
                continue;
            }
            let mut a = KeeperAction::plan(
                ctx,
                KeeperActionKind::Smother,
                target - p.velocity * wait,
                ticks,
            );
            if a.axis.dot(&motion.facing) < -0.05 {
                continue;
            }
            let centre = origin + a.takeoff(p, a.start) * ticks;
            let gap = target - centre;
            if carrier.is_some() && gap.x * dir < 0. {
                break;
            }
            a.launched = true;
            let over = a.extension(a.meeting);
            let reach = if hands {
                Self::hand_stretch(gap, a.axis, over, 0.) <= 1.
            } else {
                gap.xy().norm() <= 2.5 + 4.0 * over && gap.z <= 0.55
            };
            if reach {
                return Some(Self {
                    target,
                    ticks,
                    carrier,
                });
            }
        }
        None
    }

    /// The gloves extend down the committed axis. No reach behind him,
    /// and a ball above his low reach cannot be gathered on this flight.
    pub(crate) fn hand_stretch(gap: Vector3<f32>, axis: Vector3<f32>, over: f32, rise: f32) -> f32 {
        let along = gap.dot(&axis);
        if along < 0. || gap.z > (KeeperSmother::FEET_HEIGHT - 0.35 * over + rise) {
            return f32::INFINITY;
        }
        let across = gap.x * axis.y - gap.y * axis.x;
        (along / (3.2 + 5.2 * over)).hypot(across / 5.0)
    }
}
