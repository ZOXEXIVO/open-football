use super::Held;
use super::asset::Allocation;
use super::surface::Surface;
use js_sys::{Uint8Array, Uint32Array};
use wasm_bindgen::JsValue;
use web_sys::{WebGl2RenderingContext as Gl, WebGlTexture};

pub struct Tone {
    gl: Gl,
    object: WebGlTexture,
    _held: Allocation,
}

impl Tone {
    const WIDTH: i32 = 48;
    const VALUES: usize = 48 * 48 * 48;
    const TABLE: &[u8; 148 + Self::VALUES * 4] = include_bytes!("tone/tony_mc_mapface.dds");

    pub fn new(surface: &Surface) -> Result<Self, JsValue> {
        let gl = &surface.gl;
        let object = gl
            .create_texture()
            .ok_or("Could not allocate the color table")?;
        let source = &Self::TABLE[148..];
        let tone = Self {
            gl: gl.clone(),
            object,
            _held: Allocation::new(Held::Sheets, source.len()),
        };
        let _staging = Allocation::new(Held::Sheets, source.len());
        let values = Uint32Array::new_with_length(Self::VALUES as u32);
        Uint8Array::new(&values.buffer()).copy_from(source);
        tone.bind(3);
        let width = Self::WIDTH;
        gl.tex_storage_3d(Gl::TEXTURE_3D, 1, Gl::RGB9_E5, width, width, width);
        gl.tex_sub_image_3d_with_opt_array_buffer_view(
            Gl::TEXTURE_3D,
            0,
            0,
            0,
            0,
            width,
            width,
            width,
            Gl::RGB,
            Gl::UNSIGNED_INT_5_9_9_9_REV,
            Some(&values),
        )?;
        for param in [Gl::TEXTURE_WRAP_S, Gl::TEXTURE_WRAP_T, Gl::TEXTURE_WRAP_R] {
            gl.tex_parameteri(Gl::TEXTURE_3D, param, Gl::CLAMP_TO_EDGE as i32);
        }
        for param in [Gl::TEXTURE_MAG_FILTER, Gl::TEXTURE_MIN_FILTER] {
            gl.tex_parameteri(Gl::TEXTURE_3D, param, Gl::LINEAR as i32);
        }
        gl.active_texture(Gl::TEXTURE0);
        surface.check("uploading the color transform")?;
        Ok(tone)
    }

    pub fn bind(&self, unit: u32) {
        self.gl.active_texture(Gl::TEXTURE0 + unit);
        self.gl.bind_texture(Gl::TEXTURE_3D, Some(&self.object));
    }
}

impl Drop for Tone {
    fn drop(&mut self) {
        self.gl.delete_texture(Some(&self.object));
    }
}
