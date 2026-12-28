use super::*;
use crate::app::config::SubstitutionInfo;
use crate::players::aftermath::Aftermath;
use crate::players::body::{Gait, Limb};
use crate::recording::playback::Playback;
use crate::scene::field::Field;
use glam::Quat;
use std::f32::consts::FRAC_PI_2;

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
        assert_eq!(view.player_at(at, &squad), Some(13));
        assert!(!view.subject.locked());
        view.pick(at, &squad);
        assert_eq!(view.subject.id(), Some(13));
        squad.players[1].shown = false;
        assert_eq!(view.player_at(at, &squad), Some(12));
        assert_eq!(view.subject.id(), Some(13));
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
fn tv_camera_tracks_both_wings_from_the_same_sideline_with_a_fixed_lens() {
    let mut view = View::default();
    let mut squad = Squad::default();
    squad.ball.on_pitch = true;
    for (x, slide) in [
        (-Field::HALF_LENGTH, -36.75),
        (20., 16.),
        (Field::HALF_LENGTH, 36.75),
    ] {
        for z in [-Field::HALF_WIDTH, Field::HALF_WIDTH] {
            squad.ball.position = Vec3::new(x, 0., z);
            view.follow(0., true, &squad);
            let eye = Vec3::new(slide, 18., -Field::HALF_WIDTH - 48.);
            let aim = Vec3::new(x, 0., z * 0.3 - 1.);
            assert!(view.eye().distance(eye) < 1e-4);
            assert!(view.forward().distance((aim - eye).normalize()) < 1e-5);
            assert_eq!(view.fov, 0.265);

            let grounded = view.clip;
            squad.ball.position.y = 15.;
            view.follow(1. / 30., false, &squad);
            assert_eq!(view.clip, grounded);
        }
    }
}

#[test]
fn a_lofted_switch_of_play_keeps_the_tv_camera_in_the_stand_on_every_frame() {
    let mut replay = Recording::new(Playback::new(10_000.));
    replay.playback.playing = true;
    let mut squad = Squad::default();
    squad.ball.on_pitch = true;
    let mut view = View::default();
    view.resize(Vec2::new(1600., 900.), 1600, 900);
    for frame in 0..=90 {
        let t = frame as f32 / 90.;
        replay.playback.time_ms = f64::from(frame) * 1000. / 30.;
        replay.playback.seeked = frame == 0;
        squad.ball.position = Vec3::new(40. * t - 20., 60. * t * (1. - t), 60. * t - 30.);
        view.frame(1. / 30., &replay, &squad);

        assert!((view.eye().y - 18.).abs() < 1e-4);
        assert!((view.eye().z + Field::HALF_WIDTH + 48.).abs() < 1e-4);
        assert_eq!(view.fov, 0.265);
        assert!(!view.flight.airborne());
    }
    assert!(
        view.eye().x > 0.,
        "the camera should follow play past halfway"
    );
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

#[test]
fn first_person_uses_the_animated_head_and_one_lens_for_picking_and_zoom() {
    let mut view = View::default();
    let mut squad = Squad::new([(10, false, true), (20, true, false)]);
    let replay = Recording::new(Playback::new(10000.));
    let mut gait = Gait::resting();
    gait.look = 0.6;
    for player in &mut squad.players {
        player.shown = true;
        player.dress();
        player.pose();
    }
    let rig = squad.players[0].rig.as_mut().unwrap();
    rig.place(Mat4::from_translation(Vec3::NEG_Z * 3.), &gait);
    let (eye, gaze) = rig.gaze().unwrap();
    squad.players[1].root.translation = Vec3::new(gaze.x, 0., gaze.z) * 7. - Vec3::Z * 3.;
    view.first_person(10, &squad);
    view.frame(0.04, &replay, &squad);
    assert!(view.eye().distance(eye) < 1e-5);
    assert!(view.forward().dot(gaze) > 0.99999);
    assert_eq!(view.fov, 65_f32.to_radians());
    assert!(view.project(eye + gaze * 0.1).is_some());
    assert!(view.project(eye + gaze * 0.05).is_none());
    for (w, h, scale) in [(1280, 720, 1), (420, 810, 3)] {
        let size = Vec2::new(w as f32, h as f32);
        view.resize(size, w * scale, h * scale);
        for (ticks, factor) in [(200., 3_f32), (-200., 0.45)] {
            view.wheel(ticks, false);
            view.frame(0.04, &replay, &squad);
            assert_eq!(view.fov, 65_f32.to_radians() / factor.sqrt());
            assert_eq!(view.eye(), eye);
            assert!(view.project(eye + gaze * 5.).unwrap().distance(size * 0.5) < 0.01);
            let at = view
                .project(squad.players[1].root.translation + Vec3::Y)
                .unwrap();
            assert_eq!(view.player_at(at, &squad), Some(20));
        }
    }
    view.reset();
    view.frame(0.04, &replay, &squad);
    assert_eq!(view.fov, TvCamera::FOV);
    assert!(view.project(view.eye() + view.forward() * 0.1).is_none());
}

#[test]
fn keeper_roll_and_vertical_gaze_keep_a_level_horizon_above_the_pitch() {
    let mut view = View::default();
    let mut squad = Squad::new([(10, true, true)]);
    let player = &mut squad.players[0];
    player.shown = true;
    player.dress();
    view.first_person(10, &squad);
    view.follow(0., false, &squad);
    assert!(!view.subject.locked());
    let broadcast = view.pose;
    assert!(broadcast.translation.distance(View::default().eye()) < 1e-4);
    squad.players[0].pose();
    view.first_person(10, &squad);
    for pitch in [0., 0.3, FRAC_PI_2, -FRAC_PI_2] {
        let rig = squad.players[0].rig.as_mut().unwrap();
        let head = rig
            .bones
            .iter_mut()
            .find(|bone| bone.limb() == Limb::Head)
            .unwrap();
        head.world = Mat4::from_rotation_translation(
            Quat::from_rotation_x(pitch) * Quat::from_rotation_z(FRAC_PI_2),
            Vec3::new(17., -0.02, 10.),
        );
        view.follow(0., false, &squad);
        assert!(view.clip.is_finite() && view.eye().y > 0.);
        assert!((view.pose.rotation * Vec3::X).y.abs() < 1e-5);
        assert!((view.pose.rotation * Vec3::Y).y > 0.);
        assert_eq!(view.subject.first_person(), Some(10));
    }
    squad.players[0].rig = None;
    view.follow(0., false, &squad);
    assert!(!view.subject.locked());
    assert_eq!(view.pose, broadcast);
}

#[test]
fn selected_eyes_skip_the_lineup_and_keep_priority_over_both_automatic_shots() {
    let mut config = ViewerConfig::of_players(vec![]);
    config.substitutions.push(SubstitutionInfo {
        player_in_id: 2,
        player_out_id: 12,
        time: 5000.,
        break_ms: 9000,
    });
    let mut view = View::new(&config);
    view.lineup = Lineup::walking_out();
    let mut squad = Squad::new((1..=11).map(|id| (id, false, true)));
    for slot in &mut squad.players {
        slot.shown = true;
        slot.dress();
        slot.pose();
    }
    let mut replay = Recording::new(Playback::new(30000.));
    view.first_person(1, &squad);
    view.hold(0.04, &mut replay, true, &squad);
    assert!(!view.lineup.on());
    replay.playback.seek_to(0.2);
    squad.aftermath = Aftermath::goal(true, 5000.);
    squad.animate(&replay, None);
    squad.pose(&replay.playback);
    let mut automatic = View::new(&config);
    automatic.frame(2., &replay, &squad);
    assert!(automatic.goal.grip() > 0.);
    assert_ne!(automatic.changeover.magnification(), 1.);
    view.frame(2., &replay, &squad);
    assert_eq!(view.goal.grip(), 0.);
    assert_eq!(view.changeover.magnification(), 1.);
    assert_eq!(
        view.eye(),
        squad.players[0].rig.as_ref().unwrap().gaze().unwrap().0
    );
    assert_eq!(view.fov, 65_f32.to_radians());
}

#[test]
fn first_person_holds_between_samples_and_cuts_to_the_same_roster_id() {
    let mut view = View::default();
    let mut squad = Squad::new([(10, false, true), (20, true, true)]);
    for slot in &mut squad.players {
        slot.shown = true;
        slot.dress();
        slot.pose();
    }
    let mut replay = Recording::new(Playback::new(30000.));
    view.first_person(10, &squad);
    view.frame(0.04, &replay, &squad);
    let opening = view.clip;
    for playing in [false, true] {
        replay.playback.playing = playing;
        replay.playback.advance(&replay.loader, &replay.spans, 0.1);
        assert_eq!(replay.playback.time_ms, 0.);
        view.frame(0.1, &replay, &squad);
        assert_eq!(view.clip, opening);
    }
    for (time, cut, x) in [(0.4, false, 36.), (0.9, true, -40.)] {
        replay.playback.seek_to(time);
        replay.playback.cut = cut;
        squad.players[0].root.translation.x = x;
        squad.pose(&replay.playback);
        view.frame(0.04, &replay, &squad);
        assert!((view.eye().x - x).abs() < 0.2);
        assert_eq!(view.dip, f32::from(cut));
        replay.playback.end_frame();
    }
    let still = view.clip;
    replay.playback.seek_to(1.);
    replay.playback.playing = false;
    view.frame(1., &replay, &squad);
    assert_eq!(view.dip, 0.);
    assert_eq!(view.clip, still);
    replay.playback.end_frame();
    for seeked in [false, true] {
        view.first_person(10, &squad);
        replay.playback.seeked = seeked;
        squad.players[0].shown = false;
        view.frame(0.04, &replay, &squad);
        assert!(!view.subject.locked() && view.ring.is_none());
        assert_eq!(view.fov, TvCamera::FOV);
        squad.players[0].shown = true;
        view.frame(0.04, &replay, &squad);
        assert!(!view.subject.locked());
    }
}
