use super::Held;
use super::asset::Handle;
use super::buffer::Buffer;
use super::geometry::{Geometry, VertexArray};
use super::material::Material;
use super::surface::Surface;
use super::upload::Map;
use bytemuck::cast_slice;
use glam::Mat4;
use std::collections::HashMap;
use std::ops::Range;
use wasm_bindgen::JsValue;
use web_sys::WebGl2RenderingContext as Gl;

pub type Instance = [[f32; 4]; 5];
pub type Appearance = Handle<Material<Map>>;

#[derive(Clone, Copy)]
pub struct Object {
    batch: usize,
    slot: usize,
}

#[derive(Default)]
struct Instances {
    rows: Vec<Instance>,
    changed: Vec<usize>,
}

impl Instances {
    fn row(transform: Mat4, tint: [f32; 4]) -> Instance {
        let [x, y, z, w] = transform.to_cols_array_2d();
        [x, y, z, w, tint]
    }

    fn set(&mut self, slot: usize, value: Instance) {
        if self.rows[slot] != value {
            self.rows[slot] = value;
            self.changed.push(slot);
        }
    }

    fn ranges(
        &mut self,
        mut write: impl FnMut(Range<usize>, &[Instance]) -> Result<(), JsValue>,
    ) -> Result<(), JsValue> {
        self.changed.sort_unstable();
        let mut pending = self.changed.as_slice();
        while let Some((&start, rest)) = pending.split_first() {
            let mut end = start + 1;
            pending = rest;
            while let Some((&next, rest)) = pending.split_first() {
                if next > end {
                    break;
                }
                end = end.max(next + 1);
                pending = rest;
            }
            write(start..end, &self.rows[start..end])?;
        }
        self.changed.clear();
        Ok(())
    }
}

struct Batch {
    geometry: Handle<Geometry>,
    material: Appearance,
    instances: Instances,
    array: Option<VertexArray>,
}

impl Batch {
    fn draw(&mut self, surface: &Surface, kind: Held) -> Result<(), JsValue> {
        let count = self.instances.rows.len();
        if let Some(array) = &self.array {
            self.instances.ranges(|range, rows| {
                array
                    .instances
                    .write(range.start * size_of::<Instance>(), cast_slice(rows))
            })?;
        } else {
            let buffer = Buffer::new(
                surface,
                kind,
                Gl::ARRAY_BUFFER,
                cast_slice(&self.instances.rows),
                true,
            )?;
            self.array = Some(self.geometry.bind_instances(buffer)?);
            self.instances.changed.clear();
        }
        if let Some(array) = &self.array {
            self.geometry.draw(array, count as i32);
        }
        Ok(())
    }
}

/// One list per pass and memory category. Opaque instances with identical
/// geometry and material share a draw. Blended surfaces retain their order.
#[derive(Default)]
pub struct DrawList {
    batches: Vec<Batch>,
    lookup: HashMap<(Handle<Geometry>, Appearance), usize>,
}

impl DrawList {
    pub fn add(
        &mut self,
        geometry: Handle<Geometry>,
        material: Appearance,
        transform: Mat4,
        tint: [f32; 4],
    ) -> Object {
        let ordered = material.alpha.blended();
        self.insert(geometry, material, transform, tint, ordered)
    }
    /// Coplanar contact patches have identical ink. Order within this batch
    /// does not affect their composition.
    pub(crate) fn patch(
        &mut self,
        geometry: Handle<Geometry>,
        material: Appearance,
        transform: Mat4,
    ) -> Object {
        self.insert(geometry, material, transform, [1.; 4], false)
    }
    fn insert(
        &mut self,
        geometry: Handle<Geometry>,
        material: Appearance,
        transform: Mat4,
        tint: [f32; 4],
        ordered: bool,
    ) -> Object {
        let key = (geometry.clone(), material.clone());
        let next = self.batches.len();
        let index = if ordered {
            next
        } else {
            *self.lookup.entry(key).or_insert(next)
        };
        if index == next {
            self.batches.push(Batch {
                geometry,
                material,
                instances: Instances::default(),
                array: None,
            });
        }
        let batch = &mut self.batches[index];
        let slot = batch.instances.rows.len();
        batch.instances.rows.push(Instances::row(transform, tint));
        batch.array = None;
        Object { batch: index, slot }
    }

    pub fn set(&mut self, object: Object, transform: Mat4, tint: [f32; 4]) {
        self.batches[object.batch]
            .instances
            .set(object.slot, Instances::row(transform, tint));
    }

    pub fn draw(
        &mut self,
        surface: &Surface,
        kind: Held,
        bind: impl FnMut(&Material<Map>) -> Result<(), JsValue>,
    ) -> Result<(), JsValue> {
        self.draw_if(surface, kind, |_| true, bind)
    }

    pub fn draw_if(
        &mut self,
        surface: &Surface,
        kind: Held,
        include: impl Fn(&Material<Map>) -> bool,
        mut bind: impl FnMut(&Material<Map>) -> Result<(), JsValue>,
    ) -> Result<(), JsValue> {
        for batch in &mut self.batches {
            if !include(&batch.material) {
                continue;
            }
            bind(&batch.material)?;
            batch.draw(surface, kind)?;
        }
        surface.gl.bind_vertex_array(None);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;

    #[test]
    fn dirty_slots_merge_neighbors_and_leave_clean_gaps_alone() {
        let start = Instances::row(Mat4::IDENTITY, [1.; 4]);
        let moved = Instances::row(Mat4::from_translation(Vec3::Y), [1.; 4]);
        let mut list = Instances {
            rows: vec![start; 8],
            changed: Vec::new(),
        };
        list.set(6, moved);
        list.set(1, moved);
        list.set(2, moved);
        list.set(3, start);
        list.set(6, start);
        list.set(6, moved);
        let mut writes = Vec::new();
        list.ranges(|range, rows| {
            assert_eq!(rows.len(), range.len());
            assert!(rows.iter().all(|row| *row == moved));
            writes.push(range);
            Ok(())
        })
        .unwrap();
        assert_eq!(writes, [1..3, 6..7]);
        list.set(1, moved);
        list.ranges(|_, _| panic!("still frame wrote instances"))
            .unwrap();
    }
}
