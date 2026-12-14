use crate::app::bill::MemoryBill;
use crate::app::quality::Footprint;
use crate::players::body::Grain;
use crate::scene::pitch::Stands;
/// How far through the bring-up the scene is.
pub struct Bringup {
    /// Updates left for the browser to paint the initial progress state.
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

    /// Prepare the coarser squad meshes after the stands.
    const GRAINS: usize = Grain::ALL.len() - 1;

    /// How many frames the bring-up is spread over.
    ///
    /// A course is "a frame the bring-up is allowed to spend", and there are
    /// three reasons to spend one — a shader link, a large allocation, and
    /// letting a large allocation GO.
    pub const COURSES: usize = Self::STANDS + Self::GRAINS;

    /// Let the browser paint the loader before starting the stadium.
    const WARM_UP: u32 = 2;

    /// Keep the loader up until the first visible frame has settled, in seconds.
    const SETTLE: f32 = 0.25;

    /// **Whether this course raises a bank**: every other one past the
    /// structure, so no bank is ever built beside the previous bank's upload
    /// copy. See [`Self::PER_BANK`].
    ///
    /// One condition rather than a registration per bank. The ladder is the
    /// arithmetic, so a ground with a different number of banks needs nothing
    /// changed here — and there is no list of course numbers to keep in step
    /// with [`Self::COURSES`].
    pub(crate) fn raises_a_bank(course: usize) -> bool {
        course > Self::STRUCTURE
            && course <= Self::STANDS
            && (course - Self::STRUCTURE - 1).is_multiple_of(Self::PER_BANK)
    }

    /// Whether this course cuts one of the squad's coarser grains.
    pub(crate) fn cuts_a_grain(course: usize) -> bool {
        course > Self::STANDS && course <= Self::COURSES
    }

    /// Whether the renderer has had time to draw a frame of its own.
    fn warmed(&self) -> bool {
        self.warming >= Self::WARM_UP
    }

    pub fn ready(&self) -> bool {
        self.told == Some(Phase::Ready)
    }

    /// Tells the page, once per phase.
    ///
    /// **Every phase is also a memory reading**, and that is the whole of the
    /// instrument this crate has on a device with no console. A tab killed for
    /// its memory leaves nothing behind, but the phase line and the figures
    /// beside it are on the SCREEN until the reload takes them, so whoever is
    /// holding the phone can read which course the scene died on and what it
    /// was holding when it did. See [`MemoryBill`].
    /// One actual scene task per step. Link polling and the first submitted
    /// frame are deliberately separate from geometry preparation.
    pub(crate) fn next(&mut self, footprint: Footprint) -> Option<usize> {
        if self.course > Self::COURSES {
            return None;
        }
        if !self.warmed() {
            self.warming += 1;
            self.announce(Phase::Starting, footprint);
            return None;
        }
        Some(self.course)
    }

    pub(crate) fn built(&mut self, footprint: Footprint) {
        self.announce(Phase::Building(self.course), footprint);
        self.course += 1;
    }

    pub(crate) fn complete(&self) -> bool {
        self.course > Self::COURSES
    }

    pub(crate) fn presented(
        &mut self,
        now: f32,
        footprint: Footprint,
        loaded: bool,
        exception: bool,
        visible: usize,
    ) {
        if self.ready() || !self.complete() {
            return;
        }
        let phase = self.after_draw(now, loaded, exception, visible);
        self.announce(phase, footprint);
    }
    fn after_draw(&mut self, now: f32, loaded: bool, exception: bool, visible: usize) -> Phase {
        if exception {
            return Phase::Ready;
        }
        if visible == 0 || !loaded {
            self.settle_at = None;
            return if loaded {
                Phase::Squad
            } else {
                Phase::Recording
            };
        }
        let since = *self.settle_at.get_or_insert(now);
        if now - since >= Self::SETTLE {
            Phase::Ready
        } else {
            Phase::Squad
        }
    }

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
        use js_sys::{Object, Reflect};
        use wasm_bindgen::JsValue;

        let (name, done) = match phase {
            Phase::Starting => ("starting", 0),
            Phase::Building(at) => ("building", at),
            Phase::Recording => ("recording", courses),
            Phase::Squad => ("squad", courses),
            Phase::Ready => ("ready", courses),
        };

        let detail = Object::new();
        let set = |key: &str, value: JsValue| {
            let _ = Reflect::set(&detail, &JsValue::from_str(key), &value);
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

    #[test]
    fn only_a_continuously_visible_loaded_squad_can_settle() {
        let mut b = Bringup::default();
        assert!(b.after_draw(1., false, false, 1) == Phase::Recording);
        assert!(b.after_draw(2., true, false, 0) == Phase::Squad);
        assert!(b.after_draw(3., true, false, 1) == Phase::Squad);
        assert!(b.after_draw(3.2, true, false, 0) == Phase::Squad);
        assert!(b.after_draw(4., true, false, 1) == Phase::Squad);
        assert!(b.after_draw(4.249, true, false, 22) == Phase::Squad);
        assert!(b.after_draw(4.25, true, false, 22) == Phase::Ready);
    }

    #[test]
    fn a_completed_draw_without_requested_players_has_no_delay() {
        let mut b = Bringup::default();
        assert!(b.after_draw(0., false, true, 0) == Phase::Ready);
        assert!(b.after_draw(0., true, true, 0) == Phase::Ready);
        assert!(b.settle_at.is_none());
    }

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
