//! Ordered logical-pixel input shared by the page and the transferred canvas.

use glam::Vec2;
use serde::Deserialize;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum InputEvent {
    Resize {
        width: u32,
        height: u32,
        scale: f32,
    },
    Focus {
        focused: bool,
    },
    Cursor {
        x: f32,
        y: f32,
    },
    Leave,
    Button {
        button: u16,
        pressed: bool,
    },
    Wheel {
        x: f32,
        y: f32,
        pixels: bool,
    },
    Key {
        code: String,
        pressed: bool,
        repeat: bool,
    },
    Touch {
        id: u64,
        x: f32,
        y: f32,
        phase: FingerPhase,
    },
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum FingerPhase {
    Started,
    Moved,
    Ended,
    Canceled,
}

#[derive(Clone, Default)]
pub struct InputQueue(Rc<RefCell<Vec<InputEvent>>>);

impl InputQueue {
    pub fn push(&self, event: InputEvent) {
        self.0.borrow_mut().push(event);
    }
}

/// Held state survives the end of the frame. Edges remain in arrival order
/// even if both ends of a click or key press arrived between two frames.
#[derive(Default)]
pub struct Input {
    pub size: Option<(u32, u32, f32)>,
    pub cursor: Option<Vec2>,
    pub fingers: BTreeMap<u64, Vec2>,
    pub buttons: BTreeSet<u16>,
    pub keys: BTreeSet<String>,
    pub events: Vec<InputEvent>,
    pub focused: bool,
}

impl Input {
    pub fn drain(&mut self, queue: &InputQueue) {
        self.events.clear();
        for event in queue.0.borrow_mut().drain(..) {
            if self.apply(&event) {
                self.events.push(event);
            }
        }
    }

    fn apply(&mut self, event: &InputEvent) -> bool {
        match *event {
            InputEvent::Resize {
                width,
                height,
                scale,
            } => {
                if scale <= 0. || !scale.is_finite() {
                    return false;
                }
                self.size = Some((width.max(1), height.max(1), scale));
            }
            InputEvent::Focus { focused } => {
                self.focused = focused;
                if !focused {
                    self.keys.clear();
                    self.buttons.clear();
                    self.fingers.clear();
                    self.cursor = None;
                }
            }
            InputEvent::Cursor { x, y } => self.cursor = Some(Vec2::new(x, y)),
            InputEvent::Leave => self.cursor = None,
            InputEvent::Button { button, pressed } => {
                return if pressed {
                    self.buttons.insert(button)
                } else {
                    self.buttons.remove(&button)
                };
            }
            InputEvent::Wheel { .. } => {}
            InputEvent::Key {
                ref code,
                pressed,
                repeat,
            } => {
                return if pressed {
                    !repeat && self.keys.insert(code.clone())
                } else {
                    self.keys.remove(code)
                };
            }
            InputEvent::Touch { id, x, y, phase } => match phase {
                FingerPhase::Started => {
                    self.fingers.insert(id, Vec2::new(x, y));
                }
                FingerPhase::Moved => {
                    let Some(current) = self.fingers.get_mut(&id) else {
                        return false;
                    };
                    *current = Vec2::new(x, y);
                }
                FingerPhase::Ended | FingerPhase::Canceled => {
                    return self.fingers.remove(&id).is_some();
                }
            },
        }
        true
    }
}

#[cfg(test)]
mod tests;
