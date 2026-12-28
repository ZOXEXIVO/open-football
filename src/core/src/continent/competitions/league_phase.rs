//! Factor the pot pairings into full matchdays, then draw clubs into the
//! slots within each pot. Permuting slots preserves opponents per pot,
//! venue balance, recovery time and distinct opponents by construction.
use super::{
    CompetitionStage, CompetitionTier, ContinentalMatch, ContinentalMatchweek, ContinentalProfile,
};
use crate::continent::ContinentalRankings;
use crate::league::Season;
use rand::rngs::SmallRng;
use rand::seq::SliceRandom;
use rand::{RngExt, SeedableRng};
use rustc_hash::FxHashMap;

pub(super) struct LeaguePhase {
    rounds: Vec<Vec<(usize, usize)>>,
    opponents: [Vec<usize>; 36],
}

impl LeaguePhase {
    pub(super) fn draw<P: ContinentalProfile>(
        clubs: &[u32],
        associations: &FxHashMap<u32, u32>,
        rankings: &ContinentalRankings,
        year: u16,
    ) -> Option<(Vec<u32>, Vec<ContinentalMatch>)> {
        if clubs.len() != 36 || clubs.iter().any(|id| !associations.contains_key(id)) {
            return None;
        }
        let mut seeds = clubs.to_vec();
        let rank = |id: &u32| {
            rankings
                .club_rankings
                .iter()
                .find(|r| r.0 == *id)
                .map_or(0.0, |r| r.1)
        };
        let mut rng =
            SmallRng::seed_from_u64((u64::from(year) << 32) | u64::from(P::TIER.league_id()));
        seeds.sort_unstable();
        seeds.shuffle(&mut rng);
        seeds.sort_by(|a, b| rank(b).total_cmp(&rank(a)));
        let conference = P::TIER == CompetitionTier::ConferenceLeague;
        let mut phase = Self {
            rounds: vec![Vec::with_capacity(18); if conference { 6 } else { 8 }],
            opponents: [const { Vec::new() }; 36],
        };
        if conference {
            phase.six_pots();
        } else {
            phase.four_pots();
        }
        let countries: Vec<_> = seeds.iter().map(|club| associations[club]).collect();
        let draw = phase.allocate(&countries, if conference { 6 } else { 9 }, &mut rng)?;
        let season = Season::new(year);
        let weeks = ContinentalMatchweek::LEAGUE_PHASE
            .into_iter()
            .chain(ContinentalMatchweek::JANUARY);
        let mut matches = Vec::new();
        for (week, round) in weeks.zip(phase.rounds) {
            for (index, (home, away)) in round.into_iter().enumerate() {
                matches.push(ContinentalMatch {
                    home_team: seeds[draw[home]],
                    away_team: seeds[draw[away]],
                    date: ContinentalMatchweek::day(&season, week, P::MATCH_WEEKDAYS, index),
                    stage: CompetitionStage::GroupStage,
                    match_id: String::new(),
                    result: None,
                });
            }
        }
        Some((seeds, matches))
    }

    fn pair(&mut self, day: usize, home: usize, away: usize) {
        self.rounds[day].push((home, away));
        self.opponents[home].push(away);
        self.opponents[away].push(home);
    }

    /// The nine clubs in each pot form a cycle. Pair the spare club
    /// on each of the first two nights with the spare from another pot.
    fn four_pots(&mut self) {
        for base in [0, 9, 18, 27] {
            for i in 0..9 {
                self.pair(if i == 8 { 2 } else { i % 2 }, base + i, base + (i + 1) % 9);
            }
        }
        for (day, a, b) in [
            (2, 0, 9),
            (2, 18, 27),
            (4, 0, 18),
            (4, 9, 27),
            (6, 0, 27),
            (6, 9, 18),
        ] {
            for i in 0..9 {
                let first = match (day, i) {
                    (2, 8) => 0,
                    (2, 0) => 1,
                    _ => day,
                };
                self.pair(first, a + i, b + i);
                self.pair(day + 1, b + i, a + (i + 1) % 9);
            }
        }
    }

    /// A one-factorisation of six pots plus the intra-pot night.
    /// Opposite pots alternate venue to balance the intra-pot game.
    fn six_pots(&mut self) {
        let mut pots = [0, 1, 2, 3, 4, 5];
        for p in 0..6 {
            for i in [0, 2, 4] {
                self.pair(0, 6 * p + i, 6 * p + i + 1);
            }
        }
        for day in 1..=5 {
            for pair in 0..3 {
                let a = pots[pair];
                let b = pots[5 - pair];
                let distance = (6 + b - a) % 6;
                for i in 0..6 {
                    let x = 6 * a + i;
                    let y = 6 * b + if distance == 3 { i ^ 1 } else { i };
                    if distance < 3 || (distance == 3 && i % 2 == 1) {
                        self.pair(day, x, y);
                    } else {
                        self.pair(day, y, x);
                    }
                }
            }
            pots[1..].rotate_right(1);
        }
    }

    fn conflicts(&self, order: &[usize], countries: &[u32]) -> usize {
        let country = |index: usize| countries[order[index]];
        let mut count = 0;
        for (i, opponents) in self.opponents.iter().enumerate() {
            for (j, &other) in opponents.iter().enumerate() {
                let theirs = country(other);
                count += usize::from(country(i) == theirs);
                count += usize::from(
                    opponents[..j]
                        .iter()
                        .filter(|&&k| country(k) == theirs)
                        .nth(1)
                        .is_some(),
                );
            }
        }
        count
    }

    /// Bounded seeded restarts. An unsuccessful search holds the draw.
    /// Never relax either association rule to fill the table.
    fn allocate(&self, countries: &[u32], width: usize, rng: &mut SmallRng) -> Option<Vec<usize>> {
        let mut order: Vec<_> = (0..36).collect();
        for _ in 0..32 {
            for pot in order.chunks_mut(width) {
                pot.shuffle(rng);
            }
            let mut cost = self.conflicts(&order, countries);
            for _ in 0..1024 {
                if cost == 0 {
                    return Some(order);
                }
                let a = rng.random_range(0..36);
                let b = a / width * width + rng.random_range(0..width);
                if countries[order[a]] == countries[order[b]] {
                    continue;
                }
                order.swap(a, b);
                let next = self.conflicts(&order, countries);
                if next <= cost {
                    cost = next;
                } else {
                    order.swap(a, b);
                }
            }
        }
        None
    }
}
