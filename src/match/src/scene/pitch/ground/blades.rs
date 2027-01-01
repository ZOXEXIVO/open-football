//! Short, bent blades above the continuous sward, visible from pitch level.
use super::{
    DrawList, FIELD_UV, Field, Geometry, Grass, Handle, Held, Map, Material, Mesh, Surface,
    Texture, Tier, Upkeep,
};
use crate::render::color::LinearRgba;
use crate::render::mesh::Indices;
use crate::render::texture::Encoding;
use glam::{Mat4, Vec3};
use wasm_bindgen::JsValue;

pub(super) struct Blades {
    layers: Vec<(f32, DrawList)>,
}

impl Blades {
    // Patch width in metres and the number either side of the lens. Finer
    // layers add leaves only where the camera can resolve individual tips.
    const LAYERS: [(f32, i32); 4] = [(0.5, 7), (0.25, 8), (0.1875, 7), (0.125, 7)];

    pub(super) fn plant(
        surface: &Surface,
        pitch: &Mesh,
        upkeep: Upkeep,
        tier: Tier,
        seed: u32,
    ) -> Result<Self, JsValue> {
        let map = Self::roots(pitch, upkeep, tier)?;
        let material = Handle::new(Material {
            albedo: Some(Map::upload(surface, Held::Sheets, map)?),
            uv_scale: FIELD_UV,
            grass: Some(Grass::Blades { seed }),
            double_sided: true,
            casts_shadow: false,
            ..Default::default()
        });
        let geometry = Geometry::upload(surface, Held::Ground, &Self::patch(tier), &[])?;
        let mut layers = Vec::new();
        // Each instance is a patch relative to the cell containing the lens.
        // The shader seeds the tufts from the absolute cell, so moving the
        // window never reshuffles a blade that was already in view.
        for (width, radius) in Self::LAYERS {
            let mut draws = DrawList::default();
            let reach = width * radius as f32;
            let scale = Mat4::from_scale(Vec3::new(width, reach, width));
            for z in -radius..=radius {
                for x in -radius..=radius {
                    if (x.abs() - 1).max(0).pow(2) + (z.abs() - 1).max(0).pow(2) > radius.pow(2) {
                        continue;
                    }
                    let offset = Vec3::new(x as f32, 0., z as f32) * width;
                    let transform = Mat4::from_translation(offset) * scale;
                    draws.add(geometry.clone(), material.clone(), transform, [1.; 4]);
                }
            }
            layers.push((reach, draws));
        }
        Ok(Self { layers })
    }

    pub(super) fn draw(
        &mut self,
        surface: &Surface,
        eye: Vec3,
        mut bind: impl FnMut(&Material<Map>) -> Result<(), JsValue>,
    ) -> Result<(), JsValue> {
        for (reach, draws) in &mut self.layers {
            if eye.y < *reach {
                draws.draw(surface, Held::Ground, &mut bind)?;
            }
        }
        Ok(())
    }

    // Sample the finished mesh, including mowing and wear, once per root
    // neighbourhood. Each bin is wider than the largest vertex spacing.
    // Store dark linear colours at 8x to keep precision in the shadows.
    fn roots(pitch: &Mesh, upkeep: Upkeep, tier: Tier) -> Result<Texture, &'static str> {
        let spacing = match tier {
            Tier::Multisampled => 0.25,
            Tier::PostProcessed => 0.55,
        };
        let width = (Field::LENGTH / spacing) as usize;
        let height = (Field::WIDTH / spacing) as usize;
        let shade = LinearRgba::from(upkeep.sward());
        let base = Vec3::new(shade.red, shade.green, shade.blue);
        let mut data = vec![0; width * height * 4];
        for (point, colour) in pitch.positions.iter().zip(&pitch.colors) {
            let x = ((point[0] / Field::LENGTH + 0.5) * width as f32) as usize;
            let z = ((point[2] / Field::WIDTH + 0.5) * height as f32) as usize;
            let i = (z.min(height - 1) * width + x.min(width - 1)) * 4;
            let rgb = Vec3::from_slice(colour) * base * 8.;
            let rgba = rgb
                .extend(colour[3])
                .to_array()
                .map(|v| (v * 255.).round() as u8);
            data[i..i + 4].copy_from_slice(&rgba);
        }
        Texture::new(width as u32, height as u32, Encoding::Linear, data)
    }

    // Each tuft has three leaves. X spans the ribbon, Y runs up its spine
    // and Z selects the leaf. Both segments share the bend in the middle.
    fn patch(tier: Tier) -> Mesh {
        let tufts = match tier {
            Tier::Multisampled => 144,
            Tier::PostProcessed => 48,
        };
        let mut positions = Vec::new();
        let mut indices = Vec::new();
        for leaf in 0..tufts * 3 {
            let start = positions.len() as u32;
            for [side, height] in [[-1., 0.], [1., 0.], [-0.74, 0.62], [0.74, 0.62], [0., 1.]] {
                positions.push([side, height, leaf as f32]);
            }
            indices.extend([0, 1, 2, 1, 3, 2, 2, 3, 4].map(|i| start + i));
        }
        Mesh {
            positions,
            indices: Some(Indices::new(indices)),
            ..Default::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::pitch::surface::Surface as Pattern;

    #[test]
    fn all_blade_patches_have_complete_tapered_ribbons() {
        for tier in [Tier::Multisampled, Tier::PostProcessed] {
            let mesh = Blades::patch(tier);
            mesh.validate().unwrap();
            assert_eq!(mesh.draw_count(), mesh.positions.len() / 5 * 9);
            for (id, ribbon) in mesh.positions.as_chunks::<5>().0.iter().enumerate() {
                assert!(ribbon.iter().all(|p| p[2] == id as f32));
                assert_eq!(ribbon[0][1], 0.);
                assert_eq!(ribbon[4], [0., 1., id as f32]);
                assert!(ribbon[1][0] > ribbon[3][0]);
            }
        }
    }

    #[test]
    fn roots_cover_striped_and_plain_pitches_and_thin_at_both_goals() {
        for tier in [Tier::Multisampled, Tier::PostProcessed] {
            for id in [0, 6, 7, 11] {
                let style = Pattern::from_id(id).for_tier(tier);
                let roots = |kept| {
                    let upkeep = Upkeep::at(kept);
                    Blades::roots(&style.mesh(upkeep), upkeep, tier).unwrap()
                };
                let kept = roots(1.);
                let park = roots(0.);
                let (size, lush) = kept.levels().next().unwrap();
                let (_, worn) = park.levels().next().unwrap();
                let mut least = [255; 2];
                let healthy = lush.as_chunks::<4>().0;
                let bare = worn.as_chunks::<4>().0;
                for (i, (a, b)) in healthy.iter().zip(bare).enumerate() {
                    assert!(a[..3].iter().chain(&b[..3]).all(|&v| v > 0));
                    assert!(a[3] > 0 && b[3] <= a[3]);
                    let x = i % size.width as usize;
                    let end = usize::from(x >= (size.width / 2) as usize);
                    least[end] = least[end].min(b[3]);
                }
                assert_eq!(least, [0; 2]);
            }
        }
    }
}
