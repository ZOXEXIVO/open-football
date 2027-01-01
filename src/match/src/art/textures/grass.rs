//! Seamless tuft colour, lay and exposed ground detail.

use super::{Blades, Encoding, Texture, Textures};
use glam::Vec2;
use std::f32::consts::PI;

/// One curved leaf in texel space. At 512 texels per metre a blade is
/// only two texels wide, so its edges and its normal share the same coverage.
pub(super) struct Leaf {
    root: Vec2,
    along: Vec2,
    length: f32,
    width: f32,
    bend: f32,
    light: f32,
    dry: f32,
    cut: f32,
}

impl Leaf {
    pub(super) fn new(index: u32) -> Self {
        let random = |offset| Textures::hash01(index * 16 + offset);
        let coordinate = |axis| Textures::hash(Vec2::new(index as f32, axis)) * Blades::SIZE as f32;
        let root = Vec2::new(coordinate(1.), coordinate(2.));
        // A missed blade has a wider spread and keeps its uncut green tip.
        let standing = f32::from(random(8) < 0.05);
        let angle = RootZone::lean(root / Blades::SIZE as f32)
            + (random(2) - 0.5) * (1.24 + 1.5 * standing)
            + f32::from(random(3) < 0.16) * PI;
        let (sin, cos) = angle.sin_cos();
        Self {
            root,
            along: Vec2::new(sin, cos),
            length: (10. + 9. * random(4)) * (1. + 0.6 * standing),
            width: 1.85 + 0.85 * random(10),
            bend: (random(5) - 0.5) * 0.58,
            light: 0.74 + 0.52 * random(6),
            dry: 0.27 + 0.46 * random(7),
            cut: (1. - standing) * (0.25 + 0.75 * random(9)),
        }
    }

    // Scan the longer axis so each texel is visited once, even on a diagonal.
    // Project the texel centre onto the cross section before wrapping the
    // address. Rounding points along the spine leaves holes and doubled edges.
    pub(super) fn paint(&self, blades: &mut Blades) {
        let across = Vec2::new(self.along.y, -self.along.x);
        let major = usize::from(self.along.y.abs() >= self.along.x.abs());
        let minor = 1 - major;
        let start = self.root[major];
        let span = self.length * self.along[major];
        let low = start.min(start + span);
        let high = start.max(start + span);
        let scale = across[minor];
        let bend = self.bend / scale;
        let wrap = |v: i32| v.rem_euclid(Blades::SIZE as i32) as usize;
        for row in low.floor() as i32..high.ceil() as i32 {
            let t = ((row as f32 + 0.5 - start) / span).clamp(0., 1.);
            let centre = self.root[minor] + self.length * t * (self.along[minor] + bend * (1. - t));
            let half = self.width * 0.5 * (1. - t * (0.18 + 0.36 * t));
            let reach = (half + 0.5) / scale.abs();
            let tip = Textures::smooth((t - 0.88) / 0.12) * self.cut;
            let light = self.light * (0.79 + 0.36 * t) + 0.17 * tip;
            // Shaded roots run cooler than the sunlit tips.
            let dry = self.dry + 0.26 * (t - 0.5) + (0.95 - self.dry) * 0.43 * tip;
            let slope = self.along * (0.32 - 0.20 * t) + across * (self.bend * (1. - 2. * t));
            let edge = (row as f32 + 1.).min(high) - (row as f32).max(low);
            for col in (centre - reach).floor() as i32..(centre + reach).ceil() as i32 {
                let distance = (col as f32 + 0.5 - centre) * scale;
                let cover = edge * Textures::smooth(half + 0.5 - distance.abs());
                if cover == 0. {
                    continue;
                }
                let (x, y) = if major == 1 { (col, row) } else { (row, col) };
                let index = wrap(y) * Blades::SIZE as usize + wrap(x);
                // A shaded leaf can cover a brighter one. The two sides of
                // its folded face catch light at slightly different angles.
                blades.lit[index] += (light - blades.lit[index]) * cover;
                blades.dry[index] += (dry - blades.dry[index]) * cover;
                let face = (slope + across * (0.31 * distance)) * 112.;
                let previous = Vec2::from_array(blades.lay[index].map(f32::from));
                blades.lay[index] = previous.lerp(face, cover).to_array().map(|v| v as i8);
            }
        }
    }
}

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

    fn lean(uv: Vec2) -> f32 {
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
    fn diagonal_blades_keep_their_colour_and_lean_across_tile_corners() {
        let wrap = |v: f32| (v.floor() as i32).rem_euclid(Blades::SIZE as i32) as usize;
        // Each blade crosses both seams, once for each scan direction.
        for direction in [
            Vec2::new(0.6, 0.8),
            Vec2::new(-0.6, -0.8),
            Vec2::new(0.8, -0.6),
            Vec2::new(-0.8, 0.6),
        ] {
            let mut blades = Textures::seed();
            let leaf = Leaf {
                root: Vec2::splat(0.25) - direction * 7.5,
                along: direction,
                length: 15.,
                width: 2.4,
                bend: 0.,
                light: 1.1,
                dry: 0.3,
                cut: 0.,
            };
            leaf.paint(&mut blades);
            for step in 1..15 {
                let point = leaf.root + direction * step as f32;
                let i = wrap(point.y) * Blades::SIZE as usize + wrap(point.x);
                assert!(blades.lit[i] > 0.65 && blades.dry[i] < 0.65);
                let tilt = Vec2::from_array(blades.lay[i].map(f32::from));
                assert!(tilt.dot(direction) > 0.);
            }
        }
    }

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
