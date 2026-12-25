//! Opt-in, read-only events before the daily feedback merge drops buyer identity.
//! The application drains these after the country workers and settlement finish.

use std::mem;
use std::sync::{Mutex, OnceLock};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PoolEvent {
    Review(u32, u32, &'static str),
    Miss(u32, u32),
    Terms {
        player: u32,
        buyer: u32,
        route: &'static str,
        wage: u32,
        years: u8,
        role: &'static str,
    },
    Refused(u32, u32),
    Settlement(u32, u32, bool),
    Retired(u32),
}

static EVENTS: OnceLock<Mutex<Vec<PoolEvent>>> = OnceLock::new();

impl PoolEvent {
    pub fn enable() {
        EVENTS.set(Mutex::default()).unwrap();
    }

    pub(crate) fn record(self) {
        if let Some(events) = EVENTS.get() {
            events.lock().unwrap().push(self);
        }
    }

    pub fn drain() -> Vec<Self> {
        mem::take(&mut *EVENTS.get().unwrap().lock().unwrap())
    }
}
