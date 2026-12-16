use super::{
    DrawList, Footprint, Geometry, Handle, Held, Indices, Link, Map, Mat4, Material, Mesh, Program,
    Stage, Surface, Targets, Vec3, WebGlReview,
};
use glam::camera::rh::{proj::opengl::perspective, view::look_at_mat4};
use match_viewer::render::Tier;
use match_viewer::render::lighting::Lighting;
use match_viewer::render::shadow::{SUN, Shadow};
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub struct Swatches {
    surface: Surface,
    daylight: Link,
    caster: Link,
    finish: Link,
    compose: Option<Program>,
    program: Option<Program>,
}

#[wasm_bindgen]
impl Swatches {
    #[wasm_bindgen(constructor)]
    pub fn new(target: JsValue) -> Result<Self, JsValue> {
        let surface = WebGlReview::new(target, true)?.surface;
        let daylight = Link::start(&surface, Lighting::SOURCE)?;
        let caster = Link::start(&surface, Shadow::SOURCE)?;
        let finish = Link::start(&surface, Targets::COMPOSE)?;
        Ok(Self {
            finish,
            compose: None,
            surface,
            daylight,
            caster,
            program: None,
        })
    }

    pub fn poll(&mut self) -> Result<bool, JsValue> {
        if self.compose.is_none() {
            self.compose = self.finish.poll()?;
        }
        let Some(compose) = &self.compose else {
            return Ok(false);
        };
        if self.program.is_none() {
            self.program = self.daylight.poll()?;
        }
        let Some(_) = self.program else {
            return Ok(false);
        };
        let Some(caster) = self.caster.poll()? else {
            return Ok(false);
        };
        let surface = &self.surface;
        let daylight = Lighting::new(surface, self.program.take().ok_or("missing daylight")?)?;
        let (mut tiles, mut blocker) = Self::model(surface)?;
        let gl = &surface.gl;
        let mut shadow = None;
        Shadow::fit(&mut shadow, surface, Tier::Multisampled, 4096)?;
        let sun = shadow.as_ref().ok_or("missing sun map")?;
        sun.begin(gl, &caster)?;
        Shadow::draw(surface, &caster, &mut tiles, Held::Ground)?;
        Shadow::draw(surface, &caster, &mut blocker, Held::Ground)?;
        surface.check("shadow pass")?;
        let mut targets = Targets::default();
        let quality = surface.quality(Footprint::Roomy);
        targets.fit(surface, &mut Stage::new(&quality, None), &quality, 0., 0.)?;
        let size = targets.begin()?;
        let eye = Vec3::Y * 4.;
        let projection = perspective(2. * 0.25f32.atan(), 3., 0.24, 1000.)
            * look_at_mat4(eye, Vec3::ZERO, Vec3::NEG_Z);
        daylight.begin(surface, size, projection, eye, Some(sun))?;
        tiles.draw(surface, Held::Ground, |m| {
            daylight.material(gl, m, quality.samples())
        })?;
        targets.compose(compose)?;
        surface.check("daylight pass")?;
        Shadow::fit(&mut shadow, surface, Tier::Multisampled, 2048)?;
        Shadow::fit(&mut shadow, surface, Tier::PostProcessed, 4096)?;
        surface.check("shadow downgrade")?;
        Ok(true)
    }
}

impl Swatches {
    fn model(surface: &Surface) -> Result<(DrawList, DrawList), JsValue> {
        let mesh = Mesh {
            positions: vec![
                [-0.6, 0., -1.05],
                [-0.6, 0., 1.05],
                [0.6, 0., 1.05],
                [0.6, 0., -1.05],
            ],
            normals: vec![[0., 1., 0.]; 4],
            indices: Some(Indices::new(vec![0, 1, 2, 0, 2, 3])),
            ..Default::default()
        };
        let tile = Geometry::upload(surface, Held::Ground, &mesh, &[])?;
        let mut tiles = DrawList::default();
        for (i, (rgb, roughness, reflectance)) in [
            ([0.93, 0.95, 0.96], 0.84, 0.35),
            ([0.02, 0.19, 0.49], 0.84, 0.35),
            ([0.84, 0.56, 0.41], 0.62, 0.35),
            ([0.91, 0.91, 0.81], 0.9, 0.5),
            ([0.24, 0.5, 0.17], 0.92, 0.11),
        ]
        .into_iter()
        .enumerate()
        {
            let material = Material {
                color: Material::<Map>::srgb(rgb),
                roughness,
                reflectance,
                ..Default::default()
            };
            tiles.add(
                tile.clone(),
                Handle::new(material),
                Mat4::from_translation(Vec3::X * (i as f32 - 2.) * 1.2),
                [1.; 4],
            );
        }
        let mut blocker = DrawList::default();
        let mask = Mat4::from_translation(-5. * SUN + Vec3::Z * 1.2)
            * Mat4::from_scale(Vec3::new(9. / 1.2, 1., 2.4 / 2.1));
        blocker.add(
            tile,
            Handle::new(Material {
                double_sided: true,
                ..Default::default()
            }),
            mask,
            [1.; 4],
        );
        Ok((tiles, blocker))
    }
}
