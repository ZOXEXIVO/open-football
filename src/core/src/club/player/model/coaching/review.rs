use super::{Advice, CoachingPlan, Reply};
use crate::club::player::development::SessionWork;
use crate::club::player::events::MatchOutcome;
use crate::club::player::model::settlement::{AssuranceId, AssuranceOutcome};
use crate::club::player::training::SessionReport;
use crate::club::staff::CoachPlayerBond;
use crate::{Player, SelectionRole, Staff, TrainingType};
use chrono::{Duration, NaiveDate};

#[derive(Debug, Default, Clone, Copy)]
pub struct WorkRecord {
    pub days: u16,
    pub delivered: u16,
    pub applied: u16,
    pub executed: u16,
    pub performances: u16,
    pub good: u16,
    pub recoveries: u16,
    pub goals: u16,
    pub last_day: Option<NaiveDate>,
    pub last_match: Option<NaiveDate>,
}

#[derive(Debug, Clone, Copy)]
pub struct Feedback {
    pub reviewer: Option<u32>,
    pub day: NaiveDate,
    pub advice: Advice,
    pub duty: Option<SelectionRole>,
    pub response: f32,
}

impl CoachingPlan {
    pub(super) fn support_keeper(&mut self, player: &Player, manager: &Staff, day: NaiveDate) {
        self.target = 0;
        self.review = day;
        self.reply = Reply::Accept;
        let advice = Advice::ProtectConfidence;
        self.feedback = Some(Feedback {
            reviewer: Some(manager.id),
            day,
            advice,
            duty: None,
            response: player.receive_feedback(advice, manager, day),
        });
    }

    pub(super) fn explain_duty(&mut self, player: &Player, date: NaiveDate) {
        self.specialist = None;
        self.block = None;
        self.target = 0;
        self.position = None;
        self.reply = Reply::Accept;
        self.review = date;
        self.feedback = Some(Feedback {
            day: date,
            reviewer: self.id.speaker,
            advice: Advice::ExplainOmission,
            response: 0.0,
            duty: player.latest_omitted_duty(date),
        });
    }

    fn verdict(&self, share: f32, blocked_before: bool) -> Advice {
        use Advice::*;
        let seen = self.work;
        if seen.days < self.target || seen.delivered < self.target {
            return Interrupted;
        }
        if seen.applied < self.target {
            return ChallengePreparation;
        }
        if seen.executed * 2 < self.target {
            return CorrectTechnique;
        }
        if self.position.is_some() && seen.performances > 0 {
            let both = self.reply != Reply::JointTrial || (seen.goals > 0 && seen.recoveries > 0);
            return if both && seen.good * 2 >= seen.performances {
                ContinueTrial
            } else {
                EndTrial
            };
        }
        if share < 0.25 && seen.performances == 0 {
            return if blocked_before {
                SeekPlacement
            } else {
                ExplainCover
            };
        }
        Compete
    }

    fn record_day(&mut self, report: &SessionReport, work: &SessionWork, restricted: bool) {
        let Some(drill) = report.drill else { return };
        if report.place.team != Some(self.team)
            || report.place.club != self.id.club
            || report.registration != self.id.registration
            || report.date <= self.id.made_on
            || report.date > self.review
            || self.work.last_day.is_some_and(|d| d >= report.date)
            || restricted
            || matches!(
                report.session,
                TrainingType::Recovery
                    | TrainingType::Rehabilitation
                    | TrainingType::VideoAnalysis
                    | TrainingType::LightRecovery
                    | TrainingType::RestDay
            )
        {
            return;
        }
        if self.block.is_none() && work.reps(self.focus) <= 0.0 {
            return;
        }
        self.work.last_day = Some(report.date);
        self.work.days += 1;
        if self.specialist.is_some_and(|id| id != report.coach) || work.reps(self.focus) <= 0.0 {
            return;
        }
        self.work.delivered += 1;
        self.work.applied += u16::from(drill.effort >= self.effort_target);
        self.work.executed += u16::from(drill.execution >= 10.0);
    }
}

impl Player {
    pub(crate) fn record_plan_drill(&mut self, report: &SessionReport, work: &SessionWork) {
        let limited = self.limited_work();
        if let Some(plan) = self.open_work_mut() {
            plan.record_day(report, work, limited);
        }
    }

    fn open_work_mut(&mut self) -> Option<&mut CoachingPlan> {
        self.decision_history
            .coaching_plans
            .iter_mut()
            .rev()
            .find(|p| {
                p.id.registration == self.registration && p.accepted() && p.feedback.is_none()
            })
    }

    pub(crate) fn record_plan_game(&mut self, game: &MatchOutcome<'_>) {
        let Some(plan) = self.open_work_mut() else {
            return;
        };
        if game.is_friendly
            || game.team_id != plan.team
            || Some(game.club_id) != plan.id.club
            || game.date <= plan.id.made_on
            || game.date > plan.review
            || plan.work.last_match.is_some_and(|d| d >= game.date)
            || game.stats.minutes_played < 30
            || plan.position.is_some() && plan.position != game.slot
            || !(1.0..=10.0).contains(&game.effective_rating)
        {
            return;
        }
        let record = &mut plan.work;
        record.last_match = Some(game.date);
        record.performances += 1;
        record.good += u16::from(game.effective_rating >= 6.8);
        record.recoveries = record
            .recoveries
            .saturating_add(game.stats.tackles)
            .saturating_add(game.stats.interceptions);
        record.goals = record.goals.saturating_add(game.stats.goals);
    }

    pub(super) fn review_work(
        &self,
        mut plan: CoachingPlan,
        coach: &Staff,
        date: NaiveDate,
        share: f32,
    ) -> Option<CoachingPlan> {
        if date < plan.review
            || plan.feedback.is_some()
            || plan.id.registration != self.registration
        {
            return None;
        }
        if self.limited_work() && !plan.extension {
            plan.extension = true;
            plan.review = date + Duration::days(21);
            // The specialist was only booked for the original period.
            plan.block = None;
            plan.specialist = None;
            return Some(plan);
        }
        let last = self
            .decision_history
            .coaching_plans
            .iter()
            .rev()
            .find(|p| p.id.registration == self.registration && p.feedback.is_some());
        let blocked =
            last.is_some_and(|p| p.feedback.is_some_and(|f| f.advice == Advice::ExplainCover));
        let advice = if self.limited_work() {
            Advice::Interrupted
        } else {
            plan.verdict(share, blocked)
        };
        let response = self.receive_feedback(advice, coach, date);
        plan.feedback = Some(Feedback {
            day: date,
            reviewer: Some(coach.id),
            advice,
            response,
            duty: None,
        });
        Some(plan)
    }

    pub(super) fn receive_feedback(&self, advice: Advice, coach: &Staff, date: NaiveDate) -> f32 {
        let trust = self.personal_promise_trust(coach.id, None, Some(date));
        let bond = CoachPlayerBond::build(self, coach, date);
        let weight = (bond.training_receptiveness + trust * 0.04).clamp(0.1, 1.0);
        match advice {
            Advice::ChallengePreparation => {
                let support = if coach.staff_attributes.mental.man_management >= 14 {
                    0.25
                } else {
                    0.0
                };
                let drive =
                    (self.attributes.professionalism + self.attributes.pressure - 20.0) / 20.0;
                (drive + support + weight - 0.6).clamp(-1.0, 1.0)
            }
            Advice::CorrectTechnique | Advice::ExplainCover | Advice::SeekPlacement => {
                weight * 0.35
            }
            Advice::Compete | Advice::ContinueTrial | Advice::ProtectConfidence => weight * 0.8,
            _ => 0.0,
        }
    }

    pub(super) fn apply_feedback(&mut self, plan: CoachingPlan) {
        let Some(f) = plan.feedback else {
            if let Some(role) = plan.position {
                self.mind.career.football.role_trial = Some((role, plan.review));
            }
            return;
        };
        let held = f.advice != Advice::MissedReview;
        self.mind.professional.coaching_feedback(f.response, held);
        if let Some(role) = plan.position {
            self.mind.career.football.role_trial =
                (f.advice == Advice::ContinueTrial).then_some((role, f.day + Duration::days(42)));
        }
        if f.advice == Advice::SeekPlacement && self.attributes.ambition > self.attributes.loyalty {
            self.mind.career.football.closed_on = Some(f.day);
        }
        if plan.target == 0 || plan.work.days < plan.target && held {
            return;
        }
        let kept = held && plan.work.delivered >= plan.target;
        let receipt = AssuranceOutcome::new(
            plan.id,
            f.day,
            plan.review,
            plan.target,
            Some((plan.work.delivered, plan.target)),
            kept,
        );
        self.record_settlement(receipt, 0.5);
    }

    pub(crate) fn delay_review(&mut self, id: AssuranceId, date: NaiveDate) {
        if self.limited_work() || !self.can_discuss_work(date) {
            return;
        }
        let Some(plan) = self.open_work_mut() else {
            return;
        };
        if id != plan.id
            || date < plan.review
            || plan
                .last_delay
                .is_some_and(|d| date < d + Duration::days(7))
        {
            return;
        }
        if plan.last_delay.replace(date).is_none() {
            return;
        }
        plan.feedback = Some(Feedback {
            day: date,
            reviewer: None,
            advice: Advice::MissedReview,
            response: -0.6,
            duty: None,
        });
        let completed = *plan;
        self.apply_feedback(completed);
    }

    pub(super) fn interrupt_work(&mut self, old: CoachingPlan, day: NaiveDate) {
        if let Some(plan) = self.open_work_mut()
            && plan.id == old.id
        {
            plan.feedback = Some(Feedback {
                day,
                reviewer: None,
                advice: Advice::Interrupted,
                response: 0.0,
                duty: None,
            });
            if plan.position.is_some() {
                self.mind.career.football.role_trial = None;
            }
        }
    }

    pub(crate) fn work_response(&self, date: NaiveDate, work: &SessionWork) -> f32 {
        let Some(last) = self.decision_history.coaching_plans.last() else {
            return 0.0;
        };
        if self.registration != last.id.registration || work.reps(last.focus) <= 0.0 {
            return 0.0;
        }
        if let Some(f) = last.feedback {
            let elapsed = (date - f.day).num_days();
            if (1..=28).contains(&elapsed) {
                return f.response * (1.0 - elapsed as f32 / 28.0);
            }
        } else if last.accepted()
            && last.id.made_on < date
            && date <= last.review
            && last.work.applied < last.target
        {
            return 0.25;
        }
        0.0
    }
}
