use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardFocusLost, KeyboardInput, NativeKey};
use bevy::input::mouse::{MouseButtonInput, MouseScrollUnit, MouseWheel};
use bevy::input::touch::{TouchInput, TouchPhase};
use bevy::prelude::*;
use bevy::window::{CursorLeft, CursorMoved, WindowFocused, WindowResized};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub(super) enum WorkerInput {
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

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum FingerPhase {
    Started,
    Moved,
    Ended,
    Canceled,
}

impl WorkerInput {
    pub fn apply(self, world: &mut World, window: Entity) {
        match self {
            Self::Resize {
                width,
                height,
                scale,
            } => Self::resize(world, window, width, height, scale),
            Self::Focus { focused } => Self::focus(world, window, focused),
            Self::Cursor { x, y } => Self::cursor(world, window, Vec2::new(x, y)),
            Self::Leave => {
                world
                    .get_mut::<Window>(window)
                    .unwrap()
                    .set_cursor_position(None);
                world.write_message(CursorLeft { window });
            }
            Self::Button { button, pressed } => {
                world.write_message(MouseButtonInput {
                    button: Self::button(button),
                    window,
                    state: Self::state(pressed),
                });
            }
            Self::Wheel { x, y, pixels } => {
                world.write_message(MouseWheel {
                    x,
                    y,
                    window,
                    phase: TouchPhase::Moved,
                    unit: if pixels {
                        MouseScrollUnit::Pixel
                    } else {
                        MouseScrollUnit::Line
                    },
                });
            }
            Self::Key {
                code,
                pressed,
                repeat,
            } => {
                if let Some(key_code) = Self::key(&code) {
                    world.write_message(KeyboardInput {
                        key_code,
                        state: Self::state(pressed),
                        repeat,
                        window,
                        logical_key: Key::Unidentified(NativeKey::Unidentified),
                        text: None,
                    });
                }
            }
            Self::Touch { id, x, y, phase } => {
                world.write_message(TouchInput {
                    id,
                    window,
                    phase: phase.into(),
                    force: None,
                    position: Vec2::new(x, y),
                });
            }
        }
    }

    fn resize(world: &mut World, window: Entity, width: u32, height: u32, scale: f32) {
        let mut current = world.get_mut::<Window>(window).unwrap();
        current.resolution.set_scale_factor(scale);
        current.resolution.set_physical_resolution(width, height);
        let resized = WindowResized {
            window,
            width: current.width(),
            height: current.height(),
        };
        world.write_message(resized);
    }

    fn focus(world: &mut World, window: Entity, focused: bool) {
        world.get_mut::<Window>(window).unwrap().focused = focused;
        world.write_message(WindowFocused { window, focused });
        if !focused {
            world.write_message(KeyboardFocusLost);
            world
                .resource_mut::<ButtonInput<MouseButton>>()
                .release_all();
        }
    }

    fn cursor(world: &mut World, window: Entity, position: Vec2) {
        let mut current = world.get_mut::<Window>(window).unwrap();
        let delta = current
            .cursor_position()
            .map(|previous| position - previous);
        current.set_cursor_position(Some(position));
        world.write_message(CursorMoved {
            window,
            position,
            delta,
        });
    }

    fn state(pressed: bool) -> ButtonState {
        if pressed {
            ButtonState::Pressed
        } else {
            ButtonState::Released
        }
    }

    fn button(button: u16) -> MouseButton {
        match button {
            0 => MouseButton::Left,
            1 => MouseButton::Middle,
            2 => MouseButton::Right,
            3 => MouseButton::Back,
            4 => MouseButton::Forward,
            other => MouseButton::Other(other),
        }
    }

    fn key(code: &str) -> Option<KeyCode> {
        Some(match code {
            "ArrowDown" => KeyCode::ArrowDown,
            "ArrowLeft" => KeyCode::ArrowLeft,
            "ArrowRight" => KeyCode::ArrowRight,
            "ArrowUp" => KeyCode::ArrowUp,
            "BracketLeft" => KeyCode::BracketLeft,
            "BracketRight" => KeyCode::BracketRight,
            "Escape" => KeyCode::Escape,
            "KeyA" => KeyCode::KeyA,
            "KeyD" => KeyCode::KeyD,
            "KeyE" => KeyCode::KeyE,
            "KeyQ" => KeyCode::KeyQ,
            "KeyS" => KeyCode::KeyS,
            "KeyW" => KeyCode::KeyW,
            "ShiftLeft" => KeyCode::ShiftLeft,
            "ShiftRight" => KeyCode::ShiftRight,
            "Space" => KeyCode::Space,
            _ => return None,
        })
    }
}

impl From<FingerPhase> for TouchPhase {
    fn from(phase: FingerPhase) -> Self {
        match phase {
            FingerPhase::Started => Self::Started,
            FingerPhase::Moved => Self::Moved,
            FingerPhase::Ended => Self::Ended,
            FingerPhase::Canceled => Self::Canceled,
        }
    }
}
