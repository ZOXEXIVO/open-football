//! Qualifying is bound to the finals year. An excess of eligible finishers
//! is settled by games, and unfilled places are reported before the draw.
use super::schedule::NationalBookings;
use super::{
    CompetitionPhase, CompetitionScope, GroupStanding, KnockoutFixture, NationalCompetitionConfig,
    NationalTeamCompetition, QualifyingGroup, QualifyingPosition, QualifyingZoneConfig,
};
use crate::competitions::rules::NationalRules;
use chrono::{Datelike, NaiveDate};
use rustc_hash::FxHashSet;
use std::cmp::Reverse;

#[derive(Debug, Clone, Default)]
pub struct Qualification {
    pub association: Option<u32>,
    pub intercontinental_places: usize,
    /// Last international windows held for association and cross-zone deciders.
    pub dates: Vec<NaiveDate>,
    pub cross_zone_dates: Vec<NaiveDate>,
    places: usize,
    ranked: Vec<u32>,
    byes: Vec<u32>,
}

impl Qualification {
    pub fn byes(&self) -> &[u32] {
        &self.byes
    }

    /// Validate the same draw before instantiating the world. The field count
    /// includes any guests and the hosts reserved out of its direct places.
    pub fn validate_calendar(
        profile: &NationalRules,
        year: u16,
        zone: &QualifyingZoneConfig,
        eligible_count: usize,
        host_count: usize,
    ) -> Result<(), String> {
        if eligible_count > 256 * 128 || host_count > eligible_count {
            return Err(format!(
                "invalid zone {} field of {eligible_count}",
                zone.continent_id
            ));
        }
        let mut qualification = Qualification::default();
        qualification.configure(profile, year, zone.continent_id);
        let ids: Vec<_> = (0..(eligible_count - host_count) as u32).collect();
        let groups = qualification.prepare(
            &profile.config,
            year,
            zone,
            &ids,
            host_count,
            &NationalBookings::default(),
        )?;
        let required = 2 * (ids.len().div_ceil(groups).next_multiple_of(2) - 1);
        let cutoff = qualification.deadline(year);
        let dates = profile
            .config
            .schedule
            .qualifying_calendar(i32::from(year) - 2)
            .take_while(|d| *d < cutoff)
            .count();
        if dates < required {
            return Err(format!(
                "zone {} requires {required} group dates but only {dates} before {cutoff}",
                zone.continent_id
            ));
        }
        Ok(())
    }

    pub(super) fn deadline(&self, year: u16) -> NaiveDate {
        self.dates
            .first()
            .or(self.cross_zone_dates.first())
            .copied()
            .unwrap_or_else(|| NaiveDate::from_ymd_opt(i32::from(year), 6, 1).unwrap())
    }

    pub(crate) fn playoff_dates(
        config: &NationalCompetitionConfig,
        year: u16,
        candidates: usize,
        places: usize,
    ) -> Vec<NaiveDate> {
        if places == 0 || candidates <= places {
            return Vec::new();
        }
        let rounds = candidates.div_ceil(places).next_power_of_two().ilog2() as usize;
        Self::reserved_dates(config, year, rounds, 0)
    }

    fn reserved_dates(
        config: &NationalCompetitionConfig,
        year: u16,
        rounds: usize,
        following_rounds: usize,
    ) -> Vec<NaiveDate> {
        let mut dates: Vec<_> = config
            .schedule
            .qualifying_calendar(i32::from(year) - 2)
            .take_while(|d| {
                d.year() < i32::from(year) || (d.year() == i32::from(year) && d.month() < 6)
            })
            .collect();
        let Some(first) = dates.len().checked_sub(rounds + following_rounds) else {
            return Vec::new();
        };
        dates.truncate(first + rounds);
        dates.split_off(first)
    }

    pub(crate) fn configure(&mut self, profile: &NationalRules, year: u16, zone: u32) {
        self.intercontinental_places = profile
            .intercontinental
            .iter()
            .find(|route| route.confederation == zone)
            .map_or(0, |r| r.entrants as usize);
        if self.intercontinental_places > 0 {
            self.cross_zone_dates = Self::playoff_dates(
                &profile.config,
                year,
                profile
                    .intercontinental
                    .iter()
                    .map(|r| r.entrants as usize)
                    .sum(),
                profile.playoff_places as usize,
            );
        }
    }

    pub(super) fn prepare(
        &mut self,
        config: &NationalCompetitionConfig,
        year: u16,
        zone: &QualifyingZoneConfig,
        teams: &[u32],
        hosts: usize,
        booked: &NationalBookings,
    ) -> Result<usize, String> {
        self.association = Some(zone.continent_id);
        let places = (zone.spots as usize)
            .checked_sub(hosts)
            .ok_or("hosts exceed direct places")?;
        self.places = places;
        let required = places + self.intercontinental_places;
        if teams.len() < required
            || teams.len() < 2
            || teams.iter().collect::<FxHashSet<_>>().len() != teams.len()
        {
            return Err(format!(
                "{} distinct eligible teams needed in zone {}",
                required.max(2),
                zone.continent_id
            ));
        }
        let position_count = zone.qualifiers_per_group.len();
        let bonus = (zone.best_runners_up + zone.best_third_placed) as usize;
        let minimum = places.saturating_sub(bonus).div_ceil(position_count.max(1));
        let groups = (teams.len() / (zone.teams_per_group_target as usize).max(2))
            .max(1)
            .max(minimum)
            .min(zone.max_groups as usize)
            .min(teams.len() / 2);
        let supplied = groups * position_count + bonus;
        if position_count > 2
            || (position_count == 2 && zone.qualifiers_per_group[0] == zone.qualifiers_per_group[1])
            || (zone.best_runners_up > 0
                && zone
                    .qualifiers_per_group
                    .contains(&QualifyingPosition::RunnerUp))
            || groups == 0
            || groups > 256
            || teams.len().div_ceil(groups) > 128
            || supplied < places
            || supplied > teams.len()
            || (places == 0 && supplied > 0)
            || zone.best_third_placed as usize > teams.len().saturating_sub(groups * 2).min(groups)
            || zone.best_runners_up as usize > groups
        {
            return Err(format!(
                "zone {} has {supplied} routes for {places} places",
                zone.continent_id
            ));
        }
        if supplied > places {
            let rounds = supplied.div_ceil(places).next_power_of_two().ilog2() as usize;
            self.dates = Self::reserved_dates(config, year, rounds, self.cross_zone_dates.len());
        }
        if (self.intercontinental_places > 0 && self.cross_zone_dates.is_empty())
            || (supplied > places && self.dates.is_empty())
            || self.dates.iter().chain(&self.cross_zone_dates).any(|date| {
                teams
                    .iter()
                    .any(|id| booked.get(id).is_some_and(|days| days.contains(date)))
            })
        {
            return Err(format!(
                "zone {} unavailable playoff dates {:?} {:?}",
                zone.continent_id, self.dates, self.cross_zone_dates
            ));
        }
        Ok(groups)
    }
}

impl NationalTeamCompetition {
    /// Compare equal numbers of matches. In a larger group disregard
    /// matches against the lowest finishers until group sizes match.
    fn comparable(group: &QualifyingGroup, place: usize, size: usize) -> Option<GroupStanding> {
        let mut line = group.standings.get(place)?.clone();
        if group.standings.len() == size {
            return Some(line);
        }
        let excluded: Vec<_> = group
            .standings
            .iter()
            .rev()
            .filter(|s| s.country_id != line.country_id)
            .take(group.standings.len() - size)
            .map(|s| s.country_id)
            .collect();
        for game in &group.fixtures {
            let result = game.result.as_ref()?;
            let (gf, ga) = if game.home_country_id == line.country_id
                && excluded.contains(&game.away_country_id)
            {
                (result.home_score, result.away_score)
            } else if game.away_country_id == line.country_id
                && excluded.contains(&game.home_country_id)
            {
                (result.away_score, result.home_score)
            } else {
                continue;
            };
            line.goals_for -= u16::from(gf);
            line.goals_against -= u16::from(ga);
            line.points -= if gf > ga { 3 } else { u8::from(gf == ga) };
        }
        Some(line)
    }

    fn rank_qualifiers(&mut self, zone: &QualifyingZoneConfig) -> Result<Vec<u32>, String> {
        let groups = &self.qualifying_groups;
        let smallest = groups
            .iter()
            .map(|g| g.standings.len())
            .min()
            .ok_or("no groups")?;
        let mut selected = Vec::new();
        let mut others = Vec::new();
        let last = groups
            .iter()
            .map(|g| g.standings.len())
            .max()
            .unwrap_or_default();
        for place in 0..last {
            let mut rows: Vec<_> = groups
                .iter()
                .filter_map(|g| Self::comparable(g, place, smallest))
                .collect();
            // The final tie is a seeded draw of lots, stable under either
            // country storage order or qualifying-group reordering.
            rows.sort_by_key(|s| {
                Reverse((
                    s.points,
                    s.goal_difference(),
                    s.goals_for,
                    self.lot(s.country_id),
                ))
            });
            let count = match place {
                0 if zone
                    .qualifiers_per_group
                    .contains(&QualifyingPosition::Winner) =>
                {
                    groups.len()
                }
                1 if zone
                    .qualifiers_per_group
                    .contains(&QualifyingPosition::RunnerUp) =>
                {
                    groups.len()
                }
                1 => zone.best_runners_up as usize,
                2 => zone.best_third_placed as usize,
                _ => 0,
            };
            if rows.len() < count {
                return Err(format!(
                    "missing {} routes at rank {}",
                    count - rows.len(),
                    place + 1
                ));
            }
            selected.extend(rows.iter().take(count).map(|r| r.country_id));
            others.extend(rows.iter().skip(count).map(|r| r.country_id));
        }
        self.qualification.ranked = selected.iter().chain(&others).copied().collect();
        Ok(selected)
    }

    pub(crate) fn lot(&self, id: u32) -> u64 {
        // SplitMix64 finalizer for the edition's draw of lots.
        let mut x = ((u64::from(self.config.id) << 32) | u64::from(id))
            ^ (u64::from(self.cycle_year) << 16);
        x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
        x ^ (x >> 31)
    }

    pub fn check_qualifying_complete(&mut self, zone: &QualifyingZoneConfig) {
        if self.draw_error.is_some() {
            return;
        }
        match self.phase {
            CompetitionPhase::Qualifying
                if self
                    .qualifying_groups
                    .iter()
                    .all(QualifyingGroup::is_complete) =>
            {
                match self.rank_qualifiers(zone) {
                    Ok(teams) => self.next_qualifying_round(teams),
                    Err(reason) => self.block_draw(reason),
                }
            }
            CompetitionPhase::QualifyingPlayoff => self.advance_qualifying_playoffs(),
            _ => {}
        }
    }

    pub fn begin_intercontinental(
        &mut self,
        entrants: Vec<u32>,
        places: usize,
        dates: Vec<NaiveDate>,
    ) {
        self.qualification.places = places;
        self.qualification.dates = dates;
        self.next_qualifying_round(entrants);
    }

    pub(crate) fn advance_qualifying_playoffs(&mut self) {
        if self.phase != CompetitionPhase::QualifyingPlayoff || self.draw_error.is_some() {
            return;
        }
        let Some(games) = self.qualifying_playoffs.last() else {
            return;
        };
        let mut teams = self.qualification.byes.clone();
        for game in games {
            let Some(result) = &game.result else { return };
            let Some(winner) = result.winner(game.home_country_id, game.away_country_id) else {
                return;
            };
            teams.push(winner);
        }
        self.next_qualifying_round(teams);
    }

    fn next_qualifying_round(&mut self, teams: Vec<u32>) {
        let places = self.qualification.places;
        if teams.len() < places || teams.iter().collect::<FxHashSet<_>>().len() != teams.len() {
            self.block_draw(format!(
                "{} distinct teams required, received {teams:?}",
                places
            ));
            return;
        }
        if teams.len() == places {
            self.intercontinental = self
                .qualification
                .ranked
                .iter()
                .copied()
                .filter(|id| !teams.contains(id))
                .take(self.qualification.intercontinental_places)
                .collect();
            self.qualified_teams = self.hosts.iter().copied().chain(teams).collect();
            self.phase = match self.config.scope {
                CompetitionScope::Global => CompetitionPhase::Completed,
                CompetitionScope::Continental => CompetitionPhase::GroupStage,
            };
            return;
        }
        let Some(&date) = self.qualification.dates.get(self.qualifying_playoffs.len()) else {
            self.block_draw(format!("missing qualifying playoff date for {teams:?}"));
            return;
        };
        // Top seeds sit out the preliminary round to produce a complete
        // bracket. Ten for five play five games. Six for two play two
        // games, then the winners meet the two seeds.
        let target = places * (teams.len().div_ceil(places).next_power_of_two() / 2);
        let byes = 2 * target - teams.len();
        self.qualification.byes = teams[..byes].to_vec();
        let games = (byes..target)
            .map(|i| KnockoutFixture {
                date,
                home_country_id: teams[i],
                away_country_id: teams[teams.len() - 1 - (i - byes)],
                result: None,
            })
            .collect();
        self.qualifying_playoffs.push(games);
        self.phase = CompetitionPhase::QualifyingPlayoff;
    }
}
