//! A daylight sky carried with the lens, outside the shadow pass.

use crate::art::textures::Textures;
use crate::render::Held;
use crate::render::asset::Handle as Shared;
use crate::render::batch::{DrawList, Object};
use crate::render::geometry::Geometry;
use crate::render::material::Material as Finish;
use crate::render::mesh::Mesh as GeometryData;
use crate::render::surface::Surface;
use crate::render::upload::Map;
use crate::scene::pitch::Pitch;
use glam::{Mat4, Quat, Vec3};
use std::f32::consts::FRAC_PI_2;
use wasm_bindgen::JsValue;

pub struct Sky;

impl Sky {
    /// How far off the lens the dome sits.
    ///
    /// It is not a distance to anything — the dome is carried by the camera, so
    /// this only has to clear the scene and stay inside the far plane. The
    /// stands are at most ~110 m from a lens that may itself be 200 m out, and
    /// the projection's far plane is 1000 m; 400 sits comfortably between.
    const RADIUS: f32 = 400.0;
}

pub struct Dome {
    pub draws: DrawList,
    shell: Object,
}

impl Dome {
    pub fn new(surface: &Surface) -> Result<Self, JsValue> {
        let gradient = Map::upload(surface, Held::Sheets, Textures::sky_map(Pitch::SUN))?;
        let shell = Shared::new(Finish {
            albedo: Some(gradient),
            unlit: true,
            fog: false,
            double_sided: true,
            casts_shadow: false,
            receives_shadow: false,
            ..Default::default()
        });
        let mut draws = DrawList::default();
        let geometry = Geometry::upload(surface, Held::Ground, &GeometryData::sphere(32, 24), &[])?;
        let shell = draws.add(geometry, shell, Self::centred(Vec3::ZERO), [1.; 4]);
        Ok(Self { draws, shell })
    }

    fn centred(eye: Vec3) -> Mat4 {
        Mat4::from_scale_rotation_translation(
            Vec3::splat(Sky::RADIUS),
            Quat::from_rotation_x(-FRAC_PI_2),
            eye,
        )
    }

    pub fn follow(&mut self, eye: Vec3) {
        self.draws.set(self.shell, Self::centred(eye), [1.; 4]);
    }
}
