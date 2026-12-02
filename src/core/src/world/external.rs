use crate::club::player::calculators::FreeAgentReleaseReason;
use crate::club::player::transfer::ReleaseContext;
use crate::shared::{Currency, CurrencyValue};
use crate::transfers::{CompletedTransfer, TransferReason, TransferType};
use crate::{Player, PlayerSquadStatus, SimulatorData, TeamInfo};
use chrono::NaiveDate;
use std::collections::BTreeMap;

#[derive(Clone)]
pub struct ExternalRegistration {
    pub player: Player,
    pub owner: Option<u32>,
    /// The association that held the outgoing loan registration and its records.
    pub last_association: u32,
}

#[derive(Clone, Debug)]
pub struct ExternalSale {
    pub player: u32,
    pub seller: u32,
    pub buyer: u32,
    pub date: NaiveDate,
    pub fee_received: u32,
    pub sell_on_paid: i64,
    pub signing_bonus_due: i64,
}

#[derive(Clone, Default)]
pub struct ExternalRegistrations {
    pub players: BTreeMap<u32, ExternalRegistration>,
    pub sales: Vec<ExternalSale>,
    pub club_names: BTreeMap<u32, String>,
}

impl ExternalRegistrations {
    pub(crate) fn team(&self, owner: Option<u32>) -> TeamInfo {
        let name = owner.map_or_else(
            || "Free Agent".to_owned(),
            |id| {
                self.club_names
                    .get(&id)
                    .cloned()
                    .unwrap_or_else(|| format!("Club {id}"))
            },
        );
        TeamInfo {
            name,
            slug: String::new(),
            reputation: 0,
            league_name: String::new(),
            league_slug: String::new(),
        }
    }
}

impl SimulatorData {
    pub(crate) fn return_to_external_parent(
        &mut self,
        registration: ExternalRegistration,
        date: NaiveDate,
    ) {
        let player = &registration.player;
        if registration.owner.is_some()
            && player
                .contract
                .as_ref()
                .is_some_and(|c| c.expiration > date)
        {
            self.external_registrations
                .players
                .insert(player.id, registration);
        } else {
            self.release_external_registration(registration, date);
        }
    }

    pub(crate) fn expire_external_registrations(&mut self, date: NaiveDate) {
        let expired: Vec<_> = self
            .external_registrations
            .players
            .extract_if(.., |_, r| {
                r.player
                    .contract
                    .as_ref()
                    .is_none_or(|c| c.expiration <= date)
            })
            .map(|(_, r)| r)
            .collect();
        for registration in expired {
            self.release_external_registration(registration, date);
        }
    }

    fn release_external_registration(
        &mut self,
        registration: ExternalRegistration,
        date: NaiveDate,
    ) {
        let ExternalRegistration {
            mut player,
            owner,
            last_association,
        } = registration;
        let team = self.external_registrations.team(owner);
        let contract = player.contract.take();
        let reason = FreeAgentReleaseReason::ContractExpired;
        player.on_release(&team, date);
        player.set_release_reason(reason);
        player.enter_free_agent_market(ReleaseContext {
            date,
            last_club_id: owner,
            last_country_id: None,
            last_country_reputation: 0,
            last_league_reputation: 0,
            last_club_reputation_score: 0.0,
            last_salary: contract.as_ref().map_or(0, |c| c.salary),
            last_squad_status: contract.map_or(PlayerSquadStatus::NotYetSet, |c| c.squad_status),
        });
        player.decision_history.add_move(
            date,
            &team.name,
            "Free Agent",
            0.0,
            reason.history_reason(),
        );
        let row = CompletedTransfer::new(
            player.id,
            player.full_name.to_string(),
            owner.unwrap_or(0),
            0,
            team.name,
            0,
            "Free Agent".into(),
            date,
            CurrencyValue::new(0.0, Currency::Usd),
            TransferType::Free,
        )
        .with_reason(TransferReason::key(reason.history_reason()));
        if let Some(country) = self.country_mut(last_association) {
            country.transfer_market.transfer_history.push(row);
        }
        self.free_agent_flow.released_to_pool += 1;
        self.free_agents.push(player);
    }
}
