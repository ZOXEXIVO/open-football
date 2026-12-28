use crate::Country;
use crate::country::economy::inflation::MarketInflation;
use crate::transfers::TransferType;
use crate::utils::DateUtils;
use chrono::{Datelike, Duration, NaiveDate};
use log::debug;

impl Country {
    pub(crate) fn on_international_competitions(&mut self, date: NaiveDate) {
        for competition in &mut self.international_competitions {
            competition.simulate_round(date);
        }
    }

    pub(crate) fn on_economic_factors(&mut self, date: NaiveDate) {
        if DateUtils::is_month_beginning(date) {
            self.economic_factors.monthly_update();
        }
        self.update_market_price_level(date);
    }

    /// Move the country's transfer-market price level once a year.
    ///
    /// `price_level` feeds every player valuation and the board's own budget
    /// ceiling, and it was loaded once from the country data and never moved
    /// again — so a league could treble its television income over a decade
    /// and its players' valuations would not notice.
    ///
    /// The driver is DEMAND against the money behind it (gross fees paid ÷
    /// what the country's clubs earn), never the valuations themselves: a
    /// market that re-priced off its own prices would spiral. See
    /// [`MarketInflation`].
    fn update_market_price_level(&mut self, date: NaiveDate) {
        if !MarketInflation::is_repricing_day(date) {
            return;
        }
        let year_ago = date - Duration::days(365);
        let gross_spend: f64 = self
            .transfer_market
            .transfer_history
            .iter()
            .filter(|t| t.transfer_date >= year_ago)
            .filter(|t| matches!(t.transfer_type, TransferType::Permanent))
            .map(|t| t.fee.amount.max(0.0))
            .sum();
        let league_income: f64 = self
            .clubs
            .iter()
            .map(|c| c.finance.estimated_annual_income(date).max(0) as f64)
            .sum();

        let current = self.settings.pricing.price_level;
        let next = MarketInflation::next_level(current, gross_spend, league_income);
        if (next - current).abs() > f32::EPSILON {
            debug!(
                "Country {} price level {:.3} -> {:.3} (spend {:.0} / income {:.0})",
                self.name, current, next, gross_spend, league_income
            );
            self.settings.pricing.price_level = next;
        }
    }

    /// One review of the completed calendar year. Only settled senior
    /// competitions contribute to domestic standing. Qualifying results
    /// come from the closed continental edition and are consumed once.
    pub(crate) fn on_country_reputation(&mut self, date: NaiveDate) {
        let year = date.year() - 1;
        if date.ordinal() != 1 || self.reputation_review.year.is_some_and(|last| last >= year) {
            return;
        }
        let mut senior = 0u32;
        let mut balance = 0.0;
        let mut youth = 0u32;
        for league in &self.leagues.leagues {
            let Some(season) = league
                .last_settlement
                .as_ref()
                .filter(|s| s.closed_on.year() == year)
            else {
                continue;
            };
            if league.is_cup {
                continue;
            }
            if league.friendly {
                youth += season.statistics.total_matches;
            } else if season.statistics.total_matches > 0
                && self.clubs.iter().any(|club| {
                    club.first_team()
                        .is_some_and(|team| team.league_id == Some(league.id))
                })
            {
                balance += season.statistics.competitive_balance_index;
                senior += 1;
            }
        }
        let transfers = self
            .transfer_market
            .transfer_history
            .iter()
            .filter(|t| {
                t.transfer_date.year() == year && matches!(t.transfer_type, TransferType::Permanent)
            })
            .count();
        let review = &mut self.reputation_review;
        review.year = Some(year);
        review.transfers = transfers;
        review.youth_matches = youth;
        review.senior_balance = (senior > 0).then_some(balance / senior.max(1) as f32);
        let domestic = review
            .senior_balance
            .map_or(0.0, |score| (score - 0.5) * 12.0);
        let continental = review
            .continental
            .take()
            .map_or(0.0, |(_, points)| points.clamp(0.0, 20.0));
        let market = match transfers {
            0..=20 => 0,
            21..=50 => 1,
            _ => 3,
        };
        let change = (domestic + continental).round() as i32 + market;
        self.reputation = (i32::from(self.reputation) + change).clamp(0, 10000) as u16;
    }
}
