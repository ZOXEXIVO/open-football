mod appointment;
#[cfg(test)]
mod tests;

use crate::generators::rng::HydrationRng;
use crate::generators::world_start::WorldStart;
use chrono::{Datelike, NaiveDate};
use core::shared::FullName;
use core::transfers::scouting::desk::StaffIdSequence;
use core::utils::FloatUtils;
use core::utils::IntegerUtils;
use core::{
    CoachFocus, MentalFocusType, PeopleNameGeneratorData, PersonAttributes, PhysicalFocusType,
    Staff, StaffAttributes, StaffClubContract, StaffCoaching, StaffDataAnalysis,
    StaffGoalkeeperCoaching, StaffKnowledge, StaffLicenseType, StaffMedical, StaffMental,
    StaffPosition, StaffStatus, TechnicalFocusType,
};

pub struct StaffGenerator {
    people_names_data: PeopleNameGeneratorData,
}

impl StaffGenerator {
    pub fn with_people_names(people_names: &PeopleNameGeneratorData) -> Self {
        StaffGenerator {
            people_names_data: PeopleNameGeneratorData {
                first_names: people_names.first_names.clone(),
                last_names: people_names.last_names.clone(),
                nicknames: people_names.nicknames.clone(),
            },
        }
    }
}

impl StaffGenerator {
    pub fn generate(
        &self,
        country_id: u32,
        position: StaffPosition,
        team_reputation: u16,
    ) -> Staff {
        let now = WorldStart::generation_date();

        let rep_factor = (team_reputation as f32 / 10000.0).clamp(0.0, 1.0);

        let year = IntegerUtils::random(now.year() - 65, now.year() - 30) as u32;
        let month = IntegerUtils::random(1, 12) as u32;
        let day = IntegerUtils::random(1, 29) as u32;

        let (salary_min, salary_max) = Self::salary_range(rep_factor);
        let attributes =
            Self::generate_staff_attributes(rep_factor, &position, IntegerUtils::random);

        Staff::new(
            StaffIdSequence::next(),
            FullName::new(self.generate_first_name(), self.generate_last_name()),
            country_id,
            NaiveDate::from_ymd_opt(year as i32, month, day).unwrap(),
            attributes,
            Some(StaffClubContract::new(
                IntegerUtils::random(salary_min, salary_max) as u32,
                NaiveDate::from_ymd_opt(now.year() + IntegerUtils::random(1, 5), 3, 14).unwrap(),
                position,
                StaffStatus::Active,
            )),
            Self::generate_person_attributes(),
            Self::license(IntegerUtils::random(0, 6)),
            Some(Self::generate_staff_focus(HydrationRng::from_entropy)),
        )
    }

    fn generate_person_attributes() -> PersonAttributes {
        PersonAttributes {
            adaptability: FloatUtils::random(0.0, 20.0),
            ambition: FloatUtils::random(0.0, 20.0),
            controversy: FloatUtils::random(0.0, 20.0),
            loyalty: FloatUtils::random(0.0, 20.0),
            pressure: FloatUtils::random(0.0, 20.0),
            professionalism: FloatUtils::random(0.0, 20.0),
            sportsmanship: FloatUtils::random(0.0, 20.0),
            temperament: FloatUtils::random(0.0, 20.0),
            consistency: FloatUtils::random(4.0, 18.0),
            important_matches: FloatUtils::random(4.0, 18.0),
            dirtiness: FloatUtils::random(0.0, 20.0),
        }
    }

    fn salary_range(rep_factor: f32) -> (i32, i32) {
        (
            (1000.0 + rep_factor * 20000.0) as i32,
            (5000.0 + rep_factor * 150000.0) as i32,
        )
    }

    fn license(rank: i32) -> StaffLicenseType {
        match rank {
            0 => StaffLicenseType::ContinentalPro,
            1 => StaffLicenseType::ContinentalA,
            2 => StaffLicenseType::ContinentalB,
            3 => StaffLicenseType::ContinentalC,
            4 => StaffLicenseType::NationalA,
            5 => StaffLicenseType::NationalB,
            _ => StaffLicenseType::NationalC,
        }
    }

    fn generate_staff_focus(mut stream: impl FnMut() -> HydrationRng) -> CoachFocus {
        CoachFocus {
            technical_focus: Self::random_unique(stream(), TECHNICAL_FOCUSES, 3),
            mental_focus: Self::random_unique(stream(), MENTAL_FOCUSES, 5),
            physical_focus: Self::random_unique(stream(), PHYSICAL_FOCUSES, 4),
        }
    }

    fn random_unique<T: Copy + PartialEq>(
        mut rng: HydrationRng,
        values: &[T],
        count: usize,
    ) -> Vec<T> {
        let mut random_values = Vec::with_capacity(count);

        while random_values.len() < count {
            let random_index = rng.int_range(0, (values.len() - 1) as i32) as usize;
            let random_value = values[random_index];

            if !random_values.contains(&random_value) {
                random_values.push(random_value);
            }
        }

        random_values
    }

    /// Lift the attributes a role is actually hired for into the upper half
    /// of the club's band.
    ///
    /// Every staff member was drawn uniformly across every attribute, so a
    /// club could — and routinely did — employ a goalkeeping coach who was
    /// worse at coaching goalkeepers than three of its outfield coaches.
    /// Nothing read the role's attributes, so nothing ever noticed. The
    /// goalkeeping department does read them: a man's standing with the
    /// manager is built out of `relevance_score_for`, and a specialist who
    /// is not a specialist would make the whole department noise.
    ///
    /// Deliberately narrow. The same uniform draw is wrong for every
    /// specialist role, but physiotherapy feeds injury calibration and
    /// judging-ability feeds the shortlists, so those bands are left exactly
    /// where the existing calibration put them.
    fn specialize(
        attributes: &mut StaffAttributes,
        position: &StaffPosition,
        rep_factor: f32,
        mut draw: impl FnMut(i32, i32) -> i32,
    ) {
        if *position != StaffPosition::GoalkeeperCoach {
            return;
        }
        let attr_min = (rep_factor * 8.0) as i32;
        let attr_max = (6 + (rep_factor * 14.0) as i32).min(20);
        let floor = (attr_min + attr_max) / 2;
        let mut specialist = || draw(floor, attr_max) as u8;

        let gk = &mut attributes.goalkeeping;
        gk.shot_stopping = gk.shot_stopping.max(specialist());
        gk.handling = gk.handling.max(specialist());
        gk.distribution = gk.distribution.max(specialist());

        // Judging a keeper is the other half of the job — he is the man
        // who says whether the boy in the under-eighteens is ready.
        let knowledge = &mut attributes.knowledge;
        knowledge.judging_player_ability = knowledge.judging_player_ability.max(specialist());
        knowledge.judging_player_potential = knowledge.judging_player_potential.max(specialist());
    }

    fn generate_staff_attributes(
        rep_factor: f32,
        position: &StaffPosition,
        mut draw: impl FnMut(i32, i32) -> i32,
    ) -> StaffAttributes {
        let attr_min = (rep_factor * 8.0) as i32;
        let attr_max = (6 + (rep_factor * 14.0) as i32).min(20);

        let mut rating = || draw(attr_min, attr_max) as u8;
        let mut attributes = StaffAttributes {
            coaching: StaffCoaching {
                attacking: rating(),
                defending: rating(),
                fitness: rating(),
                mental: rating(),
                tactical: rating(),
                technical: rating(),
                working_with_youngsters: rating(),
            },
            goalkeeping: StaffGoalkeeperCoaching {
                distribution: rating(),
                handling: rating(),
                shot_stopping: rating(),
            },
            mental: StaffMental {
                adaptability: rating(),
                determination: rating(),
                discipline: rating(),
                man_management: rating(),
                motivating: rating(),
            },
            knowledge: StaffKnowledge {
                judging_player_ability: rating(),
                judging_player_potential: rating(),
                tactical_knowledge: rating(),
                known_regions: Vec::new(), // populated after creation based on scout nationality/assignment
                region_familiarity: Vec::new(),
                known_countries: Vec::new(),
            },
            data_analysis: StaffDataAnalysis {
                judging_player_data: rating(),
                judging_team_data: rating(),
                presenting_data: rating(),
            },
            medical: StaffMedical {
                physiotherapy: rating(),
                sports_science: rating(),
                non_player_tendencies: rating(),
            },
        };
        Self::specialize(&mut attributes, position, rep_factor, draw);
        attributes
    }

    fn generate_first_name(&self) -> String {
        let names = &self.people_names_data.first_names;
        if names.is_empty() {
            return String::new();
        }
        let idx = IntegerUtils::random(0, names.len() as i32 - 1) as usize;
        names[idx].to_owned()
    }

    fn generate_last_name(&self) -> String {
        let names = &self.people_names_data.last_names;
        if names.is_empty() {
            return String::new();
        }
        let idx = IntegerUtils::random(0, names.len() as i32 - 1) as usize;
        names[idx].to_owned()
    }
}

const TECHNICAL_FOCUSES: &[TechnicalFocusType] = &[
    TechnicalFocusType::Corners,
    TechnicalFocusType::Crossing,
    TechnicalFocusType::Dribbling,
    TechnicalFocusType::Finishing,
    TechnicalFocusType::FirstTouch,
    TechnicalFocusType::FreeKicks,
    TechnicalFocusType::Heading,
    TechnicalFocusType::LongShots,
    TechnicalFocusType::LongThrows,
    TechnicalFocusType::Marking,
    TechnicalFocusType::Passing,
    TechnicalFocusType::PenaltyTaking,
    TechnicalFocusType::Tackling,
    TechnicalFocusType::Technique,
];

const MENTAL_FOCUSES: &[MentalFocusType] = &[
    MentalFocusType::Aggression,
    MentalFocusType::Anticipation,
    MentalFocusType::Bravery,
    MentalFocusType::Composure,
    MentalFocusType::Concentration,
    MentalFocusType::Decisions,
    MentalFocusType::Determination,
    MentalFocusType::Flair,
    MentalFocusType::Leadership,
    MentalFocusType::OffTheBall,
    MentalFocusType::Positioning,
    MentalFocusType::Teamwork,
    MentalFocusType::Vision,
    MentalFocusType::WorkRate,
];

const PHYSICAL_FOCUSES: &[PhysicalFocusType] = &[
    PhysicalFocusType::Acceleration,
    PhysicalFocusType::Agility,
    PhysicalFocusType::Balance,
    PhysicalFocusType::Jumping,
    PhysicalFocusType::NaturalFitness,
    PhysicalFocusType::Pace,
    PhysicalFocusType::Stamina,
    PhysicalFocusType::Strength,
    PhysicalFocusType::MatchReadiness,
];
