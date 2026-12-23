//! A weakness is relative to the player's own skills in the same kind
//! of practice. Neither a position's scoring weights nor PA pick drills.
use super::skills_array::{SKILL_COUNT, SkillCategory, SkillKey};
use super::work::SessionWork;
use crate::Player;

pub(super) struct Weakness {
    highest: [f32; 4],
    keeper: bool,
}

impl Weakness {
    pub(super) fn group(key: SkillKey, keeper: bool) -> Option<SkillCategory> {
        let category = SkillCategory::of(key.idx());
        let present = match category {
            SkillCategory::Technical => !keeper,
            SkillCategory::Goalkeeping => keeper,
            SkillCategory::Mental => SkillKey::JUDGEMENT.contains(&key),
            SkillCategory::Physical => key != SkillKey::MatchReadiness,
        };
        present.then_some(category)
    }

    pub(super) fn new(values: &[f32; SKILL_COUNT], keeper: bool) -> Self {
        let mut highest = [0.0_f32; 4];
        for key in SkillKey::ALL {
            if let Some(group) = Self::group(key, keeper) {
                let top = &mut highest[group as usize];
                *top = top.max(values[key.idx()]);
            }
        }
        Self { highest, keeper }
    }

    pub(super) fn need(&self, key: SkillKey, value: f32) -> f32 {
        if value <= 0. || value >= 7. {
            return 0.;
        }
        let Some(group) = Self::group(key, self.keeper) else {
            return 0.;
        };
        let gap = (self.highest[group as usize] - value).max(0.);
        // A low rating in an otherwise raw group is less exceptional.
        // Fade the last two points of priority as the basics improve.
        ((8. - value) / 7.) * (gap / 5.).min(1.) * ((7. - value) / 2.).min(1.)
    }
}

impl SessionWork {
    const PRACTICE_SHARE: f32 = 0.10;

    /// Move only ordinary repetitions. A booked coaching focus and
    /// individual additions are outside the transferable part.
    pub(crate) fn distribute(&mut self, player: &Player, protected: Option<SkillKey>) {
        let values = player.skills_to_array();
        let keeper = player.position().is_goalkeeper();
        let deficits = Weakness::new(&values, keeper);
        let mut donors = [0.; SKILL_COUNT];
        let mut shares = [0.; SKILL_COUNT];
        let mut available = [0.; 4];
        let mut weight = [0.; 4];
        let mut depth = [0.0_f32; 4];
        for key in SkillKey::ALL {
            let i = key.idx();
            let v = values[i];
            if v <= 0. {
                continue;
            }
            let Some(group) = Weakness::group(key, keeper) else {
                continue;
            };
            let g = group as usize;
            if v > 8. && Some(key) != protected {
                donors[i] = self.reps(key) * Self::PRACTICE_SHARE * ((v - 8.) / 2.).min(1.);
                available[g] += donors[i];
            } else if v < 7. {
                let need = deficits.need(key, v);
                shares[i] = need * if self.reps(key) > 0. { 0.5 } else { 1. };
                weight[g] += shares[i];
                depth[g] = depth[g].max((need * 3.).min(1.));
            }
        }
        for key in SkillKey::ALL {
            let i = key.idx();
            if donors[i] == 0. && shares[i] == 0. {
                continue;
            }
            let g = SkillCategory::of(i) as usize;
            if available[g] > 0. && weight[g] > 0. {
                self.practise(
                    key,
                    depth[g] * (available[g] * shares[i] / weight[g] - donors[i]),
                );
            }
        }
    }
}
