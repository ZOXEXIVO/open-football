use super::*;
use crate::i18n::SUPPORTED_LANG_CODES;
use crate::player::get::routes::PlayerGetRoutes;
use crate::search::routes::SearchGetRoutes;
use crate::shared::performance_fixture::PerformanceFixture;
use crate::teams::scouting::routes::TeamScoutingRoutes;
use crate::teams::tactics::routes::TeamTacticsRoutes;
use crate::watchlist::routes::WatchlistRoutes;
use crate::{AiConfig, EventI18nManager, I18nManager, NewsI18nManager, WorkerRegistry, World};
use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode, header};
use chrono::{NaiveDate, NaiveTime};
use core::competitions::global::GlobalCompetitions;
use core::continent::Continent;
use core::league::LeagueCollection;
use core::shared::Location;
use core::{
    Club, ClubColors, ClubFacilities, ClubFinances, ClubStatus, Country, PlayerCollection,
    PlayerSkills, RetirementReason, StaffCollection, TeamCollection, TeamReputation,
    TrainingSchedule,
};
use core::{TeamType, club::ClubAcademy};
use serde_json::json;
use std::slice::from_ref;
use std::sync::{Arc, OnceLock};
use tokio::runtime::Builder;
use tower::ServiceExt;

const ON_TEAM: u32 = 1;
const FREE_AGENT: u32 = 2;
const RETIRED: u32 = 3;

struct WatchlistFixture;

impl WatchlistFixture {
    fn today() -> NaiveDate {
        NaiveDate::from_ymd_opt(2030, 6, 18).unwrap()
    }

    fn team(players: Vec<Player>) -> Team {
        Team::builder()
            .id(100)
            .league_id(None)
            .club_id(10)
            .name("Paris".to_string())
            .slug("paris".to_string())
            .team_type(TeamType::Main)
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

    fn world() -> SimulatorData {
        let club = Club::new(
            10,
            "Paris".to_string(),
            Location::new(1),
            ClubFinances::new(1_000_000, Vec::new()),
            ClubAcademy::new(3),
            ClubStatus::Professional,
            ClubColors::default(),
            TeamCollection::new(vec![Self::team(vec![PerformanceFixture::player(
                ON_TEAM,
                "Striker",
                PlayerPositionType::Striker,
            )])]),
            ClubFacilities::default(),
        );
        let mut retired =
            PerformanceFixture::player(RETIRED, "Keeper", PlayerPositionType::Goalkeeper);
        retired.announce_retirement(Self::today(), RetirementReason::Age);
        let mut country = Country::builder()
            .id(1)
            .code("fr".to_string())
            .slug("france".to_string())
            .name("France".to_string())
            .continent_id(1)
            .leagues(LeagueCollection::new(Vec::new()))
            .clubs(vec![club])
            .build()
            .unwrap();
        country.retired_players.add(retired);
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
        data.free_agents.push(PerformanceFixture::player(
            FREE_AGENT,
            "Midfielder",
            PlayerPositionType::MidfielderCenter,
        ));
        data
    }

    fn key(data: &SimulatorData, id: u32) -> String {
        WatchKey::of(data.player(id).unwrap()).to_string()
    }

    fn stranger(id: u32) -> String {
        let player = PerformanceFixture::player(id, "Somebody Else", PlayerPositionType::Striker);
        WatchKey::of(&player).to_string()
    }

    fn rows(data: &SimulatorData, keys: &[String]) -> Vec<WatchlistPlayerDto> {
        let i18n = I18nManager::new().for_lang("en");
        WatchlistRows::resolve(data, keys, &i18n, "en")
    }

    fn state(data: SimulatorData) -> GameAppData {
        static DATABASE: OnceLock<Arc<database::DatabaseEntity>> = OnceLock::new();
        let i18n = Arc::new(I18nManager::new());
        GameAppData {
            database: Arc::clone(
                DATABASE.get_or_init(|| Arc::new(database::DatabaseLoader::load())),
            ),
            world: World::start(Some(data), Arc::clone(&i18n)),
            news_i18n: Arc::new(NewsI18nManager::new()),
            events_i18n: Arc::new(EventI18nManager::new(&i18n)),
            i18n,
            workers: WorkerRegistry::empty(),
            ai: AiConfig::new(),
        }
    }

    // `#[tokio::test]` expands to `::core::future`, which this workspace's
    // own `core` crate shadows, so the runtime is built by hand.
    fn post_rows(keys: &[String]) -> String {
        Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(async {
                let app = WatchlistRoutes::routes().with_state(Self::state(Self::world()));
                let request = Request::post("/en/watchlist/rows")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(json!({ "keys": keys }).to_string()))
                    .unwrap();
                let response = app.oneshot(request).await.unwrap();
                assert_eq!(response.status(), StatusCode::OK);
                let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
                String::from_utf8(bytes.to_vec()).unwrap()
            })
    }
}

#[test]
fn a_matching_key_yields_a_team_row() {
    let data = WatchlistFixture::world();
    let key = WatchlistFixture::key(&data, ON_TEAM);
    let rows = WatchlistFixture::rows(&data, from_ref(&key));
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].watch_key, key);
    assert_eq!(rows[0].team_name, "Paris");
    assert!(!rows[0].retired);
}

#[test]
fn a_key_for_another_person_under_the_same_id_yields_no_row() {
    let data = WatchlistFixture::world();
    let keys = [ON_TEAM, FREE_AGENT, RETIRED].map(WatchlistFixture::stranger);
    assert!(WatchlistFixture::rows(&data, &keys).is_empty());
}

#[test]
fn an_unknown_id_yields_no_row() {
    let data = WatchlistFixture::world();
    let keys = [WatchlistFixture::stranger(999), "garbage".to_string()];
    assert!(WatchlistFixture::rows(&data, &keys).is_empty());
}

#[test]
fn a_free_agent_is_labelled_free_agent() {
    let data = WatchlistFixture::world();
    let rows = WatchlistFixture::rows(&data, &[WatchlistFixture::key(&data, FREE_AGENT)]);
    let i18n = I18nManager::new().for_lang("en");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].team_name, i18n.t("free_agent"));
    assert!(!rows[0].retired);
}

#[test]
fn a_retired_player_is_labelled_retired() {
    let data = WatchlistFixture::world();
    let rows = WatchlistFixture::rows(&data, &[WatchlistFixture::key(&data, RETIRED)]);
    let i18n = I18nManager::new().for_lang("en");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].team_name, i18n.t("retired"));
    assert!(rows[0].retired);
    assert_eq!(rows[0].conditions, 0);
}

#[test]
fn a_duplicated_key_yields_one_row() {
    let data = WatchlistFixture::world();
    let key = WatchlistFixture::key(&data, ON_TEAM);
    let rows = WatchlistFixture::rows(&data, &[key.clone(), key]);
    assert_eq!(rows.len(), 1);
}

#[test]
fn rows_are_sorted_by_position() {
    let data = WatchlistFixture::world();
    let keys = [ON_TEAM, FREE_AGENT, RETIRED].map(|id| WatchlistFixture::key(&data, id));
    let order: Vec<_> = WatchlistFixture::rows(&data, &keys)
        .iter()
        .map(|row| row.position_sort)
        .collect();
    assert_eq!(
        order,
        [
            PlayerPositionType::Goalkeeper,
            PlayerPositionType::MidfielderCenter,
            PlayerPositionType::Striker,
        ]
    );
}

#[test]
fn the_rows_endpoint_renders_only_matching_keys() {
    let data = WatchlistFixture::world();
    let kept = WatchlistFixture::key(&data, ON_TEAM);
    let stale = WatchlistFixture::stranger(FREE_AGENT);
    let html = WatchlistFixture::post_rows(&[kept.clone(), stale.clone()]);
    assert_eq!(html.matches("<tr data-watch-key=").count(), 1);
    assert!(html.contains(&format!("<tr data-watch-key=\"{kept}\">")));
    assert!(!html.contains(&stale));
}

#[test]
fn the_rows_endpoint_shows_the_empty_state_when_nothing_resolves() {
    let html = WatchlistFixture::post_rows(&[WatchlistFixture::stranger(999)]);
    assert!(!html.contains("data-watch-key"));
    assert!(html.contains(I18nManager::new().for_lang("en").t("no_watchlist_players")));
}

/// Exercise the HTTP views against a side with one surviving historical starter.
struct PerformancePages;

impl PerformancePages {
    fn world(swapped: bool) -> (SimulatorData, String) {
        use core::club::player::statistics::RecruitmentObservation;
        use core::r#match::{TeamScore, squad::selection::TacticalDuty};
        use core::transfers::{
            DetailedScoutingReport, ReportBasis, ScoutingRecommendation, TransferNeedReason,
        };
        use core::{MatchHistoryItem, MatchTacticType, Tactics};
        let mut world = WatchlistFixture::world();
        let today = WatchlistFixture::today();
        let club = &mut world.continents[0].countries[0].clubs[0];
        let team = &mut club.teams.teams[0];
        let player = &mut team.players.players[0];
        player.player_attributes.condition = 9500;
        let fixture = "paris-league-24";
        PerformanceFixture::played(player, today, fixture, 7.7);
        let slug = player.slug();
        let mut report = DetailedScoutingReport {
            basis: Some(ReportBasis {
                current: None,
                projection: None,
                fixture: None,
                advice: None,
                confidence: 0.75,
                date: today,
                observer: Some(55),
                duty: TacticalDuty::Attack,
                reason: Some(TransferNeedReason::FormationGap),
                attended: true,
                evidence: RecruitmentObservation::from_fixture(player, fixture, team.id, today),
                question: Some("sc_watch_duty"),
            }),
            player_id: player.id,
            assignment_id: 7,
            assessed_ability: 111,
            assessed_potential: 118,
            confidence: 0.43,
            estimated_value: 150_000.0,
            recommendation: ScoutingRecommendation::Consider,
            role_fit: 1.0,
            risk_flags: Vec::new(),
        };
        club.transfer_plan.scouting_reports.push(report.clone());
        report.basis = None;
        report.player_id = 20;
        club.transfer_plan.scouting_reports.push(report);
        team.match_history.add(
            MatchHistoryItem::new(world.date, 201, (TeamScore::new(100), TeamScore::new(201)))
                .with_fixture(fixture.into(), 1, None)
                .with_tactic(Some(MatchTacticType::T442))
                .with_starting_eleven(vec![
                    (
                        ON_TEAM,
                        *Tactics::new(MatchTacticType::T442)
                            .positions()
                            .last()
                            .unwrap(),
                    ),
                    (999, PlayerPositionType::DefenderLeft),
                ]),
        );
        for id in (11..=28).rev() {
            let mut newcomer = PerformanceFixture::player(
                id,
                &format!("Scholar {id}"),
                PlayerPositionType::DefenderLeft,
            );
            newcomer.player_attributes.condition = 9500;
            team.players.players.push(newcomer);
        }
        for player in &mut team.players.players {
            player.player_attributes.current_ability = if swapped {
                200 - player.id as u8
            } else {
                player.id as u8
            };
            player.player_attributes.potential_ability = if swapped { 1 } else { 190 };
            player.skills = PlayerSkills::flat_for_ability(if swapped { 180 } else { 40 });
        }
        world.reconcile_indexes();
        (world, slug)
    }

    async fn get(app: &axum::Router, uri: &str) -> String {
        let response = app
            .clone()
            .oneshot(Request::get(uri).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK, "{uri}");
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        String::from_utf8(bytes.to_vec())
            .unwrap()
            .replace("&#x27;", "'")
            .replace("&#39;", "'")
            .replace("&amp;", "&")
    }

    fn router(world: SimulatorData) -> axum::Router {
        SearchGetRoutes::router()
            .merge(PlayerGetRoutes::create())
            .merge(TeamTacticsRoutes::router())
            .merge(TeamScoutingRoutes::router())
            .with_state(WatchlistFixture::state(world))
    }
}

struct RatingGroups;

impl RatingGroups {
    fn in_html<'a>(html: &'a str, class: &str) -> Vec<&'a str> {
        let opening = format!("<span class=\"{class}\" ");
        html.lines()
            .filter_map(|line| line.trim().strip_prefix(&opening))
            .collect()
    }

    fn assert_known(group: &str, score: &str, i18n: &I18n, classes: [&str; 5]) {
        let label = format!("role=\"img\" aria-label=\"{score}/5\"");
        assert!(group.starts_with(&label), "{group}");
        let title = format!(
            "title=\"{} · {} · {} 13%\"",
            i18n.t("assessment_public"),
            i18n.t("assessment_provisional"),
            i18n.t("assessment_confidence")
        );
        assert!(group.contains(&title), "{group}");
        Self::assert_glyphs(group, classes);
    }

    fn assert_missing(group: &str, i18n: &I18n) {
        let label = format!("role=\"img\" aria-label=\"{}\">", i18n.t("unknown"));
        assert!(group.starts_with(&label), "{group}");
        Self::assert_glyphs(group, ["star"; 5]);
    }

    fn assert_glyphs(group: &str, classes: [&str; 5]) {
        let (_, contents) = group.split_once('>').unwrap();
        let expected = classes
            .map(|class| format!("<span class=\"{class}\" aria-hidden=\"true\"></span>"))
            .concat();
        assert_eq!(contents.strip_suffix("</span>").unwrap(), expected);
    }
}

#[test]
fn watchlist_distinguishes_unavailable_and_one_star_ratings() {
    let mut world = WatchlistFixture::world();
    let today = WatchlistFixture::today();
    for (id, grade) in [(FREE_AGENT, 2.7), (ON_TEAM, 6.5)] {
        PerformanceFixture::played(world.player_mut(id).unwrap(), today, "star-rating", grade);
    }
    let keys = [RETIRED, FREE_AGENT, ON_TEAM].map(|id| WatchlistFixture::key(&world, id));
    let i18n = I18nManager::new().for_lang("fr");
    let template = WatchlistRowsTemplate {
        players: WatchlistRows::resolve(&world, &keys, &i18n, "fr"),
        lang: "fr".into(),
        i18n,
    };
    let html = template.render().unwrap();
    let ratings = RatingGroups::in_html(&html, "fm-stars");
    let [
        retired_ability,
        retired_potential,
        free_agent_ability,
        free_agent_potential,
        striker_ability,
        striker_potential,
    ] = ratings.as_slice()
    else {
        panic!("expected six rating groups, found {}", ratings.len());
    };

    assert_ne!(template.i18n.t("unknown"), "Unknown");
    for group in [
        retired_ability,
        retired_potential,
        free_agent_potential,
        striker_potential,
    ] {
        RatingGroups::assert_missing(group, &template.i18n);
    }
    RatingGroups::assert_known(
        free_agent_ability,
        "1",
        &template.i18n,
        ["star provisional", "star", "star", "star", "star"],
    );
    RatingGroups::assert_known(
        striker_ability,
        "2.5",
        &template.i18n,
        [
            "star provisional",
            "star provisional",
            "star half provisional",
            "star",
            "star",
        ],
    );
}

#[test]
fn rendered_search_debug_tactics_and_localised_reports_follow_the_same_performances() {
    Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async {
            let languages = I18nManager::new();
            let english = languages.for_lang("en");
            let mut pictures = Vec::new();
            for swapped in [false, true] {
                let (world, slug) = PerformancePages::world(swapped);
                let app = PerformancePages::router(world);
                let json = PerformancePages::get(&app, "/api/search?q=scholar").await;
                let response: serde_json::Value = serde_json::from_str(&json).unwrap();
                let ids: Vec<_> = response["players"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|p| p["id"].as_u64().unwrap())
                    .collect();
                assert_eq!(ids, (11..=25).collect::<Vec<_>>());
                let player =
                    PerformancePages::get(&app, &format!("/en/players/{slug}?debug=1")).await;
                assert!(player.contains("data-debug=\"squad-selection\""));
                assert!(
                    !player.contains("data-field=\"current_ability\"")
                        && !player.contains("data-field=\"potential_ability\"")
                );
                let stars = RatingGroups::in_html(&player, "fm-stars fm-stars-lg");
                let [ability, potential] = stars.as_slice() else {
                    panic!("expected two rating groups, found {}", stars.len());
                };
                RatingGroups::assert_known(
                    ability,
                    "4",
                    &english,
                    [
                        "star provisional",
                        "star provisional",
                        "star provisional",
                        "star provisional",
                        "star",
                    ],
                );
                RatingGroups::assert_missing(potential, &english);
                let tactics = PerformancePages::get(&app, "/en/teams/paris/tactics").await;
                assert!(
                    tactics.contains(">7.7<") && tactics.contains(">Unknown<"),
                    "recorded grade and unassessed filler"
                );
                pictures.push((
                    json,
                    stars.join("\n"),
                    tactics
                        .lines()
                        .filter(|l| l.contains("fm-aw-pitch-"))
                        .map(str::trim)
                        .collect::<Vec<_>>()
                        .join("\n"),
                ));
                if !swapped {
                    for &lang in SUPPORTED_LANG_CODES {
                        let i18n = languages.for_lang(lang);
                        let html =
                            PerformancePages::get(&app, &format!("/{lang}/teams/paris/scouting"))
                                .await;
                        for key in [
                            "sc_firsthand",
                            "sc_unverified",
                            "sc_watch_duty",
                            "sc_watch_minutes",
                        ] {
                            assert!(html.contains(i18n.t(key)), "{lang} {key}");
                        }
                        assert!(html.contains("paris-league-24") && html.contains("43%"));
                    }
                }
            }
            assert_eq!(pictures[0], pictures[1]);
        });
}

#[test]
fn responsible_youth_coach_and_parent_have_their_own_readings() {
    use core::club::mind::organs::memory::ActorRef;
    use core::{StaffClubContract, StaffPosition, StaffStatus, StaffStub};
    let date = WatchlistFixture::today();
    let mut team = WatchlistFixture::team(Vec::new());
    team.team_type = TeamType::U18;
    let mut player = PerformanceFixture::player(71, "Junior", PlayerPositionType::Striker);
    player.birth_date = NaiveDate::from_ymd_opt(2013, 1, 1).unwrap();
    let public = PotentialStarsView::public(&player, date);
    assert_eq!(PotentialStarsView::for_team(&player, &team, date), public);
    let mut coach = StaffStub::build();
    coach.id = 19;
    coach.contract = Some(StaffClubContract::new(
        20000,
        NaiveDate::from_ymd_opt(2031, 6, 30).unwrap(),
        StaffPosition::Coach,
        StaffStatus::Active,
    ));
    team.staffs.staffs.push(coach);
    team.staffs.responsibility.training.training_youth_team = Some(19);
    let team_read = PotentialStarsView::for_team(&player, &team, date);
    assert_eq!(team_read.current.source, "staff_coach");
    assert!(team_read.current.provisional && team_read.potential.provisional);
    assert_eq!(
        team_read,
        PotentialStarsView::for_academy(&player, &team, date)
    );
    let mut parent = StaffStub::build();
    parent.id = 77;
    let context = parent.mind_context(date, 31);
    parent
        .mind
        .form_judgement(ActorRef::player(player.id), 0.60, 0.78, &context);
    assert_ne!(
        team_read,
        PotentialStarsView::for_club(&player, &parent, None, None, date)
    );
    team.players.players.push(PerformanceFixture::player(
        2,
        "Newcomer",
        PlayerPositionType::Striker,
    ));
    assert_eq!(
        team_read,
        PotentialStarsView::for_team(&player, &team, date)
    );
    team.staffs.staffs.clear();
    assert_eq!(PotentialStarsView::for_team(&player, &team, date), public);
    assert_eq!(
        PotentialStarsView::for_academy(&player, &team, date),
        public
    );
}

impl PerformancePages {
    fn rated_world(day: i64) -> SimulatorData {
        use chrono::Duration;
        use core::{CallUpReason, NationalSquadPlayer};
        let mut world = WatchlistFixture::world();
        let today = WatchlistFixture::today();
        world.date += Duration::days(day);
        let country = &mut world.continents[0].countries[0];
        country.national_team.squad.push(NationalSquadPlayer {
            player_id: ON_TEAM,
            club_id: 10,
            team_id: 100,
            primary_reason: CallUpReason::CurrentForm,
            secondary_reasons: Vec::new(),
        });
        let mut junior = PerformanceFixture::player(70, "Scholar", PlayerPositionType::Striker);
        junior.birth_date = NaiveDate::from_ymd_opt(2013, 1, 1).unwrap();
        let club = &mut country.clubs[0];
        let first = &mut club.teams.teams[0].players.players[0];
        for i in 1..=day / 5 {
            let at = today + Duration::days(i * 5);
            let name = format!("game-{i}");
            let grade = if i <= 8 {
                5.4
            } else if i <= 16 {
                8.6
            } else {
                4.7
            };
            PerformanceFixture::display(first, at, &name, grade, Some(6800), TeamType::Main);
            PerformanceFixture::display(&mut junior, at, &name, grade, Some(720), TeamType::U18);
            PerformanceFixture::display(
                &mut world.free_agents[0],
                at,
                &name,
                grade,
                Some(6800),
                TeamType::Main,
            );
        }
        club.academy.players.players.push(junior);
        world.reconcile_indexes();
        world
    }

    async fn ratings(day: i64) -> Vec<Vec<String>> {
        use crate::countries::free_agents::routes::CountryFreeAgentsRoutes;
        use crate::countries::squad::routes::CountrySquadRoutes;
        use crate::teams::academy::routes::TeamAcademyRoutes;
        use crate::teams::get::routes::TeamGetRoutes;
        let world = Self::rated_world(day);
        let key = WatchlistFixture::key(&world, ON_TEAM);
        let slug = world.player(ON_TEAM).unwrap().slug();
        let lang = I18nManager::new().for_lang("en");
        let watch = WatchlistRowsTemplate {
            players: WatchlistRows::resolve(&world, &[key], &lang, "en"),
            lang: "en".into(),
            i18n: lang,
        }
        .render()
        .unwrap();
        let app = TeamGetRoutes::router()
            .merge(TeamAcademyRoutes::router())
            .merge(PlayerGetRoutes::create())
            .merge(CountrySquadRoutes::router())
            .merge(CountryFreeAgentsRoutes::router())
            .with_state(WatchlistFixture::state(world));
        let extract = |html: &str| {
            let ratings = html
                .split("role=\"img\" aria-label=\"")
                .skip(1)
                .filter_map(|s| s.split_once('"').map(|(score, _)| score))
                .filter(|s| s.ends_with("/5") || *s == "Unknown")
                .map(str::to_owned)
                .collect::<Vec<_>>();
            assert_eq!(ratings.len(), 2, "{ratings:?}");
            ratings
        };
        let mut scores = vec![extract(&watch)];
        for url in [
            "/en/teams/paris",
            &format!("/en/players/{slug}"),
            "/en/countries/france",
            "/en/countries/france/free-agents",
            "/en/teams/paris/academy",
        ] {
            let pair = extract(&Self::get(&app, url).await);
            assert_eq!(pair, extract(&Self::get(&app, url).await), "{url}");
            scores.push(pair);
        }
        scores
    }
}

#[test]
fn all_six_views_follow_upgrades_and_downgrades() {
    Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async {
            let early = PerformancePages::ratings(40).await;
            let peak = PerformancePages::ratings(80).await;
            let late = PerformancePages::ratings(240).await;
            for i in 0..6 {
                for field in 0..2 {
                    let score = |view: &[Vec<String>]| {
                        view[i][field]
                            .trim_end_matches("/5")
                            .parse::<f32>()
                            .unwrap()
                    };
                    assert!(
                        score(&early) < score(&peak) && score(&late) < score(&peak),
                        "{i} {early:?} {peak:?} {late:?}"
                    );
                }
                if i < 4 {
                    assert_eq!(peak[i], peak[0]);
                }
            }
            assert_eq!(peak[5][1], "5/5");
            assert!(matches!(peak[5][0].as_str(), "1/5" | "1.5/5" | "2/5"));
        });
}
