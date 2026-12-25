use crate::OdbStaff;
use crate::loaders::CompiledDatabase;
use chrono::NaiveDate;
use core::club::staff::{StaffAppointment, StaffTitle};
use core::context::SimulationContext;
use core::{StaffPosition, StaffStatus, TeamType};
use serde_json::{from_value, json};
use std::collections::HashSet;

struct Fixture;

impl Fixture {
    fn opening() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 8, 1).unwrap()
    }

    fn sparse() -> OdbStaff {
        from_value(
            json!({"id":19,"first_name":"Single","last_name":"","country_id":12,"club_id":41,
            "position":"Scout","attrs":{"staff":{"judging_player_ability":1}}}),
        )
        .unwrap()
    }
}

#[test]
fn all_supplied_titles_have_duties_and_distinct_labels() {
    use StaffTitle::*;
    let titles = CompiledDatabase::get()
        .staff
        .iter()
        .map(|r| r.position)
        .collect::<HashSet<_>>();
    let groups: &[(StaffPosition, &[StaffTitle])] = &[
        (StaffPosition::Manager, &[Manager]),
        (StaffPosition::Coach, &[Coach, SetPieceCoach]),
        (StaffPosition::AssistantManager, &[AssistantManager]),
        (StaffPosition::FitnessCoach, &[FitnessCoach]),
        (StaffPosition::GoalkeeperCoach, &[GoalkeeperCoach]),
        (
            StaffPosition::HeadOfYouthDevelopment,
            &[HeadOfYouthDevelopment],
        ),
        (StaffPosition::ChiefScout, &[ChiefScout]),
        (StaffPosition::Scout, &[Scout]),
        (StaffPosition::Physio, &[Physio, Doctor, SportsScientist]),
        (
            StaffPosition::HeadOfPhysio,
            &[HeadOfPhysio, HeadDoctor, HeadOfSportsScience],
        ),
        (StaffPosition::Chairman, &[Chairman, Owner]),
        (StaffPosition::Director, &[Director, LoanManager]),
        (StaffPosition::ManagingDirector, &[ManagingDirector]),
        (
            StaffPosition::DirectorOfFootball,
            &[DirectorOfFootball, TechnicalDirector],
        ),
        (
            StaffPosition::DataAnalyst,
            &[
                HeadPerformanceAnalyst,
                PerformanceAnalyst,
                RecruitmentAnalyst,
            ],
        ),
    ];
    let mut keys = HashSet::new();
    for (duty, names) in groups {
        for &title in *names {
            let job = StaffAppointment { title, squad: None };
            assert!(titles.contains(&title));
            assert_eq!(job.position(), *duty);
            assert!(keys.insert(job.title_key()));
        }
    }
    assert_eq!(keys.len(), titles.len());
    for (side, duty) in [
        (TeamType::U18, StaffPosition::YouthCoach),
        (TeamType::U19, StaffPosition::U19Manager),
        (TeamType::U21, StaffPosition::U21Manager),
        (TeamType::Second, StaffPosition::Coach),
    ] {
        assert_eq!(
            StaffAppointment {
                title: Manager,
                squad: Some(side)
            }
            .position(),
            duty
        );
    }
}

#[test]
fn arteta_keeps_supplied_ratings_and_future_start_is_active() {
    let source = CompiledDatabase::get()
        .staff
        .iter()
        .find(|r| r.id == 6701089)
        .unwrap();
    let manager = source.hire(Fixture::opening(), 9000, true);
    assert_eq!(manager.id, 6701089);
    assert!(manager.origin.is_imported() && manager.origin.birthday_known());
    assert_eq!(
        manager.birth_date,
        NaiveDate::from_ymd_opt(1982, 3, 26).unwrap()
    );
    let p = manager.attributes;
    assert_eq!(
        [
            p.adaptability,
            p.ambition,
            p.controversy,
            p.loyalty,
            p.pressure,
            p.professionalism,
            p.sportsmanship,
            p.temperament
        ],
        [17., 18., 7., 17., 14., 19., 12., 14.]
    );
    let a = manager.staff_attributes;
    assert_eq!(
        (
            a.mental.man_management,
            a.mental.motivating,
            a.mental.adaptability
        ),
        (16, 19, 17)
    );
    assert_eq!(
        (
            a.knowledge.tactical_knowledge,
            a.knowledge.judging_player_ability,
            a.knowledge.judging_player_potential
        ),
        (17, 16, 15)
    );
    assert_eq!(
        (
            a.goalkeeping.handling,
            a.goalkeeping.distribution,
            a.goalkeeping.shot_stopping
        ),
        (1, 1, 1)
    );
    assert_eq!(
        (a.coaching.attacking, a.coaching.working_with_youngsters),
        (14, 15)
    );
    let c = manager.contract.unwrap();
    assert_eq!(
        (c.status, c.position, c.salary),
        (StaffStatus::Active, StaffPosition::Manager, 19_500_000)
    );
    assert_eq!(c.expired, NaiveDate::from_ymd_opt(2030, 6, 30).unwrap());
    assert!(source.contract.started.unwrap() > Fixture::opening());
}

#[test]
fn sparse_ratings_are_repeatable_and_preserve_known_fields() {
    let mut row = Fixture::sparse();
    let hire = |row: &OdbStaff| row.hire(Fixture::opening(), 3300, false);
    let first = hire(&row);
    let next = hire(&row);
    assert_eq!(first.full_name.to_string().trim(), "Single");
    assert!(!first.origin.birthday_known());
    assert_eq!(first.birth_date, next.birth_date);
    assert_eq!(
        first.contract.unwrap().salary,
        next.contract.unwrap().salary
    );
    assert_eq!(first.staff_attributes.knowledge.judging_player_ability, 1);
    assert_eq!(
        format!("{:?}", first.staff_attributes),
        format!("{:?}", next.staff_attributes)
    );
    row.attrs.staff.physiotherapy = Some(19);
    row.attrs.staff.sports_science = Some(14);
    row.attrs.staff.judging_player_data = Some(18);
    let a = hire(&row).staff_attributes;
    assert_eq!(
        (
            a.medical.physiotherapy,
            a.medical.sports_science,
            a.data_analysis.judging_player_data
        ),
        (19, 14, 18)
    );
}

#[test]
fn missing_and_stale_terms_last_until_the_next_june_only() {
    let day = Fixture::opening();
    let end = NaiveDate::from_ymd_opt(2027, 6, 30).unwrap();
    for expiry in [None, Some(day), NaiveDate::from_ymd_opt(2025, 6, 30)] {
        let mut row = Fixture::sparse();
        row.contract.expiration = expiry;
        if expiry.is_some() {
            row.contract.salary = Some(0);
        }
        let c = row.hire(day, 0, false).contract.unwrap();
        assert_eq!(c.expired, end);
        assert!(c.salary > 0);
        assert!(!c.is_expired(&SimulationContext::new(day.and_hms_opt(0, 0, 0).unwrap())));
        assert!(c.is_expired(&SimulationContext::new(end.and_hms_opt(0, 0, 0).unwrap())));
        assert_eq!(row.contract.expiration, expiry);
    }
}
