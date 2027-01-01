use super::Monitoring;
use super::agent::{AGENT_BYTES, RuleError};
use super::auth::{Auth, LoginError};
use super::blocks::MAX_BLOCK_FILE_BYTES;
use super::client::Client;
use super::traffic::{ClientPage, ClientRow};
use crate::{I18n, I18nManager};
use askama::Template;
use axum::extract::{Extension, Form, Path, Query, State};
use axum::http::{
    HeaderMap, StatusCode,
    header::{ACCEPT_LANGUAGE, RETRY_AFTER, SET_COOKIE},
};
use axum::response::{IntoResponse, Redirect, Response};
use chrono::DateTime;
use serde::{Deserialize, Serialize};
use serde_urlencoded::to_string;
use std::net::IpAddr;
use std::sync::Arc;
use tokio::task::spawn_blocking;

#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub(super) struct View {
    lang: String,
    tab: String,
    q: String,
    page: usize,
    #[serde(skip_serializing)]
    imported: bool,
}

impl View {
    fn resolve(&mut self, headers: &HeaderMap) {
        if !I18nManager::is_supported_language(&self.lang) {
            let language = headers
                .get(ACCEPT_LANGUAGE)
                .and_then(|v| v.to_str().ok())
                .unwrap_or("en");
            self.lang = I18nManager::detect_language(language);
        }
        if self.tab != "blocked" {
            self.tab = "active".into();
        }
        self.q.truncate(self.q.floor_char_boundary(128));
        self.q = self.q.trim().into();
        self.page = self.page.max(1);
    }

    fn query(&self) -> String {
        to_string(self).expect("flat monitoring query")
    }

    fn url(&self) -> String {
        format!("/monitoring?{}", self.query())
    }

    fn redirect(&self) -> Redirect {
        Redirect::to(&self.url())
    }

    fn blocked(&self) -> bool {
        self.tab == "blocked"
    }

    fn action(&self) -> &'static str {
        if self.blocked() { "unblock" } else { "block" }
    }

    fn label(&self) -> &'static str {
        if self.blocked() {
            "mon_unblock"
        } else {
            "mon_block"
        }
    }
}

#[derive(Deserialize)]
pub(super) struct Credentials {
    username: String,
    password: String,
}

#[derive(Deserialize)]
pub(super) struct Action {
    csrf: String,
    ip: Option<String>,
    agent: Option<String>,
}

#[derive(Template, askama_web::WebTemplate)]
#[template(path = "monitoring/index.html")]
struct Screen {
    i18n: I18n,
    view: View,
    csrf: String,
    clients: ClientPage,
    message: &'static str,
}

impl View {
    fn language(&self, lang: &str) -> String {
        Self {
            lang: lang.into(),
            ..self.clone()
        }
        .url()
    }

    fn section(&self, tab: &str) -> String {
        Self {
            tab: tab.into(),
            q: String::new(),
            page: 1,
            ..self.clone()
        }
        .url()
    }

    fn next(&self) -> String {
        Self {
            page: self.page + 1,
            ..self.clone()
        }
        .url()
    }

    fn previous(&self) -> String {
        Self {
            page: self.page.saturating_sub(1),
            ..self.clone()
        }
        .url()
    }
}

impl ClientRow {
    fn last_seen(&self) -> String {
        self.last_visit
            .and_then(|seconds| DateTime::from_timestamp(seconds, 0))
            .map(|time| time.format("%H:%M:%S").to_string())
            .unwrap_or_else(|| "—".into())
    }
}

impl Monitoring {
    pub(super) async fn localized(
        Path(lang): Path<String>,
        Query(mut view): Query<View>,
    ) -> Redirect {
        view.lang = lang;
        view.redirect()
    }

    fn login_form(&self, view: View, message: &'static str) -> Screen {
        Screen {
            i18n: self.i18n.for_lang(&view.lang),
            view,
            csrf: String::new(),
            clients: ClientPage::default(),
            message,
        }
    }

    pub(super) async fn index(
        State(state): State<Arc<Self>>,
        Query(mut view): Query<View>,
        headers: HeaderMap,
    ) -> Response {
        view.resolve(&headers);
        let Some(id) = state.auth.session(&headers) else {
            return state.login_form(view, "").into_response();
        };
        state.dashboard(view, id, "").await
    }

    async fn dashboard(
        self: &Arc<Self>,
        mut view: View,
        id: &str,
        message: &'static str,
    ) -> Response {
        let state = Arc::clone(self);
        let (blocked, search, number) = (view.blocked(), view.q.clone(), view.page);
        let snapshot = spawn_blocking(move || state.traffic.page(blocked, &search, number)).await;
        let Ok(clients) = snapshot else {
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        };
        view.page = clients.number;
        Screen {
            i18n: self.i18n.for_lang(&view.lang),
            view,
            clients,
            csrf: self.auth.csrf(id),
            message,
        }
        .into_response()
    }

    pub(super) async fn login(
        State(state): State<Arc<Self>>,
        Extension(client): Extension<Client>,
        Query(mut view): Query<View>,
        headers: HeaderMap,
        Form(form): Form<Credentials>,
    ) -> Response {
        view.resolve(&headers);
        match state.auth.login(client.ip, &form.username, &form.password) {
            Ok(token) => (
                [(SET_COOKIE, Auth::cookie(&token, client.secure))],
                view.redirect(),
            )
                .into_response(),
            Err(LoginError::Invalid) => (
                StatusCode::UNAUTHORIZED,
                state.login_form(view, "mon_invalid_login"),
            )
                .into_response(),
            Err(LoginError::Limited(seconds)) => (
                StatusCode::TOO_MANY_REQUESTS,
                [(RETRY_AFTER, seconds.to_string())],
                state.login_form(view, "mon_limited"),
            )
                .into_response(),
        }
    }

    pub(super) async fn logout(
        State(state): State<Arc<Self>>,
        Extension(client): Extension<Client>,
        Query(mut view): Query<View>,
        headers: HeaderMap,
        Form(form): Form<Action>,
    ) -> Response {
        let Some(id) = state.auth.authorize(&headers, &form.csrf) else {
            return StatusCode::FORBIDDEN.into_response();
        };
        state.auth.logout(id);
        view.resolve(&headers);
        view.q.clear();
        view.page = 1;
        view.tab = "active".into();
        (
            [(SET_COOKIE, Auth::cookie("", client.secure))],
            view.redirect(),
        )
            .into_response()
    }

    pub(super) async fn block(
        State(state): State<Arc<Self>>,
        Query(view): Query<View>,
        headers: HeaderMap,
        Form(form): Form<Action>,
    ) -> Response {
        state.change_block(view, headers, form, true).await
    }

    pub(super) async fn unblock(
        State(state): State<Arc<Self>>,
        Query(view): Query<View>,
        headers: HeaderMap,
        Form(form): Form<Action>,
    ) -> Response {
        state.change_block(view, headers, form, false).await
    }

    async fn change_block(
        self: &Arc<Self>,
        mut view: View,
        headers: HeaderMap,
        form: Action,
        block: bool,
    ) -> Response {
        let Some(id) = self.auth.authorize(&headers, &form.csrf) else {
            return StatusCode::FORBIDDEN.into_response();
        };
        view.resolve(&headers);
        let error = match (form.ip, form.agent) {
            (Some(value), None) => match value.trim().parse::<IpAddr>() {
                Ok(ip) => {
                    self.traffic.set_blocked(ip, block);
                    return view.redirect().into_response();
                }
                Err(_) => "mon_invalid_ip",
            },
            (None, Some(pattern)) => {
                let state = Arc::clone(self);
                let result =
                    spawn_blocking(move || state.traffic.agents.set(&pattern, block)).await;
                match result {
                    Ok(Ok(())) if block => {
                        return Redirect::to(&view.section("blocked")).into_response();
                    }
                    Ok(Ok(())) => return view.redirect().into_response(),
                    Ok(Err(RuleError::Invalid)) => "mon_agent_invalid",
                    Ok(Err(RuleError::Limit)) => "mon_agent_limit",
                    _ => return StatusCode::INTERNAL_SERVER_ERROR.into_response(),
                }
            }
            _ => return StatusCode::BAD_REQUEST.into_response(),
        };
        (
            StatusCode::BAD_REQUEST,
            self.dashboard(view, id, error).await,
        )
            .into_response()
    }
}
