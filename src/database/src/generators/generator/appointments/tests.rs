use super::Appointments;
use crate::loaders::CompiledDatabase;
use crate::{DatabaseGenerator, DatabaseLoader, OdbStaff, WorldStart};
use chrono::NaiveDate;
use core::transfers::scouting::desk::StaffIdSequence;
use core::{StaffPosition, TeamType};
use serde_json::{from_value, json};
use std::collections::{HashMap, HashSet};
use std::ptr;

struct Fixture;
impl Fixture {
    fn sides(types: &[TeamType]) -> Appointments {
        Appointments {
            teams: types
                .iter()
                .enumerate()
                .map(|(i, &t)| (t, (i as u32, 3000)))
                .collect(),
        }
    }

    fn manager(id: u32, side: Option<&str>, hint: Option<&str>) -> OdbStaff {
        from_value(
            json!({"id":id,"first_name":"Sam","last_name":"","country_id":1,"club_id":100,
            "position":"Manager","squad":side,"team_type_hint":hint}),
        )
        .unwrap()
    }
}

#[test]
fn placement_respects_hints_and_uses_only_existing_squads() {
    use TeamType::*;
    let sides = Fixture::sides(&[Main, U18, U20, B, Second]);
    for (squad, hint, expected) in [
        (Some("U20"), Some("B"), B),
        (Some("Reserves"), Some("Second"), Second),
        (Some("U19"), None, U20),
        (Some("U18"), None, U18),
        (Some("U18"), Some("U21"), U18),
        (Some("U23"), None, U20),
        (Some("Reserves"), None, B),
        (None, Some("Second"), Second),
        (None, None, Main),
    ] {
        assert_eq!(sides.placement(&Fixture::manager(1, squad, hint)), expected);
    }
    let reserves = Fixture::manager(1, Some("Reserves"), None);
    let youth = Fixture::manager(2, Some("U18"), None);
    assert_eq!(
        Fixture::sides(&[Main, B, Reserve]).placement(&reserves),
        Reserve
    );
    assert_eq!(Fixture::sides(&[Main, U18, U21]).placement(&reserves), U21);
    assert_eq!(Fixture::sides(&[Main, Second]).placement(&youth), Second);
    assert_eq!(Fixture::sides(&[Main]).placement(&youth), Main);
    assert_eq!(Fixture::sides(&[Main]).placement(&reserves), Main);
    assert_eq!(
        youth
            .hire(WorldStart::date(), 5000, false)
            .contract
            .unwrap()
            .position,
        StaffPosition::YouthCoach
    );
}

#[test]
fn only_the_latest_senior_manager_wins_the_seat() {
    let source = CompiledDatabase::get();
    let teams = &source.clubs.iter().find(|c| c.id == 602).unwrap().teams;
    let mut rows = [1, 8, 7, 2].map(|id| Fixture::manager(id, None, None));
    rows[1].contract.started = NaiveDate::from_ymd_opt(2026, 1, 1);
    rows[2].contract.started = rows[1].contract.started;
    rows[3].contract.started = NaiveDate::from_ymd_opt(2025, 1, 1);
    let members = Appointments::for_club(teams, &rows.each_ref(), WorldStart::date());
    let squad = members.values().next().unwrap();
    assert_eq!(squad.len(), 4);
    for member in squad {
        let c = member.contract.as_ref().unwrap();
        assert_eq!(
            c.position,
            if member.id == 7 {
                StaffPosition::Manager
            } else {
                StaffPosition::Coach
            }
        );
        assert_eq!(c.appointment.unwrap().position(), StaffPosition::Manager);
    }
}

#[test]
#[ignore = "full embedded world and index reconciliation, run in a separate process"]
fn opening_staff_census() {
    let db = DatabaseLoader::load();
    let source = CompiledDatabase::get();
    let employers: HashMap<_, _> = source.staff.iter().map(|s| (s.id, s.club_id)).collect();
    assert_eq!((source.staff.len(), employers.len()), (40390, 40390));
    let maximum = db.staff_odb.max_staff_id().unwrap();
    let overlaps = db
        .players_odb
        .as_ref()
        .unwrap()
        .records()
        .filter(|p| employers.contains_key(&p.id))
        .map(|p| p.id)
        .collect::<HashSet<_>>();
    assert_eq!(overlaps.len(), 638);
    let mut world = DatabaseGenerator::generate(&db);
    world.reconcile_indexes();
    let mut ids = HashSet::new();
    let mut imported = HashSet::new();
    let mut with_staff = 0;
    let mut pairs = 0;
    for club in &db.clubs {
        let rows = db.staff_odb.for_club(club.id);
        with_staff += usize::from(!rows.is_empty());
        let runtime = world.club(club.id).unwrap();
        for team in runtime.teams.iter() {
            let main = team.team_type == TeamType::Main;
            assert_eq!(
                team.staffs
                    .iter()
                    .filter(|s| s.contract.as_ref().unwrap().position == StaffPosition::Manager)
                    .count(),
                usize::from(main)
            );
            assert!(!team.staffs.is_empty());
            if main {
                assert!(team.staffs.goalkeeper_coach().is_some());
            }
            let mut wages = 0u64;
            for staff in team.staffs.iter() {
                assert!(ids.insert(staff.id), "duplicate staff ID {}", staff.id);
                let contract = staff.contract.as_ref().unwrap();
                wages += u64::from(contract.salary);
                if !staff.origin.is_imported() {
                    assert!(staff.id > maximum);
                    continue;
                }
                assert_eq!(employers[&staff.id], club.id);
                assert!(contract.expired > world.date.date() && contract.salary > 0);
                assert!(imported.insert(staff.id));
                let (found, assigned) = world.staff_with_team(staff.id).unwrap();
                assert!(ptr::eq(staff, found));
                assert_eq!(assigned.id, team.id);
                if overlaps.contains(&staff.id)
                    && let Some(player) = world.player(staff.id)
                {
                    assert_eq!(player.id, staff.id);
                    pairs += 1;
                }
            }
            assert_eq!(u64::from(team.staffs.get_annual_salary()), wages);
        }
        assert!(rows.iter().all(|s| imported.contains(&s.id)));
    }
    assert_eq!((with_staff, db.clubs.len() - with_staff), (1982, 93));
    assert_eq!(
        (imported.len(), source.staff.len() - imported.len()),
        (40195, 195)
    );
    assert_eq!(pairs, 634);
    assert!(StaffIdSequence::next() > *ids.iter().max().unwrap());
    println!(
        "{} playable staff, {} generated, {pairs} live player/staff pairs",
        imported.len(),
        ids.len() - imported.len()
    );
}
