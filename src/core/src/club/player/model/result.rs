use super::settlement::AssuranceOutcome;
use crate::club::player::injury::InjuryType;
use crate::league::result::LeagueProcessAccess;

pub struct PlayerCollectionResult {
    pub players: Vec<PlayerResult>,
}

impl PlayerCollectionResult {
    pub fn new(players: Vec<PlayerResult>) -> Self {
        PlayerCollectionResult { players }
    }

    pub fn process<D: LeagueProcessAccess>(&mut self, data: &mut D) {
        for player in &mut self.players {
            player.process(data);
        }
    }
}

pub struct PlayerResult {
    pub player_id: u32,
    pub contract: PlayerContractResult,
    pub is_transfer_requested: bool,
    /// The player may leave the active roster between his review and the club result.
    pub(crate) assurance_outcomes: Vec<AssuranceOutcome>,
    pub injury_occurred: Option<InjuryType>,
    pub injury_recovered: bool,
    /// Mirrors the formal `PlayerStatusType::Unh` status — true iff the
    /// player holds the hard "Unhappy" status after this tick. This is the
    /// authoritative grievance signal; it is NOT a soft per-tick mood read.
    pub unhappy: bool,
    /// Softer per-tick signal: morale dipped below the happy threshold but
    /// has NOT hardened into the formal `Unh` status (e.g. a fresh signing
    /// still settling, or a low mood riding out the persistence window).
    /// Distinct from `unhappy` so consumers can tell "concerned" from
    /// "officially unhappy".
    pub morale_concern: bool,
}

pub struct PlayerContractResult {
    pub no_contract: bool,
    pub contract_rejected: bool,
    pub want_improve_contract: bool,
    pub want_extend_contract: bool,
}

impl PlayerResult {
    pub fn new(player_id: u32) -> Self {
        PlayerResult {
            player_id,
            contract: PlayerContractResult {
                no_contract: false,
                contract_rejected: false,
                want_improve_contract: false,
                want_extend_contract: false,
            },
            is_transfer_requested: false,
            assurance_outcomes: Vec::new(),
            injury_occurred: None,
            injury_recovered: false,
            unhappy: false,
            morale_concern: false,
        }
    }

    pub fn process<D: LeagueProcessAccess>(&mut self, data: &mut D) {
        for outcome in self.assurance_outcomes.drain(..) {
            data.deliver_football_assurance(outcome);
        }
    }

    pub fn has_contract_actions(&self) -> bool {
        self.contract.no_contract
            || self.contract.contract_rejected
            || self.contract.want_extend_contract
            || self.contract.want_improve_contract
    }
}
