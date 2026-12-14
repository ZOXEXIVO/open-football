//! Shared geometry for one detail level and the objects attached to a single
//! player. Changing a pose updates instance rows and the two skin palettes.
use super::rig::Rig;
use super::tailoring::Part;
use super::{BodyParts, Drafts, Grain, Limb};
use crate::players::kit::{HairStyle, Outfit, Profile};
use crate::render::Held;
use crate::render::asset::Handle;
use crate::render::batch::{Appearance, DrawList, Object};
use crate::render::geometry::Geometry;
use crate::render::lighting::Lighting;
use crate::render::program::Program;
use crate::render::shadow::Shadow;
use crate::render::surface::Surface;
use glam::Mat4;
use wasm_bindgen::JsValue;

pub struct BodyCut {
    pub grain: Grain,
    pub triangles: usize,
    parts: BodyParts,
    shapes: Vec<Option<Handle<Geometry>>>,
}

impl BodyCut {
    pub fn upload(surface: &Surface, grain: Grain) -> Result<Self, JsValue> {
        let mut meshes = Drafts::default();
        let parts = BodyParts::new(&mut meshes, grain);
        let triangles = parts.triangles(&meshes);
        let shapes = meshes.finish(|mesh| Geometry::upload(surface, Held::Squad, &mesh, &[]))?;
        Ok(Self {
            grain,
            triangles,
            parts,
            shapes,
        })
    }

    fn worn(&self, part: Part, profile: Profile) -> Handle<Geometry> {
        self.shapes[self.parts.worn(part, profile).0]
            .as_ref()
            .expect("a finished body part")
            .clone()
    }
}

pub struct Figure {
    pub grain: Grain,
    rigid: DrawList,
    objects: Vec<(usize, Object)>,
    cloth: [DrawList; 2],
    palettes: [[[f32; 16]; 3]; 2],
    front: DrawList,
    plate: Option<Object>,
}

impl Figure {
    pub fn dress(cut: &BodyCut, rig: &Rig, outfit: &Outfit<Appearance>) -> Self {
        let keeper = rig.keeper();
        let mut figure = Self {
            grain: cut.grain,
            rigid: DrawList::default(),
            objects: Vec::with_capacity(rig.bones.len() + 1),
            cloth: Default::default(),
            palettes: rig.garments(),
            front: DrawList::default(),
            plate: None,
        };
        let shirt = if keeper { Part::TorsoLong } else { Part::Torso };
        for (draws, part) in figure.cloth.iter_mut().zip([shirt, Part::Pelvis]) {
            draws.add(
                cut.worn(part, outfit.profile),
                outfit.kit.clone(),
                Mat4::IDENTITY,
                [1.; 4],
            );
        }
        let mut add = |index: usize, part, material: &Appearance| {
            let object = figure.rigid.add(
                cut.worn(part, outfit.profile),
                material.clone(),
                rig.bones[index].world,
                [1.; 4],
            );
            figure.objects.push((index, object));
        };
        for (index, bone) in rig.bones.iter().enumerate() {
            let side = usize::from(bone.side() > 0.);
            let (part, material) = match bone.limb() {
                Limb::Torso | Limb::Pelvis => continue,
                Limb::Head => {
                    if outfit.hair_style != HairStyle::Shaved {
                        add(index, Part::Hair(outfit.hair_style.index()), &outfit.hair);
                    }
                    (Part::Head, &outfit.face)
                }
                Limb::Shoulder => (Part::UpperArm, &outfit.limb),
                Limb::Elbow if keeper => (Part::ForearmSleeved, &outfit.limb),
                Limb::Elbow => (Part::Forearm, &outfit.skin),
                Limb::Wrist if keeper => (Part::Glove, &outfit.hands),
                Limb::Wrist => (Part::Hand(side), &outfit.hands),
                Limb::Finger(_) => (Part::Finger, &outfit.hands),
                Limb::Knuckle(_) => (Part::Fingertip, &outfit.hands),
                Limb::Thumb => (Part::Thumb, &outfit.hands),
                Limb::ThumbTip => (Part::Thumbtip, &outfit.hands),
                Limb::Hip => (Part::Thigh, &outfit.limb),
                Limb::Knee => (Part::Shin, &outfit.kit),
                Limb::Ankle => (Part::Boot, &outfit.boots),
            };
            add(index, part, material);
        }
        let chest = rig.shirt[0];
        if let Some(number) = &outfit.number {
            add(chest, Part::Number, number);
        }
        if let Some(name) = &outfit.name {
            add(chest, Part::Name, name);
        }
        if let Some(name) = &outfit.name_front {
            figure.plate = Some(figure.front.add(
                cut.worn(Part::NameFront, outfit.profile),
                name.clone(),
                rig.bones[chest].world,
                [1.; 4],
            ));
        }
        figure
    }

    pub fn update(&mut self, rig: &Rig) {
        for &(bone, object) in &self.objects {
            self.rigid.set(object, rig.bones[bone].world, [1.; 4]);
        }
        if let Some(plate) = self.plate {
            self.front
                .set(plate, rig.bones[rig.shirt[0]].world, [1.; 4]);
        }
        self.palettes = rig.garments();
    }

    pub fn draw(
        &mut self,
        surface: &Surface,
        light: &Lighting,
        samples: u32,
        lineup: bool,
    ) -> Result<(), JsValue> {
        self.submit(surface, &light.program, lineup, |draws| {
            draws.draw(surface, Held::Squad, |m| {
                light.material(&surface.gl, m, samples)
            })
        })
    }

    pub fn shadow(
        &mut self,
        surface: &Surface,
        program: &Program,
        lineup: bool,
    ) -> Result<(), JsValue> {
        self.submit(surface, program, lineup, |draws| {
            Shadow::draw(surface, program, draws, Held::Squad)
        })
    }

    fn submit(
        &mut self,
        surface: &Surface,
        program: &Program,
        lineup: bool,
        mut draw: impl FnMut(&mut DrawList) -> Result<(), JsValue>,
    ) -> Result<(), JsValue> {
        let gl = &surface.gl;
        let skin = program.uniform("skinned")?;
        let bones = program.uniform("bones[0]")?;
        gl.uniform1i(Some(&skin), 1);
        for (list, palette) in self.cloth.iter_mut().zip(&self.palettes) {
            gl.uniform_matrix4fv_with_f32_array(Some(&bones), false, palette.as_flattened());
            draw(list)?;
        }
        gl.uniform1i(Some(&skin), 0);
        draw(&mut self.rigid)?;
        if lineup {
            draw(&mut self.front)?;
        }
        Ok(())
    }
}
