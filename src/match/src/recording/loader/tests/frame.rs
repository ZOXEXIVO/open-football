use super::{Delivery, Recording, metadata, pump, recording};
use crate::app::frame::{Elapsed, Frame};
use crate::app::perf::FrameCost;
use serde_json::from_str;
use wasm_bindgen::JsValue;
use web_time::Instant;

#[derive(Debug, PartialEq, Clone, Copy)]
struct Reading {
    at: f64,
    advanced: f64,
    motion: f32,
    seeked: bool,
    cut: bool,
}

struct Viewer {
    recording: Recording,
    lineup: bool,
    seek: Option<f32>,
    phases: Vec<&'static str>,
    observed: Vec<Reading>,
}

impl Viewer {
    fn new(segments: Option<Vec<[u64; 2]>>) -> Self {
        let mut recording = recording();
        pump(&mut recording, 0., [metadata(segments)]);
        let opening = from_str(r#"{"players":{"7":[[0,10,20],[20,610,20]]}}"#).unwrap();
        pump(&mut recording, 0., [Delivery::Chunk(0, opening)]);
        Self {
            recording,
            lineup: false,
            seek: None,
            phases: Vec::new(),
            observed: Vec::new(),
        }
    }

    fn observe(&mut self, phase: &'static str) {
        self.phases.push(phase);
        let playback = &self.recording.playback;
        self.observed.push(Reading {
            at: playback.time_ms,
            advanced: playback.advanced_ms,
            motion: playback.match_delta(),
            seeked: playback.seeked,
            cut: playback.cut,
        });
    }

    fn step(&mut self) -> Reading {
        self.observed.clear();
        self.phases.clear();
        self.update(Elapsed {
            real: 0.14,
            step: 0.020,
        })
        .unwrap();
        assert_eq!(
            self.phases,
            ["prepare", "commands", "motion", "view", "output"]
        );
        assert_eq!(self.observed, [self.observed[0]; 3]);
        assert!(!self.recording.playback.seeked && !self.recording.playback.cut);
        self.observed[0]
    }
}

impl Frame for Viewer {
    fn prepare(&mut self) {
        self.phases.push("prepare");
    }
    fn commands(&mut self) {
        self.phases.push("commands");
        if let Some(position) = self.seek.take() {
            self.recording.playback.seek_to(position);
        }
    }
    fn lineup(&self) -> bool {
        self.lineup
    }
    fn recording(&mut self) -> &mut Recording {
        &mut self.recording
    }
    fn motion(&mut self) -> Result<(), JsValue> {
        self.observe("motion");
        Ok(())
    }
    fn view(&mut self) {
        self.observe("view");
    }
    fn output(&mut self) {
        self.observe("output");
    }
}

#[test]
fn the_browser_clock_paces_both_the_recording_and_the_players() {
    for hz in [30, 60, 120] {
        for speed in [0.5, 1., 2.] {
            let mut viewer = Viewer::new(None);
            assert_eq!(viewer.recording.playback.speed, 1.);
            viewer.recording.playback.speed = speed;
            let mut cost = FrameCost::default();
            let now = Instant::now();
            let mut motion = 0.;
            for frame in 0..=hz / 2 {
                let stamp = 1000. * f64::from(frame) / f64::from(hz);
                let elapsed = Elapsed::from_seconds(cost.begin(now, stamp));
                viewer.update(elapsed).unwrap();
                motion += f64::from(viewer.observed.last().unwrap().motion);
            }
            let expected = 0.5 * f64::from(speed);
            assert!((viewer.recording.playback.time_ms - 1000. * expected).abs() < 1e-8);
            assert!((motion - expected).abs() < 1e-6);
        }
    }
    assert_eq!(Elapsed::from_seconds(4.).step, 0.25);
}

#[test]
fn lineup_hold_pause_and_full_time_do_not_integrate_match_motion() {
    let mut viewer = Viewer::new(None);
    viewer.lineup = true;
    viewer.recording.playback.speed = 4.;
    let held = viewer.step();
    assert_eq!((held.at, held.advanced, held.motion), (0., 0., 0.14));
    viewer.lineup = false;
    viewer.recording.playback.playing = false;
    assert_eq!(viewer.step().motion, 0.);
    viewer.recording.playback.playing = true;
    let played = viewer.step();
    assert_eq!(
        (played.at, played.advanced, played.motion),
        (80., 80., 0.08)
    );
    viewer.recording.playback.duration_ms = 87.;
    let finish = viewer.step();
    assert_eq!(
        (finish.at, finish.advanced, finish.motion),
        (87., 7., 0.007)
    );
    assert!(!viewer.recording.playback.playing);
    assert_eq!(viewer.step().advanced, 0.);
}

#[test]
fn a_placement_is_local_and_a_manual_seek_is_visible_for_exactly_one_frame() {
    let mut viewer = Viewer::new(None);
    let player = viewer.recording.tracks.players.get_mut(&7).unwrap();
    assert_eq!(player.position_at(19.), Some([10., 20., 0.]));
    let placement = viewer.step();
    assert!(!placement.seeked && !placement.cut);
    assert_eq!(placement.advanced, 20.);
    let player = viewer.recording.tracks.players.get_mut(&7).unwrap();
    assert_eq!(player.position_at(placement.at), Some([610., 20., 0.]));
    viewer.recording.playback.playing = false;
    viewer.seek = Some(0.5);
    let seek = viewer.step();
    assert_eq!(
        (seek.at, seek.motion, seek.seeked, seek.cut),
        (10_000., 0., true, false)
    );
    assert!(!viewer.step().seeked);
}

#[test]
fn a_clip_jump_is_once_even_if_its_destination_is_still_buffering() {
    let mut viewer = Viewer::new(Some(vec![[0, 10], [10_000, 10_500]]));
    let cut = viewer.step();
    assert_eq!(
        (cut.at, cut.advanced, cut.seeked, cut.cut),
        (10_000., 0., true, true)
    );
    let waiting = viewer.step();
    assert_eq!(
        (waiting.at, waiting.motion, waiting.seeked, waiting.cut),
        (10_000., 0., false, false)
    );
    pump(
        &mut viewer.recording,
        0.,
        [Delivery::Chunk(10, from_str("{}").unwrap())],
    );
    let resumed = viewer.step();
    assert_eq!(
        (resumed.at, resumed.motion, resumed.seeked, resumed.cut),
        (10_020., 0.02, false, false)
    );
}
