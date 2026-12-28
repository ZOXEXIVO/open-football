pub mod routes;

use crate::continental::{CompetitionPage, EditionQuery};
use crate::shared::default_handler::{COMPUTER_NAME, CPU_BRAND, CPU_CORES, CSS_VERSION};
use crate::views;
use crate::{ApiResult, GameAppData};
use axum::extract::{Path, Query, State};
use axum::response::IntoResponse;

use serde::Deserialize;

#[derive(Deserialize)]
pub struct ChampionsLeagueGetRequest {
    pub lang: String,
}

pub struct ChampionsLeagueGet;

impl ChampionsLeagueGet {
    pub async fn action(
        State(state): State<GameAppData>,
        Query(query): Query<EditionQuery>,
        Path(route_params): Path<ChampionsLeagueGetRequest>,
    ) -> ApiResult<impl IntoResponse> {
        let i18n = state.i18n.for_lang(&route_params.lang);
        let world = state.world.snapshot();
        let simulator_data = world.as_ref().unwrap();

        // Find European continent's CL data
        let competition = simulator_data
            .continents
            .iter()
            .find(|c| c.name == "Europe")
            .map(|c| &c.continental_competitions.champions_league);
        let edition = CompetitionPage::edition(simulator_data, &i18n, competition, query.year);
        let current_path = format!("/{}/champions-league", route_params.lang);

        Ok(CompetitionPage {
            css_version: CSS_VERSION,
            computer_name: &COMPUTER_NAME,
            cpu_brand: &CPU_BRAND,
            cores_count: *CPU_CORES,
            title: i18n.t("champions_league").to_string(),
            sub_title_prefix: String::new(),
            sub_title_suffix: String::new(),
            sub_title: "UEFA".to_string(),
            sub_title_link: String::new(),
            sub_title_flag: None,
            header_color: "#1a3668".to_string(),
            foreground_color: "#ffffff".to_string(),
            menu_sections: views::Menus::champions_league_menu(
                &i18n,
                &route_params.lang,
                &current_path,
            ),
            lang: route_params.lang,
            edition,
            path: current_path,
            i18n,
        })
    }
}
