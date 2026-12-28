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

    pub(crate) fn ball(self, phase: f32, duel: Duel, run: f32) -> Vec3 {
        // One push per cycle. Most of the speed difference is just after
        // contact, with a longer, slower return to the next touch.
        let roll = |leg: f32| {
            let at = (leg - Self::CONTACT).rem_euclid(TAU) / TAU;
            Actors::ease(at / 0.35) * Actors::ease((1. - at) / 0.65)
        };
        let right = 0.5 + 0.5 * self.foot;
        let pushed = roll(phase) * right + roll(phase + PI) * (1. - right);
        let ahead = 0.33 * run * (1. - 0.63 * duel.shield) * pushed;
        Vec3::new(
            self.foot * (0.139 + 0.054 * duel.shield) - 0.102 * duel.crowd.x,
            0.,
            self.reach + 0.166 + Actors::BALL_RADIUS + ahead - 0.08 * duel.crowd.y,
        )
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
