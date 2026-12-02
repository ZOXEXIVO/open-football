use crate::r#match::forwarders::states::ForwardState;
use crate::r#match::forwarders::states::shared::{
    ActivityIntensity, ForwardCondition, ForwardRead,
};
use crate::r#match::player::strategies::shared::states::{LooseBallChase, LooseBallSeparation};
use crate::r#match::{
    ConditionContext, StateChangeResult, StateProcessingContext, StateProcessingHandler,
};
use nalgebra::Vector3;

#[derive(Default, Clone)]
pub struct ForwardTakeBallState {}

impl StateProcessingHandler for ForwardTakeBallState {
    fn process(&self, ctx: &StateProcessingContext) -> Option<StateChangeResult> {
        // His and at his feet — TakeBall is the wrong state. Transition
        // to Running so the "has ball" paths can pick Shooting / Passing /
        // Dribbling. His but beyond his feet is still a chase: nothing
        // draws it to him (`Ball::move_to`), he has to get there.
        if ctx.ball().mine_to_play() {
            return Some(StateChangeResult::with_forward_state(ForwardState::Running));
        }
        // Somebody else has it: the read's.
        if ctx.ball().is_owned() && !ctx.player.has_ball(ctx) {
            return Some(ForwardRead::change(ctx));
        }

        // Ball is loose: commit. No distance cap, no teammate yield, no
        // "opponent is closer" bailout. The election committed this player;
        // second-guessing here created stalemates where two players each
        // deferred to the other and a stationary ball sat untouched.
        None
    }

    fn velocity(&self, ctx: &StateProcessingContext) -> Option<Vector3<f32>> {
        // For an in-flight pass, the ball has real velocity — Seek would
        // just chase the ball's current position and lag behind. Pursuit
        // predicts an interception point based on our speed and the ball's
        // velocity, which is what we want whether the ball is rolling flat,
        // arriving from a lofted pass, or stationary (Pursuit reduces to
        // Seek when target velocity is ~0).
        //
        // If the ball is aerial the stable target is the landing point —
        // Pursuit on a flying ball overshoots — and for ground balls it is
        // the ball itself, led by its velocity. Both the aim point and the
        // steering cross smoothly between the two as it rises. This used to
        // snap at `ball_pos.z > 2.3`, which inverted the chaser's velocity
        // every time a bouncing ball crossed that height — see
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
        ForwardCondition::new(ActivityIntensity::VeryHigh).process(ctx);
    }
}
