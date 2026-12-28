//! Training establishes a possible position. Only evidence from using it can
//! make it the player's first choice. His original development allocation stays put.
use crate::club::person::Person;
use crate::{
    Player, PlayerFieldPositionGroup, PlayerPosition, PlayerPositionType, RoleFamiliarity,
    TrainingFocus, TrainingType,
};
use chrono::NaiveDate;

#[derive(Clone, Debug)]
pub(super) struct PositionTrial {
    role: PlayerPositionType,
    started: NaiveDate,
    initial: u8,
    practices: u16,
    last_practice: Option<NaiveDate>,
    assessment: f32,
    minutes: u16,
    last_game: Option<NaiveDate>,
    ratings: f32,
}

impl Player {
    pub(crate) fn adaptation_target(&self, age: u8) -> Option<PlayerPositionType> {
        use PlayerPositionType::*;
        let s = &self.skills;
        let wide = matches!(
            self.position(),
            MidfielderLeft
                | MidfielderRight
                | AttackingMidfielderLeft
                | AttackingMidfielderRight
                | ForwardLeft
                | ForwardRight
        );
        (wide
            && age >= 30
            && s.physical.pace + 1.0 < s.technical.passing
            && s.technical.passing.min(s.mental.decisions) >= 11.0)
            .then_some(MidfielderCenter)
    }

    fn trial_fit(&self, role: PlayerPositionType) -> f32 {
        let s = &self.skills;
        let (a, b) = match role.position_group() {
            PlayerFieldPositionGroup::Defender => (s.technical.tackling, s.mental.positioning),
            PlayerFieldPositionGroup::Midfielder => (s.technical.passing, s.mental.decisions),
            PlayerFieldPositionGroup::Forward => (s.technical.finishing, s.mental.off_the_ball),
            PlayerFieldPositionGroup::Goalkeeper => return 0.0,
        };
        (a + b) / 2.0
    }

    pub(crate) fn practise_position(&mut self, day: NaiveDate, drill: &TrainingType, grade: f32) {
        let Some(plan) = &self.individual_training else {
            return;
        };
        let Some(role) = plan.focus_areas.iter().find_map(|f| match f {
            TrainingFocus::PositionRetraining(role) => Some(*role),
            _ => None,
        }) else {
            return;
        };
        let Some(started) = plan.started.filter(|d| *d <= day) else {
            return;
        };
        let relevant = match role.position_group() {
            PlayerFieldPositionGroup::Defender => matches!(
                drill,
                TrainingType::Defending | TrainingType::SetPiecesDefensive
            ),
            PlayerFieldPositionGroup::Midfielder => {
                matches!(drill, TrainingType::Passing | TrainingType::DecisionMaking)
            }
            PlayerFieldPositionGroup::Forward => {
                matches!(drill, TrainingType::Shooting | TrainingType::TransitionPlay)
            }
            PlayerFieldPositionGroup::Goalkeeper => return,
        };
        if !relevant && !matches!(drill, TrainingType::TeamShape | TrainingType::Positioning) {
            return;
        }
        if self.position().is_goalkeeper() || role == self.position() {
            return;
        }
        if self
            .development
            .trial
            .as_ref()
            .is_none_or(|t| t.role != role || t.started != started)
        {
            let initial = RoleFamiliarity::level_for_slot(&self.positions, role).min(14.0) as u8;
            self.development.trial = Some(Box::new(PositionTrial {
                role,
                started,
                initial,
                practices: 0,
                last_practice: None,
                assessment: 0.0,
                minutes: 0,
                last_game: None,
                ratings: 0.0,
            }));
        }
        let t = self.development.trial.as_mut().unwrap();
        if t.last_practice.is_none_or(|last| day > last) {
            t.last_practice = Some(day);
            t.practices += 1;
            t.assessment += grade;
        }
    }

    pub(crate) fn trial_minutes(
        &mut self,
        slot: PlayerPositionType,
        day: NaiveDate,
        minutes: u16,
        rating: f32,
    ) {
        let Some(t) = &mut self.development.trial else {
            return;
        };
        if t.role == slot && t.started <= day && t.last_game.is_none_or(|last| day > last) {
            t.last_game = Some(day);
            t.minutes = t.minutes.saturating_add(minutes);
            t.ratings += rating * f32::from(minutes);
        }
    }

    /// The monthly staff review can end a weak trial, promote an established
    /// option, or leave it open to gather more evidence of match performance.
    pub(crate) fn review_position(
        &mut self,
        target: PlayerPositionType,
        day: NaiveDate,
        end: bool,
    ) -> bool {
        let Some(t) = self.development.trial.as_ref().filter(|t| t.role == target) else {
            return end;
        };
        let fit = self.trial_fit(target);
        let practice = t.assessment / f32::from(t.practices);
        let match_grade = t.ratings / f32::from(t.minutes.max(1));
        let rejected = t.practices >= 6
            && (fit < 7.0 || practice < 6.0 || (t.minutes >= 180 && match_grade < 6.0));
        let threshold = if self.age(day) >= 30 { 4 } else { 3 };
        if t.practices < threshold || rejected || fit < 7.0 || practice < 6.0 {
            if rejected || end {
                self.development.trial = None
            }
            return rejected || end;
        }
        let readiness = u16::from(t.initial) + t.practices / threshold + (t.minutes / 90).min(5);
        let converted = readiness >= 17
            && t.minutes >= 360
            && match_grade >= 6.6
            && fit >= 10.0
            && practice >= 10.0
            && t.practices >= threshold * 4
            && (day - t.started).num_days() >= 60;
        let level = readiness.min(if converted { 19 } else { 15 }) as u8;
        let entries = &mut self.positions.positions;
        let index = if let Some(i) = entries.iter().position(|p| p.position == target) {
            entries[i].level = entries[i].level.max(level);
            i
        } else {
            entries.push(PlayerPosition {
                position: target,
                level,
            });
            entries.len() - 1
        };
        if converted {
            entries[..=index].rotate_right(1);
        }
        if converted || end {
            self.development.trial = None;
        }
        converted || end
    }
}
