use glam::Vec3;
use match_viewer::render::{Input, InputEvent, MatchAudio, Playback, Recording, Squad};
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
#[derive(Default)]
pub struct AudioReview(MatchAudio);

#[wasm_bindgen]
impl AudioReview {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn exercise(&mut self) {
        let mut replay = Recording::new(Playback::new(10000.));
        let mut input = Input::default();
        input.events.push(InputEvent::Button {
            button: 0,
            pressed: true,
        });
        let mut scene = Squad::default();
        let ball = &mut scene.ball;
        ball.on_pitch = true;
        ball.nearest = Some((7, 0.2));
        ball.position = Vec3::new(-34., 0.1, 0.);
        replay.playback.playing = true;
        replay.playback.seeked = true;
        self.0.frame(&mut replay, ball, &input, false);
        input.events.clear();
        replay.playback.end_frame();
        ball.velocity = Vec3::X * 22.;
        self.0.frame(&mut replay, ball, &input, false);
        replay.playback.time_ms = 80.;
        ball.nearest = None;
        self.0.frame(&mut replay, ball, &input, false);
        ball.position.x = 53.;
        replay.playback.time_ms = 3700.;
        for _ in 0..5 {
            self.0.frame(&mut replay, ball, &input, false);
        }
        self.0.frame(&mut replay, ball, &input, true);
        ball.position.x = 0.;
        self.0.frame(&mut replay, ball, &input, true);
        replay.playback.seeked = true;
        ball.position.x = -53.;
        self.0.frame(&mut replay, ball, &input, false);
        replay.playback.end_frame();
        self.0.frame(&mut replay, ball, &input, false);
        replay.playback.playing = false;
        self.0.frame(&mut replay, ball, &input, false);
    }
}
