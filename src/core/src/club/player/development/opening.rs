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
    /// Original key judgement skills with a small positive mature gap.
    /// These can already sit below the ordinary ceiling at creation.
    judgement: [f32; SkillKey::JUDGEMENT.len()],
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
        let base = player.development.blueprint.weights();
        let ordinary =
            PositionalSkillCeilings::sized_where(player, age, &shares, &base, None, |_| true);
        let values = player.skills_to_array();
        let mut levels = [0.; COUNT];
        let prices = PlayerSkills::ability_weights(player.position());
        let priced = prices.iter().filter(|w| **w > 0.).count();
        let mean = prices.iter().sum::<f32>() / priced.max(1) as f32;
        let mut secondary = 0;
        let targets = SkillBlueprint::targets(&base, player.position(), pa);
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
        let judgement = SkillKey::JUDGEMENT.map(|key| {
            let i = key.idx();
            if prices[i] > mean && Strengths::taper(values[i], targets[i]) > 0. {
                values[i]
            } else {
                0.
            }
        });
        let keeper_pressure = projected
            .filter(|_| player.position().is_goalkeeper())
            .map_or(0., |shape| Self::keeper_pressure(player, &values, shape));
        if keeper_pressure == 0. && levels.iter().chain(&judgement).all(|v| *v == 0.) {
            return Self::Ordinary;
        }
        Self::Ahead(Box::new(Strengths {
            levels,
            judgement,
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
    fn taper(start: f32, target: f32) -> f32 {
        if start <= 0. || target <= start {
            return 0.;
        }
        let smooth = |t: f32| {
            let x = t.clamp(0., 1.);
            x * x * (3. - 2. * x)
        };
        smooth((10. - start) / 3.) * smooth(2. - (target - start))
    }

    fn key_level(&self, i: usize) -> f32 {
        SkillKey::JUDGEMENT
            .iter()
            .position(|k| k.idx() == i)
            .map_or(0., |slot| self.judgement[slot])
    }

    /// Access to a developing skill increases with banked football.
    /// Both endpoints stay fixed. The target and the gain still require
    /// the original projection and actual work.
    pub fn experienced(&self, i: usize, limit: f32, target: f32, bank: f32) -> f32 {
        let start = self.key_level(i);
        if self.mental >= 1. || bank <= 0. || limit <= start || limit >= target {
            return limit;
        }
        // With a full bank this blends quadratic and cubic progress.
        // The extra access is greatest partway through development and
        // vanishes at both the opening and the mature target.
        let u = (limit - start) / (target - start);
        let access = bank * Self::taper(start, target);
        (limit + access * u * (target - limit) * (1. + 0.30 * (1. - u))).min(target)
    }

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

    fn slot(&self, i: usize) -> Option<(usize, f32)> {
        if i < TECHNICAL {
            Some((i, self.technical))
        } else if i >= SK_GK_AERIAL_REACH {
            Some((TECHNICAL + i - SK_GK_AERIAL_REACH, self.keeping))
        } else {
            SkillKey::JUDGEMENT
                .iter()
                .position(|k| k.idx() == i)
                .map(|slot| (MENTAL_START + slot, self.mental))
        }
    }

    /// Give a keeper access to some of his craft and judgement early,
    /// while leaving room for the later peak of a goalkeeping career.
    fn keeper_progress(earned: f32) -> f32 {
        const EARLY_SHARE: f32 = 0.55;
        let early = earned * (2. - earned);
        let delayed = earned.powi(4);
        delayed + EARLY_SHARE * (early - delayed)
    }

    pub fn limit(
        &self,
        i: usize,
        held: f32,
        ordinary: f32,
        keeper: bool,
        mature: impl FnOnce() -> f32,
    ) -> f32 {
        let Some((slot, opening)) = self.slot(i) else {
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
        let mut progress = progress + shortfall * (earned - progress);
        if keeper && slot >= TECHNICAL {
            progress = progress.max(Self::keeper_progress(earned));
        }
        ordinary
            .max(start + (target - start) * progress)
            .min(target)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_low_key_with_room_can_use_banked_football() {
        let start = Strengths {
            levels: [0.; COUNT],
            judgement: [6.6; 8],
            secondary: 0,
            technical: 0.6,
            keeping: 0.5,
            mental: 0.5,
            keeper_pressure: 0.,
        };
        let key = SkillKey::OffTheBall.idx();
        for bank in [0., 0.4, 1.] {
            assert_eq!(start.experienced(key, 6.6, 7.4, bank), 6.6);
            assert_eq!(start.experienced(key, 7.4, 7.4, bank), 7.4);
            assert_eq!(start.experienced(key, 6.9, 6.4, bank), 6.9);
        }
        let mut ahead = start.clone();
        ahead.levels[MENTAL_START + 4] = 6.6;
        for (profile, ordinary) in [(&start, 6.8), (&ahead, 6.2)] {
            let old = profile.limit(key, 0.75, ordinary, false, || 7.4);
            assert!(old > 6.6);
            assert_eq!(profile.experienced(key, old, 7.4, 0.), old);
            let improved = profile.experienced(key, old, 7.4, 0.4);
            assert!(improved > old && improved < 7.4);
            assert!(profile.experienced(key, old, 7.4, 1.) >= improved);
        }
        let mut last = 6.6;
        for step in 1..100 {
            let ordinary = 6.6 + 0.8 * step as f32 / 100.;
            let current = start.experienced(key, ordinary, 7.4, 1.);
            assert!(current >= last && current >= ordinary && current < 7.4);
            last = current;
        }
        for k in SkillKey::ALL {
            let changed = start.experienced(k.idx(), 6.8, 7.4, 1.) > 6.8;
            assert_eq!(changed, SkillKey::JUDGEMENT.contains(&k));
        }
        assert_eq!(Strengths::taper(7., 8.), 1.);
        assert_eq!(Strengths::taper(10., 11.), 0.);
        assert_eq!(Strengths::taper(6., 8.), 0.);
        assert_eq!(Strengths::taper(0., 0.5), 0.);
        assert_eq!(Strengths::taper(6., 6.), 0.);
        assert_eq!(Strengths::taper(8.5, 10.), 0.25);
        ahead.mental = 1.;
        assert_eq!(ahead.experienced(key, 7., 7.4, 1.), 7.);
    }

    #[test]
    fn keeper_work_opens_only_existing_craft_and_judgement_room() {
        let start = Strengths {
            levels: [10.; COUNT],
            judgement: [0.; 8],
            secondary: u64::MAX,
            technical: 0.6,
            keeping: 0.5,
            mental: 0.5,
            keeper_pressure: 0.,
        };
        for key in SkillKey::ALL {
            let i = key.idx();
            let relevant = i >= SK_GK_AERIAL_REACH || SkillKey::JUDGEMENT.contains(&key);
            let limit = |held, keeper| start.limit(i, held, 10., keeper, || 14.);
            assert_eq!(limit(0.5, true), 10.);
            assert_eq!(start.limit(i, 0.8, 10., true, || 9.), 10.);
            let mut last = 10.;
            for step in 1..=50 {
                let held = 0.5 + step as f32 / 100.;
                let current = limit(held, true);
                let base = limit(held, false);
                if relevant {
                    assert!(current > last && current <= 14.);
                    assert!(current >= base);
                } else {
                    assert_eq!(current, base);
                }
                last = current;
            }
            if relevant {
                assert!(limit(0.75, true) > limit(0.75, false));
                assert_eq!(last, 14.);
            }
            assert_eq!(start.limit(i, 0.7, 14., true, || 14.), 14.);
        }
    }

    #[test]
    fn keeper_progress_needs_football_and_cannot_offset_ageing() {
        let start = Strengths {
            levels: [10.; COUNT],
            judgement: [0.; 8],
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
            judgement: [0.; 8],
            secondary: 0,
            technical: 0.5,
            keeping: 0.5,
            keeper_pressure: 0.,
            mental: 0.5,
        };
        let key = SkillKey::Decisions.idx();
        let limit = start.limit(key, 0.75, 4., false, || 6.);
        assert!(limit > 5. && limit < 5.5);
        assert_eq!(start.limit(key, 1., 6., false, || 6.), 6.);
        assert_eq!(
            start.limit(SkillKey::Passing.idx(), 0.75, 4., false, || 6.),
            5.5
        );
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
                judgement: [0.; 8],
                secondary: 1 << slot,
                technical: 0.5,
                keeping: 0.5,
                keeper_pressure: 0.,
                mental: 0.5,
            };
            opening.levels[slot] = 12.;
            for other in SkillKey::ALL {
                let limit = opening.limit(other.idx(), 0.75, 8., false, || 14.);
                assert_eq!(limit, if key == other { 12.125 } else { 8. });
            }
            assert_eq!(opening.limit(key.idx(), 0.75, 8., false, || 11.), 8.);
            opening.secondary = 0;
            assert_eq!(opening.limit(key.idx(), 0.75, 8., false, || 14.), 13.);
            assert_eq!(opening.limit(key.idx(), 1., 14., false, || 14.), 14.);
            opening.mental = 1.;
            opening.keeping = 1.;
            opening.technical = 1.;
            assert_eq!(opening.limit(key.idx(), 1., 8., false, || 14.), 8.);
        }
    }
}
