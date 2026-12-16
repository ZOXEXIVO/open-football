use super::asset::Allocation;
use super::program::{Program, Source};
use super::surface::Surface;
use super::{Held, Quality, Stage};
use glam::UVec2;
use wasm_bindgen::JsValue;
use web_sys::{WebGl2RenderingContext as Gl, WebGlFramebuffer, WebGlRenderbuffer, WebGlTexture};

pub(super) struct Framebuffer {
    gl: Gl,
    object: WebGlFramebuffer,
}

impl Framebuffer {
    pub fn new(gl: &Gl) -> Result<Self, JsValue> {
        let object = gl
            .create_framebuffer()
            .ok_or("Could not allocate a framebuffer")?;
        let target = Self {
            gl: gl.clone(),
            object,
        };
        target.bind(Gl::FRAMEBUFFER);
        Ok(target)
    }

    pub fn bind(&self, target: u32) {
        self.gl.bind_framebuffer(target, Some(&self.object));
    }

    pub fn check(&self) -> Result<(), JsValue> {
        let status = self.gl.check_framebuffer_status(Gl::FRAMEBUFFER);
        if status != Gl::FRAMEBUFFER_COMPLETE {
            return Err(format!("Incomplete replay framebuffer {status:#x}").into());
        }
        Ok(())
    }
}

impl Drop for Framebuffer {
    fn drop(&mut self) {
        self.gl.delete_framebuffer(Some(&self.object));
    }
}

struct Plane {
    gl: Gl,
    object: WebGlRenderbuffer,
    _held: Allocation,
}

impl Plane {
    fn new(
        gl: &Gl,
        size: UVec2,
        samples: u32,
        attachment: u32,
        format: u32,
    ) -> Result<Self, JsValue> {
        let object = gl
            .create_renderbuffer()
            .ok_or("Could not allocate a renderbuffer")?;
        let plane = Self {
            gl: gl.clone(),
            object,
            _held: Allocation::new(
                Held::Stage,
                size.x as usize * size.y as usize * 4 * samples as usize,
            ),
        };
        gl.bind_renderbuffer(Gl::RENDERBUFFER, Some(&plane.object));
        if samples > 1 {
            gl.renderbuffer_storage_multisample(
                Gl::RENDERBUFFER,
                samples as i32,
                format,
                size.x as i32,
                size.y as i32,
            );
            let actual = gl
                .get_renderbuffer_parameter(Gl::RENDERBUFFER, Gl::RENDERBUFFER_SAMPLES)
                .as_f64();
            if actual != Some(f64::from(samples)) {
                return Err("WebGL2 could not supply four samples".into());
            }
        } else {
            gl.renderbuffer_storage(Gl::RENDERBUFFER, format, size.x as i32, size.y as i32);
        }
        gl.framebuffer_renderbuffer(
            Gl::FRAMEBUFFER,
            attachment,
            Gl::RENDERBUFFER,
            Some(&plane.object),
        );
        Ok(plane)
    }
}

impl Drop for Plane {
    fn drop(&mut self) {
        self.gl.delete_renderbuffer(Some(&self.object));
    }
}

pub(super) struct Attachment {
    gl: Gl,
    pub object: WebGlTexture,
    _held: Allocation,
}

impl Attachment {
    pub fn new(gl: &Gl, size: UVec2, depth: bool) -> Result<Self, JsValue> {
        let object = gl
            .create_texture()
            .ok_or("Could not allocate a replay target")?;
        let (kind, format, point) = if depth {
            (Held::Shadows, Gl::DEPTH_COMPONENT24, Gl::DEPTH_ATTACHMENT)
        } else {
            (Held::Stage, Gl::SRGB8_ALPHA8, Gl::COLOR_ATTACHMENT0)
        };
        let attachment = Self {
            gl: gl.clone(),
            object,
            _held: Allocation::new(kind, size.x as usize * size.y as usize * 4),
        };
        gl.bind_texture(Gl::TEXTURE_2D, Some(&attachment.object));
        gl.tex_storage_2d(Gl::TEXTURE_2D, 1, format, size.x as i32, size.y as i32);
        for (parameter, value) in [
            (Gl::TEXTURE_MIN_FILTER, Gl::LINEAR),
            (Gl::TEXTURE_MAG_FILTER, Gl::LINEAR),
            (Gl::TEXTURE_WRAP_S, Gl::CLAMP_TO_EDGE),
            (Gl::TEXTURE_WRAP_T, Gl::CLAMP_TO_EDGE),
        ] {
            gl.tex_parameteri(Gl::TEXTURE_2D, parameter, value as i32);
        }
        if depth {
            gl.tex_parameteri(
                Gl::TEXTURE_2D,
                Gl::TEXTURE_COMPARE_MODE,
                Gl::COMPARE_REF_TO_TEXTURE as i32,
            );
            gl.tex_parameteri(Gl::TEXTURE_2D, Gl::TEXTURE_COMPARE_FUNC, Gl::LEQUAL as i32);
        }
        gl.framebuffer_texture_2d(
            Gl::FRAMEBUFFER,
            point,
            Gl::TEXTURE_2D,
            Some(&attachment.object),
            0,
        );
        gl.bind_texture(Gl::TEXTURE_2D, None);
        Ok(attachment)
    }
}

impl Drop for Attachment {
    fn drop(&mut self) {
        self.gl.delete_texture(Some(&self.object));
    }
}

struct Scene {
    size: UVec2,
    samples: u32,
    resolved: Framebuffer,
    multisample: Option<Framebuffer>,
    image: Attachment,
    _color: Option<Plane>,
    _depth: Plane,
}

impl Scene {
    fn new(surface: &Surface, size: UVec2, samples: u32) -> Result<Self, JsValue> {
        let gl = &surface.gl;
        let resolved = Framebuffer::new(gl)?;
        let image = Attachment::new(gl, size, false)?;
        resolved.check()?;
        let (multisample, color) = if samples == 4 {
            let frame = Framebuffer::new(gl)?;
            let color = Plane::new(gl, size, samples, Gl::COLOR_ATTACHMENT0, Gl::SRGB8_ALPHA8)?;
            (Some(frame), Some(color))
        } else {
            (None, None)
        };
        let depth = Plane::new(
            gl,
            size,
            samples,
            Gl::DEPTH_ATTACHMENT,
            Gl::DEPTH_COMPONENT24,
        )?;
        multisample.as_ref().unwrap_or(&resolved).check()?;
        gl.bind_framebuffer(Gl::FRAMEBUFFER, None);
        surface.check("preparing scene targets")?;
        Ok(Self {
            size,
            samples,
            resolved,
            multisample,
            image,
            _color: color,
            _depth: depth,
        })
    }

    fn resolve(&self, gl: &Gl) {
        if let Some(frame) = &self.multisample {
            frame.bind(Gl::READ_FRAMEBUFFER);
            self.resolved.bind(Gl::DRAW_FRAMEBUFFER);
            let (w, h) = (self.size.x as i32, self.size.y as i32);
            gl.blit_framebuffer(0, 0, w, h, 0, 0, w, h, Gl::COLOR_BUFFER_BIT, Gl::NEAREST);
        }
    }
}

/// A transparent, premultiplied layer at canvas resolution. Its sRGB
/// attachment blends light in linear space, including glyph antialiasing.
/// It stays independent of the scene so updating a label on a paused frame
/// never requires a copy or redraw of the stadium.
struct Display {
    size: UVec2,
    panel: Framebuffer,
    captions: Attachment,
    _canvas: Allocation,
}

impl Display {
    fn new(gl: &Gl, size: UVec2) -> Result<Self, JsValue> {
        let panel = Framebuffer::new(gl)?;
        let captions = Attachment::new(gl, size, false)?;
        panel.check()?;
        gl.bind_framebuffer(Gl::FRAMEBUFFER, None);
        Ok(Self {
            size,
            panel,
            captions,
            _canvas: Allocation::new(Held::Stage, size.x as usize * size.y as usize * 8),
        })
    }
}

#[derive(Default)]
pub struct Targets {
    scene: Option<Scene>,
    display: Option<Display>,
}

impl Targets {
    pub const COMPOSE: Source<'static> = Source {
        label: "scene composition",
        vertex: include_str!("shaders/fullscreen.vert"),
        fragment: include_str!("shaders/compose.frag"),
    };

    pub fn fit(
        &mut self,
        surface: &Surface,
        stage: &mut Stage,
        quality: &Quality,
        elapsed: f32,
        median: f32,
    ) -> Result<bool, JsValue> {
        let gl = &surface.gl;
        let canvas = UVec2::new(
            gl.drawing_buffer_width() as u32,
            gl.drawing_buffer_height() as u32,
        );
        let resized = self
            .display
            .as_ref()
            .is_none_or(|display| display.size != canvas);
        if resized {
            self.display = None;
            self.display = Some(Display::new(gl, canvas)?);
        }
        let size = stage.resize(canvas, surface.limit, quality, elapsed, median);
        let samples = quality.samples();
        if self
            .scene
            .as_ref()
            .is_some_and(|scene| scene.size == size && scene.samples == samples)
        {
            return Ok(resized);
        }
        self.scene = None;
        self.scene = Some(Scene::new(surface, size, samples)?);
        Ok(true)
    }

    /// Return the scene resolution, which can be smaller than the canvas.
    pub fn begin(&self) -> Result<UVec2, JsValue> {
        let scene = self.scene.as_ref().ok_or("Missing scene target")?;
        scene
            .multisample
            .as_ref()
            .unwrap_or(&scene.resolved)
            .bind(Gl::FRAMEBUFFER);
        let gl = &scene.resolved.gl;
        gl.viewport(0, 0, scene.size.x as i32, scene.size.y as i32);
        gl.enable(Gl::DEPTH_TEST);
        gl.depth_mask(true);
        gl.depth_func(Gl::LESS);
        gl.disable(Gl::BLEND);
        gl.clear_depth(1.);
        gl.clear(Gl::COLOR_BUFFER_BIT | Gl::DEPTH_BUFFER_BIT);
        Ok(scene.size)
    }

    pub fn begin_overlay(&self) -> Result<(), JsValue> {
        let display = self.display.as_ref().ok_or("Missing caption target")?;
        let gl = &display.panel.gl;
        display.panel.bind(Gl::FRAMEBUFFER);
        gl.viewport(0, 0, display.size.x as i32, display.size.y as i32);
        gl.disable(Gl::SCISSOR_TEST);
        gl.disable(Gl::SAMPLE_ALPHA_TO_COVERAGE);
        gl.clear_color(0., 0., 0., 0.);
        gl.clear(Gl::COLOR_BUFFER_BIT);
        Ok(())
    }

    pub fn compose(&self, program: &Program) -> Result<(), JsValue> {
        let scene = self.scene.as_ref().ok_or("Missing scene target")?;
        let gl = &scene.resolved.gl;
        gl.disable(Gl::SCISSOR_TEST);
        scene.resolve(gl);
        self.display(program)
    }

    pub(crate) fn display(&self, program: &Program) -> Result<(), JsValue> {
        let scene = self.scene.as_ref().ok_or("Missing scene target")?;
        let gl = &scene.resolved.gl;
        gl.bind_framebuffer(Gl::FRAMEBUFFER, None);
        gl.viewport(0, 0, gl.drawing_buffer_width(), gl.drawing_buffer_height());
        gl.disable(Gl::DEPTH_TEST);
        gl.disable(Gl::CULL_FACE);
        gl.disable(Gl::BLEND);
        gl.disable(Gl::SAMPLE_ALPHA_TO_COVERAGE);
        gl.bind_vertex_array(None);
        program.bind();
        gl.active_texture(Gl::TEXTURE0);
        gl.bind_texture(Gl::TEXTURE_2D, Some(&scene.image.object));
        gl.uniform1i(Some(&program.uniform("scene")?), 0);
        gl.uniform1i(
            Some(&program.uniform("fxaa")?),
            i32::from(scene.samples == 1),
        );
        let display = self.display.as_ref().ok_or("Missing caption target")?;
        gl.active_texture(Gl::TEXTURE1);
        gl.bind_texture(Gl::TEXTURE_2D, Some(&display.captions.object));
        gl.uniform1i(Some(&program.uniform("captions")?), 1);
        gl.draw_arrays(Gl::TRIANGLES, 0, 3);
        gl.bind_texture(Gl::TEXTURE_2D, None);
        gl.active_texture(Gl::TEXTURE0);
        gl.bind_texture(Gl::TEXTURE_2D, None);
        Ok(())
    }
}
