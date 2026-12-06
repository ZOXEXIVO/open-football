use chrono::NaiveDate;
use core::club::player::statistics::{AppearanceEvidence, PlayerStatistics};
use core::league::Season;
use core::{Player, SimulatorData, Team};
use std::collections::HashSet;
use std::sync::Arc;

/// Match totals for the side represented by a squad row.
#[derive(Default)]
pub(super) struct SquadStatistics {
    pub totals: PlayerStatistics,
    pub incomplete: bool,
    pub unsplit: u16,
    seen: HashSet<(String, Arc<str>)>,
}

impl SquadStatistics {
    pub fn read(data: &SimulatorData, team: &Team, player: &Player, date: NaiveDate) -> Self {
        let league = team.league_id.and_then(|id| data.league(id));
        let season = |day| {
            league
                .and_then(|l| {
                    l.settings
                        .season_calendar()
                        .season_of(day)
                        .opening_year
                        .try_into()
                        .ok()
                })
                .unwrap_or_else(|| Season::from_date(day).start_year)
        };
        let year = season(date);
        let mut row = Self::default();
        let history = &player.statistics_history;
        let mut slice = |stats: &PlayerStatistics, side: Option<&str>| {
            row.add_slice(stats, side, year, team, date);
        };
        // A live counter can survive an intra-club move or include guest appearances.
        slice(&player.statistics, None);
        slice(&player.friendly_statistics, None);
        if player.cup_statistics_by_competition.is_empty() {
            slice(&player.cup_statistics, None);
        } else {
            for cup in &player.cup_statistics_by_competition {
                slice(&cup.statistics, None);
            }
        }
        for other in history
            .current_secondary
            .iter()
            .filter(|s| s.season_start_year == year)
        {
            slice(&other.statistics, Some(&other.team_slug));
        }
        for spell in &history.current {
            if spell
                .departed_date
                .is_some_and(|d| d <= date && season(d) == year)
            {
                slice(&spell.statistics, Some(&spell.team_slug));
            }
        }
        if history.season_ledger.is_empty() {
            for spell in history.items.iter().filter(|s| s.season.start_year == year) {
                slice(&spell.statistics, Some(&spell.team_slug));
            }
            for cup in history.continental.iter().filter(|s| s.season_year == year) {
                slice(&cup.statistics, Some(&cup.team_slug));
            }
        } else {
            for entry in history
                .season_ledger
                .iter()
                .filter(|s| s.season_start_year == year)
            {
                slice(&entry.statistics, Some(&entry.team_slug));
            }
        }
        row
    }

    fn add_slice(
        &mut self,
        stats: &PlayerStatistics,
        side: Option<&str>,
        year: u16,
        team: &Team,
        date: NaiveDate,
    ) {
        let records = stats.appearance_evidence();
        let documented = records.iter().map(|r| u32::from(r.appearances)).sum();
        if records.is_empty() && side == Some(&team.slug) {
            self.totals.merge_from(stats);
            return;
        }
        if u32::from(stats.total_games()) > documented && side.is_none_or(|s| s == team.slug) {
            self.incomplete = true;
        }
        if let [r] = records
            && r.context.fixture_id.is_none()
            && r.context.season == year
            && r.context.national_side.is_none()
            && r.context.date.is_none_or(|d| d <= date)
            && (r.context.team_id == Some(team.id)
                || r.context.team_id.is_none() && r.context.side.slug == team.slug)
            && r.performance.is_none()
            && stats.total_games() == r.appearances
        {
            let mut aggregate = stats.clone();
            if let Some((starts, subs)) = r.starts.zip(r.substitute_appearances()) {
                aggregate.played = starts;
                aggregate.played_subs = subs;
            } else {
                self.incomplete = true;
                self.unsplit = self.unsplit.saturating_add(r.appearances);
                self.totals.merge_from(stats);
                self.totals.played = self.totals.played.saturating_sub(stats.played);
                self.totals.played_subs = self.totals.played_subs.saturating_sub(stats.played_subs);
                return;
            }
            self.totals.merge_from(&aggregate);
            return;
        }
        for r in records {
            let ctx = &r.context;
            if ctx.season != year
                || ctx.date.is_some_and(|d| d > date)
                || ctx.national_side.is_some()
                || r.minutes == Some(0)
                || r.appearances == 0
            {
                continue;
            }
            let same = ctx
                .team_id
                .map(|id| id == team.id)
                .or_else(|| (!ctx.side.slug.is_empty()).then(|| ctx.side.slug == team.slug));
            match same {
                Some(true) => self.add_appearance(r),
                None => self.incomplete = true,
                Some(false) => {}
            }
        }
    }

    fn add_appearance(&mut self, row: &AppearanceEvidence) {
        if let Some(id) = &row.context.fixture_id
            && !self
                .seen
                .insert((row.context.competition_slug.clone(), Arc::clone(id)))
        {
            return;
        }
        if let Some((starts, subs)) = row.starts.zip(row.substitute_appearances()) {
            self.totals.played = self.totals.played.saturating_add(starts);
            self.totals.played_subs = self.totals.played_subs.saturating_add(subs);
        } else {
            self.incomplete = true;
            self.unsplit = self.unsplit.saturating_add(row.appearances);
        }
        if let Some(performance) = row.performance {
            self.totals.goals = self.totals.goals.saturating_add(performance.goals);
            if let Some((rating, minutes)) = performance.rating.zip(row.minutes) {
                self.totals.record_match_rating(
                    rating,
                    minutes.min(u32::from(u16::MAX)) as u16,
                    row.starts == Some(1),
                );
            }
        } else {
            self.incomplete = true;
        }
    }
}
