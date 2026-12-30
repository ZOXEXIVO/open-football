//! Position-only recordings include both old, centred carries and balls
//! that already roll ahead. Keep the recorded travel and add only the
//! displacement needed to show the boot contact and the following roll.
use super::{
    Actors, BallState, Carriage, Physique, Playback, PlayerActor, Posture, Recording, Transform,
};
use glam::{Quat, Vec3};
use std::f32::consts::TAU;

pub(crate) struct Push {
    contact: Vec3,
    along: Vec3,
    phase: f32,
    stride: f32,
}

impl Push {
    /// Project the same joint chain as the rendered player at the instant
    /// of contact. The ball's bottom stays on the grass, so the distance
    /// from the toe to the centre includes their difference in height.
    fn at_boot(actor: &PlayerActor, root: &Transform, ball: Vec3, phase: f32) -> Self {
        let mut pose = actor.pose;
        let (side, contact) = pose.dribble.contact();
        pose.phase = contact;
        let posture = Posture::of(&pose);
        let [_, _, boot] = Physique::leg_joints(&pose, &posture, side);
        let (pitch, roll) = actor.topple();
        let body = Carriage::placed(pitch, roll, actor.lift_in(pose));
        let toe = boot.transform_point(Vec3::new(0., 0.012, 0.14));
        let toe = root.transform_point(body.transform_point(toe));
        let forward = root.rotation * Quat::from_rotation_y(actor.open) * Vec3::Z;
        let radius = Actors::BALL_RADIUS;
        let rise = (radius - toe.y).clamp(0., radius);
        let point = toe + forward * (radius * radius - rise * rise).sqrt();
        let run = actor.tread_vec.normalize_or(forward);
        let strength = pose.run * Actors::ease(pose.course.y) * (1. - 0.65 * pose.duel.shield);
        Self {
            contact: (point - ball).with_y(0.),
            along: run * (0.41 * strength),
            phase,
            stride: phase,
        }
    }

    fn advance(&mut self, phase: f32, delta: f32, moving: bool, close: bool) -> bool {
        // A step advances by at most a quarter stride per frame. A change
        // of shielding foot shifts the contact marker by half a stride.
        let step = (phase - self.stride).rem_euclid(1.);
        let met = moving && close && phase < self.stride && step <= 0.251;
        self.stride = phase;
        if met {
            self.phase = phase;
        } else if moving {
            self.phase = (self.phase + step.min(0.25)).min(1.);
        } else {
            self.phase = (self.phase + delta * 2.).min(1.);
        }
        met
    }

    fn offset(&self) -> Vec3 {
        // Uniform deceleration relative to a steady runner. Speed changes
        // at the touch, then decreases until the boot catches up.
        self.contact + self.along * (4. * self.phase * (1. - self.phase))
    }
}

impl BallState {
    /// A slow pass crossing a player's path is still a pass. Compare
    /// motion over several samples, including when seeking into a carry.
    pub(super) fn read_dribble(&self, recording: &Recording) -> Option<u32> {
        let (id, range) = self.nearest?;
        let continuing =
            !recording.playback.seeked && self.led_by == Some(id) && self.push.is_some();
        let reach = if continuing {
            0.46
        } else {
            Actors::AT_HIS_FEET
        };
        if !self.on_pitch
            || self.held_by.is_some()
            || self.position.y > Actors::AIRBORNE
            || range > reach
            || self.velocity.length() >= Actors::LOOSE
        {
            return None;
        }
        let now = recording.playback.time_ms;
        let (start, end) = recording
            .spans
            .spans()
            .iter()
            .copied()
            .find(|&(lo, hi)| now >= lo && now <= hi)
            .unwrap_or((f64::NEG_INFINITY, f64::INFINITY));
        let player = recording
            .tracks
            .players
            .get(&id)?
            .motion_at(now, start, end);
        let ball = recording.tracks.ball.motion_at(now, start, end);
        if player.placed || ball.placed || ball.velocity.length() >= Actors::LOOSE {
            return None;
        }
        let relative = player.velocity.distance(ball.velocity);
        // A standing player cannot be carrying a passing ball. Allow
        // more separation in speed as the runner pushes into his stride.
        let limit: f32 = if continuing { 2.4 } else { 1.65 };
        let tolerance = limit.min(0.35 + 0.65 * player.velocity.length());
        (relative < tolerance).then_some(id)
    }

    fn roll_from_boot(&mut self, actor: &PlayerActor, root: &Transform, playback: &Playback) {
        let (_, contact) = actor.pose.dribble.contact();
        let phase = (actor.pose.phase - contact).rem_euclid(TAU) / TAU;
        let delta = playback.match_delta();
        let push = match self.push.take() {
            Some(mut push) if !playback.seeked && self.led_by == Some(actor.id) => {
                let moving = actor.tread > Actors::STEPPING;
                let close = self
                    .nearest
                    .is_some_and(|(_, range)| range <= Actors::AT_HIS_FEET);
                let met = push.advance(phase, delta, moving, close);
                if moving && close && (met || phase > 0.78) {
                    // Only the approach to a reachable touch can change its
                    // line. Turning the hips between touches cannot steer it.
                    let next = Push::at_boot(actor, root, self.position, phase);
                    let weight = if met {
                        1.
                    } else {
                        Actors::ease((phase - 0.78) / 0.22)
                    };
                    let change = (next.contact - push.contact).clamp_length_max(3. * delta);
                    push.contact += change * weight;
                    if met {
                        push.along = next.along;
                    }
                }
                push
            }
            _ => Push::at_boot(actor, root, self.position, phase),
        };
        let offset = push.offset();
        self.lead_offset = if playback.seeked || self.lead < 1e-3 {
            offset
        } else {
            self.lead_offset + (offset - self.lead_offset).clamp_length_max(4. * delta)
        };
        self.push = Some(push);
        self.led_by = Some(actor.id);
    }

    pub(super) fn dribble(
        &mut self,
        carrier: Option<(&PlayerActor, &Transform)>,
        playback: &Playback,
    ) {
        if playback.match_delta() <= 0. && !playback.seeked {
            return;
        }
        let (wanted, response) = if let Some((actor, root)) = carrier {
            self.roll_from_boot(actor, root, playback);
            (1., Actors::LEAD_RESPONSE.0)
        } else {
            self.push = None;
            // A strike already has a contact animation. Hand off to
            // that flight before a block or a second boot can meet it.
            let struck = self.velocity.length() >= Actors::LOOSE
                || self.position.y > Actors::AIRBORNE
                || self.impact.is_some_and(|hit| Some(hit.by) == self.led_by);
            // The peak slope of ease is 1.5. Let a rolling ball
            // travel at least that many offsets while releasing, or
            // blending back to the recorded path can reverse its roll.
            let roll = 1.8 * self.lead_offset.length() / self.velocity.length().max(0.1);
            let release = if struck {
                0.095
            } else {
                roll.clamp(Actors::LEAD_RESPONSE.1, 0.50)
            };
            (0., release)
        };
        if playback.seeked {
            self.lead = wanted;
        } else if self.held_by.is_some() {
            self.lead = self.lead.min(1. - self.cradle);
        } else {
            // Ease both ends of a release. Dropping a large part of
            // the offset on the first frame makes a loose ball jump back.
            let step = playback.match_delta() / response;
            self.lead += (wanted - self.lead).clamp(-step, step);
        }
        if self.lead < 1e-3 {
            self.led_by = None;
        }
    }
}
