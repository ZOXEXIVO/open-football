use crate::club::staff::perception::RoleAssessment;
use crate::transfers::value::PlayerValuationCalculator;
use crate::{Club, Country, Player, PlayerValueCalculator};
use chrono::NaiveDate;
use rustc_hash::FxHashMap;

/// Published sale prices and the market in which this seller operates.
pub(crate) struct ScoutingFees {
    quotes: FxHashMap<u32, f64>,
    pub league: u16,
    club: u16,
    price_level: f32,
}

impl ScoutingFees {
    pub fn of(country: &Country, seller: &Club) -> Self {
        let (league, club) = PlayerValuationCalculator::seller_context(country, seller);
        let mut quotes: FxHashMap<_, _> = seller
            .transfer_plan
            .sell_list
            .iter()
            .filter(|entry| entry.asking > 0.0)
            .map(|entry| (entry.player_id, entry.asking))
            .collect();
        for sale in country
            .transfer_market
            .listings
            .iter()
            .filter(|l| l.club_id == seller.id && l.is_live_sale())
        {
            quotes.insert(sale.player_id, sale.asking_price.amount);
        }
        Self {
            quotes,
            league,
            club,
            price_level: country.settings.pricing.price_level,
        }
    }

    pub fn fee(&self, player: &Player, date: NaiveDate, read: RoleAssessment) -> f64 {
        self.quotes.get(&player.id).copied().unwrap_or_else(|| {
            PlayerValueCalculator::scouting_estimate(
                player,
                date,
                self.price_level,
                self.league,
                self.club,
                read,
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PlayerSkills;
    use crate::club::player::statistics::TestDisplay;
    use crate::club::staff::perception::AbilityEstimator;
    use crate::shared::{Currency, CurrencyValue};
    use crate::transfers::market::{TransferListing, TransferListingType};
    use crate::transfers::tests::kit::{TestClub, TestCountry, TestDate, TestPlayer};

    #[test]
    fn an_unquoted_fee_follows_showings_and_contracts_and_a_seller_quote_wins() {
        let date = TestDate::on(2026, 8, 1);
        let seller = TestClub::new(1).reputation(6000).build();
        let mut country = TestCountry::new(1).build();
        let fees = ScoutingFees::of(&country, &seller);
        let mut player = TestPlayer::new(41)
            .on(date)
            .age(24)
            .contract_until(40_000, TestDate::on(2028, 8, 1))
            .build();
        let fee =
            |fees: &ScoutingFees, p: &Player| fees.fee(p, date, AbilityEstimator::on(p, date));
        let uncovered = fee(&fees, &player);
        assert!((uncovered - 80_000.0).abs() < 200.0);
        TestDisplay::at_level(&mut player, date, 125);
        let assessed = fee(&fees, &player);
        assert!(assessed > uncovered);
        player.player_attributes.current_ability = 1;
        player.player_attributes.potential_ability = 200;
        player.skills = PlayerSkills::flat_for_ability(198);
        assert_eq!(fee(&fees, &player), assessed);
        for quoted in [123_456.0, 0.0] {
            country.transfer_market.listings.clear();
            country.transfer_market.add_listing(TransferListing::new(
                player.id,
                seller.id,
                21,
                CurrencyValue::new(quoted, Currency::Usd),
                date,
                TransferListingType::Transfer,
            ));
            assert_eq!(fee(&ScoutingFees::of(&country, &seller), &player), quoted);
        }
        assert_eq!(player.contract.as_ref().unwrap().salary, 40_000);
    }
}
