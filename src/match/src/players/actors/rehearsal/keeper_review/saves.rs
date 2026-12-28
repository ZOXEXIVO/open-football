//! Save sequences through the same playhead, player rig and drawn ball as a match.
use super::*;
use serde_json::json;

// Fill in the recorder's 30 ms samples. A long gap between moving
// points deliberately plays as a cut in the viewer.
fn samples(keys: &[(u32, f32, f32, f32)]) -> Vec<Value> {
    let mut frames = Vec::new();
    for pair in keys.windows(2) {
        let (start, x, y, z) = pair[0];
        let (end, u, v, w) = pair[1];
        for t in (start..end).step_by(30) {
            let f = (t - start) as f32 / (end - start) as f32;
            let p = Vec3::new(x, y, z).lerp(Vec3::new(u, v, w), f);
            frames.push(json!([t, p.x, p.y, p.z]));
        }
    }
    frames.push(json!(keys.last().unwrap()));
    frames
}

// Shortened from a recorded diving catch. The ball track returns to the
// keeper's centre while he is still lying down, then rises as he stands.
pub(super) fn diving_catch() -> String {
    let motion = json!({"kind":"Dive","start":660,"push":710,"meet":1000,
        "axis":1571,"target":[767.8,279.6,1.29],"side":-1,"launched":false});
    let mut cues = Vec::new();
    for t in [450, 660, 710, 1000, 1280, 2040] {
        let mut row = json!({"t":t,"order":1,"active":true,"yaw":2972,"support":-1,"intent":"Set"});
        if (660..2040).contains(&t) {
            row["action"] = motion.clone();
            row["action"]["launched"] = (t >= 710).into();
        }
        if t >= 1000 {
            row["held"] = 1000.into();
        }
        if t == 1000 {
            row["contact"] = json!({"result":"Catch","centre":[762.9,278.,1.2]});
        }
        if t == 1280 {
            row["intent"] = "Recover".into();
            row["action"]["land"] = 1280.into();
            row["action"]["end"] = 2040.into();
        }
        cues.push(row);
    }
    json!({
        "keeperMotion":{"version":1,"players":{"200":cues}},
        "players":{"200":samples(&[(450,767.8,275.6,0.),(660,767.8,275.7,0.),(710,767.8,275.7,0.03),
            (800,767.8,276.,0.23),(890,767.8,276.3,0.36),(1000,767.8,276.6,0.4),
            (1100,767.8,276.9,0.34),(1190,767.8,277.2,0.2),(1280,767.8,277.5,0.),
            (2040,767.8,277.5,0.),(2220,767.2,277.5,0.)])},
        "ball":samples(&[(450,653.,295.,0.),(710,704.8,286.5,0.91),(890,742.7,280.9,1.19),
            (980,760.9,278.3,1.21),(1000,762.9,278.,1.2),(1010,763.7,278.8,1.),
            (1040,764.7,279.9,0.7),(1190,766.1,281.8,0.52),(1280,766.2,282.1,0.31),
            (1730,766.2,282.2,0.33),(1880,766.7,280.6,0.73),(2040,767.5,278.4,1.15),
            (2220,767.2,277.5,1.15)])
    })
    .to_string()
}

pub(super) fn standing(result: &str, height: f32, across: f32) -> String {
    // At short range the engine commits just 60 ms before the shot arrives.
    let point = [34., 272. - across * 8., height];
    let mut rows = Vec::new();
    let mut ball = Vec::new();
    let mut player = Vec::new();
    for t in (500..=1600).step_by(20) {
        let mut cue = json!({"t":t,"order":1,"active":true,"yaw":0,"support":-1,"intent":"Set"});
        if (940..=1120).contains(&t) {
            cue["action"] = json!({"kind":"Stand","start":940,"push":940,"meet":1000,
                "axis":-800,"target":point,"side":-1,"launched":false});
        }
        if t == 1000 {
            cue["contact"] = json!({"result":result,"centre":point});
        }
        let x = point[0] + (t as f32 - 1000.).abs() * 0.125;
        rows.push(cue);
        ball.push(json!([t, x, point[1], height]));
        player.push(json!([t, 30., 272.]));
    }
    json!({"ball":ball,"players":{"200":player},"keeperMotion":{"version":1,"players":{"200":rows}}}).to_string()
}

pub(super) fn smother() -> String {
    let mut rows = Vec::new();
    let mut ball = Vec::new();
    let mut player = Vec::new();
    for t in (600..=2080).step_by(20) {
        let mut cue =
            json!({"t":t,"order":1,"active":true,"yaw":0,"support":-1,"intent":"Approach"});
        if (900..1800).contains(&t) {
            cue["action"] = json!({"kind":"Smother","start":900,"push":920,"meet":1000,
                "axis":0,"target":[40.,272.,0.11],"side":-1,"launched":t >= 920});
            if t >= 1080 {
                cue["action"]["land"] = 1080.into();
                cue["action"]["end"] = 1800.into();
                cue["intent"] = "Recover".into();
            }
        }
        let phase = ((t as f32 - 920.) / 160.).clamp(0., 1.);
        let x = 30. + 8. * phase;
        if t >= 1000 {
            cue["held"] = 1000.into();
        }
        if t == 1000 {
            cue["contact"] = json!({"result":"Catch","centre":[40.,272.,0.]});
        }
        let bx = 40. + (1000. - t as f32) * 0.04;
        let z = ((t as f32 - 1000.) / 700.).clamp(0., 1.) * 1.15;
        rows.push(cue);
        player.push(json!([t, x, 272., 0.14 * phase * (1. - phase)]));
        ball.push(json!([t, bx.max(x), 272., z]));
    }
    json!({"ball":ball,"players":{"200":player},"keeperMotion":{"version":1,"players":{"200":rows}}}).to_string()
}

#[test]
fn the_keeper_follows_the_ball_through_the_turn_of_his_shoulders() {
    for original in [
        low_dive("Tip"),
        diving_catch(),
        standing("Parry", 1.3, 0.62),
    ] {
        for source in [&original, &mirror(&original)] {
            let mut r = game(source, false);
            r.seek(800.);
            let mut last = joint(&r, Limb::Head, 0.);
            for _ in 0..21 {
                r.tick();
                let neck = joint(&r, Limb::Head, 0.);
                let turn = last.angle_between(neck).to_degrees();
                assert!(turn < 9., "neck turned {turn} degrees at {}", r.now());
                last = neck;
                if (900. ..=1000.1).contains(&r.now()) {
                    let head = bone(&r, Limb::Head, 0.);
                    let to_ball = r.ball().unwrap() - head.transform_point3(Vec3::Y * 0.12);
                    let angle = head
                        .transform_vector3(Vec3::Z)
                        .angle_between(to_ball)
                        .to_degrees();
                    assert!(angle < 42., "looking {angle} degrees away at {}", r.now());
                }
            }
        }
    }
}

#[test]
fn a_bouncing_scoop_stays_in_front_of_the_face_as_the_keeper_straightens() {
    let mut doc: Value = from_str(&standing("Scoop", 0.6, 0.11)).unwrap();
    for row in doc["keeperMotion"]["players"]["200"]
        .as_array_mut()
        .unwrap()
    {
        if row["t"].as_u64().unwrap() >= 1000 {
            row["held"] = 1000.into();
        }
    }
    let clip = doc.to_string();
    for source in [&clip, &mirror(&clip)] {
        let mut r = game(source, false);
        r.seek(1000.);
        for _ in 0..18 {
            let ball = r.ball().unwrap();
            let face = bone(&r, Limb::Head, 0.).transform_point3(Vec3::Y * 0.12);
            let local = bone(&r, Limb::Torso, 0.).inverse().transform_point3(ball);
            assert!(
                local.z > 0.24 && face.distance(ball) > 0.26,
                "at {} ms: {local:?}",
                r.now()
            );
            assert!(gaps(&r).iter().all(|&gap| gap < 0.05));
            r.tick();
        }
    }
}

#[test]
fn the_catch_clears_the_face_and_stays_in_both_gloves_until_upright() {
    for (name, source, frames) in [
        ("cross", JUMP, 32),
        ("pickup", LOW, 35),
        ("turn", RUN, 27),
        ("dive", &diving_catch(), 69),
        ("smother", &smother(), 54),
    ] {
        for clip in [source, &mirror(source)] {
            let at = impact(clip);
            let mut r = game(clip, false);
            r.seek(at);
            let mut last = r.ball().unwrap();
            assert!(last.distance(r.squad.ball.position + Vec3::Y * Actors::BALL_RADIUS) < 0.001);
            for _ in 0..frames {
                let t = r.now() - at;
                let b = r.ball().unwrap();
                let torso = bone(&r, Limb::Torso, 0.);
                let neck = bone(&r, Limb::Head, 0.).transform_point3(Vec3::ZERO);
                let chest = torso.transform_point3(Vec3::Y * 0.41);
                assert_eq!(r.squad.ball.held_by, Some(200));
                let gap = gaps(&r);
                assert!(
                    gap.len() == 2 && gap.iter().all(|&x| x <= 0.05),
                    "{name} {t}: {gap:?}"
                );
                assert!(
                    b.distance(neck) > 0.24 && b.distance(chest) > 0.25,
                    "{name} {t}: neck {} chest {}",
                    b.distance(neck),
                    b.distance(chest)
                );
                assert!(
                    b.distance(last) < 0.225,
                    "{name} {t}: step {}",
                    b.distance(last)
                );
                assert!(b.y >= Actors::BALL_RADIUS - 0.001);
                last = b;
                r.tick();
            }
            assert!(r.squad.players[0].actor.dive < 0.01);
            let b = r.ball().unwrap();
            r.hold();
            assert_eq!(r.ball(), Some(b));
            r.seek(at);
            r.seek(at + 250.);
            assert!(gaps(&r).iter().all(|&x| x <= 0.05));
        }
    }
}

#[test]
fn the_shoulder_and_elbow_do_not_reverse_overhead_or_during_a_pickup() {
    for source in [JUMP, PUNCH, LOW, RUN] {
        let mut r = game(source, false);
        let at = impact(source);
        r.seek(at - 150.);
        let arms = |r: &Rehearsal| {
            [-1., 1.].map(|s| [Limb::Shoulder, Limb::Elbow].map(|limb| joint(r, limb, s)))
        };
        let mut prior = arms(&r);
        for _ in 0..33 {
            r.tick();
            let next = arms(&r);
            for (a, b) in prior.into_iter().flatten().zip(next.into_iter().flatten()) {
                let delta = a.angle_between(b).to_degrees();
                assert!(delta < 45., "{at}, {} ms: {delta} degrees", r.now() - at);
            }
            prior = next;
        }
    }
}

#[test]
fn the_boot_leaves_the_plant_without_snapping_at_takeoff() {
    for source in [JUMP, PUNCH, &diving_catch(), &low_dive("Tip")] {
        let mut r = game(source, false);
        r.seek(impact(source));
        let action = r.squad.players[0].actor.recorded.unwrap().action.unwrap();
        let push = f64::from(action.push);
        r.seek(push - 100.);
        let mut last = soles(&r);
        for _ in 0..10 {
            r.tick();
            let next = soles(&r);
            for (a, b) in last.into_iter().zip(next) {
                let step = a.distance(b);
                assert!(step < 0.25, "push {push}, {} ms: {step} m", r.now() - push);
            }
            last = next;
        }
    }
}

#[test]
fn quick_standing_saves_load_the_near_knee_and_leave_the_ball_free() {
    for result in ["Parry", "Tip"] {
        for (height, across) in [(0.32, 0.72), (1.25, 0.54)] {
            let original = standing(result, height, across);
            for (source, side) in [(&original, 1.), (&mirror(&original), -1.)] {
                let mut r = game(source, false);
                r.seek(920.);
                assert!(r.squad.players[0].actor.recorded.unwrap().action.is_none());
                let prep = r.squad.players[0].actor.pose.gloves.unwrap();
                assert!(prep.blend > 0.5 && prep.hand == side);
                r.seek(1000.);
                assert!(gaps(&r)[0] < 0.05, "{result} {height} {:?}", gaps(&r));
                let knee = |s| joint(&r, Limb::Knee, s).angle_between(Quat::IDENTITY);
                assert!(
                    knee(side) > knee(-side) + 0.1,
                    "{height} {} vs {}",
                    knee(side),
                    knee(-side)
                );
                assert!(soles(&r).iter().any(|p| p.y.abs() < 0.04));
                for _ in 0..20 {
                    let a = &r.squad.players[0].actor;
                    assert!(a.dive == 0. && a.carry == 0.);
                    assert_eq!(r.squad.ball.held_by, None);
                    assert!(
                        r.ball()
                            .unwrap()
                            .distance(r.squad.ball.position + Vec3::Y * Actors::BALL_RADIUS)
                            < 0.001
                    );
                    r.tick();
                }
                assert!(r.squad.players[0].actor.pose.gloves.is_none());
            }
        }
    }
}

#[test]
fn a_smother_stays_low_and_folds_the_legs_before_landing() {
    let source = smother();
    let mut r = game(&source, false);
    r.seek(1000.);
    let p = &r.squad.players[0];
    assert!(p.actor.pose.smother > 0.95 && p.actor.height < 0.04);
    assert!(r.ball().unwrap().y <= Actors::BALL_RADIUS + 0.001);
    r.seek(1060.);
    let knee = joint(&r, Limb::Knee, 1.).angle_between(Quat::IDENTITY);
    let mut lateral = game(SHOT, false);
    lateral.seek(270990.);
    let straight = joint(&lateral, Limb::Knee, -1.).angle_between(Quat::IDENTITY);
    assert!(knee > straight + 0.35, "smother {knee} vs dive {straight}");
}

// A low shot tipped away as the elbow meets the grass.
pub(super) fn low_dive(result: &str) -> String {
    let mut cues = Vec::new();
    for t in [440, 520, 590, 1000, 1760] {
        let mut row = json!({"t":t,"order":1,"active":true,"yaw":103,"support":1,"intent":"Set"});
        if (520..1760).contains(&t) {
            row["action"] = json!({"kind":"Dive","start":520,"push":590,"meet":970,
                "axis":1571,"target":[25.,287.9,0.11],"side":1,"launched":t>=590});
        }
        if t == 1000 {
            row["intent"] = "Recover".into();
            row["action"]["land"] = t.into();
            row["action"]["end"] = 1760.into();
            row["contact"] = json!({"result":result,"centre":[29.,292.3,0.]});
        }
        cues.push(row);
    }
    json!({
        "keeperMotion":{"version":1,"players":{"200":cues}},
        "players":{"200":samples(&[(440,23.7,273.4,0.),(520,25.2,277.1,0.),(590,25.4,277.7,0.02),
            (680,25.4,279.5,0.15),(800,25.4,281.8,0.21),(920,25.4,284.1,0.12),
            (980,25.4,285.3,0.02),(1000,25.4,285.7,0.),(1070,25.4,286.1,0.),(1760,25.4,286.1,0.)])},
        "ball":samples(&[(440,131.3,283.6,0.11),(520,115.1,284.6,0.),(680,85.,287.3,0.),
            (800,63.,289.3,0.),(980,30.7,292.2,0.),(1000,29.,292.3,0.),(1010,26.6,293.9,0.),
            (1070,19.4,298.7,0.),(1160,8.8,305.7,0.),(1250,-1.6,312.6,0.),(1760,-51.,338.,0.)])
    })
    .to_string()
}

#[test]
fn a_low_tip_and_a_parry_balance_differently_without_bouncing_off_the_elbow() {
    for reflected in [false, true] {
        let free_arm = |result| {
            let clip = low_dive(result);
            let mut r = game(&if reflected { mirror(&clip) } else { clip }, false);
            r.seek(1000.);
            let g = r.squad.players[0].actor.pose.gloves.unwrap();
            assert!(gaps(&r)[0] < 0.05);
            let wrist = bone(&r, Limb::Wrist, -g.hand).w_axis.truncate();
            for _ in 0..10 {
                let player = &r.squad.players[0];
                for side in [-1., 1.] {
                    let palm = bone(&r, Limb::Wrist, side).transform_point3(Vec3::NEG_Y * 0.075);
                    assert!(palm.y >= -0.002, "palm below the pitch at {} ms", r.now());
                }
                assert!(
                    player.actor.lift() < 0.14,
                    "{result} {} ms lift {}",
                    r.now(),
                    player.actor.lift()
                );
                assert_eq!(r.squad.ball.held_by, None);
                assert_eq!(r.squad.ball.drawn, Some(r.squad.ball.position));
                r.tick();
            }
            wrist
        };
        assert!(free_arm("Parry").distance(free_arm("Tip")) > 0.15);
    }
}

#[test]
fn an_unreached_shot_still_guides_the_leading_arm() {
    for reflected in [false, true] {
        let wrist = |height| {
            let mut doc: Value = from_str(&low_dive("Tip")).unwrap();
            for row in doc["keeperMotion"]["players"]["200"]
                .as_array_mut()
                .unwrap()
            {
                if row["action"].is_object() {
                    row["action"]["target"][2] = json!(height);
                }
                if row["contact"].is_object() {
                    row["contact"] = json!({"result":"Miss"});
                }
            }
            let clip = doc.to_string();
            let mut r = game(&if reflected { mirror(&clip) } else { clip }, false);
            r.seek(920.);
            assert!(r.squad.players[0].actor.pose.gloves.is_none());
            assert!(r.squad.ball.held_by.is_none());
            let side = if reflected { 1. } else { -1. };
            bone(&r, Limb::Wrist, side).w_axis.y
        };
        let low = wrist(0.11);
        let high = wrist(2.4);
        assert!(low < 0.55 && high > 1.7, "low {low}, high {high}");
    }
}

// A tip hit the keeper's body on the very next tick. A single nearest
// contact dropped the hand pose entirely between two broadcast frames.
#[test]
fn the_glove_follows_through_when_a_tip_rebounds_off_the_body() {
    let mut doc: Value = from_str(&low_dive("Tip")).unwrap();
    let rows = doc["keeperMotion"]["players"]["200"]
        .as_array_mut()
        .unwrap();
    let mut block = rows[3].clone();
    block["t"] = 1010.into();
    block["contact"] = json!({"result":"Block","centre":[27.,292.5,0.]});
    rows.insert(4, block);
    let clip = doc.to_string();
    for source in [&clip, &mirror(&clip)] {
        let mut r = game(source, false);
        r.seek(1000.);
        let hand = r.squad.players[0].actor.pose.gloves.unwrap().hand;
        let wrist = |r: &Rehearsal| bone(r, Limb::Wrist, hand).w_axis.truncate();
        let mut last = wrist(&r);
        for _ in 0..7 {
            r.tick();
            let a = &r.squad.players[0].actor;
            assert_eq!(
                a.recorded.unwrap().contact.unwrap().1.result,
                Outcome::Block
            );
            assert!(matches!(
                a.pose.gloves.unwrap().deflection,
                Deflection::Tips(_)
            ));
            assert_eq!(r.squad.ball.held_by, None);
            assert!(last.distance(wrist(&r)) < 0.3, "at {} ms", r.now());
            last = wrist(&r);
        }
    }
}

#[test]
fn a_low_diving_gather_keeps_the_ball_in_front_of_the_chest() {
    let mut doc: Value = from_str(&low_dive("Scoop")).unwrap();
    for row in doc["keeperMotion"]["players"]["200"]
        .as_array_mut()
        .unwrap()
    {
        if row["t"].as_u64().unwrap() >= 1000 {
            row["held"] = 1000.into();
        }
        if row["contact"].is_object() {
            row["contact"]["centre"] = json!([28.2, 286.7, 0.]);
        }
    }
    doc["ball"] = json!(samples(&[
        (440, 128., 282., 0.4),
        (1000, 28.2, 286.7, 0.),
        (1760, 25.4, 286.1, 0.)
    ]));
    let clip = doc.to_string();
    for source in [&clip, &mirror(&clip)] {
        let mut r = game(source, false);
        r.seek(800.);
        let arms = |r: &Rehearsal| [-1., 1.].map(|s| joint(r, Limb::Shoulder, s));
        let mut previous = arms(&r);
        for _ in 0..30 {
            r.tick();
            for (a, b) in previous.into_iter().zip(arms(&r)) {
                assert!(a.angle_between(b).to_degrees() < 45., "at {} ms", r.now());
            }
            previous = arms(&r);
            if r.now() >= 1000. {
                let chest = bone(&r, Limb::Torso, 0.).transform_point3(Vec3::Y * 0.41);
                assert!(r.ball().unwrap().distance(chest) > 0.23);
                assert!(gaps(&r).into_iter().all(|gap| gap < 0.05));
            }
        }
    }
}

#[test]
fn a_standing_deflection_keeps_the_same_hand_while_turning() {
    let mut doc: Value = from_str(&standing("Tip", -0.15, 0.22)).unwrap();
    for row in doc["keeperMotion"]["players"]["200"]
        .as_array_mut()
        .unwrap()
    {
        row.as_object_mut().unwrap().remove("action");
        let dt = row["t"].as_i64().unwrap() - 1000;
        row["yaw"] = (7 * dt).clamp(-750, 750).into();
    }
    let mut r = game(&doc.to_string(), false);
    r.seek(900.);
    let hand = |r: &Rehearsal| r.squad.players[0].actor.pose.gloves.unwrap().hand;
    let before = hand(&r);
    for _ in 0..14 {
        r.tick();
        assert_eq!(hand(&r), before);
    }
}

#[test]
fn the_second_hand_is_ready_to_recover_a_close_spill() {
    let mut doc: Value = from_str(&standing("Spill", 0.05, 0.15)).unwrap();
    let rows = doc["keeperMotion"]["players"]["200"]
        .as_array_mut()
        .unwrap();
    for row in rows {
        row.as_object_mut().unwrap().remove("action");
        let t = row["t"].as_u64().unwrap();
        if t >= 1060 {
            row["held"] = 1060.into();
        }
        if t == 1060 {
            row["contact"] = json!({"result":"Scoop","centre":[33.4,271.2,0.]});
        }
    }
    doc["ball"] = json!(samples(&[
        (500, 121., 270., 0.4),
        (1000, 34., 270.8, 0.05),
        (1060, 33.4, 271.2, 0.),
        (1600, 30., 272., 1.)
    ]));
    let mut r = game(&doc.to_string(), false);
    r.seek(1000.);
    let elbows = |r: &Rehearsal| [-1., 1.].map(|s| joint(r, Limb::Elbow, s));
    let mut previous = elbows(&r);
    for _ in 0..8 {
        assert_eq!(r.squad.ball.held_by.is_some(), r.now() >= 1060.);
        r.tick();
        for (a, b) in previous.into_iter().zip(elbows(&r)) {
            assert!(a.angle_between(b).to_degrees() < 45.);
        }
        previous = elbows(&r);
    }
}

#[test]
fn a_full_stretch_catch_meets_the_fingers_then_settles_into_the_palms() {
    let mut doc: Value = from_str(&diving_catch()).unwrap();
    let point = [764.4, 285.7, 1.15];
    for row in doc["keeperMotion"]["players"]["200"]
        .as_array_mut()
        .unwrap()
    {
        if row["contact"].is_object() {
            row["contact"]["centre"] = json!(point);
        }
    }
    doc["ball"] = json!(samples(&[
        (450, 653., 295., 0.),
        (1000, point[0], point[1], point[2]),
        (1280, 766.2, 282.1, 0.31),
        (2220, 767.2, 277.5, 1.15)
    ]));
    let mut r = game(&doc.to_string(), false);
    r.seek(1000.);
    let fingers = r.squad.players[0].actor.pose.gloves.unwrap();
    assert!(gaps(&r).into_iter().all(|gap| gap < 0.05));
    r.seek(1320.);
    let palms = r.squad.players[0].actor.pose.gloves.unwrap();
    assert!(palms.closure > fingers.closure && palms.length < fingers.length);
    assert!(gaps(&r).into_iter().all(|gap| gap < 0.05));
}

#[test]
fn a_throw_transfers_to_one_palm_and_clears_the_chest() {
    let mut doc: Value = from_str(&standing("Catch", 0.86, 0.1)).unwrap();
    for row in doc["keeperMotion"]["players"]["200"]
        .as_array_mut()
        .unwrap()
    {
        let t = row["t"].as_u64().unwrap();
        if (1000..1420).contains(&t) {
            row["held"] = 1000.into();
        }
        if t == 1420 {
            row["contact"] = json!({"result":"Throw","centre":[30.,272.,1.15]});
        }
    }
    doc["ball"] = json!([
        [500, 96., 271.2, 0.5],
        [980, 36., 271.2, 0.86],
        [1000, 34., 271.2, 0.86],
        [1100, 30., 272., 1.15],
        [1410, 30., 272., 1.15],
        [1420, 30., 272., 1.15],
        [1460, 33., 269., 1.22],
        [1600, 48., 254., 1.4]
    ]);
    let mut r = game(&doc.to_string(), false);
    r.seek(1220.);
    let mut old = joint(&r, Limb::Shoulder, 1.);
    for _ in 0..22 {
        let t = (r.now() - 1420.).round() as i32;
        let next = joint(&r, Limb::Shoulder, 1.);
        assert!(next.angle_between(old).to_degrees() < 40., "swing at {t}");
        old = next;
        if t <= 0 {
            let chest = bone(&r, Limb::Torso, 0.).transform_point3(Vec3::Y * 0.41);
            assert!(r.ball().unwrap().distance(chest) > 0.25, "chest at {t}");
            assert!(gaps(&r).iter().all(|&x| x <= 0.05));
        }
        if t > 0 {
            assert_eq!(r.squad.ball.held_by, None);
            assert_eq!(r.squad.ball.drawn, Some(r.squad.ball.position));
        }
        r.tick();
    }
    r.seek(1420.);
    let actor = &r.squad.players[0].actor;
    assert_eq!(
        actor.pose.gloves.unwrap().hand,
        actor.throwing_hand().unwrap()
    );
    assert_eq!(r.squad.ball.held_by, None);
    assert_eq!(r.squad.ball.drawn, Some(r.squad.ball.position));
}

#[test]
fn a_missed_touch_before_a_body_block_does_not_interrupt_the_plant() {
    let mut doc: Value = from_str(&standing("Block", 0.1, 0.2)).unwrap();
    let rows = doc["keeperMotion"]["players"]["200"]
        .as_array_mut()
        .unwrap();
    for row in rows {
        row.as_object_mut().unwrap().remove("action");
        let t = row["t"].as_u64().unwrap();
        if t == 980 {
            row["contact"] = json!({"result":"Miss"});
        }
        if t == 1160 {
            row["contact"] = json!({"result":"Scoop","centre":[34.,270.4,0.1]});
        }
    }
    let mut r = game(&doc.to_string(), false);
    r.seek(980.);
    let actor = &r.squad.players[0].actor;
    assert_eq!(
        actor.recorded.unwrap().contact.unwrap().1.result,
        Outcome::Miss
    );
    assert!(actor.pose.block.weight > 0.9);
    assert!(r.squad.ball.held_by.is_none());
    r.seek(1000.);
    assert_eq!(r.squad.players[0].actor.pose.block.weight, 1.);
    let mut last = 1.;
    for _ in 0..10 {
        r.tick();
        let weight = r.squad.players[0].actor.pose.block.weight;
        assert!((0. ..=0.2).contains(&(last - weight)), "at {} ms", r.now());
        last = weight;
    }
    assert!(last < 0.01);
}

#[test]
fn two_contacts_on_one_tick_use_the_final_recorded_result_throughout() {
    let mut doc: Value = from_str(SHOT).unwrap();
    let cues = doc["keeperMotion"]["players"]["200"]
        .as_array_mut()
        .unwrap();
    let i = cues
        .iter()
        .position(|row| row["contact"].is_object())
        .unwrap();
    let mut final_hit = cues[i].clone();
    final_hit["order"] = 2.into();
    final_hit["contact"]["result"] = "Block".into();
    cues.insert(i + 1, final_hit);
    let mut r = game(&doc.to_string(), false);
    for dt in [-80., -1., 0., 1., 80.] {
        r.seek(impact(SHOT) + dt);
        let a = &r.squad.players[0].actor;
        assert_eq!(
            a.recorded.unwrap().contact.unwrap().1.result,
            Outcome::Block
        );
        uncommitted(&r);
    }
}
