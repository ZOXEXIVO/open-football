//! Landmarks in head space, shared by every cut and the face painter.
use super::{BodyParts, Grain, Relief, Ring, Sculptor};
use crate::players::kit::Profile;
use bevy::prelude::*;

#[derive(Clone, Copy)]
pub(crate) struct Head {
    temple: f32,
    cheek: f32,
    jaw: f32,
    chin: f32,
    brow: f32,
    nose: f32,
}

impl Head {
    // Millimetres relative to the common neck and scalp.
    const SHAPES: [Self; Profile::HEADS] = [
        Self::new(0., 2., -2., 4., 5., 19.),
        Self::new(-3., 1., -8., 1., 3., 22.),
        Self::new(2., 4., 5., 7., 7., 16.),
        Self::new(-1., 6., -4., 2., 6., 18.),
        Self::new(3., 0., 3., 3., 3., 15.),
        Self::new(-4., -1., -1., 8., 7., 23.),
    ];

    const fn new(temple: f32, cheek: f32, jaw: f32, chin: f32, brow: f32, nose: f32) -> Self {
        Self {
            temple,
            cheek,
            jaw,
            chin,
            brow,
            nose,
        }
    }

    pub(crate) fn of(index: usize) -> Self {
        Self::SHAPES[index]
    }

    fn bump(x: f32, center: f32, radius: f32) -> f32 {
        let t = (x - center) / radius;
        (1.0 - t * t).max(0.0).powi(2)
    }

    fn section(self, y: f32) -> Ring {
        let skull = &BodyParts::SKULL;
        let i = skull.partition_point(|r| r.y < y).clamp(1, skull.len() - 1);
        let t = ((y - skull[i - 1].y) / (skull[i].y - skull[i - 1].y)).clamp(0., 1.);
        let mut ring = skull[i - 1].through(
            skull[i.saturating_sub(2)],
            skull[i],
            skull[(i + 1).min(skull.len() - 1)],
            t,
        );
        let contour = self.temple * Self::bump(y, 0.139, 0.037)
            + self.cheek * Self::bump(y, 0.108, 0.031)
            + self.jaw * Self::bump(y, 0.061, 0.040)
            - 7. * Self::bump(y, 0.032, 0.023);
        ring.x += contour * 0.001;
        ring
    }

    pub(crate) fn width(self, height: f32) -> f32 {
        self.section(height).x
    }

    fn relief(self, x: f32, y: f32) -> f32 {
        let x = x.abs() * 1000.;
        let y = y * 1000.;
        let ridge = |center, spread, level, radius| {
            Self::bump(x, center, spread) * Self::bump(y, level, radius)
        };
        let chin = (13. + self.chin) * ridge(0., 41., 37., 24.) - 3.5 * ridge(0., 29., 55., 8.)
            + 5. * ridge(0., 32., 68., 12.);
        let nose = 9. * ridge(0., 14., 125., 35.)
            + self.nose * ridge(0., 16., 103., 16.)
            + 7. * ridge(12., 10., 97., 9.);
        let cheeks = (7. + self.cheek * 0.45) * ridge(44., 31., 107., 25.);
        let orbit = self.brow * ridge(29., 35., 155., 17.) - 8. * ridge(32., 24., 130., 14.);
        0.001 * (chin + nose + cheeks + orbit)
    }

    pub(super) fn mesh(self, grain: Grain) -> Mesh {
        // Every level samples the lip break, nose, sockets and brow explicitly.
        const LEVELS: [f32; 27] = [
            -75., -30., 5., 18., 28., 37., 46., 55., 62., 70., 77., 87., 96., 103., 111., 120.,
            130., 139., 150., 158., 166., 174., 188., 195., 216., 232., 238.,
        ];
        let steps = grain.curve / 2;
        let mut sections = Vec::with_capacity(26 * steps + 1);
        for pair in LEVELS.windows(2) {
            for j in 0..steps {
                sections.push(
                    self.section((pair[0] + (pair[1] - pair[0]) * j as f32 / steps as f32) * 0.001),
                );
            }
        }
        sections.push(self.section(0.238));
        let mut model = Sculptor::new(grain.head_sides, Relief::SMOOTH);
        model.loft(&sections, Vec3::ZERO);
        for (row, ring) in model
            .positions
            .chunks_mut(grain.head_sides + 1)
            .zip(sections)
        {
            for [x, y, z] in row.iter_mut() {
                let depth = *z - ring.offset;
                if depth > 0. {
                    *z += self.relief(*x, *y) * (depth / 0.042).min(1.0);
                }
                // A folded outer ear with a recessed bowl, below the temples.
                let rim = Self::bump(depth, -0.009, 0.030) * Self::bump(*y, 0.112, 0.037);
                let bowl = Self::bump(depth, -0.004, 0.015) * Self::bump(*y, 0.115, 0.021);
                *x += x.signum() * (0.012 * rim - 0.007 * bowl);
            }
            row[grain.head_sides] = row[0];
        }
        model.build()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::mesh::VertexAttributeValues;
    use std::f32::consts::TAU;

    #[test]
    fn pupil_and_cheek_marks_meet_the_mesh_after_projection() {
        use crate::art::textures::{Beard, FaceLook, Portrait, Textures};
        let look = FaceLook {
            skin: Color::BLACK,
            hair: Color::BLACK,
            eyes: Color::BLACK,
            beard: Beard::Clean,
            brow: 1.,
            shaved: true,
        };
        for index in 0..Profile::HEADS {
            for grain in Grain::ALL {
                let mesh = Head::of(index).mesh(grain);
                let positions = mesh
                    .attribute(Mesh::ATTRIBUTE_POSITION)
                    .unwrap()
                    .as_float3()
                    .unwrap();
                for (aspect, centre, eyes, pupils) in
                    [(0.92, 0.46, 0.38, 44.), (1.08, 0.53, 0.43, 52.)]
                {
                    let layout = BodyParts::layout(index, aspect);
                    let mut pixels = vec![0; 160 * 210 * 4];
                    for (i, pixel) in pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                        let x = ((i % 160) as f32 + 0.5 - centre * 160.) * 0.064 / pupils;
                        let y = ((i / 160) as f32 + 0.5 - eyes * 210.) * 0.064 / pupils;
                        let eye = (x.abs() - 0.032).hypot(y) < 0.006;
                        let cheek = (x - 0.042).hypot(y - 0.027 * aspect) < 0.006;
                        pixel.copy_from_slice(&[
                            if eye { 255 } else { 0 },
                            if cheek { 255 } else { 0 },
                            0,
                            255,
                        ]);
                    }
                    let patch = Portrait {
                        pixels,
                        centre,
                        eyes,
                        pupils,
                        width: 160,
                        height: 210,
                        drawn: false,
                    };
                    let image = Textures::photographed_face(&layout, &look, &patch, grain);
                    let w = image.width() as usize;
                    let data = image.data.as_ref().unwrap();
                    for (dx, y, channel) in
                        [(-0.032, 0.130, 0), (0.032, 0.130, 0), (0.042, 0.103, 1)]
                    {
                        let row = positions
                            .chunks(grain.head_sides + 1)
                            .find(|r| (r[0][1] - y).abs() < 0.00001)
                            .unwrap();
                        let (col, pair) = row
                            .windows(2)
                            .enumerate()
                            .find(|(_, p)| p[0][0] >= -dx && p[1][0] <= -dx)
                            .unwrap();
                        let t = (-dx - pair[0][0]) / (pair[1][0] - pair[0][0]);
                        let x = ((col as f32 + t) * w as f32 / grain.head_sides as f32) as usize;
                        let y = ((y - layout.foot) * image.height() as f32 / layout.span) as usize;
                        assert!(
                            data[(y * w + x) * 4 + channel] > 190,
                            "{index} {dx} {aspect}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn landmarks_are_geometry_even_at_distance() {
        for index in 0..Profile::HEADS {
            let head = Head::of(index);
            let layout = BodyParts::layout(index, 1.);
            assert!(layout.chin < layout.mouth && layout.mouth < layout.nostrils);
            assert!(layout.nostrils < layout.eyes && layout.eyes < layout.brow);
            assert!(layout.brow < layout.hairline && layout.hairline < layout.foot + layout.span);
            for grain in Grain::ALL {
                let mesh = head.mesh(grain);
                let points = mesh
                    .attribute(Mesh::ATTRIBUTE_POSITION)
                    .unwrap()
                    .as_float3()
                    .unwrap();
                let normals = mesh
                    .attribute(Mesh::ATTRIBUTE_NORMAL)
                    .unwrap()
                    .as_float3()
                    .unwrap();
                let VertexAttributeValues::Float32x2(uv) =
                    mesh.attribute(Mesh::ATTRIBUTE_UV_0).unwrap()
                else {
                    panic!()
                };
                let point = |height: f32, column: usize| {
                    let row = points
                        .chunks(grain.head_sides + 1)
                        .position(|r| (r[0][1] - height).abs() < 0.00001)
                        .unwrap();
                    let at = row * (grain.head_sides + 1) + column;
                    assert_eq!(
                        normals[row * (grain.head_sides + 1)],
                        normals[row * (grain.head_sides + 1) + grain.head_sides]
                    );
                    assert!((uv[at][0] * grain.head_sides as f32 - column as f32).abs() < 0.001);
                    points[at]
                };
                let front = grain.head_sides / 4;
                let eye = front + (0.43 * grain.head_sides as f32 / TAU).round() as usize;
                assert!(point(0.103, front)[2] > point(layout.eyes, eye)[2] + 0.020);
                assert!(point(layout.brow, eye)[2] > point(layout.eyes, eye)[2]);
                assert!(point(0.037, front)[2] > point(0.055, front)[2]);
                assert!(point(0.037, front)[2] > point(0.005, front)[2] + 0.020);
                assert!(point(0.111, 0)[0] > point(0.062, 0)[0]);
                assert!(point(0.062, 0)[0] > point(0.028, 0)[0]);
                assert!((point(layout.foot, 0)[0] - 0.061).abs() < 0.0001);
                assert!(normals.iter().all(|n| Vec3::from(*n).is_normalized()));
                for y in [0.188, 0.195, 0.216, 0.232] {
                    assert_eq!(head.width(y), Head::of(0).width(y));
                }
            }
        }
    }
}
