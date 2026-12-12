use super::{Advice, Reply};
use crate::club::player::development::SkillKey;
use crate::club::player::interaction::InteractionTopic;
use crate::club::player::mind::objective::Action;
use crate::club::player::mind::observation::CareerComparison;
use crate::{
    HappinessEventType, Player, PrivateTalkReason, SelectionDecisionScope, SelectionOmissionReason,
    SelectionRole, Staff,
};
use chrono::{Duration, NaiveDate};

impl Player {
    pub(crate) fn can_discuss_work(&self, day: NaiveDate) -> bool {
        CareerComparison::enabled()
            && !self.is_retired()
            && !self
                .interactions
                .topic_on_cooldown(InteractionTopic::TacticalRole, day)
            && !self
                .decision_history
                .coaching_plans
                .last()
                .is_some_and(|p| {
                    p.id.registration == self.registration
                        && (p.id.made_on >= day || p.feedback.is_some_and(|f| f.day >= day))
                })
    }

    pub(crate) fn claim_problems(&self, day: NaiveDate) -> bool {
        CareerComparison::enabled()
            && matches!(self.observed_difficulty(day),Some((SkillKey::GkHandling, n)) if n>=2)
    }

    pub(crate) fn has_supported_request(&self, date: NaiveDate) -> bool {
        self.observed_difficulty(date).is_some_and(|(_, n)| n >= 2)
    }

    pub(super) fn observed_difficulty(&self, day: NaiveDate) -> Option<(SkillKey, u8)> {
        let (key, count, date) = self.mind.career.football.weakness?;
        (0..=42)
            .contains(&(day - date).num_days())
            .then_some((key, count))
    }

    pub(super) fn decisive_omissions(&self, day: NaiveDate) -> bool {
        self.latest_omitted_duty(day).is_some()
    }

    pub(super) fn latest_omitted_duty(&self, day: NaiveDate) -> Option<SelectionRole> {
        if self.happiness.starter_ratio < 0.4 || self.happiness.appearances_tracked < 5 {
            return None;
        }
        let since = self
            .decision_history
            .coaching_plans
            .last()
            .map(|plan| plan.id.made_on);
        let mut latest = None;
        for event in &self.happiness.recent_events {
            if event.event_type != HappinessEventType::MatchDropped || event.days_ago > 90 {
                continue;
            }
            let Some(ctx) = event
                .context
                .as_ref()
                .and_then(|c| c.selection_context.as_ref())
            else {
                continue;
            };
            if ctx.match_importance < 0.8
                || ctx.is_friendly
                || ctx.explained_by_coach
                || !matches!(
                    ctx.scope,
                    SelectionDecisionScope::DroppedToBench
                        | SelectionDecisionScope::LeftOutOfMatchdaySquad
                        | SelectionDecisionScope::UnusedSubstitute
                )
                || matches!(
                    ctx.reason,
                    SelectionOmissionReason::ReturningFromInjury
                        | SelectionOmissionReason::FitnessProtection
                        | SelectionOmissionReason::FatigueManagement
                )
                || since.is_some_and(|date| day - Duration::days(i64::from(event.days_ago)) <= date)
            {
                continue;
            }
            if latest.is_some_and(|age| age != event.days_ago) {
                return Some(ctx.role);
            }
            latest = Some(event.days_ago);
        }
        None
    }

    pub(super) fn wants_work(&self, date: NaiveDate) -> bool {
        self.decisive_omissions(date)
            || matches!(
                self.objective_request(date),
                Some(PrivateTalkReason::Development | PrivateTalkReason::TacticalRole)
            )
            || self.mind.career.objective.is_some_and(|aim| {
                matches!(aim.action, Action::PlayForSelection(_))
                    && aim.chosen <= date
                    && date < aim.review
                    && aim.strength >= 0.9
                    && self.attributes.ambition >= 13.0
                    && self.happiness.starter_ratio < 0.35
            })
    }

    pub(crate) fn work_priority(&self, coach: &Staff, date: NaiveDate) -> Option<u8> {
        if !self.can_discuss_work(date) {
            return None;
        }
        if let Some(plan) = self.current_coaching() {
            if plan.id.speaker == Some(coach.id) || date >= plan.review {
                return (date >= plan.review && plan.last_delay.is_none_or(|d| d < date))
                    .then_some(89);
            }
            if !self
                .decision_history
                .coaching_plans
                .last()
                .is_some_and(|p| p.id.speaker == Some(coach.id))
            {
                return Some(82);
            }
            return None;
        }
        let last = self
            .decision_history
            .coaching_plans
            .last()
            .filter(|p| p.id.registration == self.registration);
        if let Some(plan) = last {
            if plan.reply == Reply::Defer {
                return (date >= plan.review).then_some(79);
            }
            if plan.feedback.is_some_and(|f| {
                matches!(f.advice, Advice::MissedReview | Advice::ExplainCover)
                    && (14..=49).contains(&(date - f.day).num_days())
            }) {
                return Some(84);
            }
        }
        if self.wants_work(date) {
            return Some(84);
        }
        let since = last.map(|p| p.feedback.map_or(p.id.made_on, |f| f.day));
        let attentive = coach.staff_attributes.mental.man_management >= 12;
        if let Some((SkillKey::GkHandling, n, observed)) = self.mind.career.football.weakness
            && since.is_none_or(|d| observed > d)
            && self.observed_difficulty(date).is_some()
            && (n >= 2 || attentive)
        {
            return Some(if n >= 2 { 88 } else { 72 });
        }
        let misses = self
            .training_history
            .session_reports()
            .rev()
            .take_while(|r| (date - r.date).num_days() <= 21 && since.is_none_or(|d| r.date > d))
            .filter(|r| {
                r.registration == self.registration
                    && r.date <= date
                    && r.coach == coach.id
                    && r.drill.is_some_and(|d| d.execution < 8.0 || d.effort < 8.0)
            })
            .take(4)
            .count();
        (misses >= if attentive { 2 } else { 4 }).then_some(68)
    }
}
