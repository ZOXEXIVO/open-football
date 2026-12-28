use crate::Country;
use crate::continent::{CompetitionTier, Continent};
use crate::league::{League, LeagueTableRow, TableLine};

/// A run of final-table places that feeds one continental competition:
/// positions `skip + 1 ..= skip + take`.
#[derive(Debug, Clone, PartialEq)]
pub struct QualificationBand {
    pub tier: CompetitionTier,
    pub skip: usize,
    pub take: usize,
}

impl QualificationBand {
    pub fn contains(&self, index: usize) -> bool {
        index >= self.skip && index < self.skip + self.take
    }
}

/// Which domestic table places a country's top flight sends into the
/// continent's club competitions. The draw and the standings pages both
/// read it, so a legend can never promise a place the draw won't honour.
pub struct ContinentalQualification;

const UEFA_TIERS: [CompetitionTier; 3] = [
    CompetitionTier::ChampionsLeague,
    CompetitionTier::EuropaLeague,
    CompetitionTier::ConferenceLeague,
];
const CONMEBOL_TIERS: [CompetitionTier; 1] = [CompetitionTier::CopaLibertadores];

impl ContinentalQualification {
    pub fn tiers(continent: &Continent) -> &'static [CompetitionTier] {
        if continent.is_europe() {
            &UEFA_TIERS
        } else if continent.is_south_america() {
            &CONMEBOL_TIERS
        } else {
            &[]
        }
    }

    /// Explicit simulation seed for an association with no completed seasons.
    /// Unlisted associations follow in country-code order.
    pub fn starting_order(continent: &Continent) -> Vec<u32> {
        let seed: &[&str] = if continent.is_south_america() {
            &["br", "ar", "co", "cl", "uy", "ec", "py", "pe", "bo", "ve"]
        } else {
            &[
                "gb", "es", "it", "de", "fr", "nl", "pt", "be", "cz", "tr", "no", "gr", "at", "sc",
                "ch", "dk", "pl", "il", "hr", "rs",
            ]
        };
        let mut countries: Vec<_> = continent
            .countries
            .iter()
            .filter(|c| Self::qualifying_league(c).is_some())
            .collect();
        countries.sort_by_key(|c| {
            (
                seed.iter().position(|&s| s == c.code).unwrap_or(seed.len()),
                &c.code,
                c.id,
            )
        });
        countries.into_iter().map(|c| c.id).collect()
    }

    pub fn ranked_countries(continent: &Continent) -> Vec<&Country> {
        let ranking = &continent.continental_rankings;
        let order = if !ranking.allocation_order.is_empty() {
            ranking.allocation_order.clone()
        } else if !ranking.country_rankings.is_empty() {
            ranking.country_rankings.iter().map(|&(id, _)| id).collect()
        } else if !ranking.initial_order.is_empty() {
            ranking.initial_order.clone()
        } else {
            Self::starting_order(continent)
        };
        order
            .iter()
            .filter_map(|&id| continent.countries.iter().find(|c| c.id == id))
            .collect()
    }

    pub fn qualifying_league(country: &Country) -> Option<&League> {
        Self::top_flights(country).min_by_key(|l| l.id)
    }

    pub fn top_flights(country: &Country) -> impl Iterator<Item = &League> {
        country.leagues.leagues.iter().filter(|l| {
            l.settings.tier == 1
                && !l.friendly
                && !l.is_cup
                && l.settings
                    .league_group
                    .as_ref()
                    .is_none_or(|g| g.level == 0)
        })
    }

    /// Annual tables are already combined across the two split stages at
    /// domestic closure. Merge parallel zones only after all have certified.
    pub fn frozen_rows(country: &Country, source_year: u16) -> Option<Vec<LeagueTableRow>> {
        let mut rows = Vec::new();
        let mut champion = None;
        let primary = Self::qualifying_league(country)?;
        for league in Self::top_flights(country) {
            let table = if let Some(result) = &league.last_settlement {
                if result.opening_year != source_year {
                    return None;
                }
                if !league.settings.split_season && league.playoff_crowned(&country.playoffs) {
                    champion = result.champion;
                }
                &result.table
            } else {
                league.final_table.as_ref()?
            };
            if table.is_empty() || table.iter().all(|r| r.played == 0) {
                return None;
            }
            rows.extend_from_slice(table);
        }
        if Self::top_flights(country).count() > 1 {
            rows.sort_by(|a, b| primary.table.tie_break.compare(a, b));
        }
        if let Some(index) = rows.iter().position(|r| Some(r.team_id) == champion) {
            rows[..=index].rotate_right(1);
        }
        Some(rows)
    }

    /// `(skip, take)` for a country at `rank` in the coefficient ranking.
    pub fn band(tier: &CompetitionTier, rank: usize) -> Option<(usize, usize)> {
        match tier {
            CompetitionTier::ChampionsLeague => Some(match rank {
                0..4 => (0, 4),
                4..6 => (0, 2),
                _ => (0, 1),
            }),
            CompetitionTier::EuropaLeague => match rank {
                0..4 => Some((4, 3)),
                4..8 => Some((2, 2)),
                8..20 => Some((1, 1)),
                _ => None,
            },
            CompetitionTier::ConferenceLeague => Some(match rank {
                0..4 => (7, 1),
                4..8 => (4, 2),
                8..20 => (2, 1),
                _ => (1, 1),
            }),
            CompetitionTier::CopaLibertadores => Some(match rank {
                0..2 => (0, 5),
                2..4 => (0, 4),
                4..8 => (0, 3),
                _ => (0, 1),
            }),
        }
    }

    /// Group-stage size the allocation is trimmed to, when the competition has one.
    pub fn field_cap(tier: &CompetitionTier) -> Option<usize> {
        match tier {
            CompetitionTier::CopaLibertadores => Some(32),
            _ => None,
        }
    }

    /// The lines the continent's competitions draw across each country's
    /// qualifying top flight, by league id: the last place of every band.
    pub fn table_lines(continent: &Continent) -> Vec<(u32, Vec<TableLine>)> {
        Self::ranked_countries(continent)
            .iter()
            .enumerate()
            .flat_map(|(rank, country)| {
                let lines: Vec<_> = Self::tiers(continent)
                    .iter()
                    .filter_map(|tier| {
                        Self::band(tier, rank)
                            .map(|(skip, take)| TableLine::below(skip + take, tier.table_weight()))
                    })
                    .collect();
                Self::top_flights(country).map(move |league| (league.id, lines.clone()))
            })
            .collect()
    }

    /// Every band the given league's table carries. Empty unless the
    /// league is its country's qualifying top flight on a continent that
    /// runs club competitions.
    pub fn bands_for_league(continent: &Continent, league: &League) -> Vec<QualificationBand> {
        let ranked = Self::ranked_countries(continent);
        let Some((rank, country)) = ranked
            .iter()
            .enumerate()
            .find(|(_, c)| c.id == league.country_id)
        else {
            return Vec::new();
        };
        if !Self::top_flights(country).any(|l| l.id == league.id) {
            return Vec::new();
        }

        Self::tiers(continent)
            .iter()
            .filter_map(|tier| {
                Self::band(tier, rank).map(|(skip, take)| QualificationBand {
                    tier: tier.clone(),
                    skip,
                    take,
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copa_spots_follow_canonical_5_5_4_4_3x4_then_1() {
        let expected: Vec<usize> = vec![5, 5, 4, 4, 3, 3, 3, 3, 1, 1, 1];
        let actual: Vec<usize> = (0..expected.len())
            .map(|rank| {
                ContinentalQualification::band(&CompetitionTier::CopaLibertadores, rank)
                    .unwrap()
                    .1
            })
            .collect();
        assert_eq!(actual, expected);
    }

    #[test]
    fn copa_spot_allocation_fills_the_group_stage_with_ten_nations() {
        let total: usize = (0..10)
            .map(|rank| {
                ContinentalQualification::band(&CompetitionTier::CopaLibertadores, rank)
                    .unwrap()
                    .1
            })
            .sum();
        assert_eq!(
            Some(total),
            ContinentalQualification::field_cap(&CompetitionTier::CopaLibertadores)
        );
    }

    #[test]
    fn europa_league_skips_countries_below_twentieth() {
        assert!(ContinentalQualification::band(&CompetitionTier::EuropaLeague, 20).is_none());
        assert_eq!(
            ContinentalQualification::band(&CompetitionTier::ConferenceLeague, 20),
            Some((1, 1))
        );
    }
}
