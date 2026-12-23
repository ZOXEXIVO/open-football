//! The player's starting levels are fixed. A later plan or change of club
//! can move his destination but cannot turn today's gains into a new start.
use super::blueprint::SkillBlueprint;
use super::ceilings::PositionalSkillCeilings;
use super::skills_array::{
    SK_ACCELERATION, SK_GK_AERIAL_REACH, SK_MATCH_READINESS, SK_TECHNIQUE, SKILL_COUNT, SkillKey,
};
use crate::club::player::maturation::MaturationGroup;
use crate::{Player, PlayerSkills};

const TECHNICAL: usize = SK_TECHNIQUE + 1;
const MENTAL_START: usize = TECHNICAL + SKILL_COUNT - SK_GK_AERIAL_REACH;
const COUNT: usize = MENTAL_START + SkillKey::JUDGEMENT.len();
const _: () = assert!(COUNT <= u64::BITS as usize);

#[derive(Debug, Clone, Default, PartialEq)]
pub(super) enum Opening {
    #[default]
    Pending,
    Ordinary,
    Ahead(Box<Strengths>),
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Strengths {
    levels: [f32; COUNT],
    /// One bit per opening attribute below the mean positive positional weight.
    secondary: u64,
    mental: f32,
    technical: f32,
    keeping: f32,
    keeper_pressure: f32,
}

impl Opening {
    pub fn record(player: &Player, age: f32, projected: Option<SkillBlueprint>) -> Self {
        let pa = player.player_attributes.potential_ability;
        if player
            .skills
            .calculate_ability_for_position(player.position())
            >= pa
        {
            return Self::Ordinary;
        }
        let shares = PositionalSkillCeilings::held_shares(player, age);
        let ordinary = PositionalSkillCeilings::for_player(player, age);
        let values = player.skills_to_array();
        let mut levels = [0.; COUNT];
        let prices = PlayerSkills::ability_weights(player.position());
        let priced = prices.iter().filter(|w| **w > 0.).count();
        let mean = prices.iter().sum::<f32>() / priced.max(1) as f32;
        let mut secondary = 0;
        let targets =
            SkillBlueprint::targets(&player.development.weights(player), player.position(), pa);
        let indices = (0..TECHNICAL)
            .chain(SK_GK_AERIAL_REACH..SKILL_COUNT)
            .chain(SkillKey::JUDGEMENT.map(SkillKey::idx));
        for (slot, i) in indices.enumerate() {
            if values[i] > ordinary.at(i) && values[i] < targets[i] {
                levels[slot] = values[i];
                if prices[i] < mean {
                    secondary |= 1 << slot;
                }
            }
        }
        let keeper_pressure = projected
            .filter(|_| player.position().is_goalkeeper())
            .map_or(0., |shape| Self::keeper_pressure(player, &values, shape));
        if keeper_pressure == 0. && levels.iter().all(|v| *v == 0.) {
            return Self::Ordinary;
        }
        Self::Ahead(Box::new(Strengths {
            levels,
            secondary,
            mental: shares[MaturationGroup::Mental as usize],
            technical: shares[MaturationGroup::Technical as usize],
            keeping: shares[MaturationGroup::Goalkeeping as usize],
            keeper_pressure,
        }))
    }

    /// A young keeper can already have an adult body. Measure how much
    /// keeping that body costs relative to the ability still to earn.
    fn keeper_pressure(player: &Player, values: &[f32; SKILL_COUNT], shape: SkillBlueprint) -> f32 {
        let pos = player.position();
        let pa = player.player_attributes.potential_ability;
        let mut projected = SkillBlueprint::targets(&shape.weights(), pos, pa);
        for i in SK_ACCELERATION..SK_MATCH_READINESS {
            projected[i] = projected[i].max(values[i]);
        }
        let cost = SkillBlueprint::score(pos, &projected) - f32::from(pa);
        let room = f32::from(pa) - SkillBlueprint::score(pos, values);
        (4. * cost / room).clamp(0., 1.)
    }
}

impl Strengths {
    /// A smaller remaining craft budget can be learned sooner through
    /// matches. Only football beyond the opening and unaided curve counts.
    /// The extra share vanishes at maturity, without moving the target.
    pub fn keeper_share(&self, held: f32, unplayed: f32, mature: f32) -> f32 {
        if self.keeping >= 1. || self.keeper_pressure <= 0. {
            return held;
        }
        let played = (held - self.keeping.max(unplayed)).max(0.);
        held + self.keeper_pressure * played * (mature - held).max(0.) / (1. - self.keeping)
    }

    pub fn limit(&self, i: usize, held: f32, ordinary: f32, mature: impl FnOnce() -> f32) -> f32 {
        let (slot, opening) = if i < TECHNICAL {
            (i, self.technical)
        } else if i >= SK_GK_AERIAL_REACH {
            (TECHNICAL + i - SK_GK_AERIAL_REACH, self.keeping)
        } else if let Some(slot) = SkillKey::JUDGEMENT.iter().position(|k| k.idx() == i) {
            (MENTAL_START + slot, self.mental)
        } else {
            return ordinary;
        };
        let start = self.levels[slot];
        if start <= 0. || opening >= 1. {
            return ordinary;
        }
        let target = mature().clamp(1., 20.);
        if target <= start {
            return ordinary;
        }
        let earned = ((held - opening) / (1. - opening)).clamp(0., 1.);
        // A strength central to the original position follows the earned
        // share directly. Ease secondary skills in later so they do not
        // erase the advantage of early maturation. Both reach the same
        // individual target when the family is fully developed.
        let progress = if self.secondary & (1 << slot) != 0 {
            earned.powi(4)
        } else {
            earned
        };
        // A judgement skill with no height above the blueprint zero
        // was not extrapolated. Its spare room comes from scaling the
        // whole profile. Credit only that fraction of the mature value
        // as early relief, leaving ordinary maturation to catch up.
        let progress = if slot >= MENTAL_START && start <= SkillBlueprint::ZERO {
            progress * ((target - start) / target)
        } else {
            progress
        };
        // A low starting rating can use more of the progress actually
        // earned since creation. The delay remains for secondary strengths.
        let shortfall = ((8. - start) / 5.).clamp(0., 1.);
        let progress = progress + shortfall * (earned - progress);
        ordinary
            .max(start + (target - start) * progress)
            .min(target)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeper_progress_needs_football_and_cannot_offset_ageing() {
        let start = Strengths {
            levels: [10.; COUNT],
            secondary: 0,
            technical: 0.6,
            keeping: 0.5,
            mental: 0.5,
            keeper_pressure: 1.,
        };
        assert_eq!(start.keeper_share(0.5, 0.4, 1.), 0.5);
        assert_eq!(start.keeper_share(0.6, 0.6, 1.), 0.6);
        assert_eq!(start.keeper_share(1., 0.7, 1.), 1.);
        assert_eq!(start.keeper_share(0.9, 0.63, 0.9), 0.9);
        let mut last = 0.5;
        for step in 1..=50 {
            let held = 0.5 + step as f32 * 0.01;
            let earned = start.keeper_share(held, 0.6, 1.);
            assert!(earned >= held && earned >= last && earned <= 1.);
            if held > 0.6 && held < 1. {
                assert!(earned > held);
            }
            last = earned;
        }
    }

    #[test]
    fn scaling_a_low_judgement_value_still_leaves_room_without_extrapolating_it() {
        let start = Strengths {
            levels: [5.; COUNT],
            secondary: 0,
            technical: 0.5,
            keeping: 0.5,
            keeper_pressure: 0.,
            mental: 0.5,
        };
        let key = SkillKey::Decisions.idx();
        let limit = start.limit(key, 0.75, 4., || 6.);
        assert!(limit > 5. && limit < 5.5);
        assert_eq!(start.limit(key, 1., 6., || 6.), 6.);
        assert_eq!(start.limit(SkillKey::Passing.idx(), 0.75, 4., || 6.), 5.5);
    }

    #[test]
    fn opening_slots_and_secondary_bits_are_distinct() {
        let eligible = SkillKey::ALL
            .into_iter()
            .filter(|k| {
                k.idx() < TECHNICAL
                    || k.idx() >= SK_GK_AERIAL_REACH
                    || SkillKey::JUDGEMENT.contains(k)
            })
            .count();
        assert_eq!(eligible, 35);
        for (slot, key) in SkillKey::ALL
            .into_iter()
            .take(TECHNICAL)
            .chain(SkillKey::ALL.into_iter().skip(SK_GK_AERIAL_REACH))
            .chain(SkillKey::JUDGEMENT)
            .enumerate()
        {
            let mut opening = Strengths {
                levels: [0.; COUNT],
                secondary: 1 << slot,
                technical: 0.5,
                keeping: 0.5,
                keeper_pressure: 0.,
                mental: 0.5,
            };
            opening.levels[slot] = 12.;
            for other in SkillKey::ALL {
                let limit = opening.limit(other.idx(), 0.75, 8., || 14.);
                assert_eq!(limit, if key == other { 12.125 } else { 8. });
            }
            assert_eq!(opening.limit(key.idx(), 0.75, 8., || 11.), 8.);
            opening.secondary = 0;
            assert_eq!(opening.limit(key.idx(), 0.75, 8., || 14.), 13.);
            assert_eq!(opening.limit(key.idx(), 1., 14., || 14.), 14.);
            opening.mental = 1.;
            opening.keeping = 1.;
            opening.technical = 1.;
            assert_eq!(opening.limit(key.idx(), 1., 8., || 14.), 8.);
        }
    }
}
