use super::keeper::KeeperTracks;
use crate::scene::field::Field;
use glam::Vec3;
use log::error;
use serde::de::{Error as DeError, IgnoredAny, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer};
use serde_json::value::RawValue;
use std::collections::HashMap;
use std::fmt;

/// A sample of one entity's position at one instant, in engine units.
///
/// The recorder writes these as bare JSON arrays — `[t, x, y]` on the ground,
/// `[t, x, y, z]` in the air — so the deserialiser below reads a sequence
/// rather than a struct.
#[derive(Clone, Copy)]
pub struct Sample {
    pub t: u32,
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Sample {
    /// Samples out of the worker's flat quads: `[t, x, y, z]` per sample, in
    /// one `Float32Array` — see the loader's `SEAMSTRESS`, which is what lays
    /// them out that way.
    ///
    /// The timestamp survives the trip through `f32` exactly: a match is under
    /// seven million milliseconds and a float carries integers to sixteen — so
    /// this is a memcpy-shaped read, not a rounding one, and that is the whole
    /// reason the worker can hand samples over as bare floats instead of JSON.
    pub fn from_quads(quads: &[f32]) -> Vec<Sample> {
        quads
            .as_chunks::<4>()
            .0
            .iter()
            .map(|quad| Sample {
                t: quad[0] as u32,
                x: quad[1],
                y: quad[2],
                z: quad[3],
            })
            .collect()
    }

    /// Metres from this sample to `to`. `x`/`y` are engine grid units and `z`
    /// is already metres — the one place in the crate where the two axes
    /// carry different units.
    fn metres_to(self, to: Sample) -> f32 {
        let across = ((to.x - self.x).hypot(to.y - self.y)) * Field::METERS_PER_UNIT;
        across.hypot(to.z - self.z)
    }
}

impl<'de> Deserialize<'de> for Sample {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct SampleVisitor;

        impl<'de> Visitor<'de> for SampleVisitor {
            type Value = Sample;

            fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
                formatter.write_str("a [timestamp, x, y] or [timestamp, x, y, z] array")
            }

            fn visit_seq<A>(self, mut seq: A) -> Result<Sample, A::Error>
            where
                A: SeqAccess<'de>,
            {
                let t: f64 = seq
                    .next_element()?
                    .ok_or_else(|| A::Error::invalid_length(0, &self))?;
                let x: f32 = seq
                    .next_element()?
                    .ok_or_else(|| A::Error::invalid_length(1, &self))?;
                let y: f32 = seq
                    .next_element()?
                    .ok_or_else(|| A::Error::invalid_length(2, &self))?;
                let z: f32 = seq.next_element()?.unwrap_or(0.0);

                // Trailing elements would otherwise fail the whole document.
                while seq.next_element::<IgnoredAny>()?.is_some() {}

                Ok(Sample {
                    t: t as u32,
                    x,
                    y,
                    z,
                })
            }
        }

        deserializer.deserialize_seq(SampleVisitor)
    }
}

/// A recorded event line. Only present when the match was recorded with event
/// tracking on; kept because it is the viewer's only window into *why* the
/// engine did what the positions show.
#[derive(Clone, Deserialize)]
pub struct MatchEvent {
    pub timestamp: u64,
    pub category: String,
    pub description: String,
}

/// A player's state machine entering a new state, recorded as
/// `[timestamp, "Group: StateName"]`. The group prefix is dropped on the way
/// in — on a pitch full of markers only the state name fits.
#[derive(Clone)]
pub struct StateEntry {
    pub t: u32,
    pub name: String,
}

impl<'de> Deserialize<'de> for StateEntry {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct StateVisitor;

        impl<'de> Visitor<'de> for StateVisitor {
            type Value = StateEntry;

            fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
                formatter.write_str("a [timestamp, state] array")
            }

            fn visit_seq<A>(self, mut seq: A) -> Result<StateEntry, A::Error>
            where
                A: SeqAccess<'de>,
            {
                let t: f64 = seq
                    .next_element()?
                    .ok_or_else(|| A::Error::invalid_length(0, &self))?;
                let full: String = seq
                    .next_element()?
                    .ok_or_else(|| A::Error::invalid_length(1, &self))?;
                while seq.next_element::<IgnoredAny>()?.is_some() {}

                let name = match full.split_once(": ") {
                    Some((_, state)) => state.to_string(),
                    None => full,
                };
                Ok(StateEntry { t: t as u32, name })
            }
        }

        deserializer.deserialize_seq(StateVisitor)
    }
}

/// The states one player passed through, in order.
#[derive(Default)]
pub struct StateTrack {
    entries: Vec<StateEntry>,
    cursor: usize,
}

impl StateTrack {
    pub fn merge(&mut self, incoming: Vec<StateEntry>) {
        if incoming.is_empty() {
            return;
        }
        if self.entries.is_empty() {
            self.entries = incoming;
            return;
        }
        self.entries.extend(incoming);
        self.entries.sort_by_key(|entry| entry.t);
        self.cursor = 0;
    }

    /// The state in force at `time_ms` — the last one entered before it.
    pub fn name_at(&mut self, time_ms: f64) -> Option<&str> {
        if self.entries.is_empty() || (self.entries[0].t as f64) > time_ms {
            return None;
        }
        let mut index = self.cursor.min(self.entries.len() - 1);
        if (self.entries[index].t as f64) > time_ms {
            index = 0;
        }
        while index + 1 < self.entries.len() && (self.entries[index + 1].t as f64) <= time_ms {
            index += 1;
        }
        self.cursor = index;
        Some(&self.entries[index].name)
    }
}

#[derive(Clone, Copy, Deserialize)]
pub struct TackleSample {
    pub t: u64,
    pub id: u32,
    pub slide: bool,
}

/// One chunk of a recording as served by `/api/match/{id}/chunk/{n}`, with the
/// players left as they arrived.
///
/// # Why the players are not parsed here
///
/// A chunk is five minutes of twenty-three tracks. ⚠ **1.35 MB on the wire and
/// 4.4 MB in the parser** — the figure this note used to carry was the GZIPPED
/// size, which is what a network tab shows and is not what any of the
/// arithmetic here is about: the transfer is inflated before a byte of it is
/// looked at, and the object graph `JSON.parse` builds out of the inflated
/// document is larger again. It is parsed on the browser's only thread,
/// between two animation frames, with the replay running. `perf` names it as
/// the thing that reads as
/// "laggy" without ever showing up as a low frame rate: not a slow sixtieth of
/// a second, one frame in a thousand that takes half of one.
///
/// So the document is opened in two passes. This one reads the envelope and
/// leaves each player's samples as a [`RawValue`] — bytes serde has confirmed
/// are a well-formed JSON value and has otherwise not looked inside. That costs
/// a scan for the closing bracket, where the full parse costs a number
/// converted and a vector grown for every one of some hundred thousand samples.
/// The second pass is [`Self::open`], and
/// [`crate::recording::loader::ChunkLoader::pump`] runs it a few players at a
/// time against a millisecond budget, so the cost lands as a handful of
/// ordinary frames instead of one stall.
///
/// The ball is deliberately NOT deferred with them. It is one track against
/// twenty-two, the camera follows it, and nothing can be shown until it is
/// there — a chunk whose ball arrives three frames after its envelope is a
/// replay that starts by looking at the centre spot.
#[derive(Deserialize)]
pub struct ChunkPayload {
    #[serde(default)]
    pub ball: Vec<Sample>,
    #[serde(default)]
    pub players: HashMap<u32, Box<RawValue>>,
    #[serde(default)]
    pub events: Vec<MatchEvent>,
    #[serde(default)]
    pub tackles: Vec<TackleSample>,
    #[serde(default)]
    pub states: HashMap<u32, Vec<StateEntry>>,
    #[serde(default, rename = "keeperMotion")]
    pub keeper: Option<Box<RawValue>>,
}

impl ChunkPayload {
    /// Reads one player's samples out of the bytes the envelope kept.
    ///
    /// A malformed track is dropped rather than taken as a malformed chunk:
    /// the other twenty-two are still a replay, where returning an error here
    /// would throw the whole five minutes away over one player.
    pub fn open(samples: &RawValue) -> Vec<Sample> {
        serde_json::from_str::<Vec<Sample>>(samples.get())
            .inspect_err(|error| error!("unreadable player track: {error}"))
            .unwrap_or_default()
    }
}

/// Recording metadata as served by `/api/match/{id}/metadata`.
#[derive(Deserialize)]
pub struct RecordingMetadata {
    pub chunk_count: usize,
    pub chunk_duration_ms: u64,
    #[serde(default)]
    pub total_duration_ms: u64,
    /// The `[start, end]` ranges the recording covers. The game records the
    /// goals and nothing else, so most of a match is a hole; the timeline
    /// greys those out and playback jumps them.
    ///
    /// Absent means the whole match is there — a full recording, or one made
    /// before clipping existed. An empty list is NOT the same thing: it is a
    /// goalless match, where there was nothing to keep.
    #[serde(default)]
    pub segments: Option<Vec<[u64; 2]>>,
}

/// A single entity's samples over the whole match, plus the cursor from the
/// last lookup. Playback walks forward in small steps, so remembering where the
/// previous frame landed turns almost every lookup into a one-step advance.
#[derive(Default)]
pub struct Track {
    samples: Vec<Sample>,
    cursor: usize,
    /// A second cursor, for queries that deliberately run ahead of the
    /// playhead.
    ///
    /// The viewer has to know a kick is coming before it happens — a
    /// footballer takes a backswing, and by the time the ball is moving there
    /// is nothing left to draw but the follow-through. The whole recording is
    /// already in memory, so the answer is simply there to be read; what it
    /// must not do is drag the playback cursor forward and back every frame,
    /// which would turn every one of the tens of thousands of normal lookups
    /// into a binary search.
    lookahead: usize,
}

/// How far past the last (or before the first) sample an entity is still drawn.
///
/// The recorder emits a heartbeat sample every 750 ms for everyone on the
/// pitch, so a gap wider than this means the player really is off — substituted
/// or not yet on. Keep it above that heartbeat or stationary players blink.
const PRESENCE_TOLERANCE_MS: f64 = 1000.0;

/// The recorder's sample period: three 10 ms engine ticks. Restated here
/// because the viewer cannot depend on the engine.
const RECORDER_PERIOD_MS: f64 = 30.0;

/// How far a thing moves from the last sample the recorder wrote of it before
/// it writes another, in metres: 0.3 engine units, height included.
const RECORDER_TOLERANCE_M: f32 = 0.0375;

/// Fastest anything on this pitch can actually travel, in metres per second.
///
/// What makes a jump a teleport is how far the thing went in the time it is
/// drawn moving, not how long the gap between two samples is: a restart lands
/// between two CONSECUTIVE samples 30 ms apart.
///
/// Measured over a real match, and not by counting steps — by asking whether
/// each fast step is part of a FLIGHT or stands alone, which is what separates
/// a struck ball from a placed one. Below 45 m/s the fast steps come in runs:
/// 212 of them in the 38-45 band belong to a flight against 43 that do not.
/// Above 45 that reverses completely — 5 belong to a flight, 270 stand alone,
/// each one a goal kick, a throw-in, a corner, a catch or a block, where the
/// engine puts the ball somewhere rather than moving it there.
///
/// So this is not a guess at how hard a footballer can strike a ball. It is
/// the line the engine's own two behaviours fall either side of.
///
/// Players are cut by the same number with a hundredfold margin: nobody covers
/// ground above 8 m/s, and a substitution or a set-piece placement moves one
/// across the pitch inside a single sample — up to 3,270 m/s of implied pace,
/// which used to be drawn as a man skating the length of the field.
const TELEPORT_SPEED: f32 = 45.0;

/// Animation evidence in world metres/second. It never changes the sampled path.
#[derive(Clone, Copy, Default)]
pub(crate) struct Motion {
    pub velocity: Vec3,
    pub placed: bool,
}

impl Track {
    /// Recorded samples bracketing the interval, including one on each
    /// side for velocity changes. Keep both playback cursors undisturbed.
    pub(crate) fn around(&self, from: f64, until: f64) -> &[Sample] {
        if self.samples.is_empty() || until < from {
            return &[];
        }
        let first = self.locate(from, self.cursor);
        let last = self.locate(until, first);
        &self.samples[first.saturating_sub(1)..(last + 2).min(self.samples.len())]
    }

    /// Read the recorder's placement decisions between drawn frames. A high
    /// playback rate can make a cut look slow when averaged over the frame.
    pub(crate) fn placed_between(&self, from_ms: f64, to_ms: f64) -> bool {
        if self.samples.len() < 2 || to_ms <= from_ms {
            return false;
        }
        let first = self.locate(from_ms, self.cursor);
        let last = self.locate(to_ms, first);
        (first..last).any(|i| {
            let a = self.samples[i];
            let b = self.samples[i + 1];
            b.t > a.t
                && a.metres_to(b) > 0.0
                && Self::travel_ms(a, b, self.samples.get(i + 2).copied()).is_none()
        })
    }

    pub(crate) fn position_read(&self, time_ms: f64) -> Option<[f32; 3]> {
        let mut cursor = self.cursor;
        self.sample(time_ms, &mut cursor)
    }

    /// A time-weighted local velocity, bounded to loaded, contiguous travel.
    /// No cursor is changed: animation must not disturb playback or kick lookahead.
    pub(crate) fn motion_at(&self, time_ms: f64, clip_start: f64, clip_end: f64) -> Motion {
        if self.samples.len() < 2 || time_ms < clip_start || time_ms > clip_end {
            return Motion::default();
        }
        if time_ms > self.samples.last().unwrap().t as f64 {
            return Motion::default();
        }
        let index = self
            .locate(time_ms, self.cursor)
            .min(self.samples.len() - 2);
        let from = self.samples[index];
        let Some(to) = self.samples.get(index + 1).copied() else {
            return Motion::default();
        };
        let over = Self::travel_ms(from, to, self.samples.get(index + 2).copied());
        let Some(over) = over else {
            return Motion {
                placed: true,
                ..Motion::default()
            };
        };
        // A heartbeat followed by a step does not authorize moving early.
        if time_ms < to.t as f64 - over {
            return Motion::default();
        }
        let mut start = (time_ms - 120.0).max(clip_start);
        let mut end = (time_ms + 60.0).min(clip_end);
        // At most 17 intervals, regardless of recording size/density.
        let lo = index.saturating_sub(8);
        let hi = (index + 8).min(self.samples.len() - 2);
        for i in (lo..index).rev() {
            let a = self.samples[i];
            let b = self.samples[i + 1];
            if Self::travel_ms(a, b, self.samples.get(i + 2).copied()).is_none() {
                start = start.max(b.t as f64);
                break;
            }
        }
        for i in index + 1..=hi {
            let a = self.samples[i];
            let b = self.samples[i + 1];
            if Self::travel_ms(a, b, self.samples.get(i + 2).copied()).is_none() {
                end = end.min(a.t as f64);
                break;
            }
        }
        let mut distance = Vec3::ZERO;
        let mut duration = 0.0;
        for i in lo..=hi {
            let a = self.samples[i];
            let b = self.samples[i + 1];
            let Some(over) = Self::travel_ms(a, b, self.samples.get(i + 2).copied()) else {
                continue;
            };
            let begin = (a.t as f64).max(start);
            let finish = (b.t as f64).min(end);
            if finish <= begin {
                continue;
            }
            let depart = b.t as f64 - over;
            let moving = (finish - begin.max(depart)).max(0.0);
            distance += Vec3::new(b.x - a.x, 0.0, b.y - a.y)
                * Field::METERS_PER_UNIT
                * (moving / over) as f32;
            duration += finish - begin;
        }
        Motion {
            velocity: if duration > 0.0 {
                distance * (1000.0 / duration) as f32
            } else {
                Vec3::ZERO
            },
            placed: false,
        }
    }
    /// Fold a chunk's samples in. Chunks normally arrive in playback order, in
    /// which case this is an append; seeking can pull them in out of order, so
    /// fall back to a merge that keeps the timeline sorted.
    pub fn merge(&mut self, incoming: Vec<Sample>) {
        if incoming.is_empty() {
            return;
        }
        if self.samples.is_empty() {
            self.samples = incoming;
            return;
        }
        if incoming[0].t >= self.samples[self.samples.len() - 1].t {
            // ⚠ **Reserved exactly, not grown.** `extend` doubles when it runs
            // out, so a track that took twenty chunks in order ended the match
            // holding about 1.6 times the samples it had — some 40 MiB of
            // slack across a full recording, and on wasm32 a buffer that has
            // been that big once is a page the tab is charged for until it
            // closes. See [`MemoryBill`](crate::app::bill::MemoryBill).
            self.samples.reserve_exact(incoming.len());
            self.samples.extend(incoming);
            return;
        }

        // **Merged in place**, which is what a backward seek deserves.
        //
        // This used to build a third vector the size of both — so a seek back
        // across a full recording briefly held two copies of every track in
        // the match, twenty-two times over, at the one moment the viewer is
        // also asking for four chunks off the network. Appending and sorting
        // holds one buffer and one reservation: the samples are two sorted
        // runs and the sort below is `sort_by_key`, which is a stable merge
        // sort and recognises a run rather than re-comparing its way through
        // it.
        self.samples.reserve_exact(incoming.len());
        self.samples.extend(incoming);
        self.samples.sort_by_key(|sample| sample.t);
        // Both cursors: an out-of-order merge invalidates every index into the
        // old vector, and a stale lookahead is exactly as wrong as a stale
        // playhead.
        self.cursor = 0;
        self.lookahead = 0;
    }

    /// **Keeps only the samples inside one of `spans`**, and puts both cursors
    /// back to the start.
    ///
    /// The cursors are indices into the vector this has just rewritten, so
    /// they mean nothing afterwards — exactly the situation the out-of-order
    /// arm of [`Self::merge`] already resets them for, and exactly as
    /// dangerous: a stale cursor is a lookup that reads somebody else's
    /// position and draws a man standing in the wrong half.
    ///
    /// `shrink_to_fit` after the sweep, because the whole reason this is
    /// called is that the buffer was too big. Retaining in place leaves a
    /// ninety-minute allocation holding fifteen minutes of match, and on
    /// wasm32 the allocator handing pages back to itself is not the browser
    /// handing them back to the operating system — but a buffer that is not
    /// re-grown is a peak that is not re-reached, which is the whole game
    /// here. See [`MemoryBill`](crate::app::bill::MemoryBill).
    pub fn keep_within(&mut self, spans: &[(f64, f64)]) {
        let before = self.samples.len();
        self.samples.retain(|sample| {
            let at = sample.t as f64;
            spans.iter().any(|(from, to)| at >= *from && at < *to)
        });
        if self.samples.len() == before {
            return;
        }
        self.samples.shrink_to_fit();
        self.cursor = 0;
        self.lookahead = 0;
    }

    /// How many samples this track's buffer is holding room for — see
    /// [`ReplayTracks::resident_bytes`], which is the only caller and explains
    /// why it is the capacity rather than the length.
    pub fn capacity(&self) -> usize {
        self.samples.capacity()
    }

    /// Interpolated position at `time_ms`, or `None` when the entity has no
    /// data anywhere near that instant.
    /// When this entity first appears in the recording, or `None` while
    /// nothing of it has been downloaded yet.
    ///
    /// Read by [`crate::players::actors::Actors::take_the_field`] to know when
    /// a man on the bench is about to be needed. `&self` and no cursor: it is
    /// the front of the track, not a lookup into it.
    pub fn opens_at(&self) -> Option<f64> {
        self.samples.first().map(|sample| sample.t as f64)
    }

    pub fn position_at(&mut self, time_ms: f64) -> Option<[f32; 3]> {
        let mut cursor = self.cursor;
        let position = self.sample(time_ms, &mut cursor);
        self.cursor = cursor;
        position
    }

    /// The same, for a time deliberately ahead of the playhead — see
    /// [`Track::lookahead`]. Never `Some` past the end of what has streamed in
    /// yet, which is the honest answer: the future has not arrived.
    pub fn position_ahead(&mut self, time_ms: f64) -> Option<[f32; 3]> {
        let mut cursor = self.lookahead;
        let position = self.sample(time_ms, &mut cursor);
        self.lookahead = cursor;
        position
    }

    /// Loaded time range, excluding the presence tolerance used for drawing.
    /// The next step can anticipate a turn only inside this window.
    pub(crate) fn span(&self) -> Option<(f64, f64)> {
        let first = self.samples.first()?;
        let last = self.samples.last()?;
        Some((first.t as f64, last.t as f64))
    }

    fn sample(&self, time_ms: f64, cursor: &mut usize) -> Option<[f32; 3]> {
        if self.samples.is_empty() {
            return None;
        }

        let first = self.samples[0].t as f64;
        let last = self.samples[self.samples.len() - 1].t as f64;
        if time_ms < first - PRESENCE_TOLERANCE_MS || time_ms > last + PRESENCE_TOLERANCE_MS {
            return None;
        }

        let index = self.locate(time_ms, *cursor);
        *cursor = index;

        let a = self.samples[index];
        if let Some(b) = self.samples.get(index + 1)
            && let Some(over) = Self::travel_ms(a, *b, self.samples.get(index + 2).copied())
        {
            let f = (((time_ms - (b.t as f64 - over)) / over) as f32).clamp(0.0, 1.0);
            return Some([
                a.x + (b.x - a.x) * f,
                a.y + (b.y - a.y) * f,
                a.z + (b.z - a.z) * f,
            ]);
        }
        Some([a.x, a.y, a.z])
    }

    /// **How long the move from one sample to the next is drawn over**,
    /// ending on the later one, or `None` when the engine PUT the thing there.
    ///
    /// One period before `to` the thing was still within the recorder's
    /// tolerance of `from`, or that period would have written a sample. So the
    /// move is steady across the whole gap only while that holds — a jog, a
    /// slow walk. Otherwise it stood at `from` and then moved, as a keeper's
    /// step after a rest or a ball struck from a standstill, and holding the
    /// whole gap drew that as a jump in one frame. The move goes at the pace
    /// `then` shows it carrying on with, because a struck ball leaves at its
    /// flight speed, and never slower than the tolerance allows.
    ///
    /// A cut is drawn as a hold until the playhead passes `to`. Sliding instead
    /// draws a goal kick as the ball flying backwards out of the net at two
    /// hundred metres a second, and then the viewer reads that flight back off
    /// the path and spins the ball like a top.
    fn travel_ms(from: Sample, to: Sample, then: Option<Sample>) -> Option<f64> {
        let span = (to.t as f64) - (from.t as f64);
        if span <= 0.0 {
            return None;
        }
        let travelled = from.metres_to(to);
        let longest = if travelled > RECORDER_TOLERANCE_M {
            RECORDER_PERIOD_MS.min(span) * f64::from(travelled / (travelled - RECORDER_TOLERANCE_M))
        } else {
            span
        };
        let over = if longest < span {
            let carried = then
                .filter(|then| f64::from(then.t - to.t) <= RECORDER_PERIOD_MS)
                .map(|then| to.metres_to(then) / ((then.t - to.t) as f32 / 1000.0))
                .filter(|pace| *pace <= TELEPORT_SPEED)
                .unwrap_or(0.0);
            longest.min(f64::from(travelled / carried) * 1000.0)
        } else {
            span
        };
        (travelled <= TELEPORT_SPEED * (over as f32 / 1000.0)).then_some(over)
    }

    /// Index of the last sample at or before `time_ms`, starting from
    /// whichever cursor the caller is walking.
    fn locate(&self, time_ms: f64, hint: usize) -> usize {
        let len = self.samples.len();
        let hint = hint.min(len - 1);

        // Fast path: playback advances by a sample or two per frame, so the
        // answer is normally the cursor or its immediate successor. Bail out to
        // the binary search once the scan looks like a seek rather than a step.
        if (self.samples[hint].t as f64) <= time_ms {
            let mut i = hint;
            while i + 1 < len && (self.samples[i + 1].t as f64) <= time_ms {
                i += 1;
                if i - hint > 16 {
                    return self.search(time_ms);
                }
            }
            return i;
        }

        self.search(time_ms)
    }

    fn search(&self, time_ms: f64) -> usize {
        let (mut lo, mut hi) = (0usize, self.samples.len() - 1);
        while lo < hi {
            let mid = (lo + hi).div_ceil(2);
            if (self.samples[mid].t as f64) <= time_ms {
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        lo
    }
}

/// Everything streamed out of the recording so far.
#[derive(Default)]
pub struct ReplayTracks {
    pub ball: Track,
    pub players: HashMap<u32, Track>,
    pub states: HashMap<u32, StateTrack>,
    pub keepers: KeeperTracks,
    pub tackles: Vec<TackleSample>,
    pub events: Vec<MatchEvent>,
    /// Index of the first event not yet written to the console.
    pub next_event: usize,
    announced_through: Option<f64>,
}

impl ReplayTracks {
    /// Folds in everything of a chunk that is not a player's samples, and
    /// hands back the players still unread.
    ///
    /// The split is the whole point — see [`ChunkPayload`]. What is taken here
    /// is one track, a handful of state lines and the event log; what is
    /// handed back is the hundred thousand samples that would otherwise stop
    /// the page.
    pub fn absorb(&mut self, chunk: ChunkPayload) -> HashMap<u32, Box<RawValue>> {
        self.absorb_envelope(
            chunk.ball,
            chunk.events,
            chunk.states,
            chunk.keeper,
            chunk.tackles,
        );
        chunk.players
    }

    /// Merge the ball, actions and diagnostics from either parser.
    pub fn absorb_envelope(
        &mut self,
        ball: Vec<Sample>,
        events: Vec<MatchEvent>,
        states: HashMap<u32, Vec<StateEntry>>,
        keeper: Option<Box<RawValue>>,
        tackles: Vec<TackleSample>,
    ) {
        self.keepers.absorb(keeper.as_deref());
        if !tackles.is_empty() {
            self.tackles.extend(tackles);
            self.tackles.sort_unstable_by_key(|s| (s.t, s.id));
            self.tackles.dedup_by_key(|s| (s.t, s.id));
        }
        self.ball.merge(ball);
        for (player_id, entries) in states {
            self.states.entry(player_id).or_default().merge(entries);
        }
        if !events.is_empty() {
            self.events.extend(events);
            self.events.sort_by_key(|event| event.timestamp);
            self.realign_events();
        }
    }

    fn realign_events(&mut self) {
        self.next_event = self.announced_through.map_or(0, |time| {
            self.events
                .partition_point(|event| event.timestamp as f64 <= time)
        });
    }

    pub fn events_at(&mut self, time: f64, seeked: bool) -> &[MatchEvent] {
        let start = self.next_event;
        self.announced_through = Some(time);
        self.realign_events();
        if seeked || start >= self.next_event {
            return &[];
        }
        &self.events[start..self.next_event]
    }

    /// One of those players, read and merged.
    pub fn absorb_player(&mut self, player_id: u32, samples: &RawValue) {
        self.players
            .entry(player_id)
            .or_default()
            .merge(ChunkPayload::open(samples));
    }

    /// The same player arriving off the worker: his samples are already
    /// numbers, laid out four floats to a sample, and reading them is a copy
    /// rather than a parse.
    pub fn absorb_player_quads(&mut self, player_id: u32, quads: &[f32]) {
        self.players
            .entry(player_id)
            .or_default()
            .merge(Sample::from_quads(quads));
    }

    /// **Throws away every sample outside the spans given**, which is what
    /// keeps a full recording from growing to the length of the match.
    ///
    /// The loader owns the policy — see
    /// [`ChunkLoader::evict`](crate::recording::loader::ChunkLoader) — and this
    /// owns the sweep. Spans rather than one window because the exception is
    /// not adjacent to anything: on a goals-only recording the chunk holding
    /// the next clip can be twenty chunks from the playhead and still be the
    /// thing the replay is about to need.
    ///
    /// The ball is swept with the players. It is one track against twenty-two,
    /// but it is the longest one — the ball is on the pitch for the whole
    /// match where a substitute is on for twenty minutes — and leaving it out
    /// would be a leak with a comment over it.
    ///
    /// Events and state lines are NOT swept. They are a handful of entries per
    /// chunk against a hundred thousand samples, the timeline draws the whole
    /// match's worth of them at once, and a seek back over an evicted state
    /// line would leave a player's name plate blank until the chunk came
    /// round again.
    pub fn keep_within(&mut self, spans: &[(f64, f64)]) {
        self.ball.keep_within(spans);
        self.keepers.keep_within(spans);
        for track in self.players.values_mut() {
            track.keep_within(spans);
        }
        let kept = |time: f64| spans.iter().any(|&(from, to)| from <= time && time < to);
        self.states.retain(|_, track| {
            track.entries.retain(|entry| kept(f64::from(entry.t)));
            track.entries.shrink_to_fit();
            track.cursor = 0;
            !track.entries.is_empty()
        });
        self.events.retain(|event| kept(event.timestamp as f64));
        self.tackles.retain(|sample| kept(sample.t as f64));
        self.events.shrink_to_fit();
        self.realign_events();
    }

    /// **What the recording is holding**, in bytes of samples.
    ///
    /// The one entry on the memory bill that is a running level rather than a
    /// total: it grows as chunks land and falls as they are evicted. Counted
    /// off `capacity` rather than `len` deliberately — a `Vec` that grew to
    /// ninety minutes of match and was then swept still owns the buffer, and
    /// what the tab is charged for is the buffer. See
    /// [`MemoryBill`](crate::app::bill::MemoryBill).
    pub fn resident_bytes(&self) -> usize {
        let sample = size_of::<Sample>();
        self.keepers.resident_bytes()
            + self.tackles.capacity() * size_of::<TackleSample>()
            + self.ball.capacity() * sample
            + self
                .players
                .values()
                .map(|track| track.capacity() * sample)
                .sum::<usize>()
    }
}

/// The two-pass read of a chunk, which is the thing standing between a viewer
/// and a third of a second of frozen page — see [`ChunkPayload`].
#[cfg(test)]
mod chunks {
    use super::*;

    const DOCUMENT: &str = r#"{
        "ball": [[0, 1.0, 2.0, 3.0]],
        "players": {
            "7": [[0, 10.0, 0.0], [100, 11.0, 0.5, 1.5]],
            "9": [[0, 20.0, 0.0]]
        },
        "events": [],
        "states": {}
    }"#;

    /// The envelope comes out whole and the players come out unread — which is
    /// the entire trick, so it is worth asserting rather than assuming.
    #[test]
    fn the_envelope_arrives_without_the_players() {
        let chunk: ChunkPayload =
            serde_json::from_slice(DOCUMENT.as_bytes()).expect("the document is well-formed");
        assert_eq!(chunk.ball.len(), 1, "the ball is read with the envelope");
        assert_eq!(chunk.players.len(), 2, "both players are accounted for");

        let mut tracks = ReplayTracks::default();
        let deferred = tracks.absorb(chunk);
        assert_eq!(
            tracks.ball.opens_at(),
            Some(0.0),
            "the ball is on the pitch as soon as the envelope is in"
        );
        assert!(
            tracks.players.is_empty(),
            "nobody's samples were read on the envelope's frame"
        );
        assert_eq!(deferred.len(), 2, "both are handed back to be read later");
    }

    /// …and reading one of them later puts exactly the samples it held onto
    /// the pitch, third component and all.
    #[test]
    fn a_deferred_track_reads_back_whole() {
        let chunk: ChunkPayload =
            serde_json::from_slice(DOCUMENT.as_bytes()).expect("the document is well-formed");
        let mut tracks = ReplayTracks::default();
        let deferred = tracks.absorb(chunk);

        for (id, samples) in &deferred {
            tracks.absorb_player(*id, samples);
        }

        let seven = tracks.players.get_mut(&7).expect("player 7 was read");
        assert_eq!(seven.opens_at(), Some(0.0));
        assert_eq!(
            seven.position_at(100.0),
            Some([11.0, 0.5, 1.5]),
            "a four-element sample keeps its height"
        );
        assert_eq!(
            tracks
                .players
                .get_mut(&9)
                .expect("player 9 was read")
                .position_at(0.0),
            Some([20.0, 0.0, 0.0]),
            "a three-element sample defaults its height to the ground"
        );
    }

    /// One unreadable track must not cost the other twenty-two their chunk.
    #[test]
    fn a_bad_track_is_dropped_rather_than_the_chunk() {
        let raw = serde_json::from_str::<Box<RawValue>>(r#"["nonsense"]"#).expect("valid JSON");
        assert!(ChunkPayload::open(&raw).is_empty());
    }

    /// Nothing downloaded is not the same as never plays, and
    /// `Actors::take_the_field` tells them apart by this.
    #[test]
    fn a_track_with_nothing_in_it_opens_nowhere() {
        assert_eq!(Track::default().opens_at(), None);
    }

    fn samples(times: &[u32]) -> Vec<Sample> {
        times
            .iter()
            .map(|t| Sample {
                t: *t,
                x: *t as f32,
                y: 0.0,
                z: 0.0,
            })
            .collect()
    }

    /// **A chunk arriving out of order still leaves a sorted timeline.**
    ///
    /// The merge is done in place now — appended and sorted rather than
    /// interleaved into a third vector the size of both — which is a memory
    /// change with a correctness surface: every lookup in this file is a
    /// binary search or a cursor step over `samples`, and both need it
    /// ordered.
    #[test]
    fn a_backward_seek_still_leaves_the_timeline_sorted() {
        let mut track = Track::default();
        track.merge(samples(&[600, 700, 800]));
        // …and now the chunk before it, which is what a seek back fetches.
        track.merge(samples(&[100, 200, 300]));

        for step in [100.0f64, 200.0, 300.0, 600.0, 700.0, 800.0] {
            let at = track.position_at(step).expect("a sample at every stamp");
            assert!(
                (at[0] - step as f32).abs() < 1e-3,
                "{step} ms read back as {at:?}"
            );
        }
    }

    /// **The sweep keeps what it is told to and forgets the rest.**
    ///
    /// The thing that was never happening: a session held every chunk it had
    /// ever touched until the tab closed. See
    /// [`ChunkLoader::evict`](crate::recording::loader::ChunkLoader).
    #[test]
    fn a_swept_track_keeps_only_the_spans_it_was_given() {
        let mut track = Track::default();
        track.merge(samples(&[0, 100, 200, 900, 1_000, 5_000]));
        // Walk the cursor out to the far end, so the sweep has something
        // stale to put back.
        assert!(track.position_at(5_000.0).is_some());

        track.keep_within(&[(0.0, 300.0), (4_000.0, 6_000.0)]);

        // Asserted on the stamps rather than through [`Self::position_at`],
        // which is the wrong instrument for this question: a hole in a track
        // is HELD across — the last sample before it answers, by design, so a
        // stationary player does not blink — so a lookup in the middle would
        // come back `Some` whether the sweep had run or not.
        let kept: Vec<u32> = track.samples.iter().map(|sample| sample.t).collect();
        assert_eq!(kept, vec![0, 100, 200, 5_000], "the sweep kept {kept:?}");
        // …and the lookups either side still work off the rewritten vector,
        // which is what resetting the cursors is for.
        assert!(track.position_at(100.0).is_some(), "the near span went");
        assert!(track.position_at(5_000.0).is_some(), "the far span went");
    }

    /// …and a sweep that drops nothing must not disturb the track, because it
    /// runs on an ordinary frame like everything else here.
    #[test]
    fn a_sweep_that_keeps_everything_changes_nothing() {
        let mut track = Track::default();
        track.merge(samples(&[0, 100, 200]));
        track.keep_within(&[(0.0, 1_000.0)]);
        assert!(track.position_at(100.0).is_some());
        assert_eq!(track.span(), Some((0.0, 200.0)));
    }
}

#[cfg(test)]
mod cuts {
    use super::*;

    fn track(rows: &[(u32, f32, f32, f32)]) -> Track {
        let mut track = Track::default();
        track.merge(
            rows.iter()
                .map(|&(t, x, y, z)| Sample { t, x, y, z })
                .collect(),
        );
        track
    }

    /// A ball the engine PUT somewhere is cut to, not flown to.
    ///
    /// Measured off a real recording: a goal kick moves the ball about six
    /// metres between two samples thirty milliseconds apart, which the old
    /// guard — keyed on a 200 ms gap — interpolated into a two-hundred-metre-
    /// a-second flight backwards out of the goal. That is the "ball bounces
    /// off the goal" report.
    #[test]
    fn a_restart_is_cut_to_rather_than_flown_to() {
        // Rolling out over the goal line, then placed on the six-yard line.
        let mut ball = track(&[
            (0, 18.5, 314.7, 0.0),
            (30, 1.9, 317.7, 0.0),
            (60, 49.8, 306.6, 0.0),
        ]);

        // Mid-way through the jump the ball is still where it was, not half a
        // goal kick up the pitch.
        let held = ball.position_at(45.0).expect("a sample");
        assert!(
            (held[0] - 1.9).abs() < 1e-3 && (held[1] - 317.7).abs() < 1e-3,
            "interpolated across a teleport: {held:?}"
        );
        // And it is there the moment the playhead reaches it.
        let arrived = ball.position_at(60.0).expect("a sample");
        assert!((arrived[0] - 49.8).abs() < 1e-3);
    }

    /// The hardest strike a footballer produces is still drawn as travel.
    ///
    /// The two populations do not overlap — real steps stop around 40 m/s and
    /// the placements start above 50 — but a cut that swallowed a shot would
    /// be a worse bug than the one it fixes.
    #[test]
    fn a_hard_shot_is_still_interpolated() {
        // 40 m/s: 320 units of travel per second, 9.6 over a 30 ms step.
        let mut ball = track(&[(0, 400.0, 272.0, 0.5), (30, 409.6, 272.0, 0.5)]);
        let middle = ball.position_at(15.0).expect("a sample");
        assert!(
            (middle[0] - 404.8).abs() < 0.05,
            "a legal shot was cut instead of flown: {middle:?}"
        );
    }

    /// Height counts too: the recorder's vertical axis is already in metres
    /// while the other two are grid units, and a ball dropped eight metres
    /// onto a keeper in one sample is a placement however little ground it
    /// covered.
    #[test]
    fn a_vertical_teleport_is_a_teleport() {
        let mut ball = track(&[(0, 400.0, 272.0, 8.9), (30, 400.4, 272.0, 0.0)]);
        let middle = ball.position_at(15.0).expect("a sample");
        assert!(
            (middle[2] - 8.9).abs() < 1e-3,
            "slid down the drop: {middle:?}"
        );
    }

    /// And a player who is walked across the pitch for a set piece is cut to
    /// as well — 3,270 m/s of implied pace in the same recording.
    #[test]
    fn a_set_piece_placement_does_not_skate() {
        let mut player = track(&[(0, 700.0, 250.0, 0.0), (30, 60.0, 300.0, 0.0)]);
        let middle = player.position_at(15.0).expect("a sample");
        assert!(
            (middle[0] - 700.0).abs() < 1e-3,
            "skated the length of the pitch: {middle:?}"
        );
    }

    fn metres_from(at: [f32; 3], x: f32) -> f32 {
        (at[0] - x).abs() * Field::METERS_PER_UNIT
    }

    /// A keeper who stood 450 ms and then stepped 20 cm stands until the
    /// step and takes it in about a period: neither the whole gap held and
    /// the step jumped in a frame, nor the step smeared across the gap.
    #[test]
    fn a_resting_goalkeeper_steps() {
        let mut keeper = track(&[(0, 20.0, 272.0, 0.0), (450, 21.6, 272.0, 0.0)]);
        let standing = keeper.position_at(390.0).expect("a sample");
        assert_eq!(standing[0], 20.0, "smeared the step across the gap");
        let a_period_before = keeper.position_at(420.0).expect("a sample");
        assert!(
            metres_from(a_period_before, 20.0) <= RECORDER_TOLERANCE_M + 1e-4,
            "left before the recorder says he did: {a_period_before:?}"
        );
        let stepping = keeper.position_at(435.0).expect("a sample");
        assert!(
            stepping[0] > 20.5 && stepping[0] < 21.6,
            "not drawn moving inside the step: {stepping:?}"
        );
    }

    /// A ball that rested 600 ms and was struck at 20 m/s leaves its spot in
    /// the last period, at the pace it flies on at, rather than appearing
    /// 60 cm away.
    #[test]
    fn a_resting_ball_is_struck() {
        let mut ball = track(&[
            (0, 400.0, 272.0, 0.0),
            (600, 404.8, 272.0, 0.0),
            (630, 409.6, 272.0, 0.0),
        ]);
        assert_eq!(ball.position_at(560.0).expect("a sample")[0], 400.0);
        let leaving = ball.position_at(575.0).expect("a sample");
        let gone = ball.position_at(595.0).expect("a sample");
        assert!(
            leaving[0] > 400.0 && gone[0] < 404.8,
            "not drawn leaving its spot: {leaving:?} then {gone:?}"
        );
        let pace = metres_from(gone, leaving[0]) / 0.020;
        assert!((pace - 20.0).abs() < 0.5, "left at {pace} m/s");
    }

    /// Six metres at the end of a long rest is more than anything travels in
    /// a period, so it is a placement: held, then cut.
    #[test]
    fn a_relocation_after_a_long_rest_is_still_a_cut() {
        let mut ball = track(&[(0, 400.0, 272.0, 0.0), (600, 448.0, 272.0, 0.0)]);
        assert_eq!(ball.position_at(595.0).expect("a sample")[0], 400.0);
        assert_eq!(ball.position_at(600.0).expect("a sample")[0], 448.0);
    }

    /// A walk slow enough to be written every 90 ms stays a steady walk, not a
    /// stand and a hop each sample.
    #[test]
    fn a_slow_walk_is_drawn_steady() {
        let mut walker = track(&[
            (0, 100.0, 272.0, 0.0),
            (90, 100.36, 272.0, 0.0),
            (180, 100.72, 272.0, 0.0),
        ]);
        let halfway = walker.position_at(135.0).expect("a sample");
        assert!(
            (halfway[0] - 100.54).abs() < 1e-3,
            "not drawn steady: {halfway:?}"
        );
    }
}
