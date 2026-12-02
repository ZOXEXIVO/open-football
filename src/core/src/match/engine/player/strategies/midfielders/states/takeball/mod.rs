use crate::r#match::midfielders::states::MidfielderState;
use crate::r#match::midfielders::states::shared::{
    ActivityIntensity, MidfielderCondition, MidfielderRead,
};
use crate::r#match::player::strategies::shared::states::{LooseBallChase, LooseBallSeparation};
use crate::r#match::{
    ConditionContext, StateChangeResult, StateProcessingContext, StateProcessingHandler,
};
use nalgebra::Vector3;

#[derive(Default, Clone)]
pub struct MidfielderTakeBallState {}

impl StateProcessingHandler for MidfielderTakeBallState {
    fn process(&self, ctx: &StateProcessingContext) -> Option<StateChangeResult> {
        // His and at his feet → TakeBall is the wrong state. Drop to
        // Running so the ball-on-foot paths can pick Pass / Dribble. His
        // but beyond his feet is still a chase: nothing draws it to him
        // (`Ball::move_to`), he has to get there.
        if ctx.ball().mine_to_play() {
            return Some(StateChangeResult::with_midfielder_state(
                MidfielderState::Running,
            ));
        }
        // Somebody else has it: the read.
        if ctx.ball().is_owned() && !ctx.player.has_ball(ctx) {
            return Some(MidfielderRead::change(ctx));
        }

        // Ball is loose: commit. No distance cap, no teammate yield, no
        // "opponent is closer" bailout: the election committed him, and
        // the dispatcher yields him when it no longer does. Spatial-
        // proximity checks against stationary rivals created stalemates
        // where nobody actually went for the ball.
        None
    }

    fn velocity(&self, ctx: &StateProcessingContext) -> Option<Vector3<f32>> {
        // Pursuit predicts an interception point from our speed and the
        // ball's velocity; reduces to Seek when the ball is stationary.
        // Seek alone would chase a moving ball's *current* position and
        // always lag behind — fatal for a ground pass rolling through us.
        //
        // Aim point and steering both cross smoothly from the ball itself
        // to its landing spot as it rises. This used to snap at
        // `ball_pos.z > 2.3`, which inverted the chaser's velocity every
        // time a bouncing ball crossed that height — see
        // `LooseBallChase::aim` for the measurement.
        let (target, mut arrive_velocity) = LooseBallChase::aim(ctx);

        // Add separation force to prevent player stacking, ramped down as
        // he closes on the ball. Shared with every other `TakeBall` state;
        // see `LooseBallChase::apply_separation`.
        const SEPARATION: LooseBallSeparation = LooseBallSeparation::new(0.5, 15.0);
        LooseBallChase::apply_separation(
            ctx,
            target,
            &mut arrive_velocity,
            SEPARATION,
            ctx.player.max_speed_with_condition_cached(),
        );

        Some(arrive_velocity)
    }

    fn process_conditions(&self, ctx: ConditionContext) {
        // Taking ball is very high intensity - explosive action to claim possession
        MidfielderCondition::new(ActivityIntensity::VeryHigh).process(ctx);
    }
}
