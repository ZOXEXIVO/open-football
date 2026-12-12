use super::{Action, Deliberation, GoalKind, ManagerPromiseKind, Measure, Objective};
use chrono::Duration;

impl Deliberation<'_> {
    pub(super) fn competition(&self) -> Option<Objective> {
        let s = self.situation;
        if let Some(end) = s.promotion_until.filter(|end| *end >= self.date)
            && s.is_regular_here()
        {
            let mut aim = self.nominate(
                GoalKind::StayAtThisClub,
                Action::FinishCampaign,
                Measure::Promotion,
                1,
                0.8,
            );
            aim.review = end + Duration::days(1);
            aim.fallback = Some(Action::Move);
            return Some(aim);
        }
        if let Some(aim) = self.recovery() {
            return Some(aim);
        }
        let mind = &self.player.mind;
        if s.age >= 30
            && mind.career.honours == 0
            && (s.ambition >= 14.0 || mind.goals().live().any(|g| g.kind == GoalKind::WinATrophy))
        {
            let mut aim = self.nominate(
                GoalKind::WinATrophy,
                Action::EarnHonour,
                Measure::Honours,
                1,
                0.65,
            );
            aim.fallback = Some(Action::Compete);
            return Some(aim);
        }
        None
    }

    fn recovery(&self) -> Option<Objective> {
        let p = self.player;
        let s = self.situation;
        let facts = p.mind.career.football;
        let relegated = facts.relegated?;
        if !(0..=120).contains(&(self.date - relegated).num_days())
            || facts.closed_on.is_some()
            || !s.is_first_choice()
            || !s.in_first_team
        {
            return None;
        }
        let proposal = p.promises.iter().find(|promise| {
            promise.origin.registration == p.registration
                && promise.made_on >= relegated
                && promise.made_on <= self.date
                && promise.deadline > self.date
                && matches!(
                    promise.kind,
                    ManagerPromiseKind::StartingRole | ManagerPromiseKind::TacticalRole
                )
        })?;
        let mut aim = self.nominate(
            GoalKind::StayAtThisClub,
            Action::LeadRecovery,
            Measure::Promotion,
            1,
            0.81,
        );
        aim.review = proposal.deadline.min(relegated + Duration::days(120));
        aim.fallback = Some(Action::Move);
        Some(aim)
    }
}
