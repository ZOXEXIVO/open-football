//! What the player has actually offered to discuss. A club's approval and
//! financial commitment are separate decisions.
use super::{MindSituation, Objective, Player, Priorities};
use crate::club::player::mind::access::{FootballWait, Obstacle};
use crate::club::player::transfer::LevelFloor;
use crate::transfers::loan::LoanTerm;
use chrono::{Duration, NaiveDate};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoanDuty {
    Starter,
    Rotation,
    Deputy,
    InjuryCover,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LoanPreference {
    pub preferred: LoanDuty,
    pub alternative: Option<LoanDuty>,
    pub short_cover: bool,
    pub lower_division: Option<u16>,
    pub offered: NaiveDate,
    pub expires: NaiveDate,
    pub through: NaiveDate,
}

impl LoanPreference {
    pub fn considers(self, job: LoanDuty, term: LoanTerm) -> bool {
        self.offered <= term.start
            && term.start <= self.expires
            && term.start < term.end
            && term.end <= self.through
            && (job == LoanDuty::Starter
                || job == self.preferred
                || self.alternative == Some(job)
                || job == LoanDuty::InjuryCover
                    && self.short_cover
                    && term.end <= term.start + Duration::days(120))
    }
}

impl LevelFloor {
    /// Apply to a copy for a particular loan. All other appraisals use
    /// the original standing and tolerance, including any purchase option.
    pub fn for_loan(
        mut self,
        permission: Option<LoanPreference>,
        job: LoanDuty,
        term: LoanTerm,
    ) -> Self {
        if let Some(level) = permission
            .filter(|p| p.considers(job, term))
            .and_then(|p| p.lower_division)
        {
            self.tolerance = self.tolerance.max(self.standing - f32::from(level));
        }
        self
    }
}

impl Player {
    pub(super) fn loan_choice(
        &self,
        aim: Objective,
        s: &MindSituation,
        date: NaiveDate,
    ) -> Option<LoanPreference> {
        let history = &self.mind.career.history;
        if !aim.accepts_placement()
            || !self.can_seek_football_move(date)
            || aim.club != history.owner
            || aim.review < date
            || !s.access.available
            || s.is_on_loan
            || s.is_regular_here()
            || s.access.internal
            || s.access.trial.is_some_and(|t| t.until > date)
            || self.move_is_agreed()
        {
            return None;
        }
        let deal = self.contract.as_ref()?;
        let through = (deal.expiration - Duration::days(1)).min(date + Duration::days(400));
        if through <= date {
            return None;
        }
        let failed = history.outreach.filter(|r| r.due <= date);
        let no_job = failed.is_some_and(|r| {
            matches!(
                r.obstacle,
                Obstacle::Vacancy | Obstacle::Window | Obstacle::Refusal
            )
        });
        let rounds = failed.map_or(0, |r| r.attempts);
        let p = Priorities::read(self, s);
        let wait = p.cost_of_wait(self, s);
        let missed =
            history.missed_trial.is_some() || history.last_loan.is_some_and(|l| l.unused());
        let push = p.football
            + 0.35 * wait
            + 0.15 * (1. - p.trust)
            + 0.12 * s.contract_pressure()
            + if missed { 0.15 } else { 0.0 };
        let prolonged = (history.wait() >= FootballWait::WidenSearch || wait >= 0.60)
            && push > 0.38 + 0.28 * p.ties + 0.14 * p.security;
        let lower = deal.salary > 0
            && (no_job || prolonged)
            && !s.access.cover
            && push > 0.26 + 0.34 * p.ties + 0.10 * p.security;
        let flexible = lower
            && (rounds > 1 || history.failed_windows > 0 || prolonged)
            && push > 0.38 + 0.25 * p.ties
            && s.own_expected_start_share < 0.7;
        let keeper = self.position().is_goalkeeper();
        let lower_division = lower.then(|| {
            let ordinary = self.level_floor(date, s.division_reputation);
            (ordinary.floor() - LevelFloor::STEP_DOWN).max(0.) as u16
        });
        let preferred = if keeper || s.own_expected_start_share >= 0.5 {
            LoanDuty::Starter
        } else {
            LoanDuty::Rotation
        };
        let alternative = if !flexible || history.last_loan.is_some_and(|l| l.unused()) {
            None
        } else if keeper {
            Some(LoanDuty::Deputy)
        } else if preferred == LoanDuty::Starter {
            Some(LoanDuty::Rotation)
        } else {
            None
        };
        let preference = LoanPreference {
            preferred,
            alternative,
            short_cover: flexible,
            lower_division,
            offered: date,
            expires: aim.review.min(date + Duration::days(42)),
            through,
        };
        // Leave the original dates intact while an unchanged proposal is live.
        if let Some(old) = history.preference
            && old.expires >= date
            && old.through <= through
            && old.expires <= aim.review
            && old.preferred == preferred
            && old.alternative == alternative
            && old.lower_division == lower_division
            && old.short_cover == flexible
        {
            return Some(old);
        }
        Some(preference)
    }
}
