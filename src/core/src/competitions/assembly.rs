//! Global finals consume completed, version-matched feeders. Keep the
//! playoff competition separate so it can finish before the June draw.
use super::GlobalCompetitions;
use super::rules::{FootballRules, NationalRules};
use crate::continent::Continent;
use crate::continent::national::finals::FinalsCalendar;
use crate::continent::national::qualification::Qualification;
use crate::{CompetitionPhase, NationalCompetitionConfig, NationalTeamCompetition};
use chrono::{Datelike, NaiveDate};
use log::{error, info};
use rustc_hash::FxHashSet;
use std::cmp::Reverse;

struct Field {
    direct: Vec<u32>,
    playoffs: Vec<u32>,
    hosts: Vec<u32>,
}

impl Field {
    fn collect(
        config: &NationalCompetitionConfig,
        year: u16,
        continents: &[Continent],
        rules: &FootballRules,
    ) -> Result<Self, String> {
        let edition = config.edition_id(year);
        let profile = rules.national(config.id, year);
        let mut field = Self {
            direct: Vec::new(),
            playoffs: Vec::new(),
            hosts: profile.map_or_else(Vec::new, |p| p.hosts(year).to_vec()),
        };
        let mut zones: Vec<_> = config.qualifying.zones.iter().collect();
        zones.sort_by_key(|zone| zone.continent_id);
        let mut seen = FxHashSet::default();
        for zone in zones {
            let association = zone.continent_id;
            let mut matching = continents
                .iter()
                .filter(|c| c.id == association)
                .flat_map(|c| &c.national_team_competitions.competitions)
                .filter(|c| {
                    c.edition_id() == edition && c.qualification.association == Some(association)
                });
            let feeder = matching.next().ok_or_else(|| {
                format!("zone {association} missing {} direct routes", zone.spots)
            })?;
            if matching.next().is_some() || feeder.phase != CompetitionPhase::Completed {
                return Err(format!(
                    "zone {association} duplicate or unfinished qualifying route"
                ));
            }
            let count = feeder.qualified_teams.len();
            let wanted = zone.spots as usize;
            if count != wanted {
                let reason = if count < wanted { "missing" } else { "excess" };
                return Err(format!(
                    "zone {association} has {} {reason} direct places",
                    wanted.abs_diff(count)
                ));
            }
            let routes = profile
                .and_then(|p| {
                    p.intercontinental
                        .iter()
                        .find(|r| r.confederation == association)
                })
                .map_or(0, |r| r.entrants as usize);
            if feeder.intercontinental.len() != routes {
                return Err(format!(
                    "zone {association} expected {routes} playoff entrants, received {}",
                    feeder.intercontinental.len()
                ));
            }
            for &id in feeder
                .qualified_teams
                .iter()
                .chain(&feeder.intercontinental)
            {
                if !seen.insert(id) || rules.confederation(id) != Some(association) {
                    return Err(format!(
                        "duplicate or ineligible country {id} for zone {association}"
                    ));
                }
            }
            field.direct.extend(&feeder.qualified_teams);
            field.playoffs.extend(&feeder.intercontinental);
        }
        for &host in &field.hosts {
            if !field.direct.contains(&host) {
                return Err(format!("host {host} missing from direct allocation"));
            }
        }
        Ok(field)
    }
}

impl GlobalCompetitions {
    pub fn check_tournament_assembly(
        &mut self,
        date: NaiveDate,
        continents: &[Continent],
        rules: &FootballRules,
    ) {
        let year = date.year() as u16;
        for template in &self.configs {
            let profile = rules.national(template.id, year);
            let config = profile.map_or(template, |p| &p.config);
            if !config.should_start_cycle(date.year() - 2) {
                continue;
            }
            let edition = config.edition_id(year);
            if let Some(p) = profile
                && p.playoff_places > 0
                && date.month() < 6
                && !self
                    .feeder_playoffs
                    .iter()
                    .any(|c| c.edition_id() == edition)
                && let Some(campaign) = Self::draw_playoffs(date, p, continents, rules)
            {
                self.feeder_playoffs.push(campaign);
            }

            let opening = (date.month(), date.day()) == (6, 1);
            if (!opening && !self.blocked.contains_key(&edition))
                || self.tournaments.iter().any(|c| c.edition_id() == edition)
            {
                continue;
            }
            let first = config
                .schedule
                .generate_tournament_group_dates(date.year() - 2)
                .into_iter()
                .min();
            if !opening && first.is_none_or(|day| date >= day) {
                continue;
            }
            match self.assemble(config, year, continents, rules, profile) {
                Ok(tournament) => {
                    self.blocked.remove(&edition);
                    info!(
                        "Global {} {} assembled: {} teams",
                        config.name,
                        year,
                        tournament.qualified_teams.len()
                    );
                    self.tournaments.push(tournament);
                }
                Err(reason) => {
                    let message = format!("{} {edition:?}: {reason}", config.name);
                    if self.blocked.get(&edition) != Some(&message) {
                        error!("{message}");
                        self.blocked.insert(edition, message);
                    }
                }
            }
        }
    }

    fn draw_playoffs(
        date: NaiveDate,
        profile: &NationalRules,
        continents: &[Continent],
        rules: &FootballRules,
    ) -> Option<NationalTeamCompetition> {
        let config = &profile.config;
        let year = date.year() as u16;
        let places = profile.playoff_places as usize;
        let routes = profile
            .intercontinental
            .iter()
            .map(|route| route.entrants as usize)
            .sum();
        let dates = Qualification::playoff_dates(config, year, routes, places);
        if dates.first() != Some(&date) {
            return None;
        }
        let mut feeder = NationalTeamCompetition::new(config.clone(), year);
        match Field::collect(config, year, continents, rules) {
            Ok(mut field) => {
                field.playoffs.sort_by_key(|&id| {
                    let country = continents
                        .iter()
                        .flat_map(|c| &c.countries)
                        .find(|c| c.id == id);
                    let rating = country.map_or(0, |c| {
                        if config.team_level.is_under21() {
                            c.u21_national_team.elo_rating
                        } else {
                            c.national_team.elo_rating
                        }
                    });
                    Reverse((rating, feeder.lot(id)))
                });
                feeder.begin_intercontinental(field.playoffs, places, dates);
            }
            Err(reason) => feeder.block_draw(reason),
        }
        Some(feeder)
    }

    fn assemble(
        &self,
        config: &NationalCompetitionConfig,
        year: u16,
        continents: &[Continent],
        rules: &FootballRules,
        profile: Option<&NationalRules>,
    ) -> Result<NationalTeamCompetition, String> {
        let mut field = Field::collect(config, year, continents, rules)?;
        let seats = profile.map_or(0, |p| p.playoff_places as usize);
        if seats > 0 {
            let feeder = self
                .feeder_playoffs
                .iter()
                .find(|c| c.edition_id() == config.edition_id(year))
                .ok_or_else(|| format!("missing {seats} intercontinental places"))?;
            if feeder.phase != CompetitionPhase::Completed
                || feeder.qualified_teams.len() != seats
                || feeder
                    .qualified_teams
                    .iter()
                    .any(|id| !field.playoffs.contains(id))
            {
                return Err(format!(
                    "unresolved or conflicting playoff routes for {seats} places: {:?}",
                    feeder.draw_error
                ));
            }
            field.direct.extend(&feeder.qualified_teams);
        }
        let expected = config.tournament.total_teams as usize;
        let count = field.direct.len();
        if count != expected {
            let reason = if count < expected {
                "missing"
            } else {
                "excess"
            };
            return Err(format!(
                "{count} entrants, {} {reason} places",
                expected.abs_diff(count)
            ));
        }
        let mut tournament = NationalTeamCompetition::new(config.clone(), year);
        tournament.qualified_teams = field.direct;
        tournament.hosts = field.hosts;
        tournament.phase = CompetitionPhase::GroupStage;
        let booked = FinalsCalendar::bookings(config.team_level, continents, &self.tournaments);
        tournament.advance_finals(&booked);
        if let Some(reason) = tournament.draw_error.take() {
            return Err(reason);
        }
        Ok(tournament)
    }
}
