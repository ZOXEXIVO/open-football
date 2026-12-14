use super::focus::FocusRing;
use crate::render::Held;
use crate::render::asset::Handle;
use crate::render::batch::{DrawList, Object};
use crate::render::geometry::Geometry;
use crate::render::material::{Alpha, Material};
use crate::render::mesh::{Indices, Mesh};
use crate::render::surface::Surface;
use crate::render::upload::Map;
use glam::Mat4;
use std::f32::consts::TAU;
use wasm_bindgen::JsValue;

pub struct Ring {
    pub draws: DrawList,
    disc: Object,
}
impl Ring {
    pub fn new(surface: &Surface) -> Result<Self, JsValue> {
        let mut draws = DrawList::default();
        let geometry = Geometry::upload(surface, Held::Ground, &Self::mesh(), &[])?;
        let mut color = Material::<Map>::srgb([0.36, 0.78, 1.]);
        color[3] = 0.92;
        let material = Handle::new(Material {
            color,
            unlit: true,
            alpha: Alpha::Blend,
            casts_shadow: false,
            ..Material::default()
        });
        let disc = draws.add(geometry, material, Mat4::IDENTITY, [1.; 4]);
        Ok(Self { draws, disc })
    }
    pub fn place(&mut self, model: Mat4) {
        self.draws.set(self.disc, model, [1.; 4]);
    }
    fn mesh() -> Mesh {
        let mut mesh = Mesh::default();
        let mut indices = Vec::new();
        const SIDES: u32 = 32;
        for side in 0..SIDES {
            let (y, x) = (TAU * side as f32 / SIDES as f32).sin_cos();
            for radius in [FocusRing::RADIUS - FocusRing::BAND, FocusRing::RADIUS] {
                mesh.positions.push([x * radius, y * radius, 0.]);
                mesh.normals.push([0., 0., 1.]);
            }
            let a = side * 2;
            let b = (side + 1) % SIDES * 2;
            indices.extend([a, a + 1, b + 1, a, b + 1, b]);
        }
        mesh.indices = Some(Indices::new(indices));
        mesh
    }
}
