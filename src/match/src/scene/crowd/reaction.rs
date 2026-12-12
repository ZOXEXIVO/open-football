use super::*;
use crate::players::aftermath::Aftermath;
use bevy::camera::primitives::Aabb;
use bevy::camera::visibility::NoAutoAabb;
use bevy::mesh::VertexAttributeValues;
use std::f32::consts::PI;

/// Six staggered groups, sampled directly from the most recent credited goal.
#[derive(Component)]
pub(crate) struct EndReaction {
    home: bool,
    supporters: Vec<Supporter>,
    last: [f32; 6],
}

pub(super) struct Supporter {
    pub seat: Seat,
    pub posture: Posture,
    pub coat: Vec2,
    pub skin: Vec2,
    pub group: usize,
}

impl Supporter {
    const SIDES: usize = 4;
    const ARM: usize = Self::SIDES * 3 + 1;
    const VERTICES: usize = Self::ARM * 2 + 4;

    /// Sweep each segment forward preserving its length. Interpolating the
    /// hand position alone would pull the wrist through the shoulder.
    fn joints(&self, hand: f32, amount: f32) -> [Vec3; 3] {
        let [top, elbow, wrist] = self.posture.arm(self.seat.hips);
        let turn = |v: Vec3, target: f32, reach: f32| {
            let from = (-v.z).atan2(-v.y);
            let (sin, cos) = (from + (target - from) * amount).sin_cos();
            let x = v.x + (reach - v.x) * amount;
            let radius = (v.length_squared() - x * x).max(0.).sqrt();
            Vec3::new(hand * x, -radius * cos, -radius * sin)
        };
        let shoulder = Vec3::new(top.x * hand, top.y, top.z);
        let forearm = turn(wrist - elbow, PI - 0.06, 0.025);
        let elbow = shoulder + turn(elbow - top, PI - 0.30, 0.095);
        [shoulder, elbow, elbow + forearm]
    }

    fn draw(&self, amount: f32, mut emit: impl FnMut(Vec3, Vec3, Vec2)) {
        let mut hands = [Vec3::ZERO; 2];
        for (i, sign) in [-1., 1.].into_iter().enumerate() {
            let [top, bend, end] = self.joints(sign, amount);
            let arm = [
                (top, bend - top, 1.34),
                (bend, end - top, 1.),
                (end, end - bend, 0.78),
            ];
            for (at, direction, width) in arm {
                let along = self.seat.axis(direction).normalize();
                let across = along.cross(Vec3::X).normalize();
                let depth = across.cross(along);
                for n in [depth, across, -depth, -across] {
                    emit(
                        self.seat.point(at) + n * (Crowd::ARM * width * self.seat.size),
                        n,
                        self.coat,
                    );
                }
            }
            hands[i] = self.seat.point(end);
            emit(hands[i], self.seat.axis(end - bend).normalize(), self.skin);
        }
        let drop = self.seat.axis(Vec3::Y * 0.12);
        let normal = self.seat.axis(Vec3::NEG_Z).normalize();
        for corner in [hands[0] - drop, hands[0], hands[1], hands[1] - drop] {
            emit(corner, normal, self.coat);
        }
    }

    fn stitch(indices: &mut Vec<u16>, start: usize) {
        let mut triangle = |a, b, c| indices.extend([a, b, c].map(|i: usize| (start + i) as u16));
        for arm in [0, Self::ARM] {
            for side in 0..Self::SIDES {
                let a = arm + side;
                let b = arm + (side + 1) % Self::SIDES;
                for link in [0, 4] {
                    triangle(a + link, b + link, b + link + 4);
                    triangle(a + link, b + link + 4, a + link + 4);
                }
                triangle(arm + 12, a + 8, b + 8);
            }
        }
        let a = Self::ARM * 2;
        for (b, c) in [(1, 2), (2, 3), (2, 1), (3, 2)] {
            triangle(a, a + b, a + c);
        }
    }
}

impl EndReaction {
    pub(super) const LIMIT: usize = 48;

    pub(super) fn new(stand: Stand, count: usize) -> Self {
        Self {
            home: stand == Stand::HomeEnd,
            supporters: Vec::with_capacity(count),
            last: [0.; 6],
        }
    }

    pub(super) fn add(&mut self, supporter: Supporter) {
        self.supporters.push(supporter);
    }

    pub(crate) fn mesh(&self) -> Option<Mesh> {
        let count = self.supporters.len();
        if count == 0 {
            return None;
        }
        let vertices = count * Supporter::VERTICES;
        let mut positions = Vec::with_capacity(vertices);
        let mut normals = Vec::with_capacity(vertices);
        let mut uvs = Vec::with_capacity(vertices);
        let mut indices = Vec::with_capacity(count * 132);
        for supporter in &self.supporters {
            Supporter::stitch(&mut indices, positions.len());
            supporter.draw(0., |p, n, uv| {
                positions.push(p.to_array());
                normals.push(n.to_array());
                uvs.push(uv.to_array());
            });
        }
        debug_assert_eq!(positions.len(), vertices);
        debug_assert_eq!(indices.len(), count * 132);
        Some(
            Mesh::new(
                PrimitiveTopology::TriangleList,
                RenderAssetUsages::default(),
            )
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
            .with_inserted_indices(Indices::U16(indices)),
        )
    }

    pub(super) fn bounds(&self) -> (Aabb, NoAutoAabb) {
        let (mut low, mut high) = (Vec3::MAX, Vec3::MIN);
        for fan in &self.supporters {
            let reach = Vec3::splat(1.45 * fan.seat.size);
            low = low.min(fan.seat.pivot - reach);
            high = high.max(fan.seat.pivot + reach);
        }
        (Aabb::from_min_max(low, high), NoAutoAabb)
    }

    fn pose(&self, score: &Aftermath) -> [f32; 6] {
        let weight = score.elation(self.home);
        let Some(ms) = score.since().filter(|_| weight > 0.) else {
            return [0.; 6];
        };
        std::array::from_fn(|group| {
            let time = ms as f32 - 95. * group as f32;
            let up = Crowd::ease(((time - 85.) / 540.).clamp(0., 1.));
            let down = Crowd::ease(((time - 4350.) / 1370.).clamp(0., 1.));
            up * (1. - down) * weight
        })
    }

    fn update(&mut self, score: &Aftermath, handle: &Mesh3d, meshes: &mut Assets<Mesh>) -> bool {
        let next = self.pose(score);
        if next == self.last {
            return false;
        }
        let Some(mut mesh) = meshes.get_mut(&handle.0) else {
            return false;
        };
        let (mut points, mut normals) = (None, None);
        for (key, values) in mesh.attributes_mut() {
            if let VertexAttributeValues::Float32x3(data) = values {
                if key.id == Mesh::ATTRIBUTE_POSITION.id {
                    points = Some(data);
                } else if key.id == Mesh::ATTRIBUTE_NORMAL.id {
                    normals = Some(data);
                }
            }
        }
        let (Some(points), Some(normals)) = (points, normals) else {
            return false;
        };
        for (index, supporter) in self.supporters.iter().enumerate() {
            let group = supporter.group;
            if self.last[group] == next[group] {
                continue;
            }
            let mut cursor = index * Supporter::VERTICES;
            supporter.draw(next[group], |p, n, _| {
                points[cursor] = p.to_array();
                normals[cursor] = n.to_array();
                cursor += 1;
            });
        }
        self.last = next;
        true
    }

    pub(crate) fn follow(
        score: Res<Aftermath>,
        mut ends: Query<(&Mesh3d, &mut Self)>,
        mut meshes: ResMut<Assets<Mesh>>,
    ) {
        for (handle, mut end) in &mut ends {
            end.update(&score, handle, &mut meshes);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::config::ViewerConfig;
    use crate::recording::playback::Playback;
    use serde_json::from_str;

    fn reaction(stand: Stand) -> EndReaction {
        let terrace = Terrace {
            length: 60.,
            rows: 14,
            from: 44.,
            riser: 0.7,
            tread: 0.95,
            slab: 1.9,
        };
        let stature = Stature::of(&VenueInfo::default());
        let palette = CrowdPalette::of_swatches(24, 16, 6, 6);
        let layout = Seating::plan(&terrace, Throng::FULL);
        let (crowd, reaction) =
            Crowd::build(&terrace, stature, stand, &palette, 7, Throng::FULL, &layout).unwrap();
        let tickets = Crowd::census(7, &terrace, &layout, stature, stand);
        let moving = reaction.supporters.len();
        assert_eq!(moving, tickets.iter().filter(|t| t.moving).count());
        assert!((1..=48).contains(&moving));
        let legs = tickets.iter().filter(|t| t.posture.afoot()).count();
        let throng = Throng::FULL;
        let full = tickets.len() * Figures::vertices(throng) + legs * Figures::leg_vertices(throng);
        let removed = moving * 2 * (4 * throng.limb_sides + 1);
        assert_eq!(crowd.count_vertices() + removed, full);
        reaction
    }

    #[test]
    fn raised_scarves_stay_within_the_bank_and_shoulders_do_not_move() {
        let end = reaction(Stand::HomeEnd);
        let bounds = end.bounds().0;
        for supporter in &end.supporters {
            for tick in 0..=30 {
                let t = tick as f32 / 30.;
                for hand in [-1., 1.] {
                    let rest = supporter.joints(hand, 0.);
                    let live = supporter.joints(hand, t);
                    assert_eq!(rest[0], live[0]);
                    for joint in 0..2 {
                        let length = |p: [Vec3; 3]| p[joint].distance(p[joint + 1]);
                        assert!((length(rest) - length(live)).abs() < 1e-5);
                    }
                }
                supporter.draw(t, |p, n, _| {
                    let offset = (p - Vec3::from(bounds.center)).abs();
                    assert!(offset.cmple(Vec3::from(bounds.half_extents)).all());
                    assert!(n.is_normalized());
                });
            }
        }
    }

    #[test]
    fn goals_seeks_and_holds_use_the_same_recording_clock() {
        let config: ViewerConfig = from_str(r##"{
            "canvas":"test","api_base":"","match_time_ms":80000,
            "home":{"background":"#114488","foreground":"#ffffff"},
            "away":{"background":"#cc6600","foreground":"#ffffff"},
            "players":[{"id":7,"shirt_number":7,"first_name":"A","last_name":"B","position":"F","is_home":true}],
            "goals":[{"player_id":7,"time":1000},{"player_id":7,"time":23000,"is_auto_goal":true},
                {"player_id":9,"time":46000}]
        }"##).unwrap();
        let mut world = World::new();
        world.insert_resource(Playback::new(80000.));
        world.insert_resource(config);
        world.init_resource::<Aftermath>();
        let mut schedule = Schedule::default();
        schedule.add_systems(Aftermath::follow_playhead);
        let mut home = reaction(Stand::HomeEnd);
        let mut away = reaction(Stand::AwayEnd);
        let mut assets = Assets::default();
        let h = Mesh3d(assets.add(home.mesh().unwrap()));
        let a = Mesh3d(assets.add(away.mesh().unwrap()));
        let mut visit = |time, speed| {
            let mut clock = world.resource_mut::<Playback>();
            clock.time_ms = time;
            clock.playing = speed > 0.;
            clock.speed = speed;
            schedule.run(&mut world);
            let score = world.resource::<Aftermath>();
            let writes = (
                home.update(score, &h, &mut assets),
                away.update(score, &a, &mut assets),
            );
            (writes, home.last, away.last)
        };
        let still = [0.; 6];
        assert_eq!(visit(900., 1.), ((false, false), still, still));
        let (_, rising, _) = visit(1410., 1.);
        assert!(rising[0] > rising[5]);
        assert_eq!(visit(1410., 0.).0, (false, false));
        assert_eq!(visit(1410., 4.).0, (false, false));
        assert_eq!(visit(3000., 4.).1, [1.; 6]);
        assert_eq!(visit(4000., 1.).0, (false, false));
        assert_eq!(visit(25000., 1.), ((true, true), still, [1.; 6]));
        assert_eq!(visit(47000., 2.).1, still);
        assert_eq!(visit(48000., 2.).2, [1.; 6]);
        assert_eq!(visit(63000., 1.), ((false, true), still, still));
        assert_eq!(visit(1410., 0.).1, rising);
        assert_eq!(visit(0., 0.).1, still);
    }
}
