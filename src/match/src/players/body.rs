use bevy::asset::RenderAssetUsages;
use bevy::camera::visibility::DynamicSkinnedMeshBounds;
use bevy::ecs::relationship::RelatedSpawnerCommands;
use bevy::mesh::Indices;
use bevy::mesh::VertexAttributeValues;
use bevy::mesh::skinning::{SkinnedMesh, SkinnedMeshInverseBindposes};
use bevy::prelude::*;
use bevy::render::render_resource::PrimitiveTopology;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

use crate::app::bill::MemoryBill;
use crate::app::quality::Tier;
use crate::art::textures::FaceLayout;
use crate::players::actors::Actors;
use crate::players::kit::{Outfit, Profile, Swatch};
use tailoring::{Part, Worn};

mod build;
use build::Variants;
mod dive;
mod garment;
mod head;
pub(crate) use head::Head;
#[cfg(test)]
mod hand_review;
pub mod tailoring;

/// One cross-section of a body part: an ellipse of half-widths `x` (across the
/// body) and `z` (front to back) at height `y`, in the part's own space, and
/// how far the section as a whole sits FORWARD of the part's own axis.
///
/// That last number is what stops every part being a body of revolution. A
/// head is not a barrel: the chin and the brow stand in front of the ear line
/// and the occiput hangs a good three centimetres behind it. Neither is a
/// chest, or a seat, or a calf. Without an offset the only shape a profile can
/// describe is a tube, which is exactly what a figure assembled out of them
/// reads as — and no amount of extra rings fixes it, because the problem is
/// the symmetry rather than the resolution.
#[derive(Clone, Copy)]
struct Ring {
    y: f32,
    x: f32,
    z: f32,
    offset: f32,
    /// How SQUARE the section is: 2 is a true ellipse, and above that the
    /// outline fills out toward the corners of the box that bounds it.
    ///
    /// The second thing that stops a part being a barrel, and the one the
    /// offset cannot say. An ellipse is the section of a bottle. A ribcage is
    /// flat across the front and flat across the back and turns hard at the
    /// sides, a shoulder is nearly a slab, and a leg of a pair of shorts is
    /// cloth hanging in a rounded box — none of them ellipses, and all of them
    /// drawn as one here until now. What that reads as, on a torso, is a
    /// smooth blown shape with no bones in it, which is most of what makes a
    /// figure look like a moulded toy rather than a person in a shirt.
    ///
    /// The semi-axes are untouched at any value: `x` is still exactly the
    /// half-width and `z` still exactly the half-depth, so every measurement
    /// taken along an axis — and every part derived from another — means the
    /// same thing it did. Only the quarters between them move.
    edge: f32,
}

impl Ring {
    /// A plain ellipse, which is what most of a body is.
    const ROUNDED: f32 = 2.0;

    const fn oval(y: f32, x: f32, z: f32) -> Self {
        Ring {
            y,
            x,
            z,
            offset: 0.0,
            edge: Self::ROUNDED,
        }
    }

    /// An ellipse carried `offset` metres in front of the axis.
    const fn set(y: f32, x: f32, z: f32, offset: f32) -> Self {
        Ring {
            y,
            x,
            z,
            offset,
            edge: Self::ROUNDED,
        }
    }

    /// …and the same, squared off by `edge` — see the field.
    const fn squared(y: f32, x: f32, z: f32, offset: f32, edge: f32) -> Self {
        Ring {
            y,
            x,
            z,
            offset,
            edge,
        }
    }

    /// The point `angle` round this section, as (across, forward) in the
    /// part's own space, with the offset already in it.
    ///
    /// The Lamé curve |x/a|^edge + |z/b|^edge = 1, walked by angle. Vertices
    /// bunch toward the corners as the section squares off, which is where a
    /// lathe wants them: the corner is the only part of a squared section
    /// whose curvature the eye can pick out.
    /// How far out a point lies in units of this section: 1.0 is exactly on
    /// it.
    ///
    /// The inverse of [`Ring::at`] along a ray, and the only honest ruler for
    /// a section that is not an ellipse — measured as an ellipse, a point
    /// sitting on a squared-off corner reads as 8% proud of a surface it is
    /// in fact touching.
    fn radius(self, across: f32, forward: f32) -> f32 {
        let side = (across / self.x).abs();
        let along = ((forward - self.offset) / self.z).abs();
        (side.powf(self.edge) + along.powf(self.edge)).powf(1.0 / self.edge)
    }

    fn at(self, angle: f32) -> (f32, f32) {
        let (sin, cos) = angle.sin_cos();
        if (self.edge - Self::ROUNDED).abs() < 1e-3 {
            return (cos * self.x, self.offset + sin * self.z);
        }
        let bulge = 2.0 / self.edge;
        (
            cos.signum() * cos.abs().powf(bulge) * self.x,
            self.offset + sin.signum() * sin.abs().powf(bulge) * self.z,
        )
    }

    /// The section `t` of the way from this one to `other`, on the smooth
    /// curve that also passes through the sections either side of them.
    ///
    /// Catmull-Rom on the radii, straight on `y`. A radius is clamped at zero
    /// because a curve is free to overshoot and a profile that pinches to a
    /// point — the crown of a head, the tip of a nose — would otherwise come
    /// back out the far side as an inside-out spike.
    fn through(self, before: Ring, next: Ring, after: Ring, t: f32) -> Ring {
        let curve = |a: f32, b: f32, c: f32, d: f32| {
            0.5 * ((2.0 * b)
                + (c - a) * t
                + (2.0 * a - 5.0 * b + 4.0 * c - d) * t * t
                + (3.0 * b - a - 3.0 * c + d) * t * t * t)
        };
        Ring {
            y: self.y + (next.y - self.y) * t,
            x: curve(before.x, self.x, next.x, after.x).max(0.0),
            z: curve(before.z, self.z, next.z, after.z).max(0.0),
            offset: curve(before.offset, self.offset, next.offset, after.offset),
            // Straight, not splined. A curve through four squarenesses is free
            // to overshoot below 2, and an `edge` under 2 is not a rounder
            // section — it is a four-pointed star.
            edge: self.edge + (next.edge - self.edge) * t,
        }
    }

    /// The section `t` of the way from this one to `other`.
    fn lerp(self, other: Ring, t: f32) -> Ring {
        Ring {
            y: self.y + (other.y - self.y) * t,
            x: self.x + (other.x - self.x) * t,
            z: self.z + (other.z - self.z) * t,
            offset: self.offset + (other.offset - self.offset) * t,
            edge: self.edge + (other.edge - self.edge) * t,
        }
    }

    /// The same section, `swell` metres bigger all round.
    ///
    /// How everything worn ON a body part is derived from the part itself —
    /// hair off the skull, a collar off the shirt — rather than written out
    /// again as its own list of numbers that then has to be kept in step.
    fn swollen(self, swell: f32) -> Ring {
        Ring {
            y: self.y,
            x: self.x + swell,
            z: self.z + swell,
            offset: self.offset,
            edge: self.edge,
        }
    }

    /// The section a cap of hair takes over this one: `swell` metres proud
    /// across and behind, and `clearance` metres SHORT of the front.
    ///
    /// The two have to be separate. Setting a hair ring back the obvious way —
    /// shifting the whole ellipse — buries the forehead and drags the back of
    /// the cap out behind the skull by the same amount, which at the height of
    /// the ears is a mullet. What a hairline actually is, is the cap coming
    /// forward over the top of the head while the FRONT of it stays behind the
    /// face; only the front edge moves.
    fn capped(self, swell: f32, clearance: f32) -> Ring {
        let front = self.offset + self.z - clearance;
        let back = self.offset - self.z - swell;
        let mut cap = Ring {
            y: self.y,
            x: self.x + swell,
            z: ((front - back) * 0.5).max(1e-3),
            offset: (front + back) * 0.5,
            edge: self.edge,
        };
        // Once the cap is meant to be OVER the head rather than buried in it,
        // make sure it actually is.
        //
        // The two ellipses do not share a centre — the cap's is pushed back to
        // put its front edge where the hairline wants it — so giving each axis
        // the margin it was asked for does not contain the skull between the
        // axes. The shortfall is under a millimetre and it shows: a ring of
        // bare scalp comes through the hair at the crown, forty-five degrees
        // round from the face, and every player takes the field wearing a
        // tonsure. Measured round the section rather than reasoned about,
        // because reasoning about it is exactly what missed it.
        if clearance <= 0.0 {
            let mut worst: f32 = 1.0;
            for step in 0..16 {
                let (across, along) = self.at(TAU * step as f32 / 16.0);
                worst = worst.max(cap.radius(across, along));
            }
            cap.x *= worst;
            cap.z *= worst;
        }
        cap
    }
}

/// One muscle under a surface: a smooth swell in (angle, height) space, or —
/// negative — the furrow between two of them.
///
/// **A [`Ring`] is convex, so a lathe of them cannot say a spine.** It cannot
/// say a sternum, or the two heads of a calf, or a shoulder blade either,
/// because every one of those is a groove or a rise at ONE bearing while the
/// section it lives on keeps its width at the others. The profile decides what
/// shape a part is; this decides what is going on underneath it — and without
/// the second a figure reads as a pressurised balloon in the shape of a man
/// however carefully the first is drawn, which is a thing no amount of extra
/// rings has ever fixed.
///
/// `bearing` and `spread` are PARAMETER angles round the section, the same
/// ones [`Ring::at`] is walked by — so on a squared-off section they reach
/// further round than they would on an ellipse, exactly as a printed arc does
/// (see [`BodyParts::NUMBER_ARC`]).
#[derive(Clone, Copy)]
struct Swell {
    /// Where round the part it is centred: −π/2 is the back of a man, π/2 his
    /// front.
    bearing: f32,
    /// How far either side of that it reaches before it has faded to nothing.
    spread: f32,
    /// The band of the profile it lives on, in the part's own space. It rises
    /// and falls over the outer third of that at each end, so what is between
    /// them is a LENGTH of muscle rather than a single high point.
    from: f32,
    to: f32,
    /// How far the surface moves in the middle of it, in metres.
    ///
    /// Cloth shows about half the relief of the body under it, so a shirt
    /// takes three millimetres where bare skin would take six. Everything here
    /// is small enough that displacing the surface along its own radius rather
    /// than along its normal is a difference nothing can see.
    depth: f32,
}

impl Swell {
    const fn over(bearing: f32, spread: f32, from: f32, to: f32, depth: f32) -> Self {
        Swell {
            bearing,
            spread,
            from,
            to,
            depth,
        }
    }
}

/// Everything going on under the surface of one part: its [`Swell`]s, summed.
#[derive(Clone, Copy)]
struct Relief(&'static [Swell]);

impl Relief {
    /// A part whose profile is the whole of its shape.
    const SMOOTH: Relief = Relief(&[]);

    /// How much of a swell's band is spent climbing into it at each end.
    const SHOULDER: f32 = 0.3;

    /// How much of each END OF THE PART the relief fades out over.
    ///
    /// ⚠ Not taste: [`Sculptor::cap`] closes a loft on the ring as WRITTEN, so
    /// a rim pushed out by a swell and a cap that has not been is a crack in
    /// the model rather than a shading fault.
    const ENDS: f32 = 0.06;

    /// How far out the surface moves at `angle`, on the ring at `y`, `along`
    /// of the way up the part.
    ///
    /// Read on the WRAPPED angle, so the two halves of a lathe's texture seam
    /// — the same point written down twice — are displaced identically and
    /// the normal weld in [`Sculptor::build`] still has something to weld.
    fn at(self, angle: f32, y: f32, along: f32) -> f32 {
        if self.0.is_empty() {
            return 0.0;
        }
        let ends = Self::fade(along / Self::ENDS) * Self::fade((1.0 - along) / Self::ENDS);
        if ends <= 0.0 {
            return 0.0;
        }
        ends * self
            .0
            .iter()
            .map(|swell| {
                let turn = (angle - swell.bearing).rem_euclid(TAU);
                let turn = if turn > PI { turn - TAU } else { turn };
                let round = Self::fade(1.0 - turn.abs() / swell.spread);
                let band = (y - swell.from) / (swell.to - swell.from);
                let rise =
                    Self::fade(band / Self::SHOULDER) * Self::fade((1.0 - band) / Self::SHOULDER);
                swell.depth * round * rise
            })
            .sum::<f32>()
    }

    /// The clamped smoothstep the rest of the crate is written with. Flat at
    /// both ends, which is why two of them multiplied together — and a pair of
    /// those multiplied again — still leave a surface with no crease in it.
    fn fade(t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    }
}

/// **How finely a footballer is cut**, as the four numbers that decide it.
///
/// These were `const`s until 2026-09-01, and the comment that justified their
/// last raise said the frame is spent per-ENTITY rather than per-triangle — so
/// a finer lathe "is paid for once in memory". That was measured on an RTX
/// 3080 Ti, and it was measured before the raise it was quoted to license: a
/// census the same day put one outfielder at **377,024 triangles** against the
/// ~33,000 on record, and the twenty-two at some eight million a frame.
///
/// On the card it was measured on, eight million triangles is a rounding
/// error. On the integrated part in a desktop Ryzen — two compute units
/// borrowing the CPU's memory — it is the whole frame, and it is invisible to
/// both of the mechanisms that exist to rescue a slow machine:
/// [`Quality`](crate::app::quality::Quality)'s sampling tier and
/// [`Stage`](crate::app::stage::Stage)'s resolution ladder both spend pixels,
/// and vertex cost does not care how many pixels there are. So the machine
/// gets a coarser lathe instead, decided once, before anything is cut.
///
/// It is free to decide and it cannot hitch: [`BodyParts`] is built once at
/// startup, after [`Quality::probe`](crate::app::quality::Quality::probe) has
/// already run, and every one of these meshes is shared by all twenty-two.
/// Unlike the sampling tier, nothing here re-specialises a render pipeline.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Grain {
    /// Sides around each ring of an ordinary part.
    sides: usize,
    /// …and around a head, which is not the same question — see
    /// [`Self::FULL`].
    head_sides: usize,
    /// …and around the small round parts, such as fingers.
    blob_sides: usize,
    /// Rings lathed between each pair a profile is authored with.
    curve: usize,
    /// How far apart the shirt and the shorts are sampled, in millimetres —
    /// see `garment::surface`, which draws them out of a field rather than off
    /// a lathe.
    cloth: u32,
    /// **How large a sheet a man's PHOTOGRAPH is painted onto**, in texels a
    /// side.
    ///
    /// The one entry here that is not geometry, and it is here because it is
    /// the same decision: how much of a footballer this machine is being asked
    /// to hold. A photographed face is a square sheet with a full mip chain —
    /// 341 KiB at 256, 85 at 128 — and there is one per man, so it is the
    /// largest per-player allocation in the squad and the only part of a
    /// player that grows with the team sheet rather than being shared.
    ///
    /// See [`Textures::face_sheet`](crate::art::textures::Textures), which is
    /// the only reader, and [`Self::SPARE`] for what a phone gets.
    face: u32,
}

impl Grain {
    /// What a machine with a graphics card of its own draws: exactly the
    /// figure this crate has always cut, down to the vertex.
    ///
    /// The four counts and why each is what it is:
    ///
    /// - **`sides` 128.** Not the silhouette — a squared-off section
    ///   ([`Ring::edge`]) carries most of its curvature in four corners, so a
    ///   count that reads smooth on an ellipse chamfers visibly there, and the
    ///   corners of a chest and a pair of shorts are where the eye looks for
    ///   the shape. A [`Swell`] is also a few millimetres deep over thirty
    ///   degrees of turn, which is a handful of facets to describe a whole
    ///   muscle with unless there are some to spare.
    /// - **`head_sides` 128.** At sixteen the front of a skull was four
    ///   vertices wide, an eye landed between two of them and the texture
    ///   sheared across the facets. A face is a photograph wrapped onto a
    ///   lathe and it is the one surface anybody looks AT.
    /// - **`curve` 8**, which rises WITH `sides` rather than after it: a mesh
    ///   fine round and coarse along looks worse than one evenly coarse,
    ///   because the crease runs the other way and a ribbed limb reads as
    ///   readily as a faceted one.
    /// - **`blob_sides` 48** for a keeper's
    ///   digits, which are centimetres across.
    /// - **`face` 256**, which is the sheet a photograph needs to still be a
    ///   picture of a particular man rather than a tinted smudge — the whole
    ///   argument is at
    ///   [`Textures::face_sheet`](crate::art::textures::Textures).
    pub const FULL: Grain = Grain {
        sides: 128,
        head_sides: 128,
        blob_sides: 48,
        curve: 8,
        cloth: 10,
        face: 256,
    };

    /// What an integrated part draws.
    ///
    /// **The head is deliberately not cut as far as the rest**, and it is the
    /// one number here that is not simply "less". Everything else on a
    /// footballer is a shape; his face is a picture, wrapped on a lathe by
    /// [`BodyParts::face_layout`], and the failure it degrades into is not a
    /// coarser silhouette but a sheared photograph. Sixty-four still puts
    /// sixteen vertices across the front of a skull.
    ///
    /// The rest is cut hard, because the argument for the full count is an
    /// argument about a camera at arm's length — [`CameraFlight`] can be flown
    /// there, and the crease between two facets is what reads as *assembled
    /// out of parts* when it is. At a broadcast distance a thigh is a
    /// centimetre of screen, and a machine that cannot hold the refresh rate
    /// is not being asked to choose between a smooth thigh and a faceted one.
    /// It is being asked to choose between a faceted thigh and a slideshow.
    ///
    /// The face SHEET is cut in half as well, and that one is not about the
    /// picture at all — 256 squared with its mip chain is 341 KiB per man
    /// where 128 is 85, which over a squad of thirty-six is nine megabytes on
    /// a device that is killed for holding too much. It costs a photograph
    /// looked at from the gantry nothing: at that range a head is a few dozen
    /// pixels across and the sheet was already several times what the screen
    /// could show. It is legible when the camera is flown to arm's length,
    /// which is the trade [`Grain`] makes everywhere else too.
    ///
    /// Measured over the part list this cuts one outfielder from 377,024
    /// triangles to 76,864, and the squad from ~8.3 M to ~1.69 M.
    ///
    /// ⚠ The second figure said "a little over 60,000" and the third "~1.3 M",
    /// and both were stale — the part list had moved under them. Counted off
    /// the same walk [`BodyParts::triangles`] makes, which is the figure the
    /// frame-cost line prints, so the two cannot drift apart again without one
    /// of them being obviously wrong on screen.
    pub const SPARE: Grain = Grain {
        sides: 48,
        head_sides: 64,
        blob_sides: 16,
        curve: 4,
        cloth: 20,
        face: 128,
    };

    /// What a footballer is drawn at from the gantry, where he is a hundred
    /// pixels tall and a thigh is a few of them. The face sheet is never cut
    /// at this grain: a man is painted once, at the finest grain his machine
    /// draws, and wears that sheet at every grain.
    pub const FAR: Grain = Grain {
        sides: 20,
        head_sides: 32,
        blob_sides: 8,
        curve: 2,
        cloth: 30,
        face: 128,
    };

    /// Every grain, finest first.
    pub const ALL: [Grain; 3] = [Self::FULL, Self::SPARE, Self::FAR];

    /// **On-screen heights, in pixels, at which a figure is cut one grain
    /// coarser**: the first between [`Self::FULL`] and [`Self::SPARE`], the
    /// second between [`Self::SPARE`] and [`Self::FAR`]. Measured from the
    /// turf to his crown, at [`Physique::STATURE`].
    ///
    /// Each is where the coarser cut's outline first moves by half a pixel
    /// on about one pixel of his in two thousand (`measure_grain_boundaries`).
    /// From the gantry at rest a man is 60 to 150 pixels tall on a 1080-row
    /// target, so the far grain is what a broadcast frame is mostly made of.
    const COARSER_BELOW: [f32; 2] = [400.0, 180.0];
    /// How far either side of a boundary a figure has to be before he
    /// crosses it, as a share of the boundary, so a man the camera is
    /// holding at the boundary is not re-cut every frame.
    const HYSTERESIS: f32 = 0.15;

    /// **The finest grain this machine draws**: a figure filling the screen
    /// is cut at this, and one further off coarser ([`Self::at_height`]).
    ///
    /// One decision, taken from the same tier that decides the sampling, so a
    /// machine cannot end up coarsely lathed and multisampled or the other way
    /// round. See [`Quality`](crate::app::quality::Quality), which explains how
    /// the tier itself is arrived at.
    ///
    /// Overridable by the page (`?grain=spare`) — see
    /// [`ViewerConfig::grain`](crate::app::config::ViewerConfig), and why a
    /// decision nobody can try the other side of is a decision nobody can
    /// check.
    pub fn of(tier: Tier, asked: Option<&str>) -> Grain {
        match asked {
            Some("full") => Self::FULL,
            Some("spare") => Self::SPARE,
            Some("far") => Self::FAR,
            _ => match tier {
                Tier::Multisampled => Self::FULL,
                Tier::PostProcessed => Self::SPARE,
            },
        }
    }

    /// Where this grain stands in [`Self::ALL`], finest first.
    pub fn rank(self) -> usize {
        Self::ALL
            .iter()
            .position(|grain| *grain == self)
            .expect("every grain is one of ALL")
    }

    /// This grain and every coarser one: what a squad whose finest is this
    /// one is cut at, finest first.
    pub fn and_coarser(self) -> &'static [Grain] {
        &Self::ALL[self.rank()..]
    }

    /// **The grain a figure `pixels` tall is cut at**, when he is cut at this
    /// one now and `finest` is the finest his machine draws.
    pub fn at_height(self, pixels: f32, finest: Grain) -> Grain {
        let mut rank = self.rank().max(finest.rank());
        while rank + 1 < Self::ALL.len()
            && pixels < Self::COARSER_BELOW[rank] * (1.0 - Self::HYSTERESIS)
        {
            rank += 1;
        }
        while rank > finest.rank()
            && pixels > Self::COARSER_BELOW[rank - 1] * (1.0 + Self::HYSTERESIS)
        {
            rank -= 1;
        }
        Self::ALL[rank]
    }

    /// How many triangles a whole squad comes to at this grain — twenty
    /// outfielders and two keepers, for the console line at bring-up.
    ///
    /// Reported rather than inferred, because the entire reason this struct
    /// exists is that a geometry budget nobody prints is a geometry budget
    /// that grows elevenfold without anybody noticing.
    pub fn describe(&self) -> String {
        format!(
            "sides {}, head {}, blob {}, curve {}, cloth {} mm, face {}",
            self.sides, self.head_sides, self.blob_sides, self.curve, self.cloth, self.face
        )
    }

    /// How large a photographed face sheet this grain is painted onto, in
    /// texels a side. The one figure here that leaves the lathe — see
    /// [`Self::face`].
    pub fn face(&self) -> u32 {
        self.face
    }
}

/// Lathes stacked ellipses into a closed, smooth-shaded mesh.
///
/// Every part of a footballer — a thigh, the torso, a skull — is a tube through
/// a handful of cross-sections, so one lathe covers the whole model and the
/// shapes stay editable as a list of numbers rather than as geometry. Nothing
/// here is loaded from disk: a glTF character would cost more to ship than the
/// entire viewer.
struct Sculptor {
    positions: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    indices: Vec<u32>,
    /// Pairs of vertices that are the same point on the surface, written twice
    /// so the texture can have a seam. See [`Sculptor::loft`].
    seams: Vec<(u32, u32)>,
    /// Sides around each ring of THIS part. A limb and a head do not want the
    /// same number: nobody has ever looked at a shin, and a face is the one
    /// surface on the pitch the eye goes to first.
    sides: usize,
    /// What is under this part's surface — see [`Relief`].
    relief: Relief,
}

impl Sculptor {
    fn new(sides: usize, relief: Relief) -> Self {
        Sculptor {
            positions: Vec::new(),
            uvs: Vec::new(),
            indices: Vec::new(),
            seams: Vec::new(),
            sides,
            relief,
        }
    }

    /// A part described by its profile, from either end.
    fn part(grain: Grain, rings: &[Ring]) -> Mesh {
        Self::part_at(grain, rings, grain.sides)
    }

    /// Close a descending limb profile with a hemisphere about its last ring.
    /// Sampling the cap by angle keeps it round at the pole, where splining
    /// a few radii down to zero would leave a pointed end. The cap is part of
    /// the limb surface, so there is no intersecting ball or flat joint rim.
    fn rounded_limb(grain: Grain, rings: &[Ring], relief: Relief) -> Mesh {
        let mut profile = Self::curved(grain, rings);
        let end = *rings.last().expect("a limb has a profile");
        for step in 1..=3 * grain.curve {
            let angle = FRAC_PI_2 * step as f32 / (3 * grain.curve) as f32;
            let (down, radius) = angle.sin_cos();
            profile.push(Ring::set(
                end.y - end.z * down,
                end.x * radius.max(0.0),
                end.z * radius.max(0.0),
                end.offset,
            ));
        }
        Self::lathe(&profile, grain.sides, relief)
    }

    /// The same, at a chosen resolution.
    fn part_at(grain: Grain, rings: &[Ring], sides: usize) -> Mesh {
        Self::modelled(grain, rings, sides, Relief::SMOOTH)
    }

    /// …and the same again with muscle under it: the profile says what shape
    /// the part is and the [`Relief`] what is going on beneath its surface.
    fn modelled(grain: Grain, rings: &[Ring], sides: usize, relief: Relief) -> Mesh {
        Self::lathe(&Self::curved(grain, rings), sides, relief)
    }

    /// And a profile that is ALREADY dense, lathed as written.
    ///
    /// For anything sampled off another part rather than authored — the hair
    /// and the sock's turnover — where the samples are millimetres apart and
    /// running a curve through them again would triple the triangles for a
    /// shape that is already the curve.
    fn lathe(rings: &[Ring], sides: usize, relief: Relief) -> Mesh {
        let mut sculptor = Sculptor::new(sides, relief);
        sculptor.loft(rings, Vec3::ZERO);
        sculptor.build()
    }

    /// A profile resampled through a smooth curve — see [`Grain::FULL`].
    ///
    /// Catmull-Rom through the control points, on the RADII only: `y` is the
    /// variable the profile is a function of rather than part of its shape,
    /// and splining it would let a section overshoot its neighbours and leave
    /// the list no longer ascending, which is the one thing
    /// [`Sculptor::section`] cannot survive.
    ///
    /// Everything derived from a part must come through here too, or the
    /// derivation is measuring a shape the mesh does not have — which is also
    /// why the grain has to be carried in rather than read off a constant: a
    /// derivation resampled at one fineness and lathed at another is measuring
    /// a shape the mesh does not have in a second, quieter way.
    fn curved(grain: Grain, rings: &[Ring]) -> Vec<Ring> {
        if rings.len() < 3 {
            return rings.to_vec();
        }
        let last = rings.len() - 1;
        let mut out = Vec::with_capacity(last * grain.curve + 1);
        for span in 0..last {
            let before = rings[span.saturating_sub(1)];
            let start = rings[span];
            let end = rings[span + 1];
            let after = rings[(span + 2).min(last)];
            for step in 0..grain.curve {
                out.push(start.through(before, end, after, step as f32 / grain.curve as f32));
            }
        }
        out.push(rings[last]);
        out
    }

    /// Two parts as one mesh, for a pair that never move relative to each
    /// other and are painted the same colour.
    ///
    /// Not a modelling convenience — a cost one. Every mesh on a player is an
    /// entity, and the viewer's frame is spent almost entirely per-entity:
    /// measured on a machine where the pitch renders identically at 720p and
    /// at 4K, twenty-two players cost 2.3 ms of a 3.9 ms frame and the whole
    /// of that is Bevy walking, extracting and submitting their seven hundred
    /// parts. Anything rigidly fixed to its parent and wearing its parent's
    /// material is therefore an entity bought for nothing, and belongs in the
    /// parent's buffer instead — see the fingers in [`BodyParts::hand`].
    ///
    /// Both sides come out of [`Self::build`], so they carry the same
    /// attributes in the same order and the merge cannot fail.
    fn joined(mut base: Mesh, fixed: Mesh) -> Mesh {
        base.merge(&fixed)
            .expect("every sculpted part carries position, normal and UV");
        base
    }

    /// The same, for a piece that has to be turned and carried into place
    /// first: a finger off a knuckle, a thumb off the side of a palm.
    ///
    /// A lathe can only be built about its own axis, and five digits pointing
    /// five different ways are five axes. They are still ONE mesh, though,
    /// because they never move relative to the hand on an outfield player —
    /// which is the whole reason they can be afforded at all. See
    /// [`Self::joined`] for what an entity costs.
    fn placed(base: Mesh, part: Mesh, at: Transform) -> Mesh {
        Self::joined(base, part.transformed_by(at))
    }

    /// Keep the lathe's longitudinal coordinate and its split wrap seam.
    fn clad(mut part: Mesh, swatch: Swatch) -> Mesh {
        let Some(VertexAttributeValues::Float32x2(uvs)) = part.attribute_mut(Mesh::ATTRIBUTE_UV_0)
        else {
            unreachable!()
        };
        for uv in uvs {
            *uv = swatch.map(*uv);
        }
        part
    }

    /// Several parts as one mesh, each region wearing its own swatch of the
    /// sheet — a shirt with its collar, a thigh with the leg of the shorts
    /// over it.
    ///
    /// The other half of the [`Self::joined`] argument, for the pairs it
    /// could not reach: parts rigidly fixed to their parent that were
    /// entities ONLY because they wore a different colour. A sleeve, a cuff,
    /// a collar, a shorts leg and a sock turnover per player came to eleven
    /// entities each — two hundred and thirty over a match, every one paying
    /// the full per-entity toll of transform, visibility, extraction and a
    /// validated WebGL2 draw, for cloth that has never once moved against the
    /// limb it is sewn to.
    fn outfitted(parts: Vec<(Mesh, Swatch)>) -> Mesh {
        let mut parts = parts.into_iter();
        let (first, swatch) = parts.next().expect("an outfit has at least one part");
        let mut whole = Self::clad(first, swatch);
        for (part, swatch) in parts {
            whole
                .merge(&Self::clad(part, swatch))
                .expect("every sculpted part carries position, normal and UV");
        }
        whole
    }

    /// The cross-section a profile has at `y`, interpolated between the two
    /// rings either side of it and clamped at both ends.
    ///
    /// Wants an ASCENDING profile, which the two it is used on — the skull and
    /// the shirt — both are. Everything derived from a part rather than
    /// written out again comes through here.
    fn section(rings: &[Ring], y: f32) -> Ring {
        let last = rings.len() - 1;
        if y <= rings[0].y {
            return Ring { y, ..rings[0] };
        }
        for step in 0..last {
            let (below, above) = (rings[step], rings[step + 1]);
            if y <= above.y {
                let span = (above.y - below.y).max(f32::EPSILON);
                return below.lerp(above, (y - below.y) / span);
            }
        }
        Ring { y, ..rings[last] }
    }

    /// A band lathed over an existing profile — a collar over a shirt —
    /// between two heights.
    fn band(rings: &[Ring], from: f32, to: f32, steps: usize, swell: f32) -> Vec<Ring> {
        (0..=steps)
            .map(|step| {
                let y = from + (to - from) * step as f32 / steps as f32;
                Self::section(rings, y).swollen(swell)
            })
            .collect()
    }

    /// A curved sheet lying ON the surface of a lathed part: the panel a
    /// shirt number or a name is printed on.
    ///
    /// It has to be curved. A flat rectangle wide enough to carry a number
    /// stands the better part of four centimetres proud of the shirt at its
    /// corners, because a torso's cross-section falls away fast — which is
    /// what made the number read as a card pinned to a footballer rather than
    /// as something printed on him. Sampling the shirt's own profile puts the
    /// ink on the shirt.
    ///
    /// `bearing` is the angle its middle sits at (−π/2 is the back), `arc` how
    /// far round it wraps, and `lift` how far clear of the cloth it floats so
    /// the two never fight for depth.
    ///
    /// It takes the shirt's [`Relief`] as well as its profile, and for the
    /// same reason it takes the profile at all: a number printed on a back
    /// with a spine down it follows the spine, and a panel that floated four
    /// millimetres off a section the cloth no longer has would be a
    /// millimetre UNDER the shoulder blade it is printed across.
    fn decal(
        rings: &[Ring],
        relief: Relief,
        centre: f32,
        height: f32,
        bearing: f32,
        arc: f32,
        lift: f32,
    ) -> Mesh {
        /// Rows down the panel: the profile it follows is narrowing the whole
        /// way, so the panel is a saddle rather than a cylinder — and the
        /// cloth under it is no longer a lathe either, so the grid has to be
        /// fine enough to sit on a [`Swell`] as well as on a section.
        const ROWS: usize = 12;
        const COLUMNS: usize = 32;

        let mut sculptor = Sculptor::new(0, Relief::SMOOTH);
        let foot = rings[0].y;
        let span = (rings[rings.len() - 1].y - foot).max(f32::EPSILON);
        for row in 0..=ROWS {
            // 0 at the TOP: image rows are written top down, and this is the
            // one place in the crate where a lathe's own bottom-up `v` would
            // print the text upside down.
            let down = row as f32 / ROWS as f32;
            let y = centre + height * (0.5 - down);
            let section = Self::section(rings, y).swollen(lift);
            let along = (y - foot) / span;
            for column in 0..=COLUMNS {
                let across = column as f32 / COLUMNS as f32;
                // Left to right as the panel is READ, which is the opposite
                // way round the body: seen from behind, a player's right is on
                // the reader's left.
                let angle = bearing + (0.5 - across) * arc;
                let (side, forward) = section.at(angle);
                let (out, deep) = (side, forward - section.offset);
                let push = relief.at(angle, y, along) / out.hypot(deep).max(1e-6);
                sculptor
                    .positions
                    .push([side + out * push, y, forward + deep * push]);
                sculptor.uvs.push([across, down]);
            }
        }

        let stride = COLUMNS as u32 + 1;
        for row in 0..ROWS as u32 {
            for column in 0..COLUMNS as u32 {
                let top_left = row * stride + column;
                let top_right = top_left + 1;
                let bottom_left = top_left + stride;
                let bottom_right = bottom_left + 1;
                // Wound so the face points AWAY from the body: rows descend
                // and columns run against the lathe's own winding, and the two
                // reversals cancel back to the order `loft` uses.
                sculptor.indices.extend_from_slice(&[
                    top_left,
                    bottom_left,
                    top_right,
                    top_right,
                    bottom_left,
                    bottom_right,
                ]);
            }
        }
        sculptor.build()
    }

    fn loft(&mut self, rings: &[Ring], offset: Vec3) {
        if rings.len() < 2 {
            return;
        }
        // Wound as though the profile always climbed, so a part described from
        // the top down — which every limb is — still ends up with its faces
        // pointing outward.
        let mut profile = rings.to_vec();
        if profile[0].y > profile[profile.len() - 1].y {
            profile.reverse();
        }

        let base = self.positions.len() as u32;
        let foot = profile[0].y;
        let span = (profile[profile.len() - 1].y - foot).max(f32::EPSILON);
        // One vertex more per ring than there are sides: the last one sits on
        // top of the first but carries `u = 1` instead of `u = 0`.
        //
        // Closing the ring back onto vertex zero — which this used to do — is
        // free right up until a part carries a texture, and then the last
        // facet interpolates from 0.97 back to 0.0 and squeezes the ENTIRE
        // image into one strip a few millimetres wide. Nothing lathed was
        // textured before the face was, so the seam had never shown.
        let stride = self.sides as u32 + 1;
        for ring in &profile {
            let along = (ring.y - foot) / span;
            for side in 0..=self.sides {
                let angle = TAU * side as f32 / self.sides as f32;
                let (across, forward) = ring.at(angle);
                // The relief pushes along the section's OWN radius rather than
                // along the part's axis: a section is carried in front of that
                // axis (see [`Ring::offset`]), so a displacement measured from
                // the axis would slide a swell round the surface as well as
                // out of it — and on a head, where the offset is a third of
                // the depth, that is the difference between a temple and an
                // ear. A ring pinched to a point has no radius and takes no
                // relief, which is what the crown of a skull and the pole of a
                // shoulder cap both want.
                let (out, deep) = (across, forward - ring.offset);
                let push = self.relief.at(angle, ring.y, along) / out.hypot(deep).max(1e-6);
                self.positions.push([
                    offset.x + across + out * push,
                    offset.y + ring.y,
                    offset.z + forward + deep * push,
                ]);
                self.uvs.push([side as f32 / self.sides as f32, along]);
            }
        }
        // The two halves of that seam are the same point on the model, so they
        // have to end up with the same normal — otherwise the split shows as a
        // hard crease straight down the side of every part.
        for step in 0..profile.len() as u32 {
            let row = base + step * stride;
            self.seams.push((row, row + self.sides as u32));
        }

        for step in 0..profile.len() as u32 - 1 {
            for side in 0..self.sides as u32 {
                let a = base + step * stride + side;
                let b = a + 1;
                let d = a + stride;
                let c = d + 1;
                self.indices.extend_from_slice(&[a, d, b, b, d, c]);
            }
        }

        self.cap(profile[0], offset, false);
        self.cap(profile[profile.len() - 1], offset, true);
    }

    /// Closes one end of a loft. Skipped where the profile has already pinched
    /// to a point, as the crown of a head does.
    fn cap(&mut self, ring: Ring, offset: Vec3, upward: bool) {
        if ring.x.abs() < 1e-4 && ring.z.abs() < 1e-4 {
            return;
        }
        let hub = self.positions.len() as u32;
        self.positions
            .push([offset.x, offset.y + ring.y, offset.z + ring.offset]);
        self.uvs.push([0.5, 0.5]);
        for side in 0..self.sides {
            let angle = TAU * side as f32 / self.sides as f32;
            let (across, forward) = ring.at(angle);
            self.positions
                .push([offset.x + across, offset.y + ring.y, offset.z + forward]);
            self.uvs
                .push([0.5 + angle.cos() * 0.5, 0.5 + angle.sin() * 0.5]);
        }

        let sides = self.sides as u32;
        for side in 0..sides {
            let next = (side + 1) % sides;
            if upward {
                self.indices
                    .extend_from_slice(&[hub, hub + 1 + next, hub + 1 + side]);
            } else {
                self.indices
                    .extend_from_slice(&[hub, hub + 1 + side, hub + 1 + next]);
            }
        }
    }

    /// Smooth normals from the faces meeting at each vertex. Ring vertices are
    /// shared the whole way round, so shading runs continuously over a limb;
    /// the caps carry their own copies, which keeps their rims crisp.
    fn build(self) -> Mesh {
        let mut normals = vec![Vec3::ZERO; self.positions.len()];
        for triangle in self.indices.as_chunks::<3>().0 {
            let corners = [
                Vec3::from(self.positions[triangle[0] as usize]),
                Vec3::from(self.positions[triangle[1] as usize]),
                Vec3::from(self.positions[triangle[2] as usize]),
            ];
            // Left unnormalised on purpose: the cross product's length is twice
            // the triangle's area, which is the weighting a smooth normal wants.
            let face = (corners[1] - corners[0]).cross(corners[2] - corners[0]);
            for index in triangle {
                normals[*index as usize] += face;
            }
        }
        // The UV seam is one point on the surface written down twice, so each
        // copy has only picked up the faces on its own side of the join. Add
        // them together and both get the whole neighbourhood back.
        for (first, second) in &self.seams {
            let shared = normals[*first as usize] + normals[*second as usize];
            normals[*first as usize] = shared;
            normals[*second as usize] = shared;
        }

        let normals: Vec<[f32; 3]> = normals
            .into_iter()
            .map(|normal| normal.try_normalize().unwrap_or(Vec3::Y).to_array())
            .collect();

        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uvs)
        .with_inserted_indices(Indices::U32(self.indices))
    }
}

/// Where a footballer's joints sit, in metres above the turf. Both the meshes
/// and the rig that hangs them together read these, so the model can be made
/// taller or leggier by editing one block of numbers.
pub struct Physique;

impl Physique {
    pub const HIP: f32 = 0.95;
    pub const HIP_SPREAD: f32 = 0.088;
    pub const THIGH: f32 = 0.455;
    pub const SHIN: f32 = 0.455;
    /// The ankle, in the shin's own space — and therefore where the boot
    /// hangs, since the boot mesh is modelled about that point (its sole is
    /// 38 mm below it).
    ///
    /// One constant instead of the literal that used to be repeated at all
    /// three sites that walk the leg: the renderer, the software preview
    /// and the skeleton tests. They have to agree, and a number written
    /// down three times does not stay agreed — see the note on
    /// `Physique::CRADLE`.
    pub const ANKLE: Vec3 = Vec3::new(0.0, -Self::SHIN + 0.005, 0.035);
    /// Ankle joint to the sole of the boot, the same figure `skeleton::boot`
    /// and [`Self::underside`] measure the turf against.
    pub const SOLE: f32 = 0.038;
    /// Hip joint to the sole of the boot, straight-legged: the lever a
    /// stride swings through.
    ///
    /// It is what turns ground covered into an angle at the hip and back again,
    /// so it is the crossing between the stride model in
    /// [`crate::players::actors::Actors::stride_of`] and the geometry here —
    /// and, like [`Self::CRADLE`], a number that has to be one number.
    pub const LEG: f32 = Self::THIGH + Self::SHIN - 0.005 + Self::SOLE;
    /// Hip to the base of the neck.
    pub const TORSO: f32 = 0.58;
    /// Shoulder sockets sit inside the chest, beneath the sloping shoulder.
    /// Together with the sleeve cap this gives a 46 cm shoulder span without
    /// making the deltoids look like separate pads.
    pub const SHOULDER: f32 = 0.470;
    pub const SHOULDER_SPREAD: f32 = 0.164;
    pub const UPPER_ARM: f32 = 0.30;
    pub const FOREARM: f32 = 0.26;
    /// Crown to turf. Only the name plates want this, to size themselves
    /// against the player they belong to.
    pub const STATURE: f32 = 1.79;

    /// Where a goalkeeper holds the ball once he has gathered it, in his own
    /// space and before his build is applied.
    ///
    /// Not a free choice. It is worked forward down the arm from the shoulder
    /// socket through [`Joint::CRADLE_SHOULDER`] and [`Joint::CRADLE_ELBOW`],
    /// which put the wrists at (±0.184, 1.151, 0.325); the ball sits in the
    /// fork just above and between them. The viewer draws the ball here rather
    /// than at its recorded position while the keeper has it, so the two MUST
    /// come out of the same numbers — move one of the three and the gloves
    /// close on empty air.
    pub const CRADLE: Vec3 = Vec3::new(0.0, 1.20, 0.32);

    /// And where he holds it at full stretch, in the same space.
    ///
    /// Same discipline as [`Physique::CRADLE`], worked down the arm from
    /// [`Joint::REACH_SHOULDER`] / [`Joint::REACH_ELBOW`] with the claim
    /// closing the gloves to [`Joint::CLAIM_SPREAD`]: those put the wrists at
    /// (±0.072, 1.953, 0.054), and the ball sits a glove's length further
    /// along the arms, between the palms.
    ///
    /// Without it the ball stayed at the chest point through a diving catch —
    /// a keeper thrown full length with the ball hanging in mid-air where his
    /// sternum would have been if he had stayed on his feet.
    const CATCH: Vec3 = Vec3::new(0.0, 2.03, 0.06);
    /// How far the claim travels across his body as he turns onto the ball,
    /// in metres at a dive flat across the goal. The chest twist
    /// ([`Joint::DIVE_TWIST`]) carries both shoulders round with it, and the
    /// gloves go too.
    const CATCH_TURN: f32 = 0.13;

    /// Where a ball claimed at full stretch is drawn, for a dive with this
    /// much of a leading side. See [`Gait::lead`].
    pub fn catch(lead: f32) -> Vec3 {
        Self::CATCH + Vec3::X * (lead.clamp(-1.0, 1.0) * Self::CATCH_TURN)
    }

    /// Where one glove is, in the figure's own space, for a player posed like
    /// this — walked forward over the real [`Joint::pose_in`].
    ///
    /// The other two hold points on this struct are constants because they are
    /// each ONE pose a keeper holds a ball in, and a number can be checked
    /// against the arms that put it there. A throw-in is not one pose: the
    /// ball travels the whole sweep of both arms, from behind his head to out
    /// in front of it, and any constant would be right at a single instant of
    /// it and wrong for the rest. So this asks the rig instead — four
    /// quaternions, for at most one player on the pitch at a time.
    ///
    /// The WRIST, which is where the glove begins — and what
    /// [`Physique::CRADLE`] and [`Physique::CATCH`] are both worked down the
    /// arm to, so it is what the tests on them have to measure. Anything
    /// drawing a ball wants [`Physique::palm`] instead.
    #[cfg(test)]
    pub fn glove(side: f32, gait: Gait) -> Vec3 {
        Self::hand(side, gait).translation
    }

    /// Where a ball held in ONE hand is drawn: out along the hand rather than
    /// on the wrist joint, which is where the glove BEGINS. The drawn ball is
    /// 32 cm across — see [`crate::players::actors::Actors::BALL_RADIUS`] —
    /// so a centre on the wrist swallows the whole glove and half the forearm
    /// with it.
    pub fn palm(side: f32, gait: Gait) -> Vec3 {
        Self::hand(side, gait).transform_point(Vec3::new(0.0, -Self::PALM, 0.0))
    }

    /// And where a ball held in BOTH is: between them.
    pub fn hands(gait: Gait) -> Vec3 {
        (Self::palm(-1.0, gait) + Self::palm(1.0, gait)) * 0.5
    }

    /// **The parts of him that can end up inside the pitch**, in the
    /// figure's own space — the ENDS of his four limbs, and his head.
    ///
    /// Deliberately NOT the hips or the shoulders. The trunk's own height is
    /// [`Carriage::SETTLE`] and it is exact at both ends of its range: a man
    /// standing carries his hips at 0.95 and one lying on his side at
    /// [`Carriage::LYING`], which is the thickness of a body. Constrained on
    /// the hip JOINT a figure lying flat would be shoved a hand's width into
    /// the air.
    ///
    /// What that settle does not know about is a LIMB. `SETTLE·sin(tilt)` is
    /// right at 0° and at 90° and wrong in between, and the error goes the
    /// dangerous way: measured, a keeper landing twelve degrees off vertical
    /// had his hips at exactly the right height and a boot **14 cm inside the
    /// turf**, because a body rotating about its own hip drops eight times as
    /// fast as a straight leg swings up. See
    /// [`PlayerActor::lift`](crate::players::actors::PlayerActor), which is
    /// where the ground gets the last word.
    pub(crate) fn underside(gait: Gait) -> [Vec3; 9] {
        let posture = Posture::of(&gait);
        let hung = |limb: Limb, side: f32, origin: Vec3| {
            let joint = Joint::new(Entity::PLACEHOLDER, limb, side, origin);
            let rotation = joint.pose_in(&gait, &posture);
            Transform::from_translation(joint.place_in(&posture, rotation)).with_rotation(rotation)
        };
        let leg = |side: f32| {
            let leg = Self::leg(&gait, &posture, side);
            (leg.knee, leg.sole)
        };
        let arm = |side: f32| {
            let torso = hung(Limb::Torso, 0.0, Vec3::new(0.0, Self::HIP, 0.0));
            let upper = torso
                * hung(
                    Limb::Shoulder,
                    side,
                    Vec3::new(side * Self::SHOULDER_SPREAD, Self::SHOULDER, 0.0),
                );
            let elbow = upper.transform_point(Vec3::new(0.0, -Self::UPPER_ARM, 0.0));
            (elbow, Self::hand(side, gait).translation)
        };
        let (left_knee, left_boot) = leg(-1.0);
        let (right_knee, right_boot) = leg(1.0);
        let (left_elbow, left_glove) = arm(-1.0);
        let (right_elbow, right_glove) = arm(1.0);
        let head = (hung(Limb::Torso, 0.0, Vec3::new(0.0, Self::HIP, 0.0))
            * hung(Limb::Head, 0.0, Vec3::new(0.0, Self::TORSO, 0.0)))
        .transform_point(Vec3::new(0.0, 0.10, 0.0));
        [
            left_knee,
            right_knee,
            left_boot,
            right_boot,
            left_elbow,
            right_elbow,
            left_glove,
            right_glove,
            head,
        ]
    }

    /// **One leg, hip to sole**, in the carriage's frame.
    fn leg(gait: &Gait, posture: &Posture, side: f32) -> Leg {
        let hung = |limb: Limb, origin: Vec3| {
            let joint = Joint::new(Entity::PLACEHOLDER, limb, side, origin);
            let rotation = joint.pose_in(gait, posture);
            Transform::from_translation(joint.place_in(posture, rotation)).with_rotation(rotation)
        };
        let thigh = hung(
            Limb::Hip,
            Vec3::new(side * Self::HIP_SPREAD, Self::HIP, 0.0),
        );
        let knee = thigh.translation + thigh.rotation * Vec3::new(0.0, -Self::THIGH, 0.0);
        let shin = thigh * hung(Limb::Knee, Vec3::new(0.0, -Self::THIGH, 0.0));
        // Through the ankle, and to the sole of the boot rather than to the
        // joint: 38 mm, the same figure `skeleton::boot` measures.
        let sole =
            (shin * hung(Limb::Ankle, Self::ANKLE)).transform_point(Vec3::new(0.0, -0.038, 0.0));
        Leg {
            socket: thigh.translation,
            knee,
            sole,
            hinge: thigh.rotation * Vec3::X,
        }
    }

    /// Both legs, left then right.
    pub(crate) fn legs(gait: &Gait, posture: &Posture) -> [Leg; 2] {
        [
            Self::leg(gait, posture, -1.0),
            Self::leg(gait, posture, 1.0),
        ]
    }

    /// One hand, walked forward down the arm.
    pub(crate) fn hand(side: f32, gait: Gait) -> Transform {
        let posture = Posture::of(&gait);
        let hung = |limb: Limb, origin: Vec3| {
            let joint = Joint::new(Entity::PLACEHOLDER, limb, side, origin);
            let rotation = joint.pose_in(&gait, &posture);
            Transform::from_translation(joint.place_in(&posture, rotation)).with_rotation(rotation)
        };
        hung(Limb::Torso, Vec3::new(0.0, Self::HIP, 0.0))
            * hung(
                Limb::Shoulder,
                Vec3::new(side * Self::SHOULDER_SPREAD, Self::SHOULDER, 0.0),
            )
            * hung(Limb::Elbow, Vec3::new(0.0, -Self::UPPER_ARM, 0.0))
            * hung(
                Limb::Wrist,
                Vec3::new(0.0, -Self::FOREARM - Self::WRIST_DROP, 0.0),
            )
    }

    /// How far below the elbow the wrist hangs, past the forearm's own length,
    /// and how far past the wrist the middle of the palm is.
    pub const WRIST_DROP: f32 = 0.03;
    const PALM: f32 = 0.075;
}

/// Every mesh a footballer is made of, built once and shared by all
/// twenty-two: only the materials differ from player to player.
#[derive(Resource)]
/// What one footballer is drawn out of: the meshes [`Footballer::assemble`]
/// hangs off the rig, most of them several [`Cuts`] merged onto the wardrobe
/// sheet.
///
/// The merge is the point of the split between this and [`Cuts`]. Measured on
/// a machine whose frame is spent per entity, ~656 of the scene's ~870 mesh
/// entities were the twenty-two players, and a third of THOSE were cloth
/// welded to a limb and separate only for its colour — sleeve, cuff, collar,
/// shorts leg, sock turnover. Merged here, a player is nine entities lighter
/// and looks exactly the same, because the geometry is the same vertices and
/// the sheet resolves to the same flat colours the separate materials carried
/// (see [`Swatch`]).
///
/// What stays its own entity is exactly what still needs to be: anything with
/// a [`Joint`], anything with a per-player material (the face, the prints),
/// and the cap of hair a portrait takes off.
pub struct BodyParts {
    variants: Variants,
    torso_long: Handle<Mesh>,
    bindposes: Handle<SkinnedMeshInverseBindposes>,
    shorts_bindposes: Handle<SkinnedMeshInverseBindposes>,
    /// The shirt with its collar in it, worn on the kit sheet.
    torso: Handle<Mesh>,
    pelvis: Handle<Mesh>,
    head: Handle<Mesh>,
    hair: [Option<Handle<Mesh>>; 4],
    /// Bare upper arm below the sleeve. Both kits share this mesh.
    upper_arm: Handle<Mesh>,
    /// The bare forearm every outfielder shows — unmerged, and still painted
    /// in the shared complexion ramp entry, which ignores its lathe UVs.
    forearm: Handle<Mesh>,
    /// A keeper's forearm with the long sleeve and its wrist cuff over it.
    forearm_sleeved: Handle<Mesh>,
    hand: [Handle<Mesh>; 2],
    glove: Handle<Mesh>,
    finger: Handle<Mesh>,
    fingertip: Handle<Mesh>,
    thumb: Handle<Mesh>,
    thumbtip: Handle<Mesh>,
    /// The bare thigh visible below the shorts.
    thigh: Handle<Mesh>,
    /// The socked shin with the turnover at the top of it.
    shin: Handle<Mesh>,
    boot: Handle<Mesh>,
    number: Handle<Mesh>,
    name: Handle<Mesh>,
    name_front: Handle<Mesh>,
}

/// Every part as it comes off the lathe: one mesh per piece of a footballer,
/// including the cloth that ships merged (see [`BodyParts`]).
///
/// Still a real, buildable thing rather than an intermediate, because two
/// consumers want the parts SEPARATE: the assembled figure is composed from
/// them here, and the test suite's software rasteriser draws them one at a
/// time in per-part tints — a preview of a merged mesh in one colour could
/// not show a collar against its shirt. See `preview`, which is the other
/// walker of this list.
pub(crate) struct Cuts {
    #[cfg(test)]
    grain: Grain,
    torso_long: Handle<Mesh>,
    torso: Handle<Mesh>,
    /// The neck of the shirt, in the club's trim colour. Derived from the
    /// torso rather than written out again — see [`Sculptor::band`].
    collar: Handle<Mesh>,
    pelvis: Handle<Mesh>,
    /// The skull, which is the whole head.
    ///
    /// A NOSE used to hang off the front of it and a pair of EARS off the
    /// sides, and both went for the same reason: a face is a picture of a
    /// real man now, and a photograph of a man has his own nose and his own
    /// ears in it, lit and shaded and the right shape. A lathe standing in
    /// front of that is a second nose in a slightly wrong colour, and an
    /// ellipsoid stuck to the side is a second ear — a pale button, since
    /// nothing round it had told it what colour he is (user, 2026-08-19:
    /// "remove ears from model because photo already has it"). The picture
    /// carries them now, as it carries his eyes and his mouth.
    head: Handle<Mesh>,
    /// One cap per hair style; `None` for the shaved head, which is the scalp
    /// itself with the stubble drawn onto the face texture.
    hair: [Option<Handle<Mesh>>; 4],
    upper_arm: Handle<Mesh>,
    forearm: Handle<Mesh>,
    /// A bare hand, left and right — see [`BodyParts::hand`] for why it is a
    /// pair rather than one mesh used twice. Indexed by side, `[0]` left.
    hand: [Handle<Mesh>; 2],
    /// A keeper's glove. Its own mesh rather than a scaled hand: the whole
    /// point of the thing is that it is broad and flat, and the two of them
    /// splayed at the end of a dive are what says *catching* from the stand.
    ///
    /// The back of the hand only, as far as the knuckles — the fingers are
    /// separate, because a mitt is a mitt however many rings you lathe it
    /// out of, and four fingers and a thumb are the whole difference between
    /// a glove and a bag on the end of an arm. They are the one part of a
    /// keeper the eye tracks through a save, so they are the one part worth
    /// the triangles.
    glove: Handle<Mesh>,
    /// One finger of it, instanced four times across the knuckles — in two
    /// segments, because an open hand and a closed one are the whole point
    /// and one hinge cannot draw the second — and the thumb, which is
    /// shorter and set forward and in.
    finger: Handle<Mesh>,
    fingertip: Handle<Mesh>,
    thumb: Handle<Mesh>,
    thumbtip: Handle<Mesh>,
    /// The keeper's lower sleeve bends separately at the elbow.
    sleeve_forearm: Handle<Mesh>,
    /// …and the trim band at the wrist end of it, which on a long sleeve is
    /// where a cuff actually is.
    cuff_forearm: Handle<Mesh>,
    thigh: Handle<Mesh>,
    shin: Handle<Mesh>,
    sock_top: Handle<Mesh>,
    boot: Handle<Mesh>,
    /// The curved panels the shirt number and the player's name are printed
    /// on, both lying on the shirt's own profile.
    number: Handle<Mesh>,
    name: Handle<Mesh>,
    /// …and the same name again, round the front of him. Worn for the
    /// pre-match line-up only — see [`FrontPrint`].
    name_front: Handle<Mesh>,
}

impl BodyParts {
    /// The shirt hangs over the waistband and tapers from chest to waist.
    /// The upper rings slope into the sleeve caps; a broad, level crest here
    /// leaves a shelf above each arm. Collar and print derive from this profile.
    const SHIRT: [Ring; 18] = [
        Ring::squared(-0.014, 0.1660, 0.1240, -0.016, 2.45),
        Ring::squared(0.000, 0.1745, 0.1260, -0.014, 2.45),
        Ring::squared(0.028, 0.1690, 0.1240, -0.010, 2.50),
        Ring::squared(0.080, 0.1570, 0.1150, -0.002, 2.55),
        Ring::squared(0.150, 0.1500, 0.1055, 0.0075, 2.55),
        Ring::squared(0.235, 0.1565, 0.1095, 0.0095, 2.55),
        Ring::squared(0.315, 0.1690, 0.1175, 0.0095, 2.50),
        Ring::squared(0.382, 0.1820, 0.1230, 0.007, 2.40),
        Ring::squared(0.442, 0.1935, 0.1220, 0.000, 2.30),
        Ring::squared(0.484, 0.1940, 0.1140, -0.006, 2.15),
        Ring::squared(0.512, 0.1880, 0.1075, -0.007, 2.05),
        Ring::squared(0.528, 0.1770, 0.1032, -0.007, 2.02),
        Ring::squared(0.540, 0.1640, 0.0992, -0.007, 2.00),
        Ring::squared(0.550, 0.1490, 0.0952, -0.007, 2.00),
        Ring::squared(0.560, 0.1300, 0.0900, -0.008, 2.00),
        Ring::squared(0.570, 0.1040, 0.0832, -0.009, 2.00),
        Ring::squared(0.578, 0.0862, 0.0755, -0.010, 2.00),
        Ring::squared(0.582, 0.0745, 0.0690, -0.011, 2.00),
    ];

    /// What is under the shirt — see [`Swell`], which exists for this.
    ///
    /// The profile above can describe a chest and a waist and a pair of
    /// shoulders and it still draws one convex pressurised sheet, because
    /// every section it is made of is convex. A man's back has a channel down
    /// the middle of it with a blade either side; his chest has a plane break
    /// at the sternum and a pec either side of THAT. Those four things are the
    /// whole difference between cloth on a body and cloth on a bladder, and
    /// none of them is a width.
    ///
    /// Kept under four millimetres and spread wide, because it is CLOTH: a
    /// shirt hangs off the high points and bridges the low ones, so it shows
    /// perhaps half of what the skin under it is doing. The back carries the
    /// deeper set of the two — it is the side a broadcast camera spends most
    /// of a match behind, and the light rakes across it.
    const TRUNK: Relief = Relief(&[
        Swell::over(-FRAC_PI_2, 0.26, 0.100, 0.500, -0.0030),
        Swell::over(-FRAC_PI_2 - 0.61, 0.45, 0.350, 0.480, 0.0030),
        Swell::over(-FRAC_PI_2 + 0.61, 0.45, 0.350, 0.480, 0.0030),
        Swell::over(FRAC_PI_2, 0.11, 0.380, 0.520, -0.0020),
        Swell::over(FRAC_PI_2 - 0.49, 0.36, 0.400, 0.510, 0.0035),
        Swell::over(FRAC_PI_2 + 0.49, 0.36, 0.400, 0.510, 0.0035),
    ]);

    /// Neck, jaw and skull, hung off the base of the neck.
    /// Neck, jaw and skull, hung off the base of the neck.
    ///
    /// Rebuilt around the offsets, which a head needs more than any other part
    /// of a footballer. The neck sits BEHIND the head it carries, the chin and
    /// the cheekbones stand in front of the ear line, and the occiput hangs
    /// two centimetres out at the back — none of which a body of revolution
    /// can say, and all of which are what the eye uses to tell one profile
    /// from another. It is also narrower across than it is deep, which a real
    /// skull is by about a fifth and this one used not to be at all.
    ///
    /// The face texture is laid out against these numbers (see
    /// [`BodyParts::face_layout`]), so the two move together.
    ///
    /// **A PHOTOGRAPH is what checks these numbers**, and it checks them
    /// against the one ruler a picture of a man carries: the distance between
    /// his pupils, which is 63 mm on nearly everybody. Measured that way over
    /// the club head shots the site serves — see `portrait::measure_pictures`,
    /// which is what produced these — a head is 2.38 pupil widths across and
    /// carries 1.7 of them between the eye line and the top of the hair.
    ///
    /// The width was the first thing that ratio caught: this skull used to be
    /// 180 mm across where a head is 150, and a face laid onto it had two
    /// choices, both wrong — stretch to fill it, or sit in the middle of it
    /// like a mask on an egg.
    ///
    /// The CROWN is the second, and it is the one that made a footballer look
    /// like an egg with a face painted low on it. There used to be 125 mm of
    /// skull above the eye line, against the 108 a photograph of a man
    /// actually shows, and no picture of anybody reached the top of it: what
    /// filled the last two centimetres was flat paint, which reads as a bald
    /// dome standing over the man's own hairline. The rings above the eyes
    /// now follow a real cranium — widest just over the ear, then a spherical
    /// cap of about 80 mm radius over the top of it, which is what stops the
    /// crown coming to the POINT it used to: a lathe closing straight to its
    /// axis draws a cone, and there is a cone on nobody's head.
    ///
    /// **The NECK is part of this profile and it was a woman's**, 10.4 cm
    /// across where a man's is 12-13 and an athlete's more. A thin neck under
    /// a wide collar is also what left a ring of shadow round it — the shirt
    /// stood three and a half centimetres off the throat all the way round,
    /// which reads as a doll's head dropped into its socket rather than as a
    /// neck coming out of a shirt. Only the three rings below the jaw moved,
    /// and only across: their heights are what the face sheet's `v` is
    /// measured from ([`BodyParts::face_layout`]), so moving one slides the
    /// whole face down the head.
    const SKULL: [Ring; 14] = [
        Ring::set(-0.075, 0.0610, 0.0650, -0.004),
        Ring::set(-0.030, 0.0595, 0.0635, -0.006),
        Ring::set(0.005, 0.0590, 0.0650, -0.008),
        Ring::set(0.028, 0.0615, 0.0740, 0.000),
        Ring::set(0.048, 0.066, 0.082, 0.004),
        Ring::set(0.072, 0.073, 0.090, 0.004),
        Ring::set(0.100, 0.076, 0.096, 0.000),
        Ring::set(0.130, 0.076, 0.099, -0.002),
        Ring::set(0.150, 0.076, 0.0985, -0.004),
        Ring::set(0.174, 0.0745, 0.0955, -0.006),
        Ring::set(0.195, 0.0685, 0.0870, -0.008),
        Ring::set(0.216, 0.0545, 0.0670, -0.010),
        Ring::set(0.232, 0.0300, 0.0355, -0.0115),
        Ring::set(0.238, 0.0000, 0.0000, -0.012),
    ];

    /// Shin and sock in one: socks cover a footballer's leg to the knee.
    ///
    /// The calf sits high and at the BACK — which the offsets can now actually
    /// say — and that is what stops the lower leg reading as a broom handle
    /// when a stride opens out. The ankle steps forward again under it, the
    /// way a leg does.
    ///
    /// Written bottom-up so the turnover at the top of the sock can be lathed
    /// over it; the loft takes a profile from either end.
    const SHIN: [Ring; 8] = [
        Ring::set(-0.455, 0.033, 0.035, 0.003),
        Ring::set(-0.440, 0.034, 0.036, 0.002),
        Ring::set(-0.390, 0.036, 0.038, 0.000),
        Ring::set(-0.300, 0.044, 0.047, -0.003),
        Ring::set(-0.200, 0.057, 0.062, -0.009),
        Ring::set(-0.110, 0.060, 0.064, -0.008),
        Ring::set(-0.040, 0.054, 0.055, -0.002),
        Ring::set(0.020, 0.047, 0.047, 0.000),
    ];

    /// The two heads of a calf, and the hollows either side of the Achilles
    /// below them.
    ///
    /// A lower leg lathed off the profile above is a broom handle from every
    /// bearing but the side, and a footballer's calf is the one muscle on him
    /// that is nothing else — two bellies sitting either side of the midline
    /// at the back, running out into a tendon that leaves a dish on each side
    /// of it above the heel.
    ///
    /// ⚠ It starts fifteen millimetres BELOW the sock's turnover
    /// ([`Sculptor::band`] takes that off the profile, not off the mesh), so
    /// the calf is not asked to come out through a rolled edge that has only a
    /// millimetre of clearance over the sock underneath it.
    /// ⚠ And the two heads have to be told APART, which is a matter of the
    /// spreads rather than the depths: two swells whose reach exceeds the
    /// angle between them add up in the middle and draw one lump, which is the
    /// broom handle again with a fatter middle. They stop short of each other
    /// and a shallow groove sits between them, the way a calf does.
    const CALF: Relief = Relief(&[
        Swell::over(-FRAC_PI_2 - 0.42, 0.34, -0.215, -0.100, 0.0028),
        Swell::over(-FRAC_PI_2 + 0.42, 0.34, -0.215, -0.100, 0.0028),
        Swell::over(-FRAC_PI_2, 0.16, -0.215, -0.100, -0.0010),
        Swell::over(-FRAC_PI_2 - 0.36, 0.26, -0.395, -0.270, -0.0015),
        Swell::over(-FRAC_PI_2 + 0.36, 0.26, -0.395, -0.270, -0.0015),
    ]);

    /// And the channel down the front of a thigh, between the two heads of the
    /// quadriceps, on the half of it a pair of shorts leaves bare.
    ///
    /// ⚠ **Symmetric about the midline, and it has to be.** One mesh is drawn
    /// on both legs at the same orientation (see [`Footballer::assemble`]), so
    /// anything told apart by which side of the body it is on comes out
    /// mirrored on one of the two.
    const QUADS: Relief = Relief(&[Swell::over(FRAC_PI_2, 0.22, -0.380, -0.190, -0.0016)]);

    /// The seat of the shorts, bottom-up, in the pelvis frame.
    /// Keep the rear contour close to the upper thighs: a low, backward bulb
    /// creates a separate shelf beneath the shirt. Most of the depth belongs
    /// at the waistband, with a shallow taper down to the crotch.
    const SEAT: [Ring; 5] = [
        Ring::squared(-0.152, 0.1300, 0.0770, -0.003, 2.25),
        Ring::squared(-0.118, 0.1620, 0.0880, -0.005, 2.35),
        Ring::squared(-0.075, 0.1700, 0.0980, -0.008, 2.40),
        Ring::squared(-0.030, 0.1600, 0.1010, -0.010, 2.45),
        Ring::squared(0.020, 0.1420, 0.0965, -0.012, 2.50),
    ];

    /// Loose legs and a narrow hem, blended into the waistband by the garment.
    // -0.318 is a ring height in metres, not 1/π.
    #[allow(clippy::approx_constant)]
    const SHORTS_LEG: [Ring; 7] = [
        Ring::squared(-0.038, 0.0720, 0.0710, 0.000, 2.26),
        Ring::squared(-0.072, 0.0824, 0.0840, 0.001, 2.34),
        Ring::squared(-0.120, 0.0870, 0.0900, 0.002, 2.40),
        Ring::squared(-0.210, 0.0865, 0.0900, 0.003, 2.40),
        Ring::squared(-0.292, 0.0850, 0.0870, 0.003, 2.40),
        Ring::squared(-0.318, 0.0840, 0.0850, 0.003, 2.40),
        Ring::squared(-0.326, 0.0825, 0.0835, 0.003, 2.40),
    ];

    /// Heights of the features on that skull, in its own space. The mesh puts
    /// a nose at one of them and the texture draws the rest.
    const EYES: f32 = 0.130;
    const BROW: f32 = 0.158;
    /// The base of the nose, where the nostrils are — not the tip.
    const NOSTRILS: f32 = 0.096;
    const MOUTH: f32 = 0.070;
    const CHIN: f32 = 0.030;
    /// Where the hair caps below leave the forehead, so the texture can shade
    /// the line rather than letting a mesh edge sit on bare skin.
    ///
    /// Came down with the crown. A hairline sits about nine tenths of the
    /// distance between a man's pupils above them — which is where it sits in
    /// the head shots the skull was measured from — and the old one was a
    /// full pupil width up, which was only ever right on a skull with two
    /// centimetres of spare dome above the eyes.
    const HAIRLINE: f32 = 0.188;

    /// Where the print goes on the back of the shirt: the name across the
    /// shoulders and the number under it, both in the torso's own space.
    ///
    /// The arcs decide the panels' widths, since the ink follows the cloth
    /// round the body — 1.45 radians at the number's height is a chord of
    /// 23 cm and an arc of 23.3, which is a real shirt number. Whoever draws
    /// the textures has to match that aspect or the glyphs come out stretched;
    /// see [`crate::art::textures::Textures::number`].
    const NAME_AT: f32 = 0.464;
    const NAME_HEIGHT: f32 = 0.058;
    const NAME_ARC: f32 = 1.34;
    /// …and where the walk-out plate goes round the FRONT, which is not the
    /// same height: **the middle of the chest**, which is the middle of the
    /// two pecs in [`Self::TRUNK`] (2026-08-30, maintainer: *"move rectangle
    /// some down. AT CHEST LEVEL"*).
    ///
    /// The back print is set to clear the number under it, so it sits across
    /// the shoulder blades — mid-back, and higher than a chest. It spent a day
    /// higher still, at 0.512, from when the front carried the same bare
    /// lettering as the back (*"make shirt front text some upper"*): a NAME
    /// across the middle of a man's chest is where a sponsor goes, so it was
    /// pushed up under the collar, where it read as a warm-up top.
    ///
    /// That argument died with the lettering. What the front carries now is a
    /// PLATE ([`crate::art::textures::Textures::name_plate`]) — a badge in the
    /// print colour with the name knocked out of it — and a badge is exactly
    /// the thing a chest wears. So it comes back down onto the pecs, where it
    /// is read against the shape under it rather than against the throat.
    ///
    /// ⚠ **The ceiling is the collar, not taste.** The neck band starts at
    /// 0.5775 and the whole taper from the shoulder crest into it happens
    /// inside seven centimetres, so a panel whose top edge went much above
    /// 0.55 would be printed on a surface that is turning away from the lens
    /// as fast as it is rising. Both ends have a test.
    pub(crate) const NAME_FRONT_AT: f32 = 0.455;
    /// Half again as tall as the back print's panel: the lettering inside it is
    /// the same size, and the difference is the plate around it. 25 cm by 7.6,
    /// which is the aspect `Textures::name_plate` paints to.
    pub(crate) const NAME_FRONT_HEIGHT: f32 = 0.076;
    /// The arc stays the back print's, so the plate is the same 25 cm round
    /// him and a name set on it lands at the size it lands at on his back.
    pub(crate) const NAME_FRONT_ARC: f32 = Self::NAME_ARC;
    const NUMBER_AT: f32 = 0.316;
    const NUMBER_HEIGHT: f32 = 0.190;
    /// Came in from 1.45 when the back of the shirt stopped being an ellipse.
    /// The arc is a PARAMETER angle, and on a squared-off section (see
    /// [`Ring::edge`]) the same angle reaches further round: at the number's
    /// height 1.45 rad now spans 24.3 cm where it used to span 22.3, and the
    /// texture is drawn to one aspect. 1.28 puts the chord back at 22.4.
    const NUMBER_ARC: f32 = 1.28;
    /// How far the print floats off the cloth. Four millimetres: enough that
    /// no depth buffer this scene will ever run on can put the two in the
    /// wrong order, small enough that it is invisible at the panel's edges.
    const PRINT_LIFT: f32 = 0.004;

    /// Assembles the working set: the parts cut, the fixed cloth merged onto
    /// its limbs, and the cuts that shipped whole carried over.
    ///
    /// The cuts that exist only to be merged — the collar, the sleeves, the
    /// cuffs, the shorts legs, the sock tops — are read back out of the store,
    /// folded into their parents, and their own handles dropped at the end of
    /// this function, so nothing of them survives to be uploaded twice.
    /// ⚠ **Each cut is TAKEN out of the store as it is used**, not copied out
    /// of it, and that is a memory decision rather than a stylistic one.
    ///
    /// This used to clone every cut and leave the original in `Assets<Mesh>`
    /// until the whole function returned, so at the last line the store held
    /// the fourteen cuts, the seven merged parts built from them AND the
    /// clones in between — measured at 20.5 MiB of transient at
    /// [`Grain::FULL`] for a working set of 10.2. On wasm32 linear memory only
    /// grows, so that peak is a floor the tab carries for the rest of the
    /// session; on iOS crossing the tab's ceiling kills the renderer outright.
    /// See [`MemoryBill`](crate::app::bill::MemoryBill).
    ///
    /// Two cuts are still copied, because two are worn twice: the upper arm
    /// goes into a short sleeve and a long one, and the forearm is both
    /// sleeved for a keeper and carried over bare for everybody else. Each is
    /// copied for its first use and taken for its last, which is why the order
    /// of the blocks below is not free to change.
    pub fn new(meshes: &mut Assets<Mesh>, grain: Grain) -> Self {
        let cuts = Self::tailor(meshes, grain);
        // Out of the store, leaving nothing behind.
        let taken = |meshes: &mut Assets<Mesh>, handle: Handle<Mesh>| {
            meshes
                .remove(&handle)
                .expect("every cut part was just added")
        };
        // …and the one that has to stay, for a part worn twice.
        let copied = |meshes: &Assets<Mesh>, handle: &Handle<Mesh>| {
            meshes
                .get(handle)
                .expect("every cut part was just added")
                .clone()
        };

        let mut torso_long = Sculptor::joined(
            taken(meshes, cuts.torso_long),
            Sculptor::clad(copied(meshes, &cuts.collar), Swatch::Trim),
        );
        garment::Garment::skin(&mut torso_long, grain, true);
        let mut torso = Sculptor::joined(
            taken(meshes, cuts.torso),
            Sculptor::clad(taken(meshes, cuts.collar), Swatch::Trim),
        );
        garment::Garment::skin(&mut torso, grain, false);
        let mut pelvis = taken(meshes, cuts.pelvis);
        garment::Garment::skin_shorts(&mut pelvis);
        let upper_arm = Sculptor::clad(taken(meshes, cuts.upper_arm), Swatch::Skin);
        // The forearm is copied and never taken: the bare one is carried over
        // into the working set below, where an outfielder wears it.
        let forearm_sleeved = Sculptor::outfitted(vec![
            (copied(meshes, &cuts.forearm), Swatch::Skin),
            (taken(meshes, cuts.sleeve_forearm), Swatch::Shirt),
            (taken(meshes, cuts.cuff_forearm), Swatch::Trim),
        ]);
        let thigh = Sculptor::clad(taken(meshes, cuts.thigh), Swatch::Skin);
        let shin = Sculptor::outfitted(vec![
            (taken(meshes, cuts.shin), Swatch::Socks),
            (taken(meshes, cuts.sock_top), Swatch::Shorts),
        ]);

        let mut parts = BodyParts {
            variants: Variants::default(),
            torso_long: meshes.add(torso_long),
            bindposes: Handle::default(),
            shorts_bindposes: Handle::default(),
            torso: meshes.add(torso),
            pelvis: meshes.add(pelvis),
            upper_arm: meshes.add(upper_arm),
            forearm_sleeved: meshes.add(forearm_sleeved),
            thigh: meshes.add(thigh),
            shin: meshes.add(shin),
            head: cuts.head,
            hair: cuts.hair,
            forearm: cuts.forearm,
            hand: cuts.hand,
            glove: cuts.glove,
            finger: cuts.finger,
            fingertip: cuts.fingertip,
            thumb: cuts.thumb,
            thumbtip: cuts.thumbtip,
            boot: cuts.boot,
            number: cuts.number,
            name: cuts.name,
            name_front: cuts.name_front,
        };
        parts.variants = Variants::cut(&parts, meshes, grain);
        parts.narrow(meshes);
        parts
    }

    /// Shared bind matrices for the shirt and shorts.
    pub fn bind_clothes(&mut self, assets: &mut Assets<SkinnedMeshInverseBindposes>) {
        self.bindposes = assets.add(garment::Garment::binds());
        self.shorts_bindposes = assets.add(garment::Garment::shorts_binds());
    }

    /// **Halves the index buffer of every part that can spare the width.**
    ///
    /// A footballer is lathed in pieces, and the largest piece of him at
    /// [`Grain::FULL`] is a torso of some twenty thousand vertices — two
    /// thirds of the way under the 65,536 a sixteen-bit index can reach, and
    /// at [`Grain::SPARE`] it is nowhere near. So every index in the squad's
    /// working set is a `u32` carrying a number that fits in a `u16`, which is
    /// two bytes a triangle corner thrown away: 2.2 MiB at FULL and half a
    /// megabyte at SPARE, uploaded once and held for the session.
    ///
    /// Done here rather than in [`Sculptor::build`] deliberately. The parts
    /// above are MERGED — a shirt takes its collar, a thigh takes the leg of
    /// the shorts — and `Mesh::merge` has to be handed two meshes with the
    /// same index width. Narrowing at the lathe would mean a small part
    /// arriving as `U16` at a large one that is still `U32`; narrowing once at
    /// the end, after everything that is going to be merged has been, cannot.
    ///
    /// Silently leaves anything too large alone, which is the honest answer:
    /// this is a saving, not a constraint, and a part that grew past the limit
    /// should get a bigger index rather than a panic.
    fn narrow(&self, meshes: &mut Assets<Mesh>) {
        let mut working = Vec::new();
        self.each(&mut |handle| working.push(handle.clone()));
        for handle in working {
            let Some(mut mesh) = meshes.get_mut(&handle) else {
                continue;
            };
            // A `u16` reaches vertex 65,535, so a mesh of 65,536 is the
            // largest that can be addressed.
            if mesh.count_vertices() > u16::MAX as usize + 1 {
                continue;
            }
            let narrowed: Option<Vec<u16>> = match mesh.indices() {
                Some(Indices::U32(indices)) => {
                    Some(indices.iter().map(|index| *index as u16).collect())
                }
                _ => None,
            };
            if let Some(narrowed) = narrowed {
                mesh.insert_indices(Indices::U16(narrowed));
            }
        }
    }

    /// **What one outfielder comes to in triangles**, counted off the meshes
    /// that were just built.
    ///
    /// Has to be asked while the parts are still in the main world: they are
    /// made with `RenderAssetUsages::RENDER_WORLD` and their vertex data is
    /// dropped the moment it reaches the renderer, so this is the last
    /// opportunity anything has to count them. See
    /// [`FrameCost::note_geometry`](crate::app::perf::FrameCost::note_geometry).
    ///
    /// **…and what the working set comes to in BYTES**, which is a different
    /// question from the one above and is asked for a different failure.
    ///
    /// Triangles are what the frame costs; these are what the tab holds. And
    /// unlike the triangle figure this counts every distinct mesh ONCE rather
    /// than counting a paired part twice: an arm is uploaded to the driver a
    /// single time and worn twice, so a squad of twenty-two costs exactly this
    /// and not twenty-two times it. The per-player half of the bill is the
    /// textures, which [`Wardrobe`](crate::players::kit::Wardrobe) and the
    /// portraits account for themselves.
    ///
    /// Asked here for the reason [`Self::triangles`] is: these are
    /// `RENDER_WORLD` meshes and this is the last moment anything can see
    /// them. See [`MemoryBill`](crate::app::bill::MemoryBill).
    pub fn bytes(&self, meshes: &Assets<Mesh>) -> usize {
        let mut total = 0;
        self.each(&mut |handle| {
            total += meshes.get(handle).map_or(0, MemoryBill::mesh_bytes);
        });
        total
    }

    /// Every distinct mesh in the working set, once each.
    ///
    /// Written out rather than derived because there is nothing to derive it
    /// from — the struct is eighteen named fields and two small arrays — and
    /// the one thing a reader has to be able to check is that the list is
    /// complete. A part missing from here is a part missing from the bill.
    fn each(&self, visit: &mut impl FnMut(&Handle<Mesh>)) {
        self.variants.each(visit);
        for handle in [
            &self.torso,
            &self.torso_long,
            &self.pelvis,
            &self.head,
            &self.upper_arm,
            &self.forearm,
            &self.forearm_sleeved,
            &self.glove,
            &self.finger,
            &self.fingertip,
            &self.thumb,
            &self.thumbtip,
            &self.thigh,
            &self.shin,
            &self.boot,
            &self.number,
            &self.name,
            &self.name_front,
        ] {
            visit(handle);
        }
        for handle in &self.hand {
            visit(handle);
        }
        for handle in self.hair.iter().flatten() {
            visit(handle);
        }
    }

    /// An outfielder rather than a keeper, because twenty of the twenty-two
    /// are one and a squad's cost is his cost times twenty. Paired parts are
    /// counted twice, which is what a man wears.
    pub fn triangles(&self, meshes: &Assets<Mesh>) -> usize {
        let count = |handle: &Handle<Mesh>| {
            meshes
                .get(handle)
                .and_then(|mesh| mesh.indices())
                .map_or(0, |indices| indices.len() / 3)
        };
        let single = count(&self.torso)
            + count(&self.pelvis)
            + count(&self.head)
            + count(&self.number)
            + count(&self.name)
            + count(&self.name_front)
            // The fullest cap, since a squad wears a spread of them.
            + self.hair.iter().flatten().map(count).max().unwrap_or(0);
        let paired = count(&self.upper_arm)
            + count(&self.forearm)
            + count(&self.hand[1])
            + count(&self.thigh)
            + count(&self.shin)
            + count(&self.boot);
        single + 2 * paired
    }

    /// Cuts every part of the pattern, one mesh each. The composed working
    /// set is [`Self::new`] above; the tests' rasteriser walks these instead,
    /// because a preview has to show a collar against its shirt.
    pub(crate) fn tailor(meshes: &mut Assets<Mesh>, grain: Grain) -> Cuts {
        Cuts {
            #[cfg(test)]
            grain,
            torso: meshes.add(garment::Garment::shirt(grain, false)),
            torso_long: meshes.add(garment::Garment::shirt(grain, true)),
            // The neck of the shirt: the top of the torso swollen by five
            // millimetres, with a rim of its own standing a little above the
            // cloth. Every kit on earth has one, and without it the shirt
            // simply stops at a hole with a neck coming out of it.
            // A crew neck: twenty-three millimetres of it, hugging the neck
            // hole and nothing else.
            //
            // It starts at 0.5775 rather than a comfortable-looking way down,
            // because the torso is still 24 cm across at 0.568 and a band
            // taken from there is not a collar, it is a yoke across the
            // shoulders. The whole taper from the shoulder crest to the neck
            // happens inside seven centimetres, so the collar has to live in
            // the top two of them.
            //
            // Brought in with the neck it goes round. A collar has to CLOSE
            // on a throat — seven millimetres of daylight is a rib-knit neck,
            // and the two and a half centimetres this had were a socket with
            // a head standing in it.
            collar: Self::cut_collar(meshes, grain),
            // The waistband stays under the shirt while the shorts legs
            // swing below it. Its top ends close to the hip pivot so leaning
            // does not push the shorts through the back of the shirt.
            pelvis: meshes.add(garment::Garment::shorts(grain)),
            head: meshes.add(Head::of(0).mesh(grain)),
            // Shaved, a crop, short back and sides, and a mop: the three caps
            // start lower at the temple, carry more volume and leave less
            // forehead in turn, which is the whole axis a squad varies along.
            //
            // All three come down PAST the ear, and they can afford to because
            // the burial is on the front edge alone: the cap covers the nape
            // and the temples all the way down while the face stays clear, so
            // the hair stops where hair stops rather than in a level line
            // ruled round the head at ear height.
            hair: Self::cut_hair(meshes, grain),
            // Deltoid and biceps taper into a rounded elbow centred on the
            // pivot. Extending the surface beyond the pivot hides the cut end
            // during flexion without a separate joint ball.
            upper_arm: Self::cut_upper_arm(meshes, grain),
            // The proximal forearm stays inside the rounded upper-arm end.
            // Its radius grows below the elbow instead of stepping out at the
            // pivot, so the join reads as a crease when bent.
            forearm: Self::cut_forearm(meshes, grain),
            hand: [Self::hand(grain, -1.0), Self::hand(grain, 1.0)].map(|mesh| meshes.add(mesh)),
            // Cuff, back of the hand, then the padded palm out to the
            // fingertips. Half again as long as a bare hand and nearly twice
            // as wide, which is what a keeper's glove is: at this range the
            // pair of them are the only part of him the eye actually tracks
            // through a save.
            // The cuff strap, the padded back of the hand, and then the
            // knuckle line the fingers hang off. Half again as wide as a bare
            // hand and squared off at the end, which is what a keeper's glove
            // is — a flat surface, deliberately, because the point of it is
            // to be in the way.
            glove: Self::cut_glove(meshes, grain),
            // One finger, in two segments: the proximal phalanx off the
            // knuckle, and the other two past it as one part. Both modelled
            // about their own root so the splay and the curl are rotations
            // rather than a second set of numbers — see [`Limb::Finger`].
            //
            // They OVERLAP by a centimetre on purpose. A knuckle is a bulge,
            // not a hinge with daylight through it, and two tapers that meet
            // exactly show the join the moment the finger bends.
            finger: meshes.add(Sculptor::part_at(
                grain,
                &[
                    Ring::oval(0.009, 0.0130, 0.0120),
                    Ring::oval(-0.012, 0.0135, 0.0125),
                    Ring::oval(-0.036, 0.0125, 0.0115),
                    Ring::oval(-0.052, 0.0118, 0.0108),
                ],
                grain.blob_sides,
            )),
            fingertip: meshes.add(Sculptor::part_at(
                grain,
                &[
                    Ring::oval(0.010, 0.0125, 0.0115),
                    Ring::oval(-0.008, 0.0130, 0.0120),
                    Ring::oval(-0.028, 0.0115, 0.0105),
                    Ring::oval(-0.040, 0.0080, 0.0075),
                    Ring::oval(-0.047, 0.0035, 0.0030),
                ],
                grain.blob_sides,
            )),
            // The thumb: shorter, thicker, and it comes off the side rather
            // than the end.
            thumb: meshes.add(Sculptor::part_at(
                grain,
                &[
                    Ring::oval(0.010, 0.016, 0.014),
                    Ring::oval(-0.010, 0.017, 0.015),
                    Ring::oval(-0.034, 0.014, 0.012),
                    Ring::oval(-0.041, 0.012, 0.010),
                ],
                grain.blob_sides,
            )),
            thumbtip: meshes.add(Sculptor::part_at(
                grain,
                &[
                    Ring::oval(0.008, 0.0135, 0.0115),
                    Ring::oval(-0.010, 0.0135, 0.0120),
                    Ring::oval(-0.023, 0.0100, 0.0090),
                    Ring::oval(-0.031, 0.0040, 0.0040),
                ],
                grain.blob_sides,
            )),
            sleeve_forearm: Self::cut_sleeve_forearm(meshes, grain),
            cuff_forearm: Self::cut_cuff_forearm(meshes, grain),
            // Quadriceps high on the thigh, narrowing into the knee — and the
            // whole muscle carried a few millimetres forward of the bone,
            // which is where it is. The channel between the two heads of the
            // muscle is the [`Self::QUADS`] relief, on the half of the thigh
            // the shorts leave bare.
            thigh: Self::cut_thigh(meshes, grain),
            // The rounded end of the thigh fills the knee as the shin bends.
            shin: Self::cut_shin(meshes, grain),
            // The turnover at the top of the sock, in the shorts colour — the
            // one piece of kit detail that survives at this distance.
            //
            // Taken off the sock underneath it rather than written out again.
            // Hand-written, the two profiles agreed to within a tenth of a
            // millimetre at the bottom of the turnover and the pair of them
            // z-fought along a band right across the shin: at any range the
            // sock tops came out ragged and speckled, and the closer the
            // camera got the worse it looked.
            sock_top: Self::cut_sock_top(meshes, grain),
            // A boot, rather than the stretched egg it was.
            //
            // A lathe about the leg's own axis cannot make a foot symmetric
            // about anything but that axis — but it does not have to, because
            // the offsets carry each section forward: the sole is long and
            // well in front of the ankle, the widest part is across the ball
            // of the foot, and the whole thing draws back and narrows into the
            // heel as it rises.
            boot: Self::cut_boot(meshes, grain),
            // A real shirt number covers most of the upper back, and a real
            // name runs across the shoulders above it. Both lie ON the shirt:
            // see [`Sculptor::decal`] for why a flat rectangle cannot.
            number: Self::cut_print(
                meshes,
                grain,
                Self::NUMBER_AT,
                Self::NUMBER_HEIGHT,
                -FRAC_PI_2,
                Self::NUMBER_ARC,
            ),
            name: Self::cut_print(
                meshes,
                grain,
                Self::NAME_AT,
                Self::NAME_HEIGHT,
                -FRAC_PI_2,
                Self::NAME_ARC,
            ),
            // The same arc, half a turn round the body and carried up under the
            // collar — so the plate across his chest sets the name at the size
            // it is set at across his shoulders, and the lettering is not a
            // second piece of art to keep in step. What differs is the height
            // it hangs at and the height of the panel itself: see
            // [`Self::NAME_FRONT_AT`] and [`Self::NAME_FRONT_HEIGHT`].
            //
            // `decal` reads its columns from the bearing outward in both
            // directions, so the lettering runs left to right for whoever is
            // looking at that side of him: at the back a player's right is on
            // the reader's left, and at the front it is on the reader's right.
            name_front: Self::cut_print(
                meshes,
                grain,
                Self::NAME_FRONT_AT,
                Self::NAME_FRONT_HEIGHT,
                FRAC_PI_2,
                Self::NAME_FRONT_ARC,
            ),
        }
    }

    fn cut_collar(meshes: &mut Assets<Mesh>, grain: Grain) -> Handle<Mesh> {
        meshes.add(Sculptor::part(
            grain,
            &[
                Ring::set(0.5775, 0.0930, 0.0775, -0.0105),
                Ring::set(0.5845, 0.0810, 0.0705, -0.0115),
                Ring::set(0.5905, 0.0725, 0.0655, -0.0120),
                Ring::set(0.5955, 0.0675, 0.0620, -0.0122),
            ],
        ))
    }

    fn cut_upper_arm(meshes: &mut Assets<Mesh>, grain: Grain) -> Handle<Mesh> {
        meshes.add(Sculptor::rounded_limb(
            grain,
            &[
                Ring::oval(-0.118, 0.0530, 0.0500),
                Ring::oval(-0.130, 0.0522, 0.0488),
                Ring::oval(-0.205, 0.0472, 0.0448),
                Ring::oval(-0.268, 0.0430, 0.0420),
                Ring::oval(-0.300, 0.0420, 0.0420),
            ],
            Relief::SMOOTH,
        ))
    }

    fn cut_forearm(meshes: &mut Assets<Mesh>, grain: Grain) -> Handle<Mesh> {
        meshes.add(Sculptor::part(
            grain,
            &[
                Ring::oval(0.040, 0.0090, 0.0090),
                Ring::oval(0.026, 0.0310, 0.0310),
                Ring::oval(0.000, 0.0405, 0.0405),
                Ring::oval(-0.028, 0.0430, 0.0415),
                Ring::oval(-0.065, 0.0445, 0.0420),
                Ring::oval(-0.115, 0.0420, 0.0378),
                Ring::oval(-0.180, 0.0350, 0.0310),
                Ring::oval(-0.225, 0.0292, 0.0258),
                Ring::oval(-0.252, 0.0268, 0.0240),
            ],
        ))
    }

    fn cut_glove(meshes: &mut Assets<Mesh>, grain: Grain) -> Handle<Mesh> {
        meshes.add(Sculptor::part(
            grain,
            &[
                Ring::oval(0.044, 0.030, 0.025),
                Ring::oval(0.028, 0.035, 0.027),
                Ring::oval(0.008, 0.034, 0.024),
                Ring::squared(-0.020, 0.047, 0.025, 0.0, 2.4),
                Ring::squared(-0.054, 0.057, 0.026, 0.0, 2.5),
                Ring::squared(-0.080, 0.057, 0.023, 0.0, 2.4),
                Ring::squared(-0.090, 0.054, 0.020, 0.0, 2.2),
            ],
        ))
    }

    fn cut_sleeve_forearm(meshes: &mut Assets<Mesh>, grain: Grain) -> Handle<Mesh> {
        meshes.add(Sculptor::part(
            grain,
            &[
                Ring::oval(0.044, 0.0090, 0.0090),
                Ring::oval(0.029, 0.0340, 0.0340),
                Ring::oval(0.000, 0.0455, 0.0455),
                Ring::squared(-0.055, 0.0516, 0.0490, 0.001, 2.15),
                Ring::squared(-0.120, 0.0464, 0.0422, 0.002, 2.10),
                Ring::squared(-0.185, 0.0394, 0.0354, 0.002, 2.10),
                Ring::squared(-0.235, 0.0336, 0.0302, 0.002, 2.05),
                Ring::squared(-0.268, 0.0294, 0.0266, 0.002, 2.00),
            ],
        ))
    }

    fn cut_cuff_forearm(meshes: &mut Assets<Mesh>, grain: Grain) -> Handle<Mesh> {
        meshes.add(Sculptor::part(
            grain,
            &[
                Ring::squared(-0.212, 0.0396, 0.0374, 0.002, 2.10),
                Ring::squared(-0.242, 0.0358, 0.0338, 0.002, 2.05),
                Ring::squared(-0.260, 0.0324, 0.0306, 0.002, 2.00),
                Ring::squared(-0.270, 0.0268, 0.0254, 0.002, 2.00),
                // Rounded support under the wrist hinge keeps it joined
                // to the sleeve when the palm bends back for a save.
                Ring::oval(-0.290, 0.026, 0.025),
                Ring::oval(-0.309, 0.014, 0.014),
                Ring::oval(-0.315, 0.002, 0.002),
            ],
        ))
    }

    fn cut_thigh(meshes: &mut Assets<Mesh>, grain: Grain) -> Handle<Mesh> {
        meshes.add(Sculptor::rounded_limb(
            grain,
            &[
                // Flesh begins inside the leg opening. Hidden upper
                // thighs would cut through cloth blending with the pelvis.
                Ring::set(-0.292, 0.0730, 0.0710, 0.003),
                Ring::set(-0.340, 0.0685, 0.0672, 0.002),
                Ring::set(-0.420, 0.0550, 0.0550, 0.000),
                Ring::set(-0.455, 0.0520, 0.0520, 0.000),
            ],
            Self::QUADS,
        ))
    }

    fn cut_shin(meshes: &mut Assets<Mesh>, grain: Grain) -> Handle<Mesh> {
        meshes.add(Sculptor::modelled(
            grain,
            &Self::SHIN,
            grain.sides,
            Self::CALF,
        ))
    }

    fn cut_sock_top(meshes: &mut Assets<Mesh>, grain: Grain) -> Handle<Mesh> {
        meshes.add(Sculptor::lathe(
            &{
                let mut band = Sculptor::band(&Self::shin(grain), -0.078, -0.024, 4, 0.0020);
                // Rolled under at the bottom edge, where a turnover is turned
                // over.
                band.insert(
                    0,
                    Sculptor::section(&Self::shin(grain), -0.090).swollen(0.0012),
                );
                band
            },
            grain.sides,
            // Smooth, and the calf under it is what keeps it that way: the
            // turnover's rolled edge has only a millimetre of clearance
            // over the sock, so [`Self::CALF`] is written to start below
            // this band rather than to be followed through it.
            Relief::SMOOTH,
        ))
    }

    fn cut_boot(meshes: &mut Assets<Mesh>, grain: Grain) -> Handle<Mesh> {
        meshes.add(Sculptor::part(
            grain,
            &[
                Ring::set(-0.040, 0.026, 0.062, 0.024),
                Ring::set(-0.032, 0.040, 0.086, 0.022),
                Ring::set(-0.018, 0.047, 0.097, 0.016),
                Ring::set(0.000, 0.048, 0.096, 0.006),
                Ring::set(0.018, 0.044, 0.080, -0.008),
                Ring::set(0.034, 0.036, 0.058, -0.018),
                Ring::set(0.046, 0.026, 0.038, -0.022),
            ],
        ))
    }

    fn cut_hair(meshes: &mut Assets<Mesh>, grain: Grain) -> [Option<Handle<Mesh>>; 4] {
        [
            None,
            Some(meshes.add(Self::cap(grain, 0.100, 0.005, 0.0498))),
            Some(meshes.add(Self::cap(grain, 0.092, 0.009, 0.0586))),
            Some(meshes.add(Self::cap(grain, 0.084, 0.017, 0.0790))),
        ]
    }

    fn cut_print(
        meshes: &mut Assets<Mesh>,
        grain: Grain,
        at: f32,
        height: f32,
        facing: f32,
        arc: f32,
    ) -> Handle<Mesh> {
        meshes.add(Sculptor::decal(
            &Self::shirt(grain),
            Self::TRUNK,
            at,
            height,
            facing,
            arc,
            Self::PRINT_LIFT,
        ))
    }

    /// A cap of hair over the skull, coming down to `from` at the sides,
    /// standing `swell` proud of the head, and buried `recede` inside the face
    /// where it starts.
    ///
    /// The burial FADES with height and then reverses, and that is the whole
    /// trick: down at the temple the cap's front edge is inside the head and
    /// by the crown it is out over it, so the curve where the two surfaces
    /// cross IS the hairline — a real one, higher up the middle of the
    /// forehead than at the temples, because the skull is rounder there. A
    /// constant burial either sinks the hair to the crown or sits it down over
    /// the eyebrows, and there is no value in between that works.
    fn cap(grain: Grain, from: f32, swell: f32, recede: f32) -> Mesh {
        // Keep the fitted edge and give the crown a swept part. The
        // skulls share the same scalp above the temples.
        let mut cap = Sculptor::new(grain.head_sides, Relief::SMOOTH);
        cap.loft(&Self::cap_rings(grain, from, swell, recede), Vec3::ZERO);
        for [x, y, z] in &mut cap.positions {
            let crown = ((*y - Self::HAIRLINE) / 0.045).clamp(0.0, 1.0);
            let wave = (*x * 170.0 + *z * 34.0).sin();
            let part = (1.0 - ((*x + 0.027 + *z * 0.12) / 0.009).abs()).max(0.0);
            *y += crown * swell * (0.50 + 0.16 * wave - 0.31 * part);
            *x += crown * swell * 0.28;
        }
        cap.build()
    }

    /// The profile of that cap, apart from the lathe so the hairline it
    /// produces can be measured rather than looked at.
    fn cap_rings(grain: Grain, from: f32, swell: f32, recede: f32) -> Vec<Ring> {
        const STEPS: usize = 20;
        /// Where the cap stops following the skull and pinches to its own
        /// crown, as a DEPTH below the crown.
        ///
        /// A depth rather than a height, which it used to be. Written out as a
        /// height it was a number that happened to sit under a skull 255 mm
        /// tall, and the moment the crown came down to where a photographed
        /// head actually ends it was above it — so the cap climbed past the
        /// top of the head and then dived back to close, and every player
        /// with hair took the field with a chimney on him.
        const SHOULDER: f32 = 0.009;
        /// How many spans the dome over the top of it closes in.
        const CLOSE: usize = 4;

        let crown = Self::SKULL[Self::SKULL.len() - 1];
        // Sampled finely, and it has to be. Both profiles are lofted through
        // curves rather than in straight lines, but a cap that took only a
        // handful of samples of the head it covers would still cut inside it
        // between them — and where it does, a ring of bare scalp comes through
        // the hair. Every player took the field wearing a tonsure once
        // already; see `the_hair_leaves_a_hairline`.
        let skull = Self::skull(grain);
        let span = (crown.y - SHOULDER) - from;
        let mut rings: Vec<Ring> = (0..=STEPS)
            .map(|step| {
                let y = from + span * step as f32 / STEPS as f32;
                let along = ((y - from) / span).clamp(0.0, 1.0);
                let fade = (1.0 - along) * (1.0 - along);
                // Buried by `recede` at the bottom of the cap, standing
                // `swell` proud of the face by the crown, and the height where
                // that crosses zero is where the hair appears.
                let clearance = recede * fade - swell * (1.0 - fade);
                Sculptor::section(&skull, y).capped(swell, clearance)
            })
            .collect();
        // A spherical closure over the top of the skull.
        //
        // Run straight from the shoulder to a point — which is what this used
        // to do — and a centimetre of profile carries the whole turn from the
        // side of a head to the top of it: a cone so shallow it is a lid, and
        // a straight-sided lid cannot follow a dome, so a ring of bare scalp
        // comes through between the two. Every player with hair took the
        // field wearing a tonsure once already. Two rings placed by hand just
        // under the crown covered the scalp and left a tip standing on it,
        // and one more between those left a crease ruled across it. What
        // closes a dome is a DOME: the sphere through the shoulder ring that
        // meets the axis at the apex, sampled.
        let apex = crown.y + swell * 0.9;
        if let Some(last) = rings.last().copied() {
            let rise = (apex - last.y).max(1e-4);
            let radius = (last.x * last.x + rise * rise) / (2.0 * rise);
            for step in 1..CLOSE {
                let deep = rise * (1.0 - step as f32 / CLOSE as f32);
                let across = (2.0 * radius * deep - deep * deep).max(0.0).sqrt() / last.x.max(1e-4);
                let along = step as f32 / CLOSE as f32;
                rings.push(Ring::set(
                    apex - deep,
                    last.x * across,
                    last.z * across,
                    last.offset + (crown.offset - last.offset) * along,
                ));
            }
        }
        rings.push(Ring::set(apex, 0.0, 0.0, crown.offset));

        // And one BELOW the cap, tucked inside the head all the way round.
        // A cap that simply stops leaves a rim of cloth-thick hair standing
        // off the skin at the nape, which from the side is a hard horizontal
        // line ruled round the back of the head. Diving the last ring inside
        // the skull moves the visible edge to where the two surfaces cross,
        // which is a curve — the same trick the hairline itself is.
        rings.insert(
            0,
            Sculptor::section(&skull, from - 0.024).capped(-0.005, recede + 0.006),
        );
        rings
    }

    /// The two profiles other things are derived from, as the mesh actually
    /// has them — the smooth curve through the control points, not the
    /// polyline between them (see [`Sculptor::curved`]).
    ///
    /// Everything that reads a section off a part has to come through these,
    /// or it is measuring a shape the model does not have: the collar, the
    /// printed panels, the hair and its hairline are all placed to within a
    /// few millimetres of the surface they sit on, and the gap between a
    /// chord and its arc is that same order.
    fn skull(grain: Grain) -> Vec<Ring> {
        Sculptor::curved(grain, &Self::SKULL)
    }

    fn shirt(grain: Grain) -> Vec<Ring> {
        Sculptor::curved(grain, &Self::SHIRT)
    }

    fn seat(grain: Grain) -> Vec<Ring> {
        Sculptor::curved(grain, &Self::SEAT)
    }

    /// Slim deltoid cap. Equal vertical and depth radii keep its surface in
    /// place as the arm swings about X. The pole sits under the shirt; the
    /// outer edge continues into the sleeve without a swollen shoulder pad.
    const SHOULDER_CAP: Vec3 = Vec3::new(0.0680, 0.0630, 0.0630);

    /// **A hand with fingers on it**, which is the only version of a hand that
    /// survives a camera at arm's length.
    ///
    /// It was an ellipsoid, then a tapered paddle with a thumb-shaped lump on
    /// the front of it, and neither is a hand: the thing the eye counts is
    /// FOUR gaps, and no amount of shaping one lump produces them. Four
    /// fingers and a thumb, each its own lathe about its own axis, turned into
    /// place and merged into the palm's buffer — so the whole hand is still
    /// ONE entity and one draw call per arm, which is the only reason twenty
    /// outfield players can afford it (see [`Sculptor::joined`] on what the
    /// frame is actually spent on, and [`Limb::Finger`] for the keeper, whose
    /// digits have to articulate and therefore cannot be merged).
    ///
    /// **It is chiral, and that is why there are two of them.** A relaxed hand
    /// hangs with the palm turned in to the thigh and the fingers falling
    /// toward it — inward, which is `−x` on the right arm and `+x` on the
    /// left. The wrist's frame is not mirrored between the sides (nothing in
    /// [`Joint::pose_in`] rolls the arm), so one mesh cannot serve both: built
    /// once for each `side`, the curl and the thumb come out as mirror images
    /// the way hands do. A negative scale would have done it in one mesh and
    /// would also have turned every triangle inside out.
    fn hand(grain: Grain, side: f32) -> Mesh {
        /// One finger in its two parts, each pointing down its own −y: root
        /// at the knuckle out to the middle joint, and from there to the tip.
        /// Two because a curl is a bend and not a tilt — one straight lathe
        /// can only lean, and every outfielder ran with his fingers splayed.
        const PROXIMAL: [Ring; 4] = [
            Ring::oval(0.012, 0.0096, 0.0100),
            Ring::oval(-0.014, 0.0100, 0.0104),
            Ring::oval(-0.040, 0.0092, 0.0095),
            Ring::oval(-0.050, 0.0090, 0.0093),
        ];
        const DISTAL: [Ring; 5] = [
            Ring::oval(0.006, 0.0091, 0.0094),
            Ring::oval(-0.018, 0.0084, 0.0087),
            Ring::oval(-0.034, 0.0074, 0.0076),
            Ring::oval(-0.043, 0.0058, 0.0060),
            Ring::oval(-0.048, 0.0028, 0.0029),
        ];
        /// Where the middle joint is along the first part, and how much of a
        /// digit's curl each of the two joints takes — the second more than
        /// the first, which is what rounds a relaxed hand.
        const MIDDLE: f32 = -0.044;
        const KNUCKLE_CURL: f32 = 1.4;
        const JOINT_CURL: f32 = 1.9;
        /// Index, middle, ring, little: where along the knuckle line it sits,
        /// how far down the knuckle is, how long the digit is against the
        /// middle one, and how far it is curled.
        ///
        /// The knuckle line runs front to back here, not across, because the
        /// palm faces the thigh — the index is the digit nearest the thumb and
        /// the thumb is forward. The four are not the same length and they do
        /// not curl the same amount; a hand where they are is a comb.
        const DIGITS: [(f32, f32, f32, f32); 4] = [
            (0.0280, -0.062, 0.86, 0.34),
            (0.0094, -0.068, 1.00, 0.37),
            (-0.0094, -0.066, 0.94, 0.41),
            (-0.0275, -0.058, 0.76, 0.47),
        ];
        /// And the thumb, which comes off the SIDE of the palm rather than the
        /// end of it, is shorter and thicker than a finger, and opposes the
        /// other four. It is what says hand rather than mitten.
        const THUMB: [Ring; 5] = [
            Ring::oval(0.014, 0.0126, 0.0130),
            Ring::oval(-0.016, 0.0130, 0.0134),
            Ring::oval(-0.042, 0.0116, 0.0119),
            Ring::oval(-0.060, 0.0098, 0.0100),
            Ring::oval(-0.070, 0.0060, 0.0062),
        ];

        // The palm: from up inside the forearm to the heads of the
        // metacarpals, where the fingers take over.
        //
        // The top two rings cross the forearm's own last one from inside to
        // outside, so the hand covers the rim the forearm ends on instead of
        // stepping in from it. Written the other way round — which it was —
        // the wrist draws as a bright ring and the hand as a separate object
        // hung under it.
        let mut hand = Sculptor::part(
            grain,
            &[
                Ring::squared(0.056, 0.0210, 0.0205, 0.000, 2.05),
                Ring::squared(0.038, 0.0300, 0.0298, 0.001, 2.15),
                Ring::squared(0.012, 0.0252, 0.0332, 0.002, 2.35),
                Ring::squared(-0.024, 0.0206, 0.0392, 0.004, 2.50),
                Ring::squared(-0.052, 0.0192, 0.0416, 0.006, 2.55),
                Ring::squared(-0.072, 0.0172, 0.0400, 0.009, 2.50),
                Ring::squared(-0.086, 0.0138, 0.0344, 0.011, 2.40),
            ],
        );
        for (along, drop, length, curl) in DIGITS {
            let scaled = |rings: &[Ring]| -> Vec<Ring> {
                rings
                    .iter()
                    .map(|ring| Ring {
                        y: ring.y * length,
                        ..*ring
                    })
                    .collect()
            };
            let knuckle = Transform::from_translation(Vec3::new(0.0, drop, along))
                .with_rotation(Quat::from_rotation_z(-side * curl * KNUCKLE_CURL));
            let joint = knuckle
                * Transform::from_translation(Vec3::new(0.0, MIDDLE * length, 0.0))
                    .with_rotation(Quat::from_rotation_z(-side * curl * JOINT_CURL));
            hand = Sculptor::placed(
                hand,
                Sculptor::part_at(grain, &scaled(&PROXIMAL), grain.blob_sides),
                knuckle,
            );
            hand = Sculptor::placed(
                hand,
                Sculptor::part_at(grain, &scaled(&DISTAL), grain.blob_sides),
                joint,
            );
        }
        Sculptor::placed(
            hand,
            Sculptor::part_at(grain, &THUMB, grain.blob_sides),
            Transform::from_translation(Vec3::new(-side * 0.004, -0.020, 0.0250))
                .with_rotation(Quat::from_rotation_z(-side * 0.52) * Quat::from_rotation_x(-0.62)),
        )
    }

    /// A sleeve: the cap above, and whatever hangs below it.
    ///
    /// The cap's rings are the sphere's own profile rather than a hand-written
    /// approximation of it, because the two properties that make it work —
    /// the pole landing inside the shirt, and the surface being invariant as
    /// the arm swings — are properties of a SPHERE and of nothing that merely
    /// looks like one.
    fn sleeve(arm: &[Ring]) -> Vec<Ring> {
        let cap = Self::SHOULDER_CAP;
        let mut rings: Vec<Ring> = [1.000f32, 0.892, 0.703, 0.432, 0.108]
            .into_iter()
            .map(|height| {
                let round = (1.0 - height * height).max(0.0).sqrt();
                Ring::oval(cap.y * height, cap.x * round, cap.z * round)
            })
            .collect();
        rings.extend_from_slice(arm);
        rings
    }

    fn shin(grain: Grain) -> Vec<Ring> {
        Sculptor::curved(grain, &Self::SHIN)
    }

    /// Where the features of a face land on this skull, for whoever is drawing
    /// the texture that wraps it.
    ///
    /// The only crossing between the mesh and the paint, and deliberately the
    /// only one: an eye drawn at a height the skull does not have there ends
    /// up on a cheekbone, and nothing downstream can tell.
    /// Where the five digits of a keeper's glove sit, in the wrist's own
    /// space: four across the knuckle line and a thumb off the inside edge.
    ///
    /// One place, because [`Footballer::assemble`] and the software preview
    /// both walk this hierarchy — a part added to one and not the other
    /// simply does not appear in the pictures the tests draw.
    ///
    /// **Only the rest POSITION lives here now.** The splay that used to be
    /// baked into these transforms has moved into [`Joint::pose_in`], because a
    /// hand that holds one splay forever is the paddle the fingers were
    /// added to stop being — see [`Limb::Finger`]. `pose` reads the knuckle's
    /// own `x` back out of this origin rather than being handed the number a
    /// second time.
    ///
    /// **The four are not interchangeable.** They were: one mesh, one length,
    /// four even steps across the knuckles, which is a comb rather than a
    /// hand. Ordered from the thumb outward, so the index is the one next to
    /// it on either hand, and scaled UNIFORMLY — a little finger is thinner
    /// as well as shorter, and a scale that only shortens shears the segment
    /// hanging off it the moment the finger curls.
    pub fn digits(side: f32) -> [(Limb, Transform); 5] {
        // Across the knuckles, out from the thumb; how far down the knuckle
        // sits, since the line of them is an arc and not a rule; and how big
        // the finger is against the middle one.
        const FINGERS: [(f32, f32, f32); 4] = [
            (0.042, -0.002, 0.98),
            (0.014, 0.000, 1.05),
            (-0.014, 0.004, 0.97),
            (-0.042, 0.012, 0.80),
        ];
        let knuckle = |index: usize| {
            let (across, along, size) = FINGERS[index];
            (
                Limb::Finger(index as u8),
                Transform::from_translation(Vec3::new(
                    -side * across,
                    Self::KNUCKLES + along,
                    0.004,
                ))
                .with_scale(Vec3::splat(size)),
            )
        };
        [
            knuckle(0),
            knuckle(1),
            knuckle(2),
            knuckle(3),
            (
                Limb::Thumb,
                Transform::from_translation(Vec3::new(-side * 0.045, -0.030, -0.010)),
            ),
        ]
    }

    /// The second segment of a finger, in the first one's own space: the two
    /// phalanges past the knuckle, as one part.
    ///
    /// See [`Limb::Finger`] for why there are two of them at all. The offset
    /// is where the proximal segment ends, so the joint is a knuckle and not
    /// a gap.
    pub const KNUCKLE_JOINT: Vec3 = Vec3::new(0.0, -0.047, 0.0);
    pub const THUMB_JOINT: Vec3 = Vec3::new(0.0, -0.035, 0.0);

    /// The knuckle line, in the wrist's own space — where the glove ends and
    /// the fingers start — and how far a finger splays per metre it sits off
    /// the middle of the hand.
    const KNUCKLES: f32 = -0.086;
    pub const SPLAY: f32 = 3.4;

    /// **Read at [`Grain::FULL`] whatever the machine is lathing at**, and
    /// that is deliberate rather than an oversight.
    ///
    /// Everything else derived from a part has to be measured at the grain the
    /// part was actually cut at, or it is placed against a shape the mesh does
    /// not have. This one is the exception, for two reasons. The curve through
    /// the control points is the SAME curve at either grain — only the density
    /// it is sampled at moves — so `cheek` shifts by a fraction of a millimetre
    /// on a 75 mm cheekbone, second order and well under a texel. And the
    /// texture this lays out is painted once per player and, for a
    /// photographed man, fitted to a real head by
    /// [`Portraits`](crate::players::portrait::Portraits): making the layout
    /// answer to the grain would mean two painted sheets per face for a
    /// difference nothing can see. `foot` and `span` are read off the authored
    /// profile and are grain-independent already.
    #[cfg(test)]
    pub fn face_layout() -> FaceLayout {
        Self::layout(0, 1.0)
    }

    pub fn layout(profile: usize, aspect: f32) -> FaceLayout {
        let surface = Head::of(profile);
        let foot = Self::SKULL[0].y;
        let crown = Self::SKULL[Self::SKULL.len() - 1].y;
        FaceLayout {
            foot,
            span: crown - foot,
            cheek: surface.width(Self::EYES),
            surface,
            aspect,
            eyes: Self::EYES,
            brow: Self::BROW,
            nostrils: Self::NOSTRILS,
            mouth: Self::MOUTH,
            chin: Self::CHIN,
            hairline: Self::HAIRLINE,
        }
    }
}

/// Which limb a joint drives. The rig is small enough that the run cycle can be
/// written out per joint rather than sampled from an animation clip.
#[derive(Clone, Copy)]
pub enum Limb {
    /// The seat of the shorts. It never turns — it is only here so that it
    /// rides the bob with the rest of the body instead of staying behind.
    Pelvis,
    Torso,
    Head,
    Shoulder,
    Elbow,
    /// The hand. Only ever visibly articulated on a goalkeeper — but a hand
    /// welded in line with its forearm is exactly what makes a save read as a
    /// mannequin being swung about, so the joint exists for everybody and the
    /// run cycle simply asks very little of it.
    Wrist,
    /// One finger of a keeper's glove, `0` the index and `3` the little,
    /// and the second segment of the same finger.
    ///
    /// **A hand is the one part of a goalkeeper an eye tracks**, and until
    /// now the five digits were welded to the mitt at a fixed splay: the
    /// same open paddle whether he was spreading his hands at a shot,
    /// closing them round a ball he had caught, punching a cross away or
    /// walking back to his line with nothing to do. Which is to say the rig
    /// had a hand-shaped object and no hand — reported as *"he just sticks
    /// them out"*.
    ///
    /// Two segments rather than one because the difference between an OPEN
    /// hand and a CLOSED one is most of the point, and a single hinge cannot
    /// draw a fist: rotated far enough to close, one rigid finger is a blade
    /// lying flat across the palm. Two put the tip back where a knuckle
    /// would.
    Finger(u8),
    Knuckle(u8),
    /// …and the thumb, which is the digit that says *hand* rather than
    /// *mitten*: it comes off the side, it opposes the other four, and it is
    /// the one that closes last.
    Thumb,
    ThumbTip,
    Hip,
    Knee,
    /// The foot.
    ///
    /// A boot welded in line with its shin is to a run what a hand welded
    /// in line with its forearm is to a save — see [`Limb::Wrist`], which
    /// exists for exactly the same reason. It is also the joint a viewer
    /// reads FIRST, because it is the one touching the ground: a leg that
    /// swings through and plants a flat, rigid foot is the difference
    /// between a footballer and a marionette, and "very stiff in their
    /// movements" is what it looks like from the stand.
    Ankle,
}

/// One articulated joint of one player.
#[derive(Component)]
pub struct Joint {
    /// The actor this limb belongs to; the run cycle is kept there.
    pub owner: Entity,
    limb: Limb,
    /// −1 on the left of the body, +1 on the right, 0 down the middle.
    side: f32,
    /// Where the joint sits at rest, so the bob can be added back onto it.
    origin: Vec3,
}

/// **The four joins of a running foot's cycle**, in radians of it, for one
/// leg with its mid-stance at π: where it lands, lifts, reaches its furthest
/// point behind and its furthest point ahead. See [`Joint::run_path`], which
/// draws the path between them; the knee's fold and the body's settle onto
/// the leg read their timing from here so the three cannot disagree.
#[derive(Clone, Copy)]
struct Footfall {
    planted: f32,
    leaving: f32,
    behind: f32,
    ahead: f32,
}

impl Footfall {
    /// For a stride whose swing amplitude puts the foot `reach` metres
    /// either side of the hips per unit of the path — see [`Joint::footfall`].
    fn of(reach: f32) -> Self {
        let contact = (Joint::SWEEP / reach).clamp(0.6, 2.4);
        let touchdown = contact * Joint::TOUCHDOWN_SHARE;
        let off = (2.0 * Joint::LINGER / reach).clamp(0.4, 1.8);
        let planted = PI - touchdown;
        let leaving = PI + contact - touchdown;
        Footfall {
            planted,
            leaving,
            behind: leaving + off,
            ahead: planted + TAU - Joint::LANDING,
        }
    }

    /// How long the foot is on the turf, in radians of the cycle.
    fn contact(self) -> f32 {
        self.leaving - self.planted
    }

    /// How far ahead of the hips the foot lands, in units of the swing.
    fn touchdown(self) -> f32 {
        PI - self.planted
    }

    /// …and how far behind them it lifts.
    fn lift_off(self) -> f32 {
        self.leaving - PI
    }
}

/// **What a leg does off the stride to keep its sole where it came down**:
/// the hip's flexion and splay and the knee's fold, in radians, how far into
/// a step it is lifting a foot it has let go of, 0..1, and how much of the
/// hold is drawn. See `PlayerActor::plant_feet`.
#[derive(Clone, Copy, Default)]
pub struct Hold {
    pub flex: f32,
    pub splay: f32,
    pub fold: f32,
    pub lift: f32,
    pub weight: f32,
}

/// **One leg as the gait poses it**: its hip socket, knee and sole, and the
/// axis the knee folds about, all in the carriage's frame.
#[derive(Clone, Copy)]
pub(crate) struct Leg {
    socket: Vec3,
    knee: Vec3,
    pub(crate) sole: Vec3,
    hinge: Vec3,
}

impl Leg {
    /// **What keeping this sole at `to` takes**, `to` in the carriage's
    /// frame: the knee folded until the sole is as far from the hip as `to`
    /// is, then the whole leg turned about the hip onto it — as flexion,
    /// splay and fold on top of the gait's own pose — and how far the sole
    /// still misses `to` by, where the knee would have to straighten past
    /// [`Leg::STRAIGHT`] or close past [`Leg::DEEPEST`] to get there.
    ///
    /// Differences from the gait's pose throughout, so a sole held where the
    /// stride has it takes nothing at all, whatever the solves that placed
    /// it make of it. The fold is kept within `folds`, which is how fast the
    /// knee is let follow.
    pub(crate) fn reach(&self, posture: &Posture, to: Vec3, folds: (f32, f32)) -> (Vec3, f32) {
        let thigh = self.knee.distance(self.socket);
        let shin = self.sole.distance(self.knee);
        let wanted = to.distance(self.socket);
        let inside = |reach: f32| {
            ((thigh * thigh + shin * shin - reach * reach) / (2.0 * thigh * shin))
                .clamp(-1.0, 1.0)
                .acos()
        };
        // ⚠ Lengthened softly against what is left to straight, rather than
        // clamped there: the angle inside a nearly straight knee is so
        // sensitive to the length of the leg that a centimetre of it a frame
        // is half a radian, and a clamp stops it dead in a frame. Measured
        // from the leg as the stride has it, so a hold on the stride's own
        // spot still takes nothing.
        let now = self.sole.distance(self.socket);
        let reach = if wanted <= now {
            wanted
        } else {
            let slack = ((thigh + shin) * Self::STRAIGHT - now).max(1e-4);
            now + slack * ((wanted - now) / slack).tanh()
        };
        let bent = inside(reach).max(Self::DEEPEST);
        let fold = (inside(now) - bent).clamp(folds.0, folds.1);
        let sole = self.knee + Quat::from_axis_angle(self.hinge, fold) * (self.sole - self.knee);
        let unturned = posture.turn.inverse();
        let (from, to) = (
            unturned * (sole - self.socket),
            unturned * (to - self.socket),
        );
        let splay = |at: Vec3| at.x.atan2(-at.y);
        let flex = |at: Vec3, splay: f32| {
            let along = Quat::from_rotation_z(-splay) * at;
            (-along.z).atan2(-along.y)
        };
        let (wide, aimed) = (splay(from), splay(to));
        (
            Vec3::new(flex(to, aimed) - flex(from, wide), aimed - wide, fold),
            (wanted - from.length()).abs(),
        )
    }
    /// The straightest a held leg goes, as a share of thigh and shin laid end
    /// to end…
    const STRAIGHT: f32 = 0.995;
    /// …and the tightest the angle inside its knee closes, in radians.
    const DEEPEST: f32 = 1.6;
}

/// How a player is moving right now, in the only two terms the pose needs:
/// where in the stride they are, and how hard they are running.
#[derive(Clone, Copy)]
pub struct Gait {
    pub phase: f32,
    /// Angular stride speed in radians per second of match time.
    /// Limb inertia follows cadence, including each player's stride length.
    pub cadence: f32,
    /// Sprung arm recoil across/along the chest when changing velocity.
    pub arm_balance: Vec2,
    /// 0 standing, 1 flat out.
    pub run: f32,
    /// −1..1, fixed for the life of a player: how he carries himself.
    ///
    /// Twenty-two figures running one identical animation is most of what
    /// reads as "robots" — more than any amount of geometry. Real players
    /// are individually recognisable at distance almost entirely by
    /// carriage: how wide the arms are held, how bent the elbows, how far
    /// forward the shoulders go. One number per player, applied to those
    /// three, is enough to break the lockstep.
    pub signature: f32,
    /// A slow cycle in radians that runs on the clock rather than on ground
    /// covered, so it keeps going when a player is not.
    ///
    /// Standing still was literally standing still: every amplitude in this
    /// rig is scaled by `run`, so at rest a footballer froze into a statue.
    /// The path trace says that is most of the pitch most of the time —
    /// forwards are stationary 68% of a match and keepers 77% — so a frozen
    /// idle is not an edge case, it is the default state of the scene.
    pub idle: f32,
    /// How hard he is turning, −1..1, for the lean into it.
    pub turn: f32,
    /// Where he is looking, as a yaw off his own facing in radians. A player
    /// watches the ball; his head does not sit welded to his chest.
    pub look: f32,
    /// And how far up or down, in radians: positive when the ball is above
    /// his eyeline. Without it a keeper tracks a cross along the floor and
    /// then catches it above his head without ever having looked at it.
    pub look_pitch: f32,
    /// 0 for everybody all match; ramps to 1 for the one player who has the
    /// ball in his hands — a keeper who has gathered it, or the man walking
    /// it back to the centre circle after a goal.
    ///
    /// A keeper who had gathered the ball was posed exactly like one who had
    /// not: arms hanging at his sides, swinging with the run cycle, while the
    /// ball hung at chest height inside his own torso. This is the signal that
    /// brings the forearms up and settles the chest so it can sit in his
    /// hands instead.
    ///
    /// Not a throw-in, which is also a ball in both hands: there the arms
    /// belong to the throw. See [`Self::throw_in`].
    pub carry: f32,
    /// 0..1: he is off his feet and committed. Only ever non-zero for a
    /// goalkeeper — see [`crate::players::actors::Actors::animate`] for how a
    /// dive is told from a run.
    ///
    /// The topple itself is not here: a body going horizontal is a rotation
    /// of the WHOLE figure and belongs on [`Carriage`]. What this drives is
    /// everything the limbs do differently once he has left his feet — the
    /// run cycle cut dead rather than faded out.
    ///
    /// On the instant, and held long after he lands: a keeper does not stand
    /// straight back up.
    pub dive: f32,
    /// 0..1: how far through the extension he is, ramped across the flight.
    ///
    /// The single most important number in a save, and the one this rig used
    /// not to have. `dive` says he has left the ground, and it is true within
    /// a frame of take-off; a man in the air is then in exactly one pose for
    /// the next four hundred milliseconds, which is most of what made a save
    /// look like a photograph being slid across the grass. Measured off a
    /// recorded match, a keeper is airborne for 390–660 ms with a median of
    /// 450 — long enough that every part of the extension has to be drawn:
    /// he leaves the ground gathered, opens out, and is at full stretch by
    /// the time he arrives.
    ///
    /// Ratchets: it climbs over the flight and is given back only by the
    /// recovery, because nobody folds himself up again mid-air.
    pub stretch: f32,
    /// 0..1: how long he has been down since the landing.
    ///
    /// The pose he lands in is not the pose he lies in. This is what takes
    /// him from full stretch to a man curled on his side with the ball
    /// pulled in — and it is scaled by `dive`, so it goes away as he gets up
    /// rather than pinning him to the turf.
    pub grounded: f32,
    /// −1..1: which way he went, as a share of his travel across his own
    /// body. ±1 is a dive flat across the goal, 0 one straight down the
    /// pitch at a striker's feet.
    ///
    /// Nothing in this rig used to know, so both arms and both legs did the
    /// same thing as each other — the superman, and the one pose no
    /// goalkeeper has ever adopted. A save has a lead side: the top arm goes
    /// through the ball, the bottom one trails, the underneath leg stays
    /// straight and the top one folds.
    pub lead: f32,
    /// 0..1: both arms thrown out to their full length, for the dive and for
    /// the standing leap at a cross. Held apart from `dive` because a keeper
    /// jumping at a corner reaches without toppling at all.
    pub reach: f32,
    /// 0..1: on his toes with a shot on — knees bent, weight forward, gloves
    /// up and out.
    ///
    /// A keeper spends the overwhelming majority of a match on his feet
    /// (measured: `Standing` alone is 8770 s of one recording against 48 s
    /// of `Diving`), and until now he spent all of it standing exactly like
    /// a centre-forward waiting for a throw-in. The set position is the
    /// posture the save comes out of, so a dive with nothing in front of it
    /// arrives from nowhere.
    pub set: f32,
    /// 0..1: he has the ball, at full stretch, in the air.
    ///
    /// The difference between a save and a catch, and they do not look alike:
    /// a keeper covering his goal has his gloves half a metre apart because
    /// he is trying to be in two places, and one who has actually got the
    /// thing brings both hands onto it. Without this, a ball claimed at full
    /// stretch hangs between two gloves that never close.
    pub claimed: f32,
    /// Where he is in a kick: −1 at the top of the backswing, 0 at the
    /// instant the boot meets the ball, +1 at the end of the follow through.
    /// 0 for everybody not kicking, which is why it must be read together
    /// with `power`.
    ///
    /// The ball is struck 14.8 times a minute in a recorded match and none of
    /// it used to be drawn: the ball left, the player kept running, and the
    /// single most repeated action in football was a thing that happened to
    /// the ball rather than a thing anybody did.
    pub swing: f32,
    /// How hard, 0..1 — a five-yard pass and a shot from twenty are the same
    /// movement at very different amplitudes. Doubles as the gate on the
    /// whole kick: at zero none of it applies.
    pub power: f32,
    /// Which boot: −1 left, +1 right, 0 nobody.
    pub foot: f32,
    /// How big a run cycle this player has, about 1.0 — hips, knees, arms
    /// and the bob, together. See `Complexion::spring`.
    ///
    /// Held apart from [`Self::signature`] on purpose: that one carries how
    /// he holds his ARMS, and a squad whose stride amplitude is cut from
    /// the same bits as its arm carriage has half as many kinds of runner
    /// in it as it looks like it has.
    pub spring: f32,
    /// **How bent he runs at the elbow**, −1 nearly straight to +1 folded
    /// tight.
    ///
    /// The most individual thing about a runner seen from the touchline, and
    /// until now it was `signature` — the same number that set how WIDE he
    /// holds his arms, how far forward he leans and which of his two arms
    /// does more. Nine separate things came off that one hash, so the whole
    /// squad varied along ONE axis: a man with his arms held wide always
    /// also ran bent-elbowed and leaning. It is the argument [`Self::spring`]
    /// already makes about [`Self::signature`], made twice more — one hash
    /// gives two kinds of runner and four independent hashes give sixteen.
    pub elbows: f32,
    /// **…and how far forward he carries himself**, −1 upright to +1 over
    /// his own feet. Same argument.
    pub lean: f32,
    /// **How far his feet point OUT**, in radians, and 0 for a man who runs
    /// dead straight.
    ///
    /// [`Joint::TOE_OUT`] is a constant 0.20 for the whole squad and — the
    /// part that matters — it is scaled by `course.x`, so it is only ever
    /// non-zero in a SIDE-STEP. Measured, an outfielder is travelling
    /// forwards on 93% of the frames he is moving in, so essentially every
    /// boot on the pitch pointed dead along its own run, all match. The
    /// ankle exists precisely because a welded foot is the first thing an
    /// eye picks out (see [`Limb::Ankle`]), and how far a man toes out is
    /// one of the most visible things about him.
    pub toes: f32,
    /// 0..1 over a keeper throwing the ball out, which is the same swing
    /// routed to his shoulder instead of his hip. Peaks at the release.
    pub throwing: f32,
    /// **How hard a keeper's throw or a throw-in is**, 0..1 — the size of
    /// the sweep, where [`Self::throwing`] and [`Self::throw_in`] are only
    /// how much of the pose it has. Both sweeps go past half a turn, and a
    /// pose half a turn away has no halfway point: carried as a share of the
    /// blend, a gentle throw snapped nearly three radians in one frame as it
    /// went over the top. See [`Joint::heaved`].
    pub heft: f32,
    /// −1..1: driving off the mark at +1, pulling up short at −1.
    ///
    /// A footballer changes pace far more often than he changes direction,
    /// and the rig had a lean for the turn but nothing at all for this — so
    /// a man going from a standstill to a sprint did it bolt upright, and one
    /// stopping dead just stopped.
    pub drive: f32,
    /// 0..1: the ball is at his feet.
    ///
    /// Measured, somebody is within a stride of a slow ball in 72% of frames,
    /// so this is the standing condition of one player on the pitch rather
    /// than a rare event — and the man with the ball ran identically to the
    /// twenty-one without it.
    pub carrying: f32,
    /// 0..1: an outfielder off the ground — a header, not a save.
    ///
    /// Its own signal because the sprawl is not one: twelve outfield players
    /// in a recorded match leave the turf, up to 1.13 m, and every one of
    /// them was being drawn toppling sideways with both arms over his head
    /// like a keeper going full length.
    pub jump: f32,
    /// Keeper's flight progress (launch 0, apex 0.5, landing 1) and drive leg.
    pub jump_phase: f32,
    pub jump_foot: f32,
    /// Give through the chest and elbows just after a standing save.
    pub save_recoil: f32,
    /// 0..1: **how much of a dive's take-off is still in his legs** — 1 as
    /// he leaves the ground, gone by the time he is stretched out. See
    /// [`Joint::dive_leg`].
    pub push: f32,
    /// 0..1: how far in FRONT of him a dive reaches rather than over his
    /// head — 0 for one flat across his goal, 1 for one at a man's feet.
    pub smother: f32,
    /// The landing of a dive, as a spring: positive pressed into the turf,
    /// negative rebounding off it.
    pub thud: f32,
    /// **The take-off he is loading for**, in his own frame: the way it
    /// goes, scaled by how far into the load he is. Zero for anybody not
    /// about to leave the ground.
    pub coil: Vec2,
    /// 0..1: he is heading the ball rather than kicking it, read together
    /// with `swing` exactly as `power` is.
    ///
    /// A ball arriving above head height is met with a head, and every one of
    /// them used to be drawn as a leg swing — a man at the back post hooking
    /// his boot up past his own ear at a cross. The action is nothing like a
    /// kick: it comes from the spine rather than the hip, the arms go out
    /// instead of counter-swinging, and the contact is at the top of the
    /// player rather than the bottom.
    pub header: f32,
    /// 0..1: a two-handed throw-in, ditto.
    ///
    /// The other strike a footballer makes that is not a kick, and there are
    /// forty-odd of them in a match. Both arms, over the head, feet planted —
    /// which is why it cannot borrow the keeper's throw, that one being
    /// pointedly one-armed.
    pub throw_in: f32,
    /// 0..1: **a pass arriving, taken on the inside of the boot** — the
    /// receiving leg out to it, turned so the boot faces it, the standing
    /// knee giving, the arms out. Rides `swing` like every strike: fully
    /// out AT contact, which is the whole point of it, and back under him
    /// through the follow-through as the ball settles at his feet.
    ///
    /// Measured over a recording a pass arrives at 33 m/s on one sample
    /// and sits at 2 m/s on the man's own centre on the next, and nothing
    /// on him moved: the ball simply stopped at his chest line. The most
    /// repeated thing in the game after the pass itself, and it was drawn
    /// as a thing that happened to the ball.
    pub trap: f32,
    /// …and where the boot meets it, in his own frame: `x` across him, `y`
    /// ahead, metres. See `Kick::at`.
    pub trap_at: Vec2,
    /// 0..1: he has just conceded.
    ///
    /// The only thing in this rig that is not derived from the position track,
    /// and it cannot be: eleven men standing still because they are sick and
    /// eleven standing still because they are waiting look identical from
    /// above. See [`Aftermath`](crate::players::aftermath::Aftermath) for where
    /// the signal comes from.
    ///
    /// Drives a slump — head down, shoulders forward, and the hands either
    /// on the head or on the hips. Nobody in football reacts to conceding by
    /// standing normally, and until this existed everybody did.
    pub despair: f32,
    /// …and 0..1 for the other eleven, who are sprinting to a corner flag
    /// with their arms up. Held apart rather than signed into one number
    /// because they are not opposites: one is a collapse and the other is an
    /// extension, and blending through zero would put a man who has just
    /// scored briefly into the pose of a man who has just conceded.
    pub elation: f32,
    /// **Hands on the head**, 0..1 — and it is the whole weight, mood
    /// included, not a selector that only means anything multiplied by
    /// [`Self::despair`].
    ///
    /// One of FOUR things a man does when the ball hits his net, and they do
    /// not blend into one another: the interpolation between hands on the
    /// head and arms hanging is a man holding them out sideways, which is
    /// neither. So the reaction is picked per player and the rest stay at
    /// zero — see [`Self::hands_on_hips`] and [`Self::doubled_over`], and
    /// the arms simply hanging, which is what is left when all three are
    /// zero.
    pub hands_to_head: f32,
    /// **Hands on the hips**, 0..1 — the other half of how a beaten player
    /// stands, and what a goalkeeper does for most of a match.
    ///
    /// ⚠ This was TRIED AND DROPPED in August 2026 with the note *"a pose
    /// the skeleton cannot reach is not a pose"*: with the elbow out, the
    /// forearm could only point forward and out, and what it drew was a man
    /// holding an invisible tray. That was true of the rig as it stood — it
    /// had no rotation about an arm's own long axis. It has one now, because
    /// the standing save needed a yaw at the shoulder
    /// ([`Joint::SAVE_ACROSS`]), and a yaw applied to an arm that is still
    /// hanging IS the long-axis roll. Composed innermost, so it turns the
    /// plane the elbow bends in without moving the upper arm at all. See
    /// [`Joint::HIPS_TURN`].
    pub hands_on_hips: f32,
    /// **Bent double with his hands on his knees**, 0..1 — the third, and
    /// the one that reads from furthest away, because it changes the
    /// silhouette rather than the arms.
    pub doubled_over: f32,
    /// **A goalkeeper with nothing to do**, 0..1: gloves up in front of him,
    /// clapping, shouting his back four up the pitch.
    ///
    /// The one thing in this rig that is neither derived from the recording
    /// nor handed over by the page — and it does not need to be. A keeper is
    /// out of the game for most of a match (measured: `Standing` alone is
    /// 8770 s of one recording), and what a real one does with those minutes
    /// is organise people. Drawn as a statue with his arms by his sides he
    /// is the only man on the pitch doing nothing at all, which is both
    /// wrong and, since the camera is often on him, conspicuous.
    ///
    /// Runs on the match clock and a per-player offset, so no two keepers
    /// are ever doing it at once and nothing has to be recorded.
    pub urging: f32,
    /// …and pointing somebody into position, SIGNED: negative for the left
    /// arm, positive for the right, magnitude 0..1.
    ///
    /// One field rather than two because only one arm ever goes, and which
    /// one is as much a part of the gesture as how far.
    pub pointing: f32,
    /// **How far off the floor he has pushed**, 0 flat out and 1 back on his
    /// feet — and 0 for anybody who never went down.
    ///
    /// A body coming up off the grass used to be the topple angle decaying
    /// to nothing with every limb frozen in the pose it landed in: a plank
    /// on a hinge at the hips, which is exactly how it was reported —
    /// *"he gets up like a robot"*. Getting up is a SEQUENCE. He rolls onto
    /// his front, gets a hand and a knee under himself, and pushes; and the
    /// hand and the knee are the whole of what makes it read as a man rather
    /// than a rotation.
    pub rising: f32,
    /// **How far from upright the CARRIAGE has him**, in radians — 0
    /// standing, π/2 flat on the grass.
    ///
    /// The one thing the pose never knew about the transform it is drawn
    /// under, and three separate faults came out of not knowing it. Every
    /// angle in this rig is measured against the body's own frame, which is
    /// right for a footballer standing on the turf and useless for one
    /// halfway through getting off it: an arm told to hang points wherever
    /// the trunk is pointing, and the trunk is somewhere between horizontal
    /// and vertical and moving. The limbs that have to find the GROUND —
    /// the thigh he kneels on, the arm he pushes with — take their angle
    /// off this instead, and then keep a constant angle to the world while
    /// the body turns under them.
    ///
    /// Zero for twenty-one players out of twenty-two, all match.
    pub over: f32,
    /// **He is on the grass AND he has just conceded**, 0..1.
    ///
    /// [`Self::despair`] is switched off by [`Self::dive`], and has to be —
    /// every slump in this rig is a pose for a man standing up, and applied
    /// to one lying down they put his arms through the turf. The upshot was
    /// that the four seconds a beaten keeper spends face down in his own
    /// six-yard box, which is the most recognisable image in the sport, had
    /// no reaction in them at all: he lay there in the neutral landing curl
    /// and then stood up. This is the channel for what he does DOWN THERE.
    pub beaten: f32,
    /// **Which way he is going, in the frame his LEGS are in**: `x` across
    /// his own body to his right, `y` out in front of him, together a unit
    /// vector while he is moving and zero while he is not.
    ///
    /// ⚠ **In the frame of his legs, not of his chest** — the two differ by
    /// [`Self::open`], and the whole of the lateral gait is what is left
    /// over once his legs have turned onto his run. Everybody who is running
    /// faces the way he is going, so for twenty-one players out of
    /// twenty-two this is `(0, 1)` and every term it drives collapses to the
    /// plain run cycle. The exception is the man the whole of this rig was
    /// hardest on: measured over a recorded match, of the frames where a
    /// keeper is moving with the ball inside forty metres, **47% are
    /// BACKWARD and 19% SIDEWAYS** — he retreats onto his line and shuffles
    /// across it facing the play, and he does the overwhelming majority of
    /// it slowly. Drawn as a forward run cycle that is one third short of
    /// the ground he covers, that is a man being slid across the grass,
    /// which is exactly how it was reported.
    pub course: Vec2,
    /// **How far his legs have turned off his chest onto the way he is
    /// going**, in radians, positive to his right.
    ///
    /// The single thing that separates a footballer from a goalkeeper in
    /// lateral movement, and the rig had no representation of it at all. A
    /// keeper covering his line is square to the play and MEANS to be: he
    /// side-steps, feet never crossing, and every constant in
    /// [`Joint::SHUFFLE_STANCE`] and below is about him. Nobody else on the
    /// pitch is doing that. An outfielder is across his own body for one of two
    /// reasons — he is jockeying, at walking pace, or his heading has not
    /// finished coming round onto a run he is already on, which
    /// [`crate::players::actors::Actors::PIVOT_RATE`] guarantees will happen
    /// every time anyone changes direction at speed — and the second is the
    /// overwhelming majority of it. **A man arcing round a turn is running, not
    /// shuffling.** Drawn as a keeper's shuffle he crouched a foot and a half
    /// with his feet a metre and a half apart at thirteen steps a second, which
    /// is how it was reported: *"they move sideways like invalids"*.
    ///
    /// So the legs turn onto the course and the chest does not, which is
    /// what "opening the hips" means and what the hips are for. It is not a
    /// second gait with a switch between them: the course is rotated by this
    /// same angle before anything reads it (see
    /// [`crate::players::actors::Actors::underfoot`]), so at a full opening the
    /// lateral terms are all multiplied by a residual `course.x` of nearly
    /// nothing and collapse on their own, and a jockeying defender at a walk
    /// keeps every one of them.
    pub open: f32,
    /// **The hip amplitude the ground he is covering demands**, in radians.
    ///
    /// The stride phase advances by ground covered, so the CADENCE has
    /// always been right; the amplitude did not know about it. A foot planted
    /// on the turf has to travel backwards relative to the body at exactly
    /// the speed the body is travelling forwards, and the sinusoid this rig
    /// swings a leg through does that at mid-stance when its amplitude is
    /// `stride / PI` of ground — which works out at 0.24 m at a walk and
    /// 0.49 m at a sprint, against the 0.19 m and 0.60 m the run cycle
    /// actually drew.
    ///
    /// So it is a FLOOR under the run cycle's own amplitude, not a
    /// replacement: at three metres a second and above the tuned sprint
    /// wins (and should, because a runner has a flight phase and his feet
    /// genuinely do go back faster than the ground), and below it the
    /// ground wins. See [`Joint::HIP_SWING`].
    pub carry_ground: f32,
    /// 0..1: he is playing a ball with his hands, on his feet.
    ///
    /// The save that is not a dive, and the one thing a goalkeeper does more
    /// often than any other that this rig could not draw at all. Measured
    /// over a recorded match, **84% of the balls that arrive at a keeper at
    /// pace arrive at a keeper who is on his feet** — and with `dive` read
    /// off recorded height and `carry` off the ball already being in the
    /// hold band, both of those are zero until after it has stopped. What
    /// was drawn was a ball hitting a man standing with his arms down.
    pub save: f32,
    /// Where he is reaching, in his own frame: `x` across his body, `y` up
    /// and down, each −1..1 over the envelope a set keeper can cover
    /// standing.
    ///
    /// The whole difference between a save low to his right and one up over
    /// his left shoulder, and the reason the reach cannot be one pose: a
    /// keeper's hands go to the ball, and the ball is somewhere different
    /// every time.
    pub save_aim: Vec2,
    /// 0..1: he did not catch it. Open palms deflect it, and the arms
    /// snap through the ball instead of closing on it.
    pub parry: f32,
    /// 0..1: a recorded punch, kept separate from an open-handed parry.
    pub punch: f32,
    /// 0..1: he is on his SPLIT-STEP — off both feet by a few centimetres
    /// as the shot is struck, knees loading, gloves still up.
    ///
    /// The engine hops a keeper four to six centimetres on the tick he
    /// first sees a strike (`KeeperSplitStep`), and the recording carries
    /// it on the same height axis as the dive. Read as a dive it was the
    /// worst frame in the rig: the extension opened, both arms went out,
    /// the run cycle died and a man went full length over a two-inch
    /// bounce. A split-step is the opposite of a commitment — it is what a
    /// keeper does BEFORE he decides — so nothing the dive drives may read
    /// it. The lift itself comes off the recorded height through the
    /// carriage exactly as the dive's does; this is only what the limbs do
    /// while he is up there. See `PlayerActor::track_flight` for how the
    /// two are told apart.
    pub hop: f32,
    /// 0..1: the ABSORB as he comes down off it — a quick extra crouch
    /// past the set that gives back over a fifth of a second.
    ///
    /// The landing is the whole point of a split-step: a body that has
    /// just come down is loaded to push off in any direction, and that is
    /// what makes the hop read as a keeper reacting rather than a man
    /// bouncing. Its own channel rather than the tail of `hop`, because
    /// the hop is a claim about a man in the air and the crouch is a claim
    /// about one on the ground with his weight in his knees — and the two
    /// cost the figure height in opposite directions.
    pub land: f32,
    /// 1 for the two goalkeepers, 0 for the other twenty.
    ///
    /// Most of what is keeper-only in this rig is already gated by a signal
    /// only a keeper ever has — `dive`, `reach`, `claimed`, `set`. The
    /// side-step is not: a defender drifting sideways at a walk takes one
    /// too, and should. What he must not also do is put his hands up in a
    /// goalkeeper's set, which is what [`Joint::armed`] would give him.
    pub keeper: f32,
    /// **How THIS step differs from the last one**, −1..1 on each axis: `x`
    /// for the arms, `y` for the legs. Zero for a man standing still, and
    /// for every hand-written fixture.
    ///
    /// A run cycle is a function of the phase, and a function of the phase
    /// repeats: every stride this rig drew was bit-identical to the one
    /// before it, which is the definition of a loop and the single thing an
    /// eye is quickest to catch. A body does not repeat — measured, a
    /// runner's stride-to-stride kinematics vary by a few per cent, and the
    /// variation is mostly above the waist. Re-rolled once per step and
    /// eased across it (see `PlayerActor::jitter`), so no step is quite the
    /// last one and no joint snaps between them. Two axes off two hashes
    /// so an arm that swings a little wider is not always paired with a
    /// knee that lifts a little higher.
    pub jitter: Vec2,
    /// **The stagger he stands with**, in radians of hip on top of the
    /// resting swing — see `Complexion::stance`. Zero for anybody moving:
    /// it is the pose a stop leaves him in, not a stride.
    pub stance: f32,
    /// 0..1: **he is turning on the spot**, and stepping round to do it.
    ///
    /// A standing man is drawn facing the ball, and the ball moves, so for
    /// the tenth of a match he spends still his heading is slowly coming
    /// round — on planted feet, which is a body on a turntable. Measured,
    /// more than half of all stops are followed by a restart sixty degrees
    /// or more off the line he arrived on. A pivot is a side-step taken
    /// round himself, so this is what turns the lateral gait on for a man
    /// covering no ground at all: see [`Joint::sidling`].
    pub pivot: f32,
    /// Each planted sole held where it came down, left then right.
    pub hold: [Hold; 2],
}

impl Gait {
    /// A player doing nothing at all: standing still, with every layer in
    /// [`Joint::pose_in`] switched off.
    ///
    /// Exists so an actor can carry a gait before it has ever been posed —
    /// see [`PlayerActor::pose`](crate::players::actors::PlayerActor). Not a
    /// `Default`, because three of these fields are 1 and one is a unit
    /// vector, and a zeroed `Gait` is a man with no stride length standing
    /// on a course of nowhere.
    pub fn resting() -> Gait {
        Gait {
            cadence: 0.0,
            arm_balance: Vec2::ZERO,
            phase: 0.0,
            run: 0.0,
            signature: 0.0,
            idle: 0.0,
            turn: 0.0,
            look: 0.0,
            look_pitch: 0.0,
            carry: 0.0,
            dive: 0.0,
            stretch: 0.0,
            grounded: 0.0,
            lead: 0.0,
            claimed: 0.0,
            reach: 0.0,
            set: 0.0,
            jump: 0.0,
            jump_phase: 0.0,
            jump_foot: 1.0,
            save_recoil: 0.0,
            push: 0.0,
            smother: 0.0,
            thud: 0.0,
            coil: Vec2::ZERO,
            swing: 0.0,
            power: 0.0,
            foot: 0.0,
            spring: 1.0,
            elbows: 0.0,
            lean: 0.0,
            toes: 0.0,
            throwing: 0.0,
            heft: 0.0,
            header: 0.0,
            throw_in: 0.0,
            trap: 0.0,
            trap_at: Vec2::ZERO,
            drive: 0.0,
            carrying: 0.0,
            despair: 0.0,
            elation: 0.0,
            hands_to_head: 0.0,
            hands_on_hips: 0.0,
            doubled_over: 0.0,
            urging: 0.0,
            pointing: 0.0,
            rising: 0.0,
            over: 0.0,
            beaten: 0.0,
            // Straight ahead, which is where everybody who is running is
            // going: the decomposition only has anything to say about the
            // man travelling one way and pointed another.
            course: Vec2::Y,
            // Legs square under him: nobody standing still is opening up.
            open: 0.0,
            carry_ground: 0.0,
            save: 0.0,
            save_aim: Vec2::ZERO,
            parry: 0.0,
            punch: 0.0,
            hop: 0.0,
            land: 0.0,
            keeper: 0.0,
            jitter: Vec2::ZERO,
            stance: 0.0,
            pivot: 0.0,
            hold: [Hold::default(); 2],
        }
    }

    /// **How far into the push off the floor he is**, 0 at both ends of the
    /// recovery and 1 in the middle.
    ///
    /// [`Self::rising`] is how far up he has come and [`Self::grounded`] is
    /// how far down he still is, and the whole of getting up lives in the
    /// product: flat out there is nothing to push with, standing there is
    /// nothing to push against, and in between he is on his knees. Times
    /// four because a product of two complements peaks at a quarter, so this
    /// is a weight and not a fraction of one.
    ///
    /// It also does the right thing for a beaten keeper, who stops halfway up
    /// on purpose ([`Actors::KNEELING`](crate::players::actors::Actors)): the
    /// recovery parks exactly where this is largest, and what he holds is the
    /// kneel.
    pub fn kneeling(self) -> f32 {
        (4.0 * self.rising * self.grounded).clamp(0.0, 1.0)
    }

    /// **…and how far into the part of it his HANDS are doing**, which
    /// peaks a third of the way up and not halfway.
    ///
    /// The two are separate because the arm is not long enough for them to
    /// be one. Measured through a real recovery: at a third of the way up
    /// his shoulder is 0.46 m off the grass, which a bent arm can just
    /// reach the turf from; by halfway it is 0.64 m, and the whole arm is
    /// 0.59 m long, so a keeper drawn planting his palms at the peak of the
    /// kneel is planting them a hand's width UNDER the pitch. Which is
    /// exactly what the first version did, by a quarter of a metre.
    ///
    /// `r·(1−r)²` peaks at a third; the 27/4 makes it a weight.
    ///
    /// ⚠ **…and he takes them off again when he arrives.** The curve is
    /// shaped like a transient, and on the kneel shelf it is not one: a
    /// beaten keeper's recovery parks with [`Self::rising`] and
    /// [`Self::grounded`] both pinned, so a man who had finished pushing
    /// was left with his palms planted on the turf and his back folded over
    /// them for as long as he stayed down — several seconds, on the one
    /// pose in the match the camera is certainly pointed at. Rendered, that
    /// is the *"stuck"* half of *"he falls to the side but not completely
    /// and looks stuck in the textures"*.
    ///
    /// What ends the push is being up on his knees, which is exactly what
    /// [`Self::kneeling`] says — so the two are complements and the shelf,
    /// which is where `kneeling` is largest, is where this is smallest.
    /// `PROP_PEAK` puts the peak back where the geometry above wants it
    /// after the complement has taken a bite out of it.
    pub fn propping(self) -> f32 {
        const PROP_PEAK: f32 = 2.6;
        (PROP_PEAK * 6.75 * self.rising * self.grounded * self.grounded)
            .clamp(0.0, 1.0)
            .min(1.0 - self.kneeling())
            .max(0.0)
    }

    /// **How much of him a throw has**, `amount` being its amplitude: all of
    /// it from the wind-up to the release, and back to the run cycle over the
    /// end of the follow-through. A throw comes out of the hold rather than
    /// out of a stride — the amplitude itself brings it on, over the second
    /// he stands holding the ball — and tapered at the far end of the swing
    /// as well, the ball went over his head in two frames. See
    /// [`Joint::taper`].
    fn wound(self, amount: f32) -> f32 {
        amount
            * if self.swing < 0.0 {
                1.0
            } else {
                Joint::taper(self.swing)
            }
    }

    /// **The drive as it shows on him**: none of it while a throw-in has him.
    /// He has planted for it, and on top of the brakes he was still pulling
    /// up on, the arch read as a man falling over backwards.
    fn driving(self) -> f32 {
        self.drive * (1.0 - self.wound(self.throw_in))
    }
}

/// **What every joint of one man shares on one frame**, worked out once
/// rather than at each joint that reads it: how far the legs have opened onto
/// the run, how far his hips ride, what each leg reaches, the list and roll
/// that follow from those, and the blends every limb reads before it does
/// anything of its own. It is the same arithmetic on the same gait the joints
/// used to repeat one at a time, so a figure posed from it is the same figure
/// to the bit.
#[derive(Clone, Copy)]
pub struct Posture {
    opened: f32,
    turn: Quat,
    rise: f32,
    /// Each leg's reach, left then right.
    reach: [f32; 2],
    /// The pelvis's share of the list between the hips.
    ///
    /// ⚠ **Sockets 176 mm apart turn four centimetres of list into thirteen
    /// degrees, and a spine does not pass that on.** Rendered raw onto the
    /// pelvis AND the chest it came to twenty-six degrees and read as a man
    /// falling over sideways rather than one taking a step. The seat of the
    /// shorts takes the geometry, because it sits ON the legs; the chest
    /// takes a quarter of it (see [`Joint::SPINE_ABSORBS`]), because the
    /// lumbar spine is what absorbs the rest — which is also why a person's
    /// head and shoulders stay level while his hips work underneath him.
    roll: f32,
    standing: f32,
    weight: f32,
    taper: f32,
    throwing: f32,
    tossing: f32,
    /// The arm's spring response at each link, shoulder to wrist: at the
    /// stride, then at twice it. See [`Joint::arm_response`].
    arm: [[(f32, f32); 3]; 2],
    arm_drive: f32,
}

impl Posture {
    // The upper arm and hand reverse more slowly than the bent forearm.
    // A longer shoulder response especially softens the rapid return at a sprint.
    const ARM_PERIODS: [f32; 3] = [0.23, 0.14, 0.22];

    pub fn of(gait: &Gait) -> Posture {
        let opened = Joint::opened(gait);
        let reach = [Joint::leg_reach(gait, -1.0), Joint::leg_reach(gait, 1.0)];
        let standing = 1.0 - Joint::cycling(gait);
        let periods = Self::ARM_PERIODS;
        let mut harmonic = *gait;
        harmonic.cadence *= 2.0;
        let mut posture = Posture {
            opened,
            turn: Quat::from_rotation_y(opened),
            rise: Joint::rise(gait, reach),
            reach,
            roll: 0.0,
            standing,
            weight: Joint::swaying(gait.idle * 0.5) * standing,
            taper: Joint::taper(gait.swing),
            throwing: gait.wound(gait.throwing),
            tossing: gait.wound(gait.throw_in),
            arm: [
                periods.map(|period| Joint::arm_response(gait, period)),
                periods.map(|period| Joint::arm_response(&harmonic, period)),
            ],
            arm_drive: 0.12 * Joint::loading(gait),
        };
        posture.roll = (posture.list(1.0) - posture.list(-1.0)) / (2.0 * Physique::HIP_SPREAD);
        posture
    }

    /// Where a joint on the hips sits: raised or lowered with the whole of
    /// him, and turned with the legs.
    ///
    /// **The sockets turn with the legs.** Hips are a pair of joints 176 mm
    /// apart, and once the legs have opened onto the run (see [`Gait::open`])
    /// that line is no longer square across him — at a full crossover it is
    /// fore-and-aft along the way he is going, which is what stops two yawed
    /// legs swinging through each other. Identity for the pelvis and the
    /// torso, whose origins are on the centreline anyway.
    fn ride(&self, origin: Vec3) -> Vec3 {
        self.turn * origin + Vec3::Y * self.rise
    }

    /// **How much lower this hip sits than its partner, in metres.**
    ///
    /// Two legs of the same length, splayed by different angles, cannot both
    /// stand on level ground from level hips: the more splayed one is
    /// vertically shorter. Once the legs stopped being mirror images — which
    /// is the whole of the fix — that stopped being a hypothetical, and an
    /// averaged body height put the flatter foot four and a half centimetres
    /// under the turf.
    ///
    /// A person solves it by dropping the hip on the splayed side, and so
    /// does this. It is also, for free, the pelvic list that a side-step
    /// visibly has and that the rig had no other way to produce: the legs
    /// hang off the carriage rather than off the pelvis, so rotating
    /// [`Limb::Pelvis`] carries the waistband; the hips carry the leg openings.
    fn list(&self, side: f32) -> f32 {
        let (near, far) = if side < 0.0 {
            (self.reach[0], self.reach[1])
        } else {
            (self.reach[1], self.reach[0])
        };
        (near - far) * 0.5
    }

    fn arm_swing(&self, leg: f32, links: usize) -> f32 {
        let mut gain = 1.0;
        let mut phase = leg - Joint::ARM_LAG;
        for (response, lag) in self.arm[0].into_iter().take(links) {
            gain *= response;
            phase -= lag;
        }
        if self.arm_drive <= 0.0 {
            return gain * phase.sin();
        }
        // A short drive and a softer return. Filter the second harmonic at
        // its own frequency so the wrist does not inherit a sharp twitch.
        let mut second_gain = 1.0;
        let mut second_phase = 2.0 * (leg - Joint::ARM_LAG);
        for (response, lag) in self.arm[1].into_iter().take(links) {
            second_gain *= response;
            second_phase -= lag;
        }
        (gain * phase.sin() + self.arm_drive * second_gain * second_phase.sin())
            / (1.0 + self.arm_drive)
    }
}

impl Joint {
    /// The angle the leading leg swings through, standing and at a sprint.
    const HIP_SWING: (f32, f32) = (0.10, 0.62);
    /// How much further than the ground he covers a runner's legs may swing,
    /// as a share — see [`Joint::stepping`], where the flight phase is
    /// bounded by it.
    ///
    /// Zero: the run's flight lives in [`Joint::run_path`] now, and a
    /// planted foot that outruns the turf is a skate whatever it is called.
    const FLIGHT_BONUS: f32 = 0.0;
    /// **How far the knee folds through the recovery**, standing and per
    /// unit of stride — the heel coming up behind him.
    ///
    /// ⚠ The STANDING term is what softens one knee of a man standing still,
    /// and every relative test in this crate measures its boots against
    /// that man. The walking term is the second; the running term the
    /// third, blended in on [`Joint::loading`] — it sits on top of
    /// [`Joint::KNEE_RUN`], so at six metres a second the fold peaks near
    /// 90° and at the recorded substitution pace a little under 100°.
    const KNEE_FLEX: (f32, f32, f32) = (0.16, 2.30, 1.75);
    /// …capped, in units of stride, so the heel stops short of the seat at
    /// the paces the recording holds a man at for most of a match.
    const RECOVERY_MAX: f32 = 0.68;
    /// **The knee a running leg never straightens past**, in radians, at a
    /// full run. A runner lands on a bent knee and leaves on one; the leg
    /// that locks straight in the air in front of him is the goose-step.
    const KNEE_RUN: f32 = 0.25;
    /// **How far the planted foot sweeps under him**, in metres, before the
    /// leg runs out of reach and it has to lift — the contact a leg this
    /// long can carry with the hips down where a run holds them. The same
    /// distance at every pace, so the contact is a shorter share of a faster
    /// stride, which is what a duty factor does.
    const SWEEP: f32 = 0.50;
    /// …and how much of it is in front of him: he lands a little nearer his
    /// hips than he leaves.
    const TOUCHDOWN_SHARE: f32 = 0.44;
    /// **How much further back the foot goes after it lifts**, in metres,
    /// decelerating off the turf's rate while the heel comes up. In metres
    /// like the sweep, so a long-strided man's heel is never asked to go
    /// further behind him than a folded leg reaches — past that the hip
    /// solve saturates and the foot goes up instead, seventy centimetres
    /// into the air.
    const LINGER: f32 = 0.28;
    /// …and how long the foot takes to get back onto the turf's rate before
    /// it lands, in radians of the cycle: the paw back onto the grass.
    const LANDING: f32 = 0.50;
    /// Where in the swing the knee is deepest, as a share of the whip from
    /// the back peak to the front one — while the foot is still well behind
    /// him, so the thigh is near vertical under a folded knee rather than
    /// hoisted in front of him by one.
    const TUCK_AT: f32 = 0.35;
    /// How far ahead of a landing, and behind a lift-off, the body starts to
    /// settle onto the leg — in radians of the cycle. See [`Joint::planted`].
    const SETTLE_RAMP: f32 = 0.80;
    /// …and how much of it varies from one step to the next, as a share.
    /// See [`Gait::jitter`].
    const KNEE_JITTER: f32 = 0.07;
    /// How much wider or narrower one step's arm swing is than the last, as
    /// a share. Ditto.
    const ARM_JITTER: f32 = 0.09;
    /// **How far behind the legs the arms swing**, in radians of the cycle.
    ///
    /// Every joint in this rig used to reach its extreme on the same frame:
    /// the arm hit the back of its swing exactly as the opposite leg hit the
    /// front of its stride, and the chest finished turning exactly as the
    /// hips did. Nothing on a body is that punctual. The arms are driven
    /// by the trunk, which is driven by the legs, and each answers a little
    /// after the one before it — what animators call overlapping action and
    /// what, absent, is most of why a figure reads as a mechanism with every
    /// part on one crankshaft. About five per cent of a cycle at the arms
    /// and a little more at the chest.
    const ARM_LAG: f32 = 0.30;
    /// …and the chest behind the hips, likewise.
    const CHEST_LAG: f32 = 0.34;
    /// **How far the trunk nods as the stance leg takes his weight**, in
    /// radians at a flat sprint. Twice a cycle, forward as the body comes
    /// down onto the planted foot and back as it pushes off — the one
    /// visible consequence of a footballer having mass. The head keeps its
    /// level against it exactly as it does against the lean.
    const LOAD_NOD: f32 = 0.038;
    /// Where in the cycle the nod is furthest forward, as a phase offset on
    /// the doubled stride: just after the foot has taken his weight.
    const LOAD_NOD_PHASE: f32 = 2.4;
    /// The shoulder through the run, and the elbow that goes with it.
    ///
    /// A sprinter drives his arms from a bent elbow held at roughly a right
    /// angle THROUGHOUT — the swing is at the shoulder and the forearm goes
    /// along with it. 0.75 of shoulder against 1.05 of elbow threw the arm
    /// out until the forearm was horizontal at the front of the stride,
    /// which is a man reaching for something rather than one running.
    /// Less shoulder and more elbow is the same energy in the right joint.
    const ARM_SWING: (f32, f32) = (0.10, 0.52);
    /// …and how much more of it a man who is genuinely driving adds. See
    /// [`Joint::arming`].
    const ARM_DRIVE: f32 = 0.22;
    /// **How far apart two men's elbows and two men's leans are**, as a
    /// share either side of the squad mean.
    ///
    /// Both were 0.24 and 0.16 of [`Gait::signature`], which is also how
    /// wide he holds his arms and where in the cycle he starts. Widened as
    /// well as separated: at ±24% every runner in the squad had visibly the
    /// same arm, and the elbow is the thing a touchline eye tells them apart
    /// by. See [`Gait::elbows`].
    const ELBOW_SPREAD: f32 = 0.40;
    const LEAN_SPREAD: f32 = 0.34;
    /// **How bent he carries his elbows**, in radians: standing, walking,
    /// and running — see [`Joint::elbow_flex`].
    const ELBOW_FLEX: (f32, f32, f32) = (0.25, 0.50, 1.45);
    /// **How far the elbow opens behind him and closes in front**, in
    /// radians at a flat sprint.
    ///
    /// The shoulder says how far the arm swings; this is most of how far the
    /// HAND goes, because a folded arm is a short one and the fold is what
    /// changes through the cycle. A sprinter's hand comes past his hip on a
    /// nearly straight arm and arrives at his chin on a tight one — the arm
    /// lengthens into the drive and shortens on the recovery, which is the
    /// same trick a leg plays and for the same reason.
    const ELBOW_DRIVE: f32 = 0.34;
    const LEAN: (f32, f32) = (0.045, 0.20);
    /// How far a WALKING player's whole body dips through double support,
    /// in metres — the vault over a straight leg, read from the trough. See
    /// [`Posture::ride`], and [`Joint::loading`] for where it hands over.
    const BOB: f32 = 0.075;
    /// **How far a RUNNING player rises above his standing height at the
    /// top of the flight**, in metres at a flat sprint.
    ///
    /// The other end of the same axis as [`Joint::sink`]: a run is lowest
    /// at mid-stance over a loaded knee and highest with both feet off the
    /// ground, and the two together are the six or seven centimetres a
    /// runner's centre of mass actually travels every stride. The sink is
    /// worked off the geometry because the foot has to be on the grass; this
    /// is a number because in flight there is nothing for it to be on.
    const FLIGHT_LIFT: f32 = 0.022;
    /// And how far a standing one rises and falls just breathing. Small on
    /// purpose — this is the difference between a statue and a man waiting,
    /// not a visible bounce.
    const BREATHE: f32 = 0.013;
    /// How far a standing player rolls as his weight goes from one foot to
    /// the other, in radians.
    const WEIGHT_SHIFT: f32 = 0.038;
    /// Roll of the torso through the stride — a runner rocks, he does not
    /// stay square.
    const ROCK: f32 = 0.055;
    /// How far the hips counter-rotate against the shoulders.
    ///
    /// Raised with `CHEST_TWIST` below: 0.065 against 0.14 was about a
    /// third of the separation a running body actually shows, and a trunk
    /// that barely turns is most of what "very stiff" is. The pair is what
    /// carries the arm swing — the arms counter the legs THROUGH the
    /// shoulders, so under-rotating here makes the arms read as swinging
    /// off a fixed post.
    const HIP_TWIST: f32 = 0.105;
    /// …and the chest against them, the other half of the same separation.
    const CHEST_TWIST: f32 = 0.22;
    /// How much of the opening the CHEST takes, the rest being left to the
    /// hips. See [`Gait::open`].
    ///
    /// Small on purpose. The hips lead a turn and the shoulders follow, and
    /// the separation between them is most of what makes a crossover read as
    /// one — but the chest is also where this rig hangs the head, and a
    /// player's eyes stay on the ball. A fifth of it is the difference
    /// between a plausible trunk and a man twisted square off his own legs;
    /// it costs about fifteen degrees of gaze at the very hardest turn,
    /// which is fifteen degrees a real player loses too.
    const OPEN_CHEST: f32 = 0.22;
    /// How far a player leans into a turn at full tilt.
    const BANK: f32 = 0.30;
    /// The hold, as rotations about X in the shoulder's and the elbow's own
    /// frames. The upper arm eases forward off the ribs and the forearm comes
    /// most of the way up, so the two make a shelf in front of the chest —
    /// which is how a goalkeeper carries a ball he has just claimed, elbows in
    /// and gloves under it, not out in front of him at arm's length.
    ///
    /// [`Physique::CRADLE`] is where these two angles land the wrists. Keep
    /// them together.
    const CRADLE_SHOULDER: f32 = -0.12;
    const CRADLE_ELBOW: f32 = -1.55;
    /// A little outward roll at the shoulder, so the gloves close on the sides
    /// of the ball rather than inside it.
    const CRADLE_SPREAD: f32 = 0.03;
    /// And the wrists under it: the gloves come up around the ball rather
    /// than hanging off the ends of the forearms.
    const CRADLE_WRIST: f32 = -1.15;
    /// Where the arms are on the way up, before the extension opens them
    /// out. A keeper leaves the ground with his elbows still bent and his
    /// hands in front of his chest — the reach happens in the air, which is
    /// the whole reason [`Gait::stretch`] exists.
    const LAUNCH_SHOULDER: f32 = -0.55;
    const LAUNCH_ELBOW: f32 = -1.45;
    /// The reach, as rotations in the shoulder's and elbow's own frames. The
    /// leading arm goes past the head and its elbow comes nearly straight — a
    /// keeper at full stretch is measured from his fingertips, and every
    /// degree left in the elbow is a centimetre he does not cover.
    ///
    /// Read together with the topple on [`Carriage`]: rolled onto his side,
    /// arms along his own up-axis point ACROSS the goal, which is what makes
    /// the same two angles serve both the dive and the standing leap.
    const REACH_SHOULDER: f32 = -2.48;
    const REACH_ELBOW: f32 = -0.07;
    /// Hands apart rather than together — he is covering an area, not
    /// catching a pass.
    ///
    /// Applied with the side NEGATED, unlike every other spread in this rig,
    /// and it has to be: a roll about +Z carries a hanging arm outward and a
    /// RAISED one inward, because the arm has swung through the vertical and
    /// taken its sense of "out" with it. Signed like the others, this pulled
    /// the two gloves in to 11 cm apart — inside the shoulders, which is the
    /// one thing a keeper covering his goal is not doing.
    const REACH_SPREAD: f32 = 0.30;
    /// What the TRAILING arm does instead, as offsets on the three above.
    ///
    /// Both arms at full stretch is the pose from the front of a cereal box.
    /// The real one is asymmetric: the top arm is thrown through the ball,
    /// and the bottom one stays out at shoulder height with the elbow soft —
    /// partly for balance, mostly because it is the one that hits the ground
    /// first and he knows it.
    const TRAIL_SHOULDER: f32 = 0.80;
    const TRAIL_ELBOW: f32 = -0.55;
    const TRAIL_SPREAD: f32 = 0.24;
    /// And what the same two arms do once they have the ball: brought in off
    /// the spread until the gloves are a ball's width apart, and both of
    /// them, because the trailing arm comes onto it too.
    const CLAIM_SPREAD: f32 = -0.22;
    /// Gloves at full stretch: broken back off the forearm and turned out, so
    /// the palms face what is coming rather than each other.
    const REACH_WRIST: f32 = -0.55;
    const REACH_WRIST_SPREAD: f32 = 0.40;
    /// The legs in a dive: trailing behind the hips and all but straight. A
    /// footballer in the air has nothing to push against, so the run cycle
    /// has to stop dead rather than fade out over a stride.
    const DIVE_HIP: f32 = 0.22;
    const DIVE_KNEE: f32 = 0.12;
    /// And how the two of them differ, scaled by how square the dive is. The
    /// leg on the side he is going to is the one he pushed off: it finishes
    /// straight and trailing. The far one folds up over it.
    const DIVE_SCISSOR_HIP: f32 = 0.34;
    const DIVE_SCISSOR_KNEE: f32 = 1.35;
    /// The chest in flight: arched away from the ball and turned onto it.
    ///
    /// The torso used to be cancelled outright by a dive — mathematically
    /// upright, which reads as a shop dummy laid on its side. A keeper in the
    /// air is the most extended a footballer ever gets: the spine is in
    /// extension and the leading shoulder is rotated hard through the line of
    /// the ball.
    const DIVE_ARCH: f32 = -0.30;
    const DIVE_TWIST: f32 = 0.38;
    /// And on the grass: the curl over the impact, the legs coming up, the
    /// arms pulling in. Landing is not a freeze-frame of the flight.
    const DOWN_CURL: f32 = 0.34;
    const DOWN_HIP: f32 = -0.58;
    const DOWN_KNEE: f32 = 1.10;
    const DOWN_SHOULDER: f32 = -0.85;
    const DOWN_SPREAD: f32 = 0.04;
    const DOWN_ELBOW: f32 = -1.35;
    /// …and what the arm he came down ON does instead, which is not that.
    ///
    /// The underneath shoulder is at the height of the grass once the body is
    /// genuinely flat — that is what lying on your side means — so the pose
    /// above, which folds an arm across the chest, put that glove seven
    /// centimetres into the turf. It cannot hang either: a standing man
    /// carries his arms eight degrees out from his sides, and on the floor
    /// "out" is straight down. The ground holds it, so it goes out along the
    /// ground: swung up past his head, near enough straight, and lifted clear
    /// of the turf by the spread. Which is also where the dive left it.
    const GRASS_SHOULDER: f32 = -2.45;
    const GRASS_SPREAD: f32 = 0.28;
    const GRASS_ELBOW: f32 = -0.42;
    /// **Getting up**, which nothing in this rig used to draw at all.
    ///
    /// The recovery was the topple angle decaying to nothing with every limb
    /// frozen in the pose it landed in — a plank on a hinge at the hips, and
    /// reported as exactly that. A man comes off the floor in a shape: he
    /// rolls onto his front ([`Actors::ROLLS_OVER`]), draws his knees under
    /// himself, plants his hands on the turf and pushes.
    ///
    /// **These are worked against the carriage he is under in the middle of
    /// the movement**, which is where [`Gait::rising`] against
    /// [`Gait::grounded`] peaks: about 60° off upright, with his hips 0.29 m
    /// off the grass. That is not a man on one knee with his chest up — from
    /// that height the thigh cannot reach the ground without going through
    /// it — it is a man on both knees with his hands down, and the numbers
    /// are the angles that put a knee and a palm on the turf from there.
    /// **The leg that finds the ground is measured against the GROUND**, not
    /// against the trunk — see [`Gait::over`]. The thigh holds 20° forward
    /// of vertical however far over the body is, so the knee is always the
    /// same 0.43 m below the hips instead of swinging from under him to out
    /// behind him as the carriage comes up; the shin then folds back from
    /// there until it lies flat, which is a constant, because a knee is
    /// hinged to its own thigh and does not care which way the world is.
    ///
    /// Both were fixed angles at first. What that draws is a keeper whose
    /// knees are tucked to his chest while his body is nearly upright and
    /// his boots are 16 cm under the pitch — which is what the measurement
    /// said, and which no amount of adjusting the height could have fixed,
    /// because the fault was the leg pointing the wrong way rather than the
    /// hips being at the wrong height.
    const RISE_THIGH: f32 = 0.35;
    const RISE_KNEE: f32 = 1.92;
    /// **The arms are on a different clock from the legs** — see
    /// [`Gait::propping`]. Their moment is a THIRD of the way up, where the
    /// shoulder is still low enough for a hand to reach the turf; the
    /// shoulder cancels the carriage exactly, so the arm hangs straight
    /// DOWN whatever the trunk is doing, and the elbow keeps the last of it
    /// off the grass.
    const RISE_SPREAD: f32 = 0.20;
    /// …and the elbow FOLDS and then straightens across the push, because a
    /// fixed one cannot do it: at a quarter of the way up his shoulder is
    /// 0.44 m off the grass and the arm is 0.59 m long, so a straight one
    /// reaches through the pitch; by half way the shoulder is 0.85 m up and
    /// a folded one leaves his hands in mid-air. Interpolated on the rise
    /// itself, which is the only thing that knows.
    const RISE_ELBOW: (f32, f32) = (-1.55, 0.65);
    /// The palm flat on the turf, which is what he is pushing against.
    const RISE_WRIST: f32 = 0.75;
    /// …and the head, which comes up FIRST. A man looks where he is going
    /// before he goes there, and the neck is the cheapest thing in the rig
    /// that says the movement is his idea rather than something happening
    /// to him.
    const RISE_HEAD: f32 = -0.65;
    const RISE_CURL: f32 = 0.10;
    /// **And the man who has just been beaten**, still on the grass.
    ///
    /// [`Gait::despair`] is switched off by the dive, so the four seconds
    /// after a goal that the camera actually holds on had no reaction in
    /// them: he lay in the neutral landing curl and then stood up. Face into
    /// the turf, the trunk folded further round, and the free arm over the
    /// top of his head rather than tucked across his chest — which is the
    /// picture, and is also where it can go, since the top shoulder is the
    /// one that is clear of the ground.
    const BEATEN_CURL: f32 = 0.12;
    const BEATEN_HEAD: f32 = 0.42;
    const BEATEN_SHOULDER: f32 = -2.30;
    const BEATEN_SPREAD: f32 = -0.12;
    const BEATEN_ELBOW: f32 = -2.20;
    /// The set: knees bent, chest over the toes, gloves up and out in front.
    const SET_HIP: f32 = -0.30;
    const SET_KNEE: f32 = 0.55;
    const SET_LEAN: f32 = 0.26;
    /// How far the whole figure settles as those knees bend, in metres.
    ///
    /// Not a style choice — it is what the leg angles above cost in height,
    /// and without it a crouching keeper's boots hang three and a half
    /// centimetres over the grass.
    const SET_DROP: f32 = 0.035;
    /// **The arms of the set, and the elbow is the whole of it.**
    ///
    /// These used to be −0.62 at the shoulder and −1.10 at the elbow, which
    /// leaves 135° between the two bones: an arm that is very nearly
    /// STRAIGHT, held out in front with a flat hand on the end of it. That
    /// is the picture the user reported — *"he does nothing but stick them
    /// out"* — and it was literally what the numbers said. A keeper's ready
    /// position is the opposite shape: the upper arm hangs, barely forward
    /// of his ribs, and the elbow is bent to a right angle so the forearms
    /// come UP. The hands end up in front of his waist rather than at the
    /// end of his reach, which is where they can go anywhere from.
    ///
    /// Worked as positions, since angles are unarguable and 93° at the
    /// elbow is not: they put the gloves at (±0.26, 1.25, 0.36) — just above
    /// the waist, a third of a metre in front of him, outside his own hips.
    /// Pinned by `the_set_bends_his_arms`.
    const SET_SHOULDER: f32 = -0.30;
    const SET_SPREAD: f32 = 0.46;
    const SET_ELBOW: f32 = -1.62;
    /// …and the wrists cocked back, so the fingers point UP and the palms
    /// face the shot rather than the grass.
    ///
    /// The forearm is only 20° above horizontal, so a hand carried in line
    /// with it is a plank held out at the ball. This is what turns the pair
    /// of them into the two flat surfaces the whole posture exists to
    /// present.
    const SET_WRIST: f32 = -0.85;
    /// **How far a keeper's raised gloves answer the step he is taking**, in
    /// radians: the alternating pump of a walk, and the sway of a side-step
    /// that carries the pair across him together.
    ///
    /// Small on purpose. The point is not a swing — a man holding his hands
    /// ready is deliberately keeping them where they are useful — it is that
    /// they are ATTACHED to a body that is working. Rendered, a keeper whose
    /// gloves hold one pixel through eight frames of a shuffle is the whole
    /// of *"he moves like a disabled person"*, and the fix is a couple of
    /// centimetres rather than an animation.
    const READY_PUMP: f32 = 0.26;
    const READY_SWAY: f32 = 0.20;
    /// **The side-shuffle.** How wide he sets his feet to move across, and
    /// how far each one then travels.
    ///
    /// A goalkeeper covers his goal sideways, and he does it square to the
    /// play with his feet never crossing — which is a different gait from a
    /// run, not a run drawn at an angle. Measured over a recorded match,
    /// 19% of the frames in which a keeper is moving with the ball inside
    /// forty metres are travelling across his own body.
    ///
    /// The STEP is not a constant at all: it is the same hip amplitude the
    /// stride uses, so the foot's excursion runs along the course he is
    /// travelling on and carries exactly the ground he covers, whichever way
    /// he is going. This is how much wider than that he plants his feet.
    ///
    /// ⚠ **A RATIO of the step, and it has to exceed 1, or his feet cross.**
    /// The two legs are half a cycle apart, so their lateral offsets are
    /// equal and opposite and the base between them is the only thing
    /// keeping the swinging foot from passing through the planted one. A
    /// fixed angle will not do it — the step grows with his pace and the
    /// base has to grow with the step.
    const SHUFFLE_STANCE: f32 = 1.08;
    /// **How much of the cycle a side-stepping foot spends ON THE GROUND.**
    ///
    /// The number that decides whether he reads as a man or as a pair of
    /// dividers. Rendered, the sinusoid this replaces was unmistakable: the
    /// two legs splayed together and closed together, every frame a mirror
    /// of itself, and — because a sinusoid is stationary at exactly one
    /// INSTANT of its stance and moving everywhere else — **both feet skated
    /// for the whole cycle**. Seen from the front, where a lateral gait is
    /// nothing but the feet, that is the entire picture.
    ///
    /// Past a half there is double support: for `2·DUTY − 1` of the cycle
    /// both feet are down, which is what makes a shuffle a shuffle rather
    /// than a run.
    pub(crate) const SHUFFLE_DUTY: f32 = 0.62;
    /// …and what that costs in amplitude. A sinusoid matches the turf at
    /// mid-stance when its excursion is `stride / PI`; a tread that is
    /// LINEAR across the stance has to cover the same ground at a constant
    /// rate over `DUTY` of the cycle, which takes `DUTY × stride`. The two
    /// differ by exactly `DUTY × PI`, and `Gait::carry_ground` is quoted in
    /// the first, so the lateral step is scaled into the second.
    const TREAD_GAIN: f32 = Self::SHUFFLE_DUTY * PI;
    /// How high the swinging foot picks up, in radians of knee and hip.
    ///
    /// It has to leave the grass. A foot that slides out and slides back is
    /// the whole of what "not a human" looks like from the front, and it is
    /// the one thing a stance/swing split makes drawable at all: with both
    /// legs mirrored there was no swing to lift.
    const SHUFFLE_PICKUP: f32 = 0.16;
    const SHUFFLE_HIP_PICKUP: f32 = -0.13;
    /// **How far a side-stepping player carries his knees bent**, in
    /// radians — the carriage the push works either side of.
    ///
    /// The one thing a lateral gait genuinely does ask the knees for.
    /// Everything else in this rig bends a knee through `tuck`, which is
    /// keyed to where the leg is in a STRIDE — right for a run, where the
    /// knee folds through the swing and straightens onto the plant, and
    /// wrong for a side-step, where there is no swing through the sagittal
    /// plane to fold into. Driven off `tuck` at the share of a run cycle a
    /// side-step used to be given, the stance knee swung between 4° and 53°
    /// on every step, which is a man's legs buckling under him.
    ///
    /// ⚠ It was a flat CONSTANT for a while after that, and a constant is a
    /// strut: rendered, the legs were two straight poles swinging from the
    /// hips, which is the other way to have no athleticism in a gait made
    /// almost entirely of legs. [`Joint::SHUFFLE_PUSH`] is how far either
    /// side of it the working leg goes.
    ///
    /// Paid for in height by [`Joint::rise`], like every other bend
    /// in this rig that is a real loss rather than a pose.
    const SHUFFLE_KNEE: f32 = 0.30;
    /// …and how much of that the push takes off it and the landing puts
    /// back, as a share. See [`Joint::driving`]: 0.55 runs the working knee
    /// between 8° and 27°.
    const SHUFFLE_PUSH: f32 = 0.55;
    /// The feet turn out toward the way he is going, and roll through the
    /// push. Neither axis existed: the ankle only pitches, and its pitch is
    /// signed by `course.y`, so travelling sideways every boot in the squad
    /// held one angle for the whole cycle.
    const TOE_OUT: f32 = 0.20;
    const FOOT_ROLL: f32 = 0.13;
    /// The pelvis lists over the foot that is carrying him and the chest
    /// rides with it. A trunk that holds still while the legs work is a
    /// mechanism with a body bolted on top.
    const SHUFFLE_LIST: f32 = 0.085;
    const SHUFFLE_TWIST: f32 = 0.16;
    /// …and the arms come across with the step rather than being held out
    /// at a constant width.
    const SHUFFLE_ARM: f32 = 0.18;
    /// **How much shorter a step is going sideways, and going backwards.**
    ///
    /// Nobody takes running strides across himself: a side-step is short and
    /// quick, a backpedal somewhere between the two, so the same ground has
    /// to be spent on more steps. Lives here rather than with the stride
    /// model because both ends need it — the model, to advance the phase
    /// faster, and the amplitude floor above, which is a claim about a
    /// FORWARD run and has no business setting the size of a side-step.
    const SIDE_STEP: f32 = 0.30;
    const BACK_STEP: f32 = 0.78;
    /// **A set goalkeeper is never still.** He dances: small alternating
    /// steps on the spot, so that whichever way the ball goes he is already
    /// moving. Every other standing pose in this rig is a statue plus a
    /// breath, which is defensible for a centre-half waiting for a throw-in
    /// and is exactly wrong for the one man on the pitch whose whole job is
    /// to be about to move.
    ///
    /// Alternating, so one boot is always on the grass and the body does not
    /// have to pay for it in height. Off the idle clock rather than the
    /// stride, because he is covering no ground — the same reason the breath
    /// and the weight shift are. `TOES_RATE` against `Actors::IDLE_RATE`
    /// puts it at about 1.3 steps a second.
    const TOES_RATE: f32 = 4.5;
    const TOES_KNEE: f32 = 0.30;
    const TOES_HIP: f32 = -0.16;
    /// **The split-step**, in the air and on the way down. See [`Gait::hop`]
    /// and [`Gait::land`].
    ///
    /// Up there both legs do the same thing — it is a two-footed hop, the
    /// one jump in football taken square — and what they do is fold a
    /// little under him, about a third of what an outfielder tucks going up
    /// for a header, with the toes dropping because there is nothing under
    /// them. Written as an ADDITION to the set angles rather than as an
    /// absolute pose, because he hops out of the set and lands back in it:
    /// the knee goes 0.55 → 0.90 and the thigh comes forward another five
    /// degrees, which is a man gathered rather than a man tucked.
    const HOP_HIP: f32 = -0.08;
    const HOP_KNEE: f32 = 0.35;
    /// …and the toes point, as a share of [`Self::ANKLE_PLANTAR`].
    const HOP_TOES: f32 = 0.55;
    /// **The landing crouch**, as a multiple of the set's own hip and knee
    /// angles — 40% deeper than the stance he left, for a fifth of a
    /// second. A keeper does not land on straight legs; the knees take the
    /// drop and hold it while his weight settles, which is the loaded
    /// posture every dive comes out of.
    ///
    /// Sits on the same pair of angles the set uses so the two poses are
    /// one shape at two depths, and the hand-over between them is a
    /// deepening rather than a change.
    const LAND_CROUCH: f32 = 1.40;
    /// …and the height that costs, in metres, paid for at the hips exactly
    /// as [`Self::SET_DROP`] is. Worked from the same two-link leg: at
    /// `SET_HIP · 1.4` and `SET_KNEE · 1.4` the thigh and the shin each sit
    /// a few degrees further off vertical than in the set, and between them
    /// they hand back about three centimetres on top of the set's three
    /// and a half. Pinned by `the_landing_keeps_his_boots_on_the_grass`.
    const LAND_DROP: f32 = 0.032;
    /// And he leans the way he is going, which is the whole reason a
    /// side-step reads as urgent rather than as a man sliding.
    const SHUFFLE_LEAN: f32 = 0.12;
    /// **The backpedal.** Nearly half of a keeper's travel near his own
    /// goal is AWAY from the ball — he is dropping onto his line while
    /// watching the play, and no footballer does that by running backwards
    /// with a forward run cycle.
    ///
    /// The stride reverses on its own (the hip swing is signed by
    /// [`Gait::course`]); these are what a body does differently going the
    /// other way — knees higher in front, weight back over the heels, and
    /// up on the balls of the feet, because a man moving backwards never
    /// puts a heel down.
    const BACKPEDAL_KNEE: f32 = 0.42;
    const BACKPEDAL_LEAN: f32 = -0.16;
    const BACKPEDAL_ANKLE: f32 = 0.30;
    /// **The save he makes on his feet**, which is most of them: measured,
    /// 84% of the balls that arrive at a keeper at pace arrive at one who
    /// never leaves the ground.
    ///
    /// The two ends of the arm's travel, from a ball at his boots to one
    /// over his head, interpolated on [`Gait::save_aim`]`.y`. Both arms go,
    /// because a keeper takes everything he can two-handed — the one-handed
    /// save is what a dive is for.
    const SAVE_LOW: f32 = -0.42;
    const SAVE_HIGH: f32 = -2.52;
    /// …and how far across his body they travel, as a YAW at the shoulder.
    ///
    /// ⚠ Not the Z-roll every other reach in this rig uses. A roll about the
    /// body's forward axis only moves a hand that is UP: an arm held
    /// straight out in front lies along the roll axis, so rolling it does
    /// nothing at all — and chest height is exactly where a keeper's hands
    /// are for most of the saves he makes. A yaw swings the arm sideways
    /// from any elevation, which is what the pose needs.
    const SAVE_ACROSS: f32 = 0.85;
    /// The elbow through the save: soft at the chest, straight at full
    /// stretch, and folded in as he takes the pace off it.
    const SAVE_ELBOW: f32 = -0.30;
    const SAVE_WRIST: f32 = -0.62;
    /// Going down to one at his feet: he folds at the waist, drops his
    /// knees under him and steps across. All three off the same aim, so a
    /// ball at head height gets none of them.
    const SAVE_STOOP: f32 = 0.72;
    const SAVE_KNEE: f32 = 0.62;
    /// …and the thigh comes forward under him with it.
    const SAVE_HIP: f32 = -0.45;
    const SAVE_DROP: f32 = 0.085;
    const SAVE_STEP: f32 = 0.22;
    const SAVE_LEAN: f32 = 0.34;
    /// **Going UP to one, which is the half of a save this rig did not
    /// have.** He comes off his heels, drives the knees straight and takes
    /// the hips through — the same movement as a jump, made without leaving
    /// the ground.
    ///
    /// The legs used to take the save at [`Joint::SET_HIP`] and
    /// [`Joint::SET_KNEE`] whatever it was aimed at, because the only term
    /// on them was [`Joint::stooping`] and that is zero for a ball above his
    /// chest. So a keeper reaching over his own head was drawn standing in
    /// the set crouch with his knees bent — the one thing a man extending
    /// upward is certainly not doing, and most of what *"he has none of the
    /// spring of a real goalkeeper"* is. It matters more than a dive does:
    /// **84% of the balls that arrive at a keeper at pace arrive at one who
    /// never leaves the ground**, and a recorded match takes him off it
    /// twice in five minutes.
    ///
    /// `SAVE_RISE` is the height it actually buys him, paid at the hips —
    /// the knees straightening gives back [`Joint::SET_DROP`] and the toes
    /// find the rest.
    const SAVE_RISE_HIP: f32 = 0.34;
    const SAVE_RISE_KNEE: f32 = -0.62;
    const SAVE_RISE_TOE: f32 = 0.62;
    const SAVE_RISE: f32 = 0.085;
    /// Reaching over his own head he arches BACK, and comes out of the set's
    /// forward lean to do it — the two together are what puts his gloves above
    /// the crossbar instead of in front of his face.
    const SAVE_ARCH: f32 = -0.22;
    /// A parry is not a catch. The gloves turn out into a flat surface, the
    /// arms stay long, and the hands never come together — everything the
    /// catch does is the other way round.
    const PARRY_SPREAD: f32 = 0.30;
    const PARRY_WRIST: f32 = 0.55;
    /// An outfielder in the air: knees folded under him, arms out from his
    /// sides for balance. A header, and nothing like a save.
    const JUMP_HIP: f32 = -0.22;
    const JUMP_KNEE: f32 = 1.15;
    const JUMP_SHOULDER: f32 = -0.62;
    const JUMP_SPREAD: f32 = 0.52;
    const JUMP_ELBOW: f32 = -0.50;
    /// **The slump.** A man who has just conceded, in FOUR variants.
    ///
    /// All of them fold the trunk forward and drop the chin; what differs is
    /// what the arms do, which is the whole read at broadcast distance.
    ///
    /// **Hands to the head** is the one everybody pictures: upper arms up
    /// past the ears, forearms folded back so the gloves come onto the
    /// crown. **Limp** is arms simply hanging, shoulders rolled in, head
    /// down, walking. **Hands on the hips** is the commonest of the four in
    /// life and was missing from this rig entirely — see [`Self::HIPS_TURN`]
    /// for what changed. **Doubled over**, hands on the knees, is the one
    /// that reads from furthest away, because it is a different silhouette
    /// rather than a different pair of arms.
    ///
    /// One reaction per player, picked off his own hash and held for the
    /// match. They are NOT blended: the interpolation between a man with his
    /// hands on his head and a man bent double is a man doing neither, and
    /// eleven players caught halfway between two reactions is exactly the
    /// crowd-waiting-for-a-bus this whole layer exists to stop being.
    ///
    /// Sign convention as everywhere else here: negative X at the shoulder
    /// carries the hand forward and up; negative X at the elbow folds the
    /// forearm toward the front of the upper arm.
    const SLUMP_STOOP: f32 = 0.36;
    const SLUMP_HEAD_DOWN: f32 = 0.40;
    const SLUMP_KNEE: f32 = 0.22;
    /// …and the height that knee costs, in metres. Same bookkeeping as
    /// [`Self::SET_DROP`], scaled off it by how much less the knee bends:
    /// anything in this rig that folds a leg has to pay for it, or the
    /// boots hang above the grass.
    const SLUMP_DROP: f32 = 0.006;
    const SLUMP_LIMP_SHOULDER: f32 = 0.12;
    const SLUMP_LIMP_SPREAD: f32 = 0.04;
    const SLUMP_LIMP_ELBOW: f32 = -0.28;
    const SLUMP_HEAD_SHOULDER: f32 = -2.15;
    const SLUMP_HEAD_SPREAD: f32 = -0.06;
    const SLUMP_HEAD_ELBOW: f32 = -2.70;
    /// Gloves folded over the crown rather than pointing off the end of the
    /// forearm — the wrist is what makes it read as hands on the head
    /// instead of two arms waving.
    const SLUMP_WRIST: f32 = -0.75;
    /// **Hands on the hips, and `HIPS_TURN` is the whole reason it exists.**
    ///
    /// The arm hangs — it is barely moved from where it hangs anyway — and
    /// the elbow bends to seventy degrees. On its own that points the
    /// forearm forward and out, which is the tray this pose was abandoned
    /// over in August 2026. `HIPS_TURN` is a yaw at the shoulder composed
    /// INNERMOST, before the pitch and the spread: applied to an arm that is
    /// still hanging along the Y axis it moves the upper arm not at all, and
    /// turns the plane the elbow bends in through 66°. The forearm then goes
    /// down and IN, and the wrist arrives on the crest of the hip.
    ///
    /// ⚠ Innermost is not a detail. The save's yaw ([`Self::SAVE_ACROSS`])
    /// is the outermost rotation of its shoulder because it means "swing the
    /// whole arm across him"; this one means "roll the arm in its socket",
    /// and the two are the same quaternion in a different order.
    ///
    /// Worked as positions: they put the wrists at (±0.18, 0.94, 0.06) —
    /// which is the top of the hip bone, an inch outside the shorts.
    const HIPS_SHOULDER: f32 = 0.12;
    const HIPS_SPREAD: f32 = 0.55;
    const HIPS_TURN: f32 = -1.15;
    const HIPS_ELBOW: f32 = -1.20;
    const HIPS_WRIST: f32 = -0.30;
    const HIPS_WRIST_TURN: f32 = 0.25;
    /// **Bent double with his hands on his knees**, worked as positions
    /// because none of the five angles means anything on its own.
    ///
    /// The trunk folds a full radian, which carries the shoulders 0.40 m
    /// forward of the hips and drops them to 1.06 m. The arm then hangs
    /// VERTICALLY out of that — which relative to a chest lying at 57° is a
    /// shoulder of −1.00, cancelling the fold exactly, and not the +0.72
    /// this had first, which pointed both arms out behind him like a diver
    /// on a board. The elbow takes the last 10 cm back toward his own legs.
    ///
    /// The knee is the half that is easy to get wrong twice over. Bending it
    /// alone swings the shin BACKWARD and lifts the boot off the grass — the
    /// legs hang from the hips and there is nothing under them — so the hip
    /// has to flex with it, and then the pair of them shorten the leg by
    /// 0.147 m and the body has to come down by exactly that. Together they
    /// put the knee at (±0.088, 0.455, 0.293) and the wrist at (±0.14,
    /// 0.485, 0.297), which is a hand on a knee.
    const DOUBLED_STOOP: f32 = 1.00;
    const DOUBLED_SHOULDER: f32 = -1.00;
    const DOUBLED_SPREAD: f32 = -0.06;
    const DOUBLED_ELBOW: f32 = 0.35;
    const DOUBLED_WRIST: f32 = -0.30;
    const DOUBLED_HIP: f32 = -0.70;
    const DOUBLED_KNEE: f32 = 1.15;
    const DOUBLED_DROP: f32 = 0.147;
    /// …and the neck, which comes UP out of the fold: a man blowing with his
    /// hands on his knees is looking at the grass a yard in front of him,
    /// not at his own boots.
    const DOUBLED_HEAD: f32 = -0.55;
    /// **A goalkeeper organising his defence.** Gloves up in front of his
    /// CHEST, elbows in and down, clapping — see [`Gait::urging`].
    ///
    /// The upper arm barely leaves his side and the elbow does the work,
    /// which puts the gloves at (±0.09, 1.30, 0.35). A shoulder of −1.05 was
    /// the first try and it lifted the whole arm to bring the gloves up in
    /// front of his FACE, which is a man surrendering. The spread is
    /// negative because they have to come TOGETHER to meet.
    const URGE_SHOULDER: f32 = -0.35;
    const URGE_ELBOW: f32 = -1.80;
    const URGE_WRIST: f32 = -0.30;
    /// **The clap is a YAW at the shoulder, not a roll**, and it is the same
    /// trap [`Self::SAVE_ACROSS`] documents: a roll about the body's forward
    /// axis moves a hand that is UP and does nothing at all to one held out
    /// in FRONT, which is exactly where these are. Written as a roll the two
    /// gloves travelled seven centimetres and never got closer than a
    /// shoulder's width — a man conducting.
    ///
    /// `URGE_YAW` is where they meet and `CLAP_OPEN` is how far back out
    /// they go; between them the gloves run 0.03 m to 0.24 m apart.
    const URGE_YAW: f32 = 0.40;
    const CLAP_OPEN: f32 = 0.30;
    /// …and how many times a second. Two beats and a pause is what a real
    /// one is, so the wave is rectified rather than a plain sinusoid — a
    /// pair of hands that spends half the cycle travelling evenly back out
    /// is not clapping.
    const CLAP_RATE: f32 = 7.0;
    /// …and pointing somebody into position: one arm out at shoulder
    /// height, near enough straight, index finger extended. Forward as much
    /// as sideways, because the men he is shouting at are in front of him.
    const POINT_SHOULDER: f32 = -1.52;
    const POINT_YAW: f32 = 0.45;
    const POINT_ELBOW: f32 = -0.22;
    const POINT_WRIST: f32 = -0.28;
    /// How closed the other four fingers are behind a pointed one.
    const HAND_POINTING: f32 = 0.88;
    /// **And the other eleven.** Arms up and open, chest out, head up.
    ///
    /// Deliberately smaller than the dive's [`Self::REACH_SHOULDER`]: a man
    /// celebrating runs with his arms up, he does not hold them rigidly
    /// overhead, and the run cycle underneath still shows through because
    /// the layer is blended rather than substituted.
    const CHEER_SHOULDER: f32 = -2.05;
    const CHEER_SPREAD: f32 = 0.34;
    const CHEER_ELBOW: f32 = -0.42;
    const CHEER_ARCH: f32 = -0.16;
    const CHEER_HEAD_UP: f32 = -0.22;
    /// **The foot through the stride**, as the two ends of its travel.
    ///
    /// Sign, worked from the rig's own convention: the toe sits FORWARD of
    /// the ankle, and a rotation about +X carries a part's far end back and
    /// down — so positive is plantarflexion, the toe pointing down and back
    /// at the end of the drive, and negative is dorsiflexion, the toe
    /// pulled up as the leg reaches out to land.
    ///
    /// They are deliberately asymmetric. A runner's ankle goes a long way
    /// into the push and only a little the other way; equal ends read as a
    /// flipper.
    const ANKLE_PLANTAR: f32 = 0.55;
    const ANKLE_DORSI: f32 = 0.22;
    /// A body in the air has nothing to push against, so the feet fall into
    /// a soft point rather than staying flexed — the same reason
    /// `DIVE_KNEE` exists.
    const DIVE_ANKLE: f32 = 0.34;
    /// How much of a hand's rest angle is this particular player's, so
    /// twenty-two pairs of hands are not all cocked identically.
    const WRIST_REST: f32 = 0.12;
    /// **How far a finger folds through a full fist**, at the knuckle and at
    /// the joint past it.
    ///
    /// Between them they come to 170°, which is a finger whose tip is back
    /// against the base it grew from. Split unevenly on purpose: the second
    /// joint goes further than the first, which is why a real fist is round
    /// at the knuckles rather than square.
    const GRIP_FINGER: f32 = 1.42;
    const GRIP_KNUCKLE: f32 = 1.54;
    /// …and how much of that each of the four takes, index outward.
    ///
    /// A relaxed hand is not four fingers at one angle. The little finger
    /// curls furthest and the index least, and the ramp between them is
    /// most of what makes a hand hanging by a man's side read as flesh
    /// rather than as a rake.
    const FINGER_CURL: [f32; 4] = [0.86, 1.0, 1.06, 1.14];
    /// How much wider than its rest splay a fanned finger goes.
    ///
    /// A keeper spreading his hands at a shot is trying to occupy area, and
    /// the whole hand opens to do it — which is a gesture nothing else in
    /// football makes, and the one that says *goalkeeper* at any distance
    /// the gloves are visible at all.
    const FAN_WIDE: f32 = 1.35;
    /// The thumb: how far it stands off the hand at rest, how much further
    /// it goes when the hand fans, and how far across the palm it comes as
    /// the hand closes.
    const THUMB_OUT: f32 = 0.95;
    const THUMB_FAN: f32 = 0.30;
    const THUMB_IN: f32 = 1.10;
    /// …and its own fold, which is shallower than a finger's — a thumb
    /// closes across a fist rather than into it.
    const THUMB_REST: f32 = 0.08;
    const THUMB_CURL: f32 = 0.72;
    /// **How closed a hand is with nothing else going on**, and how much
    /// more it closes at a run.
    ///
    /// Nobody's hand is flat. A footballer at rest holds his fingers half
    /// curled and a running one closes them further — the flat open palm
    /// this rig used to draw everywhere is a pose a person adopts to show
    /// you something.
    const HAND_REST: f32 = 0.30;
    const HAND_RUNNING: f32 = 0.46;
    /// The hand a keeper SETS with: open, and barely bent at all.
    const HAND_READY: f32 = 0.07;
    /// Behind a ball he is catching — nearly as open, because the point is
    /// still to be big — and closed round one he has.
    const HAND_SAVING: f32 = 0.12;
    const HAND_HOLDING: f32 = 0.44;
    /// Reserved for a recorded punch. Ordinary parries keep a broad palm.
    const HAND_FIST: f32 = 0.97;
    /// A hand taking a man's weight on the turf is not flat either — it is
    /// on the heel of the palm with the fingers loose.
    const HAND_GRASSED: f32 = 0.40;
    /// Curled over the crest of a hip, and laid flat on a knee.
    const HAND_ON_HIP: f32 = 0.48;
    const HAND_FLAT: f32 = 0.20;
    /// The kick, as the three angles the kicking leg passes through: the top
    /// of the backswing, the instant of contact, and the end of the follow
    /// through.
    ///
    /// Hip first — positive carries the thigh BACK, so the backswing is
    /// positive and everything after it is negative. The leg finishes higher
    /// than it was at contact because a struck ball is hit through, not at:
    /// the boot keeps going and takes the hip with it.
    const KICK_HIP: (f32, f32, f32) = (0.85, -0.72, -1.30);
    /// And the knee, which folds hard on the way back, snaps straight through
    /// the ball, and stays nearly straight into the follow through. The whip
    /// of that fold is most of where a kick's power reads from.
    const KICK_KNEE: (f32, f32, f32) = (1.70, 0.06, 0.34);
    /// What the standing leg does: bends to take the whole body's weight as
    /// the other one comes through, and pushes back up out of it.
    const PLANT_KNEE: f32 = 0.58;
    /// And how far the whole figure sinks over it, in metres — the same
    /// bookkeeping as [`Joint::SET_DROP`]. A bent standing leg is shorter than
    /// a straight one, and without paying for it he kicks the ball while
    /// hovering six centimetres above the pitch.
    const KICK_DROP: f32 = 0.058;
    /// How much of each end of the swing is given over to blending into and
    /// out of the run cycle, as a fraction of it.
    const KICK_BLEND: f32 = 0.20;
    /// How far the hips and then the chest rotate through the ball. The hips
    /// lead and the shoulders follow, which is the sequence that makes a kick
    /// look like it came from the ground up rather than from the knee.
    const KICK_TWIST: f32 = 0.44;
    /// How far ahead of the swing the hips run, and how much more of the same
    /// turn the shoulders take. Together they are the separation between the
    /// two: coiled the other way at the top of the backswing, hips through
    /// first at contact.
    const KICK_HIP_LEAD: f32 = 0.35;
    const KICK_CHEST: f32 = 0.90;
    /// And how far he leans away from the kicking side, which is what keeps a
    /// man upright while one leg is over his own head.
    const KICK_ROLL: f32 = 0.26;
    /// The counter-swing, as the same three keys again: the arm OPPOSITE the
    /// kicking leg comes forward and up through the ball, and the one on the
    /// kicking side goes back. Without it the whole action reads as a
    /// mechanism hinged at one joint.
    const KICK_COUNTER: (f32, f32, f32) = (-0.35, -1.25, -0.95);
    const KICK_TRAIL: (f32, f32, f32) = (0.20, 0.60, 0.40);
    /// And how far across his own chest the counter-arm comes.
    const KICK_ARM_SPREAD: f32 = 0.55;
    /// A header, as the three keys the spine passes through: arched away from
    /// the ball, square at the moment of contact, and driven through it.
    ///
    /// A header is generated in the trunk and finished with the neck — the
    /// chest opens, the head is snapped through, and the arms go out to hold
    /// the space rather than to counter-swing. Sequenced the same way a kick
    /// is, with the neck arriving after the chest: it is the same
    /// ground-upward chain, just one joint higher.
    const NOD_CHEST: (f32, f32, f32) = (-0.34, 0.14, 0.40);
    const NOD_NECK: (f32, f32, f32) = (-0.30, 0.18, 0.30);
    /// And what the arms do about it: out and slightly back, elbows soft. A
    /// player attacking a cross has both of them wide, which is half of what
    /// makes the action legible from a hundred metres away.
    const NOD_SHOULDER: f32 = -0.30;
    const NOD_SPREAD: f32 = 0.46;
    const NOD_ELBOW: f32 = -0.62;
    /// A throw-in: both arms through one sweep past a half turn, for the same
    /// reason the keeper's throw is written that way — these interpolate as
    /// scalars, and going the short way round between "behind the head" and
    /// "out in front" takes the arms down past the hips.
    const TOSS_SHOULDER: (f32, f32, f32) = (2.55, 4.05, 4.70);
    const TOSS_ELBOW: (f32, f32, f32) = (-1.85, -0.30, -0.12);
    /// Hands together over the head rather than out at the sides: a throw-in
    /// is taken with both of them on the ball.
    const TOSS_SPREAD: f32 = -0.10;
    /// The trunk arches back over the wind-up and whips forward through the
    /// release, and the knees give a little under it. The arch is one a
    /// thrower holds, standing with the ball behind his head for as long as
    /// the wind-up has him there, rather than the extreme of a swing he
    /// passes through — held at 23° it read as a man falling over backwards.
    const TOSS_CHEST: (f32, f32, f32) = (-0.24, 0.16, 0.44);
    const TOSS_KNEE: (f32, f32, f32) = (0.34, 0.20, 0.10);
    /// How much of the sweep the gentlest throw-in keeps: the Laws want the
    /// ball from behind the head however far it is going.
    const TOSS_LEAST: f32 = 0.85;
    /// A keeper's throw: the same three keys as a kick, sent to his shoulder
    /// instead of his hip — cocked behind the ear, over the top, and down
    /// across the follow through.
    ///
    /// Written as one INCREASING sweep past a half turn rather than as the
    /// angles it would be natural to write, because these are interpolated as
    /// scalars: cocking at +2.35 and releasing at −1.98 is the same pair of
    /// poses but takes the arm down past his hip to get between them, which is
    /// an underarm bowl.
    const THROW_SHOULDER: (f32, f32, f32) = (2.35, 4.30, 5.15);
    const THROW_ELBOW: (f32, f32, f32) = (-1.60, -0.25, -0.15);
    /// …and of a keeper's: a short one is pushed from over his head.
    const THROW_LEAST: f32 = 0.6;
    /// **How far behind him a shoulder goes**, in radians — about eighty
    /// degrees, past every arm this rig draws behind a man. See
    /// [`Self::lifted`].
    const SHOULDER_BACK: f32 = 1.4;
    /// Driving off the mark and pulling up short: how far the chest goes over
    /// the toes at full acceleration, and how far it sits back at a full
    /// stop. Braking is the bigger angle — stopping is more violent than
    /// starting, and it is the one every footballer does at the end of every
    /// run.
    const DRIVE_LEAN: (f32, f32) = (0.34, -0.30);
    /// And what his legs do about it: feet driving out behind under
    /// acceleration, planted out in front under the brakes.
    const DRIVE_HIP: f32 = 0.16;
    /// The man on the ball: down over it, arms out from his sides for
    /// balance, strides shortened. All small — he is a footballer running,
    /// not a man in a crouch — but between them they are what makes the
    /// player with the ball findable in a crowd.
    const CARRY_LEAN: f32 = 0.16;
    const CARRY_KNEE: f32 = 0.16;
    const CARRY_DROP: f32 = 0.022;
    const CARRY_SPREAD: f32 = 0.16;
    const CARRY_ELBOW: f32 = -0.30;
    /// **The trap.** How far out the receiving leg is at the top of the
    /// reach, at contact and in the follow-through, as a share of the
    /// reach [`Gait::trap_at`] asks for — see [`Joint::trap_leg`]; the
    /// knee under it at the same three keys; how far the boot turns out
    /// at the ankle so its inside faces the ball, in radians, and how far
    /// the toes come up.
    const TRAP_HIP: (f32, f32, f32) = (0.30, 1.0, 0.30);
    const TRAP_KNEE: (f32, f32, f32) = (0.55, 0.28, 0.35);
    const TRAP_OPEN: f32 = 0.55;
    const TRAP_TOE_UP: f32 = 0.25;
    /// The trunk over it and away from it, and the arms out.
    const TRAP_STOOP: f32 = 0.14;
    const TRAP_LEAN: f32 = 0.10;
    const TRAP_ARM_SPREAD: f32 = 0.30;

    fn new(owner: Entity, limb: Limb, side: f32, origin: Vec3) -> Self {
        Joint {
            owner,
            limb,
            side,
            origin,
        }
    }

    /// Where the joint sits this frame.
    ///
    /// A runner rides highest with their legs underneath them and drops as the
    /// stride opens out, twice per cycle. The bob only ever lifts — taking the
    /// body below its standing height would put the boots through the turf —
    /// and pelvis, hips and torso all take the same offset, so the whole
    /// footballer rises as one. `rotation` is this joint's own
    /// [`Joint::pose_in`], which the shoulder girdle is read off.
    pub fn place_in(&self, posture: &Posture, rotation: Quat) -> Vec3 {
        match self.limb {
            // One hip can sit lower than the other, and has to: see
            // [`Posture::list`]. Only the leg joints take it — the pelvis
            // and the chest take the ROTATION it amounts to instead, in
            // `pose_in`, because they are drawn about their own axis rather
            // than hung off a socket.
            Limb::Hip => posture.ride(self.origin) + Vec3::Y * posture.list(self.side),
            Limb::Pelvis | Limb::Torso => posture.ride(self.origin),
            Limb::Shoulder => self.origin + Self::girdle(rotation),
            _ => self.origin,
        }
    }

    /// **The shoulder blade under the arm**: forward as the arm comes
    /// forward, back as it goes back, up as it goes over his head. A socket
    /// welded to the chest swings every arm from a fixed pin, which is a
    /// mannequin's shoulder; a man's reaches with the arm. Read off the arm's
    /// own pose, so every layer that moves an arm moves the girdle with it.
    fn girdle(rotation: Quat) -> Vec3 {
        let arm = rotation * Vec3::NEG_Y;
        Vec3::new(0.0, Self::SHRUG * arm.y.max(0.0), Self::GLIDE * arm.z)
    }
    /// How far the girdle glides fore and aft with the arm, and how far it
    /// rises with an arm straight overhead, in metres.
    const GLIDE: f32 = 0.022;
    const SHRUG: f32 = 0.035;

    /// How far the hips ride above or below standing this frame, in metres,
    /// before anything that is about one leg rather than about the body.
    /// `reach` is each leg's, left then right — see [`Posture`].
    fn rise(gait: &Gait, reach: [f32; 2]) -> f32 {
        // ⚠ **[`Joint::stepping`] and not [`Joint::cycling`].** The
        // bob only ever rises — it has no trough — which is a claim
        // about a SAGITTAL cycle, where the body is highest at
        // mid-stance over a straight leg and there is a flight phase
        // to pay for it. A side-step has neither, and its vertical
        // motion is already drawn where it actually comes from: the
        // splay, the pelvic list and the knee. Given the lateral
        // cycle as well, a shuffling keeper floated 2.7 cm and BOTH
        // his feet left the grass — the fault
        // `a_side_step_takes_one_foot_at_a_time` exists to catch.
        // ⚠ **It DIPS between steps; it does not rise at mid-stance.**
        //
        // Nothing in this rig works out how long the stance leg is
        // and settles the body onto it — the lateral gait does (the
        // reach term below) and the sagittal one uses a tuned
        // constant instead. So the bob is a FREE LIFT of the whole
        // figure, and at mid-stance, where it used to peak, the leg
        // is straight and vertical and has nothing left to give: the
        // foot simply left the turf by the whole of it. Raising
        // `BOB` from 0.06 to a realistic figure put a jogging squad
        // 1.8 cm above the grass, which
        // `a_runner_puts_his_foot_on_the_grass` now catches.
        //
        // Written as a dip the peak-to-peak is the same, mid-stance
        // is untouched — so the planted foot is exactly where the leg
        // puts it — and the body sinks at the crossover, which is
        // where both knees are bent and it genuinely is lower. That
        // is also the right phase for a WALK, where the centre of
        // mass vaults over a straight leg and drops through double
        // support, and a walk is where contact matters: there is no
        // flight phase to hide a foot in.
        //
        // **…and that is the WALK.** A run is the opposite picture —
        // see [`Joint::loaded`] — and the two are blended on
        // [`Joint::loading`]: lowest over the loaded stance knee by
        // exactly what that knee costs ([`Joint::settle`]), highest
        // with both feet off the grass by [`Joint::FLIGHT_LIFT`].
        let stepping = Self::stepping(gait);
        let loading = Self::loading(gait);
        // 1 at mid-stance (either foot), 0 at the crossover of the
        // feet — the doubled cycle, since both legs take a stance.
        let stance = 0.5 + 0.5 * (gait.phase * 2.0).cos();
        let vault = -Self::BOB * stepping * gait.spring * (1.0 - stance) * (1.0 - loading);
        // The run settles him onto whichever leg is planted, by
        // exactly what that leg's reach falls short of a straight one,
        // and lifts him between them. See [`Joint::settle`].
        let (settle, flight) = Self::settle(gait);
        let bob = vault + Self::FLIGHT_LIFT * stepping * gait.spring * flight * loading
            - settle * loading;
        // Breathing, for a player who is not running. Fades out as he
        // does, where the stride bob takes over.
        let breathe = Self::BREATHE * (1.0 - Self::cycling(gait)) * (0.5 + 0.5 * gait.idle.sin());
        // And the settle onto bent knees, which is a real loss of
        // height rather than a pose: see [`Joint::SET_DROP`]. The man
        // on the ball sinks over it the same way, by less.
        bob + breathe
            - Self::SET_DROP * Self::crouched(gait)
            // The landing off a split-step: a deeper
            // version of the same crouch, and the same
            // bookkeeping. See [`Self::LAND_DROP`].
            - Self::LAND_DROP * gait.land
            - Self::CARRY_DROP * gait.carrying
            - Self::SLUMP_DROP * gait.despair
            - Self::DOUBLED_DROP * gait.doubled_over
            // A wide base is a low one, and a keeper going
            // down to a ball at his boots loses most of a
            // hand's width of height doing it. Both are real
            // losses rather than poses, so they are paid for
            // here — the same reason `SET_DROP` is. The base is
            // the mean of the two legs' REACHES short of a straight
            // one: a splayed leg is a shorter leg and so is a bent
            // one, and the height is linear in the reach, not the
            // angle.
            - (Physique::LEG - (reach[1] + reach[0]) * 0.5)
            - Self::SAVE_DROP * Self::rooted(gait) * Self::stooping(gait)
            // …and the height a keeper going UP to one
            // actually gains, which is the other end of the
            // same axis. See [`Joint::SAVE_RISE_HIP`].
            + Self::SAVE_RISE * Self::reaching(gait)
            - Self::KICK_DROP * gait.power * Self::taper(gait.swing)
            // The standing knee under a trap is the standing
            // knee under a kick, and costs the same.
            - Self::KICK_DROP * gait.trap * Self::taper(gait.swing)
            - Self::stagger_drop(gait)
    }

    /// The joint's rotation at this point in the stride.
    ///
    /// Positive rotation about X carries the top of a part forward and its
    /// far end back, so a leg swings forward on a negative angle and a knee
    /// folds on a positive one. Every amplitude is interpolated out of
    /// standing still, which is what lets a player come to a stop without an
    /// idle animation to blend into.
    pub fn pose_in(&self, gait: &Gait, posture: &Posture) -> Quat {
        // The left leg is half a cycle behind the right.
        let leg = gait.phase + if self.side < 0.0 { PI } else { 0.0 };

        // Weight going from one foot to the other, and back. Half the idle
        // rate, because a shift is a whole cycle where a breath is half of
        // one. Fades out the moment he starts running.
        let standing = posture.standing;
        let weight = posture.weight;

        // Which of a pair this limb is, relative to the way he went: +1 on
        // the leading side of the dive, −1 on the trailing side, 0 for a man
        // going straight forward — and 0 for everybody who is not diving,
        // since `lead` is only ever set as a keeper leaves the ground.
        let leading = (self.side * gait.lead).clamp(-1.0, 1.0);
        // How much of the asymmetry this limb takes. Scaled by how sideways
        // the dive was, so a smother at a striker's feet stays square.
        // Squared off again once he has the ball: both arms come onto it.
        let trailing = (1.0 - leading) * 0.5 * gait.lead.abs() * (1.0 - gait.claimed);
        // The arms on the grass. Held apart from `grounded` because what they
        // do down there depends entirely on whether he came up with the ball:
        // with it, he curls around it and the cradle already has them; without
        // it, they come in under him and take his weight.
        //
        // …but only the free one. He came down on the arm he dived with, and
        // that shoulder IS the ground once the body is genuinely flat — so
        // folding it in front of his chest like the other one buried the
        // glove ten centimetres into the turf. The lead arm stays out along
        // the grass where the dive left it; the top arm comes across him.
        // Square on — a smother at a striker's feet, where he lands on his
        // chest and both shoulders are clear — both still come in.
        let landed = gait.grounded * (1.0 - gait.carry);
        let bracing = landed * (1.0 - leading.max(0.0));
        // …and the complement: the arm that is ON the grass. Exactly one of
        // the two is ever the underneath one, and for a square landing this
        // is zero and `bracing` has both.
        let grassed = landed * leading.max(0.0);
        // How much of the kick this limb takes, 0..1. Peaks at contact and
        // eases away at both ends, so the swing arrives out of the run cycle
        // and returns to it rather than being cut in and out.
        // Full authority across the middle of the swing and a quick blend to
        // the run cycle at each end, so the kick arrives and leaves without a
        // pop. NOT a taper across the whole swing: the keys below put the
        // backswing at −1 and the follow through at +1, so fading the
        // authority out toward them cancels the two halves of a kick that are
        // not the moment of contact — which is to say, all of it.
        let taper = posture.taper;
        let kicking = gait.power * taper;
        let throwing = posture.throwing;
        // The two strikes a footballer makes that are not kicks. Same phase,
        // same taper, different limbs — which is the whole reason `swing` is
        // one number and the amplitudes are several.
        let heading = gait.header * taper;
        let tossing = posture.tossing;
        let trapping = gait.trap * taper;
        // +1 if this is the kicking side of the body, −1 if it is the standing
        // side. Zero for everybody not kicking, which leaves both halves equal
        // and every term below at rest.
        let striking = self.side * gait.foot;
        // …and how much of the trap THIS leg is: the receiving one.
        let receiving = trapping * striking.max(0.0);
        // Which of the four ways he took it, split rather than blended — see
        // [`Gait::hands_to_head`]. All four are zero for every player for all
        // but the few seconds after a goal, so every layer they drive
        // short-circuits inside [`Self::held`]. `limp` is what is left over,
        // which makes "arms hanging" the default reaction rather than a
        // fourth thing to pick.
        let on_head = gait.hands_to_head;
        let on_hips = gait.hands_on_hips;
        let doubled = gait.doubled_over;
        let limp = (gait.despair - on_head - on_hips - doubled).clamp(0.0, 1.0);
        // …and the two a keeper does with nothing else going on. Not moods:
        // these run on the match clock, and the only thing they are gated on
        // is having nothing better to do with his hands.
        let urging = gait.urging;
        // Only one arm points, and which one is the sign of the signal.
        let pointing = (self.side * gait.pointing).clamp(0.0, 1.0);

        let pose = Pose {
            gait,
            posture,
            leg,
            standing,
            weight,
            leading,
            trailing,
            bracing,
            grassed,
            kicking,
            throwing,
            heading,
            tossing,
            trapping,
            striking,
            receiving,
            on_head,
            on_hips,
            doubled,
            limp,
            urging,
            pointing,
        };

        match self.limb {
            Limb::Pelvis => self.pose_pelvis(&pose),
            Limb::Torso => self.pose_torso(&pose),
            Limb::Head => self.pose_head(&pose),
            Limb::Shoulder => self.pose_shoulder(&pose),
            Limb::Elbow => self.pose_elbow(&pose),
            Limb::Wrist => self.pose_wrist(&pose),
            Limb::Finger(index) | Limb::Knuckle(index) => self.pose_fingers(&pose, index),
            Limb::Thumb => self.pose_thumb(&pose),
            Limb::ThumbTip => self.pose_thumb_tip(&pose),
            Limb::Hip => self.pose_hip(&pose),
            Limb::Knee => self.pose_knee(&pose),
            Limb::Ankle => self.pose_ankle(&pose),
        }
    }

    fn pose_pelvis(&self, pose: &Pose<'_>) -> Quat {
        let gait = pose.gait;
        let posture = pose.posture;
        let weight = pose.weight;
        let kicking = pose.kicking;

        // The hips lead a kick and the shoulders follow it: the pelvis
        // is already opening toward the target while the boot is still
        // travelling, which is the sequence that makes a strike look
        // as though it came from the ground up rather than from the
        // knee. The phase offset is what puts it ahead — at contact
        // the hips have turned through and the chest has not.
        //
        // Signed off the kicking foot, so a left-footer turns the
        // other way.
        let opening = Self::KICK_TWIST
            * gait.foot
            * (gait.swing + Self::KICK_HIP_LEAD).clamp(-1.0, 1.0)
            * kicking;
        Quat::from_rotation_y(
            Self::HIP_TWIST * Self::cycling(gait) * gait.spring * gait.phase.sin() * gait.course.y
                        - opening
                        // Opened toward the way he is going. A shuffle is not
                        // square to the last millimetre — the hips lead.
                        + Self::SHUFFLE_TWIST * gait.course.x * Self::sidling(gait)
                        // …and the whole pelvis turns with the legs, because
                        // it IS the legs: the seat of the shorts belongs to
                        // the hip sockets, and [`Posture::ride`] has
                        // already swung those round. See [`Gait::open`].
                        + posture.opened,
        ) * Quat::from_rotation_z(
            Self::WEIGHT_SHIFT * weight
                        // …and listed exactly as far as the two hips are
                        // apart in height, so the seat of the shorts sits on
                        // the legs rather than across them.
                        + posture.roll,
        )
    }

    fn pose_torso(&self, pose: &Pose<'_>) -> Quat {
        let gait = pose.gait;
        let posture = pose.posture;
        let weight = pose.weight;
        let kicking = pose.kicking;
        let heading = pose.heading;
        let tossing = pose.tossing;
        let trapping = pose.trapping;

        // Rock through the stride, a quarter cycle off the twist so
        // the shoulder drops as the opposite leg drives; the weight
        // shift when standing; and the bank into a turn.
        //
        // Bank sign: heading increases turning toward +X, and a
        // positive Z rotation carries the head toward −X, so leaning
        // INTO a left turn is the negative of the turn signal. If it
        // ever looks like a motorbike falling the wrong way, this is
        // the sign to flip.
        let roll = Self::rocking(gait) + Self::WEIGHT_SHIFT * 0.8 * weight
            - Self::BANK * gait.turn * Self::banking(gait);
        // A keeper with the ball stands up out of all of it. Two
        // reasons, and the second is the load-bearing one: he does
        // straighten up, and the arm angles above are measured off an
        // upright chest — leave the lean and the rock in and the ball
        // drifts a couple of centimetres out of his gloves every
        // stride.
        //
        // A diving keeper comes out of it for the same reason and one
        // more: the lean is the forward pitch of a man driving off the
        // ground, and there is no ground under him.
        let settle = Self::upright(gait);
        let running = Quat::from_rotation_x(Self::leaning(gait) + Self::nodding(gait))
            * Quat::from_rotation_y(
                -Self::CHEST_TWIST
                            * Self::cycling(gait)
                            * gait.spring
                            // A beat behind the hips, which drive it. See
                            // [`Joint::CHEST_LAG`].
                            * (gait.phase - Self::CHEST_LAG).sin()
                            * gait.course.y
                            * settle
                            // …and a share of the opening, so that eighty
                            // degrees between a man's hips and his shoulders
                            // is not asked of his lumbar spine alone. The
                            // hips still LEAD it — that is what opening up
                            // is, and the order from where he was pointed to
                            // where he is going runs chest, then hips, then
                            // travel. See [`Gait::open`].
                            + Self::OPEN_CHEST * posture.opened,
            )
            * Quat::from_rotation_z(roll * settle);
        // Then, in order: the set's forward lean over bent knees, the
        // arch and the turn onto the ball in flight, and the curl
        // over the landing. Each one is scaled by its own signal, so
        // for twenty-one players out of twenty-two every term after
        // the first is identity.
        running
                    * Self::coiling(gait)
                    * Quat::from_rotation_x(
                        Self::SET_LEAN * Self::crouched(gait) * (1.0 - gait.save * gait.save_aim.y.max(0.0)),
                    )
                    * Quat::from_rotation_x(
                        Self::DIVE_ARCH * gait.stretch * (1.0 - gait.grounded) * (1.0 - gait.jump),
                    )
                    * Quat::from_rotation_y(
                        Self::DIVE_TWIST * gait.lead * gait.stretch * (1.0 - 0.5 * gait.grounded)
                            * (1.0 - gait.jump),
                    )
                    * Quat::from_rotation_x(
                        Self::DOWN_CURL * gait.grounded
                            + Self::thud_curl(gait)
                            // Curled tighter by having conceded, and still
                            // folded as he comes up off it.
                            + Self::BEATEN_CURL * gait.beaten
                            + Self::RISE_CURL * Self::kneeling(gait),
                    )
                    // An outfielder's leap is a much smaller version of the
                    // same arch, and none of the turn: he is going up at a
                    // ball, not across a goal.
                    * Quat::from_rotation_x(Self::DIVE_ARCH * 0.45 * gait.jump)
                    // Over his toes off the mark, back on his heels under the
                    // brakes — and lower over the ball when he has it.
                    //
                    // ⚠ **Along the way he is GOING, not along his chest.** A
                    // lean into an acceleration points the way the
                    // acceleration does, and for twenty-one players those
                    // are the same axis; the goalkeeper is the man they are
                    // not. He starts and stops thirteen to fifteen times a
                    // minute (measured) and does most of it backwards or
                    // across himself, and a forward pitch on a man driving
                    // off BACKWARDS is a man falling over his own toes as he
                    // retreats, every four seconds, all match — which is
                    // the reported *"he leans awkwardly"*. The roll carries
                    // the same sign as [`Joint::SHUFFLE_LEAN`]: toward
                    // travel on his right is a negative turn about Z.
                    * {
                        let lean = Self::DRIVE_LEAN.0 * gait.driving().max(0.0)
                            + Self::DRIVE_LEAN.1 * (-gait.driving()).max(0.0);
                        let way = Self::course_of_chest(gait);
                        Quat::from_rotation_x(lean * way.y + Self::CARRY_LEAN * gait.carrying)
                            * Quat::from_rotation_z(-lean * way.x)
                    }
                    // Travelling ACROSS himself and travelling BACKWARDS —
                    // the two thirds of a goalkeeper's movement that a
                    // forward run cycle has nothing to say about. He leans
                    // into a side-step the way anybody changing direction
                    // does, and going backwards he keeps his chest up, where
                    // the run's own forward lean would have him over his own
                    // heels. Both are identity for a man running forwards,
                    // which is everybody else on the pitch.
                    * Quat::from_rotation_z(
                        -Self::SHUFFLE_LEAN * Self::afoot(gait) * gait.course.x
                            // The chest takes a QUARTER of the pelvis's list
                            // — the spine absorbs the rest — and rides the
                            // weight shift on top of it, a beat behind,
                            // which is where the whole rocking quality of a
                            // side-step comes from.
                            + posture.roll * Self::SPINE_ABSORBS
                            - Self::SHUFFLE_LIST * Self::carried(gait) * Self::sidling(gait),
                    )
                    * Quat::from_rotation_y(
                        -Self::SHUFFLE_TWIST * 0.6 * gait.course.x * Self::sidling(gait),
                    )
                    * Quat::from_rotation_x(Self::BACKPEDAL_LEAN * Self::backing(gait))
                    // And the save he makes on his feet: down over a ball at
                    // his boots, across at one beside him.
                    * Quat::from_rotation_x(
                        Self::SAVE_STOOP * gait.save * Self::stooping(gait),
                    )
                    * Quat::from_rotation_z(-Self::SAVE_LEAN * gait.save * gait.save_aim.x)
                    * Quat::from_rotation_x(
                        Self::SAVE_ARCH * gait.save * gait.save_aim.y.max(0.0),
                    )
                    * Quat::from_rotation_x(-0.12 * gait.save_recoil)
                    // The chest coils further than the hips going back and
                    // arrives after them coming through — the separation
                    // between the two is where a kick's whip comes from — and
                    // he leans away from the leg that is over his own head.
                    * Quat::from_rotation_y(
                        -Self::KICK_TWIST
                            * Self::KICK_CHEST
                            * gait.foot
                            * (gait.swing - Self::KICK_HIP_LEAD).clamp(-1.0, 1.0)
                            * kicking,
                    )
                    * Quat::from_rotation_z(Self::KICK_ROLL * gait.foot * kicking)
                    // Down over a ball he is taking, and away from the leg
                    // that is out to it.
                    * Quat::from_rotation_x(Self::TRAP_STOOP * trapping)
                    * Quat::from_rotation_z(Self::TRAP_LEAN * gait.foot * trapping)
                    // And the two strikes that come out of the trunk rather
                    // than out of a leg. Both are identity for anybody not
                    // making them, which is twenty-two players out of
                    // twenty-two for most of a match.
                    * Quat::from_rotation_x(Self::through(Self::NOD_CHEST, gait.swing) * heading)
                    * Quat::from_rotation_x(
                        Self::through(Self::TOSS_CHEST, gait.swing)
                            * tossing
                            * (0.55 + 0.45 * gait.heft),
                    )
                    // And how he took the goal. Composed on the end rather
                    // than blended in like the arms: this is a fold at the
                    // waist ON TOP of whatever else the trunk is doing, and
                    // the legs hang off the carriage rather than off the
                    // torso, so it bends the man without moving his feet.
                    // The two folds are the SAME fold at two depths, so the
                    // deeper one replaces the shallower rather than adding
                    // to it: composed, a man bent double over his knees was
                    // folded through seventy-seven degrees and looking
                    // backwards between his own legs.
                    * Quat::from_rotation_x(
                        Self::SLUMP_STOOP * (gait.despair - gait.doubled_over).max(0.0)
                            + Self::DOUBLED_STOOP * gait.doubled_over
                            + Self::CHEER_ARCH * gait.elation,
                    )
    }

    // Keep the eye line on the play as the shoulders roll into a cut and
    // counter-rotate against the pelvis. Never damp an intentional header.
    fn stabilise(gait: &Gait) -> Quat {
        let moving = Self::upright(gait) * (1.0 - gait.header.max(gait.jump));
        let twist = Self::CHEST_TWIST
            * Self::cycling(gait)
            * gait.spring
            * (gait.phase - Self::CHEST_LAG).sin()
            * gait.course.y;
        let bank = Self::BANK * gait.turn * Self::banking(gait);
        Quat::from_rotation_z(0.70 * bank * moving) * Quat::from_rotation_y(0.78 * twist * moving)
    }

    fn pose_head(&self, pose: &Pose<'_>) -> Quat {
        let gait = pose.gait;
        let heading = pose.heading;

        // A runner's head stays level while his chest rocks under it —
        // the eyes are on the ball and the neck does the work. So the
        // torso's own roll is subtracted back out, the same way the
        // dive's twist is: without it the whole head tips side to side
        // once per stride, which is the one thing nobody's does.
        let steady = -Self::rocking(gait);
        Self::stabilise(gait) *
        Quat::from_rotation_y(
                    gait.look
                        - Self::DIVE_TWIST * gait.lead * gait.stretch * (1.0 - 0.5 * gait.grounded),
                ) * Quat::from_rotation_x(
                    -(Self::leaning(gait) + Self::nodding(gait)) * Self::HEAD_LEVEL - gait.look_pitch,
                )
                    * Quat::from_rotation_z(steady)
                    // The neck through a header, arriving after the chest.
                    // Heading a ball is the one thing a footballer does with
                    // his head that is not looking at something.
                    * Quat::from_rotation_x(Self::through(Self::NOD_NECK, gait.swing) * heading)
                    // Chin on the chest, or up at the sky. On top of the
                    // trunk's own fold above, which the head inherits by
                    // hanging off it — together they come to about forty
                    // degrees, which is a man looking at the grass.
                    * Quat::from_rotation_x(
                        Self::SLUMP_HEAD_DOWN * (gait.despair - gait.doubled_over).max(0.0)
                            // …and OUT of the fold when he is bent over his
                            // own knees: the chest has already carried the
                            // head through a right angle, and leaving the
                            // chin on it too puts him looking at his own
                            // shins.
                            + Self::DOUBLED_HEAD * gait.doubled_over
                            + Self::CHEER_HEAD_UP * gait.elation
                            // Face into the turf, and then up again before
                            // the rest of him moves — unless he has just
                            // conceded, and then it stays down. A man looks
                            // where he is going before he goes there, and a
                            // beaten keeper is not going anywhere he wants
                            // to be.
                            + Self::BEATEN_HEAD * gait.beaten
                            + Self::RISE_HEAD * Self::kneeling(gait) * (1.0 - gait.beaten),
                    )
    }

    // Hands come away from the hips under braking. In a cut the outside
    // arm extends further, while the near arm stays clear of the shirt.
    fn balancing(&self, gait: &Gait) -> f32 {
        let turn = gait.turn * Self::banking(gait);
        let brake = (-gait.driving()).max(0.0);
        let load = brake * 0.21 + 0.24 * (-self.side * turn).max(0.0) + 0.11 * gait.pivot;
        load.min(0.38) * Self::upright(gait) * (1.0 - gait.power * Self::taper(gait.swing))
    }

    fn pose_shoulder(&self, pose: &Pose<'_>) -> Quat {
        let gait = pose.gait;
        let posture = pose.posture;
        let leg = pose.leg;
        let standing = pose.standing;
        let kicking = pose.kicking;
        let trapping = pose.trapping;
        let striking = pose.striking;

        let swing_arm = posture.arm_swing(leg, 1);
        // Arms swing against the leg on the same side, and are carried
        // wider the harder the player is running — and wider again, or
        // tighter, depending on the man.
        // — and wider again with the ball at his feet, which is a
        // man balancing over it rather than running freely.
        let carriage = 0.15 + self.balancing(gait)
                    + 0.07 * gait.run
                    + 0.055 * gait.signature
                    + 0.045 * Self::cycling(gait) * posture.arm_swing(leg + FRAC_PI_2, 1)
                    + Self::CARRY_SPREAD * gait.carrying
                    // …and out for balance over a leg that is out to a
                    // ball.
                    + Self::TRAP_ARM_SPREAD * trapping
                    // Out from his sides across a side-step, which is a man
                    // balancing rather than a man running — and ANSWERING the
                    // step rather than held at a constant width, which is a
                    // man holding a pose while his legs work.
                    + 0.22 * Self::sidling(gait)
                    + Self::SHUFFLE_ARM
                        * Self::sidling(gait)
                        * self.side
                        * Self::carried(gait);
        // Nobody's two arms do the same thing. Tied to the signature
        // so it is this player's asymmetry, the same one every time.
        let asymmetry = 1.0 + 0.11 * gait.signature * self.side;
        // Standing, they drift instead of locking. Offset by side so
        // the two do not move as a pair.
        let drift = 0.055 * standing * Self::swaying(gait.idle + self.side);
        // The counter-swing: the arm OPPOSITE the kicking leg comes
        // forward and up through the ball while the one on the kicking
        // side goes back. Every rotation a footballer puts into a ball
        // has to be paid for somewhere, and this is where — without it
        // the whole action reads as a mechanism hinged at one joint.
        let counter = Self::through(
            if striking < 0.0 {
                Self::KICK_COUNTER
            } else {
                Self::KICK_TRAIL
            },
            gait.swing,
        ) * kicking
            * striking.abs();
        // Signed with the stride, like the leg it answers: arms pump
        // against a run and hang wide across a shuffle, where there
        // is no stride for them to counter.
        let arm = Self::arming(gait)
            * (1.0 + Self::ARM_JITTER * gait.jitter.x)
            * swing_arm
            * gait.course.y
            * asymmetry
            + drift
            + counter
            + gait.arm_balance.y;
        // Spread the free arm on the backswing before sweeping it across
        // the chest. Let the trailing arm open as the leg follows through.
        let sweep = Self::through((-0.46, 0.24, Self::KICK_ARM_SPREAD), gait.swing);
        let trail = Self::through((0.0, 0.08, 0.30), gait.swing);
        let across =
            self.side * kicking * (sweep * (-striking).max(0.0) - trail * striking.max(0.0));
        // Leave clearance beside the shirt when inertia brings the
        // inside arm inward. Deliberate kick poses keep their reach.
        let balance = gait.arm_balance.x.clamp(-0.7 * carriage, 0.7 * carriage);
        let swinging = Quat::from_rotation_z(self.side * carriage - across + balance)
                * Quat::from_rotation_x(arm)
                // Rotate in the socket as the hand comes forward.
                // The elbow stays outside the shirt while the forearm
                // travels toward the centreline instead of on rails.
                * Quat::from_rotation_y(
                    -self.side * 0.22 * Self::cycling(gait)
                        * gait.course.y.max(0.0) * (0.5 - 0.5 * swing_arm),
                );
        self.shoulder_mood(pose, swinging, swing_arm, asymmetry)
    }

    fn shoulder_mood(
        &self,
        pose: &Pose<'_>,
        swinging: Quat,
        swing_arm: f32,
        asymmetry: f32,
    ) -> Quat {
        let gait = pose.gait;
        let on_head = pose.on_head;
        let on_hips = pose.on_hips;
        let doubled = pose.doubled;
        let limp = pose.limp;
        let urging = pose.urging;
        let pointing = pose.pointing;
        let slumped = Self::lifted(
            swinging,
            Quat::from_rotation_z(self.side * Self::SLUMP_LIMP_SPREAD)
                * Quat::from_rotation_x(Self::SLUMP_LIMP_SHOULDER),
            limp,
        );
        // Sign NEGATED for the raised arms, the same inversion
        // [`Self::REACH_SPREAD`] documents: a roll about +Z carries a
        // hanging arm outward and a raised one inward, so signing
        // these like the pose above crosses his own wrists over his
        // head instead of putting the elbows out.
        let slumped = Self::lifted(
            slumped,
            Quat::from_rotation_z(-self.side * Self::SLUMP_HEAD_SPREAD)
                * Quat::from_rotation_x(Self::SLUMP_HEAD_SHOULDER),
            on_head,
        );
        // Hands on the hips: the arm barely moves and the YAW does
        // all the work, composed innermost so it rolls the arm in
        // its socket rather than swinging it. See
        // [`Self::HIPS_TURN`] — this is the pose the rig could not
        // reach until the standing save gave the shoulder a yaw.
        let slumped = Self::lifted(
            slumped,
            Quat::from_rotation_z(self.side * Self::HIPS_SPREAD)
                * Quat::from_rotation_x(Self::HIPS_SHOULDER)
                * Quat::from_rotation_y(self.side * Self::HIPS_TURN),
            on_hips,
        );
        // …and bent double, where the arms hang vertically out of a
        // chest that is horizontal, which relative to that chest is
        // a positive pitch.
        let slumped = Self::lifted(
            slumped,
            Quat::from_rotation_z(self.side * Self::DOUBLED_SPREAD)
                * Quat::from_rotation_x(Self::DOUBLED_SHOULDER),
            doubled,
        );
        // The two a keeper does when the ball is at the other end.
        // Above the slump, below everything he might actually be
        // doing — which is right, because they are what he does when
        // there is nothing to do.
        let barking = Self::lifted(
            slumped,
            Quat::from_rotation_y(
                -self.side * (Self::URGE_YAW - Self::CLAP_OPEN * Self::clap(gait)),
            ) * Quat::from_rotation_x(Self::URGE_SHOULDER),
            urging,
        );
        let organising = Self::lifted(
            barking,
            Quat::from_rotation_y(self.side * Self::POINT_YAW)
                * Quat::from_rotation_x(Self::POINT_SHOULDER),
            pointing,
        );
        let cheering = Self::lifted(
            organising,
            Quat::from_rotation_z(-self.side * Self::CHEER_SPREAD)
                * Quat::from_rotation_x(Self::CHEER_SHOULDER),
            gait.elation,
        );
        // …and no two keepers set alike. The same signature that
        // carries how wide a man holds his arms running: one stands
        // with his gloves high and narrow, another low and wide, and
        // two goalkeepers in identical postures is the same lockstep
        // the run cycle was fixed for.
        let ready = Self::lifted(
            cheering,
            Quat::from_rotation_z(self.side * Self::SET_SPREAD * (1.0 + 0.22 * gait.signature))
                * Quat::from_rotation_x(Self::SET_SHOULDER * (1.0 - 0.30 * gait.signature)),
            Self::armed(gait),
        );
        // **And a keeper with his gloves up is not welded to them.**
        //
        // The same fault as the legs, in the same shape and one line
        // apart: `held` SLERPS the shoulder onto a fixed angle, so
        // whatever weight the set is given is that much of the arm
        // swing gone. Measured, a glove travelled 1.8 cm through a
        // walk with his hands up against 20.8 cm with them down —
        // and a keeper is at his most watched with his hands up. A
        // ready posture is a CARRIAGE, so the cycle goes back on top
        // of the hold rather than being erased by it.
        //
        // Two motions, because a keeper has two gaits. The pump
        // ALTERNATES — it is signed by `swing`, which is already
        // half a cycle apart on the two arms — and is what answers a
        // walk. The sway moves the pair TOGETHER, which is what a
        // side-step does with them: no `self.side` on it, because
        // the two shoulder frames differ by a roll and a yaw of the
        // same sign carries both arms the same way. ⚠ A yaw and not
        // a roll, the trap [`Joint::SAVE_ACROSS`] documents: with
        // the forearms up in front of him a roll about the arm's own
        // axis moves a glove barely at all.
        self.shoulder_ready(pose, ready, swing_arm, asymmetry)
    }

    fn shoulder_ready(&self, pose: &Pose<'_>, ready: Quat, swing_arm: f32, asymmetry: f32) -> Quat {
        let gait = pose.gait;
        let trailing = pose.trailing;
        let poise = Self::armed(gait);
        // Cushion the landing of the split step before reaching. The save
        // blend below still owns the hand target at full extension.
        let ready = ready
            * Quat::from_rotation_z(self.side * poise * 0.15 * gait.land)
            * Quat::from_rotation_x(
                Self::READY_PUMP * poise * Self::cycling(gait) * swing_arm * asymmetry,
            )
            * Quat::from_rotation_y(
                Self::READY_SWAY * poise * Self::sidling(gait) * Self::carried(gait),
            );
        // **The save he makes on his feet**, and the most repeated
        // thing a goalkeeper does. Both arms go to the ball: the
        // PITCH of the shoulder is how high it is and the YAW is how
        // far across him, so one pair of numbers covers a ball at his
        // boots, one at his chest and one over his shoulder.
        //
        // **The near arm leads and the far one barely goes.** Two arms
        // travelling the same distance across him is the superman that
        // [`Gait::lead`] exists to prevent in a dive, and it reads no
        // better standing up — rendered, it is a man pointing at
        // something. The far shoulder stays in front of his chest,
        // which is both what a keeper does and where the second glove
        // is any use.
        //
        // Above the set, because this is what the set turns into, and
        // below the leap, the hold and the reach, all three of which
        // are a keeper who is no longer on his feet.
        let leading_hand = 0.55 + 0.45 * (self.side * gait.save_aim.x).clamp(-1.0, 1.0);
        let saving = Self::lifted(
            ready,
            Quat::from_rotation_y(
                Self::SAVE_ACROSS * gait.save_aim.x * leading_hand
                    + self.side * Self::PARRY_SPREAD * gait.parry,
            ) * Quat::from_rotation_x(
                Self::SAVE_LOW
                    + (Self::SAVE_HIGH - Self::SAVE_LOW)
                        * (gait.save_aim.y * 0.5 + 0.5).clamp(0.0, 1.0),
            ),
            gait.save,
        );
        let leaping = Self::lifted(
            saving,
            Quat::from_rotation_z(self.side * Self::JUMP_SPREAD)
                * Quat::from_rotation_x(Self::JUMP_SHOULDER),
            gait.jump,
        );
        let holding = Self::lifted(
            leaping,
            Quat::from_rotation_z(self.side * Self::CRADLE_SPREAD)
                * Quat::from_rotation_x(Self::CRADLE_SHOULDER),
            gait.carry,
        );
        // The reach itself, opening out across the flight rather than
        // arriving whole: gathered at take-off, past the head by the
        // apex — and this arm only gets all the way there if it is
        // the leading one.
        let shoulder = Self::LAUNCH_SHOULDER
            + (Self::reach_shoulder(gait) - Self::LAUNCH_SHOULDER) * gait.stretch
            + Self::TRAIL_SHOULDER * trailing * gait.stretch.max(0.5);
        let spread = (Self::REACH_SPREAD + Self::TRAIL_SPREAD * trailing)
            * Self::reach_span(gait)
            * (1.0 - gait.claimed)
            + Self::CLAIM_SPREAD * gait.claimed;
        // Reach after the cradle, so a keeper who takes the ball
        // cleanly at the top of a leap has his arms come down into
        // the hold rather than stay up around a ball he already has.
        let out = Self::lifted(
            holding,
            Quat::from_rotation_z(-self.side * spread) * Quat::from_rotation_x(shoulder),
            gait.reach,
        );
        // The landing: whatever he was doing up there, the top arm
        // comes in as he hits the grass and the underneath one goes
        // out along it. Sign negated on the second, the same
        // inversion [`Self::REACH_SPREAD`] documents — a roll about
        // +Z carries a hanging arm outward and a raised one inward,
        // and this one is raised.
        self.shoulder_land(pose, out)
    }

    fn shoulder_land(&self, pose: &Pose<'_>, out: Quat) -> Quat {
        let gait = pose.gait;
        let leading = pose.leading;
        let bracing = pose.bracing;
        let grassed = pose.grassed;
        let throwing = pose.throwing;
        let heading = pose.heading;
        let tossing = pose.tossing;
        let striking = pose.striking;
        let down = Self::lifted(
            out,
            Quat::from_rotation_z(self.side * Self::DOWN_SPREAD)
                * Quat::from_rotation_x(Self::DOWN_SHOULDER),
            bracing,
        );
        let down = Self::lifted(
            down,
            Quat::from_rotation_z(self.side * Self::GRASS_SPREAD)
                * Quat::from_rotation_x(Self::GRASS_SHOULDER),
            grassed,
        );
        // Face in his hands on the turf: the TOP arm only, since the
        // other one is underneath him and the ground has it.
        let down = Self::lifted(
            down,
            Quat::from_rotation_z(self.side * Self::BEATEN_SPREAD)
                * Quat::from_rotation_x(Self::BEATEN_SHOULDER),
            gait.beaten * (1.0 - leading.max(0.0)),
        );
        // …and then both hands onto the grass to push himself off
        // it. Above the landing poses because it is what replaces
        // them: an arm folded across his chest cannot take his
        // weight.
        let down = Self::lifted(
            down,
            Quat::from_rotation_z(self.side * Self::RISE_SPREAD)
                * Quat::from_rotation_x(-gait.over),
            gait.propping(),
        );
        // And a keeper's throw, which is the same swing as a kick sent
        // to the arm instead: cocked behind his ear and hurled
        // overarm. Only the throwing side moves.
        let hurled = Self::lifted(
            down,
            Quat::from_rotation_x(Self::through(
                Self::heaved(Self::THROW_SHOULDER, gait.heft, Self::THROW_LEAST),
                gait.swing,
            )),
            throwing * striking.max(0.0),
        );
        // Attacking a cross: both arms out, holding the space he is
        // about to jump into.
        let attacking = Self::lifted(
            hurled,
            Quat::from_rotation_z(self.side * Self::NOD_SPREAD)
                * Quat::from_rotation_x(Self::NOD_SHOULDER),
            heading,
        );
        // A throw-in, where BOTH arms go over the head together.
        Self::lifted(
            attacking,
            Quat::from_rotation_z(self.side * Self::TOSS_SPREAD)
                * Quat::from_rotation_x(Self::through(
                    Self::heaved(Self::TOSS_SHOULDER, gait.heft, Self::TOSS_LEAST),
                    gait.swing,
                )),
            tossing,
        )
    }

    fn pose_elbow(&self, pose: &Pose<'_>) -> Quat {
        let gait = pose.gait;
        let posture = pose.posture;
        let leg = pose.leg;
        let leading = pose.leading;
        let trailing = pose.trailing;
        let bracing = pose.bracing;
        let grassed = pose.grassed;
        let kicking = pose.kicking;
        let throwing = pose.throwing;
        let heading = pose.heading;
        let tossing = pose.tossing;
        let striking = pose.striking;
        let on_head = pose.on_head;
        let on_hips = pose.on_hips;
        let doubled = pose.doubled;
        let limp = pose.limp;
        let urging = pose.urging;
        let pointing = pose.pointing;

        let running = Quat::from_rotation_x(
            -Self::elbow_flex(gait) * (1.0 + Self::ELBOW_SPREAD * gait.elbows)
                        // **The elbow OPENS behind him and closes in front**,
                        // which is what an arm drive is and is most of how
                        // far a hand actually travels.
                        //
                        // ⚠ This term used to carry the other sign — the
                        // elbow folding TIGHTEST at the back of the swing,
                        // where the upper arm is already behind him. That is
                        // a chicken wing, and it worked against the shoulder:
                        // the hand's path came out a third shorter than the
                        // shoulder amplitude was asking for. `swing > 0` is
                        // the arm going BACK (positive X carries a part's far
                        // end back), and a negative elbow angle is a flexed
                        // one, so opening at the back is a positive term.
                        + Self::ELBOW_DRIVE * gait.run * posture.arm_swing(leg, 2)
                        - 0.45 * gait.arm_balance.y
                        // Elbows come up over a ball he is carrying, and the
                        // counter-arm bends hard through a kick.
                        + Self::CARRY_ELBOW * gait.carrying
                - 0.55 * kicking * (-striking).max(0.0),
        );
        // Hanging soft, or folded right back onto the crown. Under
        // everything else, as at the shoulder.
        let slumped = Self::held(running, Quat::from_rotation_x(Self::SLUMP_LIMP_ELBOW), limp);
        let slumped = Self::held(
            slumped,
            Quat::from_rotation_x(Self::SLUMP_HEAD_ELBOW),
            on_head,
        );
        let slumped = Self::held(slumped, Quat::from_rotation_x(Self::HIPS_ELBOW), on_hips);
        let slumped = Self::held(slumped, Quat::from_rotation_x(Self::DOUBLED_ELBOW), doubled);
        let slumped = Self::held(slumped, Quat::from_rotation_x(Self::URGE_ELBOW), urging);
        let slumped = Self::held(slumped, Quat::from_rotation_x(Self::POINT_ELBOW), pointing);
        let running = Self::held(
            slumped,
            Quat::from_rotation_x(Self::CHEER_ELBOW),
            gait.elation,
        );
        let ready = Self::held(
            running,
            Quat::from_rotation_x(Self::SET_ELBOW * (1.0 + 0.14 * gait.signature)),
            Self::armed(gait),
        );
        // Soft behind a catch, all but straight behind a parry: one
        // takes the pace off the ball and the other puts pace into it.
        let saving = Self::held(
            ready,
            Quat::from_rotation_x(
                Self::SAVE_ELBOW
                    * (1.0 - 0.8 * gait.parry)
                    * (1.0 - 0.7 * gait.save_aim.y.max(0.0))
                    + 0.45 * gait.save_recoil,
            ),
            gait.save,
        );
        let leaping = Self::held(saving, Quat::from_rotation_x(Self::JUMP_ELBOW), gait.jump);
        let holding = Self::held(
            leaping,
            Quat::from_rotation_x(Self::CRADLE_ELBOW),
            gait.carry,
        );
        let elbow = Self::LAUNCH_ELBOW
            + (Self::REACH_ELBOW - Self::LAUNCH_ELBOW) * Self::unfolding(gait)
            + Self::TRAIL_ELBOW * trailing * gait.stretch;
        let out = Self::held(holding, Quat::from_rotation_x(elbow), gait.reach);
        let down = Self::held(
            out,
            Quat::from_rotation_x(Self::DOWN_ELBOW + Self::thud_elbow(gait)),
            bracing,
        );
        let down = Self::held(down, Quat::from_rotation_x(Self::GRASS_ELBOW), grassed);
        let down = Self::held(
            down,
            Quat::from_rotation_x(Self::BEATEN_ELBOW),
            gait.beaten * (1.0 - leading.max(0.0)),
        );
        let down = Self::held(
            down,
            Quat::from_rotation_x(
                (Self::RISE_ELBOW.0 + Self::RISE_ELBOW.1 * gait.rising).min(-0.30),
            ),
            gait.propping(),
        );
        let hurled = Self::held(
            down,
            Quat::from_rotation_x(Self::through(
                Self::heaved(Self::THROW_ELBOW, gait.heft, Self::THROW_LEAST),
                gait.swing,
            )),
            throwing * striking.max(0.0),
        );
        let attacking = Self::held(hurled, Quat::from_rotation_x(Self::NOD_ELBOW), heading);
        Self::held(
            attacking,
            Quat::from_rotation_x(Self::through(
                Self::heaved(Self::TOSS_ELBOW, gait.heft, Self::TOSS_LEAST),
                gait.swing,
            )),
            tossing,
        )
    }

    fn pose_wrist(&self, pose: &Pose<'_>) -> Quat {
        let gait = pose.gait;
        let posture = pose.posture;
        let leg = pose.leg;
        let bracing = pose.bracing;
        let on_head = pose.on_head;
        let on_hips = pose.on_hips;
        let doubled = pose.doubled;
        let urging = pose.urging;
        let pointing = pose.pointing;

        // The hand yields after the forearm reverses, then settles.
        // This sits below the contact poses so catches and throws
        // still put the palms exactly where the ball needs them.
        let follow = 0.14 * Self::cycling(gait) * gait.course.y * posture.arm_swing(leg, 3);
        let loose = Quat::from_rotation_x(
            Self::WRIST_REST * (1.0 + 0.5 * gait.signature * self.side) + follow,
        );
        // Palms flat on the crown. Without it the gloves point off
        // the ends of the forearms and the pose reads as two arms
        // waving rather than as hands on a head.
        let slumped = Self::held(loose, Quat::from_rotation_x(Self::SLUMP_WRIST), on_head);
        let slumped = Self::held(
            slumped,
            Quat::from_rotation_z(self.side * Self::HIPS_WRIST_TURN)
                * Quat::from_rotation_x(Self::HIPS_WRIST),
            on_hips,
        );
        let slumped = Self::held(slumped, Quat::from_rotation_x(Self::DOUBLED_WRIST), doubled);
        let slumped = Self::held(slumped, Quat::from_rotation_x(Self::URGE_WRIST), urging);
        let slumped = Self::held(slumped, Quat::from_rotation_x(Self::POINT_WRIST), pointing);
        let ready = Self::held(
            slumped,
            Quat::from_rotation_z(self.side * 0.28)
                * Quat::from_rotation_x(Self::SET_WRIST + 0.5 * follow),
            Self::armed(gait),
        );
        // Behind the ball: the gloves break back off the forearms so
        // the palms face it, and turn out flat for a parry, where the
        // whole point is a surface rather than a pair of hands.
        let saving = Self::held(
            ready,
            Quat::from_rotation_y(-self.side * 0.18 * (1.0 - gait.parry))
                * Quat::from_rotation_z(-0.16 * gait.save_aim.x)
                * Quat::from_rotation_x(
                    Self::SAVE_WRIST + Self::PARRY_WRIST * gait.parry - 0.18 * gait.save_recoil,
                ),
            gait.save,
        );
        let holding = Self::held(
            saving,
            Quat::from_rotation_z(-self.side * 0.20) * Quat::from_rotation_x(Self::CRADLE_WRIST),
            gait.carry,
        );
        // Splayed to cover an area, or turned in around a ball he has
        // actually got hold of.
        let out = Self::held(
            holding,
            Quat::from_rotation_z(
                self.side * Self::REACH_WRIST_SPREAD * (1.0 - 2.0 * gait.claimed),
            ) * Quat::from_rotation_x(Self::REACH_WRIST),
            gait.reach,
        );
        // A fist is supported straight behind the knuckles; an open
        // parry instead keeps the wrist extended behind its palm.
        let out = Self::held(out, Quat::from_rotation_x(0.06), gait.punch);
        let down = Self::held(out, Quat::from_rotation_x(Self::CRADLE_WRIST), bracing);
        // Palm flat on the turf, taking his weight.
        Self::held(
            down,
            Quat::from_rotation_x(Self::RISE_WRIST),
            gait.propping(),
        )
    }

    fn pose_fingers(&self, pose: &Pose<'_>, index: u8) -> Quat {
        let gait = pose.gait;
        let pointing = pose.pointing;

        let across = self.origin.x;
        // **A pointed hand is the one gesture where the four fingers
        // do different things.** The index goes straight and the
        // other three shut, which is the whole of what pointing is —
        // an open hand held out is a man showing you his palm.
        let mut grip = if index == 0 {
            Self::grip(gait) * (1.0 - pointing)
        } else {
            Self::grip(gait).max(Self::HAND_POINTING * pointing)
        };
        // Small, staggered flexion while relaxed. Receiving and
        // gripping a ball take over completely, without finger jitter.
        let free = (1.0 - Self::armed(gait))
            * (1.0 - gait.save)
            * (1.0 - gait.reach)
            * (1.0 - gait.carry.max(gait.claimed))
            * (1.0 - gait.punch)
            * (1.0 - pointing);
        grip += 0.025
            * free
            * (gait.idle * 1.3 + index as f32 * 0.8 + self.side * 0.6 + gait.phase * gait.run)
                .sin();
        grip = grip.clamp(0.0, 1.0);
        let fan = Self::fan(gait) * (1.0 - pointing);
        // Not every finger does the same thing, and that is most of
        // what separates a hand from a comb. A relaxed little finger
        // curls further than an index; a spread one goes wider.
        let bias = Self::FINGER_CURL[usize::from(index).min(3)];
        // The first joint closes first; the tips follow into the
        // palm. A ball grip stays cupped instead of becoming a fist.
        let curl = match self.limb {
            Limb::Knuckle(_) => Self::GRIP_KNUCKLE * grip.powf(1.2),
            _ => Self::GRIP_FINGER * grip,
        } * bias;
        // The second segment carries no splay of its own: a finger
        // fans at the knuckle it grows out of and bends in a plane
        // after that, which is what makes a closing hand converge
        // rather than stay a fan all the way in.
        let splay = match self.limb {
            Limb::Knuckle(_) => 0.0,
            // Fanned OUT to cover a ball and drawn back IN as the
            // hand closes: the two ends of the one gesture, and the
            // reason the fan cannot simply be added to the rest
            // splay.
            _ => across * BodyParts::SPLAY * (1.0 + Self::FAN_WIDE * fan - grip),
        };
        Quat::from_rotation_z(splay) * Quat::from_rotation_x(curl)
    }

    fn pose_thumb(&self, pose: &Pose<'_>) -> Quat {
        let gait = pose.gait;
        let pointing = pose.pointing;

        let grip = Self::grip(gait).max(Self::HAND_POINTING * pointing);
        let fan = Self::fan(gait) * (1.0 - pointing);
        Quat::from_rotation_z(
            -self.side * (Self::THUMB_OUT + Self::THUMB_FAN * fan - Self::THUMB_IN * grip),
        ) * Quat::from_rotation_y(-self.side * 0.85 * grip)
            * Quat::from_rotation_x(Self::THUMB_REST + Self::THUMB_CURL * grip)
    }

    fn pose_thumb_tip(&self, pose: &Pose<'_>) -> Quat {
        let gait = pose.gait;
        let pointing = pose.pointing;

        let grip = Self::grip(gait).max(Self::HAND_POINTING * pointing);
        Quat::from_rotation_x(0.10 + 0.95 * Actors::ease((grip - 0.12) / 0.88))
    }

    fn pose_hip(&self, pose: &Pose<'_>) -> Quat {
        let gait = pose.gait;
        let posture = pose.posture;
        let leg = pose.leg;
        let leading = pose.leading;
        let trailing = pose.trailing;
        let kicking = pose.kicking;
        let striking = pose.striking;
        let receiving = pose.receiving;

        // **The stride carries the ground he covers.** The amplitude
        // is the larger of what he is working at and what the turf is
        // asking for — see [`Joint::stepping`] — and it is SIGNED by
        // the direction of travel, so a keeper dropping backwards
        // onto his line runs the cycle the other way round instead of
        // moonwalking down the pitch.
        let amplitude = Self::HIP_SWING.0 + Self::HIP_SWING.1 * Self::stepping(gait) + gait.stance;
        // The lateral half of the same decomposition. A wide base
        // (both legs out, so the feet stay on their own sides of him)
        // and then each foot stepping across in turn — antiphase,
        // exactly like the stride, because at any instant one foot is
        // planted and sliding back under him while the other swings
        // on ahead of him.
        //
        // The near leg alone steps into a save; the far one is what
        // he is pushing off.
        // Whether THIS foot is the one off the ground, and how far
        // through its swing. The whole difference between a step and
        // a scissor: with the legs mirrored there was no swing to
        // pick up, and neither boot ever left the grass.
        let picking = Self::tread(leg).1 * Self::sidling(gait);
        let near_leg = (self.side * gait.save_aim.x).clamp(0.0, 1.0);
        // ⚠ Composed onto the WHOLE branch below rather than into the
        // run cycle. The base is a stance, not a stride: a keeper who
        // is set, or reaching, still has his feet where his last
        // side-step left them, and folding it into `running` lets the
        // set layer slerp it away underneath him.
        //
        // …and the whole leg turns onto the run first. See
        // [`Gait::open`]: a footballer travelling across himself
        // opens his hips and RUNS, and only what is left over after
        // that is a side-step. Outermost of the three, because it is
        // the frame the other two are expressed in — the splay is
        // across the line of the hips and the stride is along it,
        // and yawing the pair of them is exactly what opening up
        // does to a pair of legs.
        let hold = gait.hold[usize::from(self.side > 0.0)];
        let across = posture.turn
            * Quat::from_rotation_z(
                Self::abduct(gait, self.side)
                    + Self::SAVE_STEP * Self::rooted(gait) * gait.save_aim.x * near_leg
                    + hold.splay * hold.weight,
            );
        // The run, plus what his legs do about a change of pace: feet
        // driving out behind him off the mark, planted out in front
        // under the brakes.
        let running = Quat::from_rotation_x(
            // ⚠ [`Joint::striding`] and not the plain sinusoid, and
            // the re-fit is applied to the foot's OFFSET rather than
            // to the angle — `L·sin θ` is not linear in `θ`, so
            // scaling the angle compresses the far end of every step
            // and puts back most of the slip the shape just took
            // out. Same trap as [`Joint::abduct`], which says so.
            // `sin(amplitude)` IS the half-excursion as a share of a
            // leg; the shape and the gain belong there, and the
            // `asin` turns it back into a hip.
            Self::swinging(gait, leg, amplitude) * gait.course.y
                        // …signed with the course for the same reason the
                        // trunk's lean is: a man driving off backwards
                        // plants his feet out in FRONT of himself.
                        + Self::DRIVE_HIP * gait.driving() * gait.course.y
                        + Self::SHUFFLE_HIP_PICKUP * picking,
        );
        // …and under him when he is bent over them. ⚠ The knee
        // alone will not do it: the legs hang off the hips with
        // nothing beneath them, so bending a knee on its own swings
        // the shin backward and takes the boot off the grass, which
        // is what it did.
        let running = Self::held(
            running,
            Quat::from_rotation_x(Self::DOUBLED_HIP),
            gait.doubled_over,
        );
        // ⚠ [`Joint::crouched`] and NOT `gait.set`. This is a slerp
        // onto a fixed angle, so whatever weight it is given is that
        // much of the stride gone — and a keeper walking with the
        // ball in his box used to arrive here at 0.83.
        let ready = Self::held(
            running,
            Quat::from_rotation_x(
                Self::SET_HIP + Self::TOES_HIP * Self::on_his_toes(gait, self.side),
            ),
            Self::crouched(gait),
        );
        // Coming down off the split-step: the set, deeper, while his
        // weight settles into his knees. Under the save, because a
        // ball arriving on the landing still gets his whole body
        // to it. See [`Self::LAND_CROUCH`].
        let landing = Self::held(
            ready,
            Quat::from_rotation_x(Self::SET_HIP * Self::LAND_CROUCH),
            gait.land,
        );
        // ⚠ [`Joint::rooted`] and NOT `gait.save`, on the argument
        // `crouched` makes one layer down: this is a slerp onto a
        // fixed angle, and the engine steps him to nearly every
        // ball he saves on his feet.
        let ready = Self::held(
            landing,
            Quat::from_rotation_x(
                Self::SET_HIP
                            + Self::SAVE_HIP * Self::stooping(gait)
                            // …and straight under him going the other way.
                            // See [`Joint::SAVE_RISE_HIP`].
                            + Self::SAVE_RISE_HIP * gait.save_aim.y.clamp(0.0, 1.0),
            ),
            Self::rooted(gait),
        );
        // …and gathered a little under him while he is up on the
        // hop — both legs alike, since it is taken off both feet.
        // See [`Self::HOP_HIP`].
        let hopping = Self::held(
            ready,
            Quat::from_rotation_x(Self::SET_HIP + Self::HOP_HIP),
            gait.hop,
        );
        let leaping = Self::held(
            hopping,
            Quat::from_rotation_x(Self::jump_leg(gait, self.side).x),
            gait.jump,
        );
        // In flight the legs trail — the near one straight behind
        // him because it is the one he pushed off, the far one
        // swinging up over it.
        // ⚠ …and NOT over a leap. `dive` means "off his feet" and
        // stays 1 for a keeper who went straight up, so without the
        // gate the trail slerps away the push the jump above just
        // drew. See `PlayerActor::gait` and [`Self::diving_legs`].
        let diving = Self::held(
            leaping,
            Quat::from_rotation_x(Self::dive_leg(gait, leading, trailing).0),
            Self::diving_legs(gait),
        );
        let down = Self::held(diving, Quat::from_rotation_x(Self::DOWN_HIP), gait.grounded);
        // Knees drawn under him to push off, held at a constant
        // angle to the GRASS rather than to his own chest. See
        // [`Self::RISE_THIGH`].
        let down = Self::held(
            down,
            Quat::from_rotation_x(-(gait.over + Self::RISE_THIGH)),
            Self::kneeling(gait),
        );
        // And the kick, on the striking leg only — the other one is
        // planted and keeps its stride.
        let kicked = Self::held(
            down,
            Quat::from_rotation_x(Self::through(Self::KICK_HIP, gait.swing)),
            kicking * striking.max(0.0),
        );
        // …and the trap, likewise: the receiving leg out to the ball.
        // …and last of all, outside every layer, the turn that keeps a
        // planted sole where it came down: it is worked off the leg as
        // all of the above leaves it.
        across
            * Quat::from_rotation_x(hold.flex * hold.weight + Self::STEP_HIP * hold.lift)
            * Self::held(kicked, Self::trap_leg(gait), receiving)
    }

    fn pose_knee(&self, pose: &Pose<'_>) -> Quat {
        let gait = pose.gait;
        let leg = pose.leg;

        let hold = gait.hold[usize::from(self.side > 0.0)];
        let running = Quat::from_rotation_x(
            // ⚠ [`Joint::tucking`], because the HIP has to solve
            // against this same angle — a folded leg reaches less far
            // forward than a straight one — and two copies of it do
            // not stay the same angle.
            Self::tucking(gait, leg)
                        // The swinging foot picks up out of a side-step, and
                        // a backpedalling man's knees come up in front of him
                        // — neither of which the sagittal cycle draws, since
                        // for a pure shuffle it has nowhere to swing to.
                        //
                        // Off the SWING rather than off the stride's own
                        // tuck: which foot is up is the thing a lateral gait
                        // is made of, and the tuck does not know.
                        + Self::shuffle_knee(gait, self.side)
                        + Self::SHUFFLE_PICKUP * Self::tread(leg).1 * Self::sidling(gait)
                        + Self::BACKPEDAL_KNEE
                            * Self::backing(gait)
                            * (0.5 + 0.5 * (leg - Self::TUCK_LEAD).cos()).powi(2)
                        // Sunk over the ball, the way a man carrying one runs.
                        + Self::CARRY_KNEE * gait.carrying,
        );
        // Weight off, knees soft. Paid for in height by
        // [`Self::SLUMP_DROP`].
        let running = Self::held(
            running,
            Quat::from_rotation_x(Self::SLUMP_KNEE),
            gait.despair,
        );
        // …and bent under him, because that is what his hands are
        // resting on.
        let running = Self::held(
            running,
            Quat::from_rotation_x(Self::DOUBLED_KNEE),
            gait.doubled_over,
        );
        let ready = Self::held(
            running,
            Quat::from_rotation_x(
                Self::SET_KNEE + Self::TOES_KNEE * Self::on_his_toes(gait, self.side),
            ),
            Self::crouched(gait),
        );
        // The landing off a split-step, paid for in height by
        // [`Self::LAND_DROP`] — same shape as the set, deeper.
        let landing = Self::held(
            ready,
            Quat::from_rotation_x(Self::SET_KNEE * Self::LAND_CROUCH),
            gait.land,
        );
        // Down under himself to a ball at his boots. Its own layer
        // above the set rather than a term inside the run cycle,
        // because a keeper making a save is nearly always set and the
        // set would slerp it away — see the note at [`Limb::Hip`].
        let saving = Self::held(
            landing,
            Quat::from_rotation_x(
                Self::SET_KNEE
                    + Self::SAVE_KNEE * Self::stooping(gait)
                    + Self::SAVE_RISE_KNEE * gait.save_aim.y.clamp(0.0, 1.0),
            ),
            // The legs' share of it — see the note at the hip.
            Self::rooted(gait),
        );
        // Folded a little under him on the hop. See [`Self::HOP_KNEE`].
        self.knee_fold(pose, hold, saving)
    }

    fn knee_fold(&self, pose: &Pose<'_>, hold: Hold, saving: Quat) -> Quat {
        let gait = pose.gait;
        let leading = pose.leading;
        let trailing = pose.trailing;
        let kicking = pose.kicking;
        let tossing = pose.tossing;
        let trapping = pose.trapping;
        let striking = pose.striking;
        let receiving = pose.receiving;
        let hopping = Self::held(
            saving,
            Quat::from_rotation_x(Self::SET_KNEE + Self::HOP_KNEE),
            gait.hop,
        );
        let leaping = Self::held(
            hopping,
            Quat::from_rotation_x(Self::jump_leg(gait, self.side).y),
            gait.jump,
        );
        let diving = Self::held(
            leaping,
            Quat::from_rotation_x(Self::dive_leg(gait, leading, trailing).1),
            Self::diving_legs(gait),
        );
        let down = Self::held(
            diving,
            Quat::from_rotation_x(Self::DOWN_KNEE + Self::thud_knee(gait)),
            gait.grounded,
        );
        let down = Self::held(
            down,
            Quat::from_rotation_x(Self::RISE_KNEE),
            Self::kneeling(gait),
        );
        // The kicking knee whips through the ball; the standing one
        // bends to take the weight while it does.
        let swung = Self::held(
            down,
            Quat::from_rotation_x(Self::through(Self::KICK_KNEE, gait.swing)),
            kicking * striking.max(0.0),
        );
        let planted = Self::held(
            swung,
            Quat::from_rotation_x(Self::PLANT_KNEE),
            kicking * (-striking).max(0.0),
        );
        // The receiving knee softens as the leg goes out and gives
        // as the ball arrives; the standing one takes his weight
        // exactly as it does under a kick.
        let received = Self::held(
            planted,
            Quat::from_rotation_x(Self::through(Self::TRAP_KNEE, gait.swing)),
            receiving,
        );
        let braced = Self::held(
            received,
            Quat::from_rotation_x(Self::PLANT_KNEE),
            trapping * (-striking).max(0.0),
        );
        // A throw-in is taken off both feet, and they give under it:
        // the knees bend into the arch and push back up through the
        // release. It is the only strike in football where the legs
        // do the same thing as each other.
        let tossed = Self::held(
            braced,
            Quat::from_rotation_x(Self::through(
                Self::heaved(Self::TOSS_KNEE, gait.heft, 0.55),
                gait.swing,
            )),
            tossing,
        );
        // The fold that keeps a planted sole where it came down, on
        // the knee as every layer leaves it — see the hip.
        Quat::from_rotation_x(hold.fold * hold.weight + Self::STEP_KNEE * hold.lift) * tossed
    }

    fn pose_ankle(&self, pose: &Pose<'_>) -> Quat {
        let gait = pose.gait;
        let leg = pose.leg;
        let kicking = pose.kicking;
        let striking = pose.striking;
        let receiving = pose.receiving;

        // Off `stepping` rather than `run` for the same reason the
        // hip is: the roll belongs to the step, and at a walk the
        // step is bigger than the effort. Signed with the stride, so
        // going backwards the foot rolls the other way — a man never
        // puts a heel down travelling backwards, which is what the
        // plantar term below is.
        // **Sideways, the pitch above has nothing to drive it.** It
        // is signed by `course.y`, so a boot travelling across the
        // body held ONE angle for the whole cycle — the welded foot
        // this joint exists to stop, back again on the other axis.
        //
        // A side-step turns the feet out toward the way he is going
        // and rolls them through the push, and the swinging one
        // points as it leaves the grass.
        let across = Self::sidling(gait);
        let (tread, lift) = Self::tread(leg);
        let rolling = Quat::from_rotation_y(
            Self::TOE_OUT * gait.course.x * across
                        // **…and this man's own feet, whichever way he is
                        // going.** The term above is scaled by `course.x`,
                        // so it is a claim about a SIDE-STEP — and an
                        // outfielder is travelling forwards on 93% of the
                        // frames he is moving in, which left every boot on
                        // the pitch pointing dead along its own run for the
                        // whole match. Signed outward off `self.side`, so
                        // the two feet splay rather than both pointing one
                        // way. See [`Gait::toes`].
                        + self.side * gait.toes,
        ) * Quat::from_rotation_z(Self::FOOT_ROLL * gait.course.x * across * tread)
            * Quat::from_rotation_x(
                Self::ankle_pitch(gait, leg)
                            + Self::BACKPEDAL_ANKLE * Self::backing(gait)
                            + Self::ANKLE_PLANTAR * 0.5 * lift * across
                            // …and up onto his toes for a ball above him,
                            // outside the `stepping` scaling above because
                            // a keeper making this save is standing still.
                            + Self::ANKLE_PLANTAR * Self::SAVE_RISE_TOE * Self::reaching(gait),
            );
        // Up on the split-step the toes drop, both feet alike —
        // there is nothing under them for the fifth of a second he
        // is up. See [`Self::HOP_TOES`].
        let hopping = Self::held(
            rolling,
            Quat::from_rotation_x(Self::ANKLE_PLANTAR * Self::HOP_TOES),
            gait.hop,
        );
        // Off his feet there is nothing to push against and the
        // toes fall into a point.
        let flying = Self::held(
            hopping,
            Quat::from_rotation_x(
                Self::DIVE_ANKLE
                    * (1.0 - gait.keeper * gait.jump * Actors::ease((gait.jump_phase - 0.5) * 2.0)),
            ),
            gait.dive.max(gait.jump),
        );
        // …and the standing leg locks under a kick while the
        // striking foot points through the ball.
        let struck = Self::held(
            flying,
            Quat::from_rotation_x(Self::ANKLE_PLANTAR * 0.8),
            kicking * striking.max(0.0),
        );
        // Taking a pass the foot turns out and the toes come up, so
        // it is the inside of the boot the ball meets. At the ankle
        // rather than the hip, so the boot turns where it lands.
        Self::held(
            struck,
            Quat::from_rotation_y(gait.foot * Self::TRAP_OPEN)
                * Quat::from_rotation_x(-Self::TRAP_TOE_UP),
            receiving,
        )
    }

    /// **The receiving leg, out to the ball**: yawed toward where it will
    /// meet it and swung forward far enough for a straight leg to reach,
    /// both by how far through the trap he is, plus the turn-out that puts
    /// the inside of the boot on it.
    fn trap_leg(gait: &Gait) -> Quat {
        let out = Self::through(Self::TRAP_HIP, gait.swing);
        // From the socket the leg hangs off, not from his centreline, and
        // against the leg as the knee under it leaves it — the same
        // two-link solve the stride makes, see [`Joint::swinging`].
        let from_socket = gait.trap_at - Vec2::new(gait.foot * Physique::HIP_SPREAD, 0.0);
        let yaw = from_socket.x.atan2(from_socket.y.max(0.02));
        let knee = Self::through(Self::TRAP_KNEE, gait.swing);
        let along = Self::THIGH_LINK + Self::SHIN_LINK * knee.cos();
        let back = Self::SHIN_LINK * knee.sin();
        let reach = (from_socket.length() / along.hypot(back))
            .clamp(0.0, 0.95)
            .asin()
            + back.atan2(along);
        Quat::from_rotation_y(yaw * out) * Quat::from_rotation_x(-reach * out)
    }

    /// How much authority a swing has over the pose at this point in it.
    ///
    /// Full across the middle and blended to the run cycle at each end, so
    /// the kick arrives and leaves without a pop. NOT a taper across the whole
    /// swing: the keys put the backswing at −1 and the follow through at +1,
    /// so fading the authority out toward them cancels the two halves of a
    /// kick that are not the moment of contact — which is to say, all of it.
    fn taper(swing: f32) -> f32 {
        Actors::ease((1.0 - swing.abs()) / Self::KICK_BLEND)
    }

    /// **The opening as the rig applies it**: [`Gait::open`], less whatever
    /// a kick is taking off it.
    ///
    /// A footballer striking a ball plants and swings at the TARGET, not
    /// along the run he arrived on — both feet turn onto it, which is
    /// exactly what the follow-through facing (`Actors::facing`) already
    /// draws for the rest of him. Left in, the one moment his hips are most
    /// obviously open would be the one moment they are pointed somewhere
    /// else: the course during a follow-through is measured against the ball
    /// he has just played, so a man who strikes one across himself has a
    /// large opening precisely while his boot is going through it.
    ///
    /// Read by every place the yaw is applied — the sockets, the legs, the
    /// seat of the shorts and the chest that follows them — because they
    /// have to agree. Legs swung from sockets that turned by a different
    /// amount is not a pose, it is a hip out of its joint.
    fn opened(gait: &Gait) -> f32 {
        gait.open * (1.0 - gait.power * Self::taper(gait.swing))
    }

    fn blend(range: (f32, f32), run: f32) -> f32 {
        range.0 + range.1 * run
    }

    /// **The elbow a man carries at this pace.** A straight line in `run`
    /// — a share of a SPRINT — left a jogging footballer's arms hanging at
    /// fifty degrees and swinging like sticks, bent to a runner's right
    /// angle only once he was flat out. A body changes its arm carriage when
    /// it changes gait, so the running bend arrives on the walk-to-run
    /// transition the legs change on: a man breaking into a jog carries his
    /// arms like a runner.
    fn elbow_flex(gait: &Gait) -> f32 {
        let (standing, walking, running) = Self::ELBOW_FLEX;
        let walk = (gait.run / Self::LOADING.0).min(1.0);
        let run = Actors::ease((gait.run - Self::LOADING.0) / (Self::LOADING.1 - Self::LOADING.0));
        standing + (walking - standing) * walk + (running - walking) * run
    }

    /// **How far a running body is tipped forward**, in radians, and **how
    /// far it is rocked**, likewise.
    ///
    /// One function each because the HEAD has to cancel what the chest does
    /// with them — a runner's eyes stay on the play while his trunk works
    /// underneath him — and two copies of an expression do not stay the same
    /// expression. They had already parted: the chest's roll was moved onto
    /// [`Joint::cycling`] and its lean widened by [`Joint::LEAN_SPREAD`],
    /// while the head still cancelled the old `run`-scaled version. What
    /// that draws is a walker whose head tips side to side once a step,
    /// which is the one thing nobody's does and the exact fault the counter
    /// term was written for.
    ///
    /// Both carry [`Joint::upright`], so a keeper who is holding the ball,
    /// set, saving or off his feet stands out of the pair together and his
    /// head does not tip back to cancel a lean he no longer has.
    fn leaning(gait: &Gait) -> f32 {
        Self::blend(Self::LEAN, gait.run)
            * (1.0 + Self::LEAN_SPREAD * gait.lean)
            * Self::upright(gait)
    }

    fn rocking(gait: &Gait) -> f32 {
        Self::ROCK * Self::cycling(gait) * (gait.phase + FRAC_PI_2).sin() * Self::upright(gait)
    }

    /// **The nod of the trunk onto the loaded leg**, in radians — see
    /// [`Joint::LOAD_NOD`]. One function because the head has to cancel it,
    /// on exactly the argument [`Joint::leaning`] makes about the lean.
    fn nodding(gait: &Gait) -> f32 {
        Self::LOAD_NOD
            * Self::loading(gait)
            * Self::stepping(gait)
            * (gait.phase * 2.0 + Self::LOAD_NOD_PHASE).sin()
            * Self::upright(gait)
    }

    /// **A slow drift that never quite repeats**, −1..1, for the movement a
    /// standing man makes.
    ///
    /// The weight shift and the arm drift ran on one sine of the idle
    /// clock, and a body on one sine is a pendulum: it reaches the same
    /// place at the same rate every time, and after two swings the eye
    /// knows it will. Two sines an irrational ratio apart never line up
    /// again, so the sway wanders — a little further this time, a little
    /// sooner the next — which is the whole difference between a man
    /// shifting his weight and a metronome. Bounded by one, so every
    /// amplitude that used to scale a plain sine scales this unchanged.
    fn swaying(t: f32) -> f32 {
        0.72 * t.sin() + 0.28 * (t * 1.618).sin()
    }

    /// **How much of the run cycle's carriage he is taking at all** — 1 for
    /// a man running and 0 for a goalkeeper who is doing something with his
    /// hands.
    ///
    /// He straightens up for all four, and the load-bearing reason is that
    /// the arm angles are measured off an upright chest: leave the lean and
    /// the rock in and a ball drifts a couple of centimetres out of his
    /// gloves every stride.
    fn upright(gait: &Gait) -> f32 {
        (1.0 - gait.carry) * (1.0 - gait.dive) * (1.0 - Self::crouched(gait)) * (1.0 - gait.save)
    }

    /// How much of the trunk's forward lean the neck takes back out. Not all
    /// of it — a sprinter is looking a few metres in front of his own feet,
    /// not at the horizon.
    const HEAD_LEVEL: f32 = 0.75;

    /// **The shape of a stride**, −1 to +1: where this leg is fore and aft at
    /// this point in its own cycle.
    ///
    /// ⚠ **A sinusoid does not carry the ground.** A planted foot is
    /// stationary on the turf, so relative to a body travelling at `v` it
    /// travels at exactly `−v` for the whole of its stance — a straight
    /// line. A sinusoid does that at ONE INSTANT, mid-stance, which is the
    /// instant [`crate::players::actors::Actors::stride_of`] fits its amplitude
    /// to and the only instant `the_feet_carry_the_ground_he_covers` looks at.
    /// Either side of it the cosine falls away and then changes sign. Measured
    /// across every frame in which the boot is genuinely on the grass, the
    /// planted foot carried a **mean of 18–24% of the ground the body
    /// covered** at walking and jogging pace, and **−103% at the worst point
    /// of the stance** — travelling forward, at the body's own speed, while
    /// planted. `measure_stance` prints it.
    ///
    /// This is the same fault [`Joint::tread`] was written to take out of the
    /// side-step, still sitting in the forward run — which is **93% of the
    /// frames an outfielder moves in**.
    ///
    /// A walk and a run are different curves — [`Joint::walk_path`] and
    /// [`Joint::run_path`] — blended on [`Joint::loading`]. Both pass
    /// mid-stance at the rate [`Joint::stride_gain`] pays for.
    fn striding(gait: &Gait, leg: f32) -> f32 {
        let walk = Self::walk_path(leg);
        let running = Self::run_shaped(gait);
        if running <= 0.0 {
            return walk;
        }
        walk + (Self::run_path(leg, Self::footfall(gait)) - walk) * running
    }

    /// **The walk**: a sinusoid blended toward a rounded triangle, which
    /// keeps a constant rate through the long stance a walk has and eases
    /// the foot's reversal at each end.
    fn walk_path(leg: f32) -> f32 {
        let sine = leg.sin();
        let angle = sine.asin();
        let distance = FRAC_PI_2 - angle.abs();
        // Blending a sine with a triangle leaves the triangle's velocity
        // jump intact. Round only the reversals with a C2 cap; the linear
        // stance and its calibrated ground speed stay unchanged.
        const ROUND: f32 = 0.35;
        let triangle = if distance < ROUND {
            let t = distance / ROUND;
            let cap = t * t * (3.0 - 3.0 * t + t * t);
            sine.signum() * (1.0 - (2.0 / PI) * ROUND * cap)
        } else {
            angle * (2.0 / PI)
        };
        sine + (triangle - sine) * Self::WALK_SHAPE
    }
    const WALK_SHAPE: f32 = 0.55;
    /// …and the rate it passes mid-stance at, per unit of amplitude.
    const WALK_RATE: f32 = 1.0 - Self::WALK_SHAPE + Self::WALK_SHAPE * 2.0 / PI;

    /// **The run**: the foot sweeps back under him at exactly the turf's
    /// rate for the whole of a `contact`, decelerates off it behind him as
    /// the heel comes up, whips through, and reaches out ahead only as far
    /// as it is about to land — slowing back onto the turf's rate before it
    /// gets there.
    ///
    /// ⚠ **This is the difference between a run and the symmetric wave the
    /// walk uses.** A sinusoid's forward peak is as far ahead as its back
    /// peak is behind, and the leg has to be straight to get there, so the
    /// foot reached its furthest point 17 cm off the grass with the knee
    /// locked and then dragged back a third of a metre through the air to
    /// land — the goose-step every report about the run described — while
    /// the thigh sat at forty degrees for a third of the cycle waiting for
    /// it. A runner's swing is not symmetric: the foot lingers behind him
    /// with the knee folded, comes through late and fast, and is already
    /// moving backwards when it lands.
    ///
    /// In units of the swing amplitude, so the stance slope is exactly −1
    /// and [`Joint::stride_gain`] is 1 for a run. Four pieces, every join
    /// matching value, rate and acceleration: the stance line, a smoothstep
    /// corner off it, a raised-cosine pulse of rate through the swing whose
    /// area is the whole distance from the back peak to the front one, and
    /// a smoothstep corner back onto the line.
    fn run_path(leg: f32, fall: Footfall) -> f32 {
        let off = fall.behind - fall.leaving;
        let on = fall.planted + TAU - fall.ahead;
        let travel = fall.contact() + (off + on) * 0.5;
        let p = (leg - fall.planted).rem_euclid(TAU) + fall.planted;
        if p < fall.leaving {
            fall.touchdown() - (p - fall.planted)
        } else if p < fall.behind {
            let t = (p - fall.leaving) / off;
            -fall.lift_off() - off * (t - t * t * t + t * t * t * t * 0.5)
        } else if p < fall.ahead {
            // The rate through the swing is `t³(1−t)²`, which peaks three
            // fifths of the way along: the foot comes through late and
            // fast, and its position is that rate's integral — evaluated
            // from whichever end is nearer, because the polynomial cancels
            // to a few bits at the far one and the noise reads as a jolt.
            let t = (p - fall.behind) / (fall.ahead - fall.behind);
            let through = if t < 0.5 {
                t * t * t * t * (15.0 - 24.0 * t + 10.0 * t * t)
            } else {
                let u = 1.0 - t;
                1.0 - u * u * u * (20.0 - 45.0 * u + 36.0 * u * u - 10.0 * u * u * u)
            };
            -fall.lift_off() - off * 0.5 + travel * through
        } else {
            let t = (p - fall.ahead) / on;
            fall.touchdown() + on * 0.5 - on * (t * t * t - t * t * t * t * 0.5)
        }
    }

    /// **The timing of this stride's footfalls**: the ground one unit of
    /// the path covers is what turns the [`Joint::SWEEP`] and the
    /// [`Joint::LINGER`] into shares of the cycle, so the contact is a
    /// shorter share of a faster stride and the heel never goes further
    /// back than the leg reaches.
    fn footfall(gait: &Gait) -> Footfall {
        let amplitude = Self::HIP_SWING.0 + Self::HIP_SWING.1 * Self::stepping(gait);
        Footfall::of(Physique::LEG * amplitude.sin())
    }

    /// **Whether this leg is the planted one**, 0..1, and the nearest point
    /// of its contact: on for the contact [`Joint::run_path`] keeps the foot
    /// on the turf, and ramped in and out over [`Joint::SETTLE_RAMP`] either
    /// side so the body comes down onto the leg before it lands and lets go
    /// after it lifts. The ramps shrink when a slow stride's contact would
    /// otherwise let the two legs claim him at once.
    fn planted(gait: &Gait, leg: f32) -> (f32, f32) {
        let fall = Self::footfall(gait);
        let ramp = Self::SETTLE_RAMP.min((PI - fall.contact()) * 0.5).max(0.05);
        let x = leg.rem_euclid(TAU) - PI;
        if x < -fall.touchdown() {
            (
                Actors::ease((x + fall.touchdown() + ramp) / ramp),
                fall.planted,
            )
        } else if x > fall.lift_off() {
            (
                Actors::ease((fall.lift_off() + ramp - x) / ramp),
                fall.leaving,
            )
        } else {
            (1.0, PI + x)
        }
    }

    /// Steady periodic response of a damped angular spring driven by the
    /// stride: x'' + 2*zeta*w*x' + w*w*x = w*w*sin(cadence*t).
    /// Evaluating its gain and phase analytically keeps replay scrubbing and
    /// fast playback stable. Different periods let the elbow and wrist lag
    /// the shoulder instead of moving as one rigid lever. Damping prevents
    /// resonance; the period varies slightly with the player's carriage.
    fn arm_response(gait: &Gait, period: f32) -> (f32, f32) {
        let ratio = gait.cadence.max(0.0) * period * (1.0 + 0.08 * gait.signature) / TAU;
        let stiffness = 1.0 - ratio * ratio;
        let damping = 2.0 * 0.8 * ratio;
        (stiffness.hypot(damping).recip(), damping.atan2(stiffness))
    }

    /// During support the sole follows the turf, not the shin. Blend out
    /// before toe-off so the ankle can push and recover freely. This is a
    /// local ankle correction; saves and strikes still layer over it.
    fn ankle_pitch(gait: &Gait, leg: f32) -> f32 {
        let stepping = Self::stepping(gait);
        let middle = (Self::ANKLE_PLANTAR - Self::ANKLE_DORSI) * 0.5;
        let reach = (Self::ANKLE_PLANTAR + Self::ANKLE_DORSI) * 0.5;
        let free = (middle - reach * leg.sin() * gait.course.y) * stepping;
        // At speed the shin sweeps through the recovery arc quickly. Start
        // rolling the toes toward the turf earlier, retaining full support
        // over the same part of the stride and the slower walking roll.
        let roll = 0.55 + 0.35 * gait.run * gait.run;
        let support = Actors::ease(1.0 - (leg.cos() + 0.80) / roll)
            * Actors::ease(stepping / Self::STRIDE_SETTLE)
            * gait.course.y.max(0.0)
            * (1.0 - Self::crouched(gait))
            * (1.0 - gait.land)
            * (1.0 - gait.despair);
        if support <= 0.0 {
            return free;
        }
        let amplitude = Self::HIP_SWING.0 + Self::HIP_SWING.1 * stepping + gait.stance;
        let shin = (Self::swinging(gait, leg, amplitude) + Self::DRIVE_HIP * gait.driving())
            * gait.course.y
            + Self::tucking(gait, leg)
            + Self::CARRY_KNEE * gait.carrying;
        // A small heel-to-toe roll remains; cancel the much larger pitch
        // inherited from the knee so a loaded boot does not spear the turf.
        let planted = -shin - 0.12 * leg.sin();
        free + (planted - free) * support
    }

    /// **How far this knee is folded through the FORWARD stride**, in
    /// radians: the whole knee, which is two folds that happen at opposite
    /// ends of the cycle for opposite reasons.
    ///
    /// The **recovery** — the heel snapping up toward the seat as the leg
    /// comes through underneath him, deepest as the thigh passes vertical
    /// and all but straight again by the time it reaches out to land. And
    /// the **loading** — the stance knee giving under his weight as the
    /// body comes over the planted foot, deepest at mid-stance and gone by
    /// toe-off. See [`Joint::tucked`] and [`Joint::loaded`].
    ///
    /// Its own function because [`Limb::Hip`] has to solve against exactly
    /// this angle: a folded leg does not reach as far forward as a straight
    /// one, so the hip that puts a straight foot on the mark puts a bent one
    /// somewhere else. See the two-link solve there.
    fn tucking(gait: &Gait, leg: f32) -> f32 {
        Self::tucked(gait, leg) + Self::loaded(gait, leg)
    }

    /// The same expression at no stride is the knee a man STANDING there
    /// holds. [`Joint::swinging`] needs both and they have to be one function.
    ///
    /// A walk folds the knee in a narrow cubed-cosine bump that peaks as
    /// the leg passes under him and is gone by the time it reaches out. A
    /// run is a different shape and is blended in on [`Joint::loading`]:
    /// the fold comes up fast off the lift-off, peaks with the heel behind
    /// him — where [`Joint::run_path`] still has the foot — and unfolds
    /// SLOWLY, so the knee is still forty degrees bent at the front of the
    /// swing and twenty as the foot lands. That, and the [`Joint::KNEE_RUN`]
    /// it never straightens past, is what keeps the leg out of the locked
    /// kick a symmetric fold gave it. The two halves are different widths,
    /// which costs a continuous acceleration at the peak and nothing else.
    fn tucked(gait: &Gait, leg: f32) -> f32 {
        let stepping = Self::stepping(gait);
        let loading = Self::loading(gait);
        let recovery = leg - Self::TUCK_LEAD;
        let warped = recovery - 0.22 * stepping * (1.0 - recovery.cos());
        let walk = (0.5 + 0.5 * warped.cos()).powi(3);
        let fold = if loading <= 0.0 {
            walk
        } else {
            // Timed off the foot path itself: the fold starts as the foot
            // lifts, peaks [`Joint::TUCK_AT`] of the way through the whip,
            // and is gone as the foot lands — so the two cannot disagree
            // about where in the cycle the leg is.
            let fall = Self::footfall(gait);
            let peak = fall.behind + Self::TUCK_AT * (fall.ahead - fall.behind);
            let x = (leg - peak + PI).rem_euclid(TAU) - PI;
            let run = if x < 0.0 {
                let u = (-x / (peak - fall.leaving)).min(1.0);
                0.5 + 0.5 * (PI * u).cos()
            } else {
                let u = (x / (fall.planted + TAU - peak)).min(1.0);
                0.5 + 0.5 * (PI * u).cos()
            };
            walk + (run - walk) * loading
        };
        let flex = Self::KNEE_FLEX.1 + (Self::KNEE_FLEX.2 - Self::KNEE_FLEX.1) * loading;
        Self::KNEE_REST
            + Self::KNEE_RUN * loading
            + (Self::KNEE_FLEX.0 + flex * stepping.min(Self::RECOVERY_MAX))
                * (1.0 + Self::KNEE_JITTER * gait.jitter.y)
                * fold
    }
    /// Where in the cycle a WALKING fold is deepest, and how soft a knee is
    /// with no stride in it at all.
    const TUCK_LEAD: f32 = -0.2;
    const KNEE_REST: f32 = 0.07;
    /// **How far the stance knee gives under him**, in radians at this
    /// point in the leg's cycle.
    ///
    /// The rig never bent a knee that was carrying weight. The stance leg
    /// went through mid-stance dead straight and vertical, the body rode
    /// over it at a fixed height, and both of those are the walk — where the
    /// centre of mass genuinely does vault over a straight leg. A RUN is the
    /// other thing: the knee flexes some forty degrees as the body comes
    /// down onto the planted foot and drives back out of it, and the body is
    /// LOWEST at mid-stance, not highest. Measured across the recording an
    /// outfielder spends 78% of his frames above three metres a second, so
    /// the gait this rig drew for nearly every player nearly all the time
    /// was the wrong one of the two.
    ///
    /// Peaks at mid-stance (`leg = π`), a quarter of it still in the knee at
    /// touchdown and at toe-off, and nothing at all through the swing, where
    /// [`Joint::tucked`] has the knee. Scaled by [`Joint::loading`], which is
    /// what turns a walk into a run.
    ///
    /// The height it costs him is paid for exactly, off the geometry, in
    /// [`Joint::sink`] — a bent knee is a shorter leg, and a shorter leg with
    /// the hips left where they were is a foot in the air.
    fn loaded(gait: &Gait, leg: f32) -> f32 {
        let u = (leg.rem_euclid(TAU) - PI) / Self::LOAD_WIDTH;
        if u.abs() >= 1.0 {
            return 0.0;
        }
        Self::LOAD_KNEE * Self::loading(gait) * (1.0 - u * u).powi(2)
    }
    /// The give in the stance knee at mid-stance, on top of the run's
    /// standing bend — about forty degrees between them, at any pace a
    /// footballer runs at. A knee that is deeper at a sprint than at a jog is
    /// a myth; what changes with pace is the swing, not the stance.
    const LOAD_KNEE: f32 = 0.45;
    /// …and how far either side of mid-stance it reaches, in radians: a
    /// little wider than the contact, so it is nearly gone by the time the
    /// foot lifts.
    const LOAD_WIDTH: f32 = 0.70;

    /// **How much of a RUN this is, as against a walk**, 0..1.
    ///
    /// The one blend in the rig between the two gaits a human has. A walk
    /// keeps one foot on the ground and vaults over it; a run compresses
    /// over the planted leg and flies between steps. Nothing about the
    /// stride model changes across the transition — the feet carry the
    /// ground either way — but the knee under him and the height his hips
    /// ride at do, and this is what they blend on. Eased over
    /// [`Joint::LOADING`]: a stroll is a walk, a jog is a run.
    ///
    /// Gated on the FORWARD share of his course, because the whole of it is
    /// a claim about the sagittal cycle: a keeper shuffling across his line
    /// has no stance phase for a knee to load in, and the side-step draws
    /// its own knee ([`Joint::shuffle_knee`]) and pays for its own height
    /// ([`Joint::rise`]).
    fn loading(gait: &Gait) -> f32 {
        Actors::ease((gait.run - Self::LOADING.0) / (Self::LOADING.1 - Self::LOADING.0))
            * gait.course.y.max(0.0)
    }

    /// **How much of a run the path his feet take is**, forward or back: the
    /// loading rule on the whole of his course along his own line, because a
    /// backpedal at a jog is run on its feet — the long stance carrying the
    /// ground, the quick recovery — where it used to be a walk at any pace.
    ///
    /// ⚠ **The path only.** The knee that loads, the recovery's tuck and the
    /// flight are a forward run's: mirrored behind him with the hip, and not
    /// with the knee, they sank a man backpedalling at three metres a second
    /// a quarter of a metre into a crouch.
    fn run_shaped(gait: &Gait) -> f32 {
        Actors::ease((gait.run - Self::LOADING.0) / (Self::LOADING.1 - Self::LOADING.0))
            * gait.course.y.abs()
    }
    /// The walk-to-run transition, in shares of a sprint: a walk below the
    /// first, a run above the second. 1.1 and 3.0 m/s.
    const LOADING: (f32, f32) = (0.18, 0.50);

    /// **How far the hips come down onto the planted leg**, in metres, and
    /// how much of the cycle he is in flight, 0..1.
    ///
    /// Nothing in this rig used to work out how long the stance leg was and
    /// settle the body onto it: the hips rode at one height and the foot was
    /// on the grass only where a leg swung straight under them reached it —
    /// a fifth of the cycle, with the rest spent pattering in the air. This
    /// is that settle, exact at every point of the contact, worked off the
    /// same hip, knee and ankle the leg is drawn with rather than tuned as a
    /// number: the leg's vertical reach against a straight standing one is
    /// the drop, and whichever leg [`Joint::planted`] says is down is the
    /// one he is settled onto. Between them he is lifted, by
    /// [`Joint::FLIGHT_LIFT`], off the ground neither foot is touching.
    fn settle(gait: &Gait) -> (f32, f32) {
        let mut drop = 0.0;
        let mut planted = 0.0;
        for leg in [gait.phase, gait.phase + PI] {
            // Through the ramps the drop is the one the leg needs at the
            // edge of its contact, faded — not the one it needs where it is,
            // which grows as the knee folds and pulled him DOWN as the foot
            // lifted. The foot itself lands on the ramp exactly the same.
            let (weight, at) = Self::planted(gait, leg);
            if weight <= 0.0 {
                continue;
            }
            planted += weight;
            drop += weight * Self::shortfall(gait, at);
        }
        (drop, (1.0 - planted).max(0.0))
    }

    /// **How far this leg's sole falls short of the grass**, in metres, with
    /// the hips at their standing height: the vertical reach of a straight
    /// leg, less the reach of the hip, knee and ankle this gait puts under
    /// him — through the ankle's own forward offset ([`Physique::ANKLE`]),
    /// which a shin tilted back carries downward, and through the sole's
    /// drop under the roll of the boot.
    fn shortfall(gait: &Gait, leg: f32) -> f32 {
        let amplitude = Self::HIP_SWING.0 + Self::HIP_SWING.1 * Self::stepping(gait) + gait.stance;
        let thigh = (Self::swinging(gait, leg, amplitude) + Self::DRIVE_HIP * gait.driving())
            * gait.course.y;
        let shin = thigh + Self::tucking(gait, leg) + Self::CARRY_KNEE * gait.carrying;
        let sole = shin + Self::ankle_pitch(gait, leg);
        let reach = Self::THIGH_LINK * thigh.cos() - Physique::ANKLE.y * shin.cos()
            + Physique::ANKLE.z * shin.sin()
            + Physique::SOLE * sole.cos();
        let standing = Self::THIGH_LINK - Physique::ANKLE.y * Self::KNEE_REST.cos()
            + Physique::ANKLE.z * Self::KNEE_REST.sin()
            + Physique::SOLE * Self::KNEE_REST.cos();
        (standing - reach).max(0.0)
    }

    /// **What the stagger costs him in height**, in metres: a straight leg
    /// swung `θ` off vertical reaches `L·cos θ` down, so two feet planted
    /// fore and aft of the hips are two feet off the grass unless the hips
    /// come down to meet them. Only the stance's own share — the resting
    /// swing under it is the reference every standing pose is measured
    /// against, and it is left exactly where it was.
    fn stagger_drop(gait: &Gait) -> f32 {
        if gait.stance <= 0.0 {
            return 0.0;
        }
        let reach = |amplitude: f32| {
            (amplitude.sin() * Self::stride_gain(gait) * Self::striding(gait, gait.phase))
                .clamp(-0.95, 0.95)
        };
        let lift = |along: f32| Physique::LEG * (1.0 - (1.0 - along * along).sqrt());
        lift(reach(Self::HIP_SWING.0 + gait.stance)) - lift(reach(Self::HIP_SWING.0))
    }

    /// **The two links of a leg**: hip to knee, and knee to the sole of the
    /// boot.
    ///
    /// The second carries the shin, the ankle's own drop and the boot,
    /// because as far as a stride is concerned they are one rigid piece
    /// hanging off the knee — and the pair sum to [`Physique::LEG`], which
    /// is what the stride model turns ground into an angle against.
    const THIGH_LINK: f32 = Physique::THIGH;
    const SHIN_LINK: f32 = Physique::LEG - Physique::THIGH;

    /// …and what that costs in amplitude.
    ///
    /// The amplitude is fitted so the foot's speed at mid-stance equals the
    /// body's, and a triangle's slope there is `2/π` of a sinusoid's — so
    /// the same excursion carries less ground and the swing has to be that
    /// much bigger. Exactly the bookkeeping [`Joint::TREAD_GAIN`] does for
    /// the lateral gait, and for the same reason.
    ///
    /// Blended exactly as [`Joint::striding`] blends the two paths, so the
    /// planted foot passes mid-stance at the body's speed at every point of
    /// the walk-to-run transition. The run's own rate there is 1.
    fn stride_gain(gait: &Gait) -> f32 {
        let running = Self::run_shaped(gait);
        1.0 / (Self::WALK_RATE + (1.0 - Self::WALK_RATE) * running)
    }

    /// **The hip angle that puts the FOOT where the stride wants it**, given
    /// the knee it is going to be drawn with.
    ///
    /// ⚠ **The knee moves the foot fore and aft, and the hip never knew.**
    /// A leg folded 57° sits its foot thirty degrees BEHIND the line of its
    /// own thigh, and the fold moves through the cycle — so a hip angle
    /// worked out as though the leg were a straight stick puts the foot
    /// somewhere different at every phase, and the difference is the knee
    /// fighting the hip. Measured, that is why the planted foot still skated
    /// through its touchdown after [`Joint::striding`] had made the intended
    /// profile right: the foot reached grass level while the swing was still
    /// carrying it forward, because it was not where the stride thought.
    ///
    /// Two links, closed form, no iteration. With the thigh `h` off vertical
    /// and the knee folded by `k`, the foot's offset is
    /// `T·sin h + S·sin(h + k)`, which is `R·sin(h + φ)` for
    /// `R = |T + S·e^{ik}|` and `φ = arg(T + S·e^{ik})` — the leg's effective
    /// length and the angle its foot sits off the thigh. So the hip is
    /// `asin(want / R) − φ`, and at `k = 0` it collapses to exactly the
    /// straight-stick expression this replaces.
    fn swinging(gait: &Gait, leg: f32, amplitude: f32) -> f32 {
        let want = amplitude.sin() * Self::stride_gain(gait) * Self::striding(gait, leg);
        let knee = Self::tucking(gait, leg);
        let along = Self::THIGH_LINK + Self::SHIN_LINK * knee.cos();
        let out = Self::SHIN_LINK * knee.sin();
        // In units of a whole leg, because `want` is: `amplitude` is an angle
        // at the hip of a straight one.
        let reach = along.hypot(out) / Physique::LEG;
        // ⚠ **Faded in with the STRIDE, because at rest there is nothing to
        // correct and the standing pose is the reference every other test
        // measures against.** This rig stands its players with the knees
        // softly bent, so the solve's honest answer for a still figure is to
        // bring the thigh 7° forward and put the foot under the hip — which
        // is geometrically right, moves every standing man in the squad, and
        // took `a_save_keeps_his_boots_on_the_grass` with it. `stepping` is
        // 0.31 by a slow walk, so the correction is at full strength
        // everywhere it does any work.
        let settled = Actors::ease(Self::stepping(gait) / Self::STRIDE_SETTLE);
        (-want / reach).clamp(-0.95, 0.95).asin() - out.atan2(along) * settled
    }
    /// How much of a stride it takes for the two-link solve to be worth
    /// making. Below this he is standing about, not striding.
    const STRIDE_SETTLE: f32 = 0.15;

    /// **A step taken to put a foot back under him**: how far forward the
    /// thigh comes and how far the knee folds at the top of it, in radians —
    /// the foot clears the grass by about seven centimetres.
    const STEP_HIP: f32 = -0.35;
    const STEP_KNEE: f32 = 0.8;

    /// **How far the shoulder swings**, in radians.
    ///
    /// Its own curve rather than [`Joint::strides`], and the cube is the
    /// whole of the point: a walker's arms HANG and swing along with him,
    /// and a sprinter DRIVES his. Those are not one movement scaled, and a
    /// straight line drawn through both gets one end wrong — this rig got
    /// the top one wrong. Measured, the hand travelled **30 cm through a
    /// walk and 36 cm through a flat sprint** while the stride went from
    /// 52 cm to 109 and the foot lift from 9 cm to 48: a squad whose arms
    /// did a brisk walk at every speed, which is most of why a sprint read
    /// as a walk played fast. See [`Joint::ELBOW_DRIVE`], which is the
    /// other half of the same picture.
    fn arming(gait: &Gait) -> f32 {
        let driven = Self::cycling(gait) * gait.spring;
        Self::ARM_SWING.0 + Self::ARM_SWING.1 * driven + Self::ARM_DRIVE * driven * driven * driven
    }

    /// **How much of a locomotion cycle his body is drawing**, 0 standing
    /// and 1 flat out — whichever way he happens to be going.
    ///
    /// ⚠ **Every amplitude above the waist used to come off `run`, and
    /// `run` is `speed / SPRINT`: a claim about a sprint.** Measured over
    /// real recordings a goalkeeper spends nine tenths of his moving time
    /// under 1.5 m/s, where `run` is 0.08–0.17 — so while his boots swept
    /// 30 cm his gloves travelled 8 cm and his chest turned four degrees,
    /// against the 7.5 cm and 1.5° of a man standing still breathing. A
    /// trunk and two arms carried rigid on top of two working legs is most
    /// of what reads as an impaired gait, and it is why every report about
    /// this rig has been about the one man who does his moving at a walk.
    ///
    /// This is the fourth time in this crate a signal quoted as a share of a
    /// forward sprint has turned out to be nearly zero for the gait a
    /// goalkeeper actually uses — see [`Gait::carry_ground`], which is
    /// exactly this repair made to the legs, and the `course.y` traps in
    /// [`Joint::stepping`]. **The legs already know how big a step they are
    /// taking.** This is that step, as a share of the full run cycle, and
    /// the body above them takes its size from it.
    ///
    /// Floored by the run itself so that nothing at the top of the range
    /// moves: at a sprint the tuned cycle wins, exactly as it does in
    /// `stepping`. What changes is the bottom, and it changes for all
    /// twenty-two — a walking centre-half swings his arms too.
    fn cycling(gait: &Gait) -> f32 {
        let carried = (gait.carry_ground / (Self::HIP_SWING.0 + Self::HIP_SWING.1)).clamp(0.0, 1.0);
        carried
            .max(gait.run)
            // …and a side-step, whose stride is deliberately a third of a
            // forward one and whose body works just as hard. Without this
            // the whole lateral gait inherits a zero from a term nobody
            // thought about, which is the shape of every one of the four.
            .max(Self::sidling(gait) * Self::LATERAL_BODY)
    }
    /// How much of a run cycle a body draws through a side-step. Short quick
    /// steps move a trunk and a pair of arms as much as long slow ones.
    const LATERAL_BODY: f32 = 0.45;

    /// **How much of the run cycle his legs are actually drawing** — the
    /// effort he is putting in, or the ground he is covering, whichever is
    /// asking for more.
    ///
    /// The amplitude used to come off `run` alone (`speed / SPRINT`) while
    /// the PHASE came off ground covered, and the two disagree badly at the
    /// bottom of the range: at half a metre a second the cadence was right
    /// and the legs moved a third of the distance the body did. That gap is
    /// the reported "glides across the field without any obvious foot
    /// movement", and it is worst in the band a goalkeeper spends 87% of a
    /// match in. See [`Gait::carry_ground`].
    fn stepping(gait: &Gait) -> f32 {
        let ground = (gait.carry_ground - Self::HIP_SWING.0) / Self::HIP_SWING.1;
        // ⚠ The effort term is a claim about a FORWARD run, and only about
        // one: it is the tuned sprint, where the feet genuinely go back
        // faster than the ground because there is a flight phase to pay for
        // it. There is no flight phase in a side-step and none in a
        // backpedal, so out of the forward quadrant the ground is the whole
        // of the answer — otherwise a keeper shuffling at four metres a
        // second plants his feet a metre and a half apart.
        // ⚠ **…and it is a BONUS on the ground, not a claim of its own.**
        //
        // It used to be `run · spring` outright, and `max`ed against the
        // ground. That is an assertion about the amplitude in units of a
        // sprint cycle, and it does not know what a stride is: shorten
        // [`Actors::STRIDE`] and the ground demand falls while this does not,
        // so the legs go on swinging exactly as far as before and the whole
        // stride model is bypassed. Measured on the day the stride was
        // shortened, the boots still came 15% further apart than the ground
        // he was covering, at every pace above four metres a second.
        //
        // What a flight phase actually buys is a few per cent: his feet do go
        // back faster than the turf because for part of the cycle neither is
        // on it. So it is a percentage of the ground, and it cannot outrun
        // the thing it is compensating for.
        let flight = (gait.run * gait.spring * gait.course.y.max(0.0))
            .min(ground.clamp(0.0, 1.0) * (1.0 + Self::FLIGHT_BONUS));
        // ⚠ **And nothing at all for a side-step**, which is a claim about
        // the SAGITTAL cycle and is the whole of what this answers. Measured,
        // both terms above come out at 0.000 for a pure side-step at every
        // speed against 0.35 for the same speed forwards — and the obvious
        // repair, flooring it at some share of a run, is what put a running
        // knee into a gait that has no stride to fold it into. The flex here
        // reaches the knee through `tuck`, a curve keyed to where a leg is in
        // a STRIDE, so at 0.45 of a cycle the stance knee swung between 4°
        // and 53° every step: legs buckling under a man splayed across his
        // own base, which is exactly how it was reported. A side-step does
        // bend a knee, and it bends it by roughly a constant — see
        // [`Joint::SHUFFLE_KNEE`], which is where that lives now.
        flight.max(ground.clamp(0.0, 1.0))
    }

    /// How much of a running stride he is taking, given which way he is
    /// going. See [`Joint::SIDE_STEP`].
    pub fn shortening(course: Vec2) -> f32 {
        // Squared on the lateral axis, so it only really bites once he is
        // mostly travelling across himself. Linear, a man running diagonally
        // at a jog was being given a four-and-a-half-a-second cadence.
        (1.0 - (1.0 - Self::SIDE_STEP) * course.x * course.x
            - (1.0 - Self::BACK_STEP) * (-course.y).max(0.0))
        .clamp(Self::SIDE_STEP, 1.0)
    }

    /// How much of his travel is ACROSS his own body, 0..1 — the amount of
    /// the shuffle, without its direction.
    ///
    /// ⚠ **Not scaled by `run`.** A shuffle happens at a fifth of a sprint,
    /// so `speed / SPRINT` drew every side-step term at a fifth of its size:
    /// the pick-up came out at eight degrees of knee and **the feet never
    /// left the grass**, which was half of what made the first render read
    /// as a linkage. What a side-step's own terms scale with is how sideways
    /// he is going, not how fast — a man stepping across himself at a metre
    /// a second is fully stepping across himself.
    fn sidling(gait: &Gait) -> f32 {
        // …or turning on the spot, which is the one side-step a man takes
        // without going anywhere. See [`Gait::pivot`].
        (Self::afoot(gait) * gait.course.x.abs()).max(gait.pivot)
    }

    /// …and how much of it is BACKWARDS, which is the other half of the same
    /// decomposition.
    fn backing(gait: &Gait) -> f32 {
        Self::afoot(gait) * (-gait.course.y).max(0.0)
    }

    /// Whether he is going anywhere at all, 0..1 — the only thing the two
    /// above still need from his pace, and it saturates as soon as he is
    /// walking. `SIDLE_RAMP` of a sprint is 0.7 m/s.
    fn afoot(gait: &Gait) -> f32 {
        Actors::ease(gait.run / Self::SIDLE_RAMP)
    }
    const SIDLE_RAMP: f32 = 0.12;

    /// How far below his own chest the save is, 0..1. A ball at his boots
    /// takes his whole body down with it; one at head height takes none of
    /// it, which is why the stoop cannot simply ride the save itself.
    fn stooping(gait: &Gait) -> f32 {
        (-gait.save_aim.y).clamp(0.0, 1.0)
    }

    /// …and how far ABOVE it, 0..1 — the other half of the same axis, and
    /// the half that had nothing hanging off it. See [`Joint::SAVE_RISE_HIP`].
    ///
    /// Carries the save itself, unlike `stooping`, because it is read
    /// outside the save's own hold: the height he gains is a real one and is
    /// paid for at the hips, where there is no `save` weight to inherit.
    fn reaching(gait: &Gait) -> f32 {
        Self::rooted(gait) * gait.save_aim.y.clamp(0.0, 1.0)
    }

    /// **The save as far as his LEGS are concerned**, 0..1 — the crouch, the
    /// stoop and the rise onto his toes, which are things a man does with
    /// his feet planted.
    ///
    /// The whole save used to reach the legs at `gait.save`, and the hip and
    /// the knee take it through [`Joint::held`], which slerps them onto a
    /// fixed angle at whatever weight it is given — the same fault
    /// [`Joint::crouched`] documents for the set, one layer up. Measured off
    /// a recording, of the frames on which a keeper on his feet has a
    /// struck ball inside his reach, **98% have him travelling faster than
    /// 1.5 m/s, at a median of 5.5–6.7 m/s**: the engine steps him to the
    /// ball, and for the three tenths of a second the reach takes to open
    /// he was slid across his goal with his legs held still — at exactly
    /// the moment everybody is watching, which is the report: *"he moves
    /// around the penalty area without moving his legs"*.
    ///
    /// The arms and the trunk keep the whole save: a keeper stepping to a
    /// ball still puts his hands where it is and bends to it. Only the
    /// stance stays with the man who is standing still to make it.
    fn rooted(gait: &Gait) -> f32 {
        gait.save * (1.0 - Self::afoot(gait))
    }

    /// **How much of the bank into a turn his pace earns him**, 0..1.
    ///
    /// A lean into a turn is centripetal — `v·ω` against gravity — and at
    /// no speed there is none. The bank was scaled by the turn rate alone,
    /// and the rate a STANDING man can turn at is the highest in the rig
    /// ([`Actors::PIVOT_RATE`] at rest is 7 rad/s, four times a
    /// sprinter's), so a goalkeeper standing on his line following a ball
    /// across his box banked seventeen degrees like a motorbike. Nobody
    /// leans into a turn he is making on the spot.
    fn banking(gait: &Gait) -> f32 {
        Actors::ease(gait.run * Actors::SPRINT / Self::BANK_PACE)
    }
    /// …and the pace, in metres a second, at which the whole bank is his.
    const BANK_PACE: f32 = 1.5;

    /// **Which way he is going, in the frame his CHEST is in** — the course
    /// with the opening of the legs taken back out of it.
    ///
    /// [`Gait::course`] is deliberately in the frame of his LEGS, because
    /// that is what every lateral term of the gait wants. The trunk's lean
    /// into an acceleration is the one thing above the waist that wants the
    /// direction of travel, and it wants it against the chest it tilts. The
    /// inverse of [`crate::players::actors::Actors::underfoot`].
    fn course_of_chest(gait: &Gait) -> Vec2 {
        let (sin, cos) = gait.open.sin_cos();
        Vec2::new(
            gait.course.x * cos + gait.course.y * sin,
            gait.course.y * cos - gait.course.x * sin,
        )
    }

    /// **How far his RIGHT leg is abducted through a side-step**, at this
    /// point in the cycle: the base he has planted, plus the step itself.
    ///
    /// The left leg is at exactly the opposite angle — the two are half a
    /// cycle apart, so as one foot slides back under him the other swings on
    /// ahead — which means one number describes the splay of both, and the
    /// height it costs can be paid for exactly rather than averaged over.
    /// **Where one foot is in its own step, and whether it is carrying him.**
    ///
    /// `.0` is −1..1: the foot's offset as a share of the step. It runs
    /// LINEARLY back across the stance, because a planted foot is stationary
    /// on the turf and therefore travels at exactly `−v` relative to a body
    /// moving at `v` — not at the varying rate of a sinusoid, which is
    /// stationary for one instant and skating either side of it. Then it
    /// sweeps forward across the swing, eased at both ends so the foot
    /// gathers and places rather than snapping.
    ///
    /// `.1` is 0..1 over the swing and zero through the stance: whether this
    /// is the foot that is off the ground.
    ///
    /// This is what makes the two legs stop being mirrors of each other. The
    /// stance is longer than the swing (see [`Joint::SHUFFLE_DUTY`]), so at
    /// any instant one foot is planted and drifting slowly while the other
    /// is up and travelling fast — which is what taking a step is, and what
    /// a pair of legs moving in perfect antisymmetry is not.
    fn tread(leg: f32) -> (f32, f32) {
        // Phase 0 of a foot's own cycle is the moment it is planted furthest
        // in the direction of travel, which is a quarter cycle ahead of the
        // sine the rest of the rig runs on.
        let step = ((leg - FRAC_PI_2) / TAU).rem_euclid(1.0);
        if step < Self::SHUFFLE_DUTY {
            (1.0 - 2.0 * step / Self::SHUFFLE_DUTY, 0.0)
        } else {
            let over = (step - Self::SHUFFLE_DUTY) / (1.0 - Self::SHUFFLE_DUTY);
            (-1.0 + 2.0 * Actors::ease(over), (over * PI).sin())
        }
    }

    /// How far his weight has shifted toward his right foot, −1..1: he is
    /// over whichever one is not in the air.
    ///
    /// The terms that belong to the BODY rather than to one leg come off
    /// this — the pelvis lists over the foot carrying him, the chest rides
    /// with it, the arms answer it. Without them the trunk holds a single
    /// pose for the whole cycle while the legs work underneath it, which is
    /// a mechanism with a body bolted on top and is exactly what rendered.
    fn carried(gait: &Gait) -> f32 {
        Self::tread(gait.phase + PI).1 - Self::tread(gait.phase).1
    }

    /// How far one leg is abducted, in radians: the base he has planted plus
    /// where that foot is in its own step.
    ///
    /// ⚠ **Solved from the foot's POSITION, not written as an angle.** The
    /// tread is linear because a planted foot travels at a constant rate,
    /// and `L·sin θ` is not linear in `θ` — writing the tread straight into
    /// the angle compressed the far end of every step by a fifth and put the
    /// slip back that the whole thing exists to remove.
    fn abduct(gait: &Gait, side: f32) -> f32 {
        let leg = if side < 0.0 {
            gait.phase + PI
        } else {
            gait.phase
        };
        let across = side * Self::SHUFFLE_STANCE * Self::side_step(gait) * gait.course.x.abs()
            + Self::side_step(gait) * gait.course.x * Self::tread(leg).0;
        // ⚠ Against the leg he is standing ON, not against a straight one:
        // the knee works through a side-step (see [`Joint::shuffle_knee`])
        // and `L·sin θ` only places the foot if `L` is the length that is
        // actually under him.
        (Self::reachable(across) / Self::folded(gait, side))
            .clamp(-0.95, 0.95)
            .asin()
    }

    /// **How far out to the side a foot will actually be planted**, in
    /// metres from the centreline.
    ///
    /// The backstop, and the one number in the lateral gait that is not derived
    /// from anything. Everything above it solves the side-step from the ground
    /// the body covers, which is right and is what stops a shuffle skating —
    /// but it is an equation, and an equation handed an impossible demand
    /// returns an impossible answer. The demand really is made: measured over a
    /// recording, 4.5% of the frames an outfielder is running in have him more
    /// than 100° off his own facing, because
    /// [`crate::players::actors::Actors::PIVOT_RATE`] will not let his heading
    /// come round any faster than a body can turn. Solved honestly, a man
    /// reversing at six and a half metres a second was drawn with his boots
    /// 1.88 m apart and his crown 69 cm below standing.
    ///
    /// [`crate::players::body::Gait::open`] is what removes nearly all of that,
    /// by turning his legs onto the run so there is no side-step left to solve.
    /// This is what catches the rest. A step his legs cannot reach is not a
    /// step, and what gives is the step rather than the man.
    const SIDE_PLANT: f32 = 0.45;

    /// …applied as a soft saturation rather than a clamp.
    ///
    /// Exact to within a percent below three-quarters of the reach, so every
    /// step a footballer really takes is still carried honestly by the foot
    /// that is on the grass — that property is the whole of `Joint::tread`
    /// and is what a clamp would have quietly broken at ordinary speeds.
    /// Above it the curve flattens onto the limit and stays there however
    /// impossible the demand gets.
    fn reachable(across: f32) -> f32 {
        across / (1.0 + (across / Self::SIDE_PLANT).powi(4)).powf(0.25)
    }

    /// How far one foot travels across him in a step, in metres — half of
    /// it either side of the base. The base is sized off this and off how
    /// sideways he is going, not off how hard he is working: it is there to
    /// keep his feet from crossing, and what they have to clear is each
    /// other.
    fn side_step(gait: &Gait) -> f32 {
        // ⚠ The GROUND demand alone, not `stepping`. That one folds in the
        // forward run's flight allowance, which is a claim about a sprint —
        // feet outrunning the turf because there is a moment when neither is
        // on it — and a side-step has no flight phase to pay for it. Left in,
        // a diagonal jog drew a lateral step half again too big.
        Physique::LEG * gait.carry_ground.sin() * Self::TREAD_GAIN
    }

    /// **How hard this leg is pushing**, −1 taking his weight to +1 sending
    /// it back the other way, and 0 for a foot that is off the grass.
    ///
    /// A side-step is one leg receiving and the other driving, and the knee
    /// is where both of them happen: it folds to take the landing and
    /// extends through the push. [`Joint::SHUFFLE_KNEE`] held it at a
    /// constant — which was the right repair at the time, because the thing
    /// it replaced was a RUN's knee curve keyed to a stride a side-step does
    /// not have — but a constant is a strut, and a pair of struts swinging
    /// from the hips is what the render showed: straight splayed legs in a
    /// gait that is almost entirely legs.
    ///
    /// Only the planted foot pushes. Through the stance [`Joint::tread`]
    /// runs LINEARLY from +1, planted out ahead of his travel, to −1, behind
    /// him at the end of the push — so it already is how far through the
    /// push he is, and nothing new has to be integrated to know it.
    fn driving(leg: f32) -> f32 {
        let (tread, lift) = Self::tread(leg);
        -tread * (1.0 - lift.clamp(0.0, 1.0))
    }

    /// **How far this knee is bent through a side-step**, in radians: the
    /// soft carriage, the pick-up on the swing, and the push.
    ///
    /// One function because four things need the same answer and they
    /// cannot be allowed to disagree — the knee itself, the height the bend
    /// costs ([`Joint::rise`]), the hip it lists
    /// ([`Posture::list`]) and the leg length [`Joint::abduct`] solves the
    /// splay against. A knee written into the pose and forgotten by the
    /// other three puts a foot through the turf, which is the fault every
    /// one of those exists to prevent.
    /// ⚠ **The stance bend only — the swing leg's PICK-UP is not in here,
    /// and must not be.** Everything that reads this is levelling him
    /// against the GROUND, and a foot in the air is not on the ground: fold
    /// its knee into `leg_reach` and `Posture::list` drops that hip to go and
    /// find turf it is deliberately clear of, which cancels most of the lift
    /// (measured: the swing foot came up 4.1 cm instead of 6.5). The pick-up
    /// is added at the knee itself, where it belongs.
    fn shuffle_knee(gait: &Gait, side: f32) -> f32 {
        let leg = if side < 0.0 {
            gait.phase + PI
        } else {
            gait.phase
        };
        Self::sidling(gait) * Self::SHUFFLE_KNEE * (1.0 - Self::SHUFFLE_PUSH * Self::driving(leg))
    }

    /// **How far below the hip one foot reaches**, in metres — the leg's own
    /// length, folded by its knee and tilted by its splay.
    ///
    /// The single place the lateral gait's geometry is worked out. It used
    /// to be two: `splay_drop` knew about the abduction and `shuffle_drop`
    /// about a knee that was the same constant for both legs, and the moment
    /// the two knees stopped being equal that split stopped being able to
    /// express the answer.
    fn leg_reach(gait: &Gait, side: f32) -> f32 {
        // Thigh and shin are the same length here, so the fold is isosceles
        // and the shortening is exact.
        Self::folded(gait, side) * Self::abduct(gait, side).cos()
    }

    /// …and the same leg before it is tilted, which is what
    /// [`Joint::abduct`] has to solve the splay against: `L·sin θ` is only
    /// the foot's offset if `L` is the leg he is actually standing on.
    fn folded(gait: &Gait, side: f32) -> f32 {
        Physique::LEG * (Self::shuffle_knee(gait, side) * 0.5).cos()
    }

    const SPINE_ABSORBS: f32 = 0.25;

    /// How far this leg is through the little step a set keeper takes on the
    /// spot, 0..1 — see [`Joint::TOES_RATE`]. Half a cycle apart, so one boot
    /// is always down.
    ///
    /// Not while he is reaching for something: the save is what the dance is
    /// FOR, and a keeper going down to a ball at his feet is no longer
    /// deciding which way to go.
    /// **How ready his arms are**, 0..1 — the set posture, elbows bent and
    /// gloves up in front, rather than hanging at his sides.
    ///
    /// [`Gait::set`] alone was not enough: it is gated on the ball being
    /// near his goal, so a keeper stepping across with play further out did
    /// it with his arms swinging by his sides. **Straight, still arms beside
    /// a working pair of legs is most of what reads as an impaired gait.** A
    /// man who is moving sideways on purpose has his hands up, and nobody
    /// else on this pitch travels sideways at all.
    fn armed(gait: &Gait) -> f32 {
        // ⚠ **…but not at a dead run.** [`Gait::set`] is the claim that the
        // ball is near his goal and it stays true while he covers ground —
        // which is right, and is why the legs stopped reading it — but a
        // keeper sprinting out to a through-ball with his forearms held up
        // in front of his chest is the same freeze one joint further up. The
        // band is [`Actors::SQUARE_UP`], where his shuffle ends and he is
        // genuinely running: one claim about one speed, and the same one his
        // hips already open on. A save has its own layer above this, so a
        // man arriving at the ball still puts his hands where it is.
        let running = Actors::ease(
            (gait.run * Actors::SPRINT - Actors::SQUARE_UP.0)
                / (Actors::SQUARE_UP.1 - Actors::SQUARE_UP.0),
        );
        gait.set
            .max(Self::sidling(gait) * Self::SIDLE_READY * gait.keeper)
            * (1.0 - running)
    }
    const SIDLE_READY: f32 = 0.60;

    /// Drive one knee during ascent; both feet come under the hips to land.
    fn jump_leg(gait: &Gait, side: f32) -> Vec2 {
        let drive = (side * gait.jump_foot + 1.0) * 0.5;
        let gather = Actors::ease(gait.jump_phase * 2.0);
        let extend = Actors::ease((gait.jump_phase - 0.5) * 2.0);
        let launch = Vec2::new(0.08 - 0.50 * drive, 0.25 + 0.50 * drive);
        let apex = Vec2::new(-0.12 - 0.72 * drive, 0.60 + 0.70 * drive);
        let landing = Vec2::new(-0.12, 0.24);
        Vec2::new(Self::JUMP_HIP, Self::JUMP_KNEE)
            .lerp(launch.lerp(apex, gather).lerp(landing, extend), gait.keeper)
    }

    /// **The set STANCE**, as against [`Gait::set`], which is the claim that
    /// the ball is near his goal.
    ///
    /// ⚠ **The two are not the same thing, and conflating them is what
    /// welded his legs on.** The hip and the knee take the set through
    /// [`Joint::held`], which SLERPS them onto a fixed angle at the weight
    /// it is given: a keeper who is 83% set has 17% of a stride left.
    /// Measured, a keeper walking at a metre a second with the ball inside
    /// his box swept his boot **0.9 cm** across a step he covered half a
    /// metre with — against 49.6 cm for the same walk with the set off. He
    /// was being slid across the grass with his legs held still, which is
    /// exactly the report: *"he moves without moving his legs"*. The old
    /// gate was `1 − speed/SPRINT`, which is 0.83 at a walk, and a keeper
    /// does nine tenths of his moving below a walk.
    ///
    /// A stance is something a man HOLDS. The instant he takes a step he is
    /// not in it any more — which is the gate [`Joint::on_his_toes`] has
    /// always had and the rest of the set should have had with it. What
    /// stays behind is his ARMS, which is [`Joint::armed`]: a keeper
    /// shuffling across his line has his gloves up and his legs working, and
    /// those are two different claims about him.
    fn crouched(gait: &Gait) -> f32 {
        gait.set * (1.0 - Self::afoot(gait))
    }

    /// **How closed his hands are**, 0 spread flat and 1 a fist.
    ///
    /// One number for all ten fingers, layered in the same order the arm
    /// poses above are and for the same reason: a hand belongs to whatever
    /// the man is doing, and the last thing he started doing wins. It is a
    /// scalar rather than a quaternion, so the layers are a lerp instead of
    /// a slerp — but it is the same list, and it has to stay in the same
    /// order as the list at [`Limb::Shoulder`] or a keeper will catch a ball
    /// with the hands he was reaching with.
    fn grip(gait: &Gait) -> f32 {
        let onto =
            |base: f32, value: f32, weight: f32| base + (value - base) * weight.clamp(0.0, 1.0);
        // Half curled standing, closing at a run — and a little different
        // per man, because two footballers do not carry their hands alike.
        let running = Self::HAND_REST
            + (Self::HAND_RUNNING - Self::HAND_REST) * gait.run
            + 0.07 * gait.signature;
        // Loose on his own head, or hanging.
        let slumped = onto(running, 0.36, gait.despair);
        // …curled over the crest of a hip, laid flat on a knee, open for a
        // clap. Each of them is a surface the hand is actually resting on,
        // and each wants a different one.
        let slumped = onto(slumped, Self::HAND_ON_HIP, gait.hands_on_hips);
        let slumped = onto(slumped, Self::HAND_FLAT, gait.doubled_over);
        let slumped = onto(slumped, Self::HAND_READY, gait.urging);
        let ready = onto(slumped, Self::HAND_READY, Self::armed(gait));
        // A catch cups slightly on impact; a parry remains open. Whether the
        // ball rebounds is not evidence that the goalkeeper punched it.
        let saving = onto(
            ready,
            Self::HAND_SAVING + 0.10 * gait.save_recoil * (1.0 - gait.parry),
            gait.save,
        );
        // Thrown out at full stretch — as open as they go, since the whole
        // object of the exercise is to be in two places at once.
        let out = onto(saving, Self::HAND_READY, gait.reach);
        // …and shut on a ball he has actually got, which beats both. This is
        // the layer the cradle is: [`Physique::CRADLE`] puts the ball in the
        // fork of his wrists and nothing until now closed a finger on it.
        let punched = onto(out, Self::HAND_FIST, gait.punch);
        let holding = onto(punched, Self::HAND_HOLDING, gait.carry.max(gait.claimed));
        onto(
            holding,
            Self::HAND_GRASSED,
            gait.grounded * (1.0 - gait.carry.max(gait.claimed)),
        )
        .clamp(0.0, 1.0)
    }

    /// **And how far apart he has FANNED them**, 0 at rest and 1 wide.
    ///
    /// Held apart from the grip because they are not two ends of one axis: a
    /// hand can be open and neutral (walking back to his line) or open and
    /// spread (a shot coming at him), and only the second is a goalkeeper
    /// doing something. A `max` rather than a layered lerp — every one of
    /// these is the same gesture arrived at from a different direction, and
    /// the widest of them is the one his hands are in.
    fn fan(gait: &Gait) -> f32 {
        Self::armed(gait)
            .max(gait.save)
            .max(gait.reach * (1.0 - gait.claimed))
            .clamp(0.0, 1.0)
            * (1.0 - gait.punch)
    }

    /// **How far apart his gloves are through a clap**, 1 wide and 0
    /// together.
    ///
    /// Rectified rather than a plain sinusoid: a clap is a quick close and a
    /// return, and a pair of hands that spends half the cycle travelling
    /// evenly back out is a man conducting. [`Self::CLAP_RATE`] is a whole
    /// number on purpose — `idle` wraps at a full turn, and a fractional
    /// multiple of it steps at the wrap.
    fn clap(gait: &Gait) -> f32 {
        1.0 - (gait.idle * Self::CLAP_RATE).sin().max(0.0)
    }

    /// **How far into the push off the floor he is**, 0 at both ends and 1
    /// in the middle. See [`Gait::kneeling`].
    fn kneeling(gait: &Gait) -> f32 {
        gait.kneeling()
    }

    fn on_his_toes(gait: &Gait, side: f32) -> f32 {
        // ⚠ And not while he is TAKING steps. The dance runs on the idle
        // clock and the stride runs on ground covered, so a keeper doing
        // both at once has two step rhythms in the same pair of legs — which
        // is not twice as alive, it is incoherent.
        //
        // …nor on the split-step, either half of it. In the air both feet
        // are off the grass together, and on the landing both are planted
        // under a crouch; one boot picking up through either is a third
        // rhythm on top of the two above.
        let alive = Self::crouched(gait) * (1.0 - gait.save) * (1.0 - gait.hop) * (1.0 - gait.land);
        if alive <= 1e-3 {
            return 0.0;
        }
        let offset = if side < 0.0 { PI } else { 0.0 };
        alive * (gait.idle * Self::TOES_RATE + offset).sin().max(0.0)
    }

    /// The angle a kicking joint holds at this point in the swing, from its
    /// three keys: top of the backswing, contact, end of the follow through.
    ///
    /// Piecewise rather than one curve because contact is not a smooth point —
    /// it is the instant a boot stops a moving ball, and the leg goes into it
    /// and out of it at quite different rates.
    fn through(keys: (f32, f32, f32), swing: f32) -> f32 {
        if swing < 0.0 {
            // Winding up: eased, so the leg gathers rather than snapping back.
            let back = Actors::ease(-swing);
            keys.1 + (keys.0 - keys.1) * back
        } else {
            keys.1 + (keys.2 - keys.1) * Actors::ease(swing)
        }
    }

    /// **A throw's three keys at `heft`**: the same sweep over the top,
    /// shortened at both ends toward the release by what a gentler one does
    /// not need — `least` of it at no heft, all of it at full. Never scaled
    /// toward his side, which for a sweep past half a turn is no pose at all.
    fn heaved(keys: (f32, f32, f32), heft: f32, least: f32) -> (f32, f32, f32) {
        let reach = least + (1.0 - least) * heft.clamp(0.0, 1.0);
        (
            keys.1 + (keys.0 - keys.1) * reach,
            keys.1,
            keys.1 + (keys.2 - keys.1) * reach,
        )
    }

    /// Fades a limb off the run cycle and onto the hold as a keeper gathers
    /// the ball. Short-circuited at zero because twenty-one players out of
    /// twenty-two are never holding anything, and a slerp per joint per frame
    /// for all of them is a cost with nothing to show for it. ⚠ Through the
    /// rest side and never the shortest arc, which picks its way round a pose
    /// half a turn off by which side of it the swing happens to be on — see
    /// [`Self::arc`].
    fn held(swinging: Quat, cradle: Quat, carry: f32) -> Quat {
        Self::arc(Quat::IDENTITY, swinging, cradle, carry)
    }

    /// **The same at the shoulder, whose middle is in front of him.** A
    /// shoulder reaches [`Self::SHOULDER_BACK`] behind a man and goes most of
    /// a turn up in front and over, so the pose a blend there has no way
    /// round is an arm straight out behind him, which nothing asks for. A
    /// throw cocked behind the ear is got to by lifting the ball up past the
    /// face; measured round the back, a throw picked up late carried it down
    /// past his hip on the way.
    fn lifted(swinging: Quat, pose: Quat, weight: f32) -> Quat {
        Self::arc(
            Quat::from_rotation_x(Self::SHOULDER_BACK - PI),
            swinging,
            pose,
            weight,
        )
    }

    /// Both ends put on the side of the double cover that `middle` is on,
    /// then slerped straight between with no shortest-arc flip: the ends are
    /// continuous in time as quaternions, so the blend is too. The flip made
    /// a keeper sprinting at a shot jump a radian at the shoulder as his
    /// swinging arm passed half a turn from the reach.
    fn arc(middle: Quat, from: Quat, to: Quat, weight: f32) -> Quat {
        if weight <= 1e-3 {
            return from;
        }
        let weight = weight.min(1.0);
        let sided = |rotation: Quat| {
            if rotation.dot(middle) < 0.0 {
                -rotation
            } else {
                rotation
            }
        };
        let (from, to) = (sided(from), sided(to));
        let cos = from.dot(to).clamp(-1.0, 1.0);
        if cos > 0.9995 {
            return (from * (1.0 - weight) + to * weight).normalize();
        }
        let angle = cos.acos();
        let sin = angle.sin();
        if sin < 1e-4 {
            return if weight < 0.5 { from } else { to };
        }
        from * (((1.0 - weight) * angle).sin() / sin) + to * ((weight * angle).sin() / sin)
    }
}

/// The whole figure, hung off the actor so it can leave the ground without
/// taking the actor's own marks with it.
///
/// Everything else in this rig moves a limb against a body that is standing on
/// the turf. A dive is the one thing that moves the body itself: the man goes
/// horizontal and airborne, and no arrangement of hips and knees expresses
/// that. Putting one node between the actor and the figure is what lets
/// [`crate::players::actors::Actors::animate`] topple and lift the lot in one
/// transform — while the contact shadow and the team ring, which stay
/// children of the actor, stay flat on the grass where they belong. A part of
/// one player worn in his own COMPLEXION: an ear, a forearm, a thigh.
/// Everything the shared skin ramp is picked for.
///
/// A marker rather than a lookup because these are repainted after the fact. A
/// real photograph of the man turns up while the match is running, and the tone
/// in it is the tone the rest of him should be — his neck has to be the
/// colour of his face. [`crate::players::portrait::Portraits::attach`] is what
/// asks.
#[derive(Component)]
pub struct Flesh {
    pub actor: Entity,
}

/// A part worn in his own complexion AND his club's cloth at once — a sleeved
/// arm, a thigh with the leg of the shorts on it. Merged meshes on the limb
/// sheet, where [`Flesh`] parts sit on a shared ramp entry.
///
/// Its own marker because the portrait repaint has to treat the two
/// differently: a bare forearm moves to the ramp entry nearest the
/// photograph, where one of these has to go back to the wardrobe for the
/// SAME strip's sheet in the new tone — which is why the strip rides along.
/// See [`crate::players::portrait::Portraits::attach`] and
/// [`crate::players::kit::Wardrobe::limb_sheet`].
#[derive(Component)]
pub struct DressedFlesh {
    pub actor: Entity,
    pub strip: usize,
}

/// …and the cap of hair over the top of his head, for the same reason and by
/// the same route. A cap sits over the photograph, so a black one on a blond
/// man is the single most visible way a real face can still come out wrong.
#[derive(Component)]
pub struct Thatch {
    pub actor: Entity,
}

/// **His name across the front of the shirt**, which he wears for the walk-out
/// and nothing else.
///
/// A real shirt carries a sponsor there and a real player's name only on his
/// back, so this is a line-up convention rather than a kit: the ceremony's pass
/// comes down the FRONT of the line at four metres, and the man it is on should
/// be named by the thing the camera is already looking at rather than by a
/// caption floating over his head. See
/// [`Lineup::wear_the_name`](crate::broadcast::lineup::Lineup::wear_the_name),
/// which is the only thing that ever shows it — the panel is spawned `Hidden`
/// and goes back to hidden when the ceremony hands the pitch over.
///
/// It is set as a PLATE rather than as bare lettering — a rounded rectangle in
/// the kit's print colour with the name knocked out of it in the shirt's, so a
/// row of eleven men in one strip reads as eleven name badges rather than as
/// eleven blue chests with something written on them. See
/// [`Textures::name_plate`](crate::art::textures::Textures::name_plate), which
/// is where the inversion lives, and [`BodyParts::NAME_FRONT_HEIGHT`] for the
/// panel it needs.
///
/// It costs one mesh entity and one material per player, and nothing at all
/// while it is off — which is all of the match bar the ceremony.
///
/// A bare marker, unlike [`Flesh`] and [`Thatch`] — those carry their owner
/// because a photograph arriving mid-match has to find one man's parts, and
/// this is only ever switched for the whole squad at once.
#[derive(Component)]
pub struct FrontPrint;

#[derive(Component)]
pub struct Carriage {
    /// The actor this figure belongs to; the dive is kept there.
    pub owner: Entity,
}

impl Carriage {
    /// Height of the point the body turns about, in metres — the hips.
    ///
    /// A diving keeper pivots around his middle: head one way, boots the
    /// other, weight staying over the spot the recording puts him on. Turning
    /// him about his feet instead would swing his whole body a metre sideways
    /// out of his own shadow.
    pub const PIVOT: f32 = Physique::HIP;

    /// And where those hips end up once he is all the way over, in metres.
    ///
    /// This is the number the dive was missing, and it is the difference
    /// between a save and a mannequin being spun on a pole. Rotating a body
    /// about a point fixed at [`Carriage::PIVOT`] means a keeper thrown flat
    /// is horizontal *at standing hip height*: shoulders at 1.2 m, boots
    /// half a metre in the air, and no part of him anywhere near the grass —
    /// for the whole 390–660 ms a recorded dive lasts, and then he lands
    /// still floating. A man lying on his side has his hips a hand's width
    /// off the turf, so the pivot has to travel down as the body goes over.
    ///
    /// Taken together with the recorded height this also gets the arc right
    /// for free. A big dive peaks at 0.5 m of recorded lift with the body
    /// most of the way over, so the hips land at `0.95 − 0.76·sin(tilt) + 0.5`
    /// ≈ 0.72 m — full stretch, most of a metre up, exactly the shape of the
    /// photograph — and the same expression walks him down to 0.19 m as the
    /// lift returns to zero, which is a keeper on the ground.
    ///
    /// ⚠ It is a HALF hip breadth, and it has to be measured as one. At 0.32
    /// — chosen while the body could only ever reach 79° and was propping its
    /// own head up on the residual 11° — a keeper lying on the turf floated a
    /// hand's width above it. The engine's `height` is the lift of the same
    /// hips (`MatchPlayer::leap` is documented in those terms), so this
    /// number is the one thing standing between a recorded 0 and the grass.
    const LYING: f32 = 0.19;

    /// **How far from upright this pair of angles leaves a figure**, as the
    /// SINE of the angle between its own up-axis and the world's.
    ///
    /// Off the composed rotation rather than off either Euler angle, so a dive
    /// that is half across the goal and half up the pitch settles as far as one
    /// that is all of either. Its own function because
    /// [`PlayerActor::lift`](crate::players::actors::PlayerActor) needs the
    /// same number to give the settle back as he gets up, and a formula written
    /// down in two places does not stay written down the same way.
    pub fn tilt(pitch: f32, roll: f32) -> f32 {
        let rotation = Quat::from_rotation_x(pitch) * Quat::from_rotation_z(roll);
        let upright = (rotation * Vec3::Y).y.clamp(-1.0, 1.0);
        (1.0 - upright * upright).max(0.0).sqrt()
    }

    /// …and how much of the drop that costs him, in metres: hips at
    /// [`Self::PIVOT`] standing and at [`Self::LYING`] flat out.
    pub const SETTLE: f32 = Self::PIVOT - Self::LYING;

    /// And where a man ON HIS KNEES carries those same hips, which is
    /// neither of the two.
    ///
    /// A thigh 20° off vertical ([`Joint::RISE_THIGH`]) puts the knee 0.43 m
    /// below the hips, and the knee is on the grass, so this is that plus
    /// the thickness of a leg. The settle cannot reach it from either end:
    /// at the angle a keeper kneels at it would have him a foot too low
    /// coming out of the sprawl and, once the recovery starts giving that
    /// back, a quarter of a metre too HIGH, with both boots hanging in
    /// mid-air. See [`PlayerActor::lift`](crate::players::actors::PlayerActor).
    pub const KNEELING: f32 = 0.50;

    /// The transform that tips a figure `pitch` radians over its toes and
    /// `roll` radians onto its side, `lift` metres off the turf, pivoting at
    /// the hips.
    ///
    /// Two axes because a keeper's dive mostly is not the poster one: across
    /// a recorded match, dives divide about evenly between those that travel
    /// further across the goal and those that travel further up the pitch —
    /// a man going down at a striker's feet rather than flying into a top
    /// corner. Roll alone drew every one of those side-on.
    ///
    /// A Bevy `Transform` is translate-rotate-scale, so the pivot cannot be
    /// expressed directly — it is folded into the translation instead, which
    /// is what the second term is: rotate about the origin, then put the hips
    /// back where they were.
    pub fn placed(pitch: f32, roll: f32, lift: f32) -> Transform {
        let rotation = Quat::from_rotation_x(pitch) * Quat::from_rotation_z(roll);
        let pivot = Vec3::Y * Self::PIVOT;
        let settle = Self::SETTLE * Self::tilt(pitch, roll);
        Transform::from_translation(pivot - rotation * pivot + Vec3::Y * (lift - settle))
            .with_rotation(rotation)
    }
}

struct Pose<'a> {
    gait: &'a Gait,
    posture: &'a Posture,
    leg: f32,
    standing: f32,
    weight: f32,
    leading: f32,
    trailing: f32,
    bracing: f32,
    grassed: f32,
    kicking: f32,
    throwing: f32,
    heading: f32,
    tossing: f32,
    trapping: f32,
    striking: f32,
    receiving: f32,
    on_head: f32,
    on_hips: f32,
    doubled: f32,
    limp: f32,
    urging: f32,
    pointing: f32,
}

/// Hangs one footballer's meshes off an actor entity.
pub struct Footballer;

impl Footballer {
    /// Builds the rig under `root`, which carries the player's position, facing
    /// and stride. Legs hang from the [`Carriage`] so the torso can lean without
    /// taking the feet with it; arms and head hang from the torso so that they
    /// do.
    pub fn assemble(
        commands: &mut Commands,
        root: Entity,
        parts: &BodyParts,
        outfit: &Outfit,
        keeper: bool,
    ) {
        let hips = Vec3::new(0.0, Physique::HIP, 0.0);
        let neck = Vec3::new(0.0, Physique::TORSO, 0.0);
        let elbow = Vec3::new(0.0, -Physique::UPPER_ARM, 0.0);
        let knee = Vec3::new(0.0, -Physique::THIGH, 0.0);
        let ankle = Physique::ANKLE;
        let wrist = Vec3::new(0.0, -Physique::FOREARM - Physique::WRIST_DROP, 0.0);

        let carriage = commands
            .spawn((
                Carriage { owner: root },
                Transform::default(),
                Visibility::default(),
            ))
            .id();
        commands.entity(root).add_child(carriage);

        commands.entity(carriage).with_children(|body| {
            let pelvis = body
                .spawn((
                    Joint::new(root, Limb::Pelvis, 0.0, hips),
                    Mesh3d(parts.pelvis.clone()),
                    Worn::on(root, outfit.profile, Part::Pelvis),
                    MeshMaterial3d(outfit.kit.clone()),
                    Transform::from_translation(hips),
                ))
                .id();
            Self::upper_body(body, root, parts, outfit, keeper, hips, neck, elbow, wrist);
            Self::legs(body, root, parts, outfit, pelvis, knee, ankle);
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn upper_body(
        body: &mut RelatedSpawnerCommands<ChildOf>,
        root: Entity,
        parts: &BodyParts,
        outfit: &Outfit,
        keeper: bool,
        hips: Vec3,
        neck: Vec3,
        elbow: Vec3,
        wrist: Vec3,
    ) {
        // The torso mesh carries its own collar now, so the kit sheet
        // answers for both — see [`BodyParts`], which is where the merge
        // and its arithmetic live.
        let mut shoulders = Vec::new();
        let mut chest = body.spawn((
            Joint::new(root, Limb::Torso, 0.0, hips),
            Mesh3d(
                parts
                    .worn(
                        if keeper { Part::TorsoLong } else { Part::Torso },
                        outfit.profile,
                    )
                    .clone(),
            ),
            Worn::on(
                root,
                outfit.profile,
                if keeper { Part::TorsoLong } else { Part::Torso },
            ),
            MeshMaterial3d(outfit.kit.clone()),
            Transform::from_translation(hips),
        ));
        let chest_id = chest.id();
        chest.with_children(|torso| {
            // Both panels lie ON the shirt rather than in front of it, so
            // they take the torso's own transform and nothing else — see
            // [`Sculptor::decal`].
            if let Some(number) = outfit.number.clone() {
                torso.spawn((
                    Mesh3d(parts.number.clone()),
                    Worn::on(root, outfit.profile, Part::Number),
                    MeshMaterial3d(number),
                    Transform::default(),
                ));
            }
            if let Some(name) = outfit.name.clone() {
                torso.spawn((
                    Mesh3d(parts.name.clone()),
                    Worn::on(root, outfit.profile, Part::Name),
                    MeshMaterial3d(name),
                    Transform::default(),
                ));
            }
            // …and the plate round the front, off for the whole match bar
            // the walk-out. Its own panel and its own material, because it
            // is the name INVERTED — see [`FrontPrint`].
            if let Some(plate) = outfit.name_front.clone() {
                torso.spawn((
                    FrontPrint,
                    Mesh3d(parts.name_front.clone()),
                    Worn::on(root, outfit.profile, Part::NameFront),
                    MeshMaterial3d(plate),
                    Transform::default(),
                    Visibility::Hidden,
                ));
            }
            torso
                .spawn((
                    Joint::new(root, Limb::Head, 0.0, neck),
                    Mesh3d(parts.worn(Part::Head, outfit.profile).clone()),
                    Worn::on(root, outfit.profile, Part::Head),
                    MeshMaterial3d(outfit.face.clone()),
                    Transform::from_translation(neck),
                ))
                .with_children(|head| {
                    if let Some(hair) = parts.hair[outfit.hair_style.index()].clone() {
                        head.spawn((
                            Mesh3d(hair),
                            Worn::on(root, outfit.profile, Part::Hair(outfit.hair_style.index())),
                            MeshMaterial3d(outfit.hair.clone()),
                            Thatch { actor: root },
                            Transform::default(),
                        ));
                    }
                });

            for side in [-1.0f32, 1.0] {
                shoulders.push(Self::arm(
                    torso, root, parts, outfit, keeper, side, elbow, wrist,
                ));
            }
        });
        chest.insert((
            SkinnedMesh {
                inverse_bindposes: parts.bindposes.clone(),
                joints: vec![chest_id, shoulders[0], shoulders[1]],
            },
            DynamicSkinnedMeshBounds,
        ));
    }

    #[allow(clippy::too_many_arguments)]
    fn arm(
        torso: &mut RelatedSpawnerCommands<ChildOf>,
        root: Entity,
        parts: &BodyParts,
        outfit: &Outfit,
        keeper: bool,
        side: f32,
        elbow: Vec3,
        wrist: Vec3,
    ) -> Entity {
        let shoulder = Vec3::new(side * Physique::SHOULDER_SPREAD, Physique::SHOULDER, 0.0);
        // The arm still drives the hand and forearm. The shirt
        // follows this same joint through its skin weights.
        torso
            .spawn((
                Joint::new(root, Limb::Shoulder, side, shoulder),
                Mesh3d(parts.worn(Part::UpperArm, outfit.profile).clone()),
                Worn::on(root, outfit.profile, Part::UpperArm),
                MeshMaterial3d(outfit.limb.clone()),
                DressedFlesh {
                    actor: root,
                    strip: outfit.strip,
                },
                Transform::from_translation(shoulder),
            ))
            .with_children(|arm| {
                Self::forearm(arm, root, parts, outfit, keeper, side, elbow, wrist);
            })
            .id()
    }

    #[allow(clippy::too_many_arguments)]
    fn forearm(
        arm: &mut RelatedSpawnerCommands<ChildOf>,
        root: Entity,
        parts: &BodyParts,
        outfit: &Outfit,
        keeper: bool,
        side: f32,
        elbow: Vec3,
        wrist: Vec3,
    ) {
        // The outfield forearm is bare skin and stays on the shared
        // complexion ramp; a keeper's carries the rest of his sleeve and the
        // cuff at the wrist, merged like the arm above it.
        let mut lower = arm.spawn((
            Joint::new(root, Limb::Elbow, side, elbow),
            Mesh3d(
                parts
                    .worn(
                        if keeper {
                            Part::ForearmSleeved
                        } else {
                            Part::Forearm
                        },
                        outfit.profile,
                    )
                    .clone(),
            ),
            Worn::on(
                root,
                outfit.profile,
                if keeper {
                    Part::ForearmSleeved
                } else {
                    Part::Forearm
                },
            ),
            Transform::from_translation(elbow),
        ));
        if keeper {
            lower.insert((
                MeshMaterial3d(outfit.limb.clone()),
                DressedFlesh {
                    actor: root,
                    strip: outfit.strip,
                },
            ));
        } else {
            lower.insert((MeshMaterial3d(outfit.skin.clone()), Flesh { actor: root }));
        }
        lower.with_children(|forearm| {
            Self::hand(forearm, root, parts, outfit, keeper, side, wrist);
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn hand(
        forearm: &mut RelatedSpawnerCommands<ChildOf>,
        root: Entity,
        parts: &BodyParts,
        outfit: &Outfit,
        keeper: bool,
        side: f32,
        wrist: Vec3,
    ) {
        let mut wearing = forearm.spawn((
            Joint::new(root, Limb::Wrist, side, wrist),
            Mesh3d(if keeper {
                parts.glove.clone()
            } else {
                parts.hand[usize::from(side > 0.0)].clone()
            }),
            Worn::on(
                root,
                outfit.profile,
                if keeper {
                    Part::Glove
                } else {
                    Part::Hand(usize::from(side > 0.0))
                },
            ),
            MeshMaterial3d(outfit.hands.clone()),
            Transform::from_translation(wrist),
        ));
        // A keeper's hands are GLOVES. Everything else
        // marked here is repainted the colour of the
        // man's own photograph, and a pair of gloves
        // repainted flesh is not a pair of gloves.
        if !keeper {
            wearing.insert(Flesh { actor: root });
        }
        wearing.with_children(|hand| {
            if !keeper {
                return;
            }
            // Every digit is a JOINT now, so the one
            // loop that poses the rig,
            // `Actors::pose_joints`, poses them too — the fingers
            // cost nothing here that the elbows do
            // not. The spawn transform carries the
            // rest position and the size; the angle
            // is [`Joint::pose_in`]'s.
            for (limb, at) in BodyParts::digits(side) {
                let thumb = matches!(limb, Limb::Thumb);
                let mut digit = hand.spawn((
                    Joint::new(root, limb, side, at.translation),
                    Mesh3d(if thumb {
                        parts.thumb.clone()
                    } else {
                        parts.finger.clone()
                    }),
                    Worn::on(
                        root,
                        outfit.profile,
                        if thumb { Part::Thumb } else { Part::Finger },
                    ),
                    MeshMaterial3d(outfit.hands.clone()),
                    at,
                ));
                let Limb::Finger(index) = limb else {
                    digit.with_child((
                        Joint::new(root, Limb::ThumbTip, side, BodyParts::THUMB_JOINT),
                        Mesh3d(parts.thumbtip.clone()),
                        Worn::on(root, outfit.profile, Part::Thumbtip),
                        MeshMaterial3d(outfit.hands.clone()),
                        Transform::from_translation(BodyParts::THUMB_JOINT),
                    ));
                    continue;
                };
                digit.with_child((
                    Joint::new(root, Limb::Knuckle(index), side, BodyParts::KNUCKLE_JOINT),
                    Mesh3d(parts.fingertip.clone()),
                    Worn::on(root, outfit.profile, Part::Fingertip),
                    MeshMaterial3d(outfit.hands.clone()),
                    Transform::from_translation(BodyParts::KNUCKLE_JOINT),
                ));
            }
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn legs(
        body: &mut RelatedSpawnerCommands<ChildOf>,
        root: Entity,
        parts: &BodyParts,
        outfit: &Outfit,
        pelvis: Entity,
        knee: Vec3,
        ankle: Vec3,
    ) {
        let mut legs = Vec::new();
        for side in [-1.0f32, 1.0] {
            let hip = Vec3::new(side * Physique::HIP_SPREAD, Physique::HIP, 0.0);
            // The leg of the shorts swings with the thigh it hangs on and
            // the sock's turnover with the shin, so both ride IN those
            // meshes now — the thigh on the limb sheet because bare skin
            // shows below the hem, the shin on the kit sheet because a
            // sock covers all of it.
            let leg = body
                .spawn((
                    Joint::new(root, Limb::Hip, side, hip),
                    Mesh3d(parts.worn(Part::Thigh, outfit.profile).clone()),
                    Worn::on(root, outfit.profile, Part::Thigh),
                    MeshMaterial3d(outfit.limb.clone()),
                    DressedFlesh {
                        actor: root,
                        strip: outfit.strip,
                    },
                    Transform::from_translation(hip),
                ))
                .with_children(|leg| {
                    leg.spawn((
                        Joint::new(root, Limb::Knee, side, knee),
                        Mesh3d(parts.worn(Part::Shin, outfit.profile).clone()),
                        Worn::on(root, outfit.profile, Part::Shin),
                        MeshMaterial3d(outfit.kit.clone()),
                        Transform::from_translation(knee),
                    ))
                    .with_children(|shin| {
                        // The boot hangs off an ANKLE rather than off the
                        // shin: its mesh origin already sits where the
                        // ankle is (the sole is 38 mm below it), so the
                        // joint rotates the foot about the right point
                        // without moving the boot a millimetre at rest.
                        shin.spawn((
                            Joint::new(root, Limb::Ankle, side, ankle),
                            Mesh3d(parts.boot.clone()),
                            Worn::on(root, outfit.profile, Part::Boot),
                            MeshMaterial3d(outfit.boots.clone()),
                            Transform::from_translation(ankle),
                        ));
                    });
                })
                .id();
            legs.push(leg);
        }
        body.commands().entity(pelvis).insert((
            SkinnedMesh {
                inverse_bindposes: parts.shorts_bindposes.clone(),
                joints: vec![pelvis, legs[0], legs[1]],
            },
            DynamicSkinnedMeshBounds,
        ));
    }
}

/// Forward kinematics over the rig, so the poses above can be checked as
/// positions rather than as angles.
///
/// Every constant in a save is an angle at a joint, and an angle is impossible
/// to argue about — but "his boots are eleven centimetres under the turf" is
/// not. These walk the same offsets [`Footballer::assemble`] hangs the meshes
/// off and call the same [`Joint::pose_in`] the renderer calls, so a sign error
/// anywhere in the chain shows up here as a body part in the wrong place.
#[cfg(test)]
pub(crate) mod skeleton {
    use super::*;

    /// A player standing still, with nothing switched on — and a
    /// GOALKEEPER, since everything in this module that cares is his.
    ///
    /// The field list itself lives on `Gait::resting`, because the renderer
    /// needs one too: an actor carries the gait it was last posed with, and
    /// has to carry something before it has ever been posed.
    pub fn still() -> Gait {
        Gait {
            keeper: 1.0,
            ..Gait::resting()
        }
    }

    /// A keeper travelling across himself (`across` −1 to his left, +1 to
    /// his right) or backwards (`ahead` −1) at this much of a sprint, with
    /// the legs asked to carry `carry_ground` radians of hip swing.
    pub fn travelling(run: f32, across: f32, ahead: f32, carry_ground: f32) -> Gait {
        let mut gait = still();
        gait.run = run;
        gait.phase = 1.1;
        gait.course = Vec2::new(across, ahead).normalize_or(Vec2::Y);
        gait.carry_ground = carry_ground;
        gait.cadence =
            run * Actors::SPRINT * PI / Actors::stride_of(7, run * Actors::SPRINT, gait.course).0;
        gait
    }

    /// A save made on his feet, reaching `aim` (x across his body, y up and
    /// down, each −1..1).
    pub fn saving(aim: Vec2, parry: f32) -> Gait {
        let mut gait = still();
        gait.set = 1.0;
        gait.save = 1.0;
        gait.save_aim = aim;
        gait.parry = parry;
        gait
    }

    pub fn punching(aim: Vec2) -> Gait {
        Gait {
            punch: 1.0,
            ..saving(aim, 1.0)
        }
    }

    /// A man who has just conceded: `hands_to_head` 1 puts them on his
    /// head, 0 leaves his arms hanging.
    pub fn slumped(hands_to_head: f32) -> Gait {
        let mut gait = still();
        gait.despair = 1.0;
        gait.hands_to_head = hands_to_head;
        gait
    }

    /// …and the other two ways of taking it.
    pub fn on_his_hips() -> Gait {
        let mut gait = still();
        gait.despair = 1.0;
        gait.hands_on_hips = 1.0;
        gait
    }

    pub fn doubled_over() -> Gait {
        let mut gait = still();
        gait.despair = 1.0;
        gait.doubled_over = 1.0;
        gait
    }

    /// …and one who has just scored.
    pub fn cheering() -> Gait {
        let mut gait = still();
        gait.elation = 1.0;
        gait
    }

    /// A header at this point in the swing.
    pub fn nodding(swing: f32) -> Gait {
        let mut gait = still();
        gait.swing = swing;
        gait.header = 1.0;
        gait
    }

    /// And a throw-in.
    pub fn tossing(swing: f32) -> Gait {
        let mut gait = still();
        gait.swing = swing;
        gait.throw_in = 1.0;
        gait.heft = 1.0;
        gait
    }

    /// Mid-stride at this much of a sprint.
    /// A man running at this share of a sprint.
    ///
    /// ⚠ **`carry_ground` is set from the same speed**, because the flight
    /// term is a bonus ON it now — see [`Joint::stepping`]. A fixture that
    /// left it at zero used to still produce a full stride, off the `run`
    /// claim alone; it now produces a man standing still with his legs
    /// straight, which is a fixture describing something that cannot happen
    /// rather than a bug in the rig.
    pub fn running(run: f32) -> Gait {
        let mut gait = still();
        gait.run = run;
        gait.phase = 1.1;
        gait.carry_ground = Actors::stride_of(7, run * Actors::SPRINT, Vec2::Y).1;
        gait.cadence =
            run * Actors::SPRINT * PI / Actors::stride_of(7, run * Actors::SPRINT, Vec2::Y).0;
        gait
    }

    /// A right-footed kick at full power, at this point in the swing.
    pub fn kicking(swing: f32) -> Gait {
        let mut gait = still();
        gait.swing = swing;
        gait.power = 1.0;
        gait.foot = 1.0;
        gait
    }

    /// A keeper off his feet. `lead` is the side he went (−1 left, +1
    /// right, 0 straight forward at a striker's feet); `stretch` is how far
    /// through the extension he is; `reach` is the arms going out after it.
    pub fn diving(lead: f32, stretch: f32, reach: f32) -> Gait {
        let mut gait = still();
        gait.dive = 1.0;
        gait.stretch = stretch;
        gait.lead = lead;
        gait.reach = reach;
        gait
    }

    pub fn step(limb: Limb, side: f32, origin: Vec3, gait: Gait) -> Transform {
        let joint = Joint::new(Entity::PLACEHOLDER, limb, side, origin);
        let posture = Posture::of(&gait);
        let rotation = joint.pose_in(&gait, &posture);
        Transform::from_translation(joint.place_in(&posture, rotation)).with_rotation(rotation)
    }

    /// The glove centre, in the figure's own space — that is, under the
    /// carriage, which is where [`Physique::CRADLE`] and [`Physique::CATCH`]
    /// are expressed too.
    pub fn glove(side: f32, gait: Gait) -> Vec3 {
        Physique::glove(side, gait)
    }

    /// The END of one digit, in the same space: `0`–`3` the fingers from the
    /// index outward, `4` the thumb.
    ///
    /// The whole question about a hand is where its fingertips are — spread
    /// wide across a shot, folded into the palm behind a punch, curled round
    /// a ball he has caught — and every one of those is a distance rather
    /// than an angle. Walks the same two joints [`Footballer::assemble`]
    /// hangs the meshes off, so a sign error in either shows up here as a
    /// fingertip in the wrong place.
    pub fn fingertip(side: f32, digit: usize, gait: Gait) -> Vec3 {
        /// The last ring of each mesh: where it actually ends.
        const TIP: Vec3 = Vec3::new(0.0, -0.047, 0.0);
        const THUMB: Vec3 = Vec3::new(0.0, -0.031, 0.0);
        let (limb, at) = BodyParts::digits(side)[digit];
        let hung = Physique::hand(side, gait)
            * step(limb, side, at.translation, gait).with_scale(at.scale);
        match limb {
            Limb::Finger(index) => (hung
                * step(Limb::Knuckle(index), side, BodyParts::KNUCKLE_JOINT, gait))
            .transform_point(TIP),
            _ => (hung * step(Limb::ThumbTip, side, BodyParts::THUMB_JOINT, gait))
                .transform_point(THUMB),
        }
    }

    /// Where the boot meets the grass, in the ANKLE.s own space — 38 mm
    /// below it, which is how the boot mesh is modelled. Lives here rather
    /// than on `Physique` because the renderer never needs it: it draws the
    /// boot, it does not ask where the bottom of it is.
    const SOLE: Vec3 = Vec3::new(0.0, -0.038, 0.0);

    /// **Every part of him that can end up under the turf**, named — the
    /// live [`Physique::underside`], which is the one the rig places him
    /// with, so a dump cannot report a burial the renderer does not have.
    pub fn landmarks(gait: Gait) -> Vec<(&'static str, Vec3)> {
        const NAMES: [&str; 9] = [
            "knee", "knee", "boot", "boot", "elbow", "elbow", "glove", "glove", "head",
        ];
        NAMES.into_iter().zip(Physique::underside(gait)).collect()
    }

    /// The sole of a boot, in the same space.
    pub fn boot(side: f32, gait: Gait) -> Vec3 {
        let hip = Vec3::new(side * Physique::HIP_SPREAD, Physique::HIP, 0.0);
        let knee = Vec3::new(0.0, -Physique::THIGH, 0.0);
        // Through the ANKLE — the foot rolls now, so a sole worked out by
        // adding a constant to the shin is the sole of a different figure.
        (step(Limb::Hip, side, hip, gait)
            * step(Limb::Knee, side, knee, gait)
            * step(Limb::Ankle, side, Physique::ANKLE, gait))
        .transform_point(SOLE)
    }

    /// And the crown of the head, off the skull's own last ring rather than
    /// off a number written down twice.
    pub fn crown(gait: Gait) -> Vec3 {
        let hips = Vec3::new(0.0, Physique::HIP, 0.0);
        let neck = Vec3::new(0.0, Physique::TORSO, 0.0);
        let top = BodyParts::SKULL[BodyParts::SKULL.len() - 1];
        (step(Limb::Torso, 0.0, hips, gait) * step(Limb::Head, 0.0, neck, gait))
            .transform_point(Vec3::new(0.0, top.y, top.offset))
    }
}

/// Draws the assembled figure to a buffer of pixels, with no GPU, no browser
/// and no camera to fight.
///
/// The skeleton tests above check the rig as POSITIONS, which is unarguable
/// and catches a limb through the turf — but a question like "does this still
/// read as a person" has no assertion, and the only tool for it was building
/// 25 MB of WebAssembly and driving a headless browser's camera with synthetic
/// wheel events. That loop takes ten minutes, needs the frame rate to
/// cooperate, and gets less reliable the more geometry there is to draw, which
/// is precisely backwards.
///
/// So: a scanline rasteriser over the same meshes the renderer gets, shaded
/// with the same interpolated normals and the same light. It is a few hundred
/// lines and it answers in a second.
#[cfg(test)]
pub(crate) mod preview {
    use super::skeleton;
    use super::*;
    use crate::scene::pitch::Pitch;
    use bevy::mesh::VertexAttributeValues;

    /// A frame buffer with a depth buffer behind it.
    pub struct Canvas {
        width: usize,
        height: usize,
        colour: Vec<Vec3>,
        depth: Vec<f32>,
    }

    impl Canvas {
        /// Background, chosen to be nothing a footballer is made of.
        const GROUND: Vec3 = Vec3::new(0.36, 0.52, 0.30);
        /// How much light reaches a surface facing away from the sun. The
        /// scene itself pairs one directional light with a generous ambient
        /// (see `Pitch::spawn`), and a preview that skipped it would draw
        /// every shaded side black and report a much worse model than ships.
        const AMBIENT: f32 = 0.45;

        pub fn new(width: usize, height: usize) -> Self {
            Canvas {
                width,
                height,
                colour: vec![Self::GROUND; width * height],
                depth: vec![f32::MAX; width * height],
            }
        }

        /// One triangle in a single colour — the flat-tinted case, which is
        /// every part of a footballer but his face.
        fn triangle(&mut self, corners: [Vec3; 3], shades: [f32; 3], tint: Vec3) {
            self.shaded(corners, shades, [tint; 3]);
        }

        /// The same, with the colour coming out of a texture: three corner
        /// `uv`s interpolated across the triangle and sampled per pixel.
        fn textured(
            &mut self,
            corners: [Vec3; 3],
            shades: [f32; 3],
            uvs: [[f32; 2]; 3],
            sample: &impl Fn([f32; 2]) -> Vec3,
        ) {
            self.scan(corners, shades, &|weights| {
                sample([
                    uvs[0][0] * weights.x + uvs[1][0] * weights.y + uvs[2][0] * weights.z,
                    uvs[0][1] * weights.x + uvs[1][1] * weights.y + uvs[2][1] * weights.z,
                ])
            });
        }

        /// One triangle, already in screen space: `x`/`y` in pixels, `z` into
        /// the screen, with a shade AND a colour per corner.
        fn shaded(&mut self, corners: [Vec3; 3], shades: [f32; 3], tints: [Vec3; 3]) {
            self.scan(corners, shades, &|weights: Vec3| {
                tints[0] * weights.x + tints[1] * weights.y + tints[2] * weights.z
            });
        }

        /// The scan itself, with whatever decides a pixel's colour handed in
        /// as the barycentric weights it is decided from.
        fn scan(&mut self, corners: [Vec3; 3], shades: [f32; 3], tint: &dyn Fn(Vec3) -> Vec3) {
            let area = (corners[1].x - corners[0].x) * (corners[2].y - corners[0].y)
                - (corners[2].x - corners[0].x) * (corners[1].y - corners[0].y);
            // Back faces are not drawn, exactly as the renderer does not draw
            // them — the inside of a torso is not part of the model.
            if area <= 1e-6 {
                return;
            }
            let low = |pick: fn(&Vec3) -> f32| {
                corners.iter().map(pick).fold(f32::MAX, f32::min).floor() as i32
            };
            let high = |pick: fn(&Vec3) -> f32| {
                corners.iter().map(pick).fold(f32::MIN, f32::max).ceil() as i32
            };
            let left = low(|corner| corner.x).max(0);
            let right = high(|corner| corner.x).min(self.width as i32 - 1);
            let top = low(|corner| corner.y).max(0);
            let bottom = high(|corner| corner.y).min(self.height as i32 - 1);

            for row in top..=bottom {
                for column in left..=right {
                    let at = Vec2::new(column as f32 + 0.5, row as f32 + 0.5);
                    let edge = |from: Vec3, to: Vec3| {
                        (to.x - from.x) * (at.y - from.y) - (at.x - from.x) * (to.y - from.y)
                    };
                    let weights = Vec3::new(
                        edge(corners[1], corners[2]),
                        edge(corners[2], corners[0]),
                        edge(corners[0], corners[1]),
                    ) / area;
                    if weights.min_element() < 0.0 {
                        continue;
                    }
                    let depth = weights.x * corners[0].z
                        + weights.y * corners[1].z
                        + weights.z * corners[2].z;
                    let index = row as usize * self.width + column as usize;
                    if depth >= self.depth[index] {
                        continue;
                    }
                    let shade =
                        weights.x * shades[0] + weights.y * shades[1] + weights.z * shades[2];
                    self.depth[index] = depth;
                    self.colour[index] = tint(weights) * shade;
                }
            }
        }

        pub fn pixels(&self) -> Vec<u8> {
            let mut out = Vec::with_capacity(self.width * self.height * 4);
            for colour in &self.colour {
                out.extend_from_slice(&[
                    (colour.x.clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0) as u8,
                    (colour.y.clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0) as u8,
                    (colour.z.clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0) as u8,
                    255,
                ]);
            }
            out
        }
    }

    /// The camera: orthographic, turned `bearing` radians round the figure and
    /// framed on a metre band from the turf up.
    pub struct Lens {
        pub bearing: f32,
        pub bottom: f32,
        pub top: f32,
    }

    impl Lens {
        fn view(&self, canvas: &Canvas) -> Mat4 {
            let scale = canvas.height as f32 / (self.top - self.bottom);
            Mat4::from_translation(Vec3::new(
                canvas.width as f32 * 0.5,
                canvas.height as f32 + self.bottom * scale,
                0.0,
            )) * Mat4::from_scale(Vec3::new(scale, -scale, scale))
                * Mat4::from_rotation_y(self.bearing)
        }
    }

    /// A strip to preview in, chosen so every piece is a different value as
    /// well as a different hue — this is a shading test as much as a shape one.
    const SHIRT: Vec3 = Vec3::new(0.86, 0.78, 0.10);
    /// What the shirt prints in, and the value furthest from it: the panels
    /// are here to be MEASURED against the cloth around them.
    const PRINT: Vec3 = Vec3::new(0.97, 0.97, 0.98);
    const SHORTS: Vec3 = Vec3::new(0.14, 0.15, 0.19);
    const TRIM: Vec3 = Vec3::new(0.20, 0.21, 0.26);
    const SKIN: Vec3 = Vec3::new(0.78, 0.60, 0.46);
    const HAIR: Vec3 = Vec3::new(0.22, 0.15, 0.10);
    const BOOTS: Vec3 = Vec3::new(0.92, 0.93, 0.95);

    /// One part with a PICTURE on it rather than a flat tint: the head
    /// wearing the face sheet that goes onto it.
    ///
    /// The only part of a footballer that is textured at all, and the one
    /// whose texture cannot be reviewed as a texture — a face sheet laid out
    /// flat is a smear that says nothing about where the eyes end up on a
    /// skull. See `portrait`'s dump, which is the caller.
    pub fn wearing(
        canvas: &mut Canvas,
        lens: &Lens,
        meshes: &Assets<Mesh>,
        parts: &Cuts,
        at: Transform,
        sheet: (u32, u32, &[u8]),
        cap: bool,
    ) {
        // The skull, wearing the sheet…
        sheeted(canvas, lens, meshes, &parts.head, at, sheet);
        // …and the cap of hair over it, when he is wearing one. A player with
        // a real picture is not: his own hair is in the picture, so
        // `Portraits::attach` hides the cap and paints the crown instead.
        if let Some(hair) = parts.hair[2].clone().filter(|_| cap) {
            part(canvas, lens, meshes, &hair, at, HAIR);
        }
    }

    /// One mesh, drawn with a texture on it.
    fn sheeted(
        canvas: &mut Canvas,
        lens: &Lens,
        meshes: &Assets<Mesh>,
        handle: &Handle<Mesh>,
        at: Transform,
        sheet: (u32, u32, &[u8]),
    ) {
        let Some(mesh) = meshes.get(handle) else {
            return;
        };
        let (
            Some(VertexAttributeValues::Float32x3(positions)),
            Some(VertexAttributeValues::Float32x3(normals)),
            Some(VertexAttributeValues::Float32x2(uvs)),
            Some(indices),
        ) = (
            mesh.attribute(Mesh::ATTRIBUTE_POSITION),
            mesh.attribute(Mesh::ATTRIBUTE_NORMAL),
            mesh.attribute(Mesh::ATTRIBUTE_UV_0),
            mesh.indices()
                .map(|values| values.iter().collect::<Vec<_>>()),
        )
        else {
            return;
        };

        let model = at.to_matrix();
        let view = lens.view(canvas) * model;
        let sun = -Pitch::SUN.normalize();
        let screen: Vec<Vec3> = positions
            .iter()
            .map(|point| view.transform_point3(Vec3::from(*point)))
            .collect();
        let shade: Vec<f32> = normals
            .iter()
            .map(|normal| {
                let world = model
                    .transform_vector3(Vec3::from(*normal))
                    .normalize_or_zero();
                Canvas::AMBIENT + (1.0 - Canvas::AMBIENT) * world.dot(sun).max(0.0)
            })
            .collect();

        let (width, height, pixels) = sheet;
        let sample = |uv: [f32; 2]| {
            let x = ((uv[0].rem_euclid(1.0)) * width as f32) as u32;
            let y = ((uv[1].clamp(0.0, 1.0)) * height as f32).min(height as f32 - 1.0) as u32;
            let at = ((y.min(height - 1) * width + x.min(width - 1)) * 4) as usize;
            Vec3::new(
                pixels[at] as f32,
                pixels[at + 1] as f32,
                pixels[at + 2] as f32,
            ) / 255.0
        };

        for triangle in indices.as_chunks::<3>().0 {
            // Sampled per PIXEL rather than per corner. Sampling the three
            // corners and interpolating between them was cheaper and it lied:
            // it made the head as detailed as the mesh is dense, so a sheet
            // with four times the texels came out of the preview looking
            // exactly as soft as the one before it. What the renderer does is
            // this.
            canvas.textured(
                [
                    screen[triangle[0]],
                    screen[triangle[1]],
                    screen[triangle[2]],
                ],
                [shade[triangle[0]], shade[triangle[1]], shade[triangle[2]]],
                [uvs[triangle[0]], uvs[triangle[1]], uvs[triangle[2]]],
                &sample,
            );
        }
    }

    /// Draws every part of one footballer, posed by `gait`.
    ///
    /// Walks the same offsets [`Footballer::assemble`] hangs the meshes off.
    /// It is a second copy of that hierarchy and there is no way round it —
    /// `assemble` writes into an ECS a unit test has no world for — so a part
    /// added there and not here simply will not appear in a preview.
    pub fn figure(
        canvas: &mut Canvas,
        lens: &Lens,
        meshes: &Assets<Mesh>,
        parts: &Cuts,
        gait: Gait,
    ) {
        posed(
            canvas,
            lens,
            meshes,
            parts,
            gait,
            Transform::IDENTITY,
            false,
        );
    }

    /// …and the same figure under a [`Carriage`], which is the only way to
    /// preview a goalkeeper.
    ///
    /// The topple and the lift are not joints — they are a transform on the
    /// whole body, applied in `Actors::carry_body` — so a dive drawn through
    /// [`figure`] is an upright man doing something odd with his arms. Every
    /// pose that puts a player on the floor has to come through here.
    pub fn posed(
        canvas: &mut Canvas,
        lens: &Lens,
        meshes: &Assets<Mesh>,
        parts: &Cuts,
        gait: Gait,
        carriage: Transform,
        keeper: bool,
    ) {
        let hips = Vec3::new(0.0, Physique::HIP, 0.0);
        let neck = Vec3::new(0.0, Physique::TORSO, 0.0);
        let elbow = Vec3::new(0.0, -Physique::UPPER_ARM, 0.0);
        let knee = Vec3::new(0.0, -Physique::THIGH, 0.0);
        let wrist = Vec3::new(0.0, -Physique::FOREARM - Physique::WRIST_DROP, 0.0);
        let shirt = garment::Garment::posed(
            meshes
                .get(if keeper {
                    &parts.torso_long
                } else {
                    &parts.torso
                })
                .unwrap(),
            parts.grain,
            gait,
            keeper,
        );
        let shorts = garment::Garment::posed_shorts(meshes.get(&parts.pelvis).unwrap(), gait);
        let mut draw = |handle: &Handle<Mesh>, at: Transform, tint: Vec3| {
            if handle == &parts.torso {
                part_mesh(canvas, lens, &shirt, carriage * at, tint);
            } else if handle == &parts.pelvis {
                part_mesh(canvas, lens, &shorts, carriage, tint);
            } else {
                part(canvas, lens, meshes, handle, carriage * at, tint);
            }
        };

        let seat = skeleton::step(Limb::Pelvis, 0.0, hips, gait);
        draw(&parts.pelvis, seat, SHORTS);

        let torso = skeleton::step(Limb::Torso, 0.0, hips, gait);
        draw(&parts.torso, torso, SHIRT);
        draw(&parts.collar, torso, TRIM);
        // The three printed panels, flat. There is no lettering here — the
        // preview has no textures at all — but WHERE a panel lands on the cloth
        // is a kit question and not a texture one, and it was the one thing
        // `dump_kit` could not answer: the walk-out plate sat under the collar
        // for a fortnight because nothing in this crate drew it against a
        // chest. See [`BodyParts::NAME_FRONT_AT`].
        draw(&parts.name, torso, PRINT);
        draw(&parts.number, torso, PRINT);
        draw(&parts.name_front, torso, PRINT);

        let head = torso * skeleton::step(Limb::Head, 0.0, neck, gait);
        draw(&parts.head, head, SKIN);
        if let Some(hair) = parts.hair[2].clone() {
            draw(&hair, head, HAIR);
        }
        for side in [-1.0f32, 1.0] {
            let shoulder = Vec3::new(side * Physique::SHOULDER_SPREAD, Physique::SHOULDER, 0.0);
            let arm = torso * skeleton::step(Limb::Shoulder, side, shoulder, gait);
            draw(&parts.upper_arm, arm, SKIN);

            let fore = arm * skeleton::step(Limb::Elbow, side, elbow, gait);
            draw(&parts.forearm, fore, SKIN);
            if keeper {
                draw(&parts.sleeve_forearm, fore, SHIRT);
                draw(&parts.cuff_forearm, fore, TRIM);
            }
            let hand = fore * skeleton::step(Limb::Wrist, side, wrist, gait);
            draw(
                if keeper {
                    &parts.glove
                } else {
                    &parts.hand[usize::from(side > 0.0)]
                },
                hand,
                if keeper { TRIM } else { SKIN },
            );
            if keeper {
                for (limb, at) in BodyParts::digits(side) {
                    // The spawn transform carries the rest position and the
                    // size; the angle comes off the same `Joint::pose_in` the
                    // renderer calls. Scale is the one thing `step` cannot
                    // return, because the joint loop never writes it.
                    let digit = hand
                        * skeleton::step(limb, side, at.translation, gait).with_scale(at.scale);
                    let Limb::Finger(index) = limb else {
                        draw(&parts.thumb, digit, TRIM);
                        draw(
                            &parts.thumbtip,
                            digit
                                * skeleton::step(
                                    Limb::ThumbTip,
                                    side,
                                    BodyParts::THUMB_JOINT,
                                    gait,
                                ),
                            TRIM,
                        );
                        continue;
                    };
                    draw(&parts.finger, digit, TRIM);
                    draw(
                        &parts.fingertip,
                        digit
                            * skeleton::step(
                                Limb::Knuckle(index),
                                side,
                                BodyParts::KNUCKLE_JOINT,
                                gait,
                            ),
                        TRIM,
                    );
                }
            }

            let hip = Vec3::new(side * Physique::HIP_SPREAD, Physique::HIP, 0.0);
            let leg = skeleton::step(Limb::Hip, side, hip, gait);
            draw(&parts.thigh, leg, SKIN);

            let lower = leg * skeleton::step(Limb::Knee, side, knee, gait);
            draw(&parts.shin, lower, SHORTS);
            draw(&parts.sock_top, lower, TRIM);
            let foot = lower * skeleton::step(Limb::Ankle, side, Physique::ANKLE, gait);
            draw(&parts.boot, foot, BOOTS);
        }
    }

    /// The ball, at `at` in the same space as the figure it is drawn beside.
    pub fn ball(canvas: &mut Canvas, lens: &Lens, at: Vec3) {
        let mesh = Sphere::new(Actors::BALL_RADIUS).mesh().uv(16, 10);
        part_mesh(
            canvas,
            lens,
            &mesh,
            Transform::from_translation(at),
            Vec3::splat(0.95),
        );
    }

    /// Shades and projects one mesh at one transform.
    fn part(
        canvas: &mut Canvas,
        lens: &Lens,
        meshes: &Assets<Mesh>,
        handle: &Handle<Mesh>,
        at: Transform,
        tint: Vec3,
    ) {
        let Some(mesh) = meshes.get(handle) else {
            return;
        };
        part_mesh(canvas, lens, mesh, at, tint);
    }

    #[test]
    #[ignore = "writes untextured head views to MATCH_PICTURE_DUMP"]
    fn dump_head_profiles() {
        use std::env::var;
        use std::fs::write;
        use std::path::PathBuf;
        let output = PathBuf::from(var("MATCH_PICTURE_DUMP").unwrap());
        let layout = BodyParts::face_layout();
        let at = Transform::from_xyz(0.0, -layout.foot - layout.span * 0.5, 0.0);
        let grain = Grain::FULL;
        let original = Sculptor::part_at(grain, &BodyParts::SKULL, grain.head_sides);
        let profiles = (0..Profile::HEADS).map(|id| Head::of(id).mesh(grain));
        for (index, mesh) in [original].into_iter().chain(profiles).enumerate() {
            for (view, bearing) in [("front", PI), ("quarter", PI - 0.9), ("side", FRAC_PI_2)] {
                let mut canvas = Canvas::new(320, 320);
                let lens = Lens {
                    bearing,
                    bottom: -layout.span * 0.60,
                    top: layout.span * 0.60,
                };
                part_mesh(&mut canvas, &lens, &mesh, at, Vec3::splat(0.76));
                write(
                    output.join(format!("profile_{index}_{view}.rgba")),
                    canvas.pixels(),
                )
                .unwrap();
            }
        }
    }

    fn part_mesh(canvas: &mut Canvas, lens: &Lens, mesh: &Mesh, at: Transform, tint: Vec3) {
        let Some(VertexAttributeValues::Float32x3(positions)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            return;
        };
        let Some(VertexAttributeValues::Float32x3(normals)) =
            mesh.attribute(Mesh::ATTRIBUTE_NORMAL)
        else {
            return;
        };
        let Some(indices) = mesh
            .indices()
            .map(|values| values.iter().collect::<Vec<_>>())
        else {
            return;
        };

        let model = at.to_matrix();
        let view = lens.view(canvas) * model;
        // The sun is in WORLD space and stays there however the preview's
        // camera is turned, which is the whole point of shading against it.
        let sun = -Pitch::SUN.normalize();

        let screen: Vec<Vec3> = positions
            .iter()
            .map(|point| view.transform_point3(Vec3::from(*point)))
            .collect();
        let shade: Vec<f32> = normals
            .iter()
            .map(|normal| {
                let world = model
                    .transform_vector3(Vec3::from(*normal))
                    .normalize_or_zero();
                Canvas::AMBIENT + (1.0 - Canvas::AMBIENT) * world.dot(sun).max(0.0)
            })
            .collect();

        let cloth_uvs = if mesh.attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT).is_some() {
            match mesh.attribute(Mesh::ATTRIBUTE_UV_0) {
                Some(VertexAttributeValues::Float32x2(uvs)) => Some(uvs),
                _ => None,
            }
        } else {
            None
        };
        for triangle in indices.as_chunks::<3>().0 {
            let tint = if cloth_uvs.is_some_and(|uvs| Swatch::Trim.contains(uvs[triangle[0]])) {
                TRIM
            } else {
                tint
            };
            canvas.triangle(
                [
                    screen[triangle[0]],
                    screen[triangle[1]],
                    screen[triangle[2]],
                ],
                [shade[triangle[0]], shade[triangle[1]], shade[triangle[2]]],
                tint,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn sprinters_roll_the_ankle_into_support_without_snapping() {
        // Use the same sampling rate and limit as the replay census.
        for speed in [6.0, 7.5, 8.25, 8.75] {
            let gait = striding_at(speed, 0.0);
            let step = gait.cadence / 60.0;
            let pitch = |phase| Joint::ankle_pitch(&gait, phase);
            let mut peak = 0.0_f32;
            for sample in 0..360 {
                let at = sample as f32 * TAU / 360.0;
                let delta = pitch(at + step) - 2.0 * pitch(at) + pitch(at - step);
                peak = peak.max(delta.abs() * 3600.0);
            }
            assert!(peak < 1500.0, "ankle at {speed} m/s reached {peak} rad/s^2");
        }
    }

    #[test]
    fn supporting_sole_stays_level_as_the_shin_moves_over_it() {
        for speed in [1.4, 3.0, 6.0, 7.5, 8.25, 8.75] {
            for side in [-1.0, 1.0] {
                for offset in [-0.4, 0.0, 0.4] {
                    let phase = PI + offset + if side < 0.0 { PI } else { 0.0 };
                    let gait = striding_at(speed, phase);
                    let hip = step_of(Limb::Hip, side, Vec3::ZERO, gait);
                    let knee = step_of(Limb::Knee, side, Vec3::ZERO, gait);
                    let ankle = step_of(Limb::Ankle, side, Vec3::ZERO, gait);
                    let toe = (hip.rotation * knee.rotation * ankle.rotation) * Vec3::Z;
                    assert!(
                        toe.y.abs() < 0.08,
                        "sole tilted during support at {speed} m/s: {toe:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn recovery_and_ankle_motion_are_continuous_through_the_cycle() {
        let h = 0.002;
        for speed in [1.4, 3.0, 6.0, 7.5, 8.25, 8.75] {
            let gait = striding_at(speed, 0.0);
            for index in 0..720 {
                let phase = index as f32 * TAU / 720.0;
                for sample in [Joint::tucking, Joint::ankle_pitch] {
                    let at = sample(&gait, phase);
                    let before = sample(&gait, phase - h);
                    let after = sample(&gait, phase + h);
                    assert!(at.is_finite());
                    assert!(
                        ((after - at) - (at - before)).abs() / h < 0.12,
                        "joint velocity jumps at {speed} m/s, phase {phase}"
                    );
                }
            }
        }
    }

    #[test]
    fn stride_reversals_have_continuous_velocity_and_acceleration() {
        use super::*;
        let h = 0.004;
        for speed in [1.4, 2.0, 3.0, 6.0, 8.75] {
            let gait = striding_at(speed, 0.0);
            for index in 0..720 {
                let phase = index as f32 * TAU / 720.0;
                let at = Joint::striding(&gait, phase);
                let before = Joint::striding(&gait, phase - h);
                let after = Joint::striding(&gait, phase + h);
                let incoming = (at - before) / h;
                let outgoing = (after - at) / h;
                assert!(
                    (incoming - outgoing).abs() < 0.04,
                    "foot velocity jumps at {speed} m/s, phase {phase}: {incoming} -> {outgoing}"
                );
                let a = (at - 2.0 * before + Joint::striding(&gait, phase - 2.0 * h)) / (h * h);
                let b = (Joint::striding(&gait, phase + 2.0 * h) - 2.0 * after + at) / (h * h);
                assert!(
                    (a - b).abs() < 0.5,
                    "foot acceleration jumps at {speed} m/s, phase {phase}: {a} -> {b}"
                );
            }
        }
    }

    /// **A backpedal at a jog strides like a jog**: its feet take as much of
    /// the run's path as going forwards at that pace does, and its knee
    /// loads none of a forward run's.
    #[test]
    fn a_backpedal_at_a_jog_takes_a_running_stride() {
        let run = 2.5 / Actors::SPRINT;
        let forwards = travelling(run, 0.0, 1.0, 0.0);
        let backwards = travelling(run, 0.0, -1.0, 0.0);
        assert!(
            Joint::run_shaped(&backwards) > 0.5,
            "a jog backwards is a walk"
        );
        assert_eq!(Joint::run_shaped(&backwards), Joint::run_shaped(&forwards));
        assert_eq!(Joint::loading(&backwards), 0.0);
        assert!(
            (0..120).any(|step| {
                let leg = step as f32 * TAU / 120.0;
                (Joint::striding(&backwards, leg) - Joint::walk_path(leg)).abs() > 0.05
            }),
            "his feet take the walk's path"
        );
    }

    /// **The run's foot path carries the ground for the whole contact and
    /// lands moving backwards.** Measured on the path itself, in units of
    /// the swing: the rate is −1 across the contact, the foot never reaches
    /// further ahead than a bent knee can put it, and the back peak is the
    /// further of the two.
    #[test]
    fn a_running_foot_lingers_behind_and_lands_pawing_back() {
        use super::*;
        for speed in [3.0, 6.0, 8.75] {
            let gait = striding_at(speed, 0.0);
            let fall = Joint::footfall(&gait);
            let touchdown = fall.touchdown();
            let h = 0.002;
            let mut ahead = f32::MIN;
            let mut behind = f32::MAX;
            for index in 0..720 {
                let phase = index as f32 * TAU / 720.0;
                let at = Joint::run_path(phase, fall);
                ahead = ahead.max(at);
                behind = behind.min(at);
                let x = phase.rem_euclid(TAU) - PI;
                if x > -touchdown && x < fall.lift_off() {
                    let rate = (Joint::run_path(phase + h, fall)
                        - Joint::run_path(phase - h, fall))
                        / (2.0 * h);
                    assert!(
                        (rate + 1.0).abs() < 1e-3,
                        "at {speed} m/s the planted foot runs at {rate} at phase {phase}"
                    );
                }
            }
            assert!(
                ahead < touchdown + Joint::LANDING,
                "at {speed} m/s the foot reaches {ahead} ahead against a landing at {touchdown}"
            );
            assert!(
                -behind > ahead,
                "at {speed} m/s the foot reaches further ahead ({ahead}) than behind ({behind})"
            );
        }
    }

    #[test]
    fn arm_inertia_increases_with_cadence_without_resonance() {
        use super::*;
        let mut gait = Gait::resting();
        for period in Posture::ARM_PERIODS {
            let mut previous_lag = 0.0;
            for sample in 0..=100 {
                gait.cadence = sample as f32 * 0.3;
                let (gain, lag) = Joint::arm_response(&gait, period);
                assert!(gain.is_finite() && gain > 0.0 && gain <= 1.0);
                assert!(lag >= previous_lag);
                previous_lag = lag;
            }
        }
        gait.cadence = 12.0;
        // At the shoulder's reversal the elbow must still be moving.
        let shoulder_peak =
            FRAC_PI_2 + Joint::ARM_LAG + Joint::arm_response(&gait, Posture::ARM_PERIODS[0]).1;
        let posture = Posture::of(&gait);
        let elbow_velocity = (posture.arm_swing(shoulder_peak + 0.01, 2)
            - posture.arm_swing(shoulder_peak - 0.01, 2))
            / 0.02;
        assert!(
            elbow_velocity > 0.2,
            "the arm still moves as one rigid lever"
        );
    }

    use super::skeleton::step as step_of;
    use super::skeleton::*;
    use super::*;
    use crate::players::kit::Complexion;

    /// Which grain the `dump_*` tests below cut their figures at.
    ///
    /// `MATCH_FIGURE_GRAIN=spare` or `far` alongside `MATCH_FIGURE_DUMP`. It exists
    /// because the coarse figure is only ever built on a machine slow enough
    /// to need it, and the whole question it raises — does a footballer still
    /// read as a person at forty-eight sides — is one that can only be settled
    /// by looking. Every other test in this module names its grain outright,
    /// because a test that changed what it checked depending on the
    /// environment would be no test at all.
    fn dump_grain() -> Grain {
        Grain::of(
            Tier::Multisampled,
            std::env::var("MATCH_FIGURE_GRAIN").ok().as_deref(),
        )
    }

    /// **What one footballer costs at each grain**, counted off the part list
    /// rather than read off a comment.
    ///
    /// Both figures were written down in prose and both went stale: `SPARE`
    /// said "a little over 60,000" while the part list had moved to 76,864,
    /// and the squad figure with it. A number that only exists in a doc
    /// comment is a number nobody is checking, and the whole reason the
    /// frame-cost line prints this one is the elevenfold regression that went
    /// unnoticed for months (see [`FrameCost::note_geometry`]).
    ///
    /// Bounds rather than equalities, wide enough that a modelling change is
    /// free and tight enough that a `SIDES` going from 32 to 128 by accident
    /// cannot pass.
    #[test]
    fn a_footballer_costs_what_his_grain_says_he_does() {
        let count = |grain| {
            let mut meshes = Assets::<Mesh>::default();
            let parts = BodyParts::new(&mut meshes, grain);
            parts.triangles(&meshes)
        };
        let full = count(Grain::FULL);
        let spare = count(Grain::SPARE);
        let far = count(Grain::FAR);
        assert!(
            (20_000..35_000).contains(&far),
            "a far-grain outfielder came to {far} triangles"
        );
        assert!(
            // Connected shorts no longer carry overlapping hidden thigh and
            // seat surfaces, reducing the count without coarsening the model.
            (350_000..400_000).contains(&full),
            "a full-grain outfielder came to {full} triangles"
        );
        assert!(
            (65_000..90_000).contains(&spare),
            "a spare-grain outfielder came to {spare} triangles"
        );
    }

    /// **Every part of the working set is indexed sixteen bits wide.**
    ///
    /// Not a modelling constraint — a saving. The largest piece of a
    /// footballer at [`Grain::FULL`] is well under the 65,536 vertices a
    /// `u16` reaches, so every `u32` index in the squad is two bytes thrown
    /// away, held for the length of the session on a device that is killed for
    /// holding too much. See [`BodyParts::narrow`].
    ///
    /// Pinned because it is invisible: a part that grew past the limit would
    /// quietly go back to `U32` and draw identically.
    #[test]
    fn the_squad_is_indexed_as_narrowly_as_it_can_be() {
        for grain in Grain::ALL {
            let mut meshes = Assets::<Mesh>::default();
            let parts = BodyParts::new(&mut meshes, grain);
            let mut wide = 0;
            parts.each(&mut |handle| {
                let Some(mesh) = meshes.get(handle) else {
                    return;
                };
                if matches!(mesh.indices(), Some(Indices::U32(_))) {
                    wide += 1;
                }
            });
            assert_eq!(wide, 0, "{wide} parts are still indexed 32 bits wide");
        }
    }

    /// **A walking goalkeeper takes steps, however set he is.**
    ///
    /// The single largest thing wrong with this rig, and it hid for months
    /// behind a signal that reads correctly at both ends. `Joint::held`
    /// SLERPS the hip and the knee onto the set's fixed angles at whatever
    /// weight the set is given, and the set used to be gated on
    /// `1 − speed/SPRINT` — which is 0.83 at a metre a second. Measured, a
    /// keeper walking with the ball in his box swept his boot **0.9 cm**
    /// across a step he covered half a metre with, against 49.6 cm for the
    /// same walk with the set off. He was being slid across the grass with
    /// his legs held still, which is exactly the report: *"he often moves
    /// without moving his legs"*.
    ///
    /// A stance is something a man holds; the instant he takes a step he is
    /// not in it. See [`Joint::crouched`].
    #[test]
    fn the_set_does_not_weld_his_legs_on() {
        let sweep = |set: f32| {
            let (mut low, mut high) = (f32::MAX, f32::MIN);
            for step in 0..120 {
                let mut gait = travelling(1.0 / Actors::SPRINT, 0.0, 1.0, 0.24);
                gait.set = set;
                gait.phase = step as f32 * TAU / 120.0;
                let along = boot(1.0, gait).z;
                low = low.min(along);
                high = high.max(along);
            }
            high - low
        };
        let (loose, ready) = (sweep(0.0), sweep(1.0));
        assert!(
            ready > loose * 0.85,
            "set, his boot sweeps {ready:.3} m against {loose:.3} m with his arms down"
        );
    }

    /// **…and his gloves answer the step he is taking.**
    ///
    /// The same fault one line away: the set arms are reached through
    /// `Joint::held` too, so a keeper with his hands up had them welded
    /// there while his legs worked underneath him. Rendered eight phases of
    /// a side-step side by side, the entire upper body was pixel-identical
    /// in all eight — which is what an impaired gait looks like, and it is
    /// how it was reported.
    ///
    /// ⚠ Measured on ALL THREE axes. With his forearms up in front of him
    /// the arm points forward, so what a step does to a glove is mostly move
    /// it UP AND DOWN — the trap [`Joint::SAVE_ACROSS`] documents about
    /// rolling an arm held out in front, and reading one axis reported a
    /// moving hand as a still one.
    #[test]
    fn a_keeper_with_his_gloves_up_still_answers_the_step() {
        for (name, across, ahead) in [("a walk", 0.0, 1.0), ("a side-step", 1.0, 0.0)] {
            let (mut low, mut high) = ([f32::MAX; 3], [f32::MIN; 3]);
            for step in 0..120 {
                let speed = 1.2;
                let course = Vec2::new(across, ahead);
                let open = Actors::opening(speed, course, true);
                let underfoot = Actors::underfoot(course, open);
                let mut gait = travelling(
                    speed / Actors::SPRINT,
                    underfoot.x,
                    underfoot.y,
                    Actors::stride_of(7, speed, underfoot).1,
                );
                gait.open = open;
                gait.set = 1.0;
                gait.phase = step as f32 * TAU / 120.0;
                let hand = glove(1.0, gait).to_array();
                for axis in 0..3 {
                    low[axis] = low[axis].min(hand[axis]);
                    high[axis] = high[axis].max(hand[axis]);
                }
            }
            let travelled = (0..3).map(|a| high[a] - low[a]).fold(0.0, f32::max);
            assert!(
                travelled > 0.05,
                "through {name} with his gloves up a hand moves {:.3} m",
                travelled
            );
        }
    }

    /// **A keeper going UP to a ball stands up to do it.**
    ///
    /// The save's only leg term was [`Joint::stooping`], which is zero for
    /// anything above his chest, so a keeper reaching over his own head was
    /// drawn holding the set crouch with his knees bent — the one posture a
    /// man extending upward is certainly not in, and most of *"he has none
    /// of the spring of a real goalkeeper"*. It matters more than the dive
    /// does: 84% of the balls that reach a keeper at pace reach one who
    /// never leaves the ground.
    #[test]
    fn a_high_save_stands_him_up() {
        let low = crown(saving(Vec2::new(0.0, -1.0), 0.0)).y;
        let level = crown(saving(Vec2::ZERO, 0.0)).y;
        let high = crown(saving(Vec2::new(0.0, 1.0), 0.0)).y;
        assert!(
            high > level + 0.07,
            "reaching over his head only gains him {:.3} m",
            high - level
        );
        assert!(
            level > low,
            "going down to his boots does not drop him ({low:.3} against {level:.3})"
        );
        // …and the gloves have to go with him, not just the head.
        let reach = glove(1.0, saving(Vec2::new(0.0, 1.0), 0.0)).y;
        assert!(
            reach > Physique::STATURE,
            "his gloves reach {reach:.2} m for a ball over the bar"
        );
    }

    /// **His feet point OUT, not in, and they do it whichever way he is
    /// going.**
    ///
    /// [`Joint::TOE_OUT`] is scaled by `course.x`, so it only ever applied
    /// to a side-step — and an outfielder travels forwards on 93% of the
    /// frames he moves in, which left every boot on the pitch aimed dead
    /// along its own run for a whole match. A yaw is invisible from the
    /// side, which is the only bearing the stride dumps render from, so it
    /// has to be a measurement.
    ///
    /// The sign is the half worth pinning: two feet splayed the same way is
    /// a man walking sideways.
    #[test]
    fn a_runner_toes_out() {
        /// A point out along the boot from the ankle, past the sole.
        const TOE: Vec3 = Vec3::new(0.0, -0.038, 0.12);
        let toed = |side: f32, toes: f32| {
            let mut gait = still();
            gait.keeper = 0.0;
            gait.toes = toes;
            gait.run = 0.8;
            gait.carry_ground = 0.5;
            gait.phase = FRAC_PI_2;
            let hip = Vec3::new(side * Physique::HIP_SPREAD, Physique::HIP, 0.0);
            let ankle = step(Limb::Hip, side, hip, gait)
                * step(
                    Limb::Knee,
                    side,
                    Vec3::new(0.0, -Physique::THIGH, 0.0),
                    gait,
                )
                * step(Limb::Ankle, side, Physique::ANKLE, gait);
            let toe = ankle.transform_point(TOE);
            let heel = ankle.transform_point(Vec3::new(0.0, -0.038, 0.0));
            // How far out of the sagittal plane the toe sits relative to the
            // heel, positive OUTWARD on either foot.
            (toe.x - heel.x) * side
        };
        for side in [-1.0f32, 1.0] {
            let straight = toed(side, 0.0);
            let splayed = toed(side, 0.30);
            assert!(
                straight.abs() < 0.01,
                "a man with no toe-out has his {} boot {straight:+.3} m off square",
                if side < 0.0 { "left" } else { "right" }
            );
            assert!(
                splayed > 0.02,
                "his {} boot points {splayed:+.3} m — inward, or not at all",
                if side < 0.0 { "left" } else { "right" }
            );
        }
    }

    /// **No two players run alike, and not along one axis either.**
    ///
    /// `no_two_players_run_alike` already asserts that two ids differ. This
    /// asserts the shape of the difference: the four traits a run cycle is
    /// built from have to be INDEPENDENT, or the squad is two kinds of
    /// runner drawn eleven times each rather than sixteen. Every one of
    /// these used to come off `Complexion::carriage`.
    #[test]
    fn a_squad_varies_along_more_than_one_axis() {
        let ids: Vec<u32> = (100..111).chain(200..211).collect();
        let traits: [(&str, fn(u32) -> f32); 4] = [
            ("carriage", Complexion::carriage),
            ("spring", Complexion::spring),
            ("elbows", Complexion::elbows),
            ("lean", Complexion::lean),
        ];
        for (first, (left, draw)) in traits.iter().enumerate() {
            for (right, other) in traits.iter().skip(first + 1) {
                let xs: Vec<f32> = ids.iter().map(|id| draw(*id)).collect();
                let ys: Vec<f32> = ids.iter().map(|id| other(*id)).collect();
                let mean = |v: &[f32]| v.iter().sum::<f32>() / v.len() as f32;
                let (mx, my) = (mean(&xs), mean(&ys));
                let cov: f32 = xs
                    .iter()
                    .zip(&ys)
                    .map(|(x, y)| (x - mx) * (y - my))
                    .sum::<f32>();
                let spread = |v: &[f32], m: f32| v.iter().map(|x| (x - m) * (x - m)).sum::<f32>();
                let correlation = cov / (spread(&xs, mx) * spread(&ys, my)).sqrt();
                assert!(
                    correlation.abs() < 0.5,
                    "{left} and {right} move together across the squad ({correlation:+.2})"
                );
            }
        }
    }
    use crate::players::actors::Actors;
    /// **How much of him moves through one cycle of each gait he actually
    /// uses**, in centimetres and degrees.
    ///
    /// The dumps render a cycle and the eye picks out what is wrong with it;
    /// this puts a number on the same picture, which is the only way to tell
    /// "the arms barely move" from "the arms do not move at all" and the only
    /// way to know whether a change did anything. Every column is a
    /// peak-to-peak excursion across a whole cycle, so a figure that holds a
    /// pose reads zero however contorted the pose is.
    ///
    /// ```text
    /// cargo test --lib measure_locomotion -- --ignored --nocapture
    /// ```
    #[test]
    #[ignore = "prints; run by hand when the gait changes"]
    fn measure_locomotion() {
        const STEPS: usize = 48;
        println!(
            "  {:<22} {:>8} {:>8} {:>8} {:>8} {:>8} {:>8}",
            "gait", "boot cm", "lift cm", "glove cm", "crown cm", "chest °", "hips °"
        );
        for (name, speed, course) in [
            ("walk forward 1.0", 1.0, Vec2::new(0.0, 1.0)),
            ("walk forward 1.4", 1.4, Vec2::new(0.0, 1.0)),
            ("jog forward 3.0", 3.0, Vec2::new(0.0, 1.0)),
            ("sprint 6.0", 6.0, Vec2::new(0.0, 1.0)),
            ("side-step 1.0", 1.0, Vec2::new(1.0, 0.0)),
            ("side-step 1.4", 1.4, Vec2::new(1.0, 0.0)),
            ("side-step 2.2", 2.2, Vec2::new(1.0, 0.0)),
            ("backpedal 1.4", 1.4, Vec2::new(0.0, -1.0)),
            ("backpedal 2.5", 2.5, Vec2::new(0.0, -1.0)),
        ] {
            // The course a keeper is actually left with at this speed: his
            // legs turn onto his run as he gets going, so a pure side-step at
            // four metres a second is a gait nobody has. See `Actors::opening`.
            let open = Actors::opening(speed, course, true);
            let underfoot = Actors::underfoot(course, open);
            let mut gait = travelling(
                (speed / Actors::SPRINT).clamp(0.0, 1.0),
                underfoot.x,
                underfoot.y,
                Actors::stride_of(7, speed, underfoot).1,
            );
            gait.open = open;
            gait.set = 1.0;
            let mut low = [f32::MAX; 11];
            let mut high = [f32::MIN; 11];
            for step in 0..STEPS {
                gait.phase = step as f32 * TAU / STEPS as f32;
                gait.idle = (gait.phase * 0.5).rem_euclid(TAU);
                let torso = step_of(Limb::Torso, 0.0, Vec3::new(0.0, Physique::HIP, 0.0), gait);
                let pelvis = step_of(Limb::Pelvis, 0.0, Vec3::new(0.0, Physique::HIP, 0.0), gait);
                let boot = boot(1.0, gait);
                // ⚠ The glove is measured on ALL THREE axes and not on the
                // one he is travelling along. With his forearms up in front
                // of him the arm points forward, so what the step does to a
                // glove is mostly move it UP AND DOWN — the same trap
                // [`Joint::SAVE_ACROSS`] documents about rolling an arm that
                // is held out in front, and reading `z` alone reported a
                // moving hand as a still one.
                let hand = glove(1.0, gait);
                let seen = [
                    // The boot, on whichever axis he is travelling along.
                    boot.z * underfoot.y.abs() + boot.x * underfoot.x.abs(),
                    boot.y,
                    hand.x,
                    hand.y,
                    hand.z,
                    crown(gait).y,
                    torso.rotation.to_euler(EulerRot::YXZ).0,
                    torso.rotation.to_euler(EulerRot::YXZ).1,
                    torso.rotation.to_euler(EulerRot::YXZ).2,
                    pelvis.rotation.to_euler(EulerRot::YXZ).0,
                    pelvis.rotation.to_euler(EulerRot::YXZ).2,
                ];
                for (index, value) in seen.into_iter().enumerate() {
                    low[index] = low[index].min(value);
                    high[index] = high[index].max(value);
                }
            }
            let span = |index: usize| high[index] - low[index];
            println!(
                "  {name:<22} {:>8.1} {:>8.1} {:>8.1} {:>8.1} {:>8.1} {:>8.1}",
                span(0) * 100.0,
                span(1) * 100.0,
                span(2).max(span(3)).max(span(4)) * 100.0,
                span(5) * 100.0,
                span(6).max(span(7)).max(span(8)).to_degrees(),
                span(9).max(span(10)).to_degrees(),
            );
        }
    }

    /// A keeper who has gathered the ball holds it where the viewer draws it.
    ///
    /// [`Physique::CRADLE`] is not a free choice — it is worked down the arm
    /// from the two cradle angles, and the ball is drawn there rather than at
    /// its recorded position. If the arms and the constant ever part company,
    /// the gloves close on empty air.
    #[test]
    fn the_cradle_is_where_the_gloves_are() {
        let mut gait = still();
        gait.carry = 1.0;
        let between = (glove(-1.0, gait) + glove(1.0, gait)) * 0.5;
        assert!(
            between.distance(Physique::CRADLE) < 0.16,
            "ball drawn at {:?}, gloves meet at {between:?}",
            Physique::CRADLE
        );
    }

    /// And the same for a ball claimed at full stretch, which is drawn at
    /// [`Physique::catch`] instead — out at the end of the arms rather than
    /// against a chest that is nowhere near it.
    #[test]
    fn the_catch_is_where_the_gloves_are() {
        let mut gait = still();
        gait.reach = 1.0;
        gait.stretch = 1.0;
        gait.dive = 1.0;
        gait.claimed = 1.0;
        for lead in [-1.0f32, 0.0, 1.0] {
            gait.lead = lead;
            let between = (glove(-1.0, gait) + glove(1.0, gait)) * 0.5;
            let drawn = Physique::catch(lead);
            assert!(
                between.distance(drawn) < 0.13,
                "lead {lead}: ball drawn at {drawn:?}, gloves meet at {between:?}"
            );
            // Both hands are on it, not half a metre either side of it.
            assert!(
                glove(-1.0, gait).distance(glove(1.0, gait)) < 0.22,
                "lead {lead}: gloves never close"
            );
        }
        // And the two hold points are a long way apart, which is the entire
        // reason for having both.
        assert!(Physique::catch(0.0).distance(Physique::CRADLE) > 0.5);
    }

    /// Full stretch finishes above the crown of his head with the gloves
    /// properly apart, which is the whole point of leaving the ground: he is
    /// covering an area, not catching a pass.
    #[test]
    fn the_reach_goes_over_his_head() {
        let mut gait = still();
        gait.reach = 1.0;
        gait.stretch = 1.0;
        gait.dive = 1.0;
        let hands = glove(1.0, gait);
        let crown = crown(gait);
        assert!(
            hands.y > crown.y,
            "gloves at {hands:?} below crown {crown:?}"
        );
        assert!(
            glove(-1.0, gait).distance(glove(1.0, gait)) > 0.5,
            "gloves converging: {:?} and {hands:?}",
            glove(-1.0, gait)
        );
        // Outside the shoulders, not tucked in between them.
        assert!(hands.x.abs() > Physique::SHOULDER_SPREAD);
    }

    /// The two arms in a lateral dive do different things. Both at full
    /// stretch is the pose off the front of a cereal box.
    #[test]
    fn a_lateral_dive_has_a_leading_arm() {
        let mut gait = still();
        gait.reach = 1.0;
        gait.stretch = 1.0;
        gait.dive = 1.0;
        gait.lead = 1.0;
        let (trail, lead) = (glove(-1.0, gait), glove(1.0, gait));
        // Further along his own up-axis — which, once the carriage has rolled
        // him onto his side, is further across the goal: the top arm going
        // through the ball while the bottom one stays out for balance.
        assert!(
            lead.y - trail.y > 0.12,
            "arms level: lead {lead:?} trail {trail:?}"
        );
        let hips = Vec3::new(0.0, Physique::HIP, 0.0);
        assert!(
            hips.distance(lead) - hips.distance(trail) > 0.10,
            "arms equally extended: {} vs {}",
            hips.distance(lead),
            hips.distance(trail)
        );
        // A dive straight down the pitch keeps them square, because it is a
        // smother at a striker's feet and has no leading side.
        gait.lead = 0.0;
        assert!((glove(-1.0, gait).y - glove(1.0, gait).y).abs() < 1e-3);
    }

    /// The legs scissor with it: the leg he pushed off finishes straight and
    /// trailing, the far one folds up over it.
    #[test]
    fn a_lateral_dive_has_a_trailing_leg() {
        let mut gait = still();
        gait.dive = 1.0;
        gait.stretch = 1.0;
        gait.lead = 1.0;
        // Measured as how far each boot ends up from its own hip, because the
        // fold is a leg getting SHORTER: comparing heights only catches it
        // once the body is already over, and the body goes over on the
        // carriage rather than here.
        let hip = |side: f32| Vec3::new(side * Physique::HIP_SPREAD, Physique::HIP, 0.0);
        let folded = hip(-1.0).distance(boot(-1.0, gait));
        let straight = hip(1.0).distance(boot(1.0, gait));
        assert!(
            straight - folded > 0.15,
            "legs together: folded {folded} straight {straight}"
        );
        // The straight one is the one he pushed off, so it is as long as a
        // standing leg.
        assert!((straight - hip(1.0).distance(boot(1.0, still()))).abs() < 0.02);
    }

    /// A keeper who has gone over comes down with it.
    ///
    /// Rotating a body about a pivot fixed at standing hip height leaves him
    /// horizontal in mid-air with his boots half a metre off the grass, and
    /// then lands him there — which is most of what stopped a save reading as
    /// a save.
    #[test]
    fn going_over_brings_him_down() {
        assert!(Carriage::placed(0.0, 0.0, 0.0).translation.length() < 1e-5);

        // Flat across the goal at the moment of landing: no recorded lift
        // left to hold him up.
        let flat = Carriage::placed(0.0, -Actors::SPRAWL_ANGLE, 0.0);
        let hips = flat.transform_point(Vec3::new(0.0, Physique::HIP, 0.0));
        assert!(
            hips.y < 0.40,
            "hips still at {} m with the body flat",
            hips.y
        );
        assert!(hips.y > 0.15, "hips through the turf at {} m", hips.y);

        // And nothing on him ends up under the grass at any point of the
        // settle. Swept rather than sampled at the end, because the landing
        // is a quarter of a second long: the carriage walks from the angle he
        // arrived at to the angle of the ground while the limbs walk from
        // full stretch into the heap, and the two do NOT arrive together.
        // The carriage is stepped exactly as `PlayerActor::topple` steps it;
        // the LIMBS are held at full extension the whole way, which is the
        // harder case — the animator gives that back as he lands, so anything
        // clean here is clean there.
        let flying = Actors::SPRAWL_ANGLE;
        let committed = Actors::ease(
            (flying - Actors::GOES_OVER.0) / (Actors::GOES_OVER.1 - Actors::GOES_OVER.0),
        );
        for step in 0..=8 {
            let settling = step as f32 / 8.0;
            let over = flying + (FRAC_PI_2 - flying) * settling * committed;
            let carriage = Carriage::placed(0.0, -over, 0.0);
            let mut gait = still();
            gait.dive = 1.0;
            gait.stretch = 1.0;
            gait.grounded = settling;
            gait.lead = 1.0;
            // What `PlayerActor::gait` hands the arms across a landing: full
            // stretch on arrival, given back as he comes down on them. A dive
            // with the arms already at his sides is not a state the animator
            // can produce, and asserting against one measures nothing.
            gait.reach = 1.0 - settling;
            // Mid-landing a limb is allowed to be IN the turf. He arrives at
            // 79° with his arms spread across the goal, which puts the lead
            // glove BELOW his own body — correctly: it is the first thing to
            // touch the grass — and the recorded lift that was holding it up
            // snaps to zero the tick the engine's `fall` clamps it. Measured
            // across this sweep the worst of it is 0.10 m for about 0.13 s,
            // and the alternative is carrying the whole body high enough that
            // its extremes never reach the turf, which is the floating this
            // pass exists to remove. The pose he then HOLDS is the one that
            // has to be clean: a third of a second after a save, the better
            // part of four after a goal.
            let floor = if settling < 1.0 { -0.11 } else { -0.005 };
            for (what, part) in [
                ("left boot", boot(-1.0, gait)),
                ("right boot", boot(1.0, gait)),
                ("crown", crown(gait)),
                ("left glove", glove(-1.0, gait)),
                ("right glove", glove(1.0, gait)),
            ] {
                let world = carriage.transform_point(part);
                assert!(
                    world.y > floor,
                    "his {what} is {:.3} m under the grass at {:.0}% of the settle",
                    -world.y,
                    settling * 100.0
                );
            }
        }
    }

    /// Two axes of topple settle him as far as either one alone: a dive half
    /// across the goal and half up the pitch is just as horizontal.
    #[test]
    fn both_axes_of_topple_settle_him() {
        let hips = |pitch: f32, roll: f32| {
            Carriage::placed(pitch, roll, 0.0)
                .transform_point(Vec3::new(0.0, Physique::HIP, 0.0))
                .y
        };
        let sideways = hips(0.0, -1.4);
        let forwards = hips(1.4, 0.0);
        // Two axes that compose to the same tilt: cos(0.99)² ≈ cos(1.44).
        let diagonal = hips(0.99, -0.99);
        assert!((sideways - forwards).abs() < 1e-4);
        assert!(
            (diagonal - sideways).abs() < 0.05,
            "diagonal {diagonal} vs square {sideways}"
        );
        // And standing up costs him nothing.
        assert!((hips(0.0, 0.0) - Physique::HIP).abs() < 1e-5);
    }

    /// The set is a real crouch, so it costs real height — and the drop that
    /// pays for it has to leave his boots on the grass.
    #[test]
    fn the_set_keeps_his_boots_down() {
        let standing = boot(1.0, still());
        let mut gait = still();
        gait.set = 1.0;
        let crouched = boot(1.0, gait);
        assert!(
            (crouched.y - standing.y).abs() < 0.015,
            "boots move {} m into the set",
            crouched.y - standing.y
        );
        // And he really is lower: the crown comes down with the knees.
        assert!(crown(gait).y < crown(still()).y - 0.03);
    }

    /// **His hands go to the ball.**
    ///
    /// The save made on his feet is the one a keeper makes most often —
    /// measured, 84% of the balls arriving at him at pace — and the rig drew
    /// none of it: nothing moved until the ball was already in the hold band,
    /// which is to say until after it had stopped. Asserted as POSITIONS,
    /// like every other pose here: an angle at a shoulder is impossible to
    /// argue about, and "his gloves are by his knees for a ball over his
    /// head" is not.
    #[test]
    fn a_save_puts_his_gloves_on_the_ball() {
        let hands = |aim: Vec2| {
            let gait = saving(aim, 0.0);
            (glove(-1.0, gait) + glove(1.0, gait)) * 0.5
        };
        let low = hands(Vec2::new(0.0, -1.0));
        let chest = hands(Vec2::ZERO);
        let high = hands(Vec2::new(0.0, 1.0));
        assert!(
            low.y < 0.60,
            "he does not go down to one at his boots: gloves at {:.2} m",
            low.y
        );
        assert!(
            high.y > 1.85,
            "he does not go up to one over his head: gloves at {:.2} m",
            high.y
        );
        assert!(
            low.y < chest.y && chest.y < high.y,
            "the reach does not track the ball up: {:.2} / {:.2} / {:.2} m",
            low.y,
            chest.y,
            high.y
        );
        // And out in front of him rather than tucked against his chest —
        // a keeper meets the ball, he does not wait for it.
        assert!(
            chest.z > 0.25,
            "his hands are at his own chest, not in front of it: {:.2} m",
            chest.z
        );

        // Across him, and the NEAR arm leads: two arms travelling the same
        // distance is the superman, and rendered it is a man pointing at
        // something rather than a keeper saving anything.
        for wing in [-1.0_f32, 1.0] {
            let gait = saving(Vec2::new(wing, 0.0), 0.0);
            let near = glove(wing, gait).x * wing;
            let far = glove(-wing, gait).x * wing;
            assert!(
                near > 0.55,
                "the near glove does not go across him: {near:.2} m"
            );
            assert!(
                far < near - 0.30,
                "both arms travel the same way: near {near:.2} m, far {far:.2} m"
            );
        }
    }

    /// A parry is not a catch: the hands stay apart and the arms stay long,
    /// because the point of one is a surface and the point of the other is a
    /// pair of hands.
    #[test]
    fn a_parry_does_not_close_his_hands() {
        let spread = |parry: f32| {
            let gait = saving(Vec2::new(0.3, 0.2), parry);
            glove(1.0, gait).distance(glove(-1.0, gait))
        };
        assert!(
            spread(1.0) > spread(0.0) + 0.10,
            "a parry closes his hands as much as a catch does: {:.2} m against {:.2} m",
            spread(1.0),
            spread(0.0)
        );
    }

    /// **A keeper's set position is a BENT arm.**
    ///
    /// The one number behind *"he does nothing but stick them out"*: at
    /// −0.62 and −1.10 there was 135° between the two bones of his arm, so
    /// the ready position was a man reaching for something at the full
    /// length of his reach. A goalkeeper's is nearly a right angle, with his
    /// hands in front of his waist where they can go to either corner.
    ///
    /// Asserted as the geometry rather than as the constants: the angle at
    /// the elbow, and where that leaves the gloves against his own hips.
    #[test]
    fn the_set_bends_his_arms() {
        let mut gait = still();
        gait.set = 1.0;
        let shoulder = Vec3::new(Physique::SHOULDER_SPREAD, Physique::SHOULDER, 0.0);
        let arm = step(Limb::Torso, 0.0, Vec3::new(0.0, Physique::HIP, 0.0), gait)
            * step(Limb::Shoulder, 1.0, shoulder, gait);
        let elbow = arm
            * step(
                Limb::Elbow,
                1.0,
                Vec3::new(0.0, -Physique::UPPER_ARM, 0.0),
                gait,
            );
        let hand = glove(1.0, gait);

        let upper = (elbow.translation - arm.translation).normalize();
        let fore = (hand - elbow.translation).normalize();
        let bend = upper.dot(fore).acos().to_degrees();
        assert!(
            (70.0..115.0).contains(&bend),
            "his set arm is bent {bend:.0}°, which is not a goalkeeper's"
        );
        // Hands in front of his waist, not at arm's length — and outside his
        // own hips, where his weight is.
        assert!(
            (1.10..1.36).contains(&hand.y),
            "his gloves are at {:.2} m, which is not his waist",
            hand.y
        );
        assert!(
            (0.24..0.50).contains(&hand.z),
            "his gloves are {:.2} m in front of him",
            hand.z
        );
        assert!(hand.x > Physique::HIP_SPREAD, "his elbows are not out");
    }

    /// **A hand is open or it is closed, and until now it was neither.**
    ///
    /// The five digits were welded at a fixed splay, so a keeper spreading
    /// himself at a shot, punching a cross away and cradling a ball he had
    /// caught all had the identical hand on the end of the arm.
    ///
    /// Measured as how far the fingertip reaches DOWN THE HAND, in the
    /// wrist's own frame — the straight-line distance back to the knuckle
    /// will not do it, because a fully folded finger has curled round and is
    /// most of its own length away again, just in another direction.
    #[test]
    fn his_hands_open_and_shut() {
        let reach = |gait: Gait| {
            Physique::hand(1.0, gait)
                .to_matrix()
                .inverse()
                .transform_point3(fingertip(1.0, 1, gait))
                .y
        };
        let mut set = still();
        set.set = 1.0;
        let mut holding = still();
        holding.carry = 1.0;
        let open = reach(set);
        let fist = reach(punching(Vec2::new(0.3, 0.2)));
        let parry = reach(saving(Vec2::new(0.3, 0.2), 1.0));
        assert!(
            parry < -0.16,
            "an ordinary parry has collapsed into a fist: {parry:.3}"
        );
        let cradle = reach(holding);
        assert!(
            open < -0.165,
            "a set keeper's fingers are not out: they reach {open:.3} m down his hand"
        );
        assert!(
            fist > -0.075,
            "a punch is not a fist: the fingers still reach {fist:.3} m"
        );
        // …and a ball he has caught is held between the two, which is what
        // a hand round a ball is.
        assert!(
            (open + 0.020..fist - 0.020).contains(&cradle),
            "a cradled ball is not held in a curled hand: {cradle:.3} m against {fist:.3} and {open:.3}"
        );
        // Nobody stands about with a flat hand either.
        assert!(
            reach(still()) > open + 0.010,
            "his hand is flat open doing nothing: {:.3} m",
            reach(still())
        );
    }

    /// …and spreading them is a separate thing from opening them: a keeper
    /// covering his goal FANS his fingers, and a man walking back to his line
    /// with an open hand does not.
    #[test]
    fn a_keeper_spreads_his_fingers_at_a_shot() {
        let span = |gait: Gait| fingertip(1.0, 0, gait).distance(fingertip(1.0, 3, gait));
        let mut set = still();
        set.set = 1.0;
        assert!(
            span(set) > span(still()) + 0.02,
            "the set does not spread his hand: {:.3} m against {:.3} m",
            span(set),
            span(still())
        );
        assert!(
            span(diving(1.0, 1.0, 1.0)) > span(still()) + 0.02,
            "he goes full length with a hand he uses to carry shopping"
        );
        // A fist has no span at all — the fingers converge as they close,
        // which is the term that keeps a punch from being a spread paddle
        // folded over.
        let punch = punching(Vec2::new(0.3, 0.2));
        assert!(
            span(punch) < span(set) * 0.75,
            "his fist is still fanned: {:.3} m against {:.3} m",
            span(punch),
            span(set)
        );
    }

    #[test]
    fn thumbs_oppose_the_fingers_and_mirror_between_hands() {
        let mut open = still();
        open.set = 1.0;
        let fist = punching(Vec2::ZERO);
        let local_tip = |side, digit, gait| {
            Physique::hand(side, gait)
                .to_matrix()
                .inverse()
                .transform_point3(fingertip(side, digit, gait))
        };
        let open_thumb = local_tip(1.0, 4, open);
        let closed_thumb = local_tip(1.0, 4, fist);
        assert!(
            closed_thumb.x > open_thumb.x + 0.035,
            "thumb stays beside the hand instead of opposing it"
        );
        for gait in [
            open,
            fist,
            Gait {
                carry: 1.0,
                ..still()
            },
        ] {
            for digit in 0..5 {
                let left = local_tip(-1.0, digit, gait);
                let right = local_tip(1.0, digit, gait);
                assert!(
                    left.distance(Vec3::new(-right.x, right.y, right.z)) < 0.001,
                    "digit {digit} is not mirrored"
                );
            }
        }
    }

    #[test]
    fn parrying_hand_keeps_distinct_extended_fingers_through_contact() {
        let mut gait = saving(Vec2::new(0.7, 0.4), 1.0);
        for recoil in [0.0, 0.3, 0.7, 1.0] {
            gait.save_recoil = recoil;
            for side in [-1.0, 1.0] {
                for digit in 0..3 {
                    let gap =
                        fingertip(side, digit, gait).distance(fingertip(side, digit + 1, gait));
                    assert!(gap > 0.028, "parry fingers merge: {gap:.3}");
                }
                let middle = Physique::hand(side, gait)
                    .to_matrix()
                    .inverse()
                    .transform_point3(fingertip(side, 1, gait));
                assert!(middle.y < -0.17, "a parry folds away its fingers");
            }
        }
    }

    #[test]
    fn closing_the_hand_has_no_fingertip_or_thumb_pops() {
        for side in [-1.0, 1.0] {
            let mut previous = [Vec3::ZERO; 5];
            for step in 0..=120 {
                let gait = Gait {
                    punch: step as f32 / 120.0,
                    ..saving(Vec2::ZERO, 1.0)
                };
                for (digit, last) in previous.iter_mut().enumerate() {
                    let tip = fingertip(side, digit, gait);
                    if step > 0 {
                        assert!(
                            tip.distance(*last) < 0.008,
                            "digit {digit} pops while closing"
                        );
                    }
                    *last = tip;
                }
            }
        }
    }

    /// **Hands on the hips is a pose this rig could not reach**, and the
    /// note saying so is a year older than the yaw that fixed it.
    ///
    /// It was dropped in August 2026 because with the elbow out the forearm
    /// could only point forward and OUT — what it drew was a man holding an
    /// invisible tray. What was missing was a rotation about the arm's own
    /// long axis, which the standing save later added at the shoulder
    /// ([`Joint::SAVE_ACROSS`]); composed INNERMOST it turns the plane the
    /// elbow bends in without moving the upper arm at all.
    ///
    /// So the assertion is the one the note failed: the wrist has to arrive
    /// on the crest of his hip. Outside the shorts, at hip height, and
    /// beside him rather than in front.
    #[test]
    fn his_hands_reach_his_own_hips() {
        let gait = on_his_hips();
        let wrist = glove(1.0, gait);
        assert!(
            (0.85..1.06).contains(&wrist.y),
            "his hand is at {:.2} m, which is not his hip",
            wrist.y
        );
        assert!(
            (0.12..0.26).contains(&wrist.x),
            "his hand is {:.2} m across: it is not ON his hip",
            wrist.x
        );
        assert!(
            wrist.z.abs() < 0.16,
            "his hand is {:.2} m in front of him, which is the tray again",
            wrist.z
        );
        // …and the elbow is OUT, which is the whole silhouette of the pose.
        let shoulder = Vec3::new(Physique::SHOULDER_SPREAD, Physique::SHOULDER, 0.0);
        let elbow = (step(Limb::Torso, 0.0, Vec3::new(0.0, Physique::HIP, 0.0), gait)
            * step(Limb::Shoulder, 1.0, shoulder, gait))
        .transform_point(Vec3::new(0.0, -Physique::UPPER_ARM, 0.0));
        assert!(
            elbow.x > wrist.x + 0.08,
            "his elbows are not out: elbow {:.2}, wrist {:.2}",
            elbow.x,
            wrist.x
        );
    }

    /// **And bent double, his hands land on his knees** — with both boots
    /// still on the grass.
    ///
    /// ⚠ The knee is the half that goes wrong twice. Bending it alone swings
    /// the shin BACKWARD and lifts the boot off the turf, because the legs
    /// hang from the hips and there is nothing under them; so the hip has to
    /// flex with it, and then the pair of them shorten the leg and the body
    /// has to pay the difference. Same bookkeeping as [`Joint::SET_DROP`],
    /// four times the size.
    #[test]
    fn bent_double_he_puts_his_hands_on_his_knees() {
        let gait = doubled_over();
        let hip = Vec3::new(Physique::HIP_SPREAD, Physique::HIP, 0.0);
        let knee =
            step(Limb::Hip, 1.0, hip, gait).transform_point(Vec3::new(0.0, -Physique::THIGH, 0.0));
        let wrist = glove(1.0, gait);
        assert!(
            wrist.distance(knee) < 0.16,
            "his hand is {:.2} m from his knee: hand {wrist:?}, knee {knee:?}",
            wrist.distance(knee)
        );
        // He really is bent over — the crown comes forward, not just down.
        let crown = crown(gait);
        assert!(
            crown.z > 0.30 && crown.y < 1.35,
            "he is not bent double: crown at {crown:?}"
        );
        for side in [-1.0f32, 1.0] {
            let sole = boot(side, gait).y;
            assert!(
                (sole - boot(side, still()).y).abs() < 0.03,
                "his boot moves {:.3} m bending over",
                sole - boot(side, still()).y
            );
        }
    }

    /// **The four reactions are four pictures**, which is the whole reason
    /// they are picked rather than blended: the interpolation between a man
    /// with his hands on his head and one bent over his knees is a man doing
    /// neither.
    #[test]
    fn conceding_has_four_different_answers() {
        // The WRIST and the ELBOW together, because half of what separates
        // these is where the elbows are: a man with his hands on his hips
        // has his wrists barely a hand's width from where they would hang
        // anyway, and the picture is the two triangles either side of him.
        let arm = |gait: Gait| {
            let shoulder = Vec3::new(Physique::SHOULDER_SPREAD, Physique::SHOULDER, 0.0);
            let elbow = (step(Limb::Torso, 0.0, Vec3::new(0.0, Physique::HIP, 0.0), gait)
                * step(Limb::Shoulder, 1.0, shoulder, gait))
            .transform_point(Vec3::new(0.0, -Physique::UPPER_ARM, 0.0));
            (glove(1.0, gait), elbow)
        };
        let hands = [
            ("head", arm(slumped(1.0))),
            ("hips", arm(on_his_hips())),
            ("knees", arm(doubled_over())),
            ("hanging", arm(slumped(0.0))),
        ];
        for (i, (one, first)) in hands.iter().enumerate() {
            for (other, second) in &hands[i + 1..] {
                let apart = first.0.distance(second.0) + first.1.distance(second.1);
                assert!(
                    apart > 0.24,
                    "{one} and {other} are the same picture: {apart:.2} m of arm between them"
                );
            }
        }
    }

    /// **A keeper with nothing to do organises people**, and pointing is the
    /// one gesture in football where the four fingers do different things:
    /// the index goes straight and the rest shut.
    ///
    /// One arm, too. Which one is the SIGN of [`Gait::pointing`], so a
    /// signal that moved both would be a keeper hailing a taxi.
    #[test]
    fn he_points_with_one_arm_and_one_finger() {
        let mut gait = still();
        gait.pointing = 1.0;
        let out = glove(1.0, gait);
        let down = glove(-1.0, gait);
        assert!(
            out.y > down.y + 0.35,
            "both arms went: {:.2} m against {:.2} m",
            out.y,
            down.y
        );
        assert!(
            out.z > 0.25 && out.x > 0.30,
            "he is not pointing at anything: {out:?}"
        );
        // The index is out past the rest of the hand; the others are shut.
        let along = |digit: usize| {
            Physique::hand(1.0, gait)
                .to_matrix()
                .inverse()
                .transform_point3(fingertip(1.0, digit, gait))
                .y
        };
        assert!(
            along(0) < -0.16,
            "his index finger is not out: it reaches {:.3} m",
            along(0)
        );
        for shut in 1..4 {
            assert!(
                along(shut) > -0.09,
                "finger {shut} is still out at {:.3} m behind a pointed one",
                along(shut)
            );
        }
    }

    /// …and urging his defence up puts his gloves in front of his CHEST,
    /// where a clap happens, rather than in front of his face, where
    /// surrender does. They come together and apart on the idle clock.
    #[test]
    fn urging_claps_his_gloves_in_front_of_him() {
        let at = |idle: f32| {
            let mut gait = still();
            gait.urging = 1.0;
            gait.idle = idle;
            (glove(-1.0, gait), glove(1.0, gait))
        };
        let (left, right) = at(0.0);
        for hand in [left, right] {
            assert!(
                (1.15..1.45).contains(&hand.y),
                "his gloves are at {:.2} m: that is his face, not his chest",
                hand.y
            );
            assert!(
                hand.z > 0.20,
                "his gloves are not in front of him: {hand:?}"
            );
        }
        // Two beats: the widest and the narrowest of one clap.
        let mut apart: Vec<f32> = (0..24)
            .map(|step| {
                let (left, right) = at(step as f32 * TAU / 24.0);
                left.distance(right)
            })
            .collect();
        apart.sort_by(f32::total_cmp);
        assert!(
            apart[apart.len() - 1] - apart[0] > 0.10,
            "his hands never meet: {:.2}–{:.2} m apart",
            apart[0],
            apart[apart.len() - 1]
        );
        assert!(
            apart[0] < 0.20,
            "his gloves never actually clap: closest {:.2} m",
            apart[0]
        );
    }

    /// And whatever he is reaching for, his boots stay on the grass. Going
    /// down to a ball at his feet costs real height — the knees bend and the
    /// waist folds — and if the drop that pays for it and the pose that
    /// spends it ever part company he sinks into the turf.
    #[test]
    fn a_save_keeps_his_boots_on_the_grass() {
        let flat = boot(1.0, still()).y;
        for aim in [
            Vec2::new(0.0, -1.0),
            Vec2::new(1.0, -0.6),
            Vec2::new(-1.0, 0.0),
            Vec2::new(0.0, 1.0),
        ] {
            for side in [-1.0_f32, 1.0] {
                let sole = boot(side, saving(aim, 0.0)).y;
                assert!(
                    (sole - flat).abs() < 0.05,
                    "his {} boot moves {:.3} m saving one at ({:.1}, {:.1})",
                    if side < 0.0 { "left" } else { "right" },
                    sole - flat,
                    aim.x,
                    aim.y
                );
            }
        }
    }

    /// **A set keeper is never still, and he never has both feet in the
    /// air.**
    ///
    /// The little step on the spot is what makes him read as a man about to
    /// move rather than a man standing there — and because the two legs are
    /// half a cycle apart, it costs no height and nothing has to be paid for
    /// it. Both halves are asserted: that a foot really does come up, and
    /// that the other one is always down.
    #[test]
    fn a_set_keeper_dances_on_his_toes() {
        let flat = boot(1.0, still()).y;
        let mut lifted = 0.0_f32;
        for step in 0..64 {
            let mut gait = still();
            gait.set = 1.0;
            gait.idle = step as f32 * TAU / 64.0;
            let (left, right) = (boot(-1.0, gait).y, boot(1.0, gait).y);
            lifted = lifted.max((left - flat).max(right - flat));
            assert!(
                (left - flat).min(right - flat) < 0.012,
                "both boots are off the grass at idle {:.2}: {:.3} m and {:.3} m",
                gait.idle,
                left - flat,
                right - flat
            );
        }
        assert!(
            lifted > 0.02,
            "his feet never leave the grass — the set is a statue again ({lifted:.3} m)"
        );
    }

    /// **A split-step is the set position, off the ground** — not a dive.
    ///
    /// The engine hops a keeper a few centimetres on the tick a shot is
    /// struck, on the same height axis as the dive, and read as a dive it
    /// threw both arms out and killed the run cycle over a two-inch bounce.
    /// What a keeper actually does up there is nothing with his arms — the
    /// gloves stay exactly where the set put them — and a little with his
    /// legs, which gather under him. Asserted as positions: the glove is
    /// where the set has it, and the boot has come up under him because a
    /// folded leg is a shorter one.
    #[test]
    fn a_split_step_keeps_his_gloves_up_and_gathers_his_legs() {
        let mut set = still();
        set.set = 1.0;
        let mut hopping = set;
        hopping.hop = 1.0;
        for side in [-1.0, 1.0] {
            let (held, up) = (glove(side, set), glove(side, hopping));
            assert!(
                (held - up).length() < 0.03,
                "the hop moved his glove {:.3} m out of the set",
                (held - up).length()
            );
        }
        let (flat, tucked) = (boot(1.0, set).y, boot(1.0, hopping).y);
        assert!(
            tucked > flat + 0.03,
            "his legs do not gather under him on the hop ({flat:.3} → {tucked:.3})"
        );
        assert!(
            (boot(1.0, hopping).y - boot(-1.0, hopping).y).abs() < 0.01,
            "a two-footed hop with the feet at different heights"
        );
    }

    /// **…and the landing is a deeper crouch with both boots on the grass.**
    ///
    /// The absorb bends the knees past the set, and a bent leg is a shorter
    /// one — so unless the hips come down by exactly what the legs give up,
    /// the boots hang in the air or go through the pitch. Swept across the
    /// whole ramp rather than tested at the end, because the drop is paid
    /// linearly against a slerp and the two only have to agree to a
    /// centimetre. Same bookkeeping [`Joint::SET_DROP`] does for the set.
    #[test]
    fn the_landing_keeps_his_boots_on_the_grass() {
        let mut set = still();
        set.set = 1.0;
        let crown_set = crown(set).y;
        for tenth in 0..=10 {
            let mut gait = set;
            gait.land = tenth as f32 / 10.0;
            for side in [-1.0, 1.0] {
                // Against the SET's own boot rather than a man standing
                // straight: the landing is a deepening of that stance, and
                // what it must not do is move the sole the set planted.
                let sole = boot(side, gait).y - boot(side, set).y;
                assert!(
                    sole.abs() < 0.012,
                    "landing at {:.1} a boot is {:.1} cm off where the set planted it",
                    gait.land,
                    sole * 100.0
                );
            }
        }
        let mut landed = set;
        landed.land = 1.0;
        assert!(
            crown(landed).y < crown_set - 0.02,
            "the landing is no deeper than the set ({:.3} against {crown_set:.3})",
            crown(landed).y
        );
    }

    /// The extension is a ramp and not a switch: a keeper halfway through a
    /// flight is halfway out of it. This is the whole difference between a
    /// dive and a photograph of one.
    #[test]
    fn the_extension_opens_out() {
        let mut gait = still();
        gait.dive = 1.0;
        gait.reach = 1.0;
        let mut reach_at = |stretch: f32| {
            gait.stretch = stretch;
            glove(1.0, gait).y
        };
        let (gathered, half, full) = (reach_at(0.0), reach_at(0.5), reach_at(1.0));
        assert!(
            full - gathered > 0.30,
            "no extension at all: {gathered} to {full}"
        );
        assert!(
            half > gathered + 0.08 && half < full - 0.08,
            "not a ramp: {gathered} / {half} / {full}"
        );
    }

    /// An outfielder leaving the ground is heading a ball, not saving one:
    /// he tucks his knees and keeps his arms out for balance, and he does not
    /// go over.
    #[test]
    fn a_header_is_not_a_dive() {
        let mut gait = still();
        gait.keeper = 0.0;
        gait.jump = 1.0;
        assert!(
            boot(1.0, gait).y > boot(1.0, still()).y + 0.15,
            "knees not tucked: {:?}",
            boot(1.0, gait)
        );
        let hands = glove(1.0, gait);
        assert!(hands.y < crown(gait).y, "outfielder reaching like a keeper");
        assert!(hands.x.abs() > glove(1.0, still()).x.abs(), "arms not out");
    }

    /// A jumping outfielder does not go over, whatever he does in the air —
    /// the sprawl is a keeper's alone, and the tip that drives it is never
    /// written for anybody else.
    #[test]
    fn only_a_keeper_sprawls() {
        let mut gait = still();
        gait.jump = 1.0;
        assert_eq!(gait.dive, 0.0);
        assert_eq!(gait.stretch, 0.0);
        assert_eq!(gait.reach, 0.0);
    }

    /// A kick is a leg going somewhere. The whole point of the swing is that
    /// the boot travels: back behind him, through the ball, and up the other
    /// side.
    #[test]
    fn the_boot_travels_through_the_ball() {
        // Sampled inside the swing rather than at its ends, where the pose
        // is deliberately handed back to the run cycle.
        let back = boot(1.0, kicking(-0.8));
        let contact = boot(1.0, kicking(0.0));
        let through = boot(1.0, kicking(0.8));

        // Behind him at the top of the backswing, in front of him at contact.
        assert!(back.z < -0.35, "no backswing: {back:?}");
        assert!(contact.z > 0.45, "no contact: {contact:?}");
        assert!(
            contact.z - back.z > 0.9,
            "the boot barely moves: {back:?} to {contact:?}"
        );
        // And still rising afterwards — a struck ball is hit through, not at.
        assert!(
            through.y > contact.y + 0.1,
            "no follow through: {contact:?} to {through:?}"
        );
        // It is a boot, not a foot through the turf.
        for stage in [-1.0f32, -0.8, -0.5, 0.0, 0.5, 0.8, 1.0] {
            let sole = boot(1.0, kicking(stage));
            assert!(sole.y > -0.01, "boot under the grass at {stage}: {sole:?}");
        }
    }

    /// **The foot rolls.** Reaching out to land it is pulled up; driving
    /// off the back of the stride it points. A boot welded in line with its
    /// shin is what "very stiff in their movements" looks like, and it is
    /// the joint an eye reads first because it is the one touching the
    /// ground.
    ///
    /// Asserted as the toe's position rather than as the angle, for the
    /// reason every pose test here is: an angle with the wrong sign is
    /// still a plausible-looking number.
    #[test]
    fn the_foot_rolls_through_the_stride() {
        // The toe, in the ankle's own space — forward of it and level.
        let toe = Vec3::new(0.0, -0.02, 0.10);
        let at = |phase: f32| {
            let mut gait = running(1.0);
            gait.phase = phase;
            let hip = Vec3::new(Physique::HIP_SPREAD, Physique::HIP, 0.0);
            let knee = Vec3::new(0.0, -Physique::THIGH, 0.0);
            (step(Limb::Hip, 1.0, hip, gait)
                * step(Limb::Knee, 1.0, knee, gait)
                * step(Limb::Ankle, 1.0, Physique::ANKLE, gait))
            .transform_point(toe)
        };
        // Half a cycle apart: leg reaching out, then leg trailing.
        let reaching = at(FRAC_PI_2);
        let driving = at(-FRAC_PI_2);
        // Off the back of the stride the toe is pointed — lower, relative
        // to the ankle it hangs from, than when it is pulled up to land.
        let ankle_of = |phase: f32| {
            let mut gait = running(1.0);
            gait.phase = phase;
            let hip = Vec3::new(Physique::HIP_SPREAD, Physique::HIP, 0.0);
            let knee = Vec3::new(0.0, -Physique::THIGH, 0.0);
            (step(Limb::Hip, 1.0, hip, gait) * step(Limb::Knee, 1.0, knee, gait))
                .transform_point(Physique::ANKLE)
        };
        let drop_driving = ankle_of(-FRAC_PI_2).y - driving.y;
        let drop_reaching = ankle_of(FRAC_PI_2).y - reaching.y;
        assert!(
            drop_driving > drop_reaching + 0.02,
            "the foot does not roll: toe {drop_driving:.3} m below the ankle driving \
             against {drop_reaching:.3} m reaching"
        );
    }

    /// Nothing in this rig does ground contact — the body rides at a fixed
    /// hip height and the legs swing under it — so the one thing a new leg
    /// joint can break is the turf line. The foot may not dig further into
    /// the grass than the old welded boot did.
    #[test]
    fn the_rolling_foot_does_not_dig_into_the_turf() {
        let lowest = |spring: f32| {
            let mut deepest = f32::MAX;
            for step_i in 0..64 {
                let mut gait = running(1.0);
                gait.phase = step_i as f32 * TAU / 64.0;
                gait.spring = spring;
                for side in [-1.0f32, 1.0] {
                    deepest = deepest.min(boot(side, gait).y);
                }
            }
            deepest
        };
        let standing = boot(1.0, still()).y;
        assert!(
            lowest(1.14) > standing - 0.30,
            "a running foot reaches {:.3} m below where a standing one sits",
            standing - lowest(1.14)
        );
    }

    /// …and it is flat when he is standing on it, which is what lets every
    /// standing pose in this rig — the set, the cradle, the slump — carry on
    /// knowing nothing about the joint.
    #[test]
    fn a_standing_foot_is_flat() {
        let flat = step(Limb::Ankle, 1.0, Physique::ANKLE, still());
        assert!(
            flat.rotation.angle_between(Quat::IDENTITY) < 1.0e-4,
            "a standing player is up on his toes: {:?}",
            flat.rotation
        );
    }

    /// **Twenty-two players, twenty-two runs.** The squad used to share one
    /// stride length, one cycle amplitude and one idle rate, so the whole
    /// pitch ran the same animation at different speeds — which is what
    /// "lacks variety" is. The three are cut from SEPARATE hashes on
    /// purpose: taken off one, a squad has two kinds of runner in it rather
    /// than eight.
    #[test]
    fn no_two_players_run_alike() {
        use crate::players::kit::Complexion;
        let ids: Vec<u32> = (100..140).collect();
        let strides: Vec<f32> = ids.iter().map(|&id| Complexion::stride(id)).collect();
        let springs: Vec<f32> = ids.iter().map(|&id| Complexion::spring(id)).collect();
        let tempos: Vec<f32> = ids.iter().map(|&id| Complexion::tempo(id)).collect();

        let spread = |v: &[f32]| {
            let lo = v.iter().copied().fold(f32::MAX, f32::min);
            let hi = v.iter().copied().fold(f32::MIN, f32::max);
            hi - lo
        };
        assert!(
            spread(&strides) > 0.18,
            "one cadence: {:?}",
            spread(&strides)
        );
        assert!(spread(&springs) > 0.15, "one amplitude");
        assert!(spread(&tempos) > 0.20, "everybody breathes together");

        // …and independent of each other. A long strider is not
        // automatically a high-kneed one.
        let correlation = |a: &[f32], b: &[f32]| {
            let n = a.len() as f32;
            let (ma, mb) = (a.iter().sum::<f32>() / n, b.iter().sum::<f32>() / n);
            let cov: f32 = a.iter().zip(b).map(|(x, y)| (x - ma) * (y - mb)).sum();
            let va: f32 = a.iter().map(|x| (x - ma) * (x - ma)).sum::<f32>().sqrt();
            let vb: f32 = b.iter().map(|y| (y - mb) * (y - mb)).sum::<f32>().sqrt();
            (cov / (va * vb)).abs()
        };
        assert!(
            correlation(&strides, &springs) < 0.5,
            "stride and amplitude are cut from the same bits: r={}",
            correlation(&strides, &springs)
        );
        assert!(
            correlation(&springs, &tempos) < 0.5,
            "amplitude and tempo are"
        );
    }

    /// Only one leg swings. The other one is planted, taking the whole body's
    /// weight while it does.
    #[test]
    fn the_other_leg_stays_planted() {
        let gait = kicking(0.0);
        let swinging = boot(1.0, gait);
        let planted = boot(-1.0, gait);
        assert!(
            swinging.z - planted.z > 0.5,
            "both legs swinging: {swinging:?} and {planted:?}"
        );
        // Bent under him rather than straight: he is standing on it.
        assert!(
            planted.y - boot(-1.0, still()).y < 0.015,
            "standing foot floating: {planted:?}"
        );
        // He sinks over it rather than standing tall on a bent leg.
        assert!(
            crown(gait).y < crown(still()).y - 0.03,
            "no sink into the plant"
        );
        // And a left-footed kick is the mirror of a right-footed one.
        let mut left = kicking(0.0);
        left.foot = -1.0;
        let mirrored = boot(-1.0, left);
        assert!((mirrored.z - swinging.z).abs() < 1e-3);
        assert!((mirrored.x + swinging.x).abs() < 1e-3);
    }

    /// Every rotation a footballer puts into a ball is paid for somewhere: the
    /// arm opposite the kicking leg comes across and up.
    #[test]
    fn runners_hold_their_gaze_and_spread_their_arms_to_stop() {
        let mut gait = running(0.93);
        for frame in 0..60 {
            gait.phase = frame as f32 * TAU / 60.0;
            let turn = |part| step(part, 0.0, Vec3::ZERO, gait).rotation;
            let forward = turn(Limb::Torso) * turn(Limb::Head) * Vec3::Z;
            assert!(forward.x.abs() < 0.09, "{forward:?}");
        }
        let spread = |g| glove(1.0, g).x - glove(-1.0, g).x;
        let brake = Gait { drive: -1., ..gait };
        assert!(
            spread(brake) > spread(gait) + 0.06,
            "{} -> {}",
            spread(gait),
            spread(brake)
        );
        let cut = Gait { turn: 1., ..gait };
        let shoulder = |side| Joint::new(Entity::PLACEHOLDER, Limb::Shoulder, side, Vec3::ZERO);
        let delta = |side| {
            let at = |g| shoulder(side).pose_in(&g, &Posture::of(&g)) * Vec3::NEG_Y;
            (at(cut) - at(gait)).length()
        };
        assert!(delta(-1.) > delta(1.) + 0.08);
    }

    #[test]
    fn the_arms_pay_for_the_kick() {
        let gait = kicking(0.0);
        let counter = glove(-1.0, gait);
        let same = glove(1.0, gait);
        assert!(
            counter.y - same.y > 0.15,
            "arms doing nothing: {counter:?} and {same:?}"
        );
        assert!(
            counter.y > glove(-1.0, still()).y + 0.15,
            "counter-arm never lifts: {counter:?}"
        );
    }

    /// **Hands on the head means hands ON the head.**
    ///
    /// The whole pose is four angles at two joints, and four angles are
    /// impossible to argue about — but "his gloves are level with his ears
    /// and eight centimetres apart" is not. Asserted as positions for the
    /// same reason every other pose here is: the keeper's slump was written
    /// blind, and a shoulder ten degrees short leaves a man holding his
    /// hands somewhere near his collarbone, which reads as nothing at all.
    #[test]
    fn a_beaten_keeper_puts_his_hands_on_his_head() {
        let gait = slumped(1.0);
        let head = crown(gait);
        for side in [-1.0f32, 1.0] {
            let hand = glove(side, gait);
            // Temple height, not crown height — the top of the skull is a
            // good fifteen centimetres above where a hand actually lands on
            // a head, and asking for the glove to be level with it asks for
            // a pose nobody adopts.
            assert!(
                hand.y > head.y - 0.25,
                "the {side} glove is not up at the head: {hand:?} against a crown at {head:?}"
            );
            assert!(
                hand.y > glove(side, still()).y + 0.50,
                "…it is still hanging by his side: {hand:?}"
            );
            assert!(
                (hand.x - head.x).abs() < 0.30,
                "…or it is out at arm's length rather than on it: {hand:?}"
            );
        }
        // Elbows OUT, not crossed over his own head — the sign trap
        // `REACH_SPREAD` documents, which puts the two wrists inside the
        // shoulders whenever the arms are raised.
        let (left, right) = (glove(-1.0, gait), glove(1.0, gait));
        assert!(
            (left.x - right.x).abs() > 0.16,
            "the two hands have crossed over: {left:?} and {right:?}"
        );
    }

    /// The other slump, and it has to be a genuinely different picture —
    /// two poses that read the same are one pose with extra constants.
    #[test]
    fn arms_hanging_is_not_hands_to_the_head() {
        let limp = slumped(0.0);
        let head = slumped(1.0);
        let lift = glove(1.0, head).y - glove(1.0, limp).y;
        assert!(
            lift > 0.45,
            "the two slumps put the hands in the same place: {lift:.2} m apart"
        );
        assert!(
            glove(1.0, limp).y < crown(limp).y - 0.75,
            "arms that are hanging hang: {:?}",
            glove(1.0, limp)
        );
    }

    /// And a man who has just scored is doing the opposite of both — up and
    /// open, not down and closed. If these two ever converge the aftermath
    /// draws one crowd of identical people, which is what it looked like
    /// before any of this existed.
    #[test]
    fn scoring_and_conceding_are_opposite_pictures() {
        let up = cheering();
        let down = slumped(1.0);
        // The head is the read at distance, and a fold at the hip carries
        // it FORWARD far more than it lowers it — a 20° stoop is a quarter
        // of a metre of travel and four centimetres of height. So the
        // discriminator is where the crown is over the boots, not how high
        // it is: one man is bent over his own toes and the other is leaning
        // back off his heels.
        assert!(
            crown(down).z - crown(up).z > 0.35,
            "the two reactions carry the head in the same place: {:?} vs {:?}",
            crown(up),
            crown(down)
        );
        assert!(
            crown(down).z > crown(still()).z + 0.20,
            "a man who has conceded is not standing up straight: {:?}",
            crown(down)
        );
        // Arms up in both — the difference is the head and the elbows, so
        // check the thing that actually separates them at distance.
        assert!(
            glove(1.0, up).x.abs() > glove(1.0, down).x.abs() + 0.08,
            "the celebration's arms are not opened out: {:?} vs {:?}",
            glove(1.0, up),
            glove(1.0, down)
        );
    }

    /// Anything in this rig that bends a leg has to pay for the height it
    /// costs, or the boots hang over the grass. Same rule `SET_DROP` and
    /// `CARRY_DROP` exist for; the slump bends a knee too.
    #[test]
    fn the_slump_keeps_his_boots_on_the_grass() {
        for hands in [0.0f32, 1.0] {
            let gait = slumped(hands);
            for side in [-1.0f32, 1.0] {
                let sole = boot(side, gait).y;
                let standing = boot(side, still()).y;
                assert!(
                    (sole - standing).abs() < 0.012,
                    "boot floats or sinks by {:.3} m at hands_to_head {hands}",
                    sole - standing
                );
            }
        }
    }

    /// Nothing happens to anybody who is not kicking, whatever the phase says.
    /// `swing` is zero for the whole squad every frame, so a term that ignored
    /// `power` would have twenty-two players permanently mid-kick.
    #[test]
    fn power_gates_the_whole_kick() {
        let mut idle = still();
        idle.swing = -0.5;
        idle.foot = 1.0;
        assert!((boot(1.0, idle) - boot(1.0, still())).length() < 1e-4);
        assert!((glove(-1.0, idle) - glove(-1.0, still())).length() < 1e-4);
        assert!((crown(idle) - crown(still())).length() < 1e-4);
    }

    /// A tap and a shot are the same movement at very different sizes.
    #[test]
    fn power_scales_the_swing() {
        let mut gentle = kicking(0.0);
        gentle.power = 0.15;
        let travel = |gait: Gait| boot(1.0, gait).distance(boot(1.0, still()));
        assert!(
            travel(kicking(0.0)) > travel(gentle) * 2.0,
            "a tap swings like a shot: {} vs {}",
            travel(gentle),
            travel(kicking(0.0))
        );
    }

    /// **The hips lead the opening and the chest follows it.**
    ///
    /// [`Gait::open`] is a rotation of the LOWER body: a footballer coming
    /// round onto a run turns his legs onto it first and his shoulders after,
    /// which is what the separation between the two reads as. Both have to
    /// go the same way — a chest that counter-rotated would draw a man
    /// wringing himself out — and the chest has to go less far, or there is
    /// no separation and the opening is just a man turned round.
    #[test]
    fn the_chest_follows_the_hips_round() {
        let turned = |limb: Limb, gait: Gait| {
            let joint = Joint::new(Entity::from_raw_u32(0).unwrap(), limb, 0.0, Vec3::ZERO);
            let point = joint.pose_in(&gait, &Posture::of(&gait)) * Vec3::Z;
            point.x.atan2(point.z)
        };
        let mut gait = running(0.8);
        gait.open = 1.2;
        let hips = turned(Limb::Pelvis, gait);
        let chest = turned(Limb::Torso, gait);
        assert!(
            chest > 0.02 && chest < hips - 0.2,
            "with his legs {:.0} deg round, his hips are at {:.0} and his chest at {:.0}",
            gait.open.to_degrees(),
            hips.to_degrees(),
            chest.to_degrees()
        );
    }

    /// …and a kick takes the whole opening back off him: he plants and swings
    /// at the ball, not along the run he arrived on. See [`Joint::opened`].
    #[test]
    fn a_kick_squares_his_hips_onto_the_ball() {
        let mut gait = kicking(0.0);
        gait.open = 1.2;
        let socket = step(
            Limb::Hip,
            1.0,
            Vec3::new(Physique::HIP_SPREAD, Physique::HIP, 0.0),
            gait,
        );
        assert!(
            socket.translation.z.abs() < 0.01,
            "his hip socket is {:.3} m off the line of his chest at contact",
            socket.translation.z
        );
    }

    /// The hips lead a kick and the shoulders follow, which is what makes it
    /// look like it came from the ground up rather than from the knee.
    #[test]
    fn the_hips_lead_the_shoulders() {
        // Measured as how far each has turned by the moment of contact,
        // against where they are for a man standing still.
        let turned = |limb: Limb, gait: Gait| {
            let joint = Joint::new(Entity::from_raw_u32(0).unwrap(), limb, 0.0, Vec3::ZERO);
            let point = joint.pose_in(&gait, &Posture::of(&gait)) * Vec3::Z;
            point.x.atan2(point.z)
        };
        // Going back, the chest coils further than the hips do.
        let (hips, chest) = (
            turned(Limb::Pelvis, kicking(-0.7)),
            turned(Limb::Torso, kicking(-0.7)),
        );
        assert!(
            hips * chest > 0.0,
            "coiling opposite ways: {hips} vs {chest}"
        );
        assert!(
            chest.abs() > hips.abs(),
            "hips coil further: {hips} vs {chest}"
        );
        // Coming through, the hips arrive first: at contact they have already
        // turned toward the target and the chest is still closed.
        for stage in [0.0f32, 0.5] {
            let hips = turned(Limb::Pelvis, kicking(stage));
            let chest = turned(Limb::Torso, kicking(stage));
            assert!(
                hips < chest - 0.05,
                "chest ahead of the hips at {stage}: {hips} vs {chest}"
            );
        }
        // And the turn reverses between the backswing and the follow through.
        assert!(turned(Limb::Pelvis, kicking(-0.8)) * turned(Limb::Pelvis, kicking(0.8)) < 0.0);
    }

    /// A keeper's throw is the same swing sent to his arm — and it must go
    /// over the top, not underarm.
    #[test]
    fn a_throw_goes_over_the_top() {
        let throwing = |swing: f32| {
            let mut gait = still();
            gait.swing = swing;
            gait.foot = 1.0;
            gait.throwing = 1.0;
            gait.heft = 1.0;
            gait
        };
        let cocked = glove(1.0, throwing(-0.8));
        let release = glove(1.0, throwing(0.0));
        let after = glove(1.0, throwing(0.8));
        assert!(cocked.z < -0.1, "not cocked back: {cocked:?}");
        assert!(
            release.y > cocked.y,
            "released below the wind-up: {release:?}"
        );
        assert!(after.z > release.z, "no follow through: {after:?}");
        // Over the top: the hand never drops back down past the hip on the
        // way, which is what a linear interpolation between the two end
        // angles would have done.
        for step in 0..=32 {
            let swing = -0.8 + step as f32 / 20.0;
            let hand = glove(1.0, throwing(swing));
            assert!(hand.y > 1.05, "underarm at {swing}: {hand:?}");
        }
        // And his legs are not involved.
        assert!((boot(1.0, throwing(0.0)) - boot(1.0, still())).length() < 1e-4);
    }

    /// **A blend onto a pose over his head never flips its way round** as
    /// the arm swinging underneath it passes half a turn from it — which a
    /// shortest-arc slerp does, and did: a keeper sprinting at a shot had his
    /// shoulder jump a radian between two frames. See [`Joint::lifted`].
    #[test]
    fn an_overhead_reach_never_flips_its_way_round() {
        let shoulder = Vec3::new(Physique::SHOULDER_SPREAD, Physique::SHOULDER, 0.0);
        for save in [0.15f32, 0.3, 0.6] {
            let mut last: Option<Quat> = None;
            for step in 0..=720 {
                let mut gait = running(1.0);
                gait.phase = step as f32 * TAU / 720.0;
                gait.save = save;
                gait.save_aim = Vec2::new(0.2, 1.0);
                let rotation = step_of(Limb::Shoulder, 1.0, shoulder, gait).rotation;
                if let Some(was) = last {
                    assert!(
                        was.angle_between(rotation) < 0.05,
                        "at {save} of a save the shoulder turns {:.2} rad in one step of the stride",
                        was.angle_between(rotation)
                    );
                }
                last = Some(rotation);
            }
        }
    }

    /// **…and a gentle one is a smaller sweep, not a jump.** Carried as a
    /// share of the blend, the gentlest throw went over the top in a single
    /// step of the swing, both hands a metre from where they had been.
    #[test]
    fn a_gentle_throw_is_a_smaller_sweep_not_a_jump() {
        for heft in [0.0f32, 0.3, 0.6, 1.0] {
            for throw_in in [false, true] {
                let mut last: Option<Vec3> = None;
                for step in 0..=400 {
                    let swing = -1.0 + step as f32 / 200.0;
                    let mut gait = still();
                    gait.swing = swing;
                    gait.foot = 1.0;
                    gait.heft = heft;
                    if throw_in {
                        gait.throw_in = 1.0;
                    } else {
                        gait.throwing = 1.0;
                    }
                    let hand = glove(1.0, gait);
                    if let Some(was) = last {
                        assert!(
                            hand.distance(was) < 0.12,
                            "the {} at heft {heft} jumps {:.2} m at {swing}",
                            if throw_in { "throw-in" } else { "throw" },
                            hand.distance(was)
                        );
                    }
                    if (-0.8..=0.8).contains(&swing) {
                        assert!(hand.y > 1.05, "underarm at heft {heft}, {swing}: {hand:?}");
                    }
                    last = Some(hand);
                }
            }
        }
    }

    /// Driving off the mark and pulling up short both bend a player, and in
    /// opposite directions.
    #[test]
    fn a_change_of_pace_bends_him() {
        let lean = |drive: f32| {
            let mut gait = still();
            gait.drive = drive;
            crown(gait).z
        };
        assert!(lean(1.0) > lean(0.0) + 0.15, "no drive: {}", lean(1.0));
        assert!(lean(-1.0) < lean(0.0) - 0.12, "no brake: {}", lean(-1.0));
    }

    /// A header comes out of the spine, not out of a leg.
    ///
    /// Every ball met above head height used to be drawn as a kick, which at
    /// the back post is a man hooking his boot up past his own ear.
    #[test]
    fn a_header_comes_from_the_spine() {
        let back = crown(nodding(-0.8));
        let contact = crown(nodding(0.0));
        let through = crown(nodding(0.8));
        // The head travels forward through the ball, and keeps going.
        assert!(
            contact.z - back.z > 0.10,
            "no snap: {back:?} to {contact:?}"
        );
        assert!(through.z > contact.z, "no follow through: {through:?}");
        // Both arms go out to hold the space, and neither of them is a
        // keeper's reach.
        let arms = glove(1.0, nodding(0.0));
        assert!(
            arms.x.abs() > glove(1.0, still()).x.abs() + 0.05,
            "arms not out: {arms:?}"
        );
        assert!(arms.y < contact.y, "arms over his head like a save");
        // And his feet stay exactly where a run cycle would have left them:
        // this is one action, not two.
        for stage in [-0.8f32, 0.0, 0.8] {
            assert!(
                (boot(1.0, nodding(stage)) - boot(1.0, still())).length() < 1e-4,
                "the leg swings at a header, at {stage}"
            );
        }
    }

    /// A throw-in is taken with BOTH hands, over the head, off both feet —
    /// which is the whole reason it cannot borrow a goalkeeper's throw.
    #[test]
    fn a_throw_in_uses_both_hands() {
        // Shoulder height, which is the line the ball must never drop below on
        // its way round: a throw-in taken underarm is a foul throw, and this
        // rig would happily draw one, because these keys interpolate as
        // scalars and the short way round between "behind the head" and "out
        // in front" goes past his hip.
        let shoulders = Physique::HIP + Physique::SHOULDER;
        let hanging = glove(1.0, still()).y;
        // From the point the ball is behind his head onward. Earlier than
        // that he is still taking it back, and the deepest part of a long
        // throw's wind-up really does drop to about shoulder height with the
        // ball half a metre behind him.
        for stage in [-0.6f32, -0.3, 0.0, 0.3] {
            let gait = tossing(stage);
            let (left, right) = (glove(-1.0, gait), glove(1.0, gait));
            assert!(
                (left.x + right.x).abs() < 0.02 && (left.y - right.y).abs() < 0.02,
                "hands doing different things at {stage}: {left:?} and {right:?}"
            );
            assert!(
                left.y > shoulders,
                "the throw goes round below his shoulder at {stage}: {left:?}"
            );
        }
        // And across the whole sweep — including the blends into and out of
        // the run cycle at each end — the hands never drop below where they
        // hang anyway. Anything lower is an underarm bowl, which is what a
        // scalar interpolation taking the short way round produces.
        for step in 0..=40 {
            let stage = -1.0 + step as f32 / 20.0;
            let hands = glove(1.0, tossing(stage));
            assert!(
                hands.y > hanging - 0.01,
                "underarm at {stage}: {hands:?}, hanging at {hanging}"
            );
        }
        // Feet planted throughout: it is taken standing still, and both of
        // them stay on the grass.
        for stage in [-0.9f32, -0.3, 0.3, 0.9] {
            let gait = tossing(stage);
            for side in [-1.0f32, 1.0] {
                assert!(
                    boot(side, gait).y > -0.01,
                    "boot through the turf at {stage}"
                );
            }
        }
        // Over the top of him: taken back behind the head, up over it, and
        // well in front by the release.
        assert!(glove(1.0, tossing(-0.8)).z < -0.35, "not taken back");
        assert!(
            glove(1.0, tossing(-0.3)).y > crown(tossing(-0.3)).y,
            "the ball never gets above his head"
        );
        assert!(
            glove(1.0, tossing(0.6)).z > glove(1.0, tossing(-0.8)).z + 0.6,
            "the ball never leaves him"
        );
    }

    /// Neither of them touches anybody who is not making it, whatever the
    /// swing says — `swing` is written every frame for the whole squad, so a
    /// term that ignored its own amplitude would put twenty-two players
    /// permanently mid-header.
    #[test]
    fn the_amplitudes_gate_the_new_strikes() {
        let mut idle = still();
        idle.swing = -0.5;
        for part in [crown(idle), glove(1.0, idle), boot(1.0, idle)] {
            assert!((part - part).length() < 1e-6);
        }
        assert!((crown(idle) - crown(still())).length() < 1e-4);
        assert!((glove(1.0, idle) - glove(1.0, still())).length() < 1e-4);
    }

    /// The print lies ON the shirt.
    ///
    /// A flat rectangle wide enough to carry a number stands nearly four
    /// centimetres off a torso at its corners, which is what made the number
    /// read as a card pinned to a footballer. Measured as the ellipse radius
    /// each vertex lands at: 1.0 is the cloth itself.
    ///
    /// ⚠ **The walk-out print is the same panel round the front**, so it is
    /// checked here rather than in a test of its own — the two have to keep
    /// lying on the same cloth, and the only thing that differs between them is
    /// which side of the man they are on and which way they face. Winding is
    /// the trap: [`Sculptor::decal`] runs its columns outward from the bearing
    /// in both directions, so a panel that is wound correctly at −π/2 is not
    /// automatically wound correctly at +π/2, and one that is not is drawn from
    /// inside the player.
    #[test]
    fn the_print_lies_on_the_shirt() {
        let panel = |at: f32, height: f32, bearing: f32, arc: f32| {
            Sculptor::decal(
                &BodyParts::shirt(Grain::FULL),
                BodyParts::TRUNK,
                at,
                height,
                bearing,
                arc,
                BodyParts::PRINT_LIFT,
            )
        };
        for (panel, front) in [
            (
                panel(
                    BodyParts::NUMBER_AT,
                    BodyParts::NUMBER_HEIGHT,
                    -FRAC_PI_2,
                    BodyParts::NUMBER_ARC,
                ),
                false,
            ),
            (
                panel(
                    BodyParts::NAME_AT,
                    BodyParts::NAME_HEIGHT,
                    -FRAC_PI_2,
                    BodyParts::NAME_ARC,
                ),
                false,
            ),
            (
                panel(
                    BodyParts::NAME_FRONT_AT,
                    BodyParts::NAME_FRONT_HEIGHT,
                    FRAC_PI_2,
                    BodyParts::NAME_FRONT_ARC,
                ),
                true,
            ),
        ] {
            let positions = panel
                .attribute(Mesh::ATTRIBUTE_POSITION)
                .and_then(|values| values.as_float3())
                .expect("panel has positions")
                .to_vec();
            for point in &positions {
                let shirt = Sculptor::section(&BodyParts::shirt(Grain::FULL), point[1]);
                // In the shirt's OWN section, which is not an ellipse — see
                // [`Ring::radius`].
                let radius = shirt.radius(point[0], point[2]);
                assert!(
                    (1.0..1.06).contains(&radius),
                    "{point:?} sits at {radius} of the shirt's own radius"
                );
                // …and on the side of him it was asked for.
                if front {
                    assert!(
                        point[2] > shirt.offset,
                        "walk-out print on the back: {point:?}"
                    );
                } else {
                    assert!(point[2] < shirt.offset, "print on the front: {point:?}");
                }
            }
            // And it faces outward, or it is drawn from inside the player.
            let normals = panel
                .attribute(Mesh::ATTRIBUTE_NORMAL)
                .and_then(|values| values.as_float3())
                .expect("panel has normals");
            let away = if front { 1.0 } else { -1.0 };
            let outward = normals
                .iter()
                .filter(|normal| normal[2] * away > 0.5)
                .count();
            assert!(
                outward > normals.len() / 2,
                "the panel is wound inside out: {outward} of {} face away from him",
                normals.len()
            );
        }
    }

    /// **The walk-out plate is worn ON THE CHEST**, between the collar above
    /// it and the pecs it is centred on.
    ///
    /// It has been at both ends of that range and neither worked. Carried
    /// round from the back print's height it landed where a sponsor goes;
    /// pushed up off that (2026-08-30, *"make shirt front text some upper"*)
    /// it became a band under the collar, which is a warm-up top; and back
    /// down again the same day, once it was a plate rather than lettering
    /// (*"move rectangle some down. AT CHEST LEVEL"*) — because a plate is a
    /// thing a chest wears and a band under the throat is not.
    ///
    /// So the test pins the height from both ends against the parts of the
    /// figure that define them, rather than against numbers typed twice:
    ///
    /// - the neck band's own first ring, at 0.5775, with the whole taper from
    ///   the shoulder crest packed into the seven centimetres below it — a
    ///   panel reaching into that is printed on cloth turning away from the
    ///   lens as fast as it rises, and is then printed over by the collar;
    /// - and the pecs, which are two of [`BodyParts::TRUNK`]'s swells and are
    ///   the only thing in this file that knows where a chest IS.
    #[test]
    fn the_walk_out_plate_is_worn_on_the_chest() {
        const COLLAR_AT: f32 = 0.5775;
        let top = BodyParts::NAME_FRONT_AT + BodyParts::NAME_FRONT_HEIGHT * 0.5;
        assert!(
            top < COLLAR_AT - 0.02,
            "the plate's top edge is at {top}, inside the collar at {COLLAR_AT}"
        );

        // The chest, as the figure models it: the swells on the FRONT of the
        // trunk that are a pec rather than the sternum break between them —
        // told apart by their spread, since the sternum is a narrow groove and
        // a pec is not.
        let pecs: Vec<&Swell> = BodyParts::TRUNK
            .0
            .iter()
            .filter(|swell| swell.bearing > 0.0 && swell.spread > 0.2)
            .collect();
        assert_eq!(pecs.len(), 2, "the chest is not two pecs any more");
        let from = pecs.iter().map(|pec| pec.from).fold(f32::MAX, f32::min);
        let to = pecs.iter().map(|pec| pec.to).fold(f32::MIN, f32::max);
        assert!(
            (BodyParts::NAME_FRONT_AT - (from + to) * 0.5).abs() < 0.02,
            "the plate is centred at {}, and the chest is {from}..{to}",
            BodyParts::NAME_FRONT_AT
        );

        // Still on the cloth at that height: the panel's arc has to land on a
        // section of the shirt, not on the shoulder ball either side of it.
        let section = Sculptor::section(&BodyParts::shirt(Grain::FULL), top);
        assert!(
            section.x > 0.17 && section.z > 0.09,
            "the shirt has narrowed to {} x {} under the plate",
            section.x,
            section.z
        );
    }

    /// **The shirt hangs over the shorts, and it has to keep doing it while
    /// he moves.**
    ///
    /// The shirt is hung off [`Limb::Torso`] and the seat off [`Limb::Pelvis`],
    /// which by design never turns — so the two swing against each other every
    /// time a player leans into a run, and a clearance that is comfortable on
    /// a man standing still is nothing of the kind on one running. Measured at
    /// the lean the run cycle actually uses, the seat came seven millimetres
    /// out through the back of the shirt and drew a dark crescent across the
    /// small of his back, on every player, for as long as he was moving.
    ///
    /// Checked as the shirt's own surface expressed in the seat's space, over
    /// the poses that lean hardest, because that is the quantity that has to
    /// stay above one and no amount of staring at the two profiles side by
    /// side will tell you whether it does.
    #[test]
    fn the_shirt_hangs_clear_of_the_shorts() {
        let hips = Vec3::new(0.0, Physique::HIP, 0.0);
        let shirt = BodyParts::shirt(Grain::FULL);
        let seat = BodyParts::seat(Grain::FULL);
        // The SEAT measured against the shirt, and not the other way round.
        // The failure is the seat coming out through the cloth, so what has to
        // stay inside is the seat — and at the hem's own edge the two are
        // deliberately close, which reversing the question would report as a
        // fault when it is the design.
        let hem = shirt[0].y;
        let clearance = |gait: Gait| {
            let torso = step_of(Limb::Torso, 0.0, hips, gait);
            let pelvis = step_of(Limb::Pelvis, 0.0, hips, gait);
            let into_shirt = torso.to_matrix().inverse();
            let mut tightest = f32::MAX;
            for ring in &seat {
                for step in 0..32 {
                    let (across, forward) = ring.at(TAU * step as f32 / 32.0);
                    let point = into_shirt.transform_point3(
                        pelvis.transform_point(Vec3::new(across, ring.y, forward)),
                    );
                    // Only where the shirt is actually over it. Below the hem
                    // the shorts are meant to be in the open.
                    if point.y < hem {
                        continue;
                    }
                    tightest =
                        tightest.min(Sculptor::section(&shirt, point.y).radius(point.x, point.z));
                }
            }
            tightest
        };

        // Standing, running and striking a ball: everything a player spends a
        // match doing, and the bar is a clear five per cent.
        for (what, gait) in [
            ("standing", still()),
            ("running", running(0.95)),
            ("striking", kicking(-0.4)),
            ("following through", kicking(0.6)),
            ("blowing", slumped(0.0)),
        ] {
            let out = clearance(gait);
            assert!(
                out < 0.92,
                "the seat reaches {out} of the way out through the shirt {what}"
            );
        }
        // Bent double over his own knees is a 57° stoop, and a shirt that is
        // one rigid surface cannot survive that with room to spare — real
        // cloth rides up the back and hangs off the front. Held to touching
        // rather than to clearance, which is what stops it drawing as a wedge
        // of shorts through the hip.
        let doubled = clearance(doubled_over());
        assert!(
            doubled < 1.0,
            "the seat comes {doubled} of the way through him bent double"
        );
    }

    /// **He is built like a man**, which is the one thing about this figure
    /// that cannot be judged from any single number in isolation.
    ///
    /// Two ratios say it, and both used to be a woman's. Shoulders over hips
    /// — measured where an eye measures them, across the sleeves and across
    /// the widest of the seat — runs about 1.5 on a male athlete and 1.15 on a
    /// woman; this was 1.09 on the shirt's own crest. And waist over hip as
    /// CIRCUMFERENCES is 0.85-0.95 on a man and 0.70 on a woman; this was
    /// 0.70 to two decimal places.
    ///
    /// Circumference has to be integrated rather than looked up, because the
    /// sections are not ellipses any more — see [`Ring::edge`].
    #[test]
    fn he_is_built_like_a_man() {
        let girth = |ring: Ring| {
            const STEPS: usize = 256;
            (0..STEPS)
                .map(|step| {
                    let at = |index: usize| {
                        let (across, forward) = ring.at(TAU * index as f32 / STEPS as f32);
                        Vec2::new(across, forward)
                    };
                    at(step).distance(at(step + 1))
                })
                .sum::<f32>()
        };
        let shirt = BodyParts::shirt(Grain::FULL);
        let seat = BodyParts::seat(Grain::FULL);
        // The widest of the seat, and the shoulder as the sleeve leaves it —
        // the crest of the shirt is INSIDE that and is not what anybody sees.
        let hip = seat.iter().fold(0.0f32, |widest, ring| widest.max(ring.x));
        let shoulder = Physique::SHOULDER_SPREAD + BodyParts::SHOULDER_CAP.x;
        let across = shoulder / hip;
        assert!(
            (1.35..1.65).contains(&across),
            "his shoulders are {across} of his hips"
        );

        // …and the waist, which is the narrowest section of the trunk above
        // the hem, against the fullest of the seat.
        // Between the hem and the bottom of the ribs — above that the profile
        // is climbing toward the chest, and above THAT it is a neck.
        let waist = shirt
            .iter()
            .filter(|ring| (0.05..0.30).contains(&ring.y))
            .map(|ring| girth(*ring))
            .fold(f32::MAX, f32::min);
        let hips = seat.iter().map(|ring| girth(*ring)).fold(0.0, f32::max);
        let ratio = waist / hips;
        assert!(
            (0.82..0.98).contains(&ratio),
            "his waist is {waist} round and his hips {hips}, a ratio of {ratio}"
        );
    }

    /// Draws the figure from three sides, as raw RGBA, so it can be LOOKED at.
    ///
    /// See [`super::preview`] for why this exists at all. Off by default:
    ///
    /// ```text
    /// MATCH_FIGURE_DUMP=<dir> cargo test --lib dump_figure -- --ignored
    /// ```
    #[test]
    #[ignore = "writes a file; run by hand when the figure changes"]
    fn dump_figure() {
        use super::preview::{Canvas, Lens, figure};

        const WIDE: usize = 260;
        const TALL: usize = 620;

        let Ok(directory) = std::env::var("MATCH_FIGURE_DUMP") else {
            panic!("set MATCH_FIGURE_DUMP to a directory");
        };
        let mut meshes = Assets::<Mesh>::default();
        let parts = BodyParts::tailor(&mut meshes, dump_grain());

        // Standing square on, from the side, and three-quarters on — plus a
        // stride and a kick, because a joint that is fine straight is not
        // necessarily fine bent.
        let poses: [(f32, Gait); 4] = [
            (0.0, still()),
            (FRAC_PI_2, still()),
            (0.7, running(0.9)),
            (0.7, kicking(-0.4)),
        ];
        let mut sheet = vec![0u8; WIDE * poses.len() * TALL * 4];
        for (column, (bearing, gait)) in poses.into_iter().enumerate() {
            let mut canvas = Canvas::new(WIDE, TALL);
            let lens = Lens {
                bearing,
                bottom: -0.02,
                top: 1.94,
            };
            figure(&mut canvas, &lens, &meshes, &parts, gait);
            let pixels = canvas.pixels();
            for row in 0..TALL {
                let from = row * WIDE * 4;
                let to = (row * WIDE * poses.len() + column * WIDE) * 4;
                sheet[to..to + WIDE * 4].copy_from_slice(&pixels[from..from + WIDE * 4]);
            }
        }

        let path = std::path::Path::new(&directory).join("figure.rgba");
        std::fs::write(&path, &sheet).expect("wrote the sheet");
        println!("{}x{} at {}", WIDE * 4, TALL, path.display());
    }

    /// **Where one grain stops being told from the next**: each neighbouring
    /// pair drawn at a sweep of on-screen heights, four samples a side, and
    /// the share of the figure's pixels whose coverage moves by half a pixel
    /// or more between the two. The preview shades per vertex where the
    /// renderer lights per pixel, so the outline is the honest comparison.
    /// What [`Grain::COARSER_BELOW`] is read off; with `MATCH_FIGURE_DUMP` it
    /// also writes each pair side by side at `MATCH_PIXELS` tall.
    ///
    /// ```text
    /// cargo test --release --lib measure_grain_boundaries -- --ignored --nocapture
    /// ```
    #[test]
    #[ignore = "prints where neighbouring grains part; run with --ignored --nocapture"]
    fn measure_grain_boundaries() {
        use super::preview::{Canvas, Lens, figure};

        const SAMPLES: usize = 4;
        let poses: [(f32, Gait); 4] = [
            (0.0, still()),
            (FRAC_PI_2, still()),
            (0.7, running(0.9)),
            (0.7, kicking(-0.4)),
        ];
        let mut meshes = Assets::<Mesh>::default();
        let cuts: Vec<Cuts> = Grain::ALL
            .iter()
            .map(|grain| BodyParts::tailor(&mut meshes, *grain))
            .collect();
        // Resolved colour and coverage per pixel, and the canvas width.
        let drawn = |cuts: &Cuts, pixels: f32, bearing: f32, gait: Gait| {
            let tall = (pixels * 1.96 / Physique::STATURE).ceil() as usize;
            let wide = tall.div_ceil(2);
            let mut canvas = Canvas::new(wide * SAMPLES, tall * SAMPLES);
            let lens = Lens {
                bearing,
                bottom: -0.02,
                top: 1.94,
            };
            figure(&mut canvas, &lens, &meshes, cuts, gait);
            let fine = canvas.pixels();
            let ground = [fine[0], fine[1], fine[2]];
            let share = 1.0 / (SAMPLES * SAMPLES) as f32;
            let mut resolved = vec![([0.0f32; 3], 0.0f32); wide * tall];
            for y in 0..tall * SAMPLES {
                for x in 0..wide * SAMPLES {
                    let at = (y * wide * SAMPLES + x) * 4;
                    let into = &mut resolved[(y / SAMPLES) * wide + x / SAMPLES];
                    for channel in 0..3 {
                        into.0[channel] += f32::from(fine[at + channel]) * share;
                    }
                    if fine[at..at + 3] != ground {
                        into.1 += share;
                    }
                }
            }
            (resolved, wide)
        };
        println!(
            "figure px   outline moved by half a pixel or more, share of his pixels, worst pose"
        );
        for pair in 0..Grain::ALL.len() - 1 {
            for pixels in [
                60.0, 90.0, 120.0, 150.0, 180.0, 220.0, 270.0, 330.0, 400.0, 500.0, 640.0, 800.0,
                1000.0,
            ] {
                let mut worst = 0.0f32;
                for (bearing, gait) in poses {
                    let (finer, _) = drawn(&cuts[pair], pixels, bearing, gait);
                    let (coarser, _) = drawn(&cuts[pair + 1], pixels, bearing, gait);
                    let his = finer
                        .iter()
                        .zip(&coarser)
                        .filter(|(a, b)| a.1 > 0.0 || b.1 > 0.0)
                        .count();
                    let moved = finer
                        .iter()
                        .zip(&coarser)
                        .filter(|(a, b)| (a.1 - b.1).abs() >= 0.5)
                        .count();
                    worst = worst.max(moved as f32 / his.max(1) as f32);
                }
                println!(
                    "{:>5.0}  {} vs {}: {:>6.3}%",
                    pixels,
                    Grain::ALL[pair].describe(),
                    Grain::ALL[pair + 1].describe(),
                    worst * 100.0
                );
            }
        }

        let (Ok(directory), Some(pixels)) = (
            std::env::var("MATCH_FIGURE_DUMP"),
            std::env::var("MATCH_PIXELS")
                .ok()
                .and_then(|p| p.parse::<f32>().ok()),
        ) else {
            return;
        };
        for pair in 0..Grain::ALL.len() - 1 {
            let mut rows = Vec::new();
            let mut wide = 0;
            for grain in [pair, pair + 1] {
                let mut row: Vec<Vec<[u8; 4]>> = Vec::new();
                for (bearing, gait) in poses {
                    let (resolved, width) = drawn(&cuts[grain], pixels, bearing, gait);
                    wide = width;
                    row.push(
                        resolved
                            .iter()
                            .map(|(colour, _)| {
                                [colour[0] as u8, colour[1] as u8, colour[2] as u8, 255]
                            })
                            .collect(),
                    );
                }
                rows.push(row);
            }
            let tall = rows[0][0].len() / wide;
            let mut sheet = Vec::with_capacity(wide * poses.len() * tall * 2 * 4);
            for row in &rows {
                for y in 0..tall {
                    for column in row {
                        for x in 0..wide {
                            sheet.extend_from_slice(&column[y * wide + x]);
                        }
                    }
                }
            }
            let path =
                std::path::Path::new(&directory).join(format!("grains-{pair}-{pixels:.0}.rgba"));
            std::fs::write(&path, &sheet).expect("wrote the sheet");
            println!("{}x{} at {}", wide * poses.len(), tall * 2, path.display());
        }
    }

    /// **The TRUNK, close enough to see the cloth on it.**
    ///
    /// Every other dump here frames a whole man from head to boot, at which
    /// size a torso is sixty pixels tall and the only question it can answer
    /// is whether the pose is right. The complaints this one exists for are
    /// about the modelling rather than the rig — *"his torso looks like an
    /// articulated toy"*, *"the shirt and shorts do not look like clothes
    /// that fit a person"* — and none of them is visible at that scale.
    ///
    /// So: hips to crown, five bearings, at four times the pixels per metre
    /// the figure sheet has. What it is FOR is the three seams a kit has —
    /// the shoulder, the hem of the shirt and the hem of the shorts — plus
    /// the shoulders-against-hips ratio, which is the whole of what tells a
    /// man's silhouette from a woman's.
    ///
    /// ```text
    /// MATCH_FIGURE_DUMP=<dir> cargo test --lib dump_kit -- --ignored
    /// ```
    #[test]
    #[ignore = "writes a file; run by hand when the shirt or the shorts change"]
    fn dump_kit() {
        use super::preview::{Canvas, Lens, figure};

        const WIDE: usize = 300;
        const TALL: usize = 620;

        let Ok(directory) = std::env::var("MATCH_FIGURE_DUMP") else {
            panic!("set MATCH_FIGURE_DUMP to a directory");
        };
        let mut meshes = Assets::<Mesh>::default();
        let parts = BodyParts::tailor(&mut meshes, dump_grain());

        // Front, three-quarter, side, back — the lathe is symmetric, so those
        // four are the whole of it — and then one running, because a hem that
        // hangs correctly on a man standing still can still ride up on him.
        let poses: [(f32, Gait); 5] = [
            (PI, still()),
            (PI * 0.72, still()),
            (FRAC_PI_2, still()),
            (0.0, still()),
            (PI * 0.78, running(0.9)),
        ];
        let mut sheet = vec![0u8; WIDE * poses.len() * TALL * 4];
        for (column, (bearing, gait)) in poses.into_iter().enumerate() {
            let mut canvas = Canvas::new(WIDE, TALL);
            let lens = Lens {
                bearing,
                bottom: 0.62,
                top: 1.86,
            };
            figure(&mut canvas, &lens, &meshes, &parts, gait);
            let pixels = canvas.pixels();
            for row in 0..TALL {
                let from = row * WIDE * 4;
                let to = (row * WIDE * poses.len() + column * WIDE) * 4;
                sheet[to..to + WIDE * 4].copy_from_slice(&pixels[from..from + WIDE * 4]);
            }
        }

        let path = std::path::Path::new(&directory).join("kit.rgba");
        std::fs::write(&path, &sheet).expect("wrote the sheet");
        println!("{}x{} at {}", WIDE * poses.len(), TALL, path.display());
    }

    /// A stride, frame by frame, plus the two ends of the amplitude spread.
    ///
    /// The run cycle is the one thing in this rig that cannot be judged
    /// from a single pose: "stiff" is a property of the sequence. Four
    /// phases of one player and then two players at the same phase — the
    /// first row answers whether the foot rolls and the trunk turns, the
    /// second whether a squad has more than one runner in it.
    ///
    /// ```text
    /// MATCH_FIGURE_DUMP=<dir> cargo test --lib dump_gait -- --ignored
    /// ```
    #[test]
    #[ignore = "writes a file; run by hand when the run cycle changes"]
    fn dump_gait() {
        use super::preview::{Canvas, Lens, figure};

        const WIDE: usize = 260;
        const TALL: usize = 620;

        let Ok(directory) = std::env::var("MATCH_FIGURE_DUMP") else {
            panic!("set MATCH_FIGURE_DUMP to a directory");
        };
        let mut meshes = Assets::<Mesh>::default();
        let parts = BodyParts::tailor(&mut meshes, dump_grain());

        let at = |phase: f32, spring: f32| {
            let mut gait = running(0.95);
            gait.phase = phase;
            gait.spring = spring;
            gait
        };
        // Side on for the first four — a stride is a side-on picture.
        // …and a WALK, which the four columns above cannot show and which is
        // where the stride model does its work: 37% of a recorded match is
        // spent under 2.5 m/s, and until `carry_ground` existed the legs
        // covered a third of the ground the body did there. See
        // [`Gait::carry_ground`].
        let walking = |phase: f32| {
            let speed = 1.4;
            let mut gait = running((speed / Actors::SPRINT).clamp(0.0, 1.0));
            gait.phase = phase;
            gait.carry_ground = Actors::stride_of(7, speed, Vec2::Y).1;
            gait
        };
        let poses: [(f32, Gait); 8] = [
            (FRAC_PI_2, at(0.0, 1.0)),
            (FRAC_PI_2, at(FRAC_PI_2, 1.0)),
            (FRAC_PI_2, at(PI, 1.0)),
            (FRAC_PI_2, at(-FRAC_PI_2, 1.0)),
            (FRAC_PI_2, at(FRAC_PI_2, 0.86)),
            (FRAC_PI_2, at(FRAC_PI_2, 1.14)),
            (FRAC_PI_2, walking(FRAC_PI_2)),
            (FRAC_PI_2, walking(-FRAC_PI_2)),
        ];
        let mut sheet = vec![0u8; WIDE * poses.len() * TALL * 4];
        for (column, (bearing, gait)) in poses.into_iter().enumerate() {
            let mut canvas = Canvas::new(WIDE, TALL);
            let lens = Lens {
                bearing,
                bottom: -0.02,
                top: 1.94,
            };
            figure(&mut canvas, &lens, &meshes, &parts, gait);
            let pixels = canvas.pixels();
            for row in 0..TALL {
                let from = row * WIDE * 4;
                let to = (row * WIDE * poses.len() + column * WIDE) * 4;
                sheet[to..to + WIDE * 4].copy_from_slice(&pixels[from..from + WIDE * 4]);
            }
        }

        let path = std::path::Path::new(&directory).join("gait.rgba");
        std::fs::write(&path, &sheet).expect("wrote the sheet");
        println!("{}x{} at {}", WIDE * poses.len(), TALL, path.display());
    }

    /// **Eight men, one speed, one instant of the cycle.**
    ///
    /// Every other dump in this crate renders ONE player and asks whether he
    /// is drawn correctly. The complaint this answers is about the squad
    /// rather than the man — *"I want more variation in movements"* — and it
    /// is invisible in a picture of anybody. Everything except the player id
    /// is held fixed here, so the whole of what the sheet shows is how much
    /// difference `Complexion` makes.
    ///
    /// Two rows: a flat sprint, where the arms and the knees are the picture,
    /// and a walk, where the carriage is.
    ///
    /// ```text
    /// MATCH_FIGURE_DUMP=<dir> cargo test --lib dump_squad -- --ignored
    /// ```
    #[test]
    #[ignore = "writes a file; run by hand when the run cycle changes"]
    fn dump_squad() {
        use super::preview::{Canvas, Lens, figure};

        const WIDE: usize = 250;
        const TALL: usize = 600;
        const MEN: usize = 8;

        let Ok(directory) = std::env::var("MATCH_FIGURE_DUMP") else {
            panic!("set MATCH_FIGURE_DUMP to a directory");
        };
        let mut meshes = Assets::<Mesh>::default();
        let parts = BodyParts::tailor(&mut meshes, dump_grain());

        let man = |id: u32, speed: f32| {
            let mut gait = running((speed / Actors::SPRINT).clamp(0.0, 1.0));
            gait.keeper = 0.0;
            gait.carry_ground = Actors::stride_of(id, speed, Vec2::Y).1;
            gait.spring = Complexion::spring(id);
            gait.signature = Complexion::carriage(id);
            gait.elbows = Complexion::elbows(id);
            gait.lean = Complexion::lean(id);
            gait.toes = Complexion::toes(id);
            // The SAME instant of the cycle for all of them — the phase
            // offset each player carries is a real difference, and it is not
            // the one this sheet is about.
            gait.phase = FRAC_PI_2;
            gait.idle = 0.8;
            gait
        };

        let mut sheet = vec![0u8; WIDE * MEN * TALL * 2 * 4];
        for row in 0..2 {
            // Side on for the sprint, three-quarters for the walk: a stride
            // is a sagittal picture and a carriage is not.
            let (bearing, speed) = if row == 0 {
                (FRAC_PI_2, 6.5)
            } else {
                (2.4, 1.4)
            };
            for (column, id) in (101..101 + MEN as u32).enumerate() {
                let mut canvas = Canvas::new(WIDE, TALL);
                let lens = Lens {
                    bearing,
                    bottom: -0.02,
                    top: 1.98,
                };
                figure(&mut canvas, &lens, &meshes, &parts, man(id, speed));
                let pixels = canvas.pixels();
                for line in 0..TALL {
                    let from = line * WIDE * 4;
                    let to = ((row * TALL + line) * WIDE * MEN + column * WIDE) * 4;
                    sheet[to..to + WIDE * 4].copy_from_slice(&pixels[from..from + WIDE * 4]);
                }
            }
        }

        let path = std::path::Path::new(&directory).join("squad.rgba");
        std::fs::write(&path, &sheet).expect("wrote the sheet");
        println!("{}x{} at {}", WIDE * MEN, TALL * 2, path.display());
    }
    /// The same, for the two reactions to a goal.
    ///
    /// They have their own dump because they are the one part of this rig
    /// that no assertion can finish the job on: `the_slump_keeps_his_boots_on
    /// _the_grass` and friends can prove the gloves are level with the ears
    /// and the feet are on the turf, and a man can still look like he is
    /// surrendering rather than like he has just conceded. Four angles at two
    /// joints, and the difference between the two readings is about fifteen
    /// degrees at the elbow.
    ///
    /// ```text
    /// MATCH_FIGURE_DUMP=<dir> cargo test --lib dump_reactions -- --ignored
    /// ```
    #[test]
    #[ignore = "writes a file; run by hand when a reaction pose changes"]
    fn dump_reactions() {
        use super::preview::{Canvas, Lens, figure};

        const WIDE: usize = 260;
        const TALL: usize = 620;

        let Ok(directory) = std::env::var("MATCH_FIGURE_DUMP") else {
            panic!("set MATCH_FIGURE_DUMP to a directory");
        };
        let mut meshes = Assets::<Mesh>::default();
        let parts = BodyParts::tailor(&mut meshes, dump_grain());

        // Standing, for the comparison; then all four ways of taking a goal
        // — hands on the head square on and from the side, hands on the
        // hips, bent double over his knees, arms hanging — and the
        // celebration.
        //
        // `bearing` PI is the FRONT — bearing 0 looks at the back of a
        // player's head, which is the wrong side for reading what his hands
        // are doing. The two extra side views are there because hands on
        // the hips and hands on the knees are both poses about where the
        // hand lands, and neither reads square on.
        let poses: [(f32, Gait); 9] = [
            (PI, still()),
            (PI, slumped(1.0)),
            (FRAC_PI_2, slumped(1.0)),
            (PI, on_his_hips()),
            (FRAC_PI_2, on_his_hips()),
            (PI, doubled_over()),
            (FRAC_PI_2, doubled_over()),
            (PI, slumped(0.0)),
            (PI, cheering()),
        ];
        let mut sheet = vec![0u8; WIDE * poses.len() * TALL * 4];
        for (column, (bearing, gait)) in poses.into_iter().enumerate() {
            let mut canvas = Canvas::new(WIDE, TALL);
            let lens = Lens {
                bearing,
                bottom: -0.02,
                top: 1.94,
            };
            figure(&mut canvas, &lens, &meshes, &parts, gait);
            let pixels = canvas.pixels();
            for row in 0..TALL {
                let from = row * WIDE * 4;
                let to = (row * WIDE * poses.len() + column * WIDE) * 4;
                sheet[to..to + WIDE * 4].copy_from_slice(&pixels[from..from + WIDE * 4]);
            }
        }

        let path = std::path::Path::new(&directory).join("reactions.rgba");
        std::fs::write(&path, &sheet).expect("wrote the sheet");
        println!("{}x{} at {}", WIDE * poses.len(), TALL, path.display());
    }

    /// The dive, which is the pose the whole keeper rig exists for.
    ///
    /// Its own dump for the same reason the reactions have one: the skeleton
    /// tests can prove the gloves are outside the shoulders and no limb is
    /// under the turf, and the man can still read as falling over rather than
    /// as diving. The question *"can he get into the corner of the goal with
    /// his body horizontal"* is a question about a picture.
    ///
    /// The columns walk one dive: gathered at take-off, half extended, full
    /// stretch to his right, the same seen from behind the goal (which is the
    /// angle a viewer actually watches a save from), a top-corner dive with
    /// the lift a high ball earns him, and a forward smother at a striker's
    /// feet — the other axis of [`Carriage::placed`].
    ///
    /// ```text
    /// MATCH_FIGURE_DUMP=<dir> cargo test --lib dump_dive -- --ignored
    /// ```
    #[test]
    #[ignore = "writes a file; run by hand when the dive changes"]
    fn dump_dive() {
        use super::preview::{Canvas, Lens, posed};

        const WIDE: usize = 420;
        const TALL: usize = 420;

        let Ok(directory) = std::env::var("MATCH_FIGURE_DUMP") else {
            panic!("set MATCH_FIGURE_DUMP to a directory");
        };
        let mut meshes = Assets::<Mesh>::default();
        let parts = BodyParts::tailor(&mut meshes, dump_grain());

        // `roll` is negated in `PlayerActor::topple` — going over onto his
        // own right is the NEGATIVE tip — so a dive to his right is a
        // negative roll here.
        let full = -Actors::SPRAWL_ANGLE;
        let poses: [(f32, Gait, Transform); 6] = [
            // Off the ground, not yet opened out.
            (
                PI,
                diving(0.9, 0.15, 0.1),
                Carriage::placed(0.0, full * 0.15, 0.18),
            ),
            // Half way through the extension.
            (
                PI,
                diving(0.9, 0.55, 0.6),
                Carriage::placed(0.0, full * 0.55, 0.30),
            ),
            // Full stretch, square on.
            (PI, diving(0.9, 1.0, 1.0), Carriage::placed(0.0, full, 0.27)),
            // …and three-quarters on, which is roughly the broadcast angle.
            (
                2.4,
                diving(0.9, 1.0, 1.0),
                Carriage::placed(0.0, full, 0.27),
            ),
            // A ball into the top corner: the engine's apex for a shot at
            // the crossbar, and the arms all the way out after it.
            (PI, diving(1.0, 1.0, 1.0), Carriage::placed(0.0, full, 0.62)),
            // Forward, at a striker's feet — the pitch axis of the topple.
            (
                PI / 2.0,
                diving(0.0, 1.0, 0.8),
                Carriage::placed(full, 0.0, 0.20),
            ),
        ];
        let mut sheet = vec![0u8; WIDE * poses.len() * TALL * 4];
        for (column, (bearing, gait, carriage)) in poses.into_iter().enumerate() {
            let mut canvas = Canvas::new(WIDE, TALL);
            let lens = Lens {
                bearing,
                bottom: -0.30,
                top: 2.50,
            };
            posed(&mut canvas, &lens, &meshes, &parts, gait, carriage, true);
            let pixels = canvas.pixels();
            for row in 0..TALL {
                let from = row * WIDE * 4;
                let to = (row * WIDE * poses.len() + column * WIDE) * 4;
                sheet[to..to + WIDE * 4].copy_from_slice(&pixels[from..from + WIDE * 4]);
            }
        }

        let path = std::path::Path::new(&directory).join("dive.rgba");
        std::fs::write(&path, &sheet).expect("wrote the sheet");
        println!("{}x{} at {}", WIDE * poses.len(), TALL, path.display());
    }

    /// **The keeper on his feet**, which is where he spends the match: the
    /// set stance, the three saves he makes standing, a parry, and the two
    /// gaits nobody else on the pitch uses.
    ///
    /// A save is half a second and a dive is rarer than that; the poses in
    /// here are the ones the camera actually holds on, and none of them had
    /// ever been rendered. Front-on (`bearing: PI`) except the shuffle,
    /// which only reads from the side — a man travelling across himself
    /// looks like a man standing still from in front.
    ///
    /// ```text
    /// MATCH_FIGURE_DUMP=<dir> cargo test --lib dump_keeper -- --ignored
    /// ```
    /// **One whole side-step, phase by phase.**
    ///
    /// A shuffle cannot be judged from one pose any more than a run can —
    /// what makes it read as a person rather than a linkage is what happens
    /// BETWEEN the poses, and the only way to see that is to lay the cycle
    /// out. Front-on, because a lateral gait is a frontal-plane picture, then
    /// the same cycle three-quarters on, which is the angle the broadcast
    /// camera actually watches a keeper from.
    ///
    /// ```text
    /// MATCH_FIGURE_DUMP=<dir> cargo test --lib dump_shuffle -- --ignored
    /// ```
    #[test]
    #[ignore = "writes a file; run by hand when the shuffle changes"]
    fn dump_shuffle() {
        use super::preview::{Canvas, Lens, posed};

        const WIDE: usize = 300;
        const TALL: usize = 460;
        const STEPS: usize = 8;

        let Ok(directory) = std::env::var("MATCH_FIGURE_DUMP") else {
            panic!("set MATCH_FIGURE_DUMP to a directory");
        };
        let mut meshes = Assets::<Mesh>::default();
        let parts = BodyParts::tailor(&mut meshes, dump_grain());

        // The course a keeper actually has at each speed, through the real
        // opening band: dead abeam of the ball, so the whole of it is
        // lateral until `Actors::SQUARE_UP` starts turning his hips into the
        // run. Rendering a pure side-step at four metres a second — which
        // the first version of this did — draws a gait no human has.
        let at = |speed: f32, phase: f32| {
            let opening = Actors::ease(
                (speed - Actors::SQUARE_UP.0) / (Actors::SQUARE_UP.1 - Actors::SQUARE_UP.0),
            );
            let off = (1.0 - opening) * FRAC_PI_2;
            let course = Vec2::new(off.sin(), off.cos());
            let mut gait = travelling(
                (speed / Actors::SPRINT).clamp(0.0, 1.0),
                course.x,
                course.y,
                Actors::stride_of(7, speed, course).1,
            );
            gait.phase = phase;
            gait.idle = phase * 0.5;
            gait.set = 1.0;
            gait
        };
        let mut sheet = vec![0u8; WIDE * STEPS * TALL * 2 * 4];
        for row in 0..2 {
            let (bearing, speed) = if row == 0 { (PI, 1.3) } else { (2.5, 1.9) };
            for step in 0..STEPS {
                let gait = at(speed, step as f32 * TAU / STEPS as f32);
                let mut canvas = Canvas::new(WIDE, TALL);
                let lens = Lens {
                    bearing,
                    bottom: -0.08,
                    top: 2.05,
                };
                posed(
                    &mut canvas,
                    &lens,
                    &meshes,
                    &parts,
                    gait,
                    Transform::IDENTITY,
                    true,
                );
                let pixels = canvas.pixels();
                for line in 0..TALL {
                    let from = line * WIDE * 4;
                    let to = ((row * TALL + line) * WIDE * STEPS + step * WIDE) * 4;
                    sheet[to..to + WIDE * 4].copy_from_slice(&pixels[from..from + WIDE * 4]);
                }
            }
        }

        let path = std::path::Path::new(&directory).join("shuffle.rgba");
        std::fs::write(&path, &sheet).expect("wrote the sheet");
        println!("{}x{} at {}", WIDE * STEPS, TALL * 2, path.display());
    }

    /// **An OUTFIELDER travelling across himself**, which is a different
    /// question from [`dump_shuffle`] and a far more common one.
    ///
    /// A goalkeeper shuffles because he is square to the play and means to
    /// be. An outfielder is across his own body for one of two reasons — he
    /// is jockeying, at walking pace, or his heading has not finished coming
    /// round onto a run he is already on (`Actors::PIVOT_RATE`) — and the
    /// second is the overwhelming majority of it. Drawn as a keeper's
    /// shuffle, a man arcing round at five metres a second crouched a foot
    /// and a half with his feet a metre and a half apart at thirteen steps a
    /// second, which is how it was reported: *"they move sideways like
    /// invalids"*.
    ///
    /// Front-on, because a lateral gait is a frontal-plane picture, and then
    /// three-quarters on, which is where the broadcast camera sits and the
    /// only angle an opened hip shows from at all.
    ///
    /// ```text
    /// MATCH_FIGURE_DUMP=<dir> cargo test --lib dump_lateral -- --ignored
    /// ```
    #[test]
    #[ignore = "writes a file; run by hand when the lateral gait changes"]
    fn dump_lateral() {
        use super::preview::{Canvas, Lens, posed};

        const WIDE: usize = 300;
        const TALL: usize = 460;
        const STEPS: usize = 8;

        let Ok(directory) = std::env::var("MATCH_FIGURE_DUMP") else {
            panic!("set MATCH_FIGURE_DUMP to a directory");
        };
        let mut meshes = Assets::<Mesh>::default();
        let parts = BodyParts::tailor(&mut meshes, dump_grain());
        // Speed, the way he is going in his own frame, and the angle to
        // watch it from. The first pair is a man jockeying; the rest are the
        // turn transient, which is what the camera actually spends its time
        // looking at. Front-on, then three-quarters — a lateral gait is a
        // frontal-plane picture, but three-quarters is where the broadcast
        // camera sits and is the only angle that shows an opened hip at all.
        let back = Vec2::new(120.0f32.to_radians().sin(), 120.0f32.to_radians().cos());
        let rows: [(f32, Vec2, f32); 8] = [
            (1.6, Vec2::X, PI),
            (1.6, Vec2::X, 2.5),
            (3.2, Vec2::X, PI),
            (5.0, Vec2::X, PI),
            (5.0, Vec2::X, 2.5),
            (5.5, Vec2::new(0.6, 0.8), 2.5),
            (5.5, back, PI),
            (5.5, back, 2.5),
        ];
        let mut sheet = vec![0u8; WIDE * STEPS * TALL * rows.len() * 4];
        for (row, (speed, course, bearing)) in rows.into_iter().enumerate() {
            for step in 0..STEPS {
                // Through the same two functions the renderer uses, so what
                // this draws is what the pitch draws.
                let open = Actors::opening(speed, course, false);
                let under = Actors::underfoot(course, open);
                let mut gait = travelling(
                    (speed / Actors::SPRINT).clamp(0.0, 1.0),
                    under.x,
                    under.y,
                    Actors::stride_of(7, speed, under).1,
                );
                gait.open = open;
                gait.phase = step as f32 * TAU / STEPS as f32;
                gait.idle = gait.phase * 0.5;
                // An outfielder: no set, no gloves, none of the keeper-only
                // pose. See [`Gait::keeper`].
                gait.keeper = 0.0;
                let mut canvas = Canvas::new(WIDE, TALL);
                let lens = Lens {
                    bearing,
                    bottom: -0.08,
                    top: 2.05,
                };
                posed(
                    &mut canvas,
                    &lens,
                    &meshes,
                    &parts,
                    gait,
                    Transform::IDENTITY,
                    false,
                );
                let pixels = canvas.pixels();
                for line in 0..TALL {
                    let from = line * WIDE * 4;
                    let to = ((row * TALL + line) * WIDE * STEPS + step * WIDE) * 4;
                    sheet[to..to + WIDE * 4].copy_from_slice(&pixels[from..from + WIDE * 4]);
                }
            }
        }

        let path = std::path::Path::new(&directory).join("lateral.rgba");
        std::fs::write(&path, &sheet).expect("wrote the sheet");
        println!(
            "{}x{} at {}",
            WIDE * STEPS,
            TALL * rows.len(),
            path.display()
        );
    }

    /// **The gloves, close enough to see.**
    ///
    /// Every other dump in this file frames a whole man, and at that size a
    /// hand is nine pixels across — which is exactly how five fingers welded
    /// at a fixed splay survived as long as they did. This one puts the lens
    /// on the glove itself: it asks the rig where the hand IS for each pose
    /// (`Physique::glove`) and frames a 32 cm band round it, so the camera
    /// follows the hand rather than the hand having to stay in shot.
    ///
    /// Two rows: from in FRONT of the player, which is where the palm and
    /// the spread are, and from his OUTSIDE, which is where the curl is. A
    /// grip cannot be read from one bearing any more than a shuffle can be
    /// read from one frame.
    ///
    /// ```text
    /// MATCH_FIGURE_DUMP=<dir> cargo test --lib dump_hands -- --ignored
    /// ```
    #[test]
    #[ignore = "writes a file; run by hand when the hands change"]
    fn dump_hands() {
        use super::preview::{Canvas, Lens, posed};

        const WIDE: usize = 300;
        const TALL: usize = 300;
        /// How much of the world is in shot, in metres — a hand and a bit.
        const FRAME: f32 = 0.34;

        let Ok(directory) = std::env::var("MATCH_FIGURE_DUMP") else {
            panic!("set MATCH_FIGURE_DUMP to a directory");
        };
        let mut meshes = Assets::<Mesh>::default();
        let parts = BodyParts::tailor(&mut meshes, dump_grain());

        let mut set = still();
        set.set = 1.0;
        let mut carrying = still();
        carrying.carry = 1.0;
        let mut running = still();
        running.run = 0.8;
        running.phase = 1.1;
        let mut urging = still();
        urging.urging = 1.0;
        let mut pointing = still();
        pointing.pointing = 1.0;
        let poses: [Gait; 10] = [
            still(),
            running,
            set,
            saving(Vec2::new(0.35, 0.15), 0.0),
            saving(Vec2::new(0.85, 0.30), 1.0),
            carrying,
            diving(1.0, 1.0, 1.0),
            slumped(1.0),
            urging,
            pointing,
        ];
        // Front-on, and from the man's right — the hand the poses above are
        // asymmetric about. Then the same two for a BARE hand, which is the
        // one twenty men on the pitch are wearing and which has its own four
        // fingers and its own thumb (see [`BodyParts::hand`]); the poses are a
        // keeper's, but a hand is a hand.
        let bearings = [(PI, true), (PI / 2.0, true), (PI, false), (PI / 2.0, false)];
        let mut sheet = vec![0u8; WIDE * poses.len() * TALL * bearings.len() * 4];
        for (row, (bearing, keeper)) in bearings.into_iter().enumerate() {
            for (column, gait) in poses.into_iter().enumerate() {
                let hand = Physique::glove(1.0, gait);
                let mut canvas = Canvas::new(WIDE, TALL);
                let lens = Lens {
                    bearing,
                    bottom: hand.y - FRAME * 0.5,
                    top: hand.y + FRAME * 0.5,
                };
                posed(
                    &mut canvas,
                    &lens,
                    &meshes,
                    &parts,
                    gait,
                    // Slid so the hand is in the middle of the frame: the
                    // lens only aims up and down, and moving the figure to
                    // the origin centres it at every bearing at once.
                    Transform::from_translation(Vec3::new(-hand.x, 0.0, -hand.z)),
                    keeper,
                );
                let pixels = canvas.pixels();
                let stride = WIDE * poses.len();
                for line in 0..TALL {
                    let from = line * WIDE * 4;
                    let to = ((row * TALL + line) * stride + column * WIDE) * 4;
                    sheet[to..to + WIDE * 4].copy_from_slice(&pixels[from..from + WIDE * 4]);
                }
            }
        }

        let path = std::path::Path::new(&directory).join("hands.rgba");
        std::fs::write(&path, &sheet).expect("wrote the sheet");
        println!(
            "{}x{} at {}",
            WIDE * poses.len(),
            TALL * bearings.len(),
            path.display()
        );
    }

    #[test]
    #[ignore = "writes a file; run by hand when the keeper changes"]
    fn dump_keeper() {
        use super::preview::{Canvas, Lens, posed};

        const WIDE: usize = 420;
        const TALL: usize = 420;

        let Ok(directory) = std::env::var("MATCH_FIGURE_DUMP") else {
            panic!("set MATCH_FIGURE_DUMP to a directory");
        };
        let mut meshes = Assets::<Mesh>::default();
        let parts = BodyParts::tailor(&mut meshes, dump_grain());

        let mut set = still();
        set.set = 1.0;
        // Mid-cycle, so the legs are somewhere rather than square.
        let travel = |across: f32, ahead: f32| {
            let mut gait = travelling(
                0.45,
                across,
                ahead,
                Actors::stride_of(7, 2.6, Vec2::new(across, ahead)).1,
            );
            gait.phase = 1.9;
            gait
        };
        let mut alive = set;
        alive.idle = 0.35;
        // The two things he does with a match in which nothing is happening
        // to him, which is most of one. See [`Gait::urging`].
        let mut urging = still();
        urging.urging = 1.0;
        urging.idle = 0.9;
        let mut pointing = still();
        pointing.pointing = 1.0;
        // The split-step, up and coming down — the two frames either side
        // of every save. See [`Gait::hop`].
        let mut hopping = set;
        hopping.hop = 1.0;
        let mut landing = set;
        landing.land = 1.0;
        let poses: [(f32, Gait); 13] = [
            (PI, set),
            (PI / 2.0, set),
            (PI, alive),
            (PI / 2.0, hopping),
            (PI / 2.0, landing),
            (PI, saving(Vec2::new(-0.85, -0.75), 0.0)),
            (PI, saving(Vec2::new(0.1, 0.15), 0.0)),
            (PI, saving(Vec2::new(0.9, 0.85), 0.0)),
            (PI, saving(Vec2::new(0.9, 0.2), 1.0)),
            // The shuffle is a lateral pose and only reads from the FRONT;
            // the backpedal is a sagittal one and only reads from the side.
            (PI, travel(1.0, 0.0)),
            (PI / 2.0, travel(0.0, -1.0)),
            (PI, urging),
            (PI, pointing),
        ];
        let mut sheet = vec![0u8; WIDE * poses.len() * TALL * 4];
        for (column, (bearing, gait)) in poses.into_iter().enumerate() {
            let mut canvas = Canvas::new(WIDE, TALL);
            let lens = Lens {
                bearing,
                bottom: -0.10,
                top: 2.30,
            };
            posed(
                &mut canvas,
                &lens,
                &meshes,
                &parts,
                gait,
                Transform::IDENTITY,
                true,
            );
            let pixels = canvas.pixels();
            for row in 0..TALL {
                let from = row * WIDE * 4;
                let to = (row * WIDE * poses.len() + column * WIDE) * 4;
                sheet[to..to + WIDE * 4].copy_from_slice(&pixels[from..from + WIDE * 4]);
            }
        }

        let path = std::path::Path::new(&directory).join("keeper.rgba");
        std::fs::write(&path, &sheet).expect("wrote the sheet");
        println!("{}x{} at {}", WIDE * poses.len(), TALL, path.display());
    }

    /// **A keeper at full stretch is HORIZONTAL, and he is off the ground.**
    ///
    /// The user-visible claim, asserted as positions rather than as angles:
    /// at the top of a full-length dive to his right his shoulders are out
    /// past his own hips by most of a torso, both are within a hand's width
    /// of the same height, and nothing is under the grass. An angle can be
    /// right while the body it belongs to is still standing up — that is
    /// exactly the bug `Carriage::LYING` was added for.
    #[test]
    fn a_full_stretch_dive_lies_the_body_down() {
        // Apex of a real recorded dive at a low ball: 0.27 m.
        let carriage = Carriage::placed(0.0, -Actors::SPRAWL_ANGLE, 0.27);
        let gait = skeleton::diving(0.9, 1.0, 1.0);

        let hips = carriage.transform_point(Vec3::new(0.0, Physique::HIP, 0.0));
        let crown = carriage.transform_point(skeleton::crown(gait));
        let lead_glove = carriage.transform_point(skeleton::glove(1.0, gait));

        assert!(
            (crown.y - hips.y).abs() < 0.30,
            "he is not horizontal: crown at {:.2} m, hips at {:.2} m",
            crown.y,
            hips.y
        );
        assert!(
            (crown.x - hips.x).abs() > 0.35,
            "he has not gone over sideways: crown {:.2} vs hips {:.2} across",
            crown.x,
            hips.x
        );
        // The lead glove is the point of the whole exercise: it has to be
        // out past the shoulder, on the side he went, and still in the air.
        assert!(
            lead_glove.x > crown.x,
            "the lead glove is not leading: glove {:.2}, crown {:.2}",
            lead_glove.x,
            crown.x
        );
        for (what, point) in [("hips", hips), ("crown", crown), ("glove", lead_glove)] {
            assert!(
                point.y > 0.0,
                "{what} is under the turf at {:.2} m",
                point.y
            );
        }
        for side in [-1.0f32, 1.0] {
            let boot = carriage.transform_point(skeleton::boot(side, gait));
            assert!(
                boot.y > -0.02,
                "a boot is through the grass at {:.2} m",
                boot.y
            );
        }
    }

    /// The keeper AFTER the dive — the seconds he spends on the grass.
    ///
    /// The gap `dump_dive` left: every column of it is a man in the air, and
    /// a save is over in half a second while a beaten keeper is down for the
    /// better part of four (`Actors::BEATEN_HOLD`). The pose the camera holds
    /// on is the one nothing has ever drawn.
    ///
    /// The carriage is the REAL one — `PlayerActor::topple` scaled by the
    /// `flat` a recorded 12° launch earns (0.95), not the constant — because
    /// how far short of horizontal he settles is the question.
    ///
    /// ```text
    /// MATCH_FIGURE_DUMP=<dir> cargo test --lib dump_sprawl -- --ignored
    /// ```
    #[test]
    #[ignore = "writes a file; run by hand when the landing changes"]
    fn dump_sprawl() {
        use super::preview::{Canvas, Lens, posed};

        const WIDE: usize = 440;
        const TALL: usize = 360;

        let Ok(directory) = std::env::var("MATCH_FIGURE_DUMP") else {
            panic!("set MATCH_FIGURE_DUMP to a directory");
        };
        let mut meshes = Assets::<Mesh>::default();
        let parts = BodyParts::tailor(&mut meshes, dump_grain());

        // What a real launch angle leaves of the sprawl, and what the ground
        // then does with it — the same two expressions `PlayerActor::topple`
        // composes, because the settle is the whole subject here.
        let flat = Actors::ease(1.0 - (12.0f32.to_radians() / FRAC_PI_2));
        let flying = Actors::SPRAWL_ANGLE * flat;
        let settled = |grounded: f32| {
            let committed = Actors::ease(
                (flying - Actors::GOES_OVER.0) / (Actors::GOES_OVER.1 - Actors::GOES_OVER.0),
            );
            -(flying + (FRAC_PI_2 - flying) * grounded * committed)
        };
        // …and the limbs alongside it: the extension given back as he lands,
        // the ground-out taking over. Both exactly as `PlayerActor::gait`
        // hands them over.
        let landed = |lead: f32, grounded: f32| {
            let mut gait = skeleton::diving(lead, 1.0 - grounded, 0.0);
            gait.grounded = grounded;
            gait
        };
        let poses: [(f32, Gait, Transform); 6] = [
            // Touchdown, arms still out and not yet settled.
            (
                2.4,
                skeleton::diving(0.9, 1.0, 0.6),
                Carriage::placed(0.0, settled(0.0), 0.05),
            ),
            // Halfway down.
            (
                2.4,
                landed(0.9, 0.5),
                Carriage::placed(0.0, settled(0.5), 0.0),
            ),
            // Lying there — the pose he holds. Three quarters on, square on,
            // and from his own head end.
            (
                2.4,
                landed(0.9, 1.0),
                Carriage::placed(0.0, settled(1.0), 0.0),
            ),
            (
                PI,
                landed(0.9, 1.0),
                Carriage::placed(0.0, settled(1.0), 0.0),
            ),
            (
                FRAC_PI_2,
                landed(0.9, 1.0),
                Carriage::placed(0.0, settled(1.0), 0.0),
            ),
            // And a forward smother, down on the pitch axis instead. POSITIVE
            // pitch: +X carries the head forward, and a keeper going down at a
            // striker's feet lands on his chest, not on his back.
            (
                2.4,
                landed(0.0, 1.0),
                Carriage::placed(-settled(1.0), 0.0, 0.0),
            ),
        ];
        let mut sheet = vec![0u8; WIDE * poses.len() * TALL * 4];
        for (column, (bearing, gait, carriage)) in poses.into_iter().enumerate() {
            let mut canvas = Canvas::new(WIDE, TALL);
            let lens = Lens {
                bearing,
                bottom: -0.15,
                top: 1.65,
            };
            posed(&mut canvas, &lens, &meshes, &parts, gait, carriage, true);
            let pixels = canvas.pixels();
            for row in 0..TALL {
                let from = row * WIDE * 4;
                let to = (row * WIDE * poses.len() + column * WIDE) * 4;
                sheet[to..to + WIDE * 4].copy_from_slice(&pixels[from..from + WIDE * 4]);
            }
        }

        let path = std::path::Path::new(&directory).join("sprawl.rgba");
        std::fs::write(&path, &sheet).expect("wrote the sheet");
        println!("{}x{} at {}", WIDE * poses.len(), TALL, path.display());
    }

    /// …and how far across the goal the top of that dive actually reaches,
    /// because "can he get to the corner" is a question with a number.
    ///
    /// The engine gives him the ground travel (see `GoalkeeperSpeedContext::
    /// Dive` — 2.0-2.9 m under the body); this is what the BODY adds on top
    /// of wherever it lands him, and the two together are what has to cover
    /// half a 7.32 m goal from a set position on the angle.
    #[test]
    fn the_dive_reaches_out_past_his_own_shoulder() {
        let carriage = Carriage::placed(0.0, -Actors::SPRAWL_ANGLE, 0.27);
        let gait = skeleton::diving(1.0, 1.0, 1.0);
        let glove = carriage.transform_point(skeleton::glove(1.0, gait));
        let hips = carriage.transform_point(Vec3::new(0.0, Physique::HIP, 0.0));
        let standing = skeleton::glove(1.0, skeleton::still());
        let across = glove.x - hips.x;
        assert!(
            across > 0.85,
            "the body is worth {across:.2} m across the goal, which is not a dive"
        );
        assert!(
            glove.x - standing.x > 0.60,
            "full stretch buys {:.2} m over standing there, which is not worth going for",
            glove.x - standing.x
        );
    }

    /// **A merged part points every vertex at a swatch, and loses nothing in
    /// the merge.** The whole trick of [`Sculptor::outfitted`] is that a
    /// vertex's UV names its colour; a vertex left on the lathe's own UVs
    /// would sample a diagonal stripe of the wardrobe sheet, and a merge
    /// that dropped vertices would open a hole in a shirt. Counted against
    /// the raw cuts, which are the same geometry by construction.
    ///
    /// Swept at BOTH grains. The merge walks a vertex list, so a coarser
    /// lathe is a different list, and "every vertex names a swatch" is
    /// exactly the kind of property that can hold at one sampling and not at
    /// another.
    #[test]
    fn a_merged_part_wears_only_swatches() {
        for grain in Grain::ALL {
            a_merged_part_wears_only_swatches_at(grain);
        }
    }

    #[test]
    fn shorts_hang_above_the_knee_with_room_at_the_hem() {
        for grain in Grain::ALL {
            let mut meshes = Assets::<Mesh>::default();
            let cuts = BodyParts::tailor(&mut meshes, grain);
            let positions = |handle: &Handle<Mesh>| {
                meshes
                    .get(handle)
                    .unwrap()
                    .attribute(Mesh::ATTRIBUTE_POSITION)
                    .unwrap()
                    .as_float3()
                    .unwrap()
            };
            let shorts = positions(&cuts.pelvis);
            let hem = shorts.iter().map(|p| p[1]).fold(f32::MAX, f32::min);
            let knee_clearance = Physique::THIGH + hem;
            assert!(
                (0.10..0.17).contains(&knee_clearance),
                "shorts end too high or cover the knee"
            );
            // Within one step of the cloth grid of it: a coarse grid leaves
            // the hem a step ragged.
            let width = shorts
                .iter()
                .filter(|p| p[1] < hem + (grain.cloth as f32 / 1000.0).max(0.010))
                .map(|p| p[0].abs())
                .fold(0.0, f32::max)
                - Physique::HIP_SPREAD;
            let thigh = positions(&cuts.thigh);
            let nearest = thigh
                .iter()
                .map(|p| (p[1] - hem).abs())
                .fold(f32::MAX, f32::min);
            let leg_width = thigh
                .iter()
                .filter(|p| (p[1] - hem).abs() < nearest + 1e-6)
                .map(|p| p[0].abs())
                .fold(0.0, f32::max);
            assert!(width > leg_width + 0.008, "the opening hugs the thigh");
            assert!(
                width < Physique::HIP_SPREAD,
                "the leg openings overlap at rest"
            );
        }
    }

    fn a_merged_part_wears_only_swatches_at(grain: Grain) {
        let mut meshes = Assets::<Mesh>::default();
        let cuts = BodyParts::tailor(&mut meshes, grain);
        let count = |handle: &Handle<Mesh>| {
            meshes
                .get(handle)
                .and_then(|mesh| mesh.attribute(Mesh::ATTRIBUTE_POSITION))
                .map_or(0, VertexAttributeValues::len)
        };
        let expected = [
            count(&cuts.torso) + count(&cuts.collar),
            count(&cuts.pelvis),
            count(&cuts.upper_arm),
            count(&cuts.torso_long) + count(&cuts.collar),
            count(&cuts.forearm) + count(&cuts.sleeve_forearm) + count(&cuts.cuff_forearm),
            count(&cuts.thigh),
            count(&cuts.shin) + count(&cuts.sock_top),
        ];

        let parts = BodyParts::new(&mut meshes, grain);
        let swatches = [
            Swatch::Skin,
            Swatch::Shirt,
            Swatch::Trim,
            Swatch::Shorts,
            Swatch::Socks,
        ];
        for (name, handle, wanted) in [
            ("torso", &parts.torso, expected[0]),
            ("pelvis", &parts.pelvis, expected[1]),
            ("arm", &parts.upper_arm, expected[2]),
            ("keeper shirt", &parts.torso_long, expected[3]),
            ("keeper forearm", &parts.forearm_sleeved, expected[4]),
            ("thigh", &parts.thigh, expected[5]),
            ("shin", &parts.shin, expected[6]),
        ] {
            let mesh = meshes.get(handle).expect("the part was built");
            let Some(VertexAttributeValues::Float32x2(uvs)) = mesh.attribute(Mesh::ATTRIBUTE_UV_0)
            else {
                panic!("the {name} lost its UVs in the merge");
            };
            assert_eq!(uvs.len(), wanted, "the {name} lost vertices in the merge");
            for uv in uvs {
                assert!(
                    swatches.iter().any(|slot| slot.contains(*uv)),
                    "a {name} vertex points at {uv:?}, which is no swatch"
                );
            }
        }
    }

    /// What one player is worth in triangles, at a given grain.
    ///
    /// Pulled out of the budget test below so the two grains can be compared
    /// against each other rather than each against a constant somebody wrote
    /// down. The comparison is the whole point: [`Grain::SPARE`] exists to be
    /// a large multiple cheaper than [`Grain::FULL`], and a change that
    /// quietly closed the gap would leave both absolute bounds satisfied.
    fn footballer_triangles(grain: Grain) -> usize {
        let mut meshes = Assets::<Mesh>::default();
        let parts = BodyParts::new(&mut meshes, grain);
        let total = parts.triangles(&meshes);
        let head = meshes.get(&parts.head).unwrap().indices().unwrap().len() / 3;
        assert!(
            head * 4 < total,
            "the head exceeds a quarter of the player's triangles"
        );
        total
    }

    /// **The geometry budget, and the gap between the two grains.**
    ///
    /// The absolute figure is here because it went unwatched once and cost a
    /// user his replay: `SIDES` and `HEAD_SIDES` went 32 to 128 on 2026-08-30
    /// and one outfielder went from ~33,000 triangles to 377,024 — an
    /// elevenfold rise, twenty-two of them on the screen at once, and nothing
    /// in the viewer counted a triangle so nothing said a word. It was found
    /// by censusing this crate by hand after a report of an unwatchable replay
    /// on an integrated part.
    ///
    /// The RATIO is here because it is the thing that actually has to hold.
    /// [`Grain::SPARE`] is not "a bit less"; it is the difference between a
    /// machine that can draw a football match and one that cannot, and a
    /// well-meaning change that took `SPARE` back up toward `FULL` would leave
    /// every absolute bound below perfectly satisfied.
    #[test]
    fn a_footballer_is_worth_his_triangles() {
        let full = footballer_triangles(Grain::FULL);
        assert!(
            (320_000..520_000).contains(&full),
            "at full grain a footballer is {full} triangles"
        );

        let spare = footballer_triangles(Grain::SPARE);
        assert!(
            (30_000..110_000).contains(&spare),
            "at spare grain a footballer is {spare} triangles"
        );

        // The gap is the whole errand. Four to one at the very least — below
        // that the coarse tier is paying the cost of a second mesh set and a
        // second look for a saving that will not carry a 2-CU part.
        assert!(
            full >= spare * 4,
            "spare grain is {spare} against full's {full}, which is only {:.1}x",
            full as f32 / spare as f32
        );

        // …and the far grain has to earn its place in memory the same way:
        // most of the men on a broadcast frame wear it.
        let far = footballer_triangles(Grain::FAR);
        assert!(
            spare >= far * 5 / 2,
            "far grain is {far} against spare's {spare}, which is only {:.1}x",
            spare as f32 / far as f32
        );
    }

    /// The grain follows the sampling tier, and the page can override it.
    ///
    /// The override is what makes the decision checkable on a machine that
    /// would never otherwise build the coarse figure — see
    /// [`ViewerConfig::grain`](crate::app::config::ViewerConfig).
    #[test]
    fn the_grain_follows_the_tier_unless_it_is_told_otherwise() {
        assert_eq!(Grain::of(Tier::Multisampled, None), Grain::FULL);
        assert_eq!(Grain::of(Tier::PostProcessed, None), Grain::SPARE);
        // Either way round, so a slow machine can be shown the sharp figure
        // and a fast one the coarse one.
        assert_eq!(Grain::of(Tier::PostProcessed, Some("full")), Grain::FULL);
        assert_eq!(Grain::of(Tier::Multisampled, Some("spare")), Grain::SPARE);
        assert_eq!(Grain::of(Tier::Multisampled, Some("far")), Grain::FAR);
        // Anything else is not an instruction. A query string is written by
        // hand, and a typo has to leave the machine's own answer standing
        // rather than silently picking one of them.
        assert_eq!(Grain::of(Tier::Multisampled, Some("sparse")), Grain::FULL);
        assert_eq!(Grain::of(Tier::PostProcessed, Some("")), Grain::SPARE);
    }

    /// The cut end of each lower limb must stay buried when it bends. Read
    /// the generated meshes, including the coarse tier, rather than checking
    /// a filler-ball radius that may no longer be used by the renderer.
    #[test]
    fn limb_roots_stay_inside_the_rounded_joint_through_flexion() {
        for grain in Grain::ALL {
            let mut meshes = Assets::<Mesh>::default();
            let cuts = BodyParts::tailor(&mut meshes, grain);
            let positions = |handle: &Handle<Mesh>| {
                meshes
                    .get(handle)
                    .unwrap()
                    .attribute(Mesh::ATTRIBUTE_POSITION)
                    .unwrap()
                    .as_float3()
                    .unwrap()
            };
            for (name, upper, lower, length, direction) in [
                (
                    "elbow",
                    &cuts.upper_arm,
                    &cuts.forearm,
                    Physique::UPPER_ARM,
                    -1.0,
                ),
                ("knee", &cuts.thigh, &cuts.shin, Physique::THIGH, 1.0),
            ] {
                // Loft rings precede the cap vertices and run bottom-up.
                let profile: Vec<Ring> = positions(upper)
                    .chunks_exact(grain.sides + 1)
                    .take_while(|ring| ring.iter().all(|p| (p[1] - ring[0][1]).abs() < 1e-6))
                    .map(|ring| {
                        let x = ring.iter().map(|p| p[0].abs()).fold(0.0, f32::max);
                        let front = ring.iter().map(|p| p[2]).fold(f32::MIN, f32::max);
                        let back = ring.iter().map(|p| p[2]).fold(f32::MAX, f32::min);
                        Ring::set(ring[0][1], x, (front - back) * 0.5, (front + back) * 0.5)
                    })
                    .collect();
                let top = positions(lower)
                    .iter()
                    .map(|p| p[1])
                    .fold(f32::MIN, f32::max);
                for degrees in (0..=140).step_by(10) {
                    let bend = Quat::from_rotation_x(direction * (degrees as f32).to_radians());
                    for p in positions(lower)
                        .iter()
                        .filter(|p| (p[1] - top).abs() < 1e-6)
                    {
                        let point = bend * Vec3::from_array(*p) - Vec3::Y * length;
                        let section = Sculptor::section(&profile, point.y);
                        assert!(
                            section.radius(point.x, point.z) < 1.0,
                            "{name} root is exposed at {degrees} degrees ({grain:?})"
                        );
                    }
                }
            }
        }
    }

    /// The face texture is laid out against the skull it wraps, and the front
    /// of that skull is a quarter of the way round the lathe.
    ///
    /// The single crossing between the mesh and the paint. Get it wrong and a
    /// squad takes the field with its eyes on the sides of its heads, which no
    /// amount of care inside the texture generator can catch.
    #[test]
    fn the_face_goes_on_the_front() {
        for grain in Grain::ALL {
            for index in 0..Profile::HEADS {
                check_front(grain, index);
            }
        }
    }

    fn check_front(grain: Grain, index: usize) {
        let head = Head::of(index).mesh(grain);
        let positions = head
            .attribute(Mesh::ATTRIBUTE_POSITION)
            .and_then(|values| values.as_float3())
            .expect("head has positions")
            .to_vec();
        let uvs = match head.attribute(Mesh::ATTRIBUTE_UV_0) {
            Some(VertexAttributeValues::Float32x2(values)) => values.clone(),
            _ => panic!("head has no texture coordinates"),
        };

        // The vertex at eye level that sticks out furthest FORWARD is the
        // middle of the face, and the texture puts the face at u = 0.25.
        let layout = BodyParts::face_layout();
        let mut front = (f32::MIN, 0.0f32);
        for (point, uv) in positions.iter().zip(&uvs) {
            if (point[1] - layout.eyes).abs() < 0.004 && point[2] > front.0 {
                front = (point[2], uv[0]);
            }
        }
        assert!(
            (front.1 - 0.25).abs() < 0.02,
            "the front of the head is at u = {}, not 0.25",
            front.1
        );

        // And `v` climbs with the model, which is why the texture is written
        // from the crown down.
        let mut lowest = (f32::MAX, 0.0f32);
        let mut highest = (f32::MIN, 0.0f32);
        for (point, uv) in positions.iter().zip(&uvs) {
            if point[1] < lowest.0 {
                lowest = (point[1], uv[1]);
            }
            if point[1] > highest.0 {
                highest = (point[1], uv[1]);
            }
        }
        assert!(lowest.1 < 0.01 && highest.1 > 0.99);
        assert!((lowest.0 - layout.foot).abs() < 1e-4);
        assert!((highest.0 - (layout.foot + layout.span)).abs() < 1e-4);
    }

    /// Every feature the texture draws is somewhere the skull actually is, in
    /// the order a face has them.
    #[test]
    fn the_features_are_in_the_right_order() {
        let layout = BodyParts::face_layout();
        assert!(layout.chin < layout.mouth);
        assert!(layout.mouth < layout.nostrils);
        assert!(layout.nostrils < layout.eyes);
        assert!(layout.eyes < layout.brow);
        assert!(layout.brow < layout.hairline);
        assert!(layout.hairline < layout.foot + layout.span);
        // The cheek half-width is what turns an angle into a distance across
        // the face, so it has to be the skull's, at eye level.
        for grain in Grain::ALL {
            for index in 0..Profile::HEADS {
                let layout = BodyParts::layout(index, 1.);
                let mesh = layout.surface.mesh(grain);
                let eye = mesh
                    .attribute(Mesh::ATTRIBUTE_POSITION)
                    .unwrap()
                    .as_float3()
                    .unwrap()
                    .chunks(grain.head_sides + 1)
                    .find(|row| (row[0][1] - layout.eyes).abs() < 1e-5)
                    .unwrap();
                assert!(
                    (layout.cheek * 0.5_f32.sqrt() - eye[grain.head_sides / 8][0]).abs() < 1e-6
                );
            }
        }
        // A face is about a fifth narrower than the head is deep, which is
        // what stops it reading as a barrel with eyes on it.
        let widest = BodyParts::SKULL
            .iter()
            .fold(0.0f32, |widest, ring| widest.max(ring.x));
        let deepest = BodyParts::SKULL
            .iter()
            .fold(0.0f32, |deepest, ring| deepest.max(ring.z));
        assert!(widest < deepest * 0.95, "{widest} across by {deepest} deep");
    }

    /// A cap of hair leaves a forehead, and the line it leaves it at is the
    /// one the face texture shades to meet.
    ///
    /// The set-back fades with height precisely so that this crossing lands
    /// somewhere a hairline belongs; a constant offset either buries the hair
    /// to the crown or sits it down over the eyebrows.
    /// ⚠ **Swept at BOTH grains**, and that is not belt-and-braces — it is the
    /// specific thing [`Grain::SPARE`] is most likely to break. The cap and
    /// the skull are two profiles that have to CONTAIN one another, and
    /// containment is decided by how finely each is sampled: the tonsure bug
    /// (a ring of bare scalp at the crown) was originally a containment that
    /// held at the authored control points and failed between them. A coarser
    /// lathe moves exactly those in-between points.
    #[test]
    fn the_hair_leaves_a_hairline() {
        for grain in Grain::ALL {
            for index in 0..Profile::HEADS {
                the_hair_leaves_a_hairline_at(grain, index);
            }
        }
    }

    fn the_hair_leaves_a_hairline_at(grain: Grain, profile: usize) {
        let layout = BodyParts::layout(profile, 1.);
        // The three caps, fullest last. Written out here rather than read back
        // off the meshes because what is being checked is the recipe.
        for (index, &(from, swell, recede)) in [
            (0.100f32, 0.005f32, 0.0498f32),
            (0.092, 0.009, 0.0586),
            (0.084, 0.017, 0.0790),
        ]
        .iter()
        .enumerate()
        {
            let rings = BodyParts::cap_rings(grain, from, swell, recede);
            // Where the cap comes out through the skin, straight up the front
            // of the head. Searched from the brow, because a fringe below that
            // is hair over the eyes.
            let emerges = (0..300)
                .map(|step| layout.brow + step as f32 * 0.0005)
                .find(|&y| {
                    let hair = Sculptor::section(&rings, y);
                    let skull = Sculptor::section(&BodyParts::skull(grain), y);
                    hair.offset + hair.z > skull.offset + skull.z
                })
                .unwrap_or_else(|| panic!("cap {index} never comes out at the front"));
            // At or below the line the face texture shades to — never above
            // it, which would leave a band of lit forehead with the hair
            // starting somewhere else entirely. Below is free: the shading
            // simply ends up underneath the cap.
            assert!(
                emerges < layout.hairline + 0.008,
                "cap {index} starts at {emerges}, above the shaded line at {}",
                layout.hairline
            );
            assert!(
                emerges > layout.brow + 0.004,
                "cap {index} comes down over the eyebrows, at {emerges}"
            );
            // And it covers the sides from the eye line up, which is where
            // the top of an ear is and where hair grows — without hanging out
            // behind the skull, which is what setting the whole ring back
            // used to do.
            // Nowhere above the hairline does the skull come back out through
            // the cap. A ring of bare scalp at the crown — which a cap that
            // closed in one shallow cone left — is a tonsure, and it is
            // invisible in every test that only looks at the front.
            for step in 0..=60 {
                let top = layout.foot + layout.span - 0.0001;
                let y = emerges + (top - emerges) * step as f32 / 60.0;
                let hair = Sculptor::section(&rings, y);
                let skull = Sculptor::section(&BodyParts::skull(grain), y);
                for turn in 0..12 {
                    let angle = turn as f32 * PI / 6.0;
                    // Where the skull's surface sits inside the cap's ellipse:
                    // under 1 is covered, over 1 is hair growing out of a
                    // scalp that is showing through it.
                    let across = angle.cos() * layout.surface.width(y) / hair.x.max(1e-4);
                    let along =
                        (skull.offset + angle.sin() * skull.z - hair.offset) / hair.z.max(1e-4);
                    assert!(
                        across * across + along * along < 1.0,
                        "cap {index} leaves scalp showing at y {y}, {angle} rad round"
                    );
                }
            }

            let temple = Sculptor::section(&rings, layout.eyes);
            let skull = Sculptor::section(&BodyParts::skull(grain), layout.eyes);
            assert!(
                temple.x > layout.surface.width(layout.eyes),
                "cap {index} is bald at the temple"
            );
            assert!(
                temple.offset - temple.z > skull.offset - skull.z - swell - 0.002,
                "cap {index} is a mullet: it reaches {} behind a skull that stops at {}",
                temple.offset - temple.z,
                skull.offset - skull.z
            );
        }
    }

    /// The man on the ball does not run like the twenty-one who have not got
    /// it: lower over it, arms wider, and genuinely shorter.
    #[test]
    fn the_carrier_runs_over_the_ball() {
        let mut gait = still();
        gait.carrying = 1.0;
        assert!(crown(gait).y < crown(still()).y - 0.02, "not lower");
        assert!(crown(gait).z > crown(still()).z + 0.05, "not over it");
        assert!(
            glove(1.0, gait).x.abs() > glove(1.0, still()).x.abs() + 0.02,
            "arms not out"
        );
        // But still a footballer running, not a man in a crouch.
        assert!(crown(gait).y > crown(still()).y - 0.10);
    }

    /// A man running at `speed`, at `phase`, as the renderer would build
    /// him going straight ahead — the fixture the two stride-cycle harnesses
    /// below share.
    fn striding_at(speed: f32, phase: f32) -> Gait {
        let mut gait = running((speed / Actors::SPRINT).clamp(0.0, 1.0));
        gait.phase = phase;
        let (stride, ground) = Actors::stride_of(7, speed, Vec2::Y);
        gait.carry_ground = ground;
        gait.cadence = speed * PI / stride;
        gait
    }

    #[test]
    fn running_recovery_stays_below_a_high_knee_pose() {
        // Include the substitution run, player variation and both ends of
        // the per-step knee variation. Checking the thigh direction avoids
        // Euler angles wrapping a deeply bent knee back below 90 degrees.
        for speed in [1.4, 3.0, 6.0, 8.25, 8.75] {
            let mut highest_knee = 0.0_f32;
            let mut highest_boot = 0.0_f32;
            for id in 1..=24 {
                for jitter in [-1.0, 1.0] {
                    let mut gait = striding_at(speed, 0.0);
                    gait.carry_ground = Actors::stride_of(id, speed, Vec2::Y).1;
                    gait.spring = Complexion::spring(id);
                    gait.jitter.y = jitter;
                    for frame in 0..120 {
                        gait.phase = frame as f32 * TAU / 120.0;
                        let thigh = step_of(Limb::Hip, 1.0, Vec3::ZERO, gait).rotation * -Vec3::Y;
                        highest_knee = highest_knee.max(thigh.z.atan2(-thigh.y));
                        highest_boot = highest_boot.max(boot(1.0, gait).y);
                    }
                }
            }
            assert!(
                highest_knee < 55.0_f32.to_radians(),
                "at {speed} m/s the thigh lifts {:.1} degrees",
                highest_knee.to_degrees()
            );
            assert!(
                highest_boot < 0.55,
                "at {speed} m/s the recovering boot rises {highest_boot:.3} m"
            );
        }
    }

    /// **One whole stride, twelve frames of it, side-on and from behind the
    /// shoulder.**
    ///
    /// `dump_gait` shows four instants of a run; a run is not four instants,
    /// it is the path between them, and the faults that read as "wooden"
    /// live in the path — a heel that never comes up, a stance knee that
    /// never gives, a body that rides flat over both. Twelve columns is
    /// enough to see the shape of every joint through the cycle at a
    /// glance, and the second row is the view most of a match is watched
    /// from.
    ///
    /// ```text
    /// MATCH_CYCLE_SPEED=6 MATCH_FIGURE_DUMP=<dir> cargo test --lib dump_cycle -- --ignored
    /// ffmpeg -f rawvideo -pix_fmt rgba -s 2400x960 -i <dir>/cycle.rgba cycle.png
    /// ```
    #[test]
    #[ignore = "writes a file; run by hand when the run cycle changes"]
    fn dump_cycle() {
        use super::preview::{Canvas, Lens, figure};

        const WIDE: usize = 200;
        const TALL: usize = 480;
        const STEPS: usize = 12;
        let Ok(directory) = std::env::var("MATCH_FIGURE_DUMP") else {
            panic!("set MATCH_FIGURE_DUMP to a directory");
        };
        let speed: f32 = std::env::var("MATCH_CYCLE_SPEED")
            .ok()
            .and_then(|speed| speed.parse().ok())
            .unwrap_or(6.0);
        let mut meshes = Assets::<Mesh>::default();
        let parts = BodyParts::tailor(&mut meshes, dump_grain());
        let rows = [FRAC_PI_2, 0.6];
        let mut sheet = vec![0u8; WIDE * STEPS * TALL * rows.len() * 4];
        for (row, bearing) in rows.iter().enumerate() {
            for column in 0..STEPS {
                let phase = column as f32 * TAU / STEPS as f32;
                let mut canvas = Canvas::new(WIDE, TALL);
                let lens = Lens {
                    bearing: *bearing,
                    bottom: -0.05,
                    top: 1.95,
                };
                figure(
                    &mut canvas,
                    &lens,
                    &meshes,
                    &parts,
                    striding_at(speed, phase),
                );
                let pixels = canvas.pixels();
                for y in 0..TALL {
                    let from = y * WIDE * 4;
                    let to = ((row * TALL + y) * WIDE * STEPS + column * WIDE) * 4;
                    sheet[to..to + WIDE * 4].copy_from_slice(&pixels[from..from + WIDE * 4]);
                }
            }
        }
        let path = std::path::Path::new(&directory).join("cycle.rgba");
        std::fs::write(&path, &sheet).expect("wrote the sheet");
        println!(
            "{}x{} at {}",
            WIDE * STEPS,
            TALL * rows.len(),
            path.display()
        );
    }

    /// **…and the same stride as numbers**: every joint that matters, at
    /// twenty-four points of the cycle, at a walk, a jog and a sprint.
    ///
    /// The picture says whether it looks right; this says by how much. The
    /// numbers that decided the September 2026 leg model came off this
    /// table. The mid-stance line at the bottom checks
    /// [`Joint::sink`] that does not go through a tolerance: the socket has
    /// to have come down by exactly what the loaded knee cost.
    #[test]
    #[ignore = "prints; run by hand when the run cycle changes"]
    fn measure_cycle() {
        let flat = boot(1.0, still()).y;
        for speed in [1.4f32, 3.0, 6.0, 8.25, 8.75] {
            println!("speed {speed:.1} m/s");
            println!(
                "  {:>6} {:>7} {:>7} {:>7} {:>7} {:>7} {:>7} {:>7} {:>7} {:>7} {:>7} {:>7}",
                "phase",
                "hip°",
                "knee°",
                "ankle°",
                "bootY",
                "bootZ",
                "crownY",
                "chestP",
                "chestR",
                "chestY",
                "pelvY",
                "shldr°"
            );
            let hip_at = Vec3::new(Physique::HIP_SPREAD, Physique::HIP, 0.0);
            let knee_at = Vec3::new(0.0, -Physique::THIGH, 0.0);
            let spine_at = Vec3::new(0.0, Physique::HIP, 0.0);
            let shoulder_at = Vec3::new(Physique::SHOULDER_SPREAD, Physique::SHOULDER, 0.0);
            let pitch = |transform: Transform| {
                let forward = transform.rotation * Vec3::Z;
                (-forward.y).atan2(forward.z)
            };
            for index in 0..24 {
                let phase = index as f32 * TAU / 24.0;
                let gait = striding_at(speed, phase);
                let torso = step(Limb::Torso, 0.0, spine_at, gait);
                let (yaw, lean, roll) = torso.rotation.to_euler(EulerRot::YXZ);
                let sole = boot(1.0, gait);
                println!(
                    "  {:>6.2} {:>7.1} {:>7.1} {:>7.1} {:>7.3} {:>7.3} {:>7.3} {:>7.1} {:>7.1} \
                     {:>7.1} {:>7.1} {:>7.1}",
                    phase,
                    pitch(step(Limb::Hip, 1.0, hip_at, gait)).to_degrees(),
                    pitch(step(Limb::Knee, 1.0, knee_at, gait)).to_degrees(),
                    pitch(step(Limb::Ankle, 1.0, Physique::ANKLE, gait)).to_degrees(),
                    sole.y - flat,
                    sole.z,
                    crown(gait).y,
                    lean.to_degrees(),
                    roll.to_degrees(),
                    yaw.to_degrees(),
                    step(Limb::Pelvis, 0.0, spine_at, gait)
                        .rotation
                        .to_euler(EulerRot::YXZ)
                        .0
                        .to_degrees(),
                    pitch(step(Limb::Shoulder, 1.0, shoulder_at, gait)).to_degrees(),
                );
            }
            let gait = striding_at(speed, PI);
            let fall = Joint::footfall(&gait);
            println!(
                "  mid-stance: socket y {:.4} (standing {:.4}), settle {:.4}, loading {:.3}, \
                 stepping {:.3}, knee {:.1}°, contact {:.2} rad ({:.0}% of the cycle, \
                 {:+.2}/{:+.2} m)",
                step(Limb::Hip, 1.0, hip_at, gait).translation.y,
                Physique::HIP,
                Joint::settle(&gait).0,
                Joint::loading(&gait),
                Joint::stepping(&gait),
                Joint::tucking(&gait, PI).to_degrees(),
                fall.contact(),
                100.0 * fall.contact() / TAU,
                boot(1.0, striding_at(speed, fall.planted)).z,
                boot(1.0, striding_at(speed, fall.leaving)).z,
            );
        }
    }

    /// A sole the hold turns the leg onto lands where it is held, and one held
    /// where the stride has it takes no turn at all.
    #[test]
    fn a_held_sole_lands_where_it_is_held() {
        for gait in [still(), running(0.3), running(0.8)] {
            let posture = Posture::of(&gait);
            for (index, leg) in Physique::legs(&gait, &posture).into_iter().enumerate() {
                let (none, _) = leg.reach(&posture, leg.sole, (-1.0, 1.0));
                assert!(
                    none.length() < 1e-4,
                    "held where it stands, it turns by {none:?}"
                );
                let to = leg.sole + Vec3::new(0.04, -0.01, -0.06);
                let (turn, misses) = leg.reach(&posture, to, (-1.0, 1.0));
                let mut held = gait;
                held.hold[index] = Hold {
                    flex: turn.x,
                    splay: turn.y,
                    fold: turn.z,
                    lift: 0.0,
                    weight: 1.0,
                };
                let landed = Physique::legs(&held, &posture)[index].sole;
                assert!(
                    landed.distance(to) < 0.005 + misses,
                    "held at {to:?}, drawn at {landed:?}"
                );
            }
        }
    }

    /// **What each joint costs to pose**, in nanoseconds a call, for the
    /// outfielder's fifteen joints and the keeper's hand, over a spread of
    /// gaits — where `Actors::pose_joints` spends its time.
    #[test]
    #[ignore = "prints; run by hand when posing cost is in question"]
    fn profile_pose() {
        use std::hint::black_box;
        use std::time::Instant;
        const CALLS: u32 = 20_000;
        let hips = Vec3::new(0.0, Physique::HIP, 0.0);
        let rig = [
            ("pelvis", Limb::Pelvis, 0.0, hips),
            ("torso", Limb::Torso, 0.0, hips),
            (
                "head",
                Limb::Head,
                0.0,
                Vec3::new(0.0, Physique::TORSO, 0.0),
            ),
            (
                "shoulder",
                Limb::Shoulder,
                -1.0,
                Vec3::new(-Physique::SHOULDER_SPREAD, Physique::SHOULDER, 0.0),
            ),
            (
                "shoulder",
                Limb::Shoulder,
                1.0,
                Vec3::new(Physique::SHOULDER_SPREAD, Physique::SHOULDER, 0.0),
            ),
            (
                "elbow",
                Limb::Elbow,
                -1.0,
                Vec3::new(0.0, -Physique::UPPER_ARM, 0.0),
            ),
            (
                "elbow",
                Limb::Elbow,
                1.0,
                Vec3::new(0.0, -Physique::UPPER_ARM, 0.0),
            ),
            (
                "wrist",
                Limb::Wrist,
                -1.0,
                Vec3::new(0.0, -Physique::FOREARM - Physique::WRIST_DROP, 0.0),
            ),
            (
                "wrist",
                Limb::Wrist,
                1.0,
                Vec3::new(0.0, -Physique::FOREARM - Physique::WRIST_DROP, 0.0),
            ),
            (
                "hip",
                Limb::Hip,
                -1.0,
                Vec3::new(-Physique::HIP_SPREAD, Physique::HIP, 0.0),
            ),
            (
                "hip",
                Limb::Hip,
                1.0,
                Vec3::new(Physique::HIP_SPREAD, Physique::HIP, 0.0),
            ),
            (
                "knee",
                Limb::Knee,
                -1.0,
                Vec3::new(0.0, -Physique::THIGH, 0.0),
            ),
            (
                "knee",
                Limb::Knee,
                1.0,
                Vec3::new(0.0, -Physique::THIGH, 0.0),
            ),
            ("ankle", Limb::Ankle, -1.0, Physique::ANKLE),
            ("ankle", Limb::Ankle, 1.0, Physique::ANKLE),
            ("finger", Limb::Finger(1), 1.0, Vec3::ZERO),
            ("knuckle", Limb::Knuckle(1), 1.0, Vec3::ZERO),
        ];
        let gaits = [
            ("still", still()),
            ("jog", running(0.5)),
            ("sprint", running(1.0)),
            ("kick", kicking(0.0)),
            ("dive", diving(1.0, 1.0, 0.5)),
            ("shuffle", travelling(0.4, 1.0, 0.0, 0.3)),
        ];
        print!("{:<10}", "ns/call");
        for (name, _) in &gaits {
            print!("{name:>16}");
        }
        println!("\n{:<10}{}", "", "      pose place".repeat(gaits.len()));
        let mut outfielder = vec![0.0f64; gaits.len()];
        for (index, (name, limb, side, origin)) in rig.iter().enumerate() {
            let joint = Joint::new(Entity::PLACEHOLDER, *limb, *side, *origin);
            print!("{name:<10}");
            for (column, (_, gait)) in gaits.iter().enumerate() {
                let posture = Posture::of(gait);
                let rotation = joint.pose_in(gait, &posture);
                let clock = Instant::now();
                for _ in 0..CALLS {
                    black_box(joint.pose_in(black_box(gait), black_box(&posture)));
                }
                let pose = clock.elapsed().as_nanos() as f64 / f64::from(CALLS);
                let clock = Instant::now();
                for _ in 0..CALLS {
                    black_box(joint.place_in(black_box(&posture), black_box(rotation)));
                }
                let place = clock.elapsed().as_nanos() as f64 / f64::from(CALLS);
                print!("{pose:>10.0}{place:>6.0}");
                if index < 15 {
                    outfielder[column] += pose + place;
                }
            }
            println!();
        }
        print!("{:<10}", "posture");
        for (column, (_, gait)) in gaits.iter().enumerate() {
            let clock = Instant::now();
            for _ in 0..CALLS {
                black_box(Posture::of(black_box(gait)));
            }
            let posture = clock.elapsed().as_nanos() as f64 / f64::from(CALLS);
            outfielder[column] += posture;
            print!("{posture:>16.0}");
        }
        println!();
        print!("{:<10}", "15 joints");
        for total in outfielder {
            print!("{total:>16.0}");
        }
        println!();
    }
}
