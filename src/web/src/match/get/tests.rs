use super::*;
use crate::I18nManager;
use crate::shared::default_handler::DefaultHandler;
use crate::shared::performance_fixture::PerformanceFixture;
use axum::body::to_bytes;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use chrono::NaiveDate;
use core::competitions::global::GlobalCompetitions;
use core::continent::Continent;
use core::league::LeagueCollection;
use core::r#match::{GoalDetail, PlayerMatchEndStats};
use core::{Country, PlayerCollection};
use serde_json::Value;
use std::env;
use std::fs;
use std::path::PathBuf;
use tokio::runtime::Builder;

struct InternationalReplay;

impl InternationalReplay {
    fn world() -> SimulatorData {
        let countries = [(121, "KG", "Kyrgyzstan"), (126, "MV", "Maldives")]
            .into_iter()
            .map(|(id, code, name)| {
                Country::builder()
                    .id(id)
                    .code(code.into())
                    .slug(name.to_lowercase())
                    .name(name.into())
                    .continent_id(1)
                    .leagues(LeagueCollection::new(vec![]))
                    .clubs(vec![])
                    .build()
                    .unwrap()
            })
            .collect();
        let date = NaiveDate::from_ymd_opt(2028, 9, 10).unwrap();
        SimulatorData::new(
            date.and_hms_opt(12, 0, 0).unwrap(),
            vec![Continent::new(1, "Asia".into(), countries, vec![])],
            GlobalCompetitions::new(Vec::new()),
        )
    }

    fn page(data: &SimulatorData, raw: MatchResultRaw, id: &str) -> MatchGetTemplate {
        let result = MatchResult {
            id: id.into(),
            league_id: 0,
            league_slug: "international".into(),
            home_team_id: 121,
            away_team_id: 126,
            score: raw.score.clone().unwrap(),
            details: Some(raw),
            friendly: false,
        };
        MatchGetPage {
            data,
            i18n: I18nManager::new().for_lang("en"),
            lang: "en".into(),
            match_id: result.id.clone(),
        }
        .render(&result)
        .unwrap()
    }
}

#[test]
fn international_replay_keeps_every_recorded_id_after_the_next_call_up() {
    // Kickoff tracks in Kyrgyzstan v Maldives. Only eight home starters
    // still had profiles when this replay was opened.
    let home = [
        2001334381, 59059282, 2001041088, 2001334456, 2000423706, 2000243075, 2000160050,
        2000383474, 59132029, 2001334508, 59145033,
    ];
    let away = [
        2001334289, 2001334313, 2001334320, 2001334338, 2001334355, 2001334384, 2001334389,
        2001334411, 2001334420, 2001334455, 2001334478,
    ];
    let mut data = InternationalReplay::world();
    let mut raw = MatchResultRaw::with_match_time(5_400_000);
    let tactics = Tactics::new(MatchTacticType::T442);
    for (sheet, team, ids) in [
        (&mut raw.left_team_players, 121, home),
        (&mut raw.right_team_players, 126, away),
    ] {
        sheet.team_id = team;
        sheet.main = ids.to_vec();
        sheet.starter_slots = ids.into_iter().zip(*tactics.positions()).collect();
    }
    for (index, surname) in [
        (1, "Kozubaev"),
        (2, "Omurzakov"),
        (4, "Nastaev"),
        (5, "Sulaymanov"),
        (6, "Atabaev"),
        (7, "Alisherov"),
        (8, "Borubaev"),
        (10, "Kojo"),
    ] {
        data.free_agents.push(PerformanceFixture::player(
            home[index],
            surname,
            tactics.positions()[index],
        ));
    }
    let substitute = 2001334403;
    raw.right_team_players.substitutes = vec![2001334328, substitute];
    raw.right_team_players.substitute_slots =
        vec![(substitute, PlayerPositionType::MidfielderCenter)];
    raw.substitutions.push(SubstitutionInfo {
        team_id: 126,
        player_out_id: away[6],
        player_in_id: substitute,
        match_time_ms: 2_700_000,
        reason: Default::default(),
        break_ms: 0,
    });
    raw.player_stats.insert(
        substitute,
        PlayerMatchEndStats::neutral(
            PlayerPositionType::MidfielderCenter.position_group(),
            45,
            7.5,
        ),
    );
    let mut score = Score::new(121, 126);
    score.increment_home_goals();
    score.add_goal_detail(GoalDetail {
        player_id: home[9],
        stat_type: MatchStatisticType::Goal,
        is_auto_goal: false,
        time: 2_400_000,
        origin: Default::default(),
    });
    raw.score = Some(score);
    raw.player_of_the_match_id = Some(home[9]);
    let page = InternationalReplay::page(&data, raw, "int-20280910-121-126");
    assert_eq!(page.home_squad_main.len(), 11);
    assert_eq!(page.away_squad_main.len(), 11);
    assert_eq!(page.away_squad_subs.len(), 2);
    assert_eq!(page.away_squad_main[6].subbed_off_minute, Some(45));
    assert_eq!(page.away_squad_subs[1].sub_minute, Some(45));
    assert_eq!(page.away_squad_subs[1].rating, "7.5");
    let config: Value = serde_json::from_str(&page.viewer_config_json).unwrap();
    let players = config["players"].as_array().unwrap();
    assert_eq!(players.len(), 24);
    for (ids, is_home, side) in [
        (home, true, &page.home_squad_main),
        (away, false, &page.away_squad_main),
    ] {
        for (index, id) in ids.into_iter().enumerate() {
            let player = players.iter().find(|p| p["id"] == id).unwrap();
            assert_eq!(player["is_home"], is_home);
            assert_eq!(player["starting"], true);
            assert_eq!(player["shirt_number"], index + 1);
            assert_eq!(player["last_name"], side[index].last_name);
            assert!(!side[index].last_name.is_empty());
            assert_eq!(
                player["position"],
                tactics.positions()[index].get_short_name()
            );
        }
    }
    assert_eq!(players[23]["id"], substitute);
    assert_eq!(players[23]["starting"], false);
    assert_eq!(players[23]["position"], "MC");
    assert_eq!(players[23]["shirt_number"], 13);
    assert!(players[23]["photo"].is_null() && players[23]["face"].is_null());
    assert!(players[1]["face"].is_string());
    assert_eq!(
        page.home_goal_events[0].player_name,
        page.player_of_the_match_name
    );
    assert!(
        page.player_of_the_match_name
            .contains(&page.home_squad_main[9].last_name)
    );
    let html = page.render().unwrap();
    assert_eq!(html.matches("class=\"fm-sp-name\"").count(), 48);
    assert!(html.contains("Player 10 40'"));
    assert!(html.contains("/en/players/59059282-test-kozubaev"));
    assert!(!html.contains("/en/players/200133"));
}

#[test]
fn archived_and_current_u21_stand_ins_keep_their_names_without_profile_links() {
    let mut data = InternationalReplay::world();
    let mut raw = MatchResultRaw::with_match_time(5_400_000);
    let sheet = &mut raw.right_team_players;
    sheet.team_id = 126;
    sheet.main.push(21);
    sheet.substitutes.push(22);
    let keeper = PerformanceFixture::player(21, "Shafeeq", PlayerPositionType::Goalkeeper);
    sheet.record_stand_ins(&PlayerCollection::new(vec![keeper]));
    let team = &mut data.country_mut(126).unwrap().u21_national_team;
    team.generated_squad.add(PerformanceFixture::player(
        22,
        "Ibrahim",
        PlayerPositionType::Striker,
    ));
    let mut score = Score::new(121, 126);
    score.increment_home_goals();
    score.add_goal_detail(GoalDetail {
        player_id: 21,
        stat_type: MatchStatisticType::Goal,
        is_auto_goal: true,
        time: 600_000,
        origin: Default::default(),
    });
    raw.score = Some(score);
    raw.player_of_the_match_id = Some(21);
    let page = InternationalReplay::page(&data, raw, "u21-int-20280910-121-126");
    let config: Value = serde_json::from_str(&page.viewer_config_json).unwrap();
    let players = &config["players"];
    assert_eq!(players[0]["last_name"], "Shafeeq");
    assert_eq!(players[0]["position"], "GK");
    assert_eq!(players[1]["last_name"], "Ibrahim");
    assert_eq!(players[1]["position"], "ST");
    assert_eq!(
        players[0]["skin"],
        Appearance::of(21, CountrySkin::of("MV")).skin as u8
    );
    assert_eq!(page.player_of_the_match_name, "Test Shafeeq");
    assert!(page.away_goal_events.is_empty());
    assert_eq!(page.home_goal_events[0].player_name, "Test Shafeeq");
    assert!(page.home_goal_events[0].is_auto_goal);
    assert!(page.player_of_the_match_slug.is_none());
    assert!(page.home_goal_events[0].player_slug.is_none());
    assert!(page.away_squad_main[0].slug.is_none());
    assert!(page.away_squad_subs[0].slug.is_none());
}

/// Render the production template once. The capture server supplies the same
/// frozen recording to this page and the standalone development harness.
impl MatchGetTemplate {
    fn review() -> Self {
        Self {
            css_version: CSS_VERSION,
            computer_name: "review",
            cpu_brand: "",
            cores_count: 0,
            title: "Match replay".into(),
            header_color: String::new(),
            foreground_color: String::new(),
            menu_sections: vec![],
            i18n: I18nManager::new().for_lang("en"),
            lang: "en".into(),
            competition_name: String::new(),
            competition_url: String::new(),
            home_team_name: "Home FC".into(),
            home_team_url: String::new(),
            home_goals: 0,
            home_goal_events: vec![],
            home_squad_main: vec![],
            home_squad_subs: vec![],
            away_team_name: "Away United".into(),
            away_team_url: String::new(),
            away_goals: 0,
            away_goal_events: vec![],
            away_squad_main: vec![],
            away_squad_subs: vec![],
            viewer_config_json: "__CONFIG__".into(),
            match_viewer_available: MATCH_VIEWER_AVAILABLE,
            match_viewer_version: MATCH_VIEWER_VERSION,
            match_viewer_worker_version: MATCH_VIEWER_WORKER_VERSION,
            match_render_worker_version: MATCH_RENDER_WORKER_VERSION,
            match_render_host_version: MATCH_RENDER_HOST_VERSION,
            match_viewer_bytes: MATCH_VIEWER_BYTES,
            player_of_the_match_id: 0,
            player_of_the_match_slug: None,
            player_of_the_match_name: String::new(),
            match_recordings_enabled: true,
        }
    }
}

#[test]
#[ignore = "requires an isolated viewer build in MATCH_REVIEW_DIR"]
fn export_review_page() {
    let output = PathBuf::from(env::var_os("MATCH_REVIEW_DIR").unwrap());
    let version = fs::read_to_string(output.join("version")).unwrap();
    assert_eq!(version, MATCH_VIEWER_VERSION);
    let html = MatchGetTemplate::review().render().unwrap();
    assert!(html.contains("__CONFIG__"));
    let runtime = Builder::new_current_thread().build().unwrap();
    let mut headers = HeaderMap::new();
    headers.insert(header::ACCEPT_ENCODING, HeaderValue::from_static("gzip"));
    for path in [
        "viewer/match_viewer.js",
        "viewer/match_viewer_bg.wasm",
        "js/match-wasm-worker.js",
        "js/match-render-host.js",
        "js/match-render-worker.js",
        "css/styles.min.css",
    ] {
        let uri = format!("/static/{path}?v={version}").parse().unwrap();
        let response = runtime.block_on(DefaultHandler::serve(uri, headers.clone()));
        assert_eq!(response.status(), StatusCode::OK, "{path}");
        let compressed = response.headers().contains_key(header::CONTENT_ENCODING);
        let body = runtime
            .block_on(to_bytes(response.into_body(), usize::MAX))
            .unwrap();
        assert!(!body.is_empty());
        if path.starts_with("viewer/") {
            assert!(compressed);
            assert!(html.contains(&format!("/static/{path}?v={version}")));
            let staged = fs::read(output.join(format!("{path}.gz"))).unwrap();
            assert!(
                body.as_ref() == staged.as_slice(),
                "staged and embedded bytes differ for {path}"
            );
        } else {
            assert!(!compressed);
            fs::write(output.join(path.rsplit('/').next().unwrap()), body).unwrap();
        }
    }
    fs::write(output.join("web.html"), html).unwrap();
}
