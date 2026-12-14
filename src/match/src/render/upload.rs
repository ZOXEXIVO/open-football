use super::Held;
use super::asset::{Allocation, Handle};
use super::surface::Surface;
use super::texture::{Encoding, Filter, Texture};
use wasm_bindgen::JsValue;
use web_sys::{WebGl2RenderingContext as Gl, WebGlTexture};

pub struct Map {
    gl: Gl,
    object: WebGlTexture,
    allocation: Allocation,
}

impl Map {
    pub fn upload(surface: &Surface, kind: Held, data: Texture) -> Result<Handle<Self>, JsValue> {
        let _source = Allocation::new(kind, data.bytes());
        Self::new(surface, kind, &data).map(Handle::new)
    }

    pub fn new(surface: &Surface, kind: Held, data: &Texture) -> Result<Self, JsValue> {
        let gl = &surface.gl;
        let object = gl
            .create_texture()
            .ok_or("Could not allocate replay texture")?;
        let map = Self {
            gl: gl.clone(),
            object,
            allocation: Allocation::new(kind, data.bytes()),
        };
        map.bind(0);
        let (internal, format) = match data.encoding {
            Encoding::Srgb => (Gl::SRGB8_ALPHA8, Gl::RGBA),
            Encoding::Linear => (Gl::RGBA8, Gl::RGBA),
            Encoding::Coverage => (Gl::R8, Gl::RED),
        };
        let levels = data.levels().len() as i32;
        let (base, _) = data.levels().next().ok_or("Missing texture level zero")?;
        gl.tex_storage_2d(
            Gl::TEXTURE_2D,
            levels,
            internal,
            base.width as i32,
            base.height as i32,
        );
        gl.pixel_storei(Gl::UNPACK_ALIGNMENT, 1);
        for (index, (level, bytes)) in data.levels().enumerate() {
            gl.tex_sub_image_2d_with_i32_and_i32_and_u32_and_type_and_opt_u8_array(
                Gl::TEXTURE_2D,
                index as i32,
                0,
                0,
                level.width as i32,
                level.height as i32,
                format,
                Gl::UNSIGNED_BYTE,
                Some(bytes),
            )?;
        }
        let (min, mag) = match data.filter {
            Filter::Nearest => (Gl::NEAREST, Gl::NEAREST),
            Filter::Linear => (Gl::LINEAR, Gl::LINEAR),
            Filter::Trilinear => (Gl::LINEAR_MIPMAP_LINEAR, Gl::LINEAR),
        };
        let wrap = data.repeat.map(|repeat| {
            if repeat {
                Gl::REPEAT
            } else {
                Gl::CLAMP_TO_EDGE
            }
        });
        let anisotropy = data.anisotropy.min(surface.anisotropy);
        if anisotropy > 1 {
            gl.tex_parameterf(Gl::TEXTURE_2D, 0x84fe, f32::from(anisotropy));
        }
        for (key, value) in [
            (Gl::TEXTURE_MIN_FILTER, min),
            (Gl::TEXTURE_MAG_FILTER, mag),
            (Gl::TEXTURE_WRAP_S, wrap[0]),
            (Gl::TEXTURE_WRAP_T, wrap[1]),
            (Gl::TEXTURE_MAX_LEVEL, (levels - 1) as u32),
        ] {
            gl.tex_parameteri(Gl::TEXTURE_2D, key, value as i32);
        }
        surface.check("uploading a replay texture")?;
        Ok(map)
    }

    /// Single channel, level zero only. WebGL initializes new storage to
    /// transparent black so the gutters need no separate upload.
    pub(crate) fn coverage(surface: &Surface, side: u32) -> Result<Self, JsValue> {
        let gl = &surface.gl;
        let object = gl
            .create_texture()
            .ok_or("Could not allocate the glyph atlas")?;
        let map = Self {
            gl: gl.clone(),
            object,
            allocation: Allocation::new(Held::Sheets, (side * side) as usize),
        };
        map.bind(0);
        gl.tex_storage_2d(Gl::TEXTURE_2D, 1, Gl::R8, side as i32, side as i32);
        for param in [Gl::TEXTURE_MIN_FILTER, Gl::TEXTURE_MAG_FILTER] {
            gl.tex_parameteri(Gl::TEXTURE_2D, param, Gl::LINEAR as i32);
        }
        Ok(map)
    }

    pub fn bytes(&self) -> usize {
        self.allocation.bytes()
    }

    pub fn bind(&self, unit: u32) {
        self.gl.active_texture(Gl::TEXTURE0 + unit);
        self.gl.bind_texture(Gl::TEXTURE_2D, Some(&self.object));
    }
}

impl Drop for Map {
    fn drop(&mut self) {
        self.gl.delete_texture(Some(&self.object));
    }
}
