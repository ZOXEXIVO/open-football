//! Arm cycle in the chest frame. Each column describes the same instant
//! in a stride, starting with the opposite leg taking the weight.
use super::{Actors, Gait, Joint, Posture};
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy)]
pub(super) struct ArmSwing {
    pub shoulder: f32,
    pub elbow: f32,
    pub wrist: f32,
    pub turn: f32,
    pub spread: f32,
    pub inward: f32,
}

impl ArmSwing {
    // Positive shoulder carries the elbow back. The lower arm opens as
    // the hand passes the shorts, folds in front and unwinds on return.
    const DRIVE: [f32; 8] = [0.03, 0.73, 1.0, 0.80, 0.10, -0.65, -1.05, -0.75];
    const EXTEND: [f32; 8] = [0.10, 0.77, 1.00, 0.48, -0.15, -0.79, -0.94, -0.60];
    const HAND: [f32; 8] = [-0.32, 0.44, 0.95, 0.72, 0.28, -0.58, -0.96, -0.67];

    /// A periodic cubic B-spline keeps angular acceleration continuous
    /// through the eight poses and across the stride boundary.
    fn sample(keys: &[f32; 8], phase: f32) -> f32 {
        let p = phase.rem_euclid(TAU) * (8. / TAU);
        let at = p as usize;
        let t = p - at as f32;
        let [a, b, c, d] = [7, 0, 1, 2].map(|i| keys[(at + i) % 8]);
        (a + 4. * b
            + c
            + t * (3. * (c - a) + t * (3. * (a - 2. * b + c) + t * (d - a + 3. * (b - c)))))
            / 6.
    }

    pub(super) fn response(g: &Gait, drive: f32) -> [[f32; 2]; 3] {
        let mut phase = g.phase - Joint::ARM_LAG;
        let mut gain = 1.;
        [0, 1, 2].map(|index| {
            let keys = [&Self::DRIVE, &Self::EXTEND, &Self::HAND][index];
            let period = Posture::ARM_PERIODS[index];
            let (response, lag) = Joint::arm_response(g, period);
            phase -= lag;
            gain *= response;
            [PI, 0.].map(|offset| {
                let t = phase + offset;
                let wave = t.sin();
                gain * (wave + (Self::sample(keys, t) - wave) * drive)
            })
        })
    }

    pub(super) fn pair(g: &Gait) -> [Self; 2] {
        let moving = Joint::afoot(g);
        let jog = Actors::ease((g.run - 0.14) / 0.29);
        let sprint = Actors::ease((g.run - 0.42) / 0.58);
        let links = Self::response(g, 0.45 + 0.55 * jog);
        let lateral = moving * g.course.x.powi(2) / g.course.x.hypot(0.13);
        let retreat = Joint::backing(g);
        let cut = g.steer.x * 0.7 + g.swivel * 0.7 + g.turn * Joint::banking(g);
        let brake = (-g.driving()).max(0.).max(g.steer.y);
        let travel = g.course.y * (1. - 0.37 * retreat) * (1. - 0.48 * lateral);
        let tempo = moving * (0.32 + 0.26 * jog + 0.34 * sprint) * g.spring;
        let push = Self::load(g.driving()) * moving * g.course.y.max(0.);
        let pumping = (tempo + 0.12 * push * (1. - sprint))
            * (1. + Joint::ARM_JITTER * g.jitter.x)
            * (1. - 0.25 * g.carrying)
            * (1. - 0.38 * brake);
        [0, 1].map(|i| {
            let side = 2. * i as f32 - 1.;
            let outside = Self::load(-side * cut);
            let inside = Self::load(side * cut);
            let support = (0.5 - 0.5 * side * g.phase.cos()).powi(2);
            let across = side * g.course.x * lateral;
            let drive = links[0][i] * travel;
            let forward = (0.5 - 0.5 * drive).clamp(0., 1.);
            let shoulder = drive * pumping * (1. + 0.09 * side * g.signature) + 0.055 * jog
                - 0.125 * sprint
                + 0.11 * outside
                - 0.35 * inside
                - 0.22 * across
                - 0.14 * lateral
                + 0.14 * retreat
                - 0.13 * g.ready
                + 0.31 * side * g.setup;
            let spread = 0.17
                + 0.065 * g.signature
                + 0.10 * moving
                + 0.065 * drive
                + 0.17 * brake
                + 0.16 * g.ready
                + 0.36 * (-side * g.setup).max(0.)
                + 0.09 * retreat
                + lateral * (0.35 + 0.085 * support)
                + Joint::SHUFFLE_ARM * lateral * side * Joint::carried(g)
                + outside * (0.32 + 0.145 * support);
            let reach = links[1][i] * moving * travel;
            let flex = 0.26 + 0.34 * moving + 0.64 * jog + 0.34 * sprint + 0.18 * g.elbows
                - (0.21 + 0.17 * jog) * reach;
            let elbow = flex + 0.55 * g.pivot + 0.18 * inside - 0.22 * outside
                + 0.11 * push * forward
                + 0.43 * g.ready
                + 0.24 * lateral
                + 0.16 * retreat;
            let wrist = links[2][i] * travel * moving;
            Self {
                shoulder,
                // Ease into full flexion instead of stopping the forearm
                // mid-swing whenever the sprint cycle meets its limit.
                elbow: if elbow > 1.68 {
                    1.68 + 0.29 * ((elbow - 1.68) / 0.29).tanh()
                } else {
                    elbow.max(0.16)
                },
                wrist,
                spread: spread.min(1.07),
                inward: (0.045 + 0.47 * forward * forward)
                    * moving
                    * (1. - 0.83 * lateral)
                    * (1. - 0.6 * outside),
                turn: drive * moving - wrist,
            }
        })
    }

    // Let the shoulders exchange the load across a change of direction
    // without reversing their angular velocity on the frame it changes sign.
    fn load(turn: f32) -> f32 {
        let positive = |v: f32| v.max(0.) + (0.25 - v.abs()).max(0.).powi(2);
        positive(turn) - positive(turn - 1.)
    }
}
