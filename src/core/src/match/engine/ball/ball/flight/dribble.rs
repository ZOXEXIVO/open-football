//! A reception cushions the incoming ball once. Subsequent touches
//! require the runner to catch up with it again.
use super::motion::Carrier;
use crate::r#match::engine::ball::ball::{Ball, BallRoll, GRAVITY_PER_TICK};
use nalgebra::Vector3;

#[derive(Default)]
pub(crate) struct Dribble {
    age: u8,
    slip: f32,
    last_run: Vector3<f32>,
}

impl Dribble {
    /// About 0.6 g while a push is sliding into rolling contact, in
    /// horizontal units per tick squared. This can only take pace off.
    const GRIP: f32 = 0.6 * GRAVITY_PER_TICK * 8.0;

    fn roll(&mut self, velocity: &mut Vector3<f32>) {
        self.age = self.age.saturating_add(1);
        if self.slip > 0.0 {
            let loss = self.slip.min(Self::GRIP);
            self.slip -= loss;
            let speed = velocity.xy().norm();
            *velocity *= 1.0 - loss / speed.max(loss);
        }
    }

    /// The receiving foot can give with a pass. Aim the exit velocity
    /// back into the stance once, including for a chest control. A placed
    /// ball and a stationary player have no relative motion to cushion.
    pub(super) fn receive(ball: &mut Ball, carrier: Carrier) {
        ball.dribble = Self::default();
        let gap = carrier.position - ball.position;
        // A runner overtaking a slow roll can let it reach the boot.
        // Accelerating it to his pace at the edge of his stride makes
        // him chase his own first touch, particularly on a keeper pickup.
        let speed_sq = ball.velocity.xy().norm_squared();
        let walking_onto = speed_sq < carrier.velocity.xy().norm_squared()
            && !Ball::at_feet(ball.position, carrier.position)
            && Ball::travel_passes(
                ball.position,
                ball.velocity - carrier.velocity,
                ball.position,
                carrier.position,
                Ball::AT_FEET,
            );
        if ball.position.z <= Ball::DECK && (speed_sq < 1e-6 || walking_onto) {
            ball.dribble.age = u8::MAX;
            return;
        }
        let fall = (ball.velocity.z.powi(2) + 2.0 * GRAVITY_PER_TICK * ball.position.z).sqrt();
        let ticks = ((fall + ball.velocity.z) / GRAVITY_PER_TICK).max(28.0);
        // Rolling resistance will also slow a runner's first touch.
        let cushion = (gap.xy() / ticks).cap_magnitude(Ball::CARRY_BOUND * 0.85);
        ball.velocity.x = carrier.velocity.x + cushion.x;
        ball.velocity.y = carrier.velocity.y + cushion.y;
    }

    pub(super) fn step(ball: &mut Ball, carrier: Carrier) {
        let state = &mut ball.dribble;
        state.roll(&mut ball.velocity);
        let previous = state.last_run;
        state.last_run = carrier.velocity;
        if !Ball::at_feet(ball.position, carrier.position) {
            return;
        }
        let run = Vector3::new(carrier.velocity.x, carrier.velocity.y, 0.0);
        let speed = run.norm();
        if speed < 0.01 {
            ball.velocity = Vector3::zeros();
            state.slip = 0.0;
            return;
        }

        // A straight run allows a full stride. Cutting or accelerating
        // calls for an earlier touch, provided a boot can reach the ball.
        let ticks = 44.0 + 24.0 * (speed / 0.65).min(1.0);
        let offset = ball.position - carrier.position;
        // A braking runner needs a shorter touch. When the ball is still
        // at his boot but separating along the direction he is braking,
        // cushion it instead of pushing it out in the old direction.
        if state.age >= 10
            && offset.dot(&(previous - run)) > 0.
            && offset.dot(&(ball.velocity - run)) > 0.
            && offset.dot(&run) > 0.
        {
            ball.velocity = run - offset * (Ball::CARRY_BOUND / Ball::AT_FEET);
            ball.velocity.z = 0.;
            state.slip = 0.;
            state.age = 0;
            return;
        }
        let adjust = (ball.velocity - run).norm_squared() > Ball::CARRY_BOUND.powi(2)
            || offset.dot(&run) < 0.0;
        // A dead ball at his feet needs a kick as he sets off, even
        // if he has only just stopped it.
        let starting = ball.velocity.xy().norm_squared() < 1e-6 && speed > BallRoll::STOPPED;
        if !starting && (state.age < 10 || (f32::from(state.age) < ticks && !adjust)) {
            return;
        }

        // Weight a push so a runner maintaining this pace meets it again
        // in front of his stance. The first step precedes rolling drag.
        let travel = 1.0 + BallRoll::distance(1.0, ticks - 1.0);
        let ahead = run * (1.70 / speed);
        let push = (run * ticks + ahead - offset) / travel;
        state.slip = (speed * 0.21).min(0.10);
        let slide = state.slip / Self::GRIP;
        let extra = state.slip * (1.0 - 0.5 * slide / ticks);
        ball.velocity = push + push.try_normalize(1e-5).unwrap_or_default() * extra;
        ball.velocity.z = 0.0;
        state.age = 0;
    }
}
