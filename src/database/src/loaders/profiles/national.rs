use super::RuleLoader;
use crate::generators::convert::{NationalCompetitionConverter, UefaU21Championship};
use crate::loaders::{NationalCompetitionEntity, NationalCompetitionLoader};
use core::competitions::rules::{FootballRules, NationalRules, PlayoffRoute, ProfileSource};
use core::{NationalCompetitionConfig, QualifyingPosition, ScheduleDate, TournamentConfig};
use std::collections::BTreeMap;

impl RuleLoader<'_> {
    pub(super) fn national(&self, rules: &mut FootballRules) -> Result<(), String> {
        for entry in &self.db.national_competitions {
            if self
                .db
                .football_rules
                .national
                .iter()
                .any(|row| row.competition.id == entry.id)
            {
                continue;
            }
            let mut entry = entry.clone();
            NationalCompetitionLoader::normalise_cycle(&mut entry);
            let config = Self::config(&entry, 1, 1)?;
            let mut profile = Self::national_default(config, ProfileSource::LegacyDefault);
            if entry.id == 1 && entry.name == "FIFA World Cup" && entry.tournament.total_teams == 32
            {
                self.world_cup(&mut profile, rules);
            } else if entry.id == 3 && entry.name == "Copa America" {
                // Both are CONCACAF members. Preserve the shipped entrants
                // as invited sides only in the South American competition.
                profile.guests = ["gy", "gf"]
                    .into_iter()
                    .filter_map(|code| self.country_ids.get(code).copied())
                    .collect();
                for zone in &mut profile.config.qualifying.zones {
                    zone.teams_per_group_target = 3;
                }
            } else if entry.id == 4 && entry.name == "Africa Cup of Nations" {
                // Twelve group winners and runners-up already occupy 24 places.
                for zone in &mut profile.config.qualifying.zones {
                    zone.teams_per_group_target = 4;
                    zone.best_third_placed = 0;
                }
            }
            rules.national_profiles.push(profile);
        }

        for row in &self.db.football_rules.national {
            let config = Self::config(&row.competition, row.from_year, row.version)?;
            rules.national_profiles.push(NationalRules {
                config,
                from_year: row.from_year,
                source: ProfileSource::Database,
                hosts_by_year: row.hosts.clone(),
                guests: row.guests.clone(),
                intercontinental: row.intercontinental.clone(),
                playoff_places: row.playoff_places,
            });
        }
        if rules.affiliations.values().filter(|&&id| id == 1).count() >= 16
            && !rules
                .national_profiles
                .iter()
                .any(|p| p.config.continent_id == Some(1) && p.config.team_level.is_under21())
        {
            rules.national_profiles.push(Self::national_default(
                UefaU21Championship::config(),
                ProfileSource::Generated,
            ));
        }
        rules
            .national_profiles
            .sort_by_key(|r| (r.config.id, r.from_year));
        Ok(())
    }

    fn config(
        entry: &NationalCompetitionEntity,
        year: u16,
        version: u16,
    ) -> Result<NationalCompetitionConfig, String> {
        let context = format!("{} ({}) edition {year} v{version}", entry.name, entry.id);
        if !matches!(entry.scope.as_str(), "global" | "continental")
            || (entry.scope == "continental") != entry.continent_id.is_some()
            || !matches!(entry.team_level.as_deref(), None | Some("u21" | "senior"))
        {
            return Err(format!(
                "{context}: invalid eligibility scope, association or team level"
            ));
        }
        for zone in &entry.qualifying.zones {
            for position in &zone.qualifiers_per_group {
                if !matches!(position.as_str(), "winner" | "runner_up") {
                    return Err(format!("{context}: unknown qualifying route {position}"));
                }
            }
        }
        NationalCompetitionConverter::check_qualifying_windows(entry)
            .map_err(|why| format!("{context}: {why}"))?;
        let mut config = NationalCompetitionConverter::convert(entry);
        config.profile_version = version;
        Ok(config)
    }

    fn national_default(config: NationalCompetitionConfig, source: ProfileSource) -> NationalRules {
        NationalRules {
            config,
            source,
            from_year: 1,
            hosts_by_year: BTreeMap::new(),
            guests: Vec::new(),
            intercontinental: Vec::new(),
            playoff_places: 0,
        }
    }

    fn world_cup(&self, legacy: &mut NationalRules, rules: &mut FootballRules) {
        let calendar = &mut legacy.config.schedule.qualifying_dates;
        // The original eight-date template leaves the playoff routes
        // outside the two qualifying years. Use all three window slots.
        if calendar.len() == 8 {
            for (month, day, year_offset) in [(9, 11, 0), (10, 16, 0), (11, 20, 0), (3, 27, 1)] {
                calendar.push(ScheduleDate {
                    month,
                    day,
                    year_offset,
                });
            }
            calendar.sort_by_key(|d| (d.year_offset, d.month, d.day));
        }
        for zone in &mut legacy.config.qualifying.zones {
            if zone.continent_id == 3 {
                zone.max_groups = 4;
                zone.teams_per_group_target = 2;
            } else if zone.continent_id == 4 {
                zone.max_groups = 6;
            }
        }
        legacy.playoff_places = 2;
        legacy.intercontinental = Self::routes([0, 0, 1, 1, 1, 1]);
        if let Some(&id) = self.country_ids.get("qa") {
            legacy.hosts_by_year.insert(2022, vec![id]);
        }
        let mut modern = legacy.clone();
        let config = &mut modern.config;
        modern.from_year = 2026;
        modern.hosts_by_year.clear();
        modern.hosts_by_year.insert(
            2026,
            ["ca", "mx", "us"]
                .into_iter()
                .filter_map(|code| self.country_ids.get(code).copied())
                .collect(),
        );
        modern.intercontinental = Self::routes([1, 0, 2, 1, 1, 1]);
        config.profile_version = 2;
        config.tournament = TournamentConfig {
            total_teams: 48,
            group_count: 12,
            teams_per_group: 4,
            advance_per_group: 2,
            best_third_placed: 8,
        };
        for zone in &mut config.qualifying.zones {
            let (places, groups) = match zone.continent_id {
                0 => (9, 9),
                1 => (16, 12),
                2 => (6, 6),
                3 => (6, 3),
                4 => (8, 8),
                5 => (1, 2),
                _ => continue,
            };
            zone.spots = places;
            zone.max_groups = groups;
            zone.teams_per_group_target = if zone.continent_id == 3 { 3 } else { 4 };
            zone.qualifiers_per_group = vec![QualifyingPosition::Winner];
            if zone.continent_id == 3 {
                zone.qualifiers_per_group.push(QualifyingPosition::RunnerUp);
            }
            zone.best_runners_up = if zone.continent_id == 1 { 4 } else { 0 };
        }
        let date = |(month, day)| ScheduleDate {
            month,
            day,
            year_offset: 2,
        };
        config.schedule.tournament_group_dates = [(6, 11), (6, 17), (6, 23)].map(date).into();
        config.schedule.tournament_knockout_dates =
            [(6, 28), (7, 4), (7, 9), (7, 14), (7, 19)].map(date).into();
        rules.national_profiles.push(modern);
    }

    fn routes(counts: [u32; 6]) -> Vec<PlayoffRoute> {
        counts
            .into_iter()
            .enumerate()
            .filter(|&(_, count)| count > 0)
            .map(|(i, entrants)| PlayoffRoute {
                confederation: i as u32,
                entrants,
            })
            .collect()
    }
}
