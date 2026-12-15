//! The player's own trade-off between a job, a spell elsewhere and waiting.
use super::{Action, Deliberation, GoalKind, Measure, MindSituation, Objective, Player};
use crate::club::player::mind::access::{Blockage, CareerAnswer};
use chrono::{Duration, NaiveDate};

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Extension {
    Ordinary,
    OneYear,
    Decline,
}

impl Player {
    pub(crate) fn extension_choice(&self, date: NaiveDate) -> Extension {
        let history = &self.mind.career.history;
        if self.contract.is_none() || history.unresolved.is_none() {
            return Extension::Ordinary;
        }
        let mut s = self.mind_situation(date, 0, "");
        s.access = history.home;
        let weights = Priorities::read(self, &s);
        if weights.values_cover(&s, history.waiting_days)
            || s.access.internal
            || s.access.trial.is_some_and(|t| t.until > date)
            || self.placement().is_some_and(|l| {
                !l.underused(date)
                    && (l.opportunities.starts >= 2 || l.opportunities.minutes >= 180)
            })
        {
            return Extension::Ordinary;
        }
        if self
            .mind
            .career
            .objective
            .is_some_and(|aim| aim.action == Action::Move)
            || weights.prefers_exit(self, &s)
                && (history.waiting_days >= 90
                    || history.failed_windows > 0
                    || history.missed_trial.is_some())
        {
            return Extension::Decline;
        }
        if weights.football > 0.35 || history.waiting_days > 42 {
            return Extension::OneYear;
        }
        Extension::Ordinary
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Priorities {
    pub football: f32,
    pub security: f32,
    pub ties: f32,
    pub trust: f32,
}

impl Priorities {
    pub(crate) fn read(p: &Player, s: &MindSituation) -> Self {
        let pressure = |goal| p.mind.pressure_of(goal);
        let role = pressure(GoalKind::PlayFirstTeamFootball)
            .max(pressure(GoalKind::WinBackMyPlace))
            .max(s.own_expected_start_share);
        let ties = (s.loyalty_drive() * 0.6
            + pressure(GoalKind::StayAtThisClub) * 0.25
            + if s.heart_club != 0 && s.access.club == s.heart_club {
                0.15
            } else {
                0.0
            })
        .min(1.0);
        let trust = (0.5
            + p.happiness.factors.promise_trust * 0.05
            + p.happiness.factors.manager_relationship * 0.02)
            .clamp(0.0, 1.0);
        let football = 0.22 + 0.32 * s.ambition_drive() + 0.30 * role + 0.16 * s.diligence();
        let security = 0.35 * s.career_spent()
            + 0.30 * (1.0 - s.ambition_drive())
            + 0.35 * s.contract_pressure();
        Self {
            football,
            security,
            ties,
            trust,
        }
    }

    pub(crate) fn job(self, role: f32, secure: bool) -> f32 {
        (role - 0.5) * 0.25 * self.football + if secure { self.security * 0.09 } else { 0.0 }
    }

    fn values_cover(self, s: &MindSituation, waiting: u16) -> bool {
        let support = (s.coaching_ceiling / 20.0).clamp(0.0, 1.0);
        s.access.cover
            && 0.60 * self.ties + 0.18 * self.trust + 0.12 * support + 0.25 * self.security
                > self.football + 0.10 + f32::from(waiting.saturating_sub(42)) / 230.0
    }

    pub(super) fn prefers_exit(self, player: &Player, s: &MindSituation) -> bool {
        let history = &player.mind.career.history;
        let waiting = (f32::from(history.waiting_days) / 300.0).min(1.5);
        let failures = f32::from(history.failed_windows.min(3));
        let urgent = (1..=270).contains(&s.contract_days_left);
        let returned = history.last_loan.is_some_and(|l| l.unused());
        let kept_out = history
            .answer
            .is_some_and(|(_, reply, _)| reply == CareerAnswer::NeedCover)
            && history.home.minutes == 0;
        let lost =
            history.missed_trial.is_some() || player.mind.career.football.closed_on.is_some();
        let cost = 0.40 * waiting
            + 0.16 * failures
            + 0.20 * s.career_spent()
            + 0.30 * self.football
            + 0.14 * (1.0 - self.trust)
            + if kept_out { 0.16 * waiting } else { 0.0 }
            + if lost || returned { 0.18 } else { 0.0 }
            + if urgent { 0.45 } else { 0.0 };
        cost > 0.52 + 0.26 * self.ties + 0.10 * self.security
    }
}

impl Deliberation<'_> {
    pub(super) fn access(&self) -> Option<Objective> {
        let s = self.situation;
        let a = s.access;
        let p = self.player;
        if s.is_on_loan
            || self.club != a.club
            || !a.available
            || !a.settled
            || p.contract.is_none()
            || p.move_is_agreed()
            || p.pending_pre_contract().is_some()
        {
            return None;
        }
        let position = p.position();
        let (measure, target) = if position.is_goalkeeper() {
            (Measure::Starts(position), 3)
        } else {
            (Measure::Minutes, 270)
        };
        let history = &p.mind.career.history;
        if s.is_regular_here() {
            return Some(self.nominate(
                GoalKind::StayAtThisClub,
                Action::Compete,
                measure,
                target,
                0.3,
            ));
        }
        if let Some(trial) = a.trial.filter(|t| t.until > self.date && !t.delivered()) {
            let mut choice = self.nominate(
                GoalKind::PlayInMyBestRole,
                Action::TryRole(trial.position),
                Measure::Starts(trial.position),
                2,
                0.92,
            );
            choice.review = trial.until;
            choice.fallback = Some(Action::SeekPlacement);
            return Some(choice);
        }
        if history.unresolved.is_none() && a.cause.is_none() {
            return None;
        }
        let weights = Priorities::read(p, s);
        let (goal, action, fallback, strength) = if a.internal {
            (
                GoalKind::WinBackMyPlace,
                Action::Compete,
                Action::DiscussRole,
                0.82,
            )
        } else if weights.values_cover(s, history.waiting_days) {
            (
                GoalKind::StayAtThisClub,
                Action::Settle,
                Action::DiscussRole,
                0.85,
            )
        } else if weights.prefers_exit(p, s) {
            (
                GoalKind::PlayFirstTeamFootball,
                Action::Move,
                Action::SeekPlacement,
                0.88,
            )
        } else {
            let displaced = history.cause == Some(Blockage::SeniorOmissions)
                && s.own_expected_start_share >= 0.45;
            let goal = if displaced {
                GoalKind::WinBackMyPlace
            } else {
                GoalKind::GoOutOnLoan
            };
            (
                goal,
                Action::SeekPlacement,
                Action::Move,
                0.70 + weights.football * 0.20,
            )
        };
        let mut aim = self.nominate(goal, action, measure, target, strength);
        aim.fallback = Some(fallback);
        if matches!(action, Action::SeekPlacement | Action::Move) {
            aim.review = aim
                .review
                .min(self.date + Duration::days(i64::from(s.days_to_main_window_close) + 1));
        }
        Some(aim)
    }
}
