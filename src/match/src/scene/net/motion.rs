//! Read impacts and sustained pressure from contiguous replay evidence.
//! The recording owns the ball path. Only the net responds to the shot.
use super::{Contact, Field, Football, GoalCrossing, NetPanel, Netting, Vec3};
use crate::recording::loader::Recording;
use crate::recording::replay::Track;

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Strike {
    pub at: f64,
    pub point: Vec3,
    pub normal: Vec3,
    pub speed: f32,
}

impl Strike {
    pub(super) const LIFETIME_MS: f64 = 1400.;
    const APPROACH_MS: f64 = 80.;

    /// Use the inbound speed before the recording starts slowing the
    /// ball down. Measuring just the last step makes driven finishes look
    /// like tap-ins, especially along the ground.
    fn arriving(path: &[(f64, Vec3)], contact: Contact) -> Option<Self> {
        let (b, after) = path[path.len() - 1];
        let (a, before) = path[path.len() - 2];
        let approach = (after - before).dot(contact.normal);
        if approach <= 0. || b <= a {
            return None;
        }
        let fraction = (1. - contact.depth / approach).clamp(0., 1.);
        let at = a + (b - a) * f64::from(fraction);
        let mut speed = 0_f32;
        for pair in path.windows(2).rev() {
            let (t, p) = pair[0];
            let (end, q) = pair[1];
            if end < at - Self::APPROACH_MS {
                break;
            }
            if end > t {
                let advance = (q - p).dot(contact.normal);
                speed = speed.max(advance / ((end - t) * 0.001) as f32);
            }
        }
        let transfer = if contact.normal.x.abs() == 1. {
            0.85
        } else {
            0.56
        };
        (speed > 0.35).then_some(Self {
            at,
            point: contact.point,
            normal: contact.normal,
            speed: transfer * speed.min(26.),
        })
    }
}

impl Netting {
    /// Sample the same short span on a seek as on a displayed frame.
    /// The loader can hold several disjoint clips at the same time.
    pub(super) fn history(recording: &Recording) -> impl Iterator<Item = (f64, Vec3)> + '_ {
        let now = recording.playback.time_ms;
        let from = recording
            .spans
            .start_of(now)
            .max(now - Strike::LIFETIME_MS - Strike::APPROACH_MS);
        let present = recording.spans.covers(now);
        Self::travel(&recording.tracks.ball, from, now, move |time| {
            present && recording.loader.covers(time)
        })
    }

    fn travel(
        track: &Track,
        from: f64,
        now: f64,
        covered: impl Fn(f64) -> bool,
    ) -> impl Iterator<Item = (f64, Vec3)> + '_ {
        let samples = track.around(from, now);
        // Reject ordinary play before taking any extra interpolation
        // samples. The bracketing samples include a shot in progress.
        let near = covered(now)
            && samples.iter().any(|p| {
                let x = (p.x - Field::UNITS_X * 0.5) * Field::METERS_PER_UNIT;
                x.abs() >= Field::HALF_LENGTH
            });
        let mut start = from;
        if near {
            // A cut breaks continuity even when both its samples lie
            // between successive displayed frames.
            let placed = track.placed_between(from, now);
            for pair in samples.windows(2).rev() {
                let (a, b) = (f64::from(pair[0].t), f64::from(pair[1].t));
                if b <= now
                    && (b - a > 1000. || !covered(a) || (placed && track.placed_between(a, b)))
                {
                    start = start.max(b);
                    break;
                }
            }
        }
        // A 30 ms recording interval can contain a whole corner hit.
        // Evaluate the viewer's hold/travel interpolation at tick boundaries
        // plus the exact playhead, independent of the display frame step.
        let first = (start / 10.).ceil() as u32;
        let last = (now / 10.).ceil() as u32;
        let end = if near { last + 1 } else { first };
        let time = move |i| (f64::from(i) * 10.).min(now);
        // Missing chunks need not contain a sample, e.g. while the ball
        // is resting between heartbeats. Never bridge the missing time.
        let first = (first..end)
            .rfind(|&i| !covered(time(i)))
            .map_or(first, |i| i + 1);
        (first..end).filter_map(move |i| {
            let at = time(i);
            let [x, y, z] = track.position_read(at)?;
            Some((at, Field::to_world(x, y, z)))
        })
    }
}

#[derive(Default)]
pub(super) struct Motion {
    pub strikes: Vec<Strike>,
    pub load: [Option<Contact>; 4],
}

impl Motion {
    /// Recover each free-flight to contact transition once, even when
    /// two faces meet the ball together or a frame spans the whole hit.
    pub(super) fn read(
        &mut self,
        panels: &[NetPanel; 4],
        drawn: Option<Vec3>,
        samples: &[(f64, Vec3)],
    ) -> bool {
        let moving = !self.strikes.is_empty();
        let old = self.load;
        self.load = [None; 4];
        self.strikes.clear();
        let side = panels[0].normal.x;
        if let (Some(drawn), Some(&(now, last))) = (drawn, samples.last())
            && last.x * side > 0.
        {
            let mut crossing = GoalCrossing::default();
            let mut touching = false;
            for (i, &(_, ball)) in samples.iter().enumerate() {
                if crossing.missed(ball) {
                    continue;
                }
                let centre = Self::centre(ball, ball, side, touching);
                let contacts = panels
                    .each_ref()
                    .map(|p| centre.and_then(|c| p.contact_at(c)));
                if i > 0 && !touching {
                    self.strike(&samples[..=i], now, &contacts);
                }
                if i + 1 == samples.len() {
                    let actual = Self::centre(ball, drawn, side, touching);
                    self.load = panels
                        .each_ref()
                        .map(|p| actual.and_then(|c| p.contact_at(c)));
                }
                touching = contacts.iter().any(Option::is_some);
            }
        }
        moving || !self.strikes.is_empty() || self.load != old
    }

    fn strike(&mut self, path: &[(f64, Vec3)], now: f64, contacts: &[Option<Contact>; 4]) {
        let strongest = contacts
            .iter()
            .flatten()
            .filter_map(|&hit| Strike::arriving(path, hit))
            .max_by(|a, b| a.speed.total_cmp(&b.speed));
        if let Some(strike) = strongest
            && now - strike.at < Strike::LIFETIME_MS
        {
            self.strikes.push(strike);
        }
    }

    /// Only an existing contact can stretch the sides past the posts
    /// or lift the roof above the bar. A miss cannot start a strike.
    fn centre(recorded: Vec3, drawn: Vec3, side: f32, touching: bool) -> Option<Vec3> {
        let depth = recorded.x * side - Field::HALF_LENGTH;
        if depth <= 0. {
            return None;
        }
        Netting::centre(recorded, Some(drawn)).or_else(|| {
            (touching
                && depth < Field::NET_DEPTH + Netting::GIVE_BACK
                && recorded.z.abs() < Field::PHYSICS_GOAL_HALF_WIDTH + Netting::GIVE_SIDE
                && recorded.y < Field::PHYSICS_GOAL_HEIGHT + Netting::GIVE_SIDE)
                .then(|| Football::centre(drawn))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::Net;
    use super::*;
    use crate::recording::replay::Sample;

    fn shot() -> Track {
        let mut track = Track::default();
        let data = [
            (0, 52.3),
            (30, 53.0),
            (60, 53.8),
            (90, 54.45),
            (120, 54.74),
            (150, 54.6),
            (180, 54.3),
            (210, 54.0),
            (960, 54.0),
            (1710, 54.0),
        ];
        track.merge(data.map(|(t, x)| sample(t, x)).to_vec());
        track
    }

    fn sample(t: u32, x: f32) -> Sample {
        Sample {
            t,
            x: Field::UNITS_X * 0.5 + x / Field::METERS_PER_UNIT,
            y: Field::UNITS_Y * 0.5,
            z: 0.4,
        }
    }

    fn read(
        net: &mut Net,
        track: &Track,
        now: f64,
        start: f64,
        covered: impl Fn(f64) -> bool,
    ) -> [bool; 4] {
        let drawn = track
            .position_read(now)
            .map(|[x, y, z]| Field::to_world(x, y, z));
        let from = start.max(now - Strike::LIFETIME_MS - Strike::APPROACH_MS);
        let path: Vec<_> = Netting::travel(track, from, now, covered).collect();
        net.update(drawn, &path)
    }

    #[test]
    fn a_miss_cannot_enter_through_the_roof_or_side() {
        for side in [-1., 1.] {
            let (mut net, _) = Net::new(side);
            let at = |depth: f32, height, across| {
                Vec3::new(side * (Field::HALF_LENGTH + depth), height, across)
            };
            for path in [
                [
                    (0., at(-0.2, 2.8, 0.)),
                    (30., at(0.4, 2.66, 0.)),
                    (90., at(1.6, 2.33, 0.)),
                    (120., at(2.2, 2.12, 0.)),
                ],
                [
                    (0., at(-0.1125, 0., -3.925)),
                    (30., at(0.4375, 0., -3.825)),
                    (90., at(1.5125, 0., -3.625)),
                    (120., at(2.05, 0., -3.525)),
                ],
            ] {
                for i in 1..path.len() {
                    assert_eq!(net.update(Some(path[i].1), &path[..=i]), [false; 4]);
                }
            }
        }
    }

    #[test]
    fn only_a_ball_already_inside_can_lift_the_roof() {
        for side in [-1., 1.] {
            let (mut net, _) = Net::new(side);
            let bar = Field::PHYSICS_GOAL_HEIGHT;
            let at =
                |depth: f32, height| Vec3::new(side * (Field::HALF_LENGTH + depth), height, 0.);
            let high = at(0.9, bar + 0.12);
            let miss = [(0., at(-0.2, bar + 0.06)), (40., high)];
            assert_eq!(net.update(Some(high), &miss), [false; 4]);
            let hit = [
                (0., at(-0.2, bar - 0.4)),
                (20., at(0.35, bar - 0.15)),
                (40., high),
            ];
            assert!(net.update(Some(high), &hit)[3]);
            assert!(net.motion.load[3].is_some());
            assert_eq!(net.motion.strikes.len(), 1);
        }
    }

    #[test]
    fn normal_speed_and_panel_tension_limit_the_impulse() {
        let (mut net, _) = Net::new(1.);
        for (face, dir, point) in [
            (0, Vec3::X, Vec3::new(54.4, 0.42, 0.)),
            (2, Vec3::Z, Vec3::new(53.5, 0.42, 3.625)),
            (
                3,
                Vec3::Y,
                Vec3::new(53.5, Field::PHYSICS_GOAL_HEIGHT - 0.2, 0.),
            ),
        ] {
            let mut hit = |duration: f64| {
                net.update(Some(point), &[(0., point - dir * 0.6), (duration, point)]);
                assert_eq!(net.motion.strikes.len(), 1);
                net.motion.strikes[0].speed
            };
            assert!(hit(30.) > hit(300.) * 2.);
            if face == 0 {
                assert!(hit(30.) > 15.);
            } else {
                assert!(hit(30.) < 12.);
            }
        }
    }

    #[test]
    fn the_same_playhead_reconstructs_the_whole_net_after_a_skip_or_rewind() {
        let track = shot();
        let pose = |step: f64, now: f64| {
            let (mut net, _) = Net::new(1.);
            let mut time = 0.;
            loop {
                read(&mut net, &track, time, 0., |_| true);
                if time == now {
                    break;
                }
                time = (time + step).min(now);
            }
            net.panels.map(|p| p.positions)
        };
        let (mut net, _) = Net::new(1.);
        for time in [71., 93.5, 120., 340., 790., 1580., 180., 0., 390.] {
            let landing = pose(2000., time);
            read(&mut net, &track, time, 0., |_| true);
            for (p, expected) in net.panels.iter().zip(&landing) {
                assert_eq!(&p.positions, expected);
            }
            for step in [1000. / 120., 1000. / 30., 165.] {
                assert_eq!(landing, pose(step, time));
            }
        }
        let rest = pose(100., 0.);
        let skipped = pose(500., 340.);
        for (static_face, moving) in rest.iter().zip(skipped) {
            assert_ne!(static_face, &moving);
        }
        assert_eq!(rest, pose(500., 1580.));
    }

    #[test]
    fn cuts_missing_chunks_and_placements_do_not_create_or_carry_an_impact() {
        let mut track = shot();
        let (mut net, meshes) = Net::new(1.);
        assert!(read(&mut net, &track, 120., 0., |_| true)[0]);
        assert_eq!(net.motion.strikes.len(), 1);
        assert!(read(&mut net, &track, 120., 120., |_| true)[0]);
        assert!(net.motion.strikes.is_empty() && net.motion.load[0].is_some());
        assert!(read(&mut net, &track, 300., 0., |time| time >= 150.)[0]);
        assert!(net.motion.strikes.is_empty() && net.motion.load[0].is_none());
        for (panel, mesh) in net.panels.iter().zip(meshes) {
            assert_eq!(panel.positions, mesh.positions);
        }
        assert_eq!(read(&mut net, &track, 300., 220., |_| true), [false; 4]);
        assert_eq!(
            read(&mut net, &track, 500., 0., |t| !(300.0..400.).contains(&t)),
            [false; 4]
        );
        assert_eq!(read(&mut net, &track, 120., 0., |_| false), [false; 4]);
        track.merge(vec![sample(240, 0.), sample(270, 54.6)]);
        assert_eq!(read(&mut net, &track, 240., 0., |_| true), [false; 4]);
        assert!(read(&mut net, &track, 270., 0., |_| true)[0]);
        assert!(net.motion.strikes.is_empty() && net.motion.load[0].is_some());
        assert!(net.update(None, &[])[0]);
        assert_eq!(net.update(None, &[]), [false; 4]);
    }

    #[test]
    fn a_pause_or_stationary_pocket_needs_no_more_uploads() {
        let mut track = shot();
        let (mut net, _) = Net::new(1.);
        assert!(read(&mut net, &track, 120., 0., |_| true)[0]);
        assert_eq!(read(&mut net, &track, 120., 0., |_| true), [false; 4]);
        assert!(read(&mut net, &track, 20., 0., |_| true)[0]);
        assert_eq!(read(&mut net, &track, 30., 0., |_| true), [false; 4]);
        track.keep_within(&[(0., 120.)]);
        track.merge(vec![sample(870, 54.74), sample(1620, 54.74)]);
        assert!(read(&mut net, &track, 400., 0., |_| true)[0]);
        assert_eq!(net.motion.strikes.len(), 1);
        assert!(net.motion.load[0].is_some());
        assert!(read(&mut net, &track, 1530., 0., |_| true)[0]);
        assert!(net.motion.strikes.is_empty() && net.motion.load[0].is_some());
        assert_eq!(read(&mut net, &track, 1610., 0., |_| true), [false; 4]);
        assert!(net.update(None, &[])[0]);
        assert_eq!(net.update(None, &[]), [false; 4]);
    }
}
