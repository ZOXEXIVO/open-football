//! A thin writer over the SVG string the portrait is built into.
//!
//! The painter lays down hundreds of soft shapes — blurred ellipses and
//! strokes with an opacity — and the whole point of this type is that each of
//! them is one call with the numbers in it, not a `format!` with a template
//! of attributes to get wrong. Every coordinate is written with one decimal:
//! more is invisible and doubles the file.

use std::f32::consts::SQRT_2;
use std::fmt::{Arguments, Display, Write};

use super::color::Rgb;

/// SVG coordinates, stroke widths and opacities use just one, two and
/// three fractional digits respectively. Write them into the destination
/// without running a general float formatter for every point of a curve.
trait SvgWrite {
    fn decimal<const PLACES: usize>(&mut self, value: f32);
    fn point(&mut self, point: (f32, f32));
}

impl SvgWrite for String {
    fn decimal<const PLACES: usize>(&mut self, value: f32) {
        const { assert!(PLACES >= 1 && PLACES <= 3) };
        let scale = const { 10u32.pow(PLACES as u32) };
        // Scaling an f32 by up to 1000 is exact in f64. Rounding just once
        // matches Rust's fixed precision formatting, even around half steps.
        let scaled = (f64::from(value.abs()) * f64::from(scale)).round_ties_even() as u32;
        let whole = scaled / scale;
        if whole >= 1000 || value.is_nan() {
            let _ = write!(self, "{value:.PLACES$}");
            return;
        }
        if value.is_sign_negative() {
            self.push('-');
        }
        let digit = |n: u32| char::from(b'0' + (n % 10) as u8);
        if whole >= 100 {
            self.push(digit(whole / 100));
        }
        if whole >= 10 {
            self.push(digit(whole / 10));
        }
        self.push(digit(whole));
        self.push('.');
        if PLACES == 3 {
            self.push(digit(scaled / 100));
        }
        if PLACES >= 2 {
            self.push(digit(scaled / 10));
        }
        self.push(digit(scaled));
    }

    fn point(&mut self, (x, y): (f32, f32)) {
        self.decimal::<1>(x);
        self.push(' ');
        self.decimal::<1>(y);
    }
}

/// The softness of an edge. `Crisp` means no softening at all, `Hair` is
/// painted as geometry (see [`Feather`]), and the rest are the Gaussian blur
/// filters the defs block declares.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Blur {
    Crisp,
    /// σ 0.6 — takes the vector edge off a line. Not a filter: the shape is
    /// laid down as concentric copies instead, see [`Feather`].
    Hair,
    /// σ 1.2 — a crease, a lash line, a nostril
    Fine,
    /// σ 2.4 — a fold, a small shadow
    Soft,
    /// σ 4.5 — a shading plane
    Broad,
    /// σ 8 — the turn of the whole head
    Vast,
}

impl Blur {
    fn attr(self) -> &'static str {
        match self {
            Blur::Crisp | Blur::Hair => "",
            Blur::Fine => r#" filter="url(#b1)""#,
            Blur::Soft => r#" filter="url(#b2)""#,
            Blur::Broad => r#" filter="url(#b3)""#,
            Blur::Vast => r#" filter="url(#b4)""#,
        }
    }

    /// The defs the attributes above point at. The regions are the whole
    /// page in user space rather than a margin round each element: a margin
    /// is a percentage of the element's own box, and a wide soft stroke on a
    /// nearly flat path has a box a few units tall, so its blur was cut off
    /// in hard bands above and below.
    pub fn defs() -> &'static str {
        r#"<filter id="b1" x="-40" y="-40" width="280" height="330" filterUnits="userSpaceOnUse"><feGaussianBlur stdDeviation="1.2"/></filter><filter id="b2" x="-40" y="-40" width="280" height="330" filterUnits="userSpaceOnUse"><feGaussianBlur stdDeviation="2.4"/></filter><filter id="b3" x="-40" y="-40" width="280" height="330" filterUnits="userSpaceOnUse"><feGaussianBlur stdDeviation="4.5"/></filter><filter id="b4" x="-40" y="-40" width="280" height="330" filterUnits="userSpaceOnUse"><feGaussianBlur stdDeviation="8"/></filter>"#
    }
}

/// How `Blur::Hair` is painted without a filter.
///
/// WebKit draws an SVG that arrived through `<img>` in a document whose
/// device scale is 1 whatever the screen is, and sizes every filter's buffer
/// from that — so on a phone each filtered element is a 1x bitmap stretched
/// threefold. The wider blurs survive that, being soft anyway, but σ0.6 is
/// the fine detail — strands, brows, stubble, lash and lip lines — and it
/// turned to mush while the unfiltered iris beside it stayed sharp. A blur
/// that small can be faked with geometry: the shape is laid down as
/// concentric copies (a step outside the edge, the edge, a step inside it)
/// whose stacked coverages follow the blurred profile at the middle of each
/// band, and geometry is rasterised at whatever scale the screen has.
pub struct Feather;

impl Feather {
    /// The blur being imitated.
    const SIGMA: f32 = 0.6;
    const SCALE: f32 = 1.0 / (Self::SIGMA * SQRT_2);
    /// How far each copy reaches past the one inside it — 1.25σ, so the
    /// outer copy ends about where the true blur has faded to a few percent.
    const STEP: f32 = 0.75;

    /// Gauss error function (Abramowitz–Stegun 7.1.26, error under 2e-7).
    fn erf(x: f32) -> f32 {
        let t = 1.0 / (1.0 + 0.327_591_1 * x.abs());
        let poly = ((((1.061_405_4 * t - 1.453_152) * t + 1.421_413_8) * t - 0.284_496_72) * t
            + 0.254_829_6)
            * t;
        let y = 1.0 - poly * (-x * x).exp();
        if x >= 0.0 { y } else { -y }
    }

    /// Coverage a full-opacity bar of half-width `r` keeps at distance `x`
    /// from its centre line after the blur.
    fn bar(r: f32, x: f32) -> f32 {
        0.5 * (Self::erf((x + r) * Self::SCALE) - Self::erf((x - r) * Self::SCALE))
    }

    /// Coverage the blur leaves along a shape's long axis at its centre —
    /// 1 for a stroke, less for an ellipse the blur can reach across.
    fn across(half_extent: f32) -> f32 {
        Self::erf(half_extent / (Self::SIGMA * SQRT_2))
    }

    /// The opacities of three same-paint strokes straddling a long straight
    /// edge, each half a step wider than the last, that together carry the
    /// blur's tail outside a shape too big to be copied at other sizes.
    /// Painted widest first; the halves inside the shape are hidden by its
    /// fill.
    fn rim(opacity: f32) -> [f32; 3] {
        let spill = |x: f32| 0.5 * (1.0 - Self::erf(x * Self::SCALE)) * opacity;
        let near = spill(Self::STEP * 0.25);
        let mid = spill(Self::STEP * 0.75);
        let far = spill(Self::STEP * 1.25);
        [far, Self::on_top(far, mid), Self::on_top(mid, near)]
    }

    /// The opacities of the outer, edge and inner copies of a shape whose
    /// thinnest half-extent is `r` (a stroke's half-width, an ellipse's minor
    /// radius) and whose blurred coverage along the other axis is `across`.
    /// Painted in that order, the stack reproduces the blurred coverage at
    /// the middle of each band; the inner copy is `None` when the shape is
    /// too thin to have one.
    fn layers(r: f32, across: f32, opacity: f32) -> (f32, f32, Option<f32>) {
        // At the centre the two error functions in bar are exact opposites.
        let peak = across * Self::erf(r * Self::SCALE) * opacity;
        let outer = across * Self::bar(r, r + Self::STEP / 2.0) * opacity;
        if r > Self::STEP + 0.05 {
            let band = across * Self::bar(r, r - Self::STEP / 2.0) * opacity;
            (
                outer,
                Self::on_top(outer, band),
                Some(Self::on_top(band, peak)),
            )
        } else {
            (outer, Self::on_top(outer, peak), None)
        }
    }

    /// The opacity a same-coloured layer needs over coverage `below` to
    /// bring it up to `target`.
    fn on_top(below: f32, target: f32) -> f32 {
        if below >= 0.999 {
            return 0.0;
        }
        ((target - below) / (1.0 - below)).clamp(0.0, 1.0)
    }
}

pub struct Canvas {
    s: String,
}

impl Canvas {
    pub fn new() -> Canvas {
        Canvas {
            // Both frames average about 100 KiB, with a longer tail for
            // portraits with textured hair and beards.
            s: String::with_capacity(128 * 1024),
        }
    }

    pub fn raw(&mut self, text: &str) {
        self.s.push_str(text);
    }

    pub fn formatted(&mut self, args: Arguments<'_>) {
        let _ = self.s.write_fmt(args);
    }

    pub fn finish(self) -> String {
        self.s
    }

    pub fn close(&mut self, tag: &str) {
        self.s.push_str("</");
        self.s.push_str(tag);
        self.s.push('>');
    }

    /// `<g clip-path="url(#id)">` — pair with `close("g")`.
    pub fn clip(&mut self, id: &str) {
        let _ = write!(self.s, r#"<g clip-path="url(#{id})">"#);
    }

    /// A filled ellipse, optionally blurred and rotated about its centre.
    #[allow(clippy::too_many_arguments)]
    pub fn ellipse(
        &mut self,
        cx: f32,
        cy: f32,
        rx: f32,
        ry: f32,
        fill: Rgb,
        opacity: f32,
        soft: Blur,
        rotate: f32,
    ) {
        self.ellipse_paint(cx, cy, rx, ry, fill, opacity, soft, rotate);
    }

    /// A filled ellipse with a gradient or pattern reference as its fill.
    #[allow(clippy::too_many_arguments)]
    pub fn ellipse_ref(
        &mut self,
        cx: f32,
        cy: f32,
        rx: f32,
        ry: f32,
        fill_ref: &str,
        opacity: f32,
        soft: Blur,
        rotate: f32,
    ) {
        let paint = format_args!("url(#{fill_ref})");
        self.ellipse_paint(cx, cy, rx, ry, paint, opacity, soft, rotate);
    }

    pub fn circle(&mut self, cx: f32, cy: f32, r: f32, fill: Rgb, opacity: f32, soft: Blur) {
        self.ellipse(cx, cy, r, r, fill, opacity, soft, 0.0);
    }

    /// A filled path.
    pub fn fill(&mut self, d: &str, fill: Rgb, opacity: f32, soft: Blur) {
        self.fill_paint(d, "", fill, opacity, soft);
    }

    /// A filled path with an even-odd rule (for punched-out holes).
    pub fn fill_evenodd(&mut self, d: &str, fill: Rgb, opacity: f32, soft: Blur) {
        self.fill_paint(d, r#" fill-rule="evenodd""#, fill, opacity, soft);
    }

    /// A filled path whose fill is a gradient/pattern/filter reference.
    pub fn fill_ref(&mut self, d: &str, fill_ref: &str, opacity: f32, soft: Blur) {
        let paint = format_args!("url(#{fill_ref})");
        self.fill_paint(d, "", paint, opacity, soft);
    }

    /// A stroked, unfilled path with round caps.
    pub fn stroke(&mut self, d: &str, color: Rgb, width: f32, opacity: f32, soft: Blur) {
        self.stroke_paint(d, color, width, opacity, soft, r#" stroke-linecap="round""#);
    }

    /// A stroked path where the caps stay square — for hair strands that
    /// should end sharp.
    pub fn stroke_butt(&mut self, d: &str, color: Rgb, width: f32, opacity: f32, soft: Blur) {
        self.stroke_paint(d, color, width, opacity, soft, "");
    }

    /// A rectangle, filled with a colour or a reference.
    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, fill: &str, opacity: f32) {
        let _ = write!(
            self.s,
            r#"<rect x="{x:.1}" y="{y:.1}" width="{w:.1}" height="{h:.1}" fill="{fill}""#
        );
        self.tail(opacity, Blur::Crisp, 0.0, 0.0, 0.0);
    }

    #[allow(clippy::too_many_arguments)]
    fn ellipse_paint(
        &mut self,
        cx: f32,
        cy: f32,
        rx: f32,
        ry: f32,
        paint: impl Display,
        opacity: f32,
        soft: Blur,
        rotate: f32,
    ) {
        if opacity <= 0.002 || rx <= 0.0 || ry <= 0.0 {
            return;
        }
        if soft != Blur::Hair {
            self.ellipse_layer(cx, cy, rx, ry, &paint, opacity, soft, rotate);
            return;
        }
        let (rmin, rmax) = if rx < ry { (rx, ry) } else { (ry, rx) };
        let (outer, edge, inner) = Feather::layers(rmin, Feather::across(rmax), opacity);
        let step = Feather::STEP;
        self.ellipse_layer(
            cx,
            cy,
            rx + step,
            ry + step,
            &paint,
            outer,
            Blur::Crisp,
            rotate,
        );
        self.ellipse_layer(cx, cy, rx, ry, &paint, edge, Blur::Crisp, rotate);
        if let Some(inner) = inner {
            self.ellipse_layer(
                cx,
                cy,
                rx - step,
                ry - step,
                &paint,
                inner,
                Blur::Crisp,
                rotate,
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn ellipse_layer(
        &mut self,
        cx: f32,
        cy: f32,
        rx: f32,
        ry: f32,
        paint: &impl Display,
        opacity: f32,
        soft: Blur,
        rotate: f32,
    ) {
        if opacity <= 0.002 || rx <= 0.0 || ry <= 0.0 {
            return;
        }
        self.s.push_str(r#"<ellipse cx=""#);
        self.s.decimal::<1>(cx);
        self.s.push_str(r#"" cy=""#);
        self.s.decimal::<1>(cy);
        self.s.push_str(r#"" rx=""#);
        self.s.decimal::<1>(rx);
        self.s.push_str(r#"" ry=""#);
        self.s.decimal::<1>(ry);
        let _ = write!(self.s, r#"" fill="{paint}""#);
        self.tail(opacity, soft, rotate, cx, cy);
    }

    /// A path cannot be copied at other sizes the way an ellipse can, so a
    /// `Blur::Hair` fill gets its tail from same-paint strokes straddling
    /// the edge, laid down before the fill covers their inner halves. At an
    /// opacity below 1 the rim just inside the edge ends up a little darker
    /// than the blur would leave it, which nothing paints today.
    fn fill_paint(&mut self, d: &str, rule: &str, paint: impl Display, opacity: f32, soft: Blur) {
        if opacity <= 0.002 {
            return;
        }
        if soft == Blur::Hair {
            let closed = d.ends_with(['Z', 'z']);
            let close = if closed { "" } else { "Z" };
            for (reach, alpha) in [3.0, 2.0, 1.0].into_iter().zip(Feather::rim(opacity)) {
                if alpha <= 0.002 {
                    continue;
                }
                let _ = write!(
                    self.s,
                    r#"<path d="{d}{close}" fill="none" stroke="{paint}" stroke-width=""#,
                );
                self.s.decimal::<2>(reach * Feather::STEP);
                self.s.push_str(r#"" stroke-opacity=""#);
                self.s.decimal::<3>(alpha);
                self.s.push_str(r#"" stroke-linejoin="round"/>"#);
            }
        }
        let _ = write!(self.s, r#"<path d="{d}"{rule} fill="{paint}""#);
        self.tail(opacity, soft, 0.0, 0.0, 0.0);
    }

    fn stroke_paint(
        &mut self,
        d: &str,
        color: Rgb,
        width: f32,
        opacity: f32,
        soft: Blur,
        cap: &str,
    ) {
        if opacity <= 0.002 || width <= 0.0 {
            return;
        }
        // The path and colour are identical for all feather layers. Keep
        // the first copy in the output and only vary its width and opacity.
        let start = self.s.len();
        self.s.push_str(r#"<path d=""#);
        self.s.push_str(d);
        self.s.push_str(r#"" fill="none" stroke=""#);
        let _ = color.write_css(&mut self.s);
        self.s.push_str(r#"" stroke-width=""#);
        if soft != Blur::Hair {
            self.stroke_end(width, opacity, soft, cap);
            return;
        }
        let end = self.s.len();
        let (outer, edge, inner) = Feather::layers(width / 2.0, 1.0, opacity);
        let step = 2.0 * Feather::STEP;
        for (w, alpha) in [
            (width + step, outer),
            (width, edge),
            (width - step, inner.unwrap_or_default()),
        ] {
            if alpha <= 0.002 || w <= 0.0 {
                continue;
            }
            if self.s.len() > end {
                self.s.extend_from_within(start..end);
            }
            self.stroke_end(w, alpha, Blur::Crisp, cap);
        }
        if self.s.len() == end {
            self.s.truncate(start);
        }
    }

    fn stroke_end(&mut self, width: f32, opacity: f32, soft: Blur, cap: &str) {
        self.s.decimal::<2>(width);
        self.s.push('"');
        self.s.push_str(cap);
        self.tail(opacity, soft, 0.0, 0.0, 0.0);
    }

    fn tail(&mut self, opacity: f32, soft: Blur, rotate: f32, cx: f32, cy: f32) {
        if opacity < 0.999 {
            self.s.push_str(r#" opacity=""#);
            self.s.decimal::<3>(opacity);
            self.s.push('"');
        }
        self.s.push_str(soft.attr());
        if rotate.abs() > 0.01 {
            self.s.push_str(r#" transform="rotate("#);
            self.s.decimal::<1>(rotate);
            self.s.push(' ');
            self.s.point((cx, cy));
            self.s.push_str(r#")""#);
        }
        self.s.push_str("/>");
    }
}

impl Default for Canvas {
    fn default() -> Self {
        Canvas::new()
    }
}

/// The painter thinks in points, the SVG wants text. A run of short paths
/// (e.g. all the strands of a brow) can share one buffer.
pub struct PathBuilder {
    d: String,
}

impl PathBuilder {
    pub fn new() -> Self {
        Self {
            d: String::with_capacity(96),
        }
    }

    pub fn at(a: (f32, f32)) -> Self {
        let mut path = Self::new();
        path.start(a);
        path
    }

    pub fn finish(self) -> String {
        self.d
    }

    pub fn closed(mut self) -> String {
        self.d.push('Z');
        self.d
    }

    fn start(&mut self, a: (f32, f32)) {
        self.d.clear();
        self.d.push('M');
        self.d.point(a);
    }

    /// An empty path builds a continuation, e.g. the lower half of an eye.
    pub fn cubic(&mut self, c1: (f32, f32), c2: (f32, f32), end: (f32, f32)) {
        if !self.d.is_empty() {
            self.d.push(' ');
        }
        self.d.push('C');
        self.d.point(c1);
        self.d.push(' ');
        self.d.point(c2);
        self.d.push(' ');
        self.d.point(end);
    }

    pub fn quad(&mut self, control: (f32, f32), end: (f32, f32)) {
        self.d.push_str(" Q");
        self.d.point(control);
        self.d.push(' ');
        self.d.point(end);
    }

    /// A closed, C1-smooth curve through `pts` (Catmull-Rom converted to
    /// cubic Béziers). `tension` 0 is the classic rounded fit; toward 1 the
    /// curve hugs the polygon. This is how every organic silhouette here is
    /// made — the head, the neck, the hair — so a morph is a matter of moving
    /// points, never of re-deriving control handles by hand.
    pub fn smooth_closed(pts: &[(f32, f32)], tension: f32) -> String {
        if pts.len() < 3 {
            return String::new();
        }
        Self::smooth(pts, tension, pts[pts.len() - 1], &pts[..2]).closed()
    }

    /// An open C1-smooth curve through `pts`.
    pub fn smooth_open(pts: &[(f32, f32)], tension: f32) -> String {
        if pts.len() < 2 {
            return String::new();
        }
        Self::smooth(pts, tension, pts[0], &pts[pts.len() - 1..]).finish()
    }

    /// Slide a four-point window through the curve. Open paths repeat
    /// the endpoints and closed paths wrap once across the join.
    fn smooth(pts: &[(f32, f32)], tension: f32, mut p0: (f32, f32), tail: &[(f32, f32)]) -> Self {
        let k = (1.0 - tension) / 6.0;
        let mut path = Self {
            d: String::with_capacity(pts.len() * 40),
        };
        let (mut p1, mut p2) = (pts[0], pts[1]);
        path.start(p1);
        for &p3 in pts[2..].iter().chain(tail) {
            let c1 = (p1.0 + (p2.0 - p0.0) * k, p1.1 + (p2.1 - p0.1) * k);
            let c2 = (p2.0 - (p3.0 - p1.0) * k, p2.1 - (p3.1 - p1.1) * k);
            path.cubic(c1, c2, p2);
            (p0, p1, p2) = (p1, p2, p3);
        }
        path
    }

    /// A quadratic arc from `a` to `b` bowing through control `c`.
    pub fn arc(a: (f32, f32), c: (f32, f32), b: (f32, f32)) -> String {
        let mut path = Self::at(a);
        path.quad(c, b);
        path.d
    }

    /// Like `arc`, with the control point and end relative to the start.
    pub fn relative_arc(&mut self, a: (f32, f32), c: (f32, f32), b: (f32, f32)) -> &str {
        self.start(a);
        self.d.push_str(" q");
        self.d.point(c);
        self.d.push(' ');
        self.d.point(b);
        &self.d
    }

    /// Two relative line segments and a closing edge.
    pub fn relative_triangle(&mut self, a: (f32, f32), ab: (f32, f32), bc: (f32, f32)) -> &str {
        self.start(a);
        self.d.push_str(" l");
        self.d.point(ab);
        self.d.push_str(" l");
        self.d.point(bc);
        self.d.push('Z');
        &self.d
    }

    /// A straight segment.
    pub fn line(a: (f32, f32), b: (f32, f32)) -> String {
        let mut path = Self::new();
        path.segment(a, b);
        path.d
    }

    pub fn segment(&mut self, a: (f32, f32), b: (f32, f32)) -> &str {
        self.start(a);
        self.d.push_str(" L");
        self.d.point(b);
        &self.d
    }

    /// Mirrors a point list across `cx`, reversed so a right-side outline
    /// continues into its left-side twin.
    pub fn mirrored(cx: f32, right: &[(f32, f32)]) -> Vec<(f32, f32)> {
        right
            .iter()
            .rev()
            .map(|(x, y)| (2.0 * cx - x, *y))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn svg_numbers_match_fixed_precision_even_at_rounding_boundaries() {
        let mut text = String::new();
        let special = [
            -0.0,
            0.0,
            0.25,
            0.75,
            0.125,
            0.375,
            0.0625,
            0.1875,
            9.9999,
            99.9999,
            999.9999,
            1234.5,
            f32::MAX,
            f32::INFINITY,
            f32::NAN,
        ];
        let coordinates = (-400..=2800).map(|i| (i as f32 + 0.5) / 10.0);
        let widths = (0..=1000).map(|i| (i as f32 + 0.5) / 100.0);
        let opacities = (0..=1000).map(|i| (i as f32 + 0.5) / 1000.0);
        for value in special
            .into_iter()
            .chain(coordinates)
            .chain(widths)
            .chain(opacities)
        {
            for v in [value.next_down(), value, value.next_up(), -value] {
                text.clear();
                text.decimal::<1>(v);
                text.push(' ');
                text.decimal::<2>(v);
                text.push(' ');
                text.decimal::<3>(v);
                assert_eq!(text, format!("{v:.1} {v:.2} {v:.3}"), "{v:?}");
            }
        }
    }

    #[test]
    fn feathered_strokes_repeat_only_visible_layers() {
        let mut canvas = Canvas::new();
        let mut expected = String::new();
        let d = "M18.5 9.0 q0.4 -0.6 1.1 -0.3";
        let color = Rgb::new(0.5, 171.2, 255.0);
        for width in [0.01, 0.35, 1.6, 2.3, 5.0] {
            for opacity in [0.0021, 0.01, 0.2, 1.0] {
                canvas.stroke(d, color, width, opacity, Blur::Hair);
                let (outer, edge, inner) = Feather::layers(width / 2.0, 1.0, opacity);
                let layers = [
                    (width + 1.5, Some(outer)),
                    (width, Some(edge)),
                    (width - 1.5, inner),
                ];
                for (w, alpha) in layers {
                    let Some(alpha) = alpha.filter(|&a| a > 0.002) else {
                        continue;
                    };
                    let _ = write!(
                        expected,
                        r##"<path d="{d}" fill="none" stroke="#01ABFF" stroke-width="{w:.2}" stroke-linecap="round""##
                    );
                    if alpha < 0.999 {
                        let _ = write!(expected, r#" opacity="{alpha:.3}""#);
                    }
                    expected.push_str("/>");
                }
            }
        }
        assert_eq!(canvas.finish(), expected);
    }
}
