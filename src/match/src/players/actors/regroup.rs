//! A short reaction while the player is stopped, then a turn into the walk back.
use super::{Actors, Aftermath, Complexion, Field, Gait, Motion, PlayerActor};
use glam::Vec3;
use std::f32::consts::TAU;

impl PlayerActor {
    /// Look ahead one walking step. The pivot needs to start while the feet
    /// are still planted, especially on older recordings with a 0.875 m/s walk.
    pub(super) fn next_return_step(&self, motion: &Motion<'_>, position: Vec3) -> Option<Vec3> {
        if self.despair <= Aftermath::NOTHING
            || self.at_attention.is_some()
            || self.goal_since? < 0.5
        {
            return None;
        }
        let track = motion.track?;
        let then = (motion.now + 760.)
            .min(motion.bounds.1)
            .min(track.span()?.1);
        if then <= motion.now || track.placed_between(motion.now, then) {
            return None;
        }
        let [x, y, z] = track.position_read(then)?;
        Some((Field::to_world(x, y, z) - position).with_y(0.))
    }

    pub(super) fn return_bearing(&self) -> Vec3 {
        // Finish the save attempt or chase on the existing heading. At the
        // net the retriever also finishes his approach before turning out.
        if self.goal_since.is_some_and(|t| t < 0.5) {
            return Vec3::ZERO;
        }
        if self.tread > Actors::STEPPING * 0.5 {
            return self.travel;
        }
        if self.return_step.length_squared() > 0.09 * 0.09 {
            return self.return_step;
        }
        Vec3::ZERO
    }

    /// The match-wide goal window suppresses live-play cues for both sides.
    /// Each player's body language has its own, much shorter duration.
    pub(super) fn react_to_concession(&self, gait: &mut Gait, afoot: f32) {
        if self.despair <= Aftermath::NOTHING {
            return;
        }
        // A resting gesture may still be easing out when the goal goes in.
        // Clear it before the player pivots, including the hands-on-knees pose.
        let idle = 1. - Actors::ease(self.despair / 0.55);
        gait.doubled_over *= idle;
        gait.hands_on_hips *= idle;
        gait.pointing *= idle;
        gait.urging *= idle;
        let free = (1. - self.carry) * (1. - self.dive);
        if self.is_goalkeeper {
            // A dive can still be carrying him along the ground as he gets
            // up. Let the save animation control when his shoulders release.
            gait.despair = self.despair
                * free
                * (1. - gait.grounded)
                * (1. - gait.run)
                * (0.15 + 0.15 * self.keeper_gesture());
            return;
        }
        let Some(since) = self.goal_since else { return };
        let moving = Actors::ease(self.speed.max(self.tread) / Actors::STEPPING);
        let leaving = Actors::ease((self.return_step.length() - 0.02) / 0.32);
        let standing = afoot * free * (1. - moving.max(leaving));
        let delay = 0.32 + 0.14 * Complexion::carriage(self.id);
        let elapsed = since - delay;
        let release = 1.25 + 0.35 * Complexion::stance(self.id);
        let weight = Actors::ease(elapsed / 0.52)
            * (1. - Actors::ease((elapsed - release) / 0.72))
            * standing;
        gait.despair = weight;
        match Complexion::reaction(self.id) {
            0..14 => gait.hands_to_head = weight,
            14..45 => gait.hands_on_hips = gait.hands_on_hips.max(weight),
            45..72 => gait.look += 0.24 * weight * (elapsed * TAU / 0.86).sin(),
            _ => {} // Let the arms drop and lower the chin.
        }
    }
}
