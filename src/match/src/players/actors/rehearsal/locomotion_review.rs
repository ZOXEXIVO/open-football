//! Deterministic tracks passed through the production actor and rig systems.
use super::*;
use crate::players::body::rig::Rig;
use crate::recording::replay::{Sample, Track};
use glam::Mat4;

#[derive(Debug, PartialEq)]
struct ArmSample {
    local: [Quat; 3],
    wrist: Vec3,
    palm: Vec3,
    normal: Vec3,
    shirt_gap: f32,
    thigh_gap: f32,
}

impl ArmSample {
    fn read(rig: &Rig, side: f32) -> Self {
        let bone = |limb| {
            rig.bones
                .iter()
                .find(|b| b.limb() == limb && b.side() == side)
                .unwrap()
        };
        let hand = bone(Limb::Wrist).world;
        let wrist = hand.transform_point3(Vec3::ZERO);
        let palm = hand.transform_point3(Vec3::NEG_Y * 0.075);
        let chest = rig.bones[rig.shirt[0]].world.inverse();
        let thigh = bone(Limb::Hip).world.inverse();
        // Check both ends of the palm against the shirt and shorts in their
        // own frames, undoing the build scale as well as lean and rotation.
        let gap = |point: Vec3| {
            let p = chest.transform_point3(point);
            let height = (p.y - p.y.clamp(0., Physique::SHOULDER)).abs();
            let edge = (Vec2::new(p.x / 0.17, p.z / 0.115).length() - 1.) * 0.115;
            let q = thigh.transform_point3(point);
            let axis = Vec3::Y * q.y.clamp(-Physique::THIGH, 0.);
            (edge.max(height) - 0.03, q.distance(axis) - 0.125)
        };
        let (shirt, shorts) = gap(wrist);
        let (end, fingers) = gap(palm);
        Self {
            local: [Limb::Shoulder, Limb::Elbow, Limb::Wrist].map(|l| bone(l).rotation),
            wrist,
            palm,
            normal: hand.transform_vector3(-side * Vec3::X).normalize(),
            shirt_gap: shirt.min(end),
            thigh_gap: shorts.min(fingers),
        }
    }
}

#[derive(Debug, PartialEq)]
struct ReplaySample {
    time: f64,
    root: Vec3,
    soles: [Vec3; 2],
    arms: [ArmSample; 2],
    free_ball: Option<Vec3>,
    possession: (Option<u32>, Option<u32>),
}

impl ReplaySample {
    fn read(game: &Rehearsal, id: u32) -> Self {
        let slot = &game.squad.players[game.index(id)];
        let rig = slot.rig.as_ref().unwrap();
        let ball = &game.squad.ball;
        let possession = (ball.held_by, ball.led_by);
        Self {
            time: game.now(),
            root: slot.root.translation,
            soles: [-1., 1.].map(|side| {
                let ankle = rig
                    .bones
                    .iter()
                    .find(|b| b.limb() == Limb::Ankle && b.side() == side)
                    .unwrap();
                ankle.world.transform_point3(Vec3::NEG_Y * Physique::SOLE)
            }),
            arms: [-1., 1.].map(|side| ArmSample::read(rig, side)),
            free_ball: game.ball().filter(|_| possession == (None, None)),
            possession,
        }
    }
}

fn fixture() -> Rehearsal {
    let mut tracks = ReplayTracks::default();
    tracks.ball.merge(vec![
        Sample {
            t: 0,
            x: 450.0,
            y: 272.5,
            z: 0.0,
        },
        Sample {
            t: 12_000,
            x: 450.0,
            y: 272.5,
            z: 0.0,
        },
    ]);
    for id in 1..=5 {
        let mut track = Track::default();
        track.merge(
            (0..=400)
                .map(|i| {
                    let t = i as f32 * 0.03;
                    let (x, z) = match id {
                        // A quantized straight jog, then a stop.
                        1 => (3.0 * t.min(8.0), 0.0),
                        // Sub-leash position noise, with no net travel.
                        2 => (0.0125 * (i % 3) as f32, 0.0125 * (i % 2) as f32),
                        // Accelerate, carry speed, brake, and rest.
                        3 => {
                            let x = if t < 2.0 {
                                1.5 * t * t
                            } else if t < 5.0 {
                                6.0 + 6.0 * (t - 2.0)
                            } else if t < 7.0 {
                                24.0 + 6.0 * (t - 5.0) - 1.5 * (t - 5.0).powi(2)
                            } else {
                                30.0
                            };
                            (x, 0.0)
                        }
                        // A continuous curved run and reversal.
                        4 => (4.0 * (t * 0.7).sin(), 4.0 * (1.0 - (t * 0.7).cos())),
                        // Gradually alternate between lateral and backward travel.
                        _ => (2.0 * (t * 0.8).sin(), 2.0 * t),
                    };
                    Sample {
                        t: i * 30,
                        x: ((240.0 + x / Field::METERS_PER_UNIT) * 10.0).round() / 10.0,
                        y: ((120.0 + id as f32 * 48.0 + z / Field::METERS_PER_UNIT) * 10.0).round()
                            / 10.0,
                        z: 0.0,
                    }
                })
                .collect(),
        );
        tracks.players.insert(id, track);
    }
    Rehearsal::from_tracks(tracks, 0.0, 12_000.0, &[], &HashMap::new())
}

#[test]
fn a_two_metre_per_second_jog_keeps_quick_feet_and_the_recorded_distance() {
    for (fps, speed) in [(30., 1.), (60., 1.), (120., 1.), (60., 0.5), (60., 2.)] {
        let mut game = fixture();
        let mut runner = Track::default();
        runner.merge(
            (0..=200)
                .map(|i| Sample {
                    t: i * 30,
                    x: 240. + i as f32 * 0.48,
                    y: 272.5,
                    z: 0.,
                })
                .collect(),
        );
        game.recording.tracks.players.insert(1, runner);
        game.at_fps(fps);
        game.at_speed(speed);
        game.seek(0.);
        while game.now() < 2000. - 1e-6 {
            game.tick();
        }
        let start = game.position(1);
        let mut phase = game.actor(1).unwrap().phase;
        let mut steps = 0.;
        while game.now() < 5000. - 1e-6 {
            game.tick();
            let next = game.actor(1).unwrap().phase;
            steps += folded(next - phase) / PI;
            phase = next;
        }
        assert!((game.position(1).distance(start) - 6.).abs() < 0.01);
        // Normalize for this player's individual stride length.
        let cadence = steps * Complexion::stride(1) / 3.;
        assert!(
            (2.6..2.95).contains(&cadence),
            "{fps} Hz {speed}x: {cadence}"
        );
    }
}

#[test]
fn locomotion_fixture_is_reproducible_at_each_cadence() {
    for fps in [30.0, 60.0, 120.0] {
        for speed in [0.25, 0.5, 1.0, 2.0] {
            let run = || {
                let mut rehearsal = fixture();
                rehearsal.dress(Grain::FULL);
                rehearsal.at_fps(fps);
                rehearsal.at_speed(speed);
                rehearsal.seek(0.0);
                let mut samples = Vec::new();
                for half_second in 1..=8 {
                    while rehearsal.now() < 500.0 * f64::from(half_second) - 1e-6 {
                        rehearsal.tick();
                    }
                    for id in 1..=5 {
                        samples.push(ReplaySample::read(&rehearsal, id));
                    }
                }
                assert!((rehearsal.now() - 4_000.0).abs() < 1e-6);
                let mut hash = DefaultHasher::new();
                rehearsal.fingerprint(&mut hash);
                (hash.finish(), samples)
            };
            assert_eq!(run(), run(), "{fps} fps at {speed}x");
        }
    }
}

#[derive(Clone)]
struct Picture {
    speed: f32,
    heading: f32,
    joints: Vec<Quat>,
    arms: [[Quat; 3]; 2],
    phase: f32,
    capped: bool,
}

fn picture(actor: &PlayerActor, delta: f32) -> Picture {
    let stride = Actors::stride_of(actor.id, actor.speed, actor.underfoot).0;
    Picture {
        speed: actor.speed,
        heading: actor.heading,
        joints: JOINTS
            .into_iter()
            .filter(|(family, _, _)| ["pelvis", "trunk", "torso", "hip", "knee"].contains(family))
            .map(|(_, limb, side)| step(limb, side, origin(limb, side), actor.pose).rotation)
            .collect(),
        arms: [-1., 1.].map(|s| {
            [Limb::Shoulder, Limb::Elbow, Limb::Wrist]
                .map(|l| step(l, s, origin(l, s), actor.pose).rotation)
        }),
        phase: actor.phase,
        capped: actor.tread * delta * PI / stride >= FRAC_PI_2,
    }
}

fn pictures(fps: f64, speed: f32) -> Vec<Picture> {
    let mut rehearsal = fixture();
    rehearsal.at_fps(fps);
    rehearsal.at_speed(speed);
    rehearsal.seek(0.0);
    let mut pictures = Vec::new();
    // Common instants every 1/15 match second, after two seconds of warm-up.
    for at in 1..=150 {
        let target = at as f64 * 1000.0 / 15.0;
        while rehearsal.now() < target - 1e-6 {
            rehearsal.tick();
        }
        assert!((rehearsal.now() - target).abs() < 1e-5);
        if at <= 30 {
            continue;
        }
        for id in 1..=5 {
            pictures.push(picture(
                rehearsal.actor(id).unwrap(),
                (1000.0 / fps * f64::from(speed) / 1000.0) as f32,
            ));
        }
    }
    pictures
}

/// Common-time contract, including the pose produced by the support solver.
#[test]
fn the_opposite_hand_drives_through_each_supported_stride() {
    for id in [1, 7, 17, 26, 44, 104, 209] {
        let width = Complexion::build(id);
        let root = Mat4::from_scale(Vec3::new(width, Complexion::height(id), width));
        for side in [-1., 1.] {
            let reaches = [1.25, 3.2, 6.5].map(|speed| {
                let (stride, ground) = Actors::stride_of(id, speed, Vec2::Y);
                let mut rig = Rig::new(false);
                let mut previous: Option<Vec3> = None;
                let mut range = (f32::MAX, f32::MIN);
                let mut drive = 0.;
                let mut fold = 0.;
                let mut twist = 0.;
                let mut turn = 0.;
                for frame in 0..=120 {
                    let gait = Gait {
                        phase: frame as f32 * TAU / 120.,
                        run: (speed / Actors::SPRINT).min(1.),
                        carry_ground: ground,
                        cadence: speed * PI / stride,
                        signature: Complexion::carriage(id),
                        spring: Complexion::spring(id),
                        elbows: Complexion::elbows(id),
                        lean: Complexion::lean(id),
                        ..Gait::resting()
                    };
                    rig.place(root, &gait);
                    let arm = ArmSample::read(&rig, side);
                    if let Some(was) = previous {
                        assert!(was.dot(arm.normal) > 0.99, "{id} {speed} {frame}");
                    }
                    previous = Some(arm.normal);
                    assert!(
                        arm.shirt_gap > 0. && arm.thigh_gap > 0.,
                        "{id} {speed} {frame} {arm:?}"
                    );
                    let thigh = |s| step(Limb::Hip, s, Vec3::ZERO, gait).rotation * Vec3::NEG_Y;
                    let other = thigh(-side).z - thigh(side).z;
                    let hand = arm.palm.z - ArmSample::read(&rig, -side).palm.z;
                    drive += hand * other;
                    fold += arm.local[1].angle_between(Quat::IDENTITY) * other;
                    turn += arm.local[2].y.abs();
                    let yaw = |limb| (step(limb, 0., Vec3::ZERO, gait).rotation * Vec3::Z).x;
                    twist += yaw(Limb::Pelvis) * yaw(Limb::Torso);
                    range = (range.0.min(arm.palm.z), range.1.max(arm.palm.z));
                }
                assert!(
                    drive > 0. && fold > 0. && twist < 0. && turn > 0.2,
                    "{id} {speed}: drive {drive} fold {fold} twist {twist} turn {turn}"
                );
                range.1 - range.0
            });
            assert!(
                reaches[2] > reaches[1] && reaches[1] > reaches[0],
                "{id} {side} {reaches:?}"
            );
        }
    }
}

#[test]
fn report_locomotion_cadence() {
    let reference = pictures(60.0, 1.0);
    for fps in [30.0, 60.0, 120.0] {
        for speed in [0.25, 0.5, 1.0, 2.0] {
            let mut worst = [0.0f32; 4];
            let mut arms = [0_f32; 3];
            let mut excluded = 0;
            for (a, b) in reference.iter().zip(pictures(fps, speed)) {
                if a.capped || b.capped {
                    excluded += 1;
                    continue;
                }
                worst[0] = worst[0].max((a.speed - b.speed).abs());
                worst[1] = worst[1].max(folded(a.heading - b.heading).abs().to_degrees());
                for (a, b) in a.joints.iter().zip(&b.joints) {
                    worst[2] = worst[2].max(a.angle_between(*b).to_degrees());
                }
                for (left, right) in a.arms.iter().zip(b.arms) {
                    for (i, (&a, b)) in left.iter().zip(right).enumerate() {
                        arms[i] = arms[i].max(a.angle_between(b).to_degrees());
                    }
                }
                worst[3] = worst[3].max(folded(a.phase - b.phase).abs().to_degrees());
            }
            println!(
                "{fps}fps {speed}x: speed {:.4}m/s heading {:.3}deg joints {:.3}deg phase {:.3}deg; shoulder/elbow/wrist {arms:.3?}deg, cap exclusions {excluded}",
                worst[0], worst[1], worst[2], worst[3]
            );
            assert!(worst[0] <= 0.2, "pace differs at {fps}fps/{speed}x");
            assert!(worst[1] <= 5.0, "facing differs at {fps}fps/{speed}x");
            assert!(worst[2] <= 10.0, "joint pose differs at {fps}fps/{speed}x");
            assert!(
                arms.iter().all(|a| *a <= 10.),
                "arm pose at {fps}fps/{speed}x: {arms:?}"
            );
        }
    }
}

fn standing_turn(side: f32) -> Rehearsal {
    let mut tracks = ReplayTracks::default();
    let mut runner = Track::default();
    let sample = |t, x, y| Sample { t, x, y, z: 0. };
    runner.merge(vec![sample(0, 420., 272.), sample(3000, 420., 272.)]);
    tracks.players.insert(7, runner);
    tracks.ball.merge(
        (0..=100)
            .map(|i| {
                let t = i * 30;
                let angle = side * FRAC_PI_2 * ((t as f32 - 1200.) / 360.).clamp(0., 1.);
                sample(t, 420. + 24. * angle.sin(), 272. + 24. * angle.cos())
            })
            .collect(),
    );
    Rehearsal::from_tracks(tracks, 0., 3000., &[], &HashMap::new())
}

#[test]
fn a_turn_in_place_transfers_support_and_leads_with_the_chest() {
    for side in [-1., 1.] {
        let mut game = standing_turn(side);
        game.seek(0.);
        let mut support = [false; 2];
        let mut lead = 0_f32;
        let mut depth = 0_f32;
        let mut counter = 0_f32;
        let mut slide = 0_f32;
        for _ in 0..165 {
            game.tick();
            let position = game.position(7);
            let actor = game.actor(7).unwrap();
            let gait = actor.pose;
            let joint = |limb| step(limb, 0., origin(limb, 0.), gait);
            let hips = joint(Limb::Pelvis);
            if actor.pivot.abs() < 0.25 {
                continue;
            }
            let relative = hips.rotation.inverse() * joint(Limb::Torso).rotation * Vec3::Z;
            lead = lead.max(side * relative.x);
            depth = depth.max(Physique::HIP - hips.translation.y);
            let elbow =
                |s| step(Limb::Shoulder, s, origin(Limb::Shoulder, s), gait).rotation * Vec3::NEG_Y;
            counter = counter.max(elbow(side).z - elbow(-side).z);
            let frame = placed(actor, position);
            let soles =
                Physique::legs(&gait, &actor.posture).map(|leg| frame.transform_point(leg.sole));
            for i in 0..2 {
                if let Some(at) = actor.plants[i].and_then(|p| p.held_spot()) {
                    slide = slide.max((soles[i] - at).with_y(0.).length());
                    support[i] |= soles[i].y < 0.025 && soles[1 - i].y > 0.05;
                }
            }
        }
        let actor = game.actor(7).unwrap();
        assert!(
            lead > 0.24 && depth > 0.065 && counter > 0.25,
            "turn {side}: chest lead {lead}, drop {depth}, arm separation {counter}"
        );
        assert!(
            support.iter().all(|&held| held),
            "turn {side}: support {support:?}"
        );
        assert!(slide < 0.01, "turn {side}: planted boot slid {slide} m");
        assert!(folded(actor.heading - side * FRAC_PI_2).abs() < 0.04);
        assert!(actor.pivot.abs() < 0.02);
        assert!(actor.pose.ready > 0.8 && actor.pose.hands_on_hips < 0.01);
    }
}

#[test]
fn a_runner_only_prepares_for_a_continuous_loaded_exit() {
    let mut track = Track::default();
    let row = |t, x| Sample {
        t,
        x,
        y: 272.,
        z: 0.,
    };
    track.merge(vec![
        row(0, 420.),
        row(100, 424.),
        row(200, 428.),
        row(300, 432.),
    ]);
    assert!(Turn::exit(&track, 50., (0., 300.)).unwrap().x > 4.);
    assert!(Turn::exit(&track, 50., (0., 150.)).is_none());
    assert!(Turn::exit(&track, 180., (0., 700.)).is_none());
    track.merge(vec![row(330, 120.), row(420, 122.), row(510, 124.)]);
    assert!(Turn::exit(&track, 290., (0., 700.)).is_none());
}

#[test]
fn locomotion_stationary_jitter_does_not_start_a_stride() {
    let mut rehearsal = fixture();
    rehearsal.seek(0.0);
    for _ in 0..180 {
        rehearsal.tick();
    }
    let initial = rehearsal.actor(2).unwrap().phase;
    for _ in 0..180 {
        rehearsal.tick();
        let actor = rehearsal.actor(2).unwrap();
        assert!(actor.tread < Actors::STEPPING);
        assert!(folded(actor.phase - initial).abs() < 0.01);
    }
}

#[test]
fn balance_follows_the_loaded_side_and_the_direction_of_play() {
    let pose = |gait, limb, side| step(limb, side, origin(limb, side), gait).rotation;
    let base = Gait {
        run: 0.6,
        phase: 0.,
        ..Gait::resting()
    };
    let elbow = |gait, side| pose(gait, Limb::Shoulder, side) * Vec3::NEG_Y;
    for side in [-1., 1.] {
        let gait = Gait {
            phase: if side > 0. { 0. } else { PI },
            ..base
        };
        let knee = |g| pose(g, Limb::Knee, -side).angle_between(Quat::IDENTITY);
        let lean = |g| (pose(g, Limb::Torso, 0.) * Vec3::Y).z;
        let cut = Gait { turn: side, ..gait };
        let stop = Gait {
            drive: -0.75,
            ..gait
        };
        let start = Gait {
            drive: 0.75,
            ..gait
        };
        assert!(knee(cut) > knee(gait) && knee(stop) > knee(start) && knee(start) > knee(gait));
        assert!(lean(start) > lean(gait) && lean(gait) > lean(stop));
        assert!(-side * (elbow(cut, -side) - elbow(gait, -side)).x > 0.15);
        let head = pose(cut, Limb::Torso, 0.) * pose(cut, Limb::Head, 0.);
        assert!((head * Vec3::Z).x.abs() < 0.12);
        let shuffle = Gait {
            course: side * Vec2::X,
            ..gait
        };
        let retreat = Gait {
            course: Vec2::NEG_Y,
            ..gait
        };
        assert!(side * (elbow(shuffle, side) - elbow(retreat, side)).x > 0.12);
        let swing = |g: Gait| {
            let at = |phase| elbow(Gait { phase, ..g }, side).z;
            (at(FRAC_PI_2) - at(-FRAC_PI_2)).abs()
        };
        assert!(swing(shuffle) < swing(retreat) && swing(retreat) < swing(gait));
    }
}

#[test]
fn locomotion_kept_support_does_not_slide() {
    let mut rehearsal = fixture();
    rehearsal.seek(0.0);
    let mut kept = 0;
    let mut worst = 0.0f32;
    for _ in 0..600 {
        rehearsal.tick();
        for id in 1..=5 {
            let position = rehearsal.position(id);
            let actor = rehearsal.actor(id).unwrap();
            let frame = placed(actor, position);
            let legs = Physique::legs(&actor.pose, &actor.posture);
            for (leg, plant) in legs.iter().zip(actor.plants.iter()) {
                if let Some(at) = plant.and_then(|plant| plant.held_spot()) {
                    kept += 1;
                    let actual = frame.transform_point(leg.sole);
                    worst = worst.max(Vec2::new(actual.x - at.x, actual.z - at.z).length());
                }
            }
        }
    }
    println!("{kept} held soles; worst anchor drift {worst:.4}m");
    assert!(kept > 100);
    assert!(worst <= 0.02, "held sole drifted {worst}m");
}

#[test]
fn locomotion_newly_loaded_neighbors_do_not_restart_the_stride() {
    let mut rehearsal = fixture();
    let rows = |from: u32, to: u32| {
        (from..=to)
            .map(|i| Sample {
                t: i * 30,
                x: ((240.0 + 0.72 * i as f32) * 10.0).round() / 10.0,
                y: 168.0,
                z: 0.0,
            })
            .collect()
    };
    let mut partial = Track::default();
    partial.merge(rows(0, 100));
    rehearsal.recording.tracks.players.insert(1, partial);
    rehearsal.seek(0.0);
    for _ in 0..180 {
        rehearsal.tick();
    }
    let before = picture(rehearsal.actor(1).unwrap(), 1.0 / 60.0);
    rehearsal
        .recording
        .tracks
        .players
        .get_mut(&1)
        .unwrap()
        .merge(rows(101, 400));
    rehearsal.tick();
    let after = picture(rehearsal.actor(1).unwrap(), 1.0 / 60.0);
    assert!((before.speed - after.speed).abs() < 0.2);
    assert!(folded(after.phase - before.phase).abs() < 0.3);
    assert!(folded(after.heading - before.heading).abs() < 5.0f32.to_radians());
    assert!((rehearsal.now() - 3016.6666667).abs() < 0.01);
}

#[test]
fn locomotion_long_frame_is_bounded_and_stride_is_capped_once() {
    let mut rehearsal = fixture();
    rehearsal.seek(0.0);
    for _ in 0..180 {
        rehearsal.tick();
    }
    let before = rehearsal.actor(1).unwrap().phase;
    rehearsal.at_fps(15.0);
    rehearsal.at_speed(16.0);
    rehearsal.tick();
    let actor = rehearsal.actor(1).unwrap();
    assert!(folded(actor.phase - before).abs() <= FRAC_PI_2 + 1e-5);
    assert!(actor.speed.is_finite() && actor.heading.is_finite());
    assert!(actor.pose.phase.is_finite());
    assert!((rehearsal.now() - 4066.6666667).abs() < 0.01);
}

#[test]
fn locomotion_reset_discards_source_motion_and_support() {
    let mut rehearsal = fixture();
    rehearsal.seek(0.0);
    for _ in 0..180 {
        rehearsal.tick();
    }
    let index = rehearsal.index(1);
    let actor = &mut rehearsal.squad.players[index].actor;
    actor.reset_locomotion(Vec3::new(20.0, 0.0, 10.0));
    assert_eq!(actor.steering.yaw_rate, 0.0);
    assert_eq!(actor.steering.lead, 0.);
    assert_eq!(actor.steering.load, 0.);
    assert_eq!(actor.ready, 0.);
    assert_eq!(actor.drive_rate, 0.0);
    assert_eq!(actor.turn_rate, 0.0);
    assert_eq!(actor.travel, Vec3::ZERO);
    assert_eq!(actor.tread_vec, Vec3::ZERO);
    assert!(actor.plants.iter().all(Option::is_none));
}

fn passing_fixture() -> Rehearsal {
    let mut tracks = ReplayTracks::default();
    for id in [1, 2] {
        let mut track = Track::default();
        track.merge(
            (0..=300)
                .map(|i| Sample {
                    t: i * 30,
                    x: 240.0 + 120.0 * (id - 1) as f32 + 0.72 * i as f32,
                    y: 180.0,
                    z: 0.0,
                })
                .collect(),
        );
        tracks.players.insert(id, track);
    }
    tracks.ball.merge(
        (0..=300)
            .map(|i| {
                let t = i as f32 * 0.03;
                let x = if t < 4.0 {
                    240.0 + 24.0 * t
                } else if t < 5.25 {
                    336.0 + 120.0 * (t - 4.0)
                } else {
                    486.0 + 24.0 * (t - 5.25)
                };
                Sample {
                    t: i * 30,
                    x,
                    y: 180.0,
                    z: 0.0,
                }
            })
            .collect(),
    );
    Rehearsal::from_tracks(tracks, 0.0, 9000.0, &[], &HashMap::new())
}

#[test]
fn moving_touches_load_the_opposite_sole_and_release_back_to_stride() {
    for foot in [-1., 1.] {
        let measure = |kind, pace| {
            let dt = 1. / 120.;
            let mut actor = PlayerActor::new(7, false, true);
            actor.speed = 2.4;
            actor.tread = actor.speed;
            actor.phase = -foot * FRAC_PI_2;
            let velocity = if kind == Strike::Trap {
                Vec3::new(-foot * 0.4, 0., -1.).normalize() * pace
            } else {
                Vec3::Z * pace
            };
            let mut peaks = [0_f32; 3];
            let mut last = None;
            let mut anchor = None;
            for frame in -18..=40 {
                let t = frame as f32 * dt;
                actor.phase += dt * 7.;
                let impact = (frame <= 0).then_some(Impact {
                    by: actor.id,
                    contact: Contact {
                        at: Vec3::ZERO,
                        velocity,
                        delay: -t,
                        kind,
                    },
                });
                actor.swing_leg(impact, dt, false);
                let free = Gait {
                    power: 0.,
                    trap: 0.,
                    ..actor.gait()
                };
                actor.pose = actor.gait();
                actor.posture = Posture::of(&actor.pose);
                let root = Transform::from_translation(Vec3::Z * actor.speed * t);
                actor.plant_feet(&root, dt, false);
                let g = actor.pose;
                let local = |limb, side, pose| step(limb, side, origin(limb, side), pose).rotation;
                let arm = local(Limb::Shoulder, -foot, g);
                if let Some(previous) = last {
                    assert!(arm.angle_between(previous) < 0.42, "arm jumped at {frame}");
                }
                last = Some(arm);
                for (i, (limb, s)) in [
                    (Limb::Shoulder, -foot),
                    (Limb::Torso, 0.),
                    (Limb::Hip, foot),
                ]
                .into_iter()
                .enumerate()
                {
                    if i < 2 || frame < -4 {
                        peaks[i] =
                            peaks[i].max(local(limb, s, g).angle_between(local(limb, s, free)));
                    }
                }
                if frame == 0 {
                    assert_eq!(g.foot, foot);
                    assert!(g.swing.abs() < 0.001);
                    assert!(g.power + g.trap > 0.25);
                }
                if (-2..=2).contains(&frame) {
                    let sole = root.transform_point(boot(-foot, g));
                    let was = *anchor.get_or_insert(sole);
                    assert!(
                        sole.y.abs() < 0.02 && sole.distance(was) < 0.02,
                        "support {foot} {pace} {frame} {was:?} -> {sole:?}"
                    );
                }
                if frame == 40 {
                    assert!(actor.kick.is_none());
                    assert!(arm.angle_between(local(Limb::Shoulder, -foot, free)) < 0.001);
                }
            }
            peaks
        };
        let touch = measure(Strike::Trap, 14.);
        let pass = measure(Strike::Boot, 9.);
        let shot = measure(Strike::Boot, 38.);
        assert!(
            (touch[0] - pass[0]).abs() > 0.03 && (touch[1] - pass[1]).abs() > 0.01,
            "{foot} {touch:?} vs {pass:?}"
        );
        for (weak, firm) in pass.into_iter().zip(shot) {
            assert!(firm > weak + 0.08, "{foot} {pass:?} vs {shot:?}");
        }
    }
}

#[test]
fn locomotion_running_pass_and_reception_preserve_the_step() {
    let mut rehearsal = passing_fixture();
    rehearsal.seek(0.0);
    let mut phases = [None; 2];
    let mut strikes = 0;
    let mut receptions = 0;
    let mut supported_actions = 0;
    for _ in 0..480 {
        rehearsal.tick();
        for id in [1, 2] {
            let now = rehearsal.now();
            let actor = rehearsal.actor(id).unwrap();
            let gait = actor.pose;
            if let Some(was) = phases[id as usize - 1] {
                assert!(folded(actor.phase - was).abs() <= FRAC_PI_2 + 1e-5);
            }
            phases[id as usize - 1] = Some(actor.phase);
            if gait.power > 0.05 {
                strikes += 1;
                assert!((now - 4000.0).abs() < 900.0);
            }
            if gait.trap > 0.05 {
                receptions += 1;
                assert!((now - 5250.0).abs() < 900.0);
            }
            if gait.power + gait.trap > 0.05 {
                let foot = usize::from(gait.foot > 0.0);
                assert_eq!(gait.hold[foot].weight, 0.0, "action foot stayed planted");
                supported_actions += usize::from(gait.hold[1 - foot].weight > 0.5);
            }
        }
    }
    assert!(strikes > 3, "no running pass: {strikes}");
    assert!(receptions > 3, "no reception: {receptions}");
    assert!(
        supported_actions > 0,
        "no supporting contact during either action"
    );
}

#[test]
fn locomotion_seek_reconstructs_destination_motion_without_source_contacts() {
    let mut played = fixture();
    played.seek(0.0);
    for _ in 0..360 {
        played.tick();
    }
    let mut jumped = fixture();
    jumped.seek(0.0);
    for _ in 0..60 {
        jumped.tick();
    }
    jumped.seek(6000.0);
    for id in 1..=5 {
        let position = jumped.position(id);
        let a = picture(played.actor(id).unwrap(), 1.0 / 60.0);
        let actor = jumped.actor(id).unwrap();
        assert!((actor.speed - a.speed).abs() < 0.2, "pace #{id}");
        assert!(
            folded(actor.heading - a.heading).abs() < 5.0f32.to_radians(),
            "heading #{id}"
        );
        for plant in actor.plants.iter().flatten() {
            if let Some(at) = plant.held_spot() {
                assert!((at - position).length() < 1.5, "source plant survived seek");
            }
        }
    }
}

#[test]
fn locomotion_curves_obey_yaw_ceiling_and_stops_finish_supported() {
    let mut rehearsal = fixture();
    rehearsal.seek(0.0);
    let mut heading = rehearsal.actor(4).unwrap().heading;
    for _ in 0..690 {
        rehearsal.tick();
        let actor = rehearsal.actor(4).unwrap();
        let ceiling = Actors::PIVOT_RATE.0.max(Actors::PIVOT_RATE.1);
        assert!(folded(actor.heading - heading).abs() <= ceiling / 60.0 + 1e-4);
        heading = actor.heading;
    }
    let settled = [1, 3].map(|id| {
        let actor = rehearsal.actor(id).unwrap();
        (
            actor.phase,
            [-1., 1.].map(|s| Physique::palm(s, actor.pose)),
        )
    });
    for _ in 0..24 {
        rehearsal.tick();
    }
    for (id, (phase, palms)) in [1, 3].into_iter().zip(settled) {
        let actor = rehearsal.actor(id).unwrap();
        assert!(actor.tread < Actors::STEPPING);
        assert!(folded(phase - actor.phase).abs() < 0.01);
        for (s, old) in [-1., 1.].into_iter().zip(palms) {
            assert!(old.distance(Physique::palm(s, actor.pose)) < 0.04);
        }
        assert!(
            actor
                .plants
                .iter()
                .flatten()
                .any(|plant| plant.held_spot().is_some())
        );
    }
}

fn keeper_fixture(moving: bool) -> Rehearsal {
    let mut tracks = ReplayTracks::default();
    let mut keeper = Track::default();
    keeper.merge(
        (0..=300)
            .map(|i| {
                let t = i as f32 * 0.03;
                let flight = (t - 4.0).clamp(0.0, 0.6);
                let x = 48.0
                    + 48.0 * flight
                    + if moving {
                        24.0 * (t - 4.6).max(0.0)
                    } else {
                        0.0
                    };
                let z = if t > 4.0 && t < 4.6 {
                    0.35 * (PI * flight / 0.6).sin()
                } else {
                    0.0
                };
                Sample {
                    t: i * 30,
                    x,
                    y: 272.5,
                    z,
                }
            })
            .collect(),
    );
    tracks.players.insert(7, keeper);
    tracks.ball.merge(
        (0..=300)
            .map(|i| {
                let t = i as f32 * 0.03;
                Sample {
                    t: i * 30,
                    x: (420.0 - 90.0 * t).max(20.0),
                    y: 272.5,
                    z: 0.1,
                }
            })
            .collect(),
    );
    Rehearsal::from_tracks(tracks, 0.0, 9000.0, &[7], &HashMap::new())
}

#[test]
fn locomotion_keeper_recovers_into_the_recorded_ground_movement() {
    for moving in [false, true] {
        let mut rehearsal = keeper_fixture(moving);
        rehearsal.seek(0.0);
        let mut airborne = 0;
        let mut dragged = 0;
        let mut previous = None;
        for _ in 0..480 {
            rehearsal.tick();
            let position = rehearsal.position(7);
            let ground = previous.map_or(0.0, |was: Vec3| (position - was).length() * 60.0);
            previous = Some(position);
            let actor = rehearsal.actor(7).unwrap();
            airborne += usize::from(actor.height > Actors::AIRBORNE_FEET && actor.dive > 0.1);
            dragged += usize::from(
                actor.height <= Actors::AIRBORNE_FEET && actor.dive > 0.7 && ground > 2.0,
            );
        }
        let actor = rehearsal.actor(7).unwrap();
        assert!(airborne > 10, "no recorded dive");
        assert!(dragged <= 12, "sprawled body dragged for {dragged} frames");
        assert!(actor.dive < 0.01);
        if moving {
            assert!(actor.speed > 2.5);
        } else {
            assert!(actor.speed < 0.1);
        }
    }
}

#[test]
fn locomotion_pause_freezes_all_movement_state() {
    let mut rehearsal = fixture();
    rehearsal.dress(Grain::FULL);
    rehearsal.seek(0.0);
    for _ in 0..180 {
        rehearsal.tick();
    }
    let fingerprint = |rehearsal: &Rehearsal| {
        let mut hash = DefaultHasher::new();
        rehearsal.fingerprint(&mut hash);
        for slot in &rehearsal.squad.players {
            let actor = &slot.actor;
            for value in [
                actor.phase,
                actor.speed,
                actor.heading,
                actor.steering.yaw_rate,
                actor.drive,
                actor.turn,
                actor.stance,
                actor.look,
                actor.idle,
                actor.tread,
            ] {
                value.to_bits().hash(&mut hash);
            }
        }
        hash.finish()
    };
    let before = fingerprint(&rehearsal);
    for _ in 0..30 {
        rehearsal.hold();
    }
    assert_eq!(before, fingerprint(&rehearsal));
    rehearsal.recording.playback.playing = true;
    for _ in 0..15 {
        rehearsal.run();
        assert_eq!(rehearsal.changed(), 0, "buffering rewrote the rig");
    }
    assert_eq!(before, fingerprint(&rehearsal));
    rehearsal.seek(rehearsal.until);
    rehearsal.hold();
    assert!(rehearsal.recording.playback.at_full_time());
    let last = fingerprint(&rehearsal);
    rehearsal.hold();
    assert_eq!(last, fingerprint(&rehearsal));
}

#[test]
fn conceding_players_turn_before_the_first_step_even_on_slow_recordings() {
    // The ball stays in the net. The player faces it, stops for 1.6 s,
    // then walks away below the ordinary 1.1 m/s facing threshold.
    for (fps, speed, direction) in [(30., 1., 1.), (60., 2., -1.), (120., 0.5, 1.)] {
        let mut tracks = ReplayTracks::default();
        let sample = |t, distance| Sample {
            t,
            x: if direction > 0. {
                distance
            } else {
                840. - distance
            },
            y: 272.5,
            z: 0.,
        };
        tracks.ball.merge(vec![sample(0, -5.), sample(7200, -5.)]);
        let mut track = Track::default();
        track.merge(
            (0..=240)
                .map(|i| {
                    let t = i * 30;
                    let walk = (t as f32 - 3600.).clamp(0., 2400.) * 0.007;
                    sample(t, 90. + (walk * 10.).round() / 10.)
                })
                .collect(),
        );
        tracks.players.insert(7, track);
        let home = direction > 0.;
        let mut game = Rehearsal::from_tracks(tracks, 0., 7200., &[], &HashMap::from([(7, home)]));
        game.at_fps(fps);
        game.at_speed(speed);
        game.seek(0.);
        let mut last = game.actor(7).unwrap().heading;
        assert!(last.sin() * direction < -0.99);
        let mut reacted = false;
        while game.now() < 7000. {
            let now = game.now() + game.frame_ms * f64::from(speed);
            game.squad.aftermath = Aftermath::goal(!home, now - 2000.);
            game.tick();
            let actor = game.actor(7).unwrap();
            let g = actor.pose;
            assert_eq!(g.doubled_over, 0.);
            reacted |= g.despair > 0.5;
            let turn = folded(actor.heading - last).abs();
            assert!(turn <= Actors::PIVOT_RATE.0 * speed / fps as f32 + 1e-4);
            last = actor.heading;
            if now >= 3600. {
                assert!(last.sin() * direction > 0.95, "{now}: facing {last}");
                assert_eq!(g.despair + g.hands_to_head + g.hands_on_hips, 0.);
            }
            if (4000.0..5900.).contains(&now) {
                assert!(g.course.y > 0.95);
                let torso = step(Limb::Torso, 0., origin(Limb::Torso, 0.), g);
                assert!((torso.rotation * Vec3::Y).y > 0.96);
            }
        }
        assert!(reacted);
        game.squad.aftermath = Aftermath::goal(!home, 3100.);
        game.seek(5100.);
        let actor = game.actor(7).unwrap();
        assert!(actor.heading.sin() * direction > 0.99);
        assert_eq!(actor.pose.despair, 0.);
    }
}

#[test]
fn a_cut_or_placement_is_never_a_step_toward_the_restart() {
    let mut actor = PlayerActor::new(7, false, true);
    actor.despair = 1.;
    actor.goal_since = Some(1.);
    let mut track = Track::default();
    let sample = |t, x| Sample {
        t,
        x,
        y: 272.5,
        z: 0.,
    };
    track.merge(vec![
        sample(0, 90.),
        sample(1200, 90.),
        sample(1230, 91.),
        sample(1260, 92.),
        sample(1290, 420.),
    ]);
    let mut motion = Motion {
        track: Some(&track),
        bounds: (0., 1200.),
        now: 1000.,
        delta: 1. / 60.,
        ball: &BallState::default(),
        fallback_step: Vec3::ZERO,
        unwatched: true,
        reset: false,
    };
    let here = Field::to_world(90., 272.5, 0.);
    assert_eq!(actor.next_return_step(&motion, here), Some(Vec3::ZERO));
    motion.bounds.1 = 1260.;
    assert!(actor.next_return_step(&motion, here).unwrap().x > 0.2);
    motion.bounds.1 = 2000.;
    assert!(actor.next_return_step(&motion, here).is_none());
}

#[test]
fn locomotion_lineup_uses_ceremony_roots_even_with_loaded_tracks() {
    let mut actor = PlayerActor::new(7, false, true);
    actor.stand_to_attention(0.0);
    let mut track = Track::default();
    track.merge(vec![
        Sample {
            t: 0,
            x: 20.0,
            y: 20.0,
            z: 0.0,
        },
        Sample {
            t: 1000,
            x: 20.0,
            y: 20.0,
            z: 0.0,
        },
    ]);
    let mut root = Transform::from_translation(Vec3::new(2.0, 0.0, 3.0));
    actor.advance_locomotion(
        &mut root,
        Motion {
            track: Some(&track),
            bounds: (0.0, 1000.0),
            now: 500.0,
            delta: 1.0 / 60.0,
            ball: &BallState::default(),
            fallback_step: Vec3::ZERO,
            unwatched: true,
            reset: true,
        },
    );
    let held: Vec<_> = actor
        .plants
        .iter()
        .flatten()
        .filter_map(|plant| plant.held_spot())
        .collect();
    assert!(!held.is_empty());
    assert!(held.iter().all(|at| at.distance(root.translation) < 1.5));
}

#[test]
fn at_sixteen_times_speed_a_sprint_advances_at_most_a_quarter_turn() {
    for fps in [30., 60., 120.] {
        let mut scene = fixture();
        scene.at_fps(fps);
        scene.at_speed(16.);
        scene.seek(2000.);
        let mut phase = scene.actor(3).unwrap().phase;
        let mut capped = 0;
        while scene.now() < 4600. {
            scene.tick();
            let actor = scene.actor(3).unwrap();
            assert!(actor.reset_phase.is_none());
            let step = folded(actor.phase - phase);
            assert!(
                (0.0..=FRAC_PI_2 + 1e-5).contains(&step),
                "{fps} fps step {step}"
            );
            phase = actor.phase;
            capped += usize::from(step >= FRAC_PI_2 - 1e-5);
        }
        assert!(capped > 0);
    }
}
