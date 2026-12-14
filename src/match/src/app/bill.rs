use std::cell::Cell;

/// **What a byte is FOR**, which is the only division that makes a bill worth
/// reading.
///
/// One entry per thing that could plausibly be the answer to "which part of the
/// scene was too big", because a single total says the tab died and nothing
/// else. The order is the order the bill prints in, which is roughly the order
/// the bring-up allocates in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Held {
    /// The four spectator banks. Computed to be some 88% of the scene's GPU
    /// bytes, which is why it is first — see
    /// [`Throng`](crate::scene::crowd::Throng).
    Crowd,
    /// The ground the crowd sits on and the pitch it looks at: the turf and
    /// surround swards, the paint, the goal frames, the netting, the terraces
    /// and the hoardings.
    Ground,
    /// Every sheet this crate paints for itself — the turf albedo and its
    /// relief, the crowd palette, the seats, the adverts, the sky, the icons.
    /// Mip chains included, which for a 1024-square sheet is a third again.
    Sheets,
    /// The shared body parts the twenty-two are assembled from, cut once at
    /// [`Grain`](crate::players::body::Grain) and worn by everybody.
    Squad,
    /// …and what is not shared: a kit, a number, a name and a face per man.
    Faces,
    /// Live scene targets and canvas storage, updated on resize.
    Stage,
    /// The recording, as samples resident in
    /// [`ReplayTracks`](crate::recording::replay::ReplayTracks). Replaced, for
    /// the same reason: it is a level, not a total.
    Recording,
    /// A single depth texture on multisampled desktops.
    Shadows,
}

impl Held {
    /// How many there are. Written out rather than derived, because the array
    /// below has to be sized at compile time and a `const` count is the only
    /// thing that can do it without a crate for it.
    const KINDS: usize = 8;

    fn slot(self) -> usize {
        match self {
            Held::Crowd => 0,
            Held::Ground => 1,
            Held::Sheets => 2,
            Held::Squad => 3,
            Held::Faces => 4,
            Held::Stage => 5,
            Held::Recording => 6,
            Held::Shadows => 7,
        }
    }

    /// Short enough to fit six of them on a phone's transport bar.
    fn label(self) -> &'static str {
        match self {
            Held::Crowd => "crowd",
            Held::Ground => "ground",
            Held::Sheets => "sheets",
            Held::Squad => "squad",
            Held::Faces => "faces",
            Held::Stage => "stage",
            Held::Recording => "rec",
            Held::Shadows => "shadows",
        }
    }

    /// The whole set, in printing order.
    const ALL: [Held; Self::KINDS] = [
        Held::Crowd,
        Held::Ground,
        Held::Sheets,
        Held::Squad,
        Held::Faces,
        Held::Stage,
        Held::Recording,
        Held::Shadows,
    ];
}

thread_local! {
    static LEDGER: Cell<[usize; Held::KINDS]> = const { Cell::new([0; Held::KINDS]) };
    /// Largest simultaneous total of held assets, including transient overlaps.
    static ASSET_PEAK: Cell<usize> = const { Cell::new(0) };
    /// Largest committed linear memory observed in the session.
    static PEAK: Cell<usize> = const { Cell::new(0) };
}

pub struct MemoryBill;

impl MemoryBill {
    pub fn release(kind: Held, bytes: usize) {
        Self::hold(kind, Self::of(kind).saturating_sub(bytes));
    }

    /// Add bytes to a kind as they are made.
    pub fn note(kind: Held, bytes: usize) {
        Self::hold(kind, Self::of(kind) + bytes);
    }

    pub fn hold(kind: Held, bytes: usize) {
        LEDGER.with(|ledger| {
            let mut kinds = ledger.get();
            kinds[kind.slot()] = bytes;
            ledger.set(kinds);
            let total = kinds.into_iter().sum();
            ASSET_PEAK.with(|peak| peak.set(peak.get().max(total)));
        });
    }

    /// What one kind has come to.
    pub fn of(kind: Held) -> usize {
        LEDGER.with(|ledger| ledger.get()[kind.slot()])
    }

    /// …and the whole scene.
    pub fn category(slot: usize) -> usize {
        LEDGER.with(|ledger| ledger.get().get(slot).copied().unwrap_or_default())
    }

    pub fn asset_peak() -> usize {
        ASSET_PEAK.with(Cell::get)
    }

    pub fn begin() {
        ASSET_PEAK.with(|peak| peak.set(Self::total()));
        PEAK.with(|peak| peak.set(0));
    }

    pub fn total() -> usize {
        LEDGER.with(|ledger| ledger.get().iter().sum())
    }

    /// **The linear memory the browser has committed**, in bytes, and the
    /// high-water mark updated as a side effect.
    ///
    /// Read through `Reflect` rather than through `js_sys::WebAssembly::Memory`
    /// deliberately: `wasm_bindgen::memory()` hands back a `JsValue` and the
    /// only property wanted off it is `buffer.byteLength`, so going through the
    /// typed wrapper would tie this line to a `js-sys` shape for no reading it
    /// does not already get.
    ///
    /// Zero when there is no browser to ask, which is every test in this crate.
    #[cfg(target_arch = "wasm32")]
    pub fn heap() -> usize {
        use js_sys::Reflect;
        use wasm_bindgen::{JsValue, memory};

        let bytes = Reflect::get(&memory(), &JsValue::from_str("buffer"))
            .ok()
            .and_then(|buffer| Reflect::get(&buffer, &JsValue::from_str("byteLength")).ok())
            .and_then(|length| length.as_f64())
            .unwrap_or(0.0) as usize;
        PEAK.with(|peak| peak.set(peak.get().max(bytes)));
        bytes
    }

    /// There is no `WebAssembly.Memory` off the web, and no tab to be killed
    /// for filling one.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn heap() -> usize {
        0
    }

    /// The largest the heap has ever been — see the module note for why this
    /// and not the current figure is the number that decides whether the tab
    /// lives.
    pub fn peak() -> usize {
        PEAK.with(|peak| peak.get())
    }

    /// Megabytes, as everything that prints one of these wants them.
    pub fn mib(bytes: usize) -> f32 {
        bytes as f32 / (1024.0 * 1024.0)
    }

    /// **The bill**: heap, then every kind that has anything in it.
    ///
    /// Printed once at `ready` and available on the transport strip, which on
    /// a phone is the only readout there is — there is no console on iOS
    /// without a Mac and a cable.
    pub fn line() -> String {
        let heap = Self::heap();
        let mut line = format!(
            "match viewer — holding {:.0} MiB of replay assets (peak {:.1}) · wasm heap {:.0} MiB (peak {:.0})",
            Self::mib(Self::total()),
            Self::mib(Self::asset_peak()),
            Self::mib(heap),
            Self::mib(Self::peak()),
        );
        for kind in Held::ALL {
            let bytes = Self::of(kind);
            if bytes > 0 {
                line.push_str(&format!(" · {} {:.1}", kind.label(), Self::mib(bytes)));
            }
        }
        line
    }

    /// The console, on the one target that has one. Twin of
    /// [`FrameCost::announce`](crate::app::perf::FrameCost), and separate from
    /// it for the same reason this module is separate from that one: the two
    /// are read by different people chasing different failures.
    #[cfg(target_arch = "wasm32")]
    pub fn announce(line: &str) {
        use wasm_bindgen::JsValue;
        use web_sys::console;
        console::log_1(&JsValue::from_str(line));
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn announce(_line: &str) {}

    /// The same, cut to what fits beside the frame cost on the bar: the heap
    /// peak, the ledger total, and the crowd — which is the one entry big
    /// enough that watching it alone answers most of the question.
    pub fn strip() -> String {
        format!(
            "h{:.0}/{:.0} g{:.0} c{:.0}",
            Self::mib(Self::heap()),
            Self::mib(Self::peak()),
            Self::mib(Self::total()),
            Self::mib(Self::of(Held::Crowd)),
        )
    }

    /// Everything back to nothing. Tests only: the ledger is a thread-local
    /// and Rust's test harness runs several tests on one thread, so a test
    /// that asserts on a figure has to start from a known one.
    #[cfg(test)]
    pub fn forget() {
        LEDGER.with(|ledger| ledger.set([0; Held::KINDS]));
        ASSET_PEAK.with(|peak| peak.set(0));
        PEAK.with(|peak| peak.set(0));
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn peaks_count_overlapping_allocations_once_and_release_each_category() {
        use crate::render::asset::Allocation;
        MemoryBill::forget();
        let mut live = Vec::new();
        for (i, kind) in Held::ALL.into_iter().enumerate() {
            live.push(Allocation::new(kind, 1 << i));
            assert_eq!(MemoryBill::category(i), 1 << i);
            assert_eq!(MemoryBill::asset_peak(), (2 << i) - 1);
        }
        let replacing = Allocation::new(Held::Faces, 50);
        assert_eq!(MemoryBill::total(), 305);
        drop(replacing);
        assert_eq!(MemoryBill::total(), 255);
        drop(live);
        for kind in Held::ALL {
            assert_eq!(MemoryBill::of(kind), 0);
        }
        assert_eq!(MemoryBill::asset_peak(), 305);
        MemoryBill::begin();
        assert_eq!(MemoryBill::asset_peak(), 0);
        MemoryBill::hold(Held::Recording, 446);
        MemoryBill::hold(Held::Recording, 12);
        assert_eq!(MemoryBill::asset_peak(), 446);
        MemoryBill::forget();
    }
    use super::*;
    /// A note accumulates and a hold replaces, which is the whole difference
    /// between a total and a level.
    #[test]
    fn a_level_is_replaced_where_a_total_is_added_to() {
        MemoryBill::forget();
        MemoryBill::note(Held::Crowd, 100);
        MemoryBill::note(Held::Crowd, 50);
        assert_eq!(MemoryBill::of(Held::Crowd), 150);

        MemoryBill::hold(Held::Stage, 400);
        MemoryBill::hold(Held::Stage, 200);
        assert_eq!(MemoryBill::of(Held::Stage), 200);
        assert_eq!(MemoryBill::total(), 350);
        MemoryBill::forget();
    }
}
