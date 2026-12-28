use super::*;
use crate::recording::replay::Sample;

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
