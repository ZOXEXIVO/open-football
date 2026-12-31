#![cfg_attr(not(test), forbid(clippy::too_many_lines))]
#![cfg_attr(test, allow(clippy::too_many_lines))]

use axum::http::StatusCode;
mod about;
mod ai;
mod champions_league;
mod conference_league;
mod continental;
mod copa_libertadores;
mod countries;
mod cups;
mod date;
mod error;
mod europa_league;
mod face;
mod game;
pub mod i18n;
mod leagues;
mod r#match;
mod monitoring;
mod national_competitions;
mod player;
mod playoffs;
mod routes;
mod search;
pub mod settings;
mod shared;
#[cfg(feature = "rating-census")]
pub use shared::potential_stars::{PotentialStarsView, StarRating};
mod staff;
mod teams;
mod views;
mod watchlist;
pub mod worker;
mod workers;
mod world;

pub use settings::Settings;

pub use ai::{AiConfig, ModelSettings};
pub use error::{ApiError, ApiResult};
pub use i18n::events::{EventI18n, EventI18nManager};
pub use i18n::news::{NewsI18n, NewsI18nManager};
pub use i18n::{I18n, I18nManager};
pub use worker::{
    DistributedDispatcher, WorkerRegistry, WorkerServer, WorkerSnapshot, WorkerStatus,
};
pub use world::World;

use crate::monitoring::Monitoring;
use crate::routes::ServerRoutes;
use axum::response::IntoResponse;
use database::DatabaseEntity;
use log::{error, info};
use std::net::SocketAddr;
use std::sync::Arc;
use tokio::net::TcpListener;
use tower::ServiceBuilder;
use tower_http::catch_panic::CatchPanicLayer;

pub struct FootballSimulatorServer {
    data: GameAppData,
}

impl FootballSimulatorServer {
    pub fn new(data: GameAppData) -> Self {
        FootballSimulatorServer { data }
    }

    pub async fn run(&self) {
        let monitoring = Monitoring::new(Arc::clone(&self.data.i18n));
        let app = monitoring
            .attach(ServerRoutes::create().with_state(self.data.clone()))
            .layer(
                ServiceBuilder::new()
                    // Catch panics in handlers and convert them to 500 errors
                    .layer(CatchPanicLayer::custom(|_err| {
                        (
                            StatusCode::INTERNAL_SERVER_ERROR,
                            "Internal server error - handler panicked".to_string(),
                        )
                            .into_response()
                    })),
            );

        let addr = SocketAddr::from(([0, 0, 0, 0], 18000));

        let listener = match TcpListener::bind(addr).await {
            Ok(listener) => listener,
            Err(e) => {
                error!("Failed to bind to address {}: {}", addr, e);
                panic!("Cannot start server without binding to port");
            }
        };

        info!("listen at: http://localhost:18000");

        let cleanup = monitoring.cleanup();
        let service = app.into_make_service_with_connect_info::<SocketAddr>();
        if let Err(e) = axum::serve(listener, service).await {
            error!("Server error: {}", e);
            error!("Server stopped unexpectedly, but not crashing the process");
        }
        cleanup.abort();
    }
}

pub struct GameAppData {
    pub database: Arc<DatabaseEntity>,
    pub world: World,
    pub i18n: Arc<I18nManager>,
    /// Press vocabulary, scoped away from `i18n` so the chrome bundle every
    /// page clones stays small. Only the newspaper pages resolve against it.
    pub news_i18n: Arc<NewsI18nManager>,
    /// Happiness-event vocabulary, scoped for the same reason. Only the
    /// player events page resolves against it.
    pub events_i18n: Arc<EventI18nManager>,
    /// Live registry of distributed match workers. Always present;
    /// starts empty and is populated at runtime from the /workers page.
    pub workers: WorkerRegistry,
    /// In-memory decision-model connection, set from the home-page
    /// "AI" badge dialog. Unset until the operator saves settings.
    pub ai: AiConfig,
}

impl Clone for GameAppData {
    fn clone(&self) -> Self {
        GameAppData {
            database: Arc::clone(&self.database),
            world: self.world.clone(),
            i18n: Arc::clone(&self.i18n),
            news_i18n: Arc::clone(&self.news_i18n),
            events_i18n: Arc::clone(&self.events_i18n),
            workers: self.workers.clone(),
            ai: self.ai.clone(),
        }
    }
}
