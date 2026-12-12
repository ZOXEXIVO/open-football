//! Headshots read as pixels by the match renderer must be same-origin.
//! A profile <img> can display a CDN image that a canvas cannot read.

use super::{FacePathParams, PHOTO_LIBRARY};
use crate::GameAppData;
use axum::extract::{Path, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use reqwest::{Client, redirect::Policy};
use std::env;
use std::path::PathBuf;
use std::sync::LazyLock;
use std::time::Duration;
use tokio::fs::File;
use tokio::io::AsyncReadExt;
use tokio::sync::Semaphore;

static CLIENT: LazyLock<Option<Client>> = LazyLock::new(|| {
    Client::builder()
        .redirect(Policy::none())
        .timeout(Duration::from_secs(5))
        .build()
        .ok()
});
static DOWNLOADS: Semaphore = Semaphore::const_new(6);

pub(super) struct Photo;

impl Photo {
    const LIMIT: usize = 2 * 1024 * 1024;

    pub(super) async fn serve(
        State(state): State<GameAppData>,
        Path(FacePathParams { player_id }): Path<FacePathParams>,
    ) -> Response {
        let eligible = state
            .world
            .snapshot()
            .as_ref()
            .is_some_and(|world| world.player(player_id).is_some_and(|p| !p.is_generated()));
        if !eligible {
            return StatusCode::NOT_FOUND.into_response();
        }
        Self::respond(player_id).await
    }

    async fn respond(player_id: u32) -> Response {
        let bytes = match Self::local(player_id).await {
            Some(data) => Some(data),
            None => Self::download(player_id).await,
        };
        let Some(data) = bytes else {
            return (StatusCode::NOT_FOUND, [(header::CACHE_CONTROL, "no-store")]).into_response();
        };
        (
            [
                (header::CONTENT_TYPE, "image/png"),
                (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
                (header::CACHE_CONTROL, "private, max-age=86400"),
            ],
            data,
        )
            .into_response()
    }

    async fn local(id: u32) -> Option<Vec<u8>> {
        let directory = PathBuf::from(env::var_os("OPEN_FOOTBALL_PLAYER_PHOTOS")?);
        let file = File::open(directory.join(format!("{id}.png"))).await.ok()?;
        let mut bytes = Vec::new();
        file.take(Self::LIMIT as u64 + 1)
            .read_to_end(&mut bytes)
            .await
            .ok()?;
        Self::valid(&bytes).then_some(bytes)
    }

    async fn download(id: u32) -> Option<Vec<u8>> {
        let _slot = DOWNLOADS.try_acquire().ok()?;
        let mut response = CLIENT
            .as_ref()?
            .get(format!("{PHOTO_LIBRARY}/{id}.png"))
            .send()
            .await
            .ok()?
            .error_for_status()
            .ok()?;
        if response
            .content_length()
            .is_some_and(|n| n > Self::LIMIT as u64)
        {
            return None;
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await.ok()? {
            if bytes.len() + chunk.len() > Self::LIMIT {
                return None;
            }
            bytes.extend_from_slice(&chunk);
        }
        Self::valid(&bytes).then_some(bytes)
    }

    fn valid(data: &[u8]) -> bool {
        if data.len() > Self::LIMIT || !data.starts_with(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR") {
            return false;
        }
        data.get(16..24).is_some_and(|size| {
            size.as_chunks::<4>()
                .0
                .iter()
                .all(|n| (1..=2048).contains(&u32::from_be_bytes(*n)))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::to_bytes;
    use tokio::runtime::Builder;

    #[test]
    #[ignore = "reads a saved headshot from OPEN_FOOTBALL_PLAYER_PHOTOS"]
    fn saved_match_photo_is_returned_unchanged() {
        Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(async {
                let id = env::var("MATCH_PHOTO_TEST_ID").unwrap().parse().unwrap();
                let saved = Photo::local(id).await.expect("saved PNG");
                let response = Photo::respond(id).await;
                assert_eq!(response.status(), StatusCode::OK);
                assert_eq!(response.headers()[header::CONTENT_TYPE], "image/png");
                assert_eq!(
                    response.headers()[header::X_CONTENT_TYPE_OPTIONS],
                    "nosniff"
                );
                assert_eq!(
                    to_bytes(response.into_body(), Photo::LIMIT).await.unwrap(),
                    saved
                );
            });
    }

    #[test]
    fn only_bounded_pngs_are_forwarded_to_the_canvas() {
        let header = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\xc2\0\0\0\xf0";
        assert!(Photo::valid(header));
        assert!(!Photo::valid(b"<html>not an image</html>"));
        assert!(!Photo::valid(&header[..20]));
        let mut large = *header;
        large[17] = 1;
        assert!(!Photo::valid(&large));
    }
}
