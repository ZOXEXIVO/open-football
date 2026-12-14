//! How many pixels the replay is actually drawn into.
//!
//! The offscreen scene follows the quality tier and pixel budget. The browser
//! owns the canvas layout. The final pass composites the scene and draws the
//! overlay at canvas resolution, keeping text and hit targets independent of
//! the scale selected here.
//!
//! ## The ladder, and why it only goes down
//!
//! The steps are quantised so a resize is a rare event rather than a
//! continuous one — every change reallocates a multi-megabyte texture and
//! re-configures the view.
//!
//! And it is deliberately one-way. The obvious controller raises the scale
//! again when the frame looks comfortable, and on a browser it cannot work:
//! the page is held to the display's refresh, so a machine with three times
//! the headroom it needs reports exactly the same 16.7 ms as one with none,
//! and the only honest reading available is "frames are being MISSED". A
//! controller that steps up on the absence of that signal steps up into the
//! load it just escaped, misses again, steps down, and hunts — trading a
//! settled soft picture for a sharp one that stutters twice a minute and
//! reallocates its render target each time. Going one way converges in the
//! first seconds and then stops, which is what smoothness is made of.

use super::bill::MemoryBill;
use super::quality::{Footprint, Quality};
use glam::{UVec2, Vec2};

/// Resolution budget, adaptation history and current physical dimensions.
pub struct Stage {
    /// Where on [`Self::SCALES`] the controller has settled.
    step: usize,
    /// The size the image currently is, so a frame that changed nothing does
    /// not reallocate it.
    size: UVec2,
    /// The share of the canvas [`Self::size`] came out at, which is the rung
    /// unless [`Self::CEILING`] or the device had to cut into it. Kept only so
    /// [`Self::readout`] reports the picture on screen rather than the one
    /// that was asked for.
    drawn: f32,
    /// Seconds left before the frame cost is consulted again.
    review: f32,
    /// Consecutive reviews that have found the display being missed. See
    /// [`Self::CONSECUTIVE`].
    missing: u32,
    /// The most pixels this device may be asked for, in area — see
    /// [`Self::budget`].
    budget: u32,
    footprint: Footprint,
    /// What the page asked for, if anything, kept so the line above can be
    /// re-derived without going back to the config every frame.
    asked: Option<f32>,
}

impl Stage {
    pub fn new(quality: &Quality, asked: Option<f32>) -> Self {
        let footprint = quality.footprint();
        Self {
            step: 0,
            size: UVec2::ZERO,
            drawn: 1.,
            review: Self::REVIEW,
            missing: 0,
            footprint,
            asked,
            budget: Self::budget(UVec2::ZERO, quality.samples(), footprint, asked),
        }
    }

    pub fn size(&self) -> UVec2 {
        self.size
    }

    /// Evaluate only whole-frame samples once antialiasing has settled.
    pub fn resize(
        &mut self,
        canvas: UVec2,
        side: u32,
        quality: &Quality,
        seconds: f32,
        median: f32,
    ) -> UVec2 {
        self.footprint = quality.footprint();
        self.budget = Self::budget(canvas, quality.samples(), self.footprint, self.asked);
        if quality.settled() {
            self.review -= seconds;
            if self.review <= 0. {
                self.review = Self::REVIEW;
                self.missing = if (Self::STRUGGLING_MS..Self::STALLED_MS).contains(&median) {
                    self.missing + 1
                } else {
                    0
                };
                if self.missing >= Self::CONSECUTIVE && self.step + 1 < Self::SCALES.len() {
                    self.step += 1;
                    self.missing = 0;
                    MemoryBill::announce(&format!(
                        "match viewer ? {median:.0} ms frames; drawing the replay at {:.0}% of the canvas",
                        self.scale() * 100.
                    ));
                }
            }
        }
        self.size = self.wanted(&canvas, side);
        self.drawn = self.size.x as f32 / canvas.x.max(1) as f32;
        self.size
    }

    /// The rungs, sharpest first.
    ///
    /// Five of them across a range of about three to one in fill cost —
    /// 1.00, 0.76, 0.56, 0.42 and 0.30 of full — which is enough to carry a
    /// part that is missing every other frame back onto the refresh. The gaps
    /// are geometric rather than even so each step is the same proportional
    /// relief; an even ladder spends its rungs at the sharp end where they buy
    /// least.
    ///
    /// It stops at 0.55 rather than going on down. Below about that the
    /// replay stops reading as a soft picture and starts reading as a small
    /// one — the paint on the pitch breaks up and the players lose their
    /// outline — and a machine that cannot hold 30% of a canvas is not going
    /// to be rescued by 20%.
    const SCALES: [f32; 5] = [1.0, 0.87, 0.75, 0.65, 0.55];

    /// Median frame time, in milliseconds, that counts as missing the display.
    ///
    /// The page is held to the refresh rate, so a machine keeping up on a
    /// 60 Hz panel reads 16.7 and one keeping up on 120 Hz reads 8.3 — neither
    /// is near this. 24 ms is a frame and a half of a 60 Hz display: it can
    /// only be read by dropping frames, which is the thing the eye is
    /// objecting to. Shared with [`Quality`] on purpose; they are answering
    /// the same question and a machine that fails one should fail the other.
    const STRUGGLING_MS: f32 = 24.0;

    /// …and the ceiling on believing it. Past this the page is not slow, it is
    /// SUSPENDED — a backgrounded tab, a breakpoint, a laptop lid — and no
    /// amount of resolution would have helped. Stepping down on it would leave
    /// a viewer who came back to their tab looking at a picture they never
    /// asked to lose.
    ///
    /// ⚠ **It was 100 ms, and there it disabled this ladder on precisely the
    /// machines the ladder is for.** See
    /// [`Quality::STALLED_MS`](crate::app::quality::Quality), which carries
    /// the whole argument: a part managing six to nine frames a second reads
    /// 110–170 ms, was classified as suspended, and got not one rung. The
    /// ceiling belongs here, but the thing that separates a suspended page
    /// from a slow one is that a suspended page comes BACK — so the test is
    /// persistence ([`Self::CONSECUTIVE`]) and the magnitude bound moves up to
    /// where it only catches a page that has genuinely stopped.
    const STALLED_MS: f32 = 500.0;

    /// How many consecutive reviews have to say the frame is being missed
    /// before a rung is spent.
    ///
    /// Cheaper to be wrong here than in [`Quality`] — a rung costs a texture
    /// reallocation where a tier costs a scene-wide shader recompile — but the
    /// same discriminator applies and it is worth a single extra review to
    /// avoid handing a soft picture to somebody whose tab was simply behind
    /// another window for five seconds.
    const CONSECUTIVE: u32 = 2;

    /// How often the frame cost is consulted, in seconds.
    ///
    /// `FrameCost`'s own window is two seconds wide, so anything under that is
    /// asking the same question twice and would step down twice for one slow
    /// stretch.
    const REVIEW: f32 = 2.5;

    /// **The most memory the picture may cost**, in bytes, counting every
    /// attachment behind it.
    ///
    /// Not a quality limit — a memory one, and it is stated in BYTES because
    /// bytes are what a browser kills a tab for. It used to be an area in
    /// pixels, and an area cannot express this cost: the sample count
    /// multiplies the bytes without touching the pixels, so one pixel budget
    /// bought a 16-byte-a-pixel frame on one machine and a 44-byte-a-pixel
    /// frame on the next. See [`Self::planes`], which is the factor the old
    /// figure could not see.
    ///
    /// It covers BOTH views, which the pixel budget also could not. The
    /// replay's target was the only thing it clamped, and on a handheld the
    /// replay's target is the smaller half — the window camera's own colour
    /// pair and depth are taken at the canvas's full size whatever the replay
    /// is drawn at, and on a phone in portrait they are two thirds of the
    /// bill. A ceiling that could only reach the smaller half is why the
    /// clamp added for iOS took 0% off a phone held upright.
    ///
    /// This is the general attachment ceiling. Handhelds additionally cap
    /// the 3D target so scene uploads and browser memory have room during loading.
    pub(crate) const CEILING: usize = 128 * 1024 * 1024;

    // Leave room for mesh uploads, shader compilation and the browser itself.
    // This caps the 3D target; UI text still uses the native canvas resolution.
    const HANDHELD_PIXELS: u32 = 1_000_000;

    /// **How many full-resolution planes the replay's view costs**, per pixel
    /// of the target, at a given sample count.
    ///
    /// The colour pair, the resolve target where there is something to
    /// resolve, the depth buffer at the colour's sample count, and the stage
    /// image the whole thing is resolved into. Four at one sample and eleven
    /// at four — which is the arithmetic that makes multisampling a memory
    /// decision rather than a picture one, and the number [`Self::CEILING`]
    /// exists to be divided by.
    fn planes(samples: u32) -> usize {
        let samples = samples.max(1) as usize;
        let resolved = if samples > 1 { samples } else { 0 };
        3 + resolved + samples
    }

    fn scale(&self) -> f32 {
        Self::SCALES[self.step]
    }

    /// Pixel allowance after paying for the native-resolution UI attachments.
    /// Handhelds have an additional area cap; a positive `?stage=` overrides it
    /// for diagnostics. Neither cap changes the canvas or its input coordinates.
    pub fn budget(window: UVec2, samples: u32, footprint: Footprint, asked: Option<f32>) -> u32 {
        if let Some(megapixels) = asked.filter(|megapixels| *megapixels > 0.0) {
            return (megapixels * 1_000_000.0) as u32;
        }
        // The window camera's colour pair and depth, which are taken at the
        // canvas's own size whatever the replay is drawn at.
        let taken = window.x as usize * window.y as usize * 12;
        let left = Self::CEILING.saturating_sub(taken);
        let pixels = (left / (4 * Self::planes(samples))) as u32;
        match footprint {
            Footprint::Roomy => pixels,
            Footprint::Handheld => pixels.min(Self::HANDHELD_PIXELS),
        }
    }

    /// Whether this canvas can afford to be multisampled at all.
    ///
    /// Read by [`Quality`](crate::app::quality::Quality) before the first
    /// frame, and it is the whole of that decision now. Four samples are worth
    /// having when they cost nothing but bandwidth; they are not worth having
    /// when the only way to pay for them is to draw the match at three fifths
    /// of the size, which is the trade [`Self::budget`] would otherwise make
    /// silently. The module note at the top of this file is the argument:
    /// resolution is the better of the two, so where both cannot be had, the
    /// samples go.
    pub fn affords_multisampling(canvas: UVec2) -> bool {
        Self::attachments(canvas, canvas, 4) <= Self::CEILING
    }

    /// Conservative sizing policy, shared by tier selection and the stage.
    /// Reserve colour, depth and resolve space for the scene and three
    /// planes at canvas size. Actual live allocations are tracked separately
    /// by the render targets in the memory ledger.
    pub(crate) fn attachments(target: UVec2, window: UVec2, samples: u32) -> usize {
        let pixels = |size: UVec2| size.x as usize * size.y as usize * 4;
        let replay = pixels(target) * Self::planes(samples);
        let canvas = pixels(window) * 3;
        replay + canvas
    }

    /// The band this ladder judges by, for
    /// [`Quality`](crate::app::quality::Quality) to check itself against. The
    /// two controllers read the same median and answer it the same way, and
    /// keeping them in step by comment alone is what let them drift apart:
    /// the ceiling was wrong in both files and had to be found twice.
    #[cfg(test)]
    pub(crate) fn struggling_ms() -> f32 {
        Self::STRUGGLING_MS
    }

    #[cfg(test)]
    pub(crate) fn stalled_ms() -> f32 {
        Self::STALLED_MS
    }

    /// Which rung the ladder has settled on, for the debug strip. The size
    /// alongside it, because "75%" of what is the question a reader of a
    /// resolution actually has.
    ///
    /// The percentage is what was actually drawn rather than the rung that
    /// was asked for. On a canvas the budget has to cut into, the two are not
    /// the same number, and the one worth reading is the picture on screen.
    pub fn readout(&self) -> String {
        format!("{:.0}%={}x{}", self.drawn * 100.0, self.size.x, self.size.y)
    }

    /// The size the image should be for this window and this rung: the same
    /// SHAPE as the canvas, within the budget, and never a side longer than
    /// the device will allocate.
    ///
    /// **One factor, both axes.** Every reason this target might be smaller
    /// than the canvas — the rung, the budget, the hardware — multiplies into
    /// a single scale, and none of them may touch one axis without the other.
    /// The replay is drawn into this image and then stretched across the
    /// window by [`Backdrop`]; a target of a different shape from the window
    /// is not a smaller picture, it is a WRONG one, and it lands as players
    /// too wide or too tall by exactly the ratio between the two shapes.
    ///
    /// Rounded to an even number of pixels on both axes: a multisampled
    /// attachment and its resolve are happier on one, and it keeps a one-pixel
    /// window jitter from reallocating the target on alternate frames. That
    /// rounding is itself a shape error, and the only one tolerated here — a
    /// pixel on each side of the ratio, which is a fraction of a percent at
    /// any size worth drawing into and three orders of magnitude below a
    /// stretch anybody could see.
    fn wanted(&self, window: &UVec2, longest_side: u32) -> UVec2 {
        let canvas = Vec2::new(window.x as f32, window.y as f32).max(Vec2::splat(2.0));

        let mut shrink = self.scale();
        // Memory: the budget is an area, so the factor that meets it is a
        // square root — halving both sides is what quarters an attachment.
        let affordable = self.budget as f32 / (canvas.x * canvas.y);
        match self.footprint {
            Footprint::Handheld => {
                // Walk down from the capped size; otherwise all five rungs on
                // a high-DPI phone can exceed the cap and produce the same target.
                shrink *= affordable.min(1.0).sqrt();
            }
            Footprint::Roomy => {
                shrink = shrink.min(affordable.sqrt());
                shrink = shrink.max(Self::SCALES[Self::SCALES.len() - 1]);
            }
        }
        // Hardware: nothing may ask for a texture the device will not make.
        shrink = shrink.min(longest_side as f32 / canvas.max_element());

        let scaled = canvas * shrink.clamp(0.0, 1.0);
        // To the NEAREST even number rather than down to one. Truncating puts
        // the whole of the rounding error on one side of the shape, and it is
        // a whole pixel of it on a side that a rung has already made short:
        // 1280x720 at 0.65 landed 832x466 against the 832x468 it wanted, which
        // is four times the shape error of rounding the same figure properly.
        let even = (scaled / 2.0).round() * 2.0;
        UVec2::new(even.x as u32, even.y as u32).max(UVec2::splat(2))
    }

    /// What this window and this budget come to at the top rung.
    ///
    /// Here rather than in the test module because the caller is in another
    /// one — the desktop memory harness in [`crate::app::bill`] — and what it
    /// needs is the real arithmetic. A second copy of it there would be a
    /// second copy to keep in step, which is exactly the drift the harness
    /// exists to catch.
    #[cfg(test)]
    pub(crate) fn measured(window: UVec2, samples: u32, footprint: Footprint) -> UVec2 {
        Stage {
            step: 0,
            size: UVec2::ZERO,
            drawn: Self::SCALES[0],
            review: 0.0,
            missing: 0,
            budget: Self::budget(window, samples, footprint, None),
            footprint,
            asked: None,
        }
        .wanted(&window, 8192)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolution_reviews_wait_for_the_sample_tier_then_only_step_down() {
        let window = UVec2::new(1600, 900);
        let mut quality = Quality::for_canvas(Footprint::Roomy, window, None);
        let mut stage = Stage::new(&quality, None);
        for _ in 0..4 {
            assert_eq!(stage.resize(window, 8192, &quality, 3., 30.), window);
        }
        quality.confirm_device("Intel(R) UHD Graphics 620");
        assert_eq!(stage.resize(window, 8192, &quality, 3., 30.), window);
        let smaller = stage.resize(window, 8192, &quality, 3., 30.);
        assert!(smaller.x < window.x && smaller.y < window.y);
        assert_eq!(stage.resize(window, 8192, &quality, 3., 15.), smaller);
    }

    /// What a desktop part reports, and what every test below assumes unless
    /// it is the one asking what happens when the device is smaller than the
    /// canvas.
    const DESKTOP: u32 = 8192;

    /// A stage at one sample, which is what the ceiling leaves every canvas
    /// large enough to be worth testing.
    fn stage(step: usize) -> Stage {
        Stage::on(step, UVec2::ZERO, 1)
    }

    /// The same against a named canvas and sample count, for the tests that
    /// ask what the ceiling leaves once the window camera has been paid for.
    impl Stage {
        fn on(step: usize, window: UVec2, samples: u32) -> Stage {
            Stage {
                step,
                size: UVec2::ZERO,
                drawn: Stage::SCALES[step],
                missing: 0,
                review: 0.0,
                budget: Stage::budget(window, samples, Footprint::Roomy, None),
                footprint: Footprint::Roomy,
                asked: None,
            }
        }
    }

    fn canvas(width: u32, height: u32) -> UVec2 {
        UVec2::new(width, height)
    }

    /// How far the target's shape sits from the canvas's, as a share.
    fn misshapen(window: &UVec2, target: UVec2) -> f32 {
        let canvas = window.x as f32 / window.y as f32;
        let drawn = target.x as f32 / target.y as f32;
        (drawn / canvas - 1.0).abs()
    }

    /// …and how far it is ALLOWED to, which is not a number anybody chose.
    ///
    /// Each side is rounded to an even number of pixels, so the ratio carries
    /// up to a pixel of slack on each of its two terms and no more. Deriving
    /// the bound rather than writing one down is the point: a constant loose
    /// enough for the smallest rung would be loose enough to hide a real
    /// stretch on the largest, and a stretch anybody can see is tens of
    /// percent — two orders of magnitude above the worst this allows.
    fn quantisation(target: UVec2) -> f32 {
        1.0 / target.x as f32 + 1.0 / target.y as f32
    }

    /// The top rung has to be the canvas itself and nothing less. A viewer on
    /// a machine that can afford the full picture must never be handed a
    /// resampled one — every rung below this is a cost being paid for a reason.
    #[test]
    fn the_first_rung_is_the_canvas() {
        assert_eq!(Stage::SCALES[0], 1.0);
        assert_eq!(
            stage(0).wanted(&canvas(1600, 900), DESKTOP),
            UVec2::new(1600, 900)
        );
    }

    /// **The invariant this file exists to keep.** The replay is drawn into
    /// this target and then stretched across the window, so the target has to
    /// be the window's SHAPE at every rung, on every panel, whichever cap is
    /// biting — or players come out too wide.
    ///
    /// The super-ultrawides are the ones that broke it, and they are here by
    /// name: 5120x1440 came back 3840x1440 under a per-axis clamp and drew
    /// everybody a third too wide.
    #[test]
    fn the_target_is_always_the_shape_of_the_canvas() {
        let panels = [
            (1280, 720),  // a laptop
            (1920, 1080), // the common case
            (3840, 2160), // 4K, exactly on the budget
            (7680, 4320), // 4K at 200%, well over it
            (3440, 1440), // ultrawide
            (5120, 1440), // super-ultrawide, under the budget on area
            (5120, 2160), // super-ultrawide at 4K height, over it
            (2560, 2880), // and one taller than it is wide
        ];
        for (width, height) in panels {
            let window = canvas(width, height);
            for step in 0..Stage::SCALES.len() {
                for side in [DESKTOP, 4096, 2048] {
                    let wanted = stage(step).wanted(&window, side);
                    let error = misshapen(&window, wanted);
                    assert!(
                        error <= quantisation(wanted),
                        "{width}x{height} at rung {step} on a {side} device came back \
                         {wanted}, off shape by {:.2}%",
                        error * 100.0
                    );
                    // And the bound itself has to stay somewhere near a pixel.
                    // Without this the assertion above would pass on a target
                    // small enough for its own quantisation to swallow a
                    // visible stretch.
                    assert!(
                        error < 0.01,
                        "{wanted} is off shape by {:.2}%",
                        error * 100.0
                    );
                }
            }
        }
    }

    /// Every rung is smaller than the one above it, on both axes. The ladder
    /// is walked one way and a rung that did not shrink would be a step that
    /// bought nothing and reallocated a render target to do it.
    #[test]
    fn every_rung_is_smaller_than_the_one_above() {
        let window = canvas(1600, 900);
        let mut previous = stage(0).wanted(&window, DESKTOP);
        for step in 1..Stage::SCALES.len() {
            let wanted = stage(step).wanted(&window, DESKTOP);
            assert!(
                wanted.x < previous.x && wanted.y < previous.y,
                "rung {step} came out at {wanted} against {previous}"
            );
            previous = wanted;
        }
    }

    /// Even on both axes, whatever the canvas is. An odd render target makes
    /// the multisample resolve unhappy, and a one-pixel wobble in the canvas
    /// would otherwise reallocate it on alternate frames.
    #[test]
    fn a_target_is_always_an_even_number_of_pixels() {
        for step in 0..Stage::SCALES.len() {
            for (width, height) in [(1601, 901), (1023, 767), (2, 2), (5121, 1441)] {
                let wanted = stage(step).wanted(&canvas(width, height), DESKTOP);
                assert_eq!(wanted.x % 2, 0, "{wanted} is odd across");
                assert_eq!(wanted.y % 2, 0, "{wanted} is odd down");
            }
        }
    }

    /// Before the first resize there must still be a drawable target.
    #[test]
    fn a_canvas_with_no_size_still_gets_a_target() {
        let wanted = stage(0).wanted(&canvas(0, 0), DESKTOP);
        assert!(
            wanted.x >= 2 && wanted.y >= 2,
            "{wanted} cannot be rendered into"
        );
    }

    /// And a wall-sized one is cut back, because the attachments behind it are
    /// what actually costs — see [`Stage::CEILING`].
    ///
    /// 7680x4320 is the case where the ceiling has nothing left to decline:
    /// the window camera's own three surfaces come to 398 MB before the replay
    /// is offered anything, so what holds here is the ladder's bottom rung and
    /// not the ceiling. That is the honest answer rather than a failure — see
    /// the floor in [`Stage::wanted`] — and the thing worth asserting is that
    /// the cut happened at all and did not bend the picture.
    #[test]
    fn an_enormous_canvas_is_cut_back_to_the_bottom_rung() {
        let window = canvas(7680, 4320);
        let size = UVec2::new(7680, 4320);
        let wanted = Stage::on(0, size, 1).wanted(&window, DESKTOP);
        let rung = Stage::SCALES[Stage::SCALES.len() - 1];
        assert_eq!(
            wanted,
            UVec2::new(
                ((size.x as f32 * rung) / 2.0).round() as u32 * 2,
                ((size.y as f32 * rung) / 2.0).round() as u32 * 2,
            ),
            "a canvas this large should sit on the bottom rung"
        );
        assert!(misshapen(&window, wanted) <= quantisation(wanted));
    }

    /// **The whole bill, on every canvas, at whatever sampling it is given.**
    ///
    /// This is the invariant the pixel budget it replaced could not state. It
    /// clamped the replay's target alone, so a phone in portrait was cut by 0%
    /// and a Retina Mac by nothing at all — the window camera's own surfaces
    /// were never in the figure, and neither was the sample count that
    /// multiplies it. Every one of these canvases is a real device: a phone in
    /// portrait, an iPad in landscape, the same two with the browser chrome
    /// gone, a Retina laptop in the page and fullscreen, and a 5K panel whose
    /// canvas alone is over the ceiling.
    #[test]
    fn every_canvas_is_held_to_the_ceiling() {
        for (width, height) in [
            (780, 1200),  // iPhone in portrait, in the page
            (1179, 2556), // iPhone, chrome gone
            (2360, 1328), // iPad in landscape
            (2732, 2048), // iPad Pro, chrome gone
            (2702, 1520), // 14-inch Retina laptop, in the page
            (3456, 2234), // 16-inch Retina laptop, fullscreen
            (3840, 2160), // a 4K panel
            (5120, 2880), // a 5K panel — the canvas alone is over the ceiling
        ] {
            let window = canvas(width, height);
            let size = UVec2::new(width, height);
            for samples in [1, 4] {
                let wanted = Stage::on(0, size, samples).wanted(&window, DESKTOP);
                let held = Stage::attachments(wanted, size, samples);
                // Two things the ceiling may not override, so the bound is
                // the larger of it and them: the window camera's own three
                // surfaces, which this file cannot decline, and the ladder's
                // bottom rung, below which the replay would be a broken
                // picture rather than a soft one.
                let rung = Stage::SCALES[Stage::SCALES.len() - 1];
                let bottom =
                    UVec2::new((size.x as f32 * rung) as u32, (size.y as f32 * rung) as u32);
                let floor = Stage::attachments(bottom, size, samples);
                assert!(
                    held <= Stage::CEILING.max(floor) + Stage::CEILING / 64,
                    "{width}x{height} at {samples} sample(s) holds {} MiB",
                    held / (1024 * 1024)
                );
                assert!(
                    misshapen(&window, wanted) <= quantisation(wanted),
                    "{wanted} is not the shape of the {width}x{height} window"
                );
            }
        }
    }

    /// Four samples cost eleven planes a pixel against one sample's four, so
    /// the same ceiling buys a visibly smaller picture — which is the trade
    /// [`Stage::affords_multisampling`] exists to decline on a large canvas
    /// and to allow on a small one.
    #[test]
    fn multisampling_is_priced_and_declined_where_it_cannot_be_paid_for() {
        let window = canvas(2702, 1520);
        let size = UVec2::new(2702, 1520);
        let one = Stage::on(0, size, 1).wanted(&window, DESKTOP);
        let four = Stage::on(0, size, 4).wanted(&window, DESKTOP);
        assert!(
            four.x * four.y < one.x * one.y,
            "four samples came out no smaller than one: {four} against {one}"
        );
        // A laptop-sized canvas cannot pay for it; a windowed stage on a
        // desktop can, and keeps it.
        assert!(!Stage::affords_multisampling(size));
        assert!(Stage::affords_multisampling(UVec2::new(1600, 900)));
    }

    /// A small canvas is not cut at all. An iPhone in portrait is far under
    /// the ceiling and should be drawn at its own resolution.
    #[test]
    fn a_phone_sized_canvas_is_not_cut() {
        let window = canvas(780, 1200);
        assert_eq!(
            Stage::on(0, UVec2::new(780, 1200), 1).wanted(&window, DESKTOP),
            UVec2::new(780, 1200)
        );
    }

    #[test]
    fn handheld_targets_stay_capped_at_startup_and_after_rotation() {
        for size in [
            UVec2::new(1290, 2796),
            UVec2::new(2796, 1290),
            UVec2::new(2732, 2048),
        ] {
            let window = canvas(size.x, size.y);
            let mut stage = Stage::on(0, size, 1);
            stage.footprint = Footprint::Handheld;
            stage.budget = Stage::budget(size, 1, stage.footprint, None);
            let mut previous = size;
            for step in 0..Stage::SCALES.len() {
                stage.step = step;
                let target = stage.wanted(&window, DESKTOP);
                // Rounding each side to an even pixel can add one pixel per axis.
                assert!(target.x * target.y <= Stage::HANDHELD_PIXELS + target.x + target.y + 1);
                assert!(misshapen(&window, target) <= quantisation(target));
                assert!(target.x < previous.x && target.y < previous.y);
                previous = target;
            }
        }
    }

    #[test]
    fn handheld_budget_preserves_small_canvases_and_explicit_overrides() {
        let size = UVec2::new(780, 1200);
        assert_eq!(Stage::measured(size, 1, Footprint::Handheld), size);
        assert_eq!(
            Stage::budget(size, 1, Footprint::Handheld, Some(2.0)),
            2_000_000
        );
        for asked in [None, Some(0.0), Some(-1.0), Some(f32::NAN)] {
            assert_eq!(
                Stage::budget(size, 1, Footprint::Handheld, asked),
                Stage::HANDHELD_PIXELS
            );
        }
    }

    /// `?stage=` overrides it, and nonsense in it falls through to the answer
    /// the device would have had — the same way every other override in this
    /// crate declines to be given nonsense.
    #[test]
    fn the_page_can_name_its_own_budget() {
        let phone = UVec2::new(1179, 2556);
        assert_eq!(
            Stage::budget(phone, 1, Footprint::Roomy, Some(2.0)),
            2_000_000
        );
        assert_eq!(
            Stage::budget(phone, 1, Footprint::Roomy, Some(0.0)),
            Stage::budget(phone, 1, Footprint::Roomy, None)
        );
        assert_eq!(
            Stage::budget(phone, 1, Footprint::Roomy, Some(-1.0)),
            Stage::budget(phone, 1, Footprint::Roomy, None)
        );
    }

    /// The attachment arithmetic, against the figure the memory bill for this
    /// scene was written from: a 1.3 MP stage inside a 3.1 MP canvas, one
    /// sample, comes to some 63 MB — and four samples on the same stage is
    /// half as much again on the replay's side alone.
    #[test]
    fn the_attachments_are_counted_at_their_sample_count() {
        let (target, window) = (UVec2::new(1524, 858), UVec2::new(2360, 1328));
        let one = Stage::attachments(target, window, 1);
        let four = Stage::attachments(target, window, 4);
        // Colour pair, depth and the stage image at one sample.
        assert_eq!(one, 1524 * 858 * 4 * 4 + 2360 * 1328 * 4 * 3);
        // Four samples adds the resolve target and thickens the depth: seven
        // more target-sized surfaces.
        assert_eq!(four - one, 1524 * 858 * 4 * 7);
    }
}
