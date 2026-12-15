use super::{PlayerStatistics, PlayerStatisticsHistory, TeamInfo};
use crate::Player;
use crate::club::player::events::MatchOutcome;
use std::mem::take;

/// Competition and registration are independent. Several youth squads
/// can share one career row, and a preseason fixture may have no league.
#[derive(Clone, Debug)]
pub(super) struct FriendlyEntry {
    pub slug: String,
    pub season: u16,
    team: u32,
    pub loan: bool,
    pub statistics: PlayerStatistics,
}

impl PlayerStatistics {
    /// An older aggregate may carry only a last-seen source hint. Never
    /// let that hint relabel games whose recorded sources disagree.
    pub(super) fn friendly_source<'a>(&'a self, hint: &'a str) -> &'a str {
        let mut sources = self
            .appearance_evidence()
            .iter()
            .map(|a| a.context.competition_slug.as_str());
        match sources.next() {
            Some(first) if sources.all(|s| s == first) => first,
            Some(_) => "",
            None => hint,
        }
    }
}

impl Player {
    pub(crate) fn friendly_entry_mut(&mut self, game: &MatchOutcome<'_>) -> &mut PlayerStatistics {
        let loan = game
            .appearance
            .as_ref()
            .map_or_else(|| self.is_on_loan(), |a| a.is_loan);
        let entries = &mut self.statistics_history.current_friendlies;
        // The first result after loading a counter-only record must retain
        // the existing balance under its old label, even on a squad move.
        if entries.is_empty() && self.friendly_statistics.total_games() > 0 {
            let stats = &self.friendly_statistics;
            let source =
                stats.friendly_source(self.friendly_source_slug.as_deref().unwrap_or_default());
            let first = stats.appearance_evidence().first();
            entries.push(FriendlyEntry {
                slug: source.into(),
                season: first.map_or(0, |a| a.context.season),
                team: first.and_then(|a| a.context.team_id).unwrap_or_default(),
                loan: first.map_or(loan, |a| a.is_loan),
                statistics: stats.clone(),
            });
        }
        let slug = game.competition_slug;
        if self.friendly_source_slug.as_deref().unwrap_or_default() != slug {
            self.friendly_source_slug = (!slug.is_empty()).then(|| slug.to_owned());
        }
        let index = entries
            .iter()
            .position(|e| {
                e.slug == slug
                    && e.team == game.team_id
                    && e.season == game.match_season_year
                    && e.loan == loan
            })
            .unwrap_or_else(|| {
                entries.push(FriendlyEntry {
                    slug: slug.into(),
                    season: game.match_season_year,
                    team: game.team_id,
                    loan,
                    statistics: PlayerStatistics::default(),
                });
                entries.len() - 1
            });
        &mut entries[index].statistics
    }

    pub(super) fn drain_friendlies(&mut self, season: u16, team: &TeamInfo, youth: Option<String>) {
        let aggregate = take(&mut self.friendly_statistics);
        let hint = self.friendly_source_slug.take();
        let history = &mut self.statistics_history;
        if history.current_friendlies.is_empty() {
            if aggregate.total_games() == 0 {
                return;
            }
            let slug = aggregate
                .friendly_source(hint.or(youth).as_deref().unwrap_or(&team.league_slug))
                .to_owned();
            history.record_friendly(season, team, slug, aggregate);
            return;
        }
        for entry in take(&mut history.current_friendlies) {
            let year = if entry.season == 0 {
                season
            } else {
                entry.season
            };
            let side = entry
                .statistics
                .fielding_side()
                .filter(|c| c.team_type.is_some_and(|kind| kind.is_own_team()))
                .map(|c| c.side.clone());
            history.record_friendly(
                year,
                side.as_ref().unwrap_or(team),
                entry.slug,
                entry.statistics,
            );
        }
    }
}

impl PlayerStatisticsHistory {
    pub(super) fn friendly_lines<'a>(
        &'a self,
        aggregate: &'a PlayerStatistics,
        hint: &'a str,
    ) -> impl Iterator<Item = (&'a str, &'a PlayerStatistics, u16, bool)> {
        let fallback =
            (self.current_friendlies.is_empty() && aggregate.total_games() > 0).then(|| {
                (
                    aggregate.friendly_source(hint),
                    aggregate,
                    0,
                    aggregate.is_loan_spell(),
                )
            });
        self.current_friendlies
            .iter()
            .map(|e| (e.slug.as_str(), &e.statistics, e.season, e.loan))
            .chain(fallback)
    }
}
