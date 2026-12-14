#![cfg_attr(not(test), forbid(clippy::too_many_lines))]
#![cfg_attr(test, allow(clippy::too_many_lines))]

use glam::{Mat4, UVec2, Vec2, Vec3};
use match_viewer::render::Stencil;
use match_viewer::render::asset::Handle;
use match_viewer::render::batch::DrawList;
use match_viewer::render::geometry::Geometry;
use match_viewer::render::material::Material;
use match_viewer::render::mesh::{Attribute, Indices, Mesh};
use match_viewer::render::overlay::{Bounds, Icon, Overlay, Quads, Text};
use match_viewer::render::program::{Link, Program, Source};
use match_viewer::render::surface::{Canvas, Surface};
use match_viewer::render::target::Targets;
use match_viewer::render::texture::{Encoding, Texture};
use match_viewer::render::upload::Map;
use match_viewer::render::{Footprint, Held, Stage};
use wasm_bindgen::prelude::*;
use web_sys::{OffscreenCanvas, WebGl2RenderingContext as Gl};

#[path = "webgl/audio.rs"]
mod audio;
#[path = "webgl/stadium.rs"]
mod stadium;
#[path = "webgl/swatches.rs"]
mod swatches;

#[wasm_bindgen]
pub struct WebGlReview {
    surface: Surface,
    job: Option<Link>,
}

#[wasm_bindgen]
impl WebGlReview {
    #[wasm_bindgen(constructor)]
    pub fn new(target: JsValue, parallel: bool) -> Result<Self, JsValue> {
        let canvas = if target.is_instance_of::<OffscreenCanvas>() {
            Canvas::Worker(target.dyn_into()?)
        } else {
            Canvas::Page(target.dyn_into()?)
        };
        let surface = Surface::open(canvas, parallel)?;
        Ok(Self { surface, job: None })
    }

    pub fn parallel(&self) -> bool {
        self.surface.parallel
    }

    pub fn link(&mut self, bad: bool) -> Result<(), JsValue> {
        self.job = Some(Link::start(
            &self.surface,
            Source {
                label: "surface review",
                vertex: Self::VERTEX,
                fragment: if bad {
                    "#version 300 es\ninvalid"
                } else {
                    Self::FRAGMENT
                },
            },
        )?);
        Ok(())
    }

    pub fn cancel(&mut self) {
        self.job = None;
    }

    pub fn compose(&mut self) -> Result<(), JsValue> {
        self.job = Some(Link::start(&self.surface, Targets::COMPOSE)?);
        Ok(())
    }

    pub fn captions(&mut self) -> Result<(), JsValue> {
        self.job = Some(Link::start(&self.surface, Quads::SOURCE)?);
        Ok(())
    }

    pub fn shirt(&self, text: &str) -> Vec<u8> {
        Stencil::mask(text, 176, 40, 0.94, 0.88)
    }

    pub fn inspect_captions(&mut self) -> Result<bool, JsValue> {
        let Some(program) = self.job.as_mut().ok_or("canceled")?.poll()? else {
            return Ok(false);
        };
        self.job = None;
        let surface = &self.surface;
        let gl = &surface.gl;
        let mut quads = Quads::new(surface)?;
        let mut overlay = Overlay::default();
        let ink = [0.99, 0.99, 1., 1.];
        for (i, density) in [1, 2, 1, 1].into_iter().enumerate() {
            let (w, h) = (440 * density, 164 * density);
            surface.canvas.resize(w, h);
            gl.viewport(0, 0, w as i32, h as i32);
            gl.clear_color(0.06, 0.10, 0.16, 1.);
            gl.clear(Gl::COLOR_BUFFER_BIT);
            overlay.begin(Vec2::new(440., 164.), w, h);
            for (row, label) in [
                "João Conceição · Müller",
                "Андрей Шевченко",
                "Łukasz Piszczek · Test \u{10ffff}",
            ]
            .into_iter()
            .enumerate()
            {
                let area = Bounds::new(10., 6. + row as f32 * 36., 420., 32.);
                overlay.rect(area, [0.06, 0.38, 0.50, 1.], 6.);
                overlay.label(area, label, Text::new(22., ink));
            }
            for (index, icon) in [
                Icon::Play,
                Icon::Pause,
                Icon::Goal,
                Icon::Chance,
                Icon::Change,
                Icon::Up,
                Icon::Down,
            ]
            .into_iter()
            .enumerate()
            {
                overlay.icon(
                    Bounds::new(24. + 60. * index as f32, 120., 32., 32.),
                    icon,
                    ink,
                );
            }
            if (overlay.pending() == 0) != (i == 3) {
                return Err("unexpected glyph cache invalidation".into());
            }
            quads.draw(surface, &program, &mut overlay)?;
            surface.check("reviewing captions")?;
        }
        Ok(true)
    }

    pub fn inspect_targets(&mut self) -> Result<bool, JsValue> {
        let Some(program) = self.job.as_mut().ok_or("canceled")?.poll()? else {
            return Ok(false);
        };
        self.job = None;
        let surface = &self.surface;
        let gl = &surface.gl;
        let mut quality = surface.quality(Footprint::Roomy);
        let mut stage = Stage::new(&quality, None);
        let mut targets = Targets::default();
        for (width, height, samples) in [(64, 64, 4), (96, 54, 4), (96, 54, 1), (96, 54, 1)] {
            surface.canvas.resize(width, height);
            if samples == 1 {
                quality.confirm_device("Intel(R) UHD Graphics 620");
            }
            if samples != quality.samples() {
                return Err("wrong sample count".into());
            }
            targets.fit(surface, &mut stage, &quality, 0., 0.)?;
            if stage.size() != UVec2::new(width, height)
                || targets.fit(surface, &mut stage, &quality, 0., 0.)?
            {
                return Err("unexpected target recreation".into());
            }
            gl.clear_color(0., 1., 0., 1.);
            targets.begin()?;
            targets.begin_overlay()?;
            // Half red over green, blended in linear light and encoded once.
            gl.clear_color(0.5, 0., 0., 0.5);
            gl.clear(Gl::COLOR_BUFFER_BIT);
            targets.compose(&program)?;
            let mut pixel = [0; 4];
            gl.read_pixels_with_opt_u8_array(
                width as i32 - 1,
                height as i32 - 1,
                1,
                1,
                Gl::RGBA,
                Gl::UNSIGNED_BYTE,
                Some(&mut pixel),
            )?;
            if pixel[0].abs_diff(188) > 2 || pixel[1].abs_diff(188) > 2 || pixel[2..] != [0, 255] {
                return Err(format!("wrong linear overlay at the canvas edge: {pixel:?}").into());
            }
        }
        let handheld = surface.quality(Footprint::Handheld);
        let mut small = Stage::new(&handheld, Some(0.001296));
        targets.fit(surface, &mut small, &handheld, 0., 0.)?;
        if small.size() != UVec2::new(48, 28) {
            return Err("diagnostic scale was ignored".into());
        }
        targets.begin()?;
        targets.compose(&program)?;
        gl.use_program(None);
        surface.check("reviewing targets")?;
        Ok(true)
    }

    pub fn poll(&mut self) -> Result<bool, JsValue> {
        let job = self.job.as_mut().ok_or("canceled")?;
        let Some(program) = job.poll()? else {
            return Ok(false);
        };
        self.job = None;
        self.draw(program)?;
        Ok(true)
    }
}

impl WebGlReview {
    const VERTEX: &str = r#"#version 300 es
uniform float depth;
uniform bool instanced;
layout(location=0) in vec3 position;
layout(location=7) in mat4 model;
out vec2 uv;
void main(){
    uv = vec2((gl_VertexID << 1) & 2, gl_VertexID & 2);
    gl_Position=instanced ? model * vec4(position,1.0) : vec4(uv*2.0-1.0,depth,1.0);
}"#;

    const FRAGMENT: &str = r#"#version 300 es
precision highp float;
in vec2 uv;
uniform sampler2D sheet;
uniform bool behind;
out vec4 outColor;
void main(){
    outColor=behind ? vec4(1,0,0,1) : texture(sheet,uv);
}"#;

    fn draw(&self, program: Program) -> Result<(), JsValue> {
        let gl = &self.surface.gl;
        program.bind();
        let texture = Texture::new(2, 1, Encoding::Linear, vec![0, 255, 0, 255, 0, 0, 255, 255])?;
        let map = Map::new(&self.surface, Held::Sheets, &texture)?;
        map.bind(0);
        let depth = program.uniform("depth")?;
        let behind = program.uniform("behind")?;
        gl.uniform1i(Some(&program.uniform("sheet")?), 0);
        gl.viewport(0, 0, gl.drawing_buffer_width(), gl.drawing_buffer_height());
        gl.enable(Gl::DEPTH_TEST);
        gl.depth_func(Gl::LESS);
        gl.clear_depth(1.);
        gl.clear_color(0., 0., 0., 1.);
        gl.clear(Gl::COLOR_BUFFER_BIT | Gl::DEPTH_BUFFER_BIT);
        for (z, far) in [(-0.5, 0), (0.5, 1)] {
            gl.uniform1f(Some(&depth), z);
            gl.uniform1i(Some(&behind), far);
            gl.draw_arrays(Gl::TRIANGLES, 0, 3);
        }
        let mut pixel = [0; 4];
        for (x, expected) in [
            (0, [0, 255, 0, 255]),
            (gl.drawing_buffer_width() - 1, [0, 0, 255, 255]),
        ] {
            gl.read_pixels_with_opt_u8_array(
                x,
                0,
                1,
                1,
                Gl::RGBA,
                Gl::UNSIGNED_BYTE,
                Some(&mut pixel),
            )?;
            if pixel != expected {
                return Err(format!("pixel {x} was {pixel:?}").into());
            }
        }
        gl.uniform1i(Some(&program.uniform("instanced")?), 1);
        self.batches()?;
        gl.use_program(None);
        self.surface.check("drawing the review surface")
    }

    fn batches(&self) -> Result<(), JsValue> {
        let surface = &self.surface;
        let mesh = Mesh {
            positions: vec![[-0.2, -0.2, 0.], [0.2, -0.2, 0.], [0., 0.2, 0.]],
            indices: Some(Indices::new(vec![0, 1, 2])),
            ..Mesh::default()
        };
        let geometry = Geometry::upload(surface, Held::Ground, &mesh, &[Attribute::Position])?;
        let other = Geometry::upload(surface, Held::Ground, &mesh, &[])?;
        let material = Handle::new(Material::default());
        let mut draws = DrawList::default();
        draws.add(geometry.clone(), material.clone(), Mat4::IDENTITY, [1.; 4]);
        let moved = draws.add(geometry.clone(), material.clone(), Mat4::IDENTITY, [1.; 4]);
        draws.add(other, material, Mat4::IDENTITY, [1.; 4]);
        for _ in 0..2 {
            draws.draw(surface, Held::Ground, |_| Ok(()))?;
        }
        geometry.positions(2, &[[0., 0.4, 0.]])?;
        if geometry.positions(3, &[[0., 0., 0.]]).is_ok() {
            return Err("unbounded vertex update".into());
        }
        draws.set(moved, Mat4::from_translation(Vec3::Y * 0.2), [1.; 4]);
        draws.draw(surface, Held::Ground, |_| Ok(()))?;
        Ok(())
    }
}
