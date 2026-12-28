//! Individual training direction — the coach actually using the
//! personal-plan machinery. Real-football moves: retraining a young
//! squad player toward a position group the squad is thin in, a
//! fitness block for an injury-prone senior, weak-foot work for a
//! lopsided youngster, targeted set-piece / specialty polishing where
//! a positional skill lags the player's own technical level, a
//! structured reintegration program after injury, and a mentality
//! program for fragile young talents. Plans progress monthly and
//! expire naturally; effects touch position familiarity, injury
//! proneness, foot balance or the personality axes — never an
//! attribute. A specialty plan's extra reps run in the daily training
//! sessions, under the ceilings and potential every gain answers to.

use super::TeamBehaviour;
use crate::club::person::Person;
use crate::club::player::behaviour_config::HappinessConfig;
use crate::context::GlobalContext;
use crate::{
    HappinessEventType, IndividualTrainingPlan, Player, PlayerCollection, PlayerFieldPositionGroup,
    PlayerPositionType, SkillType, StaffCollection, TrainingFocus,
};
use chrono::{Datelike, NaiveDate};
use rustc_hash::FxHashMap;
use std::cmp::Ordering;

/// Pure calculus for the monthly training-direction pass, separated so
/// the candidate rules can be unit-tested without a full squad sim.
pub(super) struct TrainingDirection;

impl TrainingDirection {
    /// Unprompted depth projects favour youth. Senior adaptations need
    /// evidence of a role which better fits the player's remaining skills.
    const RETRAIN_MAX_AGE: u8 = 26;
    /// A secondary position must already be half-formed to build on.
    const RETRAIN_MIN_LEVEL: u8 = 10;
    const RETRAIN_MAX_LEVEL: u8 = 14;
    /// Plans lapse when they've run their course.
    const RETRAIN_MAX_DAYS: i64 = 240;
    const FITNESS_MAX_DAYS: i64 = 120;
    /// Fitness block eligibility: a senior with a real injury record.
    const FITNESS_MIN_AGE: u8 = 27;
    /// Weak-foot work is for the mouldable, like retraining.
    const WEAK_FOOT_MAX_AGE: u8 = 24;
    /// Only a genuinely lopsided player gets the program (0-100 axis).
    const WEAK_FOOT_ELIGIBLE_MAX: u8 = 55;
    /// The training pitch makes a serviceable second foot, not a
    /// natural one.
    const WEAK_FOOT_TARGET: u8 = 70;
    const WEAK_FOOT_STEP: u8 = 2;
    const WEAK_FOOT_MAX_DAYS: i64 = 240;
    /// Specialty polishing: the target skill must clearly lag the
    /// player's own technical level (0-20 axis) and stay a specialist
    /// improvement, never a general development channel.
    const SPECIFIC_SKILL_MAX_AGE: u8 = 26;
    const SPECIFIC_SKILL_LAG: f32 = 2.5;
    const SPECIFIC_SKILL_ELIGIBLE_MAX: f32 = 12.0;
    const SPECIFIC_SKILL_MAX_DAYS: i64 = 180;
    /// Reintegration program runs until the medical recovery flag
    /// clears (or a hard cap for the pathological case).
    const RECOVERY_MAX_DAYS: i64 = 90;
    /// Mentality program: young and mentally fragile on at least one
    /// axis. Slow drift, mentorship-sized steps.
    const MENTAL_MAX_AGE: u8 = 23;
    const MENTAL_FRAGILE: f32 = 9.0;
    const MENTAL_STEP: f32 = 0.25;
    const MENTAL_MAX_DAYS: i64 = 120;

    /// The retraining target for one player, given which groups are
    /// thin and whether his own group is crowded: his best half-formed
    /// secondary position belonging to a thin group.
    pub(super) fn retrain_target(
        player: &Player,
        own_group_overfull: bool,
        thin_groups: &[PlayerFieldPositionGroup],
    ) -> Option<PlayerPositionType> {
        if !own_group_overfull {
            return None;
        }
        let primary_group = player.position().position_group();
        player
            .positions
            .positions
            .iter()
            .filter(|p| p.position.position_group() != primary_group)
            .filter(|p| thin_groups.contains(&p.position.position_group()))
            .filter(|p| (Self::RETRAIN_MIN_LEVEL..=Self::RETRAIN_MAX_LEVEL).contains(&p.level))
            .max_by_key(|p| p.level)
            .map(|p| p.position)
    }

    /// The weak-foot work target for one player: the lower foot when
    /// the player is genuinely lopsided and young enough to change.
    pub(super) fn weak_foot_eligible(player: &Player, age: u8) -> bool {
        age <= Self::WEAK_FOOT_MAX_AGE
            && !player.positions.is_goalkeeper()
            && player.foots.left.min(player.foots.right) <= Self::WEAK_FOOT_ELIGIBLE_MAX
            && player.skills.technical.technique >= 10.0
    }

    /// The specialty-skill target for one player: a position-relevant
    /// trainable specialty that clearly lags his own technical level.
    pub(super) fn specific_skill_target(player: &Player, age: u8) -> Option<SkillType> {
        if age > Self::SPECIFIC_SKILL_MAX_AGE {
            return None;
        }
        let candidates: &[SkillType] = match player.position().position_group() {
            PlayerFieldPositionGroup::Goalkeeper => return None,
            PlayerFieldPositionGroup::Defender => {
                &[SkillType::Heading, SkillType::Tackling, SkillType::Crossing]
            }
            PlayerFieldPositionGroup::Midfielder => &[
                SkillType::Tackling,
                SkillType::LongShots,
                SkillType::Crossing,
                SkillType::FreeKicks,
            ],
            PlayerFieldPositionGroup::Forward => &[
                SkillType::Heading,
                SkillType::Dribbling,
                SkillType::LongShots,
                SkillType::Penalties,
            ],
        };
        let reference = player.skills.technical.average();
        candidates
            .iter()
            .map(|s| (*s, Self::skill_value(player, s)))
            .filter(|(_, v)| {
                *v <= Self::SPECIFIC_SKILL_ELIGIBLE_MAX
                    && *v <= reference - Self::SPECIFIC_SKILL_LAG
            })
            .min_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(Ordering::Equal))
            .map(|(s, _)| s)
    }

    fn skill_value(player: &Player, skill: &SkillType) -> f32 {
        let t = &player.skills.technical;
        match skill {
            SkillType::FreeKicks => t.free_kicks,
            SkillType::Penalties => t.penalty_taking,
            SkillType::LongShots => t.long_shots,
            SkillType::Heading => t.heading,
            SkillType::Tackling => t.tackling,
            SkillType::Crossing => t.crossing,
            SkillType::Dribbling => t.dribbling,
        }
    }

    /// True when the player is young and mentally fragile on at least
    /// one of the axes the mentality program can move.
    pub(super) fn mental_development_eligible(player: &Player, age: u8) -> bool {
        age <= Self::MENTAL_MAX_AGE
            && (player.attributes.pressure <= Self::MENTAL_FRAGILE
                || player.attributes.temperament <= Self::MENTAL_FRAGILE
                || player.attributes.professionalism <= Self::MENTAL_FRAGILE)
    }

    /// Nudge the weakest fragile personality axis by one program step.
    fn nudge_weakest_mental_axis(player: &mut Player) {
        let attrs = &mut player.attributes;
        let axes: [(&str, f32); 3] = [
            ("pressure", attrs.pressure),
            ("temperament", attrs.temperament),
            ("professionalism", attrs.professionalism),
        ];
        let weakest = axes
            .iter()
            .min_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(Ordering::Equal))
            .map(|(name, _)| *name)
            .unwrap_or("pressure");
        let target = match weakest {
            "temperament" => &mut attrs.temperament,
            "professionalism" => &mut attrs.professionalism,
            _ => &mut attrs.pressure,
        };
        *target = (*target + Self::MENTAL_STEP).min(20.0);
    }

    /// Advance an existing plan by one month. Returns `true` when the
    /// plan has run its course and should be cleared.
    fn progress(player: &mut Player, today: NaiveDate) -> bool {
        let Some(plan) = player.individual_training.clone() else {
            return false;
        };
        let age_days = plan
            .started
            .map(|s| (today - s).num_days())
            .unwrap_or(i64::MAX);
        let mut done = false;
        for focus in &plan.focus_areas {
            match focus {
                TrainingFocus::PositionRetraining(target) => {
                    done |=
                        player.review_position(*target, today, age_days >= Self::RETRAIN_MAX_DAYS);
                }
                TrainingFocus::FitnessBuilding => {
                    if player.player_attributes.injury_proneness > 10 {
                        player.player_attributes.injury_proneness -= 1;
                    }
                    if age_days >= Self::FITNESS_MAX_DAYS {
                        done = true;
                    }
                }
                TrainingFocus::WeakFootImprovement => {
                    let (left, right) = (player.foots.left, player.foots.right);
                    let weak = left.min(right);
                    if weak < Self::WEAK_FOOT_TARGET {
                        let bumped = (weak + Self::WEAK_FOOT_STEP).min(Self::WEAK_FOOT_TARGET);
                        if left < right {
                            player.foots.left = bumped;
                        } else {
                            player.foots.right = bumped;
                        }
                        if bumped >= Self::WEAK_FOOT_TARGET {
                            done = true;
                        }
                    } else {
                        done = true;
                    }
                    if age_days >= Self::WEAK_FOOT_MAX_DAYS {
                        done = true;
                    }
                }
                TrainingFocus::SpecificSkill(skill) => {
                    // Half the lag that earned the plan counts as caught
                    // up, so a skill at the threshold is not dropped the
                    // month after its first gain.
                    let caught_up = Self::skill_value(player, skill)
                        >= player.skills.technical.average() - Self::SPECIFIC_SKILL_LAG / 2.0;
                    if caught_up || age_days >= Self::SPECIFIC_SKILL_MAX_DAYS {
                        done = true;
                    }
                }
                TrainingFocus::InjuryRecovery => {
                    // The effect is passive — the eligibility evaluator
                    // reads the plan and softens the returning-from-
                    // injury caution while the program runs. It ends
                    // when the medical flag clears.
                    if !player.player_attributes.is_in_recovery()
                        || age_days >= Self::RECOVERY_MAX_DAYS
                    {
                        done = true;
                    }
                }
                TrainingFocus::MentalDevelopment => {
                    Self::nudge_weakest_mental_axis(player);
                    if age_days >= Self::MENTAL_MAX_DAYS {
                        done = true;
                    }
                }
            }
        }
        done
    }
}

impl TeamBehaviour {
    pub(super) fn process_training_direction(
        players: &mut PlayerCollection,
        staffs: &StaffCollection,
        ctx: &GlobalContext<'_>,
    ) {
        let today = ctx.simulation.date.date();
        if today.day() != 1 {
            return;
        }
        let Some(head_coach) = staffs.social_head_coach() else {
            return;
        };

        // Progress / expire existing plans.
        for player in players.players.iter_mut() {
            if player.individual_training.is_some() && TrainingDirection::progress(player, today) {
                player.individual_training = None;
            }
        }

        // Squad shape: contracted, present players per position group.
        let mut group_counts: FxHashMap<PlayerFieldPositionGroup, usize> = FxHashMap::default();
        for p in players.players.iter() {
            if p.contract.is_none() && !p.is_on_loan() {
                continue;
            }
            *group_counts
                .entry(p.position().position_group())
                .or_default() += 1;
        }
        let groups = [
            PlayerFieldPositionGroup::Goalkeeper,
            PlayerFieldPositionGroup::Defender,
            PlayerFieldPositionGroup::Midfielder,
            PlayerFieldPositionGroup::Forward,
        ];
        let thin_groups: Vec<PlayerFieldPositionGroup> = groups
            .iter()
            .copied()
            .filter(|g| group_counts.get(g).copied().unwrap_or(0) < g.ideal_squad_depth())
            .collect();

        let cfg = HappinessConfig::default();
        let mut assigned = TrainingAssignments::default();
        // Mentality programs are a man-manager's tool — a coach without the
        // people skills doesn't run one.
        let coach_runs_mental_programs = head_coach.staff_attributes.mental.man_management >= 12;

        for player in players.players.iter_mut() {
            if player.individual_training.is_some() || player.statuses.is_on_international_duty() {
                continue;
            }
            let age = player.age(today);
            if player.try_assign_direction_plan(
                today,
                age,
                &group_counts,
                &thin_groups,
                &cfg,
                coach_runs_mental_programs,
                &mut assigned,
            ) {
                continue;
            }
        }
    }
}

#[derive(Default)]
struct TrainingAssignments {
    retrain: bool,
    fitness: bool,
    recovery: bool,
    weak_foot: bool,
    specific_skill: bool,
    mental: bool,
}

impl Player {
    /// Assign the highest-priority training direction this player qualifies
    /// for, respecting one plan per category per squad per month.
    fn try_assign_direction_plan(
        &mut self,
        today: NaiveDate,
        age: u8,
        group_counts: &FxHashMap<PlayerFieldPositionGroup, usize>,
        thin_groups: &[PlayerFieldPositionGroup],
        cfg: &HappinessConfig,
        coach_runs_mental_programs: bool,
        assigned: &mut TrainingAssignments,
    ) -> bool {
        if !assigned.recovery && self.try_assign_recovery_plan(today, cfg) {
            assigned.recovery = true;
            return true;
        }
        if !assigned.retrain
            && self.try_assign_retrain_plan(today, age, group_counts, thin_groups, cfg)
        {
            assigned.retrain = true;
            return true;
        }
        if !assigned.fitness && self.try_assign_fitness_plan(today, age, cfg) {
            assigned.fitness = true;
            return true;
        }
        if !assigned.weak_foot && self.try_assign_weak_foot_plan(today, age, cfg) {
            assigned.weak_foot = true;
            return true;
        }
        if !assigned.specific_skill && self.try_assign_specific_skill_plan(today, age, cfg) {
            assigned.specific_skill = true;
            return true;
        }
        if !assigned.mental
            && coach_runs_mental_programs
            && self.try_assign_mental_plan(today, age, cfg)
        {
            assigned.mental = true;
            return true;
        }
        false
    }

    /// Reintegration program: a player in medical recovery gets a structured
    /// return — the eligibility evaluator softens the returning-from-injury
    /// selection caution while it runs.
    fn try_assign_recovery_plan(&mut self, today: NaiveDate, cfg: &HappinessConfig) -> bool {
        if !self.player_attributes.is_in_recovery() {
            return false;
        }
        self.install_training_plan(
            today,
            TrainingFocus::InjuryRecovery,
            0.8,
            cfg.catalog.personal_training_plan_set,
        );
        true
    }

    /// Retraining: young squad player from a crowded group with a half-formed
    /// foothold in a thin one.
    fn try_assign_retrain_plan(
        &mut self,
        today: NaiveDate,
        age: u8,
        group_counts: &FxHashMap<PlayerFieldPositionGroup, usize>,
        thin_groups: &[PlayerFieldPositionGroup],
        cfg: &HappinessConfig,
    ) -> bool {
        let own_group = self.position().position_group();
        let overfull =
            group_counts.get(&own_group).copied().unwrap_or(0) > own_group.ideal_squad_depth();
        let Some(target) = self.adaptation_target(age).or_else(|| {
            if age > TrainingDirection::RETRAIN_MAX_AGE {
                return None;
            }
            TrainingDirection::retrain_target(self, overfull, thin_groups)
        }) else {
            return false;
        };
        // A role change reads as investment to the willing pro and as a
        // slight to the unwilling.
        let magnitude = if self.attributes.professionalism < 10.0 {
            -cfg.catalog.personal_training_plan_set
        } else {
            cfg.catalog.personal_training_plan_set
        };
        self.install_training_plan(
            today,
            TrainingFocus::PositionRetraining(target),
            1.0,
            magnitude,
        );
        true
    }

    /// Fitness block: an injury-plagued senior gets a program.
    fn try_assign_fitness_plan(
        &mut self,
        today: NaiveDate,
        age: u8,
        cfg: &HappinessConfig,
    ) -> bool {
        if age < TrainingDirection::FITNESS_MIN_AGE
            || self.player_attributes.injury_count < 3
            || self.player_attributes.injury_proneness <= 10
            || self.player_attributes.is_injured
        {
            return false;
        }
        self.install_training_plan(
            today,
            TrainingFocus::FitnessBuilding,
            1.1,
            cfg.catalog.personal_training_plan_set,
        );
        true
    }

    /// Weak-foot work: a lopsided youngster with the technique to learn gets
    /// a second foot built up to serviceable.
    fn try_assign_weak_foot_plan(
        &mut self,
        today: NaiveDate,
        age: u8,
        cfg: &HappinessConfig,
    ) -> bool {
        if !TrainingDirection::weak_foot_eligible(self, age) {
            return false;
        }
        self.install_training_plan(
            today,
            TrainingFocus::WeakFootImprovement,
            1.0,
            cfg.catalog.personal_training_plan_set,
        );
        true
    }

    /// Specialty polishing: a position-relevant skill that clearly lags the
    /// player's own technical level.
    fn try_assign_specific_skill_plan(
        &mut self,
        today: NaiveDate,
        age: u8,
        cfg: &HappinessConfig,
    ) -> bool {
        let Some(skill) = TrainingDirection::specific_skill_target(self, age) else {
            return false;
        };
        self.install_training_plan(
            today,
            TrainingFocus::SpecificSkill(skill),
            1.0,
            cfg.catalog.personal_training_plan_set,
        );
        true
    }

    /// Mentality program: a fragile young talent under a coach with the
    /// people skills to run one.
    fn try_assign_mental_plan(&mut self, today: NaiveDate, age: u8, cfg: &HappinessConfig) -> bool {
        if !TrainingDirection::mental_development_eligible(self, age) {
            return false;
        }
        self.install_training_plan(
            today,
            TrainingFocus::MentalDevelopment,
            1.0,
            cfg.catalog.personal_training_plan_set,
        );
        true
    }

    fn install_training_plan(
        &mut self,
        today: NaiveDate,
        focus: TrainingFocus,
        intensity_modifier: f32,
        magnitude: f32,
    ) {
        self.individual_training = Some(IndividualTrainingPlan {
            player_id: self.id,
            focus_areas: vec![focus],
            intensity_modifier,
            special_instructions: Vec::new(),
            started: Some(today),
        });
        self.happiness.add_event_with_cooldown(
            HappinessEventType::PersonalTrainingPlanSet,
            magnitude,
            120,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::club::player::builder::PlayerBuilder;
    use crate::shared::fullname::FullName;
    use crate::{
        PersonAttributes, PlayerAttributes, PlayerPosition, PlayerPositions, PlayerSkills,
    };
    use chrono::Months;

    fn player_with_positions(id: u32, positions: Vec<(PlayerPositionType, u8)>) -> Player {
        PlayerBuilder::new()
            .id(id)
            .full_name(FullName::new("T".into(), id.to_string()))
            .birth_date(NaiveDate::from_ymd_opt(2002, 3, 1).unwrap())
            .country_id(1)
            .attributes(PersonAttributes::default())
            .skills(PlayerSkills::default())
            .positions(PlayerPositions {
                positions: positions
                    .into_iter()
                    .map(|(position, level)| PlayerPosition { position, level })
                    .collect(),
            })
            .player_attributes(PlayerAttributes::default())
            .build()
            .unwrap()
    }

    #[test]
    fn crowded_forward_with_midfield_foothold_is_retrained() {
        let p = player_with_positions(
            1,
            vec![
                (PlayerPositionType::Striker, 20),
                (PlayerPositionType::MidfielderCenter, 12),
            ],
        );
        let thin = vec![PlayerFieldPositionGroup::Midfielder];
        assert_eq!(
            TrainingDirection::retrain_target(&p, true, &thin),
            Some(PlayerPositionType::MidfielderCenter)
        );
    }

    #[test]
    fn no_retraining_without_a_crowded_home_group() {
        let p = player_with_positions(
            1,
            vec![
                (PlayerPositionType::Striker, 20),
                (PlayerPositionType::MidfielderCenter, 12),
            ],
        );
        let thin = vec![PlayerFieldPositionGroup::Midfielder];
        assert_eq!(TrainingDirection::retrain_target(&p, false, &thin), None);
    }

    #[test]
    fn raw_or_finished_secondaries_are_not_retraining_material() {
        // Level 6 is too raw, level 18 needs no retraining.
        let p = player_with_positions(
            1,
            vec![
                (PlayerPositionType::Striker, 20),
                (PlayerPositionType::MidfielderCenter, 6),
                (PlayerPositionType::MidfielderLeft, 18),
            ],
        );
        let thin = vec![PlayerFieldPositionGroup::Midfielder];
        assert_eq!(TrainingDirection::retrain_target(&p, true, &thin), None);
    }

    #[test]
    fn an_ageing_winger_converts_only_after_attended_work_and_successful_games() {
        use crate::TrainingType;
        use chrono::Duration;
        let wing = PlayerPositionType::AttackingMidfielderLeft;
        let target = PlayerPositionType::MidfielderCenter;
        let start = NaiveDate::from_ymd_opt(2035, 6, 1).unwrap();
        let mut p = player_with_positions(1, vec![(wing, 20)]);
        p.skills.technical.passing = 14.0;
        p.skills.mental.decisions = 13.0;
        p.skills.physical.pace = 9.0;
        assert_eq!(p.adaptation_target(p.age(start)), Some(target));
        p.install_training_plan(start, TrainingFocus::PositionRetraining(target), 1.0, 0.0);
        let before = p.player_attributes.potential_ability;
        p.trial_minutes(target, start, 90, 8.0);
        assert!(!TrainingDirection::progress(
            &mut p,
            start + Duration::days(30)
        ));
        assert_eq!(p.positions.positions.len(), 1);
        for n in 31..79 {
            let day = start + Duration::days(n);
            p.practise_position(day, &TrainingType::Passing, 14.0);
            if n % 7 == 0 {
                p.trial_minutes(target, day, 90, 7.2);
            }
        }
        assert!(TrainingDirection::progress(
            &mut p,
            start + Duration::days(85)
        ));
        assert_eq!(p.position(), target);
        assert_eq!(p.positions.positions[1].position, wing);
        assert_eq!(p.skills.physical.pace, 9.0);
        assert_eq!(p.player_attributes.potential_ability, before);
        assert_eq!(p.adaptation_target(p.age(start)), None);
    }

    #[test]
    fn cover_and_poor_defensive_work_do_not_give_a_new_position() {
        use crate::TrainingType;
        use chrono::Duration;
        let wing = PlayerPositionType::MidfielderLeft;
        let target = PlayerPositionType::DefenderLeft;
        let start = NaiveDate::from_ymd_opt(2026, 6, 1).unwrap();
        let mut p = player_with_positions(1, vec![(wing, 20)]);
        p.skills.technical.tackling = 4.0;
        p.skills.mental.positioning = 5.0;
        p.install_training_plan(start, TrainingFocus::PositionRetraining(target), 1.0, 0.0);
        p.practise_position(start, &TrainingType::Defending, 9.0);
        p.trial_minutes(target, start, 90, 6.7);
        assert!(!TrainingDirection::progress(
            &mut p,
            start + Duration::days(1)
        ));
        for n in 1..10 {
            p.practise_position(start + Duration::days(n), &TrainingType::Defending, 8.0);
        }
        assert!(TrainingDirection::progress(
            &mut p,
            start + Duration::days(30)
        ));
        assert_eq!(p.positions.positions.len(), 1);
        assert_eq!(p.position(), wing);
    }

    fn specialty_plan(player: &mut Player, skill: SkillType, start: NaiveDate) {
        player.individual_training = Some(IndividualTrainingPlan {
            player_id: player.id,
            focus_areas: vec![TrainingFocus::SpecificSkill(skill)],
            intensity_modifier: 1.0,
            special_instructions: Vec::new(),
            started: Some(start),
        });
    }

    /// The monthly pass runs a specialty plan and never writes the skill:
    /// its reps belong to the training sessions, under the ceilings and
    /// potential every gain answers to.
    #[test]
    fn specialty_plan_leaves_the_skill_to_the_training_ground() {
        let mut p = player_with_positions(1, vec![(PlayerPositionType::DefenderCenter, 20)]);
        p.skills.technical.raise_floor(12.0);
        p.skills.technical.crossing = 7.0;
        let start = NaiveDate::from_ymd_opt(2026, 6, 1).unwrap();
        specialty_plan(&mut p, SkillType::Crossing, start);
        let before = p.skills;
        for month in 0..5 {
            let today = start + Months::new(month);
            assert!(
                !TrainingDirection::progress(&mut p, today),
                "a lagging skill's plan ended in month {month}"
            );
        }
        assert_eq!(p.skills.technical.crossing, before.technical.crossing);
        assert_eq!(p.skills.technical.average(), before.technical.average());
        assert!(
            TrainingDirection::progress(&mut p, start + Months::new(6)),
            "the block runs its course"
        );
    }

    /// Once the skill has caught up with his technique the plan is done.
    #[test]
    fn specialty_plan_ends_when_the_skill_catches_up() {
        let mut p = player_with_positions(1, vec![(PlayerPositionType::DefenderCenter, 20)]);
        p.skills.technical.raise_floor(12.0);
        p.skills.technical.crossing = 11.5;
        let start = NaiveDate::from_ymd_opt(2026, 6, 1).unwrap();
        specialty_plan(&mut p, SkillType::Crossing, start);
        assert!(TrainingDirection::progress(&mut p, start));
    }
}
