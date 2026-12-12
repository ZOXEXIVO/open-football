//! Serve the same profile artwork for the standalone viewer's invented squads.

use crate::HOMELANDS;
use crate::drawing::{FACE_VERSION, FaceFrame, FacePortrait};
use axum::extract::{Path, Query};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;

#[derive(Deserialize)]
pub(crate) struct Portrait {
    origin: usize,
    #[serde(default)]
    cutout: u8,
}

impl Portrait {
    pub(crate) fn url(id: u32, origin: usize) -> String {
        format!("/api/players/{id}/face.svg?origin={origin}&cutout=1&v={FACE_VERSION}")
    }

    pub(crate) async fn serve(Path(id): Path<u32>, Query(face): Query<Self>) -> Response {
        let Some(&country) = HOMELANDS.get(face.origin) else {
            return StatusCode::NOT_FOUND.into_response();
        };
        let frame = if face.cutout == 1 {
            FaceFrame::Cutout
        } else {
            FaceFrame::Portrait
        };
        // Demo squads are 25-28. Keep the same portrait when their randomly
        // generated attributes change on a new run of the harness.
        let svg = FacePortrait::svg(id, 26, country, 0., 0.5, None, frame);
        (
            [
                (header::CONTENT_TYPE, "image/svg+xml"),
                (header::CACHE_CONTROL, "public, max-age=86400, immutable"),
            ],
            svg,
        )
            .into_response()
    }
}
