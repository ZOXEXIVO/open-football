use std::collections::HashSet;
pub mod routes;

use crate::shared::default_handler::{COMPUTER_NAME, CPU_BRAND, CPU_CORES, CSS_VERSION};
use crate::views::{self, MenuSection, NationalCompetitionLink, SubTitleFlag};
use crate::{ApiResult, GameAppData, I18n};
use askama::Template;
use axum::extract::{Path, State};
use axum::response::IntoResponse;
use core::NationalTeamLevel;
use core::continent::national::{
    CompetitionPhase, CompetitionScope, GroupStanding, KnockoutBracket, KnockoutFixture,
    NationalCompetitionConfig, NationalTeamCompetition, QualifyingGroup,
};
use serde::Deserialize;

#[derive(Deserialize)]
pub struct NationalCompetitionsGetRequest {
    pub lang: String,
}

#[derive(Deserialize)]
pub struct NationalCompetitionGetRequest {
    pub lang: String,
    pub slug: String,
}

#[derive(Template, askama_web::WebTemplate)]
#[template(path = "national_competitions/get/index.html")]
pub struct NationalCompetitionsGetTemplate {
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
    pub competitions: Vec<CompetitionDto>,
}

pub struct CompetitionDto {
    pub name: String,
    /// Governing body derived from scope/continent (FIFA, UEFA, CAF, ...).
    pub confederation: &'static str,
    pub phase: String,
    /// i18n key for the team-level label ("senior" / "u21").
    pub level_key: &'static str,
    /// Appended to `/countries/{slug}` so team links open the side that plays this competition.
    pub team_suffix: &'static str,
    pub groups: Vec<GroupDto>,
    pub direct: usize,
    pub conditional: bool,
    pub champion: Option<String>,
    pub byes: Vec<String>,
    pub knockout: Vec<KnockoutDto>,
}

pub struct GroupDto {
    pub name: String,
    pub rows: Vec<GroupRowDto>,
}

pub struct GroupRowDto {
    pub country_name: String,
    pub country_slug: String,
    pub played: u8,
    pub won: u8,
    pub drawn: u8,
    pub lost: u8,
    pub gf: u8,
    pub ga: u8,
    pub points: u8,
}

pub struct KnockoutDto {
    pub round_name: String,
    pub fixtures: Vec<KnockoutFixtureDto>,
}

pub struct KnockoutFixtureDto {
    pub home_name: String,
    pub home_slug: String,
    pub away_name: String,
    pub away_slug: String,
    pub home_score: Option<u8>,
    pub away_score: Option<u8>,
    pub winner_name: Option<String>,
    pub penalties: bool,
}

/// Governing body for a competition: FIFA for global tournaments, otherwise
/// the confederation that owns the continent it is contested in.
impl CompetitionDto {
    fn confederation_label(scope: &CompetitionScope, continent_id: Option<u32>) -> &'static str {
        match scope {
            CompetitionScope::Global => "FIFA",
            CompetitionScope::Continental => match continent_id {
                Some(0) => "CAF",
                Some(1) => "UEFA",
                Some(2) => "CONCACAF",
                Some(3) => "CONMEBOL",
                Some(4) => "AFC",
                Some(5) => "OFC",
                _ => "International",
            },
        }
    }
}

/// Distinct confederations present among the displayed competitions, in a
/// stable display order, joined for the page subtitle (e.g. "FIFA · UEFA · CAF").
impl CompetitionDto {
    fn confederations_subtitle(competitions: &[CompetitionDto], i18n: &I18n) -> String {
        const ORDER: [&str; 7] = ["FIFA", "UEFA", "CONMEBOL", "CAF", "CONCACAF", "AFC", "OFC"];
        let present: Vec<&str> = ORDER
            .iter()
            .copied()
            .filter(|conf| competitions.iter().any(|c| c.confederation == *conf))
            .collect();
        if present.is_empty() {
            i18n.t("international").to_string()
        } else {
            present.join(" · ")
        }
    }
}

pub struct CompetitionSlug;

impl CompetitionSlug {
    /// URL-safe slug from a competition name ("FIFA World Cup" → "fifa-world-cup").
    fn of(name: &str) -> String {
        let mut slug = String::with_capacity(name.len());
        for ch in name.chars() {
            if ch.is_ascii_alphanumeric() {
                slug.push(ch.to_ascii_lowercase());
            } else if !slug.is_empty() && !slug.ends_with('-') {
                slug.push('-');
            }
        }
        while slug.ends_with('-') {
            slug.pop();
        }
        slug
    }
}

pub struct CountryDisplay;

impl CountryDisplay {
    fn of(simulator_data: &core::SimulatorData, i18n: &I18n, country_id: u32) -> (String, String) {
        for continent in &simulator_data.continents {
            if let Some(country) = continent.countries.iter().find(|c| c.id == country_id) {
                return (country.name.clone(), country.slug.clone());
            }
        }
        (i18n.t("unknown").to_string(), String::new())
    }
}

impl CompetitionDto {
    /// Build the view model for one competition instance (qualifying or
    /// tournament). Tournament groups supersede qualifying groups once the
    /// finals are drawn; the global World Cup is assembled straight into
    /// tournament groups (its qualifying lives per-continent), so prefer them.
    fn from_competition(
        simulator_data: &core::SimulatorData,
        i18n: &I18n,
        comp: &NationalTeamCompetition,
    ) -> CompetitionDto {
        let group_source = if comp.tournament_groups.is_empty() {
            &comp.qualifying_groups
        } else {
            &comp.tournament_groups
        };

        let groups: Vec<GroupDto> = group_source
            .iter()
            .enumerate()
            .map(|(idx, group)| GroupDto::from_group(simulator_data, i18n, idx, group))
            .collect();

        let mut knockout: Vec<_> = comp
            .qualifying_playoffs
            .iter()
            .enumerate()
            .map(|(index, round)| KnockoutDto {
                round_name: format!("{} {}", i18n.t("stage_qualifying_playoff"), index + 1),
                fixtures: round
                    .iter()
                    .map(|fix| KnockoutFixtureDto::from_fixture(simulator_data, i18n, fix))
                    .collect(),
            })
            .collect();
        knockout.extend(
            comp.knockout
                .iter()
                .map(|b| KnockoutDto::from_bracket(simulator_data, i18n, b)),
        );
        let (direct, conditional) = if comp.tournament_groups.is_empty() {
            comp.qualification
                .association
                .or(comp.config.continent_id)
                .and_then(|id| comp.config.qualifying_zone_for(id))
                .map_or((0, false), |z| {
                    (
                        z.qualifiers_per_group.len(),
                        z.best_runners_up > 0 || z.best_third_placed > 0,
                    )
                })
        } else {
            (
                comp.config.tournament.advance_per_group as usize,
                comp.config.tournament.best_third_placed > 0,
            )
        };

        CompetitionDto {
            name: format!("{} {}", comp.config.name, comp.cycle_year),
            confederation: Self::confederation_label(&comp.config.scope, comp.config.continent_id),
            phase: i18n.t(comp.phase.as_i18n_key()).to_string(),
            level_key: comp.config.team_level.as_i18n_key(),
            team_suffix: match comp.config.team_level {
                NationalTeamLevel::Senior => "",
                NationalTeamLevel::Under21 => "/u21",
            },
            direct,
            conditional,
            champion: comp
                .champion
                .map(|id| CountryDisplay::of(simulator_data, i18n, id).0),
            byes: comp
                .qualification
                .byes()
                .iter()
                .map(|id| CountryDisplay::of(simulator_data, i18n, *id).0)
                .collect(),
            groups,
            knockout,
        }
    }
}

impl GroupDto {
    fn from_group(
        simulator_data: &core::SimulatorData,
        i18n: &I18n,
        idx: usize,
        group: &QualifyingGroup,
    ) -> GroupDto {
        let letter = (b'A' + idx as u8) as char;
        let rows = group
            .standings
            .iter()
            .map(|standing| GroupRowDto::from_standing(simulator_data, i18n, standing))
            .collect();

        GroupDto {
            name: i18n
                .t("group_name")
                .replace("{letter}", &letter.to_string()),
            rows,
        }
    }
}

impl GroupRowDto {
    fn from_standing(
        simulator_data: &core::SimulatorData,
        i18n: &I18n,
        standing: &GroupStanding,
    ) -> GroupRowDto {
        let (name, slug) = CountryDisplay::of(simulator_data, i18n, standing.country_id);
        GroupRowDto {
            country_name: name,
            country_slug: slug,
            played: standing.played,
            won: standing.won,
            drawn: standing.drawn,
            lost: standing.lost,
            gf: standing.goals_for as u8,
            ga: standing.goals_against as u8,
            points: standing.points,
        }
    }
}

impl KnockoutDto {
    fn from_bracket(
        simulator_data: &core::SimulatorData,
        i18n: &I18n,
        bracket: &KnockoutBracket,
    ) -> KnockoutDto {
        let round_name = i18n.t(bracket.round.as_i18n_key());

        let fixtures = bracket
            .fixtures
            .iter()
            .map(|fix| KnockoutFixtureDto::from_fixture(simulator_data, i18n, fix))
            .collect();

        KnockoutDto {
            round_name: round_name.to_string(),
            fixtures,
        }
    }
}

impl KnockoutFixtureDto {
    fn from_fixture(
        simulator_data: &core::SimulatorData,
        i18n: &I18n,
        fix: &KnockoutFixture,
    ) -> KnockoutFixtureDto {
        let (home_name, home_slug) = CountryDisplay::of(simulator_data, i18n, fix.home_country_id);
        let (away_name, away_slug) = CountryDisplay::of(simulator_data, i18n, fix.away_country_id);
        let winner_name = fix
            .result
            .as_ref()
            .and_then(|r| r.winner(fix.home_country_id, fix.away_country_id))
            .map(|winner_id| CountryDisplay::of(simulator_data, i18n, winner_id).0);

        KnockoutFixtureDto {
            home_name,
            home_slug,
            away_name,
            away_slug,
            home_score: fix.result.as_ref().map(|r| r.home_score),
            away_score: fix.result.as_ref().map(|r| r.away_score),
            penalties: winner_name.is_some()
                && fix
                    .result
                    .as_ref()
                    .is_some_and(|r| r.home_score == r.away_score),
            winner_name,
        }
    }
}

pub struct NationalCompetitionsGet;

impl NationalCompetitionsGet {
    pub async fn index(
        State(state): State<GameAppData>,
        Path(route_params): Path<NationalCompetitionsGetRequest>,
    ) -> ApiResult<impl IntoResponse> {
        Self::render(state, route_params.lang, None).await
    }

    pub async fn competition(
        State(state): State<GameAppData>,
        Path(route_params): Path<NationalCompetitionGetRequest>,
    ) -> ApiResult<impl IntoResponse> {
        Self::render(state, route_params.lang, Some(route_params.slug)).await
    }

    async fn render(
        state: GameAppData,
        lang: String,
        selected_slug: Option<String>,
    ) -> ApiResult<impl IntoResponse> {
        let i18n = state.i18n.for_lang(&lang);
        let world = state.world.snapshot();
        let simulator_data = world.as_ref().unwrap();

        let configs = Self::menu_configs(simulator_data);

        // Resolve the selected competition (per-competition page) by slug.
        let selected = selected_slug.as_ref().and_then(|slug| {
            configs
                .iter()
                .find(|c| CompetitionSlug::of(&c.name) == *slug)
                .copied()
        });
        let selected_id = selected.map(|c| c.id);

        let competitions = Self::competitions(simulator_data, &i18n, selected_id);

        let menu_links: Vec<NationalCompetitionLink> = configs
            .iter()
            .map(|c| NationalCompetitionLink {
                slug: CompetitionSlug::of(&c.name),
                title: c.name.clone(),
            })
            .collect();

        let (current_path, title) = Self::heading(selected, &lang, &i18n);
        let sub_title = CompetitionDto::confederations_subtitle(&competitions, &i18n);
        let menu_sections =
            views::Menus::national_competitions_menu(&i18n, &lang, &current_path, &menu_links);

        Ok(NationalCompetitionsGetTemplate {
            css_version: CSS_VERSION,
            computer_name: &COMPUTER_NAME,
            cpu_brand: &CPU_BRAND,
            cores_count: *CPU_CORES,
            title,
            sub_title_prefix: String::new(),
            sub_title_suffix: String::new(),
            sub_title,
            sub_title_link: String::new(),
            sub_title_flag: None,
            header_color: "#326295".to_string(),
            foreground_color: "#ffffff".to_string(),
            menu_sections,
            lang,
            i18n,
            competitions,
        })
    }

    /// Distinct competition configs across the global and continental
    /// trackers, deduped by id and ordered by id (World Cup first). Drives
    /// the left-menu list — present whether or not a cycle is active.
    fn menu_configs(simulator_data: &core::SimulatorData) -> Vec<&NationalCompetitionConfig> {
        let mut seen: HashSet<u32> = HashSet::new();
        let mut configs: Vec<&NationalCompetitionConfig> = Vec::new();

        for cfg in &simulator_data.global_competitions.configs {
            if seen.insert(cfg.id) {
                configs.push(cfg);
            }
        }
        for continent in &simulator_data.continents {
            for cfg in &continent.national_team_competitions.competition_configs {
                if seen.insert(cfg.id) {
                    configs.push(cfg);
                }
            }
        }

        configs.sort_by_key(|c| c.id);
        configs
    }

    fn competitions(
        simulator_data: &core::SimulatorData,
        i18n: &I18n,
        selected_id: Option<u32>,
    ) -> Vec<CompetitionDto> {
        let include = |comp: &NationalTeamCompetition| {
            selected_id.is_none_or(|id| comp.config.id == id)
                && !(comp.phase == CompetitionPhase::Completed && comp.champion.is_none())
        };

        // Live instances: per-continent qualifiers / continental tournaments,
        // plus the global World Cup finals (assembled at the world level).
        let mut competitions: Vec<CompetitionDto> = Vec::new();
        for continent in &simulator_data.continents {
            for comp in &continent.national_team_competitions.competitions {
                if include(comp) {
                    competitions.push(CompetitionDto::from_competition(simulator_data, i18n, comp));
                }
            }
        }
        for comp in simulator_data
            .global_competitions
            .tournaments
            .iter()
            .chain(&simulator_data.global_competitions.feeder_playoffs)
        {
            if include(comp) {
                competitions.push(CompetitionDto::from_competition(simulator_data, i18n, comp));
            }
        }
        competitions
    }

    fn heading(
        selected: Option<&NationalCompetitionConfig>,
        lang: &str,
        i18n: &I18n,
    ) -> (String, String) {
        match selected {
            Some(c) => (
                format!(
                    "/{}/national-competitions/{}",
                    lang,
                    CompetitionSlug::of(&c.name)
                ),
                c.name.clone(),
            ),
            None => (
                format!("/{}/national-competitions", lang),
                i18n.t("national_competitions").to_string(),
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::I18nManager;
    use chrono::NaiveDateTime;
    use core::SimulatorData;
    use core::competitions::global::GlobalCompetitions;
    use core::continent::national::{KnockoutResult, KnockoutRound};

    #[test]
    fn eight_and_thirty_two_team_brackets_only_display_confirmed_winners() {
        let data = SimulatorData::new(
            NaiveDateTime::default(),
            vec![],
            GlobalCompetitions::new(vec![]),
        );
        let translations = I18nManager::new();
        for code in ["en", "ru"] {
            let i18n = translations.for_lang(code);
            for (round, key, size) in [
                (KnockoutRound::QuarterFinals, "quarter_finals", 4),
                (KnockoutRound::RoundOf32, "round_of_32", 16),
            ] {
                let mut bracket = KnockoutBracket::new(round);
                for i in 0..size {
                    bracket.fixtures.push(KnockoutFixture {
                        date: NaiveDateTime::default().date(),
                        home_country_id: 2 * i + 1,
                        away_country_id: 2 * i + 2,
                        result: Some(KnockoutResult {
                            home_score: 1,
                            away_score: 1,
                            penalty_winner: (i == 0).then_some(2),
                        }),
                    });
                }
                let row = KnockoutDto::from_bracket(&data, &i18n, &bracket);
                assert_eq!(row.round_name, i18n.t(key));
                assert_ne!(row.round_name, key);
                assert_eq!(row.fixtures.len(), size as usize);
                assert!(row.fixtures[0].penalties && row.fixtures[0].winner_name.is_some());
                assert!(!row.fixtures[1].penalties && row.fixtures[1].winner_name.is_none());
            }
        }
    }
}
