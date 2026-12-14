//! WebGL2 replay for recorded matches. Both browser entry points own the
//! same session and follow the frame order in app/frame.rs. The page uses
//! a cancellable animation callback and the worker is driven by its host.

#![cfg_attr(not(test), forbid(clippy::too_many_lines))]
#![cfg_attr(test, allow(clippy::too_many_lines))]

mod app;
mod art;
mod broadcast;
mod players;
mod recording;
pub mod render;
mod scene;
mod sound;
mod ui;

use crate::app::bill::MemoryBill;
use crate::app::browser::Browser;
use crate::app::config::ViewerConfig;
use crate::app::visit::Visit;
use std::panic::set_hook;
use std::sync::Once;
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub struct MatchViewer;

#[wasm_bindgen]
impl MatchViewer {
    /// Live bytes by category in the order listed by the replay memory bill.
    #[wasm_bindgen(js_name = assetBytes)]
    pub fn asset_bytes(category: usize) -> usize {
        MemoryBill::category(category)
    }

    /// Includes temporary storage that could come and go between frames.
    #[wasm_bindgen(js_name = assetPeak)]
    pub fn asset_peak() -> usize {
        MemoryBill::asset_peak()
    }

    /// Entry point for the match page. `config` is the JSON form of
    /// [`ViewerConfig`]; the app takes over the canvas it names and runs until
    /// the page goes away.
    #[wasm_bindgen(js_name = start)]
    pub fn start(config: String) -> Result<(), JsValue> {
        Self::install_error_hook();
        let config = Self::read_config(&config)?;
        Visit::start(config)
    }

    pub fn stop() {
        Visit::stop();
    }
}

impl MatchViewer {
    fn read_config(config: &str) -> Result<ViewerConfig, JsValue> {
        serde_json::from_str(config)
            .map_err(|error| JsValue::from_str(&format!("match viewer: unusable config: {error}")))
    }

    fn install_error_hook() {
        static INSTALL: Once = Once::new();
        INSTALL.call_once(|| {
            set_hook(Box::new(|panic| {
                console_error_panic_hook::hook(panic);
                Browser::dispatch("match-viewer-error", &JsValue::from_str(&panic.to_string()));
            }));
        });
    }
}
