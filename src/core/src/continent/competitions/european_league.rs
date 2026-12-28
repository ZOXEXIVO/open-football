use super::group_stage::GroupStageFormat;
use super::league_phase::LeaguePhase;
use super::{
    CompetitionStage, CompetitionTier, ContinentalFixture, ContinentalMatch, ContinentalMatchday,
    GroupTable, KnockoutTie,
};
use crate::Club;
use crate::continent::ContinentalRankings;
use crate::league::simulation::matchday::MatchdayCommitments;
use crate::r#match::{MatchResult, MatchRules};
use chrono::{Datelike, NaiveDate, Weekday};
use log::warn;
use rustc_hash::{FxHashMap, FxHashSet};
use std::collections::{BTreeMap, BTreeSet};
use std::marker::PhantomData;

pub const CHAMPIONS_LEAGUE_SLUG: &str = "champions-league";
pub const EUROPA_LEAGUE_SLUG: &str = "europa-league";
pub const CONFERENCE_LEAGUE_SLUG: &str = "conference-league";

/// The format belongs to an edition, the competition nights to the tier.
pub trait ContinentalProfile {
    const MATCH_WEEKDAYS: &'static [Weekday];
    const PRIZE_POOL: f64;
    const TIER: CompetitionTier;
    const LABEL: &'static str;
}

#[derive(Debug, Clone, Copy, Default)]
pub struct ChampionsProfile;

impl EuropeanLeagueProfile for ChampionsProfile {
    const MATCH_WEEKDAYS: &'static [Weekday] = &[Weekday::Tue, Weekday::Wed];
    const PRIZE_POOL: f64 = 2_000_000_000.0;
    const TIER: CompetitionTier = CompetitionTier::ChampionsLeague;
    const LABEL: &'static str = "Champions League";
}

#[derive(Debug, Clone, Copy, Default)]
pub struct EuropaProfile;

impl EuropeanLeagueProfile for EuropaProfile {
    const MATCH_WEEKDAYS: &'static [Weekday] = &[Weekday::Thu];
    const PRIZE_POOL: f64 = 500_000_000.0;
    const TIER: CompetitionTier = CompetitionTier::EuropaLeague;
    const LABEL: &'static str = "Europa League";
}

#[derive(Debug, Clone, Copy, Default)]
pub struct ConferenceProfile;

impl EuropeanLeagueProfile for ConferenceProfile {
    const MATCH_WEEKDAYS: &'static [Weekday] = &[Weekday::Thu];
    const PRIZE_POOL: f64 = 250_000_000.0;
    const TIER: CompetitionTier = CompetitionTier::ConferenceLeague;
    const LABEL: &'static str = "Conference League";
}

#[derive(Debug, Clone)]
pub struct ContinentalArchive {
    pub settled: bool,
    pub final_date: NaiveDate,
    pub contributions: ContinentalContributions,
    pub year: u16,
    pub profile_version: u16,
    pub champion: u32,
    pub runner_up: u32,
    pub groups: Vec<GroupTable>,
    pub rounds: Vec<(CompetitionStage, Vec<KnockoutTie>)>,
    pub matches: Vec<ContinentalMatch>,
}

#[derive(Debug, Clone, Default)]
pub struct ContinentalContributions {
    pub managers: BTreeSet<(u32, u32)>,
    pub players: BTreeMap<(u32, u32), CupContribution>,
}

#[derive(Debug, Clone, Default)]
pub struct CupContribution {
    pub team_id: u32,
    pub starts: u16,
    pub appearances: u16,
    pub goals: u16,
    pub assists: u16,
    pub minutes: u32,
    pub played_final: bool,
}

impl ContinentalContributions {
    fn record(&mut self, fixture: &ContinentalMatch, result: &MatchResult) {
        let Some(raw) = result.details.as_ref() else {
            return;
        };
        let managers = raw.fixture.map(|f| f.managers).unwrap_or_default();
        for (index, (club, sheet)) in [
            (fixture.home_team, &raw.left_team_players),
            (fixture.away_team, &raw.right_team_players),
        ]
        .into_iter()
        .enumerate()
        {
            if let Some(manager) = managers[index] {
                self.managers.insert((club, manager));
            }
            for id in sheet.main.iter().chain(&sheet.substitutes_used) {
                let Some(stats) = raw.player_stats.get(id) else {
                    continue;
                };
                let record = self.players.entry((club, *id)).or_default();
                record.team_id = sheet.team_id;
                record.appearances += 1;
                record.starts += u16::from(sheet.main.contains(id));
                record.goals += stats.goals;
                record.assists += stats.assists;
                record.minutes += u32::from(stats.minutes_played);
                record.played_final |= fixture.stage == CompetitionStage::Final;
            }
        }
    }
}

pub use ContinentalProfile as EuropeanLeagueProfile;
pub type EuropeanLeague<P> = ContinentalLeague<P>;

#[derive(Debug, Clone)]
pub struct ContinentalLeague<P: ContinentalProfile> {
    pub profile_version: u16,
    pub rules: MatchRules,
    pub qualifying_winners: Vec<(u32, u32)>,
    pub previous_rounds: Vec<(CompetitionStage, Vec<KnockoutTie>)>,
    pub archive: Vec<ContinentalArchive>,
    pub contributions: ContinentalContributions,
    pub draw_error: Option<String>,
    pub participating_clubs: Vec<u32>,
    pub current_stage: CompetitionStage,
    pub groups: Vec<GroupTable>,
    pub knockout_round: Vec<KnockoutTie>,
    pub matches: Vec<ContinentalMatch>,
    pub prize_pool: f64,
    pub season_year: u16,
    profile: PhantomData<P>,
}

pub type ChampionsLeague = EuropeanLeague<ChampionsProfile>;
pub type EuropaLeague = EuropeanLeague<EuropaProfile>;
pub type ConferenceLeague = EuropeanLeague<ConferenceProfile>;

impl<P: EuropeanLeagueProfile> Default for ContinentalLeague<P> {
    fn default() -> Self {
        Self::new()
    }
}

impl<P: EuropeanLeagueProfile> ContinentalLeague<P> {
    pub fn new() -> Self {
        ContinentalLeague {
            rules: MatchRules::modern(),
            profile_version: 1,
            qualifying_winners: Vec::new(),
            previous_rounds: Vec::new(),
            archive: Vec::new(),
            contributions: ContinentalContributions::default(),
            draw_error: None,
            participating_clubs: Vec::new(),
            current_stage: CompetitionStage::NotStarted,
            groups: Vec::new(),
            knockout_round: Vec::new(),
            matches: Vec::new(),
            prize_pool: P::PRIZE_POOL,
            season_year: 0,
            profile: PhantomData,
        }
    }

    pub fn start_qualifying(&mut self, year: u16) {
        if year <= self.season_year {
            return;
        }
        self.season_year = year;
        self.current_stage = CompetitionStage::Qualifying;
        self.qualifying_winners.clear();
        self.contributions = ContinentalContributions::default();
        self.participating_clubs.clear();
        self.matches.clear();
        self.groups.clear();
        self.knockout_round.clear();
        self.previous_rounds.clear();
        self.draw_error = None;
    }

    fn accepts(&mut self, clubs: &[u32], count: usize, year: u16) -> bool {
        if year < self.season_year
            || (year == self.season_year && !self.participating_clubs.is_empty())
        {
            return false;
        }
        let distinct = clubs
            .iter()
            .copied()
            .filter(|&id| id != 0)
            .collect::<FxHashSet<_>>()
            .len();
        if clubs.len() != count || distinct != count {
            self.draw_error = Some(format!(
                "{} {year} needs {count} confirmed clubs, found {distinct} in {} entries",
                P::LABEL,
                clubs.len()
            ));
            return false;
        }
        true
    }

    pub fn conduct_draw(
        &mut self,
        clubs: &[u32],
        _rankings: &ContinentalRankings,
        date: NaiveDate,
    ) -> bool {
        let year = date.year() as u16;
        if !self.accepts(clubs, 32, year) {
            return false;
        }
        self.start_qualifying(year);
        self.draw_error = None;
        self.participating_clubs = clubs.to_vec();
        self.groups = GroupStageFormat::draw_groups(clubs);
        GroupStageFormat::schedule_group_matches(
            &mut self.matches,
            &self.groups,
            year,
            P::MATCH_WEEKDAYS,
        );
        self.current_stage = CompetitionStage::GroupStage;
        true
    }

    pub fn conduct_league_draw(
        &mut self,
        clubs: &[u32],
        associations: &FxHashMap<u32, u32>,
        rankings: &ContinentalRankings,
        date: NaiveDate,
    ) -> bool {
        let year = date.year() as u16;
        if !self.accepts(clubs, 36, year) {
            return false;
        }
        let Some((seeds, matches)) = LeaguePhase::draw::<P>(clubs, associations, rankings, year)
        else {
            self.draw_error = Some(format!(
                "{} {year} has no valid league phase for these associations and pots",
                P::LABEL
            ));
            return false;
        };
        self.start_qualifying(year);
        self.profile_version = self.profile_version.max(2);
        self.draw_error = None;
        self.groups = vec![GroupTable::new(&seeds)];
        self.participating_clubs = seeds;
        self.matches.extend(matches);
        self.current_stage = CompetitionStage::GroupStage;
        true
    }

    pub fn has_matches_today(&self, date: NaiveDate) -> bool {
        self.matches
            .iter()
            .any(|m| m.date == date && m.result.is_none())
    }

    /// Today's ties, built for the continent's single dispatch. Reads the
    /// competition only; [`Self::record_matchday`] applies what is played.
    pub(crate) fn prepare_matchday(
        &self,
        clubs: &FxHashMap<u32, &Club>,
        date: NaiveDate,
        commitments: &MatchdayCommitments,
    ) -> ContinentalMatchday {
        let (todays, matches) = self
            .matches
            .iter()
            .filter(|m| m.date == date && m.result.is_none())
            .filter_map(|tie| {
                let mut game = ContinentalFixture {
                    tier: P::TIER,
                    tie,
                    groups: &self.groups,
                    knockout: &self.knockout_round,
                }
                .build(
                    clubs,
                    date,
                    commitments,
                    self.season_year,
                    &self.matches,
                )?;
                game.fixture.rules = Some(self.rules);
                if let Some(id) = &mut game.fixture.identity {
                    id.edition.profile_version = self.profile_version;
                }
                Some((tie.clone(), game))
            })
            .unzip();
        ContinentalMatchday { todays, matches }
    }

    pub(crate) fn record_matchday(
        &mut self,
        todays: Vec<ContinentalMatch>,
        results: Vec<MatchResult>,
    ) -> Vec<MatchResult> {
        let mut accepted = Vec::new();
        for (cm, result) in todays.into_iter().zip(results) {
            let Some(index) = self.matches.iter().position(|m| {
                m.date == cm.date
                    && m.home_team == cm.home_team
                    && m.away_team == cm.away_team
                    && m.stage == cm.stage
                    && m.result.is_none()
            }) else {
                continue;
            };
            let score = &result.score;
            let goals = (score.home_team.get(), score.away_team.get());
            let kicks = score
                .had_shootout()
                .then_some((score.home_shootout, score.away_shootout));
            if !self.apply_match_result(
                &cm.stage,
                cm.home_team,
                cm.away_team,
                goals.0,
                goals.1,
                kicks,
            ) {
                warn!(
                    "{} {} unresolved {:?} fixture {} vs {}",
                    P::LABEL,
                    self.season_year,
                    cm.stage,
                    cm.home_team,
                    cm.away_team
                );
                continue;
            }
            self.contributions.record(&cm, &result);
            self.matches[index].match_id = result.id.clone();
            self.matches[index].result = Some(goals);
            accepted.push(result);
        }
        if self.current_stage == CompetitionStage::GroupStage && self.stage_complete() {
            self.generate_knockout_fixtures();
        }
        self.maybe_advance_knockout();
        self.archive_final();
        accepted
    }

    pub fn get_club_points(&self, club_id: u32) -> f32 {
        if !self.participating_clubs.contains(&club_id) {
            return 0.0;
        }
        let base = if P::TIER == CompetitionTier::CopaLibertadores {
            9.0
        } else {
            10.0
        };
        let row = self
            .groups
            .iter()
            .flat_map(|group| &group.rows)
            .find(|r| r.team_id == club_id);
        base + row.map_or(0.0, |r| f32::from(r.points) * 2.0)
    }

    pub fn final_result(&self) -> Option<(u32, u32)> {
        KnockoutTie::final_result(&self.current_stage, &self.knockout_round)
    }
}

#[cfg(test)]
mod weekday_tests {
    use super::*;

    fn every_fixture_is_played_on_the_competitions_nights<P: EuropeanLeagueProfile>() {
        for year in [2026, 2027, 2028] {
            let mut comp = EuropeanLeague::<P>::new();
            comp.conduct_draw(
                &(1..=32).collect::<Vec<u32>>(),
                &ContinentalRankings::new(),
                NaiveDate::from_ymd_opt(year, 8, 15).unwrap(),
            );
            comp.generate_knockout_fixtures();

            assert!(!comp.matches.is_empty());
            for m in &comp.matches {
                assert!(
                    P::MATCH_WEEKDAYS.contains(&m.date.weekday()),
                    "{year}: {:?} fixture on a {}",
                    m.stage,
                    m.date.weekday()
                );
            }

            // Each group keeps its night all autumn, and every night the
            // competition uses across the season is actually used.
            for group in &comp.groups {
                let nights: rustc_hash::FxHashSet<Weekday> = comp
                    .matches
                    .iter()
                    .filter(|m| matches!(m.stage, CompetitionStage::GroupStage))
                    .filter(|m| group.rows.iter().any(|r| r.team_id == m.home_team))
                    .map(|m| m.date.weekday())
                    .collect();
                assert_eq!(nights.len(), 1, "{year}: a group moved nights");
            }
            let all_nights: rustc_hash::FxHashSet<Weekday> =
                comp.matches.iter().map(|m| m.date.weekday()).collect();
            assert_eq!(
                all_nights.len(),
                P::MATCH_WEEKDAYS.len(),
                "{year}: the competition uses all of its nights"
            );

            // Both legs of every tie on the competition's nights, the return
            // leg after the first.
            for tie in &comp.knockout_round {
                let leg = |home: u32, away: u32| {
                    comp.matches
                        .iter()
                        .find(|m| {
                            matches!(m.stage, CompetitionStage::RoundOf16)
                                && m.home_team == home
                                && m.away_team == away
                        })
                        .map(|m| m.date)
                        .unwrap()
                };
                assert!(
                    leg(tie.home_team, tie.away_team) < leg(tie.away_team, tie.home_team),
                    "{year}: return leg before the first leg"
                );
            }
        }
    }

    #[test]
    fn european_fixtures_are_played_on_their_competitions_nights() {
        every_fixture_is_played_on_the_competitions_nights::<ChampionsProfile>();
        every_fixture_is_played_on_the_competitions_nights::<EuropaProfile>();
        every_fixture_is_played_on_the_competitions_nights::<ConferenceProfile>();
    }
}
