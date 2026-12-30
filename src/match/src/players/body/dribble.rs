//! A push with the laces, a roll ahead of the stride and a catch-up.
//! The ball and the boot share a contact in the frame of the open hips.
use super::{Actors, Duel, Gait};
use glam::{Quat, Vec3};
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, Default, PartialEq)]
pub(crate) struct Dribble {
    foot: f32,
    reach: f32,
}

impl Dribble {
    const CONTACT: f32 = 1.49;

    pub(crate) fn new(preferred: f32, duel: Duel, run: f32) -> Self {
        // Keep the ball on the unmarked side. Let the signed preference
        // travel through zero when the defender crosses behind the carrier.
        let away = (-duel.side / 0.52).clamp(-1., 1.);
        let protect = duel.shield * Actors::ease(duel.side.abs() / 0.5);
        let foot = preferred + (away - preferred) * protect;
        let reach = 0.035 + 0.132 * Actors::ease(run / 0.30) + 0.18 * run;
        Self { foot, reach }
    }

    /// Which boot meets the ball and where in the stride contact occurs.
    pub(crate) fn contact(self) -> (f32, f32) {
        if self.foot < 0. {
            (-1., Self::CONTACT + PI)
        } else {
            (1., Self::CONTACT)
        }
    }

    pub(super) fn touch(self, g: &Gait, side: f32, leg: f32, sole: &mut Vec3, foot: &mut Quat) {
        let control = (self.foot * side).max(0.)
            * g.carrying
            * Actors::ease((g.run - 0.08) / 0.2)
            * Actors::ease(g.course.y)
            * (1. - g.duel.load);
        if control <= 0. {
            return;
        }
        let offset = (leg - Self::CONTACT + PI).rem_euclid(TAU) - PI;
        let weight =
            control * Actors::ease((offset + 1.18) / 1.18) * Actors::ease((0.93 - offset) / 0.93);
        // Keep some forward travel through contact. The ankle firms up,
        // then the sole comes flat for support without a second kick.
        let target = Vec3::new(side * 0.132, 0.074, self.reach + 0.055 * offset);
        *sole = sole.lerp(target, weight);
        *foot = foot.slerp(
            Quat::from_rotation_y(side * 0.055) * Quat::from_rotation_x(0.113),
            weight,
        );
    }
}
