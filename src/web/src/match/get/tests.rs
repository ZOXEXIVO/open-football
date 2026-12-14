use super::*;
use crate::I18nManager;
use crate::shared::default_handler::DefaultHandler;
use axum::body::to_bytes;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use std::env;
use std::fs;
use std::path::PathBuf;
use tokio::runtime::Builder;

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
            player_of_the_match_slug: String::new(),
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
