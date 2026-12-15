use super::*;
use crate::shared::performance_fixture::PerformanceFixture;
use crate::{AiConfig, EventI18nManager, I18nManager, NewsI18nManager, WorkerRegistry, World};
use axum::body::{Body, to_bytes};
use axum::http::Request;
use chrono::NaiveDate;
use core::competitions::global::GlobalCompetitions;
use core::{PlayerPositionType, SimulatorData};
use database::DatabaseLoader;
use shared::SkinDist;
use std::sync::Arc;
use tokio::runtime::Builder;
use tower::ServiceExt;

#[test]
fn weight_is_relative_to_height_with_independent_fallbacks() {
    let heft = FacePortrait::heft;
    assert_eq!(heft(180, 60), -2.0);
    assert!(heft(180, 75).abs() < 0.1);
    assert_eq!(heft(180, 90), 2.5);
    assert!(heft(170, 75) > heft(190, 75));
    assert_eq!(heft(0, 0), heft(180, 75));
    assert_eq!(heft(149, 70), heft(180, 70));
    assert_eq!(heft(175, 44), heft(175, 75));
    assert_eq!(heft(255, 45), -2.0);
    assert_eq!(heft(150, 255), 2.5);
}

struct FaceFixture;

impl FaceFixture {
    const PLAYER: u32 = 2_000_265_953;

    fn world() -> SimulatorData {
        let date = NaiveDate::from_ymd_opt(2026, 6, 18).unwrap();
        let mut data = SimulatorData::new(
            date.and_hms_opt(12, 0, 0).unwrap(),
            Vec::new(),
            GlobalCompetitions::new(Vec::new()),
        );
        let mut player =
            PerformanceFixture::player(Self::PLAYER, "Striker", PlayerPositionType::Striker);
        player.player_attributes.height = 180;
        player.player_attributes.weight = 75;
        player.attributes.temperament = 10.0;
        player.attributes.dirtiness = 10.0;
        data.free_agents.push(player);
        data
    }

    async fn get(state: &GameAppData, id: u32, query: &str) -> Response {
        let request = Request::get(format!("/api/players/{id}/face.svg{query}"))
            .body(Body::empty())
            .unwrap();
        FaceRoutes::router()
            .with_state(state.clone())
            .oneshot(request)
            .await
            .unwrap()
    }

    async fn check_frame(state: &GameAppData, query: &str, frame: FaceFrame) {
        let response = Self::get(state, Self::PLAYER, query).await;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()[header::CONTENT_TYPE], "image/svg+xml");
        assert_eq!(
            response.headers()[header::CACHE_CONTROL],
            "public, max-age=86400, immutable"
        );
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let expected = FacePortrait::svg(
            Self::PLAYER,
            26,
            SkinDist::default(),
            FacePortrait::heft(180, 75),
            0.5,
            None,
            frame,
        );
        assert!(body == expected, "wrong frame or player for {query}");
        assert!(!expected.contains("href=") && !expected.contains("<script"));
        assert!(expected.split("url(").skip(1).all(|s| s.starts_with('#')));
    }
}

#[test]
fn face_route_preserves_cache_keys_frames_and_errors() {
    Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async {
            let i18n = Arc::new(I18nManager::new());
            let mut state = GameAppData {
                database: Arc::new(DatabaseLoader::load()),
                world: World::start(None, Arc::clone(&i18n)),
                news_i18n: Arc::new(NewsI18nManager::new()),
                events_i18n: Arc::new(EventI18nManager::new(&i18n)),
                i18n,
                workers: WorkerRegistry::empty(),
                ai: AiConfig::new(),
            };
            let unavailable = FaceFixture::get(&state, FaceFixture::PLAYER, "").await;
            assert_eq!(unavailable.status(), StatusCode::SERVICE_UNAVAILABLE);
            state.world = World::start(Some(FaceFixture::world()), Arc::clone(&state.i18n));
            let missing = FaceFixture::get(&state, 999, "?cutout=1").await;
            assert_eq!(missing.status(), StatusCode::NOT_FOUND);

            for query in ["", "?v=16", &format!("?v={FACE_VERSION}")] {
                FaceFixture::check_frame(&state, query, FaceFrame::Portrait).await;
            }
            for query in [
                "?cutout=1",
                "?cutout=1&v=16",
                &format!("?cutout=1&v={FACE_VERSION}"),
            ] {
                FaceFixture::check_frame(&state, query, FaceFrame::Cutout).await;
            }
        });
}
