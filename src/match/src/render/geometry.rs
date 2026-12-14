use super::Held;
use super::asset::{Allocation, Handle};
use super::buffer::Buffer;
use super::mesh::{Attribute, Indices, Mesh};
use super::surface::Surface;
use bytemuck::cast_slice;
use std::cell::Cell;
use wasm_bindgen::JsValue;
use web_sys::{WebGl2RenderingContext as Gl, WebGlVertexArrayObject};

/// Scene geometry only. A mesh may be submitted in both depth and colour
/// passes, or reused by many players. Each VAO counts once per frame.
#[derive(Clone, Copy, Default)]
pub(crate) struct Draws {
    pub live: u32,
    pub distinct: u32,
    pub calls: u32,
    pub instances: u32,
    pub triangles: u64,
    frame: u64,
}

thread_local! {
    static DRAWS: Cell<Draws> = Cell::default();
}

impl Draws {
    pub fn begin() {
        let last = Self::current();
        DRAWS.set(Self {
            live: last.live,
            frame: last.frame.wrapping_add(1),
            ..Self::default()
        });
    }

    pub fn current() -> Self {
        DRAWS.get()
    }

    fn submit(seen: &Cell<u64>, vertices: i32, count: i32) {
        let mut frame = Self::current();
        frame.calls += 1;
        frame.instances += count as u32;
        frame.triangles += (vertices as u64 / 3) * count as u64;
        frame.distinct += u32::from(seen.replace(frame.frame) != frame.frame);
        DRAWS.set(frame);
    }
}

pub struct Geometry {
    seen: Cell<u64>,
    gl: Gl,
    array: WebGlVertexArrayObject,
    streams: [Option<Buffer>; 7],
    indices: Option<(Buffer, u32)>,
    count: i32,
}

impl Geometry {
    pub fn upload(
        surface: &Surface,
        kind: Held,
        mesh: &Mesh,
        moving: &[Attribute],
    ) -> Result<Handle<Self>, JsValue> {
        mesh.validate()?;
        let _source = Allocation::new(kind, mesh.bytes());
        let gl = &surface.gl;
        let array = gl
            .create_vertex_array()
            .ok_or("Could not allocate a vertex array")?;
        let mut stats = Draws::current();
        stats.live += 1;
        DRAWS.set(stats);
        let mut geometry = Self {
            seen: Cell::new(u64::MAX),
            gl: gl.clone(),
            array,
            streams: Default::default(),
            indices: None,
            count: mesh.draw_count() as i32,
        };
        gl.bind_vertex_array(Some(&geometry.array));
        for attr in Attribute::ALL {
            let bytes = mesh.stream(attr);
            if bytes.is_empty() {
                continue;
            }
            let buffer = Buffer::new(
                surface,
                kind,
                Gl::ARRAY_BUFFER,
                bytes,
                moving.contains(&attr),
            )?;
            let location = attr as u32;
            gl.enable_vertex_attrib_array(location);
            if attr == Attribute::Joints {
                gl.vertex_attrib_i_pointer_with_i32(location, 4, Gl::UNSIGNED_SHORT, 0, 0);
            } else {
                gl.vertex_attrib_pointer_with_i32(
                    location,
                    attr.lanes() as i32,
                    Gl::FLOAT,
                    false,
                    0,
                    0,
                );
            }
            geometry.streams[attr as usize] = Some(buffer);
        }
        if let Some(indices) = &mesh.indices {
            let element_type = match indices {
                Indices::Short(_) => Gl::UNSIGNED_SHORT,
                Indices::Wide(_) => Gl::UNSIGNED_INT,
            };
            let buffer = Buffer::new(
                surface,
                kind,
                Gl::ELEMENT_ARRAY_BUFFER,
                indices.bytes(),
                false,
            )?;
            geometry.indices = Some((buffer, element_type));
        }
        gl.bind_vertex_array(None);
        surface.check("uploading geometry")?;
        Ok(Handle::new(geometry))
    }

    pub fn positions(&self, first: usize, values: &[[f32; 3]]) -> Result<(), JsValue> {
        self.patch(Attribute::Position, first, cast_slice(values))
    }

    pub fn normals(&self, first: usize, values: &[[f32; 3]]) -> Result<(), JsValue> {
        self.patch(Attribute::Normal, first, cast_slice(values))
    }

    pub fn colors(&self, first: usize, values: &[[f32; 4]]) -> Result<(), JsValue> {
        self.patch(Attribute::Color, first, cast_slice(values))
    }

    fn patch(&self, attribute: Attribute, first: usize, bytes: &[u8]) -> Result<(), JsValue> {
        let buffer = self.streams[attribute as usize]
            .as_ref()
            .ok_or("Missing vertex stream")?;
        buffer.write(first.saturating_mul(attribute.stride()), bytes)
    }

    pub(super) fn draw(&self, instances: &Buffer, count: i32) {
        Draws::submit(&self.seen, self.count, count);
        let gl = &self.gl;
        gl.bind_vertex_array(Some(&self.array));
        if self.streams[Attribute::Joints as usize].is_none() {
            gl.vertex_attrib_i4ui(Attribute::Joints as u32, 0, 0, 0, 0);
        }
        if self.streams[Attribute::Color as usize].is_none() {
            gl.vertex_attrib4f(Attribute::Color as u32, 1., 1., 1., 1.);
        }
        instances.bind();
        for column in 0..5 {
            let location = 7 + column;
            gl.enable_vertex_attrib_array(location);
            gl.vertex_attrib_pointer_with_i32(
                location,
                4,
                Gl::FLOAT,
                false,
                80,
                column as i32 * 16,
            );
            gl.vertex_attrib_divisor(location, 1);
        }
        if let Some((_, kind)) = self.indices {
            gl.draw_elements_instanced_with_i32(Gl::TRIANGLES, self.count, kind, 0, count);
        } else {
            gl.draw_arrays_instanced(Gl::TRIANGLES, 0, self.count, count);
        }
    }
}

impl Drop for Geometry {
    fn drop(&mut self) {
        let mut stats = Draws::current();
        stats.live -= 1;
        DRAWS.set(stats);
        self.gl.delete_vertex_array(Some(&self.array));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shadow_and_colour_share_a_mesh_but_submit_both_passes() {
        let seen = Cell::new(0);
        Draws::begin();
        Draws::submit(&seen, 6, 9);
        Draws::submit(&seen, 6, 10);
        let draws = Draws::current();
        assert_eq!(
            (
                draws.distinct,
                draws.calls,
                draws.instances,
                draws.triangles
            ),
            (1, 2, 19, 38)
        );
        Draws::begin();
        Draws::submit(&seen, 6, 1);
        assert_eq!(Draws::current().distinct, 1);
        assert_eq!(Draws::current().triangles, 2);
    }
}
