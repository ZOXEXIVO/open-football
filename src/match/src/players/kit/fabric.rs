//! All strips share one linear weave and roughness field. Averaging the
//! linear light multiplier before tinting avoids gamma shifts in distant kits.
use super::Swatch;
use crate::render::color::Color;
use crate::render::texture::{Encoding, Texture};
use std::f32::consts::TAU;
use std::sync::OnceLock;

pub(super) struct Fabric;

impl Fabric {
    const TILE: usize = 64;
    const GUTTER: usize = 8;
    const LEVELS: u32 = 4;

    fn yarn(slot: usize, x: usize, y: usize) -> f32 {
        if slot == 0 {
            return 1.;
        }
        let coordinate = |i: usize| {
            (i.clamp(Self::GUTTER, Self::TILE - Self::GUTTER - 1) - Self::GUTTER) as f32 / 47.
        };
        let (u, v) = (coordinate(x), coordinate(y));
        let thread = if (x + y).is_multiple_of(2) {
            0.026
        } else {
            -0.026
        };
        let hem = (1. - (v - 0.045).abs() * 52.).max(0.);
        let seam = (1. - ((u - 0.5).abs() - 0.35).abs() * 48.).max(0.);
        let knit = if slot == 2 || slot == 4 {
            0.079 * (TAU * u * 15.).cos() - 0.12 * hem + 0.036 * (TAU * v * 3.).sin()
        } else {
            let taper = (1. - v).powi(2);
            let folds = (TAU * (u * 4. + v * 0.40 + (TAU * v * 1.7).sin() * 0.10)).sin();
            let gather = (TAU * (v * 5. + (u - 0.5).abs() * 1.8)).cos();
            (0.068 + 0.082 * taper) * folds + 0.104 * taper * gather - 0.15 * seam - 0.10 * hem
        };
        (1. + knit + thread).clamp(0.65, 1.25)
    }

    fn weave() -> &'static Vec<Vec<f32>> {
        static WEAVE: OnceLock<Vec<Vec<f32>>> = OnceLock::new();
        WEAVE.get_or_init(|| {
            let mut size = Self::TILE;
            let base = (0..size * size * Swatch::SPAN)
                .map(|i| Self::yarn(i / size % Swatch::SPAN, i % size, i / (size * Swatch::SPAN)))
                .collect();
            let mut levels: Vec<Vec<f32>> = vec![base];
            for _ in 1..Self::LEVELS {
                let previous = levels.last().unwrap();
                let stride = size * Swatch::SPAN;
                size /= 2;
                let next = (0..size * size * Swatch::SPAN)
                    .map(|i| {
                        let at = (i / (stride / 2)) * 2 * stride + (i % (stride / 2)) * 2;
                        (previous[at]
                            + previous[at + 1]
                            + previous[at + stride]
                            + previous[at + stride + 1])
                            * 0.25
                    })
                    .collect();
                levels.push(next);
            }
            levels
        })
    }

    pub(super) fn sheet(colors: Option<[Color; Swatch::SPAN]>) -> Texture {
        let format = if colors.is_some() {
            Encoding::Srgb
        } else {
            Encoding::Linear
        };
        let palette = colors.map(|colors| {
            colors.map(|c| {
                let base = c.to_linear();
                (0..=96)
                    .map(|index| {
                        let k = 0.625 + index as f32 / 128.;
                        Color::linear_rgb(base.red * k, base.green * k, base.blue * k).to_u8_array()
                    })
                    .collect::<Vec<_>>()
            })
        });
        let mut pixels = Vec::with_capacity(Self::TILE.pow(2) * Swatch::SPAN * 16 / 3);
        for (mip, level) in Self::weave().iter().enumerate() {
            for (i, &shade) in level.iter().enumerate() {
                let slot = (i / (Self::TILE >> mip)) % Swatch::SPAN;
                let color = if let Some(colors) = &palette {
                    colors[slot][((shade - 0.625) * 128.).round() as usize]
                } else {
                    let rough = Swatch::ROUGHNESS[slot] + (1. - shade) * 0.27;
                    [0, (rough * 255.).round() as u8, 0, 255]
                };
                pixels.extend_from_slice(&color);
            }
        }
        Texture::new(
            (Swatch::SPAN * Self::TILE) as u32,
            Self::TILE as u32,
            format,
            pixels,
        )
        .expect("complete fabric tiles at every detail level")
    }

    pub(super) fn boot() -> Texture {
        let mut pixels = Vec::new();
        for y in 0..32 {
            for x in 0..64 {
                let u = (x as f32 + 0.5) / 64.;
                let v = (y as f32 + 0.5) / 32.;
                let wrap = (TAU * (u - 0.25)).cos();
                let line = |center: f32, width: f32| (1. - (v - center).abs() / width).max(0.);
                let seam = line(0.39 + 0.22 * wrap, 0.038);
                let heel = (0.5 - wrap).clamp(0., 1.) * line(0.62, 0.22);
                let tongue = ((wrap - 0.78) * 8.).clamp(0., 1.);
                let crossing = (u - 0.25).abs() * 2.8;
                let laces = ((TAU * (v * 8. + crossing)).cos() * 1.8).clamp(0., 1.);
                let light = if v < 0.14 {
                    0.35 + 0.28 * line(0.115, 0.035)
                } else if v > 0.91 {
                    0.44
                } else if v > 0.47 && wrap > 0.78 {
                    0.75 + tongue * (0.46 * laces - 0.21)
                } else {
                    0.93 - 0.32 * seam - 0.28 * heel - 0.24 * line(0.21, 0.032)
                };
                let ink = (light * 255.) as u8;
                pixels.extend_from_slice(&[ink, ink, ink, 255]);
            }
        }
        super::Textures::mipped(64, 32, pixels)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn padded_tiles_never_sample_another_color() {
        let colors = [
            Color::srgb(1., 0., 0.),
            Color::srgb(0., 1., 0.),
            Color::srgb(0., 0., 1.),
            Color::srgb(1., 0., 0.),
            Color::srgb(0., 1., 0.),
        ];
        let image = Fabric::sheet(Some(colors));
        let rough = Fabric::sheet(None);
        let mut start = 0;
        for (level, ((_, colors), (_, rough))) in image.levels().zip(rough.levels()).enumerate() {
            let tile = Fabric::TILE >> level;
            for i in 0..tile * tile * Swatch::SPAN {
                let slot = i / tile % Swatch::SPAN;
                let at = i * 4;
                let texel = &colors[at..at + 4];
                assert_eq!(texel[(slot + 1) % 3], 0);
                assert_eq!(texel[(slot + 2) % 3], 0);
                assert!(texel[slot % 3] > 190);
                let r = &rough[at..at + 4];
                assert!((140..=250).contains(&r[1]));
                assert_eq!(r[2], 0);
            }
            start += tile * tile * Swatch::SPAN;
        }
        assert_eq!(start * 4, image.bytes());
    }
}
