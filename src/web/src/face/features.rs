//! Ears, eyes, brows, nose and mouth — the parts drawn over the lit skin.
//!
//! None of it is outlined. A feature is a stack of soft shapes: the plane
//! that faces the light, the plane that turns from it, the crease where two
//! meet, and the one or two crisp marks a camera would resolve — a lash
//! line, a nostril, the line between the lips, a catchlight.

use super::canvas::{Blur, Canvas, PathBuilder};
use super::color::Rgb;
use super::geometry::{EyeShape, Landmarks};
use super::identity::Identity;
use super::tones::Tones;
use std::f32::consts::TAU;

pub struct Features;

impl Features {
    /// Ears go on before the head so the head overlaps their root.
    ///
    /// Seen from the front an ear is not an oval and not a blade: what
    /// reads is the rolled helix standing clear of the skull, the scapha
    /// groove shadowed just inside it, the antihelix ridge inside that, the
    /// concha in deep shadow against the head, and a small soft lobe. All
    /// of that has to live in the strip that is actually OUTSIDE the head
    /// outline — anything drawn further in is painted over by the head a
    /// moment later, which is how an ear ends up a flat pale plate.
    ///
    /// The two references matter separately. The ear HANGS off the side of
    /// the skull and does not follow the jaw: below the cheekbone the face
    /// narrows away in front of it, which is what lets a lobe stand clear
    /// of the cheek, so the outer edge is measured from the widest the head
    /// gets behind it. The root is measured from the outline at its own
    /// height instead, so it is always tucked under the head and no gap of
    /// background can open between the lobe and the jaw.
    pub fn ears(c: &mut Canvas, l: &Landmarks, t: &Tones) {
        for side in [-1.0f32, 1.0] {
            EarPaint::new(l, t, side).paint(c);
        }
    }

    pub fn eyes(c: &mut Canvas, l: &Landmarks, t: &Tones, id: &Identity, aggr: f32) {
        for (i, (ex, side)) in [(l.eye_l, -1.0f32), (l.eye_r, 1.0)].into_iter().enumerate() {
            EyePaint::new(l, ex, side, i).paint(c, t, id, aggr);
        }
    }

    pub fn brows(
        c: &mut Canvas,
        l: &Landmarks,
        t: &Tones,
        id: &Identity,
        aggr: f32,
        hair_col: Rgb,
    ) {
        let bs = &l.brow_shape;
        let brow_col = hair_col.shade(0.85).desaturate(0.1);
        let brow_lt = brow_col.lift(0.18);
        for (bi, (ex, side)) in [(l.eye_l, -1.0f32), (l.eye_r, 1.0)].into_iter().enumerate() {
            let inner_x = ex - side * (bs.len - 5.0 + aggr * 2.0);
            let outer_x = ex + side * (bs.len + 3.0);
            // No pair of brows sits level: one rides a little higher, and
            // whose it is belongs to the id
            let raise = id.jitter_signed(3, 77) * 0.9 * side;
            let y0 = l.brow + 1.2 + aggr * 2.7 + raise;
            let yc = l.brow - bs.arch * 1.5 * (1.0 - aggr * 0.35) + raise;
            let y1 = l.brow + 0.8 + bs.tilt * 2.4 + raise;
            let peak_x = inner_x + (outer_x - inner_x) * 0.62;
            let along = |u: f32| -> (f32, f32) {
                // Quadratic through head, arch, tail
                let x = inner_x + (outer_x - inner_x) * u;
                let y = (1.0 - u) * (1.0 - u) * y0 + 2.0 * u * (1.0 - u) * yc + u * u * y1;
                (x, y)
            };
            let spine = format!(
                "M{:.1} {:.1} Q{:.1} {:.1} {:.1} {:.1}",
                inner_x, y0, peak_x, yc, outer_x, y1
            );
            // The brow bone's light just above the hair
            let bone = format!(
                "M{:.1} {:.1} Q{:.1} {:.1} {:.1} {:.1}",
                inner_x + side * 2.0,
                y0 - 3.0,
                peak_x,
                yc - 3.2,
                outer_x,
                y1 - 2.4
            );
            c.stroke(
                &bone,
                t.skin_hi,
                2.4,
                0.14 + id.morph.brow_ridge * 0.06,
                Blur::Soft,
            );
            // Mass: thick at the head, thinning to the tail
            let thick = bs.thickness;
            c.stroke(&spine, brow_col, 4.6 * thick, 0.66, Blur::Soft);
            let head = format!(
                "M{:.1} {:.1} Q{:.1} {:.1} {:.1} {:.1}",
                inner_x,
                y0,
                along(0.3).0,
                along(0.3).1 - 0.4,
                along(0.55).0,
                along(0.55).1
            );
            c.stroke(&head, brow_col, 3.2 * thick, 0.72, Blur::Fine);
            // Strands: the head grows upward, the arch outward, the tail
            // down and out, each a short tapered stroke
            let n = bs.strands;
            for k in 0..n {
                let u = k as f32 / (n - 1) as f32;
                let (sx, sy) = along(u);
                let spread = if u < 0.5 { 1.4 } else { 0.9 } * thick;
                let sx = sx + side * (id.jitter(k, bi) - 0.5) * 1.5;
                let sy = sy + (id.jitter(k, bi + 2) - 0.5) * spread * 2.2;
                let angle = if u < 0.30 {
                    -1.15 + u * 1.2
                } else if u < 0.70 {
                    -0.45 + (u - 0.3) * 0.8
                } else {
                    -0.13 + (u - 0.7) * 1.3
                };
                let len = 2.4 + id.jitter(k, bi + 4) * 1.4 - u * 0.6;
                let dx = side * angle.cos() * len;
                let dy = angle.sin() * len;
                let col = if id.jitter(k, bi + 6) > 0.72 {
                    brow_lt
                } else {
                    brow_col
                };
                let op = 0.45 + id.jitter(k, bi + 8) * 0.40;
                let d = format!(
                    "M{sx:.1} {sy:.1} q{:.1} {:.1} {dx:.1} {dy:.1}",
                    dx * 0.4,
                    dy * 0.6 - 0.3
                );
                c.stroke(&d, col, 0.62 * thick, op, Blur::Hair);
            }
        }
        // Glabella: frown lines on a genuinely hard face
        if aggr > 0.5 {
            let gop = (aggr - 0.5) * 0.5 + l.maturity * 0.06;
            for gx in [l.cx - 2.6, l.cx + 2.6] {
                let d =
                    PathBuilder::line((gx, l.brow - 2.5), (gx + (l.cx - gx) * 0.2, l.brow + 4.0));
                c.stroke(&d, t.skin_dk2, 0.9, gop, Blur::Fine);
            }
        }
    }

    pub fn nose(c: &mut Canvas, l: &Landmarks, t: &Tones) {
        let n = &l.nose_shape;
        let x = l.cx;
        let y = l.nose;
        let underside = PathBuilder::smooth_closed(
            &[
                (x - n.tip, y - 1.8),
                (x - n.ball, y - 1.9),
                (x, y - 0.6),
                (x + n.ball, y - 2.0),
                (x + n.tip, y - 2.2),
                (x + n.tip * 0.72, y + 1.6),
                (x, y + 3.1),
                (x - n.tip * 0.72, y + 1.4),
            ],
            0.18,
        );
        c.fill(&underside, t.skin_shadow, 0.48, Blur::Fine);
        for side in [-1.0f32, 1.0] {
            let at = |u: f32, v: f32| (x + side * n.tip * u, y + v);
            let near = side < 0.0;
            let wing = PathBuilder::smooth_open(
                &[at(0.73, -6.4), at(1.02, -3.1), at(0.93, 0.1), at(0.65, 1.4)],
                0.1,
            );
            c.stroke(
                &wing,
                t.skin_shadow,
                1.45,
                if near { 0.43 } else { 0.66 },
                Blur::Hair,
            );
            let rim = PathBuilder::arc(at(0.40, -2.0), at(0.83, -5.3), at(0.92, -1.6));
            c.stroke(
                &rim,
                t.skin_hi,
                1.9,
                if near { 0.58 } else { 0.27 },
                Blur::Fine,
            );
            // A tapered aperture tucked beneath the lit wing, tilted
            // toward the septum and shallowest at its inner end.
            let nx = x + side * n.tip * 0.55;
            let r = side * n.nostril;
            let nostril = format!(
                "M{:.1} {:.1} Q{:.1} {:.1} {:.1} {:.1} Q{:.1} {:.1} {:.1} {:.1}Z",
                nx - r,
                y + 1.1,
                nx + r * 0.28,
                y - 2.65,
                nx + r,
                y - 0.7,
                nx + r * 0.85,
                y + 0.55,
                nx - r,
                y + 1.1
            );
            c.fill(&nostril, t.skin_shadow.shade(0.48), 0.71, Blur::Hair);
        }
        let tip = PathBuilder::arc((x - n.ball, y - 3.2), (x, y + 0.6), (x + n.ball, y - 3.4));
        c.stroke(&tip, t.skin_dk2, 1.2, 0.36, Blur::Fine);
        c.ellipse(x - 0.5, y + 0.8, 1.3, 1.9, t.skin_hi, 0.44, Blur::Fine, 0.0);
    }

    pub fn mouth(c: &mut Canvas, l: &Landmarks, t: &Tones, id: &Identity) {
        MouthPaint::paint(c, l, t, id);
    }
}

struct EarPaint<'a> {
    l: &'a Landmarks,
    t: &'a Tones,
    side: f32,
    anchor: f32,
}

impl<'a> EarPaint<'a> {
    fn new(l: &'a Landmarks, t: &'a Tones, side: f32) -> EarPaint<'a> {
        let mid = (l.ear.top + l.ear.bottom) / 2.0;
        EarPaint {
            l,
            t,
            side,
            anchor: l.half_width_at(mid),
        }
    }

    fn paint(&self, c: &mut Canvas) {
        let outline = self.outline();
        c.fill(&outline, self.base(), 1.0, Blur::Crisp);
        let id = if self.side < 0.0 { "earl" } else { "earr" };
        c.raw(&format!(
            r#"<clipPath id="{id}"><path d="{outline}"/></clipPath>"#
        ));
        c.clip(id);
        self.surface(c);
        self.details(c);
        c.close("g");
    }

    /// `f` is in ear widths out from the head's edge: 0 is the silhouette,
    /// 1 the furthest the helix stands off it.
    fn o(&self, f: f32, y: f32) -> f32 {
        let e = &self.l.ear;
        self.l.cx
            + self.side * (self.l.half_width_at(y).max(self.anchor) + (e.out - 2.4) + e.width * f)
    }

    /// The root, under the head whatever the jaw is doing.
    fn r(&self, f: f32, y: f32) -> f32 {
        self.l.edge_x(y, self.side) + self.side * self.l.ear.width * f
    }

    fn base(&self) -> Rgb {
        // Cartilage is thin: light comes through it, so an ear is redder
        // than the cheek beside it, and a shade darker because none of it
        // faces the key light square on
        self.t.skin.mix(self.t.skin_warm, 0.30).shade(0.93)
    }

    fn outline(&self) -> String {
        let e = &self.l.ear;
        let top = e.top;
        let bottom = e.bottom;
        let mid = (top + bottom) / 2.0;
        let h = (bottom - top) / 2.0;
        PathBuilder::smooth_closed(
            &[
                (self.o(-0.04, top), top),
                (self.o(0.30, top + h * 0.18), top + h * 0.18),
                (self.o(0.56, top + h * 0.46), top + h * 0.46),
                (self.o(0.72, top + h * 0.82), top + h * 0.82),
                (self.o(0.68, mid + h * 0.14), mid + h * 0.14),
                (self.o(0.58, mid + h * 0.46), mid + h * 0.46),
                (self.o(0.44, bottom - h * 0.34), bottom - h * 0.34),
                (self.o(0.42, bottom - h * 0.16), bottom - h * 0.16),
                (self.o(0.20, bottom), bottom),
                (self.r(-0.16, bottom - h * 0.10), bottom - h * 0.10),
                (self.r(-0.34, mid + h * 0.30), mid + h * 0.30),
                (self.r(-0.36, top + h * 0.50), top + h * 0.50),
                (self.r(-0.20, top + 2.0), top + 2.0),
            ],
            0.25,
        )
    }

    fn surface(&self, c: &mut Canvas) {
        let e = &self.l.ear;
        let top = e.top;
        let bottom = e.bottom;
        let mid = (top + bottom) / 2.0;
        let h = (bottom - top) / 2.0;
        let w = e.width;
        let t = self.t;

        // The ear stands in the same light as the head, and this is the
        // one piece of skin the form gradients never reached: without
        // them it reads as a pale plate stuck to the silhouette. Held
        // back from the head's own strength, and laid down before the
        // anatomy so the anatomy still reads through it
        c.rect(0.0, 0.0, 200.0, 250.0, "url(#lat)", 0.55);
        c.rect(0.0, 0.0, 200.0, 250.0, "url(#vert)", 0.45);
        // The concha: the hollow against the head, deepest at the
        // canal. It is the darkest thing on an ear and it is what tells
        // the eye the ear stands off the cheek rather than lying on it
        c.ellipse(
            self.o(0.20, mid),
            mid,
            w * 0.17,
            h * 0.44,
            t.skin_shadow,
            0.46,
            Blur::Fine,
            0.0,
        );
        c.ellipse(
            self.o(0.13, mid + h * 0.08),
            mid + h * 0.08,
            w * 0.10,
            h * 0.22,
            t.skin_shadow,
            0.48,
            Blur::Hair,
            0.0,
        );
        // The antihelix: the ridge between that hollow and the groove,
        // catching a little light along its crest
        let anti = PathBuilder::smooth_open(
            &[
                (self.o(0.18, top + h * 0.62), top + h * 0.62),
                (self.o(0.38, mid - h * 0.12), mid - h * 0.12),
                (self.o(0.40, mid + h * 0.35), mid + h * 0.35),
                (self.o(0.27, mid + h * 0.78), mid + h * 0.78),
            ],
            0.2,
        );
        c.stroke(&anti, t.skin_hi, 1.6, 0.38, Blur::Hair);
        // The scapha: the groove between that ridge and the rolled rim
        let scapha = PathBuilder::smooth_open(
            &[
                (self.o(0.24, top + h * 0.16), top + h * 0.16),
                (self.o(0.50, top + h * 0.52), top + h * 0.52),
                (self.o(0.52, mid + h * 0.06), mid + h * 0.06),
                (self.o(0.42, mid + h * 0.50), mid + h * 0.50),
                (self.o(0.28, bottom - h * 0.40), bottom - h * 0.40),
            ],
            0.2,
        );
        c.stroke(&scapha, t.skin_dk2, 2.0, 0.42, Blur::Hair);
        // The helix: the rolled rim itself, lit down its outside
        let helix = PathBuilder::smooth_open(
            &[
                (self.o(0.15, top + 1.6), top + 1.6),
                (self.o(0.50, top + h * 0.24), top + h * 0.24),
                (self.o(0.64, top + h * 0.70), top + h * 0.70),
                (self.o(0.59, mid + h * 0.16), mid + h * 0.16),
                (self.o(0.47, mid + h * 0.46), mid + h * 0.46),
                (self.o(0.33, bottom - h * 0.34), bottom - h * 0.34),
            ],
            0.2,
        );
        c.stroke(&helix, t.skin_hi, 1.9, 0.52, Blur::Hair);
        c.stroke(&helix, t.skin_spec, 0.7, 0.15, Blur::Hair);
    }

    fn details(&self, c: &mut Canvas) {
        let e = &self.l.ear;
        let top = e.top;
        let bottom = e.bottom;
        let mid = (top + bottom) / 2.0;
        let h = (bottom - top) / 2.0;
        let w = e.width;
        let t = self.t;

        // The tragus, the little flap that closes the canal off in
        // front, and the notch under it
        c.ellipse(
            self.o(0.09, mid - h * 0.04),
            mid - h * 0.04,
            w * 0.08,
            h * 0.16,
            t.skin_dk,
            0.34,
            Blur::Hair,
            0.0,
        );
        // The lobe: small, soft and warm, lit from above
        let ly = bottom - h * 0.26;
        c.ellipse(
            self.o(0.24, ly),
            ly,
            w * 0.20,
            h * 0.26,
            t.skin_warm,
            0.44,
            Blur::Soft,
            0.0,
        );
        c.ellipse(
            self.o(0.26, ly - h * 0.06),
            ly - h * 0.06,
            w * 0.10,
            h * 0.11,
            t.skin_hi,
            0.24,
            Blur::Fine,
            0.0,
        );
        // Where the ear tucks under the temple, and where the rim
        // turns away from the light on its outer edge
        c.ellipse(
            self.o(0.16, top + 2.0),
            top + 2.0,
            w * 0.45,
            3.5,
            t.skin_dk2,
            0.30,
            Blur::Soft,
            0.0,
        );
        let ey = mid - h * 0.2;
        c.ellipse(
            self.o(0.70, ey),
            ey,
            w * 0.12,
            h * 0.72,
            t.skin_dk2,
            0.30,
            Blur::Fine,
            0.0,
        );
    }
}

struct EyePaint {
    ex: f32,
    side: f32,
    rx: f32,
    ry: f32,
    inner: (f32, f32),
    outer: (f32, f32),
    peak_x: f32,
    top: f32,
    low: (f32, f32),
    upper: String,
    almond: String,
    lower_edge: String,
    index: usize,
    ir: f32,
    ey: f32,
    es: EyeShape,
}

impl EyePaint {
    fn new(l: &Landmarks, ex: f32, side: f32, index: usize) -> EyePaint {
        let es = l.eye_shape;
        let ey = l.eye;
        let rx = es.rx;
        let ry = es.ry + side * es.asym;
        let inner = (ex - side * rx, ey + 0.65 + es.tilt * 0.23);
        let outer = (ex + side * rx, ey - es.tilt * 0.85);
        let peak_x = inner.0 + side * 2.0 * rx * es.peak;
        let top = ey - ry;
        let low = (ex + side * rx * 0.14, ey + es.ry * es.bottom);
        let upper = format!(
            "M{:.1} {:.1} C{:.1} {:.1} {:.1} {:.1} {:.1} {:.1} C{:.1} {:.1} {:.1} {:.1} {:.1} {:.1}",
            inner.0,
            inner.1,
            inner.0 + side * rx * 0.30,
            inner.1 - ry * 0.75,
            peak_x - side * rx * 0.35,
            top,
            peak_x,
            top,
            peak_x + side * rx * 0.40,
            top,
            outer.0 - side * rx * 0.22,
            outer.1 - ry * 0.30,
            outer.0,
            outer.1,
        );
        let lower = format!(
            "C{:.1} {:.1} {:.1} {:.1} {:.1} {:.1} C{:.1} {:.1} {:.1} {:.1} {:.1} {:.1}",
            outer.0 - side * rx * 0.28,
            outer.1 + ry * es.bottom * 0.70,
            low.0 + side * rx * 0.38,
            low.1,
            low.0,
            low.1,
            low.0 - side * rx * 0.40,
            low.1,
            inner.0 + side * rx * 0.28,
            inner.1 + ry * es.bottom * 0.45,
            inner.0,
            inner.1,
        );
        let almond = format!("{upper} {lower}Z");
        let lower_edge = format!("M{:.1} {:.1} {lower}", outer.0, outer.1);
        EyePaint {
            ex,
            side,
            rx,
            ry,
            inner,
            outer,
            peak_x,
            top,
            low,
            upper,
            almond,
            lower_edge,
            index,
            ir: es.iris_r,
            ey,
            es,
        }
    }

    fn paint(&self, c: &mut Canvas, t: &Tones, id: &Identity, aggr: f32) {
        self.socket(c, t);
        self.iris(c, t, id, aggr);
        self.lashes(c, t, id);
        self.crease(c, t, id);
    }

    fn socket(&self, c: &mut Canvas, t: &Tones) {
        // Socket floor: the sclera and everything in it
        c.fill_ref(&self.almond, "scg", 1.0, Blur::Crisp);
        c.raw(&format!(
            r#"<clipPath id="ec{}"><path d="{}"/></clipPath>"#,
            self.index, self.almond
        ));
        c.clip(&format!("ec{}", self.index));
        // The sclera is a ball: darker into both corners and under the
        // upper lid, where the lashes throw a shadow
        c.ellipse(
            self.inner.0,
            self.ey + 0.5,
            3.5,
            self.ry * 1.4,
            t.sclera_dk,
            0.45,
            Blur::Fine,
            0.0,
        );
        c.ellipse(
            self.outer.0,
            self.ey,
            3.0,
            self.ry * 1.3,
            t.sclera_dk,
            0.35,
            Blur::Fine,
            0.0,
        );
    }

    fn iris(&self, c: &mut Canvas, t: &Tones, id: &Identity, aggr: f32) {
        // Iris, looking a touch inward like a pair of eyes fixed on the
        // lens
        let ey = self.ey;
        let ix = self.ex - self.side * 0.25;
        let iy = ey - 0.15;
        let ir = self.ir;
        c.circle(ix, iy, ir, t.iris_rim, 1.0, Blur::Crisp);
        c.ellipse_ref(ix, iy, ir - 0.35, ir - 0.35, "irg", 1.0, Blur::Crisp, 0.0);
        // Fibres: radial strands of the stroma, alternating light and
        // dark, no two eyes the same
        for k in 0..8 {
            let a = (k as f32 / 8.0) * TAU + id.jitter(k, 30 + self.index) * 0.4;
            let r0 = self.es.pupil_r + 0.4;
            let r1 = ir - 0.5;
            let d = PathBuilder::line(
                (ix + a.cos() * r0, iy + a.sin() * r0),
                (ix + a.cos() * r1, iy + a.sin() * r1),
            );
            let (col, op) = if k % 2 == 0 {
                (t.iris_hi, 0.22 + id.jitter(k, 40) * 0.2)
            } else {
                (t.iris_dk, 0.20 + id.jitter(k, 41) * 0.2)
            };
            c.stroke(&d, col, 0.33, op * 0.68, Blur::Crisp);
        }
        // Light passing through the iris lights the side opposite the
        // key, the collarette ring round the pupil
        c.ellipse(
            ix + 1.1,
            iy + 1.3,
            ir * 0.55,
            ir * 0.42,
            t.iris_hi,
            0.32,
            Blur::Fine,
            0.0,
        );
        c.circle(ix, iy, self.es.pupil_r + 0.8, t.iris_dk, 0.45, Blur::Fine);
        c.circle(
            ix,
            iy,
            self.es.pupil_r + 0.25,
            Rgb::hex("#0A0806"),
            0.6,
            Blur::Hair,
        );
        c.circle(
            ix,
            iy,
            self.es.pupil_r,
            Rgb::hex("#0A0806"),
            1.0,
            Blur::Crisp,
        );
        // The cast shadow tracks the actual upper lid, inside the same
        // clip as the iris, pupil, whites and reflected light.
        let lid = 1.8 + self.es.lid_extra * 0.45 + id.morph.lid_heavy * 0.7 + aggr * 0.55;
        c.stroke(&self.upper, t.skin_shadow, lid + 1.4, 0.46, Blur::Fine);
        c.stroke(&self.upper, t.iris_rim, lid, 0.33, Blur::Crisp);
        c.ellipse(
            ix - ir * 0.32,
            iy - self.ry * 0.34,
            0.68,
            0.50,
            Rgb::WHITE,
            0.72,
            Blur::Crisp,
            -20.0,
        );
        c.close("g");
    }

    fn lashes(&self, c: &mut Canvas, t: &Tones, id: &Identity) {
        let lash = t.hair_dk.mix(t.skin_shadow, 0.45).shade(0.72);
        // A wedge peaks over the iris and narrows to the two canthi.
        let width = 0.9 + id.morph.lid_heavy * 0.45 + self.es.lid_extra * 0.18;
        let edge = format!(
            "{} Q{:.1} {:.1} {:.1} {:.1} Q{:.1} {:.1} {:.1} {:.1}Z",
            self.upper,
            self.outer.0 - self.side * self.rx * 0.42,
            self.top - width * 1.3,
            self.peak_x,
            self.top - width,
            self.inner.0 + self.side * self.rx * 0.31,
            self.top - width * 0.65,
            self.inner.0,
            self.inner.1,
        );
        c.stroke(&self.upper, lash, 1.5, 0.58, Blur::Hair);
        c.fill(&edge, lash, 0.76, Blur::Crisp);
        // The lower rim is flesh, lit from above, with a much softer edge.
        c.stroke(&self.lower_edge, t.skin_shadow, 1.25, 0.49, Blur::Hair);
        let rim = PathBuilder::arc(
            (self.inner.0 + self.side * 2.4, self.inner.1 + 1.6),
            (self.low.0, self.low.1 + 2.2),
            (self.outer.0 - self.side * 2.0, self.outer.1 + 1.7),
        );
        c.stroke(&rim, t.skin_hi, 1.0, 0.50, Blur::Hair);

        // Crease: the fold above the lid, absent on a monolid, hidden
        // under the hood on a hooded eye
        let crease_y = self.top - 3.3 - self.es.lid_extra * 0.4 - id.morph.lid_heavy * 0.6;
        if self.es.crease > 0.01 {
            let d = format!(
                "M{:.1} {:.1} Q{:.1} {:.1} {:.1} {:.1}",
                self.inner.0 + self.side * 1.0,
                self.inner.1 - 1.0,
                self.peak_x,
                crease_y - 1.2,
                self.outer.0 + self.side * 1.0,
                self.outer.1 - 1.6,
            );
            c.stroke(&d, t.skin_dk2, 1.0, self.es.crease + 0.19, Blur::Hair);
            c.stroke(&d, t.skin_shadow, 1.7, 0.20, Blur::Fine);
        }
    }

    fn crease(&self, c: &mut Canvas, t: &Tones, id: &Identity) {
        if id.eye_st == 1 {
            // Hooded: skin folds over the outer half of the lash line
            let hood = PathBuilder::arc(
                (self.peak_x - self.side * 2.0, self.top - 1.6),
                (self.outer.0 - self.side * 3.0, self.top - 0.6),
                (self.outer.0 + self.side * 1.8, self.outer.1 + 0.4),
            );
            c.stroke(&hood, t.skin, 3.0, 0.90, Blur::Fine);
            c.stroke(&hood, t.skin_dk2, 0.8, 0.30, Blur::Fine);
        }
        if id.eye_st == 3 {
            // Epicanthic fold: skin covers the inner corner
            let fold = PathBuilder::arc(
                (self.inner.0 - self.side * 1.0, self.inner.1 - 2.6),
                (self.inner.0 - self.side * 0.2, self.inner.1 + 0.2),
                (self.inner.0 + self.side * 3.0, self.inner.1 + 1.8),
            );
            c.stroke(&fold, t.skin, 2.0, 0.90, Blur::Fine);
            c.stroke(&fold, t.skin_dk2, 0.6, 0.25, Blur::Hair);
        } else {
            // Tear duct
            c.ellipse(
                self.inner.0 + self.side * 0.6,
                self.inner.1 + 0.3,
                1.1,
                0.8,
                t.canthus,
                0.75,
                Blur::Hair,
                0.0,
            );
            c.circle(
                self.inner.0 + self.side * 0.9,
                self.inner.1 + 0.1,
                0.35,
                Rgb::WHITE,
                0.35,
                Blur::Crisp,
            );
        }
    }
}

struct MouthPaint;

impl MouthPaint {
    fn paint(c: &mut Canvas, l: &Landmarks, t: &Tones, id: &Identity) {
        let x = l.cx;
        let y = l.mouth;
        let m = &l.mouth_shape;
        let w = m.half;
        let yl = y + m.corners[0];
        let yr = y + m.corners[1];
        let (upper, lower) = m.edges(x, y);
        // Lips meet on a shallow, asymmetric wave. Both planes terminate
        // at the same corners, even when the mouth tightens.
        let seam = format!(
            "M{:.1} {yl:.1} Q{:.1} {:.1} {:.1} {:.1} Q{x:.1} {:.1} {:.1} {:.1} Q{:.1} {:.1} {:.1} {yr:.1}",
            x - w,
            x - w * 0.54,
            y + 0.5,
            x - w * 0.19,
            y - 0.25,
            y + m.bow,
            x + w * 0.19,
            y - 0.25,
            x + w * 0.54,
            y + 0.5,
            x + w
        );
        let lower_plane = format!("{seam} {lower}Z");
        let upper_plane = format!("{upper} Q{x:.1} {:.1} {:.1} {yl:.1}Z", y + 0.6, x - w);
        c.fill(&upper_plane, t.lip_dk, 0.90, Blur::Fine);
        c.fill(&upper_plane, t.lip_dk, 0.32, Blur::Crisp);
        c.fill(&lower_plane, t.lip, 0.85, Blur::Hair);
        c.stroke(&upper, t.skin_hi, 0.85, 0.35, Blur::Hair);
        Self::lower(c, l, t, id);
        c.stroke(&seam, t.mouth_line, 1.65, 0.65, Blur::Fine);
        c.stroke(&seam, t.mouth_line, 0.76, 0.88, Blur::Crisp);
        for (side, cy) in [(-1.0, yl), (1.0, yr)] {
            let at = x + side * w;
            c.ellipse(at, cy, 1.65, 1.2, t.skin_shadow, 0.60, Blur::Fine, 0.0);
            let d = PathBuilder::arc((at, cy - 1.2), (at + side, cy), (at + side * 0.5, cy + 2.0));
            c.stroke(&d, t.mouth_line, 0.95, 0.46, Blur::Hair);
        }
    }

    fn lower(c: &mut Canvas, l: &Landmarks, t: &Tones, id: &Identity) {
        let x = l.cx;
        let y = l.mouth;
        let w = l.mouth_shape.half;
        let depth = l.mouth_shape.lower;
        c.ellipse(
            x - 1.5,
            y + depth * 0.55,
            w * 0.56,
            depth * 0.37,
            t.lip_hi,
            0.60,
            Blur::Fine,
            0.0,
        );
        let glint = PathBuilder::arc(
            (x - w * 0.45, y + depth * 0.48),
            (x - 3.0, y + depth * 0.76),
            (x + w * 0.15, y + depth * 0.55),
        );
        c.stroke(&glint, t.skin_spec, 1.0, 0.29, Blur::Hair);
        for k in 0..5 {
            let u = (k as f32 - 2.0) * 0.24;
            let lx = x + u * w + id.jitter_signed(k, 50);
            let d = PathBuilder::line((lx, y + 1.0), (lx + u, y + depth * 0.85));
            c.stroke(&d, t.lip_dk, 0.35, 0.22, Blur::Hair);
        }
        let hollow = PathBuilder::arc(
            (x - w * 0.74, y + depth * 0.77),
            (x, l.sulcus + 1.2),
            (x + w * 0.74, y + depth * 0.77),
        );
        c.stroke(&hollow, t.skin_shadow, 3.2, 0.45, Blur::Soft);
    }
}
