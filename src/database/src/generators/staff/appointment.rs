use super::StaffGenerator;
use crate::OdbStaff;
use crate::generators::rng::HydrationRng;
use chrono::{Datelike, NaiveDate};
use core::club::staff::{StaffAppointment, StaffOrigin};
use core::shared::FullName;
use core::{
    PersonAttributes, Staff, StaffAttributes, StaffClubContract, StaffPosition, StaffStatus,
    TeamType,
};

impl OdbStaff {
    pub fn appointment(&self) -> StaffAppointment {
        StaffAppointment {
            title: self.position,
            squad: self
                .squad
                .as_deref()
                .or(self.team_type_hint.as_deref())
                .and_then(|side| match side {
                    "Reserves" => Some(TeamType::Reserve),
                    value => value.parse().ok(),
                }),
        }
    }

    /// The player with the same numeric ID must never supply a missing field.
    pub fn hire(&self, opening: NaiveDate, reputation: u16, senior_manager: bool) -> Staff {
        let mut rng = HydrationRng::from_seed(0x5354_4146_4600_0000 ^ u64::from(self.id));
        let rep = (f32::from(reputation) / 10_000.0).min(1.0);
        let ability = self
            .current_ability
            .filter(|&value| value > 0)
            .map_or(rep, |value| f32::from(value.min(200)) / 200.0);
        let appointment = self.appointment();
        let mut position = appointment.position();
        if position == StaffPosition::Manager && !senior_manager {
            position = StaffPosition::Coach;
        }
        let person = self.person(&mut rng);
        let skills = self.ratings(&mut rng, ability, &position, person.adaptability as u8);
        let birth = self.birth_date.unwrap_or_else(|| {
            NaiveDate::from_ymd_opt(
                opening.year() - rng.int_range(30, 66),
                rng.int_range(1, 13) as u32,
                rng.int_range(1, 29) as u32,
            )
            .unwrap()
        });
        let mut contract = self.terms(opening, rep, position, &mut rng);
        contract.appointment = Some(appointment);
        let mut staff = Staff::new(
            self.id,
            FullName::new(self.first_name.clone(), self.last_name.clone()),
            self.country_id,
            birth,
            skills,
            Some(contract),
            person,
            StaffGenerator::license(rng.int_range(0, 7)),
            Some(StaffGenerator::generate_staff_focus(|| {
                HydrationRng::from_seed(rng.int_range(0, i32::MAX) as u64)
            })),
        );
        staff.origin = StaffOrigin::Imported {
            birthday_known: self.birth_date.is_some(),
        };
        staff
    }

    fn terms(
        &self,
        opening: NaiveDate,
        rep: f32,
        position: StaffPosition,
        rng: &mut HydrationRng,
    ) -> StaffClubContract {
        let salary = self.contract.salary.filter(|&v| v > 0).unwrap_or_else(|| {
            let (low, high) = StaffGenerator::salary_range(rep);
            rng.int_range(low, high) as u32
        });
        // The appointment is confirmed even when the scraped dates are stale
        // or a renewal starts after the world opens.
        let expiry = self
            .contract
            .expiration
            .filter(|date| *date > opening)
            .unwrap_or_else(|| NaiveDate::from_ymd_opt(opening.year() + 1, 6, 30).unwrap());
        StaffClubContract::new(salary, expiry, position, StaffStatus::Active)
    }

    fn person(&self, rng: &mut HydrationRng) -> PersonAttributes {
        let source = &self.attrs.person;
        let mut rating =
            |value: Option<u8>| f32::from(value.unwrap_or_else(|| rng.int_range(1, 21) as u8));
        PersonAttributes {
            adaptability: rating(source.adaptability),
            ambition: rating(source.ambition),
            controversy: rating(source.controversy),
            loyalty: rating(source.loyalty),
            pressure: rating(source.pressure),
            professionalism: rating(source.professionalism),
            sportsmanship: rating(source.sportsmanship),
            temperament: rating(source.temperament),
            consistency: rng.float_range(4.0, 18.0),
            important_matches: rng.float_range(4.0, 18.0),
            dirtiness: rng.float_range(1.0, 20.0),
        }
    }

    fn ratings(
        &self,
        rng: &mut HydrationRng,
        ability: f32,
        position: &StaffPosition,
        adaptability: u8,
    ) -> StaffAttributes {
        let mut attrs = StaffGenerator::generate_staff_attributes(ability, position, |min, max| {
            rng.int_range(min.max(1), max + 1)
        });
        let r = &self.attrs.staff;
        let c = &mut attrs.coaching;
        c.attacking = r.attacking.unwrap_or(c.attacking);
        c.defending = r.defending.unwrap_or(c.defending);
        c.fitness = r.fitness.unwrap_or(c.fitness);
        c.tactical = r.tactical.unwrap_or(c.tactical);
        c.technical = r.technical.unwrap_or(c.technical);
        c.working_with_youngsters = r
            .working_with_youngsters
            .unwrap_or(c.working_with_youngsters);
        if let Some(value) = r.goalkeeping {
            attrs.goalkeeping.distribution = value;
            attrs.goalkeeping.handling = value;
            attrs.goalkeeping.shot_stopping = value;
        }
        attrs.mental.adaptability = adaptability;
        attrs.mental.man_management = r.people_management.unwrap_or(attrs.mental.man_management);
        attrs.mental.motivating = r.motivating.unwrap_or(attrs.mental.motivating);
        let k = &mut attrs.knowledge;
        k.judging_player_ability = r.judging_player_ability.unwrap_or(k.judging_player_ability);
        k.judging_player_potential = r
            .judging_player_potential
            .unwrap_or(k.judging_player_potential);
        k.tactical_knowledge = r.tactical_knowledge.unwrap_or(k.tactical_knowledge);
        attrs.data_analysis.judging_player_data = r
            .judging_player_data
            .unwrap_or(attrs.data_analysis.judging_player_data);
        attrs.medical.physiotherapy = r.physiotherapy.unwrap_or(attrs.medical.physiotherapy);
        attrs.medical.sports_science = r.sports_science.unwrap_or(attrs.medical.sports_science);
        attrs
    }
}
