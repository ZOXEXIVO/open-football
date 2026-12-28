//! Progression is gated by resolved ties. The fixture log and completed rounds
//! remain available when a new set of pairings becomes active.
use super::group_stage::GroupStageFormat;
use super::{
    CompetitionStage, ContinentalArchive, ContinentalLeague, ContinentalMatch,
    ContinentalMatchweek, ContinentalProfile, KnockoutTie,
};
use crate::league::Season;
use crate::r#match::{MatchTie, Score, TeamScore};
use chrono::Weekday;
use std::mem;

impl<P: ContinentalProfile> ContinentalLeague<P> {
    pub(super) fn stage_complete(&self) -> bool {
        let mut stage = self
            .matches
            .iter()
            .filter(|m| m.stage == self.current_stage)
            .peekable();
        stage.peek().is_some() && stage.all(|m| m.result.is_some())
    }

    pub(super) fn apply_match_result(
        &mut self,
        stage: &CompetitionStage,
        home: u32,
        away: u32,
        h: u8,
        a: u8,
        shootout: Option<(u8, u8)>,
    ) -> bool {
        if *stage != self.current_stage {
            return false;
        }
        match stage {
            CompetitionStage::NotStarted => false,
            CompetitionStage::GroupStage => {
                let Some(group) = self.groups.iter_mut().find(|g| {
                    [home, away]
                        .iter()
                        .all(|id| g.rows.iter().any(|r| r.team_id == *id))
                }) else {
                    return false;
                };
                group.update(home, away, h, a);
                true
            }
            CompetitionStage::Final | CompetitionStage::Qualifying => {
                let mut score = Score::new(home, away);
                score.home_team = TeamScore::new_with_score(home, h);
                score.away_team = TeamScore::new_with_score(away, a);
                (score.home_shootout, score.away_shootout) = shootout.unwrap_or_default();
                let Some(winner) = (MatchTie::Single { extra_time: true }).winner(&score) else {
                    return false;
                };
                if *stage == CompetitionStage::Qualifying {
                    self.qualifying_winners
                        .push((winner, if winner == home { away } else { home }));
                    if self.previous_rounds.is_empty() {
                        self.previous_rounds
                            .push((CompetitionStage::Qualifying, Vec::new()));
                    }
                    let mut tie = KnockoutTie::new(home, away);
                    tie.record_leg1(h, a);
                    tie.shootout = shootout;
                    tie.winner = Some(winner);
                    self.previous_rounds[0].1.push(tie);
                    return true;
                }
                let Some(tie) = self.knockout_round.first_mut() else {
                    return false;
                };
                if tie.winner.is_some() || (tie.home_team, tie.away_team) != (home, away) {
                    return false;
                }
                tie.leg1_score = Some((h, a));
                tie.shootout = shootout;
                tie.winner = Some(winner);
                true
            }
            _ => {
                for tie in &mut self.knockout_round {
                    if tie.winner.is_some() {
                        continue;
                    }
                    if (tie.home_team, tie.away_team) == (home, away) && tie.leg1_score.is_none() {
                        tie.record_leg1(h, a);
                        return true;
                    }
                    if (tie.away_team, tie.home_team) == (home, away) && tie.leg1_score.is_some() {
                        tie.record_leg2_with_shootout(h, a, shootout);
                        return tie.winner.is_some();
                    }
                }
                false
            }
        }
    }

    pub fn generate_knockout_fixtures(&mut self) {
        if self.current_stage != CompetitionStage::GroupStage {
            return;
        }
        if self.groups.len() == 1 {
            let rows = &self.groups[0].rows;
            if rows.len() != 36 {
                return;
            }
            let ties = (0..8)
                .map(|i| KnockoutTie::new(rows[23 - i].team_id, rows[8 + i].team_id))
                .collect();
            self.schedule_round(ties, CompetitionStage::RoundOf32, 24, 25);
        } else if self.groups.len() == 8 {
            self.knockout_round = GroupStageFormat::knockout_ties(&self.groups);
            GroupStageFormat::schedule_round_of_16(
                &mut self.matches,
                &self.knockout_round,
                self.season_year,
                P::MATCH_WEEKDAYS,
            );
            self.current_stage = CompetitionStage::RoundOf16;
        }
    }

    fn keep_round(&mut self) {
        if !self.knockout_round.is_empty() {
            self.previous_rounds
                .push((self.current_stage, mem::take(&mut self.knockout_round)));
        }
    }

    fn schedule_round(
        &mut self,
        ties: Vec<KnockoutTie>,
        stage: CompetitionStage,
        first: u32,
        second: u32,
    ) {
        self.keep_round();
        self.current_stage = stage;
        let season = Season::new(self.season_year);
        for (i, tie) in ties.iter().enumerate() {
            for (week, home_team, away_team) in [
                (first, tie.home_team, tie.away_team),
                (second, tie.away_team, tie.home_team),
            ] {
                self.matches.push(ContinentalMatch {
                    home_team,
                    away_team,
                    stage,
                    match_id: String::new(),
                    result: None,
                    date: ContinentalMatchweek::day(&season, week, P::MATCH_WEEKDAYS, i),
                });
            }
        }
        self.knockout_round = ties;
    }

    pub(super) fn schedule_final(&mut self, finalists: &[u32]) {
        let &[home_team, away_team] = finalists else {
            return;
        };
        self.keep_round();
        self.current_stage = CompetitionStage::Final;
        self.knockout_round
            .push(KnockoutTie::new(home_team, away_team));
        self.matches.push(ContinentalMatch {
            home_team,
            away_team,
            stage: self.current_stage,
            date: ContinentalMatchweek::day(
                &Season::new(self.season_year),
                ContinentalMatchweek::FINAL,
                &[Weekday::Sat],
                0,
            ),
            match_id: String::new(),
            result: None,
        });
    }

    pub(super) fn maybe_advance_knockout(&mut self) {
        if self.knockout_round.is_empty() || !self.stage_complete() {
            return;
        }
        let Some(winners) = self
            .knockout_round
            .iter()
            .map(|t| t.winner)
            .collect::<Option<Vec<_>>>()
        else {
            return;
        };
        let pairs = || {
            winners
                .as_chunks::<2>()
                .0
                .iter()
                .map(|p| KnockoutTie::new(p[0], p[1]))
                .collect()
        };
        match self.current_stage {
            CompetitionStage::RoundOf32 if winners.len() == 8 => {
                let seeds = &self.groups[0].rows[..8];
                let ties = winners
                    .iter()
                    .rev()
                    .zip(seeds)
                    .map(|(&winner, seed)| KnockoutTie::new(winner, seed.team_id))
                    .collect();
                self.schedule_round(ties, CompetitionStage::RoundOf16, 27, 28);
            }
            CompetitionStage::RoundOf16 if winners.len() == 8 => {
                self.schedule_round(pairs(), CompetitionStage::QuarterFinals, 31, 32)
            }
            CompetitionStage::QuarterFinals if winners.len() == 4 => {
                self.schedule_round(pairs(), CompetitionStage::SemiFinals, 35, 36)
            }
            CompetitionStage::SemiFinals => self.schedule_final(&winners),
            _ => {}
        }
    }

    pub(super) fn archive_final(&mut self) {
        let Some((champion, runner_up)) = self.final_result() else {
            return;
        };
        if self.archive.iter().any(|a| a.year == self.season_year) {
            return;
        }
        let mut rounds = self.previous_rounds.clone();
        rounds.push((self.current_stage, self.knockout_round.clone()));
        let Some(final_date) = self
            .matches
            .iter()
            .find(|m| m.stage == CompetitionStage::Final)
            .map(|m| m.date)
        else {
            return;
        };
        self.archive.push(ContinentalArchive {
            settled: false,
            final_date,
            contributions: self.contributions.clone(),
            year: self.season_year,
            profile_version: self.profile_version,
            champion,
            runner_up,
            groups: self.groups.clone(),
            rounds,
            matches: self.matches.clone(),
        });
    }
}
