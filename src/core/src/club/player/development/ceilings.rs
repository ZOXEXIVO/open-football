//! Per-attribute ceilings: the player's own blueprint sized to the share of
//! his potential his age and football let him hold. Ceilings gate growth,
//! never cut:
//! callers must lift the ceiling to the pre-gain value when a skill
//! already sits above it (imports, legacy states).

use super::blueprint::SkillBlueprint;
use super::opening::Opening;
use super::skills_array::{
    SK_ACCELERATION, SK_AGILITY, SK_BALANCE, SK_JUMPING, SK_MATCH_READINESS, SK_NATURAL_FITNESS,
    SK_PACE, SKILL_COUNT, SkillCategory, SkillKey,
};
use crate::club::player::maturation::{MaturationGroup, SkillMaturation};
use crate::club::player::player::Player;

pub struct PositionalSkillCeilings {
    arr: [f32; SKILL_COUNT],
}

impl PositionalSkillCeilings {
    /// Ceiling for each skill: what the player's potential allows in this
    /// position, scaled by how much of that kind of skill a player his age
    /// has grown into yet.
    ///
    /// The age term is the fix for a model that used to contradict
    /// itself. Potential says where a player finishes; it never said
    /// *when*, so the tick let a sixteen-year-old grow his decisions and
    /// composure to a finished professional's level while the generator
    /// would have built the same boy at 0.55 of it. Both now read
    /// [`SkillMaturation`]. A mind arrives late, and until it does, the
    /// ceiling holds it back — which is what makes a teenager play like a
    /// teenager instead of like the player he is going to become.
    ///
    /// Maturity is a share of the player's *ability*: a family at 0.72
    /// holds the attributes of a player of 0.72 × PA. On the calibrated CA
    /// scale, whose zero sits near attribute level 6, the same share of
    /// the attribute level is a far smaller share of ability: read that
    /// way, the ceiling capped each age at its typical player rather than
    /// its best.
    ///
    /// The part of each family that only matches build
    /// ([`SkillMaturation::match_share`]) opens with the football he is
    /// getting: training brings every young player along, but only one
    /// who plays grows into the whole of his age's share. The other
    /// channels differ in rate only, and rates converge on the same
    /// ceiling — whoever falls behind trains it back.
    ///
    /// An established technical, judgement or goalkeeper strength can already exceed
    /// that curve at creation. Use his progress since then to open a share
    /// of what remains between the starting value and his mature target.
    pub fn for_player(player: &Player, age: f32) -> Self {
        Self::sized(player, age, &Self::held_shares(player, age))
    }

    /// What a player with no football can hold. Used for physical maturation.
    pub fn without_football(player: &Player, age: f32) -> Self {
        Self::sized(player, age, &Self::unplayed_shares(player, age))
    }

    /// The actual session limit, including work consolidated between games.
    pub fn for_training(player: &Player, age: f32) -> Self {
        let (weights, level) = player.development.profile(player);
        Self::training_where(player, age, &weights, Some(level), |_| true)
    }

    pub(super) fn training_where(
        player: &Player,
        age: f32,
        weights: &[f32; SKILL_COUNT],
        peak: Option<f32>,
        wanted: impl Fn(usize) -> bool,
    ) -> Self {
        const REINFORCEMENT: f32 = 0.03;
        let unplayed = Self::unplayed_shares(player, age);
        let mut limit = Self::sized_where(player, age, &unplayed, weights, peak, &wanted);
        let played = Self::held_shares(player, age);
        let eligible = |i: usize| {
            if !wanted(i) {
                return false;
            }
            let family = Self::maturation_group(i);
            let practised = matches!(
                family,
                MaturationGroup::Technical | MaturationGroup::Goalkeeping
            ) || SkillKey::JUDGEMENT.contains(&SkillKey::ALL[i]);
            practised && played[family as usize] > unplayed[family as usize]
        };
        let games = Self::sized_where(player, age, &played, weights, peak, eligible);
        for (value, full) in limit.arr.iter_mut().zip(games.arr) {
            *value += (full - *value).max(0.) * REINFORCEMENT;
        }
        limit
    }

    fn sized(player: &Player, age: f32, held: &[f32; MaturationGroup::COUNT]) -> Self {
        let (weights, level) = player.development.profile(player);
        Self::sized_where(player, age, held, &weights, Some(level), |_| true)
    }

    /// Ceilings of the attributes `wanted` picks, from `weights`; the rest
    /// read zero. A family's level is solved only if one of its attributes
    /// is wanted. Past his peak each attribute holds its own share of what
    /// ageing leaves, as he keeps his body.
    pub(super) fn sized_where(
        player: &Player,
        age: f32,
        held: &[f32; MaturationGroup::COUNT],
        weights: &[f32; SKILL_COUNT],
        mut peak: Option<f32>,
        wanted: impl Fn(usize) -> bool,
    ) -> Self {
        let position = player.position();
        let potential = player.player_attributes.potential_ability as f32;
        let maturity_age = player.development.age(age);
        let keep = player.ageing_keep();
        let base = player
            .individual_training
            .as_ref()
            .map(|_| player.development.base(player));
        let shape = base.as_ref().unwrap_or(weights);
        let mental = MaturationGroup::Mental;
        let unplayed = SkillMaturation::ratio(maturity_age, mental)
            * (1. - SkillMaturation::match_share(mental));
        let bank = if held[mental as usize] > unplayed {
            player.development.football.of(mental)
        } else {
            0.
        };
        let mut levels = [None; MaturationGroup::COUNT];
        let mut arr = [0.0f32; SKILL_COUNT];
        for i in 0..SKILL_COUNT {
            if weights[i] <= 0.0 || !wanted(i) {
                continue;
            }
            let group = Self::maturation_group(i) as usize;
            let level = *levels[group].get_or_insert_with(|| {
                SkillBlueprint::level(position, potential * held[group], shape)
            });
            let aged = SkillMaturation::aged_attribute(maturity_age, i, keep);
            let ordinary = level * weights[i];
            let target = || {
                let full =
                    *peak.get_or_insert_with(|| SkillBlueprint::level(position, potential, shape));
                full * weights[i]
            };
            arr[i] = if (SK_ACCELERATION..SK_MATCH_READINESS).contains(&i) {
                let maximum = player
                    .development
                    .physical
                    .aged_limit(i, maturity_age, keep, target);
                (ordinary * aged).clamp(1., maximum)
            } else {
                let limit = match &player.development.opening {
                    Opening::Ahead(start) => {
                        let mut target = target;
                        let base = start.limit(
                            i,
                            held[group],
                            ordinary,
                            position.is_goalkeeper(),
                            &mut target,
                        );
                        if group == mental as usize && bank > 0. {
                            start.experienced(i, base, target().clamp(1., 20.), bank)
                        } else {
                            base
                        }
                    }
                    _ => ordinary,
                };
                (limit * aged).clamp(1., 20.)
            };
        }
        PositionalSkillCeilings { arr }
    }

    /// The share of his eventual ability each maturation family holds at
    /// `age`: its maturity at his own pace of maturing, less the part only
    /// matches build in proportion to the football he has not had.
    pub(crate) fn held_shares(player: &Player, age: f32) -> [f32; MaturationGroup::COUNT] {
        let age = player.development.age(age);
        let football = &player.development.football;
        let experience = player.development.preparation.experience();
        MaturationGroup::ALL.map(|group| {
            // Let sustained, well-prepared starts bring his skills to
            // maturity before ageing takes his early strengths back.
            let experience = if group == MaturationGroup::Goalkeeping {
                player.development.preparation.keeper_experience()
            } else {
                experience
            };
            let matches = SkillMaturation::match_share(group);
            let held = SkillMaturation::experienced_ratio(age, group, experience)
                * (1.0 - matches * (1.0 - football.of(group)));
            if group == MaturationGroup::Goalkeeping
                && player.position().is_goalkeeper()
                && let Opening::Ahead(start) = &player.development.opening
            {
                start.keeper_share(
                    held,
                    SkillMaturation::ratio(age, group) * (1. - matches),
                    SkillMaturation::experienced_ratio(age, group, 1.),
                )
            } else {
                held
            }
        })
    }

    /// The held share of a player with no football banked.
    pub(crate) fn unplayed_shares(player: &Player, age: f32) -> [f32; MaturationGroup::COUNT] {
        let age = player.development.age(age);
        MaturationGroup::ALL.map(|group| {
            SkillMaturation::ratio(age, group) * (1.0 - SkillMaturation::match_share(group))
        })
    }

    /// Match readiness sits in the attribute array and is a condition: no
    /// development rule reads it.
    pub(crate) fn is_condition(idx: usize) -> bool {
        idx == SK_MATCH_READINESS
    }

    pub fn get(&self, key: SkillKey) -> f32 {
        self.arr[key.idx()]
    }

    pub(super) fn at(&self, idx: usize) -> f32 {
        self.arr[idx]
    }

    /// Bridge one skill onto its maturation family. Separate enums on
    /// purpose — the generator and the tick index skills differently, so
    /// they share the curve, not a layout.
    ///
    /// Keyed on the skill rather than on its category because the
    /// explosive split lives INSIDE `SkillCategory::Physical`: speed and
    /// leap mature years before strength and stamina do.
    pub fn maturation_group(idx: usize) -> MaturationGroup {
        match SkillCategory::of(idx) {
            SkillCategory::Technical => MaturationGroup::Technical,
            SkillCategory::Mental => MaturationGroup::Mental,
            SkillCategory::Goalkeeping => MaturationGroup::Goalkeeping,
            SkillCategory::Physical => match idx {
                // The generator's own earliest-peaking band (18-24).
                // `match_readiness` is match sharpness, not a grown
                // physical quality, so it stays with the slow-maturing
                // group where the tick has always treated it.
                SK_ACCELERATION | SK_PACE | SK_AGILITY | SK_JUMPING | SK_BALANCE
                | SK_NATURAL_FITNESS => MaturationGroup::Explosive,
                _ => MaturationGroup::Physical,
            },
        }
    }
}
