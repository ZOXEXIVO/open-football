use super::routes::StaffGetRoutes;
use crate::player::get::tests::ProfileFixture;
use chrono::Duration;
use core::{
    SimulatorData, StaffClubContract, StaffCollection, StaffPosition, StaffStatus, StaffStub,
    TeamType,
};

struct StaffProfile;

impl StaffProfile {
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
