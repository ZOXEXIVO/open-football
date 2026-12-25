use crate::club::staff::perception::RoleAssessment;
use crate::transfers::market::{TransferListing, TransferListingType};
use crate::transfers::value::PlayerValuationCalculator;
use crate::{Club, Country, Player, PlayerValueCalculator};
use chrono::NaiveDate;
use rayon::prelude::*;
use rustc_hash::FxHashMap;

/// Published sale and loan prices for one immutable market pass.
pub(crate) struct ScoutingFees {
    quotes: FxHashMap<u32, f64>,
    loans: FxHashMap<u32, LoanQuote>,
    pub league: u16,
    club: u16,
    price_level: f32,
}

struct LoanQuote {
    fee: f64,
    available: Option<NaiveDate>,
}

impl ScoutingFees {
    pub fn of(country: &Country, seller: &Club) -> Self {
        let rows = country
            .transfer_market
            .listings
            .open()
            .filter(|l| l.club_id == seller.id);
        Self::from_listings(country, seller, rows)
    }

    /// Partition open rows once, in publication order. A later market
    /// mutation always requires a fresh pass.
    pub(crate) fn by_club(country: &Country) -> impl IndexedParallelIterator<Item = (&Club, Self)> {
        let mut open = FxHashMap::default();
        for row in country.transfer_market.listings.open() {
            open.entry(row.club_id).or_insert_with(Vec::new).push(row);
        }
        country.clubs.par_iter().map(move |club| {
            let rows = open.get(&club.id).into_iter().flatten().copied();
            (club, Self::from_listings(country, club, rows))
        })
    }

    fn from_listings<'a>(
        country: &Country,
        seller: &Club,
        rows: impl Iterator<Item = &'a TransferListing>,
    ) -> Self {
        let (league, club) = PlayerValuationCalculator::seller_context(country, seller);
        let mut quotes: FxHashMap<_, _> = seller
            .transfer_plan
            .sell_list
            .iter()
            .filter(|entry| entry.asking > 0.0)
            .map(|entry| (entry.player_id, entry.asking))
            .collect();
        let mut loans = FxHashMap::default();
        for row in rows {
            if row.is_live_sale() {
                quotes.insert(row.player_id, row.asking_price.amount);
            } else if row.listing_type == TransferListingType::Loan
                && row.status.is_open()
                && row.is_seller_advertised()
            {
                // public_listing returns the first matching loan, while
                // live sales override previous prices in publication order.
                loans.entry(row.player_id).or_insert_with(|| LoanQuote {
                    fee: row.asking_price.amount,
                    available: row
                        .available_loan_from(seller.id)
                        .then_some(row.listed_date),
                });
            }
        }
        Self {
            quotes,
            loans,
            league,
            club,
            price_level: country.settings.pricing.price_level,
        }
    }

    pub(crate) fn listed_for_loan(&self, player: u32) -> Option<NaiveDate> {
        self.loans.get(&player)?.available
    }

    pub(crate) fn loan_fee(&self, player: u32) -> Option<f64> {
        self.loans.get(&player).map(|quote| quote.fee)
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
    use crate::transfers::market::{TransferListingOrigin, TransferListingStatus};
    use crate::transfers::tests::kit::{TestClub, TestCountry, TestDate, TestPlayer};

    #[test]
    fn a_market_pass_preserves_the_first_public_loan_and_the_last_live_sale() {
        let day = TestDate::today();
        let mut country = TestCountry::new(1)
            .clubs(vec![TestClub::new(2).build(), TestClub::new(1).build()])
            .build();
        let loan = |club, fee| {
            TransferListing::new(
                41,
                club,
                21,
                CurrencyValue::new(fee, Currency::Usd),
                day,
                TransferListingType::Loan,
            )
        };
        let mut closed = loan(1, 100.);
        closed.status = TransferListingStatus::Completed;
        let mut private = loan(1, 200.);
        private.origin = TransferListingOrigin::SyntheticUnsolicited;
        let mut first = loan(1, 300.);
        first.status = TransferListingStatus::InNegotiation;
        country.transfer_market.listings.extend([
            closed,
            private,
            loan(2, 0.),
            first,
            loan(1, 400.),
        ]);
        for fee in [500., 600.] {
            country.transfer_market.listings.push(TransferListing::new(
                41,
                1,
                21,
                CurrencyValue::new(fee, Currency::Usd),
                day,
                TransferListingType::Transfer,
            ));
        }
        let all: Vec<_> = ScoutingFees::by_club(&country).collect();
        for (club, fees) in &all {
            let row = country
                .transfer_market
                .public_listing(club.id, 41, TransferListingType::Loan)
                .unwrap();
            assert_eq!(fees.loan_fee(41), Some(row.asking_price.amount));
            assert_eq!(fees.listed_for_loan(41), Some(day));
            assert_eq!(fees.loan_fee(99), None);
        }
        assert_eq!(all[0].0.id, 2);
        assert_eq!(all[0].1.loan_fee(41), Some(0.));
        assert_eq!(all[1].1.loan_fee(41), Some(300.));
        assert_eq!(all[1].1.quotes.get(&41), Some(&600.));
        drop(all);
        country.transfer_market.listings.clear();
        assert!(ScoutingFees::by_club(&country).all(|(_, fees)| fees.loan_fee(41).is_none()));
    }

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
