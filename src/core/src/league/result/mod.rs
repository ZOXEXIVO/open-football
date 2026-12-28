mod cup_showcase;
pub mod data_access;
mod match_events;
mod physical;
mod types;

#[cfg(test)]
pub(crate) mod appearances;

pub use data_access::{
    ClubProcessCtx, CountryProcessCtx, DeferredContractInteraction, DeferredGlobalOps,
    LeagueProcessAccess, StagedClubOps, WorldSnapshot,
};

pub use types::*;

use crate::club::board::{LongTermGoal, SupporterResult};
use crate::league::LeagueTableResult;
use crate::r#match::CompetitionKind;
use crate::r#match::MatchResult;
use crate::r#match::TeamScore;
use crate::world::SimulatorData;
use crate::{MatchHistoryItem, SimulationResult};
use chrono::{NaiveDate, NaiveDateTime, NaiveTime};
use std::sync::Arc;

/// Which half of a fixture a history entry is written for.
#[derive(Clone, Copy)]
enum FixtureSide {
    Home,
    Away,
}

pub struct LeagueResult {
    pub league_id: u32,
    pub table_result: LeagueTableResult,
    pub match_results: Option<Vec<MatchResult>>,
    pub new_season_started: bool,
}

impl LeagueResult {
    pub fn new(league_id: u32, table_result: LeagueTableResult) -> Self {
        LeagueResult {
            league_id,
            table_result,
            match_results: None,
            new_season_started: false,
        }
    }

    pub fn with_match_result(
        league_id: u32,
        table_result: LeagueTableResult,
        match_results: Vec<MatchResult>,
    ) -> Self {
        LeagueResult {
            league_id,
            table_result,
            match_results: Some(match_results),
            new_season_started: false,
        }
    }

    pub fn process(mut self, data: &mut SimulatorData, result: &mut SimulationResult) {
        if let Some(matches) = self.take_processed(data) {
            result.match_results.extend(matches);
        }
    }

    pub fn process_local(
        mut self,
        ctx: &mut CountryProcessCtx<'_>,
        out_match_results: &mut Vec<MatchResult>,
    ) {
        if let Some(matches) = self.take_processed(ctx) {
            out_match_results.extend(matches);
        }
    }

    /// Keep season flags on the league and forward its original fixture buffer.
    /// Later corrections need to see earlier fixtures in the same batch.
    pub(crate) fn take_processed<D: LeagueProcessAccess>(
        &mut self,
        data: &mut D,
    ) -> Option<Vec<MatchResult>> {
        let mut matches = self.match_results.take()?;
        matches.retain_mut(|fixture| Self::process_match_results(fixture, data));
        Some(matches)
    }

    /// Process a cup match result (Champions League, etc.) through the stat pipeline.
    /// Called from continental competition processing.
    pub fn process_cup_match(result: &mut MatchResult, data: &mut SimulatorData) {
        Self::process_match_results(result, data);
    }

    fn process_match_results<D: data_access::LeagueProcessAccess>(
        result: &mut MatchResult,
        data: &mut D,
    ) -> bool {
        let previous = data
            .team(result.home_team_id)
            .and_then(|team| team.match_history.fixture(&result.id, result.league_id));
        if previous.is_some_and(|row| row.lineups_applied) {
            Self::refresh_performances(result, data);
            return false;
        }
        if previous.is_some() && result.details.is_none() {
            return false;
        }
        let update = previous.is_some();
        Self::record_fixture(result, data, update);
        Self::process_match_events(result, data);
        true
    }

    fn refresh_performances<D: data_access::LeagueProcessAccess>(
        result: &MatchResult,
        data: &mut D,
    ) {
        let Some(raw) = &result.details else { return };
        for side in [&raw.left_team_players, &raw.right_team_players] {
            for id in side.main.iter().chain(&side.substitutes_used) {
                if let Some(line) = raw.player_stats.get(id)
                    && let Some(player) = data.player_mut(*id)
                {
                    player.revise_club_performance(&result.id, &result.league_slug, line, raw);
                }
            }
        }
    }

    fn record_fixture<D: data_access::LeagueProcessAccess>(
        result: &MatchResult,
        data: &mut D,
        update: bool,
    ) {
        let today = data.date();
        let now = result
            .details
            .as_ref()
            .and_then(|d| d.fixture)
            .map_or(today, |f| f.date.and_time(today.time()));

        // Update league schedule (skip for friendlies without a league).
        let kickoff = data.league_mut(result.league_id).and_then(|league| {
            league
                .schedule
                .record_and_get_kickoff(&result.id, &result.score)
                .map(|at| at.time())
        });
        let match_id: Arc<str> = Arc::from(result.id.as_str());
        let home_team_id = result.score.home_team.team_id;
        let away_team_id = result.score.away_team.team_id;

        Self::observe_club_results(result, data, update, now.date());

        let home_item = Self::history_item(
            result,
            now,
            FixtureSide::Home,
            Arc::clone(&match_id),
            kickoff,
        );
        let home_team = data
            .team_mut(home_team_id)
            .unwrap_or_else(|| panic!("home team not found: {}", home_team_id));
        home_team.match_history.record_result(home_item, update);

        let away_item = Self::history_item(result, now, FixtureSide::Away, match_id, kickoff);
        let away_team = data
            .team_mut(away_team_id)
            .unwrap_or_else(|| panic!("away team not found: {}", away_team_id));
        away_team.match_history.record_result(away_item, update);
    }

    /// Fixture history owns replay detection. A late lineup can add its
    /// performance sample, while the crowd and supporter story are posted once.
    fn observe_club_results<D: data_access::LeagueProcessAccess>(
        result: &MatchResult,
        data: &mut D,
        update: bool,
        date: NaiveDate,
    ) {
        if result.friendly {
            return;
        }
        let fixture = result.details.as_ref().and_then(|d| d.fixture);
        for home in [true, false] {
            let (own, other) = if home {
                (result.home_team_id, result.away_team_id)
            } else {
                (result.away_team_id, result.home_team_id)
            };
            let Some(team) = data.team(own) else { continue };
            let id = team.club_id;
            let Some(opponent) = data.team(other) else {
                continue;
            };
            let rival = opponent.club_id;
            let strength = opponent.reputation.overall_score();
            let Some(club) = data.club_mut(id) else {
                continue;
            };
            let Some(main) = club.teams.main().filter(|t| t.id == own) else {
                continue;
            };
            let reputation = main.reputation.overall_score();
            club.board.style.observe(main, result, date, strength);
            if update {
                continue;
            }
            if home && !fixture.is_some_and(|f| f.neutral) {
                club.finance.record_home_match();
                if let Some(f) = fixture {
                    let ordinary = f.rivalry < 0.6
                        && matches!(f.competition, CompetitionKind::League)
                        && !f.knockout;
                    club.board.gates.record(
                        date,
                        club.facilities.capacity_or_estimate(reputation),
                        f.demand.unwrap_or(f.gate),
                        ordinary,
                    );
                }
            }
            if let Some(f) = fixture {
                let contentious = result
                    .details
                    .as_ref()
                    .is_some_and(|raw| raw.player_stats.values().any(|stats| stats.red_cards > 0));
                if f.importance >= 0.8 || f.knockout || contentious {
                    let intensity = if contentious {
                        f.importance.max(0.7)
                    } else {
                        f.importance
                    };
                    club.board.rivalries.contest(rival, date, intensity);
                }
                club.board.pressure.fixture(
                    f,
                    SupporterResult {
                        home,
                        strength_gap: reputation - strength,
                        result: i8::from(result.score.won_by(own))
                            - i8::from(result.score.won_by(other)),
                        cup_ambition: club.board.vision.long_term_goal
                            == Some(LongTermGoal::WinDomesticCup),
                    },
                );
            }
        }
    }

    /// The history entry this side writes for the fixture. The opponent id,
    /// scoreline, shape and lineup are all read from the same result, so the
    /// home and away entries cannot drift apart.
    fn history_item(
        result: &MatchResult,
        now: NaiveDateTime,
        side: FixtureSide,
        match_id: Arc<str>,
        kickoff: Option<NaiveTime>,
    ) -> MatchHistoryItem {
        let details = result.details.as_ref();
        let (is_home, opponent_team_id, own_score, other_score, lineup, tactic) = match side {
            FixtureSide::Home => (
                true,
                result.score.away_team.team_id,
                TeamScore::from(&result.score.home_team),
                TeamScore::from(&result.score.away_team),
                details.map(|d| &d.left_team_players),
                details.map(|d| {
                    (
                        d.starting_home_tactic,
                        d.final_home_tactic,
                        d.coach_home.first_shape_change_minute(),
                    )
                }),
            ),
            FixtureSide::Away => (
                false,
                result.score.home_team.team_id,
                TeamScore::from(&result.score.away_team),
                TeamScore::from(&result.score.home_team),
                details.map(|d| &d.right_team_players),
                details.map(|d| {
                    (
                        d.starting_away_tactic,
                        d.final_away_tactic,
                        d.coach_away.first_shape_change_minute(),
                    )
                }),
            ),
        };

        let starting_eleven = lineup.map_or_else(Vec::new, |l| l.starter_slots.clone());
        let substitutes_used = lineup.map_or_else(Vec::new, |l| l.substitutes_used.clone());
        let mut item = MatchHistoryItem::new(now, opponent_team_id, (own_score, other_score))
            .with_venue(is_home)
            .with_tactic(tactic.and_then(|(_, final_tactic, _)| final_tactic))
            .with_starting_eleven(starting_eleven)
            .with_substitutes_used(substitutes_used)
            .with_fixture(match_id, result.league_id, kickoff);

        if let Some((starting_tactic, final_tactic, change_minute)) = tactic {
            item = item.with_tactic_summary(starting_tactic, final_tactic, change_minute);
        }
        if let Some(raw) = details {
            let team = if is_home {
                result.score.home_team.team_id
            } else {
                result.score.away_team.team_id
            };
            item.stints = raw
                .participation
                .stints
                .iter()
                .filter(|s| s.team_id == team)
                .copied()
                .collect();
        }
        item.lineups_applied = details.is_some();
        item
    }
}
