//! Plan both boot paths in the frame of the open hips. Once the pelvis
//! can reach both targets, solve the two fixed-length chains together.
use super::{Actors, Gait, Joint, Physique};
use glam::{Quat, Vec3};
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy)]
pub(super) struct Stride {
    pub shift: Vec3,
    pub twist: f32,
    pub roll: f32,
    pub steps: [Step; 2],
}

#[derive(Clone, Copy)]
pub(super) struct Step {
    pub splay: f32,
    pub hip: f32,
    pub knee: f32,
    pub ankle: Quat,
}

struct Target {
    ankle: Vec3,
    foot: Quat,
}

impl Stride {
    pub fn plan(g: &Gait) -> Self {
        let moving = Joint::afoot(g);
        let pivot = g.pivot;
        let landing = g.land - g.split_step();
        let active = moving.max(pivot).max(g.ready).max(landing) * (1. - g.split_step());
        let lateral = Joint::sidling(g);
        let retreat = Joint::backing(g);
        let run = Joint::loading(g);
        let braking = (-g.driving()).max(0.) * moving;
        let cutting = g.steer.y.max(pivot).max(0.65 * g.turn.abs() * moving);
        let plant = -g.phase.cos();
        let free = 1. - Joint::taper(g.swing) * g.power.max(g.trap);
        let weight = plant * moving.max(pivot) * free * (1. - g.land);
        let twist =
            -Joint::HIP_TWIST * Joint::cycling(g) * g.spring * g.phase.sin() * g.course.y * free
                + Joint::SHUFFLE_TWIST * g.course.x * lateral
                - 0.22 * g.swivel
                + 0.12 * g.steer.x * moving;
        let roll = weight * (0.055 + 0.045 * lateral);
        let shift = Vec3::new(
            weight * (0.038 - 0.019 * run + 0.045 * lateral)
                + 0.052 * g.steer.x * active
                + 0.024 * g.ready * g.signature,
            0.,
            -0.045 * g.ready - 0.058 * braking - 0.055 * cutting + 0.024 * g.drive * moving,
        );
        let compression = 0.072 * lateral
            + 0.060 * retreat
            + 0.055 * braking
            + 0.030 * g.driving().max(0.) * moving
            + 0.097 * cutting
            + 0.035 * g.carrying
            + 0.075 * g.ready
            + 0.105 * landing;
        // Walkers vault over a straight leg. Runners are lowest when they
        // absorb weight, then extend through toe-off and float between steps.
        let vault = -0.036 * (1. - plant * plant) * moving;
        let bounce = (0.023 - 0.086 * plant * plant) * g.spring;
        let desired = vault + (bounce - vault) * run - compression.min(0.195);
        let sockets =
            [-1., 1.].map(|s| shift + Self::socket(s, twist, roll) + Vec3::Y * Physique::HIP);
        let mut targets = [-1., 1.].map(|side| Target::at(g, side));
        let height = targets
            .iter_mut()
            .zip(sockets)
            .fold(desired, |y, (target, socket)| {
                let limit = target.limit(socket);
                // A rounded minimum keeps the knee from locking and snapping
                // when the second foot starts to constrain the pelvis.
                y.min(limit) - (0.061 - (limit - y).abs()).max(0.).powi(2) / 0.244
            })
            * active;
        let steps = [0, 1].map(|i| {
            let rest = (1. - 2. * i as f32) * (0.10 + g.stance) * g.phase.sin();
            targets[i].solve(sockets[i], height, active, rest)
        });
        Self {
            shift: shift + Vec3::Y * height,
            twist,
            roll,
            steps,
        }
    }

    pub fn socket(side: f32, twist: f32, roll: f32) -> Vec3 {
        let (sin, cos) = twist.sin_cos();
        Vec3::new(cos, roll, -sin) * side * Physique::HIP_SPREAD
    }
}

impl Target {
    fn at(g: &Gait, side: f32) -> Self {
        let leg = g.phase + if side < 0. { PI } else { 0. };
        let (sweep, lift) = Joint::tread(leg);
        let moving = Joint::afoot(g);
        let lateral = g.course.x * moving;
        // Shorten the step as the player brakes. During a hard cut the
        // outside boot leaves its recovery arc early to take the load.
        let brake = g.steer.y * moving;
        let reach = Physique::LEG * g.carry_ground.sin() * (1. - 0.46 * brake);
        let step = reach * Joint::TREAD_GAIN;
        let out = (-side * g.steer.x).max(0.) * moving;
        let free = 1. - Actors::ease((brake - 0.18) / 0.69) * out.clamp(0., 1.);
        let spread = 0.031 + 0.089 * g.ready + 0.068 * g.pivot + 0.096 * out + 0.035 * brake;
        let wide = step
            * (1. - 0.39 * (-g.course.y).max(0.))
            * (Joint::SHUFFLE_STANCE * lateral.abs() * side + lateral * sweep);
        let across = side * (Physique::HIP_SPREAD + spread) + Joint::reachable(wide);
        let (height, pitch) = Self::recovery(g, leg);
        let swing = leg.cos().max(0.).powi(2);
        // Trace a crescent with the free boot while the other foot bears
        // the turn. Its toes point into the exit before the heel comes down.
        let swivel = side * g.swivel * leg.sin();
        let around = 0.112 * g.pivot * swing;
        let yaw = side * g.toes
            + Joint::TOE_OUT * lateral
            + (0.48 * g.swivel + 0.32 * g.steer.x) * (0.5 + 0.5 * leg.sin());
        let foot = Quat::from_rotation_y(yaw) * Quat::from_rotation_x(pitch * free);
        let stride = reach * Joint::stride_gain(g) * Joint::striding(g, leg);
        let sole = Vec3::new(
            across + side * (around + 0.045 * lateral.abs() * lift),
            0.007 + (height + 0.102 * lateral.abs() * lift * lift) * free + around,
            stride * g.course.y
                + 0.035
                + 0.115 * swivel
                + side * 0.108 * g.signature * g.ready
                + 0.040 * side * lateral
                - 0.042 * g.driving() * moving,
        );
        Self {
            ankle: sole + foot * (Vec3::Y * Physique::SOLE),
            foot,
        }
    }

    fn recovery(g: &Gait, leg: f32) -> (f32, f32) {
        let fall = Joint::footfall(g);
        let t = ((leg - fall.leaving).rem_euclid(TAU) / (TAU - fall.contact())).min(1.);
        let running = Joint::run_shaped(g);
        let forward = g.course.y.max(0.);
        let sprint = Actors::ease((g.run - 0.38) / 0.68);
        // Heel folds back early, then the knee comes through. The boot
        // lowers on the way forward, before the sole starts pawing back.
        let arc = (PI * (t + 0.15 * (PI * t).sin())).sin().powi(2);
        let gather = 0.130 + forward * (0.097 + 0.153 * sprint);
        let walk = ((leg.cos() + 0.78) / 1.78).max(0.).powi(2);
        // The heel must clear before it leaves the straight stance path.
        // Leave the last part of the swing for reaching and pawing back.
        let reach =
            (1. - arc).powi(3) * 0.091 * Actors::ease(t / 0.18) * Actors::ease((1. - t) / 0.20);
        let lift = 0.118 * walk + (gather * arc + reach - 0.118 * walk) * running;
        let pitch = (1.11 + 0.22 * sprint) * arc * (1. - Actors::ease((t - 0.37) / 0.38))
            - 0.19 * (PI * Actors::ease((t - 0.51) / 0.49)).sin();
        let roll = walk * (0.25 - 0.45 * leg.sin());
        let height = lift
            * Actors::ease(g.carry_ground / 0.22)
            * g.course.y.abs()
            * (1. + Joint::KNEE_JITTER * g.jitter.y);
        (height, (roll + (pitch - roll) * running) * forward)
    }

    fn limit(&mut self, socket: Vec3) -> f32 {
        let length = Physique::THIGH + Physique::ANKLE.length() - 0.012;
        let line = self.ankle - socket;
        let flat = line.with_y(0.);
        // If a diagonal step would force the pelvis below a deep lunge,
        // shorten its ground projection while keeping the sole height.
        let vertical = (-line.y - 0.18).max(0.);
        let reach = (length * length - vertical * vertical).max(0.).sqrt();
        let distance = flat.length();
        let span = distance.min(reach) - (0.06 - (distance - reach).abs()).max(0.).powi(2) / 0.24;
        if span < distance {
            self.ankle += flat * (span / distance - 1.);
        }
        line.y + (length * length - span * span).max(0.).sqrt()
    }

    fn solve(&self, socket: Vec3, height: f32, weight: f32, rest: f32) -> Step {
        // Blend the boot path before solving. Mixing hip and knee angles
        // afterwards cuts through the turf halfway into a low ready stance.
        if weight <= 0. {
            return Step {
                hip: rest,
                splay: 0.,
                knee: 0.07,
                ankle: Quat::IDENTITY,
            };
        }
        let mut line = self.ankle - socket;
        let mut foot = self.foot;
        if weight < 1. {
            let resting = Quat::from_rotation_x(rest + 0.07);
            let leg = Quat::from_rotation_x(rest) * (Vec3::NEG_Y * Physique::THIGH)
                + resting * Physique::ANKLE;
            line = leg.lerp(line, weight);
            foot = resting.slerp(foot, weight);
        }
        line.y -= height;
        let thigh = Physique::THIGH;
        let shin = Physique::ANKLE.length();
        let distance = line.length().max(0.1);
        let cosine = (distance * distance - thigh * thigh - shin * shin) / (2. * thigh * shin);
        let fold = cosine.clamp(-0.88, 1.).acos();
        let knee = fold + Physique::ANKLE.z.atan2(-Physique::ANKLE.y);
        let splay = line.x.atan2(-line.y);
        let aim = (-line.z).atan2(line.x.hypot(line.y));
        let hip = aim - (shin * fold.sin()).atan2(thigh + shin * fold.cos());
        let ankle = Quat::from_rotation_x(-hip - knee) * Quat::from_rotation_z(-splay) * foot;
        Step {
            hip,
            splay,
            knee,
            ankle,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::Posture;
    use super::*;
    use glam::Vec2;

    #[test]
    fn braking_into_a_cut_keeps_the_outside_boot_under_a_reachable_hip() {
        for side in [-1., 1.] {
            for across in [-0.5_f32, -0.35, 0., 0.35, 0.5] {
                let course = Vec2::new(across, (1. - across * across).sqrt());
                for phase in 0..96 {
                    let gait = Gait {
                        phase: phase as f32 * TAU / 96.,
                        run: 0.85,
                        course,
                        carry_ground: Actors::stride_of(7, 5.1, course).1,
                        steer: Vec2::new(side, 0.98),
                        turn: side,
                        drive: -0.8,
                        ..Gait::resting()
                    };
                    let posture = Posture::of(&gait);
                    let legs = Physique::legs(&gait, &posture);
                    let outside = legs[usize::from(side < 0.)];
                    assert!(posture.rise > -0.25, "drop {} at {phase}", -posture.rise);
                    assert!(outside.sole.y.abs() < 0.025, "missed plant at {phase}");
                    assert!(side * outside.sole.x < 0.);
                    assert!(legs[0].sole.distance(legs[1].sole) < 1.15);
                }
            }
        }
    }
}
