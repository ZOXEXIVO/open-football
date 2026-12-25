//! A request can look beyond missed approaches without creating more bids.
//! All ordering here is a pure function of the day's shortlist.

use crate::club::player::transfer::FreeAgentMarketState;
use chrono::{Datelike, NaiveDate};

#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct SearchHistory {
    pub(crate) wait: i64,
    pub(crate) employer: Option<u32>,
}

impl SearchHistory {
    pub(crate) fn read(state: &FreeAgentMarketState, today: NaiveDate) -> Self {
        Self {
            wait: state.days_since_last_offer(today),
            employer: state.last_country_id.filter(|&country| {
                state.known_release && country != 0 && state.last_club_id.is_some_and(|id| id != 0)
            }),
        }
    }

    pub(crate) fn overlooked(self, live: bool) -> bool {
        self.wait >= 90 && !live
    }
}

pub(crate) struct ReviewBudget {
    limit: usize,
    checked: usize,
    spent: usize,
}

impl ReviewBudget {
    pub(crate) fn new(limit: usize) -> Self {
        Self {
            limit,
            checked: 0,
            spent: 0,
        }
    }

    pub(crate) fn exhausted(&self) -> bool {
        self.spent >= self.limit || self.checked >= self.limit.saturating_mul(2)
    }

    pub(crate) fn review(&mut self, pool: bool) -> bool {
        if self.exhausted() || (!pool && self.checked >= self.limit) {
            return false;
        }
        self.checked += 1;
        // A domestic expiry keeps its existing per-attempt limit.
        self.spent += usize::from(!pool);
        true
    }

    pub(crate) fn approached(&mut self) {
        self.spent += 1;
    }

    /// Keep the leader and all the usual eligibility checks. Only the marginal
    /// review can move, and never at the expense of stronger verified evidence.
    pub(crate) fn rotate<T>(
        ranked: &mut [T],
        limit: usize,
        date: NaiveDate,
        club: u32,
        request: u32,
        facts: impl Fn(&T) -> (u32, f32, f32, bool),
    ) {
        if limit == 0 || ranked.len() <= limit {
            return;
        }
        let slot = (limit - 1).max(1);
        let (_, cut, experience, _) = facts(&ranked[limit - 1]);
        let mut comparable = Vec::new();
        for (index, row) in ranked.iter().enumerate().skip(slot) {
            let (id, score, record, overlooked) = facts(row);
            if score < cut - 0.05 {
                break;
            }
            if overlooked && record >= experience {
                comparable.push((id, index));
            }
        }
        if comparable.is_empty() {
            return;
        }
        let offset = date.num_days_from_ce() as usize + club as usize + request as usize;
        // The pair of player id and rank is unique. Only today's one
        // position in identity order matters, even for a crowded pool.
        let today = offset % comparable.len();
        let (_, choice) = *comparable.select_nth_unstable(today).1;
        ranked[slot..=choice].rotate_right(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_misses_leave_room_for_the_fourth_but_never_a_fourth_offer() {
        let mut budget = ReviewBudget::new(3);
        let mut offers = Vec::new();
        for (i, roll) in [99, 98, 97, 5, 4, 3, 2].into_iter().enumerate() {
            if budget.review(true) && roll < 10 {
                offers.push(i + 1);
                budget.approached();
            }
        }
        assert_eq!(offers, [4, 5, 6]);
        assert_eq!(budget.checked, 6);
        for (pool, contact, expected) in [(true, false, 6), (false, false, 3), (true, true, 3)] {
            let mut budget = ReviewBudget::new(3);
            while budget.review(pool) {
                if contact {
                    budget.approached();
                }
            }
            assert_eq!(budget.checked, expected);
        }
        assert!(!ReviewBudget::new(0).review(true));
    }

    #[test]
    fn a_stable_shortlist_turns_over_without_displacing_the_lead_or_verified_minutes() {
        let first = NaiveDate::from_ymd_opt(2026, 8, 1).unwrap();
        let wait = SearchHistory {
            wait: 90,
            employer: None,
        };
        let mut seen = [false; 4];
        for n in 0..6 {
            let mut rows = [
                (1, 0.93, 0.7, true),
                (2, 0.8, 0.5, true),
                (3, 0.8, 0.5, true),
                (4, 0.8, 0.5, wait.overlooked(false)),
                (5, 0.8, 0.5, wait.overlooked(true)),
                (6, 0.78, 0.1, true),
                (7, 0.70, 0.5, true),
            ];
            ReviewBudget::rotate(&mut rows, 3, first.with_day(1 + n).unwrap(), 5, 12, |r| *r);
            assert_eq!(rows[0].0, 1);
            for row in &rows[..3] {
                seen[row.0 as usize - 1] = true;
            }
        }
        assert!(seen.into_iter().all(|s| s));
    }
}
