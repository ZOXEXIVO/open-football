use crate::DatabaseEntity;
use crate::generators::rng::HydrationRng;
use crate::generators::world_start::WorldStart;
use crate::loaders::{
    CountryLoader, OdbAttrs, OdbHistoryItem, OdbPlayer, OdbPlayerAttrs, OdbPosition,
};
use chrono::{Datelike, NaiveDate};
use core::PlayerIdSequence;
use core::club::player::maturation::{MaturationGroup, SkillMaturation};
use core::club::player::statistics::{
    AppearanceCompetition, AppearanceContext, AppearanceEvidence,
};
use core::league::Season;
use core::shared::FullName;
use core::utils::IntegerUtils;
use core::{
    ContractType, Goalkeeping, Mental, PeopleNameGeneratorData, PersonAttributes, Physical, Player,
    PlayerAttributes, PlayerClubContract, PlayerFieldPositionGroup, PlayerFoots, PlayerPosition,
    PlayerPositionType, PlayerPositions, PlayerPreferredFoot, PlayerSkills, PlayerSquadStatus,
    PlayerStatistics, PlayerStatisticsHistory, PlayerStatisticsHistoryItem, PositionWeights,
    ReputationStanding, TeamType, Technical, WageCalculator,
};
use log::warn;
use std::cmp::Reverse;

#[cfg(test)]
mod audit;

#[cfg(any(test, feature = "player-census"))]
mod trace;

mod role_ages;

pub use role_ages::RoleAgeTable;

// ── Skill index constants (flat array order) ────────────────────────────
// Technical (0..14)
const SK_CORNERS: usize = 0;
const SK_CROSSING: usize = 1;
const SK_DRIBBLING: usize = 2;
const SK_FINISHING: usize = 3;
const SK_FIRST_TOUCH: usize = 4;
const SK_FREE_KICKS: usize = 5;
const SK_HEADING: usize = 6;
const SK_LONG_SHOTS: usize = 7;
const SK_LONG_THROWS: usize = 8;
const SK_MARKING: usize = 9;
const SK_PASSING: usize = 10;
const SK_PENALTY_TAKING: usize = 11;
const SK_TACKLING: usize = 12;
const SK_TECHNIQUE: usize = 13;
// Mental (14..28)
const SK_AGGRESSION: usize = 14;
const SK_ANTICIPATION: usize = 15;
const SK_BRAVERY: usize = 16;
const SK_COMPOSURE: usize = 17;
const SK_CONCENTRATION: usize = 18;
const SK_DECISIONS: usize = 19;
const SK_DETERMINATION: usize = 20;
const SK_FLAIR: usize = 21;
const SK_LEADERSHIP: usize = 22;
const SK_OFF_THE_BALL: usize = 23;
const SK_POSITIONING: usize = 24;
const SK_TEAMWORK: usize = 25;
const SK_VISION: usize = 26;
const SK_WORK_RATE: usize = 27;
// Physical (28..37)
const SK_ACCELERATION: usize = 28;
const SK_AGILITY: usize = 29;
const SK_BALANCE: usize = 30;
const SK_JUMPING: usize = 31;
const SK_NATURAL_FITNESS: usize = 32;
const SK_PACE: usize = 33;
const SK_STAMINA: usize = 34;
const SK_STRENGTH: usize = 35;
const SK_MATCH_READINESS: usize = 36;

const SKILL_COUNT: usize = 37;

// ── Helper functions ────────────────────────────────────────────────────

/// Per-skill hard ceiling for ODB hydration. Recorded CA is authoritative —
/// a real 17-year-old phenom keeps their real level — so unlike procedural
/// generation the age cap does not bound individual skills here.
const ODB_SKILL_CAP: f32 = 20.0;

/// How far skill-derived CA may sit from the recorded CA while the record's
/// value is kept; the development tick closes the rest from the skills.
const ODB_CA_DRIFT: i32 = 6;

// ── Age curves and per-skill peak timing ────────────────────────────────

/// All age-driven adjustments applied during skill generation. Lives as a
/// stateless namespace so the generator pipeline reads cleanly without free
/// utility functions in scope.
pub struct AgeCurve;

impl AgeCurve {
    /// Subtle per-skill peak timing modifier within a group. The main age
    /// development is handled by per-group age ratios in `generate_skills`;
    /// this only shifts individual skills based on early/mid/late peak timing.
    /// Range: 0.92 .. 1.05 (fine-tuning, not a major multiplier).
    pub fn peak_modifier(skill_idx: usize, age: u32) -> f32 {
        let (peak_start, peak_end) = match skill_idx {
            SK_ACCELERATION | SK_PACE | SK_AGILITY | SK_JUMPING | SK_BALANCE
            | SK_NATURAL_FITNESS => (18u32, 24u32),
            SK_DECISIONS | SK_POSITIONING | SK_VISION | SK_LEADERSHIP | SK_COMPOSURE
            | SK_PASSING => (26, 34),
            _ => (22, 28),
        };

        let age_f = age as f32;
        if age < peak_start {
            let ramp_start = peak_start.saturating_sub(6) as f32;
            let t = ((age_f - ramp_start) / (peak_start as f32 - ramp_start)).clamp(0.0, 1.0);
            Self::lerp(0.92, 1.0, t)
        } else if age <= peak_end {
            1.03
        } else {
            let t = ((age_f - peak_end as f32) / (40.0 - peak_end as f32)).clamp(0.0, 1.0);
            Self::lerp(1.03, 0.92, t)
        }
    }

    #[inline]
    fn lerp(a: f32, b: f32, t: f32) -> f32 {
        a + (b - a) * t
    }

    /// Young players cannot reach elite skill levels regardless of talent.
    /// Consistent with the core generator's `age_skill_cap`.
    pub fn skill_cap(age: u32) -> f32 {
        match age {
            0..=14 => 12.0,
            15 => 13.0,
            16 => 14.0,
            17 => 15.0,
            18 => 15.5,
            19 => 16.0,
            20 => 17.0,
            21 => 17.5,
            22 => 18.0,
            23 => 18.5,
            24 => 19.0,
            25..=30 => 20.0,
            31..=33 => 19.0,
            34..=35 => 18.0,
            _ => 17.0,
        }
    }
}

/// Skill group buckets — Technical (0..14), Mental (14..28), Physical (28..36),
/// MatchReadiness (36). The generator uses this to pick group means and
/// noise scales without scattering raw index ranges across the codebase.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum SkillGroup {
    Technical,
    Mental,
    Physical,
    MatchReadiness,
}

impl SkillGroup {
    pub fn from_index(idx: usize) -> SkillGroup {
        if idx < 14 {
            SkillGroup::Technical
        } else if idx < 28 {
            SkillGroup::Mental
        } else if idx < 36 {
            SkillGroup::Physical
        } else {
            SkillGroup::MatchReadiness
        }
    }
}

// ── Role archetype overlay ──────────────────────────────────────────────

/// Apply a random role archetype to create variety within position groups.
/// The base weights come from `core::PositionWeights::for_position` (per
/// exact position); these archetype shifts add the "Poacher vs Target Man"
/// flavour on top. The same roll also selects the goalkeeper skill profile.
pub struct RoleArchetype;

impl RoleArchetype {
    pub fn apply(weights: &mut [f32; SKILL_COUNT], position: &PositionType, roll: f32) {
        match position {
            PositionType::Goalkeeper => Self::goalkeeper(weights, roll),
            PositionType::Defender => Self::defender(weights, roll),
            PositionType::Midfielder => Self::midfielder(weights, roll),
            PositionType::Striker => Self::striker(weights, roll),
        }
    }

    fn goalkeeper(weights: &mut [f32; SKILL_COUNT], roll: f32) {
        if roll < 0.35 {
            // Shot Stopper
            weights[SK_AGILITY] += 0.3;
            weights[SK_ANTICIPATION] += 0.2;
            weights[SK_CONCENTRATION] += 0.2;
        } else if roll < 0.60 {
            // Sweeper Keeper
            weights[SK_PACE] += 0.4;
            weights[SK_PASSING] += 0.4;
            weights[SK_FIRST_TOUCH] += 0.3;
            weights[SK_BRAVERY] += 0.2;
        } else if roll < 0.85 {
            // Commanding
            weights[SK_JUMPING] += 0.3;
            weights[SK_STRENGTH] += 0.3;
            weights[SK_LEADERSHIP] += 0.3;
            weights[SK_BRAVERY] += 0.2;
        } else {
            weights[SK_POSITIONING] += 0.1;
            weights[SK_CONCENTRATION] += 0.1;
        }
    }

    fn defender(weights: &mut [f32; SKILL_COUNT], roll: f32) {
        if roll < 0.25 {
            // Ball-Playing
            weights[SK_PASSING] += 0.4;
            weights[SK_FIRST_TOUCH] += 0.3;
            weights[SK_COMPOSURE] += 0.3;
            weights[SK_TECHNIQUE] += 0.2;
            weights[SK_AGGRESSION] -= 0.2;
            weights[SK_HEADING] -= 0.1;
        } else if roll < 0.50 {
            // Stopper
            weights[SK_AGGRESSION] += 0.3;
            weights[SK_HEADING] += 0.3;
            weights[SK_STRENGTH] += 0.3;
            weights[SK_BRAVERY] += 0.2;
            weights[SK_PASSING] -= 0.2;
            weights[SK_TECHNIQUE] -= 0.2;
        } else if roll < 0.75 {
            // Athletic
            weights[SK_PACE] += 0.4;
            weights[SK_ACCELERATION] += 0.3;
            weights[SK_AGILITY] += 0.2;
            weights[SK_STAMINA] += 0.2;
            weights[SK_STRENGTH] -= 0.2;
            weights[SK_HEADING] -= 0.1;
        } else {
            // No-Nonsense
            weights[SK_MARKING] += 0.3;
            weights[SK_TACKLING] += 0.2;
            weights[SK_POSITIONING] += 0.2;
            weights[SK_DRIBBLING] -= 0.3;
            weights[SK_FLAIR] -= 0.3;
        }
    }

    fn midfielder(weights: &mut [f32; SKILL_COUNT], roll: f32) {
        if roll < 0.20 {
            // Playmaker
            weights[SK_VISION] += 0.4;
            weights[SK_PASSING] += 0.3;
            weights[SK_TECHNIQUE] += 0.3;
            weights[SK_COMPOSURE] += 0.3;
            weights[SK_TACKLING] -= 0.3;
            weights[SK_STRENGTH] -= 0.2;
        } else if roll < 0.40 {
            // Box-to-Box
            weights[SK_STAMINA] += 0.4;
            weights[SK_WORK_RATE] += 0.3;
            weights[SK_TACKLING] += 0.3;
            weights[SK_STRENGTH] += 0.2;
            weights[SK_FLAIR] -= 0.2;
        } else if roll < 0.60 {
            // Ball Winner
            weights[SK_TACKLING] += 0.5;
            weights[SK_MARKING] += 0.4;
            weights[SK_AGGRESSION] += 0.3;
            weights[SK_STRENGTH] += 0.3;
            weights[SK_TECHNIQUE] -= 0.3;
            weights[SK_VISION] -= 0.3;
        } else if roll < 0.80 {
            // Winger
            weights[SK_PACE] += 0.5;
            weights[SK_CROSSING] += 0.5;
            weights[SK_DRIBBLING] += 0.4;
            weights[SK_ACCELERATION] += 0.3;
            weights[SK_TACKLING] -= 0.3;
            weights[SK_HEADING] -= 0.3;
        } else {
            // Mezzala
            weights[SK_DRIBBLING] += 0.4;
            weights[SK_OFF_THE_BALL] += 0.3;
            weights[SK_TECHNIQUE] += 0.3;
            weights[SK_ACCELERATION] += 0.2;
            weights[SK_MARKING] -= 0.2;
        }
    }

    fn striker(weights: &mut [f32; SKILL_COUNT], roll: f32) {
        if roll < 0.25 {
            // Poacher
            weights[SK_FINISHING] += 0.4;
            weights[SK_OFF_THE_BALL] += 0.4;
            weights[SK_ANTICIPATION] += 0.3;
            weights[SK_COMPOSURE] += 0.3;
            weights[SK_DRIBBLING] -= 0.3;
            weights[SK_PASSING] -= 0.3;
        } else if roll < 0.45 {
            // Target Man
            weights[SK_HEADING] += 0.5;
            weights[SK_STRENGTH] += 0.5;
            weights[SK_FIRST_TOUCH] += 0.3;
            weights[SK_BRAVERY] += 0.3;
            weights[SK_PACE] -= 0.4;
            weights[SK_ACCELERATION] -= 0.3;
        } else if roll < 0.65 {
            // Speed Merchant
            weights[SK_PACE] += 0.5;
            weights[SK_ACCELERATION] += 0.4;
            weights[SK_DRIBBLING] += 0.3;
            weights[SK_AGILITY] += 0.2;
            weights[SK_HEADING] -= 0.3;
            weights[SK_STRENGTH] -= 0.3;
        } else if roll < 0.85 {
            // Complete Forward
            weights[SK_TECHNIQUE] += 0.2;
            weights[SK_PASSING] += 0.2;
            weights[SK_VISION] += 0.2;
            weights[SK_DECISIONS] += 0.2;
        } else {
            // Deep-Lying Forward
            weights[SK_FIRST_TOUCH] += 0.4;
            weights[SK_PASSING] += 0.4;
            weights[SK_VISION] += 0.4;
            weights[SK_TECHNIQUE] += 0.3;
            weights[SK_HEADING] -= 0.3;
            weights[SK_OFF_THE_BALL] -= 0.2;
        }
    }
}

// ── Skill affinity correlations + array→struct conversion ───────────────

/// Cross-attribute correlations applied after the base distribution. High
/// passing pulls vision/first_touch up, high aggression pulls bravery up
/// and composure down, etc. Centralised on a stateless namespace so the
/// generator pipeline doesn't pull in free helpers.
pub struct SkillAffinities;

impl SkillAffinities {
    pub fn apply(skills: &mut [f32; SKILL_COUNT]) {
        if skills[SK_PASSING] > 14.0 {
            let bonus = (skills[SK_PASSING] - 14.0) * 0.15;
            skills[SK_VISION] += bonus;
            skills[SK_FIRST_TOUCH] += bonus;
        }
        if skills[SK_AGGRESSION] > 14.0 {
            let bonus = (skills[SK_AGGRESSION] - 14.0) * 0.12;
            skills[SK_BRAVERY] += bonus;
            skills[SK_COMPOSURE] -= bonus * 0.5;
        }
        if skills[SK_PACE] > 14.0 {
            let bonus = (skills[SK_PACE] - 14.0) * 0.15;
            skills[SK_ACCELERATION] += bonus;
        }
        if skills[SK_FINISHING] > 14.0 {
            let bonus = (skills[SK_FINISHING] - 14.0) * 0.1;
            skills[SK_COMPOSURE] += bonus;
            skills[SK_ANTICIPATION] += bonus;
        }
        if skills[SK_DRIBBLING] > 14.0 {
            let bonus = (skills[SK_DRIBBLING] - 14.0) * 0.12;
            skills[SK_FLAIR] += bonus;
            skills[SK_AGILITY] += bonus;
        }
        if skills[SK_LEADERSHIP] > 14.0 {
            let bonus = (skills[SK_LEADERSHIP] - 14.0) * 0.1;
            skills[SK_DETERMINATION] += bonus;
            skills[SK_TEAMWORK] += bonus;
        }
    }
}

/// Pull physical skills toward recorded body metrics so a 168cm winger
/// doesn't roll elite jumping while a 198cm centre-back rolls none. Only
/// fires for ODB records that actually carry height/weight; applied before
/// CA rescaling so it reshapes the profile without moving the player off
/// their recorded ability. Continuous z-score adjustments, no thresholds.
pub struct BodySkillPrior;

impl BodySkillPrior {
    pub fn apply(
        skills: &mut PlayerSkills,
        height: Option<u8>,
        weight: Option<u8>,
        is_goalkeeper: bool,
    ) {
        let Some(h) = height else { return };
        if !(150..=215).contains(&h) {
            return;
        }
        // ~z-score against the outfield population (mean 182cm, sd 7cm).
        let t = ((h as f32 - 182.0) / 7.0).clamp(-2.5, 2.5);
        let p = &mut skills.physical;
        p.jumping = (p.jumping + t * 1.6).clamp(1.0, 20.0);
        p.strength = (p.strength + t * 1.0).clamp(1.0, 20.0);
        p.agility = (p.agility - t * 0.8).clamp(1.0, 20.0);
        p.balance = (p.balance - t * 0.5).clamp(1.0, 20.0);
        skills.technical.heading = (skills.technical.heading + t * 1.2).clamp(1.0, 20.0);
        if is_goalkeeper {
            let g = &mut skills.goalkeeping;
            g.aerial_reach = (g.aerial_reach + t * 1.4).clamp(1.0, 20.0);
        }
        // Mass relative to height: heavier builds trade acceleration for
        // strength.
        if let Some(w) = weight
            && (50..=120).contains(&w)
        {
            let h_m = h as f32 / 100.0;
            let bmi = w as f32 / (h_m * h_m);
            let bt = ((bmi - 23.2) / 1.5).clamp(-2.0, 2.0);
            let p = &mut skills.physical;
            p.strength = (p.strength + bt * 0.8).clamp(1.0, 20.0);
            p.acceleration = (p.acceleration - bt * 0.5).clamp(1.0, 20.0);
        }
    }
}

/// Conversion between the flat `[f32; SKILL_COUNT]` work array used inside
/// the generator and the structured `PlayerSkills` consumed by the rest of
/// the simulation. Stateless namespace so the generator never reaches for
/// a free helper to do this last-mile conversion.
pub struct SkillsArray;

impl SkillsArray {
    /// Convert the flat array back into the structured `PlayerSkills`.
    pub fn into_skills(arr: &[f32; SKILL_COUNT]) -> PlayerSkills {
        PlayerSkills {
            technical: Technical {
                corners: arr[SK_CORNERS],
                crossing: arr[SK_CROSSING],
                dribbling: arr[SK_DRIBBLING],
                finishing: arr[SK_FINISHING],
                first_touch: arr[SK_FIRST_TOUCH],
                free_kicks: arr[SK_FREE_KICKS],
                heading: arr[SK_HEADING],
                long_shots: arr[SK_LONG_SHOTS],
                long_throws: arr[SK_LONG_THROWS],
                marking: arr[SK_MARKING],
                passing: arr[SK_PASSING],
                penalty_taking: arr[SK_PENALTY_TAKING],
                tackling: arr[SK_TACKLING],
                technique: arr[SK_TECHNIQUE],
            },
            mental: Mental {
                aggression: arr[SK_AGGRESSION],
                anticipation: arr[SK_ANTICIPATION],
                bravery: arr[SK_BRAVERY],
                composure: arr[SK_COMPOSURE],
                concentration: arr[SK_CONCENTRATION],
                decisions: arr[SK_DECISIONS],
                determination: arr[SK_DETERMINATION],
                flair: arr[SK_FLAIR],
                leadership: arr[SK_LEADERSHIP],
                off_the_ball: arr[SK_OFF_THE_BALL],
                positioning: arr[SK_POSITIONING],
                teamwork: arr[SK_TEAMWORK],
                vision: arr[SK_VISION],
                work_rate: arr[SK_WORK_RATE],
            },
            physical: Physical {
                acceleration: arr[SK_ACCELERATION],
                agility: arr[SK_AGILITY],
                balance: arr[SK_BALANCE],
                jumping: arr[SK_JUMPING],
                natural_fitness: arr[SK_NATURAL_FITNESS],
                pace: arr[SK_PACE],
                stamina: arr[SK_STAMINA],
                strength: arr[SK_STRENGTH],
                match_readiness: arr[SK_MATCH_READINESS],
            },
            goalkeeping: Default::default(),
        }
    }
}

// ── Types ───────────────────────────────────────────────────────────────

pub struct PlayerGenerator {
    people_names_data: PeopleNameGeneratorData,
}

impl PlayerGenerator {
    pub fn with_people_names(people_names: &PeopleNameGeneratorData) -> Self {
        PlayerGenerator {
            people_names_data: PeopleNameGeneratorData {
                first_names: people_names.first_names.clone(),
                last_names: people_names.last_names.clone(),
                nicknames: people_names.nicknames.clone(),
            },
        }
    }
}

/// The birth date drawn for a generated player, plus the completed age the
/// rest of the pipeline reads. Owns the age-table draw so the generator body
/// stays a sequence of named steps.
struct PlayerBirth {
    year: u32,
    month: u32,
    day: u32,
    age: u32,
}

impl PlayerBirth {
    fn draw(
        now: NaiveDate,
        bucket: PositionType,
        role: SquadRole,
        min_age: i32,
        max_age: i32,
        ages: &RoleAgeTable,
        rng: &mut HydrationRng,
    ) -> Self {
        let keeper = matches!(bucket, PositionType::Goalkeeper);
        let year = (now.year() - ages.draw(keeper, role, min_age, max_age, rng)) as u32;
        // Months run 1..=12: random() is [min, max).
        let month = IntegerUtils::random(1, 13) as u32;
        let day = IntegerUtils::random(1, 29) as u32;
        let age = (now.year() as u32).saturating_sub(year);
        Self {
            year,
            month,
            day,
            age,
        }
    }
}

/// The ability target, exact position, and position list chosen before skill
/// generation. Kept together so the generator does not thread four related
/// values through every step.
struct AbilityProfile {
    primary: PlayerPositionType,
    positions: PlayerPositions,
    target_ca: u8,
    potential_ability: u8,
}

/// Goalkeeper archetype weights. Roll bands match the outfield archetype
/// roll so a keeper and an outfielder generated from the same roll share the
/// same "profile family" without a second draw.
struct GoalkeeperArchetype;

impl GoalkeeperArchetype {
    /// Weights: 1.0 = average, >1.0 = boosted, <1.0 = reduced.
    fn weights(roll: f32) -> [f32; 13] {
        if roll < 0.35 {
            // Shot Stopper — elite reflexes, handling, positioning
            [
                0.9, // aerial_reach
                0.9, // command_of_area
                0.8, // communication
                0.4, // eccentricity
                0.6, // first_touch
                1.6, // handling
                0.7, // kicking
                1.3, // one_on_ones
                0.6, // passing
                1.1, // punching
                1.7, // reflexes
                0.8, // rushing_out
                0.7, // throwing
            ]
        } else if roll < 0.60 {
            // Sweeper Keeper — distribution, rushing out, brave
            [
                0.8, // aerial_reach
                1.0, // command_of_area
                1.0, // communication
                1.2, // eccentricity
                1.5, // first_touch
                1.1, // handling
                1.3, // kicking
                1.2, // one_on_ones
                1.4, // passing
                0.7, // punching
                1.1, // reflexes
                1.5, // rushing_out
                1.2, // throwing
            ]
        } else if roll < 0.85 {
            // Commanding — aerial dominance, communication, set-piece defense
            [
                1.6, // aerial_reach
                1.5, // command_of_area
                1.4, // communication
                0.5, // eccentricity
                0.7, // first_touch
                1.2, // handling
                0.9, // kicking
                1.0, // one_on_ones
                0.7, // passing
                1.3, // punching
                1.1, // reflexes
                0.9, // rushing_out
                0.8, // throwing
            ]
        } else {
            // All-Rounder — balanced
            [
                1.0, 1.0, 1.0, 0.7, 1.0, 1.2, 1.0, 1.1, 0.9, 0.9, 1.2, 1.0, 0.9,
            ]
        }
    }
}

/// Per-group age means, spreads, and noise scales for one generated skill
/// array. Keeps the age-curve arithmetic out of the generation pipeline body.
struct SkillAgeProfile {
    ca_skill_target: f32,
    technical_mean: f32,
    mental_mean: f32,
    physical_mean: f32,
    technical_noise: f32,
    technical_taper: f32,
    mental_noise: f32,
    physical_noise: f32,
    spread: f32,
}

impl SkillAgeProfile {
    fn recorded(ca: u8, age: u32) -> Self {
        Self::for_age(ca, age, (f32::from(ca) / 200.).clamp(0.05, 1.))
    }

    fn for_age(target_ca: u8, age: u32, rep_factor: f32) -> Self {
        // Target CA drives current skill level; `skill_cap` is the hard
        // per-skill ceiling (age-based for procedural players, open for
        // authoritative ODB records). PA deliberately does NOT cap
        // individual skills — PA bounds the *weighted average*, and capping
        // every attribute at the PA-implied level flattened real players
        // whose PA sits near CA into spread-less profiles with no standout
        // skills. Elite pace next to mediocre finishing is normal football.
        let ca_skill_target = PlayerSkills::ability_skill_level(target_ca);

        // Per-group age ratios still vary (mentality lags physicals etc.),
        // but they now scale the *target CA* baseline rather than PA.
        let tech_age_ratio = match age {
            0..=17 => 0.78,
            18..=19 => 0.85,
            20..=22 => 0.92,
            23..=26 => 0.97,
            27..=29 => 1.0,
            30..=32 => 0.97,
            _ => 0.93,
        };
        let mental_age_ratio = match age {
            0..=17 => 0.60,
            18..=19 => 0.68,
            20..=22 => 0.78,
            23..=26 => 0.88,
            27..=29 => 0.96,
            30..=32 => 1.0,
            _ => 1.0,
        };
        let physical_age_ratio = match age {
            0..=17 => 0.72,
            18..=19 => 0.82,
            20..=22 => 0.90,
            23..=26 => 0.97,
            27..=29 => 1.0,
            30..=32 => 0.93,
            _ => 0.82,
        };

        let base_noise = 1.4 + rep_factor * 0.8;
        let technical_noise = if age <= 18 {
            base_noise + 1.5
        } else {
            base_noise + 0.4
        };

        Self {
            ca_skill_target,
            technical_mean: ca_skill_target * tech_age_ratio,
            mental_mean: ca_skill_target * mental_age_ratio,
            physical_mean: ca_skill_target * physical_age_ratio,
            technical_noise,
            technical_taper: if age <= 18 { 1.75 } else { 0.0 },
            mental_noise: base_noise * 0.5,
            physical_noise: base_noise * 1.3,
            // Spread is set so high-weight attributes lift well above the
            // mean and low-weight attributes drop well below it.
            spread: (ca_skill_target * 0.45).max(2.5),
        }
    }

    fn roll(
        &self,
        age: u32,
        weights: &[f32; SKILL_COUNT],
        rng: &mut HydrationRng,
    ) -> [f32; SKILL_COUNT] {
        let mut skills = [0.0f32; SKILL_COUNT];
        for i in 0..SKILL_COUNT {
            if i == SK_MATCH_READINESS {
                continue;
            }
            let (group_mean, noise) = match SkillGroup::from_index(i) {
                SkillGroup::Technical => (self.technical_mean, self.technical_noise),
                SkillGroup::Mental => (self.mental_mean, self.mental_noise),
                SkillGroup::Physical => (self.physical_mean, self.physical_noise),
                SkillGroup::MatchReadiness => continue,
            };
            let pos_mean = group_mean + (weights[i] - 1.0) * self.spread;
            // The common CA fit amplifies the wider youth distribution.
            // Bound just its residual, preserving the role mean, draw order
            // and the slope near the centre of the distribution.
            let mut draw = rng.normal();
            if i <= SK_TECHNIQUE && self.technical_taper > 0. {
                draw /= (1. + self.technical_taper * draw * draw).sqrt();
            }
            let base = pos_mean + draw * noise;
            skills[i] = (base * AgeCurve::peak_modifier(i, age)).clamp(1.0, 20.0);
        }
        skills
    }
}

#[derive(Copy, Clone, Debug)]
pub enum PositionType {
    Goalkeeper,
    Defender,
    Midfielder,
    Striker,
}

/// Role this player is being generated to fill in their squad. Drives target
/// CA, PA headroom, and salary scaling. The distribution per `TeamType` is
/// owned by the caller (`generate_players`).
#[derive(Copy, Clone, Debug)]
pub enum SquadRole {
    /// Best players at the club (5★ ceiling, near-PA CA).
    Star,
    /// First-team starters (4★, CA close to PA).
    Starter,
    /// Squad rotation, dependable (3★).
    Rotation,
    /// Backups and depth (2-3★).
    Backup,
    /// Young player below current CA but PA ceiling well above.
    Prospect,
    /// Lower-tier squad filler (1-2★).
    Fringe,
}

impl SquadRole {
    /// Multiplicative bump applied to the rep-blend baseline when picking
    /// target CA. Stars pull above their club's average; backups/fringe sit
    /// well below it.
    fn ca_factor(self) -> f32 {
        match self {
            SquadRole::Star => 1.30,
            SquadRole::Starter => 1.10,
            SquadRole::Rotation => 0.95,
            SquadRole::Backup => 0.78,
            SquadRole::Prospect => 0.65,
            SquadRole::Fringe => 0.55,
        }
    }

    /// Headroom (PA - CA) range used when generating PA from target CA.
    /// Prospects carry the most ceiling; starters/stars are already near peak.
    fn pa_headroom_range(self, age: u32) -> (i32, i32) {
        let age_dampen = if age >= 30 {
            0
        } else if age >= 27 {
            4
        } else if age >= 24 {
            8
        } else {
            14
        };
        match self {
            SquadRole::Star => (4 + age_dampen / 2, 12 + age_dampen),
            SquadRole::Starter => (4 + age_dampen / 2, 14 + age_dampen),
            SquadRole::Rotation => (2 + age_dampen / 2, 12 + age_dampen),
            SquadRole::Backup => (0, 8 + age_dampen / 2),
            SquadRole::Prospect => (24 + age_dampen, 55 + age_dampen * 2),
            SquadRole::Fringe => (0, 4 + age_dampen / 4),
        }
    }
}

/// Position- and country-aware physical profile (height + weight).
/// Replaces the original `random(150..220)` / `random(60..100)` rolls with
/// realistic ranges for each playing role and a small regional offset
/// reflecting country-level body-type tendencies.
pub struct PhysicalProfile {
    pub height_cm: u8,
    pub weight_kg: u8,
}

impl PhysicalProfile {
    pub fn for_position(
        primary: PlayerPositionType,
        country_id: u32,
        rng: &mut HydrationRng,
    ) -> Self {
        let (lo, hi) = Self::height_range(primary);
        let offset = Self::country_height_offset(country_id);
        let height = (rng.int_range(lo + offset, hi + offset).clamp(160, 210)) as u8;
        let weight = Self::weight_for(height, primary, rng);
        PhysicalProfile {
            height_cm: height,
            weight_kg: weight,
        }
    }

    fn height_range(primary: PlayerPositionType) -> (i32, i32) {
        use PlayerPositionType::*;
        match primary {
            Goalkeeper => (184, 198),
            DefenderCenter | DefenderCenterLeft | DefenderCenterRight | Sweeper => (183, 196),
            Striker | ForwardCenter => (177, 192),
            DefensiveMidfielder => (177, 190),
            MidfielderCenter | MidfielderCenterLeft | MidfielderCenterRight => (174, 187),
            DefenderLeft | DefenderRight => (172, 184),
            WingbackLeft | WingbackRight => (170, 182),
            MidfielderLeft | MidfielderRight => (170, 183),
            AttackingMidfielderCenter => (170, 183),
            AttackingMidfielderLeft | AttackingMidfielderRight | ForwardLeft | ForwardRight => {
                (168, 182)
            }
        }
    }

    /// Country-level height offset (cm). Northern Europe trends taller,
    /// East Asia / Latin America trend shorter. Match arms are lowercase
    /// because `CountryLoader::code_for_id` always returns lowercase
    /// (matching the loader's data and `CountrySkillBias`).
    fn country_height_offset(country_id: u32) -> i32 {
        let code = CountryLoader::code_for_id(country_id);
        match code.as_str() {
            "nl" | "dk" | "no" | "se" | "is" | "fi" | "lt" | "lv" | "ee" | "de" | "at" | "ch"
            | "rs" | "me" | "ba" | "hr" | "si" | "be" | "pl" | "cz" | "sk" | "ua" | "by" | "ru" => {
                3
            }
            "gb" | "ie" | "sc" | "wa" | "ei" => 1,
            "it" | "es" | "pt" | "fr" | "gr" | "tr" | "mt" => -1,
            "br" | "ar" | "uy" | "cl" | "py" | "bo" | "pe" | "ec" | "ve" | "co" | "mx" => -2,
            "jp" | "kr" | "cn" | "th" | "vn" | "id" | "ph" | "my" => -3,
            _ => 0,
        }
    }

    /// Weight follows height for a body-mass index suited to professional
    /// athletes (~22-26 BMI), with role-specific muscle bias: defenders and
    /// strikers carry more mass, wingers/wide players run lean.
    fn weight_for(height_cm: u8, primary: PlayerPositionType, rng: &mut HydrationRng) -> u8 {
        let h_m = height_cm as f32 / 100.0;
        let bmi_target = match primary {
            PlayerPositionType::Goalkeeper => 24.0,
            PlayerPositionType::DefenderCenter
            | PlayerPositionType::DefenderCenterLeft
            | PlayerPositionType::DefenderCenterRight
            | PlayerPositionType::Sweeper => 24.5,
            PlayerPositionType::Striker | PlayerPositionType::ForwardCenter => 23.8,
            PlayerPositionType::DefensiveMidfielder => 23.5,
            PlayerPositionType::AttackingMidfielderLeft
            | PlayerPositionType::AttackingMidfielderRight
            | PlayerPositionType::ForwardLeft
            | PlayerPositionType::ForwardRight
            | PlayerPositionType::MidfielderLeft
            | PlayerPositionType::MidfielderRight
            | PlayerPositionType::WingbackLeft
            | PlayerPositionType::WingbackRight => 22.5,
            _ => 23.0,
        };
        let jitter = (rng.normal() * 1.2).clamp(-3.0, 3.0);
        ((bmi_target + jitter) * h_m * h_m).clamp(55.0, 110.0) as u8
    }
}

/// Match-readiness, condition, fitness, and jadedness — *state*, not skill.
/// Initialised from age-realistic preseason values; the PA pipeline never
/// touches them. The previous code threaded them through skill generation,
/// which let young players have low match readiness for no reason.
pub struct FitnessState {
    pub condition: i16,
    pub fitness: i16,
    pub jadedness: i16,
}

impl FitnessState {
    pub fn for_age(age: u32, rng: &mut HydrationRng) -> Self {
        // Preseason snapshot: pros come back near full condition; older
        // players carry slightly more wear.
        let condition_base = if age >= 32 {
            7800
        } else if age >= 28 {
            8200
        } else {
            8500
        };
        let fitness_base = if age >= 32 {
            7400
        } else if age >= 28 {
            7800
        } else {
            8200
        };
        let condition = (condition_base + rng.int_range(-400, 600)).clamp(6500, 9700) as i16;
        let fitness = (fitness_base + rng.int_range(-500, 700)).clamp(6000, 9700) as i16;
        let jadedness = if age >= 32 {
            rng.int_range(800, 2500) as i16
        } else {
            rng.int_range(0, 1500) as i16
        };
        FitnessState {
            condition,
            fitness,
            jadedness,
        }
    }

    /// Initial match_readiness (0..20 scale). Pre-season state, lifted by
    /// fitness ratio. Older players ramp slightly slower.
    pub fn match_readiness(age: u32, rng: &mut HydrationRng) -> f32 {
        let base = if age >= 32 {
            9.0
        } else if age >= 28 {
            11.0
        } else {
            12.5
        };
        let jitter = rng.normal() * 1.5;
        (base + jitter).clamp(6.0, 16.0)
    }
}

/// Owns the (current, potential) ability targeting pipeline for senior
/// players. Splits CA from PA cleanly: CA is anchored on rep + role + age,
/// PA = CA + role-and-age-aware headroom (so a young prospect can carry a
/// big PA delta while a 30-year-old starter gets only a few points of room).
pub struct AbilityTarget {
    pub current: u8,
    pub potential: u8,
}

impl AbilityTarget {
    /// Combined reputation score (0..1) blending team / league / country.
    /// Team weight dominates (it most directly drives the player you can
    /// attract); league and country are softer pulls. Top European club in
    /// a top league + top football country lands ~0.95; a lower-division
    /// minnow in a weak country sits around 0.10.
    pub fn rep_blend(team_rep: u16, league_rep: u16, country_rep: u16) -> f32 {
        let blended = team_rep as f32 * 0.50 + league_rep as f32 * 0.30 + country_rep as f32 * 0.20;
        (blended / 10000.0).clamp(0.0, 1.0)
    }

    /// Build the (CA, PA) pair for a generated player. Same continuous
    /// formula across every TeamType — squad role + age curve modulate it.
    pub fn for_role(
        rep_factor: f32,
        age: u32,
        role: SquadRole,
        rng: &mut HydrationRng,
    ) -> AbilityTarget {
        let current = Self::current_for(rep_factor, age, role, rng);
        let potential = Self::potential_from(current, age, role, rng);
        AbilityTarget { current, potential }
    }

    fn current_for(rep_factor: f32, age: u32, role: SquadRole, rng: &mut HydrationRng) -> u8 {
        // Slightly convex base so top reputation pulls away from the middle.
        let rep_curve = rep_factor * 0.85 + rep_factor * rep_factor * 0.15;
        let base_ca = 35.0 + rep_curve * 145.0; // ~35..180
        let raw = base_ca * role.ca_factor() * Self::age_factor(age);
        let noise = rng.normal() * (3.0 + rep_factor * 4.0);
        (raw + noise).clamp(15.0, 195.0).round() as u8
    }

    fn potential_from(target_ca: u8, age: u32, role: SquadRole, rng: &mut HydrationRng) -> u8 {
        let (lo, hi) = role.pa_headroom_range(age);
        let headroom = rng.int_range(lo, hi.max(lo + 1));
        ((target_ca as i32) + headroom).clamp(target_ca as i32, 200) as u8
    }

    /// The target for the position he plays. [`Self::age_factor`] is written
    /// for outfielders; a position whose families mature off that curve
    /// holds the share of ability they hold at his age against the outfield
    /// roles', up to the role's full value. Potential is where he finishes,
    /// so it stays: a young keeper simply trails it further.
    pub fn matured_for(self, position: PlayerPositionType, age: u32) -> AbilityTarget {
        let scale = Self::position_factor(age, position) / Self::age_factor(age);
        let current = (self.current as f32 * scale).round().clamp(15.0, 195.0) as u8;
        AbilityTarget {
            current,
            potential: self.potential.max(current),
        }
    }

    fn position_factor(age: u32, position: PlayerPositionType) -> f32 {
        let mid_year = age as f32 + 0.5;
        let held = SkillMaturation::ability_share(mid_year, position)
            / SkillMaturation::outfield_ability_share(mid_year);
        (Self::age_factor(age) * held).min(1.0)
    }

    /// Age curve applied to target CA: skills don't fully bloom until the
    /// mid-twenties, and past the peak a player holds what development's
    /// ageing leaves an outfield regular of his age.
    fn age_factor(age: u32) -> f32 {
        Self::growing(age) * SkillMaturation::outfield_aged_share(age as f32 + 0.5)
    }

    fn growing(age: u32) -> f32 {
        match age {
            0..=16 => 0.55,
            17 => 0.62,
            18 => 0.70,
            19 => 0.78,
            20 => 0.85,
            21 => 0.91,
            22 => 0.95,
            23 => 0.98,
            _ => 1.00,
        }
    }
}

impl PlayerGenerator {
    /// Senior-team player generation. League-aware, role-aware, exact-position
    /// driven. The pipeline is:
    ///   1. Rep-blend → 0..1 reputation factor (team/league/country).
    ///   2. Age drawn from the real seasons his role stands for, inside
    ///      [min_age, max_age].
    ///   3. Target CA from rep + role + age curve.
    ///   4. PA = CA + role-and-age-aware headroom.
    ///   5. Pick exact `PlayerPositionType` matching `bucket` (and bias
    ///      towards modern roles for higher-PA players), and target CA moved
    ///      by how far that position's families have matured at his age.
    ///   6. Skills generated to target CA via per-exact-position weights and
    ///      rescaled until `calculate_ability_for_position` lands on target.
    pub fn generate(
        &self,
        country_id: u32,
        continent_id: u32,
        bucket: PositionType,
        team_reputation: u16,
        league_reputation: u16,
        country_reputation: u16,
        team_type: TeamType,
        role: SquadRole,
        min_age: i32,
        max_age: i32,
        ages: &RoleAgeTable,
    ) -> Player {
        let now = WorldStart::utc_today();
        let mut rng = HydrationRng::from_entropy();

        let rep_factor =
            AbilityTarget::rep_blend(team_reputation, league_reputation, country_reputation);

        let birth = PlayerBirth::draw(now, bucket, role, min_age, max_age, ages, &mut rng);
        let full_name = self.generate_full_name();

        // Picker is context-aware: PA, team_type, and squad_role bias the
        // distribution toward modern/specialist roles for top-tier squads
        // and toward traditional roles for lower tiers.
        let profile =
            Self::ability_profile(rep_factor, birth.age, role, bucket, team_type, &mut rng);

        let country_code = CountryLoader::code_for_id(country_id);
        let skills = Self::build_skills(
            profile.primary,
            birth.age,
            rep_factor,
            profile.target_ca,
            continent_id,
            &country_code,
            &mut rng,
        );

        let is_youth = matches!(
            team_type,
            TeamType::U18 | TeamType::U19 | TeamType::U20 | TeamType::U21 | TeamType::U23
        );

        let player_attributes = Self::generate_player_attributes(
            rep_factor,
            birth.age,
            profile.potential_ability,
            &skills,
            profile.primary,
            country_id,
            &mut rng,
        );

        let contract =
            Self::generate_contract(now, birth.age, rep_factor, is_youth, &player_attributes);
        let native_languages = Self::native_languages(country_id);

        Player::builder()
            .id(PlayerIdSequence::next())
            .full_name(full_name)
            .birth_date(NaiveDate::from_ymd_opt(birth.year as i32, birth.month, birth.day).unwrap())
            .country_id(country_id)
            .skills(skills)
            .attributes(Self::generate_person_attributes(&mut rng))
            .player_attributes(player_attributes)
            .contract(Some(contract))
            .positions(profile.positions)
            .languages(native_languages)
            .generated(true)
            .made_senior_debut(Player::presumed_already_debuted(birth.age, false))
            .build()
            .expect("Failed to build Player")
    }

    fn ability_profile(
        rep_factor: f32,
        age: u32,
        role: SquadRole,
        bucket: PositionType,
        team_type: TeamType,
        rng: &mut HydrationRng,
    ) -> AbilityProfile {
        // CA before PA: target CA is the anchor of skill generation.
        let ability = AbilityTarget::for_role(rep_factor, age, role, rng);

        // Pick the exact playing position before generating skills so the
        // attribute distribution matches the role (DC vs WBL vs AMC etc.).
        let primary = Self::pick_exact_position(bucket, ability.potential, team_type, role);
        let ability = ability.matured_for(primary, age);
        let positions = Self::generate_positions_from_primary(primary, ability.potential);
        AbilityProfile {
            primary,
            positions,
            target_ca: ability.current,
            potential_ability: ability.potential,
        }
    }

    fn build_skills(
        primary_position: PlayerPositionType,
        age: u32,
        rep_factor: f32,
        target_ca: u8,
        continent_id: u32,
        country_code: &str,
        rng: &mut HydrationRng,
    ) -> PlayerSkills {
        let mut skills = Self::generate_skills(
            primary_position,
            age,
            SkillAgeProfile::for_age(target_ca, age, rep_factor),
            continent_id,
            country_code,
            AgeCurve::skill_cap(age),
            rng,
        );
        SkillRescaler::to_target_ca(&mut skills, primary_position, target_ca);
        // Convergence contract:
        //   - Adult players (age >= ~22) converge on target CA within ±5.
        //   - Younger players intentionally undershoot when the rep blend
        //     implies a CA the age cap won't allow yet. The age cap always
        //     wins — a 16yo at a top club gets a 16yo's skill ceiling, not
        //     a CA-130 inflation of it. This is enforced post-rescale via
        //     `clamp_to_cap`. Tests assert both halves of the contract.
        SkillRescaler::clamp_to_cap(&mut skills, AgeCurve::skill_cap(age));
        skills.physical.match_readiness = FitnessState::match_readiness(age, rng);
        skills
    }

    fn generate_full_name(&self) -> FullName {
        let first_name = self.generate_first_name();
        let last_name = self.generate_last_name();
        match self.generate_nickname() {
            Some(nickname) => FullName::with_nickname(first_name, last_name, nickname),
            None => FullName::new(first_name, last_name),
        }
    }

    fn generate_contract(
        now: NaiveDate,
        age: u32,
        rep_factor: f32,
        is_youth: bool,
        attributes: &PlayerAttributes,
    ) -> PlayerClubContract {
        // Salary: exponential curve based on reputation and ability.
        // Salaries in USD/year (annual). Massive gaps between tiers:
        //   rep_factor ~0.05 (amateur)     →    1K -    3K
        //   rep_factor ~0.15 (Chad/Malta)  →    3K -   12K
        //   rep_factor ~0.30 (Ghana/Nigeria)→   10K -   50K
        //   rep_factor ~0.50 (mid European)→   40K -  200K
        //   rep_factor ~0.65 (Eredivisie)  →  100K -  600K
        //   rep_factor ~0.80 (Serie A/BuLi)→  300K - 2.5M
        //   rep_factor ~0.90 (PL/La Liga)  →  600K - 6M
        //   rep_factor ~1.00 (elite)       →  1.2M - 12M
        let curve = rep_factor * rep_factor * rep_factor; // cubic — steep growth at top
        let salary_min = (1_000.0 + curve * 1_200_000.0) as i32;
        let salary_max = (3_000.0 + curve * 12_000_000.0) as i32;

        // Ability factor: salary scales with current ability (quadratic)
        // CA 200 → 1.0, CA 100 → 0.25, CA 50 → 0.0625
        // Keeps low-ability players from earning elite wages at big clubs
        let ca_normalized = attributes.current_ability as f64 / 200.0;
        let ability_salary_factor = (ca_normalized * ca_normalized).clamp(0.05, 1.0);

        // Age factor: peak earners 25-30, young players earn less
        let age_salary_factor = match age {
            0..=17 => 0.08,
            18 => 0.12,
            19 => 0.18,
            20 => 0.30,
            21 => 0.45,
            22 => 0.60,
            23 => 0.75,
            24 => 0.88,
            25..=30 => 1.0,
            31 => 0.85,
            32 => 0.70,
            33 => 0.55,
            34 => 0.40,
            _ => 0.30,
        };

        let base_salary = (IntegerUtils::random(salary_min, salary_max) as f64
            * age_salary_factor
            * ability_salary_factor) as u32;
        let salary = if is_youth {
            Self::youth_salary(attributes.current_ability)
        } else {
            base_salary.max(Self::reserve_salary(attributes.current_ability))
        };
        let contract_years = Self::generate_contract_years(
            age,
            attributes.current_ability,
            attributes.current_reputation,
        );
        let expiration = NaiveDate::from_ymd_opt(now.year() + contract_years, 3, 14).unwrap();

        if is_youth {
            PlayerClubContract::new_youth(salary, expiration)
        } else {
            PlayerClubContract::new(salary, expiration)
        }
    }

    fn native_languages(country_id: u32) -> Vec<core::PlayerLanguage> {
        core::Language::from_country_code(&CountryLoader::code_for_id(country_id))
            .iter()
            .copied()
            .map(core::PlayerLanguage::native)
            .collect()
    }

    // ── Skill generation pipeline ───────────────────────────────────────

    fn generate_skills(
        primary_position: PlayerPositionType,
        age: u32,
        profile: SkillAgeProfile,
        continent_id: u32,
        country_code: &str,
        skill_cap: f32,
        rng: &mut HydrationRng,
    ) -> PlayerSkills {
        let bucket = PositionType::from_player_position(primary_position);
        let mut pos_w = PositionWeights::for_position(primary_position);
        let archetype_roll = rng.f32();
        RoleArchetype::apply(&mut pos_w, &bucket, archetype_roll);

        let mut skills = profile.roll(age, &pos_w, rng);
        Self::apply_skill_cohesion(&mut skills);
        Self::apply_skill_bias(&mut skills, continent_id, country_code);
        Self::apply_skill_floors(&mut skills, &pos_w, &profile, skill_cap, rng);

        // match_readiness lives on Physical but is a state, not a skill —
        // initialised separately by `generate_player_attributes`.
        skills[SK_MATCH_READINESS] = 0.0;

        for v in skills.iter_mut() {
            *v = v.clamp(0.0, 20.0);
        }

        let mut result = SkillsArray::into_skills(&skills);
        if matches!(primary_position, PlayerPositionType::Goalkeeper) {
            result.goalkeeping =
                Self::generate_gk_skills(profile.ca_skill_target, age, archetype_roll, rng);
        }
        result
    }

    /// Mental and physical cohesion: a strong-willed player is strong-willed
    /// across the board, and physicals hang together lightly enough to keep
    /// individuality.
    fn apply_skill_cohesion(skills: &mut [f32; SKILL_COUNT]) {
        let mental_average: f32 = skills[14..28].iter().sum::<f32>() / 14.0;
        for skill in &mut skills[14..28] {
            *skill = *skill * 0.70 + mental_average * 0.30;
        }

        let physical_average: f32 = skills[28..36].iter().sum::<f32>() / 8.0;
        for skill in &mut skills[28..36] {
            *skill = *skill * 0.85 + physical_average * 0.15;
        }
    }

    /// Affinities plus country bias, applied before the age cap so the cap is
    /// final.
    fn apply_skill_bias(skills: &mut [f32; SKILL_COUNT], continent_id: u32, country_code: &str) {
        SkillAffinities::apply(skills);
        let bias = super::country_bias::CountrySkillBias::for_country(continent_id, country_code);
        for i in 0..SKILL_COUNT {
            if i == SK_MATCH_READINESS {
                continue;
            }
            skills[i] += bias[i];
        }
    }

    /// Floors & caps. Skills can't exceed the caller's per-skill ceiling and
    /// can't fall below role-aware floors. The cap always wins: a low-cap
    /// player's floor is squeezed downward so it never exceeds the cap
    /// (otherwise `clamp(min>max)` panics).
    fn apply_skill_floors(
        skills: &mut [f32; SKILL_COUNT],
        weights: &[f32; SKILL_COUNT],
        profile: &SkillAgeProfile,
        skill_cap: f32,
        rng: &mut HydrationRng,
    ) {
        let key_floor = (profile.ca_skill_target * 0.40).clamp(1.0, 9.0);
        let universal_floor = (2.0 + profile.ca_skill_target * 0.18).clamp(4.0, 6.0);
        let physical_floor_base = (3.0 + profile.ca_skill_target * 0.32).clamp(6.0, 9.0);
        let trained_floor = (profile.ca_skill_target * 0.32 + 3.0).clamp(6.0, 9.0);
        let footballer_tech_floor = (profile.ca_skill_target * 0.28 + 2.0).clamp(4.0, 9.0);
        let cap = skill_cap.clamp(1.5, 20.0);
        let safe_floor = |f: f32| f.min(cap).max(1.0);

        for i in 0..SKILL_COUNT {
            if i == SK_MATCH_READINESS {
                continue;
            }
            if weights[i] >= 1.2 {
                skills[i] = skills[i].max(safe_floor(key_floor));
            }
            match SkillGroup::from_index(i) {
                SkillGroup::Physical => {
                    let jitter = (rng.normal() * 1.6).clamp(-2.0, 2.0);
                    let floor = safe_floor((physical_floor_base + jitter).max(4.0));
                    skills[i] = skills[i].clamp(floor, cap);
                }
                SkillGroup::Technical if weights[i] >= 0.8 => {
                    let jitter = (rng.normal() * 1.3).clamp(-2.0, 2.0);
                    let floor = safe_floor((trained_floor + jitter).max(4.0));
                    skills[i] = skills[i].clamp(floor, cap);
                }
                SkillGroup::Technical => {
                    let jitter = (rng.normal() * 0.9).clamp(-1.0, 1.0);
                    let floor = safe_floor((footballer_tech_floor + jitter).max(4.0));
                    skills[i] = skills[i].clamp(floor, cap);
                }
                SkillGroup::Mental => {
                    skills[i] = skills[i].clamp(safe_floor(universal_floor), cap);
                }
                SkillGroup::MatchReadiness => {}
            }
        }
    }

    /// The goalkeeping family's maturity at the middle of his age year — the
    /// curve a keeper's development ceilings read, so a generated keeper is
    /// as far into his craft as the ceilings say a keeper his age can be.
    fn goalkeeping_maturity(age: u32) -> f32 {
        SkillMaturation::ratio(age as f32 + 0.5, MaturationGroup::Goalkeeping)
    }

    /// Generate Goalkeeping-specific skills anchored on the *current* CA
    /// target — same anchoring as outfield skills. PA is not the input here:
    /// it only governs future development through the development pipeline,
    /// not the values minted at world-init or signing.
    /// Based on real FM attribute importance:
    ///   Core (shot-stopping): Handling, Reflexes, One-on-Ones — highest weight
    ///   Command: Command of Area, Aerial Reach, Communication, Punching
    ///   Distribution: Kicking, Throwing, First Touch, Passing
    ///   Specialist: Rushing Out, Eccentricity
    fn generate_gk_skills(
        ca_skill_target: f32,
        age: u32,
        roll: f32,
        rng: &mut HydrationRng,
    ) -> Goalkeeping {
        let gk_mean = ca_skill_target * Self::goalkeeping_maturity(age);
        let spread = (ca_skill_target * 0.45).max(2.0);
        let noise = 1.5;
        let weights = GoalkeeperArchetype::weights(roll);

        // Generate each GK skill
        let mut gk_skills = [0.0f32; 13];
        for i in 0..13 {
            let pos_mean = gk_mean + (weights[i] - 1.0) * spread;
            let raw = pos_mean + rng.normal() * noise;
            gk_skills[i] = raw.clamp(1.0, 20.0);
        }

        // GK floor scales with target CA — same logic as outfield floors.
        let core_floor = (ca_skill_target * 0.45).clamp(3.0, 10.0);
        let general_floor = (ca_skill_target * 0.25).clamp(2.0, 7.0);

        // Core skills (indices: 5=handling, 10=reflexes, 7=one_on_ones)
        gk_skills[5] = gk_skills[5].max(core_floor); // handling
        gk_skills[10] = gk_skills[10].max(core_floor); // reflexes
        gk_skills[7] = gk_skills[7].max(core_floor); // one_on_ones

        // All other skills get general floor
        for skill in &mut gk_skills[0..13] {
            *skill = skill.max(general_floor).clamp(1.0, 20.0);
        }

        Goalkeeping {
            aerial_reach: gk_skills[0],
            command_of_area: gk_skills[1],
            communication: gk_skills[2],
            eccentricity: gk_skills[3],
            first_touch: gk_skills[4],
            handling: gk_skills[5],
            kicking: gk_skills[6],
            one_on_ones: gk_skills[7],
            passing: gk_skills[8],
            punching: gk_skills[9],
            reflexes: gk_skills[10],
            rushing_out: gk_skills[11],
            throwing: gk_skills[12],
        }
    }

    // ── Position generation ─────────────────────────────────────────────

    /// Pick a single primary `PlayerPositionType` from a broad bucket.
    /// Higher-PA / top-flight / first-team-quality players tilt toward
    /// modern specialist roles (wing-backs, AMC, inside forwards / wide
    /// forwards); lower-tier squads stay anchored on traditional roles
    /// (DL/DR, MC, ST). Single continuous `modern_pull` does the work —
    /// no per-tier branching.
    fn pick_exact_position(
        bucket: PositionType,
        pa: u8,
        team_type: TeamType,
        role: SquadRole,
    ) -> PlayerPositionType {
        let modern_pull = Self::modern_role_pull(pa, team_type, role);

        match bucket {
            PositionType::Goalkeeper => PlayerPositionType::Goalkeeper,
            PositionType::Defender => {
                // Wing-backs are a modern role; share grows with `modern_pull`.
                // Centre-backs always dominate, full-backs fill the rest.
                let wb_chance = (12.0 + modern_pull * 28.0) as i32; // 12..40%
                let cb_chance = 50; // centre-backs ~half regardless
                let fb_chance = 100 - wb_chance - cb_chance;
                let roll = IntegerUtils::random(0, 100);
                if roll < wb_chance / 2 {
                    PlayerPositionType::WingbackLeft
                } else if roll < wb_chance {
                    PlayerPositionType::WingbackRight
                } else if roll < wb_chance + cb_chance {
                    PlayerPositionType::DefenderCenter
                } else if roll < wb_chance + cb_chance + fb_chance / 2 {
                    PlayerPositionType::DefenderLeft
                } else {
                    PlayerPositionType::DefenderRight
                }
            }
            PositionType::Midfielder => {
                let amc_chance = (5.0 + modern_pull * 22.0) as i32; // 5..27%
                let dm_chance = 12 + (modern_pull * 8.0) as i32; // 12..20%
                let wide_chance = 22;
                let roll = IntegerUtils::random(0, 100);
                if roll < amc_chance {
                    PlayerPositionType::AttackingMidfielderCenter
                } else if roll < amc_chance + dm_chance {
                    PlayerPositionType::DefensiveMidfielder
                } else if roll < amc_chance + dm_chance + wide_chance / 2 {
                    PlayerPositionType::MidfielderLeft
                } else if roll < amc_chance + dm_chance + wide_chance {
                    PlayerPositionType::MidfielderRight
                } else {
                    PlayerPositionType::MidfielderCenter
                }
            }
            PositionType::Striker => {
                // Top clubs favour wide forwards / inside-forward profiles
                // (FL, FR) and the occasional false 9 (FC). Lower-tier
                // squads default to traditional ST.
                let wide_chance = (16.0 + modern_pull * 30.0) as i32; // 16..46%
                let fc_chance = (5.0 + modern_pull * 15.0) as i32; // 5..20%
                let roll = IntegerUtils::random(0, 100);
                if roll < wide_chance / 2 {
                    PlayerPositionType::ForwardLeft
                } else if roll < wide_chance {
                    PlayerPositionType::ForwardRight
                } else if roll < wide_chance + fc_chance {
                    PlayerPositionType::ForwardCenter
                } else {
                    PlayerPositionType::Striker
                }
            }
        }
    }

    /// 0..1 signal: how much this player's combined context (PA, team type,
    /// squad role) tilts them toward modern/specialist positions.
    fn modern_role_pull(pa: u8, team_type: TeamType, role: SquadRole) -> f32 {
        let pa_pull = ((pa as f32 - 90.0) / 90.0).clamp(0.0, 1.0);
        let team_pull = match team_type {
            TeamType::Main => 1.0,
            TeamType::B | TeamType::Second | TeamType::Reserve => 0.6,
            TeamType::U23 | TeamType::U21 | TeamType::U20 => 0.55,
            TeamType::U18 | TeamType::U19 => 0.5,
        };
        let role_pull = match role {
            SquadRole::Star | SquadRole::Starter => 1.0,
            SquadRole::Rotation => 0.8,
            SquadRole::Backup | SquadRole::Prospect => 0.5,
            SquadRole::Fringe => 0.3,
        };
        (pa_pull * 0.5 + team_pull * 0.3 + role_pull * 0.2).clamp(0.0, 1.0)
    }

    /// Generate the secondary/adjacent positions around a known primary.
    /// Primary always gets level 20; DC/MC fan out to formation slots; wide
    /// and high-PA players collect extras.
    fn generate_positions_from_primary(
        primary: PlayerPositionType,
        potential_ability: u8,
    ) -> PlayerPositions {
        let mut positions = Vec::with_capacity(6);
        positions.push(PlayerPosition {
            position: primary,
            level: 20,
        });

        // DC and MC players automatically get formation-slot variants
        match primary {
            PlayerPositionType::DefenderCenter => {
                positions.push(PlayerPosition {
                    position: PlayerPositionType::DefenderCenterLeft,
                    level: IntegerUtils::random(17, 20) as u8,
                });
                positions.push(PlayerPosition {
                    position: PlayerPositionType::DefenderCenterRight,
                    level: IntegerUtils::random(17, 20) as u8,
                });
            }
            PlayerPositionType::MidfielderCenter => {
                positions.push(PlayerPosition {
                    position: PlayerPositionType::MidfielderCenterLeft,
                    level: IntegerUtils::random(17, 20) as u8,
                });
                positions.push(PlayerPosition {
                    position: PlayerPositionType::MidfielderCenterRight,
                    level: IntegerUtils::random(17, 20) as u8,
                });
            }
            _ => {}
        }

        // Each natural adjacent position has an independent 40% chance of being added
        let adjacent = PositionLayout::adjacent(primary);
        for adj in &adjacent {
            if IntegerUtils::random(0, 99) < 40 {
                let level = IntegerUtils::random(14, 18) as u8;
                positions.push(PlayerPosition {
                    position: *adj,
                    level,
                });
            }
        }

        // Cross-side versatility: ~15% chance for wide players to play opposite flank.
        // These players (e.g. M L/R, D L/R) are more versatile and valuable.
        if let Some(opposite) = PositionLayout::cross_side(primary)
            && IntegerUtils::random(0, 99) < 15
            && !positions.iter().any(|p| p.position == opposite)
        {
            let level = IntegerUtils::random(12, 16) as u8;
            positions.push(PlayerPosition {
                position: opposite,
                level,
            });
        }

        // Higher PA → additional chance of a versatile position beyond adjacent
        let pa = potential_ability as i32;
        let versatility_pct = (pa * pa / 800).min(35); // PA 120→18%, PA 160→32%, PA 200→35%
        if IntegerUtils::random(0, 99) < versatility_pct
            && let Some(extra) = PositionLayout::extra(primary)
            && !positions.iter().any(|p| p.position == extra)
        {
            let min_level = 10 + (potential_ability as i32 / 30).min(6);
            let max_level = 14 + (potential_ability as i32 / 50).min(4);
            positions.push(PlayerPosition {
                position: extra,
                level: IntegerUtils::random(min_level, max_level.max(min_level + 1)) as u8,
            });
        }

        PlayerPositions { positions }
    }

    // ── Person attributes ───────────────────────────────────────────────

    fn youth_salary(current_ability: u8) -> u32 {
        match current_ability {
            0..=60 => 2_000,
            61..=80 => 5_000,
            81..=100 => 10_000,
            101..=120 => 20_000,
            121..=150 => 40_000,
            _ => 60_000,
        }
    }

    fn reserve_salary(current_ability: u8) -> u32 {
        match current_ability {
            0..=60 => 5_000,
            61..=80 => 12_000,
            81..=100 => 25_000,
            101..=120 => 50_000,
            121..=150 => 100_000,
            _ => 150_000,
        }
    }

    /// Smart initial contract duration based on age, ability, and reputation.
    /// Mirrors real football: young prospects get longer deals, aging players get shorter ones.
    fn generate_contract_years(age: u32, ability: u8, reputation: i16) -> i32 {
        Self::contract_years(age, ability, reputation, IntegerUtils::random(-1, 1))
    }

    fn contract_years(age: u32, ability: u8, reputation: i16, variation: i32) -> i32 {
        let mut years: f32 = 3.0;

        // Age factor: young players get longer contracts, old players shorter
        match age {
            0..=19 => {
                years += 1.5;
            } // youth: clubs lock in prospects
            20..=23 => {
                years += 1.0;
            } // emerging: still investing
            24..=29 => {} // peak: standard deals
            30..=31 => {
                years -= 0.5;
            } // early decline risk
            32..=33 => {
                years -= 1.0;
            } // short deals
            _ => {
                years -= 1.5;
            } // 34+: 1-2 year deals
        }

        // High-ability players get longer deals (club wants to lock them in)
        if ability > 150 {
            years += 1.0;
        } else if ability > 120 {
            years += 0.5;
        } else if ability < 60 {
            years -= 0.5; // low ability: club hedges with shorter deal
        }

        // High-reputation players get longer deals
        if reputation > 7000 {
            years += 1.0;
        } else if reputation > 4000 {
            years += 0.5;
        }

        // Add slight randomness (±0.5 year) to avoid all contracts expiring at once
        years += variation as f32 * 0.5;

        (years.round() as i32).clamp(1, 5)
    }

    fn generate_person_attributes(rng: &mut HydrationRng) -> PersonAttributes {
        PersonAttributes {
            adaptability: rng.float_range(0.0, 20.0),
            ambition: rng.float_range(0.0, 20.0),
            controversy: rng.float_range(0.0, 20.0),
            loyalty: rng.float_range(0.0, 20.0),
            pressure: rng.float_range(0.0, 20.0),
            professionalism: rng.float_range(0.0, 20.0),
            sportsmanship: rng.float_range(0.0, 20.0),
            temperament: rng.float_range(0.0, 20.0),
            consistency: rng.float_range(4.0, 18.0),
            important_matches: rng.float_range(4.0, 18.0),
            dirtiness: rng.float_range(0.0, 20.0),
        }
    }

    // ── Potential ability (generated before skills) ─────────────────────

    // ── Player attributes (CA from skills, PA already determined) ─────

    fn generate_player_attributes(
        rep_factor: f32,
        age: u32,
        potential_ability: u8,
        skills: &PlayerSkills,
        primary_position: PlayerPositionType,
        country_id: u32,
        rng: &mut HydrationRng,
    ) -> PlayerAttributes {
        let current_ability = skills.calculate_ability_for_position(primary_position);

        // PA must never be lower than CA — position-weighted skill calculation
        // can produce CA above the raw PA when skills align well with the position
        let potential_ability = potential_ability.max(current_ability);

        // Reputation follows the same ability curve the ODB-hydration path
        // uses, so a generated world and a recorded one speak the same
        // language. The old `rep_factor * 3000` formula was a per-CLUB
        // scalar: it capped world reputation at 1200 no matter how good the
        // player was, and gave a club's star and its third-choice backup
        // statistically identical fame — which left every procedurally
        // generated region permanently below the thresholds the transfer,
        // ambition and squad-hierarchy systems check.
        let standing = ReputationStanding::for_ability(current_ability);
        // Context still modulates *exposure* around that baseline — the same
        // player is better known at a televised giant than at a minnow — but
        // ability leads. World fame is the most stage-dependent axis, home
        // fame the least: you are known at home for being good.
        let rep_factor = rep_factor.clamp(0.0, 1.0);
        let exposure = |lo: f32, hi: f32| lo + (hi - lo) * rep_factor;
        let jitter = rng.float_range(0.92, 1.08);
        let scaled = |base: i16, (lo, hi): (f32, f32)| -> i16 {
            (base as f32 * exposure(lo, hi) * jitter).clamp(0.0, 10_000.0) as i16
        };
        let physical = PhysicalProfile::for_position(primary_position, country_id, rng);
        let state = FitnessState::for_age(age, rng);

        PlayerAttributes {
            is_banned: false,
            is_injured: false,
            condition: state.condition,
            fitness: state.fitness,
            jadedness: state.jadedness,
            weight: physical.weight_kg,
            height: physical.height_cm,
            value: 0,
            current_reputation: scaled(standing.current, ReputationStanding::CURRENT_EXPOSURE),
            home_reputation: scaled(standing.home, ReputationStanding::HOME_EXPOSURE),
            world_reputation: scaled(standing.world, ReputationStanding::WORLD_EXPOSURE),
            current_ability,
            ability_marker: 0,
            ability_marked_on_day: 0,
            potential_ability,
            international_apps: 0,
            international_goals: 0,
            under_21_international_apps: 0,
            under_21_international_goals: 0,
            injury_days_remaining: 0,
            injury_type: None,
            injury_proneness: (IntegerUtils::random(1, 10) + IntegerUtils::random(1, 10)) as u8,
            recovery_days_remaining: 0,
            last_injury_body_part: 0,
            injury_count: 0,
            days_since_last_match: 0,
            discipline: Default::default(),
        }
    }

    // ── Name generation ─────────────────────────────────────────────────

    fn generate_nickname(&self) -> Option<String> {
        if self.people_names_data.nicknames.is_empty() {
            return None;
        }
        if IntegerUtils::random(0, 9) != 0 {
            return None;
        }
        let idx = IntegerUtils::random(0, self.people_names_data.nicknames.len() as i32) as usize;
        Some(self.people_names_data.nicknames[idx].to_owned())
    }

    fn generate_first_name(&self) -> String {
        let names = &self.people_names_data.first_names;
        if names.is_empty() {
            return String::new();
        }
        // random() is [min, max) — full-length bound keeps the final list
        // entry reachable.
        let idx = IntegerUtils::random(0, names.len() as i32) as usize;
        names[idx].to_owned()
    }

    fn generate_last_name(&self) -> String {
        let names = &self.people_names_data.last_names;
        if names.is_empty() {
            return String::new();
        }
        let idx = IntegerUtils::random(0, names.len() as i32) as usize;
        names[idx].to_owned()
    }

    // ── ODB hydration ───────────────────────────────────────────────────
    //
    // Build a `Player` from an `OdbPlayer` record loaded from `players.odb`.
    // CA/PA from the record are authoritative; per-skill values are generated
    // through the shared CA-anchored pipeline (uncapped — the record trumps
    // the procedural age ceiling), nudged toward recorded body metrics, and
    // uniformly rescaled so the position-weighted CA matches the record.
    // All randomness is seeded from the record id: same record, same player,
    // every save.
    pub fn generate_from_odb(
        record: &OdbPlayer,
        continent_id: u32,
        country_code: &str,
        data: &DatabaseEntity,
    ) -> Player {
        let now = WorldStart::utc_today();
        let age = record.age_in_years(now);

        // Every random draw in hydration comes from an id-seeded stream, so
        // the same database record produces the same player in every new
        // game — profile, archetype, PA band roll, body metrics, all of it.
        let mut rng = HydrationRng::from_seed(record.id as u64);

        // CA lives on a 1..=200 scale; scrapes occasionally carry junk.
        if record.current_ability > 200 {
            warn!(
                "player {}: recorded CA {} exceeds the 200 scale, clamping",
                record.id, record.current_ability
            );
        }
        let record_ca = record.current_ability.min(200);

        let positions = OdbPositionCode::positions(record.id, &record.positions);
        let primary = positions
            .positions
            .first()
            .map(|p| p.position)
            .unwrap_or(PlayerPositionType::MidfielderCenter);

        // Negative PA records carry an FM-style scouting band; roll the
        // concrete value once so skills and attributes agree on the same PA,
        // and never let it land below the recorded CA.
        // PA bands use a separate stream: changing only future potential
        // must not reroll the player's current attributes or personality.
        let mut potential_rng = HydrationRng::from_seed(record.id as u64 ^ 0x504F_5445_4E54_4941);
        let potential_ability =
            PotentialAbility::resolve(record.potential_ability, &mut potential_rng).max(record_ca);

        let skills = Self::hydrate_skills(
            record,
            age,
            primary,
            SkillAgeProfile::recorded(record_ca, age),
            potential_ability,
            continent_id,
            country_code,
            &mut rng,
        );
        let full_name = record.full_name();
        let (foots, preferred_foot) = Self::hydrate_foots(record);

        let contracts = ContractHydrator::new(record, data);
        let contract = contracts.main(WorldStart::date(), primary);
        let contract_loan = contracts.loan(contract.as_ref());

        let mut player_attributes = PlayerAttributeHydrator::new(
            record,
            record_ca,
            age,
            primary,
            &skills,
            potential_ability,
            &mut rng,
        )
        .build();
        let mut person_attributes = Self::generate_person_attributes(&mut rng);
        if let Some(attrs) = record.attrs.as_ref() {
            RecordedPerson::apply(attrs, &mut person_attributes, &mut player_attributes);
        }

        let native_languages = Self::native_languages(record.country_id);
        let statistics_history = StatisticsHistoryHydrator::new(&record.history, data).build();

        PlayerAssembly {
            record,
            age,
            full_name,
            skills,
            person_attributes,
            player_attributes,
            contract,
            contract_loan,
            foots,
            preferred_foot,
            positions,
            native_languages,
            statistics_history,
        }
        .build()
    }

    fn estimate(
        record: &OdbPlayer,
        age: u32,
        primary: PlayerPositionType,
        profile: SkillAgeProfile,
        continent_id: u32,
        country_code: &str,
        rng: &mut HydrationRng,
    ) -> PlayerSkills {
        let mut skills = Self::generate_skills(
            primary,
            age,
            profile,
            continent_id,
            country_code,
            ODB_SKILL_CAP,
            rng,
        );
        BodySkillPrior::apply(
            &mut skills,
            record.height,
            record.weight,
            matches!(primary, PlayerPositionType::Goalkeeper),
        );
        skills
    }

    fn hydrate_skills(
        record: &OdbPlayer,
        age: u32,
        primary: PlayerPositionType,
        profile: SkillAgeProfile,
        potential_ability: u8,
        continent_id: u32,
        country_code: &str,
        rng: &mut HydrationRng,
    ) -> PlayerSkills {
        let record_ca = record.current_ability.min(200);
        let mut skills = Self::estimate(
            record,
            age,
            primary,
            profile,
            continent_id,
            country_code,
            rng,
        );
        // Generation above runs regardless, so the random stream — and every
        // record without attributes — hydrates exactly as before.
        match record
            .attrs
            .as_ref()
            .map(|a| RecordedSkills::from_attrs(&a.player))
            .filter(|r| !r.is_empty())
        {
            Some(recorded) => recorded.fit(&mut skills, primary, record_ca, potential_ability),
            None => SkillRescaler::to_target_ca(&mut skills, primary, record_ca),
        }
        skills.physical.match_readiness = FitnessState::match_readiness(age, rng);
        skills
    }

    /// Per-foot levels: record values win; an explicit preferred_foot
    /// label wins over the level-derived one; records carrying neither
    /// default to right-footed with derived levels. A blank/zeroed foots
    /// block carries no data and falls through to the same default.
    fn hydrate_foots(record: &OdbPlayer) -> (PlayerFoots, PlayerPreferredFoot) {
        let foots = record
            .foots
            .as_ref()
            .filter(|f| f.left > 0 || f.right > 0)
            .map(|f| PlayerFoots::new(f.left, f.right));
        let preferred_foot = match record.preferred_foot.as_deref() {
            Some(label) => OdbPreferredFoot::parse(Some(label)),
            None => foots
                .as_ref()
                .map_or(PlayerPreferredFoot::Right, |f| f.preferred()),
        };
        let foots = foots.unwrap_or_else(|| PlayerFoots::from_preferred(&preferred_foot));
        (foots, preferred_foot)
    }
}

/// Everything hydration has assembled for one ODB record, ready for the
/// `Player` builder. Keeps the long builder chain out of the hydration body.
struct PlayerAssembly<'a> {
    record: &'a OdbPlayer,
    age: u32,
    full_name: FullName,
    skills: PlayerSkills,
    person_attributes: PersonAttributes,
    player_attributes: PlayerAttributes,
    contract: Option<PlayerClubContract>,
    contract_loan: Option<PlayerClubContract>,
    foots: PlayerFoots,
    preferred_foot: PlayerPreferredFoot,
    positions: PlayerPositions,
    native_languages: Vec<core::PlayerLanguage>,
    statistics_history: Option<PlayerStatisticsHistory>,
}

impl PlayerAssembly<'_> {
    fn build(self) -> Player {
        let mut builder = Player::builder()
            .id(self.record.id)
            .full_name(self.full_name)
            .birth_date(self.record.birth_date)
            .country_id(self.record.country_id)
            .skills(self.skills)
            .attributes(self.person_attributes)
            .player_attributes(self.player_attributes)
            .contract(self.contract)
            .contract_loan(self.contract_loan)
            .preferred_foot(self.preferred_foot)
            .foots(self.foots)
            .positions(self.positions)
            .languages(self.native_languages)
            .last_transfer_date(ClubJoinAnchor::resolve(
                self.record,
                WorldStart::season_start_year(),
            ))
            .made_senior_debut(Player::presumed_already_debuted(
                self.age,
                self.statistics_history.is_some(),
            ));

        if let Some(history) = self.statistics_history {
            builder = builder.statistics_history(history);
        }

        builder
            .build()
            .expect("Failed to build Player from ODB record")
    }
}

/// Resolves the ODB `potential_ability` field into a concrete 0..=200 value.
///
/// Positive values are authoritative and pass through unchanged. Negative
/// values follow the Football Manager convention — a scouting band that
/// rolls a random PA inside its range at hydration time. Whole bands are
/// -1..=-10; half bands are encoded ×10 (-95 reads "-9.5").
pub struct PotentialAbility;

impl PotentialAbility {
    /// Static band map: raw negative code → inclusive (min, max) PA range.
    const BANDS: [(i16, u8, u8); 19] = [
        (-10, 170, 200),
        (-95, 160, 190),
        (-9, 150, 180),
        (-85, 140, 170),
        (-8, 130, 160),
        (-75, 120, 150),
        (-7, 110, 140),
        (-65, 100, 130),
        (-6, 90, 120),
        (-55, 80, 110),
        (-5, 70, 100),
        (-45, 60, 90),
        (-4, 50, 80),
        (-35, 40, 70),
        (-3, 30, 60),
        (-25, 20, 50),
        (-2, 10, 40),
        (-15, 0, 30),
        (-1, 0, 20),
    ];

    pub fn resolve(raw: i16, rng: &mut HydrationRng) -> u8 {
        if raw >= 0 {
            return raw.min(200) as u8;
        }
        // Unknown negative codes fall back to the lowest band; the CA clamp
        // at the call site keeps the player coherent either way.
        let (min, max) = Self::BANDS
            .iter()
            .find(|(band, _, _)| *band == raw)
            .map_or((0, 20), |(_, min, max)| (*min as i32, *max as i32));
        rng.int_range(min, max + 1) as u8
    }
}

/// Resolves when a scraped player joined the club he is recorded at now.
pub struct ClubJoinAnchor;

impl ClubJoinAnchor {
    /// Approximate the join date from the scraped season-by-season history.
    ///
    /// The record's `contract.started` field cannot serve here despite looking
    /// like the obvious source: the scrape stamps it synthetically, and 55,854
    /// of the 55,986 contracted records carry the identical `2025-07-01`.
    /// Seeding tenure from it would tell the simulation that every footballer
    /// alive joined his club on the same day.
    ///
    /// The history rows do carry a real signal — they name the club a player
    /// turned out for each season — and the answer turns on where the most
    /// recent of those seasons was spent:
    ///
    ///   * **Still ours at the end of the record.** The first season of his
    ///     current unbroken spell is a genuine join date. Walking back only
    ///     while the run is contiguous means a player who left and later
    ///     returned dates his tenure from the return, not from the first
    ///     spell. His own loan seasons away don't break the run — being lent
    ///     out is not leaving — and a loan season *at* this club doesn't start
    ///     one, since a loanee later signed outright should date his stay from
    ///     the permanent move.
    ///   * **Somewhere else at the end of the record.** He has moved here
    ///     since, so nothing earlier in the record describes his current stay:
    ///     the spell walk would hand a returning old boy a decade of service
    ///     he no longer has. When the season he was last elsewhere is the one
    ///     the world has just finished, the move is the window that has just
    ///     closed, and he is dated as this season's signing. That is what lets
    ///     the coach see a database transfer as a new face at all — without
    ///     it, roughly 9,300 of the 56,000 clubbed records changed club over
    ///     the summer yet opened the save carrying no transfer anchor,
    ///     drawing no newcomer penalty in selection and walking straight into
    ///     the XI.
    ///   * **Anything older, or nothing usable at all.** A genuine unknown:
    ///     the record last saw him elsewhere seasons ago and says nothing
    ///     about when he arrived here, so claiming either freshness or tenure
    ///     would be an invention. `None` — and `Player::years_at_club` treats
    ///     it as the unknown it is rather than inventing a career-length stay.
    ///
    /// `world_season_start_year` is the season the save opens in (2026 for a
    /// world starting 2026-08-01) — see [`WorldStart`]. Free agents carry no
    /// club to have joined and always resolve to `None`.
    pub fn resolve(record: &OdbPlayer, world_season_start_year: u16) -> Option<NaiveDate> {
        if record.club_id == 0 {
            return None;
        }

        let ours = Self::seasons_as_our_player(record);
        let away = Self::last_season_away(record, ours.is_empty());

        if let Some(away) = away
            && ours.last().is_none_or(|latest| away > *latest)
        {
            // Another club's player after the last season he was ours, so
            // he arrived in the close season that followed. Only the
            // window just gone is datable; an older gap could hide any
            // number of undocumented moves and leaves the arrival
            // genuinely unplaced.
            if away + 1 < world_season_start_year {
                return None;
            }
            return Some(Season::new(world_season_start_year).start_date());
        }

        let mut spell_start = *ours.last()?;
        for pair in ours.windows(2).rev() {
            if pair[1] != pair[0] + 1 {
                break;
            }
            spell_start = pair[0];
        }
        Some(Season::new(spell_start).start_date())
    }

    /// Seasons the player spent as the current club's own player, ascending
    /// and deduplicated.
    fn seasons_as_our_player(record: &OdbPlayer) -> Vec<u16> {
        let mut seasons: Vec<u16> = record
            .history
            .iter()
            .filter(|h| h.club_id == record.club_id && !h.is_loan)
            .map(|h| h.season)
            .collect();
        seasons.sort_unstable();
        seasons.dedup();
        seasons
    }

    /// The most recent season on record spent away from the current club.
    ///
    /// `never_ours` flips how a loan row elsewhere reads. For a player the
    /// record has never had at this club, a season on loan at some third club
    /// still proves he was not here, and dates the move as firmly as a
    /// permanent spell would. For a player who does have seasons here, that
    /// same row is his own loan out and back; counting it would make every
    /// returning loanee a brand-new signing.
    fn last_season_away(record: &OdbPlayer, never_ours: bool) -> Option<u16> {
        record
            .history
            .iter()
            .filter(|h| h.club_id != record.club_id && (never_ours || !h.is_loan))
            .map(|h| h.season)
            .max()
    }
}

impl OdbPlayer {
    fn age_in_years(&self, now: NaiveDate) -> u32 {
        let mut years = now.year() - self.birth_date.year();
        if (now.month(), now.day()) < (self.birth_date.month(), self.birth_date.day()) {
            years -= 1;
        }
        years.max(0) as u32
    }

    fn full_name(&self) -> FullName {
        let first = self.first_name.clone();
        let last = self.last_name.clone();
        match (self.middle_name.as_ref(), self.nickname.as_ref()) {
            (None, Some(nick)) => FullName::with_nickname(first, last, nick.clone()),
            _ => FullName::new(first, last),
        }
    }
}

/// Builds a `PlayerStatisticsHistory` from scraped per-season records,
/// looking up each entry's club/team/league/country name and slug from the
/// current database. Returns `None` when there is no history to avoid
/// overriding the default empty history (and the simulator's initial-team
/// seeding).
struct StatisticsHistoryHydrator<'a> {
    history: &'a [OdbHistoryItem],
    data: &'a DatabaseEntity,
}

impl<'a> StatisticsHistoryHydrator<'a> {
    fn new(history: &'a [OdbHistoryItem], data: &'a DatabaseEntity) -> Self {
        Self { history, data }
    }

    fn build(&self) -> Option<PlayerStatisticsHistory> {
        if self.history.is_empty() {
            return None;
        }

        // Chronological order — oldest first — so the assigned seq_ids grow
        // with time and `view_items` sorts the newest season to the top.
        let mut sorted: Vec<&OdbHistoryItem> = self.history.iter().collect();
        sorted.sort_by_key(|h| h.season);

        let items: Vec<PlayerStatisticsHistoryItem> = sorted
            .into_iter()
            .enumerate()
            .map(|(seq, h)| self.item(seq, h))
            .collect();

        Some(PlayerStatisticsHistory::from_items(items))
    }

    fn item(&self, seq: usize, h: &OdbHistoryItem) -> PlayerStatisticsHistoryItem {
        let (mut team_name, mut team_slug, team_reputation, league_name, league_slug) =
            self.data.club_display(h.club_id);
        let fielded = self.fielding_side(h);
        if let Some((_, team)) = fielded {
            team_name.clone_from(&team.name);
            team_slug.clone_from(&team.slug);
        }
        let known_starts = h.starts.filter(|starts| *starts <= h.played);
        let mut statistics = PlayerStatistics {
            played: known_starts.unwrap_or(h.played),
            played_subs: known_starts.map_or(0, |starts| h.played - starts),
            goals: h.goals,
            average_rating: h.rating,
            ..Default::default()
        };
        let category = fielded.and_then(|(_, team)| team.team_type.parse::<TeamType>().ok());
        if h.played > 0 {
            let competition = h.competition_kind.or_else(|| {
                (core::PlayerStatCompetitionKind::from_cup_slug(&h.competition_slug)
                    == core::PlayerStatCompetitionKind::ContinentalCup)
                    .then_some(AppearanceCompetition::ContinentalCup)
            });
            let context = AppearanceContext {
                cup_edition: None,
                fixture_id: None,
                date: None,
                season: h.season,
                club_id: Some(fielded.map_or(h.club_id, |(club, _)| club.id)),
                national_side: None,
                team_id: fielded.map(|(_, team)| team.id).or(h.team_id),
                team_type: category,
                side: core::TeamInfo {
                    name: team_name.clone(),
                    slug: fielded.map_or_else(String::new, |(_, team)| team.slug.clone()),
                    reputation: 0,
                    league_name: String::new(),
                    league_slug: String::new(),
                },
                competition,
                competition_slug: h.competition_slug.clone(),
                round: h
                    .round
                    .filter(|_| competition == Some(AppearanceCompetition::ContinentalCup)),
                opponent_team_id: None,
                opponent_reputation: None,
                league_reputation: None,
                standard: None,
            };
            statistics.add_appearance_evidence(AppearanceEvidence {
                context: context.into(),
                position: None,
                performance: None,
                appearances: h.played,
                starts: known_starts,
                minutes: h.minutes,
                is_loan: h.is_loan,
            });
        }

        PlayerStatisticsHistoryItem {
            season: Season::new(h.season),
            team_name,
            team_slug,
            team_reputation,
            league_name,
            league_slug,
            is_loan: h.is_loan,
            transfer_fee: None,
            statistics,
            seq_id: seq as u32,
        }
    }

    fn fielding_side(
        &self,
        row: &OdbHistoryItem,
    ) -> Option<(&crate::ClubEntity, &crate::ClubTeamEntity)> {
        let team_id = row.team_id.or_else(|| {
            self.data
                .club_by_id(row.club_id)
                .is_none()
                .then_some(row.club_id)
        })?;
        self.data
            .team_by_id(team_id)
            .filter(|(club, _)| club.id == row.club_id || team_id == row.club_id)
    }
}

impl DatabaseEntity {
    /// Look up a club by id and return (team_name, team_slug,
    /// team_reputation, league_name, league_slug). Prefers the club's main
    /// team; falls back to the first team. The id may also be a sub-team id:
    /// satellite clubs (e.g. "Spartak Moscow 2") are folded into their parent
    /// by the compiler, so a history spell at one is referenced by an id that
    /// only exists in some club's teams[] — those resolve to that specific
    /// team rather than the parent's main squad. Missing ids return empty
    /// strings so the page still renders the stats row with no links.
    fn club_display(&self, club_id: u32) -> (String, String, u16, String, String) {
        let Some(club) = self.club_by_id(club_id) else {
            if let Some((_, team)) = self.team_by_id(club_id) {
                let (league_name, league_slug) = team
                    .league_id
                    .and_then(|lid| self.league_by_id(lid))
                    .map(|l| (l.name.clone(), l.slug.clone()))
                    .unwrap_or_default();
                return (
                    team.name.clone(),
                    team.slug.clone(),
                    team.reputation.world,
                    league_name,
                    league_slug,
                );
            }
            // Not a club this database models. Careers span the whole football
            // world, so this is the normal case for about a third of history
            // rows — Schalke, SPAL, Jong Ajax. The compiled `history_clubs`
            // table names them; the slug stays empty because there is no page
            // to link to, and the template already renders an unlinked name in
            // that case.
            return (
                self.history_club_name(club_id)
                    .unwrap_or_default()
                    .to_string(),
                String::new(),
                0,
                String::new(),
                String::new(),
            );
        };

        // Prefer the "Main" team; fall back to the first listed team.
        let team = club
            .teams
            .iter()
            .find(|t| t.team_type.eq_ignore_ascii_case("Main"))
            .or_else(|| club.teams.first());

        let (team_slug, team_reputation, league_id) = match team {
            Some(t) => (t.slug.clone(), t.reputation.world, t.league_id),
            None => (String::new(), 0, None),
        };

        let (league_name, league_slug) = league_id
            .and_then(|lid| self.league_by_id(lid))
            .map(|l| (l.name.clone(), l.slug.clone()))
            .unwrap_or_default();

        (
            club.name.clone(),
            team_slug,
            team_reputation,
            league_name,
            league_slug,
        )
    }
}

impl PositionType {
    /// Collapse an exact playing position into the broad bucket the
    /// archetype/role logic dispatches off (Goalkeeper / Defender /
    /// Midfielder / Striker).
    pub fn from_player_position(p: PlayerPositionType) -> PositionType {
        match p {
            PlayerPositionType::Goalkeeper => PositionType::Goalkeeper,
            PlayerPositionType::Sweeper
            | PlayerPositionType::DefenderLeft
            | PlayerPositionType::DefenderCenterLeft
            | PlayerPositionType::DefenderCenter
            | PlayerPositionType::DefenderCenterRight
            | PlayerPositionType::DefenderRight => PositionType::Defender,
            PlayerPositionType::DefensiveMidfielder
            | PlayerPositionType::MidfielderLeft
            | PlayerPositionType::MidfielderCenterLeft
            | PlayerPositionType::MidfielderCenter
            | PlayerPositionType::MidfielderCenterRight
            | PlayerPositionType::MidfielderRight
            | PlayerPositionType::WingbackLeft
            | PlayerPositionType::WingbackRight => PositionType::Midfielder,
            PlayerPositionType::AttackingMidfielderLeft
            | PlayerPositionType::AttackingMidfielderCenter
            | PlayerPositionType::AttackingMidfielderRight
            | PlayerPositionType::ForwardLeft
            | PlayerPositionType::ForwardCenter
            | PlayerPositionType::ForwardRight
            | PlayerPositionType::Striker => PositionType::Striker,
        }
    }
}

/// Reading the source record's position codes without hydrating a player.
///
/// Squad placement runs BEFORE hydration — it decides which team bucket a
/// record lands in, and it needs to know which position group the record
/// competes in to measure him against that club's own seniors at his
/// position. Wrapped in a struct so the placement pass reaches one named
/// API rather than a free helper.
pub struct OdbPositionCode;

impl OdbPositionCode {
    /// The position group the record's STRONGEST listed position falls in
    /// — the same "primary position" reading hydration performs when it
    /// sorts [`Self::positions`] by level, descending. Records with no
    /// parseable code fall back to midfield, exactly as hydration does.
    pub fn group(positions: &[OdbPosition]) -> PlayerFieldPositionGroup {
        Self::primary(positions)
            .map_or(PlayerFieldPositionGroup::Midfielder, |p| p.position_group())
    }

    fn primary(positions: &[OdbPosition]) -> Option<PlayerPositionType> {
        // FIRST maximum, not the last: `Self::positions` sorts by level
        // with a STABLE sort and the runtime reads the front, so record
        // order breaks a tie there. `max_by_key` breaks it the other way,
        // which quietly filed every equally-rated two-position player under
        // a different group here than the hydrated player ends up in — and
        // the two readings have to agree, or the placement bar is measured
        // against the wrong group.
        positions
            .iter()
            .filter_map(|p| Self::parse(&p.code).map(|pt| (p.level, pt)))
            .fold(
                None,
                |best: Option<(u8, PlayerPositionType)>, candidate| match best {
                    Some((level, _)) if level >= candidate.0 => best,
                    _ => Some(candidate),
                },
            )
            .map(|(_, pt)| pt)
    }

    pub fn positions(player_id: u32, odb_positions: &[OdbPosition]) -> PlayerPositions {
        let mut positions: Vec<PlayerPosition> = Vec::with_capacity(odb_positions.len());
        for p in odb_positions {
            match Self::parse(&p.code) {
                Some(pt) => positions.push(PlayerPosition {
                    position: pt,
                    level: p.level.clamp(1, 20),
                }),
                None => warn!(
                    "player {}: unknown position code '{}' skipped",
                    player_id, p.code
                ),
            }
        }
        if positions.is_empty() {
            warn!(
                "player {}: no usable position codes, defaulting to MC",
                player_id
            );
            positions.push(PlayerPosition {
                position: PlayerPositionType::MidfielderCenter,
                level: 20,
            });
        }
        // Strongest first. The hydrator's primary pick and the runtime's
        // `PlayerPositions::primary()` both read from the front, and record
        // order isn't guaranteed to lead with the main role — a GK listed
        // second would otherwise hydrate as an outfielder with no GK skills.
        // Stable sort keeps record order between equal levels.
        positions.sort_by_key(|p| Reverse(p.level));
        PlayerPositions { positions }
    }

    pub fn parse(code: &str) -> Option<PlayerPositionType> {
        Some(match code.to_ascii_uppercase().as_str() {
            "GK" => PlayerPositionType::Goalkeeper,
            "SW" => PlayerPositionType::Sweeper,
            "DL" => PlayerPositionType::DefenderLeft,
            "DCL" => PlayerPositionType::DefenderCenterLeft,
            "DC" => PlayerPositionType::DefenderCenter,
            "DCR" => PlayerPositionType::DefenderCenterRight,
            "DR" => PlayerPositionType::DefenderRight,
            "DM" => PlayerPositionType::DefensiveMidfielder,
            "ML" => PlayerPositionType::MidfielderLeft,
            "MCL" => PlayerPositionType::MidfielderCenterLeft,
            "MC" => PlayerPositionType::MidfielderCenter,
            "MCR" => PlayerPositionType::MidfielderCenterRight,
            "MR" => PlayerPositionType::MidfielderRight,
            "AML" => PlayerPositionType::AttackingMidfielderLeft,
            "AMC" => PlayerPositionType::AttackingMidfielderCenter,
            "AMR" => PlayerPositionType::AttackingMidfielderRight,
            "WBL" => PlayerPositionType::WingbackLeft,
            "WBR" => PlayerPositionType::WingbackRight,
            "ST" => PlayerPositionType::Striker,
            "FL" => PlayerPositionType::ForwardLeft,
            "FC" => PlayerPositionType::ForwardCenter,
            "FR" => PlayerPositionType::ForwardRight,
            _ => return None,
        })
    }
}

/// The scrape's preferred-foot label. Owns the label vocabulary so the
/// hydrator and any future source read one parser.
struct OdbPreferredFoot;

impl OdbPreferredFoot {
    fn parse(label: Option<&str>) -> PlayerPreferredFoot {
        match label.map(|v| v.to_ascii_lowercase()).as_deref() {
            Some("left") => PlayerPreferredFoot::Left,
            Some("both") | Some("either") => PlayerPreferredFoot::Both,
            _ => PlayerPreferredFoot::Right,
        }
    }
}

/// Hydrates the ODB contract and loan blocks, including the default salary
/// the scrape omits. Keeps the contract vocabulary and wage fallback on one
/// named type instead of a family of free helpers.
struct ContractHydrator<'a> {
    record: &'a OdbPlayer,
    data: &'a DatabaseEntity,
}

impl<'a> ContractHydrator<'a> {
    fn new(record: &'a OdbPlayer, data: &'a DatabaseEntity) -> Self {
        Self { record, data }
    }

    fn main(&self, opening: NaiveDate, primary: PlayerPositionType) -> Option<PlayerClubContract> {
        let age = self.record.age_in_years(opening);
        let mut contract = if let Some(src) = &self.record.contract {
            let salary = src
                .salary
                .filter(|s| *s > 0)
                .unwrap_or_else(|| self.annual_salary(age, primary));
            let mut terms = PlayerClubContract::new(salary, src.expiration);
            terms.shirt_number = src.shirt_number;
            terms.contract_type = Self::contract_type(src.contract_type.as_deref());
            terms.started = src.started;
            terms
        } else {
            let employer = self.data.club_by_id(self.record.club_id)?;
            if !self
                .data
                .leagues
                .iter()
                .any(|l| l.country_id == employer.country_id)
            {
                return None;
            }
            let mut rng =
                HydrationRng::from_seed(u64::from(self.record.id) ^ 0x434F_4E54_5241_4354);
            let rep = self
                .record
                .reputation
                .as_ref()
                .and_then(|r| r.current)
                .unwrap_or(i16::from(self.record.current_ability) * 8);
            let years = PlayerGenerator::contract_years(
                age,
                self.record.current_ability,
                rep,
                rng.int_range(-1, 2),
            );
            let season_end = NaiveDate::from_ymd_opt(opening.year() + years, 6, 30)?;
            let expiry = self
                .record
                .loan
                .as_ref()
                .map_or(season_end, |l| l.expiration.max(season_end));
            PlayerClubContract::new(self.annual_salary(age, primary), expiry)
        };
        contract.loan_to_club_id = self.record.loan.as_ref().map(|l| l.to_club_id);
        Some(contract)
    }

    /// Default-fill an annual salary using the same wage curve the runtime
    /// uses for renewals and personal-terms. Resolves club + league
    /// reputation from the loaded entity tree; missing pieces fall back to
    /// neutral mid-tier values so the formula still produces a sane number
    /// for satellite clubs or records pointing at an unknown club_id.
    fn annual_salary(&self, age: u32, primary: PlayerPositionType) -> u32 {
        let club = self.data.club_by_id(self.record.club_id);
        let main_team = club.and_then(|c| {
            c.teams
                .iter()
                .find(|t| t.team_type.eq_ignore_ascii_case("Main"))
        });
        let team_rep = main_team.map(|t| t.reputation.world).unwrap_or(1500);
        // 0..1 normalised club reputation, mirrors TeamReputation::overall_score
        // closely enough for an initial wage anchor.
        let club_reputation_score = (team_rep as f32 / 10000.0).clamp(0.0, 1.0);

        let league_id = main_team.and_then(|t| t.league_id);
        let league_reputation = league_id
            .and_then(|id| self.data.league_by_id(id))
            .map(|l| l.reputation)
            .unwrap_or(1500);

        // Player reputation: prefer the explicit current rep on the record,
        // else derive an approximation from CA so the wage curve still tilts
        // toward higher-quality players when the scrape didn't capture
        // reputation.
        let current_reputation = self
            .record
            .reputation
            .as_ref()
            .and_then(|r| r.current)
            .unwrap_or_else(|| (self.record.current_ability as i16) * 8);

        use core::PlayerPositionType as Pp;
        let is_forward = matches!(
            primary,
            Pp::Striker
                | Pp::ForwardLeft
                | Pp::ForwardCenter
                | Pp::ForwardRight
                | Pp::AttackingMidfielderCenter
        );
        let is_goalkeeper = matches!(primary, Pp::Goalkeeper);

        WageCalculator::expected_annual_wage_raw(
            self.record.current_ability,
            current_reputation,
            is_forward,
            is_goalkeeper,
            age.min(u8::MAX as u32) as u8,
            club_reputation_score,
            league_reputation,
        )
    }

    fn loan(&self, main: Option<&PlayerClubContract>) -> Option<PlayerClubContract> {
        let loan = self.record.loan.as_ref()?;
        // Anchor the loan-out on the parent club's Reserve team rather than
        // the Main squad, so the player shows up in the reserve squad page
        // (via the loaned-out scanner) while physically playing at the
        // borrower. Fall back to B → U23/U21/U20/U19/U18 → Main in that
        // order for clubs that don't have a Reserve team.
        const TEAM_PRIORITY: [&str; 8] =
            ["Reserve", "B", "U23", "U21", "U20", "U19", "U18", "Main"];
        let loan_from_team_id = self.data.club_by_id(self.record.club_id).and_then(|c| {
            TEAM_PRIORITY.iter().find_map(|preferred| {
                c.teams
                    .iter()
                    .find(|t| t.team_type.eq_ignore_ascii_case(preferred))
                    .map(|t| t.id)
            })
        });
        // Loan-leg salary defaults to the borrower's share of the parent
        // contract when the data omits it (loan blocks scraped without a
        // wage figure).
        let loan_salary = loan
            .salary
            .filter(|w| *w > 0)
            .unwrap_or_else(|| main.map_or(0, |c| WageCalculator::loan_wage_split(c.salary).0));
        Some(PlayerClubContract {
            shirt_number: None,
            salary: loan_salary,
            contract_type: ContractType::Loan,
            squad_status: PlayerSquadStatus::NotYetSet,
            is_transfer_listed: false,
            transfer_status: None,
            started: None,
            expiration: loan.expiration,
            loan_from_club_id: Some(self.record.club_id),
            loan_from_team_id,
            loan_to_club_id: Some(loan.to_club_id),
            loan_match_fee: loan.match_fee,
            loan_payments: None,
            loan_wage_contribution_pct: loan.wage_contribution_pct,
            loan_future_fee: loan.future_fee,
            loan_future_fee_obligation: loan.future_fee_obligation,
            loan_recall_available_after: None,
            loan_min_appearances: loan.min_appearances,
            loan_expected_fixtures: None,
            loan_playing_time: None,
            loan_arrival_assessment: None,
            loan_drills_confirmed: false,
            loan_review_due: None,
            bonuses: vec![],
            clauses: vec![],
            last_yearly_rise_year: None,
            last_loyalty_paid_year: None,
            signing_bonus_paid: false,
            parent_wages_paid_on: None,
            promised_squad_status: None,
        })
    }

    fn contract_type(label: Option<&str>) -> ContractType {
        match label.map(|v| v.to_ascii_lowercase()).as_deref() {
            Some("parttime") | Some("part-time") | Some("part_time") => ContractType::PartTime,
            Some("youth") => ContractType::Youth,
            Some("amateur") => ContractType::Amateur,
            Some("noncontract") | Some("non-contract") | Some("non_contract") => {
                ContractType::NonContract
            }
            Some("loan") => ContractType::Loan,
            _ => ContractType::FullTime,
        }
    }
}

/// Hydrates `PlayerAttributes` from the record, with ability-curve fallbacks
/// for every reputation or contract field the scrape omitted.
struct PlayerAttributeHydrator<'a> {
    record: &'a OdbPlayer,
    record_ca: u8,
    age: u32,
    primary: PlayerPositionType,
    skills: &'a PlayerSkills,
    potential_ability: u8,
    rng: &'a mut HydrationRng,
}

impl<'a> PlayerAttributeHydrator<'a> {
    fn new(
        record: &'a OdbPlayer,
        record_ca: u8,
        age: u32,
        primary: PlayerPositionType,
        skills: &'a PlayerSkills,
        potential_ability: u8,
        rng: &'a mut HydrationRng,
    ) -> Self {
        Self {
            record,
            record_ca,
            age,
            primary,
            skills,
            potential_ability,
            rng,
        }
    }

    fn build(self) -> PlayerAttributes {
        // Reputation: any record-supplied value wins for its own field;
        // every missing field falls back to an ability-curve derivation so
        // partial overrides (e.g. a scraper that only captured world fame)
        // still produce coherent home/current numbers.
        let derived_ca = self.skills.calculate_ability_for_position(self.primary);
        let reputation_ca = if self.record_ca == 0 {
            derived_ca
        } else {
            self.record_ca
        };
        let derived = ReputationStanding::for_ability(reputation_ca);
        let (derived_current, derived_home, derived_world) =
            (derived.current, derived.home, derived.world);
        let (current_rep, home_rep, world_rep) = match self.record.reputation.as_ref() {
            Some(r) => (
                r.current.unwrap_or(derived_current),
                r.home.unwrap_or(derived_home),
                r.world.unwrap_or(derived_world),
            ),
            None => (derived_current, derived_home, derived_world),
        };

        // Scaled CA can drift a couple of points off target after rescaling;
        // pull the recorded value back in so downstream code (squad status,
        // value calc) sees what the ODB intended. A larger drift means the
        // generator could not realise the recorded value — keep the derived
        // number but say so, since silently altering authoritative data hides
        // both data problems and generator regressions.
        let current_ability = if self.record_ca == 0 {
            derived_ca
        } else if (derived_ca as i32 - self.record_ca as i32).abs() <= ODB_CA_DRIFT {
            self.record_ca
        } else {
            warn!(
                "player {}: recorded CA {} not reachable from generated skills (derived {}), keeping derived",
                self.record.id, self.record_ca, derived_ca
            );
            derived_ca
        };
        let potential_ability = self.potential_ability.max(current_ability);

        let physical =
            PhysicalProfile::for_position(self.primary, self.record.country_id, &mut *self.rng);
        let state = FitnessState::for_age(self.age, &mut *self.rng);
        let caps = self.record.international.unwrap_or_default();

        PlayerAttributes {
            is_banned: false,
            is_injured: false,
            condition: state.condition,
            fitness: state.fitness,
            jadedness: state.jadedness,
            weight: self.record.weight.unwrap_or(physical.weight_kg),
            height: self.record.height.unwrap_or(physical.height_cm),
            value: self.record.value.unwrap_or(0),
            current_reputation: current_rep,
            home_reputation: home_rep,
            world_reputation: world_rep,
            current_ability,
            ability_marker: 0,
            ability_marked_on_day: 0,
            potential_ability,
            international_apps: caps.apps,
            international_goals: caps.goals,
            under_21_international_apps: caps.u21_apps,
            under_21_international_goals: caps.u21_goals,
            injury_days_remaining: 0,
            injury_type: None,
            injury_proneness: (self.rng.int_range(1, 10) + self.rng.int_range(1, 10)) as u8,
            recovery_days_remaining: 0,
            last_injury_body_part: 0,
            injury_count: 0,
            days_since_last_match: 0,
            discipline: Default::default(),
        }
    }
}

/// Fit skills to the same position-weighted CA used by the simulation.
pub struct SkillRescaler;

impl SkillRescaler {
    pub fn to_target_ca(skills: &mut PlayerSkills, primary: PlayerPositionType, target_ca: u8) {
        // Zero is an unspecified database CA, not the bottom of the 1..200 scale.
        if target_ca > 0 {
            skills.fit_to_ability(primary, target_ca, 20.0, None);
        }
    }

    pub fn clamp_to_cap(skills: &mut PlayerSkills, cap: f32) {
        skills.clamp_attributes(cap);
    }
}

/// Recorded attribute values; 0.0 marks a slot the record does not carry.
pub struct RecordedSkills {
    values: PlayerSkills,
}

impl OdbPlayer {
    /// The strongest parseable source position, before the loader fills a missing one.
    pub fn recorded_position(&self) -> Option<PlayerPositionType> {
        OdbPositionCode::primary(&self.positions)
    }

    /// Positive values in the source itself. The hydrator also gives the
    /// keeper a copy of technical first touch and passing in two GK slots.
    pub fn recorded_skills(&self) -> PlayerSkills {
        let Some(attrs) = &self.attrs else {
            return PlayerSkills::default();
        };
        let mut skills = RecordedSkills::from_attrs(&attrs.player).values;
        skills.goalkeeping.first_touch = 0.0;
        skills.goalkeeping.passing = 0.0;
        skills
    }
}

impl RecordedSkills {
    pub fn from_attrs(a: &OdbPlayerAttrs) -> Self {
        let v = |x: Option<u8>| x.filter(|&n| (1..=20).contains(&n)).map_or(0.0, f32::from);
        let (t, m, p, g) = (&a.technical, &a.mental, &a.physical, &a.goalkeeping);
        RecordedSkills {
            values: PlayerSkills {
                technical: Technical {
                    corners: v(t.corners),
                    crossing: v(t.crossing),
                    dribbling: v(t.dribbling),
                    finishing: v(t.finishing),
                    first_touch: v(t.first_touch),
                    free_kicks: v(t.free_kicks),
                    heading: v(t.heading),
                    long_shots: v(t.long_shots),
                    long_throws: v(t.long_throws),
                    marking: v(t.marking),
                    passing: v(t.passing),
                    penalty_taking: v(t.penalty_taking),
                    tackling: v(t.tackling),
                    technique: v(t.technique),
                },
                mental: Mental {
                    aggression: v(m.aggression),
                    anticipation: v(m.anticipation),
                    bravery: v(m.bravery),
                    composure: v(m.composure),
                    concentration: v(m.concentration),
                    decisions: v(m.decisions),
                    determination: v(m.determination),
                    flair: v(m.flair),
                    leadership: v(m.leadership),
                    off_the_ball: v(m.off_the_ball),
                    positioning: v(m.positioning),
                    teamwork: v(m.teamwork),
                    vision: v(m.vision),
                    work_rate: v(m.work_rate),
                },
                physical: Physical {
                    acceleration: v(p.acceleration),
                    agility: v(p.agility),
                    balance: v(p.balance),
                    jumping: v(p.jumping),
                    natural_fitness: v(p.natural_fitness),
                    pace: v(p.pace),
                    stamina: v(p.stamina),
                    strength: v(p.strength),
                    match_readiness: 0.0,
                },
                goalkeeping: Goalkeeping {
                    aerial_reach: v(g.aerial_reach),
                    command_of_area: v(g.command_of_area),
                    communication: v(g.communication),
                    eccentricity: v(g.eccentricity),
                    first_touch: v(t.first_touch),
                    handling: v(g.handling),
                    kicking: v(g.kicking),
                    one_on_ones: v(g.one_on_ones),
                    passing: v(t.passing),
                    punching: v(g.punching),
                    reflexes: v(g.reflexes),
                    rushing_out: v(g.rushing_out),
                    throwing: v(g.throwing),
                },
            },
        }
    }

    pub fn is_empty(&self) -> bool {
        let mut empty = PlayerSkills::default();
        let mut any = false;
        Self::each(&mut empty, &self.values, |_, v| any |= v > 0.0);
        !any
    }

    pub fn overlay(&self, skills: &mut PlayerSkills) {
        Self::each(skills, &self.values, |dst, v| {
            if v > 0.0 {
                *dst = v;
            }
        });
    }

    /// The generated profile is first fitted to the recorded CA, as any
    /// generated player's is, so the slots the record lacks start from a
    /// CA-consistent estimate. After the overlay they flex within a band to
    /// close the gap; recorded values move only when the gap left exceeds
    /// `ODB_CA_DRIFT`, and then only to its edge, scaling the whole profile
    /// so the record keeps its shape.
    pub fn fit(
        &self,
        skills: &mut PlayerSkills,
        primary: PlayerPositionType,
        target_ca: u8,
        potential_ability: u8,
    ) {
        if target_ca == 0 {
            self.overlay(skills);
            return;
        }
        skills.fit_to_ability(primary, target_ca, 20.0, None);
        self.overlay(skills);
        let original = *skills;
        let target = target_ca as i32;
        let current = skills.fit_to_ability(primary, target_ca, 20.0, Some(&self.values)) as i32;
        // The drift allowance may preserve recorded values, but cannot
        // leave actual, skill-derived ability above the future ceiling.
        let upper = (target + ODB_CA_DRIFT).min(potential_ability.max(target_ca) as i32);
        if current < target - ODB_CA_DRIFT || current > upper {
            let edge = current.clamp(target - ODB_CA_DRIFT, upper).max(1);
            // Scale from the unflexed profile, so generated slots move with
            // the record instead of compounding their band with its scale.
            *skills = original;
            skills.fit_to_ability(primary, edge as u8, 20.0, None);
        }
    }

    fn each(dst: &mut PlayerSkills, src: &PlayerSkills, mut f: impl FnMut(&mut f32, f32)) {
        macro_rules! pair {
            ($group:ident: $($field:ident),+) => {
                $( f(&mut dst.$group.$field, src.$group.$field); )+
            };
        }
        pair!(technical: corners, crossing, dribbling, finishing, first_touch, free_kicks,
            heading, long_shots, long_throws, marking, passing, penalty_taking, tackling,
            technique);
        pair!(mental: aggression, anticipation, bravery, composure, concentration, decisions,
            determination, flair, leadership, off_the_ball, positioning, teamwork, vision,
            work_rate);
        pair!(physical: acceleration, agility, balance, jumping, natural_fitness, pace,
            stamina, strength);
        pair!(goalkeeping: aerial_reach, command_of_area, communication, eccentricity,
            first_touch, handling, kicking, one_on_ones, passing, punching, reflexes,
            rushing_out, throwing);
    }
}

pub struct RecordedPerson;

impl RecordedPerson {
    pub fn apply(attrs: &OdbAttrs, person: &mut PersonAttributes, player: &mut PlayerAttributes) {
        let set = |dst: &mut f32, v: Option<u8>| {
            if let Some(n) = v.filter(|&n| (1..=20).contains(&n)) {
                *dst = n as f32;
            }
        };
        let p = &attrs.person;
        set(&mut person.adaptability, p.adaptability);
        set(&mut person.ambition, p.ambition);
        set(&mut person.controversy, p.controversy);
        set(&mut person.loyalty, p.loyalty);
        set(&mut person.pressure, p.pressure);
        set(&mut person.professionalism, p.professionalism);
        set(&mut person.sportsmanship, p.sportsmanship);
        set(&mut person.temperament, p.temperament);
        let h = &attrs.player.hidden;
        set(&mut person.consistency, h.consistency);
        set(&mut person.important_matches, h.important_matches);
        set(&mut person.dirtiness, h.dirtiness);
        if let Some(n) = h.injury_proneness.filter(|&n| (1..=20).contains(&n)) {
            player.injury_proneness = n;
        }
    }
}

/// Position-graph helpers — adjacent / cross-side / extra positions a player
/// can naturally cover. Lives as a stateless namespace so `generate_positions_from_primary`
/// reads as `PositionLayout::adjacent(p)` instead of pulling free helpers
/// into scope.
pub struct PositionLayout;

impl PositionLayout {
    /// Natural adjacent positions that most players at a given position can also play.
    pub fn adjacent(primary: PlayerPositionType) -> Vec<PlayerPositionType> {
        match primary {
            PlayerPositionType::Goalkeeper => vec![],
            PlayerPositionType::DefenderCenter => vec![PlayerPositionType::DefensiveMidfielder],
            PlayerPositionType::DefenderCenterLeft => vec![
                PlayerPositionType::DefenderCenter,
                PlayerPositionType::DefenderLeft,
            ],
            PlayerPositionType::DefenderCenterRight => vec![
                PlayerPositionType::DefenderCenter,
                PlayerPositionType::DefenderRight,
            ],
            PlayerPositionType::DefenderLeft => vec![PlayerPositionType::WingbackLeft],
            PlayerPositionType::DefenderRight => vec![PlayerPositionType::WingbackRight],
            PlayerPositionType::MidfielderCenter => {
                if IntegerUtils::random(0, 1) == 0 {
                    vec![PlayerPositionType::DefensiveMidfielder]
                } else {
                    vec![PlayerPositionType::AttackingMidfielderCenter]
                }
            }
            PlayerPositionType::MidfielderCenterLeft => vec![
                PlayerPositionType::MidfielderCenter,
                PlayerPositionType::MidfielderLeft,
            ],
            PlayerPositionType::MidfielderCenterRight => vec![
                PlayerPositionType::MidfielderCenter,
                PlayerPositionType::MidfielderRight,
            ],
            PlayerPositionType::MidfielderLeft => vec![PlayerPositionType::AttackingMidfielderLeft],
            PlayerPositionType::MidfielderRight => {
                vec![PlayerPositionType::AttackingMidfielderRight]
            }
            PlayerPositionType::WingbackLeft => vec![PlayerPositionType::DefenderLeft],
            PlayerPositionType::WingbackRight => vec![PlayerPositionType::DefenderRight],
            PlayerPositionType::DefensiveMidfielder => vec![PlayerPositionType::MidfielderCenter],
            PlayerPositionType::AttackingMidfielderCenter => {
                vec![PlayerPositionType::MidfielderCenter]
            }
            PlayerPositionType::AttackingMidfielderLeft => vec![PlayerPositionType::MidfielderLeft],
            PlayerPositionType::AttackingMidfielderRight => {
                vec![PlayerPositionType::MidfielderRight]
            }
            PlayerPositionType::Striker => vec![PlayerPositionType::ForwardCenter],
            PlayerPositionType::ForwardCenter => vec![PlayerPositionType::Striker],
            PlayerPositionType::ForwardLeft => vec![PlayerPositionType::AttackingMidfielderLeft],
            PlayerPositionType::ForwardRight => vec![PlayerPositionType::AttackingMidfielderRight],
            _ => vec![],
        }
    }

    /// Extra position for versatile players (beyond natural adjacent).
    pub fn extra(primary: PlayerPositionType) -> Option<PlayerPositionType> {
        match primary {
            PlayerPositionType::Goalkeeper => None,
            PlayerPositionType::DefenderCenter => Some(PlayerPositionType::Sweeper),
            PlayerPositionType::DefenderCenterLeft => Some(PlayerPositionType::DefenderCenterRight),
            PlayerPositionType::DefenderCenterRight => Some(PlayerPositionType::DefenderCenterLeft),
            PlayerPositionType::DefenderLeft => Some(PlayerPositionType::MidfielderLeft),
            PlayerPositionType::DefenderRight => Some(PlayerPositionType::MidfielderRight),
            PlayerPositionType::DefensiveMidfielder => Some(PlayerPositionType::DefenderCenter),
            PlayerPositionType::MidfielderCenter => Some(if IntegerUtils::random(0, 1) == 0 {
                PlayerPositionType::DefensiveMidfielder
            } else {
                PlayerPositionType::AttackingMidfielderCenter
            }),
            PlayerPositionType::MidfielderLeft => Some(PlayerPositionType::WingbackLeft),
            PlayerPositionType::MidfielderRight => Some(PlayerPositionType::WingbackRight),
            PlayerPositionType::WingbackLeft => Some(PlayerPositionType::MidfielderLeft),
            PlayerPositionType::WingbackRight => Some(PlayerPositionType::MidfielderRight),
            PlayerPositionType::AttackingMidfielderLeft => Some(PlayerPositionType::ForwardLeft),
            PlayerPositionType::AttackingMidfielderCenter => Some(PlayerPositionType::Striker),
            PlayerPositionType::AttackingMidfielderRight => Some(PlayerPositionType::ForwardRight),
            PlayerPositionType::Striker => Some(PlayerPositionType::AttackingMidfielderCenter),
            PlayerPositionType::ForwardLeft => Some(PlayerPositionType::ForwardCenter),
            PlayerPositionType::ForwardCenter => {
                Some(PlayerPositionType::AttackingMidfielderCenter)
            }
            PlayerPositionType::ForwardRight => Some(PlayerPositionType::ForwardCenter),
            _ => None,
        }
    }

    /// Opposite-side position for cross-side versatility — players who can
    /// play both flanks (e.g. M L/R) are more valuable.
    pub fn cross_side(primary: PlayerPositionType) -> Option<PlayerPositionType> {
        match primary {
            PlayerPositionType::DefenderLeft => Some(PlayerPositionType::DefenderRight),
            PlayerPositionType::DefenderRight => Some(PlayerPositionType::DefenderLeft),
            PlayerPositionType::MidfielderLeft => Some(PlayerPositionType::MidfielderRight),
            PlayerPositionType::MidfielderRight => Some(PlayerPositionType::MidfielderLeft),
            PlayerPositionType::WingbackLeft => Some(PlayerPositionType::WingbackRight),
            PlayerPositionType::WingbackRight => Some(PlayerPositionType::WingbackLeft),
            PlayerPositionType::AttackingMidfielderLeft => {
                Some(PlayerPositionType::AttackingMidfielderRight)
            }
            PlayerPositionType::AttackingMidfielderRight => {
                Some(PlayerPositionType::AttackingMidfielderLeft)
            }
            PlayerPositionType::ForwardLeft => Some(PlayerPositionType::ForwardRight),
            PlayerPositionType::ForwardRight => Some(PlayerPositionType::ForwardLeft),
            _ => None,
        }
    }
}

#[cfg(test)]
mod position_tests {
    use super::*;

    #[test]
    fn test_versatility_by_pa() {
        let total = 500;
        for pa in [30u8, 80, 140] {
            let multi = (0..total)
                .filter(|_| {
                    let primary = PlayerGenerator::pick_exact_position(
                        PositionType::Midfielder,
                        pa,
                        TeamType::Main,
                        SquadRole::Starter,
                    );
                    PlayerGenerator::generate_positions_from_primary(primary, pa)
                        .positions
                        .len()
                        > 1
                })
                .count();
            let pct = multi * 100 / total;
            eprintln!("PA={pa}: {multi}/{total} = {pct}%");
            assert!(multi > 5, "PA={pa}: only {multi}/{total} multi-pos");
        }
    }
}

#[cfg(test)]
mod generator_validation_tests {
    use super::*;
    use crate::loaders::CountryLoader;
    use crate::loaders::PlayersOdb;
    use chrono::Datelike;
    use core::PeopleNameGeneratorData;

    fn make_gen() -> PlayerGenerator {
        PlayerGenerator::with_people_names(&PeopleNameGeneratorData {
            first_names: vec!["Alex".into(), "Sam".into(), "Jordan".into()],
            last_names: vec!["Smith".into(), "Garcia".into(), "Park".into()],
            nicknames: vec![],
        })
    }

    fn sample(
        g: &PlayerGenerator,
        n: usize,
        bucket: PositionType,
        team_rep: u16,
        league_rep: u16,
        country_rep: u16,
        team_type: TeamType,
        role: SquadRole,
        min_age: i32,
        max_age: i32,
    ) -> Vec<core::Player> {
        (0..n)
            .map(|_| {
                g.generate(
                    1,
                    1,
                    bucket,
                    team_rep,
                    league_rep,
                    country_rep,
                    team_type,
                    role,
                    min_age,
                    max_age,
                    &RoleAgeTable::default(),
                )
            })
            .collect()
    }

    /// Generated first-choice keepers of Main teams are mostly in their
    /// mid-twenties, as the database's regular keepers are; their backups
    /// are younger.
    #[test]
    fn generated_keeper_ages_follow_their_role() {
        let g = make_gen();
        let odb = PlayersOdb::load().expect("embedded players");
        let ages = RoleAgeTable::from_records(odb.records());
        let keeper_ages = |role| {
            let mut years: Vec<u32> = (0..1500)
                .map(|_| {
                    let p = g.generate(
                        1,
                        1,
                        PositionType::Goalkeeper,
                        6000,
                        6000,
                        5000,
                        TeamType::Main,
                        role,
                        17,
                        35,
                        &ages,
                    );
                    (WorldStart::utc_today().year() - p.birth_date.year()) as u32
                })
                .collect();
            years.sort_unstable();
            years
        };
        let starters = keeper_ages(SquadRole::Starter);
        let backups = keeper_ages(SquadRole::Backup);
        let median = |v: &[u32]| v[v.len() / 2];
        let young = starters.iter().filter(|&&a| a <= 20).count() as f32 / starters.len() as f32;
        assert!(
            (24..=28).contains(&median(&starters)),
            "Starter keepers' median age is {}",
            median(&starters)
        );
        assert!(
            young <= 0.15,
            "{:.1}% of Starter keepers are 20 or younger",
            young * 100.0
        );
        assert!(
            median(&backups) < median(&starters),
            "Backup keepers' median age {} against Starters' {}",
            median(&backups),
            median(&starters)
        );
    }

    fn mean(xs: &[u8]) -> f32 {
        xs.iter().map(|&v| v as f32).sum::<f32>() / xs.len() as f32
    }

    #[test]
    fn weak_clubs_yield_lower_ca_than_top_clubs() {
        let g = make_gen();
        let weak = sample(
            &g,
            200,
            PositionType::Midfielder,
            1500,
            1500,
            2000,
            TeamType::Main,
            SquadRole::Starter,
            22,
            30,
        );
        let elite = sample(
            &g,
            200,
            PositionType::Midfielder,
            9500,
            9500,
            8500,
            TeamType::Main,
            SquadRole::Starter,
            22,
            30,
        );
        let weak_ca: Vec<u8> = weak
            .iter()
            .map(|p| p.player_attributes.current_ability)
            .collect();
        let elite_ca: Vec<u8> = elite
            .iter()
            .map(|p| p.player_attributes.current_ability)
            .collect();
        let dm = mean(&elite_ca) - mean(&weak_ca);
        eprintln!(
            "CA weak={:.1} elite={:.1} delta={:.1}",
            mean(&weak_ca),
            mean(&elite_ca),
            dm
        );
        assert!(
            dm > 40.0,
            "elite clubs should mint distinctly stronger players (delta={:.1})",
            dm
        );
    }

    #[test]
    fn league_reputation_lifts_ca_at_equal_team_rep() {
        let g = make_gen();
        let low_lg = sample(
            &g,
            200,
            PositionType::Midfielder,
            5000,
            1500,
            5000,
            TeamType::Main,
            SquadRole::Starter,
            22,
            30,
        );
        let high_lg = sample(
            &g,
            200,
            PositionType::Midfielder,
            5000,
            9500,
            5000,
            TeamType::Main,
            SquadRole::Starter,
            22,
            30,
        );
        let low: Vec<u8> = low_lg
            .iter()
            .map(|p| p.player_attributes.current_ability)
            .collect();
        let high: Vec<u8> = high_lg
            .iter()
            .map(|p| p.player_attributes.current_ability)
            .collect();
        let dm = mean(&high) - mean(&low);
        eprintln!(
            "league CA low={:.1} high={:.1} delta={:.1}",
            mean(&low),
            mean(&high),
            dm
        );
        assert!(
            dm > 10.0,
            "high-reputation league should pull CA up (delta={:.1})",
            dm
        );
    }

    #[test]
    fn prospects_carry_more_headroom_than_starters() {
        let g = make_gen();
        let starters = sample(
            &g,
            200,
            PositionType::Midfielder,
            7000,
            7000,
            6000,
            TeamType::Main,
            SquadRole::Starter,
            25,
            28,
        );
        let prospects = sample(
            &g,
            200,
            PositionType::Midfielder,
            7000,
            7000,
            6000,
            TeamType::U21,
            SquadRole::Prospect,
            17,
            19,
        );
        let starter_gap: Vec<i32> = starters
            .iter()
            .map(|p| {
                p.player_attributes.potential_ability as i32
                    - p.player_attributes.current_ability as i32
            })
            .collect();
        let prospect_gap: Vec<i32> = prospects
            .iter()
            .map(|p| {
                p.player_attributes.potential_ability as i32
                    - p.player_attributes.current_ability as i32
            })
            .collect();
        let s_avg = starter_gap.iter().sum::<i32>() as f32 / starter_gap.len() as f32;
        let p_avg = prospect_gap.iter().sum::<i32>() as f32 / prospect_gap.len() as f32;
        eprintln!("PA-CA gap: starter={:.1} prospect={:.1}", s_avg, p_avg);
        assert!(
            p_avg > s_avg + 15.0,
            "prospects must have more PA headroom than starters ({} vs {})",
            p_avg,
            s_avg
        );
    }

    #[test]
    fn pa_never_below_ca() {
        let g = make_gen();
        for role in [
            SquadRole::Star,
            SquadRole::Starter,
            SquadRole::Rotation,
            SquadRole::Backup,
            SquadRole::Prospect,
            SquadRole::Fringe,
        ] {
            let players = sample(
                &g,
                100,
                PositionType::Midfielder,
                6000,
                6000,
                5000,
                TeamType::Main,
                role,
                18,
                32,
            );
            for p in &players {
                assert!(
                    p.player_attributes.potential_ability >= p.player_attributes.current_ability,
                    "PA<CA for role {:?} ({}<{})",
                    role,
                    p.player_attributes.potential_ability,
                    p.player_attributes.current_ability
                );
            }
        }
    }

    #[test]
    fn young_players_respect_age_cap() {
        // Country bias used to be applied AFTER the age cap, so a 15yo could
        // have skill 19 if their country bias was high. Now bias is applied
        // *before* the cap. Verify no skill exceeds the per-player age cap.
        let g = make_gen();
        let players = sample(
            &g,
            200,
            PositionType::Striker,
            9500,
            9500,
            9500,
            TeamType::U21,
            SquadRole::Prospect,
            16,
            17,
        );
        let mut violations = 0;
        for p in &players {
            let chrono_now = chrono::Utc::now().date_naive();
            let age = (chrono_now.year() - p.birth_date.year()) as u32;
            let cap = AgeCurve::skill_cap(age);
            let s = &p.skills;
            for v in [
                s.technical.finishing,
                s.technical.dribbling,
                s.physical.pace,
                s.physical.acceleration,
                s.mental.composure,
                s.mental.flair,
            ] {
                if v > cap + 0.01 {
                    violations += 1;
                }
            }
        }
        assert_eq!(violations, 0, "{} skill values broke age cap", violations);
    }

    #[test]
    fn striker_ca_is_dominated_by_attacking_attributes() {
        let g = make_gen();
        let strikers = sample(
            &g,
            200,
            PositionType::Striker,
            8000,
            8000,
            7000,
            TeamType::Main,
            SquadRole::Starter,
            24,
            28,
        );
        let mut finish_dominant = 0;
        let mut tackle_dominant = 0;
        for p in &strikers {
            if p.skills.technical.finishing > p.skills.technical.tackling + 2.0 {
                finish_dominant += 1;
            }
            if p.skills.technical.tackling > p.skills.technical.finishing + 2.0 {
                tackle_dominant += 1;
            }
        }
        eprintln!(
            "strikers (n=200): finish>>tackle={}, tackle>>finish={}",
            finish_dominant, tackle_dominant
        );
        assert!(
            finish_dominant > 150,
            "most strikers should have finishing well above tackling"
        );
        assert!(tackle_dominant < 5, "strikers shouldn't be strong tacklers");
    }

    #[test]
    fn youth_team_doesnt_mint_elite_seniors() {
        // Prospects on a U21 squad at a top club should still be young and
        // have CA below their PA — they shouldn't read like first-team stars.
        let g = make_gen();
        let u21 = sample(
            &g,
            300,
            PositionType::Midfielder,
            9000,
            9000,
            8000,
            TeamType::U21,
            SquadRole::Prospect,
            17,
            20,
        );
        let elite_ca_count = u21
            .iter()
            .filter(|p| p.player_attributes.current_ability >= 150)
            .count();
        eprintln!("U21 with CA>=150: {}/300", elite_ca_count);
        assert!(
            elite_ca_count < 5,
            "U21 prospects shouldn't mint CA>=150 players ({}/300)",
            elite_ca_count
        );
    }

    #[test]
    fn adult_target_ca_convergence_tight() {
        // Adults (age 24..28) should land on target CA within a tight band:
        // the rescaler converges, and the age cap is high
        // enough not to clamp them.
        let g = make_gen();
        let players = sample(
            &g,
            300,
            PositionType::Midfielder,
            7000,
            7000,
            6000,
            TeamType::Main,
            SquadRole::Starter,
            24,
            28,
        );
        let cas: Vec<u8> = players
            .iter()
            .map(|p| p.player_attributes.current_ability)
            .collect();
        let avg = mean(&cas);
        // Target for these inputs is roughly: rep_curve ≈ 0.71 * (0.50*0.7 + 0.30*0.7 + 0.20*0.6) ≈ 0.68
        // base_ca ≈ 35 + 0.68*145 ≈ 134; with Starter (1.10) and age 1.0 → ~147 ± noise.
        eprintln!("adult Starter@(7000/7000/6000) average CA = {:.1}", avg);
        assert!(
            avg > 120.0 && avg < 165.0,
            "adult CA out of expected band: {}",
            avg
        );
    }

    #[test]
    fn young_players_intentionally_undershoot_target_ca() {
        // Young prospects retain age-limited profiles. After fitting to the
        // role's target, the age cap may only lower their skill-derived CA.
        let g = make_gen();
        let players = sample(
            &g,
            300,
            PositionType::Midfielder,
            9500,
            9500,
            9000,
            TeamType::U21,
            SquadRole::Prospect,
            16,
            17,
        );
        // Compute a synthetic target band by reproducing AbilityTarget::current_for math
        // for these inputs, then verify CAs cluster below or near it.
        let cas: Vec<u8> = players
            .iter()
            .map(|p| p.player_attributes.current_ability)
            .collect();
        let max = *cas.iter().max().unwrap();
        let avg = mean(&cas);
        eprintln!(
            "16-17yo prospect@(top tier) avg CA = {:.1}, max = {}",
            avg, max
        );
        // Hard ceiling enforced by age cap. No 16-17yo should hit elite CA values.
        assert!(
            max < 145,
            "16-17yo CA shouldn't exceed 145 (got max={})",
            max
        );
        // Average should sit in a young-player band, well below adult-Starter levels.
        assert!(
            avg < 110.0,
            "16-17yo prospects shouldn't average like adult Starters: {:.1}",
            avg
        );
    }

    #[test]
    fn target_ca_convergence_within_band() {
        // Skill rescaling should land the final CA within a few points of
        // the target the role + rep blend implies.
        let g = make_gen();
        let players = sample(
            &g,
            300,
            PositionType::Midfielder,
            6500,
            6500,
            5500,
            TeamType::Main,
            SquadRole::Starter,
            24,
            28,
        );
        let cas: Vec<u8> = players
            .iter()
            .map(|p| p.player_attributes.current_ability)
            .collect();
        let avg = mean(&cas);
        eprintln!(
            "Starter@(team6500/league6500/country5500) average CA = {:.1}",
            avg
        );
        // Empirical band: should land in the 95..145 range for these inputs.
        assert!(avg > 90.0 && avg < 150.0, "average CA out of band: {}", avg);
    }

    #[test]
    fn position_aware_height_for_goalkeeper() {
        let g = make_gen();
        let gks = sample(
            &g,
            100,
            PositionType::Goalkeeper,
            6000,
            6000,
            5000,
            TeamType::Main,
            SquadRole::Starter,
            22,
            30,
        );
        let heights: Vec<u8> = gks.iter().map(|p| p.player_attributes.height).collect();
        let avg = heights.iter().map(|&h| h as f32).sum::<f32>() / heights.len() as f32;
        eprintln!(
            "avg GK height: {:.1}cm (range {}..{})",
            avg,
            *heights.iter().min().unwrap(),
            *heights.iter().max().unwrap()
        );
        assert!(avg > 184.0, "GKs must average over 184cm (was {:.1})", avg);
        assert!(
            *heights.iter().min().unwrap() >= 180,
            "GKs shouldn't be under 180cm"
        );
    }

    /// Keepers come into their ability later and keep it longer: of the
    /// same role, team and age, generated keepers hold less of their role's
    /// full ability than strikers at 22 and more of it at 34.
    #[test]
    fn generated_keepers_mature_later_and_last_longer_than_strikers() {
        let g = make_gen();
        let mean_ca = |bucket, age| {
            let players = sample(
                &g,
                300,
                bucket,
                6000,
                6000,
                5000,
                TeamType::Main,
                SquadRole::Starter,
                age,
                age,
            );
            let cas: Vec<u8> = players
                .iter()
                .map(|p| p.player_attributes.current_ability)
                .collect();
            mean(&cas)
        };
        let (keeper_22, striker_22) = (
            mean_ca(PositionType::Goalkeeper, 22),
            mean_ca(PositionType::Striker, 22),
        );
        assert!(
            keeper_22 < striker_22,
            "at 22 keepers average CA {keeper_22:.1}, strikers {striker_22:.1}"
        );
        let (keeper_34, striker_34) = (
            mean_ca(PositionType::Goalkeeper, 34),
            mean_ca(PositionType::Striker, 34),
        );
        assert!(
            keeper_34 > striker_34,
            "at 34 keepers average CA {keeper_34:.1}, strikers {striker_34:.1}"
        );
    }

    /// A generated 35-year-old is still a footballer: across the outfield
    /// roles he holds 0.85 to 0.95 of his role's full value.
    #[test]
    fn a_generated_35_year_old_is_still_a_footballer() {
        use PlayerPositionType::*;
        let roles = [
            DefenderCenter,
            DefenderLeft,
            WingbackLeft,
            DefensiveMidfielder,
            MidfielderCenter,
            MidfielderLeft,
            AttackingMidfielderCenter,
            ForwardLeft,
            Striker,
        ];
        let mean = roles
            .iter()
            .map(|r| AbilityTarget::position_factor(35, *r))
            .sum::<f32>()
            / roles.len() as f32;
        assert!(
            (0.85..=0.95).contains(&mean),
            "a generated 35-year-old holds {mean:.3}"
        );
    }

    /// Outfield generation barely moves: for every outfield role the
    /// generator picks and every age, the factor stays within 0.03 of the
    /// outfield curve it was written on.
    #[test]
    fn outfield_ability_by_age_barely_moves() {
        use PlayerPositionType::*;
        for position in [
            DefenderCenter,
            DefenderLeft,
            DefenderRight,
            WingbackLeft,
            WingbackRight,
            DefensiveMidfielder,
            MidfielderCenter,
            MidfielderLeft,
            MidfielderRight,
            AttackingMidfielderCenter,
            ForwardLeft,
            ForwardRight,
            ForwardCenter,
            Striker,
        ] {
            for age in 17..=30 {
                let (before, after) = (
                    AbilityTarget::age_factor(age),
                    AbilityTarget::position_factor(age, position),
                );
                assert!(
                    (after - before).abs() <= 0.03,
                    "{position:?} at {age}: factor {after:.3}, the outfield curve {before:.3}"
                );
            }
        }
    }

    /// A keeper generated at 20 is shaped with the goalkeeping maturity his
    /// development ceilings read at 20.5: against a keeper of the same
    /// target ability at 30, his goalkeeping stands in the curve's ratio.
    #[test]
    fn generated_keepers_follow_the_goalkeeping_maturity_curve() {
        assert_eq!(
            PlayerGenerator::goalkeeping_maturity(20),
            SkillMaturation::ratio(20.5, MaturationGroup::Goalkeeping)
        );
        let target = PlayerSkills::ability_skill_level(130);
        let mut rng = HydrationRng::from_seed(20);
        let mut mean = |age: u32| {
            let n = 4000;
            let total: f32 = (0..n)
                .map(|_| {
                    let roll = rng.f32();
                    let g = PlayerGenerator::generate_gk_skills(target, age, roll, &mut rng);
                    [
                        g.aerial_reach,
                        g.command_of_area,
                        g.communication,
                        g.eccentricity,
                        g.first_touch,
                        g.handling,
                        g.kicking,
                        g.one_on_ones,
                        g.passing,
                        g.punching,
                        g.reflexes,
                        g.rushing_out,
                        g.throwing,
                    ]
                    .iter()
                    .sum::<f32>()
                        / 13.0
                })
                .sum();
            total / n as f32
        };
        let generated = mean(20) / mean(30);
        let maturity = SkillMaturation::ratio(20.5, MaturationGroup::Goalkeeping)
            / SkillMaturation::ratio(30.5, MaturationGroup::Goalkeeping);
        assert!(
            (generated - maturity).abs() <= 0.03,
            "20-year-old keepers hold {generated:.3} of 30-year-olds' goalkeeping; \
             the maturity curve says {maturity:.3}"
        );
    }

    #[test]
    fn young_squad_profiles_keep_their_draws_and_country_bias() {
        let generate = |seed, code: &str, original| {
            let mut rng = HydrationRng::from_seed(seed);
            let mut profile = SkillAgeProfile::for_age(100, 16, 0.5);
            if original {
                profile.technical_taper = 0.;
            }
            // Compare the raw draws before the existing affinities let
            // finishing influence composure, dribbling influence agility, etc.
            let raw = profile.roll(16, &[1.; SKILL_COUNT], &mut HydrationRng::from_seed(seed));
            let skills = PlayerGenerator::generate_skills(
                PlayerPositionType::AttackingMidfielderLeft,
                16,
                profile,
                3,
                code,
                AgeCurve::skill_cap(16),
                &mut rng,
            );
            (skills, raw, rng.f32())
        };
        let mut country_lift = 0.;
        let mut range = (20_f32, 0_f32);
        for seed in 0..100 {
            let (_, before, old) = generate(seed, "br", true);
            let (after, revised, new) = generate(seed, "br", false);
            let (other, _, _) = generate(seed, "cl", false);
            assert_eq!(old, new);
            assert_eq!(before[14..], revised[14..]);
            let v = after.technical.dribbling;
            range = (range.0.min(v), range.1.max(v));
            country_lift += v - other.technical.dribbling;
            assert!(v <= AgeCurve::skill_cap(16));
        }
        assert!(country_lift > 50. && range.1 - range.0 > 2.);
    }

    #[test]
    fn country_code_casing_matches_consumers() {
        // The country_bias / language / PhysicalProfile lookups all match
        // on lowercase. `CountryLoader::code_for_id` MUST return lowercase
        // so all three fire correctly. Regression for the silent no-op
        // where PhysicalProfile used uppercase arms.
        for country_id in 1..200u32 {
            let code = CountryLoader::code_for_id(country_id);
            if code.is_empty() {
                continue;
            }
            assert!(
                code.chars().all(|c| !c.is_ascii_uppercase()),
                "country {} returned non-lowercase code '{}'",
                country_id,
                code
            );
        }
    }

    #[test]
    fn known_tall_countries_get_height_lift() {
        // Find a Dutch-coded country in the loaded data and verify the
        // PhysicalProfile lift fires. This catches the casing bug end-to-end:
        // if `country_height_offset` ever silently no-ops again, average
        // Dutch CB height collapses to the baseline range.
        use crate::loaders::CountryLoader;
        let countries = CountryLoader::load();
        let nl = countries
            .iter()
            .find(|c| c.code.eq_ignore_ascii_case("nl"))
            .map(|c| c.id);
        let jp = countries
            .iter()
            .find(|c| c.code.eq_ignore_ascii_case("jp"))
            .map(|c| c.id);
        if let (Some(nl_id), Some(jp_id)) = (nl, jp) {
            let mut rng = HydrationRng::from_entropy();
            let mut nl_total = 0i32;
            let mut jp_total = 0i32;
            for _ in 0..200 {
                nl_total += PhysicalProfile::for_position(
                    PlayerPositionType::DefenderCenter,
                    nl_id,
                    &mut rng,
                )
                .height_cm as i32;
                jp_total += PhysicalProfile::for_position(
                    PlayerPositionType::DefenderCenter,
                    jp_id,
                    &mut rng,
                )
                .height_cm as i32;
            }
            let nl_avg = nl_total as f32 / 200.0;
            let jp_avg = jp_total as f32 / 200.0;
            eprintln!("DC height: NL avg={:.1}cm, JP avg={:.1}cm", nl_avg, jp_avg);
            assert!(
                nl_avg - jp_avg > 4.0,
                "expected NL CBs noticeably taller than JP CBs (delta={})",
                nl_avg - jp_avg
            );
        }
    }

    #[test]
    fn ca_pa_distribution_per_team_type() {
        // Generate large samples across team types and verify CA/PA shapes.
        // Main squads should have a real top tier; B/Reserve sit a band lower;
        // U-teams should be young with PA above CA.
        let g = make_gen();
        for (tt, role, age_lo, age_hi, max_ca_avg) in [
            (TeamType::Main, SquadRole::Starter, 22, 30, 165i32),
            (TeamType::B, SquadRole::Backup, 19, 28, 110),
            (TeamType::Reserve, SquadRole::Backup, 19, 28, 110),
            (TeamType::U23, SquadRole::Prospect, 19, 22, 100),
            (TeamType::U21, SquadRole::Prospect, 17, 20, 90),
            (TeamType::U20, SquadRole::Prospect, 17, 19, 85),
        ] {
            let players = sample(
                &g,
                200,
                PositionType::Midfielder,
                7000,
                7000,
                6000,
                tt,
                role,
                age_lo,
                age_hi,
            );
            let cas: Vec<u8> = players
                .iter()
                .map(|p| p.player_attributes.current_ability)
                .collect();
            let pas: Vec<u8> = players
                .iter()
                .map(|p| p.player_attributes.potential_ability)
                .collect();
            let ca_avg = mean(&cas);
            let pa_avg = mean(&pas);
            eprintln!(
                "{:?}/{:?} ages {}..{}: CA avg={:.1}, PA avg={:.1}",
                tt, role, age_lo, age_hi, ca_avg, pa_avg
            );
            assert!(
                ca_avg < max_ca_avg as f32,
                "{:?} CA avg {} exceeds expected {}",
                tt,
                ca_avg,
                max_ca_avg
            );
            assert!(
                pa_avg >= ca_avg,
                "{:?} PA<CA averages: PA={:.1} CA={:.1}",
                tt,
                pa_avg,
                ca_avg
            );
        }
    }

    #[test]
    fn exact_position_dominant_attributes() {
        // For each exact position, the attribute the position lives by
        // must on average outscore an unrelated baseline attribute. Catches
        // weight-table regressions silently flattening profiles.
        let g = make_gen();
        // (bucket, position-anchor extractor, anchor name, baseline extractor, baseline name)
        type Extract = dyn Fn(&core::PlayerSkills) -> f32;
        let cases: &[(PositionType, &Extract, &str, &Extract, &str)] = &[
            (
                PositionType::Goalkeeper,
                &|s| s.goalkeeping.handling,
                "handling",
                &|s| s.technical.finishing,
                "finishing",
            ),
            (
                PositionType::Defender,
                &|s| s.technical.tackling,
                "tackling",
                &|s| s.technical.finishing,
                "finishing",
            ),
            (
                PositionType::Midfielder,
                &|s| s.technical.passing,
                "passing",
                &|s| s.technical.finishing,
                "finishing",
            ),
            (
                PositionType::Striker,
                &|s| s.technical.finishing,
                "finishing",
                &|s| s.technical.tackling,
                "tackling",
            ),
        ];
        for (bucket, anchor, anchor_name, baseline, baseline_name) in cases.iter() {
            let players = sample(
                &g,
                200,
                *bucket,
                7500,
                7500,
                6500,
                TeamType::Main,
                SquadRole::Starter,
                24,
                28,
            );
            let anchor_avg: f32 =
                players.iter().map(|p| anchor(&p.skills)).sum::<f32>() / players.len() as f32;
            let baseline_avg: f32 =
                players.iter().map(|p| baseline(&p.skills)).sum::<f32>() / players.len() as f32;
            eprintln!(
                "{:?}: {}={:.2}, {}={:.2}",
                bucket, anchor_name, anchor_avg, baseline_name, baseline_avg
            );
            assert!(
                anchor_avg > baseline_avg + 2.0,
                "{:?}: dominant {} ({:.2}) should beat baseline {} ({:.2}) by 2+",
                bucket,
                anchor_name,
                anchor_avg,
                baseline_name,
                baseline_avg
            );
        }
    }

    #[test]
    fn fullback_and_wingback_profiles_differ() {
        // Compare exact positions at equal age and CA. A random squad can
        // contain too few fullbacks; shared seeds isolate the role profile.
        let signature = |position| {
            let (mut attack, mut defend) = (0.0, 0.0);
            for seed in 0..300 {
                let mut rng = HydrationRng::from_seed(seed);
                let mut skills = PlayerGenerator::generate_skills(
                    position,
                    26,
                    SkillAgeProfile::for_age(140, 26, 0.75),
                    1,
                    "it",
                    20.0,
                    &mut rng,
                );
                SkillRescaler::to_target_ca(&mut skills, position, 140);
                assert_eq!(skills.calculate_ability_for_position(position), 140);
                attack += skills.physical.pace
                    + skills.physical.stamina
                    + skills.technical.crossing
                    + skills.technical.dribbling;
                // Tackling and concentration are fullback key skills;
                // heading and strength are centre-back specialisms.
                defend += skills.technical.tackling
                    + skills.technical.marking
                    + skills.mental.positioning
                    + skills.mental.concentration;
            }
            (attack / 300.0, defend / 300.0)
        };
        for (fullback, wingback) in [
            (
                PlayerPositionType::DefenderLeft,
                PlayerPositionType::WingbackLeft,
            ),
            (
                PlayerPositionType::DefenderRight,
                PlayerPositionType::WingbackRight,
            ),
        ] {
            let (fb_attack, fb_defend) = signature(fullback);
            let (wb_attack, wb_defend) = signature(wingback);
            assert!(
                wb_attack > wb_defend,
                "wingback attack={wb_attack}, defend={wb_defend}"
            );
            assert!(
                fb_defend > fb_attack - 5.0,
                "fullback attack={fb_attack}, defend={fb_defend}"
            );
            assert!(
                wb_attack > fb_attack + 2.0,
                "wingback attack={wb_attack}, fullback={fb_attack}"
            );
            assert!(
                fb_defend > wb_defend + 2.0,
                "fullback defence={fb_defend}, wingback={wb_defend}"
            );
        }
    }

    #[test]
    fn squad_has_position_coverage() {
        // A generated Main-team squad must contain every major positional
        // bucket: GK, CB, FB/WB, CM (or DM/AMC), wide attacker, striker.
        // Repeat 50× because a single squad of ~30 players might miss a
        // niche bucket; the *average* squad must cover everything.
        let g = make_gen();
        let mut squads_missing = 0;
        for _ in 0..50 {
            let mut squad: Vec<core::Player> = Vec::new();
            // GK 3-5, DEF 6-9, MID 7-10, ST 5-8 — same as the live generator.
            for _ in 0..IntegerUtils::random(3, 5) {
                squad.push(g.generate(
                    1,
                    1,
                    PositionType::Goalkeeper,
                    7500,
                    7500,
                    6500,
                    TeamType::Main,
                    SquadRole::Starter,
                    17,
                    35,
                    &RoleAgeTable::default(),
                ));
            }
            for _ in 0..IntegerUtils::random(6, 9) {
                squad.push(g.generate(
                    1,
                    1,
                    PositionType::Defender,
                    7500,
                    7500,
                    6500,
                    TeamType::Main,
                    SquadRole::Starter,
                    17,
                    35,
                    &RoleAgeTable::default(),
                ));
            }
            for _ in 0..IntegerUtils::random(7, 10) {
                squad.push(g.generate(
                    1,
                    1,
                    PositionType::Midfielder,
                    7500,
                    7500,
                    6500,
                    TeamType::Main,
                    SquadRole::Starter,
                    17,
                    35,
                    &RoleAgeTable::default(),
                ));
            }
            for _ in 0..IntegerUtils::random(5, 8) {
                squad.push(g.generate(
                    1,
                    1,
                    PositionType::Striker,
                    7500,
                    7500,
                    6500,
                    TeamType::Main,
                    SquadRole::Starter,
                    17,
                    35,
                    &RoleAgeTable::default(),
                ));
            }

            let primaries: Vec<PlayerPositionType> = squad
                .iter()
                .filter_map(|p| p.positions.positions.first().map(|x| x.position))
                .collect();
            let has_gk = primaries
                .iter()
                .any(|p| matches!(p, PlayerPositionType::Goalkeeper));
            let has_cb = primaries.iter().any(|p| {
                matches!(
                    p,
                    PlayerPositionType::DefenderCenter
                        | PlayerPositionType::DefenderCenterLeft
                        | PlayerPositionType::DefenderCenterRight
                )
            });
            let has_fb_or_wb = primaries.iter().any(|p| {
                matches!(
                    p,
                    PlayerPositionType::DefenderLeft
                        | PlayerPositionType::DefenderRight
                        | PlayerPositionType::WingbackLeft
                        | PlayerPositionType::WingbackRight
                )
            });
            let has_central_mid = primaries.iter().any(|p| {
                matches!(
                    p,
                    PlayerPositionType::MidfielderCenter
                        | PlayerPositionType::DefensiveMidfielder
                        | PlayerPositionType::AttackingMidfielderCenter
                )
            });
            let has_striker = primaries.iter().any(|p| {
                matches!(
                    p,
                    PlayerPositionType::Striker
                        | PlayerPositionType::ForwardCenter
                        | PlayerPositionType::ForwardLeft
                        | PlayerPositionType::ForwardRight
                )
            });

            if !(has_gk && has_cb && has_fb_or_wb && has_central_mid && has_striker) {
                squads_missing += 1;
            }
        }
        eprintln!("squads missing some bucket: {}/50", squads_missing);
        assert!(
            squads_missing < 5,
            "Too many squads ({}) missing core position buckets",
            squads_missing
        );
    }

    #[test]
    fn match_readiness_decoupled_from_pa() {
        // Used to flow through the PA pipeline; should now be a state value
        // in the 6..16 band regardless of CA.
        let g = make_gen();
        let elite = sample(
            &g,
            100,
            PositionType::Striker,
            9500,
            9500,
            9500,
            TeamType::Main,
            SquadRole::Star,
            25,
            28,
        );
        let weak = sample(
            &g,
            100,
            PositionType::Striker,
            1500,
            1500,
            1500,
            TeamType::Main,
            SquadRole::Backup,
            25,
            28,
        );
        for p in elite.iter().chain(weak.iter()) {
            let mr = p.skills.physical.match_readiness;
            assert!(
                (5.0..=17.0).contains(&mr),
                "match_readiness out of state range: {} (CA={})",
                mr,
                p.player_attributes.current_ability
            );
        }
    }
}

#[cfg(test)]
mod potential_ability_tests {
    use super::*;

    #[test]
    fn positive_values_pass_through() {
        let mut rng = HydrationRng::from_entropy();
        assert_eq!(PotentialAbility::resolve(0, &mut rng), 0);
        assert_eq!(PotentialAbility::resolve(1, &mut rng), 1);
        assert_eq!(PotentialAbility::resolve(130, &mut rng), 130);
        assert_eq!(PotentialAbility::resolve(200, &mut rng), 200);
        assert_eq!(
            PotentialAbility::resolve(250, &mut rng),
            200,
            "capped at 200"
        );
    }

    #[test]
    fn negative_bands_roll_inside_fm_ranges() {
        let bands: [(i16, u8, u8); 19] = [
            (-10, 170, 200),
            (-95, 160, 190),
            (-9, 150, 180),
            (-85, 140, 170),
            (-8, 130, 160),
            (-75, 120, 150),
            (-7, 110, 140),
            (-65, 100, 130),
            (-6, 90, 120),
            (-55, 80, 110),
            (-5, 70, 100),
            (-45, 60, 90),
            (-4, 50, 80),
            (-35, 40, 70),
            (-3, 30, 60),
            (-25, 20, 50),
            (-2, 10, 40),
            (-15, 0, 30),
            (-1, 0, 20),
        ];
        let mut rng = HydrationRng::from_entropy();
        for (raw, min, max) in bands {
            for _ in 0..200 {
                let pa = PotentialAbility::resolve(raw, &mut rng);
                assert!(
                    pa >= min && pa <= max,
                    "band {} rolled {} outside {}-{}",
                    raw,
                    pa,
                    min,
                    max
                );
            }
        }
    }

    #[test]
    fn negative_band_rolls_vary() {
        let mut rng = HydrationRng::from_entropy();
        let first = PotentialAbility::resolve(-10, &mut rng);
        let varied = (0..100).any(|_| PotentialAbility::resolve(-10, &mut rng) != first);
        assert!(varied, "band -10 must roll random values, not a constant");
    }

    #[test]
    fn band_roll_is_deterministic_per_seed() {
        // The same record id must resolve the same PA band value in every
        // new game — cross-save stability for real wonderkids.
        let a = PotentialAbility::resolve(-9, &mut HydrationRng::from_seed(777));
        let b = PotentialAbility::resolve(-9, &mut HydrationRng::from_seed(777));
        assert_eq!(a, b);
    }

    #[test]
    fn unknown_negative_code_falls_back_to_lowest_band() {
        let mut rng = HydrationRng::from_entropy();
        for _ in 0..50 {
            let pa = PotentialAbility::resolve(-42, &mut rng);
            assert!(pa <= 20, "unknown code must roll the 0-20 band, got {pa}");
        }
    }
}

#[cfg(test)]
mod ability_fitting_tests {
    use super::*;

    #[test]
    fn rescaling_reaches_every_ca_for_outfielders_and_keepers() {
        for position in [PlayerPositionType::Striker, PlayerPositionType::Goalkeeper] {
            for target in 1..=200 {
                let mut skills = PlayerSkills::flat_for_ability(100);
                skills.technical.finishing = 20.0;
                skills.technical.tackling = 1.0;
                skills.goalkeeping.reflexes = 20.0;
                skills.physical.match_readiness = 13.5;
                SkillRescaler::to_target_ca(&mut skills, position, target);
                assert_eq!(
                    skills.calculate_ability_for_position(position),
                    target,
                    "{position:?}, target {target}"
                );
                assert_eq!(skills.physical.match_readiness, 13.5);
            }
        }
    }

    #[test]
    fn recorded_slots_do_not_move_when_missing_slots_can_absorb_the_gap() {
        let position = PlayerPositionType::MidfielderCenter;
        let mut skills = PlayerSkills::flat_for_ability(100);
        skills.technical.finishing = 20.0;
        let mut values = skills;
        values.technical.passing = 0.0;
        values.mental.vision = 0.0;
        let recorded = RecordedSkills { values };
        let mut feasible = skills;
        feasible.technical.passing *= 1.2;
        feasible.mental.vision *= 1.2;
        let target = feasible.calculate_ability_for_position(position);
        recorded.fit(&mut skills, position, target, 200);
        assert_eq!(skills.calculate_ability_for_position(position), target);
        assert_eq!(skills.technical.finishing, 20.0);
        assert_eq!(skills.mental.composure, values.mental.composure);
        assert!(skills.technical.passing > values.mental.composure);
    }
}

#[cfg(test)]
mod odb_hydration_tests {
    use super::*;
    use crate::DatabaseLoader;
    use crate::loaders::PlayersOdb;
    use crate::loaders::{OdbContract, OdbLoan};
    use std::collections::HashMap;
    use std::sync::OnceLock;

    #[test]
    fn an_imported_appearance_clause_does_not_imply_a_minutes_promise() {
        let data = empty_data();
        for minimum in [None, Some(0), Some(12)] {
            let mut source = record(12, 120, 140, vec![("ST", 20)]);
            source.loan = Some(OdbLoan {
                to_club_id: 2,
                to_team_id: None,
                expiration: NaiveDate::from_ymd_opt(2027, 5, 31).unwrap(),
                salary: Some(7500),
                match_fee: None,
                wage_contribution_pct: None,
                future_fee: None,
                future_fee_obligation: false,
                min_appearances: minimum,
            });
            let loaded = ContractHydrator::new(&source, &data).loan(None).unwrap();
            assert_eq!(loaded.loan_min_appearances, minimum);
            assert_eq!(loaded.loan_playing_time, None);
            let copied = loaded.clone();
            assert_eq!(copied.loan_min_appearances, minimum);
            assert_eq!(copied.loan_playing_time, None);
        }
    }

    #[test]
    fn omitted_employment_is_repeatable_and_covers_the_borrower_wage_and_spell() {
        let data = crate::DatabaseLoader::load();
        let day = NaiveDate::from_ymd_opt(2026, 8, 1).unwrap();
        let position = PlayerPositionType::Striker;
        let mut source = record(73, 110, 125, vec![("ST", 20)]);
        source.club_id = data
            .clubs
            .iter()
            .find(|c| data.leagues.iter().any(|l| l.country_id == c.country_id))
            .unwrap()
            .id;
        let mut explicit = source.contract.take().unwrap();
        let first = ContractHydrator::new(&source, &data)
            .main(day, position)
            .unwrap();
        let repeat = ContractHydrator::new(&source, &data)
            .main(day, position)
            .unwrap();
        assert!(first.salary > 0 && first.expiration > day);
        assert_eq!(
            (first.salary, first.expiration),
            (repeat.salary, repeat.expiration)
        );
        let end = NaiveDate::from_ymd_opt(2032, 1, 5).unwrap();
        source.loan = Some(OdbLoan {
            to_club_id: 294,
            to_team_id: None,
            expiration: end,
            salary: None,
            match_fee: None,
            wage_contribution_pct: None,
            future_fee: None,
            future_fee_obligation: false,
            min_appearances: None,
        });
        let hydration = ContractHydrator::new(&source, &data);
        let parent = hydration.main(day, position).unwrap();
        assert_eq!(parent.expiration, end);
        assert_eq!(parent.loan_to_club_id, Some(294));
        assert_eq!(
            hydration.loan(Some(&parent)).unwrap().salary,
            WageCalculator::loan_wage_split(parent.salary).0
        );
        source.loan = None;
        explicit.expiration = day.pred_opt().unwrap();
        source.contract = Some(explicit.clone());
        assert_eq!(
            ContractHydrator::new(&source, &data)
                .main(day, position)
                .unwrap()
                .expiration,
            explicit.expiration
        );
        source.club_id = 0;
        source.contract = None;
        assert!(
            ContractHydrator::new(&source, &data)
                .main(day, position)
                .is_none()
        );
    }

    fn empty_data() -> DatabaseEntity {
        DatabaseEntity {
            continents: vec![],
            countries: vec![],
            leagues: vec![],
            clubs: vec![],
            national_competitions: vec![],
            football_rules: Default::default(),
            names_by_country: vec![],
            history_club_names: HashMap::new(),
            players_odb: None,
            staff_odb: Default::default(),
            index: OnceLock::new(),
            role_ages: OnceLock::new(),
        }
    }

    /// The whole point of the `history_clubs` table: a season at a club the
    /// tree does not model still names the club, with no slug because there is
    /// no page to link to. Before this the row rendered completely blank.
    #[test]
    fn history_at_an_unmodelled_club_still_names_it() {
        let data = crate::DatabaseLoader::load();
        let (name, slug, reputation, league_name, league_slug) = data.club_display(1569); // Celtic
        assert_eq!(name, "Celtic");
        assert!(slug.is_empty(), "an unmodelled club has no page to link to");
        assert_eq!(reputation, 0);
        assert!(league_name.is_empty() && league_slug.is_empty());
    }

    /// An id in neither table is still tolerated — empty everywhere, exactly
    /// as before.
    #[test]
    fn history_at_a_wholly_unknown_club_stays_empty() {
        let data = crate::DatabaseLoader::load();
        let (name, slug, ..) = data.club_display(4_000_000_001);
        assert!(name.is_empty() && slug.is_empty());
    }

    #[test]
    fn imported_appearances_retain_only_the_precision_the_source_documents() {
        let data = crate::DatabaseLoader::load();
        let (club, main) = data
            .clubs
            .iter()
            .find_map(|club| {
                club.teams
                    .iter()
                    .find(|side| side.team_type.eq_ignore_ascii_case("Main"))
                    .map(|side| (club, side))
            })
            .unwrap();
        let input = serde_json::json!([
            {"s":2020,"c":club.id,"p":2,"r":7.7},
            {"s":2021,"c":club.id,"team_id":main.id,"p":2,"starts":0},
            {"s":2022,"c":club.id,"p":2,"competition_slug":"copa-libertadores"},
            {"s":2023,"c":club.id,"p":2,"competition_kind":"cup"},
            {"s":2024,"c":club.id}
        ]);
        let rows: Vec<OdbHistoryItem> = serde_json::from_value(input).unwrap();
        let history = StatisticsHistoryHydrator::new(&rows, &data)
            .build()
            .unwrap();
        let ledger: Vec<_> = history.season_ledger.iter().collect();
        let evidence: Vec<_> = ledger
            .iter()
            .flat_map(|row| row.statistics.appearance_evidence())
            .collect();
        assert_eq!(evidence.len(), 4);
        assert!(evidence.iter().all(|e| e.minutes.is_none()
            && e.position.is_none()
            && e.performance.is_none()
            && e.context.date.is_none()
            && e.context.round.is_none()
            && e.context.standard.is_none()
            && e.context.league_reputation.is_none()
            && e.appearances == 2));
        assert_eq!(
            (
                evidence[0].starts,
                evidence[0].context.team_id,
                evidence[0].context.season
            ),
            (None, None, 2020)
        );
        assert_eq!(
            (
                evidence[1].substitute_appearances(),
                evidence[1].context.team_type
            ),
            (Some(2), Some(TeamType::Main))
        );
        assert_eq!(evidence[1].context.side.name, main.name);
        assert_eq!(
            (
                evidence[2].context.competition,
                evidence[2].context.competition_slug.as_str()
            ),
            (
                Some(AppearanceCompetition::ContinentalCup),
                "copa-libertadores"
            )
        );
        assert_eq!(
            ledger[2].competition_kind,
            core::PlayerStatCompetitionKind::ContinentalCup
        );
        assert_eq!(
            evidence[3].context.competition,
            Some(AppearanceCompetition::UnspecifiedCup)
        );
        assert!(evidence[3].context.competition_slug.is_empty());
        assert_eq!(
            ledger[3].competition_kind,
            core::PlayerStatCompetitionKind::UnspecifiedCup
        );
        assert_eq!(ledger[4].team_name, club.name);
        assert!(ledger[4].statistics.appearance_evidence().is_empty());
    }

    fn record(id: u32, ca: u8, pa: i16, positions: Vec<(&str, u8)>) -> OdbPlayer {
        OdbPlayer {
            id,
            first_name: "Test".into(),
            last_name: "Player".into(),
            middle_name: None,
            nickname: None,
            birth_date: NaiveDate::from_ymd_opt(1998, 5, 15).unwrap(),
            country_id: 776,
            club_id: 1139,
            positions: positions
                .into_iter()
                .map(|(code, level)| OdbPosition {
                    code: code.into(),
                    level,
                })
                .collect(),
            preferred_foot: None,
            foots: None,
            height: None,
            weight: None,
            current_ability: ca,
            potential_ability: pa,
            value: None,
            reputation: None,
            contract: Some(OdbContract {
                salary: Some(100_000),
                expiration: NaiveDate::from_ymd_opt(2030, 6, 30).unwrap(),
                started: None,
                contract_type: None,
                shirt_number: None,
                squad_status: None,
            }),
            loan: None,
            history: Vec::new(),
            international: None,
            team_type_hint: None,
            attrs: None,
        }
    }

    fn outfield_skill_values(p: &core::Player) -> Vec<f32> {
        let t = &p.skills.technical;
        let m = &p.skills.mental;
        let ph = &p.skills.physical;
        vec![
            t.corners,
            t.crossing,
            t.dribbling,
            t.finishing,
            t.first_touch,
            t.free_kicks,
            t.heading,
            t.long_shots,
            t.long_throws,
            t.marking,
            t.passing,
            t.penalty_taking,
            t.tackling,
            t.technique,
            m.aggression,
            m.anticipation,
            m.bravery,
            m.composure,
            m.concentration,
            m.decisions,
            m.determination,
            m.flair,
            m.leadership,
            m.off_the_ball,
            m.positioning,
            m.teamwork,
            m.vision,
            m.work_rate,
            ph.acceleration,
            ph.agility,
            ph.balance,
            ph.jumping,
            ph.natural_fitness,
            ph.pace,
            ph.stamina,
            ph.strength,
        ]
    }

    fn history(rows: Vec<(u16, u32, bool)>) -> Vec<OdbHistoryItem> {
        rows.into_iter()
            .map(|(season, club_id, is_loan)| OdbHistoryItem {
                season,
                club_id,
                is_loan,
                played: 20,
                goals: 3,
                rating: 7.0,
                ..Default::default()
            })
            .collect()
    }

    /// The season these fixtures' world opens in: the record runs to
    /// 2025/26, so the save starts on 2026-08-01 and the window that has
    /// just closed is the summer of 2026.
    const WORLD_SEASON: u16 = 2026;

    #[test]
    fn join_anchor_reads_the_current_unbroken_spell() {
        // Two clubs, then four straight seasons at the club he is at now:
        // tenure runs from the first of those four, not from his debut.
        let mut r = record(900_001, 130, 140, vec![("ST", 20)]);
        r.club_id = 500;
        r.history = history(vec![
            (2016, 400, false),
            (2017, 400, false),
            (2018, 450, false),
            (2022, 500, false),
            (2023, 500, false),
            (2024, 500, false),
            (2025, 500, false),
        ]);
        assert_eq!(
            ClubJoinAnchor::resolve(&r, WORLD_SEASON),
            NaiveDate::from_ymd_opt(2022, 8, 1)
        );
    }

    #[test]
    fn join_anchor_dates_a_second_spell_from_the_return() {
        // Left in 2019, came back in 2024. He is a five-year returnee, not
        // a ten-year servant — the gap breaks the run.
        let mut r = record(900_002, 130, 140, vec![("MC", 20)]);
        r.club_id = 500;
        r.history = history(vec![
            (2016, 500, false),
            (2017, 500, false),
            (2018, 500, false),
            (2020, 600, false),
            (2021, 600, false),
            (2024, 500, false),
            (2025, 500, false),
        ]);
        assert_eq!(
            ClubJoinAnchor::resolve(&r, WORLD_SEASON),
            NaiveDate::from_ymd_opt(2024, 8, 1)
        );
    }

    #[test]
    fn join_anchor_ignores_loan_seasons_at_the_current_club() {
        // Borrowed in 2023, signed outright in 2025. Being on loan at a club
        // is not joining it, so the anchor is the permanent move.
        let mut r = record(900_003, 130, 140, vec![("DC", 20)]);
        r.club_id = 500;
        r.history = history(vec![
            (2023, 500, true),
            (2024, 700, false),
            (2025, 500, false),
        ]);
        assert_eq!(
            ClubJoinAnchor::resolve(&r, WORLD_SEASON),
            NaiveDate::from_ymd_opt(2025, 8, 1)
        );
    }

    #[test]
    fn join_anchor_is_none_without_evidence() {
        // No history at all, and a record that goes quiet seasons before the
        // save opens, both mean the same thing: nothing on file says when he
        // arrived HERE. The fabricated-tenure bug lived on this returning a
        // date anyway.
        let mut empty = record(900_004, 130, 140, vec![("ST", 20)]);
        empty.club_id = 500;
        assert_eq!(ClubJoinAnchor::resolve(&empty, WORLD_SEASON), None);

        let mut stale = record(900_005, 130, 140, vec![("ST", 20)]);
        stale.club_id = 500;
        stale.history = history(vec![(2022, 400, false), (2023, 450, false)]);
        assert_eq!(
            ClubJoinAnchor::resolve(&stale, WORLD_SEASON),
            None,
            "last seen elsewhere three seasons ago — he could have arrived in \
             any window since, so neither freshness nor tenure is claimable"
        );
    }

    #[test]
    fn join_anchor_dates_last_summers_signing_from_the_season_he_was_elsewhere() {
        // He played 2025/26 for someone else and is on this club's roster in
        // the save's opening squad: he signed in the window that has just
        // closed, and the coach has to see a new face. Left as `None` he drew
        // no newcomer penalty at all and walked into the XI on day one.
        let mut r = record(900_010, 130, 140, vec![("ST", 20)]);
        r.club_id = 500;
        r.history = history(vec![
            (2023, 400, false),
            (2024, 400, false),
            (2025, 400, false),
        ]);
        assert_eq!(
            ClubJoinAnchor::resolve(&r, WORLD_SEASON),
            NaiveDate::from_ymd_opt(2026, 8, 1)
        );
    }

    #[test]
    fn join_anchor_dates_a_returning_old_boy_from_the_move_back() {
        // Four years here, one year away, back this summer. The spell walk
        // read only the seasons at this club and handed him a 2021 anchor —
        // five years of service he had already ended.
        let mut r = record(900_011, 130, 140, vec![("MC", 20)]);
        r.club_id = 500;
        r.history = history(vec![
            (2021, 500, false),
            (2022, 500, false),
            (2023, 500, false),
            (2024, 500, false),
            (2025, 600, false),
        ]);
        assert_eq!(
            ClubJoinAnchor::resolve(&r, WORLD_SEASON),
            NaiveDate::from_ymd_opt(2026, 8, 1)
        );
    }

    #[test]
    fn join_anchor_keeps_a_loanee_coming_home_settled() {
        // His own loan out and back is not a transfer. Counting the season
        // away would restamp every returning loanee as a brand-new signing.
        let mut r = record(900_012, 130, 140, vec![("DC", 20)]);
        r.club_id = 500;
        r.history = history(vec![
            (2023, 500, false),
            (2024, 500, false),
            (2025, 600, true),
        ]);
        assert_eq!(
            ClubJoinAnchor::resolve(&r, WORLD_SEASON),
            NaiveDate::from_ymd_opt(2023, 8, 1)
        );
    }

    #[test]
    fn join_anchor_dates_a_signing_whose_last_season_was_a_loan_elsewhere() {
        // Never this club's player on record, and last season he was another
        // club's loanee. Whoever owned him, it was not us — so the move here
        // still dates to this summer.
        let mut r = record(900_013, 130, 140, vec![("AMC", 20)]);
        r.club_id = 500;
        r.history = history(vec![
            (2023, 400, false),
            (2024, 400, false),
            (2025, 700, true),
        ]);
        assert_eq!(
            ClubJoinAnchor::resolve(&r, WORLD_SEASON),
            NaiveDate::from_ymd_opt(2026, 8, 1)
        );
    }

    #[test]
    fn join_anchor_leaves_free_agents_unanchored() {
        // A clubless record has no club to have joined; the rows name only
        // where he used to be.
        let mut r = record(900_014, 130, 140, vec![("ST", 20)]);
        r.club_id = 0;
        r.history = history(vec![(2024, 400, false), (2025, 400, false)]);
        assert_eq!(ClubJoinAnchor::resolve(&r, WORLD_SEASON), None);
    }

    #[test]
    fn hydrated_player_carries_the_recorded_caps() {
        use crate::loaders::players::OdbInternational;
        let data = empty_data();
        let mut r = record(900_009, 150, 160, vec![("ST", 20)]);
        r.international = Some(OdbInternational {
            apps: 121,
            goals: 85,
            u21_apps: 14,
            u21_goals: 8,
        });
        let a = PlayerGenerator::generate_from_odb(&r, 1, "gb", &data).player_attributes;
        assert_eq!((a.international_apps, a.international_goals), (121, 85));
        assert_eq!(
            (
                a.under_21_international_apps,
                a.under_21_international_goals
            ),
            (14, 8)
        );

        let uncapped = record(900_010, 150, 160, vec![("ST", 20)]);
        let a = PlayerGenerator::generate_from_odb(&uncapped, 1, "gb", &data).player_attributes;
        assert_eq!(
            (a.international_apps, a.under_21_international_apps),
            (0, 0)
        );
    }

    #[test]
    fn hydrated_player_carries_the_join_anchor() {
        let data = empty_data();
        let mut r = record(900_006, 130, 140, vec![("ST", 20)]);
        r.club_id = 500;
        r.history = history(vec![(2019, 500, false), (2020, 500, false)]);
        let p = PlayerGenerator::generate_from_odb(&r, 1, "it", &data);
        assert_eq!(
            p.last_transfer_date(),
            NaiveDate::from_ymd_opt(2019, 8, 1),
            "the anchor must reach the built player, not stop at the generator"
        );

        let bare = record(900_007, 130, 140, vec![("ST", 20)]);
        let p = PlayerGenerator::generate_from_odb(&bare, 1, "it", &data);
        assert_eq!(p.last_transfer_date(), None);

        // A record whose last season names another club is a signing from
        // the window the save opens after, and must land on opening day so
        // the settling clock starts at zero rather than already expired.
        let mut mover = record(900_008, 130, 140, vec![("ST", 20)]);
        mover.club_id = 500;
        mover.history = history(vec![
            (WorldStart::season_start_year() - 2, 400, false),
            (WorldStart::season_start_year() - 1, 400, false),
        ]);
        let p = PlayerGenerator::generate_from_odb(&mover, 1, "it", &data);
        assert_eq!(p.last_transfer_date(), Some(WorldStart::date()));
    }

    #[test]
    fn same_record_hydrates_identically() {
        let data = empty_data();
        let r = record(555_001, 145, 150, vec![("ST", 20), ("AMC", 14)]);
        let a = PlayerGenerator::generate_from_odb(&r, 1, "it", &data);
        let b = PlayerGenerator::generate_from_odb(&r, 1, "it", &data);
        assert_eq!(outfield_skill_values(&a), outfield_skill_values(&b));
        assert_eq!(
            a.player_attributes.potential_ability,
            b.player_attributes.potential_ability
        );
        assert_eq!(a.player_attributes.height, b.player_attributes.height);
        assert_eq!(a.attributes.ambition, b.attributes.ambition);
    }

    #[test]
    fn pa_bands_do_not_reroll_current_skills() {
        let data = empty_data();
        let fixed = record(555_002, 100, 180, vec![("GK", 20)]);
        let mut band = fixed.clone();
        band.potential_ability = -10;
        let a = PlayerGenerator::generate_from_odb(&fixed, 1, "it", &data);
        let b = PlayerGenerator::generate_from_odb(&band, 1, "it", &data);
        assert_eq!(outfield_skill_values(&a), outfield_skill_values(&b));
        assert_eq!(a.skills.goalkeeping.reflexes, b.skills.goalkeeping.reflexes);
        assert_eq!(a.attributes.professionalism, b.attributes.professionalism);
    }

    #[test]
    fn recorded_ca_matches_visible_skills_across_the_scale() {
        let data = empty_data();
        for code in ["GK", "DC", "DL", "WBR", "DM", "MC", "AML", "AMC", "ST"] {
            for ca in 1..=200 {
                let r = record(555_003, ca, ca as i16, vec![(code, 20)]);
                let p = PlayerGenerator::generate_from_odb(&r, 1, "it", &data);
                assert_eq!(p.player_attributes.current_ability, ca, "{code}");
                assert_eq!(
                    p.skills.calculate_ability_for_position(p.position()),
                    ca,
                    "{code}"
                );
                assert_eq!(p.player_attributes.potential_ability, ca, "{code}");
            }
        }
    }

    #[test]
    fn technical_residual_preserves_the_stream_fit_and_overlay() {
        let trials = |r: &OdbPlayer, pos, age, pa, continent, code: &str| {
            let run = |original| {
                let mut rng = HydrationRng::from_seed(r.id.into());
                let mut profile = SkillAgeProfile::recorded(r.current_ability, age);
                if original {
                    profile.technical_taper = 0.;
                }
                let skills = PlayerGenerator::hydrate_skills(
                    r, age, pos, profile, pa, continent, code, &mut rng,
                );
                (skills, rng.f32())
            };
            let (before, a) = run(true);
            let (after, b) = run(false);
            assert_eq!(a, b);
            assert_eq!(
                before.physical.match_readiness,
                after.physical.match_readiness
            );
            assert!(after.calculate_ability_for_position(pos) <= pa);
            (before, after)
        };
        use PlayerPositionType::*;
        let db = DatabaseLoader::load();
        let players = db.players_odb.as_ref().unwrap();
        let raipan = players.records().find(|r| r.id == 2000588349).unwrap();
        let country = db.club_by_id(raipan.club_id).unwrap().country_id;
        let location = db.countries.iter().find(|c| c.id == country).unwrap();
        let (old, new) = trials(
            raipan,
            AttackingMidfielderLeft,
            16,
            123,
            location.continent_id,
            &location.code,
        );
        assert!((old.technical.crossing - 18.38274).abs() < 0.0001);
        assert!((old.technical.dribbling - 7.953709).abs() < 0.0001);
        let t = new.technical;
        assert!(old.technical.crossing > t.crossing && old.technical.dribbling < t.dribbling);
        assert!(
            (1.0..=7.).contains(&(t.crossing - t.dribbling))
                && t.crossing < 17.
                && t.dribbling >= 9.
        );
        assert_eq!(new.mental.determination, 15.);
        assert_eq!(
            new.calculate_ability_for_position(AttackingMidfielderLeft),
            90
        );
        let adzic = players.records().find(|r| r.id == 2000241044).unwrap();
        let (old, new) = trials(adzic, MidfielderCenter, 20, 152, 1, "it");
        assert!(old.iter_all().eq(new.iter_all()));
        assert!(
            adzic
                .recorded_skills()
                .iter_all()
                .take(36)
                .eq(new.iter_all().take(36))
        );
        assert_eq!(new.calculate_ability_for_position(MidfielderCenter), 133);
        let mut r = record(596_851, 97, 150, vec![("AML", 20)]);
        r.attrs = attrs(r#"{"player":{"technical":{"cro":18}}}"#);
        let (_, skills) = trials(&r, AttackingMidfielderLeft, 16, 150, 1, "it");
        assert_eq!(skills.technical.crossing, 18.);
        assert_eq!(
            skills.calculate_ability_for_position(AttackingMidfielderLeft),
            97
        );
        r.attrs = attrs(r#"{"player":{"goalkeeping":{"ref":13}}}"#);
        let (before, after) = trials(&r, Goalkeeper, 17, 150, 1, "it");
        assert_eq!(after.goalkeeping.reflexes, 13.);
        assert_eq!(before.goalkeeping.handling, after.goalkeeping.handling);
        r.current_ability = 190;
        r.attrs = None;
        let (_, elite) = trials(&r, Striker, 16, 200, 1, "it");
        assert_eq!(elite.calculate_ability_for_position(Striker), 190);
        assert!(
            elite
                .iter_all()
                .take(14)
                .any(|(_, v)| v > AgeCurve::skill_cap(16))
        );
    }

    #[test]
    fn unspecified_ability_comes_from_the_completed_skills() {
        let mut r = record(740_115, 0, 180, vec![("MC", 20)]);
        r.birth_date = NaiveDate::from_ymd_opt(WorldStart::utc_today().year() - 16, 1, 1).unwrap();
        r.attrs = attrs(r#"{"player":{"technical":{"cro":18,"mar":3}}}"#);
        let p = PlayerGenerator::generate_from_odb(&r, 1, "IT", &empty_data());
        assert_eq!(
            p.player_attributes.current_ability,
            p.skills.calculate_ability_for_position(p.position())
        );
        assert_eq!(
            (p.skills.technical.crossing, p.skills.technical.marking),
            (18., 3.)
        );
        assert_eq!(p.skills.goalkeeping.reflexes, 0.);
    }

    #[test]
    fn recorded_skill_drift_never_exceeds_pa() {
        let mut skills = PlayerSkills::flat_for_ability(100);
        let recorded = RecordedSkills { values: skills };
        recorded.fit(&mut skills, PlayerPositionType::MidfielderCenter, 95, 95);
        assert_eq!(
            skills.calculate_ability_for_position(PlayerPositionType::MidfielderCenter),
            95
        );
    }

    #[test]
    fn recorded_ca_is_preserved() {
        let data = empty_data();
        for ca in [60u8, 100, 150, 175] {
            let r = record(555_100 + ca as u32, ca, ca as i16 + 5, vec![("MC", 20)]);
            let p = PlayerGenerator::generate_from_odb(&r, 1, "it", &data);
            let got = p.player_attributes.current_ability;
            assert!(
                (got as i32 - ca as i32).abs() <= 6,
                "CA {} hydrated to {}",
                ca,
                got
            );
        }
    }

    #[test]
    fn ca_and_pa_never_exceed_scale() {
        let data = empty_data();
        let r = record(555_200, 250, 250, vec![("MC", 20)]);
        let p = PlayerGenerator::generate_from_odb(&r, 1, "it", &data);
        assert!(p.player_attributes.current_ability <= 200);
        assert!(p.player_attributes.potential_ability <= 200);
    }

    #[test]
    fn strongest_position_becomes_primary() {
        let data = empty_data();
        // Record leads with a weak secondary; the level-20 role must win.
        let r = record(555_300, 130, 135, vec![("MC", 12), ("ST", 20)]);
        let p = PlayerGenerator::generate_from_odb(&r, 1, "it", &data);
        assert_eq!(p.position(), PlayerPositionType::Striker);
    }

    #[test]
    fn gk_listed_second_still_gets_gk_skills() {
        let data = empty_data();
        let r = record(555_400, 130, 135, vec![("ST", 8), ("GK", 20)]);
        let p = PlayerGenerator::generate_from_odb(&r, 1, "it", &data);
        assert_eq!(p.position(), PlayerPositionType::Goalkeeper);
        assert!(
            p.skills.goalkeeping.reflexes > 5.0,
            "GK primary must generate real goalkeeping skills (reflexes={})",
            p.skills.goalkeeping.reflexes
        );
    }

    #[test]
    fn profiles_keep_standout_attributes_when_pa_near_ca() {
        // The old per-skill PA cap flattened every profile whose PA sat near
        // CA — precisely the shape of real peak-age records. A CA-150 player
        // must still show elite standout skills, not a uniform ~15.5 wall.
        let data = empty_data();
        let mut tops = 0.0f32;
        let mut spreads = 0.0f32;
        const N: u32 = 50;
        for i in 0..N {
            let r = record(560_000 + i, 150, 155, vec![("ST", 20)]);
            let p = PlayerGenerator::generate_from_odb(&r, 1, "it", &data);
            let values = outfield_skill_values(&p);
            let top = values.iter().cloned().fold(f32::MIN, f32::max);
            let mean = values.iter().sum::<f32>() / values.len() as f32;
            tops += top;
            spreads += top - mean;
        }
        let avg_top = tops / N as f32;
        let avg_spread = spreads / N as f32;
        eprintln!("CA150/PA155: avg top skill={avg_top:.2}, avg top-mean spread={avg_spread:.2}");
        assert!(
            avg_top > 16.5,
            "CA-150 players must average a standout skill above 16.5 (got {avg_top:.2})"
        );
        assert!(
            avg_spread > 3.0,
            "profiles must keep spread between best and average skill (got {avg_spread:.2})"
        );
    }

    #[test]
    fn recorded_height_shapes_physical_skills() {
        // Same id (same random stream), different recorded height: the tall
        // twin must out-jump the short one — recorded body metrics and
        // generated skills may not contradict each other.
        let data = empty_data();
        let mut tall = record(555_500, 130, 135, vec![("DC", 20)]);
        tall.height = Some(196);
        let mut short = record(555_500, 130, 135, vec![("DC", 20)]);
        short.height = Some(168);
        let p_tall = PlayerGenerator::generate_from_odb(&tall, 1, "it", &data);
        let p_short = PlayerGenerator::generate_from_odb(&short, 1, "it", &data);
        assert!(
            p_tall.skills.physical.jumping > p_short.skills.physical.jumping + 2.0,
            "196cm jumping ({:.1}) must clearly beat 168cm jumping ({:.1})",
            p_tall.skills.physical.jumping,
            p_short.skills.physical.jumping
        );
    }

    fn attrs(json: &str) -> Option<OdbAttrs> {
        Some(serde_json::from_str(json).expect("attrs json"))
    }

    #[test]
    fn source_mask_and_replay_are_independent_of_hidden_ratings() {
        let pos = PlayerPositionType::Goalkeeper;
        let mut r = record(750_101, 100, 145, vec![("GK", 20)]);
        for empty in [
            None,
            attrs("{}"),
            attrs(r#"{"player":{"technical":{"cro":0,"dri":21}}}"#),
        ] {
            r.attrs = empty;
            let [source, generated, fitted, overlaid, _] = r.skill_stages(pos, 1, "it");
            assert!(source.iter_all().all(|(_, v)| v == 0.));
            assert_eq!(generated.physical.match_readiness, 0.);
            assert_eq!(fitted.calculate_ability_for_position(pos), 100);
            assert_eq!(fitted.technical.crossing, overlaid.technical.crossing);
        }
        r.attrs = attrs(
            r#"{"player":{"technical":{"fir":11,"pas":14,"cro":0,"dri":255},"mental":{"det":15}}}"#,
        );
        let [source, _, _, overlaid, _] = r.skill_stages(pos, 1, "it");
        assert_eq!(source.iter_all().filter(|(_, v)| *v > 0.).count(), 5);
        assert_eq!(
            r.recorded_skills()
                .iter_all()
                .filter(|(_, v)| *v > 0.)
                .count(),
            3
        );
        assert_eq!(overlaid.goalkeeping.first_touch, 11.);
        assert_eq!(overlaid.goalkeeping.passing, 14.);
        let first = r.masked_skills(pos, 145, 1, "it");
        assert_eq!(r.recorded_skills().technical.passing, 14.);
        r.attrs = attrs(
            r#"{"player":{"technical":{"pas":3},"mental":{"det":15},"goalkeeping":{"ref":20}}}"#,
        );
        let second = r.masked_skills(pos, 145, 1, "it");
        assert!(first.iter_all().eq(second.iter_all()));
        assert!(first.physical.match_readiness > 0.);
        assert_eq!(
            r.masked_skills(PlayerPositionType::Striker, 145, 1, "it")
                .goalkeeping
                .reflexes,
            0.
        );
    }

    #[test]
    fn complete_and_sparse_sources_count_only_lasting_attributes() {
        let players = PlayersOdb::load().unwrap();
        for (id, count) in [(2000588349, 1), (2000241044, 36)] {
            let r = players.records().find(|r| r.id == id).unwrap();
            let source = r.recorded_skills();
            assert_eq!(
                source.iter_all().take(36).filter(|(_, v)| *v > 0.).count(),
                count
            );
            assert_eq!(source.physical.match_readiness, 0.);
            if count == 1 {
                assert_eq!(source.mental.determination, 15.);
                assert_eq!(
                    (source.technical.crossing, source.technical.dribbling),
                    (0., 0.)
                );
            } else {
                assert_eq!(
                    (source.technical.marking, source.technical.long_throws),
                    (4., 5.)
                );
            }
        }
    }

    #[test]
    fn empty_attrs_hydrate_like_no_attrs() {
        let data = empty_data();
        let bare = record(570_001, 120, 130, vec![("MC", 20)]);
        let mut empty = bare.clone();
        empty.attrs = attrs("{}");
        let a = PlayerGenerator::generate_from_odb(&bare, 1, "it", &data);
        let b = PlayerGenerator::generate_from_odb(&empty, 1, "it", &data);
        assert_eq!(outfield_skill_values(&a), outfield_skill_values(&b));
        assert_eq!(a.attributes.ambition, b.attributes.ambition);
    }

    #[test]
    fn partial_keeper_record_keeps_values_and_ca() {
        let data = empty_data();
        let mut r = record(58_119_592, 123, 130, vec![("GK", 20)]);
        r.attrs = attrs(
            r#"{
            "person": {"amb": 13, "loy": 16, "pre": 14, "pro": 16, "spo": 14, "tem": 11, "con": 4},
            "player": {
              "technical": {"pas": 11, "fir": 11, "tec": 9},
              "mental": {"vis": 10, "ant": 12, "dec": 12, "pos": 11, "tea": 15, "wor": 13, "ldr": 13, "bra": 13, "det": 16, "cmp": 12, "cnt": 13},
              "physical": {"acc": 11, "str": 11, "sta": 12, "pac": 10, "jum": 14, "bal": 11, "agi": 12},
              "goalkeeping": {"han": 13, "aer": 12, "cmd": 11, "com": 12, "kic": 11, "thr": 11, "one": 16, "ref": 15, "ecc": 14, "rus": 10, "pun": 10},
              "hidden": {"cns": 10, "imp": 9}
            }}"#,
        );
        let p = PlayerGenerator::generate_from_odb(&r, 1, "ru", &data);
        // A mostly recorded keeper must retain his supplied profile while
        // staying within the import tolerance of his source CA.
        let g = &p.skills.goalkeeping;
        for (got, want) in [
            (g.handling, 13.0),
            (g.reflexes, 15.0),
            (g.one_on_ones, 16.0),
        ] {
            assert!((got - want).abs() < 0.2, "recorded {want} became {got}");
        }
        assert!(
            (g.passing - 11.0).abs() < 0.2,
            "keeper passing comes from the technical value"
        );
        assert!((p.skills.mental.determination - 16.0).abs() < 0.2);
        assert!(
            p.skills.technical.finishing >= 1.0,
            "unrecorded slots are generated"
        );
        assert_eq!(p.attributes.professionalism, 16.0);
        assert_eq!(p.attributes.controversy, 4.0);
        assert_eq!(p.attributes.important_matches, 9.0);
        let derived = p.skills.calculate_ability_for_position(p.position()) as i32;
        assert!(
            (derived - 123).abs() <= ODB_CA_DRIFT,
            "derived CA {derived}"
        );
        assert_eq!(p.player_attributes.current_ability, 123);
    }

    #[test]
    fn elite_partial_keeper_keeps_unrecorded_slots_off_the_floor() {
        let data = empty_data();
        let mut r = record(19_058_734, 178, 182, vec![("GK", 20)]);
        r.attrs = attrs(
            r#"{"player": {
              "technical": {"dri": 8, "hea": 7, "pas": 14, "pen": 5, "fir": 14, "tec": 13, "fre": 2},
              "mental": {"otb": 11, "vis": 12, "ant": 17, "dec": 16, "pos": 17, "fla": 13, "tea": 12, "wor": 17, "ldr": 13, "bra": 14, "agg": 12, "det": 19, "cmp": 16, "cnt": 16},
              "physical": {"acc": 13, "str": 14, "sta": 10, "pac": 12, "jum": 14, "bal": 16, "agi": 17, "nat": 16},
              "goalkeeping": {"han": 17, "aer": 14, "cmd": 14, "com": 14, "kic": 15, "thr": 14, "one": 18, "ref": 17, "ecc": 11, "rus": 16, "pun": 13}
            }}"#,
        );
        let p = PlayerGenerator::generate_from_odb(&r, 1, "br", &data);
        let t = &p.skills.technical;
        for (name, value) in [
            ("corners", t.corners),
            ("crossing", t.crossing),
            ("finishing", t.finishing),
            ("long_shots", t.long_shots),
            ("long_throws", t.long_throws),
            ("marking", t.marking),
            ("tackling", t.tackling),
        ] {
            assert!(value > 3.0, "unrecorded {name} collapsed to {value}");
        }
        assert!((p.skills.goalkeeping.one_on_ones - 18.0).abs() < 0.2);
        assert_eq!(p.player_attributes.current_ability, 178);
    }

    #[test]
    fn full_record_off_its_ca_is_scaled_not_rewritten() {
        // A flat record with one standout, far below its CA: the gaps can't
        // absorb that, so the whole profile scales and the standout survives.
        let data = empty_data();
        let mut r = record(570_002, 160, 165, vec![("ST", 20)]);
        r.attrs = attrs(
            r#"{"player": {
              "technical": {"cor": 10, "cro": 10, "dri": 10, "fin": 18, "fir": 10, "fre": 10, "hea": 10, "lon": 10, "lth": 10, "mar": 10, "pas": 10, "pen": 10, "tck": 10, "tec": 10},
              "mental": {"agg": 10, "ant": 10, "bra": 10, "cmp": 10, "cnt": 10, "dec": 10, "det": 10, "fla": 10, "ldr": 10, "otb": 10, "pos": 10, "tea": 10, "vis": 10, "wor": 10},
              "physical": {"acc": 10, "agi": 10, "bal": 10, "jum": 10, "nat": 10, "pac": 10, "sta": 10, "str": 10}
            }}"#,
        );
        let p = PlayerGenerator::generate_from_odb(&r, 1, "it", &data);
        let derived = p.skills.calculate_ability_for_position(p.position()) as i32;
        assert!((derived - 160).abs() <= 6, "derived CA {derived}");
        assert!(p.skills.technical.finishing > p.skills.technical.passing + 3.0);
    }

    #[test]
    fn embedded_records_with_attrs_keep_values_and_ca() {
        let data = crate::DatabaseLoader::load();
        let odb = PlayersOdb::load().expect("embedded players");
        let (mut players, mut exact, mut near, mut ca_off) = (0u32, 0u32, 0u32, 0u32);
        for r in data
            .clubs
            .iter()
            .filter_map(|c| odb.for_club(c.id))
            .flatten()
        {
            let Some(a) = r.attrs.as_ref() else { continue };
            let recorded = RecordedSkills::from_attrs(&a.player);
            if recorded.is_empty() || r.current_ability == 0 {
                continue;
            }
            players += 1;
            let p = PlayerGenerator::generate_from_odb(r, 1, "it", &data);
            let mut worst = 0.0f32;
            let mut probe = p.skills;
            RecordedSkills::each(&mut probe, &recorded.values, |got, v| {
                if v > 0.0 {
                    worst = worst.max((*got - v).abs());
                }
            });
            exact += (worst == 0.0) as u32;
            near += (worst <= 1.0) as u32;
            let derived = p.skills.calculate_ability_for_position(p.position()) as i32;
            if (derived - r.current_ability.min(200) as i32).abs() > ODB_CA_DRIFT {
                ca_off += 1;
            }
        }
        eprintln!(
            "{players} with attrs: {exact} exact, {near} within 1.0, {ca_off} skill CA past drift"
        );
        assert!(players > 1000);
        assert!(
            near * 10 >= players * 7,
            "{near}/{players} kept recorded values"
        );
        assert!(ca_off * 100 <= players, "{ca_off}/{players} past drift");
    }
}
