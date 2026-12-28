use crate::app::bill::MemoryBill;
use crate::players::body::Grain;
use crate::render::geometry::Draws;
use web_time::Instant;

/// A fixed window of millisecond samples, kept unsorted and summarised on
/// demand — a frame writes three of these and the readout asks four times a
/// second, so the sort belongs at the reading end.
struct Window {
    samples: [f32; Self::SPAN],
    cursor: usize,
    filled: usize,
}

impl Default for Window {
    fn default() -> Self {
        Window {
            samples: [0.0; Self::SPAN],
            cursor: 0,
            filled: 0,
        }
    }
}

impl Window {
    /// Two seconds at sixty frames — long enough to average out both the
    /// clock's own granularity and the odd frame spent on a chunk arriving.
    const SPAN: usize = 120;

    fn push(&mut self, milliseconds: f32) {
        self.samples[self.cursor] = milliseconds;
        self.cursor = (self.cursor + 1) % Self::SPAN;
        self.filled = (self.filled + 1).min(Self::SPAN);
    }

    /// Median and 95th percentile together, because they are always wanted
    /// together and the sort is the whole cost.
    ///
    /// The median is what the eye reads as the frame rate; the 95th is what it
    /// reads as a stutter, and a shot that is smooth on average but hitches
    /// four times a second is exactly the complaint this exists to tell apart.
    fn spread(&self) -> (f32, f32) {
        if self.filled == 0 {
            return (0.0, 0.0);
        }
        let mut sorted = self.samples;
        let sorted = &mut sorted[..self.filled];
        sorted.sort_by(f32::total_cmp);
        let at = |fraction: f32| sorted[((sorted.len() - 1) as f32 * fraction) as usize];
        (at(0.5), at(0.95))
    }
}

/// The running measurement.
///
/// Always collected for adaptation. The perf option enables the readout.
#[derive(Default)]
pub struct FrameCost {
    opened: Option<(Instant, f64)>,
    frame: Window,
    main: Window,
    update: Window,
    meshes: u32,
    drawn: u32,
    calls: u32,
    geometry: Option<String>,
    cut: [u32; Grain::ALL.len()],
    /// The single worst frame since the last console line, and what it cost.
    ///
    /// Separate from the window's own 95th percentile, and not the same
    /// question. A recording streams in while it plays and the chunks are
    /// parsed on this thread — one JSON document per five minutes of match —
    /// so the failure mode that reads as "laggy" is not a low frame rate at
    /// all, it is one frame in a thousand that takes half a second. A window
    /// of a hundred and twenty frames at two hundred a second is half of one
    /// second wide, and a stall that lands outside it leaves no trace.
    spike: f32,
    /// When the last console line went out.
    announced: Option<Instant>,
}

impl FrameCost {
    /// How often the console line goes out, in seconds. Often enough to watch
    /// a shot change, rare enough not to be why the log scrolls.
    const ANNOUNCE: f32 = 2.0;

    /// Pace motion by the page's animation clock. The worker can receive
    /// successive requests with different delays even during a steady pan.
    /// Keep a local start time for measuring the work inside this frame.
    pub(crate) fn begin(&mut self, now: Instant, frame_ms: f64) -> f64 {
        Draws::begin();
        let milliseconds = self
            .opened
            .replace((now, frame_ms))
            .map_or(0., |(_, last)| (frame_ms - last).max(0.));
        if milliseconds > 0. {
            self.frame.push(milliseconds as f32);
            self.spike = self.spike.max(milliseconds as f32);
        }
        milliseconds / 1000.
    }
    pub(crate) fn updated(&mut self, start: Instant) {
        self.update.push(start.elapsed().as_secs_f32() * 1000.);
    }
    pub(crate) fn submitted(&mut self, instrumented: bool) {
        let stats = Draws::current();
        self.meshes = stats.live;
        self.drawn = stats.distinct;
        self.calls = stats.calls;
        let now = Instant::now();
        if let Some((start, _)) = self.opened {
            self.main.push((now - start).as_secs_f32() * 1000.);
        }
        if instrumented
            && self
                .announced
                .is_none_or(|last| (now - last).as_secs_f32() >= Self::ANNOUNCE)
        {
            self.announced = Some(now);
            self.note_geometry(format!(
                "{} instances, {} triangles",
                stats.instances, stats.triangles
            ));
            Self::announce(&self.report());
            self.spike = 0.;
        }
    }

    pub fn note_geometry(&mut self, summary: String) {
        self.geometry = Some(summary);
    }

    /// How many men on the pitch are drawn at each grain this frame.
    pub fn note_cut(&mut self, cut: [u32; Grain::ALL.len()]) {
        self.cut = cut;
    }

    /// The median whole-frame time over the last window, in milliseconds.
    ///
    /// The one number outside this module that anything else reads. `Quality`
    /// decides on the median rather than on the 95th percentile deliberately:
    /// the question it is asking is "is this machine keeping up", and a
    /// hundred-and-twentieth percentile spike is a chunk landing, which
    /// nothing about the render tier would have helped with.
    pub fn typical_frame_ms(&self) -> f32 {
        self.frame.spread().0
    }

    /// What one chunk of the recording cost to parse, and how big it was.
    ///
    /// Reported from [`crate::recording::loader`] rather than measured here,
    /// because it does not happen on a frame: the fetch lands on the microtask
    /// queue, so the parse falls between two animation frames and shows up in
    /// the frame clock as one enormous `outside`. This is what says whether
    /// that was the recording or the renderer.
    pub fn announce_chunk(index: usize, bytes: usize, milliseconds: f32) {
        Self::announce(&format!(
            "match viewer — chunk {index} opened: {:.1} MB of JSON, envelope in {milliseconds:.0} ms",
            bytes as f32 / (1024.0 * 1024.0),
        ));
    }

    /// The same chunk when the worker read it — the parse figure is the
    /// WORKER'S clock, fetch to flat floats, none of it on a frame. What this
    /// thread pays instead is a copy on arrival and the budgeted fold in
    /// `ChunkLoader::read_on`, and a line here that starts growing back
    /// toward the old envelope numbers means the workshop has quietly stopped
    /// carrying the work.
    pub fn announce_woven(index: usize, bytes: usize, milliseconds: f32) {
        Self::announce(&format!(
            "match viewer — chunk {index} woven off-thread: {:.1} MB of JSON, worker parse {milliseconds:.0} ms",
            bytes as f32 / (1024.0 * 1024.0),
        ));
    }

    /// The console, on the one target that has one.
    #[cfg(target_arch = "wasm32")]
    fn announce(line: &str) {
        MemoryBill::announce(line);
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn announce(_line: &str) {}

    /// The whole picture on one line, for the console.
    ///
    /// The bytes ride along with the milliseconds because the two failures
    /// they describe are told apart by nothing else. A frame that is late and
    /// a tab that is about to be killed look identical from outside, and on
    /// the device where the second one happens there is no console to read
    /// either of them in — see [`MemoryBill`].
    pub fn report(&self) -> String {
        let (frame, worst) = self.frame.spread();
        let (main, _) = self.main.spread();
        let (update, _) = self.update.spread();
        let fps = if frame > 0.0 { 1000.0 / frame } else { 0.0 };
        format!(
            "match viewer — {fps:.0} fps · frame {frame:.2} ms (p95 {worst:.1}, \
             worst {spike:.0}) = update {update:.2} + rest of main {rest:.2} \
             + outside {outside:.2} · {drawn}/{meshes} meshes drawn ({calls} draws){geometry} \
             · men cut full/spare/far {cut:?} · heap {heap:.0} MiB (peak {peak:.0}) \
             · assets {assets:.0} MiB",
            spike = self.spike,
            rest = (main - update).max(0.0),
            outside = (frame - main).max(0.0),
            drawn = self.drawn,
            meshes = self.meshes,
            calls = self.calls,
            cut = self.cut,
            geometry = match &self.geometry {
                Some(summary) => format!(" · {summary}"),
                None => String::new(),
            },
            heap = MemoryBill::mib(MemoryBill::heap()),
            peak = MemoryBill::mib(MemoryBill::peak()),
            assets = MemoryBill::mib(MemoryBill::total()),
        )
    }

    /// The same, cut down to what fits on the transport bar: frames per
    /// second, then the three parts of a frame, then the mesh census.
    pub fn strip(&self) -> String {
        let (frame, _) = self.frame.spread();
        let (main, _) = self.main.spread();
        let (update, _) = self.update.spread();
        let fps = if frame > 0.0 { 1000.0 / frame } else { 0.0 };
        format!(
            "{fps:.0}fps {frame:.0}ms !{spike:.0} u{update:.1} m{main:.1} o{outside:.1} \
             {drawn}/{meshes}",
            spike = self.spike,
            outside = (frame - main).max(0.0),
            drawn = self.drawn,
            meshes = self.meshes,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn animation_intervals_ignore_worker_delivery_jitter() {
        let mut cost = FrameCost::default();
        let start = Instant::now();
        let received = |ms| start + Duration::from_millis(ms);
        assert_eq!(cost.begin(start, 1200.), 0.);
        assert_eq!(cost.begin(received(27), 1216.), 0.016);
        assert_eq!(cost.begin(received(33), 1232.), 0.016);
        assert_eq!(cost.typical_frame_ms(), 16.);
        assert_eq!(cost.begin(received(65), 1264.), 0.032);
    }
}
