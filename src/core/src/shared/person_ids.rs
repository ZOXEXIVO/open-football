use std::cell::RefCell;
use std::sync::{Arc, Condvar, Mutex};

/// IDs still come from the world's existing monotonic counters. Only jobs
/// creating a person need to wait for the preceding countries to finish.
pub(crate) struct PersonIdOrder {
    completed: Mutex<(usize, Vec<bool>)>,
    advanced: Condvar,
}

struct PersonIdTurn {
    order: Arc<PersonIdOrder>,
    index: usize,
}

thread_local! {
    static TURN: RefCell<Option<PersonIdTurn>> = const { RefCell::new(None) };
}

impl PersonIdTurn {
    fn run<R>(order: &Arc<PersonIdOrder>, index: usize, f: impl FnOnce() -> R) -> R {
        struct Finish;
        impl Drop for Finish {
            fn drop(&mut self) {
                if let Some(turn) = TURN.take() {
                    turn.finish();
                }
            }
        }
        TURN.set(Some(Self {
            order: Arc::clone(order),
            index,
        }));
        let _finish = Finish;
        f()
    }

    fn finish(self) {
        let mut completed = self.order.completed.lock().unwrap();
        completed.1[self.index] = true;
        if completed.0 == self.index {
            while completed.1.get(completed.0) == Some(&true) {
                completed.0 += 1;
            }
            self.order.advanced.notify_all();
        }
    }

    fn wait_for_id(&self) {
        let completed = self.order.completed.lock().unwrap();
        drop(
            self.order
                .advanced
                .wait_while(completed, |(first, _)| *first < self.index)
                .unwrap(),
        );
    }
}

impl PersonIdOrder {
    pub(crate) fn new(count: usize) -> Self {
        Self {
            completed: Mutex::new((0, vec![false; count])),
            advanced: Condvar::new(),
        }
    }

    pub(crate) fn in_turn<R>(self: &Arc<Self>, index: usize, f: impl FnOnce() -> R) -> R {
        PersonIdTurn::run(self, index, f)
    }

    pub(crate) fn before_allocation() {
        TURN.with_borrow(|turn| {
            if let Some(turn) = turn {
                turn.wait_for_id();
            }
        });
    }
}
