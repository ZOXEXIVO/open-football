use crate::recording::loader::Recording;
#[cfg(test)]
use crate::recording::playback::RecordedSpans;

pub struct PreRoll;

impl PreRoll {
    /// Match time re-run behind a cut: long enough for a man sprinting away
    /// from the ball, whom the seek turned to face it, to come round onto his
    /// run at the pivot rate. A second left one cut in twenty more than twenty
    /// degrees out.
    pub(super) const LEAD_MS: f64 = 1500.0;
    /// A frame at 60 fps, the step playing through takes. Coarser steps were
    /// tried for the early part and arrived ten degrees out: what playing
    /// through reaches depends on the instants it read the recording at.
    const STEP_MS: f64 = 1000.0 / 60.0;

    pub(super) fn run(
        recording: &mut Recording,
        lineup: bool,
        mut sample: impl FnMut(&mut Recording),
    ) {
        if !recording.playback.seeked || lineup {
            return;
        }
        let landing = recording.playback.time_ms;
        let advanced = recording.playback.advanced_ms;
        let from = (landing - PreRoll::LEAD_MS).max(recording.spans.start_of(landing));
        if from >= landing {
            return;
        }
        PreRoll::steps(from, landing, |at, elapsed, seeked| {
            recording.playback.time_ms = at;
            recording.playback.advanced_ms = elapsed;
            recording.playback.seeked = seeked;
            sample(recording);
        });
        recording.playback.time_ms = landing;
        recording.playback.advanced_ms = advanced;
        recording.playback.seeked = true;
    }

    fn steps(from: f64, landing: f64, mut show: impl FnMut(f64, f64, bool)) {
        show(from, 0.0, true);
        // Counted rather than stepped until it arrives, which can leave a
        // sliver of a step at the end that costs a whole frame to run.
        let frames = ((landing - from) / Self::STEP_MS - 1e-9).ceil() as u32;
        let mut at = from;
        for frame in 1..=frames {
            let next = (from + f64::from(frame) * Self::STEP_MS).min(landing);
            show(next, next - at, false);
            at = next;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::broadcast::lineup::Lineup;
    use crate::recording::playback::Playback;

    fn rolled(
        spans: RecordedSpans,
        lineup: Lineup,
        seeked: bool,
    ) -> (Vec<(f64, f64, bool)>, Playback) {
        let mut replay = Recording::new(Playback::new(100_000.0));
        replay.playback.time_ms = 10_000.;
        replay.playback.seeked = seeked;
        replay.spans = spans;
        let mut samples = Vec::new();
        PreRoll::run(&mut replay, lineup.on(), |recording| {
            let frame = &recording.playback;
            samples.push((frame.time_ms, frame.advanced_ms, frame.seeked));
        });
        (samples, replay.playback)
    }

    fn clip(start: f64) -> RecordedSpans {
        let mut spans = RecordedSpans::default();
        spans.set(vec![(start, 20_000.0)]);
        spans
    }

    #[test]
    fn a_cut_is_played_up_to_from_a_second_and_a_half_behind() {
        let result = rolled(RecordedSpans::default(), Lineup::default(), true);
        let shown = &result.0;
        assert_eq!(shown[0], (8_500.0, 0.0, true), "it starts with a seek");
        assert_eq!(shown.len(), 91, "a second and a half of frames");
        for pair in shown.windows(2) {
            let ((was, _, _), (at, step, seeked)) = (pair[0], pair[1]);
            assert!(
                !seeked && (step - PreRoll::STEP_MS).abs() < 1e-9 && (at - was - step).abs() < 1e-9
            );
        }
        assert_eq!(shown[90].0, 10_000.0, "it lands where the seek did");
        let playback = &result.1;
        assert!(playback.seeked && playback.time_ms == 10_000.0 && playback.advanced_ms == 0.0);
    }

    #[test]
    fn a_clip_edge_bounds_it() {
        let result = rolled(clip(9_600.0), Lineup::default(), true);
        let shown = &result.0;
        assert_eq!(shown[0], (9_600.0, 0.0, true));
        assert_eq!(shown.last().unwrap().0, 10_000.0);
    }

    #[test]
    fn a_cut_to_the_start_of_a_clip_has_nothing_to_play() {
        let result = rolled(clip(10_000.0), Lineup::default(), true);
        assert!(result.0.is_empty());
    }

    #[test]
    fn an_ordinary_frame_and_the_line_up_are_left_alone() {
        let playing = rolled(RecordedSpans::default(), Lineup::default(), false);
        assert!(playing.0.is_empty());
        let walking_out = rolled(RecordedSpans::default(), Lineup::walking_out(), true);
        assert!(walking_out.0.is_empty());
    }
}
