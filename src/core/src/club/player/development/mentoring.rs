//! A senior team-mate's mentoring reaches a player.

use super::{GrowthSource, PositionalSkillCeilings, SkillKey};
use crate::club::player::player::Player;
use crate::utils::DateUtils;
use chrono::NaiveDate;

/// What a mentor brings to one spell of mentoring: the values he holds, and
/// how far a spell moves his mentee toward them.
#[derive(Debug, Clone, Copy)]
pub struct Mentoring {
    pub professionalism: f32,
    pub ambition: f32,
    pub determination: f32,
    pub step: f32,
}

impl Player {
    /// A spell of mentoring by a senior team-mate. Squad life states who
    /// mentored him and how well they fit; his character and determination
    /// drift toward the mentor's by the step it brought.
    pub fn on_mentored(&mut self, mentoring: &Mentoring, date: NaiveDate) {
        self.draw_blueprint(date);
        self.development.ledger.roll(date);
        let drift = |current: f32, target: f32| -> f32 {
            let delta = target - current;
            if delta.abs() < 0.05 {
                0.0
            } else {
                delta.signum() * mentoring.step
            }
        };

        let cur = &mut self.attributes;
        cur.professionalism = (cur.professionalism
            + drift(cur.professionalism, mentoring.professionalism))
        .clamp(0.0, 20.0);
        cur.ambition = (cur.ambition + drift(cur.ambition, mentoring.ambition)).clamp(0.0, 20.0);

        let current = self.skills.mental.determination;
        if current <= 0. || mentoring.determination <= 0. || mentoring.step <= 0. {
            return;
        }
        let key = SkillKey::Determination;
        let step = (mentoring.determination - current).clamp(-mentoring.step, mentoring.step);
        let mut next = (current + step).clamp(1., 20.);
        if next > current {
            if self.skills.calculate_ability_for_position(self.position())
                >= self.player_attributes.potential_ability
            {
                return;
            }
            let age = DateUtils::age_in_years(self.birth_date, date);
            let limit = PositionalSkillCeilings::for_player(self, age).get(key);
            next = next.min(limit.max(current));
        }
        if next != current {
            let before = self.skills_to_array();
            let mut after = before;
            after[key.idx()] = next;
            self.settle(before, after, GrowthSource::Mentoring, date);
        }
    }
}
