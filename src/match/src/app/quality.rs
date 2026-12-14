//! What the machine on the other end can afford to draw.
//!
//! Choose four samples or a single sample with FXAA from the device and
//! canvas size before allocating targets. A sustained slow frame median
//! after startup can step the tier down once. Keeping the decision one-way
//! avoids cycling between two sets of targets on a refresh-limited display.

use super::bill::MemoryBill;
use super::stage::Stage;
use glam::UVec2;
use web_time::Instant;
/// **What the device can be asked to HOLD**, which is a different question
/// from what it can be asked to draw in sixteen milliseconds.
///
/// Everything else in this file is about time: a frame that arrives late, and
/// the two things that can be spent to make it arrive sooner. A phone fails a
/// different way. WebKit gives a tab a memory ceiling and *kills the renderer*
/// when it is crossed — the tab does not run slowly, it reloads, and on a page
/// that asks for too much on its way up it reloads every time. Reported
/// 2026-09-01: the replay would not open at all on an iPhone or an iPad, where
/// it previously did.
///
/// Nothing in the viewer knew what a phone was. The scene it builds is sized
/// for a computer — a hundred and twenty-odd megabytes of crowd geometry, a
/// squad at [`Grain::FULL`](crate::players::body::Grain), and a four-sample
/// colour and depth attachment over the whole canvas — and none of the three
/// mechanisms that make a slow machine watchable does anything about the
/// first byte of it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Footprint {
    /// A computer. Memory is not the binding constraint, and the tier and the
    /// ladder are free to answer for the frame alone.
    Roomy,
    /// A phone or a tablet. The scene has to FIT before anything about its
    /// frame rate is worth discussing.
    Handheld,
}

impl Footprint {
    /// **iOS cannot be recognised by its GPU**, which is why this asks the
    /// platform rather than the renderer.
    ///
    /// Safari removed `WEBGL_debug_renderer_info` altogether, so
    /// [`Quality::renderer`] returns `None` on every iPhone and iPad and the
    /// string tests in [`Quality::is_integrated`] never see anything to match.
    /// And even where a string does arrive, an iPad and an Apple-silicon Mac
    /// report the same `Apple GPU` — the renderer genuinely does not carry the
    /// distinction that matters here, because the distinction is the
    /// enclosure, not the part.
    ///
    /// So: a device whose POINTER IS A FINGER, asked five ways, **any one of
    /// which is enough**.
    ///
    /// ⚠ **It used to be one test, and the one test was an AND.** A primary
    /// pointer of `(pointer: coarse)` together with a touch count: the
    /// reasoning was that it separates a tablet from a laptop with a
    /// touchscreen, which reports touch points and has a computer's memory
    /// behind it. The reasoning is sound and the conclusion was still wrong,
    /// because an iPad with a Magic Keyboard or any Bluetooth trackpad
    /// attached reports a FINE primary pointer. It read as a computer and was
    /// handed the exact scene that had just killed its tab — and the keyboard
    /// is not an unusual way to hold an iPad, it is how one is held for
    /// anything longer than a minute.
    ///
    /// So the tells are ORed, and the direction of the error is chosen
    /// deliberately. A false positive is a touch-screen laptop drawing a
    /// thinner crowd and a slightly softer picture, which nobody will report.
    /// A false negative is a device that cannot open a match at all, which is
    /// the bug this exists for. Where the two are in tension this says yes.
    ///
    /// The five:
    ///
    /// - **A coarse primary pointer with fingers behind it** — the original,
    ///   and still the one that catches a phone held in a hand.
    /// - **`(any-pointer: coarse)`** — a touch digitiser is present at all,
    ///   whatever is currently driving the cursor. This is the one that
    ///   catches the iPad on its keyboard.
    /// - **More than one touch point** — a mouse emulating touch reports one;
    ///   a real panel reports five or ten.
    /// - **iPadOS asking for the desktop site.** Safari on an iPad has
    ///   reported itself as a Macintosh since iPadOS 13, and there is exactly
    ///   one tell left: `navigator.platform` says `MacIntel` and the machine
    ///   also reports multi-touch, which no actual Mac does.
    /// - **A handheld in the user agent string.** Last, because a UA string is
    ///   the least trustworthy thing a browser says — but it costs nothing and
    ///   it catches the Android cases the media queries would too.
    ///
    /// ⚠ Split on the target rather than guarded with `if let`: off the web
    /// `web_sys::window()` does not return `None`, it PANICS — "cannot access
    /// imported statics on non-wasm targets" — so a test that reached this
    /// would take the process down rather than read a default.
    #[cfg(target_arch = "wasm32")]
    fn probe() -> Footprint {
        let Some(window) = web_sys::window() else {
            return Footprint::Roomy;
        };
        let navigator = window.navigator();
        let fingers = navigator.max_touch_points();
        let asks = |query: &str| {
            window
                .match_media(query)
                .ok()
                .flatten()
                .is_some_and(|media| media.matches())
        };
        let agent = navigator.user_agent().unwrap_or_default();
        let platform = navigator.platform().unwrap_or_default();

        let tells = [
            (
                "a finger for a pointer",
                fingers > 0 && asks("(pointer: coarse)"),
            ),
            ("a touch digitiser", asks("(any-pointer: coarse)")),
            ("multi-touch", fingers > 1),
            (
                "iPadOS on the desktop site",
                platform == "MacIntel" && fingers > 1,
            ),
            (
                "a handheld user agent",
                Self::HANDHELD_AGENTS
                    .iter()
                    .any(|handheld| agent.contains(handheld)),
            ),
        ];

        let said: Vec<&str> = tells
            .iter()
            .filter(|(_, fired)| *fired)
            .map(|(name, _)| *name)
            .collect();
        if said.is_empty() {
            return Footprint::Roomy;
        }
        // Said out loud because the alternative is unfalsifiable. This
        // decision is taken on somebody else's device, it changes the whole
        // scene, and until it was printed the only way to find out which way
        // it had gone was to count the people in a stand.
        MemoryBill::announce(&format!("match viewer — handheld: {}", said.join(", "),));
        Footprint::Handheld
    }

    /// What a phone or a tablet puts in its user agent. `Mobile` is Firefox's
    /// and Chrome's own marker on Android and is deliberately broad; the rest
    /// are the platforms that never appear on a desktop.
    #[cfg(target_arch = "wasm32")]
    const HANDHELD_AGENTS: [&'static str; 4] = ["iPhone", "iPad", "Android", "Mobile"];

    /// Whether there is a touch panel on this machine at all — asked without
    /// any of the pointer reasoning, because the caller
    /// ([`Quality::confirm`]) already has the other half of the argument in
    /// the adapter's name.
    #[cfg(target_arch = "wasm32")]
    fn touched() -> bool {
        web_sys::window().is_some_and(|window| window.navigator().max_touch_points() > 0)
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn touched() -> bool {
        false
    }

    /// There is no browser to ask, so there is no handheld to find.
    #[cfg(not(target_arch = "wasm32"))]
    fn probe() -> Footprint {
        Footprint::Roomy
    }

    /// What the page asked for, where it asked — `?device=handheld|roomy`.
    ///
    /// Here for the same reason [`ViewerConfig::grain`](crate::app::config::ViewerConfig)
    /// is: the failure this answers happens on somebody else's phone, it
    /// produces no console and no error page, and the only way to find out
    /// which part of the scene is too big is to be able to turn the parts off
    /// from the address bar of the device that is failing.
    pub fn of(asked: Option<&str>) -> Footprint {
        match asked {
            Some("handheld") => Footprint::Handheld,
            Some("roomy") => Footprint::Roomy,
            _ => Self::probe(),
        }
    }
}

/// How much sampling the frame can afford.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tier {
    /// Four samples per pixel, resolved by the hardware. What a discrete card
    /// draws.
    Multisampled,
    /// One sample per pixel plus a full-screen FXAA pass. What an integrated
    /// part draws, and what a machine that measures badly is moved to.
    PostProcessed,
}

/// The chosen tier, and whether it is still open to being lowered.
pub struct Quality {
    tier: Tier,
    /// Set once the tier has been lowered by measurement, or once the window
    /// in which that may happen has closed. A tier is never raised.
    settled: bool,
    /// When the scene finished being built and the recording started playing.
    /// The measurement is not consulted before [`Self::SETTLE_AFTER`] past
    /// this, because the frames either side of the first chunk arriving are
    /// not the frames this is trying to judge — and neither are the ones the
    /// browser spent compiling shaders. Written once by [`Self::start`].
    started: Option<Instant>,
    /// Consecutive readings that have said the machine is struggling, and when
    /// the last of them was taken. See [`Self::CONSECUTIVE`] — the count is
    /// what tells a slow machine from a stall, and it resets the moment a
    /// reading comes back comfortable.
    struggling: u32,
    reviewed: Option<Instant>,
    /// What this device can be asked to hold — see [`Footprint`], which is the
    /// only thing in this file that is not about milliseconds.
    footprint: Footprint,
}

impl Quality {
    /// Frame time, in milliseconds, above which the multisampled tier is
    /// judged unaffordable.
    ///
    /// Sixty frames a second is 16.7 ms and the browser will hold the app to
    /// whatever the display does, so a machine COMFORTABLY making the refresh
    /// rate reads a shade under it. This sits well past that: at 24 ms the
    /// display is being missed roughly every other frame, which is the
    /// juddering the eye reads as "not smooth" rather than as "slow". Set
    /// tighter and a 60 Hz machine that is merely at its limit gets a shader
    /// recompile it did not need.
    const STRUGGLING_MS: f32 = 24.0;

    /// How long to let the app settle before the measurement is believed.
    ///
    /// The first seconds are not representative and never will be: two
    /// 1024-square turf sheets and their mip chains are generated on this
    /// thread, twenty-two faces are painted, the first chunk of the recording
    /// lands as one JSON document and is parsed here. `FrameCost`'s window is
    /// two seconds wide, so this has to be at least that much past the last of
    /// them or the median is measuring the load and not the scene.
    ///
    /// ⚠ Measured from [`Self::start`], which is the end of the bring-up and
    /// NOT the first frame. It used to be the first frame, and that was wrong
    /// by an order of magnitude: opening a match compiles four PBR shaders and
    /// the browser blocks four to six seconds inside each of them, so by the
    /// time this clock read six the frame window held nothing but those
    /// stalls. An RTX 3080 Ti measured 440 ms "typical" frames and docked
    /// itself to one sample for the rest of the match — the exact false
    /// positive the module note says must not happen, fired by every discrete
    /// card there is.
    const SETTLE_AFTER: f32 = 6.0;

    /// And how long the door stays open. Past this the tier is what it is: a
    /// pipeline recompile in the ninetieth minute is a stutter with nothing to
    /// show for it, since whatever it would have fixed has been survived for
    /// eighty-nine of them.
    const SETTLE_BEFORE: f32 = 20.0;

    /// The ceiling on believing the measurement at all — the same number, and
    /// the same argument, as [`Stage::STALLED_MS`](crate::app::stage::Stage):
    /// past this the page is not slow, it is STALLED. A median in the
    /// hundreds of milliseconds is a shader link that slipped past the
    /// bring-up, a backgrounded tab, a breakpoint — and none of those is a
    /// sampling problem: taking three samples in four away turns 300 ms into
    /// 300 ms. The tier is one-way, so answering a stall here docks a machine
    /// for the whole match.
    ///
    /// Not hypothetical. The squad's own shader link lands wherever the
    /// recording's arrival puts it, and measured on 2026-08-30 it landed at
    /// twenty-two seconds once in nine openings — inside this window, filling
    /// the frame history with 291 ms "frames" — and an RTX 3080 Ti spent the
    /// match at one sample + FXAA. The module note's exact false positive,
    /// back in through a second door.
    ///
    /// ⚠ **It was 100 ms, and at 100 ms it switched this mechanism off on
    /// exactly the machines it exists for.** A part genuinely managing six to
    /// nine frames a second sits at 110–170 ms, which was read as "stalled" —
    /// so a viewer whose replay was unwatchable got neither this nor a single
    /// rung of the resolution ladder, and both controllers sat there declining
    /// to act for the whole match. Reported 2026-09-01 on an integrated
    /// Radeon.
    ///
    /// The ceiling is right and the number was wrong, because MAGNITUDE is the
    /// wrong test. What separates a stall from a slow machine is that a stall
    /// ENDS: a shader link, a backgrounded tab and a breakpoint are all
    /// transient, and a two-compute-unit GPU is not. So the test is
    /// persistence — see [`Self::CONSECUTIVE`] — and with a second reading
    /// required this can go up to where it only ever catches a page that has
    /// genuinely stopped. Half a second a frame is two frames of animation in
    /// a second; nothing anybody would sit through, and far above any real
    /// frame rate the ladder should be answering.
    const STALLED_MS: f32 = 500.0;

    /// How many consecutive readings have to say the machine is struggling
    /// before the tier moves.
    ///
    /// This is what replaces the magnitude test above, and it is the honest
    /// discriminator: [`FrameCost`]'s window is two seconds wide, so two
    /// readings that both say "struggling" cannot both be the same four-second
    /// shader link unless the link is still going — and a machine that is
    /// merely slow says it every time it is asked. Two, not three: the whole
    /// window this may act in is fourteen seconds wide, and the tier is worth
    /// less the later it lands.
    const CONSECUTIVE: u32 = 2;

    /// How long between two readings, in seconds. The same figure and the same
    /// argument as [`Stage::REVIEW`](crate::app::stage::Stage): `FrameCost`'s
    /// own window is two seconds wide, so anything shorter is asking the same
    /// question twice and would let one slow stretch answer
    /// [`Self::CONSECUTIVE`] on its own.
    const REVIEW: f32 = 2.5;

    pub fn for_canvas(footprint: Footprint, canvas: UVec2, renderer: Option<&str>) -> Self {
        let named = match renderer {
            Some(name) => {
                let integrated = Self::is_integrated(name);
                MemoryBill::announce(&format!(
                    "match viewer — renderer: {name} ({})",
                    if integrated { "integrated" } else { "discrete" }
                ));
                integrated
            }
            // Nothing to go on. Start where the picture is best and let the
            // measurement move it — which is the right way round: a machine
            // that can afford four samples must not be docked them because its
            // browser declined to introduce itself.
            //
            // ⚠ This is EVERY iPhone and iPad: Safari removed the extension
            // that answers, so the branch above never runs there. It is why
            // the footprint below is asked separately and is not a refinement
            // of the renderer string — see [`Footprint::probe`].
            None => false,
        };

        // A handheld never renders a four-sample frame, whatever the string
        // said or failed to say. The attachments are the largest single thing
        // this file can decline to allocate, and on a device whose tab is
        // killed for asking they are not a picture-quality decision at all.
        // **Four samples are taken when the canvas can pay for them, and not
        // otherwise.** The renderer string above is an optimisation and the
        // footprint is a guess; this is neither. Multisampling is eleven
        // full-resolution planes a pixel against one sample's four, so what
        // decides whether it is affordable is how many pixels there are — a
        // number every browser reports, on every machine, before anything is
        // drawn. See [`Stage::affords_multisampling`].
        //
        // ⚠ **This is the half of the bug the handheld ladder could not
        // reach.** Safari removed `WEBGL_debug_renderer_info`, so `named` is
        // false on every Apple device; a Mac has no touch panel, so the
        // footprint is `Roomy`; and `is_integrated` deliberately does not name
        // Apple parts, so `confirm` does not correct it either. Three tests
        // that each answer "no" left a Retina Mac at four samples over a
        // four-megapixel canvas — 412 MiB of attachments on a laptop
        // fullscreen — and there was no fourth test. Asking the canvas what it
        // costs needs none of the three.
        let affordable = Stage::affords_multisampling(canvas);
        let tier = if named || footprint == Footprint::Handheld || !affordable {
            Tier::PostProcessed
        } else {
            Tier::Multisampled
        };
        MemoryBill::announce(&format!(
            "match viewer — {} · {}",
            match footprint {
                Footprint::Handheld => "handheld",
                Footprint::Roomy => "roomy",
            },
            match tier {
                Tier::PostProcessed => "one sample + FXAA",
                Tier::Multisampled => "four samples",
            },
        ));
        MemoryBill::announce(&format!(
            "match viewer — canvas {}x{}; the picture may hold {} MiB",
            canvas.x,
            canvas.y,
            Stage::CEILING / (1024 * 1024),
        ));

        Quality {
            tier,
            settled: tier == Tier::PostProcessed,
            started: None,
            struggling: 0,
            reviewed: None,
            footprint,
        }
    }

    pub fn footprint(&self) -> Footprint {
        self.footprint
    }

    /// **An Apple part with a finger on it**, which is an iPhone or an iPad
    /// and cannot be anything else.
    ///
    /// Separate from [`Self::is_integrated`] because it is a different
    /// question: that one asks whether the frame will be slow, this one asks
    /// whether the tab will survive. A `MacBook Pro` is both integrated and
    /// roomy.
    fn apple_handheld(adapter: &str) -> bool {
        adapter.contains("Apple") && Footprint::touched()
    }

    pub fn tier(&self) -> Tier {
        self.tier
    }

    pub fn samples(&self) -> u32 {
        match self.tier {
            Tier::Multisampled => 4,
            Tier::PostProcessed => 1,
        }
    }

    /// Check the adapter on the actual drawing surface before building the scene.
    pub fn confirm_device(&mut self, name: &str) {
        if self.footprint == Footprint::Roomy && Self::apple_handheld(name) {
            self.footprint = Footprint::Handheld;
        }
        if self.footprint == Footprint::Handheld || Self::is_integrated(name) {
            self.tier = Tier::PostProcessed;
            self.settled = true;
        }
    }

    /// Whether the tier has stopped moving.
    ///
    /// Read by [`crate::app::stage::Stage::fit`], which holds its own ladder
    /// until this is true so that one slow stretch does not get answered twice.
    pub fn settled(&self) -> bool {
        self.settled
    }

    /// Starts the clock the measurement runs against.
    ///
    /// Called once, by [`crate::app::bringup::Bringup`], when the stadium is up
    /// and the recording is playing — which is the first moment a frame time
    /// means what this file thinks it means.
    pub fn start(&mut self) {
        self.started.get_or_insert_with(Instant::now);
    }

    /// Called once per frame with a median of completed frame intervals.
    /// The initial settle window and the resolution ladder are independent.
    pub fn review(&mut self, now: Instant, median_ms: f32) -> bool {
        let Some(started) = self.started else {
            return false;
        };
        let age = now.saturating_duration_since(started).as_secs_f32();
        if self.settled || age < Self::SETTLE_AFTER {
            return false;
        }
        if age > Self::SETTLE_BEFORE {
            self.settled = true;
            return false;
        }
        if self
            .reviewed
            .is_some_and(|last| now.saturating_duration_since(last).as_secs_f32() < Self::REVIEW)
        {
            return false;
        }
        self.reviewed = Some(now);
        if !(Self::STRUGGLING_MS..Self::STALLED_MS).contains(&median_ms) {
            self.struggling = 0;
            return false;
        }
        self.struggling += 1;
        if self.struggling < Self::CONSECUTIVE {
            return false;
        }
        self.tier = Tier::PostProcessed;
        self.settled = true;
        MemoryBill::announce(&format!(
            "match viewer ? {median_ms:.0} ms frames at four samples; dropping to one sample + FXAA"
        ));
        true
    }

    /// Whether a renderer string names a part that shares its memory with the
    /// CPU.
    ///
    /// Deliberately a POSITIVE test, and deliberately conservative. Everything
    /// this cannot name starts at four samples and is moved down by measurement
    /// if it turns out to need it; the cost of a false positive is a machine
    /// drawing a softer picture than it had to for a whole match, which nothing
    /// downstream will ever correct.
    ///
    /// The strings themselves come out of ANGLE and read like
    /// `ANGLE (Intel, Intel(R) UHD Graphics 620 Direct3D11 vs_5_0 ps_5_0, D3D11)`.
    fn is_integrated(renderer: &str) -> bool {
        let name = renderer.to_ascii_lowercase();

        // No hardware at all. Both of these draw perfectly correct frames at
        // perhaps five a second, and four samples is the last thing they need.
        if name.contains("swiftshader")
            || name.contains("llvmpipe")
            || name.contains("basic render")
            || name.contains("software")
        {
            return true;
        }

        // Every Intel part that has ever shipped in a laptop, minus the one
        // family that does not belong here: Arc is a discrete card that happens
        // to say Intel on it.
        if name.contains("intel") && !name.contains("arc") {
            return true;
        }

        // AMD names its integrated parts by what they are not: an APU reports
        // `Radeon(TM) Graphics` or `Radeon(TM) Vega 8 Graphics`, where a card
        // reports `Radeon RX 6700 XT` and stops. The trailing "graphics" is the
        // whole tell, and `rx` is the guard against the handful of discrete
        // Vegas that would otherwise match on the second clause.
        if name.contains("radeon")
            && !name.contains(" rx")
            && (name.contains("graphics") || name.contains("vega"))
        {
            return true;
        }

        // Phones and tablets, which are integrated by construction. Apple's own
        // parts are deliberately absent: they share memory too, and they have
        // the bandwidth of a discrete card to do it with.
        name.contains("adreno") || name.contains("mali") || name.contains("powervr")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn a_stall_breaks_the_slow_streak_and_a_downgrade_is_permanent() {
        let mut quality = Quality::for_canvas(Footprint::Roomy, UVec2::new(1920, 1080), None);
        assert_eq!(quality.samples(), 4);
        quality.start();
        let start = quality.started.unwrap();
        let at = |ms| start + Duration::from_millis(ms);
        assert!(!quality.review(at(5999), 40.));
        assert!(!quality.review(at(6000), 40.));
        assert!(!quality.review(at(8500), 700.));
        assert!(!quality.review(at(11000), 40.));
        assert!(!quality.review(at(13499), 40.));
        assert!(quality.review(at(13500), 40.));
        assert!(quality.settled());
        assert!(!quality.review(at(17000), 10.));
        assert_eq!(quality.samples(), 1);
    }

    #[test]
    fn laptop_parts_are_named_as_integrated() {
        for renderer in [
            "ANGLE (Intel, Intel(R) UHD Graphics 620 Direct3D11 vs_5_0 ps_5_0, D3D11)",
            "ANGLE (Intel, Intel(R) Iris(R) Xe Graphics Direct3D11 vs_5_0 ps_5_0, D3D11)",
            "ANGLE (AMD, AMD Radeon(TM) Graphics Direct3D11 vs_5_0 ps_5_0, D3D11)",
            "ANGLE (AMD, AMD Radeon(TM) Vega 8 Graphics Direct3D11 vs_5_0 ps_5_0, D3D11)",
            "Google SwiftShader",
            "Adreno (TM) 640",
            "Mali-G78",
        ] {
            assert!(
                Quality::is_integrated(renderer),
                "{renderer} should have been read as integrated"
            );
        }
    }

    /// The expensive mistake is the other one — a card that can afford four
    /// samples being docked them for a whole match, with nothing downstream to
    /// notice.
    #[test]
    fn cards_keep_their_samples() {
        for renderer in [
            "ANGLE (NVIDIA, NVIDIA GeForce RTX 3070 Direct3D11 vs_5_0 ps_5_0, D3D11)",
            "ANGLE (AMD, AMD Radeon RX 6700 XT Direct3D11 vs_5_0 ps_5_0, D3D11)",
            "ANGLE (Intel, Intel(R) Arc(TM) A770 Graphics Direct3D11 vs_5_0 ps_5_0, D3D11)",
            "ANGLE (Apple, ANGLE Metal Renderer: Apple M2, Unspecified Version)",
            "Apple GPU",
        ] {
            assert!(
                !Quality::is_integrated(renderer),
                "{renderer} should have been left at four samples"
            );
        }
    }

    /// **The band has to be able to contain a machine that is genuinely
    /// slow**, which is the bug this pair of constants had.
    ///
    /// At a ceiling of 100 ms a part managing six to nine frames a second —
    /// 110 to 170 ms — fell straight through the top of the band and was read
    /// as a stalled page, so the one mechanism that could have helped it
    /// declined to act. The numbers below are the frame times of machines
    /// this is FOR, and every one of them has to be inside.
    #[test]
    fn a_slow_machine_is_inside_the_band_it_is_judged_by() {
        for median in [24.5f32, 40.0, 80.0, 120.0, 170.0, 250.0] {
            assert!(
                (Quality::STRUGGLING_MS..Quality::STALLED_MS).contains(&median),
                "{median} ms is a machine that needs help and the band excludes it"
            );
        }
        // …and a page that has genuinely stopped is still outside it. A
        // four-second shader link or a backgrounded tab must not dock anybody.
        for median in [900.0f32, 4_000.0] {
            assert!(!(Quality::STRUGGLING_MS..Quality::STALLED_MS).contains(&median));
        }
        // A comfortable machine, on either common refresh rate, is below it.
        for median in [8.3f32, 16.7, 20.0] {
            assert!(median < Quality::STRUGGLING_MS, "{median} ms is not slow");
        }
    }

    /// Both controllers read the same figure and answer it the same way, so
    /// they have to agree about what the figure means — a machine that fails
    /// one should fail the other. Stated as a test because they live in two
    /// files and the numbers were kept in step by comment alone.
    #[test]
    fn the_two_controllers_judge_by_the_same_band() {
        use crate::app::stage::Stage;
        assert_eq!(Quality::STRUGGLING_MS, Stage::struggling_ms());
        assert_eq!(Quality::STALLED_MS, Stage::stalled_ms());
    }

    /// The page can force the device class either way, and a typo forces
    /// nothing.
    ///
    /// It is the only bisection available on the device that fails: a phone
    /// that reloads the tab leaves no console and no stack, so being able to
    /// ask for the small scene from the address bar is the whole diagnostic.
    #[test]
    fn the_page_can_force_the_device_class() {
        assert_eq!(Footprint::of(Some("handheld")), Footprint::Handheld);
        assert_eq!(Footprint::of(Some("roomy")), Footprint::Roomy);
        // Off the browser there is no window to ask, which reads as roomy —
        // and a misspelling must fall through to the same probe rather than
        // silently picking a side.
        assert_eq!(Footprint::of(Some("handeld")), Footprint::Roomy);
        assert_eq!(Footprint::of(None), Footprint::Roomy);
    }

    /// The window has to be wide enough for [`Quality::CONSECUTIVE`] readings
    /// at [`Quality::REVIEW`] apart, or requiring two of them means requiring
    /// something that cannot happen and the tier never moves at all.
    #[test]
    fn the_window_holds_the_readings_it_asks_for() {
        let window = Quality::SETTLE_BEFORE - Quality::SETTLE_AFTER;
        let needed = Quality::REVIEW * Quality::CONSECUTIVE as f32;
        assert!(
            window >= needed * 2.0,
            "a {window} s window cannot comfortably hold {} readings {} s apart",
            Quality::CONSECUTIVE,
            Quality::REVIEW
        );
    }
}
