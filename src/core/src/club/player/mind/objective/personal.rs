use super::{
    Action, CareerArc, CareerComparison, Deliberation, GoalKind, ManagerPromiseKind, Measure,
    MindSituation, Objective, Player,
};
use crate::HappinessEventType;
use crate::club::player::interaction::InteractionTopic;
use chrono::NaiveDate;

impl Player {
    pub(crate) fn led_as_deputy(&mut self, date: NaiveDate) {
        if CareerComparison::enabled() {
            self.mind.career.football.deputy_win = Some(date);
        }
    }

    pub(super) fn update_isolation(&mut self, situation: &MindSituation, date: NaiveDate) {
        let since = &mut self.mind.career.football.isolated_since;
        if !situation.is_culturally_isolated()
            || self
                .happiness
                .has_recent_event(&HappinessEventType::SettledIntoSquad, 14)
        {
            *since = None;
        } else if self
            .happiness
            .has_recent_event(&HappinessEventType::CloseFriendSold, 28)
            && self
                .happiness
                .has_recent_event(&HappinessEventType::FeelingIsolated, 60)
        {
            since.get_or_insert(date);
        }
    }

    pub(crate) fn can_offer_leadership(&self, manager: u32, day: NaiveDate) -> bool {
        self.squad_standing_view
            .is_some_and(|s| s.head_coach_id == manager && s.is_vice_captain && !s.is_captain)
            && self
                .mind
                .career
                .football
                .deputy_win
                .is_some_and(|win| (0..=90).contains(&(day - win).num_days()))
            && !self.is_being_moved_on()
    }

    pub(crate) fn leadership_pledged(&self, day: NaiveDate) -> bool {
        self.promises.iter().any(|promise| {
            promise.kind == ManagerPromiseKind::Captaincy
                && promise.origin.registration == self.registration
                && promise.made_on <= day
                && promise.deadline >= day
                && promise
                    .made_by_staff_id
                    .is_some_and(|id| self.can_offer_leadership(id, day))
        })
    }

    pub(crate) fn keeping_home_route(&self, day: NaiveDate) -> bool {
        self.mind.career.objective.is_some_and(|aim| {
            aim.action == Action::ReturnHome && aim.chosen <= day && day < aim.review
        })
    }
}

impl Deliberation<'_> {
    pub(super) fn personal(&self) -> Option<Objective> {
        self.leadership().or_else(|| self.belonging())
    }

    fn leadership(&self) -> Option<Objective> {
        let s = self.situation;
        let p = self.player;
        if s.is_captain || !s.is_regular_here() {
            return None;
        }
        let facts = p.mind.career.football;
        if let Some(lost) = facts.lost_captaincy
            && (0..=70).contains(&(self.date - lost).num_days())
            && !p
                .interactions
                .entries
                .iter()
                .any(|t| t.topic == InteractionTopic::Leadership && t.date >= lost)
        {
            return Some(self.nominate(
                GoalKind::BeCaptain,
                Action::DiscussLeadership,
                Measure::Captaincies,
                1,
                0.91,
            ));
        }
        if s.is_vice_captain
            && s.days_at_club >= 730
            && (1..=365).contains(&s.contract_days_left)
            && facts
                .deputy_win
                .is_some_and(|date| (0..=90).contains(&(self.date - date).num_days()))
            && (s.ambition >= 12.0 || p.mind.goals().live().any(|g| g.kind == GoalKind::BeCaptain))
        {
            return Some(self.nominate(
                GoalKind::BeCaptain,
                Action::Renew,
                Measure::Captaincies,
                1,
                0.86,
            ));
        }
        None
    }

    fn belonging(&self) -> Option<Objective> {
        let s = self.situation;
        let p = self.player;
        let career = &p.mind.career;
        let isolated = career
            .football
            .isolated_since
            .map(|date| (self.date - date).num_days());
        if isolated.is_some_and(|days| days < 42) {
            let mut aim = self.nominate(
                GoalKind::LearnTheLanguage,
                Action::SeekSupport,
                Measure::Contacts,
                1,
                0.87,
            );
            aim.fallback = Some(Action::ReturnHome);
            return Some(aim);
        }
        let home = p.mind.goals().live().any(|g| g.kind == GoalKind::GoHome)
            || career
                .plan
                .is_some_and(|plan| plan.arc == CareerArc::FinishAtHome);
        if s.is_abroad
            && (isolated.is_some()
                || s.age >= 30
                    && home
                    && (1..=420).contains(&s.contract_days_left)
                    && s.home_division > 0
                    && u32::from(s.home_division) * 4 >= u32::from(s.division_reputation) * 3)
        {
            return Some(self.nominate(
                GoalKind::GoHome,
                Action::ReturnHome,
                Measure::ContractDays,
                365,
                0.89,
            ));
        }
        if s.is_on_loan
            && s.days_at_club >= 60
            && (s.adaptability <= 7.0
                || p.mind
                    .goals()
                    .live()
                    .any(|g| g.kind == GoalKind::SettleMyFamily))
            && p.statistics_history.completed_loans.iter().any(|loan| {
                loan.borrower_club_id != self.club
                    && (0..=730).contains(&(self.date - loan.ended).num_days())
            })
            && p.current_loan_adjustment(self.date)
                .is_some_and(|v| v > 0.3)
        {
            return Some(self.nominate(
                GoalKind::SettleMyFamily,
                Action::Settle,
                Measure::ContractDays,
                730,
                0.82,
            ));
        }
        None
    }
}
