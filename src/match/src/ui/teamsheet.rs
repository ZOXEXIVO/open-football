use crate::render::color::Color;
use crate::render::overlay::{Align, Bounds, Overlay, Text as Letter};
use crate::ui::captions::{Captions, Person, Side};
use crate::ui::plate::Plate;
use crate::ui::timeline::Timeline;
use glam::Vec2;
/// The card the walk-out is watched over.
pub struct TeamSheet;

impl TeamSheet {
    const SCRIM: Color = Color::srgba(0.025, 0.035, 0.050, 0.30);
    const PANEL: Color = Color::srgb(0.99, 0.99, 0.985);
    const BENCH: Color = Color::srgb(0.945, 0.952, 0.958);
    const INK: Color = Plate::INK;
    const MUTED: Color = Color::srgb(0.39, 0.43, 0.47);
    const RULE: Color = Color::srgba(0.10, 0.15, 0.20, 0.075);

    const PANEL_WIDTH: f32 = 760.0;
    const GUTTER: f32 = 18.0;

    /// **Set to be read at a glance**, with the panel sized to match so the
    /// names keep their room.
    ///
    /// A size up from the other two cards, and deliberately. Those are read at
    /// leisure: the score plate sits still in the corner all match and the
    /// full-time card comes up on a stopped picture. This one is over a camera
    /// flying at the line and it is gone inside fifteen seconds, so it has to
    /// be taken in rather than studied — which is a bigger face, not a longer
    /// read.
    const CLUB: f32 = 19.0;
    const NAME: f32 = 15.0;
    const NUMBER: f32 = 19.0;
    /// Room for two figures, because shirt numbers run past ninety.
    const NUMBERS: f32 = 28.0;
    const LABEL: f32 = 10.6;

    /// The most substitutes listed under one side.
    ///
    /// A bench is seven in most competitions and nine in some, and a document
    /// is free to carry more — but the card is centred over a moving camera
    /// with nowhere to scroll, so it stops at the deepest bench a competition
    /// actually names. Eleven starters and nine substitutes stand about 610 px
    /// tall, with the substitutes in two columns: that and [`Self::PANEL_WIDTH`]
    /// are the card's full size, and [`Self::fit_frame`] is what gets it into a
    /// picture smaller than that.
    const MOST_SUBS: usize = 9;

    /// Builds the card, hidden, at startup.
    ///
    /// Everything on it is known before the first frame — a team sheet is the
    /// one thing about a match that is settled before it starts — so this is
    /// built once and never touched again, the same rule the full-time card
    /// keeps.
    fn height(side: &Side) -> f32 {
        let starters = side.people.iter().filter(|p| p.starter).count();
        let subs = (side.people.len() - starters).min(Self::MOST_SUBS);
        let bench = if subs == 0 {
            0.
        } else {
            32. + 32. * subs.div_ceil(2) as f32
        };
        74. + 32. * starters as f32 + bench
    }

    pub(super) fn draw(canvas: &mut Overlay, captions: &Captions) {
        let height = Self::height(&captions.sides[0]).max(Self::height(&captions.sides[1]));
        let size = Vec2::new(Self::PANEL_WIDTH, height);
        let k = Self::factor(size, canvas.size);
        if k <= 0. {
            return;
        }
        let start = (canvas.size - Vec2::Y * Timeline::BAR_HEIGHT - size * k) * 0.5;
        let width = (Self::PANEL_WIDTH - 12.) * 0.5;
        canvas.rect(
            Bounds::new(0., 0., canvas.size.x, canvas.size.y),
            Captions::ink(Self::SCRIM),
            0.,
        );
        for (i, side) in captions.sides.iter().enumerate() {
            let left = start.x + i as f32 * (width + 12.) * k;
            let area = |x: f32, y: f32, w: f32, h: f32| {
                Bounds::new(left + x * k, start.y + y * k, w * k, h * k)
            };
            let format =
                |size, color| Letter::new(size * k, Captions::ink(color)).align(Align::Left);
            let card = area(0., 0., width, height);
            for j in 0..12 {
                let spread = j as f32 * k;
                canvas.rect(
                    Bounds {
                        y: card.y + 10. * k,
                        ..card
                    }
                    .inset(-spread),
                    [0., 0., 0., 0.02],
                    6. * k + spread,
                );
            }
            canvas.rect(card, Captions::ink(Self::PANEL), 6. * k);
            canvas.rect(area(0., 0., width, 58.), Captions::ink(side.shirt), 6. * k);
            canvas.rect(area(0., 50., width, 8.), Captions::ink(side.shirt), 0.);
            canvas.rect(
                area(0., 56., width, 2.),
                Captions::ink(side.ink.with_alpha(0.25)),
                0.,
            );
            canvas.fit(
                area(18., 0., width - 36., 56.),
                &side.club,
                format(Self::CLUB, side.ink),
            );
            let mut y = 66.;
            for player in side.people.iter().filter(|p| p.starter) {
                Self::row(canvas, area(0., y, width, 32.), k, player);
                y += 32.;
            }
            let subs = side
                .people
                .iter()
                .filter(|p| !p.starter)
                .take(Self::MOST_SUBS);
            let count = subs.clone().count();
            if count == 0 {
                continue;
            }
            y += 4.;
            canvas.rect(
                area(0., y, width, 28. + 32. * count.div_ceil(2) as f32),
                Captions::ink(Self::BENCH),
                0.,
            );
            canvas.rect(area(0., y, width, 1.), Captions::ink(Self::RULE), 0.);
            canvas.fit(
                area(18., y, width - 36., 28.),
                &captions.bench,
                format(Self::LABEL, Self::MUTED),
            );
            y += 28.;
            let column = (width - 12.) * 0.5;
            for (j, player) in subs.enumerate() {
                let bounds = area(
                    6. + (j % 2) as f32 * column,
                    y + (j / 2) as f32 * 32.,
                    column,
                    32.,
                );
                Self::row(canvas, bounds, k, player);
            }
        }
    }

    fn row(canvas: &mut Overlay, b: Bounds, k: f32, player: &Person) {
        let (pad, number, gap, size, digits) = if player.starter {
            (18., Self::NUMBERS, 12., Self::NAME, Self::NUMBER)
        } else {
            (6., 22., 6., 11.5, 14.)
        };
        let num = Bounds::new(b.x + pad * k, b.y, number * k, b.h - k);
        canvas.fit(
            num,
            &player.number,
            Letter::new(digits * k, Captions::ink(Self::MUTED)),
        );
        let x = num.x + num.w + gap * k;
        let w = b.x + b.w - x - pad * k;
        let first = !player.first.trim().is_empty();
        let y = b.y + (b.h - k - size * k * 1.2 - if first { 10.8 * k } else { 0. }) * 0.5;
        if first {
            canvas.fit(
                Bounds::new(x, y, w, 10.8 * k),
                &player.first,
                Letter::new(9. * k, Captions::ink(Self::MUTED)).align(Align::Left),
            );
        }
        let last = Bounds::new(x, if first { y + 10.8 * k } else { y }, w, size * 1.2 * k);
        canvas.fit(
            last,
            &player.last,
            Letter::new(size * k, Captions::ink(Self::INK)).align(Align::Left),
        );
        canvas.rect(
            Bounds::new(b.x, b.y + b.h - k, b.w, k),
            Captions::ink(Self::RULE),
            0.,
        );
    }

    /// How much of its full size the card is drawn at on a canvas this big.
    ///
    /// Zero before the first layout and zero on a canvas with no room under the
    /// bar: nothing is drawn, which is the honest answer to how much of it fits.
    fn factor(full: Vec2, canvas: Vec2) -> f32 {
        if full.cmple(Vec2::ZERO).any() {
            return 0.0;
        }
        let frame = Vec2::new(
            canvas.x - 2.0 * Self::GUTTER,
            canvas.y - Timeline::BAR_HEIGHT - 2.0 * Self::GUTTER,
        );
        (frame / full).min_element().clamp(0.0, 1.0)
    }
}

/// The card's one measurement that is arithmetic rather than layout, asked
/// without a screen to draw on.
#[cfg(test)]
mod tests {
    use super::*;

    /// The full size the card is built at: two panels of eleven and nine, the
    /// deepest sheet a competition names. The height is what those rows add up
    /// to — a banner, eleven men, a bench heading and five paired rows.
    const FULL: Vec2 = Vec2::new(TeamSheet::PANEL_WIDTH, 618.0);

    #[test]
    fn full_size_on_a_frame_that_holds_it() {
        assert_eq!(TeamSheet::factor(FULL, Vec2::new(1280.0, 720.0)), 1.0);
    }

    /// A phone in portrait: the page gives the replay a 16:9 strip the width of
    /// the screen, which is a quarter of the height the card is drawn at. It is
    /// the height that binds, and what comes back has to leave the transport
    /// bar showing.
    #[test]
    fn a_phone_gets_the_whole_card_inside_the_picture() {
        let canvas = Vec2::new(366.0, 206.0);
        let drawn = FULL * TeamSheet::factor(FULL, canvas);

        assert!(drawn.x <= canvas.x - 2.0 * TeamSheet::GUTTER);
        assert!(drawn.y <= canvas.y - Timeline::BAR_HEIGHT - 2.0 * TeamSheet::GUTTER);
    }

    /// One factor for both axes, or the names come out stretched.
    #[test]
    fn the_tighter_axis_sets_it() {
        let canvas = Vec2::new(900.0, 500.0);
        let fit = TeamSheet::factor(FULL, canvas);

        let across = (canvas.x - 2.0 * TeamSheet::GUTTER) / FULL.x;
        let down = (canvas.y - Timeline::BAR_HEIGHT - 2.0 * TeamSheet::GUTTER) / FULL.y;
        assert!(down < across);
        assert_eq!(fit, down);
    }

    /// Nothing to scale yet, and nothing to scale into.
    #[test]
    fn no_card_and_no_room_both_draw_nothing() {
        assert_eq!(TeamSheet::factor(Vec2::ZERO, Vec2::new(1280.0, 720.0)), 0.0);
        assert_eq!(TeamSheet::factor(FULL, Vec2::new(320.0, 60.0)), 0.0);
    }
}
