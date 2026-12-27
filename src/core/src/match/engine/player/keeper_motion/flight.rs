//! A decision fixes the meeting point. Only the supporting foot can change
//! the horizontal velocity. A light tick can be the tick of takeoff.
use super::{KeeperIntent, KeeperMotion, LowInterception};
use crate::club::player::skills::GoalkeeperSpeedContext;
use crate::r#match::engine::ball::ball::GRAVITY_PER_TICK;
use crate::r#match::goalkeepers::states::shared::{
    KeeperAerialClaim, KeeperShotDive, KeeperShotReaction,
};
use crate::r#match::goalkeepers::states::state::GoalkeeperState;
use crate::r#match::player::state::PlayerState;
use crate::r#match::player::strategies::players::ops::goalkeeper_skill::GoalkeeperSkillProfile;
use crate::r#match::player::transition::TransitionSource;
use crate::r#match::shared_states::ChallengeKind;
use crate::r#match::{MatchPlayer, StateProcessingContext};
use nalgebra::Vector3;

use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum KeeperActionKind {
    Stand,
    Jump,
    Dive,
    Smother,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct CarrierChallenge {
    pub id: u32,
    pub since: Option<u64>,
    pub previous_gap: Vector3<f32>,
    pub spent: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KeeperAction {
    pub kind: KeeperActionKind,
    pub start: u64,
    pub push: u64,
    pub meeting: u64,
    pub target: Vector3<f32>,
    pub axis: Vector3<f32>,
    pub support: i8,
    /// A carrier challenge stays distinct from a loose collection through landing.
    pub(crate) challenge: Option<CarrierChallenge>,
    pub launched: bool,
    pub landed: Option<u64>,
    pub recovered: Option<u64>,
    rise: f32,
}

impl KeeperAction {
    /// Fraction of the push now supported by the extended side of the body.
    /// The flight clock is in physics milliseconds, including light ticks.
    pub fn extension(self, now: u64) -> f32 {
        if !self.launched || !self.goes_down() {
            return 0.0;
        }
        if let (Some(land), Some(end)) = (self.landed, self.recovered) {
            let rise = (end - land).min(320);
            return (end.saturating_sub(now) as f32 / rise.max(1) as f32).min(1.0);
        }
        let length = self.meeting.saturating_sub(self.push).clamp(60, 220);
        (now.saturating_sub(self.push) as f32 / length as f32).min(1.0)
    }

    pub fn goes_down(self) -> bool {
        matches!(
            self.kind,
            KeeperActionKind::Dive | KeeperActionKind::Smother
        )
    }

    pub fn flying(self) -> bool {
        self.launched && self.landed.is_none()
    }

    fn interception(ctx: &StateProcessingContext) -> Option<(KeeperActionKind, Vector3<f32>, f32)> {
        let ball = &ctx.tick_context.positions.ball;
        let p = ctx.player;
        match p.state {
            PlayerState::Goalkeeper(GoalkeeperState::Jumping | GoalkeeperState::Catching)
                if p.claim_intent.is_some() =>
            {
                let claim = KeeperAerialClaim::assess(ctx)?;
                let mut target = claim.meeting_point;
                target.z = claim.height;
                let kind = if claim.standing {
                    KeeperActionKind::Stand
                } else {
                    KeeperActionKind::Jump
                };
                Some((kind, target, claim.ticks))
            }
            PlayerState::Goalkeeper(GoalkeeperState::Diving) => {
                let shot = ctx.tick_context.ball.cached_shot_target.as_ref()?;
                let ticks = if ball.velocity.x.abs() > 0.05 {
                    (p.position.x - ball.position.x) / ball.velocity.x
                } else {
                    KeeperShotReaction::ticks_left(ctx)
                }
                .clamp(1.0, 100.0);
                let mut target = KeeperShotDive::crossing_at(
                    p.position.x,
                    shot.struck_from,
                    ctx.ball().direction_to_own_goal().x,
                    KeeperShotDive::aim_y(ctx, shot),
                );
                if let Some(aim) = p.dive_aim {
                    // A penalty guess is a lateral destination for the
                    // hips, independent of the ball's path to the line.
                    target.y = aim;
                } else {
                    // Update the original read once, at commitment. A slower
                    // reaction alone cannot make him an expert at tracking.
                    let read = GoalkeeperSkillProfile::from_ctx(ctx)
                        .positioning
                        .clamp(0.0, 1.0);
                    let seen = KeeperShotReaction::since_strike(ctx);
                    let weight = read * KeeperShotReaction::confidence(seen / (seen + ticks), read);
                    let observed = ball.position.y + ball.velocity.y * ticks;
                    target.y += (observed - target.y) * weight;
                }
                target.z = (ball.position.z + ball.velocity.z * ticks
                    - 0.5 * GRAVITY_PER_TICK * ticks * ticks)
                    .max(0.11);
                Some((KeeperActionKind::Dive, target, ticks))
            }
            _ => None,
        }
    }

    pub(crate) fn plan(
        ctx: &StateProcessingContext,
        kind: KeeperActionKind,
        target: Vector3<f32>,
        ticks: f32,
    ) -> Self {
        let player = ctx.player;
        let start = ctx.context.total_match_time;
        let motion = player.keeper_motion.expect("active keeper");
        let delta = KeeperMotion::flat(target - player.position);
        let axis = delta.try_normalize(0.01).unwrap_or(motion.facing);
        let across = motion.facing.x * axis.y - motion.facing.y * axis.x;
        let support = if across.abs() < 0.05 {
            motion.support
        } else if across > 0.0 {
            1
        } else {
            -1
        };
        let spring = ((player.skills.physical.jumping - 1.0) / 19.0).clamp(0.0, 1.0);
        let apex = match kind {
            KeeperActionKind::Stand => 0.0,
            KeeperActionKind::Jump => (target.z - 2.0).clamp(
                0.12,
                KeeperAerialClaim::spring(player.skills.physical.jumping),
            ),
            KeeperActionKind::Dive => {
                0.12 + spring * 0.08 + (target.z / 2.44).clamp(0.0, 1.0) * (0.12 + spring * 0.30)
            }
            KeeperActionKind::Smother => Self::LOW_APEX,
        };
        let duration = ticks.round().max(1.0) as u64;
        let rise = (2.0 * GRAVITY_PER_TICK * apex).sqrt();
        let to_peak = (rise / GRAVITY_PER_TICK).round() as u64;
        let load = match kind {
            KeeperActionKind::Stand | KeeperActionKind::Smother => 0,
            KeeperActionKind::Jump => duration.saturating_sub(to_peak + 3).max(1),
            KeeperActionKind::Dive => {
                let cap = player.skills.goalkeeper_max_speed(
                    player.player_attributes.condition,
                    GoalkeeperSpeedContext::Dive,
                );
                let travel = ((delta.norm() - Self::dive_lead(player)).max(0.) / cap.max(0.01))
                    .ceil() as u64;
                duration.saturating_sub(to_peak.max(travel)).clamp(1, 7)
            }
        }
        .min(duration - 1);
        Self {
            kind,
            start,
            push: start + load * 10,
            meeting: start + duration * 10,
            target,
            axis,
            support,
            challenge: None,
            launched: false,
            landed: None,
            recovered: None,
            rise,
        }
    }

    // Centre the shoulder on the line of the shot, leaving the forearm
    // free to adjust to the ball's height and curl.
    pub(super) const LOW_APEX: f32 = 0.035;
    const DIVE_LEAD: f32 = 3.0;

    fn dive_lead(player: &MatchPlayer) -> f32 {
        // Only a shot aimed at the hands needs the shoulder offset.
        if player.dive_aim.is_some() {
            0.0
        } else {
            Self::DIVE_LEAD
        }
    }

    pub(super) fn takeoff(&self, player: &MatchPlayer, now: u64) -> Vector3<f32> {
        let delta = KeeperMotion::flat(self.target - player.position);
        let ticks = (self.meeting.saturating_sub(now) as f32 * 0.1).max(1.0);
        let reach = match self.kind {
            KeeperActionKind::Jump => 1.0,
            KeeperActionKind::Smother => 6.0,
            KeeperActionKind::Dive => Self::dive_lead(player),
            KeeperActionKind::Stand => return player.velocity,
        };
        let band = if self.goes_down() {
            GoalkeeperSpeedContext::Dive
        } else {
            GoalkeeperSpeedContext::Explosive
        };
        let cap = player
            .skills
            .goalkeeper_max_speed(player.player_attributes.condition, band);
        let wanted = self.axis * ((delta.dot(&self.axis) - reach).max(0.0) / ticks);
        let impulse = (wanted - player.velocity).cap_magnitude(cap);
        (player.velocity + impulse).cap_magnitude(cap)
    }

    fn launch(&mut self, player: &mut MatchPlayer, now: u64) {
        player.velocity = self.takeoff(player, now);
        // A readiness hop can transfer into the first push. No new vertical
        // origin and no second push once an action is in flight.
        player.vertical_speed = self.rise;
        player.hop_apex = 0.0;
        self.launched = true;
    }
}

impl KeeperMotion {
    pub(crate) fn commit(&mut self, ctx: &StateProcessingContext, low: Option<&LowInterception>) {
        self.now = ctx.context.total_match_time;
        if self.action.is_some_and(|a| {
            a.kind != KeeperActionKind::Stand && a.recovered.is_none_or(|end| end > self.now)
        }) {
            return;
        }
        let action = if let Some(low) = low.filter(|_| {
            ctx.player.state == PlayerState::Goalkeeper(GoalkeeperState::Diving)
                && ctx.tick_context.ball.cached_shot_target.is_none()
        }) {
            let mut action =
                KeeperAction::plan(ctx, KeeperActionKind::Smother, low.target, low.ticks);
            action.challenge = low.carrier.map(|id| CarrierChallenge {
                id,
                since: ctx.tick_context.ball.carry_since,
                previous_gap: ctx.tick_context.positions.ball.position - ctx.player.position,
                spent: false,
            });
            action
        } else {
            let Some((kind, target, ticks)) = KeeperAction::interception(ctx) else {
                return;
            };
            KeeperAction::plan(ctx, kind, target, ticks)
        };
        self.support = action.support;
        self.action = Some(action);
    }

    pub(crate) fn loading(&self) -> bool {
        self.action
            .is_some_and(|a| !a.launched && a.kind != KeeperActionKind::Stand)
    }

    pub(crate) fn integrate(&mut self, player: &mut MatchPlayer) {
        if let Some(action) = &mut self.action {
            if action.recovered.is_some_and(|end| self.now >= end)
                || (action.kind == KeeperActionKind::Stand && self.now > action.meeting + 120)
            {
                self.action = None;
            } else if action.flying() {
                return;
            } else if action.kind != KeeperActionKind::Stand
                && !action.launched
                && self.now >= action.push
            {
                action.launch(player, self.now);
                return;
            }
        }
        player.velocity = self.advance(player);
    }

    pub(crate) fn finish_step(&mut self, player: &mut MatchPlayer) {
        let now = self.now;
        self.now += 10;
        let Some(action) = &mut self.action else {
            return;
        };
        if !action.flying() || player.is_airborne() {
            return;
        }
        action.landed = Some(now);
        self.request = None;
        if action.goes_down() {
            let physical = &player.skills.physical;
            let ticks = ChallengeKind::Dive.recovery_ticks(physical.agility, physical.balance);
            action.recovered = Some(now + 20 * ticks);
            player.velocity = player.velocity.cap_magnitude(0.12);
            self.intent = KeeperIntent::Recover;
            if player.can_play_ball() {
                player.transition_to(
                    PlayerState::Goalkeeper(GoalkeeperState::GettingUp),
                    TransitionSource::Handler,
                );
            }
        } else {
            action.recovered = Some(now + 140);
            player.velocity = player.velocity.cap_magnitude(Self::SET);
        }
    }
}
