use super::asset::Handle;
use super::texture::Texture;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Alpha {
    Opaque,
    Mask(f32),
    Coverage,
    /// Blend the fraction of each pixel covered by a painted line on the ground.
    Stroke,
    Blend,
}

impl Alpha {
    pub fn blended(self) -> bool {
        matches!(self, Self::Blend | Self::Stroke)
    }
}

#[derive(Debug)]
pub enum Grass<T> {
    /// Continuous playing surface or apron, with tuft and soil detail.
    Ground { detail: Handle<T>, seed: u32 },
    /// Individual leaves above the playing surface.
    Blades { seed: u32 },
}

/// Linear material parameters are independent of texture storage. The same
/// description can reference source images or their uploaded textures.
#[derive(Debug)]
pub struct Material<T = Texture> {
    pub color: [f32; 4],
    pub emission: [f32; 3],
    pub emission_from_albedo: bool,
    pub uv_scale: [f32; 2],
    pub instance_uv: bool,
    pub roughness: f32,
    pub metallic: f32,
    pub reflectance: f32,
    pub albedo: Option<Handle<T>>,
    pub normal: Option<Handle<T>>,
    pub fabric: Option<Handle<T>>,
    pub grass: Option<Grass<T>>,
    pub alpha: Alpha,
    pub unlit: bool,
    pub fog: bool,
    pub double_sided: bool,
    pub receives_shadow: bool,
    pub casts_shadow: bool,
}

impl<T> Default for Material<T> {
    fn default() -> Self {
        Self {
            color: [1.; 4],
            emission: [0.; 3],
            emission_from_albedo: false,
            uv_scale: [1.; 2],
            instance_uv: false,
            roughness: 0.5,
            metallic: 0.,
            reflectance: 0.5,
            albedo: None,
            normal: None,
            fabric: None,
            grass: None,
            alpha: Alpha::Opaque,
            unlit: false,
            fog: true,
            double_sided: false,
            receives_shadow: true,
            casts_shadow: true,
        }
    }
}

impl<T> Material<T> {
    pub fn srgb(rgb: [f32; 3]) -> [f32; 4] {
        let [r, g, b] = rgb.map(|channel| {
            if channel <= 0.04045 {
                channel / 12.92
            } else {
                ((channel + 0.055) / 1.055).powf(2.4)
            }
        });
        [r, g, b, 1.]
    }
}
