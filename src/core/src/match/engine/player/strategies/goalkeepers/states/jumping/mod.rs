use crate::r#match::goalkeepers::states::GoalkeeperPunchingState;
use crate::r#match::goalkeepers::states::shared::{
    ActivityIntensity, GoalkeeperCondition, KeeperRead, ReadLevel, Reading,
};
use crate::r#match::goalkeepers::states::state::GoalkeeperState;
use crate::r#match::{
    ClaimOutcome, ConditionContext, StateChangeResult, StateProcessingContext,
    StateProcessingHandler,
};
use nalgebra::Vector3;

/// Backstop only — the real length of the state is the leap itself, and
/// he is on the ground again when `MatchPlayer::height` returns to zero:
/// 55-75 ENGINE ticks for the apexes `PlayerMatchState::leap_apex` asks
/// for, which is ~28-38 of the AI ticks `in_state_time` counts.
///
/// This was 25 AI ticks and was the ONLY exit, so a keeper left the state
/// before he had come down and spent the rest of his own jump airborne
/// while the state machine had him standing.
const MAX_JUMP_TICKS: u64 = 110;

#[derive(Default, Clone)]
pub struct GoalkeeperJumpingState {}

impl StateProcessingHandler for GoalkeeperJumpingState {
    fn process(&self, ctx: &StateProcessingContext) -> Option<StateChangeResult> {
        if ctx.player.keeper_motion.is_some_and(|m| m.loading()) {
            return None;
        }
        // Got it in the air — come down with it.
        if ctx.player.has_ball(ctx) {
            return Some(StateChangeResult::with_goalkeeper_state(
                GoalkeeperState::HoldingBall,
            ));
        }

        // Back on the floor with nothing: the claim is over, and the read
        // has him. Another leap at the same ball is a new claim, made from
        // his feet, because a leap is only taken on the way into this state.
        if (!ctx.player.is_airborne() && ctx.in_state_time > 4)
            || ctx.in_state_time >= MAX_JUMP_TICKS
        {
            return Some(match KeeperRead::from(ctx, ReadLevel::Possession) {
                Reading::Go(change) => change,
                Reading::Mine | Reading::Clear => {
                    StateChangeResult::with_goalkeeper_state(KeeperRead::phase(ctx))
                }
            });
        }

        // The aerial contest decides the claim as the ball reaches him and
        // takes a caught one into his gloves. Its fist on the ball is his to
        // throw; anything else, he is only coming down.
        if ctx.player.pending_claim == Some(ClaimOutcome::Punched) {
            return Some(GoalkeeperPunchingState::strike(ctx));
        }

        None
    }

    fn velocity(&self, _ctx: &StateProcessingContext) -> Option<Vector3<f32>> {
        Some(Vector3::zeros())
    }

    fn process_conditions(&self, ctx: ConditionContext) {
        // Jumping is a very high intensity activity requiring significant energy expenditure
        GoalkeeperCondition::new(ActivityIntensity::VeryHigh).process(ctx);
    }
}
