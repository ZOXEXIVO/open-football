//! The skin: base tone, the light on it, and everything that lives in it.
//!
//! One key light stands upper-left of the camera, as in every studio head
//! shot the site serves. The face is painted the way a portrait painter
//! lights a head: a lateral falloff that turns the far side of the face
//! into shadow, a vertical one that tucks the jaw under, and then the
//! planes — brow ridge, sockets, the nose and its cast shadow, cheekbones
//! and the hollows under them, the chin — each a soft shape in the skin's
//! own warm shadow tone or the light's colour. Nothing is outlined, and
//! nothing is a grey multiply: shadow on skin is redder than the skin.
//!
//! Colour lives under the light: the blood in the cheeks, nose and ears,
//! the cooler lower face of a shaven man, the orbit, and the lines a face
//! earns with age.

use super::canvas::{Blur, Canvas, PathBuilder};
use super::color::Rgb;
use super::geometry::Landmarks;
use super::identity::Identity;
use super::tones::Tones;

pub struct Shading;

impl Shading {
    /// Gradients, filters and clips.
    pub fn defs(c: &mut Canvas, l: &Landmarks, t: &Tones, id: &Identity, jersey: (Rgb, Rgb, Rgb)) {
        let seed_a = id.seed;
        let seed_b = id.seed + 7;
        let seed_c = id.seed + 13;
        let skin_mid = t.skin.mix(t.skin_hi, 0.35);
        let (j_light, j_base, j_dark) = jersey;
        let s = &l.skull;
        let shadow = t.skin_dk2.toward("#8A3E2A", 0.12);
        let core = t.skin_shadow;

        c.raw("<defs>");
        c.raw(&format!(
            r##"<radialGradient id="bgg" cx="50%" cy="38%" r="78%"><stop offset="0%" stop-color="#FCFCFB"/><stop offset="55%" stop-color="#F2F2F1"/><stop offset="100%" stop-color="#D6D6D5"/></radialGradient>
<radialGradient id="sg" cx="44%" cy="36%" r="74%"><stop offset="0%" stop-color="{skin_mid}"/><stop offset="38%" stop-color="{}"/><stop offset="78%" stop-color="{}"/><stop offset="100%" stop-color="{}"/></radialGradient>
<linearGradient id="lat" gradientUnits="userSpaceOnUse" x1="{:.1}" y1="0" x2="{:.1}" y2="0"><stop offset="0%" stop-color="{shadow}" stop-opacity="0.30"/><stop offset="20%" stop-color="{shadow}" stop-opacity="0.0"/><stop offset="58%" stop-color="{shadow}" stop-opacity="0.0"/><stop offset="80%" stop-color="{shadow}" stop-opacity="0.40"/><stop offset="100%" stop-color="{core}" stop-opacity="0.70"/></linearGradient>
<linearGradient id="vert" gradientUnits="userSpaceOnUse" x1="0" y1="{:.1}" x2="0" y2="{:.1}"><stop offset="0%" stop-color="{}" stop-opacity="0.14"/><stop offset="30%" stop-color="{}" stop-opacity="0.0"/><stop offset="80%" stop-color="{shadow}" stop-opacity="0.0"/><stop offset="100%" stop-color="{core}" stop-opacity="0.40"/></linearGradient>
<linearGradient id="ng" x1="0" y1="0" x2="0" y2="1"><stop offset="0%" stop-color="{}"/><stop offset="45%" stop-color="{}"/><stop offset="100%" stop-color="{}"/></linearGradient>
<linearGradient id="hg" x1="0" y1="0" x2="0" y2="1"><stop offset="0%" stop-color="{}"/><stop offset="40%" stop-color="{}"/><stop offset="100%" stop-color="{}"/></linearGradient>
<linearGradient id="jg" x1="0" y1="0" x2="0" y2="1"><stop offset="0%" stop-color="{j_light}"/><stop offset="60%" stop-color="{j_base}"/><stop offset="100%" stop-color="{j_dark}"/></linearGradient>
<radialGradient id="scg" cx="50%" cy="45%" r="60%"><stop offset="0%" stop-color="{}"/><stop offset="70%" stop-color="{}"/><stop offset="100%" stop-color="{}"/></radialGradient>
<radialGradient id="irg" cx="50%" cy="50%" r="50%"><stop offset="0%" stop-color="{}"/><stop offset="45%" stop-color="{}"/><stop offset="78%" stop-color="{}"/><stop offset="100%" stop-color="{}"/></radialGradient>
<radialGradient id="vig" cx="50%" cy="45%" r="72%"><stop offset="0%" stop-color="#000" stop-opacity="0"/><stop offset="75%" stop-color="#000" stop-opacity="0"/><stop offset="100%" stop-color="#000" stop-opacity="0.10"/></radialGradient>"##,
            t.skin.css(),
            t.skin_dk.css(),
            t.skin_dk2.css(),
            l.cx - s.parietal,
            l.cx + s.parietal,
            s.crown,
            s.chin + 2.0,
            t.skin_hi.css(),
            t.skin_hi.css(),
            t.skin_dk.css(),
            t.skin.css(),
            t.skin_dk.css(),
            t.hair_hi.mix(t.grey_hair, id.age.grey * 0.38).css(),
            t.hair_greyed(id.age.grey).css(),
            t.hair_dk.mix(t.grey_hair, id.age.grey * 0.26).css(),
            t.sclera.css(),
            t.sclera.mix(t.sclera_dk, 0.35).css(),
            t.sclera_dk.css(),
            t.iris_hi.css(),
            t.iris.css(),
            t.iris_dk.css(),
            t.iris_rim.css(),
        ));
        c.raw(Blur::defs());

        // Two octaves give both pores and fine grain in one pass. The head
        // clip already masks the noise. Only the hair needs displacement.
        c.raw(&format!(
            r##"<filter id="pore" x="30" y="0" width="140" height="215" filterUnits="userSpaceOnUse"><feTurbulence type="fractalNoise" baseFrequency="0.47" numOctaves="2" seed="{seed_a}"/><feColorMatrix type="saturate" values="0"/></filter>
<filter id="stb" x="-20%" y="-20%" width="140%" height="140%"><feTurbulence type="fractalNoise" baseFrequency="1.5" numOctaves="2" seed="{seed_b}" result="n"/><feColorMatrix in="n" type="matrix" values="0 0 0 0 0  0 0 0 0 0  0 0 0 0 0  0 0 0 1.5 -0.38" result="a"/><feComposite in="SourceGraphic" in2="a" operator="in"/></filter>
<filter id="htx" x="-15%" y="-15%" width="130%" height="130%"><feTurbulence type="turbulence" baseFrequency="0.09 0.015" numOctaves="3" seed="{seed_c}" result="n"/><feDisplacementMap in="SourceGraphic" in2="n" scale="4" xChannelSelector="R" yChannelSelector="G"/></filter>
<filter id="hfx" x="-25%" y="-25%" width="150%" height="150%"><feTurbulence type="fractalNoise" baseFrequency="0.05" numOctaves="3" seed="{seed_c}" result="n"/><feDisplacementMap in="SourceGraphic" in2="n" scale="11" xChannelSelector="R" yChannelSelector="G"/></filter>"##
        ));
        c.raw(&format!(
            r#"<clipPath id="hc"><path d="{}"/></clipPath><clipPath id="nc"><path d="{}"/></clipPath>"#,
            l.head_path, l.neck_path
        ));
        c.raw("</defs>");
    }

    /// The studio card behind the man: near-white, falling off to grey at
    /// the edges, with his shadow thrown onto it by the key light.
    pub fn backdrop(c: &mut Canvas, l: &Landmarks) {
        c.rect(0.0, 0.0, 200.0, 250.0, "url(#bgg)", 1.0);
        c.ellipse(
            l.cx + 14.0,
            132.0,
            l.skull.parietal + 14.0,
            96.0,
            Rgb::hex("#6A6560"),
            0.16,
            Blur::Vast,
            0.0,
        );
    }

    /// The skin, lit. Everything here is clipped to the head silhouette.
    pub fn head(c: &mut Canvas, l: &Landmarks, t: &Tones, id: &Identity, age: u8) {
        c.fill_ref(&l.head_path, "sg", 1.0, Blur::Crisp);
        c.clip("hc");

        Self::colour_zoning(c, l, t, id, age);
        Self::form(c, l, t, id);
        Self::brow_sockets(c, l, t, id);
        Self::nose(c, l, t);
        Self::mouth_chin(c, l, t);
        Self::jaw(c, l, t);
        Self::sheen(c, l, t);

        Self::age_lines(c, l, t, id);
        Self::marks(c, l, t, id);
        Self::texture(c, l);

        c.close("g");
    }

    /// ── Colour zoning: where the blood is ──────────────
    /// Forehead and the bridge cooler and lighter; cheeks, nose tip, ears
    /// and chin flushed; the lower face of a shaven man cooler still.
    fn colour_zoning(c: &mut Canvas, l: &Landmarks, t: &Tones, id: &Identity, age: u8) {
        let cx = l.cx;
        let s = &l.skull;
        let m = &id.morph;
        let ns = &l.nose_shape;
        let maturity = l.maturity;

        c.ellipse(
            cx,
            l.hairline + 22.0,
            34.0,
            20.0,
            t.skin_hi,
            0.16,
            Blur::Vast,
            0.0,
        );
        let flush = 0.42 + m.redness * 0.28;
        // The whole mid-face is warmer than the forehead
        c.ellipse(
            cx,
            l.eye + 22.0,
            s.zygo * 0.9,
            26.0,
            t.skin_warm,
            0.22,
            Blur::Vast,
            0.0,
        );
        for side in [-1.0f32, 1.0] {
            c.ellipse(
                cx + side * s.zygo * 0.58,
                s.zygo_y + 11.0,
                19.0,
                13.0,
                t.skin_warm,
                flush * 0.85,
                Blur::Vast,
                side * -12.0,
            );
        }
        c.circle(
            cx,
            l.nose - 3.0,
            ns.tip * 0.9,
            t.skin_warm,
            flush * 0.7,
            Blur::Broad,
        );
        c.ellipse(
            cx,
            s.chin - 9.0,
            10.0,
            7.0,
            t.skin_warm,
            flush * 0.35,
            Blur::Broad,
            0.0,
        );
        if age >= 21 && !id.phenotype.epicanthic() {
            let cool = 0.12 + maturity * 0.12;
            let beard_zone = format!(
                "M{:.1} {:.1} Q{cx:.1} {:.1} {:.1} {:.1} L{:.1} 230 L{:.1} 230Z",
                cx - s.sub - 4.0,
                s.sub_y - 6.0,
                l.nose + 10.0,
                cx + s.sub + 4.0,
                s.sub_y - 6.0,
                cx + s.jaw + 10.0,
                cx - s.jaw - 10.0,
            );
            c.fill(&beard_zone, t.skin_cool, cool, Blur::Vast);
        }
        // The orbit: a little bluer and darker, deepening with the years
        let orbit = 0.05 + maturity * 0.09 + m.lid_heavy * 0.04;
        for ex in [l.eye_l, l.eye_r] {
            c.ellipse(
                ex,
                l.eye + 3.0,
                12.0,
                7.0,
                t.skin_cool,
                orbit,
                Blur::Broad,
                0.0,
            );
        }
    }

    /// ── Form: the big turns of the head ────────────────
    /// The far side of the face turns from the light, the near side
    /// only just; the jaw tucks under into shadow, the forehead lifts.
    fn form(c: &mut Canvas, l: &Landmarks, t: &Tones, id: &Identity) {
        let cx = l.cx;
        let s = &l.skull;
        let m = &id.morph;
        let maturity = l.maturity;

        c.rect(0.0, 0.0, 200.0, 250.0, "url(#lat)", 1.0);
        c.rect(0.0, 0.0, 200.0, 250.0, "url(#vert)", 1.0);
        // The front plane — forehead, nose, chin — stands forward of the
        // cheeks, and the cheekbones forward of the hollows below them
        c.ellipse(
            cx - 3.0,
            128.0,
            s.zygo * 0.42,
            62.0,
            t.skin_hi,
            0.12,
            Blur::Vast,
            0.0,
        );
        let ear_mid = (l.ear.top + l.ear.bottom) / 2.0;
        for side in [-1.0f32, 1.0] {
            // Temple hollow
            c.ellipse(
                cx + side * (s.temple - 6.0),
                s.temple_y - 4.0,
                7.0,
                13.0,
                t.skin_dk2,
                if side > 0.0 { 0.20 } else { 0.10 },
                Blur::Broad,
                0.0,
            );
            // The ear is already painted, behind this; the cheek in front
            // of its root drops into shadow, and without that contact the
            // ear reads as a shape laid on the silhouette rather than a
            // part of the head standing off it
            c.ellipse(
                l.edge_x(ear_mid, side) - side * 3.0,
                ear_mid,
                4.5,
                (l.ear.bottom - l.ear.top) * 0.42,
                t.skin_dk2,
                if side > 0.0 { 0.24 } else { 0.16 },
                Blur::Soft,
                0.0,
            );
            let cheek = l.edge_x(s.zygo_y, side) - side * (17.0 + l.fullness * 2.5);
            let cheek_y = s.zygo_y + 5.0 + id.age.folds * 2.0;
            let lit = if side < 0.0 { 0.43 } else { 0.19 } + m.cheek * 0.04;
            c.ellipse(
                cheek,
                cheek_y,
                13.0,
                7.0 + l.fullness * 3.0,
                t.skin_hi,
                lit,
                Blur::Broad,
                side * -22.0,
            );
            let depth = (0.28 + maturity * 0.34 + m.cheek * 0.05)
                * (1.0 - l.fullness * 0.81)
                * if side < 0.0 { 0.74 } else { 1.0 };
            let hollow = PathBuilder::smooth_closed(
                &[
                    (l.edge_x(s.zygo_y, side), s.zygo_y + 4.0),
                    (l.edge_x(s.sub_y, side), s.sub_y + 3.0),
                    (cx + side * s.jaw * 0.74, l.mouth + 4.0),
                    (cx + side * s.sub * 0.58, s.sub_y + 1.5),
                    (cheek + side * 4.0, cheek_y + 9.0),
                ],
                0.18,
            );
            c.fill(&hollow, t.skin_dk2, depth, Blur::Broad);
        }
    }

    /// ── Brow and sockets ───────────────────────────────
    fn brow_sockets(c: &mut Canvas, l: &Landmarks, t: &Tones, id: &Identity) {
        let cx = l.cx;
        let m = &id.morph;
        let es = &l.eye_shape;
        for (ex, side) in [(l.eye_l, -1.0f32), (l.eye_r, 1.0)] {
            // The socket: a shallow bowl under the brow bone, its shadow
            // deepest under the ridge and against the nose
            let depth = 0.24 + m.lid_heavy * 0.12 + if id.eye_st == 4 { 0.12 } else { 0.0 };
            c.ellipse(
                ex,
                l.eye + 1.0,
                es.rx + 3.0,
                7.5,
                t.skin_dk2,
                depth,
                Blur::Broad,
                0.0,
            );
            let op = 0.16 + m.lid_heavy * 0.10 + if side > 0.0 { 0.08 } else { 0.0 };
            c.ellipse(
                ex,
                l.eye - es.ry - 2.5,
                es.rx + 3.5,
                3.4,
                t.skin_dk2,
                op,
                Blur::Soft,
                0.0,
            );
            c.ellipse(
                ex - side * (es.rx - 1.0),
                l.eye - 0.5,
                4.0,
                5.0,
                t.skin_dk2,
                0.22,
                Blur::Soft,
                0.0,
            );
            // The lid itself has a little light on it
            c.ellipse(
                ex - side * 1.0,
                l.eye - es.ry - 1.2,
                es.rx * 0.6,
                1.4,
                t.skin_hi,
                0.16,
                Blur::Fine,
                0.0,
            );
        }
        // Glabella and the brow bone above each eye catch the light
        c.ellipse(cx, l.brow + 2.0, 5.0, 5.0, t.skin_hi, 0.14, Blur::Soft, 0.0);
    }

    /// ── Nose ───────────────────────────────────────────
    /// The bridge is a ridge: lit down its left edge, its right side a
    /// plane in shadow, the ball a sphere with its own highlight and
    /// underside, and the whole thing throws a soft shadow rightward.
    fn nose(c: &mut Canvas, l: &Landmarks, t: &Tones) {
        let cx = l.cx;
        let ns = &l.nose_shape;
        let bridge_l = PathBuilder::smooth_closed(
            &[
                (cx - ns.bridge * 0.3, l.brow + 9.0),
                (cx + ns.bridge * 0.25, l.brow + 9.0),
                (cx + ns.bridge * 0.15, l.eye + 12.0),
                (cx + ns.bridge * 0.1, l.nose - 10.0),
                (cx - ns.bridge * 0.9, l.nose - 8.0),
                (cx - ns.bridge * 0.75, l.eye + 12.0),
            ],
            0.2,
        );
        let bridge_r = PathBuilder::smooth_closed(
            &[
                (cx + ns.bridge * 0.35, l.eye - 1.0),
                (cx + ns.bridge * 1.1, l.eye + 2.0),
                (cx + ns.bridge * 1.35 + ns.hump * 0.8, l.eye + 14.0),
                (cx + ns.tip * 0.95, l.nose - 4.0),
                (cx + ns.tip * 0.4, l.nose - 2.0),
                (cx + ns.bridge * 0.4, l.eye + 14.0),
            ],
            0.2,
        );
        c.fill(&bridge_r, t.skin_shadow, 0.46, Blur::Soft);
        let plane = PathBuilder::smooth_open(
            &[
                (cx + ns.bridge * 2.2, l.eye - 5.0),
                (cx + ns.bridge * 0.9 + ns.hump, l.eye + 9.0),
                (cx + ns.ball * 1.1, l.nose - 9.0),
                (cx + ns.tip * 0.8, l.nose - 6.0),
            ],
            0.2,
        );
        c.stroke(&plane, t.skin_dk2, 2.2, 0.38, Blur::Fine);
        c.fill(&bridge_l, t.skin_hi, 0.44, Blur::Soft);
        c.fill(&bridge_l, t.skin_spec, 0.13, Blur::Fine);
        if ns.hump > 0.05 {
            c.ellipse(
                cx - ns.bridge * 0.2,
                l.eye + 11.0,
                ns.bridge * 0.8,
                4.0,
                t.skin_hi,
                ns.hump * 0.25,
                Blur::Fine,
                0.0,
            );
        }
        Self::nose_ball(c, l, t);
        Self::nose_alae(c, l, t);
        // Base plane facing down, and the cast shadow to the lower right
        c.ellipse(
            cx + 1.5,
            l.nose + 2.0,
            ns.tip,
            2.6,
            t.skin_shadow,
            0.46,
            Blur::Soft,
            0.0,
        );
        c.ellipse(
            cx + ns.tip * 0.8 + 1.5,
            l.nose + 2.0,
            ns.tip * 0.5,
            5.5,
            t.skin_dk2,
            0.28,
            Blur::Soft,
            -25.0,
        );
    }

    fn nose_ball(c: &mut Canvas, l: &Landmarks, t: &Tones) {
        let cx = l.cx;
        let ns = &l.nose_shape;
        // The ball
        c.circle(
            cx + 0.5,
            l.nose - ns.ball * 0.9,
            ns.ball * 1.3,
            t.skin_hi,
            0.24,
            Blur::Soft,
        );
        c.ellipse(
            cx + ns.ball * 0.8,
            l.nose - ns.ball * 0.45,
            ns.ball * 0.9,
            ns.ball * 1.0,
            t.skin_dk2,
            0.32,
            Blur::Soft,
            0.0,
        );
        c.ellipse(
            cx - 1.2,
            l.nose - ns.ball * 1.05,
            ns.ball * 0.70,
            ns.ball * 0.42,
            t.skin_spec,
            0.42,
            Blur::Fine,
            0.0,
        );
    }

    fn nose_alae(c: &mut Canvas, l: &Landmarks, t: &Tones) {
        let cx = l.cx;
        let ns = &l.nose_shape;
        // Alae: each wing a small sphere
        for side in [-1.0f32, 1.0] {
            let op = if side < 0.0 { 0.40 } else { 0.19 };
            c.circle(
                cx + side * ns.tip * 0.68,
                l.nose - 3.1,
                ns.tip * 0.36,
                t.skin_hi,
                op,
                Blur::Fine,
            );
            c.ellipse(
                cx + side * ns.tip * 0.92,
                l.nose - 1.5,
                2.8,
                3.8,
                t.skin_dk2,
                0.24 + if side > 0.0 { 0.14 } else { 0.0 },
                Blur::Soft,
                0.0,
            );
        }
    }

    /// ── Mouth region and chin ──────────────────────────
    /// Philtrum: two ridges with a groove, the upper lip's plane in
    /// shadow under the nose, the chin a sphere with its light on top.
    fn mouth_chin(c: &mut Canvas, l: &Landmarks, t: &Tones) {
        let cx = l.cx;
        let s = &l.skull;
        for side in [-1.0f32, 1.0] {
            c.stroke(
                &PathBuilder::line(
                    (cx + side * 2.4, l.nose + 4.0),
                    (cx + side * 3.0, l.mouth - l.mouth_shape.upper - 0.6),
                ),
                t.skin_hi,
                1.0,
                0.18,
                Blur::Fine,
            );
        }
        c.stroke(
            &PathBuilder::line(
                (cx, l.nose + 4.5),
                (cx, l.mouth - l.mouth_shape.upper - 1.0),
            ),
            t.skin_dk2,
            1.2,
            0.14,
            Blur::Fine,
        );
        c.ellipse(
            cx,
            l.nose + 7.0,
            l.mouth_shape.half * 0.8,
            3.5,
            t.skin_dk,
            0.16,
            Blur::Broad,
            0.0,
        );
        c.ellipse(
            cx - 2.0,
            s.chin - 12.0,
            8.0,
            5.0,
            t.skin_hi,
            0.16,
            Blur::Broad,
            0.0,
        );
        c.ellipse(
            cx - 2.0,
            s.chin - 11.0,
            4.0,
            2.5,
            t.skin_spec,
            0.12,
            Blur::Soft,
            0.0,
        );
        c.ellipse(
            cx,
            l.sulcus,
            l.mouth_shape.half * 0.52,
            2.5,
            t.skin_dk2,
            0.34,
            Blur::Soft,
            0.0,
        );
    }

    /// ── Jaw and the far side ───────────────────────────
    fn jaw(c: &mut Canvas, l: &Landmarks, t: &Tones) {
        let cx = l.cx;
        let s = &l.skull;
        let maturity = l.maturity;
        let edge = (0.37 + maturity * 0.24) * (1.0 - l.fullness * 0.36);
        c.stroke(&l.jaw_path, t.skin_shadow, 9.0, edge, Blur::Broad);
        c.ellipse(
            cx,
            s.chin + 1.0,
            s.chin_half + 8.0,
            5.5,
            t.skin_shadow,
            0.50,
            Blur::Broad,
            0.0,
        );
        c.ellipse(
            cx + s.zygo - 3.0,
            140.0,
            9.0,
            58.0,
            t.skin_dk2,
            0.26,
            Blur::Vast,
            0.0,
        );
        c.ellipse(
            cx + s.jaw - 1.0,
            s.jaw_y - 6.0,
            7.0,
            16.0,
            t.skin_shadow,
            0.20,
            Blur::Broad,
            0.0,
        );
        // A little rim from the fill light on the near edge
        c.ellipse(
            cx - s.zygo + 4.0,
            134.0,
            5.0,
            50.0,
            t.skin_hi,
            0.12,
            Blur::Vast,
            0.0,
        );
    }

    /// ── Sheen ──────────────────────────────────────────
    fn sheen(c: &mut Canvas, l: &Landmarks, t: &Tones) {
        let cx = l.cx;
        let s = &l.skull;
        c.ellipse(
            cx - 6.0,
            l.hairline + 20.0,
            14.0,
            9.0,
            t.skin_spec,
            0.24,
            Blur::Broad,
            -10.0,
        );
        c.ellipse(
            cx - 9.0,
            l.hairline + 18.0,
            6.0,
            3.5,
            t.skin_spec,
            0.18,
            Blur::Soft,
            -10.0,
        );
        for side in [-1.0f32, 1.0] {
            let op = if side < 0.0 { 0.22 } else { 0.06 };
            c.ellipse(
                cx + side * s.zygo * 0.58,
                s.zygo_y + 2.0,
                8.0,
                3.5,
                t.skin_spec,
                op,
                Blur::Broad,
                side * -18.0,
            );
        }
    }

    fn texture(c: &mut Canvas, l: &Landmarks) {
        let opacity = 0.13 + l.maturity * 0.025;
        c.raw(&format!(
            r##"<rect x="30" y="0" width="140" height="215" filter="url(#pore)" opacity="{opacity:.2}"/>"##
        ));
    }

    fn age_lines(c: &mut Canvas, l: &Landmarks, t: &Tones, id: &Identity) {
        let age = &id.age;
        for (i, (ex, side)) in [(l.eye_l, -1.0), (l.eye_r, 1.0)].into_iter().enumerate() {
            Self::lid_folds(c, l, t, id, ex, side, i);
            let w = l.mouth_shape.half;
            let x = l.cx + side * (w + 1.0);
            let y = l.mouth + l.mouth_shape.corners[i];
            let spread = 1.2 + l.fullness * 2.6 + id.jitter(i, 61) * 2.5;
            let depth =
                (0.06 + age.folds * (0.50 + id.jitter(i, 62) * 0.14)) * (1.0 - l.fullness * 0.32);
            let start = (l.cx + side * l.nose_shape.tip * 0.94, l.nose - 1.4);
            let crease = PathBuilder::smooth_open(
                &[
                    start,
                    (x - side * 2.5, l.nose + 4.0),
                    (x + side * spread, y - 4.0),
                    (x + side * (spread + 0.6), y + id.jitter(i, 63) * 5.0),
                ],
                0.2,
            );
            c.stroke(&crease, t.skin_shadow, 3.6, depth * 0.76, Blur::Soft);
            c.stroke(&crease, t.skin_dk2, 1.05, depth * 0.82, Blur::Hair);
            let ridge = PathBuilder::arc(
                (start.0 + side * 2.2, start.1),
                (x + side * spread, l.nose + 3.5),
                (x + side * (spread + 2.0), y - 2.0),
            );
            c.stroke(&ridge, t.skin_hi, 3.2, depth * 0.78, Blur::Soft);
            let drop = PathBuilder::arc(
                (x, y + 1.0),
                (x + side * 3.4, l.sulcus - 1.0),
                (x + side, l.sulcus + id.jitter(i, 65) * 5.0),
            );
            c.stroke(&drop, t.skin_dk2, 2.0, age.folds * 0.33, Blur::Fine);
        }
        // Short furrows ride the arch and break before the temples.
        for i in 0..3 {
            let strength = (age.brow - id.jitter(i, 60) * 0.48).max(0.0);
            let x = l.cx + id.jitter_signed(i, 64) * 9.0;
            let y = l.brow - 8.5 - i as f32 * 4.5 + id.jitter_signed(i, 67);
            let d = PathBuilder::arc(
                (x - 11.0 - id.jitter(i, 66) * 10.0, y + 1.3),
                (x, y - l.brow_shape.arch),
                (x + 9.0 + id.jitter(i, 68) * 12.0, y),
            );
            c.stroke(&d, t.skin_dk2, 1.0, strength * 0.40, Blur::Hair);
        }
    }

    fn lid_folds(
        c: &mut Canvas,
        l: &Landmarks,
        t: &Tones,
        id: &Identity,
        ex: f32,
        side: f32,
        i: usize,
    ) {
        let es = l.eye_shape;
        let y = l.eye + es.ry * es.bottom;
        let outer = (ex + side * es.rx, l.eye - es.tilt * 0.85);
        let depth = id.age.lids * (0.74 + id.jitter(i, 72) * 0.26);
        let sag = 2.4 + depth * 3.2 + id.morph.lid_heavy * 1.8;
        let under = PathBuilder::arc(
            (ex - side * es.rx * 0.88, l.eye + 2.0),
            (ex, y + sag * 1.65),
            (outer.0 + side * 1.2, outer.1 + 3.1),
        );
        c.ellipse(
            ex,
            y + sag * 0.48,
            es.rx,
            3.0,
            t.skin_hi,
            depth * 0.33,
            Blur::Soft,
            0.0,
        );
        c.stroke(&under, t.skin_shadow, 3.0, 0.10 + depth * 0.28, Blur::Soft);
        c.stroke(&under, t.skin_dk2, 1.0, depth * 0.58, Blur::Hair);
        for k in 0..3 {
            let dy = (k as f32 - 0.6) * 1.6 + id.jitter_signed(k, i + 71);
            let len = 4.5 + id.jitter(k, i + 74) * 5.0;
            let d = PathBuilder::arc(
                (outer.0 + side * 0.4, outer.1 + dy * 0.55),
                (outer.0 + side * 3.0, outer.1 + dy),
                (outer.0 + side * len, outer.1 + dy * 2.2 + 0.9),
            );
            let strength = (depth - id.jitter(k, i + 76) * 0.50).max(0.0);
            c.stroke(&d, t.skin_shadow, 0.92, strength * 0.50, Blur::Hair);
        }
    }

    /// Freckles and the odd mole.
    fn marks(c: &mut Canvas, l: &Landmarks, t: &Tones, id: &Identity) {
        let cx = l.cx;
        let s = &l.skull;
        if id.morph.freckles > 0.05 && t.luma > 0.45 {
            let n = (id.morph.freckles * 50.0) as usize + 10;
            let col = t.skin_dk2.toward("#9A5A32", 0.4);
            for i in 0..n {
                // Across the nose and the tops of the cheeks
                let u = id.jitter_signed(i, 21);
                let v = id.jitter(i, 22);
                let fx = cx + u * s.zygo * 0.72;
                let fy = l.eye + 8.0 + v * 22.0 - (u * u) * 6.0;
                let r = 0.3 + id.jitter(i, 23) * 0.35;
                c.circle(fx, fy, r, col, 0.12 + id.jitter(i, 24) * 0.2, Blur::Hair);
            }
        }
        if id.marks == 4 {
            let mkx = cx + id.jitter_signed(11, 5) * 24.0;
            let mky = 130.0 + id.jitter(7, 9) * 48.0;
            c.circle(mkx, mky, 0.9, t.skin_shadow, 0.55, Blur::Hair);
            c.circle(mkx - 0.3, mky - 0.3, 0.4, t.skin_hi, 0.25, Blur::Hair);
        }
    }
}
