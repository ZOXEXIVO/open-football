use super::friendly::FriendlyEntry;
use super::ledger::{
    LoanReturn, LoanReturnCause, PlayerStatCompetitionKind, PlayerStatLedgerEntry,
};
use super::registrations::Registrations;
use super::types::{CompetitiveTally, PlayerStatistics, SecondaryTeamStatistics, TeamInfo};
use crate::club::player::happiness::CompletedLoanSpell;
use crate::club::player::happiness::LoanSpellVerdict;
use crate::league::Season;
use crate::shared::AppendLog;
use chrono::NaiveDate;
use rustc_hash::FxHashSet;
use std::mem::take;

#[derive(Debug, Clone)]
pub struct PlayerStatisticsHistory {
    /// Frozen history from completed seasons. Never modified after write.
    pub items: AppendLog<PlayerStatisticsHistoryItem>,
    /// Current-season entries. Append-only during season, drained at season end.
    pub current: Vec<CurrentSeasonEntry>,
    /// Continental-cup statistics captured per (season, team spell). The
    /// player history page folds these into each season's league line so a
    /// player's Champions League / Europa League / Conference League / Copa
    /// Libertadores appearances count toward their career totals. Kept apart
    /// from `items` on purpose: the league-only career record other systems
    /// rely on (career-apps wage clauses, favourite-club evaluation) must not
    /// pick up cup games.
    pub continental: AppendLog<ContinentalSeasonStats>,
    /// Canonical append-only ledger. Every season-end / transfer / loan
    /// event writes a row here in addition to the legacy `items` /
    /// `current` / `continental` fields, with an idempotent merge on
    /// the `(season, team, kind, is_loan)` key. The projection reads
    /// from this ledger when populated and ignores the legacy fields,
    /// so storage drop filters can no longer hide a row from the
    /// renderer. Empty for save files written before this field
    /// existed — those still fall back to the legacy adapter.
    pub season_ledger: AppendLog<PlayerStatLedgerEntry>,
    /// Live, current-season league appearances the player made for a team
    /// OTHER than his active spell — the borrowed-across-club-teams case (a
    /// reserve fielded for the main XI, or a senior turning out for the "2"
    /// side). One slice per team; the projection renders each as its own
    /// in-progress-season History row, and the season-end snapshot freezes
    /// them into `season_ledger`. The home team's league games stay in
    /// `Player::statistics` as before, so this never double-counts. Empty
    /// for the overwhelming common case (one team).
    pub current_secondary: Vec<SecondaryTeamStatistics>,
    /// Full friendly lines for the open spell. Only the aggregate is
    /// exposed to simulation readers until the spell is filed.
    pub(super) current_friendlies: Vec<FriendlyEntry>,
    /// One observation per completed loan, independent of season and competition rows.
    pub completed_loans: Vec<CompletedLoanSpell>,
    /// One event per returned parent spell, keyed by the spell's sequence
    /// id. Histories written before this field existed carry no entry and
    /// fall back to the date-based projection rule.
    pub loan_returns: Vec<LoanReturn>,
    pub(super) registrations: Registrations,
    next_seq: u32,
}

/// One (season, club) slice of a player's continental-cup statistics,
/// frozen when the live per-spell cup bucket is about to be reset
/// (transfer / loan / season end). Read back by the player history page
/// to merge continental appearances into the season's league line.
#[derive(Debug, Clone)]
pub struct ContinentalSeasonStats {
    pub season_year: u16,
    pub team_slug: String,
    pub statistics: PlayerStatistics,
}

#[derive(Debug, Clone)]
pub struct PlayerStatisticsHistoryItem {
    pub season: Season,
    pub team_name: String,
    pub team_slug: String,
    pub team_reputation: u16,
    pub league_name: String,
    pub league_slug: String,
    pub is_loan: bool,
    pub transfer_fee: Option<f64>,
    pub statistics: PlayerStatistics,
    pub seq_id: u32,
}

impl PlayerStatisticsHistoryItem {
    pub(super) fn ledger_entry(&self) -> PlayerStatLedgerEntry {
        PlayerStatLedgerEntry {
            seq_id: self.seq_id,
            season_start_year: self.season.start_year,
            team_slug: self.team_slug.clone(),
            team_name: self.team_name.clone(),
            team_reputation: self.team_reputation,
            league_slug: self.league_slug.clone(),
            league_name: self.league_name.clone(),
            competition_kind: self
                .statistics
                .appearance_evidence()
                .first()
                .and_then(|a| a.context.competition)
                .map_or(PlayerStatCompetitionKind::League, Into::into),
            competition_slug: self
                .statistics
                .appearance_evidence()
                .first()
                .filter(|a| a.context.competition.is_some())
                .map_or_else(
                    || self.league_slug.clone(),
                    |a| a.context.competition_slug.clone(),
                ),
            is_loan: self.is_loan,
            transfer_fee: self.transfer_fee,
            coverage_days: None,
            spell_end: None,
            statistics: self.statistics.clone(),
        }
    }

    /// Fold another row for the same (season, club, loan) spell into this
    /// one: statistics add up, while the identity metadata is filled from
    /// the other row only when this one is missing it.
    fn absorb(&mut self, other: &PlayerStatisticsHistoryItem) {
        self.statistics.merge_from(&other.statistics);
        if self.transfer_fee.is_none() {
            self.transfer_fee = other.transfer_fee;
        }
        self.seq_id = self.seq_id.max(other.seq_id);
        if self.team_reputation == 0 && other.team_reputation > 0 {
            self.team_reputation = other.team_reputation;
        }
        if self.league_name.is_empty() && !other.league_name.is_empty() {
            self.league_name = other.league_name.clone();
            self.league_slug = other.league_slug.clone();
        }
    }

    /// Freeze one live season spell into the history archive. Subs are
    /// folded into `played` so the frozen row keeps the old contract that
    /// every appearance is one game, wherever the row is written.
    fn from_current(entry: CurrentSeasonEntry, season: Season) -> Self {
        let mut statistics = entry.statistics;
        statistics.played += statistics.played_subs;
        statistics.played_subs = 0;
        Self {
            season,
            team_name: entry.team_name,
            team_slug: entry.team_slug,
            team_reputation: entry.team_reputation,
            league_name: entry.league_name,
            league_slug: entry.league_slug,
            is_loan: entry.is_loan,
            transfer_fee: entry.transfer_fee,
            statistics,
            seq_id: entry.seq_id,
        }
    }
}

/// One current spell that is really a next-season move and must not be
/// frozen into the season being closed.
struct CarriedSpell {
    seq_id: u32,
    team_slug: String,
    is_loan: bool,
    transfer_fee: Option<f64>,
}

/// The carried spells of one season-end snapshot.
struct CarriedSeasonSpells {
    spells: Vec<CarriedSpell>,
}

impl CarriedSeasonSpells {
    /// Common gates (all carried moves): an arrival with a fee, still at
    /// the club, and zero official apps. Loan vs permanent split: a loan
    /// carries when it began in the last 30% of the season or later; a
    /// permanent move carries only a join after the matches ended.
    fn new(
        history: &PlayerStatisticsHistory,
        team: &TeamInfo,
        current_stats: &PlayerStatistics,
        season: &Season,
        is_loan: bool,
    ) -> Self {
        let (open, season_matches_end) = history.registrations.window(&team.league_slug, season);
        let season_span_days = (season_matches_end - open).num_days().max(1);
        let spells = history
            .current
            .iter()
            .filter(|e| {
                if e.departed_date.is_some() || e.transfer_fee.is_none() {
                    return false;
                }
                let mut games = e.statistics.total_games();
                if e.team_slug == team.slug && e.is_loan == is_loan {
                    games += current_stats.total_games();
                }
                if games > 0 || history.registrations.official_cups.contains(&e.seq_id) {
                    return false;
                }
                if !e.is_loan {
                    return e.joined_date > season_matches_end;
                }
                // Loan: joined in the last 30% of the season (or after it).
                let days_in_season = (season_matches_end - e.joined_date).num_days().max(0);
                days_in_season * 10 < season_span_days * 3
            })
            .map(|e| CarriedSpell {
                seq_id: e.seq_id,
                team_slug: e.team_slug.clone(),
                is_loan: e.is_loan,
                transfer_fee: e.transfer_fee,
            })
            .collect();
        CarriedSeasonSpells { spells }
    }

    /// Only the exact carried entry may be skipped: a (slug, loan) pair
    /// alone cannot tell a NEW carried spell from a COMPLETED earlier
    /// spell at the same club under the same flag.
    fn is_entry(&self, seq_id: u32) -> bool {
        self.spells.iter().any(|s| s.seq_id == seq_id)
    }

    /// Pair-level check, used only where no entry identity exists.
    fn is_pair(&self, slug: &str, loan: bool) -> bool {
        self.spells
            .iter()
            .any(|s| s.team_slug == slug && s.is_loan == loan)
    }

    /// Fee a carried spell brings into the next season.
    fn fee_for(&self, slug: &str, loan: bool) -> Option<f64> {
        self.spells
            .iter()
            .find(|s| s.team_slug == slug && s.is_loan == loan)
            .and_then(|s| s.transfer_fee)
    }

    /// Fee to stamp on the season-end re-seed for the continuing spell.
    /// A LOAN must keep the `Some(0.0)` sentinel that `on_loan` set at
    /// signing, otherwise its next 0-app season looks like a phantom
    /// seed and gets purged. A permanent re-seed keeps its carried fee.
    fn reseed_fee(&self, slug: &str, loan: bool) -> Option<f64> {
        self.fee_for(slug, loan)
            .or(if loan { Some(0.0) } else { None })
    }
}

/// Fixed facts shared by every seed freeze in one flush.
struct StaleSeedContext {
    is_first_season: bool,
    first_seq: Option<u32>,
    years_with_any_content: FxHashSet<u16>,
}

#[derive(Debug, Clone)]
pub struct CurrentSeasonEntry {
    pub team_name: String,
    pub team_slug: String,
    pub team_reputation: u16,
    pub league_name: String,
    pub league_slug: String,
    pub is_loan: bool,
    pub transfer_fee: Option<f64>,
    pub statistics: PlayerStatistics,
    pub joined_date: NaiveDate,
    /// Set when the player leaves (loan/transfer out). Used to calculate
    /// actual time at the club — without this, pre-loan stints look like
    /// full-season stays because joined_date is the season start.
    pub departed_date: Option<NaiveDate>,
    pub seq_id: u32,
}

impl Default for PlayerStatisticsHistory {
    fn default() -> Self {
        Self::new()
    }
}

impl PlayerStatisticsHistory {
    pub fn new() -> Self {
        PlayerStatisticsHistory {
            items: AppendLog::new(),
            current: Vec::new(),
            continental: AppendLog::new(),
            season_ledger: AppendLog::new(),
            current_secondary: Vec::new(),
            current_friendlies: Vec::new(),
            completed_loans: Vec::new(),
            loan_returns: Vec::new(),
            registrations: Registrations::default(),
            next_seq: 0,
        }
    }

    /// Build a history pre-populated with frozen items from external data
    /// (e.g. the database loader). Caller is responsible for assigning
    /// `seq_id` in chronological order; `next_seq` is seeded past the max
    /// so future runtime events continue from a unique value.
    ///
    /// The canonical ledger is also seeded so legacy database-loaded
    /// history surfaces under the same projection path as new runtime
    /// events — without it, a player loaded from the DB would briefly
    /// render through the fallback adapter until their first runtime
    /// event populated `season_ledger`.
    pub fn from_items(items: Vec<PlayerStatisticsHistoryItem>) -> Self {
        let next_seq = items.iter().map(|i| i.seq_id + 1).max().unwrap_or(0);
        let season_ledger: AppendLog<PlayerStatLedgerEntry> = items
            .iter()
            .map(PlayerStatisticsHistoryItem::ledger_entry)
            .collect();
        PlayerStatisticsHistory {
            items: AppendLog::from(items),
            current: Vec::new(),
            continental: AppendLog::new(),
            season_ledger,
            current_secondary: Vec::new(),
            current_friendlies: Vec::new(),
            completed_loans: Vec::new(),
            loan_returns: Vec::new(),
            registrations: Registrations::default(),
            next_seq,
        }
    }

    /// Append a league / cup / friendly stat slice to the canonical ledger,
    /// merging into an existing entry when `(season, team_slug, kind,
    /// competition_slug, is_loan)` already matches. The slug is part of
    /// the merge key so different cup tournaments (Champions League vs
    /// Europa League, FA Cup vs League Cup) stay as distinct entries
    /// instead of collapsing into one row per kind.
    ///
    /// The default slug for league rows is `team.league_slug`; cup /
    /// friendly callers should use [`Self::append_competition_to_ledger`]
    /// which pins per-tournament entries by their own slug.
    ///
    /// The seq_id is preserved from the first append; ties (e.g. a
    /// later transfer fee for a previously zero-fee row) merge in place.
    ///
    /// `coverage_days` is the entry's real time-at-club within the season
    /// window (see [`PlayerStatLedgerEntry::coverage_days`]); pass `None`
    /// when the span is unknown. Merges sum coverage across spells.
    pub fn append_to_ledger(
        &mut self,
        season_start_year: u16,
        team: &TeamInfo,
        competition_kind: PlayerStatCompetitionKind,
        is_loan: bool,
        transfer_fee: Option<f64>,
        coverage_days: Option<u16>,
        spell_end: Option<NaiveDate>,
        statistics: PlayerStatistics,
    ) {
        let slug = team.league_slug.clone();
        self.push_or_merge_ledger(
            season_start_year,
            team,
            competition_kind,
            slug,
            is_loan,
            transfer_fee,
            coverage_days,
            spell_end,
            statistics,
        );
    }

    /// Append a non-League (DomesticCup / ContinentalCup / Friendly)
    /// stat slice with its own competition slug. One ledger row per
    /// tournament — Champions League and Europa League (or FA Cup and
    /// League Cup) stay distinct instead of folding into one aggregate.
    /// Zero-game inputs are ignored.
    ///
    /// Preserve the fielding spell's loan flag. Older counters without a
    /// team sheet inherit the active registration when available.
    pub fn append_competition_to_ledger(
        &mut self,
        season_start_year: u16,
        team: &TeamInfo,
        competition_kind: PlayerStatCompetitionKind,
        competition_slug: String,
        statistics: PlayerStatistics,
    ) {
        if statistics.total_games() == 0 {
            return;
        }
        let active = self
            .current
            .iter()
            .rev()
            .find(|e| e.team_slug == team.slug && e.departed_date.is_none());
        let is_loan = statistics
            .appearance_evidence()
            .first()
            .map_or_else(|| active.is_some_and(|e| e.is_loan), |a| a.is_loan);
        if competition_kind.counts_toward_career_history()
            && let Some(spell) = active
            && !self.registrations.official_cups.contains(&spell.seq_id)
        {
            self.registrations.official_cups.push(spell.seq_id);
        }
        self.push_or_merge_ledger(
            season_start_year,
            team,
            competition_kind,
            competition_slug,
            is_loan,
            None,
            None,
            None,
            statistics,
        );
    }

    fn push_or_merge_ledger(
        &mut self,
        season_start_year: u16,
        team: &TeamInfo,
        competition_kind: PlayerStatCompetitionKind,
        competition_slug: String,
        is_loan: bool,
        transfer_fee: Option<f64>,
        coverage_days: Option<u16>,
        spell_end: Option<NaiveDate>,
        statistics: PlayerStatistics,
    ) -> u32 {
        if let Some(existing) = self.season_ledger.find_mut(|e| {
            e.season_start_year == season_start_year
                && e.team_slug == team.slug
                && e.competition_kind == competition_kind
                && e.league_slug == team.league_slug
                && e.competition_slug == competition_slug
                && e.is_loan == is_loan
        }) {
            existing.statistics.merge_from(&statistics);
            if existing.transfer_fee.is_none() {
                existing.transfer_fee = transfer_fee;
            }
            // Two spells of the same (season, team, loan-flag) key sum
            // their time at the club — a return + re-loan to the same
            // side reads as one longer stay, exactly what the collapse
            // rule should measure.
            existing.coverage_days = match (existing.coverage_days, coverage_days) {
                (Some(a), Some(b)) => Some(a.saturating_add(b)),
                (a, b) => a.or(b),
            };
            // ...but they do NOT sum their end days: the row ends when the
            // LATER leg ended, which is the moment the within-season order
            // reads it by.
            existing.spell_end = match (existing.spell_end, spell_end) {
                (Some(a), Some(b)) => Some(a.max(b)),
                (a, b) => a.or(b),
            };
            if existing.team_reputation == 0 && team.reputation > 0 {
                existing.team_reputation = team.reputation;
            }
            if existing.team_name.is_empty() && !team.name.is_empty() {
                existing.team_name = team.name.clone();
            }
            if existing.league_name.is_empty() && !team.league_name.is_empty() {
                existing.league_name = team.league_name.clone();
                existing.league_slug = team.league_slug.clone();
            }
            return existing.seq_id;
        }
        let seq = self.next_seq();
        self.season_ledger.push(PlayerStatLedgerEntry {
            seq_id: seq,
            season_start_year,
            team_slug: team.slug.clone(),
            team_name: team.name.clone(),
            team_reputation: team.reputation,
            league_slug: team.league_slug.clone(),
            league_name: team.league_name.clone(),
            competition_kind,
            competition_slug,
            is_loan,
            transfer_fee,
            coverage_days,
            spell_end,
            statistics,
        });
        seq
    }

    /// Real time-at-club for one spell within one season, in days —
    /// join→departure clamped to the season's own window. This is the
    /// value the projection compares against the "<40% of the season"
    /// collapse threshold, so every ledger writer (and the projection's
    /// live-entry adapter) must compute it the same way.
    pub(super) fn spell_coverage_days(
        season: &Season,
        joined: NaiveDate,
        departed: Option<NaiveDate>,
    ) -> u16 {
        let window_start = season.start_date();
        let window_end = season.end_date();
        let span_start = joined.max(window_start);
        let span_end = departed.unwrap_or(window_end).min(window_end);
        (span_end - span_start).num_days().max(0) as u16
    }

    /// The last day of one spell inside one season — the departure date
    /// clamped to the season window, or the season's own last day when
    /// the player was still at the club when it closed. Companion to
    /// [`Self::spell_coverage_days`]: coverage answers "how long", this
    /// answers "until when", which is what orders same-season rows on the
    /// History page. Every ledger writer must compute it the same way.
    pub(super) fn spell_last_day(
        season: &Season,
        joined: NaiveDate,
        departed: Option<NaiveDate>,
    ) -> NaiveDate {
        let window_start = season.start_date();
        let window_end = season.end_date();
        departed
            .unwrap_or(window_end)
            .min(window_end)
            .max(window_start.min(joined))
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty() && self.current.is_empty()
    }

    /// One past the last COMPLETED (frozen) League season — the earliest
    /// season a spell still sitting in `current` may belong to. League
    /// rows only reach the ledger / `items` through a season-end drain or
    /// a stale-entry flush, so the latest such year is a definitively
    /// finished season. Returns 0 (no clamp) with no frozen League
    /// history.
    ///
    /// Shared by the projection's row labeling and the inter-spell drain
    /// season anchor (`Player::spell_season_anchor`): both must resolve a
    /// spell to the same campaign, otherwise a calendar-year-league spell
    /// (Argentina, Brazil, MLS — joined Jan–Jul, where
    /// `Season::from_date`'s hardcoded Aug boundary points one season
    /// back) splits its League and cup slices across two History rows.
    pub fn frozen_league_season_floor(&self) -> u16 {
        self.season_ledger
            .iter()
            .filter(|e| e.competition_kind == PlayerStatCompetitionKind::League)
            .map(|e| e.season_start_year)
            .chain(self.items.iter().map(|i| i.season.start_year))
            .max()
            .map(|y| y.saturating_add(1))
            .unwrap_or(0)
    }

    /// Mutable handle on the per-team league bucket for a team the player
    /// is turning out for that is NOT his active-spell (home) team — a
    /// borrowed appearance across two of the club's teams. Creates the
    /// per-`(season, team)` slice on first appearance, carrying the team
    /// identity resolved at match time (the one thing only the match
    /// knows) so the season-end snapshot can freeze a proper ledger row.
    /// The home team's league games never reach here; they stay in
    /// `Player::statistics`.
    pub fn secondary_team_statistics_mut(
        &mut self,
        season_start_year: u16,
        team_slug: &str,
        team_name: &str,
        team_reputation: u16,
        league_slug: &str,
        league_name: &str,
    ) -> &mut PlayerStatistics {
        if let Some(idx) = self
            .current_secondary
            .iter()
            .position(|s| s.team_slug == team_slug && s.season_start_year == season_start_year)
        {
            return &mut self.current_secondary[idx].statistics;
        }
        self.current_secondary.push(SecondaryTeamStatistics {
            season_start_year,
            team_slug: team_slug.to_string(),
            team_name: team_name.to_string(),
            team_reputation,
            league_slug: league_slug.to_string(),
            league_name: league_name.to_string(),
            statistics: PlayerStatistics::default(),
        });
        &mut self
            .current_secondary
            .last_mut()
            .expect("entry just pushed")
            .statistics
    }

    /// Remove and return the live secondary slice for `team_slug`, if any.
    /// Used when an intra-club move promotes the player to that team: his
    /// prior borrowed appearances there are no longer "secondary" and fold
    /// into the home record, so they don't render as a duplicate row.
    pub fn take_secondary_for(&mut self, team_slug: &str) -> Option<PlayerStatistics> {
        let pos = self
            .current_secondary
            .iter()
            .position(|s| s.team_slug == team_slug)?;
        Some(self.current_secondary.remove(pos).statistics)
    }

    /// Freeze every live secondary-team slice into the canonical
    /// `season_ledger` (one League row per team, under its own season) and
    /// clear the live store. Called at the real season-end so a player who
    /// turned out for two of the club's teams keeps a separate
    /// completed-season row for each.
    pub fn freeze_secondary_into_ledger(&mut self) {
        let slices = take(&mut self.current_secondary);
        for slice in slices {
            if slice.statistics.total_games() == 0 {
                continue;
            }
            let team = TeamInfo {
                name: slice.team_name,
                slug: slice.team_slug,
                reputation: slice.team_reputation,
                league_name: slice.league_name,
                league_slug: slice.league_slug,
            };
            self.append_to_ledger(
                slice.season_start_year,
                &team,
                PlayerStatCompetitionKind::League,
                slice.statistics.appearance_evidence().first().map_or_else(
                    || {
                        self.current
                            .iter()
                            .any(|e| e.is_loan && e.departed_date.is_none())
                    },
                    |a| a.is_loan,
                ),
                None,
                None,
                None,
                slice.statistics,
            );
        }
    }

    /// True when no current-season entry has been seeded yet, regardless of
    /// whether prior-season `items` are populated. Used by the simulator's
    /// initial-team seeding pass — players hydrated with historical `items`
    /// still need their current club seeded into `current`.
    pub fn needs_current_season_seed(&self) -> bool {
        self.current.is_empty()
    }

    fn next_seq(&mut self) -> u32 {
        let s = self.next_seq;
        self.next_seq += 1;
        s
    }

    /// Mark the most recent entry for a team as departed on the given date.
    ///
    /// The exact `(team_slug, is_loan)` match is tried first (unchanged
    /// behaviour). Callers derive `is_loan` from the live `is_on_loan()`,
    /// which can disagree with the stored spell's flag at an edge — a player
    /// transferred while `contract_loan` still lingers, or a loan→permanent
    /// conversion. When the exact match misses, fall back to departing the
    /// player's ACTIVE spell at this club under whatever flag it was opened:
    /// a departure must always close the spell it left, otherwise a phantom
    /// active entry survives and the projection / match-routing (which both
    /// key off the first active spell — see [`Self::active_current_count`])
    /// silently misattribute later stats.
    fn mark_departed(&mut self, team_slug: &str, is_loan: bool, date: NaiveDate) {
        if let Some(entry) = self
            .current
            .iter_mut()
            .rev()
            .find(|e| e.team_slug == team_slug && e.is_loan == is_loan)
        {
            entry.departed_date = Some(date);
            return;
        }
        if let Some(entry) = self
            .current
            .iter_mut()
            .rev()
            .find(|e| e.team_slug == team_slug && e.departed_date.is_none())
        {
            entry.departed_date = Some(date);
        }
    }

    /// Number of still-active (`departed_date.is_none()`) current-season
    /// spells. Match-stat routing (`home_slug` in `on_match_played`) and the
    /// projection's live-counter adoption both assume this is at most 1 — a
    /// second active spell routes league games into a secondary bucket or the
    /// wrong row. Exposed so the match path can `debug_assert!` the invariant.
    pub fn active_current_count(&self) -> usize {
        self.current
            .iter()
            .filter(|e| e.departed_date.is_none())
            .count()
    }

    /// Add or update a current-season entry for (team_slug, is_loan).
    /// If an entry already exists: replace stats (if new has games, or old has none), keep fee.
    /// If no entry exists: push new row.
    fn upsert_current(
        &mut self,
        team: &TeamInfo,
        stats: PlayerStatistics,
        is_loan: bool,
        fee: Option<f64>,
        date: NaiveDate,
    ) {
        if let Some(entry) = self
            .current
            .iter_mut()
            .rev()
            .find(|e| e.team_slug == team.slug && e.is_loan == is_loan)
        {
            // Update stats/fee on existing entry. Never change seq_id.
            if stats.total_games() > 0 {
                if entry.statistics.total_games() == 0 {
                    entry.statistics = stats;
                } else {
                    entry.statistics.merge_from(&stats);
                }
            }
            if fee.is_some() && entry.transfer_fee.is_none() {
                entry.transfer_fee = fee;
            }
        } else {
            self.push_new_entry(team, stats, is_loan, fee, date);
        }
    }

    /// Always create a new entry — never merge with an existing one.
    /// Used for destination clubs on transfers/loans so each stint is a
    /// separate record and the initial entry is never overridden.
    ///
    /// Empty league fields on `team` are backfilled from any prior entry
    /// at the same `team_slug` so intra-club move callers (which build
    /// `TeamInfo` via `Team::history_info()` with empty league fields)
    /// don't fork a (season, team) pair into two rows on the History
    /// page — the `RowKey` projection groups by `(season, team_slug,
    /// league_slug)`, so a blank slug here lands in a different bucket
    /// than the seeded entry that already has the league resolved.
    pub(super) fn push_new_entry(
        &mut self,
        team: &TeamInfo,
        stats: PlayerStatistics,
        is_loan: bool,
        fee: Option<f64>,
        date: NaiveDate,
    ) -> u32 {
        let (league_name, league_slug) =
            self.resolve_league_for(&team.slug, &team.league_name, &team.league_slug);
        let seq = self.next_seq();
        self.current.push(CurrentSeasonEntry {
            team_name: team.name.clone(),
            team_slug: team.slug.clone(),
            team_reputation: team.reputation,
            league_name,
            league_slug,
            is_loan,
            transfer_fee: fee,
            statistics: stats,
            joined_date: date,
            departed_date: None,
            seq_id: seq,
        });
        seq
    }

    /// Resolve the league name/slug for a new entry, preferring the
    /// caller-provided value and falling back to any prior current /
    /// frozen entry at the same `team_slug`. Lets storage absorb the
    /// "intra-club move with empty league info" pattern without forking
    /// the projection's row grouping.
    fn resolve_league_for(
        &self,
        team_slug: &str,
        league_name: &str,
        league_slug: &str,
    ) -> (String, String) {
        if !league_slug.is_empty() {
            return (league_name.to_string(), league_slug.to_string());
        }
        if let Some(prior) = self
            .current
            .iter()
            .rev()
            .find(|e| e.team_slug == team_slug && !e.league_slug.is_empty())
        {
            return (prior.league_name.clone(), prior.league_slug.clone());
        }
        if let Some(prior) = self
            .items
            .iter()
            .rev()
            .find(|i| i.team_slug == team_slug && !i.league_slug.is_empty())
        {
            return (prior.league_name.clone(), prior.league_slug.clone());
        }
        // Final fallback: the canonical ledger. A modern save populates
        // `season_ledger` while `items` may be empty, so without this a fresh
        // spell opened with an empty league (e.g. an intra-club move, or the
        // loan-return fresh-push) could land in a different `RowKey` than the
        // player's frozen rows for the same club and split the history row.
        if let Some(prior) = self
            .season_ledger
            .iter()
            .rev()
            .find(|e| e.team_slug == team_slug && !e.league_slug.is_empty())
        {
            return (prior.league_name.clone(), prior.league_slug.clone());
        }
        (league_name.to_string(), league_slug.to_string())
    }

    /// Freeze entries from previous seasons into `items` before a manual action.
    /// When a user does a manual loan/transfer before the country's season-end
    /// snapshot has run, `current` may still hold entries from the prior season.
    /// Without flushing, `upsert_current` would reuse those old entries, merging
    /// stats from different seasons into one entry and losing history.
    fn flush_stale_entries(&mut self, current_date: NaiveDate) {
        let current_season = Season::from_date(current_date);
        let candidates = self.take_stale_candidates(&current_season);
        let stale = self.decide_stale_candidates(candidates, &current_season);
        self.freeze_stale_entries(stale);
    }

    /// Every current entry whose join date sits before the season being
    /// entered, in join order.
    fn take_stale_candidates(&mut self, current_season: &Season) -> Vec<CurrentSeasonEntry> {
        let mut candidates: Vec<CurrentSeasonEntry> = Vec::new();
        self.current.retain(|e| {
            if self.registrations.year_of(e) < current_season.start_year
                && self.registrations.calendar(&e.league_slug).is_none()
            {
                candidates.push(e.clone());
                false
            } else {
                true
            }
        });
        candidates.sort_by_key(|e| (e.joined_date, e.seq_id));
        candidates
    }

    /// Decide freeze-vs-restore in join order. A frozen row at year Y
    /// lifts the running floor to Y+1 for the entries that follow.
    ///
    /// `Season::from_date` hardcodes an Aug boundary, so a calendar-year
    /// league's spell joined Jan–Jul maps to the PRIOR season even though
    /// its campaign is the current one. A raw-year comparison then flags
    /// such a spell as stale and the freeze below stamps it a season early.
    /// Two corrections keep a mid-season loan return under its true
    /// campaign — the reported Sokolić case, where a River Plate return
    /// between an Inter loan and a Palermo loan was frozen 2028/29 (BELOW
    /// the Inter loan it followed) instead of 2029/30 (where it collapses
    /// as a 0-app parent registration during the Palermo loan-out):
    ///
    ///   1. Freeze candidates in JOIN ORDER with a running floor, so the
    ///      just-ended loan spell freezes first and lifts the floor for the
    ///      later-joined return.
    ///   2. Clamp each candidate's season up to one past the last frozen
    ///      League season (the same correction `spell_season_anchor` and
    ///      the projection apply). A candidate that clamps up to the
    ///      current campaign is NOT stale after all — restore it to
    ///      `current` so the projection labels and collapses it, rather
    ///      than freezing a phantom row into the season in progress.
    fn decide_stale_candidates(
        &mut self,
        candidates: Vec<CurrentSeasonEntry>,
        current_season: &Season,
    ) -> Vec<(CurrentSeasonEntry, u16)> {
        let mut running_floor = self.frozen_league_season_floor();
        let mut stale: Vec<(CurrentSeasonEntry, u16)> = Vec::new();
        for e in candidates {
            let year = Season::from_date(e.joined_date)
                .start_year
                .max(running_floor);
            if year < current_season.start_year {
                running_floor = running_floor.max(year.saturating_add(1));
                stale.push((e, year));
            } else {
                // Current-campaign after the clamp — keep it live so the
                // projection, not this freeze, decides its season and whether
                // it collapses.
                self.current.push(e);
            }
        }
        stale
    }

    fn freeze_stale_entries(&mut self, stale: Vec<(CurrentSeasonEntry, u16)>) {
        let is_first_season = self.items.is_empty();
        let first_seq = stale.iter().map(|(e, _)| e.seq_id).min();

        // Years where another stale entry has real content (loan or
        // otherwise). Used for the sole-record carve-out so a U18..U23
        // player's only 0-game alias row for a season isn't dropped as
        // a trivial stint.
        let years_with_any_content: FxHashSet<u16> = stale
            .iter()
            .filter(|(e, _)| e.statistics.total_games() > 0 || e.transfer_fee.is_some())
            .map(|(_, year)| *year)
            .collect();

        for (entry, entry_year) in stale {
            self.freeze_stale_entry(
                entry,
                entry_year,
                is_first_season,
                first_seq,
                &years_with_any_content,
            );
        }
    }

    fn freeze_stale_entry(
        &mut self,
        entry: CurrentSeasonEntry,
        entry_year: u16,
        is_first_season: bool,
        first_seq: Option<u32>,
        years_with_any_content: &FxHashSet<u16>,
    ) {
        let entry_season = Season::new(entry_year);
        let season_end = entry_season.end_date();

        self.file_spell(&entry, &entry_season, entry.statistics.clone());
        let games = entry.statistics.total_games();
        let has_fee = entry.transfer_fee.is_some();
        let is_initial_record = is_first_season && first_seq == Some(entry.seq_id);
        let stale_loan_seed = entry.is_loan && games == 0 && !has_fee;

        let end_date = entry.departed_date.unwrap_or(season_end);
        let days_at_club = (end_date - entry.joined_date).num_days().max(0);
        let season_days = (season_end - entry_season.start_date()).num_days().max(1);
        let time_pct = (days_at_club as f64 / season_days as f64) * 100.0;
        let trivial_stint = games == 0 && !has_fee && time_pct < 45.0;

        let has_any_content_for_season = years_with_any_content.contains(&entry_year)
            || self.items.iter().any(|i| {
                i.season.start_year == entry_year
                    && (i.statistics.total_games() > 0 || i.transfer_fee.is_some())
            });
        let sole_season_record =
            !entry.is_loan && games == 0 && !has_fee && !has_any_content_for_season;

        if is_initial_record || sole_season_record || (!stale_loan_seed && !trivial_stint) {
            self.items.push(PlayerStatisticsHistoryItem::from_current(
                entry,
                entry_season,
            ));
        }
    }

    // ── Mid-season events ─────────────────────────────────
    //
    // The current club always exists in `current` (created at season end or first event).
    // Mid-season events just save stats on existing entry + add destination.

    pub fn record_transfer(
        &mut self,
        old_stats: PlayerStatistics,
        from: &TeamInfo,
        to: &TeamInfo,
        fee: f64,
        date: NaiveDate,
    ) {
        self.upsert_current(from, old_stats, false, None, date);
        self.mark_departed(&from.slug, false, date);
        self.push_new_entry(to, PlayerStatistics::default(), false, Some(fee), date);
    }

    /// Player reassigned across teams of the same club (Main ↔ B / Second /
    /// Reserve / youth). Mirrors `record_transfer` but carries no fee, so
    /// the destination row doesn't render as "Free" — this isn't a market
    /// move.
    ///
    /// `from_senior` / `to_senior` gate per-side writes so non-senior
    /// squads (Reserve, U18..U23) never appear in career history. A
    /// promotion U21 → Main writes only the Main row; a demotion
    /// Main → U21 closes the Main spell; a youth-to-youth move writes
    /// nothing.
    ///
    /// When the destination is a senior team the player has already had a
    /// spell at this season (e.g. Main → U21 → Main bouncing), we open a
    /// FRESH active spell rather than reactivating the earlier departed
    /// entry. Reactivation used to fold the earlier spell's stored stats
    /// back onto the now-active entry, which forced the projection to
    /// merge a snapshot with the live counter (double-count risk).
    /// Keeping each spell as its own entry lets the projection use the
    /// live counter as the authoritative tally for the active spell and
    /// group the departed spells back in by (season, team, league,
    /// is_loan) — so the season still shows a single, correctly-summed
    /// row without any snapshot/live merge.
    ///
    /// Pass-through suppression: if the player never actually played for a
    /// senior `from` team (0 games) before moving on to another senior
    /// team, that row is just a registration stop — typically a fresh
    /// signing parked on the Main team for a few days before being sent to
    /// the "2"/B side. We drop it entirely instead of leaving a phantom
    /// 0-game row, and carry any join fee forward onto the destination so
    /// the signing record (and the "Free"/fee label) isn't lost. This is
    /// safe to do here because the move is known to be intra-club; the
    /// equivalent merge-layer trick can't tell an inter-club transfer apart
    /// from an intra-club move and would wrongly delete real transfer rows.
    pub fn record_intra_club_move(
        &mut self,
        old_stats: PlayerStatistics,
        from: &TeamInfo,
        to: &TeamInfo,
        from_senior: bool,
        to_senior: bool,
        is_loan: bool,
        date: NaiveDate,
    ) {
        let mut carried_fee: Option<f64> = None;
        if from_senior {
            self.upsert_current(from, old_stats, is_loan, None, date);

            // A senior `from` spell with no games that the player is
            // leaving for another senior team is a pass-through stop —
            // remove it and carry its join fee to the destination. Only
            // when `to` is senior (so the fee has somewhere to land);
            // otherwise keep the historical "departed" row as before.
            let from_pos = self
                .current
                .iter()
                .rposition(|e| e.team_slug == from.slug && e.is_loan == is_loan);
            match from_pos {
                Some(pos) if to_senior && self.current[pos].statistics.total_games() == 0 => {
                    carried_fee = self.current[pos].transfer_fee;
                    self.current.remove(pos);
                }
                _ => self.mark_departed(&from.slug, is_loan, date),
            }
        }
        if to_senior {
            // Open a fresh active spell for the destination instead of
            // reactivating an earlier departed spell at the same club.
            // Each spell stays its own entry so the projection never has
            // to merge a stored snapshot with the live counter; the
            // (season, team, league, is_loan) grouping collapses them
            // back into one row at render and at season-end drain. Only
            // skip the push when an active entry for this team — matching
            // the player's current loan status — already exists
            // (defensive — the normal flow has none).
            let has_active = self.current.iter().any(|e| {
                e.team_slug == to.slug && e.is_loan == is_loan && e.departed_date.is_none()
            });
            if !has_active {
                self.push_new_entry(to, PlayerStatistics::default(), is_loan, carried_fee, date);
            }
        }
    }

    pub fn record_loan(
        &mut self,
        old_stats: PlayerStatistics,
        from: &TeamInfo,
        to: &TeamInfo,
        loan_fee: f64,
        date: NaiveDate,
    ) {
        self.flush_stale_entries(date);
        self.upsert_current(from, old_stats, false, None, date);
        self.mark_departed(&from.slug, false, date);
        let seq = self.push_new_entry(to, PlayerStatistics::default(), true, Some(loan_fee), date);
        self.note_loan(from, from, to, seq, date);
    }

    /// Record a loan buyout: the borrower exercised its option/obligation
    /// and the player stays where he is. The ACTIVE loan spell closes
    /// with its season stats intact (they belong to the borrower as a
    /// loan stint), and a fresh permanent spell opens at the same club
    /// carrying the buyout fee. The parent spell departed at loan start
    /// and stays departed — ownership changes hands without a move.
    /// Future-season loan re-seeds are purged like a loan return: the
    /// loan they seeded for no longer exists.
    pub fn record_loan_buyout(
        &mut self,
        loan_stats: PlayerStatistics,
        borrowing: &TeamInfo,
        fee: f64,
        date: NaiveDate,
    ) {
        self.record_purchase(loan_stats, borrowing, borrowing, fee, date);
    }

    pub(crate) fn record_purchase(
        &mut self,
        loan_stats: PlayerStatistics,
        borrowing: &TeamInfo,
        buyer: &TeamInfo,
        fee: f64,
        date: NaiveDate,
    ) {
        self.upsert_current(borrowing, loan_stats, true, None, date);
        self.mark_departed(&borrowing.slug, true, date);
        let buyout_season = self.registrations.year(&borrowing.league_slug, date);
        self.current.retain(|e| {
            !(e.is_loan
                && e.statistics.total_games() == 0
                && self.registrations.year_of(e) > buyout_season)
        });
        let seq = self.push_new_entry(buyer, PlayerStatistics::default(), false, Some(fee), date);
        let loan = self.registrations.finish_loan(date);
        if buyer.slug == borrowing.slug || loan.is_some_and(|l| buyer.slug == l.borrower.slug) {
            self.registrations.purchases.push(seq);
        }
    }

    pub fn record_loan_return(
        &mut self,
        remaining_stats: PlayerStatistics,
        borrowing: &TeamInfo,
        parent: &TeamInfo,
        date: NaiveDate,
        cause: LoanReturnCause,
    ) {
        if self
            .registrations
            .loans
            .last()
            .is_some_and(|l| l.end == Some(date) && l.restored.is_some_and(|r| r.cause == cause))
        {
            return;
        }
        self.upsert_current(borrowing, remaining_stats, true, None, date);

        // Mark loan entry as departed — the player has returned.
        // This prevents view_items from applying live_stats (parent club stats)
        // to the loan entry, which would show wrong stats for the loan row.
        self.mark_departed(&borrowing.slug, true, date);

        // Clean up phantom loan seeds. A season-end re-seed for a loan that
        // then ENDED leaves a 0-game entry stamped for a season LATER than
        // the one being returned from — a future phantom that must go, or it
        // renders as a stint the player never had. A CONTINUING multi-season
        // loan, by contrast, is returned from the very season it was re-seeded
        // for (the return date falls inside that season), so it is a real
        // spell and must stay. Discriminating by season — not by fee — is
        // what lets a continuing loan keep the `Some(0.0)` sentinel it needs
        // to survive the freeze (see `reseed_fee`) while a genuine phantom is
        // still removed. Without this, year 2+ of a multi-season loan whose
        // contract expired just before the season-end snapshot was purged and
        // fell back to a parent-club row (the reported Bari case).
        let return_season = self.registrations.year(&borrowing.league_slug, date);
        self.current.retain(|e| {
            !(e.is_loan
                && e.statistics.total_games() == 0
                && self.registrations.year_of(e) > return_season)
        });

        // Restore the player's parent-club spell now that he is back, and
        // record the return against it.
        let parent_seq = self.restore_parent_spell_on_return(parent, date);
        self.record_return_event(parent_seq, date, cause);
        if let Some(spell) = self.completed_loans.last_mut()
            && spell.ended == date
            && spell.returned.is_some_and(|reason| reason.cause() == cause)
        {
            spell.parent_seq = Some(parent_seq);
        }
        if let Some(loan) = self.registrations.finish_loan(date) {
            loan.restored = Some(LoanReturn {
                parent_seq,
                date,
                cause,
            });
        }
    }

    /// One return event per restored parent spell: a later return to the
    /// same still-active spell updates the event's date and cause rather
    /// than adding a second one.
    fn record_return_event(&mut self, parent_seq: u32, date: NaiveDate, cause: LoanReturnCause) {
        if let Some(event) = self
            .loan_returns
            .iter_mut()
            .find(|event| event.parent_seq == parent_seq)
        {
            event.date = date;
            event.cause = cause;
        } else {
            self.loan_returns.push(LoanReturn {
                parent_seq,
                date,
                cause,
            });
        }
    }

    /// Reuse an empty slot only for the returning squad. A played or cup-only
    /// stint must remain closed so the new live counter cannot overwrite it.
    fn restore_parent_spell_on_return(&mut self, parent: &TeamInfo, date: NaiveDate) -> u32 {
        if let Some(entry) = self
            .current
            .iter()
            .rev()
            .find(|e| !e.is_loan && e.team_slug == parent.slug && e.departed_date.is_none())
        {
            return entry.seq_id;
        }
        let source = self.registrations.loans.last();
        let same_squad = |e: &CurrentSeasonEntry| {
            !e.is_loan
                && e.team_slug == parent.slug
                && e.departed_date.is_some()
                && source.is_none_or(|loan| loan.source_seq == e.seq_id)
                && (parent.league_slug.is_empty() || parent.league_slug == e.league_slug)
        };
        if let Some(entry) = self.current.iter_mut().rev().find(|e| same_squad(e))
            && entry.statistics.total_games() == 0
            && !self.season_ledger.iter().any(|e| {
                e.team_slug == parent.slug
                    && !e.is_loan
                    && e.competition_kind.counts_toward_career_history()
                    && e.season_start_year == self.registrations.year_of(entry)
                    && e.statistics.total_games() > 0
            })
        {
            entry.departed_date = None;
            if entry.transfer_fee.is_none() {
                entry.joined_date = date;
            }
            return entry.seq_id;
        }
        self.push_new_entry(parent, PlayerStatistics::default(), false, None, date)
    }

    pub fn record_cancel_loan(
        &mut self,
        old_stats: PlayerStatistics,
        borrowing: &TeamInfo,
        parent: &TeamInfo,
        _is_loan: bool,
        date: NaiveDate,
    ) {
        self.record_loan_return(
            old_stats,
            borrowing,
            parent,
            date,
            LoanReturnCause::Cancellation,
        );
    }

    /// Record a release to the free-agent pool. Snapshots in-flight stats
    /// onto the source club's current-season entry and marks it as
    /// departed. Unlike `record_transfer`, no destination is written —
    /// the player will sit unaffiliated until a club picks them up. The
    /// "Free Agent" string belongs on the country-level market log only,
    /// not in a player's career history, so we never push a synthetic row
    /// for it here.
    pub fn record_release(
        &mut self,
        last_stats: PlayerStatistics,
        from: &TeamInfo,
        date: NaiveDate,
    ) {
        self.registrations.releases.push(date);
        self.upsert_current(from, last_stats, false, None, date);
        self.mark_departed(&from.slug, false, date);
    }

    /// Record retirement straight out of a squad: the in-flight stats land
    /// on the spell he was playing and it closes. Unlike `record_release`
    /// the loan flag is honoured — a loanee retires from the loan spell,
    /// not from a parent-side row that would leave the loan one open.
    pub fn record_retirement(
        &mut self,
        last_stats: PlayerStatistics,
        from: &TeamInfo,
        is_loan: bool,
        date: NaiveDate,
    ) {
        if is_loan {
            self.registrations.finish_loan(date);
        }
        self.upsert_current(from, last_stats, is_loan, None, date);
        self.mark_departed(&from.slug, is_loan, date);
    }

    /// An academy graduate's first spell: a free arrival at the club, like
    /// every other move into it, so a graduation after the season's
    /// matches carries into the season he joined for instead of freezing a
    /// row for one he never played.
    pub fn record_academy_graduation(&mut self, to: &TeamInfo, date: NaiveDate) {
        self.push_new_entry(to, PlayerStatistics::default(), false, Some(0.0), date);
    }

    /// Record a free-agent signing. Unlike `record_transfer`,
    /// there is no source club — only the destination — so we just freeze
    /// any prior-season entries and push one fresh row for the new club.
    /// `last_stats` is the player's pre-signing live `PlayerStatistics`,
    /// snapshotted onto the most recent unfinalised entry (e.g. a former
    /// club spell that hasn't been frozen yet) so its games aren't lost.
    pub fn record_free_agent_signing(
        &mut self,
        last_stats: PlayerStatistics,
        to: &TeamInfo,
        date: NaiveDate,
    ) {
        self.flush_stale_entries(date);
        if last_stats.total_games() > 0
            && let Some(entry) = self
                .current
                .iter_mut()
                .rev()
                .find(|e| e.statistics.total_games() == 0)
        {
            entry.statistics = last_stats;
        }
        self.push_new_entry(to, PlayerStatistics::default(), false, Some(0.0), date);
    }

    pub fn record_departure_loan(
        &mut self,
        old_stats: PlayerStatistics,
        from: &TeamInfo,
        parent: &TeamInfo,
        to: &TeamInfo,
        _is_loan: bool,
        date: NaiveDate,
    ) {
        self.record_loan(old_stats, from, to, 0.0, date);
        if let Some(loan) = self.registrations.loans.last_mut() {
            loan.owner.clone_from(&parent.slug);
        }
    }

    /// Drain any `current` entry whose `joined_date` season is earlier
    /// than the season we're about to close, pushing each under its
    /// OWN season label rather than letting it leak into the current
    /// season's drain. This recovers from missed snapshots — without
    /// it, a re-seed left over from a year whose snapshot never fired
    /// would silently collapse into the next season-end row.
    ///
    /// After flushing the entries, fill any gap years between the most
    /// recently flushed season and `target_season_start - 1` with an
    /// empty placeholder row for `fallback_team`. Aliased youth squads
    /// (U18..U23, Reserve) always carry the parent-club Main identity,
    /// so the gap-fill correctly continues the "career home" thread
    /// for a player who quietly spent multiple missed seasons in a
    /// non-owning team.
    fn flush_prior_season_seeds(
        &mut self,
        target_season_start: u16,
        fallback_team: &TeamInfo,
        fallback_is_loan: bool,
    ) {
        let stale = self.take_stale_seed_entries(target_season_start);
        if stale.is_empty() {
            return;
        }

        let is_first_season = self.items.is_empty();
        let first_seq = stale.iter().map(|e| e.seq_id).min();

        // Precompute the set of season-years that have at least one
        // stale entry with real content (games or a transfer fee, loan
        // or otherwise). Combined with `self.items` checks below, this
        // drives the "sole season record" carve-out so a quiet U18..U23
        // season's single 0-game alias row isn't lost to the trivial-
        // stint filter when its seed date sits late in the season.
        let years_with_any_content: FxHashSet<u16> = stale
            .iter()
            .filter(|e| e.statistics.total_games() > 0 || e.transfer_fee.is_some())
            .map(|e| Season::from_date(e.joined_date).start_year)
            .collect();

        let context = StaleSeedContext {
            is_first_season,
            first_seq,
            years_with_any_content,
        };

        // Track the latest season the player demonstrably stayed at a
        // non-loan club; used to fill gap years for an unbroken career
        // thread (U18/U21 alias case). Initialised from frozen items
        // so a missed-snapshot recovery picks up where the last
        // recorded season left off.
        let mut last_thread_year = self.last_thread_year(fallback_team);

        for entry in stale {
            let entry_year = self.registrations.year_of(&entry);
            if self.flush_stale_seed_entry(entry, &context) {
                last_thread_year = Some(
                    last_thread_year
                        .map(|y| y.max(entry_year))
                        .unwrap_or(entry_year),
                );
            }
        }

        self.fill_thread_gaps(
            last_thread_year,
            target_season_start,
            fallback_team,
            fallback_is_loan,
        );
    }

    /// Only stale re-seed leftovers — no games, not yet departed, with
    /// REAL time coverage inside their own (prior) season window. The
    /// coverage test separates a genuine missed-year seed (joined on that
    /// season's start day → near-full coverage) from a mid-season action
    /// entry whose `joined_date` merely falls in the previous calendar
    /// window (a June loan return or late-June signing covers ~0 days of a
    /// season that ends in May) — those belong to the season being closed
    /// now, and flushing them would lose data (the
    /// `lifecycle_two_consecutive_loans_no_phantom` regression).
    ///
    /// The fee is deliberately NOT part of the test: a continuing
    /// multi-season loan's re-seed carries the `Some(0.0)` sentinel it
    /// needs to survive the freeze filters, and a missed loan year must
    /// still flush under its own label. Excluding fee-carrying seeds
    /// stamped year N of such a loan under year N+1, punching a hole the
    /// projection gap-filled with a phantom parent-club row (the
    /// reported Palermo/Juventus case).
    fn take_stale_seed_entries(&mut self, target_season_start: u16) -> Vec<CurrentSeasonEntry> {
        let mut stale: Vec<CurrentSeasonEntry> = Vec::new();
        self.current.retain(|e| {
            let entry_season = Season::new(self.registrations.year_of(e));
            let (open, close) = self.registrations.window(&e.league_slug, &entry_season);
            let covered = (close - e.joined_date.max(open)).num_days();
            let is_stale_seed =
                e.statistics.total_games() == 0 && e.departed_date.is_none() && covered > 0;
            if entry_season.start_year < target_season_start && is_stale_seed {
                stale.push(e.clone());
                false
            } else {
                true
            }
        });
        stale
    }

    fn last_thread_year(&self, fallback_team: &TeamInfo) -> Option<u16> {
        self.items
            .iter()
            .filter(|i| !i.is_loan && i.team_slug == fallback_team.slug)
            .map(|i| i.season.start_year)
            .max()
    }

    /// Freeze one stale seed under its own season. Returns the season
    /// year when the row continues the non-loan career thread.
    fn flush_stale_seed_entry(
        &mut self,
        entry: CurrentSeasonEntry,
        context: &StaleSeedContext,
    ) -> bool {
        let entry_season = Season::new(self.registrations.year_of(&entry));
        let entry_year = entry_season.start_year;

        self.file_spell(&entry, &entry_season, entry.statistics.clone());

        // Already-frozen for this season? Merge stats/fee instead of
        // re-pushing — same-season duplicates are collapsed by
        // `merge_same_season_team_items` downstream, but we'd rather
        // not create the duplicate at all when avoidable.
        let already_frozen = self.items.iter().any(|i| {
            i.season.start_year == entry_year
                && i.team_slug == entry.team_slug
                && i.is_loan == entry.is_loan
        });

        let games = entry.statistics.total_games();
        let has_fee = entry.transfer_fee.is_some();
        let is_initial_record = context.is_first_season && context.first_seq == Some(entry.seq_id);
        let stale_loan_seed = entry.is_loan && games == 0 && !has_fee;

        let season_end = entry_season.end_date();
        let end_date = entry.departed_date.unwrap_or(season_end);
        let days_at_club = (end_date - entry.joined_date).num_days().max(0);
        let season_days = (season_end - entry_season.start_date()).num_days().max(1);
        let time_pct = (days_at_club as f64 / season_days as f64) * 100.0;
        let trivial_stint = games == 0 && !has_fee && time_pct < 45.0;

        // Sole-record exception (see `record_season_end` drain for
        // rationale): if no other entry for this season — stale OR
        // already-frozen — has real content, this 0-game-no-fee row
        // is the player's only record of that season and must
        // survive even when the seed date pushes time_pct below the
        // trivial-stint threshold.
        let has_any_content_for_season = context.years_with_any_content.contains(&entry_year)
            || self.items.iter().any(|i| {
                i.season.start_year == entry_year
                    && (i.statistics.total_games() > 0 || i.transfer_fee.is_some())
            });
        let sole_season_record =
            !entry.is_loan && games == 0 && !has_fee && !has_any_content_for_season;

        let keep = is_initial_record || sole_season_record || (!stale_loan_seed && !trivial_stint);
        if !keep {
            return false;
        }

        if already_frozen {
            self.merge_seed_into_frozen(&entry, entry_year, games);
        } else {
            let continues_thread = !entry.is_loan;
            self.push_seed_item(entry, entry_season);
            return continues_thread;
        }
        !entry.is_loan
    }

    /// Canonical-ledger mirror under the entry's OWN season. Without it a
    /// recovered year lives only in legacy `items`, which the projection
    /// ignores once the ledger is populated: the year renders as a hole
    /// and the gap-filler invents a parent-club row for it. Written
    /// unconditionally — the projection's coverage rule collapses any
    /// noise this adds.
    fn file_spell(&mut self, entry: &CurrentSeasonEntry, season: &Season, stats: PlayerStatistics) {
        let (open, close) = self.registrations.window(&entry.league_slug, season);
        let until = entry.departed_date.unwrap_or(close).min(close);
        let coverage = (until - entry.joined_date.max(open)).num_days().max(0) as u16;
        let played = stats.total_games() > 0;
        let ledger = self.push_or_merge_ledger(
            season.start_year,
            &entry.team_info(),
            PlayerStatCompetitionKind::League,
            entry.league_slug.clone(),
            entry.is_loan,
            entry.transfer_fee,
            Some(coverage),
            Some(until.max(open.min(entry.joined_date))),
            stats,
        );
        self.registrations.file(ledger, entry, played);
    }

    fn merge_seed_into_frozen(&mut self, entry: &CurrentSeasonEntry, entry_year: u16, games: u16) {
        if games > 0
            && let Some(existing) = self.items.rfind_mut(|i| {
                i.season.start_year == entry_year
                    && i.team_slug == entry.team_slug
                    && i.is_loan == entry.is_loan
            })
        {
            let mut remaining = entry.statistics.clone();
            remaining.played += remaining.played_subs;
            remaining.played_subs = 0;
            existing.statistics.merge_from(&remaining);
        }
        if entry.transfer_fee.is_some()
            && let Some(existing) = self.items.rfind_mut(|i| {
                i.season.start_year == entry_year
                    && i.team_slug == entry.team_slug
                    && i.is_loan == entry.is_loan
                    && i.transfer_fee.is_none()
            })
        {
            existing.transfer_fee = entry.transfer_fee;
        }
    }

    fn push_seed_item(&mut self, entry: CurrentSeasonEntry, season: Season) {
        self.items
            .push(PlayerStatisticsHistoryItem::from_current(entry, season));
    }

    /// Insert an empty placeholder row for every missing year between the
    /// last non-loan thread year and the season being entered, so an
    /// unbroken career (U18/U21 alias) has no holes in its history.
    fn fill_thread_gaps(
        &mut self,
        last_thread_year: Option<u16>,
        target_season_start: u16,
        fallback_team: &TeamInfo,
        fallback_is_loan: bool,
    ) {
        let Some(start) = last_thread_year else {
            return;
        };
        // An uninterrupted home registration is the only basis for a
        // quiet home year. Loan intervals are reconstructed at the borrower.
        if fallback_is_loan
            || self.registrations.releases.iter().any(|date| {
                let year = self.registrations.year(&fallback_team.league_slug, *date);
                (start..target_season_start).contains(&year)
            })
            || self.season_ledger.iter().any(|e| {
                (start..target_season_start).contains(&e.season_start_year)
                    && e.competition_kind == PlayerStatCompetitionKind::League
                    && (e.is_loan || e.team_slug != fallback_team.slug)
            })
        {
            return;
        }
        for year in start.saturating_add(1)..target_season_start {
            let already_present = self
                .items
                .iter()
                .any(|i| i.season.start_year == year && !i.is_loan);
            if already_present {
                continue;
            }
            let seq = self.next_seq();
            self.items.push(PlayerStatisticsHistoryItem {
                season: Season::new(year),
                team_name: fallback_team.name.clone(),
                team_slug: fallback_team.slug.clone(),
                team_reputation: fallback_team.reputation,
                league_name: fallback_team.league_name.clone(),
                league_slug: fallback_team.league_slug.clone(),
                is_loan: fallback_is_loan,
                transfer_fee: None,
                statistics: PlayerStatistics::default(),
                seq_id: seq,
            });
            // Mirror the placeholder into the canonical ledger so the
            // recovered year is visible to the projection too. No
            // coverage — the span is synthetic, and unknown coverage
            // routes the row through the sole-record heuristics
            // instead of the collapse rule.
            self.append_to_ledger(
                Season::new(year).start_year,
                fallback_team,
                PlayerStatCompetitionKind::League,
                fallback_is_loan,
                None,
                None,
                None,
                PlayerStatistics::default(),
            );
        }
    }

    // ── Season end: drain current → frozen items, then seed new season ──

    pub fn record_season_end(
        &mut self,
        season: Season,
        current_stats: PlayerStatistics,
        team: &TeamInfo,
        is_loan: bool,
        last_transfer_date: Option<NaiveDate>,
    ) {
        let is_loan = self.season_end_loan_flag(team, is_loan);
        self.flush_prior_season_seeds(season.start_year, team, is_loan);

        let carried = CarriedSeasonSpells::new(self, team, &current_stats, &season, is_loan);
        self.append_season_ledger_rows(
            &season,
            &current_stats,
            team,
            is_loan,
            last_transfer_date,
            &carried,
        );

        // Guard: if this season was already frozen (multi-league country where
        // different leagues start new seasons on different dates, or cross-country
        // loan where both countries snapshot the same player), avoid duplicates.
        if self
            .items
            .iter()
            .any(|i| i.season.start_year == season.start_year)
        {
            self.finish_into_frozen_season(season, current_stats, team, is_loan, &carried);
            return;
        }

        self.drain_current_into_items(
            season,
            current_stats,
            team,
            is_loan,
            last_transfer_date,
            &carried,
        );
    }

    /// The caller derives `is_loan` from the player's LIVE contract state
    /// (`is_on_loan()`), which is stale for a delayed snapshot: a
    /// full-season loan whose contract already expired (or was returned)
    /// before this season-end fires reports `is_loan == false` even though
    /// the entire season was spent on loan. The spell we actually recorded
    /// for this team is authoritative: adopt the ACTIVE current entry's
    /// loan flag for `team` when one exists. A genuine mid-season
    /// loan→permanent buy still flips correctly — the buy opens a fresh
    /// non-loan active entry, so this resolves to `false` from that entry.
    fn season_end_loan_flag(&self, team: &TeamInfo, fallback: bool) -> bool {
        self.current
            .iter()
            .find(|e| e.team_slug == team.slug && e.departed_date.is_none())
            .map(|e| e.is_loan)
            .unwrap_or(fallback)
    }

    /// Write every current-season spell into the canonical ledger with its
    /// full stats, before the legacy filters see the data so a drop in
    /// `items` cannot hide the row from the projection. The closing team
    /// ALWAYS gets a row, even with zero apps.
    fn append_season_ledger_rows(
        &mut self,
        season: &Season,
        current_stats: &PlayerStatistics,
        team: &TeamInfo,
        is_loan: bool,
        last_transfer_date: Option<NaiveDate>,
        carried: &CarriedSeasonSpells,
    ) {
        // Snapshot the entries first so the mutable `append_to_ledger`
        // calls below don't conflict with the iteration borrow. Each
        // entry carries its real time-at-club (join→departure clamped
        // to the closing season's window).
        let mut recorded = false;
        for entry in self.current.clone() {
            if carried.is_entry(entry.seq_id) {
                continue;
            }
            let mut stats = entry.statistics.clone();
            if entry.team_slug == team.slug
                && entry.is_loan == is_loan
                && entry.departed_date.is_none()
                && !recorded
            {
                stats.merge_from(current_stats);
                recorded = true;
            }
            // A departed foreign spell can still be in the local player's
            // pending list when a different country's season closes.
            let filed = if entry.departed_date.is_some()
                && self.registrations.calendar(&entry.league_slug).is_some()
            {
                Season::new(self.registrations.year_of(&entry))
            } else {
                season.clone()
            };
            self.file_spell(&entry, &filed, stats);
        }
        if !recorded && !carried.is_pair(&team.slug, is_loan) {
            let (open, close) = self.registrations.window(&team.league_slug, season);
            let joined = last_transfer_date.unwrap_or(open).max(open);
            self.append_to_ledger(
                season.start_year,
                team,
                PlayerStatCompetitionKind::League,
                is_loan,
                None,
                Some((close - joined).num_days().max(0) as u16),
                Some(close),
                current_stats.clone(),
            );
        }
    }

    /// Merge additional visits into a season already present in the legacy summary.
    fn finish_into_frozen_season(
        &mut self,
        season: Season,
        current_stats: PlayerStatistics,
        team: &TeamInfo,
        is_loan: bool,
        carried: &CarriedSeasonSpells,
    ) {
        // Merge remaining stats (games played between first and second snapshot)
        if current_stats.total_games() > 0
            && let Some(existing) = self.items.rfind_mut(|i| {
                i.season.start_year == season.start_year
                    && i.team_slug == team.slug
                    && i.is_loan == is_loan
            })
        {
            let mut remaining = current_stats;
            remaining.played += remaining.played_subs;
            remaining.played_subs = 0;
            existing.statistics.merge_from(&remaining);
        }

        // Before clearing, freeze any current entries that carry meaningful
        // data (transfer fees or games) but don't yet exist in frozen items.
        // Without this, a cross-country season-end can silently drop entries
        // created by mid-season transfers (e.g. transfer fee lost).
        let entries = take(&mut self.current);
        for entry in entries {
            if carried.is_entry(entry.seq_id) {
                continue;
            }
            let dominated_by_frozen = self.items.iter().any(|i| {
                i.season.start_year == season.start_year
                    && i.team_slug == entry.team_slug
                    && i.is_loan == entry.is_loan
            });
            if dominated_by_frozen {
                self.merge_entry_into_frozen(&entry, season.start_year);
                continue;
            }
            if entry.statistics.total_games() > 0 || entry.transfer_fee.is_some() {
                self.items.push(PlayerStatisticsHistoryItem::from_current(
                    entry,
                    season.clone(),
                ));
            }
        }
        Self::merge_same_season_team_items(&mut self.items, season.start_year);

        // Re-seed for next season — carry a summer-window move's fee
        // forward so the destination row shows it where it's played.
        self.reseed(
            team,
            is_loan,
            carried.reseed_fee(&team.slug, is_loan),
            season.start_year + 1,
        );
    }

    fn merge_entry_into_frozen(&mut self, entry: &CurrentSeasonEntry, season_year: u16) {
        if entry.statistics.total_games() > 0
            && let Some(existing) = self.items.rfind_mut(|i| {
                i.season.start_year == season_year
                    && i.team_slug == entry.team_slug
                    && i.is_loan == entry.is_loan
            })
        {
            let mut remaining = entry.statistics.clone();
            remaining.played += remaining.played_subs;
            remaining.played_subs = 0;
            existing.statistics.merge_from(&remaining);
        }
        if entry.transfer_fee.is_some()
            && let Some(existing) = self.items.rfind_mut(|i| {
                i.season.start_year == season_year
                    && i.team_slug == entry.team_slug
                    && i.is_loan == entry.is_loan
                    && i.transfer_fee.is_none()
            })
        {
            existing.transfer_fee = entry.transfer_fee;
        }
    }

    /// Regular season drain: apply the live stats, freeze the kept current
    /// spells into `items`, collapse same-team rows, and seed next season.
    fn drain_current_into_items(
        &mut self,
        season: Season,
        current_stats: PlayerStatistics,
        team: &TeamInfo,
        is_loan: bool,
        last_transfer_date: Option<NaiveDate>,
        carried: &CarriedSeasonSpells,
    ) {
        // When the player has no tracked entry for this team (e.g. returned
        // from loan mid-season), use last_transfer_date as joined_date so
        // the trivial stint filter can accurately measure time at this club.
        let has_existing = self
            .current
            .iter()
            .any(|e| e.team_slug == team.slug && e.is_loan == is_loan);
        let join_date = if has_existing {
            season.start_date()
        } else {
            last_transfer_date.unwrap_or(season.start_date())
        };

        // Apply live stats to the current club entry
        self.upsert_current(team, current_stats, is_loan, None, join_date);

        // Drain everything into frozen items
        let season_end = season.end_date();
        let entries = take(&mut self.current);

        // The very first career record (no prior history) is always kept,
        // even with 0 games — it's the player's starting club.
        let is_first_season = self.items.is_empty();
        let first_seq = entries.iter().map(|e| e.seq_id).min();

        // Whether ANY entry in this drain has real content (games or a
        // transfer fee), loan or otherwise. Used to decide whether a
        // 0-game-no-fee row is the player's *only* record of the season.
        let has_any_content = entries
            .iter()
            .any(|e| e.statistics.total_games() > 0 || e.transfer_fee.is_some());

        for entry in entries {
            if carried.is_entry(entry.seq_id) {
                continue;
            }
            if self.season_entry_survives(
                &entry,
                &season,
                season_end,
                is_first_season,
                first_seq,
                has_any_content,
            ) {
                self.items.push(PlayerStatisticsHistoryItem::from_current(
                    entry,
                    season.clone(),
                ));
            }
        }

        // Collapse multiple same-team spells inside this season into one
        // row (e.g. Main → B → Main bouncing produces a single Main row
        // with summed stats, the same row a single uninterrupted spell
        // would have produced). Any phantom 0-game spells with no fee
        // are dropped during the merge.
        Self::merge_same_season_team_items(&mut self.items, season.start_year);

        // Seed the new season with an empty entry for the current club —
        // carrying a summer-window move's fee forward so the destination
        // row shows it in the season its games are played.
        self.reseed(
            team,
            is_loan,
            carried.reseed_fee(&team.slug, is_loan),
            season.start_year + 1,
        );
    }

    /// Drop entries where the player barely stayed and never played:
    /// loan seeds with 0 games and no fee are phantom entries; any
    /// 0-game-no-fee entry covering <45% of the season is noise (e.g.
    /// returned from loan near season end). Always keep entries with
    /// games or a fee, meaningful coverage, or the first-ever record.
    ///
    /// Sole-record exception: when the drain has no other entry with real
    /// content, this 0-game-no-fee row is the player's only record of the
    /// season — typical for a U18..U23 player who never gets a senior
    /// callup. The seed's joined_date often sits well after the season
    /// start, which would otherwise trip the trivial-stint filter and lose
    /// the entire season from career history.
    fn season_entry_survives(
        &self,
        entry: &CurrentSeasonEntry,
        season: &Season,
        season_end: NaiveDate,
        is_first_season: bool,
        first_seq: Option<u32>,
        has_any_content: bool,
    ) -> bool {
        let games = entry.statistics.total_games();
        let end_date = entry.departed_date.unwrap_or(season_end);
        let days_at_club = (end_date - entry.joined_date).num_days().max(0);
        let season_days = (season_end - season.start_date()).num_days().max(1);
        let time_pct = (days_at_club as f64 / season_days as f64) * 100.0;

        let has_fee = entry.transfer_fee.is_some();
        let is_initial_record = is_first_season && first_seq == Some(entry.seq_id);
        let trivial_stint = games == 0 && !has_fee && time_pct < 45.0;
        let stale_loan_seed = entry.is_loan && games == 0 && !has_fee;
        let sole_season_record = !entry.is_loan && games == 0 && !has_fee && !has_any_content;

        is_initial_record || sole_season_record || (!stale_loan_seed && !trivial_stint)
    }

    // ── Initial seeding ───────────────────────────────────

    /// Seed the player's history with their initial team when the game starts.
    /// Seeds whenever there is no current-season entry — prior-season `items`
    /// loaded from the database still need a current-season row appended.
    /// `is_loan` flags the stint as a loan so the history UI labels it.
    pub fn seed_initial_team(&mut self, team: &TeamInfo, date: NaiveDate, is_loan: bool) {
        if self.current.is_empty() {
            self.upsert_current(team, PlayerStatistics::default(), is_loan, None, date);
        }
    }

    // ── View: pure read, no mutation ────────────────────────

    /// Returns all history (past seasons) + current season entries,
    /// sorted by season desc, then seq_id desc.
    ///
    /// `live_stats` — if provided, replaces the stats on the active current-season
    /// entry (the one without `departed_date`). This bridges the gap between
    /// `player.statistics` (continuously updated by matches) and the snapshot
    /// stored in `current` (only updated at event boundaries).
    ///
    /// `current_date` — today's game date. Used to label *active* current-season
    /// entries with the correct season. Without this, the season label would
    /// follow the entry's `joined_date`, which is set at the previous
    /// season-end snapshot and goes stale if the next snapshot was delayed
    /// (e.g. the league's new-season schedule hasn't been generated yet on
    /// the date the page is rendered).
    pub fn view_items(
        &self,
        live_stats: Option<&PlayerStatistics>,
        current_date: NaiveDate,
    ) -> Vec<PlayerStatisticsHistoryItem> {
        let today_season = Season::from_date(current_date);
        let mut result: Vec<PlayerStatisticsHistoryItem> = self.items.iter().cloned().collect();

        let is_first_season = self.items.is_empty();
        let first_seq = self.current.iter().map(|e| e.seq_id).min();
        let protected_seqs = self.protected_view_seqs(is_first_season, first_seq);

        result.extend(self.live_view_rows(live_stats, &today_season, is_first_season, first_seq));

        // Defensive merge for the view: collapse multiple same-team rows
        // inside the same season. New data goes through the merge at
        // `record_season_end`, but older data already in `items` (from
        // before this fix) needs to be cleaned up at render time too.
        Self::merge_same_season_team_view(&mut result, &protected_seqs);

        Self::sort_view_rows(&mut result);
        result
    }

    /// `seq_id`s that must never be dropped as phantom rows: the active
    /// spell (where the player is now) and, on a first/only season, the
    /// initial career record.
    fn protected_view_seqs(&self, is_first_season: bool, first_seq: Option<u32>) -> Vec<u32> {
        // The player's active spell must never be merged away — see
        // `merge_same_season_team_view`.
        let active_seq = self
            .current
            .iter()
            .find(|e| e.departed_date.is_none())
            .map(|e| e.seq_id);
        // The player's first-ever career record (their starting club) must
        // also survive: when this is their only season, a manual transfer
        // out before playing leaves the origin row at 0 games / no fee,
        // which the phantom-drop would otherwise delete alongside the
        // destination row's fee — erasing the original club entirely.
        let initial_seq = if is_first_season { first_seq } else { None };
        [active_seq, initial_seq].into_iter().flatten().collect()
    }

    fn live_view_rows(
        &self,
        live_stats: Option<&PlayerStatistics>,
        today_season: &Season,
        is_first_season: bool,
        first_seq: Option<u32>,
    ) -> Vec<PlayerStatisticsHistoryItem> {
        let mut rows = Vec::with_capacity(self.current.len());
        for entry in &self.current {
            let is_active = entry.departed_date.is_none();

            // Skip departed entries with 0 games and no transfer fee —
            // same logic as the trivial stint filter at season end,
            // so the UI doesn't show empty rows mid-season.
            // Exception: never skip the initial record (first-ever career entry).
            let is_initial_record = is_first_season && first_seq == Some(entry.seq_id);
            if !is_active
                && !is_initial_record
                && entry.statistics.total_games() == 0
                && entry.transfer_fee.is_none()
            {
                continue;
            }

            let statistics = if is_active {
                if let Some(stats) = live_stats {
                    stats.clone()
                } else {
                    entry.statistics.clone()
                }
            } else {
                entry.statistics.clone()
            };

            // Active rows track the actual game date so the player page shows
            // "this is their current season" no matter how stale joined_date is.
            // Departed rows keep their joined_date season — that's the spell
            // they actually played, regardless of when we render the page.
            let row_season = if is_active {
                today_season.clone()
            } else {
                let joined_season = Season::from_date(entry.joined_date);
                if joined_season.start_year > today_season.start_year {
                    today_season.clone()
                } else {
                    joined_season
                }
            };

            rows.push(PlayerStatisticsHistoryItem {
                season: row_season,
                team_name: entry.team_name.clone(),
                team_slug: entry.team_slug.clone(),
                team_reputation: entry.team_reputation,
                league_name: entry.league_name.clone(),
                league_slug: entry.league_slug.clone(),
                is_loan: entry.is_loan,
                transfer_fee: entry.transfer_fee,
                statistics,
                seq_id: entry.seq_id,
            });
        }
        rows
    }

    fn sort_view_rows(result: &mut [PlayerStatisticsHistoryItem]) {
        result.sort_by(|a, b| {
            b.season
                .start_year
                .cmp(&a.season.start_year)
                .then(b.seq_id.cmp(&a.seq_id))
        });

        // Only the most recent entry (max seq_id) shows subs separately as "played (subs)".
        // All previous entries sum played + played_subs into played.
        if let Some(max_seq) = result.iter().map(|i| i.seq_id).max() {
            for item in result.iter_mut() {
                if item.seq_id != max_seq && item.statistics.played_subs > 0 {
                    item.statistics.played += item.statistics.played_subs;
                    item.statistics.played_subs = 0;
                }
            }
        }
    }

    /// Compute career totals from view items.
    pub fn career_totals(items: &[PlayerStatisticsHistoryItem]) -> PlayerStatistics {
        let mut totals = PlayerStatistics::default();
        for item in items {
            totals.merge_from(&item.statistics);
        }
        totals
    }

    /// Freeze a single continental-cup tournament's statistics for a
    /// closed spell into the per-season ledger. Champions League,
    /// Europa League, Conference League and Copa Libertadores get
    /// their own ledger row each so the History page tooltip can
    /// label them individually. Zero-appearance inputs are ignored.
    pub fn record_continental(
        &mut self,
        season_year: u16,
        team: &TeamInfo,
        competition_slug: String,
        stats: PlayerStatistics,
    ) {
        if stats.total_games() == 0 {
            return;
        }
        self.append_competition_to_ledger(
            season_year,
            team,
            PlayerStatCompetitionKind::ContinentalCup,
            competition_slug,
            stats.clone(),
        );

        // Legacy `continental` field still tracks an aggregate per
        // (season, team) so the older view_items.fold_continental path
        // (and any save-compat consumers) keep working. The canonical
        // ledger is the source of truth for the new breakdown.
        if let Some(existing) = self
            .continental
            .iter_mut()
            .find(|c| c.season_year == season_year && c.team_slug == team.slug)
        {
            existing.statistics.merge_from(&stats);
        } else {
            self.continental.push(ContinentalSeasonStats {
                season_year,
                team_slug: team.slug.clone(),
                statistics: stats,
            });
        }
    }

    /// Freeze a single domestic-cup tournament's statistics for a
    /// closed spell into the per-season ledger. FA Cup and League Cup
    /// (or any other co-existing domestic cups) get one row each
    /// instead of being aggregated. Zero-appearance inputs are skipped.
    pub fn record_domestic_cup(
        &mut self,
        season_year: u16,
        team: &TeamInfo,
        competition_slug: String,
        stats: PlayerStatistics,
    ) {
        self.append_competition_to_ledger(
            season_year,
            team,
            PlayerStatCompetitionKind::DomesticCup,
            competition_slug,
            stats,
        );
    }

    /// Freeze a closed spell's friendly-bucket statistics into the
    /// per-season ledger.
    ///
    /// `team` controls which row the Friendly slice belongs under in
    /// the breakdown (its `slug` and `league_slug` form part of the
    /// grouping key with the season's main row). `source_slug` is the
    /// competition slug stamped on the ledger entry — for a senior
    /// player it's usually the same as `team.league_slug`, but for a
    /// youth-aliased player (U18..U23) the caller passes the youth
    /// team's league_slug (e.g. `"russian-premier-league-u19"`) so the
    /// tooltip can label the row with the actual youth league rather
    /// than the senior league. Zero-appearance inputs are skipped.
    pub fn record_friendly(
        &mut self,
        season_year: u16,
        team: &TeamInfo,
        source_slug: String,
        stats: PlayerStatistics,
    ) {
        self.append_competition_to_ledger(
            season_year,
            team,
            PlayerStatCompetitionKind::Friendly,
            source_slug,
            stats,
        );
    }

    /// Continental-cup statistics recorded for a given `(season, team)` spell,
    /// if the player featured in any continental match there.
    pub fn continental_for(&self, season_year: u16, team_slug: &str) -> Option<&PlayerStatistics> {
        self.continental
            .iter()
            .find(|c| c.season_year == season_year && c.team_slug == team_slug)
            .map(|c| &c.statistics)
    }

    /// Fold continental-cup statistics into a [`Self::view_items`] result so
    /// the player history page shows Champions League / Europa League /
    /// Conference League / Copa Libertadores appearances inside each season's
    /// line. Past seasons read the persisted per-season ledger; the active
    /// current-season row uses `live_continental` (the live per-spell cup
    /// breakdown that has not been frozen into the ledger yet). The active
    /// row never also reads the ledger, so a stat is never counted twice.
    pub fn fold_continental(
        &self,
        items: &mut [PlayerStatisticsHistoryItem],
        live_continental: &PlayerStatistics,
        current_date: NaiveDate,
    ) {
        let today_year = Season::from_date(current_date).start_year;
        let active_slug = self.active_team_slug();
        for item in items.iter_mut() {
            let is_active_row = active_slug == Some(item.team_slug.as_str())
                && item.season.start_year == today_year;
            if is_active_row {
                if live_continental.total_games() > 0 {
                    item.statistics.merge_from(live_continental);
                }
            } else if let Some(cont) = self.continental_for(item.season.start_year, &item.team_slug)
            {
                item.statistics.merge_from(cont);
            }
        }
    }

    /// Every side the player has turned out for, each named once.
    ///
    /// Loan spells count: a season spent somewhere else is still a
    /// season spent there, and the club that lent him out is usually
    /// the one with something to say about it.
    ///
    /// Reads all three stores rather than choosing the canonical one.
    /// The projection has to pick — it is adding numbers up, and a row
    /// counted twice is a wrong statistic. This is a list of *places*,
    /// so the only failure mode a second source can introduce is a
    /// duplicate slug, which the set removes.
    ///
    /// Ordering is on the ledger's own `seq_id`, newest spell first.
    /// That is a **stable presentation order, not a chronology** and
    /// callers must not read recency into it: a club whose row was
    /// re-used rather than re-opened — a loan return to a parent the
    /// player had not played for keeps the original spell — holds the
    /// place that row was first given. Deciding the true order would
    /// mean reconciling `joined_date`, `season` and `season_start_year`
    /// across three stores, which no caller has yet needed.
    pub fn career_team_slugs(&self) -> Vec<&str> {
        let mut dated: Vec<(u32, &str)> = self
            .season_ledger
            .iter()
            .map(|entry| (entry.seq_id, entry.team_slug.as_str()))
            .chain(
                self.items
                    .iter()
                    .map(|item| (item.seq_id, item.team_slug.as_str())),
            )
            .chain(
                self.current
                    .iter()
                    .map(|entry| (entry.seq_id, entry.team_slug.as_str())),
            )
            .filter(|(_, slug)| !slug.is_empty())
            .collect();

        // Newest first, and the slug breaks ties so two stores holding
        // the same spell under the same `seq_id` cannot reorder the
        // list between renders.
        dated.sort_by(|(left_seq, left), (right_seq, right)| {
            right_seq.cmp(left_seq).then_with(|| left.cmp(right))
        });

        let mut seen: FxHashSet<&str> = FxHashSet::default();
        dated
            .into_iter()
            .filter(|(_, slug)| seen.insert(slug))
            .map(|(_, slug)| slug)
            .collect()
    }

    /// Slug of the player's currently active club spell — the entry in
    /// `current` without a `departed_date`. Used to identify which past
    /// items belong to the *current* club for career-apps clauses.
    pub fn active_team_slug(&self) -> Option<&str> {
        self.current
            .iter()
            .find(|e| e.departed_date.is_none())
            .map(|e| e.team_slug.as_str())
    }

    /// Distinct seasons this club sent him out on loan.
    ///
    /// The count, not a flag: `StuckCareerScan::serial_loanee` is a
    /// boolean about a whole career and was standing in for this, so a
    /// backfilled pathway read every player as having had nought spells
    /// or two.
    pub fn recent_loan_verdict(&self, parent_id: u32) -> Option<LoanSpellVerdict> {
        self.completed_loans
            .iter()
            .rev()
            .find(|spell| spell.parent_club_id == parent_id)
            .map(|spell| spell.spell.verdict)
    }

    pub fn loan_spells_at_current_club(&self, owner: u32) -> u8 {
        if !self.completed_loans.is_empty() {
            return self
                .completed_loans
                .iter()
                .filter(|loan| loan.parent_club_id == owner)
                .count()
                .min(usize::from(u8::MAX)) as u8;
        }
        let Some(active) = self.active_team_slug() else {
            return 0;
        };
        let mut years: Vec<u16> = self
            .season_ledger
            .iter()
            .map(|e| (e.team_slug.as_str(), e.is_loan, e.season_start_year))
            .chain(
                self.items
                    .iter()
                    .map(|i| (i.team_slug.as_str(), i.is_loan, i.season.start_year)),
            )
            .filter(|(slug, is_loan, _)| *is_loan && !slug.is_empty() && *slug != active)
            .map(|(_, _, year)| year)
            .collect();
        years.sort_unstable();
        years.dedup();
        years.len().min(u8::MAX as usize) as u8
    }

    /// True when every completed season on the player's record was played
    /// for the club he is at now — the career one-club man, academy products
    /// included (youth seasons alias to the parent club's slug, so a homegrown
    /// player's early record already reads as his club's).
    ///
    /// Loan seasons are ignored: a servant sent out for a year has not left
    /// in any sense the dressing room recognises.
    ///
    /// Deliberately requires at least one COMPLETED season. World generation
    /// seeds every player with a current-season row at whichever club he was
    /// found at, so `current` on its own says "this is where we met him",
    /// never "this is where he has always been" — and reading it as tenure is
    /// what let a newly generated world credit its whole population with a
    /// career's worth of service it had not served.
    pub fn only_ever_at_current_club(&self) -> bool {
        let Some(active) = self.active_team_slug() else {
            return false;
        };
        let mut completed = self
            .season_ledger
            .iter()
            .map(|entry| (entry.team_slug.as_str(), entry.is_loan))
            .chain(
                self.items
                    .iter()
                    .map(|item| (item.team_slug.as_str(), item.is_loan)),
            )
            .filter(|(slug, is_loan)| !slug.is_empty() && !is_loan)
            .peekable();
        completed.peek().is_some() && completed.all(|(slug, _)| slug == active)
    }

    /// Slug of the club where the player's career began — the earliest
    /// entry (lowest `seq_id`) across frozen items and current-season
    /// spells. Youth stats alias to the club's Main team, so an academy
    /// product's origin resolves to his parent club's slug even for
    /// seasons played entirely in the youth setup. `None` when the
    /// player has no recorded history at all; callers should fall back
    /// to "never transferred" signals in that case.
    ///
    /// Used by the homegrown checks (blocked-pathway audit, rival-past
    /// reception): a player is homegrown at his current club when this
    /// equals [`Self::active_team_slug`] — surviving loans out and even
    /// a sell-and-buy-back, since the origin row never changes.
    pub fn origin_team_slug(&self) -> Option<&str> {
        let from_items = self
            .items
            .iter()
            .min_by_key(|i| i.seq_id)
            .map(|i| (i.seq_id, i.team_slug.as_str()));
        let from_current = self
            .current
            .iter()
            .min_by_key(|e| e.seq_id)
            .map(|e| (e.seq_id, e.team_slug.as_str()));
        match (from_items, from_current) {
            (Some((item_seq, item)), Some((cur_seq, cur))) => {
                Some(if item_seq <= cur_seq { item } else { cur })
            }
            (Some((_, item)), None) => Some(item),
            (None, Some((_, cur))) => Some(cur),
            (None, None) => None,
        }
    }

    /// League stats accumulated across every current-season spell, with
    /// the live counter standing in for the still-active spell. The live
    /// `player.statistics` field is per-spell and gets drained on every
    /// intra-club move (Main ↔ B / Second), so reading it directly hides
    /// games the player accumulated before the move. This blends the
    /// drained spells (preserved on `current`) with the live counter so
    /// the player profile shows the full season tally.
    pub fn current_season_stats(&self, live_stats: &PlayerStatistics) -> PlayerStatistics {
        let mut total = PlayerStatistics::default();
        let mut found_active = false;
        for entry in &self.current {
            if entry.departed_date.is_none() && !found_active {
                total.merge_from(live_stats);
                found_active = true;
            } else {
                total.merge_from(&entry.statistics);
            }
        }
        if !found_active {
            total.merge_from(live_stats);
        }
        total
    }

    /// Reputation of the most recent senior team the player has played
    /// for, ignoring the now-inactive current spell. Looks at the
    /// `current` slate first (the just-departed row carries the freshest
    /// rep) and falls back to the highest-`seq_id` `items` row. Used by
    /// the free-agent transfer-shock path to source-check a dream-move
    /// gate that would otherwise read zero source rep and fail closed
    /// for every released prospect.
    ///
    /// Returns `None` when the player has no prior senior history at
    /// all (academy graduates with no senior appearances, generated
    /// players with empty history). The caller treats `None` as
    /// "unknown source, stay conservative" — i.e. dream-move gates
    /// still fail closed in that case.
    pub fn last_known_senior_team_reputation(&self) -> Option<u16> {
        // Newest current entry by seq_id first — a just-released row
        // sits there with a `departed_date` until the next season-end
        // freeze flushes it into `items`.
        let from_current = self
            .current
            .iter()
            .max_by_key(|e| e.seq_id)
            .map(|e| e.team_reputation);
        if from_current.is_some() {
            return from_current;
        }
        self.items
            .iter()
            .max_by_key(|i| i.seq_id)
            .map(|i| i.team_reputation)
    }

    /// Total competitive (league + cup) apps the player has logged for
    /// their current club across all spells: prior frozen seasons +
    /// current-season snapshot. `live_played` / `live_played_subs` come
    /// from `player.statistics` because the current-season `current`
    /// entry isn't updated until event boundaries.
    ///
    /// Used by `WageAfterReachingClubCareerLeagueGames` so the threshold
    /// counts a player's full club tenure, not just this season.
    pub fn current_club_career_apps(&self, live_played: u16, live_played_subs: u16) -> u32 {
        let slug = match self.active_team_slug() {
            Some(s) => s,
            None => return live_played as u32 + live_played_subs as u32,
        };
        let mut total: u32 = 0;
        // Prior seasons at this club (frozen items).
        for item in &self.items {
            if item.team_slug == slug {
                total = total
                    .saturating_add(item.statistics.played as u32)
                    .saturating_add(item.statistics.played_subs as u32);
            }
        }
        // Current-season at this club uses LIVE stats — the snapshot in
        // `current` isn't updated continuously.
        total = total
            .saturating_add(live_played as u32)
            .saturating_add(live_played_subs as u32);
        total
    }

    /// Everything competitive the player has done for the club he is at
    /// now, across every spell there: frozen seasons, league and cup rows
    /// alike; this season's closed spells; and `live`, the open spell's
    /// buckets already tallied by the caller, which no store holds until
    /// the spell closes.
    ///
    /// The read the once-per-tenure events key on — "his first goal for
    /// the club". [`Self::current_club_career_apps`] stays league-only by
    /// contract for the wage clauses; this counts every competitive game
    /// and never a friendly. With no active spell there is nothing to
    /// attribute, and only `live` counts.
    pub fn club_tally(&self, live: CompetitiveTally) -> CompetitiveTally {
        match self.active_team_slug() {
            Some(slug) => self.tally(Some(slug), live),
            None => live,
        }
    }

    /// The whole competitive career, every club, `live` included — the
    /// read the appearance and goal milestones key on. Internationals
    /// keep their own ledger and are not part of it.
    pub fn career_tally(&self, live: CompetitiveTally) -> CompetitiveTally {
        self.tally(None, live)
    }

    /// Sum frozen rows, this season's closed spells and the live tally,
    /// at one club or across all of them. The canonical ledger is the
    /// frozen source and carries the cup slices; a save written before
    /// it existed falls back to the league-only `items`, the projection's
    /// own rule. Nothing in `current` overlaps the ledger — a spell is
    /// frozen out of it at season end, never before — and the borrowed
    /// slices in `current_secondary` are live games at another of the
    /// club's teams, frozen the same way.
    fn tally(&self, team_slug: Option<&str>, live: CompetitiveTally) -> CompetitiveTally {
        let mut tally = live;
        if self.season_ledger.is_empty() {
            for item in &self.items {
                if team_slug.is_none_or(|slug| item.team_slug == slug) {
                    tally.add(&item.statistics);
                }
            }
        } else {
            for entry in &self.season_ledger {
                if entry.competition_kind.counts_toward_career_history()
                    && team_slug.is_none_or(|slug| entry.team_slug == slug)
                {
                    tally.add(&entry.statistics);
                }
            }
        }
        for entry in &self.current {
            if team_slug.is_none_or(|slug| entry.team_slug == slug) {
                tally.add(&entry.statistics);
            }
        }
        for slice in &self.current_secondary {
            if team_slug.is_none_or(|slug| slice.team_slug == slug) {
                tally.add(&slice.statistics);
            }
        }
        tally
    }
}

impl PlayerStatisticsHistory {
    /// Collapse multiple rows for the same `(team_slug, is_loan)` inside a
    /// single season into one row. Used by `record_season_end` so a player
    /// who bounced between Main and a non-senior squad — or had several
    /// short spells at the same senior team in one season — ends up with
    /// one row per team rather than a duplicate stack.
    ///
    /// Stats are summed (`merge_from`), the first non-`None` `transfer_fee`
    /// is preserved, the highest `seq_id` wins for ordering. Drop rules
    /// (applied after the merge):
    ///
    /// - Rows with games or a transfer fee always survive.
    /// - A 0-game-no-fee row is dropped if another non-loan team in the
    ///   same season has games or a fee — this is the intra-club move
    ///   phantom case (e.g. a seeded Main entry alongside a B spell where
    ///   the player actually played).
    /// - Otherwise a 0-game-no-fee row is kept: U18/U21 players who never
    ///   get a senior callup still need a Main row for the season, and a
    ///   parent-club row must coexist with a loan-out spell.
    fn merge_same_season_team_items(
        items: &mut AppendLog<PlayerStatisticsHistoryItem>,
        season_year: u16,
    ) {
        let tail_start = items
            .iter()
            .rposition(|i| i.season.start_year != season_year)
            .map_or(0, |at| at + 1);
        let season_is_tail = !items
            .iter()
            .take(tail_start)
            .any(|i| i.season.start_year == season_year);
        // The closed season is normally the tail, and rewriting only the tail
        // leaves every older chunk shared with the published world.
        if season_is_tail {
            let in_season: Vec<_> = items.iter().skip(tail_start).cloned().collect();
            let merged = Self::merge_season_rows(in_season, tail_start > 0);
            items.truncate(tail_start);
            items.extend(merged);
            return;
        }
        let (in_season, other): (Vec<_>, Vec<_>) = items
            .iter()
            .cloned()
            .partition(|i| i.season.start_year == season_year);
        let merged = Self::merge_season_rows(in_season, !other.is_empty());
        *items = other.into_iter().chain(merged).collect();
    }

    fn merge_season_rows(
        in_season: Vec<PlayerStatisticsHistoryItem>,
        has_other_seasons: bool,
    ) -> Vec<PlayerStatisticsHistoryItem> {
        let mut merged: Vec<PlayerStatisticsHistoryItem> = Vec::with_capacity(in_season.len());
        for entry in in_season {
            if let Some(target) = merged
                .iter_mut()
                .find(|m| m.team_slug == entry.team_slug && m.is_loan == entry.is_loan)
            {
                target.absorb(&entry);
            } else {
                merged.push(entry);
            }
        }

        // First-and-only season: the player's earliest record is their starting
        // club. A manual transfer out before playing leaves it at 0 games / no
        // fee; protect it so the destination row's fee doesn't trigger the
        // phantom-drop and erase the origin club. Once any other season is
        // recorded (`other` non-empty), the empty origin stub is dropped as
        // before — the user's rule: keep the original only when it's the sole
        // record.
        let protected_seq = if !has_other_seasons {
            merged.iter().map(|m| m.seq_id).min()
        } else {
            None
        };

        let merged_snapshot = merged.clone();
        merged.retain(|i| {
            if protected_seq.is_some() && Some(i.seq_id) == protected_seq {
                return true;
            }
            let has_content = i.statistics.total_games() > 0 || i.transfer_fee.is_some();
            if has_content {
                return true;
            }
            // Drop only when a sibling NON-LOAN team in this season has
            // real content — that's the intra-club bounce that left this
            // row as a phantom seed. Loan siblings don't trigger the drop:
            // the parent-club row must survive alongside the loan spell.
            let phantom_alongside_other_senior_spell = merged_snapshot.iter().any(|other| {
                !other.is_loan
                    && other.team_slug != i.team_slug
                    && (other.statistics.total_games() > 0 || other.transfer_fee.is_some())
            });
            !phantom_alongside_other_senior_spell
        });

        merged
    }

    /// View-time variant of [`merge_same_season_team_items`]. Operates on a
    /// flat list rather than mutating in place per season — runs once across
    /// every season the view contains so legacy duplicate rows already
    /// frozen in `items` (from before the season-end merge existed) are
    /// collapsed at render time.
    ///
    /// `protected_seqs` are `seq_id`s that must never be phantom-dropped: the
    /// player's *active* current-season spell (where they are right now, shown
    /// even at 0 games) and — on a first/only season — their initial career
    /// record (their starting club, which must survive a manual transfer out
    /// before they ever played a game there).
    fn merge_same_season_team_view(
        items: &mut Vec<PlayerStatisticsHistoryItem>,
        protected_seqs: &[u32],
    ) {
        let mut merged: Vec<PlayerStatisticsHistoryItem> = Vec::with_capacity(items.len());
        for entry in items.drain(..) {
            if let Some(target) = merged.iter_mut().find(|m| {
                m.season.start_year == entry.season.start_year
                    && m.team_slug == entry.team_slug
                    && m.is_loan == entry.is_loan
            }) {
                target.absorb(&entry);
            } else {
                merged.push(entry);
            }
        }

        let merged_snapshot = merged.clone();

        merged.retain(|i| {
            // Protected rows (active spell, initial career record) are always
            // shown — even at 0 games / no fee.
            if protected_seqs.contains(&i.seq_id) {
                return true;
            }
            let has_content = i.statistics.total_games() > 0 || i.transfer_fee.is_some();
            if has_content {
                return true;
            }
            // Mirrors the season-end merge: drop a 0-game-no-fee row only
            // when a sibling NON-LOAN team in the same season actually
            // played — that's the intra-club phantom seed pattern. A loan
            // sibling doesn't trigger the drop (parent-club row must
            // coexist with the loan row), and a quiet season with just the
            // Main row is the U18/U21 "career home" record.
            let phantom_alongside_other_senior_spell = merged_snapshot.iter().any(|other| {
                other.season.start_year == i.season.start_year
                    && !other.is_loan
                    && other.team_slug != i.team_slug
                    && (other.statistics.total_games() > 0 || other.transfer_fee.is_some())
            });
            !phantom_alongside_other_senior_spell
        });

        *items = merged;
    }
}

#[cfg(test)]
mod club_career_apps_tests {
    use super::*;
    use crate::league::Season;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    fn frozen(
        season_start: u16,
        slug: &str,
        played: u16,
        played_subs: u16,
    ) -> PlayerStatisticsHistoryItem {
        let stats = PlayerStatistics {
            played,
            played_subs,
            ..Default::default()
        };
        PlayerStatisticsHistoryItem {
            season: Season::new(season_start),
            team_name: slug.to_string(),
            team_slug: slug.to_string(),
            team_reputation: 5_000,
            league_name: String::new(),
            league_slug: String::new(),
            is_loan: false,
            transfer_fee: None,
            statistics: stats,
            seq_id: season_start as u32,
        }
    }

    fn current(slug: &str, played: u16) -> CurrentSeasonEntry {
        let stats = PlayerStatistics {
            played,
            ..Default::default()
        };
        CurrentSeasonEntry {
            team_name: slug.to_string(),
            team_slug: slug.to_string(),
            team_reputation: 5_000,
            league_name: String::new(),
            league_slug: String::new(),
            is_loan: false,
            transfer_fee: None,
            statistics: stats,
            joined_date: d(2025, 8, 1),
            departed_date: None,
            seq_id: 999,
        }
    }

    fn team(slug: &str) -> TeamInfo {
        TeamInfo {
            name: slug.to_string(),
            slug: slug.to_string(),
            reputation: 5_000,
            league_name: String::new(),
            league_slug: String::new(),
        }
    }

    /// A career walked backwards, each club named once.
    ///
    /// This is what the player's newspaper page reads to decide whose
    /// papers to look in. A transfer is reported twice — the buying
    /// club runs a signing, the selling club runs a departure — so a
    /// page built only from where he is now shows the reader half of
    /// his own move.
    #[test]
    fn career_team_slugs_walks_every_club_backwards_naming_each_once() {
        let mut hist = PlayerStatisticsHistory::new();
        hist.seed_initial_team(&team("cordoba"), d(2024, 8, 1), false);
        hist.record_loan(
            PlayerStatistics::default(),
            &team("cordoba"),
            &team("albacete"),
            0.0,
            d(2025, 1, 15),
        );
        hist.record_loan_return(
            PlayerStatistics::default(),
            &team("albacete"),
            &team("cordoba"),
            d(2025, 6, 30),
            LoanReturnCause::EndOfSpell,
        );
        hist.record_transfer(
            PlayerStatistics::default(),
            &team("cordoba"),
            &team("sevilla"),
            4_000_000.0,
            d(2025, 7, 10),
        );

        // Córdoba twice over — seeded, loaned out of, returned to and
        // finally sold by — is still one newsroom, and it sits where
        // its original row sat: the return re-used that row rather than
        // opening a new one, because he had not played for them since
        // the loan started. The page reads all three papers either way;
        // what matters here is that none is missing and none is twice.
        assert_eq!(
            hist.career_team_slugs(),
            vec!["sevilla", "albacete", "cordoba"]
        );
    }

    /// A season worth freezing — a 0-app row is subject to the carry rules
    /// and may not land in the frozen history at all.
    fn season_apps() -> PlayerStatistics {
        PlayerStatistics {
            played: 25,
            goals: 4,
            ..PlayerStatistics::default()
        }
    }

    /// A world-generation seed is not a career. Every player is stamped
    /// with a current-season row at whichever club he was found at, so if
    /// that row counted as evidence of a one-club career, the entire
    /// population would read as club servants on the opening day.
    #[test]
    fn only_ever_at_current_club_rejects_a_bare_generation_seed() {
        let mut hist = PlayerStatisticsHistory::new();
        hist.seed_initial_team(&team("spartak-moscow"), d(2026, 8, 1), false);
        assert!(!hist.only_ever_at_current_club());
    }

    #[test]
    fn only_ever_at_current_club_accepts_seasons_served_here() {
        let mut hist = PlayerStatisticsHistory::new();
        hist.seed_initial_team(&team("juventus"), d(2024, 8, 1), false);
        hist.record_season_end(
            Season::new(2024),
            season_apps(),
            &team("juventus"),
            false,
            None,
        );
        assert!(hist.only_ever_at_current_club());
    }

    /// A season served somewhere else is the whole point of the test —
    /// he has been here since the move, not since his debut.
    #[test]
    fn only_ever_at_current_club_rejects_a_career_that_names_another_club() {
        let mut hist = PlayerStatisticsHistory::new();
        hist.seed_initial_team(&team("ajax"), d(2024, 8, 1), false);
        hist.record_season_end(Season::new(2024), season_apps(), &team("ajax"), false, None);
        hist.record_transfer(
            season_apps(),
            &team("ajax"),
            &team("juventus"),
            10_000_000.0,
            d(2025, 7, 10),
        );
        hist.record_season_end(
            Season::new(2025),
            season_apps(),
            &team("juventus"),
            false,
            Some(d(2025, 7, 10)),
        );
        assert!(!hist.only_ever_at_current_club());
    }

    /// A year out on loan does not end a club servant's spell.
    #[test]
    fn only_ever_at_current_club_looks_past_a_loan_out() {
        let mut hist = PlayerStatisticsHistory::new();
        hist.seed_initial_team(&team("juventus"), d(2023, 8, 1), false);
        hist.record_season_end(
            Season::new(2023),
            season_apps(),
            &team("juventus"),
            false,
            None,
        );
        hist.record_loan(
            season_apps(),
            &team("juventus"),
            &team("frosinone"),
            0.0,
            d(2024, 8, 1),
        );
        hist.record_season_end(
            Season::new(2024),
            season_apps(),
            &team("frosinone"),
            true,
            None,
        );
        hist.record_loan_return(
            season_apps(),
            &team("frosinone"),
            &team("juventus"),
            d(2025, 6, 30),
            LoanReturnCause::EndOfSpell,
        );
        assert!(hist.only_ever_at_current_club());
    }

    /// Nowhere to look is not a crash — it is a reader with an empty
    /// shelf, which is what a newly generated player has.
    #[test]
    fn career_team_slugs_is_empty_for_a_player_who_has_played_nowhere() {
        assert!(
            PlayerStatisticsHistory::new()
                .career_team_slugs()
                .is_empty()
        );
    }

    #[test]
    fn club_career_apps_sums_history_at_current_club_plus_live() {
        // Player has 80 historical apps at "juventus" (split across two
        // earlier seasons) plus 20 live apps this season at the same
        // club. Helper should report 100 — exactly the threshold a
        // 100-app clause would trigger on.
        let mut hist = PlayerStatisticsHistory::from_items(vec![
            frozen(2023, "juventus", 30, 5),
            frozen(2024, "juventus", 40, 5),
        ]);
        hist.current.push(current("juventus", 0));
        let apps = hist.current_club_career_apps(20, 0);
        assert_eq!(apps, 35 + 45 + 20);
    }

    #[test]
    fn club_career_apps_excludes_other_clubs() {
        // Apps at other clubs (a previous spell at "torino") must NOT
        // count toward "career apps at the CURRENT club".
        let mut hist = PlayerStatisticsHistory::from_items(vec![
            frozen(2022, "torino", 60, 0),
            frozen(2023, "juventus", 25, 5),
        ]);
        hist.current.push(current("juventus", 0));
        let apps = hist.current_club_career_apps(10, 0);
        // 30 (Juventus historical) + 10 (live) = 40 — Torino's 60 ignored.
        assert_eq!(apps, 30 + 10);
    }

    #[test]
    fn club_career_apps_falls_back_to_live_only_with_no_active_spell() {
        // Edge case: empty current vec (mid-transfer). Helper falls back
        // to live stats only so we don't crash and don't claim apps
        // never logged.
        let hist = PlayerStatisticsHistory::new();
        let apps = hist.current_club_career_apps(5, 2);
        assert_eq!(apps, 7);
    }

    /// Source-aware free-agent gate prerequisite: the helper must prefer
    /// the freshest current-spell rep so a just-released prospect's last
    /// club still anchors the dream-move gate.
    #[test]
    fn last_known_senior_team_reputation_prefers_current_over_items() {
        let mut hist = PlayerStatisticsHistory::from_items(vec![frozen(2024, "small", 10, 0)]);
        // Newest entry by seq_id, with `team_reputation` tagged to the
        // freshest club — overrides the older 5000-rep historical row.
        hist.current.push(CurrentSeasonEntry {
            team_name: "small".to_string(),
            team_slug: "small".to_string(),
            team_reputation: 1_500,
            league_name: String::new(),
            league_slug: String::new(),
            is_loan: false,
            transfer_fee: None,
            statistics: PlayerStatistics::default(),
            joined_date: d(2025, 8, 1),
            departed_date: Some(d(2026, 5, 31)),
            seq_id: 5,
        });
        assert_eq!(hist.last_known_senior_team_reputation(), Some(1_500));
    }

    /// Falls back to frozen items when the player has no current-season
    /// rows yet (typical of free agents loaded with only prior seasons
    /// on record).
    #[test]
    fn last_known_senior_team_reputation_falls_back_to_items() {
        let hist = PlayerStatisticsHistory::from_items(vec![
            frozen(2023, "early", 5, 0),
            frozen(2024, "late", 12, 0),
        ]);
        assert!(hist.last_known_senior_team_reputation().is_some());
    }

    /// Empty history → no source anchor; the caller fails closed.
    #[test]
    fn last_known_senior_team_reputation_is_none_for_empty_history() {
        let hist = PlayerStatisticsHistory::new();
        assert_eq!(hist.last_known_senior_team_reputation(), None);
    }

    #[test]
    fn view_items_labels_active_entry_with_current_game_date_season() {
        // Repro for: player history page shows the latest row stuck on a
        // past season (e.g. "2026/27") even though the game date is well
        // into a later season ("2027/28"). This happens when the next
        // season-end snapshot has been delayed for that league, so the
        // current-season entry's `joined_date` is still anchored to the
        // previous season's start. The view must label the active row
        // using today's game date, not the stale joined_date.
        let mut hist = PlayerStatisticsHistory::from_items(vec![
            frozen(2025, "spartak", 28, 0),
            frozen(2026, "spartak", 30, 0),
        ]);
        // Stale current entry: joined_date is from the 2026/27 season
        // start — the next snapshot never re-seeded it.
        hist.current.push(CurrentSeasonEntry {
            team_name: "spartak".to_string(),
            team_slug: "spartak".to_string(),
            team_reputation: 5_000,
            league_name: String::new(),
            league_slug: String::new(),
            is_loan: false,
            transfer_fee: None,
            statistics: PlayerStatistics::default(),
            joined_date: d(2026, 8, 1),
            departed_date: None,
            seq_id: 99,
        });

        let live = PlayerStatistics {
            played: 18,
            ..Default::default()
        };

        let view = hist.view_items(Some(&live), d(2028, 5, 14));

        // Frozen rows kept as-is; the active row must surface as 2027/28
        // (the season containing today's date), not duplicate 2026/27.
        assert!(
            view.iter()
                .any(|i| i.season.start_year == 2027 && i.team_slug == "spartak"),
            "expected a 2027/28 spartak row reflecting current game date,\
             got seasons: {:?}",
            view.iter().map(|i| i.season.start_year).collect::<Vec<_>>()
        );
        let active_row = view
            .iter()
            .find(|i| i.season.start_year == 2027 && i.team_slug == "spartak")
            .unwrap();
        assert_eq!(active_row.statistics.played, 18);
        // Frozen 2026/27 row must remain untouched (single row, original 30 apps).
        let frozen_2026: Vec<_> = view
            .iter()
            .filter(|i| i.season.start_year == 2026 && i.team_slug == "spartak")
            .collect();
        assert_eq!(frozen_2026.len(), 1);
        assert_eq!(frozen_2026[0].statistics.played, 30);
    }

    #[test]
    fn view_items_keeps_departed_entry_in_its_own_season() {
        // A mid-season transfer leaves a *departed* current entry behind
        // (e.g. spartak → cska in April 2028). The departed row must keep
        // its joined_date season label, not adopt today's season —
        // otherwise both spells would collapse into one row.
        let mut hist = PlayerStatisticsHistory::from_items(vec![frozen(2025, "spartak", 28, 0)]);

        let spartak_stats = PlayerStatistics {
            played: 22,
            ..Default::default()
        };
        hist.current.push(CurrentSeasonEntry {
            team_name: "spartak".to_string(),
            team_slug: "spartak".to_string(),
            team_reputation: 5_000,
            league_name: String::new(),
            league_slug: String::new(),
            is_loan: false,
            transfer_fee: None,
            statistics: spartak_stats,
            joined_date: d(2026, 8, 1),
            departed_date: Some(d(2027, 4, 1)),
            seq_id: 10,
        });
        hist.current.push(CurrentSeasonEntry {
            team_name: "cska".to_string(),
            team_slug: "cska".to_string(),
            team_reputation: 5_000,
            league_name: String::new(),
            league_slug: String::new(),
            is_loan: false,
            transfer_fee: Some(1_000_000.0),
            statistics: PlayerStatistics::default(),
            joined_date: d(2027, 4, 1),
            departed_date: None,
            seq_id: 11,
        });

        let live = PlayerStatistics {
            played: 5,
            ..Default::default()
        };
        let view = hist.view_items(Some(&live), d(2028, 5, 14));

        let spartak_row = view
            .iter()
            .find(|i| i.team_slug == "spartak" && i.seq_id == 10)
            .unwrap();
        assert_eq!(spartak_row.season.start_year, 2026);
        assert_eq!(spartak_row.statistics.played, 22);

        let cska_row = view.iter().find(|i| i.team_slug == "cska").unwrap();
        assert_eq!(cska_row.season.start_year, 2027);
        assert_eq!(cska_row.statistics.played, 5);
    }

    #[test]
    fn duplicate_season_guard_merges_dominated_current_loan_stats() {
        let frozen_stats = PlayerStatistics {
            played: 0,
            ..Default::default()
        };

        let mut hist = PlayerStatisticsHistory::from_items(vec![PlayerStatisticsHistoryItem {
            season: Season::new(2026),
            team_name: "zabbar".to_string(),
            team_slug: "zabbar".to_string(),
            team_reputation: 5_000,
            league_name: String::new(),
            league_slug: String::new(),
            is_loan: true,
            transfer_fee: Some(0.0),
            statistics: frozen_stats,
            seq_id: 1,
        }]);

        let current_stats = PlayerStatistics {
            played: 12,
            ..Default::default()
        };
        hist.current.push(CurrentSeasonEntry {
            team_name: "zabbar".to_string(),
            team_slug: "zabbar".to_string(),
            team_reputation: 5_000,
            league_name: String::new(),
            league_slug: String::new(),
            is_loan: true,
            transfer_fee: Some(0.0),
            statistics: current_stats,
            joined_date: d(2026, 9, 1),
            departed_date: Some(d(2027, 5, 31)),
            seq_id: 2,
        });

        hist.record_season_end(
            Season::new(2026),
            PlayerStatistics::default(),
            &team("zabbar"),
            true,
            None,
        );

        let loan_row = hist
            .items
            .iter()
            .find(|i| i.season.start_year == 2026 && i.team_slug == "zabbar" && i.is_loan)
            .unwrap();
        assert_eq!(loan_row.statistics.played, 12);
    }

    #[test]
    fn summer_window_loan_does_not_freeze_phantom_row_in_prior_season() {
        // User-reported repro (Ruslan Pichienko): a 7 July loan to Dinamo
        // Vologda — created in the summer window that `Season::from_date`
        // attributes to the just-ended 2026/27 season — was frozen as a
        // 0-app "2026/27 Dinamo Vologda" row even though every match is
        // played in 2027/28. A still-active loan covering under 30% of the
        // closing season must be carried into the next season, not frozen
        // as an empty placeholder here.
        let mut hist = PlayerStatisticsHistory::new();
        hist.current.push(CurrentSeasonEntry {
            team_name: "Dinamo Vologda".to_string(),
            team_slug: "dinamo-vologda".to_string(),
            team_reputation: 100,
            league_name: "Second Division B2".to_string(),
            league_slug: "second-division-b2".to_string(),
            is_loan: true,
            transfer_fee: Some(0.0),
            statistics: PlayerStatistics::default(),
            // Summer window: from_date(2027-07-07) == 2026/27, but the
            // season ended 2027-05-31, so the spell covers 0% of it.
            joined_date: d(2027, 7, 7),
            departed_date: None,
            seq_id: 5,
        });

        let vologda = TeamInfo {
            name: "Dinamo Vologda".to_string(),
            slug: "dinamo-vologda".to_string(),
            reputation: 100,
            league_name: "Second Division B2".to_string(),
            league_slug: "second-division-b2".to_string(),
        };
        hist.record_season_end(
            Season::new(2026),
            PlayerStatistics::default(),
            &vologda,
            true,
            Some(d(2027, 7, 7)),
        );

        // No 0-app 2026/27 Vologda row in the canonical ledger (the source
        // the History projection reads)...
        assert!(
            !hist.season_ledger.iter().any(|e| {
                e.season_start_year == 2026
                    && e.team_slug == "dinamo-vologda"
                    && e.competition_kind == PlayerStatCompetitionKind::League
            }),
            "summer-window loan must not freeze a 2026/27 ledger row"
        );
        // ...nor in the legacy frozen items.
        assert!(
            !hist
                .items
                .iter()
                .any(|i| i.season.start_year == 2026 && i.team_slug == "dinamo-vologda"),
            "summer-window loan must not freeze a 2026/27 items row"
        );
        // The loan is carried into the next season as an active spell —
        // with its fee preserved — so its 2027/28 games are recorded where
        // they're actually played.
        assert!(
            hist.current.iter().any(|e| {
                e.team_slug == "dinamo-vologda"
                    && e.is_loan
                    && e.departed_date.is_none()
                    && e.transfer_fee == Some(0.0)
            }),
            "the loan must continue as an active spell (fee carried) for the next season"
        );
    }

    #[test]
    fn summer_window_transfer_carries_to_next_season_with_fee() {
        // Generalization of the summer-window rule to PERMANENT transfers:
        // a 7 July transfer (fee €5M) lands in the just-ended 2026/27
        // season window but is played in 2027/28. It must not freeze a
        // 0-app 2026/27 row, and the fee must travel to the next season.
        let mut hist = PlayerStatisticsHistory::new();
        hist.current.push(CurrentSeasonEntry {
            team_name: "Zenit".to_string(),
            team_slug: "zenit".to_string(),
            team_reputation: 9_000,
            league_name: "Russian Premier League".to_string(),
            league_slug: "russian-premier-league".to_string(),
            is_loan: false,
            transfer_fee: Some(5_000_000.0),
            statistics: PlayerStatistics::default(),
            joined_date: d(2027, 7, 7),
            departed_date: None,
            seq_id: 7,
        });

        let zenit = TeamInfo {
            name: "Zenit".to_string(),
            slug: "zenit".to_string(),
            reputation: 9_000,
            league_name: "Russian Premier League".to_string(),
            league_slug: "russian-premier-league".to_string(),
        };
        hist.record_season_end(
            Season::new(2026),
            PlayerStatistics::default(),
            &zenit,
            false,
            Some(d(2027, 7, 7)),
        );

        assert!(
            !hist
                .season_ledger
                .iter()
                .any(|e| { e.season_start_year == 2026 && e.team_slug == "zenit" })
                && !hist
                    .items
                    .iter()
                    .any(|i| { i.season.start_year == 2026 && i.team_slug == "zenit" }),
            "summer-window transfer must not freeze a 2026/27 phantom row"
        );
        assert!(
            hist.current.iter().any(|e| {
                e.team_slug == "zenit"
                    && !e.is_loan
                    && e.departed_date.is_none()
                    && e.transfer_fee == Some(5_000_000.0)
            }),
            "the transfer (fee €5M) must continue into the next season"
        );
    }

    #[test]
    fn season_start_signing_with_zero_apps_is_not_carried_forward() {
        // Guard: a signing DURING the season (here the season start) that
        // simply never featured is NOT an off-season move — it must still
        // freeze its 0-app row in the season the player actually belonged
        // to the club, even with a fee. Only June/July off-season moves
        // (joined after the matches ended, before the next season) carry.
        let mut hist = PlayerStatisticsHistory::new();
        hist.current.push(CurrentSeasonEntry {
            team_name: "Khimki".to_string(),
            team_slug: "khimki".to_string(),
            team_reputation: 1_000,
            league_name: "First League".to_string(),
            league_slug: "first-league".to_string(),
            is_loan: true,
            transfer_fee: Some(0.0),
            statistics: PlayerStatistics::default(),
            joined_date: d(2026, 8, 5),
            departed_date: None,
            seq_id: 9,
        });

        let khimki = TeamInfo {
            name: "Khimki".to_string(),
            slug: "khimki".to_string(),
            reputation: 1_000,
            league_name: "First League".to_string(),
            league_slug: "first-league".to_string(),
        };
        hist.record_season_end(
            Season::new(2026),
            PlayerStatistics::default(),
            &khimki,
            true,
            None,
        );

        assert!(
            hist.season_ledger.iter().any(|e| {
                e.season_start_year == 2026
                    && e.team_slug == "khimki"
                    && e.competition_kind == PlayerStatCompetitionKind::League
            }),
            "a season-start 0-app signing must still freeze its current-season row"
        );
    }

    #[test]
    fn end_of_season_loan_with_zero_apps_carries_to_next_season() {
        // User-reported repro: a manual free loan to Bari on 30 May 2027 —
        // a single day before the 2026/27 season ends — produced a 0-app
        // 2026/27 Bari phantom alongside the 2027/28 loan. A loan begun
        // that late never featured, so it belongs to the next season; the
        // parent (Juventus) row for the season is untouched.
        let mut hist = PlayerStatisticsHistory::new();
        hist.current.push(CurrentSeasonEntry {
            team_name: "Juventus".to_string(),
            team_slug: "juventus".to_string(),
            team_reputation: 9_000,
            league_name: "Serie A".to_string(),
            league_slug: "serie-a".to_string(),
            is_loan: false,
            transfer_fee: None,
            statistics: PlayerStatistics::default(),
            joined_date: d(2026, 8, 1),
            departed_date: Some(d(2027, 5, 30)),
            seq_id: 1,
        });
        hist.current.push(CurrentSeasonEntry {
            team_name: "Bari".to_string(),
            team_slug: "bari".to_string(),
            team_reputation: 2_000,
            league_name: "Serie B".to_string(),
            league_slug: "serie-b".to_string(),
            is_loan: true,
            transfer_fee: Some(0.0),
            statistics: PlayerStatistics::default(),
            joined_date: d(2027, 5, 30),
            departed_date: None,
            seq_id: 2,
        });

        let bari = TeamInfo {
            name: "Bari".to_string(),
            slug: "bari".to_string(),
            reputation: 2_000,
            league_name: "Serie B".to_string(),
            league_slug: "serie-b".to_string(),
        };
        hist.record_season_end(
            Season::new(2026),
            PlayerStatistics::default(),
            &bari,
            true,
            Some(d(2027, 5, 30)),
        );

        assert!(
            !hist
                .season_ledger
                .iter()
                .any(|e| { e.season_start_year == 2026 && e.team_slug == "bari" })
                && !hist
                    .items
                    .iter()
                    .any(|i| { i.season.start_year == 2026 && i.team_slug == "bari" }),
            "an end-of-season 0-app loan must not freeze a phantom prior-season row"
        );
        assert!(
            hist.season_ledger
                .iter()
                .any(|e| { e.season_start_year == 2026 && e.team_slug == "juventus" })
                || hist
                    .items
                    .iter()
                    .any(|i| { i.season.start_year == 2026 && i.team_slug == "juventus" }),
            "the parent club's season row is unaffected"
        );
        assert!(
            hist.current.iter().any(|e| {
                e.team_slug == "bari"
                    && e.is_loan
                    && e.departed_date.is_none()
                    && e.transfer_fee == Some(0.0)
            }),
            "the loan continues into the next season (fee carried)"
        );
    }

    // ─────────────────────────────────────────────────────────────────
    // User-reported bug coverage:
    //   "I have a player with duplicated statistics in same season."
    //   Player bounced Main ↔ U21 with the squad rebalance pipeline,
    //   producing more than one Main row inside the same season because
    //   `record_intra_club_move` always pushed a fresh entry on a
    //   non-senior → senior promotion. The fix reactivates the
    //   pre-existing senior entry instead, AND collapses leftover
    //   duplicates at season end.
    // ─────────────────────────────────────────────────────────────────

    fn season_team(slug: &str) -> TeamInfo {
        TeamInfo {
            name: slug.to_string(),
            slug: slug.to_string(),
            reputation: 5_000,
            league_name: "League".to_string(),
            league_slug: "league".to_string(),
        }
    }

    #[test]
    fn intra_club_promotion_reuses_existing_senior_row() {
        // Player demoted Main → U21, then promoted U21 → Main inside
        // one season must not end up with two Main rows.
        let mut hist = PlayerStatisticsHistory::new();
        let main = season_team("napoli");
        let u21 = season_team("napoli-u21");

        // Seed Main entry as if the player started the season there.
        hist.seed_initial_team(&main, d(2025, 8, 1), false);

        // Pre-demotion stats accumulated at Main.
        let pre_demotion = PlayerStatistics {
            played: 10,
            goals: 2,
            ..Default::default()
        };

        // Mid-season demotion to U21 (from_senior=true, to_senior=false).
        hist.record_intra_club_move(
            pre_demotion,
            &main,
            &u21,
            true,
            false,
            false,
            d(2025, 12, 15),
        );

        // Plays at U21 — those stats are intentionally not tracked.
        // Mid-season promotion back to Main.
        hist.record_intra_club_move(
            PlayerStatistics::default(),
            &u21,
            &main,
            false,
            true,
            false,
            d(2026, 2, 1),
        );

        // The bounce no longer reactivates the old entry: the first
        // Main spell stays a DEPARTED entry holding its 10 apps, and a
        // FRESH active Main entry (snapshot 0) is opened on return. The
        // projection groups them back into one row and the season-end
        // drain merges them — so each spell's stats stay attributable
        // and the active spell can read the live counter authoritatively
        // without merging a snapshot.
        let main_entries: Vec<&CurrentSeasonEntry> = hist
            .current
            .iter()
            .filter(|e| e.team_slug == "napoli" && !e.is_loan)
            .collect();
        // Exactly one ACTIVE Main entry (the reopened spell).
        let active: Vec<_> = main_entries
            .iter()
            .filter(|e| e.departed_date.is_none())
            .collect();
        assert_eq!(
            active.len(),
            1,
            "expected exactly one active Main entry, got: {:?}",
            main_entries
                .iter()
                .map(|e| (e.joined_date, e.departed_date, e.statistics.played))
                .collect::<Vec<_>>()
        );
        assert_eq!(
            active[0].statistics.played, 0,
            "the reopened active spell starts empty so live is authoritative"
        );
        // The first spell's 10 apps survive as a departed entry.
        let total_main_apps: u16 = main_entries.iter().map(|e| e.statistics.played).sum();
        assert_eq!(
            total_main_apps, 10,
            "first-spell stats must survive the bounce as a departed entry"
        );
    }

    #[test]
    fn season_end_after_main_u21_main_bounce_emits_single_main_row() {
        // The end-to-end repro of the user's report. The fix must
        // produce exactly one Main row for the season once stats are
        // frozen, with the combined apps from both spells.
        let mut hist = PlayerStatisticsHistory::new();
        let main = season_team("napoli");
        let u21 = season_team("napoli-u21");

        hist.seed_initial_team(&main, d(2025, 8, 1), false);

        // First Main spell: 10 apps.
        let spell_one = PlayerStatistics {
            played: 10,
            ..Default::default()
        };
        hist.record_intra_club_move(spell_one, &main, &u21, true, false, false, d(2025, 12, 15));

        // Promotion back to Main, then more games (8 apps in spell two).
        hist.record_intra_club_move(
            PlayerStatistics::default(),
            &u21,
            &main,
            false,
            true,
            false,
            d(2026, 2, 1),
        );

        let spell_two = PlayerStatistics {
            played: 8,
            ..Default::default()
        };
        hist.record_season_end(Season::new(2025), spell_two, &main, false, None);

        let main_rows_2025: Vec<&PlayerStatisticsHistoryItem> = hist
            .items
            .iter()
            .filter(|i| i.season.start_year == 2025 && i.team_slug == "napoli")
            .collect();
        assert_eq!(
            main_rows_2025.len(),
            1,
            "expected exactly one Main row for 2025/26, got {}",
            main_rows_2025.len()
        );
        assert_eq!(
            main_rows_2025[0].statistics.played, 18,
            "combined apps from both Main spells must add up"
        );
    }

    #[test]
    fn season_end_drops_zero_app_intra_club_spell_when_other_team_has_games() {
        // Main(10) → B(0) → Main(8): the empty B spell should be
        // collapsed at season end, leaving Main(18).
        let mut hist = PlayerStatisticsHistory::new();
        let main = season_team("ural");
        let b = season_team("ural-b");

        hist.seed_initial_team(&main, d(2025, 8, 1), false);

        let spell_one = PlayerStatistics {
            played: 10,
            ..Default::default()
        };
        hist.record_intra_club_move(spell_one, &main, &b, true, true, false, d(2025, 11, 1));

        // Player joined B but never played a match before going back.
        hist.record_intra_club_move(
            PlayerStatistics::default(),
            &b,
            &main,
            true,
            true,
            false,
            d(2025, 12, 1),
        );

        let spell_two = PlayerStatistics {
            played: 8,
            ..Default::default()
        };
        hist.record_season_end(Season::new(2025), spell_two, &main, false, None);

        let rows: Vec<&PlayerStatisticsHistoryItem> = hist
            .items
            .iter()
            .filter(|i| i.season.start_year == 2025)
            .collect();
        assert_eq!(rows.len(), 1, "B(0) row should be collapsed");
        assert_eq!(rows[0].team_slug, "ural");
        assert_eq!(rows[0].statistics.played, 18);
    }

    #[test]
    fn non_senior_only_season_emits_main_row_with_zero_games() {
        // A player who spent the season entirely on U21 still gets a
        // Main-team row (with 0 games) — the user's rule is that
        // non-owning team players always show a Main row each season,
        // even when they didn't play any senior games.
        let mut hist = PlayerStatisticsHistory::new();
        let main = season_team("napoli");

        // Seeder aliased the U21 player to Main on game start.
        hist.seed_initial_team(&main, d(2025, 8, 1), false);

        // Non-senior season-end path (driven by `Player::on_non_senior_season_end`):
        // empty current_stats, Main team_info.
        hist.record_season_end(
            Season::new(2025),
            PlayerStatistics::default(),
            &main,
            false,
            None,
        );

        let napoli_2025: Vec<&PlayerStatisticsHistoryItem> = hist
            .items
            .iter()
            .filter(|i| i.season.start_year == 2025 && i.team_slug == "napoli")
            .collect();
        assert_eq!(
            napoli_2025.len(),
            1,
            "U21-only player must still get a Main row for the season"
        );
        assert_eq!(napoli_2025[0].statistics.played, 0);
    }

    #[test]
    fn non_senior_season_end_flushes_departed_main_spell() {
        // Player started at Main, was demoted to U21 mid-season, and
        // ends the season on U21. The Main spell is frozen into career
        // history with the games from the pre-demotion spell; the U21
        // spell does not appear under its own slug.
        let mut hist = PlayerStatisticsHistory::new();
        let main = season_team("zenit");

        hist.seed_initial_team(&main, d(2025, 8, 1), false);

        // Stats from the Main spell get committed via the intra-club
        // move (from_senior=true).
        let main_stats = PlayerStatistics {
            played: 14,
            goals: 4,
            ..Default::default()
        };
        hist.record_intra_club_move(
            main_stats,
            &main,
            &season_team("zenit-u21"),
            true,
            false,
            false,
            d(2025, 12, 15),
        );

        // Player is now on U21. Season ends through the non-senior
        // path: empty stats, Main team_info.
        hist.record_season_end(
            Season::new(2025),
            PlayerStatistics::default(),
            &main,
            false,
            None,
        );

        // Exactly the Main row survives — no U21 row, no duplicate.
        let zenit_rows: Vec<&PlayerStatisticsHistoryItem> = hist
            .items
            .iter()
            .filter(|i| i.season.start_year == 2025 && i.team_slug == "zenit")
            .collect();
        assert_eq!(zenit_rows.len(), 1);
        assert_eq!(zenit_rows[0].statistics.played, 14);
        assert_eq!(zenit_rows[0].statistics.goals, 4);
    }

    #[test]
    fn consecutive_non_senior_seasons_preserve_main_row_each_year() {
        // User-reported bug: a U18 player with no senior callups loses
        // his Main row for every season after the first. The very first
        // season-end keeps the seed entry under the `is_initial_record`
        // gate, but every subsequent zero-game season-end row is wiped
        // out by the merge step because it isn't the career-first row.
        //
        // Expected behaviour: every season the player exists at the club
        // produces a Main row, even when they never break into the senior
        // squad. The third season here has a single senior callup to
        // confirm the path that actually records games still works.
        let mut hist = PlayerStatisticsHistory::new();
        let main = season_team("spartak");

        hist.seed_initial_team(&main, d(2025, 8, 1), false);

        // 2025/26 — U18 only, no senior callups.
        hist.record_season_end(
            Season::new(2025),
            PlayerStatistics::default(),
            &main,
            false,
            None,
        );

        // 2026/27 — U18 only again, no senior callups.
        hist.record_season_end(
            Season::new(2026),
            PlayerStatistics::default(),
            &main,
            false,
            None,
        );

        // 2027/28 — one senior callup (6 apps).
        let callups = PlayerStatistics {
            played: 6,
            ..Default::default()
        };
        hist.record_season_end(Season::new(2027), callups, &main, false, None);

        let main_rows: Vec<&PlayerStatisticsHistoryItem> = hist
            .items
            .iter()
            .filter(|i| i.team_slug == "spartak")
            .collect();
        assert_eq!(
            main_rows.len(),
            3,
            "every consecutive non-senior season must keep its Main row, got seasons: {:?}",
            main_rows
                .iter()
                .map(|i| i.season.start_year)
                .collect::<Vec<_>>()
        );
        let row_2026 = hist
            .items
            .iter()
            .find(|i| i.season.start_year == 2026 && i.team_slug == "spartak")
            .expect("2026/27 Main row must survive");
        assert_eq!(row_2026.statistics.played, 0);
    }

    #[test]
    fn skipped_season_snapshot_does_not_collapse_rows() {
        // Repro hypothesis for the user's "missing 2026/27" report:
        // the regular season-end snapshot for 2026/27 doesn't fire
        // (e.g. because the country's leagues happened to have no rows
        // with played > 0 on the schedule-regen day, or some other gate
        // dropped `new_season_started` for the year). The next year's
        // snapshot then drains the seed entry that was meant for
        // 2026/27 and stamps it under 2027/28's label, leaving the
        // career table missing the middle season entirely.
        let mut hist = PlayerStatisticsHistory::new();
        let main = season_team("spartak");
        hist.seed_initial_team(&main, d(2025, 8, 1), false);

        // 2025/26 ended normally.
        hist.record_season_end(
            Season::new(2025),
            PlayerStatistics::default(),
            &main,
            false,
            None,
        );
        // 2026/27: NO snapshot fires (skipped year).
        // 2027/28 ends — snapshot finally fires for that year.
        hist.record_season_end(
            Season::new(2027),
            PlayerStatistics::default(),
            &main,
            false,
            None,
        );

        let years: Vec<u16> = hist
            .items
            .iter()
            .filter(|i| i.team_slug == "spartak")
            .map(|i| i.season.start_year)
            .collect();
        assert!(
            years.contains(&2025) && years.contains(&2026) && years.contains(&2027),
            "skipping a snapshot must not collapse the missed season; got: {:?}",
            years
        );
    }

    #[test]
    fn youth_to_main_promotion_via_history_layer_does_not_lose_stats() {
        // History-layer guard: `record_intra_club_move` with
        // `from_senior=false` historically passed `old_stats` to the
        // function and then ignored them — neither the from nor the
        // to branch wrote them anywhere. Callers must therefore avoid
        // handing over stats they care about preserving. This test
        // pins down that contract: passing default() into a
        // non-senior-to-senior move is harmless, and the existing
        // Main-aliased seed is reactivated for the player to
        // continue accumulating into.
        let mut hist = PlayerStatisticsHistory::new();
        let main = season_team("spartak");
        let u21 = season_team("spartak-u21");
        hist.seed_initial_team(&main, d(2025, 8, 1), false);

        // No stats handed over (the Player-layer fix in
        // `on_intra_club_move` skips the mem::take when the from
        // side is non-senior; player.statistics keeps the callup
        // games for the next season-end drain).
        hist.record_intra_club_move(
            PlayerStatistics::default(),
            &u21,
            &main,
            false,
            true,
            false,
            d(2025, 11, 15),
        );

        let main_entries: Vec<&CurrentSeasonEntry> = hist
            .current
            .iter()
            .filter(|e| e.team_slug == "spartak" && !e.is_loan)
            .collect();
        assert_eq!(
            main_entries.len(),
            1,
            "exactly one Main entry must be active after promotion, got {:?}",
            main_entries
                .iter()
                .map(|e| (e.team_slug.clone(), e.departed_date))
                .collect::<Vec<_>>()
        );
        assert!(
            main_entries[0].departed_date.is_none(),
            "the Main entry must be active so subsequent senior games \
             accumulate against it"
        );
    }

    #[test]
    fn multi_year_skipped_snapshot_fills_every_gap_year() {
        // Defensive case: if MORE than one snapshot is skipped in a
        // row, the flush still recovers one row per missed year via
        // the gap-fill so the career table stays unbroken even after
        // multiple successive failures of the season-end trigger.
        let mut hist = PlayerStatisticsHistory::new();
        let main = season_team("spartak");
        hist.seed_initial_team(&main, d(2025, 8, 1), false);

        hist.record_season_end(
            Season::new(2025),
            PlayerStatistics::default(),
            &main,
            false,
            None,
        );

        // 2026/27, 2027/28 BOTH skipped — snapshot finally fires for
        // 2028/29.
        hist.record_season_end(
            Season::new(2028),
            PlayerStatistics::default(),
            &main,
            false,
            None,
        );

        let years: Vec<u16> = {
            let mut v: Vec<u16> = hist
                .items
                .iter()
                .filter(|i| i.team_slug == "spartak" && !i.is_loan)
                .map(|i| i.season.start_year)
                .collect();
            v.sort();
            v.dedup();
            v
        };
        assert_eq!(
            years,
            vec![2025, 2026, 2027, 2028],
            "every season between the last recorded year and the snapshot \
             must have a Main row, got: {:?}",
            years
        );
    }

    #[test]
    fn multi_league_country_repeated_snapshots_keep_every_season_row() {
        // Real-game repro: a country with several leagues whose seasons
        // start on staggered days (e.g. Premier League Aug 1, second
        // division Aug 5, youth league Aug 10) triggers
        // `snapshot_player_season_statistics` THREE times across that
        // window — every league that flips into a new season fires the
        // country-wide snapshot. For a U21 player, each fire calls
        // `record_season_end` for the same `ended_season`. The first
        // call drains via the regular path; the next two hit the
        // duplicate-season guard branch.
        //
        // The user reports a 2026/27 row going missing after running the
        // sim through ~1.2 seasons. This test models the full sequence
        // for three consecutive seasons including the staggered re-fires
        // so any drop in the duplicate guard branch surfaces here.
        let mut hist = PlayerStatisticsHistory::new();
        let main = season_team("spartak");
        hist.seed_initial_team(&main, d(2025, 8, 1), false);

        let snapshot = |hist: &mut PlayerStatisticsHistory, ended_year: u16| {
            hist.record_season_end(
                Season::new(ended_year),
                PlayerStatistics::default(),
                &main,
                false,
                None,
            );
        };

        // End of 2025/26 — three staggered league snapshots.
        snapshot(&mut hist, 2025); // Premier League ticks first
        snapshot(&mut hist, 2025); // 2nd division
        snapshot(&mut hist, 2025); // youth premier league

        // End of 2026/27 — same staggered pattern.
        snapshot(&mut hist, 2026);
        snapshot(&mut hist, 2026);
        snapshot(&mut hist, 2026);

        // End of 2027/28 — same again.
        snapshot(&mut hist, 2027);
        snapshot(&mut hist, 2027);
        snapshot(&mut hist, 2027);

        let main_rows: Vec<&PlayerStatisticsHistoryItem> = hist
            .items
            .iter()
            .filter(|i| i.team_slug == "spartak")
            .collect();
        let years: Vec<u16> = main_rows.iter().map(|i| i.season.start_year).collect();
        assert!(
            years.contains(&2025) && years.contains(&2026) && years.contains(&2027),
            "every consecutive non-senior season must keep its Main row \
             across the multi-league snapshot pattern, got: {:?}",
            years
        );
        assert_eq!(
            main_rows.len(),
            3,
            "expected exactly 3 Main rows, got {}",
            main_rows.len()
        );
    }

    #[test]
    fn view_items_keeps_zero_game_row_for_middle_non_senior_season() {
        // View-time variant of the bug: a saved player history with three
        // Main rows (one with games, two with zero games) must keep all
        // three at render time. The legacy view merge dropped any 0-game
        // row that wasn't the career-first one.
        let games_only = PlayerStatistics {
            played: 6,
            ..Default::default()
        };
        let hist = PlayerStatisticsHistory::from_items(vec![
            PlayerStatisticsHistoryItem {
                season: Season::new(2025),
                team_name: "Spartak Moscow".to_string(),
                team_slug: "spartak".to_string(),
                team_reputation: 5_000,
                league_name: "Russian Premier League".to_string(),
                league_slug: "rpl".to_string(),
                is_loan: false,
                transfer_fee: None,
                statistics: PlayerStatistics::default(),
                seq_id: 0,
            },
            PlayerStatisticsHistoryItem {
                season: Season::new(2026),
                team_name: "Spartak Moscow".to_string(),
                team_slug: "spartak".to_string(),
                team_reputation: 5_000,
                league_name: "Russian Premier League".to_string(),
                league_slug: "rpl".to_string(),
                is_loan: false,
                transfer_fee: None,
                statistics: PlayerStatistics::default(),
                seq_id: 1,
            },
            PlayerStatisticsHistoryItem {
                season: Season::new(2027),
                team_name: "Spartak Moscow".to_string(),
                team_slug: "spartak".to_string(),
                team_reputation: 5_000,
                league_name: "Russian Premier League".to_string(),
                league_slug: "rpl".to_string(),
                is_loan: false,
                transfer_fee: None,
                statistics: games_only,
                seq_id: 2,
            },
        ]);

        let view = hist.view_items(None, d(2028, 1, 15));
        let seasons: Vec<u16> = view
            .iter()
            .filter(|i| i.team_slug == "spartak")
            .map(|i| i.season.start_year)
            .collect();
        assert!(
            seasons.contains(&2025) && seasons.contains(&2026) && seasons.contains(&2027),
            "view must keep every Main row across consecutive seasons, got: {:?}",
            seasons
        );
    }

    #[test]
    fn manual_transfer_keeps_original_team_when_it_is_the_only_record() {
        // User repro: fresh simulation, player manually transferred from
        // their starting club before playing a game. With only this one
        // record, the original club must survive alongside the new club —
        // not vanish because the new row carries a transfer fee.
        let mut hist = PlayerStatisticsHistory::new();
        let a = season_team("lokomotiv-moscow");
        let b = season_team("spartak-moscow");
        hist.seed_initial_team(&a, d(2026, 8, 1), false);

        // A manual transfer (Edit menu) records through the same
        // `record_transfer` a negotiated one does.
        hist.record_transfer(
            PlayerStatistics::default(),
            &a,
            &b,
            1_000_000.0,
            d(2026, 9, 1),
        );

        let view = hist.view_items(Some(&PlayerStatistics::default()), d(2026, 10, 1));
        assert!(
            view.iter().any(|i| i.team_slug == "lokomotiv-moscow"),
            "the original club must be kept as the player's sole prior record, got: {:?}",
            view.iter().map(|i| &i.team_slug).collect::<Vec<_>>()
        );
        assert!(
            view.iter().any(|i| i.team_slug == "spartak-moscow"),
            "the destination club must show too"
        );

        // And it survives the season-end freeze (so it doesn't vanish after
        // a rollover).
        hist.record_season_end(
            Season::new(2026),
            PlayerStatistics::default(),
            &b,
            false,
            None,
        );
        assert!(
            hist.items.iter().any(|i| i.team_slug == "lokomotiv-moscow"),
            "the original club must persist into frozen history"
        );
    }

    #[test]
    fn manual_transfer_drops_empty_origin_stub_when_other_records_exist() {
        // Contrast: a player with prior career history who is manually
        // transferred out of the current club before playing this season
        // should NOT keep an empty 0-game origin stub for the current
        // season — only the destination row (the user said that's fine
        // when other records are present).
        let prior = PlayerStatistics {
            played: 30,
            ..Default::default()
        };
        let mut hist = PlayerStatisticsHistory::from_items(vec![PlayerStatisticsHistoryItem {
            season: Season::new(2024),
            team_name: "CSKA Moscow".to_string(),
            team_slug: "cska-moscow".to_string(),
            team_reputation: 5_000,
            league_name: String::new(),
            league_slug: String::new(),
            is_loan: false,
            transfer_fee: None,
            statistics: prior,
            seq_id: 0,
        }]);
        let a = season_team("lokomotiv-moscow");
        let b = season_team("spartak-moscow");
        hist.seed_initial_team(&a, d(2026, 8, 1), false);
        hist.record_transfer(
            PlayerStatistics::default(),
            &a,
            &b,
            1_000_000.0,
            d(2026, 9, 1),
        );

        let view = hist.view_items(Some(&PlayerStatistics::default()), d(2026, 10, 1));
        // The empty current-season origin stub is dropped.
        assert!(
            !view
                .iter()
                .any(|i| i.season.start_year == 2026 && i.team_slug == "lokomotiv-moscow"),
            "empty origin stub should be dropped when prior records exist, got: {:?}",
            view.iter()
                .map(|i| (i.season.start_year, i.team_slug.clone()))
                .collect::<Vec<_>>()
        );
        // Destination and prior history remain.
        assert!(view.iter().any(|i| i.team_slug == "spartak-moscow"));
        assert!(view.iter().any(|i| i.team_slug == "cska-moscow"));
    }

    #[test]
    fn intra_club_move_drops_zero_game_transfer_in_row_and_carries_fee() {
        // User repro: a free signing joins the main team, plays 0 games,
        // and is moved to the "2" team. The main-team row must NOT linger
        // — only the team the player actually moved to should show — and
        // the "Free" join fee carries onto the 2-team row so the signing
        // record survives.
        let mut hist = PlayerStatisticsHistory::new();
        let main = season_team("spartak-moscow");
        let second = season_team("spartak-moscow-2");

        // Free transfer into the main team: 0-game current entry with a fee.
        hist.push_new_entry(
            &main,
            PlayerStatistics::default(),
            false,
            Some(0.0),
            d(2026, 7, 1),
        );

        // Moved to the "2" team without playing for the main team.
        hist.record_intra_club_move(
            PlayerStatistics::default(),
            &main,
            &second,
            true,
            true,
            false,
            d(2026, 9, 1),
        );

        // No main-team row survives — it was a pass-through stop.
        assert!(
            !hist.current.iter().any(|e| e.team_slug == "spartak-moscow"),
            "the 0-game main-team row must be dropped"
        );
        // The 2-team row is active and inherited the join fee.
        let second_entry = hist
            .current
            .iter()
            .find(|e| e.team_slug == "spartak-moscow-2")
            .expect("the 2-team spell must exist");
        assert!(
            second_entry.departed_date.is_none(),
            "2-team spell is active"
        );
        assert_eq!(
            second_entry.transfer_fee,
            Some(0.0),
            "join fee carries onto the destination row"
        );

        // And it renders in the history view.
        let view = hist.view_items(Some(&PlayerStatistics::default()), d(2026, 10, 1));
        assert!(view.iter().any(|i| i.team_slug == "spartak-moscow-2"));
        assert!(!view.iter().any(|i| i.team_slug == "spartak-moscow"));
    }

    #[test]
    fn intra_club_move_keeps_played_from_row() {
        // Contrast: when the player DID play for the main team before the
        // move, that row must be preserved (marked departed), not dropped.
        let mut hist = PlayerStatisticsHistory::new();
        let main = season_team("spartak-moscow");
        let second = season_team("spartak-moscow-2");
        hist.seed_initial_team(&main, d(2026, 8, 1), false);

        let played = PlayerStatistics {
            played: 6,
            ..Default::default()
        };
        hist.record_intra_club_move(played, &main, &second, true, true, false, d(2026, 11, 1));

        let main_entry = hist
            .current
            .iter()
            .find(|e| e.team_slug == "spartak-moscow")
            .expect("played main spell must be kept");
        assert_eq!(main_entry.statistics.played, 6);
        assert!(main_entry.departed_date.is_some(), "main spell is closed");
    }

    #[test]
    fn view_items_keeps_active_second_spell_over_zero_game_main_transfer_row() {
        // User repro: a player transfers INTO Spartak's main team (a free
        // transfer, so the Main current entry carries a fee), plays 0 games
        // for the main team, and is then moved to the "2" team. Before he
        // logs a Second-team game, the history must show the 2 team — not
        // the stale Main transfer row. The Main row's fee made it "content"
        // and the phantom-merge dropped the 0-game Second row; protecting
        // the active spell keeps it visible.
        let mut hist = PlayerStatisticsHistory::new();

        // Free transfer into the main team (fee = Some(0.0)), 0 games.
        hist.current.push(CurrentSeasonEntry {
            team_name: "Spartak Moscow".to_string(),
            team_slug: "spartak-moscow".to_string(),
            team_reputation: 5_000,
            league_name: "Premier League".to_string(),
            league_slug: "russian-premier-league".to_string(),
            is_loan: false,
            transfer_fee: Some(0.0),
            statistics: PlayerStatistics::default(),
            joined_date: d(2026, 7, 1),
            departed_date: Some(d(2026, 9, 1)),
            seq_id: 0,
        });
        // Moved to the "2" team — active spell, no games yet.
        hist.current.push(CurrentSeasonEntry {
            team_name: "Spartak Moscow 2".to_string(),
            team_slug: "spartak-moscow-2".to_string(),
            team_reputation: 1_000,
            league_name: "Second Division".to_string(),
            league_slug: "russian-second-division-b-group-2".to_string(),
            is_loan: false,
            transfer_fee: None,
            statistics: PlayerStatistics::default(),
            joined_date: d(2026, 9, 1),
            departed_date: None,
            seq_id: 1,
        });

        let view = hist.view_items(Some(&PlayerStatistics::default()), d(2026, 10, 1));

        assert!(
            view.iter().any(|i| i.team_slug == "spartak-moscow-2"),
            "the active 2-team spell must be shown even at 0 games, got: {:?}",
            view.iter().map(|i| &i.team_slug).collect::<Vec<_>>()
        );
    }

    #[test]
    fn view_items_collapses_legacy_duplicate_main_rows() {
        // Older saves carry phantom duplicate rows from the pre-fix
        // aliasing. The view-time merge collapses them at render so
        // existing player pages render cleanly without a data
        // migration.
        let frozen_a = PlayerStatistics {
            played: 12,
            ..Default::default()
        };
        let frozen_b = PlayerStatistics {
            played: 6,
            ..Default::default()
        };

        let hist = PlayerStatisticsHistory::from_items(vec![
            PlayerStatisticsHistoryItem {
                season: Season::new(2025),
                team_name: "Spartak Moscow".to_string(),
                team_slug: "spartak".to_string(),
                team_reputation: 5_000,
                league_name: "Russian Premier League".to_string(),
                league_slug: "rpl".to_string(),
                is_loan: false,
                transfer_fee: None,
                statistics: frozen_a,
                seq_id: 0,
            },
            PlayerStatisticsHistoryItem {
                season: Season::new(2025),
                team_name: "Spartak Moscow".to_string(),
                team_slug: "spartak".to_string(),
                team_reputation: 5_000,
                league_name: "Russian Premier League".to_string(),
                league_slug: "rpl".to_string(),
                is_loan: false,
                transfer_fee: None,
                statistics: frozen_b,
                seq_id: 1,
            },
        ]);

        let view = hist.view_items(None, d(2026, 1, 15));
        let spartak_2025: Vec<_> = view
            .iter()
            .filter(|i| i.season.start_year == 2025 && i.team_slug == "spartak")
            .collect();
        assert_eq!(
            spartak_2025.len(),
            1,
            "view must collapse legacy duplicate rows"
        );
        assert_eq!(spartak_2025[0].statistics.played, 18);
    }
}

#[cfg(test)]
mod continental_tests {
    use super::*;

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

    fn team(slug: &str) -> TeamInfo {
        TeamInfo {
            name: slug.to_string(),
            slug: slug.to_string(),
            reputation: 5_000,
            league_name: String::new(),
            league_slug: String::new(),
        }
    }

    fn frozen(
        season_start: u16,
        slug: &str,
        played: u16,
        goals: u16,
    ) -> PlayerStatisticsHistoryItem {
        PlayerStatisticsHistoryItem {
            season: Season::new(season_start),
            team_name: slug.to_string(),
            team_slug: slug.to_string(),
            team_reputation: 5_000,
            league_name: String::new(),
            league_slug: String::new(),
            is_loan: false,
            transfer_fee: None,
            statistics: stats(played, goals),
            seq_id: season_start as u32,
        }
    }

    #[test]
    fn record_continental_ignores_empty_and_merges_repeat_spells() {
        use crate::continent::competitions::CHAMPIONS_LEAGUE_SLUG;
        let cl_slug = CHAMPIONS_LEAGUE_SLUG.to_string();
        let mut hist = PlayerStatisticsHistory::new();
        // 0-game input is dropped — no empty rows.
        hist.record_continental(
            2025,
            &team("juventus"),
            cl_slug.clone(),
            PlayerStatistics::default(),
        );
        assert!(hist.continental.is_empty());

        // First continental spell at the club this season.
        hist.record_continental(2025, &team("juventus"), cl_slug.clone(), stats(6, 2));
        // A second stint (e.g. left and came back) merges into the same row.
        hist.record_continental(2025, &team("juventus"), cl_slug.clone(), stats(2, 1));
        assert_eq!(hist.continental.len(), 1);
        let cl = hist.continental_for(2025, "juventus").unwrap();
        assert_eq!(cl.played, 8);
        assert_eq!(cl.goals, 3);

        // A different season/club keeps its own row.
        hist.record_continental(2026, &team("juventus"), cl_slug.clone(), stats(10, 4));
        assert_eq!(hist.continental.len(), 2);
        assert!(hist.continental_for(2024, "juventus").is_none());
    }

    #[test]
    fn fold_continental_merges_past_seasons_from_ledger() {
        // Two frozen league seasons; continental ledger has games for the
        // 2025 row only. After folding, that row's league line picks up the
        // continental apps/goals while 2026 is untouched.
        use crate::continent::competitions::CHAMPIONS_LEAGUE_SLUG;
        let mut hist = PlayerStatisticsHistory::from_items(vec![
            frozen(2025, "juventus", 30, 8),
            frozen(2026, "juventus", 28, 6),
        ]);
        hist.record_continental(
            2025,
            &team("juventus"),
            CHAMPIONS_LEAGUE_SLUG.to_string(),
            stats(10, 5),
        );

        let mut view = hist.view_items(None, d(2027, 9, 1));
        hist.fold_continental(&mut view, &PlayerStatistics::default(), d(2027, 9, 1));

        let row_2025 = view
            .iter()
            .find(|i| i.season.start_year == 2025 && i.team_slug == "juventus")
            .unwrap();
        assert_eq!(row_2025.statistics.played, 40, "30 league + 10 continental");
        assert_eq!(row_2025.statistics.goals, 13, "8 league + 5 continental");

        let row_2026 = view
            .iter()
            .find(|i| i.season.start_year == 2026 && i.team_slug == "juventus")
            .unwrap();
        assert_eq!(row_2026.statistics.played, 28, "no continental ledger row");
        assert_eq!(row_2026.statistics.goals, 6);
    }

    #[test]
    fn fold_continental_active_row_uses_live_not_ledger() {
        // Active current-season spell at juventus. The live continental tally
        // (not yet frozen) must be the one merged into the active row, and the
        // ledger must NOT be double-applied to it.
        let mut hist = PlayerStatisticsHistory::from_items(vec![frozen(2025, "juventus", 30, 8)]);
        hist.current.push(CurrentSeasonEntry {
            team_name: "juventus".to_string(),
            team_slug: "juventus".to_string(),
            team_reputation: 5_000,
            league_name: String::new(),
            league_slug: String::new(),
            is_loan: false,
            transfer_fee: None,
            statistics: PlayerStatistics::default(),
            joined_date: d(2026, 8, 1),
            departed_date: None,
            seq_id: 99,
        });

        let mut live_league = stats(20, 4);
        live_league.played = 20;
        let live_continental = stats(7, 3);

        let mut view = hist.view_items(Some(&live_league), d(2026, 10, 1));
        hist.fold_continental(&mut view, &live_continental, d(2026, 10, 1));

        let active = view
            .iter()
            .find(|i| i.season.start_year == 2026 && i.team_slug == "juventus")
            .unwrap();
        assert_eq!(active.statistics.played, 27, "20 live league + 7 live cup");
        assert_eq!(active.statistics.goals, 7, "4 live league + 3 live cup");
    }
}

#[cfg(test)]
mod loan_return_tests {
    use super::*;

    fn d(year: i32, month: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(year, month, day).unwrap()
    }

    fn team(slug: &str) -> TeamInfo {
        TeamInfo {
            name: slug.to_string(),
            slug: slug.to_string(),
            reputation: 5_000,
            league_name: String::new(),
            league_slug: String::new(),
        }
    }

    #[test]
    fn unrelated_departure_does_not_capture_a_return_or_an_onward_loan() {
        for cause in [
            LoanReturnCause::EndOfSpell,
            LoanReturnCause::Recall,
            LoanReturnCause::Cancellation,
        ] {
            let mut h = PlayerStatisticsHistory::new();
            let start = d(2026, 8, 2);
            let date = d(2027, 1, 1);
            h.record_departure_loan(
                Default::default(),
                &team("reserve"),
                &team("owner"),
                &team("one"),
                false,
                start,
            );
            h.push_new_entry(&team("other"), Default::default(), false, None, start);
            h.mark_departed("other", false, date);
            for _ in 0..2 {
                h.record_loan_return(
                    Default::default(),
                    &team("one"),
                    &team("owner"),
                    date,
                    cause,
                );
            }
            assert_eq!(h.loan_returns.len(), 1);
            let event = h.loan_returns[0];
            assert_eq!(event.cause, cause);
            assert_eq!(h.active_team_slug(), Some("owner"));
            assert_eq!(h.registrations.loans[0].owner, "owner");
            h.record_loan(Default::default(), &team("owner"), &team("two"), 0.0, date);
            h.record_loan_return(
                Default::default(),
                &team("two"),
                &team("owner"),
                d(2027, 3, 1),
                LoanReturnCause::Recall,
            );
            h.record_season_end(
                Season::new(2026),
                PlayerStatistics {
                    played: 1,
                    ..Default::default()
                },
                &team("owner"),
                false,
                None,
            );
            let owner = h
                .season_ledger
                .iter()
                .find(|e| e.team_slug == "owner")
                .unwrap();
            assert_ne!(owner.seq_id, event.parent_seq);
            assert!(
                h.registrations
                    .filed
                    .iter()
                    .any(|s| s.ledger == owner.seq_id && s.source == event.parent_seq)
            );
            assert_eq!(h.registrations.loans[0].restored, Some(event));
            assert_eq!(
                h.registrations.loans[1].restored.unwrap().cause,
                LoanReturnCause::Recall
            );
            assert_eq!(h.registrations.loans[1].start, date);
            assert_eq!(h.registrations.loans[0].end, Some(date));
        }
    }

    fn loaned_out() -> PlayerStatisticsHistory {
        let mut hist = PlayerStatisticsHistory::new();
        hist.seed_initial_team(&team("river-plate"), d(2026, 8, 1), false);
        hist.record_loan(
            PlayerStatistics::default(),
            &team("river-plate"),
            &team("bari"),
            0.0,
            d(2026, 8, 10),
        );
        hist
    }

    #[test]
    fn a_return_records_the_restored_parent_spell_and_its_cause() {
        let mut hist = loaned_out();
        let parent_seq = hist
            .current
            .iter()
            .find(|entry| !entry.is_loan)
            .expect("the parent spell must exist")
            .seq_id;

        hist.record_loan_return(
            PlayerStatistics::default(),
            &team("bari"),
            &team("river-plate"),
            d(2027, 5, 31),
            LoanReturnCause::EndOfSpell,
        );

        assert_eq!(
            hist.loan_returns,
            vec![LoanReturn {
                parent_seq,
                date: d(2027, 5, 31),
                cause: LoanReturnCause::EndOfSpell,
            }]
        );
    }

    #[test]
    fn a_later_return_to_the_same_parent_spell_upserts_the_event() {
        let mut hist = loaned_out();
        hist.record_loan_return(
            PlayerStatistics::default(),
            &team("bari"),
            &team("river-plate"),
            d(2027, 5, 31),
            LoanReturnCause::EndOfSpell,
        );
        hist.record_loan(
            PlayerStatistics::default(),
            &team("river-plate"),
            &team("bari"),
            0.0,
            d(2027, 7, 1),
        );
        hist.record_loan_return(
            PlayerStatistics::default(),
            &team("bari"),
            &team("river-plate"),
            d(2028, 1, 15),
            LoanReturnCause::Recall,
        );

        assert_eq!(
            hist.loan_returns,
            vec![LoanReturn {
                parent_seq: hist
                    .current
                    .iter()
                    .find(|entry| !entry.is_loan)
                    .expect("the parent spell must exist")
                    .seq_id,
                date: d(2028, 1, 15),
                cause: LoanReturnCause::Recall,
            }]
        );
    }

    #[test]
    fn a_cancelled_loan_records_a_cancellation() {
        let mut hist = loaned_out();
        hist.record_cancel_loan(
            PlayerStatistics::default(),
            &team("bari"),
            &team("river-plate"),
            true,
            d(2026, 12, 1),
        );

        assert_eq!(hist.loan_returns.len(), 1);
        assert_eq!(hist.loan_returns[0].date, d(2026, 12, 1));
        assert_eq!(hist.loan_returns[0].cause, LoanReturnCause::Cancellation);
    }
}
