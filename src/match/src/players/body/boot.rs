//! Ankle-local football boot. The upper, plate and studs share one material
//! and stay in the same rigid draw at every detail level.
use super::{BodyParts, Drafts, Grain, Mesh, Physique, Piece, Relief, Ring, Sculptor};
use glam::Vec3;

impl BodyParts {
    pub(super) fn cut_boot(meshes: &mut Drafts, grain: Grain) -> Piece {
        let mut upper = Self::upper(grain);
        // Keep the plate edge crisp. The studs end on the same plane the
        // motion solver uses for contact with the grass.
        let mut plate = Sculptor::new(grain.sides, Relief::SMOOTH);
        plate.loft(
            &[
                Ring::squared(-0.031, 0.045, 0.121, 0.037, 2.58),
                Ring::squared(-0.028, 0.050, 0.128, 0.038, 2.64),
                Ring::squared(-0.019, 0.051, 0.130, 0.038, 2.55),
            ],
            Vec3::ZERO,
        );
        Self::shape_boot(&mut plate);
        for uv in &mut plate.uvs {
            uv[1] = 0.025 + 0.105 * uv[1];
        }
        upper = Sculptor::joined(upper, plate.build());
        if grain != Grain::FAR {
            upper = Sculptor::joined(upper, Self::studs(grain));
        }
        meshes.add(upper)
    }

    fn upper(grain: Grain) -> Mesh {
        // The shin ends 35 mm behind the ankle joint in this frame.
        // Taper from the toe box to the tongue, then wrap the heel.
        let outline = [
            Ring::squared(-0.023, 0.051, 0.129, 0.038, 2.54),
            Ring::squared(-0.010, 0.053, 0.130, 0.039, 2.52),
            Ring::squared(0.006, 0.052, 0.123, 0.035, 2.46),
            Ring::squared(0.017, 0.049, 0.108, 0.023, 2.40),
            Ring::squared(0.035, 0.045, 0.081, -0.003, 2.27),
            Ring::squared(0.055, 0.043, 0.061, -0.021, 2.18),
            Ring::squared(0.063, 0.040, 0.052, -0.028, 2.10),
            Ring::squared(0.068, 0.035, 0.043, -0.033, 2.05),
        ];
        let mut form = Sculptor::new(grain.sides, Relief::SMOOTH);
        form.loft(&Sculptor::curved(grain, &outline), Vec3::ZERO);
        Self::shape_boot(&mut form);
        for uv in &mut form.uvs {
            uv[1] = 0.15 + 0.84 * uv[1];
        }
        form.build()
    }

    // Shape the waist and heel and roll up the toe before computing normals.
    fn shape_boot(form: &mut Sculptor) {
        for [x, y, z] in &mut form.positions {
            let instep = (1. - ((*z - 0.005) / 0.063).powi(2)).max(0.).powi(2);
            let heel = (0.02 - *z).clamp(0., 0.08) / 0.08;
            *x *= 1. - 0.14 * instep - 0.12 * heel;
            *y += 0.012 * ((*z - 0.108).max(0.) / 0.061).powi(2)
                + 0.006 * instep * (1. - (*y + 0.03) / 0.05).max(0.);
        }
    }

    fn studs(grain: Grain) -> Mesh {
        let mut studs = Sculptor::new(grain.blob_sides.min(12), Relief::SMOOTH);
        for (z, spread) in [
            (-0.060, 0.023),
            (-0.024, 0.025),
            (0.048, 0.029),
            (0.087, 0.032),
            (0.127, 0.026),
        ] {
            for x in [-spread, spread] {
                studs.loft(
                    &[
                        Ring::oval(-Physique::SOLE, 0.006, 0.008),
                        Ring::oval(-0.035, 0.008, 0.010),
                        Ring::oval(-0.025, 0.010, 0.013),
                    ],
                    Vec3::new(x, 0., z),
                );
            }
        }
        studs.uvs.fill([0.5, 0.055]);
        studs.build()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_plate_and_studs_share_the_stride_contact_plane() {
        for grain in Grain::ALL {
            let mut meshes = Drafts::default();
            let boot = BodyParts::cut_boot(&mut meshes, grain);
            let mesh = meshes.get(&boot).unwrap();
            let mut heel = false;
            let mut forefoot = false;
            for &[_, y, z] in &mesh.positions {
                assert!(y >= -Physique::SOLE - 1e-5);
                if (y + Physique::SOLE).abs() < 1e-5 {
                    heel |= z < -0.035;
                    forefoot |= z > 0.1;
                }
            }
            // At distance only the plate is drawn. The stud tips on
            // both ends carry the full and medium detail boots.
            if grain != Grain::FAR {
                assert!(heel && forefoot);
            }
            let toe = mesh
                .positions
                .iter()
                .max_by(|a, b| a[2].total_cmp(&b[2]))
                .unwrap();
            assert!(toe[2] > 0.15 && toe[1] > -0.025);
        }
    }
}
