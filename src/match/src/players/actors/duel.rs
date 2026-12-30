//! Read both sides of a duel before posing either one. Most recordings have
//! positions only, so containment and shielding must work without state names.
use super::squad::PlayerSlot;
use super::{Actors, Animate, BallState, Complexion, PlayerActor};
use crate::players::body::Duel;
use glam::{Vec2, Vec3};

#[derive(Clone, Copy, Default)]
pub(super) struct Contest {
    // Smooth in world space so turning does not drag the opponent around.
    bearing: Vec2,
    crowd: Vec2,
    shield: f32,
    contain: f32,
    tackle: Option<Tackle>,
}

#[derive(Clone, Copy)]
struct Tackle {
    at: f64,
    foot: f32,
    extend: f32,
    load: f32,
    slide: f32,
}

impl Contest {
    pub(super) fn observe(players: &mut [PlayerSlot], ball: &BallState) {
        let owner = ball.dribbler;
        let team = players
            .iter()
            .find(|p| p.shown && Some(p.actor.id) == owner)
            .map(|p| p.actor.is_home);
        for slot in players.iter_mut() {
            slot.actor.opponent = None;
            slot.actor.supporting =
                team == Some(slot.actor.is_home) && Some(slot.actor.id) != owner;
        }
        let eligible = |slot: &PlayerSlot| {
            slot.shown && !slot.actor.is_goalkeeper && !Actors::off_the_pitch(slot.root.translation)
        };
        for i in 0..players.len() {
            let (left, right) = players.split_at_mut(i);
            let player = &mut right[0];
            if !eligible(player) {
                continue;
            }
            for other in left {
                if player.actor.is_home == other.actor.is_home || !eligible(other) {
                    continue;
                }
                let a = player.root.translation;
                let b = other.root.translation;
                let distance = a.distance_squared(b);
                if distance < 25. {
                    if player
                        .actor
                        .opponent
                        .is_none_or(|p| a.distance_squared(p) > distance)
                    {
                        player.actor.opponent = Some(b);
                    }
                    if other
                        .actor
                        .opponent
                        .is_none_or(|p| b.distance_squared(p) > distance)
                    {
                        other.actor.opponent = Some(a);
                    }
                }
            }
        }
    }

    pub(super) fn pose(self, actor: &PlayerActor, afoot: f32) -> Duel {
        if self.tackle.is_none()
            && self.shield.max(self.contain) < 1e-4
            && self.crowd.length_squared() < 1e-8
        {
            return Duel::default();
        }
        let touch = actor.kick.map_or(0., |kick| {
            kick.blend * Actors::ease((1. - kick.swing.abs()) / 0.62)
        });
        let active = afoot * (1. - touch) * (1. - actor.despair.max(actor.elation));
        let local = |v: Vec2, yaw: f32| Vec2::from_angle(yaw).rotate(v);
        let side = local(self.bearing, actor.heading).x;
        let guard = self.contain * active;
        let shield = self.shield * active;
        let step = self.tackle;
        Duel {
            side,
            jockey: guard * Actors::ease((4.5 - actor.speed) / 2.8),
            shield,
            crowd: local(self.crowd, actor.heading + actor.open) * active,
            foot: step.map_or(0., |t| t.foot),
            extend: step.map_or(0., |t| t.extend) * active,
            load: step.map_or(0., |t| t.load) * active,
            slide: step.map_or(0., |t| t.slide) * active,
        }
    }
}

impl PlayerActor {
    pub(super) fn read_contest(
        &mut self,
        context: &Animate<'_>,
        position: Vec3,
        bounds: (f64, f64),
        reset: bool,
    ) {
        let ball = context.ball;
        if self.is_goalkeeper
            || !ball.on_pitch
            || self.at_attention.is_some()
            || Actors::off_the_pitch(position)
            || ball.held_by.is_some()
        {
            self.contest = Contest::default();
            return;
        }
        let rival = self
            .opponent
            .map(|p| Vec2::new(p.x - position.x, p.z - position.z));
        let distance = rival.map_or(5., Vec2::length);
        let bearing = rival.map_or(Vec2::ZERO, Vec2::normalize_or_zero);
        let range = ball.position.distance(position);
        let grounded = Actors::ease((0.72 - ball.position.y) / 0.42);
        let close = Actors::ease((2.3 - distance) / 1.65) * grounded;
        let mark = Actors::ease((4.8 - distance) / 2.6) * Actors::ease((5. - range) / 2.);
        let own = ball.nearest.is_some_and(|(id, _)| id == self.id);
        let shield = close
            * f32::from(own)
            * Actors::ease((1.35 - range) / 0.65)
            * Actors::ease((Actors::LOOSE - ball.velocity.length()) / 3.);
        let contain = mark * grounded * f32::from(!own && !self.supporting);
        let crowd = bearing * Actors::ease((0.64 - distance) / 0.49);
        let blend = if reset {
            1.
        } else {
            1. - (-context.match_delta / 0.095).exp()
        };
        let tackle = self.tackle(context, bounds, range);
        let duel = &mut self.contest;
        duel.bearing = duel.bearing.lerp(bearing, blend);
        duel.crowd = duel.crowd.lerp(crowd, blend);
        duel.shield += (shield - duel.shield) * blend;
        duel.contain += (contain - duel.contain) * blend;
        duel.tackle = tackle;
    }

    // Older recordings only name successful tackles in the event stream.
    fn attempt(
        &self,
        context: &Animate<'_>,
        bounds: (f64, f64),
        range: f32,
    ) -> Option<(f64, bool)> {
        let tracks = context.tracks?;
        let now = context.playback.time_ms;
        let end = (now + 210.).min(bounds.1);
        let start = (now - 760.).max(bounds.0);
        let index = tracks.tackles.partition_point(|s| (s.t as f64) < start);
        if let Some(sample) = tracks.tackles[index..]
            .iter()
            .take_while(|s| s.t as f64 <= end)
            .find(|s| s.id == self.id && (s.slide || s.t as f64 >= now - 330.))
        {
            return Some((sample.t as f64, sample.slide));
        }
        if range > 2.4 && self.contest.tackle.is_none() {
            return None;
        }
        let events = &tracks.events;
        let start = (now - 330.).max(bounds.0);
        let index = events.partition_point(|e| (e.timestamp as f64) < start);
        let at = events[index..]
            .iter()
            .take_while(|e| e.timestamp as f64 <= end)
            .find(|e| {
                e.category == "player"
                    && e.description
                        .strip_prefix("TacklingBall(")
                        .and_then(|s| s.strip_suffix(')'))
                        .and_then(|s| s.parse().ok())
                        == Some(self.id)
            })?
            .timestamp as f64;
        Some((at, false))
    }

    // Keep the striking foot through recovery even if the ball changes sides.
    fn tackle(&self, context: &Animate<'_>, bounds: (f64, f64), range: f32) -> Option<Tackle> {
        let (at, slide) = self.attempt(context, bounds, range)?;
        let foot = self.contest.tackle.filter(|t| t.at == at).map_or_else(
            || {
                let delta = context.ball.position - self.previous.unwrap_or_default();
                let across = delta.x * self.heading.cos() - delta.z * self.heading.sin();
                if across.abs() < 0.06 {
                    Complexion::footedness(self.id)
                } else {
                    across.signum()
                }
            },
            |t| t.foot,
        );
        let ms = (context.playback.time_ms - at) as f32;
        Some(Tackle {
            at,
            foot,
            slide: f32::from(slide)
                * Actors::ease((ms + 210.) / 210.)
                * Actors::ease((760. - ms) / 580.),
            extend: Actors::ease((ms + 155.) / 155.) * Actors::ease((245. - ms) / 245.),
            load: Actors::ease((ms + 210.) / 175.) * Actors::ease((330. - ms) / 260.),
        })
    }
}
