use super::Held;
use super::asset::Allocation;
use super::surface::Surface;
use wasm_bindgen::JsValue;
use web_sys::{WebGl2RenderingContext as Gl, WebGlBuffer};

pub(super) struct Buffer {
    gl: Gl,
    object: WebGlBuffer,
    target: u32,
    allocation: Allocation,
}

impl Buffer {
    pub fn new(
        surface: &Surface,
        kind: Held,
        target: u32,
        bytes: &[u8],
        dynamic: bool,
    ) -> Result<Self, JsValue> {
        let gl = &surface.gl;
        let object = gl
            .create_buffer()
            .ok_or("Could not allocate a mesh buffer")?;
        let buffer = Self {
            gl: gl.clone(),
            object,
            target,
            allocation: Allocation::new(kind, bytes.len()),
        };
        buffer.bind();
        let usage = if dynamic {
            Gl::DYNAMIC_DRAW
        } else {
            Gl::STATIC_DRAW
        };
        gl.buffer_data_with_u8_array(target, bytes, usage);
        Ok(buffer)
    }

    pub fn bind(&self) {
        self.gl.bind_buffer(self.target, Some(&self.object));
    }

    pub fn write(&self, start: usize, bytes: &[u8]) -> Result<(), JsValue> {
        if start > i32::MAX as usize || start.saturating_add(bytes.len()) > self.allocation.bytes()
        {
            return Err("buffer update outside the allocated range".into());
        }
        if !bytes.is_empty() {
            self.bind();
            self.gl
                .buffer_sub_data_with_i32_and_u8_array(self.target, start as i32, bytes);
        }
        Ok(())
    }
}

impl Drop for Buffer {
    fn drop(&mut self) {
        self.gl.delete_buffer(Some(&self.object));
    }
}
