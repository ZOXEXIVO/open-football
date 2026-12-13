use super::context::HistoryContext;
use super::report::Candidate;
use super::sources::Slice;
use super::{PlayerStatCompetitionKind as Kind, PlayerStatisticsHistory};
use crate::{TeamInfo, TeamType};
use chrono::NaiveDate;
use std::mem::take;

impl HistoryContext {
    pub fn loan_campaigns(&self, slices: &mut Vec<Slice>, date: NaiveDate) {
        for (index, loan) in self.intervals.iter().enumerate() {
            let Some(start) = loan.start else { continue };
            let end = loan.end.unwrap_or(date).min(date);
            if start > date || end < start {
                slices.retain(|s| s.interval != Some(index));
                continue;
            }
            let Some(anchor) = slices
                .iter()
                .find(|s| s.interval == Some(index) && s.entry.competition_kind == Kind::League)
            else {
                continue;
            };
            let league = anchor.entry.league_slug.clone();
            let first = if self.calendars.contains_key(&league) {
                self.year(&league, start)
            } else {
                self.year(&league, start)
                    .max(anchor.entry.season_start_year)
            };
            let last = self.year(&league, end).max(first);
            let (open, close) = self.window(&league, first);
            let played = slices.iter().any(|s| {
                s.interval == Some(index)
                    && s.entry.season_start_year == first
                    && s.entry.competition_kind.counts_toward_career_history()
                    && s.entry.statistics.total_games() > 0
            });
            let late = (close - start).num_days() * 10 < (close - open).num_days() * 3;
            let continuing = loan.end.is_none_or(|left| left > close) && date >= close;
            let carry = !played && (start > close || late && continuing);
            let first = first.saturating_add(u16::from(carry));
            let last = last.max(first);
            if carry {
                for s in slices
                    .iter_mut()
                    .filter(|s| s.interval == Some(index) && s.entry.season_start_year < first)
                {
                    s.entry.season_start_year = first;
                }
            }
            // A re-seed can already exist when a delayed return is recorded.
            slices.retain(|s| {
                s.interval != Some(index)
                    || s.entry.season_start_year <= last
                    || s.entry.statistics.total_games() > 0
            });
            for year in first..=last {
                if slices.iter().any(|s| {
                    s.interval == Some(index)
                        && s.entry.season_start_year == year
                        && s.entry.competition_kind == Kind::League
                }) {
                    continue;
                }
                let Some(anchor) = slices.iter().find(|s| s.interval == Some(index)) else {
                    continue;
                };
                let mut gap = Slice::registration(
                    self.sides.get(&loan.borrower).map_or_else(
                        || TeamInfo {
                            slug: anchor.entry.team_slug.clone(),
                            name: anchor.entry.team_name.clone(),
                            league_name: anchor.entry.league_name.clone(),
                            league_slug: anchor.entry.league_slug.clone(),
                            reputation: anchor.entry.team_reputation,
                        },
                        |side| side.info.clone(),
                    ),
                    year,
                    true,
                    loan.seq.unwrap_or(anchor.source),
                );
                gap.entry.transfer_fee = Some(0.0);
                gap.seed = true;
                gap.interval = Some(index);
                gap.current = year == last && loan.end.is_none() && anchor.current;
                slices.push(gap);
            }
            if loan.end.is_some() && last > first {
                let (open, close) = self.window(&league, last);
                let covered = (end.min(close) - open).num_days().max(0);
                if covered * 10 < (close - open).num_days() * 4
                    && !slices.iter().any(|s| {
                        s.interval == Some(index)
                            && s.entry.season_start_year == last
                            && s.entry.competition_kind.counts_toward_career_history()
                            && s.entry.statistics.total_games() > 0
                    })
                {
                    slices
                        .retain(|s| s.interval != Some(index) || s.entry.season_start_year != last);
                }
            }
        }
    }

    fn same_loan(&self, a: &Candidate, b: &Candidate) -> bool {
        a.row.is_loan
            && b.row.is_loan
            && match (a.interval, b.interval) {
                (Some(i), Some(j)) => i == j,
                _ => self.club(&a.row.team_slug) == self.club(&b.row.team_slug),
            }
    }

    fn keep_borrower(&self, r: &Candidate, rows: &[Candidate]) -> bool {
        if !r.row.is_loan || r.games() {
            return true;
        }
        if rows.iter().any(|s| {
            s.year() == r.year()
                && self.same_loan(s, r)
                && s.games()
                && self.club(&s.row.team_slug) == self.club(&r.row.team_slug)
                && s.row.team_slug != r.row.team_slug
        }) {
            return false;
        }
        if r.active || r.interval.is_some() {
            return true;
        }
        if r.coverage == Some(0) {
            return false;
        }
        if let Some(days) = r.coverage
            && rows
                .iter()
                .any(|s| self.same_loan(s, r) && s.year() + 1 == r.year())
            && !rows
                .iter()
                .any(|s| self.same_loan(s, r) && s.year() == r.year() + 1)
        {
            let (open, close) = self.window(&r.row.league_slug, r.year());
            return i64::from(days) * 10 >= (close - open).num_days() * 4;
        }
        true
    }

    fn is_parent(&self, r: &Candidate, rows: &[Candidate]) -> bool {
        let home = self.club(&r.row.team_slug);
        rows.iter().filter(|s| s.row.is_loan).any(|s| {
            if let Some(loan) = s.interval.map(|i| &self.intervals[i])
                && let Some(owner) = loan.owner.as_deref()
            {
                if home != self.club(owner) {
                    return false;
                }
                let departure = loan.start.map(|d| self.year(&r.row.league_slug, d));
                let returned = loan.end.map(|d| self.year(&r.row.league_slug, d));
                return r.year() == s.year()
                    || departure == Some(r.year())
                    || (returned == Some(r.year()) && r.year() <= s.year());
            }
            if r.year() != s.year() {
                return false;
            }
            if r.row.returned.is_some() {
                return true;
            }
            // Legacy evidence: an immediate departure, or the only known
            // home continuing the player's previous registration.
            let previous = rows.iter().any(|p| {
                !p.row.is_loan && p.year() + 1 == r.year() && self.club(&p.row.team_slug) == home
            });
            let departure = r.row.seq_id < s.row.seq_id
                && !rows.iter().any(|p| {
                    !p.row.is_loan
                        && p.year() == r.year()
                        && p.row.seq_id > r.row.seq_id
                        && p.row.seq_id < s.row.seq_id
                });
            previous || departure
        })
    }

    fn purchases(&self, rows: &mut Vec<Candidate>) {
        for i in (0..rows.len()).rev() {
            if !rows[i].purchase || rows[i].games() {
                continue;
            }
            let Some(j) = rows.iter().position(|s| {
                s.row.is_loan
                    && s.year() == rows[i].year()
                    && s.row.team_slug == rows[i].row.team_slug
                    && s.row.league_slug == rows[i].row.league_slug
            }) else {
                continue;
            };
            rows[j].buyout = rows[i].row.transfer_fee;
            rows[j].active |= rows[i].active;
            let purchase = rows.remove(i);
            let index = if j > i { j - 1 } else { j };
            for line in purchase
                .competitions
                .into_iter()
                .filter(|c| c.competition_kind == Kind::Friendly)
            {
                if let Some(prior) = rows[index].competitions.iter_mut().find(|c| {
                    c.competition_kind == Kind::Friendly
                        && c.competition_slug == line.competition_slug
                }) {
                    prior.statistics.merge_from(&line.statistics);
                } else {
                    rows[index].competitions.push(line);
                }
            }
        }
    }

    pub fn select(&self, rows: &mut Vec<Candidate>, history: &PlayerStatisticsHistory) {
        let keep: Vec<_> = rows.iter().map(|r| self.keep_borrower(r, rows)).collect();
        let mut decisions = keep.into_iter();
        rows.retain(|_| decisions.next().unwrap());
        self.purchases(rows);
        let mut visible = Vec::new();
        for (i, r) in rows.iter().enumerate() {
            if r.active || r.row.is_loan || r.games() || r.origin {
                visible.push(i);
                continue;
            }
            if self.is_parent(r, rows) {
                continue;
            }
            let season = rows.iter().filter(|s| s.year() == r.year());
            if season.clone().any(|s| s.games() || s.row.is_loan) {
                if r.row.transfer_fee.is_some() {
                    visible.push(i);
                }
            } else if !season.clone().any(|s| {
                (s.active, s.order, s.row.team_slug.as_str())
                    > (r.active, r.order, r.row.team_slug.as_str())
            }) {
                visible.push(i);
            }
        }
        let mut n = 0;
        rows.retain(|_| {
            let show = visible.contains(&n);
            n += 1;
            show
        });
        self.fill_quiet_years(rows, history);
    }

    fn fill_quiet_years(&self, rows: &mut Vec<Candidate>, history: &PlayerStatisticsHistory) {
        rows.sort_by_key(|s| (s.year(), s.order));
        let mut gaps = Vec::new();
        for pair in rows.windows(2) {
            let (a, b) = (&pair[0], &pair[1]);
            if a.year() + 1 >= b.year()
                || a.row.team_slug != b.row.team_slug
                || a.row.is_loan
                || b.row.is_loan
                || b.row.transfer_fee.is_some()
                || history.registrations.releases.iter().any(|date| {
                    let year = self.year(&a.row.league_slug, *date);
                    year >= a.year() && year < b.year()
                })
            {
                continue;
            }
            for year in a.year() + 1..b.year() {
                let mut gap = a.blank(year);
                if let Some(side) = self.sides.get(&gap.row.team_slug) {
                    let (slug, name) = side.division(year);
                    gap.row.league_slug = slug.into();
                    gap.row.league_name = name.into();
                }
                gaps.push(gap);
            }
        }
        rows.extend(gaps);
    }

    pub fn order(&self, rows: &mut Vec<Candidate>) {
        // The two edges of each year are reserved for a continuation from
        // above and into the next (older) season. Dates break the remaining ties.
        let mut keys = Vec::new();
        for r in rows.iter() {
            let continues = |year| {
                rows.iter()
                    .any(|s| s.year() == year && self.same_loan(r, s))
            };
            let edge = if continues(r.year() + 1) {
                2
            } else if continues(r.year().saturating_sub(1)) {
                0
            } else {
                1
            };
            let group = rows
                .iter()
                .filter(|s| s.year() == r.year() && self.same_loan(r, s));
            let active = r.active || group.clone().any(|s| s.active);
            let latest = group
                .map(|s| (s.row.spell_end, s.row.seq_id))
                .max()
                .unwrap_or((r.row.spell_end, r.row.seq_id));
            let secondary = self
                .sides
                .get(&r.row.team_slug)
                .is_some_and(|s| matches!(s.kind, TeamType::B | TeamType::Second));
            let continuing = (!r.origin || r.games())
                && !r.row.is_loan
                && latest.0.is_none()
                && rows.iter().any(|s| {
                    !s.row.is_loan && r.row.team_slug == s.row.team_slug && s.year() == r.year() + 1
                });
            keys.push((
                r.year(),
                edge,
                active,
                continuing,
                !r.origin || r.games() || r.row.is_loan || r.active,
                latest,
                !secondary,
                r.row.spell_end,
                r.row.seq_id,
                r.row.team_slug.clone(),
                r.row.league_slug.clone(),
            ));
        }
        let mut ordered: Vec<_> = keys.into_iter().zip(take(rows)).collect();
        ordered.sort_by(|a, b| b.0.cmp(&a.0));
        rows.extend(ordered.into_iter().map(|(_, r)| r));
    }
}
