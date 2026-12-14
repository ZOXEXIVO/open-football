use super::{Atlas, Instance, Overlay};
use crate::render::Held;
use crate::render::buffer::Buffer;
use crate::render::program::{Program, Source};
use crate::render::surface::Surface;
use crate::render::upload::Map;
use bytemuck::cast_slice;
use wasm_bindgen::JsValue;
use web_sys::{WebGl2RenderingContext as Gl, WebGlVertexArrayObject};

pub struct Quads {
    gl: Gl,
    array: WebGlVertexArrayObject,
    pages: Vec<Map>,
    buffer: Option<Buffer>,
    previous: Vec<Instance>,
    capacity: usize,
}
impl Quads {
    pub const SOURCE: Source<'static> = Source {
        label: "replay captions",
        vertex: include_str!("../shaders/captions.vert"),
        fragment: include_str!("../shaders/captions.frag"),
    };
    pub fn new(surface: &Surface) -> Result<Self, JsValue> {
        let gl = &surface.gl;
        let array = gl
            .create_vertex_array()
            .ok_or("Could not allocate a caption vertex array")?;
        Ok(Self {
            gl: gl.clone(),
            array,
            pages: Vec::new(),
            buffer: None,
            previous: Vec::new(),
            capacity: 0,
        })
    }

    fn upload(&mut self, surface: &Surface, atlas: &mut Atlas) -> Result<(), JsValue> {
        if atlas.cleared {
            self.pages.clear();
            atlas.cleared = false;
        }
        self.pages.truncate(atlas.pages());
        while self.pages.len() < atlas.pages() {
            self.pages.push(Map::coverage(surface, Atlas::SIDE)?);
        }
        if atlas.pending.is_empty() {
            return Ok(());
        }
        self.gl.pixel_storei(Gl::UNPACK_ALIGNMENT, 1);
        let mut bound = None;
        for patch in atlas.pending.drain(..) {
            if bound != Some(patch.page) {
                self.pages[patch.page].bind(0);
                bound = Some(patch.page);
            }
            let [x, y, w, h] = patch.rect.map(|n| n as i32);
            self.gl
                .tex_sub_image_2d_with_i32_and_i32_and_u32_and_type_and_opt_u8_array(
                    Gl::TEXTURE_2D,
                    0,
                    x,
                    y,
                    w,
                    h,
                    Gl::RED,
                    Gl::UNSIGNED_BYTE,
                    Some(&patch.pixels),
                )?;
        }
        Ok(())
    }

    fn stream(&mut self, surface: &Surface, instances: &[Instance]) -> Result<(), JsValue> {
        if self.previous == instances {
            return Ok(());
        }
        if instances.len() > self.capacity {
            self.capacity = instances.len().next_power_of_two();
            self.previous.resize(self.capacity, Instance::default());
            self.previous[..instances.len()].copy_from_slice(instances);
            self.buffer = Some(Buffer::new(
                surface,
                Held::Stage,
                Gl::ARRAY_BUFFER,
                cast_slice(&self.previous),
                true,
            )?);
            self.previous.truncate(instances.len());
        } else if let Some(buffer) = &self.buffer {
            let first = self
                .previous
                .iter()
                .zip(instances)
                .take_while(|(a, b)| a == b)
                .count();
            let end = if self.previous.len() == instances.len() {
                let unchanged = self.previous[first..]
                    .iter()
                    .zip(&instances[first..])
                    .rev()
                    .take_while(|(a, b)| a == b)
                    .count();
                instances.len() - unchanged
            } else {
                self.previous.resize(instances.len(), Instance::default());
                instances.len()
            };
            if end > first {
                buffer.write(
                    first * size_of::<Instance>(),
                    cast_slice(&instances[first..end]),
                )?;
                self.previous[first..end].copy_from_slice(&instances[first..end]);
            }
        }
        Ok(())
    }

    pub fn draw(
        &mut self,
        surface: &Surface,
        program: &Program,
        overlay: &mut Overlay,
    ) -> Result<(), JsValue> {
        if overlay.instances.is_empty() {
            return Ok(());
        }
        self.upload(surface, &mut overlay.atlas)?;
        self.stream(surface, &overlay.instances)?;
        let gl = &self.gl;
        gl.disable(Gl::DEPTH_TEST);
        gl.disable(Gl::CULL_FACE);
        gl.enable(Gl::BLEND);
        gl.blend_func_separate(
            Gl::SRC_ALPHA,
            Gl::ONE_MINUS_SRC_ALPHA,
            Gl::ONE,
            Gl::ONE_MINUS_SRC_ALPHA,
        );
        program.bind();
        gl.uniform2f(
            Some(&program.uniform("panel")?),
            overlay.size.x,
            overlay.size.y,
        );
        gl.uniform1i(Some(&program.uniform("coverage")?), 0);
        gl.bind_vertex_array(Some(&self.array));
        self.buffer
            .as_ref()
            .ok_or("Missing caption instances")?
            .bind();
        let stride = size_of::<Instance>() as i32;
        for (i, &(page, start)) in overlay.batches.iter().enumerate() {
            let end = overlay
                .batches
                .get(i + 1)
                .map_or(overlay.instances.len(), |&(_, end)| end);
            self.pages[page].bind(0);
            for slot in 0..4 {
                gl.enable_vertex_attrib_array(slot);
                gl.vertex_attrib_pointer_with_i32(
                    slot,
                    4,
                    Gl::FLOAT,
                    false,
                    stride,
                    start as i32 * stride + slot as i32 * 16,
                );
                gl.vertex_attrib_divisor(slot, 1);
            }
            gl.draw_arrays_instanced(Gl::TRIANGLE_STRIP, 0, 4, (end - start) as i32);
        }
        gl.bind_vertex_array(None);
        gl.disable(Gl::BLEND);
        Ok(())
    }
}
impl Drop for Quads {
    fn drop(&mut self) {
        self.gl.delete_vertex_array(Some(&self.array));
    }
}
