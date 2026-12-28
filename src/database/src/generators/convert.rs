use std::collections::HashMap;

use crate::loaders::{
    CountryCorridorEntity, CountryDiasporaEntity, CountryTransferProfileEntity,
    NationalCompetitionEntity, QualifyingZoneEntity, ScheduleDateEntity,
};
use core::transfers::{CorridorWeight, CountryTransferProfile, DiasporaShare};
use core::{
    CompetitionScope, InternationalCalendar, InternationalWindow, NationalCompetitionConfig,
    NationalTeamLevel, QualifyingConfig, QualifyingPosition, QualifyingZoneConfig, ScheduleConfig,
    ScheduleDate, TournamentConfig,
};

/// Maps a database [`NationalCompetitionEntity`] onto the runtime
/// [`NationalCompetitionConfig`] the simulator consumes.
pub struct NationalCompetitionConverter;

impl NationalCompetitionConverter {
    pub fn convert(entity: &NationalCompetitionEntity) -> NationalCompetitionConfig {
        NationalCompetitionConfig {
            id: entity.id,
            profile_version: 1,
            name: entity.name.clone(),
            short_name: entity.short_name.clone(),
            scope: Self::scope(&entity.scope),
            continent_id: entity.continent_id,
            team_level: Self::team_level(entity.team_level.as_deref()),
            cycle_years: entity.cycle_years,
            cycle_offset: entity.cycle_offset,
            qualifying: Self::qualifying(entity),
            tournament: Self::tournament(entity),
            schedule: Self::schedule(entity),
        }
    }

    fn scope(scope: &str) -> CompetitionScope {
        match scope {
            "global" => CompetitionScope::Global,
            "continental" => CompetitionScope::Continental,
            _ => CompetitionScope::Continental,
        }
    }

    fn team_level(team_level: Option<&str>) -> NationalTeamLevel {
        // Missing / null / "senior" => Senior (backward-compatible default).
        match team_level {
            Some("u21") => NationalTeamLevel::Under21,
            _ => NationalTeamLevel::Senior,
        }
    }

    fn qualifying(entity: &NationalCompetitionEntity) -> QualifyingConfig {
        QualifyingConfig {
            zones: entity
                .qualifying
                .zones
                .iter()
                .map(Self::qualifying_zone)
                .collect(),
        }
    }

    fn qualifying_zone(zone: &QualifyingZoneEntity) -> QualifyingZoneConfig {
        QualifyingZoneConfig {
            continent_id: zone.continent_id,
            spots: zone.spots,
            max_groups: zone.max_groups,
            teams_per_group_target: zone.teams_per_group_target,
            qualifiers_per_group: zone
                .qualifiers_per_group
                .iter()
                .map(|pos| match pos.as_str() {
                    "winner" => QualifyingPosition::Winner,
                    "runner_up" => QualifyingPosition::RunnerUp,
                    _ => QualifyingPosition::Winner,
                })
                .collect(),
            best_runners_up: zone.best_runners_up,
            best_third_placed: zone.best_third_placed,
        }
    }

    fn tournament(entity: &NationalCompetitionEntity) -> TournamentConfig {
        TournamentConfig {
            total_teams: entity.tournament.total_teams,
            group_count: entity.tournament.group_count,
            teams_per_group: entity.tournament.teams_per_group,
            advance_per_group: entity.tournament.advance_per_group,
            best_third_placed: entity.tournament.best_third_placed,
        }
    }

    fn schedule(entity: &NationalCompetitionEntity) -> ScheduleConfig {
        Self::check_qualifying_windows(entity)
            .unwrap_or_else(|why| panic!("national competition {}: {why}", entity.name));
        ScheduleConfig {
            clear_days: entity.schedule.clear_days.unwrap_or(2),
            qualifying_dates: Self::schedule_dates(&entity.schedule.qualifying_dates),
            tournament_group_dates: Self::schedule_dates(&entity.schedule.tournament_group_dates),
            tournament_knockout_dates: Self::schedule_dates(
                &entity.schedule.tournament_knockout_dates,
            ),
        }
    }

    fn schedule_dates(dates: &[ScheduleDateEntity]) -> Vec<ScheduleDate> {
        dates
            .iter()
            .map(|sd| ScheduleDate {
                month: sd.month,
                day: sd.day,
                year_offset: sd.year_offset,
            })
            .collect()
    }

    /// A qualifying date names its international window by month; the
    /// simulator trusts that the window exists and has a matchday for it.
    pub(crate) fn check_qualifying_windows(
        entity: &NationalCompetitionEntity,
    ) -> Result<(), String> {
        let mut per_window: HashMap<(i32, u32), usize> = HashMap::new();
        for sd in &entity.schedule.qualifying_dates {
            if !InternationalCalendar::names_window(sd.month) {
                return Err(format!(
                    "qualifying month {} has no international window",
                    sd.month
                ));
            }
            let dates = per_window.entry((sd.year_offset, sd.month)).or_default();
            *dates += 1;
            if *dates > InternationalWindow::MATCHDAYS {
                return Err(format!(
                    "more than {} qualifying dates in the month {} window",
                    InternationalWindow::MATCHDAYS,
                    sd.month
                ));
            }
        }
        Ok(())
    }
}

/// Continent id used by the bundled UEFA U21 example competition.
const UEFA_CONTINENT_ID: u32 = 1;

/// Built-in UEFA U21 Championship config.
///
/// The compiled `database.db` predates the `team_level` field, so there
/// is no data-driven U21 competition to load yet. This helper supplies a
/// single example so U21 squads, schedules, and stats have something to
/// exercise in-sim. Two-year cycle starting on the next even year;
/// qualifying matchdays land inside the September/October/November/March
/// international windows, finals in the June window.
pub struct UefaU21Championship;

impl UefaU21Championship {
    pub fn config() -> NationalCompetitionConfig {
        let qualifying = QualifyingConfig {
            zones: vec![QualifyingZoneConfig {
                continent_id: UEFA_CONTINENT_ID,
                spots: 16,
                max_groups: 8,
                teams_per_group_target: 5,
                qualifiers_per_group: vec![
                    QualifyingPosition::Winner,
                    QualifyingPosition::RunnerUp,
                ],
                best_runners_up: 0,
                best_third_placed: 0,
            }],
        };

        let tournament = TournamentConfig {
            total_teams: 16,
            group_count: 4,
            teams_per_group: 4,
            advance_per_group: 2,
            best_third_placed: 0,
        };

        let qd = |month: u32, day: u32, year_offset: i32| ScheduleDate {
            month,
            day,
            year_offset,
        };

        let schedule = ScheduleConfig {
            clear_days: 2,
            // Each pair names its month's window and takes its Thursday and
            // Sunday.
            qualifying_dates: vec![
                qd(9, 6, 0),
                qd(9, 9, 0),
                qd(10, 11, 0),
                qd(10, 14, 0),
                qd(11, 15, 0),
                qd(11, 18, 0),
                qd(3, 22, 1),
                qd(3, 25, 1),
            ],
            // Finals in June of the tournament year (qualifying_start + 2).
            tournament_group_dates: vec![qd(6, 11, 2), qd(6, 14, 2), qd(6, 17, 2)],
            tournament_knockout_dates: vec![
                qd(6, 24, 2),
                qd(6, 28, 2),
                qd(7, 2, 2),
                qd(7, 5, 2),
                qd(7, 8, 2),
            ],
        };

        NationalCompetitionConfig {
            id: 9_001,
            profile_version: 1,
            name: "UEFA U21 Championship".to_string(),
            short_name: "U21 EURO".to_string(),
            scope: CompetitionScope::Continental,
            continent_id: Some(UEFA_CONTINENT_ID),
            team_level: NationalTeamLevel::Under21,
            cycle_years: 2,
            cycle_offset: 0,
            qualifying,
            tournament,
            schedule,
        }
    }
}

/// Turns one country's shipped transfer card into the runtime profile.
///
/// Two things happen here and nowhere else: country CODES become country
/// IDS (the data files name each other by code; the simulator works in ids),
/// and each corridor list is normalised by its own maximum so a country's
/// top corridor reads 1.0 whatever scale it was authored on. An entry naming
/// a country this database does not carry is dropped — silently, because the
/// compiler already fails the build on an unknown code and a drop here can
/// only mean a database older than its cards.
pub struct CountryTransferProfileConverter<'a> {
    country_id_by_code: &'a HashMap<String, u32>,
}

impl<'a> CountryTransferProfileConverter<'a> {
    pub fn new(country_id_by_code: &'a HashMap<String, u32>) -> Self {
        Self { country_id_by_code }
    }

    pub fn convert(&self, entity: Option<&CountryTransferProfileEntity>) -> CountryTransferProfile {
        let Some(entity) = entity else {
            return CountryTransferProfile::default();
        };

        CountryTransferProfile {
            import: self.corridors(&entity.import),
            export: self.corridors(&entity.export),
            diaspora: self.diaspora(&entity.diaspora),
            foreign_share: entity.foreign_share.clamp(0.0, 1.0),
            authored: entity.source == "authored",
        }
    }

    fn corridors(&self, rows: &[CountryCorridorEntity]) -> Vec<CorridorWeight> {
        let max = rows.iter().map(|r| r.weight).fold(0.0_f32, f32::max);
        if max <= 0.0 {
            return Vec::new();
        }
        rows.iter()
            .filter_map(|row| {
                let country_id = *self
                    .country_id_by_code
                    .get(&row.country.to_ascii_lowercase())?;
                Some(CorridorWeight {
                    country_id,
                    weight: (row.weight / max).clamp(0.0, 1.0),
                    money: row.is_money(),
                })
            })
            .collect()
    }

    fn diaspora(&self, rows: &[CountryDiasporaEntity]) -> Vec<DiasporaShare> {
        rows.iter()
            .filter_map(|row| {
                let country_id = *self
                    .country_id_by_code
                    .get(&row.country.to_ascii_lowercase())?;
                Some(DiasporaShare {
                    country_id,
                    share: row.share.clamp(0.0, 1.0),
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod transfer_profile_tests {
    use super::*;

    fn codes() -> HashMap<String, u32> {
        [("br", 1u32), ("tr", 2), ("sa", 3)]
            .into_iter()
            .map(|(code, id)| (code.to_string(), id))
            .collect()
    }

    #[test]
    fn weights_normalise_to_the_list_maximum() {
        let entity = CountryTransferProfileEntity {
            code: "tr".into(),
            source: "authored".into(),
            import: vec![
                CountryCorridorEntity {
                    country: "br".into(),
                    weight: 30.0,
                    kind: None,
                },
                CountryCorridorEntity {
                    country: "sa".into(),
                    weight: 6.0,
                    kind: Some("money".into()),
                },
            ],
            export: Vec::new(),
            diaspora: Vec::new(),
            foreign_share: 0.58,
        };
        let profile = CountryTransferProfileConverter::new(&codes()).convert(Some(&entity));
        assert_eq!(profile.import_weight(1), Some(1.0));
        assert_eq!(profile.import_weight(3), Some(0.2));
        assert!(profile.is_money_corridor(3));
        assert!(!profile.is_money_corridor(1));
        assert!(profile.authored);
    }

    #[test]
    fn an_absent_card_yields_the_neutral_profile() {
        let profile = CountryTransferProfileConverter::new(&codes()).convert(None);
        assert!(profile.import.is_empty());
        assert_eq!(profile.foreign_share, 0.0);
    }

    #[test]
    fn entries_naming_an_unknown_country_are_dropped() {
        let entity = CountryTransferProfileEntity {
            code: "tr".into(),
            source: "derived".into(),
            import: vec![
                CountryCorridorEntity {
                    country: "br".into(),
                    weight: 10.0,
                    kind: None,
                },
                CountryCorridorEntity {
                    country: "zz".into(),
                    weight: 8.0,
                    kind: None,
                },
            ],
            export: Vec::new(),
            diaspora: Vec::new(),
            foreign_share: 0.3,
        };
        let profile = CountryTransferProfileConverter::new(&codes()).convert(Some(&entity));
        assert_eq!(profile.import.len(), 1);
    }
}

#[cfg(test)]
mod shipped_national_calendar_tests {
    use super::*;
    use crate::loaders::{NationalCompetitionLoader, ScheduleDateEntity};

    fn world_cup_with(qualifying_dates: Vec<(u32, u32)>) -> NationalCompetitionEntity {
        let mut entity = NationalCompetitionLoader::load()
            .into_iter()
            .find(|c| c.name == "FIFA World Cup")
            .expect("the World Cup ships");
        entity.schedule.qualifying_dates = qualifying_dates
            .into_iter()
            .map(|(month, day)| ScheduleDateEntity {
                month,
                day,
                year_offset: 0,
            })
            .collect();
        entity
    }

    #[test]
    fn every_shipped_qualifying_calendar_names_real_windows() {
        for entity in NationalCompetitionLoader::load() {
            NationalCompetitionConverter::convert(&entity);
        }
    }

    #[test]
    #[should_panic(expected = "qualifying month 6 has no international window")]
    fn a_june_qualifying_date_is_rejected() {
        NationalCompetitionConverter::convert(&world_cup_with(vec![(9, 6), (6, 10)]));
    }

    #[test]
    #[should_panic(expected = "more than 3 qualifying dates in the month 10 window")]
    fn a_window_holds_at_most_three_qualifying_dates() {
        let four_in_october = vec![(10, 5), (10, 8), (10, 11), (10, 14)];
        NationalCompetitionConverter::convert(&world_cup_with(four_in_october));
    }

    #[test]
    fn the_euro_and_the_world_cup_never_open_qualifying_in_the_same_year() {
        let configs: Vec<_> = NationalCompetitionLoader::load()
            .iter()
            .map(NationalCompetitionConverter::convert)
            .collect();
        let world_cup = configs
            .iter()
            .find(|c| c.name == "FIFA World Cup")
            .expect("the World Cup ships");
        let euro = configs
            .iter()
            .find(|c| c.name == "UEFA European Championship")
            .expect("the Euro ships");

        let euro_years: Vec<i32> = (2026..=2040)
            .filter(|y| euro.should_start_cycle(*y))
            .collect();
        assert_eq!(euro_years, vec![2026, 2030, 2034, 2038]);
        for year in 2026..=2040 {
            assert!(
                !(world_cup.should_start_cycle(year) && euro.should_start_cycle(year)),
                "{year}: both campaigns open for Europe"
            );
        }
    }
}
