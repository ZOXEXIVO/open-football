//! Synthetic-squad generation for nations whose real player pool is
//! too thin to field a credible 23. Produces fully-formed `Player`
//! records whose ability tracks the country's reputation, so a weak
//! nation faces opponents at roughly the right level instead of
//! conceding 17-0 with an empty net.

use super::NationalTeam;
use super::types::{
    NationalSelectionPolicy, NationalTeamLevel, SQUAD_SIZE, SYNTHETIC_POSITIONS,
    TOURNAMENT_SQUAD_SIZE,
};
use crate::shared::FullName;
use crate::utils::IntegerUtils;
use crate::{
    Mental, PeopleNameGeneratorData, PersonAttributes, Physical, Player, PlayerAttributes,
    PlayerFieldPositionGroup, PlayerIdSequence, PlayerPosition, PlayerPositionType,
    PlayerPositions, PlayerSkills, Technical,
};
use chrono::{Datelike, NaiveDate};
use std::collections::HashSet;
use std::iter::repeat_n;

impl NationalTeam {
    /// Fill missing positions after the real players have been selected.
    pub(super) fn generate_synthetic_cover(
        &mut self,
        date: NaiveDate,
        policy: &NationalSelectionPolicy,
        quotas: [usize; 4],
        real: [usize; 4],
        slots: usize,
        names: &[FullName],
    ) {
        // Country reputation runs from 0 to 10,000, mapping to ability 40–180.
        // U21 stand-ins are pitched a touch below the senior baseline.
        let base_ability = {
            let senior = (self.reputation as f32 / 10_000.0) * 140.0 + 40.0;
            match policy.level {
                NationalTeamLevel::Senior => senior as u8,
                NationalTeamLevel::Under21 => (senior * 0.85).clamp(30.0, 180.0) as u8,
            }
        };

        let (age_min, age_max) = policy.synthetic_age_range();
        let name_offset = if policy.level.is_under21() {
            TOURNAMENT_SQUAD_SIZE
        } else {
            0
        };

        let mut missing = quotas;
        for (need, have) in missing.iter_mut().zip(real) {
            *need = need.saturating_sub(have);
        }
        // Cover the specialist vacancies first, even when only a keeper is missing.
        let keepers = repeat_n(PlayerPositionType::Goalkeeper, missing[0]);
        let outfield = PlayerFieldPositionGroup::ALL
            .into_iter()
            .skip(1)
            .flat_map(|group| {
                SYNTHETIC_POSITIONS
                    .iter()
                    .copied()
                    .filter(move |p| p.position_group() == group)
                    .cycle()
                    .take(missing[group.index()])
            });
        for (idx, position) in keepers.chain(outfield).take(slots).enumerate() {
            // Vary ability slightly per player
            let ability_variation = IntegerUtils::random(-10, 10) as i16;
            let ability = (base_ability as i16 + ability_variation).clamp(30, 200) as u8;

            let player = Self::generate_synthetic_player_aged(
                self.country_id,
                date,
                position,
                ability,
                idx as u32,
                age_min,
                age_max,
                names
                    .get(name_offset + idx)
                    .cloned()
                    .unwrap_or_else(|| Self::fallback_name(self.country_id, name_offset + idx)),
            );
            self.generated_squad.add(player);
        }
    }

    /// Reserve distinct names for both levels. Small pools can come from the
    /// players themselves, so skip full names already used by this nationality.
    pub fn cover_names(
        country_id: u32,
        names: &PeopleNameGeneratorData,
        registered: &HashSet<(&str, &str)>,
    ) -> Vec<FullName> {
        let first = &names.first_names;
        let last = &names.last_names;
        (0..first.len() * last.len())
            .filter_map(|slot| {
                // Rotate first names on each pass through the surnames.
                let index = slot + country_id as usize;
                let surname = index % last.len();
                let given = &first[(surname + index / last.len()) % first.len()];
                let family = &last[surname];
                (!registered.contains(&(given.as_str(), family.as_str())))
                    .then(|| FullName::new(given.clone(), family.clone()))
            })
            .take(TOURNAMENT_SQUAD_SIZE + SQUAD_SIZE)
            .collect()
    }

    fn fallback_name(country_id: u32, slot: usize) -> FullName {
        FullName::new(format!("NT{slot}"), format!("Player{country_id}"))
    }

    /// Generate a player with senior defaults for a friendly opponent.
    pub(super) fn generate_synthetic_player(
        country_id: u32,
        now: NaiveDate,
        position: PlayerPositionType,
        ability: u8,
        seed_offset: u32,
    ) -> Player {
        Self::generate_synthetic_player_aged(
            country_id,
            now,
            position,
            ability,
            seed_offset,
            22,
            34,
            Self::fallback_name(country_id, seed_offset as usize),
        )
    }

    /// Generate a player in the age range for this level.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn generate_synthetic_player_aged(
        country_id: u32,
        now: NaiveDate,
        position: PlayerPositionType,
        ability: u8,
        seed_offset: u32,
        age_min: i32,
        age_max: i32,
        name: FullName,
    ) -> Player {
        // `IntegerUtils::random` is exclusive of `max`, matching the
        // original senior call of `random(22, 34)` (ages 22-33).
        let age = IntegerUtils::random(age_min, age_max);
        let year = now.year() - age;
        let month = (country_id + seed_offset) % 12 + 1;
        let day = (country_id + seed_offset * 7) % 28 + 1;

        // Scale skills based on ability (ability 0-200 -> skill factor 0.25-1.0)
        let skill_factor = (ability as f32 / 200.0).clamp(0.25, 1.0);
        let base_skill = skill_factor * 20.0;

        let position_level = (skill_factor * 20.0) as u8;

        let mut player = Player::skeleton(
            // External country IDs can exceed 62 million. Multiplying them
            // into player IDs overflows and can also alias a real player.
            PlayerIdSequence::next(),
            name,
            NaiveDate::from_ymd_opt(year, month, day)
                .unwrap_or(NaiveDate::from_ymd_opt(year, 1, 1).unwrap()),
            country_id,
            Self::synthetic_skills(base_skill),
            PlayerPositions {
                positions: vec![PlayerPosition {
                    position,
                    level: position_level,
                }],
            },
            Self::synthetic_player_attributes(ability),
        );
        player.attributes = Self::synthetic_attributes(base_skill);
        player.generated = true;
        // Synthetic seniors (age 22-34) are established pros, not debutants.
        player.made_senior_debut = true;
        player.begin_development(now);
        player
    }

    fn synthetic_attributes(base_skill: f32) -> PersonAttributes {
        PersonAttributes {
            adaptability: base_skill,
            ambition: base_skill,
            controversy: 5.0,
            loyalty: base_skill,
            pressure: base_skill,
            professionalism: base_skill,
            sportsmanship: base_skill,
            temperament: base_skill,
            consistency: base_skill,
            important_matches: base_skill,
            dirtiness: 5.0,
        }
    }

    fn synthetic_skills(base_skill: f32) -> PlayerSkills {
        PlayerSkills {
            technical: Technical {
                corners: base_skill,
                crossing: base_skill,
                dribbling: base_skill,
                finishing: base_skill,
                first_touch: base_skill,
                free_kicks: base_skill,
                heading: base_skill,
                long_shots: base_skill,
                long_throws: base_skill,
                marking: base_skill,
                passing: base_skill,
                penalty_taking: base_skill,
                tackling: base_skill,
                technique: base_skill,
            },
            mental: Mental {
                aggression: base_skill,
                anticipation: base_skill,
                bravery: base_skill,
                composure: base_skill,
                concentration: base_skill,
                decisions: base_skill,
                determination: base_skill,
                flair: base_skill,
                leadership: base_skill,
                off_the_ball: base_skill,
                positioning: base_skill,
                teamwork: base_skill,
                vision: base_skill,
                work_rate: base_skill,
            },
            physical: Physical {
                acceleration: base_skill,
                agility: base_skill,
                balance: base_skill,
                jumping: base_skill,
                natural_fitness: base_skill,
                pace: base_skill,
                stamina: base_skill,
                strength: base_skill,
                match_readiness: 15.0,
            },
            goalkeeping: Default::default(),
        }
    }

    fn synthetic_player_attributes(ability: u8) -> PlayerAttributes {
        PlayerAttributes {
            is_banned: false,
            is_injured: false,
            condition: 10000,
            fitness: 0,
            jadedness: 0,
            weight: 75,
            height: 180,
            value: 0,
            current_reputation: (ability as i16) * 5,
            home_reputation: 1000,
            world_reputation: (ability as i16) * 3,
            current_ability: ability,
            ability_marker: 0,
            ability_marked_on_day: 0,
            potential_ability: ability,
            international_apps: 0,
            international_goals: 0,
            under_21_international_apps: 0,
            under_21_international_goals: 0,
            injury_days_remaining: 0,
            injury_type: None,
            injury_proneness: 10,
            recovery_days_remaining: 0,
            last_injury_body_part: 0,
            injury_count: 0,
            days_since_last_match: 0,
            discipline: Default::default(),
        }
    }
}
