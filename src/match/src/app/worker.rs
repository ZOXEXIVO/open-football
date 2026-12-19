use crate::MatchViewer;
use crate::app::input::{InputEvent, InputQueue};
use crate::app::session::Session;
use crate::render::surface::Canvas;
use serde_json::from_str;
use wasm_bindgen::prelude::*;
use web_sys::OffscreenCanvas;

#[wasm_bindgen]
pub struct ReplayWorker {
    session: Session,
    queue: InputQueue,
}

#[wasm_bindgen]
impl ReplayWorker {
    #[wasm_bindgen(constructor)]
    pub fn new(
        canvas: OffscreenCanvas,
        config: String,
        scale: f32,
        handheld: bool,
    ) -> Result<ReplayWorker, JsValue> {
        MatchViewer::install_error_hook();
        let config = MatchViewer::read_config(&config)?;
        let queue = InputQueue::default();
        let session = Session::open(
            Canvas::Worker(canvas),
            config,
            scale,
            handheld,
            queue.clone(),
        )?;
        Ok(Self { session, queue })
    }
    pub fn frame(&mut self, frame_ms: f64) -> Result<bool, JsValue> {
        self.session.tick(frame_ms)
    }
    pub fn input(&mut self, messages: &str) -> Result<(), JsValue> {
        let messages: Vec<InputEvent> =
            from_str(messages).map_err(|error| JsValue::from_str(&error.to_string()))?;
        for event in messages {
            self.queue.push(event);
        }
        Ok(())
    }
}
