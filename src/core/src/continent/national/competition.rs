use chrono::NaiveDate;
use log::{error, info};
use std::collections::{BTreeMap, BTreeSet};

use super::config::*;
use super::qualification::Qualification;
use super::schedule::{NationalBookings, QualifyingSchedule};

/// Phase of a national team competition cycle
#[derive(Debug, Clone, PartialEq)]
pub enum CompetitionPhase {
    NotStarted,
    Qualifying,
    QualifyingPlayoff,
    GroupStage,
    Knockout,
    Completed,
}

impl CompetitionPhase {
    pub fn as_i18n_key(&self) -> &'static str {
        match self {
            CompetitionPhase::NotStarted => "stage_not_started",
            CompetitionPhase::Qualifying => "stage_qualifying",
            CompetitionPhase::QualifyingPlayoff => "stage_qualifying_playoff",
            CompetitionPhase::GroupStage => "stage_group_stage",
            CompetitionPhase::Knockout => "knockout_stage",
            CompetitionPhase::Completed => "stage_completed",
        }
    }
}

/// A qualifying group for World Cup or European Championship qualifying
#[derive(Debug, Clone)]
pub struct QualifyingGroup {
    pub id: u8,
    pub team_country_ids: Vec<u32>,
    pub standings: Vec<GroupStanding>,
    pub fixtures: Vec<GroupFixture>,
}

impl QualifyingGroup {
    pub fn new(id: u8, team_country_ids: Vec<u32>) -> Self {
        let standings = team_country_ids
            .iter()
            .map(|&country_id| GroupStanding::new(country_id))
            .collect();

        QualifyingGroup {
            id,
            team_country_ids,
            standings,
            fixtures: Vec::new(),
        }
    }

    /// Update standings after a match result
    pub fn update_standings(
        &mut self,
        home_country_id: u32,
        away_country_id: u32,
        home_score: u8,
        away_score: u8,
    ) {
        // Update home team
        if let Some(home) = self
            .standings
            .iter_mut()
            .find(|s| s.country_id == home_country_id)
        {
            home.played += 1;
            home.goals_for += home_score as u16;
            home.goals_against += away_score as u16;
            if home_score > away_score {
                home.won += 1;
                home.points += 3;
            } else if home_score == away_score {
                home.drawn += 1;
                home.points += 1;
            } else {
                home.lost += 1;
            }
        }

        // Update away team
        if let Some(away) = self
            .standings
            .iter_mut()
            .find(|s| s.country_id == away_country_id)
        {
            away.played += 1;
            away.goals_for += away_score as u16;
            away.goals_against += home_score as u16;
            if away_score > home_score {
                away.won += 1;
                away.points += 3;
            } else if away_score == home_score {
                away.drawn += 1;
                away.points += 1;
            } else {
                away.lost += 1;
            }
        }

        // Sort standings: points desc, goal difference desc, goals for desc
        self.standings.sort_by(|a, b| {
            b.points
                .cmp(&a.points)
                .then_with(|| b.goal_difference().cmp(&a.goal_difference()))
                .then_with(|| b.goals_for.cmp(&a.goals_for))
        });
    }

    /// Get the group winner (first place)
    pub fn winner(&self) -> Option<u32> {
        self.standings.first().map(|s| s.country_id)
    }

    /// Get the runner-up (second place)
    pub fn runner_up(&self) -> Option<u32> {
        self.standings.get(1).map(|s| s.country_id)
    }

    /// Check if all fixtures in the group have been played
    pub fn is_complete(&self) -> bool {
        self.fixtures.iter().all(|f| f.result.is_some())
    }
}

/// Standing of a team within a qualifying group
#[derive(Debug, Clone)]
pub struct GroupStanding {
    pub country_id: u32,
    pub played: u8,
    pub won: u8,
    pub drawn: u8,
    pub lost: u8,
    pub goals_for: u16,
    pub goals_against: u16,
    pub points: u8,
}

impl GroupStanding {
    pub fn new(country_id: u32) -> Self {
        GroupStanding {
            country_id,
            played: 0,
            won: 0,
            drawn: 0,
            lost: 0,
            goals_for: 0,
            goals_against: 0,
            points: 0,
        }
    }

    pub fn goal_difference(&self) -> i16 {
        self.goals_for as i16 - self.goals_against as i16
    }
}

/// A single fixture in a qualifying group
#[derive(Debug, Clone)]
pub struct GroupFixture {
    pub matchday: u8,
    pub date: NaiveDate,
    pub home_country_id: u32,
    pub away_country_id: u32,
    pub result: Option<FixtureResult>,
}

/// Result of a group stage or qualifying fixture
#[derive(Debug, Clone)]
pub struct FixtureResult {
    pub home_score: u8,
    pub away_score: u8,
}

/// A knockout bracket round
#[derive(Debug, Clone)]
pub struct KnockoutBracket {
    pub round: KnockoutRound,
    pub fixtures: Vec<KnockoutFixture>,
}

impl KnockoutBracket {
    pub fn new(round: KnockoutRound) -> Self {
        KnockoutBracket {
            round,
            fixtures: Vec::new(),
        }
    }

    pub fn is_complete(&self) -> bool {
        !self.fixtures.is_empty() && self.winners().len() == self.fixtures.len()
    }

    /// Get the winners of all fixtures in this bracket
    pub fn winners(&self) -> Vec<u32> {
        self.fixtures
            .iter()
            .filter_map(|f| {
                f.result
                    .as_ref()
                    .and_then(|r| r.winner(f.home_country_id, f.away_country_id))
            })
            .collect()
    }
}

/// Knockout round type
#[derive(Debug, Clone, PartialEq)]
#[repr(u8)]
pub enum KnockoutRound {
    RoundOf32 = 32,
    RoundOf16 = 16,
    QuarterFinals = 8,
    SemiFinals = 4,
    ThirdPlace = 3,
    Final = 2,
}

impl KnockoutRound {
    pub fn as_i18n_key(&self) -> &'static str {
        match self {
            KnockoutRound::RoundOf32 => "round_of_32",
            KnockoutRound::RoundOf16 => "round_of_16",
            KnockoutRound::QuarterFinals => "quarter_finals",
            KnockoutRound::SemiFinals => "semi_finals",
            KnockoutRound::ThirdPlace => "third_place",
            KnockoutRound::Final => "final",
        }
    }
}

/// A single knockout fixture
#[derive(Debug, Clone)]
pub struct KnockoutFixture {
    pub date: NaiveDate,
    pub home_country_id: u32,
    pub away_country_id: u32,
    pub result: Option<KnockoutResult>,
}

impl KnockoutFixture {
    fn settle(&mut self, home_score: u8, away_score: u8, penalty_winner: Option<u32>) {
        if self.result.is_none()
            && (home_score != away_score
                || penalty_winner
                    .is_some_and(|id| id == self.home_country_id || id == self.away_country_id))
        {
            self.result = Some(KnockoutResult {
                home_score,
                away_score,
                penalty_winner: penalty_winner.filter(|_| home_score == away_score),
            });
        }
    }
}

/// Result of a knockout match, including potential penalty winner
#[derive(Debug, Clone)]
pub struct KnockoutResult {
    pub home_score: u8,
    pub away_score: u8,
    pub penalty_winner: Option<u32>,
}

impl KnockoutResult {
    /// Determine the winner of a knockout match
    pub fn winner(&self, home_country_id: u32, away_country_id: u32) -> Option<u32> {
        use std::cmp::Ordering;
        match self.home_score.cmp(&self.away_score) {
            Ordering::Greater => Some(home_country_id),
            Ordering::Less => Some(away_country_id),
            Ordering::Equal => self
                .penalty_winner
                .filter(|w| [home_country_id, away_country_id].contains(w)),
        }
    }
}

/// Generic national team competition replacing both WorldCupCompetition and EuropeanChampionship.
/// Driven entirely by NationalCompetitionConfig from the database.
#[derive(Debug, Clone)]
pub struct NationalTeamCompetition {
    pub config: NationalCompetitionConfig,
    pub cycle_year: u16,
    pub phase: CompetitionPhase,
    pub qualifying_groups: Vec<QualifyingGroup>,
    pub qualification: Qualification,
    pub qualifying_playoffs: Vec<Vec<KnockoutFixture>>,
    pub hosts: Vec<u32>,
    pub intercontinental: Vec<u32>,
    pub qualified_teams: Vec<u32>,
    pub tournament_groups: Vec<QualifyingGroup>,
    pub knockout: Vec<KnockoutBracket>,
    pub champion: Option<u32>,
    /// Retain the registered squad after elimination and subsequent call-ups.
    pub rosters: BTreeMap<u32, Vec<u32>>,
    pub released: BTreeSet<u32>,
    pub reactions_applied: bool,
    /// Retained with the edition so failed draws remain visible and resumable.
    pub draw_error: Option<String>,
}

impl NationalTeamCompetition {
    pub fn new(config: NationalCompetitionConfig, cycle_year: u16) -> Self {
        NationalTeamCompetition {
            config,
            cycle_year,
            phase: CompetitionPhase::NotStarted,
            qualifying_groups: Vec::new(),
            qualification: Qualification::default(),
            qualifying_playoffs: Vec::new(),
            hosts: Vec::new(),
            intercontinental: Vec::new(),
            qualified_teams: Vec::new(),
            tournament_groups: Vec::new(),
            knockout: Vec::new(),
            champion: None,
            rosters: BTreeMap::new(),
            released: BTreeSet::new(),
            reactions_applied: false,
            draw_error: None,
        }
    }

    pub fn short_name(&self) -> &str {
        &self.config.short_name
    }

    /// Every date each side still has to play in this campaign — its
    /// qualifiers, its tournament group games and its knockout ties.
    pub fn unplayed_dates(&self) -> impl Iterator<Item = (u32, NaiveDate)> + '_ {
        let groups = self
            .qualifying_groups
            .iter()
            .chain(&self.tournament_groups)
            .flat_map(|g| &g.fixtures)
            .filter(|f| f.result.is_none())
            .flat_map(|f| [(f.home_country_id, f.date), (f.away_country_id, f.date)]);
        let knockouts = self
            .knockout
            .iter()
            .flat_map(|b| &b.fixtures)
            .filter(|f| f.result.is_none())
            .flat_map(|f| [(f.home_country_id, f.date), (f.away_country_id, f.date)]);
        let playoffs = self
            .qualifying_playoffs
            .iter()
            .flatten()
            .filter(|f| f.result.is_none())
            .flat_map(|f| [(f.home_country_id, f.date), (f.away_country_id, f.date)]);
        groups.chain(knockouts).chain(playoffs)
    }

    pub fn playoff_games(
        &self,
        date: NaiveDate,
    ) -> impl Iterator<Item = (usize, usize, &KnockoutFixture)> {
        self.qualifying_playoffs
            .iter()
            .enumerate()
            .flat_map(move |(round, fixtures)| {
                fixtures.iter().enumerate().filter_map(move |(index, f)| {
                    (f.date == date && f.result.is_none()).then_some((round, index, f))
                })
            })
    }

    pub fn record_playoff(
        &mut self,
        round: usize,
        game: usize,
        home: u8,
        away: u8,
        penalty: Option<u32>,
    ) {
        if let Some(fixture) = self
            .qualifying_playoffs
            .get_mut(round)
            .and_then(|games| games.get_mut(game))
        {
            fixture.settle(home, away, penalty);
        }
    }

    /// The two countries who reached the final, once one has been
    /// played: `(champion, runner_up)`.
    ///
    /// The champion is recorded when the tournament completes; the side
    /// that lost the final is not, and it is the more interesting half
    /// of the story. Both are read back off the bracket so the world
    /// sweep can tell a squad it has won something from a squad that
    /// has spent a month getting to a final and lost it.
    pub fn finalists(&self) -> Option<(u32, u32)> {
        let champion = self.champion?;
        let final_tie = self
            .knockout
            .iter()
            .find(|bracket| bracket.round == KnockoutRound::Final)?
            .fixtures
            .first()?;

        let runner_up = if final_tie.home_country_id == champion {
            final_tie.away_country_id
        } else {
            final_tie.home_country_id
        };

        // A one-team tournament crowns somebody without a final being
        // played; there is no beaten finalist to report.
        (runner_up != champion).then_some((champion, runner_up))
    }

    /// Draw qualifying groups from country IDs sorted by reputation (descending)
    pub fn draw_qualifying_groups(
        &mut self,
        country_ids_by_reputation: &[u32],
        start_year: i32,
        zone_config: &QualifyingZoneConfig,
        booked: &NationalBookings,
    ) {
        let group_count = match self.qualification.prepare(
            &self.config,
            self.cycle_year,
            zone_config,
            country_ids_by_reputation,
            self.hosts.len(),
            booked,
        ) {
            Ok(groups) => groups,
            Err(reason) => {
                self.block_draw(reason);
                return;
            }
        };

        let mut groups: Vec<Vec<u32>> = (0..group_count).map(|_| Vec::new()).collect();

        // Pot-based draw: distribute teams to groups cycling through pots
        for (idx, &country_id) in country_ids_by_reputation.iter().enumerate() {
            let group_idx = idx % group_count;
            groups[group_idx].push(country_id);
        }

        self.qualifying_groups = groups
            .into_iter()
            .enumerate()
            .map(|(idx, team_ids)| {
                let mut group = QualifyingGroup::new(idx as u8, team_ids.clone());
                group.fixtures = QualifyingSchedule::group_fixtures(
                    &team_ids,
                    start_year,
                    &self.config.schedule,
                    booked,
                );
                group
            })
            .collect();

        let cutoff = self.qualification.deadline(self.cycle_year);
        if let Some(group) = self.qualifying_groups.iter().find(|g| {
            let teams = g.team_country_ids.len();
            g.fixtures.len() != teams * (teams - 1) || g.fixtures.iter().any(|f| f.date >= cutoff)
        }) {
            let reason = format!(
                "zone {} cannot fit group {:?} before {cutoff}",
                zone_config.continent_id, group.team_country_ids
            );
            self.qualifying_groups.clear();
            self.block_draw(reason);
            return;
        }
        self.phase = CompetitionPhase::Qualifying;

        info!(
            "{} {} qualifying draw: {} groups",
            self.config.name,
            self.cycle_year,
            self.qualifying_groups.len()
        );
    }

    pub(crate) fn block_draw(&mut self, reason: String) {
        let message = format!(
            "{} ({}) {} {:?}: {reason}",
            self.config.name, self.config.id, self.cycle_year, self.config.team_level
        );
        error!("{message}");
        self.draw_error = Some(message);
    }

    /// Get today's qualifying fixtures across all groups
    pub fn get_todays_qualifying_fixtures(&self, date: NaiveDate) -> Vec<(u8, usize)> {
        let mut fixtures = Vec::new();
        for (group_idx, group) in self.qualifying_groups.iter().enumerate() {
            for (fix_idx, fixture) in group.fixtures.iter().enumerate() {
                if fixture.date == date && fixture.result.is_none() {
                    fixtures.push((group_idx as u8, fix_idx));
                }
            }
        }
        fixtures
    }

    /// Record a qualifying match result
    pub fn record_qualifying_result(
        &mut self,
        group_idx: usize,
        fixture_idx: usize,
        home_score: u8,
        away_score: u8,
    ) {
        if let Some(group) = self.qualifying_groups.get_mut(group_idx)
            && let Some(fixture) = group.fixtures.get_mut(fixture_idx)
            && fixture.result.is_none()
        {
            let home_id = fixture.home_country_id;
            let away_id = fixture.away_country_id;

            fixture.result = Some(FixtureResult {
                home_score,
                away_score,
            });

            group.update_standings(home_id, away_id, home_score, away_score);
        }
    }

    /// Get today's tournament group fixtures
    pub fn get_todays_tournament_group_fixtures(&self, date: NaiveDate) -> Vec<(u8, usize)> {
        let mut fixtures = Vec::new();
        for (group_idx, group) in self.tournament_groups.iter().enumerate() {
            for (fix_idx, fixture) in group.fixtures.iter().enumerate() {
                if fixture.date == date && fixture.result.is_none() {
                    fixtures.push((group_idx as u8, fix_idx));
                }
            }
        }
        fixtures
    }

    /// Record a tournament group match result
    pub fn record_tournament_group_result(
        &mut self,
        group_idx: usize,
        fixture_idx: usize,
        home_score: u8,
        away_score: u8,
    ) {
        if let Some(group) = self.tournament_groups.get_mut(group_idx)
            && let Some(fixture) = group.fixtures.get_mut(fixture_idx)
            && fixture.result.is_none()
        {
            let home_id = fixture.home_country_id;
            let away_id = fixture.away_country_id;

            fixture.result = Some(FixtureResult {
                home_score,
                away_score,
            });

            group.update_standings(home_id, away_id, home_score, away_score);
        }
    }

    /// Get today's knockout fixtures
    pub fn get_todays_knockout_fixtures(&self, date: NaiveDate) -> Vec<(usize, usize)> {
        let mut fixtures = Vec::new();
        for (bracket_idx, bracket) in self.knockout.iter().enumerate() {
            for (fix_idx, fixture) in bracket.fixtures.iter().enumerate() {
                if fixture.date == date && fixture.result.is_none() {
                    fixtures.push((bracket_idx, fix_idx));
                }
            }
        }
        fixtures
    }

    /// Record a knockout match result
    pub fn record_knockout_result(
        &mut self,
        bracket_idx: usize,
        fixture_idx: usize,
        home_score: u8,
        away_score: u8,
        penalty_winner: Option<u32>,
    ) {
        if let Some(fixture) = self
            .knockout
            .get_mut(bracket_idx)
            .and_then(|bracket| bracket.fixtures.get_mut(fixture_idx))
        {
            fixture.settle(home_score, away_score, penalty_winner);
        }
    }

    /// Check if there's activity on a given date
    pub fn has_activity_on(&self, date: NaiveDate) -> bool {
        match self.phase {
            CompetitionPhase::Qualifying => !self.get_todays_qualifying_fixtures(date).is_empty(),
            CompetitionPhase::QualifyingPlayoff => self.playoff_games(date).next().is_some(),
            CompetitionPhase::GroupStage => {
                !self.get_todays_tournament_group_fixtures(date).is_empty()
            }
            CompetitionPhase::Knockout => !self.get_todays_knockout_fixtures(date).is_empty(),
            _ => false,
        }
    }
}
