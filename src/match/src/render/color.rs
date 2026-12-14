//! The artwork and captions use encoded sRGB. Light calculations use linear RGB.
use super::material::Material;
use super::texture::Texture;
use crate::app::config::Rgba;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color {
    pub red: f32,
    pub green: f32,
    pub blue: f32,
    pub alpha: f32,
}

impl From<Rgba> for Color {
    fn from(Rgba(value): Rgba) -> Self {
        let [r, g, b, a] = value.map(|c| f32::from(c) / 255.);
        Self::srgba(r, g, b, a)
    }
}
impl Color {
    pub const WHITE: Self = Self::srgb(1., 1., 1.);
    pub const BLACK: Self = Self::srgb(0., 0., 0.);
    pub const fn srgb(red: f32, green: f32, blue: f32) -> Self {
        Self::srgba(red, green, blue, 1.)
    }
    pub const fn srgba(red: f32, green: f32, blue: f32, alpha: f32) -> Self {
        Self {
            red,
            green,
            blue,
            alpha,
        }
    }
    pub fn with_alpha(self, alpha: f32) -> Self {
        Self { alpha, ..self }
    }
    pub fn to_f32_array(self) -> [f32; 4] {
        [self.red, self.green, self.blue, self.alpha]
    }
    pub fn to_linear(self) -> LinearRgba {
        self.into()
    }
    pub fn linear_rgb(red: f32, green: f32, blue: f32) -> Self {
        let [r, g, b] = [red, green, blue].map(|c| {
            if c <= 0.0031308 {
                c * 12.92
            } else {
                1.055 * c.powf(1. / 2.4) - 0.055
            }
        });
        Self::srgb(r, g, b)
    }
    pub fn to_u8_array(self) -> [u8; 4] {
        self.to_f32_array()
            .map(|c| (c.clamp(0., 1.) * 255.).round() as u8)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct LinearRgba {
    pub red: f32,
    pub green: f32,
    pub blue: f32,
    pub alpha: f32,
}
impl LinearRgba {
    pub fn to_f32_array(self) -> [f32; 4] {
        [self.red, self.green, self.blue, self.alpha]
    }
}
impl From<Color> for LinearRgba {
    fn from(color: Color) -> Self {
        let [red, green, blue, _] = Material::<Texture>::srgb([color.red, color.green, color.blue]);
        Self {
            red,
            green,
            blue,
            alpha: color.alpha,
        }
    }
}
