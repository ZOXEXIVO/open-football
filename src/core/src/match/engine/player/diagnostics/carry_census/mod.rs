//! Observe possession independently of whether a player ever starts to press.
//! Clock and velocity use 10 ms ticks and eighths of a metre, as in the field.
//! OF_CARRY_TRACE=start_ms-end_ms selects a bounded detailed replay.
mod response;

use crate::r#match::engine::result::PlayingTime;
use crate::r#match::player::state::PlayerState;
use crate::r#match::player::strategies::players::ops::skill_composites as sc;
use crate::r#match::shared_states::{ClosingPoint, TackleEngagement};
use crate::r#match::{
    DefensiveDuty, MatchContext, MatchField, MatchPlayer, MatchState, MovementEffort,
    StateProcessingContext,
};
use nalgebra::Vector3;
pub use response::{Cause, Counts};
use response::{Defence, Opportunity};
use std::collections::{BTreeMap, VecDeque};
use std::env::var;
use std::fmt::Write;
use std::mem;

type Point = Vector3<f32>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Segment {
    pub defending: u32,
    pub half: u8,
    pub quarter_hour: u64,
    pub wide: bool,
    pub transition: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CarryReport {
    pub segments: BTreeMap<Segment, Counts>,
    pub trace: Vec<String>,
    pub peak_frames: usize,
    pub outside_ticks: u64,
    pub duplicate_ticks: u64,
    pub box_runner_ticks: u64,
    pub exposed_ticks: u64,
    pub handoffs: u64,
    /// A -> B -> A within half a second on the same carry.
    pub quick_reversals: u64,
    pub shots: u64,
    pub goal_side_backs: u64,
}

#[derive(Clone, Copy, Debug)]
struct Decision {
    id: u32,
    owner: u32,
    tick: u64,
    before: PlayerState,
    read: DefensiveDuty,
    allowed: bool,
    request: Option<Point>,
    challenged: bool,
    target: Point,
}

struct Frame {
    tick: u64,
    span: u64,
    owner: u32,
    at: Point,
    direction: f32,
    key: Segment,
    press: Option<u32>,
    saw_owner: bool,
    refreshed: u64,
    players: Vec<Defence>,
    challenged: bool,
}

pub struct CarryCensus {
    pub(crate) refreshed: u64,
    pub(crate) transition: bool,
    decisions: Vec<Decision>,
    frames: VecDeque<Frame>,
    report: CarryReport,
    opportunity: Opportunity,
    pub(crate) trace: Option<(u64, u64)>,
    pub(crate) enabled: bool,
    shot_in_flight: bool,
    handed_from: Option<(u32, u64)>,
}

impl Default for CarryCensus {
    fn default() -> Self {
        let trace = var("OF_CARRY_TRACE").ok().and_then(|range| {
            let (start, end) = range.split_once('-')?;
            Some((start.parse().ok()?, end.parse().ok()?))
        });
        Self {
            refreshed: 0,
            transition: false,
            decisions: Vec::new(),
            frames: VecDeque::new(),
            report: CarryReport::default(),
            opportunity: Opportunity::default(),
            trace,
            enabled: var("OF_CARRY_OFF").is_err(),
            shot_in_flight: false,
            handed_from: None,
        }
    }
}

impl CarryCensus {
    // At most two seconds of future positions for the retrospective check.
    const HORIZON: u64 = 200;
    const STRIDE: u64 = 10;
    const TRACE_LIMIT: usize = 4096;

    pub(crate) fn decision(
        &mut self,
        ctx: &StateProcessingContext,
        before: PlayerState,
        request: Option<Point>,
        challenged: bool,
    ) {
        if !self.enabled {
            return;
        }
        let Some(carrier) = ctx.players().opponents().with_ball().next() else {
            return;
        };
        let p = ctx.player;
        let tick = ctx.context.current_tick();
        // A tackle can end possession during dispatch. Attach contact to
        // the last observed interval while its owner is still known.
        if challenged
            && let Some(last) = self.frames.back_mut()
            && last.owner == carrier.id
        {
            last.challenged = true;
        }
        let decision = Decision {
            id: p.id,
            owner: carrier.id,
            tick,
            before,
            read: ctx.team().my_duty(),
            allowed: TackleEngagement::may_engage_carrier(ctx)
                || (p.tactical_position.current_position.is_defender()
                    && ctx.player().defensive().should_step_up_to_meet_attacker()),
            request,
            challenged,
            target: ClosingPoint::for_carrier(ctx, &carrier),
        };
        if let Some(prev) = self.decisions.iter_mut().find(|d| d.id == p.id) {
            *prev = decision;
        } else {
            self.decisions.push(decision);
        }
    }

    fn carrier<'a>(
        field: &'a MatchField,
        ctx: &MatchContext,
    ) -> Result<&'a MatchPlayer, &'static str> {
        let ball = &field.ball;
        if !ctx.state.match_state.is_timed()
            || ball.playing_time(ctx.current_tick()) != PlayingTime::Live
            || ball.kickoff_taker.is_some()
            || ctx.total_match_time < ctx.dead_ball_until_ms
        {
            return Err("stoppage");
        }
        if ball.cached_shot_target.is_some() {
            return Err("shot");
        }
        let id = ball
            .current_owner
            .filter(|&id| ball.controlled_by == Some(id))
            .ok_or("release")?;
        let p = field.get_player(id).ok_or("left pitch")?;
        if ball.held_in_hands || p.off_pitch || p.tactical_position.current_position.is_goalkeeper()
        {
            return Err("keeper or unavailable");
        }
        Ok(p)
    }

    pub(crate) fn sample(&mut self, field: &MatchField, ctx: &MatchContext) {
        if !self.enabled {
            return;
        }
        self.shot(field);
        let carrier = match Self::carrier(field, ctx) {
            Ok(p) => p,
            Err(reason) => return self.end(reason),
        };
        let tick = ctx.current_tick();
        let key = Segment {
            defending: if carrier.team_id == ctx.field_home_team_id {
                ctx.field_away_team_id
            } else {
                ctx.field_home_team_id
            },
            half: match ctx.state.match_state {
                MatchState::FirstHalf => 1,
                MatchState::SecondHalf => 2,
                MatchState::ExtraTimeFirst => 3,
                _ => 4,
            },
            quarter_hour: tick / 90_000,
            wide: (carrier.position.y / field.size.height as f32 - 0.5).abs() > 0.25,
            transition: self.transition,
        };
        if let Some(last) = self.frames.back()
            && (last.owner != carrier.id
                || last.key.half != key.half
                || last.tick + last.span != tick)
        {
            self.end("owner or period changed");
        }
        let plan = ctx.defence_plan_for_team(key.defending);
        self.coverage(field, ctx, carrier, key, plan.presser());
        if self.tracing(tick) {
            self.trace_tick(field, ctx, carrier, key);
        }
        if let Some(last) = self.frames.back_mut()
            && last.key == key
            && last.refreshed == self.refreshed
            && tick - last.tick < Self::STRIDE
            && !self
                .decisions
                .iter()
                .any(|d| d.tick == tick && d.challenged)
        {
            last.span += 1;
            return;
        }
        if self.frames.is_empty() {
            self.report.segments.entry(key).or_default().carries += 1;
        }
        let minute = sc::minute_from_ms(ctx.total_match_time);
        let players = field
            .players
            .iter()
            .filter(|p| {
                p.team_id == key.defending
                    && !p.off_pitch
                    && !p.tactical_position.current_position.is_goalkeeper()
            })
            .map(|p| {
                let decision = self
                    .decisions
                    .iter()
                    .find(|d| {
                        d.id == p.id && d.owner == carrier.id && tick.saturating_sub(d.tick) <= 1
                    })
                    .copied();
                Defence::new(p, decision, minute, 1.0 + ctx.conditions.acceleration)
            })
            .collect();
        self.frames.push_back(Frame {
            tick,
            span: 1,
            owner: carrier.id,
            at: carrier.position,
            direction: carrier.side.map_or(0.0, |s| s.forward_dir_x()),
            key,
            press: plan.presser(),
            saw_owner: plan.carrier == Some(carrier.id),
            refreshed: self.refreshed,
            players,
            challenged: false,
        });
        self.report.peak_frames = self.report.peak_frames.max(self.frames.len());
        while self
            .frames
            .front()
            .is_some_and(|f| f.tick + Self::HORIZON <= tick)
        {
            self.assess();
        }
    }

    fn tracing(&self, tick: u64) -> bool {
        self.trace
            .is_some_and(|(start, end)| (start..=end).contains(&(tick * 10)))
            && self.report.trace.len() < Self::TRACE_LIMIT
    }

    fn shot(&mut self, field: &MatchField) {
        let ball = &field.ball;
        if !self.shot_in_flight
            && let Some(s) = &ball.cached_shot_target
        {
            self.report.shots += 1;
            self.report.goal_side_backs += field
                .players
                .iter()
                .filter(|p| {
                    !p.off_pitch
                        && p.side == Some(s.defending_side)
                        && p.tactical_position.current_position.is_defender()
                        && (s.struck_from.x - p.position.x) * s.defending_side.forward_dir_x() > 0.0
                })
                .count() as u64;
        }
        self.shot_in_flight = ball.cached_shot_target.is_some();
    }

    fn coverage(
        &mut self,
        field: &MatchField,
        ctx: &MatchContext,
        c: &MatchPlayer,
        key: Segment,
        press: Option<u32>,
    ) {
        if let Some(last) = self.frames.back()
            && last.press != press
        {
            self.report.handoffs += 1;
            if let Some((from, at)) = self.handed_from
                && press == Some(from)
                && ctx.current_tick().saturating_sub(at) <= 50
            {
                self.report.quick_reversals += 1;
            }
            self.handed_from = last
                .press
                .zip(press)
                .map(|(from, _)| (from, ctx.current_tick()));
        }
        let area = ctx.penalty_area(c.side.is_some_and(|s| s.forward_dir_x() < 0.0));
        if !area.contains(&c.position) {
            self.report.outside_ticks += 1;
            let duplicate = field
                .players
                .iter()
                .filter(|p| p.team_id == key.defending && !p.off_pitch && p.state.is_challenging())
                .nth(1)
                .is_some();
            self.report.duplicate_ticks += u64::from(duplicate);
        }
        for runner in field.players.iter().filter(|p| {
            p.team_id == c.team_id && p.id != c.id && !p.off_pitch && area.contains(&p.position)
        }) {
            self.report.box_runner_ticks += 1;
            let covered = field.players.iter().any(|p| {
                p.team_id == key.defending
                    && !p.off_pitch
                    && !p.tactical_position.current_position.is_goalkeeper()
                    && (p.position - runner.position).norm_squared()
                        <= TackleEngagement::DISENGAGE.powi(2)
            });
            self.report.exposed_ticks += u64::from(!covered);
        }
    }

    fn trace_tick(
        &mut self,
        field: &MatchField,
        ctx: &MatchContext,
        c: &MatchPlayer,
        key: Segment,
    ) {
        let tick = ctx.current_tick();
        let plan = ctx.defence_plan_for_team(key.defending);
        let ball = &field.ball;
        let mut line = format!(
            "{}ms {:?} ball={:.2?}/{:.2?} owner={} at={:.2?}/{:.2?} side={:?} plan@{}",
            tick * 10,
            key,
            ball.position,
            ball.velocity,
            c.id,
            c.position,
            c.velocity,
            c.side,
            self.refreshed
        );
        for p in field.players.iter().filter(|p| {
            !p.off_pitch
                && p.team_id == key.defending
                && !p.tactical_position.current_position.is_goalkeeper()
        }) {
            let _ = write!(
                line,
                "\n  {} {:?} at={:.2?} v={:.2?} gap={:.2}m eligible={} cooldown={} job={:?} state={}",
                p.id,
                p.tactical_position.current_position,
                p.position,
                p.velocity,
                (p.position - c.position).xy().norm() / 8.0,
                p.can_play_ball(),
                p.tackle_cooldown,
                plan.duty_of(p.id),
                p.state
            );
            if let Some(d) = self
                .decisions
                .iter()
                .find(|d| d.id == p.id && d.owner == c.id && d.tick == tick)
            {
                let _ = write!(
                    line,
                    " from={} read={:?} allowed={} request={:.2?} target={:.2?} challenge={}",
                    d.before, d.read, d.allowed, d.request, d.target, d.challenged
                );
            } else {
                line.push_str(" continued");
            }
        }
        self.report.trace.push(line);
    }

    pub(crate) fn released(&mut self, id: u32) {
        if self.frames.back().is_some_and(|f| f.owner == id) {
            self.end("control ended");
        }
    }

    pub(crate) fn end(&mut self, reason: &str) {
        let Some(last) = self.frames.back() else {
            return;
        };
        let tick = last.tick + last.span;
        while !self.frames.is_empty() {
            self.assess();
        }
        self.opportunity.close(&mut self.report);
        self.opportunity = Opportunity::default();
        self.handed_from = None;
        if self.tracing(tick) {
            self.report.trace.push(format!("{}ms {reason}", tick * 10));
        }
    }

    pub(crate) fn finish(&mut self) -> CarryReport {
        self.end("finish");
        mem::take(&mut self.report)
    }
}
