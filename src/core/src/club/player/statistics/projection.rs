//! Pure projection layer for player career and competition statistics.
//!
//! Legacy storage in [`PlayerStatisticsHistory`] (`items`, `current`,
//! `continental`) and the live per-spell caches on [`Player`]
//! (`statistics`, `friendly_statistics`, `cup_statistics_by_competition`)
//! drive event ordering and save compatibility, but the Overview and
//! History pages are now built from a single read-only projection on top
//! of all of them. The same projection feeds both pages so they cannot
//! disagree, and a single grouping policy decides cup-folding rules.
//!
//! Domain boundary: source records below
//! ([`PlayerStatLedgerEntry`]) are adapted from the existing storage at
//! read time; the projection layer never mutates `Player`, history, or
//! any team/country state — calling it twice with the same input
//! returns identical output.

use super::history::{ContinentalSeasonStats, CurrentSeasonEntry, PlayerStatisticsHistory};
use super::ledger::{
    DomesticCupOverride, LoanReturn, PlayerCompetitionStatsRow, PlayerHistoryRow,
    PlayerHistoryRowBreakdown, PlayerLiveStatsInput, PlayerStatCompetitionKind,
    PlayerStatLedgerEntry,
};
use super::types::PlayerStatistics;
use crate::league::Season;
use chrono::NaiveDate;
use rustc_hash::{FxHashMap, FxHashSet};

// Type definitions live in `super::ledger` so storage and projection
// can both depend on them without a module cycle. The projection only
// reads them — it never mutates `Player`, history, or any team/country
// state. Calling it twice with the same input returns identical output.

/// A 0-appearance spell must have covered at least this share of the
/// season (real time-at-club from the ledger's `coverage_days`) to earn
/// a History row; below it the stint is display noise and collapses.
const MIN_COVERAGE_PCT_FOR_QUIET_ROW: f64 = 40.0;

/// Single source of truth for how a ledger entry maps to a History row /
/// breakdown grouping key. `player_history_rows` and
/// `player_history_breakdowns` both build their map keys via
/// [`Self::from_entry`] so changing the grouping policy here updates
/// both consumers in lock-step.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct RowKey {
    season_year: u16,
    team_slug: String,
    league_slug: String,
}

impl RowKey {
    fn from_entry(entry: &PlayerStatLedgerEntry) -> Self {
        Self {
            season_year: entry.season_start_year,
            team_slug: entry.team_slug.clone(),
            league_slug: entry.league_slug.clone(),
        }
    }

    fn from_row(row: &PlayerHistoryRow) -> Self {
        Self {
            season_year: row.season.start_year,
            team_slug: row.team_slug.clone(),
            league_slug: row.league_slug.clone(),
        }
    }
}

/// Tracks which competition the ledger entries merged into an
/// aggregated Overview row (League, Friendly) came from, so the row can
/// carry a real league's slug/name and the web layer labels it with the
/// actual competition ("First League", "Premier League U19") — every
/// friendly-bucket match is played inside a real (youth) league from
/// the leagues data, so a genuine name always exists. When sources mix
/// — borrowed-team slices in another division, a mid-season move
/// between leagues — the DOMINANT source (most games, first-seen on
/// ties so an all-zero registration keeps the anchor spell's league)
/// names the row rather than degrading to a generic kind label.
#[derive(Default)]
struct DominantCompetitionSource {
    /// `(slug, name, games)` per distinct source, first-seen order.
    sources: Vec<(String, String, u16)>,
}

impl DominantCompetitionSource {
    fn note(&mut self, slug: &str, name: &str, games: u16) {
        if slug.is_empty() {
            return;
        }
        if let Some(row) = self.sources.iter_mut().find(|(s, _, _)| s == slug) {
            row.2 = row.2.saturating_add(games);
        } else {
            self.sources
                .push((slug.to_string(), name.to_string(), games));
        }
    }

    /// The dominant `(slug, name)` source — most games, first-seen
    /// tiebreak — or empty strings when no entry carried a slug.
    fn resolved(&self) -> (String, String) {
        let mut best: Option<&(String, String, u16)> = None;
        for src in &self.sources {
            if best.is_none_or(|b| src.2 > b.2) {
                best = Some(src);
            }
        }
        best.map(|(slug, name, _)| (slug.clone(), name.clone()))
            .unwrap_or_default()
    }
}

/// Accumulated current-season Overview rows: League / Friendly totals
/// plus one row per cup competition, in first-seen order.
struct OverviewAccumulator {
    league_total: PlayerStatistics,
    league_seen: bool,
    friendly_total: PlayerStatistics,
    friendly_seen: bool,
    league_source: DominantCompetitionSource,
    friendly_source: DominantCompetitionSource,
    per_cup: FxHashMap<(PlayerStatCompetitionKind, String), PlayerCompetitionStatsRow>,
    cup_order: Vec<(PlayerStatCompetitionKind, String)>,
}

impl OverviewAccumulator {
    fn collect(
        ledger: Vec<PlayerStatLedgerEntry>,
        current_year: u16,
        live: &PlayerLiveStatsInput<'_>,
        domestic_cup: Option<&DomesticCupOverride>,
    ) -> Self {
        let mut acc = OverviewAccumulator {
            league_total: PlayerStatistics::default(),
            league_seen: false,
            friendly_total: PlayerStatistics::default(),
            friendly_seen: false,
            league_source: DominantCompetitionSource::default(),
            friendly_source: DominantCompetitionSource::default(),
            per_cup: FxHashMap::default(),
            cup_order: Vec::new(),
        };

        for entry in ledger
            .into_iter()
            .filter(|e| e.season_start_year == current_year)
        {
            match entry.competition_kind {
                PlayerStatCompetitionKind::League => {
                    acc.league_source.note(
                        &entry.league_slug,
                        &entry.league_name,
                        entry.statistics.total_games(),
                    );
                    acc.league_total.merge_from(&entry.statistics);
                    acc.league_seen = true;
                }
                PlayerStatCompetitionKind::Friendly => {
                    acc.friendly_source.note(
                        &entry.competition_slug,
                        "",
                        entry.statistics.total_games(),
                    );
                    acc.friendly_total.merge_from(&entry.statistics);
                    acc.friendly_seen = true;
                }
                kind @ (PlayerStatCompetitionKind::DomesticCup
                | PlayerStatCompetitionKind::UnspecifiedCup
                | PlayerStatCompetitionKind::ContinentalCup) => {
                    let key = (kind, entry.competition_slug.clone());
                    let row = acc.per_cup.entry(key.clone()).or_insert_with(|| {
                        acc.cup_order.push(key.clone());
                        PlayerCompetitionStatsRow {
                            competition_kind: kind,
                            competition_slug: entry.competition_slug.clone(),
                            competition_name: PlayerStatisticsProjection::resolve_cup_name(
                                &entry.competition_slug,
                                live,
                                domestic_cup,
                            ),
                            statistics: PlayerStatistics::default(),
                        }
                    });
                    row.statistics.merge_from(&entry.statistics);
                }
            }
        }
        acc
    }

    fn into_rows(
        self,
        history: &PlayerStatisticsHistory,
        current_date: NaiveDate,
    ) -> Vec<PlayerCompetitionStatsRow> {
        let mut rows: Vec<PlayerCompetitionStatsRow> = Vec::new();
        if self.league_seen {
            let (league_slug, league_name) = self.league_source.resolved();
            rows.push(PlayerCompetitionStatsRow {
                competition_kind: PlayerStatCompetitionKind::League,
                competition_slug: league_slug,
                competition_name: league_name,
                statistics: self.league_total,
            });
        }
        if self.friendly_seen && self.friendly_total.total_games() > 0 {
            // A friendly slice whose source slug is just the anchor
            // spell's own league is the recorder's "no specific source"
            // fallback — a senior pre-season friendly. Strip it so the
            // web layer renders the generic "Friendly" label; only a
            // genuinely different source league earns the real name.
            let anchor_league_slug =
                PlayerStatisticsProjection::live_anchor_index(history, current_date)
                    .map(|idx| history.current[idx].league_slug.as_str());
            let (friendly_slug, _) = self.friendly_source.resolved();
            let friendly_slug = if anchor_league_slug == Some(friendly_slug.as_str()) {
                String::new()
            } else {
                friendly_slug
            };
            rows.push(PlayerCompetitionStatsRow {
                competition_kind: PlayerStatCompetitionKind::Friendly,
                competition_slug: friendly_slug,
                competition_name: String::new(),
                statistics: self.friendly_total,
            });
        }
        // Domestic cups before continental ones, in stable insertion
        // order within each block.
        let mut per_cup = self.per_cup;
        for key in self.cup_order.iter().filter(|(k, _)| {
            matches!(
                k,
                PlayerStatCompetitionKind::DomesticCup | PlayerStatCompetitionKind::UnspecifiedCup
            )
        }) {
            if let Some(row) = per_cup.remove(key) {
                rows.push(row);
            }
        }
        for key in self
            .cup_order
            .iter()
            .filter(|(k, _)| *k == PlayerStatCompetitionKind::ContinentalCup)
        {
            if let Some(row) = per_cup.remove(key) {
                rows.push(row);
            }
        }
        rows
    }
}

/// Pure-projection facade. All methods are read-only and side-effect
/// free: handing the same `PlayerStatisticsHistory` + live inputs in
/// twice yields identical results.
pub struct PlayerStatisticsProjection;

/// Row protection and drop rules for the History projection.
struct HistoryNoiseFilter {
    snapshot: Vec<PlayerHistoryRow>,
    protected_seqs: Vec<u32>,
    debut_year: Option<u16>,
    origin_seq: Option<u32>,
    row_coverage: FxHashMap<RowKey, Option<u16>>,
}

impl HistoryNoiseFilter {
    fn new(
        rows: &FxHashMap<RowKey, PlayerHistoryRow>,
        protected_seqs: Vec<u32>,
        row_coverage: FxHashMap<RowKey, Option<u16>>,
    ) -> Self {
        let snapshot: Vec<PlayerHistoryRow> = rows.values().cloned().collect();
        // The player's first/debut season — its owning-club record is kept
        // even when they were loaned out immediately ("where the career
        // began"). Later full-loan seasons don't get that protection.
        let debut_year: Option<u16> = snapshot.iter().map(|r| r.season.start_year).min();
        // The career-origin row: the earliest spell of the debut season.
        // The season-end drain keeps it forever; the projection must agree.
        let origin_seq: Option<u32> = snapshot
            .iter()
            .filter(|r| Some(r.season.start_year) == debut_year)
            .map(|r| r.seq_id)
            .min();
        HistoryNoiseFilter {
            snapshot,
            protected_seqs,
            debut_year,
            origin_seq,
            row_coverage,
        }
    }

    fn keeps(&self, key: &RowKey, row: &PlayerHistoryRow) -> bool {
        if self.protected_seqs.contains(&row.seq_id) {
            return true;
        }
        if Some(row.season.start_year) == self.debut_year && Some(row.seq_id) == self.origin_seq {
            return true;
        }
        if row.statistics.total_games() > 0 {
            return true;
        }
        // A real signing fee marks a real event — keep even at 0 apps.
        // A paid fee on any row, and the `Some(0.0)` "free" sentinel on a
        // PERMANENT row, both qualify. A free LOAN's sentinel is left to
        // the loan branch, which owns phantom-loan detection.
        let paid_fee = matches!(row.transfer_fee, Some(f) if f > 0.0);
        if paid_fee || (row.transfer_fee.is_some() && !row.is_loan) {
            return true;
        }
        if row.is_loan {
            return self.keeps_loan(key, row);
        }
        self.keeps_non_loan(key, row)
    }

    /// Whether a loan row the filter keeps represents this season. A
    /// visible loan is the season's story, so a bare parent registration
    /// cannot claim the same season. Asking through `keeps` reuses the
    /// exact survival rule; loan rows never enter `keeps_non_loan`, so
    /// there is no recursion.
    fn loan_represents_season(&self, season: u16) -> bool {
        self.snapshot.iter().any(|row| {
            row.is_loan
                && row.season.start_year == season
                && self.keeps(&RowKey::from_row(row), row)
        })
    }

    /// Every loan spell is a real part of the career — even at 0 apps and
    /// even short. The only loan rows dropped are the tail of an older
    /// multi-season loan (a sliver under a season the player never really
    /// spent there), and a zero-day window.
    fn keeps_loan(&self, key: &RowKey, row: &PlayerHistoryRow) -> bool {
        if let Some(days) = self.row_coverage.get(key).copied().flatten() {
            if days == 0 {
                return false;
            }
            let continues_prior_season_loan = self.snapshot.iter().any(|other| {
                other.is_loan
                    && other.team_slug == row.team_slug
                    && other.season.start_year + 1 == row.season.start_year
            });
            if !continues_prior_season_loan {
                return true;
            }
            let season_span = (row.season.end_date() - row.season.start_date())
                .num_days()
                .max(1) as f64;
            return (days as f64 / season_span) * 100.0 >= MIN_COVERAGE_PCT_FOR_QUIET_ROW;
        }
        let player_actually_played_elsewhere = self.snapshot.iter().any(|other| {
            other.season.start_year == row.season.start_year
                && !(other.team_slug == row.team_slug && other.league_slug == row.league_slug)
                && other.statistics.total_games() > 0
        });
        !player_actually_played_elsewhere
    }

    /// Time-based collapse for non-loan rows: a 0-app spell covering less
    /// than 40% of the season is display noise. Without coverage data, a
    /// 0-app row is dropped only when a sibling non-loan team in the same
    /// season has real content — the intra-club bounce pattern. When a
    /// visible loan represents the season, a bare parent registration is
    /// not kept, however much of the season it covers.
    fn keeps_non_loan(&self, key: &RowKey, row: &PlayerHistoryRow) -> bool {
        if self.loan_represents_season(row.season.start_year) {
            return false;
        }
        if let Some(days) = self.row_coverage.get(key).copied().flatten() {
            let season_span = (row.season.end_date() - row.season.start_date())
                .num_days()
                .max(1) as f64;
            return (days as f64 / season_span) * 100.0 >= MIN_COVERAGE_PCT_FOR_QUIET_ROW;
        }
        let phantom_alongside_other_senior = self.snapshot.iter().any(|other| {
            other.season.start_year == row.season.start_year
                && !other.is_loan
                && (other.team_slug != row.team_slug || other.league_slug != row.league_slug)
                && (other.statistics.total_games() > 0 || other.transfer_fee.is_some())
        });
        if phantom_alongside_other_senior {
            return false;
        }
        // A 0-app non-loan row with no contesting non-loan sibling is the
        // sole record of the season (the U18/U21 "career home" row) and
        // is kept. Loans do not contest it here: a visible loan would have
        // returned above, and a dropped loan will not render.
        let is_sole_record_of_season = !self.snapshot.iter().any(|other| {
            !other.is_loan
                && other.season.start_year == row.season.start_year
                && (other.team_slug != row.team_slug || other.league_slug != row.league_slug)
        });
        is_sole_record_of_season || row.transfer_fee.is_some()
    }
}

/// The grouped rows, their first-seen order, and the latest League spell's
/// sequence id per row.
type HistoryRows = (
    FxHashMap<RowKey, PlayerHistoryRow>,
    Vec<RowKey>,
    FxHashMap<RowKey, Option<u16>>,
);

/// Precomputed bands for within-season row ordering.
struct HistoryRowOrder {
    active_row_key: Option<(u16, String, String)>,
    seasons_ended_on_loan: FxHashSet<u16>,
    continuing_homes: FxHashSet<(u16, String, String)>,
    /// The last day a loan spell in each season ended, when known. A bare
    /// home registration that ends AFTER this day is the player coming back
    /// from the loan, not a pre-loan or alongside-loan stop, so it is
    /// ordered by the normal chronology instead of sinking below the loan.
    last_loan_end_by_season: FxHashMap<u16, NaiveDate>,
}

impl HistoryRowOrder {
    /// Higher rank renders first (on top) within a season.
    ///
    ///   3 — the active spell: where the player is RIGHT NOW is the most
    ///       recent thing in his career whatever the stored days say.
    ///   2 — a continuing home (returned and STAYED).
    ///   1 — every ordinary row, loan or home. A parent row with a
    ///       recorded return is an ordinary row: the return places it
    ///       above the loan it followed through the normal chronology.
    ///   0 — a BARE REGISTRATION: a home row the player never appeared
    ///       in, did not continue at, did not arrive at after a loan and
    ///       carries no fee that proves a real spell.
    fn rank(&self, row: &PlayerHistoryRow) -> u8 {
        if self.active(row) {
            3
        } else if self.continuing_home(row) {
            2
        } else if self.bare_registration(row) {
            0
        } else {
            1
        }
    }

    fn active(&self, row: &PlayerHistoryRow) -> bool {
        self.active_row_key
            .as_ref()
            .is_some_and(|(year, team, league)| {
                row.season.start_year == *year
                    && &row.team_slug == team
                    && &row.league_slug == league
            })
    }

    fn continuing_home(&self, row: &PlayerHistoryRow) -> bool {
        !row.is_loan
            && self.continuing_homes.contains(&(
                row.season.start_year,
                row.team_slug.clone(),
                row.league_slug.clone(),
            ))
    }

    /// A fee proves a real spell unless the season ended with the player
    /// still out on loan; a parent registration left behind is not a spell.
    fn fee_backed_spell(&self, row: &PlayerHistoryRow) -> bool {
        row.transfer_fee.is_some() && !self.seasons_ended_on_loan.contains(&row.season.start_year)
    }

    /// A recorded return, or the chronological fallback for records
    /// written before returns were stored.
    fn returned(&self, row: &PlayerHistoryRow) -> bool {
        row.returned.is_some() || self.legacy_return(row)
    }

    /// The date-only return rule for a history with no return event: a
    /// 0-app parent row whose spell ended after the season's last loan
    /// (and in a season that did not end on loan) is the return.
    fn legacy_return(&self, row: &PlayerHistoryRow) -> bool {
        !row.is_loan
            && row.statistics.total_games() == 0
            && !self.seasons_ended_on_loan.contains(&row.season.start_year)
            && row.spell_end.is_some_and(|end| {
                self.last_loan_end_by_season
                    .get(&row.season.start_year)
                    .is_some_and(|loan_end| end > *loan_end)
            })
    }

    fn bare_registration(&self, row: &PlayerHistoryRow) -> bool {
        !row.is_loan
            && row.statistics.total_games() == 0
            && !self.fee_backed_spell(row)
            && !self.returned(row)
    }
}

impl PlayerStatisticsProjection {
    /// Build the canonical ledger from existing storage and the live
    /// caches. The ledger is the homogeneous shape every projection
    /// function consumes; building it explicitly makes the
    /// frozen-vs-live splits visible in one place instead of being
    /// inferred from event ordering downstream.
    ///
    /// Every frozen `items` row becomes a League ledger entry. Every
    /// `continental` entry becomes a ContinentalCup entry. Every
    /// `current` entry becomes a League entry for its season — using
    /// the live counter for the still-active spell, the snapshot stats
    /// for departed spells. Live per-competition cup slices become
    /// per-kind entries attributed to the active spell's
    /// `(season, team)`; the friendly bucket adds a Friendly entry.
    pub fn build_ledger(
        history: &PlayerStatisticsHistory,
        live: &PlayerLiveStatsInput<'_>,
        domestic_cup: Option<&DomesticCupOverride>,
        current_date: NaiveDate,
    ) -> Vec<PlayerStatLedgerEntry> {
        let mut ledger: Vec<PlayerStatLedgerEntry> = Vec::new();
        let current_year = Self::current_season_year(history, current_date);
        // The earliest season an entry still sitting in `current` may belong
        // to — used to correct `Season::from_date`'s hardcoded Aug boundary
        // for calendar-year leagues (see `season_floor`).
        let season_floor = Self::season_floor(history);

        Self::append_frozen_records(&mut ledger, history, current_year);

        let occupied_career_years =
            Self::occupied_career_years(history, current_year, season_floor);
        let anchor_idx = Self::live_anchor_index(history, current_date);
        Self::append_current_spells(
            &mut ledger,
            history,
            live,
            current_year,
            season_floor,
            &occupied_career_years,
            anchor_idx,
        );
        Self::append_secondary_rows(&mut ledger, history);

        // Resolve the anchor spell's `(team_slug, season_year)` once.
        // Live cup / friendly slices belong to *this* spell only — never
        // to a past row. The same fallback as the League counter above
        // applies: with no active entry the latest spell anchors them,
        // so a youth-squad player's live friendly (youth-league) games
        // stay visible under the Main alias mid-season.
        // No `is_loan` here: cup / friendly entries don't carry the
        // loan flag because grouping ignores it (a match is a match,
        // regardless of contract type).
        let active_anchor: Option<(String, String, String, u16, u32)> =
            anchor_idx.map(|idx| &history.current[idx]).map(|e| {
                (
                    e.team_slug.clone(),
                    e.league_slug.clone(),
                    e.league_name.clone(),
                    current_year,
                    e.seq_id,
                )
            });
        Self::append_live_slice_rows(&mut ledger, live, domestic_cup, active_anchor.as_ref());
        ledger
    }

    /// Past-season frozen records: the canonical `season_ledger` when
    /// populated (it was written before any storage filters could drop a
    /// row), otherwise the legacy adapter over `items` / `continental`.
    fn append_frozen_records(
        ledger: &mut Vec<PlayerStatLedgerEntry>,
        history: &PlayerStatisticsHistory,
        current_year: u16,
    ) {
        if !history.season_ledger.is_empty() {
            for entry in &history.season_ledger {
                // League: load past seasons only — the in-progress
                // year's League stats live in `history.current` + the
                // live counter.
                //
                // Non-League: load regardless of year. Inter-spell
                // drains (mid-season transfer / loan / cancel-loan)
                // tag the row with the current season year; the active
                // spell's own non-League stats are still in the live
                // caches, so no double-count risk.
                let is_past = entry.season_start_year < current_year;
                let is_inter_spell_non_league =
                    entry.competition_kind != PlayerStatCompetitionKind::League;
                if is_past || is_inter_spell_non_league {
                    ledger.push(entry.clone());
                }
            }
            // Save-compat: the `continental` field is older than the
            // canonical ledger and may carry rows the ledger doesn't
            // mirror yet (a save written between the two adds). Surface
            // any (season, team) ContinentalCup entry the ledger
            // doesn't already have to avoid double-counting.
            for cont in &history.continental {
                if cont.season_year >= current_year {
                    continue;
                }
                let already_in_ledger = history.season_ledger.iter().any(|e| {
                    e.season_start_year == cont.season_year
                        && e.team_slug == cont.team_slug
                        && e.competition_kind == PlayerStatCompetitionKind::ContinentalCup
                });
                if !already_in_ledger {
                    ledger.push(Self::continental_entry(history, cont));
                }
            }
        } else {
            for item in &history.items {
                ledger.push(PlayerStatLedgerEntry {
                    seq_id: item.seq_id,
                    season_start_year: item.season.start_year,
                    team_slug: item.team_slug.clone(),
                    team_name: item.team_name.clone(),
                    team_reputation: item.team_reputation,
                    league_slug: item.league_slug.clone(),
                    league_name: item.league_name.clone(),
                    competition_kind: PlayerStatCompetitionKind::League,
                    competition_slug: item.league_slug.clone(),
                    is_loan: item.is_loan,
                    transfer_fee: item.transfer_fee,
                    coverage_days: None,
                    spell_end: None,
                    statistics: item.statistics.clone(),
                });
            }

            // Frozen continental rows (legacy adapter only).
            for cont in &history.continental {
                ledger.push(Self::continental_entry(history, cont));
            }
        }
    }

    fn continental_entry(
        history: &PlayerStatisticsHistory,
        cont: &ContinentalSeasonStats,
    ) -> PlayerStatLedgerEntry {
        let (seq_id, league_slug, league_name) = history
            .league_anchor_for(cont.season_year, &cont.team_slug)
            .unwrap_or((0, String::new(), String::new()));
        PlayerStatLedgerEntry {
            seq_id,
            season_start_year: cont.season_year,
            team_slug: cont.team_slug.clone(),
            team_name: cont.team_slug.clone(),
            team_reputation: 0,
            league_slug,
            league_name,
            competition_kind: PlayerStatCompetitionKind::ContinentalCup,
            competition_slug: String::new(),
            is_loan: false,
            transfer_fee: None,
            coverage_days: None,
            spell_end: None,
            statistics: cont.statistics.clone(),
        }
    }

    fn occupied_career_years(
        history: &PlayerStatisticsHistory,
        current_year: u16,
        season_floor: u16,
    ) -> FxHashSet<u16> {
        history
            .season_ledger
            .iter()
            .filter(|e| e.competition_kind.counts_toward_career_history())
            .map(|e| e.season_start_year)
            .chain(history.items.iter().map(|i| i.season.start_year))
            .chain(
                history
                    .current_secondary
                    .iter()
                    .filter(|s| s.statistics.total_games() > 0)
                    .map(|s| s.season_start_year),
            )
            .chain(history.current.iter().filter_map(|e| {
                e.departed_date.map(|_| {
                    Season::from_date(e.joined_date)
                        .start_year
                        .min(current_year)
                        .max(season_floor)
                })
            }))
            .collect()
    }

    /// Emit a ledger row for every current spell, with the live League
    /// counter applied to the anchor spell. Active rows are re-labelled
    /// to today's season; a spell covering earlier seasons gets a
    /// synthetic backfilled row for each hole so the live counter sits on
    /// the year the pending freeze will drain it into.
    fn append_current_spells(
        ledger: &mut Vec<PlayerStatLedgerEntry>,
        history: &PlayerStatisticsHistory,
        live: &PlayerLiveStatsInput<'_>,
        current_year: u16,
        season_floor: u16,
        occupied_career_years: &FxHashSet<u16>,
        anchor_idx: Option<usize>,
    ) {
        let mut live_applied = false;
        for (entry_idx, entry) in history.current.iter().enumerate() {
            let is_active = entry.departed_date.is_none();
            let is_anchor = Some(entry_idx) == anchor_idx;
            let use_live = is_anchor && !live_applied;
            let joined_year = Season::from_date(entry.joined_date).start_year;
            let row_season_year = if is_active || is_anchor {
                current_year
            } else {
                // A departed spell still in `current` is part of the
                // in-progress campaign. Clamp UP to `season_floor` so a
                // calendar-year stint stays in the current campaign, and
                // DOWN to `current_year` for a future re-seed.
                joined_year.min(current_year).max(season_floor)
            };

            let mut live_stats_backfilled = false;
            // Span backfill is an active-spell concern only: a departed
            // fallback anchor is current-campaign by the flush invariant,
            // so it never covers hole years.
            if use_live && is_active {
                Self::append_active_backfill(
                    ledger,
                    entry,
                    joined_year.min(current_year),
                    current_year,
                    occupied_career_years,
                    live,
                    &mut live_stats_backfilled,
                );
            }

            let stats =
                Self::current_entry_stats(entry, use_live, is_active, live, live_stats_backfilled);
            if use_live {
                live_applied = true;
            }

            // A departed in-progress-season spell carries its real
            // time-at-club so the collapse rule can drop a days-long
            // phantom. The active spell stays unknown — it is protected
            // as the "where the player is now" row regardless.
            let coverage_days = if is_active || is_anchor {
                None
            } else {
                Some(PlayerStatisticsHistory::spell_coverage_days(
                    &Season::new(row_season_year),
                    entry.joined_date,
                    entry.departed_date,
                ))
            };

            // Unlike coverage, the spell's last day is recorded for the
            // active row too: "still here when the season closes" is the
            // latest a spell can end, which is exactly how the row must
            // sort against the loan the player came back from.
            let spell_end = Some(PlayerStatisticsHistory::spell_last_day(
                &Season::new(row_season_year),
                entry.joined_date,
                entry.departed_date,
            ));

            ledger.push(PlayerStatLedgerEntry {
                seq_id: entry.seq_id,
                season_start_year: row_season_year,
                team_slug: entry.team_slug.clone(),
                team_name: entry.team_name.clone(),
                team_reputation: entry.team_reputation,
                league_slug: entry.league_slug.clone(),
                league_name: entry.league_name.clone(),
                competition_kind: PlayerStatCompetitionKind::League,
                competition_slug: entry.league_slug.clone(),
                is_loan: entry.is_loan,
                transfer_fee: entry.transfer_fee,
                coverage_days,
                spell_end,
                statistics: stats,
            });
        }
    }

    /// Push one synthetic League row per uncovered season between the
    /// active spell's join year and the current year. The first such row
    /// adopts the live counter; the current-year row keeps the
    /// registration only.
    fn append_active_backfill(
        ledger: &mut Vec<PlayerStatLedgerEntry>,
        entry: &CurrentSeasonEntry,
        joined_year: u16,
        current_year: u16,
        occupied_career_years: &FxHashSet<u16>,
        live: &PlayerLiveStatsInput<'_>,
        live_stats_backfilled: &mut bool,
    ) {
        for year in joined_year..current_year {
            if occupied_career_years.contains(&year) {
                continue;
            }
            let adopt_live_here = !*live_stats_backfilled;
            *live_stats_backfilled = true;
            ledger.push(PlayerStatLedgerEntry {
                // seq 0 keeps synthetic span rows out of the
                // seq-based protections and the played-subs
                // "latest row" role.
                seq_id: 0,
                season_start_year: year,
                team_slug: entry.team_slug.clone(),
                team_name: entry.team_name.clone(),
                team_reputation: entry.team_reputation,
                league_slug: entry.league_slug.clone(),
                league_name: entry.league_name.clone(),
                competition_kind: PlayerStatCompetitionKind::League,
                competition_slug: entry.league_slug.clone(),
                is_loan: entry.is_loan,
                transfer_fee: entry.transfer_fee,
                coverage_days: Some(PlayerStatisticsHistory::spell_coverage_days(
                    &Season::new(year),
                    entry.joined_date,
                    None,
                )),
                spell_end: Some(PlayerStatisticsHistory::spell_last_day(
                    &Season::new(year),
                    entry.joined_date,
                    None,
                )),
                statistics: if adopt_live_here {
                    live.league.clone()
                } else {
                    PlayerStatistics::default()
                },
            });
        }
    }

    fn current_entry_stats(
        entry: &CurrentSeasonEntry,
        use_live: bool,
        is_active: bool,
        live: &PlayerLiveStatsInput<'_>,
        live_stats_backfilled: bool,
    ) -> PlayerStatistics {
        if !use_live {
            return entry.statistics.clone();
        }
        if live_stats_backfilled {
            return PlayerStatistics::default();
        }
        if is_active {
            return live.league.clone();
        }
        // Departed fallback anchor: pre-departure games live in the
        // snapshot, post-departure orphaned games in the live counter —
        // disjoint by the departure drain, so the row carries their sum
        // (what the season-end freeze will write for this team).
        let mut merged = entry.statistics.clone();
        merged.merge_from(live.league);
        merged
    }

    /// In-progress-season league games the player made for ANOTHER of his
    /// club's teams. seq_id 0 keeps these below the active home row.
    fn append_secondary_rows(
        ledger: &mut Vec<PlayerStatLedgerEntry>,
        history: &PlayerStatisticsHistory,
    ) {
        for slice in &history.current_secondary {
            if slice.statistics.total_games() == 0 {
                continue;
            }
            ledger.push(PlayerStatLedgerEntry {
                seq_id: 0,
                season_start_year: slice.season_start_year,
                team_slug: slice.team_slug.clone(),
                team_name: slice.team_name.clone(),
                team_reputation: slice.team_reputation,
                league_slug: slice.league_slug.clone(),
                league_name: slice.league_name.clone(),
                competition_kind: PlayerStatCompetitionKind::League,
                competition_slug: slice.league_slug.clone(),
                is_loan: slice.statistics.is_loan_spell(),
                transfer_fee: None,
                coverage_days: None,
                spell_end: None,
                statistics: slice.statistics.clone(),
            });
        }
    }

    /// Live cup, domestic-cup override, and friendly slices, all attributed
    /// to the anchor spell.
    fn append_live_slice_rows(
        ledger: &mut Vec<PlayerStatLedgerEntry>,
        live: &PlayerLiveStatsInput<'_>,
        domestic_cup: Option<&DomesticCupOverride>,
        active_anchor: Option<&(String, String, String, u16, u32)>,
    ) {
        // The domestic-cup override (if any) wins over the live slice
        // with the same slug: cups must be read from exactly one source
        // per render.
        // A records-derived total can fill an older missing slice. A dated
        // team sheet already identifies every side that earned its cup games.
        let domestic_cup = domestic_cup.filter(|d| {
            !live.cups.iter().any(|c| {
                c.competition_slug == d.competition_slug && c.statistics.fielding_side().is_some()
            })
        });
        Self::append_fielding_cup_rows(ledger, live, active_anchor.map_or(0, |a| a.4));
        let domestic_slug = domestic_cup.map(|d| d.competition_slug.as_str());
        let Some((team_slug, league_slug, league_name, season_year, active_seq)) = active_anchor
        else {
            return;
        };

        for slice in live.cups {
            if slice.statistics.fielding_side().is_some()
                || Some(slice.competition_slug) == domestic_slug
            {
                continue;
            }
            if slice.statistics.total_games() == 0 {
                continue;
            }
            ledger.push(PlayerStatLedgerEntry {
                seq_id: *active_seq,
                season_start_year: *season_year,
                team_slug: team_slug.clone(),
                team_name: team_slug.clone(),
                team_reputation: 0,
                league_slug: league_slug.clone(),
                league_name: league_name.clone(),
                competition_kind: PlayerStatCompetitionKind::from_cup_slug(slice.competition_slug),
                competition_slug: slice.competition_slug.to_string(),
                is_loan: false,
                transfer_fee: None,
                coverage_days: None,
                spell_end: None,
                statistics: slice.statistics.clone(),
            });
        }

        // Domestic-cup override (records-sourced).
        if let Some(dc) = domestic_cup
            && dc.statistics.total_games() > 0
        {
            ledger.push(PlayerStatLedgerEntry {
                seq_id: *active_seq,
                season_start_year: *season_year,
                team_slug: team_slug.clone(),
                team_name: team_slug.clone(),
                team_reputation: 0,
                league_slug: league_slug.clone(),
                league_name: league_name.clone(),
                competition_kind: PlayerStatCompetitionKind::DomesticCup,
                competition_slug: dc.competition_slug.clone(),
                is_loan: false,
                transfer_fee: None,
                coverage_days: None,
                spell_end: None,
                statistics: dc.statistics.clone(),
            });
        }

        // Live friendly slice.
        if live.friendly.total_games() > 0 {
            let friendly_slug = if live.friendly_source_slug.is_empty() {
                league_slug.clone()
            } else {
                live.friendly_source_slug.to_string()
            };
            ledger.push(PlayerStatLedgerEntry {
                seq_id: *active_seq,
                season_start_year: *season_year,
                team_slug: team_slug.clone(),
                team_name: team_slug.clone(),
                team_reputation: 0,
                league_slug: league_slug.clone(),
                league_name: league_name.clone(),
                competition_kind: PlayerStatCompetitionKind::Friendly,
                competition_slug: friendly_slug,
                is_loan: false,
                transfer_fee: None,
                coverage_days: None,
                spell_end: None,
                statistics: live.friendly.clone(),
            });
        }
    }

    fn append_fielding_cup_rows(
        ledger: &mut Vec<PlayerStatLedgerEntry>,
        live: &PlayerLiveStatsInput<'_>,
        active_seq: u32,
    ) {
        for slice in live.cups {
            if let Some(side) = slice.statistics.fielding_side() {
                ledger.push(PlayerStatLedgerEntry {
                    seq_id: active_seq,
                    season_start_year: side.season,
                    team_slug: side.side.slug.clone(),
                    team_name: side.side.name.clone(),
                    team_reputation: side.side.reputation,
                    league_slug: side.side.league_slug.clone(),
                    league_name: side.side.league_name.clone(),
                    competition_kind: PlayerStatCompetitionKind::from_cup_slug(
                        slice.competition_slug,
                    ),
                    competition_slug: slice.competition_slug.to_owned(),
                    is_loan: slice.statistics.is_loan_spell(),
                    transfer_fee: None,
                    coverage_days: None,
                    spell_end: None,
                    statistics: slice.statistics.clone(),
                });
            }
        }
    }

    /// The season year the player's still-active spell belongs to — the
    /// boundary `build_ledger` uses to split frozen past seasons from the
    /// in-progress one.
    ///
    /// `Season::from_date` hardcodes an August boundary, but the season-end
    /// snapshot freezes a just-ended season under its CALENDAR year
    /// (`date.year() - 1`) on each league's own season-start day. For a
    /// league whose season starts before August the two disagree for the
    /// whole Jan–Jul window after the snapshot: `from_date` still reports
    /// the season that was just frozen as the "current" one. Using it
    /// directly made `build_ledger` treat the freshly-frozen League rows as
    /// in-progress and hide them (expecting the live counter to carry them);
    /// they only reappeared once the calendar crossed the next August
    /// boundary — the user-reported "history stats hidden until the new
    /// season, especially after a loan return" bug (a returned loanee has no
    /// active spell to fall back on, so the loan row vanishes entirely).
    ///
    /// A League row in the canonical ledger (or legacy `items`) is only ever
    /// written by the season-end drain, so the latest such year is a
    /// definitively COMPLETED season and the current season is at least one
    /// past it. Taking the max of that and the calendar boundary recovers the
    /// true current season without threading per-league season-start
    /// configuration into the projection. Non-League ledger rows are ignored
    /// here: inter-spell drains stamp them with the in-progress season year,
    /// so they are not proof a season has ended.
    /// The earliest season year a spell still sitting in `history.current`
    /// can belong to: one past the last COMPLETED (frozen) League season.
    ///
    /// `Season::from_date` hardcodes an Aug–Jul split, so for a calendar-year
    /// league (Argentina, Brazil, MLS, …) a stint joined in Jan–Jul resolves
    /// to the PRIOR season. But everything left in `current` is current-
    /// campaign by the flush invariant (`flush_stale_entries` /
    /// `flush_prior_season_seeds` move genuinely-past spells to `items`/the
    /// ledger). Clamping a departed stint's row year UP to this floor keeps a
    /// calendar-year campaign in one season row instead of leaking its early
    /// months — and their frozen-row merge — into the season just gone.
    ///
    /// Returns 0 (no clamp) when there is no frozen League history yet: with
    /// nothing frozen, `current_season_year` also falls back to the raw
    /// calendar boundary, so every spell maps consistently and there is
    /// nothing to correct.
    fn season_floor(history: &PlayerStatisticsHistory) -> u16 {
        history.frozen_league_season_floor()
    }

    fn current_season_year(history: &PlayerStatisticsHistory, current_date: NaiveDate) -> u16 {
        Season::from_date(current_date)
            .start_year
            .max(history.frozen_league_season_floor())
    }

    /// The `current` entry the live per-spell counters belong to: the
    /// active (non-departed) spell when one exists, else the LATEST
    /// entry — newest `seq_id`, `joined_date` tiebreaking legacy saves
    /// whose seq is 0 — as a fallback anchor.
    ///
    /// The fallback is what keeps a player parked on a non-senior squad
    /// visible mid-season. Moving to a youth/reserve squad closes the
    /// senior spell and deliberately opens nothing
    /// (`record_intra_club_move`'s senior-only rule), so from that day
    /// until the next season-end re-seed there is NO active entry — yet
    /// the live League counter keeps booking every senior-callup game
    /// (the match recorder routes to the home bucket when no active
    /// spell exists). Without an anchor those games are orphaned:
    /// Overview showed a 0-app League row, the Matches/History pages
    /// showed nothing, while the squad list (which reads the live
    /// counter directly) showed the real tally — the reported Sokolić
    /// U20 case. Anchoring to the latest spell mirrors exactly what the
    /// season-end drain will do with the counter (merge it into the
    /// closing team's row), so the mid-season view agrees with the
    /// eventual freeze.
    ///
    /// Only a latest spell belonging to the IN-PROGRESS campaign may
    /// anchor (same season-clamp the departed-row labeling uses): a
    /// stale entry from a prior campaign — a long-unemployed free agent
    /// no season-end sweep visits — must keep its own season label
    /// instead of being relabeled into a season the player never played.
    fn live_anchor_index(
        history: &PlayerStatisticsHistory,
        current_date: NaiveDate,
    ) -> Option<usize> {
        let active = history
            .current
            .iter()
            .position(|e| e.departed_date.is_none());
        active.or_else(|| {
            let current_year = Self::current_season_year(history, current_date);
            let season_floor = Self::season_floor(history);
            history
                .current
                .iter()
                .enumerate()
                .max_by_key(|(_, e)| (e.seq_id, e.joined_date))
                .filter(|(_, e)| {
                    let campaign = Season::from_date(e.joined_date)
                        .start_year
                        .min(current_year)
                        .max(season_floor);
                    campaign == current_year
                })
                .map(|(idx, _)| idx)
        })
    }

    /// Project the current season's stats into per-competition Overview
    /// rows. Filters the ledger to `Season::from_date(current_date)` and
    /// groups remaining entries by `(competition_kind, competition_slug)`
    /// so the same cup can never appear twice.
    ///
    /// Output order is: League → Friendly → DomesticCup(s) → ContinentalCup(s).
    pub fn player_overview_statistics(
        history: &PlayerStatisticsHistory,
        live: &PlayerLiveStatsInput<'_>,
        domestic_cup: Option<&DomesticCupOverride>,
        current_date: NaiveDate,
    ) -> Vec<PlayerCompetitionStatsRow> {
        let ledger = Self::build_ledger(history, live, domestic_cup, current_date);
        let current_year = Self::current_season_year(history, current_date);
        OverviewAccumulator::collect(ledger, current_year, live, domestic_cup)
            .into_rows(history, current_date)
    }

    /// Project the ledger into History rows, grouped by
    /// `(season_start_year, team_slug, league_slug)`. League and
    /// ContinentalCup and DomesticCup entries fold into the same row;
    /// Friendly entries are excluded by [`counts_toward_career_history`].
    ///
    /// Grouping deliberately ignores the spell's loan flag — a match
    /// is a match regardless of contract type. The row's `is_loan`
    /// label is derived from the League entries in the group (latest
    /// seq_id wins, so a loan-then-permanent rare case shows the most
    /// recent contract). This is what makes the data flow robust: the
    /// only thing the freeze pipeline has to get right is *which team
    /// the matches belong to*, never the loan flag — that's metadata
    /// the row picks up from its own League slice.
    ///
    /// Output is sorted by season-year descending, then by the
    /// [`HistoryRowOrder`] position and the spell's last day, so the
    /// active spell surfaces first and a return sits above the loan it
    /// followed.
    pub fn player_history_rows(
        history: &PlayerStatisticsHistory,
        live: &PlayerLiveStatsInput<'_>,
        current_date: NaiveDate,
    ) -> Vec<PlayerHistoryRow> {
        // History never sources from the records-based domestic cup
        // override. The in-house ledger is the only allowed source for
        // career rows so domestic cups are counted from exactly one
        // source.
        let ledger = Self::build_ledger(history, live, None, current_date);
        let (mut rows, order, row_coverage) =
            Self::collect_history_rows(ledger, &history.loan_returns);

        let protected_seqs = Self::protected_history_seqs(history, current_date);
        let filter = HistoryNoiseFilter::new(&rows, protected_seqs, row_coverage);
        // Drop noise rows: 0-game / no-fee entries that are neither
        // protected nor the sole record of the season.
        rows.retain(|key, row| filter.keeps(key, row));

        let mut result: Vec<PlayerHistoryRow> = order
            .into_iter()
            .filter_map(|key| rows.remove(&key))
            .collect();

        // Continuity gap-fill: every season the player demonstrably
        // existed at a club must surface at least one row, even if the
        // storage layer dropped the seed.
        Self::fill_career_gaps(&mut result);
        Self::order_history_rows(&mut result, history, current_date);
        Self::fold_history_subs(&mut result);
        result
    }

    /// Group the ledger into one row per `(season, team, league)`, in
    /// first-seen order, while accumulating League coverage and the
    /// latest League spell metadata per row.
    fn collect_history_rows(
        ledger: Vec<PlayerStatLedgerEntry>,
        loan_returns: &[LoanReturn],
    ) -> HistoryRows {
        let mut rows: FxHashMap<RowKey, PlayerHistoryRow> = FxHashMap::default();
        let mut order: Vec<RowKey> = Vec::new();
        // Highest seq_id of a LEAGUE entry seen per row. League entries
        // own the spell metadata (is_loan, transfer_fee). Cup / friendly
        // slices carry no loan flag of their own, so they must not
        // overwrite the row's loan label with their hardcoded `false`.
        let mut latest_league_seq: FxHashMap<RowKey, u32> = FxHashMap::default();
        // Summed time-at-club (days within the season window) across the
        // row's League entries.
        let mut row_coverage: FxHashMap<RowKey, Option<u16>> = FxHashMap::default();

        for entry in ledger {
            if !entry.competition_kind.counts_toward_career_history() {
                continue;
            }
            let key = RowKey::from_entry(&entry);
            let row = rows.entry(key.clone()).or_insert_with(|| {
                order.push(key.clone());
                PlayerHistoryRow {
                    seq_id: entry.seq_id,
                    season: Season::new(entry.season_start_year),
                    team_slug: entry.team_slug.clone(),
                    team_name: entry.team_name.clone(),
                    team_reputation: entry.team_reputation,
                    league_slug: entry.league_slug.clone(),
                    league_name: entry.league_name.clone(),
                    is_loan: false,
                    transfer_fee: None,
                    spell_end: None,
                    returned: None,
                    statistics: PlayerStatistics::default(),
                }
            });
            if let Some(event) = loan_returns
                .iter()
                .find(|event| event.parent_seq == entry.seq_id)
                && row
                    .returned
                    .is_none_or(|existing| event.date >= existing.date)
            {
                row.returned = Some(*event);
            }
            row.statistics.merge_from(&entry.statistics);
            row.seq_id = row.seq_id.max(entry.seq_id);
            // The row ends when its LAST spell ended — a club left and
            // rejoined inside one season reads by the later leg.
            row.spell_end = match (row.spell_end, entry.spell_end) {
                (Some(a), Some(b)) => Some(a.max(b)),
                (a, b) => a.or(b),
            };
            // Only League entries are authoritative for is_loan / fee —
            // latest seq_id wins so loan→permanent in the same season
            // shows the player's final contract type.
            if entry.competition_kind == PlayerStatCompetitionKind::League {
                let acc = row_coverage.entry(key.clone()).or_insert(None);
                *acc = match (*acc, entry.coverage_days) {
                    (Some(a), Some(b)) => Some(a.saturating_add(b)),
                    (a, b) => a.or(b),
                };
                let is_new_latest = latest_league_seq
                    .get(&key)
                    .is_none_or(|&prev| entry.seq_id >= prev);
                if is_new_latest {
                    latest_league_seq.insert(key.clone(), entry.seq_id);
                    row.is_loan = entry.is_loan;
                    if entry.transfer_fee.is_some() {
                        row.transfer_fee = entry.transfer_fee;
                    }
                } else if row.transfer_fee.is_none() {
                    row.transfer_fee = entry.transfer_fee;
                }
            }
            if row.team_reputation == 0 && entry.team_reputation > 0 {
                row.team_reputation = entry.team_reputation;
            }
            if row.team_name.is_empty() && !entry.team_name.is_empty() {
                row.team_name = entry.team_name;
            }
            if row.league_name.is_empty() && !entry.league_name.is_empty() {
                row.league_name = entry.league_name;
                row.league_slug = entry.league_slug;
            }
        }
        (rows, order, row_coverage)
    }

    /// The anchor current-season spell is always shown — even at 0 games —
    /// so the renderer can say "this is where the player is right now".
    /// With no active entry (non-senior roster) the latest spell plays that
    /// role. The earliest seq_id in the player's career is protected on a
    /// first/only season so a manual transfer out before any senior game
    /// cannot erase the origin row.
    fn protected_history_seqs(
        history: &PlayerStatisticsHistory,
        current_date: NaiveDate,
    ) -> Vec<u32> {
        let active_seq: Option<u32> =
            Self::live_anchor_index(history, current_date).map(|idx| history.current[idx].seq_id);
        let initial_seq: Option<u32> = if history.items.is_empty() {
            history.current.iter().map(|e| e.seq_id).min()
        } else {
            None
        };
        [active_seq, initial_seq].into_iter().flatten().collect()
    }

    /// Order rows for one season: the active spell on top, then a
    /// continuing home, then ordinary spells, with bare registrations
    /// below. Within a band the spell that ended last comes first.
    fn order_history_rows(
        result: &mut [PlayerHistoryRow],
        history: &PlayerStatisticsHistory,
        current_date: NaiveDate,
    ) {
        let current_year = Self::current_season_year(history, current_date);
        let anchor_entry =
            Self::live_anchor_index(history, current_date).map(|idx| &history.current[idx]);
        let active_row_key: Option<(u16, String, String)> =
            anchor_entry.map(|e| (current_year, e.team_slug.clone(), e.league_slug.clone()));
        // The club the player is registered at RIGHT NOW under a PERMANENT
        // spell (a loan anchor is not a home continuation). Feeds the
        // continuing-home test below.
        let active_home_slug: Option<&str> = anchor_entry
            .filter(|e| !e.is_loan)
            .map(|e| e.team_slug.as_str());

        let seasons_ended_on_loan = Self::seasons_ended_on_loan(result);
        let continuing_homes = Self::continuing_homes(
            result,
            current_year,
            active_home_slug,
            &seasons_ended_on_loan,
        );
        let order = HistoryRowOrder {
            active_row_key,
            seasons_ended_on_loan,
            continuing_homes,
            last_loan_end_by_season: Self::last_loan_ends_by_season(result),
        };
        result.sort_by(|a, b| {
            b.season
                .start_year
                .cmp(&a.season.start_year)
                .then_with(|| order.rank(b).cmp(&order.rank(a)))
                .then_with(|| b.spell_end.cmp(&a.spell_end))
                .then(b.seq_id.cmp(&a.seq_id))
        });
    }

    /// Seasons the player was still OUT ON LOAN when they closed —
    /// proven either by a loan spell that ran to the season's last day,
    /// or by a loan at the same club carrying into the next season. NO
    /// home row of such a season can be the returned-and-stayed spell.
    fn seasons_ended_on_loan(result: &[PlayerHistoryRow]) -> FxHashSet<u16> {
        let loan_seasons: FxHashSet<(u16, &str)> = result
            .iter()
            .filter(|r| r.is_loan)
            .map(|r| (r.season.start_year, r.team_slug.as_str()))
            .collect();
        result
            .iter()
            .filter(|r| r.is_loan)
            .filter(|r| {
                r.spell_end.is_some_and(|day| day >= r.season.end_date())
                    || loan_seasons.contains(&(r.season.start_year + 1, r.team_slug.as_str()))
            })
            .map(|r| r.season.start_year)
            .collect()
    }

    /// The latest known end day of a loan spell per season. Used to tell a
    /// bare parent row the player returned to AFTER the loan from a bare
    /// parent registration that sat before or alongside it.
    fn last_loan_ends_by_season(result: &[PlayerHistoryRow]) -> FxHashMap<u16, NaiveDate> {
        let mut ends: FxHashMap<u16, NaiveDate> = FxHashMap::default();
        for row in result.iter().filter(|row| row.is_loan) {
            if let Some(end) = row.spell_end {
                ends.entry(row.season.start_year)
                    .and_modify(|known| *known = (*known).max(end))
                    .or_insert(end);
            }
        }
        ends
    }

    /// Home rows that continue into the next season with real content (or
    /// into the club the player is at today) — a return that stuck.
    fn continuing_homes(
        result: &[PlayerHistoryRow],
        current_year: u16,
        active_home_slug: Option<&str>,
        seasons_ended_on_loan: &FxHashSet<u16>,
    ) -> FxHashSet<(u16, String, String)> {
        let non_loan_seasons: FxHashSet<(u16, &str)> = result
            .iter()
            .filter(|r| !r.is_loan)
            .map(|r| (r.season.start_year, r.team_slug.as_str()))
            .collect();
        let non_loan_content_seasons: FxHashSet<(u16, &str)> = result
            .iter()
            .filter(|r| !r.is_loan && (r.statistics.total_games() > 0 || r.transfer_fee.is_some()))
            .map(|r| (r.season.start_year, r.team_slug.as_str()))
            .collect();
        result
            .iter()
            .filter(|r| {
                if r.is_loan || seasons_ended_on_loan.contains(&r.season.start_year) {
                    return false;
                }
                let next = (r.season.start_year + 1, r.team_slug.as_str());
                let this_content = r.statistics.total_games() > 0 || r.transfer_fee.is_some();
                // "He is there now" is content in its own right. The
                // season this row continues into is the CURRENT one, and
                // its 0 apps only mean the campaign has barely started.
                let next_is_current_club = current_year == r.season.start_year + 1
                    && active_home_slug.is_some_and(|slug| slug == r.team_slug);
                non_loan_seasons.contains(&next)
                    && (this_content
                        || non_loan_content_seasons.contains(&next)
                        || next_is_current_club)
            })
            .map(|r| {
                (
                    r.season.start_year,
                    r.team_slug.clone(),
                    r.league_slug.clone(),
                )
            })
            .collect()
    }

    fn fold_history_subs(result: &mut [PlayerHistoryRow]) {
        // Played-subs roll into played for all but the latest row, so
        // historical lines render as a single "appearances" column. The
        // most recent row keeps subs as a separate column per the UI.
        if let Some(max_seq) = result.iter().map(|r| r.seq_id).max() {
            for row in result.iter_mut() {
                if row.seq_id != max_seq && row.statistics.played_subs > 0 {
                    row.statistics.played += row.statistics.played_subs;
                    row.statistics.played_subs = 0;
                }
            }
        }
    }

    /// Insert 0-app placeholder rows for any year a player demonstrably
    /// spent at the same non-loan team — bracketed by two existing
    /// non-loan rows for that team — but for which no row of any kind
    /// survived storage. Defensive: the storage pipeline already does
    /// gap-fill at season-end, but a missed-snapshot / trivial-stint
    /// drop can still erase a quiet year; the projection patches it so
    /// the rule "every season the player existed at a club shows at
    /// least one row" holds at render time.
    fn fill_career_gaps(rows: &mut Vec<PlayerHistoryRow>) {
        if rows.is_empty() {
            return;
        }
        // Years that already carry SOME row (loan or otherwise) — those
        // are not gaps; the player accounted for that season elsewhere
        // (e.g. a loan-out spell or a different-team row).
        let occupied_years: rustc_hash::FxHashSet<u16> =
            rows.iter().map(|r| r.season.start_year).collect();

        // The career span is bounded by the player's actual rows: we
        // only fill *internal* gaps, never before the first season or
        // after the last. A gap year inside the span means the storage
        // pipeline dropped the season's seed (missed snapshot, trivial-
        // stint filter) even though the player demonstrably existed at a
        // club on both sides of it.
        let min_year = rows.iter().map(|r| r.season.start_year).min().unwrap();
        let max_year = rows.iter().map(|r| r.season.start_year).max().unwrap();

        // Non-loan rows are the "career home" anchors a placeholder is
        // attributed to: a synthetic gap row continues the most recent
        // home club (carry-forward), falling back to the earliest home
        // after the gap when the gap precedes the player's first non-loan
        // season. A loan row is never used as an anchor — synthesising a
        // phantom loan would misrepresent the spell — so a career made up
        // entirely of loans gets no fill (there's no home to attribute).
        let mut homes: Vec<&PlayerHistoryRow> = rows.iter().filter(|r| !r.is_loan).collect();
        if homes.is_empty() {
            return;
        }
        homes.sort_by_key(|r| r.season.start_year);

        let mut additions: Vec<PlayerHistoryRow> = Vec::new();
        for year in (min_year.saturating_add(1))..max_year {
            if occupied_years.contains(&year) {
                continue;
            }
            let anchor = homes
                .iter()
                .rev()
                .find(|h| h.season.start_year < year)
                .or_else(|| homes.iter().find(|h| h.season.start_year > year));
            let anchor = match anchor {
                Some(a) => *a,
                None => continue,
            };
            additions.push(PlayerHistoryRow {
                // Synthetic rows take seq_id 0 so the played-subs rollup
                // below never treats them as the latest row — that role
                // belongs to a real seq.
                seq_id: 0,
                spell_end: None,
                season: Season::new(year),
                team_slug: anchor.team_slug.clone(),
                team_name: anchor.team_name.clone(),
                team_reputation: anchor.team_reputation,
                league_slug: anchor.league_slug.clone(),
                league_name: anchor.league_name.clone(),
                is_loan: false,
                transfer_fee: None,
                returned: None,
                statistics: PlayerStatistics::default(),
            });
        }
        rows.extend(additions);
    }

    /// Career totals across the rendered History rows. Uses the same
    /// minutes-weighted ledger as [`PlayerStatistics::merge_from`] so
    /// the average rating cell is the weighted blend, not a flat mean.
    pub fn player_history_totals(rows: &[PlayerHistoryRow]) -> PlayerStatistics {
        let mut total = PlayerStatistics::default();
        for row in rows {
            total.merge_from(&row.statistics);
        }
        total
    }

    /// Project the ledger into per-row competition breakdowns for the
    /// History page accordion. The output is keyed identically to
    /// [`Self::player_history_rows`] — `(season_start_year, team_slug,
    /// league_slug)` — so the renderer can pair each main row with its
    /// breakdown.
    ///
    /// Each breakdown aggregates ledger entries by
    /// `(competition_kind, competition_slug)`, so per-cup tournaments
    /// (Champions League vs Europa League, FA Cup vs League Cup)
    /// surface as separate lines. The `competition_slug` is preserved
    /// on the output so the renderer can resolve a human-readable
    /// name from SimulatorData.
    ///
    /// Loan flag is NOT part of the key: cup / friendly entries don't
    /// carry the loan flag (a match is a match), so all match records
    /// for a given `(year, team, league)` fold into one breakdown
    /// regardless of which contract they were played under. The
    /// breakdown's `is_loan` mirrors the row's `is_loan`, derived from
    /// the latest League entry in the group.
    ///
    /// Lines with zero appearances are dropped except for the League
    /// row, which is synthesised at 0 apps when missing so every row
    /// surfaces SOMETHING in the accordion. Kinds are sorted League →
    /// ContinentalCup → DomesticCup → Friendly; within a kind, lines
    /// keep their first-seen insertion order.
    pub fn player_history_breakdowns(
        history: &PlayerStatisticsHistory,
        live: &PlayerLiveStatsInput<'_>,
        current_date: NaiveDate,
    ) -> Vec<PlayerHistoryRowBreakdown> {
        let ledger = Self::build_ledger(history, live, None, current_date);
        let (mut breakdowns, order) = Self::collect_breakdowns(ledger);
        Self::normalize_breakdowns(&mut breakdowns);
        order
            .into_iter()
            .filter_map(|key| breakdowns.remove(&key))
            .collect()
    }

    /// Aggregate ledger entries into one breakdown per row, keeping the
    /// first-seen order and the latest League entry's loan label.
    fn collect_breakdowns(
        ledger: Vec<PlayerStatLedgerEntry>,
    ) -> (FxHashMap<RowKey, PlayerHistoryRowBreakdown>, Vec<RowKey>) {
        let mut breakdowns: FxHashMap<RowKey, PlayerHistoryRowBreakdown> = FxHashMap::default();
        let mut order: Vec<RowKey> = Vec::new();
        // Mirror the row's "latest League entry wins" rule for the
        // breakdown's is_loan flag, so the row and its breakdown stay
        // in lock-step on the loan label.
        let mut latest_league_seq: FxHashMap<RowKey, u32> = FxHashMap::default();

        for entry in ledger {
            let key = RowKey::from_entry(&entry);
            let breakdown = breakdowns.entry(key.clone()).or_insert_with(|| {
                order.push(key.clone());
                PlayerHistoryRowBreakdown {
                    season_start_year: entry.season_start_year,
                    team_slug: entry.team_slug.clone(),
                    league_slug: entry.league_slug.clone(),
                    is_loan: false,
                    competitions: Vec::new(),
                }
            });
            if entry.competition_kind == PlayerStatCompetitionKind::League {
                let is_new_latest = latest_league_seq
                    .get(&key)
                    .is_none_or(|&prev| entry.seq_id >= prev);
                if is_new_latest {
                    latest_league_seq.insert(key.clone(), entry.seq_id);
                    breakdown.is_loan = entry.is_loan;
                }
            }
            if let Some(row) = breakdown.competitions.iter_mut().find(|r| {
                r.competition_kind == entry.competition_kind
                    && r.competition_slug == entry.competition_slug
            }) {
                row.statistics.merge_from(&entry.statistics);
            } else {
                breakdown.competitions.push(PlayerCompetitionStatsRow {
                    competition_kind: entry.competition_kind,
                    competition_slug: entry.competition_slug.clone(),
                    competition_name: String::new(),
                    statistics: entry.statistics,
                });
            }
        }
        (breakdowns, order)
    }

    /// Drop zero-appearance non-League lines, synthesise the League line
    /// when missing, and sort by the page's kind order.
    fn normalize_breakdowns(breakdowns: &mut FxHashMap<RowKey, PlayerHistoryRowBreakdown>) {
        for breakdown in breakdowns.values_mut() {
            breakdown.competitions.retain(|c| {
                c.competition_kind == PlayerStatCompetitionKind::League
                    || c.statistics.total_games() > 0
            });
            if !breakdown
                .competitions
                .iter()
                .any(|c| c.competition_kind == PlayerStatCompetitionKind::League)
            {
                breakdown.competitions.push(PlayerCompetitionStatsRow {
                    competition_kind: PlayerStatCompetitionKind::League,
                    competition_slug: breakdown.league_slug.clone(),
                    competition_name: String::new(),
                    statistics: PlayerStatistics::default(),
                });
            }
            // Stable kind order, preserve insertion order within a kind
            // so two continental cups appear in the order they were
            // first written to the ledger.
            breakdown
                .competitions
                .sort_by_key(|c| Self::competition_kind_order(c.competition_kind));
        }
    }

    fn competition_kind_order(kind: PlayerStatCompetitionKind) -> u8 {
        match kind {
            PlayerStatCompetitionKind::League => 0,
            PlayerStatCompetitionKind::ContinentalCup => 1,
            PlayerStatCompetitionKind::DomesticCup | PlayerStatCompetitionKind::UnspecifiedCup => 2,
            PlayerStatCompetitionKind::Friendly => 3,
        }
    }

    /// Display name for an Overview cup row, given its slug. The
    /// projection prefers a name supplied by the caller (live slice or
    /// domestic-cup override) over slug echoing.
    fn resolve_cup_name(
        slug: &str,
        live: &PlayerLiveStatsInput<'_>,
        domestic_cup: Option<&DomesticCupOverride>,
    ) -> String {
        if let Some(dc) = domestic_cup
            && dc.competition_slug == slug
        {
            return dc.competition_name.clone();
        }
        for slice in live.cups {
            if slice.competition_slug == slug {
                return slice.competition_name.clone();
            }
        }
        // Last-resort fallback: a ledger entry from a previous spell
        // whose cup isn't part of the current club's live data and
        // isn't this country's configured domestic cup. Without a
        // matching name source, present the slug in Title Case so the
        // page reads "Copa Paraguay" instead of leaking the raw
        // kebab-case "copa-paraguay" identifier.
        Self::titlecase_slug(slug)
    }
}

impl PlayerStatisticsProjection {
    /// Convert a kebab-case competition slug into a presentable Title Case
    /// display string. Pure string transformation — no locale awareness —
    /// since this only runs when every other name source has missed and
    /// we'd otherwise leak the raw slug to the page.
    fn titlecase_slug(slug: &str) -> String {
        if slug.is_empty() {
            return String::new();
        }
        slug.split('-')
            .filter(|part| !part.is_empty())
            .map(|part| {
                let mut chars = part.chars();
                match chars.next() {
                    None => String::new(),
                    Some(first) => {
                        let rest: String = chars.collect();
                        format!("{}{}", first.to_uppercase(), rest)
                    }
                }
            })
            .collect::<Vec<_>>()
            .join(" ")
    }
}

impl PlayerStatisticsHistory {
    fn league_anchor_for(
        &self,
        season_year: u16,
        team_slug: &str,
    ) -> Option<(u32, String, String)> {
        self.items
            .iter()
            .filter(|item| item.season.start_year == season_year && item.team_slug == team_slug)
            .max_by_key(|item| item.seq_id)
            .map(|item| {
                (
                    item.seq_id,
                    item.league_slug.clone(),
                    item.league_name.clone(),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::club::player::statistics::history::{
        ContinentalSeasonStats, CurrentSeasonEntry, PlayerStatisticsHistoryItem,
    };
    use crate::club::player::statistics::ledger::{LiveCupSlice, LoanReturnCause};
    use crate::club::player::statistics::types::TeamInfo;
    use crate::continent::competitions::CHAMPIONS_LEAGUE_SLUG;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    fn stats(played: u16, goals: u16) -> PlayerStatistics {
        PlayerStatistics {
            played,
            goals,
            ..Default::default()
        }
    }

    fn stats_with_subs(played: u16, played_subs: u16, goals: u16) -> PlayerStatistics {
        let mut s = stats(played, goals);
        s.played_subs = played_subs;
        s
    }

    fn frozen(year: u16, slug: &str, played: u16, goals: u16) -> PlayerStatisticsHistoryItem {
        PlayerStatisticsHistoryItem {
            season: Season::new(year),
            team_name: slug.to_string(),
            team_slug: slug.to_string(),
            team_reputation: 5_000,
            league_name: "League".to_string(),
            league_slug: "league".to_string(),
            is_loan: false,
            transfer_fee: None,
            statistics: stats(played, goals),
            seq_id: year as u32,
        }
    }

    fn frozen_in_league(
        year: u16,
        slug: &str,
        league_slug: &str,
        played: u16,
        goals: u16,
        seq_id: u32,
    ) -> PlayerStatisticsHistoryItem {
        PlayerStatisticsHistoryItem {
            season: Season::new(year),
            team_name: slug.to_string(),
            team_slug: slug.to_string(),
            team_reputation: 5_000,
            league_name: league_slug.to_string(),
            league_slug: league_slug.to_string(),
            is_loan: false,
            transfer_fee: None,
            statistics: stats(played, goals),
            seq_id,
        }
    }

    fn current_entry(
        slug: &str,
        joined: NaiveDate,
        departed: Option<NaiveDate>,
    ) -> CurrentSeasonEntry {
        CurrentSeasonEntry {
            team_name: slug.to_string(),
            team_slug: slug.to_string(),
            team_reputation: 5_000,
            league_name: "League".to_string(),
            league_slug: "league".to_string(),
            is_loan: false,
            transfer_fee: None,
            statistics: PlayerStatistics::default(),
            joined_date: joined,
            departed_date: departed,
            seq_id: 100,
        }
    }

    fn empty_live<'a>(empty: &'a PlayerStatistics) -> PlayerLiveStatsInput<'a> {
        PlayerLiveStatsInput {
            league: empty,
            friendly: empty,
            cups: &[],
            friendly_source_slug: "",
        }
    }

    fn _team(slug: &str) -> TeamInfo {
        TeamInfo {
            name: slug.to_string(),
            slug: slug.to_string(),
            reputation: 5_000,
            league_name: "League".to_string(),
            league_slug: "league".to_string(),
        }
    }

    #[test]
    fn overview_filters_to_current_season_only() {
        let hist = PlayerStatisticsHistory::from_items(vec![
            frozen(2024, "juventus", 30, 8),
            frozen(2025, "juventus", 28, 6),
        ]);
        let empty_stats = PlayerStatistics::default();
        let live = empty_live(&empty_stats);
        let rows = PlayerStatisticsProjection::player_overview_statistics(
            &hist,
            &live,
            None,
            d(2027, 1, 15),
        );
        // No current-season ledger entry → no League row. Past
        // frozen rows must never bleed into the Overview.
        assert!(rows.is_empty(), "Overview must filter to current season");
    }

    #[test]
    fn overview_aggregates_current_season_league_and_continental() {
        let mut hist = PlayerStatisticsHistory::new();
        hist.current
            .push(current_entry("juventus", d(2026, 8, 1), None));

        let live_league = stats(20, 5);
        let live_friendly = PlayerStatistics::default();
        let live_continental = stats(7, 3);
        let cups = vec![LiveCupSlice {
            competition_slug: CHAMPIONS_LEAGUE_SLUG,
            competition_name: "Champions League".to_string(),
            statistics: &live_continental,
        }];
        let live = PlayerLiveStatsInput {
            league: &live_league,
            friendly: &live_friendly,
            cups: &cups,
            friendly_source_slug: "",
        };

        let rows = PlayerStatisticsProjection::player_overview_statistics(
            &hist,
            &live,
            None,
            d(2026, 10, 1),
        );

        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].competition_kind, PlayerStatCompetitionKind::League);
        assert_eq!(rows[0].statistics.played, 20);
        assert_eq!(rows[0].statistics.goals, 5);
        assert_eq!(
            rows[1].competition_kind,
            PlayerStatCompetitionKind::ContinentalCup
        );
        assert_eq!(rows[1].statistics.played, 7);
        assert_eq!(rows[1].statistics.goals, 3);
    }

    #[test]
    fn overview_domestic_cup_override_replaces_live_slice() {
        let mut hist = PlayerStatisticsHistory::new();
        hist.current
            .push(current_entry("juventus", d(2026, 8, 1), None));

        let live_league = PlayerStatistics::default();
        let live_friendly = PlayerStatistics::default();
        // Live per-spell domestic cup (drained mid-season → unreliable).
        let live_domestic = stats(2, 0);
        let cups = vec![LiveCupSlice {
            competition_slug: "coppa-italia",
            competition_name: "Coppa Italia".to_string(),
            statistics: &live_domestic,
        }];
        let live = PlayerLiveStatsInput {
            league: &live_league,
            friendly: &live_friendly,
            cups: &cups,
            friendly_source_slug: "",
        };
        let override_stats = stats(5, 1);
        let dc = DomesticCupOverride {
            competition_slug: "coppa-italia".to_string(),
            competition_name: "Coppa Italia".to_string(),
            statistics: override_stats,
        };

        let rows = PlayerStatisticsProjection::player_overview_statistics(
            &hist,
            &live,
            Some(&dc),
            d(2026, 10, 1),
        );

        let cup_row = rows
            .iter()
            .find(|r| r.competition_kind == PlayerStatCompetitionKind::DomesticCup)
            .expect("expected a domestic cup row");
        assert_eq!(
            cup_row.statistics.played, 5,
            "override (records source) must beat the live per-spell slice"
        );
        assert_eq!(cup_row.statistics.goals, 1);
        // And it must not also appear under the live slice's slug.
        assert_eq!(
            rows.iter()
                .filter(|r| r.competition_slug == "coppa-italia")
                .count(),
            1
        );
    }

    #[test]
    fn history_groups_seasons_by_team_and_loan_flag() {
        let hist = PlayerStatisticsHistory::from_items(vec![
            frozen(2024, "juventus", 30, 8),
            frozen(2025, "juventus", 28, 6),
        ]);
        let empty_stats = PlayerStatistics::default();
        let live = empty_live(&empty_stats);
        let rows = PlayerStatisticsProjection::player_history_rows(&hist, &live, d(2026, 9, 1));
        // Sorted desc by season — most recent first.
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].season.start_year, 2025);
        assert_eq!(rows[1].season.start_year, 2024);
    }

    #[test]
    fn empty_reserve_home_row_is_hidden_behind_the_loan() {
        // User-reported repro (Ruslan Pichienko): a reserve-home player's
        // "Spartak Moscow 2" parent row rendered ABOVE the "Dinamo
        // Vladivostok" loan that chronologically came first in the same
        // 2026/27 season. Root cause: after the Vladivostok loan returned,
        // the player landed on the Main team and
        // `move_loan_returns_to_reserve` opened a FRESH reserve spell, so
        // the season-long home row took a seq_id (30) higher than the loan
        // it contained (20). The home row is a 0-app, no-fee registration,
        // so the visible loan now represents the season and the phantom
        // reserve row is hidden entirely.
        let mut hist = PlayerStatisticsHistory::new();
        // Frozen 2026/27: the earlier loan (low seq) + the inflated home row.
        hist.season_ledger.push(PlayerStatLedgerEntry {
            seq_id: 20,
            season_start_year: 2026,
            team_slug: "dinamo-vladivostok".to_string(),
            team_name: "Dinamo Vladivostok".to_string(),
            team_reputation: 100,
            league_slug: "second-division-a-silver".to_string(),
            league_name: "Second Division A Silver".to_string(),
            competition_kind: PlayerStatCompetitionKind::League,
            competition_slug: "second-division-a-silver".to_string(),
            is_loan: true,
            transfer_fee: Some(0.0),
            coverage_days: None,
            spell_end: None,
            statistics: PlayerStatistics::default(),
        });
        hist.season_ledger.push(PlayerStatLedgerEntry {
            // Inflated by the post-loan-return reserve re-placement.
            seq_id: 30,
            season_start_year: 2026,
            team_slug: "spartak-moscow-2".to_string(),
            team_name: "Spartak Moscow 2".to_string(),
            team_reputation: 200,
            league_slug: "second-division-b2".to_string(),
            league_name: "Second Division B2".to_string(),
            competition_kind: PlayerStatCompetitionKind::League,
            competition_slug: "second-division-b2".to_string(),
            is_loan: false,
            transfer_fee: None,
            coverage_days: None,
            spell_end: None,
            statistics: PlayerStatistics::default(),
        });
        // Active 2027/28 spell on a fresh loan.
        hist.current.push(CurrentSeasonEntry {
            team_name: "Dinamo Vologda".to_string(),
            team_slug: "dinamo-vologda".to_string(),
            team_reputation: 100,
            league_name: "Second Division B2".to_string(),
            league_slug: "second-division-b2".to_string(),
            is_loan: true,
            transfer_fee: Some(0.0),
            statistics: PlayerStatistics::default(),
            joined_date: d(2027, 7, 7),
            departed_date: None,
            seq_id: 40,
        });

        let live_league = stats(3, 0);
        let live_friendly = PlayerStatistics::default();
        let live = PlayerLiveStatsInput {
            league: &live_league,
            friendly: &live_friendly,
            cups: &[],
            friendly_source_slug: "",
        };

        let rows = PlayerStatisticsProjection::player_history_rows(&hist, &live, d(2027, 10, 1));

        assert_eq!(
            order_of(&rows),
            expect(&[
                ("dinamo-vologda", 2027, true),
                ("dinamo-vladivostok", 2026, true),
            ]),
            "the empty reserve home row must not survive beside the loan"
        );
    }

    // ---- Loan/return within-season ordering battery -------------------
    //
    // These pin the intra-season order of a loan spell against the
    // owning-club (home) row across every loan-timing shape we simulate:
    // mid-season recall/return, a short loan inside a season-long home
    // spell, a loan that carries into the next season, a transient return
    // before a transfer, full-season loans, and several loans in one year.
    //
    // The governing rule (see `player_history_rows`): within a season a
    // home row that CONTINUES into the next season (the player returned and
    // STAYED) sorts ABOVE the loan it followed; otherwise the loan sorts on
    // top (mirroring the reserve-bounce case above). `seq_id` only breaks
    // ties inside the same rank, because a post-return reserve re-place can
    // corrupt it.

    fn ledger_league(
        seq_id: u32,
        year: u16,
        slug: &str,
        league_slug: &str,
        is_loan: bool,
        played: u16,
    ) -> PlayerStatLedgerEntry {
        PlayerStatLedgerEntry {
            seq_id,
            season_start_year: year,
            team_slug: slug.to_string(),
            team_name: slug.to_string(),
            team_reputation: 1_000,
            league_slug: league_slug.to_string(),
            league_name: league_slug.to_string(),
            competition_kind: PlayerStatCompetitionKind::League,
            competition_slug: league_slug.to_string(),
            is_loan,
            transfer_fee: if is_loan { Some(0.0) } else { None },
            coverage_days: None,
            spell_end: None,
            statistics: stats(played, 0),
        }
    }

    fn active_home(slug: &str, league_slug: &str, year: u16, seq_id: u32) -> CurrentSeasonEntry {
        CurrentSeasonEntry {
            team_name: slug.to_string(),
            team_slug: slug.to_string(),
            team_reputation: 1_000,
            league_name: league_slug.to_string(),
            league_slug: league_slug.to_string(),
            is_loan: false,
            transfer_fee: None,
            statistics: PlayerStatistics::default(),
            joined_date: d(year as i32, 7, 1),
            departed_date: None,
            seq_id,
        }
    }

    fn active_loan(slug: &str, league_slug: &str, year: u16, seq_id: u32) -> CurrentSeasonEntry {
        let mut e = active_home(slug, league_slug, year, seq_id);
        e.is_loan = true;
        e.transfer_fee = Some(0.0);
        e
    }

    // Top→bottom (team_slug, season_start_year, is_loan) of the rendered
    // history rows — the exact order a reader sees on the page.
    fn order_of(rows: &[PlayerHistoryRow]) -> Vec<(String, u16, bool)> {
        rows.iter()
            .map(|r| (r.team_slug.clone(), r.season.start_year, r.is_loan))
            .collect()
    }

    fn expect(rows: &[(&str, u16, bool)]) -> Vec<(String, u16, bool)> {
        rows.iter()
            .map(|(s, y, l)| (s.to_string(), *y, *l))
            .collect()
    }

    // ---- Shape-matrix invariant suite --------------------------------
    //
    // The named tests above pin individual reports. This fixture
    // enumerates the loan/return shape matrix instead: each case renders a
    // career and the shared assertions check the projection invariants, so
    // the next report is a missing shape rather than another rule.

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum LoanSurvival {
        Visible,
        ZeroDay,
        Tail,
    }

    /// One point in the career-history shape matrix. Defaults describe a
    /// single visible loan season followed by an empty parent return.
    #[derive(Debug, Clone)]
    struct HistoryShape {
        label: &'static str,
        loan_seasons: u16,
        first_year: u16,
        final_loan_end: NaiveDate,
        parent_offset: u16,
        parent_end: NaiveDate,
        parent_played: u16,
        parent_fee: Option<f64>,
        parent_coverage: Option<u16>,
        parent_is_origin: bool,
        prior_played_season: bool,
        returned_event: bool,
        loan_survival: LoanSurvival,
        loan_played: u16,
        parent_slug: &'static str,
        parent_league: &'static str,
        borrower_slug: &'static str,
        borrower_league: &'static str,
        parent_visible: bool,
    }

    impl Default for HistoryShape {
        fn default() -> Self {
            Self {
                label: "default",
                loan_seasons: 1,
                first_year: 2026,
                final_loan_end: d(2027, 9, 30),
                parent_offset: 0,
                parent_end: d(2028, 5, 31),
                parent_played: 0,
                parent_fee: None,
                parent_coverage: Some(240),
                parent_is_origin: false,
                prior_played_season: true,
                returned_event: false,
                loan_survival: LoanSurvival::Visible,
                loan_played: 20,
                parent_slug: "juventus",
                parent_league: "serie-a",
                borrower_slug: "river-plate",
                borrower_league: "primera",
                parent_visible: false,
            }
        }
    }

    impl HistoryShape {
        fn last_loan_year(&self) -> u16 {
            self.first_year + self.loan_seasons.saturating_sub(1)
        }

        fn parent_year(&self) -> u16 {
            if self.parent_is_origin {
                self.first_year
            } else {
                self.last_loan_year() + self.parent_offset
            }
        }

        fn loan_visible(&self, index: u16) -> bool {
            match self.loan_survival {
                LoanSurvival::Visible => true,
                LoanSurvival::ZeroDay => false,
                LoanSurvival::Tail => index + 1 < self.loan_seasons,
            }
        }

        fn render(&self) -> Vec<PlayerHistoryRow> {
            let mut hist = PlayerStatisticsHistory::new();
            let mut seq = 1u32;
            if self.prior_played_season {
                hist.season_ledger.push(ledger_league(
                    seq,
                    self.first_year - 1,
                    self.parent_slug,
                    self.parent_league,
                    false,
                    20,
                ));
                seq += 1;
            }
            if self.parent_is_origin {
                let mut origin = ledger_league(
                    seq,
                    self.first_year,
                    self.parent_slug,
                    self.parent_league,
                    false,
                    self.parent_played,
                );
                origin.transfer_fee = self.parent_fee;
                origin.coverage_days = self.parent_coverage;
                origin.spell_end = Some(self.parent_end);
                hist.season_ledger.push(origin);
                seq += 1;
            }
            for index in 0..self.loan_seasons {
                let year = self.first_year + index;
                let (played, coverage) = match self.loan_survival {
                    LoanSurvival::Visible => (self.loan_played, Some(200)),
                    LoanSurvival::ZeroDay => (0, Some(0)),
                    LoanSurvival::Tail if index + 1 == self.loan_seasons => (0, Some(10)),
                    LoanSurvival::Tail => (self.loan_played, Some(200)),
                };
                let mut loan = ledger_league(
                    seq,
                    year,
                    self.borrower_slug,
                    self.borrower_league,
                    true,
                    played,
                );
                loan.coverage_days = coverage;
                loan.spell_end = Some(if index + 1 == self.loan_seasons {
                    self.final_loan_end
                } else {
                    Season::new(year).end_date()
                });
                hist.season_ledger.push(loan);
                seq += 1;
            }
            if !self.parent_is_origin {
                let mut parent = ledger_league(
                    seq,
                    self.parent_year(),
                    self.parent_slug,
                    self.parent_league,
                    false,
                    self.parent_played,
                );
                parent.transfer_fee = self.parent_fee;
                parent.coverage_days = self.parent_coverage;
                parent.spell_end = Some(self.parent_end);
                hist.season_ledger.push(parent);
                if self.returned_event {
                    hist.loan_returns.push(LoanReturn {
                        parent_seq: seq,
                        date: self.parent_end,
                        cause: LoanReturnCause::EndOfSpell,
                    });
                }
            }
            let empty = PlayerStatistics::default();
            let live = empty_live(&empty);
            let max_year = self.parent_year().max(self.last_loan_year());
            PlayerStatisticsProjection::player_history_rows(
                &hist,
                &live,
                d(max_year as i32 + 1, 10, 1),
            )
        }

        fn parent_row<'a>(&self, rows: &'a [PlayerHistoryRow]) -> Option<&'a PlayerHistoryRow> {
            rows.iter().find(|row| {
                !row.is_loan
                    && row.team_slug == self.parent_slug
                    && row.season.start_year == self.parent_year()
            })
        }

        fn assert_invariants(&self) {
            let rows = self.render();
            assert_eq!(
                self.parent_row(&rows).is_some(),
                self.parent_visible,
                "{}: parent visibility mismatch; rows: {:?}",
                self.label,
                order_of(&rows)
            );
            self.assert_loans(&rows);
            self.assert_representatives(&rows);
            self.assert_no_empty_parent_beside_loan(&rows);
            self.assert_returns_order_above_loans(&rows);
            self.assert_consecutive_loans_adjacent(&rows);
            self.assert_return_event_does_not_reveal();
        }

        fn assert_loans(&self, rows: &[PlayerHistoryRow]) {
            for index in 0..self.loan_seasons {
                let year = self.first_year + index;
                let loan = rows.iter().find(|row| {
                    row.is_loan
                        && row.team_slug == self.borrower_slug
                        && row.season.start_year == year
                });
                assert_eq!(
                    loan.is_some(),
                    self.loan_visible(index),
                    "{}: loan row for {year} visibility mismatch; rows: {:?}",
                    self.label,
                    order_of(rows)
                );
            }
        }

        fn assert_representatives(&self, rows: &[PlayerHistoryRow]) {
            for index in 0..self.loan_seasons {
                if self.loan_visible(index) {
                    continue;
                }
                let year = self.first_year + index;
                assert!(
                    rows.iter().any(|row| row.season.start_year == year),
                    "{}: dropped loan left {year} without a representative; rows: {:?}",
                    self.label,
                    order_of(rows)
                );
            }
        }

        fn assert_no_empty_parent_beside_loan(&self, rows: &[PlayerHistoryRow]) {
            let debut_year = rows.iter().map(|row| row.season.start_year).min();
            let origin_seq = rows
                .iter()
                .filter(|row| Some(row.season.start_year) == debut_year)
                .map(|row| row.seq_id)
                .min();
            for row in rows.iter().filter(|row| {
                !row.is_loan && row.statistics.total_games() == 0 && row.transfer_fee.is_none()
            }) {
                let is_origin =
                    Some(row.season.start_year) == debut_year && Some(row.seq_id) == origin_seq;
                if is_origin {
                    continue;
                }
                let visible_loan = rows
                    .iter()
                    .any(|other| other.is_loan && other.season.start_year == row.season.start_year);
                assert!(
                    !visible_loan,
                    "{}: empty parent row {} {} shown beside a visible loan; rows: {:?}",
                    self.label,
                    row.team_slug,
                    row.season.start_year,
                    order_of(rows)
                );
            }
        }

        fn assert_returns_order_above_loans(&self, rows: &[PlayerHistoryRow]) {
            for (index, row) in rows.iter().enumerate() {
                if row.is_loan || row.returned.is_none() {
                    continue;
                }
                let has_evidence = row.statistics.total_games() > 0 || row.transfer_fee.is_some();
                if !has_evidence {
                    continue;
                }
                let Some(loan_index) = rows.iter().position(|other| {
                    other.is_loan && other.season.start_year == row.season.start_year
                }) else {
                    continue;
                };
                assert!(
                    index < loan_index,
                    "{}: visible return row {} {} must rank above its loan; rows: {:?}",
                    self.label,
                    row.team_slug,
                    row.season.start_year,
                    order_of(rows)
                );
            }
        }

        fn assert_consecutive_loans_adjacent(&self, rows: &[PlayerHistoryRow]) {
            let loan_positions: Vec<(u16, usize)> = rows
                .iter()
                .enumerate()
                .filter(|(_, row)| row.is_loan && row.team_slug == self.borrower_slug)
                .map(|(index, row)| (row.season.start_year, index))
                .collect();
            for pair in loan_positions.windows(2) {
                let (later_year, later_index) = pair[0];
                let (earlier_year, earlier_index) = pair[1];
                if later_year == earlier_year + 1 {
                    assert_eq!(
                        later_index + 1,
                        earlier_index,
                        "{}: consecutive loan seasons {later_year}/{earlier_year} are not adjacent; rows: {:?}",
                        self.label,
                        order_of(rows)
                    );
                }
            }
        }

        fn assert_return_event_does_not_reveal(&self) {
            let rows = self.render();
            if self.parent_row(&rows).is_some()
                || self.parent_played > 0
                || self.parent_fee.is_some()
                || self.parent_is_origin
            {
                return;
            }
            let mut with_return = self.clone();
            with_return.returned_event = true;
            let revealed = with_return.render();
            assert!(
                with_return.parent_row(&revealed).is_none(),
                "{}: adding a return event revealed an empty parent row; rows: {:?}",
                self.label,
                order_of(&revealed)
            );
        }
    }

    fn history_shape_cases() -> Vec<HistoryShape> {
        vec![
            HistoryShape {
                label: "one loan, empty early return",
                ..Default::default()
            },
            HistoryShape {
                label: "one loan, empty mid-season return",
                final_loan_end: d(2027, 12, 15),
                parent_coverage: Some(168),
                ..Default::default()
            },
            HistoryShape {
                label: "one loan, empty last-day return",
                final_loan_end: d(2028, 5, 31),
                parent_coverage: None,
                ..Default::default()
            },
            HistoryShape {
                label: "one loan, empty return next season",
                final_loan_end: d(2027, 5, 31),
                parent_offset: 1,
                parent_end: d(2028, 5, 31),
                parent_coverage: Some(300),
                parent_visible: true,
                ..Default::default()
            },
            HistoryShape {
                label: "two loans, empty early return",
                loan_seasons: 2,
                final_loan_end: d(2027, 9, 30),
                parent_coverage: Some(243),
                ..Default::default()
            },
            HistoryShape {
                label: "two loans, empty mid-season return",
                loan_seasons: 2,
                final_loan_end: d(2027, 12, 15),
                parent_coverage: Some(168),
                ..Default::default()
            },
            HistoryShape {
                label: "two loans, empty last-day return",
                loan_seasons: 2,
                final_loan_end: d(2028, 5, 31),
                parent_coverage: None,
                ..Default::default()
            },
            HistoryShape {
                label: "two loans, empty return next season",
                loan_seasons: 2,
                final_loan_end: d(2028, 5, 31),
                parent_offset: 1,
                parent_end: d(2029, 5, 31),
                parent_coverage: Some(300),
                parent_visible: true,
                ..Default::default()
            },
            HistoryShape {
                label: "three loans, empty mid-season return",
                loan_seasons: 3,
                final_loan_end: d(2028, 12, 15),
                parent_coverage: Some(168),
                ..Default::default()
            },
            HistoryShape {
                label: "one loan, one official appearance",
                parent_played: 1,
                parent_coverage: Some(10),
                returned_event: true,
                parent_visible: true,
                ..Default::default()
            },
            HistoryShape {
                label: "one loan, many appearances",
                parent_played: 30,
                parent_coverage: Some(10),
                returned_event: true,
                parent_visible: true,
                ..Default::default()
            },
            HistoryShape {
                label: "one loan, fee-backed parent spell",
                parent_fee: Some(1_000_000.0),
                parent_coverage: Some(10),
                returned_event: true,
                parent_visible: true,
                ..Default::default()
            },
            HistoryShape {
                label: "one loan, debut origin registration",
                parent_is_origin: true,
                prior_played_season: false,
                parent_coverage: None,
                parent_visible: true,
                ..Default::default()
            },
            HistoryShape {
                label: "one loan, zero-day loan dropped, parent sole record",
                loan_survival: LoanSurvival::ZeroDay,
                loan_played: 0,
                parent_coverage: None,
                parent_visible: true,
                ..Default::default()
            },
            HistoryShape {
                label: "two loans, tail dropped, parent sole record",
                loan_seasons: 2,
                loan_survival: LoanSurvival::Tail,
                parent_coverage: None,
                parent_visible: true,
                ..Default::default()
            },
            HistoryShape {
                label: "one loan with no appearances is still shown",
                loan_played: 0,
                parent_coverage: Some(240),
                ..Default::default()
            },
            HistoryShape {
                label: "youth Main alias parent row",
                parent_slug: "krasnodar",
                parent_league: "russian-premier-league",
                borrower_slug: "kuban",
                borrower_league: "russian-second-league",
                ..Default::default()
            },
            HistoryShape {
                label: "calendar-year borrower",
                final_loan_end: d(2026, 12, 15),
                parent_end: d(2027, 5, 31),
                parent_coverage: Some(168),
                parent_slug: "bari",
                parent_league: "serie-c",
                ..Default::default()
            },
            HistoryShape {
                label: "quiet season above 40% coverage",
                loan_seasons: 0,
                parent_coverage: Some(200),
                parent_end: d(2027, 5, 31),
                parent_visible: true,
                ..Default::default()
            },
            HistoryShape {
                label: "quiet season below 40% coverage",
                loan_seasons: 0,
                parent_coverage: Some(20),
                parent_end: d(2027, 5, 31),
                ..Default::default()
            },
        ]
    }

    #[test]
    fn history_shape_invariants_hold_across_the_matrix() {
        for shape in history_shape_cases() {
            shape.assert_invariants();
        }
    }

    #[test]
    fn mid_season_return_that_sticks_sorts_home_above_loan() {
        // Luciano Sokolić repro. Owned by River Plate, on loan at Toulouse
        // across 2028/29 and into 2029/30 (20 apps), then recalled/returned
        // MID-2029/30 to River Plate (5 apps) and STAYS — 2030/31 is River
        // Plate too. The 2029/30 return is the later, ongoing spell, so it
        // must sort ABOVE the Toulouse loan it followed. The Toulouse loan
        // deliberately carries a HIGHER seq_id than the River Plate return,
        // so the fix cannot lean on seq_id to rescue the order.
        let mut hist = PlayerStatisticsHistory::new();
        hist.season_ledger
            .push(ledger_league(1, 2028, "toulouse", "ligue-1", true, 35));
        hist.season_ledger
            .push(ledger_league(3, 2029, "toulouse", "ligue-1", true, 20));
        hist.season_ledger
            .push(ledger_league(2, 2029, "river-plate", "primera", false, 5));
        hist.current
            .push(active_home("river-plate", "primera", 2030, 4));

        let live_league = stats(19, 2);
        let live_friendly = PlayerStatistics::default();
        let live = PlayerLiveStatsInput {
            league: &live_league,
            friendly: &live_friendly,
            cups: &[],
            friendly_source_slug: "",
        };

        let rows = PlayerStatisticsProjection::player_history_rows(&hist, &live, d(2031, 3, 1));
        assert_eq!(
            order_of(&rows),
            expect(&[
                ("river-plate", 2030, false),
                ("river-plate", 2029, false),
                ("toulouse", 2029, true),
                ("toulouse", 2028, true),
            ]),
            "return that stuck must group both River Plate rows on top, both \
             Toulouse loans below"
        );
    }

    #[test]
    fn season_long_home_with_short_mid_loan_that_sticks_sorts_home_above_loan() {
        // The player is home at River Plate essentially all season (30 apps),
        // with a short mid-season loan to Toulouse (6 apps), then stays at
        // River Plate into the next year. The home base owns the top slot.
        // Home carries the LOWER seq (opened pre-loan) — the old is_loan
        // tiebreaker would wrongly float the loan above it.
        let mut hist = PlayerStatisticsHistory::new();
        hist.season_ledger
            .push(ledger_league(1, 2029, "river-plate", "primera", false, 30));
        hist.season_ledger
            .push(ledger_league(2, 2029, "toulouse", "ligue-1", true, 6));
        hist.current
            .push(active_home("river-plate", "primera", 2030, 3));

        let live_league = stats(25, 4);
        let live_friendly = PlayerStatistics::default();
        let live = PlayerLiveStatsInput {
            league: &live_league,
            friendly: &live_friendly,
            cups: &[],
            friendly_source_slug: "",
        };

        let rows = PlayerStatisticsProjection::player_history_rows(&hist, &live, d(2031, 3, 1));
        assert_eq!(
            order_of(&rows),
            expect(&[
                ("river-plate", 2030, false),
                ("river-plate", 2029, false),
                ("toulouse", 2029, true),
            ]),
        );
    }

    #[test]
    fn home_then_loan_that_continues_keeps_loan_on_top() {
        // Home first (River Plate, 8 apps), then loaned to Toulouse mid-season
        // (15 apps) and the loan CARRIES into the next season (still Toulouse).
        // The loan is the later, ongoing spell, so it stays above the home row
        // it followed — the home did not continue, so no promotion happens.
        let mut hist = PlayerStatisticsHistory::new();
        hist.season_ledger
            .push(ledger_league(1, 2029, "river-plate", "primera", false, 8));
        hist.season_ledger
            .push(ledger_league(2, 2029, "toulouse", "ligue-1", true, 15));
        hist.current
            .push(active_loan("toulouse", "ligue-1", 2030, 3));

        let live_league = stats(20, 3);
        let live_friendly = PlayerStatistics::default();
        let live = PlayerLiveStatsInput {
            league: &live_league,
            friendly: &live_friendly,
            cups: &[],
            friendly_source_slug: "",
        };

        let rows = PlayerStatisticsProjection::player_history_rows(&hist, &live, d(2031, 3, 1));
        assert_eq!(
            order_of(&rows),
            expect(&[
                ("toulouse", 2030, true),
                ("toulouse", 2029, true),
                ("river-plate", 2029, false),
            ]),
        );
    }

    #[test]
    fn transient_return_before_transfer_still_reads_in_order() {
        // A return that did NOT stick: back at River Plate mid-2029/30 (5 apps),
        // then transferred to a DIFFERENT club (Boca) for 2030/31. The return
        // earns no "continuing home" promotion — River Plate owns no later
        // season — but it is not paperwork either: he came back and PLAYED, and
        // he was still there when the season closed, so the chronology stands
        // and the spell he ended the year in leads it. (Contrast the reserve
        // bounce-back, where the home row is a 0-app registration and sinks
        // below the loan.)
        let mut hist = PlayerStatisticsHistory::new();
        hist.season_ledger
            .push(ledger_league(2, 2029, "toulouse", "ligue-1", true, 20));
        hist.season_ledger
            .push(ledger_league(3, 2029, "river-plate", "primera", false, 5));
        hist.current
            .push(active_home("boca-juniors", "primera", 2030, 4));

        let live_league = stats(30, 6);
        let live_friendly = PlayerStatistics::default();
        let live = PlayerLiveStatsInput {
            league: &live_league,
            friendly: &live_friendly,
            cups: &[],
            friendly_source_slug: "",
        };

        let rows = PlayerStatisticsProjection::player_history_rows(&hist, &live, d(2031, 3, 1));
        assert_eq!(
            order_of(&rows),
            expect(&[
                ("boca-juniors", 2030, false),
                ("river-plate", 2029, false),
                ("toulouse", 2029, true),
            ]),
        );
    }

    #[test]
    fn full_season_loans_then_sticking_return_order_by_season() {
        // Two clean full-season loans to Toulouse (returns at each season end,
        // so no split home row those years), then a permanent return to River
        // Plate. This is the plain "River Plate / Toulouse / Toulouse" shape.
        let mut hist = PlayerStatisticsHistory::new();
        hist.season_ledger
            .push(ledger_league(1, 2028, "toulouse", "ligue-1", true, 35));
        hist.season_ledger
            .push(ledger_league(2, 2029, "toulouse", "ligue-1", true, 30));
        hist.current
            .push(active_home("river-plate", "primera", 2030, 3));

        let live_league = stats(19, 2);
        let live_friendly = PlayerStatistics::default();
        let live = PlayerLiveStatsInput {
            league: &live_league,
            friendly: &live_friendly,
            cups: &[],
            friendly_source_slug: "",
        };

        let rows = PlayerStatisticsProjection::player_history_rows(&hist, &live, d(2031, 3, 1));
        assert_eq!(
            order_of(&rows),
            expect(&[
                ("river-plate", 2030, false),
                ("toulouse", 2029, true),
                ("toulouse", 2028, true),
            ]),
        );
    }

    #[test]
    fn multiple_mid_season_loans_then_sticking_return_order_loans_by_recency() {
        // Three spells in one 2029/30 season: loaned to Danubio (early, 8),
        // recalled and loaned to Toulouse (mid, 6), recalled and back home at
        // River Plate (late, 5) where he STAYS. Home tops the season; the two
        // loans fall below it in reverse-chronological (seq desc) order.
        let mut hist = PlayerStatisticsHistory::new();
        hist.season_ledger.push(ledger_league(
            2,
            2029,
            "danubio",
            "uruguay-primera",
            true,
            8,
        ));
        hist.season_ledger
            .push(ledger_league(3, 2029, "toulouse", "ligue-1", true, 6));
        hist.season_ledger
            .push(ledger_league(4, 2029, "river-plate", "primera", false, 5));
        hist.current
            .push(active_home("river-plate", "primera", 2030, 5));

        let live_league = stats(19, 2);
        let live_friendly = PlayerStatistics::default();
        let live = PlayerLiveStatsInput {
            league: &live_league,
            friendly: &live_friendly,
            cups: &[],
            friendly_source_slug: "",
        };

        let rows = PlayerStatisticsProjection::player_history_rows(&hist, &live, d(2031, 3, 1));
        assert_eq!(
            order_of(&rows),
            expect(&[
                ("river-plate", 2030, false),
                ("river-plate", 2029, false),
                ("toulouse", 2029, true),
                ("danubio", 2029, true),
            ]),
        );
    }

    #[test]
    fn perpetual_loanee_zero_app_parent_sorts_below_its_loan() {
        // Sebastiano Nava repro: a Juventus player repeatedly loaned to
        // Palermo, who never actually appears for Juventus. In 2026/27 he is
        // registered at Juventus (0 apps — his debut/origin row) and loaned
        // to Palermo; 2027/28 is a quiet Juventus season with NO loan (0 apps,
        // the sole record of that year); 2028/29 is the active Palermo loan.
        //
        // The 2026/27 Juventus row trivially "continues" into the 2027/28
        // Juventus row, so the continuing-home heuristic used to promote it
        // ABOVE the 2026/27 Palermo loan — splitting the loans and rendering
        // `Juventus` on top of `Palermo Loan`. A 0-app parent registration is
        // NOT a returned-and-stayed home spell: the loan is the season's real
        // story and must stay on top.
        let mut hist = PlayerStatisticsHistory::new();
        hist.season_ledger
            .push(ledger_league(1, 2026, "juventus", "serie-a", false, 0));
        hist.season_ledger
            .push(ledger_league(2, 2026, "palermo", "serie-b", true, 30));
        hist.season_ledger
            .push(ledger_league(3, 2027, "juventus", "serie-a", false, 0));
        hist.current
            .push(active_loan("palermo", "serie-b", 2028, 4));

        let live_league = stats(20, 3);
        let live_friendly = PlayerStatistics::default();
        let live = PlayerLiveStatsInput {
            league: &live_league,
            friendly: &live_friendly,
            cups: &[],
            friendly_source_slug: "",
        };

        let rows = PlayerStatisticsProjection::player_history_rows(&hist, &live, d(2029, 3, 1));
        assert_eq!(
            order_of(&rows),
            expect(&[
                ("palermo", 2028, true),
                ("juventus", 2027, false),
                ("palermo", 2026, true),
                ("juventus", 2026, false),
            ]),
            "a 0-app parent registration must sort below the loan it accompanies, \
             even though a later same-club home row makes it trivially 'continue'"
        );
    }

    #[test]
    fn free_signing_that_sticks_sorts_above_same_season_loan() {
        // Luciano Sokolić repro #2 (live-page data): three loan seasons at
        // Palermo, then mid-2028/29 — while the loan wound down — a FREE
        // signing for a brand-new club (Slavia Prague, 0 apps that season,
        // fee `Some(0.0)`), which carries the next season as his active
        // club. The 2028/29 Slavia row is the later, ongoing spell and must
        // sit ABOVE the Palermo loan so the reader can trace the current
        // club straight down the page. It has 0 apps, so the continuing-home
        // rule must accept its signing fee as the "real content" signal — a
        // registration-only re-seed always carries `transfer_fee: None`.
        let mut hist = PlayerStatisticsHistory::new();
        hist.season_ledger
            .push(ledger_league(0, 2026, "river-plate", "primera", false, 0));
        hist.season_ledger
            .push(ledger_league(1, 2026, "palermo", "serie-b", true, 38));
        hist.season_ledger
            .push(ledger_league(2, 2027, "palermo", "serie-b", true, 40));
        hist.season_ledger
            .push(ledger_league(3, 2028, "palermo", "serie-b", true, 17));
        let mut slavia_signing =
            ledger_league(4, 2028, "slavia-prague", "czech-first-league", false, 0);
        slavia_signing.transfer_fee = Some(0.0); // "Free" — a real signing event
        hist.season_ledger.push(slavia_signing);
        // Active 2029/30 spell at the new club, no apps yet.
        hist.current
            .push(active_home("slavia-prague", "czech-first-league", 2029, 5));

        let live_league = PlayerStatistics::default();
        let live_friendly = PlayerStatistics::default();
        let live = PlayerLiveStatsInput {
            league: &live_league,
            friendly: &live_friendly,
            cups: &[],
            friendly_source_slug: "",
        };

        let rows = PlayerStatisticsProjection::player_history_rows(&hist, &live, d(2029, 9, 1));
        assert_eq!(
            order_of(&rows),
            expect(&[
                ("slavia-prague", 2029, false),
                ("slavia-prague", 2028, false),
                ("palermo", 2028, true),
                ("palermo", 2027, true),
                ("palermo", 2026, true),
                ("river-plate", 2026, false),
            ]),
            "a 0-app free signing that carries the next season must sort above \
             the same-season loan it followed"
        );
    }

    #[test]
    fn returned_from_loan_active_parent_tops_current_season() {
        // Report-2 follow-up (same Palermo/Juventus family): after a
        // multi-season loan the player RETURNS to his parent club, which
        // becomes the active current-season spell (0 apps — "where he is
        // now"). Within 2028/29 he played the season on loan at Palermo
        // and then came back, so the parent-return row must sit ABOVE the
        // finished loan (reverse-chronological, current club first). The
        // loan-outranks-home rule is for PAST seasons and must not float
        // the just-ended loan above the club he now plays for.
        let mut hist = PlayerStatisticsHistory::new();
        // Origin + the first two loan seasons, frozen.
        hist.season_ledger
            .push(ledger_league(0, 2026, "juventus", "serie-a", false, 0));
        hist.season_ledger
            .push(ledger_league(1, 2026, "palermo", "serie-b", true, 37));
        hist.season_ledger
            .push(ledger_league(2, 2027, "palermo", "serie-b", true, 33));
        // Current season 2028/29: the loan just ended (departed, 34 apps)
        // and the player is back at Juventus (active, 0 apps).
        hist.current.push(CurrentSeasonEntry {
            team_name: "Palermo".to_string(),
            team_slug: "palermo".to_string(),
            team_reputation: 100,
            league_name: "Serie B".to_string(),
            league_slug: "serie-b".to_string(),
            is_loan: true,
            transfer_fee: Some(0.0),
            statistics: stats(34, 0),
            joined_date: d(2028, 8, 1),
            departed_date: Some(d(2029, 5, 20)),
            seq_id: 3,
        });
        hist.current.push(CurrentSeasonEntry {
            team_name: "Juventus".to_string(),
            team_slug: "juventus".to_string(),
            team_reputation: 5_000,
            league_name: "Serie A".to_string(),
            league_slug: "serie-a".to_string(),
            is_loan: false,
            transfer_fee: None,
            statistics: PlayerStatistics::default(),
            joined_date: d(2029, 5, 21),
            departed_date: None,
            seq_id: 4,
        });

        let live_league = PlayerStatistics::default(); // active Juventus, 0 apps
        let live_friendly = PlayerStatistics::default();
        let live = PlayerLiveStatsInput {
            league: &live_league,
            friendly: &live_friendly,
            cups: &[],
            friendly_source_slug: "",
        };

        let rows = PlayerStatisticsProjection::player_history_rows(&hist, &live, d(2029, 6, 1));
        assert_eq!(
            order_of(&rows),
            expect(&[
                ("juventus", 2028, false),
                ("palermo", 2028, true),
                ("palermo", 2027, true),
                ("palermo", 2026, true),
                ("juventus", 2026, false),
            ]),
            "the active parent-return row must top the current season, above the \
             loan the player just finished"
        );
    }

    #[test]
    fn empty_return_home_is_hidden_after_the_season_rolls_over() {
        // Fernando Gimenez repro (live player page): a Nacional player spends
        // three seasons on loan at Inter, the loan ends inside 2034/35, and he
        // goes home. The season then rolls over. His 2034/35 Nacional return
        // row has 0 apps, so the visible Inter loan represents that season and
        // the empty parent row stays hidden. The 2035/36 Nacional row is the
        // active permanent spell and remains as "where he is now".
        let mut hist = PlayerStatisticsHistory::new();
        hist.season_ledger
            .push(ledger_league(1, 2032, "inter", "serie-a", true, 43));
        hist.season_ledger
            .push(ledger_league(2, 2033, "inter", "serie-a", true, 33));
        hist.season_ledger
            .push(ledger_league(3, 2034, "inter", "serie-a", true, 17));
        // The empty return leg, kept previously by the coverage rule.
        let mut back_home = ledger_league(4, 2034, "nacional", "primera-division", false, 0);
        back_home.coverage_days = Some(160);
        hist.season_ledger.push(back_home);
        hist.current
            .push(active_home("nacional", "primera-division", 2035, 5));

        let live_league = PlayerStatistics::default();
        let live_friendly = PlayerStatistics::default();
        let live = PlayerLiveStatsInput {
            league: &live_league,
            friendly: &live_friendly,
            cups: &[],
            friendly_source_slug: "",
        };

        let rows = PlayerStatisticsProjection::player_history_rows(&hist, &live, d(2035, 10, 1));
        assert_eq!(
            order_of(&rows),
            expect(&[
                ("nacional", 2035, false),
                ("inter", 2034, true),
                ("inter", 2033, true),
                ("inter", 2032, true),
            ]),
            "the active parent spell stays, but the empty return row must not \
             outrank the loan it followed"
        );
    }

    #[test]
    fn bare_parent_return_after_the_loan_is_hidden_and_keeps_loan_seasons_together() {
        // Reported Sokolić/Bari shape: a 2026/27 Bari loan, a 2027/28
        // Bari loan, and a 0-app River Plate return whose spell ended after
        // the loan. The Bari loan represents the season; the empty parent
        // registration is hidden even though it covered most of the season,
        // and the two Bari loan seasons stay adjacent.
        let mut hist = PlayerStatisticsHistory::new();
        let mut first_loan = ledger_league(1, 2026, "bari", "serie-c", true, 30);
        first_loan.spell_end = Some(d(2027, 5, 31));
        hist.season_ledger.push(first_loan);
        let mut second_loan = ledger_league(2, 2027, "bari", "serie-c", true, 13);
        second_loan.spell_end = Some(d(2027, 12, 15));
        hist.season_ledger.push(second_loan);
        // The ledger clamps a spell's last day to the season window: River's
        // real return runs 15 Dec–21 Jul, recorded as 31 May 2028.
        let mut returned = ledger_league(3, 2027, "river-plate", "primera", false, 0);
        returned.spell_end = Some(d(2028, 5, 31));
        returned.coverage_days = Some(168);
        hist.season_ledger.push(returned);

        let empty = PlayerStatistics::default();
        let live = empty_live(&empty);
        let rows = PlayerStatisticsProjection::player_history_rows(&hist, &live, d(2028, 11, 6));

        assert_eq!(
            order_of(&rows),
            expect(&[("bari", 2027, true), ("bari", 2026, true)]),
            "the loan alone must represent the season, keeping the two Bari \
             loan seasons together"
        );
    }

    #[test]
    fn recorded_return_without_parent_appearances_keeps_the_loan_years_together() {
        // Two Bari loan seasons, then a River return recorded as an event.
        // The event is an ordering fact, not evidence: the 0-app parent row
        // stays hidden and the two loan years remain adjacent.
        let mut hist = PlayerStatisticsHistory::new();
        let mut first_loan = ledger_league(1, 2026, "bari", "serie-c", true, 30);
        first_loan.spell_end = Some(d(2027, 5, 31));
        hist.season_ledger.push(first_loan);
        let mut second_loan = ledger_league(2, 2027, "bari", "serie-c", true, 13);
        second_loan.spell_end = Some(d(2027, 12, 15));
        hist.season_ledger.push(second_loan);
        let mut returned = ledger_league(3, 2027, "river-plate", "primera", false, 0);
        returned.spell_end = Some(d(2028, 5, 31));
        returned.coverage_days = Some(168);
        hist.season_ledger.push(returned);
        hist.loan_returns.push(LoanReturn {
            parent_seq: 3,
            date: d(2027, 12, 15),
            cause: LoanReturnCause::EndOfSpell,
        });

        let empty = PlayerStatistics::default();
        let live = empty_live(&empty);
        let rows = PlayerStatisticsProjection::player_history_rows(&hist, &live, d(2028, 11, 6));

        assert_eq!(
            order_of(&rows),
            expect(&[("bari", 2027, true), ("bari", 2026, true)]),
            "a recorded return cannot make an empty parent row visible; both \
             loan years stay adjacent"
        );
    }

    #[test]
    fn a_recorded_return_does_not_rescue_an_empty_parent_registration() {
        // The parent registration carries a return event but its stored
        // spell_end is only the loan's own end day. The event proves the
        // chronology, not a spell: with no appearances and no fee beside a
        // visible loan, the parent row stays hidden.
        let mut hist = PlayerStatisticsHistory::new();
        let mut loan = ledger_league(1, 2026, "bari", "serie-c", true, 30);
        loan.spell_end = Some(d(2027, 5, 31));
        hist.season_ledger.push(loan);
        let mut returned = ledger_league(2, 2026, "river-plate", "primera", false, 0);
        returned.spell_end = Some(d(2027, 5, 31));
        returned.coverage_days = Some(200);
        hist.season_ledger.push(returned);
        hist.loan_returns.push(LoanReturn {
            parent_seq: 2,
            date: d(2027, 5, 31),
            cause: LoanReturnCause::EndOfSpell,
        });

        let empty = PlayerStatistics::default();
        let live = empty_live(&empty);
        let rows = PlayerStatisticsProjection::player_history_rows(&hist, &live, d(2027, 11, 1));

        assert_eq!(
            order_of(&rows),
            expect(&[("bari", 2026, true)]),
            "a recorded return must not promote a 0-app parent registration"
        );
    }

    #[test]
    fn empty_parent_return_covering_most_of_the_season_is_hidden_beside_loan() {
        // The reported Nava shape: a visible loan represents the season and
        // the parent registration that follows covers most of it, but the
        // player never appeared for the parent and paid no fee. Coverage is
        // not evidence, so the parent row must stay hidden.
        let mut hist = PlayerStatisticsHistory::new();
        hist.season_ledger
            .push(ledger_league(1, 2025, "juventus", "serie-a", false, 20));
        let mut loan = ledger_league(2, 2026, "river-plate", "primera", true, 0);
        loan.coverage_days = Some(200);
        loan.spell_end = Some(d(2026, 10, 1));
        hist.season_ledger.push(loan);
        let mut parent = ledger_league(3, 2026, "juventus", "serie-a", false, 0);
        parent.spell_end = Some(d(2027, 5, 31));
        parent.coverage_days = Some(240);
        hist.season_ledger.push(parent);

        let empty = PlayerStatistics::default();
        let live = empty_live(&empty);
        let rows = PlayerStatisticsProjection::player_history_rows(&hist, &live, d(2027, 11, 1));

        assert_eq!(
            order_of(&rows),
            expect(&[("river-plate", 2026, true), ("juventus", 2025, false),]),
            "a bare parent return must not surface above a visible loan"
        );
    }

    #[test]
    fn dropped_zero_day_loan_leaves_the_bare_parent_row_as_sole_record() {
        // The loan row is a zero-day artifact and will not render. The
        // parent row is then the season's only record, so the loan must not
        // act as a visibility gate.
        let mut hist = PlayerStatisticsHistory::new();
        hist.season_ledger
            .push(ledger_league(1, 2024, "juventus", "serie-a", false, 20));
        hist.season_ledger
            .push(ledger_league(2, 2025, "juventus", "serie-a", false, 0));
        let mut loan = ledger_league(3, 2025, "river-plate", "primera", true, 0);
        loan.coverage_days = Some(0);
        hist.season_ledger.push(loan);

        let empty = PlayerStatistics::default();
        let live = empty_live(&empty);
        let rows = PlayerStatisticsProjection::player_history_rows(&hist, &live, d(2026, 11, 1));

        assert_eq!(
            order_of(&rows),
            expect(&[("juventus", 2025, false), ("juventus", 2024, false)]),
            "a dropped loan must not erase the parent row that remains"
        );
    }

    #[test]
    fn one_official_parent_appearance_keeps_the_return_above_the_loan() {
        // A single official senior appearance is evidence. The row stays,
        // and its later spell end keeps it above the loan. A prior season
        // keeps the 2026/27 rows from becoming the career origin.
        let mut hist = PlayerStatisticsHistory::new();
        hist.season_ledger
            .push(ledger_league(1, 2025, "juventus", "serie-a", false, 20));
        let mut loan = ledger_league(2, 2026, "river-plate", "primera", true, 0);
        loan.coverage_days = Some(200);
        loan.spell_end = Some(d(2026, 10, 1));
        hist.season_ledger.push(loan);
        let mut parent = ledger_league(3, 2026, "juventus", "serie-a", false, 1);
        parent.spell_end = Some(d(2027, 5, 31));
        parent.coverage_days = Some(10);
        hist.season_ledger.push(parent);

        let empty = PlayerStatistics::default();
        let live = empty_live(&empty);
        let rows = PlayerStatisticsProjection::player_history_rows(&hist, &live, d(2027, 11, 1));

        assert_eq!(
            order_of(&rows),
            expect(&[
                ("juventus", 2026, false),
                ("river-plate", 2026, true),
                ("juventus", 2025, false),
            ]),
            "one official appearance proves the parent spell, so it sits above the loan"
        );
    }

    #[test]
    fn a_friendly_only_parent_slate_does_not_keep_the_empty_return_row() {
        // Friendlies do not count in career history. A parent row with only
        // friendly games is still an empty registration and stays hidden
        // beside a visible loan.
        let mut hist = PlayerStatisticsHistory::new();
        hist.season_ledger
            .push(ledger_league(1, 2025, "juventus", "serie-a", false, 20));
        let mut loan = ledger_league(2, 2026, "river-plate", "primera", true, 0);
        loan.coverage_days = Some(200);
        loan.spell_end = Some(d(2026, 10, 1));
        hist.season_ledger.push(loan);
        let mut parent = ledger_league(3, 2026, "juventus", "serie-a", false, 0);
        parent.spell_end = Some(d(2027, 5, 31));
        parent.coverage_days = Some(240);
        hist.season_ledger.push(parent);
        let mut friendly = ledger_league(4, 2026, "juventus", "serie-a", false, 3);
        friendly.competition_kind = PlayerStatCompetitionKind::Friendly;
        friendly.competition_slug = "friendly".to_string();
        hist.season_ledger.push(friendly);

        let empty = PlayerStatistics::default();
        let live = empty_live(&empty);
        let rows = PlayerStatisticsProjection::player_history_rows(&hist, &live, d(2027, 11, 1));

        assert_eq!(
            order_of(&rows),
            expect(&[("river-plate", 2026, true), ("juventus", 2025, false),]),
            "friendly appearances are not history evidence for a parent row"
        );
    }

    #[test]
    fn legacy_return_with_appearances_uses_dates() {
        // A history written before return events existed still places a
        // parent spell that ends after the loan above that loan. The row has
        // real appearances, so visibility does not depend on the event.
        let mut hist = PlayerStatisticsHistory::new();
        let mut loan = ledger_league(1, 2026, "bari", "serie-c", true, 30);
        loan.spell_end = Some(d(2026, 12, 15));
        hist.season_ledger.push(loan);
        let mut returned = ledger_league(2, 2026, "river-plate", "primera", false, 4);
        returned.spell_end = Some(d(2027, 5, 31));
        hist.season_ledger.push(returned);

        let empty = PlayerStatistics::default();
        let live = empty_live(&empty);
        let rows = PlayerStatisticsProjection::player_history_rows(&hist, &live, d(2027, 11, 1));

        assert_eq!(
            order_of(&rows),
            expect(&[("river-plate", 2026, false), ("bari", 2026, true),]),
            "the chronological fallback must still order a legacy parent spell"
        );
    }

    #[test]
    fn legacy_empty_return_beside_a_loan_is_hidden() {
        // The same date shape without appearances: the date fallback proves
        // chronology, not a spell, so the parent row stays hidden.
        let mut hist = PlayerStatisticsHistory::new();
        let mut loan = ledger_league(1, 2026, "bari", "serie-c", true, 30);
        loan.spell_end = Some(d(2026, 12, 15));
        hist.season_ledger.push(loan);
        let mut returned = ledger_league(2, 2026, "river-plate", "primera", false, 0);
        returned.spell_end = Some(d(2027, 5, 31));
        returned.coverage_days = Some(168);
        hist.season_ledger.push(returned);

        let empty = PlayerStatistics::default();
        let live = empty_live(&empty);
        let rows = PlayerStatisticsProjection::player_history_rows(&hist, &live, d(2027, 11, 1));

        assert_eq!(
            order_of(&rows),
            expect(&[("bari", 2026, true)]),
            "a legacy 0-app return beside a visible loan must not be shown"
        );
    }

    #[test]
    fn parent_spell_before_the_loan_stays_below_it() {
        // A real pre-loan parent spell (it has appearances, so the filter
        // keeps it) precedes the loan and must stay below it even when its
        // seq_id is inflated by a later re-placement.
        let mut hist = PlayerStatisticsHistory::new();
        let mut parent = ledger_league(9, 2026, "river-plate", "primera", false, 4);
        parent.spell_end = Some(d(2026, 8, 6));
        hist.season_ledger.push(parent);
        let mut loan = ledger_league(2, 2026, "bari", "serie-c", true, 30);
        loan.spell_end = Some(d(2027, 5, 31));
        hist.season_ledger.push(loan);
        hist.current
            .push(active_home("river-plate", "primera", 2027, 10));

        let empty = PlayerStatistics::default();
        let live = empty_live(&empty);
        let rows = PlayerStatisticsProjection::player_history_rows(&hist, &live, d(2027, 10, 1));

        assert_eq!(
            order_of(&rows),
            expect(&[
                ("river-plate", 2027, false),
                ("bari", 2026, true),
                ("river-plate", 2026, false),
            ]),
            "a pre-loan parent spell must not float above the loan that followed"
        );
    }

    /// A 2026/27 Bari loan plus a 2027/28 Bari loan, then a River return in
    /// the final season. `final_loan_end`, `return_end`, the return's apps
    /// and its coverage vary to place the return at each point of the season.
    fn two_season_loan_with_return(
        final_loan_end: NaiveDate,
        return_end: NaiveDate,
        return_played: u16,
        return_coverage: Option<u16>,
        render: NaiveDate,
    ) -> Vec<PlayerHistoryRow> {
        let mut hist = PlayerStatisticsHistory::new();
        let mut first_loan = ledger_league(1, 2026, "bari", "serie-c", true, 30);
        first_loan.spell_end = Some(d(2027, 5, 31));
        hist.season_ledger.push(first_loan);
        let mut second_loan = ledger_league(2, 2027, "bari", "serie-c", true, 13);
        second_loan.spell_end = Some(final_loan_end);
        hist.season_ledger.push(second_loan);
        let mut returned = ledger_league(3, 2027, "river-plate", "primera", false, return_played);
        returned.spell_end = Some(return_end);
        returned.coverage_days = return_coverage;
        hist.season_ledger.push(returned);

        let empty = PlayerStatistics::default();
        let live = empty_live(&empty);
        PlayerStatisticsProjection::player_history_rows(&hist, &live, render)
    }

    #[test]
    fn empty_early_return_is_hidden_and_keeps_both_loan_years_together() {
        // The second loan ends in September; the player is home for almost
        // the whole campaign, but plays no senior game there. The loan row
        // represents the season and the two Bari seasons stay adjacent.
        let rows = two_season_loan_with_return(
            d(2027, 9, 30),
            d(2028, 5, 31),
            0,
            Some(243),
            d(2028, 11, 6),
        );
        assert_eq!(
            order_of(&rows),
            expect(&[("bari", 2027, true), ("bari", 2026, true)]),
            "an empty early-season return must not split the loan seasons"
        );
    }

    #[test]
    fn empty_midway_return_is_hidden_and_keeps_both_loan_years_together() {
        // The second loan ends at the winter break; the empty parent row is
        // still hidden despite covering the rest of the season.
        let rows = two_season_loan_with_return(
            d(2027, 12, 15),
            d(2028, 5, 31),
            0,
            Some(168),
            d(2028, 11, 6),
        );
        assert_eq!(
            order_of(&rows),
            expect(&[("bari", 2027, true), ("bari", 2026, true)]),
            "an empty mid-season return must not split the loan seasons"
        );
    }

    #[test]
    fn return_with_appearances_late_in_the_season_tops_the_final_loan() {
        // The second loan ends in March; the player comes home and plays.
        let rows =
            two_season_loan_with_return(d(2028, 3, 31), d(2028, 5, 31), 4, None, d(2028, 11, 6));
        assert_eq!(
            order_of(&rows),
            expect(&[
                ("river-plate", 2027, false),
                ("bari", 2027, true),
                ("bari", 2026, true),
            ]),
            "a late return with appearances must top the final loan season"
        );
    }

    #[test]
    fn return_without_appearances_late_in_the_season_is_noise() {
        // The same March return with no senior games covers under 40% of
        // the season, so the parent row is dropped rather than splitting
        // the two loan years.
        let rows = two_season_loan_with_return(
            d(2028, 3, 31),
            d(2028, 5, 31),
            0,
            Some(61),
            d(2028, 11, 6),
        );
        assert_eq!(
            order_of(&rows),
            expect(&[("bari", 2027, true), ("bari", 2026, true)]),
            "a short empty late return must not appear or split the loans"
        );
    }

    #[test]
    fn return_on_the_last_day_of_the_season_is_not_a_displayed_spell() {
        // The loan runs to the season's last day. The parent registration
        // that follows has no in-season time and no continuation; it must
        // not appear between the two loan years.
        let rows =
            two_season_loan_with_return(d(2028, 5, 31), d(2028, 5, 31), 0, None, d(2028, 11, 6));
        assert_eq!(
            order_of(&rows),
            expect(&[("bari", 2027, true), ("bari", 2026, true)]),
            "a last-day registration must not split the two loan years"
        );
    }

    #[test]
    fn return_before_the_new_season_has_no_split_to_make() {
        // The loan ends at the previous season close, so the whole 2027/28
        // row is the parent. The earlier Bari loan stays below it.
        let mut hist = PlayerStatisticsHistory::new();
        let mut loan = ledger_league(1, 2026, "bari", "serie-c", true, 30);
        loan.spell_end = Some(d(2027, 5, 31));
        hist.season_ledger.push(loan);
        let mut returned = ledger_league(2, 2027, "river-plate", "primera", false, 0);
        returned.spell_end = Some(d(2028, 5, 31));
        returned.coverage_days = Some(300);
        hist.season_ledger.push(returned);

        let empty = PlayerStatistics::default();
        let live = empty_live(&empty);
        let rows = PlayerStatisticsProjection::player_history_rows(&hist, &live, d(2028, 11, 6));

        assert_eq!(
            order_of(&rows),
            expect(&[("river-plate", 2027, false), ("bari", 2026, true)]),
            "a return before the new season simply starts the parent season"
        );
    }

    #[test]
    fn return_in_the_following_season_keeps_both_loan_years_together() {
        // The loan runs through the whole 2027/28 season and the player
        // returns only in 2028/29. The parent row is a later season, so
        // both Bari years stay contiguous underneath it.
        let mut hist = PlayerStatisticsHistory::new();
        let mut first_loan = ledger_league(1, 2026, "bari", "serie-c", true, 30);
        first_loan.spell_end = Some(d(2027, 5, 31));
        hist.season_ledger.push(first_loan);
        let mut second_loan = ledger_league(2, 2027, "bari", "serie-c", true, 13);
        second_loan.spell_end = Some(d(2028, 5, 31));
        hist.season_ledger.push(second_loan);
        let mut returned = ledger_league(3, 2028, "river-plate", "primera", false, 0);
        returned.spell_end = Some(d(2029, 5, 31));
        returned.coverage_days = Some(300);
        hist.season_ledger.push(returned);

        let empty = PlayerStatistics::default();
        let live = empty_live(&empty);
        let rows = PlayerStatisticsProjection::player_history_rows(&hist, &live, d(2029, 11, 1));

        assert_eq!(
            order_of(&rows),
            expect(&[
                ("river-plate", 2028, false),
                ("bari", 2027, true),
                ("bari", 2026, true),
            ]),
            "a next-season return must not split the two loan years"
        );
    }

    #[test]
    fn three_season_loan_with_post_loan_return_keeps_every_loan_season_together() {
        // A 3-season Bari loan whose last season ends in December, followed
        // by a 0-app River return that runs to the season close. The Bari
        // loan represents the final season; the empty return is hidden and
        // all three Bari years stay contiguous.
        let mut hist = PlayerStatisticsHistory::new();
        for (seq, year, played, end) in [
            (1, 2026, 30, d(2027, 5, 31)),
            (2, 2027, 25, d(2028, 5, 31)),
            (3, 2028, 13, d(2028, 12, 15)),
        ] {
            let mut loan = ledger_league(seq, year, "bari", "serie-c", true, played);
            loan.spell_end = Some(end);
            hist.season_ledger.push(loan);
        }
        let mut returned = ledger_league(4, 2028, "river-plate", "primera", false, 0);
        returned.spell_end = Some(d(2029, 5, 31));
        returned.coverage_days = Some(168);
        hist.season_ledger.push(returned);

        let empty = PlayerStatistics::default();
        let live = empty_live(&empty);
        let rows = PlayerStatisticsProjection::player_history_rows(&hist, &live, d(2029, 11, 1));

        assert_eq!(
            order_of(&rows),
            expect(&[
                ("bari", 2028, true),
                ("bari", 2027, true),
                ("bari", 2026, true),
            ]),
            "the empty post-loan return must not appear between the loan years"
        );
    }

    #[test]
    fn empty_parent_stop_between_two_loans_is_hidden() {
        // The player returns to the parent for a long 0-app spell, then
        // goes out on a second loan in the same season. The parent
        // registration is empty, so the visible loans represent the season
        // and the parent row stays hidden between them.
        let mut hist = PlayerStatisticsHistory::new();
        let mut first_loan = ledger_league(1, 2026, "bari", "serie-c", true, 10);
        first_loan.spell_end = Some(d(2026, 8, 31));
        hist.season_ledger.push(first_loan);
        let mut parent_stop = ledger_league(2, 2026, "river-plate", "primera", false, 0);
        parent_stop.spell_end = Some(d(2027, 2, 28));
        parent_stop.coverage_days = Some(180);
        hist.season_ledger.push(parent_stop);
        let mut second_loan = ledger_league(3, 2026, "palermo", "serie-b", true, 20);
        second_loan.spell_end = Some(d(2027, 5, 31));
        hist.season_ledger.push(second_loan);

        let empty = PlayerStatistics::default();
        let live = empty_live(&empty);
        let rows = PlayerStatisticsProjection::player_history_rows(&hist, &live, d(2027, 11, 1));

        assert_eq!(
            order_of(&rows),
            expect(&[("palermo", 2026, true), ("bari", 2026, true)]),
            "an empty parent stop must not appear between the two loan rows"
        );
    }

    #[test]
    fn empty_reverse_calendar_return_keeps_the_loan_seasons_together() {
        // Bari player loaned to River Plate for two calendar-year seasons,
        // then returning to Bari for the rest of the European campaign. The
        // Bari return is a 0-app registration, so the River loan represents
        // 2027/28 and both River loan seasons stay contiguous.
        let mut hist = PlayerStatisticsHistory::new();
        let mut first_loan = ledger_league(1, 2026, "river-plate", "primera", true, 30);
        first_loan.spell_end = Some(d(2026, 12, 15));
        hist.season_ledger.push(first_loan);
        let mut second_loan = ledger_league(2, 2027, "river-plate", "primera", true, 25);
        second_loan.spell_end = Some(d(2027, 12, 15));
        hist.season_ledger.push(second_loan);
        let mut returned = ledger_league(3, 2027, "bari", "serie-c", false, 0);
        returned.spell_end = Some(d(2028, 5, 31));
        returned.coverage_days = Some(150);
        hist.season_ledger.push(returned);

        let empty = PlayerStatistics::default();
        let live = empty_live(&empty);
        let rows = PlayerStatisticsProjection::player_history_rows(&hist, &live, d(2028, 11, 1));

        assert_eq!(
            order_of(&rows),
            expect(&[("river-plate", 2027, true), ("river-plate", 2026, true)]),
            "the empty reverse-calendar return must not split the River loan seasons"
        );
    }

    #[test]
    fn history_folds_continental_into_league_row_exactly_once() {
        let mut hist = PlayerStatisticsHistory::from_items(vec![frozen(2024, "juventus", 30, 8)]);
        hist.continental.push(ContinentalSeasonStats {
            season_year: 2024,
            team_slug: "juventus".to_string(),
            statistics: stats(10, 5),
        });
        let empty_stats = PlayerStatistics::default();
        let live = empty_live(&empty_stats);
        let rows = PlayerStatisticsProjection::player_history_rows(&hist, &live, d(2026, 9, 1));
        let row = rows
            .iter()
            .find(|r| r.season.start_year == 2024 && r.team_slug == "juventus")
            .expect("league row missing");
        assert_eq!(row.statistics.played, 40, "30 league + 10 continental");
        assert_eq!(row.statistics.goals, 13, "8 league + 5 continental");
    }

    #[test]
    fn continental_synthetic_seq_does_not_become_latest_row() {
        let mut old = frozen(2024, "juventus", 20, 3);
        old.statistics = stats_with_subs(20, 4, 3);
        old.seq_id = 1;
        let mut latest = frozen(2025, "juventus", 10, 2);
        latest.seq_id = 2;
        let mut hist = PlayerStatisticsHistory::from_items(vec![old, latest]);
        hist.continental.push(ContinentalSeasonStats {
            season_year: 2024,
            team_slug: "juventus".to_string(),
            statistics: stats(5, 1),
        });

        let empty_stats = PlayerStatistics::default();
        let live = empty_live(&empty_stats);
        let rows = PlayerStatisticsProjection::player_history_rows(&hist, &live, d(2026, 9, 1));
        let old_row = rows
            .iter()
            .find(|r| r.season.start_year == 2024)
            .expect("old row missing");
        assert_eq!(
            old_row.seq_id, 1,
            "continental rows must keep the real season seq"
        );
        assert_eq!(
            old_row.statistics.played, 29,
            "20 starts + 4 subs rolled into played + 5 continental"
        );
        assert_eq!(
            old_row.statistics.played_subs, 0,
            "older rows must not keep subs because a synthetic cup seq won"
        );
    }

    #[test]
    fn history_active_row_uses_live_not_frozen_continental_ledger() {
        let mut hist = PlayerStatisticsHistory::from_items(vec![frozen(2024, "juventus", 30, 8)]);
        // Frozen continental belongs to 2024; the active spell sits in
        // the current season and must use the live cup slice instead.
        hist.continental.push(ContinentalSeasonStats {
            season_year: 2024,
            team_slug: "juventus".to_string(),
            statistics: stats(8, 3),
        });
        hist.current
            .push(current_entry("juventus", d(2025, 8, 1), None));

        let live_league = stats(20, 4);
        let live_friendly = PlayerStatistics::default();
        let live_continental = stats(7, 3);
        let cups = vec![LiveCupSlice {
            competition_slug: CHAMPIONS_LEAGUE_SLUG,
            competition_name: "Champions League".to_string(),
            statistics: &live_continental,
        }];
        let live = PlayerLiveStatsInput {
            league: &live_league,
            friendly: &live_friendly,
            cups: &cups,
            friendly_source_slug: "",
        };

        let rows = PlayerStatisticsProjection::player_history_rows(&hist, &live, d(2025, 10, 1));

        let active = rows
            .iter()
            .find(|r| r.season.start_year == 2025 && r.team_slug == "juventus")
            .expect("active row missing");
        assert_eq!(
            active.statistics.played, 27,
            "20 live league + 7 live cup, NOT plus the 2024 ledger"
        );
        assert_eq!(active.statistics.goals, 7);

        let past = rows
            .iter()
            .find(|r| r.season.start_year == 2024 && r.team_slug == "juventus")
            .expect("past row missing");
        assert_eq!(
            past.statistics.played, 38,
            "30 league + 8 frozen continental on the past row"
        );
    }

    #[test]
    fn active_current_row_uses_live_not_stored_snapshot() {
        // Required regression #1: the active spell's stats come from the
        // live League counter alone. The snapshot stored on the active
        // entry is for the same spell (or a stale duplicate) — merging it
        // with live would double-count. Here snapshot==live==6, and the
        // row must show 6, never 12.
        let mut hist = PlayerStatisticsHistory::new();
        let mut entry = current_entry("juventus", d(2026, 8, 1), None);
        entry.statistics = stats(6, 1);
        hist.current.push(entry);

        let live_league = stats(6, 1);
        let live_friendly = PlayerStatistics::default();
        let live = PlayerLiveStatsInput {
            league: &live_league,
            friendly: &live_friendly,
            cups: &[],
            friendly_source_slug: "",
        };

        let overview = PlayerStatisticsProjection::player_overview_statistics(
            &hist,
            &live,
            None,
            d(2026, 10, 1),
        );
        let league = overview
            .iter()
            .find(|r| r.competition_kind == PlayerStatCompetitionKind::League)
            .expect("league overview row missing");
        assert_eq!(
            league.statistics.played, 6,
            "active spell must not double-count"
        );
        assert_eq!(league.statistics.goals, 1);

        let history = PlayerStatisticsProjection::player_history_rows(&hist, &live, d(2026, 10, 1));
        let row = history
            .iter()
            .find(|r| r.season.start_year == 2026 && r.team_slug == "juventus")
            .expect("history row missing");
        assert_eq!(
            row.statistics.played, 6,
            "active spell must not double-count"
        );
        assert_eq!(row.statistics.goals, 1);
    }

    #[test]
    fn departed_and_active_same_season_spells_aggregate() {
        // Required regression #2: a departed spell at the same club this
        // season keeps its stored snapshot (4 apps); the active spell
        // contributes the live counter (6 apps). Grouped by
        // (season, team, league, is_loan) the history row shows 10, with
        // the live counter applied exactly once.
        let mut hist = PlayerStatisticsHistory::new();
        // Earlier spell at Juventus, drained and marked departed.
        hist.current.push(CurrentSeasonEntry {
            team_name: "juventus".to_string(),
            team_slug: "juventus".to_string(),
            team_reputation: 5_000,
            league_name: "League".to_string(),
            league_slug: "league".to_string(),
            is_loan: false,
            transfer_fee: None,
            statistics: stats(4, 1),
            joined_date: d(2026, 8, 1),
            departed_date: Some(d(2026, 11, 1)),
            seq_id: 1,
        });
        // Fresh active spell back at Juventus, snapshot empty.
        hist.current.push(CurrentSeasonEntry {
            team_name: "juventus".to_string(),
            team_slug: "juventus".to_string(),
            team_reputation: 5_000,
            league_name: "League".to_string(),
            league_slug: "league".to_string(),
            is_loan: false,
            transfer_fee: None,
            statistics: PlayerStatistics::default(),
            joined_date: d(2027, 1, 1),
            departed_date: None,
            seq_id: 2,
        });

        let live_league = stats(6, 2);
        let live_friendly = PlayerStatistics::default();
        let live = PlayerLiveStatsInput {
            league: &live_league,
            friendly: &live_friendly,
            cups: &[],
            friendly_source_slug: "",
        };

        let rows = PlayerStatisticsProjection::player_history_rows(&hist, &live, d(2027, 2, 1));
        let juve: Vec<_> = rows
            .iter()
            .filter(|r| r.season.start_year == 2026 && r.team_slug == "juventus")
            .collect();
        assert_eq!(
            juve.len(),
            1,
            "same-season same-club spells must group into one row"
        );
        assert_eq!(juve[0].statistics.played, 10, "4 departed + 6 live");
        assert_eq!(juve[0].statistics.goals, 3);
    }

    #[test]
    fn active_row_season_label_follows_current_date_not_stale_joined() {
        // Required regression #3, updated for the season-span backfill:
        // an active spell whose `joined_date` is stuck on an earlier
        // season (delayed season-end snapshot) surfaces one row per
        // season it covers — the stale joined season keeps its own row
        // instead of vanishing into a relabeled current-year line (the
        // hole used to be gap-filled with a phantom parent-club row for
        // loanees). The live stats sit on the OLDEST unfrozen season —
        // exactly where the pending freeze will drain them — while
        // today's season shows the 0-app active registration.
        let mut hist = PlayerStatisticsHistory::new();
        hist.current.push(CurrentSeasonEntry {
            team_name: "spartak".to_string(),
            team_slug: "spartak".to_string(),
            team_reputation: 5_000,
            league_name: "League".to_string(),
            league_slug: "league".to_string(),
            is_loan: false,
            transfer_fee: None,
            statistics: PlayerStatistics::default(),
            // Stale: seeded for 2026/27 but never re-seeded since.
            joined_date: d(2026, 8, 1),
            departed_date: None,
            seq_id: 50,
        });

        let live_league = stats(18, 4);
        let live_friendly = PlayerStatistics::default();
        let live = PlayerLiveStatsInput {
            league: &live_league,
            friendly: &live_friendly,
            cups: &[],
            friendly_source_slug: "",
        };

        // Game date is well into 2027/28.
        let rows = PlayerStatisticsProjection::player_history_rows(&hist, &live, d(2028, 3, 1));
        let spartak: Vec<_> = rows.iter().filter(|r| r.team_slug == "spartak").collect();
        // One row per covered season: today's active registration on top,
        // the unfrozen joined season below it carrying the live stats.
        assert_eq!(
            spartak.len(),
            2,
            "the active spell covers two seasons and must show both"
        );
        assert_eq!(
            spartak[0].season.start_year, 2027,
            "active row must use the season containing current_date"
        );
        assert_eq!(spartak[0].statistics.played, 0);
        assert_eq!(
            spartak[1].season.start_year, 2026,
            "the stale joined season keeps its own row"
        );
        assert_eq!(spartak[1].statistics.played, 18);
        assert_eq!(spartak[1].statistics.goals, 4);
    }

    #[test]
    fn history_shows_just_frozen_season_in_sub_august_window() {
        // Sub-August league: the season-end snapshot froze 2025/26 (a loan
        // spell) on a July regen and re-seeded the new season. But
        // `Season::from_date(July 2026)` still reports 2025/26 as "current",
        // so the just-frozen row must NOT be hidden until the calendar
        // crosses the next August boundary.
        let mut hist = PlayerStatisticsHistory::new();
        hist.season_ledger.push(PlayerStatLedgerEntry {
            seq_id: 1,
            season_start_year: 2025,
            team_slug: "borrowing".to_string(),
            team_name: "Borrowing".to_string(),
            team_reputation: 100,
            league_slug: "league-b".to_string(),
            league_name: "League B".to_string(),
            competition_kind: PlayerStatCompetitionKind::League,
            competition_slug: "league-b".to_string(),
            is_loan: true,
            transfer_fee: Some(0.0),
            coverage_days: None,
            spell_end: None,
            statistics: stats(20, 5),
        });
        // Re-seeded active spell for the new season (joined Aug 2026 by the
        // season-end re-seed convention).
        hist.current.push(CurrentSeasonEntry {
            team_name: "Parent".to_string(),
            team_slug: "parent".to_string(),
            team_reputation: 200,
            league_name: "League A".to_string(),
            league_slug: "league-a".to_string(),
            is_loan: false,
            transfer_fee: None,
            statistics: PlayerStatistics::default(),
            joined_date: d(2026, 8, 1),
            departed_date: None,
            seq_id: 2,
        });

        let empty = PlayerStatistics::default();
        let live = empty_live(&empty);
        // Render in the Jan–Jul window: from_date(July 2026) == 2025.
        let rows = PlayerStatisticsProjection::player_history_rows(&hist, &live, d(2026, 7, 1));
        let loan = rows
            .iter()
            .find(|r| r.team_slug == "borrowing" && r.season.start_year == 2025)
            .expect("just-frozen loan row must not be hidden in the sub-August window");
        assert_eq!(loan.statistics.played, 20);
        assert!(loan.is_loan);
    }

    #[test]
    fn history_shows_just_frozen_loan_when_player_already_returned() {
        // Same league shape, but the loan already returned and the only
        // active spell's `joined_date` is itself a Jan–Jul date — so a naive
        // `max(today, joined)` would still lag. The frozen-season inference
        // (last completed League season + 1) must still surface the 2025/26
        // loan row.
        let mut hist = PlayerStatisticsHistory::new();
        hist.season_ledger.push(PlayerStatLedgerEntry {
            seq_id: 1,
            season_start_year: 2025,
            team_slug: "borrowing".to_string(),
            team_name: "Borrowing".to_string(),
            team_reputation: 100,
            league_slug: "league-b".to_string(),
            league_name: "League B".to_string(),
            competition_kind: PlayerStatCompetitionKind::League,
            competition_slug: "league-b".to_string(),
            is_loan: true,
            transfer_fee: Some(0.0),
            coverage_days: None,
            spell_end: None,
            statistics: stats(18, 2),
        });
        hist.current.push(CurrentSeasonEntry {
            team_name: "Parent".to_string(),
            team_slug: "parent".to_string(),
            team_reputation: 200,
            league_name: "League A".to_string(),
            league_slug: "league-a".to_string(),
            is_loan: false,
            transfer_fee: None,
            statistics: PlayerStatistics::default(),
            joined_date: d(2026, 6, 15),
            departed_date: None,
            seq_id: 2,
        });

        let empty = PlayerStatistics::default();
        let live = empty_live(&empty);
        let rows = PlayerStatisticsProjection::player_history_rows(&hist, &live, d(2026, 7, 1));
        let loan = rows
            .iter()
            .find(|r| r.team_slug == "borrowing" && r.season.start_year == 2025)
            .expect("returned-loan row must still show in the sub-August window");
        assert_eq!(loan.statistics.played, 18);
    }

    #[test]
    fn history_includes_domestic_cup_but_excludes_friendly() {
        let mut hist = PlayerStatisticsHistory::new();
        hist.current
            .push(current_entry("juventus", d(2026, 8, 1), None));
        let live_league = stats(10, 2);
        let live_friendly = stats(3, 1);
        let live_domestic = stats(4, 1);
        let cups = vec![LiveCupSlice {
            competition_slug: "coppa-italia",
            competition_name: "Coppa Italia".to_string(),
            statistics: &live_domestic,
        }];
        let live = PlayerLiveStatsInput {
            league: &live_league,
            friendly: &live_friendly,
            cups: &cups,
            friendly_source_slug: "",
        };

        let rows = PlayerStatisticsProjection::player_history_rows(&hist, &live, d(2026, 10, 1));
        assert_eq!(rows.len(), 1);
        // League + domestic cup; friendly remains overview-only.
        assert_eq!(rows[0].statistics.played, 14);
        assert_eq!(rows[0].statistics.goals, 3);
    }

    #[test]
    fn history_keeps_same_team_same_season_split_by_league() {
        let hist = PlayerStatisticsHistory::from_items(vec![
            frozen_in_league(2026, "spartak", "premier-league", 12, 0, 1),
            frozen_in_league(2026, "spartak", "first-league", 7, 0, 2),
        ]);
        let empty_stats = PlayerStatistics::default();
        let live = empty_live(&empty_stats);

        let rows = PlayerStatisticsProjection::player_history_rows(&hist, &live, d(2027, 9, 1));
        let spartak_rows: Vec<_> = rows
            .iter()
            .filter(|r| r.season.start_year == 2026 && r.team_slug == "spartak")
            .collect();
        assert_eq!(
            spartak_rows.len(),
            2,
            "same team/season rows from different leagues must not be merged"
        );
        assert!(
            spartak_rows
                .iter()
                .any(|r| r.league_slug == "premier-league")
        );
        assert!(spartak_rows.iter().any(|r| r.league_slug == "first-league"));
    }

    #[test]
    fn totals_equal_sum_of_rendered_rows() {
        let hist = PlayerStatisticsHistory::from_items(vec![
            frozen(2024, "juventus", 30, 8),
            frozen(2025, "juventus", 28, 6),
            frozen(2025, "roma", 0, 0), // would be dropped as phantom
        ]);
        let empty_stats = PlayerStatistics::default();
        let live = empty_live(&empty_stats);
        let rows = PlayerStatisticsProjection::player_history_rows(&hist, &live, d(2026, 9, 1));
        let totals = PlayerStatisticsProjection::player_history_totals(&rows);
        let summed: u16 = rows.iter().map(|r| r.statistics.played).sum();
        let summed_goals: u16 = rows.iter().map(|r| r.statistics.goals).sum();
        assert_eq!(totals.played, summed);
        assert_eq!(totals.goals, summed_goals);
    }

    #[test]
    fn history_breakdown_groups_competitions_per_row() {
        // Active spell at juventus 2026/27 with live league + friendly +
        // continental + domestic cup. Past 2025/26 row at juventus has
        // frozen league + frozen continental ledger entries. The
        // breakdown must surface one row per season, each with at most
        // one line per competition kind, sorted League → Continental
        // → DomesticCup → Friendly, with zero-game lines dropped.
        let team_info = TeamInfo {
            name: "Juventus".to_string(),
            slug: "juventus".to_string(),
            reputation: 5_000,
            league_name: "Serie A".to_string(),
            league_slug: "serie-a".to_string(),
        };
        let mut hist = PlayerStatisticsHistory::new();
        // Past season: League + Continental written to the canonical ledger.
        hist.append_to_ledger(
            2025,
            &team_info,
            PlayerStatCompetitionKind::League,
            false,
            None,
            None,
            None,
            stats(30, 8),
        );
        hist.append_to_ledger(
            2025,
            &team_info,
            PlayerStatCompetitionKind::ContinentalCup,
            false,
            None,
            None,
            None,
            stats(10, 5),
        );
        hist.append_to_ledger(
            2025,
            &team_info,
            PlayerStatCompetitionKind::DomesticCup,
            false,
            None,
            None,
            None,
            stats(4, 1),
        );
        hist.append_to_ledger(
            2025,
            &team_info,
            PlayerStatCompetitionKind::Friendly,
            false,
            None,
            None,
            None,
            stats(3, 0),
        );
        // Active 2026/27 spell — same club, fresh entry.
        hist.current
            .push(current_entry("juventus", d(2026, 8, 1), None));

        let live_league = stats(12, 2);
        let live_friendly = stats(2, 1);
        let live_continental = stats(5, 3);
        let cups = vec![LiveCupSlice {
            competition_slug: CHAMPIONS_LEAGUE_SLUG,
            competition_name: "Champions League".to_string(),
            statistics: &live_continental,
        }];
        let live = PlayerLiveStatsInput {
            league: &live_league,
            friendly: &live_friendly,
            cups: &cups,
            friendly_source_slug: "",
        };

        let breakdowns =
            PlayerStatisticsProjection::player_history_breakdowns(&hist, &live, d(2026, 10, 1));

        // Two breakdowns: one per season at juventus.
        let past = breakdowns
            .iter()
            .find(|b| b.season_start_year == 2025 && b.team_slug == "juventus")
            .expect("past breakdown missing");
        let kinds: Vec<PlayerStatCompetitionKind> = past
            .competitions
            .iter()
            .map(|c| c.competition_kind)
            .collect();
        assert_eq!(
            kinds,
            vec![
                PlayerStatCompetitionKind::League,
                PlayerStatCompetitionKind::ContinentalCup,
                PlayerStatCompetitionKind::DomesticCup,
                PlayerStatCompetitionKind::Friendly,
            ],
            "past row breakdown order"
        );
        assert_eq!(past.competitions[0].statistics.played, 30);
        assert_eq!(past.competitions[1].statistics.played, 10);
        assert_eq!(past.competitions[2].statistics.played, 4);
        assert_eq!(past.competitions[3].statistics.played, 3);

        let active = breakdowns
            .iter()
            .find(|b| b.season_start_year == 2026 && b.team_slug == "juventus")
            .expect("active breakdown missing");
        let active_kinds: Vec<PlayerStatCompetitionKind> = active
            .competitions
            .iter()
            .map(|c| c.competition_kind)
            .collect();
        assert!(
            active_kinds.contains(&PlayerStatCompetitionKind::League),
            "active league line"
        );
        assert!(
            active_kinds.contains(&PlayerStatCompetitionKind::ContinentalCup),
            "active continental line"
        );
        assert!(
            active_kinds.contains(&PlayerStatCompetitionKind::Friendly),
            "active friendly line"
        );
    }

    #[test]
    fn history_breakdown_for_loan_spell_includes_live_friendly_and_cups() {
        // User-reported repro: a player is loaned to a senior team, plays
        // only pre-season friendlies, and the History page shows the
        // loan row (0 league apps) but the Friendly games never surface
        // in the breakdown. The active spell's row key is
        // (year, team, league, is_loan=true) but the live friendly /
        // cup entries used to hardcode `is_loan: false` — so they
        // orphaned into a phantom key the renderer never matched.
        let mut hist = PlayerStatisticsHistory::new();
        hist.current.push(CurrentSeasonEntry {
            team_name: "spartak".to_string(),
            team_slug: "spartak".to_string(),
            team_reputation: 5_000,
            league_name: "Premier League".to_string(),
            league_slug: "premier-league".to_string(),
            is_loan: true,
            transfer_fee: Some(0.0),
            statistics: PlayerStatistics::default(),
            joined_date: d(2026, 7, 1),
            departed_date: None,
            seq_id: 50,
        });

        let live_league = PlayerStatistics::default();
        let live_friendly = stats(2, 0);
        let live_cup = stats(1, 0);
        let cups = vec![LiveCupSlice {
            competition_slug: CHAMPIONS_LEAGUE_SLUG,
            competition_name: "Champions League".to_string(),
            statistics: &live_cup,
        }];
        let live = PlayerLiveStatsInput {
            league: &live_league,
            friendly: &live_friendly,
            cups: &cups,
            friendly_source_slug: "",
        };

        let breakdowns =
            PlayerStatisticsProjection::player_history_breakdowns(&hist, &live, d(2026, 8, 15));
        let loan = breakdowns
            .iter()
            .find(|b| {
                b.season_start_year == 2026
                    && b.team_slug == "spartak"
                    && b.league_slug == "premier-league"
                    && b.is_loan
            })
            .expect("loan-row breakdown must exist under is_loan=true");
        let kinds: Vec<PlayerStatCompetitionKind> = loan
            .competitions
            .iter()
            .map(|c| c.competition_kind)
            .collect();
        assert!(
            kinds.contains(&PlayerStatCompetitionKind::Friendly),
            "loan-row breakdown must include the live friendly line, got: {:?}",
            kinds
        );
        assert!(
            kinds.contains(&PlayerStatCompetitionKind::ContinentalCup),
            "loan-row breakdown must include the live cup line, got: {:?}",
            kinds
        );
        // No phantom non-loan breakdown should hold the live entries.
        assert!(
            !breakdowns
                .iter()
                .any(|b| b.season_start_year == 2026 && b.team_slug == "spartak" && !b.is_loan),
            "live entries must not orphan into a separate is_loan=false breakdown"
        );
    }

    #[test]
    fn history_breakdown_drops_zero_app_competitions() {
        // A row with only a League entry must not produce a Continental
        // / Domestic / Friendly stub.
        let team_info = TeamInfo {
            name: "Juventus".to_string(),
            slug: "juventus".to_string(),
            reputation: 5_000,
            league_name: "Serie A".to_string(),
            league_slug: "serie-a".to_string(),
        };
        let mut hist = PlayerStatisticsHistory::new();
        hist.append_to_ledger(
            2024,
            &team_info,
            PlayerStatCompetitionKind::League,
            false,
            None,
            None,
            None,
            stats(28, 6),
        );
        let empty_stats = PlayerStatistics::default();
        let live = empty_live(&empty_stats);

        let breakdowns =
            PlayerStatisticsProjection::player_history_breakdowns(&hist, &live, d(2026, 9, 1));
        let past = breakdowns
            .iter()
            .find(|b| b.season_start_year == 2024)
            .expect("past breakdown missing");
        assert_eq!(past.competitions.len(), 1);
        assert_eq!(
            past.competitions[0].competition_kind,
            PlayerStatCompetitionKind::League
        );
    }

    #[test]
    fn history_breakdown_keeps_loan_cup_friendly_after_cancel_loan() {
        // User-reported repro: a player on loan at Pari plays League +
        // Russia Cup + Premier League U19 friendlies. The user cancels
        // the loan mid-season. After cancel, the Cup and Friendly lines
        // used to disappear from the 2026/27 Pari breakdown — they were
        // frozen with `is_loan=false` (the cup/friendly recorder's
        // hardcoded value) while the row's League entry had
        // `is_loan=true`. The old `(year, team, league, is_loan)` key
        // orphaned the non-League entries into a phantom row.
        //
        // The fix: grouping ignores is_loan. A match is a match; loan
        // status is row metadata, not part of the match record.
        let pari = TeamInfo {
            name: "Pari Nizhniy Novgorod".to_string(),
            slug: "pari".to_string(),
            reputation: 2_000,
            league_name: "Premier League".to_string(),
            league_slug: "russian-premier-league".to_string(),
        };
        let mut hist = PlayerStatisticsHistory::new();
        // Pari LEAGUE entry from the just-departed loan spell — is_loan=true.
        hist.current.push(CurrentSeasonEntry {
            team_name: pari.name.clone(),
            team_slug: pari.slug.clone(),
            team_reputation: pari.reputation,
            league_name: pari.league_name.clone(),
            league_slug: pari.league_slug.clone(),
            is_loan: true,
            transfer_fee: Some(0.0),
            statistics: stats(9, 0),
            joined_date: d(2026, 8, 1),
            departed_date: Some(d(2026, 12, 1)),
            seq_id: 1,
        });
        // Parent club active after cancel.
        hist.current.push(CurrentSeasonEntry {
            team_name: "Spartak Moscow".to_string(),
            team_slug: "spartak".to_string(),
            team_reputation: 5_000,
            league_name: "Premier League".to_string(),
            league_slug: "russian-premier-league".to_string(),
            is_loan: false,
            transfer_fee: None,
            statistics: PlayerStatistics::default(),
            joined_date: d(2026, 12, 1),
            departed_date: None,
            seq_id: 2,
        });
        // Cup + Friendly entries frozen during the cancel-loan drain.
        // The recorder hardcodes is_loan=false; the projection's
        // is_loan-free grouping must surface them under the Pari row
        // anyway.
        hist.record_domestic_cup(2026, &pari, "russia-cup".to_string(), stats(1, 0));
        hist.record_friendly(
            2026,
            &pari,
            "russian-premier-league-u19".to_string(),
            stats(2, 0),
        );

        let live_league = PlayerStatistics::default();
        let live_friendly = PlayerStatistics::default();
        let live = PlayerLiveStatsInput {
            league: &live_league,
            friendly: &live_friendly,
            cups: &[],
            friendly_source_slug: "",
        };

        let rows = PlayerStatisticsProjection::player_history_rows(&hist, &live, d(2026, 12, 15));
        let pari_row = rows
            .iter()
            .find(|r| r.season.start_year == 2026 && r.team_slug == "pari")
            .expect("Pari row missing");
        assert!(
            pari_row.is_loan,
            "row label inherits is_loan from League entry"
        );
        assert_eq!(pari_row.statistics.played, 10);

        let breakdowns =
            PlayerStatisticsProjection::player_history_breakdowns(&hist, &live, d(2026, 12, 15));
        let pari_bd = breakdowns
            .iter()
            .find(|b| b.season_start_year == 2026 && b.team_slug == "pari")
            .expect("Pari breakdown missing");
        let kinds: Vec<PlayerStatCompetitionKind> = pari_bd
            .competitions
            .iter()
            .map(|c| c.competition_kind)
            .collect();
        assert!(
            kinds.contains(&PlayerStatCompetitionKind::League),
            "Pari breakdown must include League, got: {:?}",
            kinds
        );
        assert!(
            kinds.contains(&PlayerStatCompetitionKind::DomesticCup),
            "Pari breakdown must include Russia Cup after cancel-loan, got: {:?}",
            kinds
        );
        assert!(
            kinds.contains(&PlayerStatCompetitionKind::Friendly),
            "Pari breakdown must include U19 friendly after cancel-loan, got: {:?}",
            kinds
        );
        assert!(pari_bd.is_loan, "breakdown loan label mirrors the row");
    }

    #[test]
    fn history_breakdown_loads_current_year_non_league_canonical_entries() {
        // User-reported repro: a player transferred mid-season loses
        // their previous club's friendly / cup stats from the History
        // breakdown. on_transfer freezes the source spell via
        // record_friendly_spell / record_continental_spell /
        // record_domestic_cup_spell tagged with the CURRENT season year,
        // then clears the live caches. If the canonical loader skips
        // current-year rows, those frozen entries become invisible —
        // the active spell's live caches are empty (they belong to the
        // new club) and history.current only carries League snapshots.
        let team_a = TeamInfo {
            name: "Club A".to_string(),
            slug: "club-a".to_string(),
            reputation: 5_000,
            league_name: "Premier League".to_string(),
            league_slug: "premier-league".to_string(),
        };
        let team_b = TeamInfo {
            name: "Club B".to_string(),
            slug: "club-b".to_string(),
            reputation: 5_000,
            league_name: "Premier League".to_string(),
            league_slug: "premier-league".to_string(),
        };
        let mut hist = PlayerStatisticsHistory::new();
        // Source-spell League stats survive on a departed current entry.
        hist.current.push(CurrentSeasonEntry {
            team_name: team_a.name.clone(),
            team_slug: team_a.slug.clone(),
            team_reputation: team_a.reputation,
            league_name: team_a.league_name.clone(),
            league_slug: team_a.league_slug.clone(),
            is_loan: false,
            transfer_fee: None,
            statistics: stats(8, 1),
            joined_date: d(2026, 8, 1),
            departed_date: Some(d(2026, 11, 1)),
            seq_id: 1,
        });
        // Destination spell — active.
        hist.current.push(CurrentSeasonEntry {
            team_name: team_b.name.clone(),
            team_slug: team_b.slug.clone(),
            team_reputation: team_b.reputation,
            league_name: team_b.league_name.clone(),
            league_slug: team_b.league_slug.clone(),
            is_loan: false,
            transfer_fee: Some(1_000_000.0),
            statistics: PlayerStatistics::default(),
            joined_date: d(2026, 11, 1),
            departed_date: None,
            seq_id: 2,
        });
        // Source-spell Friendly + Continental frozen mid-season via
        // record_friendly_spell / record_continental_spell with the
        // CURRENT season year (2026).
        hist.record_friendly(2026, &team_a, team_a.league_slug.clone(), stats(3, 1));
        hist.record_continental(
            2026,
            &team_a,
            CHAMPIONS_LEAGUE_SLUG.to_string(),
            stats(2, 0),
        );

        // Active spell's live caches reset (fresh at Club B).
        let live_league = PlayerStatistics::default();
        let live_friendly = PlayerStatistics::default();
        let live = PlayerLiveStatsInput {
            league: &live_league,
            friendly: &live_friendly,
            cups: &[],
            friendly_source_slug: "",
        };

        let breakdowns =
            PlayerStatisticsProjection::player_history_breakdowns(&hist, &live, d(2026, 12, 1));

        // Source-spell breakdown must surface both the frozen Friendly
        // and the frozen Continental rows even though they're tagged
        // with the current season year.
        let source = breakdowns
            .iter()
            .find(|b| b.season_start_year == 2026 && b.team_slug == "club-a" && !b.is_loan)
            .expect("source-club breakdown missing for current-year transfer");
        let kinds: Vec<PlayerStatCompetitionKind> = source
            .competitions
            .iter()
            .map(|c| c.competition_kind)
            .collect();
        assert!(
            kinds.contains(&PlayerStatCompetitionKind::Friendly),
            "source-club breakdown must include the frozen Friendly line, got: {:?}",
            kinds
        );
        assert!(
            kinds.contains(&PlayerStatCompetitionKind::ContinentalCup),
            "source-club breakdown must include the frozen Continental line, got: {:?}",
            kinds
        );
    }

    #[test]
    fn history_breakdown_for_freshly_seeded_youth_player_includes_live_friendly() {
        // No past rows at all (fresh-start player at Krasnodar U21).
        // Only the seeded Main-alias current entry + the live friendly bucket.
        // The 2026/27 breakdown must still surface the Friendly line.
        let mut hist = PlayerStatisticsHistory::new();
        hist.current.push(CurrentSeasonEntry {
            team_name: "Krasnodar".to_string(),
            team_slug: "krasnodar".to_string(),
            team_reputation: 5_000,
            league_name: "Premier League".to_string(),
            league_slug: "russian-premier-league".to_string(),
            is_loan: false,
            transfer_fee: None,
            statistics: PlayerStatistics::default(),
            joined_date: d(2026, 7, 1),
            departed_date: None,
            seq_id: 1,
        });

        let live_league = PlayerStatistics::default();
        let live_friendly = stats(1, 0);
        let live = PlayerLiveStatsInput {
            league: &live_league,
            friendly: &live_friendly,
            cups: &[],
            friendly_source_slug: "russian-premier-league-u19",
        };

        let breakdowns =
            PlayerStatisticsProjection::player_history_breakdowns(&hist, &live, d(2026, 8, 15));
        let active = breakdowns
            .iter()
            .find(|b| {
                b.season_start_year == 2026
                    && b.team_slug == "krasnodar"
                    && b.league_slug == "russian-premier-league"
                    && !b.is_loan
            })
            .expect("active Main-aliased breakdown missing for fresh-start player");
        assert!(
            active.competitions.iter().any(|c| c.competition_kind
                == PlayerStatCompetitionKind::Friendly
                && c.statistics.played == 1),
            "fresh-start youth player's breakdown must include the live friendly line"
        );
    }

    #[test]
    fn history_breakdown_for_youth_aliased_player_includes_live_friendly() {
        // User-reported repro: U21 player Sergey Petrov at Krasnodar U21
        // plays one U21-league friendly. Overview shows it. History
        // breakdown row for the Main-aliased current spell drops the
        // Friendly line and shows only the bare Premier League stub.
        //
        // Setup matches what `seed_player_histories` writes for a U21
        // player: the current entry is the Main team alias
        // (team_slug=krasnodar, league_slug=russian-premier-league), with
        // a frozen prior season at the same Main alias. The web layer
        // passes the youth league slug as `friendly_source_slug` so the
        // breakdown can label the Friendly row "Russian Premier League
        // U19".
        let mut hist = PlayerStatisticsHistory::from_items(vec![frozen_in_league(
            2025,
            "krasnodar",
            "russian-premier-league",
            0,
            0,
            1,
        )]);
        hist.current.push(CurrentSeasonEntry {
            team_name: "Krasnodar".to_string(),
            team_slug: "krasnodar".to_string(),
            team_reputation: 5_000,
            league_name: "Premier League".to_string(),
            league_slug: "russian-premier-league".to_string(),
            is_loan: false,
            transfer_fee: None,
            statistics: PlayerStatistics::default(),
            joined_date: d(2026, 7, 1),
            departed_date: None,
            seq_id: 50,
        });

        let live_league = PlayerStatistics::default();
        let live_friendly = stats(1, 0);
        let live = PlayerLiveStatsInput {
            league: &live_league,
            friendly: &live_friendly,
            cups: &[],
            friendly_source_slug: "russian-premier-league-u19",
        };

        let breakdowns =
            PlayerStatisticsProjection::player_history_breakdowns(&hist, &live, d(2026, 8, 15));
        let active = breakdowns
            .iter()
            .find(|b| {
                b.season_start_year == 2026
                    && b.team_slug == "krasnodar"
                    && b.league_slug == "russian-premier-league"
                    && !b.is_loan
            })
            .expect("active Main-aliased breakdown missing");
        let kinds: Vec<PlayerStatCompetitionKind> = active
            .competitions
            .iter()
            .map(|c| c.competition_kind)
            .collect();
        assert!(
            kinds.contains(&PlayerStatCompetitionKind::Friendly),
            "youth-aliased breakdown must include the live friendly line, got: {:?}",
            kinds
        );
        let friendly = active
            .competitions
            .iter()
            .find(|c| c.competition_kind == PlayerStatCompetitionKind::Friendly)
            .unwrap();
        assert_eq!(friendly.statistics.played, 1);
        assert_eq!(
            friendly.competition_slug, "russian-premier-league-u19",
            "friendly entry must keep the youth league slug so the renderer labels it correctly"
        );
    }

    #[test]
    fn history_keeps_every_zero_app_main_alias_season_for_youth_only_career() {
        // User-reported repro: a U21 player (Vladislav Torop) who has
        // never logged a senior appearance shows only the current-season
        // row on the history page — every past 0-app Main alias row
        // gets dropped by the projection's "no contesting sibling"
        // fall-through, which used to require a transfer fee. The
        // storage layer (record_season_end on the non-senior path)
        // writes the row faithfully; the projection must surface it.
        let hist = PlayerStatisticsHistory::from_items(vec![
            frozen(2025, "spartak", 0, 0),
            frozen(2026, "spartak", 0, 0),
            frozen(2027, "spartak", 0, 0),
        ]);
        let empty_stats = PlayerStatistics::default();
        let live = empty_live(&empty_stats);
        let rows = PlayerStatisticsProjection::player_history_rows(&hist, &live, d(2028, 9, 1));
        let years: Vec<u16> = rows
            .iter()
            .filter(|r| r.team_slug == "spartak")
            .map(|r| r.season.start_year)
            .collect();
        assert!(
            years.contains(&2025) && years.contains(&2026) && years.contains(&2027),
            "every past Main alias row must surface for a youth-only career, got: {:?}",
            years
        );
    }

    #[test]
    fn history_fills_quiet_year_between_two_played_seasons_at_same_club() {
        // User-reported repro: a Spartak Moscow player with rows for
        // 2025/26 and 2027/28 was missing the 2026/27 row because the
        // storage layer dropped the quiet middle season (0 senior apps,
        // no fee). Continuity gap-fill must surface it.
        let hist = PlayerStatisticsHistory::from_items(vec![
            frozen(2023, "spartak", 24, 0),
            frozen(2024, "spartak", 18, 0),
            frozen(2025, "spartak", 22, 0),
            // 2026/27 deliberately missing
            frozen(2027, "spartak", 14, 0),
        ]);
        let empty_stats = PlayerStatistics::default();
        let live = empty_live(&empty_stats);
        let rows = PlayerStatisticsProjection::player_history_rows(&hist, &live, d(2028, 9, 1));
        let years: Vec<u16> = rows.iter().map(|r| r.season.start_year).collect();
        assert!(
            years.contains(&2026),
            "missing 2026/27 must be back-filled, got years: {:?}",
            years
        );
        let filled = rows
            .iter()
            .find(|r| r.season.start_year == 2026)
            .expect("filled row must exist");
        assert_eq!(filled.team_slug, "spartak");
        assert_eq!(filled.statistics.played, 0);
        assert!(!filled.is_loan);
    }

    #[test]
    fn history_does_not_fill_gap_year_covered_by_a_loan_row() {
        // Spartak in 2025/26, on loan to Other in 2026/27, back at
        // Spartak in 2027/28. The loan row already accounts for the
        // middle year — no synthetic Spartak row may shadow it.
        let a = PlayerStatistics {
            played: 22,
            ..Default::default()
        };
        let c = PlayerStatistics {
            played: 14,
            ..Default::default()
        };
        let hist = PlayerStatisticsHistory::from_items(vec![
            PlayerStatisticsHistoryItem {
                season: Season::new(2025),
                team_name: "spartak".to_string(),
                team_slug: "spartak".to_string(),
                team_reputation: 5_000,
                league_name: "League".to_string(),
                league_slug: "league".to_string(),
                is_loan: false,
                transfer_fee: None,
                statistics: a,
                seq_id: 1,
            },
            PlayerStatisticsHistoryItem {
                season: Season::new(2026),
                team_name: "other".to_string(),
                team_slug: "other".to_string(),
                team_reputation: 5_000,
                league_name: "League".to_string(),
                league_slug: "league".to_string(),
                is_loan: true,
                transfer_fee: Some(0.0),
                statistics: PlayerStatistics {
                    played: 15,
                    ..Default::default()
                },
                seq_id: 2,
            },
            PlayerStatisticsHistoryItem {
                season: Season::new(2027),
                team_name: "spartak".to_string(),
                team_slug: "spartak".to_string(),
                team_reputation: 5_000,
                league_name: "League".to_string(),
                league_slug: "league".to_string(),
                is_loan: false,
                transfer_fee: None,
                statistics: c,
                seq_id: 3,
            },
        ]);
        let empty_stats = PlayerStatistics::default();
        let live = empty_live(&empty_stats);
        let rows = PlayerStatisticsProjection::player_history_rows(&hist, &live, d(2028, 9, 1));
        // Exactly one row per (year, team, is_loan); the loan row
        // covers 2026 and no synthetic Spartak row was added.
        let spartak_2026 = rows
            .iter()
            .filter(|r| r.season.start_year == 2026 && r.team_slug == "spartak")
            .count();
        assert_eq!(
            spartak_2026, 0,
            "loan-covered year must not receive a parent-club placeholder"
        );
    }

    #[test]
    fn canonical_ledger_survives_when_legacy_items_dropped_the_row() {
        // The point of the canonical ledger: storage filters that strip
        // a row from `history.items` cannot hide it from the projection.
        // We simulate that exact pattern — write a canonical ledger
        // entry for 2026/27 directly, leave `items` empty for that
        // year — and verify the projection still surfaces the row.
        let team_info = TeamInfo {
            name: "Spartak Moscow".to_string(),
            slug: "spartak".to_string(),
            reputation: 5_000,
            league_name: "Premier League".to_string(),
            league_slug: "premier-league".to_string(),
        };
        let mut hist = PlayerStatisticsHistory::from_items(vec![
            frozen(2025, "spartak", 22, 0),
            frozen(2027, "spartak", 14, 0),
        ]);
        // 2026/27 is missing from `items` — the storage filters
        // dropped it. The canonical ledger gets the row written
        // directly (this is what `record_season_end` now does for
        // every closing-team write, no filters in between).
        hist.append_to_ledger(
            2026,
            &team_info,
            PlayerStatCompetitionKind::League,
            false,
            None,
            None,
            None,
            PlayerStatistics::default(),
        );

        let empty_stats = PlayerStatistics::default();
        let live = empty_live(&empty_stats);
        let rows = PlayerStatisticsProjection::player_history_rows(&hist, &live, d(2028, 9, 1));
        let years: Vec<u16> = rows
            .iter()
            .filter(|r| r.team_slug == "spartak")
            .map(|r| r.season.start_year)
            .collect();
        assert!(
            years.contains(&2026),
            "canonical ledger must surface a row even when legacy `items` dropped it; \
             got years: {:?}",
            years
        );
    }

    #[test]
    fn canonical_ledger_idempotent_merge_on_repeat_writes() {
        // Repeated `record_season_end` for the same (year, team, kind, is_loan)
        // must merge stats, not duplicate the row. Models the multi-league
        // country pattern where snapshot fires twice for the same season.
        let team_info = TeamInfo {
            name: "Spartak Moscow".to_string(),
            slug: "spartak".to_string(),
            reputation: 5_000,
            league_name: "Premier League".to_string(),
            league_slug: "premier-league".to_string(),
        };
        let mut hist = PlayerStatisticsHistory::new();
        let s1 = PlayerStatistics {
            played: 10,
            ..Default::default()
        };
        let s2 = PlayerStatistics {
            played: 5,
            ..Default::default()
        };
        hist.append_to_ledger(
            2026,
            &team_info,
            PlayerStatCompetitionKind::League,
            false,
            None,
            None,
            None,
            s1,
        );
        hist.append_to_ledger(
            2026,
            &team_info,
            PlayerStatCompetitionKind::League,
            false,
            None,
            None,
            None,
            s2,
        );
        let league_rows: Vec<_> = hist
            .season_ledger
            .iter()
            .filter(|e| {
                e.season_start_year == 2026
                    && e.team_slug == "spartak"
                    && e.competition_kind == PlayerStatCompetitionKind::League
            })
            .collect();
        assert_eq!(league_rows.len(), 1, "repeat writes must merge in place");
        assert_eq!(league_rows[0].statistics.played, 15);
    }

    #[test]
    fn canonical_ledger_keeps_league_and_continental_under_one_row() {
        // ContinentalCup written separately must fold into the season's
        // League row at render time, exactly once.
        let team_info = TeamInfo {
            name: "Juventus".to_string(),
            slug: "juventus".to_string(),
            reputation: 5_000,
            league_name: "Serie A".to_string(),
            league_slug: "serie-a".to_string(),
        };
        let mut hist = PlayerStatisticsHistory::new();
        let league = PlayerStatistics {
            played: 28,
            goals: 6,
            ..Default::default()
        };
        hist.append_to_ledger(
            2024,
            &team_info,
            PlayerStatCompetitionKind::League,
            false,
            None,
            None,
            None,
            league,
        );
        let cont = PlayerStatistics {
            played: 10,
            goals: 5,
            ..Default::default()
        };
        hist.append_to_ledger(
            2024,
            &team_info,
            PlayerStatCompetitionKind::ContinentalCup,
            false,
            None,
            None,
            None,
            cont,
        );

        let empty_stats = PlayerStatistics::default();
        let live = empty_live(&empty_stats);
        let rows = PlayerStatisticsProjection::player_history_rows(&hist, &live, d(2026, 9, 1));
        let row = rows
            .iter()
            .find(|r| r.season.start_year == 2024 && r.team_slug == "juventus")
            .expect("league row must exist");
        assert_eq!(row.statistics.played, 38, "28 league + 10 continental");
        assert_eq!(row.statistics.goals, 11, "6 league + 5 continental");
        // Only one row for the (year, team, is_loan) group — no
        // duplicate Continental-only render line.
        assert_eq!(
            rows.iter()
                .filter(|r| r.season.start_year == 2024 && r.team_slug == "juventus")
                .count(),
            1
        );
    }

    #[test]
    fn history_drops_zero_app_phantom_loan_alongside_played_parent_row() {
        // User-reported repro: a player plays 36 league games at
        // Spartak Moscow in 2025/26 then goes on loan to Pari in late
        // May 2026. `Season::from_date` puts that May date in the
        // 2025/26 window, so the loan ledger row gets stamped under
        // 2025/26 even though the player effectively spent the
        // season at Spartak. The projection must drop the phantom
        // loan row because a sibling for the same year has games.
        let spartak = TeamInfo {
            name: "Spartak Moscow".to_string(),
            slug: "spartak".to_string(),
            reputation: 5_000,
            league_name: "Premier League".to_string(),
            league_slug: "russian-premier-league".to_string(),
        };
        let pari = TeamInfo {
            name: "Pari Nizhniy Novgorod".to_string(),
            slug: "pari".to_string(),
            reputation: 2_000,
            league_name: "Premier League".to_string(),
            league_slug: "russian-premier-league".to_string(),
        };
        let mut hist = PlayerStatisticsHistory::new();
        let spartak_played = PlayerStatistics {
            played: 36,
            ..Default::default()
        };
        hist.append_to_ledger(
            2025,
            &spartak,
            PlayerStatCompetitionKind::League,
            false,
            None,
            None,
            None,
            spartak_played,
        );
        // Phantom: 0 apps, free-loan sentinel fee, loan row stamped
        // by the late-May loan event.
        hist.append_to_ledger(
            2025,
            &pari,
            PlayerStatCompetitionKind::League,
            true,
            Some(0.0),
            None,
            None,
            PlayerStatistics::default(),
        );

        let empty_stats = PlayerStatistics::default();
        let live = empty_live(&empty_stats);
        let rows = PlayerStatisticsProjection::player_history_rows(&hist, &live, d(2027, 9, 1));
        let pari_2025_count = rows
            .iter()
            .filter(|r| r.season.start_year == 2025 && r.team_slug == "pari")
            .count();
        assert_eq!(
            pari_2025_count, 0,
            "phantom 0-app loan row alongside a played parent must be dropped"
        );
        let spartak_2025 = rows
            .iter()
            .find(|r| r.season.start_year == 2025 && r.team_slug == "spartak")
            .expect("real parent row must remain");
        assert_eq!(spartak_2025.statistics.played, 36);
    }

    #[test]
    fn history_keeps_short_zero_app_loan_alongside_played_parent_row() {
        // User-reported repro (Sokolić / Orel): a brief loan the player
        // never featured in, sandwiched inside a season he otherwise
        // spent at his parent club. The move is listed on /transfers, so
        // /history must show it too — a real spell with real time at the
        // club is never collapsed, however short it was. This is the
        // mirror of `history_drops_zero_app_phantom_loan_alongside_
        // played_parent_row`: same shape, but that one has NO coverage
        // data (so the sibling heuristic calls it a mis-stamped phantom)
        // while this one carries a genuine multi-week window.
        let parent = TeamInfo {
            name: "River Plate".to_string(),
            slug: "river-plate".to_string(),
            reputation: 5_000,
            league_name: "Primera".to_string(),
            league_slug: "argentina-primera".to_string(),
        };
        let orel = TeamInfo {
            name: "Orel".to_string(),
            slug: "orel".to_string(),
            reputation: 900,
            league_name: "Second League".to_string(),
            league_slug: "russian-second-league".to_string(),
        };
        let mut hist = PlayerStatisticsHistory::new();
        let parent_played = PlayerStatistics {
            played: 28,
            ..Default::default()
        };
        hist.append_to_ledger(
            2025,
            &parent,
            PlayerStatCompetitionKind::League,
            false,
            None,
            Some(300),
            None,
            parent_played,
        );
        // The loan: 0 apps, no fee, but a real 35-day window — well
        // under the 40% coverage bar that collapses quiet non-loan rows.
        hist.append_to_ledger(
            2025,
            &orel,
            PlayerStatCompetitionKind::League,
            true,
            None,
            Some(35),
            None,
            PlayerStatistics::default(),
        );

        let empty_stats = PlayerStatistics::default();
        let live = empty_live(&empty_stats);
        let rows = PlayerStatisticsProjection::player_history_rows(&hist, &live, d(2027, 9, 1));
        let orel_row = rows
            .iter()
            .find(|r| r.season.start_year == 2025 && r.team_slug == "orel")
            .expect("short 0-app loan spell must still show in history");
        assert!(orel_row.is_loan, "the Orel row must be labelled a loan");
        let parent_row = rows
            .iter()
            .find(|r| r.season.start_year == 2025 && r.team_slug == "river-plate")
            .expect("parent row must remain");
        assert_eq!(parent_row.statistics.played, 28);
    }

    #[test]
    fn history_drops_zero_day_loan_window_as_phantom() {
        // The one loan that is not a real event: a spell whose window
        // covered no days at all — a re-seed closed by a return
        // processed in the same tick. A real loan always spans days.
        let parent = TeamInfo {
            name: "River Plate".to_string(),
            slug: "river-plate".to_string(),
            reputation: 5_000,
            league_name: "Primera".to_string(),
            league_slug: "argentina-primera".to_string(),
        };
        let orel = TeamInfo {
            name: "Orel".to_string(),
            slug: "orel".to_string(),
            reputation: 900,
            league_name: "Second League".to_string(),
            league_slug: "russian-second-league".to_string(),
        };
        let mut hist = PlayerStatisticsHistory::new();
        let parent_played = PlayerStatistics {
            played: 28,
            ..Default::default()
        };
        hist.append_to_ledger(
            2025,
            &parent,
            PlayerStatCompetitionKind::League,
            false,
            None,
            Some(300),
            None,
            parent_played,
        );
        hist.append_to_ledger(
            2025,
            &orel,
            PlayerStatCompetitionKind::League,
            true,
            None,
            Some(0),
            None,
            PlayerStatistics::default(),
        );

        let empty_stats = PlayerStatistics::default();
        let live = empty_live(&empty_stats);
        let rows = PlayerStatisticsProjection::player_history_rows(&hist, &live, d(2027, 9, 1));
        assert!(
            !rows
                .iter()
                .any(|r| r.season.start_year == 2025 && r.team_slug == "orel"),
            "a zero-day loan window is a phantom seed, not a spell"
        );
    }

    #[test]
    fn history_keeps_loan_row_when_it_is_the_sole_record_of_the_season() {
        // A 0-app loan with NO sibling for the season (e.g. a continuous
        // multi-season loan whose middle year had no parent-club row)
        // must remain — it's the only record of where the player was.
        let loan_to = TeamInfo {
            name: "LoanClub".to_string(),
            slug: "loan-club".to_string(),
            reputation: 1_000,
            league_name: "League".to_string(),
            league_slug: "league".to_string(),
        };
        let mut hist = PlayerStatisticsHistory::new();
        hist.append_to_ledger(
            2025,
            &loan_to,
            PlayerStatCompetitionKind::League,
            true,
            Some(0.0),
            None,
            None,
            PlayerStatistics::default(),
        );

        let empty_stats = PlayerStatistics::default();
        let live = empty_live(&empty_stats);
        let rows = PlayerStatisticsProjection::player_history_rows(&hist, &live, d(2027, 9, 1));
        let kept = rows
            .iter()
            .any(|r| r.season.start_year == 2025 && r.team_slug == "loan-club" && r.is_loan);
        assert!(
            kept,
            "loan row must be kept when it's the only career mark of the season"
        );
    }

    #[test]
    fn history_keeps_empty_loan_row_alongside_owning_club_row() {
        // User rule: every loan spell must show, even at 0 apps. A player
        // loaned out who never featured still gets the loan row; the
        // owning-club "career home" row coexists with it. Neither erases
        // the other — only a sibling that actually PLAYED games would mark
        // the loan a phantom (covered by a separate test).
        let parent = TeamInfo {
            name: "Spartak Moscow".to_string(),
            slug: "spartak-moscow".to_string(),
            reputation: 5_000,
            league_name: "Premier League".to_string(),
            league_slug: "russian-premier-league".to_string(),
        };
        let loan_to = TeamInfo {
            name: "Zenit".to_string(),
            slug: "zenit".to_string(),
            reputation: 5_000,
            league_name: "Premier League".to_string(),
            league_slug: "russian-premier-league".to_string(),
        };
        let mut hist = PlayerStatisticsHistory::new();
        hist.append_to_ledger(
            2026,
            &parent,
            PlayerStatCompetitionKind::League,
            false,
            None,
            None,
            None,
            PlayerStatistics::default(),
        );
        hist.append_to_ledger(
            2026,
            &loan_to,
            PlayerStatCompetitionKind::League,
            true,
            Some(0.0),
            None,
            None,
            PlayerStatistics::default(),
        );

        let empty_stats = PlayerStatistics::default();
        let live = empty_live(&empty_stats);
        let rows = PlayerStatisticsProjection::player_history_rows(&hist, &live, d(2027, 9, 1));
        assert!(
            rows.iter()
                .any(|r| r.season.start_year == 2026 && r.team_slug == "zenit" && r.is_loan),
            "empty loan row must be kept; got {:?}",
            rows.iter()
                .map(|r| format!("{}{}", r.team_slug, if r.is_loan { "(loan)" } else { "" }))
                .collect::<Vec<_>>()
        );
        assert!(
            rows.iter().any(|r| r.season.start_year == 2026
                && r.team_slug == "spartak-moscow"
                && !r.is_loan),
            "owning-club row must coexist with the loan"
        );
    }

    #[test]
    fn history_drops_owning_club_row_for_later_full_loan_season_but_keeps_debut() {
        // User report: a player owned by Spartak spends 2026/27 (debut),
        // 2027/28 and 2028/29 on loan. The debut Spartak row stays; the
        // 0-app Spartak rows for the later full-loan seasons are redundant
        // noise and must drop. The loan rows always remain.
        let spartak = TeamInfo {
            name: "Spartak Moscow".to_string(),
            slug: "spartak".to_string(),
            reputation: 5_000,
            league_name: "Premier League".to_string(),
            league_slug: "rpl".to_string(),
        };
        let mut hist = PlayerStatisticsHistory::new();
        let loan_clubs = [
            ("zenit", 2026, 0u16),
            ("krylya", 2027, 1),
            ("krylya", 2028, 29),
        ];
        for year in [2026u16, 2027, 2028] {
            // Owning-club 0-app row each season.
            hist.append_to_ledger(
                year,
                &spartak,
                PlayerStatCompetitionKind::League,
                false,
                None,
                None,
                None,
                PlayerStatistics::default(),
            );
        }
        for (slug, year, games) in loan_clubs {
            let s = PlayerStatistics {
                played: games,
                ..Default::default()
            };
            let club = TeamInfo {
                name: slug.to_string(),
                slug: slug.to_string(),
                reputation: 4_000,
                league_name: "Premier League".to_string(),
                league_slug: "rpl".to_string(),
            };
            hist.append_to_ledger(
                year,
                &club,
                PlayerStatCompetitionKind::League,
                true,
                Some(0.0),
                None,
                None,
                s,
            );
        }

        let empty_stats = PlayerStatistics::default();
        let live = empty_live(&empty_stats);
        let rows = PlayerStatisticsProjection::player_history_rows(&hist, &live, d(2030, 9, 1));
        let has = |y: u16, slug: &str, loan: bool| {
            rows.iter()
                .any(|r| r.season.start_year == y && r.team_slug == slug && r.is_loan == loan)
        };
        // Debut owning-club row kept; later full-loan owning-club rows dropped.
        assert!(
            has(2026, "spartak", false),
            "debut owning-club row must stay"
        );
        assert!(
            !has(2027, "spartak", false),
            "later full-loan owning-club row must drop"
        );
        assert!(
            !has(2028, "spartak", false),
            "later full-loan owning-club row must drop"
        );
        // All loan rows always present, even the 0-app one.
        assert!(has(2026, "zenit", true));
        assert!(has(2027, "krylya", true));
        assert!(has(2028, "krylya", true));
    }

    #[test]
    fn history_keeps_parent_club_row_during_loan_out_season_after_freeze() {
        // User-reported repro: a player owned by Spartak is loaned to
        // Zenit for their debut season. During the season the table shows
        // both rows; once the season freezes, the Spartak 0-app parent
        // row must NOT collapse — it's the player's owning club ("career
        // home"), and the loan sibling alone shouldn't erase it. The
        // re-seed drops the parent fee to `None`, so the fee gate must
        // not be what decides this.
        let spartak = TeamInfo {
            name: "Spartak Moscow".to_string(),
            slug: "spartak-moscow".to_string(),
            reputation: 5_000,
            league_name: "Premier League".to_string(),
            league_slug: "russian-premier-league".to_string(),
        };
        let zenit = TeamInfo {
            name: "Zenit".to_string(),
            slug: "zenit".to_string(),
            reputation: 5_000,
            league_name: "Premier League".to_string(),
            league_slug: "russian-premier-league".to_string(),
        };
        let mut hist = PlayerStatisticsHistory::new();
        // Parent club, 0 apps, no fee (re-seed dropped it).
        hist.append_to_ledger(
            2026,
            &spartak,
            PlayerStatCompetitionKind::League,
            false,
            None,
            None,
            None,
            PlayerStatistics::default(),
        );
        // Loan-out spell with real games.
        let zenit_played = PlayerStatistics {
            played: 20,
            goals: 3,
            ..Default::default()
        };
        hist.append_to_ledger(
            2026,
            &zenit,
            PlayerStatCompetitionKind::League,
            true,
            Some(0.0),
            None,
            None,
            zenit_played,
        );

        let empty_stats = PlayerStatistics::default();
        let live = empty_live(&empty_stats);
        let rows = PlayerStatisticsProjection::player_history_rows(&hist, &live, d(2027, 9, 1));
        assert!(
            rows.iter().any(|r| r.season.start_year == 2026
                && r.team_slug == "spartak-moscow"
                && !r.is_loan),
            "parent-club row must survive the freeze alongside the loan row; got {:?}",
            rows.iter()
                .map(|r| format!(
                    "{}:{}{}",
                    r.season.start_year,
                    r.team_slug,
                    if r.is_loan { "(loan)" } else { "" }
                ))
                .collect::<Vec<_>>()
        );
        assert!(
            rows.iter()
                .any(|r| r.season.start_year == 2026 && r.team_slug == "zenit" && r.is_loan),
            "loan row must remain too"
        );
    }

    #[test]
    fn projection_is_pure_when_called_twice() {
        let mut hist = PlayerStatisticsHistory::from_items(vec![frozen(2024, "juventus", 30, 8)]);
        hist.current
            .push(current_entry("juventus", d(2025, 8, 1), None));
        let live_league = stats(15, 3);
        let live_friendly = PlayerStatistics::default();
        let live = PlayerLiveStatsInput {
            league: &live_league,
            friendly: &live_friendly,
            cups: &[],
            friendly_source_slug: "",
        };

        let frozen_items_before = hist.items.len();
        let current_before = hist.current.len();

        let rows_a = PlayerStatisticsProjection::player_history_rows(&hist, &live, d(2025, 10, 1));
        let rows_b = PlayerStatisticsProjection::player_history_rows(&hist, &live, d(2025, 10, 1));

        assert_eq!(rows_a.len(), rows_b.len());
        for (a, b) in rows_a.iter().zip(rows_b.iter()) {
            assert_eq!(a.season.start_year, b.season.start_year);
            assert_eq!(a.team_slug, b.team_slug);
            assert_eq!(a.statistics.played, b.statistics.played);
            assert_eq!(a.statistics.goals, b.statistics.goals);
        }
        assert_eq!(hist.items.len(), frozen_items_before);
        assert_eq!(hist.current.len(), current_before);
    }

    #[test]
    fn weighted_rating_blends_through_ledger_merge() {
        // Two seasons at 7.0 and 6.0 (full starter weight each) → 6.5.
        let mut a = PlayerStatistics::default();
        for _ in 0..10 {
            a.played += 1;
            a.record_match_rating(7.0, 90, true);
        }
        let mut b = PlayerStatistics::default();
        for _ in 0..10 {
            b.played += 1;
            b.record_match_rating(6.0, 90, true);
        }

        let hist = PlayerStatisticsHistory::from_items(vec![
            PlayerStatisticsHistoryItem {
                season: Season::new(2024),
                team_name: "juventus".to_string(),
                team_slug: "juventus".to_string(),
                team_reputation: 5_000,
                league_name: "League".to_string(),
                league_slug: "league".to_string(),
                is_loan: false,
                transfer_fee: None,
                statistics: a,
                seq_id: 1,
            },
            PlayerStatisticsHistoryItem {
                season: Season::new(2025),
                team_name: "juventus".to_string(),
                team_slug: "juventus".to_string(),
                team_reputation: 5_000,
                league_name: "League".to_string(),
                league_slug: "league".to_string(),
                is_loan: false,
                transfer_fee: None,
                statistics: b,
                seq_id: 2,
            },
        ]);
        let empty_stats = PlayerStatistics::default();
        let live = empty_live(&empty_stats);
        let rows = PlayerStatisticsProjection::player_history_rows(&hist, &live, d(2026, 9, 1));
        let totals = PlayerStatisticsProjection::player_history_totals(&rows);
        let weighted = totals.weighted_average_rating();
        assert!(
            (weighted - 6.5).abs() < 0.01,
            "weighted merge expected ~6.5, got {}",
            weighted
        );
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Projection invariants:
//
//   - non-League entries do NOT use `is_loan` as a grouping key
//   - League entries are the only source of row is_loan / transfer_fee
//   - Friendly never contributes to career totals
//   - Competitive cups contribute exactly once (folded into the row's League)
//   - breakdown order is League → ContinentalCup → DomesticCup → Friendly,
//     stable within a kind
//   - every visible history row has a matching breakdown (no drift)
// ─────────────────────────────────────────────────────────────────────────────
#[cfg(test)]
mod projection_invariants_tests {
    use super::*;
    use crate::club::player::statistics::history::{CurrentSeasonEntry, PlayerStatisticsHistory};
    use crate::club::player::statistics::ledger::LiveCupSlice;
    use crate::club::player::statistics::types::TeamInfo;
    use crate::continent::competitions::{CHAMPIONS_LEAGUE_SLUG, EUROPA_LEAGUE_SLUG};

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    fn stats(played: u16, goals: u16) -> PlayerStatistics {
        PlayerStatistics {
            played,
            goals,
            ..Default::default()
        }
    }

    fn team(slug: &str, league_slug: &str) -> TeamInfo {
        TeamInfo {
            name: slug.to_string(),
            slug: slug.to_string(),
            reputation: 5_000,
            league_name: "L".to_string(),
            league_slug: league_slug.to_string(),
        }
    }

    fn empty_live<'a>(s: &'a PlayerStatistics) -> PlayerLiveStatsInput<'a> {
        PlayerLiveStatsInput {
            league: s,
            friendly: s,
            cups: &[],
            friendly_source_slug: "",
        }
    }

    #[test]
    fn non_league_grouping_ignores_is_loan() {
        // The row's League entry is is_loan=true. The drain-style
        // non-League entries are written with is_loan=false (the
        // recorder's hardcoded value). Both must group into ONE
        // breakdown — grouping ignores is_loan for non-League.
        // Use a PAST season so the League entry is read from the
        // canonical ledger (current-year League comes from history.current).
        let info = team("pari", "rpl");
        let mut hist = PlayerStatisticsHistory::new();
        hist.append_to_ledger(
            2026,
            &info,
            PlayerStatCompetitionKind::League,
            true,
            Some(0.0),
            None,
            None,
            stats(9, 0),
        );
        hist.record_friendly(2026, &info, "rpl-u19".to_string(), stats(2, 0));
        hist.record_domestic_cup(2026, &info, "russia-cup".to_string(), stats(1, 0));

        let empty = PlayerStatistics::default();
        let live = empty_live(&empty);
        let bds =
            PlayerStatisticsProjection::player_history_breakdowns(&hist, &live, d(2028, 9, 1));
        let pari: Vec<_> = bds
            .iter()
            .filter(|b| b.season_start_year == 2026 && b.team_slug == "pari")
            .collect();
        assert_eq!(
            pari.len(),
            1,
            "non-League entries must not orphan into a second breakdown"
        );
        assert!(
            pari[0].is_loan,
            "loan label inherited from the League entry"
        );
    }

    #[test]
    fn row_is_loan_and_fee_come_from_league_entries_only() {
        // Two League rows for the same (year, team, league): one loan
        // (older seq), one permanent (newer seq, with a fee). The row
        // adopts the latest LEAGUE entry's (is_loan, transfer_fee).
        // A non-League entry's hardcoded is_loan=false / fee=None must
        // NEVER overwrite this. PAST season so the canonical ledger
        // sources the League entries directly.
        let info = team("juventus", "serie-a");
        let mut hist = PlayerStatisticsHistory::new();
        hist.append_to_ledger(
            2026,
            &info,
            PlayerStatCompetitionKind::League,
            true,
            Some(0.0),
            None,
            None,
            stats(5, 0),
        );
        hist.append_to_ledger(
            2026,
            &info,
            PlayerStatCompetitionKind::League,
            false,
            Some(5_000_000.0),
            None,
            None,
            stats(8, 1),
        );
        // Non-League entries written AFTER League (newer seq) must not
        // hijack the row's metadata.
        hist.record_friendly(2026, &info, "serie-a".to_string(), stats(3, 0));
        hist.record_continental(2026, &info, CHAMPIONS_LEAGUE_SLUG.to_string(), stats(7, 2));

        let empty = PlayerStatistics::default();
        let live = empty_live(&empty);
        let rows = PlayerStatisticsProjection::player_history_rows(&hist, &live, d(2028, 9, 1));
        let juve = rows
            .iter()
            .find(|r| r.season.start_year == 2026 && r.team_slug == "juventus")
            .expect("row missing");
        assert!(!juve.is_loan, "latest League entry is permanent");
        assert_eq!(juve.transfer_fee, Some(5_000_000.0));
    }

    #[test]
    fn domestic_cup_contributes_to_career_totals_but_friendly_does_not() {
        let info = team("inter", "serie-a");
        let mut hist = PlayerStatisticsHistory::new();
        hist.append_to_ledger(
            2025,
            &info,
            PlayerStatCompetitionKind::League,
            false,
            None,
            None,
            None,
            stats(30, 8),
        );
        hist.record_friendly(2025, &info, "serie-a".to_string(), stats(5, 2));
        hist.record_domestic_cup(2025, &info, "coppa-italia".to_string(), stats(4, 1));

        let empty = PlayerStatistics::default();
        let live = empty_live(&empty);
        let rows = PlayerStatisticsProjection::player_history_rows(&hist, &live, d(2027, 9, 1));
        let totals = PlayerStatisticsProjection::player_history_totals(&rows);
        assert_eq!(
            totals.played, 34,
            "DomesticCup included; Friendly excluded from totals"
        );
        assert_eq!(totals.goals, 9);
    }

    #[test]
    fn continental_cup_contributes_to_career_totals_exactly_once() {
        let info = team("juventus", "serie-a");
        let mut hist = PlayerStatisticsHistory::new();
        hist.append_to_ledger(
            2025,
            &info,
            PlayerStatCompetitionKind::League,
            false,
            None,
            None,
            None,
            stats(28, 6),
        );
        // Two continental tournaments in one season.
        hist.record_continental(2025, &info, CHAMPIONS_LEAGUE_SLUG.to_string(), stats(10, 5));
        hist.record_continental(2025, &info, EUROPA_LEAGUE_SLUG.to_string(), stats(4, 1));

        let empty = PlayerStatistics::default();
        let live = empty_live(&empty);
        let rows = PlayerStatisticsProjection::player_history_rows(&hist, &live, d(2027, 9, 1));
        let row = rows
            .iter()
            .find(|r| r.season.start_year == 2025 && r.team_slug == "juventus")
            .unwrap();
        // 28 league + 10 UCL + 4 UEL = 42, each folded ONCE.
        assert_eq!(row.statistics.played, 42);
        assert_eq!(row.statistics.goals, 12);

        // Same row, projecting again: still 42 — pure, idempotent.
        let rows_b = PlayerStatisticsProjection::player_history_rows(&hist, &live, d(2027, 9, 1));
        let row_b = rows_b
            .iter()
            .find(|r| r.season.start_year == 2025 && r.team_slug == "juventus")
            .unwrap();
        assert_eq!(row_b.statistics.played, 42);
    }

    #[test]
    fn breakdown_order_is_league_continental_domestic_friendly() {
        let info = team("juventus", "serie-a");
        let mut hist = PlayerStatisticsHistory::new();
        // Insert in REVERSE order of expected output to prove sorting.
        hist.record_friendly(2025, &info, "serie-a".to_string(), stats(3, 0));
        hist.record_domestic_cup(2025, &info, "coppa-italia".to_string(), stats(4, 1));
        hist.record_continental(2025, &info, CHAMPIONS_LEAGUE_SLUG.to_string(), stats(8, 3));
        hist.append_to_ledger(
            2025,
            &info,
            PlayerStatCompetitionKind::League,
            false,
            None,
            None,
            None,
            stats(28, 6),
        );

        let empty = PlayerStatistics::default();
        let live = empty_live(&empty);
        let bds =
            PlayerStatisticsProjection::player_history_breakdowns(&hist, &live, d(2027, 1, 1));
        let bd = bds
            .iter()
            .find(|b| b.season_start_year == 2025 && b.team_slug == "juventus")
            .unwrap();
        let kinds: Vec<PlayerStatCompetitionKind> =
            bd.competitions.iter().map(|c| c.competition_kind).collect();
        assert_eq!(
            kinds,
            vec![
                PlayerStatCompetitionKind::League,
                PlayerStatCompetitionKind::ContinentalCup,
                PlayerStatCompetitionKind::DomesticCup,
                PlayerStatCompetitionKind::Friendly,
            ],
            "breakdown kind order"
        );
    }

    #[test]
    fn breakdown_within_kind_keeps_first_seen_order() {
        // Two continental tournaments: UCL first, UEL second. Even
        // though sort_by_key is used, it's stable on identical keys —
        // within a kind, the first-seen entry stays first.
        let info = team("juventus", "serie-a");
        let mut hist = PlayerStatisticsHistory::new();
        hist.append_to_ledger(
            2025,
            &info,
            PlayerStatCompetitionKind::League,
            false,
            None,
            None,
            None,
            stats(28, 6),
        );
        hist.record_continental(2025, &info, CHAMPIONS_LEAGUE_SLUG.to_string(), stats(6, 2));
        hist.record_continental(2025, &info, EUROPA_LEAGUE_SLUG.to_string(), stats(4, 1));

        let empty = PlayerStatistics::default();
        let live = empty_live(&empty);
        let bds =
            PlayerStatisticsProjection::player_history_breakdowns(&hist, &live, d(2027, 1, 1));
        let bd = bds
            .iter()
            .find(|b| b.season_start_year == 2025 && b.team_slug == "juventus")
            .unwrap();
        let cont_slugs: Vec<&str> = bd
            .competitions
            .iter()
            .filter(|c| c.competition_kind == PlayerStatCompetitionKind::ContinentalCup)
            .map(|c| c.competition_slug.as_str())
            .collect();
        assert_eq!(cont_slugs, vec![CHAMPIONS_LEAGUE_SLUG, EUROPA_LEAGUE_SLUG]);
    }

    // ── Rows / breakdowns alignment ───────────────────────────────────

    #[test]
    fn every_visible_row_has_a_matching_breakdown_or_synthetic_fallback() {
        // Mixed scenario stressing every code path: frozen seasons,
        // continental ledger, current departed + active spells, live
        // cups + friendlies, gap year that triggers synthetic fill.
        let juve = team("juventus", "serie-a");
        let mut hist = PlayerStatisticsHistory::new();
        hist.append_to_ledger(
            2024,
            &juve,
            PlayerStatCompetitionKind::League,
            false,
            None,
            None,
            None,
            stats(30, 8),
        );
        hist.record_continental(2024, &juve, CHAMPIONS_LEAGUE_SLUG.to_string(), stats(10, 5));
        // 2025 frozen.
        hist.append_to_ledger(
            2025,
            &juve,
            PlayerStatCompetitionKind::League,
            false,
            None,
            None,
            None,
            stats(28, 6),
        );
        // 2026 deliberately missing → gap-fill territory.
        hist.append_to_ledger(
            2027,
            &juve,
            PlayerStatCompetitionKind::League,
            false,
            None,
            None,
            None,
            stats(20, 4),
        );
        // Current active spell at juventus.
        hist.current.push(CurrentSeasonEntry {
            team_name: "juventus".to_string(),
            team_slug: "juventus".to_string(),
            team_reputation: 5_000,
            league_name: "Serie A".to_string(),
            league_slug: "serie-a".to_string(),
            is_loan: false,
            transfer_fee: None,
            statistics: PlayerStatistics::default(),
            joined_date: d(2028, 8, 1),
            departed_date: None,
            seq_id: 99,
        });

        let live_league = stats(12, 3);
        let live_friendly = stats(2, 0);
        let live_cup = stats(5, 2);
        let cups = vec![LiveCupSlice {
            competition_slug: CHAMPIONS_LEAGUE_SLUG,
            competition_name: "Champions League".to_string(),
            statistics: &live_cup,
        }];
        let live = PlayerLiveStatsInput {
            league: &live_league,
            friendly: &live_friendly,
            cups: &cups,
            friendly_source_slug: "",
        };

        let rows = PlayerStatisticsProjection::player_history_rows(&hist, &live, d(2028, 10, 1));
        let bds =
            PlayerStatisticsProjection::player_history_breakdowns(&hist, &live, d(2028, 10, 1));

        // Each visible row must have a corresponding breakdown by
        // (year, team, league), OR — for synthetic gap-fill rows the
        // projection inserts at render time — the web layer falls
        // through to a single-League stub. Both modes are acceptable;
        // what's NOT acceptable is a row keyed differently from its
        // breakdown.
        let bd_keys: rustc_hash::FxHashSet<(u16, String, String)> = bds
            .iter()
            .map(|b| {
                (
                    b.season_start_year,
                    b.team_slug.clone(),
                    b.league_slug.clone(),
                )
            })
            .collect();
        for row in &rows {
            let key = (
                row.season.start_year,
                row.team_slug.clone(),
                row.league_slug.clone(),
            );
            let synthetic_gap = row.seq_id == 0 && row.statistics.total_games() == 0;
            assert!(
                bd_keys.contains(&key) || synthetic_gap,
                "row {:?} has no breakdown and is not a synthetic gap-fill",
                key
            );
        }

        // And: every breakdown key must correspond to a visible row OR
        // be excluded ONLY because the row was a phantom-drop (which
        // means the breakdown is unreachable and harmless). To prove
        // the latter case isn't masking a real bug, we assert there is
        // no breakdown that surfaces non-zero career-counting stats
        // without a matching row.
        let row_keys: rustc_hash::FxHashSet<(u16, String, String)> = rows
            .iter()
            .map(|r| {
                (
                    r.season.start_year,
                    r.team_slug.clone(),
                    r.league_slug.clone(),
                )
            })
            .collect();
        for bd in &bds {
            let key = (
                bd.season_start_year,
                bd.team_slug.clone(),
                bd.league_slug.clone(),
            );
            if row_keys.contains(&key) {
                continue;
            }
            let career_counting: u32 = bd
                .competitions
                .iter()
                .filter(|c| c.competition_kind.counts_toward_career_history())
                .map(|c| c.statistics.played as u32 + c.statistics.played_subs as u32)
                .sum();
            assert_eq!(
                career_counting, 0,
                "orphan breakdown {:?} carries career-counting stats with no visible row",
                key
            );
        }
    }

    #[test]
    fn titlecase_slug_handles_kebab_competition_slugs() {
        // Real cases pulled from generated databases: when a ledger
        // entry references a previous-country cup that doesn't appear
        // in the player's current spell, the projection now Title-
        // Cases the slug rather than leaking "copa-paraguay" verbatim.
        assert_eq!(
            PlayerStatisticsProjection::titlecase_slug("copa-paraguay"),
            "Copa Paraguay"
        );
        assert_eq!(
            PlayerStatisticsProjection::titlecase_slug("fa-cup"),
            "Fa Cup"
        );
        assert_eq!(
            PlayerStatisticsProjection::titlecase_slug("dfb-pokal"),
            "Dfb Pokal"
        );
        assert_eq!(
            PlayerStatisticsProjection::titlecase_slug("league"),
            "League"
        );
        assert_eq!(PlayerStatisticsProjection::titlecase_slug(""), "");
        // Stray double-dash shouldn't introduce a blank fragment.
        assert_eq!(
            PlayerStatisticsProjection::titlecase_slug("copa--del--rey"),
            "Copa Del Rey"
        );
    }

    #[test]
    fn resolve_cup_name_falls_back_to_titlecase_for_unknown_slug() {
        let live_league = stats(0, 0);
        let live_friendly = stats(0, 0);
        let live = PlayerLiveStatsInput {
            league: &live_league,
            friendly: &live_friendly,
            cups: &[],
            friendly_source_slug: "",
        };
        // Neither the live cup slice nor the domestic-cup override
        // mention `copa-paraguay`, so the resolver must Title-case
        // the slug rather than echoing the raw kebab string.
        let name = PlayerStatisticsProjection::resolve_cup_name("copa-paraguay", &live, None);
        assert_eq!(name, "Copa Paraguay");
    }

    #[test]
    fn origin_club_survives_transfer_out_before_first_senior_game() {
        // Kokarev case: seeded at the origin club at game start, zero
        // senior apps there (youth keeper — only friendlies), sold
        // mid-season, played at the new club, season frozen, page
        // rendered a year later. The origin row is kept by the freeze
        // (`is_initial_record`) and the projection must not re-drop it
        // as a phantom alongside the new club's played row.
        let mut hist = PlayerStatisticsHistory::new();
        hist.seed_initial_team(&team("krylya", "rpl"), d(2026, 7, 1), false);
        hist.record_transfer(
            PlayerStatistics::default(),
            &team("krylya", "rpl"),
            &team("spartak", "rpl"),
            1_600_000.0,
            d(2026, 9, 2),
        );
        hist.record_season_end(
            Season::new(2026),
            stats(2, 0),
            &team("spartak", "rpl"),
            false,
            Some(d(2026, 9, 2)),
        );

        let empty = PlayerStatistics::default();
        let live = empty_live(&empty);
        let rows = PlayerStatisticsProjection::player_history_rows(&hist, &live, d(2027, 12, 12));

        let origin = rows
            .iter()
            .find(|r| r.team_slug == "krylya")
            .expect("origin club row must survive the season-end freeze");
        assert_eq!(origin.season.start_year, 2026);
        assert_eq!(origin.statistics.total_games(), 0);

        let destination = rows
            .iter()
            .find(|r| r.team_slug == "spartak" && r.season.start_year == 2026)
            .expect("destination row missing");
        assert_eq!(destination.statistics.total_games(), 2);
        assert_eq!(destination.transfer_fee, Some(1_600_000.0));
    }

    #[test]
    fn origin_protection_does_not_keep_later_season_phantoms() {
        // The origin carve-out applies to the debut season only: a
        // 0-app no-fee spell in a LATER season, alongside a sibling
        // that actually played, is still the intra-club bounce phantom
        // the filter exists for.
        let mut hist = PlayerStatisticsHistory::new();
        hist.seed_initial_team(&team("krylya", "rpl"), d(2025, 7, 1), false);
        hist.record_season_end(
            Season::new(2025),
            stats(12, 0),
            &team("krylya", "rpl"),
            false,
            None,
        );
        // 2026/27: a phantom 0-app re-registration at a second club in
        // the same season the player demonstrably spent at Krylya.
        hist.append_to_ledger(
            2026,
            &team("krylya", "rpl"),
            PlayerStatCompetitionKind::League,
            false,
            None,
            None,
            None,
            stats(20, 1),
        );
        hist.append_to_ledger(
            2026,
            &team("dynamo", "rpl"),
            PlayerStatCompetitionKind::League,
            false,
            None,
            None,
            None,
            stats(0, 0),
        );

        let empty = PlayerStatistics::default();
        let live = empty_live(&empty);
        let rows = PlayerStatisticsProjection::player_history_rows(&hist, &live, d(2027, 12, 12));

        assert!(
            !rows
                .iter()
                .any(|r| r.team_slug == "dynamo" && r.season.start_year == 2026),
            "later-season 0-app phantom must still be dropped"
        );
        assert!(
            rows.iter()
                .any(|r| r.team_slug == "krylya" && r.season.start_year == 2026),
        );
    }

    // ─── Live-anchor fallback: player parked on a non-senior squad ───

    fn departed_home(
        slug: &str,
        league_slug: &str,
        joined: NaiveDate,
        departed: NaiveDate,
        seq_id: u32,
    ) -> CurrentSeasonEntry {
        CurrentSeasonEntry {
            team_name: slug.to_string(),
            team_slug: slug.to_string(),
            team_reputation: 5_000,
            league_name: "L".to_string(),
            league_slug: league_slug.to_string(),
            is_loan: false,
            transfer_fee: None,
            statistics: PlayerStatistics::default(),
            joined_date: joined,
            departed_date: Some(departed),
            seq_id,
        }
    }

    #[test]
    fn orphaned_live_counter_anchors_to_latest_spell() {
        // Luciano Sokolić (Slavia Prague U20, Dec 2030): the senior→youth
        // squad move closed the Main-alias spell and opened nothing
        // (senior-only history), so NO entry is active. His senior-callup
        // games keep booking into the live League counter — 19 by
        // December — which used to be orphaned: the Overview showed a
        // 0-app League row and History had no current-season row, while
        // the squad page (reading the live counter directly) showed 19.
        // The latest spell must anchor the counter, mirroring what the
        // season-end drain will freeze.
        let slavia = team("slavia-prague", "czech-first-league");
        let mut hist = PlayerStatisticsHistory::new();
        hist.append_to_ledger(
            2029,
            &slavia,
            PlayerStatCompetitionKind::League,
            false,
            None,
            None,
            None,
            stats(0, 0),
        );
        hist.current.push(departed_home(
            "slavia-prague",
            "czech-first-league",
            d(2030, 7, 1),
            d(2030, 9, 1),
            7,
        ));

        let live_league = stats(19, 0);
        let empty = PlayerStatistics::default();
        let live = PlayerLiveStatsInput {
            league: &live_league,
            friendly: &empty,
            cups: &[],
            friendly_source_slug: "",
        };

        let overview = PlayerStatisticsProjection::player_overview_statistics(
            &hist,
            &live,
            None,
            d(2030, 12, 8),
        );
        let league_row = overview
            .iter()
            .find(|r| r.competition_kind == PlayerStatCompetitionKind::League)
            .expect("Overview League row must exist");
        assert_eq!(
            league_row.statistics.played, 19,
            "orphaned live counter must surface in the Overview League row"
        );
        assert_eq!(
            league_row.competition_slug, "czech-first-league",
            "single-league season carries the real league slug"
        );

        let rows = PlayerStatisticsProjection::player_history_rows(&hist, &live, d(2030, 12, 8));
        let current_row = rows
            .iter()
            .find(|r| r.season.start_year == 2030 && r.team_slug == "slavia-prague")
            .expect("current-season row must render without an active spell");
        assert_eq!(current_row.statistics.played, 19);
        assert_eq!(
            rows.first().map(|r| r.season.start_year),
            Some(2030),
            "the anchored current-season row sorts on top"
        );
    }

    #[test]
    fn stale_departed_spell_from_prior_campaign_does_not_anchor() {
        // A long-unemployed free agent nothing sweeps: his last spell is
        // a departed entry from a PRIOR campaign. It must keep its own
        // season label — not be relabeled into the current year as a
        // phantom "where he is now" row (the live counters it would
        // anchor were drained at release anyway).
        let mut hist = PlayerStatisticsHistory::new();
        hist.append_to_ledger(
            2028,
            &team("dynamo", "rpl"),
            PlayerStatCompetitionKind::League,
            false,
            None,
            None,
            None,
            stats(11, 0),
        );
        hist.current.push(departed_home(
            "dynamo",
            "rpl",
            d(2029, 8, 5),
            d(2030, 3, 1),
            5,
        ));

        let empty = PlayerStatistics::default();
        let live = PlayerLiveStatsInput {
            league: &empty,
            friendly: &empty,
            cups: &[],
            friendly_source_slug: "",
        };

        // Deep into the NEXT campaign (2030/31).
        let rows = PlayerStatisticsProjection::player_history_rows(&hist, &live, d(2030, 12, 8));
        assert!(
            rows.iter()
                .any(|r| r.team_slug == "dynamo" && r.season.start_year == 2029),
            "the final spell keeps its own 2029/30 season label"
        );
        assert!(
            !rows.iter().any(|r| r.season.start_year == 2030),
            "no phantom current-season row for a clubless player"
        );
    }

    #[test]
    fn youth_live_friendly_slice_anchors_without_active_spell() {
        // A U19 player (no active spell after the youth placement) whose
        // matches all live in the friendly bucket, recorded from the
        // youth league. The live slice must anchor to the latest spell
        // and keep its youth-league slug so the Overview can label the
        // row "Premier League U19" instead of the generic "Friendly".
        let mut hist = PlayerStatisticsHistory::new();
        hist.current.push(departed_home(
            "krasnodar",
            "russian-premier-league",
            // Season-start join (the re-seed stamps Aug 1), closed by the
            // youth demotion a few weeks in.
            d(2030, 8, 1),
            d(2030, 9, 15),
            3,
        ));

        let empty = PlayerStatistics::default();
        let live_friendly = stats(12, 0);
        let live = PlayerLiveStatsInput {
            league: &empty,
            friendly: &live_friendly,
            cups: &[],
            friendly_source_slug: "russian-premier-league-u19",
        };

        let overview = PlayerStatisticsProjection::player_overview_statistics(
            &hist,
            &live,
            None,
            d(2030, 12, 8),
        );
        let friendly_row = overview
            .iter()
            .find(|r| r.competition_kind == PlayerStatCompetitionKind::Friendly)
            .expect("Overview Friendly row must exist without an active spell");
        assert_eq!(friendly_row.statistics.played, 12);
        assert_eq!(
            friendly_row.competition_slug, "russian-premier-league-u19",
            "youth-league source slug survives so the row shows the real league name"
        );
    }

    #[test]
    fn overview_friendly_source_matching_anchor_league_stays_generic() {
        // Senior pre-season friendlies carry no specific source league —
        // the recorder falls back to the active spell's own league slug.
        // That must NOT be surfaced as the row's competition (the page
        // would read "Serie A" for a friendly); it stays generic.
        let mut hist = PlayerStatisticsHistory::new();
        hist.current.push(CurrentSeasonEntry {
            team_name: "juventus".to_string(),
            team_slug: "juventus".to_string(),
            team_reputation: 5_000,
            league_name: "Serie A".to_string(),
            league_slug: "serie-a".to_string(),
            is_loan: false,
            transfer_fee: None,
            statistics: PlayerStatistics::default(),
            joined_date: d(2030, 7, 1),
            departed_date: None,
            seq_id: 4,
        });

        let empty = PlayerStatistics::default();
        let live_friendly = stats(3, 1);
        let live = PlayerLiveStatsInput {
            league: &empty,
            friendly: &live_friendly,
            cups: &[],
            friendly_source_slug: "",
        };

        let overview = PlayerStatisticsProjection::player_overview_statistics(
            &hist,
            &live,
            None,
            d(2030, 12, 8),
        );
        let friendly_row = overview
            .iter()
            .find(|r| r.competition_kind == PlayerStatCompetitionKind::Friendly)
            .expect("Overview Friendly row must exist");
        assert_eq!(friendly_row.statistics.played, 3);
        assert!(
            friendly_row.competition_slug.is_empty(),
            "a friendly sourced from the anchor's own league renders as the generic label"
        );
    }

    #[test]
    fn overview_league_row_uses_dominant_league_when_sources_mix() {
        // Borrowed-team appearances in another division merge into the
        // Overview League aggregate; the row is named after the DOMINANT
        // source (most games) — the page always shows a real league from
        // the leagues data, never a generic "League" label.
        let mut hist = PlayerStatisticsHistory::new();
        hist.current.push(CurrentSeasonEntry {
            team_name: "zenit".to_string(),
            team_slug: "zenit".to_string(),
            team_reputation: 5_000,
            league_name: "RPL".to_string(),
            league_slug: "russian-premier-league".to_string(),
            is_loan: false,
            transfer_fee: None,
            statistics: PlayerStatistics::default(),
            // Season-start join (the re-seed's stamp) so `Season::from_date`
            // maps the spell into the in-progress campaign, not the prior
            // one — a July date would trigger the multi-season backfill.
            joined_date: d(2030, 8, 10),
            departed_date: None,
            seq_id: 2,
        });
        *hist.secondary_team_statistics_mut(
            2030,
            "zenit-2",
            "Zenit 2",
            2_000,
            "russian-first-league",
            "First League",
        ) = stats(4, 0);

        let live_league = stats(9, 0);
        let empty = PlayerStatistics::default();
        let live = PlayerLiveStatsInput {
            league: &live_league,
            friendly: &empty,
            cups: &[],
            friendly_source_slug: "",
        };

        let overview = PlayerStatisticsProjection::player_overview_statistics(
            &hist,
            &live,
            None,
            d(2030, 12, 8),
        );
        let league_row = overview
            .iter()
            .find(|r| r.competition_kind == PlayerStatCompetitionKind::League)
            .expect("Overview League row must exist");
        assert_eq!(
            league_row.statistics.played, 13,
            "both leagues' games merge"
        );
        assert_eq!(
            league_row.competition_slug, "russian-premier-league",
            "the row is named after the dominant source (9 RPL games vs 4 borrowed)"
        );
    }
}
