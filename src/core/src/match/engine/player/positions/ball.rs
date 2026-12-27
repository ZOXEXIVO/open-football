use crate::r#match::Ball;
use crate::r#match::engine::ball::ball::AerialReach;
use nalgebra::Vector3;

pub struct BallFieldData {
    pub position: Vector3<f32>,
    /// The ball's own motion — zero while it is carried. See
    /// [`Ball::own_velocity`].
    pub velocity: Vector3<f32>,
    /// Rotation on the ball, in the same frame `SpinModel` stores it.
    ///
    /// Here because a state that wants to know where a ball in flight is
    /// GOING has to integrate the same forces the physics applies, and on
    /// a struck ball Magnus is not a rounding term — it is the dip that
    /// puts a shot under the bar. Without it `KeeperShotSave::roll` would
    /// project a different flight from the one `Ball::try_save_shot`
    /// projects, and the two must never disagree about the same ball.
    /// See [`Ball::ballistic_crossing`].
    pub spin: Vector3<f32>,
    pub landing_position: Vector3<f32>,
    /// Where an open aerial contest can be played before the first bounce.
    pub cross_drop: Option<Vector3<f32>>,
}

impl BallFieldData {
    #[inline]
    pub fn update_from(&mut self, ball: &Ball) {
        *self = Self::from(ball);
    }

    fn cross_drop(ball: &Ball) -> Option<Vector3<f32>> {
        if ball.cross_contest_resolved
            || ball.current_owner.is_some()
            || (ball.velocity.z <= 0.0 && ball.position.z <= AerialReach::VOLLEY)
        {
            return None;
        }
        let (drop, _) = ball.natural_drop(AerialReach::ATTACKED)?;
        Some(Vector3::new(drop.x, drop.y, 0.0))
    }
}

impl From<&Ball> for BallFieldData {
    #[inline]
    fn from(ball: &Ball) -> Self {
        BallFieldData {
            position: ball.position,
            velocity: ball.own_velocity(),
            spin: ball.spin,
            landing_position: ball.cached_landing_position,
            cross_drop: Self::cross_drop(ball),
        }
    }
}
