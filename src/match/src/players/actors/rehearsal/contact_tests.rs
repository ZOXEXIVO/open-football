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
