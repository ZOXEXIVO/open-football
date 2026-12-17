//! A request can end in a signature. The playing target survives it.
use super::CareerHistory;
use crate::TeamType;
use crate::club::player::events::{MatchOutcome, MatchParticipation};
use crate::club::player::mind::objective::{Measure, Objective};
use crate::club::player::mind::{GoalKind, PlayerMind};
use crate::club::player::statistics::AppearanceCompetition;
use chrono::NaiveDate;

#[derive(Clone, Copy, Debug, Default)]
pub struct Ambition {
    pub anywhere: Option<Target>,
    pub home: Option<Target>,
    last: Option<(NaiveDate, u32)>,
}

#[derive(Clone, Copy, Debug)]
pub struct Target {
    pub measure: Measure,
    pub asked: NaiveDate,
    pub progress: u32,
    pub target: u32,
    pub delivered: Option<(NaiveDate, u32)>,
}

impl Measure {
    pub(crate) fn credit(self, game: &MatchOutcome<'_>) -> u32 {
        match self {
            Self::Minutes => u32::from(game.stats.minutes_played),
            Self::Starts(shirt) if game.slot == Some(shirt) => {
                u32::from(matches!(game.participation, MatchParticipation::Starter))
            }
            _ => 0,
        }
    }
}

impl Ambition {
    pub(crate) fn new_game(&mut self, game: &MatchOutcome<'_>) -> bool {
        let Some(row) = &game.appearance else {
            return false;
        };
        if row.appearances == 0
            || row.context.team_type != Some(TeamType::Main)
            || row.context.national_side.is_some()
            || row.context.competition == Some(AppearanceCompetition::Friendly)
            || self.last.is_some_and(|(date, team)| {
                date > game.date || date == game.date && team == game.team_id
            })
        {
            return false;
        }
        // The ordered result pass has at most one team sheet per side and day.
        self.last = Some((game.date, game.team_id));
        true
    }
}

impl CareerHistory {
    pub(crate) fn remember_target(&mut self, aim: Objective) {
        if !matches!(aim.measure, Measure::Minutes | Measure::Starts(_)) || aim.target == 0 {
            return;
        }
        let target = Target {
            measure: aim.measure,
            asked: aim.chosen,
            progress: aim.progress,
            target: aim.target,
            delivered: None,
        };
        let at_home = self.owner == 0 || aim.club == self.owner;
        if at_home
            && matches!(
                aim.reason,
                GoalKind::WinBackMyPlace | GoalKind::HoldOntoMyPlace | GoalKind::PlayInMyBestRole
            )
        {
            Target::request(&mut self.football.home, target);
        }
        if aim.accepts_placement() || aim.reason == GoalKind::PlayFirstTeamFootball {
            Target::request(&mut self.football.anywhere, target);
        }
    }
}

impl Target {
    fn request(current: &mut Option<Self>, request: Self) {
        if current.is_none_or(|t| t.delivered.is_some_and(|(day, _)| day < request.asked)) {
            *current = Some(request);
        }
    }

    fn record(&mut self, game: &MatchOutcome<'_>) -> Option<f32> {
        let gain = self.measure.credit(game);
        if game.date < self.asked || self.delivered.is_some() || gain == 0 {
            return None;
        }
        self.progress = self.progress.saturating_add(gain);
        if self.progress >= self.target {
            self.delivered = Some((game.date, game.club_id));
            Some(1.0)
        } else {
            // The goal stack stores integer percentages. A missing minute matters.
            Some((self.progress as f32 / self.target as f32).min(0.99))
        }
    }
}

impl PlayerMind {
    pub(crate) fn credited_start_run(&mut self, game: &MatchOutcome<'_>) -> bool {
        if !self.career.observe_football(game) {
            return false;
        }
        let h = &mut self.career.history;
        let home = h.owner == 0 || h.owner == game.club_id;
        let mut won = false;
        for (target, kind) in [
            (
                h.football.anywhere.as_mut(),
                GoalKind::PlayFirstTeamFootball,
            ),
            (
                h.football.home.as_mut().filter(|_| home),
                GoalKind::WinBackMyPlace,
            ),
        ] {
            let Some(t) = target else { continue };
            let Some(progress) = t.record(game) else {
                continue;
            };
            if let Some(goal) = self.organs.goals.get_mut(kind) {
                goal.set_progress(progress);
            }
            if home
                && kind == GoalKind::WinBackMyPlace
                && let Some(goal) = self.organs.goals.get_mut(GoalKind::HoldOntoMyPlace)
            {
                goal.set_progress(progress);
            }
            won |= t.delivered.is_some() && t.target > 1 && matches!(t.measure, Measure::Starts(_));
        }
        won
    }
}
