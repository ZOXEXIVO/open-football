use core::continent::Continent;
pub mod routes;

use crate::shared::default_handler::{COMPUTER_NAME, CPU_BRAND, CPU_CORES, CSS_VERSION};
use crate::views::{MenuSection, SubTitleFlag};
use crate::worker::WorkerStatus;
use crate::{ApiError, ApiResult, GameAppData, I18n, ModelSettings};
use askama::Template;
use axum::extract::{Path, State};
use axum::http::HeaderMap;
use axum::http::header::HOST;
use axum::response::IntoResponse;
use serde::Deserialize;

#[derive(Deserialize)]
pub struct CountryListRequest {
    lang: String,
}

#[derive(Template, askama_web::WebTemplate)]
#[template(path = "countries/list/index.html")]
pub struct CountryListTemplate {
    pub css_version: &'static str,
    pub computer_name: &'static str,
    pub cpu_brand: &'static str,
    pub cores_count: usize,
    pub title: String,
    pub sub_title_prefix: String,
    pub sub_title_suffix: String,
    pub sub_title: String,
    pub sub_title_link: String,
    pub sub_title_flag: Option<SubTitleFlag>,
    pub header_color: String,
    pub foreground_color: String,
    pub menu_sections: Vec<MenuSection>,
    pub i18n: I18n,
    pub lang: String,
    pub continents: Vec<ContinentDto>,
    pub version: &'static str,
    pub total_countries: usize,
    pub total_clubs: usize,
    pub total_players: usize,
    pub show_download: bool,
    /// Total configured distributed match workers (regardless of
    /// status). Drives the Machine-card badge that links to the
    /// dedicated workers page; zero hides the badge entirely.
    pub workers_count: usize,
    /// Workers currently in `Ready` state — surfaced alongside the
    /// total so the badge can read "3/4 ready" at a glance.
    pub workers_ready: usize,
    /// True once a model connection has been saved — the "AI" badge
    /// renders ON when set, OFF otherwise.
    pub ai_enabled: bool,
    /// Values pre-filled into the AI settings dialog: the saved connection
    /// when configured, otherwise the built-in defaults.
    pub ai_url: String,
    pub ai_api_key: String,
}

pub struct ContinentDto {
    pub name: String,
    pub countries: Vec<CountryDto>,
}

pub struct CountryDto {
    pub slug: String,
    pub code: String,
    pub name: String,
}

impl ContinentDto {
    /// Build the i18n key for a continent's display name. Lowercases, then
    /// folds non-alphanumeric runs into a single `_` (so "North America"
    /// becomes `continent_north_america`). The handler uses this with a
    /// fall-through to the raw English name when no translation exists,
    /// so an unrecognised continent never renders the bare key.
    fn i18n_key(name: &str) -> String {
        let mut out = String::from("continent_");
        let mut prev_underscore = true;
        for c in name.chars() {
            if c.is_ascii_alphanumeric() {
                for lc in c.to_lowercase() {
                    out.push(lc);
                }
                prev_underscore = false;
            } else if !prev_underscore {
                out.push('_');
                prev_underscore = true;
            }
        }
        out.trim_end_matches('_').to_string()
    }

    fn of(continent: &Continent, i18n: &I18n) -> Self {
        let mut countries: Vec<CountryDto> = continent
            .countries
            .iter()
            .filter(|c| !c.leagues.leagues.is_empty())
            .map(|country| CountryDto {
                slug: country.slug.clone(),
                code: country.code.clone(),
                name: country.name.clone(),
            })
            .collect();
        countries.sort_by(|a, b| a.slug.cmp(&b.slug));
        let key = Self::i18n_key(&continent.name);
        let translated = i18n.t(&key);
        let localized = if translated == key {
            continent.name.clone()
        } else {
            translated.to_string()
        };
        ContinentDto {
            name: localized,
            countries,
        }
    }
}

pub struct CountryListPage;

impl CountryListPage {
    pub async fn action(
        State(state): State<GameAppData>,
        headers: HeaderMap,
        Path(route_params): Path<CountryListRequest>,
    ) -> ApiResult<impl IntoResponse> {
        let i18n = state.i18n.for_lang(&route_params.lang);
        let world = state.world.snapshot();

        let simulator_data = world
            .as_ref()
            .ok_or_else(|| ApiError::InternalError("Simulator data not loaded".to_string()))?;

        let continents: Vec<ContinentDto> = simulator_data
            .continents
            .iter()
            .map(|continent| ContinentDto::of(continent, &i18n))
            .collect();

        let (total_countries, total_clubs, total_players) =
            Self::totals(simulator_data, &continents);

        let show_download = headers
            .get(HOST)
            .and_then(|v| v.to_str().ok())
            .map(|h| h.starts_with("open-football.org") || h.starts_with("www.open-football.org"))
            .unwrap_or(false);

        let workers_snapshot = state.workers.snapshot().await;
        let workers_count = workers_snapshot.len();
        let workers_ready = workers_snapshot
            .iter()
            .filter(|w| matches!(w.status, WorkerStatus::Ready))
            .count();

        let ai_saved = state.ai.get().await;
        let ai_enabled = ai_saved.is_some();
        let ai_settings = ai_saved.unwrap_or_else(ModelSettings::defaults);

        Ok(CountryListTemplate {
            css_version: CSS_VERSION,
            computer_name: &COMPUTER_NAME,
            cpu_brand: &CPU_BRAND,
            cores_count: *CPU_CORES,
            title: format!("OpenFootball v{}", env!("CARGO_PKG_VERSION")),
            sub_title_prefix: String::new(),
            sub_title_suffix: String::new(),
            sub_title: i18n.t("select_country_sub").to_string(),
            sub_title_link: format!("/{}", route_params.lang),
            sub_title_flag: None,
            header_color: String::new(),
            foreground_color: String::new(),
            menu_sections: vec![],
            lang: route_params.lang,
            i18n,
            continents,
            version: env!("CARGO_PKG_VERSION"),
            total_countries,
            total_clubs,
            total_players,
            show_download,
            workers_count,
            workers_ready,
            ai_enabled,
            ai_url: ai_settings.url,
            ai_api_key: ai_settings.api_key,
        })
    }

    fn totals(data: &core::SimulatorData, continents: &[ContinentDto]) -> (usize, usize, usize) {
        let total_countries = continents.iter().map(|c| c.countries.len()).sum();
        let mut total_clubs = 0usize;
        let mut total_players = 0usize;
        for continent in &data.continents {
            for country in &continent.countries {
                total_clubs += country.clubs.len();
                for club in &country.clubs {
                    for team in &club.teams.teams {
                        total_players += team.players.players.len();
                    }
                }
            }
        }
        (total_countries, total_clubs, total_players)
    }
}

#[cfg(test)]
mod tests {
    use super::CountryListTemplate;
    use crate::I18nManager;
    use askama::Template;

    fn render(ai_enabled: bool, ai_url: &str, ai_api_key: &str) -> String {
        CountryListTemplate {
            css_version: "test",
            computer_name: "test",
            cpu_brand: "test",
            cores_count: 1,
            title: String::new(),
            sub_title_prefix: String::new(),
            sub_title_suffix: String::new(),
            sub_title: String::new(),
            sub_title_link: String::new(),
            sub_title_flag: None,
            header_color: String::new(),
            foreground_color: String::new(),
            menu_sections: vec![],
            i18n: I18nManager::new().for_lang("en"),
            lang: "en".to_string(),
            continents: vec![],
            version: "test",
            total_countries: 0,
            total_clubs: 0,
            total_players: 0,
            show_download: false,
            workers_count: 0,
            workers_ready: 0,
            ai_enabled,
            ai_url: ai_url.to_string(),
            ai_api_key: ai_api_key.to_string(),
        }
        .render()
        .unwrap()
    }

    #[test]
    fn settings_dialog_offers_url_and_api_key_only() {
        let html = render(true, "http://box:8080/v1/systemone", "secret");
        assert!(html.contains(r#"id="fm-ai-url""#));
        assert!(html.contains(r#"value="http://box:8080/v1/systemone""#));
        assert!(html.contains(r#"value="secret""#));
        assert!(html.contains("<span>URL</span>"));
        assert!(!html.contains("fm-ai-model"));
        assert!(!html.contains("ai_settings_"));
        assert!(html.contains(r#"fm-ai-btn fm-ai-btn-on""#));
        assert!(html.contains(r#"id="fm-ai-disable">"#));
    }

    #[test]
    fn unconfigured_dialog_hides_disable_and_badge_reads_off() {
        let html = render(false, "http://localhost:8080/v1/systemone", "");
        assert!(html.contains(r#"value="http://localhost:8080/v1/systemone""#));
        assert!(html.contains(r#"id="fm-ai-disable" hidden>"#));
        assert!(!html.contains("fm-ai-btn-on\""));
    }
}
