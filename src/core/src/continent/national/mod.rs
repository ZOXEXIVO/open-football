mod bracket;
pub mod competition;
pub mod config;
pub(crate) mod finals;
pub mod qualification;
pub mod schedule;
pub mod world;

#[cfg(test)]
mod finals_tests;

pub use competition::*;
pub use config::*;

use crate::competitions::rules::FootballRules;
use crate::r#match::{MatchTie, Score};
use crate::{EditionId, NationalTeamLevel};
use chrono::{Datelike, NaiveDate};
use schedule::NationalBookings;

/// Phase of a national competition fixture
#[derive(Debug, Clone, PartialEq)]
pub enum NationalCompetitionPhase {
    Qualifying,
    QualifyingPlayoff,
    GroupStage,
    Knockout,
}

impl NationalCompetitionPhase {
    /// Keep a missing decision separate from a fixture needing no kicks.
    pub(crate) fn penalty_winner(
        &self,
        score: &Score,
        home: u32,
        away: u32,
    ) -> Result<Option<u32>, ()> {
        if !self.is_knockout() || !score.is_tied() {
            return Ok(None);
        }
        let winner = MatchTie::Single { extra_time: true }
            .winner(score)
            .ok_or(())?;
        Ok(Some(if winner == score.home_team.team_id {
            home
        } else {
            away
        }))
    }

    pub fn is_knockout(&self) -> bool {
        matches!(self, Self::Knockout | Self::QualifyingPlayoff)
    }
}

/// Manages all national team competitions at the continent level
#[derive(Debug, Clone)]
pub struct NationalTeamCompetitions {
    pub competition_configs: Vec<NationalCompetitionConfig>,
    pub competitions: Vec<NationalTeamCompetition>,
}

impl NationalTeamCompetitions {
    pub fn new(configs: Vec<NationalCompetitionConfig>) -> Self {
        NationalTeamCompetitions {
            competition_configs: configs,
            competitions: Vec::new(),
        }
    }

    /// Months until the next major tournament these countries are
    /// heading toward. `u8::MAX` when there is none in view.
    ///
    /// The tournament calendar is the only clock in football that puts a
    /// hard date on a player's *club* situation: a fringe international
    /// who is not playing in the January before a World Cup will move,
    /// and will drop a level to do it. `MindSituation::tournament_pressure`
    /// is what reads this, and it is why every January of a tournament
    /// year looks different from every other January.
    ///
    /// Derived from the cycle arithmetic rather than from a fixture,
    /// because the fixtures for a tournament two years out do not exist
    /// yet and the players thinking about it do. Assumes a June
    /// tournament, which every competition in the catalogue is.
    pub fn months_to_next_tournament(&self, date: NaiveDate) -> u8 {
        const TOURNAMENT_MONTH: u32 = 6;

        let mut soonest = u32::MAX;
        for config in &self.competition_configs {
            let cycle = config.cycle_years.max(1) as i32;
            // The window has to reach *backwards* as well as forwards.
            // A tournament two years out had its qualifying draw two
            // years ago, so a forward-only walk skips the whole current
            // cycle and reports the one after it — three years late,
            // every time, which is exactly the case this is for.
            for offset in -cycle..=cycle {
                let year = date.year() + offset;
                if !config.should_start_cycle(year) {
                    continue;
                }
                let tournament_year = config.tournament_year_for(year) as i32;
                let months = (tournament_year - date.year()) * 12 + TOURNAMENT_MONTH as i32
                    - date.month() as i32;
                if months >= 0 {
                    soonest = soonest.min(months as u32);
                }
            }
        }

        if soonest == u32::MAX {
            u8::MAX
        } else {
            soonest.min(u8::MAX as u32 - 1) as u8
        }
    }

    /// Check and start new competition cycles if needed.
    /// Called with the current simulation date and country IDs sorted by reputation.
    pub fn check_new_cycles(
        &mut self,
        date: NaiveDate,
        country_ids_by_reputation: &[u32],
        continent_id: u32,
        rules: &FootballRules,
    ) {
        let year = date.year();
        let month = date.month();
        let day = date.day();

        // Only initiate draws in September (start of qualifying)
        if month != 9 || day != 1 {
            return;
        }

        for config_idx in 0..self.competition_configs.len() {
            let config = &self.competition_configs[config_idx];

            if !config.should_start_cycle(year) {
                continue;
            }

            // Find the qualifying zone for this continent
            let zone = match config.qualifying_zone_for(continent_id) {
                Some(z) => z.clone(),
                None => continue,
            };

            let tournament_year = config.tournament_year_for(year);
            let edition = config.edition_id(tournament_year);
            let already_active = self.competitions.iter().any(|c| c.edition_id() == edition);

            if already_active {
                continue;
            }

            let config_clone = config.clone();
            let booked = self.bookings(config_clone.team_level);
            let mut comp = NationalTeamCompetition::new(config_clone, tournament_year);
            let mut field = country_ids_by_reputation.to_vec();
            if let Some(profile) = rules.national(config.id, tournament_year) {
                comp.hosts = profile
                    .hosts(tournament_year)
                    .iter()
                    .copied()
                    .filter(|&id| rules.confederation(id) == Some(continent_id))
                    .collect();
                comp.qualification
                    .configure(profile, tournament_year, continent_id);
                field.extend_from_slice(&profile.guests);
                field.retain(|id| !comp.hosts.contains(id));
            }
            comp.draw_qualifying_groups(&field, year, &zone, &booked);
            self.competitions.push(comp);
        }
    }

    /// Every date a side at `level` is already committed to across the
    /// campaigns still running — a newly drawn campaign never books a side
    /// twice on one date.
    fn bookings(&self, level: NationalTeamLevel) -> NationalBookings {
        let mut booked = NationalBookings::default();
        for comp in self
            .competitions
            .iter()
            .filter(|c| c.config.team_level == level && c.phase != CompetitionPhase::Completed)
        {
            for (country_id, date) in comp.unplayed_dates() {
                booked.entry(country_id).or_default().insert(date);
            }
            for id in comp
                .qualifying_groups
                .iter()
                .flat_map(|group| &group.team_country_ids)
            {
                booked.entry(*id).or_default().extend(
                    comp.qualification
                        .dates
                        .iter()
                        .chain(&comp.qualification.cross_zone_dates)
                        .copied(),
                );
            }
        }
        booked
    }

    /// Get all match pairings scheduled for today across all competitions
    pub fn get_todays_matches(&self, date: NaiveDate) -> Vec<NationalCompetitionFixture> {
        let mut matches = Vec::new();

        for (comp_idx, comp) in self.competitions.iter().enumerate() {
            match comp.phase {
                CompetitionPhase::Qualifying => {
                    for (group_idx, fix_idx) in comp.get_todays_qualifying_fixtures(date) {
                        if let Some(group) = comp.qualifying_groups.get(group_idx as usize)
                            && let Some(fixture) = group.fixtures.get(fix_idx)
                        {
                            matches.push(NationalCompetitionFixture {
                                home_country_id: fixture.home_country_id,
                                away_country_id: fixture.away_country_id,
                                competition_idx: comp_idx,
                                phase: NationalCompetitionPhase::Qualifying,
                                home_entitled: true,
                                group_idx: group_idx as usize,
                                fixture_idx: fix_idx,
                                level: comp.config.team_level,
                            });
                        }
                    }
                }
                CompetitionPhase::QualifyingPlayoff => {
                    for (group_idx, fixture_idx, fixture) in comp.playoff_games(date) {
                        matches.push(NationalCompetitionFixture {
                            home_country_id: fixture.home_country_id,
                            away_country_id: fixture.away_country_id,
                            competition_idx: comp_idx,
                            phase: NationalCompetitionPhase::QualifyingPlayoff,
                            home_entitled: false,
                            group_idx,
                            fixture_idx,
                            level: comp.config.team_level,
                        });
                    }
                }
                CompetitionPhase::GroupStage => {
                    for (group_idx, fix_idx) in comp.get_todays_tournament_group_fixtures(date) {
                        if let Some(group) = comp.tournament_groups.get(group_idx as usize)
                            && let Some(fixture) = group.fixtures.get(fix_idx)
                        {
                            matches.push(NationalCompetitionFixture {
                                home_country_id: fixture.home_country_id,
                                away_country_id: fixture.away_country_id,
                                competition_idx: comp_idx,
                                phase: NationalCompetitionPhase::GroupStage,
                                home_entitled: comp.hosts.contains(&fixture.home_country_id),
                                group_idx: group_idx as usize,
                                fixture_idx: fix_idx,
                                level: comp.config.team_level,
                            });
                        }
                    }
                }
                CompetitionPhase::Knockout => {
                    for (bracket_idx, fix_idx) in comp.get_todays_knockout_fixtures(date) {
                        if let Some(bracket) = comp.knockout.get(bracket_idx)
                            && let Some(fixture) = bracket.fixtures.get(fix_idx)
                        {
                            matches.push(NationalCompetitionFixture {
                                home_country_id: fixture.home_country_id,
                                away_country_id: fixture.away_country_id,
                                competition_idx: comp_idx,
                                phase: NationalCompetitionPhase::Knockout,
                                home_entitled: comp.hosts.contains(&fixture.home_country_id),
                                group_idx: bracket_idx,
                                fixture_idx: fix_idx,
                                level: comp.config.team_level,
                            });
                        }
                    }
                }
                _ => {}
            }
        }

        matches
    }

    /// Record a match result for the appropriate competition
    pub fn record_result(
        &mut self,
        fixture: &NationalCompetitionFixture,
        home_score: u8,
        away_score: u8,
        penalty_winner: Option<u32>,
    ) {
        if let Some(comp) = self.competitions.get_mut(fixture.competition_idx) {
            match fixture.phase {
                NationalCompetitionPhase::Qualifying => {
                    comp.record_qualifying_result(
                        fixture.group_idx,
                        fixture.fixture_idx,
                        home_score,
                        away_score,
                    );
                }
                NationalCompetitionPhase::QualifyingPlayoff => {
                    comp.record_playoff(
                        fixture.group_idx,
                        fixture.fixture_idx,
                        home_score,
                        away_score,
                        penalty_winner,
                    );
                }
                NationalCompetitionPhase::GroupStage => {
                    comp.record_tournament_group_result(
                        fixture.group_idx,
                        fixture.fixture_idx,
                        home_score,
                        away_score,
                    );
                }
                NationalCompetitionPhase::Knockout => {
                    comp.record_knockout_result(
                        fixture.group_idx,
                        fixture.fixture_idx,
                        home_score,
                        away_score,
                        penalty_winner,
                    );
                }
            }
        }
    }

    /// Continental finals are drawn by the world pass, after checking bookings
    /// at this level across all active competitions.
    pub fn check_qualifying(&mut self, continent_id: u32) {
        for comp in &mut self.competitions {
            if matches!(
                comp.phase,
                CompetitionPhase::Qualifying | CompetitionPhase::QualifyingPlayoff
            ) && let Some(zone) = comp.config.qualifying_zone_for(continent_id).cloned()
            {
                comp.check_qualifying_complete(&zone);
            }
        }
    }

    /// Only a completed feeder for this destination can supply places.
    pub fn get_qualified_teams_for(&self, edition: EditionId) -> Vec<u32> {
        self.competitions
            .iter()
            .filter(|c| c.edition_id() == edition && c.phase == CompetitionPhase::Completed)
            .flat_map(|c| c.qualified_teams.iter().copied())
            .collect()
    }
}

/// A fixture from a national team competition, with enough info to record the result back
#[derive(Debug, Clone)]
pub struct NationalCompetitionFixture {
    pub home_entitled: bool,
    pub home_country_id: u32,
    pub away_country_id: u32,
    pub competition_idx: usize,
    pub phase: NationalCompetitionPhase,
    pub group_idx: usize,
    pub fixture_idx: usize,
    /// National-team level this fixture is contested at — stamped from
    /// the owning competition's `config.team_level`. Drives squad
    /// building, stats, and schedule routing in the world orchestrator.
    pub level: NationalTeamLevel,
}

#[cfg(test)]
mod tournament_clock_tests {
    use super::*;
    use crate::continent::national::config::{
        CompetitionScope, QualifyingConfig, ScheduleConfig, TournamentConfig,
    };

    fn config(id: u32, cycle_years: u32, cycle_offset: u32) -> NationalCompetitionConfig {
        NationalCompetitionConfig {
            profile_version: 1,
            id,
            name: format!("Competition {id}"),
            short_name: format!("C{id}"),
            scope: CompetitionScope::Global,
            continent_id: None,
            team_level: NationalTeamLevel::default(),
            cycle_years,
            cycle_offset,
            qualifying: QualifyingConfig { zones: Vec::new() },
            tournament: TournamentConfig {
                total_teams: 24,
                group_count: 6,
                teams_per_group: 4,
                advance_per_group: 2,
                best_third_placed: 4,
            },
            schedule: ScheduleConfig {
                clear_days: 2,
                qualifying_dates: Vec::new(),
                tournament_group_dates: Vec::new(),
                tournament_knockout_dates: Vec::new(),
            },
        }
    }

    fn day(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).expect("valid date")
    }

    #[test]
    fn qualifiers_belong_to_one_destination_edition() {
        let mut competitions = NationalTeamCompetitions::new(Vec::new());
        let senior = config(7, 4, 2);
        let mut youth = senior.clone();
        youth.team_level = NationalTeamLevel::Under21;
        let mut revised = senior.clone();
        revised.profile_version += 1;
        for (profile, year, winner) in [
            (senior.clone(), 2026, 11),
            (youth, 2030, 12),
            (revised, 2030, 13),
            (senior.clone(), 2030, 14),
        ] {
            let mut campaign = NationalTeamCompetition::new(profile, year);
            campaign.qualified_teams.push(winner);
            campaign.phase = CompetitionPhase::Completed;
            competitions.competitions.push(campaign);
        }
        let destination = senior.edition_id(senior.tournament_year_for(2028));
        assert_eq!(competitions.get_qualified_teams_for(destination), [14]);
        competitions.competitions.reverse();
        assert_eq!(competitions.get_qualified_teams_for(destination), [14]);
    }

    #[test]
    fn a_confederation_with_no_competitions_has_no_clock() {
        let comps = NationalTeamCompetitions::new(Vec::new());
        assert_eq!(comps.months_to_next_tournament(day(2030, 1, 1)), u8::MAX);
    }

    #[test]
    fn the_clock_counts_down_to_the_next_tournament() {
        // World Cup shape: cycle 4, offset 2 → qualifying opens in years
        // divisible by four, tournament two years later (2026, 2030…).
        let comps = NationalTeamCompetitions::new(vec![config(1, 4, 2)]);

        let january_before = comps.months_to_next_tournament(day(2030, 1, 1));
        let two_years_out = comps.months_to_next_tournament(day(2028, 6, 1));

        assert_eq!(january_before, 5, "June 2030 is five months from January");
        assert!(
            two_years_out > january_before,
            "the clock runs down, not up"
        );
    }

    #[test]
    fn the_soonest_tournament_is_the_one_that_presses() {
        // A confederation running both a global and a continental cycle:
        // a player is heading for whichever comes first, which is what a
        // January window actually reacts to.
        let both = NationalTeamCompetitions::new(vec![config(1, 4, 2), config(2, 2, 1)]);
        let global_only = NationalTeamCompetitions::new(vec![config(1, 4, 2)]);

        let date = day(2028, 9, 1);
        assert!(
            both.months_to_next_tournament(date) <= global_only.months_to_next_tournament(date),
            "the nearer of the two is the one he is playing for"
        );
    }
}

#[cfg(test)]
mod booking_tests {
    use super::*;
    use crate::continent::national::config::{
        CompetitionScope, QualifyingConfig, QualifyingPosition, QualifyingZoneConfig,
        ScheduleConfig, ScheduleDate, TournamentConfig,
    };
    use rustc_hash::FxHashSet;

    fn qd(month: u32, day: u32, year_offset: i32) -> ScheduleDate {
        ScheduleDate {
            month,
            day,
            year_offset,
        }
    }

    /// A 2-year cycle starting in even years, groups of five, drawn in
    /// continent 1 on the shipped eight-date calendar.
    fn campaign(id: u32, team_level: NationalTeamLevel) -> NationalCompetitionConfig {
        NationalCompetitionConfig {
            profile_version: 1,
            id,
            name: format!("Campaign {id}"),
            short_name: format!("C{id}"),
            scope: CompetitionScope::Continental,
            continent_id: Some(1),
            team_level,
            cycle_years: 2,
            cycle_offset: 0,
            qualifying: QualifyingConfig {
                zones: vec![QualifyingZoneConfig {
                    continent_id: 1,
                    spots: 4,
                    max_groups: 4,
                    teams_per_group_target: 5,
                    qualifiers_per_group: vec![QualifyingPosition::Winner],
                    best_runners_up: 0,
                    best_third_placed: 0,
                }],
            },
            tournament: TournamentConfig {
                total_teams: 8,
                group_count: 2,
                teams_per_group: 4,
                advance_per_group: 2,
                best_third_placed: 0,
            },
            schedule: ScheduleConfig {
                clear_days: 2,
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
                tournament_group_dates: Vec::new(),
                tournament_knockout_dates: Vec::new(),
            },
        }
    }

    fn drawn(configs: Vec<NationalCompetitionConfig>) -> NationalTeamCompetitions {
        let mut comps = NationalTeamCompetitions::new(configs);
        let countries: Vec<u32> = (1..=20).collect();
        comps.check_new_cycles(
            NaiveDate::from_ymd_opt(2026, 9, 1).unwrap(),
            &countries,
            1,
            &FootballRules::default(),
        );
        comps
    }

    fn fixtures_of(
        comps: &NationalTeamCompetitions,
        level: NationalTeamLevel,
    ) -> Vec<(u32, NaiveDate)> {
        comps
            .competitions
            .iter()
            .filter(|c| c.config.team_level == level)
            .flat_map(|c| c.unplayed_dates())
            .collect()
    }

    #[test]
    fn two_campaigns_drawn_the_same_day_never_double_book_a_side() {
        let comps = drawn(vec![
            campaign(1, NationalTeamLevel::Senior),
            campaign(2, NationalTeamLevel::Senior),
        ]);
        assert_eq!(comps.competitions.len(), 2, "both campaigns are drawn");

        let bookings = fixtures_of(&comps, NationalTeamLevel::Senior);
        let mut seen: FxHashSet<(u32, NaiveDate)> = FxHashSet::default();
        for booking in &bookings {
            assert!(
                seen.insert(*booking),
                "side {} has two senior fixtures on {}",
                booking.0,
                booking.1
            );
        }
    }

    #[test]
    fn an_under_21_campaign_ignores_senior_bookings() {
        let comps = drawn(vec![
            campaign(1, NationalTeamLevel::Senior),
            campaign(2, NationalTeamLevel::Under21),
        ]);
        let first_u21 = fixtures_of(&comps, NationalTeamLevel::Under21)
            .into_iter()
            .map(|(_, date)| date)
            .min()
            .unwrap();
        assert_eq!(
            first_u21,
            NaiveDate::from_ymd_opt(2026, 9, 3).unwrap(),
            "the U21 side is not the senior side and opens on the first window date"
        );
    }
}

#[cfg(test)]
mod decision_tests {
    use super::*;
    #[test]
    fn a_level_knockout_must_have_a_decision() {
        let stage = NationalCompetitionPhase::Knockout;
        let mut score = Score::new(10, 20);
        assert!(stage.penalty_winner(&score, 1, 2).is_err());
        score.home_shootout = 4;
        score.away_shootout = 4;
        assert!(stage.penalty_winner(&score, 1, 2).is_err());
        score.away_shootout = 5;
        assert_eq!(stage.penalty_winner(&score, 1, 2), Ok(Some(2)));
        score.increment_home_goals();
        assert_eq!(stage.penalty_winner(&score, 1, 2), Ok(None));
    }
}
