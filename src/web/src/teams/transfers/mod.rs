pub mod routes;

use crate::leagues::address::LeagueAddress;
use crate::shared::default_handler::{COMPUTER_NAME, CPU_BRAND, CPU_CORES, CSS_VERSION};
use crate::shared::slug::PlayerSlug;
use crate::teams::newspaper::NewspaperCounter;
use crate::teams::{TeamLookup, TeamNeighborhood};
use crate::views::{self, ClubCountryFlag, MenuSection, SubTitleFlag};
use crate::{ApiError, ApiResult, GameAppData, I18n};
use askama::Template;
use axum::extract::{Path, Query, State};
use axum::response::IntoResponse;
use chrono::{Datelike, NaiveDate};
use core::transfers::{CompletedTransfer, TransferType};
use core::utils::{DateUtils, FormattingUtils};
use core::{Player, PlayerFieldPositionGroup, PlayerSquadStatus, SimulatorData, Team, TeamType};
use serde::Deserialize;
use std::cmp::Reverse;

#[derive(Deserialize)]
pub struct TeamTransfersRequest {
    lang: String,
    team_slug: String,
}

#[derive(Deserialize)]
pub struct SeasonQuery {
    pub season: Option<u16>,
}

pub struct SeasonOption {
    pub year: u16,
    pub display: String,
    pub selected: bool,
}

#[derive(Template, askama_web::WebTemplate)]
#[template(path = "teams/transfers/index.html")]
pub struct TeamTransfersTemplate {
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
    pub items: Vec<TransferListRow>,
    pub ledger: TransferLedger,
    pub seasons: Vec<SeasonOption>,
}

/// A player as every transfers table shows him. A record whose player
/// no longer exists keeps only the stored name, shown with initials.
pub struct TransferPlayerView {
    pub id: u32,
    pub slug: String,
    pub name: String,
    pub initials: String,
    pub known: bool,
    pub generated: bool,
    pub country_code: String,
    pub country_name: String,
    pub age: u8,
    pub position: &'static str,
    pub position_group: &'static str,
}

impl TransferPlayerView {
    fn of(data: &SimulatorData, player: &Player, now: NaiveDate) -> Self {
        let (country_code, country_name) = data
            .country(player.country_id)
            .map(|c| (c.code.clone(), c.name.clone()))
            .or_else(|| {
                data.country_info
                    .get(&player.country_id)
                    .map(|i| (i.code.clone(), i.name.clone()))
            })
            .unwrap_or_default();
        let first = player.full_name.display_first_name();
        let last = player.full_name.display_last_name();
        let position = player.position();

        TransferPlayerView {
            id: player.id,
            slug: player.slug(),
            name: format!("{} {}", first, last),
            initials: Self::initials(&format!("{} {}", first, last)),
            known: true,
            generated: player.is_generated(),
            country_code,
            country_name,
            age: DateUtils::age(player.birth_date, now),
            position: position.get_short_name(),
            position_group: match position.position_group() {
                PlayerFieldPositionGroup::Goalkeeper => "gk",
                PlayerFieldPositionGroup::Defender => "def",
                PlayerFieldPositionGroup::Midfielder => "mid",
                PlayerFieldPositionGroup::Forward => "fwd",
            },
        }
    }

    fn of_record(data: &SimulatorData, id: u32, stored_name: &str, now: NaiveDate) -> Self {
        match data.player(id) {
            Some(player) => Self::of(data, player, now),
            None => TransferPlayerView {
                id,
                slug: PlayerSlug::history(data, id, stored_name),
                name: stored_name.to_string(),
                initials: Self::initials(stored_name),
                known: false,
                generated: false,
                country_code: String::new(),
                country_name: String::new(),
                age: 0,
                position: "",
                position_group: "",
            },
        }
    }

    fn initials(name: &str) -> String {
        let mut words = name.split_whitespace();
        let first = words.next().and_then(|w| w.chars().next());
        let last = words.last().and_then(|w| w.chars().next());
        first.into_iter().chain(last).collect()
    }
}

/// The club or free-agent pool on the other side of a move.
pub struct TransferClubView {
    pub name: String,
    pub slug: String,
    pub country_flag: Option<ClubCountryFlag>,
    pub free_agent: bool,
}

impl TransferClubView {
    fn of(
        data: &SimulatorData,
        club_id: u32,
        stored_name: &str,
        origin_country_id: u32,
        i18n: &I18n,
    ) -> Self {
        if club_id == 0 {
            return TransferClubView {
                name: i18n.t("free_agent").to_string(),
                slug: String::new(),
                country_flag: None,
                free_agent: true,
            };
        }
        TransferClubView {
            name: stored_name.to_string(),
            slug: data
                .club(club_id)
                .and_then(|club| club.teams.main())
                .map(|t| t.slug.clone())
                .unwrap_or_default(),
            country_flag: ClubCountryFlag::for_club(data, club_id, i18n).or_else(|| {
                let country = data.country_info.get(&origin_country_id)?;
                ClubCountryFlag::of(&country.code, &country.slug, i18n)
            }),
            free_agent: false,
        }
    }
}

pub struct TransferListRow {
    pub player: TransferPlayerView,
    pub squad_status: String,
    pub squad_tone: &'static str,
    pub contract_until: String,
    pub wage: String,
    pub value: String,
}

impl TransferListRow {
    /// Most valuable first.
    fn collect(
        data: &SimulatorData,
        team: &Team,
        now: NaiveDate,
        i18n: &I18n,
    ) -> Vec<TransferListRow> {
        let league_rep = team
            .league_id
            .and_then(|id| data.league(id))
            .map(|l| l.reputation)
            .unwrap_or(0);
        let club_rep = team.reputation.market_value_score();
        let players = team.players();

        let mut valued: Vec<(&Player, f64)> = team
            .transfer_list
            .items()
            .iter()
            .filter_map(|item| players.iter().find(|p| p.id == item.player_id).copied())
            .map(|p| (p, p.value(now, league_rep, club_rep)))
            .collect();
        valued.sort_by(|a, b| b.1.total_cmp(&a.1));

        valued
            .into_iter()
            .map(|(p, value)| {
                let contract = p.contract.as_ref();
                TransferListRow {
                    player: TransferPlayerView::of(data, p, now),
                    squad_status: contract
                        .map(|c| i18n.t(c.squad_status.i18n_key()).to_string())
                        .unwrap_or_default(),
                    squad_tone: match contract.map(|c| &c.squad_status) {
                        Some(
                            PlayerSquadStatus::KeyPlayer | PlayerSquadStatus::FirstTeamRegular,
                        ) => "regular",
                        Some(PlayerSquadStatus::FirstTeamSquadRotation) => "rotation",
                        _ => "backup",
                    },
                    contract_until: contract
                        .map(|c| i18n.format_month_year(c.expiration))
                        .unwrap_or_default(),
                    wage: contract
                        .map(|c| FormattingUtils::format_money(c.salary as f64))
                        .unwrap_or_default(),
                    value: FormattingUtils::format_money(value),
                }
            })
            .collect()
    }
}

pub struct TransferHistoryRow {
    pub player: TransferPlayerView,
    pub club: TransferClubView,
    pub date: String,
    pub fee: String,
    pub free: bool,
}

pub struct LoanHistoryRow {
    pub player: TransferPlayerView,
    pub club: TransferClubView,
    pub start: String,
    pub end: String,
    pub progress: u8,
}

/// One season of a club's completed moves, newest first.
pub struct TransferLedger {
    pub incoming_transfers: Vec<TransferHistoryRow>,
    pub outgoing_transfers: Vec<TransferHistoryRow>,
    pub incoming_loans: Vec<LoanHistoryRow>,
    pub outgoing_loans: Vec<LoanHistoryRow>,
    pub spent: String,
    pub received: String,
}

impl TransferLedger {
    fn collect(
        data: &SimulatorData,
        club_id: u32,
        season: u16,
        now: NaiveDate,
        i18n: &I18n,
    ) -> Self {
        // A cross-border move is recorded only in the buying country's
        // market, so every country is scanned or foreign sales go missing.
        let mut records: Vec<&CompletedTransfer> = data
            .continents
            .iter()
            .flat_map(|continent| continent.countries.iter())
            .flat_map(|country| country.transfer_market.transfer_history.iter())
            .filter(|t| t.season_year == season)
            .filter(|t| t.to_club_id == club_id || t.from_club_id == club_id)
            .collect();
        records.sort_by_key(|record| Reverse(record.transfer_date));

        let mut ledger = TransferLedger {
            incoming_transfers: Vec::new(),
            outgoing_transfers: Vec::new(),
            incoming_loans: Vec::new(),
            outgoing_loans: Vec::new(),
            spent: String::new(),
            received: String::new(),
        };
        let (mut spent, mut received) = (0.0, 0.0);

        for t in records {
            let incoming = t.to_club_id == club_id;
            let (other_id, other_name, other_country_id) = if incoming {
                (t.from_club_id, &t.from_team_name, t.origin_country_id)
            } else {
                (t.to_club_id, &t.to_team_name, 0)
            };
            let player = TransferPlayerView::of_record(data, t.player_id, &t.player_name, now);
            let club = TransferClubView::of(data, other_id, other_name, other_country_id, i18n);

            match &t.transfer_type {
                TransferType::Loan(end) => {
                    let row = LoanHistoryRow {
                        player,
                        club,
                        start: i18n.format_date(t.transfer_date),
                        end: i18n.format_date(*end),
                        progress: Self::progress(t.transfer_date, *end, now),
                    };
                    if incoming {
                        ledger.incoming_loans.push(row);
                    } else {
                        ledger.outgoing_loans.push(row);
                    }
                }
                TransferType::Permanent | TransferType::Free => {
                    let fee = t.fee.amount;
                    let row = TransferHistoryRow {
                        player,
                        club,
                        date: i18n.format_date(t.transfer_date),
                        fee: if fee > 0.0 {
                            FormattingUtils::format_money(fee)
                        } else {
                            i18n.t("fee_free").to_string()
                        },
                        free: fee <= 0.0,
                    };
                    if incoming {
                        spent += fee;
                        ledger.incoming_transfers.push(row);
                    } else {
                        received += fee;
                        ledger.outgoing_transfers.push(row);
                    }
                }
            }
        }

        ledger.spent = Self::money(spent);
        ledger.received = Self::money(received);
        ledger
    }

    fn progress(start: NaiveDate, end: NaiveDate, now: NaiveDate) -> u8 {
        let length = (end - start).num_days();
        if length <= 0 {
            return 100;
        }
        let elapsed = (now - start).num_days().clamp(0, length);
        (elapsed * 100 / length) as u8
    }

    fn money(amount: f64) -> String {
        if amount > 0.0 {
            FormattingUtils::format_money(amount)
        } else {
            "0".to_string()
        }
    }
}

pub struct TeamTransfersPage;

impl TeamTransfersPage {
    pub async fn action(
        State(state): State<GameAppData>,
        Path(route_params): Path<TeamTransfersRequest>,
        Query(query): Query<SeasonQuery>,
    ) -> ApiResult<impl IntoResponse> {
        let world = state.world.snapshot();

        let simulator_data = world
            .as_ref()
            .ok_or_else(|| ApiError::InternalError("Simulator data not loaded".to_string()))?;

        let i18n = state.i18n.for_lang(&route_params.lang);
        let team = TeamLookup::by_slug(simulator_data, &route_params.team_slug)?;

        Self::template(simulator_data, team, i18n, &route_params, &query)
    }

    fn template(
        data: &SimulatorData,
        team: &Team,
        i18n: I18n,
        route_params: &TeamTransfersRequest,
        query: &SeasonQuery,
    ) -> Result<TeamTransfersTemplate, ApiError> {
        let league = team.league_id.and_then(|id| data.league(id));
        let now = data.date.date();
        let club_id = team.club_id;

        let current_season_year = if now.month() >= 8 {
            now.year() as u16
        } else {
            (now.year() - 1) as u16
        };

        let selected_season = query.season.unwrap_or(current_season_year);
        let seasons = SeasonOption::list(data, club_id, current_season_year, selected_season);

        let items = TransferListRow::collect(data, team, now, &i18n);
        let ledger = TransferLedger::collect(data, club_id, selected_season, now, &i18n);

        let current_path = format!("/{}/teams/{}/transfers", route_params.lang, team.slug);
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

        Ok(TeamTransfersTemplate {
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
            active_tab: "transfers",
            show_finances_tab: team.team_type.is_own_team(),
            show_academy_tab: team.team_type == TeamType::Main || team.team_type == TeamType::U18,
            newspaper_count: NewspaperCounter::count(data, team),
            items,
            ledger,
            seasons,
        })
    }
}

impl SeasonOption {
    fn list(
        data: &SimulatorData,
        club_id: u32,
        current_season_year: u16,
        selected_season: u16,
    ) -> Vec<SeasonOption> {
        let min_season_year = data
            .continents
            .iter()
            .flat_map(|cont| cont.countries.iter())
            .flat_map(|c| c.transfer_market.transfer_history.iter())
            .filter(|t| t.from_club_id == club_id || t.to_club_id == club_id)
            .map(|t| t.season_year)
            .min()
            .unwrap_or(current_season_year);

        (min_season_year..=current_season_year)
            .rev()
            .map(|y| SeasonOption {
                year: y,
                display: format!("{}/{}", y, (y + 1) % 100),
                selected: y == selected_season,
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use askama::Template;
    use core::club::ClubAcademy;
    use core::competitions::global::GlobalCompetitions;
    use core::continent::Continent;
    use core::league::LeagueCollection;
    use core::shared::Location;
    use core::{
        Club, ClubColors, ClubFacilities, ClubFinances, ClubStatus, Country, TeamCollection,
    };
    use std::collections::HashMap;

    #[test]
    fn counterpart_flags_distinguish_shared_country_codes_for_live_and_recorded_clubs() {
        let countries = [
            (1, "sd", "sudan", "sd", "Sudan"),
            (2, "sd", "south sudan", "ss", "South Sudan"),
            (3, "th", "thailand", "th", "Thailand"),
            (4, "th", "tahiti", "pf", "Tahiti"),
            (5, "tm", "turkmenistan", "tm", "Turkmenistan"),
            (6, "tm", "east timor", "tl", "Timor-Leste"),
        ];
        let world = countries
            .iter()
            .map(|&(id, code, slug, _, name)| {
                let club = Club::new(
                    id,
                    format!("{name} Club"),
                    Location::new(1),
                    ClubFinances::new(0, Vec::new()),
                    ClubAcademy::new(3),
                    ClubStatus::Professional,
                    ClubColors::default(),
                    TeamCollection::new(Vec::new()),
                    ClubFacilities::default(),
                );
                Country::builder()
                    .id(id)
                    .code(code.to_string())
                    .slug(slug.to_string())
                    .name(name.to_string())
                    .continent_id(1)
                    .leagues(LeagueCollection::new(Vec::new()))
                    .clubs(vec![club])
                    .build()
                    .unwrap()
            })
            .collect();
        let data = SimulatorData::new(
            NaiveDate::from_ymd_opt(2030, 6, 18)
                .unwrap()
                .and_hms_opt(12, 0, 0)
                .unwrap(),
            vec![Continent::new(1, "World".to_string(), world, Vec::new())],
            GlobalCompetitions::new(Vec::new()),
        );
        let i18n = crate::I18nManager::new().for_lang("en");

        for (id, _, _, expected_code, expected_name) in countries {
            let live = TransferClubView::of(&data, id, "Club", 0, &i18n);
            let recorded = TransferClubView::of(&data, 99, "Club", id, &i18n);
            for counterpart in [live, recorded] {
                let flag = counterpart.country_flag.unwrap();
                assert_eq!(flag.code, expected_code);
                assert_eq!(flag.name, expected_name);
            }
        }
    }

    /// The transfers page is one board: five sections in one order, one
    /// season control, no tab machinery, and the counts the old sub-tabs
    /// used to carry.
    #[test]
    fn the_board_shows_every_section_without_tabs() {
        let html = page().render().expect("render");

        let order = [
            "Incoming Transfers",
            "Outgoing Transfers",
            "Incoming Loans",
            "Outgoing Loans",
            "Transfer List",
        ];
        let mut cursor = 0;
        for heading in order {
            let at = html[cursor..]
                .find(heading)
                .unwrap_or_else(|| panic!("{heading} is missing or out of order"))
                + cursor;
            cursor = at;
        }

        for role in [
            "role=\"tablist\"",
            "role=\"tab\"",
            "data-trf-target",
            "data-trf-panel",
        ] {
            assert!(!html.contains(role), "{role} reached the page");
        }

        assert_eq!(html.matches("fm-season-select").count(), 1);
        assert_eq!(html.matches("id=\"trf-incoming\"").count(), 1);
        assert_eq!(html.matches("id=\"trf-outgoing\"").count(), 1);
        assert_eq!(html.matches("id=\"trf-loans\"").count(), 1);
        assert_eq!(html.matches("id=\"trf-list\"").count(), 1);

        assert_eq!(html.matches("fm-panel-count").count(), 5);
        assert!(html.contains("fm-panel-count\">2<"), "transfer list count");
        assert!(html.contains("fm-panel-count\">3<"), "incoming count");
        assert!(html.contains("fm-panel-count\">1<"), "incoming loan count");
        assert_eq!(
            html.matches("fm-panel-count\">0<").count(),
            2,
            "outgoing transfers and loans are empty"
        );

        assert!(html.contains("No outgoing transfers."));
        assert!(html.contains("No outgoing loans."));
    }

    fn page() -> TeamTransfersTemplate {
        let i18n = I18n::for_test(HashMap::from([
            ("transfers".to_string(), "Transfers".to_string()),
            ("site_name".to_string(), "Open Football".to_string()),
            (
                "incoming_transfers".to_string(),
                "Incoming Transfers".to_string(),
            ),
            (
                "outgoing_transfers".to_string(),
                "Outgoing Transfers".to_string(),
            ),
            ("incoming_loans".to_string(), "Incoming Loans".to_string()),
            ("outgoing_loans".to_string(), "Outgoing Loans".to_string()),
            ("transfer_list".to_string(), "Transfer List".to_string()),
            ("season".to_string(), "Season".to_string()),
            (
                "no_outgoing_transfers".to_string(),
                "No outgoing transfers.".to_string(),
            ),
            (
                "no_outgoing_loans".to_string(),
                "No outgoing loans.".to_string(),
            ),
        ]));

        TeamTransfersTemplate {
            css_version: "test",
            computer_name: "test",
            cpu_brand: "test",
            cores_count: 1,
            i18n,
            lang: "en".to_string(),
            title: "Test FC".to_string(),
            sub_title_prefix: String::new(),
            sub_title_suffix: String::new(),
            sub_title: "Premier League".to_string(),
            sub_title_link: "/en/leagues/test".to_string(),
            sub_title_flag: None,
            header_color: String::new(),
            foreground_color: String::new(),
            menu_sections: Vec::new(),
            team_slug: "test-fc".to_string(),
            active_tab: "transfers",
            show_finances_tab: false,
            show_academy_tab: false,
            newspaper_count: 0,
            items: vec![list_row("List One"), list_row("List Two")],
            ledger: TransferLedger {
                incoming_transfers: vec![
                    transfer_row("In One"),
                    transfer_row("In Two"),
                    transfer_row("In Three"),
                ],
                outgoing_transfers: Vec::new(),
                incoming_loans: vec![loan_row("Loan One")],
                outgoing_loans: Vec::new(),
                spent: "3.0M".to_string(),
                received: "0".to_string(),
            },
            seasons: vec![SeasonOption {
                year: 2026,
                display: "2026/27".to_string(),
                selected: true,
            }],
        }
    }

    fn player(name: &str) -> TransferPlayerView {
        TransferPlayerView {
            id: 1,
            slug: "1-player".to_string(),
            name: name.to_string(),
            initials: "P".to_string(),
            known: true,
            generated: true,
            country_code: "en".to_string(),
            country_name: "England".to_string(),
            age: 24,
            position: "ST",
            position_group: "fwd",
        }
    }

    fn club() -> TransferClubView {
        TransferClubView {
            name: "Other Club".to_string(),
            slug: "other-club".to_string(),
            country_flag: None,
            free_agent: false,
        }
    }

    fn transfer_row(name: &str) -> TransferHistoryRow {
        TransferHistoryRow {
            player: player(name),
            club: club(),
            date: "1 September 2026".to_string(),
            fee: "1.0M".to_string(),
            free: false,
        }
    }

    fn loan_row(name: &str) -> LoanHistoryRow {
        LoanHistoryRow {
            player: player(name),
            club: club(),
            start: "1 September 2026".to_string(),
            end: "1 January 2027".to_string(),
            progress: 50,
        }
    }

    fn list_row(name: &str) -> TransferListRow {
        TransferListRow {
            player: player(name),
            squad_status: "Regular".to_string(),
            squad_tone: "regular",
            contract_until: "June 2028".to_string(),
            wage: "10K".to_string(),
            value: "1.0M".to_string(),
        }
    }
}
