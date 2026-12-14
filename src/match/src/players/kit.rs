use crate::app::config::Rgba;
use crate::app::config::{PlayerInfo, TeamColors, ViewerConfig};
use crate::art::textures::{Beard, FaceLayout, FaceLook, Textures};
use crate::players::body::BodyParts;
use crate::render::color::Color;
use glam::Vec3;
use std::cmp::Ordering;
mod fabric;
pub(crate) mod uniforms;
use fabric::Fabric;
use shared::Palette;

/// Adjacent material tiles share one draw. Leave a full texel of guard
/// space even in the final 8x8 mip.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Swatch {
    Skin,
    Shirt,
    Trim,
    Shorts,
    Socks,
}

impl Swatch {
    pub const SPAN: usize = 5;

    fn slot(self) -> usize {
        match self {
            Swatch::Skin => 0,
            Swatch::Shirt => 1,
            Swatch::Trim => 2,
            Swatch::Shorts => 3,
            Swatch::Socks => 4,
        }
    }

    pub fn map(self, [u, v]: [f32; 2]) -> [f32; 2] {
        let inset = |f: f32| 0.125 + 0.75 * f.clamp(0., 1.);
        [
            (self.slot() as f32 + inset(u)) / Self::SPAN as f32,
            inset(v),
        ]
    }

    #[cfg(test)]
    pub fn contains(self, uv: [f32; 2]) -> bool {
        let local = uv[0] * Self::SPAN as f32 - self.slot() as f32;
        (0.1249..=0.8751).contains(&local) && (0.1249..=0.8751).contains(&uv[1])
    }

    const ROUGHNESS: [f32; Self::SPAN] = [0.62, 0.80, 0.78, 0.82, 0.88];
}

/// The colours one side takes the field in.
struct Strip {
    shirt: Color,
    shorts: Color,
    socks: Color,
    /// Ink for the printed number: whichever of black or white the shirt can
    /// actually carry.
    print: Color,
    /// Collar and cuffs. Every kit ever made has trim on the neck and the
    /// sleeves, and it is the detail that separates a football shirt from a
    /// coloured shape at any range a face is legible from.
    trim: Color,
}

impl Strip {
    /// A club's own colours: the shirt as registered, and shorts in the club's
    /// contrasting colour — the one its badge and lettering use.
    fn outfield(colors: &TeamColors, fallback: Color) -> Self {
        let shirt = colors.background_color(fallback);
        let contrast = colors.foreground_color(Color::WHITE);
        // A club whose two colours sit close together (claret on red, say) would
        // otherwise field a player in one flat silhouette.
        let shorts = if Self::separation(shirt, contrast) > 0.20 {
            contrast
        } else if Self::luminance(shirt) > 0.42 {
            Wardrobe::DARK
        } else {
            Wardrobe::LIGHT
        };
        let print = Self::print_for(shirt);
        Strip {
            shirt,
            shorts,
            // Socks in the shirt colour: down among twenty-two pairs of legs it
            // is the last place the eye can still pick a side out.
            socks: shirt,
            print,
            // The club's second colour if it can be seen against the first at
            // the width of a collar, which is a harder test than the shorts
            // have to pass — a band two centimetres wide either contrasts or
            // is not there at all.
            trim: if Self::separation(shirt, contrast) > 0.35 {
                contrast
            } else {
                print
            },
        }
    }

    fn print_for(shirt: Color) -> Color {
        if Self::luminance(shirt) > 0.42 {
            Wardrobe::DARK
        } else {
            Wardrobe::LIGHT
        }
    }

    /// A keeper is the one player who has to be told apart from everybody on
    /// the pitch, so their colours come from neither club.
    fn keeper(shirt: Color) -> Self {
        Strip {
            shirt,
            shorts: Wardrobe::DARK,
            socks: Wardrobe::DARK,
            print: Self::print_for(shirt),
            trim: Self::print_for(shirt),
        }
    }

    fn luminance(color: Color) -> f32 {
        let rgb = color;
        0.2126 * rgb.red + 0.7152 * rgb.green + 0.0722 * rgb.blue
    }

    fn separation(first: Color, second: Color) -> f32 {
        (first.red - second.red).abs()
            + (first.green - second.green).abs()
            + (first.blue - second.blue).abs()
    }
}

/// How a footballer wears his hair. One mesh each, bar the first — a shaved
/// head is the scalp itself, with the stubble drawn onto the face texture.
///
/// Written down as a type rather than an index because the mesh table and the
/// face texture both have to be told, and they disagree about what "no hair"
/// means: one wants nothing hung on the head and the other wants a wash of
/// colour over the top of it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum HairStyle {
    Shaved,
    Crop,
    Short,
    Mop,
}

impl HairStyle {
    pub fn index(self) -> usize {
        match self {
            HairStyle::Shaved => 0,
            HairStyle::Crop => 1,
            HairStyle::Short => 2,
            HairStyle::Mop => 3,
        }
    }
}

/// The parts of a footballer's appearance that have nothing to do with the
/// club: height, skin, hair, face and boots.
///
/// The ones that carry no meaning — how he is built, how he runs, what
/// colour his boots are — are cut from the player's id, so a squad reads as
/// eleven individuals and looks the same every time the match is replayed.
///
/// COLOURING is not one of those. Skin, hair and eyes arrive already decided
/// on [`PlayerInfo`], because they mean something: they follow the man's
/// nationality, and the country table that says so lives on the server. A
/// hash was picking them here, which is why a Nigerian back four used to take
/// the field in four unrelated complexions, none of them the one on the
/// player's own profile page.
pub struct Complexion;

/// Shared rest shapes. Neither index depends on the club, lineup or camera.
#[derive(Clone, Copy, Default, Debug, Eq, PartialEq)]
pub struct Profile {
    pub head: usize,
    pub build: usize,
}

impl Profile {
    pub const HEADS: usize = 6;
    pub const BUILDS: usize = 2;

    pub fn of(id: u32) -> Self {
        Self {
            head: Complexion::hash(id ^ 0x64ab_373d) as usize % Self::HEADS,
            build: Complexion::hash(id ^ 0xe152_8b65) as usize % Self::BUILDS,
        }
    }
}

impl Complexion {
    const BOOTS: [Color; 4] = [
        Color::srgb(0.06, 0.06, 0.07),
        Color::srgb(0.92, 0.93, 0.95),
        Color::srgb(0.86, 0.15, 0.24),
        Color::srgb(0.55, 0.90, 0.24),
    ];

    fn boots(id: u32) -> usize {
        ((Self::hash(id) >> 16) % Self::BOOTS.len() as u32) as usize
    }

    /// Where this player sits on each of the shared ramps.
    ///
    /// Clamped rather than trusted. The number came over the wire, and an
    /// index past the end of the table would take the whole match down on the
    /// frame the wardrobe was built.
    pub fn skin(player: &PlayerInfo) -> usize {
        (player.skin as usize).min(Palette::SKIN.len() - 1)
    }

    pub fn hair(player: &PlayerInfo) -> usize {
        (player.hair as usize).min(Palette::HAIR.len() - 1)
    }

    pub fn eyes(player: &PlayerInfo) -> usize {
        (player.eyes as usize).min(Palette::EYES.len() - 1)
    }

    /// The entry of the shared skin ramp nearest a colour read off a real
    /// picture of the player.
    ///
    /// The ramps are what his neck, his arms and the cap on his head are
    /// painted in. When a photograph turns up, the nationality-drawn entry is
    /// a guess and the picture is the answer — so the guess is replaced by
    /// whichever entry of the same ramp sits closest to what the picture
    /// says, which keeps every player on the shared materials the renderer
    /// batches by. See [`crate::players::portrait::Portraits::attach`].
    pub fn nearest_skin(tone: Vec3) -> usize {
        Self::nearest(&Palette::SKIN, tone)
    }

    fn nearest(ramp: &[&str], tone: Vec3) -> usize {
        ramp.iter()
            .enumerate()
            .min_by(|(_, left), (_, right)| {
                let distance = |hex: &str| {
                    let entry = Self::tone(hex);
                    Vec3::new(entry.red, entry.green, entry.blue).distance_squared(tone)
                };
                distance(left)
                    .partial_cmp(&distance(right))
                    .unwrap_or(Ordering::Equal)
            })
            .map(|(index, _)| index)
            .unwrap_or(0)
    }

    /// One entry of a shared table as a colour. They are written as `#rrggbb`
    /// because the other renderer puts them straight into an SVG attribute;
    /// this side parses each of them once, when the wardrobe is built.
    fn tone(hex: &str) -> Color {
        Rgba::hex(hex)
            .map(Color::from)
            // Unreachable with a table that parses, which the test at the
            // bottom of this file is there to keep true.
            .unwrap_or(Color::srgb(0.85, 0.66, 0.51))
    }

    /// Everything about a player's face that is his and not his club's.
    ///
    /// The colours come off the team sheet; the rest is drawn off SALTED
    /// hashes rather than off further bits of one hash: it has thirty-two
    /// bits and several traits already spoken for, and two features cut from
    /// overlapping bits are correlated — every blond would end up with the
    /// same beard.
    pub fn face(player: &PlayerInfo) -> FaceLook {
        let id = player.id;
        FaceLook {
            skin: Self::tone(Palette::SKIN[Self::skin(player)]),
            hair: Self::tone(Palette::HAIR[Self::hair(player)]),
            eyes: Self::tone(Palette::EYES[Self::eyes(player)]),
            // Brows carry as much of a face's expression as the eyes under
            // them, and they are the feature that survives longest as the head
            // minifies — so this is the one that most needs to vary.
            brow: 0.55 + Self::trait_of(id, 0x9E37) as f32 / 222.0,
            beard: match Self::trait_of(id, 0xB5C1) {
                0..46 => Beard::Clean,
                46..72 => Beard::Stubble,
                72..84 => Beard::Goatee,
                _ => Beard::Full,
            },
            shaved: Self::hair_style(id) == HairStyle::Shaved,
        }
    }

    pub fn layout(id: u32) -> FaceLayout {
        BodyParts::layout(Profile::of(id).head, Self::height(id) / Self::build(id))
    }

    pub fn hair_style(id: u32) -> HairStyle {
        match Self::trait_of(id, 0x2545) {
            0..12 => HairStyle::Shaved,
            12..50 => HairStyle::Crop,
            50..82 => HairStyle::Short,
            _ => HairStyle::Mop,
        }
    }

    /// A 0..99 draw for one trait of one player, independent of every other.
    fn trait_of(id: u32, salt: u32) -> u32 {
        Self::hash(id ^ salt) % 100
    }

    /// **How long a stride he takes**, as a multiplier on the distance the
    /// run cycle covers per step.
    ///
    /// The single biggest reason a squad reads as one animation played
    /// twenty-two times: `Actors::STRIDE` was a global, so every player on
    /// the pitch had the same cadence at the same speed — and cadence is
    /// what the eye actually picks a runner out by, far more than his
    /// height or his colour. A loping centre-half and a scurrying winger
    /// covering the same ground at the same pace were drawn taking the same
    /// number of steps to do it.
    ///
    /// Blended with `height`, because leg length really does set most of
    /// it, plus an independent salt for the rest — two men of a height do
    /// not run alike. Roughly 0.86 to 1.16.
    pub fn stride(id: u32) -> f32 {
        let legs = (Self::height(id) - 1.008) * 1.30;
        let own = Self::trait_of(id, 0x7F4A) as f32 / 100.0 - 0.5;
        (1.0 + legs + own * 0.16).clamp(0.84, 1.20)
    }

    /// How much he BOUNCES doing it — the amplitude of the whole run cycle,
    /// hips, knees and arms together.
    ///
    /// Some players run low and economical, some pick their knees up. It is
    /// deliberately a separate hash from [`Self::stride`]: a short choppy
    /// stride with a high knee is a real runner and so is its opposite, and
    /// cutting both from the same bits would only ever produce two kinds of
    /// player instead of four.
    pub fn spring(id: u32) -> f32 {
        0.86 + Self::trait_of(id, 0xC13B) as f32 / 360.0
    }

    /// **How bent he runs at the elbow**, −1 nearly straight to +1 folded
    /// tight — and **how far forward he carries himself**, on the same
    /// scale.
    ///
    /// Both used to be [`Self::carriage`], which also sets how wide he holds
    /// his arms, which of them does more and where in the cycle he starts:
    /// nine things off one hash, so the squad varied along a single axis and
    /// a man who ran with his arms wide always also ran bent and leaning.
    /// That is exactly the argument [`Self::spring`] makes against cutting
    /// the stride from the carriage, and it applies to every one of them —
    /// one hash gives two kinds of runner and four independent hashes give
    /// sixteen.
    pub fn elbows(id: u32) -> f32 {
        Self::trait_of(id, 0x51C7) as f32 / 50.0 - 1.0
    }

    pub fn lean(id: u32) -> f32 {
        Self::trait_of(id, 0x2E8D) as f32 / 50.0 - 1.0
    }

    /// **How far his feet point out when he runs**, in radians.
    ///
    /// Skewed rather than centred: nobody runs pigeon-toed to speak of and
    /// plenty of footballers run at twenty-five degrees, so the draw is
    /// mostly positive with a small tail the other way. The rest of the
    /// squad's spread is amplitudes of one cycle; this is a shape, and it is
    /// on the part of him nearest the camera.
    pub fn toes(id: u32) -> f32 {
        Self::trait_of(id, 0x9B04) as f32 / 380.0 - 0.03
    }

    /// …and how fast he ticks over standing still — breathing, shifting his
    /// weight. Twenty-two men breathing in unison is its own kind of robot.
    pub fn tempo(id: u32) -> f32 {
        0.80 + Self::trait_of(id, 0x3D9E) as f32 / 250.0
    }

    /// **How he stands once he has stopped**, −1..1: below zero he brings
    /// his feet together and rests on one leg, above it he stays on the
    /// stride he pulled up on, and the further above the wider the stagger.
    ///
    /// The stride phase used to freeze wherever the ground ran out, so the
    /// stance a man ended up in was whatever the last frame of a run left
    /// him — a third of all stops with one foot still coming through. A
    /// stop is a step taken deliberately, and which step is his.
    pub fn stance(id: u32) -> f32 {
        Self::trait_of(id, 0x4D2F) as f32 / 50.0 - 1.0
    }

    /// **How he takes a goal**, as a 0..99 draw — hands on his head, on his
    /// hips, bent over his knees, or arms hanging.
    ///
    /// Its own salt rather than a sign off [`Self::carriage`], which is what
    /// it used to be. Carriage already drives how wide he holds his arms,
    /// how bent his elbows are and where in the run cycle he starts, so a
    /// reaction cut from it is not an independent fact about the man: every
    /// player who runs with his arms wide reacts to conceding the same way,
    /// and the correlation is exactly what
    /// `no_two_players_run_alike` exists to keep out of the squad.
    pub fn reaction(id: u32) -> u32 {
        Self::trait_of(id, 0x6A11)
    }

    /// Multiplier on the model's height. Spans roughly 1.70 m to 1.92 m
    /// against the 1.79 m base — the real range of a senior squad, from a
    /// pocket winger to a centre-half.
    ///
    /// Was ±4%, which is 1.72-1.86 and far too tight to tell anyone apart
    /// at broadcast camera distance.
    pub fn height(id: u32) -> f32 {
        0.950 + ((Self::hash(id) >> 20) % 116) as f32 / 1000.0
    }

    /// Multiplier on the model's GIRTH — width and depth, independent of
    /// height.
    ///
    /// Every player used to be one mesh under a uniform scale, so the whole
    /// squad had an identical build and differed only in size and colour.
    /// Two footballers of the same height are not the same shape: one is a
    /// whippet and one is built like a bouncer, and applied to x and z only
    /// this separates them without a second mesh. It widens the shoulders
    /// and the hips and thickens every limb together, which is exactly what
    /// build means.
    ///
    /// Drawn from the top bits of the hash so it is independent of height —
    /// tall players are not systematically broad.
    pub fn build(id: u32) -> f32 {
        0.930 + ((Self::hash(id) >> 26) % 64) as f32 / 440.0
    }

    /// How a player carries himself, −1..1 and fixed for the match.
    ///
    /// Feeds arm width, elbow flex and forward lean, and offsets where in
    /// the run cycle he starts. Without it all twenty-two run one identical
    /// animation in phase with each other, which no amount of modelling
    /// will stop looking mechanical.
    pub fn carriage(id: u32) -> f32 {
        ((Self::hash(id) >> 12) % 200) as f32 / 100.0 - 1.0
    }

    /// Which foot he kicks with, −1 left and +1 right.
    ///
    /// Only ever consulted for a player striking a ball from a standstill —
    /// one on the move swings whichever leg was coming through anyway. About
    /// one in four is left-footed, which is roughly the real proportion.
    pub fn footedness(id: u32) -> f32 {
        if (Self::hash(id) >> 4).is_multiple_of(4) {
            -1.0
        } else {
            1.0
        }
    }

    /// Consecutive player ids have to land on unrelated appearances, and squad
    /// lists number their players consecutively.
    fn hash(id: u32) -> u32 {
        let mut hash = id.wrapping_mul(2_654_435_761);
        hash ^= hash >> 15;
        hash = hash.wrapping_mul(2_246_822_519);
        hash ^ (hash >> 13)
    }
}

/// The materials one player wears. Handles only — most of them are shared
/// with the rest of the squad.
#[derive(Clone)]
pub struct Outfit<M> {
    pub profile: Profile,
    /// Every stitch of the strip that is nobody's skin — shirt with its
    /// collar, shorts, socks with their turnover — as ONE sheeted material
    /// per strip. The parts that used to wear shirt, trim, shorts and socks
    /// separately are merged meshes now, each region pointed at its
    /// [`Swatch`].
    pub kit: M,
    /// The same sheet with this player's own complexion in the skin slot,
    /// for the merged parts that show both cloth and the man inside it — a
    /// sleeved arm, a thigh with the leg of the shorts on it. Shared by
    /// everybody of his strip and tone.
    pub limb: M,
    /// Which of the four strips he is wearing, kept so the portrait repaint
    /// can ask [`Wardrobe::limb_sheet`] for the same strip in the
    /// photographed tone — see [`crate::players::body::DressedFlesh`].
    pub strip: usize,
    pub boots: M,
    pub skin: M,
    /// The head, which is his own: his complexion until his picture arrives
    /// and lands on this very material — see [`crate::players::portrait`].
    pub face: M,
    pub hands: M,
    pub hair: M,
    pub hair_style: HairStyle,
    /// `None` for a player the team sheet gave no shirt number, and for one
    /// whose name has nothing the shirt printer can set.
    pub number: Option<M>,
    pub name: Option<M>,
    /// The same name as a walk-out plate: inverted, and so a material of its
    /// own rather than the one above. `None` on the same terms as `name`.
    pub name_front: Option<M>,
}

pub struct Wardrobe;

impl Wardrobe {
    const LIGHT: Color = Color::srgb(0.91, 0.92, 0.94);
    const DARK: Color = Color::srgb(0.10, 0.11, 0.15);
    /// Keeper strips, home then away. Neither belongs to a club: a keeper has
    /// to be told apart from twenty outfielders, from the other keeper, and
    /// from the grass they are standing on.
    ///
    /// Both yellow, which is the goalkeeper colour — the away keeper used to
    /// be magenta. They are two SHADES of it rather than one, because the
    /// second constraint above is real: with the lens pulled back, both
    /// penalty areas can be in frame at once. Bright yellow and a
    /// green-tinted one read as the same colour from the stand and stay
    /// separable side by side, which is exactly what kit rules do with a
    /// keeper clash.
    ///
    /// The green-yellow is deliberately the AWAY one: it is the weaker of the
    /// two against grass, and the away keeper is the one at the far end.
    const KEEPERS: [Color; 2] = [Color::srgb(0.98, 0.84, 0.10), Color::srgb(0.80, 0.88, 0.18)];
    const GLOVES: Color = Color::srgb(0.88, 0.90, 0.94);
    const HOME_FALLBACK: Color = Color::srgb(0.0, 0.19, 0.49);
    const AWAY_FALLBACK: Color = Color::srgb(0.70, 0.25, 0.0);

    fn strip_index(player: &PlayerInfo) -> usize {
        match (player.is_goalkeeper(), player.is_home) {
            (false, true) => 0,
            (false, false) => 1,
            (true, true) => 2,
            (true, false) => 3,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn player(skin: u8, hair: u8, eyes: u8) -> PlayerInfo {
        PlayerInfo {
            id: 1,
            shirt_number: 9,
            first_name: "Jay-Jay".to_string(),
            last_name: "Okocha".to_string(),
            position: "ST".to_string(),
            is_home: true,
            starting: true,
            skin,
            hair,
            eyes,
            photo: None,
            face: None,
        }
    }

    /// Every entry of the shared tables has to survive the trip through
    /// `Srgba::hex`, because the fallback in [`Complexion::tone`] would put a
    /// whole ramp of complexions on one colour without saying so.
    #[test]
    fn shapes_follow_the_player_independently_of_order_and_palette() {
        let mut combinations = [[false; Profile::BUILDS]; Profile::HEADS];
        for id in 100..356 {
            let shape = Profile::of(id);
            combinations[shape.head][shape.build] = true;
            let info = PlayerInfo {
                id,
                ..player(4, 2, 1)
            };
            assert_eq!(Complexion::skin(&info), 4);
            assert_eq!(Complexion::hair(&info), 2);
            assert_eq!(Complexion::eyes(&info), 1);
        }
        assert!(combinations.into_iter().flatten().all(|seen| seen));
        for start in [100, 200] {
            let starters: Vec<_> = (start..start + 11).map(Profile::of).collect();
            let mut seen = [false; Profile::HEADS];
            for index in [4, 6, 8, 1, 0, 3, 5, 10, 7, 2, 9] {
                let profile = Profile::of(start + index as u32);
                assert_eq!(profile, starters[index]);
                seen[profile.head] = true;
            }
            assert!(seen.into_iter().filter(|v| *v).count() >= 4);
        }
    }

    #[test]
    fn starter_and_replacement_keep_their_own_painted_faces() {
        use crate::players::body::Grain;
        let mut sheets = Vec::new();
        for (id, starting, skin) in [(100, true, 3), (117, false, 8)] {
            let info = PlayerInfo {
                id,
                starting,
                ..player(skin, 1, 0)
            };
            let layout = Complexion::layout(id);
            let look = Complexion::face(&info);
            let sheet = Textures::face_sheet(&layout, &look, None, Grain::FULL);
            let (image, pixels) = sheet.levels().next().unwrap();
            let row = |y: f32| ((y - layout.foot) / layout.span * image.height as f32) as usize;
            let at = |x: usize, y: usize| pixels[4 * (image.width as usize * y + x)];
            let eye = row(layout.eyes);
            let front = image.width as usize / 4;
            let darkest = (eye - 1..=eye + 1)
                .flat_map(|y| (front + 7..front + 20).map(move |x| at(x, y)))
                .min()
                .unwrap();
            assert!(darkest < at(front, row(layout.eyes - 0.022)));
            assert_eq!(look.skin, Complexion::tone(Palette::SKIN[skin as usize]));
            sheets.push(pixels.to_vec());
        }
        assert_ne!(sheets[0], sheets[1]);
    }

    #[test]
    fn every_shared_colour_parses() {
        for hex in Palette::SKIN
            .iter()
            .chain(Palette::HAIR.iter())
            .chain(Palette::EYES.iter())
        {
            assert!(Rgba::hex(hex).is_some(), "{hex} is not a colour");
        }
    }

    /// The indices arrive over the wire from a page this crate does not
    /// compile with, so a bad one has to land somewhere rather than index
    /// past the end of a table.
    #[test]
    fn an_index_off_the_end_of_a_ramp_lands_on_the_last_entry() {
        let stray = player(200, 200, 200);
        assert_eq!(Complexion::skin(&stray), Palette::SKIN.len() - 1);
        assert_eq!(Complexion::hair(&stray), Palette::HAIR.len() - 1);
        assert_eq!(Complexion::eyes(&stray), Palette::EYES.len() - 1);
        // And the face built off them is still a face.
        let look = Complexion::face(&stray);
        assert_eq!(look.skin, Complexion::tone(Palette::SKIN[11]));
    }

    /// A sheet is the flat kit colours by other means, so the texel a merged
    /// shirt samples has to BE the shirt colour the separate material carried
    /// — to the one sRGB byte the trip through a texture costs. A sheet that
    /// drifted would repaint every merged part on the pitch and nothing else
    /// would notice: the materials compile, the batches draw, the club just
    /// comes out in the wrong colours.
    #[test]
    fn the_sheet_answers_in_the_strips_own_colours() {
        let colors = TeamColors {
            background: "#132257".to_string(),
            foreground: "#ffffff".to_string(),
        };
        let strip = Strip::outfield(&colors, Wardrobe::HOME_FALLBACK);
        let texture = Fabric::sheet(Some([
            Complexion::tone(Palette::SKIN[3]),
            strip.shirt,
            strip.trim,
            strip.shorts,
            strip.socks,
        ]));
        let (sheet, data) = texture.levels().next().unwrap();
        // Compare the entire wearable region, including highlights and folds.
        let texel = |swatch: Swatch| {
            let tile = sheet.height as usize;
            let mut sum = Vec3::ZERO;
            let mut count = 0;
            for y in tile / 8..tile * 7 / 8 {
                for x in tile / 8..tile * 7 / 8 {
                    let i = (swatch.slot() * tile + x + sheet.width as usize * y) * 4;
                    sum += Vec3::new(data[i] as f32, data[i + 1] as f32, data[i + 2] as f32);
                    count += 1;
                }
            }
            let mean = sum / (255. * count as f32);
            Color::srgb(mean.x, mean.y, mean.z)
        };
        let close = |painted: Color, worn: Color| {
            (painted.red - worn.red).abs() < 0.029
                && (painted.green - worn.green).abs() < 0.029
                && (painted.blue - worn.blue).abs() < 0.029
        };
        assert!(
            close(texel(Swatch::Shirt), strip.shirt),
            "the shirt drifted"
        );
        assert!(close(texel(Swatch::Trim), strip.trim), "the trim drifted");
        assert!(
            close(texel(Swatch::Shorts), strip.shorts),
            "the shorts drifted"
        );
        assert!(
            close(texel(Swatch::Socks), strip.socks),
            "the socks drifted"
        );
        assert!(
            close(texel(Swatch::Skin), Complexion::tone(Palette::SKIN[3])),
            "the skin drifted"
        );
    }

    /// …and the surface strip keeps each cloth's own roughness where the
    /// separate materials wrote it, in the green channel the standard
    /// material reads.
    #[test]
    fn the_roughness_strip_holds_each_cloths_grain() {
        let texture = Fabric::sheet(None);
        let (strip, data) = texture.levels().next().unwrap();
        for (swatch, wanted) in [
            (Swatch::Skin, 0.62f32),
            (Swatch::Shirt, 0.80),
            (Swatch::Shorts, 0.82),
            (Swatch::Socks, 0.88),
        ] {
            let tile = strip.height as usize;
            let painted = data
                .as_chunks::<4>()
                .0
                .iter()
                .take(tile * strip.width as usize)
                .enumerate()
                .filter(|(index, _)| index / tile % Swatch::SPAN == swatch.slot())
                .map(|(_, texel)| texel[1] as f32)
                .sum::<f32>()
                / (255. * (tile * tile) as f32);
            assert!(
                (painted - wanted).abs() < 0.012,
                "{painted} where {wanted} belongs"
            );
            assert!(data.as_chunks::<4>().0.iter().all(|texel| texel[2] == 0));
        }
    }

    /// Two players from opposite ends of the world are not the same colour,
    /// and two players with the same nationality-derived indices ARE — which
    /// is exactly what the id hash this replaced could not do.
    #[test]
    fn colouring_follows_the_team_sheet_not_the_id() {
        let nigerian = player(9, 0, 0);
        let norwegian = player(0, 8, 3);
        assert_ne!(
            Complexion::face(&nigerian).skin,
            Complexion::face(&norwegian).skin
        );

        let mut same = player(9, 0, 0);
        same.id = 4_000_001;
        assert_eq!(
            Complexion::face(&nigerian).skin,
            Complexion::face(&same).skin
        );
        assert_eq!(
            Complexion::face(&nigerian).hair,
            Complexion::face(&same).hair
        );
    }
}
