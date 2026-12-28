//! What a player carries for his own development.

use super::allocation::{Allocation, Amounts, Ratings};
use super::blueprint::SkillBlueprint;
use super::ceilings::PositionalSkillCeilings;
use super::football::BankedFootball;
use super::layoff::Layoff;
use super::ledger::GrowthLedger;
use super::opening::Opening;
use super::physical::PhysicalPotential;
use super::position::PositionTrial;
use super::skills_array::SKILL_COUNT;
use super::timing::MaturationTiming;
use super::work::{DevelopmentPace, MatchPreparation};
use crate::PlayerPositionType;
use crate::club::player::maturation::{MaturationGroup, SkillMaturation};
use crate::club::player::player::Player;
use crate::utils::DateUtils;
use chrono::NaiveDate;
use std::mem;

/// Independent of the career opening, which must survive July and moves.
#[derive(Debug, Clone)]
struct Comparison {
    since: NaiveDate,
    skills: [f32; SKILL_COUNT],
}

#[derive(Debug, Clone, Default)]
pub struct PlayerDevelopment {
    pub timing: MaturationTiming,
    pub(crate) last_week: Option<NaiveDate>,
    pub(crate) academy_practice: Option<NaiveDate>,
    pub(super) trial: Option<Box<PositionTrial>>,
    pub blueprint: SkillBlueprint,
    pub football: BankedFootball,
    pub layoff: Layoff,
    pub ledger: GrowthLedger,
    comparison: Option<Box<Comparison>>,
    pub(super) opening: Opening,
    pub(super) physical: PhysicalPotential,
    pub(super) preparation: MatchPreparation,
    /// Unpartitioned credit is consumed once when loading an existing profile.
    pub(super) pace: DevelopmentPace,
    pub(super) allocation: Option<Box<Allocation>>,
}

impl PlayerDevelopment {
    /// His age as his development reads it: his own pace of maturing
    /// applied to his fractional age.
    pub fn age(&self, age: f32) -> f32 {
        self.timing.age(age)
    }

    /// How readily work becomes ability in `group` at `age`.
    pub fn plasticity(&self, age: f32, group: MaturationGroup) -> f32 {
        SkillMaturation::plasticity(self.age(age), group)
    }

    /// Frozen allocation and valuation position for diagnostic snapshots.
    pub fn opening_shares(&self) -> Option<(PlayerPositionType, Amounts)> {
        self.allocation.as_ref().map(|a| (a.position, a.initial))
    }

    /// Remaining CA by spending group, for the development census.
    pub fn remaining(&self) -> Option<Amounts> {
        self.allocation.as_ref().map(|a| a.remaining)
    }

    pub(super) fn base(&self, player: &Player) -> Ratings {
        if self.blueprint.is_drawn() {
            self.blueprint.weights()
        } else {
            SkillBlueprint::project(&player.skills_to_array(), &[1.0; MaturationGroup::COUNT])
                .weights()
        }
    }

    pub(super) fn profile(&self, player: &Player) -> (Ratings, f32) {
        let base = self.base(player);
        let level = SkillBlueprint::level(
            player.position(),
            f32::from(player.player_attributes.potential_ability),
            &base,
        );
        let Some(plan) = &player.individual_training else {
            return (base, level);
        };
        let Some(allocation) = &self.allocation else {
            return (base, level);
        };
        let mut weights = SkillBlueprint::tilted(base, &plan.focus_areas);
        allocation.focus(player, &base, &mut weights, level);
        (weights, level)
    }

    pub fn targets(&self, player: &Player) -> Ratings {
        let (weights, level) = self.profile(player);
        weights.map(|w| {
            if w > 0. {
                (level * w).clamp(1., 20.)
            } else {
                0.
            }
        })
    }

    /// The shape he is growing into, tilted toward what his individual plan
    /// works on. A player whose blueprint was never drawn (one built outside
    /// a world or a generator) has the shape of his profile as it stands.
    pub fn weights(&self, player: &Player) -> [f32; SKILL_COUNT] {
        let weights = self.base(player);
        match &player.individual_training {
            Some(plan) => SkillBlueprint::tilted(weights, &plan.focus_areas),
            None => weights,
        }
    }
}

impl Player {
    /// A player created during play: a drawn timing, and a blueprint from
    /// the profile he was generated with.
    pub fn begin_development(&mut self, today: NaiveDate) {
        if self.development.blueprint.is_drawn() {
            self.draw_blueprint(today);
            return;
        }
        self.development.timing = MaturationTiming::draw();
        self.draw_blueprint(today);
    }

    /// A world opens with this player in it. A generated player draws his
    /// timing; a recorded one takes the timing that puts his recorded
    /// ability on his own curve. His blueprint is drawn after both.
    pub fn seed_development(&mut self, opening: NaiveDate) {
        if self.development.blueprint.is_drawn() {
            self.draw_blueprint(opening);
            return;
        }
        self.development.timing = if self.generated {
            MaturationTiming::draw()
        } else {
            let potential = self.player_attributes.potential_ability.max(1) as f32;
            MaturationTiming::of_record(
                DateUtils::age_in_years(self.birth_date, opening),
                self.player_attributes.current_ability as f32 / potential,
                self.position(),
            )
        };
        self.draw_blueprint(opening);
    }

    /// A comparison is only meaningful in its own development year.
    pub fn development_comparison(
        &self,
        today: NaiveDate,
    ) -> Option<(NaiveDate, &[f32; SKILL_COUNT])> {
        let start = self.development.comparison.as_ref()?;
        (!self.is_retired()
            && start.since <= today
            && GrowthLedger::season_of(start.since) == GrowthLedger::season_of(today))
        .then_some((start.since, &start.skills))
    }

    /// Record the opening once, before the first work or banked minute.
    /// A legacy profile can already have a blueprint and football history.
    pub(crate) fn draw_blueprint(&mut self, today: NaiveDate) {
        if !self.is_retired() && self.development_comparison(today).is_none() {
            self.development.comparison = Some(Box::new(Comparison {
                since: today,
                skills: self.skills_to_array(),
            }));
        }
        if matches!(self.development.opening, Opening::Pending) {
            self.record_opening(today);
        }
        if self.development.allocation.is_none() {
            let previous = mem::take(&mut self.development.pace);
            self.development.allocation = Some(Box::new(Allocation::new(self, previous)));
        }
    }

    fn record_opening(&mut self, today: NaiveDate) {
        let age = DateUtils::age_in_years(self.birth_date, today);
        let projected = (!self.development.blueprint.is_drawn()).then(|| {
            let skills = self.skills_to_array();
            let held = PositionalSkillCeilings::held_shares(self, age);
            let projected = SkillBlueprint::project(&skills, &held);
            self.development.physical = PhysicalPotential::new(&skills, self.development.age(age));
            self.development.blueprint = projected.fitted(
                &skills,
                self.position(),
                self.player_attributes.potential_ability,
                &self.development.physical,
            );
            projected
        });
        self.development.opening = Opening::record(self, age, projected);
    }
}
