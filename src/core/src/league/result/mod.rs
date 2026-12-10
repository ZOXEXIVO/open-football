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

use crate::league::LeagueTableResult;
use crate::r#match::MatchResult;
use crate::r#match::TeamScore;
use crate::world::SimulatorData;
use crate::{MatchHistoryItem, SimulationResult};
use chrono::{NaiveDateTime, NaiveTime};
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

    pub fn process(self, data: &mut SimulatorData, result: &mut SimulationResult) {
        if let Some(match_results) = self.match_results {
            for mut match_result in match_results {
                if Self::process_match_results(&mut match_result, data) {
                    result.match_results.push(match_result);
                }
            }
        }
    }

    /// Country-local entry point. Same per-match pipeline as `process`,
    /// but driven through a `CountryProcessCtx` so it can run inside
    /// `Country::simulate` (Phase A) without `&mut SimulatorData`. The
    /// processed match results are pushed onto `out_match_results`; the
    /// simulator's serial Phase C drains them into
    /// `SimulationResult.match_results` after the parallel pass joins.
    pub fn process_local(
        self,
        ctx: &mut CountryProcessCtx<'_>,
        out_match_results: &mut Vec<MatchResult>,
    ) {
        if let Some(match_results) = self.match_results {
            for mut match_result in match_results {
                if Self::process_match_results(&mut match_result, ctx) {
                    out_match_results.push(match_result);
                }
            }
        }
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
                .update_match_result(&result.id, &result.score);
            league.schedule.kickoff_of(&result.id).map(|at| at.time())
        });
        let match_id: Arc<str> = Arc::from(result.id.as_str());
        let home_team_id = result.score.home_team.team_id;
        let away_team_id = result.score.away_team.team_id;

        Self::credit_home_gate(result, data, update, home_team_id);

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

    /// Credit a home match against the club's matchday counter so the monthly
    /// finance pass can scale the gate by actual fixtures rather than a
    /// hardcoded `* 2`. Friendlies don't draw paying crowds for the model, so
    /// they're skipped.
    fn credit_home_gate<D: data_access::LeagueProcessAccess>(
        result: &MatchResult,
        data: &mut D,
        update: bool,
        home_team_id: u32,
    ) {
        if update || result.friendly {
            return;
        }
        let home_club_id = data.team(home_team_id).map(|t| t.club_id);
        if let Some(club_id) = home_club_id
            && let Some(home_club) = data.club_mut(club_id)
        {
            home_club.finance.record_home_match();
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
        item.lineups_applied = details.is_some();
        item
    }
}
