//! Close marking, shielding and standing or sliding challenges.
use super::{Joint, Limb};
use glam::{Quat, Vec2, Vec3};

#[derive(Clone, Copy, Default, PartialEq)]
pub(crate) struct Duel {
    /// Rival on the player's left (-1) or right (+1), in the chest frame.
    pub side: f32,
    pub jockey: f32,
    pub shield: f32,
    /// Intrusion into the player's stance, in the frame of the open hips.
    pub crowd: Vec2,
    pub foot: f32,
    pub extend: f32,
    pub load: f32,
    pub slide: f32,
}

impl Duel {
    pub(super) fn shift(self) -> Vec3 {
        Vec3::new(
            -0.145 * self.crowd.x - 0.045 * self.foot * self.load,
            0.,
            -0.105 * self.crowd.y + 0.085 * self.extend,
        )
    }

    pub(super) fn pose(self, joint: &Joint, free: Quat) -> Quat {
        let close = self.crowd.length_squared();
        let guard = self
            .jockey
            .max(self.shield)
            .max(self.load)
            .max(close)
            .max(self.slide);
        if guard < 1e-4 {
            return free;
        }
        let side = joint.side;
        let outside = (-side * self.foot).max(0.);
        let near = (side * self.side).max(0.);
        // Show the near shoulder while keeping the head facing the play.
        // Pull the elbow back if there is no space to extend the forearm.
        let twist = self.side * (0.32 * self.shield - 0.18 * self.jockey + 0.25 * close)
            - 0.27 * self.foot * self.extend;
        let bank = 0.14 * self.side * close + self.foot * (0.21 * self.load + 0.31 * self.slide);
        let pitch = 0.13 * self.jockey + 0.075 * self.shield + 0.21 * self.load - 0.94 * self.slide;
        match joint.limb {
            Limb::Torso => {
                free * Quat::from_rotation_y(twist)
                    * Quat::from_rotation_x(pitch)
                    * Quat::from_rotation_z(bank)
            }
            Limb::Head => {
                Quat::from_rotation_z(-0.75 * bank)
                    * Quat::from_rotation_x(-0.75 * pitch)
                    * Quat::from_rotation_y(-0.77 * twist)
                    * free
            }
            Limb::Shoulder => {
                let spread = 0.51 + near * self.shield * 0.74 + outside * self.load * 0.69
                    - near * close * 0.64;
                let sweep = -0.33
                    + near * self.shield * 0.44
                    + 0.46 * close * near
                    + (0.86 * outside - 0.48) * self.extend;
                let arm =
                    Quat::from_rotation_z(side * spread.max(0.20)) * Quat::from_rotation_x(sweep);
                // Brace on the trailing side and keep the other arm clear.
                let brace = Quat::from_rotation_z(side * (1.32 - 0.87 * outside))
                    * Quat::from_rotation_x(0.52 * outside);
                free.slerp(arm, (guard * (0.51 + 0.38 * near)).max(self.load))
                    .slerp(brace, self.slide)
            }
            Limb::Elbow => {
                let flex = 0.69 + near * close * 0.63 - 0.38 * self.extend;
                free.slerp(Quat::from_rotation_x(-flex), 0.82 * guard)
            }
            Limb::Wrist => free * Quat::from_rotation_y(side * 0.47 * near * self.shield),
            _ => free,
        }
    }
}
