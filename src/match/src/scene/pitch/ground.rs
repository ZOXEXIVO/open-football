use super::{Pitch, Stature, Surface as Pattern, Sward, Upkeep};
use crate::art::textures::{Textures, Turf};
use crate::render::asset::Handle;
use crate::render::batch::DrawList;
use crate::render::color::Color;
use crate::render::geometry::Geometry;
use crate::render::material::{Alpha, Grass, Material};
use crate::render::mesh::Mesh;
use crate::render::surface::Surface;
use crate::render::texture::Texture;
use crate::render::upload::Map;
use crate::render::{Held, Tier, VenueInfo};
use crate::scene::field::Field;
use glam::{Mat4, Quat, Vec2, Vec3};
use std::f32::consts::{FRAC_PI_2, PI};
use wasm_bindgen::JsValue;

mod blades;
use blades::Blades;

const FIELD_UV: [f32; 2] = [1. / Field::LENGTH, 1. / Field::WIDTH];

/// The pitch and apron share the blade colour and growth maps.
pub struct Ground {
    upkeep: Upkeep,
    style: Pattern,
    grass: Handle<Map>,
    detail: Handle<Map>,
    blades: Blades,
    pub draws: DrawList,
}

impl Ground {
    pub fn turf(surface: &Surface, venue: &VenueInfo, tier: Tier) -> Result<Self, JsValue> {
        Self::prepared(surface, venue, tier, Textures::grass)
    }

    pub(crate) fn prepared(
        surface: &Surface,
        venue: &VenueInfo,
        tier: Tier,
        harvest: impl FnOnce(Color) -> Turf<Texture>,
    ) -> Result<Self, JsValue> {
        let upkeep = Upkeep::of(Stature::of(venue));
        let style = Pattern::from_id(venue.field_style).for_tier(tier);
        let sheets = harvest(upkeep.sward());
        let grass = Map::upload(surface, Held::Sheets, sheets.albedo)?;
        let relief = Map::upload(surface, Held::Sheets, sheets.relief)?;
        let detail = Map::upload(surface, Held::Sheets, Textures::turf_detail())?;
        let material = Material {
            color: [0.98, 0.96, 0.81, 1.],
            albedo: Some(grass.clone()),
            normal: Some(relief),
            uv_scale: FIELD_UV,
            reflectance: style.sheen(upkeep),
            grass: Some(Grass::Ground {
                detail: detail.clone(),
                seed: style.seed(),
            }),
            casts_shadow: false,
            ..Default::default()
        };
        let mut draws = DrawList::default();
        let mesh = style.mesh(upkeep);
        let geometry = Geometry::upload(surface, Held::Ground, &mesh, &[])?;
        let blades = Blades::plant(surface, &mesh, upkeep, tier, style.seed())?;
        draws.add(geometry, Handle::new(material), Mat4::IDENTITY, [1.; 4]);
        Ok(Self {
            upkeep,
            style,
            grass,
            detail,
            blades,
            draws,
        })
    }

    pub fn draw(
        &mut self,
        surface: &Surface,
        eye: Vec3,
        mut bind: impl FnMut(&Material<Map>) -> Result<(), JsValue>,
    ) -> Result<(), JsValue> {
        self.blades.draw(surface, eye, &mut bind)?;
        self.draws.draw(surface, Held::Ground, bind)
    }

    pub fn surround(&mut self, surface: &Surface) -> Result<(), JsValue> {
        let tint = self.style.colour();
        let material = Material {
            color: [0.84 * tint.x, 0.76 * tint.y, 0.58 * tint.z, 1.],
            albedo: Some(self.grass.clone()),
            uv_scale: FIELD_UV,
            grass: Some(Grass::Ground {
                detail: self.detail.clone(),
                seed: self.style.seed(),
            }),
            casts_shadow: false,
            ..Default::default()
        };
        let mesh = Sward::rough(self.upkeep, Vec2::new(320., 260.), self.style.tile());
        let geometry = Geometry::upload(surface, Held::Ground, &mesh, &[])?;
        self.draws.add(
            geometry,
            Handle::new(material),
            Mat4::from_translation(Vec3::NEG_Y * 0.01),
            [1.; 4],
        );
        Ok(())
    }

    pub fn lines(&mut self, surface: &Surface) -> Result<(), JsValue> {
        let paint = self.upkeep.paint();
        let material = Material {
            color: Material::<Map>::srgb([paint.red, paint.green, paint.blue]),
            albedo: Some(Map::upload(
                surface,
                Held::Sheets,
                Textures::chalk(self.upkeep.kept),
            )?),
            uv_scale: [1. / 0.72; 2],
            alpha: Alpha::Stroke,
            roughness: 0.9,
            double_sided: true,
            casts_shadow: false,
            ..Default::default()
        };
        let geometry = Geometry::upload(surface, Held::Ground, &Pitch::markings(), &[])?;
        self.draws
            .add(geometry, Handle::new(material), Mat4::IDENTITY, [1.; 4]);
        Ok(())
    }

    pub fn boards(&mut self, surface: &Surface) -> Result<(), JsValue> {
        let lit = self.upkeep.lit();
        let board = Handle::new(Material {
            color: Material::<Map>::srgb([0.200, 0.230, 0.300]),
            roughness: 0.65,
            ..Default::default()
        });
        let trim = Handle::new(Material {
            color: Material::<Map>::srgb([0.86, 0.90, 0.96]),
            emission: [0.16 * lit, 0.19 * lit, 0.24 * lit],
            roughness: 0.4,
            ..Default::default()
        });
        let artwork = Textures::board("OF", "OpenFootball", "open-football.org");
        let advert = Map::upload(surface, Held::Sheets, artwork)?;
        let frame = Geometry::upload(surface, Held::Ground, &Mesh::cuboid(), &[])?;
        let face = Geometry::upload(surface, Held::Ground, &Mesh::panel(), &[])?;
        let along = Field::HALF_LENGTH + Pitch::END_MARGIN;
        let across = Field::HALF_WIDTH + Pitch::SIDE_MARGIN;
        for (length, edges) in [
            (
                along * 2. + 0.14,
                [(Vec3::Z * across, PI), (Vec3::NEG_Z * across, 0.)],
            ),
            (
                across * 2. - 0.14,
                [
                    (Vec3::X * along, -FRAC_PI_2),
                    (Vec3::NEG_X * along, FRAC_PI_2),
                ],
            ),
        ] {
            let paint = Handle::new(Material {
                albedo: Some(advert.clone()),
                emission: [0.20 * lit, 0.24 * lit, 0.30 * lit],
                emission_from_albedo: true,
                uv_scale: [(length / 7.6).round().max(1.), 1.],
                roughness: 0.55,
                ..Default::default()
            });
            for (position, turn) in edges {
                let side = Mat4::from_rotation_translation(Quat::from_rotation_y(turn), position);
                let place = |width, height, depth, y, z| {
                    side * Mat4::from_translation(Vec3::new(0., y, z))
                        * Mat4::from_scale(Vec3::new(width, height, depth))
                };
                self.draws.add(
                    frame.clone(),
                    board.clone(),
                    place(length, 0.95, 0.14, 0.475, 0.),
                    [1.; 4],
                );
                self.draws.add(
                    frame.clone(),
                    trim.clone(),
                    place(length, 0.07, 0.22, 0.985, 0.),
                    [1.; 4],
                );
                // Reversing both X and Z turns the outer panel 180° so the
                // lettering reads left to right from the stands too.
                for facing in [1., -1.] {
                    self.draws.add(
                        face.clone(),
                        paint.clone(),
                        place(length * facing, 0.95, facing, 0.475, 0.11 * facing),
                        [1.; 4],
                    );
                }
            }
        }
        Ok(())
    }
}
