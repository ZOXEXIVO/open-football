use super::*;
/// One of [`BodyParts`]'s meshes, by name.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Part {
    Torso,
    TorsoLong,
    Pelvis,
    Head,
    /// By [`HairStyle`](crate::players::kit::HairStyle) index.
    Hair(usize),
    UpperArm,
    Forearm,
    ForearmSleeved,
    /// `[0]` left.
    Hand(usize),
    Glove,
    Finger,
    Fingertip,
    Thumb,
    Thumbtip,
    Thigh,
    Shin,
    Boot,
    Number,
    Name,
    NameFront,
}

impl BodyParts {
    /// The mesh this cut makes of `part`.
    pub(super) fn standard(&self, part: Part) -> &Piece {
        match part {
            Part::Torso => &self.torso,
            Part::TorsoLong => &self.torso_long,
            Part::Pelvis => &self.pelvis,
            Part::Head => &self.head,
            Part::Hair(style) => self.hair[style]
                .as_ref()
                .expect("every cut has the same hair styles"),
            Part::UpperArm => &self.upper_arm,
            Part::Forearm => &self.forearm,
            Part::ForearmSleeved => &self.forearm_sleeved,
            Part::Hand(side) => &self.hand[side],
            Part::Glove => &self.glove,
            Part::Finger => &self.finger,
            Part::Fingertip => &self.fingertip,
            Part::Thumb => &self.thumb,
            Part::Thumbtip => &self.thumbtip,
            Part::Thigh => &self.thigh,
            Part::Shin => &self.shin,
            Part::Boot => &self.boot,
            Part::Number => &self.number,
            Part::Name => &self.name,
            Part::NameFront => &self.name_front,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Well inside each band a man is cut at that band's grain, whatever he
    /// was cut at before.
    #[test]
    fn a_man_is_cut_by_his_height_on_the_screen() {
        for was in Grain::ALL {
            assert_eq!(was.at_height(2000.0, Grain::FULL), Grain::FULL);
            assert_eq!(was.at_height(280.0, Grain::FULL), Grain::SPARE);
            assert_eq!(was.at_height(60.0, Grain::FULL), Grain::FAR);
        }
    }

    /// A man the camera holds near a boundary keeps his grain until he is
    /// past it by the hysteresis, either way.
    #[test]
    fn a_man_at_a_boundary_is_not_recut_every_frame() {
        for (rank, boundary) in Grain::COARSER_BELOW.into_iter().enumerate() {
            let (finer, coarser) = (Grain::ALL[rank], Grain::ALL[rank + 1]);
            assert_eq!(finer.at_height(boundary * 0.95, Grain::FULL), finer);
            assert_eq!(coarser.at_height(boundary * 1.05, Grain::FULL), coarser);
            assert_eq!(finer.at_height(boundary * 0.8, Grain::FULL), coarser);
            assert_eq!(coarser.at_height(boundary * 1.2, Grain::FULL), finer);
        }
    }

    /// The finest grain is the machine's: a man filling a post-processed
    /// screen is cut no finer than SPARE, and on `?grain=far` nobody is cut
    /// finer than FAR.
    #[test]
    fn nobody_is_cut_finer_than_his_machine_draws() {
        let finest = Grain::of(Tier::PostProcessed, None);
        assert_eq!(finest, Grain::SPARE);
        for &was in finest.and_coarser() {
            assert_eq!(was.at_height(5000.0, finest), Grain::SPARE);
        }
        let far = Grain::of(Tier::Multisampled, Some("far"));
        for pixels in [10.0, 300.0, 5000.0] {
            assert_eq!(Grain::FAR.at_height(pixels, far), Grain::FAR);
        }
        assert_eq!(Grain::of(Tier::Multisampled, None), Grain::FULL);
    }

    /// From the gantry at rest, a man on the centre spot of a 1080-row target
    /// is under a hundred pixels tall, and cut FAR. Nothing behind the lens is
    /// drawn at all.
    #[test]
    fn the_rest_shot_cuts_the_middle_of_the_pitch_far() {
        let eye = Vec3::new(0., Physique::STATURE * 0.5, -84.);
        let height = |at| Grain::projected(eye, Vec3::Z, 0.265, 1080, at, 1.);
        let pixels = height(Vec3::ZERO);
        assert!((80.0..95.0).contains(&pixels), "he is {pixels:.0} px tall");
        assert_eq!(Grain::FULL.at_height(pixels, Grain::FULL), Grain::FAR);
        assert_eq!(height(Vec3::new(0., 0., -90.)), 0.);
    }

    #[test]
    fn every_mesh_a_man_wears_can_be_cut_again() {
        use Part::*;
        let profile = Profile { head: 4, build: 1 };
        let mut counts = Vec::new();
        for grain in [Grain::SPARE, Grain::FAR] {
            let mut meshes = Drafts::default();
            let parts = BodyParts::new(&mut meshes, grain);
            let mut vertices = 0;
            for part in [
                Torso,
                TorsoLong,
                Pelvis,
                Head,
                Hair(1),
                UpperArm,
                Forearm,
                ForearmSleeved,
                Hand(0),
                Hand(1),
                Glove,
                Finger,
                Fingertip,
                Thumb,
                Thumbtip,
                Thigh,
                Shin,
                Boot,
                Number,
                Name,
                NameFront,
            ] {
                let mesh = meshes
                    .get(parts.worn(part, profile))
                    .expect("missing wearable");
                mesh.validate().unwrap();
                vertices += mesh.positions.len();
            }
            counts.push(vertices);
        }
        assert!(counts[1] < counts[0]);
    }

    #[test]
    fn a_grain_not_yet_cut_falls_back_to_the_coarsest_there_is() {
        assert_eq!(Grain::FAR.available(Grain::SPARE, 1), 0);
        assert_eq!(Grain::SPARE.available(Grain::SPARE, 1), 0);
        assert_eq!(Grain::FAR.available(Grain::SPARE, 2), 1);
    }
}
