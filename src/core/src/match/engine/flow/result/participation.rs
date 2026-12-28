//! Half-open intervals in playing time. A change of ends alone does not change a role.
use crate::PlayerPositionType;
use crate::r#match::engine::player::events::players::{FoulSeverity, FoulSource};
use crate::r#match::{MatchField, MatchPlayer};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExitReason {
    RoleChange,
    Substitution,
    Dismissal,
    Injury,
    FullTime,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoleStint {
    pub player_id: u32,
    pub team_id: u32,
    pub position: PlayerPositionType,
    pub from_ms: u64,
    pub to_ms: u64,
    pub exit: ExitReason,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CardKind {
    Caution,
    SecondYellow,
    DirectRed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardEvent {
    pub player_id: u32,
    pub team_id: u32,
    pub time_ms: u64,
    pub kind: CardKind,
    pub source: Option<FoulSource>,
    pub severity: Option<FoulSeverity>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Participation {
    pub stints: Vec<RoleStint>,
    pub cards: Vec<CardEvent>,
}

impl Participation {
    pub(crate) fn kickoff(field: &MatchField) -> Self {
        let mut record = Self::default();
        for player in field.players.iter().filter(|p| !p.off_pitch) {
            record.observe(player, 0);
        }
        record
    }

    pub(crate) fn observe(&mut self, player: &MatchPlayer, now: u64) {
        let position = player.tactical_position.current_position;
        if let Some(active) = self.active(player.id) {
            if active.position == position {
                return;
            }
            if active.from_ms == now {
                active.position = position;
                return;
            }
            active.to_ms = now;
            active.exit = ExitReason::RoleChange;
        }
        self.stints.push(RoleStint {
            player_id: player.id,
            team_id: player.team_id,
            position,
            from_ms: now,
            to_ms: now,
            exit: ExitReason::FullTime,
        });
    }

    fn active(&mut self, id: u32) -> Option<&mut RoleStint> {
        self.stints
            .iter_mut()
            .rev()
            .find(|s| s.player_id == id && s.exit == ExitReason::FullTime)
    }

    pub(crate) fn leave(&mut self, id: u32, now: u64, exit: ExitReason) {
        if let Some(stint) = self.active(id) {
            stint.to_ms = now;
            stint.exit = exit;
        }
    }

    pub(crate) fn finish(&mut self, now: u64) {
        for stint in self
            .stints
            .iter_mut()
            .filter(|s| s.exit == ExitReason::FullTime)
        {
            stint.to_ms = now;
        }
        self.cards.sort_by_key(|card| card.time_ms);
    }

    pub fn duration_ms(&self, team: u32, player: u32) -> Option<u64> {
        self.stints
            .iter()
            .filter(|s| s.team_id == team && s.player_id == player)
            .map(|s| s.to_ms.saturating_sub(s.from_ms))
            .reduce(|a, b| a + b)
    }
}
