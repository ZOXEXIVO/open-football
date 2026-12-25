pub mod goalkeeping;
pub mod routes;
#[cfg(test)]
mod tests;

use crate::leagues::address::LeagueAddress;
use crate::shared::default_handler::{COMPUTER_NAME, CPU_BRAND, CPU_CORES, CSS_VERSION};
use crate::staff::StaffIdentity;
use crate::teams::newspaper::NewspaperCounter;
use crate::teams::staff::goalkeeping::{GoalkeepingDepartmentView, GoalkeepingPanel};
use crate::teams::{TeamLookup, TeamNeighborhood};
use crate::views::{self, MenuSection, SubTitleFlag};
use crate::{ApiError, ApiResult, GameAppData, I18n};
use askama::Template;
use axum::extract::{Path, State};
use axum::response::IntoResponse;
use chrono::NaiveDate;
use core::club::staff::StaffTitle;
use core::utils::{DateUtils, FormattingUtils};
use core::{SimulatorData, Staff, StaffClubContract, StaffPosition, Team, TeamType};
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Deserialize)]
pub struct TeamStaffRequest {
    lang: String,
    team_slug: String,
}

#[derive(Template, askama_web::WebTemplate)]
#[template(path = "teams/staff/index.html")]
pub struct TeamStaffTemplate {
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
    pub staff_groups: Vec<StaffGroup>,
    /// The goalkeeping department, when the club has reviewed its keeper
    /// room. `None` collapses the panel entirely.
    pub goalkeeping: Option<GoalkeepingDepartmentView>,
}

pub struct StaffGroup {
    department: Department,
    pub members: Vec<StaffMember>,
}

pub struct StaffMember {
    pub id: u32,
    pub first_name: String,
    pub last_name: String,
    pub role: String,
    pub country_slug: String,
    pub country_code: String,
    pub country_name: String,
    pub age: Option<u8>,
    pub contract_end: NaiveDate,
    pub wage: String,
    pub imported: bool,
    priority: u8,
}

pub struct TeamStaffPage;

impl TeamStaffPage {
    pub async fn action(
        State(state): State<GameAppData>,
        Path(route_params): Path<TeamStaffRequest>,
    ) -> ApiResult<impl IntoResponse> {
        let world = state.world.snapshot();

        let simulator_data = world
            .as_ref()
            .ok_or_else(|| ApiError::InternalError("Simulator data not loaded".to_string()))?;

        let i18n = state.i18n.for_lang(&route_params.lang);
        let team = TeamLookup::by_slug(simulator_data, &route_params.team_slug)?;

        Self::template(simulator_data, team, i18n, &route_params)
    }

    fn template(
        data: &SimulatorData,
        team: &Team,
        i18n: I18n,
        route_params: &TeamStaffRequest,
    ) -> Result<TeamStaffTemplate, ApiError> {
        let league = team.league_id.and_then(|id| data.league(id));
        let staff_groups = StaffGroup::collect(data, team, &i18n);

        let current_path = format!("/{}/teams/{}/staff", route_params.lang, team.slug);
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

        Ok(TeamStaffTemplate {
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
            active_tab: "staff",
            show_finances_tab: team.team_type.is_own_team(),
            show_academy_tab: matches!(team.team_type, TeamType::Main | TeamType::U18),
            newspaper_count: NewspaperCounter::count(data, team),
            staff_groups,
            goalkeeping: GoalkeepingPanel::for_team(data, team),
        })
    }
}

impl StaffGroup {
    fn is_management(&self) -> bool {
        self.department == Department::Management
    }

    fn collect(data: &SimulatorData, team: &Team, i18n: &I18n) -> Vec<Self> {
        let mut groups = BTreeMap::<Department, Vec<StaffMember>>::new();
        for staff in team.staffs.iter() {
            let Some(contract) = &staff.contract else {
                continue;
            };
            let Some((department, priority)) = Department::placement(contract, team.team_type)
            else {
                continue;
            };
            groups
                .entry(department)
                .or_default()
                .push(StaffMember::of(data, staff, contract, priority, i18n));
        }

        groups
            .into_iter()
            .map(|(department, mut members)| {
                members.sort_by_cached_key(|m| {
                    (
                        m.priority,
                        m.last_name.to_lowercase(),
                        m.first_name.to_lowercase(),
                        m.id,
                    )
                });
                // Keep the first assistant beside the lead even during a handover.
                if department == Department::Management
                    && let Some(index) = members
                        .iter()
                        .position(|m| m.priority == Department::ASSISTANT)
                    && index > 1
                {
                    members[1..=index].rotate_right(1);
                }
                Self {
                    department,
                    members,
                }
            })
            .collect()
    }

    fn key(&self) -> &'static str {
        match self.department {
            Department::Management => "staff_group_management",
            Department::Directors => "staff_ownership_directors",
            Department::Coaching => "staff_group_coaching",
            Department::Scouting => "staff_group_scouting",
            Department::Medical => "staff_group_medical",
        }
    }
}

impl StaffMember {
    fn of(
        data: &SimulatorData,
        staff: &Staff,
        contract: &StaffClubContract,
        priority: u8,
        i18n: &I18n,
    ) -> Self {
        let (country_slug, country_code, country_name) =
            StaffIdentity::country(data, staff.country_id);
        let country_name = i18n
            .country_name(&country_code)
            .map_or(country_name, str::to_owned);

        StaffMember {
            id: staff.id,
            first_name: staff.full_name.display_first_name().to_owned(),
            last_name: staff.full_name.display_last_name().to_owned(),
            role: StaffIdentity::role(staff, i18n),
            country_slug,
            country_code,
            country_name,
            age: staff
                .origin
                .birthday_known()
                .then(|| DateUtils::age(staff.birth_date, data.date.date())),
            contract_end: contract.expired,
            wage: FormattingUtils::format_money(contract.salary as f64),
            imported: staff.origin.is_imported(),
            priority,
        }
    }
}

/// Departments appear in declaration order on the Staff tab.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Department {
    Management,
    Directors,
    Coaching,
    Scouting,
    Medical,
}

impl Department {
    const ASSISTANT: u8 = 2;

    fn placement(contract: &StaffClubContract, team: TeamType) -> Option<(Self, u8)> {
        use StaffPosition::*;
        let title = contract.appointment.map(|a| a.title);
        Some(match contract.position {
            Free => return None,
            Manager => (Self::Management, 0),
            // A squad manager can have coaching duties in the simulation.
            U19Manager | U21Manager if team.is_youth() => (Self::Management, 0),
            YouthCoach | Coach if team != TeamType::Main && title == Some(StaffTitle::Manager) => {
                (Self::Management, 0)
            }
            CaretakerManager => (Self::Management, 1),
            AssistantManager => (Self::Management, Self::ASSISTANT),
            Chairman if title == Some(StaffTitle::Owner) => (Self::Directors, 0),
            Chairman => (Self::Directors, 1),
            DirectorOfFootball => (Self::Directors, 2),
            ManagingDirector => (Self::Directors, 3),
            GeneralManager => (Self::Directors, 4),
            HeadOfYouthDevelopment => (Self::Directors, 5),
            Director => (Self::Directors, 6),
            MediaPundit => (Self::Directors, 7),
            FirstTeamCoach => (Self::Coaching, 0),
            GoalkeeperCoach => (Self::Coaching, 1),
            FitnessCoach => (Self::Coaching, 2),
            Coach => (Self::Coaching, 3),
            U21Manager => (Self::Coaching, 4),
            U19Manager => (Self::Coaching, 5),
            YouthCoach => (Self::Coaching, 6),
            HeadOfRecruitment => (Self::Scouting, 0),
            ChiefScout => (Self::Scouting, 1),
            Scout => (Self::Scouting, 2),
            DataAnalyst => (Self::Scouting, 3),
            HeadOfPhysio => (Self::Medical, 0),
            Physio => (Self::Medical, 1),
        })
    }
}
