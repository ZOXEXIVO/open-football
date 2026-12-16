use crate::club::player::skills::GoalkeeperSpeedContext;
use crate::r#match::goalkeepers::states::shared::{
    ActivityIntensity, GoalkeeperCondition, KeeperAerialClaim, KeeperRead, KeeperSweepLimit,
    ReadLevel, Reading,
};
use crate::r#match::goalkeepers::states::state::GoalkeeperState;
use crate::r#match::player::keeper_motion::KeeperMotion;
use crate::r#match::player::strategies::players::ops::goalkeeper_skill::GoalkeeperSkillProfile;
use crate::r#match::{
    ConditionContext, StateChangeResult, StateProcessingContext, StateProcessingHandler,
    SteeringBehavior,
};
#[cfg(feature = "match-logs")]
use crate::mid_run_diag::KeeperSweepDiag;
use nalgebra::Vector3;

#[derive(Default, Clone)]
pub struct GoalkeeperComingOutState {}

impl StateProcessingHandler for GoalkeeperComingOutState {
    fn process(&self, ctx: &StateProcessingContext) -> Option<StateChangeResult> {
        // The ball his, a shot at his goal, the ball in his spread, a man
        // through, a cross he can meet now: the read above the loose ball.
        // A cross still coming down is the one he is out for, and `velocity`
        // takes him to where it lands.
        match KeeperRead::above(ctx, ReadLevel::LooseBall) {
            Reading::Go(change) => return Some(change),
            Reading::Mine => return None,
            Reading::Clear => {}
        }

        if let Some(gather) = KeeperRead::gather(ctx) {
            return Some(gather);
        }
        // Re-evaluate the race after a deflection or a failed aerial claim.
        // The ball can stay close while rolling away from both the goal and
        // the keeper. Proximity alone cannot keep him in pursuit.
        if !KeeperRead::can_sweep(ctx) {
            #[cfg(feature = "match-logs")]
            KeeperSweepDiag::note_exit(if ctx.ball().is_owned() { 7 } else { 5 });
            return KeeperRead::from(ctx, ReadLevel::Threat).go();
        }
        if self.should_dive(ctx) {
            #[cfg(feature = "match-logs")]
            KeeperSweepDiag::note_exit(2);
            return Some(StateChangeResult::with_goalkeeper_state(
                GoalkeeperState::Diving,
            ));
        }
        None
    }

    fn velocity(&self, ctx: &StateProcessingContext) -> Option<Vector3<f32>> {
        let ball_velocity = ctx.tick_context.positions.ball.velocity;
        let ball_distance = ctx.ball().distance();
        let ball_speed = ball_velocity.norm();
        let prof = GoalkeeperSkillProfile::from_ctx(ctx);

        // Attacking a cross: run to where it is coming DOWN, at full tilt.
        // Chasing its current position would have him running under a ball
        // that is still 3 m up and 10 m from where it lands.
        if let Some(claim) = KeeperAerialClaim::assess(ctx) {
            return Some(
                SteeringBehavior::Arrive {
                    target: claim.meeting_point,
                    slowing_distance: 4.0,
                }
                .calculate(ctx.player)
                .velocity
                    * ((1.4 + prof.rushing_out_profile * 0.75) * prof.explosive_mult),
            );
        }

        // Speed multiplier (1.2..2.05) gated by explosive multiplier
        // and rushing-out skill so weak/tired keepers arrive late.
        let speed_multiplier = (1.2 + prof.rushing_out_profile * 0.85) * prof.explosive_mult;

        // Add urgency bonus based on ball distance and speed
        let urgency_multiplier = if ball_distance < 20.0 {
            1.4 // Very close - maximum urgency
        } else if ball_distance < 40.0 {
            1.2 // Medium distance - high urgency
        } else {
            1.1 // Far distance - moderate urgency
        };

        // Where the ball can actually be met — the same solve the chase
        // election and the steering use, rather than a third one built on
        // `pace` as if it were a velocity.
        let target_position = KeeperMotion::meeting(ctx);
        // …and he only ever runs to a point inside the ground he defends.
        //
        // This is the difference between a bound and a leash. The gates in
        // `process` say when he must turn round; on their own they let him
        // aim at the corner flag, sprint until he crosses his own boundary,
        // and turn round there — so the further out the ball was, the
        // further out he got before anything stopped him, and every one of
        // those excursions ended in a recovery sprint with his back to the
        // play. Steering to the CONTAINED point instead, he runs as far as
        // a keeper runs and then he is simply there, facing it.
        let target_position = KeeperSweepLimit::contain(ctx, target_position, &prof);
        let ball_distance = (target_position - ctx.player.position).magnitude();

        // Decide steering behavior based on distance
        if ball_distance < 5.0 {
            // Very close - use Arrive for controlled claiming
            Some(
                SteeringBehavior::Arrive {
                    target: target_position,
                    slowing_distance: 1.0,
                }
                .calculate(ctx.player)
                .velocity
                    * (speed_multiplier * 0.9), // Still fast but controllable
            )
        } else if ball_distance < 15.0 {
            // Close - sprint with slight deceleration zone
            Some(
                SteeringBehavior::Arrive {
                    target: target_position,
                    slowing_distance: 6.0,
                }
                .calculate(ctx.player)
                .velocity
                    * (speed_multiplier * urgency_multiplier),
            )
        } else {
            // Far - full sprint using Pursuit for maximum speed
            // For fast-moving balls, add extra boost
            let final_multiplier = if ball_speed > 1.8 {
                speed_multiplier * urgency_multiplier * 1.15
            } else {
                speed_multiplier * urgency_multiplier
            };

            Some(
                SteeringBehavior::Pursuit {
                    target: target_position,
                    target_velocity: Vector3::zeros(), // Static target position
                }
                .calculate(ctx.player)
                .velocity
                    * final_multiplier,
            )
        }
    }

    fn process_conditions(&self, ctx: ConditionContext) {
        // Coming out requires high intensity as goalkeeper moves out of penalty area aggressively
        GoalkeeperCondition::with_velocity(ActivityIntensity::High).process(ctx);
    }
}

impl GoalkeeperComingOutState {
    /// Should he go to ground for this one?
    ///
    /// ⚠ **UNITS.** Every speed bar in here was written when a shot could
    /// leave the boot at 5.6 u/tick and ground friction was ~3.7× real.
    /// The engine now caps a shot at `MAX_SHOT_VELOCITY` **3.2** and a
    /// struck pass arrives at 0.5-2.2, so the ladder below — `> 15.0`,
    /// `> 10.0`, `> 5.0` — described three bands that **cannot occur**,
    /// and the entry gate `< 2.5` threw away everything except the top
    /// 20% of shots. Between them, a keeper who had come off his line
    /// never dived: measured, `ComingOut` produced zero dives a match.
    ///
    /// Re-anchored on the live scale, keeping the shape (a fast ball is
    /// a reflex save, a slow one he goes and picks up):
    ///   * `FAST` 2.2 — a struck shot from range; nothing but a dive.
    ///   * `DRIVEN` 1.4 — a firm shot or a driven cross.
    ///   * `LOOSE` 0.7 — a ball travelling, but he can run to it.
    fn should_dive(&self, ctx: &StateProcessingContext) -> bool {
        const FAST: f32 = 2.2;
        const DRIVEN: f32 = 1.4;
        const LOOSE: f32 = 0.7;

        let ball_distance = ctx.ball().distance();
        let ball_velocity = ctx.tick_context.positions.ball.velocity;
        let ball_speed = ball_velocity.norm();
        let ball_position = ctx.tick_context.positions.ball.position;
        let keeper_position = ctx.player.position;
        let prof = GoalkeeperSkillProfile::from_ctx(ctx);

        // Reuse profile fields for the dive-decision branches below.
        let reflexes = prof.shot_stopping;
        let agility = prof.dive_reach;
        let bravery = prof.one_v_one;
        let anticipation = prof.positioning;
        let positioning = prof.positioning;

        // Ball must be moving with reasonable speed to consider diving
        if ball_speed < LOOSE {
            return false;
        }

        // Don't dive if the ball is beyond his reach — and "his reach" is
        // the one number the rest of the engine already agrees on. The
        // local formula this replaces topped out at 15u (**1.9 m**),
        // tighter than every branch it guarded and less than half the
        // 14-48u `effective_dive_distance` the save model uses, so it was
        // the binding constraint and no keeper here dived for anything he
        // could not already touch standing.
        if ball_distance > prof.effective_dive_distance {
            return false;
        }

        // Check if ball is moving towards the keeper (important - don't dive at balls going away!)
        let ball_towards_keeper = ctx.ball().is_towards_player_with_angle(0.5);
        if !ball_towards_keeper {
            // Ball moving away or parallel - no need to dive
            return false;
        }

        // Calculate how close the ball will get if keeper doesn't dive
        let ball_to_keeper = (keeper_position - ball_position)
            .try_normalize(0.01)
            .unwrap_or_default();
        let ball_vel_normalized = if ball_speed > 0.01 {
            ball_velocity.normalize()
        } else {
            return false;
        };

        // Dot product to see if ball trajectory will bring it close
        let trajectory_alignment = ball_to_keeper.dot(&ball_vel_normalized);

        // If ball is moving towards keeper but not directly, adjust dive threshold
        let trajectory_factor = trajectory_alignment.max(0.0);

        // Ticks until the ball reaches him. The old `.max(1.0)` floor on
        // the divisor made a slow ball read as arriving sooner than a fast
        // one below 1 u/tick, which is backwards.
        let time_to_reach = ball_distance / ball_speed.max(0.05);

        // Where it will be when it gets there.
        let predicted_ball_pos = ball_position + ball_velocity * time_to_reach.min(60.0);
        let predicted_distance = (predicted_ball_pos - keeper_position).magnitude();

        // Decision factors:
        // 1. Ball is getting closer (predicted distance < current distance)
        // 2. Ball will be very close soon
        // 3. Keeper doesn't have time to run there

        let ball_getting_closer = predicted_distance < ball_distance;

        // How long it takes him to run there, in the same ticks. This read
        // `skills.physical.pace` — a raw 1-20 attribute — as a speed in
        // units per tick, i.e. up to 250 m/s, so `time_to_run_to_ball` came
        // out near zero and "can he get there on his feet" answered YES for
        // every ball on the pitch. `goalkeeper_max_speed` is the number the
        // engine actually moves him at.
        let keeper_sprint_speed = ctx
            .player
            .skills
            .goalkeeper_max_speed(
                ctx.player.player_attributes.condition,
                GoalkeeperSpeedContext::Explosive,
            )
            .max(0.1);
        let time_to_run_to_ball = ball_distance / keeper_sprint_speed;

        // Dive if:
        // - Ball is close and getting closer
        // - Ball speed suggests keeper can't reach by running
        // - Keeper's skills support the dive decision
        //
        // In TICKS, like everything else here — this was `0.8 + …`, i.e.
        // "the ball arrives within eight thousandths of a second", which
        // no ball ever does.
        let urgency_threshold = 20.0 + (anticipation * 30.0);
        let dive_urgency = time_to_reach < urgency_threshold;

        // Different scenarios based on ball speed
        if ball_speed > FAST {
            // Struck shot — there is no running to this one.
            let reflex_threshold = 12.0 + reflexes * 14.0;
            ball_getting_closer
                && ball_distance < (10.0 + agility * 16.0 + reflexes * 8.0)
                && time_to_reach < reflex_threshold
                && trajectory_factor > 0.5
        } else if ball_speed > DRIVEN {
            // Firm shot or a driven ball across the face of goal.
            let can_catch_running = time_to_run_to_ball < time_to_reach * 1.3;

            if can_catch_running {
                // Can probably get there on his feet — dive only if it is
                // right on him or he is brave enough to go through it.
                ball_distance < 12.0 && bravery > 0.45 && ball_getting_closer
            } else {
                ball_distance < (12.0 + agility * 14.0 + positioning * 6.0)
                    && dive_urgency
                    && trajectory_factor > 0.45
                    && bravery > 0.30
            }
        } else {
            // Rolling or a slow loose ball: he should be picking this up,
            // not going to ground for it. Diving is for the one that is
            // about to go past him.
            let can_catch_running = time_to_run_to_ball < time_to_reach * 1.5;
            if can_catch_running {
                false
            } else {
                ball_distance < (8.0 + agility * 10.0)
                    && predicted_distance < 12.0
                    && trajectory_factor > 0.4
                    && bravery > 0.4
            }
        }
    }
}
