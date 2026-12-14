use super::{Footprint, Quality};
use glam::UVec2;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{
    HtmlCanvasElement, OffscreenCanvas, WebGl2RenderingContext as Gl, WebGlContextAttributes,
    WebGlPowerPreference, WebglDebugRendererInfo,
};

pub enum Canvas {
    Page(HtmlCanvasElement),
    Worker(OffscreenCanvas),
}

impl Canvas {
    pub fn resize(&self, width: u32, height: u32) {
        match self {
            Self::Page(canvas) => {
                if canvas.width() != width {
                    canvas.set_width(width);
                }
                if canvas.height() != height {
                    canvas.set_height(height);
                }
            }
            Self::Worker(canvas) => {
                if canvas.width() != width {
                    canvas.set_width(width);
                }
                if canvas.height() != height {
                    canvas.set_height(height);
                }
            }
        }
    }

    fn context(&self) -> Result<Gl, JsValue> {
        let options = WebGlContextAttributes::new();
        options.set_power_preference(WebGlPowerPreference::HighPerformance);
        options.set_antialias(false);
        options.set_alpha(false);
        options.set_stencil(false);
        options.set_depth(true);
        options.set_preserve_drawing_buffer(false);
        let value = match self {
            Self::Page(canvas) => canvas.get_context_with_context_options("webgl2", &options)?,
            Self::Worker(canvas) => canvas.get_context_with_context_options("webgl2", &options)?,
        };
        Ok(value
            .ok_or("WebGL2 is unavailable on the replay canvas")?
            .dyn_into::<Gl>()?)
    }
}

pub struct Surface {
    pub canvas: Canvas,
    pub gl: Gl,
    pub parallel: bool,
    pub limit: u32,
    pub anisotropy: u16,
}

impl Surface {
    pub fn quality(&self, footprint: Footprint) -> Quality {
        let size = UVec2::new(
            self.gl.drawing_buffer_width() as u32,
            self.gl.drawing_buffer_height() as u32,
        );
        let name = self
            .gl
            .get_extension("WEBGL_debug_renderer_info")
            .ok()
            .flatten()
            .and_then(|_| {
                self.gl
                    .get_parameter(WebglDebugRendererInfo::UNMASKED_RENDERER_WEBGL)
                    .ok()
            })
            .and_then(|value| value.as_string());
        let mut quality = Quality::for_canvas(footprint, size, name.as_deref());
        if let Some(name) = name {
            quality.confirm_device(&name);
        }
        quality
    }

    pub fn open(canvas: Canvas, allow_parallel: bool) -> Result<Self, JsValue> {
        let gl = canvas.context()?;
        let parallel = allow_parallel && gl.get_extension("KHR_parallel_shader_compile")?.is_some();
        let limit = |name| {
            gl.get_parameter(name)
                .ok()
                .and_then(|v| v.as_f64())
                .unwrap_or(2048.) as u32
        };
        let anisotropy = if gl
            .get_extension("EXT_texture_filter_anisotropic")?
            .is_some()
        {
            limit(0x84ff) as u16 // MAX_TEXTURE_MAX_ANISOTROPY_EXT
        } else {
            1
        };
        let limit = limit(Gl::MAX_RENDERBUFFER_SIZE).min(limit(Gl::MAX_TEXTURE_SIZE));
        let surface = Self {
            canvas,
            gl,
            parallel,
            limit,
            anisotropy,
        };
        surface.check("creating replay surface")?;
        Ok(surface)
    }

    pub fn check(&self, operation: &str) -> Result<(), JsValue> {
        if self.gl.is_context_lost() {
            return Err("WebGL2 replay context lost".into());
        }
        let error = self.gl.get_error();
        if error != Gl::NO_ERROR {
            return Err(format!("WebGL2 error {error:#x} while {operation}").into());
        }
        Ok(())
    }
}
