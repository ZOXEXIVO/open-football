use crate::app::quality::Tier;
use crate::art::textures::Textures;
use crate::render::color::Color;
use crate::render::color::LinearRgba;
use crate::render::mesh::{Indices as Elements, Mesh as SurfaceMesh};
use crate::render::shadow::SUN as SUN_DIRECTION;
use crate::scene::crowd::{Stand, Stature, Terrace, Throng};
use crate::scene::field::Field;
use glam::{Quat, Vec2, Vec3, Vec4};
#[cfg(test)]
use std::env::var;
use std::f32::consts::{FRAC_PI_2, PI, TAU};
#[cfg(test)]
use std::fs::write;
#[cfg(test)]
use std::path::Path;

#[cfg(test)]
mod field_review;

mod surface;
mod terracing;
mod wear;
use crate::scene::crowd::Seating;
use surface::Surface;
use wear::Wear;
pub(crate) mod ground;
pub(crate) mod terraces;
use terracing::Terracing;

/// One bank of seating, as the box it fills and the turn that points it at
/// the pitch.
///
/// A stand between the lens and the play is not scenery, it is a wall. The
/// rig used to have one place to stand, so there was one wall and the fix was
/// simply not to build it — the near touchline was left open because that is
/// where the gantry hangs. Now the rig walks all the way round, so all four
/// sides stand and whichever one it is inside steps aside instead: a camera
/// behind the goal is *in* the end stand, and not drawing that stand is what
/// being there looks like.
pub struct Bank {
    /// Turns a point from the world into the bank's own frame, where the box
    /// below is axis-aligned.
    frame: Quat,
    /// Half the width across the front.
    flank: f32,
    /// Centre spot to the front row. There is deliberately no far bound —
    /// see [`Bank::encloses`] for why the test is a half-space in depth.
    near: f32,
    /// Ceiling on the test: above this the lens is treated as looking over
    /// the bank rather than through it. Higher than the seating actually
    /// stands — see `Bank::CLEARANCE`.
    top: f32,
}

impl Bank {
    const CLEARANCE: f32 = 7.3;

    /// Is this world-space point inside the bank, or behind it?
    ///
    /// Project the line to midfield onto the front row. A high camera
    /// behind the last row can still be looking through the roof.
    fn encloses(&self, point: Vec3) -> bool {
        let local = self.frame * point;
        local.z >= self.near
            && local.x.abs() * self.near <= self.flank * local.z
            && local.y * self.near <= self.top * local.z
    }
}

/// **One bank, planned but not yet poured.**
///
/// Everything about a flight of steps that comes off the FIXTURE, worked out
/// in one pass so the four of them can be built one frame at a time without
/// the arithmetic being done four frames apart from the venue it answers to.
pub struct BankPlan {
    terrace: Terrace,
    stand: Stand,
    /// The rotation about Y that points this bank inward.
    turn: f32,
    /// Anything that differs per bank. Without it all four draw the same
    /// crowd in the same places and the two ends are visibly one photograph.
    seed: u32,
}

/// What the desktop memory harness in [`crate::app::bill`] needs to seat a
/// bank without a `World` behind it. Nothing in the running viewer reads a
/// plan except [`Pitch::raise_bank`], which owns it.
impl BankPlan {
    fn extent(&self) -> Bank {
        Bank {
            // World → local is the inverse of the placement turn.
            frame: Quat::from_rotation_y(-self.turn),
            flank: self.terrace.length * 0.5 + 1.0,
            near: self.terrace.from,
            top: self.terrace.crest() + Bank::CLEARANCE,
        }
    }

    fn layout(&self, throng: Throng) -> Seating {
        Seating::plan(&self.terrace, throng)
    }
}

#[cfg(test)]
impl BankPlan {
    pub(crate) fn terrace(&self) -> &Terrace {
        &self.terrace
    }

    pub(crate) fn stand(&self) -> Stand {
        self.stand
    }
}

pub struct Stands;

impl Stands {
    /// How many banks a ground has, which is what the bring-up spends its
    /// courses on. Named here rather than counted there, so the two cannot
    /// drift — see [`Self::plan`], which builds exactly this many.
    pub const BANKS: usize = 4;

    /// **The four banks as the flights of steps they are**: how far round, how
    /// far back off the paint, how many rows at a GREAT ground, and how high
    /// one step is. What `stature` does to the row count is the whole
    /// difference between Old Trafford and an academy pitch.
    ///
    /// **A great ground is 34 rows and 24 m of stand**, up from 21 and 13.4.
    /// Thirteen metres is a lower tier, and a bowl built to only that reads as
    /// a low wall with a great deal of sky over it whoever is playing — which
    /// is what a Moscow derby looked like.
    ///
    /// The rake that gets there is steeper than a staircase: 0.72 m up for
    /// 0.95 m back is 37°, and no step anybody walks up is built like that. It
    /// is not pretending to be one. A real ground reaches this height by
    /// STACKING tiers — a lower bowl, a cantilever, an upper ring — and one
    /// rake standing in for three is the trade this scene makes, so the rake is
    /// pitched at the steepest a real upper tier is built to rather than at the
    /// shallowest a step can be. The alternative is depth, and there is none to
    /// spend: see [`Pitch::TREAD`].
    ///
    /// The two touchlines first. The near one used to be left out because the
    /// broadcast gantry hangs over it and a stand there is a wall across the
    /// shot — but the rig walks all the way round the ground now, so leaving it
    /// out is a hole in the stadium from three quarters of the arc. It is built
    /// like the others and [`Bank::cull`] takes out whichever one the lens is
    /// inside, which is what standing in a stand actually looks like.
    ///
    /// Then both ends, rotated a quarter turn so their rows recede down the x
    /// axis instead of the z one — one each way, which is what puts them behind
    /// opposite goals.
    pub fn plan(stature: Stature) -> Vec<BankPlan> {
        let along = Field::HALF_LENGTH + Pitch::END_MARGIN;
        let across = Field::HALF_WIDTH + Pitch::SIDE_MARGIN;
        // How far each bank wraps past the corner of the playing surface. A
        // great ground carries its terracing well round the corners; a village
        // one stops at the goal line, and left at the full wrap would read as
        // a running track rather than as a small stadium.
        let touchline_span = along * 2.0 + stature.overhang(6.0, 30.0);
        let side = across + Pitch::SIDE_SETBACK;
        // Stop the end terraces at the side stands. Overlapping steps and
        // spectators in those corners switch depth order as the camera moves.
        let end_span = (across * 2.0 + stature.overhang(4.0, 24.0)).min(2. * side - 0.10);
        let end = along + Pitch::END_SETBACK;

        let mut plans: Vec<BankPlan> = [
            (Stand::Side, 0.0, touchline_span, side, 34, 0.72),
            (Stand::Side, PI, touchline_span, side, 34, 0.72),
            (Stand::HomeEnd, FRAC_PI_2, end_span, end, 31, 0.70),
            (Stand::AwayEnd, -FRAC_PI_2, end_span, end, 31, 0.70),
        ]
        .into_iter()
        .enumerate()
        .map(
            |(bank, (stand, turn, length, from, most, riser))| BankPlan {
                terrace: Terrace {
                    length,
                    rows: stature.rows(most),
                    riser,
                    tread: Pitch::TREAD,
                    from,
                    slab: Pitch::SLAB,
                },
                stand,
                turn,
                seed: bank as u32 + 1,
            },
        )
        .collect();
        // Reversed once here rather than popped off the front every course: a
        // `Vec` has no cheap front, and the order the banks appear in is worth
        // controlling — the far touchline is what the rest shot is pointed at.
        plans.reverse();
        plans
    }
}

/// Accumulates every pitch marking into a single flat mesh.
///
/// Painted lines are all the same thing — a strip of white a few centimetres
/// wide lying on the turf — so they are built as quads in one buffer rather
/// than as a few hundred entities. Circles and arcs are just segmented strips.
struct LineMesh {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    edges: Vec<[f32; 4]>,
    indices: Vec<u32>,
    height: f32,
    half_width: f32,
}

impl LineMesh {
    fn new(height: f32, width: f32) -> Self {
        LineMesh {
            positions: Vec::new(),
            normals: Vec::new(),
            edges: Vec::new(),
            indices: Vec::new(),
            height,
            half_width: width * 0.5,
        }
    }

    /// A straight strip between two points on the turf, given as `(x, z)`.
    /// Both ends overshoot by half the line width so corners close up.
    fn segment(&mut self, from: Vec2, to: Vec2) {
        let direction = (to - from).normalize_or_zero();
        if direction == Vec2::ZERO {
            return;
        }
        let across = Vec2::new(-direction.y, direction.x);
        let from = from - direction * self.half_width;
        let to = to + direction * self.half_width;

        self.strip([(from, across), (to, across)], Field::HALF_WIDTH);
    }

    /// Share the edges between adjacent quads so translucent pixels at
    /// arc joins are painted exactly once.
    fn strip(&mut self, points: impl IntoIterator<Item = (Vec2, Vec2)>, limit: f32) {
        for (i, (centre, across)) in points.into_iter().enumerate() {
            for side in [-1., 1.] {
                let normal = across * side;
                // XZ points outwards. Y caps expansion before an arc folds
                // over its centre. W converts signed metres to half-widths.
                let edge = [normal.x, limit, normal.y, side / self.half_width];
                self.push_vertex(centre + normal * self.half_width, edge);
            }
            if i > 0 {
                let a = self.positions.len() as u32 - 4;
                self.indices
                    .extend_from_slice(&[a, a + 1, a + 3, a, a + 3, a + 2]);
            }
        }
    }

    fn rectangle(&mut self, centre: Vec2, size: Vec2) {
        let half = size * 0.5;
        let corners = [
            centre + Vec2::new(-half.x, -half.y),
            centre + Vec2::new(half.x, -half.y),
            centre + Vec2::new(half.x, half.y),
            centre + Vec2::new(-half.x, half.y),
        ];
        for index in 0..4 {
            self.segment(corners[index], corners[(index + 1) % 4]);
        }
    }

    /// Angles run from the +X axis toward +Z.
    fn arc(&mut self, centre: Vec2, radius: f32, from: f32, to: f32) {
        let steps = (((to - from).abs() / TAU) * 96.0).ceil().max(2.0) as usize;
        let points = (0..=steps).map(|step| {
            let angle = from + (to - from) * (step as f32 / steps as f32);
            let radial = Vec2::from_angle(angle);
            (centre + radial * radius, radial)
        });
        self.strip(points, radius - self.half_width);
    }

    fn circle(&mut self, centre: Vec2, radius: f32) {
        self.arc(centre, radius, 0.0, TAU);
    }

    /// A filled spot — penalty and centre marks.
    fn spot(&mut self, centre: Vec2, radius: f32) {
        const STEPS: usize = 16;
        let hub = self.positions.len() as u32;
        self.push_vertex(centre, [0.; 4]);
        for step in 0..=STEPS {
            let angle = TAU * (step as f32 / STEPS as f32);
            self.push_vertex(centre + Vec2::from_angle(angle) * radius, [0.; 4]);
        }
        for step in 0..STEPS as u32 {
            self.indices
                .extend_from_slice(&[hub, hub + step + 1, hub + step + 2]);
        }
    }

    fn push_vertex(&mut self, point: Vec2, edge: [f32; 4]) {
        self.positions.push([point.x, self.height, point.y]);
        self.normals.push([0.0, 1.0, 0.0]);
        self.edges.push(edge);
    }

    fn build(self) -> SurfaceMesh {
        SurfaceMesh {
            positions: self.positions,
            normals: self.normals,
            colors: self.edges,
            indices: Some(Elements::new(self.indices)),
            ..Default::default()
        }
    }
}

/// **How well this ground is kept**, and everything that follows from it.
///
/// The stands answer to the fixture — see [`Stature`] — and the pitch inside
/// them used to answer to nobody: one calibrated green, one mow, one wear
/// field, laid identically at a cup final and at an under-18s game on a
/// training pitch. A ground whose concrete says village and whose grass says
/// Wembley is a ground that reads as a stadium kit with the wrong lawn in it,
/// and it is the surface that gives it away, because the surface is most of
/// the picture.
///
/// So one number off the same fixture ([`Stature::keeping`]) grades the whole
/// playing surface, and the top of the ladder is EXACTLY the pitch that was
/// calibrated: everything here is written as a distance travelled from
/// [`Pitch::MOWN`] and its pair, so at a great ground every constant below
/// falls out of the arithmetic and leaves the picture untouched. That is
/// pinned by `a_great_ground_is_the_pitch_that_was_calibrated`, and it is the
/// only reason a graded pitch is safe to add to a colour that took an evening
/// and five rejected stops to place.
///
/// **Four things go wrong at once at a poor ground, and they are four
/// different things** — which is the point, because any one of them alone
/// reads as a rendering bug rather than as a worse pitch:
///
/// - **The green.** Thin, unfed grass with the dry stuff showing through it is
///   paler, yellower and much less saturated than a fed sward. See
///   [`Self::sward`].
/// - **The mow.** Stripes are a cylinder mower with a roller behind it. A
///   pitch cut with a rotary mower has none, and that absence is the single
///   most recognisable thing in here. See [`Self::mow`].
/// - **The wear.** A great ground's goalmouth is sanded, seeded and watered
///   between matches and is still green in April; a park pitch's is bare
///   earth. See [`Self::worn`].
/// - **The sward itself.** Patchy cover, moss and the places it never took.
///   See [`Self::rough`].
///
/// The pitch and apron share the blade colour. Only the pitch carries traffic.
#[derive(Clone, Copy)]
pub struct Upkeep {
    /// 0 at a park pitch, 1 at a great ground.
    kept: f32,
}

impl Upkeep {
    /// A thinner, warmer sward where the underlying soil shows through.
    const TIRED: Color = Color::srgb(0.201, 0.247, 0.189);

    /// How much harder a neglected pitch wears, and how much rougher its sward
    /// is, against a great ground's.
    ///
    /// Wear increases the pressure of foot traffic. Mottle scales colour
    /// differences caused by drainage and growth across the whole surface.
    /// Keep surface roughness below the mowing contrast so the lanes remain
    /// readable. `the_sward_never_shouts_over_the_mow` checks the ratio in
    /// linear colour space, where the shader applies it, and also keeps a
    /// park pitch visibly rougher than a well-maintained ground.
    const WORN: f32 = 2.4;
    const MOTTLE: f32 = 2.25;

    /// What the perimeter keeps of its floodlighting at the bottom of the
    /// ladder.
    ///
    /// The boards and the lit strip along their tops are a floodlit ground's;
    /// a village one has painted hoardings and whatever the sky is doing. Not
    /// nought — they are still boards, and a strip of pure black round the
    /// edge of the play would be a heavier mark on the picture than the lit
    /// one it replaced.
    const UNLIT: f32 = 0.30;

    /// Reads the fixture, through the same [`Stature`] the stands are built
    /// off.
    pub fn of(stature: Stature) -> Self {
        Upkeep {
            kept: stature.keeping(),
        }
    }

    /// A ground anywhere on the ladder, for the tests: `1.0` is the pitch that
    /// was calibrated and `0.0` is the park pitch at the other end of it.
    #[cfg(test)]
    pub(crate) const fn at(kept: f32) -> Upkeep {
        Upkeep { kept }
    }

    /// Base grass colour shared by the pitch and its surround.
    ///
    /// Interpolated in the space both endpoints were WRITTEN in, which is the
    /// sRGB one. Neither was placed by arithmetic — each is a rendered picture
    /// somebody looked at — so the honest thing between them is the straight
    /// line joining the two numbers that were actually judged, and the power
    /// law in [`Self::TIRED`] then makes the walk between them close to even
    /// on screen as well.
    fn sward(&self) -> Color {
        let great = Pitch::MOWN;
        let tired = Self::TIRED;
        Color::srgb(
            tired.red + (great.red - tired.red) * self.kept,
            tired.green + (great.green - tired.green) * self.kept,
            tired.blue + (great.blue - tired.blue) * self.kept,
        )
    }

    /// **The stripe**, as the multiplier the band mown the other way puts on
    /// [`Self::sward`], channel by channel, in the linear space the shader
    /// works in.
    ///
    /// Two things are kept apart in here and they are easy to run together.
    ///
    /// Start with the difference between the two cuts and fade it as the
    /// grass gets longer and loses its common direction.
    fn mow(&self) -> Vec3 {
        let great = Pitch::MOWN;
        let against = Pitch::AGAINST;
        let ratio = Vec3::new(
            against.red / great.red,
            against.green / great.green,
            against.blue / great.blue,
        );

        let sward = self.sward();
        let turned = LinearRgba::from(Color::srgb(
            sward.red * ratio.x,
            sward.green * ratio.y,
            sward.blue * ratio.z,
        ));
        let sward = LinearRgba::from(sward);
        let full = Vec3::new(
            turned.red / sward.red,
            turned.green / sward.green,
            turned.blue / sward.blue,
        );

        Vec3::ONE + (full - Vec3::ONE) * self.kept.sqrt()
    }

    /// How hard the ground wears where it is played on, against a great
    /// ground's — see [`Self::WORN`].
    fn worn(&self) -> f32 {
        1.0 + (Self::WORN - 1.0) * (1.0 - self.kept)
    }

    /// How uneven the sward is, against a great ground's — see
    /// [`Self::MOTTLE`].
    fn rough(&self) -> f32 {
        1.0 + (Self::MOTTLE - 1.0) * (1.0 - self.kept)
    }

    /// **The paint**, which is the one thing on a poor pitch that is not a
    /// different colour so much as a worse one.
    ///
    /// A great ground is re-marked before every match with a wheeled
    /// transfer marker over a surface flat enough to take it. A park pitch is
    /// marked over a sward that is half moss, by somebody who did it a
    /// fortnight ago — so the line is not white, it is the grey-green of paint
    /// that has been rained on and grown through. It keeps its width: a
    /// thinner line would be a different pitch rather than a worse one, and
    /// the markings are load-bearing for reading the play.
    fn paint(&self) -> Color {
        const FRESH: Vec3 = Vec3::new(0.93, 0.95, 0.93);
        const WEATHERED: Vec3 = Vec3::new(0.74, 0.75, 0.71);
        let paint = WEATHERED + (FRESH - WEATHERED) * self.kept;
        Color::srgb(paint.x, paint.y, paint.z)
    }

    /// How much of the perimeter's floodlighting this ground has — see
    /// [`Self::UNLIT`]. Multiplies the emissive on the boards and on the lit
    /// strip above them, and nothing else: the structure is the same
    /// structure, it is simply not lit.
    fn lit(&self) -> f32 {
        Self::UNLIT + (1.0 - Self::UNLIT) * self.kept
    }
}

/// **One pass of the mower**, and everything that tells it from the pass
/// beside it.
///
/// The mow used to be a single number: a tint, per band, over one sheet
/// sampled identically everywhere on the ground. That is not a stripe, it is
/// a stripe PAINTED on, and it is most of what makes a pitch read as carpet —
/// a printed band does not know where the camera is, so it stays the darker
/// of the two from the halfway line, from behind the goal and from the deck,
/// and real ones do not.
///
/// A mowing stripe is not a second green at all. It is the same grass with its
/// leaves lying the other way: bent away from the lens a leaf shows its face
/// and the sky on it, bent toward the lens it shows its own shadow. So the
/// three things that differ between two bands here are three ways of saying
/// that one fact, and only the first of them is a colour.
#[derive(Clone, Copy)]
struct Pass {
    /// The multiplier this band puts on the sheet: one where the mower was
    /// going away from the roller, [`Upkeep::mow`] where it was coming back.
    ///
    /// The tint carries the stripe at broadcast distance, where the blade
    /// normals have already been averaged by the mip chain.
    tint: Vec3,
    /// Which way the leaves are lying, as a mirror of the sheet down the mow
    /// line: `1.0` with the roller, `-1.0` against it.
    ///
    /// This is the half of a stripe a tint could never carry. The UVs mirror,
    /// which turns the sheet's own comb round — and the TANGENT FRAME mirrors
    /// with them, which turns the relief round, so the two bands present
    /// opposite faces of every leaf to the one light in the scene. That
    /// contrast is worked out per pixel from the geometry rather than baked
    /// into a vertex, which is why it holds up as the rig walks round the
    /// ground.
    ///
    /// Free: no second sheet, no second material, and above all no second
    /// shader — the one thing this scene cannot afford (see
    /// [`crate::app::bringup`], where a program the browser has not seen costs
    /// about six seconds to link).
    facing: f32,
    /// Where in the sheet this pass starts, in tiles.
    ///
    /// The tile is two metres across a pitch that is a hundred, so one
    /// continuous set of UVs prints the same square of grass fifty times down
    /// the length of the ground and does it in lockstep across every band.
    /// That is a lattice, and the eye finds a lattice at any contrast once it
    /// repeats — the same failure [`Textures::turf`] refuses to put anything
    /// larger than a leaf in the tile to avoid. A phase per band breaks the
    /// columns of it; `facing` breaks the rows.
    phase: Vec2,
}

impl Pass {
    /// **How deep each pass was rolled**, as a multiplier on the stripe.
    ///
    /// A mow is not fifteen identical bands. The roller bites harder on one
    /// pass than on the next — the operator's speed, how wet it was under him,
    /// how much of the last pass he overlapped — and a drone shot of any real
    /// ground shows it plainly: some stripes shout and the one beside them is
    /// barely there.
    ///
    /// A quarter either way, hashed off the band's own index so a ground looks
    /// the same every time it is built, and then **divided by its own mean
    /// over the bands that carry a stripe** — which is what makes this exactly
    /// free. However the individual passes came out, the average of the mow is
    /// the calibrated pair and stays the calibrated pair; see
    /// [`Pitch::MOWN`] for why nothing may move it, and
    /// `wearing_the_grass_does_not_repaint_it` for what holds it there.
    ///
    /// Bands the mower left going away are untouched. There is no stripe on
    /// them to be deeper or shallower — they are the sheet as drawn, and the
    /// whole pair is written as a distance from it.
    fn rolled() -> [f32; Pitch::STRIPES] {
        /// How much deeper the deepest pass is rolled than the mean.
        const BITE: f32 = 0.26;

        let mut rolled = [1.0f32; Pitch::STRIPES];
        let mut total = 0.0;
        let mut passes = 0.0;
        for line in (1..Pitch::STRIPES).step_by(2) {
            rolled[line] = 1.0 + BITE * (Textures::hash(Vec2::new(line as f32, 17.0)) * 2.0 - 1.0);
            total += rolled[line];
            passes += 1.0;
        }
        for line in (1..Pitch::STRIPES).step_by(2) {
            rolled[line] *= passes / total;
        }
        rolled
    }

    /// The band between mow line `line` and the next one.
    ///
    /// Odd bands are the mower coming back: dimmed by `turned` as deeply as
    /// this pass was rolled, and mirrored — the same statement made twice, in
    /// the two places it can be seen from.
    fn mown(line: usize, turned: Vec3, rolled: f32) -> Pass {
        let back = line % 2 == 1;
        Pass {
            tint: Vec3::ONE + (turned - Vec3::ONE) * f32::from(back) * rolled,
            facing: if back { -1.0 } else { 1.0 },
            phase: Vec2::new(
                Textures::hash(Vec2::new(line as f32, 11.0)),
                Textures::hash(Vec2::new(line as f32, 29.0)),
            ),
        }
    }

    /// Ground no mower ever went over.
    const UNMOWN: Pass = Pass {
        tint: Vec3::ONE,
        facing: 1.0,
        phase: Vec2::ZERO,
    };
}

/// In pass coordinates X crosses the cut and Y runs along it.
/// Only the position on the pitch rotates for a lengthwise layout.
struct Mowing {
    span: Vec2,
    count: usize,
    lengthwise: bool,
    tile: f32,
    cell: f32,
}

impl Mowing {
    // Both neighbours calculate a shared edge from its index. Accumulating
    // widths instead would leave narrow gaps for non-integral passes.
    fn boundary(&self, index: usize) -> f32 {
        self.span.x * (index as f32 / self.count as f32 - 0.5)
    }

    fn lay(&self, pass: impl Fn(usize) -> Pass, ground: impl Fn(Vec2) -> Vec4) -> SurfaceMesh {
        let mut sward = Sward::default();
        for band in 0..self.count {
            let current = pass(band);
            let edges = [band.saturating_sub(1), (band + 1).min(self.count - 1)]
                .map(|next| (current.tint + pass(next).tint) * 0.5);
            sward.grid(self, band, current, Some(edges), &ground);
        }
        sward.build()
    }
}

/// Straight passes share a single mesh. RGB carries the cut and growth,
/// while the fourth component records intact cover in pitch coordinates.
#[derive(Default)]
struct Sward {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    /// Which mow stripe this vertex is in, as the multiplier on the sheet.
    tints: Vec<Vec3>,
    /// Growth before normalisation, plus cover independent of the colour mean.
    ground: Vec<Vec4>,
    indices: Vec<u32>,
}

impl Sward {
    /// Base resolution in metres. The desktop surface samples the smaller
    /// clumps more densely, while the apron stays on the coarse grid.
    const CELL: f32 = 0.5;

    /// Eighteen centimetres of blending on each side keeps the mowing boundary
    /// crisp while retaining a small transition between the roller passes.
    const FEATHER: f32 = 0.18;

    /// The playing surface, mown in [`Pitch::STRIPES`] bands.
    ///
    /// `tile` is how much ground one repeat of the blade sheet covers; the
    /// second stripe as a fraction of the first is [`Upkeep::mow`]'s to say,
    /// and at a poor enough ground it is no fraction at all.
    fn mow(upkeep: Upkeep, tile: f32, cell: f32) -> SurfaceMesh {
        let layout = Mowing {
            span: Vec2::new(Field::LENGTH, Field::WIDTH),
            count: Pitch::STRIPES,
            lengthwise: false,
            tile,
            cell,
        };
        let turned = upkeep.mow();
        let rolled = Pass::rolled();
        let (worn, rough) = (Wear::new(upkeep, 1.), upkeep.rough());
        layout.lay(
            |line| Pass::mown(line, turned, rolled[line]),
            |point| Self::ground(point, Vec2::ZERO, worn, rough),
        )
    }

    /// The grass beyond the touchlines: the same field with the mow left out
    /// of it.
    ///
    /// It gets the treatment for the same reason the pitch does and rather
    /// more urgently — it is a single flat quad three hundred metres across,
    /// which is as flat as anything in the scene can be, and half of every low
    /// shot is made of it. No stripes, because a mower does not go out here,
    /// and no wear, because nobody plays on it.
    ///
    /// Coarser than the playing surface by a factor of eight: there is nothing
    /// out here at the scale of a penalty spot to resolve, and this quad is
    /// eleven times the area of the pitch.
    fn rough(upkeep: Upkeep, size: Vec2, tile: f32) -> SurfaceMesh {
        let mut sward = Sward::default();
        let layout = Mowing {
            span: size,
            count: 1,
            lengthwise: false,
            tile,
            cell: Self::CELL * 8.,
        };
        let rough = upkeep.rough();
        sward.grid(&layout, 0, Pass::UNMOWN, None, |point| {
            Self::growth_tint(point, rough).extend(1.)
        });
        sward.build()
    }

    fn grid(
        &mut self,
        layout: &Mowing,
        band: usize,
        pass: Pass,
        edges: Option<[Vec3; 2]>,
        ground: impl Fn(Vec2) -> Vec4,
    ) {
        let from = layout.boundary(band);
        let to = layout.boundary(band + 1);
        let width = layout.span.x / layout.count as f32;
        let down =
            (width / layout.cell).ceil().max(1.) as usize + if edges.is_some() { 2 } else { 0 };
        let across = (layout.span.y / layout.cell).ceil().max(1.) as usize;
        let base = self.positions.len() as u32;
        for row in 0..=down {
            let (x, tint) = if row == 0 {
                (from, edges.map_or(pass.tint, |e| e[0]))
            } else if row == down {
                (to, edges.map_or(pass.tint, |e| e[1]))
            } else if edges.is_some() {
                let fraction = (row - 1) as f32 / (down - 2) as f32;
                (
                    from + Self::FEATHER + (to - from - 2. * Self::FEATHER) * fraction,
                    pass.tint,
                )
            } else {
                (from + width * row as f32 / down as f32, pass.tint)
            };
            for column in 0..=across {
                let along = layout.span.y * (column as f32 / across as f32 - 0.5);
                let local = Vec2::new(x, along);
                let point = if layout.lengthwise {
                    Vec2::new(along, -x)
                } else {
                    local
                };
                self.positions.push([point.x, 0.0, point.y]);
                self.normals.push([0.0, 1.0, 0.0]);
                self.uvs
                    .push(Self::grass_uv(local, pass, layout.tile).to_array());
                self.tints.push(tint);
                self.ground.push(ground(point));
            }
        }

        let stride = (across + 1) as u32;
        for row in 0..down as u32 {
            for column in 0..across as u32 {
                let corner = base + row * stride + column;
                self.indices.extend_from_slice(&[
                    corner,
                    corner + 1,
                    corner + stride,
                    corner + 1,
                    corner + stride + 1,
                    corner + stride,
                ]);
            }
        }
    }

    /// Offset repeats mainly along the cut. The lateral offset stays below
    /// two percent of one tile even where the two patch sizes reinforce.
    fn grass_uv(point: Vec2, pass: Pass, tile: f32) -> Vec2 {
        let across = 0.013 * Textures::grain(point / 2.71 + Vec2::new(13.7, 41.2))
            + 0.005 * Textures::grain(point / 0.91);
        let along = 0.19 * Textures::grain(point / 3.11 + Vec2::new(73.1, 9.4))
            + 0.034 * Textures::grain(point / 1.09 + Vec2::new(13.9, 6.7));
        let uv = point / tile + Vec2::new(across, along);
        Vec2::new(uv.x, pass.facing * uv.y) + pass.phase
    }

    fn ground(point: Vec2, offset: Vec2, wear: Wear, patchy: f32) -> Vec4 {
        // Only growth moves with the home style. The footfalls stay anchored
        // to the goal frame and the markings across every mowing pass.
        let cover = 1. - wear.at(point);
        let lean = Textures::grain(Self::rotated(point) * Vec2::new(0.94, 1.72));
        let clump = Textures::grain(point * 1.91 + Vec2::new(39.1, 21.3));
        let growth = Self::growth_tint(point + offset, patchy);
        (growth * (1.0 + 0.034 * lean + 0.021 * clump)).extend(cover)
    }

    fn rotated(point: Vec2) -> Vec2 {
        Vec2::new(
            0.82 * point.x + 0.57 * point.y,
            0.82 * point.y - 0.57 * point.x,
        )
    }

    fn growth_tint(point: Vec2, patchy: f32) -> Vec3 {
        let growth = Self::growth(point) * patchy;
        (1.0 + Self::unevenness(point) * patchy)
            * (Vec3::ONE + Vec3::new(0.16, 0.033, -0.085) * growth)
    }

    /// Irregular boundaries between drier, warmer grass and denser growth.
    /// The longer patches cross the passes independently of the blade UVs.
    fn growth(point: Vec2) -> f32 {
        let drift = Textures::grain(point / 3.2 + Vec2::new(7.7, 43.1));
        let patch = point + Vec2::new(1.6, -1.2) * drift;
        0.67 * Textures::grain(patch / 5.7 + Vec2::new(53.2, 19.6))
            + 0.33 * Textures::grain(patch / 2.3 + Vec2::new(18.9, 41.3))
    }

    fn unevenness(point: Vec2) -> f32 {
        let rotated = Self::rotated(point);
        0.021 * Textures::grain(point / 10.4 + Vec2::new(37.1, 12.5))
            + 0.043 * Textures::grain(point / 4.7)
            + 0.025 * Textures::grain(rotated / 2.9 + Vec2::new(7.7, 43.1))
            + 0.018 * Textures::grain(point / 1.6 + Vec2::new(31.4, 17.2))
            + 0.008 * Textures::grain(point / 0.8 + Vec2::new(67.2, 5.8))
    }

    /// Normalise growth before applying the mowing tint. Coverage is a
    /// physical fraction, so neither the mean nor the roller affects it.
    fn build(self) -> SurfaceMesh {
        let mut mean = Vec3::ZERO;
        for ground in &self.ground {
            mean += ground.truncate();
        }
        mean /= self.ground.len().max(1) as f32;
        let gain = Vec3::new(1.0 / mean.x, 1.0 / mean.y, 1.0 / mean.z);

        let colours: Vec<[f32; 4]> = self
            .tints
            .iter()
            .zip(&self.ground)
            .map(|(tint, ground)| {
                let colour = *tint * ground.truncate() * gain;
                colour.extend(ground.w).to_array()
            })
            .collect();

        // Derive the frame from the pass UVs. Our procedural relief encodes
        // increasing V in green, so retain that sign when passes are mirrored.
        let mut axes = vec![Vec3::ZERO; self.positions.len()];
        let mut signs = vec![0.0; self.positions.len()];
        for triangle in self.indices.as_chunks::<3>().0 {
            let [a, b, c] = [
                triangle[0] as usize,
                triangle[1] as usize,
                triangle[2] as usize,
            ];
            let ab = Vec3::from(self.positions[b]) - Vec3::from(self.positions[a]);
            let ac = Vec3::from(self.positions[c]) - Vec3::from(self.positions[a]);
            let uv_ab = Vec2::from(self.uvs[b]) - Vec2::from(self.uvs[a]);
            let uv_ac = Vec2::from(self.uvs[c]) - Vec2::from(self.uvs[a]);
            let determinant = uv_ab.perp_dot(uv_ac);
            let axis = (ab * uv_ac.y - ac * uv_ab.y) / determinant;
            for index in [a, b, c] {
                axes[index] += axis;
                signs[index] = determinant.signum();
            }
        }
        let tangents: Vec<[f32; 4]> = axes
            .into_iter()
            .zip(signs)
            .map(|(axis, sign)| axis.normalize().extend(sign).to_array())
            .collect();

        SurfaceMesh {
            positions: self.positions,
            normals: self.normals,
            tangents,
            uv: self.uvs,
            colors: colours,
            indices: Some(Elements::new(self.indices)),
            ..Default::default()
        }
    }
}

/// The stadium: turf, painted markings, both goals and the ground around them.
pub struct Pitch;

impl Pitch {
    /// Mowing stripes. An odd count keeps the two halves mirror-imaged.
    const STRIPES: usize = 15;
    const LINE_WIDTH: f32 = 0.14;
    const LINE_HEIGHT: f32 = 0.012;

    /// Sunlight and the contact patches share the same projection.
    pub const SUN: Vec3 = SUN_DIRECTION;

    /// **How much ground there is outside the playing surface**, in metres:
    /// across the touchlines, and behind the goal lines. The advertising
    /// hoardings stand at the end of it and the banks of seating begin
    /// [`Self::SIDE_SETBACK`] beyond them, so this pair and that one are the
    /// whole run-off — everything between the paint and the first thing a
    /// camera can walk into.
    ///
    /// Read by `ChangeoverShot`, which puts a lens on the grass a few metres
    /// behind a man and has to know where the ground stops.
    pub const SIDE_MARGIN: f32 = 3.4;
    pub const END_MARGIN: f32 = 4.6;

    /// **How far behind the hoardings the front row of seating stands**, in
    /// metres: down a touchline, and behind a goal.
    ///
    /// On top of the margins above, so the apron is 7.4 m of ground from the
    /// touchline to the first step and 7.0 m from the goal line to it. More
    /// down the sides than behind the goals, which is where the room actually
    /// goes at a real ground: the benches, the technical areas, the fourth
    /// official and the photographers are all on a touchline and none of them
    /// is behind a goal.
    ///
    /// **The side figure is also what uncovers the near touchline**, and that
    /// is the reason it moved — 2.1 m put the front row 5.5 m off the paint.
    /// The gantry is only 18 m up (`TvCamera::HEIGHT`), so a bank too short
    /// for [`Bank::cull`] to take out is still tall enough to stand between
    /// the lens and the play: its crest cuts across the picture and the strip
    /// of pitch behind it is not in shot at all. Moving the bank back carries
    /// its crest toward the lens without raising it, so the sightline that
    /// grazes that crest comes down on the turf sooner, and about 2.4 m of
    /// pitch comes back for every metre spent here.
    ///
    /// The ceiling is [`Self::TREAD`]'s: the back row of a great ground's
    /// touchline bank has to finish short of the broadcast gantry, and every
    /// metre here is a metre off that clearance.
    pub(crate) const SIDE_SETBACK: f32 = 4.0;
    pub(crate) const END_SETBACK: f32 = 2.4;

    /// **Depth of one row of terracing**, front to back.
    ///
    /// 0.95 m, which is a real row of seats — the number is set by where a
    /// person's knees go, and every ground in the world lands between 0.80 and
    /// 0.95. It was 1.25 while the banks were low and depth was free; it is
    /// not free now. A bank's depth is what stands between the back row and
    /// the broadcast gantry, which is parked at `HALF_WIDTH + SETBACK` — 82 m
    /// from the centre spot — and a rake that runs past it puts the lens
    /// inside the terracing.
    ///
    /// At 0.95 the tallest touchline bank finishes at 74 m and clears it —
    /// 72 before [`Self::SIDE_SETBACK`] took two metres of that clearance to
    /// get the near bank off the pitch.
    pub(crate) const TREAD: f32 = 0.95;

    /// **How thick a step's slab is**, as a multiple of the riser.
    ///
    /// Comfortably over one, so each step overlaps the one below it and the
    /// flight comes out as a solid bank rather than as a stack of shelves with
    /// daylight between them.
    pub(crate) const SLAB: f32 = 1.9;

    /// Diffuse texture colours before lighting. Rolling the blades away from
    /// the viewer darkens them slightly and cools the shade of green.
    pub(crate) const MOWN: Color = Color::srgb(0.140, 0.210, 0.145);
    const AGAINST: Color = Color::srgb(0.116, 0.183, 0.130);

    /// How much pitch one tile of [`Textures::turf`] covers, in metres.
    ///
    /// Two, which against that texture's 1024 texels is 512 to the metre. Any
    /// larger and the blades go soft before the camera is down on the deck
    /// (`CameraFlight::HEIGHT` lets it to 0.6 m); any smaller and the tile
    /// repeats often enough that the eye can start hunting for the period.
    const TURF_TILE: f32 = 2.0;

    fn markings() -> SurfaceMesh {
        let mut lines = LineMesh::new(Self::LINE_HEIGHT, Self::LINE_WIDTH);

        lines.rectangle(Vec2::ZERO, Vec2::new(Field::LENGTH, Field::WIDTH));
        lines.segment(
            Vec2::new(0.0, -Field::HALF_WIDTH),
            Vec2::new(0.0, Field::HALF_WIDTH),
        );
        lines.circle(Vec2::ZERO, Field::CENTRE_CIRCLE_RADIUS);
        lines.spot(Vec2::ZERO, 0.16);

        for side in [-1.0f32, 1.0] {
            let goal_line = side * Field::HALF_LENGTH;

            // Both boxes share the painted goal line. Blending it again
            // would brighten the part between the corners of each box.
            for (depth, width) in [
                (Field::PENALTY_AREA_DEPTH, Field::PENALTY_AREA_WIDTH),
                (Field::GOAL_AREA_DEPTH, Field::GOAL_AREA_WIDTH),
            ] {
                let front = goal_line - side * depth;
                let half = width * 0.5;
                lines.segment(Vec2::new(goal_line, -half), Vec2::new(front, -half));
                lines.segment(Vec2::new(front, -half), Vec2::new(front, half));
                lines.segment(Vec2::new(front, half), Vec2::new(goal_line, half));
            }

            let spot = Vec2::new(goal_line - side * Field::PENALTY_SPOT_DISTANCE, 0.0);
            lines.spot(spot, 0.16);

            // The penalty arc is the part of a 9.15 m circle around the spot
            // that falls outside the box.
            let reach = Field::PENALTY_AREA_DEPTH - Field::PENALTY_SPOT_DISTANCE;
            let half_sweep = (reach / Field::CENTRE_CIRCLE_RADIUS)
                .clamp(-1.0, 1.0)
                .acos();
            let facing = if side > 0.0 { PI } else { 0.0 };
            lines.arc(
                spot,
                Field::CENTRE_CIRCLE_RADIUS,
                facing - half_sweep,
                facing + half_sweep,
            );

            // Corner arcs sweep the quarter circle that faces into the pitch:
            // from the goal line round to the touchline.
            for touchline in [-1.0f32, 1.0] {
                let corner = Vec2::new(goal_line, touchline * Field::HALF_WIDTH);
                let from = -touchline * FRAC_PI_2;
                let to = if side > 0.0 { -touchline * PI } else { 0.0 };
                lines.arc(corner, Field::CORNER_ARC_RADIUS, from, to);
            }
        }

        lines.build()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::art::textures::Turf;
    use crate::render::texture::Texture;

    /// Reads the vertex colours back off a built sward.
    fn colours(mesh: &SurfaceMesh) -> Vec<Vec3> {
        assert!(!mesh.colors.is_empty());
        mesh.colors
            .iter()
            .map(|colour| Vec3::new(colour[0], colour[1], colour[2]))
            .collect()
    }

    fn turned() -> Vec3 {
        let mown = LinearRgba::from(Pitch::MOWN);
        let against = LinearRgba::from(Pitch::AGAINST);
        Vec3::new(
            against.red / mown.red,
            against.green / mown.green,
            against.blue / mown.blue,
        )
    }

    /// A rendered colour's hue in degrees and saturation 0..1, from an sRGB
    /// albedo. Both are read off the CONSTANT here rather than off a frame,
    /// which is fine for the two things the ladder tests ask of them — that
    /// the walk goes the right way and that it goes there evenly. Where it
    /// actually lands on screen is a question for a rendered frame and the
    /// note on [`Upkeep::TIRED`] says so.
    fn hue_and_saturation(colour: Color) -> (f32, f32) {
        let rgb = colour;
        let (red, green, blue) = (rgb.red, rgb.green, rgb.blue);
        let high = red.max(green).max(blue);
        let low = red.min(green).min(blue);
        let span = high - low;
        let hue = if span <= f32::EPSILON {
            0.0
        } else if high == red {
            60.0 * (((green - blue) / span) % 6.0)
        } else if high == green {
            60.0 * ((blue - red) / span + 2.0)
        } else {
            60.0 * ((red - green) / span + 4.0)
        };
        (hue, if high <= 0.0 { 0.0 } else { span / high })
    }

    /// The contract the whole field rests on, and the same one
    /// [`Textures::turf`] holds for the sheet: wear and unevenness say where
    /// the grass is different, NOT what colour the grass is.
    ///
    /// `Pitch::MOWN` is calibrated against broadcast footage and the note on
    /// it records what a third off the albedo did to the picture. Anything in
    /// here that moved the average would be re-grading the pitch by the back
    /// door — and would do it silently, because the pitch would still look
    /// like a pitch.
    #[test]
    fn wearing_the_grass_does_not_repaint_it() {
        // Both ends of the ladder, because the poor one is where this could
        // now go wrong: it wears two and a half times as hard and its sward is
        // twice as rough, and if either leaked into the average then the way
        // to a browner pitch would be to neglect it TWICE — once through the
        // colour, which is deliberate, and once by the back door, which is
        // exactly what this forbids.
        for kept in [1.0, 0.5, 0.0] {
            let upkeep = Upkeep::at(kept);
            let turned = upkeep.mow();
            let mesh = Sward::mow(upkeep, Pitch::TURF_TILE, Sward::CELL);
            let colours = colours(&mesh);

            let mut worn = Vec3::ZERO;
            for colour in &colours {
                worn += *colour;
            }
            worn /= colours.len() as f32;

            // What the same mow comes to with a perfectly even sward under it:
            // every vertex is either the sheet as drawn or the sheet turned,
            // and the bands are equal in area, so the average is decided by
            // the stripe count alone.
            let bands = Pitch::STRIPES as f32;
            let against = (Pitch::STRIPES / 2) as f32;
            let flat = (Vec3::ONE * (bands - against) + turned * against) / bands;

            for channel in 0..3 {
                assert!(
                    (worn[channel] - flat[channel]).abs() < 0.004,
                    "at {kept} kept, channel {channel} averaged {} against a \
                     flat sward's {}",
                    worn[channel],
                    flat[channel]
                );
            }
        }
    }

    /// **The pitch that took an evening and five rejected greens to place is
    /// still exactly that pitch.**
    ///
    /// Everything [`Upkeep`] does is written as a distance travelled from
    /// `Pitch::MOWN` and its pair, so a great ground has to come out bit for
    /// bit where it came out before the ladder existed. This is the test that
    /// says so, and it is the whole licence for grading a calibrated colour at
    /// all: get it wrong and the top of the game's grounds quietly drift off a
    /// number that was set by eye against rendered frames and cannot be
    /// recovered from the source.
    #[test]
    fn a_great_ground_is_the_pitch_that_was_calibrated() {
        let great = Upkeep::at(1.0);

        let sward = great.sward();
        let mown = Pitch::MOWN;
        assert_eq!(
            (sward.red, sward.green, sward.blue),
            (mown.red, mown.green, mown.blue),
            "a great ground is drawn in a green that is not Pitch::MOWN"
        );

        // …and the stripe is the one derived from the calibrated pair, to the
        // precision two routes through sRGB can agree to.
        let mow = great.mow();
        let turned = turned();
        for channel in 0..3 {
            assert!(
                (mow[channel] - turned[channel]).abs() < 1e-5,
                "channel {channel} mows at {} against the calibrated {}",
                mow[channel],
                turned[channel]
            );
        }

        assert_eq!(great.worn(), 1.0, "a great ground wears no harder");
        assert_eq!(great.rough(), 1.0, "a great ground is no rougher");
        assert_eq!(great.lit(), 1.0, "a great ground keeps its floodlights");
    }

    /// …and the other end of the same ladder is a visibly worse pitch, in
    /// every one of the four ways it is supposed to be worse.
    ///
    /// Four assertions rather than one because any single one of them alone
    /// reads as a bug rather than as a poor ground: a duller green with crisp
    /// stripes still on it is a colour mistake, and full stripes over bare
    /// earth is a texture mistake. It is the four together that read as a
    /// pitch nobody looks after.
    #[test]
    fn a_park_pitch_is_a_poorer_pitch() {
        let (great, park) = (Upkeep::at(1.0), Upkeep::at(0.0));

        // 1. The green. Paler, yellower and much less saturated — and NOT
        //    darker, which is the way it would be easy to take it and the way
        //    dying grass does not go.
        let (top_hue, top_saturation) = hue_and_saturation(great.sward());
        let (low_hue, low_saturation) = hue_and_saturation(park.sward());
        assert!(
            low_saturation < top_saturation * 0.75,
            "a park pitch is barely less saturated: {low_saturation} against {top_saturation}"
        );
        assert!(
            low_hue < top_hue - 15.0,
            "a park pitch has not turned toward yellow: {low_hue}° against {top_hue}°"
        );
        let value = |colour: Color| colour.green;
        assert!(
            value(park.sward()) >= value(great.sward()),
            "a park pitch has been made darker rather than drier"
        );

        // 2. The mow. Gone entirely — a rotary mower leaves no stripe, and a
        //    multiplier of one is a band you cannot see.
        let mow = park.mow();
        for channel in 0..3 {
            assert!(
                (mow[channel] - 1.0).abs() < 1e-5,
                "a park pitch is still striped on channel {channel}: {}",
                mow[channel]
            );
        }

        // 3. The wear, and 4. the sward. Both harder than a great ground's.
        assert!(
            park.worn() > great.worn() * 2.0,
            "a park pitch's goalmouth wears no harder: {}",
            park.worn()
        );
        assert!(
            park.rough() > great.rough() * 1.5,
            "a park pitch's sward is no rougher: {}",
            park.rough()
        );

        // And the paint has stopped being white.
        assert!(
            park.paint().red < great.paint().red - 0.1,
            "a park pitch is marked in the same fresh white"
        );
    }

    /// The ladder is a ladder: every rung between the two ends is between the
    /// two ends, and the walk never doubles back.
    ///
    /// Worth pinning because the green is interpolated in sRGB and the mow is
    /// derived through two conversions on top of that — plenty of room for a
    /// mid-table club to come out greener than a great one, and nothing on
    /// screen would say so except that ground looking odd once.
    #[test]
    fn the_ladder_runs_one_way() {
        let mut previous: Option<(f32, f32, f32)> = None;
        for step in 0..=10 {
            let upkeep = Upkeep::at(step as f32 / 10.0);
            let (_, saturation) = hue_and_saturation(upkeep.sward());
            let stripe = 1.0 - upkeep.mow().y;
            let here = (saturation, stripe, upkeep.worn());

            if let Some(before) = previous {
                assert!(
                    here.0 >= before.0 - 1e-6,
                    "green went backwards at step {step}: {here:?} after {before:?}"
                );
                assert!(
                    here.1 >= before.1 - 1e-6,
                    "the mow went backwards at step {step}: {here:?} after {before:?}"
                );
                assert!(
                    here.2 <= before.2 + 1e-6,
                    "the wear went backwards at step {step}: {here:?} after {before:?}"
                );
            }
            previous = Some(here);
        }
    }

    #[test]
    fn a_played_pitch_is_worn_where_it_is_played_on() {
        let wear = Wear::new(Upkeep::at(0.), 1.);
        let goalmouth = wear.at(Vec2::new(Field::HALF_LENGTH - 1.5, -0.5));
        let spot = wear.at(Vec2::new(
            Field::HALF_LENGTH - Field::PENALTY_SPOT_DISTANCE,
            0.0,
        ));
        let centre = wear.at(Vec2::ZERO);
        let corner = wear.at(Vec2::new(Field::HALF_LENGTH - 1.0, Field::HALF_WIDTH - 1.0));

        assert!(goalmouth > 0.9, "the goalmouth goes bare: {goalmouth}");
        assert!(spot > 0.2, "the penalty spot is stood on: {spot}");
        assert!(centre > 0.2, "every kickoff is here: {centre}");
        assert_eq!(corner, 0.);
    }

    #[test]
    fn grass_sampling_breaks_the_tile_repeat_without_folding() {
        let tile = Pitch::TURF_TILE;
        let mut displacement = 0.0;
        let mut count = 0;
        for line in 0..2 {
            let pass = Pass::mown(line, turned(), 1.0);
            for x in -52..53 {
                for z in -34..35 {
                    let point = Vec2::new(x as f32, z as f32);
                    let uv = Sward::grass_uv(point, pass, tile);
                    let dx = Sward::grass_uv(point + Vec2::X * 0.1, pass, tile) - uv;
                    let dz = Sward::grass_uv(point + Vec2::Y * 0.1, pass, tile) - uv;
                    assert!(dx.perp_dot(dz) * pass.facing > 0.0, "folded UVs at {point}");
                    let lateral = uv.x - pass.phase.x - point.x / tile;
                    assert!(lateral.abs() < 0.0181 && dz.x.abs() < 0.0033);
                    assert!(dz.y * pass.facing > 0.018);
                    let repeat = Sward::grass_uv(point + Vec2::X * tile, pass, tile) - uv;
                    displacement += (repeat - Vec2::X).length();
                    count += 1;
                }
            }
        }
        assert!(
            displacement / count as f32 > 0.05,
            "the tile still repeats in place"
        );
    }

    /// **A stripe is the same grass turned round, not a second green.**
    ///
    /// The tint is the part that was always here and the part that, on its
    /// own, is a band painted onto a carpet: baked into a vertex, it is the
    /// darker of the two from every seat in the ground. The other two halves
    /// of [`Pass`] are what make it grass — a mirrored sheet and a mirrored
    /// tangent frame, so the renderer works the contrast out per pixel off the
    /// relief and the mow answers to where the camera and the light are.
    ///
    /// Held here because both are invisible in the source of the mesh: they
    /// are a sign on one float of a vertex attribute, and getting either
    /// backwards is a pitch that still looks like a pitch.
    #[test]
    fn a_stripe_is_the_same_grass_turned_round() {
        // The pair itself, band by band: a stripe alternates, and both halves
        // of it alternate together.
        let rolled = Pass::rolled();
        let mut stripes = Vec3::ZERO;
        let mut passes = 0.0;
        for (line, &roll) in rolled.iter().enumerate() {
            let pass = Pass::mown(line, turned(), roll);
            let back = line % 2 == 1;
            assert_eq!(
                pass.facing,
                if back { -1.0 } else { 1.0 },
                "band {line} is lying the wrong way"
            );
            if !back {
                assert_eq!(
                    pass.tint,
                    Vec3::ONE,
                    "band {line} is not the sheet as drawn"
                );
                continue;
            }
            // Deeper or shallower than the mean, but always a stripe and
            // always in the same direction — a pass rolled the wrong way would
            // be a band LIGHTER than the grass it was cut from.
            for channel in 0..3 {
                assert!(
                    pass.tint[channel] < 1.0,
                    "band {line} is not a stripe on channel {channel}"
                );
            }
            stripes += pass.tint;
            passes += 1.0;
        }

        // …and however deep each one came out, the pair averages to the one
        // that was calibrated. This is the same contract
        // `wearing_the_grass_does_not_repaint_it` holds the mesh to, stated
        // where it is decided rather than where it shows up.
        let mean = stripes / passes;
        for channel in 0..3 {
            assert!(
                (mean[channel] - turned()[channel]).abs() < 1e-5,
                "the mow averages {} on channel {channel} against the calibrated {}",
                mean[channel],
                turned()[channel]
            );
        }

        // …and no two bands start at the same place in the sheet, which is
        // what stops the two-metre tile printing down the pitch in lockstep.
        for line in 0..Pitch::STRIPES {
            for other in (line + 1)..Pitch::STRIPES {
                let apart = Pass::mown(line, Vec3::ONE, 1.0).phase
                    - Pass::mown(other, Vec3::ONE, 1.0).phase;
                assert!(
                    apart.length() > 0.02,
                    "bands {line} and {other} start on the same texel"
                );
            }
        }

        let mesh = Sward::mow(Upkeep::at(1.0), Pitch::TURF_TILE, Sward::CELL);
        let positions = &mesh.positions;
        let uvs = &mesh.uv;
        let tangents = &mesh.tangents;
        // Then on the mesh: every step along the mow has to move through the
        // sheet the way that vertex's own tangent frame says it does. Read off
        // neighbours within the row so the step never crosses a pass boundary.
        let mut lying = [0usize; 2];
        for index in 1..positions.len() {
            let reach = positions[index][2] - positions[index - 1][2];
            if reach <= 0.0 {
                continue;
            }
            let facing = -tangents[index][3];
            let slope = uvs[index][1] - uvs[index - 1][1];
            assert_eq!(
                slope.signum(),
                facing,
                "the sheet is not mirrored with the tangent frame at x={}",
                positions[index][0]
            );
            lying[usize::from(facing < 0.0)] += 1;
        }

        // And the ground is mown both ways in equal measure — an odd band
        // count puts one more pass one way than the other, and nothing more.
        let apart = lying[0].abs_diff(lying[1]) as f32 / lying[0].max(lying[1]) as f32;
        assert!(
            apart < 2.0 / Pitch::STRIPES as f32,
            "the mow is lopsided: {lying:?}"
        );
    }

    /// **The whole surface from overhead**, as near to what the GPU lays down
    /// as a test can get: the blade sheet sampled through each vertex's own
    /// UVs, lit through the relief with the same tangent frame and the same
    /// sun, and multiplied by its own colour.
    ///
    /// The mow is the one thing on this pitch that cannot be judged from a
    /// texture dump. [`Textures::turf`] draws one tile, and every complaint
    /// that ever got the word "carpet" attached to this surface was about how
    /// that tile is LAID — the one grain running
    /// under all of them, the two-metre lattice printed fifty times down the
    /// ground in lockstep. None of that is in the tile and all of it is here.
    ///
    /// ```text
    /// MATCH_PITCH_DUMP=<dir> cargo test --release --lib dump_mow -- --ignored --nocapture
    /// ```
    ///
    /// Writes `pitch.rgba`, the whole playing surface, where the transitions and
    /// the wear are what there is to look at; and `mow.rgba`, a window a few
    /// metres across straddling one line at one texel to the pixel, which is
    /// the only scale the grain reversal is visible at.
    ///
    /// Both are sampled off the level of the mip chain where a texel is about
    /// a pixel. Anything coarser is the chain resolving to the mean and
    /// anything finer is aliasing, and either one answers a question about the
    /// sampler rather than about the mow.
    #[test]
    #[ignore = "writes files; run by hand when the mow changes"]
    fn dump_mow() {
        let Ok(directory) = var("MATCH_PITCH_DUMP") else {
            panic!("set MATCH_PITCH_DUMP to a directory");
        };
        let directory = Path::new(&directory);

        let upkeep = Upkeep::at(1.0);
        let grass = Textures::grass(upkeep.sward());
        let mesh = Sward::mow(upkeep, Pitch::TURF_TILE, Sward::CELL);

        for (name, from, to, width, level) in [
            (
                "pitch",
                Vec2::new(-Field::HALF_LENGTH, -Field::HALF_WIDTH),
                Vec2::new(Field::HALF_LENGTH, Field::HALF_WIDTH),
                1680u32,
                5u32,
            ),
            (
                "mow",
                Vec2::new(-47.2, -1.2),
                Vec2::new(-43.6, 1.2),
                1680,
                0,
            ),
        ] {
            let (across, down, pixels, _) = overhead(&mesh, &grass, from, to, width, level);
            write(directory.join(format!("{name}.rgba")), &pixels).expect("wrote it");
            println!(
                "{across}x{down} at {}",
                directory.join(format!("{name}.rgba")).display()
            );
        }
    }

    /// One texel of a packed mip chain, wrapped.
    fn texel(image: &Texture, level: u32, uv: Vec2) -> Vec3 {
        let (mip, data) = image.levels().nth(level as usize).unwrap();
        let size = mip.width;
        let wrap =
            |value: f32| (((value * size as f32).floor() as i64).rem_euclid(size as i64)) as u32;
        let at = ((wrap(uv.y) * size + wrap(uv.x)) * 4) as usize;
        Vec3::new(
            data[at] as f32 / 255.0,
            data[at + 1] as f32 / 255.0,
            data[at + 2] as f32 / 255.0,
        )
    }

    /// The sward seen from straight up, rasterised a triangle at a time.
    ///
    /// Not a renderer and not trying to be one — no tonemapper, no ambient
    /// from the camera, no perspective. What it does carry is everything the
    /// mow is made of: the sheet through the mesh's own UVs, the relief
    /// through the mesh's own tangent frame, [`Pitch::SUN`], and the vertex
    /// colours. Which is enough to see whether a stripe is a lit thing or a
    /// painted one.
    pub(super) fn overhead(
        mesh: &SurfaceMesh,
        grass: &Turf,
        from: Vec2,
        to: Vec2,
        width: u32,
        level: u32,
    ) -> (u32, u32, Vec<u8>, Vec<u8>) {
        let span = to - from;
        let height = (width as f32 * span.y / span.x).round() as u32;
        let albedo = &grass.albedo;
        let relief = &grass.relief;
        let sun = -Pitch::SUN.normalize();

        let positions = &mesh.positions;
        let uvs = &mesh.uv;
        let tangents = &mesh.tangents;
        let tints = colours(mesh);
        let indices = mesh.indices.as_ref().expect("sward indices").to_vec();

        let mut pixels = vec![0u8; (width * height * 4) as usize];
        let mut cover = vec![0u8; (width * height) as usize];
        let to_pixel = |point: Vec2| {
            Vec2::new(
                (point.x - from.x) / span.x * width as f32,
                (point.y - from.y) / span.y * height as f32,
            )
        };

        for triangle in indices.as_chunks::<3>().0 {
            let corner: Vec<usize> = triangle.iter().map(|index| *index as usize).collect();
            let plan: Vec<Vec2> = corner
                .iter()
                .map(|index| to_pixel(Vec2::new(positions[*index][0], positions[*index][2])))
                .collect();
            let low = plan[0].min(plan[1]).min(plan[2]);
            let high = plan[0].max(plan[1]).max(plan[2]);
            if high.x < 0.0 || high.y < 0.0 || low.x > width as f32 || low.y > height as f32 {
                continue;
            }
            let edge = |a: Vec2, b: Vec2, point: Vec2| {
                (b.x - a.x) * (point.y - a.y) - (b.y - a.y) * (point.x - a.x)
            };
            let area = edge(plan[0], plan[1], plan[2]);
            if area.abs() < 1e-6 {
                continue;
            }

            for row in (low.y.floor().max(0.0) as u32)..=(high.y.ceil() as u32).min(height - 1) {
                for column in
                    (low.x.floor().max(0.0) as u32)..=(high.x.ceil() as u32).min(width - 1)
                {
                    let point = Vec2::new(column as f32 + 0.5, row as f32 + 0.5);
                    let weight = Vec3::new(
                        edge(plan[1], plan[2], point) / area,
                        edge(plan[2], plan[0], point) / area,
                        edge(plan[0], plan[1], point) / area,
                    );
                    if weight.min_element() < 0.0 {
                        continue;
                    }

                    let mut uv = Vec2::ZERO;
                    let mut tint = Vec3::ZERO;
                    let mut fraction = 0.;
                    let mut tangent = Vec3::ZERO;
                    let mut handed = 0.0f32;
                    for (slot, index) in corner.iter().enumerate() {
                        uv += Vec2::new(uvs[*index][0], uvs[*index][1]) * weight[slot];
                        tint += tints[*index] * weight[slot];
                        fraction += mesh.colors[*index][3] * weight[slot];
                        tangent += Vec3::from_slice(&tangents[*index][..3]) * weight[slot];
                        handed += tangents[*index][3] * weight[slot];
                    }

                    // Use the generated frame, including the bend in the UV grid.
                    let packed = texel(relief, level, uv) * 2.0 - Vec3::ONE;
                    let tangent = tangent.normalize_or(Vec3::X);
                    let bitangent = Vec3::Y.cross(tangent) * handed.signum();
                    let normal = (tangent * packed.x + bitangent * packed.y + Vec3::Y * packed.z)
                        .normalize_or(Vec3::Y);
                    let lit = 0.55 + 0.45 * normal.dot(sun).max(0.0);

                    let sheet = texel(albedo, level, uv);
                    // sRGB in, sRGB out, with the tint and the light applied
                    // in between where the shader applies them.
                    let linear = Vec3::new(sheet.x.powf(2.2), sheet.y.powf(2.2), sheet.z.powf(2.2))
                        * tint
                        * lit;
                    let at = ((row * width + column) * 4) as usize;
                    for channel in 0..3 {
                        pixels[at + channel] =
                            (linear[channel].clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0) as u8;
                    }
                    pixels[at + 3] = 255;
                    cover[at / 4] = (fraction * 255.).round() as u8;
                }
            }
        }
        (width, height, pixels, cover)
    }

    /// **At a ground that is mown, the mow is the loudest thing on the
    /// surface.** Unevenness that approached the stripe's own contrast would
    /// stop reading as ground and start reading as a second, wrong set of
    /// stripes.
    ///
    /// Stated at a GREAT ground, which is where it is a claim about anything:
    /// further down the ladder there is progressively less mow to shout over
    /// and eventually none at all, and the patchiness left behind is then the
    /// whole picture — which is the point of it and not a violation of this.
    /// What that end owes instead is a ceiling of its own, which is the second
    /// half below.
    #[test]
    fn the_sward_never_shouts_over_the_mow() {
        let stripe = 1.0 - turned().y;
        let mut worst = 0.0f32;
        // Every half metre of the playing surface, which is where the field is
        // sampled in earnest.
        let mut x = -Field::HALF_LENGTH;
        while x <= Field::HALF_LENGTH {
            let mut z = -Field::HALF_WIDTH;
            while z <= Field::HALF_WIDTH {
                worst = worst.max(Sward::unevenness(Vec2::new(x, z)).abs());
                z += 0.5;
            }
            x += 0.5;
        }
        assert!(
            worst * Upkeep::at(1.0).rough() < stripe * 0.5,
            "unevenness reached {worst} against a mow of {stripe}"
        );

        // …and a park pitch, which has no mow left, is held between two bars
        // instead. It has to be plainly rougher than a kept one — half a
        // stripe's worth at least, or the whole bottom of the ladder is a
        // colour change with nothing under it — and it must never reach a
        // whole stripe, which is where the eye stops reading ground and starts
        // reading camouflage.
        let patchy = worst * Upkeep::at(0.0).rough();
        assert!(
            patchy < stripe,
            "a park pitch is blotchier than a great one is striped: \
             {patchy} against {stripe}"
        );
        assert!(
            patchy > stripe * 0.5,
            "a park pitch is barely rougher than a kept one: {patchy} against {stripe}"
        );
    }
}
