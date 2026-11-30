use crate::r#match::forwarders::states::ForwardState;
use crate::r#match::midfielders::states::MidfielderState;
use crate::r#match::player::state::PlayerState;
use crate::r#match::{StateProcessingContext, SteeringBehavior};
use nalgebra::Vector3;

/// Where a player's shape position is, and whether he is far enough
/// off it to be worth a recovery run.
pub struct ShapeStation;

impl ShapeStation {
    /// Recovery run is complete inside this radius. Same value
    /// `MidfielderReturningState` has always used to hand back to
    /// `Running`, so "arrived" means exactly what it did before.
    pub const HOME: f32 = 80.0;
    /// A midfielder already home is only sent back out once he has
    /// drifted past this. The gap to `HOME` is the commitment that stops
    /// the two states contradicting each other.
    pub const DISPLACED: f32 = 110.0;

    /// Distance from the player's shape position.
    pub fn drift(ctx: &StateProcessingContext) -> f32 {
        (ctx.player.position - ctx.team().my_anchor()).magnitude()
    }

    /// The arrival every holding-shape state uses: walk to the shape
    /// anchor unless already inside a stride, with a little separation so
    /// two men sent to the same place do not stand in each other.
    pub fn arrive(ctx: &StateProcessingContext) -> Option<Vector3<f32>> {
        let place = ctx.team().my_anchor();
        if (place - ctx.player.position).magnitude() < 5.0 {
            return Some(Vector3::zeros());
        }
        Some(
            SteeringBehavior::Arrive {
                target: place,
                slowing_distance: 25.0,
            }
            .calculate(ctx.player)
            .velocity
                + ctx.player().separation_velocity() * 0.4,
        )
    }

    /// Is there a recovery run left to make?
    ///
    /// Hysteretic on the current state: a player already on a recovery run
    /// keeps going until he is inside `HOME`, while one who is not has to
    /// have drifted past `DISPLACED` before a fresh recovery is worth
    /// starting. Both sides of the hand-off read this, so neither can
    /// contradict the other.
    pub fn should_recover(ctx: &StateProcessingContext) -> bool {
        let returning = matches!(
            ctx.player.state,
            PlayerState::Midfielder(MidfielderState::Returning | MidfielderState::TrackingBack)
                | PlayerState::Forward(ForwardState::Returning)
        );
        let band = if returning {
            Self::HOME
        } else {
            Self::DISPLACED
        };
        Self::drift(ctx) > band
    }
}
