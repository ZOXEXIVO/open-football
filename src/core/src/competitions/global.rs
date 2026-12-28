use chrono::NaiveDate;
use std::collections::BTreeMap;

use crate::continent::Continent;
use crate::continent::national::finals::FinalsCalendar;
use crate::continent::national::{
    CompetitionPhase, NationalCompetitionConfig, NationalCompetitionPhase, NationalTeamCompetition,
};
use crate::{EditionId, NationalTeamLevel};

/// Manages global-scope competitions (e.g. World Cup) at the SimulatorData level.
/// Qualifying runs per-continent; the tournament is assembled here from all zones.
#[derive(Debug, Clone)]
pub struct GlobalCompetitions {
    pub configs: Vec<NationalCompetitionConfig>,
    pub tournaments: Vec<NationalTeamCompetition>,
    pub feeder_playoffs: Vec<NationalTeamCompetition>,
    pub blocked: BTreeMap<EditionId, String>,
}

impl GlobalCompetitions {
    pub fn new(configs: Vec<NationalCompetitionConfig>) -> Self {
        GlobalCompetitions {
            configs,
            tournaments: Vec::new(),
            feeder_playoffs: Vec::new(),
            blocked: BTreeMap::new(),
        }
    }

    pub fn competition(&self, fixture: &GlobalCompetitionFixture) -> &NationalTeamCompetition {
        if fixture.phase == NationalCompetitionPhase::QualifyingPlayoff {
            &self.feeder_playoffs[fixture.tournament_idx]
        } else {
            &self.tournaments[fixture.tournament_idx]
        }
    }

    /// Get all tournament fixtures for today
    pub fn get_todays_matches(&self, date: NaiveDate) -> Vec<GlobalCompetitionFixture> {
        let mut matches = Vec::new();

        for (tournament_idx, feeder) in self.feeder_playoffs.iter().enumerate() {
            for (group_idx, fixture_idx, game) in feeder.playoff_games(date) {
                matches.push(GlobalCompetitionFixture {
                    home_country_id: game.home_country_id,
                    away_country_id: game.away_country_id,
                    level: feeder.config.team_level,
                    home_entitled: false,
                    tournament_idx,
                    phase: NationalCompetitionPhase::QualifyingPlayoff,
                    group_idx,
                    fixture_idx,
                });
            }
        }

        for (tournament_idx, tournament) in self.tournaments.iter().enumerate() {
            match tournament.phase {
                CompetitionPhase::GroupStage => {
                    for (group_idx, fix_idx) in
                        tournament.get_todays_tournament_group_fixtures(date)
                    {
                        if let Some(group) = tournament.tournament_groups.get(group_idx as usize)
                            && let Some(fixture) = group.fixtures.get(fix_idx)
                        {
                            matches.push(GlobalCompetitionFixture {
                                home_country_id: fixture.home_country_id,
                                away_country_id: fixture.away_country_id,
                                tournament_idx,
                                phase: NationalCompetitionPhase::GroupStage,
                                home_entitled: tournament.hosts.contains(&fixture.home_country_id),
                                level: tournament.config.team_level,
                                group_idx: group_idx as usize,
                                fixture_idx: fix_idx,
                            });
                        }
                    }
                }
                CompetitionPhase::Knockout => {
                    for (bracket_idx, fix_idx) in tournament.get_todays_knockout_fixtures(date) {
                        if let Some(bracket) = tournament.knockout.get(bracket_idx)
                            && let Some(fixture) = bracket.fixtures.get(fix_idx)
                        {
                            matches.push(GlobalCompetitionFixture {
                                home_country_id: fixture.home_country_id,
                                away_country_id: fixture.away_country_id,
                                tournament_idx,
                                phase: NationalCompetitionPhase::Knockout,
                                home_entitled: tournament.hosts.contains(&fixture.home_country_id),
                                level: tournament.config.team_level,
                                group_idx: bracket_idx,
                                fixture_idx: fix_idx,
                            });
                        }
                    }
                }
                _ => {}
            }
        }

        matches
    }

    /// Record a match result for a global tournament fixture
    pub fn record_result(
        &mut self,
        fixture: &GlobalCompetitionFixture,
        home_score: u8,
        away_score: u8,
        penalty_winner: Option<u32>,
    ) {
        if fixture.phase == NationalCompetitionPhase::QualifyingPlayoff {
            if let Some(feeder) = self.feeder_playoffs.get_mut(fixture.tournament_idx) {
                feeder.record_playoff(
                    fixture.group_idx,
                    fixture.fixture_idx,
                    home_score,
                    away_score,
                    penalty_winner,
                );
            }
        } else if let Some(tournament) = self.tournaments.get_mut(fixture.tournament_idx) {
            match fixture.phase {
                NationalCompetitionPhase::GroupStage => {
                    tournament.record_tournament_group_result(
                        fixture.group_idx,
                        fixture.fixture_idx,
                        home_score,
                        away_score,
                    );
                }
                NationalCompetitionPhase::Knockout => {
                    tournament.record_knockout_result(
                        fixture.group_idx,
                        fixture.fixture_idx,
                        home_score,
                        away_score,
                        penalty_winner,
                    );
                }
                _ => {}
            }
        }
    }

    /// Check phase transitions for all active tournaments
    pub fn check_phase_transitions(&mut self, continents: &[Continent]) {
        for playoff in &mut self.feeder_playoffs {
            playoff.advance_qualifying_playoffs();
        }
        for index in 0..self.tournaments.len() {
            let tournament = &self.tournaments[index];
            if tournament.ready_for_draw() {
                let booked = FinalsCalendar::bookings(
                    tournament.config.team_level,
                    continents,
                    &self.tournaments,
                );
                self.tournaments[index].advance_finals(&booked);
            }
        }
    }
}

/// A fixture from a global competition tournament phase
#[derive(Debug, Clone)]
pub struct GlobalCompetitionFixture {
    pub level: NationalTeamLevel,
    pub home_entitled: bool,
    pub home_country_id: u32,
    pub away_country_id: u32,
    pub tournament_idx: usize,
    pub phase: NationalCompetitionPhase,
    pub group_idx: usize,
    pub fixture_idx: usize,
}
