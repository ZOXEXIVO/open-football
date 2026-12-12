use super::{Action, Deliberation, GoalKind, Measure, Objective};
use crate::club::player::model::placement::LoanAim;

impl Deliberation<'_> {
    pub(super) fn placement(&self) -> Option<Objective> {
        let loan = self.player.placement()?;
        if self.club != loan.id.borrower
            || loan.review_on <= self.date
            || self.date > loan.id.expires
        {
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
