//! The drawn rig and contact measurements use the same local rotations.
//! Bone lengths are fixed, including the distance from wrist to contact.
use super::{Gait, Joint, Limb, Physique, Posture};
use glam::{Quat, Vec3};

#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Gloves {
    pub centre: Vec3,
    pub radius: f32,
    pub blend: f32,
    pub hand: f32,
    pub closure: f32,
    pub scoop: f32,
    pub length: f32,
    pub deflection: Deflection,
}

/// A single response after impact. The wrist roll around the forearm
/// changes the face of the palm without moving the contact point.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Deflection {
    None,
    Palm(f32),
    Tips(f32),
}

impl Deflection {
    fn follow(self, arm: &mut [Quat; 3], side: f32, reach: f32) {
        match self {
            Self::None => {}
            Self::Palm(yielding) => {
                arm[1] = arm[1].slerp(Quat::from_rotation_x(-1.24), yielding);
                arm[2] *= Quat::from_rotation_y(side * 0.58 * reach);
            }
            Self::Tips(flick) => {
                arm[1] = arm[1].slerp(Quat::IDENTITY, flick * 0.74);
                arm[2] *= Quat::from_rotation_x(0.52 * flick)
                    * Quat::from_rotation_z(side * 0.18 * flick);
            }
        }
    }
}
#[derive(Clone, Copy)]
pub(super) struct ArmPose {
    torso: Quat,
    joints: [[Quat; 3]; 2],
}
impl ArmPose {
    pub(super) fn rotation(&self, j: &Joint) -> Option<Quat> {
        let arm = self.joints[usize::from(j.side > 0.)];
        match j.limb {
            Limb::Torso => Some(self.torso),
            Limb::Shoulder => Some(arm[0]),
            Limb::Elbow => Some(arm[1]),
            Limb::Wrist => Some(arm[2]),
            _ => None,
        }
    }
}

impl Gloves {
    pub(super) fn weight(&self, side: f32) -> f32 {
        if side * self.hand < 0. {
            0.
        } else {
            self.blend
        }
    }

    pub(super) fn solve(&self, gait: &Gait, posture: &Posture) -> ArmPose {
        let chest = Joint::new(Limb::Torso, 0., Vec3::Y * Physique::HIP);
        let base = chest.pose_in(gait, posture);
        let hip = chest.place_in(posture, base);
        let to = self.centre - hip;
        let towards = to.try_normalize().unwrap_or(Vec3::Y);
        // A ball passing under the hips has no reliable horizontal bearing.
        // Bend forward through the pickup and unwind over the gather.
        let stoop = if self.hand == 0. {
            ((-to.y - 0.18) / 0.35).clamp(0., 1.).max(self.scoop)
        } else {
            0.
        };
        let forward = Vec3::new(to.x, 0., to.z.max(0.) + 0.42);
        let facing = to.lerp(forward, stoop);
        let axis = Vec3::Y.cross(facing).try_normalize().unwrap_or(Vec3::X);
        let reach = ((to.length() - 0.52) / 0.55).clamp(0., 1.);
        let limit = 1.15 + 0.77 * stoop;
        let angle = if self.scoop > 0. {
            1.92
        } else {
            towards.y.clamp(-1., 1.).acos().min(limit)
        };
        // For a one-handed stretch, line up that shoulder with the ball.
        // The socket turns about the hips without changing either arm bone.
        let across = Physique::SHOULDER_SPREAD.atan2(Physique::SHOULDER);
        let lean =
            Quat::from_axis_angle(axis, angle) * Quat::from_rotation_z(self.hand * across * reach);
        let torso = base.slerp(lean, reach.max(stoop) * self.blend);
        let local = torso.inverse() * to;
        let joints = [-1., 1.].map(|side| {
            let mut arm = self.arm(local, side);
            for (bone, kind) in arm
                .iter_mut()
                .zip([Limb::Shoulder, Limb::Elbow, Limb::Wrist])
            {
                let original = Joint::new(kind, side, Vec3::ZERO).pose_in(gait, posture);
                *bone = original.slerp(*bone, self.weight(side));
            }
            if self.hand * side > 0. {
                self.deflection.follow(&mut arm, side, self.blend);
            }
            arm
        });
        ArmPose { torso, joints }
    }

    // A fingertip grazes the side of the ball. Intersect the fully extended
    // arm with the sphere, stopping at its visible rim. Beyond reach the
    // closest surface point is still the best the fixed links can do.
    fn grazing(&self, near: Vec3, wide: Vec3, distance: f32, reach: f32) -> Vec3 {
        let r = self.radius;
        let d = distance.max(r);
        let dot = ((d * d + r * r - reach * reach) / (2. * d * r)).clamp(r / d, 1.);
        let tangent = (wide - near * near.dot(wide))
            .try_normalize()
            .unwrap_or_else(|| near.any_orthonormal_vector());
        near * dot + tangent * (1. - dot * dot).sqrt()
    }

    fn arm(&self, ball: Vec3, side: f32) -> [Quat; 3] {
        let origin = Vec3::new(side * Physique::SHOULDER_SPREAD, Physique::SHOULDER, 0.);
        let upper = Physique::UPPER_ARM;
        let lower = Physique::FOREARM + Physique::WRIST_DROP + self.length;
        let mut shoulder = origin;
        let mut joints = [Quat::IDENTITY; 3];
        // Re-evaluate the moving shoulder girdle after the initial solve.
        for _ in 0..3 {
            let at = ball - shoulder;
            let near = (-at).try_normalize().unwrap_or(-Vec3::Z);
            let wide = Vec3::new(0.86 * side, -0.16, -0.48).normalize();
            let stretch = ((at.length() - upper - lower + 0.04) / self.radius).clamp(0., 1.);
            let normal = if self.hand == 0. {
                wide.lerp(near, stretch).normalize_or_zero()
            } else if matches!(self.deflection, Deflection::Tips(_)) && side * self.hand > 0. {
                self.grazing(near, wide, at.length(), upper + lower - 0.004)
            } else {
                near
            };
            let delta = at + normal * self.radius;
            let d = delta
                .length()
                .clamp((lower - upper).abs() + 0.002, upper + lower - 0.0001);
            let axis = delta.try_normalize().unwrap_or(Vec3::Z);
            let along = (upper * upper - lower * lower + d * d) / (2. * d);
            let bend = (upper * upper - along * along).max(0.).sqrt();
            let pole = Vec3::new(side * 0.68, -0.85, -0.55);
            let elbow = axis * along + (pole - axis * pole.dot(axis)).normalize_or_zero() * bend;
            let forearm = axis * d - elbow;
            let first = Quat::from_rotation_arc(Vec3::NEG_Y, elbow.normalize_or_zero());
            let next =
                Quat::from_rotation_arc(Vec3::NEG_Y, first.inverse() * forearm.normalize_or_zero());
            joints = [first, next, Quat::from_rotation_y(side * 0.32)];
            shoulder = origin + Joint::girdle(first);
        }
        joints
    }
}
