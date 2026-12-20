//! Following one player: the click that picks him out of the crowd, the shot
//! that tightens onto him, and the ring on the grass that says which of the
//! twenty-two the camera is on.
//!
//! Three parts that only make sense together, which is why they share a file.
//! [`CameraSubject`] is the fact — who, how far the shot has closed on him,
//! and where he is standing this frame. [`crate::broadcast::camera::TvCamera`]
//! reads it instead of the ball. [`FocusRing`] is the only thing on screen that
//! says any of it out loud: a replay that quietly stops framing the ball and
//! gives no reason for it reads as a broken camera.

use crate::broadcast::Grip;
use crate::broadcast::camera::CameraFlight;
use crate::players::body::Physique;
use glam::{Mat4, Quat, Vec2, Vec3};
use std::f32::consts::{FRAC_PI_2, TAU};

#[derive(Clone, Copy)]
enum Selection {
    Follow(u32),
    FirstPerson(u32),
}

/// The player the camera has been asked to follow.
///
/// The roster id stays fixed through substitutions and detail changes.
#[derive(Default)]
pub struct CameraSubject {
    /// Who — or `None` when the shot belongs to the ball again.
    locked: Option<Selection>,
    /// Where he is standing, refreshed by [`Self::track`] once the bodies
    /// have been placed.
    at: Vec3,
    /// How far the shot has tightened onto him, 0..1.
    ///
    /// A ramp rather than a switch, and it is the whole difference between a
    /// broadcast camera picking a player up and a hard cut to a close-up. It
    /// runs both ways: letting go pulls back out over the same time rather
    /// than snapping to the wide shot.
    grip: f32,
}

impl CameraSubject {
    /// Seconds for the shot to close onto a player, and to give it back.
    const CLOSE_TIME: f32 = 0.55;
    /// How much tighter the lens goes once it is all the way on him. Enough
    /// that a man fills a useful share of the frame; not so much that the
    /// football around him — the pass he is making, the defender arriving —
    /// leaves it. The rest frame is about twenty-two metres tall out at the
    /// halfway line, so this leaves eleven: the man, and the ten metres of
    /// pitch his next few seconds happen in.
    const CLOSE: f32 = 2.0;
    /// How far a finger may slide and still count as a tap rather than as the
    /// one-finger camera drag it would otherwise be, in the logical pixels a
    /// touch arrives in.
    pub(crate) const TAP_SLOP: f32 = 12.0;
    /// How wide of a body a click may land and still find him, as a share of
    /// his drawn height. A footballer is roughly this fraction of his own
    /// height across the shoulders, so the target is about the size of the man
    /// — which is what makes a miss read as a miss rather than as a bug.
    const REACH: f32 = 0.42;
    /// …floored and capped, in screen pixels. The floor is what makes a player
    /// on the far touchline — twenty pixels tall on a lens this long —
    /// clickable at all; the cap stops a keeper filling half the frame from
    /// swallowing every click on his end of the ground.
    const REACH_LIMITS: (f32, f32) = (14.0, 72.0);
    /// Two bodies whose targets overlap by less than this share are both under
    /// the pointer, and the nearer one wins. Without it, a click on a man
    /// standing in front of another picks whichever the query reached first.
    const OVERLAP: f32 = 0.25;

    /// Where the camera should be pointed, or `None` while the ball has it.
    pub fn target(&self) -> Option<Vec3> {
        matches!(self.locked, Some(Selection::Follow(_))).then_some(self.at)
    }

    /// How far the shot has closed, 0..1. Every framing constant the locked
    /// shot changes is blended by this.
    pub fn grip(&self) -> f32 {
        self.grip
    }

    /// How much tighter the lens is being held, as a multiple of the wheel's
    /// own factor. One at rest, [`Self::CLOSE`] once the shot is all the way
    /// on a player.
    ///
    /// Its own multiplier rather than a write into
    /// [`crate::broadcast::camera::CameraZoom`] on purpose: the wheel belongs
    /// to the viewer, and a follow that moved it would either fight a hand on
    /// the wheel every frame or leave the zoom somewhere the viewer never put
    /// it once the follow ended.
    pub fn magnification(&self) -> f32 {
        1.0 + (Self::CLOSE - 1.0) * self.grip
    }

    /// Is a player being followed *now* — as opposed to the shot still pulling
    /// back out of one?
    pub fn locked(&self) -> bool {
        self.locked.is_some()
    }

    /// Back to the ball. The grip is deliberately left where it is: the shot
    /// widens over [`Self::CLOSE_TIME`] rather than cutting, and does it while
    /// the framing swings across to wherever the ball has got to.
    pub fn release(&mut self) {
        self.locked = None;
    }

    pub(super) fn nearest(
        at: Vec2,
        eye: Vec3,
        players: impl Iterator<Item = (u32, Vec3, f32)>,
        project: impl Fn(Vec3) -> Option<Vec2>,
    ) -> Option<u32> {
        let mut hits = Vec::new();
        for (id, position, height) in players {
            let head = position + Vec3::Y * Physique::STATURE * height;
            let (Some(crown), Some(boots)) = (project(head), project(position)) else {
                continue;
            };
            let stature = boots.distance(crown);
            let reach = (stature * Self::REACH).clamp(Self::REACH_LIMITS.0, Self::REACH_LIMITS.1);
            let miss = Self::distance_to_segment(at, boots, crown);
            if miss <= reach {
                let range = eye.distance(position);
                hits.push((id, miss / reach, range));
            }
        }

        // The most central hit, and then anyone else the pointer is nearly as
        // deep inside — of whom the nearest to the camera wins, because that is
        // the one drawn in front and so the one that was clicked.
        let closest = hits
            .iter()
            .map(|(_, share, _)| *share)
            .fold(f32::INFINITY, f32::min);
        hits.into_iter()
            .filter(|(_, share, _)| *share <= closest + Self::OVERLAP)
            .min_by(|(_, _, near), (_, _, far)| near.total_cmp(far))
            .map(|(id, _, _)| id)
    }

    /// How far `point` is from the segment `from`–`to`.
    fn distance_to_segment(point: Vec2, from: Vec2, to: Vec2) -> f32 {
        let span = to - from;
        let length = span.length_squared();
        if length <= f32::EPSILON {
            return point.distance(from);
        }
        let along = ((point - from).dot(span) / length).clamp(0.0, 1.0);
        point.distance(from + span * along)
    }

    pub(super) fn pick(&mut self, hit: Option<u32>, flight: &mut CameraFlight) {
        self.locked = hit.map(Selection::Follow);
        if hit.is_some() {
            flight.land();
        }
    }

    pub(super) fn enter(&mut self, id: u32, flight: &mut CameraFlight) {
        flight.land();
        self.locked = Some(Selection::FirstPerson(id));
        self.grip = 0.;
    }

    pub fn first_person(&self) -> Option<u32> {
        match self.locked {
            Some(Selection::FirstPerson(id)) => Some(id),
            _ => None,
        }
    }

    pub fn id(&self) -> Option<u32> {
        self.locked.map(|selection| match selection {
            Selection::Follow(id) | Selection::FirstPerson(id) => id,
        })
    }

    pub(super) fn track(&mut self, delta: f32, position: impl FnOnce(u32) -> Option<Vec3>) {
        if let Some(id) = self.id() {
            match position(id) {
                Some(at) => self.at = at,
                None => self.release(),
            }
        }
        let wanted = f32::from(self.target().is_some());
        self.grip = Grip::toward(self.grip, wanted, Self::CLOSE_TIME, delta);
    }
}

/// The ring on the grass under the player being followed.
/// Reuse the same mesh for each selection.
pub struct FocusRing;

impl FocusRing {
    /// Outer radius, in metres. Just outside the contact shadow, which is about
    /// 1.13 m across — the ring has to read as drawn AROUND him rather than as
    /// a second shadow.
    pub(super) const RADIUS: f32 = 0.82;
    /// …and how thick the band is. Seen from a rig 18 m up and 80 m back the
    /// circle is foreshortened to a sliver, so this is wider than it would need
    /// to be from overhead.
    pub(super) const BAND: f32 = 0.16;
    /// Clear of the turf, of the paint at 0.012 and of the contact shadows at
    /// 0.018.
    const LIFT: f32 = 0.024;
    /// Seconds a breath takes, and how far it swells. Small on purpose — the
    /// pulse is there to say the ring is live rather than painted, and anything
    /// larger competes with the football for the eye.
    const BREATH: f32 = 1.7;
    const SWELL: f32 = 0.05;
    /// How much of the ring is drawn on the frame a player is picked, before
    /// the grip has opened it out. Not zero: the marker's job starts on that
    /// frame, and a ring that grows from nothing is a ring that is not there
    /// when the viewer looks for it.
    const SEED: f32 = 0.55;

    pub(super) fn matrix(breath: &mut f32, delta: f32, subject: &CameraSubject, at: Vec3) -> Mat4 {
        *breath = (*breath + delta / Self::BREATH).fract();
        let swell = 1.0 + Self::SWELL * (TAU * *breath).sin();
        let spread = (Self::SEED + (1.0 - Self::SEED) * subject.grip()) * swell;

        Mat4::from_scale_rotation_translation(
            Vec3::splat(spread),
            Quat::from_rotation_x(-FRAC_PI_2),
            Vec3::new(at.x, Self::LIFT, at.z),
        )
    }
}
