use super::context::HistoryContext;
use super::{
    CurrentSeasonEntry, PlayerLiveStatsInput, PlayerStatCompetitionKind as Kind,
    PlayerStatLedgerEntry as Entry, PlayerStatistics, PlayerStatisticsHistory,
    PlayerStatisticsProjection as Projection,
};
use crate::TeamInfo;
use chrono::{Datelike, NaiveDate};

/// A ledger contribution with its original move identity. A ledger sequence
/// is an insertion order, not the identity of the registration it sums.
pub(super) struct Slice {
    pub entry: Entry,
    pub source: u32,
    pub joined: Option<NaiveDate>,
    pub current: bool,
    pub seed: bool,
    pub interval: Option<usize>,
    pub origin: bool,
}

impl Slice {
    fn new(entry: Entry) -> Self {
        Self {
            source: entry.seq_id,
            entry,
            joined: None,
            current: false,
            seed: false,
            interval: None,
            origin: false,
        }
    }

    pub fn registration(team: TeamInfo, year: u16, loan: bool, seq: u32) -> Self {
        Self::new(Entry {
            seq_id: seq,
            season_start_year: year,
            team_slug: team.slug,
            team_name: team.name,
            team_reputation: team.reputation,
            league_slug: team.league_slug.clone(),
            league_name: team.league_name,
            competition_kind: Kind::League,
            competition_slug: team.league_slug,
            is_loan: loan,
            transfer_fee: None,
            coverage_days: None,
            spell_end: None,
            statistics: PlayerStatistics::default(),
        })
    }

    fn filed(&mut self, history: &PlayerStatisticsHistory) {
        let entry = &mut self.entry;
        let spells = history
            .registrations
            .filed
            .iter()
            .filter(|s| s.ledger == entry.seq_id);
        if let Some(spell) = spells
            .clone()
            .max_by_key(|s| (s.played, s.joined, s.source))
        {
            self.source = spell.source;
            self.joined = Some(spell.joined);
            if let Some(end) = spell.departed {
                entry.spell_end = Some(end);
            }
            self.seed = history
                .registrations
                .seeds
                .iter()
                .any(|(s, _)| *s == spell.source);
        }
    }

    fn normalize(&mut self, context: &HistoryContext) {
        let e = &mut self.entry;
        // A youth fixture may precede a move to a different senior side
        // of this club. Resolve its own career identity before grouping.
        if e.competition_kind == Kind::Friendly
            && let Some(game) = e.statistics.fielding_side()
            && let Some(side) = context.sides.get(&game.side.slug)
            && !side.kind.is_own_team()
            && e.team_slug != side.main
        {
            e.team_slug.clone_from(&game.side.slug);
        }
        if let Some(side) = context.sides.get(&e.team_slug)
            && !side.kind.is_own_team()
            && let Some(main) = context.sides.get(&side.main)
        {
            e.team_slug.clone_from(&main.info.slug);
            e.team_name.clone_from(&main.info.name);
            e.league_slug.clear();
            e.league_name.clear();
            if e.competition_kind != Kind::Friendly {
                e.statistics = PlayerStatistics::default();
            }
        }
        if let Some(side) = context.sides.get(&e.team_slug) {
            let (slug, name) = side.division(e.season_start_year);
            if e.league_slug.is_empty() || (self.current && !slug.is_empty()) {
                e.league_slug = slug.into();
                e.league_name = name.into();
            } else if e.league_name.is_empty() && slug == e.league_slug {
                e.league_name = name.into();
            }
        }
        if let Some(side) = e.statistics.fielding_side()
            && let Some(date) = side.date
            && context.calendars.contains_key(&e.league_slug)
        {
            e.season_start_year = context.year(&e.league_slug, date);
        }
        if e.competition_kind == Kind::League {
            e.competition_slug.clone_from(&e.league_slug);
        } else if e.competition_kind == Kind::Friendly {
            // An older drain may have stamped the last squad on a mixed
            // balance or used the senior division for an unnamed friendly.
            let slug = e.statistics.friendly_source(&e.competition_slug);
            if slug == e.league_slug || slug.is_empty() {
                e.competition_slug.clear();
            } else if slug != e.competition_slug {
                e.competition_slug = slug.to_owned();
            }
        }
    }
}

struct Pending<'a> {
    history: &'a PlayerStatisticsHistory,
    live: &'a PlayerLiveStatsInput<'a>,
    context: &'a HistoryContext,
    date: NaiveDate,
}

impl Pending<'_> {
    fn floor(&self, entry: &CurrentSeasonEntry) -> u16 {
        if self.context.calendars.contains_key(&entry.league_slug) {
            return 0;
        }
        // An older calendar-year loan can lack a league index. Only use
        // an earlier snapshot of the same club or its documented lender.
        let lender = self
            .history
            .registrations
            .loans
            .iter()
            .find(|l| l.seq == entry.seq_id && l.borrower.slug == entry.team_slug);
        self.history
            .season_ledger
            .iter()
            .filter(|e| {
                e.competition_kind == Kind::League
                    && ((e.team_slug == entry.team_slug && e.league_slug == entry.league_slug)
                        || lender.is_some_and(|l| {
                            l.owner == e.team_slug
                                && e.season_start_year < entry.joined_date.year() as u16
                                && !self.context.calendars.contains_key(&e.league_slug)
                        }))
            })
            .map(|e| e.season_start_year + 1)
            .max()
            .unwrap_or(0)
    }

    fn anchor(&self) -> Option<usize> {
        let index = self
            .history
            .current
            .iter()
            .enumerate()
            .filter(|(_, e)| {
                self.context
                    .current
                    .as_ref()
                    .is_none_or(|slug| self.context.identity(&e.team_slug) == slug)
            })
            .max_by_key(|(_, e)| (e.departed_date.is_none(), e.seq_id, e.joined_date));
        index
            .filter(|(_, e)| {
                e.departed_date.is_none()
                    || self
                        .context
                        .year(&e.league_slug, e.joined_date)
                        .max(self.floor(e))
                        >= self.context.year(&e.league_slug, self.date)
            })
            .map(|(i, _)| i)
    }

    fn years(&self, entry: &CurrentSeasonEntry, active: bool) -> (u16, u16) {
        let league = &entry.league_slug;
        let floor = self.floor(entry);
        let today = self.context.year(league, self.date).max(floor);
        let seed = self
            .history
            .registrations
            .seeds
            .iter()
            .find(|(s, _)| *s == entry.seq_id);
        let mut start = seed.map_or_else(
            || self.context.year(league, entry.joined_date),
            |(_, year)| *year,
        );
        let mut end = if active { today } else { start.max(floor) };
        if entry.is_loan
            && seed.is_none()
            && self.context.calendars.contains_key(league)
            && entry.joined_date > self.context.window(league, start).1
        {
            start += 1;
            end = end.max(start);
        }
        if !self.context.calendars.contains_key(league) {
            start = start.max(floor).min(end);
        }
        (start, end.max(start))
    }

    fn add_entry(
        &self,
        slices: &mut Vec<Slice>,
        entry: &CurrentSeasonEntry,
        anchor: bool,
    ) -> Option<usize> {
        let active = entry.departed_date.is_none();
        let seed = self
            .history
            .registrations
            .seeds
            .iter()
            .any(|(s, _)| *s == entry.seq_id);
        if entry.joined_date > self.date
            && !seed
            && (!anchor || entry.is_loan)
            && entry.statistics.total_games() == 0
        {
            return None;
        }
        let (start, end) = self.years(entry, active);
        // Until the snapshot runs the indivisible counter still belongs to
        // the first unclosed campaign. A skipped year never multiplies it.
        let first = if active {
            (start..end)
                .find(|year| {
                    !slices.iter().any(|s| {
                        s.entry.season_start_year == *year
                            && (!self.context.calendars.contains_key(&entry.league_slug)
                                || s.entry.team_slug == entry.team_slug
                                    && s.entry.is_loan == entry.is_loan)
                    })
                })
                .unwrap_or(end)
        } else {
            end
        };
        let first = if entry.joined_date > self.context.window(&entry.league_slug, first).1
            && first < end
        {
            first + 1
        } else {
            first
        };
        // The country drain consumes a missed run of seasons together. Its
        // indivisible counters belong to the last campaign being closed.
        let credited = first.max(end.saturating_sub(1));
        let filed = slices.len() + usize::from(credited - first);
        for year in first..=end {
            let mut s = Slice::registration(entry.team_info(), year, entry.is_loan, entry.seq_id);
            s.joined = Some(entry.joined_date);
            s.seed = seed || year > first;
            s.current = active
                && anchor
                && year == end
                && (!self.context.known_current || self.context.current.is_some());
            s.entry.transfer_fee = if year == first {
                entry.transfer_fee
            } else {
                entry.is_loan.then_some(0.0)
            };
            let (open, close) = self.context.window(&entry.league_slug, year);
            s.entry.spell_end = entry.departed_date.or(Some(close));
            if let Some(left) = entry.departed_date {
                s.entry.coverage_days = Some(
                    (left.min(close) - entry.joined_date.max(open))
                        .num_days()
                        .max(0) as u16,
                );
            }
            if year == credited {
                s.entry.statistics =
                    Projection::current_entry_stats(entry, anchor, active, self.live, false);
            }
            slices.push(s);
        }
        Some(filed)
    }

    fn append(&self, slices: &mut Vec<Slice>) {
        let anchor = self.anchor();
        let mut live_index = None;
        for (i, entry) in self.history.current.iter().enumerate() {
            let mut resolved;
            let entry = if entry.league_slug.is_empty()
                && let Some(side) = self
                    .context
                    .sides
                    .get(self.context.identity(&entry.team_slug))
            {
                resolved = entry.clone();
                let year = self.context.year(&side.info.league_slug, entry.joined_date);
                let (slug, name) = side.division(year);
                resolved.league_slug = slug.into();
                resolved.league_name = name.into();
                &resolved
            } else {
                entry
            };
            let index = self.add_entry(slices, entry, Some(i) == anchor);
            if Some(i) == anchor {
                live_index = index;
            }
        }
        if let Some(team) = self
            .context
            .current
            .as_ref()
            .and_then(|s| self.context.sides.get(s))
            && !slices.iter().any(|s| s.current)
        {
            let year = self.context.year(&team.info.league_slug, self.date);
            let mut s =
                Slice::registration(team.info.clone(), year, self.context.active_loan, u32::MAX);
            s.current = true;
            if live_index.is_none() {
                s.entry.statistics = self.live.league.clone();
                live_index = Some(slices.len());
            }
            slices.push(s);
        }
        let mut other = Vec::new();
        Projection::append_secondary_rows(&mut other, self.history);
        let anchor = live_index.map(|i| slices[i].entry.clone());
        let key = anchor.as_ref().map(|e| {
            (
                e.team_slug.clone(),
                e.league_slug.clone(),
                e.league_name.clone(),
                e.season_start_year,
                e.seq_id,
            )
        });
        Projection::append_live_slice_rows(&mut other, self.history, self.live, None, key.as_ref());
        for mut entry in other {
            if let Some(active) = &anchor
                && entry.statistics.appearance_evidence().is_empty()
            {
                entry.is_loan = active.is_loan;
            }
            let mut slice = Slice::new(entry);
            if let Some(index) = live_index {
                slice.joined = slices[index].joined;
            }
            slices.push(slice);
        }
    }
}

impl HistoryContext {
    pub fn sources(
        &self,
        history: &PlayerStatisticsHistory,
        live: &PlayerLiveStatsInput<'_>,
        date: NaiveDate,
    ) -> Vec<Slice> {
        let mut entries = Vec::new();
        Projection::append_frozen_records(&mut entries, history, u16::MAX);
        if !history.season_ledger.is_empty() {
            // Partial imports can have two divisions, contracts or campaigns
            // sharing a team and sequence. A sequence alone proves no match.
            for item in &history.items {
                if history.season_ledger.iter().any(|e| {
                    e.team_slug == item.team_slug
                        && e.is_loan == item.is_loan
                        && (e.season_start_year == item.season.start_year
                            && (e.league_slug == item.league_slug
                                || e.league_slug.is_empty()
                                || item.league_slug.is_empty())
                            && (e.competition_kind == Kind::League
                                || e.seq_id == item.seq_id
                                    && !item.statistics.appearance_evidence().is_empty())
                            || history
                                .registrations
                                .filed
                                .iter()
                                .any(|s| s.source == item.seq_id && s.ledger == e.seq_id))
                }) {
                    continue;
                }
                entries.push(item.ledger_entry());
            }
        }
        let mut slices: Vec<_> = entries
            .into_iter()
            .map(|e| {
                let mut slice = Slice::new(e);
                if slice.entry.competition_kind == Kind::League {
                    slice.filed(history);
                }
                slice
            })
            .collect();
        Pending {
            history,
            live,
            context: self,
            date,
        }
        .append(&mut slices);
        for slice in &mut slices {
            slice.normalize(self);
        }
        self.link_loans(&mut slices, date);
        self.protect_origin(history, &mut slices, date);
        slices
    }

    fn link_loans(&self, slices: &mut [Slice], date: NaiveDate) {
        for slice in slices {
            let e = &slice.entry;
            if !e.is_loan {
                continue;
            }
            if e.competition_kind == Kind::League
                && let Some(index) = self.intervals.iter().position(|loan| {
                    loan.seq == Some(slice.source)
                        && self.club(&loan.borrower) == self.club(&e.team_slug)
                })
            {
                slice.interval = Some(index);
                continue;
            }
            slice.interval = self.intervals.iter().rposition(|loan| {
                if self.club(&loan.borrower) != self.club(&e.team_slug) {
                    return false;
                }
                let first = loan.start.map(|d| self.year(&e.league_slug, d));
                let last = self.year(&e.league_slug, loan.end.unwrap_or(date));
                first.is_none_or(|y| y <= e.season_start_year)
                    && e.season_start_year <= last
                    && slice
                        .joined
                        .is_none_or(|d| loan.end.is_none_or(|end| d <= end))
            });
        }
    }

    fn protect_origin(
        &self,
        history: &PlayerStatisticsHistory,
        slices: &mut Vec<Slice>,
        date: NaiveDate,
    ) {
        let first = slices
            .iter()
            .enumerate()
            .filter(|(_, s)| {
                let e = &s.entry;
                e.competition_kind == Kind::League
                    && !s.seed
                    && (!e.is_loan
                        || e.coverage_days != Some(0)
                        || e.statistics.total_games() > 0
                        || s.interval.is_some())
            })
            .min_by_key(|(_, s)| {
                (
                    s.entry.season_start_year,
                    s.source,
                    s.entry.team_slug.as_str(),
                )
            })
            .map(|(i, _)| i);
        if let Some(departure) = history
            .registrations
            .loans
            .first()
            .filter(|l| l.start <= date)
        {
            let year = self.year(&departure.source.league_slug, departure.start);
            let source = self.identity(&departure.source.slug);
            let prior = first.is_some_and(|i| {
                let s = &slices[i];
                s.source < departure.source_seq
                    || s.entry.season_start_year < year && s.interval.is_none()
            });
            if !prior && !source.is_empty() {
                if let Some(row) = slices.iter_mut().find(|s| {
                    !s.entry.is_loan
                        && s.entry.competition_kind == Kind::League
                        && s.entry.team_slug == source
                        && (s.entry.season_start_year == year
                            || s.source == departure.source_seq && s.entry.season_start_year < year)
                }) {
                    row.origin = true;
                } else {
                    let mut row = Slice::registration(
                        departure.source.clone(),
                        year,
                        false,
                        departure.source_seq,
                    );
                    row.origin = true;
                    row.entry.spell_end = Some(departure.start);
                    row.normalize(self);
                    slices.push(row);
                }
                return;
            }
        }
        if let Some(i) = first {
            slices[i].origin = true;
        }
    }
}
