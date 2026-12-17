use super::{
    Action, CareerComparison, Deliberation, GoalKind, Measure, Objective, Player, Priorities,
};
use crate::club::player::model::placement::{LoanAim, LoanRoute};
use chrono::{Duration, NaiveDate};

impl Player {
    /// The owner has just decided whether the projected job is actually open.
    /// Reconsider it while his own assessment of the spell is still current.
    pub(crate) fn review_return_objective(&mut self, club: u32, retained: bool, day: NaiveDate) {
        if !CareerComparison::enabled()
            || !self.can_seek_football_move(day)
            || self.move_is_agreed()
            || self.pending_pre_contract().is_some()
        {
            return;
        }
        let Some(review) = self.reviewed_placement(club, day) else {
            return;
        };
        let s = self.mind_situation(day, 0, "");
        let choice = Deliberation {
            player: self,
            situation: &s,
            club,
            date: day,
        };
        let opening = retained && review.home_share.is_some_and(|share| share >= 0.25);
        let blocked = self.mind.career.history.unresolved.is_some();
        let wants_exit = blocked && Priorities::read(self, &s).prefers_exit(self, &s);
        let (goal, action, fallback) = match review.prefers {
            LoanRoute::Permanent => (
                GoalKind::PlayFirstTeamFootball,
                Action::Move,
                Action::DiscussRole,
            ),
            LoanRoute::Restart => (
                GoalKind::WinBackMyPlace,
                Action::DiscussRole,
                Action::SeekAssessment,
            ),
            _ if opening => (
                GoalKind::WinBackMyPlace,
                Action::Compete,
                Action::DiscussRole,
            ),
            _ if wants_exit => (
                GoalKind::PlayFirstTeamFootball,
                Action::Move,
                Action::SeekPlacement,
            ),
            LoanRoute::Audition | LoanRoute::SeekEvidence if !review.underused => (
                GoalKind::WinBackMyPlace,
                Action::DiscussRole,
                Action::SeekPlacement,
            ),
            _ => (GoalKind::GoOutOnLoan, Action::SeekPlacement, Action::Move),
        };
        let mut aim = choice.nominate(goal, action, Measure::Starts(review.duty), 4, 0.82);
        aim.fallback = Some(fallback);
        if action == Action::DiscussRole {
            aim.review = day + Duration::days(21);
        }
        if action != Action::DiscussRole && !opening {
            self.mind.career.align_plan(&mut aim, &s, day);
        }
        self.mind.career.objective = Some(aim);
    }
}

impl Deliberation<'_> {
    pub(super) fn placement(&self) -> Option<Objective> {
        let loan = self.player.placement()?;
        if self.club != loan.id.borrower || self.date >= loan.id.expires {
            return None;
        }
        if loan.underused(self.date) {
            let weight = Priorities::read(self.player, self.situation);
            let mut aim = self.nominate(
                GoalKind::WinBackMyPlace,
                Action::DiscussRole,
                Measure::Starts(loan.duty),
                2,
                0.80 + 0.15 * weight.football,
            );
            aim.review = (self.date + Duration::days(21)).min(loan.id.expires);
            aim.fallback = Some(Action::SeekAssessment);
            return Some(aim);
        }
        if loan.review_on <= self.date {
            return None;
        }
        let reason = match loan.aim {
            LoanAim::Return => GoalKind::ProveMyselfAtMyParentClub,
            LoanAim::Rebuild => GoalKind::WinBackMyPlace,
            LoanAim::FindEmployer => GoalKind::StepUpToABiggerClub,
            LoanAim::Stay => GoalKind::StayAtThisClub,
            LoanAim::Cover | LoanAim::Establish => GoalKind::PlayFirstTeamFootball,
        };
        let (measure, target) = if loan.aim == LoanAim::Cover {
            (Measure::Starts(loan.duty), 1)
        } else if loan.aim == LoanAim::Rebuild {
            (Measure::Minutes, 270)
        } else {
            (Measure::Work(loan.focus), 4)
        };
        let mut aim = self.nominate(reason, Action::Compete, measure, target, loan.challenge());
        aim.review = loan.review_on;
        Some(aim)
    }
}
