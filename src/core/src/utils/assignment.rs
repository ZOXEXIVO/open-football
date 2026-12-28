use std::cell::RefCell;
use std::mem::swap;

thread_local! {
    // At most 65 rows per worker. No parallel work or callbacks run while
    // borrowed, and every score row is overwritten before it is read.
    static OUTFIELD: RefCell<Vec<[f32; 1024]>> = const { RefCell::new(Vec::new()) };
}

/// Maximum-total assignment of candidates to slots by bitmask DP: each
/// candidate takes at most one slot, and as many slots are filled as there
/// are candidates to fill them.
pub struct SlotAssignment;

impl SlotAssignment {
    const UNREACHED: u8 = u8::MAX;
    const SKIPPED: u8 = u8::MAX - 1;

    /// `scores[candidate * slots + slot]` is what the candidate is worth in
    /// the slot. A candidate flagged in `must_place` is never left out: the
    /// others are placed around him. Returns, for each slot, the candidate
    /// placed there.
    pub fn solve(scores: &[f32], slots: usize, must_place: &[bool]) -> Vec<Option<usize>> {
        // The usual formation has ten outfield shirts. Retaining its score
        // rows makes the inner loop a contiguous add and maximum. Limit the
        // scratch space and leave non-finite arithmetic to the general DP.
        if slots == 10
            && (1..=64).contains(&must_place.len())
            && scores[..must_place.len() * 10]
                .iter()
                .all(|v| v.abs() < f32::MAX / 16.0)
        {
            return OUTFIELD.with_borrow_mut(|table| Self::outfield(scores, must_place, table));
        }
        Self::general(scores, slots, must_place)
    }

    fn outfield(
        scores: &[f32],
        required: &[bool],
        table: &mut Vec<[f32; 1024]>,
    ) -> Vec<Option<usize>> {
        let n = required.len();
        if table.len() <= n {
            table.resize(n + 1, [f32::NEG_INFINITY; 1024]);
        }
        table[0][0] = 0.0;
        for (i, row) in scores.as_chunks::<10>().0.iter().take(n).enumerate() {
            let (done, rest) = table.split_at_mut(i + 1);
            let prev = &done[i];
            let next = &mut rest[0];
            // With ten or fewer candidates every one must be assigned.
            if n > 10 && !required[i] {
                *next = *prev;
            } else {
                next.fill(f32::NEG_INFINITY);
            }
            Self::advance::<1>(prev, next, row[0]);
            Self::advance::<2>(prev, next, row[1]);
            Self::advance::<4>(prev, next, row[2]);
            Self::advance::<8>(prev, next, row[3]);
            Self::advance::<16>(prev, next, row[4]);
            Self::advance::<32>(prev, next, row[5]);
            Self::advance::<64>(prev, next, row[6]);
            Self::advance::<128>(prev, next, row[7]);
            Self::advance::<256>(prev, next, row[8]);
            Self::advance::<512>(prev, next, row[9]);
        }

        let mut assigned = vec![None; 10];
        let last = &table[n];
        let mut mask = if n >= 10 {
            1023
        } else {
            (0..1024usize)
                .filter(|m| m.count_ones() == n as u32)
                .max_by(|a, b| last[*a].total_cmp(&last[*b]))
                .unwrap()
        };
        if !last[mask].is_finite() {
            return assigned;
        }
        // Recreate just the winning path using the same f32 additions.
        // A placement beats a skip on a tie, then the higher shirt wins.
        for i in (0..n).rev() {
            for slot in (0..10).rev() {
                let bit = 1 << slot;
                if mask & bit != 0
                    && table[i][mask ^ bit] + scores[i * 10 + slot] == table[i + 1][mask]
                {
                    assigned[slot] = Some(i);
                    mask ^= bit;
                    break;
                }
            }
        }
        assigned
    }

    /// Each half-block has a compile-time width so the compiler can
    /// vectorize the independent transitions without scattering choices.
    #[inline]
    fn advance<const BIT: usize>(prev: &[f32; 1024], next: &mut [f32; 1024], score: f32) {
        for base in (0..1024).step_by(BIT * 2) {
            for i in 0..BIT {
                let v = prev[base + i] + score;
                let best = &mut next[base + BIT + i];
                *best = if v >= *best { v } else { *best };
            }
        }
    }

    fn general(scores: &[f32], slots: usize, must_place: &[bool]) -> Vec<Option<usize>> {
        let candidates = must_place.len();
        if slots == 0 || candidates == 0 {
            return vec![None; slots];
        }
        let full_mask = (1usize << slots) - 1;
        let states = full_mask + 1;
        // One byte per (candidate, mask) records the move that reached it:
        // the slot taken, or the skip. The mask it came from follows from
        // that, and only two rows of scores are ever live.
        let mut dp = vec![f32::NEG_INFINITY; states];
        let mut next = vec![f32::NEG_INFINITY; states];
        let mut moves = vec![Self::UNREACHED; (candidates + 1) * states];
        dp[0] = 0.0;

        for i in 0..candidates {
            let row = (i + 1) * states;
            let decisions = &mut moves[row..row + states];
            if must_place[i] {
                next.fill(f32::NEG_INFINITY);
            } else {
                decisions.fill(Self::SKIPPED);
                for (best, &current) in next.iter_mut().zip(&dp) {
                    *best = if current.is_finite() {
                        current
                    } else {
                        f32::NEG_INFINITY
                    };
                }
            }
            for (slot, &score) in scores[i * slots..(i + 1) * slots].iter().enumerate() {
                Self::place(&dp, &mut next, decisions, slot, score);
            }
            swap(&mut dp, &mut next);
        }

        // Every slot when there are candidates enough; otherwise the best
        // filling of as many as there are candidates.
        let filled = slots.min(candidates) as u32;
        let best = (0..=full_mask)
            .filter(|mask| mask.count_ones() == filled && dp[*mask].is_finite())
            .max_by(|a, b| dp[*a].total_cmp(&dp[*b]));
        let mut assigned = vec![None; slots];
        let Some(mut mask) = best else {
            return assigned;
        };
        for i in (1..=candidates).rev() {
            match moves[i * states + mask] {
                Self::UNREACHED => break,
                Self::SKIPPED => {}
                slot => {
                    assigned[slot as usize] = Some(i - 1);
                    mask &= !(1usize << slot);
                }
            }
        }
        assigned
    }

    /// States without this shirt occupy the first half of each block. Placing
    /// the candidate moves them to the matching states in its second half.
    fn place(current: &[f32], next: &mut [f32], decisions: &mut [u8], slot: usize, score: f32) {
        let bit = 1 << slot;
        let block = bit * 2;
        for ((from, to), choices) in current
            .chunks_exact(block)
            .zip(next.chunks_exact_mut(block))
            .zip(decisions.chunks_exact_mut(block))
        {
            for ((&previous, best), choice) in from[..bit]
                .iter()
                .zip(&mut to[bit..])
                .zip(&mut choices[bit..])
            {
                let candidate = previous + score;
                // A higher shirt bit has a smaller predecessor mask and won
                // ties first in the ascending-mask traversal. Visiting bits
                // from low to high restores that priority by replacing ties.
                if previous.is_finite() && candidate >= *best {
                    *best = candidate;
                    *choice = slot as u8;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ten_shirts_match_the_general_assignment_including_ties_and_pins() {
        let mut state = 0x7f31_2a93u32;
        let mut next = || {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            state
        };
        for n in [1, 3, 5, 9, 10, 11, 17, 26, 40, 64] {
            for case in 0..8 {
                let required: Vec<_> = (0..n)
                    .map(|_| case == 1 || case > 2 && next().is_multiple_of(5))
                    .collect();
                let scores: Vec<_> = (0..n * 10)
                    .map(|_| match case {
                        0 | 1 => 4.0,
                        2 => (next() % 5) as f32,
                        3 => (next() as i32 as f32) * 0.00001,
                        _ if !next().is_multiple_of(3) => -10_000.0,
                        _ => (next() % 100_000) as f32 * 0.001,
                    })
                    .collect();
                assert_eq!(
                    SlotAssignment::solve(&scores, 10, &required),
                    SlotAssignment::general(&scores, 10, &required),
                    "players {n}, case {case}"
                );
            }
        }
    }

    #[test]
    fn it_takes_the_best_total_not_each_slots_best_man() {
        // The first man is the best in both slots; he goes where the second
        // man is weakest.
        let scores = [9.0, 8.0, 7.0, 2.0];
        assert_eq!(
            SlotAssignment::solve(&scores, 2, &[false, false]),
            vec![Some(1), Some(0)]
        );
    }

    #[test]
    fn a_candidate_who_must_be_placed_is_placed() {
        let scores = [9.0, 8.0, 1.0];
        assert_eq!(
            SlotAssignment::solve(&scores, 1, &[false, false, true]),
            vec![Some(2)]
        );
    }

    #[test]
    fn equal_scores_prefer_later_candidates_and_higher_shirts() {
        assert_eq!(
            SlotAssignment::solve(&[4.0; 8], 2, &[false; 4]),
            vec![Some(2), Some(3)]
        );
        assert_eq!(
            SlotAssignment::solve(&[4.0; 6], 3, &[false, false]),
            vec![None, Some(0), Some(1)]
        );
        assert_eq!(
            SlotAssignment::solve(&[4.0; 6], 2, &[true, false, false]),
            vec![Some(0), Some(2)]
        );
    }

    #[test]
    fn a_nonfinite_total_cannot_supply_the_next_candidate() {
        let scores = [f32::INFINITY, 5.0, 7.0, f32::NAN];
        assert_eq!(
            SlotAssignment::solve(&scores, 2, &[true, true]),
            vec![Some(1), Some(0)]
        );
    }

    #[test]
    fn fewer_candidates_than_slots_fill_the_slots_they_are_best_in() {
        let scores = [1.0, 5.0, 2.0];
        assert_eq!(
            SlotAssignment::solve(&scores, 3, &[false]),
            vec![None, Some(0), None]
        );
        assert_eq!(SlotAssignment::solve(&[], 2, &[]), vec![None, None]);
    }
}
