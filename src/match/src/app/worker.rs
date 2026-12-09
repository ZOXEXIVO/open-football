mod input;

use crate::MatchViewer;
use crate::app::quality::{Footprint, Quality};
use bevy::app::PluginsState;
use bevy::platform::sync::Mutex;
use bevy::prelude::*;
use bevy::window::{
    PrimaryWindow, RawHandleWrapper, RawHandleWrapperHolder, WindowCreated, WindowResolution,
    WindowWrapper,
};
use input::WorkerInput;
use raw_window_handle::{
    DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, WebOffscreenCanvasWindowHandle,
    WindowHandle,
};
use std::ptr::NonNull;
use std::sync::Arc;
use wasm_bindgen::prelude::*;
use web_sys::OffscreenCanvas;

#[wasm_bindgen]
pub struct ReplayWorker {
    app: App,
    window: Entity,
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
        let footprint = Footprint::of(config.device.as_deref().or(handheld.then_some("handheld")));
        let size = UVec2::new(canvas.width(), canvas.height());
        let quality = Quality::for_canvas(footprint, size, None);
        let window = WorkerWindow::new(canvas, scale);
        let (app, window) = MatchViewer::build_worker(config, quality, window)?;
        Ok(Self { app, window })
    }

    pub fn frame(&mut self) {
        match self.app.plugins_state() {
            PluginsState::Adding => return,
            PluginsState::Ready => {
                self.app.finish();
                self.app.cleanup();
                self.app.world_mut().write_message(WindowCreated {
                    window: self.window,
                });
            }
            _ => {}
        }
        self.app.update();
    }

    pub fn input(&mut self, messages: &str) -> Result<(), JsValue> {
        let messages: Vec<WorkerInput> = serde_json::from_str(messages)
            .map_err(|error| JsValue::from_str(&error.to_string()))?;
        for event in messages {
            event.apply(self.app.world_mut(), self.window);
        }
        Ok(())
    }
}

pub(crate) struct WorkerWindow {
    canvas: OffscreenCanvas,
    resolution: WindowResolution,
}

impl WorkerWindow {
    fn new(canvas: OffscreenCanvas, scale: f32) -> Self {
        let mut resolution = WindowResolution::new(canvas.width(), canvas.height());
        resolution.set_scale_factor(scale);
        Self { canvas, resolution }
    }

    pub fn install(self, app: &mut App) -> Result<Entity, JsValue> {
        let window = Window {
            resolution: self.resolution.clone(),
            ..default()
        };
        let wrapper = WindowWrapper::new(self);
        let handle = RawHandleWrapper::new(&wrapper)
            .map_err(|error| JsValue::from_str(&error.to_string()))?;
        let holder = RawHandleWrapperHolder(Arc::new(Mutex::new(Some(handle.clone()))));
        Ok(app
            .world_mut()
            .spawn((window, PrimaryWindow, handle, holder))
            .id())
    }
}

impl HasWindowHandle for WorkerWindow {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        let canvas: &JsValue = self.canvas.as_ref();
        let handle = WebOffscreenCanvasWindowHandle::new(NonNull::from(canvas).cast());
        // RawHandleWrapper retains the WindowWrapper, keeping the canvas in place.
        Ok(unsafe { WindowHandle::borrow_raw(handle.into()) })
    }
}

impl HasDisplayHandle for WorkerWindow {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        Ok(DisplayHandle::web())
    }
}
