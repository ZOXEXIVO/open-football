//! Bounded streaming state for one replay. Both transports feed the same
//! queue. The clock and samples therefore share one view of which time
//! ranges have arrived.

use super::playback::{Playback, RecordedSpans};
use super::replay::{
    ChunkPayload, MatchEvent, RecordingMetadata, ReplayTracks, Sample, StateEntry, TackleSample,
};
use serde_json::value::RawValue;
use std::collections::{HashMap, HashSet, VecDeque};
use web_time::Instant;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Request {
    Metadata,
    Chunk(usize),
}

pub(super) enum Delivery {
    Metadata(RecordingMetadata),
    /// The recording is not on disk yet — the match may still be simulating.
    MetadataMissing,
    /// A chunk parsed on this thread — the fallback path, for the machine
    /// whose page will not grant a worker.
    Chunk(usize, ChunkPayload),
    /// A chunk the worker read: the envelope as values and the
    /// players as one flat array of floats, so the only work left on this
    /// thread is copies.
    Woven(usize, Weave),
    ChunkFailed(usize),
}

/// One chunk as the worker hands it over.
///
/// The players are NOT a map of tracks: they are a single `[t, x, y, z]`-quad
/// float array with a span table over it, because that is the shape that
/// crosses the worker boundary as two buffer transfers instead of a hundred
/// thousand allocations. [`ChunkLoader::read_on`] slices players out of it
/// against the same frame budget the JSON path uses.
pub(super) struct Weave {
    pub(super) ball: Vec<Sample>,
    pub(super) events: Vec<MatchEvent>,
    pub(super) tackles: Vec<TackleSample>,
    pub(super) states: HashMap<u32, Vec<StateEntry>>,
    pub(super) keeper: Option<Box<RawValue>>,
    /// Every player's samples, back to back, four floats per sample.
    pub(super) positions: Vec<f32>,
    /// `(player id, first sample, sample count)` into `positions`, taken from
    /// the back as they are read.
    pub(super) spans: Vec<(u32, usize, usize)>,
}

/// A chunk whose envelope is in and whose players are not.
///
/// See [`crate::recording::replay::ChunkPayload`] for why they are separated at
/// all, and [`ChunkLoader::PARSE_BUDGET_MS`] for how much of a frame reading
/// them is allowed to cost.
struct Unread {
    index: usize,
    players: Backlog,
}

/// The two shapes those waiting players come in: raw JSON from the fallback
/// parse, flat floats from the worker. Either way they are read a player at a
/// time under [`ChunkLoader::PARSE_BUDGET_MS`].
enum Backlog {
    Json(Vec<(u32, Box<RawValue>)>),
    Quads {
        positions: Vec<f32>,
        spans: Vec<(u32, usize, usize)>,
    },
}

impl Backlog {
    fn spent(&self) -> bool {
        match self {
            Backlog::Json(players) => players.is_empty(),
            Backlog::Quads { spans, .. } => spans.is_empty(),
        }
    }
}

const METADATA_RETRY_SECONDS: f32 = 3.0;

pub struct Recording {
    pub tracks: ReplayTracks,
    pub playback: Playback,
    pub spans: RecordedSpans,
    pub loader: ChunkLoader,
}

impl Recording {
    pub fn new(playback: Playback) -> Self {
        Self {
            playback,
            tracks: ReplayTracks::default(),
            spans: RecordedSpans::default(),
            loader: ChunkLoader::default(),
        }
    }

    pub(super) fn pump(
        &mut self,
        seconds: f32,
        replies: impl IntoIterator<Item = Delivery>,
        mut fetch: impl FnMut(Request),
    ) {
        self.loader.retry_in -= seconds;
        for delivery in replies {
            self.receive(delivery);
        }
        let loader = &mut self.loader;
        if loader.chunk_count == 0 {
            if !loader.metadata_in_flight && loader.retry_in <= 0. {
                loader.metadata_in_flight = true;
                fetch(Request::Metadata);
            }
            return;
        }
        if loader.nothing {
            return;
        }
        let now = self.playback.time_ms;
        let current = loader.chunk_index(now);
        let upcoming = self
            .spans
            .next_start(now)
            .map(|start| loader.chunk_index(start));
        loader.evict(&mut self.tracks, current, upcoming);
        let started = Instant::now();
        loader.read_on(&mut self.tracks, || {
            started.elapsed().as_secs_f32() * 1000. >= ChunkLoader::PARSE_BUDGET_MS
        });
        if !loader.ready && loader.loaded.contains(&current) {
            loader.ready = true;
            self.playback.playing = true;
        }
        for index in (current..=current.saturating_add(loader.read_ahead)).chain(upcoming) {
            if index >= loader.chunk_count
                || loader.in_flight.len() + loader.unread.len() >= ChunkLoader::MAX_PENDING
            {
                continue;
            }
            let from = index as f64 * loader.chunk_duration_ms;
            if self.spans.intersects(from, from + loader.chunk_duration_ms)
                && !loader.loaded.contains(&index)
                && !loader.exhausted.contains(&index)
                && !loader.unread.iter().any(|chunk| chunk.index == index)
                && loader.in_flight.insert(index)
            {
                fetch(Request::Chunk(index));
            }
        }
    }

    fn receive(&mut self, reply: Delivery) {
        let loader = &mut self.loader;
        match reply {
            Delivery::Metadata(data) => self.metadata(data),
            Delivery::MetadataMissing => {
                loader.metadata_in_flight = false;
                loader.retry_in = METADATA_RETRY_SECONDS;
            }
            Delivery::Chunk(index, chunk) => {
                if loader.in_flight.remove(&index) {
                    let players = Backlog::Json(self.tracks.absorb(chunk).into_iter().collect());
                    loader.unread.push_back(Unread { index, players });
                }
            }
            Delivery::Woven(index, chunk) => {
                if loader.in_flight.remove(&index) {
                    self.tracks.absorb_envelope(
                        chunk.ball,
                        chunk.events,
                        chunk.states,
                        chunk.keeper,
                        chunk.tackles,
                    );
                    let players = Backlog::Quads {
                        positions: chunk.positions,
                        spans: chunk.spans,
                    };
                    loader.unread.push_back(Unread { index, players });
                }
            }
            Delivery::ChunkFailed(index) => {
                if loader.in_flight.remove(&index) && !loader.failed.insert(index) {
                    loader.exhausted.insert(index);
                }
            }
        }
    }

    fn metadata(&mut self, data: RecordingMetadata) {
        let loader = &mut self.loader;
        loader.metadata_in_flight = false;
        loader.chunk_count = data.chunk_count.max(1);
        loader.chunk_duration_ms = data.chunk_duration_ms.max(1) as f64;
        if self.playback.duration_ms <= 0. && data.total_duration_ms > 0 {
            self.playback.duration_ms = data.total_duration_ms as f64;
        }
        if let Some(ranges) = data.segments {
            self.spans.set(
                ranges
                    .into_iter()
                    .map(|[a, b]| (a as f64, b as f64))
                    .collect(),
            );
            if self.spans.nothing_recorded() {
                loader.ready = true;
                loader.nothing = true;
                self.playback.playing = false;
            } else if let Some(start) = self.spans.next_start(self.playback.time_ms)
                && !self.spans.covers(self.playback.time_ms)
            {
                self.playback.time_ms = start;
                self.playback.seeked = true;
            }
        }
    }
}

pub struct ChunkLoader {
    in_flight: HashSet<usize>,
    loaded: HashSet<usize>,
    failed: HashSet<usize>,
    exhausted: HashSet<usize>,
    unread: VecDeque<Unread>,
    chunk_count: usize,
    chunk_duration_ms: f64,
    metadata_in_flight: bool,
    retry_in: f32,
    pub ready: bool,
    nothing: bool,
    read_ahead: usize,
}

impl Default for ChunkLoader {
    fn default() -> Self {
        Self {
            in_flight: HashSet::new(),
            loaded: HashSet::new(),
            failed: HashSet::new(),
            exhausted: HashSet::new(),
            unread: VecDeque::new(),
            chunk_count: 0,
            chunk_duration_ms: 300_000.,
            metadata_in_flight: false,
            retry_in: 0.,
            ready: false,
            nothing: false,
            read_ahead: Self::READ_AHEAD,
        }
    }
}

impl ChunkLoader {
    const MAX_PENDING: usize = 4;
    const PARSE_BUDGET_MS: f32 = 3.;
    const READ_AHEAD: usize = 2;
    const RESIDENT: usize = 2;

    pub fn configure(&mut self, handheld: bool, requested: Option<usize>) {
        self.read_ahead = requested
            .unwrap_or(if handheld { 1 } else { Self::READ_AHEAD })
            .min(Self::READ_AHEAD);
    }

    pub(super) fn reading(&self) -> bool {
        !self.unread.is_empty()
    }

    pub fn nothing_to_play(&self) -> bool {
        self.nothing
    }

    fn evict(&mut self, tracks: &mut ReplayTracks, current: usize, upcoming: Option<usize>) {
        let keep =
            |index: usize| index.abs_diff(current) <= Self::RESIDENT || Some(index) == upcoming;
        let before = self.loaded.len() + self.unread.len();
        self.loaded.retain(|index| keep(*index));
        self.unread.retain(|chunk| keep(chunk.index));
        if self.loaded.len() + self.unread.len() == before {
            return;
        }
        let held: Vec<_> = self
            .loaded
            .iter()
            .copied()
            .chain(self.unread.iter().map(|chunk| chunk.index))
            .map(|index| {
                (
                    index as f64 * self.chunk_duration_ms,
                    (index + 1) as f64 * self.chunk_duration_ms,
                )
            })
            .collect();
        tracks.keep_within(&held);
    }

    fn read_on(&mut self, tracks: &mut ReplayTracks, mut spent: impl FnMut() -> bool) {
        while let Some(chunk) = self.unread.front_mut() {
            match &mut chunk.players {
                Backlog::Json(players) => {
                    while let Some((player_id, samples)) = players.pop() {
                        tracks.absorb_player(player_id, &samples);
                        if spent() {
                            return;
                        }
                    }
                }
                Backlog::Quads { positions, spans } => {
                    while let Some((player_id, first, count)) = spans.pop() {
                        // Sliced defensively: the spans came off a wire, and a
                        // span past the buffer's end is a dropped player, not
                        // a dropped frame.
                        if let Some(quads) = positions.get(first * 4..(first + count) * 4) {
                            tracks.absorb_player_quads(player_id, quads);
                        }
                        // **Given back as it drains.** The spans were written
                        // in ascending order and are taken from the BACK, so
                        // the part just read is always the tail of the buffer
                        // and cutting it off cannot disturb what is left.
                        //
                        // Without this the whole flat array — one and a half
                        // megabytes for a five-minute chunk — stayed alive
                        // beside the tracks being built out of it, for as many
                        // frames as the budgeted read takes. Two copies of a
                        // chunk, at the moment the read-ahead is fetching the
                        // next two.
                        //
                        // Shrunk only once the buffer is half empty, which is
                        // the ordinary amortisation: `truncate` alone returns
                        // no pages at all, and shrinking on every one of the
                        // twenty-three players would copy the remainder
                        // twenty-three times to save the same bytes once.
                        positions.truncate(first * 4);
                        if positions.len() * 2 <= positions.capacity() {
                            positions.shrink_to_fit();
                        }
                        if spent() {
                            return;
                        }
                    }
                }
            }
            debug_assert!(chunk.players.spent());
            let index = chunk.index;
            self.unread.pop_front();
            self.failed.remove(&index);
            self.loaded.insert(index);
        }
    }

    fn chunk_index(&self, time_ms: f64) -> usize {
        ((time_ms.max(0.0) / self.chunk_duration_ms) as usize)
            .min(self.chunk_count.saturating_sub(1))
    }

    /// Whether the recording around `time_ms` has actually arrived. An entity
    /// with no samples there is only genuinely off the pitch if it has — until
    /// then it is just data in flight.
    pub fn covers(&self, time_ms: f64) -> bool {
        self.loaded.contains(&self.chunk_index(time_ms))
    }
}

#[cfg(test)]
mod tests;
