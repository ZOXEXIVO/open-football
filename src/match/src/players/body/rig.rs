use super::garment::Garment;
use super::{BodyParts, Gait, Joint, Limb, Physique, Posture};
use glam::{Mat4, Quat, Vec3};
use std::array::from_fn;

/// Indices are local to this player. Every parent precedes its children.
pub struct Rig {
    pub bones: Vec<Bone>,
    keeper: bool,
    pub revision: u64,
    previous: Option<(Mat4, Gait)>,
    pub shirt: [usize; 3],
    binds: [[Mat4; 3]; 2],
    pub shorts: [usize; 3],
}

pub struct Bone {
    joint: Joint,
    pub parent: Option<usize>,
    pub scale: Vec3,
    pub rotation: Quat,
    pub translation: Vec3,
    pub world: Mat4,
}

impl Bone {
    pub fn limb(&self) -> Limb {
        self.joint.limb
    }
    pub fn side(&self) -> f32 {
        self.joint.side
    }
}

impl Rig {
    pub fn new(keeper: bool) -> Self {
        let mut rig = Self {
            keeper,
            revision: 0,
            previous: None,
            bones: Vec::with_capacity(if keeper { 35 } else { 15 }),
            shirt: [0; 3],
            binds: [Garment::binds(), Garment::shorts_binds()],
            shorts: [0; 3],
        };
        let hips = Vec3::Y * Physique::HIP;
        rig.shorts[0] = rig.add(None, Limb::Pelvis, 0., hips);
        let chest = rig.add(None, Limb::Torso, 0., hips);
        rig.shirt[0] = chest;
        rig.add(Some(chest), Limb::Head, 0., Vec3::Y * Physique::TORSO);
        for (i, side) in [-1., 1.].into_iter().enumerate() {
            let at = Vec3::new(side * Physique::SHOULDER_SPREAD, Physique::SHOULDER, 0.);
            let shoulder = rig.add(Some(chest), Limb::Shoulder, side, at);
            rig.shirt[i + 1] = shoulder;
            let elbow = rig.add(
                Some(shoulder),
                Limb::Elbow,
                side,
                Vec3::new(0., -Physique::UPPER_ARM, 0.),
            );
            let wrist = rig.add(
                Some(elbow),
                Limb::Wrist,
                side,
                Vec3::new(0., -Physique::FOREARM - Physique::WRIST_DROP, 0.),
            );
            if keeper {
                rig.fingers(wrist, side);
            }
        }
        for (i, side) in [-1., 1.].into_iter().enumerate() {
            let at = Vec3::new(side * Physique::HIP_SPREAD, Physique::HIP, 0.);
            let hip = rig.add(None, Limb::Hip, side, at);
            rig.shorts[i + 1] = hip;
            let knee = rig.add(
                Some(hip),
                Limb::Knee,
                side,
                Vec3::new(0., -Physique::THIGH, 0.),
            );
            rig.add(Some(knee), Limb::Ankle, side, Physique::ANKLE);
        }
        rig
    }

    fn fingers(&mut self, wrist: usize, side: f32) {
        for (limb, offset) in BodyParts::digits(side) {
            let base = self.add(Some(wrist), limb, side, offset.translation);
            self.bones[base].scale = offset.scale;
            let (tip, at) = match limb {
                Limb::Finger(index) => (Limb::Knuckle(index), BodyParts::KNUCKLE_JOINT),
                Limb::Thumb => (Limb::ThumbTip, BodyParts::THUMB_JOINT),
                _ => unreachable!("digit bases are fingers and thumbs"),
            };
            self.add(Some(base), tip, side, at);
        }
    }

    fn add(&mut self, parent: Option<usize>, limb: Limb, side: f32, origin: Vec3) -> usize {
        let index = self.bones.len();
        self.bones.push(Bone {
            joint: Joint::new(limb, side, origin),
            parent,
            scale: Vec3::ONE,
            translation: origin,
            rotation: Quat::IDENTITY,
            world: Mat4::IDENTITY,
        });
        index
    }

    pub fn keeper(&self) -> bool {
        self.keeper
    }

    /// Midpoint of the eye sockets and the direction the face points in world space.
    pub(crate) fn gaze(&self) -> Option<(Vec3, Vec3)> {
        self.previous.as_ref()?;
        let head = self
            .bones
            .iter()
            .find(|bone| bone.limb() == Limb::Head)?
            .world;
        let eye = head.transform_point3(Vec3::new(0., BodyParts::EYES, 0.085));
        let forward = head.z_axis.truncate().try_normalize()?;
        eye.is_finite().then_some((eye, forward))
    }

    /// One palette per garment. Each matrix maps from the shared rest mesh
    /// into this player's world space, including build and height.
    pub fn garments(&self) -> [[[f32; 16]; 3]; 2] {
        let slots = [self.shirt, self.shorts];
        from_fn(|i| from_fn(|j| (self.bones[slots[i][j]].world * self.binds[i][j]).to_cols_array()))
    }

    pub fn place(&mut self, root: Mat4, gait: &Gait) -> usize {
        self.pose(root, gait, &Posture::of(gait))
    }

    pub(crate) fn pose(&mut self, root: Mat4, gait: &Gait, posture: &Posture) -> usize {
        if self
            .previous
            .as_ref()
            .is_some_and(|(at, prior)| *at == root && prior == gait)
        {
            return 0;
        }
        self.previous = Some((root, *gait));
        let mut changed = 0;
        for i in 0..self.bones.len() {
            let (previous, current) = self.bones.split_at_mut(i);
            let bone = &mut current[0];
            let parent = bone.parent.map_or(root, |index| previous[index].world);
            let rotation = bone.joint.pose_in(gait, posture);
            let translation = bone.joint.place_in(posture, rotation);
            let world =
                parent * Mat4::from_scale_rotation_translation(bone.scale, rotation, translation);
            if world != bone.world || rotation != bone.rotation || translation != bone.translation {
                bone.world = world;
                bone.rotation = rotation;
                bone.translation = translation;
                changed += 1;
            }
        }
        if changed != 0 {
            self.revision = self.revision.wrapping_add(1);
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::players::body::Carriage;

    #[test]
    fn gaze_uses_the_current_head_through_a_retreat_and_a_diving_save() {
        let mut rig = Rig::new(false);
        assert!(rig.gaze().is_none());
        let mut gait = Gait::resting();
        let mut root = Mat4::from_scale(Vec3::new(0.9, 1.08, 0.9));
        rig.place(root, &gait);
        let (standing, ahead) = rig.gaze().unwrap();
        gait.look = 0.7;
        root.w_axis.z -= 2.;
        rig.place(root, &gait);
        let (retreat, turned) = rig.gaze().unwrap();
        assert!(retreat.z < standing.z - 1.9);
        assert!(turned.z > 0. && turned.dot(ahead) < 0.95);

        rig = Rig::new(true);
        assert!(rig.gaze().is_none());
        gait.keeper = 1.;
        gait.set = 1.;
        rig.place(root, &gait);
        let (crouch, _) = rig.gaze().unwrap();
        assert!(crouch.y < standing.y);
        gait.dive = 1.;
        for scale in [0.93, 1.05] {
            let dive =
                Mat4::from_scale(Vec3::splat(scale)) * Carriage::placed(0.2, 1.3, 0.1).to_matrix();
            rig.place(dive, &gait);
            let head = dive * Physique::head(&gait, &Posture::of(&gait)).to_matrix();
            let (eye, forward) = rig.gaze().unwrap();
            assert!(eye.y < crouch.y);
            assert!(eye.distance(head.transform_point3(Vec3::new(0., 0.13, 0.085))) < 1e-5);
            assert!(forward.dot(head.transform_vector3(Vec3::Z).normalize()) > 0.99999);
        }
        rig.place(Mat4::from_translation(Vec3::NAN), &gait);
        assert!(rig.gaze().is_none());
    }
}
