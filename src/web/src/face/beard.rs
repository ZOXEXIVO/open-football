//! Facial hair, from a day's growth to a full beard.
//!
//! Everything here is clipped to the head, so the sides and the bottom of
//! each region are drawn deliberately outside the silhouette: the clip —
//! not hand-tuned insets — decides where the hair meets the jaw. Nothing
//! can float inside the cheek or spill onto the neck. The cheek line is the
//! one edge a beard shows, and it is never a curve: it is re-stroked with
//! the stubble speckle so it feathers out into skin the way growth does.

use super::canvas::{Blur, Canvas, PathBuilder};
use super::color::Rgb;
use super::geometry::Landmarks;
use super::identity::{Beard, Identity, Moustache};
use super::tones::Tones;
use shared::Phenotype;

pub struct FacialHair;

/// The lower-face region shared by every style.
struct Region<'a> {
    l: &'a Landmarks,
    lip_hole: String,
}

impl Region<'_> {
    fn new(l: &Landmarks) -> Region<'_> {
        let (upper, lower) = l.mouth_shape.edges(l.cx, l.mouth);
        let lip_hole = format!("{upper} {lower}Z");
        Region { l, lip_hole }
    }

    /// The filled region (lips punched out) plus its top edge on its own,
    /// so the cheek line can be re-stroked as a speckled fringe. `sb` is
    /// the sideburn junction height and `mst` the top of the moustache.
    fn shape(&self, sb: f32, mst: f32) -> (String, String) {
        let l = self.l;
        let cx = l.cx;
        let s = &l.skull;
        let ms = &l.mouth_shape;
        let mw = ms.half;
        let my = l.mouth;
        let bx_l = cx - s.sub - 14.0;
        let bx_r = cx + s.sub + 14.0;
        let bx_b = s.chin + 16.0;
        let gate_l = cx - mw - 3.0;
        let gate_r = cx + mw + 3.0;
        let gate_y = my - 2.8 - ms.upper * 0.34;
        let cheek_c = sb + (gate_y - sb) * 0.38;
        let in_l = cx - s.sub + 5.0;
        let in_r = cx + s.sub - 5.0;
        let out_l = gate_l - 8.0;
        let out_r = gate_r + 8.0;
        // Moustache: wings droop out to the mouth corners and the top dips at
        // the philtrum, following the base of the nose
        let mo_top = mst + 0.5;
        let mo_mid = (mst + 4.5).min(my - ms.upper - 1.0);
        let mo_drop = (mst + 6.0).min(gate_y - 1.0);
        let mo_out_l = cx - mw * 0.45;
        let mo_out_r = cx + mw * 0.45;
        let mo_sh_l = cx - mw * 0.72;
        let mo_sh_r = cx + mw * 0.72;
        let top = format!(
            "C{in_r:.1} {cheek_c:.1} {out_r:.1} {gate_y:.1} {gate_r:.1} {gate_y:.1} \
             C{gate_r:.1} {mo_drop:.1} {mo_sh_r:.1} {mst:.1} {mo_out_r:.1} {mo_top:.1} \
             Q{cx:.1} {mo_mid:.1} {mo_out_l:.1} {mo_top:.1} \
             C{mo_sh_l:.1} {mst:.1} {gate_l:.1} {mo_drop:.1} {gate_l:.1} {gate_y:.1} \
             C{out_l:.1} {gate_y:.1} {in_l:.1} {cheek_c:.1} {bx_l:.1} {sb:.1}"
        );
        (
            format!(
                "M{bx_l:.1} {sb:.1} C{bx_l:.1} {:.1} {bx_l:.1} {bx_b:.1} {cx:.1} {bx_b:.1} \
                 C{bx_r:.1} {bx_b:.1} {bx_r:.1} {:.1} {bx_r:.1} {sb:.1} {top}Z {}",
                s.jaw_y, s.jaw_y, self.lip_hole
            ),
            format!("M{bx_r:.1} {sb:.1} {top}"),
        )
    }
}

impl FacialHair {
    pub fn paint(c: &mut Canvas, l: &Landmarks, t: &Tones, id: &Identity, age: u8) {
        let shadow = age >= 22 && !id.phenotype.epicanthic() && id.phenotype != Phenotype::Andean;
        if id.beard.is_none() && id.moustache.is_none() && !shadow {
            return;
        }
        let region = Region::new(l);
        let colors = BeardColors::of(t, id);
        // Keep even the feathered edges and individual strands off the lips.
        c.clip("hc");
        c.raw(&format!(
            r#"<clipPath id="growth"><path clip-rule="evenodd" d="M0 0H200V250H0Z {}"/></clipPath>"#,
            region.lip_hole
        ));
        c.clip("growth");
        if let Some(beard) = id.beard {
            Self::beard(c, l, id, beard, &region, &colors);
        } else if shadow {
            // Five o'clock shadow — deepens with maturity; sparse-growth
            // classes never shadow the jaw
            let (reg, _) = region.shape(l.skull.zygo_y + 20.0, l.nose + 7.0);
            c.fill_evenodd(&reg, colors.shadow, 0.10 + l.maturity * 0.08, Blur::Vast);
            Self::speckle(c, &reg, colors.shadow, 0.10 + l.maturity * 0.13);
        }

        Self::moustache(c, l, id, &colors);
        c.close("g");
        c.close("g");
    }

    fn beard(
        c: &mut Canvas,
        l: &Landmarks,
        id: &Identity,
        beard: Beard,
        region: &Region<'_>,
        colors: &BeardColors,
    ) {
        let s = &l.skull;
        let sb_base = s.zygo_y + 10.0 + id.jitter_signed(2, 107) * 2.0;
        match beard {
            Beard::Stubble => {
                let (reg, edge) = region.shape(sb_base + 3.0, l.nose + 8.0);
                c.fill_evenodd(&reg, colors.shadow, 0.22 + l.maturity * 0.1, Blur::Broad);
                Self::speckle(c, &reg, colors.shadow, 0.37 + l.maturity * 0.19);
                Self::fringe(c, &edge, colors.shadow, 3.4, 0.25);
            }
            Beard::Boxed => {
                let (reg, edge) = region.shape(sb_base - 1.0, l.nose + 7.0);
                c.fill_evenodd(&reg, colors.hair, 0.26, Blur::Broad);
                c.fill_evenodd(&reg, colors.hair, 0.42, Blur::Soft);
                Self::speckle(c, &reg, colors.stubble, 0.54);
                Self::fringe(c, &edge, colors.stubble, 4.5, 0.50);
                Self::grain(c, l, id, &reg, colors.hair_hi, colors.hair_dk, 96);
            }
            Beard::Full => Self::full(c, l, id, region, colors, sb_base),
            Beard::Goatee => Self::goatee(c, l, id, region, colors),
            Beard::Chinstrap => {
                let strap = Self::chinstrap_path(l);
                c.stroke(&strap, colors.hair, 8.0, 0.46, Blur::Soft);
                Self::fringe(c, &strap, colors.stubble, 7.0, 0.49);
            }
        }
    }

    fn full(
        c: &mut Canvas,
        l: &Landmarks,
        id: &Identity,
        region: &Region<'_>,
        colors: &BeardColors,
        sb_base: f32,
    ) {
        let cx = l.cx;
        let s = &l.skull;
        let mw = l.mouth_shape.half;
        let (reg, edge) = region.shape(sb_base - 6.0, l.nose + 4.0);
        c.fill_evenodd(&reg, colors.hair, 0.38, Blur::Broad);
        c.fill_evenodd(&reg, colors.hair, 0.46, Blur::Soft);
        Self::speckle(c, &reg, colors.hair_hi, 0.20);
        Self::fringe(c, &edge, colors.hair, 4.5, 0.46);
        Self::grain(c, l, id, &reg, colors.hair_hi, colors.hair_dk, 136);
        // Volume: the chin front catches the key light, the jaw
        // underside stays in shadow
        c.ellipse(
            cx - 3.0,
            s.chin - 13.0,
            mw * 0.95,
            9.0,
            colors.hair_hi,
            0.18,
            Blur::Broad,
            0.0,
        );
        let under = PathBuilder::arc(
            (cx - s.jaw, s.jaw_y),
            (cx, s.chin + 8.0),
            (cx + s.jaw, s.jaw_y),
        );
        c.stroke(&under, colors.hair_dk, 8.0, 0.35, Blur::Broad);
        c.ellipse(
            cx + s.sub * 0.7,
            s.sub_y + 8.0,
            10.0,
            16.0,
            colors.hair_dk,
            0.30,
            Blur::Broad,
            0.0,
        );
    }

    fn goatee(
        c: &mut Canvas,
        l: &Landmarks,
        id: &Identity,
        region: &Region<'_>,
        colors: &BeardColors,
    ) {
        // The moustache wraps the mouth corners into a chin patch,
        // one connected ring; cheeks stay clean
        let cx = l.cx;
        let s = &l.skull;
        let ms = &l.mouth_shape;
        let my = l.mouth;
        let ny = l.nose;
        let mw = ms.half;
        let g_l = cx - mw - 4.0;
        let g_r = cx + mw + 4.0;
        let g_top = (ny + 5.5).min(my - ms.upper - 3.0);
        let g_bot = s.chin + 1.0;
        let g_side = my + 2.0;
        let g_mid = g_side + (g_bot - g_side) * 0.55;
        let goatee = format!(
            "M{g_l:.1} {g_side:.1} C{g_l:.1} {:.1} {:.1} {g_top:.1} {:.1} {:.1} Q{cx:.1} {:.1} {:.1} {:.1} \
             C{:.1} {g_top:.1} {g_r:.1} {:.1} {g_r:.1} {g_side:.1} \
             C{:.1} {g_mid:.1} {:.1} {g_bot:.1} {cx:.1} {g_bot:.1} \
             C{:.1} {g_bot:.1} {:.1} {g_mid:.1} {g_l:.1} {g_side:.1}Z {}",
            g_top + 7.0,
            cx - mw * 0.78,
            cx - mw * 0.42,
            g_top + 0.5,
            g_top + 5.0,
            cx + mw * 0.42,
            g_top + 0.5,
            cx + mw * 0.78,
            g_top + 7.0,
            cx + mw * 0.95,
            cx + mw * 0.62,
            cx - mw * 0.62,
            cx - mw * 0.95,
            region.lip_hole,
        );
        c.fill_evenodd(&goatee, colors.hair, 0.36, Blur::Soft);
        c.fill_evenodd(&goatee, colors.hair, 0.46, Blur::Soft);
        Self::speckle(c, &goatee, colors.stubble, 0.54);
        Self::grain(c, l, id, &goatee, colors.hair_hi, colors.hair_dk, 40);
    }

    fn chinstrap_path(l: &Landmarks) -> String {
        let cx = l.cx;
        let s = &l.skull;
        format!(
            "M{:.1} {:.1} C{:.1} {:.1} {:.1} {:.1} {cx:.1} {:.1} C{:.1} {:.1} {:.1} {:.1} {:.1} {:.1}",
            cx - s.sub - 14.0,
            s.zygo_y + 20.0,
            cx - s.jaw - 6.0,
            s.jaw_y,
            cx - s.chin_half - 4.0,
            s.chin + 2.0,
            s.chin + 3.0,
            cx + s.chin_half + 4.0,
            s.chin + 2.0,
            cx + s.jaw + 6.0,
            s.jaw_y,
            cx + s.sub + 14.0,
            s.zygo_y + 20.0,
        )
    }

    fn moustache(c: &mut Canvas, l: &Landmarks, id: &Identity, colors: &BeardColors) {
        let cx = l.cx;
        let ms = &l.mouth_shape;
        let my = l.mouth;
        let mw = ms.half;
        // Every grown style except the chinstrap already carries its own
        // moustache band; a standalone one would only double the ink over
        // the philtrum
        let has_band = matches!(
            id.beard,
            Some(Beard::Stubble | Beard::Boxed | Beard::Full | Beard::Goatee)
        );
        if let (Some(m), false) = (id.moustache, has_band) {
            let (k, h, op): (f32, f32, f32) = match m {
                Moustache::Thin => (0.90, 2.4, 0.32),
                Moustache::Chevron => (1.02, 6.0, 0.75),
                Moustache::Handlebar => (1.20, 5.5, 0.70),
                Moustache::Walrus => (1.08, 7.5, 0.70),
            };
            let w = mw * k;
            let top = my - ms.upper - 0.6;
            let peak = (top - h).max(l.nose + 3.0);
            let d = format!(
                "M{:.1} {:.1} Q{:.1} {peak:.1} {cx:.1} {:.1} Q{:.1} {peak:.1} {:.1} {:.1} Q{cx:.1} {:.1} {:.1} {:.1}Z",
                cx - w,
                my + ms.corners[0] - 1.0,
                cx - w * 0.46,
                peak + h * 0.30,
                cx + w * 0.46,
                cx + w,
                my + ms.corners[1] - 1.0,
                top - ms.upper * 0.7,
                cx - w,
                my + ms.corners[0] - 1.0
            );
            if m == Moustache::Thin {
                // A pencil line of growth, not a mass
                c.fill(&d, colors.hair, op, Blur::Soft);
            } else {
                c.fill(&d, colors.hair, op * 0.55, Blur::Fine);
                c.raw(&format!(
                    r#"<path d="{d}" fill="{}" filter="url(#stb)" opacity="{op:.2}"/>"#,
                    colors.stubble
                ));
            }
            if m == Moustache::Handlebar {
                for dir in [-1.0f32, 1.0] {
                    let hx = cx + dir * w;
                    let d = format!(
                        "M{hx:.1} {:.1} q{:.1} 2.0 {:.1} 5.0",
                        my - 1.5,
                        dir * 2.4,
                        dir * 3.2
                    );
                    c.stroke(&d, colors.hair, 1.6, 0.6, Blur::Fine);
                }
            }
        }
    }

    fn speckle(c: &mut Canvas, d: &str, col: Rgb, op: f32) {
        c.raw(&format!(
            r#"<path d="{d}" fill-rule="evenodd" fill="{col}" filter="url(#stb)" opacity="{op:.2}"/>"#
        ));
    }

    fn fringe(c: &mut Canvas, d: &str, col: Rgb, w: f32, op: f32) {
        c.raw(&format!(
            r#"<path d="{d}" fill="none" stroke="{col}" stroke-width="{w:.1}" filter="url(#stb)" opacity="{op:.2}"/>"#
        ));
    }
}

struct BeardColors {
    hair: Rgb,
    stubble: Rgb,
    shadow: Rgb,
    hair_hi: Rgb,
    hair_dk: Rgb,
}

impl BeardColors {
    fn of(t: &Tones, id: &Identity) -> BeardColors {
        let hair = t.hair_greyed(id.age.grey);
        BeardColors {
            hair,
            stubble: hair.shade(0.72),
            shadow: t.beard_shadow,
            hair_hi: hair.lift(0.22),
            hair_dk: hair.shade(0.55),
        }
    }
}

impl FacialHair {
    /// Short downward strokes over a beard mass so it reads as hair, not
    /// paint. Clipped to the region.
    #[allow(clippy::too_many_arguments)]
    fn grain(c: &mut Canvas, l: &Landmarks, id: &Identity, reg: &str, hi: Rgb, dk: Rgb, n: usize) {
        let cx = l.cx;
        let s = &l.skull;
        c.raw(&format!(
            r#"<clipPath id="bcl"><path clip-rule="evenodd" d="{reg}"/></clipPath>"#
        ));
        c.clip("bcl");
        for k in 0..n {
            let u = id.jitter_signed(k, 100);
            let v = id.jitter(k, 101);
            let x = cx + u * (s.sub + 4.0);
            let y = l.nose + 3.0 + v * (s.chin - l.nose - 3.0);
            let len = 1.5 + id.jitter(k, 102) * 2.4;
            let d = format!(
                "M{x:.1} {y:.1} q{:.1} {:.1} {:.1} {len:.1}",
                u * 1.2,
                len * 0.5,
                u * 2.0
            );
            let roll = id.jitter(k, 103);
            let (col, op) = if roll < id.age.grey * (0.50 + u.abs() * 0.25) {
                (hi.lift(0.38), 0.47)
            } else if roll < 0.45 {
                (hi, 0.25 + id.jitter(k, 104) * 0.25)
            } else {
                (dk, 0.30 + id.jitter(k, 104) * 0.30)
            };
            c.stroke_butt(
                &d,
                col,
                0.43 + id.jitter(k, 105) * 0.35,
                op * 0.78,
                Blur::Crisp,
            );
        }
        c.close("g");
    }
}
