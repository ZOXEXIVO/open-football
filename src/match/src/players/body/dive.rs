//! **A keeper's dive, as his limbs make it**: the push off one leg with the
//! other knee driven through, the reach toward where the ball is rather than
//! over his head whatever the flight, and the give of the landing.
use super::*;

/// Open-handed reach along the committed flight. A recorded contact can
/// refine either arm, but even a miss should be aimed at the right height.
#[derive(Clone, Copy, Default, PartialEq)]
pub(crate) struct DiveReach {
    pub drive: f32,
    pub elevation: f32,
    pub brace: f32,
}

impl DiveReach {
    /// On a high save the hips travel over the planted foot. As they
    /// turn over, lower them by the loss of vertical leg length.
    pub(crate) fn hip_lift(self, tilt: f32, height: f32) -> f32 {
        let high = self.elevation.clamp(0., 1.);
        let airborne = (height / 0.3).clamp(0., 1.);
        let drop = 1. - (1. - tilt * tilt).max(0.).sqrt();
        let toe_off = 0.09 * (1. - self.brace);
        self.drive * high * airborne * (Carriage::SETTLE * (tilt - drop) + toe_off)
    }

    pub(super) fn shoulder(self, gait: &Gait, side: f32, free: Quat) -> Quat {
        if self.drive == 0. {
            return free;
        }
        let lead = side * gait.lead > 0.;
        // Aim in pitch space, undo the roll of the trunk, then bend
        // around the same elbow hinge as the final glove placement.
        let angle = self.elevation + gait.over;
        let (up, across) = angle.sin_cos();
        let forward = if lead { 0.32 } else { 0.74 };
        let reach = Vec3::new(gait.lead * across, up, forward).normalize();
        let arm = Quat::from_rotation_arc(Vec3::Z, reach)
            * Quat::from_rotation_z(side * if lead { -0.35 } else { 0.6 })
            * Quat::from_rotation_x(-FRAC_PI_2);
        let support = Quat::from_rotation_z(side * if lead { 0.38 } else { 0.85 })
            * Quat::from_rotation_x(if lead { -1.55 } else { -0.76 });
        let aimed = Joint::lifted(arm, support, self.brace);
        Joint::lifted(free, aimed, self.drive * if lead { 1. } else { 0.68 })
    }

    pub(super) fn elbow(self, gait: &Gait, side: f32, free: Quat) -> Quat {
        if self.drive == 0. {
            return free;
        }
        let lead = side * gait.lead > 0.;
        let fold = if lead { 0.18 } else { 0.72 };
        let angle = fold + (1.32 - fold) * self.brace;
        free.slerp(Quat::from_rotation_x(-angle), self.drive)
    }
}

impl Physique {
    pub(crate) fn watch_save(
        gait: &Gait,
        posture: &Posture,
        target: Option<(Vec3, f32)>,
        previous: Option<Quat>,
        dt: f32,
    ) -> Option<Quat> {
        if previous.is_none() && target.is_none() {
            return None;
        }
        let head = Joint::new(Limb::Head, 0., Vec3::Y * Self::TORSO);
        let free = head.pose_in(gait, posture);
        let desired = target.map_or(free, |(point, weight)| {
            free.slerp(Self::sightline(gait, posture, point), weight)
        });
        // A deflection can cross the entire field of view in a frame.
        // Allow the eyes to lose it while the head catches up.
        if let Some(from) = previous {
            let turn = from.angle_between(desired);
            let limit = 7.5 * dt;
            if turn > limit && turn > 1e-4 {
                return Some(from.slerp(desired, limit / turn));
            }
        }
        target.map(|_| desired)
    }

    fn sightline(gait: &Gait, posture: &Posture, target: Vec3) -> Quat {
        // The reach can turn the shoulders independently of the hips.
        // Look from the neck in the solved chest frame, including that turn.
        let chest = Joint::new(Limb::Torso, 0., Vec3::Y * Self::HIP);
        let turn = chest.pose_in(gait, posture);
        let local = turn.inverse() * (target - chest.place_in(posture, turn));
        let to = local - Vec3::Y * (Self::TORSO + 0.10);
        let yaw = to.x.atan2(to.z.max(0.18)).clamp(-1.05, 1.05);
        let pitch = to.y.atan2(to.x.hypot(to.z).max(0.2)).clamp(-0.74, 0.62);
        Quat::from_rotation_y(yaw) * Quat::from_rotation_x(-pitch)
    }
}

impl Joint {
    /// **The arm reaching along the grass in front of him**, as the shoulder
    /// pitch of a smother — see [`Gait::smother`]. Straight out from the
    /// chest, which on a body lying on its side is along the turf toward the
    /// ball rather than past the head.
    const SMOTHER_SHOULDER: f32 = -1.62;
    /// …and how far the two hands come in toward each other doing it: a
    /// smother is both gloves on one ball, not a span across a goal.
    const SMOTHER_GATHER: f32 = 0.55;
    /// **The push**, as the hip and knee the two legs leave the ground with:
    /// the one he drives off straight out behind him, the other thigh
    /// thrown forward and up across him with the knee bent under it. What a
    /// diving keeper's legs look like for the first tenth of a second, and
    /// the whole of what makes a dive a jump rather than a fall.
    const PUSH_HIP: f32 = 0.40;
    const PUSH_KNEE: f32 = 0.04;
    const DRIVEN_HIP: f32 = -1.05;
    const DRIVEN_KNEE: f32 = 1.75;
    /// **The landing's give**, per unit of [`Gait::thud`]: the trunk curling
    /// harder over the impact and the knees and elbows folding with it, then
    /// all of it springing back.
    const THUD_CURL: f32 = 0.30;
    const THUD_KNEE: f32 = 0.45;
    const THUD_ELBOW: f32 = -0.40;
    /// How far the trunk leans into a take-off he is loading for, in radians
    /// at a full coil — see [`Gait::coil`].
    const COIL_LEAN: f32 = 0.32;

    /// The leading arm's shoulder at full stretch: over his head for a dive
    /// across his goal, out in front of his chest for one at a man's feet.
    pub(super) fn reach_shoulder(gait: &Gait) -> f32 {
        Self::REACH_SHOULDER + (Self::SMOTHER_SHOULDER - Self::REACH_SHOULDER) * gait.smother
    }

    /// …and how much of the span between the gloves a smother keeps.
    pub(super) fn reach_span(gait: &Gait) -> f32 {
        1.0 - Self::SMOTHER_GATHER * gait.smother
    }

    /// **This leg in the air**, as `(hip, knee)`: out of the push and into
    /// the trail. `leading` is +1 for the leg on the side he is going to,
    /// which is the one he drives off, and −1 for the other.
    pub(super) fn dive_leg(gait: &Gait, leading: f32, trailing: f32) -> (f32, f32) {
        // A low interception folds the legs underneath the body. A
        // lateral dive opens the hips and lets the far boot trail later.
        let fold = gait.smother;
        let trail = (
            Self::DIVE_HIP + Self::DIVE_SCISSOR_HIP * leading * (1. - 0.6 * fold) - 0.48 * fold,
            Self::DIVE_KNEE
                + Self::DIVE_SCISSOR_KNEE * trailing * (1. - 0.5 * fold)
                + fold * (0.60 + 0.25 * leading),
        );
        let near = leading.max(0.0);
        let far = (-leading).max(0.0);
        let push = (
            Self::PUSH_HIP * near + Self::DRIVEN_HIP * far,
            Self::PUSH_KNEE * near + Self::DRIVEN_KNEE * far,
        );
        let flown = (1.0 - gait.push) * (1. - 0.36 * far * (1. - gait.stretch));
        (
            push.0 + (trail.0 - push.0) * flown,
            push.1 + (trail.1 - push.1) * flown,
        )
    }

    /// How much of the flight pose his legs are in: the push from the first
    /// frame, the trail as the extension opens.
    pub(super) fn diving_legs(gait: &Gait) -> f32 {
        (gait.dive * (1. - gait.grounded)).max(gait.push) * (1.0 - gait.jump)
    }

    /// **The elbow opens after the shoulder has**, which is what makes the
    /// forearm whip out rather than swing out on a straight arm: the same
    /// extension, arriving later down the chain.
    pub(super) fn unfolding(gait: &Gait) -> f32 {
        gait.stretch.max(0.0).powf(1.6)
    }

    /// The landing, as the curl it adds to the trunk.
    pub(super) fn thud_curl(gait: &Gait) -> f32 {
        Self::THUD_CURL * gait.thud
    }

    pub(super) fn thud_knee(gait: &Gait) -> f32 {
        Self::THUD_KNEE * gait.thud
    }

    pub(super) fn thud_elbow(gait: &Gait) -> f32 {
        Self::THUD_ELBOW * gait.thud
    }

    /// Brace on the lower shoulder as the ball spills away. Keep the
    /// chest from curling down over a ball that has stopped at his side.
    pub(super) fn spill_support(gait: &Gait) -> Quat {
        let support = gait.spill * (gait.grounded * 3.).min(1.);
        if support == 0. {
            return Quat::IDENTITY;
        }
        Quat::from_rotation_x(-0.55 * support.abs()) * Quat::from_rotation_z(-0.65 * support)
    }

    /// The trunk leaning out over the take-off he is loading for, as a
    /// rotation: rolled toward the side it goes and pitched along it.
    pub(super) fn coiling(gait: &Gait) -> Quat {
        Quat::from_rotation_z(-Self::COIL_LEAN * gait.coil.x)
            * Quat::from_rotation_x(0.5 * Self::COIL_LEAN * gait.coil.y)
    }
}
