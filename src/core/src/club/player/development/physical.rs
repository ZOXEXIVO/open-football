//! Physical limits are fixed at the career opening, even across changes
//! of position and individual focus.
use super::blueprint::SkillBlueprint;
use super::ceilings::PositionalSkillCeilings;
use super::skills_array::{SK_ACCELERATION, SK_MATCH_READINESS, SKILL_COUNT};
use crate::club::player::maturation::{MaturationGroup, SkillMaturation};

const COUNT: usize = SK_MATCH_READINESS - SK_ACCELERATION;

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(super) struct PhysicalPotential {
    /// Tenths of a rating. Zero leaves an existing blueprint unchanged.
    peaks: [u8; COUNT],
    developing: f32,
}

impl PhysicalPotential {
    /// Training can add some basics even to a poor athlete. The rest of
    /// his upside is proportional to that particular starting quality.
    /// Never mistake age-related losses for unfinished maturation.
    pub fn new(opening: &[f32; SKILL_COUNT], age: f32) -> Self {
        let mut peaks = [0; COUNT];
        for (slot, peak) in peaks.iter_mut().enumerate() {
            let i = slot + SK_ACCELERATION;
            let value = opening[i];
            if value > 0. {
                let group = PositionalSkillCeilings::maturation_group(i);
                let remaining = 1. - SkillMaturation::ratio(age.min(27.), group);
                let bound = 1.5 + value * (1.15 + remaining);
                *peak = (10. * bound.min(20.)).round() as u8;
            }
        }
        let developing = 1. - SkillMaturation::ratio(age.min(27.), MaturationGroup::Physical);
        Self { peaks, developing }
    }

    pub fn limit(&self, i: usize) -> f32 {
        match self.peaks[i - SK_ACCELERATION] {
            0 => 20.,
            peak => f32::from(peak) * 0.1,
        }
    }

    /// A slower-ageing attribute must not inherit the room a faster one
    /// loses. Apply its own retention to the attainable peak, on the same
    /// height above zero that the weekly ageing rule uses.
    pub fn aged_limit(&self, i: usize, age: f32, keep: f32, target: impl FnOnce() -> f32) -> f32 {
        let bound = self.limit(i);
        if age <= 27. {
            return bound;
        }
        let peak = target().clamp(1., bound);
        let height = (peak - SkillBlueprint::ZERO).max(0.);
        peak - height * (1. - SkillMaturation::retention(age, i).powf(keep))
    }

    /// Keep a little room for a developing body even if the late-maturing
    /// skills would take all of it. These are proposals, paid for together
    /// with the rest of the profile. No points are awarded here.
    pub fn fit(&self, opening: &[f32; SKILL_COUNT], retained: &mut [f32; SKILL_COUNT], room: f32) {
        let share = 0.25 * self.developing * (room / 60.).min(1.);
        for i in SK_ACCELERATION..SK_MATCH_READINESS {
            if opening[i] > 0. {
                retained[i] = retained[i]
                    .max(opening[i] * (1. + share))
                    .min(self.limit(i));
            }
        }
    }
}
