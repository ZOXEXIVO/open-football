//! Off-ball glances, calls for a pass and resting gestures.
use super::*;

/// Hand gestures blend independently. The sign of pointing chooses the arm.
#[derive(Clone, Copy, Default)]
pub(super) struct Idle {
    pub(super) urging: f32,
    pub(super) pointing: f32,
    pub(super) hands_on_hips: f32,
    pub(super) doubled_over: f32,
}

impl Idle {
    fn channels(&mut self) -> [&mut f32; 4] {
        [
            &mut self.urging,
            &mut self.pointing,
            &mut self.hands_on_hips,
            &mut self.doubled_over,
        ]
    }
}

impl Actors {
    /// Seconds the engine has to keep naming a state before a man's hands
    /// answer it. Two thirds of recorded state spans are under 300 ms — a
    /// standing defender is `Running`, `Guarding`, `Returning` and `Pressing`
    /// inside a tenth of a second — and a gesture retargeted on every one
    /// of them is an arm snapping ninety degrees a frame.
    const ATTITUDE_HOLD: f32 = 0.5;
    /// How a gesture comes on and goes off: critically damped, so an arm
    /// eases out of where it was and into where it is going whatever made
    /// him change his mind.
    const GESTURE_SPRING: Spring = Spring {
        period: 0.6,
        damping: 1.0,
    };
}

impl PlayerActor {
    /// Takes the engine's name for what he is doing, once it has held for
    /// [`Actors::ATTITUDE_HOLD`] of match time.
    pub(super) fn hear(&mut self, named: Attitude, delta: f32, seeked: bool) {
        if named != self.heard {
            self.heard = named;
            self.heard_for = 0.0;
        }
        self.heard_for += delta;
        if seeked || self.heard_for >= Actors::ATTITUDE_HOLD {
            self.attitude = named;
        }
    }

    pub(super) fn settle_gesture(&mut self, delta: f32, seeked: bool, ball: &BallState) {
        let mut wanted = self.gesturing();
        if self.supporting
            && self.speed > Actors::MOVING
            && let Some(position) = self.previous
        {
            wanted.pointing = self.call_for_pass(ball, position);
        }
        let spring = Actors::GESTURE_SPRING;
        for ((value, rate), target) in self
            .gesture
            .channels()
            .into_iter()
            .zip(self.gesture_rate.channels())
            .zip(wanted.channels())
        {
            if seeked {
                spring.snap(value, rate, *target);
            } else {
                spring.settle(value, rate, *target, delta);
            }
        }
    }

    /// Two opportunities to look around per cycle. Keep their timing on
    /// the replay clock so seeking and playback speed don't reroll them.
    fn check_time(&self) -> (f32, f32) {
        let period = 3.7 + 0.6 * Complexion::stance(self.id);
        let time = (self.clock + 4. * Complexion::carriage(self.id)).rem_euclid(2. * period);
        if time < period {
            (time, -1.)
        } else {
            (time - period, 1.)
        }
    }

    /// Reserve time to reacquire the ball before a pass arrives. This
    /// works even on a recording without an identified receiver.
    fn off_ball(&self, ball: &BallState, position: Vec3) -> f32 {
        if self.is_goalkeeper
            || !ball.on_pitch
            || Actors::off_the_pitch(position)
            || self.at_attention.is_some()
            || self.kick.is_some()
            || self.strike.is_some()
            || self.height > Actors::AIRBORNE_FEET
            || self.elation.max(self.despair) > Aftermath::NOTHING
            || ball.held_by.is_some()
            || ball.reception.is_some_and(|touch| touch.by == self.id)
            || ball.impact.is_some_and(|touch| touch.by == self.id)
        {
            return 0.;
        }
        let offset = (ball.position - position).with_y(0.);
        let closing = (self.travel - ball.velocity)
            .dot(offset.normalize_or_zero())
            .max(0.);
        Actors::ease((offset.length() - 0.55 * closing - 5.) / 5.)
            * (1. - self.carrying.max(self.carry))
            * (1. - self.steering.load.clamp(0., 1.))
    }

    pub(super) fn survey(
        &self,
        ball: &BallState,
        position: Vec3,
        range: f32,
        angle: f32,
        watching: f32,
    ) -> f32 {
        // A dribbled ball is recorded almost on the player's centre. Its
        // bearing is noisy there, as is the choice of shoulder at ±π.
        let bearing = angle.clamp(-Actors::NECK, Actors::NECK)
            * Actors::ease((range - 0.05) / 0.35)
            * Actors::ease((PI - angle.abs()) / 0.55);
        // The idle clock wraps at 2π. Use a full wave to look both ways.
        let ahead = bearing * watching - self.idle.cos() * Actors::SCAN_SWEEP * (1. - watching);
        let free = self.off_ball(ball, position);
        if free <= 0. {
            return ahead;
        }
        let (time, side) = self.check_time();
        let glance = Actors::ease(time / 0.19) * Actors::ease((0.59 - time) / 0.24);
        // Running away from the passer, check back over a shoulder and
        // return to the line of travel. Facing play, check the marker.
        let running = Actors::ease((self.speed - 1.) / 2.5);
        let back = Actors::ease((angle.abs() - 0.9) / 0.8) * running;
        let lane = ahead * (1. - 0.85 * back * free);
        let mut check = side * (0.68 + 0.14 * running);
        if let Some(marker) = self.opponent {
            let to = marker - position;
            let yaw = (to.x.atan2(to.z) - self.heading + PI).rem_euclid(TAU) - PI;
            let visible =
                Actors::ease((5. - to.length()) / 1.5) * Actors::ease((PI - yaw.abs()) / 0.4);
            check += (yaw.clamp(-Actors::NECK, Actors::NECK) - check) * visible;
        }
        check += (bearing - check) * back;
        lane + (check - lane) * glance * free
    }

    /// The near arm points into space just after the runner looks back.
    /// Without a state label, require a clear run across or beyond the ball.
    fn call_for_pass(&self, ball: &BallState, position: Vec3) -> f32 {
        let (time, _) = self.check_time();
        if !(0.15..1.15).contains(&time)
            || matches!(self.attitude, Attitude::Alert | Attitude::Resting)
        {
            return 0.;
        }
        let to = (ball.position - position).with_y(0.);
        let range = to.length();
        let toward = to.normalize_or_zero();
        let across = toward.dot(Vec3::new(self.heading.cos(), 0., -self.heading.sin()));
        let open = self.opponent.map_or(1., |marker| {
            Actors::ease((marker.distance(position) - 1.5) / 1.5)
        });
        let approach = self.travel.normalize_or_zero().dot(toward);
        let threshold = if self.attitude == Attitude::Calling {
            0.65
        } else {
            0.25
        };
        let space = Actors::ease((threshold - approach) / 0.4)
            * Actors::ease((self.speed - 1.5) / 1.7)
            * Actors::ease((self.course.y - 0.2) / 0.6)
            * Actors::ease((35. - range) / 10.);
        let pulse = Actors::ease((time - 0.15) / 0.23) * Actors::ease((1.15 - time) / 0.36);
        (across / 0.45).clamp(-1., 1.) * pulse * space * open * self.off_ball(ball, position)
    }

    /// **What a goalkeeper with nothing to do is doing**: urging his back
    /// four up, pointing somebody into position, or standing with his hands
    /// on his hips. See [`Gait::urging`].
    ///
    /// Everything else this rig draws is read off the recording, and this
    /// cannot be — but it also does not need to be. It is gated on his
    /// having nothing else to do at all: the ball is not near his goal, he
    /// is not moving, he has not got it, nothing has just happened. Whatever
    /// he does inside that window is unfalsifiable by the recording, and a
    /// man standing to attention for eighty minutes is the one option that
    /// is definitely wrong.
    ///
    /// **And the same question for the other twenty**, who used to have no
    /// answer at all: an outfielder is still for a tenth of a match and
    /// stood through all of it with his arms at his sides. What he does is
    /// read off what the recording says he is doing ([`Attitude`]) and how
    /// hard he has just been working ([`Self::effort`]): a resting man
    /// puts his hands on his hips, or on his knees if he is blowing; a man
    /// holding a line organises the men beside him; a man making himself
    /// available points where he wants it.
    pub(super) fn gesturing(&self) -> Idle {
        let spare = (1.0 - (self.speed / Actors::MOVING).clamp(0.0, 1.0))
            * (1.0 - self.carry)
            * (1.0 - self.carrying)
            * (1.0 - self.dive)
            * (1.0 - self.reaction)
            * (1.0 - self.despair.max(self.elation))
            * (1.0 - self.kick.map_or(0.0, |kick| kick.blend))
            * f32::from(self.at_attention.is_none())
            // A keeper whose ball is near his goal has something to do; an
            // outfielder who stopped half a second ago is about to.
            * if self.is_goalkeeper {
                1.0 - self.set
            } else {
                let idle = Actors::ease((self.still - Actors::IDLE_ONSET.0) / Actors::IDLE_ONSET.1);
                idle * (1. - Actors::ease(self.ready / 0.26)) * (1. - self.pivot.abs())
            };
        if spare <= 1e-3 {
            return Idle::default();
        }
        // His own place in the cycle. Read off the clock rather than
        // integrated, so a seek lands him wherever the match is rather than
        // resuming a gesture nobody saw begin.
        let phase = (self.clock + Complexion::carriage(self.id) * Actors::GESTURE_CYCLE)
            .rem_euclid(Actors::GESTURE_CYCLE);
        let window = |from: f32, hold: f32| {
            let since = phase - from;
            if !(0.0..hold).contains(&since) {
                return 0.0;
            }
            let ramp = Actors::GESTURE_RAMP;
            Actors::ease((since / ramp).min((hold - since) / ramp).clamp(0.0, 1.0)) * spare
        };
        // Which arm he points with is his, like everything else about him.
        let hand = if Complexion::carriage(self.id) < 0.0 {
            -1.0
        } else {
            1.0
        };
        match (self.is_goalkeeper, self.attitude) {
            (true, _) => Idle::default(),
            (false, Attitude::Resting) => {
                let winded = Actors::ease((self.effort - Actors::WINDED.0) / Actors::WINDED.1);
                let rest = window(0.8, Actors::GESTURE_REST);
                Idle {
                    hands_on_hips: rest * (1.0 - winded),
                    doubled_over: rest * winded,
                    ..Idle::default()
                }
            }
            (false, Attitude::Alert) => Idle {
                pointing: window(5.5, Actors::GESTURE_HOLD) * hand,
                ..Idle::default()
            },
            (false, Attitude::Calling) => Idle {
                pointing: window(2.0, Actors::GESTURE_HOLD) * hand,
                urging: window(8.5, Actors::GESTURE_HOLD),
                ..Idle::default()
            },
            (false, Attitude::Neutral) => Idle {
                hands_on_hips: window(9.8, Actors::GESTURE_STANCE),
                ..Idle::default()
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::players::body::Limb;
    use crate::players::body::skeleton::{glove, step};

    fn runner() -> PlayerActor {
        let mut actor = PlayerActor::new(207, false, true);
        actor.previous = Some(Vec3::ZERO);
        actor.speed = 4.5;
        actor.travel = Vec3::Z * actor.speed;
        actor.supporting = true;
        actor.clock = -4. * Complexion::carriage(actor.id);
        actor
    }

    #[test]
    fn checks_the_marker_then_tracks_an_incoming_pass() {
        for side in [-1., 1.] {
            let mut actor = runner();
            actor.clock += 0.25;
            actor.opponent = Some(Vec3::new(side * 2., 0., -1.));
            let mut ball = BallState {
                position: Vec3::Z * 15.,
                on_pitch: true,
                ..Default::default()
            };
            let glance = Actors::looking(&actor, &ball, Vec3::ZERO, false);
            assert!(glance * side > 0.9);
            actor.look_at(glance, 0., 0., true);
            let pose = actor.gait();
            let chest = |pose| step(Limb::Torso, 0., Vec3::ZERO, pose).rotation * Vec3::Z;
            let facing = chest(Gait { look: 0., ..pose });
            assert!((chest(pose).x - facing.x) * side > 0.12);
            ball.velocity = Vec3::NEG_Z * 16.;
            assert!(Actors::looking(&actor, &ball, Vec3::ZERO, false).abs() < 0.01);
            ball.velocity = Vec3::ZERO;
            actor.clock += 0.5;
            assert_eq!(Actors::looking(&actor, &ball, Vec3::ZERO, false), 0.);
        }
    }

    #[test]
    fn the_near_arm_calls_for_the_pass_then_resumes_its_swing() {
        for side in [-1., 1.] {
            let ball = BallState {
                position: Vec3::new(12. * side, 0., -9.),
                on_pitch: true,
                ..Default::default()
            };
            for fps in [30, 60, 120] {
                let mut actor = runner();
                let dt = 1. / fps as f32;
                let start = actor.clock;
                for frame in 0..2 * fps {
                    actor.clock = start + frame as f32 * dt;
                    actor.phase = frame as f32 * dt * 10.;
                    let look = Actors::looking(&actor, &ball, Vec3::ZERO, false);
                    actor.look_at(look, 0., dt, false);
                    let previous = actor.gesture.pointing;
                    actor.settle_gesture(dt, false, &ball);
                    let pose = actor.gait();
                    assert!((pose.pointing - previous).abs() < 4. * dt);
                    if frame == fps / 3 {
                        assert!(pose.look * side > 0.8);
                        assert!(pose.pointing.abs() < 0.5);
                    }
                    if frame == fps * 3 / 4 {
                        assert!(pose.pointing * side > 0.9);
                        let hand = glove(side, pose);
                        assert!(hand.z > 0.4 && hand.y > 1.45, "{hand:?}");
                        let swing = glove(
                            -side,
                            Gait {
                                pointing: 0.,
                                ..pose
                            },
                        );
                        assert!(glove(-side, pose).distance(swing) < 0.001);
                    }
                }
                assert!(actor.gesture.pointing.abs() < 0.005);
                assert!(actor.look.abs() < 0.25);
            }
        }
    }

    #[test]
    fn only_a_free_supporting_runner_asks_for_a_pass() {
        let ball = BallState {
            position: Vec3::new(12., 0., -9.),
            on_pitch: true,
            ..Default::default()
        };
        let ask = |mut actor: PlayerActor| {
            actor.clock += 0.6;
            actor.settle_gesture(0., true, &ball);
            actor.gesture.pointing
        };
        assert!(ask(runner()) > 0.9);
        for actor in [
            PlayerActor {
                supporting: false,
                ..runner()
            },
            PlayerActor {
                is_goalkeeper: true,
                ..runner()
            },
            PlayerActor {
                opponent: Some(Vec3::X),
                ..runner()
            },
            PlayerActor {
                height: 0.25,
                ..runner()
            },
            PlayerActor {
                carrying: 1.,
                ..runner()
            },
            PlayerActor {
                attitude: Attitude::Alert,
                ..runner()
            },
            PlayerActor {
                elation: 0.5,
                ..runner()
            },
        ] {
            assert_eq!(ask(actor), 0.);
        }
    }

    #[test]
    fn quantisation_at_the_feet_or_directly_behind_cannot_flip_the_neck() {
        let actor = runner();
        for x in [-0.0125, 0.0125] {
            for z in [0., -10.] {
                let ball = BallState {
                    position: Vec3::new(x, 0., z),
                    on_pitch: true,
                    ..Default::default()
                };
                assert!(Actors::looking(&actor, &ball, Vec3::ZERO, false).abs() < 0.01);
            }
        }
    }

    /// A state the engine names for a frame at a time is not one his body
    /// takes up; one it keeps naming is.
    #[test]
    fn a_flickering_state_does_not_move_his_hands() {
        let mut actor = PlayerActor::new(207, false, true);
        let frame = 1.0 / 60.0;
        for step in 0..120 {
            let named = if step % 4 < 2 {
                Attitude::Calling
            } else {
                Attitude::Alert
            };
            actor.hear(named, frame, false);
            assert_eq!(actor.attitude, Attitude::Neutral, "took up a flicker");
        }
        for _ in 0..40 {
            actor.hear(Attitude::Resting, frame, false);
        }
        assert_eq!(actor.attitude, Attitude::Resting);
    }

    /// However suddenly the target moves, his hands ease out of rest and
    /// into the new pose without overshooting it: the rate never jumps
    /// between two frames, which an exponential catch-up (a fifth of a
    /// second's, 5 per second on its first frame) and a switch both do.
    #[test]
    fn a_gesture_eases_on_and_off() {
        let mut actor = PlayerActor::new(207, false, true);
        actor.still = 10.0;
        actor.clock = 9.8 + 1.0 - Complexion::carriage(207) * Actors::GESTURE_CYCLE;
        actor.attitude = Attitude::Neutral;
        let frame = 1.0 / 60.0;
        let mut last = (0.0f32, 0.0f32);
        for step in 0..90 {
            // The window flips shut halfway through: a target that jumps.
            if step == 45 {
                actor.attitude = Attitude::Alert;
            }
            actor.settle_gesture(frame, false, &BallState::default());
            let now = actor.gesture.hands_on_hips;
            let rate = (now - last.0) / frame;
            assert!(
                (rate - last.1).abs() < 2.5,
                "the gesture jolts at frame {step}: {:.1} -> {:.1} per second",
                last.1,
                rate
            );
            assert!((-1e-3..=1.0 + 1e-3).contains(&now), "overshot to {now}");
            last = (now, rate);
        }
    }
}
