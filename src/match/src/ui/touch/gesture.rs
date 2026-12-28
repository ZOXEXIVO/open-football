use super::{FlightPad, Layout, TouchControls, TouchDrive};
use crate::app::input::FingerPhase;
use crate::broadcast::focus::CameraSubject;
use crate::render::overlay::{Bounds, Icon, Overlay};
use crate::render::{Squad, View};
use crate::ui::captions::Captions;
use glam::{Vec2, Vec3};

struct Finger {
    id: u64,
    start: Vec2,
    at: Vec2,
    tap: bool,
}
#[derive(Default)]
pub(crate) struct Gesture {
    seen: bool,
    fingers: Vec<Finger>,
    pad: FlightPad,
}

impl Gesture {
    pub fn seen(&self) -> bool {
        self.seen
    }
    pub fn furniture(&self, size: Vec2, at: Vec2) -> bool {
        Layout { size }.furniture(at, self.seen)
    }
    pub fn cancel(&mut self) {
        self.fingers.clear();
        self.pad = FlightPad::default();
    }
    pub fn touch(&mut self, id: u64, at: Vec2, phase: FingerPhase, view: &mut View, squad: &Squad) {
        self.seen = true;
        let layout = Layout { size: view.logical };
        let ended = matches!(phase, FingerPhase::Ended | FingerPhase::Canceled);
        if phase == FingerPhase::Started {
            self.start(id, at, &layout);
            return;
        }
        if self.pad.stick.is_some_and(|(key, _)| id == key) {
            self.pad.stick = (!ended).then_some((id, at));
        } else if self.pad.lift.is_some_and(|(key, _)| id == key) {
            if ended {
                self.pad.lift = None;
            }
        } else if let Some(index) = self.fingers.iter().position(|f| f.id == id) {
            if ended {
                let finger = self.fingers.remove(index);
                if self.fingers.is_empty() {
                    view.orbit.settle(&view.flight);
                }
                if phase == FingerPhase::Ended
                    && finger.tap
                    && finger.start.distance(at) <= CameraSubject::TAP_SLOP
                    && !layout.furniture(at, true)
                {
                    view.pick(at, squad);
                }
            } else {
                self.drag(index, at, view);
            }
        }
    }
    fn start(&mut self, id: u64, at: Vec2, layout: &Layout) {
        if layout.furniture(at, true) {
            if self.pad.stick.is_none() && at.distance(layout.stick()) <= Layout::RADIUS {
                self.pad.stick = Some((id, at));
            } else if self.pad.lift.is_none() {
                for up in [true, false] {
                    if layout.lift(up).contains(at) {
                        self.pad.lift = Some((id, up));
                    }
                }
            }
            return;
        }
        for f in &mut self.fingers {
            f.tap = false;
        }
        self.fingers.push(Finger {
            id,
            start: at,
            at,
            tap: self.fingers.is_empty(),
        });
    }
    fn drag(&mut self, index: usize, at: Vec2, view: &mut View) {
        let single = self.fingers.len() == 1;
        let finger = &mut self.fingers[index];
        let last = finger.at;
        let pending = finger.tap && view.subject.locked();
        finger.at = at;
        finger.tap &= finger.start.distance(at) <= CameraSubject::TAP_SLOP;
        if single {
            if !pending || !finger.tap {
                view.drag(at - if pending { finger.start } else { last });
            }
        } else if index < 2 {
            let other = self.fingers[1 - index].at;
            let (now, before) = (at.distance(other), last.distance(other));
            if now > TouchControls::PINCH_FLOOR && before > TouchControls::PINCH_FLOOR {
                view.zoom.scale(now / before);
            }
        }
    }

    fn offset(&self, size: Vec2) -> Vec2 {
        self.pad.stick.map_or(Vec2::ZERO, |(_, at)| {
            (at - Layout { size }.stick()) / Layout::RADIUS
        })
    }
    pub fn drive(&self, size: Vec2) -> TouchDrive {
        let offset = self.offset(size);
        let reach = offset.length();
        let throttle = ((reach - FlightPad::DEAD) / (1. - FlightPad::DEAD)).clamp(0., 1.);
        let heading = offset.normalize_or_zero() * throttle;
        let lift = self
            .pad
            .lift
            .map_or(0., |(_, up)| if up { 1. } else { -1. });
        TouchDrive {
            push: Vec3::new(heading.x, lift, -heading.y),
            boost: reach >= FlightPad::RIM,
        }
    }
    pub fn draw(&self, canvas: &mut Overlay) {
        if !self.seen {
            return;
        }
        let layout = Layout { size: canvas.size };
        let radius = Layout::RADIUS;
        let stick = Bounds::centered(layout.stick(), 2. * radius, 2. * radius);
        let edge = if self.pad.stick.is_some() {
            FlightPad::EDGE_LIVE
        } else {
            FlightPad::EDGE
        };
        canvas.rect(stick, Captions::ink(FlightPad::SLAB), radius);
        canvas.stroke(stick, Captions::ink(edge), radius, 1.);
        let offset = self.offset(canvas.size).clamp_length_max(1.);
        let fill = match offset.length() {
            n if n >= FlightPad::RIM => FlightPad::FAST,
            n if n >= FlightPad::DEAD => FlightPad::LIVE,
            _ => FlightPad::KNOB,
        };
        let knob = Layout::KNOB;
        let center = layout.stick() + offset * (radius - knob);
        canvas.rect(
            Bounds::centered(center, 2. * knob, 2. * knob),
            Captions::ink(fill),
            knob,
        );
        for up in [true, false] {
            let rect = layout.lift(up);
            let area = Bounds::centered(rect.center(), Layout::LIFT, Layout::LIFT);
            let held = self.pad.lift.is_some_and(|(_, lift)| lift == up);
            let fill = if held {
                FlightPad::LIVE
            } else {
                FlightPad::SLAB
            };
            canvas.rect(area, Captions::ink(fill), 8.);
            canvas.stroke(area, Captions::ink(FlightPad::EDGE), 8., 1.);
            canvas.icon(
                Bounds::centered(rect.center(), 13., 13.),
                if up { Icon::Up } else { Icon::Down },
                [1.; 4],
            );
        }
    }
}
