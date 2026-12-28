//! An international agreement needs evidence from the source register
//! before the domestic negotiation pass loses access to it.
use super::NegotiationPass;
use super::types::CountryRoster;
use crate::club::player::mailbox::ExitInterest;
use crate::club::player::model::registration::EmploymentRules;
use crate::competitions::AssociationId;
use crate::transfers::deal::negotiation::{NegotiationPhase, TransferNegotiation};
use crate::{Country, Player, SimulatorData};
use chrono::NaiveDate;

impl SimulatorData {
    pub(crate) fn review_transfer_clearances(&mut self, date: NaiveDate) {
        let mut decisions = Vec::new();
        let mut imminent = Vec::new();
        let mut bids = Vec::new();
        for country in self.continents.iter().flat_map(|c| &c.countries) {
            for talk in country
                .transfer_market
                .negotiations
                .values()
                .filter(|n| n.status.is_active())
            {
                let player = if talk.selling_club_id == 0 {
                    self.free_agents.find(talk.player_id)
                } else {
                    self.player(talk.player_id)
                };
                if let Some(player) = player {
                    let allowed = talk.may_agree(player, country, date);
                    decisions.push((country.id, talk.id, allowed));
                    if allowed
                        && talk.selling_country_id.is_some()
                        && talk.after_loan.is_none()
                        && matches!(
                            talk.phase,
                            NegotiationPhase::PersonalTerms { .. }
                                | NegotiationPhase::MedicalAndFinalization { .. }
                        )
                    {
                        imminent.push(player.id);
                    }
                    if allowed && !talk.is_loan && talk.current_offer.base_fee.amount > 0. {
                        bids.push((
                            player.id,
                            ExitInterest {
                                club: talk.buying_club_id,
                                association: country.id,
                                standing: talk.buying_club_reputation,
                                fee: talk.current_offer.base_fee.amount as u32,
                                observed: date,
                                available: talk.after_loan.as_ref().map_or(date, |p| p.earliest),
                            },
                        ));
                    }
                }
            }
        }
        for id in imminent {
            if let Some(player) = self.player_mut(id) {
                player.playing_record.imminent_abroad = true;
            }
        }
        for (id, bid) in bids {
            if let Some(player) = self.player_mut(id) {
                player.note_bid(bid);
            }
        }
        for (country, id, allowed) in decisions {
            if let Some(talk) = self
                .country_mut(country)
                .and_then(|c| c.transfer_market.negotiations.get_mut(&id))
            {
                talk.registration_check = Some((date, allowed));
            }
        }
    }
}

impl TransferNegotiation {
    fn may_agree(&self, player: &Player, buyer: &Country, day: NaiveDate) -> bool {
        if player.pending_pre_contract().is_some() {
            return false;
        }
        let start = self
            .after_loan
            .as_ref()
            .map_or(day, |p| p.earliest.max(day));
        let origin = if self.selling_club_id == 0 {
            player.free_agent_state().and_then(|s| s.last_country_id)
        } else {
            Some(self.selling_country_id.unwrap_or(buyer.id))
        };
        if !player.cleared_to_register(origin, buyer.id, self.buying_club_id, start) {
            return false;
        }
        if self.is_loan {
            return self
                .current_offer
                .personal_terms
                .as_ref()
                .and_then(|t| t.loan_end)
                .is_none_or(|end| player.parent_covers_loan(start, end));
        }
        let years = self.current_offer.resolved_contract_years().unwrap_or(3);
        if !EmploymentRules::for_code(&buyer.code).permits(player.registration_age(day), years) {
            return false;
        }
        if let Some(back) = self
            .current_offer
            .personal_terms
            .as_ref()
            .and_then(|t| t.loan_back.as_ref())
            && player.registration_age(start) < 18
            && buyer.id != back.country
        {
            return player.playing_record.approved(
                self.selling_club_id,
                AssociationId::Domestic(back.country),
                start,
            );
        }
        true
    }
}

impl NegotiationPass {
    pub(super) fn cleared_for_terms(country: &Country, id: u32, date: NaiveDate) -> bool {
        let Some(talk) = country.transfer_market.negotiations.get(&id) else {
            return false;
        };
        if let Some(p) = CountryRoster::find(country, talk.player_id) {
            return talk.may_agree(p, country, date);
        }
        if let Some((observed, allowed)) = talk.registration_check
            && observed == date
        {
            return allowed;
        }
        // A newly opened cross-border talk cannot bind a minor until the
        // next registry review. Legacy adult negotiations have age evidence.
        talk.player_age >= 18
    }
}
