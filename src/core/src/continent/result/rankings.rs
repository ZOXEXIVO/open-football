use super::ContinentResult;
use crate::continent::{
    CompetitionStage, CompetitionTier, Continent, ContinentalMatch, ContinentalQualification,
    ContinentalRankings, QualificationSpots,
};
use rustc_hash::FxHashMap;
use std::cmp::Ordering;

impl ContinentalRankings {
    /// Count a club only when it took the field, once across all tiers.
    /// A win earns two, a draw one and qualifying fixtures half as much.
    fn results<'a>(matches: impl Iterator<Item = &'a ContinentalMatch>) -> FxHashMap<u32, f32> {
        let mut points = FxHashMap::default();
        for game in matches {
            let Some((home, away)) = game.result else {
                continue;
            };
            let weight = if game.stage == CompetitionStage::Qualifying {
                0.5
            } else {
                1.0
            };
            let (h, a) = match home.cmp(&away) {
                Ordering::Equal => (1., 1.),
                Ordering::Greater => (2., 0.),
                Ordering::Less => (0., 2.),
            };
            *points.entry(game.home_team).or_default() += h * weight;
            *points.entry(game.away_team).or_default() += a * weight;
        }
        points
    }

    fn coefficient(entrants: impl Iterator<Item = f32>) -> Option<f32> {
        let (points, played) = entrants.fold((0., 0u32), |(sum, n), pts| (sum + pts, n + 1));
        if played == 0 {
            None
        } else {
            Some(points / played as f32)
        }
    }

    /// The latest season breaks a cumulative tie, then the previous one,
    /// through the coefficient window before falling back to the start list.
    fn close(&mut self, year: u16, results: FxHashMap<u32, f32>) {
        self.seasons.entry(year).or_insert(results);
        let seasons = self
            .seasons
            .values()
            .rev()
            .take(self.coefficient_window)
            .collect::<Vec<_>>();
        let mut ranking: Vec<(u32, f32)> = self
            .initial_order
            .iter()
            .map(|&country| {
                let score = seasons.iter().filter_map(|s| s.get(&country)).sum();
                (country, score)
            })
            .collect();
        ranking.sort_by(|(a, pa), (b, pb)| {
            pb.total_cmp(pa).then_with(|| {
                seasons
                    .iter()
                    .map(|s| {
                        let score = |id| s.get(id).copied().unwrap_or_default();
                        score(b).total_cmp(&score(a))
                    })
                    .find(|ord| !ord.is_eq())
                    .unwrap_or(Ordering::Equal)
            })
        });
        self.country_rankings = ranking;
    }

    pub(crate) fn publish_order(&mut self) {
        self.allocation_order = if self.country_rankings.is_empty() {
            self.initial_order.clone()
        } else {
            self.country_rankings.iter().map(|&(id, _)| id).collect()
        };
        self.qualification_spots.clear();
        for (rank, &id) in self.allocation_order.iter().enumerate() {
            let count =
                |tier| ContinentalQualification::band(&tier, rank).map_or(0, |(_, n)| n as u8);
            self.qualification_spots.insert(
                id,
                QualificationSpots {
                    champions_league: count(CompetitionTier::ChampionsLeague),
                    europa_league: count(CompetitionTier::EuropaLeague),
                    conference_league: count(CompetitionTier::ConferenceLeague),
                },
            );
        }
    }
}

impl ContinentResult {
    pub(crate) fn update_continental_rankings(continent: &mut Continent) {
        if continent.continental_rankings.initial_order.is_empty() {
            let seed = ContinentalQualification::starting_order(continent);
            continent.continental_rankings.initial_order = seed;
            continent.continental_rankings.publish_order();
        }
        let cups = &continent.continental_competitions;
        let competitions = [
            (
                cups.champions_league.season_year,
                cups.champions_league.final_result(),
                &cups.champions_league.matches,
            ),
            (
                cups.europa_league.season_year,
                cups.europa_league.final_result(),
                &cups.europa_league.matches,
            ),
            (
                cups.conference_league.season_year,
                cups.conference_league.final_result(),
                &cups.conference_league.matches,
            ),
            (
                cups.copa_libertadores.season_year,
                cups.copa_libertadores.final_result(),
                &cups.copa_libertadores.matches,
            ),
        ];
        let Some(year) = competitions.iter().map(|t| t.0).max().filter(|y| *y != 0) else {
            return;
        };
        let ranking = &mut continent.continental_rankings;
        if ranking.seasons.contains_key(&year)
            || competitions
                .iter()
                .any(|(y, winner, games)| *y == year && !games.is_empty() && winner.is_none())
        {
            return;
        }
        let scores = ContinentalRankings::results(
            competitions
                .iter()
                .filter(|(y, champion, _)| *y == year && champion.is_some())
                .flat_map(|t| t.2.iter()),
        );
        if scores.is_empty() {
            return;
        }
        let mut results = FxHashMap::default();
        for country in &mut continent.countries {
            if let Some(coefficient) = ContinentalRankings::coefficient(
                country
                    .clubs
                    .iter()
                    .filter_map(|club| scores.get(&club.id).copied()),
            ) {
                results.insert(country.id, coefficient);
                country.reputation_review.continental = Some((year, coefficient));
            }
        }
        ranking.club_rankings = scores.into_iter().collect();
        ranking
            .club_rankings
            .sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        ranking.close(year, results);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    #[test]
    fn twelve_points_from_two_clubs_count_as_six_only_in_the_next_allocation() {
        let games: Vec<_> = (0..6)
            .map(|i| ContinentalMatch {
                home_team: if i < 3 { 1 } else { 2 },
                away_team: 90,
                date: NaiveDate::from_ymd_opt(2026, 10, 1 + i).unwrap(),
                stage: CompetitionStage::GroupStage,
                match_id: String::new(),
                result: Some((2, 0)),
            })
            .collect();
        let scores = ContinentalRankings::results(games.iter());
        let points =
            ContinentalRankings::coefficient((1..=22).filter_map(|id| scores.get(&id).copied()));
        assert_eq!(points, Some(6.));
        assert_eq!(
            ContinentalRankings::coefficient((3..=22).filter_map(|id| scores.get(&id).copied())),
            None
        );
        let mut rankings = ContinentalRankings::new();
        rankings.initial_order = vec![1, 2];
        rankings.publish_order();
        rankings.close(2026, [(2, points.unwrap())].into_iter().collect());
        rankings.close(2026, [(1, 12.)].into_iter().collect());
        assert_eq!(rankings.allocation_order, [1, 2]);
        rankings.publish_order();
        assert_eq!(rankings.allocation_order, [2, 1]);
        rankings.close(2027, [(1, 6.)].into_iter().collect());
        rankings.publish_order();
        assert_eq!(rankings.allocation_order, [1, 2]);
    }
}
