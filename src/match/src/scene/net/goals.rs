use super::{Net, Netting, Textures};
use crate::recording::loader::Recording;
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
    nets: Vec<(Net, Vec<Handle<Geometry>>)>,
    samples: Vec<(f64, Vec3)>,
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
        let mut nets = Vec::with_capacity(2);
        for side in [-1., 1.] {
            for transform in Netting::posts(side) {
                frames.add(post.clone(), frame.clone(), transform, [1.; 4]);
            }
            let (netting, meshes) = Net::new(side);
            let mut geometry = Vec::with_capacity(meshes.len());
            for (panel, mesh) in netting.panels.iter().zip(meshes) {
                let handle =
                    Geometry::upload(surface, Held::Ground, &mesh, &[Attribute::Position])?;
                cords.add(
                    handle.clone(),
                    net.clone(),
                    Mat4::from_translation(panel.origin),
                    [1.; 4],
                );
                geometry.push(handle);
            }
            nets.push((netting, geometry));
        }
        Ok(Self {
            frames,
            cords,
            nets,
            samples: Vec::new(),
        })
    }

    pub(crate) fn follow(
        &mut self,
        recording: &Recording,
        drawn: Option<Vec3>,
    ) -> Result<usize, JsValue> {
        self.ripple(drawn, Netting::history(recording))
    }

    /// The path ends at the playhead. Times are in match milliseconds.
    pub fn ripple(
        &mut self,
        drawn: Option<Vec3>,
        samples: impl IntoIterator<Item = (f64, Vec3)>,
    ) -> Result<usize, JsValue> {
        self.samples.clear();
        if drawn.is_some() {
            self.samples.extend(samples);
        }
        let mut writes = 0;
        for (net, geometry) in &mut self.nets {
            let changed = net.update(drawn, &self.samples);
            for (i, handle) in geometry.iter().enumerate() {
                if changed[i] {
                    handle.positions(0, &net.panels[i].positions)?;
                    writes += 1;
                }
            }
        }
        Ok(writes)
    }
}
