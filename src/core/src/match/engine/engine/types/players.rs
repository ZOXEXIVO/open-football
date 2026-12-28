//! The match's player store: the compact iteration entry and the
//! `id -> index` lookup table the hot loops read.

use crate::PlayerPositionType;
use crate::r#match::{MatchPlayer, MatchSquad, PlayerSide};

/// Compact player entry for fast iteration in hot loops
#[derive(Clone, Copy)]
pub struct PlayerEntry {
    pub id: u32,
    pub team_id: u32,
    pub position: PlayerPositionType,
}

const PLAYER_SLOT_TABLE_SIZE: usize = 128;
/// Sentinel `index` meaning "empty slot" in `id_slots`.
const PLAYER_SLOT_EMPTY: u32 = u32::MAX;

/// Player lookup store for the match. Holds every player (both teams'
/// starters + substitutes) in a contiguous `Vec` and resolves `by_id`
/// through a small open-addressing `id → index` table — the same pattern
/// the `SpatialGrid` / `PlayerFieldData` use. Replaces a `HashMap<u32,
/// MatchPlayer>`: keeping the large `MatchPlayer` values OUT of the probe
/// table makes lookups cache-friendly (the table is ~1 KB and stays hot
/// instead of the keys being scattered across big inline buckets), the
/// multiply-hash never collides for distinct ids, and `raw_players` now
/// iterates in deterministic insertion order (one fewer source of
/// run-to-run non-determinism).
pub struct MatchPlayerCollection {
    players: Vec<MatchPlayer>,
    id_slots: [(u32, u32); PLAYER_SLOT_TABLE_SIZE],
    /// Compact index for fast cache-friendly iteration
    pub entries: Vec<PlayerEntry>,
}

impl MatchPlayerCollection {
    #[inline]
    fn slot_of(id: u32) -> usize {
        (id.wrapping_mul(2654435761) as usize) & (PLAYER_SLOT_TABLE_SIZE - 1)
    }

    fn lookup_index(&self, id: u32) -> Option<usize> {
        let mut idx = Self::slot_of(id);
        for _ in 0..PLAYER_SLOT_TABLE_SIZE {
            let (slot_id, slot_index) = self.id_slots[idx];
            if slot_index == PLAYER_SLOT_EMPTY {
                return None;
            }
            if slot_id == id {
                return Some(slot_index as usize);
            }
            idx = (idx + 1) & (PLAYER_SLOT_TABLE_SIZE - 1);
        }
        None
    }

    /// Insert one `id → index` mapping into the open-addressing table.
    fn insert_slot(&mut self, id: u32, index: u32) {
        let mut idx = Self::slot_of(id);
        loop {
            if self.id_slots[idx].1 == PLAYER_SLOT_EMPTY {
                self.id_slots[idx] = (id, index);
                return;
            }
            idx = (idx + 1) & (PLAYER_SLOT_TABLE_SIZE - 1);
        }
    }

    /// Rebuild the table from the current `players` order. Cheap (≤128
    /// inserts) and only runs at construction or on the rare roster
    /// mutation (substitution) that shifts indices.
    fn rebuild_slots(&mut self) {
        self.id_slots = [(0, PLAYER_SLOT_EMPTY); PLAYER_SLOT_TABLE_SIZE];
        for i in 0..self.players.len() {
            let id = self.players[i].id;
            self.insert_slot(id, i as u32);
        }
    }

    /// Both squads' players, each on the end his side kicks off from: the
    /// first squad on the left.
    pub fn from_squads(home_squad: &MatchSquad, away_squad: &MatchSquad) -> Self {
        let mut players = Vec::with_capacity(48);
        let mut entries = Vec::with_capacity(44);

        // Starters of both teams carry a PlayerEntry (the compact iteration
        // index used by teammates()/opponents()); substitutes are
        // lookup-only until they come on (added to `entries` via
        // `update_player` at the swap).
        for p in &home_squad.main_squad {
            entries.push(PlayerEntry {
                id: p.id,
                team_id: p.team_id,
                position: p.tactical_position.current_position,
            });
            players.push(p.clone());
        }
        for p in &away_squad.main_squad {
            entries.push(PlayerEntry {
                id: p.id,
                team_id: p.team_id,
                position: p.tactical_position.current_position,
            });
            players.push(p.clone());
        }
        for p in &home_squad.substitutes {
            players.push(p.clone());
        }
        for p in &away_squad.substitutes {
            players.push(p.clone());
        }

        for p in &mut players {
            p.side = Some(if p.team_id == home_squad.team_id {
                PlayerSide::Left
            } else {
                PlayerSide::Right
            });
        }

        let mut collection = MatchPlayerCollection {
            players,
            id_slots: [(0, PLAYER_SLOT_EMPTY); PLAYER_SLOT_TABLE_SIZE],
            entries,
        };
        collection.rebuild_slots();
        collection
    }

    /// The sides change ends, as the field's players do.
    pub fn change_ends(&mut self) {
        for p in &mut self.players {
            p.side = p.side.map(|side| match side {
                PlayerSide::Left => PlayerSide::Right,
                PlayerSide::Right => PlayerSide::Left,
            });
        }
    }

    pub fn by_id(&self, player_id: u32) -> Option<&MatchPlayer> {
        self.lookup_index(player_id).map(|i| &self.players[i])
    }

    /// Opponent and receiver evaluations use these roster snapshots. The
    /// live players on the pitch refresh their own skill bands separately.
    pub(crate) fn refresh_skill_reads(&mut self, minute: u32) {
        for player in &mut self.players {
            player.refresh_skill_reads(minute);
        }
    }

    pub fn raw_players(&self) -> impl Iterator<Item = &MatchPlayer> {
        self.players.iter()
    }

    pub fn remove_player(&mut self, player_id: u32) {
        if let Some(i) = self.lookup_index(player_id) {
            // swap_remove is O(1) but moves the last player into slot `i`,
            // so the index table must be rebuilt afterwards.
            self.players.swap_remove(i);
            self.rebuild_slots();
        }
        self.entries.retain(|e| e.id != player_id);
    }

    pub(crate) fn refresh_role(&mut self, player: &MatchPlayer) {
        if let Some(entry) = self.entries.iter_mut().find(|e| e.id == player.id) {
            entry.position = player.tactical_position.current_position;
        }
        if let Some(index) = self.lookup_index(player.id) {
            let snapshot = &mut self.players[index];
            snapshot.tactical_position = player.tactical_position.clone();
            snapshot.start_position = player.start_position;
        }
    }

    pub fn update_player(&mut self, player_id: u32, player: MatchPlayer) {
        let pos = player.tactical_position.current_position;
        let team_id = player.team_id;
        if let Some(entry) = self.entries.iter_mut().find(|e| e.id == player_id) {
            entry.position = pos;
            entry.team_id = team_id;
        } else {
            self.entries.push(PlayerEntry {
                id: player_id,
                team_id,
                position: pos,
            });
        }
        if let Some(i) = self.lookup_index(player_id) {
            // In-place replace — index unchanged, table stays valid.
            self.players[i] = player;
        } else {
            let index = self.players.len() as u32;
            self.players.push(player);
            self.insert_slot(player_id, index);
        }
    }
}
