//! A header can slow a cross down or turn it back at the same speed.
//! Most clipped recordings have positions only, sampled every 30 ms.
use super::*;
use crate::recording::replay::Sample;

#[derive(Clone, Default)]
pub(super) struct Jump {
    /// Highest lift since takeoff, used to cushion the landing.
    pub apex: f32,
    header: Option<HeaderJump>,
}

impl Jump {
    /// Standing forehead height in metres before individual kit scaling.
    pub(super) const BROW: f32 = 1.76;
}

#[derive(Clone, Copy)]
struct HeaderJump {
    contact: f32,
    apex: f32,
}

impl Actors {
    /// Enough lead to reach the top of a 90 cm jump under gravity. The
    /// actual nod still takes only the normal strike wind-up.
    pub(super) const HEADER_LEAD_MS: f64 = 450.;

    pub(super) fn next_impact(ball: &mut Track, now: f64) -> Option<Contact> {
        let launch = Self::next_launch(ball, now);
        let header = Self::next_header(ball, now);
        match (launch, header) {
            (Some(kick), Some(head)) if kick.delay + 0.03 < head.delay => Some(kick),
            (_, Some(head)) => Some(head),
            (other, None) => other.filter(|c| c.kind != Strike::Head),
        }
    }

    fn next_header(ball: &Track, now: f64) -> Option<Contact> {
        let until = now + Self::HEADER_LEAD_MS;
        let world = |p: Sample| Field::to_world(p.x, p.y, p.z);
        let samples = ball.around(now - Self::PROBE, until);
        for (i, trio) in samples.windows(3).enumerate() {
            let [a, b, c] = [trio[0], trio[1], trio[2]];
            let at = f64::from(b.t);
            if at < now || at > until || b.z <= Self::HEADED || b.z > Self::HEADED_CEILING {
                continue;
            }
            // Exclude clip boundaries, placements and the ground bounce.
            if f64::from(b.t - a.t) != Self::PROBE || f64::from(c.t - b.t) != Self::PROBE {
                continue;
            }
            let point = world(b);
            let rate = 1000. / Self::PROBE as f32;
            let incoming = (point - world(a)) * rate;
            let outgoing = (world(c) - point) * rate;
            let before = incoming.length();
            let after = outgoing.length();
            if before.max(after) > Self::BALL_TELEPORT
                || Self::only_falling(outgoing)
                || Self::near_frame(point)
            {
                continue;
            }
            if after < Self::TOUCHED {
                // A 30 ms sample can straddle the touch and hide most of the
                // incoming pace. Read the last intact interval of the cross.
                if i == 0 || f64::from(a.t - samples[i - 1].t) != Self::PROBE {
                    continue;
                }
                let approach = (world(a) - world(samples[i - 1])) * rate;
                if !Self::knocked_down(approach, incoming, outgoing) {
                    continue;
                }
            } else if (outgoing - incoming).length() < 6.
                || (incoming.dot(outgoing) > 0.9 * before * after
                    && after < before * Self::IMPACT_RATIO)
            {
                continue;
            }
            return Some(Contact {
                at: point,
                velocity: outgoing,
                delay: ((at - now) * 0.001) as f32,
                kind: Strike::Head,
            });
        }
        None
    }

    // A cushioned header leaves at about 1.5 m/s across the grass and
    // 2 m/s downwards. Require the turn on this sample so a slowing cross
    // or the next few samples of an uninterrupted drop cannot trigger it.
    fn knocked_down(approach: Vec3, incoming: Vec3, outgoing: Vec3) -> bool {
        let away = outgoing.with_y(0.);
        approach.length() <= Self::BALL_TELEPORT
            && approach.y < outgoing.y
            && approach.with_y(0.).length() > Self::TOUCHED
            && (outgoing - approach).length() >= 6.
            && (-3.5..-1.).contains(&outgoing.y)
            && (0.9..2.2).contains(&away.length())
            && approach.with_y(0.).dot(away) < 0.
            && incoming.with_y(0.).dot(away) < 0.
    }

    fn near_frame(point: Vec3) -> bool {
        let padding = Self::BALL_RADIUS + Field::POST_RADIUS + 0.15;
        let across = point.z.abs() - Field::PHYSICS_GOAL_HALF_WIDTH;
        let above = point.y - Field::PHYSICS_GOAL_HEIGHT;
        (point.x.abs() - Field::HALF_LENGTH).abs() <= padding
            && across <= padding
            && above <= padding
            && (across.abs() <= padding || above.abs() <= padding)
    }
}

impl PlayerActor {
    /// Some tracks begin a leap on the contact tick. Time that leap to
    /// peak at contact instead. A correctly timed recorded jump takes
    /// precedence, and a keeper's save stays on its own motion track.
    pub(super) fn time_header(&mut self, context: &Animate<'_>, scale: f32) {
        if self.is_goalkeeper || context.playback.seeked || !context.ball.on_pitch {
            self.jump.header = None;
            return;
        }
        if let Some(impact) = context
            .ball
            .impact
            .filter(|i| i.by == self.id && i.contact.kind == Strike::Head)
        {
            let apex = (impact.contact.at.y / scale - Jump::BROW).clamp(0., 0.90);
            let at = context.playback.time_ms + f64::from(impact.contact.delay) * 1000.;
            let recorded = context
                .tracks
                .and_then(|tracks| tracks.players.get(&self.id))
                .and_then(|track| track.position_read(at))
                .map_or(self.height, |p| p[2]);
            self.jump.header = (apex > recorded + 0.08).then_some(HeaderJump {
                contact: self.strike_clock + impact.contact.delay,
                apex,
            });
        } else if self
            .jump
            .header
            .is_some_and(|jump| self.strike_clock < jump.contact - 0.001)
        {
            self.jump.header = None;
        }
        let Some(jump) = self.jump.header else { return };
        let elapsed = self.strike_clock - jump.contact;
        let lift = (jump.apex - 4.905 * elapsed * elapsed).max(0.);
        if elapsed < 0. {
            self.height = self.height.max(lift);
        } else if elapsed > 1.1 || (lift == 0. && self.height <= Actors::AIRBORNE_FEET) {
            self.jump.header = None;
        } else {
            // Do not play the late recorded ascent again on the way down.
            self.height = lift;
        }
    }
}
