//! Goalkeeper-only timing derived from the recording; no simulation changes.
use super::keeper_dive::TakeOff;
use super::*;
use crate::players::body::{Block, Deflection, Gloves};

impl Actors {
    pub(super) fn sustained_hold(tracks: &mut ReplayTracks, id: u32, now: f64) -> bool {
        // Older files have no ownership signal. Require more than a ball
        // crossing the keeper at chest height for one frame.
        [-90., 90.].into_iter().any(|offset| {
            let at = now + offset;
            let Some([x, y, z]) = tracks.ball.position_ahead(at) else {
                return false;
            };
            let ball = Field::to_world(x, y, z);
            let Some([x, y, z]) = tracks
                .players
                .get_mut(&id)
                .and_then(|p| p.position_ahead(at))
            else {
                return false;
            };
            let delta = ball - Field::to_world(x, y, z);
            Self::in_his_hands(Vec2::new(delta.x, delta.z).length(), ball.y, true)
        })
    }

    pub(super) fn recorded_save(frame: KeeperFrame) -> Option<Save> {
        let (t, contact) = frame.contact?;
        if matches!(
            contact.result,
            Outcome::Block | Outcome::Throw | Outcome::Drop | Outcome::Lost | Outcome::Miss
        ) {
            return None;
        }
        let [x, y, z] = contact.centre?;
        Some(Save {
            delay: ((t as f64 - frame.time) * 0.001).max(0.) as f32,
            at: Field::to_world(x, y, z),
            held: matches!(contact.result, Outcome::Catch | Outcome::Scoop),
        })
    }
}
impl PlayerActor {
    // Keep a complete 60 Hz step. A fractional frame is displayed at
    // the exact playhead but never seeds the next foot plant or landing.
    pub(super) fn advance_keeper(
        &mut self,
        context: &Animate<'_>,
        root: &mut Transform,
        checkpoint: &mut Self,
    ) -> bool {
        const STEP: f64 = 1000. / 60.;
        let Some(tracks) = context.tracks else {
            return false;
        };
        let Some(last) = checkpoint.recorded else {
            return false;
        };
        let now = context.playback.time_ms;
        if now <= last.time || now - last.time > 5. * STEP + 1e-5 {
            return false;
        }
        let bounds = context
            .spans
            .and_then(|s| {
                s.spans()
                    .iter()
                    .copied()
                    .find(|&(lo, hi)| now >= lo && now <= hi)
            })
            .unwrap_or((f64::NEG_INFINITY, f64::INFINITY));
        if last.time < bounds.0 {
            return false;
        }
        let Some(track) = tracks.players.get(&self.id) else {
            return false;
        };
        // The squad has sampled the named state once for this frame.
        let heard = (self.heard, self.heard_for, self.attitude);
        let end = *root;
        let mut at = last.time;
        let mut playback = Playback::new(context.playback.duration_ms);
        playback.speed = context.playback.speed;
        playback.playing = true;
        while at < now - 1e-6 {
            let dt = (now - at).min(STEP);
            at = (at + STEP).min(now);
            let final_step = now - at < 1e-6;
            if final_step {
                at = now;
            }
            let Some(frame) = tracks
                .keepers
                .at(self.id, at, bounds.0, bounds.1)
                .filter(|f| f.active)
            else {
                return false;
            };
            let Some([x, y, z]) = track.position_read(at) else {
                return false;
            };
            let mut placed = end;
            let position = Field::to_world(x, y, z);
            placed.translation = Vec3::new(position.x, end.translation.y, position.z);
            self.clone_from(checkpoint);
            (self.heard, self.heard_for, self.attitude) = heard;
            self.height = position.y;
            self.recorded = Some(frame);
            self.read_action(frame);
            self.arrival = Actors::recorded_save(frame);
            let mut sample = BallState::default();
            let ball = if final_step {
                context.ball
            } else {
                if let Some([x, y, z]) = tracks.ball.position_read(at) {
                    let pos = Field::to_world(x, y, z);
                    sample.on_pitch = true;
                    sample.position = pos;
                    sample.drawn = Some(pos);
                    if let Some(since) = frame.held {
                        sample.held_by = Some(self.id);
                        sample.drawn = Some(self.held_centre(frame, since, pos));
                    }
                }
                &sample
            };
            playback.time_ms = at;
            playback.advanced_ms = dt;
            let seconds = (dt * 0.001) as f32;
            let step = Animate {
                playback: &playback,
                ball,
                clock: seconds,
                match_delta: seconds,
                pace: 1. - (-seconds / Actors::PACE_RESPONSE).exp(),
                mood: 1. - (-seconds / Actors::MOOD_RESPONSE).exp(),
                ..*context
            };
            Actors::animate_tick(&step, self, &mut placed, true);
            if dt >= STEP - 1e-6 {
                checkpoint.clone_from(self);
            }
            if final_step {
                root.rotation = placed.rotation;
            }
        }
        true
    }

    pub(super) fn read_role(&mut self, frame: Option<KeeperFrame>, seek: bool) {
        let keeper = frame.map_or(self.initial_keeper, |f| f.active);
        let active = frame.filter(|f| f.active);
        if keeper != self.is_goalkeeper
            || self.recorded.is_some() != active.is_some()
            || ((seek
                || self
                    .recorded
                    .zip(active)
                    .is_some_and(|(old, new)| (new.time - old.time).abs() > 1000.))
                && active.is_some())
        {
            self.previous = None;
            self.carry = 0.;
            self.dive = 0.;
            self.punch = 0.;
            self.side = 0.;
            self.reaction = 0.;
            self.getting_up = false;
            self.declared = KeeperFlight::Unknown;
            self.takeoff = None;
            self.aim = Vec2::ZERO;
            self.save_time = None;
            self.seek_flight(false);
        }
        self.is_goalkeeper = keeper;
        self.recorded = active;
    }

    pub(super) fn protects_ball(&self) -> bool {
        self.recorded.is_some_and(|frame| {
            frame.held.is_some()
                || frame.action.is_some()
                || frame
                    .contact
                    .is_some_and(|(t, _)| (t as f64 - frame.time).abs() <= 200.)
        })
    }

    pub(super) fn punting(&self) -> bool {
        self.recorded
            .and_then(|frame| frame.contact)
            .is_some_and(|(_, c)| c.result == Outcome::Drop)
            && self.kick.is_some_and(|kick| kick.kind == Strike::Boot)
    }

    pub(super) fn recorded_strike(&mut self, context: &Animate<'_>) -> bool {
        let Some(f) = self.recorded else { return false };
        let release = f
            .contact
            .filter(|(_, c)| matches!(c.result, Outcome::Throw | Outcome::Drop));
        if !self.protects_ball() && release.is_none() {
            return false;
        }
        self.carrying = 0.;
        self.strike = None;
        self.kick = release.and_then(|(t, c)| {
            let throw = c.result == Outcome::Throw;
            let kind = if throw { Strike::Throw } else { Strike::Boot };
            let since = (f.time - t as f64) as f32 * 0.001;
            let follow = if throw { 0.33 } else { Actors::FOLLOW_THROUGH };
            let swing = since / if since < 0. { Actors::WINDUP } else { follow };
            (swing.abs() < 1.).then_some(Kick {
                swing,
                power: if throw { 0.65 } else { 0.95 },
                foot: Complexion::footedness(self.id),
                blend: Actors::ease(1. + swing) * (1. - Actors::ease((swing - 0.65) / 0.35)),
                direction: Vec3::new(f.yaw.cos(), 0., f.yaw.sin()),
                kind,
                at: Vec2::ZERO,
                origin: context
                    .tracks
                    .and_then(|tracks| tracks.ball.position_read(t as f64))
                    .or(c.centre)
                    .map_or(context.ball.position, |[x, y, z]| Field::to_world(x, y, z)),
                contact: self.strike_clock - since,
            })
        });
        true
    }

    pub(super) fn read_action(&mut self, f: KeeperFrame) {
        self.declared = match f.action.map(|a| a.kind) {
            Some(Kind::Jump) => KeeperFlight::Leap,
            Some(Kind::Dive | Kind::Smother) => KeeperFlight::Dive,
            _ => KeeperFlight::Unknown,
        };
        self.getting_up =
            self.declared == KeeperFlight::Dive && f.action.is_some_and(|a| a.land.is_some());
        self.punching = f.contact.is_some_and(|(_, c)| c.result == Outcome::Punch);
        self.takeoff = f
            .action
            .or(f.preparation)
            .filter(|a| !a.launched && a.kind != Kind::Stand)
            .map(|a| TakeOff {
                delay: ((a.push as f64 - f.time) * 0.001) as f32,
                way: Vec2::from_angle(f32::from(a.axis) * 0.001),
                pace: if a.kind == Kind::Jump { 0. } else { 8. },
            });
        self.jump_foot = -f.support;
    }

    pub(super) fn held_centre(&self, f: KeeperFrame, since: u32, at: Vec3) -> Vec3 {
        let gather = Actors::ease((f.time - since as f64) as f32 / 320.);
        let prone = f
            .action
            .is_some_and(|a| matches!(a.kind, Kind::Dive | Kind::Smother));
        let offset = if prone { 0.10 } else { 0.32 };
        let release = f
            .contact
            .filter(|(_, c)| matches!(c.result, Outcome::Throw | Outcome::Drop))
            .map_or(1., |(t, _)| Actors::ease((t as f64 - f.time) as f32 / 210.));
        at + Vec3::new(f.yaw.cos(), 0., f.yaw.sin()) * (offset * gather * release)
    }

    pub(super) fn recorded_flight(&mut self) {
        let Some(f) = self.recorded else { return };
        let Some(a) = f.action.filter(|a| a.kind != Kind::Stand) else {
            if self.height <= Actors::AIRBORNE_FEET {
                self.dive = 0.;
                self.stretch = 0.;
                self.flat = 0.;
                self.turned = 0.;
                self.tip = Vec2::ZERO;
                self.down = 0.;
                self.air = 0.;
            }
            return;
        };
        let axis = Vec2::from_angle(a.axis as f32 * 0.001);
        self.flight = Vec3::new(axis.x, 0., axis.y);
        self.side = -(a.side as f32);
        self.jump_foot = self.side;
        if !a.launched {
            self.air = 0.;
            self.dive = 0.;
            self.flat = 0.;
            return;
        }
        self.hop = 0.;
        self.bounce = false;
        let elapsed = (f.time - a.push as f64).max(0.) as f32 * 0.001;
        let contact = ((a.meet - a.push) as f32 * 0.001).clamp(0.06, 0.38);
        self.down = a
            .land
            .map_or(0., |t| (f.time - t as f64).max(0.) as f32 * 0.001);
        self.air = if a.land.is_none() {
            elapsed.max(0.001)
        } else {
            0.
        };
        let high = a.kind == Kind::Jump;
        let span = a
            .land
            .zip(a.end)
            .map_or(1., |(land, end)| (end - land) as f32 * 0.001);
        let up = if high {
            Actors::ease(self.down / span.max(0.01))
        } else {
            Actors::ease((self.down / span.max(0.01) - 0.25) / 0.75)
        };
        self.flat = if high { 0. } else { 1. };
        self.dive = Actors::ease((elapsed + 0.01) / 0.085) * (1. - up);
        self.stretch = Actors::ease(elapsed / contact) * (1. - up);
        let high_ball = ((a.target[2] - 0.8) / 1.45).clamp(0., 1.);
        let descend = Actors::ease((elapsed - contact) / 0.17);
        let roll = 1. - 0.92 * high_ball * (1. - descend);
        // Rotation builds with the push and carries through the reach.
        let angle = (elapsed / (contact * 1.1)).clamp(0., 1.);
        self.turned = (0.55 * angle + 0.45 * Actors::ease(angle)) * (1. - up) * roll;
        self.dive_rate = 0.;
        self.stretch_rate = 0.;
        let yaw = f.yaw;
        self.tip = Vec2::new(
            axis.x * yaw.sin() - axis.y * yaw.cos(),
            axis.x * yaw.cos() + axis.y * yaw.sin(),
        ) * self.flat;
    }

    pub(super) fn recorded_response(&mut self) {
        let Some(f) = self.recorded else { return };
        self.carry = f
            .held
            .map_or(0., |t| Actors::ease((f.time - t as f64) as f32 / 180.));
        self.push = self.pushing();
        self.lead_drawn = self.lead();
        if let Some(a) = f.action {
            self.jump_foot = -(a.side as f32);
            let d = self.down;
            self.thud = if a.land.is_some() {
                (PI * (d / 0.18).min(1.)).sin() * 0.32
            } else {
                0.
            };
            if a.kind == Kind::Jump && a.land.is_some() {
                self.brace = (1. - Actors::ease(d / 0.14)) * 0.085;
            }
        }
        self.save_time = None;
        self.reaction = 0.;
        self.parry = 0.;
        self.punch = 0.;
        if let Some((t, c)) = f.contact {
            let since = (f.time - t as f64) as f32 * 0.001;
            let response = Actors::ease((since + 0.24) / 0.24) * (1. - Actors::ease(since / 0.30));
            self.punch = f32::from(c.result == Outcome::Punch) * response;
            if self.arrival.is_some() {
                self.save_time = Some(self.clock - since);
                self.reaction = response;
                self.parry = f32::from(!matches!(c.result, Outcome::Catch | Outcome::Scoop));
            }
        }
    }
}
#[cfg(test)]
use crate::players::body::skeleton::crown;
#[cfg(test)]
use std::env::var;
#[cfg(test)]
use std::fs::write;
#[cfg(test)]
use std::path::PathBuf;

impl PlayerActor {
    /// Landing ends flight even while the recovery envelope is decaying.
    /// Using `1 - settling()` here revives the flight pose during recovery,
    /// because settling includes that same decaying envelope.
    pub(super) fn flight_blend(&self) -> f32 {
        let landing = if self.flat < 0.2 {
            0.08
        } else {
            Actors::GROUNDING
        };
        1.0 - Actors::ease(self.down / landing)
    }

    /// Ballistic progress: knees drive up during ascent, then unfold before
    /// touchdown. The height gate handles short, low flights as well.
    pub(super) fn jump_progress(&self) -> f32 {
        if self.vertical_speed < 0.0 {
            0.5 + 0.5 * Actors::ease(1.0 - self.height / 0.28)
        } else if self.climb > 0.1 {
            0.5 * (1.0 - self.vertical_speed / self.climb).clamp(0.0, 1.0)
        } else {
            0.5
        }
    }

    /// A short give in the elbows and chest after contact. Suppressed once
    /// another action owns the hands. Never anticipates impact.
    pub(super) fn save_recoil(&self) -> f32 {
        let Some(contact) = self.save_time else {
            return 0.0;
        };
        let since = self.clock - contact;
        if !(0.0..0.32).contains(&since) {
            return 0.0;
        }
        let pulse = Actors::ease(since / 0.07) * (1.0 - Actors::ease((since - 0.07) / 0.25));
        pulse * self.reaction * (1.0 - self.carry) * (1.0 - self.despair.max(self.elation))
    }

    /// Disbelief, a held gesture, then arms dropping as he exhales. The
    /// individual reaction stays the same; its timing is no longer a statue.
    pub(super) fn keeper_gesture(&self) -> f32 {
        let Some(since) = self.goal_since.filter(|_| self.is_goalkeeper) else {
            return 1.0;
        };
        let delay = 0.25 + 0.15 * Complexion::carriage(self.id);
        Actors::ease((since - delay) / 0.7) * (1.0 - Actors::ease((since - 3.8 - delay) / 2.0))
    }

    /// Release the kneeling hold before the restart, even when the engine
    /// leaves his position unchanged through the celebration.
    pub(super) fn keeper_head_shake(&self) -> f32 {
        let Some(since) = self.goal_since.filter(|_| self.is_goalkeeper) else {
            return 0.0;
        };
        let t = since - 1.0;
        if !(0.0..1.8).contains(&t) {
            return 0.0;
        }
        0.22 * (t * TAU / 0.9).sin()
            * (PI * t / 1.8).sin().powi(2)
            * self.despair
            * (1.0 - self.carry)
            * (1.0 - self.dive)
            * (1.0 - Actors::ease(self.speed / Actors::MOVING))
    }
}

impl PlayerActor {
    pub(super) fn body_block(&self) -> Option<Block> {
        let f = self.recorded?;
        let (t, c) = f.contact?;
        if c.result != Outcome::Block
            || f.held.is_some()
            || f.action.is_some_and(|a| a.kind != Kind::Stand)
            || self.height > Actors::AIRBORNE_FEET
            || self.dive > 0.01
        {
            return None;
        }
        let height =
            (c.centre?[2] + Actors::BALL_RADIUS - self.height) / Complexion::height(self.id);
        let elapsed = (f.time - t as f64) as f32;
        let weight = Actors::ease(1. + elapsed / 180.) * (1. - Actors::ease(elapsed / 290.));
        Some(Block {
            support: f.support,
            low: 1. - Actors::ease((height - 0.45) / 0.80),
            recoil: Actors::ease(elapsed / 65.) * (1. - Actors::ease((elapsed - 65.) / 155.)),
            weight,
        })
    }

    fn deflection(f: KeeperFrame) -> Deflection {
        let Some((t, c)) = f.contact.filter(|_| f.held.is_none()) else {
            return Deflection::None;
        };
        let ms = (f.time - t as f64) as f32;
        let pulse =
            |peak: f32| Actors::ease(ms / peak) * (1. - Actors::ease((ms - peak) / (165. - peak)));
        match c.result {
            Outcome::Parry => Deflection::Palm(pulse(70.)),
            Outcome::Tip => Deflection::Tips(pulse(52.)),
            _ => Deflection::None,
        }
    }

    // The free arm can balance the fall only while its partner still
    // owns this contact. Keep watching the impact through flight, then
    // let the normal ball-tracking gaze take over as support returns.
    fn release_loose_ball(&mut self, f: KeeperFrame) {
        let Some((t, c)) = f.contact.filter(|_| f.held.is_none()) else {
            return;
        };
        let Some(action) = f.action else { return };
        if !matches!(c.result, Outcome::Spill | Outcome::Parry | Outcome::Tip) || c.centre.is_none()
        {
            return;
        }
        let ms = (f.time - t as f64) as f32;
        let release = Actors::ease(ms / 95.) * (1. - Actors::ease((ms - 180.) / 155.));
        if c.result == Outcome::Spill {
            self.pose.spill = f32::from(action.side) * release;
        }
        let planted = action
            .land
            .map_or(0., |land| Actors::ease((f.time - land as f64) as f32 / 95.));
        let steady = release * (1. - planted);
        self.pose.look *= 1. - steady;
        self.pose.look_pitch *= 1. - steady;
    }

    pub(super) fn reach_ball(&mut self, root: &Transform, ball: &BallState) {
        let Some(f) = self.recorded else { return };
        self.release_loose_ball(f);
        let held = f.held.is_some();
        let (at, result, blend) = if held {
            let Some(drawn) = ball.drawn else { return };
            let kind = f
                .contact
                .filter(|(t, c)| {
                    (*t as f64 - f.time) < 200.
                        && matches!(c.result, Outcome::Throw | Outcome::Drop)
                })
                .map_or(Outcome::Catch, |(_, c)| c.result);
            (drawn, kind, 1.)
        } else {
            let Some((t, c)) = f.contact else { return };
            if matches!(c.result, Outcome::Block | Outcome::Miss | Outcome::Lost) {
                return;
            }
            let Some([x, y, z]) = c.centre else { return };
            let since = (f.time - t as f64) as f32;
            let response = if since < 0. {
                let left = f
                    .action
                    .map_or(280., |a| (t.saturating_sub(a.push) as f32).clamp(50., 280.));
                Actors::ease(1. + since / left)
            } else {
                1. - Actors::ease(since / 170.)
            };
            if response < 0.001 {
                return;
            }
            (Field::to_world(x, y, z), c.result, response)
        };
        let single = matches!(
            result,
            Outcome::Punch | Outcome::Tip | Outcome::Parry | Outcome::Spill | Outcome::Throw
        );
        let length = match result {
            // The closed glove meets the ball at the knuckles.
            Outcome::Punch => 0.098,
            Outcome::Tip => 0.151,
            _ => 0.075,
        };
        let closure = match result {
            Outcome::Punch => 1.,
            Outcome::Tip => 0.,
            Outcome::Parry => 0.11,
            _ if held => 0.67,
            _ => 0.23,
        };
        let deflection = Self::deflection(f);
        if deflection != Deflection::None {
            self.pose.save_recoil = 0.;
        }
        let scoop = f
            .contact
            .filter(|(_, c)| c.result == Outcome::Scoop)
            .map_or(0., |(t, _)| {
                1. - Actors::ease((f.time - t as f64) as f32 / 220.)
            });
        let centre = at + Vec3::Y * Actors::BALL_RADIUS;
        let local = root.to_matrix().inverse().transform_point3(centre);
        let side = if single {
            if result == Outcome::Throw {
                self.throwing_hand().unwrap_or(-f.support)
            } else if let Some(action) = f.action {
                // Keep the striking shoulder through contact even as the
                // keeper's momentum takes him past the ball.
                -(action.side as f32)
            } else if local.x.abs() < 0.02 {
                -f.support
            } else {
                local.x.signum()
            }
        } else {
            0.
        };
        let (pitch, roll) = self.topple();
        let mut lift = self.lift_in(self.pose);
        for _ in 0..2 {
            let target = Carriage::placed(pitch, roll, lift)
                .to_matrix()
                .inverse()
                .transform_point3(local);
            self.pose.gloves = Some(Gloves {
                centre: target,
                scoop,
                radius: Actors::BALL_RADIUS,
                blend,
                hand: side,
                closure,
                length,
                deflection,
            });
            let corrected = self.lift_in(self.pose);
            if (corrected - lift).abs() < 0.001 {
                break;
            }
            lift = corrected;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::squad::Squad;
    use super::*;
    use crate::players::body::skeleton::{boot, glove};

    fn scenario(speed: f32, frame: f32) -> (Squad, Recording) {
        let mut playback = Playback::new(100_000.0);
        playback.playing = true;
        playback.speed = speed;
        playback.seeked = false;
        // Every run of `animate` here is one frame of play.
        playback.advanced_ms = f64::from(frame * speed) * 1000.0;
        let mut squad = Squad::new([(100, true, true)]);
        squad.players[0].root = Transform::default();
        squad.players[0].shown = true;
        (squad, Recording::new(playback))
    }

    // Exercise the production system: the older flight harness computed
    // touchdown before track_flight and therefore missed the actual bug.
    #[test]
    fn playback_landing_absorbs_weight_and_returns_to_running() {
        let (mut squad, mut recording) = scenario(1.0, 1.0 / 60.0);
        let mut maximum = 0.0f32;
        for frame in 0..110 {
            let t = frame as f32 / 60.0;
            let h = (3.2 * t - 4.905 * t * t).max(0.0);
            {
                let actor = &mut squad.players[0].actor;
                actor.height = h;
                actor.declared = KeeperFlight::Leap;
            }
            squad.players[0].root.translation.z = t * 3.0 + (t - 0.9).max(0.0);
            recording.playback.time_ms = t as f64 * 1000.0;
            squad.animate(&recording, None);
            let actor = &squad.players[0].actor;
            if frame > 40 {
                maximum = maximum.max(actor.pose.land);
            }
            if frame > 52 {
                assert!(
                    actor.pose.jump < 0.001,
                    "flight pose returned during recovery"
                );
                assert!(actor.pose.reach < 0.001, "still reaching after landing");
            }
        }
        assert!(maximum > 0.12, "landing was not absorbed: {maximum}");
        let actor = &squad.players[0].actor;
        assert!(
            actor.pose.run > 0.5,
            "running after landing is still suppressed"
        );
        assert!(actor.pose.carry_ground > 0.25);
    }

    #[test]
    fn keeper_jump_drives_one_knee_then_extends_both_legs() {
        let mut actor = PlayerActor::new(100, true, true);
        actor.declared = KeeperFlight::Leap;
        let mut apex = None;
        let mut descending = None;
        for frame in 1..39 {
            let t = frame as f32 / 60.0;
            actor.height = (3.2 * t - 4.905 * t * t).max(0.0);
            actor.track_flight(1.0 / 60.0, 4.0, 4.0, false);
            if frame == 20 {
                apex = Some(actor.gait());
            }
            if frame == 38 {
                descending = Some(actor.gait());
            }
        }
        let apex = apex.unwrap();
        let descending = descending.unwrap();
        let mut without_dive_arch = apex;
        without_dive_arch.stretch = 0.0;
        assert!(
            crown(apex).distance(crown(without_dive_arch)) < 0.02,
            "upright jump is also receiving the dive's back arch"
        );
        let left = boot(-1.0, apex);
        let right = boot(1.0, apex);
        assert!(
            (left.z - right.z).abs() > 0.15,
            "both legs have the same pose"
        );
        for side in [-1.0, 1.0] {
            assert!(
                boot(side, descending).y < boot(side, apex).y - 0.04,
                "leg {side} never unfolds before touchdown"
            );
        }
    }

    #[test]
    fn replay_speed_preserves_running_and_turning_in_match_time() {
        let sample = |speed, frame| {
            let (mut squad, mut recording) = scenario(speed, frame);
            for step in 0..90 {
                let t = step as f32 / 60.0;
                let z = if t < 0.8 {
                    t * 3.0
                } else {
                    2.4 - (t - 0.8) * 2.0
                };
                squad.players[0].root.translation = Vec3::new(t * 1.5, 0.0, z);
                recording.playback.time_ms = t as f64 * 1000.0;
                squad.animate(&recording, None);
            }
            let actor = &squad.players[0].actor;
            (
                actor.speed,
                actor.heading,
                actor.course,
                boot(1.0, actor.pose),
            )
        };
        let normal = sample(1.0, 1.0 / 60.0);
        for speed in [0.25, 2.0, 8.0] {
            let fast = sample(speed, 1.0 / (60.0 * speed));
            assert!((normal.0 - fast.0).abs() < 0.005);
            assert!((normal.1 - fast.1).abs() < 0.005);
            assert!(normal.2.distance(fast.2) < 0.005);
            assert!(normal.3.distance(fast.3) < 0.005);
        }
    }

    #[test]
    fn save_contact_has_follow_through_without_anticipating_impact() {
        let mut actor = PlayerActor::new(100, true, true);
        actor.save_time = Some(10.0);
        actor.reaction = 1.0;
        actor.clock = 9.99;
        assert_eq!(actor.gait().save_recoil, 0.0);
        let before = glove(1.0, actor.gait());
        actor.clock = 10.08;
        assert!(actor.gait().save_recoil > 0.9);
        assert!(before.distance(glove(1.0, actor.gait())) > 0.025);
        actor.clock = 10.4;
        assert_eq!(actor.gait().save_recoil, 0.0);
        actor.clock = 10.08;
        actor.carry = 1.0;
        assert_eq!(actor.gait().save_recoil, 0.0);
    }

    #[test]
    fn seeking_into_a_named_leap_clears_previous_dive_direction() {
        let mut actor = PlayerActor::new(100, true, true);
        actor.tip = Vec2::X;
        actor.flight = Vec3::X;
        actor.declared = KeeperFlight::Leap;
        actor.height = 0.08;
        actor.track_flight(0.03, 0.0, 0.0, true);
        assert!(!actor.bounce);
        assert!(actor.gait().jump > 0.99);
        assert_eq!(actor.topple(), (0.0, 0.0));
    }

    #[test]
    fn only_a_recorded_punch_closes_the_gloves_and_it_releases_smoothly() {
        let (mut squad, recording) = scenario(1.0, 1.0 / 60.0);
        {
            let actor = &mut squad.players[0].actor;
            actor.parry = 1.0;
            actor.reaction = 1.0;
        }
        squad.animate(&recording, None);
        assert_eq!(squad.players[0].actor.pose.punch, 0.0);
        squad.players[0].actor.punching = true;
        for _ in 0..12 {
            squad.animate(&recording, None);
        }
        assert!(squad.players[0].actor.pose.punch > 0.98);
        squad.players[0].actor.punching = false;
        squad.animate(&recording, None);
        assert!(squad.players[0].actor.pose.punch > 0.8);
        for _ in 0..60 {
            squad.animate(&recording, None);
        }
        assert!(squad.players[0].actor.pose.punch < 0.01);
    }

    #[test]
    fn goal_reaction_develops_then_releases_a_stationary_keeper() {
        let mut actor = PlayerActor::new(100, true, true);
        actor.despair = 1.0;
        actor.goal_since = Some(0.0);
        assert_eq!(actor.keeper_gesture(), 0.0);
        actor.goal_since = Some(2.0);
        assert_eq!(actor.keeper_gesture(), 1.0);
        actor.dive = 1.0;
        actor.stretch = 1.0;
        actor.tip = Vec2::X;
        actor.flat = 1.0;
        for frame in 1..=600 {
            actor.goal_since = Some(frame as f32 / 60.0);
            actor.track_flight(1.0 / 60.0, 0.0, 0.0, false);
        }
        assert!(
            actor.dive < 0.01,
            "held kneeling until the whole celebration ended"
        );
        assert_eq!(actor.keeper_gesture(), 0.0);
        assert!(
            (0.1..0.4).contains(&actor.gait().despair) && actor.gait().hands_to_head == 0.,
            "getting up erased the disappointment"
        );
    }

    /// Render the actual animation system from a streamed recording, including
    /// the approach, flight, and landing. Output RGBA for the local review tool.
    /// MATCH_REPLAY=chunk.json MATCH_KEEPER_START=2687190 MATCH_FIGURE_DUMP=dir
    #[test]
    #[ignore = "requires a recording and writes a rendered motion strip"]
    fn dump_recorded_keeper_motion() {
        use crate::players::actors::rehearsal::Rehearsal;
        use crate::players::body::{
            BodyParts,
            preview::{Canvas, Lens, posed},
        };
        let mut rehearsal = Rehearsal::open().expect("MATCH_REPLAY");
        let start: f64 = var("MATCH_KEEPER_START")
            .expect("MATCH_KEEPER_START")
            .parse()
            .unwrap();
        let directory = PathBuf::from(var("MATCH_FIGURE_DUMP").expect("MATCH_FIGURE_DUMP"));
        let keeper: u32 = var("MATCH_KEEPER_ID")
            .unwrap_or("100".into())
            .parse()
            .unwrap();
        rehearsal.dress(Grain::FULL);
        rehearsal.seek(start);
        use crate::players::body::Drafts;
        let mut meshes = Drafts::default();
        let parts = BodyParts::tailor(&mut meshes, Grain::FULL);
        let lens = Lens {
            bearing: 1.0,
            bottom: -0.08,
            top: 3.0,
        };
        const W: usize = 240;
        const H: usize = 360;
        let captures = [0, 8, 16, 24, 32, 40, 48, 56, 64, 78];
        let mut sheet = vec![0u8; W * captures.len() * H * 4];
        let mut report = String::from("seconds,height,jump,phase,landing,run,reach\n");
        for frame in 0..=90 {
            if frame > 0 {
                rehearsal.tick();
            }
            let actor = rehearsal.actor(keeper).expect("keeper in replay");
            let gait = actor.pose;
            let (pitch, roll) = actor.topple();
            let mut canvas = Canvas::new(W, H);
            posed(
                &mut canvas,
                &lens,
                &meshes,
                &parts,
                gait,
                Carriage::placed(pitch, roll, actor.lift()),
                true,
            );
            let pixels = canvas.pixels();
            write(directory.join(format!("frame-{frame:03}.rgba")), &pixels).unwrap();
            if let Some(column) = captures.iter().position(|&capture| capture == frame) {
                for row in 0..H {
                    let to = (row * W * captures.len() + column * W) * 4;
                    sheet[to..to + W * 4].copy_from_slice(&pixels[row * W * 4..(row + 1) * W * 4]);
                }
                report.push_str(&format!(
                    "{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3}\n",
                    frame as f32 / 60.0,
                    actor.height,
                    gait.jump,
                    gait.jump_phase,
                    gait.land,
                    gait.run,
                    gait.reach
                ));
            }
        }
        write(directory.join("recorded-keeper.rgba"), sheet).unwrap();
        write(directory.join("recorded-keeper.csv"), report).unwrap();
        println!(
            "Rendered 91 frames, {W}x{H}; strip {}x{H}",
            W * captures.len()
        );
    }
}
