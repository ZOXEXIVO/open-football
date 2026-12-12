//! Decide between accepted bids once all national markets have reported.
mod handover;
#[cfg(test)]
mod tests;

use super::negotiations::SellerBidValuation;
use crate::SimulatorData;
use crate::transfers::deal::future::{PurchaseCommitment, PurchaseEnd, PurchaseId, PurchaseState};
use chrono::NaiveDate;
use rustc_hash::FxHashSet;

struct AcceptedBid {
    id: PurchaseId,
    buyer: u32,
    preference: f32,
    value: f64,
}

impl AcceptedBid {
    fn collect(data: &SimulatorData) -> Vec<Self> {
        let mut bids = Vec::new();
        for country in data.continents.iter().flat_map(|c| &c.countries) {
            for talk in country.transfer_market.negotiations.values() {
                let Some(timing) = talk.after_loan.as_deref() else {
                    continue;
                };
                if timing.state == PurchaseState::Cleared && talk.status.is_active() {
                    bids.push(Self {
                        id: timing.id,
                        buyer: talk.buying_club_id,
                        preference: timing.preference.unwrap_or(f32::NEG_INFINITY),
                        value: SellerBidValuation::score(talk),
                    });
                }
            }
        }
        bids.sort_by(|a, b| {
            a.id.spell
                .player
                .cmp(&b.id.spell.player)
                .then_with(|| b.preference.total_cmp(&a.preference))
                .then_with(|| b.value.total_cmp(&a.value))
                .then(a.buyer.cmp(&b.buyer))
                .then(a.id.cmp(&b.id))
        });
        bids
    }

    fn eligible(&self, data: &SimulatorData) -> Result<(), PurchaseEnd> {
        let spell = self.id.spell;
        let (p, team) = data
            .player_with_team(spell.player)
            .ok_or(PurchaseEnd::OwnerLostRights)?;
        if p.future_purchase.is_some() || p.pending_pre_contract().is_some() || p.move_is_agreed() {
            return Err(PurchaseEnd::PriorCommitment);
        }
        let country = data
            .country(self.id.country)
            .ok_or(PurchaseEnd::RegistrationRefused)?;
        let talk = &country.transfer_market.negotiations[&self.id.negotiation];
        let timing = talk.after_loan.as_ref().unwrap();
        if p.loan_spell_id(team.club_id) != Some(spell)
            || p.contract_loan.as_ref().is_none_or(|loan| {
                loan.loan_future_fee_obligation || loan.loan_future_fee != timing.prior_option
            })
        {
            return Err(PurchaseEnd::LoanChanged);
        }
        if p.contract
            .as_ref()
            .is_none_or(|c| c.expiration < timing.earliest)
            || data.club(talk.selling_club_id).is_none()
        {
            return Err(PurchaseEnd::OwnerLostRights);
        }
        if !talk.funded_at_delivery(country) {
            return Err(PurchaseEnd::RegistrationRefused);
        }
        Ok(())
    }

    fn decide(&self, data: &mut SimulatorData, date: NaiveDate) -> bool {
        let result = self.eligible(data);
        let market = &mut data.country_mut(self.id.country).unwrap().transfer_market;
        let talk = market.negotiations.get_mut(&self.id.negotiation).unwrap();
        if let Err(cause) = result {
            talk.cancel_purchase(date, cause);
            return false;
        }
        if !talk.sign_after_loan(date) {
            talk.cancel_purchase(date, PurchaseEnd::Deadline);
            return false;
        }
        let commitment = PurchaseCommitment {
            id: self.id,
            buyer: self.buyer,
            arrival: talk.registration_start(),
        };
        data.player_mut(self.id.spell.player)
            .unwrap()
            .future_purchase = Some(commitment);
        true
    }
}

impl SimulatorData {
    pub(crate) fn confirm_future_purchases(&mut self, date: NaiveDate) {
        let bids = AcceptedBid::collect(self);
        let mut awarded = FxHashSet::default();
        for bid in bids {
            if awarded.contains(&bid.id.spell.player) {
                continue;
            }
            if bid.decide(self, date) {
                awarded.insert(bid.id.spell.player);
            }
        }
        if awarded.is_empty() {
            return;
        }
        for country in self.continents.iter_mut().flat_map(|c| &mut c.countries) {
            for talk in country.transfer_market.negotiations.values_mut() {
                if talk.status.is_active()
                    && awarded.contains(&talk.player_id)
                    && talk.after_loan.is_some()
                {
                    talk.cancel_purchase(date, PurchaseEnd::OtherOffer);
                }
            }
        }
    }
}
