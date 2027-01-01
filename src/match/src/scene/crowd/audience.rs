use super::{
    Crowd, CrowdMesh, CrowdPalette, EndReaction, Figures, Posture, Seat, Seating, Stand, Stature,
    Terrace, Textures, Throng, Ticket,
};
use crate::render::asset::Handle;
use crate::render::batch::{Appearance, DrawList};
use crate::render::color::Color;
use crate::render::frustum::Bounds;
use crate::render::geometry::Geometry;
use crate::render::material::Material;
use crate::render::mesh::Attribute;
use crate::render::surface::Surface;
use crate::render::upload::Map;
use crate::render::{Aftermath, Held};
use glam::{Mat4, Quat, Vec2, Vec3};
use wasm_bindgen::JsValue;

pub(crate) struct Fans {
    pub bounds: Bounds,
    pub draws: DrawList,
    arms: Option<(EndReaction, Handle<Geometry>)>,
}

impl Fans {
    pub fn react(&mut self, score: &Aftermath) -> Result<bool, JsValue> {
        if let Some((reaction, geometry)) = &mut self.arms {
            return reaction.react(score, geometry);
        }
        Ok(false)
    }
}

/// A jacket and a head move with each seat. Their atlas coordinates
/// differ by a translation, so all four banks can use the same vertices.
pub(crate) struct Audience {
    palette: CrowdPalette,
    cloth: Appearance,
    limbs: Appearance,
    jackets: [Handle<Geometry>; 2],
    head: Handle<Geometry>,
    throng: Throng,
    stature: Stature,
}

impl Audience {
    pub fn new(
        surface: &Surface,
        stature: Stature,
        throng: Throng,
        teams: [Vec3; 4],
    ) -> Result<Self, JsValue> {
        let [home, trim, away, away_trim] = teams.map(|c| Color::srgb(c.x, c.y, c.z));
        let (palette, image) = Textures::crowd(home, trim, away, away_trim);
        let map = Map::upload(surface, Held::Sheets, image)?;
        let material = |instance_uv| {
            Handle::new(Material {
                color: Material::<Map>::srgb([0.52, 0.56, 0.62]),
                albedo: Some(map.clone()),
                roughness: 0.98,
                reflectance: 0.08,
                emission: [0.028, 0.036, 0.048],
                casts_shadow: false,
                receives_shadow: false,
                instance_uv,
                ..Default::default()
            })
        };
        let upload = |mesh| Geometry::upload(surface, Held::Crowd, &mesh, &[]);
        let jackets = [
            upload(Self::jacket(throng, &palette, Posture::Seated))?,
            upload(Self::jacket(throng, &palette, Posture::Standing))?,
        ];
        let head = upload(Self::skull(throng, &palette))?;
        Ok(Self {
            palette,
            cloth: material(true),
            limbs: material(false),
            jackets,
            head,
            throng,
            stature,
        })
    }

    fn origin() -> Seat {
        Seat {
            pivot: Vec3::ZERO,
            hips: 0.,
            size: 1.,
            turn: Quat::IDENTITY,
        }
    }

    fn jacket(throng: Throng, palette: &CrowdPalette, posture: Posture) -> CrowdMesh {
        let rings = Crowd::BODY.len().div_ceil(throng.ring_step);
        let mut mesh = Figures::reserve(
            rings * throng.body_sides,
            6 * (rings - 1) * throng.body_sides,
        );
        Crowd::torso(
            &mut mesh,
            &Self::origin(),
            posture,
            throng,
            palette,
            Vec2::ZERO,
        );
        mesh.geometry().expect("jacket rings")
    }

    fn skull(throng: Throng, palette: &CrowdPalette) -> CrowdMesh {
        let rings = Crowd::SKULL.len().div_ceil(throng.ring_step);
        let mut mesh = Figures::reserve(
            (rings + 1) * (throng.skull_sides + 1),
            3 * (2 * rings - 1) * throng.skull_sides,
        );
        Crowd::head(
            &mut mesh,
            &Self::origin(),
            throng,
            palette,
            0,
            Quat::IDENTITY,
        );
        mesh.geometry().expect("head rings")
    }

    fn posture(seat: Seat, facing: Quat) -> Mat4 {
        // The axes of each head ring turn towards the field. Its centre
        // stays above the shoulders and follows the original lean.
        Mat4::from_cols(
            (facing * seat.axis(Vec3::X)).extend(0.),
            seat.axis(Vec3::Y).extend(0.),
            (facing * seat.axis(Vec3::Z)).extend(0.),
            seat.pivot.extend(1.),
        )
    }

    pub fn fill(
        &self,
        surface: &Surface,
        terrace: &Terrace,
        stand: Stand,
        seed: u32,
        layout: &Seating,
        bank: Mat4,
    ) -> Result<Vec<Fans>, JsValue> {
        let people = Crowd::census(seed, terrace, layout, self.stature, stand);
        // Keep the original seats and reactions. Small groups let a camera
        // showing only the front rows skip the upper tiers and distant ends.
        Self::blocks(terrace, people)
            .into_iter()
            .filter(|tickets| !tickets.is_empty())
            .map(|tickets| self.block(surface, terrace, stand, tickets, bank))
            .collect()
    }

    fn blocks(terrace: &Terrace, people: Vec<Ticket>) -> Vec<Vec<Ticket>> {
        const ROWS: usize = 12;
        let columns = (terrace.length / 36.).ceil().max(1.) as usize;
        let count = terrace.rows.div_ceil(ROWS) * columns;
        let mut blocks: Vec<Vec<Ticket>> = (0..count).map(|_| Vec::new()).collect();
        for ticket in people {
            let column = ((ticket.x / terrace.length + 0.5) * columns as f32) as usize;
            let index = ticket.row / ROWS * columns + column.min(columns - 1);
            blocks[index].push(ticket);
        }
        blocks
    }

    fn block(
        &self,
        surface: &Surface,
        terrace: &Terrace,
        stand: Stand,
        people: Vec<Ticket>,
        bank: Mat4,
    ) -> Result<Fans, JsValue> {
        // Include the full reach of standing supporters with raised arms.
        let bounds = Bounds::around(
            people.iter().map(|ticket| {
                let step = terrace.step(ticket.row);
                bank.transform_point3(Vec3::new(
                    ticket.x,
                    step.y + 1.,
                    step.x + terrace.tread * 0.5,
                ))
            }),
            1.8,
        );
        let moving = people.iter().filter(|p| p.moving).count();
        let standing = people.iter().filter(|p| p.posture.afoot()).count();
        let fixed = people.len() - moving;
        let throng = self.throng;
        let sides = throng.limb_sides;
        let mut limbs = Figures::reserve(
            fixed * 2 * (4 * sides + 1) + standing * Figures::leg_vertices(throng),
            fixed * 30 * sides + standing * Figures::leg_indices(throng),
        );
        let mut reaction = EndReaction::new(stand, moving);
        let mut draws = DrawList::default();
        for ticket in people {
            let (seat, coat) = Crowd::place(terrace, &self.palette, &ticket);
            let coat_shape = usize::from(ticket.posture.afoot());
            let jacket = bank * Self::posture(seat, Quat::IDENTITY);
            draws.add(
                self.jackets[coat_shape].clone(),
                self.cloth.clone(),
                jacket,
                [coat.x, coat.y, 0., 0.],
            );
            let face = self.palette.head(ticket.head) - self.palette.head(0);
            let head = bank * Self::posture(seat, Crowd::facing(ticket.dress));
            draws.add(
                self.head.clone(),
                self.cloth.clone(),
                head,
                [face.x, face.y, 0., 0.],
            );
            Crowd::limbs(
                &mut limbs,
                seat,
                throng,
                &self.palette,
                coat,
                ticket,
                &mut reaction,
            );
        }
        if let Some(mesh) = limbs.geometry() {
            let geometry = Geometry::upload(surface, Held::Crowd, &mesh, &[])?;
            draws.add(geometry, self.limbs.clone(), bank, [1.; 4]);
        }
        let arms = if let Some(mesh) = reaction.geometry() {
            let geometry = Geometry::upload(
                surface,
                Held::Crowd,
                &mesh,
                &[Attribute::Position, Attribute::Normal],
            )?;
            draws.add(geometry.clone(), self.limbs.clone(), bank, [1.; 4]);
            Some((reaction, geometry))
        } else {
            None
        };
        Ok(Fans {
            bounds,
            draws,
            arms,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::config::VenueInfo;

    #[test]
    fn splitting_a_stand_preserves_every_seat_and_reacting_supporter() {
        let terrace = Terrace {
            length: 92.,
            rows: 27,
            from: 44.,
            riser: 0.7,
            tread: 0.95,
            slab: 1.9,
        };
        let stature = Stature::of(&VenueInfo::default());
        for throng in [Throng::FULL, Throng::SPARE, Throng::HANDHELD] {
            let layout = Seating::plan(&terrace, throng);
            let people = Crowd::census(7, &terrace, &layout, stature, Stand::HomeEnd);
            let key = |t: &Ticket| (t.row, t.x.to_bits(), t.roll, t.moving);
            let mut original: Vec<_> = people.iter().map(key).collect();
            let blocks = Audience::blocks(&terrace, people);
            assert!(blocks.iter().filter(|b| !b.is_empty()).count() > 1);
            let mut grouped: Vec<_> = blocks.iter().flatten().map(key).collect();
            original.sort_unstable();
            grouped.sort_unstable();
            assert_eq!(original, grouped);
        }
    }
}
