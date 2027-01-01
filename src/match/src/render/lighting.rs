use super::material::{Alpha, Grass, Material};
use super::program::{Program, Source};
use super::shadow::{SUN, Shadow};
use super::surface::Surface;
use super::tone::Tone;
use super::upload::Map;
use glam::{Mat4, UVec2, Vec3};
use wasm_bindgen::JsValue;
use web_sys::WebGl2RenderingContext as Gl;

pub struct Lighting {
    pub program: Program,
    tone: Tone,
}

impl Lighting {
    pub const SOURCE: Source<'static> = Source {
        label: "stadium daylight",
        vertex: include_str!("shaders/scene.vert"),
        fragment: include_str!("shaders/scene.frag"),
    };

    pub fn new(surface: &Surface, program: Program) -> Result<Self, JsValue> {
        Ok(Self {
            program,
            tone: Tone::new(surface)?,
        })
    }

    pub fn begin(
        &self,
        surface: &Surface,
        size: UVec2,
        projection: Mat4,
        eye: Vec3,
        shadow: Option<&Shadow>,
    ) -> Result<(), JsValue> {
        let gl = &surface.gl;
        let p = &self.program;
        p.bind();
        for (name, value) in [
            ("albedo", 0),
            ("relief", 1),
            ("fabric", 2),
            ("tone", 3),
            ("sunDepth", 4),
            ("turfDetail", 5),
            ("skinned", 0),
        ] {
            gl.uniform1i(Some(&p.uniform(name)?), value);
        }
        self.tone.bind(3);
        gl.uniform3fv_with_f32_array(Some(&p.uniform("sun")?), &(-SUN.normalize()).to_array());
        gl.uniform3fv_with_f32_array(Some(&p.uniform("eye")?), &eye.to_array());
        // The length of the vertical projection row is cot(vertical FOV / 2).
        let pixel_scale = 2. / (size.y as f32 * projection.row(1).truncate().length());
        gl.uniform1f(Some(&p.uniform("pixelScale")?), pixel_scale);
        gl.uniform_matrix4fv_with_f32_array(
            Some(&p.uniform("viewProjection")?),
            false,
            &projection.to_cols_array(),
        );
        if let Some(shadow) = shadow {
            shadow.bind(gl, p)?;
        } else {
            gl.uniform1f(Some(&p.uniform("shadowTexel")?), 0.);
        }
        gl.active_texture(Gl::TEXTURE0);
        Ok(())
    }

    pub fn material(&self, gl: &Gl, m: &Material<Map>, samples: u32) -> Result<(), JsValue> {
        let p = &self.program;
        let mut flags = 0;
        gl.uniform1i(Some(&p.uniform("instanceUv")?), i32::from(m.instance_uv));
        for (i, map) in [&m.albedo, &m.normal, &m.fabric].into_iter().enumerate() {
            if let Some(map) = map {
                map.bind(i as u32);
                flags |= 1 << i;
            }
        }
        if let Some(grass) = &m.grass {
            let seed = match grass {
                Grass::Ground { detail, seed } => {
                    detail.bind(5);
                    flags |= 1024;
                    seed
                }
                Grass::Blades { seed } => {
                    flags |= 4096;
                    seed
                }
            };
            gl.uniform1ui(Some(&p.uniform("grassSeed")?), *seed);
        }
        if m.unlit {
            flags |= 8;
        }
        if m.double_sided {
            gl.disable(Gl::CULL_FACE);
        } else {
            gl.enable(Gl::CULL_FACE);
        }
        if !m.receives_shadow {
            flags |= 64;
        }
        if m.emission_from_albedo {
            flags |= 128;
        }
        if !m.fog {
            flags |= 256;
        }
        gl.uniform2fv_with_f32_array(Some(&p.uniform("uvScale")?), &m.uv_scale);
        let coverage = m.alpha == Alpha::Coverage && samples > 1;
        if coverage {
            gl.enable(Gl::SAMPLE_ALPHA_TO_COVERAGE);
            flags |= 16 | 512;
        } else {
            gl.disable(Gl::SAMPLE_ALPHA_TO_COVERAGE);
        }
        let stroke = m.alpha == Alpha::Stroke;
        if stroke {
            flags |= 2048;
        }
        if m.alpha.blended() {
            flags |= 16;
            gl.enable(Gl::BLEND);
            // Leave the uncovered fraction in scene alpha so FXAA can
            // skip pixels already filtered by the stroke shader.
            gl.blend_func_separate(
                Gl::SRC_ALPHA,
                Gl::ONE_MINUS_SRC_ALPHA,
                if stroke { Gl::ZERO } else { Gl::ONE },
                Gl::ONE_MINUS_SRC_ALPHA,
            );
            gl.depth_mask(false);
        } else {
            gl.disable(Gl::BLEND);
            gl.depth_mask(true);
        }
        let cutoff = match m.alpha {
            Alpha::Mask(value) => value,
            Alpha::Coverage if !coverage => 0.5,
            Alpha::Stroke => 0.5 / 255.,
            _ => -1.,
        };
        gl.uniform1f(Some(&p.uniform("cutoff")?), cutoff);
        gl.uniform1i(Some(&p.uniform("flags")?), flags);
        gl.uniform3f(
            Some(&p.uniform("finish")?),
            m.roughness,
            m.metallic,
            m.reflectance,
        );
        gl.uniform4fv_with_f32_array(Some(&p.uniform("baseColor")?), &m.color);
        gl.uniform3fv_with_f32_array(Some(&p.uniform("emission")?), &m.emission);
        Ok(())
    }
}
