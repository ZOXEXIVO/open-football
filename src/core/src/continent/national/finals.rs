//! Finals reserve a whole round at a time. Never publish part of a group
//! or bracket when the edition runs out of dates.

use super::bracket::FinalsDraw;
use super::schedule::{NationalBookings, QualifyingSchedule};
use super::{
    CompetitionPhase, GroupFixture, KnockoutBracket, KnockoutFixture, KnockoutRound,
    NationalTeamCompetition, QualifyingGroup,
};
use crate::NationalTeamLevel;
use crate::continent::Continent;
use chrono::NaiveDate;
use log::info;
use rustc_hash::FxHashSet;

pub(crate) struct FinalsCalendar<'a> {
    booked: &'a NationalBookings,
    clear_days: i64,
}

impl FinalsCalendar<'_> {
    /// Called only when a new stage is due. Completed international
    /// appearances also constrain the first available date.
    pub fn bookings(
        level: NationalTeamLevel,
        continents: &[Continent],
        global: &[NationalTeamCompetition],
    ) -> NationalBookings {
        let mut booked = NationalBookings::default();
        for country in continents.iter().flat_map(|c| c.countries.iter()) {
            let team = match level {
                NationalTeamLevel::Senior => &country.national_team,
                NationalTeamLevel::Under21 => &country.u21_national_team,
            };
            booked
                .entry(country.id)
                .or_default()
                .extend(team.schedule.iter().map(|fixture| fixture.date));
        }
        let continental = continents
            .iter()
            .flat_map(|c| &c.national_team_competitions.competitions);
        for competition in continental
            .chain(global)
            .filter(|c| c.config.team_level == level && c.phase != CompetitionPhase::Completed)
        {
            for (id, date) in competition.unplayed_dates() {
                booked.entry(id).or_default().insert(date);
            }
        }
        booked
    }

    fn available(
        &self,
        ids: &[u32],
        dates: &[NaiveDate],
        after: Option<NaiveDate>,
    ) -> Result<NaiveDate, String> {
        dates
            .iter()
            .copied()
            .filter(|&date| after.is_none_or(|last| (date - last).num_days() > self.clear_days))
            .filter(|&date| {
                ids.iter().all(|id| {
                    self.booked.get(id).is_none_or(|existing| {
                        existing
                            .iter()
                            .all(|&day| (date - day).num_days().abs() > self.clear_days)
                    })
                })
            })
            .min()
            .ok_or_else(|| {
                format!(
                    "no date for {ids:?} on {dates:?} after {after:?} with {} clear days",
                    self.clear_days
                )
            })
    }

    fn groups(&self, edition: &NationalTeamCompetition) -> Result<Vec<QualifyingGroup>, String> {
        let teams = &edition.qualified_teams;
        let format = &edition.config.tournament;
        let count = format.group_count as usize;
        let size = format.teams_per_group as usize;
        let distinct = teams.iter().collect::<FxHashSet<_>>().len();
        if count == 0
            || count > 256
            || !(2..=128).contains(&size)
            || teams.len() != format.total_teams as usize
            || teams.len() != count * size
            || distinct != teams.len()
        {
            return Err(format!(
                "expected {count} groups of {size}, got {} teams ({distinct} distinct)",
                teams.len()
            ));
        }
        let dates = edition
            .config
            .schedule
            .generate_tournament_group_dates(i32::from(edition.cycle_year) - 2);
        let round_robin = QualifyingSchedule::round_robin(size);
        let rounds = &round_robin[..round_robin.len() / 2];
        let last_qualifier = edition
            .qualifying_groups
            .iter()
            .flat_map(|g| &g.fixtures)
            .map(|f| f.date)
            .max();
        let mut groups = Vec::with_capacity(count);
        for index in 0..count {
            let ids = teams.iter().skip(index).step_by(count).copied().collect();
            let mut group = QualifyingGroup::new(index as u8, ids);
            let mut previous = last_qualifier;
            for matches in rounds.chunk_by(|lhs, rhs| lhs.0 == rhs.0) {
                let date = self.available(&group.team_country_ids, &dates, previous)?;
                for &(matchday, home, away) in matches {
                    let (home_country_id, away_country_id) = edition
                        .venue_order(group.team_country_ids[home], group.team_country_ids[away]);
                    group.fixtures.push(GroupFixture {
                        matchday,
                        date,
                        home_country_id,
                        away_country_id,
                        result: None,
                    });
                }
                previous = Some(date);
            }
            groups.push(group);
        }
        Ok(groups)
    }

    fn knockout(
        &self,
        edition: &NationalTeamCompetition,
        teams: &[u32],
    ) -> Result<KnockoutBracket, String> {
        if teams.iter().collect::<FxHashSet<_>>().len() != teams.len() {
            return Err(format!("duplicate knockout entrants: {teams:?}"));
        }
        let round = match teams.len() {
            32 => KnockoutRound::RoundOf32,
            16 => KnockoutRound::RoundOf16,
            8 => KnockoutRound::QuarterFinals,
            4 => KnockoutRound::SemiFinals,
            2 => KnockoutRound::Final,
            _ => return Err(format!("cannot draw knockout for {teams:?}")),
        };
        let dates = edition
            .config
            .schedule
            .generate_tournament_knockout_dates(i32::from(edition.cycle_year) - 2);
        let last = match edition.knockout.last() {
            Some(round) => round.fixtures.iter().map(|f| f.date).max(),
            None => edition
                .tournament_groups
                .iter()
                .flat_map(|g| &g.fixtures)
                .map(|f| f.date)
                .max(),
        };
        let mut bracket = KnockoutBracket::new(round);
        for pair in teams.as_chunks::<2>().0 {
            let date = self.available(pair, &dates, last)?;
            let (home_country_id, away_country_id) = edition.venue_order(pair[0], pair[1]);
            bracket.fixtures.push(KnockoutFixture {
                date,
                home_country_id,
                away_country_id,
                result: None,
            });
        }
        Ok(bracket)
    }

    fn next_stage(&self, edition: &mut NationalTeamCompetition) -> Result<(), String> {
        if edition.tournament_groups.is_empty() {
            edition.tournament_groups = self.groups(edition)?;
            return Ok(());
        }
        let teams = if let Some(previous) = edition.knockout.last() {
            let winners = previous.winners();
            if previous.round == KnockoutRound::Final && winners.len() == 1 {
                edition.champion = Some(winners[0]);
                edition.phase = CompetitionPhase::Completed;
                info!(
                    "{} {} champion: {}",
                    edition.config.name, edition.cycle_year, winners[0]
                );
                return Ok(());
            }
            winners
        } else {
            FinalsDraw::entrants(edition)?
        };
        let bracket = self.knockout(edition, &teams)?;
        edition.knockout.push(bracket);
        edition.phase = CompetitionPhase::Knockout;
        Ok(())
    }
}

impl NationalTeamCompetition {
    /// The listed host's ground is used. A meeting of two co-hosts
    /// goes to the first in the edition's published venue order.
    fn venue_order(&self, first: u32, second: u32) -> (u32, u32) {
        if self.hosts.iter().find(|&&id| id == first || id == second) == Some(&second) {
            (second, first)
        } else {
            (first, second)
        }
    }

    pub fn ready_for_draw(&self) -> bool {
        if self.draw_error.is_some() {
            return false;
        }
        match self.phase {
            CompetitionPhase::GroupStage => self
                .tournament_groups
                .iter()
                .all(QualifyingGroup::is_complete),
            CompetitionPhase::Knockout => self
                .knockout
                .last()
                .is_some_and(KnockoutBracket::is_complete),
            _ => false,
        }
    }

    pub fn advance_finals(&mut self, booked: &NationalBookings) {
        if !self.ready_for_draw() {
            return;
        }
        let calendar = FinalsCalendar {
            booked,
            clear_days: i64::from(self.config.schedule.clear_days),
        };
        if let Err(problem) = calendar.next_stage(self) {
            self.block_draw(problem);
        }
    }
}
