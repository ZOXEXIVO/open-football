use super::{Bank, BankPlan, Stand, Stands, Stature, Terracing, Throng};
use crate::art::textures::Textures;
use crate::render::Aftermath;
use crate::render::asset::Handle;
use crate::render::batch::{Appearance, DrawList};
use crate::render::frustum::Frustum;
use crate::render::geometry::Geometry;
use crate::render::material::Material;
use crate::render::surface::Surface;
use crate::render::upload::Map;
use crate::render::{Held, Quality, VenueInfo};
use crate::scene::crowd::audience::{Audience, Fans};
use glam::{Mat4, Vec3};
use wasm_bindgen::JsValue;

struct Section {
    bounds: Bank,
    fans: Vec<Fans>,
    draws: DrawList,
}

/// Each bank has its own visibility. Opposite banks have identical
/// architecture, even when their spectators have different colours.
pub struct Terraces {
    pending: Vec<BankPlan>,
    architecture: [Option<Handle<Geometry>>; 2],
    seating: Appearance,
    sections: Vec<Section>,
    throng: Option<Throng>,
    audience: Option<Audience>,
}

impl Terraces {
    pub fn new(
        surface: &Surface,
        venue: &VenueInfo,
        teams: [Vec3; 4],
        quality: &Quality,
        crowd: Option<&str>,
    ) -> Result<Self, JsValue> {
        let map = Map::upload(surface, Held::Sheets, Textures::seating(teams[0]))?;
        let seating = Handle::new(Material {
            albedo: Some(map),
            emission: [0.028, 0.036, 0.048],
            roughness: 0.95,
            reflectance: 0.08,
            double_sided: true,
            receives_shadow: false,
            ..Default::default()
        });
        let stature = Stature::of(venue);
        let throng = Throng::of(quality.footprint(), quality.tier(), crowd);
        let audience = throng
            .map(|t| Audience::new(surface, stature, t, teams))
            .transpose()?;
        Ok(Self {
            pending: Stands::plan(stature),
            architecture: [None, None],
            seating,
            sections: Vec::with_capacity(4),
            throng,
            audience,
        })
    }

    pub fn remaining(&self) -> usize {
        self.pending.len()
    }

    pub fn raise(&mut self, surface: &Surface) -> Result<(), JsValue> {
        let Some(plan) = self.pending.last() else {
            return Ok(());
        };
        let shape = usize::from(plan.stand != Stand::Side);
        let layout = plan.layout(self.throng.unwrap_or(Throng::FULL));
        let geometry = match &self.architecture[shape] {
            Some(shared) => shared.clone(),
            None => {
                let mesh = Terracing::build(&plan.terrace, &layout);
                let geometry = Geometry::upload(surface, Held::Ground, &mesh, &[])?;
                self.architecture[shape] = Some(geometry.clone());
                geometry
            }
        };
        let mut draws = DrawList::default();
        draws.add(
            geometry,
            self.seating.clone(),
            Mat4::from_rotation_y(plan.turn),
            [1.; 4],
        );
        let fans = self
            .audience
            .as_ref()
            .map(|audience| {
                audience.fill(
                    surface,
                    &plan.terrace,
                    plan.stand,
                    plan.seed,
                    &layout,
                    Mat4::from_rotation_y(plan.turn),
                )
            })
            .transpose()?
            .unwrap_or_default();
        self.sections.push(Section {
            fans,
            bounds: plan.extent(),
            draws,
        });
        self.pending.pop();
        Ok(())
    }

    pub fn react(&mut self, score: &Aftermath) -> Result<usize, JsValue> {
        let mut writes = 0;
        for fans in self.sections.iter_mut().flat_map(|s| &mut s.fans) {
            writes += usize::from(fans.react(score)?);
        }
        Ok(writes)
    }

    pub fn spectators(
        &mut self,
        eye: Vec3,
        camera: &Frustum,
    ) -> impl Iterator<Item = &mut DrawList> {
        self.sections
            .iter_mut()
            .filter(move |s| !s.bounds.encloses(eye))
            .flat_map(|s| &mut s.fans)
            .filter(|fans| camera.intersects(fans.bounds))
            .map(|fans| &mut fans.draws)
    }

    pub fn visible(&mut self, eye: Vec3) -> impl Iterator<Item = &mut DrawList> {
        self.sections
            .iter_mut()
            .filter(move |section| !section.bounds.encloses(eye))
            .map(|section| &mut section.draws)
    }
}
