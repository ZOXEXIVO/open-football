use super::VisionPlayingStyle;
use crate::r#match::MatchResult;
use crate::utils::DateUtils;
use crate::{StaffPosition, Team};
use chrono::NaiveDate;
use rustc_hash::FxHashMap;
use std::collections::VecDeque;

#[derive(Clone, Copy, Debug, Default)]
pub struct StyleSample {
    pub retention: f32,
    pub progression: f32,
    pub high_regains: f32,
    pub pressures: f32,
    pub rapid_entries: f32,
    pub box_entries: f32,
    pub expected_goals: f32,
    pub conceded: f32,
}

impl StyleSample {
    fn drag(self, brief: VisionPlayingStyle) -> f32 {
        // Each component is measured against a per-match or per-possession
        // target. A high count on one dimension cannot cover zero on another.
        let pair = |a: f32, b: f32| ((1.0 - a).max(0.0) + (1.0 - b).max(0.0)) * 1.5;
        match brief {
            VisionPlayingStyle::Balanced => 0.0,
            VisionPlayingStyle::AttackingFootball => {
                pair(self.box_entries / 9.0, self.expected_goals / 1.5)
            }
            VisionPlayingStyle::Possession => pair(self.retention / 0.8, self.progression / 24.0),
            VisionPlayingStyle::HighPressing => {
                pair(self.high_regains / 0.20, self.pressures / 45.0)
            }
            VisionPlayingStyle::CounterAttack => {
                pair(self.rapid_entries / 0.15, self.expected_goals / 1.2)
            }
            VisionPlayingStyle::DirectPlay => pair(self.progression / 28.0, self.box_entries / 8.0),
            VisionPlayingStyle::DefensiveSolid => (self.conceded - 0.8).clamp(0.0, 3.0),
        }
    }

    fn from_result(result: &MatchResult, home: bool, strength_gap: f32) -> Option<Self> {
        let raw = result.details.as_ref()?;
        // Never assess a side's usual football on a red card, a mismatch
        // or a game whose competitive passages are too short.
        if strength_gap.abs() > 0.30 || raw.player_stats.values().any(|line| line.red_cards > 0) {
            return None;
        }
        let regains = raw.tally.regains[usize::from(!home)];
        if regains.total < 6 {
            return None;
        }
        let players = if home {
            &raw.left_team_players
        } else {
            &raw.right_team_players
        };
        let mut sample = Self {
            high_regains: regains.high as f32 / regains.total as f32,
            rapid_entries: regains.rapid_entries as f32 / regains.total as f32,
            ..Default::default()
        };
        let mut passes = 0.0_f32;
        for (id, line) in &raw.player_stats {
            if players.main.contains(id) || players.substitutes_used.contains(id) {
                passes += line.passes_attempted as f32;
                sample.retention += line.passes_completed as f32;
                sample.progression +=
                    f32::from(line.progressive_passes) + f32::from(line.progressive_carries);
                sample.pressures += f32::from(line.pressures);
                sample.box_entries += f32::from(line.passes_into_box);
                sample.expected_goals += line.xg;
            } else {
                sample.conceded += line.xg;
            }
        }
        if passes < 20.0 {
            return None;
        }
        sample.retention /= passes;
        Some(sample)
    }
}

/// A rolling sample belongs to one tenure. Youth minutes belong to the
/// club and are retained across changes of coach and the sale of a player.
#[derive(Debug, Default, Clone)]
pub struct StyleEvidence {
    manager: Option<u32>,
    samples: VecDeque<StyleSample>,
    minutes: u32,
    youth_minutes: u32,
    academy_minutes: FxHashMap<u32, u32>,
}

impl StyleEvidence {
    pub fn record(&mut self, manager: Option<u32>, sample: StyleSample) {
        if self.manager != manager {
            self.samples.clear();
            self.manager = manager;
        }
        if self.samples.len() == 12 {
            self.samples.pop_front();
        }
        self.samples.push_back(sample);
    }

    pub fn observe(&mut self, team: &Team, result: &MatchResult, date: NaiveDate, opponent: f32) {
        let Some(raw) = result.details.as_ref() else {
            return;
        };
        let manager = team
            .staffs
            .find_by_position(StaffPosition::Manager)
            .map(|coach| coach.id);
        let home = team.id == result.home_team_id;
        if let Some(sample) =
            StyleSample::from_result(result, home, team.reputation.overall_score() - opponent)
        {
            self.record(manager, sample);
        }
        for player in team.players.iter() {
            let Some(stats) = raw.player_stats.get(&player.id) else {
                continue;
            };
            let minutes = u32::from(stats.minutes_played);
            self.minutes += minutes;
            if DateUtils::age(player.birth_date, date) <= 21 {
                self.youth_minutes += minutes;
                let local = match (
                    player.statistics_history.origin_team_slug(),
                    player.statistics_history.active_team_slug(),
                ) {
                    (Some(origin), Some(current)) => origin == current,
                    _ => player.last_transfer_date.is_none(),
                };
                if local {
                    *self.academy_minutes.entry(player.id).or_default() += minutes;
                }
            }
        }
    }

    pub fn drag(&self, manager: Option<u32>, brief: VisionPlayingStyle) -> Option<i32> {
        if self.manager != manager || self.samples.len() < 4 {
            return None;
        }
        Some(
            (self.samples.iter().map(|s| s.drag(brief)).sum::<f32>() / self.samples.len() as f32)
                .round() as i32,
        )
    }

    pub fn youth_share(&self) -> f32 {
        self.youth_minutes as f32 / self.minutes.max(1) as f32
    }
    pub fn academy_progress(&self) -> u32 {
        self.academy_minutes
            .values()
            .filter(|minutes| **minutes >= 270)
            .count() as u32
    }
    pub fn close_season(&mut self) {
        self.minutes = 0;
        self.youth_minutes = 0;
        self.academy_minutes.clear();
    }
}
