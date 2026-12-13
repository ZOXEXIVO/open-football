use super::context::HistoryContext;
use super::sources::Slice;
use super::{
    PlayerCompetitionStatsRow, PlayerHistoryRow, PlayerHistoryRowBreakdown, PlayerLiveStatsInput,
    PlayerStatCompetitionKind as Kind, PlayerStatistics, PlayerStatisticsHistory,
    PlayerStatisticsProjection as Projection,
};
use crate::league::Season;
use crate::{Player, SimulatorData, Team};
use chrono::NaiveDate;
use rustc_hash::FxHashMap;

/// One visible season and its expansion, both calculated from the same visits.
/// One visible spell with the competition details used to calculate it.
pub struct PlayerHistorySeason {
    pub row: PlayerHistoryRow,
    pub competitions: Vec<PlayerCompetitionStatsRow>,
    /// A completed purchase, distinct from the original loan charge.
    /// A purchase by this borrower before a permanent debut in this campaign.
    /// A confirmed free purchase is represented by `Some(0.0)`.
    pub buyout_fee: Option<f64>,
}

/// Player History in display order. Totals exclude friendly appearances.
pub struct PlayerHistoryTable {
    pub rows: Vec<PlayerHistorySeason>,
    pub totals: PlayerStatistics,
}

#[derive(Hash, PartialEq, Eq)]
struct RowKey {
    year: u16,
    team: String,
    division: String,
    loan: bool,
}

impl RowKey {
    fn new(slice: &Slice) -> Self {
        let e = &slice.entry;
        Self {
            year: e.season_start_year,
            team: e.team_slug.clone(),
            division: e.league_slug.clone(),
            loan: e.is_loan,
        }
    }
}

pub(super) struct Candidate {
    pub row: PlayerHistoryRow,
    pub competitions: Vec<PlayerCompetitionStatsRow>,
    pub buyout: Option<f64>,
    pub origin: bool,
    pub active: bool,
    pub interval: Option<usize>,
    pub coverage: Option<u16>,
    pub purchase: bool,
    pub order: (bool, Option<NaiveDate>, u32),
}

impl Candidate {
    fn new(s: &Slice) -> Self {
        let e = &s.entry;
        Self {
            row: PlayerHistoryRow {
                seq_id: s.source,
                season: Season::new(e.season_start_year),
                team_slug: e.team_slug.clone(),
                team_name: e.team_name.clone(),
                team_reputation: e.team_reputation,
                league_slug: e.league_slug.clone(),
                league_name: e.league_name.clone(),
                is_loan: e.is_loan,
                transfer_fee: None,
                spell_end: None,
                returned: None,
                statistics: PlayerStatistics::default(),
            },
            competitions: Vec::new(),
            buyout: None,
            origin: false,
            active: false,
            interval: s.interval,
            coverage: None,
            purchase: false,
            order: (false, None, 0),
        }
    }

    pub fn games(&self) -> bool {
        self.row.statistics.total_games() > 0
    }
    pub fn year(&self) -> u16 {
        self.row.season.start_year
    }

    fn visit(&mut self, slice: &Slice, history: &PlayerStatisticsHistory) {
        let entry = &slice.entry;
        self.origin |= slice.origin;
        self.active |= slice.current;
        self.coverage = match (self.coverage, entry.coverage_days) {
            (Some(a), Some(b)) => Some(a.saturating_add(b)),
            (a, b) => a.or(b),
        };
        let returned = history
            .loan_returns
            .iter()
            .find(|r| r.parent_seq == slice.source && !entry.is_loan);
        self.purchase |= !entry.is_loan && history.registrations.purchases.contains(&slice.source);
        let order = (
            slice.current
                || entry.statistics.total_games() > 0
                || history.registrations.official_cups.contains(&slice.source),
            entry.spell_end.or(slice.joined),
            slice.source,
        );
        if order >= self.order {
            self.row.seq_id = slice.source;
            self.row.spell_end = entry.spell_end;
            self.row.returned = returned.copied();
            self.interval = slice.interval;
            self.order = order;
            self.row.transfer_fee = entry.transfer_fee.or(self.row.transfer_fee);
        } else if self.row.transfer_fee.is_none() {
            self.row.transfer_fee = entry.transfer_fee;
        }
    }

    fn add(&mut self, slice: Slice, history: &PlayerStatisticsHistory) {
        let kind = slice.entry.competition_kind;
        if kind == Kind::League {
            self.visit(&slice, history);
        }
        let e = slice.entry;
        if kind.counts_toward_career_history() {
            self.row.statistics.merge_from(&e.statistics);
        }
        if let Some(line) = self.competitions.iter_mut().find(|line| {
            line.competition_kind == kind && line.competition_slug == e.competition_slug
        }) {
            line.statistics.merge_from(&e.statistics);
        } else {
            self.competitions.push(PlayerCompetitionStatsRow {
                competition_kind: kind,
                competition_slug: e.competition_slug,
                competition_name: String::new(),
                statistics: e.statistics,
            });
        }
    }

    pub fn blank(&self, year: u16) -> Self {
        let mut row = self.row.clone();
        row.season = Season::new(year);
        row.statistics = PlayerStatistics::default();
        row.transfer_fee = None;
        row.returned = None;
        row.spell_end = None;
        Self {
            row,
            competitions: Vec::new(),
            buyout: None,
            origin: false,
            active: false,
            interval: self.interval,
            coverage: None,
            purchase: false,
            order: (false, None, 0),
        }
    }

    fn display(mut self, first: bool) -> PlayerHistorySeason {
        if !first {
            self.row.statistics.played += self.row.statistics.played_subs;
            self.row.statistics.played_subs = 0;
        }
        self.competitions.retain(|line| {
            line.competition_kind == Kind::League || line.statistics.total_games() > 0
        });
        if !self
            .competitions
            .iter()
            .any(|line| line.competition_kind == Kind::League)
        {
            self.competitions.push(PlayerCompetitionStatsRow {
                competition_kind: Kind::League,
                competition_slug: self.row.league_slug.clone(),
                competition_name: String::new(),
                statistics: PlayerStatistics::default(),
            });
        }
        self.competitions
            .sort_by_key(|line| match line.competition_kind {
                Kind::League => 0,
                Kind::ContinentalCup => 1,
                Kind::DomesticCup => 2,
                Kind::UnspecifiedCup => 3,
                Kind::Friendly => 4,
            });
        PlayerHistorySeason {
            row: self.row,
            competitions: self.competitions,
            buyout_fee: self.buyout,
        }
    }
}

impl Projection {
    /// World-backed read for the player page. No page-specific overrides enter History.
    /// Resolve clubs, divisions and loan dates from the current world.
    pub fn history_for_player(
        player: &Player,
        current: Option<&Team>,
        data: &SimulatorData,
        live: &PlayerLiveStatsInput<'_>,
    ) -> PlayerHistoryTable {
        HistoryContext::for_player(player, current, data).report(
            &player.statistics_history,
            live,
            data.date.date(),
        )
    }

    /// Read stored spells without a world, preserving imported campaigns.
    pub fn player_history_table(
        history: &PlayerStatisticsHistory,
        live: &PlayerLiveStatsInput<'_>,
        date: NaiveDate,
    ) -> PlayerHistoryTable {
        HistoryContext::recorded(history).report(history, live, date)
    }

    pub fn player_history_rows(
        history: &PlayerStatisticsHistory,
        live: &PlayerLiveStatsInput<'_>,
        date: NaiveDate,
    ) -> Vec<PlayerHistoryRow> {
        Self::player_history_table(history, live, date)
            .rows
            .into_iter()
            .map(|s| s.row)
            .collect()
    }

    pub fn player_history_breakdowns(
        history: &PlayerStatisticsHistory,
        live: &PlayerLiveStatsInput<'_>,
        date: NaiveDate,
    ) -> Vec<PlayerHistoryRowBreakdown> {
        Self::player_history_table(history, live, date)
            .rows
            .into_iter()
            .map(|s| PlayerHistoryRowBreakdown {
                season_start_year: s.row.season.start_year,
                team_slug: s.row.team_slug,
                league_slug: s.row.league_slug,
                is_loan: s.row.is_loan,
                competitions: s.competitions,
            })
            .collect()
    }
}

impl HistoryContext {
    pub fn report(
        &self,
        history: &PlayerStatisticsHistory,
        live: &PlayerLiveStatsInput<'_>,
        date: NaiveDate,
    ) -> PlayerHistoryTable {
        let mut slices = self.sources(history, live, date);
        Self::resolve_competitions(&mut slices);
        self.loan_campaigns(&mut slices, date);
        // Keep competition ordering independent of the order of the stored vector.
        slices.sort_by_key(|s| (s.entry.competition_kind != Kind::League, s.entry.seq_id));
        let mut index = FxHashMap::default();
        let mut visits = Vec::new();
        for slice in slices {
            let i = *index.entry(RowKey::new(&slice)).or_insert_with(|| {
                visits.push(Candidate::new(&slice));
                visits.len() - 1
            });
            visits[i].add(slice, history);
        }
        self.select(&mut visits, history);
        self.order(&mut visits);
        let mut totals = PlayerStatistics::default();
        let rows = visits
            .into_iter()
            .enumerate()
            .map(|(i, row)| {
                let season = row.display(i == 0);
                totals.merge_from(&season.row.statistics);
                season
            })
            .collect();
        PlayerHistoryTable { rows, totals }
    }

    /// Older cup writes used false for an unknown contract. Prefer an
    /// appearance, then the registration open when the aggregate was written.
    fn resolve_competitions(slices: &mut [Slice]) {
        for i in 0..slices.len() {
            let e = &slices[i].entry;
            if e.competition_kind == Kind::League
                || e.is_loan
                || !e.statistics.appearance_evidence().is_empty()
            {
                continue;
            }
            let matches = slices.iter().filter(|s| {
                s.entry.competition_kind == Kind::League
                    && s.entry.season_start_year == e.season_start_year
                    && s.entry.team_slug == e.team_slug
                    && (e.league_slug.is_empty() || s.entry.league_slug == e.league_slug)
            });
            let registration = matches
                .clone()
                .filter(|s| s.source <= e.seq_id)
                .max_by_key(|s| s.source)
                .or_else(|| matches.max_by_key(|s| (s.joined, s.source)));
            if let Some(s) = registration {
                let (loan, interval, division, name) = (
                    s.entry.is_loan,
                    s.interval,
                    s.entry.league_slug.clone(),
                    s.entry.league_name.clone(),
                );
                slices[i].entry.is_loan = loan;
                slices[i].interval = interval;
                slices[i].entry.league_slug = division;
                slices[i].entry.league_name = name;
            }
        }
    }
}
