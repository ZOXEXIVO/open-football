//! The twenty approved home surfaces; one mesh and one shared grass texture.
//! Uses the viewer's grass, wear, UVs, tangent generation and material rasteriser.
use super::*;

#[path = "styles.rs"]
mod styles;

#[derive(Debug)]
pub(super) struct Style {
    pub(super) id: u8,
    #[cfg(test)]
    pub(super) name: &'static str,
    pub(super) pattern: Pattern,
    pub(super) bands: usize,
    albedo: [f32; 3],
    pub(super) contrast: f32,
    wear: f32,
    variation: f32,
    grain_scale: f32,
    seed: u32,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Pattern {
    Plain,
    Transverse,
    Longitudinal,
}

impl Style {
    pub(super) fn catalogue() -> &'static [Style; 20] {
        &styles::STYLES
    }
}

/// Chosen once during bring-up and reused by the surrounding grass.
#[derive(Clone, Copy)]
pub(crate) struct Surface {
    style: Option<&'static Style>,
    cell: f32,
}

impl Surface {
    /// Zero (old recordings) and unknown IDs retain the original surface.
    pub(super) fn from_id(id: u8) -> Self {
        Self {
            cell: Sward::CELL,
            style: id
                .checked_sub(1)
                .and_then(|i| Style::catalogue().get(i as usize))
                .filter(|style| style.id == id),
        }
    }

    pub(super) fn for_tier(mut self, tier: Tier) -> Self {
        if tier == Tier::Multisampled {
            self.cell = 0.22;
        }
        self
    }

    pub(super) fn mesh(self, upkeep: Upkeep) -> SurfaceMesh {
        self.style.map_or_else(
            || Sward::mow(upkeep, Pitch::TURF_TILE, self.cell),
            |style| style.mesh(upkeep, self.cell),
        )
    }

    pub(super) fn tile(self) -> f32 {
        Pitch::TURF_TILE * self.style.map_or(1.0, |style| style.grain_scale)
    }

    pub(super) fn colour(self) -> Vec3 {
        self.style.map_or(Vec3::ONE, Style::colour)
    }
}

impl Style {
    pub(super) fn mesh(&self, upkeep: Upkeep, cell: f32) -> SurfaceMesh {
        let colour = self.colour();
        let lengthwise = self.pattern == Pattern::Longitudinal;
        let span = if lengthwise {
            Vec2::new(Field::WIDTH, Field::LENGTH)
        } else {
            Vec2::new(Field::LENGTH, Field::WIDTH)
        };
        let count = self.bands.max(1);
        let offset = Vec2::new(self.seed as f32 * 3.71, self.seed as f32 * 1.93);
        let turned = Vec3::ONE + (upkeep.mow() - Vec3::ONE) * self.contrast;
        let rolls: Vec<f32> = (0..count)
            .map(|band| {
                1.0 + 0.18 * (Textures::hash(Vec2::new(band as f32, self.seed as f32)) * 2.0 - 1.0)
            })
            .collect();
        let tint = |band: usize| {
            colour
                * if band % 2 == 1 {
                    Vec3::ONE + (turned - Vec3::ONE) * rolls[band]
                } else {
                    Vec3::ONE
                }
        };
        // Shared boundaries keep the surface closed. Outermost boundaries stay fixed.
        let layout = Mowing {
            span,
            count,
            lengthwise,
            tile: Pitch::TURF_TILE * self.grain_scale,
            cell,
        };
        let wear = Wear::new(upkeep, self.wear);
        // Keep broad growth visible even on the smoothest plain fields.
        let variation = upkeep.rough() + 0.45 * (self.variation - 1.);
        layout.lay(
            |band| Pass {
                tint: tint(band),
                facing: if band % 2 == 1 { -1. } else { 1. },
                phase: Vec2::new(
                    Textures::hash(Vec2::new(band as f32, self.seed as f32)),
                    Textures::hash(Vec2::new(self.seed as f32, band as f32 + 29.)),
                ),
            },
            |point| Sward::ground(point, offset, wear, variation),
        )
    }

    fn colour(&self) -> Vec3 {
        let original = LinearRgba::from(Pitch::MOWN);
        let shade = LinearRgba::from(Color::srgb(self.albedo[0], self.albedo[1], self.albedo[2]));
        Vec3::new(
            shade.red / original.red,
            shade.green / original.green,
            shade.blue / original.blue,
        )
        .lerp(Vec3::ONE, 0.22)
    }
}
