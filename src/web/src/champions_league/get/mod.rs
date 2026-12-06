use core::continent::competitions::ChampionsLeague;
pub mod routes;

use crate::shared::default_handler::{COMPUTER_NAME, CPU_BRAND, CPU_CORES, CSS_VERSION};
use crate::views::{self, MenuSection, SubTitleFlag};
use crate::{ApiResult, GameAppData, I18n};
use askama::Template;
use axum::extract::{Path, State};
use axum::response::IntoResponse;
use core::continent::competitions::CompetitionStage;
use serde::Deserialize;

#[derive(Deserialize)]
pub struct ChampionsLeagueGetRequest {
    pub lang: String,
}

#[derive(Template, askama_web::WebTemplate)]
#[template(path = "champions_league/get/index.html")]
pub struct ChampionsLeagueGetTemplate {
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
    pub current_stage: String,
    pub groups: Vec<ClGroupDto>,
    pub knockout_ties: Vec<KnockoutTieDto>,
}

pub struct ClGroupDto {
    pub name: String,
    pub rows: Vec<ClGroupRowDto>,
}

pub struct ClGroupRowDto {
    pub club_name: String,
    pub club_slug: String,
    pub played: u8,
    pub won: u8,
    pub drawn: u8,
    pub lost: u8,
    pub gf: u8,
    pub ga: u8,
    pub points: u8,
}

pub struct KnockoutTieDto {
    pub home_name: String,
    pub home_slug: String,
    pub away_name: String,
    pub away_slug: String,
    pub leg1_score: Option<(u8, u8)>,
    pub leg2_score: Option<(u8, u8)>,
    pub winner_name: Option<String>,
}

impl ChampionsLeagueGetTemplate {
    fn club_display(
        simulator_data: &core::SimulatorData,
        i18n: &I18n,
        club_id: u32,
    ) -> (String, String) {
        if let Some(club) = simulator_data.club(club_id) {
            let slug = club
                .teams
                .teams
                .first()
                .map(|t| t.slug.clone())
                .unwrap_or_default();
            (club.name.clone(), slug)
        } else {
            (i18n.t("unknown").to_string(), String::new())
        }
    }
}

pub struct ChampionsLeagueGet;

impl ChampionsLeagueGet {
    pub async fn action(
        State(state): State<GameAppData>,
        Path(route_params): Path<ChampionsLeagueGetRequest>,
    ) -> ApiResult<impl IntoResponse> {
        let i18n = state.i18n.for_lang(&route_params.lang);
        let world = state.world.snapshot();
        let simulator_data = world.as_ref().unwrap();

        // Find European continent's CL data
        let cl = simulator_data
            .continents
            .iter()
            .find(|c| c.name == "Europe")
            .map(|c| &c.continental_competitions.champions_league)
            .filter(|cl| {
                !cl.groups.is_empty() || !matches!(cl.current_stage, CompetitionStage::NotStarted)
            });

        let (current_stage, groups, knockout_ties) = Self::build(simulator_data, &i18n, cl);

        let current_path = format!("/{}/champions-league", route_params.lang);

        Ok(ChampionsLeagueGetTemplate {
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
            current_stage: i18n.t(current_stage).to_string(),
            i18n,
            groups,
            knockout_ties,
        })
    }
    fn build(
        data: &core::SimulatorData,
        i18n: &I18n,
        cl: Option<&ChampionsLeague>,
    ) -> (&'static str, Vec<ClGroupDto>, Vec<KnockoutTieDto>) {
        let mut groups = Vec::new();
        let mut knockout_ties = Vec::new();
        let mut current_stage = CompetitionStage::NotStarted.as_i18n_key();

        if let Some(cl) = cl {
            current_stage = cl.current_stage.as_i18n_key();
            for (idx, group) in cl.groups.iter().enumerate() {
                let letter = (b'A' + idx as u8) as char;
                let rows = group
                    .rows
                    .iter()
                    .map(|row| {
                        let (name, slug) =
                            ChampionsLeagueGetTemplate::club_display(data, i18n, row.team_id);
                        ClGroupRowDto {
                            club_name: name,
                            club_slug: slug,
                            played: row.played,
                            won: row.won,
                            drawn: row.drawn,
                            lost: row.lost,
                            gf: row.gf,
                            ga: row.ga,
                            points: row.points,
                        }
                    })
                    .collect();
                groups.push(ClGroupDto {
                    name: i18n
                        .t("group_name")
                        .replace("{letter}", &letter.to_string()),
                    rows,
                });
            }
            for tie in &cl.knockout_round {
                let (home_name, home_slug) =
                    ChampionsLeagueGetTemplate::club_display(data, i18n, tie.home_team);
                let (away_name, away_slug) =
                    ChampionsLeagueGetTemplate::club_display(data, i18n, tie.away_team);
                let winner_name = tie
                    .winner
                    .map(|w| ChampionsLeagueGetTemplate::club_display(data, i18n, w).0);
                knockout_ties.push(KnockoutTieDto {
                    home_name,
                    home_slug,
                    away_name,
                    away_slug,
                    leg1_score: tie.leg1_score,
                    leg2_score: tie.leg2_score,
                    winner_name,
                });
            }
        }

        (current_stage, groups, knockout_ties)
    }
}
