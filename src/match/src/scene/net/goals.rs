use super::{Actors, NetPanel, Netting, Textures};
use crate::render::Held;
use crate::render::asset::Handle;
use crate::render::batch::DrawList;
use crate::render::geometry::Geometry;
use crate::render::material::{Alpha, Material};
use crate::render::mesh::{Attribute, Mesh};
use crate::render::surface::Surface;
use crate::render::upload::Map;
use glam::{Mat4, Vec3};
use wasm_bindgen::JsValue;

pub struct Goals {
    pub frames: DrawList,
    pub cords: DrawList,
    panels: Vec<(NetPanel, Handle<Geometry>)>,
    positions: Vec<[f32; 3]>,
}

impl Goals {
    pub fn new(surface: &Surface) -> Result<Self, JsValue> {
        let post = Geometry::upload(surface, Held::Ground, &Mesh::cylinder(32), &[])?;
        let frame = Handle::new(Material {
            color: Material::<Map>::srgb([0.97; 3]),
            ..Default::default()
        });
        let net = Handle::new(Material {
            color: Material::<Map>::srgb([0.88, 0.90, 0.92]),
            albedo: Some(Map::upload(surface, Held::Sheets, Textures::cords())?),
            alpha: Alpha::Blend,
            unlit: true,
            double_sided: true,
            casts_shadow: false,
            ..Default::default()
        });
        let mut frames = DrawList::default();
        let mut cords = DrawList::default();
        let mut panels = Vec::with_capacity(8);
        let mut largest = 0;
        for side in [-1., 1.] {
            for transform in Netting::posts(side) {
                frames.add(post.clone(), frame.clone(), transform, [1.; 4]);
            }
            for (panel, mesh) in Netting::panels(side) {
                largest = largest.max(mesh.positions.len());
                let geometry =
                    Geometry::upload(surface, Held::Ground, &mesh, &[Attribute::Position])?;
                cords.add(
                    geometry.clone(),
                    net.clone(),
                    Mat4::from_translation(panel.origin),
                    [1.; 4],
                );
                panels.push((panel, geometry));
            }
        }
        Ok(Self {
            frames,
            cords,
            panels,
            positions: vec![[0.; 3]; largest],
        })
    }

    pub fn ripple(&mut self, position: Vec3, delta: f32, seeked: bool) -> Result<usize, JsValue> {
        if delta <= 0. && !seeked {
            return Ok(0);
        }
        let contact = Netting::inside_a_goal(position).then_some(position);
        let mut writes = 0;
        for (panel, geometry) in &mut self.panels {
            if panel.absorb(contact, Actors::BALL_RADIUS, delta.min(0.1)) {
                let positions = &mut self.positions[..panel.rest.len()];
                panel.shape(positions);
                geometry.positions(0, positions)?;
                writes += 1;
            }
        }
        Ok(writes)
    }
}
