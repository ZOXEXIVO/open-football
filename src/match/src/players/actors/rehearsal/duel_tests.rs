use super::*;
use crate::recording::replay::{Sample, TackleSample};

// A straight carry on +Z. One player shadows the carrier, another offers
// support, then they separate. No state labels or possession metadata.
fn carry(side: f32, pace: f32, tackle: bool) -> Rehearsal {
    let mut tracks = ReplayTracks::default();
    let line = |apart: f32| {
        (0..=200)
            .map(|i| {
                let t = i as f32 * 0.03;
                let drift = if apart.abs() < 2. && apart != 0. {
                    side * (t - 3.5).max(0.) * 4.
                } else {
                    0.
                };
                Sample {
                    t: i * 30,
                    x: 420. + (apart + drift) / Field::METERS_PER_UNIT,
                    y: 120. + t * pace / Field::METERS_PER_UNIT,
                    z: 0.,
                }
            })
            .collect()
    };
    tracks.ball.merge(line(0.));
    for (id, x) in [(7, 0.), (8, -side * 3.), (20, side * 0.82)] {
        tracks.players.entry(id).or_default().merge(line(x));
    }
    if tackle {
        tracks.events.push(MatchEvent {
            timestamp: 3000,
            category: "player".into(),
            description: "TacklingBall(20)".into(),
        });
    }
    let sides = HashMap::from([(7, true), (8, true), (20, false)]);
    let mut game = Rehearsal::from_tracks(tracks, 0., 6000., &[], &sides);
    game.dress(Grain::FULL);
    game
}

#[test]
fn a_running_touch_meets_the_boot_and_rolls_clear_between_strides() {
    let mut still = carry(1., 0., false);
    still.seek(5100.);
    let standing = still.ball().unwrap() - still.position(7);
    assert!(standing.with_y(0.).length() >= 0.25, "{standing:?}");
    for fps in [30., 60., 120.] {
        let mut game = carry(1., 4.5, false);
        game.at_fps(fps);
        game.seek(4100.);
        let mut near = f32::MAX;
        let mut far = 0_f32;
        let mut last = game.ball().unwrap();
        let mut contacts = 0;
        let mut touching = false;
        while game.now() < 5900. {
            game.tick();
            let ball = game.ball().unwrap();
            let lead = ball.z - game.position(7).z;
            let slot = &game.squad.players[game.index(7)];
            let side = Complexion::footedness(7);
            let boot = slot
                .rig
                .as_ref()
                .unwrap()
                .bones
                .iter()
                .find(|b| b.limb() == Limb::Ankle && b.side() == side)
                .unwrap();
            let toe = boot.world.transform_point3(Vec3::new(0., 0.012, 0.14));
            let gap = toe.distance(ball) - Actors::BALL_RADIUS;
            if gap < 0.055 && !touching {
                contacts += 1;
            }
            touching = gap < 0.055;
            near = near.min(lead);
            far = far.max(lead);
            assert!(ball.z > last.z, "rolled backwards at {} ms", game.now());
            last = ball;
        }
        assert!(near > standing.with_y(0.).length() + 0.15, "nearest {near}");
        assert!(far - near > 0.22, "lead {near}..{far} m at {fps} fps");
        assert!(
            (2..=4).contains(&contacts),
            "{contacts} contacts at {fps} fps"
        );
    }
}

#[test]
fn turning_away_from_a_rolling_ball_cannot_pull_it_backwards() {
    for turn in [4.5, 4.65, 4.8, 4.95] {
        let pace = 4.5;
        let mut game = carry(1., pace, false);
        let runner = game.recording.tracks.players.get_mut(&7).unwrap();
        *runner = Default::default();
        runner.merge(
            (0..=200)
                .map(|i| {
                    let t = i as f32 * 0.03;
                    Sample {
                        t: i * 30,
                        x: 420. + (t - turn).max(0.) * pace / Field::METERS_PER_UNIT,
                        y: 120. + t.min(turn) * pace / Field::METERS_PER_UNIT,
                        z: 0.,
                    }
                })
                .collect(),
        );
        game.seek(4100.);
        let mut last = game.ball().unwrap();
        while game.now() < 5600. {
            game.tick();
            let ball = game.ball().unwrap();
            assert!(
                ball.z >= last.z,
                "turned at {turn}, pulled back at {} ms",
                game.now()
            );
            last = ball;
        }
        let ball = &game.squad.ball;
        assert_eq!(ball.dribbler, None);
        assert_eq!(ball.drawn, Some(ball.position));
    }
}

#[test]
fn the_carrier_holds_off_the_marker_and_touches_with_the_far_foot() {
    for side in [-1., 1.] {
        let mut game = carry(side, 3.7, false);
        game.seek(1200.);
        let mut gap = f32::MAX;
        let mut furthest = 0_f32;
        for _ in 0..110 {
            game.tick();
            let ball = game.ball().unwrap();
            let root = game.position(7);
            let player = &game.squad.players[game.index(7)];
            let gait = player.actor.pose;
            assert!(gait.duel.shield > 0.7 && gait.duel.side * side > 0.9);
            assert!(side * (ball.x - root.x) < -0.07);
            let foot = player
                .rig
                .as_ref()
                .unwrap()
                .bones
                .iter()
                .find(|b| b.limb() == Limb::Ankle && b.side() == -side)
                .unwrap();
            let toe = foot.world.transform_point3(Vec3::new(0., 0.012, 0.14));
            gap = gap.min(toe.distance(ball) - Actors::BALL_RADIUS);
            furthest = furthest.max(ball.z - root.z);
            assert!(game.actor(8).unwrap().supporting);
            assert!(!game.actor(20).unwrap().supporting);
            assert_eq!(game.actor(20).unwrap().pose.duel.extend, 0.);
        }
        assert!(gap.abs() < 0.055, "touch gap {gap}");
        assert!(furthest > 0.6);
        game.seek(5800.);
        assert!(game.actor(7).unwrap().pose.duel.shield < 0.01);
    }
}

#[test]
fn a_slide_reaches_low_and_recovers_even_without_a_winning_event() {
    for side in [-1., 1.] {
        let mut game = carry(side, 3.5, false);
        game.recording.tracks.tackles.push(TackleSample {
            t: 3000,
            id: 20,
            slide: true,
        });
        game.seek(3000.);
        assert_eq!(game.actor(7).unwrap().pose.duel.slide, 0.);
        let actor = game.actor(20).unwrap();
        let gait = actor.pose;
        assert!(gait.duel.slide > 0.99);
        let legs = Physique::legs(&gait, &actor.posture);
        let lead = legs[usize::from(gait.duel.foot > 0.)].sole;
        let trail = legs[usize::from(gait.duel.foot < 0.)].sole;
        assert!(
            lead.z > 0.8 && lead.z > trail.z + 0.38,
            "{lead:?}, {trail:?}"
        );
        assert!((-0.015..0.085).contains(&lead.y), "{lead:?}");
        game.seek(3300.);
        assert!(game.actor(20).unwrap().pose.duel.slide > 0.7);
        game.seek(3800.);
        assert_eq!(game.actor(20).unwrap().pose.duel.slide, 0.);
        game.seek(2600.);
        assert_eq!(game.actor(20).unwrap().pose.duel.slide, 0.);
    }
}

#[test]
fn a_marker_loads_the_support_leg_reaches_once_and_recovers() {
    for side in [-1., 1.] {
        let mut game = carry(side, 1.6, true);
        game.seek(2700.);
        let before = game.actor(20).unwrap().pose;
        assert!(before.duel.jockey > 0.95 && before.duel.load == 0.);
        for _ in 0..18 {
            game.tick();
        }
        let actor = game.actor(20).unwrap();
        let gait = actor.pose;
        let foot = gait.duel.foot;
        assert!(gait.duel.extend > 0.99);
        let boots = Physique::legs(&gait, &actor.posture);
        let reach = boots[usize::from(foot > 0.)].sole;
        let plant = boots[usize::from(foot < 0.)].sole;
        assert!(plant.y < 0.03 && plant.y > -0.015, "support {plant:?}");
        assert!(reach.y > 0.02 && reach.y < 0.09, "jab {reach:?}");
        assert!(
            reach.distance(plant) > 0.49,
            "jab {reach:?}, support {plant:?}"
        );
        let at = game.ball().unwrap();
        game.hold();
        assert!(game.actor(20).unwrap().pose == gait);
        assert!(game.ball().unwrap().distance(at) < 0.001);
        for _ in 0..24 {
            game.tick();
        }
        assert_eq!(game.actor(20).unwrap().pose.duel.load, 0.);
        game.seek(900.);
        assert_eq!(game.actor(20).unwrap().pose.duel.extend, 0.);
    }
}
