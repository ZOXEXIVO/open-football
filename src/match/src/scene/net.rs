//! Each goal has four stitched faces. Their resting positions and texture
//! coordinates are fixed at construction. The recorded ball supplies the
//! depth of the pocket and the timing of the disturbance.

use crate::art::textures::Textures;
use crate::players::actors::Actors;
use crate::render::mesh::{Indices, Mesh as PanelMesh};
use crate::scene::field::Field;
use crate::scene::football::Football;
use glam::{Mat4, Quat, UVec2, Vec2, Vec3};
use std::f32::consts::FRAC_PI_2;
use std::mem;

mod fabric;
pub(crate) mod goals;
mod motion;

use fabric::Fabric;
use motion::Motion;

/// One face of the continuous net.
///
/// The panel is a trapezoid in its own frame: `across` spans it, `up` runs
/// from its bottom edge, and the up-extent may differ at the two ends — which
/// is what lets the side netting drop from the crossbar to the back bar
/// rather than standing as a rectangle. `normal` points out of the goal,
/// which is the way the ball pushes.
pub struct NetPanel {
    /// Undisturbed vertex positions, relative to the entity's translation.
    /// The mesh is rewritten from these every frame rather than accumulated,
    /// so a paused or seeked replay cannot leave the net permanently dented.
    rest: Vec<Vec3>,
    /// Unstretched coordinates in the physical grid, from -1 to 1
    /// across the panel and from 0 to 1 from bottom to top.
    param: Vec<Vec2>,
    /// World-space frame. `origin` is the mid-point of the panel's bottom
    /// edge — the entity's translation, so `rest` is relative to it.
    origin: Vec3,
    across: Vec3,
    up: Vec3,
    normal: Vec3,
    half_across: f32,
    /// Up-extent at the `across = -half` and `across = +half` ends.
    edge_near: f32,
    edge_far: f32,
    trim: Vec<(usize, Vec3)>,
    positions: Vec<[f32; 3]>,
}

#[derive(Clone, Copy, PartialEq)]
struct Contact {
    centre: Vec3,
    point: Vec3,
    normal: Vec3,
    depth: f32,
    plane: f32,
}

impl NetPanel {
    /// Slack fades out along the frame and stitched edges. Bow the walls
    /// outward, dip the roof inward, and let the horizontal cords droop.
    fn drape(normal: Vec3, u: f32, v: f32) -> Vec3 {
        let free = (1.0 - u * u) * (4.0 * v * (1.0 - v));
        if normal.y > 0.0 {
            normal * (-0.085 * free)
        } else {
            let bow = if normal.z == 0.0 { 0.065 } else { 0.028 };
            (normal * bow - Vec3::Y * 0.055) * free
        }
    }

    /// Up-extent at `u`, which runs -1..1 across the panel.
    #[inline]
    fn edge_at(&self, u: f32) -> f32 {
        let t = (u * 0.5 + 0.5).clamp(0.0, 1.0);
        self.edge_near + (self.edge_far - self.edge_near) * t
    }

    /// Extra points near the binding let the weave turn around a low
    /// ball without drawing a long triangle from the anchor through it.
    fn division(index: u32, steps: u32) -> f32 {
        if index == 0 || index == steps {
            return index as f32 / steps as f32;
        }
        let span = (steps - 2) as f32;
        (index as f32 - 0.75) / (span + 0.5)
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "the panel frame, trapezoid dimensions and grid describe a single face"
    )]
    fn build(
        origin: Vec3,
        across: Vec3,
        up: Vec3,
        normal: Vec3,
        half_across: f32,
        edge_near: f32,
        edge_far: f32,
        steps: UVec2,
    ) -> (Self, PanelMesh) {
        let (nx, ny) = (steps.x.max(1), steps.y.max(1));
        let capacity = ((nx + 1) * (ny + 1)) as usize;
        let mut panel = Self {
            rest: Vec::with_capacity(capacity),
            param: Vec::with_capacity(capacity),
            origin,
            across,
            up,
            normal,
            half_across,
            edge_near,
            edge_far,
            trim: Vec::new(),
            positions: Vec::new(),
        };
        let mut uvs = Vec::with_capacity(capacity);
        // Keep a full cord at each end. The trapezoid loses rows as it
        // narrows, so preserve the spacing instead of squeezing the grid.
        let openings = |length: f32| (length / Netting::MESH_SQUARE).round();
        let columns = openings(2.0 * half_across);
        let near = openings(edge_near);
        let far = openings(edge_far);

        for row in 0..=ny {
            let v = Self::division(row, ny);
            for column in 0..=nx {
                let t = Self::division(column, nx);
                let u = t * 2.0 - 1.0;
                panel.param.push(Vec2::new(u, v));
                panel.rest.push(panel.point(u, v));
                uvs.push([t * columns, v * (near + t * (far - near))]);
            }
        }

        let mut indices = Vec::with_capacity((nx * ny * 6) as usize);
        for row in 0..ny {
            for column in 0..nx {
                let a = row * (nx + 1) + column;
                let b = a + 1;
                let c = a + nx + 1;
                let d = c + 1;
                indices.extend_from_slice(&[a, c, b, b, c, d]);
            }
        }

        let positions: Vec<_> = panel.rest.iter().map(|p| p.to_array()).collect();
        let normals = vec![[normal.x, normal.y, normal.z]; positions.len()];
        let mesh = PanelMesh {
            positions,
            normals,
            uv: uvs,
            indices: Some(Indices::new(indices)),
            ..Default::default()
        };

        (panel, mesh)
    }

    fn give(&self) -> f32 {
        if self.normal.x.abs() == 1.0 {
            Netting::GIVE_BACK
        } else {
            Netting::GIVE_SIDE
        }
    }

    /// Intersect the visible sphere with the finite, hanging surface.
    /// Use the nearest part of the panel for a shot into a corner.
    fn contact_at(&self, centre: Vec3) -> Option<Contact> {
        let offset = centre - self.origin;
        let plane = offset.dot(self.normal);
        let radius = Actors::BALL_RADIUS;
        if plane < -radius - 0.085 || plane > self.give() {
            return None;
        }
        let across = offset.dot(self.across);
        let along = across.clamp(-self.half_across, self.half_across);
        let u = along / self.half_across;
        let height = self.edge_at(u);
        let up = offset.dot(self.up);
        let rise = up.clamp(0., height);
        if (across - along).abs() > Netting::GIVE_SIDE || (up - rise).abs() > radius {
            return None;
        }
        let bow = Self::drape(self.normal, u, rise / height).dot(self.normal);
        let depth = plane + radius - bow;
        (depth > 0.).then_some(Contact {
            centre,
            point: self.origin + self.across * along + self.up * rise,
            normal: self.normal,
            depth,
            plane,
        })
    }

    fn point(&self, u: f32, v: f32) -> Vec3 {
        self.across * (u * self.half_across)
            + self.up * (v * self.edge_at(u))
            + Self::drape(self.normal, u, v)
    }

    /// Keep a single filtered edging strip on each joined edge. Both
    /// vertices of a strip segment follow their source knot, including
    /// along a moving fold. No second draw or position buffer is needed.
    fn finish(&mut self, mesh: &mut PanelMesh) {
        let cols = self.param.iter().take_while(|uv| uv.y == 0.).count();
        let top = self.rest.len() - cols;
        let mut indices = mesh.indices.take().unwrap().to_vec();
        let mut strip = |edge: Vec<usize>, axis: Vec3, low: f32| {
            let start = mesh.positions.len() as u32;
            for (i, source) in edge.into_iter().enumerate() {
                for u in [low, 0.5] {
                    let offset = axis * (u * 2. * Netting::MESH_SQUARE);
                    self.trim.push((source, offset));
                    mesh.positions.push((self.rest[source] + offset).to_array());
                    mesh.uv.push([u, 0.5]);
                    mesh.normals.push(self.normal.to_array());
                }
                if i > 0 {
                    let j = start + i as u32 * 2;
                    indices.extend_from_slice(&[j - 2, j, j - 1, j - 1, j, j + 1]);
                }
            }
        };
        if self.normal.y == 0. {
            strip((0..cols).collect(), Vec3::Y, 0.);
            strip((top..top + cols).collect(), Vec3::Y, -0.5);
            if self.normal.z != 0. {
                strip(
                    (cols - 1..self.rest.len()).step_by(cols).collect(),
                    Vec3::Z,
                    -0.5,
                );
            }
        }
        mesh.indices = Some(Indices::new(indices));
        self.positions.clone_from(&mesh.positions);
    }

    /// Combine the moving cloth with the sphere's current pressure.
    /// All four faces evaluate the same field in world coordinates, so a
    /// ball in a corner can pull the seam along both contacted normals.
    fn shape(&mut self, face: usize, fabric: &Fabric, load: &[Option<Contact>; 4]) -> bool {
        let mut changed = false;
        for (i, &rest) in self.rest.iter().enumerate() {
            let wave = fabric.displacement(face, self.param[i]);
            let p = self.origin + rest;
            let position = (rest + Contact::offset(p, wave, load)).to_array();
            changed |= self.positions[i] != position;
            self.positions[i] = position;
        }
        if changed {
            for (i, &(source, offset)) in self.trim.iter().enumerate() {
                let p = Vec3::from(self.positions[source]);
                self.positions[self.rest.len() + i] = (p + offset).to_array();
            }
        }
        changed
    }
}

impl Contact {
    fn offset(p: Vec3, wave: Vec3, load: &[Option<Self>; 4]) -> Vec3 {
        let freedom = Netting::freedom(p);
        if freedom == 0. {
            return Vec3::ZERO;
        }
        let mut pressure = Vec3::ZERO;
        let mut shift = wave;
        for contact in load.iter().flatten() {
            let delta = p - contact.point;
            let r = delta.length();
            let spread = 0.32
                + contact.depth
                    * if contact.normal.x.abs() == 1. {
                        0.9
                    } else {
                        0.72
                    };
            let reach = (r - 0.07).max(0.) / spread;
            let mut pull = contact.depth * (-reach * reach).exp() * freedom;
            // Keep the interpolated triangles clear of the sphere. Its
            // footprint also prevents the rebound passing through the ball.
            let radius = Actors::BALL_RADIUS;
            let support = radius + Netting::MESH_SQUARE * 1.5;
            if r < support {
                let cap = radius * (1. - (r / support).powi(2)).sqrt();
                let bow = delta.dot(contact.normal);
                let margin = 0.006_f32.min(contact.depth * 0.2);
                pull = pull.max(contact.plane + cap - bow.max(0.) + margin);
            }
            // The ball pushes but cannot pull the net back on release.
            // Preserve any outward momentum already clearing the sphere.
            let grip = (1. - (r - support) / (spread * 0.8)).clamp(0., 1.);
            let carried = wave.dot(contact.normal).min(pull);
            shift += contact.normal * (pull - grip * carried);
            pressure += contact.normal * pull;
        }
        // Two loaded faces can draw the same knot sideways into the
        // ball. Project the combined displacement clear of its surface.
        if let Some(contact) = load.iter().flatten().next() {
            let from_ball = p + shift - contact.centre;
            let gap = Actors::BALL_RADIUS + 0.018 - from_ball.length();
            if gap > 0. {
                shift += from_ball.normalize_or_zero() * gap;
            }
            // Let the first row lie on the turf under a low ball. A
            // diagonal from the ground anchor would cut through its heel.
            if p.y < 0.05 {
                let low = ((Actors::BALL_RADIUS + 0.05 - contact.centre.y) / 0.05).clamp(0., 1.);
                let stretch = (pressure.length() / 0.12).min(1.);
                shift.y -= (shift.y + p.y) * low * stretch;
            }
            shift.y = shift.y.max(-p.y);
        }
        shift
    }
}

/// Geometry and replay state of one complete goal, independent of WebGL.
struct Net {
    panels: [NetPanel; 4],
    fabric: Fabric,
    motion: Motion,
}

impl Net {
    fn new(side: f32) -> (Self, [PanelMesh; 4]) {
        let mut faces = Netting::panels(side);
        let meshes = faces.each_mut().map(|(panel, mesh)| {
            panel.finish(mesh);
            mem::take(mesh)
        });
        let panels = faces.map(|(panel, _)| panel);
        let fabric = Fabric::new(&panels);
        (
            Self {
                panels,
                fabric,
                motion: Motion::default(),
            },
            meshes,
        )
    }

    fn update(&mut self, drawn: Option<Vec3>, samples: &[(f64, Vec3)]) -> [bool; 4] {
        if !self.motion.read(&self.panels, drawn, samples) {
            return [false; 4];
        }
        let now = samples.last().map_or(0., |s| s.0);
        self.fabric.solve(&self.motion.strikes, now);
        let mut changed = [false; 4];
        for (i, panel) in self.panels.iter_mut().enumerate() {
            changed[i] = panel.shape(i, &self.fabric, &self.motion.load);
        }
        changed
    }
}

/// Both goals: the frame, and the netting hung on it.
pub struct Netting;

impl Netting {
    /// Matching `GoalFrame::POST_RADIUS` in the engine — see
    /// [`Field::POST_RADIUS`] for why the two have to agree now that the
    /// physics rebounds the ball off the woodwork.
    const POST_RADIUS: f32 = Field::POST_RADIUS;

    // Adjacent faces share every point along a seam. The shorter back
    // uses the side's full row count to resolve low, rolling contacts.
    const BACK_STEPS: UVec2 = UVec2::new(62, 22);
    const SIDE_STEPS: UVec2 = UVec2::new(22, 22);
    const ROOF_STEPS: UVec2 = UVec2::new(62, 22);

    /// Side of one mesh square, in metres. A goal net is knotted at about
    /// this pitch, and it is what turns the panel's real size into a texture
    /// repeat count — see [`Textures::cords`].
    const MESH_SQUARE: f32 = 0.12;

    /// How far the netting lets the ball past each panel, matching the
    /// engine's `GoalNet::GIVE_BACK` (8 game units) and `GIVE_SIDE` (4).
    /// The back net is hung slack and bags; the sides and roof are pulled
    /// tighter, which is why a ball driven into the side netting stops
    /// against it rather than in it.
    ///
    /// They differ, and using the largest for all three axes is what let a
    /// ball SAILING OVER THE BAR count as being in the goal — 3.4 m is
    /// inside 2.44 + 1.0 and outside 2.44 + 0.5. See
    /// [`Self::inside_a_goal`].
    const GIVE_BACK: f32 = 8.0 * Field::METERS_PER_UNIT;
    const GIVE_SIDE: f32 = 4.0 * Field::METERS_PER_UNIT;

    /// **How far the ball has to get from the goal before it counts as
    /// having LEFT one**, in metres — see [`Self::clear_of_a_goal`].
    ///
    /// The netting's own travel, because that is exactly the distance
    /// [`Self::inside_a_goal`] cannot account for. The engine settles a ball
    /// a give PAST each panel — `GoalNet::contain` writes
    /// `side_plane + over` outward from the goal's centre line, up to 33 cm
    /// beyond the post — while the volume above stops at the post itself and
    /// must, for the reason that test's own note gives. So a ball lying in
    /// the side netting is a few centimetres OUTSIDE the volume that says it
    /// is in the goal, and it grazes the boundary as it settles.
    const RELEASE: f32 = Self::GIVE_SIDE;

    fn posts(side: f32) -> [Mat4; 3] {
        let r = Self::POST_RADIUS;
        let x = side * Field::HALF_LENGTH;
        let z = Field::PHYSICS_GOAL_HALF_WIDTH + r;
        let height = Field::PHYSICS_GOAL_HEIGHT + r;
        let post = |at| {
            Mat4::from_scale_rotation_translation(
                Vec3::new(r, height, r),
                Quat::IDENTITY,
                Vec3::new(x, height * 0.5, at),
            )
        };
        let bar = Mat4::from_scale_rotation_translation(
            Vec3::new(r, 2. * (z + r), r),
            Quat::from_rotation_x(FRAC_PI_2),
            Vec3::new(x, height, 0.),
        );
        [post(-z), post(z), bar]
    }

    /// Distance from a physical attachment. A seam between faces is
    /// free to move except at the two suspension points and the frame.
    fn freedom(p: Vec3) -> f32 {
        let depth = p.x.abs() - Field::HALF_LENGTH;
        let rear = Vec3::new(
            Field::NET_DEPTH,
            Field::NET_BACK_HEIGHT,
            Field::PHYSICS_GOAL_HALF_WIDTH,
        );
        let tie = Vec3::new(depth, p.y, p.z.abs()).distance(rear);
        let distance = p.y.min(depth).min(tie);
        if distance < 1e-5 {
            return 0.;
        }
        let t = (distance / 0.19).min(1.);
        t * (2. - t)
    }

    fn panels(side: f32) -> [(NetPanel, PanelMesh); 4] {
        let goal_line = side * Field::HALF_LENGTH;
        let back_height = Field::NET_BACK_HEIGHT;
        let half_goal = Field::PHYSICS_GOAL_HALF_WIDTH;
        let out = Vec3::X * side;
        let back = NetPanel::build(
            Vec3::new(goal_line + side * Field::NET_DEPTH, 0., 0.),
            Vec3::Z,
            Vec3::Y,
            out,
            half_goal,
            back_height,
            back_height,
            Self::BACK_STEPS,
        );
        let flank = |sign: f32| {
            NetPanel::build(
                Vec3::new(
                    goal_line + side * Field::NET_DEPTH * 0.5,
                    0.,
                    sign * half_goal,
                ),
                out,
                Vec3::Y,
                Vec3::Z * sign,
                Field::NET_DEPTH * 0.5,
                Field::PHYSICS_GOAL_HEIGHT,
                back_height,
                Self::SIDE_STEPS,
            )
        };
        let slope = Vec3::new(
            side * Field::NET_DEPTH,
            back_height - Field::PHYSICS_GOAL_HEIGHT,
            0.,
        );
        let length = slope.length();
        let along = slope / length;
        let above = Vec3::new(-along.y * side, along.x * side, 0.).normalize();
        let roof = NetPanel::build(
            Vec3::new(goal_line, Field::PHYSICS_GOAL_HEIGHT, 0.),
            Vec3::Z,
            along,
            above,
            half_goal,
            length,
            length,
            Self::ROOF_STEPS,
        );
        [back, flank(-1.), flank(1.), roof]
    }

    /// The near-touchline side panel of the right-hand goal.
    #[cfg(test)]
    fn side_panel() -> (NetPanel, PanelMesh) {
        Self::panels(1.).into_iter().nth(2).unwrap()
    }

    /// Only the recorded position can qualify a goal. Once it does,
    /// use the displayed sphere to place the pocket.
    fn centre(recorded: Vec3, drawn: Option<Vec3>) -> Option<Vec3> {
        drawn
            .filter(|_| Self::inside_a_goal(recorded))
            .map(Football::centre)
    }

    /// Is the ball inside one of the two goals?
    ///
    /// **A net bags because the ball is IN it.** Nothing else moves one: a
    /// ball passing outside a post is beside the netting, not against it,
    /// and one thumped down the touchline is not near a goal at all.
    ///
    /// Each panel used to answer that for itself, from its own plane and
    /// extent, and the side panels cannot — their plane is the post, which
    /// divides the whole world into "inside the goal" and "the rest of the
    /// pitch", and their `across` axis is the goal's 1.9 m depth, which a
    /// shot crossing the goal line satisfies exactly. So every ball that
    /// missed WIDE was read as pressing on the side netting from the
    /// inside, by however far wide it had missed.
    ///
    /// One test for the whole net, in the one place that knows where the
    /// goals are. The bounds are the goal's own volume plus the netting's
    /// slack, since the engine settles the ball INSIDE the mesh
    /// ([`Self::GIVE_BACK`] / [`Self::GIVE_SIDE`]) and those balls must
    /// still count.
    ///
    /// ⚠ **The goal line gets no grace at all, and that is the load-bearing
    /// half.** Every other bound is a metre or less from a genuinely wide
    /// shot, so the only thing that separates a ball bagging the side
    /// netting from one flashing past the post is whether it is BEHIND THE
    /// LINE. Allowing even a ball's radius of slack there lets the miss
    /// back in: a shot that goes wide crosses the plane of the goal line
    /// exactly, which is the frame the artefact was drawn on.
    /// `pub(crate)` so the soundtrack can ask the SAME question rather than
    /// asking its own: the paragraphs above are there because "in the goal"
    /// has exactly one answer in this crate, and a second copy of the rule is
    /// how the net comes to rustle for a ball the mix says went wide.
    pub(crate) fn inside_a_goal(ball: Vec3) -> bool {
        // Distance past the nearer goal line — negative out on the pitch.
        let past_line = ball.x.abs() - Field::HALF_LENGTH;
        past_line > 0.0
            // ⚠ **No lateral grace, for the same reason the goal line gets
            // none.** `GIVE_SIDE` is the slack the engine settles a ball
            // INTO the side netting by, and it is measured inward from the
            // panel; adding it to the half-width instead put a 50 cm band
            // just OUTSIDE each post inside the goal. That was nearly
            // unreachable while a ball wide of the post was snapped back
            // onto the pitch the instant it crossed the line. It is not any
            // more — a miss now runs on behind the goal (`core::RunOff`)
            // and passes straight through that band on its way to the
            // hoardings, and every one of them would ripple the side net as
            // if it had gone in. The post's own radius is the honest
            // boundary: a ball touching the outside of the post is not in
            // the goal.
            && past_line < Field::NET_DEPTH + Self::GIVE_BACK
            && ball.z.abs() < Field::PHYSICS_GOAL_HALF_WIDTH + Field::POST_RADIUS
            && ball.y < Self::roof_ceiling(past_line)
    }

    /// **The ball is clear of the goal** — the release for anything that
    /// happens ONCE on it going in.
    ///
    /// ⚠ **[`Self::inside_a_goal`] flickers, and it is allowed to.** It is
    /// deliberately the strictest reading of "in the goal" — no grace on the
    /// line and none outside the post, because a ball crossing the byline
    /// wide is separated from a ball bagging the side netting by nothing
    /// else. The engine, meanwhile, settles a ball INTO the mesh, and the
    /// mesh bags outward: measured over five recorded matches, two goals in
    /// four came back out of the volume and went into it again while the
    /// ball was rolling to rest in the side netting, 7 mm and 40 mm outside
    /// the post. Each of those is another entry, and an entry is a rustle —
    /// which is the reported *"two net sounds in a row"*.
    ///
    /// So the going-in is an edge on the strict volume and the coming-out is
    /// an edge on this one, [`Self::RELEASE`] slacker on every axis. A ball
    /// goes into a goal once and comes out of it once, and half a metre is
    /// the netting's own travel — well inside anything that could be a
    /// second, real entry, since the ball has to be kicked off from the
    /// centre circle before there can be one.
    pub(crate) fn clear_of_a_goal(ball: Vec3) -> bool {
        let past_line = ball.x.abs() - Field::HALF_LENGTH;
        past_line < -Self::RELEASE
            || past_line > Field::NET_DEPTH + Self::GIVE_BACK + Self::RELEASE
            || ball.z.abs() > Field::PHYSICS_GOAL_HALF_WIDTH + Field::POST_RADIUS + Self::RELEASE
            || ball.y > Self::roof_ceiling(past_line.clamp(0.0, Field::NET_DEPTH)) + Self::RELEASE
    }

    /// **How high the roof netting reaches, `past_line` metres behind the
    /// goal line.**
    ///
    /// The lid used to be flat at the crossbar plus the side give — 2.94 m
    /// across the whole 2.9 m of depth. A goal's roof net does not do
    /// that. It is a membrane pinned along two bars: the 2.44 m crossbar
    /// at the front and [`Field::NET_BACK_HEIGHT`] at the back, which is
    /// why a ball driven in under the bar dips as it goes, and it is the
    /// shape the roof PANEL is already built to ([`Netting::roof`] takes
    /// an `edge_near` and an `edge_far`).
    ///
    /// **And the give goes to zero at both ends**, for the reason
    /// `GoalNet::slack_at` gives in the engine: a membrane tied along an
    /// edge cannot be pushed AT that edge. Full slack in the middle of the
    /// panel, none at the bar. Carried here because the front pin is the
    /// crossbar itself, so without it a ball that has just cleared the bar
    /// is half a metre inside the volume at the exact moment it goes over.
    ///
    /// A flat lid is only ever wrong for a ball ABOVE the goal, and until
    /// a miss started running on behind the byline (`core::RunOff`) there
    /// was hardly ever one there. There is now: every ball over the bar
    /// flies the length of the goal at two and a half metres or more, and
    /// each one rippled the netting on its way over as though it had gone
    /// in. Reported 2026-08-21.
    ///
    /// Past the back bar the mesh has stopped sloping — it is the back
    /// panel from there on, and that panel's top IS the back height.
    #[inline]
    fn roof_ceiling(past_line: f32) -> f32 {
        let t = (past_line / Field::NET_DEPTH).clamp(0.0, 1.0);
        let mesh =
            Field::PHYSICS_GOAL_HEIGHT + (Field::NET_BACK_HEIGHT - Field::PHYSICS_GOAL_HEIGHT) * t;
        mesh + Self::GIVE_SIDE * 4.0 * t * (1.0 - t)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Read the mesh's positions back out.
    fn positions(mesh: &PanelMesh) -> Vec<Vec3> {
        mesh.positions.iter().copied().map(Vec3::from).collect()
    }

    /// Furthest any vertex has been pushed along the panel's outward normal.
    fn deepest(panel: &NetPanel) -> f32 {
        panel
            .positions
            .iter()
            .zip(&panel.rest)
            .map(|(now, rest)| (Vec3::from(*now) - *rest).dot(panel.normal))
            .fold(f32::MIN, f32::max)
    }

    #[test]
    fn each_binding_samples_one_filtered_cord_without_crossings() {
        for side in [-1., 1.] {
            let (net, meshes) = Net::new(side);
            let mut count = 0;
            for (p, mesh) in net.panels.iter().zip(meshes) {
                assert!(mesh.validate().is_ok());
                assert_eq!(mesh.positions.len(), p.rest.len() + p.trim.len());
                count += p.trim.len() / 2;
                let uv = &mesh.uv[p.rest.len()..];
                for (pair, coords) in p.trim.as_chunks::<2>().0.iter().zip(uv.as_chunks::<2>().0) {
                    assert_eq!(pair[0].0, pair[1].0);
                    assert!(coords.iter().all(|&[u, v]| u.abs() <= 0.5 && v == 0.5));
                    assert!(coords[0][0] <= 0. && coords[1][0] == 0.5);
                    let pitch = pair[0].1.distance(pair[1].1) / (coords[1][0] - coords[0][0]);
                    assert!((pitch - 2. * Netting::MESH_SQUARE).abs() < 1e-5);
                }
            }
            // Two long edges across the back, three around each side.
            assert_eq!(count, 2 * 63 + 6 * 23);
        }
    }

    #[test]
    fn both_goals_hang_from_coincident_edges_with_an_open_mouth() {
        for side in [-1., 1.] {
            let (net, _) = Net::new(side);
            let [back, left, right, roof] = &net.panels;
            let line = side * Field::HALF_LENGTH;
            let rear = line + side * Field::NET_DEPTH;
            for panel in [back, left, right, roof] {
                for (relative, uv) in panel.rest.iter().zip(&panel.param) {
                    let p = panel.origin + *relative;
                    assert!(side * (p.x - line) >= -1e-5 && p.y >= 0.);
                    if (p.x - line).abs() < 1e-5 {
                        assert!(
                            p.y >= Field::PHYSICS_GOAL_HEIGHT - 1e-5
                                || p.z.abs() >= Field::PHYSICS_GOAL_HALF_WIDTH - 1e-5
                        );
                    }
                    if uv.x.abs() == 1. || uv.y == 0. || uv.y == 1. {
                        assert!(relative.dot(panel.normal).abs() < 1e-5);
                    }
                }
            }
            assert!((back.origin.x - rear).abs() < 1e-5);
            assert!(back.rest[back.rest.len() / 2].dot(back.normal) > 0.04);
            assert!(roof.rest[roof.rest.len() / 2].dot(roof.normal) < -0.05);
            check_seams(&net);
        }
    }

    fn check_seams(net: &Net) {
        let [back, left, right, roof] = &net.panels;
        let point = |p: &NetPanel, i: usize| p.origin + Vec3::from(p.positions[i]);
        let across = Netting::BACK_STEPS.x as usize;
        let depth = Netting::SIDE_STEPS.x as usize;
        let rows = Netting::SIDE_STEPS.y as usize;
        for (flank, col) in [(left, 0), (right, across)] {
            for i in 0..=rows {
                let a = point(back, i * (across + 1) + col);
                let b = point(flank, i * (depth + 1) + depth);
                assert!(a.distance(b) < 1e-5);
            }
            for i in 0..=depth {
                let a = point(roof, i * (across + 1) + col);
                let b = point(flank, rows * (depth + 1) + i);
                assert!(a.distance(b) < 1e-5);
            }
        }
        for i in 0..=across {
            let top = rows * (across + 1) + i;
            assert!(point(back, top).distance(point(roof, top)) < 1e-5);
        }
    }

    #[test]
    fn only_a_present_ball_touching_the_inside_can_load_a_face() {
        for side in [-1., 1.] {
            let panels = Netting::panels(side);
            let line = Field::HALF_LENGTH;
            let post = Field::PHYSICS_GOAL_HALF_WIDTH;
            let goal = Vec3::new(side * (line + Field::NET_DEPTH), 0.3, 0.);
            assert!(Netting::centre(goal, None).is_none());
            let drawn = goal + Vec3::Z * 0.02;
            assert_eq!(
                Netting::centre(goal, Some(drawn)),
                Some(Football::centre(drawn))
            );
            for depth in [0., 0.1, 0.5, 1.4, 1.9, 2.2] {
                for (height, z) in [(0.8, post + 0.08), (0.25, -post - 0.09), (2.6, 0.)] {
                    let miss = Vec3::new(side * (line + depth), height, z);
                    assert!(Netting::centre(miss, Some(goal)).is_none());
                }
            }
            let entry = Vec3::new(side * (line + 0.1), 0.7, 0.);
            let inside = Netting::centre(entry, Some(entry)).unwrap();
            assert!(panels.iter().all(|(p, _)| p.contact_at(inside).is_none()));
        }
    }

    /// A vertex-only check misses a flat triangle cutting across the cap
    /// of the ball. Probe the interior and all three edges near contact.
    fn check_clearance(mesh: &PanelMesh, centre: Vec3) {
        let vertices = positions(mesh);
        let indices = mesh.indices.as_ref().unwrap().to_vec();
        for triangle in indices.as_chunks::<3>().0 {
            let [a, b, c] = triangle.map(|index| vertices[index as usize]);
            if a.distance(centre) > 0.6 {
                continue;
            }
            for i in 0..=8 {
                for j in 0..=8 - i {
                    let p = a + ((b - a) * i as f32 + (c - a) * j as f32) / 8.;
                    assert!(
                        p.distance(centre) >= Actors::BALL_RADIUS - 0.001,
                        "ball {centre:?} intersects net at {p:?} ({:.4} m)",
                        p.distance(centre)
                    );
                }
            }
        }
    }

    fn check_pose(net: &Net, centre: Vec3) {
        check_seams(net);
        let side = net.panels[0].normal.x;
        for (panel, (_, mut mesh)) in net.panels.iter().zip(Netting::panels(side)) {
            mesh.positions
                .copy_from_slice(&panel.positions[..panel.rest.len()]);
            check_clearance(&mesh, centre - panel.origin);
            for (now, rest) in positions(&mesh).iter().zip(&panel.rest) {
                if Netting::freedom(*rest + panel.origin) == 0. {
                    assert_eq!(now, rest);
                }
                let distance = (*now + panel.origin).distance(centre);
                assert!(
                    distance >= Actors::BALL_RADIUS - 1e-5,
                    "{centre:?} {distance}"
                );
            }
            for (i, &(source, offset)) in panel.trim.iter().enumerate() {
                let knot = Vec3::from(panel.positions[source]);
                assert_eq!(
                    panel.positions[panel.rest.len() + i],
                    (knot + offset).to_array()
                );
            }
        }
    }

    #[test]
    fn pressure_keeps_the_ball_clear_and_the_anchors_fixed() {
        for side in [-1., 1.] {
            let (mut other, _) = Net::new(-side);
            let (mut net, _) = Net::new(side);
            for (x, y, z, faces) in [
                (54.90, 0.42, 0., 1),
                (54.29, 0., 1.5, 1),
                (53.4, 0.62, 3.615, 1),
                (53.5, 1.59, 1., 1),
                (54.284, 0.36, -3.509, 2),
            ] {
                let point = Vec3::new(side * x, y, z);
                let pose = [(0., point)];
                assert_eq!(other.update(Some(point), &pose), [false; 4]);
                assert!(net.update(Some(point), &pose).contains(&true));
                assert_eq!(net.motion.load.iter().flatten().count(), faces);
                check_pose(&net, Football::centre(point));
                assert_eq!(net.update(Some(point), &pose), [false; 4]);
            }
        }
    }

    #[test]
    fn the_mesh_reaches_the_ball_that_is_lying_in_it() {
        let (mut net, _) = Net::new(1.);
        let ball = Vec3::new(
            Field::HALF_LENGTH + Field::NET_DEPTH + 0.5,
            Field::NET_BACK_HEIGHT * 0.5,
            0.0,
        );
        assert!(net.update(Some(ball), &[(0., ball)])[0]);
        let reach = deepest(&net.panels[0]);
        assert!((0.45..0.75).contains(&reach), "pocket reached {reach:.3} m");
    }

    #[test]
    fn a_captured_corner_shot_keeps_both_faces_around_the_ball() {
        for side in [-1., 1.] {
            let (mut net, _) = Net::new(side);
            let mut path = Vec::new();
            for (t, x, y, z) in [
                (0., 53.54, 0.63, -2.88),
                (30., 54.21, 0.63, -3.48),
                (40., 54.41, 0.62, -3.63),
                (60., 54.67, 0.62, -3.85),
                (120., 54.79, 0.57, -3.88),
                (360., 54.76, 0., -3.84),
                (630., 54.75, 0., -3.68),
            ] {
                let ball = Vec3::new(side * x, y, z);
                path.push((t, ball));
                net.update(Some(ball), &path);
                if t >= 40. {
                    assert_eq!(net.motion.strikes.len(), 1);
                    assert!(net.motion.load[0].is_some() && net.motion.load[1].is_some());
                    check_pose(&net, Football::centre(ball));
                }
            }
            assert!(deepest(&net.panels[0]) > 0.45);
            assert!(deepest(&net.panels[1]) > 0.15);
        }
    }

    #[test]
    fn an_empty_goal_keeps_its_hanging_shape() {
        let (mut net, meshes) = Net::new(1.);
        let ball = Vec3::new(0.0, 0.3, 0.0);
        assert_eq!(net.update(Some(ball), &[(0., ball)]), [false; 4]);
        for (panel, mesh) in net.panels.iter().zip(meshes) {
            assert_eq!(panel.positions, mesh.positions);
        }
    }

    /// Observe the fabric away from the contact patch. A strong dent
    /// close to the ball alone must never pass the whole-net check.
    #[test]
    fn a_driven_shot_swings_the_whole_net_and_reflects_from_the_frame() {
        let (mut net, _) = Net::new(1.);
        let (mut other, _) = Net::new(-1.);
        let mut path = Vec::new();
        let mut positive = [0_f32; 8];
        let mut negative = [0_f32; 8];
        let mut broadest = 0;
        for i in 0..=102 {
            let time = f64::from(i) * 1000. / 60.;
            let t = i as f32;
            let x = if i < 14 {
                50.55 + 0.32 * t
            } else {
                54.90 - (t - 14.).min(37.) * 0.075
            };
            let ball = Vec3::new(x, (0.68 - t * 0.015).max(0.), 0.35 - t * 0.007);
            path.push((time, ball));
            let changed = net.update(Some(ball), &path);
            check_seams(&net);
            if (12..=21).contains(&i) {
                check_pose(&net, Football::centre(ball));
            }
            assert_eq!(other.update(Some(ball), &path), [false; 4]);
            if i < 12 {
                assert_eq!(changed, [false; 4]);
            }
            let sample = |face: usize, idx: usize| {
                let p = &net.panels[face];
                p.positions[idx][0] - p.rest[idx].x
            };
            let back = |col: usize| sample(0, 11 * 63 + col);
            let d = [
                back(6),
                back(16),
                back(31),
                back(46),
                back(56),
                sample(1, 11 * 23 + 11),
                sample(2, 11 * 23 + 11),
                sample(3, 11 * 63 + 31),
            ];
            if i == 14 {
                assert!(d[2] > 0.45 && d[0].abs() < 0.005 && d[4].abs() < 0.005);
            }
            if i < 23 {
                continue;
            }
            for j in 0..8 {
                positive[j] = positive[j].max(d[j]);
                negative[j] = negative[j].min(d[j]);
            }
            let back = &net.panels[0];
            let across = back
                .positions
                .iter()
                .zip(&back.rest)
                .filter(|(p, q)| (p[0] - q.x).abs() > 0.05)
                .count();
            broadest = broadest.max(across);
        }
        assert!(positive.iter().all(|&d| d > 0.08), "{positive:?}");
        assert!(negative.iter().all(|&d| d < -0.05), "{negative:?}");
        assert!(broadest * 3 > net.panels[0].rest.len() * 2);
    }

    #[test]
    fn the_net_rings_and_then_settles() {
        let (mut net, meshes) = Net::new(1.);
        let push = Vec3::new(Field::HALF_LENGTH + Field::NET_DEPTH + 0.5, 0.4, 0.);
        let before = push - Vec3::X;
        let hit = [(0., before), (40., push)];
        assert!(net.update(Some(push), &hit)[0]);
        assert!(deepest(&net.panels[0]) > 0.4);
        let mut ringing = 0;
        for frame in 1..=240 {
            let time = 80. + f64::from(frame) * 1000. / 60.;
            let path = [hit[0], hit[1], (80., before), (time, before)];
            if net.update(Some(before), &path)[0] {
                ringing += 1;
            }
            if frame == 60 {
                for panel in &net.panels {
                    for (p, rest) in panel.positions.iter().zip(&panel.rest) {
                        assert!(Vec3::from(*p).distance(*rest) < 0.08);
                    }
                }
            }
        }
        assert!((11..240).contains(&ringing));
        for (panel, mesh) in net.panels.iter().zip(meshes) {
            assert_eq!(panel.positions, mesh.positions);
        }
    }

    /// **A shot that misses does not move the net.** Reported from the
    /// viewer: *"when ball miss goals, net moving"*.
    ///
    /// The side panel's plane is the post, and a plane divides the whole
    /// world — so every ball outside the post read as pressing on the
    /// netting from the inside, by however far outside it was. The
    /// amplitude IS that distance, so a shot missing by two metres bagged
    /// the side net two metres over the touchline.
    #[test]
    fn a_shot_that_misses_wide_leaves_the_side_netting_alone() {
        let (mut net, _) = Net::new(1.);
        for wide in [0.08f32, 0.4, 2.0, 8.0] {
            let mut path = Vec::new();
            for step in 0..=12 {
                let ball = Vec3::new(
                    Field::HALF_LENGTH - 0.2 + step as f32 * 0.25,
                    0.8,
                    Field::PHYSICS_GOAL_HALF_WIDTH + wide,
                );
                path.push((f64::from(step) * 30., ball));
                assert_eq!(net.update(Some(ball), &path), [false; 4]);
            }
        }
    }

    /// …and the panel refuses it on its own, without the volume test in
    /// front of it. Both halves have to hold: `inside_a_goal` is what keeps
    /// the ball out, the give limit keeps the panel honest if anything
    /// ever offers it one anyway.
    #[test]
    fn a_panel_refuses_a_ball_further_out_than_it_can_stretch() {
        let (panel, _) = Netting::side_panel();
        // Inside the goal's depth and height, so only the distance past the
        // post decides it.
        let just_in = Vec3::new(
            Field::HALF_LENGTH + Field::NET_DEPTH * 0.5,
            1.2,
            Field::PHYSICS_GOAL_HALF_WIDTH + 0.2,
        );
        assert!(
            panel.contact_at(Football::centre(just_in)).is_some(),
            "a ball 20 cm into the side netting is in it"
        );
        let (panel, _) = Netting::side_panel();
        let far_out = Vec3::new(
            Field::HALF_LENGTH + Field::NET_DEPTH * 0.5,
            1.2,
            Field::PHYSICS_GOAL_HALF_WIDTH + 3.0,
        );
        assert!(
            panel.contact_at(Football::centre(far_out)).is_none(),
            "3 m past the post is not a contact — the netting cannot stretch that far"
        );
    }

    /// The volume test has to keep saying yes to the balls that DO belong
    /// in the net, including the ones the engine has settled inside the
    /// mesh, or the fix above trades one stationary net for another.
    #[test]
    fn a_ball_in_the_goal_is_still_in_the_goal() {
        // Crossing the line dead centre, under the bar.
        assert!(Netting::inside_a_goal(Vec3::new(
            Field::HALF_LENGTH + 0.1,
            1.5,
            0.0
        )));
        // Bagged in the back netting, where the engine settles it.
        assert!(Netting::inside_a_goal(Vec3::new(
            Field::HALF_LENGTH + Field::NET_DEPTH + 0.5,
            0.4,
            0.0
        )));
        // Wedged against the inside of a post. The lateral bound is the
        // POST, not the side netting's give — see `inside_a_goal`: the
        // give is measured inward from the panel, and adding it to the
        // half-width put a 50 cm band OUTSIDE each post inside the goal,
        // which is the band every ball that misses now runs through.
        assert!(Netting::inside_a_goal(Vec3::new(
            Field::HALF_LENGTH + 0.6,
            0.2,
            Field::PHYSICS_GOAL_HALF_WIDTH - 0.05
        )));
        assert!(
            !Netting::inside_a_goal(Vec3::new(
                Field::HALF_LENGTH + 0.6,
                0.2,
                Field::PHYSICS_GOAL_HALF_WIDTH + 0.4
            )),
            "40 cm outside the post is beside the goal, not in it"
        );
        // …and no to the places a ball actually spends the match. The
        // corner flag is the one that matters: it is a quarter of a metre
        // in front of the goal line, which is inside the side panel's own
        // depth, and thirty metres outside the post.
        assert!(!Netting::inside_a_goal(Vec3::new(0.0, 0.2, 0.0)));
        assert!(!Netting::inside_a_goal(Vec3::new(
            Field::HALF_LENGTH - 0.25,
            0.11,
            Field::HALF_WIDTH - 0.25
        )));
        // Over the bar, on its way out of the ground.
        assert!(!Netting::inside_a_goal(Vec3::new(
            Field::HALF_LENGTH + 0.5,
            3.4,
            0.0
        )));
    }

    /// **The lid slopes, because the roof netting does.**
    ///
    /// A goal's roof net runs from the 2.44 m crossbar down to
    /// [`Field::NET_BACK_HEIGHT`], and the volume test used to hold the
    /// crossbar's height across the whole 2.9 m of depth. Nothing was ever
    /// up there to notice until a miss started running on behind the goal
    /// (`core::RunOff`): now every ball over the bar flies the length of
    /// the goal at two and a half metres or more, and a flat lid ripples
    /// the netting for each one as though it had gone in.
    #[test]
    fn a_ball_over_the_goal_never_reaches_the_netting() {
        // Just under the bar at the line is in; the same height at the
        // back bar is over the roof net, which has sloped away beneath it.
        assert!(Netting::inside_a_goal(Vec3::new(
            Field::HALF_LENGTH + 0.1,
            2.3,
            0.0
        )));
        assert!(
            !Netting::inside_a_goal(Vec3::new(Field::HALF_LENGTH + Field::NET_DEPTH, 2.3, 0.0)),
            "the roof net is {:.2} m up at the back bar — a ball at 2.30 m \
             is over the top of it",
            Field::NET_BACK_HEIGHT
        );
        // The whole flight of a ball skied over the bar, from the line to
        // the back of the netting. None of it is in the goal.
        let mut depth = 0.05;
        while depth < Field::NET_DEPTH + Netting::GIVE_BACK {
            assert!(
                !Netting::inside_a_goal(Vec3::new(Field::HALF_LENGTH + depth, 2.6, 0.0)),
                "a ball 2.60 m up — above the 2.44 m bar — registered inside \
                 the goal {depth:.2} m past the line"
            );
            depth += 0.05;
        }
    }

    #[test]
    fn one_texture_repeat_spans_one_opening_on_every_face() {
        let image = Textures::cords();
        let (base, data) = image.levels().next().unwrap();
        let width = base.width as usize;
        let count = |axis: usize, repeats: f32| {
            let strand = |i: usize| {
                let (x, y) = if axis == 0 {
                    (i % width, width / 2)
                } else {
                    (width / 2, i % width)
                };
                data[(y * width + x) * 4 + 3] > 128
            };
            (1..=(width as f32 * repeats) as usize)
                .filter(|&i| strand(i) && !strand(i - 1))
                .count() as f32
        };
        for side in [-1., 1.] {
            for (panel, mesh) in Netting::panels(side) {
                let last = mesh.uv.last().unwrap();
                let across = count(0, last[0]);
                if panel.normal.x.abs() == 1.0 {
                    assert_eq!(across, 60.);
                }
                let near = mesh.uv.iter().rev().find(|uv| uv[0] == 0.).unwrap()[1];
                for pitch in [
                    2. * panel.half_across / across,
                    panel.edge_near / count(1, near),
                    panel.edge_far / count(1, last[1]),
                ] {
                    assert!((pitch - 0.12).abs() < 0.006, "{pitch}");
                }
            }
        }
    }

    #[test]
    fn the_netting_texture_is_cords_and_holes() {
        let image = Textures::cords();
        assert_eq!(image.repeat, [true; 2]);
        let (base, data) = image.levels().next().unwrap();
        let size = base.width as usize;
        let pixel = |x, y| &data[(y * size + x) * 4..][..4];
        let mid = size / 2;
        assert_eq!(pixel(mid, mid)[3], 0);
        assert!(pixel(0, mid)[3] > 200);
        assert!(pixel(0, mid)[0] > pixel(1, mid)[0]);
        assert!(pixel(0, 0)[3] > pixel(0, mid)[3]);
        assert!(pixel(0, 3)[0] > pixel(3, 0)[0]);
        for i in 0..size {
            assert_eq!(pixel(i, 0), pixel(i, size - 1));
            assert_eq!(pixel(0, i), pixel(size - 1, i));
        }
        let mean = |bytes: &[u8]| {
            bytes
                .as_chunks::<4>()
                .0
                .iter()
                .map(|p| f32::from(p[3]))
                .sum::<f32>()
                / (bytes.len() / 4) as f32
        };
        let opacity = mean(data);
        assert!((23.0..40.0).contains(&opacity));
        for (_, mip) in image.levels() {
            assert!((mean(mip) - opacity).abs() < 3.0);
        }
        assert_eq!(image.levels().last().unwrap().1.len(), 4);
    }
}

/// The release rule: what "the ball has left the goal" means, and what it
/// deliberately does not mean. See [`Netting::clear_of_a_goal`].
#[cfg(test)]
mod leaving_a_goal {
    use super::*;

    /// A point inside the near goal, `across` metres off its centre line and
    /// `up` metres above the grass.
    fn in_the_goal(across: f32, up: f32) -> Vec3 {
        Vec3::new(Field::HALF_LENGTH + 0.9, up, across)
    }

    /// ⚠ **The whole report.** The engine settles a ball INTO the mesh and
    /// the side panel bags outward past the post, so a goal rolling to rest
    /// sits a few centimetres outside the volume that says it is in the goal.
    /// Measured over five recorded matches: 7 mm and 40 mm outside, twice in
    /// four goals. Anything edge-triggered on `inside_a_goal` alone therefore
    /// fires again — which is the doubled net sound.
    #[test]
    fn a_ball_bagging_the_side_netting_has_not_left_the_goal() {
        let post = Field::PHYSICS_GOAL_HALF_WIDTH + Field::POST_RADIUS;
        for graze in [0.007f32, 0.04, 0.33] {
            let ball = in_the_goal(post + graze, 0.4);
            assert!(
                !Netting::inside_a_goal(ball),
                "the strict volume is supposed to refuse this one"
            );
            assert!(
                !Netting::clear_of_a_goal(ball),
                "a ball {graze:.3} m into the side netting had left the goal"
            );
        }
    }

    /// The same on the other two axes the netting bags on: a ball pressed
    /// into the roof net or the back of it is still in the goal.
    #[test]
    fn a_ball_in_the_roof_or_the_back_of_the_net_has_not_left_it() {
        assert!(!Netting::clear_of_a_goal(in_the_goal(0.0, 2.6)));
        assert!(!Netting::clear_of_a_goal(Vec3::new(
            Field::HALF_LENGTH + Field::NET_DEPTH + Netting::GIVE_BACK,
            0.3,
            0.0,
        )));
    }

    /// …and the release has to actually release, or a second goal at the same
    /// end would be silent. The ball is kicked off from the centre spot, so
    /// there is a whole pitch between one goal and the next.
    #[test]
    fn a_ball_back_in_play_is_clear_of_the_goal() {
        assert!(Netting::clear_of_a_goal(Vec3::ZERO), "the centre spot");
        // Out through the mouth: the netting has spat it back into the
        // goalmouth and the ordinary physics own it again.
        assert!(Netting::clear_of_a_goal(Vec3::new(
            Field::HALF_LENGTH - 1.0,
            0.2,
            0.0
        )));
        // Over the bar and running on behind the goal, which is a miss and
        // never was in the goal.
        assert!(Netting::clear_of_a_goal(Vec3::new(
            Field::HALF_LENGTH + 0.5,
            3.4,
            0.0
        )));
    }

    /// Both goals, because a rule that reads differently at the two ends is a
    /// bug that only shows up in one direction of play.
    #[test]
    fn the_release_is_the_same_at_both_ends() {
        for side in [-1.0f32, 1.0] {
            let ball = Vec3::new(side * (Field::HALF_LENGTH + 0.9), 0.4, 0.0);
            assert!(!Netting::clear_of_a_goal(ball), "side {side}");
        }
    }
}
