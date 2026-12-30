mod keeper_motion;

use crate::MatchRuntime;
use crate::r#match::engine::MATCH_TIME_INCREMENT_MS;
use crate::r#match::shared_states::ChallengeKind;
use keeper_motion::KeeperTrack;
use nalgebra::Vector3;
use rustc_hash::FxHashMap;
use serde::Serializer;
use serde::ser::{SerializeMap, SerializeSeq};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::fmt::Display;

#[derive(Debug, Clone, Serialize)]
pub struct PassEventData {
    pub timestamp: u64,
    pub from_player_id: u32,
    pub to_player_id: u32,
}

impl PassEventData {
    pub fn new(timestamp: u64, from_player_id: u32, to_player_id: u32) -> Self {
        PassEventData {
            timestamp,
            from_player_id,
            to_player_id,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct MatchEventData {
    pub timestamp: u64,
    pub category: String,
    pub description: String,
}

/// Position data item — stored in memory as full-precision values,
/// serialized as compact JSON arrays: [timestamp, x, y, z] or [timestamp, x, y]
#[derive(Debug, Clone)]
pub struct ResultPositionDataItem {
    pub timestamp: u64,
    pub position: Vector3<f32>,
}

impl ResultPositionDataItem {
    pub fn new(timestamp: u64, position: Vector3<f32>) -> Self {
        ResultPositionDataItem {
            timestamp,
            position,
        }
    }

    /// Plain-array constructor, for callers that hold coordinates but not
    /// nalgebra — the worker wire layer lives in `web`, which has no reason to
    /// depend on a linear-algebra crate just to move three floats.
    pub fn from_coords(timestamp: u64, position: [f32; 3]) -> Self {
        ResultPositionDataItem {
            timestamp,
            position: Vector3::new(position[0], position[1], position[2]),
        }
    }

    /// The sample's position as a plain array. Inverse of
    /// [`from_coords`](Self::from_coords).
    pub fn coords(&self) -> [f32; 3] {
        [self.position.x, self.position.y, self.position.z]
    }
}

/// Compact serialization: [timestamp, x, y] or [timestamp, x, y, z]
/// Omits z when it's effectively zero (players on ground), saving ~5 bytes/entry in JSON.
impl Serialize for ResultPositionDataItem {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        // Rounded per axis for compact JSON output — see `Quantize` for why
        // the vertical one does not share the horizontal step.
        let x = Quantize::ground(self.position.x);
        let y = Quantize::ground(self.position.y);
        let z = Quantize::height(self.position.z);

        if z.abs() < Quantize::GROUNDED {
            // 2D entry: [timestamp, x, y]
            let mut seq = serializer.serialize_seq(Some(3))?;
            seq.serialize_element(&self.timestamp)?;
            seq.serialize_element(&x)?;
            seq.serialize_element(&y)?;
            seq.end()
        } else {
            // 3D entry: [timestamp, x, y, z]
            let mut seq = serializer.serialize_seq(Some(4))?;
            seq.serialize_element(&self.timestamp)?;
            seq.serialize_element(&x)?;
            seq.serialize_element(&y)?;
            seq.serialize_element(&z)?;
            seq.end()
        }
    }
}

/// Tolerance-based squared distance threshold for deduplication.
/// Positions within 0.3 game units are considered unchanged.
/// 0.3 units on an 840-unit field = 0.036% — completely imperceptible.
///
/// Game units on every axis, including the vertical one, which is stored in
/// metres and has to be converted before it is compared — see
/// [`Quantize::separation_sq`]. 0.3 u is 3.75 cm, so the ball needs to be
/// moving faster than about 1.25 m/s to clear it in a 30 ms sample, whichever
/// direction it is moving in.
const DEDUP_TOLERANCE_SQ: f32 = 0.09; // 0.3 * 0.3

/// Maximum interval between recorded samples for any on-pitch player.
/// A stationary GK or sweeper could otherwise go minutes without a new
/// sample (dedup threshold never tripped). Replay viewers use the gap
/// between samples as a "player left the pitch" signal.
///
/// MUST stay below the viewer's hide-on-gap threshold (1000 ms at the
/// time of writing). At the old 2 s value, any stationary player got a
/// sample at t=0, then none until t=2000 — but the viewer hid them the
/// moment `time > lastTs + 1000`, so the player blinked invisible for
/// half of every 2-second window. Noticeable as "players disappearing
/// a few minutes into the match", especially once the NaN-velocity
/// guard started silencing state bugs by zeroing velocity (which
/// left those players perfectly stationary and fully exposed to the
/// blink). 750 ms keeps them continuously visible with ~1 extra KB
/// of storage per idle player per minute — negligible.
const HEARTBEAT_INTERVAL_MS: u64 = 750;

/// How much of a match a recording keeps.
///
/// A full recording of one match is a few hundred kilobytes and ninety
/// minutes of samples for twenty-three entities — fine for the one fixture
/// the dev harness plays, ruinous for a world that plays thousands a season.
/// The game therefore records [`RecordingScope::Goals`]: the moments anybody
/// actually wants to watch, and nothing in between.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecordingScope {
    /// Every sample, first whistle to last. What `.dev/match` needs — its
    /// analyses read the whole match back off the recording.
    Full,
    /// The highlights: [`GOAL_CLIP_PRE_ROLL_MS`] either side of each goal and of
    /// each near miss the match sheet shortlisted (`HighlightSelector`), the
    /// window a substitution stops the match for, and the two ends of the match
    /// itself ([`OPENING_CLIP_MS`]).
    ///
    /// Named for the goals because they were once all of it. Measured over sixty
    /// matches (`dev_match reel`): 2.9 goals, 7.4 kept chances and 4.8
    /// substitution stoppages over 16.4 segments, which comes to 224 seconds of
    /// a 5,839-second match — a twenty-sixth of a full recording, against a
    /// two-hundredth when it really was goals alone. A nil-nil used to keep
    /// literally nothing and say so; now every match has a reel, and every one
    /// of them opens on the kick-off.
    Goals,
}

impl RecordingScope {
    pub fn as_u8(self) -> u8 {
        match self {
            RecordingScope::Full => 0,
            RecordingScope::Goals => 1,
        }
    }

    /// Anything unrecognised is `Full` — the scope that loses no data.
    pub fn from_u8(value: u8) -> Self {
        match value {
            1 => RecordingScope::Goals,
            _ => RecordingScope::Full,
        }
    }
}

/// How long before a goal — or a chance — a clip starts.
///
/// Five seconds is the build-up you need for the moment to make sense: the pass
/// that released the run, the cross, the save that fell to somebody. Less and
/// the ball simply appears in the box.
pub const GOAL_CLIP_PRE_ROLL_MS: u64 = 5_000;

/// How long after it a clip runs.
///
/// The ball settling in the net and the first of the celebration — the engine
/// plays that out rather than teleporting everyone back (see
/// `handle_goal_reset`), so there is something there to keep. A chance gets the
/// same five seconds, which is what carries the save, the rebound and whatever
/// the follow-up was.
pub const GOAL_CLIP_POST_ROLL_MS: u64 = 5_000;

/// How much of the kick-off a clipped recording keeps, whatever else happens.
///
/// The one moment of a match no rule that watches the football would ever ask
/// for: nothing has gone in, nobody has had a shot, and there is no board up.
/// It is also the first thing anybody opening a replay sees — without it the
/// viewer opens on an empty pitch and a grey rail and sits there until the
/// playhead reaches a clip in the twelfth minute, which reads as a recording
/// that failed rather than as a match that had not started yet.
pub const OPENING_CLIP_MS: u64 = 10_000;

/// And how much of the finish.
///
/// The other end of the same argument, and the other thing a reel is expected
/// to have on it: the whistle, and whatever the ten seconds in front of it were
/// — a side throwing men forward for an equaliser, or a match being walked out.
///
/// ⚠ Cut out of the ROLLING PRE-ROLL at full time, because a whistle can no
/// more be seen coming than a goal can. That is why the window
/// [`ResultMatchPositionData::expire`] holds is the longer of this and
/// [`GOAL_CLIP_PRE_ROLL_MS`] rather than simply the latter.
pub const CLOSING_CLIP_MS: u64 = 10_000;

/// How long before a substitution its clip starts.
///
/// Two seconds, against a goal's five, because there is no build-up to a
/// substitution: it is made at a dead ball, so the seconds before it are a
/// stationary ball and twenty men waiting for a throw-in.
pub const SUBSTITUTION_CLIP_PRE_ROLL_MS: u64 = 2_000;

/// And how long after.
///
/// Everything worth watching is on this side of the mark — the man walking to
/// the line, the man coming the other way, the pair of them passing at the
/// halfway flag.
///
/// ⚠ **The recorder cannot know at the mark how many men the window will turn
/// out to hold**, so this is sized for the long one and is longer than an
/// ordinary change needs. One thing decides the length now — how many men are
/// in the change, each of whom adds a [`SubstitutionBreak::PAN_MS`] to the one
/// shot that takes in all of them. Both sides may send on three at one
/// stoppage, which is 9.9 s against the five and a half an ordinary change
/// costs, and a clip cut to the ordinary one would stop halfway through it.
///
/// What the extra seconds hold on an ordinary change is not padding either:
/// the window closes two seconds into the last man's run, so they are the
/// restart and the first of the play that follows it — with him still jogging
/// into position through the middle of it, which is the part of a substitution
/// a clip that stopped at the window would never show.
///
/// [`SubstitutionBreak::PAN_MS`]: super::SubstitutionBreak::PAN_MS
pub const SUBSTITUTION_CLIP_POST_ROLL_MS: u64 = 24_000;

/// Rounding applied to a recorded coordinate, once on the way into the buffer
/// and again on the way out to JSON.
///
/// **The two axes are not the same size.** `x` and `y` are game units of
/// 0.125 m; `z` is metres, because the engine's vertical axis is metric (see
/// `GRAVITY_PER_TICK` — the crossbar is 2.44 and a jump reaches 3.5). One
/// shared step of 0.1 therefore bought 1.25 cm of resolution across the pitch
/// and 10 cm of it up the pitch, and the ball was recorded to the nearest ten
/// centimetres of height.
///
/// That is coarser than most of the things height is used to express. There
/// was nothing at all between "on the deck" and "ten centimetres up": a 4 cm
/// bounce rounded to zero and was written down as a ball that never left the
/// ground, a 6 cm one rounded up to 0.1 and was written down as half again as
/// high as it was, and a driven shot crossing the box climbed in visible 10 cm
/// steps. `Ball::carry_height`, the 1.15 m a keeper holds it at, came out as
/// 1.1. None of it was wrong in the simulation — only in what was kept of it.
struct Quantize;

impl Quantize {
    /// Horizontal, in game units. 0.1 u = 1.25 cm.
    #[inline]
    fn ground(v: f32) -> f32 {
        (v * 10.0).round() / 10.0
    }

    /// Vertical, in metres. 0.01 m = 1 cm — a shade finer than the horizontal
    /// step in real terms, and still two decimal places rather than four,
    /// which is what keeps the JSON short.
    #[inline]
    fn height(v: f32) -> f32 {
        (v * 100.0).round() / 100.0
    }

    /// Under half a vertical step there is no height left to record and the
    /// serialiser drops the element entirely. Kept in lock-step with
    /// [`Quantize::height`]: a value this test lets through has to survive
    /// that rounding, or the wire carries an explicit zero.
    const GROUNDED: f32 = 0.005;

    /// Game units per metre.
    ///
    /// The dedup below measures a horizontal delta in units against a vertical
    /// one in metres, so one of them has to be converted or the comparison
    /// means nothing — and it did not: the 0.3 tolerance was 3.75 cm across
    /// the pitch and 30 cm up it. A ball dropping vertically out of the sky
    /// recorded no sample at all until it had fallen a third of a metre.
    const UNITS_PER_METRE: f32 = 8.0;

    /// A recorded position, rounded on the axis each coordinate belongs to.
    #[inline]
    fn position(position: Vector3<f32>) -> Vector3<f32> {
        Vector3::new(
            Self::ground(position.x),
            Self::ground(position.y),
            Self::height(position.z),
        )
    }

    /// Squared distance between two recorded positions, in game units on every
    /// axis, for comparison against [`DEDUP_TOLERANCE_SQ`].
    #[inline]
    fn separation_sq(a: Vector3<f32>, b: Vector3<f32>) -> f32 {
        let dx = a.x - b.x;
        let dy = a.y - b.y;
        let dz = (a.z - b.z) * Self::UNITS_PER_METRE;
        dx * dx + dy * dy + dz * dz
    }
}

/// Player state change: recorded only when the state actually changes.
/// Serializes as [timestamp, "StateName"] for compact JSON.
#[derive(Debug, Clone)]
struct PlayerStateEntry {
    timestamp: u64,
    state: String,
}

impl Serialize for PlayerStateEntry {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let mut seq = serializer.serialize_seq(Some(2))?;
        seq.serialize_element(&self.timestamp)?;
        seq.serialize_element(&self.state)?;
        seq.end()
    }
}

/// The instant a boot goes in, including misses and fouls. The position
/// replay needs this even when the diagnostic event log is disabled.
#[derive(Debug, Clone, Copy, Serialize)]
struct TackleSample {
    t: u64,
    id: u32,
    slide: bool,
}

#[derive(Debug, Clone)]
pub struct ResultMatchPositionData {
    keeper_motion: KeeperTrack,
    tackles: Vec<TackleSample>,
    ball: Vec<ResultPositionDataItem>,
    /// Last observation at the stored position, including identical samples.
    ball_still_until: u64,
    players: FxHashMap<u32, Vec<ResultPositionDataItem>>,
    passes: Vec<PassEventData>,
    events: Vec<MatchEventData>,
    /// Per-player state changes — only populated when track_events is true.
    player_states: FxHashMap<u32, Vec<PlayerStateEntry>>,
    /// Fast dedup: last recorded state compact ID per player (avoids String allocation)
    last_state_ids: FxHashMap<u32, u16>,
    track_events: bool,
    track_positions: bool,
    scope: RecordingScope,
    /// The rolling pre-roll, under [`RecordingScope::Goals`].
    ///
    /// A goal cannot be seen coming, so the seconds before one have to be held
    /// somewhere until it either happens — at which point they are promoted
    /// into `ball` / `players` — or ages out of the window and is dropped. It
    /// is always the TAIL of each stream, which is what lets the dedup below
    /// keep working: the last sample recorded for an entity is the back of its
    /// pending queue, or the end of its kept vector when that queue is empty.
    pending_ball: VecDeque<ResultPositionDataItem>,
    pending_players: FxHashMap<u32, VecDeque<ResultPositionDataItem>>,
    /// One entry per moment the engine asked to keep, in the order it asked.
    /// Goals are final; chances are provisional until [`Self::finish_retaining`]
    /// is told which of them the match sheet kept — see [`Clip`].
    clips: Vec<Clip>,
    /// Time ranges the recording actually covers, merged and in order.
    ///
    /// Derived from the surviving `clips` at full time rather than maintained
    /// as they arrive, because until then it is not known which chance clips
    /// survive. Only meaningful under [`RecordingScope::Goals`]; a full
    /// recording covers everything and reports `None` from
    /// [`Self::recorded_segments`].
    segments: Vec<(u64, u64)>,
    /// End of the clip currently being written, while there is one. Samples at
    /// or before it go straight into the kept vectors.
    capture_until: Option<u64>,
}

/// A stretch of match the recorder was asked to hold on to, and why.
///
/// The why matters because the two kinds are decided at different times. A goal
/// is a goal the instant the ball crosses the line and its clip is never in
/// doubt; a chance is only ever a candidate — whether it was one of the best
/// two or three its side had is a question about the whole match, which nobody
/// can answer while it is still being played. So chances are recorded
/// speculatively and the losers are thrown away at the whistle, which is also
/// the only moment the segment list can honestly be built.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Clip {
    /// The instant the clip is cut around — the ball crossing the line, or the
    /// ball being struck. Doubles as the clip's identity: the shortlist handed
    /// to [`ResultMatchPositionData::finish_retaining`] is a list of these.
    at: u64,
    start: u64,
    end: u64,
    kind: ClipKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ClipKind {
    Goal,
    Chance,
    /// A change. Never in doubt, like a goal — the board has gone up and the
    /// two men are already walking.
    Substitution,
    /// The kick-off. Cut forward from nothing, and the only clip that is opened
    /// before a ball has been kicked — see [`OPENING_CLIP_MS`].
    Opening,
    /// The final whistle. Cut backwards out of the pre-roll, and the only clip
    /// that is opened after the last one — see [`CLOSING_CLIP_MS`].
    Closing,
}

/// A finished recording, already turned into the bytes that go on disk.
///
/// One entry per non-empty chunk — its index, and the gzipped JSON the viewer
/// fetches for that window — plus the metadata document that tells the viewer
/// which chunks exist and which stretches of the match they cover.
///
/// Exists so the machine that *plays* a match can be the machine that bakes its
/// replay. Serialising and compressing a track is the expensive half of storing
/// one, and a coordinator driving a fleet of workers should not be doing it on
/// their behalf; a worker hands these over ready to write.
///
/// It also closes the gap that made the split worth building. A bespoke wire
/// shape can quietly carry more than the disk shape does — and did: the event
/// streams escaped clipping for as long as the wire and the file were derived
/// separately (see [`ResultMatchPositionData::finish_retaining`]). There is no
/// room for that divergence when the wire *is* the disk bytes.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecordingArtifacts {
    /// `(chunk index, gzipped chunk JSON)`, ascending. Empty windows are absent
    /// — the index is the position on the clock, not a position in this list.
    pub chunks: Vec<(usize, Vec<u8>)>,
    /// The metadata document, uncompressed: a few hundred bytes, and the viewer
    /// fetches it as plain JSON.
    pub metadata: Vec<u8>,
}

impl RecordingArtifacts {
    /// Total compressed size, for logging and for the wire's own accounting.
    pub fn byte_len(&self) -> usize {
        self.metadata.len() + self.chunks.iter().map(|(_, b)| b.len()).sum::<usize>()
    }
}

/// Compact top-level serialization.
/// Uses same key names as before for frontend compatibility.
impl Serialize for ResultMatchPositionData {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let has_states = self.track_events && !self.player_states.is_empty();
        let keepers = !self.keeper_motion.is_empty();
        let tackles = !self.tackles.is_empty();
        let field_count = 2
            + usize::from(self.track_events)
            + usize::from(has_states)
            + usize::from(keepers)
            + usize::from(tackles);
        let mut map = serializer.serialize_map(Some(field_count))?;

        map.serialize_entry("ball", &self.ball)?;
        map.serialize_entry("players", &self.players)?;
        if keepers {
            map.serialize_entry("keeperMotion", &self.keeper_motion)?;
        }
        if tackles {
            map.serialize_entry("tackles", &self.tackles)?;
        }

        if self.track_events {
            // ⚠ **`passes` is deliberately not written.**
            //
            // It was, into every chunk of every recording, and nothing has
            // ever read it back: the viewer's `ChunkPayload` has no such
            // field, so serde skipped it on the way in and the bytes existed
            // only to be inflated, decoded and thrown away — on a phone, on
            // the browser's only thread, three chunks at a time. The passes
            // are used inside the engine, where they live in memory
            // (`get_passes_in_window`); it is only the wire copy that was
            // waste.
            //
            // Dropping a key is backwards-compatible in both directions here.
            // A recording already on disk still carries it and every reader
            // ignores unknown keys; a recording written now simply has one
            // fewer. Should the viewer ever want them, they come back as a
            // field on `ChunkPayload` and a line here.
            map.serialize_entry("events", &self.events)?;
        }

        if has_states {
            map.serialize_entry("states", &self.player_states)?;
        }

        map.end()
    }
}

impl Default for ResultMatchPositionData {
    fn default() -> Self {
        Self::new()
    }
}

impl ResultMatchPositionData {
    /// Shared shape. Every recording starts [`RecordingScope::Full`] — the
    /// scope that keeps everything — and the game narrows it explicitly.
    fn base(track_events: bool, track_positions: bool) -> Self {
        let capacity = if track_positions { 44 } else { 0 };
        ResultMatchPositionData {
            keeper_motion: KeeperTrack::new(),
            tackles: Vec::new(),
            ball: Vec::new(),
            ball_still_until: 0,
            players: FxHashMap::with_capacity_and_hasher(capacity, Default::default()),
            passes: Vec::new(),
            events: Vec::new(),
            player_states: FxHashMap::with_capacity_and_hasher(
                if track_events { capacity } else { 0 },
                Default::default(),
            ),
            last_state_ids: FxHashMap::with_capacity_and_hasher(
                if track_events { capacity } else { 0 },
                Default::default(),
            ),
            track_events,
            track_positions,
            scope: RecordingScope::Full,
            pending_ball: VecDeque::new(),
            pending_players: FxHashMap::default(),
            clips: Vec::new(),
            segments: Vec::new(),
            capture_until: None,
        }
    }

    pub fn new() -> Self {
        Self::base(false, true)
    }

    pub fn new_with_tracking() -> Self {
        Self::base(true, true)
    }

    pub fn empty() -> Self {
        Self::base(false, false)
    }

    /// Narrow what the recording keeps. See [`RecordingScope`].
    ///
    /// Also where the kick-off clip is opened, because this is the instant the
    /// recorder learns it is clipping at all and the kick-off is the one moment
    /// nothing will ever come along and mark. A no-op under
    /// [`RecordingScope::Full`], which keeps the kick-off the way it keeps
    /// everything else.
    pub fn with_scope(mut self, scope: RecordingScope) -> Self {
        self.scope = scope;
        self.open_clip(0, ClipKind::Opening);
        self
    }

    /// Build a coarse heatmap (bucket-count grid) for a single player from
    /// their recorded position samples. The output is a `rows x cols` grid,
    /// row-major, where each cell holds the number of position samples that
    /// fell into it. Caller supplies the field dimensions used when the
    /// match was simulated.
    ///
    /// Typical usage: 10×14 or 12×16 buckets is enough to render a readable
    /// FM-style player heatmap in the UI.
    pub fn player_heatmap(
        &self,
        player_id: u32,
        field_width: f32,
        field_height: f32,
        cols: usize,
        rows: usize,
    ) -> Vec<u32> {
        let mut grid = vec![0u32; cols * rows];
        let positions = match self.players.get(&player_id) {
            Some(p) if !p.is_empty() => p,
            _ => return grid,
        };

        let cw = field_width / cols as f32;
        let ch = field_height / rows as f32;
        if cw <= 0.0 || ch <= 0.0 {
            return grid;
        }
        for item in positions {
            let cx = (item.position.x / cw).floor() as isize;
            let cy = (item.position.y / ch).floor() as isize;
            if cx < 0 || cy < 0 {
                continue;
            }
            let cx = (cx as usize).min(cols - 1);
            let cy = (cy as usize).min(rows - 1);
            grid[cy * cols + cx] = grid[cy * cols + cx].saturating_add(1);
        }
        grid
    }

    /// Average position across all samples for a player, or None if no
    /// samples. Useful as the anchor point for an FM-style formation map.
    pub fn player_average_position(&self, player_id: u32) -> Option<(f32, f32)> {
        let positions = self.players.get(&player_id)?;
        if positions.is_empty() {
            return None;
        }
        let (sx, sy) = positions.iter().fold((0.0f32, 0.0f32), |(ax, ay), p| {
            (ax + p.position.x, ay + p.position.y)
        });
        let n = positions.len() as f32;
        Some((sx / n, sy / n))
    }

    /// Split the data into chunks based on time ranges
    /// Returns a vector of chunks, each containing data for a specific time window
    pub fn split_into_chunks(&self, chunk_duration_ms: u64) -> Vec<ResultMatchPositionData> {
        if self.ball.is_empty() {
            return vec![self.clone()];
        }

        let max_timestamp = self.max_timestamp();
        let num_chunks = ((max_timestamp as f64 / chunk_duration_ms as f64).ceil() as usize).max(1);
        let mut chunks = Vec::with_capacity(num_chunks);

        for chunk_idx in 0..num_chunks {
            let start_time = chunk_idx as u64 * chunk_duration_ms;
            let end_time = start_time + chunk_duration_ms;

            let mut chunk = Self::base(self.track_events, self.track_positions);

            // Filter ball positions for this time window
            chunk.ball = self
                .ball
                .iter()
                .filter(|item| item.timestamp >= start_time && item.timestamp < end_time)
                .cloned()
                .collect();

            // Filter player positions for this time window
            for (player_id, positions) in &self.players {
                let filtered_positions: Vec<ResultPositionDataItem> = positions
                    .iter()
                    .filter(|item| item.timestamp >= start_time && item.timestamp < end_time)
                    .cloned()
                    .collect();

                if !filtered_positions.is_empty() {
                    chunk.players.insert(*player_id, filtered_positions);
                }
            }

            chunk.tackles.extend(
                self.tackles
                    .iter()
                    .filter(|sample| (start_time..end_time).contains(&sample.t)),
            );

            // Filter passes and events for this time window
            if self.track_events {
                chunk.passes = self
                    .passes
                    .iter()
                    .filter(|pass| pass.timestamp >= start_time && pass.timestamp < end_time)
                    .cloned()
                    .collect();

                chunk.events = self
                    .events
                    .iter()
                    .filter(|evt| evt.timestamp >= start_time && evt.timestamp < end_time)
                    .cloned()
                    .collect();

                // Filter player states: include last state before chunk start + states in window
                for (player_id, states) in &self.player_states {
                    let mut chunk_states = Vec::new();

                    // Find the most recent state before this chunk starts (carry-over)
                    if let Some(last_before) =
                        states.iter().rev().find(|s| s.timestamp < start_time)
                    {
                        chunk_states.push(PlayerStateEntry {
                            timestamp: start_time,
                            state: last_before.state.clone(),
                        });
                    }

                    // Add states within this chunk's window
                    for s in states
                        .iter()
                        .filter(|s| s.timestamp >= start_time && s.timestamp < end_time)
                    {
                        chunk_states.push(s.clone());
                    }

                    if !chunk_states.is_empty() {
                        chunk.player_states.insert(*player_id, chunk_states);
                    }
                }
            }

            if !chunk.ball.is_empty() || !chunk.players.is_empty() {
                let windows = self.keeper_windows(start_time, end_time - 1);
                chunk.keeper_motion = self.keeper_motion.windows(&windows);
            }
            chunks.push(chunk);
        }

        chunks
    }

    /// Check if event tracking is enabled
    #[inline]
    pub fn is_tracking_events(&self) -> bool {
        self.track_events
    }

    /// Check if position tracking is enabled
    #[inline]
    pub fn is_tracking_positions(&self) -> bool {
        self.track_positions
    }

    pub(crate) fn add_tackle(&mut self, t: u64, id: u32, kind: ChallengeKind) {
        if self.track_positions && kind != ChallengeKind::Dive {
            self.tackles.push(TackleSample {
                t,
                id,
                slide: kind == ChallengeKind::Slide,
            });
        }
    }

    /// Whether a sample taken at `timestamp` is being kept outright, rather
    /// than parked in the pre-roll to see whether a goal claims it.
    #[inline]
    fn capturing(&self, timestamp: u64) -> bool {
        match self.scope {
            RecordingScope::Full => true,
            RecordingScope::Goals => self.capture_until.is_some_and(|end| timestamp <= end),
        }
    }

    /// Should this sample be written down at all, given the last one recorded
    /// for the same entity?
    ///
    /// Tolerance dedup + heartbeat: skip tiny movements unless we're overdue
    /// for a sample. Without the heartbeat, a GK planted in the six-yard box
    /// gets no updates until a save, and replay viewers can't distinguish
    /// "on-pitch, idle" from "subbed off"; an owned-and-stationary ball
    /// freezes `max_timestamp` and the chunk split discards everything after
    /// it.
    ///
    /// The height delta is weighted into game units before the comparison.
    /// Unweighted, this is the test that lost every near-vertical ball in the
    /// recording: a drop, the top of a lob, a bounce coming up under a boot
    /// all sat inside the tolerance until they had travelled 30 cm.
    #[inline]
    fn worth_recording(
        last: Option<&ResultPositionDataItem>,
        timestamp: u64,
        position: Vector3<f32>,
    ) -> bool {
        let Some(last) = last else {
            return true;
        };
        if timestamp == last.timestamp {
            return false;
        }
        let since_last = timestamp.saturating_sub(last.timestamp);
        // Keep even the smallest change representable in replay coordinates
        // when inspecting a player's first step or the instant of contact.
        if MatchRuntime::FULL_MATCH_PROFILE {
            return position != last.position || since_last >= HEARTBEAT_INTERVAL_MS;
        }
        // **A body off the ground is sampled at full rate.** The weighted
        // tolerance is 3.75 cm of height, and a goalkeeper's split-step
        // peaks at four to six: recorded through the tolerance alone a hop
        // produced ONE sample near its apex and one at the landing, and the
        // viewer drew the straight line between them — a keeper floating
        // up over half a second, measured as a 450 ms "hang" for a 200 ms
        // hop. Any change of height at all, while either end of the step
        // is airborne, is a sample. It costs a keeper's ~40 airborne
        // episodes a match at 30 ms, a few hundred samples.
        let leaves_the_ground = (position.z > Quantize::GROUNDED
            || last.position.z > Quantize::GROUNDED)
            && (position.z - last.position.z).abs() >= Quantize::GROUNDED;
        Quantize::separation_sq(position, last.position) >= DEDUP_TOLERANCE_SQ
            || leaves_the_ground
            || since_last >= HEARTBEAT_INTERVAL_MS
    }

    /// Drop everything at the front of a pre-roll queue that a goal — or a
    /// final whistle — happening *now* would no longer want.
    ///
    /// The longer of the two windows, which is the whistle's: the closing clip
    /// is cut backwards out of this queue at full time (see
    /// [`CLOSING_CLIP_MS`]), so a queue trimmed to a goal's five seconds would
    /// hand back half a bookend.
    #[inline]
    fn expire(pending: &mut VecDeque<ResultPositionDataItem>, timestamp: u64) {
        let oldest = timestamp.saturating_sub(GOAL_CLIP_PRE_ROLL_MS.max(CLOSING_CLIP_MS));
        while pending.front().is_some_and(|item| item.timestamp < oldest) {
            pending.pop_front();
        }
    }

    /// Add player position with quantization and tolerance-based dedup.
    /// Skips recording if the player hasn't moved more than 0.3 units since last entry.
    pub fn add_player_positions(&mut self, player_id: u32, timestamp: u64, position: Vector3<f32>) {
        if !self.track_positions {
            return;
        }

        // Rounded per axis — reduces float noise and produces shorter JSON.
        let position = Quantize::position(position);

        if self.capturing(timestamp) {
            let kept = self.players.entry(player_id).or_default();
            if let Some(anchor) = Self::take_off_anchor(kept.last(), timestamp, position) {
                kept.push(anchor);
            }
            if Self::worth_recording(kept.last(), timestamp, position) {
                kept.push(ResultPositionDataItem::new(timestamp, position));
            }
            return;
        }

        let pending = self.pending_players.entry(player_id).or_default();
        let last = pending
            .back()
            .or_else(|| self.players.get(&player_id).and_then(|kept| kept.last()));
        if let Some(anchor) = Self::take_off_anchor(last, timestamp, position) {
            pending.push_back(anchor);
        }
        let last = pending
            .back()
            .or_else(|| self.players.get(&player_id).and_then(|kept| kept.last()));
        if Self::worth_recording(last, timestamp, position) {
            pending.push_back(ResultPositionDataItem::new(timestamp, position));
        }
        Self::expire(pending, timestamp);
    }

    /// The engine and the last grounded sample use the same cadence.
    pub(crate) const SAMPLE_INTERVAL_MS: u64 = if MatchRuntime::FULL_MATCH_PROFILE {
        MATCH_TIME_INCREMENT_MS
    } else {
        30
    };

    /// **The last grounded sample before a take-off, written retroactively.**
    ///
    /// A keeper standing still is deduplicated: his last sample can be up
    /// to a heartbeat (750 ms) old when he leaves the ground. The viewer
    /// interpolates between samples, so the first airborne one — dense
    /// from there on, see [`Self::worth_recording`] — was joined to a
    /// grounded sample most of a second earlier, and a 200 ms split-step
    /// was drawn as a slow float up over half a second. Measured off a
    /// recording: airborne samples every 30 ms, and the one before them
    /// 510-720 ms back.
    ///
    /// He was on the ground at his last recorded position until at most
    /// one cadence step ago (the dedup only ever skipped samples inside
    /// its own tolerance), so a sample saying exactly that, one step
    /// before the first airborne one, is true to within the tolerance and
    /// gives the interpolation the corner it needs.
    fn take_off_anchor(
        last: Option<&ResultPositionDataItem>,
        timestamp: u64,
        position: Vector3<f32>,
    ) -> Option<ResultPositionDataItem> {
        let last = last?;
        let taking_off = last.position.z <= Quantize::GROUNDED && position.z > Quantize::GROUNDED;
        if !taking_off || timestamp.saturating_sub(last.timestamp) <= Self::SAMPLE_INTERVAL_MS {
            return None;
        }
        Some(ResultPositionDataItem::new(
            timestamp - Self::SAMPLE_INTERVAL_MS,
            Vector3::new(last.position.x, last.position.y, 0.0),
        ))
    }

    /// Retain the last stationary observation before a kick. Without it
    /// the viewer interpolates from the previous heartbeat and the ball
    /// begins to roll while the taker is still running up.
    pub fn add_ball_positions(&mut self, timestamp: u64, position: Vector3<f32>) {
        if !self.track_positions {
            return;
        }

        let position = Quantize::position(position);

        let capturing = self.capturing(timestamp);
        let last = if capturing {
            self.ball.last()
        } else {
            self.pending_ball.back().or_else(|| self.ball.last())
        };
        if last.is_some_and(|sample| sample.position == position) {
            self.ball_still_until = timestamp;
        }
        if Self::worth_recording(last, timestamp, position) {
            let anchor = last
                .filter(|s| {
                    s.timestamp < self.ball_still_until && self.ball_still_until < timestamp
                })
                .map(|s| ResultPositionDataItem::new(self.ball_still_until, s.position));
            let sample = ResultPositionDataItem::new(timestamp, position);
            if capturing {
                self.ball.extend(anchor);
                self.ball.push(sample);
            } else {
                self.pending_ball.extend(anchor);
                self.pending_ball.push_back(sample);
            }
        }
        if !capturing {
            Self::expire(&mut self.pending_ball, timestamp);
        }
    }

    /// The ball has crossed the line: keep this goal.
    ///
    /// Promotes the pre-roll already in hand and opens the clip's post-roll,
    /// after which sampling falls back to the rolling window. A second goal
    /// inside an open clip simply extends it — the two ranges merge rather
    /// than producing an overlapping pair the viewer would have to reconcile.
    ///
    /// A no-op under [`RecordingScope::Full`], where every sample is kept
    /// anyway and the whole match is one segment.
    pub fn mark_goal(&mut self, timestamp: u64) {
        self.open_clip(timestamp, ClipKind::Goal);
    }

    /// A shot worth calling a chance was just struck: keep it *for now*.
    ///
    /// Cut exactly like a goal, and speculative in one more way than a goal's
    /// pre-roll already is — this clip only survives if the strike turns out to
    /// be one of the best its side had, which is settled at the whistle by
    /// `HighlightSelector` and applied by [`Self::finish_retaining`]. Marking
    /// generously and pruning late is what buys a correctly-anchored clip:
    /// there is no way to open one five seconds before a shot that has already
    /// been taken.
    ///
    /// `timestamp` is the clip's identity as well as its centre — it has to be
    /// the same instant the match sheet stamps on the chance, or the shortlist
    /// and the footage stop lining up.
    pub fn mark_chance(&mut self, timestamp: u64) {
        self.open_clip(timestamp, ClipKind::Chance);
    }

    /// The board has gone up: keep the change.
    ///
    /// Cut differently from the other two, and the difference is the whole
    /// reason it has its own entry point. A goal needs build-up and almost no
    /// tail; a substitution is the opposite. It happens at a dead ball, so
    /// there is nothing behind it worth two seconds of a stationary ball, and
    /// everything worth watching — the man walking off, the man coming on —
    /// happens AFTER the instant it is stamped at, for as long as
    /// `SubstitutionBreak::beats_ms` says.
    ///
    /// One clip per STOPPAGE rather than per change — a double change on the
    /// same whistle is one moment and one window, and two marks against the
    /// same instant would merge here anyway. Measured on real recordings that
    /// is two to four a match, so ~30-60 s on top of the ~72 s the goals and
    /// chances keep: it roughly doubles a clipped recording, and is still a
    /// fortieth of a whole match. A marker on the timeline with grey behind
    /// it would be worse than no marker.
    pub fn mark_substitution(&mut self, timestamp: u64) {
        self.open_clip(timestamp, ClipKind::Substitution);
    }

    /// Keep the seconds either side of `timestamp`, and remember why.
    fn open_clip(&mut self, timestamp: u64, kind: ClipKind) {
        if !self.track_positions || self.scope != RecordingScope::Goals {
            return;
        }

        let (pre, post) = match kind {
            ClipKind::Substitution => (
                SUBSTITUTION_CLIP_PRE_ROLL_MS,
                SUBSTITUTION_CLIP_POST_ROLL_MS,
            ),
            // The two bookends run one way each: there is nothing before a
            // kick-off and nothing after a whistle.
            ClipKind::Opening => (0, OPENING_CLIP_MS),
            ClipKind::Closing => (CLOSING_CLIP_MS, 0),
            ClipKind::Goal | ClipKind::Chance => (GOAL_CLIP_PRE_ROLL_MS, GOAL_CLIP_POST_ROLL_MS),
        };
        let start = timestamp.saturating_sub(pre);
        let end = timestamp.saturating_add(post);

        self.clips.push(Clip {
            at: timestamp,
            start,
            end,
            kind,
        });
        self.capture_until = Some(match self.capture_until {
            Some(open) => open.max(end),
            None => end,
        });

        while self
            .pending_ball
            .front()
            .is_some_and(|item| item.timestamp < start)
        {
            self.pending_ball.pop_front();
        }
        self.ball.extend(self.pending_ball.drain(..));

        for (player_id, pending) in self.pending_players.iter_mut() {
            while pending.front().is_some_and(|item| item.timestamp < start) {
                pending.pop_front();
            }
            if pending.is_empty() {
                continue;
            }
            self.players
                .entry(*player_id)
                .or_default()
                .extend(pending.drain(..));
        }
    }

    /// Full time, with no chance surviving. Goals only — what the recorder did
    /// before it kept anything else, and what a caller who never marked a
    /// chance gets either way.
    pub fn finish(&mut self, total_match_time: u64) {
        self.finish_retaining(total_match_time, &[]);
    }

    /// Full time. Releases the pre-roll — whatever is left in it belongs to no
    /// goal and never will — drops every chance clip the match sheet did not
    /// keep, and trims what remains back to the final whistle so the viewer
    /// doesn't grey in five seconds of injury time that never existed.
    ///
    /// `kept_chances` are the timestamps handed to [`Self::mark_chance`] that
    /// survived selection, exactly as `HighlightSelector::select` returned
    /// them. Everything else marked as a chance goes, along with the samples no
    /// surviving clip is still holding — which is the whole point of marking
    /// speculatively in the first place.
    pub fn finish_retaining(&mut self, total_match_time: u64, kept_chances: &[u64]) {
        // The end of the match, taken out of the rolling pre-roll BEFORE the
        // three lines below throw it away. This is the whole reason the window
        // is as long as it is — see [`CLOSING_CLIP_MS`].
        self.open_clip(total_match_time, ClipKind::Closing);

        self.pending_ball = VecDeque::new();
        self.pending_players = FxHashMap::default();
        self.capture_until = None;

        // A full recording has no clips and no segments — it is all one piece,
        // and there is nothing here to prune it against.
        if self.scope != RecordingScope::Goals {
            return;
        }

        self.clips.retain(|clip| {
            !matches!(clip.kind, ClipKind::Chance) || kept_chances.contains(&clip.at)
        });

        // Merge what is left into the segment list. Clips are marked in match
        // order, but two of them can still overlap — a goal off a rebound from
        // a chance five seconds earlier — and a viewer handed overlapping
        // ranges has to reconcile them.
        self.clips.sort_by_key(|clip| clip.start);
        self.segments = Vec::with_capacity(self.clips.len());
        for clip in &self.clips {
            let end = clip.end.min(total_match_time.max(clip.start));
            match self.segments.last_mut() {
                Some(last) if clip.start <= last.1 => last.1 = last.1.max(end),
                _ => self.segments.push((clip.start, end)),
            }
        }

        // And the samples themselves. Everything inside a dropped clip was kept
        // outright while it was open (there was no telling then that it would
        // be dropped), so the segment list is the only thing that knows which
        // of them still belong to the recording.
        let segments = &self.segments;
        let covered = |timestamp: u64| {
            segments
                .iter()
                .any(|(start, end)| timestamp >= *start && timestamp <= *end)
        };
        self.keeper_motion = self.keeper_motion.windows(segments);
        self.tackles.retain(|sample| covered(sample.t));
        self.ball.retain(|item| covered(item.timestamp));
        self.players.retain(|_, samples| {
            samples.retain(|item| covered(item.timestamp));
            !samples.is_empty()
        });

        // And the event streams, which used to escape this entirely.
        //
        // `add_pass_event` / `add_match_event` / `add_player_state` are gated on
        // `track_events` and nothing else, so under `--match-events` they kept
        // collecting through every minute no clip covers — a whole match of
        // them behind a recording that is 224 seconds long. Nobody noticed on
        // disk, because `store_chunks` skips a chunk when
        // [`is_empty`](Self::is_empty) says so and that only tests `ball` and
        // `players`: every five-minute window without football in it was
        // dropped whole on the way out, event streams and all. A worker
        // shipping its replay home has no such filter, and paid ~1.6 MB a match
        // to send the coordinator something the coordinator then threw away.
        self.passes.retain(|pass| covered(pass.timestamp));
        self.events.retain(|event| covered(event.timestamp));

        // Player states are the exception to a straight time filter. The viewer
        // wants the state a man was already *in* when a segment opens, not only
        // the changes inside it — that is the carry-over
        // [`split_into_chunks`](Self::split_into_chunks) reaches back for. So
        // each segment keeps the last transition before it starts, on top of
        // everything covered. Entries are pushed in match order, so a reverse
        // scan finds it.
        self.player_states.retain(|_, entries| {
            let anchors: Vec<usize> = segments
                .iter()
                .filter_map(|(start, _)| entries.iter().rposition(|e| e.timestamp < *start))
                .collect();
            let mut index = 0;
            entries.retain(|entry| {
                let keep = covered(entry.timestamp) || anchors.contains(&index);
                index += 1;
                keep
            });
            !entries.is_empty()
        });
    }

    /// The parts of the match this recording covers, or `None` when it covers
    /// all of it.
    ///
    /// An empty slice is the answer that matters most, because the viewer
    /// cannot work it out for itself: nothing was kept, so it should say so
    /// rather than wait forever for a chunk that was never written. Two
    /// different matches produce it — a goalless one under
    /// [`RecordingScope::Goals`], and one that was never sampled at all
    /// (`empty()`), which is what a match played with recordings switched off
    /// looks like. A match played on a remote worker used to be the second of
    /// those unconditionally; its replay now travels home beside the result
    /// (`RecordingArtifacts`), so it is only ever the first.
    pub fn recorded_segments(&self) -> Option<&[(u64, u64)]> {
        if !self.track_positions {
            return Some(&[]);
        }
        match self.scope {
            RecordingScope::Full => None,
            RecordingScope::Goals => Some(&self.segments),
        }
    }

    /// Nothing was kept here. A goals-only recording produces one of these for
    /// every five-minute window without a goal in it, and there is no point
    /// writing the file.
    pub fn is_empty(&self) -> bool {
        self.ball.is_empty() && self.players.is_empty()
    }

    /// Get the maximum timestamp in the recorded data
    pub fn max_timestamp(&self) -> u64 {
        self.ball.last().map(|item| item.timestamp).unwrap_or(0)
    }

    /// Get ball position at a specific timestamp (uses nearest neighbor)
    pub fn get_ball_position_at(&self, timestamp: u64) -> Option<Vector3<f32>> {
        if self.ball.is_empty() {
            return None;
        }

        // Binary search for the closest timestamp
        let idx = self
            .ball
            .binary_search_by_key(&timestamp, |item| item.timestamp)
            .unwrap_or_else(|idx| {
                if idx == 0 {
                    0
                } else if idx >= self.ball.len() {
                    self.ball.len() - 1
                } else {
                    // Choose nearest between idx-1 and idx
                    let before = &self.ball[idx - 1];
                    let after = &self.ball[idx];
                    if timestamp - before.timestamp < after.timestamp - timestamp {
                        idx - 1
                    } else {
                        idx
                    }
                }
            });

        Some(self.ball[idx].position)
    }

    /// Get player position at a specific timestamp (uses nearest neighbor)
    pub fn get_player_position_at(&self, player_id: u32, timestamp: u64) -> Option<Vector3<f32>> {
        let player_data = self.players.get(&player_id)?;

        if player_data.is_empty() {
            return None;
        }

        // Binary search for the closest timestamp
        let idx = player_data
            .binary_search_by_key(&timestamp, |item| item.timestamp)
            .unwrap_or_else(|idx| {
                if idx == 0 {
                    0
                } else if idx >= player_data.len() {
                    player_data.len() - 1
                } else {
                    // Choose nearest between idx-1 and idx
                    let before = &player_data[idx - 1];
                    let after = &player_data[idx];
                    if timestamp - before.timestamp < after.timestamp - timestamp {
                        idx - 1
                    } else {
                        idx
                    }
                }
            });

        Some(player_data[idx].position)
    }

    /// The recorded ball track, in time order.
    pub fn ball_track(&self) -> &[ResultPositionDataItem] {
        &self.ball
    }

    /// One player's recorded track, in time order.
    pub fn player_track(&self, player_id: u32) -> Option<&[ResultPositionDataItem]> {
        self.players.get(&player_id).map(Vec::as_slice)
    }

    /// Every match event recorded, in time order.
    pub fn match_events(&self) -> &[MatchEventData] {
        &self.events
    }

    /// Get all player IDs that have recorded positions
    pub fn get_player_ids(&self) -> Vec<u32> {
        self.players.keys().copied().collect()
    }

    /// Add a match event (only if event tracking is enabled)
    pub fn add_match_event(&mut self, timestamp: u64, category: &str, description: String) {
        if self.track_events {
            self.events.push(MatchEventData {
                timestamp,
                category: category.to_string(),
                description,
            });
        }
    }

    /// Add a pass event (only if event tracking is enabled)
    pub fn add_pass_event(&mut self, timestamp: u64, from_player_id: u32, to_player_id: u32) {
        if self.track_events {
            self.passes
                .push(PassEventData::new(timestamp, from_player_id, to_player_id));
        }
    }

    /// Record a player state change. Uses a cheap integer ID for fast dedup,
    /// only allocating the display String when the state actually changed.
    pub fn add_player_state(
        &mut self,
        player_id: u32,
        timestamp: u64,
        state_id: u16,
        state: &impl Display,
    ) {
        if !self.track_events {
            return;
        }

        // Fast dedup using integer comparison — avoids to_string() ~90% of the time
        if let Some(&last_id) = self.last_state_ids.get(&player_id)
            && last_id == state_id
        {
            return;
        }

        self.last_state_ids.insert(player_id, state_id);
        let state_name = state.to_string();

        if let Some(entries) = self.player_states.get_mut(&player_id) {
            entries.push(PlayerStateEntry {
                timestamp,
                state: state_name,
            });
        } else {
            self.player_states.insert(
                player_id,
                vec![PlayerStateEntry {
                    timestamp,
                    state: state_name,
                }],
            );
        }
    }

    /// Get the most recent pass event at or before a timestamp
    pub fn get_recent_pass_at(&self, timestamp: u64) -> Option<&PassEventData> {
        // Find most recent pass that occurred at or before this timestamp
        self.passes
            .iter()
            .rev() // Search from most recent
            .find(|pass| pass.timestamp <= timestamp)
    }

    /// Get all passes that occurred within a time window around the timestamp
    pub fn get_passes_in_window(&self, timestamp: u64, window_ms: u64) -> Vec<&PassEventData> {
        let start = timestamp.saturating_sub(window_ms);
        let end = timestamp + window_ms;

        self.passes
            .iter()
            .filter(|pass| pass.timestamp >= start && pass.timestamp <= end)
            .collect()
    }
}

pub(crate) trait VectorExtensions {
    fn distance_to(&self, other: &Vector3<f32>) -> f32;
}

impl VectorExtensions for Vector3<f32> {
    #[inline]
    fn distance_to(&self, other: &Vector3<f32>) -> f32 {
        let diff = self - other;
        diff.dot(&diff).sqrt()
    }
}

/// What a goals-only recording keeps, and — just as load-bearing — what it
/// throws away. A clip that loses the build-up is worthless to watch, and a
/// recorder that quietly keeps the whole match is the cost this exists to
/// avoid; neither failure shows up anywhere but here.
///
/// Every expectation below carries the two bookends — `(0, 10_000)` and the ten
/// seconds up to the whistle — because a clipped recording always has them (see
/// [`OPENING_CLIP_MS`]) and a test that expected only the goals would be
/// asserting a recording the game never produces.
#[cfg(test)]
mod goal_clip_tests {
    use super::*;

    /// Plays `duration_ms` of ball and one player, moving both far enough
    /// every sample that nothing is deduplicated, and scores at each time in
    /// `goals`.
    ///
    /// The goal is marked BEFORE the sample at the same instant, which is the
    /// order the engine does it in: the dispatch that awards the goal runs
    /// inside the tick, and `write_match_positions` runs after it.
    fn record(scope: RecordingScope, duration_ms: u64, goals: &[u64]) -> ResultMatchPositionData {
        let mut data = ResultMatchPositionData::new().with_scope(scope);
        let mut t = 30;
        while t <= duration_ms {
            if goals.contains(&t) {
                data.mark_goal(t);
            }
            // An eighth of a metre of travel per sample — comfortably clear of
            // the dedup tolerance, so sample count equals tick count.
            let drift = (t / 30) as f32;
            data.add_ball_positions(t, Vector3::new(drift, 272.0, 0.0));
            data.add_player_positions(7, t, Vector3::new(drift, 200.0, 0.0));
            t += 30;
        }
        data.finish(duration_ms);
        data
    }

    /// The stamps of the samples that fall inside one window, which is what
    /// every assertion about a clip is actually about: the recording is one
    /// flat stream and a clip is a claim about part of it.
    fn inside(samples: &[ResultPositionDataItem], from: u64, to: u64) -> (u64, u64) {
        let held: Vec<u64> = samples
            .iter()
            .map(|item| item.timestamp)
            .filter(|stamp| (from..=to).contains(stamp))
            .collect();
        (
            *held.first().expect("a sample inside the clip"),
            *held.last().expect("a sample inside the clip"),
        )
    }

    #[test]
    fn a_goal_keeps_five_seconds_either_side_and_nothing_else() {
        let data = record(RecordingScope::Goals, 60_000, &[30_000]);

        // The kick-off and the finish either side of it, always — the goal's
        // own clip is the middle one.
        assert_eq!(
            data.recorded_segments(),
            Some(&[(0, 10_000), (25_000, 35_000), (50_000, 60_000)][..])
        );
        assert!(
            !data.ball.iter().any(|item| {
                (10_000..25_000).contains(&item.timestamp)
                    || (35_000..50_000).contains(&item.timestamp)
            }),
            "the match between the clips was recorded"
        );

        // And the WHOLE clip, not just the half after the ball crossed the
        // line — the pre-roll is the part that has to be held speculatively,
        // so it is the part that goes missing.
        let (first, last) = inside(&data.ball, 25_000, 35_000);
        assert!(
            first <= 25_030,
            "the build-up was dropped: starts at {first}"
        );
        assert!(
            last >= 34_970,
            "the celebration was dropped: ends at {last}"
        );

        let player = data.players.get(&7).expect("the player was recorded");
        let (first, last) = inside(player, 25_000, 35_000);
        assert!(
            first <= 25_030 && last >= 34_970,
            "the player's clip does not match the ball's: {first}..{last}"
        );
    }

    /// The two ends of the match, which no rule that watches the football would
    /// ever ask for and every reel is expected to have. The kick-off is opened
    /// before a ball is kicked; the whistle is cut backwards out of the pre-roll
    /// once it goes.
    #[test]
    fn the_kick_off_and_the_whistle_are_kept_whatever_happened_between_them() {
        let data = record(RecordingScope::Goals, 60_000, &[]);

        assert_eq!(
            data.recorded_segments(),
            Some(&[(0, 10_000), (50_000, 60_000)][..]),
            "a match with nothing in it kept something other than its two ends"
        );

        let (first, last) = inside(&data.ball, 0, 10_000);
        assert!(
            first <= 60 && last >= 9_960,
            "the kick-off clip is {first}..{last} of its ten seconds"
        );
        let (first, last) = inside(&data.ball, 50_000, 60_000);
        assert!(
            first <= 50_030 && last >= 59_960,
            "the closing clip is {first}..{last} of its ten seconds"
        );
    }

    #[test]
    fn goals_inside_one_anothers_clips_merge_into_a_single_segment() {
        // A goal three seconds after another one has an overlapping clip. Two
        // overlapping ranges would double-record the shared seconds and leave
        // the viewer to reconcile them.
        let data = record(RecordingScope::Goals, 60_000, &[30_000, 33_000]);
        assert_eq!(
            data.recorded_segments(),
            Some(&[(0, 10_000), (25_000, 38_000), (50_000, 60_000)][..])
        );

        let stamps: Vec<u64> = data.ball.iter().map(|item| item.timestamp).collect();
        let mut sorted = stamps.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(
            stamps, sorted,
            "the merged clip repeats or reorders samples"
        );
    }

    #[test]
    fn goals_far_apart_are_separate_clips() {
        let data = record(RecordingScope::Goals, 120_000, &[30_000, 90_000]);
        assert_eq!(
            data.recorded_segments(),
            Some(
                &[
                    (0, 10_000),
                    (25_000, 35_000),
                    (85_000, 95_000),
                    (110_000, 120_000)
                ][..]
            )
        );
        assert!(
            !data
                .ball
                .iter()
                .any(|item| (35_000..85_000).contains(&item.timestamp)),
            "the hole between two goals was recorded"
        );
    }

    // What used to stand here was `a_goalless_match_records_nothing_and_says_so`.
    // A goalless match is no longer a recording of nothing — it keeps its two
    // bookends, which the test above is about — so the empty segment list it
    // was pinning is now reachable only through a recorder that was never
    // sampled at all. That is the test below.

    /// A match played with recordings switched off still gets stored and still
    /// gets a metadata file, off an `empty()` recorder. It has to report the
    /// same "nothing here" a goalless match does, or the viewer reads the
    /// absent segment list as "the whole match is recorded" and spins on the
    /// loading notice waiting for chunks that were never written.
    ///
    /// This is also what a worker refuses to bake and send: an unsampled track
    /// crossing the wire would arrive with `track_positions` set and land the
    /// coordinator in exactly that trap (`WorkerConnection::take_track`).
    #[test]
    fn a_recording_that_was_never_sampled_reports_nothing_rather_than_everything() {
        let data = ResultMatchPositionData::empty();
        assert_eq!(data.recorded_segments(), Some::<&[(u64, u64)]>(&[]));
        assert!(data.is_empty());
    }

    #[test]
    fn a_full_recording_keeps_the_whole_match() {
        let data = record(RecordingScope::Full, 60_000, &[30_000]);
        assert_eq!(
            data.recorded_segments(),
            None,
            "a full recording must not advertise segments — that is what the \
             dev harness and every pre-clipping recording look like"
        );
        assert_eq!(data.ball.len(), 2_000, "samples went missing");
    }

    #[test]
    fn a_goal_at_the_death_does_not_claim_time_that_never_happened() {
        // Five seconds past a whistle that has already gone. Left alone, the
        // timeline draws a clip running past full time.
        //
        // A goal this late falls inside the closing bookend and merges with it,
        // and the merge is what makes this worth asserting: the two ranges are
        // combined on the LATER end, so an untrimmed goal clip would carry the
        // pair out to 62 s rather than stopping at the whistle.
        let data = record(RecordingScope::Goals, 60_000, &[57_000]);
        assert_eq!(
            data.recorded_segments(),
            Some(&[(0, 10_000), (50_000, 60_000)][..])
        );
    }

    #[test]
    fn the_pre_roll_holds_a_window_rather_than_a_match() {
        // The whole point of clipping is that an unrecorded match costs almost
        // nothing to play. If the speculative buffer grew without bound it
        // would cost MORE than recording everything did.
        let mut data = ResultMatchPositionData::new().with_scope(RecordingScope::Goals);
        let mut t = 30;
        while t <= 600_000 {
            let drift = (t / 30) as f32;
            data.add_ball_positions(t, Vector3::new(drift, 272.0, 0.0));
            t += 30;
        }
        // Samples are offered every 30 ms above, so the window is worth about
        // this many of them and nothing this test does can make it more.
        let window = GOAL_CLIP_PRE_ROLL_MS.max(CLOSING_CLIP_MS);
        assert!(
            data.pending_ball.len() <= (window / 30) as usize + 10,
            "the pre-roll is holding {} samples of a ten-minute goalless spell",
            data.pending_ball.len()
        );
        let oldest = data.pending_ball.front().expect("a sample").timestamp;
        assert!(
            oldest >= 600_000 - window,
            "the pre-roll is holding samples from {oldest}, older than its window"
        );
    }
}

/// The recorded position format is a wire contract with the replay viewer, and
/// the vertical axis is the half of it that carries a different unit from the
/// other two. These pin the rounding, the 2D/3D split and the dedup on that
/// axis, because every one of them was wrong in the same direction — treating
/// a metre as though it were a game unit — and nothing downstream complains
/// when a height quietly disappears.
#[cfg(test)]
mod height_recording_tests {
    use super::*;

    /// Samples the recorder keeps for a ball following `path`, offered every
    /// 30 ms — the engine's own recording cadence.
    fn recorded(path: &[Vector3<f32>]) -> usize {
        let mut data = ResultMatchPositionData::new();
        for (step, position) in path.iter().enumerate() {
            data.add_ball_positions(step as u64 * 30, *position);
        }
        data.ball.len()
    }

    fn as_json(position: Vector3<f32>) -> String {
        serde_json::to_string(&ResultPositionDataItem::new(0, position)).unwrap()
    }

    #[test]
    fn a_ball_dropping_vertically_is_recorded_all_the_way_down() {
        // Free fall from 4 m, sampled at 30 ms, moving on no other axis. This
        // is the case the shared tolerance lost: with the height delta left in
        // metres the ball had to fall 30 cm before anything was written down,
        // so a dropping ball arrived in the replay as three or four samples
        // and was interpolated into a glide.
        let mut path = Vec::new();
        let (mut z, mut fall) = (4.0f32, 0.0f32);
        while z > 0.0 {
            path.push(Vector3::new(400.0, 272.0, z));
            fall += 9.81 * 0.03;
            z -= fall * 0.03;
        }
        let kept = recorded(&path);
        assert!(
            kept >= path.len() - 2,
            "a vertical drop must survive the dedup: kept {kept} of {} samples",
            path.len()
        );
    }

    #[test]
    fn a_keeper_leaving_the_ground_is_sampled_at_full_rate_from_a_fresh_anchor() {
        // A keeper stands still for most of a second and then split-steps:
        // five centimetres, two hundred milliseconds. The dedup's weighted
        // tolerance is 3.75 cm of height, so read through it alone the hop
        // was one sample near its apex and one at the landing, joined by
        // the viewer to a grounded sample 600 ms earlier — a slow float.
        let mut data = ResultMatchPositionData::new();
        let still = Vector3::new(33.0, 277.0, 0.0);
        for step in 0..20u64 {
            data.add_player_positions(7, step * 30, still);
        }
        // Take-off at 600 ms: a 5 cm hop, sampled every 30 ms.
        let hop = [0.02f32, 0.04, 0.05, 0.05, 0.04, 0.02, 0.0];
        for (i, z) in hop.iter().enumerate() {
            data.add_player_positions(7, 600 + i as u64 * 30, Vector3::new(33.0, 277.0, *z));
        }
        let samples = data.players.get(&7).expect("player 7 was recorded");
        let airborne: Vec<&ResultPositionDataItem> =
            samples.iter().filter(|s| s.position.z > 0.0).collect();
        // Five, not six: the second of the two identical apex samples is
        // deduplicated, and the line between two equal heights is flat
        // whether or not it is written down.
        assert_eq!(
            airborne.len(),
            5,
            "every airborne sample is kept: {samples:?}"
        );
        // …and the sample before the first airborne one is a grounded
        // anchor one cadence step earlier, not the dedup's stale sample.
        let first_up = samples.iter().position(|s| s.position.z > 0.0).unwrap();
        let anchor = &samples[first_up - 1];
        assert_eq!(
            anchor.timestamp,
            600 - ResultMatchPositionData::SAMPLE_INTERVAL_MS,
            "anchor written one step before take-off"
        );
        assert_eq!(anchor.position.z, 0.0);
        // The landing is kept too, so the hop ends where it ended.
        assert_eq!(samples.last().unwrap().position.z, 0.0);
        assert_eq!(samples.last().unwrap().timestamp, 780);
    }

    #[test]
    fn a_penalty_stays_on_the_spot_until_the_kick() {
        for scope in [RecordingScope::Full, RecordingScope::Goals] {
            let mut data = ResultMatchPositionData::new().with_scope(scope);
            let spot = Vector3::new(751.9, 272.5, 0.0);
            for timestamp in (900..=1080).step_by(30) {
                data.add_ball_positions(timestamp, spot);
            }
            data.add_ball_positions(1110, Vector3::new(754.1, 272.5, 0.0));
            data.mark_goal(1200);
            assert_eq!(data.ball.len(), 3);
            assert_eq!(data.ball[1].timestamp, 1080);
            assert_eq!(data.ball[1].position, spot);
        }
    }

    #[test]
    fn a_ball_sitting_still_is_still_deduplicated() {
        // The other half of the contract. Weighting the height axis by eight
        // must not turn float noise on a dead ball into a sample per tick —
        // the dedup exists to keep a match's recording down to a few hundred
        // kilobytes.
        let path = vec![Vector3::new(400.0, 272.0, 0.0); 20];
        assert_eq!(recorded(&path), 1, "a dead ball is one sample");
    }

    #[test]
    fn heights_below_a_tenth_of_a_metre_survive() {
        // With one shared step there was nothing between "on the deck" and
        // "ten centimetres up": a 4 cm bounce rounded to zero and serialised
        // as a ball that never left the ground, and a 6 cm one rounded up to
        // 0.1 and was written down as half again as high as it was. Both
        // failures are the same missing resolution.
        for (height, wanted) in [(0.04f32, "0.04"), (0.06, "0.06")] {
            let json = as_json(Vector3::new(400.0, 272.0, height));
            assert!(
                json.contains(wanted),
                "a {:.0} cm bounce must reach the wire as {wanted}, got {json}",
                height * 100.0
            );
        }
    }

    #[test]
    fn a_ball_in_a_keepers_gloves_records_the_height_it_is_carried_at() {
        // `Ball::carry_height` is 1.15 m, and the viewer reads that band to
        // know the ball is in a keeper's hands. Rounded to 0.1 it landed on
        // 1.1; the band has to be widened to catch it, and every other height
        // in the engine loses the same 5 cm.
        let json = as_json(Vector3::new(400.0, 272.0, 1.15));
        assert!(
            json.contains("1.15"),
            "the carry height must round-trip exactly, got {json}"
        );
    }

    #[test]
    fn a_grounded_ball_serialises_without_a_height_at_all() {
        // The 2D/3D split is what keeps the common case — every player, every
        // rolling ball — at three elements instead of four.
        assert_eq!(as_json(Vector3::new(400.0, 272.0, 0.0)), "[0,400.0,272.0]");
    }

    #[test]
    fn the_horizontal_axes_are_unchanged() {
        // Only the vertical axis moved. x and y are game units of 0.125 m and
        // 0.1 u of resolution is 1.25 cm, which was never the problem.
        assert_eq!(Quantize::ground(400.04), 400.0);
        assert_eq!(Quantize::ground(400.06), 400.1);
    }
}

/// The streams that are not positions — passes, match events, player states —
/// and whether clipping reaches them.
///
/// For a long time it did not. `add_pass_event` / `add_match_event` /
/// `add_player_state` are gated on `track_events` and nothing else, and
/// `finish_retaining` pruned only `ball` and `players`, so under
/// `--match-events` a "goals only" recording carried a whole match of state
/// transitions behind three minutes of football. On disk that was invisible:
/// `store_chunks` drops a chunk when [`ResultMatchPositionData::is_empty`] says
/// so, and that only tests the position streams, so every window without
/// football in it went in the bin whole. It was not invisible on a network — a
/// match worker paid about ten times the size of the actual recording to send
/// the coordinator streams the coordinator then threw away.
///
/// Nothing downstream reads these except the viewer, which reads them out of the
/// chunk files, so the segment list is the whole of the truth about what should
/// survive.
#[cfg(test)]
mod event_stream_clip_tests {
    use super::*;

    #[test]
    fn attempts_follow_positions_across_chunks_without_the_event_log() {
        let mut data = ResultMatchPositionData::new().with_scope(RecordingScope::Goals);
        for t in [30, 990, 1_020, 1_980, 90_000] {
            data.add_ball_positions(t, Vector3::new(t as f32, 272., 0.));
        }
        data.add_tackle(970, 8, ChallengeKind::Block);
        data.add_tackle(1_000, 7, ChallengeKind::Slide);
        data.add_tackle(1_100, 1, ChallengeKind::Dive);
        data.add_tackle(90_000, 7, ChallengeKind::Slide);
        data.finish(120_000);
        assert_eq!(data.tackles.len(), 2);
        let chunks = data.split_into_chunks(1_000);
        assert_eq!(chunks[0].tackles.len(), 1);
        assert!(!chunks[0].tackles[0].slide);
        assert_eq!(chunks[1].tackles.len(), 1);
        assert!(chunks[1].tackles[0].slide);
        assert_eq!(chunks[1].tackles[0].id, 7);
        assert!(!data.is_tracking_events());
        let mut empty = ResultMatchPositionData::empty();
        empty.add_tackle(970, 8, ChallengeKind::Block);
        assert!(empty.tackles.is_empty());
    }

    /// A tracked recording of `duration_ms`, scoring at each time in `goals`,
    /// with a pass, an event and a state change on every sample — dense enough
    /// that "was this clipped" has an unambiguous answer at any instant.
    fn record(scope: RecordingScope, duration_ms: u64, goals: &[u64]) -> ResultMatchPositionData {
        let mut data = ResultMatchPositionData::new_with_tracking().with_scope(scope);
        let mut t = 30;
        let mut state = 0u16;
        while t <= duration_ms {
            if goals.contains(&t) {
                data.mark_goal(t);
            }
            let drift = (t / 30) as f32;
            data.add_ball_positions(t, Vector3::new(drift, 272.0, 0.0));
            data.add_player_positions(7, t, Vector3::new(drift, 200.0, 0.0));
            data.add_pass_event(t, 7, 11);
            data.add_match_event(t, "tick", format!("t={}", t));
            // A new state id every sample, so the dedup in `add_player_state`
            // never swallows one and the stream is as dense as the samples.
            state = state.wrapping_add(1);
            data.add_player_state(7, t, state, &"Running");
            t += 30;
        }
        data.finish(duration_ms);
        data
    }

    fn stamps_between(stamps: impl Iterator<Item = u64>, from: u64, to: u64) -> Vec<u64> {
        stamps.filter(|s| (from..to).contains(s)).collect()
    }

    #[test]
    fn passes_and_events_outside_a_clip_are_dropped() {
        let data = record(RecordingScope::Goals, 60_000, &[30_000]);

        assert_eq!(
            data.recorded_segments(),
            Some(&[(0, 10_000), (25_000, 35_000), (50_000, 60_000)][..]),
            "the fixture is not the recording the position tests describe"
        );

        // The two gaps between the three segments.
        for (from, to) in [(10_001, 25_000), (35_001, 50_000)] {
            assert!(
                stamps_between(data.passes.iter().map(|p| p.timestamp), from, to).is_empty(),
                "passes survived the {}..{} gap",
                from,
                to
            );
            assert!(
                stamps_between(data.events.iter().map(|e| e.timestamp), from, to).is_empty(),
                "match events survived the {}..{} gap",
                from,
                to
            );
        }

        // And what is inside a clip is untouched: 10 seconds at 30 ms.
        assert_eq!(
            stamps_between(data.passes.iter().map(|p| p.timestamp), 25_000, 35_000).len(),
            333,
            "the goal's own clip lost passes"
        );
    }

    /// States are the exception. The viewer needs the state a man was already in
    /// when a clip opens, not only the changes inside it — that is the carry-over
    /// [`ResultMatchPositionData::split_into_chunks`] reaches back for — so each
    /// segment keeps the last transition before it starts.
    #[test]
    fn player_states_keep_one_anchor_per_segment_and_nothing_else() {
        let data = record(RecordingScope::Goals, 60_000, &[30_000]);
        let entries = data.player_states.get(&7).expect("player 7 changed state");
        let stamps: Vec<u64> = entries.iter().map(|e| e.timestamp).collect();

        // One anchor per gap, and it is the last transition before the segment
        // opens: 24_990 for the 25_000 clip, 49_980 for the 50_000 one (the
        // sample at 49_950 + 30, and 50_010 is already inside).
        assert_eq!(
            stamps_between(stamps.iter().copied(), 10_001, 25_000),
            vec![24_990],
            "the 25_000 clip lost its carry-over, or kept the whole gap"
        );
        assert_eq!(
            stamps_between(stamps.iter().copied(), 35_001, 50_000),
            vec![49_980],
            "the 50_000 clip lost its carry-over, or kept the whole gap"
        );

        // The anchor is what makes this cheap: 3 segments of 10 s at 30 ms plus
        // two anchors, against the 2,000 transitions the match actually had.
        assert!(
            stamps.len() < 1_100,
            "the state stream was not clipped at all — {} entries",
            stamps.len()
        );
    }

    /// A full recording has no segments to prune against and keeps everything,
    /// which is exactly what `.dev/match` reads back.
    #[test]
    fn a_full_recording_keeps_every_stream_whole() {
        let data = record(RecordingScope::Full, 60_000, &[30_000]);

        assert_eq!(data.recorded_segments(), None);
        assert_eq!(data.passes.len(), 2_000);
        assert_eq!(data.events.len(), 2_000);
        assert_eq!(
            data.player_states.get(&7).map(|e| e.len()),
            Some(2_000),
            "a full recording pruned its state stream"
        );
    }

    /// A goalless match still has the two bookends, so the streams are clipped
    /// to them rather than emptied — and the recording is not `is_empty`, which
    /// is what tells a worker there is something worth sending.
    #[test]
    fn a_goalless_match_clips_to_the_bookends() {
        let data = record(RecordingScope::Goals, 60_000, &[]);

        assert_eq!(
            data.recorded_segments(),
            Some(&[(0, 10_000), (50_000, 60_000)][..])
        );
        assert!(
            stamps_between(data.passes.iter().map(|p| p.timestamp), 10_001, 50_000).is_empty(),
            "passes survived a match with no goal in it"
        );
        assert!(!data.is_empty());
    }
}

/// The other half of a clipped recording: the near misses, which are marked on
/// spec and pruned at the whistle.
///
/// The pruning is the part that can go quietly wrong. A recorder that keeps
/// every marked chance costs several times what clipping was supposed to save
/// and nobody notices until a season's worth of recordings is on disk; one that
/// drops the segment but leaves the samples behind writes footage no segment
/// points at, which the chunker then splits around. Neither shows up in a
/// recording you watch — only here.
///
/// Every expectation here is bracketed by the two bookends — `(0, 10_000)` and
/// the ten seconds up to the whistle — because a clipped recording always has
/// them (see [`OPENING_CLIP_MS`]). The clip under test is the one in the middle.
#[cfg(test)]
mod chance_clip_tests {
    use super::*;

    /// The two ends every clipped recording keeps, for a match `duration_ms`
    /// long. Written as a helper rather than as literals so a test reads as
    /// "the bookends, and the clip I am about to talk about".
    fn bookends(duration_ms: u64) -> [(u64, u64); 2] {
        [
            (0, OPENING_CLIP_MS),
            (duration_ms - CLOSING_CLIP_MS, duration_ms),
        ]
    }

    /// …and the whole segment list for a match with `clips` between them.
    fn with_bookends(duration_ms: u64, clips: &[(u64, u64)]) -> Vec<(u64, u64)> {
        let [opening, closing] = bookends(duration_ms);
        let mut all = vec![opening];
        all.extend_from_slice(clips);
        all.push(closing);
        all
    }

    /// Plays `duration_ms` of ball and one player, scoring at each time in
    /// `goals` and striking a chance at each time in `chances`, then finishes
    /// keeping only `kept`.
    fn record(
        duration_ms: u64,
        goals: &[u64],
        chances: &[u64],
        kept: &[u64],
    ) -> ResultMatchPositionData {
        let mut data = ResultMatchPositionData::new().with_scope(RecordingScope::Goals);
        let mut t = 30;
        while t <= duration_ms {
            if goals.contains(&t) {
                data.mark_goal(t);
            }
            if chances.contains(&t) {
                data.mark_chance(t);
            }
            let drift = (t / 30) as f32;
            data.add_ball_positions(t, Vector3::new(drift, 272.0, 0.0));
            data.add_player_positions(7, t, Vector3::new(drift, 200.0, 0.0));
            t += 30;
        }
        data.finish_retaining(duration_ms, kept);
        data
    }

    #[test]
    fn a_kept_chance_is_clipped_exactly_like_a_goal() {
        let data = record(120_000, &[], &[60_000], &[60_000]);
        assert_eq!(
            data.recorded_segments(),
            Some(&with_bookends(120_000, &[(55_000, 65_000)])[..])
        );
        assert!(
            !data.ball.iter().any(|item| {
                (10_000..55_000).contains(&item.timestamp)
                    || (65_000..110_000).contains(&item.timestamp)
            }),
            "a chance clip kept samples outside its window"
        );
    }

    #[test]
    fn a_chance_the_match_sheet_dropped_leaves_nothing_behind() {
        // Marked, held for the whole ten seconds, and then not chosen. Both the
        // segment AND the samples have to go: a segment list is what the viewer
        // navigates by, so footage outside it is bytes nobody can ever reach.
        let data = record(120_000, &[30_000], &[60_000, 90_000], &[]);

        assert_eq!(
            data.recorded_segments(),
            Some(&with_bookends(120_000, &[(25_000, 35_000)])[..])
        );
        assert!(
            !data
                .ball
                .iter()
                .any(|item| item.timestamp >= 55_000 && item.timestamp <= 95_000),
            "the dropped chances left their samples in the recording"
        );
        let player = data.players.get(&7).expect("the player was recorded");
        assert!(
            !player
                .iter()
                .any(|item| item.timestamp >= 55_000 && item.timestamp <= 95_000),
            "the dropped chances left the player's samples in the recording"
        );
    }

    #[test]
    fn a_goalless_match_can_still_have_a_reel() {
        // What this whole feature is for. Nil-nil used to record literally
        // nothing and the viewer said so; now the chances are the body of the
        // recording and the bookends are its two ends.
        let data = record(120_000, &[], &[39_000, 81_000], &[39_000, 81_000]);
        assert_eq!(
            data.recorded_segments(),
            Some(&with_bookends(120_000, &[(34_000, 44_000), (76_000, 86_000)])[..])
        );
        assert!(!data.is_empty());
    }

    #[test]
    fn a_chance_that_became_a_goal_is_one_clip_rather_than_two() {
        // The save and the rebound put away two seconds later. The shortlist
        // drops the chance (see `HighlightSelector`), and what is left is the
        // goal's own window — not an overlapping pair for the viewer to
        // reconcile.
        let data = record(120_000, &[63_000], &[60_000], &[]);
        assert_eq!(
            data.recorded_segments(),
            Some(&with_bookends(120_000, &[(58_000, 68_000)])[..])
        );
    }

    #[test]
    fn overlapping_clips_of_different_kinds_merge() {
        // If the shortlist DOES keep a chance next to a goal — a different
        // team's, at the other end — the two ranges still have to come out as
        // one segment.
        let data = record(120_000, &[60_000], &[66_000], &[66_000]);
        assert_eq!(
            data.recorded_segments(),
            Some(&with_bookends(120_000, &[(55_000, 71_000)])[..])
        );

        let stamps: Vec<u64> = data.ball.iter().map(|item| item.timestamp).collect();
        let mut sorted = stamps.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(
            stamps, sorted,
            "the merged clip repeats or reorders samples"
        );
    }

    /// A change, and the shape of its clip: almost nothing in front of it and
    /// the whole of the window behind it.
    ///
    /// The post-roll is the load-bearing number. A substitution stops the
    /// match for its beats and then lets the football go with both men still
    /// walking, so everything anybody wants to see is on this side of the
    /// mark — and a clip cut like a goal's, five seconds either side, would
    /// lead the viewer to a marker whose footage stops halfway through the
    /// thing it marks.
    #[test]
    fn a_change_is_clipped_forwards_rather_than_backwards() {
        let mut data = ResultMatchPositionData::new().with_scope(RecordingScope::Goals);
        let mut t = 30;
        while t <= 120_000 {
            if t == 60_000 {
                data.mark_substitution(t);
            }
            let drift = (t / 30) as f32;
            data.add_ball_positions(t, Vector3::new(drift, 272.0, 0.0));
            data.add_player_positions(7, t, Vector3::new(drift, 200.0, 0.0));
            t += 30;
        }
        data.finish(120_000);

        assert_eq!(
            data.recorded_segments(),
            Some(
                &with_bookends(
                    120_000,
                    &[(
                        60_000 - SUBSTITUTION_CLIP_PRE_ROLL_MS,
                        60_000 + SUBSTITUTION_CLIP_POST_ROLL_MS,
                    )],
                )[..]
            )
        );
        // What decides how long a window runs is now one thing and one thing
        // only: the close-up the camera spends on the men coming on, and the
        // pan across them. The clip has to outlast the fullest window either
        // side can ask for — three changes each, six men in one shot — and
        // leave something over for the restart behind it, or a marker leads to
        // footage that stops halfway through the change it marks.
        use crate::r#match::SubstitutionBreak;
        assert!(
            SUBSTITUTION_CLIP_POST_ROLL_MS >= SubstitutionBreak::window_ms(6) + 7_500,
            "the clip stops before the last man of a six-man change is on"
        );
    }

    /// A change is never speculative. Only a chance is settled at the whistle;
    /// the board went up and two men crossed the line, and no shortlist has
    /// anything to say about that.
    #[test]
    fn a_change_survives_a_shortlist_that_kept_nothing() {
        let mut data = ResultMatchPositionData::new().with_scope(RecordingScope::Goals);
        let mut t = 30;
        while t <= 120_000 {
            if t == 30_000 {
                data.mark_chance(t);
            }
            if t == 60_000 {
                data.mark_substitution(t);
            }
            data.add_ball_positions(t, Vector3::new((t / 30) as f32, 272.0, 0.0));
            t += 30;
        }
        data.finish_retaining(120_000, &[]);

        assert_eq!(
            data.recorded_segments(),
            Some(
                &with_bookends(
                    120_000,
                    &[(
                        60_000 - SUBSTITUTION_CLIP_PRE_ROLL_MS,
                        60_000 + SUBSTITUTION_CLIP_POST_ROLL_MS,
                    )],
                )[..]
            ),
            "the dropped chance took the substitution with it"
        );
    }

    #[test]
    fn a_full_recording_ignores_the_shortlist_entirely() {
        // `.dev/match` and the calibration harness read the whole match back
        // off the recording. A prune that ran here would gut them silently —
        // and the shortlist they are handed is the same one the game uses.
        let mut data = ResultMatchPositionData::new().with_scope(RecordingScope::Full);
        let mut t = 30;
        while t <= 60_000 {
            if t == 30_000 {
                data.mark_chance(t);
            }
            let drift = (t / 30) as f32;
            data.add_ball_positions(t, Vector3::new(drift, 272.0, 0.0));
            t += 30;
        }
        data.finish_retaining(60_000, &[]);

        assert_eq!(data.recorded_segments(), None);
        assert_eq!(data.ball.len(), 2_000, "samples went missing");
    }
}
