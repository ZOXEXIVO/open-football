mod roster;
pub mod routes;
mod statistics;
#[cfg(test)]
mod tests;
use roster::{CardGroup, SquadIdentity, SquadMember};
use statistics::SquadStatistics;

use crate::face;
use crate::leagues::address::LeagueAddress;
use crate::shared::default_handler::{COMPUTER_NAME, CPU_BRAND, CPU_CORES, CSS_VERSION};
use crate::shared::potential_stars::{PotentialStarsView, StarRating};
use crate::teams::newspaper::NewspaperCounter;
use crate::teams::{TeamLookup, TeamNeighborhood};
use crate::views::{self, MenuSection, SubTitleFlag};
use crate::{ApiError, ApiResult, GameAppData, I18n};
use askama::Template;
use axum::extract::{Path, State};
use axum::response::IntoResponse;
use core::utils::FormattingUtils;
use core::{ContractType, Player, PlayerStatusType, SimulatorData, Team, TeamType};
use serde::Deserialize;

#[derive(Deserialize)]
pub struct TeamGetRequest {
    pub lang: String,
    pub team_slug: String,
}

#[derive(Template, askama_web::WebTemplate)]
#[template(path = "teams/get/index.html")]
pub struct TeamGetTemplate {
    pub css_version: &'static str,
    pub computer_name: &'static str,
    pub cpu_brand: &'static str,
    pub cores_count: usize,
    pub i18n: I18n,
    pub lang: String,
    pub title: String,
    pub sub_title_prefix: String,
    pub sub_title_suffix: String,
    pub sub_title: String,
    pub sub_title_link: String,
    pub sub_title_flag: Option<SubTitleFlag>,
    pub header_color: String,
    pub foreground_color: String,
    pub menu_sections: Vec<MenuSection>,
    pub team_slug: String,
    pub active_tab: &'static str,
    pub show_finances_tab: bool,
    pub show_academy_tab: bool,
    /// Printed items waiting on the newspaper tab, for the tabbar badge.
    pub newspaper_count: usize,
    squad: SquadContent,
}

enum SquadView {
    List,
    Cards,
}

enum SquadContent {
    List(Vec<TeamPlayer>),
    Cards(Vec<CardGroup>),
}

impl SquadContent {
    fn is_cards(&self) -> bool {
        matches!(self, Self::Cards(_))
    }
}

struct TeamPlayer {
    identity: SquadIdentity,
    pub behaviour: String,
    pub value: String,
    pub injured: bool,
    pub unhappy: bool,
    pub transfer_listed: bool,
    pub loan_listed: bool,
    pub is_wanted: bool,
    pub is_loan: bool,
    pub is_loaned_out: bool,
    pub is_youth: bool,
    pub is_force_match_selection: bool,
    pub conditions: u8,
    pub current_ability: StarRating,
    pub potential_ability: StarRating,
    pub incomplete: bool,
    pub total_without_split: Option<u16>,
    pub played: u16,
    pub played_subs: u16,
    pub goals: u16,
    pub average_rating: String,
    pub is_captain: bool,
    pub is_vice_captain: bool,
}

pub struct TeamGetPage;

impl TeamGetPage {
    async fn list(
        State(state): State<GameAppData>,
        Path(params): Path<TeamGetRequest>,
    ) -> ApiResult<impl IntoResponse> {
        Self::page(state, params, SquadView::List)
    }

    async fn cards(
        State(state): State<GameAppData>,
        Path(params): Path<TeamGetRequest>,
    ) -> ApiResult<impl IntoResponse> {
        Self::page(state, params, SquadView::Cards)
    }

    fn page(
        state: GameAppData,
        route_params: TeamGetRequest,
        view: SquadView,
    ) -> ApiResult<TeamGetTemplate> {
        let world = state.world.snapshot();

        let simulator_data = world
            .as_ref()
            .ok_or_else(|| ApiError::InternalError("Simulator data not loaded".to_string()))?;

        let i18n = state.i18n.for_lang(&route_params.lang);
        let team: &Team = TeamLookup::by_slug(simulator_data, &route_params.team_slug)?;

        Self::template(simulator_data, team, i18n, &route_params, view)
    }

    fn template(
        data: &SimulatorData,
        team: &Team,
        i18n: I18n,
        route_params: &TeamGetRequest,
        view: SquadView,
    ) -> Result<TeamGetTemplate, ApiError> {
        let league = team.league_id.and_then(|id| data.league(id));
        let mut current_path = format!("/{}/teams/{}", route_params.lang, team.slug);
        let squad = match view {
            SquadView::List => {
                let reputation = league.map(|l| l.reputation).unwrap_or(0);
                SquadContent::List(Self::players(data, team, reputation))
            }
            SquadView::Cards => {
                current_path.push_str("/cards");
                SquadContent::Cards(CardGroup::collect(data, team))
            }
        };
        let neighborhood = TeamNeighborhood::for_club(team.club_id, data, &i18n)?;
        let menu_sections = neighborhood.menu_sections(
            data,
            team.club_id,
            &i18n,
            &route_params.lang,
            &current_path,
        );
        let title = team.name.clone();
        let league_title = league
            .map(|l| views::Menus::league_display_name(l, &i18n, data))
            .unwrap_or_default();

        Ok(TeamGetTemplate {
            css_version: CSS_VERSION,
            computer_name: &COMPUTER_NAME,
            cpu_brand: &CPU_BRAND,
            cores_count: *CPU_CORES,
            i18n,
            lang: route_params.lang.clone(),
            title,
            sub_title_prefix: String::new(),
            sub_title_suffix: String::new(),
            sub_title: league_title,
            sub_title_link: league
                .map(|l| LeagueAddress::of(data, l).url(&route_params.lang))
                .unwrap_or_default(),
            sub_title_flag: None,
            header_color: data
                .club(team.club_id)
                .map(|c| c.colors.background.clone())
                .unwrap_or_default(),
            foreground_color: data
                .club(team.club_id)
                .map(|c| c.colors.foreground.clone())
                .unwrap_or_default(),
            menu_sections,
            team_slug: team.slug.clone(),
            active_tab: "squad",
            show_finances_tab: team.team_type.is_own_team(),
            show_academy_tab: team.team_type == TeamType::Main || team.team_type == TeamType::U18,
            newspaper_count: NewspaperCounter::count(data, team),
            squad,
        })
    }

    fn players(data: &SimulatorData, team: &Team, league_rep: u16) -> Vec<TeamPlayer> {
        let club_rep = team.reputation.market_value_score();
        let now = data.date.date();
        let head_coach = team.staffs.head_coach();

        SquadMember::select(data, team)
            .into_iter()
            .map(|member| {
                let p = member.player;
                let local = member.borrower.is_none();
                let season = SquadStatistics::read(data, member.borrower.unwrap_or(team), p, now);
                let season_stats = season.totals;

                // The parent's coach assesses outgoing loans with reduced visibility.
                let stars = if local {
                    PotentialStarsView::for_team(p, team, now)
                } else {
                    PotentialStarsView::for_club(p, head_coach, None, None, now)
                };
                TeamPlayer {
                    identity: SquadIdentity::of(data, p),
                    behaviour: p.behaviour.as_str().to_owned(),
                    injured: p.player_attributes.is_injured,
                    unhappy: !p.happiness.is_happy(),
                    transfer_listed: local && p.statuses.get().contains(&PlayerStatusType::Lst),
                    loan_listed: local && p.statuses.get().contains(&PlayerStatusType::Loa),
                    is_wanted: local && !data.clubs_interested_in_player(p.id).is_empty(),
                    is_loan: local && p.is_on_loan(),
                    is_loaned_out: !local,
                    is_youth: local
                        && p.contract
                            .as_ref()
                            .is_some_and(|c| c.contract_type == ContractType::Youth),
                    is_force_match_selection: p.is_force_match_selection,
                    conditions: TeamPlayer::condition_percent(p),
                    value: FormattingUtils::format_money(p.value(now, league_rep, club_rep)),
                    current_ability: stars.current,
                    potential_ability: stars.potential,
                    incomplete: season.incomplete,
                    total_without_split: (season.unsplit > 0)
                        .then(|| season_stats.total_games().saturating_add(season.unsplit)),
                    played: season_stats.played,
                    played_subs: season_stats.played_subs,
                    goals: season_stats.goals,
                    average_rating: season_stats.display_average_rating(),
                    is_captain: local && team.captain_id == Some(p.id),
                    is_vice_captain: local && team.vice_captain_id == Some(p.id),
                }
            })
            .collect()
    }
}

impl TeamPlayer {
    fn condition_percent(player: &Player) -> u8 {
        (100f32 * ((player.player_attributes.condition as f32) / 10000.0)) as u8
    }
}
