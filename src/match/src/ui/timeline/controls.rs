//! One set of logical bounds drives both hit testing and paint.
use super::{Press, Timeline};
use crate::app::config::ViewerConfig;
use crate::app::input::{FingerPhase, Input, InputEvent};
use crate::recording::loader::Recording;
use crate::render::overlay::{Bounds, Face, Overlay, Text};
use crate::render::{Squad, View};
use crate::ui::captions::Captions;
use crate::ui::touch::gesture::Gesture;
use glam::Vec2;

mod draw;
#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Play,
    Seek,
    Speed,
    Sound,
    Camera,
    States,
    Zoom,
    Cost,
    Clock,
}
impl Action {
    const ORDER: [Action; 9] = [
        Self::Play,
        Self::Seek,
        Self::Speed,
        Self::Sound,
        Self::Camera,
        Self::States,
        Self::Zoom,
        Self::Cost,
        Self::Clock,
    ];
    fn hint(self) -> Option<&'static str> {
        match self {
            Self::Play => Some("Space: play / pause   |   [ / ]: slower / faster"),
            Self::Speed => {
                Some("Click: faster   |   Shift + click: slower   |   [ / ]: slower / faster")
            }
            Self::Sound => Some("Toggle stadium sound"),
            Self::Camera => Some("Return to the broadcast camera and follow the ball"),
            _ => None,
        }
    }
}

#[derive(Default)]
struct Bar {
    size: Vec2,
    clock: String,
    boxes: [Bounds; 9],
    scale: f32,
}
impl Bar {
    fn fit(&mut self, canvas: &mut Overlay, config: &ViewerConfig, clock: &str) {
        let size = canvas.size;
        if size == self.size && self.clock == clock {
            return;
        }
        self.size = size;
        clock.clone_into(&mut self.clock);
        let clock = canvas.width(clock, Self::clock(config)).ceil().max(1.);
        let mut widths = [Timeline::PLAY_WIDTH, 0., 52., 60., 60., 0., 0., 0., clock];
        if config.debug {
            widths[Action::States as usize] = 62.;
        }
        if config.instrumented() {
            widths[Action::Zoom as usize] = 52.;
            widths[Action::Cost as usize] = 216.;
        }
        let fixed = widths.iter().sum::<f32>()
            + 32.
            + 12. * widths.iter().filter(|w| **w > 0.).count() as f32;
        // Reserve a working rail even on a narrow portrait canvas.
        let k = ((size.x - (size.x * 0.25).min(100.)) / fixed).clamp(0., 1.);
        self.scale = k;
        widths[Action::Seek as usize] = (size.x - fixed * k) / k.max(0.001);
        let mut x = 16. * k;
        let center = size.y - Timeline::BAR_HEIGHT * 0.5 + 0.5;
        for (i, width) in widths.into_iter().enumerate() {
            let w = width * k;
            let h = if i == Action::Seek as usize {
                Timeline::TRACK_BAND
            } else {
                Timeline::CHIP_HEIGHT
            };
            self.boxes[i] = Bounds::new(x, center - h * 0.5, w, h);
            if w > 0. {
                x += w + 12. * k;
            }
        }
    }
    fn clock(config: &ViewerConfig) -> Text {
        let face = Face::all([
            config.labels.first_half.as_str(),
            config.labels.second_half.as_str(),
        ]);
        Text::new(13., Captions::ink(Timeline::INK)).face(face)
    }
    fn get(&self, action: Action) -> Bounds {
        self.boxes[action as usize]
    }
    fn hit(&self, at: Vec2) -> Option<Action> {
        Action::ORDER
            .into_iter()
            .find(|action| self.get(*action).contains(at))
    }
}

struct RightPress {
    start: Vec2,
    player: Option<u32>,
}

pub struct Controls {
    bar: Bar,
    idle: f32,
    cursor: Option<Vec2>,
    captured: Option<(Action, Option<u64>)>,
    clicked: Option<Action>,
    right: Option<RightPress>,
    drag: u8,
    shifts: u8,
    pub states: bool,
    pub muted: bool,
    pub cost: String,
    pub fps: String,
    gesture: Gesture,
}
impl Default for Controls {
    fn default() -> Self {
        Self {
            bar: Bar::default(),
            idle: 0.,
            cursor: None,
            captured: None,
            clicked: None,
            right: None,
            drag: 0,
            shifts: 0,
            states: true,
            muted: false,
            cost: String::new(),
            fps: String::new(),
            gesture: Gesture::default(),
        }
    }
}

impl Controls {
    const CLICK_SLOP: f32 = 5.;
    const HIDE_AFTER: f32 = 3.;
    const FADE: f32 = 0.3;

    /// Leave the picture clear during uninterrupted, real-time desktop play.
    /// Keep the controls discoverable on devices without hover.
    pub fn opacity(&self, config: &ViewerConfig, recording: &Recording) -> f32 {
        if config.instrumented() || !recording.playback.playing || self.gesture.seen() {
            return 1.;
        }
        (1. - (self.idle - Self::HIDE_AFTER) / Self::FADE).clamp(0., 1.)
    }

    pub fn layout(&mut self, canvas: &mut Overlay, config: &ViewerConfig, captions: &Captions) {
        self.bar.fit(canvas, config, &captions.clock);
    }
    fn press(&self, action: Action) -> Press {
        let bounds = self.bar.get(action);
        if bounds.w <= 0. {
            return Press::None;
        }
        if self.clicked == Some(action) || self.captured.is_some_and(|(key, _)| key == action) {
            Press::Pressed
        } else if self.cursor.is_some_and(|at| bounds.contains(at)) {
            Press::Hovered
        } else {
            Press::None
        }
    }

    pub fn commands(
        &mut self,
        input: &Input,
        view: &mut View,
        squad: &Squad,
        recording: &mut Recording,
        delta: f32,
    ) {
        self.clicked = None;
        for event in &input.events {
            match *event {
                InputEvent::Focus { focused: false } => {
                    self.cursor = None;
                    self.right = None;
                    self.captured = None;
                    self.drag = 0;
                    self.shifts = 0;
                    self.gesture.cancel();
                }
                InputEvent::Cursor { x, y } => {
                    let at = Vec2::new(x, y);
                    self.motion(at, view);
                    self.scrub(None, at, recording);
                }
                InputEvent::Leave => {
                    self.cursor = None;
                    self.right = None;
                }
                InputEvent::Button { button: 0, pressed } => {
                    if pressed {
                        if let Some(at) = self.cursor {
                            self.down(None, at, view, squad, recording);
                        }
                    } else {
                        self.release(None);
                    }
                }
                InputEvent::Button {
                    button: button @ (1 | 2),
                    pressed,
                } => self.camera_button(button, pressed, view, squad),
                InputEvent::Wheel { y, pixels, .. } => view.wheel(y, pixels),
                InputEvent::Key {
                    ref code, pressed, ..
                } => self.key(code, pressed, view, recording),
                InputEvent::Touch { id, x, y, phase } => {
                    let at = Vec2::new(x, y);
                    if phase == FingerPhase::Started {
                        self.cursor = None;
                        self.down(Some(id), at, view, squad, recording);
                    } else if phase != FingerPhase::Canceled {
                        self.scrub(Some(id), at, recording);
                    }
                    if matches!(phase, FingerPhase::Ended | FingerPhase::Canceled) {
                        self.release(Some(id));
                    }
                    self.gesture.touch(id, at, phase, view, squad);
                }
                _ => {}
            }
        }
        let drive = self.gesture.drive(view.logical);
        view.steer(&input.keys, drive.push, drive.boost, delta);

        let watching = input.events.is_empty()
            && recording.playback.playing
            && recording.playback.speed == 1.
            && !view.lineup.on()
            && !view.moved()
            && self.captured.is_none()
            && self.right.is_none()
            && self.drag == 0
            && self
                .cursor
                .is_none_or(|p| p.y < view.logical.y - Timeline::BAR_HEIGHT);
        self.idle = if watching { self.idle + delta } else { 0. };
    }

    fn motion(&mut self, at: Vec2, view: &mut View) {
        let last = self.cursor.replace(at);
        if let Some(press) = &self.right {
            let delta = at - press.start;
            if delta.length() <= Self::CLICK_SLOP {
                if !Self::inside(at, view.logical) {
                    self.right = None;
                }
                return;
            }
            // Commit the whole drag once, including movement within the tolerance.
            self.right = None;
            self.drag |= 1 << 2;
            view.drag(delta);
        } else if let Some(last) = last
            && self.drag != 0
        {
            view.drag(at - last);
        }
    }

    fn inside(at: Vec2, size: Vec2) -> bool {
        at.cmpge(Vec2::ZERO).all() && at.cmplt(size).all()
    }

    fn camera_button(&mut self, button: u16, pressed: bool, view: &mut View, squad: &Squad) {
        if pressed {
            if button == 2 && self.drag == 0 {
                if let Some(at) = self.cursor
                    && Self::inside(at, view.logical)
                    && self.captured.is_none()
                    && self.bar.hit(at).is_none()
                    && !self.gesture.furniture(view.logical, at)
                {
                    self.right = Some(RightPress {
                        start: at,
                        player: view.player_at(at, squad),
                    });
                }
            } else {
                self.right = None;
                self.drag |= 1 << button;
            }
        } else if button == 2 && self.right.is_some() {
            if let Some(id) = self.right.take().and_then(|press| press.player) {
                view.first_person(id, squad);
            }
        } else if self.drag & (1 << button) != 0 {
            self.drag &= !(1 << button);
            view.orbit.settle(&view.flight);
        }
    }

    fn key(&mut self, code: &str, pressed: bool, view: &mut View, recording: &mut Recording) {
        if pressed {
            self.right = None;
        }
        match code {
            "ShiftLeft" | "ShiftRight" => {
                let key = if code == "ShiftLeft" { 1 } else { 2 };
                if pressed {
                    self.shifts |= key;
                } else {
                    self.shifts &= !key;
                }
            }
            "Space" if pressed => recording.playback.toggle(),
            "BracketLeft" if pressed => recording.playback.adjust_speed(false),
            "BracketRight" if pressed => recording.playback.adjust_speed(true),
            "Escape" if pressed => view.subject.release(),
            _ => {}
        }
    }
    fn down(
        &mut self,
        id: Option<u64>,
        at: Vec2,
        view: &mut View,
        squad: &Squad,
        recording: &mut Recording,
    ) {
        self.right = None;
        let Some(action) = self.bar.hit(at) else {
            if id.is_none() && !self.gesture.furniture(view.logical, at) {
                view.pick(at, squad);
            }
            return;
        };
        if self.captured.is_some() {
            return;
        }
        self.captured = Some((action, id));
        self.clicked = Some(action);
        match action {
            Action::Play => recording.playback.toggle(),
            Action::Seek => self.scrub(id, at, recording),
            Action::Speed if self.shifts != 0 => recording.playback.adjust_speed(false),
            Action::Speed => recording.playback.cycle_speed(),
            Action::Camera => view.reset(),
            Action::Sound => self.muted = !self.muted,
            Action::States => self.states = !self.states,
            _ => {}
        }
    }
    fn scrub(&self, id: Option<u64>, at: Vec2, recording: &mut Recording) {
        if self.captured != Some((Action::Seek, id)) {
            return;
        }
        let rail = self.bar.get(Action::Seek);
        recording.playback.seek_to((at.x - rail.x) / rail.w.max(1.));
        recording.playback.time_ms = recording.spans.snap(recording.playback.time_ms);
    }
    fn release(&mut self, id: Option<u64>) {
        if self.captured.is_some_and(|(_, key)| key == id) {
            self.captured = None;
        }
    }
}
