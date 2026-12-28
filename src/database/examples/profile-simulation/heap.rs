use core::{AllocationCount, AllocationProbe};
use std::alloc::{GlobalAlloc, Layout};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

#[cfg(target_os = "windows")]
use mimalloc::MiMalloc as Allocator;
#[cfg(not(any(target_os = "windows", target_os = "linux")))]
use std::alloc::System as Allocator;
#[cfg(target_os = "linux")]
use tikv_jemallocator::Jemalloc as Allocator;

#[global_allocator]
static HEAP: Heap = Heap;

pub struct Heap;

// Each worker writes its own cache line. Only the phase boundaries read
// across workers, so allocation counting does not serialize the pool.
#[repr(align(128))]
struct Counts {
    allocations: AtomicU64,
    reallocations: AtomicU64,
    bytes: AtomicU64,
}

static NEXT: AtomicUsize = AtomicUsize::new(0);
const SLOTS: usize = 2048;
static COUNTS: [Counts; SLOTS] = [const {
    Counts {
        allocations: AtomicU64::new(0),
        reallocations: AtomicU64::new(0),
        bytes: AtomicU64::new(0),
    }
}; SLOTS];

thread_local! {
    static SLOT: usize = NEXT.fetch_add(1, Ordering::Relaxed);
}

impl Counts {
    fn add_to(&self, total: &mut AllocationCount) {
        total.allocations += self.allocations.load(Ordering::Relaxed);
        total.reallocations += self.reallocations.load(Ordering::Relaxed);
        total.bytes += self.bytes.load(Ordering::Relaxed);
    }
}

impl Heap {
    pub fn probe() -> AllocationProbe {
        AllocationProbe {
            process: Self::process,
            thread: Self::thread,
        }
    }

    pub fn process() -> AllocationCount {
        let mut total = AllocationCount::default();
        let workers = NEXT.load(Ordering::Relaxed);
        assert!(
            workers <= SLOTS,
            "allocation probe exhausted its {SLOTS} thread slots"
        );
        for counts in &COUNTS[..workers] {
            counts.add_to(&mut total);
        }
        total
    }

    fn thread() -> AllocationCount {
        let mut total = AllocationCount::default();
        SLOT.with(|&index| {
            if let Some(slot) = COUNTS.get(index) {
                slot.add_to(&mut total);
            }
        });
        total
    }

    fn record(bytes: usize, realloc: bool) {
        SLOT.with(|&index| {
            let Some(slot) = COUNTS.get(index) else {
                return;
            };
            let calls = if realloc {
                &slot.reallocations
            } else {
                &slot.allocations
            };
            calls.store(
                calls.load(Ordering::Relaxed).wrapping_add(1),
                Ordering::Relaxed,
            );
            slot.bytes.store(
                slot.bytes
                    .load(Ordering::Relaxed)
                    .wrapping_add(bytes as u64),
                Ordering::Relaxed,
            );
        });
    }
}

// SAFETY: all requests, including zeroed allocations, are forwarded to
// the same platform allocator with their original layout and pointer.
unsafe impl GlobalAlloc for Heap {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        Self::record(layout.size(), false);
        unsafe { Allocator.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        Self::record(layout.size(), false);
        unsafe { Allocator.alloc_zeroed(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { Allocator.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        Self::record(size, true);
        unsafe { Allocator.realloc(ptr, layout, size) }
    }
}
