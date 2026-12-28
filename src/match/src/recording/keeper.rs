//! Version one has self-contained samples and instantaneous contacts.
//! Parsing this optional channel must never reject a ball or player track.
use serde::Deserialize;
use serde_json::from_str;
use serde_json::value::RawValue;
use std::collections::HashMap;
use std::f32::consts::TAU;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize)]
pub enum Intent {
    Set,
    Retreat,
    Approach,
    Backing,
    Distribute,
    Recover,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize)]
pub enum Kind {
    Stand,
    Jump,
    Dive,
    Smother,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize)]
pub enum Outcome {
    Catch,
    Scoop,
    Punch,
    Parry,
    Tip,
    Spill,
    Block,
    Miss,
    Throw,
    Drop,
    Lost,
}

#[derive(Clone, Copy, PartialEq, Debug, Deserialize)]
pub struct Action {
    pub kind: Kind,
    pub start: u32,
    pub push: u32,
    pub meet: u32,
    pub axis: i16,
    pub target: [f32; 3],
    pub side: i8,
    pub launched: bool,
    pub land: Option<u32>,
    pub end: Option<u32>,
}
#[derive(Clone, Copy, PartialEq, Debug, Deserialize)]
pub struct Contact {
    pub result: Outcome,
    pub centre: Option<[f32; 3]>,
}
#[derive(Clone, Copy, PartialEq, Debug, Deserialize)]
struct Cue {
    t: u32,
    order: u8,
    active: bool,
    yaw: i16,
    support: i8,
    intent: Intent,
    action: Option<Action>,
    held: Option<u32>,
    contact: Option<Contact>,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct KeeperFrame {
    pub active: bool,
    pub yaw: f32,
    pub support: f32,
    pub intent: Intent,
    pub action: Option<Action>,
    /// Lean into the last planted stride without starting the recorded flight.
    pub preparation: Option<Action>,
    pub held: Option<u32>,
    pub contact: Option<(u32, Contact)>,
    /// A block off the body can overlap a recorded hand movement.
    pub(crate) hands: Option<(u32, Contact)>,
    pub(crate) block: Option<(u32, Contact)>,
    pub time: f64,
}

#[derive(Deserialize)]
struct Envelope {
    version: u8,
    players: HashMap<String, Box<RawValue>>,
}

#[derive(Deserialize)]
struct Stamp {
    t: u32,
    #[serde(default)]
    order: u8,
}

#[derive(Clone, Copy)]
struct Row {
    t: u32,
    order: u8,
    cue: Option<Cue>,
}

impl Row {
    fn decode(raw: &RawValue) -> Option<Self> {
        let cue = from_str::<Cue>(raw.get()).ok().filter(Cue::valid);
        let Stamp { t, order } = match cue {
            Some(c) => Stamp {
                t: c.t,
                order: c.order,
            },
            None => from_str(raw.get()).ok()?,
        };
        Some(Self { t, order, cue })
    }
}
impl Cue {
    fn valid(&self) -> bool {
        self.yaw.unsigned_abs() <= 3142
            && self.support.unsigned_abs() == 1
            && self.held.is_none_or(|t| t <= self.t)
            && self.action.is_none_or(|a| {
                a.axis.unsigned_abs() <= 3142
                    && a.side.unsigned_abs() == 1
                    && a.start <= self.t
                    && a.start <= a.push
                    && a.push <= a.meet
                    && (!a.launched || a.push <= self.t)
                    && a.land.is_none_or(|land| {
                        a.launched
                            && land >= a.push
                            && land <= self.t
                            && a.end.is_some_and(|end| end >= land)
                    })
                    && Self::point(a.target)
            })
            && self.contact.is_none_or(|c| match c.result {
                Outcome::Miss | Outcome::Lost => c.centre.is_none(),
                _ => c.centre.is_some_and(Self::point),
            })
    }

    fn point([x, y, z]: [f32; 3]) -> bool {
        (-100.0..=940.0).contains(&x) && (-100.0..=645.0).contains(&y) && (-0.2..=10.0).contains(&z)
    }
}

#[derive(Default)]
pub struct KeeperTracks(HashMap<u32, Vec<Row>>);

type TimedContact = Option<(u32, Contact)>;

impl KeeperTracks {
    pub(super) fn absorb(&mut self, raw: Option<&RawValue>) {
        let Some(raw) = raw else { return };
        let Ok(Envelope {
            version: 1,
            players,
        }) = from_str(raw.get())
        else {
            return;
        };
        for (key, raw) in players {
            let Ok(id) = key.parse::<u32>() else { continue };
            let Ok(batch) = from_str::<Vec<Box<RawValue>>>(raw.get()) else {
                continue;
            };
            let rows = self.0.entry(id).or_default();
            rows.extend(batch.iter().filter_map(|row| Row::decode(row)));
            rows.sort_by_key(|r| (r.t, r.order));
            rows.dedup_by_key(|r| (r.t, r.order));
        }
    }

    pub(super) fn keep_within(&mut self, spans: &[(f64, f64)]) {
        self.0.retain(|_, rows| {
            rows.retain(|r| {
                spans
                    .iter()
                    .any(|&(from, to)| from <= r.t as f64 && (r.t as f64) < to)
            });
            rows.shrink_to_fit();
            !rows.is_empty()
        });
        self.0.shrink_to_fit();
    }

    pub(super) fn resident_bytes(&self) -> usize {
        self.0
            .values()
            .map(|rows| rows.capacity() * size_of::<Row>())
            .sum::<usize>()
            + self.0.capacity() * size_of::<(u32, Vec<Row>)>()
    }

    pub fn at(&self, id: u32, time: f64, lo: f64, hi: f64) -> Option<KeeperFrame> {
        let rows = self.0.get(&id)?;
        let n = rows.partition_point(|r| r.t as f64 <= time);
        let c = rows.get(n.checked_sub(1)?)?.cue?;
        if time > hi || (c.t as f64) < lo || (c.active && time - c.t as f64 > 1000.0) {
            return None;
        }
        let mut yaw = f32::from(c.yaw) * 0.001;
        if let Some(next) = rows.get(n).and_then(|r| r.cue)
            && next.active
            && c.active
            && next.t as f64 <= hi
            && next.t - c.t <= 1000
            && next.order != 0
        {
            let delta = f32::from(next.yaw) * 0.001 - yaw;
            let turn = delta - TAU * (delta / TAU).round();
            yaw += turn * ((time - c.t as f64) / (next.t - c.t) as f64) as f32;
        }
        let preparation = if c.active && c.action.is_none() && c.held.is_none() {
            rows[n..]
                .iter()
                .map_while(|r| r.cue)
                .take_while(|q| {
                    q.active
                        && q.order != 0
                        && q.t as f64 <= hi
                        && q.t as f64 - time <= 280.
                        && q.contact.is_none()
                        && q.held.is_none()
                })
                .find_map(|q| q.action)
                .filter(|a| !a.launched && (a.kind == Kind::Stand || a.push as f64 - time <= 150.))
        } else {
            None
        };
        let (contact, hands, block) = Self::nearby(rows, n, c, preparation, time, lo, hi);
        Some(KeeperFrame {
            active: c.active,
            yaw,
            support: c.support as f32,
            intent: c.intent,
            action: c.action,
            preparation,
            held: c.held,
            contact,
            hands,
            block,
            time,
        })
    }

    fn nearby(
        rows: &[Row],
        n: usize,
        c: Cue,
        preparation: Option<Action>,
        time: f64,
        lo: f64,
        hi: f64,
    ) -> (TimedContact, TimedContact, TimedContact) {
        if !c.active {
            return (None, None, None);
        }
        let within = |r: &Row| {
            r.cue.is_some_and(|q| {
                q.active
                    && q.t as f64 >= lo
                    && q.t as f64 <= hi
                    && (q.t as f64 - time).abs() <= 340.0
                    && (q.action.map(|a| a.start) == c.action.map(|a| a.start)
                        // A close shot may be met within a tick of commitment.
                        // Let the hands prepare, keeping the launch on its cue.
                        || q.action.is_some_and(|a| {
                            preparation.is_some_and(|p| p.start == a.start)
                                || (c.action.is_none() && a.kind == Kind::Stand && q.t <= c.t)
                        })
                        || (q.action.is_none()
                            && c.action.and_then(|a| a.end).is_some_and(|end| q.t >= end)))
            })
        };
        let past = rows[..n].iter().rev().take_while(|r| within(r));
        let future = rows[n..].iter().take_while(|r| within(r) && r.order != 0);
        let contacts = past.chain(future).filter_map(|r| {
            let other = r.cue?;
            let hit = other.contact?;
            // While rising, bend into a separate loose-ball pickup. The
            // previous shot still owns the air and the initial landing.
            if c.action.is_some() && other.action.is_none() && hit.result != Outcome::Scoop {
                return None;
            }
            Some((r.t, hit, r.order))
        });
        let contact = contacts
            .clone()
            .min_by(|a, b| {
                (a.0 as f64 - time)
                    .abs()
                    .total_cmp(&(b.0 as f64 - time).abs())
                    // The last event pins the ball when two contacts share
                    // a tick. Use the same one on both sides of that tick.
                    .then_with(|| a.0.cmp(&b.0))
                    .then_with(|| b.2.cmp(&a.2))
            })
            .map(|(t, hit, _)| (t, hit));
        // A ricochet off a knee or chest must not reset the arms in one
        // frame. Keep the primary contact for the body and ball, and use
        // only recorded deflections or gathers to drive the gloves.
        // A missed touch can precede a body block by just one tick.
        // Let the legs brace for the block, then unfold through a gather,
        // without changing which event determines the ball position.
        let block = contact.and_then(|(at, hit)| match hit.result {
            Outcome::Block => Some((at, hit)),
            Outcome::Miss | Outcome::Catch | Outcome::Scoop => contacts
                .clone()
                .filter(|(_, c, _)| c.result == Outcome::Block)
                .filter(|(t, _, _)| match hit.result {
                    Outcome::Miss => *t > at,
                    _ => *t < at,
                })
                .min_by_key(|(t, _, _)| t.abs_diff(at))
                .map(|(t, c, _)| (t, c)),
            _ => None,
        });
        let hands = if let Some((at, hit)) = contact
            && matches!(hit.result, Outcome::Block | Outcome::Miss)
        {
            contacts
                .filter(|(t, hit, _)| {
                    let since = time - f64::from(*t);
                    match hit.result {
                        Outcome::Tip | Outcome::Parry | Outcome::Spill => {
                            *t < at && (0.0..170.0).contains(&since)
                        }
                        Outcome::Scoop | Outcome::Catch => {
                            *t > at && (-280.0..=0.0).contains(&since)
                        }
                        _ => false,
                    }
                })
                .min_by_key(|(t, _, _)| t.abs_diff(time as u32))
                .map(|(t, hit, _)| (t, hit))
        } else {
            contact
        };
        (contact, hands, block)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recording::fixtures::SHOT;
    use crate::recording::replay::{ChunkPayload, ReplayTracks};
    use serde_json::{Value, json, to_string};

    fn absorb(tracks: &mut ReplayTracks, doc: &Value) {
        let chunk: ChunkPayload = from_str(&to_string(doc).unwrap()).unwrap();
        for (id, track) in tracks.absorb(chunk) {
            tracks.absorb_player(id, &track);
        }
    }

    #[test]
    fn keeper_chunks_seek_merge_expire_and_reload_without_repeating_an_impact() {
        let mut earlier: Value = from_str(SHOT).unwrap();
        let mut later = earlier.clone();
        let split = 271130;
        for (d, before) in [(&mut earlier, true), (&mut later, false)] {
            for rows in [
                &["keeperMotion", "players", "200"][..],
                &["players", "200"],
                &["ball"],
            ] {
                let mut v = &mut *d;
                for &field in rows {
                    v = &mut v[field];
                }
                v.as_array_mut().unwrap().retain(|r| {
                    (r["t"].as_u64().or_else(|| r[0].as_u64()).unwrap() < split) == before
                });
            }
        }
        let mut tracks = ReplayTracks::default();
        absorb(&mut tracks, &later);
        let landed = tracks.keepers.at(200, 271400., 0., 300000.).unwrap();
        assert_eq!(landed.action.unwrap().land, Some(split as u32));
        assert_eq!(landed.action.unwrap().start, 270700);
        assert!(tracks.keepers.at(200, 270930., 0., 300000.).is_none());
        absorb(&mut tracks, &earlier);
        let bytes = tracks.resident_bytes();
        let at = |tracks: &ReplayTracks, t| tracks.keepers.at(200, t, 0., 300000.);
        let impact = at(&tracks, 270930.).unwrap();
        assert_eq!(impact.contact.unwrap().1.result, Outcome::Spill);
        let count = tracks.keepers.0[&200].len();
        absorb(&mut tracks, &earlier);
        assert_eq!(count, tracks.keepers.0[&200].len());
        assert_eq!(at(&tracks, 270930.), Some(impact));
        assert_eq!(at(&tracks, 271400.), Some(landed));
        assert!(tracks.keepers.at(200, 270925., 270900., 300000.).is_none());
        tracks.keep_within(&[(271130., 300000.)]);
        assert!(tracks.resident_bytes() < bytes);
        assert!(at(&tracks, 270930.).is_none());
        absorb(&mut tracks, &earlier);
        assert_eq!(at(&tracks, 270930.), Some(impact));
        tracks.keep_within(&[]);
        assert_eq!(tracks.keepers.resident_bytes(), 0);
    }

    #[test]
    fn an_unknown_version_or_bad_action_never_costs_a_player_track() {
        let mut doc: Value = from_str(SHOT).unwrap();
        for bad in [
            Value::Null,
            json!({"version":19,"players":{"200":[]}}),
            json!(false),
        ] {
            let mut tracks = ReplayTracks::default();
            doc["keeperMotion"] = bad;
            absorb(&mut tracks, &doc);
            assert!(tracks.keepers.0.is_empty());
            assert!(tracks.players[&200].position_read(270930.).is_some());
        }
        let mut doc: Value = from_str(SHOT).unwrap();
        doc["keeperMotion"]["players"]["200"][7]["action"]["kind"] = json!("Impossible");
        let mut tracks = ReplayTracks::default();
        absorb(&mut tracks, &doc);
        assert!(tracks.keepers.at(200, 270930., 0., 300000.).is_none());
        assert!(tracks.keepers.at(200, 270920., 0., 300000.).is_some());
        assert!(tracks.keepers.at(200, 271150., 0., 300000.).is_some());
        assert!(tracks.keepers.at(200, 275000., 0., 300000.).is_none());
        assert!(tracks.ball.position_read(270930.).is_some());
    }
}
