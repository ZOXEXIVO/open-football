use crate::r#match::forwarders::states::ForwardState;
use crate::r#match::forwarders::states::shared::{
    ActivityIntensity, ForwardCondition, ForwardRead,
};
use crate::r#match::player::strategies::shared::team::ShapeStation;
use crate::r#match::shared_states::ShapeTempo;
use crate::r#match::{
    ConditionContext, StateChangeResult, StateProcessingContext, StateProcessingHandler,
};
use nalgebra::Vector3;

/// **Alert: the play is in reach of his place.** The same place the relaxed
/// forward walks to, held on his toes; the read sends him on a job, into the
/// press or back to a walk.
#[derive(Default, Clone)]
pub struct ForwardHoldingShapeState {}

impl StateProcessingHandler for ForwardHoldingShapeState {
    fn process(&self, ctx: &StateProcessingContext) -> Option<StateChangeResult> {
        ForwardRead::hold(ctx, ForwardState::HoldingShape)
    }

    fn velocity(&self, ctx: &StateProcessingContext) -> Option<Vector3<f32>> {
        ShapeStation::arrive(ctx)
    }

    fn process_conditions(&self, ctx: ConditionContext) {
        ForwardCondition::new(ShapeTempo::forward_declared(&ctx, ActivityIntensity::High))
            .process(ctx);
    }
}
