use super::KnownPlayers;
use super::routes::StaffGetRoutes;
use crate::I18nManager;
use crate::i18n::SUPPORTED_LANG_CODES;
use crate::player::get::tests::ProfileFixture;
use crate::staff::StaffIdentity;
use crate::staff::personal::routes::StaffPersonalRoutes;
use crate::teams::staff::routes::TeamStaffRoutes;
use chrono::Duration;
use core::club::mind::organs::memory::MindClock;
use core::club::staff::coach::dossier::{MedalFlags, PlayerDossier, ScarFlags, SeparationCause};
use core::club::staff::{StaffAppointment, StaffOrigin, StaffTitle};
use core::shared::FullName;
use core::{
    SimulatorData, StaffClubContract, StaffCollection, StaffPosition, StaffStatus, StaffStub,
    TeamType,
};
use database::DatabaseLoader;
use std::collections::HashSet;

struct StaffProfile;

impl StaffProfile {
    fn remember(data: &mut SimulatorData, record: PlayerDossier) {
        let day = MindClock::day(data.date.date());
        let coach = data
            .team_mut(ProfileFixture::U20)
            .unwrap()
            .staffs
            .find_mut(1)
            .unwrap();
        assert!(coach.dossiers.insert(record, day));
    }

    fn imported(id: u32) -> SimulatorData {
        let mut data = ProfileFixture::fiorentina();
        let mut staff = StaffStub::build();
        staff.id = id;
        staff.origin = StaffOrigin::Imported {
            birthday_known: false,
        };
        staff.full_name = FullName::new("Single".into(), String::new());
        staff.country_id = 88;
        data.add_country_info(
            88,
            "sn".into(),
            "senegal".into(),
            "Senegal".into(),
            0,
            500,
            Default::default(),
        );
        let mut contract = StaffClubContract::new(
            20000,
            data.date.date() + Duration::days(365),
            StaffPosition::Physio,
            StaffStatus::Active,
        );
        contract.appointment = Some(StaffAppointment {
            title: StaffTitle::Doctor,
            squad: None,
        });
        staff.contract = Some(contract);
        data.team_mut(ProfileFixture::U20).unwrap().staffs = StaffCollection::new(vec![staff]);
        data.reconcile_indexes();
        data
    }

    fn render(mut data: SimulatorData, lang: &str) -> String {
        let mut coach = StaffStub::build();
        coach.id = 19;
        coach.country_id = 1;
        coach.contract = Some(StaffClubContract::new(
            20_000,
            data.date.date() + Duration::days(365),
            StaffPosition::Coach,
            StaffStatus::Active,
        ));
        let squad = data.team_mut(ProfileFixture::U20).unwrap();
        squad.staffs = StaffCollection::new(vec![coach]);
        data.reconcile_indexes();
        ProfileFixture::get(data, StaffGetRoutes::router(), format!("/{lang}/staff/19"))
    }
}

#[test]
fn all_imported_posts_resolve_in_each_language() {
    let data = DatabaseLoader::load();
    let titles = data
        .clubs
        .iter()
        .flat_map(|club| data.staff_odb.for_club(club.id))
        .map(|r| r.position)
        .collect::<HashSet<_>>();
    assert_eq!(titles.len(), 25);
    let catalog = I18nManager::new();
    for &lang in SUPPORTED_LANG_CODES {
        let i18n = catalog.for_lang(lang);
        for &title in &titles {
            let key = StaffAppointment { title, squad: None }.title_key();
            assert_ne!(i18n.t(key), key, "{lang} {title:?}");
        }
    }
}

#[test]
fn roster_and_profile_tabs_agree_on_the_appointment() {
    let mut data = StaffProfile::imported(1);
    let roster = ProfileFixture::get(
        data.clone(),
        TeamStaffRoutes::router(),
        "/en/teams/fiorentina-u20/staff".into(),
    );
    let overview =
        ProfileFixture::get(data.clone(), StaffGetRoutes::router(), "/en/staff/1".into());
    let personal = ProfileFixture::get(
        data.clone(),
        StaffPersonalRoutes::router(),
        "/en/staff/1/personal".into(),
    );
    for html in [&roster, &overview, &personal] {
        assert!(html.contains("Doctor"));
        assert!(html.contains("20.0K per year"));
        assert!(html.contains("18.06.2031"));
    }
    assert!(roster.contains("Medical"));
    assert!(roster.contains(r#"href="/en/staff/1">Single</a>"#));
    assert!(roster.contains(r#"class="st-age">Unknown"#));
    assert!(overview.contains("Age: Unknown"));
    assert!(overview.contains(r#"class="fm-sp-detail d-lg-none">Single</strong>"#));
    assert!(overview.contains(r#"class="fm-sp-detail">Unknown</span>"#));
    assert!(overview.contains(r#"href="/en/teams/fiorentina">Fiorentina</a>"#));
    assert!(overview.contains("Fiorentina U20"));
    for html in [&overview, &roster] {
        assert!(html.contains(r#"href="/en/countries/senegal""#));
        assert!(html.contains(r#"flag-sn" title="Senegal""#));
    }
    assert!(overview.contains("https://open-football.org/player/1.png"));
    assert!(!overview.contains("/api/players/1/face.svg"));
    let employee = data
        .team_mut(ProfileFixture::U20)
        .unwrap()
        .staffs
        .find_mut(1)
        .unwrap();
    employee
        .contract
        .as_mut()
        .unwrap()
        .reassign(StaffPosition::Coach);
    let es = I18nManager::new().for_lang("es");
    assert_eq!(StaffIdentity::role(employee, &es), es.t("staff_coach"));
    let moved = ProfileFixture::get(
        data,
        TeamStaffRoutes::router(),
        "/es/teams/fiorentina-u20/staff".into(),
    );
    assert!(moved.contains(r#"href="/es/staff/1">Single</a>"#));
    assert!(moved.contains(es.t("staff_coach")));
}

#[test]
fn only_imported_staff_request_photographs() {
    let mut data = StaffProfile::imported(6701089);
    let employee = data
        .team_mut(ProfileFixture::U20)
        .unwrap()
        .staffs
        .find_mut(6701089)
        .unwrap();
    employee.full_name = FullName::new("Mikel".into(), "Arteta".into());
    let html = ProfileFixture::get(data, StaffGetRoutes::router(), "/en/staff/6701089".into());
    assert!(
        html.contains(r#"src="https://open-football.org/player/6701089.png" alt="Mikel Arteta""#)
    );
    assert!(html.contains("DF11 Faces"));
    assert!(html.contains(r#"onerror="this.remove()""#));
    assert!(!html.contains("/api/players/6701089/face.svg"));
    let generated = StaffProfile::render(ProfileFixture::fiorentina(), "en");
    assert!(generated.contains("fm-sp-portrait") && generated.contains("fa-user"));
    assert!(!generated.contains("open-football.org/player/"));
    assert!(!generated.contains("DF11 Faces"));
}

#[test]
fn empty_and_unresolvable_dossiers_hide_the_panel() {
    let mut data = StaffProfile::imported(1);
    let empty = ProfileFixture::get(data.clone(), StaffGetRoutes::router(), "/en/staff/1".into());
    let day = MindClock::day(data.date.date());
    StaffProfile::remember(&mut data, PlayerDossier::opened(999, 1, day));
    let missing = ProfileFixture::get(data, StaffGetRoutes::router(), "/en/staff/1".into());
    for html in [empty, missing] {
        assert!(!html.contains("fm-known-panel"));
        assert!(!html.contains("Players he knows"));
    }
}

#[test]
fn known_players_have_separate_relationships_and_marks() {
    let mut data = StaffProfile::imported(1);
    let mut retired = data.player(1).unwrap().clone();
    retired.id = 2;
    retired.full_name = FullName::new("Former".into(), "Player".into());
    data.country_mut(1).unwrap().retired_players.add(retired);
    data.reconcile_indexes();
    let day = MindClock::day(data.date.date());
    let mut current = PlayerDossier::opened(1, 1, day);
    current.add_matches(43);
    current.set_warmth(0.7);
    let mut former = PlayerDossier::opened(2, 1, day);
    former.close(SeparationCause::LoanEnded, 1, 30, day);
    former
        .medals
        .insert(MedalFlags::BIG_MATCH_PLAYER | MedalFlags::CORNERSTONE);
    former
        .scars
        .insert(ScarFlags::FRAGILE | ScarFlags::INDISCIPLINE);
    for record in [former, PlayerDossier::opened(999, 1, day), current] {
        StaffProfile::remember(&mut data, record);
    }
    let html = ProfileFixture::get(data.clone(), StaffGetRoutes::router(), "/en/staff/1".into());
    let panel = html
        .split_once("fm-known-panel")
        .unwrap()
        .1
        .split_once("</section>")
        .unwrap()
        .0;
    assert!(!panel.contains("fm-skills"));
    assert!(panel.contains(r#"aria-describedby="known-players-note""#));
    assert_eq!(panel.matches(r#"scope="col""#).count(), 5);
    assert_eq!(panel.matches(r#"scope="row""#).count(), 2);
    assert!(!panel.contains("/players/999"));
    let (active, retired) = panel.split_once(r#"href="/en/players/2""#).unwrap();
    assert!(active.contains("Alisherov") && active.contains("Working together now"));
    assert!(active.contains(r#"class="fm-known-count">43</td>"#));
    assert!(retired.contains("Former Player") && retired.contains("Loan ended"));
    for medal in ["Big-match player", "Built the side around him"] {
        assert!(retired.contains(&format!(r#"class="fm-known-medal">{medal}</span>"#)));
    }
    for scar in ["Indiscipline", "Rarely fit"] {
        assert!(retired.contains(&format!(r#"class="fm-known-scar">{scar}</span>"#)));
    }
    let de = ProfileFixture::get(data, StaffGetRoutes::router(), "/de/staff/1".into());
    assert!(de.contains(r#"href="/de/players/1""#) && de.contains(r#"href="/de/players/2""#));
    assert!(
        de.contains(
            I18nManager::new()
                .for_lang("de")
                .t("staff_players_he_knows_note")
        )
    );
}

#[test]
fn known_players_show_the_warmest_24_breaking_ties_by_matches() {
    let mut data = StaffProfile::imported(1);
    let day = MindClock::day(data.date.date());
    let player = data.player(1).unwrap().clone();
    for id in 1..=26 {
        if id > 1 {
            let mut other = player.clone();
            other.id = id;
            data.team_mut(ProfileFixture::U20)
                .unwrap()
                .players
                .add(other);
        }
        let mut record = PlayerDossier::opened(id, 1, day);
        record.add_matches(id as u16);
        record.set_warmth(if id == 1 { 0.9 } else { 0.1 });
        StaffProfile::remember(&mut data, record);
    }
    data.reconcile_indexes();
    let coach = data.staff_with_team(1).unwrap().0;
    let rows = KnownPlayers::of(coach, &data, data.date.date());
    assert_eq!(rows.len(), 24);
    assert_eq!(rows[0].id, 1);
    assert!(rows[1..].iter().map(|row| row.id).eq((4..=26).rev()));
}

#[test]
fn contracted_to_links_main_while_the_coach_stays_with_the_u20s() {
    let html = StaffProfile::render(ProfileFixture::fiorentina(), "en");
    assert!(html.contains(r#"Contracted to <a href="/en/teams/fiorentina">Fiorentina</a></span>"#));
    assert!(html.contains(" - Fiorentina U20 |"));
    assert!(html.contains(r#"href="/en/teams/fiorentina-u20">Fiorentina U20 Under 20s</a>"#));
    let nav = html.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(nav.contains(r#"<li class="active"> <a href="/en/teams/fiorentina-u20">"#));
}

#[test]
fn contracted_to_uses_the_localized_main_link_for_a_b_team_coach() {
    let mut data = ProfileFixture::fiorentina();
    let squad = data.team_mut(ProfileFixture::U20).unwrap();
    squad.team_type = TeamType::B;
    squad.name = "Viola B".into();
    squad.slug = "viola-b".into();
    let html = StaffProfile::render(data.clone(), "es");
    assert!(html.contains(r#"Contratado en <a href="/es/teams/fiorentina">Fiorentina</a></span>"#));
    assert!(html.contains(r#"href="/es/teams/viola-b">Viola B"#));

    data.team_mut(ProfileFixture::MAIN).unwrap().slug.clear();
    let html = StaffProfile::render(data.clone(), "es");
    assert!(html.contains("Contratado en Fiorentina</span>"));

    data.club_mut(1).unwrap().teams.teams.pop();
    let html = StaffProfile::render(data, "es");
    assert!(html.contains("Contratado en Desconocido</span>"));
}
