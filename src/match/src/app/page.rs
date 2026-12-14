//! The in-page canvas sends the same logical coordinates and key codes as
//! the worker host. Listeners are owned by this visit to the match page.

use super::input::{FingerPhase, InputEvent, InputQueue};
use std::cell::Cell;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{
    AddEventListenerOptions, Event, EventTarget, FocusOptions, HtmlCanvasElement, KeyboardEvent,
    PointerEvent, WheelEvent, Window, window,
};

pub struct PageInput {
    window: Window,
    canvas: HtmlCanvasElement,
    size: Cell<(u32, u32, f32)>,
    callback: Closure<dyn Fn(Event)>,
    targets: Vec<(EventTarget, &'static str)>,
}

impl PageInput {
    pub fn listen(selector: &str, queue: InputQueue) -> Result<Self, JsValue> {
        let window = window().ok_or("missing replay window")?;
        let document = window.document().ok_or("missing replay document")?;
        let canvas = document
            .query_selector(selector)?
            .ok_or("missing replay canvas")?
            .dyn_into::<HtmlCanvasElement>()?;
        canvas.set_tab_index(0);
        let source = canvas.clone();
        let callback = Closure::<dyn Fn(Event)>::new(move |event: Event| {
            Self::send(&queue, &source, event);
        });
        let mut page = Self {
            window,
            canvas,
            callback,
            size: Cell::default(),
            targets: Vec::new(),
        };
        for name in [
            "pointerdown",
            "pointermove",
            "pointerup",
            "pointercancel",
            "pointerleave",
            "contextmenu",
            "wheel",
            "keydown",
            "keyup",
            "focus",
            "blur",
        ] {
            page.attach(page.canvas.clone().into(), name)?;
        }
        page.attach(page.window.clone().into(), "blur")?;
        Ok(page)
    }

    fn attach(&mut self, target: EventTarget, name: &'static str) -> Result<(), JsValue> {
        let options = AddEventListenerOptions::new();
        options.set_passive(false);
        target.add_event_listener_with_callback_and_add_event_listener_options(
            name,
            self.callback.as_ref().unchecked_ref(),
            &options,
        )?;
        self.targets.push((target, name));
        Ok(())
    }

    pub fn surface(&self) -> (HtmlCanvasElement, f32) {
        let scale = self.window.device_pixel_ratio() as f32;
        let size = |n: i32| (n as f32 * scale).round().max(1.) as u32;
        self.canvas.set_width(size(self.canvas.client_width()));
        self.canvas.set_height(size(self.canvas.client_height()));
        (self.canvas.clone(), scale)
    }
    pub fn resize(&self, queue: &InputQueue) {
        let scale = self.window.device_pixel_ratio() as f32;
        let physical = |size: i32| (size as f32 * scale).round().max(1.) as u32;
        let width = physical(self.canvas.client_width());
        let height = physical(self.canvas.client_height());
        let next = (width, height, scale);
        if self.size.replace(next) != next {
            queue.push(InputEvent::Resize {
                width,
                height,
                scale,
            });
        }
    }

    fn send(queue: &InputQueue, canvas: &HtmlCanvasElement, event: Event) {
        let kind = event.type_();
        match kind.as_str() {
            "focus" | "blur" => queue.push(InputEvent::Focus {
                focused: kind == "focus",
            }),
            "contextmenu" => event.prevent_default(),
            "pointerleave" => queue.push(InputEvent::Leave),
            "wheel" => {
                let wheel = event.unchecked_into::<WheelEvent>();
                wheel.prevent_default();
                queue.push(InputEvent::Wheel {
                    x: -wheel.delta_x() as f32,
                    y: -wheel.delta_y() as f32,
                    pixels: wheel.delta_mode() != WheelEvent::DOM_DELTA_LINE,
                });
            }
            "keydown" | "keyup" => {
                let key = event.unchecked_into::<KeyboardEvent>();
                let code = key.code();
                if code == "Tab" {
                    return;
                }
                if code == "Space" || code.starts_with("Arrow") {
                    key.prevent_default();
                }
                queue.push(InputEvent::Key {
                    code,
                    pressed: kind == "keydown",
                    repeat: key.repeat(),
                });
            }
            _ => Self::pointer(queue, canvas, event.unchecked_into()),
        }
    }

    fn pointer(queue: &InputQueue, canvas: &HtmlCanvasElement, event: PointerEvent) {
        let phase = match event.type_().as_str() {
            "pointerdown" => {
                let focus = FocusOptions::new();
                focus.set_prevent_scroll(true);
                let _ = canvas.focus_with_options(&focus);
                let _ = canvas.set_pointer_capture(event.pointer_id());
                if matches!(event.button(), 1 | 2) {
                    event.prevent_default();
                }
                FingerPhase::Started
            }
            "pointerup" => FingerPhase::Ended,
            "pointermove" => FingerPhase::Moved,
            _ => FingerPhase::Canceled,
        };
        let rect = canvas.get_bounding_client_rect();
        let x = (f64::from(event.client_x()) - rect.left()) as f32;
        let y = (f64::from(event.client_y()) - rect.top()) as f32;
        if event.pointer_type() == "touch" {
            queue.push(InputEvent::Touch {
                id: event.pointer_id() as u64,
                x,
                y,
                phase,
            });
        } else {
            queue.push(InputEvent::Cursor { x, y });
            if phase == FingerPhase::Canceled {
                queue.push(InputEvent::Focus { focused: false });
            } else if phase != FingerPhase::Moved && event.button() >= 0 {
                queue.push(InputEvent::Button {
                    button: event.button() as u16,
                    pressed: phase == FingerPhase::Started,
                });
            }
        }
    }
}

impl Drop for PageInput {
    fn drop(&mut self) {
        for (target, name) in self.targets.drain(..) {
            let _ = target
                .remove_event_listener_with_callback(name, self.callback.as_ref().unchecked_ref());
        }
    }
}
