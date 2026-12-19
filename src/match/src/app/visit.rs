use super::browser::Browser;
use super::config::ViewerConfig;
use super::input::InputQueue;
use super::page::PageInput;
use super::session::Session;
use crate::render::surface::Canvas;
use std::cell::RefCell;
use std::rc::{Rc, Weak};
use wasm_bindgen::{JsCast, JsValue, closure::Closure};
use web_sys::{Window, window};

thread_local! {
    static PAGE:RefCell<Option<Rc<RefCell<Visit>>>>=const { RefCell::new(None) };
}

pub(crate) struct Visit {
    window: Window,
    page: PageInput,
    queue: InputQueue,
    session: Session,
    frame: Closure<dyn FnMut(f64)>,
    request: Option<i32>,
    next: f64,
    interval: f64,
}

impl Visit {
    pub fn start(config: ViewerConfig) -> Result<(), JsValue> {
        Self::stop();
        let window = window().ok_or("missing replay window")?;
        let queue = InputQueue::default();
        let page = PageInput::listen(&config.canvas, queue.clone())?;
        let (canvas, scale) = page.surface();
        let interval = if config.fps_cap > 0. {
            1000. / f64::from(config.fps_cap)
        } else {
            0.
        };
        let session = Session::open(Canvas::Page(canvas), config, scale, false, queue.clone())?;
        let visit = Rc::new_cyclic(|weak: &Weak<RefCell<Visit>>| {
            let weak = weak.clone();
            let frame = Closure::new(move |now: f64| {
                let Some(current) = weak.upgrade() else {
                    return;
                };
                let result = current.borrow_mut().tick(now);
                if let Err(error) = result {
                    Self::stop();
                    Browser::dispatch("match-viewer-error", &error);
                }
            });
            RefCell::new(Self {
                window,
                page,
                queue,
                session,
                frame,
                request: None,
                next: 0.,
                interval,
            })
        });
        visit.borrow_mut().schedule()?;
        PAGE.with(|slot| slot.replace(Some(visit)));
        Ok(())
    }
    pub fn stop() {
        PAGE.with(|slot| slot.take());
    }
    fn tick(&mut self, now: f64) -> Result<(), JsValue> {
        self.request = None;
        if now >= self.next {
            self.next = Self::deadline(now, self.next, self.interval);
            self.page.resize(&self.queue);
            self.session.tick(now)?;
        }
        self.schedule()
    }
    fn deadline(now: f64, next: f64, interval: f64) -> f64 {
        if interval <= 0. {
            return now;
        }
        if next == 0. || now - next >= interval {
            now + interval
        } else {
            next + interval
        }
    }
    fn schedule(&mut self) -> Result<(), JsValue> {
        self.request = Some(
            self.window
                .request_animation_frame(self.frame.as_ref().unchecked_ref())?,
        );
        Ok(())
    }
}
impl Drop for Visit {
    fn drop(&mut self) {
        if let Some(frame) = self.request.take() {
            let _ = self.window.cancel_animation_frame(frame);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn caps_keep_their_phase_but_never_catch_up_after_a_stall() {
        assert_eq!(Visit::deadline(100., 0., 40.), 140.);
        assert_eq!(Visit::deadline(151., 140., 40.), 180.);
        assert_eq!(Visit::deadline(280., 180., 40.), 320.);
        assert_eq!(Visit::deadline(327., 320., 0.), 327.);
    }
}
