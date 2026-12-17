//! Work done on a player's attributes, and the one rule that turns it into
//! ability: progress along his blueprint, read against the headroom his
//! ceilings leave, at his plasticity, as much as he takes in, inside his
//! potential.

use super::blueprint::SkillBlueprint;
use super::ceilings::PositionalSkillCeilings;
use super::ledger::GrowthSource;
use super::skills_array::{SKILL_COUNT, SkillKey};
use crate::club::player::maturation::SkillMaturation;
use crate::club::player::player::Player;
use crate::utils::DateUtils;
use chrono::NaiveDate;

/// What one session gave one player: repetitions of each attribute, and
/// their quality (the coach who took him, the facility, how well he
/// executed the session, the squad's chemistry and his bond with the coach).
#[derive(Debug, Clone, Copy)]
pub struct SessionWork {
    reps: [f32; SKILL_COUNT],
    quality: f32,
}

impl Default for SessionWork {
    fn default() -> Self {
        SessionWork {
            reps: [0.0; SKILL_COUNT],
            quality: 1.0,
        }
    }
}

impl SessionWork {
    pub fn practise(&mut self, key: SkillKey, reps: f32) {
        self.reps[key.idx()] += reps;
    }

    pub fn reps(&self, key: SkillKey) -> f32 {
        self.reps[key.idx()]
    }

    pub fn total_reps(&self) -> f32 {
        self.reps.iter().sum()
    }

    pub fn quality(&self) -> f32 {
        self.quality
    }

    pub fn scale_reps(&mut self, factor: f32) {
        for r in &mut self.reps {
            *r *= factor;
        }
    }

    pub fn scale_quality(&mut self, factor: f32) {
        self.quality *= factor;
    }

    pub(super) fn reps_at(&self, idx: usize) -> f32 {
        self.reps[idx]
    }
}

/// How much recent practice a player can bring into his next game, and
/// how far sustained, well-prepared football has advanced his development.
/// Only the preparation fades. Neither figure grants a skill or a minute.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct MatchPreparation {
    last: Option<NaiveDate>,
    recent: f32,
    experience: f32,
}

impl MatchPreparation {
    // At 40-45 full games a season this takes roughly eight excellent
    // seasons. These are effective games after fit, preparation and
    // absorption, so a difficult spell can take considerably longer.
    const CAREER_GAMES: f32 = 330.;

    /// A week without sessions halves preparation. Use elapsed days so a
    /// layoff, a season break or a change of club needs no special handling.
    fn remaining(&self, date: NaiveDate) -> f32 {
        let Some(last) = self.last else {
            return 0.;
        };
        let days = (date - last).num_days().max(0) as f32;
        self.recent * (-days / 7.).exp2()
    }

    pub fn train(&mut self, date: NaiveDate, reps: f32, quality: f32) {
        // Ordinary drills already earn their own gains. Good coaching,
        // facilities, rapport and execution add to match preparation.
        // One full technical session supplies up to half the remaining room.
        let support = ((quality - 0.65) / 0.75).clamp(0., 1.);
        let dose = (reps / 0.40).clamp(0., 0.5) * support;
        if dose > 0. {
            let recent = self.remaining(date);
            self.recent = recent + (1. - recent) * dose;
            self.last = Some(date);
        }
    }

    pub fn play(&mut self, date: NaiveDate, matches: f32, absorption: f32) -> f32 {
        let ready = self.remaining(date);
        let learned = matches * ready * absorption / Self::CAREER_GAMES;
        self.experience = (self.experience + learned).min(1.);
        1. + 2. * ready * self.experience()
    }

    pub fn experience(&self) -> f32 {
        // A few good sessions cannot replace missed seasons of football.
        self.experience * self.experience
    }
}

/// How much of the work that reaches him a player takes in: his character
/// (professionalism, ambition, determination, work rate) and the state of
/// his body (condition, jadedness, the recovery he owes).
pub(super) struct Absorption;

impl Absorption {
    pub(super) fn of(player: &Player) -> f32 {
        Self::character(player) * Self::body(player)
    }

    fn character(player: &Player) -> f32 {
        let weighted = player.attributes.professionalism * 0.40
            + player.attributes.ambition * 0.25
            + player.skills.mental.determination * 0.20
            + player.skills.mental.work_rate * 0.15;
        0.4 + weighted / 20.0 * 1.2
    }

    fn body(player: &Player) -> f32 {
        let condition =
            (player.player_attributes.condition_percentage() as f32 / 100.0).clamp(0.0, 1.0);
        let jaded = (player.player_attributes.jadedness.max(0) as f32 / 10_000.0).clamp(0.0, 1.0);
        let debt = (player.load.recovery_debt / 800.0).clamp(0.0, 1.0);
        ((0.55 + condition * 0.45) * (1.0 - jaded * 0.35) * (1.0 - debt * 0.2)).clamp(0.4, 1.0)
    }
}

/// Holds a profile's ability at his potential: a change that would score
/// past it keeps its losses and gives back its gains in proportion.
pub(super) struct PotentialBudget;

impl PotentialBudget {
    pub(super) fn hold(
        player: &Player,
        before: &[f32; SKILL_COUNT],
        after: [f32; SKILL_COUNT],
    ) -> [f32; SKILL_COUNT] {
        let position = player.position();
        let potential = player.player_attributes.potential_ability;
        let ca_of = |arr: &[f32; SKILL_COUNT]| -> u8 {
            let mut probe = player.skills;
            probe.write_from_array(arr);
            probe.calculate_ability_for_position(position)
        };
        if ca_of(&after) <= potential {
            return after;
        }
        let blend = |t: f32| -> [f32; SKILL_COUNT] {
            let mut out = *before;
            for i in 0..SKILL_COUNT {
                let d = after[i] - before[i];
                out[i] = before[i] + if d > 0.0 { d * t } else { d };
            }
            out
        };
        if ca_of(&blend(0.0)) >= potential {
            return blend(0.0);
        }
        let (mut lo, mut hi) = (0.0f32, 1.0f32);
        for _ in 0..8 {
            let mid = (lo + hi) * 0.5;
            if ca_of(&blend(mid)) > potential {
                hi = mid;
            } else {
                lo = mid;
            }
        }
        blend(lo)
    }
}

impl Player {
    /// Turn `work` (progress per attribute before his plasticity, his
    /// absorption and his headroom) into attribute change. Each attribute
    /// moves by a share of his own range, from the scale's zero (or half
    /// its target, if lower) to its target at his potential, so the same
    /// work moves a low and a high potential alike. It slows as the
    /// attribute nears its ceiling and stops there; an attribute he does
    /// not have stays absent. Matches alone can use the whole limit.
    pub(super) fn grow(
        &mut self,
        work: &[f32; SKILL_COUNT],
        date: NaiveDate,
        source: GrowthSource,
    ) {
        let age = DateUtils::age_in_years(self.birth_date, date);
        let maturity_age = self.development.age(age);
        let weights = self.development.weights(self);
        let level = SkillBlueprint::level(
            self.position(),
            self.player_attributes.potential_ability as f32,
            &weights,
        );
        let wanted = |i: usize| work[i] > 0.;
        let ceilings = if source == GrowthSource::Matches {
            let held = PositionalSkillCeilings::held_shares(self, age);
            PositionalSkillCeilings::sized_where(self, age, &held, &weights, Some(level), wanted)
        } else {
            PositionalSkillCeilings::training_where(self, age, &weights, Some(level), wanted)
        };
        let absorb = Absorption::of(self);
        let before = self.skills_to_array();
        let mut after = before;
        for i in 0..SKILL_COUNT {
            let value = before[i];
            if work[i] <= 0.0 || value <= 0.0 || PositionalSkillCeilings::is_condition(i) {
                continue;
            }
            let ceiling = ceilings.at(i);
            if value >= ceiling {
                continue;
            }
            let target = (level * weights[i]).clamp(1.0, 20.0);
            let floor = SkillBlueprint::ZERO.min(target * 0.5);
            let range = (target - floor).max(0.5);
            let headroom = ((ceiling - value) / (ceiling - floor).max(0.5)).clamp(0.0, 1.0);
            let plasticity = SkillMaturation::plasticity(
                maturity_age - SkillMaturation::attribute_shift(i),
                PositionalSkillCeilings::maturation_group(i),
            );
            // Experienced regulars can polish a skill close to its limit.
            // Both rates slow to zero at the same individual ceiling.
            let response = if source == GrowthSource::Matches {
                let experience = self.development.preparation.experience();
                headroom + experience * (headroom.sqrt() - headroom)
            } else {
                headroom
            };
            let progress = work[i] * plasticity * absorb * response;
            after[i] = (value + progress * range).min(ceiling);
        }
        self.settle(before, after, source);
    }

    /// Land a change of attributes: inside his potential, written back,
    /// recorded by its source, and his ability re-read.
    pub(super) fn settle(
        &mut self,
        before: [f32; SKILL_COUNT],
        after: [f32; SKILL_COUNT],
        source: GrowthSource,
    ) {
        let after = PotentialBudget::hold(self, &before, after);
        self.skills.write_from_array(&after);
        self.development.ledger.record(source, &before, &after);
        self.player_attributes.current_ability = self
            .skills
            .calculate_ability_for_position(self.position())
            .min(self.player_attributes.potential_ability);
    }
}
