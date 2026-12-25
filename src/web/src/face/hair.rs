//! Scalp hair.
//!
//! A haircut is a cap that follows the skull — the same outline the head is
//! drawn with, pushed out by however much volume the style has — with a
//! front edge shaped by the man's hairline. Inside the cap the mass is not
//! a flat fill: it darkens at the roots and under the crown, carries one
//! soft band of sheen where the key light crosses it, and is drawn over
//! with strands that run the way the style combs. The edge of every cap is
//! displaced by noise, and wisps cross the hairline onto the forehead, so
//! nowhere does hair meet skin along a vector curve.

use super::canvas::{Blur, Canvas, PathBuilder};
use super::color::Rgb;
use super::geometry::Landmarks;
use super::identity::{HairStyle, Hairline, Identity};
use super::tones::Tones;
use std::f32::consts::TAU;

/// How a style combs: the direction its strands run.
#[derive(Clone, Copy)]
enum Comb {
    /// Up and a little back, short — a crop, a fade top
    Up,
    /// From the part outward across the crown
    Part,
    /// From the hairline straight back over the crown
    Back,
    /// Small arcs every which way
    Curl,
    /// Down the sides, back over the top
    Down,
    /// Rows converging toward the nape
    Rows,
}

struct Cap {
    /// Lift above the crown, and volume out from the sides
    top: f32,
    side: f32,
    /// Where the crown's high point sits, off centre
    peak_dx: f32,
    comb: Comb,
    /// Strand count
    strands: usize,
}

/// One contour for the scalp boundary, the roots and their shadow.
struct Roots {
    points: Vec<(f32, f32)>,
    curve: String,
}

pub struct Hair;

impl Hair {
    /// Whatever hangs behind the head — painted before the neck.
    pub fn back(c: &mut Canvas, l: &Landmarks, t: &Tones, id: &Identity) {
        if id.hair != HairStyle::Long {
            return;
        }
        let col = t.hair_greyed(id.age.grey);
        let s = &l.skull;
        let cx = l.cx;
        let w = s.parietal + 4.0;
        let d = PathBuilder::smooth_closed(
            &[
                (cx, s.crown - 8.0),
                (cx + w * 0.7, s.crown - 3.0),
                (cx + w, s.parietal_y + 6.0),
                (cx + w + 2.0, s.sub_y + 14.0),
                (cx + w - 1.0, s.chin + 4.0),
                (cx + w * 0.6, s.chin + 10.0),
                (cx, s.chin + 12.0),
                (cx - w * 0.6, s.chin + 10.0),
                (cx - w + 1.0, s.chin + 4.0),
                (cx - w - 2.0, s.sub_y + 14.0),
                (cx - w, s.parietal_y + 6.0),
                (cx - w * 0.7, s.crown - 3.0),
            ],
            0.1,
        );
        c.raw(r#"<g filter="url(#htx)">"#);
        c.fill(&d, col.shade(0.75), 1.0, Blur::Crisp);
        // Falling strands
        for k in 0..26 {
            let u = id.jitter_signed(k, 60);
            let x0 = cx + u * w * 0.95;
            let y0 = s.temple_y + id.jitter(k, 61) * 40.0;
            let y1 = y0 + 40.0 + id.jitter(k, 62) * 40.0;
            let d = PathBuilder::arc(
                (x0, y0),
                (x0 + u * 3.0, (y0 + y1) / 2.0),
                (x0 + u * 5.0, y1),
            );
            let (colr, op) = if k % 3 == 0 {
                (col.lift(0.18), 0.30)
            } else {
                (col.shade(0.5), 0.35)
            };
            c.stroke(&d, colr, 0.8 + id.jitter(k, 63) * 0.6, op, Blur::Hair);
        }
        c.raw("</g>");
        // In shadow where it passes behind the jaw and neck
        c.ellipse(
            cx,
            s.chin + 4.0,
            w * 0.9,
            22.0,
            Rgb::BLACK,
            0.35,
            Blur::Broad,
            0.0,
        );
    }

    /// The cut, painted last so it overlaps forehead, temples and ears.
    pub fn scalp(c: &mut Canvas, l: &Landmarks, t: &Tones, id: &Identity) {
        let col = t.hair_greyed(id.age.grey);
        let hi = col.lift(0.15).toward("#C9A574", 0.06);
        let dk = col.shade(0.55);
        let sheen = col.lift(0.42).toward("#A8B8C8", 0.18);

        let points = Self::hairline_pts(l, id);
        let curve = PathBuilder::smooth_open(&points, 0.2);
        let roots = Roots { points, curve };
        if id.hair != HairStyle::Bald {
            Self::skin_side(c, l, t, id, col, &roots);
        }
        let cap = |top, side, peak_dx, comb, strands| Cap {
            top,
            side,
            peak_dx,
            comb,
            strands,
        };
        let cap = match id.hair {
            HairStyle::Bald => return Self::bald(c, l, t, id),
            HairStyle::Buzz => return Self::buzz(c, l, &roots, col),
            HairStyle::Afro => return Self::afro(c, l, &roots, col, hi, dk),
            HairStyle::Fade => {
                Self::shaved_sides(c, l, &roots, col, 0.55);
                cap(5.0, 0.1, 0.0, Comb::Up, 64)
            }
            HairStyle::FauxHawk => {
                Self::shaved_sides(c, l, &roots, col, 0.70);
                return Self::hawk(c, l, id, col, hi, dk, sheen);
            }
            HairStyle::Crop => cap(3.0, 1.5, 0.0, Comb::Up, 72),
            HairStyle::SidePart => cap(5.5, 2.0, -id.part_side * 9.0, Comb::Part, 80),
            HairStyle::Medium => cap(10.0, 5.0, -id.part_side * 3.0, Comb::Down, 88),
            HairStyle::SweptBack => cap(9.5, 2.0, 4.0, Comb::Back, 80),
            HairStyle::Curly => cap(8.5, 4.5, 0.0, Comb::Curl, 104),
            HairStyle::Long => cap(6.0, 5.0, -id.part_side * 6.0, Comb::Down, 96),
            HairStyle::Cornrows => cap(2.0, 1.0, 0.0, Comb::Rows, 0),
        };
        Self::cap(c, l, t, id, &roots, &cap, col, hi, dk, sheen);
        if id.hair == HairStyle::Cornrows {
            Self::braids(c, l, id, hi, dk);
        }
    }

    /// Where the sides of the cap stop: the top of the ear.
    fn side_y(l: &Landmarks) -> f32 {
        l.ear.top + 7.0
    }

    /// The front edge, right to left, as points the cap path runs through.
    fn hairline_pts(l: &Landmarks, id: &Identity) -> Vec<(f32, f32)> {
        let cx = l.cx;
        let hl = l.hairline + if id.hair == HairStyle::Afro { 6.0 } else { 0.0 };
        let tw = l.skull.temple;
        let sy = Self::side_y(l);
        let recess = if id.hairline == Hairline::Receding {
            id.age.recession
        } else {
            0.0
        };
        let right: &[(f32, f32)] = match id.hairline {
            Hairline::Straight => &[(cx + tw * 0.80, hl + 4.0), (cx + 16.0, hl + 0.3), (cx, hl)],
            Hairline::Rounded | Hairline::Receding => &[
                (cx + tw * 0.82, hl + 9.0 - recess * 5.0),
                (cx + tw * 0.55, hl + 4.0 - recess * 14.0),
                (cx + 14.0, hl + 0.9 - recess * 1.8),
                (cx, hl + recess),
            ],
            Hairline::WidowsPeak => &[
                (cx + tw * 0.82, hl + 5.0),
                (cx + 15.0, hl - 0.6),
                (cx, hl + 3.8),
            ],
        };
        let temple = if id.hair == HairStyle::Fade { 4.5 } else { 2.4 };
        let n = 2 + right.len();
        let mut pts = Vec::with_capacity(2 * n - 1);
        pts.push((l.edge_x(sy, 1.0) - 1.8, sy));
        pts.push((l.edge_x(sy - 10.0, 1.0) - temple, sy - 10.0));
        pts.extend_from_slice(right);
        for i in (0..n - 1).rev() {
            let (x, y) = pts[i];
            pts.push((2.0 * cx - x + id.asym.0 * 0.6, y));
        }
        // No hairline is a clean curve: every point wanders a little
        for (i, p) in pts.iter_mut().enumerate() {
            if i > 1 && i + 2 < 2 * n - 1 {
                p.1 += id.jitter_signed(i, 85) * 1.4;
                p.0 += id.jitter_signed(i, 86) * 0.8;
            }
        }
        pts
    }

    /// The cap's outer edge from the left ear-top over the crown to the
    /// right, pushed out by the style's volume.
    fn outer_pts(l: &Landmarks, cap: &Cap) -> [(f32, f32); 11] {
        let cx = l.cx;
        let s = &l.skull;
        let sy = Self::side_y(l);
        let o = cap.side;
        let top = cap.top;
        let right = [
            (l.edge_x(sy, 1.0) + o * 0.6, sy),
            (l.edge_x(s.temple_y - 6.0, 1.0) + o, s.temple_y - 6.0),
            (cx + s.parietal + o * 1.15, s.parietal_y),
            (
                cx + s.parietal * 0.86 + o * 1.2,
                s.crown + 18.0 - top * 0.35,
            ),
            (
                cx + s.parietal * 0.52 + o * 0.8 + cap.peak_dx * 0.3,
                s.crown + 4.5 - top * 0.85,
            ),
        ];
        let mut pts = [(cx + cap.peak_dx, s.crown - top); 11];
        for (i, (x, y)) in right.into_iter().enumerate() {
            pts[i] = (2.0 * cx - x, y);
            pts[10 - i] = (x, y);
        }
        pts
    }

    fn cap_path(l: &Landmarks, cap: &Cap, roots: &Roots) -> String {
        let mut outer = PathBuilder::smooth_open(&Self::outer_pts(l, cap), 0.1);
        // Continue the existing outline with a line to the first root.
        outer.reserve(roots.curve.len() + 2);
        outer.push_str(" L");
        outer.push_str(roots.curve.trim_start_matches('M'));
        outer.push('Z');
        outer
    }

    /// The shadow the cap throws on the forehead, and the sideburns. Both
    /// sit on skin, under the hair's edge.
    fn skin_side(c: &mut Canvas, l: &Landmarks, t: &Tones, id: &Identity, col: Rgb, roots: &Roots) {
        let sy = Self::side_y(l);
        c.clip("hc");
        c.raw(r#"<g transform="translate(0.7 2.4)">"#);
        let op = if matches!(
            id.hair,
            HairStyle::Buzz | HairStyle::Fade | HairStyle::FauxHawk
        ) {
            0.10
        } else {
            0.22
        };
        c.stroke(&roots.curve, t.skin_shadow, 5.0, op, Blur::Soft);
        c.close("g");
        // Sideburns: cropped hair running from the cap down past the ear
        let burn_end = match id.hair {
            HairStyle::Fade | HairStyle::FauxHawk => l.ear.top + 11.0,
            _ => l.ear.top + 16.0 + l.maturity * 4.0,
        };
        let mut strand = PathBuilder::new();
        for side in [-1.0f32, 1.0] {
            let temple = l.edge_x(sy - 6.0, side);
            let tip = l.edge_x(burn_end, side);
            let d = PathBuilder::smooth_closed(
                &[
                    (temple + side * 2.0, sy - 6.0),
                    (temple - side * 2.4, sy - 4.0),
                    (tip - side * 1.4, burn_end),
                    (tip + side, burn_end + 2.0),
                ],
                0.3,
            );
            c.fill(&d, col, 0.55, Blur::Fine);
            let edge = l.edge_x(sy, side);
            for k in 0..5 {
                let x = edge - side * (0.6 + id.jitter(k, 87) * 2.8);
                let len = (burn_end - sy) * (0.48 + id.jitter(k, 88) * 0.58);
                let triangle =
                    strand.relative_triangle((x, sy), (side * 0.65, len), (-side * 1.5, -len));
                c.fill(triangle, col, 0.52, Blur::Crisp);
            }
            c.formatted(format_args!(
                r#"<path d="{d}" fill="{col}" filter="url(#stb)" opacity="0.42"/>"#
            ));
        }
        c.close("g");
    }

    #[allow(clippy::too_many_arguments)]
    fn cap(
        c: &mut Canvas,
        l: &Landmarks,
        t: &Tones,
        id: &Identity,
        roots: &Roots,
        cap: &Cap,
        col: Rgb,
        hi: Rgb,
        dk: Rgb,
        sheen: Rgb,
    ) {
        let cx = l.cx;
        let s = &l.skull;
        let d = Self::cap_path(l, cap, roots);
        c.formatted(format_args!(
            r#"<clipPath id="hcap"><path d="{d}"/></clipPath>"#
        ));
        c.raw(r#"<g filter="url(#htx)">"#);
        c.fill_ref(&d, "hg", 1.0, Blur::Hair);
        c.clip("hcap");
        c.ellipse(
            cx - 6.0,
            s.crown - cap.top * 0.3 + 4.0,
            s.parietal * 0.7,
            12.0,
            hi,
            0.30,
            Blur::Vast,
            -6.0,
        );
        // Roots: dark along the hairline and under the sides, where the
        // hair grows out of shadow
        c.stroke(&roots.curve, dk, 5.0, 0.42, Blur::Soft);
        c.stroke(&roots.curve, t.skin, 2.6, 0.28, Blur::Fine);
        for side in [-1.0f32, 1.0] {
            c.ellipse(
                l.edge_x(s.temple_y, side) + side * 2.0,
                s.temple_y - 4.0,
                6.0,
                16.0,
                dk,
                if side > 0.0 { 0.5 } else { 0.3 },
                Blur::Broad,
                0.0,
            );
        }
        // Sheen: the key light crossing the crown, high and to the left
        c.ellipse(
            cx - 10.0 + cap.peak_dx * 0.5,
            s.crown + 9.0 - cap.top * 0.5,
            24.0,
            8.0,
            sheen,
            0.26,
            Blur::Broad,
            -10.0,
        );
        c.ellipse(
            cx - 12.0 + cap.peak_dx * 0.5,
            s.crown + 8.0 - cap.top * 0.5,
            12.0,
            4.0,
            sheen,
            0.22,
            Blur::Soft,
            -10.0,
        );
        // The far side of the crown turns away
        c.ellipse(
            cx + s.parietal - 4.0,
            s.parietal_y - 6.0,
            12.0,
            30.0,
            dk,
            0.40,
            Blur::Vast,
            0.0,
        );

        Self::strands(c, l, id, cap, col, hi, dk);
        if cap.comb as u8 == Comb::Part as u8 {
            // The part line: a pale line of scalp with a dark edge each side
            let px = cx + id.part_side * 13.0;
            let part = PathBuilder::smooth_open(
                &[
                    (px, l.hairline + 1.0),
                    (px + id.part_side * 2.0, s.crown + 14.0),
                    (px + id.part_side * 6.0, s.crown + 4.0),
                ],
                0.2,
            );
            c.stroke(&part, dk, 2.4, 0.55, Blur::Fine);
            c.stroke(&part, t.skin_dk, 0.8, 0.55, Blur::Hair);
        }
        Self::grey_temples(c, l, id, t);
        c.close("g");
        c.raw("</g>");
        Self::wisps(c, l, id, &roots.points, dk, col);
    }

    /// Strands over the cap, run the way the style combs.
    fn strands(
        c: &mut Canvas,
        l: &Landmarks,
        id: &Identity,
        cap: &Cap,
        col: Rgb,
        hi: Rgb,
        dk: Rgb,
    ) {
        let cx = l.cx;
        let s = &l.skull;
        let sy = Self::side_y(l);
        let n = cap.strands;
        let mut path = PathBuilder::new();
        for k in 0..n {
            let jx = id.jitter_signed(k, 70);
            let jy = id.jitter(k, 71);
            // Seed points spread over the cap, denser toward the front
            let x0 = cx + jx * (s.parietal + cap.side);
            let end = if jx.abs() > 0.78 {
                sy
            } else {
                l.hairline + 2.0
            };
            let y0 = s.crown - cap.top + jy * (end - s.crown + cap.top);
            let len = 6.0 + id.jitter(k, 72) * 8.0;
            let (dx, dy, bend) = match cap.comb {
                Comb::Up => {
                    let a = -1.35 + jx * 0.35;
                    (a.cos() * len * 0.7, a.sin() * len * 0.7, jx * 1.5)
                }
                Comb::Part => {
                    let dir = if x0 < cx + id.part_side * 13.0 {
                        -1.0
                    } else {
                        1.0
                    };
                    let dir = if id.part_side > 0.0 { -dir } else { dir };
                    (dir * len, len * 0.25, -dir * 1.5)
                }
                Comb::Back => (jx * len * 0.3, -len * 0.9, jx * 2.0),
                Comb::Curl => {
                    let a = id.jitter(k, 73) * TAU;
                    (a.cos() * len * 0.45, a.sin() * len * 0.45, 3.0)
                }
                Comb::Down => {
                    let side = if jx < 0.0 { -1.0 } else { 1.0 };
                    if jx.abs() > 0.5 {
                        (side * len * 0.15, len * 0.9, side * 1.5)
                    } else {
                        (side * len * 0.6, -len * 0.4, side * 1.0)
                    }
                }
                Comb::Rows => (0.0, 0.0, 0.0),
            };
            if dx == 0.0 && dy == 0.0 {
                continue;
            }
            let d = path.relative_arc(
                (x0, y0),
                (dx * 0.5 - dy * 0.15 * bend, dy * 0.5 + dx * 0.15 * bend),
                (dx, dy),
            );
            let roll = id.jitter(k, 74);
            let (colr, op) = if id.age.grey > 0.0 && roll < id.age.grey * 0.6 {
                (Rgb::hex("#C9C5BE"), 0.45)
            } else if roll < 0.35 {
                (hi, 0.18 + id.jitter(k, 75) * 0.22)
            } else if roll < 0.8 {
                (dk, 0.30 + id.jitter(k, 75) * 0.30)
            } else {
                (col.lift(0.08), 0.30)
            };
            let width = 0.6 + id.jitter(k, 76) * 0.6;
            c.stroke_butt(d, colr, width, op, Blur::Hair);
        }
    }

    /// Fine hairs crossing the hairline onto the skin.
    fn wisps(
        c: &mut Canvas,
        l: &Landmarks,
        id: &Identity,
        hairline: &[(f32, f32)],
        dk: Rgb,
        col: Rgb,
    ) {
        let n = hairline.len();
        let mut path = PathBuilder::new();
        c.clip("hc");
        for k in 0..34 {
            let u = id.jitter(k, 80) * (n as f32 - 1.001);
            let i = u as usize;
            let f = u - i as f32;
            let (x0, y0) = hairline[i];
            let (x1, y1) = hairline[(i + 1).min(n - 1)];
            let x = x0 + (x1 - x0) * f;
            let y = y0 + (y1 - y0) * f - 0.5;
            let len = 1.4 + id.jitter(k, 81) * 2.3;
            let lean = (x - l.cx) / 60.0;
            let d = path.relative_arc((x, y), (lean * 1.5, len * 0.5), (lean * 3.0, len));
            let colr = if k % 3 == 0 { col } else { dk };
            c.stroke(
                d,
                colr,
                0.55 + id.jitter(k, 82) * 0.4,
                0.34 + id.jitter(k, 83) * 0.26,
                Blur::Hair,
            );
        }
        c.close("g");
    }

    /// Grey comes in at the temples first.
    fn grey_temples(c: &mut Canvas, l: &Landmarks, id: &Identity, t: &Tones) {
        if id.age.grey < 0.05 {
            return;
        }
        let s = &l.skull;
        for side in [-1.0f32, 1.0] {
            c.formatted(format_args!(
                r#"<ellipse cx="{:.1}" cy="{:.1}" rx="9" ry="14" fill="{}" filter="url(#stb)" opacity="{:.2}"/>"#,
                l.edge_x(s.temple_y - 4.0, side) - side * 3.0,
                s.temple_y - 6.0,
                t.grey_hair,
                (id.age.grey * 0.9).min(0.6)
            ));
        }
    }

    fn bald(c: &mut Canvas, l: &Landmarks, t: &Tones, id: &Identity) {
        let cx = l.cx;
        let s = &l.skull;
        c.clip("hc");
        // Scalp sheen, and the ghost of where the hair was around the back
        c.ellipse(
            cx - 6.0,
            s.crown + 16.0,
            22.0,
            12.0,
            t.skin_spec,
            0.22,
            Blur::Broad,
            -8.0,
        );
        for side in [-1.0f32, 1.0] {
            let ghost = PathBuilder::arc(
                (l.edge_x(s.parietal_y - 12.0, side), s.parietal_y - 12.0),
                (l.edge_x(s.temple_y, side) - side * 4.0, s.temple_y),
                (l.edge_x(l.ear.top, side), l.ear.top + 10.0),
            );
            c.stroke(&ghost, t.hair_greyed(id.age.grey), 8.0, 0.44, Blur::Broad);
        }
        c.close("g");
    }

    fn buzz(c: &mut Canvas, l: &Landmarks, roots: &Roots, col: Rgb) {
        let cap = Cap {
            top: 0.8,
            side: 0.4,
            peak_dx: 0.0,
            comb: Comb::Up,
            strands: 0,
        };
        let d = Self::cap_path(l, &cap, roots);
        c.clip("hc");
        c.fill(&d, col, 0.45, Blur::Soft);
        c.formatted(format_args!(
            r#"<path d="{d}" fill="{col}" filter="url(#stb)" opacity="0.70"/>"#
        ));
        // The scalp still shows through, lighter where the light hits
        c.ellipse(
            l.cx - 8.0,
            l.skull.crown + 14.0,
            20.0,
            10.0,
            col.lift(0.35),
            0.18,
            Blur::Broad,
            -8.0,
        );
        c.close("g");
    }

    /// Shaved sides for a fade or a hawk: speckle on the scalp, clipped to
    /// the head, densest at the top and fading out toward the ear.
    fn shaved_sides(c: &mut Canvas, l: &Landmarks, roots: &Roots, col: Rgb, op: f32) {
        let cap = Cap {
            top: 0.5,
            side: 0.3,
            peak_dx: 0.0,
            comb: Comb::Up,
            strands: 0,
        };
        let d = Self::cap_path(l, &cap, roots);
        c.clip("hc");
        c.formatted(format_args!(
            r#"<path d="{d}" fill="{col}" filter="url(#stb)" opacity="{op:.2}"/>"#
        ));
        c.close("g");
    }

    #[allow(clippy::too_many_arguments)]
    fn hawk(c: &mut Canvas, l: &Landmarks, id: &Identity, col: Rgb, hi: Rgb, dk: Rgb, sheen: Rgb) {
        let cx = l.cx;
        let s = &l.skull;
        let half = 23.0;
        let top = s.crown - 8.0;
        let hl = l.hairline + 1.0;
        let d = PathBuilder::smooth_closed(
            &[
                (cx - half, hl + 2.0),
                (cx - half - 1.0, s.crown + 12.0),
                (cx - half * 0.7, top + 2.0),
                (cx, top),
                (cx + half * 0.7, top + 2.0),
                (cx + half + 1.0, s.crown + 12.0),
                (cx + half, hl + 2.0),
                (cx, hl - 1.0),
            ],
            0.15,
        );
        c.formatted(format_args!(
            r#"<clipPath id="hcap"><path d="{d}"/></clipPath>"#
        ));
        c.raw(r#"<g filter="url(#htx)">"#);
        c.fill_ref(&d, "hg", 1.0, Blur::Crisp);
        c.clip("hcap");
        c.stroke(
            &PathBuilder::line((cx - half, hl + 2.0), (cx + half, hl + 2.0)),
            dk,
            5.0,
            0.4,
            Blur::Soft,
        );
        c.ellipse(
            cx - 6.0,
            s.crown - 2.0,
            14.0,
            5.0,
            sheen,
            0.28,
            Blur::Soft,
            -10.0,
        );
        let cap = Cap {
            top: 10.0,
            side: 0.0,
            peak_dx: 0.0,
            comb: Comb::Up,
            strands: 56,
        };
        Self::strands(c, l, id, &cap, col, hi, dk);
        c.close("g");
        c.raw("</g>");
    }

    #[allow(clippy::too_many_arguments)]
    fn afro(c: &mut Canvas, l: &Landmarks, roots: &Roots, col: Rgb, hi: Rgb, dk: Rgb) {
        let cx = l.cx;
        let s = &l.skull;
        let cap = Cap {
            top: (s.crown - 7.0).min(30.0),
            side: 14.0,
            peak_dx: 0.0,
            comb: Comb::Curl,
            strands: 0,
        };
        let d = Self::cap_path(l, &cap, roots);
        c.raw(r#"<g filter="url(#hfx)">"#);
        c.fill(&d, col, 1.0, Blur::Crisp);
        c.formatted(format_args!(
            r#"<path d="{d}" fill="{dk}" filter="url(#stb)" opacity="0.45"/>"#
        ));
        c.formatted(format_args!(
            r#"<path d="{d}" fill="{hi}" filter="url(#stb)" opacity="0.18"/>"#
        ));
        c.raw("</g>");
        // Lit on the upper-left, dark toward the right and the roots
        c.formatted(format_args!(
            r#"<clipPath id="hcap"><path d="{d}"/></clipPath>"#
        ));
        c.clip("hcap");
        c.ellipse(
            cx - 18.0,
            s.crown - 12.0,
            26.0,
            16.0,
            hi,
            0.22,
            Blur::Vast,
            -15.0,
        );
        c.ellipse(
            cx + s.parietal + 4.0,
            s.temple_y - 10.0,
            20.0,
            40.0,
            dk,
            0.45,
            Blur::Vast,
            0.0,
        );
        c.stroke(&roots.curve, dk, 8.0, 0.40, Blur::Broad);
        c.close("g");
    }

    fn braids(c: &mut Canvas, l: &Landmarks, id: &Identity, hi: Rgb, dk: Rgb) {
        let cx = l.cx;
        let s = &l.skull;
        c.clip("hcap");
        for k in 0..9 {
            let u = (k as f32 - 4.0) / 4.0;
            let x0 = cx + u * (s.temple - 6.0);
            let x1 = cx + u * s.parietal * 0.5;
            let d = PathBuilder::smooth_open(
                &[
                    (x0, l.hairline + 1.0),
                    (x0 * 0.5 + x1 * 0.5, s.crown + 12.0),
                    (x1, s.crown + 1.0),
                ],
                0.2,
            );
            c.stroke(&d, dk, 1.6, 0.55, Blur::Hair);
            c.stroke(&d, hi, 0.6, 0.35, Blur::Hair);
            // The braid's knots
            for j in 0..6 {
                let f = j as f32 / 6.0;
                let x = x0 + (x1 - x0) * f + id.jitter_signed(j, 90 + k) * 0.3;
                let y = l.hairline + 1.0 + (s.crown + 1.0 - l.hairline - 1.0) * f;
                c.ellipse(x, y, 1.1, 0.7, hi, 0.30, Blur::Hair, u * 30.0);
            }
        }
        c.close("g");
    }
}
