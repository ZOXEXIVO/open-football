use super::{
    CompetitionStage, CompetitionTier, ContinentalFixture, ContinentalMatch, ContinentalMatchday,
    ContinentalMatchweek, GroupTable, KnockoutTie,
};
use crate::Club;
use crate::continent::ContinentalRankings;
use crate::league::Season;
use crate::league::simulation::matchday::MatchdayCommitments;
use crate::r#match::{Match, MatchResult};
use chrono::{Datelike, NaiveDate, Weekday};
use log::{debug, info};
use rustc_hash::FxHashMap;
use std::marker::PhantomData;

pub const CHAMPIONS_LEAGUE_SLUG: &str = "champions-league";
pub const EUROPA_LEAGUE_SLUG: &str = "europa-league";
pub const CONFERENCE_LEAGUE_SLUG: &str = "conference-league";

/// The three European club competitions share one format: 32 clubs in
/// eight groups of four, six group matchdays, then a two-leg round of
/// 16. They differ only in their match night, prize pool, tier and
/// labels, so those live in a profile and the format is implemented once.
pub trait EuropeanLeagueProfile {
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
pub struct EuropeanLeague<P: EuropeanLeagueProfile> {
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

impl<P: EuropeanLeagueProfile> Default for EuropeanLeague<P> {
    fn default() -> Self {
        Self::new()
    }
}

impl<P: EuropeanLeagueProfile> EuropeanLeague<P> {
    pub fn new() -> Self {
        EuropeanLeague {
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

    /// Conduct draw: seed clubs into groups of 4, generate fixtures.
    pub fn conduct_draw(
        &mut self,
        clubs: &[u32],
        _rankings: &ContinentalRankings,
        date: NaiveDate,
    ) {
        if clubs.len() < 8 {
            debug!("{}: not enough clubs ({}) for draw", P::LABEL, clubs.len());
            return;
        }

        let count = clubs.len().min(32);
        self.participating_clubs = clubs[..count].to_vec();
        self.season_year = date.year() as u16;

        let num_groups = (count / 4).clamp(1, 8);
        self.groups = (0..num_groups)
            .map(|g| {
                let team_ids: Vec<u32> = (0..4)
                    .filter_map(|i| {
                        let idx = g + i * num_groups;
                        self.participating_clubs.get(idx).copied()
                    })
                    .collect();
                GroupTable::new(&team_ids)
            })
            .collect();

        self.matches.clear();
        let season = Season::new(self.season_year);

        for (group_idx, group) in self.groups.iter().enumerate() {
            let teams: Vec<u32> = group.rows.iter().map(|r| r.team_id).collect();
            if teams.len() < 4 {
                continue;
            }

            // Round-robin: 6 matches per group (each pair plays home & away)
            let fixtures = [
                (0, 1, 2, 3, 0), // MD1: 0v1, 2v3
                (2, 0, 3, 1, 1), // MD2: 2v0, 3v1
                (0, 3, 1, 2, 2), // MD3: 0v3, 1v2
                (3, 0, 2, 1, 3), // MD4: 3v0, 2v1 (reverse)
                (1, 0, 3, 2, 4), // MD5: 1v0, 3v2
                (0, 2, 1, 3, 5), // MD6: 0v2, 1v3
            ];

            for (h1, a1, h2, a2, md) in fixtures {
                self.matches.push(ContinentalMatch {
                    home_team: teams[h1],
                    away_team: teams[a1],
                    date: ContinentalMatchweek::day(
                        &season,
                        ContinentalMatchweek::LEAGUE_PHASE[md],
                        P::MATCH_WEEKDAYS,
                        group_idx,
                    ),
                    stage: CompetitionStage::GroupStage,
                    match_id: String::new(),
                    result: None,
                });
                self.matches.push(ContinentalMatch {
                    home_team: teams[h2],
                    away_team: teams[a2],
                    date: ContinentalMatchweek::day(
                        &season,
                        ContinentalMatchweek::LEAGUE_PHASE[md],
                        P::MATCH_WEEKDAYS,
                        group_idx,
                    ),
                    stage: CompetitionStage::GroupStage,
                    match_id: String::new(),
                    result: None,
                });
            }
        }

        self.current_stage = CompetitionStage::GroupStage;
    }

    /// Generate knockout round fixtures after group stage completes.
    pub fn generate_knockout_fixtures(&mut self) {
        let mut winners = Vec::new();
        let mut runners_up = Vec::new();

        for group in &self.groups {
            if group.rows.len() >= 2 {
                let (w, r) = group.qualifiers();
                winners.push(w);
                runners_up.push(r);
            }
        }

        // Draw: winner i vs runner-up (i+1) % n.
        self.knockout_round.clear();
        let num_ties = winners.len().min(runners_up.len());
        for (i, &winner) in winners.iter().enumerate().take(num_ties) {
            let r_idx = (i + 1) % runners_up.len();
            self.knockout_round
                .push(KnockoutTie::new(winner, runners_up[r_idx]));
        }

        let season = Season::new(self.season_year);

        for (i, tie) in self.knockout_round.iter().enumerate() {
            let leg1_date = ContinentalMatchweek::leg(
                &season,
                &ContinentalMatchweek::ROUND_OF_16_FIRST_LEGS,
                P::MATCH_WEEKDAYS,
                i,
            );
            let leg2_date = ContinentalMatchweek::leg(
                &season,
                &ContinentalMatchweek::ROUND_OF_16_SECOND_LEGS,
                P::MATCH_WEEKDAYS,
                i,
            );

            self.matches.push(ContinentalMatch {
                home_team: tie.home_team,
                away_team: tie.away_team,
                date: leg1_date,
                stage: CompetitionStage::RoundOf16,
                match_id: String::new(),
                result: None,
            });
            self.matches.push(ContinentalMatch {
                home_team: tie.away_team,
                away_team: tie.home_team,
                date: leg2_date,
                stage: CompetitionStage::RoundOf16,
                match_id: String::new(),
                result: None,
            });
        }

        self.current_stage = CompetitionStage::RoundOf16;

        info!(
            "{} R16: {} ties, {} matches scheduled",
            P::LABEL,
            self.knockout_round.len(),
            self.knockout_round.len() * 2
        );
    }

    pub fn has_matches_today(&self, date: NaiveDate) -> bool {
        self.matches.iter().any(|m| m.date == date)
    }

    /// Today's ties, built for the continent's single dispatch. Reads the
    /// competition only; [`Self::record_matchday`] applies what is played.
    pub(crate) fn prepare_matchday(
        &self,
        clubs: &FxHashMap<u32, &Club>,
        date: NaiveDate,
        commitments: &MatchdayCommitments,
    ) -> ContinentalMatchday {
        let todays_matches: Vec<ContinentalMatch> = self
            .matches
            .iter()
            .filter(|m| m.date == date)
            .cloned()
            .collect();

        let engine_matches: Vec<Match> = todays_matches
            .iter()
            .filter_map(|tie| {
                ContinentalFixture {
                    tier: P::TIER,
                    tie,
                    groups: &self.groups,
                    knockout: &self.knockout_round,
                }
                .build(clubs, date, commitments)
            })
            .collect();

        ContinentalMatchday {
            todays: todays_matches,
            matches: engine_matches,
        }
    }

    /// Apply the results of the ties [`Self::prepare_matchday`] built, in
    /// the order it built them.
    pub(crate) fn record_matchday(
        &mut self,
        todays_matches: Vec<ContinentalMatch>,
        results: Vec<MatchResult>,
    ) -> Vec<MatchResult> {
        for (cm, result) in todays_matches.iter().zip(results.iter()) {
            let home_goals = result.score.home_team.get();
            let away_goals = result.score.away_team.get();
            if let Some(m) = self.matches.iter_mut().find(|m| {
                m.date == cm.date && m.home_team == cm.home_team && m.away_team == cm.away_team
            }) {
                m.match_id = result.id.clone();
                m.result = Some((home_goals, away_goals));
            }
        }

        for (cm, result) in todays_matches.iter().zip(results.iter()) {
            let home_goals = result.score.home_team.get();
            let away_goals = result.score.away_team.get();

            match cm.stage {
                CompetitionStage::GroupStage => {
                    for group in &mut self.groups {
                        let has_home = group.rows.iter().any(|r| r.team_id == cm.home_team);
                        let has_away = group.rows.iter().any(|r| r.team_id == cm.away_team);
                        if has_home && has_away {
                            group.update(cm.home_team, cm.away_team, home_goals, away_goals);
                            break;
                        }
                    }
                }
                CompetitionStage::RoundOf16
                | CompetitionStage::QuarterFinals
                | CompetitionStage::SemiFinals => {
                    let shootout = if result.score.had_shootout() {
                        Some((result.score.home_shootout, result.score.away_shootout))
                    } else {
                        None
                    };
                    for tie in &mut self.knockout_round {
                        if tie.home_team == cm.home_team && tie.away_team == cm.away_team {
                            if tie.leg1_score.is_none() {
                                tie.record_leg1(home_goals, away_goals);
                            }
                        } else if tie.home_team == cm.away_team
                            && tie.away_team == cm.home_team
                            && tie.leg2_score.is_none()
                        {
                            tie.record_leg2_with_shootout(home_goals, away_goals, shootout);
                        }
                    }
                }
                _ => {}
            }

            debug!(
                "{}: {} {} - {} {} ({:?})",
                P::LABEL,
                cm.home_team,
                home_goals,
                away_goals,
                cm.away_team,
                cm.stage
            );
        }

        let group_stage_complete = matches!(self.current_stage, CompetitionStage::GroupStage)
            && self
                .groups
                .iter()
                .all(|g| g.rows.iter().all(|r| r.played >= 6));

        if group_stage_complete {
            info!("{} group stage complete -- generating R16 draw", P::LABEL);
            self.generate_knockout_fixtures();
        }

        results
    }

    pub fn get_club_points(&self, club_id: u32) -> f32 {
        if !self.participating_clubs.contains(&club_id) {
            return 0.0;
        }

        for group in &self.groups {
            if let Some(row) = group.rows.iter().find(|r| r.team_id == club_id) {
                return 10.0 + row.points as f32 * 2.0;
            }
        }

        10.0
    }

    /// Final-result accessor used by the season-end happiness pipeline to
    /// fire `TrophyWon` / `CupFinalDefeat`. Returns `(winner, loser)` once
    /// the Final has been resolved (single knockout tie at `Final` stage
    /// with a winner recorded). Returns `None` until the bracket actually
    /// reaches a resolved Final — today the engine doesn't schedule
    /// continental finals, so this is forward-compat plumbing for when
    /// the QF/SF/Final advancement is wired.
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
