//! A live press has to meet a moving opponent. Only the press uses this
//! estimate. Cover, off-ball marking and free balls keep their own targets.
use super::defence::DefensivePlan;
use super::duties::DutyAssigner;
use crate::r#match::engine::context::PenaltyArea;
use crate::r#match::passing::FlankPlay;
use crate::r#match::player::strategies::players::ops::skill_composites as sc;
use crate::r#match::shared_states::{ClosingPoint, MarkEngagement, TackleEngagement};
use crate::r#match::{MatchPlayer, MovementEffort};
use nalgebra::Vector3;
#[cfg(all(test, feature = "match-logs"))]
use std::{env::var_os, sync::OnceLock};

struct Run {
    origin: Vector3<f32>,
    velocity: Vector3<f32>,
    until: u32,
}

impl Run {
    const HORIZON: u32 = 200;
    fn new(carrier: &MatchPlayer, forward: f32, width: f32, height: f32) -> Option<Self> {
        let v = carrier.velocity;
        if v.x * forward <= 0.0 {
            return None;
        }
        let exit = |at: f32, speed: f32, limit: f32| {
            if speed > 0.0 {
                (limit - at) / speed
            } else if speed < 0.0 {
                -at / speed
            } else {
                f32::INFINITY
            }
        };
        let p = carrier.position;
        let ticks = exit(p.x, v.x, width)
            .min(exit(p.y, v.y, height))
            .min(Self::HORIZON as f32);
        Some(Self {
            origin: Vector3::new(p.x, p.y, 0.0),
            velocity: Vector3::new(v.x, v.y, 0.0),
            until: ticks as u32,
        })
    }

    fn arrival(&self, p: &MatchPlayer, wait: u64, minute: u32, grip: f32) -> Option<u32> {
        if p.state.is_committed_action() && !p.state.is_challenging() {
            return None;
        }
        let ready = (u32::from(p.tackle_cooldown) * 2).max(wait as u32);
        if ready > self.until {
            return None;
        }
        let speed = p.max_speed_with_condition_cached();
        let delta = self.origin - p.position;
        // A straight run cannot close more than the combined speeds.
        if delta.norm()
            > TackleEngagement::COMMIT + (self.velocity.norm() + speed) * self.until as f32
        {
            return None;
        }
        let drive = MovementEffort::challenge_budget(p, minute, true) * grip;
        let brake = MovementEffort::challenge_budget(p, minute, false);
        let can_meet = |tick: u32| {
            let time = (tick as f32 - wait as f32).max(0.0);
            let to = delta + self.velocity * tick as f32 - p.velocity * wait as f32;
            let distance = to.norm();
            if distance > speed * time + TackleEngagement::COMMIT {
                return false;
            }
            if distance <= TackleEngagement::COMMIT {
                return true;
            }
            // The outfield ramp changes velocity every second physics
            // tick. Budget the initial turn as well as forward acceleration.
            let axis = to / distance;
            let along = p.velocity.dot(&axis).clamp(-speed, speed);
            let across = (p.velocity - axis * along).norm();
            let turn = 2.0 * across / brake.max(0.001);
            let build = 2.0 * (speed - along) / drive.max(0.001);
            let ramp = turn.max(build).max(0.001);
            let dt = ramp.min(time);
            let travel = along * dt + 0.5 * (speed - along) * dt * dt / ramp + speed * (time - dt);
            distance <= travel + TackleEngagement::COMMIT
        };
        // Include both ends even if the run reaches a touchline between
        // samples. Refine the first crossing to the nearest physics tick.
        let mut tick = ready;
        loop {
            if can_meet(tick) {
                return (tick.saturating_sub(4).max(ready)..=tick).find(|&at| can_meet(at));
            }
            if tick == self.until {
                return None;
            }
            tick = (tick + 5).min(self.until);
        }
    }
}

impl DefensivePlan {
    // The seeded comparison uses separate test processes. Live builds
    // have no switch for changing the assignment or its timing.
    pub(crate) fn distance_control() -> bool {
        #[cfg(all(test, feature = "match-logs"))]
        {
            static CONTROL: OnceLock<bool> = OnceLock::new();
            *CONTROL.get_or_init(|| var_os("OF_CARRY_DISTANCE").is_some())
        }
        #[cfg(not(all(test, feature = "match-logs")))]
        false
    }

    /// Only the first full decision after the new instruction becomes
    /// visible. Repeating the same job does not open this window again.
    pub(crate) fn new_pressure(&self, id: u32, owner: u32, read_tick: u64) -> bool {
        if Self::distance_control() {
            return false;
        }
        self.carrier == Some(owner)
            && read_tick
                .checked_sub(self.press_since)
                .is_some_and(|age| age < 2)
            && self.presser() == Some(id)
    }
}

impl DutyAssigner<'_> {
    // One ordinary plan interval of leeway between feasible arrivals.
    const RETENTION_TICKS: u32 = 25;

    fn contains_run(&self, p: &MatchPlayer, carrier: &MatchPlayer, forward: f32) -> bool {
        let offset = p.position - carrier.position;
        if !p.state.is_challenging() || offset.norm_squared() > TackleEngagement::DISENGAGE.powi(2)
        {
            return false;
        }
        // A wide closer may be cutting out a delivery back into the box.
        // Use the line he actually defends, even while on cooldown.
        let width = self.field.size.width as f32;
        let height = self.field.size.height as f32;
        let goal = Vector3::new(if forward > 0.0 { width } else { 0.0 }, height * 0.5, 0.0);
        let closing = ClosingPoint::new(
            carrier.position,
            carrier.velocity,
            goal,
            carrier.max_speed_with_condition_cached(),
            p.max_speed_with_condition_cached(),
            width,
            height,
        );
        let target = closing.point(
            self.field
                .players
                .iter()
                .filter(|m| {
                    !m.off_pitch
                        && m.team_id == carrier.team_id
                        && m.id != carrier.id
                        && (m.position - goal).norm_squared() <= FlankPlay::BOX_RANGE.powi(2)
                })
                .map(|m| m.position),
        );
        offset.dot(&(target - carrier.position)) > 0.0
            && (p.position - target).norm_squared() <= TackleEngagement::COMMIT.powi(2)
    }

    pub(super) fn meet_run(
        &self,
        carrier: &MatchPlayer,
        unit: &[(u32, Vector3<f32>, bool, bool)],
        previous: DefensivePlan,
    ) -> Option<usize> {
        if DefensivePlan::distance_control() {
            return None;
        }
        let ball = &self.field.ball;
        if ball.controlled_by != Some(carrier.id)
            || ball.restart_in_progress().is_some()
            || ball.kickoff_taker.is_some()
            || ball.held_in_hands
        {
            return None;
        }
        let forward = carrier.side?.forward_dir_x();
        let size = &self.field.size;
        let run = Run::new(carrier, forward, size.width as f32, size.height as f32)?;
        let tick = self.tick;
        let minute = sc::minute_from_ms(tick * 10);
        // A presser on a travelling ball can continue straight onto its
        // receiver. Re-evaluate the path, but do not re-charge the read.
        let incumbent = previous.presser();
        let area = PenaltyArea::on_pitch(size, forward < 0.0);
        let mut best = None;
        for (i, &(id, pos, _, _)) in unit.iter().enumerate() {
            if (pos - run.origin).norm_squared() > Self::PRESS_REACH.powi(2) {
                continue;
            }
            let Some(p) = self.field.get_player(id) else {
                continue;
            };
            let retained = incumbent == Some(id);
            if retained && self.contains_run(p, carrier, forward) {
                return Some(i);
            }
            let already = if retained {
                tick.saturating_sub(previous.press_since)
            } else {
                0
            };
            let wait = if p.state.is_challenging() && retained {
                0
            } else {
                p.adherence.job_latency().saturating_sub(already)
            };
            let Some(at) = run.arrival(p, wait, minute, self.grip) else {
                continue;
            };
            // In a close race avoid pulling a marker off a cutback.
            // Neither preference can reserve the job for an unreachable player.
            let guarding_box = previous
                .mark_of(id)
                .filter(|&man| man != carrier.id)
                .and_then(|man| self.field.get_player(man))
                .is_some_and(|man| {
                    !man.off_pitch
                        && MarkEngagement::box_threat(
                            area,
                            ball.position,
                            man.position,
                            man.velocity,
                        )
                });
            let score = (
                at + (u32::from(!retained) + u32::from(guarding_box)) * Self::RETENTION_TICKS,
                !retained,
                id,
                i,
            );
            if best.is_none_or(|old| score < old) {
                best = Some(score);
            }
        }
        best.map(|(_, _, _, i)| i)
    }
}
