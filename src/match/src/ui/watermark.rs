use crate::render::color::Color;
use crate::render::overlay::{Bounds, Overlay, Text as Letter};
use crate::ui::captions::Captions;
use crate::ui::timeline::Timeline;
/// The label in the corner.
pub struct Watermark;

impl Watermark {
    /// Where it sits, and how much of the corner it takes. Square, now that
    /// there is one square thing on it.
    const MARGIN: f32 = 12.0;
    const HEIGHT: f32 = 24.0;
    const CORNER: f32 = 6.0;
    /// Air between the mark and the edge of the plate it sits on.
    const BREATH: f32 = 5.0;

    /// The score plate's own white, at not quite half of it: the score has to
    /// be read, this only has to be there. See
    /// [`Scoreboard::PANEL`](crate::ui::scoreboard::Scoreboard).
    const PANEL: Color = Color::srgba(1.0, 1.0, 1.0, 0.4);

    /// **The mark, as the favicon draws it**: a rounded square in `#0e637f`
    /// with the initials in white. Set as nodes rather than cut as a texture —
    /// it is two rectangles and two letters, and the crate already carries the
    /// face.
    const MARK: f32 = 14.0;
    /// `favicon.svg` rounds a 64 box by 10; this is the same share of a smaller
    /// one. The hoardings round their own copy by it too.
    const MARK_CORNER: f32 = Self::MARK * 10.0 / 64.0;
    const MARK_TEXT: f32 = 7.5;
    const MARK_GROUND: Color = Color::srgb(0.055, 0.388, 0.498);

    pub(super) fn draw(canvas: &mut Overlay) {
        let width = Self::MARK + 2. * Self::BREATH;
        let panel = Bounds::new(
            canvas.size.x - Self::MARGIN - width,
            canvas.size.y - Timeline::BAR_HEIGHT - Self::MARGIN - Self::HEIGHT,
            width,
            Self::HEIGHT,
        );
        canvas.rect(panel, Captions::ink(Self::PANEL), Self::CORNER);
        let mark = panel.inset(Self::BREATH);
        canvas.rect(mark, Captions::ink(Self::MARK_GROUND), Self::MARK_CORNER);
        canvas.label(mark, "OF", Letter::new(Self::MARK_TEXT, [1.; 4]));
    }
}
