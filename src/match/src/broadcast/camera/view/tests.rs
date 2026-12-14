use super::*;
use crate::recording::playback::Playback;
use crate::scene::field::Field;

#[test]
fn corners_and_hits_use_the_rendered_lens_in_logical_pixels() {
    let mut view = View::default();
    let mut squad = Squad::new([(12, false, true), (13, false, true)]);
    squad.players[0].shown = true;
    squad.players[1].shown = true;
    squad.players[1].root.translation = Vec3::NEG_Z * 0.25;
    for (width, height, scale) in [
        (1280, 720, 1.),
        (390, 844, 3.),
        (960, 720, 2.),
        (1511, 811, 1.25),
    ] {
        let size = Vec2::new(width as f32, height as f32);
        view.resize(
            size,
            (size.x * scale).round() as u32,
            (size.y * scale).round() as u32,
        );
        view.follow(0., true, &squad);
        // Opening shot from the desktop camera trace. Resolve the plane
        // distances independently of matrix inversion and GL clip space.
        let up = Vec3::new(0., 0.97622246, 0.2167711);
        let forward = Vec3::new(0., -0.2167711, 0.9762225);
        let stand = Vec3::new(0., 18., -82.06249);
        assert!(view.eye().distance(stand) < 1e-4);
        for x in [-Field::HALF_LENGTH, Field::HALF_LENGTH] {
            for z in [-Field::HALF_WIDTH, Field::HALF_WIDTH] {
                let point = Vec3::new(x, 0., z);
                let ray = point - stand;
                let half = forward.dot(ray) * (0.265_f32 / 2.).tan();
                let expected =
                    (Vec2::ONE - Vec2::new(x / view.aspect, up.dot(ray)) / half) * size * 0.5;
                assert!(view.project(point).unwrap().distance(expected) < 0.003);
            }
        }
        assert_eq!(view.project(stand - forward), None);
        assert_eq!(view.project(stand + forward * 0.1), None);
        let at = view.project(Vec3::Y).unwrap();
        view.pick(at, &squad);
        assert_eq!(view.subject.id(), Some(13));
        squad.players[1].shown = false;
        view.track(0.1, &squad);
        assert!(!view.subject.locked());
        view.pick(at, &squad);
        assert_eq!(view.subject.id(), Some(12));
        view.pick(Vec2::ZERO, &squad);
        assert!(!view.subject.locked());
        squad.players[1].shown = true;
    }
}

#[test]
fn zoom_orbit_and_flight_respect_the_rig_limits() {
    let mut view = View::default();
    let squad = Squad::default();
    for size in [Vec2::new(1280., 720.), Vec2::new(360., 720.)] {
        view.resize(size, size.x as u32 * 2, size.y as u32 * 2);
        view.follow(0., true, &squad);
        let rest = view.pose;
        view.wheel(50., true);
        assert_eq!(view.zoom.factor, 1.10);
        view.wheel(-100., false);
        assert_eq!(view.zoom.factor, 0.45);
        view.wheel(100., false);
        assert_eq!(view.zoom.factor, 3.);
        view.orbit.drag(Vec2::splat(1e4), &mut view.flight);
        assert_eq!(view.orbit.elevation, 1.4);
        assert!(view.orbit.bearing.abs() <= super::super::PI);
        view.orbit.drag(Vec2::splat(-1e4), &mut view.flight);
        assert_eq!(view.orbit.elevation, 0.035);
        let keys = BTreeSet::from(["KeyW".into(), "ArrowUp".into(), "ShiftRight".into()]);
        view.steer(&keys, Vec3::ZERO, false, 0.1);
        assert!((view.eye().distance(rest.translation) - 8.32).abs() < 1e-4);
        assert!(view.moved());
        view.steer(&BTreeSet::new(), Vec3::Y, true, 10.);
        assert_eq!(view.eye().y, 130.);
        view.steer(&BTreeSet::new(), Vec3::NEG_Y, true, 10.);
        assert_eq!(view.eye().y, 0.6);
        view.steer(&keys, Vec3::ZERO, false, 10.);
        assert_eq!(view.eye().z, Field::HALF_WIDTH + 150.);
        view.reset();
        view.follow(0., true, &squad);
        assert!(!view.moved());
        assert_eq!(view.pose, rest);
        assert_eq!(view.fov, TvCamera::FOV);
    }
}

#[test]
fn skipping_restores_the_first_clip_but_a_scrub_keeps_the_chosen_frame() {
    for scrub in [false, true] {
        let mut replay = Recording::new(Playback::new(10000.));
        let squad = Squad::default();
        let mut view = View {
            lineup: Lineup::walking_out(),
            ..View::default()
        };
        if scrub {
            replay.playback.seek_to(0.75);
        } else {
            replay.playback.playing = true;
        }
        view.hold(0.04, &mut replay, true, &squad);
        view.frame(0.04, &replay, &squad);
        assert!(replay.playback.seeked);
        assert_eq!(view.dip, if scrub { 0. } else { 1. });
        assert_eq!(replay.playback.time_ms, if scrub { 7500. } else { 0. });
        assert!(!view.lineup.on());
        replay.playback.end_frame();
        view.hold(0.04, &mut replay, true, &squad);
        assert!(!view.lineup.on());
    }
}

#[test]
fn the_ring_stays_with_a_moving_target_until_he_leaves_the_picture() {
    let mut view = View::default();
    let mut squad = Squad::new([(42, false, true)]);
    squad.players[0].shown = true;
    let replay = Recording::new(Playback::new(1000.));
    view.pick(view.project(Vec3::Y).unwrap(), &squad);
    squad.players[0].root.translation = Vec3::new(3., 1., -5.);
    view.frame(0.04, &replay, &squad);
    assert_eq!(
        view.ring.unwrap().w_axis.truncate(),
        Vec3::new(3., 0.024, -5.)
    );
    squad.players[0].shown = false;
    view.frame(0.04, &replay, &squad);
    assert!(view.ring.is_none());
}

#[test]
fn the_broadcast_view_settles_exactly_over_still_play_even_at_variable_frame_intervals() {
    let mut view = View::default();
    let mut squad = Squad::default();
    squad.ball.on_pitch = true;
    squad.ball.position = Vec3::new(37.52, 0.1, -24.21);
    for _ in 0..300 {
        view.follow(1. / 60., false, &squad);
    }
    let still = view.clip;
    for ms in 9..33 {
        view.follow(ms as f32 * 0.001, false, &squad);
        assert_eq!(view.clip, still);
    }
    assert_eq!(view.rig.focus, Vec3::new(37.52, 0., -24.21));
}
