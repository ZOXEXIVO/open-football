use crate::render::color::Color;
pub(crate) mod controls;
/// **What the pointer is doing to one of the bar's controls**: resting on it,
/// holding it down, or neither.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Press {
    #[default]
    None,
    Hovered,
    Pressed,
}

/// The transport bar along the bottom of the canvas: play/pause, a scrub track
/// with goal markers, a camera reset and the match clock. It lives inside the
/// viewer rather than in the page so that the recording UI travels with the
/// renderer.
///
/// In debug mode it also carries the match harness's controls — playback speed,
/// a state-label toggle and the ball's engine coordinates.
pub struct Timeline;

impl Timeline {
    /// Read next door as well: [`crate::ui::touch`] lays its controls out clear
    /// of the bar, and cuts this band out of the canvas so that a finger
    /// reaching for the scrub rail does not also swing the camera.
    pub const BAR_HEIGHT: f32 = 44.0;
    const TRACK_HEIGHT: f32 = 8.0;
    /// Height of the invisible band around the rail that actually takes the
    /// clicks. It fills all but a hair of the bar: the strip is furniture
    /// laid over the picture, so the bar is sized to the touch target rather
    /// than the target padded out to fill a bar.
    const TRACK_BAND: f32 = 40.0;
    const KNOB_SIZE: f32 = 13.0;
    /// A goal's pin on the rail, and a chance's. Both stay inside
    /// [`Self::TRACK_BAND`], which is the click target and is not allowed to
    /// grow: anything poking out of it is a thing you can see and cannot hit.
    /// The chance is smaller because it is the lesser event, and that is the
    /// only difference between them that the eye has to hold — the glyph says
    /// the rest.
    const MARKER_SIZE: f32 = 18.0;
    const MARKER_SIZE_CHANCE: f32 = 15.0;
    /// How much of the pin the glyph takes. Short of the edge so the shirt
    /// colour survives as a ring around it — a glyph filling its pin would
    /// leave nothing to say whose moment it was.
    const MARKER_GLYPH: f32 = 0.66;
    /// What the knob grows to while the pointer is over the track. The only
    /// thing that says the rail can be scrubbed at all — everything else in
    /// the bar is a button, and this one is a control you have to notice is
    /// draggable.
    const KNOB_SIZE_HOVER: f32 = 17.0;
    /// The play button. Same height as the chips so the bar keeps one
    /// baseline, wider than any of them so it still reads as the lead control
    /// — it earns that by being the only solid fill on the bar rather than by
    /// being a different shape or size.
    const PLAY_WIDTH: f32 = 44.0;
    const CHIP_HEIGHT: f32 = 22.0;

    /// Progress along the rail.
    const ACCENT: Color = Color::srgb(0.29, 0.68, 0.98);

    /// The play button, flat. Three steps of one green rather than a gradient
    /// and a shadow: the only feedback is the fill getting lighter under the
    /// pointer and darker under a press.
    const GO: Color = Color::srgb(0.15, 0.72, 0.40);
    const GO_HOVER: Color = Color::srgb(0.22, 0.82, 0.48);
    const GO_PRESSED: Color = Color::srgb(0.10, 0.56, 0.31);

    const BAR: Color = Color::srgba(0.035, 0.055, 0.085, 0.88);
    /// The bar's top edge. Without it the strip has no border against a pitch
    /// that is itself dark, and it reads as a smudge rather than as furniture
    /// laid over the picture.
    const HAIRLINE: Color = Color::srgba(1.0, 1.0, 1.0, 0.10);
    const TRACK: Color = Color::srgba(1.0, 1.0, 1.0, 0.13);

    const CHIP: Color = Color::srgba(1.0, 1.0, 1.0, 0.07);
    const CHIP_HOVER: Color = Color::srgba(1.0, 1.0, 1.0, 0.15);
    const CHIP_PRESSED: Color = Color::srgba(1.0, 1.0, 1.0, 0.23);
    const CHIP_EDGE: Color = Color::srgba(1.0, 1.0, 1.0, 0.13);
    const CHIP_EDGE_HOVER: Color = Color::srgba(1.0, 1.0, 1.0, 0.30);
    /// A chip that is holding something on.
    ///
    /// Blue rather than the green it used to be, now that green is the play
    /// button: one bar cannot have a colour that means both "this is the
    /// action" and "this toggle is on". Green is the thing you press, blue is
    /// the state the viewer is in — which is also what the progress along the
    /// rail is.
    const ARMED: Color = Color::srgba(0.20, 0.48, 0.80, 0.80);
    const ARMED_EDGE: Color = Color::srgba(0.46, 0.76, 1.0, 0.75);

    const INK: Color = Color::srgb(0.93, 0.95, 0.98);
    const INK_MUTED: Color = Color::srgb(0.56, 0.63, 0.73);

    /// Stretches of the match with no recording behind them. Flat, dull and
    /// opaque enough to cover the progress fill underneath — the playhead has
    /// not "watched" a gap, it has jumped it.
    const GAP: Color = Color::srgb(0.31, 0.34, 0.39);
}
