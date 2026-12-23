//! Who a player is growing into: his own profile, projected to maturity.

use super::ceilings::PositionalSkillCeilings;
use super::physical::PhysicalPotential;
use super::skills_array::{SKILL_COUNT, SkillKey};
use super::weakness::Weakness;
use crate::club::player::maturation::MaturationGroup;
use crate::{PlayerPositionType, PlayerSkills, SkillType, TrainingFocus};

/// One weight per attribute: the shape of the player he becomes when he has
/// grown into everything. Sized to his potential for his current position
/// on demand, so reaching every target scores exactly his potential.
/// Stored as weight × 100; zero is an attribute he does not have, and an
/// all-zero blueprint is one not drawn yet.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SkillBlueprint {
    weights: [u8; SKILL_COUNT],
}

impl Default for SkillBlueprint {
    fn default() -> Self {
        SkillBlueprint {
            weights: [0; SKILL_COUNT],
        }
    }
}

impl SkillBlueprint {
    const SCALE: f32 = 100.0;
    /// A very young profile's noise is amplified by the projection; its
    /// weights are held inside this band.
    const LIGHTEST: f32 = 0.05;
    const HEAVIEST: f32 = 2.5;
    /// The attribute level at which the CA scale reads zero.
    pub(crate) const ZERO: f32 = 110.0 / 19.0;
    /// How far an individual plan tilts the blueprint toward its attribute:
    /// a quarter more weight, never more than this much.
    const TILT: f32 = 0.25;
    const MAX_TILT: f32 = 0.3;

    /// Project `skills` to maturity: each attribute's height above the
    /// scale's zero divided by the share of his eventual ability his family
    /// holds now (`held`, by maturation family), then normalised to a mean
    /// weight of one over the attributes he has. An attribute at or below
    /// the zero has no height to grow and is kept as it is.
    pub fn project(skills: &[f32; SKILL_COUNT], held: &[f32; MaturationGroup::COUNT]) -> Self {
        let mut projected = [0.0f32; SKILL_COUNT];
        let (mut sum, mut count) = (0.0f32, 0u32);
        for (i, value) in skills.iter().enumerate() {
            if *value <= 0.0 || PositionalSkillCeilings::is_condition(i) {
                continue;
            }
            let share = held[PositionalSkillCeilings::maturation_group(i) as usize].max(0.05);
            projected[i] = if *value > Self::ZERO {
                Self::ZERO + (value - Self::ZERO) / share
            } else {
                *value
            };
            sum += projected[i];
            count += 1;
        }
        let mean = sum / count.max(1) as f32;
        let mut weights = [0u8; SKILL_COUNT];
        for i in 0..SKILL_COUNT {
            if projected[i] > 0.0 {
                let w = (projected[i] / mean).clamp(Self::LIGHTEST, Self::HEAVIEST);
                weights[i] = (w * Self::SCALE).round() as u8;
            }
        }
        SkillBlueprint { weights }
    }

    pub fn is_drawn(&self) -> bool {
        self.weights.iter().any(|w| *w > 0)
    }

    /// Allow several weak skills to share the player's remaining
    /// improvement. The ordinary projection has no height to extrapolate at
    /// or below ZERO. A point of weighted mean skill is worth 19 CA.
    pub(super) fn fitted(
        self,
        skills: &[f32; SKILL_COUNT],
        position: PlayerPositionType,
        potential: u8,
        physical: &PhysicalPotential,
    ) -> Self {
        let start = Self::score(position, skills).round().max(1.);
        let room = (f32::from(potential) - start) / 19.;
        if room <= 0. {
            return self;
        }
        // Almost finished profiles need little redistribution. The fraction
        // rises quadratically to one at a gap of 110 CA (ZERO skill points).
        let ordinary = room * (room / Self::ZERO).min(1.).powi(2);
        let weaknesses = Weakness::new(skills, position.is_goalkeeper());
        let mut shape = self.fit_specialists(skills, position, potential);
        let prices = PlayerSkills::ability_weights(position);
        let level = Self::level(position, f32::from(potential), &shape.weights());
        let family = |i| PositionalSkillCeilings::maturation_group(i);
        let eligible = SkillKey::ALL.map(|k| {
            let i = k.idx();
            skills[i] > 0.
                && !PositionalSkillCeilings::is_condition(i)
                && (family(i) != MaturationGroup::Mental || SkillKey::JUDGEMENT.contains(&k))
        });
        // First fit the position's normal allowances. Use that shape as
        // the reference for how much room the extra support would displace.
        for i in 0..SKILL_COUNT {
            if eligible[i] && prices[i] > 0. {
                let extra = ordinary - 0.75 * (skills[i] - Self::ZERO).max(0.);
                if extra > 0. {
                    shape.raise(skills, &eligible, i, (skills[i] + extra).min(20.) / level);
                }
            }
        }
        let original = shape;
        // A low skill can use a larger share of the raw gap, even if the
        // current position never prices it. Bound this by personal need.
        for key in SkillKey::ALL {
            let i = key.idx();
            let extra = (room * 5.0).min(8.5 * weaknesses.need(key, skills[i]));
            if extra > 0. {
                shape.raise(skills, &eligible, i, (skills[i] + extra).min(20.) / level);
            }
        }
        if shape != original {
            shape.preserve_role(&original, skills, &eligible, position, potential);
        }
        let proposed = original.key_targets(&shape, skills, position, potential, room);
        shape.affordable(skills, &proposed, position, potential, physical)
    }

    /// Both allowances start at the same ordinary projection. Take the
    /// higher destination for each skill, including any ordered siblings,
    /// without adding the key allowance to existing support below seven.
    fn key_targets(
        &self,
        supported: &Self,
        opening: &[f32; SKILL_COUNT],
        position: PlayerPositionType,
        potential: u8,
        room: f32,
    ) -> [f32; SKILL_COUNT] {
        let prices = PlayerSkills::ability_weights(position);
        let mean = prices.iter().sum::<f32>() / prices.iter().filter(|&&w| w > 0.).count() as f32;
        let family = PositionalSkillCeilings::maturation_group;
        let eligible = SkillKey::ALL.map(|k| {
            opening[k.idx()] > 0. && Weakness::group(k, position.is_goalkeeper()).is_some()
        });
        let targets = Self::targets(&self.weights(), position, potential);
        let mut proposed = if self == supported {
            targets
        } else {
            Self::targets(&supported.weights(), position, potential)
        };
        for group in MaturationGroup::ALL {
            let key = |i: usize| eligible[i] && prices[i] > mean && family(i) == group;
            let mut values = [0.; SKILL_COUNT];
            let mut n = 0;
            for (i, &target) in targets.iter().enumerate() {
                if key(i) {
                    values[n] = target;
                    n += 1;
                }
            }
            if n < 2 {
                continue;
            }
            values[..n].sort_unstable_by(f32::total_cmp);
            let median = (values[(n - 1) / 2] + values[n / 2]) * 0.5;
            for i in (0..SKILL_COUNT).filter(|&i| key(i)) {
                let taper = ((16. - opening[i]) / 4.).clamp(0., 1.);
                let shortfall = (median - 3. - targets[i]).max(0.);
                let allowance = (0.5 * shortfall).min(2. * room) * taper;
                if allowance > 0. {
                    Self::raise_ordered(
                        &mut proposed,
                        opening,
                        &eligible,
                        i,
                        targets[i] + allowance,
                    );
                }
            }
        }
        proposed
    }

    /// Protect existing role and physical growth when newly priced gains
    /// compete with it. Reserve at most the ordinary gain again before the
    /// common reduction. This cannot open a blocked skill or stack with
    /// relative support. The strongest positional prices get first claim.
    fn protect_gains(
        &self,
        retained: &mut [f32; SKILL_COUNT],
        opening: &[f32; SKILL_COUNT],
        position: PlayerPositionType,
        potential: u8,
        room: f32,
    ) {
        let pa = f32::from(potential);
        let excess = Self::score(position, retained) - pa;
        if excess <= 0. {
            return;
        }
        let prices = PlayerSkills::ability_weights(position);
        let highest = prices.iter().copied().fold(0., f32::max);
        let ordinary = Self::targets(&self.weights(), position, potential);
        let eligible = SkillKey::ALL.map(|k| {
            opening[k.idx()] > 0. && Weakness::group(k, position.is_goalkeeper()).is_some()
        });
        for i in 0..SKILL_COUNT {
            let gain = ordinary[i] - opening[i];
            if !eligible[i] || gain <= 0. || prices[i] <= 0. {
                continue;
            }
            let rate = match PositionalSkillCeilings::maturation_group(i) {
                MaturationGroup::Physical | MaturationGroup::Explosive => 1.,
                _ => 2.5 * (prices[i] / highest).powi(8),
            };
            let taper = ((16. - opening[i]) / 4.).clamp(0., 1.);
            let goal = ordinary[i] + gain * (rate * excess / room).min(1.) * taper;
            Self::raise_ordered(retained, opening, &eligible, i, goal.min(20.));
        }
    }

    /// Price only improvements. A projected decline cannot pay for another
    /// skill. One fraction of the ordered gains keeps the family ordering.
    fn affordable(
        self,
        opening: &[f32; SKILL_COUNT],
        proposed: &[f32; SKILL_COUNT],
        position: PlayerPositionType,
        potential: u8,
        physical: &PhysicalPotential,
    ) -> Self {
        let pa = f32::from(potential);
        let score = |values: &[f32; SKILL_COUNT]| Self::score(position, values);
        let raw = score(opening);
        let maximum = self.weights.map(|w| if w > 0 { 20. } else { 0. });
        if raw >= pa || score(&maximum) < pa {
            return self;
        }
        let mut retained = SkillKey::ALL.map(|k| {
            let i = k.idx();
            proposed[i].max(opening[i])
        });
        self.protect_gains(&mut retained, opening, position, potential, pa - raw);
        physical.fit(opening, &mut retained, pa - raw);
        Self::fund_craft(&mut retained, position, pa);
        let cost = score(&retained) - raw;
        if cost <= 0. {
            return self;
        }
        let fraction = ((pa - raw) / cost).min(1.);
        let priced = SkillKey::ALL.map(|k| {
            let i = k.idx();
            if self.weights[i] == 0 {
                0.
            } else {
                opening[i] + fraction * (retained[i] - opening[i])
            }
        });
        let level = Self::level(position, pa, &self.weights());
        // Keep the existing scale when possible. A smaller divisor gives
        // finer resolution at the same storage cost. 20 / 2.5 = 8 is the
        // finest scale that still represents every possible speciality.
        let min_level = priced.iter().copied().fold(0., f32::max) / Self::HEAVIEST;
        let level = level.max(min_level).clamp(1., 20.);
        let mut best = self;
        let mut miss = f32::INFINITY;
        for (scale, keep) in [(level, true), (level, false), (min_level, false)] {
            let mut weights = SkillKey::ALL.map(|k| {
                let i = k.idx();
                if self.weights[i] == 0 {
                    return 0;
                }
                let w = (priced[i] / scale).clamp(Self::LIGHTEST, Self::HEAVIEST);
                (w * Self::SCALE).round() as u8
            });
            if keep {
                self.keep_bounds(&mut weights, opening, position, level);
            }
            let shape = Self { weights };
            let targets = Self::targets(&shape.weights(), position, potential);
            let held = SkillKey::ALL.map(|k| targets[k.idx()].max(opening[k.idx()]));
            let error = (score(&targets) - pa).abs().max((score(&held) - pa).abs());
            if error < miss {
                best = shape;
                miss = error;
            }
            if miss <= 1. {
                break;
            }
        }
        best
    }

    /// A physical bound can leave some ability unallocated. Give the
    /// player's craft a common fraction of the distance to its upper
    /// bound. Scaling individual gains up instead can reverse their order.
    fn fund_craft(targets: &mut [f32; SKILL_COUNT], position: PlayerPositionType, pa: f32) {
        let score = Self::score(position, targets);
        if score >= pa - 0.001 {
            return;
        }
        let craft = if position.is_goalkeeper() {
            MaturationGroup::Goalkeeping
        } else {
            MaturationGroup::Technical
        };
        let full = SkillKey::ALL.map(|k| {
            let i = k.idx();
            if targets[i] > 0. && PositionalSkillCeilings::maturation_group(i) == craft {
                20.
            } else {
                targets[i]
            }
        });
        let available = Self::score(position, &full) - score;
        if available > 0. {
            let fraction = ((pa - score) / available).min(1.);
            for (value, limit) in targets.iter_mut().zip(full) {
                *value += fraction * (limit - *value);
            }
        }
    }

    /// Keep ordinary weights for unpriced nonphysical skills and the six
    /// mental attributes outside judgement wherever ordering permits it.
    /// If this would rely on a decline to pay for growth, the next pass
    /// encodes the whole retained profile together.
    fn keep_bounds(
        &self,
        weights: &mut [u8; SKILL_COUNT],
        opening: &[f32; SKILL_COUNT],
        position: PlayerPositionType,
        level: f32,
    ) {
        let family = PositionalSkillCeilings::maturation_group;
        let prices = PlayerSkills::ability_weights(position);
        let fixed = SkillKey::ALL.map(|k| {
            // A keeper speciality can reach 20 before the rest of his
            // craft matures. Preserve its slope when the full 20 fits.
            let specialist = position.is_goalkeeper()
                && family(k.idx()) == MaturationGroup::Goalkeeping
                && f32::from(self.weights[k.idx()]) * level >= 20. * Self::SCALE;
            (prices[k.idx()] == 0.
                && !matches!(
                    family(k.idx()),
                    MaturationGroup::Physical | MaturationGroup::Explosive
                ))
                || specialist
                || (family(k.idx()) == MaturationGroup::Mental && !SkillKey::JUDGEMENT.contains(&k))
        });
        for i in 0..SKILL_COUNT {
            if !fixed[i] || self.weights[i] == 0 || self.weights[i] == weights[i] {
                continue;
            }
            let mut w = self.weights[i];
            for j in 0..SKILL_COUNT {
                if !fixed[j] && family(i) == family(j) {
                    if opening[j] > opening[i] {
                        w = w.min(weights[j]);
                    } else if opening[j] < opening[i] {
                        w = w.max(weights[j]);
                    }
                }
            }
            weights[i] = w;
        }
    }

    /// Raising several low targets at once reduces the level that fits PA.
    /// Offset some of that reduction on the most relied-on skills in each
    /// family and on the body, which also supplies unaided maturation.
    /// The final level is always solved with the original position prices.
    fn preserve_role(
        &mut self,
        original: &Self,
        skills: &[f32; SKILL_COUNT],
        eligible: &[bool; SKILL_COUNT],
        position: PlayerPositionType,
        potential: u8,
    ) {
        let pa = f32::from(potential);
        let old = Self::level(position, pa, &original.weights());
        let new = Self::level(position, pa, &self.weights());
        if new <= 0. || old <= new {
            return;
        }
        let loss = old / new - 1.;
        let prices = PlayerSkills::ability_weights(position);
        let family = PositionalSkillCeilings::maturation_group;
        let mut max_price = [0.0_f32; MaturationGroup::COUNT];
        for i in 0..SKILL_COUNT {
            if eligible[i] {
                let max = &mut max_price[family(i) as usize];
                *max = max.max(prices[i]);
            }
        }
        for i in 0..SKILL_COUNT {
            if !eligible[i] || prices[i] <= 0. {
                continue;
            }
            let g = family(i);
            let rate = if matches!(g, MaturationGroup::Physical | MaturationGroup::Explosive) {
                2.5
            } else {
                2.5 * (prices[i] / max_price[g as usize]).powi(8)
            };
            let weight = f32::from(original.weights[i]) / Self::SCALE;
            self.raise(skills, eligible, i, weight * (1. + rate * loss));
        }
    }

    fn raise(
        &mut self,
        skills: &[f32; SKILL_COUNT],
        eligible: &[bool; SKILL_COUNT],
        i: usize,
        weight: f32,
    ) {
        let adjusted = (weight.min(Self::HEAVIEST) * Self::SCALE).round() as u8;
        Self::raise_ordered(&mut self.weights, skills, eligible, i, adjusted);
    }

    fn raise_ordered<T: PartialOrd + Copy>(
        values: &mut [T; SKILL_COUNT],
        skills: &[f32; SKILL_COUNT],
        eligible: &[bool; SKILL_COUNT],
        i: usize,
        mut adjusted: T,
    ) {
        if adjusted <= values[i] {
            return;
        }
        let family = |i| PositionalSkillCeilings::maturation_group(i);
        // Never overtake an unadjusted, stronger attribute. Resizing the
        // profile for PA then prices all improvements together.
        for j in 0..SKILL_COUNT {
            if !eligible[j]
                && !PositionalSkillCeilings::is_condition(j)
                && skills[j] > skills[i]
                && family(i) == family(j)
                && values[j] < adjusted
            {
                adjusted = values[j];
            }
        }
        // A stronger trainable sibling may need the same minimum
        // weight to keep their order, even if the role gives it no price.
        for j in 0..SKILL_COUNT {
            if eligible[j]
                && skills[j] >= skills[i]
                && family(i) == family(j)
                && values[j] < adjusted
            {
                values[j] = adjusted;
            }
        }
    }

    /// Sometimes projecting the height above ZERO gives a developing skill
    /// less at peak than it already has. Fit the shape once, before plans
    /// tilt it. Both inputs are the player's own profile sized to the same PA.
    fn fit_specialists(
        self,
        skills: &[f32; SKILL_COUNT],
        position: PlayerPositionType,
        potential: u8,
    ) -> Self {
        let family = if position.is_goalkeeper() {
            MaturationGroup::Goalkeeping
        } else {
            MaturationGroup::Technical
        };
        let projected = Self::targets(&self.weights(), position, potential);
        let prices = PlayerSkills::ability_weights(position);
        let blocked = (0..SKILL_COUNT).any(|i| {
            prices[i] > 0.0
                && skills[i] > 0.0
                && skills[i] < 20.0
                && PositionalSkillCeilings::maturation_group(i) == family
                && projected[i] <= skills[i]
        });
        if !blocked {
            return self;
        }
        let shape = Self::project(skills, &[1.0; MaturationGroup::COUNT]);
        let scaled = Self::targets(&shape.weights(), position, potential);
        // The greater of two ordered profiles still has the same order.
        // Keep specialist strengths and re-solve the level at the original PA.
        let mut blended = projected;
        for (i, value) in blended.iter_mut().enumerate() {
            if PositionalSkillCeilings::maturation_group(i) == family {
                *value += 0.75 * (scaled[i] - *value).max(0.0);
            }
        }
        Self::project(&blended, &[1.0; MaturationGroup::COUNT])
    }

    pub fn weights(&self) -> [f32; SKILL_COUNT] {
        self.weights.map(|w| w as f32 / Self::SCALE)
    }

    /// Whether a projection held a weight at the edge of its band.
    pub fn clamped(&self) -> bool {
        let (lo, hi) = (
            (Self::LIGHTEST * Self::SCALE).round() as u8,
            (Self::HEAVIEST * Self::SCALE).round() as u8,
        );
        self.weights.iter().any(|w| *w == lo || *w == hi)
    }

    /// `weights` tilted toward the attributes an individual plan works on.
    pub fn tilted(mut weights: [f32; SKILL_COUNT], plan: &[TrainingFocus]) -> [f32; SKILL_COUNT] {
        for focus in plan {
            for key in Self::planned(focus) {
                let w = &mut weights[key.idx()];
                if *w > 0.0 {
                    *w += (*w * Self::TILT).min(Self::MAX_TILT);
                }
            }
        }
        weights
    }

    fn planned(focus: &TrainingFocus) -> &'static [super::SkillKey] {
        use SkillKey::*;
        match focus {
            TrainingFocus::SpecificSkill(skill) => match skill {
                SkillType::FreeKicks => &[FreeKicks],
                SkillType::Penalties => &[PenaltyTaking],
                SkillType::LongShots => &[LongShots],
                SkillType::Heading => &[Heading],
                SkillType::Tackling => &[Tackling],
                SkillType::Crossing => &[Crossing],
                SkillType::Dribbling => &[Dribbling],
            },
            TrainingFocus::FitnessBuilding => &[Stamina, NaturalFitness],
            TrainingFocus::MentalDevelopment => &[Composure, Decisions],
            TrainingFocus::WeakFootImprovement
            | TrainingFocus::PositionRetraining(_)
            | TrainingFocus::InjuryRecovery => &[],
        }
    }

    /// The level `L` at which the profile `L × weights`, each attribute held
    /// to the 1..20 scale, scores `ability` for `position`.
    pub fn level(position: PlayerPositionType, ability: f32, weights: &[f32; SKILL_COUNT]) -> f32 {
        let prices = PlayerSkills::ability_weights(position);
        let total: f32 = prices.iter().sum();
        let wanted = (ability + 110.0) / 19.0 * total;
        // The score is piecewise linear in the level: solve on the attributes
        // the scale's ends do not hold, then again until none crosses one.
        let mut level = 0.0f32;
        let mut free = 0.0f32;
        for i in 0..SKILL_COUNT {
            free += prices[i] * weights[i];
        }
        if free > 0.0 {
            level = wanted / free;
        }
        for _ in 0..8 {
            let (mut held, mut slope) = (0.0f32, 0.0f32);
            for i in 0..SKILL_COUNT {
                let w = weights[i];
                if w <= 0.0 {
                    continue;
                }
                let v = level * w;
                if v >= 20.0 {
                    held += 20.0 * prices[i];
                } else if v <= 1.0 {
                    held += prices[i];
                } else {
                    slope += prices[i] * w;
                }
            }
            if slope <= 0.0 {
                break;
            }
            let next = ((wanted - held) / slope).max(0.0);
            if (next - level).abs() < 1e-4 {
                level = next;
                break;
            }
            level = next;
        }
        level
    }

    /// The unrounded CA a profile scores for `position`.
    pub fn score(position: PlayerPositionType, values: &[f32; SKILL_COUNT]) -> f32 {
        let prices = PlayerSkills::ability_weights(position);
        let total: f32 = prices.iter().sum();
        let sum: f32 = values.iter().zip(prices).map(|(v, p)| v * p).sum();
        sum / total * 19.0 - 110.0
    }

    /// What each attribute reaches when he has grown into all of it.
    pub fn targets(
        weights: &[f32; SKILL_COUNT],
        position: PlayerPositionType,
        potential: u8,
    ) -> [f32; SKILL_COUNT] {
        let level = Self::level(position, potential as f32, weights);
        weights.map(|w| {
            if w > 0.0 {
                (level * w).clamp(1.0, 20.0)
            } else {
                0.0
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::utils::DateUtils;
    use crate::{PeopleNameGeneratorData, PlayerGenerator};
    use chrono::NaiveDate;

    fn names() -> PeopleNameGeneratorData {
        PeopleNameGeneratorData {
            first_names: vec!["Test".into()],
            last_names: vec!["Blueprint".into()],
            nicknames: vec![],
        }
    }

    fn intakes() -> Vec<crate::Player> {
        let today = NaiveDate::from_ymd_opt(2026, 8, 1).unwrap();
        let positions = [
            PlayerPositionType::Goalkeeper,
            PlayerPositionType::DefenderCenter,
            PlayerPositionType::DefenderLeft,
            PlayerPositionType::DefensiveMidfielder,
            PlayerPositionType::MidfielderCenter,
            PlayerPositionType::MidfielderRight,
            PlayerPositionType::AttackingMidfielderCenter,
            PlayerPositionType::ForwardLeft,
            PlayerPositionType::Striker,
        ];
        (0..90)
            .map(|i| {
                PlayerGenerator::generate(1, today, positions[i % 9], (i % 20) as u8, &names())
            })
            .collect()
    }

    #[test]
    fn relative_priority_uses_only_key_peers_from_the_same_family() {
        use SkillKey::*;
        let position = PlayerPositionType::AttackingMidfielderLeft;
        let mut opening = [14.; SKILL_COUNT];
        opening[GkAerialReach.idx()..].fill(0.);
        opening[MatchReadiness.idx()] = 20.;
        opening[Corners.idx()] = 0.;
        opening[Pace.idx()] = 7.;
        opening[Acceleration.idx()] = 7.;
        opening[Agility.idx()] = 7.;
        opening[Strength.idx()] = 19.;
        opening[Stamina.idx()] = 19.;
        for k in [
            Aggression,
            Bravery,
            Determination,
            Flair,
            Leadership,
            WorkRate,
        ] {
            opening[k.idx()] = 5.;
        }
        let profile = |skills: &[f32; SKILL_COUNT]| {
            SkillBlueprint::project(skills, &[1.; MaturationGroup::COUNT])
        };
        let uniform = profile(&opening);
        let ordinary = SkillBlueprint::targets(&uniform.weights(), position, 175);
        let proposed = uniform.key_targets(&uniform, &opening, position, 175, 3.);
        assert_eq!(ordinary, proposed);
        for val in [6.9, 7., 7.1, 10.] {
            opening[Dribbling.idx()] = val;
            opening[FirstTouch.idx()] = val - 0.1;
            let base = profile(&opening);
            let normal = SkillBlueprint::targets(&base.weights(), position, 175);
            let small = base.key_targets(&base, &opening, position, 175, 0.1);
            let large = base.key_targets(&base, &opening, position, 175, 4.);
            let mut supported = base;
            supported.weights[Dribbling.idx()] += 5;
            let both = base.key_targets(&supported, &opening, position, 175, 4.);
            let low = SkillBlueprint::targets(&supported.weights(), position, 175);
            assert_eq!(
                both[Dribbling.idx()],
                large[Dribbling.idx()].max(low[Dribbling.idx()])
            );
            assert!(small[Dribbling.idx()] > normal[Dribbling.idx()]);
            assert!(large[Dribbling.idx()] > small[Dribbling.idx()]);
            assert!(large[FirstTouch.idx()] <= large[Dribbling.idx()]);
            assert!(large[Dribbling.idx()] < large[Crossing.idx()]);
            assert_eq!(large[Corners.idx()], 0.);
            assert_eq!(large[MatchReadiness.idx()], 0.);
            assert_eq!(&large[Aggression.idx()..], &normal[Aggression.idx()..]);
        }
        let mut mask = uniform;
        mask.weights[Dribbling.idx()] = 40;
        for val in [15.9, 16., 16.1] {
            opening[Dribbling.idx()] = val;
            let original = SkillBlueprint::targets(&mask.weights(), position, 190);
            let desired = mask.key_targets(&mask, &opening, position, 190, 4.);
            assert_eq!(
                desired[Dribbling.idx()] > original[Dribbling.idx()],
                val < 16.
            );
        }
    }

    #[test]
    fn keeper_targets_and_compact_costs_survive_rounding_and_the_scale_ends() {
        use SkillKey::*;
        let position = PlayerPositionType::Goalkeeper;
        let mut x = [12.; SKILL_COUNT];
        x[..Aggression.idx()].fill(0.);
        x[GkReflexes.idx()] = 7.;
        x[GkAerialReach.idx()] = 19.99;
        x[GkEccentricity.idx()] = 2.;
        x[MatchReadiness.idx()] = 0.;
        let shape = SkillBlueprint::project(&x, &[0.7; MaturationGroup::COUNT]);
        let original = SkillBlueprint::targets(&shape.weights(), position, 200);
        let raised = shape.key_targets(&shape, &x, position, 200, 4.);
        assert!(raised[GkReflexes.idx()] > original[GkReflexes.idx()]);
        assert_eq!(raised[Passing.idx()], 0.);
        assert_eq!(raised[GkEccentricity.idx()], original[GkEccentricity.idx()]);
        let ca = SkillBlueprint::score(position, &x).round() as u8;
        let physical = PhysicalPotential::new(&x, 18.);
        assert_eq!(shape.fitted(&x, position, ca, &physical), shape);
        for pa in ca + 1..=200 {
            let fitted = shape.fitted(&x, position, pa, &physical);
            let actual = SkillBlueprint::targets(&fitted.weights(), position, pa);
            assert_eq!(actual[Passing.idx()], 0.);
            assert!(actual[GkAerialReach.idx()] >= actual[GkReflexes.idx()]);
            for values in [
                actual,
                SkillKey::ALL.map(|k| x[k.idx()].max(actual[k.idx()])),
            ] {
                assert!((SkillBlueprint::score(position, &values) - f32::from(pa)).abs() <= 1.);
            }
        }
        let mut sparse = [0.; SKILL_COUNT];
        sparse[GkHandling.idx()] = 5.;
        let only = SkillBlueprint::project(&sparse, &[1.; MaturationGroup::COUNT]);
        assert_eq!(
            only.affordable(&sparse, &sparse, position, 200, &physical),
            only
        );
        assert_eq!(
            SkillBlueprint::default().fitted(&[0.; SKILL_COUNT], position, 200, &physical),
            SkillBlueprint::default()
        );
    }

    /// A profile sitting on every target of his blueprint scores his
    /// potential, within a point.
    #[test]
    fn the_blueprint_is_worth_his_potential() {
        for player in intakes() {
            let position = player.position();
            let pa = player.player_attributes.potential_ability;
            let targets =
                SkillBlueprint::targets(&player.development.blueprint.weights(), position, pa);
            let score = SkillBlueprint::score(position, &targets);
            assert!(
                (score - pa as f32).abs() <= 1.0,
                "{position:?} PA {pa}: his blueprint's targets score {score:.1}"
            );
        }
    }

    /// Within each family the targets stand in the order of his attributes.
    #[test]
    fn targets_keep_his_order() {
        for player in intakes() {
            let today = NaiveDate::from_ymd_opt(2026, 8, 1).unwrap();
            let age = DateUtils::age_in_years(player.birth_date, today);
            let held = PositionalSkillCeilings::held_shares(&player, age);
            let values = player.skills_to_array();
            let position = player.position();
            let pa = player.player_attributes.potential_ability;
            let blueprint = SkillBlueprint::project(&values, &held);
            let physical = PhysicalPotential::new(&values, age);
            for shape in [
                blueprint,
                blueprint.fitted(&values, position, pa, &physical),
            ] {
                let targets = SkillBlueprint::targets(&shape.weights(), position, pa);
                for a in 0..SKILL_COUNT {
                    for b in 0..SKILL_COUNT {
                        let same_family = PositionalSkillCeilings::maturation_group(a)
                            == PositionalSkillCeilings::maturation_group(b);
                        if !same_family
                            || values[a] <= 0.0
                            || values[b] <= 0.0
                            || PositionalSkillCeilings::is_condition(a)
                            || PositionalSkillCeilings::is_condition(b)
                            || values[a] <= values[b] + 0.05
                        {
                            continue;
                        }
                        assert!(
                            targets[a] >= targets[b] - 0.15,
                            "attribute {a} ({:.2}) is above {b} ({:.2}), its target {:.2} is not ({:.2})",
                            values[a],
                            values[b],
                            targets[a],
                            targets[b]
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn a_plan_tilts_the_blueprint_toward_its_attribute() {
        let mut weights = [1.0f32; SKILL_COUNT];
        weights[super::super::SkillKey::GkHandling.idx()] = 0.0;
        let tilted = SkillBlueprint::tilted(
            weights,
            &[TrainingFocus::SpecificSkill(SkillType::Crossing)],
        );
        assert!(tilted[super::super::SkillKey::Crossing.idx()] > 1.0);
        assert!(tilted[super::super::SkillKey::Crossing.idx()] <= 1.0 + SkillBlueprint::MAX_TILT);
        assert_eq!(tilted[super::super::SkillKey::Passing.idx()], 1.0);
    }
}
