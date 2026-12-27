use crate::r#match::forwarders::states::ForwardState;
use crate::r#match::midfielders::states::MidfielderState;
use crate::r#match::player::state::PlayerState;
use crate::r#match::{StateProcessingContext, SteeringBehavior};
use nalgebra::Vector3;

/// Where a player's shape position is, and whether he is far enough
/// off it to be worth a recovery run.
pub struct ShapeStation;

impl ShapeStation {
    /// Handoff distance for a forward returning to his shape.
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

    /// A midfielder slides with the block as a pass travels across him.
    /// He can hold his lane during a lateral shift, but a gap in depth
    /// demands immediate recovery. Once he starts, finish within 6 m of
    /// the moving anchor before handing back to ordinary positioning.
    pub fn should_recover(ctx: &StateProcessingContext) -> bool {
        let offset = (ctx.player.position - ctx.team().my_anchor()).xy();
        let band = match ctx.player.state {
            PlayerState::Midfielder(MidfielderState::Returning | MidfielderState::TrackingBack) => {
                48.0
            }
            PlayerState::Midfielder(_) if offset.x.abs() < Self::HOME => 144.0,
            PlayerState::Forward(ForwardState::Returning) => Self::HOME,
            _ => Self::DISPLACED,
        };
        offset.norm_squared() > band * band
    }
}
