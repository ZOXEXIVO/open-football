//! Order the suitable clubs once. Price at most three jobs even if none
//! can be funded. Wider searches retain the weighted first draw.

use chrono::{Datelike, NaiveDate};
use std::cmp::Reverse;

pub(crate) struct CoverSearch;

impl CoverSearch {
    const LIMIT: usize = 3;

    pub(crate) fn order<T>(
        choices: &mut Vec<(T, f32)>,
        date: NaiveDate,
        player: u32,
        draw: impl FnOnce() -> Option<f32>,
    ) {
        if choices.len() <= 1 {
            return;
        }
        let mut start = 0;
        if let Some(draw) = draw() {
            let total = choices.iter().map(|(_, weight)| *weight).sum::<f32>();
            let mut left = draw * total;
            let index = choices
                .iter()
                .position(|(_, weight)| {
                    left -= weight;
                    left < 0.0
                })
                .unwrap_or(choices.len() - 1);
            choices.swap(0, index);
            start = 1;
        }
        let rest = &mut choices[start..];
        let offset = (date.num_days_from_ce() as usize + player as usize) % rest.len();
        rest.rotate_left(offset);
        // Only three clubs can be priced. Move the first best remaining
        // club to each slot, preserving the rotated order within a band.
        for slot in 0..rest.len().min(Self::LIMIT - start) {
            let remaining = &mut rest[slot..];
            let best = remaining
                .iter()
                .enumerate()
                .min_by_key(|(_, (_, weight))| Reverse((weight * 20.0) as u16))
                .unwrap()
                .0;
            remaining[..=best].rotate_right(1);
        }
        choices.truncate(Self::LIMIT);
    }

    pub(crate) fn one_year_wage(
        wait: bool,
        ordinary: u32,
        original_room: Option<u32>,
        one_year_room: Option<u32>,
        reservation: u32,
        professional: u32,
    ) -> Option<u32> {
        if !wait || ordinary <= original_room? {
            return None;
        }
        let wage = ordinary.min(one_year_room?);
        (wage >= reservation.max(professional)).then_some(wage)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounded_pricing_preserves_the_full_ranking_among_ties() {
        let day = NaiveDate::from_ymd_opt(2026, 8, 1).unwrap();
        for n in 2..60 {
            let original: Vec<_> = (0..n).map(|id| (id, (id % 7) as f32 * 0.021)).collect();
            for draw in [None, Some(0.0), Some(0.47), Some(1.0)] {
                let mut selected = original.clone();
                CoverSearch::order(&mut selected, day, 123, || draw);
                let mut expected = original.clone();
                let start = usize::from(draw.is_some());
                if draw.is_some() {
                    expected.swap(0, selected[0].0);
                }
                let rest = &mut expected[start..];
                let offset = (day.num_days_from_ce() as usize + 123) % rest.len();
                rest.rotate_left(offset);
                rest.sort_by_key(|(_, weight)| Reverse((weight * 20.0) as u16));
                expected.truncate(3);
                assert_eq!(selected, expected);
            }
        }
    }

    #[test]
    fn only_comparable_backups_rotate_and_wider_search_has_a_weighted_lead() {
        let start = NaiveDate::from_ymd_opt(2026, 8, 1).unwrap();
        let buyers = [(1, 0.2), (2, 1.0), (3, 0.52), (4, 0.52), (5, 0.52)];
        let mut previous = Vec::new();
        for day in 1..=5 {
            let mut order = buyers.to_vec();
            CoverSearch::order(&mut order, start.with_day(day).unwrap(), 123, || None);
            assert_eq!(order.len(), 3);
            assert_eq!(order[0].0, 2);
            previous.push(order[1].0);
            let mut wide = buyers.to_vec();
            CoverSearch::order(&mut wide, start, 123, || Some(0.0));
            assert_eq!(wide[0].0, 1);
            assert_eq!(wide.len(), 3);
        }
        previous.sort_unstable();
        previous.dedup();
        assert_eq!(previous.len(), 3);
    }

    #[test]
    fn a_short_deal_requires_payroll_pressure_and_both_floors() {
        let quote = |wait, room, short| {
            CoverSearch::one_year_wage(wait, 30000, Some(room), Some(short), 18000, 20000)
        };
        assert_eq!(quote(true, 25000, 25000), Some(25000));
        assert_eq!(quote(true, 10000, 19999), None);
        assert_eq!(
            CoverSearch::one_year_wage(true, 30000, Some(20000), Some(20000), 20001, 10000),
            None
        );
        assert_eq!(quote(false, 25000, 25000), None);
        assert_eq!(quote(true, 30000, 30000), None);
    }
}
