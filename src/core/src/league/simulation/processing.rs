use crate::Club;
use crate::context::GlobalContext;
use crate::league::LeagueTableRow;
use crate::league::awards::CandidateAggregate;
use crate::league::awards::{
    AwardAggregator, MonthlyAwardSelector, SeasonAwardSelector, SeasonAwardsSnapshot,
    TeamOfTheWeekSelector,
};
use crate::league::{FFPSanction, League, LeaguePlayoff, LeagueSettlement, PlayoffStage};
use crate::r#match::MatchResult;
use crate::utils::DateUtils;
use chrono::Duration;
use chrono::NaiveDate;
use log::debug;
use rustc_hash::FxHashMap;
use std::cmp::Ordering;

#[cfg(test)]
mod tests;

/// Final-table outcomes used by the season awards: winner, top four and
/// the relegated finishers.
struct SeasonFinishOutcome {
    champion_team_id: Option<u32>,
    top_four: Vec<u32>,
    relegated: Vec<u32>,
}

impl SeasonFinishOutcome {
    fn from_table(rows: &[LeagueTableRow], relegation_spots: usize) -> Self {
        let mut champion_team_id: Option<u32> = None;
        let mut top_four: Vec<u32> = Vec::new();
        let mut relegated: Vec<u32> = Vec::new();
        let row_count = rows.len();
        for (idx, row) in rows.iter().enumerate() {
            if idx == 0 {
                champion_team_id = Some(row.team_id);
            }
            if idx < 4 {
                top_four.push(row.team_id);
            }
            if idx >= row_count.saturating_sub(relegation_spots) {
                relegated.push(row.team_id);
            }
        }
        SeasonFinishOutcome {
            champion_team_id,
            top_four,
            relegated,
        }
    }

    fn team_finish_mul(&self, team_id: Option<u32>) -> f32 {
        match team_id {
            Some(t) if Some(t) == self.champion_team_id => 1.10,
            Some(t) if self.top_four.contains(&t) => 1.05,
            Some(t) if self.relegated.contains(&t) => 0.90,
            _ => 1.0,
        }
    }
}

/// Scores a season-award candidate list, applying the appearance gate and
/// the team-finish / weekly-award multipliers.
struct SeasonAwardPicker;

impl SeasonAwardPicker {
    #[allow(clippy::too_many_arguments)]
    fn pick(
        scores: &FxHashMap<u32, CandidateAggregate>,
        player_meta: &FxHashMap<u32, (u8, Option<u32>)>,
        league_reputation: u16,
        finish: &SeasonFinishOutcome,
        weekly_awards_for: &dyn Fn(u32) -> u8,
        min_apps: u8,
        eligibility: &dyn Fn(u32) -> bool,
    ) -> Option<u32> {
        scores
            .iter()
            .filter(|(id, agg)| agg.matches_played >= min_apps && eligibility(**id))
            .map(|(id, agg)| {
                let team_finish = finish.team_finish_mul(player_meta.get(id).and_then(|(_, t)| *t));
                let weekly = weekly_awards_for(*id);
                let s = SeasonAwardSelector::score(agg, league_reputation, team_finish, weekly);
                (*id, s, *agg)
            })
            .filter(|(_, s, _)| *s > 0.0)
            .max_by(|(la, sa, aa), (lb, sb, ab)| {
                sa.partial_cmp(sb)
                    .unwrap_or(Ordering::Equal)
                    .then(
                        aa.best_rating
                            .partial_cmp(&ab.best_rating)
                            .unwrap_or(Ordering::Equal),
                    )
                    .then(aa.matches_played.cmp(&ab.matches_played))
                    .then(lb.cmp(la))
            })
            .map(|(id, _, _)| id)
    }

    /// Pick the player and young player of the season from the same scored
    /// candidate set.
    #[allow(clippy::too_many_arguments)]
    fn players_of_season(
        scores: &FxHashMap<u32, CandidateAggregate>,
        player_meta: &FxHashMap<u32, (u8, Option<u32>)>,
        league_reputation: u16,
        finish: &SeasonFinishOutcome,
        weekly_awards_for: &dyn Fn(u32) -> u8,
        min_apps_player: u8,
        min_apps_young: u8,
    ) -> (Option<u32>, Option<u32>) {
        let player_of_season = Self::pick(
            scores,
            player_meta,
            league_reputation,
            finish,
            weekly_awards_for,
            min_apps_player,
            &|_| true,
        );
        let young_player_of_season = Self::pick(
            scores,
            player_meta,
            league_reputation,
            finish,
            weekly_awards_for,
            min_apps_young,
            &|id| {
                player_meta
                    .get(&id)
                    .map(|(age, _)| *age <= 21)
                    .unwrap_or(false)
            },
        );
        (player_of_season, young_player_of_season)
    }
}

impl League {
    pub(crate) fn process_match_day_results(
        &mut self,
        match_results: &[MatchResult],
        clubs: &[Club],
        ctx: &GlobalContext<'_>,
        current_date: NaiveDate,
    ) {
        self.process_match_results(match_results, clubs, ctx);
        if self.deciders.is_empty() {
            self.table.update_from_results(match_results);
        }

        match_results.iter().for_each(|mr| {
            self.schedule.update_match_result(&mr.id, &mr.score);
            self.matches
                .push(mr.copy_without_data_positions(), current_date);
        });

        self.regulations.process_pending_cases(current_date);
        self.schedule_decider(current_date);
        self.update_league_dynamics(match_results, clubs, current_date);
        self.check_milestones_and_events(clubs, current_date);
    }

    fn process_match_results(
        &mut self,
        results: &[MatchResult],
        clubs: &[Club],
        ctx: &GlobalContext<'_>,
    ) {
        for result in results {
            self.statistics.process_match_result(result);
            self.regulations.process_disciplinary_actions(result);

            self.dynamics.update_team_streaks(
                result.score.home_team.team_id,
                result.score.away_team.team_id,
                &result.score,
            );

            self.check_manager_pressure(result, clubs, ctx.simulation.date.date());
        }

        self.statistics.update_player_rankings(self.id, clubs);
    }

    fn check_manager_pressure(
        &self,
        result: &MatchResult,
        _clubs: &[Club],
        _current_date: NaiveDate,
    ) {
        let home_losing_streak = self
            .dynamics
            .get_team_losing_streak(result.score.home_team.team_id);
        if home_losing_streak > 5 {
            debug!(
                "🔴 Manager under severe pressure at team {}",
                result.score.home_team.team_id
            );
        }

        let away_losing_streak = self
            .dynamics
            .get_team_losing_streak(result.score.away_team.team_id);
        if away_losing_streak > 5 {
            debug!(
                "🔴 Manager under severe pressure at team {}",
                result.score.away_team.team_id
            );
        }
    }

    fn update_league_dynamics(
        &mut self,
        _results: &[MatchResult],
        clubs: &[Club],
        _current_date: NaiveDate,
    ) {
        let total_teams = self.table.rows.len();
        let matches_played = self.table.rows.first().map(|r| r.played).unwrap_or(0);
        let total_matches = (total_teams.saturating_sub(1) * 2).max(1);
        let season_progress = matches_played as f32 / total_matches as f32;

        if season_progress > 0.6 {
            self.dynamics.update_title_race(&self.table);
        }

        if season_progress > 0.5 {
            self.dynamics
                .update_relegation_battle(&self.table, usize::from(self.settings.relegation_spots));
        }

        if season_progress > 0.7 {
            self.dynamics.update_european_race(&self.table);
        }

        self.statistics.update_competitive_balance(&self.table);
        self.update_league_reputation(clubs, season_progress);
    }

    fn update_league_reputation(&mut self, _clubs: &[Club], season_progress: f32) {
        if season_progress < 0.1 {
            return;
        }

        let competitive_balance = self.statistics.competitive_balance_index;
        let avg_goals_per_game =
            self.statistics.total_goals as f32 / self.statistics.total_matches.max(1) as f32;

        let mut reputation_change: i16 = 0;

        if competitive_balance > 0.7 {
            reputation_change += 2;
        }

        if avg_goals_per_game > 2.8 {
            reputation_change += 1;
        }

        self.reputation =
            (self.reputation as i32 + reputation_change as i32).clamp(0, 10000) as u16;
    }

    pub(crate) fn check_milestones_and_events(&mut self, _clubs: &[Club], current_date: NaiveDate) {
        self.milestones.check_records(&self.statistics, &self.table);

        let upcoming_matches = self.schedule.get_matches_in_next_days(current_date, 7);
        for match_item in upcoming_matches {
            if self
                .dynamics
                .is_derby(match_item.home_team_id, match_item.away_team_id)
            {
                debug!(
                    "🔥 Derby coming up: Team {} vs Team {}",
                    match_item.home_team_id, match_item.away_team_id
                );
            }
        }

        let table_crown = !self.is_cup
            && !self.friendly
            && !self.playoff_crowned(&[])
            && !self.pending_points_case();
        self.milestones
            .check_season_milestones(&self.table, &self.schedule, table_crown);
    }

    pub(crate) fn pending_points_case(&self) -> bool {
        self.regulations
            .ffp_cases
            .iter()
            .any(|case| !case.applied && matches!(case.sanction, FFPSanction::PointDeduction(_)))
    }

    /// Run after all of today's match results, including the dependent
    /// playoff finals. A postponed match can move closure past the window.
    pub(crate) fn close_campaign(
        &mut self,
        clubs: &[Club],
        playoffs: &[LeaguePlayoff],
        current_date: NaiveDate,
    ) {
        if self.is_cup
            || self.awards_paid
            || self.final_table.is_some()
            || self.schedule.tours.last().is_none_or(|t| !t.played())
            || self.pending_points_case()
            || !self.schedule.fully_played()
        {
            return;
        }
        let calendar = self.settings.season_calendar();
        let opening_year = calendar
            .season_of(self.schedule.tours[0].items[0].date.date())
            .opening_year as u16;
        if self
            .last_settlement
            .as_ref()
            .is_some_and(|s| s.opening_year == opening_year)
        {
            return;
        }
        self.seeding_table
            .get_or_insert_with(|| self.table.rows.clone());
        let related = playoffs
            .iter()
            .filter(|p| p.group_league_ids.contains(&self.id));
        if current_date < calendar.playing_window(opening_year).1
            || related.clone().any(|p| p.winner().is_none())
        {
            return;
        }
        let table = self.annual_table_rows();
        let champion = if self.playoff_crowned(playoffs) {
            let Some(champion) = related
                .filter(|p| p.stage != PlayoffStage::FirstStage)
                .find_map(LeaguePlayoff::champion)
            else {
                return;
            };
            Some(champion)
        } else {
            table.first().map(|row| row.team_id)
        };
        if let Some(team) = champion.filter(|id| table.iter().any(|r| r.team_id == *id)) {
            self.milestones.record_champion(team, current_date);
        }
        let awards = self.snapshot_season_awards(clubs, current_date, &table, champion);
        self.last_settlement = Some(LeagueSettlement {
            opening_year,
            closed_on: current_date,
            champion,
            table: table.clone(),
            statistics: self.statistics.clone(),
            awards: awards.clone(),
        });
        self.awards.pending_season_awards = Some(awards);
        self.final_table = Some(table);
        self.dynamics.reset_for_new_season();
        self.statistics.archive_season_stats();
        self.regulations.yellow_card_accumulation.clear();
    }

    /// Compute the per-league `SeasonAwardsSnapshot` from this season's
    /// matches, statistics, and clubs. Read-only; does not mutate league
    /// state. Called before stats archive.
    fn snapshot_season_awards(
        &self,
        clubs: &[Club],
        current_date: NaiveDate,
        table: &[LeagueTableRow],
        champion: Option<u32>,
    ) -> SeasonAwardsSnapshot {
        // Aggregate every match this season.
        let scores = AwardAggregator::aggregate(self.matches.iter_in_range(
            current_date - Duration::days(366),
            current_date + Duration::days(1),
        ));

        // Min apps gate: 15 apps OR 40% of league matches per team.
        let team_count = self.table.rows.len() as u32;
        let typical_matches_per_team = team_count.saturating_sub(1) * 2;
        let pos_min_apps = (typical_matches_per_team as f32 * 0.4).round() as u8;
        let min_apps_player = pos_min_apps.max(15);
        let min_apps_young = 10u8;

        // Final-table outcomes — used for team finish multipliers and to
        // mark the relegated finishers cleanly.
        let mut finish =
            SeasonFinishOutcome::from_table(table, self.settings.relegation_spots as usize);
        finish.champion_team_id = champion;

        // Build a player-id → (age, position-group, club-team-id) lookup
        // from the league's clubs once so per-candidate filtering doesn't
        // walk the world.
        let player_meta = self.season_player_meta(clubs, current_date);

        let weekly_awards_for = |pid: u32| -> u8 {
            self.player_of_week
                .items()
                .iter()
                .filter(|a| a.player_id == pid)
                .count()
                .min(u8::MAX as usize) as u8
        };

        let (player_of_season, young_player_of_season) = SeasonAwardPicker::players_of_season(
            &scores,
            &player_meta,
            self.reputation,
            &finish,
            &weekly_awards_for,
            min_apps_player,
            min_apps_young,
        );

        // Team of the season — positional quotas reused, but candidates
        // must clear a season-long appearance floor so a one-match elite
        // performance can't outrank a regular starter. Floor scales with
        // the league size: max(10, 30% of typical matches per team).
        let tots_min_apps = ((typical_matches_per_team as f32 * 0.30).round() as u8).max(10);
        let team_of_season: Vec<u32> =
            TeamOfTheWeekSelector::pick_with_min_apps(&scores, tots_min_apps)
                .into_iter()
                .map(|(id, _, _, _)| id)
                .collect();

        // League-wide top scorer / assister / golden glove. Use stats
        // directly: aggregator is per-match and may miss season totals
        // for players who racked up cup goals (already excluded by friendly
        // filter; matches storage holds league only). Fallback to walking
        // clubs when statistics doesn't have a winner — this also catches
        // the case where stats has decayed.
        let top_scorer = self.statistics.top_scorer.map(|(id, _)| id);
        let top_assists = self.statistics.top_assists.map(|(id, _)| id);
        let golden_glove = self.statistics.golden_glove();

        let _ = MonthlyAwardSelector::score; // silence unused-in-some-builds
        SeasonAwardsSnapshot {
            season_end_date: current_date,
            player_of_season,
            young_player_of_season,
            team_of_season,
            top_scorer,
            top_assists,
            golden_glove,
            champion_team_id: finish.champion_team_id,
            top_four_team_ids: finish.top_four,
            relegated_team_ids: finish.relegated,
        }
    }

    /// Player-id → (age, club-team-id) for this league's clubs, read once
    /// per awards snapshot.
    fn season_player_meta(
        &self,
        clubs: &[Club],
        current_date: NaiveDate,
    ) -> FxHashMap<u32, (u8, Option<u32>)> {
        let mut player_meta: FxHashMap<u32, (u8, Option<u32>)> = FxHashMap::default();
        for club in clubs {
            for team in &club.teams.teams {
                if team.league_id != Some(self.id) {
                    continue;
                }
                for player in &team.players.players {
                    let age = DateUtils::age(player.birth_date, current_date);
                    player_meta.insert(player.id, (age, Some(team.id)));
                }
            }
        }
        player_meta
    }

    #[allow(dead_code)]
    pub(crate) fn calculate_matches_remaining(&self, team_id: u32) -> usize {
        self.schedule
            .tours
            .iter()
            .flat_map(|t| &t.items)
            .filter(|item| {
                item.result.is_none()
                    && (item.home_team_id == team_id || item.away_team_id == team_id)
            })
            .count()
    }
}
