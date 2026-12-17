//! The player's own trade-off between a job, a spell elsewhere and waiting.
use super::{Action, Deliberation, GoalKind, Measure, MindSituation, Objective, Player};
use crate::club::player::mind::access::{Blockage, CareerAnswer, FootballWait};
use crate::club::player::model::ManagerPromiseKind;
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
    /// Use completed birthdays. Counting 365-day seasons brings the first
    /// senior review forward by several days after leap years.
    pub(crate) fn career_age(&self, date: NaiveDate) -> u8 {
        date.years_since(self.birth_date)
            .unwrap_or(0)
            .min(u32::from(u8::MAX)) as u8
    }

    /// Competitive first-team work in this registration or a concrete role the
    /// club offered. A youth start, a cameo or a positional trial is not one.
    pub(crate) fn has_senior_commitment(&self, date: NaiveDate) -> bool {
        let record = self.mind.career.football;
        record.minutes >= 270
            || record.starts_in_goal >= 3
            || self.promises.iter().any(|promise| {
                promise.origin.registration == self.registration
                    && promise.made_on <= date
                    && date <= promise.deadline
                    && matches!(
                        promise.kind,
                        ManagerPromiseKind::StartingRole | ManagerPromiseKind::PlayingTime
                    )
            })
            || self.contract_loan.as_ref().is_some_and(|loan| {
                loan.started.is_none_or(|start| start <= date)
                    && date < loan.expiration
                    && (loan
                        .loan_playing_time
                        .as_ref()
                        .is_some_and(|r| r.share > 0.0)
                        || loan.loan_min_appearances.is_some_and(|n| n > 0))
            })
    }

    /// In his first senior year give a newcomer time to find his place.
    /// Someone who has no games at any level can seek a loan sooner.
    pub(crate) fn can_seek_football_move(&self, date: NaiveDate) -> bool {
        let age = self.career_age(date);
        if age != MindSituation::SENIOR_AMBITION_AGE {
            return age > MindSituation::SENIOR_AMBITION_AGE;
        }
        let h = &self.mind.career.history;
        self.has_senior_commitment(date)
            || h.wait() >= FootballWait::AskForMinutes
            || h.wait() >= FootballWait::ClarifyRole
                && matches!(
                    h.home.cause,
                    Some(Blockage::NoProgramme | Blockage::DevelopmentOmissions)
                )
                && h.home.minutes == 0
    }

    pub(crate) fn extension_choice(&self, date: NaiveDate) -> Extension {
        let history = &self.mind.career.history;
        if self.contract.is_none()
            || history.unresolved.is_none()
            || !self.can_seek_football_move(date)
        {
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
        if history.wait() == FootballWait::ReviewCareer {
            return weights.review_contract(&s);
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
    fn review_contract(self, s: &MindSituation) -> Extension {
        let security = self.security + 0.20 * s.wage_standing + 0.30 * self.ties;
        if self.football + 0.18 * (1.0 - self.trust) > security {
            Extension::Decline
        } else {
            Extension::OneYear
        }
    }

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

    pub(super) fn cost_of_wait(self, player: &Player, s: &MindSituation) -> f32 {
        let share = if s.access.minutes > 0 && s.has_playing_view() {
            s.starter_ratio
        } else {
            0.0
        };
        player
            .mind
            .career
            .history
            .waiting_cost(s.career_spent(), self.football, share)
    }

    pub(super) fn prefers_exit(self, player: &Player, s: &MindSituation) -> bool {
        let history = &player.mind.career.history;
        let review = history.wait();
        let cost_of_wait = self.cost_of_wait(player, s);
        let urgent = (1..=270).contains(&s.contract_days_left);
        let returned = history.last_loan.is_some_and(|l| l.unused());
        let kept_out = history
            .answer
            .is_some_and(|(_, reply, _)| reply == CareerAnswer::NeedCover)
            && history.home.minutes == 0;
        let lost =
            history.missed_trial.is_some() || player.mind.career.football.closed_on.is_some();
        // The parent has already asked him to pass up a move to provide cover.
        let patience = if kept_out { 2.6 } else { 1.18 };
        let cost = patience * cost_of_wait
            + 0.30 * self.football
            + 0.14 * (1.0 - self.trust)
            + if review >= FootballWait::ConsiderSale {
                0.18
            } else {
                0.0
            }
            + if lost || returned { 0.18 } else { 0.0 }
            + if urgent { 0.45 } else { 0.0 };
        cost > 0.52
            + 0.26 * self.ties
            + 0.10 * self.security
            + 0.10 * (s.wage_standing - 0.5).max(0.0)
    }
}

impl Deliberation<'_> {
    /// A young player can accept a trial or ask why an agreed role vanished
    /// without treating his development season as a failed transfer window.
    pub(super) fn academy_role(&self) -> Option<Objective> {
        let s = self.situation;
        let p = self.player;
        if let Some((shirt, until)) = p.accepted_trial(self.date) {
            let mut aim = self.nominate(
                GoalKind::PlayInMyBestRole,
                Action::TryRole(shirt),
                Measure::Starts(shirt),
                2,
                0.90,
            );
            aim.review = until;
            return Some(aim);
        }
        if s.access.club != self.club
            || !s.access.available
            || p.move_is_agreed()
            || s.is_regular_here()
        {
            return None;
        }
        let displaced = p.has_senior_commitment(self.date)
            && (s.access.cause == Some(Blockage::SeniorOmissions)
                || p.placement().is_some_and(|loan| loan.underused(self.date)));
        let clarify = s.considers_senior_football()
            && p.mind.career.history.wait() >= FootballWait::ClarifyRole;
        if displaced || clarify {
            return Some(self.nominate(
                GoalKind::WinTheManagersTrust,
                Action::DiscussRole,
                Measure::Minutes,
                90,
                0.72,
            ));
        }
        if let Some(loan) = p.placement() {
            return Some(self.nominate(
                GoalKind::KeepImproving,
                Action::Practise(loan.focus),
                Measure::Work(loan.focus),
                4,
                0.6,
            ));
        }
        (s.access.settled && s.access.cause.is_some()).then(|| {
            self.nominate(
                GoalKind::KeepImproving,
                Action::SeekAssessment,
                Measure::Contacts,
                1,
                0.55,
            )
        })
    }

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
        Some(self.respond_to_wait(measure, target))
    }

    fn respond_to_wait(&self, measure: Measure, target: u32) -> Objective {
        let s = self.situation;
        let a = s.access;
        let p = self.player;
        let history = &p.mind.career.history;
        let weights = Priorities::read(p, s);
        let wait = history.wait();
        let review_cover = weights.values_cover(s, 42)
            && wait < FootballWait::SeekLoan
            && history.failed_windows == 0
            && history.missed_trial.is_none()
            && s.contract_days_left > 270;
        let (goal, action, fallback, strength) = if a.internal {
            (
                GoalKind::WinBackMyPlace,
                Action::Compete,
                Action::DiscussRole,
                0.82,
            )
        } else if review_cover && wait == FootballWait::ClarifyRole {
            (
                GoalKind::WinBackMyPlace,
                Action::DiscussRole,
                Action::SeekPlacement,
                0.86,
            )
        } else if wait < FootballWait::AskForMinutes
            && weights.values_cover(s, history.waiting_days)
        {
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
            let displaced = wait < FootballWait::SeekLoan
                && (review_cover
                    || history.cause == Some(Blockage::SeniorOmissions)
                        && s.own_expected_start_share >= 0.45);
            let goal = if displaced {
                GoalKind::WinBackMyPlace
            } else {
                GoalKind::GoOutOnLoan
            };
            (
                goal,
                Action::SeekPlacement,
                Action::Move,
                0.70 + weights.football * 0.20
                    + if wait >= FootballWait::SeekLoan {
                        0.08
                    } else {
                        0.0
                    },
            )
        };
        let mut aim = self.nominate(goal, action, measure, target, strength);
        aim.fallback = Some(fallback);
        if matches!(action, Action::SeekPlacement | Action::Move) {
            aim.review = aim
                .review
                .min(self.date + Duration::days(i64::from(s.days_to_main_window_close) + 1));
        }
        aim
    }
}
