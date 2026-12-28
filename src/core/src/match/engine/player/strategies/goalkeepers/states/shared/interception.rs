use super::{KeeperSetPosition, KeeperShotDive, KeeperShotReaction};
use crate::r#match::player::strategies::players::ops::goalkeeper_skill::GoalkeeperSkillProfile;
use crate::r#match::{Ball, StateProcessingContext, SteeringBehavior};
#[cfg(feature = "match-logs")]
use crate::mid_run_diag::KeeperCommitDiag;
use nalgebra::Vector3;

/// The same read drives the shuffle, the choice of save and the push.
/// Once airborne, the keeper keeps the target he committed to.
pub(crate) struct ShotInterception {
    pub point: Vector3<f32>,
    pub ticks: f32,
    pub(super) goal_line_y: f32,
    confidence: f32,
    #[cfg(feature = "match-logs")]
    pub(super) observed_y: f32,
}

impl ShotInterception {
    pub(crate) fn read(
        ctx: &StateProcessingContext,
        prof: &GoalkeeperSkillProfile,
    ) -> Option<Self> {
        let shot = ctx.tick_context.ball.cached_shot_target.as_ref()?;
        let keeper = ctx.player;
        let ball = &ctx.tick_context.positions.ball;
        let x = keeper.position.x;
        let forward = shot.defending_side.forward_dir_x();
        if Some(shot.defending_side) != keeper.side
            || shot.save_rolled
            || (ball.position.x - x) * forward <= 0.0
            || ball.velocity.x * forward >= -0.05
        {
            return None;
        }
        // A penalty guess is a destination for the hips. Do not correct
        // its side using the ball, even if the keeper guessed wrong.
        if let Some(y) = keeper.dive_aim {
            let ticks = (x - ball.position.x) / ball.velocity.x;
            return Some(Self {
                point: Vector3::new(x, y, shot.goal_line_z),
                ticks,
                goal_line_y: shot.goal_line_y,
                confidence: 1.0,
                #[cfg(feature = "match-logs")]
                observed_y: y,
            });
        }
        let (observed_y, z, ticks) =
            Ball::ballistic_crossing(ball.position, ball.velocity, ball.spin, x)?;
        let seen = KeeperShotReaction::since_strike(ctx);
        let read = prof.positioning.clamp(0.0, 1.0);
        let goal_x = ctx.ball().direction_to_own_goal().x;
        // A deflection leaves the initial read pointing outside the posts.
        // Let him reconsider over a second reaction interval. A short
        // ricochet still beats him, and he retains a skill-dependent error.
        let mut goal_line_y = shot.goal_line_y;
        if shot.deflected {
            let reaction = KeeperShotReaction::reaction(ctx, prof);
            let correction = (seen / reaction - 1.0).clamp(0.0, 1.0);
            if correction > 0.0
                && let Some((observed, _, _)) =
                    Ball::ballistic_crossing(ball.position, ball.velocity, ball.spin, goal_x)
            {
                goal_line_y += (observed - goal_line_y) * correction * read;
            }
        }
        let first = KeeperShotDive::crossing_at(x, shot.struck_from, goal_x, goal_line_y);
        let confidence = KeeperShotReaction::confidence(seen / (seen + ticks).max(0.01), read);
        let y = first.y + (observed_y - first.y) * read * confidence;
        Some(Self {
            point: Vector3::new(x, y, z),
            ticks,
            goal_line_y,
            confidence,
            #[cfg(feature = "match-logs")]
            observed_y,
        })
    }
}

impl KeeperShotReaction {
    /// Blend from the keeper's position in his own plane. Blending at
    /// the goal line first can send him the wrong way on an angled shot.
    pub(crate) fn step(
        ctx: &StateProcessingContext,
        prof: &GoalkeeperSkillProfile,
        speed_boost: f32,
        slowing_distance: f32,
    ) -> Option<Vector3<f32>> {
        let shot = ctx.tick_context.ball.cached_shot_target.as_ref()?;
        if Some(shot.defending_side) != ctx.player.side {
            return None;
        }
        if !Self::has_reacted(ctx, prof) {
            return Some(Vector3::zeros());
        }
        let Some(meeting) = ShotInterception::read(ctx, prof) else {
            return Some(Vector3::zeros());
        };
        let goal = ctx.ball().direction_to_own_goal();
        let at = ctx.player.position;
        let correction = (meeting.point.y - at.y) * meeting.confidence;
        #[cfg(feature = "match-logs")]
        KeeperCommitDiag::note_steer(correction, meeting.observed_y - at.y);
        let target = KeeperSetPosition::set_point(
            goal,
            at.y + correction,
            (ctx.tick_context.positions.ball.position - goal).magnitude(),
            ctx.context.field_size.width as f32,
            prof.positioning,
            (at.x - goal.x).abs(),
        );
        let step = SteeringBehavior::Arrive {
            target,
            slowing_distance,
        }
        .calculate(ctx.player)
        .velocity
            * speed_boost;
        Some(if Self::servo() {
            step
        } else {
            step.cap_magnitude(Self::step_speed(ctx, prof, meeting.ticks))
        })
    }
}
