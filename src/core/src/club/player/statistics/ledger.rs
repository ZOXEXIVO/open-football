//! Canonical ledger types for player career and competition statistics.
//!
//! The ledger is the homogeneous shape every projection consumes —
//! independent of where the underlying data physically lives. Storage
//! writes append ledger entries directly (idempotent merge on the
//! `(season, team, kind, is_loan)` key); the projection reads them
//! into [`PlayerHistoryRow`] / [`PlayerCompetitionStatsRow`].
//!
//! Types live in their own module so [`super::history`] can hold a
//! `Vec<PlayerStatLedgerEntry>` without dragging in the projection
//! impl and creating a module cycle.

use super::types::PlayerStatistics;
use crate::continent::competitions::{
    CHAMPIONS_LEAGUE_SLUG, CONFERENCE_LEAGUE_SLUG, COPA_LIBERTADORES_SLUG, EUROPA_LEAGUE_SLUG,
};
use crate::league::Season;
use chrono::NaiveDate;

/// Discriminates the four "kinds" of competitive context a stat slice
/// can belong to. Every renderable row is labelled with exactly one
/// kind, independent of which database object the underlying records
/// came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PlayerStatCompetitionKind {
    /// Senior league appearances (Serie A, Premier League, …). The
    /// History page rolls continental-cup apps into these rows.
    League,
    /// Domestic cup appearances (FA Cup, Coppa Italia, …).
    DomesticCup,
    /// Continental club-competition appearances (UCL / UEL / UECL /
    /// Copa Libertadores). Overview shows them per cup; History folds
    /// them into the season's League row exactly once.
    ContinentalCup,
    /// Historical senior cup appearances with no documented tournament.
    UnspecifiedCup,
    /// Pre-season / friendly / youth-league appearances. Visible in
    /// Statistics and the History breakdown, excluded from official totals.
    Friendly,
}

impl PlayerStatCompetitionKind {
    /// Map a cup competition slug to its continental-vs-domestic kind.
    /// The four continental slugs are the only authoritative continental
    /// identifiers; anything else is treated as a domestic cup.
    pub fn from_cup_slug(slug: &str) -> Self {
        if matches!(
            slug,
            CHAMPIONS_LEAGUE_SLUG
                | EUROPA_LEAGUE_SLUG
                | CONFERENCE_LEAGUE_SLUG
                | COPA_LIBERTADORES_SLUG
        ) {
            Self::ContinentalCup
        } else {
            Self::DomesticCup
        }
    }

    /// True when entries of this kind contribute to career history rows.
    /// League stints are the spine of a player's career; competitive cups
    /// fold into the season's League row. Friendlies stay separate.
    pub fn counts_toward_career_history(self) -> bool {
        !matches!(self, Self::Friendly)
    }
}

/// Immutable source record for a single stat slice. Storage appends
/// these (with merge on collision); the projection groups them into
/// render rows.
#[derive(Debug, Clone)]
pub struct PlayerStatLedgerEntry {
    /// Deterministic ordering token. Preserved purely so renderers can
    /// resolve ties between rows with the same `(season, team, kind)`;
    /// correctness must not depend on it.
    pub seq_id: u32,
    pub season_start_year: u16,
    pub team_slug: String,
    pub team_name: String,
    pub team_reputation: u16,
    pub league_slug: String,
    pub league_name: String,
    pub competition_kind: PlayerStatCompetitionKind,
    /// Stable competition identifier, empty for an unidentified competition.
    pub competition_slug: String,
    pub is_loan: bool,
    pub transfer_fee: Option<f64>,
    /// Days of the season window the spell(s) behind this entry actually
    /// covered — join→departure spans clamped to the season, summed
    /// across merged spells of the same `(season, team, kind, is_loan)`.
    /// `None` when the span is unknown (legacy `items` adapters,
    /// cup/friendly slices, synthetic gap rows); the projection treats
    /// unknown as full coverage. This is what lets the History page apply
    /// the "collapse a 0-app stint that covered <40% of the season" rule
    /// from real time-at-club data instead of sibling heuristics.
    pub coverage_days: Option<u16>,
    /// Last day of the season window the spell(s) behind this entry
    /// actually covered — `departed_date` clamped to the season, or the
    /// season's own last day when the player was still there when it
    /// closed; the MAX across merged spells of the same key, so a club
    /// the player left and came back to reads by its later leg. `None`
    /// when unknown (legacy `items` adapters, cup/friendly slices,
    /// synthetic gap rows).
    ///
    /// This is what orders the History page WITHIN a season: an
    /// interleaved career — signed, loaned out, recalled, loaned again —
    /// only reads correctly when the rows follow the real periods, and
    /// `seq_id` cannot supply them (a merged entry keeps the seq of its
    /// FIRST leg, and a post-return reserve re-place inflates it).
    pub spell_end: Option<NaiveDate>,
    pub statistics: PlayerStatistics,
}

/// Why a loan spell ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoanReturnCause {
    /// The agreed term ran out.
    EndOfSpell,
    /// Legacy recall without recorded grounds.
    Recall,
    BorrowerRelease,
    RecallMinutes,
    RecallEmergency,
    /// The loan was cancelled before its term.
    Cancellation,
}

/// A loan return, attached to the parent spell it restored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LoanReturn {
    /// `seq_id` of the parent-club spell the return restored.
    pub parent_seq: u32,
    pub date: NaiveDate,
    pub cause: LoanReturnCause,
}

/// One competition row on the player Overview, after the projection has
/// grouped per-competition slices for the current season.
#[derive(Debug, Clone)]
pub struct PlayerCompetitionStatsRow {
    pub competition_kind: PlayerStatCompetitionKind,
    /// Stable slug identifying the competition. Unnamed friendlies use an empty slug.
    pub competition_slug: String,
    /// Recorded display name if the league index and translations lack one.
    pub competition_name: String,
    pub statistics: PlayerStatistics,
}

impl PlayerCompetitionStatsRow {
    pub(super) fn from_entry(entry: PlayerStatLedgerEntry) -> Self {
        let name = match entry.competition_kind {
            PlayerStatCompetitionKind::League => entry.league_name,
            PlayerStatCompetitionKind::Friendly => entry
                .statistics
                .fielding_side()
                .filter(|s| {
                    !entry.competition_slug.is_empty()
                        && s.side.league_slug == entry.competition_slug
                })
                .map(|s| s.side.league_name.clone())
                .unwrap_or_default(),
            _ => String::new(),
        };
        Self {
            competition_kind: entry.competition_kind,
            competition_slug: entry.competition_slug,
            competition_name: name,
            statistics: entry.statistics,
        }
    }

    /// The caller selects the season or spell. Inside it, merge by kind
    /// and slug in first-seen order, independent of the displayed label.
    pub(super) fn add_to(self, rows: &mut Vec<Self>) {
        if let Some(row) = rows.iter_mut().find(|row| {
            row.competition_kind == self.competition_kind
                && row.competition_slug == self.competition_slug
        }) {
            row.statistics.merge_from(&self.statistics);
            if row.competition_name.is_empty() {
                row.competition_name = self.competition_name;
            }
        } else {
            rows.push(self);
        }
    }
}

/// One row on the player History, after the projection has grouped
/// ledger entries by `(season_start_year, team_slug, is_loan)`.
#[derive(Debug, Clone)]
pub struct PlayerHistoryRow {
    pub seq_id: u32,
    pub season: Season,
    pub team_slug: String,
    pub team_name: String,
    pub team_reputation: u16,
    pub league_slug: String,
    pub league_name: String,
    pub is_loan: bool,
    pub transfer_fee: Option<f64>,
    /// Latest [`PlayerStatLedgerEntry::spell_end`] of the entries folded
    /// into this row — the day the player's stay at this club ended
    /// inside this season. Orders rows within a season.
    pub spell_end: Option<NaiveDate>,
    /// The return event that restored this parent spell, when one was
    /// recorded. `None` for loan rows and for histories written before
    /// returns were stored.
    pub returned: Option<LoanReturn>,
    pub statistics: PlayerStatistics,
}

/// Inputs the projection needs from the live `Player` state. The live
/// caches are per-spell and get drained on transfer / loan / season
/// boundaries; the projection treats them as compatibility caches that
/// describe the still-active spell, not as the source of truth for
/// completed seasons.
#[derive(Debug, Clone)]
pub struct PlayerLiveStatsInput<'a> {
    /// Live per-spell league counter (`Player::statistics`). Surfaces
    /// as the active current-season League row.
    pub league: &'a PlayerStatistics,
    /// Live per-spell friendly counter (`Player::friendly_statistics`).
    pub friendly: &'a PlayerStatistics,
    /// Per-competition cup slices the engine has booked this spell
    /// (`Player::cup_statistics_by_competition`).
    pub cups: &'a [LiveCupSlice<'a>],
    /// Legacy source hint for a counter without recorded competitions or
    /// team sheets. Empty when the source is unknown.
    pub friendly_source_slug: &'a str,
}

/// One cup-competition slice from the live per-spell breakdown, paired
/// with the display name resolved by the caller (web layer reads from
/// `SimulatorData` / i18n). The projection itself stays free of
/// localisation / world lookups.
#[derive(Debug, Clone)]
pub struct LiveCupSlice<'a> {
    pub competition_slug: &'a str,
    pub competition_name: String,
    pub statistics: &'a PlayerStatistics,
}

/// Per-competition breakdown for a single History row, used by the
/// hover-reveal tooltip on the player History page. One line per
/// `(competition_kind, competition_slug)` — Champions League and
/// Europa League stay distinct, FA Cup and League Cup stay distinct.
/// Lines with zero appearances are omitted by the projection except
/// for the row's own League line, which is always shown.
#[derive(Debug, Clone)]
pub struct PlayerHistoryRowBreakdown {
    pub season_start_year: u16,
    pub team_slug: String,
    pub league_slug: String,
    pub is_loan: bool,
    pub competitions: Vec<PlayerCompetitionStatsRow>,
}

/// External-source row for the domestic cup. The web layer can pass
/// stats aggregated from the cup's stored match records here; the
/// projection treats this as the authoritative domestic-cup source and
/// drops any same-slug entries from the live per-spell breakdown to
/// keep cups read from exactly one source per render.
#[derive(Debug, Clone)]
pub struct DomesticCupOverride {
    pub competition_slug: String,
    pub competition_name: String,
    pub statistics: PlayerStatistics,
}
