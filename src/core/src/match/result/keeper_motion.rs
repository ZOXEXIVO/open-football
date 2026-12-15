use super::{Quantize, ResultMatchPositionData, ResultPositionDataItem};
use crate::r#match::engine::ball::ball::{Ball, KeeperResult};
use crate::r#match::player::keeper_motion::{KeeperAction, KeeperActionKind, KeeperIntent};
use crate::r#match::{MatchField, MatchPlayer};
use nalgebra::Vector3;
use rustc_hash::FxHashMap;
use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
pub(super) struct KeeperTrack {
    version: u8,
    players: FxHashMap<u32, Vec<Cue>>,
}

/// Each entry is independently seekable. Only the 'contact' field is an
/// instantaneous event. A carry-in at a cut never repeats it.
#[derive(Clone, Copy, Debug, Serialize)]
struct Cue {
    t: u64,
    order: u8,
    active: bool,
    yaw: i16,
    support: i8,
    intent: KeeperIntent,
    #[serde(skip_serializing_if = "Option::is_none")]
    action: Option<Action>,
    #[serde(skip_serializing_if = "Option::is_none")]
    held: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    contact: Option<Contact>,
}

#[derive(Clone, Copy, Debug, Serialize)]
struct Contact {
    result: KeeperResult,
    #[serde(skip_serializing_if = "Option::is_none")]
    centre: Option<[f32; 3]>,
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq)]
struct Action {
    kind: KeeperActionKind,
    start: u64,
    push: u64,
    meet: u64,
    axis: i16,
    target: [f32; 3],
    side: i8,
    launched: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    land: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    end: Option<u64>,
}

impl From<KeeperAction> for Action {
    fn from(a: KeeperAction) -> Self {
        Self {
            kind: a.kind,
            start: a.start,
            push: a.push,
            meet: a.meeting,
            axis: Cue::angle(a.axis),
            target: Quantize::position(a.target).into(),
            side: a.support,
            launched: a.launched,
            land: a.landed,
            end: a.recovered,
        }
    }
}
impl Cue {
    fn angle(v: Vector3<f32>) -> i16 {
        (v.y.atan2(v.x) * 1000.0).round() as i16
    }
    fn push(&mut self, track: &mut Vec<Self>) {
        self.order = track
            .last()
            .filter(|c| c.t == self.t)
            .map_or(1, |c| c.order + 1);
        track.push(*self);
        self.contact = None;
    }
    fn contact(&mut self, track: &mut Vec<Self>, result: KeeperResult, centre: Vector3<f32>) {
        match result {
            KeeperResult::Catch | KeeperResult::Scoop => self.held = Some(self.t),
            KeeperResult::Throw | KeeperResult::Drop | KeeperResult::Lost => self.held = None,
            _ => {}
        }
        let touched = !matches!(result, KeeperResult::Miss | KeeperResult::Lost);
        self.contact = Some(Contact {
            result,
            centre: touched.then(|| Quantize::position(centre).into()),
        });
        self.push(track);
    }
}
impl KeeperTrack {
    pub(super) fn new() -> Self {
        Self {
            version: 1,
            players: FxHashMap::default(),
        }
    }
    pub(super) fn is_empty(&self) -> bool {
        self.players.is_empty()
    }

    pub(super) fn windows(&self, windows: &[(u64, u64)]) -> Self {
        let mut out = Self::new();
        for (&id, track) in &self.players {
            let mut rows = Vec::new();
            for &(start, end) in windows {
                let first = track.partition_point(|c| c.t < start);
                let last = track.partition_point(|c| c.t <= end);
                if first > 0 && track.get(first).is_none_or(|c| c.t != start) {
                    let prev = track[first - 1];
                    if !prev.active || start - prev.t <= 1000 {
                        rows.push(Cue {
                            t: start,
                            order: 0,
                            contact: None,
                            ..prev
                        });
                    }
                }
                rows.extend_from_slice(&track[first..last]);
            }
            if !rows.is_empty() {
                out.players.insert(id, rows);
            }
        }
        out
    }
    fn sample(&mut self, p: &MatchPlayer, t: u64, ball: &Ball) -> Option<Vector3<f32>> {
        let held = ball.held_in_hands && ball.current_owner == Some(p.id);
        let m = p.keeper_motion?;
        let rows = self.players.entry(p.id).or_default();
        let last = rows.last().copied();
        let action = m.action.map(Action::from);
        let mut cue = Cue {
            t,
            order: 1,
            active: true,
            yaw: Cue::angle(m.facing),
            support: m.support,
            intent: m.intent,
            action,
            held: last.and_then(|c| c.held),
            contact: None,
        };
        let boundary = last.is_none_or(|c| !c.active || c.action != action);
        if boundary
            || last.is_some_and(|c| {
                c.support != cue.support
                    || c.intent != cue.intent
                    || c.yaw.abs_diff(cue.yaw) >= 45
                    || t.saturating_sub(c.t) >= 1000
            })
        {
            if let Some(a) = action.filter(|a| a.launched && a.start == t) {
                cue.action = Some(Action {
                    launched: false,
                    ..a
                });
                cue.push(rows);
                cue.action = action;
            }
            cue.push(rows);
        }
        let mut pin = boundary.then_some(ball.position);
        for contact in ball.keeper_contacts.iter().filter(|c| c.id == p.id) {
            cue.contact(rows, contact.result, contact.centre);
            if contact.result != KeeperResult::Miss {
                pin = Some(contact.centre);
            }
        }
        if held != cue.held.is_some() {
            if held {
                cue.held = Some(t);
                cue.push(rows);
            } else {
                cue.contact(rows, KeeperResult::Lost, p.position);
            }
            pin = Some(ball.position);
        }
        pin
    }

    fn retire(&mut self, field: &MatchField, t: u64) {
        for (&id, rows) in &mut self.players {
            if let Some(&last) = rows.last()
                && last.active
                && !field
                    .players
                    .iter()
                    .any(|p| p.id == id && !p.off_pitch && p.keeper_motion.is_some())
            {
                rows.push(Cue {
                    t,
                    order: 1,
                    active: false,
                    held: None,
                    contact: None,
                    action: None,
                    ..last
                });
            }
        }
    }
}

impl ResultMatchPositionData {
    /// Sample after physics and event resolution, before the next tick.
    pub fn capture_keepers(&mut self, field: &MatchField, t: u64) {
        if !self.track_positions {
            return;
        }
        let ball = &field.ball;
        self.keeper_motion.retire(field, t);
        for p in field
            .players
            .iter()
            .filter(|p| !p.off_pitch && p.keeper_motion.is_some())
        {
            if let Some(centre) = self.keeper_motion.sample(p, t, ball) {
                self.pin_keeper(p, t, centre);
            }
        }
    }

    pub(super) fn keeper_windows(&self, lo: u64, hi: u64) -> Vec<(u64, u64)> {
        if self.segments.is_empty() {
            return vec![(lo, hi)];
        }
        self.segments
            .iter()
            .filter_map(|&(start, end)| {
                let from = lo.max(start);
                let until = hi.min(end);
                (from <= until).then_some((from, until))
            })
            .collect()
    }

    fn pin_keeper(&mut self, p: &MatchPlayer, t: u64, centre: Vector3<f32>) {
        let pos = p.recorded_position();
        self.add_player_positions(p.id, t, pos);
        self.add_ball_positions(t, centre);
        let player = ResultPositionDataItem::new(t, Quantize::position(pos));
        let ball = ResultPositionDataItem::new(t, Quantize::position(centre));
        if self.capturing(t) {
            let rows = self.players.entry(p.id).or_default();
            if rows.last().is_none_or(|s| s.timestamp != t) {
                rows.push(player);
            }
            if self.ball.last().is_none_or(|s| s.timestamp != t) {
                self.ball.push(ball);
            }
        } else {
            let rows = self.pending_players.entry(p.id).or_default();
            if rows.back().is_none_or(|s| s.timestamp != t) {
                rows.push_back(player);
            }
            if self.pending_ball.back().is_none_or(|s| s.timestamp != t) {
                self.pending_ball.push_back(ball);
            }
        }
    }
}
