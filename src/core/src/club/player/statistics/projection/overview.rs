use super::context::HistoryContext;
use super::{
    DomesticCupOverride, PlayerCompetitionStatsRow as Row, PlayerLiveStatsInput,
    PlayerStatCompetitionKind as Kind, PlayerStatisticsHistory,
    PlayerStatisticsProjection as Projection,
};
use crate::{Player, SimulatorData, Team};
use chrono::NaiveDate;

impl Projection {
    /// Resolve the campaign and division from the current registration, including
    /// the main registration of a player currently on a youth squad.
    pub fn overview_for_player(
        player: &Player,
        current: Option<&Team>,
        data: &SimulatorData,
        live: &PlayerLiveStatsInput<'_>,
        domestic_cup: Option<&DomesticCupOverride>,
    ) -> Vec<Row> {
        HistoryContext::for_player(player, current, data).overview(
            &player.statistics_history,
            live,
            domestic_cup,
            data.date.date(),
        )
    }

    /// Recorded-only counterpart for callers without a world or club index.
    pub fn player_overview_statistics(
        history: &PlayerStatisticsHistory,
        live: &PlayerLiveStatsInput<'_>,
        domestic_cup: Option<&DomesticCupOverride>,
        date: NaiveDate,
    ) -> Vec<Row> {
        HistoryContext::recorded(history).overview(history, live, domestic_cup, date)
    }
}

impl HistoryContext {
    /// Read before History's visibility rules. Even a hidden registration
    /// with no official appearances may have contributed youth games.
    pub(super) fn overview(
        &self,
        history: &PlayerStatisticsHistory,
        live: &PlayerLiveStatsInput<'_>,
        domestic_cup: Option<&DomesticCupOverride>,
        date: NaiveDate,
    ) -> Vec<Row> {
        let slices = self.sources(history, live, date);
        let year = slices.iter().find(|s| s.current).map_or_else(
            || Projection::current_season_year(history, date),
            |s| s.entry.season_start_year,
        );
        let mut rows: Vec<Row> = Vec::new();
        for slice in slices {
            let e = slice.entry;
            if e.season_start_year != year || (!slice.current && e.statistics.total_games() == 0) {
                continue;
            }
            let mut row = Row::from_entry(e);
            if matches!(
                row.competition_kind,
                Kind::DomesticCup | Kind::ContinentalCup
            ) {
                row.competition_name =
                    Projection::resolve_cup_name(&row.competition_slug, live, domestic_cup);
            }
            row.add_to(&mut rows);
        }
        // Old cup records cover the entire season, including departed spells.
        // Prefer a complete set of dated team sheets when available.
        if let Some(cup) = domestic_cup.filter(|cup| cup.statistics.total_games() > 0)
            && !live.cups.iter().any(|c| {
                c.competition_slug == cup.competition_slug && c.statistics.fielding_side().is_some()
            })
        {
            if let Some(row) = rows.iter_mut().find(|r| {
                r.competition_kind == Kind::DomesticCup
                    && r.competition_slug == cup.competition_slug
            }) {
                row.statistics.clone_from(&cup.statistics);
            } else {
                rows.push(Row {
                    competition_kind: Kind::DomesticCup,
                    competition_slug: cup.competition_slug.clone(),
                    competition_name: cup.competition_name.clone(),
                    statistics: cup.statistics.clone(),
                });
            }
        }
        // Preserve first-seen order inside each block.
        rows.sort_by_key(|row| match row.competition_kind {
            Kind::League => 0,
            Kind::Friendly => 1,
            Kind::DomesticCup | Kind::UnspecifiedCup => 2,
            Kind::ContinentalCup => 3,
        });
        rows
    }
}
