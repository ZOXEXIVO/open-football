use crate::Goalkeeping;
use crate::club::player::development::PlayerDevelopment;
use crate::club::player::interaction::ManagerInteractionLog;
use crate::club::player::language::{Language, PlayerLanguage};
use crate::club::player::load::PlayerLoad;
use crate::club::player::maturation::{MaturationGroup, SkillMaturation};
use crate::club::player::mind::PlayerMind;
use crate::club::player::rapport::PlayerRapport;
use crate::shared::{FullName, PersonIdOrder};
use crate::transfers::HomePull;
use crate::utils::IntegerUtils;
use crate::utils::random::engine::RandomEngine;
use crate::{
    Mental, PeopleNameGeneratorData, PersonAttributes, PersonBehaviour, PersonBehaviourState,
    Physical, Player, PlayerAttributes, PlayerClubContract, PlayerDecisionHistory, PlayerFoots,
    PlayerHappiness, PlayerMailbox, PlayerPosition, PlayerPositionType, PlayerPositions,
    PlayerPreferredFoot, PlayerSkills, PlayerStatistics, PlayerStatisticsHistory, PlayerStatus,
    PlayerTraining, PlayerTrainingHistory, PositionWeights, Relations, Technical,
};
use chrono::Duration;
use chrono::{Datelike, NaiveDate};
use std::sync::LazyLock;
use std::sync::atomic::{AtomicU32, Ordering};

static PLAYER_ID_SEQUENCE: LazyLock<AtomicU32> = LazyLock::new(|| AtomicU32::new(100_000));

/// Bump the procedural id sequence so the next generated player gets an id
/// strictly greater than `min_exclusive`. No-op if the counter is already
/// past it. This is the single source of truth for player-id allocation:
/// both the database loader (initial world generation) and the core
/// generator (academy intake, U18/U19 fallback) draw from it via
/// `next_player_id`. Two independent counters seeded to the same starting
/// value will hand out the same ids — the bug that put the academy youth
/// "Afran Ramazanov" at the same id as ODB veteran "Sandro Tsitaishvili".
/// One counter, one truth.
pub struct PlayerIdSequence;

impl PlayerIdSequence {
    pub fn seed(min_exclusive: u32) {
        let target = min_exclusive.saturating_add(1);
        let mut current = PLAYER_ID_SEQUENCE.load(Ordering::SeqCst);
        while current < target {
            match PLAYER_ID_SEQUENCE.compare_exchange(
                current,
                target,
                Ordering::SeqCst,
                Ordering::SeqCst,
            ) {
                Ok(_) => break,
                Err(actual) => current = actual,
            }
        }
    }
}

/// Allocate the next procedural player id. Atomic and monotonically
/// increasing — never returns the same value twice within a process.
/// Called by every generator path that mints a new `Player`.
impl PlayerIdSequence {
    pub fn next() -> u32 {
        PersonIdOrder::before_allocation();
        PLAYER_ID_SEQUENCE.fetch_add(1, Ordering::SeqCst)
    }
}

const SKILL_COUNT: usize = 37;

// Skill index constants (flat array order)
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

/// Box-Muller normal distribution
impl PlayerGenerator {
    fn random_normal() -> f32 {
        let u1 = RandomEngine::gen_f32().max(1e-10);
        let u2 = RandomEngine::gen_f32();
        (-2.0 * u1.ln()).sqrt() * (2.0 * std::f32::consts::PI * u2).cos()
    }
}

/// Pick a birth date that produces *exactly* `age` under
/// `DateUtils::age` (which uses `num_days / 365`). We jitter the
/// number of days back from `now` inside the half-open window
/// `[age * 365, (age + 1) * 365)`, which keeps the resulting birth
/// month/day plausibly spread across the calendar without ever
/// crossing the +/- 1 boundary the caller is counting on.
impl PlayerGenerator {
    pub(crate) fn exact_age_birth_date(now: NaiveDate, age: u8) -> NaiveDate {
        let lo = age as i64 * 365;
        let hi = (age as i64 + 1) * 365 - 1;
        let days_back = IntegerUtils::random(lo as i32, hi as i32) as i64;
        now - Duration::days(days_back)
    }
}

#[derive(Copy, Clone)]
enum PositionType {
    Goalkeeper,
    Defender,
    Midfielder,
    Striker,
}

impl PositionType {
    fn from_position(pos: PlayerPositionType) -> PositionType {
        match pos {
            PlayerPositionType::Goalkeeper => PositionType::Goalkeeper,
            PlayerPositionType::Sweeper
            | PlayerPositionType::DefenderLeft
            | PlayerPositionType::DefenderCenterLeft
            | PlayerPositionType::DefenderCenter
            | PlayerPositionType::DefenderCenterRight
            | PlayerPositionType::DefenderRight => PositionType::Defender,
            PlayerPositionType::WingbackLeft
            | PlayerPositionType::WingbackRight
            | PlayerPositionType::DefensiveMidfielder
            | PlayerPositionType::MidfielderLeft
            | PlayerPositionType::MidfielderCenterLeft
            | PlayerPositionType::MidfielderCenter
            | PlayerPositionType::MidfielderCenterRight
            | PlayerPositionType::MidfielderRight => PositionType::Midfielder,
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

/// Apply a random role archetype to create variety within position groups.
/// Roles aggressively reshape the weight distribution — a Poacher and a Target Man
/// should look fundamentally different, not subtly different.
/// Boost magnitudes: +0.8 to +1.5 for key skills, −0.5 to −1.0 for suppressed skills.
impl PlayerGenerator {
    fn apply_role_archetype(weights: &mut [f32; SKILL_COUNT], position: &PositionType, roll: f32) {
        match position {
            PositionType::Goalkeeper => Self::apply_goalkeeper_archetype(weights, roll),
            PositionType::Defender => Self::apply_defender_archetype(weights, roll),
            PositionType::Midfielder => Self::apply_midfielder_archetype(weights, roll),
            PositionType::Striker => Self::apply_striker_archetype(weights, roll),
        }
    }

    fn apply_goalkeeper_archetype(weights: &mut [f32; SKILL_COUNT], roll: f32) {
        if roll < 0.35 {
            // Shot Stopper: agility, reflexes, concentration
            weights[SK_AGILITY] += 0.5;
            weights[SK_ANTICIPATION] += 0.4;
            weights[SK_CONCENTRATION] += 0.4;
            weights[SK_POSITIONING] += 0.3;
            weights[SK_PASSING] -= 0.3;
            weights[SK_FIRST_TOUCH] -= 0.3;
        } else if roll < 0.60 {
            // Sweeper Keeper: distribution, pace, bravery
            weights[SK_PACE] += 0.5;
            weights[SK_PASSING] += 0.5;
            weights[SK_FIRST_TOUCH] += 0.4;
            weights[SK_BRAVERY] += 0.3;
            weights[SK_POSITIONING] -= 0.2;
            weights[SK_CONCENTRATION] -= 0.2;
        } else if roll < 0.85 {
            // Commanding: aerial, leadership, strength
            weights[SK_JUMPING] += 0.5;
            weights[SK_STRENGTH] += 0.5;
            weights[SK_LEADERSHIP] += 0.4;
            weights[SK_BRAVERY] += 0.4;
            weights[SK_AGILITY] -= 0.2;
            weights[SK_PASSING] -= 0.2;
        } else {
            // Traditional: balanced, slight concentration edge
            weights[SK_POSITIONING] += 0.3;
            weights[SK_CONCENTRATION] += 0.3;
        }
    }

    fn apply_defender_archetype(weights: &mut [f32; SKILL_COUNT], roll: f32) {
        if roll < 0.25 {
            // Ball-Playing: passing, composure, technique
            weights[SK_PASSING] += 1.2;
            weights[SK_FIRST_TOUCH] += 1.0;
            weights[SK_COMPOSURE] += 0.8;
            weights[SK_TECHNIQUE] += 0.8;
            weights[SK_AGGRESSION] -= 0.8;
            weights[SK_HEADING] -= 0.5;
            weights[SK_STRENGTH] -= 0.3;
        } else if roll < 0.50 {
            // Stopper: aggressive, strong, brave
            weights[SK_AGGRESSION] += 1.0;
            weights[SK_HEADING] += 1.0;
            weights[SK_STRENGTH] += 0.8;
            weights[SK_BRAVERY] += 0.8;
            weights[SK_PASSING] -= 0.8;
            weights[SK_TECHNIQUE] -= 0.8;
            weights[SK_FLAIR] -= 0.5;
            weights[SK_DRIBBLING] -= 0.5;
        } else if roll < 0.75 {
            // Athletic: fast, mobile, stamina
            weights[SK_PACE] += 1.2;
            weights[SK_ACCELERATION] += 1.0;
            weights[SK_AGILITY] += 0.8;
            weights[SK_STAMINA] += 0.5;
            weights[SK_STRENGTH] -= 0.8;
            weights[SK_HEADING] -= 0.5;
        } else {
            // No-Nonsense: marking, tackling specialist
            weights[SK_MARKING] += 1.0;
            weights[SK_TACKLING] += 0.8;
            weights[SK_POSITIONING] += 0.8;
            weights[SK_DRIBBLING] -= 0.8;
            weights[SK_FLAIR] -= 0.8;
            weights[SK_VISION] -= 0.5;
            weights[SK_TECHNIQUE] -= 0.3;
        }
    }

    fn apply_midfielder_archetype(weights: &mut [f32; SKILL_COUNT], roll: f32) {
        if roll < 0.20 {
            // Playmaker: vision, technique, composure
            weights[SK_VISION] += 1.2;
            weights[SK_PASSING] += 1.0;
            weights[SK_TECHNIQUE] += 1.0;
            weights[SK_COMPOSURE] += 0.8;
            weights[SK_FIRST_TOUCH] += 0.5;
            weights[SK_TACKLING] -= 0.8;
            weights[SK_AGGRESSION] -= 0.8;
            weights[SK_STRENGTH] -= 0.5;
            weights[SK_HEADING] -= 0.5;
        } else if roll < 0.40 {
            // Box-to-Box: stamina, work rate, strength
            weights[SK_STAMINA] += 1.2;
            weights[SK_WORK_RATE] += 1.0;
            weights[SK_TACKLING] += 0.8;
            weights[SK_STRENGTH] += 0.8;
            weights[SK_PACE] += 0.5;
            weights[SK_FLAIR] -= 0.8;
            weights[SK_VISION] -= 0.5;
            weights[SK_TECHNIQUE] -= 0.3;
        } else if roll < 0.60 {
            // Ball Winner: tackling, aggression, marking
            weights[SK_TACKLING] += 1.5;
            weights[SK_MARKING] += 1.2;
            weights[SK_AGGRESSION] += 1.0;
            weights[SK_STRENGTH] += 0.8;
            weights[SK_POSITIONING] += 0.5;
            weights[SK_TECHNIQUE] -= 0.8;
            weights[SK_VISION] -= 0.8;
            weights[SK_FLAIR] -= 0.8;
            weights[SK_DRIBBLING] -= 0.5;
        } else if roll < 0.80 {
            // Winger: pace, crossing, dribbling, flair
            weights[SK_PACE] += 1.5;
            weights[SK_CROSSING] += 1.2;
            weights[SK_DRIBBLING] += 1.0;
            weights[SK_ACCELERATION] += 0.8;
            weights[SK_FLAIR] += 0.8;
            weights[SK_TACKLING] -= 0.8;
            weights[SK_MARKING] -= 0.8;
            weights[SK_HEADING] -= 0.8;
            weights[SK_STRENGTH] -= 0.5;
        } else {
            // Mezzala: dribbling, movement, technique
            weights[SK_DRIBBLING] += 1.0;
            weights[SK_OFF_THE_BALL] += 0.8;
            weights[SK_TECHNIQUE] += 0.8;
            weights[SK_ACCELERATION] += 0.5;
            weights[SK_MARKING] -= 0.5;
            weights[SK_HEADING] -= 0.5;
        }
    }

    fn apply_striker_archetype(weights: &mut [f32; SKILL_COUNT], roll: f32) {
        if roll < 0.25 {
            // Poacher: clinical finisher, movement, composure
            weights[SK_FINISHING] += 1.5;
            weights[SK_OFF_THE_BALL] += 1.2;
            weights[SK_ANTICIPATION] += 0.8;
            weights[SK_COMPOSURE] += 0.8;
            weights[SK_DRIBBLING] -= 0.8;
            weights[SK_PASSING] -= 0.8;
            weights[SK_VISION] -= 0.8;
            weights[SK_LONG_SHOTS] -= 0.5;
        } else if roll < 0.45 {
            // Target Man: heading, strength, first touch
            weights[SK_HEADING] += 1.5;
            weights[SK_STRENGTH] += 1.5;
            weights[SK_FIRST_TOUCH] += 0.8;
            weights[SK_BRAVERY] += 0.8;
            weights[SK_PACE] -= 1.0;
            weights[SK_ACCELERATION] -= 0.8;
            weights[SK_DRIBBLING] -= 0.5;
            weights[SK_AGILITY] -= 0.5;
        } else if roll < 0.65 {
            // Speed Merchant: pace, acceleration, agility
            weights[SK_PACE] += 1.5;
            weights[SK_ACCELERATION] += 1.2;
            weights[SK_DRIBBLING] += 0.8;
            weights[SK_AGILITY] += 0.8;
            weights[SK_OFF_THE_BALL] += 0.5;
            weights[SK_HEADING] -= 0.8;
            weights[SK_STRENGTH] -= 0.8;
            weights[SK_LONG_SHOTS] -= 0.5;
        } else if roll < 0.85 {
            // Complete Forward: well-rounded, every skill useful
            weights[SK_TECHNIQUE] += 0.5;
            weights[SK_PASSING] += 0.5;
            weights[SK_VISION] += 0.5;
            weights[SK_DECISIONS] += 0.5;
            weights[SK_FIRST_TOUCH] += 0.5;
            weights[SK_HEADING] += 0.3;
        } else {
            // Deep-Lying Forward: link-up play, creativity
            weights[SK_FIRST_TOUCH] += 1.2;
            weights[SK_PASSING] += 1.0;
            weights[SK_VISION] += 1.0;
            weights[SK_TECHNIQUE] += 0.8;
            weights[SK_FINISHING] -= 0.5;
            weights[SK_OFF_THE_BALL] -= 0.5;
            weights[SK_HEADING] -= 0.8;
            weights[SK_PACE] -= 0.3;
        }
    }
}

/// Which broad group a skill index belongs to: 0=technical, 1=mental, 2=physical
impl PlayerGenerator {
    fn skill_group(idx: usize) -> usize {
        if idx < 14 {
            0
        } else if idx < 28 {
            1
        } else {
            2
        }
    }
}

/// Subtle per-skill peak timing modifier within a group.
/// Range: 0.92 to 1.05 (fine-tuning, not a major multiplier).
impl PlayerGenerator {
    fn age_curve(skill_idx: usize, age: u32) -> f32 {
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
            0.92 + (1.0 - 0.92) * t
        } else if age <= peak_end {
            1.03
        } else {
            let t = ((age_f - peak_end as f32) / (40.0 - peak_end as f32)).clamp(0.0, 1.0);
            1.03 + (0.92 - 1.03) * t
        }
    }
}

/// Age-based maximum skill cap.
/// Young players cannot reach elite skill levels regardless of talent — they
/// need years of training and match experience.
impl PlayerGenerator {
    fn age_skill_cap(age: u32) -> f32 {
        // Even wonderkids rarely exceed 16-17 at age 20.
        // Only fully mature players (25+) can reach 20 in any attribute.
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

impl PlayerGenerator {
    fn apply_affinities(skills: &mut [f32; SKILL_COUNT]) {
        if skills[SK_PASSING] > 12.0 {
            let bonus = (skills[SK_PASSING] - 12.0) * 0.12;
            skills[SK_VISION] += bonus;
            skills[SK_FIRST_TOUCH] += bonus;
        }
        if skills[SK_AGGRESSION] > 12.0 {
            let bonus = (skills[SK_AGGRESSION] - 12.0) * 0.10;
            skills[SK_BRAVERY] += bonus;
            skills[SK_COMPOSURE] -= bonus * 0.5;
        }
        if skills[SK_PACE] > 12.0 {
            let bonus = (skills[SK_PACE] - 12.0) * 0.12;
            skills[SK_ACCELERATION] += bonus;
        }
        if skills[SK_FINISHING] > 12.0 {
            let bonus = (skills[SK_FINISHING] - 12.0) * 0.08;
            skills[SK_COMPOSURE] += bonus;
            skills[SK_ANTICIPATION] += bonus;
        }
        if skills[SK_DRIBBLING] > 12.0 {
            let bonus = (skills[SK_DRIBBLING] - 12.0) * 0.10;
            skills[SK_FLAIR] += bonus;
            skills[SK_AGILITY] += bonus;
        }
        if skills[SK_LEADERSHIP] > 12.0 {
            let bonus = (skills[SK_LEADERSHIP] - 12.0) * 0.08;
            skills[SK_DETERMINATION] += bonus;
            skills[SK_TEAMWORK] += bonus;
        }
    }
}

/// Pick a few random skills per group to spike up and a few to dip down,
/// so that even flat low-level profiles have visible individual variation.
impl PlayerGenerator {
    fn apply_talent_spikes(skills: &mut [f32; SKILL_COUNT], mean_skill: f32) {
        // Spike magnitude scales with base level — low-ability players get
        // proportionally larger spikes so the differences survive integer rounding
        let spike_up = (1.5 + (10.0 - mean_skill).max(0.0) * 0.2).min(4.0);
        let spike_down = spike_up * 0.6;

        // (group_start, group_end, spikes_up, spikes_down)
        let groups: [(usize, usize, usize, usize); 3] = [
            (0, 14, 2, 2),                  // Technical: 14 skills, 2 up / 2 down
            (14, 28, 3, 2),                 // Mental: 14 skills, 3 up / 2 down
            (28, SK_MATCH_READINESS, 2, 1), // Physical: 8 skills, 2 up / 1 down
        ];

        for &(start, end, n_up, n_down) in &groups {
            let len = end - start;

            // Pick random indices within the group
            let mut indices: Vec<usize> = (start..end).collect();

            // Fisher-Yates shuffle
            for i in (1..len).rev() {
                let j = (RandomEngine::gen_f32() * (i + 1) as f32) as usize % (i + 1);
                indices.swap(i, j);
            }

            // First n_up get boosted
            for &idx in indices.iter().take(n_up) {
                skills[idx] += spike_up * (0.7 + RandomEngine::gen_f32() * 0.6);
            }

            // Next n_down get reduced
            for &idx in indices.iter().skip(n_up).take(n_down) {
                skills[idx] -= spike_down * (0.5 + RandomEngine::gen_f32() * 0.5);
            }
        }
    }
}

impl PlayerGenerator {
    fn skills_from_array(arr: &[f32; SKILL_COUNT]) -> PlayerSkills {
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

/// Generate GK-specific skills from the PA budget.
/// Role archetypes: Shot Stopper, Sweeper Keeper, Commanding, All-Rounder
impl PlayerGenerator {
    fn generate_gk_skills(pa_final: f32, age: u32, roll: f32) -> Goalkeeping {
        use crate::Goalkeeping;

        // The curve the development ceilings read, at the middle of his year.
        let maturity = SkillMaturation::ratio(age as f32 + 0.5, MaturationGroup::Goalkeeping);
        let gk_mean = pa_final * maturity;
        let spread = (pa_final * 0.45).max(2.0);
        let noise = 1.5;

        let w: [f32; 13] = if roll < 0.35 {
            // Shot Stopper
            [
                0.9, 0.9, 0.8, 0.4, 0.6, 1.6, 0.7, 1.3, 0.6, 1.1, 1.7, 0.8, 0.7,
            ]
        } else if roll < 0.60 {
            // Sweeper Keeper
            [
                0.8, 1.0, 1.0, 1.2, 1.5, 1.1, 1.3, 1.2, 1.4, 0.7, 1.1, 1.5, 1.2,
            ]
        } else if roll < 0.85 {
            // Commanding
            [
                1.6, 1.5, 1.4, 0.5, 0.7, 1.2, 0.9, 1.0, 0.7, 1.3, 1.1, 0.9, 0.8,
            ]
        } else {
            // All-Rounder
            [
                1.0, 1.0, 1.0, 0.7, 1.0, 1.2, 1.0, 1.1, 0.9, 0.9, 1.2, 1.0, 0.9,
            ]
        };

        let mut gk = [0.0f32; 13];
        for i in 0..13 {
            let pos_mean = gk_mean + (w[i] - 1.0) * spread;
            gk[i] = (pos_mean + PlayerGenerator::random_normal() * noise).clamp(1.0, 20.0);
        }

        let core_floor = (pa_final * 0.45).clamp(3.0, 10.0);
        let general_floor = (pa_final * 0.25).clamp(2.0, 7.0);
        gk[5] = gk[5].max(core_floor); // handling
        gk[10] = gk[10].max(core_floor); // reflexes
        gk[7] = gk[7].max(core_floor); // one_on_ones
        for v in gk.iter_mut() {
            *v = v.max(general_floor).clamp(1.0, 20.0);
        }

        Goalkeeping {
            aerial_reach: gk[0],
            command_of_area: gk[1],
            communication: gk[2],
            eccentricity: gk[3],
            first_touch: gk[4],
            handling: gk[5],
            kicking: gk[6],
            one_on_ones: gk[7],
            passing: gk[8],
            punching: gk[9],
            reflexes: gk[10],
            rushing_out: gk[11],
            throwing: gk[12],
        }
    }
}

/// Inputs to youth-player generation. The academy realism overhaul moved
/// from facility-only positional parameters to a single context so callers
/// can express *why* a player should turn out a certain way: the club's
/// reputation, the league's prestige, the country's football ecosystem,
/// pathway prestige, coaching, and physical facility ratings all contribute.
///
/// All `_score` fields are normalised to 0.0..1.0 so the generator math
/// stays in one continuous space — no special-cased "if elite" branches.
#[derive(Debug, Clone, Copy)]
pub struct AcademyGenerationContext {
    /// Academy facility rating, 1..20 (matches `FacilityLevel::to_rating`).
    pub academy_level: u8,
    /// Youth-team facilities (0..1). Drives starting CA / day-to-day
    /// coaching environment.
    pub youth_facility_quality: f32,
    /// Academy programme quality (0..1). Drives PA ceiling.
    pub academy_quality: f32,
    /// Recruitment network reach (0..1). Drives gem chance and the size of
    /// the candidate pool, *not* the average elite output.
    pub recruitment_quality: f32,
    /// Best `working_with_youngsters` on staff (0..1). Modest PA bonus.
    pub youth_coaching_quality: f32,
    /// Main team's blended reputation (0..1) — Real Madrid = ~0.95,
    /// regional minnow = ~0.05.
    pub club_reputation_score: f32,
    /// League reputation (0..1) — top-flight Premier League ≈ 0.95,
    /// fourth tier ≈ 0.15.
    pub league_reputation_score: f32,
    /// Country football ecosystem (0..1) — Brazil/Spain ~0.95,
    /// micro-nations ~0.05.
    pub country_reputation_score: f32,
    /// Internal academy pathway prestige (0..1) — lifts when the pathway
    /// keeps producing graduates, drops when it stalls.
    pub pathway_reputation_score: f32,
}

impl AcademyGenerationContext {
    /// Average-quality fallback. Used by tests and any caller that doesn't
    /// know the surrounding club state.
    pub fn average() -> Self {
        AcademyGenerationContext {
            academy_level: 7,
            youth_facility_quality: 0.35,
            academy_quality: 0.35,
            recruitment_quality: 0.35,
            youth_coaching_quality: 0.35,
            club_reputation_score: 0.30,
            league_reputation_score: 0.30,
            country_reputation_score: 0.30,
            pathway_reputation_score: 0.45,
        }
    }

    /// Build from raw 0..10000 reputation values + 0..1 facility/staff
    /// multipliers. Both the in-game academy intake and the initial U18/U19
    /// world generation funnel through here.
    #[allow(clippy::too_many_arguments)]
    pub fn from_components(
        academy_level: u8,
        youth_facility_quality: f32,
        academy_quality: f32,
        recruitment_quality: f32,
        youth_coaching_quality: f32,
        main_team_reputation: u16,
        league_reputation: u16,
        country_reputation: u16,
        pathway_reputation: u8,
    ) -> Self {
        AcademyGenerationContext {
            academy_level,
            youth_facility_quality: youth_facility_quality.clamp(0.0, 1.0),
            academy_quality: academy_quality.clamp(0.0, 1.0),
            recruitment_quality: recruitment_quality.clamp(0.0, 1.0),
            youth_coaching_quality: youth_coaching_quality.clamp(0.0, 1.0),
            club_reputation_score: (main_team_reputation as f32 / 10000.0).clamp(0.0, 1.0),
            league_reputation_score: (league_reputation as f32 / 10000.0).clamp(0.0, 1.0),
            country_reputation_score: (country_reputation as f32 / 10000.0).clamp(0.0, 1.0),
            pathway_reputation_score: (pathway_reputation as f32 / 100.0).clamp(0.0, 1.0),
        }
    }

    /// Combined-potential score (0..1). Single continuous signal that
    /// drives PA ceiling and gem rolls. Kept for backwards compatibility
    /// with existing callers; new academy generation uses
    /// `ecosystem_score`.
    pub fn combined_potential_score(&self) -> f32 {
        self.ecosystem_score()
    }

    /// Ecosystem score (0..1). The signal that drives the PA ceiling.
    ///
    ///   0.18 * club  + 0.12 * league + 0.14 * country
    /// + 0.22 * academy_quality + 0.14 * recruitment + 0.12 * youth_coaching
    /// + 0.08 * pathway
    ///
    /// vs the older `combined_potential_score` weights, this gives
    /// country reputation a slightly bigger role (the football-ecosystem
    /// signal) and folds in recruitment quality so a great scouting
    /// network can lift the right tail without inflating every player.
    pub fn ecosystem_score(&self) -> f32 {
        let s = 0.18 * self.club_reputation_score
            + 0.12 * self.league_reputation_score
            + 0.14 * self.country_reputation_score
            + 0.22 * self.academy_quality
            + 0.14 * self.recruitment_quality
            + 0.12 * self.youth_coaching_quality
            + 0.08 * self.pathway_reputation_score;
        s.clamp(0.0, 1.0)
    }

    /// CA floor score (0..1). Drives the *floor* — the realistic CA an
    /// outfield prospect lands at before talent rolls. Matches the
    /// `academy_tier`/`academy_tier_norm` helpers in the academy module.
    pub fn ca_floor_score(&self) -> f32 {
        let lvl = self.academy_level.clamp(1, 20) as u16;
        let tier = (lvl.div_ceil(2) as u8).clamp(1, 10) as f32;
        let tier_norm = tier / 10.0;

        let s = 0.30 * self.youth_facility_quality
            + 0.25 * self.youth_coaching_quality
            + 0.20 * self.academy_quality
            + 0.15 * tier_norm
            + 0.10 * self.pathway_reputation_score;
        s.clamp(0.0, 1.0)
    }
}

/// Per-intake state passed across one annual academy class. Lets the
/// generator dampen successive elite rolls so that even a top academy
/// rarely ships three world-class prospects in the same year.
#[derive(Debug, Default, Clone, Copy)]
pub struct AcademyIntakeState {
    /// Players in this intake with PA >= 160.
    pub elite_seen: u8,
    /// Players in this intake with PA >= 180.
    pub world_class_seen: u8,
}

impl AcademyIntakeState {
    pub fn new() -> Self {
        AcademyIntakeState::default()
    }

    /// Multiplier applied to gem chance / prodigy odds for the next pick.
    /// Each elite already in the bag halves the next attempt; each
    /// world-class one halves it again. Multiplicative so the effect
    /// compounds inside a single intake.
    pub fn elite_damping_factor(&self) -> f32 {
        let elite = self.elite_seen as f32;
        let wc = self.world_class_seen as f32;
        (0.5_f32.powf(elite) * 0.5_f32.powf(wc)).max(0.05)
    }

    pub fn record(&mut self, pa: u8) {
        if pa >= 180 {
            self.world_class_seen = self.world_class_seen.saturating_add(1);
        } else if pa >= 160 {
            self.elite_seen = self.elite_seen.saturating_add(1);
        }
    }
}

/// Everything an assembled generated player needs, read once.
struct GeneratedPlayerProfile<'a> {
    country_id: u32,
    country_code: &'a str,
    now: NaiveDate,
    full_name: FullName,
    birth_date: NaiveDate,
    skills: PlayerSkills,
    current_ability: u8,
    potential_ability: u8,
    positions: PlayerPositions,
    preferred_foot: PlayerPreferredFoot,
    foots: PlayerFoots,
    rep_factor: f32,
    contract: PlayerClubContract,
}

pub struct PlayerGenerator;

impl PlayerGenerator {
    pub fn generate(
        country_id: u32,
        now: NaiveDate,
        position: PlayerPositionType,
        level: u8,
        people_names: &PeopleNameGeneratorData,
    ) -> Player {
        let mut ctx = AcademyGenerationContext::average();
        ctx.academy_level = level;
        Self::generate_with_context(
            country_id,
            "",
            now,
            position,
            people_names,
            &ctx,
            14,
            14,
            None,
        )
    }

    /// Reputation-aware academy intake. The single entry point for both the
    /// in-game academy (`ClubAcademy::produce_youth_players`) and the
    /// world-init U18/U19 generator. `intake_state` is `Some` when callers
    /// want elite-cluster damping across one annual class; `None` for
    /// one-off generation.
    pub fn generate_with_context(
        country_id: u32,
        country_code: &str,
        now: NaiveDate,
        position: PlayerPositionType,
        people_names: &PeopleNameGeneratorData,
        gen_ctx: &AcademyGenerationContext,
        min_age: i32,
        max_age: i32,
        intake_state: Option<&mut AcademyIntakeState>,
    ) -> Player {
        let (year, month, day) = Self::generated_birth_date(now, min_age, max_age);
        let age = (now.year() as u32).saturating_sub(year);
        let (potential_ability, rep_factor) = Self::roll_potential_ability(gen_ctx, intake_state);
        let skills = Self::generate_skills(position, age, rep_factor, potential_ability);
        let current_ability = skills.calculate_ability_for_position(position);
        let positions = Self::generate_positions(position, potential_ability);
        let full_name = Self::generate_full_name(people_names);
        let (preferred_foot, foots) = Self::generate_foots();
        let birth_date = NaiveDate::from_ymd_opt(year as i32, month, day).unwrap();
        let contract = Self::generate_youth_contract(now, rep_factor);

        Self::assemble_player(GeneratedPlayerProfile {
            country_id,
            country_code,
            now,
            full_name,
            birth_date,
            skills,
            current_ability,
            potential_ability,
            positions,
            preferred_foot,
            foots,
            rep_factor,
            contract,
        })
    }

    /// Birth date for a new player. When the caller pins a single age the
    /// date is chosen to round exactly to it under `DateUtils::age`; other
    /// ranges draw a plausible year inside the requested span.
    fn generated_birth_date(now: NaiveDate, min_age: i32, max_age: i32) -> (u32, u32, u32) {
        // When the caller pins to a single age (e.g. annual academy
        // intake at age 14), pick a birth date that guaranteed-rounds
        // to that exact age under `DateUtils::age`'s days-based math.
        // Otherwise the random month/day can land *after* `now`'s
        // month/day in the same calendar year and produce an off-by-one
        // (a "14-year-old" generated in May would actually read 13).
        if min_age == max_age && min_age >= 0 {
            let bd = PlayerGenerator::exact_age_birth_date(now, min_age as u8);
            (bd.year() as u32, bd.month(), bd.day())
        } else {
            let y = IntegerUtils::random(now.year() - max_age, now.year() - min_age) as u32;
            let m = IntegerUtils::random(1, 12) as u32;
            let d = IntegerUtils::random(1, 28) as u32;
            (y, m, d)
        }
    }

    /// Roll the biological ceiling and the CA floor/reputation factor the
    /// rest of the generator reads.
    fn roll_potential_ability(
        gen_ctx: &AcademyGenerationContext,
        intake_state: Option<&mut AcademyIntakeState>,
    ) -> (u8, f32) {
        let _level = gen_ctx.academy_level;
        let academy_quality = gen_ctx.academy_quality;
        let recruitment_quality = gen_ctx.recruitment_quality;
        let country_rep = gen_ctx.country_reputation_score;
        let pathway_rep = gen_ctx.pathway_reputation_score;

        // Ecosystem score — single continuous 0..1 driver of the PA
        // ceiling. Replaces the older `combined_potential_score` weights
        // with a recruitment-aware blend so a great scouting network can
        // lift the right tail directly.
        let cps = gen_ctx.ecosystem_score();

        // Per-intake elite-cluster damping: each prior elite (PA>=160)
        // hit in the same intake squeezes the next one's gem/talent rolls,
        // so a single class doesn't accidentally graduate three world-class
        // youngsters at once.
        let elite_damping = intake_state
            .as_ref()
            .map(|s| s.elite_damping_factor())
            .unwrap_or(1.0);

        // CA floor — physical facilities + youth coaching + tier
        // dominate. Reputation contributes only modestly. A small club
        // with great facilities still produces a competent CA player.
        let ca_floor = gen_ctx.ca_floor_score();
        let raw_ca = 18.0 + ca_floor.powf(1.10) * 82.0; // 18..100
        // Express the floor as a 0..1 reputation factor so the downstream
        // affinity/skill code that reads `rep_factor` keeps working.
        let rep_factor = (raw_ca / 200.0).clamp(0.01, 0.55);

        // Gem chance: recruitment widens the candidate pool, but elite
        // candidates only show up where reputation can attract them.
        let gem_chance = (0.0015
            + 0.0100 * recruitment_quality
            + 0.0080 * academy_quality
            + 0.0060 * country_rep
            + 0.0040 * pathway_rep)
            * elite_damping;
        let is_gem = RandomEngine::gen_f32() < gem_chance;

        // PA ceiling — single continuous curve of `ecosystem_score`.
        // Roughly 95..185 before any prodigy roll. Adds normal noise
        // around the curve so neighbour clubs differentiate.
        let mut academy_pa_cap = (95.0 + cps.powf(1.18) * 90.0) as i32; // ~95..185
        let pa_noise = PlayerGenerator::random_normal() * 5.0;
        academy_pa_cap = (academy_pa_cap as f32 + pa_noise).clamp(90.0, 188.0) as i32;

        // Rare prodigy: gates beyond the standard cap. Bands are tighter
        // than before so the upper tail is anchored on the ecosystem.
        let prodigy_roll = RandomEngine::gen_f32() / elite_damping.max(1e-3);
        if prodigy_roll < 0.000015 && cps >= 0.76 {
            // Generational, only at the most well-resourced clubs.
            academy_pa_cap = academy_pa_cap.max(IntegerUtils::random(195, 200));
        } else if prodigy_roll < 0.00008 && cps >= 0.58 {
            // World-class — credible top-flight or strong second-flight.
            academy_pa_cap = academy_pa_cap.max(IntegerUtils::random(180, 195));
        } else if prodigy_roll < 0.00030 && cps >= 0.40 {
            // Elite — mid-table top-flight or above.
            academy_pa_cap = academy_pa_cap.max(IntegerUtils::random(165, 180));
        } else if prodigy_roll < 0.0012 {
            // Very high potential — open to any club, including small
            // ones. Even a Norwich or Brentford can occasionally turn up
            // a future star.
            academy_pa_cap = academy_pa_cap.max(IntegerUtils::random(145, 165));
        }

        // PA base anchored on raw CA so we don't fight the age reduction.
        let pa_base = raw_ca as i32;

        let potential_ability = if is_gem {
            let gem_min = (pa_base + 10).min(academy_pa_cap - 10).max(pa_base);
            let gem_max = (academy_pa_cap as f32 * (0.85 + cps * 0.15)) as i32;
            IntegerUtils::random(gem_min, gem_max.clamp(gem_min, 200)).min(200) as u8
        } else {
            // Talent factor max climbs with CPS so top academies regularly
            // graduate the high-PA bands without needing a gem roll. CPS=0
            // tops out at ~0.85, CPS=1 at ~1.50.
            let talent_roll = RandomEngine::gen_f32();
            let talent_max = 0.85 + cps * 0.65;
            let talent_factor = 0.35 + talent_roll.powi(2) * (talent_max - 0.35);
            let jittered_base = (raw_ca * talent_factor) as i32;

            // Headroom: bigger at well-resourced clubs (academy programme
            // + reputation pull) so the right-tail still has reach.
            let base_headroom = 8.0 + academy_quality * 28.0 + cps * 12.0; // ~9..48
            let headroom = (base_headroom * (0.70 + academy_quality * 0.30)) as i32;
            let raw_pa = jittered_base + IntegerUtils::random(0, headroom.max(5));
            raw_pa.max(20).min(academy_pa_cap).min(200) as u8
        };

        if let Some(state) = intake_state {
            state.record(potential_ability);
        }

        (potential_ability, rep_factor)
    }

    fn generate_full_name(people_names: &PeopleNameGeneratorData) -> FullName {
        // Generate name from country data
        {
            let first = if people_names.first_names.is_empty() {
                String::from("Player")
            } else {
                people_names.first_names
                    [IntegerUtils::random(0, people_names.first_names.len() as i32 - 1) as usize]
                    .clone()
            };
            let last = if people_names.last_names.is_empty() {
                format!("{}", IntegerUtils::random(1, 99999))
            } else {
                people_names.last_names
                    [IntegerUtils::random(0, people_names.last_names.len() as i32 - 1) as usize]
                    .clone()
            };

            if !people_names.nicknames.is_empty() && IntegerUtils::random(0, 9) == 0 {
                let nick = &people_names.nicknames
                    [IntegerUtils::random(0, people_names.nicknames.len() as i32 - 1) as usize];
                FullName::with_nickname(first, last, nick.clone())
            } else {
                FullName::new(first, last)
            }
        }
    }

    fn generate_foots() -> (PlayerPreferredFoot, PlayerFoots) {
        let preferred_foot = match IntegerUtils::random(0, 10) {
            0 => PlayerPreferredFoot::Both,
            1..=3 => PlayerPreferredFoot::Left,
            _ => PlayerPreferredFoot::Right,
        };
        // Natural foot is fully owned; the weak foot varies per player.
        let foots = match preferred_foot {
            PlayerPreferredFoot::Left => PlayerFoots::new(100, IntegerUtils::random(25, 61) as u8),
            PlayerPreferredFoot::Right => PlayerFoots::new(IntegerUtils::random(25, 61) as u8, 100),
            PlayerPreferredFoot::Both => PlayerFoots::new(
                IntegerUtils::random(85, 101) as u8,
                IntegerUtils::random(85, 101) as u8,
            ),
        };

        (preferred_foot, foots)
    }

    fn generate_youth_contract(now: NaiveDate, rep_factor: f32) -> PlayerClubContract {
        // Youth contract
        let expiration =
            NaiveDate::from_ymd_opt(now.year() + IntegerUtils::random(2, 4), 6, 30).unwrap();
        let salary = 500 + (rep_factor * 5000.0) as u32;
        PlayerClubContract::new_youth(salary, expiration)
    }

    fn assemble_player(profile: GeneratedPlayerProfile<'_>) -> Player {
        let GeneratedPlayerProfile {
            country_id,
            country_code,
            now,
            full_name,
            birth_date,
            skills,
            current_ability,
            potential_ability,
            positions,
            preferred_foot,
            foots,
            rep_factor,
            contract,
        } = profile;

        let mut player = Player {
            id: PlayerIdSequence::next(),
            full_name,
            birth_date,
            country_id,
            nationality_continent_id: None,
            nationality_region: None,
            home_pull: HomePull::default(),
            behaviour: PersonBehaviour {
                state: PersonBehaviourState::Normal,
            },
            attributes: PersonAttributes::default(),
            happiness: PlayerHappiness::new(),
            statuses: PlayerStatus { statuses: vec![] },
            skills,
            contract: Some(contract),
            contract_loan: None,
            positions,
            preferred_foot,
            foots,
            player_attributes: PlayerAttributes::default(),
            mailbox: PlayerMailbox::new(),
            training: PlayerTraining::new(),
            training_history: PlayerTrainingHistory::new(),
            relations: Relations::new(),
            statistics: PlayerStatistics::default(),
            friendly_statistics: PlayerStatistics::default(),
            international_statistics: Vec::new(),
            friendly_source_slug: None,
            cup_statistics: PlayerStatistics::default(),
            cup_statistics_by_competition: Vec::new(),
            statistics_history: PlayerStatisticsHistory::new(),
            decision_history: PlayerDecisionHistory::new(),
            mind: PlayerMind::new(),
            individual_training: None,
            languages: Vec::new(),
            last_transfer_date: None,
            plan: None,
            favorite_clubs: Vec::new(),
            sold_from: None,
            sell_on_obligations: Vec::new(),
            traits: Vec::new(), // academy youth start with no traits; grow via training
            is_force_match_selection: false,
            rapport: PlayerRapport::new(),
            promises: Vec::new(),
            interactions: ManagerInteractionLog::new(),
            pending_signing: None,
            matchday_assignment: None,
            generated: true,
            retired: false,
            international_retired: false,
            load: PlayerLoad::new(),
            development: PlayerDevelopment::default(),
            pending_contract_ask: None,
            pending_pre_contract: None,
            last_intl_caps_paid: 0,
            free_agent_state: None,
            availability_market: None,
            squad_social_view: None,
            squad_standing_view: None,
            transfer_request_reasons: Vec::new(),
            transfer_request: Default::default(),
            big_stage_inclination: 0.0,
            // Academy youth (~age 14) have not made a senior appearance yet —
            // their genuine debut fires later when they break into the seniors.
            made_senior_debut: false,
            awards_count: Default::default(),
            release_reason: None,
        };
        player.attributes = Self::generate_person_attributes();
        player.player_attributes =
            Self::generate_player_attributes(rep_factor, current_ability, potential_ability);
        player.languages = Self::generate_languages(country_code);
        player.begin_development(now);
        player
    }

    fn generate_person_attributes() -> PersonAttributes {
        PersonAttributes {
            adaptability: RandomEngine::gen_f32() * 20.0,
            ambition: RandomEngine::gen_f32() * 20.0,
            controversy: RandomEngine::gen_f32() * 10.0,
            loyalty: RandomEngine::gen_f32() * 20.0,
            pressure: RandomEngine::gen_f32() * 20.0,
            professionalism: RandomEngine::gen_f32() * 20.0,
            sportsmanship: RandomEngine::gen_f32() * 20.0,
            temperament: RandomEngine::gen_f32() * 20.0,
            consistency: 4.0 + RandomEngine::gen_f32() * 14.0,
            important_matches: 4.0 + RandomEngine::gen_f32() * 14.0,
            dirtiness: RandomEngine::gen_f32() * 20.0,
        }
    }

    fn generate_player_attributes(
        rep_factor: f32,
        current_ability: u8,
        potential_ability: u8,
    ) -> PlayerAttributes {
        PlayerAttributes {
            is_banned: false,
            is_injured: false,
            condition: IntegerUtils::random(7500, 9000) as i16,
            fitness: IntegerUtils::random(5000, 8000) as i16,
            jadedness: 0,
            weight: IntegerUtils::random(55, 85) as u8,
            height: IntegerUtils::random(160, 200) as u8,
            value: 0,
            current_reputation: (rep_factor * 500.0) as i16,
            home_reputation: (rep_factor * 800.0) as i16,
            world_reputation: (rep_factor * 200.0) as i16,
            current_ability,
            // No mark yet: a baseline is laid on the first development
            // tick, so nobody is reported as having improved before a
            // full window has actually passed under one.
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

    fn generate_languages(country_code: &str) -> Vec<PlayerLanguage> {
        let languages: Vec<PlayerLanguage> = Language::from_country_code(country_code)
            .iter()
            .copied()
            .map(PlayerLanguage::native)
            .collect();
        languages
    }

    /// Per-player group bias: randomly tilts the balance between technical, mental, physical.
    /// Two players with the same CA and position will have different group emphasis.
    /// E.g. one striker might be "technical but physically weak", another "strong but clumsy".
    fn apply_group_bias(skills: &mut [f32; SKILL_COUNT]) {
        // Random multiplier per group: 0.85 to 1.15
        let tech_bias = 0.85 + RandomEngine::gen_f32() * 0.30;
        let mental_bias = 0.85 + RandomEngine::gen_f32() * 0.30;
        let phys_bias = 0.80 + RandomEngine::gen_f32() * 0.40;

        for skill in &mut skills[0..14] {
            *skill *= tech_bias;
        }
        for skill in &mut skills[14..28] {
            *skill *= mental_bias;
        }
        for skill in &mut skills[28..SK_MATCH_READINESS] {
            *skill *= phys_bias;
        }
    }

    /// Apply personal strengths and weaknesses: gives every player a recognizable identity.
    /// Picks 2-4 skills to boost (+2 to +5) and 2-4 to weaken (−2 to −4).
    /// Strength candidates are biased toward high-weight skills (role-appropriate).
    /// Weakness candidates are biased toward low-weight skills (role-inappropriate).
    fn apply_strengths_weaknesses(skills: &mut [f32; SKILL_COUNT], weights: &[f32; SKILL_COUNT]) {
        let distributable = SK_MATCH_READINESS; // 36 real skills

        // Build sorted indices by weight for biased selection
        let mut indices: Vec<usize> = (0..distributable).collect();

        // Shuffle with Fisher-Yates for randomness
        for i in (1..distributable).rev() {
            let j = (RandomEngine::gen_f32() * (i + 1) as f32) as usize % (i + 1);
            indices.swap(i, j);
        }

        // Sort first half by weight descending (strength candidates)
        // Sort second half by weight ascending (weakness candidates)
        let mid = distributable / 2;
        indices[..mid].sort_by(|&a, &b| {
            weights[b]
                .partial_cmp(&weights[a])
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        indices[mid..].sort_by(|&a, &b| {
            weights[a]
                .partial_cmp(&weights[b])
                .unwrap_or(std::cmp::Ordering::Equal)
        });

        let n_strengths = 2 + (RandomEngine::gen_f32() * 3.0) as usize; // 2-4
        let n_weaknesses = 2 + (RandomEngine::gen_f32() * 3.0) as usize; // 2-4

        // Strengths: pick from the first half (biased toward high-weight skills)
        for &idx in indices[..n_strengths].iter() {
            let boost = 2.0 + RandomEngine::gen_f32() * 3.0; // +2 to +5
            skills[idx] += boost;
        }

        // Weaknesses: pick from the second half (biased toward low-weight skills)
        // Don't overlap with strengths
        let mut weakness_count = 0;
        for &idx in indices[mid..].iter() {
            if weakness_count >= n_weaknesses {
                break;
            }
            // Skip if this was already a strength
            if indices[..n_strengths].contains(&idx) {
                continue;
            }
            let penalty = 2.0 + RandomEngine::gen_f32() * 2.0; // −2 to −4
            skills[idx] -= penalty;
            weakness_count += 1;
        }
    }

    /// Map one generator skill slot onto its maturation family. The
    /// generator and the development tick index skills differently (37
    /// slots vs 50), so they share the CURVE via [`SkillMaturation`]
    /// rather than a layout — this is the generator's half of that
    /// bridge.
    ///
    /// The explosive split sits inside the physical group: speed, leap
    /// and balance are close to finished in the late teens while strength
    /// and stamina still need years, which is why a quick
    /// seventeen-year-old is quick and a strong one is rare.
    fn maturation_group(idx: usize) -> MaturationGroup {
        match PlayerGenerator::skill_group(idx) {
            0 => MaturationGroup::Technical,
            1 => MaturationGroup::Mental,
            _ => match idx {
                SK_ACCELERATION | SK_AGILITY | SK_BALANCE | SK_JUMPING | SK_NATURAL_FITNESS
                | SK_PACE => MaturationGroup::Explosive,
                _ => MaturationGroup::Physical,
            },
        }
    }

    /// Academy skill generation from PA and age-dependent maturity.
    ///
    /// PA maps to a "fully developed" skill level. Position weights create
    /// differentiation via ADDITIVE spread so even low-PA youth have clear
    /// strengths/weaknesses (a young GK has high positioning, low finishing).
    ///
    /// Pipeline:
    ///   1. PA → pa_final (1-20 scale target)
    ///   2. Per-group age ratios (tech/mental/physical develop at different rates)
    ///   3. Additive position spread from group mean
    ///   4. Per-skill noise and age curve
    ///   5. Cohesion, floors, affinities, talent spikes
    ///   6. Clamp to [1, age_cap]
    fn generate_skills(
        position: PlayerPositionType,
        age: u32,
        rep_factor: f32,
        potential_ability: u8,
    ) -> PlayerSkills {
        let pa_final = PlayerSkills::ability_skill_level(potential_ability);
        // Position spread: how much key/weak skills deviate from group mean.
        // Ensures differentiation at ALL ability levels including youth:
        // This shapes strengths; the final weighted CA is bounded by PA.
        let spread = (pa_final * 0.5).max(2.5);

        let (pos_w, archetype_roll) = Self::position_weights(position);
        let mut skills = Self::roll_base_skills(age, rep_factor, pa_final, spread, &pos_w);

        Self::apply_skill_cohesion(&mut skills);
        // Match readiness default
        skills[SK_MATCH_READINESS] = 10.0 + RandomEngine::gen_f32() * 5.0;

        // Per-player group bias for variety
        Self::apply_group_bias(&mut skills);

        // Personal strengths & weaknesses
        Self::apply_strengths_weaknesses(&mut skills, &pos_w);

        // Affinities (correlated skill boosts)
        Self::apply_affinities(&mut skills);

        // Talent spikes for extra individuality
        let distributable_count = SKILL_COUNT - 1;
        let avg_skill =
            skills[..distributable_count].iter().sum::<f32>() / distributable_count as f32;
        Self::apply_talent_spikes(&mut skills, avg_skill);

        Self::apply_skill_floors(&mut skills, &pos_w, pa_final, age);

        let mut result = Self::skills_from_array(&skills);

        // Generate GK-specific skills for goalkeepers
        if matches!(position, PlayerPositionType::Goalkeeper) {
            result.goalkeeping = Self::generate_gk_skills(pa_final, age, archetype_roll);
        }
        let cap = Self::age_skill_cap(age);
        result.clamp_attributes(cap);
        // Floors and talent spikes shape the profile, but must not silently
        // raise the sampled biological ceiling, especially at low PA.
        if result.calculate_ability_for_position(position) > potential_ability {
            result.fit_to_ability(position, potential_ability, cap, None);
        }

        result
    }

    fn position_weights(position: PlayerPositionType) -> ([f32; SKILL_COUNT], f32) {
        let mut pos_w = PositionWeights::for_position(position);
        let archetype_roll = RandomEngine::gen_f32();
        Self::apply_role_archetype(
            &mut pos_w,
            &PositionType::from_position(position),
            archetype_roll,
        );
        (pos_w, archetype_roll)
    }

    fn roll_base_skills(
        age: u32,
        rep_factor: f32,
        pa_final: f32,
        spread: f32,
        pos_w: &[f32; SKILL_COUNT],
    ) -> [f32; SKILL_COUNT] {
        // Noise per group — youth have more technical noise (raw talent variation)
        let base_noise = 1.5 + rep_factor * 1.0;
        let tech_noise = if age <= 18 {
            base_noise + 2.0
        } else {
            base_noise + 0.5
        };
        let mental_noise = base_noise * 0.5;
        let phys_noise = base_noise * 1.5;

        let mut skills = [0.0f32; SKILL_COUNT];

        for i in 0..SK_MATCH_READINESS {
            let noise = match Self::skill_group(i) {
                0 => tech_noise,
                1 => mental_noise,
                _ => phys_noise,
            };
            // Age-dependent maturity, per skill rather than per group: the
            // explosive attributes mature years before strength does, so a
            // quick teenager is quick while still being weak. The table
            // lives on `SkillMaturation` and the development tick's
            // per-skill ceiling reads the SAME curve — the two used to
            // disagree, and an academy player could be developed to a full
            // adult mind years before the generator would have built him
            // one.
            // Mid-year: a player "of this age" is half a year into it.
            let maturity = SkillMaturation::ratio(age as f32 + 0.5, Self::maturation_group(i));
            let group_mean = pa_final * maturity;

            // Additive position spread: key skills (w>1) get bonus, weak (w<1) get penalty
            let pos_mean = group_mean + (pos_w[i] - 1.0) * spread;
            let base = pos_mean + Self::random_normal() * noise;
            let raw = base * Self::age_curve(i, age);
            skills[i] = raw.clamp(1.0, 20.0);
        }
        skills
    }

    /// Mental cohesion pulls toward the group mean (mentality is unified);
    /// physical gets a lighter pull.
    fn apply_skill_cohesion(skills: &mut [f32; SKILL_COUNT]) {
        let m_avg: f32 = skills[14..28].iter().sum::<f32>() / 14.0;
        for skill in &mut skills[14..28] {
            *skill = *skill * 0.70 + m_avg * 0.30;
        }

        let p_count = (SK_MATCH_READINESS - 28) as f32;
        let p_avg: f32 = skills[28..SK_MATCH_READINESS].iter().sum::<f32>() / p_count;
        for skill in &mut skills[28..SK_MATCH_READINESS] {
            *skill = *skill * 0.85 + p_avg * 0.15;
        }
    }

    fn apply_skill_floors(
        skills: &mut [f32; SKILL_COUNT],
        pos_w: &[f32; SKILL_COUNT],
        pa_final: f32,
        age: u32,
    ) {
        // PA-based floors
        let key_floor = (pa_final * 0.40).clamp(1.0, 9.0);
        let universal_floor = (2.0 + pa_final * 0.2).clamp(4.0, 6.0);
        let physical_floor_base = (3.0 + pa_final * 0.35).clamp(6.0, 9.0);
        let trained_floor = (pa_final * 0.35 + 3.0).clamp(6.0, 9.0);
        let footballer_tech_floor = (pa_final * 0.30 + 2.0).clamp(4.0, 9.0);
        let cap = Self::age_skill_cap(age);

        for i in 0..SKILL_COUNT - 1 {
            if pos_w[i] >= 1.2 {
                skills[i] = skills[i].max(key_floor);
            }
            if Self::skill_group(i) == 2 {
                let jitter = (Self::random_normal() * 2.0).clamp(-2.0, 2.0);
                let floor = (physical_floor_base + jitter).max(4.0);
                skills[i] = skills[i].clamp(floor, cap);
            } else if Self::skill_group(i) == 0 && pos_w[i] >= 0.8 {
                let jitter = (Self::random_normal() * 1.5).clamp(-2.0, 2.0);
                let floor = (trained_floor + jitter).max(4.0);
                skills[i] = skills[i].clamp(floor, cap);
            } else if Self::skill_group(i) == 0 {
                let jitter = (Self::random_normal() * 1.0).clamp(-1.0, 1.0);
                let floor = (footballer_tech_floor + jitter).max(4.0);
                skills[i] = skills[i].clamp(floor, cap);
            } else {
                skills[i] = skills[i].clamp(universal_floor, cap);
            }
        }
    }

    /// Generate position profile. Primary position always 20.
    /// Higher PA → higher chance of having a secondary position.
    /// PA 60 → ~5%, PA 120 → ~15%, PA 160+ → ~30%
    ///
    /// DCL/DCR and MCL/MCR are formation slots, not primary positions.
    /// DC players automatically get DCL/DCR, MC players get MCL/MCR.
    /// Wide players have a chance of cross-side versatility (e.g. ML + MR).
    fn generate_positions(primary: PlayerPositionType, potential_ability: u8) -> PlayerPositions {
        let mut positions = vec![PlayerPosition {
            position: primary,
            level: 20,
        }];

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

        // ~40% chance of one natural adjacent position
        let adjacent = PlayerGenerator::natural_adjacent_positions(primary);
        if !adjacent.is_empty() && IntegerUtils::random(0, 99) < 40 {
            let pick = adjacent[IntegerUtils::random(0, adjacent.len() as i32 - 1) as usize];
            let level = IntegerUtils::random(14, 18) as u8;
            positions.push(PlayerPosition {
                position: pick,
                level,
            });
        }

        // Cross-side versatility: ~15% chance for wide players to play opposite flank.
        // These players (e.g. M L/R, D L/R) are more versatile and valuable.
        if let Some(opposite) = PlayerGenerator::cross_side_position(primary)
            && IntegerUtils::random(0, 99) < 15
            && !positions.iter().any(|p| p.position == opposite)
        {
            let level = IntegerUtils::random(12, 16) as u8;
            positions.push(PlayerPosition {
                position: opposite,
                level,
            });
        }

        // Higher PA → additional chance of a versatile position
        let pa = potential_ability as i32;
        let versatility_pct = (pa * pa / 800).min(35);
        if IntegerUtils::random(0, 99) < versatility_pct
            && let Some(extra) = PlayerGenerator::pick_extra_position(primary)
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
}

/// Natural adjacent positions that most players at a given position can also play.
impl PlayerGenerator {
    fn natural_adjacent_positions(primary: PlayerPositionType) -> Vec<PlayerPositionType> {
        match primary {
            PlayerPositionType::Goalkeeper => vec![],
            // DC: DCL/DCR are auto-added as formation slots; adjacent is DM
            PlayerPositionType::DefenderCenter => vec![PlayerPositionType::DefensiveMidfielder],
            // DCL/DCR kept for compatibility
            PlayerPositionType::DefenderCenterLeft => vec![
                PlayerPositionType::DefenderCenter,
                PlayerPositionType::DefenderLeft,
            ],
            PlayerPositionType::DefenderCenterRight => vec![
                PlayerPositionType::DefenderCenter,
                PlayerPositionType::DefenderRight,
            ],
            // Full-backs: DL ↔ WBL, DR ↔ WBR
            PlayerPositionType::DefenderLeft => vec![PlayerPositionType::WingbackLeft],
            PlayerPositionType::DefenderRight => vec![PlayerPositionType::WingbackRight],
            // MC: MCL/MCR are auto-added as formation slots; adjacent is DM or AMC
            PlayerPositionType::MidfielderCenter => {
                if IntegerUtils::random(0, 1) == 0 {
                    vec![PlayerPositionType::DefensiveMidfielder]
                } else {
                    vec![PlayerPositionType::AttackingMidfielderCenter]
                }
            }
            // MCL/MCR kept for compatibility
            PlayerPositionType::MidfielderCenterLeft => vec![
                PlayerPositionType::MidfielderCenter,
                PlayerPositionType::MidfielderLeft,
            ],
            PlayerPositionType::MidfielderCenterRight => vec![
                PlayerPositionType::MidfielderCenter,
                PlayerPositionType::MidfielderRight,
            ],
            // Wide midfielders: ML ↔ AML, MR ↔ AMR
            PlayerPositionType::MidfielderLeft => vec![PlayerPositionType::AttackingMidfielderLeft],
            PlayerPositionType::MidfielderRight => {
                vec![PlayerPositionType::AttackingMidfielderRight]
            }
            // Wingbacks: WBL ↔ DL, WBR ↔ DR
            PlayerPositionType::WingbackLeft => vec![PlayerPositionType::DefenderLeft],
            PlayerPositionType::WingbackRight => vec![PlayerPositionType::DefenderRight],
            // DM ↔ MC
            PlayerPositionType::DefensiveMidfielder => vec![PlayerPositionType::MidfielderCenter],
            // Attacking midfielders: AMC ↔ MC, AML ↔ ML, AMR ↔ MR
            PlayerPositionType::AttackingMidfielderCenter => {
                vec![PlayerPositionType::MidfielderCenter]
            }
            PlayerPositionType::AttackingMidfielderLeft => vec![PlayerPositionType::MidfielderLeft],
            PlayerPositionType::AttackingMidfielderRight => {
                vec![PlayerPositionType::MidfielderRight]
            }
            // Forwards: ST ↔ FC, FL ↔ AML, FR ↔ AMR
            PlayerPositionType::Striker => vec![PlayerPositionType::ForwardCenter],
            PlayerPositionType::ForwardCenter => vec![PlayerPositionType::Striker],
            PlayerPositionType::ForwardLeft => vec![PlayerPositionType::AttackingMidfielderLeft],
            PlayerPositionType::ForwardRight => vec![PlayerPositionType::AttackingMidfielderRight],
            _ => vec![],
        }
    }
}

/// Extra position for versatile players (beyond natural adjacent).
impl PlayerGenerator {
    fn pick_extra_position(primary: PlayerPositionType) -> Option<PlayerPositionType> {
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
}

/// Opposite-side position for cross-side versatility.
/// Players who can play both flanks (e.g. M L/R) are more versatile and valuable.
impl PlayerGenerator {
    fn cross_side_position(primary: PlayerPositionType) -> Option<PlayerPositionType> {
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
mod academy_realism_tests {
    use super::{AcademyGenerationContext, AcademyIntakeState, PlayerGenerator};
    use crate::club::player::registry::{SkillCategory, SkillId};
    use crate::{PeopleNameGeneratorData, PlayerPositionType};
    use chrono::NaiveDate;

    fn empty_names() -> PeopleNameGeneratorData {
        PeopleNameGeneratorData {
            first_names: vec!["A".into()],
            last_names: vec!["B".into()],
            nicknames: vec![],
        }
    }

    fn now() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 7, 1).unwrap()
    }

    fn generate_batch(ctx: &AcademyGenerationContext, n: usize) -> Vec<u8> {
        let names = empty_names();
        (0..n)
            .map(|_| {
                let p = PlayerGenerator::generate_with_context(
                    1,
                    "",
                    now(),
                    PlayerPositionType::MidfielderCenter,
                    &names,
                    ctx,
                    14,
                    14,
                    None,
                );
                p.player_attributes.potential_ability
            })
            .collect()
    }

    fn weak_minnow_ctx() -> AcademyGenerationContext {
        AcademyGenerationContext::from_components(3, 0.10, 0.10, 0.10, 0.10, 500, 800, 1500, 30)
    }

    fn elite_ctx() -> AcademyGenerationContext {
        AcademyGenerationContext::from_components(20, 1.0, 1.0, 1.0, 1.0, 9500, 9500, 9500, 90)
    }

    #[test]
    fn generated_skills_respect_sampled_pa_and_age_caps() {
        for position in [
            PlayerPositionType::Goalkeeper,
            PlayerPositionType::DefenderLeft,
            PlayerPositionType::DefenderCenter,
            PlayerPositionType::WingbackRight,
            PlayerPositionType::MidfielderCenter,
            PlayerPositionType::AttackingMidfielderCenter,
            PlayerPositionType::ForwardLeft,
            PlayerPositionType::Striker,
        ] {
            for age in [14, 17, 19] {
                for pa in [20, 40, 80, 140, 200] {
                    for _ in 0..12 {
                        let skills = PlayerGenerator::generate_skills(position, age, 0.5, pa);
                        assert!(
                            skills.calculate_ability_for_position(position) <= pa,
                            "{position:?}, age {age}, PA {pa}"
                        );
                        for (id, value) in skills.iter_all() {
                            if id == SkillId::MatchReadiness {
                                assert!((10.0..15.0).contains(&value));
                            } else if id.category() != SkillCategory::Goalkeeping
                                || position == PlayerPositionType::Goalkeeper
                            {
                                assert!(
                                    (1.0..=PlayerGenerator::age_skill_cap(age)).contains(&value),
                                    "{position:?}, age {age}, PA {pa}, {id:?}={value}"
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    fn cps_score(ctx: &AcademyGenerationContext) -> f32 {
        ctx.combined_potential_score()
    }

    /// Two intakes two years apart: before the age caps, the keepers'
    /// goalkeeping attributes stand in the ratio the goalkeeping maturity
    /// curve gives the middles of their years.
    #[test]
    fn academy_keepers_follow_the_goalkeeping_maturity_curve() {
        use super::PlayerGenerator;
        use crate::PlayerSkills;
        use crate::club::player::maturation::{MaturationGroup, SkillMaturation};
        use crate::utils::random::engine::RandomEngine;

        let pa_final = PlayerSkills::ability_skill_level(150);
        let mean = |age: u32| {
            let n = 4000;
            let total: f32 = (0..n)
                .map(|_| {
                    let g =
                        PlayerGenerator::generate_gk_skills(pa_final, age, RandomEngine::gen_f32());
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
        let generated = mean(17) / mean(19);
        let maturity = SkillMaturation::ratio(17.5, MaturationGroup::Goalkeeping)
            / SkillMaturation::ratio(19.5, MaturationGroup::Goalkeeping);
        assert!(
            (generated - maturity).abs() <= 0.03,
            "17-year-old keepers hold {generated:.3} of 19-year-olds' goalkeeping; \
             the maturity curve says {maturity:.3}"
        );
    }

    #[test]
    fn cps_separates_minnow_from_elite() {
        let weak = weak_minnow_ctx();
        let elite = elite_ctx();
        assert!(cps_score(&weak) < 0.20);
        assert!(cps_score(&elite) > 0.85);
    }

    #[test]
    fn weak_club_mostly_low_pa() {
        let ctx = weak_minnow_ctx();
        let pas = generate_batch(&ctx, 400);
        let elite_count = pas.iter().filter(|&&pa| pa >= 140).count();
        let world_class = pas.iter().filter(|&&pa| pa >= 180).count();
        let avg = pas.iter().map(|&pa| pa as u32).sum::<u32>() / pas.len() as u32;

        assert!(avg < 90, "weak academy avg PA {avg} too high");
        assert!(
            elite_count <= pas.len() / 20,
            "weak academy produced too many 140+ PA: {elite_count} of {}",
            pas.len()
        );
        assert_eq!(
            world_class, 0,
            "weak academy minted a world-class prospect ({world_class}); expected zero in this batch"
        );
    }

    #[test]
    fn elite_club_better_average_but_few_world_class() {
        const N: usize = 2000;
        let weak_pas = generate_batch(&weak_minnow_ctx(), N);
        let elite_pas = generate_batch(&elite_ctx(), N);
        let weak_avg = weak_pas.iter().map(|&pa| pa as u32).sum::<u32>() / weak_pas.len() as u32;
        let elite_avg = elite_pas.iter().map(|&pa| pa as u32).sum::<u32>() / elite_pas.len() as u32;
        let world_class = elite_pas.iter().filter(|&&pa| pa >= 180).count();

        assert!(
            elite_avg >= weak_avg + 20,
            "elite avg PA {elite_avg} should be substantially higher than weak {weak_avg}"
        );
        assert!(
            world_class <= elite_pas.len() / 10,
            "even elite academy shouldn't produce {} (>10%) world-class prospects in {N} picks",
            world_class
        );
    }

    #[test]
    fn same_facilities_different_reputation_diverge() {
        // Identical physical facility ratings, only the reputation/league
        // signal differs. The realism overhaul means CA/PA distributions
        // should respond.
        let mid_facilities = (0.55, 0.55, 0.55, 0.55);
        let small = AcademyGenerationContext::from_components(
            11,
            mid_facilities.0,
            mid_facilities.1,
            mid_facilities.2,
            mid_facilities.3,
            800,
            1000,
            1500,
            50,
        );
        let big = AcademyGenerationContext::from_components(
            11,
            mid_facilities.0,
            mid_facilities.1,
            mid_facilities.2,
            mid_facilities.3,
            9000,
            9000,
            9000,
            80,
        );

        let small_pas = generate_batch(&small, 300);
        let big_pas = generate_batch(&big, 300);
        let small_avg = small_pas.iter().map(|&pa| pa as u32).sum::<u32>() / small_pas.len() as u32;
        let big_avg = big_pas.iter().map(|&pa| pa as u32).sum::<u32>() / big_pas.len() as u32;

        // After the realism overhaul, ecosystem_score weighs club_rep at
        // 0.18 (down from 0.30 in CPS), so reputation alone moves a
        // smaller fraction of the PA distribution. The directional
        // guarantee — bigger reputation produces a better average —
        // still holds.
        assert!(
            big_avg >= small_avg + 4,
            "reputation should shift PA: small={small_avg}, big={big_avg}"
        );
    }

    #[test]
    fn higher_recruitment_widens_right_tail_without_collapsing_average() {
        // Recruitment quality widens the candidate pool that the selection
        // gate then prunes. The candidate-pool damping move means we
        // should see *more* high-PA hits in the pool when recruitment is
        // higher, while the *average* PA stays in a sensible band rather
        // than collapsing.
        const N: usize = 1500;

        // Same academy level / facilities / coaching — only recruitment
        // differs. (level, youth_fac, academy_q, recruitment_q,
        // youth_coach, main_rep, league_rep, country_rep, pathway_rep)
        let low_recruit = AcademyGenerationContext::from_components(
            12, 0.60, 0.60, 0.30, 0.60, 5000, 5000, 5000, 60,
        );
        let high_recruit = AcademyGenerationContext::from_components(
            12, 0.60, 0.60, 0.95, 0.60, 5000, 5000, 5000, 60,
        );

        let lo_pas = generate_batch(&low_recruit, N);
        let hi_pas = generate_batch(&high_recruit, N);
        let lo_avg = lo_pas.iter().map(|&pa| pa as u32).sum::<u32>() / lo_pas.len() as u32;
        let hi_avg = hi_pas.iter().map(|&pa| pa as u32).sum::<u32>() / hi_pas.len() as u32;
        let lo_elite = lo_pas.iter().filter(|&&pa| pa >= 160).count();
        let hi_elite = hi_pas.iter().filter(|&&pa| pa >= 160).count();

        assert!(
            hi_elite >= lo_elite,
            "higher recruitment should produce >= elites (lo={lo_elite}, hi={hi_elite})"
        );
        // Average must not collapse — it should hold or climb.
        assert!(
            (hi_avg as i32) >= (lo_avg as i32) - 5,
            "average PA collapsed: lo={lo_avg}, hi={hi_avg}"
        );
    }

    #[test]
    fn intake_state_dampens_successive_elites() {
        let mut state = AcademyIntakeState::new();
        assert!((state.elite_damping_factor() - 1.0).abs() < 1e-6);

        state.record(170);
        assert!(state.elite_damping_factor() < 0.6);

        state.record(190);
        assert!(state.elite_damping_factor() < 0.3);
    }

    #[test]
    fn exact_age_helper_lands_on_requested_age() {
        // Annual intake uses min_age == max_age; the helper must
        // produce a birth date that `DateUtils::age` reads as exactly
        // the requested age. Cover several "now" dates so neither
        // leap-day mathematics nor late-in-the-year drift can sneak in.
        use crate::club::player::generators::generator::PlayerGenerator;
        use crate::utils::DateUtils;

        let nows = [
            NaiveDate::from_ymd_opt(2026, 1, 5).unwrap(),
            NaiveDate::from_ymd_opt(2026, 5, 19).unwrap(),
            NaiveDate::from_ymd_opt(2026, 7, 1).unwrap(),
            NaiveDate::from_ymd_opt(2026, 12, 28).unwrap(),
        ];
        for &now in &nows {
            for age in [13u8, 14, 15, 16] {
                for _ in 0..50 {
                    let bd = PlayerGenerator::exact_age_birth_date(now, age);
                    let computed = DateUtils::age(bd, now);
                    assert_eq!(
                        computed, age,
                        "exact_age({age}) on {now} gave {bd} which reads as age {computed}"
                    );
                }
            }
        }
    }

    #[test]
    fn annual_intake_age_is_never_below_thirteen() {
        // Regression: an "age 14" annual intake used to read as 13
        // when the random month/day landed after `now`'s month/day in
        // the same calendar year. Sample a batch and verify nobody
        // appears at age 12 or younger.
        use crate::utils::DateUtils;
        let ctx = elite_ctx();
        let names = empty_names();
        let today = now();
        for _ in 0..400 {
            let p = PlayerGenerator::generate_with_context(
                1,
                "",
                today,
                PlayerPositionType::MidfielderCenter,
                &names,
                &ctx,
                14,
                14,
                None,
            );
            let actual = DateUtils::age(p.birth_date, today);
            assert!(
                actual == 14,
                "annual intake age 14 produced player aged {actual} (birth {})",
                p.birth_date
            );
        }
    }

    #[test]
    fn academy_level_scale_normalised() {
        // tier collapsing should map facility rating 1..20 to pathway tier 1..10
        use crate::club::academy::AcademyTier;
        assert_eq!(AcademyTier::from_level(1).value(), 1);
        assert_eq!(AcademyTier::from_level(2).value(), 1);
        assert_eq!(AcademyTier::from_level(11).value(), 6);
        assert_eq!(AcademyTier::from_level(15).value(), 8);
        assert_eq!(AcademyTier::from_level(19).value(), 10);
        assert_eq!(AcademyTier::from_level(20).value(), 10);
    }
}

#[cfg(test)]
mod player_id_sequence_tests {
    use super::PlayerIdSequence;
    use std::sync::Mutex;

    // The id counter is process-global; serialise the tests so they don't
    // interleave and read each other's mid-flight values.
    static GUARD: Mutex<()> = Mutex::new(());

    #[test]
    fn next_id_is_strictly_above_seed() {
        let _g = GUARD.lock().unwrap();
        PlayerIdSequence::seed(2_000_000_000);
        let a = PlayerIdSequence::next();
        let b = PlayerIdSequence::next();
        assert!(a > 2_000_000_000, "id {a} did not advance past seed");
        assert!(b > a, "ids did not increase: {a} then {b}");
    }

    #[test]
    fn reseed_to_lower_value_does_not_regress() {
        let _g = GUARD.lock().unwrap();
        PlayerIdSequence::seed(2_500_000_000);
        let high = PlayerIdSequence::next();
        // Pretend a stale ODB scan finds a smaller max — the counter
        // must NOT walk back and start handing out colliding ids.
        PlayerIdSequence::seed(100_000);
        let next = PlayerIdSequence::next();
        assert!(
            next > high,
            "counter regressed: handed out {next} after {high}"
        );
    }
}
