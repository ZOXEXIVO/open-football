use crate::PlayerPositionType;
use crate::r#match::engine::ball::ball::contest::interception::InterceptionContest;
use crate::r#match::engine::ball::ball::motion::Reception;
use crate::r#match::engine::ball::ball::{
    Ball, CONTROL_DISTANCE, LOOSE_CLAIM_DISTANCE, RunUpPhase,
};
use crate::r#match::engine::set_pieces::CornerRoutine;
use crate::r#match::engine::teamplay::possession::TeamPossession;
use crate::r#match::player::strategies::players::DefensiveRole;
use crate::r#match::player::strategies::players::ops::defender_skill::DefenderSkillProfile;
use crate::r#match::player::strategies::players::ops::goalkeeper_skill::GoalkeeperSkillProfile;
use crate::r#match::player::strategies::players::ops::marker_evasion::MarkerRead;
use crate::r#match::player::strategies::players::ops::midfielder_skill::MidfielderSkillProfile;
use crate::r#match::position_players::PlayerFieldData;
use crate::r#match::shared_states::ChasePath;
use crate::r#match::{
    DefensiveDuty, MatchField, MatchObjectsPositions, MatchPlayerCollection, MatchPlayerLite,
    PassOriginRestart, PlayerSide, ShotTarget, Space, SpatialGrid,
};
use nalgebra::Vector3;
use std::cell::{Cell, RefCell};
use std::slice::Iter;

pub struct GameTickContext {
    pub positions: MatchObjectsPositions,
    pub grid: SpatialGrid,
    pub ball: BallMetadata,
    pub space: Space,
    /// Per-side first-to-the-ball table, recomputed whenever the ball
    /// view refreshes. Replaces the per-player O(N) roster scan in the
    /// dispatcher's loose-ball force/yield overrides (22 players × ~44
    /// entries per un-owned tick) with an O(1) lookup per player.
    pub chase: LooseBallChase,
    /// Once-per-tick join of the on-pitch roster (`context.players.
    /// entries`) with the live position store. The `teammates()/
    /// opponents()` iterators and the per-player team aggregates
    /// (`is_best_player_to_chase_ball`, `is_teammate_chasing_ball`)
    /// previously re-did an id→position hash probe (and a `by_id` skill
    /// lookup) PER ELEMENT PER CALL — with several calls per player per
    /// tick that was the engine's dominant hidden cost. The join pays
    /// ~22 probes once per full tick; every consumer then walks a
    /// contiguous array.
    pub roster: RosterJoin,
    /// Per-(player, tick) memo for aggregate queries a single player's
    /// state machine recomputes several times within one tick (e.g.
    /// `is_control_ball` is reached via `should_transition_to_walking`
    /// AND `should_push_up` in one `DefenderStanding::process`). Each
    /// value is a deterministic function of the asking player + the
    /// FROZEN tick snapshot, so memoizing per (player, tick) is
    /// bit-identical. NB: these queries are NOT team-level — several
    /// compare a teammate's distance-to-ball against the ASKING player's
    /// own position — so the key MUST be the player, not the team.
    /// Players are processed sequentially, so one slot suffices; it
    /// resets whenever the (player, tick) changes. The accessors carry a
    /// `debug_assert` recompute-and-compare on every hit so a memo bug
    /// panics in debug/test runs (it already caught a wrong team-level
    /// assumption here).
    pub player_agg_cache: RefCell<PlayerTickCache>,
    pub(crate) decision: DecisionReads,
    /// Cross-tick per-player memos for the role skill profiles — see
    /// `DefenderSkillProfile::from_player_memo`. Lives on the tick
    /// context (single match thread) rather than `MatchPlayer` so the
    /// player stays `Sync` for the parallel league/world harnesses.
    pub profile_memos: RefCell<ProfileMemos>,
    /// Which side holds the ball, once per tick, for every reader.
    pub possession: TeamPossession,
}

/// The role's tempo, steering and transition checks share the same geometry
/// after redirects. Only cache values independent of fatigue here. Condition
/// can change between the role's initial read and its state handler.
#[derive(Default)]
pub(crate) struct DecisionReads {
    player: Cell<Option<u32>>,
    pub anchor: Cell<Option<Vector3<f32>>>,
    pub duty: Cell<Option<DefensiveDuty>>,
    pub line_x: Cell<Option<f32>>,
    pub compact_y: Cell<Option<f32>>,
    pub defensive_slot: Cell<Option<Vector3<f32>>>,
    pub box_stage: Cell<Option<f32>>,
    pub outfield_chase: Cell<Option<bool>>,
    pub defender_mark: Cell<Option<Option<MatchPlayerLite>>>,
    pub midfielder_mark: Cell<Option<Option<MatchPlayerLite>>>,
}

pub(crate) struct DecisionScope<'a>(&'a DecisionReads);

impl Drop for DecisionScope<'_> {
    fn drop(&mut self) {
        self.0.player.set(None);
    }
}

impl DecisionReads {
    #[inline]
    pub fn begin(&self, id: u32) -> DecisionScope<'_> {
        debug_assert!(self.player.get().is_none());
        self.player.set(Some(id));
        self.anchor.set(None);
        self.duty.set(None);
        self.line_x.set(None);
        self.compact_y.set(None);
        self.defensive_slot.set(None);
        self.box_stage.set(None);
        self.outfield_chase.set(None);
        self.defender_mark.set(None);
        self.midfielder_mark.set(None);
        DecisionScope(self)
    }

    #[inline]
    pub fn read<T: Copy + PartialEq>(
        &self,
        id: u32,
        slot: &Cell<Option<T>>,
        compute: impl FnOnce() -> T,
    ) -> T {
        // Instrumented builds count individual possession, slot and leash reads.
        if cfg!(feature = "match-logs") || self.player.get() != Some(id) {
            return compute();
        }
        if let Some(value) = slot.get() {
            debug_assert!(value == compute(), "decision read changed for player {id}");
            return value;
        }
        let value = compute();
        slot.set(Some(value));
        value
    }
}

/// Cross-tick `(player_id, packed key, profile)` memo rows for the role
/// skill profiles. The profiles are pure functions of static skills plus
/// a handful of slowly-moving integers (condition, jadedness, minute,
/// pressure counts — all packed into the key by the profile's
/// `memo_key`), yet cost ~40 `powf` curve evaluations to build. Rows are
/// keyed by player id (≤ 22 on-pitch entries — a linear scan is cheaper
/// than any table at this size) and overwritten in place when the key
/// moves.
#[derive(Default)]
pub struct ProfileMemos {
    defender: Vec<(u32, u64, DefenderSkillProfile)>,
    midfielder: Vec<(u32, u64, MidfielderSkillProfile)>,
    goalkeeper: Vec<(u32, u64, GoalkeeperSkillProfile)>,
    /// Keyless rows: the guard receiver-threat blend
    /// (`DefenderGuardingState::receiver_threat`) reads only static
    /// in-match skills, so a value computed once holds for the whole
    /// match — no invalidation key needed.
    receiver_threat: Vec<(u32, f32)>,
}

impl ProfileMemos {
    fn new() -> Self {
        ProfileMemos {
            defender: Vec::with_capacity(24),
            midfielder: Vec::with_capacity(24),
            goalkeeper: Vec::with_capacity(4),
            receiver_threat: Vec::with_capacity(24),
        }
    }

    #[inline]
    pub fn receiver_threat_get(&self, player_id: u32) -> Option<f32> {
        self.receiver_threat
            .iter()
            .find(|(id, _)| *id == player_id)
            .map(|(_, v)| *v)
    }

    pub fn receiver_threat_put(&mut self, player_id: u32, value: f32) {
        self.receiver_threat.push((player_id, value));
    }

    #[inline]
    pub fn goalkeeper_get(&self, player_id: u32, key: u64) -> Option<GoalkeeperSkillProfile> {
        self.goalkeeper
            .iter()
            .find(|(id, k, _)| *id == player_id && *k == key)
            .map(|(_, _, p)| *p)
    }

    pub fn goalkeeper_put(&mut self, player_id: u32, key: u64, profile: GoalkeeperSkillProfile) {
        if let Some(row) = self
            .goalkeeper
            .iter_mut()
            .find(|(id, _, _)| *id == player_id)
        {
            *row = (player_id, key, profile);
        } else {
            self.goalkeeper.push((player_id, key, profile));
        }
    }

    #[inline]
    pub fn defender_get(&self, player_id: u32, key: u64) -> Option<DefenderSkillProfile> {
        self.defender
            .iter()
            .find(|(id, k, _)| *id == player_id && *k == key)
            .map(|(_, _, p)| *p)
    }

    pub fn defender_put(&mut self, player_id: u32, key: u64, profile: DefenderSkillProfile) {
        if let Some(row) = self.defender.iter_mut().find(|(id, _, _)| *id == player_id) {
            *row = (player_id, key, profile);
        } else {
            self.defender.push((player_id, key, profile));
        }
    }

    #[inline]
    pub fn midfielder_get(&self, player_id: u32, key: u64) -> Option<MidfielderSkillProfile> {
        self.midfielder
            .iter()
            .find(|(id, k, _)| *id == player_id && *k == key)
            .map(|(_, _, p)| *p)
    }

    pub fn midfielder_put(&mut self, player_id: u32, key: u64, profile: MidfielderSkillProfile) {
        if let Some(row) = self
            .midfielder
            .iter_mut()
            .find(|(id, _, _)| *id == player_id)
        {
            *row = (player_id, key, profile);
        } else {
            self.midfielder.push((player_id, key, profile));
        }
    }
}

/// One player's cached per-tick aggregates. `None` = not computed yet for
/// the current (player, tick). Extend in lockstep with the
/// `TeamOperationsImpl` accessors that fill them.
pub struct PlayerTickCache {
    player_id: u32,
    tick: u64,
    pub is_teammate_chasing_ball: Option<bool>,
    pub counter_window: Option<bool>,
    pub is_attack_ready: Option<bool>,
    pub is_best_to_chase_ball: Option<bool>,
    pub defensive_role: Option<DefensiveRole>,
    /// Role skill profiles — ~26 banded skill reads + ~40 `powf` curve
    /// evaluations each, and a state machine reaches `from_ctx` several
    /// times within one tick (velocity() and process() both consult
    /// them). Every input is tick-frozen (skills static, condition
    /// updated once before the state runs, grid/ball snapshots), so the
    /// memo is bit-identical.
    ///
    /// The defender slot carries the condition/jadedness it was built at
    /// as well: the goal-side rule reads a profile *before* dispatch, and
    /// dispatch is what applies the tick's fatigue, so this one memo can
    /// legitimately be asked for a profile on both sides of a condition
    /// change. See `DefenderSkillProfile::from_ctx`.
    pub defender_profile: Option<(u32, DefenderSkillProfile)>,
    pub midfielder_profile: Option<MidfielderSkillProfile>,
    /// The keeper's profile, keyed on his vitals like `defender_profile`:
    /// the resting states ask for it from `velocity()`, `process()` and the
    /// rest position every tick, and the cross-tick memo behind it sits
    /// out of cache by the time the next keeper tick comes round.
    pub goalkeeper_profile: Option<(u32, GoalkeeperSkillProfile)>,
    /// Deepest outfield opponent's x (the offside line) as computed by
    /// `MidfielderAttackSupportingState::is_offside_risk` — a roster
    /// min-scan that does not depend on the candidate position being
    /// tested, yet ran once per candidate. `Some(inner)` = computed this
    /// tick (`inner` = the scan's `Option<f32>`).
    pub offside_last_defender_x: Option<Option<f32>>,
    /// Squared distance to the nearest query-visible opponent / teammate
    /// (grid entry set; `f32::INFINITY` = none). Backs the `exists(r)`
    /// fast path — states probe several radii per tick and each probe
    /// used to walk the grid window; one whole-board min per (player,
    /// tick) answers them all exactly (`nearest ≤ r²` ⇔ the query
    /// iterator is non-empty).
    pub nearest_opponent_sq: Option<f32>,
    pub nearest_teammate_sq: Option<f32>,
    /// Passer-side invariants of the pass evaluator, recomputed
    /// identically for EVERY candidate receiver — and some states run
    /// `find_best_pass_option` several times within one tick. Both are
    /// pure over the frozen snapshot + the passer's own frozen
    /// condition, and cached only when the passer IS the slot player
    /// (`evaluate_pass` keeps an explicit passer arg for generality,
    /// but every live call site passes `ctx.player`).
    pub pass_pressure_factor: Option<f32>,
    /// `(passing_execution, long_passing)` composite pair backing
    /// `PassEvaluator::calculate_passer_ability` — only the per-
    /// candidate distance blend varies between calls.
    pub passing_composites: Option<(f32, f32)>,
    /// `KeeperRestPosition::for_keeper` — a resting keeper's `velocity()`
    /// and `process()` both ask it every tick, and each ask prices his
    /// profile and a `powf` depth curve. Keyed on condition and
    /// jadedness as well, like `defender_profile`, so it can never
    /// answer across a fatigue step.
    pub keeper_rest: Option<(u32, Vector3<f32>)>,
    /// `MarkerEvasion::read` — a runner's `evade` and `burst` both ask it
    /// each tick, and the box movement asks again. Keyed on condition, the
    /// one input (through `mover_quality`) that moves inside a tick.
    pub marker_read: Option<(i16, Option<MarkerRead>)>,
}

impl Default for PlayerTickCache {
    fn default() -> Self {
        Self::new()
    }
}

impl PlayerTickCache {
    pub fn new() -> Self {
        PlayerTickCache {
            player_id: 0,
            // u64::MAX is never a real tick, so the first access always
            // resets.
            tick: u64::MAX,
            is_teammate_chasing_ball: None,
            counter_window: None,
            is_attack_ready: None,
            is_best_to_chase_ball: None,
            defensive_role: None,
            defender_profile: None,
            midfielder_profile: None,
            goalkeeper_profile: None,
            offside_last_defender_x: None,
            nearest_opponent_sq: None,
            nearest_teammate_sq: None,
            pass_pressure_factor: None,
            passing_composites: None,
            keeper_rest: None,
            marker_read: None,
        }
    }

    /// Mutable view keyed to `(player_id, tick)`. Clears all cached fields
    /// whenever the player or tick changes.
    pub fn slot_mut(&mut self, player_id: u32, tick: u64) -> &mut Self {
        if self.player_id != player_id || self.tick != tick {
            self.player_id = player_id;
            self.tick = tick;
            self.is_teammate_chasing_ball = None;
            self.counter_window = None;
            self.is_attack_ready = None;
            self.is_best_to_chase_ball = None;
            self.defensive_role = None;
            self.defender_profile = None;
            self.midfielder_profile = None;
            self.goalkeeper_profile = None;
            self.offside_last_defender_x = None;
            self.nearest_opponent_sq = None;
            self.nearest_teammate_sq = None;
            self.pass_pressure_factor = None;
            self.passing_composites = None;
            self.keeper_rest = None;
            self.marker_read = None;
        }
        self
    }
}

impl GameTickContext {
    pub fn new(field: &MatchField, players: &MatchPlayerCollection) -> Self {
        let mut grid = SpatialGrid::new();
        grid.update(field);
        let positions = MatchObjectsPositions::from(field);
        let mut chase = LooseBallChase::new();
        chase.update(&positions, &field.ball);
        let mut roster = RosterJoin::new();
        roster.update(players, &positions);
        GameTickContext {
            ball: BallMetadata::from(field),
            positions,
            grid,
            space: Space::from(field),
            chase,
            roster,
            player_agg_cache: RefCell::new(PlayerTickCache::new()),
            decision: DecisionReads::default(),
            profile_memos: RefCell::new(ProfileMemos::new()),
            possession: TeamPossession::read(field),
        }
    }

    #[inline]
    pub fn update(&mut self, field: &MatchField, players: &MatchPlayerCollection) {
        self.ball.update(field);
        self.positions.update(field);
        self.grid.update(field);
        self.space.update(field);
        // `chase` is NOT refreshed here: its only readers run in play_players,
        // and `refresh_ball` (between play_ball and play_players) rebuilds it
        // against the post-physics ball anyway.
        self.roster.update(players, &self.positions);
    }

    /// Cheaper refresh used during shot-flight light ticks where only
    /// the two goalkeepers run AI. Skips `Space` (raycast / pass-line
    /// scratchpad) because GK strategies don't read it — they react off
    /// `BallMetadata::cached_shot_target` and live positions. Keeps
    /// ball + player positions + spatial grid in sync so the keeper's
    /// distance-to-ball and chase decisions stay correct.
    #[inline]
    pub fn update_for_goalkeeper_shot(
        &mut self,
        field: &MatchField,
        players: &MatchPlayerCollection,
    ) {
        self.ball.update(field);
        self.positions.update(field);
        self.grid.update(field);
        self.chase.update(&self.positions, &field.ball);
        self.roster.update(players, &self.positions);
        self.possession.update(field);
    }

    /// Refresh just the ball view. Used between `play_ball` and
    /// `play_players` so the dispatcher's TakeBall assignment sees the
    /// latest ownership — otherwise a player who just claimed mid-tick
    /// gets force-assigned to TakeBall because `is_owned` is still the
    /// stale tick-start value of `false`.
    #[inline]
    pub fn refresh_ball(&mut self, field: &MatchField) {
        self.ball.update(field);
        self.positions.ball.update_from(&field.ball);
        // The ball may have moved (restart, deflection inside play_ball)
        // — the chase table keys off its path, so recompute.
        self.chase.update(&self.positions, &field.ball);
        self.possession.update(field);
    }
}

/// One player in the loose-ball chase table.
#[derive(Debug, Clone, Copy)]
pub struct ChaseRow {
    pub id: u32,
    pub side: PlayerSide,
    pub eligible: bool,
    /// Ticks until he can be on the ball — see [`ChasePath`] — scaled
    /// by his role's `chase_bias`.
    pub cost: f32,
}

impl ChaseRow {
    /// Lexicographic `(cost, id)`: exactly one man per side, the same
    /// one from every asker's point of view.
    #[inline]
    fn beats(self, other: ChaseRow) -> bool {
        self.cost < other.cost || (self.cost == other.cost && self.id < other.id)
    }
}

/// Who gets to a loose ball first, per side, over the men on the pitch
/// (`positions.players.on_pitch()`). The bench stands at the off-pitch
/// sentinel and could never win a race, yet pricing it was the most
/// expensive row there is — a runner who never reaches the path walks
/// every sample of it. Players committed to an un-abortable action
/// (`chase_eligible == false`) keep a row but never hold a designation.
///
/// Priced in TIME along the ball's projected path rather than distance
/// to where it is — see [`ChasePath`] for why. The two-smallest slots
/// per side answer every election query in O(1); `should_force_takeball`
/// is "nobody on my side beats my row" and `should_yield_takeball` is
/// "the best other row beats mine by the hysteresis".
///
/// A pass in flight ends where its receiver takes it: the path every
/// row is priced on stops at his collection point ([`ChasePath::end_at`]),
/// so the defending side's man races to where the pass is collected
/// rather than along a roll the ball will never complete.
pub struct LooseBallChase {
    left: [Option<ChaseRow>; 2],
    right: [Option<ChaseRow>; 2],
    rows: [ChaseRow; PlayerFieldData::CAPACITY],
    /// Validated hints into the rows. Collisions and stale hints after a
    /// substitution fall back to the original scan.
    by_id: [u8; 64],
    len: usize,
    end: Option<PathEnd>,
}

/// Where a pass in flight is going to be taken, and by whom.
#[derive(Debug, Clone, Copy)]
pub struct PathEnd {
    pub receiver: u32,
    pub point: Vector3<f32>,
    /// Ticks from now.
    pub tick: f32,
    /// Only a clear reception has a dependable arrival time. A contested
    /// pass uses the runner's chase estimate, which calls for full effort.
    pub uncontested: bool,
}

impl LooseBallChase {
    pub fn new() -> Self {
        LooseBallChase {
            left: [None; 2],
            right: [None; 2],
            rows: [ChaseRow {
                id: 0,
                side: PlayerSide::Left,
                eligible: false,
                cost: f32::INFINITY,
            }; PlayerFieldData::CAPACITY],
            by_id: [0; 64],
            len: 0,
            end: None,
        }
    }

    /// Stop the chase path at the first touch the receiver can make.
    fn cap_at_receiver(
        positions: &MatchObjectsPositions,
        ball: &Ball,
        path: &mut ChasePath,
    ) -> Option<PathEnd> {
        (ball.flags.in_flight_state > 0)
            .then_some(ball.pass_target_player_id)
            .flatten()
            .and_then(|id| positions.players.get(id))
            .filter(|meta| meta.chase_eligible)
            .map(|meta| {
                let reception = ball.pending_pass_aim.and_then(|aim| {
                    ChasePath::receiving(
                        aim,
                        meta.position,
                        meta.max_speed,
                        positions.ball.position,
                        positions.ball.velocity,
                        positions
                            .players
                            .on_pitch()
                            .iter()
                            .filter(|m| m.side != meta.side)
                            .map(|m| (m.position, m.max_speed)),
                    )
                });
                let tick = reception.map_or_else(
                    || path.time_to_reach(meta.position, meta.max_speed, CONTROL_DISTANCE),
                    |(_, tick)| tick,
                );
                PathEnd {
                    receiver: meta.player_id,
                    point: path.end_at(tick),
                    tick,
                    uncontested: reception.is_some(),
                }
            })
    }

    pub fn update(&mut self, positions: &MatchObjectsPositions, ball: &Ball) {
        let mut path = ChasePath::project(&positions.ball, ball.field_width, ball.field_height);
        self.end = Self::cap_at_receiver(positions, ball, &mut path);
        // The receiving team knows the intended pass. Opponents must
        // read it before they can be selected to run for it.
        let since_strike = ball
            .current_tick_cached
            .saturating_sub(ball.last_release_tick) as f32;
        let knowing_side = ball
            .pass_target_player_id
            .and_then(|id| positions.players.side(id));
        self.left = [None; 2];
        self.right = [None; 2];
        self.len = 0;
        // The lane, for the readiness half of the clock below, measured
        // from where the ball was struck.
        let release = ball.last_release_position;
        let ball_vel = positions.ball.velocity;
        // Once the longest reaction delay has elapsed, every player is
        // ready regardless of their distance from the passing lane.
        let waiting = since_strike < InterceptionContest::read_delay(0.0);
        let stance = ball.intercept_set.filter(|_| knowing_side.is_some());
        let lane = if waiting && stance.is_none() {
            let speed = ball_vel.x.hypot(ball_vel.y);
            (speed > 1e-3).then(|| (ball_vel.x / speed, ball_vel.y / speed))
        } else {
            None
        };
        for (slot, meta) in positions.players.on_pitch().iter().enumerate() {
            let read_wait = if !waiting || Some(meta.side) == knowing_side {
                0.0
            } else {
                // Use the contest's snapshot. For a loose release without
                // one, estimate the stance from the player's motion.
                let set = if let Some(mask) = stance {
                    mask & (1u64 << slot) != 0
                } else {
                    lane.is_some_and(|(dx, dy)| {
                        let offset = meta.position - meta.velocity * since_strike - release;
                        offset.x * dx + offset.y * dy > 0.0
                            && InterceptionContest::is_set_for_it(
                                (offset.x * dy - offset.y * dx).abs(),
                            )
                    })
                };
                let read = if knowing_side.is_some() {
                    meta.read
                } else {
                    InterceptionContest::TYPICAL_READ
                };
                (InterceptionContest::chase_delay(read, set) - since_strike).max(0.0)
            };
            let row = ChaseRow {
                id: meta.player_id,
                side: meta.side,
                eligible: meta.chase_eligible && read_wait <= 0.0,
                cost: (read_wait
                    + path.time_to_reach(meta.position, meta.max_speed, LOOSE_CLAIM_DISTANCE))
                    * meta.chase_bias,
            };
            self.by_id[row.id as usize % self.by_id.len()] = self.len as u8;
            self.rows[self.len] = row;
            self.len += 1;
            if !row.eligible {
                continue;
            }
            let slots = match meta.side {
                PlayerSide::Left => &mut self.left,
                PlayerSide::Right => &mut self.right,
            };
            match slots[0] {
                None => slots[0] = Some(row),
                Some(best) if row.beats(best) => {
                    slots[1] = slots[0];
                    slots[0] = Some(row);
                }
                Some(_) => match slots[1] {
                    None => slots[1] = Some(row),
                    Some(second) if row.beats(second) => slots[1] = Some(row),
                    Some(_) => {}
                },
            }
        }
    }

    /// Every player's row, in position-store order.
    #[inline]
    pub fn rows(&self) -> &[ChaseRow] {
        &self.rows[..self.len]
    }

    #[inline]
    pub(crate) fn row(&self, id: u32) -> Option<&ChaseRow> {
        let index = self.by_id[id as usize % self.by_id.len()] as usize;
        self.rows()
            .get(index)
            .filter(|row| row.id == id)
            .or_else(|| self.rows().iter().find(|row| row.id == id))
    }

    /// This player's time to the ball. `None` only for an id that is not
    /// in the position store.
    #[inline]
    pub fn cost_of(&self, id: u32) -> Option<f32> {
        self.row(id).map(|r| r.cost)
    }

    /// Lexicographic-min `(cost, id)` eligible row on `side`, excluding
    /// `exclude_id` (the asking player). `None` only when the side has
    /// no other eligible row.
    #[inline]
    pub fn best_other(&self, side: PlayerSide, exclude_id: u32) -> Option<ChaseRow> {
        let slots = match side {
            PlayerSide::Left => &self.left,
            PlayerSide::Right => &self.right,
        };
        match slots[0] {
            Some(best) if best.id != exclude_id => Some(best),
            Some(_) => slots[1],
            None => None,
        }
    }

    #[inline]
    pub fn best(&self, side: PlayerSide) -> Option<ChaseRow> {
        match side {
            PlayerSide::Left => self.left[0],
            PlayerSide::Right => self.right[0],
        }
    }

    /// Is this player his side's designated chaser for the loose ball —
    /// no other eligible row on his side beats his?
    ///
    /// Shared so the questions that must agree cannot drift apart —
    /// `PlayerFieldPositionGroup::should_force_takeball`, which sends
    /// him after it, `TeamOperationsImpl::is_best_player_to_chase_ball`,
    /// which the state trees ask, and `DefensiveRecovery::depth_override`,
    /// which must not then turn him round and run him at his own goal.
    #[inline]
    pub fn is_designated(&self, side: PlayerSide, id: u32) -> bool {
        let Some(mine) = self.row(id) else {
            return true;
        };
        if !mine.eligible {
            return false;
        }
        match self.best_other(side, id) {
            Some(best) => !best.beats(*mine),
            None => true,
        }
    }

    /// May this man go for the ball at all — not mid-way through an
    /// action he cannot abort, and past his read of the strike?
    #[inline]
    pub fn may_go(&self, id: u32) -> bool {
        self.row(id).is_none_or(|r| r.eligible)
    }

    /// Where the pass in flight, if there is one, is going to be taken.
    #[inline]
    pub fn path_end(&self) -> Option<PathEnd> {
        self.end
    }
}

impl Default for LooseBallChase {
    fn default() -> Self {
        Self::new()
    }
}

/// One on-pitch player in the per-tick roster join: the static
/// `PlayerEntry` fields and the live position/velocity copied from the
/// position store.
#[derive(Clone, Copy)]
pub struct RosterEntryLive {
    pub id: u32,
    pub team_id: u32,
    /// The entry's tactical position — same snapshot semantics as
    /// `PlayerEntry::position` (match-start, refreshed on substitution),
    /// which is what `MatchPlayerLite::tactical_positions` carried.
    pub position_type: PlayerPositionType,
    pub position: Vector3<f32>,
    pub velocity: Vector3<f32>,
}

/// Once-per-tick join of `MatchPlayerCollection::entries` (the on-pitch
/// roster, entries order) with the live position store. Iteration order,
/// element set, and joined values are exactly what the per-call
/// `entries.iter() + positions.players.position(id)` path produced —
/// consumers are bit-identical, they just stop hashing per element.
pub struct RosterJoin {
    entries: Vec<RosterEntryLive>,
    /// Direct hint for a named opponent (carrier or marking target).
    /// Colliding ids fall back to the ordered roster.
    by_id: [u8; 64],
    /// Per-team entry indices, ascending — the team-filtered iterators
    /// (`teammates().all()`, `opponents().all()`, by-position variants)
    /// walk only their ~11 relevant entries instead of filtering all 22
    /// per call. Ascending indices reproduce the full-walk yield order
    /// exactly.
    team_rows: [(u32, Vec<u8>); 2],
    /// Each end of the pitch has one shared back line per roster snapshot.
    back_lines: [Cell<Option<BackLine>>; 2],
}

#[derive(Clone, Copy)]
struct BackLine {
    team_id: u32,
    width: usize,
    average_x: Option<f32>,
}

impl RosterJoin {
    pub fn new() -> Self {
        RosterJoin {
            entries: Vec::with_capacity(22),
            by_id: [0; 64],
            team_rows: [(0, Vec::with_capacity(12)), (0, Vec::with_capacity(12))],
            back_lines: [const { Cell::new(None) }; 2],
        }
    }

    pub fn update(&mut self, players: &MatchPlayerCollection, positions: &MatchObjectsPositions) {
        self.back_lines.iter().for_each(|line| line.set(None));
        let n = players.entries.len();
        let mut changed = self.entries.len() != n;
        self.entries.truncate(n);
        for (i, entry) in players.entries.iter().enumerate() {
            // Field and roster start in the same order. A substitution
            // can separate them, so verify the id before using that slot.
            let (position, velocity) = match positions.players.on_pitch().get(i) {
                Some(p) if p.player_id == entry.id => (p.position, p.velocity),
                _ => positions.players.pos_vel(entry.id),
            };
            let live = RosterEntryLive {
                id: entry.id,
                team_id: entry.team_id,
                position_type: entry.position,
                position,
                velocity,
            };
            if let Some(slot) = self.entries.get_mut(i) {
                changed |= slot.id != entry.id || slot.team_id != entry.team_id;
                *slot = live;
            } else {
                self.entries.push(live);
            }
        }

        // Positions and roles change independently of the two indices.
        if !changed {
            return;
        }
        self.team_rows[0].1.clear();
        self.team_rows[1].1.clear();
        for (i, e) in self.entries.iter().enumerate() {
            self.by_id[e.id as usize % self.by_id.len()] = i as u8;
            let row = if self.team_rows[0].1.is_empty() || self.team_rows[0].0 == e.team_id {
                self.team_rows[0].0 = e.team_id;
                &mut self.team_rows[0].1
            } else {
                self.team_rows[1].0 = e.team_id;
                &mut self.team_rows[1].1
            };
            row.push(i as u8);
        }
    }

    #[inline]
    pub(crate) fn get(&self, id: u32) -> Option<&RosterEntryLive> {
        let index = self.by_id[id as usize % self.by_id.len()] as usize;
        self.entries
            .get(index)
            .filter(|entry| entry.id == id)
            .or_else(|| self.entries.iter().find(|entry| entry.id == id))
    }

    /// Average only the defenders still in the line, in roster order.
    /// An empty line falls back to the asking player's x at the call site.
    #[inline]
    pub(crate) fn back_line_x(&self, team_id: u32, side: PlayerSide, width: usize) -> Option<f32> {
        let cached = &self.back_lines[side as usize];
        if let Some(line) = cached.get()
            && line.team_id == team_id
            && line.width == width
        {
            return line.average_x;
        }
        let length = width as f32;
        let limit = length * 0.60;
        let (sum, count) = self
            .iter_team(team_id)
            .filter(|p| p.position_type.is_defender() && !p.position_type.is_defensive_midfielder())
            .map(|p| p.position.x)
            .filter(|&x| match side {
                PlayerSide::Left => (0.0..=limit).contains(&x),
                PlayerSide::Right => (0.0..=limit).contains(&(length - x)),
            })
            .fold((0.0f32, 0u32), |(s, c), x| (s + x, c + 1));
        let average_x = if count > 0 {
            Some(sum / count as f32)
        } else {
            None
        };
        cached.set(Some(BackLine {
            team_id,
            width,
            average_x,
        }));
        average_x
    }

    /// Entry indices for `team_id` (`same == true`) or for the other
    /// team (`same == false`), ascending. Empty when no such team.
    #[inline]
    fn row(&self, team_id: u32, same: bool) -> &[u8] {
        for (tid, rows) in &self.team_rows {
            if !rows.is_empty() && ((*tid == team_id) == same) {
                return rows;
            }
        }
        &[]
    }

    /// Iterate `team_id`'s entries in entries order — the exact
    /// subsequence a full `iter().filter(team_id ==)` walk yields.
    #[inline]
    pub fn iter_team(&self, team_id: u32) -> impl Iterator<Item = &RosterEntryLive> + '_ {
        self.row(team_id, true)
            .iter()
            .map(move |&i| &self.entries[i as usize])
    }

    /// Iterate the OTHER team's entries in entries order.
    #[inline]
    pub fn iter_other_team(&self, team_id: u32) -> impl Iterator<Item = &RosterEntryLive> + '_ {
        self.row(team_id, false)
            .iter()
            .map(move |&i| &self.entries[i as usize])
    }

    #[inline]
    pub fn iter(&self) -> Iter<'_, RosterEntryLive> {
        self.entries.iter()
    }
}

impl Default for RosterJoin {
    fn default() -> Self {
        Self::new()
    }
}

pub struct BallMetadata {
    pub is_owned: bool,
    pub is_in_flight_state: usize,

    pub current_owner: Option<u32>,
    /// A receiver may be assigned the ball before he makes his first touch.
    pub controlled_by: Option<u32>,
    pub last_owner: Option<u32>,

    notified_buf: [u32; 4],
    notified_len: u8,

    pub ownership_duration: u32,
    /// Ticks spent on the ball, excluding its journey to the receiver.
    pub control_ticks: u32,
    /// Actual velocity for the carrier's footwork. The tactical velocity
    /// is zero during control so other players ignore dribbling touches.
    pub(crate) carry_velocity: Vector3<f32>,
    /// Identity of the controlled spell for a challenge spanning several ticks.
    pub(crate) carry_since: Option<u64>,
    /// How the ball reached the man who last touched it — what a
    /// first-time strike is struck off (`Poise::first_time`).
    pub reception: Option<Reception>,

    recent_buf: [u32; 5],
    recent_len: u8,

    /// Projected goal-line crossing for the current shot, if a shot is
    /// in flight. Read by the keeper's `PreparingForSave` /
    /// `Catching` states to commit to an intercept line.
    pub cached_shot_target: Option<ShotTarget>,
    /// Physics tick of the strike, shared with the save adjudication.
    pub last_shot_struck_tick: u64,

    /// How the current possession started. Persists from a restart
    /// (corner / goal-kick / throw-in / free-kick) until the ball is
    /// next brought under open-play control. Read by the corner set-up
    /// logic (taker waits for the box to load; centre-backs push up to
    /// attack the delivery).
    pub pass_origin_restart: PassOriginRestart,

    /// Tick of the most recent live rebound (dangerous parry / loose
    /// block deflection). Read by the team shot gate to suspend the
    /// shot-spacing cooldown during box scrambles. 0 = none yet.
    pub last_rebound_tick: u64,

    /// `(receiver, tick)` of the last completed pass when it was a
    /// cutback. See `Ball::last_completed_pass_cutback`.
    pub cutback_to: Option<(u32, u64)>,

    /// The last man the ball came off WITHOUT him controlling it — a parry,
    /// a spill, a block, a fumbled claim. `None` after a controlled touch:
    /// a catch, a pass, a first touch that stuck.
    pub rebounded_off: Option<u32>,

    /// Who the live pass is meant for, if one is in the air.
    ///
    /// The claim rules already give this player sole right to take the
    /// ball while it is in flight, but nothing told him to go and get
    /// it: the loose-ball chase designation went to whichever teammate
    /// happened to be nearest the landing spot. When that was somebody
    /// else — which it often is, because a pass is played AHEAD of its
    /// target — the only man allowed to receive it was not moving to it
    /// and the only man moving to it was not allowed to receive it, so
    /// the pass ran through to nobody. Read by the receiving override in
    /// `PlayerFieldPositionGroup::process`.
    pub pass_target: Option<u32>,
    /// …and where it was played to: his position plus the lead the
    /// passer gave his run (`Ball::pending_pass_aim`).
    pub pass_aim: Option<Vector3<f32>>,

    /// The player currently barred from re-collecting the ball because he
    /// released it himself and it has not travelled yet, if any.
    ///
    /// The ownership layer enforces this on its own claim paths, but the
    /// goalkeeper reaches ownership through his state machine
    /// (`Standing` → `PickingUpBall` → `CaughtBall` → `secure_ball_for`),
    /// which bypasses those paths entirely. Surfacing the bar here lets
    /// the keeper decline to go for it in the first place, instead of
    /// lunging at a ball the engine will not let him have.
    /// See `Ball::blocked_recollect_player`.
    pub recollect_blocked_player: Option<u32>,

    /// The player whose delivery this ball still is — he played it and
    /// nobody has touched it since. See `Ball::own_delivery_player`, and
    /// `KeeperDelivery`, which is what reads it: a keeper who has just
    /// thrown the ball out does not then chase it up the pitch.
    pub delivered_by: Option<u32>,

    /// The ball is in a goalkeeper's hands — uncontestable. Read by the
    /// pressing states (there is nothing to press) and by anything that
    /// would otherwise treat the keeper as a carrier who can be closed
    /// down. See `Ball::held_in_hands`.
    ///
    /// …and, since the throw-in became a throw, in the THROWER's hands
    /// for the second or two he stands on the line looking for a
    /// team-mate. The two are the same situation for everything that
    /// reads this — a man holding the ball with both hands who nobody may
    /// take it off — which is why they share the flag; where they differ
    /// is `throw_taker` below.
    pub held_in_hands: bool,
    /// When it went into them. See `Ball::hands_since_tick`.
    pub hands_since_tick: u64,
    /// **The man taking a throw-in right now**, from the tick he picks the
    /// ball up on the touchline until somebody else plays it.
    ///
    /// Read by [`ThrowInDelivery`](crate::r#match::player::strategies::
    /// common::states::ThrowInDelivery), which is the only thing that may
    /// move him while it is set: he is not dribbling, marking or making a
    /// run, he is standing over the line with the ball in his hands.
    /// See `Ball::throw_in_taker`.
    pub throw_taker: Option<u32>,
    /// **The man taking a kick-off right now**, and the team-mate the
    /// set-up put beside him to receive it.
    ///
    /// Read by [`KickoffDelivery`](crate::r#match::shared_states::KickoffDelivery),
    /// the only thing that may move him while they are set: he is not
    /// dribbling, pressing or making a run, he is standing over a dead
    /// ball on the centre mark. See `Ball::kickoff_taker`.
    pub kickoff_taker: Option<u32>,
    pub kickoff_partner: Option<u32>,
    /// `(player, team)` of the team-mate whose deliberate kick or throw-in
    /// was the last touch, if the last touch was one. Feeds the back-pass
    /// half of `BallOperationsImpl::handling_verdict`.
    pub deliberate_kick_by: Option<(u32, u32)>,
    pub received_backpass_by: Option<u32>,
    /// Goalkeeper who released the ball from his hands and is waiting for
    /// somebody else to play it before he may handle it again.
    pub hands_released_by: Option<u32>,
    /// Player an engine-level aerial contest has already awarded the ball
    /// to (`resolve_corner_contest` / `resolve_cross_contest`). Their
    /// heading state reads this to take a clean-contact roll instead of
    /// re-rolling the duel the contest just decided.
    /// See `Ball::aerial_contest_winner`.
    pub aerial_contest_winner: Option<u32>,
    /// Who a decided aerial contest is delivering the ball to
    /// (`Ball::aerial_delivery`).
    pub aerial_delivery_winner: Option<u32>,
    /// Where that delivery comes down through heading height
    /// (`AerialDelivery::target`): the spot its winner meets it on.
    pub aerial_delivery_target: Option<Vector3<f32>>,
    /// That man, when he goes up for it in his own read
    /// (`MatchPlayer::plays_his_own_header`): the ball is his, and nobody
    /// on his side is sent chasing it.
    pub aerial_award_for: Option<u32>,
    /// The ball in the air was crossed. See `Ball::pending_pass_was_cross`.
    pub pending_pass_was_cross: bool,
    /// The side whose restart the game is waiting on, until the kick or
    /// the throw is made (`Ball::restart_in_progress`).
    pub restarting_team: Option<u32>,

    /// The man a dead ball is waiting for, if one is
    /// (`Ball::awaiting_restart`).
    ///
    /// **The loose-ball election must not run on a ball that is out of
    /// play.** A restart's taker is not racing anybody — the ball is his
    /// by award — but to `should_yield_takeball` he was simply a player in
    /// `TakeBall` with a teammate nearer the ball, which for a goal kick
    /// he almost always is. So he was yielded straight back to `Standing`
    /// on the tick after every nudge and never took a step: measured, of
    /// the goal kicks whose keeper failed to arrive, **100% of them found
    /// him standing still**, a mean 15.7 m short, and the backstop
    /// teleport put the ball under him — which is the artefact
    /// [`AwaitedRestart`] exists to remove.
    ///
    /// It is also what stops the other twenty-one converging on a dead
    /// ball they are not allowed to touch.
    pub restart_taker: Option<u32>,

    /// The taker of a corner while he is CARRYING the ball to the arc, if
    /// one is (`AwaitedRestart::carrying`).
    ///
    /// He is the one player a dead ball moves with, and every rule that
    /// normally puts a man on a ball reads him as already there: the ball
    /// is at his feet, so `run_for_ball` stops him and `SetPieceHold`'s
    /// release fades to nothing. His set-piece station is what actually
    /// walks him to the flag, and this is what tells `SetPieceHold` to obey
    /// it instead of standing him down as the chaser.
    pub restart_carrier: Option<u32>,

    /// The man standing over a free kick or a penalty he has not yet
    /// kicked (`Ball::set_piece_kicker`)…
    pub set_piece_kicker: Option<u32>,
    /// …and the tick he was handed it.
    pub set_piece_handed_tick: u64,
    /// The player taking the corner, through the flight to first contact.
    pub corner_taker: Option<u32>,
    /// The routine a corner was set up for (`Ball::pending_corner_routine`).
    pub corner_routine: Option<CornerRoutine>,

    /// Where the goal-kick taker stands to take his run from, while the
    /// restart is holding for him to get there and set himself — `None`
    /// once he is running in, and for every other restart. Read by the
    /// keeper's `TakeBall`. See `GoalKickRunUp` and `KeeperGoalKick`.
    pub restart_mark: Option<Vector3<f32>>,
    /// …and whether he is on it, standing still, looking up.
    pub restart_set: bool,
    /// The goal kick in his possession was placed for a LONG kick. See
    /// `KeeperGoalKick::decided_long`.
    pub goal_kick_long: bool,
    /// The man handed a goal kick he has not yet kicked
    /// (`Ball::goal_kick_taker`).
    pub goal_kick_taker: Option<u32>,
}

impl BallMetadata {
    /// A decided aerial contest is bringing the ball to this man, or has
    /// left it his to head.
    #[inline]
    pub fn awaits_header_from(&self, player_id: u32) -> bool {
        self.aerial_delivery_winner == Some(player_id)
            || self.aerial_contest_winner == Some(player_id)
    }

    #[inline]
    pub fn notified_players(&self) -> &[u32] {
        &self.notified_buf[..self.notified_len as usize]
    }

    #[inline]
    pub fn recent_passers(&self) -> &[u32] {
        &self.recent_buf[..self.recent_len as usize]
    }

    fn update(&mut self, field: &MatchField) {
        self.is_owned = field.ball.current_owner.is_some();
        self.is_in_flight_state = field.ball.flags.in_flight_state;
        self.current_owner = field.ball.current_owner;
        self.controlled_by = field.ball.controlled_by;
        self.carry_velocity = field.ball.velocity;
        self.last_owner = field.ball.previous_owner;
        self.ownership_duration = field.ball.ownership_duration;
        self.carry_since = field
            .ball
            .carry_owner
            .filter(|id| Some(*id) == field.ball.current_owner)
            .map(|_| field.ball.carry_start_tick);
        self.control_ticks = self.carry_since.map_or(0, |since| {
            field.ball.current_tick_cached.saturating_sub(since) as u32
        });
        self.reception = field.ball.reception;

        self.notified_len = field.ball.take_ball_notified_players.len().min(4) as u8;
        for (i, &id) in field
            .ball
            .take_ball_notified_players
            .iter()
            .take(4)
            .enumerate()
        {
            self.notified_buf[i] = id;
        }

        self.recent_len = field.ball.recent_passers.len().min(5) as u8;
        for (i, entry) in field.ball.recent_passers.iter().take(5).enumerate() {
            self.recent_buf[i] = entry.player_id;
        }

        self.cached_shot_target = field.ball.cached_shot_target;
        self.last_shot_struck_tick = field.ball.last_shot_struck_tick;
        self.pass_origin_restart = field.ball.pass_origin_restart;
        self.last_rebound_tick = field.ball.last_rebound_tick;
        self.cutback_to = field
            .ball
            .last_completed_pass_receiver_id
            .filter(|_| field.ball.last_completed_pass_cutback)
            .map(|receiver| (receiver, field.ball.last_completed_pass_tick));
        self.rebounded_off = field
            .ball
            .last_touch_player_id
            .filter(|_| !field.ball.last_touch_was_controlled);
        self.pass_target = field.ball.pass_target_player_id;
        self.pass_aim = field.ball.pending_pass_aim;
        self.recollect_blocked_player = field.ball.blocked_recollect_player();
        self.delivered_by = field.ball.own_delivery_player();
        self.held_in_hands = field.ball.held_in_hands;
        self.hands_since_tick = field.ball.hands_since_tick;
        self.throw_taker = field.ball.throw_in_taker;
        self.kickoff_taker = field.ball.kickoff_taker;
        self.goal_kick_taker = field.ball.goal_kick_taker;
        self.kickoff_partner = field.ball.kickoff_partner;
        self.aerial_contest_winner = field.ball.aerial_contest_winner;
        self.aerial_delivery_winner = field.ball.aerial_delivery.as_ref().map(|d| d.winner_id);
        self.aerial_delivery_target = field.ball.aerial_delivery.as_ref().map(|d| d.target);
        self.aerial_award_for = self.aerial_delivery_winner.filter(|id| {
            field
                .get_player(*id)
                .is_some_and(|p| p.plays_his_own_header())
        });
        self.pending_pass_was_cross = field.ball.pending_pass_was_cross;
        self.restarting_team = field
            .ball
            .restart_in_progress()
            .and_then(|(_, taker)| field.get_player(taker))
            .map(|taker| taker.team_id);
        self.restart_taker = field.ball.awaiting_restart.map(|r| r.taker_id);
        self.restart_carrier = field
            .ball
            .awaiting_restart
            .filter(|r| r.carrying)
            .map(|r| r.taker_id);
        self.set_piece_kicker = field.ball.set_piece_kicker;
        self.set_piece_handed_tick = field.ball.phase_origin.map_or(0, |phase| phase.opened_tick);
        self.corner_taker = field.ball.corner_shape.map(|shape| shape.taker_id);
        self.corner_routine = field.ball.pending_corner_routine;
        let run_up = field.ball.goal_kick_run_up;
        self.restart_mark = run_up
            .filter(|r| r.phase != RunUpPhase::Running)
            .map(|r| r.mark);
        self.restart_set = run_up.is_some_and(|r| r.phase == RunUpPhase::Set);
        self.goal_kick_long = field.ball.goal_kick_long;
        self.received_backpass_by = field.ball.received_backpass_by;
        self.deliberate_kick_by = if field.ball.last_touch_was_deliberate_kick {
            field
                .ball
                .last_touch_player_id
                .zip(field.ball.last_touch_team_id)
        } else {
            None
        };
        self.hands_released_by = field
            .ball
            .last_release_player_id
            .filter(|_| field.ball.last_release_from_hands);
    }
}

impl From<&MatchField> for BallMetadata {
    fn from(field: &MatchField) -> Self {
        let mut meta = BallMetadata {
            is_owned: false,
            is_in_flight_state: 0,
            current_owner: None,
            controlled_by: None,
            last_owner: None,
            notified_buf: [0; 4],
            notified_len: 0,
            ownership_duration: 0,
            control_ticks: 0,
            carry_velocity: Vector3::zeros(),
            carry_since: None,
            reception: None,
            recent_buf: [0; 5],
            recent_len: 0,
            cached_shot_target: None,
            last_shot_struck_tick: 0,
            pass_origin_restart: PassOriginRestart::OpenPlay,
            last_rebound_tick: 0,
            cutback_to: None,
            rebounded_off: None,
            pass_target: None,
            pass_aim: None,
            recollect_blocked_player: None,
            delivered_by: None,
            held_in_hands: false,
            hands_since_tick: 0,
            throw_taker: None,
            kickoff_taker: None,
            kickoff_partner: None,
            deliberate_kick_by: None,
            received_backpass_by: None,
            hands_released_by: None,
            aerial_contest_winner: None,
            aerial_delivery_winner: None,
            aerial_delivery_target: None,
            aerial_award_for: None,
            pending_pass_was_cross: false,
            restarting_team: None,
            restart_taker: None,
            restart_carrier: None,
            set_piece_kicker: None,
            set_piece_handed_tick: 0,
            corner_taker: None,
            corner_routine: None,
            restart_mark: None,
            restart_set: false,
            goal_kick_long: false,
            goal_kick_taker: None,
        };
        meta.update(field);
        meta
    }
}
