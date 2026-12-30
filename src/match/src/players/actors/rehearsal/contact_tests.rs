use super::*;
use crate::recording::replay::Sample;

const CONTACT: f64 = 1500.;

// Position-only recordings have no event to tell the viewer who played the ball.
fn play(incoming: f32, outgoing: f32, height: f32, late_jump: bool) -> Rehearsal {
    let mut tracks = ReplayTracks::default();
    let mut ball = Vec::new();
    let mut player = Vec::new();
    for t in (0..=2700).step_by(30) {
        let elapsed = (t as f32 - CONTACT as f32) * 0.001;
        let speed = if elapsed < 0. { incoming } else { outgoing };
        ball.push(Sample {
            t,
            x: 420. + elapsed * speed / Field::METERS_PER_UNIT,
            y: 272.5,
            z: height,
        });
        player.push(Sample {
            t,
            x: 420.,
            y: 272.5,
            z: if late_jump {
                (4. * elapsed - 4.905 * elapsed * elapsed).max(0.)
            } else {
                0.
            },
        });
    }
    tracks.ball.merge(ball);
    tracks.players.entry(7).or_default().merge(player);
    let mut r = Rehearsal::from_tracks(tracks, 0., 2700., &[], &HashMap::new());
    r.dress(Grain::FULL);
    r.squad.players[0].root.scale = Vec3::new(0.94, 1.05, 0.94);
    r
}

// Measure from the final skinned joint, independently of the contact solver.
pub(super) fn surface_gap(r: &Rehearsal, kind: Strike) -> f32 {
    let slot = &r.squad.players[0];
    let kick = slot.actor.kick.expect("wind-up at contact");
    assert!(kick.kind == kind);
    let (limb, side, local) = if kind == Strike::Head {
        (Limb::Head, 0., Vec3::new(0., 0.195, 0.079))
    } else {
        (Limb::Ankle, kick.foot, Vec3::new(0., 0.012, 0.14))
    };
    let joint = slot
        .rig
        .as_ref()
        .unwrap()
        .bones
        .iter()
        .find(|b| b.limb() == limb && b.side() == side)
        .unwrap();
    let point = joint.world.transform_point3(local);
    point.distance(r.ball().unwrap()) - Actors::BALL_RADIUS
}

#[test]
fn a_ball_passing_a_stationary_player_stays_on_its_recorded_path() {
    for (speed, height) in [(0.9, 0.), (3., 0.), (0.25, 0.35)] {
        let mut game = play(speed, speed, height, false);
        game.seek(CONTACT - 400.);
        for _ in 0..48 {
            game.tick();
            let ball = &game.squad.ball;
            assert_eq!(ball.dribbler, None);
            assert_eq!(ball.drawn, Some(ball.position));
        }
    }
}

#[test]
fn a_ball_thirty_centimetres_away_cannot_start_a_dribble() {
    let mut game = play(0., 0., 0., false);
    game.recording.tracks.ball = Default::default();
    game.recording.tracks.ball.merge(
        (0..=2700)
            .step_by(30)
            .map(|t| Sample {
                t,
                x: 420. + 0.30 / Field::METERS_PER_UNIT,
                y: 272.5,
                z: 0.,
            })
            .collect(),
    );
    game.seek(CONTACT);
    for _ in 0..30 {
        game.tick();
        let ball = &game.squad.ball;
        assert_eq!(ball.dribbler, None);
        assert_eq!(ball.drawn, Some(ball.position));
    }
}

#[test]
fn a_stationary_kicker_sets_his_stance_before_the_backswing() {
    for speed in [-21., 21.] {
        let mut r = play(0., speed, 0., false);
        r.seek(CONTACT - 900.);
        let actor = r.actor(7).unwrap();
        assert!(actor.heading.sin() * speed.signum() > 0.95);
        assert_eq!(actor.pose.setup, 0.);
        for _ in 0..33 {
            r.tick();
        }
        let actor = r.actor(7).unwrap();
        let setup = actor.pose.setup;
        assert!(setup * Complexion::footedness(7) > 0.95);
        assert!(actor.kick.is_none());
        let feet = Physique::legs(&actor.pose, &actor.posture);
        let standing = feet[usize::from(setup < 0.)].sole;
        let striking = feet[usize::from(setup > 0.)].sole;
        assert!(standing.y.abs() < 0.025 && striking.z < standing.z);
        for frame in -20i32..=6 {
            r.tick();
            if frame.abs() <= 4 {
                let actor = r.actor(7).unwrap();
                let legs = Physique::legs(&actor.pose, &actor.posture);
                let support = legs[usize::from(setup < 0.)].sole;
                assert!(support.y.abs() < 0.03, "frame {frame} support {support:?}");
            }
            if frame == 0 {
                let actor = r.actor(7).unwrap();
                assert_eq!(actor.pose.setup, 0.);
                let leg = Physique::leg_joints(&actor.pose, &actor.posture, -setup.signum());
                assert!((leg[2].rotation * Vec3::Y).y > 0.99);
                assert!(surface_gap(&r, Strike::Boot).abs() < 0.03);
            }
        }
    }
}

#[test]
fn no_preparation_for_a_rolling_ball_or_a_restart_in_another_clip() {
    let mut r = play(0., 18., 0., false);
    r.recording.spans.set(vec![(0., 1300.), (1480., 2700.)]);
    r.seek(CONTACT - 350.);
    assert!(r.actor(7).unwrap().restart.is_none());
    let mut r = play(2., 18., 0., false);
    r.seek(CONTACT - 200.);
    assert!(r.actor(7).unwrap().restart.is_none());
}

// A recorded corner. At 660 ms the ball has run out of forward speed and
// drops back towards the taker. The receiver's recorded feet stay on the turf.
fn cushioned_corner() -> Rehearsal {
    let mut tracks = ReplayTracks::default();
    let ball = [
        (60, 808.3, 268.7, 5.87),
        (420, 803.2, 320.3, 4.08),
        (540, 801.6, 336.6, 3.23),
        (570, 801.2, 340.7, 3.00),
        (600, 800.8, 344.6, 2.76),
        (630, 800.4, 348.6, 2.52),
        (660, 800.4, 349.7, 2.40),
        (690, 800.5, 349.4, 2.33),
        (720, 800.7, 349.1, 2.25),
        (750, 800.9, 348.7, 2.16),
        (780, 801.0, 348.4, 2.07),
        (930, 801.8, 346.8, 1.46),
        (1140, 802.8, 344.5, 0.26),
        (1170, 803.0, 344.1, 0.05),
        (1200, 803.2, 343.7, 0.),
        (1230, 803.5, 343.3, 0.),
        (1260, 804.9, 341.3, 0.02),
        (1290, 808.4, 335.8, 0.06),
        (1320, 811.8, 330.3, 0.10),
    ];
    let player = [
        (90, 801.5, 353.6),
        (420, 801.3, 353.6),
        (540, 801.1, 352.9),
        (600, 801.0, 352.5),
        (660, 800.9, 352.1),
        (720, 800.9, 351.5),
        (780, 800.8, 350.8),
        (930, 801.1, 348.4),
        (1140, 802.6, 344.6),
        (1230, 803.4, 343.4),
        (1320, 804.3, 342.4),
    ];
    tracks.ball.merge(
        ball.into_iter()
            .map(|(t, x, y, z)| Sample { t, x, y, z })
            .collect(),
    );
    tracks.players.entry(7).or_default().merge(
        player
            .into_iter()
            .map(|(t, x, y)| Sample { t, x, y, z: 0. })
            .collect(),
    );
    let mut r = Rehearsal::from_tracks(tracks, 60., 1320., &[], &HashMap::new());
    r.dress(Grain::FULL);
    r
}

#[test]
fn a_soft_knock_down_from_a_corner_meets_the_forehead_before_the_shot() {
    for fps in [30, 60, 120] {
        let mut r = cushioned_corner();
        r.at_fps(f64::from(fps));
        r.seek(160.);
        for _ in 0..fps / 2 {
            r.tick();
        }
        let actor = r.actor(7).unwrap();
        assert!(actor.height > 0.5, "lift {} m at {fps} fps", actor.height);
        let gap = surface_gap(&r, Strike::Head);
        assert!(gap.abs() < 0.03, "forehead gap {gap} m at {fps} fps");
        for _ in 0..fps / 2 {
            r.tick();
        }
        assert!(r.actor(7).unwrap().height < 0.02);
        for _ in 0..fps / 10 {
            r.tick();
        }
        assert_eq!(r.actor(7).unwrap().kick.map(|k| k.kind), Some(Strike::Boot));
    }
}

#[test]
fn the_knock_down_survives_a_seek_but_needs_a_player_close_to_the_ball() {
    let mut r = cushioned_corner();
    r.seek(660.);
    assert!(surface_gap(&r, Strike::Head).abs() < 0.03);
    r.hold();
    assert!(surface_gap(&r, Strike::Head).abs() < 0.03);

    let mut r = cushioned_corner();
    let mut far = Track::default();
    far.merge(
        [60, 660, 1320]
            .map(|t| Sample {
                t,
                x: 800.9,
                y: 358.,
                z: 0.,
            })
            .to_vec(),
    );
    r.recording.tracks.players.insert(7, far);
    r.seek(660.);
    let actor = r.actor(7).unwrap();
    assert_eq!(actor.height, 0.);
    assert!(actor.kick.is_none());
}

#[test]
fn a_redirected_cross_meets_the_forehead_at_the_top_of_one_jump() {
    for late_jump in [false, true] {
        let mut r = play(16., -11., 2.65, late_jump);
        r.seek(CONTACT - 200.);
        assert!(r.squad.players[0].actor.height > 0.45);
        for _ in 0..12 {
            r.tick();
        }
        let gap = surface_gap(&r, Strike::Head);
        assert!(gap.abs() < 0.02, "forehead gap {gap} m");
        assert!(r.squad.players[0].actor.height > 0.72);
        let at = r.ball().unwrap();
        r.hold();
        assert!(
            at.distance(r.ball().unwrap()) < 0.001,
            "a paused header moved"
        );
        for _ in 0..30 {
            r.tick();
        }
        assert!(r.squad.players[0].actor.height < 0.02);
        assert!((r.ball().unwrap().x + 5.5).abs() < 0.02);
    }
}

#[test]
fn the_ball_meets_the_boot_then_leaves_on_the_first_frame() {
    for height in [0., 0.7] {
        for fps in [30., 60., 120.] {
            let mut r = play(0., 35., height, false);
            r.at_fps(fps);
            r.seek(CONTACT);
            let gap = surface_gap(&r, Strike::Boot);
            assert!(
                gap.abs() < 0.02,
                "toe gap {gap} m at height {height}, {fps} fps"
            );
            let at = r.ball().unwrap();
            r.hold();
            assert!(at.distance(r.ball().unwrap()) < 0.001);
            r.tick();
            let away = r.ball().unwrap().x - at.x;
            assert!(away > 15. / fps as f32, "moved {away} m at {fps} fps");
        }
    }
}

#[test]
fn a_reception_is_cushioned_by_the_receiving_foot() {
    let mut r = play(20., 0., 0., false);
    r.seek(CONTACT);
    let gap = surface_gap(&r, Strike::Trap);
    assert!(gap.abs() < 0.02, "trap gap {gap} m");
}

#[test]
fn a_clean_flight_or_an_unreachable_deflection_never_lifts_the_player() {
    for (outgoing, height) in [(16., 2.65), (8., 2.65), (-11., 3.4)] {
        let mut r = play(16., outgoing, height, false);
        r.seek(CONTACT);
        let actor = &r.squad.players[0].actor;
        assert!(actor.kick.is_none());
        assert_eq!(actor.height, 0.);
    }
}

#[test]
fn a_named_clearance_wins_a_crowded_header() {
    let mut r = play(16., -11., 2.65, false);
    let mut other = Squad::new([(9, false, true)]);
    let mut slot = other.players.pop().unwrap();
    slot.dress();
    slot.shown = true;
    r.squad.players.push(slot);
    r.recording.tracks.players.entry(9).or_default().merge(
        (0..=2700)
            .step_by(30)
            .map(|t| Sample {
                t,
                x: 423.,
                y: 272.5,
                z: 0.,
            })
            .collect(),
    );
    r.recording.tracks.events.push(MatchEvent {
        timestamp: CONTACT as u64 + 20,
        category: "ball".into(),
        description: "HeadedClear(9, [[420.0, 272.5, 2.65]])".into(),
    });
    r.seek(CONTACT);
    assert!(r.squad.players[0].actor.kick.is_none());
    assert!(r.squad.players[1].actor.height > 0.6);
    assert_eq!(
        r.squad.players[1].actor.kick.map(|k| k.kind),
        Some(Strike::Head)
    );
}

#[test]
fn a_cut_does_not_anticipate_the_next_clips_header() {
    let mut r = play(16., -11., 2.65, false);
    r.recording.spans.set(vec![(0., 1400.), (1480., 2700.)]);
    r.seek(1390.);
    assert!(r.squad.players[0].actor.kick.is_none());
    assert_eq!(r.squad.players[0].actor.height, 0.);
}

#[test]
fn the_crossbar_and_a_gap_in_the_track_are_not_headers() {
    for (x, gap) in [(Field::UNITS_X, 30), (420., 300)] {
        let mut ball = Track::default();
        ball.merge(vec![
            Sample {
                t: 600 - gap,
                x: x - 4.,
                y: 272.5,
                z: Field::PHYSICS_GOAL_HEIGHT,
            },
            Sample {
                t: 600,
                x,
                y: 272.5,
                z: Field::PHYSICS_GOAL_HEIGHT,
            },
            Sample {
                t: 630,
                x: x - 3.,
                y: 272.5,
                z: Field::PHYSICS_GOAL_HEIGHT,
            },
        ]);
        assert!(Actors::next_impact(&mut ball, 560.).is_none());
    }
}
