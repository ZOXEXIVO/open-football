//! Turn preparation and follow-through in match time.
use super::{Actors, PlayerActor, Spring, Track};
use glam::{Vec2, Vec3};
use std::f32::consts::{PI, TAU};

/// The bearing of the next step can disagree with both the chest and the
/// current velocity. Keep the two signals separate, especially on a retreat.
#[derive(Clone, Copy, Default)]
pub(super) struct Turn {
    pub yaw_rate: f32,
    pub lead: f32,
    pub load: f32,
    lead_rate: f32,
    load_rate: f32,
}

impl Turn {
    /// Sample only the next support window. A gap, a placement or the end of
    /// loaded data is not evidence that the runner is about to stop.
    pub fn exit(track: &Track, now: f64, bounds: (f64, f64)) -> Option<Vec3> {
        let then = now + 145.;
        if then > bounds.1 || then > track.span()?.1 || track.placed_between(now, then) {
            return None;
        }
        let cue = track.motion_at(then, bounds.0, bounds.1);
        (!cue.placed).then_some(cue.velocity)
    }

    fn anticipate(&mut self, angle: f32, brake: f32, dt: f32) {
        let coil = Spring {
            period: 0.30,
            damping: 0.90,
        };
        coil.settle(&mut self.lead, &mut self.lead_rate, angle, dt);
        let sink = Spring {
            period: 0.38,
            damping: 0.85,
        };
        sink.settle(&mut self.load, &mut self.load_rate, brake, dt);
    }
}

impl PlayerActor {
    pub(super) fn turn_towards(
        &mut self,
        wanted: Vec3,
        exit: Option<Vec3>,
        dt: f32,
        reset: bool,
    ) -> f32 {
        let Some(direction) = Vec2::new(wanted.x, wanted.z).try_normalize() else {
            self.steering.anticipate(0., 0., dt);
            return 0.;
        };
        let wrap = |angle: f32| (angle + PI).rem_euclid(TAU) - PI;
        let mut angle = wrap(direction.x.atan2(direction.y) - self.heading);
        if reset {
            self.heading += angle;
            self.steering = Turn::default();
            return 0.;
        }

        let mut brake = 0.;
        if let Some(next) = exit {
            let going = self.tread_vec.normalize_or_zero();
            let speed = self.tread;
            // Deceleration along the old path also catches a cut with no
            // net loss of speed. A turn in place is driven by facing alone.
            brake = Actors::ease((speed - going.dot(next) - 0.45) / 3.8)
                * Actors::ease((speed - 0.6) / 1.7);
            let running =
                Actors::ease((self.speed - 2.) / 1.7) * Actors::ease((next.length() - 0.6) / 1.8);
            let course = wrap(next.x.atan2(next.z) - self.heading);
            let arc = wrap(course - angle);
            // Do not chase an ambiguous sign at the back of a U-turn.
            let side = if arc.abs() > 2.7 && self.steering.lead.abs() > 0.1 {
                self.steering.lead.signum()
            } else {
                arc.signum()
            };
            angle += side * arc.abs().min(1.7) * running * (0.50 + 0.36 * brake);
        }
        if angle.abs() > 2.65
            && angle * self.steering.yaw_rate < 0.
            && self.steering.yaw_rate.abs() > 1.0
        {
            angle -= TAU * angle.signum();
        }
        let effort = Actors::ease((angle.abs() - 0.3) / 1.35);
        self.steering
            .anticipate((angle / 1.1).clamp(-1., 1.), brake.max(0.82 * effort), dt);

        let before = self.heading;
        let pace = (self.speed / Actors::SPRINT).clamp(0., 1.);
        let planted = self.steering.load.clamp(0., 1.);
        let spring = Spring {
            period: Actors::TURN_RESPONSE * TAU * (1. - 0.46 * planted),
            damping: 1.,
        };
        spring.settle(
            &mut self.heading,
            &mut self.steering.yaw_rate,
            before + angle,
            dt,
        );
        // As the runner sits into the outside foot he can swivel, then
        // accelerates away. Return to the wider running arc on release.
        let (pivot, arc) = Actors::PIVOT_RATE;
        let limit = (pivot + (arc - pivot) * pace * (1. - planted)) * (1. - self.extended());
        self.steering.yaw_rate = self.steering.yaw_rate.clamp(-limit, limit);
        let yaw = (self.heading - before).clamp(-limit * dt, limit * dt);
        self.heading = before + yaw;
        yaw
    }
}
