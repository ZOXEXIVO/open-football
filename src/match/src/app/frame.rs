//! One frame for either canvas. The host supplies the elapsed real time and
//! the simulation step separately so a hold never freezes input or loading.

use crate::recording::loader::Recording;
use wasm_bindgen::JsValue;

#[derive(Clone, Copy)]
pub struct Elapsed {
    pub real: f32,
    pub step: f64,
}

pub trait Frame {
    fn prepare(&mut self);
    fn commands(&mut self);
    fn lineup(&self) -> bool;
    fn recording(&mut self) -> &mut Recording;
    fn motion(&mut self) -> Result<(), JsValue>;
    fn view(&mut self);
    fn output(&mut self);

    fn update(&mut self, elapsed: Elapsed) -> Result<(), JsValue> {
        self.prepare();
        self.commands();
        let lineup = self.lineup();
        let Recording {
            playback,
            loader,
            spans,
            ..
        } = self.recording();
        playback.begin_frame(lineup, elapsed.real);
        if !lineup {
            playback.advance(loader, spans, elapsed.step);
        }
        self.motion()?;
        self.view();
        self.output();
        self.recording().playback.end_frame();
        Ok(())
    }
}
