//! Everything about a player that is decided by dice — drawn once, in a
//! fixed order, off the id-seeded stream.
//!
//! [`Appearance::draw`] MUST be the first call on the rng: the match viewer
//! makes the same call on a fresh stream for the same player and the two
//! have to agree on his complexion. Everything after it is the portrait's
//! own business and may be reordered freely.

use shared::{Appearance, AppearanceRng, Phenotype, SkinDist};

/// Scalp hair, as the styles a barber would name.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HairStyle {
    Crop,
    SidePart,
    Medium,
    Buzz,
    SweptBack,
    Afro,
    Bald,
    Curly,
    Long,
    Fade,
    FauxHawk,
    Cornrows,
}

impl HairStyle {
    /// The old numeric code, kept for the debug comment in the SVG so a
    /// contact sheet can still be read off.
    pub fn code(self) -> u8 {
        match self {
            HairStyle::Crop => 0,
            HairStyle::SidePart => 1,
            HairStyle::Medium => 2,
            HairStyle::Buzz => 3,
            HairStyle::SweptBack => 4,
            HairStyle::Afro => 5,
            HairStyle::Bald => 6,
            HairStyle::Curly => 7,
            HairStyle::Long => 8,
            HairStyle::Fade => 9,
            HairStyle::FauxHawk => 10,
            HairStyle::Cornrows => 11,
        }
    }
}

/// The front edge of the hair.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Hairline {
    Straight,
    Rounded,
    WidowsPeak,
    /// Temples cut back — the M of a man in his thirties
    Receding,
}

/// Lower-face hair, when grown.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Beard {
    Stubble,
    Boxed,
    Full,
    Goatee,
    Chinstrap,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Moustache {
    Thin,
    Chevron,
    Handlebar,
    Walrus,
}

/// The bones nobody shares: where the big planes of THIS skull sit.
///
/// The morphs in [`Morph`] push features around on a face whose scaffolding
/// — cheekbone height, jaw corner, crown shape, philtrum — used to be the
/// same for every man, which is why a squad read as one face in wigs. These
/// axes move the scaffolding itself. All in −1..1 except where noted.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Structure {
    /// Cheekbone height: high Slavic cheekbones vs low-slung ones
    pub zygo_dy: f32,
    /// Height of the hollow below the cheekbones
    pub sub_dy: f32,
    /// Where the skull is widest: high-crowned vs low, wide temples
    pub temple_dy: f32,
    /// Width gradient: forehead-dominant (+) vs jaw-dominant (−)
    pub taper: f32,
    /// Top of the head: 0 flat and square, 1 domed
    pub crown_round: f32,
    /// Chin tip: pointed (−) vs broad and blunt (+)
    pub chin_point: f32,
    /// Philtrum length: mouth close under the nose (−) vs low (+)
    pub philtrum: f32,
    /// Brow line height on the forehead
    pub brow_h: f32,
    /// Nose base height: short (−) vs long (+) nose
    pub nose_y: f32,
    /// Eye line micro-shift, within the viewer's ±1 tolerance
    pub eye_y: f32,
    /// Resting mouth corners: sunny (+) vs dour (−), before aggression
    pub smile: f32,
}

/// Continuous departures from the archetype, all roughly in −2..2.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Morph {
    /// Skull breadth
    pub width: f32,
    /// Jaw breadth relative to the skull
    pub jaw: f32,
    /// Chin breadth
    pub chin_w: f32,
    /// Face length
    pub length: f32,
    /// Cheekbone prominence
    pub cheek: f32,
    /// Chin rounding
    pub round: f32,
    /// Forehead height (hairline up or down)
    pub forehead: f32,
    /// Nose length
    pub nose_len: f32,
    /// Nose breadth
    pub nose_w: f32,
    /// Mouth breadth
    pub mouth_w: f32,
    /// Lip fullness
    pub lip: f32,
    /// Ear size
    pub ear: f32,
    /// Brow thickness
    pub brow_thick: f32,
    /// Inter-ocular distance
    pub eye_spacing: f32,
    /// Outer canthus lift
    pub eye_tilt: f32,
    /// Hooded lids + deep sockets, 0..1
    pub lid_heavy: f32,
    /// Overall eye size, 0.9..1.1
    pub eye_scale: f32,
    /// Brow-to-eye distance
    pub brow_gap: f32,
    /// Skin flush (cheeks, nose), 0..1
    pub redness: f32,
    /// Freckle density, 0..1 (mostly 0)
    pub freckles: f32,
    /// Jaw angle sharpness
    pub jaw_angle: f32,
    /// Brow ridge prominence
    pub brow_ridge: f32,
}

/// Soft tissue and hair develop at different rates on the same skull.
#[derive(Clone, Copy, Debug)]
pub struct Aging {
    pub maturity: f32,
    pub fullness: f32,
    pub lids: f32,
    pub brow: f32,
    pub folds: f32,
    pub recession: f32,
    pub grey: f32,
}

impl Aging {
    fn new(age: u8, width: f32, silver: f32, m: &Morph) -> Self {
        let progress = |start: f32, years: f32| ((age as f32 - start) / years).clamp(0.0, 1.0);
        let fill = progress(17.0, 20.0);
        Self {
            maturity: progress(16.0 + width * 2.0, 11.0),
            fullness: -1.1 + width * 1.2 + fill * (2.4 + width * 0.5),
            lids: progress(22.0 - m.lid_heavy * 3.0, 18.0),
            brow: progress(27.0 + m.brow_ridge * 2.0, 14.0),
            folds: progress(23.0 + m.cheek, 17.0),
            recession: progress(25.0 + width * 3.0, 12.0),
            grey: progress(29.0, 9.0) * (silver * 0.45 + 0.18 * progress(33.0, 5.0)),
        }
    }
}

pub struct Identity {
    pub look: Appearance,
    pub phenotype: Phenotype,
    /// 0 oval, 1 square, 2 round, 3 heart, 4 oblong, 5 diamond,
    /// 6 triangle (jaw-heavy), 7 long angular
    pub face_var: usize,
    pub hair: HairStyle,
    pub hairline: Hairline,
    /// −1 parts on the left, +1 on the right
    pub part_side: f32,
    pub brow_st: usize,
    pub eye_st: usize,
    pub nose_st: usize,
    pub mouth_st: usize,
    /// Seed for the strand/texture jitter that never touches the rng
    pub seed: usize,
    pub marks: usize,
    pub beard: Option<Beard>,
    pub moustache: Option<Moustache>,
    /// Asymmetry offsets (x, y)
    pub asym: (f32, f32),
    pub age: Aging,
    pub morph: Morph,
    pub structure: Structure,
    /// Photographic head tilt in degrees
    pub tilt: f32,
    /// Slight head turn, −1..1: the far side of the face narrows
    pub turn: f32,
}

impl Identity {
    pub fn draw(rng: &mut AppearanceRng, dist: SkinDist, age: u8) -> Identity {
        let look = Appearance::draw(rng, dist);
        let ph = look.phenotype;

        let face_var = rng.range(8);
        let hair = Self::hair(rng, ph, age);
        let brow_st = Self::brow_style(rng, ph);
        let eye_st = Self::eye_style(rng, ph);
        let nose_st = Self::nose_style(rng, ph);
        let mouth_st = Self::mouth_style(rng, ph);
        let seed = rng.range(9999);
        let marks = rng.range(5);
        let (beard, moustache) = Self::facial_hair(rng, ph, age);
        let asym = (rng.frange(-0.8, 0.8), rng.frange(-0.5, 0.5));
        let width = rng.frange(0.0, 1.0);
        let morph = Self::morph(rng);
        let tilt = rng.frange(-3.0, 3.0);
        let turn = rng.frange(-1.0, 1.0);
        let hairline = Self::hairline(rng, age);
        let part_side = if rng.chance(50) { -1.0 } else { 1.0 };
        let silver = rng.frange(0.0, 1.0);

        // The scaffolding axes, drawn LAST off the stream: every draw above
        // keeps the order (and so the value) it had before these existed,
        // and the shared Appearance contract only pins the first draw.
        let structure = Self::structure(rng);

        Identity {
            look,
            phenotype: ph,
            face_var,
            hair,
            hairline,
            part_side,
            brow_st,
            eye_st,
            nose_st,
            mouth_st,
            seed,
            marks,
            beard,
            moustache,
            asym,
            age: Aging::new(age, width, silver, &morph),
            morph,
            structure,
            tilt,
            turn,
        }
    }

    fn hair(rng: &mut AppearanceRng, ph: Phenotype, age: u8) -> HairStyle {
        // Weighted style roll — everyday cuts dominate; statement styles
        // (mohawk, afro, long hair) are rare accents like on a real pitch
        let hair = match rng.range(48) {
            0..=7 => HairStyle::Crop,
            8..=13 => HairStyle::SidePart,
            14..=19 => HairStyle::Medium,
            20..=25 => HairStyle::Buzz,
            26..=30 => HairStyle::SweptBack,
            31..=35 => HairStyle::Fade,
            36..=38 => HairStyle::Curly,
            39..=40 => HairStyle::Afro,
            41..=42 => HairStyle::Long,
            43..=44 => HairStyle::Cornrows,
            45..=46 => HairStyle::Bald,
            _ => HairStyle::FauxHawk,
        };
        // A bald 17-year-old is not a thing — young players keep hair
        let hair = if age <= 23 && hair == HairStyle::Bald {
            HairStyle::Crop
        } else {
            hair
        };
        // Hair texture follows the class: afro/cornrows need tight curls;
        // conversely straight-hair styles don't hold on afro-textured hair
        if ph.afro_hair() {
            match hair {
                HairStyle::SweptBack => HairStyle::Fade,
                HairStyle::Long => HairStyle::Curly,
                HairStyle::SidePart => HairStyle::Crop,
                _ => hair,
            }
        } else {
            match hair {
                HairStyle::Afro => HairStyle::Medium,
                HairStyle::Cornrows => HairStyle::Crop,
                _ => hair,
            }
        }
    }

    fn brow_style(rng: &mut AppearanceRng, ph: Phenotype) -> usize {
        let b_tbl = ph.brow_tbl();
        b_tbl[rng.range(6) % b_tbl.len()]
    }

    fn eye_style(rng: &mut AppearanceRng, ph: Phenotype) -> usize {
        // Eye-shape roll by class family. Epicanthic classes draw monolid/thin
        // forms; the Andean family gets a milder fold; elsewhere open/large
        // forms are the majority so narrow forms stay distinct accents
        if ph.epicanthic() {
            match rng.range(12) {
                0..=5 => 3,
                6..=8 => 5,
                9..=10 => 1,
                _ => 0,
            }
        } else if ph == Phenotype::Andean {
            match rng.range(12) {
                0..=2 => 3,
                3..=4 => 1,
                5..=6 => 5,
                7..=9 => 0,
                10 => 4,
                _ => 6,
            }
        } else {
            match rng.range(12) {
                0..=2 => 0,
                3..=4 => 2,
                5..=6 => 7,
                7 => 1,
                8 => 3,
                9 => 4,
                10 => 5,
                _ => 6,
            }
        }
    }

    fn nose_style(rng: &mut AppearanceRng, ph: Phenotype) -> usize {
        let n_tbl = ph.nose_tbl();
        n_tbl[rng.range(6) % n_tbl.len()]
    }

    fn mouth_style(rng: &mut AppearanceRng, ph: Phenotype) -> usize {
        let m_tbl = ph.mouth_tbl();
        m_tbl[rng.range(5) % m_tbl.len()]
    }

    /// Facial hair by age, scaled by class density: MENA/South Asia carry
    /// the heaviest growth, East Asia the sparsest.
    fn facial_hair(
        rng: &mut AppearanceRng,
        ph: Phenotype,
        age: u8,
    ) -> (Option<Beard>, Option<Moustache>) {
        let (bc, mc): (u8, u8) = match age {
            0..=19 => (0, 0),
            20..=24 => (18, 10),
            25..=29 => (40, 30),
            30..=34 => (55, 42),
            _ => (65, 50),
        };
        let (bn, bd) = ph.beard_mul();
        let bc = ((bc as u16 * bn / bd).min(85)) as u8;
        let mc = ((mc as u16 * bn / bd).min(70)) as u8;
        // Even a zero-percent roll consumes one draw. Keep the adult stream
        // for every birthday so grooming never moves the bones or the pose.
        let grown = rng.chance(bc);
        let lip_hair = rng.chance(mc);
        let beard_v = rng.range(5);
        let mst_v = rng.range(4);
        let beard = grown.then_some(match beard_v {
            0 => Beard::Stubble,
            1 => Beard::Boxed,
            2 => Beard::Full,
            3 => Beard::Goatee,
            _ => Beard::Chinstrap,
        });
        let moustache = lip_hair.then_some(match mst_v {
            0 => Moustache::Thin,
            1 => Moustache::Chevron,
            2 => Moustache::Handlebar,
            _ => Moustache::Walrus,
        });
        (beard, moustache)
    }

    fn morph(rng: &mut AppearanceRng) -> Morph {
        Morph {
            width: rng.frange(-2.2, 2.2),
            jaw: rng.frange(-2.4, 2.4),
            chin_w: rng.frange(-2.0, 2.2),
            length: rng.frange(-2.0, 2.2),
            cheek: rng.frange(-1.5, 1.8),
            round: rng.frange(-1.4, 1.8),
            forehead: rng.frange(-1.7, 1.7),
            nose_len: rng.frange(-1.6, 1.6),
            nose_w: rng.frange(-1.5, 1.5),
            mouth_w: rng.frange(-1.8, 1.8),
            lip: rng.frange(-1.4, 1.4),
            ear: rng.frange(-1.4, 1.4),
            brow_thick: rng.frange(-1.4, 1.6),
            eye_spacing: rng.frange(-2.0, 2.2),
            eye_tilt: rng.frange(-1.6, 1.6),
            lid_heavy: rng.frange(0.0, 1.0),
            eye_scale: rng.frange(0.86, 1.14),
            brow_gap: rng.frange(-1.0, 1.8),
            redness: rng.frange(0.0, 1.0),
            freckles: {
                let f = rng.frange(0.0, 1.0);
                if f > 0.8 { (f - 0.8) * 5.0 } else { 0.0 }
            },
            jaw_angle: rng.frange(-1.5, 1.5),
            brow_ridge: rng.frange(-1.0, 1.0),
        }
    }

    fn hairline(rng: &mut AppearanceRng, age: u8) -> Hairline {
        let hairline = match rng.range(8) {
            0..=2 => Hairline::Rounded,
            3..=4 => Hairline::Straight,
            5 => Hairline::WidowsPeak,
            _ => Hairline::Receding,
        };
        // Recession is a thing that happens to a man, not a thing he is born
        // with; under 26 the M reads as a rounded line
        if age < 26 && hairline == Hairline::Receding {
            Hairline::Rounded
        } else {
            hairline
        }
    }

    fn structure(rng: &mut AppearanceRng) -> Structure {
        Structure {
            zygo_dy: rng.frange(-1.0, 1.0),
            sub_dy: rng.frange(-1.0, 1.0),
            temple_dy: rng.frange(-1.0, 1.0),
            taper: rng.frange(-1.0, 1.0),
            crown_round: rng.frange(0.0, 1.0),
            chin_point: rng.frange(-1.0, 1.0),
            philtrum: rng.frange(-1.0, 1.0),
            brow_h: rng.frange(-1.0, 1.0),
            nose_y: rng.frange(-1.0, 1.0),
            eye_y: rng.frange(-1.0, 1.0),
            smile: rng.frange(-1.0, 1.0),
        }
    }

    /// Deterministic per-strand jitter in 0..1 that never consumes the RNG
    /// stream, so adding a strand somewhere never moves a feature elsewhere.
    pub fn jitter(&self, i: usize, k: usize) -> f32 {
        let mut h = (self.seed + i * 7919 + k * 104_729) as u64;
        h ^= h >> 17;
        h = h.wrapping_mul(0x9E37_79B9_7F4A_7C15);
        h ^= h >> 29;
        (h % 10_000) as f32 / 10_000.0
    }

    /// The same jitter centred on zero: −1..1.
    pub fn jitter_signed(&self, i: usize, k: usize) -> f32 {
        self.jitter(i, k) * 2.0 - 1.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aging_is_bounded_and_grooming_respects_minimum_ages() {
        for seed in 0..128 {
            let draw =
                |age| Identity::draw(&mut AppearanceRng::new(seed), SkinDist::default(), age);
            let mut last = draw(0).age;
            for years in 0..=u8::MAX {
                let id = draw(years);
                let a = id.age;
                for (prev, value) in [
                    (last.maturity, a.maturity),
                    (last.lids, a.lids),
                    (last.brow, a.brow),
                    (last.folds, a.folds),
                    (last.recession, a.recession),
                    (last.grey, a.grey),
                ] {
                    assert!((0.0..=1.0).contains(&value));
                    assert!((0.0..0.12).contains(&(value - prev)));
                }
                assert!((-1.1..=3.0).contains(&a.fullness));
                assert!((0.0..0.15).contains(&(a.fullness - last.fullness)));
                if years < 20 {
                    assert_eq!((id.beard, id.moustache), (None, None));
                }
                if years <= 23 {
                    assert_ne!(id.hair, HairStyle::Bald);
                }
                if years < 26 {
                    assert_ne!(id.hairline, Hairline::Receding);
                    assert_eq!(a.recession, 0.0);
                }
                if years < 30 {
                    assert_eq!(a.grey, 0.0);
                }
                last = a;
            }
        }
    }

    #[test]
    fn birthdays_keep_the_same_player_and_palette() {
        let dist = SkinDist::default();
        for player in (0..256).chain([2_000_265_953, u32::MAX]) {
            let draw = |age| Identity::draw(&mut AppearanceRng::new(player), dist, age);
            let adult = draw(26);
            let palette = Appearance::of(player, dist);
            for age in 16..=41 {
                let id = draw(age);
                assert!(id.phenotype == palette.phenotype);
                assert_eq!(
                    (id.look.skin, id.look.hair, id.look.eyes),
                    (palette.skin, palette.hair, palette.eyes)
                );
                assert_eq!(
                    (id.face_var, id.brow_st, id.eye_st, id.nose_st, id.mouth_st),
                    (
                        adult.face_var,
                        adult.brow_st,
                        adult.eye_st,
                        adult.nose_st,
                        adult.mouth_st
                    )
                );
                assert_eq!(
                    (id.seed, id.marks, id.asym, id.tilt, id.turn, id.part_side),
                    (
                        adult.seed,
                        adult.marks,
                        adult.asym,
                        adult.tilt,
                        adult.turn,
                        adult.part_side
                    )
                );
                assert_eq!(id.morph, adult.morph, "seed {player} age {age}");
                assert_eq!(id.structure, adult.structure);
            }
        }
    }
}
