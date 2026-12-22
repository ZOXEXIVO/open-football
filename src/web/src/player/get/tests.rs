use super::*;
use crate::player::get::routes::PlayerGetRoutes;
use crate::shared::performance_fixture::PerformanceFixture;
use crate::{AiConfig, EventI18nManager, I18nManager, NewsI18nManager, WorkerRegistry, World};
use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode};
use chrono::{Duration, NaiveDate, NaiveTime};
use core::club::ClubAcademy;
use core::competitions::global::GlobalCompetitions;
use core::continent::Continent;
use core::league::LeagueCollection;
use core::shared::Location;
use core::{
    Club, ClubColors, ClubFacilities, ClubFinances, ClubStatus, Country, PlayerCollection,
    StaffCollection, TeamCollection, TeamReputation, TeamType, TrainingSchedule,
};
use core::{NationalTeamLevel, RetirementReason};
use database::{DatabaseEntity, DatabaseLoader};
use std::sync::{Arc, OnceLock};
use tokio::runtime::Builder;
use tower::ServiceExt;

/// The one youth competition the game configures; see `uefa_u21_championship_config`.
const CUP: &str = "UEFA U21 Championship";

fn slice(
    season: u16,
    level: NationalTeamLevel,
    country_id: u32,
    competition: &str,
    played: u16,
    goals: u16,
) -> InternationalStatistics {
    let statistics = SeasonStatistics {
        played,
        goals,
        ..Default::default()
    };
    InternationalStatistics {
        season_start_year: season,
        level,
        country_id,
        competition_name: competition.to_string(),
        statistics,
    }
}

/// The reported bug: a U21 line was still on the panel seasons after the
/// last call-up, sitting beside a League row that had cleared on 1 August.
/// The panel is a current-campaign view; a national-team row has to obey
/// the same boundary as the club rows it is printed under.
#[test]
fn only_this_seasons_caps_reach_the_overview_panel() {
    let slices = vec![
        slice(2024, NationalTeamLevel::Under21, 1, CUP, 4, 1),
        slice(2026, NationalTeamLevel::Under21, 1, CUP, 2, 0),
    ];

    let rows = PlayerOverviewStatsBuilder::international_slices(&slices, 2026);
    assert_eq!(rows.len(), 1, "both seasons reached the panel");
    assert_eq!(rows[0].1.played, 2);
    assert_eq!(rows[0].1.goals, 0);

    // A season he played nothing in shows no row at all, rather than a
    // zero line kept alive from the season before.
    assert!(
        PlayerOverviewStatsBuilder::international_slices(&slices, 2027).is_empty(),
        "a season with no caps still produced a row"
    );
}

/// Senior above U21, and a level played in the same season as another is
/// its own line — a senior debut must not be swallowed by the U21 row the
/// player was still filling that spring.
#[test]
fn the_levels_are_separate_lines_in_a_stable_order() {
    let slices = vec![
        slice(2026, NationalTeamLevel::Under21, 1, CUP, 3, 2),
        slice(2026, NationalTeamLevel::Senior, 1, "FIFA World Cup", 1, 0),
    ];

    let rows = PlayerOverviewStatsBuilder::international_slices(&slices, 2026);
    assert_eq!(rows.len(), 2);
    assert!(!rows[0].0.is_under21(), "the senior line must come first");
    assert_eq!(rows[0].1.played, 1);
    assert!(rows[1].0.is_under21());
    assert_eq!(rows[1].1.goals, 2);
}

/// Two countries, one competition, one season — one row. The slice key
/// carries `country_id` so a naturalised player's caps stay attributable,
/// but the panel has no column for it and two identically-labelled rows
/// would read as a duplicate.
#[test]
fn caps_for_two_countries_in_one_competition_merge_into_one_row() {
    let slices = vec![
        slice(2026, NationalTeamLevel::Under21, 1, CUP, 2, 1),
        slice(2026, NationalTeamLevel::Under21, 7, CUP, 1, 1),
    ];

    let rows = PlayerOverviewStatsBuilder::international_slices(&slices, 2026);
    assert_eq!(rows.len(), 1, "the two countries produced two rows");
    assert_eq!(rows[0].1.played, 3);
    assert_eq!(rows[0].1.goals, 2);
}

/// A call-up that never became an appearance is not a statistics row.
/// `record_match_line` only runs for a player with a stat line, so a
/// 0-app slice means he travelled and sat; the squad page is where that
/// belongs.
#[test]
fn a_slice_with_no_appearances_is_skipped() {
    let slices = vec![slice(2026, NationalTeamLevel::Under21, 1, CUP, 0, 0)];
    assert!(PlayerOverviewStatsBuilder::international_slices(&slices, 2026).is_empty());
}

const PARENT_CLUB: u32 = 1;
const PARENT_TEAM: u32 = 10;
const BORROWER_CLUB: u32 = 2;
const BORROWER_TEAM: u32 = 20;
const PARENT_NAME: &str = "Spartak Moscow";
const PARENT_SLUG: &str = "spartak-moscow";
const BORROWER_NAME: &str = "Bari U20";
const BORROWER_SLUG: &str = "bari-u20";
const LOANEE: u32 = 1;

/// Renders the player overview through its route for one player on loan,
/// with the loan pointing from the parent club to the borrowing club.
struct LoanHeaderFixture;

impl LoanHeaderFixture {
    fn today() -> NaiveDate {
        NaiveDate::from_ymd_opt(2030, 6, 18).unwrap()
    }

    fn team(
        id: u32,
        club_id: u32,
        name: &str,
        slug: &str,
        team_type: TeamType,
        players: Vec<Player>,
    ) -> Team {
        Team::builder()
            .id(id)
            .league_id(None)
            .club_id(club_id)
            .name(name.to_string())
            .slug(slug.to_string())
            .team_type(team_type)
            .players(PlayerCollection::new(players))
            .staffs(StaffCollection::new(Vec::new()))
            .reputation(TeamReputation::new(500, 500, 500))
            .training_schedule(TrainingSchedule::new(
                NaiveTime::from_hms_opt(9, 0, 0).unwrap(),
                NaiveTime::from_hms_opt(15, 0, 0).unwrap(),
            ))
            .build()
            .unwrap()
    }

    fn club(id: u32, name: &str, team: Team) -> Club {
        Club::new(
            id,
            name.to_string(),
            Location::new(1),
            ClubFinances::new(1_000_000, Vec::new()),
            ClubAcademy::new(3),
            ClubStatus::Professional,
            ClubColors::default(),
            TeamCollection::new(vec![team]),
            ClubFacilities::default(),
        )
    }

    fn loanee() -> Player {
        let mut player = PerformanceFixture::player(LOANEE, "Loanee", PlayerPositionType::Striker);
        player.contract_loan = Some(PlayerClubContract::new_loan(
            10_000,
            Self::today() + Duration::days(90),
            PARENT_CLUB,
            PARENT_TEAM,
            BORROWER_CLUB,
        ));
        player
    }

    /// `at_borrower` places the loanee in the borrowing club's squad, which
    /// the page reads as a loan-in; otherwise he sits at the parent club and
    /// the page reads the same contract as a loan-out.
    fn world(at_borrower: bool) -> SimulatorData {
        let (parent_players, borrower_players) = if at_borrower {
            (Vec::new(), vec![Self::loanee()])
        } else {
            (vec![Self::loanee()], Vec::new())
        };
        let parent = Self::club(
            PARENT_CLUB,
            PARENT_NAME,
            Self::team(
                PARENT_TEAM,
                PARENT_CLUB,
                PARENT_NAME,
                PARENT_SLUG,
                TeamType::Main,
                parent_players,
            ),
        );
        let borrower = Self::club(
            BORROWER_CLUB,
            BORROWER_NAME,
            Self::team(
                BORROWER_TEAM,
                BORROWER_CLUB,
                BORROWER_NAME,
                BORROWER_SLUG,
                TeamType::U20,
                borrower_players,
            ),
        );
        let country = Country::builder()
            .id(1)
            .code("ru".to_string())
            .slug("russia".to_string())
            .name("Russia".to_string())
            .continent_id(1)
            .leagues(LeagueCollection::new(Vec::new()))
            .clubs(vec![parent, borrower])
            .build()
            .unwrap();
        let mut data = SimulatorData::new(
            Self::today().and_hms_opt(12, 0, 0).unwrap(),
            vec![Continent::new(
                1,
                "Europe".to_string(),
                vec![country],
                Vec::new(),
            )],
            GlobalCompetitions::new(Vec::new()),
        );
        data.reconcile_indexes();
        data
    }

    fn state(data: SimulatorData) -> GameAppData {
        static DATABASE: OnceLock<Arc<DatabaseEntity>> = OnceLock::new();
        let i18n = Arc::new(I18nManager::new());
        GameAppData {
            database: Arc::clone(DATABASE.get_or_init(|| Arc::new(DatabaseLoader::load()))),
            world: World::start(Some(data), Arc::clone(&i18n)),
            news_i18n: Arc::new(NewsI18nManager::new()),
            events_i18n: Arc::new(EventI18nManager::new(&i18n)),
            i18n,
            workers: WorkerRegistry::empty(),
            ai: AiConfig::new(),
        }
    }

    fn render(at_borrower: bool) -> String {
        let data = Self::world(at_borrower);
        let slug = data.player(LOANEE).expect("the loanee is indexed").slug();
        Self::page(data, &slug, "", "en")
    }

    fn page(data: SimulatorData, slug: &str, query: &str, lang: &str) -> String {
        Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(async move {
                let app = PlayerGetRoutes::create().with_state(Self::state(data));
                let response = app
                    .oneshot(
                        Request::get(format!("/{lang}/players/{slug}{query}"))
                            .body(Body::empty())
                            .unwrap(),
                    )
                    .await
                    .unwrap();
                assert_eq!(response.status(), StatusCode::OK);
                let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
                String::from_utf8(bytes.to_vec()).unwrap()
            })
    }

    fn assert_no_current_team_line(html: &str, current_slug: &str, current_name: &str) {
        let i18n = I18nManager::new().for_lang("en");
        let line = format!(
            r#"<span class="fm-detail-value">{} <a href="/en/teams/{current_slug}">{current_name}</a></span>"#,
            i18n.t("team"),
        );
        assert!(
            !html.contains(&line),
            "the loan header still names the current team"
        );
    }
}

/// The regression: a loaned-in player's header names the lender and does
/// not repeat his current team above the loan line.
#[test]
fn a_loaned_in_player_header_names_the_lender_and_not_the_current_team() {
    let html = LoanHeaderFixture::render(true);
    let i18n = I18nManager::new().for_lang("en");
    let loan_line = format!(
        r#"<span class="fm-ph-loan-label loan-in">{}</span> <span class="fm-ph-loan-text">{} <a href="/en/teams/{PARENT_SLUG}">{PARENT_NAME}</a></span>"#,
        i18n.t("on_loan"),
        i18n.t("loan_from"),
    );
    assert!(html.contains(&loan_line), "{html}");
    LoanHeaderFixture::assert_no_current_team_line(&html, BORROWER_SLUG, BORROWER_NAME);
}

/// The sibling direction: a loaned-out player's header names the borrower
/// and does not repeat his current team above the loan line.
#[test]
fn a_loaned_out_player_header_names_the_borrower_and_not_the_current_team() {
    let html = LoanHeaderFixture::render(false);
    let i18n = I18nManager::new().for_lang("en");
    let loan_line = format!(
        r#"<span class="fm-ph-loan-label loan-out">{}</span> <span class="fm-ph-loan-text">{} <a href="/en/teams/{BORROWER_SLUG}">{BORROWER_NAME}</a></span>"#,
        i18n.t("on_loan"),
        i18n.t("loan_to"),
    );
    assert!(html.contains(&loan_line), "{html}");
    LoanHeaderFixture::assert_no_current_team_line(&html, PARENT_SLUG, PARENT_NAME);
}

#[test]
fn directions_compare_raw_endpoints_before_flooring() {
    for (before, now, value, direction) in [
        (12.10, 12.35, 12, 1),
        (12.10, 12.20, 12, 1),
        (12.20, 12.10, 12, -1),
        (14.80, 14.50, 14, -1),
        (12.31, 12.34, 12, 0),
        (12.10, 12.10, 12, 0),
        (12.98, 13.02, 13, 1),
        (13.02, 12.98, 12, -1),
        (0., 12., 12, 0),
        (12., 0., 0, 0),
    ] {
        let rating = SkillRating::new(now, Some(before));
        assert_eq!((rating.value, rating.direction), (value, direction));
    }
    assert_eq!(SkillRating::new(12.3, None).direction, 0);
}

impl LoanHeaderFixture {
    fn improve(p: &mut Player) {
        p.player_attributes.current_ability = 137;
        p.player_attributes.potential_ability = 186;
        p.skills.mental.decisions = 12.10;
        p.skills.mental.determination = 12.10;
        p.skills.goalkeeping.passing = 11.20;
        p.skills.technical.passing = 9.40;
        p.skills.physical.pace = 14.80;
        p.seed_development(Self::today() - Duration::days(30));
        p.skills.mental.decisions = 12.35;
        p.skills.physical.pace = 14.50;
        p.skills.goalkeeping.passing = 11.40;
        p.skills.physical.match_readiness = 20.;
    }
}

#[test]
fn a_keeper_has_separate_passing_and_no_stale_comparison() {
    let now = LoanHeaderFixture::today();
    let manager = I18nManager::new();
    let i18n = manager.for_lang("en");
    let mut p = PerformanceFixture::player(2, "Keeper", PlayerPositionType::Goalkeeper);
    assert!(PlayerSkillsDto::build(&p, now, &i18n).explanation.is_none());
    LoanHeaderFixture::improve(&mut p);
    let dto = PlayerSkillsDto::build(&p, now, &i18n);
    assert_eq!(dto.goalkeeping.passing.direction, 1);
    assert_eq!(dto.technical.passing.direction, 0);
    assert_eq!(dto.mental.decisions.direction, 1);
    assert_eq!(dto.mental.determination.direction, 0);
    let next = PlayerSkillsDto::build(&p, now + Duration::days(14), &i18n);
    assert_eq!(next.mental.decisions.direction, 0);
    assert!(next.explanation.is_none());
}

#[test]
fn progress_arrows_explain_the_comparison_on_hover_and_to_screen_readers() {
    let today = LoanHeaderFixture::today();
    for query in ["", "?debug=1"] {
        for status in ["club", "free", "retired"] {
            let mut data = LoanHeaderFixture::world(true);
            let slug = if status == "club" {
                let p = data.player_mut(LOANEE).unwrap();
                LoanHeaderFixture::improve(p);
                p.slug()
            } else {
                let mut p =
                    PerformanceFixture::player(77, "Keeper", PlayerPositionType::Goalkeeper);
                LoanHeaderFixture::improve(&mut p);
                let slug = p.slug();
                if status == "free" {
                    data.free_agents.push(p);
                } else {
                    p.announce_retirement(today, RetirementReason::Age);
                    data.continents[0].countries[0].retired_players.add(p);
                }
                slug
            };
            data.reconcile_indexes();
            let html = LoanHeaderFixture::page(data, &slug, query, "en");
            assert!(html.contains("fm-stars"));
            for hidden in [
                "current_ability",
                "potential_ability",
                ">137<",
                ">186<",
                "12.35",
                "11.40",
                "development_comparison",
                "blueprint",
                "training_limit",
                "/development",
            ] {
                assert!(!html.contains(hidden), "{status} {query} {hidden}");
            }
            let up = html.matches("aria-label=\"Increased\"").count();
            let down = html.matches("aria-label=\"Decreased\"").count();
            if status == "retired" {
                assert_eq!((up, down), (0, 0));
                assert!(!html.contains("skill-period"));
            } else {
                assert_eq!(up, if status == "free" { 2 } else { 1 });
                assert_eq!(down, 1);
                let explanation = "Arrows show changes since 19 May 2030 of at least 0.10 points or a change in the displayed rating.";
                assert!(html.contains(&format!(
                    r#"<span id="skill-period" hidden>{explanation}</span>"#
                )));
                let tooltip = format!(r#"aria-describedby="skill-period" title="{explanation}""#);
                assert_eq!(html.matches(&tooltip).count(), up + down);
                assert!(html.contains(">↑</span>") && html.contains(">↓</span>"));
            }
        }
    }
}
