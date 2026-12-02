use crate::r#match::defenders::states::DefenderState;
use crate::r#match::defenders::states::shared::{
    ActivityIntensity, DefenderCondition, DefenderRead,
};
use crate::r#match::player::strategies::shared::states::{LooseBallChase, LooseBallSeparation};
use crate::r#match::{
    ConditionContext, StateChangeResult, StateProcessingContext, StateProcessingHandler,
};
use nalgebra::Vector3;

#[derive(Default, Clone)]
pub struct DefenderTakeBallState {}

impl StateProcessingHandler for DefenderTakeBallState {
    fn process(&self, ctx: &StateProcessingContext) -> Option<StateChangeResult> {
        // His and at his feet → TakeBall is the wrong state. Drop to
        // Running so the ball-on-foot paths can clear / pass / dribble.
        // His but beyond his feet is still a chase: nothing draws it to
        // him (`Ball::move_to`), he has to get there.
        if ctx.ball().mine_to_play() {
            return Some(StateChangeResult::with_defender_state(
                DefenderState::Running,
            ));
        }
        // Somebody else has it: the chase is over, and the read says what
        // comes next.
        if ctx.ball().is_owned() && !ctx.player.has_ball(ctx) {
            return Some(DefenderRead::change(ctx));
        }

        // Ball is loose: commit. No distance cap, no teammate yield, no
        // "opponent is closer" bailout. The Running state's
        // `is_best_player_to_chase_ball` already committed this player.
        // Spatial-proximity checks against stationary rivals created
        // stalemates where nobody actually went for the ball.
        None
    }
    fn velocity(&self, ctx: &StateProcessingContext) -> Option<Vector3<f32>> {
        // Run to where the ball is GOING. The aim point crosses smoothly
        // from the meeting point on the ground to the landing spot as the
        // ball rises — see `LooseBallChase::aim`.
        //
        // ⚠ THIS STATE AIMED AT WHERE THE BALL WAS, FOR ITS WHOLE LIFE.
        //
        // `Ball::calculate_landing_position` returns the ball's own
        // position for anything on the turf, and `Pursuit` — the one
        // thing meant to lead a moving target — clamps its lead to five
        // TICKS. So a defender chasing a ground pass was steered at a
        // point inside half a metre of the ball on every tick, which is a
        // tail chase: his heading converges on the ball's and he trails
        // it at a fixed gap. Reported from the viewer as *"defenders with
        // TakeBall don't intercept, they run parallel with the ball"*,
        // and measured at 44% of a defender's samples in that state
        // (`mid_run_diag::CHASE_SAMPLES`). `SteeringBehavior::Intercept`
        // carries the numbers and `OF_TAIL_CHASE` restores the old model.
        //
        // ── on the flicker note this comment used to carry ────────────
        //
        // It listed five ruled-out hypotheses for `Defender: Take Ball`
        // being the engine's largest source of velocity reversals at
        // 5.8-6.5 per second held, and said the next attempt should
        // instrument rather than inspect. The instrument built for the
        // chase report is not that instrument — it measures aim, not
        // stability — but `dev_match trace` no longer ranks this state in
        // the top twelve at all, in EITHER arm of `OF_TAIL_CHASE`. So the
        // flicker was fixed by something else, some time between that
        // note and now, and the five hypotheses are left recorded below
        // because they are still worth not repeating:
        //
        //   1. the aerial/ground aim point snapping at `z > 2.3`
        //      (blended — kept, in `LooseBallChase::aim`);
        //   2. the separation weight's 0.3 -> 1.0 step at 10u (smoothed);
        //   3. the separation force entirely (disabled outright);
        //   4. `Pursuit`'s discontinuous interception solver (rewritten
        //      continuous — kept, in `steering.rs`);
        //   5. `Pursuit` swapped for `Arrive` across the whole range.
        //
        // Also ruled OUT: the chaser faithfully tracking a jittery ball.
        // The ball's own direction was measured reversing **6 times in
        // 1.38M ticks** (the `(ball direction changes)` control row), so
        // the target is essentially perfectly stable and any instability
        // is generated on the player side.
        let (target, mut arrive_velocity) = LooseBallChase::aim(ctx);

        // Add separation force to prevent player stacking, ramped down as
        // he closes on the ball. Shared with every other `TakeBall` state;
        // see `LooseBallChase::apply_separation` for the ramp's shape and
        // why its step at the claim distance is deliberate.
        const SEPARATION: LooseBallSeparation = LooseBallSeparation::new(0.4, 10.0);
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
        // ⚠ THIS IS A SPEED CAP, NOT JUST FATIGUE ACCOUNTING.
        //
        // `MovementEffort::speed_fraction` turns the intensity into a hard
        // ceiling on how fast the player may move, and this line used to
        // read `Moderate` — **0.52 of his top speed** — with the comment
        // "taking ball involves movement towards ball - moderate
        // intensity". Midfielders and forwards chase the same loose ball
        // at `VeryHigh` (0.95).
        //
        // So a defender racing a forward for a loose ball ran at 55% of
        // the forward's speed. He lost races he started far closer to,
        // which is exactly how it was reported from the viewer: "defenders
        // with Take Ball not running to the ball, and the opponent is
        // first even though he had the bigger distance".
        //
        // `MovementEffort`'s own tier list has always said where this
        // belongs — "Explosive: runs in behind, shooting, tackling,
        // **chasing loose balls**". A defender sprinting for a fifty-fifty
        // is the same action as anyone else sprinting for it; nothing
        // about his shirt number makes it a jog.
        DefenderCondition::new(ActivityIntensity::VeryHigh).process(ctx);
    }
}
