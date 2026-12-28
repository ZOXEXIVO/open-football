use crate::league::{LeagueStatistics, LeagueTable, Schedule};
use chrono::{Datelike, NaiveDate};
use log::debug;
use rustc_hash::FxHashMap;

#[derive(Debug, Clone)]
pub struct LeagueMilestones {
    pub all_time_records: AllTimeRecords,
    pub season_milestones: Vec<Milestone>,
    pub historic_champions: Vec<(u16, u32)>,
}

impl Default for LeagueMilestones {
    fn default() -> Self {
        Self::new()
    }
}

impl LeagueMilestones {
    pub fn new() -> Self {
        LeagueMilestones {
            all_time_records: AllTimeRecords::default(),
            season_milestones: Vec::new(),
            historic_champions: Vec::new(),
        }
    }

    pub fn check_records(&mut self, stats: &LeagueStatistics, table: &LeagueTable) {
        if let Some(leader) = table.rows.first() {
            if leader.points > self.all_time_records.most_points_in_season.1 {
                debug!(
                    "📊 NEW RECORD! Team {} has {} points!",
                    leader.team_id, leader.points
                );
                self.all_time_records.most_points_in_season = (leader.team_id, leader.points);
            }

            if leader.goal_scored > self.all_time_records.most_goals_in_season.1 {
                debug!(
                    "⚽ NEW RECORD! Team {} has scored {} goals!",
                    leader.team_id, leader.goal_scored
                );
                self.all_time_records.most_goals_in_season = (leader.team_id, leader.goal_scored);
            }
        }

        if let Some((player_id, goals)) = stats.top_scorer
            && goals > self.all_time_records.most_goals_by_player.1
        {
            debug!(
                "🎯 NEW RECORD! Player {} has scored {} goals!",
                player_id, goals
            );
            self.all_time_records.most_goals_by_player = (player_id, goals);
        }
    }

    pub fn check_season_milestones(
        &mut self,
        table: &LeagueTable,
        schedule: &Schedule,
        table_crown: bool,
    ) {
        if table_crown
            && !self.title_announced()
            && let Some(left) = Self::clinched(table, schedule)
        {
            let leader = &table.rows[0];
            self.announce_title(leader.team_id, leader.played, left);
        }

        for row in &table.rows {
            let matches_played = row.played;
            if row.lost == 0 && matches_played >= 10 {
                let milestone = Milestone {
                    milestone_type: MilestoneType::UnbeatenRun,
                    team_id: row.team_id,
                    description: format!("Unbeaten in {} matches", matches_played),
                    matches_played,
                };

                if !self.season_milestones.iter().any(|m| {
                    m.milestone_type == MilestoneType::UnbeatenRun && m.team_id == row.team_id
                }) {
                    self.season_milestones.push(milestone);
                    debug!(
                        "💪 Team {} is unbeaten after {} matches!",
                        row.team_id, matches_played
                    );
                }
            }
        }
    }

    fn title_announced(&self) -> bool {
        self.season_milestones
            .iter()
            .any(|m| m.milestone_type == MilestoneType::TitleWon)
    }

    pub(crate) fn announce_title(&mut self, team_id: u32, matches_played: u8, remaining: usize) {
        if !self.title_announced() {
            self.season_milestones.push(Milestone {
                milestone_type: MilestoneType::TitleWon,
                team_id,
                description: format!("Title won with {remaining} matches to spare!"),
                matches_played,
            });
        }
    }

    /// An unplayed fixture counts wherever it moved on the calendar. Points
    /// equality can only prove the title once all relevant results are fixed.
    fn clinched(table: &LeagueTable, schedule: &Schedule) -> Option<usize> {
        let (leader, rivals) = table.rows.split_first()?;
        if rivals.is_empty() || leader.played == 0 || schedule.tours.is_empty() {
            return None;
        }
        let mut left = FxHashMap::<u32, usize>::default();
        for game in schedule.tours.iter().flat_map(|tour| &tour.items) {
            if game.result.is_none() {
                *left.entry(game.home_team_id).or_default() += 1;
                *left.entry(game.away_team_id).or_default() += 1;
            }
        }
        let remaining = |id| left.get(&id).copied().unwrap_or_default();
        let points = usize::from(leader.effective_points());
        for rival in rivals {
            let available = remaining(rival.team_id) * usize::from(LeagueTable::WIN_POINTS);
            let maximum = (usize::from(rival.points) + available)
                .saturating_sub(usize::from(rival.points_deduction));
            if maximum > points
                || (maximum == points && (!left.is_empty() || table.tied_at(1).is_some()))
            {
                return None;
            }
        }
        Some(remaining(leader.team_id))
    }

    pub fn record_champion(&mut self, team_id: u32, date: NaiveDate) {
        let year = date.year() as u16;
        self.historic_champions.push((year, team_id));

        let consecutive_titles = self
            .historic_champions
            .iter()
            .rev()
            .take_while(|(_, id)| *id == team_id)
            .count();

        if consecutive_titles >= 3 {
            debug!(
                "👑 Dynasty! Team {} wins {} consecutive titles!",
                team_id, consecutive_titles
            );
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct AllTimeRecords {
    pub most_points_in_season: (u32, u8),
    pub most_goals_in_season: (u32, i32),
    pub fewest_goals_conceded: (u32, i32),
    pub most_goals_by_player: (u32, u16),
    pub longest_winning_streak: (u32, u8),
    pub longest_unbeaten_streak: (u32, u8),
}

#[derive(Debug, Clone)]
pub struct Milestone {
    pub milestone_type: MilestoneType,
    pub team_id: u32,
    pub description: String,
    pub matches_played: u8,
}

#[derive(Debug, Clone, PartialEq)]
pub enum MilestoneType {
    TitleWon,
    RelegationConfirmed,
    UnbeatenRun,
    WinningStreak,
    GoalRecord,
    PointsRecord,
}
