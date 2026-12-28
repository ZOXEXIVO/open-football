use crate::continent::national::world as national_world;
use crate::r#match::MatchResult;
use crate::{AssociationId, MatchRuntime, NationalTeamLevel, SimulatorData};
use chrono::NaiveDate;
use log::error;

pub struct GlobalCompetitionSimulator;

impl GlobalCompetitionSimulator {
    pub fn simulate(data: &mut SimulatorData, games: &mut Vec<MatchResult>) {
        let date = data.date.date();
        data.global_competitions.check_tournament_assembly(
            date,
            &data.continents,
            &data.football_rules,
        );
        Self::simulate_matches(data, date, games);
        data.global_competitions
            .check_phase_transitions(&data.continents);
    }

    fn simulate_matches(data: &mut SimulatorData, date: NaiveDate, games: &mut Vec<MatchResult>) {
        let todays_matches = data.global_competitions.get_todays_matches(date);
        if todays_matches.is_empty() {
            return;
        }

        // Build
        // all of today's squads in one batch: emergencies resolved serially
        // up front, then every squad built in parallel against one shared
        // world-clubs snapshot. Output index lines up with `todays_matches`.
        let fixtures: Vec<(u32, u32, NationalTeamLevel, bool)> = todays_matches
            .iter()
            .map(|f| {
                (
                    f.home_country_id,
                    f.away_country_id,
                    f.level,
                    f.phase.is_knockout(),
                )
            })
            .collect();
        let mut prepared = national_world::NationalSquadBuilder::build_fixture_squads(
            &mut data.continents,
            &fixtures,
            date,
        );

        for (index, _, _, context) in &mut prepared {
            let f = &todays_matches[*index];
            let campaign = data.global_competitions.competition(f);
            context.neutral = !f.home_entitled;
            context.identity = Some(campaign.fixture_id(
                AssociationId::Global,
                &f.phase,
                f.group_idx,
                f.fixture_idx,
            ));
        }
        let engine_results = MatchRuntime::engine_pool().play_squads(prepared);

        for (fixture_idx, raw_result) in engine_results {
            let fixture = &todays_matches[fixture_idx];
            let score = raw_result.score.as_ref().expect("match should have score");
            let home_score = score.home_team.get();
            let away_score = score.away_team.get();

            let Ok(penalty_winner) = fixture.phase.penalty_winner(
                score,
                fixture.home_country_id,
                fixture.away_country_id,
            ) else {
                error!("Unresolved global fixture {fixture:?} on {date}, invalid shootout");
                continue;
            };
            data.global_competitions
                .record_result(fixture, home_score, away_score, penalty_winner);
            let tournament = data.global_competitions.competition(fixture);
            let label = tournament.short_name();
            let full_name = &tournament.config.name;

            let match_result = national_world::GlobalTournamentMatch::apply(
                &mut data.continents,
                fixture,
                &raw_result,
                date,
                label,
                full_name,
            );

            // The daily fixture stream also drives observations and history.
            // Include the finals as well as their continental qualifiers.
            data.match_store
                .push(match_result.copy_without_data_positions(), date);
            games.push(match_result);
        }
    }
}
