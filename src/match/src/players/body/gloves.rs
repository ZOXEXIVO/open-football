//! The drawn rig and contact measurements use the same local rotations.
//! Bone lengths are fixed, including the distance from wrist to contact.
use super::{Gait, Joint, Limb, Physique, Posture};
use glam::{Quat, Vec3};
use std::f32::consts::FRAC_PI_2;

#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Gloves {
    pub centre: Vec3,
    pub radius: f32,
    pub blend: f32,
    pub hand: f32,
    pub closure: f32,
    pub scoop: f32,
    /// Progress of a free hand through the ball after a touch or release.
    pub follow: f32,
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
                // A close tip starts with a folded elbow. Keep the flick
                // in the wrist instead of straightening the arm in one go.
                let bend = arm[1].angle_between(Quat::IDENTITY);
                arm[1] = arm[1].slerp(Quat::IDENTITY, flick * 0.74 / bend.max(1.));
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
    /// The chest pocket travels with the trunk through the roll and get-up.
    /// Measure it before the reach so the arms cannot steer their own target.
    pub(crate) fn pocket(gait: &Gait) -> Vec3 {
        let posture = Posture::of(gait);
        let chest = Joint::new(Limb::Torso, 0., Vec3::Y * Physique::HIP);
        let turn = chest.pose_in(gait, &posture);
        chest.place_in(&posture, turn) + turn * Vec3::new(0., 0.35, 0.375)
    }

    pub(super) fn weight(&self, side: f32) -> f32 {
        self.blend * (1. + (side * self.hand).min(0.))
    }

    pub(super) fn solve(&self, gait: &Gait, posture: &Posture) -> ArmPose {
        let chest = Joint::new(Limb::Torso, 0., Vec3::Y * Physique::HIP);
        let base = chest.pose_in(gait, posture);
        let hip = chest.place_in(posture, base);
        let to = self.centre - hip;
        let towards = to.try_normalize().unwrap_or(Vec3::Y);
        // A ball passing under the hips has no reliable horizontal bearing.
        // Bend forward through the pickup and unwind over the gather.
        let stoop = if self.scoop > 0. {
            self.scoop
        } else {
            ((-to.y - 0.18) / 0.35).clamp(0., 1.)
        };
        let forward = Vec3::new(to.x, 0., to.z.max(0.) + 0.42);
        let facing = to.lerp(forward, stoop);
        let axis = Vec3::Y.cross(facing).try_normalize().unwrap_or(Vec3::X);
        let reach = ((to.length() - 0.52) / 0.55).clamp(0., 1.);
        let limit = 1.15 + 0.77 * stoop;
        let bearing = towards.y.clamp(-1., 1.).acos();
        let angle = if self.hand == 0. {
            // Keep a two-handed catch in front of the face as the elbows
            // fold. Give up this clearance only at full stretch.
            let space = 0.34 * ((1.32 - to.length()) / 0.2).clamp(0., 1.);
            let clearance = (space / to.length().max(0.34)).asin();
            (bearing - clearance).clamp(0., limit)
        } else {
            bearing.min(limit)
        };
        // For a one-handed stretch, line up that shoulder with the ball.
        // The socket turns about the hips without changing either arm bone.
        let across = Physique::SHOULDER_SPREAD.atan2(Physique::SHOULDER);
        let lean =
            Quat::from_axis_angle(axis, angle) * Quat::from_rotation_z(self.hand * across * reach);
        let mut torso = base.slerp(lean, reach.max(stoop) * self.blend);
        if gait.throwing > 0. {
            // Releases are recorded on the player's centre line. Make
            // room beside the throwing shoulder as the weight transfers.
            let coil =
                Quat::from_rotation_z(self.hand.signum() * 0.57) * Quat::from_rotation_x(-0.49);
            let weight = self.hand.abs() * self.blend * (gait.throwing * 2.).min(1.);
            torso = torso.slerp(coil, weight);
        }
        let mut local = torso.inverse() * to;
        // The chest can roll over the point of impact. Once the ball is
        // away, finish the stroke in front of the chest.
        local.z += (0.34 - local.z).max(0.) * self.follow;
        let joints = [-1., 1.].map(|side| {
            // Tuck the lower elbow underneath the reach. Flaring it out
            // against the grass would lever the keeper back into the air.
            let down = (side * gait.lead).max(0.) * gait.dive * (1. - gait.jump);
            let flare = 0.54 + 0.38 * self.scoop - 1.05 * down;
            let mut arm = self.arm(local, side, flare);
            for (bone, kind) in arm
                .iter_mut()
                .zip([Limb::Shoulder, Limb::Elbow, Limb::Wrist])
            {
                let original = Joint::new(kind, side, Vec3::ZERO).pose_in(gait, posture);
                *bone = if kind == Limb::Shoulder {
                    Joint::lifted(original, *bone, self.weight(side))
                } else {
                    original.slerp(*bone, self.weight(side))
                };
            }
            if self.hand * side > 0. {
                self.deflection.follow(&mut arm, side, self.blend);
            } else if self.hand * side < 0. {
                self.balance(&mut arm, gait, side);
            }
            arm
        });
        ArmPose { torso, joints }
    }

    // The opposite arm counterbalances a single-handed save. A punch
    // pulls the elbow down, a tip keeps it high, a palm braces out wide.
    fn balance(&self, arm: &mut [Quat; 3], gait: &Gait, side: f32) {
        let (spread, lift, fold) = match self.deflection {
            Deflection::Palm(_) => (1.12, -0.75, -0.68),
            Deflection::Tips(_) => (0.62, -1.42, -0.85),
            Deflection::None if gait.punch > 0. => (0.68, -0.46, -1.35),
            _ => return,
        };
        let weight = self.blend * (1. - gait.grounded);
        let shoulder = Quat::from_rotation_z(side * spread) * Quat::from_rotation_x(lift);
        arm[0] = Joint::lifted(arm[0], shoulder, weight);
        arm[1] = arm[1].slerp(Quat::from_rotation_x(fold), weight);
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

    fn arm(&self, ball: Vec3, side: f32, flare: f32) -> [Quat; 3] {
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
            let normal = if matches!(self.deflection, Deflection::Tips(_)) && side * self.hand > 0.
            {
                self.grazing(near, wide, at.length(), upper + lower - 0.004)
            } else {
                // Keep two palms apart at full reach and roll around the
                // side of a close ball as the supporting hand lets go.
                let single =
                    self.hand.abs() * ((at.length() - self.radius - 0.12) / 0.16).clamp(0., 1.);
                wide.lerp(near, single + (1. - single) * 0.62 * stretch)
                    .normalize_or_zero()
            };
            let delta = at + normal * self.radius;
            let d = delta
                .length()
                .clamp((lower - upper).abs() + 0.002, upper + lower - 0.0001);
            let axis = delta.try_normalize().unwrap_or(Vec3::Z);
            let along = (upper * upper - lower * lower + d * d) / (2. * d);
            // Swing from in front of the chest. Swinging from a hanging arm
            // has a singularity straight overhead and flips the elbow as a
            // high ball passes the shoulder. Keep flexion on the hinge.
            let bend = (along / upper).clamp(-1., 1.).acos();
            let fold = bend + ((d - along) / lower).clamp(-1., 1.).acos();
            let first = Quat::from_rotation_arc(Vec3::Z, axis)
                * Quat::from_rotation_z(side * flare)
                * Quat::from_rotation_x(bend - FRAC_PI_2);
            let next = Quat::from_rotation_x(-fold);
            joints = [first, next, Quat::from_rotation_y(side * 0.32)];
            shoulder = origin + Joint::girdle(first);
        }
        joints
    }
}
