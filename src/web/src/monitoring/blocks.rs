use super::Monitoring;
use super::agent::RuleError;
use axum::body::to_bytes;
use axum::extract::{Query, Request, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::{Deserialize, Serialize};
use serde_json::{from_slice, to_vec_pretty};
use std::net::IpAddr;
use std::sync::Arc;
use tokio::task::spawn_blocking;

pub(super) const MAX_BLOCK_FILE_BYTES: usize = 2 * 1024 * 1024;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct BlockConfig {
    pub version: u8,
    pub ips: Vec<IpAddr>,
    pub user_agents: Vec<String>,
}

impl BlockConfig {
    pub(super) const VERSION: u8 = 1;

    fn parse(bytes: &[u8]) -> Option<Self> {
        // Serde also accepts positional arrays for structs. Require named fields
        // before allowing a file to replace the current rules.
        if !bytes.trim_ascii_start().starts_with(b"{") {
            return None;
        }
        let config: Self = from_slice(bytes).ok()?;
        (config.version == Self::VERSION).then_some(config)
    }
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub(super) struct ImportOptions {
    lang: String,
    replace: bool,
}

impl Monitoring {
    pub(super) async fn blocks_script() -> impl IntoResponse {
        (
            [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
            include_str!("blocks.js"),
        )
    }

    pub(super) async fn export_blocks(
        State(state): State<Arc<Self>>,
        headers: HeaderMap,
    ) -> Response {
        if state.auth.session(&headers).is_none() {
            return StatusCode::UNAUTHORIZED.into_response();
        }
        let file = spawn_blocking(move || to_vec_pretty(&state.traffic.export_blocks())).await;
        let Ok(Ok(bytes)) = file else {
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        };
        (
            [
                (header::CONTENT_TYPE, "application/json"),
                (
                    header::CONTENT_DISPOSITION,
                    "attachment; filename=\"open-football-blocks.json\"",
                ),
            ],
            bytes,
        )
            .into_response()
    }

    pub(super) async fn import_blocks(
        State(state): State<Arc<Self>>,
        Query(options): Query<ImportOptions>,
        request: Request,
    ) -> Response {
        let headers = request.headers();
        let csrf = headers
            .get("x-csrf-token")
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default();
        if state.auth.authorize(headers, csrf).is_none() {
            return StatusCode::FORBIDDEN.into_response();
        }

        // Read the file only after authentication. Ordinary forms keep their 4 KiB cap.
        let Ok(bytes) = to_bytes(request.into_body(), MAX_BLOCK_FILE_BYTES).await else {
            return StatusCode::PAYLOAD_TOO_LARGE.into_response();
        };
        let monitor = Arc::clone(&state);
        let result = spawn_blocking(move || {
            let config = BlockConfig::parse(&bytes).ok_or("mon_import_invalid")?;
            monitor
                .traffic
                .import_blocks(config, options.replace)
                .map_err(|error| match error {
                    RuleError::Invalid => "mon_agent_invalid",
                    RuleError::Limit => "mon_agent_limit",
                    RuleError::Build => "mon_import_error",
                })
        })
        .await;
        match result {
            Ok(Ok(())) => StatusCode::NO_CONTENT.into_response(),
            Ok(Err(key)) => {
                let i18n = state.i18n.for_lang(&options.lang);
                (StatusCode::BAD_REQUEST, i18n.t(key).to_owned()).into_response()
            }
            Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
        }
    }
}
