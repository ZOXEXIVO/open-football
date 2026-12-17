//! The player's starting levels are fixed. A later plan or change of club
//! can move his destination but cannot turn today's gains into a new start.
use super::ceilings::PositionalSkillCeilings;
use super::skills_array::{SK_GK_AERIAL_REACH, SK_TECHNIQUE, SKILL_COUNT};
use crate::club::player::maturation::MaturationGroup;
use crate::{Player, PlayerSkills};

const TECHNICAL: usize = SK_TECHNIQUE + 1;
const COUNT: usize = TECHNICAL + SKILL_COUNT - SK_GK_AERIAL_REACH;
const _: () = assert!(COUNT <= u32::BITS as usize);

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
    secondary: u32,
    technical: f32,
    keeping: f32,
}

impl Opening {
    pub fn record(player: &Player, age: f32) -> Self {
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
        let indices = (0..TECHNICAL).chain(SK_GK_AERIAL_REACH..SKILL_COUNT);
        for (slot, i) in indices.enumerate() {
            if values[i] > ordinary.at(i) && values[i] < 20. {
                levels[slot] = values[i];
                if prices[i] < mean {
                    secondary |= 1 << slot;
                }
            }
        }
        if levels.iter().all(|v| *v == 0.) {
            return Self::Ordinary;
        }
        Self::Ahead(Box::new(Strengths {
            levels,
            secondary,
            technical: shares[MaturationGroup::Technical as usize],
            keeping: shares[MaturationGroup::Goalkeeping as usize],
        }))
    }
}

impl Strengths {
    pub fn limit(&self, i: usize, held: f32, ordinary: f32, mature: impl FnOnce() -> f32) -> f32 {
        let (slot, opening) = if i < TECHNICAL {
            (i, self.technical)
        } else if i >= SK_GK_AERIAL_REACH {
            (TECHNICAL + i - SK_GK_AERIAL_REACH, self.keeping)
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
        let progress = ((held - opening) / (1. - opening)).clamp(0., 1.);
        // A strength central to the original position follows the earned
        // share directly. Ease secondary skills in later so they do not
        // erase the advantage of early maturation. Both reach the same
        // individual target when the family is fully developed.
        let progress = if self.secondary & (1 << slot) != 0 {
            progress.powi(4)
        } else {
            progress
        };
        ordinary
            .max(start + (target - start) * progress)
            .min(target)
    }
}
