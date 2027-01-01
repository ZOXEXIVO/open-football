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

use crate::competitions::rules::FootballRules;
use chrono::{Datelike, NaiveDate};
use log::error;
use log::info;
use std::cmp::Reverse;

use super::lookups::WorldCountryLookup;
use super::squad::NationalSquadBuilder;
use super::stats::{
    InternationalAppearances, InternationalMatchContext, WorldCountrySchedule, WorldElo,
    WorldInternationalStats,
};
use crate::continent::Continent;
use crate::continent::national::finals::FinalsCalendar;
use crate::continent::national::{NationalCompetitionFixture, NationalTeamCompetition};
use crate::r#match::MatchResultRaw;
use crate::r#match::{MatchResult, SquadFixture};
use crate::utils::SimulationProfiler;
use crate::{AssociationId, MatchRuntime, NationalTeamLevel};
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
    pub fn simulate(
        continents: &mut [Continent],
        date: NaiveDate,
        global: &[NationalTeamCompetition],
        rules: &FootballRules,
    ) -> Vec<MatchResult> {
        Self::advance_competition_cycles(continents, date, rules);

        let stamped = Self::collect_todays_fixtures(continents, date);

        if stamped.is_empty() {
            Self::run_phase_transitions(continents, global);
            return Vec::new();
        }

        let prepared = SimulationProfiler::phase("Prepare national squads", 1, || {
            Self::build_squads(continents, &stamped, date)
        });
        let engine_results =
            SimulationProfiler::phase("Dispatch international fixtures", 1, || {
                MatchRuntime::engine_pool().play_squads(prepared)
            });

        let results = SimulationProfiler::phase_scope("Collect international results", 1);
        let mut collected: Vec<MatchResult> = Vec::with_capacity(engine_results.len());
        for (stamp_idx, raw) in engine_results {
            if let Some(match_result) =
                Self::apply_match_outcome(continents, &stamped[stamp_idx], raw, date)
            {
                collected.push(match_result);
            }
        }
        drop(results);

        Self::run_phase_transitions(continents, global);
        collected
    }

    /// Geographic storage determines where to find a side. Only football
    /// affiliation determines the confederation it can represent.
    fn advance_competition_cycles(
        continents: &mut [Continent],
        date: NaiveDate,
        rules: &FootballRules,
    ) {
        if (date.month(), date.day()) != (9, 1) {
            return;
        }
        let mut countries: Vec<_> = continents
            .iter()
            .flat_map(|continent| {
                continent.countries.iter().map(|country| {
                    (
                        rules.confederation(country.id).unwrap_or(continent.id),
                        Reverse(country.reputation),
                        country.id,
                    )
                })
            })
            .collect();
        countries.sort_unstable();
        for continent in continents {
            let sorted_ids: Vec<_> = countries
                .iter()
                .filter(|(zone, _, _)| *zone == continent.id)
                .map(|&(_, _, id)| id)
                .collect();
            continent.national_team_competitions.check_new_cycles(
                date,
                &sorted_ids,
                continent.id,
                rules,
            );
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
        let mut prepared = NationalSquadBuilder::build_fixture_squads(continents, &fixtures, date);
        for (index, _, _, context) in &mut prepared {
            let stamp = &stamped[*index];
            let continent = &continents[stamp.continent_idx];
            let f = &stamp.fixture;
            context.neutral = !f.home_entitled;
            let campaign = &continent.national_team_competitions.competitions[f.competition_idx];
            context.identity = Some(campaign.fixture_id(
                AssociationId::Confederation(continent.id),
                &f.phase,
                f.group_idx,
                f.fixture_idx,
            ));
        }
        prepared
    }

    /// Drain phase transitions for each continent. Runs after fixture
    /// processing so a knockout completed today is correctly advanced.
    fn run_phase_transitions(continents: &mut [Continent], global: &[NationalTeamCompetition]) {
        for continent in continents.iter_mut() {
            continent
                .national_team_competitions
                .check_qualifying(continent.id);
        }
        // Commit each successful draw before collecting the next set of
        // bookings, including a second competition becoming ready today.
        for ci in 0..continents.len() {
            for index in 0..continents[ci].national_team_competitions.competitions.len() {
                let comp = &continents[ci].national_team_competitions.competitions[index];
                if comp.ready_for_draw() {
                    let booked =
                        FinalsCalendar::bookings(comp.config.team_level, continents, global);
                    continents[ci].national_team_competitions.competitions[index]
                        .advance_finals(&booked);
                }
            }
        }
    }

    /// Apply a single match's outcome: record into the source continent's
    /// competition state, fan stats/Elo/schedule out across the world, and
    /// produce the MatchResult for the global match store.
    fn apply_match_outcome(
        continents: &mut [Continent],
        stamp: &StampedFixture,
        mut raw: MatchResultRaw,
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

        let Ok(penalty_winner) =
            fixture
                .phase
                .penalty_winner(&score, home_country_id, away_country_id)
        else {
            error!("Unresolved international fixture {fixture:?} on {date}, invalid shootout");
            return None;
        };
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
            &mut raw,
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
    pub(super) fn apply_match_effects(
        continents: &mut [Continent],
        raw: &mut MatchResultRaw,
        date: NaiveDate,
        level: NationalTeamLevel,
        home_country_id: u32,
        away_country_id: u32,
        home_score: u8,
        away_score: u8,
        comp_full_name: &str,
        match_id: &str,
    ) {
        for (country_id, sheet) in [
            (home_country_id, &mut raw.left_team_players),
            (away_country_id, &mut raw.right_team_players),
        ] {
            if let Some(country) = WorldCountryLookup::find(continents, country_id) {
                let team = NationalSquadBuilder::team_for_level(country, level);
                sheet.record_stand_ins(&team.generated_squad);
            }
        }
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
            &InternationalMatchContext::new(date, level, comp_full_name)
                .fixture(match_id)
                .played(raw),
        );
        let home_name = WorldCountryLookup::name(continents, home_country_id);
        let away_name = WorldCountryLookup::name(continents, away_country_id);

        if WorldCountrySchedule::record(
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
        ) {
            WorldElo::apply(
                continents,
                home_country_id,
                away_country_id,
                home_score,
                away_score,
                level,
            );
        }
    }
}
