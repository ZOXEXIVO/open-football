use super::mesh::{Indices, Mesh};
use glam::Vec3;
use std::f32::consts::{PI, TAU};

impl Mesh {
    /// Unit height and radius, axis along Y. The caps have separate
    /// vertices to keep their edges sharp.
    pub fn cylinder(sides: u32) -> Self {
        assert!(sides >= 3);
        let mut mesh = Self::default();
        let mut faces = Vec::new();
        for index in 0..=sides {
            let u = index as f32 / sides as f32;
            let (z, x) = (TAU * u).sin_cos();
            for y in [-0.5, 0.5] {
                mesh.positions.push([x, y, z]);
                mesh.normals.push([x, 0., z]);
                mesh.uv.push([u, 0.5 - y]);
            }
            if index > 0 {
                let v = 2 * index;
                faces.extend([v - 2, v - 1, v, v, v - 1, v + 1]);
            }
        }
        for sign in [-1., 1.] {
            let start = mesh.positions.len() as u32;
            for k in 0..sides {
                let (z, x) = (-sign * TAU * (k as f32 / sides as f32)).sin_cos();
                mesh.positions.push([x, 0.5 * sign, z]);
                mesh.normals.push([0., sign, 0.]);
                mesh.uv.push([0.5 + 0.5 * x, 0.5 + 0.5 * z]);
                if k >= 2 {
                    faces.extend([start, start + k - 1, start + k]);
                }
            }
        }
        mesh.indices = Some(Indices::new(faces));
        mesh
    }

    /// Longitude starts on +X and the poles lie on Z. Duplicate the seam
    /// so texture coordinates can span the last sector without wrapping.
    pub fn sphere(sectors: u32, stacks: u32) -> Self {
        assert!(sectors >= 3 && stacks >= 2);
        let mut mesh = Self::default();
        let mut faces = Vec::new();
        for row in 0..=stacks {
            let v = row as f32 / stacks as f32;
            let (z, radius) = (PI * (0.5 - v)).sin_cos();
            for col in 0..=sectors {
                let u = col as f32 / sectors as f32;
                let (s, c) = (TAU * u).sin_cos();
                let vertex = [c * radius, s * radius, z];
                mesh.positions.push(vertex);
                mesh.normals.push(vertex);
                mesh.uv.push([u, v]);
                if col == sectors || row == stacks {
                    continue;
                }
                let a = row * (sectors + 1) + col;
                let b = a + sectors + 1;
                if row > 0 {
                    faces.extend([a, b, a + 1]);
                }
                if row + 1 < stacks {
                    faces.extend([a + 1, b, b + 1]);
                }
            }
        }
        mesh.indices = Some(Indices::new(faces));
        mesh
    }

    /// XY plane facing +Z with the top row of the painted sheet at the top.
    pub fn panel() -> Self {
        Self {
            positions: vec![
                [-0.5, -0.5, 0.],
                [0.5, -0.5, 0.],
                [0.5, 0.5, 0.],
                [-0.5, 0.5, 0.],
            ],
            normals: vec![[0., 0., 1.]; 4],
            uv: vec![[0., 1.], [1., 1.], [1., 0.], [0., 0.]],
            indices: Some(Indices::Short(vec![0, 1, 2, 0, 2, 3])),
            ..Self::default()
        }
    }

    /// The stadium uses the same unit box for boards, rails and trim.
    pub fn cuboid() -> Self {
        let mut mesh = Self::default();
        let mut indices = Vec::with_capacity(36);
        for (normal, up) in [
            (Vec3::Z, Vec3::Y),
            (Vec3::NEG_Z, Vec3::Y),
            (Vec3::X, Vec3::Y),
            (Vec3::NEG_X, Vec3::Y),
            (Vec3::Y, Vec3::NEG_Z),
            (Vec3::NEG_Y, Vec3::Z),
        ] {
            let right = up.cross(normal);
            let start = mesh.positions.len() as u16;
            for (x, y) in [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)] {
                mesh.positions
                    .push(((normal + right * x + up * y) * 0.5).to_array());
                mesh.normals.push(normal.to_array());
                mesh.uv.push([(x + 1.) * 0.5, (1. - y) * 0.5]);
            }
            indices.extend([0, 1, 2, 0, 2, 3].map(|i| start + i));
        }
        mesh.indices = Some(Indices::Short(indices));
        mesh
    }
}
