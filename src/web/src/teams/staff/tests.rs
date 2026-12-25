use super::StaffGroup;
use super::routes::TeamStaffRoutes;
use crate::I18nManager;
use crate::player::get::tests::ProfileFixture;
use crate::shared::performance_fixture::PerformanceFixture;
use chrono::NaiveDate;
use core::club::staff::{StaffAppointment, StaffOrigin, StaffTitle};
use core::shared::FullName;
use core::{
    PlayerPositionType, SimulatorData, Staff, StaffClubContract, StaffCollection, StaffPosition,
    StaffStatus, StaffStub, TeamType,
};

struct Roster;

impl Roster {
    fn employee(id: u32, last: &str, position: StaffPosition) -> Staff {
        let mut staff = StaffStub::build();
        staff.id = id;
        staff.birth_date = NaiveDate::from_ymd_opt(1983, 5, 6).unwrap();
        staff.full_name = FullName::new("Sam".into(), last.into());
        staff.country_id = 1;
        staff.contract = Some(StaffClubContract::new(
            20_000,
            NaiveDate::from_ymd_opt(2030, 12, 31).unwrap(),
            position,
            StaffStatus::Active,
        ));
        staff
    }

    fn data(staff: Vec<Staff>) -> SimulatorData {
        let mut data = ProfileFixture::fiorentina();
        data.team_mut(ProfileFixture::MAIN).unwrap().staffs = StaffCollection::new(staff);
        data.reconcile_indexes();
        data
    }

    fn groups(staff: Vec<Staff>) -> Vec<StaffGroup> {
        let data = Self::data(staff);
        StaffGroup::collect(
            &data,
            data.team(ProfileFixture::MAIN).unwrap(),
            &I18nManager::new().for_lang("en"),
        )
    }

    fn page(data: SimulatorData, team: &str) -> String {
        ProfileFixture::get(
            data,
            TeamStaffRoutes::router(),
            format!("/en/teams/{team}/staff"),
        )
    }

    fn review_keepers(data: &mut SimulatorData) {
        let squad = data.team_mut(ProfileFixture::MAIN).unwrap();
        for id in [21, 22] {
            squad.players.add(PerformanceFixture::player(
                id,
                "Keeper",
                PlayerPositionType::Goalkeeper,
            ));
        }
        data.reconcile_indexes();
        let date = data.date.date();
        data.club_mut(1)
            .unwrap()
            .review_goalkeeping_department(date);
    }
}

#[test]
fn department_order_is_independent_of_collection_order() {
    use StaffPosition::*;
    let mut owner = Roster::employee(10, "Zed", Chairman);
    owner.contract.as_mut().unwrap().appointment = Some(StaffAppointment {
        title: StaffTitle::Owner,
        squad: None,
    });
    let mut staff = vec![
        Roster::employee(2, "Able", AssistantManager),
        Roster::employee(5, "Zed", Coach),
        Roster::employee(4, "Bell", Coach),
        Roster::employee(3, "Bell", Coach),
        Roster::employee(1, "Zen", Manager),
        Roster::employee(7, "Able", Scout),
        Roster::employee(6, "Zen", ChiefScout),
        Roster::employee(9, "Able", Physio),
        Roster::employee(8, "Zen", HeadOfPhysio),
        Roster::employee(11, "Able", Chairman),
        Roster::employee(13, "Acting", CaretakerManager),
        owner,
        Roster::employee(12, "Unattached", Free),
        StaffStub::build(),
    ];
    for _ in 0..2 {
        let groups = Roster::groups(staff.clone());
        let ids: Vec<_> = groups
            .iter()
            .map(|g| g.members.iter().map(|m| m.id).collect::<Vec<_>>())
            .collect();
        assert_eq!(
            ids,
            [
                vec![1, 2, 13],
                vec![10, 11],
                vec![3, 4, 5],
                vec![6, 7],
                vec![8, 9]
            ]
        );
        assert_eq!(groups[1].members[0].role, "Owner");
        staff.reverse();
    }
}

#[test]
fn grouped_cards_preserve_appointment_and_profile_details() {
    let mut doctor = Roster::employee(1, "", StaffPosition::Physio);
    doctor.origin = StaffOrigin::Imported {
        birthday_known: false,
    };
    doctor.contract.as_mut().unwrap().appointment = Some(StaffAppointment {
        title: StaffTitle::Doctor,
        squad: None,
    });
    let mut physio = Roster::employee(2, "Zed", StaffPosition::Physio);
    let job = physio.contract.as_mut().unwrap();
    job.salary = 20_001;
    job.expired = NaiveDate::from_ymd_opt(2031, 1, 1).unwrap();
    let groups = Roster::groups(vec![physio, doctor]);
    assert_eq!(groups.len(), 1);
    let [first, second] = groups[0].members.as_slice() else {
        panic!("expected both employees")
    };
    assert_eq!((&*first.role, &*second.role), ("Doctor", "Physio"));
    assert_eq!((&*first.last_name, &*first.first_name), ("Sam", ""));
    assert_eq!((first.age, second.age), (None, Some(47)));
    assert_eq!(first.wage, second.wage);
    assert!(first.contract_end < second.contract_end);
    assert!(first.imported);
    assert!(!second.imported);
}

#[test]
fn roster_uses_the_staff_profile_photos_and_omits_empty_departments() {
    let mut manager = Roster::employee(6701089, "Arteta", StaffPosition::Manager);
    manager.full_name = FullName::new("Mikel".into(), "Arteta".into());
    manager.origin = StaffOrigin::Imported {
        birthday_known: true,
    };
    let data = Roster::data(vec![
        Roster::employee(5, "Scout", StaffPosition::Scout),
        manager,
    ]);
    let html = Roster::page(data, "fiorentina");
    assert_eq!(html.matches(r#"class="staff-node""#).count(), 2);
    assert_eq!(
        html.matches(r#"class="fm-ph-photo-frame fm-sp-portrait""#)
            .count(),
        2
    );
    assert_eq!(html.matches("https://open-football.org/player/").count(), 1);
    assert!(html.contains(r#"src="https://open-football.org/player/6701089.png""#));
    assert!(html.contains(r#"href="/en/staff/6701089">Mikel Arteta</a>"#));
    assert_eq!(
        html.matches(r#"class="staff-name stretched-link" target="_new" rel="noopener""#)
            .count(),
        2
    );
    assert!(!html.contains(r#"aria-haspopup="dialog""#));
    assert!(!html.contains("/api/players/"));
    assert_eq!(html.matches("DF11 Faces").count(), 1);
    assert!(html.contains(r#"id="staff_group_scouting""#));
    assert!(!html.contains(r#"id="staff_group_coaching""#));
    assert!(!html.contains(r#"id="staff_ownership_directors""#));
}

#[test]
fn coach_portraits_show_the_role_and_localized_age_above_the_name() {
    let mut coach = Roster::employee(2, "Keeper", StaffPosition::GoalkeeperCoach);
    coach.birth_date = NaiveDate::from_ymd_opt(1989, 5, 6).unwrap();
    let data = Roster::data(vec![
        coach,
        Roster::employee(1, "Lead", StaffPosition::Manager),
    ]);
    for (lang, role, age) in [
        ("en", "Goalkeeper Coach", "yrs"),
        ("ru", "Тренер вратарей", "год"),
    ] {
        let html = ProfileFixture::get(
            data.clone(),
            TeamStaffRoutes::router(),
            format!("/{lang}/teams/fiorentina/staff"),
        );
        assert_eq!(html.matches(r#"class="sq-card-meta""#).count(), 2);
        assert_eq!(html.matches(r#"class="sq-card-age""#).count(), 2);
        let coach = html.split_once(r#"id="staff_group_coaching""#).unwrap().1;
        let (photo, rest) = coach.split_once(r#"<div class="sq-card-meta">"#).unwrap();
        assert!(photo.contains("fm-sp-portrait"));
        let (caption, below) = rest.split_once("</div>").unwrap();
        assert!(caption.contains(&format!(r#"class="sq-card-position">{role}</span>"#)));
        assert!(caption.contains(&format!("<b>41</b> {age}</span>")));
        assert!(below.contains(&format!(r#"href="/{lang}/staff/2">Sam Keeper</a>"#)));
    }
}

#[test]
fn staff_page_starts_with_management_and_lists_each_department_without_sorting_controls() {
    use StaffPosition::*;
    let data = Roster::data(vec![
        Roster::employee(7, "Medical", Physio),
        Roster::employee(3, "Director", Director),
        Roster::employee(2, "Assistant", AssistantManager),
        Roster::employee(6, "Scout", Scout),
        Roster::employee(4, "Coach", Coach),
        Roster::employee(5, "Fitness", FitnessCoach),
        Roster::employee(1, "Manager", Manager),
    ]);
    let html = Roster::page(data, "fiorentina");
    let lists: Vec<_> = html
        .split(r#"<ul class="staff-row">"#)
        .skip(1)
        .map(|part| part.split_once("</ul>").unwrap().0)
        .collect();
    assert_eq!(lists.len(), 5);
    for (list, ids) in lists.iter().zip([&[1, 2][..], &[3], &[5, 4], &[6], &[7]]) {
        assert_eq!(list.matches(r#"class="staff-node""#).count(), ids.len());
        for id in ids {
            assert!(list.contains(&format!(r#"href="/en/staff/{id}""#)));
        }
    }
    let page = html
        .split_once(r#"<div class="fm-page">"#)
        .unwrap()
        .1
        .rsplit_once("</section>")
        .unwrap()
        .0;
    let roster = page
        .trim_start()
        .strip_prefix(r#"<div class="fm-staff-roster">"#)
        .expect("the staff groups should start immediately below the team tabs");
    let management = roster.split_once("</section>").unwrap().0;
    assert!(
        management
            .trim_start()
            .starts_with(r#"<section class="staff-department staff-leaders""#)
    );
    assert!(management.contains("Management <small>2</small>"));
    assert!(!page.contains("<button"));
    assert!(!page.contains("<select"));
    assert!(!page.contains("data-sort="));
    assert!(html.contains("Coaching <small>2</small>"));
}

#[test]
fn youth_manager_precedes_the_assistant_on_their_own_squad() {
    let mut data = Roster::data(vec![]);
    let mut manager = Roster::employee(11, "Young", StaffPosition::YouthCoach);
    manager.contract.as_mut().unwrap().appointment = Some(StaffAppointment {
        title: StaffTitle::Manager,
        squad: Some(TeamType::U20),
    });
    data.team_mut(ProfileFixture::U20).unwrap().staffs = StaffCollection::new(vec![
        Roster::employee(12, "Able", StaffPosition::AssistantManager),
        Roster::employee(13, "Bell", StaffPosition::YouthCoach),
        manager,
    ]);
    data.reconcile_indexes();
    let html = Roster::page(data, "fiorentina-u20");
    let (leaders, coaches) = html.split_once(r#"id="staff_group_coaching""#).unwrap();
    let manager = leaders.find(r#"href="/en/staff/11""#).unwrap();
    assert!(manager < leaders.find(r#"href="/en/staff/12""#).unwrap());
    assert!(coaches.contains(r#"href="/en/staff/13""#));
}

#[test]
fn keeper_review_stays_outside_the_roster_and_off_the_youth_page() {
    let mut data = Roster::data(vec![
        Roster::employee(7, "Manager", StaffPosition::Manager),
        Roster::employee(8, "Specialist", StaffPosition::GoalkeeperCoach),
    ]);
    let initial = Roster::page(data.clone(), "fiorentina");
    assert!(!initial.contains("Goalkeeping department"));
    Roster::review_keepers(&mut data);
    let reviewed = Roster::page(data.clone(), "fiorentina");
    let (roster, keepers) = reviewed.split_once("Goalkeeping department").unwrap();
    assert_eq!(roster.matches(r#"class="staff-node""#).count(), 2);
    assert!(keepers.contains(r#"href="/en/staff/8""#));
    for id in [21, 22] {
        assert!(keepers.contains(&format!(r#"href="/en/players/{id}""#)));
    }
    let youth = Roster::page(data, "fiorentina-u20");
    assert!(youth.contains("No staff members"));
    assert!(!youth.contains("Goalkeeping department"));
    assert!(!youth.contains("staff-order"));
    assert!(!youth.contains("staff-department"));
}
