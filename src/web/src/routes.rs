use crate::GameAppData;
use crate::about::routes::AboutRoutes;
use crate::ai::routes::AiRoutes;
use crate::champions_league::champions_league_routes;
use crate::conference_league::conference_league_routes;
use crate::copa_libertadores::copa_libertadores_routes;
use crate::countries::country_routes;
use crate::cups::cup_routes;
use crate::date::CurrentDateRoutes;
use crate::europa_league::europa_league_routes;
use crate::face::face_routes;
use crate::game::GameRoutes;
use crate::i18n::{I18nManager, SUPPORTED_LANG_CODES};
use crate::leagues::address::LeagueAddress;
use crate::leagues::league_routes;
use crate::r#match::routes::match_routes;
use crate::national_competitions::national_competitions_routes;
use crate::player::player_routes;
use crate::playoffs::playoff_routes;
use crate::search::search_routes;
use crate::shared::default_handler::DefaultHandler;
use crate::staff::staff_routes;
use crate::teams::team_routes;
use crate::watchlist::routes::WatchlistRoutes;
use crate::workers::routes::WorkersRoutes;
use axum::Router;
use axum::extract::{Request, State};
use axum::http::HeaderMap;
use axum::http::header::ACCEPT_LANGUAGE;
use axum::http::header::CONTENT_TYPE;
use axum::middleware::Next;
use axum::middleware::from_fn;
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::get;
use core::SimulatorData;

impl ServerRoutes {
    async fn root_redirect(headers: HeaderMap) -> impl IntoResponse {
        let accept_language = headers
            .get(ACCEPT_LANGUAGE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("en");
        let lang = I18nManager::detect_language(accept_language);
        Redirect::temporary(&format!("/{}", lang))
    }
}

impl ServerRoutes {
    async fn sitemap_xml(State(state): State<GameAppData>) -> impl IntoResponse {
        let date = chrono::Utc::now().format("%Y-%m-%d").to_string();
        let world = state.world.snapshot();
        let xml = Sitemap::render(world.as_deref(), &date);

        ([(CONTENT_TYPE, "application/xml")], xml)
    }
}

struct Sitemap;

impl Sitemap {
    fn render(world: Option<&SimulatorData>, date: &str) -> String {
        let mut xml = String::from(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
            <urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n",
        );

        // Language root pages — monthly
        for lang in SUPPORTED_LANG_CODES {
            xml.push_str(&format!(
                "  <url>\n    <loc>https://open-football.org/{}</loc>\n    <lastmod>{}</lastmod>\n    <changefreq>monthly</changefreq>\n  </url>\n",
                lang, date
            ));
        }

        // The about page is static copy, so it changes less often than
        // anything else here — but it is the page a first-time visitor
        // should be able to find.
        for lang in SUPPORTED_LANG_CODES {
            xml.push_str(&format!(
                "  <url>\n    <loc>https://open-football.org/{}/about</loc>\n    <lastmod>{}</lastmod>\n    <changefreq>monthly</changefreq>\n  </url>\n",
                lang, date
            ));
        }

        // Senior league pages (youth divisions are `friendly`) and all club team
        // pages — daily
        if let Some(sim) = world {
            Self::push_world(&mut xml, sim, date);
        }

        xml.push_str("</urlset>\n");
        xml
    }

    fn push_world(xml: &mut String, sim: &SimulatorData, date: &str) {
        for continent in &sim.continents {
            for country in &continent.countries {
                for league in country.leagues.leagues.iter().filter(|l| !l.friendly) {
                    let address = LeagueAddress::new(&country.slug, &league.slug);
                    for lang in SUPPORTED_LANG_CODES {
                        xml.push_str(&format!(
                            "  <url>\n    <loc>https://open-football.org{}</loc>\n    <lastmod>{}</lastmod>\n    <changefreq>daily</changefreq>\n  </url>\n",
                            address.url(lang), date
                        ));
                    }
                }
                for club in &country.clubs {
                    for team in &club.teams.teams {
                        if team.team_type != core::TeamType::Main {
                            continue;
                        }
                        for lang in SUPPORTED_LANG_CODES {
                            xml.push_str(&format!(
                                "  <url>\n    <loc>https://open-football.org/{}/teams/{}</loc>\n    <lastmod>{}</lastmod>\n    <changefreq>daily</changefreq>\n  </url>\n",
                                lang, team.slug, date
                            ));
                        }
                    }
                }
            }
        }
    }
}

/// Middleware that turns user-facing errors into redirects to the home page.
///
/// Pre-handler: rejects unsupported language prefixes (e.g. `/saas/countries/...`).
/// Post-handler: catches any 4xx response (not-found entity, invalid path param).
impl ServerRoutes {
    async fn redirect_on_error(request: Request, next: Next) -> Response {
        let path = request.uri().path();

        // Never redirect API endpoints or static assets
        if path.starts_with("/api/") || path.starts_with("/static/") {
            return next.run(request).await;
        }

        // Check language prefix before running the handler
        let first_segment = path.trim_start_matches('/').split('/').next().unwrap_or("");

        // Only validate paths that look like /{lang}/... (skip `/`, `/sitemap.xml`, assets)
        if !first_segment.is_empty()
            && path.matches('/').count() > 1
            && !SUPPORTED_LANG_CODES.contains(&first_segment)
        {
            return Redirect::temporary("/").into_response();
        }

        let response = next.run(request).await;

        if response.status().is_client_error() {
            Redirect::temporary("/").into_response()
        } else {
            response
        }
    }
}

pub struct ServerRoutes;

impl ServerRoutes {
    pub fn create() -> Router<GameAppData> {
        Router::<GameAppData>::new()
            .route("/", get(Self::root_redirect))
            .route("/sitemap.xml", get(Self::sitemap_xml))
            .merge(champions_league_routes())
            .merge(europa_league_routes())
            .merge(conference_league_routes())
            .merge(copa_libertadores_routes())
            .merge(national_competitions_routes())
            .merge(country_routes())
            .merge(cup_routes())
            .merge(playoff_routes())
            .merge(GameRoutes::routes())
            .merge(league_routes())
            .merge(team_routes())
            .merge(player_routes())
            .merge(staff_routes())
            .merge(match_routes())
            .merge(CurrentDateRoutes::routes())
            .merge(face_routes())
            .merge(WatchlistRoutes::routes())
            .merge(search_routes())
            .merge(AboutRoutes::routes())
            .merge(WorkersRoutes::routes())
            .merge(AiRoutes::routes())
            .fallback(DefaultHandler::serve)
            .layer(from_fn(Self::redirect_on_error))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{NaiveDate, NaiveTime};
    use core::club::ClubAcademy;
    use core::competitions::global::GlobalCompetitions;
    use core::continent::Continent;
    use core::league::{DayMonthPeriod, League, LeagueCollection, LeagueSettings};
    use core::shared::Location;
    use core::{
        Club, ClubColors, ClubFacilities, ClubFinances, ClubStatus, Country, PlayerCollection,
        StaffCollection, Team, TeamBuilder, TeamCollection, TeamReputation, TeamType,
        TrainingSchedule,
    };

    struct Fx;

    impl Fx {
        fn league(id: u32, slug: &str, friendly: bool) -> League {
            League::new(
                id,
                slug.to_string(),
                slug.to_string(),
                1,
                5_000,
                LeagueSettings {
                    season_starting_half: DayMonthPeriod::new(1, 8, 31, 12),
                    season_ending_half: DayMonthPeriod::new(1, 1, 31, 5),
                    tier: 1,
                    promotion_spots: 0,
                    relegation_spots: 0,
                    league_group: None,
                    split_season: false,
                },
                friendly,
            )
        }

        fn team(id: u32, slug: &str, league_id: u32, team_type: TeamType) -> Team {
            TeamBuilder::new()
                .id(id)
                .league_id(Some(league_id))
                .club_id(1)
                .name(slug.to_string())
                .slug(slug.to_string())
                .team_type(team_type)
                .players(PlayerCollection::new(Vec::new()))
                .staffs(StaffCollection::new(Vec::new()))
                .reputation(TeamReputation::new(500, 500, 500))
                .training_schedule(TrainingSchedule::new(
                    NaiveTime::from_hms_opt(9, 0, 0).unwrap(),
                    NaiveTime::from_hms_opt(15, 0, 0).unwrap(),
                ))
                .build()
                .unwrap()
        }

        /// France: Ligue 1 and a youth league; one club with a first team
        /// and a B team.
        fn world() -> SimulatorData {
            let club = Club::new(
                1,
                "PSG".to_string(),
                Location::new(1),
                ClubFinances::new(1_000_000, Vec::new()),
                ClubAcademy::new(3),
                ClubStatus::Professional,
                ClubColors::default(),
                TeamCollection::new(vec![
                    Self::team(10, "psg", 1, TeamType::Main),
                    Self::team(11, "psg-b", 2, TeamType::B),
                ]),
                ClubFacilities::default(),
            );
            let country = Country::builder()
                .id(1)
                .code("FR".to_string())
                .slug("france".to_string())
                .name("France".to_string())
                .continent_id(1)
                .leagues(LeagueCollection::new(vec![
                    Self::league(1, "ligue-1", false),
                    Self::league(2, "ligue-u19", true),
                ]))
                .clubs(vec![club])
                .build()
                .unwrap();
            SimulatorData::new(
                NaiveDate::from_ymd_opt(2026, 8, 26)
                    .unwrap()
                    .and_hms_opt(12, 0, 0)
                    .unwrap(),
                vec![Continent::new(
                    1,
                    "Europe".to_string(),
                    vec![country],
                    Vec::new(),
                )],
                GlobalCompetitions::new(Vec::new()),
            )
        }
    }

    #[test]
    fn a_senior_league_is_listed_under_its_country_in_every_language() {
        let xml = Sitemap::render(Some(&Fx::world()), "2026-08-26");

        for lang in SUPPORTED_LANG_CODES {
            assert!(
                xml.contains(&format!(
                    "<loc>https://open-football.org/{lang}/leagues/france/ligue-1</loc>\n    \
                     <lastmod>2026-08-26</lastmod>\n    <changefreq>daily</changefreq>"
                )),
                "{lang}"
            );
            assert!(xml.contains(&format!(
                "<loc>https://open-football.org/{lang}/teams/psg</loc>"
            )));
        }
        assert!(
            !xml.contains("ligue-u19"),
            "a friendly league is not listed"
        );
        assert!(
            !xml.contains("/teams/psg-b<"),
            "only first teams are listed"
        );
    }

    #[test]
    fn before_a_world_loads_only_the_static_pages_are_listed() {
        let xml = Sitemap::render(None, "2026-08-26");

        assert_eq!(xml.matches("<url>").count(), 2 * SUPPORTED_LANG_CODES.len());
        assert!(!xml.contains("/leagues/"));
    }
}
