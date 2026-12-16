//! One dated entry per active registration. Keep the football evidence
//! with the borrower and draw sale terms from the contracting club.
use super::{PlayerSummary, SellerPlausibilityContext, SummaryClubContext, SummaryInputs};
use crate::club::player::model::registration::LoanSpellId;
use crate::club::player::squad::plan::OwnershipObjective;
use crate::club::staff::perception::AbilityEstimator;
use crate::transfers::TransferListingType;
use crate::transfers::loan::LoanValuation;
use crate::{Club, Country, Player, SimulatorData, Team};
use chrono::NaiveDate;
use rayon::prelude::*;
use rustc_hash::FxHashMap;
use std::sync::Arc;

#[derive(Clone, Debug)]
pub struct LoanMarket {
    pub date: NaiveDate,
    pub spell: LoanSpellId,
    pub team: u32,
    pub country: u32,
    pub league: Option<u32>,
    pub borrower_wage: u32,
    pub full_wage: Option<u32>,
    pub employer_until: Option<NaiveDate>,
    pub recall: Option<NaiveDate>,
    pub option_price: Option<u32>,
    pub obligation: bool,
    pub committed: bool,
    pub parent_opening: Option<f32>,
    pub borrower_shortfall: f32,
    pub injured: bool,
    pub authority: Option<SaleAuthority>,
}

#[derive(Clone, Debug)]
pub struct SaleAuthority {
    pub club: u32,
    pub country: u32,
    pub code: String,
    pub name: String,
    pub price: f64,
    pub listed: bool,
    pub valuation: Option<LoanValuation>,
    pub protected: bool,
    pub world_reputation: i16,
    pub best_in_group: u8,
    pub seller: SellerPlausibilityContext,
}

impl SaleAuthority {
    fn read(
        country: &Country,
        club: &Club,
        player: &Player,
        spell: LoanSpellId,
        date: NaiveDate,
    ) -> Option<Self> {
        let team = club.teams.main()?;
        let ctx = SummaryClubContext::of(country, club, date, false);
        let mut seller = SummaryInputs::of(country, club, &ctx, team, player, date).seller_ctx;
        let group = player.position().position_group();
        let observed = AbilityEstimator::on(player, date);
        let level = observed.for_shirt().map_or(0.0, |r| r.level);
        let ahead = team
            .players
            .iter()
            .filter(|p| p.id != player.id && p.position().position_group() == group)
            .filter(|p| f32::from(AbilityEstimator::level_on(p, date)) > level)
            .count();
        seller.position_group_rank = ahead.min(254) as u8 + 1;
        let owner_plan = player
            .plan
            .as_ref()
            .filter(|plan| plan.owner == Some(club.id));
        let listed = country
            .transfer_market
            .public_listing(club.id, player.id, TransferListingType::Transfer)
            .is_some();
        let protected = owner_plan.is_some_and(|p| {
            matches!(
                p.intention.objective,
                OwnershipObjective::Retain
                    | OwnershipObjective::Succeed
                    | OwnershipObjective::DevelopForService
            ) && p.intention.horizon >= date
        });
        Some(Self {
            club: club.id,
            country: country.id,
            code: country.code.clone(),
            name: club.name.clone(),
            price: ctx.fees.fee(player, date, observed),
            listed,
            valuation: LoanValuation::read(player, spell, date),
            protected,
            world_reputation: ctx.club_world_rep,
            best_in_group: ctx.group_ranks.best(group),
            seller,
        })
    }
}

impl LoanMarket {
    fn read(
        country: &Country,
        team: &Team,
        p: &Player,
        date: NaiveDate,
        owner: Option<&Country>,
    ) -> Option<Self> {
        let loan = p.contract_loan.as_ref()?;
        let spell = p.loan_spell_id(team.club_id)?;
        let authority = spell.owner.filter(|id| *id != team.club_id).and_then(|id| {
            let source = owner?;
            SaleAuthority::read(source, source.club(id)?, p, spell, date)
        });
        Some(Self {
            date,
            spell,
            team: team.id,
            country: country.id,
            league: team.league_id,
            borrower_wage: p.roster_wage(),
            full_wage: p.contract.as_ref().map(|c| c.salary),
            employer_until: p.contract.as_ref().map(|c| c.expiration),
            recall: loan.loan_recall_available_after,
            option_price: loan.loan_future_fee,
            obligation: loan.loan_future_fee_obligation,
            committed: p.move_is_agreed()
                || p.future_purchase.is_some()
                || p.pending_pre_contract().is_some(),
            parent_opening: p.placement().and_then(|c| {
                let contact = c.parent;
                let fresh = contact
                    .last_contact
                    .is_some_and(|d| (0..=56).contains(&(date - d).num_days()));
                contact
                    .opening
                    .filter(|_| fresh && contact.speaker.is_some() && contact.confidence >= 0.45)
            }),
            borrower_shortfall: p
                .loan_involvement(date)
                .map_or(0.0, |r| r.severity.clamp(0.0, 1.0)),
            injured: p.player_attributes.is_injured,
            authority,
        })
    }

    pub fn current(&self, p: &Player, team: &Team, date: NaiveDate) -> bool {
        self.team == team.id && self.same_registration(p, team, date)
    }

    fn same_registration(&self, p: &Player, team: &Team, date: NaiveDate) -> bool {
        self.date == date
            && p.loan_spell_id(team.club_id) == Some(self.spell)
            && p.contract.as_ref().map(|c| c.expiration) == self.employer_until
            && p.contract.as_ref().map(|c| c.salary) == self.full_wage
            && p.contract_loan.as_ref().is_some_and(|l| {
                l.loan_future_fee == self.option_price
                    && l.loan_future_fee_obligation == self.obligation
                    && l.loan_recall_available_after == self.recall
            })
            && self.committed
                == (p.move_is_agreed()
                    || p.future_purchase.is_some()
                    || p.pending_pre_contract().is_some())
    }

    pub(super) fn for_player(
        country: &Country,
        team: &Team,
        p: &Player,
        date: NaiveDate,
    ) -> Option<Arc<Self>> {
        p.contract_loan.as_ref()?;
        if let Some(known) = country.transfer_market.loan_market.get(&p.id)
            && known.same_registration(p, team, date)
        {
            if known.team == team.id {
                return Some(Arc::clone(known));
            }
            // An internal move changes the fielding team, not the foreign employer.
            return Some(Arc::new(Self {
                team: team.id,
                league: team.league_id,
                ..(**known).clone()
            }));
        }
        Self::read(country, team, p, date, Some(country)).map(Arc::new)
    }

    pub(super) fn apply_to(&self, summary: &mut PlayerSummary) {
        summary.is_loan_listed = false;
        summary.home_return_wanted = false;
        summary.listed_loan_fee = None;
        summary.parent_loan = None;
        summary.is_listed = self.authority.as_ref().is_some_and(|a| a.listed);
        if let Some(owner) = &self.authority {
            summary.estimated_value = owner.price;
        }
    }
}

impl PlayerSummary {
    pub fn seller_id(&self) -> Option<u32> {
        match &self.loan {
            Some(info) => info.authority.as_ref().map(|a| a.club),
            None => Some(self.club_id),
        }
    }

    pub(crate) fn seller(&self) -> &SellerPlausibilityContext {
        self.authority().map_or(&self.seller_ctx, |a| &a.seller)
    }

    pub(crate) fn authority(&self) -> Option<&SaleAuthority> {
        self.loan.as_deref()?.authority.as_ref()
    }
}

impl SimulatorData {
    pub(crate) fn snapshot_loan_market(&mut self, date: NaiveDate) {
        // A loanee's employer may be abroad. Finish all reads against the
        // same world before publishing any country's replacement market.
        let mut by_country: FxHashMap<_, _> = self
            .continents
            .par_iter()
            .flat_map(|c| c.countries.par_iter())
            .map(|country| {
                let rows = country
                    .clubs
                    .par_iter()
                    .flat_map_iter(|club| club.teams.loanees())
                    .filter_map(|(team, player)| {
                        let owner = player
                            .parent_club_id()
                            .and_then(|id| self.country_by_club(id));
                        let view = LoanMarket::read(country, team, player, date, owner)?;
                        Some((player.id, Arc::new(view)))
                    })
                    .collect::<FxHashMap<_, _>>();
                (country.id, rows)
            })
            .collect();
        for country in self.continents.iter_mut().flat_map(|c| &mut c.countries) {
            country.transfer_market.loan_market =
                by_country.remove(&country.id).unwrap_or_default();
        }
    }
}

#[cfg(test)]
mod tests;
