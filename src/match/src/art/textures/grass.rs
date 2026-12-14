//! Colour variation shared by groups of leaves in the same tuft.

use super::Textures;
use glam::Vec2;
pub(super) struct RootZone;

impl RootZone {
    // All four corners wrap before hashing. The derivative also matches
    // across the tile, including where a mowing pass reverses the UVs.
    fn bed(uv: Vec2, count: Vec2, salt: f32) -> f32 {
        let p = uv * count;
        let cell = p.floor().rem_euclid(count);
        let f = p - p.floor();
        let w = f * f * (Vec2::splat(3.) - 2. * f);
        let next = (cell + 1.).rem_euclid(count);
        let at = |x, y| Textures::hash(Vec2::new(x, y + salt));
        let lerp = |a: f32, b: f32, t: f32| a * (1. - t) + b * t;
        let near = lerp(at(cell.x, cell.y), at(next.x, cell.y), w.x);
        let far = lerp(at(cell.x, next.y), at(next.x, next.y), w.x);
        2. * lerp(near, far, w.y) - 1.
    }

    // Sub-centimetre blade contrast disappears in a long shot. Small
    // differences in density and the direction of neighbouring leaves
    // still affect how much light reaches the camera at that distance.
    fn sample(uv: Vec2) -> Vec2 {
        let root = Self::bed(uv, Vec2::new(63., 47.), 179.);
        let cut = Self::bed(uv, Vec2::new(23., 32.), 83.);
        let moisture = Self::bed(uv, Vec2::new(11., 16.), 307.);
        Vec2::new(
            1. + 0.178 * root + 0.107 * cut + 0.050 * moisture,
            0.15 * root - 0.16 * cut + 0.18 * moisture,
        )
    }

    pub(super) fn group(size: u32, start: usize, light: &mut [f32], dry: &mut [f32]) {
        for (i, (value, hue)) in light.iter_mut().zip(dry).enumerate() {
            let i = i + start;
            let p = Vec2::new((i as u32 % size) as f32, (i as u32 / size) as f32);
            let tuft = Self::sample((p + 0.5) / size as f32);
            *value *= tuft.x;
            *hue = (*hue + tuft.y).clamp(0., 1.);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neighbouring_patches_meet_on_all_sides() {
        for i in 0..=128 {
            let t = i as f32 / 128.;
            for uv in [Vec2::new(0., t), Vec2::new(t, 0.)] {
                let edge = if uv.x == 0. { Vec2::X } else { Vec2::Y };
                assert!(RootZone::sample(uv).distance(RootZone::sample(uv + edge)) < 1e-5);
            }
        }
    }
}
