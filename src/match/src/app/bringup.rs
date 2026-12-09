//! Building the stadium over several frames instead of one, and telling the
//! page how far along it is.
//!
//! Each course creates part of the opening scene and gives the browser a frame
//! before the next course. The loader's progress follows the scene setup, and
//! `ready` follows a completed draw and the settling delay.
//!
//! The squad is dressed before its recording arrives. A dressed player can
//! still be hidden or waiting for a pipeline, so readiness comes from the
//! render sub-app. See [`RenderReadiness`].

use crate::app::bill::MemoryBill;
use crate::app::config::ViewerConfig;
use crate::app::quality::{Footprint, Quality};
use crate::app::readiness::RenderReadiness;
use crate::players::body::Grain;
use crate::recording::loader::ChunkLoader;
use crate::scene::pitch::Stands;
use bevy::app::AppExit;
use bevy::prelude::*;

/// How far through the bring-up the scene is.
#[derive(Resource)]
pub struct Bringup {
    /// Updates run before the first course is laid. See
    /// [`Self::WARM_UP`], which explains why laying one on the very first
    /// update would put three of them in the same drawn frame.
    warming: u32,
    /// The course being laid this frame. Counts from one; past
    /// [`Self::COURSES`] the structure is up and only the recording is
    /// outstanding.
    course: usize,
    /// When the squad came out, on the real clock. See [`Self::SETTLE`].
    settle_at: Option<f32>,
    /// The last phase the page was told about, so nothing is said twice.
    told: Option<Phase>,
}

/// What the page is told the viewer is doing.
///
/// The names travel as strings; the page maps them to its own translated
/// prose, so renaming one here means renaming it in `match/get/index.html`
/// too.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// The engine is up and the first frame has not been drawn yet.
    Starting,
    /// Laying the ground, the paint, the goals and the stands — course `at` of
    /// [`Bringup::COURSES`].
    Building(usize),
    /// The structure is up and the recording has not landed.
    Recording,
    /// The recording is in and the squad is being dressed.
    Squad,
    /// There is football on the screen.
    Ready,
}

impl Default for Bringup {
    fn default() -> Self {
        Bringup {
            warming: 0,
            course: 1,
            settle_at: None,
            told: None,
        }
    }
}

impl Bringup {
    /// The courses that lay the ground, one per thing that brings a SHADER
    /// with it: the playing surface (normal-mapped and vertex-coloured), the
    /// surround (the same vertex layout WITHOUT the relief, which is a
    /// separate program), the paint, the goals, and the ground the stands sit
    /// on. Splitting those finer would buy nothing — a course that queues no
    /// new pipeline costs a frame and returns a frame.
    const STRUCTURE: usize = 5;

    /// Frames spent per bank of seating: the one it is built on, and one in
    /// which nothing is built at all.
    ///
    /// ⚠ **The idle frame is the second half of the allocation, not padding.**
    /// A bank's upload copy is freed when a LATER submission is retired, not
    /// on the frame that uploads it — see [`Stands`](crate::scene::pitch::Stands),
    /// which carries the mechanism. Raised on consecutive frames, three copies
    /// of the largest mesh in the scene are alive at once; with a frame
    /// between them, two. On wasm32 that difference is permanent, because the
    /// worst instant of the load is the size of the tab for the rest of the
    /// session — see [`MemoryBill`](crate::app::bill::MemoryBill).
    const PER_BANK: usize = 2;

    /// The courses the stadium itself takes: the structure, then two per bank.
    const STANDS: usize = Self::STRUCTURE + Stands::BANKS * Self::PER_BANK;

    /// …then one for each grain of the squad coarser than the finest, cut
    /// after the stands — see
    /// [`Tailoring`](crate::players::body::tailoring::Tailoring).
    const GRAINS: usize = Grain::ALL.len() - 1;

    /// How many frames the bring-up is spread over.
    ///
    /// A course is "a frame the bring-up is allowed to spend", and there are
    /// three reasons to spend one — a shader link, a large allocation, and
    /// letting a large allocation GO.
    pub const COURSES: usize = Self::STANDS + Self::GRAINS;

    /// Updates to let go by before the first course is laid.
    ///
    /// Not a fudge — it is the shape of the runner. Bevy's winit loop runs the
    /// app several times before the browser has drawn anything: the first
    /// update is what creates the window and the surface, so nothing is
    /// rendered off it, and the pipelines every entity spawned so far needs
    /// are all created together in the SECOND update's render pass. Laying a
    /// course during that window puts it in the same frame as the last one,
    /// which is precisely what this file exists to stop — measured, three
    /// shader compiles inside one 10.8 s hole with the courses already split.
    ///
    /// Two, because two is how many it takes: one for the surface, one for the
    /// frame that first draws through it. Getting this wrong costs a shared
    /// frame and nothing else — courses batch, exactly as they used to.
    const WARM_UP: u32 = 2;

    /// How long past the squad taking the field before the page is told the
    /// replay is ready, in seconds of REAL time.
    ///
    /// The kit, the boots and the face are the last materials in the scene,
    /// and the browser stops for about four seconds linking the shader they
    /// need — on the frame AFTER the one that dresses him, because that is
    /// when the render pass first has to draw him. Say "ready" before that and
    /// the overlay comes off directly onto the worst stall of the load, which
    /// is the one moment it was there for.
    ///
    /// A quarter of a second, and measured on the clock rather than in frames
    /// on purpose. Frames are the wrong unit here: Bevy's winit loop can run
    /// several updates inside one browser task, so counting them announced
    /// "ready" three updates and no repaints after the squad appeared — which
    /// is exactly the bug this constant replaced. The clock cannot be fooled
    /// that way: a stall of any length shows up in it, and a load whose
    /// shaders are already cached pays a quarter second and no more.
    const SETTLE: f32 = 0.25;

    /// A run condition: true on the frame this course is due.
    ///
    /// The courses are registered in `Update` in order and chained with
    /// [`Self::pump`] behind them, so exactly one fires per frame.
    pub fn on(course: usize) -> impl Fn(Res<Bringup>) -> bool + Clone {
        move |bringup: Res<Bringup>| bringup.warmed() && bringup.course == course
    }

    /// True while the stadium is still going up. The courses are gated on this
    /// as a group, so a finished bring-up costs one boolean rather than five
    /// run conditions.
    pub fn building(bringup: Res<Bringup>) -> bool {
        bringup.course <= Self::COURSES
    }

    /// **Whether this course raises a bank**: every other one past the
    /// structure, so no bank is ever built beside the previous bank's upload
    /// copy. See [`Self::PER_BANK`].
    ///
    /// One condition rather than a registration per bank. The ladder is the
    /// arithmetic, so a ground with a different number of banks needs nothing
    /// changed here — and there is no list of course numbers to keep in step
    /// with [`Self::COURSES`].
    fn raises_a_bank(course: usize) -> bool {
        course > Self::STRUCTURE
            && course <= Self::STANDS
            && (course - Self::STRUCTURE - 1).is_multiple_of(Self::PER_BANK)
    }

    /// The run condition behind [`Self::raises_a_bank`].
    pub fn raising(bringup: Res<Bringup>) -> bool {
        bringup.warmed() && Self::raises_a_bank(bringup.course)
    }

    /// Whether this course cuts one of the squad's coarser grains.
    fn cuts_a_grain(course: usize) -> bool {
        course > Self::STANDS && course <= Self::COURSES
    }

    /// The run condition behind [`Self::cuts_a_grain`].
    pub fn cutting(bringup: Res<Bringup>) -> bool {
        bringup.warmed() && Self::cuts_a_grain(bringup.course)
    }

    /// What the page was last told, for the census that charges each shader
    /// link to the course whose frame paid for it — see
    /// [`ProgramCensus`](crate::app::perf::ProgramCensus).
    pub fn phase(&self) -> Option<Phase> {
        self.told
    }

    /// Whether the renderer has had time to draw a frame of its own.
    fn warmed(&self) -> bool {
        self.warming >= Self::WARM_UP
    }

    pub fn stadium_built(&self) -> bool {
        self.course > Self::STANDS
    }

    pub fn ready(&self) -> bool {
        self.told == Some(Phase::Ready)
    }

    /// Advances the course and keeps the page's readout current.
    ///
    /// Runs every frame for the life of the app, and does nothing at all once
    /// `ready` has gone out.
    pub fn pump(
        mut bringup: ResMut<Bringup>,
        mut quality: ResMut<Quality>,
        loader: Res<ChunkLoader>,
        config: Res<ViewerConfig>,
        time: Res<Time<Real>>,
        readiness: Res<RenderReadiness>,
        mut exit: MessageWriter<AppExit>,
    ) {
        if readiness.failed() {
            exit.write(AppExit::error());
            return;
        }
        if bringup.told == Some(Phase::Ready) {
            return;
        }
        // Carried onto every phase the page is told about. It is the one
        // decision in this viewer that changes the whole scene and the one
        // nobody can read off the screen, and this is where a device with no
        // console gets to see it — see [`Footprint::probe`].
        let footprint = quality.footprint();

        if !bringup.warmed() {
            bringup.warming += 1;
            bringup.announce(Phase::Starting, footprint);
            return;
        }

        if bringup.course <= Self::COURSES {
            let laid = bringup.course;
            bringup.course += 1;
            bringup.announce(Phase::Building(laid), footprint);
            if bringup.course > Self::COURSES {
                // The shader compiles are behind us; frame times mean
                // something again. See [`Quality::relent`].
                quality.start();
            }
            return;
        }

        if !readiness.stadium() {
            return;
        }

        if readiness.squad() {
            let now = time.elapsed_secs();
            let since = *bringup.settle_at.get_or_insert(now);
            let phase = if now - since >= Self::SETTLE {
                Phase::Ready
            } else {
                Phase::Squad
            };
            bringup.announce(phase, footprint);
            return;
        }

        // A goalless clip recording keeps nothing, and the loader says so by
        // going ready with no chunk to wait for. Nobody will ever be dressed,
        // so waiting for the squad would hold the overlay over an empty pitch
        // for the rest of the session.
        //
        // `?squad=off` is the same situation arrived at deliberately — a
        // bisection knob, see [`ViewerConfig::squad`] — and it has to be named
        // here or the overlay never comes off the one scene somebody is
        // holding a failing phone to look at.
        if loader.nothing_to_play() || config.squad_is_off() {
            bringup.announce(Phase::Ready, footprint);
            return;
        }

        let phase = if loader.ready {
            Phase::Squad
        } else {
            Phase::Recording
        };
        bringup.announce(phase, footprint);
    }

    /// Tells the page, once per phase.
    ///
    /// **Every phase is also a memory reading**, and that is the whole of the
    /// instrument this crate has on a device with no console. A tab killed for
    /// its memory leaves nothing behind, but the phase line and the figures
    /// beside it are on the SCREEN until the reload takes them, so whoever is
    /// holding the phone can read which course the scene died on and what it
    /// was holding when it did. See [`MemoryBill`].
    fn announce(&mut self, phase: Phase, footprint: Footprint) {
        if self.told == Some(phase) {
            return;
        }
        self.told = Some(phase);
        Progress::dispatch(phase, Self::COURSES, footprint);
        // The whole bill once, where the scene has stopped growing and
        // everything in it has been made. Not on every phase: it is eight
        // figures, and eight figures printed nine times is a log nobody reads.
        if phase == Phase::Ready {
            MemoryBill::announce(&MemoryBill::line());
        }
    }
}

/// The one-way channel to the page.
struct Progress;

impl Progress {
    /// The event the match page listens for.
    #[cfg(target_arch = "wasm32")]
    const EVENT: &'static str = "match-viewer-progress";

    #[cfg(target_arch = "wasm32")]
    fn dispatch(phase: Phase, courses: usize, footprint: Footprint) {
        use crate::app::browser::Browser;
        use wasm_bindgen::JsValue;

        let (name, done) = match phase {
            Phase::Starting => ("starting", 0),
            Phase::Building(at) => ("building", at),
            Phase::Recording => ("recording", courses),
            Phase::Squad => ("squad", courses),
            Phase::Ready => ("ready", courses),
        };

        let detail = js_sys::Object::new();
        let set = |key: &str, value: JsValue| {
            let _ = js_sys::Reflect::set(&detail, &JsValue::from_str(key), &value);
        };
        set("phase", JsValue::from_str(name));
        set("done", JsValue::from_f64(done as f64));
        set("total", JsValue::from_f64(courses as f64));
        // **What the viewer is holding, at the moment it says so.** In
        // megabytes, because the page shows this to a person and a person
        // reads megabytes. See [`Bringup::announce`] for why every phase
        // carries it.
        set(
            "footprint",
            JsValue::from_str(match footprint {
                Footprint::Handheld => "handheld",
                Footprint::Roomy => "roomy",
            }),
        );
        set(
            "heap",
            JsValue::from_f64(MemoryBill::mib(MemoryBill::heap()) as f64),
        );
        set(
            "peak",
            JsValue::from_f64(MemoryBill::mib(MemoryBill::peak()) as f64),
        );
        set(
            "assets",
            JsValue::from_f64(MemoryBill::mib(MemoryBill::total()) as f64),
        );

        Browser::dispatch(Self::EVENT, &detail);
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn dispatch(_phase: Phase, _courses: usize, _footprint: Footprint) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    /// **Every bank is raised, and no two on consecutive courses.**
    ///
    /// The whole point of [`Bringup::PER_BANK`] is the gap: a bank built on
    /// the frame after another one is built beside that one's upload copy,
    /// which is the instant that sets the tab's permanent high-water mark on
    /// wasm32. The count and the spacing are the two halves of that, and both
    /// fall out of arithmetic rather than a list of course numbers — so this
    /// is what stops a change to either constant from silently dropping a
    /// stand or putting two back together.
    #[test]
    fn the_banks_go_up_one_at_a_time_with_a_frame_between_them() {
        let raising: Vec<usize> = (1..=Bringup::COURSES)
            .filter(|course| Bringup::raises_a_bank(*course))
            .collect();

        assert_eq!(
            raising.len(),
            Stands::BANKS,
            "{raising:?} does not raise every bank exactly once"
        );
        for pair in raising.windows(2) {
            assert!(
                pair[1] - pair[0] >= Bringup::PER_BANK,
                "banks on courses {} and {} are too close together",
                pair[0],
                pair[1]
            );
        }
        // …and the structure is laid before any of them, so no bank shares a
        // frame with a shader link.
        assert!(raising[0] > Bringup::STRUCTURE);
    }

    /// **Each coarser grain of the squad has a course of its own**, after the
    /// last bank, so no cut shares a frame with a stand going up.
    #[test]
    fn the_squad_is_cut_coarser_after_the_stands_one_grain_a_course() {
        let cutting: Vec<usize> = (1..=Bringup::COURSES + 1)
            .filter(|course| Bringup::cuts_a_grain(*course))
            .collect();
        assert_eq!(cutting.len(), Grain::ALL.len() - 1);
        assert!(
            cutting
                .iter()
                .all(|course| !Bringup::raises_a_bank(*course))
        );
        let last_bank = (1..=Bringup::COURSES)
            .filter(|course| Bringup::raises_a_bank(*course))
            .max()
            .expect("the stands go up");
        assert!(cutting[0] > last_bank);
    }

    /// Nothing is raised once the stadium is up, so a long match cannot walk
    /// off the end of the plan.
    #[test]
    fn no_bank_is_raised_past_the_last_course() {
        assert!(!Bringup::raises_a_bank(Bringup::COURSES + 1));
        assert!(!Bringup::raises_a_bank(0));
    }
}
