mod agent;
mod auth;
mod blocks;
mod client;
mod page;
mod traffic;

#[cfg(test)]
mod tests;

use self::auth::Auth;
use self::client::Client;
use self::traffic::Traffic;
use crate::I18nManager;
use axum::extract::{DefaultBodyLimit, Path, Request, State};
use axum::http::{
    HeaderMap, Method, StatusCode,
    header::{self, HeaderValue},
};
use axum::middleware::{Next, from_fn_with_state};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use std::net::IpAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::task::{self, JoinHandle};
use tokio::time::sleep;

pub(crate) struct Monitoring {
    traffic: Traffic,
    auth: Auth,
    docker_gateway: Option<IpAddr>,
    i18n: Arc<I18nManager>,
}

impl Monitoring {
    pub(crate) fn new(i18n: Arc<I18nManager>) -> Arc<Self> {
        Arc::new(Self {
            traffic: Traffic::default(),
            auth: Auth::from_env(),
            docker_gateway: Client::docker_gateway(),
            i18n,
        })
    }

    pub(crate) fn cleanup(self: &Arc<Self>) -> JoinHandle<()> {
        let weak = Arc::downgrade(self);
        task::spawn(async move {
            loop {
                sleep(Duration::from_secs(5)).await;
                let Some(monitor) = weak.upgrade() else { break };
                let now = Instant::now();
                monitor.auth.expire(now);
                monitor.traffic.expire(now).await;
            }
        })
    }

    pub(crate) fn attach(self: &Arc<Self>, pages: Router) -> Router {
        // Keep the admin routes outside the site's language/404 redirect middleware.
        // An operator who blocked their own address can still log in and undo it.
        let admin = Router::new()
            .route("/monitoring", get(Self::index).post(Self::login))
            .route("/monitoring/style.css", get(Self::stylesheet))
            .route("/monitoring/history.js", get(Self::history_script))
            .route("/monitoring/blocks.js", get(Self::blocks_script))
            .route("/monitoring/blocked/export", get(Self::export_blocks))
            .route("/monitoring/blocked/import", post(Self::import_blocks))
            .route("/monitoring/history/{ip}", get(Self::history))
            .route("/{lang}/monitoring", get(Self::localized))
            .route("/monitoring/login", post(Self::login))
            .route("/monitoring/logout", post(Self::logout))
            .route("/monitoring/block", post(Self::block))
            .route("/monitoring/unblock", post(Self::unblock))
            .layer(DefaultBodyLimit::max(4096))
            .layer(from_fn_with_state(self.clone(), Self::private))
            .with_state(self.clone());
        pages
            .layer(from_fn_with_state(self.clone(), Self::observe))
            .merge(admin)
    }

    async fn stylesheet() -> impl IntoResponse {
        (
            [(header::CONTENT_TYPE, "text/css; charset=utf-8")],
            concat!(include_str!("style.css"), "\n", include_str!("history.css")),
        )
    }

    async fn history_script() -> impl IntoResponse {
        (
            [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
            include_str!("history.js"),
        )
    }

    async fn history(
        State(state): State<Arc<Self>>,
        Path(ip): Path<IpAddr>,
        headers: HeaderMap,
    ) -> Response {
        if state.auth.session(&headers).is_none() {
            return StatusCode::UNAUTHORIZED.into_response();
        }
        Json(state.traffic.history(ip)).into_response()
    }

    async fn private(State(state): State<Arc<Self>>, mut request: Request, next: Next) -> Response {
        let client = Client::resolve(&request, state.docker_gateway);
        if request.method() == Method::POST && !client.same_origin(request.headers()) {
            return StatusCode::FORBIDDEN.into_response();
        }
        request.extensions_mut().insert(client);
        let mut response = next.run(request).await;
        let headers = response.headers_mut();
        headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
        // Same-origin form posts need an Origin the CSRF check can validate.
        headers.insert(
            header::REFERRER_POLICY,
            HeaderValue::from_static("same-origin"),
        );
        headers.insert(
            header::X_CONTENT_TYPE_OPTIONS,
            HeaderValue::from_static("nosniff"),
        );
        headers.insert(
            "x-robots-tag",
            HeaderValue::from_static("noindex, nofollow"),
        );
        headers.insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static(
            "default-src 'none'; connect-src 'self'; script-src 'self'; style-src 'self'; img-src 'self'; font-src 'self'; base-uri 'none'; frame-ancestors 'none'; form-action 'self'"
        ));
        response
    }

    async fn observe(State(state): State<Arc<Self>>, request: Request, next: Next) -> Response {
        let ip = Client::resolve(&request, state.docker_gateway).ip;
        // Charge each rejection once, with explicit IP blocks taking precedence.
        if state.traffic.reject_ip(ip) || state.traffic.agents.reject(request.headers()) {
            return StatusCode::FORBIDDEN.into_response();
        }
        let path = request.uri().path();
        if request.method() != Method::GET
            || path.starts_with("/api/")
            || path.starts_with("/static/")
        {
            return next.run(request).await;
        }
        let uri = request.uri().clone();
        let agent = request.headers().get(header::USER_AGENT).cloned();
        let response = next.run(request).await;
        if response.status().is_success()
            && response
                .headers()
                .get(header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .is_some_and(|v| {
                    v.split(';')
                        .next()
                        .unwrap_or_default()
                        .trim()
                        .eq_ignore_ascii_case("text/html")
                })
        {
            state.traffic.record(
                ip,
                agent
                    .as_ref()
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or_default(),
                uri.path(),
            );
        }
        response
    }
}
