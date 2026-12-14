//! Compare with the pre-port native rehearsal, using the same recording,
//! player scales, goal reactions and 40 ms steps as the desktop review.
//! Both rehearsals run the motion passes in the prescribed order.
use super::*;
use crate::app::config::ViewerConfig;
use crate::render::{Squad, View};
use serde::Deserialize;
use std::env::var;
use std::fs::read_to_string;
use std::path::Path;

#[derive(Deserialize)]
struct Trace {
    time: f64,
    step: f64,
    playing: bool,
    camera: [f32; 16],
    fov: f32,
    roots: HashMap<u32, [f32; 16]>,
    joints: HashMap<String, [f32; 16]>,
}

fn error(a: [f32; 16], b: [f32; 16]) -> f32 {
    a.into_iter()
        .zip(b)
        .map(|(x, y)| {
            assert!(x.is_finite() && y.is_finite());
            (x - y).abs()
        })
        .fold(0., f32::max)
}

fn compare(dir: &Path, config: &ViewerConfig, case: &str) -> f32 {
    let path = dir.join(format!("ordered-{case}.json"));
    let frames: Vec<Trace> = from_str(&read_to_string(path).unwrap()).unwrap();
    let mut squad = Squad::new(
        config
            .players
            .iter()
            .map(|p| (p.id, p.is_goalkeeper(), p.is_home)),
    );
    for slot in &mut squad.players {
        slot.dress();
    }
    let mut replay = Recording::new(Playback::new(config.match_time_ms));
    let meta = read_to_string(dir.join("../fixtures/large/metadata.json")).unwrap();
    replay.metadata(from_str(&meta).unwrap());
    let index = replay.loader.chunk_index(frames[0].time);
    replay.loader.in_flight.insert(index);
    let data = read_to_string(dir.join(format!("{index}.json"))).unwrap();
    replay.receive(Delivery::Chunk(index, from_str(&data).unwrap()));
    replay.loader.read_on(&mut replay.tracks, || false);
    let mut view = View::new(config);
    let mut camera_peak = 0f32;
    let mut peak = 0f32;
    let mut count = 0;
    let mut worst = String::new();
    for (i, frame) in frames.iter().enumerate() {
        replay.playback.seeked = i == 0;
        replay.playback.playing = frame.playing;
        replay.playback.time_ms = frame.time;
        replay.playback.advanced_ms = frame.step;
        squad.follow(&mut replay);
        squad.animate(&replay, Some(config));
        squad.pre_roll(&mut replay, Some(config), false);
        squad.pose(&replay.playback);
        view.frame(0.04, &replay, &squad);
        let camera = error(view.pose.to_matrix().to_cols_array(), frame.camera);
        camera_peak = camera_peak.max(camera).max((view.fov - frame.fov).abs());
        let mut roots = 0;
        let mut joints = 0;
        for slot in squad.players.iter().filter(|s| s.shown) {
            let id = slot.actor.id;
            let root = error(
                slot.root.to_matrix().to_cols_array(),
                *frame
                    .roots
                    .get(&id)
                    .unwrap_or_else(|| panic!("{case} {i} missing {id}")),
            );
            roots += 1;
            if root > peak {
                peak = root;
                worst = format!("{i} root {id}");
            }
            for bone in &slot.rig.as_ref().unwrap().bones {
                let key = format!("{id}:{:?}:{}", bone.limb(), bone.side());
                let delta = error(bone.world.to_cols_array(), frame.joints[&key]);
                if delta > peak {
                    peak = delta;
                    worst = format!("{i} {key}");
                }
                joints += 1;
            }
        }
        assert_eq!(roots, frame.roots.len(), "{case} frame {i}");
        assert_eq!(joints, frame.joints.len(), "{case} frame {i}");
        count += joints;
        replay.playback.end_frame();
    }
    println!("{case} {count} joints, peak {peak} {worst}, camera peak {camera_peak}");
    peak.max(camera_peak)
}

#[derive(Deserialize)]
struct LineupFrame {
    camera: [f32; 16],
    fov: f32,
}

fn lineup(dir: &Path, mut config: ViewerConfig) {
    let frames: Vec<LineupFrame> =
        from_str(&read_to_string(dir.join("lineup.json")).unwrap()).unwrap();
    config.lineup = true;
    let mut view = View::new(&config);
    let mut replay = Recording::new(Playback::new(config.match_time_ms));
    replay.loader.ready = true;
    let mut squad = Squad::new(
        config
            .players
            .iter()
            .map(|p| (p.id, p.is_goalkeeper(), p.is_home)),
    );
    for p in &mut squad.players {
        p.dress();
    }
    view.hold(0., &mut replay, true, &squad);
    replay.playback.end_frame();
    for _ in 0..60 {
        view.hold(0.2, &mut replay, true, &squad);
    }
    let mut peak = 0f32;
    for (i, frame) in frames.iter().enumerate() {
        let dt = if i == 0 { 0. } else { 0.04 };
        view.hold(dt, &mut replay, true, &squad);
        view.lineup(&mut squad);
        assert_eq!(squad.players.iter().filter(|p| p.shown).count(), 22);
        view.frame(dt, &replay, &squad);
        peak = peak
            .max(error(view.pose.to_matrix().to_cols_array(), frame.camera))
            .max((view.fov - frame.fov).abs());
    }
    println!("lineup {} frames, camera peak {peak}", frames.len());
    assert!(peak < 0.0001);
}

#[test]
#[ignore = "requires uncompressed desktop review fixtures in MATCH_POSE_DIR"]
fn reference_poses() {
    let path = var("MATCH_POSE_DIR").unwrap();
    let dir = Path::new(&path);
    let config = read_to_string(dir.join("../fixtures/large/config.json")).unwrap();
    let config = from_str(&config).unwrap();
    let peaks = ["goal", "substitution", "changeover"].map(|case| compare(dir, &config, case));
    assert!(peaks.into_iter().all(|n| n < 0.0001));
    lineup(dir, config);
}
