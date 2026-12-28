//! Boot paths relative to the hips. Ball speed determines how far the boot
//! travels. Even a short pass needs the full leg to meet the ball on time.
use super::{Actors, Gait, Joint, Physique, Posture, Step, Stride};
use glam::{Quat, Vec3};

struct Touch {
    sole: Vec3,
    foot: Quat,
    weight: f32,
}

impl Touch {
    fn strike(gait: &Gait) -> Self {
        // The upper body scales its effort as the action fades in. Keep
        // the intended boot path fixed and fade the leg onto that path.
        let power = gait.power / gait.touch_blend.max(1e-3);
        let side = gait.foot;
        let t = gait.swing;
        let drive = Actors::ease((power - 0.35) / 0.65);
        // Keep the boot moving through contact. The follow-through takes
        // twice as long as the wind-up, so double its phase here.
        let through = Actors::ease((t + t.max(0.) + 0.72) / 0.90);
        let back = Actors::ease(-t / 0.55);
        let follow = Actors::ease(t / 0.48);
        let forward = 0.25 + 0.44 * power;
        let behind = -0.07 - 0.61 * power;
        let sole = Vec3::new(
            side * (0.105 + 0.045 * back - 0.14 * follow * drive),
            0.043 + 0.063 * drive + power * (0.45 * back + 0.46 * follow),
            behind + (forward - behind) * through,
        );
        // Present the instep on a pass, lock the ankle with the toes down
        // for a drive, and cross the body as the leg follows through.
        let open = 0.76 * (1. - drive) * (1. - back) - 0.20 * drive * follow;
        let pitch = 0.05 + 0.41 * drive + 0.73 * back - 0.54 * follow;
        let foot = Quat::from_rotation_y(side * open) * Quat::from_rotation_x(pitch);
        let weight = Actors::ease(gait.touch_blend)
            * Actors::ease((1. + t) / (0.34 + 0.24 * Joint::afoot(gait)))
            * Actors::ease((1. - t) / 0.38);
        Self { sole, foot, weight }
    }

    fn receive(gait: &Gait) -> Self {
        let t = gait.swing;
        // Reach early enough to soften the knee in the direction of the
        // incoming ball, then let the next stride pick the foot up.
        let extend = Actors::ease((t + 0.88) / 0.84);
        let give = Actors::ease(t / 0.53);
        let at = gait.trap_at * (1. - (0.24 + 0.24 * gait.trap) * give);
        let rest = Vec3::new(gait.foot * Physique::HIP_SPREAD, 0.025, 0.035);
        let sole = rest.lerp(Vec3::new(at.x, 0.045, at.y), extend)
            + Vec3::Y * (0.22 * extend * (1. - extend));
        let open = gait.foot * extend * (0.82 - 0.32 * give);
        let foot = Quat::from_rotation_y(open) * Quat::from_rotation_x(-0.15 * extend);
        let weight = Actors::ease(gait.touch_blend)
            * Actors::ease((1. + t) / 0.58)
            * Actors::ease((1. - t) / 0.62);
        Self { sole, foot, weight }
    }

    fn blend(self, step: Step, socket: Vec3, drop: f32) -> Step {
        if self.weight == 0. && drop == 0. {
            return step;
        }
        let thigh = Quat::from_rotation_z(step.splay) * Quat::from_rotation_x(step.hip);
        let shin = thigh * Quat::from_rotation_x(step.knee);
        let ankle = thigh * (Vec3::NEG_Y * Physique::THIGH) + shin * Physique::ANKLE;
        let free = shin * step.ankle;
        let foot = free.slerp(self.foot, self.weight);
        let sole =
            (socket + ankle - free * (Vec3::Y * Physique::SOLE)).lerp(self.sole, self.weight);
        let line = sole + foot * (Vec3::Y * Physique::SOLE) - socket;
        Step::reach(line + Vec3::Y * drop, foot)
    }
}

impl Joint {
    /// A short pass needs the hips square just as much as a full drive.
    pub(crate) fn support_load(gait: &Gait) -> f32 {
        let action = gait.power.max(gait.trap);
        if action <= 0. {
            return 0.;
        }
        Actors::ease((0.82 - gait.swing.abs()) / 0.62) * Actors::ease(gait.touch_blend)
    }
}

impl Posture {
    pub(super) fn play_ball(&mut self, gait: &Gait) {
        let touch = if gait.power > 0. {
            Touch::strike(gait)
        } else if gait.trap > 0. {
            Touch::receive(gait)
        } else {
            return;
        };
        // Settle over the supporting foot as the action comes on. Both
        // targets use this same hip height, including during the transfer.
        let support = Joint::support_load(gait);
        let knee = 0.58
            + 0.12 * gait.power
            + 0.08 * gait.trap
            + 0.50 * Joint::afoot(gait).max(0.55 * gait.power)
            - 0.09 * gait.swing.min(0.);
        let (sin, cos) = (0.5 * knee).sin_cos();
        let hip = self.stride.shift.with_y(Physique::HIP + self.rise);
        let planted = (Physique::THIGH - Physique::ANKLE.y) * cos
            + Physique::ANKLE.z * sin
            + Physique::SOLE
            + 0.006;
        let drop = (hip.y - planted) * support;
        self.rise -= drop;
        let socket = |side| hip + Stride::socket(side, self.stride.twist, self.stride.roll);
        let standing = socket(-gait.foot);
        let plant = Touch {
            sole: standing.with_y(0.006) + Vec3::Z * 0.025,
            foot: Quat::IDENTITY,
            weight: support,
        };
        let striking = usize::from(gait.foot > 0.);
        let steps = &mut self.stride.steps;
        let lift = touch.weight * gait.volley;
        steps[striking] = touch.blend(steps[striking], socket(gait.foot), drop);
        steps[striking].hip -= lift;
        steps[1 - striking] = plant.blend(steps[1 - striking], standing, drop);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::players::body::skeleton::running;
    use glam::Vec2;
    use std::f32::consts::TAU;

    #[test]
    fn a_ground_pass_shot_or_reception_meets_the_ball_on_either_stride() {
        for (power, trap) in [(0.35, 0.), (0.65, 0.), (1., 0.), (0., 0.5), (0., 1.)] {
            for foot in [-1., 1.] {
                for run in [0., 0.5, 1.] {
                    for phase in 0..12 {
                        let gait = Gait {
                            power,
                            trap,
                            foot,
                            keeper: 0.,
                            open: -foot * 0.9,
                            trap_at: Vec2::new(0.14 * foot, 0.35),
                            phase: TAU * phase as f32 / 12.,
                            ..running(run)
                        };
                        let posture = Posture::of(&gait);
                        let [_, _, boot] = Physique::leg_joints(&gait, &posture, foot);
                        let toe = boot.transform_point(Vec3::new(0., 0.012, 0.14));
                        assert!((0.05..0.14).contains(&toe.y), "contact height {toe:?}");
                        assert!(toe.z > 0.35 && toe.x * foot > 0.07, "reach {toe:?}");
                        let support = Physique::leg(&gait, &posture, -foot).sole;
                        assert!(support.y.abs() < 0.015, "plant {support:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn the_inside_of_the_boot_cushions_a_pass_and_the_laces_drive_through_a_shot() {
        for foot in [-1., 1.] {
            let boot = |power, trap, swing| {
                let gait = Gait {
                    power,
                    trap,
                    foot,
                    swing,
                    keeper: 0.,
                    trap_at: Vec2::new(0.14 * foot, 0.35),
                    ..running(0.5)
                };
                Physique::leg_joints(&gait, &Posture::of(&gait), foot)[2]
            };
            let receive = boot(0., 0.5, 0.);
            let settle = boot(0., 0.5, 0.38);
            assert!(receive.translation.z - settle.translation.z > 0.08);
            let pass = boot(0.35, 0., 0.);
            for open in [receive, pass] {
                assert!(foot * (open.rotation * Vec3::Z).x > 0.5);
            }
            let shot = boot(1., 0., 0.);
            assert!((shot.rotation * Vec3::Z).y < -0.3);
            let before = boot(1., 0., -0.1);
            let after = boot(1., 0., 0.05);
            assert!(shot.translation.z > before.translation.z + 0.08);
            assert!(after.translation.z > shot.translation.z + 0.04);
        }
    }

    #[test]
    fn both_soles_clear_the_turf_during_transfer_and_recovery() {
        for (power, trap) in [(0.35, 0.), (1., 0.), (0., 1.)] {
            for run in [0., 0.5, 1.] {
                for phase in 0..8 {
                    for frame in -18..=36 {
                        let t = frame as f32 / 120.;
                        let blend = ((t + 0.15) / 0.06).clamp(0., 1.);
                        let gait = Gait {
                            power: power * blend,
                            trap: trap * blend,
                            touch_blend: blend,
                            swing: t / if t < 0. { 0.15 } else { 0.30 },
                            foot: 1.,
                            keeper: 0.,
                            trap_at: Vec2::new(0.35, 0.14),
                            phase: TAU * phase as f32 / 8. + t * 10. * run,
                            ..running(run)
                        };
                        for leg in Physique::legs(&gait, &Posture::of(&gait)) {
                            assert!(leg.sole.y > -0.01, "sole {:?} at {t}s", leg.sole);
                        }
                    }
                }
            }
        }
    }
}
