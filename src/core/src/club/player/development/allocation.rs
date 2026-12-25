//! Career limits are in unrounded CA units. Keep the highest paid rating
//! separately from the player's current performance and his July comparison.
use super::blueprint::SkillBlueprint;
use super::ceilings::PositionalSkillCeilings;
use super::group::DevelopmentGroup as Group;
use super::settlement::Valuation;
use super::skills_array::{SK_ACCELERATION, SK_MATCH_READINESS, SKILL_COUNT, SkillKey};
use super::work::DevelopmentPace;
use crate::{Player, PlayerPositionType, PlayerSkills};

pub(super) type Ratings = [f32; SKILL_COUNT];
pub(super) type Amounts = [f64; Group::COUNT];

/// Use the same price table as the CA read, with extra precision for
/// accumulating many small differences over an entire career.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Prices {
    weights: &'static Ratings,
    scale: f64,
}

impl Prices {
    pub fn new(position: PlayerPositionType) -> Self {
        let weights = PlayerSkills::ability_weights(position);
        let total: f64 = weights.iter().copied().map(f64::from).sum();
        Self {
            weights,
            scale: 19. / total,
        }
    }

    pub fn at(self, i: usize) -> f64 {
        self.scale * f64::from(self.weights[i])
    }

    pub fn score(self, skills: &Ratings) -> f64 {
        skills
            .iter()
            .enumerate()
            .map(|(i, &v)| self.at(i) * f64::from(v))
            .sum::<f64>()
            - 110.
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Allocation {
    pub position: PlayerPositionType,
    pub prices: Prices,
    pub initial: Amounts,
    pub remaining: Amounts,
    pub high: Ratings,
    /// Physical level immediately before a layoff, reduced by subsequent ageing.
    pub recovery: [f32; SK_MATCH_READINESS - SK_ACCELERATION],
    pub pace: [DevelopmentPace; Group::COUNT],
}

impl Allocation {
    pub fn new(player: &Player, previous: DevelopmentPace) -> Self {
        let position = player.position();
        let prices = Prices::new(position);
        let pa = player.player_attributes.potential_ability;
        let mut high = player.skills_to_array();
        let mut targets =
            SkillBlueprint::targets(&player.development.blueprint.weights(), position, pa);
        for i in SK_ACCELERATION..SK_MATCH_READINESS {
            let group = PositionalSkillCeilings::maturation_group(i);
            let loss = player.development.layoff.given_back(group);
            let peak = player.development.physical.limit(i);
            if loss > 0. && high[i] > SkillBlueprint::ZERO {
                let prior = SkillBlueprint::ZERO + (high[i] - SkillBlueprint::ZERO) / (1. - loss);
                high[i] = high[i].max(prior.min(peak));
            }
            targets[i] = targets[i].min(peak);
        }
        let raw = prices.score(&high);
        let room = if SkillBlueprint::score(position, &high)
            .round()
            .clamp(1., 200.)
            < f32::from(pa)
        {
            (f64::from(pa) - raw).max(0.)
        } else {
            0.
        };
        let initial = Self::reserve(&high, &targets, prices, room);
        let total = initial.iter().sum::<f64>();
        let pace =
            initial.map(|amount| previous.part(if total > 0. { amount / total } else { 0. }));
        Self {
            position,
            prices,
            initial,
            remaining: initial,
            recovery: high[SK_ACCELERATION..SK_MATCH_READINESS]
                .try_into()
                .unwrap(),
            high,
            pace,
        }
    }

    /// A legacy import may have raised a rating after projection. Treat
    /// that level as already held. Never scale it down as part of new work.
    pub fn protect(&mut self, before: &Ratings) {
        for key in SkillKey::ALL {
            let i = key.idx();
            if before[i] > self.high[i]
                && let Some(group) = Group::of(key)
            {
                let added = self.prices.at(i) * (f64::from(before[i]) - f64::from(self.high[i]));
                let amount = &mut self.remaining[group as usize];
                *amount = (*amount - added).max(0.);
                self.high[i] = before[i];
            }
        }
    }

    pub(super) fn reserve(high: &Ratings, targets: &Ratings, prices: Prices, room: f64) -> Amounts {
        let mut demand = [0.; Group::COUNT];
        for key in SkillKey::ALL {
            let i = key.idx();
            if let Some(group) = Group::of(key)
                && high[i] > 0.
                && targets[i] > high[i]
            {
                demand[group as usize] += prices.at(i) * f64::from(targets[i] - high[i]);
            }
        }
        let total: f64 = demand.iter().sum();
        if total > room {
            demand.map(|d| d * (room / total))
        } else {
            demand
        }
    }

    /// Keep a focused plan local to the groups it trains. Unrelated skills
    /// retain the exact original weights, including in the level solver.
    pub fn focus(&self, player: &Player, base: &Ratings, weights: &mut Ratings, level: f32) {
        let mut affected = [false; Group::COUNT];
        let mut targets = [0.; SKILL_COUNT];
        for key in SkillKey::ALL {
            let i = key.idx();
            if let Some(group) = Group::of(key) {
                affected[group as usize] |= weights[i] != base[i];
                let cap = if (SK_ACCELERATION..SK_MATCH_READINESS).contains(&i) {
                    player.development.physical.limit(i)
                } else {
                    20.
                };
                targets[i] = (level * weights[i]).min(cap);
            }
        }
        let valuation = Valuation::of(
            self,
            player.position(),
            player.player_attributes.potential_ability,
        );
        let mut wanted = [0.; Group::COUNT];
        for key in SkillKey::ALL {
            if let Some(group) = Group::of(key) {
                let i = key.idx();
                wanted[group as usize] +=
                    valuation.price(i) * f64::from((targets[i] - self.high[i]).max(0.));
            }
        }
        for key in SkillKey::ALL {
            let i = key.idx();
            let Some(g) = Group::of(key).map(|g| g as usize) else {
                continue;
            };
            if !affected[g] || weights[i] <= 0. || level <= 0. {
                continue;
            }
            let scale = if valuation.fraction == 0. {
                0.
            } else if wanted[g] > self.remaining[g] {
                self.remaining[g] / wanted[g]
            } else {
                1.
            };
            let gain = (targets[i] - self.high[i]).max(0.);
            weights[i] = (self.high[i] + gain * scale as f32) / level;
        }
    }
}
