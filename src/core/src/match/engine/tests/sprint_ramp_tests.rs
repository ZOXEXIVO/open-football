//! Kinematic contract of the velocity ramp (`MovementEffort::sprint_ramp`).
//!
//! These pin the physical claims behind the `acceleration` attribute:
//!
//!   1. A higher-`acceleration` player reaches top speed measurably
//!      sooner than a lower one — and that channel is now the attribute's
//!      ONLY one, since `max_speed` reads `pace` alone. Before the ramp
//!      existed the integrator allowed a full stop-to-sprint change in
//!      1–2 AI ticks, so a 6 and an 18 differed by ~2 cm off a standing
//!      start and every race was settled by top speed alone.
//!   6. …and top speed itself is `pace`, so the ceiling and the ramp
//!      cannot double-count the same attribute.
//!   2. The ramp is a BUILD, not a teleport — a standing start takes
//!      tenths of a second to top speed, not the old 20–40 ms teleport
//!      and not ten seconds of treacle. Bounds are deliberately loose;
//!      the exact dose is calibration (see `ACCEL_PEAK_FLOOR_MS2`'s
//!      titration history), not a unit test's business.
//!   3. Braking/turning outruns accelerating (eccentric beats
//!      concentric), which is what keeps arrivals crisp.
//!   4. Fatigue shrinks burst: the same player at broken condition ramps
//!      slower than fresh — the `effective_skill` explosive band reaches
//!      the integrator.
//!   5. Nothing the ramp returns ever exceeds the athletic ceiling.
//!
//! All comparative — no absolute u/tick constants that would lock the
//! calibration (same policy as `fatigue_calibration_tests`).

#![cfg(test)]

use crate::PlayerSkills;
use crate::club::player::builder::PlayerBuilder;
use crate::r#match::MovementEffort;
use crate::r#match::{MatchFieldSize, MatchPlayer};
use crate::shared::fullname::FullName;
use crate::{
    PersonAttributes, PlayerAttributes, PlayerPosition, PlayerPositionType, PlayerPositions,
};
use chrono::NaiveDate;
use nalgebra::Vector3;

fn build_runner(acceleration: f32, agility: f32, condition: i16) -> MatchPlayer {
    let attrs = PlayerAttributes {
        condition,
        jadedness: 0,
        ..Default::default()
    };
    let mut skills = PlayerSkills::default();
    // Identical top-speed inputs across every runner in a comparison —
    // pace fixed, and the attribute under test varied per call. Stamina /
    // NF at the population mean so the fatigue-mitigation lever stays
    // constant unless a test moves condition itself.
    skills.physical.pace = 14.0;
    skills.physical.acceleration = acceleration;
    skills.physical.agility = agility;
    skills.physical.stamina = 12.0;
    skills.physical.natural_fitness = 12.0;
    let player = PlayerBuilder::new()
        .id(1)
        .full_name(FullName::new("R".to_string(), "P".to_string()))
        .birth_date(NaiveDate::from_ymd_opt(2000, 1, 1).unwrap())
        .country_id(1)
        .attributes(PersonAttributes::default())
        .skills(skills)
        .positions(PlayerPositions {
            positions: vec![PlayerPosition {
                position: PlayerPositionType::MidfielderCenter,
                level: 18,
            }],
        })
        .player_attributes(attrs)
        .build()
        .unwrap();
    MatchPlayer::from_player(
        1,
        &player,
        PlayerPositionType::MidfielderCenter,
        false,
        None,
    )
}

/// AI ticks for a standing start to reach `fraction` of top speed,
/// driving the ramp exactly as the integrator does (desired = flat-out
/// toward +x, both ceilings at conditioned max).
fn ticks_to_speed(player: &mut MatchPlayer, fraction: f32) -> u32 {
    let max = player.max_speed_with_condition_cached();
    let desired = Vector3::new(max, 0.0, 0.0);
    player.velocity = Vector3::zeros();
    for tick in 1..=600 {
        player.velocity = MovementEffort::sprint_ramp(player, 10, desired, max, max, 1.0);
        if player.velocity.norm() >= fraction * max {
            return tick;
        }
    }
    601
}

#[test]
fn brake_into_each_line_without_slowing_a_run_along_it() {
    let pitch = MatchFieldSize::new(840, 545);
    for (x, y, sign_x, sign_y) in [
        (8.0, 8.0, -1.0, -1.0),
        (832.0, 8.0, 1.0, -1.0),
        (8.0, 537.0, -1.0, 1.0),
        (832.0, 537.0, 1.0, 1.0),
    ] {
        let pos = Vector3::new(x, y, 0.0);
        let out = Vector3::new(0.4 * sign_x, 0.4 * sign_y, 0.0);
        let approach = |v| MovementEffort::approach_boundary(pos, &pitch, v, 0.6);
        let corner = approach(out);
        assert!(corner.x * sign_x > 0.0 && corner.x.abs() < 0.4);
        assert!(corner.y * sign_y > 0.0 && corner.y.abs() < 0.4);
        assert_eq!(approach(-out), -out);
        assert_eq!(approach(Vector3::new(out.x, -out.y, 0.0)).y, -out.y);
        assert_eq!(approach(Vector3::new(-out.x, out.y, 0.0)).x, -out.x);
    }
}

#[test]
fn a_sprinting_carrier_reaches_the_byline_without_an_instant_stop() {
    let mut player = build_runner(14.0, 14.0, 10000);
    let pitch = MatchFieldSize::new(840, 545);
    player.position = Vector3::new(64.0, 68.0, 0.0);
    let desired = Vector3::new(-0.47, 0.0, 0.0);
    player.velocity = desired;
    for _ in 0..180 {
        let approach = MovementEffort::approach_boundary(player.position, &pitch, desired, 0.5);
        let next = MovementEffort::sprint_ramp(&player, 10, approach, 0.5, 0.6, 1.0);
        assert!(
            (next - player.velocity).norm()
                <= MovementEffort::accel_budget(&player, 10, false) + 1e-6
        );
        player.velocity = next;
        player.position += next * 2.0;
        if player.position.x <= 0.0 {
            assert!(next.x.abs() < 0.08, "reached the line at {next:?}");
            return;
        }
    }
    panic!("stalled before the byline at {:?}", player.position);
}

#[test]
fn small_corrections_match_the_full_ramp_on_every_surface() {
    let mut player = build_runner(1.0, 1.0, 4200);
    for speed in [0.0, 0.3] {
        player.velocity = Vector3::new(speed, 0.0, 0.0);
        for grip in [0.0_f32, 0.2, 0.95, 1.0, 1.1] {
            let floor = 1.8 * (0.02 / 12.5) * grip.min(1.0);
            for step in [
                0.0,
                1e-7,
                0.001,
                floor.next_down(),
                floor,
                floor.next_up(),
                0.08,
            ] {
                for sign in [-1.0, 1.0] {
                    let desired = Vector3::new(speed + sign * step, 0.0, 0.0);
                    let delta = desired - player.velocity;
                    let squared = delta.norm_squared();
                    let faster = delta.dot(&player.velocity) >= 0.0;
                    let budget = MovementEffort::accel_budget(&player, 80, faster)
                        * if faster { grip } else { 1.0 };
                    let expected = if squared > 1e-12 && squared > budget * budget {
                        player.velocity + delta * (budget / squared.sqrt())
                    } else {
                        desired
                    };
                    let actual = MovementEffort::sprint_ramp(&player, 80, desired, 1.0, 1.0, grip);
                    assert_eq!(actual.map(f32::to_bits), expected.map(f32::to_bits));
                }
            }
        }
    }
}

#[test]
fn adjusting_shape_uses_a_softer_step_than_chasing_at_top_speed() {
    let player = build_runner(14.0, 14.0, 9500);
    let max = player.max_speed_with_condition_cached();
    let step =
        |effort| MovementEffort::sprint_ramp(&player, 10, Vector3::x() * max, effort, max, 1.0).x;
    assert!(step(0.1) > 0.0 && step(0.1) < step(max) * 0.6);
    assert!(step(max) * 12.5 / 0.02 <= 9.0);
}

#[test]
fn a_routine_run_builds_more_gently_than_a_sprint() {
    let player = build_runner(14.0, 14.0, 9500);
    let max = player.max_speed_with_condition_cached();
    let start = |fraction| {
        let velocity =
            MovementEffort::sprint_ramp(&player, 10, Vector3::x() * max, max * fraction, max, 1.0);
        velocity.x * 12.5 / 0.02
    };
    let run = start(0.78);
    let sprint = start(0.95);
    assert!(run < 3.2, "routine first stride {run} m/s²");
    assert!(sprint > run * 1.2 && sprint < 5.0);
}

#[test]
fn a_runner_has_less_drive_at_speed_and_can_still_brake() {
    let mut runner = build_runner(14.0, 14.0, 9500);
    let start = MovementEffort::accel_budget(&runner, 10, true);
    let brake = MovementEffort::accel_budget(&runner, 10, false);
    runner.velocity = Vector3::x() * runner.max_speed_with_condition_cached() * 0.85;
    let moving = MovementEffort::accel_budget(&runner, 10, true);
    assert!(moving > 0.0 && moving < start * 0.85);
    assert_eq!(MovementEffort::accel_budget(&runner, 10, false), brake);
}

#[test]
fn a_fast_runner_can_sustain_a_sprint_after_building_speed() {
    let mut runner = build_runner(17.0, 17.0, 9800);
    runner.skills.physical.pace = 19.0;
    let max = runner.max_speed_with_condition_cached();
    for _ in 0..100 {
        runner.velocity =
            MovementEffort::sprint_ramp(&runner, 10, Vector3::x() * max, max * 0.95, max, 1.0);
    }
    assert!(runner.velocity.x * 12.5 * 3.6 > 25.0);
    assert!(runner.velocity.x <= max);
}

#[test]
fn higher_acceleration_reaches_top_speed_sooner() {
    // The budget itself must separate the attribute (continuous — no
    // tick quantization): ≥15% more burst for 18 than for 6.
    let quick = build_runner(18.0, 12.0, 9500);
    let slow = build_runner(6.0, 12.0, 9500);
    let b_quick = MovementEffort::accel_budget(&quick, 10, true);
    let b_slow = MovementEffort::accel_budget(&slow, 10, true);
    assert!(
        b_quick > b_slow * 1.15,
        "accel 18 budget {b_quick} should be ≥15% over accel 6 {b_slow}"
    );
    // And the race must show it: same pace, standing start, first
    // second (50 AI ticks) — the quick starter leads by a real margin
    // (≥1.5 u ≈ a stride). The ramp is now the ONLY thing separating
    // them: `max_speed` reads `pace` alone, so two runners on the same
    // pace share a ceiling and the lead below is `acceleration`'s doing
    // and nothing else. It used to be confounded — the old top-speed
    // blend handed `acceleration` 0.2 of the ceiling as well, so this
    // measured a mixture of the two channels and called it one.
    let mut quick = quick;
    let mut slow = slow;
    quick.velocity = Vector3::zeros();
    slow.velocity = Vector3::zeros();
    let (mut d_quick, mut d_slow) = (0.0f32, 0.0f32);
    for _ in 0..50 {
        let mq = quick.max_speed_with_condition_cached();
        let ms = slow.max_speed_with_condition_cached();
        quick.velocity =
            MovementEffort::sprint_ramp(&quick, 10, Vector3::new(mq, 0.0, 0.0), mq, mq, 1.0);
        slow.velocity =
            MovementEffort::sprint_ramp(&slow, 10, Vector3::new(ms, 0.0, 0.0), ms, ms, 1.0);
        // Positions integrate on BOTH sim ticks of each AI tick.
        d_quick += quick.velocity.x * 2.0;
        d_slow += slow.velocity.x * 2.0;
    }
    assert!(
        d_quick > d_slow + 1.5,
        "accel 18 should lead a same-pace standing start by ≥1.5 u after 1 s: {d_quick} vs {d_slow}"
    );
}

#[test]
fn standing_start_is_a_build_not_a_teleport() {
    // At 20 ms per decision an average runner needs several strides.
    let mut avg = build_runner(12.0, 12.0, 9500);
    let t = ticks_to_speed(&mut avg, 0.90);
    assert!(
        (30..=120).contains(&t),
        "mean standing start should take 0.6–2.4 s to 90% top speed, got {t} AI ticks"
    );
}

#[test]
fn braking_budget_exceeds_acceleration_budget() {
    let player = build_runner(12.0, 12.0, 9500);
    let gain = MovementEffort::accel_budget(&player, 10, true);
    let brake = MovementEffort::accel_budget(&player, 10, false);
    assert!(
        brake > gain * 1.5,
        "braking {brake} should comfortably exceed accelerating {gain}"
    );
}

#[test]
fn agility_owns_the_braking_multiplier() {
    let nimble = build_runner(12.0, 18.0, 9500);
    let stiff = build_runner(12.0, 6.0, 9500);
    // Same acceleration → same forward budget…
    let f_nimble = MovementEffort::accel_budget(&nimble, 10, true);
    let f_stiff = MovementEffort::accel_budget(&stiff, 10, true);
    assert!((f_nimble - f_stiff).abs() < 1e-6);
    // …but the nimble player redirects harder.
    let b_nimble = MovementEffort::accel_budget(&nimble, 10, false);
    let b_stiff = MovementEffort::accel_budget(&stiff, 10, false);
    assert!(
        b_nimble > b_stiff,
        "agility 18 braking {b_nimble} should exceed agility 6 {b_stiff}"
    );
}

#[test]
fn broken_condition_shrinks_burst() {
    let fresh = build_runner(14.0, 12.0, 9500);
    let broken = build_runner(14.0, 12.0, 2000);
    let g_fresh = MovementEffort::accel_budget(&fresh, 80, true);
    let g_broken = MovementEffort::accel_budget(&broken, 80, true);
    assert!(
        g_broken < g_fresh * 0.97,
        "broken legs should lose burst: fresh {g_fresh} vs broken {g_broken}"
    );
}

#[test]
fn ramp_never_exceeds_athletic_ceiling() {
    let mut p = build_runner(20.0, 20.0, 9500);
    let max = p.max_speed_with_condition_cached();
    // Ask for something absurd (a raw-attribute-as-speed state bug) —
    // the ramped result must stay under the athletic ceiling every tick.
    let desired = Vector3::new(9.0, 4.0, 0.0);
    p.velocity = Vector3::zeros();
    for _ in 0..300 {
        p.velocity = MovementEffort::sprint_ramp(&p, 10, desired, max, max, 1.0);
        assert!(
            p.velocity.norm() <= max * 1.0001,
            "ramp exceeded athletic ceiling: {} > {max}",
            p.velocity.norm()
        );
    }
}

#[test]
fn sprint_reversal_transits_brake_then_reaccelerates() {
    let mut p = build_runner(12.0, 12.0, 9500);
    let max = p.max_speed_with_condition_cached();
    p.velocity = Vector3::new(max, 0.0, 0.0);
    let desired = Vector3::new(-max, 0.0, 0.0);
    // The x-velocity must fall monotonically through the reversal —
    // no single-tick flip (the old twitch signature).
    let mut prev_x = p.velocity.x;
    let mut reversed_at = None;
    for tick in 1..=600 {
        p.velocity = MovementEffort::sprint_ramp(&p, 10, desired, max, max, 1.0);
        assert!(
            p.velocity.x < prev_x + 1e-6,
            "reversal must be monotonic in x, tick {tick}"
        );
        prev_x = p.velocity.x;
        if reversed_at.is_none() && p.velocity.x <= -0.9 * max {
            reversed_at = Some(tick);
            break;
        }
    }
    let t = reversed_at.expect("player never completed the reversal");
    // A full sprint reversal is slower than a standing start (more
    // speed to shed than to gain) but still resolves within ~3 s —
    // and takes more than a couple of ticks (the old twitch flip).
    assert!(
        (50..=150).contains(&t),
        "sprint reversal should take 1–3 s, got {t} AI ticks"
    );
}

/// Top speed is `pace`, and the other two physicals reach the player
/// through their own channels rather than through the ceiling.
///
/// The blend that used to sit here (0.7 pace / 0.2 acceleration / 0.1
/// agility) counted `acceleration` twice — once in the budget above and
/// once in the ceiling — and counted `agility` twice for the same reason
/// against its braking multiplier. It also diluted the one attribute
/// whose name means top speed, and generated physicals correlate, so the
/// blend pulled every player back toward his own squad's mean.
#[test]
fn top_speed_is_pace_and_nothing_else() {
    let mut explosive = PlayerSkills::default();
    explosive.physical.pace = 12.0;
    explosive.physical.acceleration = 19.0;
    explosive.physical.agility = 19.0;

    let mut leaden = explosive;
    leaden.physical.acceleration = 4.0;
    leaden.physical.agility = 4.0;

    assert_eq!(
        explosive.max_speed(),
        leaden.max_speed(),
        "acceleration and agility decide how a player gets to his top \
         speed, never what it is"
    );

    let mut flyer = leaden;
    flyer.physical.pace = 18.0;
    assert!(
        flyer.max_speed() > leaden.max_speed() * 1.1,
        "six points of pace must be worth a real gap: {} against {}",
        flyer.max_speed(),
        leaden.max_speed()
    );
}
