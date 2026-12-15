use super::*;
use crate::recording::replay::ChunkPayload;
use glam::Mat4;
use serde_json::{Value, from_str, to_string};

const JUMP: &str = include_str!("../../../recording/fixtures/overhead.json");
const PUNCH: &str = include_str!("../../../recording/fixtures/punch.json");
const SHOT: &str = include_str!("../../../recording/fixtures/shot.json");
const LOW: &str = include_str!("../../../recording/fixtures/scoop.json");
const MISS: &str = include_str!("../../../recording/fixtures/miss.json");
const RUN: &str = include_str!("../../../recording/fixtures/retreat.json");

fn game(source: &str, legacy: bool) -> Rehearsal {
    let mut tracks = ReplayTracks::default();
    let mut chunk: ChunkPayload = from_str(source).unwrap();
    if legacy {
        chunk.keeper = None;
    }
    let start = chunk.ball.first().unwrap().t as f64;
    let end = chunk.ball.last().unwrap().t as f64;
    for (id, track) in tracks.absorb(chunk) {
        tracks.absorb_player(id, &track);
    }
    let mut r = Rehearsal::from_tracks(
        tracks,
        start,
        end,
        if legacy { &[200] } else { &[] },
        &HashMap::new(),
    );
    r.dress(Grain::FULL);
    r
}

fn impact(source: &str) -> f64 {
    let doc: Value = from_str(source).unwrap();
    doc["keeperMotion"]["players"]["200"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["contact"].is_object())
        .unwrap()["t"]
        .as_f64()
        .unwrap()
}

fn gaps(game: &Rehearsal) -> Vec<f32> {
    let slot = &game.squad.players[0];
    let actor = &slot.actor;
    let target = actor.pose.gloves.unwrap();
    let rig = slot.rig.as_ref().unwrap();
    let ball = game.ball().unwrap();
    let mut gaps = Vec::new();
    for bone in &rig.bones {
        match bone.limb() {
            Limb::Elbow => {
                assert!((bone.translation.length() - Physique::UPPER_ARM).abs() < 0.0001)
            }
            Limb::Wrist => {
                assert!(
                    (bone.translation.length() - Physique::FOREARM - Physique::WRIST_DROP).abs()
                        < 0.0001
                );
                if target.hand * bone.side() >= 0. {
                    let hand = bone.world.transform_point3(Vec3::NEG_Y * target.length);
                    gaps.push((hand.distance(ball) - Actors::BALL_RADIUS).abs());
                }
            }
            _ => {}
        }
    }
    assert_eq!(gaps.len(), if target.hand == 0. { 2 } else { 1 });
    gaps
}

#[test]
fn the_drawn_wrist_hits_the_recorded_surface() {
    let mut worst = 0_f32;
    for (source, kind) in [
        (JUMP, "catch"),
        (PUNCH, "punch"),
        (SHOT, "spill"),
        (LOW, "scoop"),
        (RUN, "turn"),
    ] {
        let mut r = game(source, false);
        let at = impact(source);
        r.seek(at);
        let gaps = gaps(&r);
        println!(
            "{kind} {at}: {gaps:?}, centre in body {:?}",
            r.squad.players[0].actor.pose.gloves.unwrap().centre
        );
        worst = worst.max(gaps.into_iter().fold(0., f32::max));
    }
    assert!(worst <= 0.05, "glove gap {worst}");
}

#[test]
fn a_new_keeper_gets_his_own_rig_and_a_miss_is_never_a_hold() {
    let mut doc: Value = from_str(MISS).unwrap();
    let rows = doc["keeperMotion"]["players"]["200"]
        .as_array_mut()
        .unwrap();
    rows[0]["active"] = false.into();
    let mut r = game(&to_string(&doc).unwrap(), false);
    r.seek(r.start);
    assert!(!r.squad.players[0].rig.as_ref().unwrap().keeper());
    r.seek(impact(MISS));
    assert!(r.squad.players[0].rig.as_ref().unwrap().keeper());
    assert_eq!(r.squad.ball.held_by, None);
    assert!(r.squad.players[0].actor.pose.gloves.is_none());
    r.seek(r.start);
    assert!(r.squad.players[0].actor.dive < 0.01);
    let mut legacy = game(MISS, true);
    legacy.seek(impact(MISS));
    assert!(legacy.squad.players[0].actor.is_goalkeeper);
    assert!(legacy.squad.players[0].actor.pose.gloves.is_none());
}

fn mirror(source: &str) -> String {
    fn reflect(point: &mut Value, index: usize) {
        point[index] = (840. - point[index].as_f64().unwrap()).into();
    }
    fn angle(v: &mut Value) {
        let yaw = v.as_i64().unwrap();
        *v = (if yaw < 0 { -3142 - yaw } else { 3142 - yaw }).into();
    }
    let mut doc: Value = from_str(source).unwrap();
    for row in doc["ball"].as_array_mut().unwrap() {
        reflect(row, 1);
    }
    for row in doc["players"]["200"].as_array_mut().unwrap() {
        reflect(row, 1);
    }
    for row in doc["keeperMotion"]["players"]["200"]
        .as_array_mut()
        .unwrap()
    {
        angle(&mut row["yaw"]);
        row["support"] = (-row["support"].as_i64().unwrap()).into();
        if row["action"].is_object() {
            let a = &mut row["action"];
            reflect(&mut a["target"], 0);
            angle(&mut a["axis"]);
            a["side"] = (-a["side"].as_i64().unwrap()).into();
        }
        if row["contact"]["centre"].is_array() {
            reflect(&mut row["contact"]["centre"], 0);
        }
    }
    to_string(&doc).unwrap()
}

fn bone(r: &Rehearsal, limb: Limb, side: f32) -> Mat4 {
    r.squad.players[0]
        .rig
        .as_ref()
        .unwrap()
        .bones
        .iter()
        .find(|b| b.limb() == limb && b.side() == side)
        .unwrap()
        .world
}

fn soles(r: &Rehearsal) -> [Vec3; 2] {
    [-1., 1.].map(|s| bone(r, Limb::Ankle, s).transform_point3(Vec3::NEG_Y * Physique::SOLE))
}

#[test]
fn the_approach_and_recovery_keep_the_chest_over_supported_steps() {
    for (name, original) in [
        ("run", RUN),
        ("low", LOW),
        ("jump", JUMP),
        ("punch", PUNCH),
        ("shot", SHOT),
    ] {
        for source in [original, &mirror(original)] {
            let mut r = game(source, false);
            r.seek(r.start);
            let mut min_dot = 1_f32;
            let mut moving = 0;
            let mut supported = 0;
            let mut gap = 0_f32;
            let mut at = 0.;
            let mut low = 1_f32;
            let mut high = 0_f32;
            let mut head = bone(&r, Limb::Head, 0.).transform_point3(Vec3::ZERO);
            let mut jump = 0_f32;
            let mut when = 0.;
            while r.now() + Rehearsal::FRAME_MS < r.until {
                r.tick();
                let actor = &r.squad.players[0].actor;
                let frame = actor.recorded.unwrap();
                let foot = soles(&r);
                let floor = foot[0].y.min(foot[1].y);
                low = low.min(floor);
                if actor.height > 0.08 && frame.action.is_some() {
                    high = high.max(floor);
                }
                let torso = bone(&r, Limb::Torso, 0.).transform_vector3(Vec3::Z);
                let front = Vec2::new(torso.x, torso.z).normalize_or_zero();
                let travel = Vec2::new(actor.travel.x, actor.travel.z);
                if frame.intent == Intent::Approach
                    && travel.length() > 2.
                    && frame.action.is_none()
                {
                    min_dot = min_dot.min(front.dot(travel.normalize()));
                    moving += 1;
                    if floor < 0.06 {
                        supported += 1;
                    }
                }
                let current = bone(&r, Limb::Head, 0.).transform_point3(Vec3::ZERO);
                if head.distance(current) > jump {
                    jump = head.distance(current);
                    when = r.now();
                }
                head = current;
                if frame.held.is_some() {
                    assert_eq!(r.squad.ball.held_by, Some(200));
                    for g in gaps(&r) {
                        if g > gap {
                            gap = g;
                            at = r.now();
                        }
                    }
                }
            }
            if name == "shot" {
                assert!(r.squad.players[0].actor.dive < 0.01 && r.squad.ball.held_by == Some(200));
            } else {
                assert!(moving > 0 && min_dot > 0. && supported > 0);
            }
            assert!(
                low > -0.003 && gap <= 0.05,
                "{name}: low {low}, gap {gap} at {at}"
            );
            assert!(
                jump < if name == "shot" { 0.30 } else { 0.20 },
                "{name} discontinuity at {when}: {jump}"
            );
            if matches!(name, "shot" | "punch" | "jump") {
                assert!(high > 0.15);
            }
            println!(
                "{name}: chest dot {min_dot:.3}, supported {supported}/{moving}, sole {low:.3}..{high:.3}, head step {jump:.3} at {when:.1}, gap {gap:.4} at {at:.1}"
            );
        }
    }
}

#[test]
fn parries_and_tips_reach_the_ball_on_either_side_without_a_hold() {
    for result in ["Parry", "Tip", "Block"] {
        let variant = SHOT.replace("Spill", result);
        for source in [&variant, &mirror(&variant)] {
            let mut r = game(source, false);
            r.seek(impact(source));
            assert_eq!(r.squad.ball.held_by, None);
            if result == "Block" {
                assert!(r.squad.players[0].actor.pose.gloves.is_none());
            } else {
                assert!(gaps(&r).iter().all(|g| *g <= 0.05));
            }
        }
    }
}

#[test]
fn the_release_follows_the_confirmed_hold_once() {
    for (event, kind) in [("Throw", Strike::Throw), ("Drop", Strike::Boot)] {
        let mut doc: Value = from_str(LOW).unwrap();
        let t = 271_800.;
        let mut cue = doc["keeperMotion"]["players"]["200"]
            .as_array_mut()
            .unwrap()
            .pop()
            .unwrap();
        cue.as_object_mut().unwrap().remove("held");
        let p = doc["ball"]
            .as_array()
            .unwrap()
            .iter()
            .rev()
            .find(|r| r[0].as_f64().unwrap() <= t)
            .unwrap();
        cue["t"] = (t as u32).into();
        cue["contact"] = serde_json::json!({"result":event, "centre":[p[1],p[2],p[3]]});
        doc["keeperMotion"]["players"]["200"]
            .as_array_mut()
            .unwrap()
            .push(cue);
        let mut r = game(&to_string(&doc).unwrap(), false);
        for dt in [-200., -50., -1., 0., 1., 100., 250.] {
            r.seek(t + dt);
            assert_eq!(r.squad.ball.held_by, (dt < 0.).then_some(200));
            let actor = &r.squad.players[0].actor;
            if dt.abs() < 150. {
                assert_eq!(actor.kick.map(|k| k.kind), Some(kind));
            }
            if dt <= 0. {
                assert!(
                    gaps(&r).iter().all(|g| *g < 0.05),
                    "{event} {dt}: {:?}",
                    gaps(&r)
                );
            }
            if dt > 170. {
                assert!(actor.pose.gloves.is_none());
            }
        }
    }
}

#[test]
fn a_back_pass_or_goal_kick_cannot_create_possession() {
    for intent in ["Set", "Backing"] {
        let mut doc: Value = from_str(LOW).unwrap();
        for row in doc["keeperMotion"]["players"]["200"]
            .as_array_mut()
            .unwrap()
        {
            row["intent"] = intent.into();
            row.as_object_mut().unwrap().remove("held");
            row.as_object_mut().unwrap().remove("contact");
        }
        let mut r = game(&to_string(&doc).unwrap(), false);
        r.seek(271300.);
        for _ in 0..36 {
            r.tick();
            assert!(r.squad.ball.held_by.is_none());
            assert!(r.squad.players[0].actor.pose.gloves.is_none());
        }
    }
}

#[test]
fn a_goal_during_the_dive_cannot_redirect_the_body_or_steal_the_support_arm() {
    for source in [SHOT, &mirror(SHOT)] {
        let mut r = game(source, false);
        r.seek(270800.);
        let axis = r.squad.players[0].actor.flight;
        let mut reacted = false;
        while r.now() < 272500. {
            if r.now() >= 270930. {
                r.squad.aftermath = Aftermath::goal(false, r.now() - 270930.);
            }
            r.tick();
            let a = &r.squad.players[0].actor;
            let g = a.pose;
            assert_eq!(
                g.hands_to_head + g.pointing.abs() + g.urging + g.hands_on_hips,
                0.
            );
            assert!(g.despair <= 0.31);
            if a.recorded.unwrap().action.is_some() {
                assert!(axis.dot(a.flight) > 0.99);
            }
            reacted |= g.despair > 0.05;
        }
        assert!(reacted && r.squad.players[0].actor.dive < 0.01);
    }
}

#[test]
fn support_push_extension_impact_and_recovery_follow_the_action() {
    for source in [
        JUMP,
        PUNCH,
        SHOT,
        &mirror(SHOT),
        &SHOT.replace("Dive", "Smother"),
    ] {
        let mut r = game(source, false);
        r.seek(impact(source));
        let action = r.squad.players[0].actor.recorded.unwrap().action.unwrap();
        let axis = r.squad.players[0].actor.flight;
        assert!(r.squad.players[0].actor.stretch > 0.95);
        r.seek(f64::from(action.push) - 5.);
        let a = &r.squad.players[0].actor;
        assert!(a.loading() > 0. && a.stretch < 0.01);
        assert!(
            soles(&r).iter().any(|p| p.y < 0.065),
            "{action:?} height {}, soles {:?}",
            a.height,
            soles(&r)
        );
        r.seek(f64::from(action.push) + 1.);
        let a = &r.squad.players[0].actor;
        assert!(a.push > 0.9 && a.stretch < 0.01);
        let mut thud = 0_f32;
        let mut last = None;
        while r.now() + Rehearsal::FRAME_MS < r.until {
            r.tick();
            let actor = &r.squad.players[0].actor;
            let Some(action) = actor.recorded.unwrap().action else {
                break;
            };
            assert!(actor.flight.dot(axis) > 0.99);
            if let Some(land) = action.land {
                assert!(r.now() >= f64::from(land));
                thud = thud.max(actor.thud);
                last = action.end;
            }
        }
        assert!(thud > 0.12 && r.now() >= f64::from(last.unwrap()));
        assert!(r.squad.players[0].actor.dive < 0.01);
    }
}

struct Picture {
    speed: f32,
    heading: f32,
    phase: f32,
    joints: Vec<Quat>,
    time: f64,
    action: Option<(Kind, i8, bool, Option<u32>)>,
    held: Option<u32>,
    contact: Option<(u32, Outcome)>,
}

fn cadence(source: &str, fps: f64, speed: f32) -> Vec<Picture> {
    let mut r = game(source, false);
    r.at_fps(fps);
    r.at_speed(speed);
    let at = impact(source);
    // Compare at 15 Hz. Offset by a microsecond to keep a shared boundary
    // on the same side of rounding at all twelve frame intervals.
    let start = r.start + 0.001;
    r.seek(start);
    let mut pictures = Vec::new();
    for index in 1.. {
        let target = start + index as f64 * 1000. / 15.;
        if target > r.until {
            break;
        }
        while r.now() < target - 1e-6 {
            r.tick();
            let a = &r.squad.players[0].actor;
            let f = a.recorded.unwrap();
            if let Some(action) = f.action {
                assert_eq!(action.launched, r.now() >= f64::from(action.push));
                if let Some(t) = action.land {
                    assert!(r.now() >= f64::from(t));
                }
            }
            if matches!(source, JUMP | LOW | RUN) {
                assert_eq!(f.held.is_some(), r.now() >= at);
            }
        }
        let slot = &r.squad.players[0];
        let a = &slot.actor;
        let f = a.recorded.unwrap();
        let joints = slot
            .rig
            .as_ref()
            .unwrap()
            .bones
            .iter()
            .filter(|b| {
                matches!(
                    b.limb(),
                    Limb::Pelvis | Limb::Torso | Limb::Hip | Limb::Knee
                )
            })
            .map(|b| b.rotation)
            .collect();
        pictures.push(Picture {
            speed: a.speed,
            heading: a.heading,
            phase: a.phase,
            joints,
            time: r.now(),
            action: f.action.map(|a| (a.kind, a.side, a.launched, a.land)),
            held: f.held,
            contact: f.contact.map(|(t, c)| (t, c.result)),
        });
    }
    r.seek(at);
    if source != MISS {
        assert!(gaps(&r).iter().all(|g| *g <= 0.05));
    }
    let paused = r.joint_rotations();
    r.hold();
    assert_eq!(paused, r.joint_rotations());
    pictures
}

#[test]
fn the_same_action_is_drawn_at_all_playback_rates() {
    let mut all = [0_f32; 4];
    for (name, source) in [
        ("jump", JUMP),
        ("low", LOW),
        ("run", RUN),
        ("shot", SHOT),
        ("miss", MISS),
        ("punch", PUNCH),
    ] {
        let reference = cadence(source, 60., 1.);
        let mut worst = [0_f32; 4];
        let mut where_at = (0., 0., 0., 0);
        for fps in [30., 60., 120.] {
            for speed in [0.25, 0.5, 1., 2.] {
                let actual = cadence(source, fps, speed);
                assert_eq!(reference.len(), actual.len());
                for (a, b) in reference.iter().zip(actual) {
                    assert_eq!((a.action, a.held, a.contact), (b.action, b.held, b.contact));
                    let degrees = |x: f32| ((x + PI).rem_euclid(TAU) - PI).abs().to_degrees();
                    worst[0] = worst[0].max((a.speed - b.speed).abs());
                    worst[1] = worst[1].max(degrees(a.heading - b.heading));
                    worst[2] = worst[2].max(degrees(a.phase - b.phase));
                    for (i, (x, y)) in a.joints.iter().zip(&b.joints).enumerate() {
                        let angle = x.angle_between(*y).to_degrees();
                        if angle > worst[3] {
                            worst[3] = angle;
                            where_at = (fps, speed, a.time, i);
                        }
                    }
                }
            }
        }
        println!("{name}: speed, heading, stride, joint {worst:.3?} at {where_at:?}");
        for (m, w) in all.iter_mut().zip(worst) {
            *m = m.max(w);
        }
    }
    assert!(all[0] <= 0.2 && all[1] <= 5. && all[3] <= 10., "{all:?}");
}

#[test]
fn the_set_keeper_shuffles_and_backs_up_with_the_play_in_view() {
    for (intent, step) in [("Retreat", [1., 0.]), ("Set", [0., 1.])] {
        let mut doc: Value = from_str(LOW).unwrap();
        let mut path = Vec::new();
        let mut cues = Vec::new();
        let mut ball = Vec::new();
        for i in 0..=50 {
            let at = 1000 + i * 30;
            let travel = i as f64 * 0.36;
            path.push(serde_json::json!([
                at,
                770. + step[0] * travel,
                272. + step[1] * travel
            ]));
            cues.push(serde_json::json!({"t":at,"yaw":3142,"active":true,"intent":intent,"order":1,"support":1}));
            ball.push(serde_json::json!([at, 730., 272.]));
        }
        doc["ball"] = ball.into();
        doc["players"]["200"] = path.into();
        doc["keeperMotion"]["players"]["200"] = cues.into();
        let mut r = game(&to_string(&doc).unwrap(), false);
        r.seek(1580.);
        let mut support = 0;
        for _ in 0..48 {
            r.tick();
            let chest = bone(&r, Limb::Torso, 0.).transform_vector3(Vec3::Z);
            let a = &r.squad.players[0].actor;
            assert!(chest.x < -0.75);
            if intent == "Retreat" {
                assert!(
                    a.underfoot.y < -0.7,
                    "at {} speed {} course {:?}, underfoot {:?}",
                    r.now(),
                    a.speed,
                    a.course,
                    a.underfoot
                );
            } else {
                assert!(
                    a.underfoot.x.abs() > 0.7,
                    "at {} speed {} course {:?}, underfoot {:?}",
                    r.now(),
                    a.speed,
                    a.course,
                    a.underfoot
                );
            }
            support += usize::from(soles(&r).iter().any(|s| s.y < 0.045));
        }
        assert!(support > 32, "{intent}: {support} frames on turf");
    }
}

#[test]
fn a_standing_stop_stays_on_its_feet() {
    let mut doc: Value = from_str(LOW).unwrap();
    let t = impact(LOW) as u32;
    for cue in doc["keeperMotion"]["players"]["200"]
        .as_array_mut()
        .unwrap()
    {
        let at = cue["t"].as_u64().unwrap() as u32;
        if (t - 180..=t + 70).contains(&at) {
            cue["action"] = serde_json::json!({"kind":"Stand","start":t-180,"push":t-180,"meet":t,"axis":3142,"target":[764.9,279.,0.],"side":1,"launched":false});
        }
    }
    let mut r = game(&to_string(&doc).unwrap(), false);
    r.seek(f64::from(t));
    let a = &r.squad.players[0].actor;
    assert_eq!(a.recorded.unwrap().action.unwrap().kind, Kind::Stand);
    assert!(a.dive < 0.01 && a.push < 0.01 && a.air < 0.01);
    assert!(soles(&r).iter().any(|s| s.y < 0.065));
    assert!(gaps(&r).iter().all(|g| *g <= 0.05));
}

#[test]
fn the_kit_scale_preserves_hand_contact() {
    let width = Complexion::build(200);
    for source in [LOW, RUN, JUMP, SHOT, PUNCH] {
        let mut r = game(source, false);
        r.squad.players[0].root.scale = Vec3::new(width, Complexion::height(200), width);
        let at = impact(source);
        r.seek(at);
        assert!(
            gaps(&r).iter().all(|g| *g < 0.05),
            "{at} scale {} gap {:?}",
            r.squad.players[0].root.scale,
            gaps(&r)
        );
    }
}

#[test]
#[ignore = "reads the export_keeper_review scenes from MATCH_KEEPER_REVIEW"]
fn inspect_keeper_recordings() {
    use std::fs::read_to_string;
    let dir = PathBuf::from(var("MATCH_KEEPER_REVIEW").unwrap());
    for name in [
        "Cross",
        "Overhead",
        "Scoop",
        "Shot",
        "Miss",
        "Punch",
        "Retreat",
        "Deflection",
        "Quiet",
        "Full-0",
        "Goals-0",
    ] {
        let text = read_to_string(dir.join(format!("{name}.json"))).unwrap();
        let mut r = game(&text, false);
        let tracks = &mut r.recording.tracks;
        let bytes = tracks.resident_bytes();
        let keepers = take(&mut tracks.keepers);
        let extra = bytes - tracks.resident_bytes();
        tracks.keepers = keepers;
        println!("{name}: resident {bytes} including {extra} keeper bytes");
        if name.ends_with("-0") || extra == 0 {
            continue;
        }
        let idx = r
            .squad
            .players
            .iter()
            .position(|p| p.actor.id == 200)
            .unwrap();
        r.seek(r.start);
        let mut running = 0;
        let mut flight = 0;
        let mut contacts = Vec::new();
        let mut previous = None;
        while r.now() + Rehearsal::FRAME_MS < r.until {
            r.tick();
            let slot = &r.squad.players[idx];
            let a = &slot.actor;
            let f = a.recorded.unwrap();
            if let Some((t, c)) = f.contact
                && t as f64 <= r.now()
                && contacts.last() != Some(&(t, c.result))
            {
                assert!(contacts.iter().all(|(other, _)| *other < t));
                contacts.push((t, c.result));
            }
            if f.intent == Intent::Approach && f.action.is_none() && a.travel.length() > 2. {
                let torso = slot
                    .rig
                    .as_ref()
                    .unwrap()
                    .bones
                    .iter()
                    .find(|b| b.limb() == Limb::Torso)
                    .unwrap();
                let forward = torso.world.transform_vector3(Vec3::Z);
                assert!(
                    a.travel.dot(forward) > 0.,
                    "{name} {} {:?} {forward:?}",
                    r.now(),
                    a.travel
                );
                running += 1;
            }
            if f.action.is_some_and(|s| s.launched && s.land.is_none()) {
                if let Some((old, axis)) = previous {
                    let step: Vec3 = slot.root.translation - old;
                    assert!(step.dot(axis) >= -0.01, "{name} reversed at {}", r.now());
                }
                previous = Some((slot.root.translation, a.flight));
                flight += 1;
            }
        }
        let doc: Value = from_str(&text).unwrap();
        let count = doc["keeperMotion"]["players"]["200"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|v| v["contact"].is_object())
            .count();
        assert_eq!(count, contacts.len(), "{name} {contacts:?}");
        println!("{name}: {running} running frames, {flight} flight frames, {contacts:?}");
    }
}
