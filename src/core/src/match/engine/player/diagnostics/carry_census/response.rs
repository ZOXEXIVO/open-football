use super::{
    CarryCensus, CarryReport, Decision, DefensiveDuty, Frame, MatchPlayer, MovementEffort, Point,
    Segment, TackleEngagement,
};
use std::collections::VecDeque;
use std::fmt::Write;

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cause {
    NoAssignment,
    Beaten,
    LateRead,
    Refusal,
    Movement,
    Reaction,
    Closing,
    Contained,
    Challenged,
    Unreachable,
    Uncertain,
}

impl Cause {
    pub const ALL: [Self; 11] = [
        Self::NoAssignment,
        Self::Beaten,
        Self::LateRead,
        Self::Refusal,
        Self::Movement,
        Self::Reaction,
        Self::Closing,
        Self::Contained,
        Self::Challenged,
        Self::Unreachable,
        Self::Uncertain,
    ];
    fn avoidable(self) -> bool {
        matches!(
            self,
            Self::NoAssignment | Self::Beaten | Self::LateRead | Self::Refusal | Self::Movement
        )
    }
    fn effective(self) -> bool {
        matches!(self, Self::Closing | Self::Contained | Self::Challenged)
    }
}

#[derive(Default, Debug, Clone, PartialEq, Eq)]
pub struct Counts {
    pub carries: u64,
    pub advancing: u64,
    pub forward_ticks: u64,
    pub opportunities: u64,
    pub reachable_ticks: u64,
    pub avoidable_ticks: u64,
    pub unanswered: u64,
    pub answered: u64,
    pub response_ticks: u64,
    pub handovers: u64,
    pub by_cause: [u64; Cause::ALL.len()],
    pub episodes: [u64; Cause::ALL.len()],
    pub example_tick: [Option<u64>; Cause::ALL.len()],
    /// Duration, start tick and carrier of the longest avoidable gap.
    pub worst: (u64, u64, u32),
    pub example_handover: Option<u64>,
}

#[derive(Clone, Copy)]
pub(super) struct Defence {
    id: u32,
    at: Point,
    velocity: Point,
    speed: f32,
    accel: f32,
    latency: u64,
    cooldown: u64,
    free: bool,
    engaging: bool,
    decision: Option<Decision>,
}

impl Defence {
    pub(super) fn new(p: &MatchPlayer, decision: Option<Decision>, minute: u32, grip: f32) -> Self {
        Self {
            id: p.id,
            at: p.position,
            velocity: p.velocity,
            speed: p.max_speed_with_condition_cached(),
            accel: MovementEffort::challenge_budget(p, minute, true) * grip * 0.5,
            latency: p.adherence.job_latency(),
            cooldown: u64::from(p.tackle_cooldown) * 2,
            free: p.can_play_ball() && (!p.state.is_committed_action() || p.state.is_challenging()),
            engaging: p.state.is_challenging(),
            decision,
        }
    }

    fn responded(&self, first: &Frame) -> Option<Cause> {
        let d = self.decision?;
        let delta = first.at - self.at;
        if d.challenged && delta.norm() <= TackleEngagement::DISENGAGE {
            return Some(Cause::Challenged);
        }
        // A jockey can hold the delivery line through the release band
        // while a challenge is on cooldown. A trailer cannot.
        let holding = self.engaging
            && delta.norm() <= TackleEngagement::DISENGAGE
            && (self.at - first.at).dot(&(d.target - first.at)) > 0.0;
        if (holding || ((d.allowed || self.engaging) && delta.norm() <= TackleEngagement::COMMIT))
            && (self.at - d.target).norm() <= TackleEngagement::COMMIT
        {
            return Some(Cause::Contained);
        }
        None
    }

    // Independent check on the OBSERVED path. Integrate the available
    // distance along the bearing to each sample after the reaction delay.
    fn meeting(&self, frames: &VecDeque<Frame>) -> Option<u64> {
        if !self.free || self.speed <= 0.0 {
            return None;
        }
        let first = &frames[0];
        let wait = if self.decision.is_some_and(|d| d.allowed) {
            0
        } else {
            self.latency
        };
        let acceleration = self.accel.max(0.0001);
        for f in frames.iter().skip(1) {
            let time = f.tick - first.tick;
            if time <= wait || time > CarryCensus::HORIZON || time < self.cooldown {
                continue;
            }
            let t = (time - wait) as f32;
            let offset = f.at - self.at - self.velocity * wait as f32;
            let dist = offset.norm();
            if dist > self.speed * t + TackleEngagement::COMMIT {
                continue;
            }
            let along = (self.velocity.dot(&offset) / dist.max(0.001)).min(self.speed);
            let ramp = ((self.speed - along) / acceleration).min(t);
            let travel =
                along.mul_add(ramp, 0.5 * acceleration * ramp * ramp) + self.speed * (t - ramp);
            if dist <= travel + TackleEngagement::COMMIT {
                return Some(f.tick);
            }
        }
        None
    }
}

#[derive(Default)]
pub(super) struct Opportunity {
    first: Option<(Segment, u64)>,
    advanced: bool,
    answered: bool,
    gap: u64,
    last: Option<Cause>,
    previous_press: Option<u32>,
    assigned_at: u64,
    changed: bool,
    refreshed: bool,
    started: u64,
}

impl Opportunity {
    pub(super) fn close(&mut self, report: &mut CarryReport) {
        if let Some((key, _)) = self.first.take()
            && !self.answered
        {
            report.segments.entry(key).or_default().unanswered += 1;
        }
        self.answered = false;
        self.gap = 0;
        self.last = None;
    }

    fn note(&mut self, report: &mut CarryReport, frame: &Frame, cause: Cause) {
        let key = frame.key;
        let exposed = !matches!(cause, Cause::Unreachable | Cause::Uncertain);
        if (!exposed || (self.answered && cause.avoidable())) && self.first.is_some() {
            self.close(report);
        }
        let counts = report.segments.entry(key).or_default();
        counts.advancing += u64::from(!self.advanced);
        self.advanced = true;
        counts.forward_ticks += frame.span;
        counts.by_cause[cause as usize] += frame.span;
        counts.episodes[cause as usize] += u64::from(self.last != Some(cause));
        counts.example_tick[cause as usize].get_or_insert(frame.tick);
        self.last = Some(cause);
        if !exposed {
            return;
        }
        counts.reachable_ticks += frame.span;
        if self.first.is_none() {
            counts.opportunities += 1;
            self.first = Some((key, frame.tick));
        }
        if cause.avoidable() {
            counts.avoidable_ticks += frame.span;
            self.gap += frame.span;
            if self.gap > counts.worst.0 {
                counts.worst = (self.gap, frame.tick + frame.span - self.gap, frame.owner);
            }
        } else {
            self.gap = 0;
        }
        if cause.effective() {
            if self.changed {
                counts.handovers += 1;
                counts.example_handover = Some(frame.tick);
                self.changed = false;
            }
            if !self.answered
                && let Some((start, tick)) = self.first
            {
                let origin = report.segments.entry(start).or_default();
                origin.answered += 1;
                origin.response_ticks += frame.tick - tick;
                self.answered = true;
            }
        }
    }

    fn plan(&mut self, frame: &Frame) {
        if self.started == 0 {
            self.started = frame.tick;
        }
        // A ball can be claimed after this tick's assignment pass.
        // The plan for the free ball cannot have seen this run yet.
        self.refreshed |=
            frame.refreshed > self.started || (frame.refreshed == self.started && frame.saw_owner);
        if self.previous_press != frame.press {
            self.changed = self.previous_press.is_some() && frame.press.is_some();
            self.previous_press = frame.press;
            self.assigned_at = frame.refreshed;
        }
    }

    fn classify(&self, frames: &VecDeque<Frame>, arrivals: &[(u32, u64)]) -> Cause {
        let first = &frames[0];
        if first.challenged {
            return Cause::Challenged;
        }
        if let Some(cause) = first.players.iter().find_map(|p| p.responded(first)) {
            return cause;
        }
        let Some(next) = frames.get(1) else {
            return Cause::Uncertain;
        };
        // Compare displacement over several decisions to a fixed future point.
        let check = frames
            .iter()
            .find(|f| f.tick >= first.tick + 10)
            .unwrap_or(next);
        for &(id, at) in arrivals {
            let p = first.players.iter().find(|p| p.id == id).unwrap();
            let Some(moved) = check.players.iter().find(|q| q.id == id) else {
                continue;
            };
            let target = frames.iter().find(|f| f.tick == at).unwrap().at;
            let collecting = p
                .decision
                .is_some_and(|d| d.allowed && d.before.is_take_ball());
            if (p.engaging || collecting)
                && (moved.at - target).norm() + 0.01 < (p.at - target).norm()
            {
                return Cause::Closing;
            }
        }
        if frames.back().unwrap().tick - first.tick < 20 {
            return Cause::Uncertain;
        }
        if arrivals.is_empty() {
            return Cause::Unreachable;
        }
        if !self.refreshed {
            return Cause::Reaction;
        }
        // Do not charge a missed meeting that only became possible
        // after an abrupt change of course in the recorded future.
        let earliest = arrivals.iter().map(|&(_, at)| at).min().unwrap();
        let heading = next.at - first.at;
        let mut previous = next;
        for sample in frames.iter().skip(2).take_while(|f| f.tick <= earliest) {
            let step = sample.at - previous.at;
            if step.dot(&heading) < 0.5 * step.norm() * heading.norm() {
                return Cause::Uncertain;
            }
            previous = sample;
        }
        let Some(id) = first.press else {
            return Cause::NoAssignment;
        };
        if !arrivals.iter().any(|&(p, _)| p == id) {
            return Cause::Beaten;
        }
        let p = first.players.iter().find(|p| p.id == id).unwrap();
        let age = first.tick.saturating_sub(self.assigned_at);
        if age <= p.latency + 2 {
            return Cause::Reaction;
        }
        let Some(d) = p.decision else {
            return Cause::Uncertain;
        };
        if d.read != DefensiveDuty::Press {
            return Cause::LateRead;
        }
        if !p.engaging {
            return Cause::Refusal;
        }
        if age <= p.latency + 25 || !d.before.is_challenging() {
            return Cause::Reaction;
        }
        Cause::Movement
    }
}

impl CarryCensus {
    pub(super) fn assess(&mut self) {
        let frame = &self.frames[0];
        self.opportunity.plan(frame);
        let Some(next) = self.frames.get(1) else {
            if frame.challenged && self.opportunity.advanced {
                self.opportunity
                    .note(&mut self.report, frame, Cause::Challenged);
            }
            self.frames.pop_front();
            return;
        };
        let progress = (next.at.x - frame.at.x) * frame.direction;
        if progress <= 0.0 {
            self.opportunity.close(&mut self.report);
            self.frames.pop_front();
            return;
        }
        let mut arrivals = Vec::new();
        for p in &frame.players {
            if let Some(tick) = p.meeting(&self.frames) {
                arrivals.push((p.id, tick));
            }
        }
        let cause = self.opportunity.classify(&self.frames, &arrivals);
        self.opportunity.note(&mut self.report, frame, cause);
        if self.tracing(frame.tick) {
            let mut line = format!("{}ms {:?} arrival ticks", frame.tick * 10, cause);
            for (id, at) in arrivals {
                let _ = write!(line, " {id}@{at}");
            }
            self.report.trace.push(line);
        }
        self.frames.pop_front();
    }
}
