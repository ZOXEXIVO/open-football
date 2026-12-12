use super::*;
use crate::scene::crowd::Seating;

/// The four rectangles in the shared sheet are molded plastic, concrete,
/// metal and the shadowed interior of an entrance.
#[derive(Default)]
pub(super) struct Terracing {
    points: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    indices: Vec<u16>,
}

impl Terracing {
    fn panel(&mut self, bottom: Vec3, width: Vec3, rise: Vec3, tile: usize) {
        self.quad(
            [bottom, bottom + rise, bottom + width + rise, bottom + width],
            tile,
        );
    }

    fn quad(&mut self, corners: [Vec3; 4], tile: usize) {
        let start = u16::try_from(self.points.len()).expect("one bank fits narrow indices");
        let normal = (corners[1] - corners[0])
            .cross(corners[3] - corners[0])
            .normalize();
        self.points.extend(corners.map(|v| v.to_array()));
        self.normals.extend([normal.to_array(); 4]);
        let left = (tile as f32 + 0.125) * 0.25;
        let right = left + 0.1875;
        self.uvs
            .extend([[left, 0.875], [left, 0.125], [right, 0.125], [right, 0.875]]);
        self.indices.extend([0, 1, 2, 0, 2, 3].map(|i| start + i));
    }

    fn seat(&mut self, floor: Vec3, width: f32) {
        let half = Vec3::X * (0.40 * width);
        let back = floor + Vec3::new(0., 0.57, 0.075);
        self.quad(
            [
                floor - half,
                back - half * 0.91,
                back + half * 0.91,
                floor + half,
            ],
            0,
        );
    }

    fn step(&mut self, start: Vec3, width: f32, rise: f32, depth: f32) {
        let run = Vec3::X * width;
        self.panel(start - Vec3::Y * rise, run, Vec3::Y * rise, 1);
        self.panel(start, run, Vec3::Z * depth, 1);
    }

    fn aisle(&mut self, centre: Vec3, t: &Terrace, entrance: bool, bottom: bool) {
        if entrance {
            if bottom {
                let left = centre - Vec3::X * 1.31;
                let deep = Vec3::Z * (3. * t.tread);
                let up = Vec3::Y * (3. * t.riser - 0.12);
                self.step(left, 2.62, t.riser, deep.z);
                self.panel(left + deep, Vec3::X * 2.62, up, 3);
                self.panel(left, deep, up, 3);
                self.panel(left + Vec3::X * 2.62, deep, up, 3);
                self.panel(left + up, Vec3::X * 2.62, deep, 3);
                self.panel(left + up, Vec3::X * 2.62, Vec3::Y * 0.12, 2);
            }
            return;
        }
        let left = centre - Vec3::X * 0.70;
        let stride = Vec3::new(0., t.riser, t.tread);
        for stair in 0..3 {
            self.step(
                left + stride * (stair as f32 / 3.) - Vec3::Y * (2. * t.riser / 3.),
                1.40,
                t.riser / 3.,
                t.tread / 3.,
            );
        }
        for sign in [-1., 1.] {
            let post = centre + Vec3::X * (0.63 * sign);
            let top = post + Vec3::Y * 0.52;
            self.girder(post - Vec3::Y * 0.49, top, 0.075);
            self.girder(top, top + stride, 0.085);
        }
    }

    // Two perpendicular webs keep the narrow steel members visible in
    // both the broadcast view and a low shot along the touchline.
    fn girder(&mut self, from: Vec3, to: Vec3, width: f32) {
        let span = to - from;
        let (u, v) = span.normalize().any_orthonormal_pair();
        // A crossed pair of sheets goes edge-on in the lineup pan. Give
        // each beam a continuous silhouette from every camera angle.
        let a = u * (width * 0.5);
        let b = v * (width * 0.5);
        let corners = [-a - b, a - b, a + b, b - a];
        for i in 0..4 {
            let edge = corners[(i + 1) % 4] - corners[i];
            self.panel(from + corners[i], span, edge, 2);
        }
    }

    fn canopy(&mut self, t: &Terrace) {
        let depth = t.tread * t.rows as f32;
        let front = Vec3::new(0., t.crest() + 6.40, t.from + 0.24 * depth);
        let back = Vec3::new(0., t.crest() + 5.20, t.from + depth + 0.28);
        let half = Vec3::X * (t.length * 0.5 - 4.5);
        let width = half * 2.;
        let fall = back - front;
        let skin = Vec3::Y * 0.25;
        self.panel(front - half, width, fall, 2);
        self.panel(back - half - skin, width, -fall, 1);
        for edge in [-half, half] {
            self.panel(front + edge - skin, fall, skin, 2);
        }
        self.panel(back - half - skin, width, skin, 2);
        self.panel(front - half - Vec3::Y * 0.64, width, Vec3::Y * 0.64, 0);
        self.panel(front - half + Vec3::Y * 0.015, width, Vec3::Y * 0.12, 2);

        let bays = (width.x / 7.2).round().max(1.) as usize;
        let beam = front - Vec3::Y * 1.24;
        self.girder(beam - half, beam + half, 0.19);
        for bay in 0..=bays {
            let at = width * (bay as f32 / bays as f32) - half;
            let post = back + at;
            self.girder(post, post - Vec3::Y * 5.40, 0.34);
            let foot = post - Vec3::Y * 2.55;
            self.girder(beam + at, foot, 0.20);
            let upper = front + at - skin;
            let lower = beam + at;
            for step in 0..5 {
                let fraction = step as f32 / 5.;
                let peak = upper + fall * (fraction + 0.10);
                self.girder(lower.lerp(foot, fraction), peak, 0.105);
                self.girder(peak, lower.lerp(foot, fraction + 0.20), 0.105);
            }
            if bay < bays {
                let bay_width = width / bays as f32;
                for i in 0..4 {
                    let start = lower + bay_width * (i as f32 / 4.);
                    let peak = start + bay_width * 0.125 + Vec3::Y * 0.68;
                    self.girder(start, peak, 0.105);
                    self.girder(peak, start + bay_width * 0.25, 0.105);
                }
            }
        }
    }

    pub(super) fn build(t: &Terrace, seating: &Seating) -> Mesh {
        let mut mesh = Self::default();
        for row in 0..t.rows {
            let step = t.step(row);
            let origin = Vec3::new(0., step.y, step.x);
            let opening = seating.entrance(row);
            let inset = if opening { 0.24 } else { 0.26 };
            for block in seating.spans(row) {
                let start = origin + Vec3::X * (block.left - inset);
                let span = block.right - block.left + 2. * inset;
                let rise = if row == 0 { t.riser * t.slab } else { t.riser };
                mesh.step(start, span, rise, t.tread);
                if Some(row) == seating.tier {
                    mesh.panel(
                        start - Vec3::new(0., 0.51, 0.06),
                        Vec3::X * span,
                        Vec3::Y * 0.44,
                        0,
                    );
                    mesh.panel(
                        start - Vec3::new(0., 0.07, 0.06),
                        Vec3::X * span,
                        Vec3::Y * 0.06,
                        2,
                    );
                }
                for index in 0..block.count {
                    let foot = origin + Vec3::new(block.centre(index), 0., 0.82 * t.tread);
                    mesh.seat(foot, block.pitch());
                }
            }
            for x in seating.aisles() {
                mesh.aisle(
                    origin + Vec3::X * x,
                    t,
                    opening,
                    seating.tier == Some(row + 3),
                );
            }
        }
        if seating.tier.is_some() {
            mesh.canopy(t);
        }
        let mut result = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, mesh.points)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, mesh.normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, mesh.uvs)
        .with_inserted_indices(Indices::U16(mesh.indices));
        if seating.tier.is_some() {
            Self::roof_shade(&mut result, t.crest());
        }
        result
    }

    // Fixed shade below the canopy avoids a moving shadow map sampling
    // subpixel rails, seats and steps as the camera travels past them.
    fn roof_shade(mesh: &mut Mesh, crest: f32) {
        let positions = mesh
            .attribute(Mesh::ATTRIBUTE_POSITION)
            .unwrap()
            .as_float3()
            .unwrap();
        let colors: Vec<[f32; 4]> = positions
            .iter()
            .map(|p| {
                let under = ((p[1] / crest - 0.18) * 2.2).clamp(0., 1.);
                let roof = ((p[1] - crest - 4.0) * 0.5).clamp(0., 1.);
                let light = 0.61 - 0.44 * under + 0.31 * roof;
                [light, light * 1.04, light * 1.12, 1.]
            })
            .collect();
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::mesh::VertexAttributeValues;

    #[test]
    fn only_tiered_grounds_get_roofs_and_they_clear_the_camera() {
        for rows in [5, 34] {
            let t = Terrace {
                length: 144.,
                rows,
                from: 41.,
                tread: Pitch::TREAD,
                riser: 0.72,
                slab: Pitch::SLAB,
            };
            let seating = Seating::plan(&t, Throng::FULL);
            let mesh = Terracing::build(&t, &seating);
            let Some(VertexAttributeValues::Float32x3(positions)) =
                mesh.attribute(Mesh::ATTRIBUTE_POSITION)
            else {
                panic!()
            };
            let Some(VertexAttributeValues::Float32x3(normals)) =
                mesh.attribute(Mesh::ATTRIBUTE_NORMAL)
            else {
                panic!()
            };
            assert!(normals.iter().all(|n| Vec3::from(*n).is_normalized()));
            assert!(
                positions
                    .iter()
                    .all(|p| p[0].abs() < t.length * 0.5 && p[1] < t.crest() + Bank::CLEARANCE)
            );
            assert_eq!(positions.iter().any(|p| p[1] > t.crest() + 4.), rows == 34);
            assert!(positions.len() < u16::MAX as usize);
            assert_eq!(mesh.contains_attribute(Mesh::ATTRIBUTE_COLOR), rows == 34);
        }
        let bank = Bank {
            frame: Quat::IDENTITY,
            near: 41.,
            top: 32.,
            flank: 73.,
        };
        assert!(bank.encloses(Vec3::new(0., 40., 82.)));
        assert!(bank.encloses(Vec3::new(74.98, 2.94, 48.47)));
        assert!(!bank.encloses(Vec3::new(120., 2.94, 48.47)));
        assert!(!bank.encloses(Vec3::new(0., 80., 82.)));
        assert!(!bank.encloses(Vec3::new(0., 18., 36.)));
    }
}
