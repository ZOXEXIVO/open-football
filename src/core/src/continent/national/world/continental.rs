//! Continental qualifier orchestrator.
//!
//! Replaces the old per-continent simulation pass. Walks every
//! continent's `national_team_competitions`, plays today's fixtures
//! through the engine pool, and fans the post-match writes (caps,
//! goals, reputation, Elo, schedule, MatchResult) out across the
//! entire world via the helpers in [`super::stats`].
//!
//! Lifted out of the parallel continent phase because squad
//! construction needs read access to clubs in every continent —
//! something a continent-local pass cannot provide.

use crate::r#match::Score;
use chrono::NaiveDate;
use log::info;
use std::cmp::Reverse;

use super::lookups::WorldCountryLookup;
use super::squad::NationalSquadBuilder;
use super::stats::{
    InternationalAppearances, InternationalMatchContext, WorldCountrySchedule, WorldElo,
    WorldInternationalStats,
};
use crate::continent::Continent;
use crate::continent::national::NationalCompetitionFixture;
use crate::r#match::MatchResultRaw;
use crate::r#match::{MatchResult, SquadFixture};
use crate::utils::PerformanceProfiler;
use crate::{
    HappinessEventCause, HappinessEventContext, HappinessEventScope, HappinessEventSeverity,
    HappinessEventType, MatchRuntime, NationalTeamEventContext, NationalTeamEventKind,
    NationalTeamLevel, PlayerStatusType,
};
use rayon::prelude::*;

/// Pair a continent index with one of its national-competition
/// fixtures so the orchestrator can fan match results back to the
/// right continent's competition tracker after engine play.
struct StampedFixture {
    continent_idx: usize,
    fixture: NationalCompetitionFixture,
}

/// World-aware national-competition orchestrator.
///
/// * fixture collection walks every continent
/// * squad building uses world-wide club visibility
/// * stats / Elo / schedule writes fan out to every continent
/// * MatchResults are stashed via a single helper that uses the
///   `"international"` league slug so the match-detail page can find them
///
/// The same [`WorldInternationalStats::apply_for_level`], [`WorldElo::apply`]
/// and [`WorldCountrySchedule::record`] helpers are reused by
/// [`super::tournament::GlobalTournamentMatch::apply`] so World Cup
/// matches see exactly the same downstream side effects as continental
/// qualifiers.
pub struct WorldNationalCompetitions;

impl WorldNationalCompetitions {
    /// Simulate every continent's national-team fixtures due today.
    pub fn simulate(continents: &mut [Continent], date: NaiveDate) -> Vec<MatchResult> {
        Self::advance_competition_cycles(continents, date);

        // Who had already been crowned before today. Compared against
        // the same set afterwards so a tournament is reported on the
        // one day it concludes rather than on every day it stays
        // concluded.
        let crowned_before = Self::crowned(continents);

        let stamped = Self::collect_todays_fixtures(continents, date);

        if stamped.is_empty() {
            Self::run_phase_transitions(continents);
            Self::report_tournament_endings(continents, &crowned_before);
            return Vec::new();
        }

        let prepared = PerformanceProfiler::phase("0b_national_squads", 1, || {
            Self::build_squads(continents, &stamped, date)
        });
        let engine_results = PerformanceProfiler::phase("0c_national_dispatch", 1, || {
            MatchRuntime::engine_pool().play_squads(prepared)
        });

        let results = PerformanceProfiler::phase_scope("0d_national_results", 1);
        let mut collected: Vec<MatchResult> = Vec::with_capacity(engine_results.len());
        for (stamp_idx, raw) in engine_results {
            if let Some(match_result) =
                Self::apply_match_outcome(continents, &stamped[stamp_idx], raw, date)
            {
                collected.push(match_result);
            }
        }
        drop(results);

        Self::run_phase_transitions(continents);
        Self::report_tournament_endings(continents, &crowned_before);
        collected
    }

    /// Every tournament that currently has a champion, as
    /// `(competition id, cycle year)`.
    fn crowned(continents: &[Continent]) -> Vec<(u32, u16)> {
        continents
            .iter()
            .flat_map(|continent| continent.national_team_competitions.competitions.iter())
            .filter(|competition| competition.champion.is_some())
            .map(|competition| (competition.config.id, competition.cycle_year))
            .collect()
    }

    /// Tell the world's dressing rooms that a tournament has ended.
    ///
    /// A World Cup is the one thing that can happen to a footballer
    /// which his club had nothing to do with and every one of its
    /// supporters claims a share of anyway — and until now it left no
    /// trace on any player anywhere. The squads are spread across every
    /// continent (that is the whole reason this phase runs at world
    /// level), so the sweep has to be a world sweep.
    ///
    /// Both halves are emitted. Reporting only the winners would make
    /// the summer a story for one country in thirty-two and silence for
    /// everybody who spent a month getting to a final and losing it.
    fn report_tournament_endings(continents: &mut [Continent], crowned_before: &[(u32, u16)]) {
        let mut champions: Vec<u32> = Vec::new();
        let mut runners_up: Vec<u32> = Vec::new();

        for continent in continents.iter() {
            for competition in continent.national_team_competitions.competitions.iter() {
                let key = (competition.config.id, competition.cycle_year);
                if crowned_before.contains(&key) {
                    continue;
                }
                if let Some((champion, runner_up)) = competition.finalists() {
                    champions.push(champion);
                    runners_up.push(runner_up);
                }
            }
        }

        if champions.is_empty() {
            return;
        }

        continents
            .par_iter_mut()
            .flat_map(|continent| continent.countries.par_iter_mut())
            .for_each(|country| {
                // A player's country is his own, not his club's — which
                // is why this is keyed on the player and not on where
                // the club happens to be.
                for club in country.clubs.iter_mut() {
                    for team in club.teams.iter_mut() {
                        for player in team.players.iter_mut() {
                            // Only men who were actually in the squad.
                            // A tournament is not news about somebody
                            // who watched it at home.
                            if !player.statuses.has(PlayerStatusType::Int) {
                                continue;
                            }

                            let (event, magnitude, kind) = if champions.contains(&player.country_id)
                            {
                                (
                                    HappinessEventType::NationalTeamTriumph,
                                    14.0,
                                    NationalTeamEventKind::NationalTeamRoleGrowing,
                                )
                            } else if runners_up.contains(&player.country_id) {
                                (
                                    HappinessEventType::NationalTeamHeartbreak,
                                    -8.0,
                                    NationalTeamEventKind::NationalTeamRoleGrowing,
                                )
                            } else {
                                continue;
                            };

                            let national = NationalTeamEventContext::new(kind)
                                .with_previous_caps(player.player_attributes.international_apps);
                            let context = HappinessEventContext::new(
                                HappinessEventCause::Other,
                                HappinessEventSeverity::from_magnitude(magnitude),
                                HappinessEventScope::Personal,
                            )
                            .with_national_team_context(national);

                            player
                                .happiness
                                .add_event_with_context(event, magnitude, None, context);
                        }
                    }
                }
            });
    }

    /// Per-continent: refresh competition cycles. Sorts countries by
    /// reputation descending — feeds the qualifying-group draw which uses
    /// pots ordered by national strength.
    fn advance_competition_cycles(continents: &mut [Continent], date: NaiveDate) {
        for continent in continents.iter_mut() {
            let continent_id = continent.id;
            let mut country_ids_by_rep: Vec<(u32, u16)> = continent
                .countries
                .iter()
                .map(|c| (c.id, c.reputation))
                .collect();
            country_ids_by_rep.sort_by_key(|c| Reverse(c.1));
            let sorted_ids: Vec<u32> = country_ids_by_rep.iter().map(|(id, _)| *id).collect();
            continent
                .national_team_competitions
                .check_new_cycles(date, &sorted_ids, continent_id);
        }
    }

    /// Snapshot today's fixtures across every continent into a flat list,
    /// stamped with the originating continent index so results can be
    /// fanned back correctly.
    fn collect_todays_fixtures(continents: &[Continent], date: NaiveDate) -> Vec<StampedFixture> {
        let mut stamped: Vec<StampedFixture> = Vec::new();
        for (idx, continent) in continents.iter().enumerate() {
            for fixture in continent
                .national_team_competitions
                .get_todays_matches(date)
            {
                stamped.push(StampedFixture {
                    continent_idx: idx,
                    fixture,
                });
            }
        }
        stamped
    }

    /// Build home/away MatchSquads for every fixture using world-wide club
    /// visibility. Emergency call-ups are resolved serially up front and
    /// the squads are then built in parallel — see
    /// [`NationalSquadBuilder::build_fixture_squads`]. Fixtures whose squads
    /// can't be built (missing country) are silently skipped. Output index
    /// lines up with `stamped`, so results fan back to the right fixture.
    fn build_squads(
        continents: &mut [Continent],
        stamped: &[StampedFixture],
        date: NaiveDate,
    ) -> Vec<SquadFixture> {
        let fixtures: Vec<(u32, u32, NationalTeamLevel, bool)> = stamped
            .iter()
            .map(|s| {
                (
                    s.fixture.home_country_id,
                    s.fixture.away_country_id,
                    s.fixture.level,
                    s.fixture.phase.is_knockout(),
                )
            })
            .collect();
        NationalSquadBuilder::build_fixture_squads(continents, &fixtures, date)
    }

    /// Drain phase transitions for each continent. Runs after fixture
    /// processing so a knockout completed today is correctly advanced.
    fn run_phase_transitions(continents: &mut [Continent]) {
        for continent in continents.iter_mut() {
            let continent_id = continent.id;
            continent
                .national_team_competitions
                .check_phase_transitions(continent_id);
        }
    }

    /// Apply a single match's outcome: record into the source continent's
    /// competition state, fan stats/Elo/schedule out across the world, and
    /// produce the MatchResult for the global match store.
    /// Apply a single match's outcome: record into the source continent's
    /// competition state, fan stats/Elo/schedule out across the world, and
    /// produce the MatchResult for the global match store.
    fn apply_match_outcome(
        continents: &mut [Continent],
        stamp: &StampedFixture,
        raw: MatchResultRaw,
        date: NaiveDate,
    ) -> Option<MatchResult> {
        let fixture = stamp.fixture.clone();
        let continent_idx = stamp.continent_idx;

        let score = raw.score.as_ref().expect("match should have score").clone();
        let home_score = score.home_team.get();
        let away_score = score.away_team.get();
        let home_country_id = fixture.home_country_id;
        let away_country_id = fixture.away_country_id;
        let level = fixture.level;

        let match_id = format!(
            "{}-{}-{}-{}",
            level.match_id_prefix(),
            date.format("%Y%m%d"),
            home_country_id,
            away_country_id
        );

        let penalty_winner = Self::penalty_winner(continents, &fixture, &score);
        let (label, comp_full_name) = Self::competition_labels(continents, &fixture, continent_idx);

        if let Some(continent) = continents.get_mut(continent_idx) {
            continent.national_team_competitions.record_result(
                &fixture,
                home_score,
                away_score,
                penalty_winner,
            );
        }

        Self::apply_match_effects(
            continents,
            &raw,
            date,
            level,
            home_country_id,
            away_country_id,
            home_score,
            away_score,
            &comp_full_name,
            &match_id,
        );

        let home_name = WorldCountryLookup::name(continents, home_country_id);
        let away_name = WorldCountryLookup::name(continents, away_country_id);

        info!(
            "International match ({}): {} {} - {} {}",
            label, home_name, home_score, away_score, away_name
        );

        Some(MatchResult {
            id: match_id,
            league_id: 0,
            league_slug: "international".to_string(),
            home_team_id: home_country_id,
            away_team_id: away_country_id,
            score,
            details: Some(raw),
            friendly: false,
        })
    }

    /// Knockout draws read the winner straight from the engine-played
    /// shootout. Reputation comparison was wrong: the lower-rep side can
    /// win on penalties, and the engine actually models the kicks.
    fn penalty_winner(
        continents: &[Continent],
        fixture: &NationalCompetitionFixture,
        score: &Score,
    ) -> Option<u32> {
        if !fixture.phase.is_knockout() || score.home_team.get() != score.away_team.get() {
            return None;
        }
        if score.had_shootout() {
            Some(if score.home_shootout > score.away_shootout {
                fixture.home_country_id
            } else if score.away_shootout > score.home_shootout {
                fixture.away_country_id
            } else {
                // Shootout tied — defensive fallback.
                fixture.home_country_id
            })
        } else {
            // No shootout was run (engine didn't recognise this as a
            // knockout, or fixture data was inconsistent). Last-resort
            // reputation-weighted resolution to keep the tournament
            // moving.
            let home_rep = WorldCountryLookup::reputation(continents, fixture.home_country_id);
            let away_rep = WorldCountryLookup::reputation(continents, fixture.away_country_id);
            Some(if home_rep >= away_rep {
                fixture.home_country_id
            } else {
                fixture.away_country_id
            })
        }
    }

    fn competition_labels(
        continents: &[Continent],
        fixture: &NationalCompetitionFixture,
        continent_idx: usize,
    ) -> (String, String) {
        continents
            .get(continent_idx)
            .and_then(|c| {
                c.national_team_competitions
                    .competitions
                    .get(fixture.competition_idx)
            })
            .map(|c| (c.short_name().to_string(), c.config.name.clone()))
            .unwrap_or_else(|| ("INT".to_string(), "International".to_string()))
    }

    /// Fan the match's player-facing effects across every continent: caps
    /// and goals, Elo, and each country's schedule entry.
    #[allow(clippy::too_many_arguments)]
    fn apply_match_effects(
        continents: &mut [Continent],
        raw: &MatchResultRaw,
        date: NaiveDate,
        level: NationalTeamLevel,
        home_country_id: u32,
        away_country_id: u32,
        home_score: u8,
        away_score: u8,
        comp_full_name: &str,
        match_id: &str,
    ) {
        let appearances = InternationalAppearances::collect(
            raw,
            home_country_id,
            away_country_id,
            home_score,
            away_score,
        );

        WorldInternationalStats::apply_for_level(
            continents,
            home_country_id,
            away_country_id,
            &appearances,
            &InternationalMatchContext::new(date, level, comp_full_name).fixture(match_id),
        );
        WorldElo::apply(
            continents,
            home_country_id,
            away_country_id,
            home_score,
            away_score,
        );

        let home_name = WorldCountryLookup::name(continents, home_country_id);
        let away_name = WorldCountryLookup::name(continents, away_country_id);

        WorldCountrySchedule::record(
            continents,
            date,
            home_country_id,
            away_country_id,
            &home_name,
            &away_name,
            home_score,
            away_score,
            comp_full_name,
            match_id,
            level,
        );
    }
}
