use super::{Joint, Limb};
use glam::Quat;

/// The recorded support stays under the load. The other knee folds in
/// behind it, with the boot turned back out so the legs don't cross.
#[derive(Clone, Copy, PartialEq, Default)]
pub(crate) struct Block {
    pub support: f32,
    pub low: f32,
    pub weight: f32,
    pub recoil: f32,
}

impl Block {
    // The trailing boot turns out behind a low block. Only the support
    // foot stays pinned through the drop.
    pub(crate) fn plant(self, side: f32) -> f32 {
        if side * self.support < 0. {
            1. - self.low * self.weight
        } else {
            1.
        }
    }

    pub(super) fn rise(self, free: f32) -> f32 {
        free + (-0.045 - 0.20 * self.low - free) * self.weight
    }

    pub(super) fn pose(self, joint: &Joint, free: Quat) -> Quat {
        if self.weight == 0. {
            return free;
        }
        let side = joint.side;
        let low = self.low;
        let trail = f32::from(self.support * side < 0.) * low;
        let brace = match joint.limb {
            Limb::Hip => {
                Quat::from_rotation_z(side * (0.17 + 0.10 * low - 0.45 * trail))
                    * Quat::from_rotation_x(-0.31 - 0.44 * low + 0.52 * trail)
            }
            Limb::Knee => {
                Quat::from_rotation_x(0.58 + 0.92 * low + 0.05 * trail)
                    * Quat::from_rotation_z(side * 0.61 * trail)
            }
            Limb::Ankle => Quat::from_rotation_x(-0.27 - 0.48 * low + 0.53 * trail),
            Limb::Torso => {
                Quat::from_rotation_x(0.08 + 0.35 * low - 0.19 * self.recoil)
                    * Quat::from_rotation_z(-self.support * low * 0.11)
            }
            Limb::Shoulder => {
                Quat::from_rotation_z(side * (0.19 + 0.94 * low))
                    * Quat::from_rotation_x(-0.21 + 0.17 * low)
            }
            Limb::Elbow => Quat::from_rotation_x(-1.04 + 0.76 * low),
            Limb::Wrist => Quat::from_rotation_y(side * 0.44),
            _ => return free,
        };
        free.slerp(brace, self.weight)
    }
}
