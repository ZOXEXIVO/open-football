use crate::r#match::events::Event;
use crate::r#match::forwarders::states::ForwardState;
use crate::r#match::forwarders::states::shared::{
    ActivityIntensity, ForwardCondition, ForwardRead,
};
use crate::r#match::player::events::{PlayerEvent, ShootingEventContext};
use crate::r#match::player::strategies::shared::players::ops::forward_shot_decision::ShotDecision;
use crate::r#match::{
    ConditionContext, StateChangeResult, StateProcessingContext, StateProcessingHandler,
};
use nalgebra::Vector3;

#[derive(Default, Clone)]
pub struct ForwardShootingState {}

impl StateProcessingHandler for ForwardShootingState {
    fn process(&self, ctx: &StateProcessingContext) -> Option<StateChangeResult> {
        // Must have possession to shoot
        if !ctx.player.has_ball(ctx) {
            return Some(StateChangeResult::with_forward_state(
                ForwardRead::released(ctx),
            ));
        }

        if ctx.ball().waiting_for_drop() {
            return None;
        }

        let distance_to_goal = ctx.ball().distance_to_opponent_goal();

        // An APPROVED strike is authoritative: when the transition into
        // this state carried a `pending_shot_reason`, the unified helper
        // already weighed distance, clarity, chance quality and skill
        // THIS tick. Re-running range/clarity vetoes here only discards
        // it — measured, only 6% of approved 22-30m strikes ever reached
        // an event. Possession and offside still apply: those are facts
        // about the world, not second opinions about the decision.
        let approved = ctx.player.pending_shot_reason.is_some();

        // Abort for very long range with no clear shot
        // These aborts run AFTER the unified helper already weighed
        // distance, clarity, chance quality and skill. Re-vetoing on a
        // clear lane at 18m (144u) discarded ~94% of the long-range
        // shots the decision layer had just approved — most players
        // have finishing below 0.5 and a fully clear lane is rare at
        // range. Kept only as a backstop for genuinely hopeless
        // efforts.
        if !approved && distance_to_goal > 300.0 && !ctx.player().has_clear_shot() {
            return Some(StateChangeResult::with_forward_state(ForwardState::Running));
        }

        // Medium-long range: need decent finishing or clear shot to commit
        let finishing = ctx.player.skills.technical.finishing / 20.0;
        if !approved
            && distance_to_goal > 260.0
            && finishing < 0.30
            && !ctx.player().has_clear_shot()
        {
            return Some(StateChangeResult::with_forward_state(ForwardState::Running));
        }

        // Last-mile check via the centralised helper. Catches direct
        // entries that didn't tag a `pending_shot_reason` AND any path
        // where conditions changed in the tick between the deciding
        // state and the Shooting state running. If the helper says the
        // shot isn't on, drop back to Running rather than firing.
        // Skip the helper when a `pending_shot_reason` was already set
        // — those callers already evaluated their own gates and have
        // committed to the strike (avoids double-rolling willingness).
        if ctx.player.pending_shot_reason.is_none() {
            match ShotDecision::evaluate(ctx, "FWD_SHOOTING_LASTMILE") {
                ShotDecision::Shoot { .. } => {}
                ShotDecision::Pass => {
                    return Some(StateChangeResult::with_forward_state(ForwardState::Passing));
                }
                ShotDecision::Hold => {
                    return Some(StateChangeResult::with_forward_state(ForwardState::Running));
                }
            }
        }

        // Use the transition-point reason if one was tagged. The
        // caller (e.g. forwarders/running Priority 0.5) sets
        // `pending_shot_reason` so we can tell which code path fired
        // the shot in the per-match log — matches the pass-reason
        // pattern. Fall back to distance-bucketed reason if nothing
        // was tagged (rare — only direct-to-Shooting paths).
        let reason = ctx.player.pending_shot_reason.unwrap_or({
            if distance_to_goal <= 30.0 {
                "FWD_SHOOTING_CLOSE"
            } else if distance_to_goal <= 60.0 {
                "FWD_SHOOTING_MEDIUM"
            } else {
                "FWD_SHOOTING_LONG"
            }
        });

        Some(StateChangeResult::with_forward_state_and_event(
            ForwardRead::released(ctx),
            Event::PlayerEvent(PlayerEvent::Shoot(
                ShootingEventContext::builder()
                    .with_player_id(ctx.player.id)
                    .with_target(ctx.player().shooting_direction())
                    .with_reason(reason)
                    .build(ctx),
            )),
        ))
    }

    fn velocity(&self, _ctx: &StateProcessingContext) -> Option<Vector3<f32>> {
        Some(Vector3::new(0.0, 0.0, 0.0))
    }

    fn process_conditions(&self, ctx: ConditionContext) {
        // Shooting is very high intensity - explosive action
        ForwardCondition::new(ActivityIntensity::VeryHigh).process(ctx);
    }
}
