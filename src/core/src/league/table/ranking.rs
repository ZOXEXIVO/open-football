use super::{LeagueTable, LeagueTableRow, TieBreakPolicy, TieBreakRule};
use crate::r#match::Score;
use rustc_hash::FxHashMap;
use std::cmp::{Ordering, Reverse};
use std::ops::Range;

#[derive(Clone, Copy, Debug, Default)]
struct Record {
    points: u16,
    goals: i32,
    difference: i32,
}

impl Record {
    fn add(&mut self, scored: u8, conceded: u8) {
        self.goals += i32::from(scored);
        self.difference += i32::from(scored) - i32::from(conceded);
        self.points += match scored.cmp(&conceded) {
            Ordering::Greater => u16::from(LeagueTable::WIN_POINTS),
            Ordering::Equal => 1,
            Ordering::Less => 0,
        };
    }

    fn value(self, rule: TieBreakRule) -> i32 {
        match rule {
            TieBreakRule::HeadToHead => i32::from(self.points),
            TieBreakRule::HeadToHeadGoalDifference => self.difference,
            TieBreakRule::HeadToHeadGoalsScored => self.goals,
            _ => unreachable!("only mini-table rules"),
        }
    }
}

impl TieBreakRule {
    fn mutual(&self) -> bool {
        matches!(
            self,
            Self::HeadToHead | Self::HeadToHeadGoalsScored | Self::HeadToHeadGoalDifference
        )
    }
}

/// One campaign's aggregate records, independent of bounded match retention.
/// A decider orders only its tied set and never changes earned league points.
#[derive(Clone, Debug, Default)]
pub(crate) struct SportingOrder {
    pairs: FxHashMap<(u32, u32), Record>,
    unresolved: Vec<Range<usize>>,
    eliminated: Vec<u32>,
}

impl SportingOrder {
    pub(super) fn record(&mut self, score: &Score, policy: &TieBreakPolicy) {
        if !policy.rules.iter().any(TieBreakRule::mutual) {
            return;
        }
        let (home, away) = (&score.home_team, &score.away_team);
        for (team, opponent) in [(home, away), (away, home)] {
            self.pairs
                .entry((team.team_id, opponent.team_id))
                .or_default()
                .add(team.get(), opponent.get());
        }
    }

    pub(super) fn rank(&mut self, rows: &mut [LeagueTableRow], policy: &TieBreakPolicy) {
        self.unresolved.clear();
        rows.sort_by_key(|r| Reverse(r.effective_points()));
        self.subsets(rows, 0, &policy.rules, |a, b| {
            a.effective_points() == b.effective_points()
        });
    }

    fn subsets(
        &mut self,
        rows: &mut [LeagueTableRow],
        mut start: usize,
        rules: &[TieBreakRule],
        equal: impl Fn(&LeagueTableRow, &LeagueTableRow) -> bool,
    ) {
        for group in rows.chunk_by_mut(equal) {
            if group.len() > 1 {
                self.separate(group, start, rules);
            }
            start += group.len();
        }
    }

    fn separate(&mut self, rows: &mut [LeagueTableRow], start: usize, rules: &[TieBreakRule]) {
        let Some((rule, rest)) = rules.split_first() else {
            self.display_tie(rows, start);
            return;
        };
        let key: fn(&LeagueTableRow) -> i32 = match rule {
            TieBreakRule::GoalDifference => LeagueTableRow::goal_difference,
            TieBreakRule::GoalsScored => |r: &LeagueTableRow| r.goal_scored,
            TieBreakRule::Wins => |r: &LeagueTableRow| i32::from(r.win),
            TieBreakRule::DecidingMatch => return self.display_tie(rows, start),
            rule if rule.mutual() => return self.mini_table(rows, start, rules),
            _ => return self.separate(rows, start, rest),
        };
        rows.sort_by_key(|row| Reverse(key(row)));
        self.subsets(rows, start, rest, |a, b| key(a) == key(b));
    }

    fn mini_table(&mut self, rows: &mut [LeagueTableRow], start: usize, rules: &[TieBreakRule]) {
        let n = rules.iter().take_while(|r| r.mutual()).count();
        let (block, rest) = rules.split_at(n);
        let mut totals = FxHashMap::default();
        for row in rows.iter() {
            let mut total = Record::default();
            for other in rows.iter() {
                if let Some(record) = self.pairs.get(&(row.team_id, other.team_id)) {
                    total.points += record.points;
                    total.goals += record.goals;
                    total.difference += record.difference;
                }
            }
            totals.insert(row.team_id, total);
        }
        let compare = |a: &LeagueTableRow, b: &LeagueTableRow| {
            let a = totals[&a.team_id];
            let b = totals[&b.team_id];
            block
                .iter()
                .map(|&r| b.value(r).cmp(&a.value(r)))
                .find(|&ord| ord != Ordering::Equal)
                .unwrap_or(Ordering::Equal)
        };
        rows.sort_by(compare);
        // Restart the block only when at least one team was separated.
        let smaller = compare(&rows[0], &rows[rows.len() - 1]) != Ordering::Equal;
        let reapply = smaller && rest.first() == Some(&TieBreakRule::ReapplyHeadToHead);
        self.subsets(rows, start, if reapply { rules } else { rest }, |a, b| {
            compare(a, b) == Ordering::Equal
        });
    }

    fn display_tie(&mut self, rows: &mut [LeagueTableRow], start: usize) {
        let eliminated = |team| self.eliminated.iter().rev().position(|&id| id == team);
        rows.sort_by_key(|r| (eliminated(r.team_id), r.team_id));
        let alive = rows
            .iter()
            .take_while(|r| eliminated(r.team_id).is_none())
            .count();
        if alive > 1 {
            self.unresolved.push(start..start + alive);
        }
    }
}

impl LeagueTable {
    pub const WIN_POINTS: u8 = 3;

    pub(crate) fn record_meeting(&mut self, score: &Score) {
        self.sporting.record(score, &self.tie_break);
    }

    /// A one-based boundary. A stable display position cannot award a place.
    pub fn tied_at(&self, places: usize) -> Option<&[LeagueTableRow]> {
        let group = self
            .sporting
            .unresolved
            .iter()
            .find(|r| r.start < places && places < r.end)?;
        Some(&self.rows[group.clone()])
    }

    pub fn decider(&self, places: usize) -> Option<(u32, u32)> {
        if !self.tie_break.rules.contains(&TieBreakRule::DecidingMatch) {
            return None;
        }
        let tied = self.tied_at(places)?;
        Some((tied[0].team_id, tied[1].team_id))
    }

    /// In a larger tie the loser takes the lowest unresolved place, leaving
    /// the remaining sides to contest any still-open boundary.
    pub fn decide(&mut self, places: usize, score: &Score) -> bool {
        let Some((a, b)) = self.decider(places) else {
            return false;
        };
        let (home, away) = (&score.home_team, &score.away_team);
        if ![(a, b), (b, a)].contains(&(home.team_id, away.team_id)) {
            return false;
        }
        let result = home
            .get()
            .cmp(&away.get())
            .then(score.home_shootout.cmp(&score.away_shootout));
        let loser = match result {
            Ordering::Greater => away.team_id,
            Ordering::Less => home.team_id,
            Ordering::Equal => return false,
        };
        self.sporting.eliminated.push(loser);
        self.resort();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::r#match::{MatchResult, TeamScore};
    use TieBreakRule::{
        DecidingMatch, GoalsScored, HeadToHead, HeadToHeadGoalDifference, HeadToHeadGoalsScored,
        Points, ReapplyHeadToHead, TeamId,
    };

    struct Mini;

    impl Mini {
        fn fixture(home: u32, away: u32, a: u8, b: u8) -> MatchResult {
            let mut score = Score::new(home, away);
            score.home_team = TeamScore::new_with_score(home, a);
            score.away_team = TeamScore::new_with_score(away, b);
            MatchResult {
                id: format!("{home}-{away}"),
                league_id: 1,
                league_slug: "league".into(),
                home_team_id: home,
                away_team_id: away,
                score,
                details: None,
                friendly: false,
            }
        }

        fn order([a, b, c]: [u32; 3], rules: Vec<TieBreakRule>, reverse: bool) -> Vec<u32> {
            let mut table = LeagueTable::with_policy(&[a, b, c], TieBreakPolicy { rules });
            let mut games = [
                Self::fixture(a, b, 2, 0),
                Self::fixture(b, c, 3, 0),
                Self::fixture(c, a, 1, 0),
            ];
            if reverse {
                games.reverse();
            }
            for game in games {
                table.update_from_results(&[game]);
            }
            table.rows.iter().map(|r| r.team_id).collect()
        }
    }

    #[test]
    fn mini_table_reapplies_only_when_requested() {
        for ids @ [a, b, c] in [[1, 2, 3], [3, 2, 1]] {
            for reverse in [true, false] {
                let mut rules = vec![
                    Points,
                    HeadToHead,
                    HeadToHeadGoalDifference,
                    GoalsScored,
                    TeamId,
                ];
                assert_eq!(Mini::order(ids, rules.clone(), reverse), [b, a, c]);
                rules.insert(3, ReapplyHeadToHead);
                assert_eq!(Mini::order(ids, rules.clone(), reverse), [a, b, c]);
                rules.insert(3, HeadToHeadGoalsScored);
                assert_eq!(Mini::order(ids, rules, reverse), [b, a, c]);
            }
        }
    }

    #[test]
    fn direct_meeting_separates_an_otherwise_tied_pair() {
        let mut table = LeagueTable::with_policy(
            &[3, 2, 1],
            TieBreakPolicy {
                rules: vec![Points, HeadToHead, TeamId],
            },
        );
        table.update_from_results(&[Mini::fixture(3, 2, 1, 0), Mini::fixture(2, 1, 1, 0)]);
        assert_eq!(table.rows[0].team_id, 3);
        assert!(table.tied_at(1).is_none());
    }

    #[test]
    fn a_decider_is_separate_from_table_statistics_and_ids() {
        let mut table = LeagueTable::with_policy(
            &[9, 1],
            TieBreakPolicy {
                rules: vec![Points, HeadToHead, DecidingMatch, TeamId],
            },
        );
        table.update_from_results(&[Mini::fixture(9, 1, 1, 1)]);
        assert_eq!(table.rows[0].team_id, 1);
        assert_eq!(table.decider(1), Some((1, 9)));
        assert!(!table.decide(1, &Score::new(1, 9)));
        assert!(!table.decide(1, &Mini::fixture(9, 5, 1, 0).score));
        let win = Mini::fixture(9, 1, 1, 0);
        assert!(table.decide(1, &win.score));
        assert!(!table.decide(1, &win.score));
        assert_eq!(table.rows[0].team_id, 9);
        assert!(table.tied_at(1).is_none());
        assert!(table.rows.iter().all(|r| r.played == 1 && r.points == 1));
    }
}
