//! The one resolved term a loan is written against.
//!
//! Every origin — a manual editor loan, a domestic market deal, a
//! cross-border move, a loan-back — states a [`LoanLength`]; [`LoanTerm`]
//! turns that request into the concrete start and end dates that the
//! offer, contract, completed-transfer record and career ledger all read.
//! Resolving once here is what keeps the same loan from being recorded
//! with different end dates.

use crate::league::League;
use crate::transfers::deal::offer::TransferOffer;
use chrono::NaiveDate;

/// What the parties asked for: an agreed last day, or a number of
/// campaigns in the borrower's league.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoanLength {
    /// The parties agreed the last day of the spell.
    Until(NaiveDate),
    /// A spell lasting this many campaigns, counted on the borrower's
    /// league calendar.
    Seasons(u32),
}

/// A loan's resolved dates. The end is authoritative for the loan
/// contract, the completed-transfer record and the career ledger.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LoanTerm {
    pub start: NaiveDate,
    pub end: NaiveDate,
}

impl LoanTerm {
    /// Resolve `length` from `start`, using the borrower's league
    /// calendar for a season request. The owner's league is passed only
    /// when the borrower has no resolvable league.
    ///
    /// Returns `None` for a term that does not end after it starts, so
    /// every caller refuses an invalid spell instead of registering one.
    pub fn resolve(league: Option<&League>, start: NaiveDate, length: LoanLength) -> Option<Self> {
        let end = match length {
            LoanLength::Until(end) => end,
            LoanLength::Seasons(seasons) => league?
                .settings
                .season_end_after(start, seasons.checked_sub(1)?)?,
        };
        (end > start).then_some(Self { start, end })
    }

    /// Resolve the term an offer asks for: its explicit end (or legacy
    /// month count) as agreed, otherwise one season in the given league.
    pub fn from_offer(
        offer: &TransferOffer,
        league: Option<&League>,
        start: NaiveDate,
    ) -> Option<Self> {
        let length = offer
            .loan_end()
            .map_or(LoanLength::Seasons(1), LoanLength::Until);
        Self::resolve(league, start, length)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::league::{DayMonthPeriod, LeagueSettings};

    fn date(year: i32, month: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(year, month, day).unwrap()
    }

    fn league(ending: DayMonthPeriod) -> League {
        let settings = LeagueSettings {
            season_starting_half: DayMonthPeriod::new(1, 8, 31, 12),
            season_ending_half: ending,
            tier: 1,
            promotion_spots: 0,
            relegation_spots: 0,
            league_group: None,
            split_season: false,
        };
        League::new(1, "L".into(), "l".into(), 1, 5_000, settings, false)
    }

    fn may_closing() -> League {
        league(DayMonthPeriod::new(1, 1, 31, 5))
    }

    fn december_closing() -> League {
        league(DayMonthPeriod::new(1, 1, 31, 12))
    }

    #[test]
    fn an_agreed_end_is_used_as_agreed() {
        let term = LoanTerm::resolve(
            Some(&december_closing()),
            date(2026, 7, 1),
            LoanLength::Until(date(2027, 1, 31)),
        );
        assert_eq!(
            term,
            Some(LoanTerm {
                start: date(2026, 7, 1),
                end: date(2027, 1, 31),
            })
        );
    }

    #[test]
    fn a_season_request_ends_on_the_borrowers_close() {
        let term = LoanTerm::resolve(
            Some(&may_closing()),
            date(2026, 7, 1),
            LoanLength::Seasons(1),
        );
        assert_eq!(
            term,
            Some(LoanTerm {
                start: date(2026, 7, 1),
                end: date(2027, 5, 31),
            })
        );
    }

    #[test]
    fn two_seasons_end_on_the_borrowers_second_close() {
        let term = LoanTerm::resolve(
            Some(&december_closing()),
            date(2026, 7, 1),
            LoanLength::Seasons(2),
        );
        assert_eq!(
            term,
            Some(LoanTerm {
                start: date(2026, 7, 1),
                end: date(2027, 12, 31),
            })
        );
    }

    #[test]
    fn a_season_request_without_a_league_cannot_resolve() {
        assert_eq!(
            LoanTerm::resolve(None, date(2026, 7, 1), LoanLength::Seasons(1)),
            None
        );
    }

    #[test]
    fn a_zero_season_request_is_invalid() {
        assert_eq!(
            LoanTerm::resolve(
                Some(&may_closing()),
                date(2026, 7, 1),
                LoanLength::Seasons(0),
            ),
            None
        );
    }

    #[test]
    fn an_end_on_or_before_the_start_is_rejected() {
        assert_eq!(
            LoanTerm::resolve(None, date(2026, 7, 1), LoanLength::Until(date(2026, 7, 1)),),
            None
        );
        assert_eq!(
            LoanTerm::resolve(None, date(2026, 7, 1), LoanLength::Until(date(2026, 6, 30)),),
            None
        );
        assert_eq!(
            LoanTerm::resolve(
                Some(&may_closing()),
                date(2027, 5, 31),
                LoanLength::Seasons(1),
            ),
            None
        );
    }
}
