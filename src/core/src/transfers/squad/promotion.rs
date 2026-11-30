//! The stronger division a promoted first team is recruiting to play in.

use crate::club::person::CareerRunway;
use crate::club::player::calculators::WageCalculator;
use crate::club::staff::perception::AbilityEstimator;
use crate::transfers::market::{TransferListingStatus, TransferListingType};
use crate::transfers::pipeline::{TransferApproach, TransferRequest};
use crate::transfers::value::upgrade::UpgradeMath;
use crate::transfers::view::player::PlayerView;
use crate::{Club, Country, Person};
use chrono::{Datelike, NaiveDate};

#[derive(Debug, Clone, Copy)]
pub struct PromotionReview {
    pub on: NaiveDate,
    pub league_id: u32,
    pub season_start_year: i32,
    /// The standing of the first teams the new division actually fields.
    pub standard: f32,
}

impl PromotionReview {
    pub(crate) fn entering(country: &Country, league_id: u32, date: NaiveDate) -> Option<Self> {
        let league = country
            .leagues
            .leagues
            .iter()
            .find(|l| l.id == league_id && !l.friendly)?;
        let mut peers: Vec<_> = country
            .clubs
            .iter()
            .filter_map(|c| c.teams.main())
            .filter(|team| team.league_id == Some(league_id))
            .map(|team| team.reputation.overall_score())
            .collect();
        peers.sort_unstable_by(f32::total_cmp);
        let standard = peers
            .get(peers.len() / 2)
            .copied()
            .unwrap_or_else(|| f32::from(league.reputation) / 10_000.0);
        let opens = &league.settings.season_starting_half;
        let season_start_year = date.year()
            + i32::from(
                (date.month(), date.day())
                    > (u32::from(opens.from_month), u32::from(opens.from_day)),
            );
        Some(Self {
            on: date,
            league_id,
            season_start_year,
            standard,
        })
    }
}

/// A quote for the same shirt on the same three-season planning horizon.
/// Football beyond the contract is unsecured. Wages owed after a player's
/// useful service still count, and a loan leaves no saleable registration.
#[derive(Clone, Copy)]
pub(crate) struct ShirtQuote {
    fee: f64,
    annual_wage: f64,
    years: f64,
    age: u8,
    level: u8,
    loan: bool,
}

impl ShirtQuote {
    pub(crate) fn new(fee: f64, wage: u32, years: f64, age: u8, level: u8, loan: bool) -> Self {
        Self {
            fee,
            annual_wage: f64::from(wage),
            years,
            level,
            age,
            loan,
        }
    }

    fn value(self, request: &TransferRequest, annual_value: f64) -> f64 {
        let service = self
            .years
            .min(3.0)
            .min((36.0 - f64::from(self.age)).max(1.0));
        let incumbent = request
            .ideal_ability
            .saturating_sub(request.division_shortfall);
        let closes = (f64::from(self.level.saturating_sub(incumbent))
            / f64::from(request.division_shortfall.max(1)))
        .min(1.25);
        let resale = if self.loan {
            0.0
        } else {
            self.fee * f64::from(CareerRunway::at(self.age)) * 0.5
        };
        let cost =
            self.fee + UpgradeMath::agent_fee(self.fee) - resale + self.annual_wage * self.years;
        annual_value * service * closes - cost
    }

    fn affordable(self, fee_room: f64, wage_room: Option<f64>) -> bool {
        self.fee <= fee_room && wage_room.is_none_or(|room| self.annual_wage <= room)
    }

    fn contract_years(age: u8) -> f64 {
        2.0 + f64::from(CareerRunway::at(age)) * 2.0
    }

    /// Choose how to approach a particular owner for a durable first-team gap.
    pub(crate) fn approach(
        request: &TransferRequest,
        fee_room: f64,
        wage_room: Option<f64>,
        fee: f64,
        wage: u32,
        buyer_score: f32,
        age: u8,
        level: u8,
    ) -> TransferApproach {
        let permanent = Self::new(fee, wage, Self::contract_years(age), age, level, false);
        let (carried, _) = WageCalculator::loan_wage_split_v2(wage, buyer_score, 0.0);
        let loan = Self::new(
            (fee * 0.07).max(f64::from(wage) * 0.35),
            carried,
            1.0,
            age,
            level,
            true,
        );
        let annual_value = Self::annual_value(request, wage);
        if permanent.affordable(fee_room, wage_room)
            && (!loan.affordable(fee_room, wage_room)
                || permanent.value(request, annual_value) >= loan.value(request, annual_value))
        {
            TransferApproach::PermanentTransfer
        } else {
            TransferApproach::Loan
        }
    }

    fn annual_value(request: &TransferRequest, market_wage: u32) -> f64 {
        // Value the football at the cost of a starter and the part of the
        // shirt's fee envelope the club could invest for a season.
        f64::from(market_wage) + request.budget_allocation / 3.0
    }

    /// Compare an available free signing with the buyers' other public,
    /// affordable domestic options. A rival who has already committed to
    /// someone or who demands too much cannot keep the free player waiting.
    pub(crate) fn competitive_free(
        self,
        country: &Country,
        buyer: &Club,
        request: &TransferRequest,
        date: NaiveDate,
    ) -> bool {
        if request.division_shortfall == 0 {
            return true;
        }
        let fee_room = request
            .budget_allocation
            .min(buyer.transfer_plan.available_budget());
        let wage_room = buyer.finance.wage_budget.as_ref().map(|budget| {
            budget.amount
                - buyer
                    .teams
                    .iter()
                    .map(|team| f64::from(team.get_annual_salary()))
                    .sum::<f64>()
        });
        if !self.affordable(fee_room, wage_room) {
            return false;
        }
        let annual_value = Self::annual_value(request, self.annual_wage as u32);
        let offered = self.value(request, annual_value);
        let buyer_score = buyer
            .teams
            .main()
            .map_or(0.0, |team| team.reputation.overall_score());
        !country.transfer_market.listings.iter().any(|listing| {
            if listing.status != TransferListingStatus::Available
                || listing.club_id == buyer.id
                || listing.asking_price.amount > fee_room
                || listing.listing_type == TransferListingType::EndOfContract
            {
                return false;
            }
            let Some(source) = country.clubs.iter().find(|c| c.id == listing.club_id) else {
                return false;
            };
            let Some(player) = PlayerView::find_player_in_club(source, listing.player_id) else {
                return false;
            };
            let level = AbilityEstimator::observable_level(player);
            if player.position().position_group() != request.position.position_group()
                || !request.admits(level, 0)
                || player.pending_pre_contract().is_some()
            {
                return false;
            }
            let loan = listing.listing_type == TransferListingType::Loan;
            let wage = player.contract.as_ref().map_or(0, |c| c.salary);
            let (wage, years) = if loan {
                (
                    WageCalculator::loan_wage_split_v2(
                        wage,
                        buyer_score,
                        source.philosophy.development_lean(),
                    )
                    .0,
                    1.0,
                )
            } else {
                (wage, Self::contract_years(player.age(date)))
            };
            let other = Self::new(
                listing.asking_price.amount,
                wage,
                years,
                player.age(date),
                level,
                loan,
            );
            other.affordable(fee_room, wage_room) && other.value(request, annual_value) > offered
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PlayerPositionType;
    use crate::transfers::loan::agreement::BorrowerNeed;
    use crate::transfers::pipeline::{TransferNeedPriority, TransferNeedReason};

    #[test]
    fn three_unfunded_shirts_can_borrow_and_a_funded_club_can_buy_the_starter() {
        for position in [
            PlayerPositionType::DefenderCenter,
            PlayerPositionType::MidfielderCenter,
            PlayerPositionType::Striker,
        ] {
            let mut request = TransferRequest::new(
                1,
                position,
                TransferNeedPriority::Critical,
                TransferNeedReason::FormationGap,
                105,
                120,
                100_000.0,
            );
            request.division_shortfall = 30;
            let quote = |r: &TransferRequest| {
                ShirtQuote::approach(
                    r,
                    r.budget_allocation,
                    Some(450_000.0),
                    800_000.0,
                    200_000,
                    0.45,
                    25,
                    120,
                )
            };
            let demand = |r: &TransferRequest| {
                BorrowerNeed {
                    requested: true,
                    level_shortfall: 0,
                    age_excess: 0,
                    vacancy: 0.5,
                }
                .for_budget(Some(r), 800_000.0)
            };
            let unfunded = demand(&request);
            assert_eq!(quote(&request), TransferApproach::Loan);
            request.budget_allocation = 3_000_000.0;
            assert_eq!(quote(&request), TransferApproach::PermanentTransfer);
            assert!(demand(&request) < unfunded);
        }
    }
}
