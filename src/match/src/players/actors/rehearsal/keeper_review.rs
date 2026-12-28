use super::*;
use crate::players::body::Deflection;
use crate::recording::fixtures::{
    MISS, OVERHEAD as JUMP, PUNCH, RETREAT as RUN, SCOOP as LOW, SHOT,
};
use crate::recording::replay::ChunkPayload;
use glam::Mat4;
use serde_json::{Value, from_str, to_string};

mod saves;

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

fn joint(r: &Rehearsal, limb: Limb, side: f32) -> Quat {
    r.squad.players[0]
        .rig
        .as_ref()
        .unwrap()
        .bones
        .iter()
        .find(|b| b.limb() == limb && b.side() == side)
        .unwrap()
        .rotation
}

#[test]
fn the_palm_yields_and_the_fingertips_deflect_once() {
    for reflected in [false, true] {
        let side = if reflected { 1. } else { -1. };
        let measure = |result: &str| {
            let source = SHOT.replace("Spill", result);
            let mut r = game(&if reflected { mirror(&source) } else { source }, false);
            let at = impact(SHOT);
            let mut axis = None;
            let mut last = 0.;
            let mut falling = false;
            let mut peak = 0_f32;
            let mut samples = Vec::new();
            for ms in (-40..=240).step_by(10) {
                r.seek(at + f64::from(ms));
                let a = &r.squad.players[0].actor;
                assert_eq!(r.squad.ball.held_by, None);
                assert!(a.flight.dot(*axis.get_or_insert(a.flight)) > 0.999);
                if ms >= 200 {
                    assert!(a.recorded.unwrap().action.unwrap().land.is_some());
                }
                let pulse = if let Some(g) = a.pose.gloves {
                    assert_eq!(g.hand, side);
                    assert!(g.closure < 0.15);
                    if ms == 0 {
                        assert!(gaps(&r)[0] <= 0.05);
                    }
                    match (result, g.deflection) {
                        ("Parry", Deflection::Palm(w)) | ("Tip", Deflection::Tips(w)) => w,
                        _ => panic!("wrong response"),
                    }
                } else {
                    0.
                };
                if ms <= 0 {
                    assert_eq!(pulse, 0.);
                }
                if pulse < last {
                    falling = true;
                }
                if falling {
                    assert!(pulse <= last);
                }
                peak = peak.max(pulse);
                last = pulse;
                if [0, 60].contains(&ms) {
                    samples.push(
                        [Limb::Elbow, Limb::Wrist, Limb::Finger(1)]
                            .map(|kind| joint(&r, kind, side).angle_between(Quat::IDENTITY)),
                    );
                }
            }
            assert!(peak > 0.98 && last == 0.);
            samples
        };
        let palm = measure("Parry");
        let tips = measure("Tip");
        println!("side {side} palm {palm:?} tip {tips:?}");
        assert!(palm[1][0] > palm[0][0] + 0.15);
        assert!(tips[0][0] < palm[0][0]);
        assert!(palm[1][0] > tips[1][0] + 0.24);
        assert!(tips[1][1] > tips[0][1] + 0.12);
        assert!(palm[0][2] > tips[0][2]);
    }
}

fn escaped() -> String {
    let mut doc: Value = from_str(SHOT).unwrap();
    for cue in doc["keeperMotion"]["players"]["200"]
        .as_array_mut()
        .unwrap()
    {
        let row = cue.as_object_mut().unwrap();
        row.remove("held");
        if row["t"].as_u64().unwrap() > 270930 {
            row.remove("contact");
        }
    }
    for p in doc["ball"].as_array_mut().unwrap() {
        let t = p[0].as_u64().unwrap();
        if t > 271130 {
            let away = (t - 271130) as f32 * 0.02;
            *p = serde_json::json!([t, 776., 260. - away, 0.]);
        }
    }
    to_string(&doc).unwrap()
}

#[test]
fn the_spill_recovers_support_and_only_a_new_gather_closes_the_hands() {
    for source in [SHOT, &escaped(), &mirror(SHOT)] {
        let gather = source.contains("Scoop");
        let mut r = game(source, false);
        r.seek(270930.);
        let at = r.squad.players[0].actor.pose;
        assert!(at.spill == 0. && gaps(&r)[0] < 0.05);
        let free = -at.gloves.unwrap().hand;
        let width = |r: &Rehearsal| {
            let wrist = |side| bone(r, Limb::Wrist, side).transform_point3(Vec3::ZERO);
            wrist(-1.).distance(wrist(1.))
        };
        let start = width(&r);
        let mut widest = start;
        let mut propped = false;
        while r.now() < 272090. {
            r.tick();
            let a = &r.squad.players[0].actor;
            let g = a.pose;
            if r.now() < 272100. {
                assert!(r.squad.ball.held_by.is_none() && g.claimed == 0. && g.carry == 0.);
                assert!(g.gloves.is_none_or(|glove| glove.closure < 0.25));
            }
            if (271040. ..271110.).contains(&r.now()) {
                assert!(g.spill * free > 0.95 && g.look.abs() < 0.01);
                widest = widest.max(width(&r));
            }
            if (271240. ..271600.).contains(&r.now()) {
                assert!(g.gloves.is_none() && (g.look - a.look).abs() < 0.01);
                assert!(g.look_pitch.abs() + g.look.abs() > 0.1);
            }
            if g.propping() > 0.05 {
                propped = true;
                assert_eq!(g.spill, 0.);
            }
            if r.now() > 271270. && !gather {
                assert!(g.gloves.is_none());
            }
        }
        assert!(
            widest > start + 0.07 && propped,
            "width {start}..{widest}, supported {propped}"
        );
        r.seek(272100.);
        assert_eq!(r.squad.ball.held_by, gather.then_some(200));
        let g = r.squad.players[0].actor.pose;
        assert_eq!(g.spill, 0.);
        if gather {
            let target = g.gloves.unwrap();
            assert!(
                target.hand == 0. && target.closure > 0.6 && gaps(&r).iter().all(|x| *x <= 0.05)
            );
        } else {
            assert!(g.gloves.is_none());
        }
        r.seek(271060.);
        assert!(r.squad.players[0].actor.pose.spill * free > 0.95);
        assert!(r.squad.ball.held_by.is_none());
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
            if dt == 0. && kind == Strike::Boot {
                let gap = contact_tests::surface_gap(&r, Strike::Boot);
                assert!(gap.abs() < 0.02, "punt toe gap {gap} m");
            } else if dt <= 0. && (kind == Strike::Throw || dt <= -150.) {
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

fn uncommitted(r: &Rehearsal) {
    let a = &r.squad.players[0].actor;
    assert!(a.pose.gloves.is_none() && r.squad.ball.held_by.is_none());
    assert_eq!(
        a.pose.block.weight
            + a.pose.spill.abs()
            + a.pose.carry
            + a.pose.claimed
            + a.pose.save_recoil,
        0.
    );
}

#[test]
fn a_clip_cut_role_change_or_skipped_save_cannot_replay_an_impact() {
    let mut r = game(SHOT, false);
    r.recording
        .spans
        .set(vec![(270540., 270950.), (271130., 272880.)]);
    r.seek(270950.);
    assert!(r.squad.players[0].actor.pose.spill.abs() > 0.);
    r.seek(271130.);
    uncommitted(&r);
    let mut doc: Value = from_str(SHOT).unwrap();
    let rows = doc["keeperMotion"]["players"]["200"]
        .as_array_mut()
        .unwrap();
    let change = rows.iter_mut().find(|row| row["t"] == 271130).unwrap();
    change["active"] = false.into();
    change.as_object_mut().unwrap().remove("action");
    let mut r = game(&to_string(&doc).unwrap(), false);
    r.seek(271090.);
    for _ in 0..4 {
        r.tick();
    }
    assert!(!r.squad.players[0].actor.is_goalkeeper);
    uncommitted(&r);
    r.seek(272070.);
    assert!(r.squad.players[0].actor.is_goalkeeper);
    assert_eq!(r.squad.players[0].actor.pose.spill, 0.);
    for kind in ["Spill", "Parry", "Tip"] {
        let mut r = game(&SHOT.replace("Spill", kind), false);
        r.at_fps(30.);
        r.at_speed(16.);
        r.seek(270880.);
        r.tick();
        uncommitted(&r);
        assert!(r.squad.players[0].actor.down > 0.);
    }
}

#[test]
fn incomplete_contacts_and_a_lost_hold_have_no_second_reach() {
    for contact in [
        Value::Null,
        serde_json::json!({"result":"Block"}),
        serde_json::json!({"result":"Miss"}),
    ] {
        let mut doc: Value = from_str(SHOT).unwrap();
        let rows = doc["keeperMotion"]["players"]["200"]
            .as_array_mut()
            .unwrap();
        let hit = rows.iter_mut().find(|q| q["contact"].is_object()).unwrap();
        hit["contact"] = contact;
        let mut r = game(&to_string(&doc).unwrap(), false);
        r.seek(271000.);
        uncommitted(&r);
    }
    let mut doc: Value = from_str(LOW).unwrap();
    let rows = doc["keeperMotion"]["players"]["200"]
        .as_array_mut()
        .unwrap();
    let at = rows.partition_point(|cue| cue["t"].as_u64().unwrap() < 271800);
    let mut lost = rows[at - 1].clone();
    lost["t"] = 271800.into();
    lost["contact"] = serde_json::json!({"result":"Lost"});
    rows.insert(at, lost);
    for cue in &mut rows[at..] {
        cue.as_object_mut().unwrap().remove("held");
    }
    let mut r = game(&to_string(&doc).unwrap(), false);
    r.seek(271780.);
    assert_eq!(r.squad.ball.held_by, Some(200));
    for _ in 0..3 {
        r.tick();
    }
    assert_eq!(
        r.squad.players[0]
            .actor
            .recorded
            .unwrap()
            .contact
            .unwrap()
            .1
            .result,
        Outcome::Lost
    );
    uncommitted(&r);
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
    response: [f32; 5],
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
                if action.kind != Kind::Stand {
                    assert_eq!(action.launched, r.now() >= f64::from(action.push));
                }
                if let Some((t, hit)) = f.contact {
                    let before = r.now() <= f64::from(t);
                    let g = a.pose;
                    if hit.result == Outcome::Block {
                        assert!(g.gloves.is_none() && f.held.is_none());
                        assert!(!before || g.block.recoil == 0.);
                    }
                    if matches!(hit.result, Outcome::Spill | Outcome::Parry | Outcome::Tip) {
                        assert!(!before || g.spill == 0.);
                        assert!(f.held.is_none());
                        if let Some(glove) = g.gloves {
                            assert_eq!(glove.hand, -f32::from(action.side));
                            if let Deflection::Tips(w) | Deflection::Palm(w) = glove.deflection {
                                assert!(!before || w == 0.);
                            }
                        }
                    }
                }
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
                    Limb::Pelvis
                        | Limb::Torso
                        | Limb::Hip
                        | Limb::Knee
                        | Limb::Shoulder
                        | Limb::Elbow
                        | Limb::Wrist
                )
            })
            .map(|b| b.rotation)
            .collect();
        let g = a.pose;
        let response = g.gloves.map_or(0., |glove| match glove.deflection {
            Deflection::None => 0.,
            Deflection::Palm(w) => w,
            Deflection::Tips(w) => -w,
        });
        pictures.push(Picture {
            response: [
                g.spill,
                g.block.weight * g.block.support,
                g.block.recoil,
                response,
                g.gloves.map_or(0., |glove| glove.blend * glove.hand),
            ],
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
    if source != MISS && !source.contains("Block") {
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
        ("parry", &SHOT.replace("Spill", "Parry")),
        ("tip", &mirror(&SHOT.replace("Spill", "Tip"))),
        ("block", &body_block(0.18)),
        ("chest", &mirror(&body_block(1.24))),
        ("escaped", &escaped()),
        ("diving catch", &saves::diving_catch()),
        ("smother", &saves::smother()),
        ("reflex", &saves::standing("Parry", 0.32, 0.72)),
        ("low tip", &saves::low_dive("Tip")),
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
                    for (left, right) in a.response.into_iter().zip(b.response) {
                        assert!(
                            (left - right).abs() < 0.001,
                            "{name} {} {left} vs {right}",
                            a.time
                        );
                    }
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

fn body_block(height: f32) -> String {
    let mut doc: Value = from_str(LOW).unwrap();
    let t = impact(LOW) as u32;
    for cue in doc["keeperMotion"]["players"]["200"]
        .as_array_mut()
        .unwrap()
    {
        let row = cue.as_object_mut().unwrap();
        row.remove("held");
        row.insert("support".into(), 1.into());
        row.insert("yaw".into(), 3142.into());
        row.insert("intent".into(), "Set".into());
        if let Some(hit) = row.get_mut("contact") {
            hit["result"] = "Block".into();
            hit["centre"][2] = height.into();
        }
        let at = row["t"].as_u64().unwrap() as u32;
        if (t - 180..=t + 300).contains(&at) {
            cue["action"] = serde_json::json!({"kind":"Stand","start":t-180,"push":t-180,"meet":t,"axis":3142,"target":[764.6,279.,height],"side":1,"launched":false});
        }
    }
    for p in doc["players"]["200"].as_array_mut().unwrap() {
        p[1] = 765.6.into();
    }
    for p in doc["ball"].as_array_mut().unwrap() {
        if p[0].as_u64().unwrap() == t as u64 {
            *p = serde_json::json!([t, 764.6, 279., height]);
        }
    }
    to_string(&doc).unwrap()
}

#[test]
fn blocks_fold_the_trailing_knee_or_brace_the_chest_on_either_foot() {
    for support in [-1., 1.] {
        let measure = |height| {
            let source = body_block(height);
            let mut r = game(
                &if support < 0. {
                    mirror(&source)
                } else {
                    source
                },
                false,
            );
            let t = impact(LOW);
            r.seek(t - 10.);
            assert_eq!(r.squad.players[0].actor.pose.block.recoil, 0.);
            r.seek(t);
            let a = &r.squad.players[0].actor;
            assert_eq!(a.pose.block.support, support);
            assert!(a.pose.block.weight > 0.99 && a.pose.block.recoil == 0.);
            assert!(a.pose.gloves.is_none() && a.pose.carry == 0. && a.dive == 0.);
            assert_eq!(r.squad.ball.held_by, None);
            let sole = soles(&r)[usize::from(support > 0.)];
            assert!(sole.y.abs() < 0.035, "{height} {support} {sole:?}");
            let local = |limb, side| {
                r.squad.players[0].root.rotation.inverse()
                    * (bone(&r, limb, side).transform_point3(Vec3::ZERO)
                        - r.squad.players[0].root.translation)
            };
            let hip = local(Limb::Hip, -support);
            let knee = local(Limb::Knee, -support);
            let spread = local(Limb::Elbow, support).x.abs();
            for side in [-1., 1.] {
                let glove = bone(&r, Limb::Wrist, side).transform_point3(-Vec3::Y * 0.075);
                assert!(glove.distance(r.ball().unwrap()) > Actors::BALL_RADIUS + 0.06);
            }
            r.seek(t + 65.);
            assert!(r.squad.players[0].actor.pose.block.recoil > 0.95);
            (hip, knee, spread)
        };
        let (low, trailing, wide) = measure(0.18);
        let (high, straight, tucked) = measure(1.22);
        assert!(low.y < high.y - 0.13 && wide > tucked + 0.12);
        assert!(
            (trailing.x - low.x) * support > 0.04 && trailing.x.abs() < straight.x.abs(),
            "{support} hip {low:?} knee {trailing:?} straight {straight:?}"
        );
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
    for source in [
        LOW,
        RUN,
        JUMP,
        SHOT,
        PUNCH,
        &saves::diving_catch(),
        &saves::smother(),
        &saves::low_dive("Tip"),
    ] {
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
