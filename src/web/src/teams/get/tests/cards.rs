use super::super::routes::TeamGetRoutes;
use super::super::{CardGroup, SquadView, TeamGetPage};
use super::SquadPage;
use crate::face::{FACE_VERSION, PHOTO_LIBRARY};
use crate::player::get::tests::ProfileFixture;
use crate::shared::performance_fixture::PerformanceFixture;
use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode};
use chrono::Duration;
use core::{
    Player, PlayerClubContract, PlayerPosition, PlayerPositionType, PlayerStatusType, SimulatorData,
};
use tokio::runtime::Builder;
use tower::ServiceExt;

struct Roster;

impl Roster {
    fn world() -> SimulatorData {
        use PlayerPositionType::*;
        let mut data = ProfileFixture::fiorentina();
        let today = data.date.date();
        let end = today + Duration::days(60);
        let mut versatile = PerformanceFixture::player(2, "Versatile", MidfielderCenter);
        versatile.positions.positions.push(PlayerPosition {
            position: DefenderCenter,
            level: 12,
        });
        let mut retired = PerformanceFixture::player(3, "Retired", DefenderLeft);
        retired.statuses.add(today, PlayerStatusType::Ret);
        let mut incoming = PerformanceFixture::player(4, "Incoming", Goalkeeper);
        incoming.contract_loan = Some(PlayerClubContract::new_loan(1000, end, 2, 20, 1));
        let keeper = PerformanceFixture::player(5, "Keeper", Goalkeeper);
        data.team_mut(ProfileFixture::MAIN)
            .unwrap()
            .players
            .add_range(vec![versatile, retired, keeper, incoming]);

        // The U20 side fields the player on loan from the main squad.
        data.player_mut(1).unwrap().contract_loan = Some(PlayerClubContract::new_loan(
            1000,
            end,
            1,
            ProfileFixture::MAIN,
            1,
        ));
        data.reconcile_indexes();
        data
    }
}

#[test]
fn cards_match_list_membership_and_stable_position_order() {
    let data = Roster::world();
    let team = data.team(ProfileFixture::MAIN).unwrap();
    let rows = TeamGetPage::players(&data, team, 0);
    let groups = CardGroup::collect(&data, team);
    let list: Vec<_> = rows.iter().map(|row| row.identity.id).collect();
    let cards: Vec<_> = groups.iter().flat_map(|group| &group.players).collect();
    assert_eq!(list, [5, 4, 2, 1]);
    assert!(rows[1].is_loan);
    assert!(rows[3].is_loaned_out);
    assert_eq!(cards.iter().map(|card| card.id).collect::<Vec<_>>(), list);
    assert_eq!(
        groups
            .iter()
            .map(|group| (group.heading, group.players.len()))
            .collect::<Vec<_>>(),
        [
            ("squad_goalkeepers", 2),
            ("squad_midfielders", 1),
            ("squad_forwards", 1)
        ]
    );
    for (row, card) in rows.iter().zip(cards) {
        assert_eq!(card.slug, row.identity.slug);
        assert_eq!(card.position, row.identity.position);
        assert_eq!(card.age, row.identity.age);
        assert_eq!(card.country_slug, "russia");
        assert_eq!(card.generated, data.player(card.id).unwrap().is_generated());
    }
}

#[test]
fn squad_routes_keep_the_selected_team_and_reject_unknown_slugs() {
    Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async {
            let router = TeamGetRoutes::router().with_state(ProfileFixture::state(Roster::world()));
            for slug in ["fiorentina", "unknown"] {
                for suffix in ["", "/cards"] {
                    let path = format!("/en/teams/{slug}{suffix}");
                    let request = Request::get(&path).body(Body::empty()).unwrap();
                    let response = router.clone().oneshot(request).await.unwrap();
                    if slug == "unknown" {
                        assert_eq!(response.status(), StatusCode::NOT_FOUND, "{path}");
                        continue;
                    }
                    assert_eq!(response.status(), StatusCode::OK, "{path}");
                    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
                    let html = String::from_utf8(body.to_vec()).unwrap();
                    assert!(html.contains(
                        r#"class="fm-tab active" href="/en/teams/fiorentina">Squad</a>"#
                    ));
                    let menu = html
                        .split_once(r#"<a href="/en/teams/fiorentina">"#)
                        .unwrap()
                        .0;
                    assert!(menu.trim_end().ends_with(r#"<li class="active">"#));
                    assert_eq!(html.matches("data-player-id=").count(), 4);
                }
            }
        });
}

#[test]
fn switch_preserves_the_team_and_language_and_selects_only_one_view() {
    let data = Roster::world();
    let slug = data.player(2).unwrap().slug();
    let base = "/ru/teams/fiorentina";
    let list = SquadPage::view(&data, ProfileFixture::MAIN, "ru", SquadView::List);
    let cards = SquadPage::view(&data, ProfileFixture::MAIN, "ru", SquadView::Cards);
    for (html, current, other) in [
        (
            &list,
            (base, "Данные"),
            ("/ru/teams/fiorentina/cards", "Портреты"),
        ),
        (
            &cards,
            ("/ru/teams/fiorentina/cards", "Портреты"),
            (base, "Данные"),
        ),
    ] {
        let switch = html
            .split_once(r#"<nav class="sq-switch""#)
            .unwrap()
            .1
            .split_once("</nav>")
            .unwrap()
            .0;
        assert_eq!(switch.matches("aria-current=").count(), 1);
        assert!(switch.contains(&format!(
            r#"href="{}" aria-current="page">{}</a>"#,
            current.0, current.1
        )));
        assert!(switch.contains(&format!(r#"href="{}">{}</a>"#, other.0, other.1)));
        assert!(html.contains(&format!(r#"href="/ru/players/{slug}""#)));
        assert!(html.contains(r#"href="/ru/countries/russia""#));
    }
    assert!(list.contains(r#"<table class="fm-squad">"#));
    assert_eq!(
        list.matches("<th ").count() + list.matches("<th>").count(),
        13
    );
    assert!(list.contains("sq-loan-out"));
    assert!(list.contains("sq-loan-in"));
    assert!(!list.contains("sq-card"));
    assert!(!list.contains(PHOTO_LIBRARY));
    assert!(!list.contains("/face.svg"));
    assert_eq!(list.matches(r#"class="sq-age">30</td>"#).count(), 4);
    assert_eq!(
        cards
            .matches(r#"class="sq-card-age"><b>30</b> лет</span>"#)
            .count(),
        4
    );
    assert!(cards.contains("Вратари <small>2</small>"));
    assert!(cards.contains("Полузащитники <small>1</small>"));
    assert!(cards.contains("Нападающие <small>1</small>"));
    assert!(!cards.contains("Защитники"));
}

#[test]
fn cards_display_only_identity_and_link_to_the_player_and_country() {
    let mut data = Roster::world();
    data.team_mut(ProfileFixture::MAIN).unwrap().captain_id = Some(2);
    data.player_mut(2).unwrap().player_attributes.is_injured = true;
    let html = SquadPage::view(&data, ProfileFixture::MAIN, "en", SquadView::Cards);
    let grid = html.split_once(r#"<div class="sq-cards">"#).unwrap().1;
    let versatile = data.player(2).unwrap();
    let name = format!(
        r#"href="/en/players/{}">Test Versatile</a>"#,
        versatile.slug()
    );
    assert_eq!(grid.matches(&name).count(), 1);
    let positions = versatile.positions.display_positions_compact();
    assert!(grid.contains(&format!(r#"class="sq-card-position">{positions}</span>"#)));
    assert!(grid.contains(r#"href="/en/countries/russia" aria-label="Russia""#));
    assert!(grid.contains("flag flag-ru"));
    let cards: Vec<_> = grid.split(r#"<li class="sq-card""#).skip(1).collect();
    assert_eq!(cards.len(), 4);
    for card in cards {
        let (portrait, rest) = card.split_once(r#"<div class="sq-card-meta">"#).unwrap();
        assert!(portrait.contains(r#"class="fm-ph-photo-frame""#));
        let (caption, below) = rest.split_once("</div>").unwrap();
        assert!(caption.contains(r#"class="sq-card-position""#));
        assert!(caption.contains(r#"class="sq-card-age"><b>30</b> yrs</span>"#));
        assert!(below.contains(r#"class="sq-card-name stretched-link""#));
    }
    assert!(grid.contains("Goalkeepers <small>2</small>"));
    for excluded in [
        "<table",
        "fm-badge",
        "sq-loan",
        "sq-cap-dot",
        "sq-vice-dot",
        "sq-force-pick",
        "fm-stars",
        "sq-ability",
        "sq-potential",
        "fm-cond",
        "fm-morale",
        "sq-value",
        "sq-games",
        "sq-goals",
        "sq-rating",
        "Test Retired",
    ] {
        assert!(!grid.contains(excluded), "unexpected {excluded}");
    }
}

#[test]
fn empty_cards_keep_the_switch_without_position_headings() {
    let data = ProfileFixture::fiorentina();
    let html = SquadPage::view(&data, ProfileFixture::MAIN, "en", SquadView::Cards);
    assert!(html.contains("No players in this squad."));
    assert!(html.contains(r#"href="/en/teams/fiorentina">Details</a>"#));
    assert!(html.contains(r#"aria-current="page">Portraits</a>"#));
    assert!(!html.contains("sq-group"));
    assert!(!html.contains("data-player-id"));
}

#[test]
fn generated_players_skip_photos_and_imported_players_have_one_fallback() {
    let mut data = ProfileFixture::fiorentina();
    let source = PerformanceFixture::player(2, "Generated", PlayerPositionType::Goalkeeper);
    let generated = Player::builder()
        .id(source.id)
        .full_name(source.full_name)
        .birth_date(source.birth_date)
        .country_id(999)
        .attributes(source.attributes)
        .skills(source.skills)
        .positions(source.positions)
        .player_attributes(source.player_attributes)
        .generated(true)
        .build()
        .unwrap();
    data.team_mut(ProfileFixture::U20)
        .unwrap()
        .players
        .add(generated);
    data.reconcile_indexes();
    let html = SquadPage::view(&data, ProfileFixture::U20, "en", SquadView::Cards);
    assert_eq!(html.matches(r#"loading="lazy""#).count(), 2);
    assert_eq!(html.matches(PHOTO_LIBRARY).count(), 1);
    assert!(html.contains(&format!(r#"src="{PHOTO_LIBRARY}/1.png""#)));
    assert!(html.contains(&format!(
        r#"src="/api/players/2/face.svg?v={FACE_VERSION}""#
    )));
    assert_eq!(html.matches("this.onerror=null").count(), 1);
    assert!(html.contains(&format!(
        "this.src='/api/players/1/face.svg?v={FACE_VERSION}'"
    )));
    assert_eq!(html.matches("DF11 Faces").count(), 1);
    assert!(html.contains(r#"href="https://www.df11faces.com/""#));
    assert_eq!(html.matches("sq-card-country").count(), 1);
}
