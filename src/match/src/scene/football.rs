use crate::art::textures::Textures;
use crate::players::actors::Actors;
use crate::render::Held;
use crate::render::asset::Handle;
use crate::render::batch::{DrawList, Object};
use crate::render::geometry::Geometry;
use crate::render::material::Material;
use crate::render::mesh::Mesh;
use crate::render::shadow::Contact;
use crate::render::surface::Surface;
use crate::render::upload::Map;
use glam::{Mat4, Quat, Vec3};
use wasm_bindgen::JsValue;

pub struct Football {
    pub draws: DrawList,
    pub patch: DrawList,
    ball: Object,
    shadow: Object,
}

impl Football {
    pub fn new(surface: &Surface) -> Result<Self, JsValue> {
        let skin = Handle::new(Material {
            albedo: Some(Map::upload(surface, Held::Sheets, Textures::ball())?),
            emission: [0.08; 3],
            roughness: 0.6,
            ..Default::default()
        });
        let mesh = Geometry::upload(surface, Held::Ground, &Mesh::sphere(16, 10), &[])?;
        let mut draws = DrawList::default();
        let ball = draws.add(mesh, skin, Mat4::IDENTITY, [1.; 4]);
        let mut patch = DrawList::default();
        let (disc, material) = Contact::patch(surface)?;
        let shadow = patch.add(disc, material, Mat4::IDENTITY, [1.; 4]);
        let mut football = Self {
            draws,
            patch,
            ball,
            shadow,
        };
        football.place(Vec3::ZERO, Quat::IDENTITY);
        Ok(football)
    }

    pub(crate) fn centre(drawn: Vec3) -> Vec3 {
        drawn + Vec3::Y * Actors::BALL_RADIUS
    }

    pub fn place(&mut self, drawn: Vec3, rotation: Quat) {
        let centre = Self::centre(drawn);
        let model = Mat4::from_scale_rotation_translation(
            Vec3::splat(Actors::BALL_RADIUS),
            rotation,
            centre,
        );
        self.draws.set(self.ball, model, [1.; 4]);
        self.patch
            .set(self.shadow, Contact::ball(drawn).matrix(), [1.; 4]);
    }
}
