use crate::r#match::engine::ball::ball::frame::GoalFrame;
use crate::r#match::engine::ball::ball::{Ball, GROUND_FRICTION};
use nalgebra::Vector3;

/// How far a ball rolling on the ground will still travel.
///
/// # Why this has to exist
///
/// [`Ball::calculate_landing_position`] answers "where will it come
/// down", and returns the ball's CURRENT position for anything already
/// on the turf. That is correct for what it is asked, and it means the
/// engine has never had an answer for the commonest loose ball there is:
/// one rolling flat across the grass. Every chaser reads
/// `landing_position`, so for a ground pass every chaser was reading
/// "where the ball is standing", and running at it.
///
/// Rolling is the one phase of a ball's life with a closed form. Ground
/// friction is a fixed proportional loss per tick, so the speed is a
/// geometric decay and the distance is its sum — no integration loop, no
/// bisection, and the same [`GROUND_FRICTION`] the physics uses, so the
/// prediction and the ball cannot drift apart.
pub struct BallRoll;

impl BallRoll {
    /// Speed at which [`Ball::update_velocity`] stops applying friction
    /// and lets the ball sit. Also used for standing-ball notifications.
    pub const STOPPED: f32 = 0.05;

    /// Fraction of its speed a rolling ball keeps each tick.
    const KEPT: f32 = 1.0 - GROUND_FRICTION;

    /// Total ground a ball rolling at `speed` u/tick will ever cover
    /// before it comes to rest, in units.
    ///
    /// The sum of the geometric decay, stopped where the physics stops
    /// it: `(v − v_stop) / (1 − k)`. At the engine's 15%-per-second loss
    /// that is 625 × the surplus speed, so a firm ground pass genuinely
    /// runs most of the length of a pitch — which is why a chaser who
    /// aims at where it is standing never gets near it.
    #[inline]
    pub fn range(speed: f32) -> f32 {
        ((speed - Self::STOPPED) * Self::KEPT / (1.0 - Self::KEPT)).max(0.0)
    }

    /// Where a ground roll crosses between the posts, and the distance
    /// along its path. A roll that will stop short poses no such threat.
    pub(crate) fn goal_crossing(
        at: Vector3<f32>,
        velocity: Vector3<f32>,
        goal: Vector3<f32>,
    ) -> Option<(f32, f32)> {
        let depth = at.x - goal.x;
        if depth * velocity.x >= 0. {
            return None;
        }
        let along = -depth / velocity.x;
        let y = at.y + along * velocity.y;
        let speed = velocity.xy().norm();
        let distance = speed * along;
        (GoalFrame::holds(y - goal.y, 0.) && distance <= Self::range(speed))
            .then_some((y, distance))
    }

    /// The speed that leaves a ball at rest `distance` units on: the
    /// inverse of [`range`](Self::range).
    #[inline]
    pub fn speed_to_rest_at(distance: f32) -> f32 {
        distance.max(0.0) * (1.0 - Self::KEPT) / Self::KEPT + Self::STOPPED
    }

    /// Invert the short flight and subsequent roll of a spill or parry.
    /// The impact loss depends on the incoming angle, so the flight and
    /// roll cannot be solved as a single constant-speed interval.
    pub fn speed_to_rest_at_from(distance: f32, height: f32, rise: f32) -> f32 {
        let ground = Self::speed_to_rest_at(distance);
        if height <= 0.0 && rise == 0.0 {
            return ground;
        }
        let mut low = 0.0;
        let mut high = ground * 4.0;
        for _ in 0..12 {
            let speed = 0.5 * (low + high);
            let (air, landing_speed) = Ball::rebound_flight(speed, height, rise);
            if air + Self::range(landing_speed) < distance {
                low = speed;
            } else {
                high = speed;
            }
        }
        (low + high) * 0.5
    }

    /// Ticks until a ball rolling at `speed` decays to
    /// [`STOPPED`](Self::STOPPED) and sits.
    ///
    /// The inverse of the decay `distance` sums: `kᵗ = v_stop / v`. This
    /// is the natural time horizon for any question about the whole of a
    /// roll — past it the ball is a fixed point at
    /// [`range`](Self::range).
    pub fn rest_ticks(speed: f32) -> f32 {
        if speed <= Self::STOPPED {
            return 0.0;
        }
        (Self::STOPPED / speed).ln() / Self::KEPT.ln()
    }

    /// Ground covered by that ball in `ticks` ticks.
    ///
    /// Continuous in both arguments and saturating at
    /// [`range`](Self::range), so an arbitrarily distant time horizon
    /// simply returns the resting point instead of running off the map —
    /// which is what makes it safe to ask this for a chase the runner
    /// cannot win.
    pub fn distance(speed: f32, ticks: f32) -> f32 {
        if ticks.is_nan() || ticks <= 0.0 || speed <= Self::STOPPED {
            return 0.0;
        }
        Self::distance_decayed(speed, Self::decay(ticks))
    }

    /// Ticks the ball takes to cover `distance` of its roll — the inverse
    /// of [`distance`](Self::distance), and [`rest_ticks`](Self::rest_ticks)
    /// for anything at or past the resting point.
    pub fn ticks_to(speed: f32, distance: f32) -> f32 {
        if distance <= 0.0 || speed <= Self::STOPPED {
            return 0.0;
        }
        if distance >= Self::range(speed) {
            return Self::rest_ticks(speed);
        }
        (1.0 - distance * (1.0 - Self::KEPT) / (speed * Self::KEPT)).ln() / Self::KEPT.ln()
    }

    /// `kᵗ` — the share of its speed a roll still has after `ticks`.
    ///
    /// An `exp` rather than `powf`: the base is fixed, so its log folds to
    /// a constant and the chase solvers, which ask this on every sample of
    /// every chaser every tick, pay for one transcendental instead of two.
    #[inline]
    pub fn decay(ticks: f32) -> f32 {
        (ticks * Self::KEPT.ln()).exp()
    }

    /// [`distance`](Self::distance) for a roll that has decayed to
    /// `decay` = `kᵗ` of its speed. Lets a solver stepping through time
    /// carry the decay forward by multiplication instead of re-deriving it.
    #[inline]
    pub fn distance_decayed(speed: f32, decay: f32) -> f32 {
        // The physics decays the speed BEFORE it steps the position, so
        // the first tick already moves at `v·k` and the sum carries a
        // leading `k`. Dropping it over-predicts by 0.16% — half a unit
        // over a full-length roll, which is exactly the error the
        // agreement test caught.
        let travelled = speed * Self::KEPT * (1.0 - decay) / (1.0 - Self::KEPT);
        travelled.min(Self::range(speed))
    }
}
