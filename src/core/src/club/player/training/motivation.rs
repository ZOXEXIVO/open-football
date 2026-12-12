use crate::club::player::development::SessionWork;
use crate::club::player::mind::objective::{Action, Measure};
use crate::club::player::mind::observation::CareerComparison;
use crate::{Player, TrainingSession, TrainingType};
use chrono::NaiveDate;

#[derive(Default)]
pub(super) struct Motivation {
    pub effort: f32,
    pub focus: f32,
}

impl Motivation {
    pub(super) fn for_session(
        player: &Player,
        date: NaiveDate,
        session: &TrainingSession,
        work: &SessionWork,
    ) -> Self {
        if !CareerComparison::enabled()
            || player.player_attributes.is_injured
            || player.player_attributes.is_in_recovery()
            || session.duration_minutes == 0
            || matches!(
                session.session_type,
                TrainingType::Recovery
                    | TrainingType::LightRecovery
                    | TrainingType::Rehabilitation
                    | TrainingType::RestDay
                    | TrainingType::VideoAnalysis
            )
        {
            return Self::default();
        }
        let goal = Self::goal(player, date, work);
        let example = Self::example(player, date, work);
        let loyalty = player.arrival_patience(date);
        let feedback = player.work_response(date, work) + player.approaching_review(date, work);
        let personality = 0.6
            + (player.attributes.professionalism + player.attributes.ambition).clamp(0.0, 40.0)
                * 0.01;
        let condition = player.player_attributes.condition_percentage() as f32;
        let energy = ((condition - 38.0) / 42.0).clamp(0.0, 1.0)
            * (1.0 - player.load.recovery_debt / 900.0).clamp(0.0, 1.0);
        let limit = 2.0 * energy * personality;
        Self {
            effort: limit
                * (0.55 * goal + 0.40 * example + 0.65 * loyalty + feedback).clamp(-1.0, 1.0),
            focus: limit
                * (0.60 * goal + 0.65 * example + 0.25 * loyalty + feedback).clamp(-1.0, 1.0),
        }
    }

    fn goal(player: &Player, day: NaiveDate, work: &SessionWork) -> f32 {
        let Some(aim) = player.mind.career.objective else {
            return 0.0;
        };
        if day < aim.chosen || day > aim.review || aim.progress >= aim.target {
            return 0.0;
        }
        let fit = match aim.measure {
            Measure::Work(skill) if work.reps(skill) > 0.0 => 1.0,
            Measure::Starts(role) if role == player.position() && work.total_reps() > 0.0 => 0.5,
            Measure::Minutes if aim.action == Action::Compete && work.total_reps() > 0.0 => 0.45,
            _ => return 0.0,
        };
        let time = ((aim.review - day).num_days() as f32 / 35.0).clamp(0.0, 1.0);
        let delivery = (aim.progress as f32 / aim.target.max(1) as f32).min(1.0);
        fit * aim.strength * (1.0 - 0.35 * time) * (1.0 - 0.3 * delivery)
    }

    fn example(player: &Player, day: NaiveDate, work: &SessionWork) -> f32 {
        let mut strongest = 0.0_f32;
        for example in player.mind.professional.examples.iter().flatten() {
            if work.reps(example.skill) <= 0.0 {
                continue;
            }
            let distance = f32::from(example.standard) - player.skill_level(example.skill);
            let attainable = example.help > 0 || player.practice_target(day) == Some(example.skill);
            let struggling =
                player.mind.competitive.self_belief() < -0.3 || player.happiness.morale < 30.0;
            let response = if struggling && distance > 7.0 && example.contacts >= 3 && !attainable {
                -0.8
            } else if attainable {
                1.25
            } else {
                1.0
            };
            let push = response * example.remaining(day) * (distance / 5.0).clamp(0.0, 1.0);
            if push.abs() > strongest.abs() {
                strongest = push;
            }
        }
        strongest
    }
}
