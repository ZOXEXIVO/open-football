use crate::r#match::midfielders::states::MidfielderState;
use crate::r#match::midfielders::states::shared::{
    ActivityIntensity, MidfielderCondition, MidfielderRead,
};
use crate::r#match::player::strategies::shared::team::ShapeStation;
use crate::r#match::shared_states::ShapeTempo;
use crate::r#match::{
    ConditionContext, StateChangeResult, StateProcessingContext, StateProcessingHandler,
};
use nalgebra::Vector3;

/// **Alert: the play is in reach of his place.** The same place the relaxed
/// midfielder walks to, held on his toes; the read sends him on a job, into
/// a duel or back to a walk.
#[derive(Default, Clone)]
pub struct MidfielderHoldingShapeState {}

impl StateProcessingHandler for MidfielderHoldingShapeState {
    fn process(&self, ctx: &StateProcessingContext) -> Option<StateChangeResult> {
        MidfielderRead::hold(ctx, MidfielderState::HoldingShape)
    }

    fn velocity(&self, ctx: &StateProcessingContext) -> Option<Vector3<f32>> {
        ShapeStation::arrive(ctx)
    }

    fn process_conditions(&self, ctx: ConditionContext) {
        MidfielderCondition::new(ShapeTempo::midfielder_declared(
            &ctx,
            ActivityIntensity::High,
        ))
        .process(ctx);
    }
}
