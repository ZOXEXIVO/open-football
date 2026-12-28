use std::cell::RefCell;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};

/// IDs still come from the world's existing monotonic counters. Only jobs
/// creating a person need to wait for the preceding countries to finish.
pub(crate) struct PersonIdOrder {
    completed: Vec<OnceLock<()>>,
    // Everything below this index has been observed complete by an ID
    // issuer. Jobs without IDs only publish their own completion.
    checked: AtomicUsize,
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
        let _ = self.order.completed[self.index].set(());
    }

    fn wait_for_id(&self) {
        let first = self.order.checked.load(Ordering::Acquire);
        if first >= self.index {
            return;
        }
        for done in &self.order.completed[first..self.index] {
            done.wait();
        }
        self.order.checked.fetch_max(self.index, Ordering::Release);
    }
}

impl PersonIdOrder {
    pub(crate) fn new(count: usize) -> Self {
        Self {
            completed: (0..count).map(|_| OnceLock::new()).collect(),
            checked: AtomicUsize::new(0),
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
