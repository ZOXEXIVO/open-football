use crate::PlayerPositionType;
use crate::r#match::{MatchField, MatchPlayer};
#[cfg(target_arch = "x86_64")]
use crate::utils::cpu::CpuFeatures;
use nalgebra::Vector3;

const CELL_SIZE: f32 = 100.0;
const GRID_COLS: usize = 9; // ceil(840 / 100)
const GRID_ROWS: usize = 6; // ceil(545 / 100)
const MAX_PER_CELL: usize = 8;
const MAX_GRID_PLAYERS: usize = 24;
const SLOT_TABLE_SIZE: usize = 64;
const SLOT_EMPTY: u8 = 0xFF;
const MAX_DISTANCE: f32 = 999.0;

#[derive(Clone, Copy)]
pub struct GridPlayer {
    pub id: u32,
    pub team_id: u32,
    pub position: Vector3<f32>,
    pub tactical_position: PlayerPositionType,
}

impl Default for GridPlayer {
    fn default() -> Self {
        GridPlayer {
            id: 0,
            team_id: 0,
            position: Vector3::zeros(),
            tactical_position: PlayerPositionType::Goalkeeper,
        }
    }
}

const NUM_CELLS: usize = GRID_ROWS * GRID_COLS;

/// Nearest-neighbour index over the 22-ish on-pitch players.
///
/// A bit per sorted slot lets both the vectorized radius test and the
/// scalar cell walk yield players in cell order, then field order. The
/// ordering matters when two players are equally good candidates. Only
/// the first MAX_PER_CELL players in a cell are visible to queries.
pub struct SpatialGrid {
    /// On-pitch players sorted by (cell key, field index). The full
    /// roster is always present here (overflow players included) so
    /// id-keyed lookups (`get` / `position_of` / `player_at`) never miss.
    all_players: [GridPlayer; MAX_GRID_PLAYERS],
    // Same slots as all_players, for three contiguous eight-lane loads.
    #[cfg(target_arch = "x86_64")]
    xs: [f32; MAX_GRID_PLAYERS],
    #[cfg(target_arch = "x86_64")]
    ys: [f32; MAX_GRID_PLAYERS],
    /// `key_start[k]..key_start[k+1]` = the sorted-array slice holding
    /// cell key `k`'s players. `key_start[NUM_CELLS] == num_players`.
    key_start: [u8; NUM_CELLS + 1],
    /// Bit i set ⇔ `all_players[i]` is visible to proximity queries.
    /// Clear only for players dropped by the MAX_PER_CELL overflow rule.
    query_mask: u32,
    /// Bit i set ⇔ `all_players[i]` plays for `teams[k]`, so a query
    /// picks its side with one mask rather than branching on every
    /// entry's team.
    team_bits: [u32; 2],
    teams: [u32; 2],
    num_players: usize,
    id_slots: [(u32, u8); SLOT_TABLE_SIZE],
    /// Last cell and sorted slot for each field index. Most ticks can
    /// refresh the positions in the same pass that checks the layout.
    field_slots: [(u16, u8); MAX_GRID_PLAYERS],
}

impl Default for SpatialGrid {
    fn default() -> Self {
        Self::new()
    }
}

impl SpatialGrid {
    pub fn new() -> Self {
        SpatialGrid {
            all_players: [GridPlayer {
                id: 0,
                team_id: 0,
                position: Vector3::new(0.0, 0.0, 0.0),
                tactical_position: PlayerPositionType::Goalkeeper,
            }; MAX_GRID_PLAYERS],
            #[cfg(target_arch = "x86_64")]
            xs: [0.0; MAX_GRID_PLAYERS],
            #[cfg(target_arch = "x86_64")]
            ys: [0.0; MAX_GRID_PLAYERS],
            key_start: [0; NUM_CELLS + 1],
            query_mask: 0,
            team_bits: [0; 2],
            teams: [0; 2],
            num_players: 0,
            id_slots: [(0, SLOT_EMPTY); SLOT_TABLE_SIZE],
            field_slots: [(0, 0); MAX_GRID_PLAYERS],
        }
    }

    #[inline(always)]
    fn hash_of(id: u32) -> u32 {
        id.wrapping_mul(2654435761) & (SLOT_TABLE_SIZE as u32 - 1)
    }

    #[inline]
    fn lookup_index(&self, player_id: u32) -> Option<usize> {
        let mask = (SLOT_TABLE_SIZE - 1) as u32;
        let mut idx = Self::hash_of(player_id);
        // Walk to the first empty slot, as `insert_slot` did: the hash only
        // reads an id's low bits, and a lookup that gave up after eight
        // probes lost whoever the insert had displaced further — one man
        // in roughly one 36-player store in six.
        for _ in 0..SLOT_TABLE_SIZE {
            let entry = unsafe { self.id_slots.get_unchecked(idx as usize) };
            if entry.1 == SLOT_EMPTY {
                return None;
            }
            if entry.0 == player_id {
                return Some(entry.1 as usize);
            }
            idx = (idx + 1) & mask;
        }
        None
    }

    #[inline]
    fn insert_slot(&mut self, player_id: u32, index: u8) {
        let mask = (SLOT_TABLE_SIZE - 1) as u32;
        let mut idx = Self::hash_of(player_id);
        loop {
            let entry = &mut self.id_slots[idx as usize];
            if entry.1 == SLOT_EMPTY {
                *entry = (player_id, index);
                return;
            }
            idx = (idx + 1) & mask;
        }
    }

    /// Row-major cell key for a position — the sort key that reproduces
    /// the old cell-walk visit order (rows ascending, columns within).
    #[inline]
    fn cell_key_of(position: Vector3<f32>) -> u16 {
        // The narrow casts saturate, including at the off-pitch sentinel.
        let col = ((position.x / CELL_SIZE) as u16).min(GRID_COLS as u16 - 1);
        let row = ((position.y / CELL_SIZE) as u16).min(GRID_ROWS as u16 - 1);
        row * GRID_COLS as u16 + col
    }

    /// Window of cell rows/cols a radius query must examine — identical
    /// to the old bucket grid's window, so the visited-cell set (and with
    /// it the yield order) is unchanged.
    fn cell_range(position: Vector3<f32>, radius: f32) -> (usize, usize, usize, usize) {
        let center_col = ((position.x / CELL_SIZE).max(0.0) as usize).min(GRID_COLS - 1);
        let center_row = ((position.y / CELL_SIZE).max(0.0) as usize).min(GRID_ROWS - 1);
        let cells_r = (radius / CELL_SIZE) as usize + 1;
        (
            center_row.saturating_sub(cells_r),
            (center_row + cells_r).min(GRID_ROWS - 1),
            center_col.saturating_sub(cells_r),
            (center_col + cells_r).min(GRID_COLS - 1),
        )
    }

    #[inline]
    fn refresh_slot(&mut self, slot: usize, player: &MatchPlayer) {
        self.all_players[slot].position = player.position;
        self.all_players[slot].tactical_position = player.tactical_position.current_position;
        #[cfg(target_arch = "x86_64")]
        {
            self.xs[slot] = player.position.x;
            self.ys[slot] = player.position.y;
        }
    }

    /// Keep the cell order, prefix counts, id index and visibility masks
    /// until a player changes cells or the roster changes.
    pub fn update(&mut self, field: &MatchField) {
        let n = field.players.len().min(MAX_GRID_PLAYERS);
        let players = &field.players[..n];
        if n != self.num_players {
            return self.rebuild(players);
        }
        for (i, player) in players.iter().enumerate() {
            let (key, slot) = self.field_slots[i];
            let stored = &self.all_players[slot as usize];
            if key != Self::cell_key_of(player.position)
                || stored.id != player.id
                || stored.team_id != player.team_id
            {
                return self.rebuild(players);
            }
            self.refresh_slot(slot as usize, player);
        }
    }

    fn rebuild(&mut self, players: &[MatchPlayer]) {
        let n = players.len();
        self.num_players = n;
        // (cell key, field index) pairs, insertion-sorted. Stable for
        // equal keys because field index strictly increases — matching
        // the old per-cell insertion order.
        let mut order = [(0u16, 0u8); MAX_GRID_PLAYERS];
        for (i, p) in players.iter().enumerate() {
            let key = Self::cell_key_of(p.position);
            let item = (key, i as u8);
            let mut j = i;
            while j > 0 && order[j - 1].0 > key {
                order[j] = order[j - 1];
                j -= 1;
            }
            order[j] = item;
        }

        // Write the sorted snapshot; drop players past the MAX_PER_CELL
        // overflow rule from query visibility (parity with the old
        // fixed-size buckets — they stay id-addressable). Count per-key
        // occupancy for the prefix table as we go.
        self.id_slots = [(0, SLOT_EMPTY); SLOT_TABLE_SIZE];
        self.team_bits = [0; 2];
        let mut counts = [0u8; NUM_CELLS];
        let mut visible = 0u32;
        let mut run_key = u16::MAX;
        let mut run_len = 0usize;
        for (slot, &(key, field_idx)) in order[..n].iter().enumerate() {
            let p = &players[field_idx as usize];
            self.field_slots[field_idx as usize] = (key, slot as u8);
            self.all_players[slot].id = p.id;
            self.all_players[slot].team_id = p.team_id;
            self.refresh_slot(slot, p);
            // The first team seen is `teams[0]`, the first other one
            // `teams[1]`; a third (never in a real match) joins neither
            // mask, so no query can mistake it for either side.
            let side = if slot == 0 || p.team_id == self.teams[0] {
                Some(0)
            } else if self.team_bits[1] == 0 || p.team_id == self.teams[1] {
                Some(1)
            } else {
                None
            };
            if let Some(k) = side {
                self.teams[k] = p.team_id;
                self.team_bits[k] |= 1 << slot;
            }
            counts[key as usize] += 1;
            if key == run_key {
                run_len += 1;
            } else {
                run_key = key;
                run_len = 1;
            }
            if run_len <= MAX_PER_CELL {
                visible |= 1 << slot;
            }
            self.insert_slot(p.id, slot as u8);
        }
        self.query_mask = visible;

        // Prefix-sum the counts into slice offsets.
        let mut acc = 0u8;
        for (k, &c) in counts.iter().enumerate() {
            self.key_start[k] = acc;
            acc += c;
        }
        self.key_start[NUM_CELLS] = acc;
    }

    // ─── Public API (compatible with PlayerDistanceClosure) ───

    /// On-demand distance between two players.
    #[inline]
    pub fn get(&self, player_from_id: u32, player_to_id: u32) -> f32 {
        if player_from_id == player_to_id {
            return 0.0;
        }
        let a = match self.lookup_index(player_from_id) {
            Some(i) => i,
            None => return MAX_DISTANCE,
        };
        let b = match self.lookup_index(player_to_id) {
            Some(i) => i,
            None => return MAX_DISTANCE,
        };
        self.all_players[a]
            .distance_sq(self.all_players[b].position)
            .sqrt()
    }

    /// Opponents within max_distance — returns (player_id, distance).
    /// Same signature as PlayerDistanceClosure::opponents().
    pub fn opponents(
        &self,
        player_id: u32,
        max_distance: f32,
    ) -> impl Iterator<Item = (u32, f32)> + '_ {
        self.create_iter(player_id, 0.0, max_distance, false)
            .map(|(gp, dist)| (gp.id, dist))
    }

    /// Opponents within 5 and 10 units for the player skill profiles.
    /// The outer query tests d² <= 100. The inner one historically tests
    /// sqrt(d²) <= 5, which includes the next float above 25.
    #[inline]
    pub(crate) fn pressure_counts(&self, player_id: u32) -> (u32, u32) {
        #[cfg(target_arch = "x86_64")]
        if CpuFeatures::avx2_available() {
            let Some(player) = self.player_at(player_id) else {
                return (0, 0);
            };
            const INNER_SQ: f32 = 25.0_f32.next_up();
            let opponents = self.side_mask(player.team_id, false);
            // SAFETY: runtime dispatch checks AVX2. Both counts are
            // restricted to visible opponents.
            let (outer, [inner]) =
                unsafe { self.radius_masks_avx2(player.position, 0.0, 100.0, [INNER_SQ]) };
            return (
                (inner & opponents).count_ones(),
                (outer & opponents).count_ones(),
            );
        }
        self.opponents(player_id, 10.0)
            .fold((0, 0), |(near, total), (_, d)| {
                (near + u32::from(d <= 5.0), total + 1)
            })
    }

    /// Teammates within 50, opponents within 60, and how many of those
    /// opponents are within 30. All three counts share the same distances.
    #[inline]
    pub(crate) fn congestion_counts(&self, player_id: u32) -> (u32, u32, u32) {
        let Some(i) = self.lookup_index(player_id) else {
            return (0, 0, 0);
        };
        let player = &self.all_players[i];
        let mine = self.side_mask(player.team_id, true);
        let theirs = self.query_mask & !mine;
        let teammates = mine & !(1 << i);
        #[cfg(target_arch = "x86_64")]
        if CpuFeatures::avx2_available() {
            // SAFETY: AVX2 was detected above. The next f32 above 900
            // already rounds to a distance strictly greater than 30.
            let (outer, [team, close]) =
                unsafe { self.radius_masks_avx2(player.position, 0.0, 3600.0, [2500.0, 900.0]) };
            return (
                (team & teammates).count_ones(),
                (outer & theirs).count_ones(),
                (close & theirs).count_ones(),
            );
        }
        let mut counts = (0, 0, 0);
        let mut slots = teammates | theirs;
        while slots != 0 {
            let slot = slots.trailing_zeros() as usize;
            slots &= slots - 1;
            let d = self.all_players[slot].distance_sq(player.position);
            if teammates & (1 << slot) != 0 {
                counts.0 += u32::from(d <= 2500.0);
            } else {
                counts.1 += u32::from(d <= 3600.0);
                counts.2 += u32::from(d <= 900.0);
            }
        }
        counts
    }

    /// Teammates within [min_distance, max_distance] — returns (player_id, distance).
    /// Same signature as PlayerDistanceClosure::teammates().
    pub fn teammates(
        &self,
        player_id: u32,
        min_distance: f32,
        max_distance: f32,
    ) -> impl Iterator<Item = (u32, f32)> + '_ {
        self.create_iter(player_id, min_distance, max_distance, true)
            .map(|(gp, dist)| (gp.id, dist))
    }

    /// Rich opponent query — returns GridPlayer directly (avoids HashMap lookup in nearby()).
    pub fn opponents_full(
        &self,
        player_id: u32,
        team_id: u32,
        position: Vector3<f32>,
        max_distance: f32,
    ) -> NearbyIter<'_> {
        self.nearby(
            player_id,
            position,
            self.side_mask(team_id, false),
            0.0,
            max_distance,
        )
    }

    /// Rich teammate query — returns GridPlayer directly.
    pub fn teammates_full(
        &self,
        player_id: u32,
        team_id: u32,
        position: Vector3<f32>,
        min_distance: f32,
        max_distance: f32,
    ) -> NearbyIter<'_> {
        self.nearby(
            player_id,
            position,
            self.side_mask(team_id, true),
            min_distance,
            max_distance,
        )
    }

    /// Two distance bands around one player. Separation applies the
    /// teammate forces first, so keep two ordered masks even when both
    /// sets of neighbours come from the same distance calculation.
    #[inline]
    pub(crate) fn separation_neighbours(
        &self,
        player: &MatchPlayer,
        teammate_radius: f32,
        opponent_radius: f32,
    ) -> (NearbyIter<'_>, NearbyIter<'_>) {
        let position = player.position;
        let iter = |candidates| NearbyIter {
            grid: self,
            candidates,
            player_id: player.id,
            position,
        };
        let Some(center) = self.player_at(player.id) else {
            return (iter(0), iter(0));
        };
        // A restart can move a player after the snapshot. Keep the
        // original snapshot-based gate in that case only.
        if center.position != position
            && self.nearest_dist_sq(player.id, true) > teammate_radius * teammate_radius
            && self.nearest_dist_sq(player.id, false) > opponent_radius * opponent_radius
        {
            return (iter(0), iter(0));
        }
        let mine = self.side_mask(player.team_id, true);
        let team_sq = teammate_radius * teammate_radius;
        let opp_sq = opponent_radius * opponent_radius;
        #[cfg(target_arch = "x86_64")]
        if CpuFeatures::avx2_available() {
            let theirs = self.query_mask & !mine;
            // SAFETY: runtime dispatch checks AVX2. Both masks discard
            // unused and overflow lanes before the first iteration.
            let (team, [opponents]) =
                unsafe { self.radius_masks_avx2(position, 1.0, team_sq, [opp_sq]) };
            return (iter(team & mine), iter(opponents & theirs));
        }
        let mut team = 0;
        let mut opponents = 0;
        let mut slots = self.query_mask;
        while slots != 0 {
            let slot = slots.trailing_zeros() as usize;
            slots &= slots - 1;
            let d = self.all_players[slot].distance_sq(position);
            let bit = 1 << slot;
            if mine & bit != 0 {
                if !(d < 1.0 || d > team_sq) {
                    team |= bit;
                }
            } else if d <= opp_sq {
                opponents |= bit;
            }
        }
        (iter(team), iter(opponents))
    }

    /// Lookup a player's cached position.
    #[inline]
    pub fn position_of(&self, player_id: u32) -> Vector3<f32> {
        match self.lookup_index(player_id) {
            Some(i) => self.all_players[i].position,
            None => Vector3::new(-1000.0, -1000.0, 0.0),
        }
    }

    /// Query-visible entries on `team_id`'s side (`same_team`) or on the
    /// other — the set a per-entry `(team == team_id) == same_team` test
    /// keeps.
    #[inline]
    fn side_mask(&self, team_id: u32, same_team: bool) -> u32 {
        let mine = if team_id == self.teams[0] && self.team_bits[0] != 0 {
            self.team_bits[0]
        } else if team_id == self.teams[1] && self.team_bits[1] != 0 {
            self.team_bits[1]
        } else {
            0
        };
        (if same_team { mine } else { !mine }) & self.query_mask
    }

    /// Smallest squared distance from `player_id` to any query-visible
    /// same/other-team entry — the whole-board reduction behind the
    /// `exists(radius)` fast path: `∃ entry with dist_sq ≤ r²` ⇔
    /// `nearest_dist_sq ≤ r²`, with the same entry set, the same center
    /// (the player's grid-stored position) and the same squared-distance
    /// values a radius query would filter on. `f32::INFINITY` when no
    /// candidate exists (matching the empty iterator).
    pub fn nearest_dist_sq(&self, player_id: u32, same_team: bool) -> f32 {
        let Some(i) = self.lookup_index(player_id) else {
            return f32::INFINITY;
        };
        let center = self.all_players[i].position;
        let team_id = self.all_players[i].team_id;
        let mut best = f32::INFINITY;
        let mut candidates = self.side_mask(team_id, same_team) & !(1 << i);
        while candidates != 0 {
            let slot = candidates.trailing_zeros() as usize;
            candidates &= candidates - 1;
            let dist_sq = self.all_players[slot].distance_sq(center);
            if dist_sq < best {
                best = dist_sq;
            }
        }
        best
    }

    /// Lookup full GridPlayer data by ID.
    #[inline]
    pub fn player_at(&self, player_id: u32) -> Option<&GridPlayer> {
        self.lookup_index(player_id).map(|i| &self.all_players[i])
    }

    // ─── Internal ───

    fn create_iter(
        &self,
        player_id: u32,
        min_distance: f32,
        max_distance: f32,
        same_team: bool,
    ) -> NearbyIter<'_> {
        let Some(gp) = self.player_at(player_id) else {
            return NearbyIter {
                grid: self,
                candidates: 0,
                player_id,
                position: Vector3::zeros(),
            };
        };
        self.nearby(
            player_id,
            gp.position,
            self.side_mask(gp.team_id, same_team),
            min_distance,
            max_distance,
        )
    }

    #[inline]
    fn nearby(
        &self,
        player_id: u32,
        position: Vector3<f32>,
        side: u32,
        min_distance: f32,
        max_distance: f32,
    ) -> NearbyIter<'_> {
        let min_sq = min_distance * min_distance;
        #[cfg(target_arch = "x86_64")]
        if CpuFeatures::avx2_available() && max_distance >= 0.0 {
            // SAFETY: runtime dispatch checks AVX2. The side mask excludes
            // unused lanes, overflow players and players on the other side.
            let (within, _) = unsafe {
                self.radius_masks_avx2(position, min_sq, max_distance * max_distance, [])
            };
            return NearbyIter {
                grid: self,
                candidates: within & side,
                player_id,
                position,
            };
        }
        let candidates = self.radius_mask_scalar(position, min_sq, max_distance, side);
        NearbyIter {
            grid: self,
            candidates,
            player_id,
            position,
        }
    }

    fn radius_mask_scalar(
        &self,
        position: Vector3<f32>,
        min_sq: f32,
        radius: f32,
        side: u32,
    ) -> u32 {
        let (r_min, r_max, c_min, c_max) = Self::cell_range(position, radius);
        let max_sq = radius * radius;
        let mut within = 0;
        for row in r_min..=r_max {
            let base = row * GRID_COLS;
            let start = self.key_start[base + c_min] as usize;
            let end = self.key_start[base + c_max + 1] as usize;
            for (offset, player) in self.all_players[start..end].iter().enumerate() {
                let bit = 1 << (start + offset);
                if side & bit == 0 {
                    continue;
                }
                let d = player.distance_sq(position);
                if !(d > max_sq || d < min_sq) {
                    within |= bit;
                }
            }
        }
        within
    }

    /// With at most 24 players it is cheaper to test three vectors than
    /// to compute a cell window and visit it row by row. Compare squared
    /// distances with the same rounding and inclusive bounds as scalar.
    #[cfg(target_arch = "x86_64")]
    #[target_feature(enable = "avx2")]
    unsafe fn radius_masks_avx2<const N: usize>(
        &self,
        position: Vector3<f32>,
        min_sq: f32,
        max_sq: f32,
        other_sq: [f32; N],
    ) -> (u32, [u32; N]) {
        use std::arch::x86_64::*;
        const { assert!(MAX_GRID_PLAYERS.is_multiple_of(8) && MAX_GRID_PLAYERS <= 32) }
        let x = _mm256_set1_ps(position.x);
        let y = _mm256_set1_ps(position.y);
        let min = _mm256_set1_ps(min_sq);
        let max = _mm256_set1_ps(max_sq);
        let mut outside = 0;
        let mut other_within = [0; N];
        for i in (0..MAX_GRID_PLAYERS).step_by(8) {
            // SAFETY: both arrays have MAX_GRID_PLAYERS initialized
            // elements, a multiple of the load width. Unaligned loads.
            let (xs, ys) = unsafe {
                (
                    _mm256_loadu_ps(self.xs.as_ptr().add(i)),
                    _mm256_loadu_ps(self.ys.as_ptr().add(i)),
                )
            };
            let dx = _mm256_sub_ps(xs, x);
            let dy = _mm256_sub_ps(ys, y);
            let d = _mm256_add_ps(_mm256_mul_ps(dx, dx), _mm256_mul_ps(dy, dy));
            let mut rejected = _mm256_cmp_ps::<_CMP_GT_OQ>(d, max);
            if min_sq > 0.0 {
                rejected = _mm256_or_ps(rejected, _mm256_cmp_ps::<_CMP_LT_OQ>(d, min));
            }
            outside |= (_mm256_movemask_ps(rejected) as u32) << i;
            for (mask, &limit) in other_within.iter_mut().zip(&other_sq) {
                let close = _mm256_cmp_ps::<_CMP_LE_OQ>(d, _mm256_set1_ps(limit));
                *mask |= (_mm256_movemask_ps(close) as u32) << i;
            }
        }
        (!outside, other_within)
    }
}

impl GridPlayer {
    #[inline]
    fn distance_sq(&self, position: Vector3<f32>) -> f32 {
        let dx = self.position.x - position.x;
        let dy = self.position.y - position.y;
        dx * dx + dy * dy
    }
}

/// Pop the lowest bit first to retain the original cell-walk order.
/// Compute the actual distance only for players the caller consumes.
pub struct NearbyIter<'g> {
    grid: &'g SpatialGrid,
    candidates: u32,
    player_id: u32,
    position: Vector3<f32>,
}

impl Iterator for NearbyIter<'_> {
    type Item = (GridPlayer, f32);

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        while self.candidates != 0 {
            let index = self.candidates.trailing_zeros() as usize;
            self.candidates &= self.candidates - 1;
            let gp = self.grid.all_players[index];
            if gp.id != self.player_id {
                return Some((gp, gp.distance_sq(self.position).sqrt()));
            }
        }
        None
    }
}

#[cfg(all(test, target_arch = "x86_64"))]
mod tests {
    use super::*;

    #[test]
    fn avx2_matches_scalar_cell_windows() {
        if !CpuFeatures::avx2_available() {
            return;
        }
        let mut grid = SpatialGrid::new();
        for (i, player) in grid.all_players.iter_mut().enumerate() {
            let x = (i * 197 % 920) as f32 - 40.0;
            let y = (i * 129 % 600) as f32 - 15.0;
            player.position = Vector3::new(x, y, 0.0);
        }
        grid.all_players
            .sort_by_key(|p| SpatialGrid::cell_key_of(p.position));
        for (i, p) in grid.all_players.iter().enumerate() {
            grid.xs[i] = p.position.x;
            grid.ys[i] = p.position.y;
        }
        for (key, start) in grid.key_start.iter_mut().enumerate() {
            *start = grid
                .all_players
                .partition_point(|p| SpatialGrid::cell_key_of(p.position) < key as u16)
                as u8;
        }
        let all = (1 << MAX_GRID_PLAYERS) - 1;
        for p in &grid.all_players {
            for min in [0.0, 25.0, 10_000.0] {
                for radius in [0.0, 10.0, 99.99, 100.0, 250.0, 1000.0] {
                    let scalar = grid.radius_mask_scalar(p.position, min, radius, all);
                    // SAFETY: checked at the start of this test.
                    let (lanes, _) =
                        unsafe { grid.radius_masks_avx2(p.position, min, radius * radius, []) };
                    assert_eq!(
                        scalar,
                        lanes & all,
                        "center {:?}, min² {min}, radius {radius}",
                        p.position
                    );
                }
            }
        }
    }
}
