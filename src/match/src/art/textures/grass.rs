//! Seamless tuft colour, lay and exposed ground detail.

use super::{Encoding, Texture, Textures};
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

    // The local lay and colour follow the same roots, with a second
    // shorter scale to break up the outlines of neighbouring tufts.
    fn roots(uv: Vec2) -> f32 {
        Self::bed(uv, Vec2::new(47., 29.), 59.)
    }

    pub(super) fn lean(uv: Vec2) -> f32 {
        0.32 * Self::roots(uv) + 0.09 * Self::bed(uv, Vec2::new(73., 53.), 179.)
    }

    fn sample(uv: Vec2) -> Vec2 {
        let root = Self::roots(uv);
        let cut = Self::bed(uv, Vec2::new(73., 53.), 179.);
        let moisture = Self::bed(uv, Vec2::new(19., 23.), 307.);
        Vec2::new(
            1. + 0.092 * root + 0.065 * cut + 0.028 * moisture,
            0.10 * root - 0.065 * cut + 0.12 * moisture,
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

    fn fragments(uv: Vec2) -> Vec2 {
        let tufts = 0.63 * Self::bed(uv, Vec2::new(27., 19.), 131.)
            + 0.37 * Self::bed(uv, Vec2::new(61., 83.), 19.);
        let soil = 0.36 * Self::bed(uv, Vec2::new(39., 47.), 241.)
            + 0.64 * Self::bed(uv, Vec2::new(153., 157.), 433.);
        Vec2::new(tufts, soil)
    }

    // Take centred differences of the filtered soil height. At each mip the
    // distance between neighbours doubles. Wrap both axes, including corners.
    fn slopes(pixels: &mut [[u8; 4]], side: usize, spacing: i32) {
        for y in 0..side {
            let above = (y + side - 1) % side;
            let below = (y + 1) % side;
            for x in 0..side {
                let height = |x: usize, y: usize| i32::from(pixels[y * side + x][1]);
                let dx = height((x + side - 1) % side, y) - height((x + 1) % side, y);
                let dz = height(x, above) - height(x, below);
                let slope = |d: i32| (128 + d / (2 * spacing)) as u8;
                let pixel = &mut pixels[y * side + x];
                pixel[2] = slope(dx);
                pixel[3] = slope(dz);
            }
        }
    }
}

impl Textures {
    /// Linear RGBA stores tuft breakup, soil grain and signed X/Z slopes.
    /// Generate this small sheet only after the blade buffers are released.
    pub(crate) fn turf_detail() -> Texture {
        const SIDE: u32 = 256;
        let mut data = Vec::with_capacity((SIDE * SIDE * 4) as usize);
        for y in 0..SIDE {
            for x in 0..SIDE {
                let uv = (Vec2::new(x as f32, y as f32) + 0.5) / SIDE as f32;
                let values = RootZone::fragments(uv);
                let [tuft, soil] = values.to_array().map(|v| ((1. + v) * 127.5).round() as u8);
                data.extend_from_slice(&[tuft, soil, 128, 128]);
            }
        }
        let mut detail = Self::mipped_as(SIDE, SIDE, data, Encoding::Linear);
        let mut pixels = detail.pixels().as_chunks_mut::<4>().0;
        let mut side = SIDE as usize;
        while side > 0 {
            let (level, rest) = pixels.split_at_mut(side * side);
            RootZone::slopes(level, side, SIDE as i32 / side as i32);
            pixels = rest;
            side /= 2;
        }
        Self::tiled(detail, 2)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::texture::Filter;

    #[test]
    fn neighbouring_patches_meet_on_all_sides() {
        for i in 0..=128 {
            let t = i as f32 / 128.;
            for uv in [Vec2::new(0., t), Vec2::new(t, 0.)] {
                let edge = if uv.x == 0. { Vec2::X } else { Vec2::Y };
                assert!((RootZone::lean(uv) - RootZone::lean(uv + edge)).abs() < 1e-5);
                assert!(RootZone::sample(uv).distance(RootZone::sample(uv + edge)) < 1e-5);
                assert!(RootZone::fragments(uv).distance(RootZone::fragments(uv + edge)) < 1e-5);
            }
        }
    }

    #[test]
    fn turf_detail_wraps_slopes_and_loses_grain_with_distance() {
        let detail = Textures::turf_detail();
        assert_eq!(detail.encoding, Encoding::Linear);
        assert_eq!(detail.repeat, [true; 2]);
        assert_eq!(detail.filter, Filter::Trilinear);
        assert_eq!(detail.bytes(), 349_524);
        assert_eq!(detail.levels().len(), 9);
        let mut previous = [f32::MAX; 4];
        for (index, (level, bytes)) in detail.levels().enumerate() {
            let side = 256 >> index;
            assert_eq!(level.width as usize, side);
            assert_eq!(level.height as usize, side);
            let pixels = bytes.as_chunks::<4>().0;
            let height = |x: usize, y: usize| i32::from(pixels[y * side + x][1]);
            for y in 0..side {
                for x in 0..side {
                    let [_, _, dx, dz] = pixels[y * side + x];
                    let slope = |a: i32, b: i32| 128 + (a - b) / (2 << index);
                    assert_eq!(
                        i32::from(dx),
                        slope(height((x + side - 1) % side, y), height((x + 1) % side, y))
                    );
                    assert_eq!(
                        i32::from(dz),
                        slope(height(x, (y + side - 1) % side), height(x, (y + 1) % side))
                    );
                }
            }
            for channel in 0..4 {
                let mean =
                    pixels.iter().map(|p| p[channel] as f32).sum::<f32>() / pixels.len() as f32;
                let variance = pixels
                    .iter()
                    .map(|p| (p[channel] as f32 - mean).powi(2))
                    .sum::<f32>()
                    / pixels.len() as f32;
                assert!(variance <= previous[channel] + 0.01);
                if index == 0 {
                    assert!(variance > 100.);
                }
                previous[channel] = variance;
            }
            if side == 1 {
                assert_eq!(pixels[0][2..], [128, 128]);
            }
        }
    }
}
