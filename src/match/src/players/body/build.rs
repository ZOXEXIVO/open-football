//! A second athletic cut in the same bind pose. Only pieces whose rest
//! surface changes need another buffer.
use super::{BodyParts, Grain, Head, Part, Profile};
use bevy::mesh::VertexAttributeValues;
use bevy::prelude::*;

#[derive(Default)]
pub(super) struct Variants {
    heads: Vec<Handle<Mesh>>,
    athletic: Vec<(Part, Handle<Mesh>)>,
}

impl Variants {
    const TAILORED: [Part; 7] = [
        Part::Torso,
        Part::TorsoLong,
        Part::UpperArm,
        Part::Forearm,
        Part::ForearmSleeved,
        Part::Thigh,
        Part::Shin,
    ];

    pub(super) fn cut(parts: &BodyParts, meshes: &mut Assets<Mesh>, grain: Grain) -> Self {
        let heads = (1..Profile::HEADS)
            .map(|id| meshes.add(Head::of(id).mesh(grain)))
            .collect();
        let athletic = Self::TAILORED
            .into_iter()
            .map(|part| {
                let mut mesh = meshes
                    .get(parts.standard(part))
                    .expect("fresh rest mesh")
                    .clone();
                Self::shape(&mut mesh, part);
                (part, meshes.add(mesh))
            })
            .collect();
        Self { heads, athletic }
    }

    pub(super) fn each(&self, visit: &mut impl FnMut(&Handle<Mesh>)) {
        for handle in self
            .heads
            .iter()
            .chain(self.athletic.iter().map(|(_, handle)| handle))
        {
            visit(handle);
        }
    }

    fn shape(mesh: &mut Mesh, part: Part) {
        let Some(VertexAttributeValues::Float32x3(mut normals)) =
            mesh.remove_attribute(Mesh::ATTRIBUTE_NORMAL)
        else {
            unreachable!()
        };
        let Some(VertexAttributeValues::Float32x3(points)) =
            mesh.attribute_mut(Mesh::ATTRIBUTE_POSITION)
        else {
            unreachable!()
        };
        for (point, normal) in points.iter_mut().zip(&mut normals) {
            let p = Vec3::from(*point);
            let shaped = Self::at(part, p);
            if shaped == p {
                continue;
            }
            // Inverse transpose of the local deformation. Coincident cuff,
            // seam and wrap vertices retain their matching smooth normals.
            let column = |axis| (Self::at(part, p + axis * 0.0001) - shaped) * 10000.0;
            let basis = Mat3::from_cols(column(Vec3::X), column(Vec3::Y), column(Vec3::Z));
            *normal = (basis.inverse().transpose() * Vec3::from(*normal))
                .normalize()
                .to_array();
            *point = shaped.to_array();
        }
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
        if matches!(part, Part::Torso | Part::TorsoLong) {
            mesh.generate_skinned_mesh_bounds()
                .expect("unchanged joints");
        }
    }

    fn at(part: Part, p: Vec3) -> Vec3 {
        let swell = |value: f32, center: f32, width: f32| {
            (1. - ((value - center) / width).powi(2)).max(0.).powi(2)
        };
        let limb = |scale| Vec3::new(p.x * scale, p.y, p.z * scale);
        match part {
            Part::Torso | Part::TorsoLong => {
                // Leave the hem, number and collar unchanged. The short
                // sleeve meets the upper arm in the same shoulder space.
                let side = (p.x.abs() / 0.18).min(1.0);
                let waist = 0.105 * swell(p.y, 0.12, 0.095) * side;
                let sleeve = 0.005 * swell(p.y, 0.420, 0.05) * ((side - 0.8) * 5.).clamp(0., 1.);
                Vec3::new(
                    p.x * (1. - waist) + p.x.signum() * sleeve,
                    p.y,
                    p.z * (1. + sleeve * 10.),
                )
            }
            Part::UpperArm => limb(1. + 0.10 * swell(p.y, -0.175, 0.092)),
            Part::Forearm | Part::ForearmSleeved => limb(1. + 0.11 * swell(p.y, -0.105, 0.098)),
            Part::Thigh => limb(1. + 0.085 * swell(p.y, -0.265, 0.148)),
            Part::Shin => limb(1. + 0.117 * swell(p.y, -0.161, 0.137)),
            _ => p,
        }
    }
}

impl BodyParts {
    pub(super) fn worn(&self, part: Part, profile: Profile) -> &Handle<Mesh> {
        if part == Part::Head && profile.head != 0 {
            return &self.variants.heads[profile.head - 1];
        }
        if profile.build != 0
            && let Some((_, handle)) = self
                .variants
                .athletic
                .iter()
                .find(|(piece, _)| *piece == part)
        {
            return handle;
        }
        self.standard(part)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shapes_share_their_meshes_and_keep_the_same_joints() {
        for grain in Grain::ALL {
            let mut meshes = Assets::default();
            let parts = BodyParts::new(&mut meshes, grain);
            let lean = Profile::default();
            let strong = Profile { head: 3, build: 1 };
            assert_eq!(parts.worn(Part::Boot, lean), parts.worn(Part::Boot, strong));
            assert_ne!(parts.worn(Part::Head, lean), parts.worn(Part::Head, strong));
            for part in Variants::TAILORED {
                let handle = parts.worn(part, strong);
                assert_eq!(handle, parts.worn(part, Profile { head: 0, ..strong }));
                let points = |key| {
                    meshes
                        .get(parts.worn(part, key))
                        .unwrap()
                        .attribute(Mesh::ATTRIBUTE_POSITION)
                        .unwrap()
                        .as_float3()
                        .unwrap()
                };
                let mut changed = 0;
                for (&a, &b) in points(lean).iter().zip(points(strong)) {
                    assert_eq!(a[1], b[1]);
                    if a != b {
                        changed += 1;
                    }
                    if matches!(part, Part::Torso | Part::TorsoLong)
                        && a[0].abs() < 0.13
                        && a[1] > 0.22
                    {
                        assert_eq!(a, b);
                    }
                }
                assert!(changed > 0);
                let normals = meshes
                    .get(handle)
                    .unwrap()
                    .attribute(Mesh::ATTRIBUTE_NORMAL)
                    .unwrap()
                    .as_float3()
                    .unwrap();
                assert!(normals.iter().all(|n| Vec3::from(*n).is_normalized()));
            }
            let shoulder = Vec3::new(0.19, 0.48, 0.);
            let waist = Vec3::new(0.15, 0.12, 0.);
            assert_eq!(Variants::at(Part::Torso, shoulder), shoulder);
            assert!(Variants::at(Part::Torso, waist).x / shoulder.x < waist.x / shoulder.x - 0.05);
            assert!(Variants::at(Part::Shin, Vec3::new(0.055, -0.16, 0.)).x > 0.06);
        }
    }
}
