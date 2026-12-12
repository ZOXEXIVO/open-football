use crate::SimulatorData;
use crate::club::player::model::registration::LoanSpellId;
use crate::country::result::transfers::{DeferredTransfer, TransferExecutor};
use crate::transfers::deal::TransferNegotiation;
use crate::transfers::deal::future::{LoanPurchase, PurchaseEnd, PurchaseId, PurchaseState};
use crate::transfers::deal::{CompletedTransfer, TransferClause, TransferType};
use crate::transfers::view::club::ClubView;
use crate::transfers::{TransferRoutePolicy, TransferWindowManager};
use chrono::NaiveDate;

impl LoanPurchase {
    fn verify(
        &self,
        data: &SimulatorData,
        talk: &TransferNegotiation,
        date: NaiveDate,
    ) -> Result<(), PurchaseEnd> {
        let id = self.id;
        let spell = id.spell;
        if date > self.deadline {
            return Err(PurchaseEnd::Deadline);
        }
        let Some((player, team)) = data.player_with_team(spell.player) else {
            return Err(PurchaseEnd::OwnerLostRights);
        };
        if player.is_retired() {
            return Err(PurchaseEnd::Retired);
        }
        if player
            .future_purchase
            .is_none_or(|p| p.id != id || p.buyer != talk.buying_club_id)
            || player.pending_pre_contract().is_some()
        {
            return Err(PurchaseEnd::PriorCommitment);
        }
        if player
            .contract
            .as_ref()
            .is_none_or(|c| c.expiration < date.max(self.earliest))
            || data
                .club(talk.selling_club_id)
                .is_none_or(|c| c.teams.main().is_none())
        {
            return Err(PurchaseEnd::OwnerLostRights);
        }
        let matches = match self.state {
            PurchaseState::Waiting { registration, .. } => {
                team.club_id == talk.selling_club_id
                    && !player.is_on_loan()
                    && player.registration == registration
            }
            PurchaseState::Conditional | PurchaseState::Agreed => {
                player.loan_spell_id(team.club_id) == Some(spell)
                    && player.contract_loan.as_ref().is_some_and(|loan| {
                        !loan.loan_future_fee_obligation
                            && loan.loan_future_fee == self.prior_option
                    })
            }
            _ => false,
        };
        if !matches {
            return Err(PurchaseEnd::LoanChanged);
        }
        Ok(())
    }

    fn delivery(
        &self,
        data: &SimulatorData,
        talk: &TransferNegotiation,
        date: NaiveDate,
    ) -> Option<DeferredTransfer> {
        if !self.due(date) {
            return None;
        }
        let buyer = data.country(self.id.country)?;
        let owner = data.country(self.seller_country)?;
        let club = buyer.club(talk.buying_club_id)?;
        let offer = &talk.current_offer;
        let upfront = TransferClause::upfront_after_installments(
            offer.base_fee.amount,
            owner.id != buyer.id,
            &offer.clauses,
        );
        let calendar = TransferWindowManager::for_country(buyer.id, &buyer.code, date);
        if !calendar.is_window_open(buyer.id, date)
            || club.teams.main().is_none()
            || TransferRoutePolicy::is_blocked(&owner.code, &buyer.code, date)
            || !talk.funded_at_delivery(buyer)
            || !club.finance.can_afford_transfer(upfront)
        {
            return None;
        }
        let mut terms = offer.personal_terms.clone()?;
        if let Some(id) = terms.agreed_youth_team() {
            let player = data.player(talk.player_id)?;
            ClubView::youth_registration(club, id, player.birth_date, date)?;
        }
        if let Some(pitch) = terms.pitch.as_mut() {
            // The coach who made the pitch remains its author. His successor
            // inherits the club's terms, with a full period to deliver.
            let delay = date - pitch.proposed_on;
            pitch.until = pitch.until.checked_add_signed(delay)?;
            if let Some(block) = pitch.coaching.as_mut() {
                let shift = date - block.starts_on;
                block.starts_on = date;
                block.review_on = block.review_on.checked_add_signed(shift)?;
            }
        }
        Some(DeferredTransfer {
            negotiation_id: Some(talk.id),
            player_id: talk.player_id,
            selling_country_id: self.seller_country,
            selling_club_id: talk.selling_club_id,
            buying_country_id: self.id.country,
            buying_club_id: talk.buying_club_id,
            fee: offer.base_fee.amount,
            is_loan: false,
            agreed_annual_wage: terms.annual_wage,
            buying_league_reputation: talk.buying_league_reputation,
            sell_on_percentage: offer.clauses.iter().find_map(|c| {
                if let TransferClause::SellOnClause(n) = c {
                    Some(*n)
                } else {
                    None
                }
            }),
            loan_future_fee: None,
            personal_terms: Some(terms),
            offer_clauses: offer.clauses.clone(),
            mandate: talk.mandate,
        })
    }
}

impl SimulatorData {
    fn future_talk(&self, id: PurchaseId) -> Option<&TransferNegotiation> {
        self.country(id.country)?
            .transfer_market
            .negotiations
            .get(&id.negotiation)
            .filter(|n| {
                n.after_loan
                    .as_deref()
                    .is_some_and(|p| p.id == id && p.state.pending())
            })
    }
    fn future_talk_mut(&mut self, id: PurchaseId) -> Option<&mut TransferNegotiation> {
        self.country_mut(id.country)?
            .transfer_market
            .negotiations
            .get_mut(&id.negotiation)
            .filter(|n| {
                n.after_loan
                    .as_deref()
                    .is_some_and(|p| p.id == id && p.state.pending())
            })
    }

    pub(crate) fn purchase_delivery(
        &self,
        id: PurchaseId,
        date: NaiveDate,
    ) -> Option<DeferredTransfer> {
        let n = self.future_talk(id)?;
        let timing = n.after_loan.as_deref()?;
        timing.verify(self, n, date).ok()?;
        timing.delivery(self, n, date)
    }

    pub(crate) fn option_exercised(&mut self, spell: LoanSpellId, date: NaiveDate) {
        if let Some(p) = self.player(spell.player).and_then(|p| p.future_purchase) {
            self.stop_purchase(p.id, date, PurchaseEnd::OptionExercised);
        }
    }

    fn stop_purchase(&mut self, id: PurchaseId, date: NaiveDate, reason: PurchaseEnd) {
        if let Some(n) = self.future_talk_mut(id) {
            n.cancel_purchase(date, reason);
        }
        if let Some(p) = self.player_mut(id.spell.player)
            && p.future_purchase.is_some_and(|c| c.id == id)
        {
            p.future_purchase = None;
        }
    }

    pub(crate) fn await_registration(
        &mut self,
        id: PurchaseId,
        spell: LoanSpellId,
        registration: u32,
        date: NaiveDate,
    ) -> bool {
        let Some(n) = self.future_talk_mut(id) else {
            return false;
        };
        if spell != id.spell {
            n.cancel_purchase(date, PurchaseEnd::LoanChanged);
            return false;
        }
        n.after_loan.as_mut().unwrap().state = PurchaseState::Waiting {
            returned: date,
            registration,
        };
        true
    }

    pub(crate) fn settle_future_purchases(&mut self, date: NaiveDate) {
        let mut ids = Vec::new();
        for country in self.continents.iter().flat_map(|c| &c.countries) {
            for n in country.transfer_market.negotiations.values() {
                if let Some(p) = n.after_loan.as_deref().filter(|p| p.state.pending()) {
                    ids.push(p.id);
                }
            }
        }
        ids.sort_unstable();
        for id in ids {
            let Some(talk) = self.future_talk(id) else {
                continue;
            };
            let timing = talk.after_loan.as_deref().unwrap();
            if let Err(cause) = timing.verify(self, talk, date) {
                self.stop_purchase(id, date, cause);
                continue;
            }
            if matches!(timing.state, PurchaseState::Waiting { .. })
                && let Some(delivery) = timing.delivery(self, talk, date)
            {
                TransferExecutor::deliver_from_parent(self, &delivery, date);
            }
        }
    }

    pub(crate) fn finish_purchase(&mut self, deal: &DeferredTransfer, date: NaiveDate) {
        let Some(id) = self
            .player(deal.player_id)
            .and_then(|p| p.future_purchase)
            .map(|p| p.id)
        else {
            return;
        };
        let Some(talk) = self.future_talk(id) else {
            return;
        };
        let seller = self.club(deal.selling_club_id).unwrap();
        let buyer = self.club(deal.buying_club_id).unwrap();
        let mut moved = CompletedTransfer::new(
            deal.player_id,
            self.player(deal.player_id).unwrap().full_name.to_string(),
            seller.id,
            seller.teams.main().unwrap().id,
            seller.name.clone(),
            buyer.id,
            buyer.name.clone(),
            date,
            talk.current_offer.base_fee.clone(),
            TransferType::Permanent,
        )
        .with_reason(talk.reason.clone())
        .with_origin_country(deal.selling_country_id);
        moved.negotiation_id = Some(id.negotiation);
        self.future_talk_mut(id)
            .unwrap()
            .after_loan
            .as_mut()
            .unwrap()
            .state = PurchaseState::Completed(date);
        self.player_mut(deal.player_id).unwrap().future_purchase = None;
        let market = &mut self.country_mut(id.country).unwrap().transfer_market;
        market.transfer_history.push(moved);
        market.complete_listings_for_player(deal.player_id);
        let market = &mut self
            .country_mut(deal.selling_country_id)
            .unwrap()
            .transfer_market;
        market.record_loan_registration(deal.selling_club_id, deal.player_id, None);
        market.complete_listings_for_player(deal.player_id);
    }
}
