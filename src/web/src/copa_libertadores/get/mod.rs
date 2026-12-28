pub mod routes;

use crate::continental::{CompetitionPage, EditionQuery};
use crate::shared::default_handler::{COMPUTER_NAME, CPU_BRAND, CPU_CORES, CSS_VERSION};
use crate::views;
use crate::{ApiResult, GameAppData};
use axum::extract::{Path, Query, State};
use axum::response::IntoResponse;

use serde::Deserialize;

#[derive(Deserialize)]
pub struct CopaLibertadoresGetRequest {
    pub lang: String,
}

pub struct CopaLibertadoresGet;

impl CopaLibertadoresGet {
    pub async fn action(
        State(state): State<GameAppData>,
        Query(query): Query<EditionQuery>,
        Path(route_params): Path<CopaLibertadoresGetRequest>,
    ) -> ApiResult<impl IntoResponse> {
        let i18n = state.i18n.for_lang(&route_params.lang);
        let world = state.world.snapshot();
        let simulator_data = world.as_ref().unwrap();

        // Find South America's Copa Libertadores data
        let competition = simulator_data
            .continents
            .iter()
            .find(|c| c.name == "South America")
            .map(|c| &c.continental_competitions.copa_libertadores);
        let edition = CompetitionPage::edition(simulator_data, &i18n, competition, query.year);
        let current_path = format!("/{}/copa-libertadores", route_params.lang);

        Ok(CompetitionPage {
            css_version: CSS_VERSION,
            computer_name: &COMPUTER_NAME,
            cpu_brand: &CPU_BRAND,
            cores_count: *CPU_CORES,
            title: i18n.t("copa_libertadores").to_string(),
            sub_title_prefix: String::new(),
            sub_title_suffix: String::new(),
            sub_title: "CONMEBOL".to_string(),
            sub_title_link: String::new(),
            sub_title_flag: None,
            header_color: "#7a1020".to_string(),
            foreground_color: "#ffffff".to_string(),
            menu_sections: views::Menus::copa_libertadores_menu(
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
