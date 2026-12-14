use js_sys::{Object, Promise, Reflect, global};
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{
    AbortSignal, CustomEvent, CustomEventInit, DedicatedWorkerGlobalScope, RequestInit, window,
};

pub(crate) struct Browser;

impl Browser {
    pub fn worker() -> Option<DedicatedWorkerGlobalScope> {
        global().dyn_into().ok()
    }

    pub fn fetch(url: &str, signal: &AbortSignal) -> Option<Promise> {
        let options = RequestInit::new();
        options.set_signal(Some(signal));
        if let Some(window) = window() {
            return Some(window.fetch_with_str_and_init(url, &options));
        }
        Some(Self::worker()?.fetch_with_str_and_init(url, &options))
    }

    pub fn origin() -> Option<String> {
        if let Some(window) = window() {
            return window.location().origin().ok();
        }
        Some(Self::worker()?.location().origin())
    }

    pub fn dispatch(name: &str, detail: &JsValue) {
        if let Some(document) = window().and_then(|window| window.document()) {
            let init = CustomEventInit::new();
            init.set_detail(detail);
            if let Ok(event) = CustomEvent::new_with_event_init_dict(name, &init) {
                let _ = document.dispatch_event(&event);
            }
        } else if let Some(worker) = Self::worker() {
            let message = Object::new();
            let _ = Reflect::set(&message, &"type".into(), &name.into());
            let _ = Reflect::set(&message, &"detail".into(), detail);
            let _ = worker.post_message(&message);
        }
    }
}
