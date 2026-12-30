//! Run with --profile fast --features match-logs --lib carry_batch -- --ignored --nocapture.
//! OF_CARRY_FIXTURE=0..89 selects a single replay. OF_CARRY_TRACE=start_ms-end_ms
//! prints the decisions in that interval.
use super::kickoff_tests::{everybody_at, squad_for};
use super::recording_globals::RecordingGlobals;
use crate::r#match::player::diagnostics::carry_census::Cause;
use crate::r#match::player::diagnostics::defender_census::DefenderCensus;
use crate::r#match::squad::squad::MatchSquad;
use crate::r#match::{FootballEngine, MatchCalibrationStats, MatchResultRaw, RecordingScope};
use crate::mid_run_diag::{CLEAR_REASON_NAMES, ClearDiag, KeeperActionDiag};
use crate::utils::random::engine::RandomEngine;
use crate::{
    MatchRuntime, MatchTacticType, PlayerFieldPositionGroup, PlayerPositionType as Position,
    Tactics,
};
use rayon::prelude::*;
use serde_json::to_vec;
use std::env::var;
use std::hash::{DefaultHasher, Hasher};
use std::time::Instant;

fn squad(id: u32, tactic: MatchTacticType) -> MatchSquad {
    let mut squad = squad_for(
        id,
        100 * id,
        everybody_at(14.0),
        tactic,
        Tactics::new(tactic).positions(),
        false,
    );
    let bench = [
        Position::Goalkeeper,
        Position::DefenderCenterLeft,
        Position::DefenderCenterRight,
        Position::MidfielderCenterLeft,
        Position::MidfielderCenterRight,
        Position::ForwardLeft,
        Position::ForwardRight,
    ];
    squad.substitutes =
        squad_for(id, 100 * id + 11, everybody_at(11.0), tactic, &bench, true).main_squad;
    squad
}

fn play(i: usize, record: bool) -> MatchResultRaw {
    let (a, b) = [
        (MatchTacticType::T442, MatchTacticType::T442),
        (MatchTacticType::T4231, MatchTacticType::T433),
        (MatchTacticType::T352, MatchTacticType::T442),
    ][i / 30];
    let seed = 0x5EA5_0000 + (i % 30) as u64;
    // PlayerBuilder generates traits before play_seeded gets control.
    // Give each fixture the same squad regardless of worker scheduling.
    let (home, away) = RandomEngine::with_country_stream(seed, || (squad(1, a), squad(2, b)));
    let result =
        FootballEngine::<840, 545>::play_seeded(home, away, record, false, false, Some(seed));
    assert_eq!(result.starting_home_tactic, Some(a));
    assert_eq!(result.starting_away_tactic, Some(b));
    result
}

fn describe(i: usize, result: &MatchResultRaw) {
    let r = &result.tally.carries;
    for id in [1, 2] {
        for half in [1, 2] {
            assert!(
                r.segments
                    .iter()
                    .any(|(k, s)| k.defending == id && k.half == half && s.carries > 0)
            );
        }
    }
    assert!(r.peak_frames <= 201);
    let mut stats = MatchCalibrationStats::new();
    stats.record(result);
    let mut tackles = 0;
    let mut clearances = 0;
    let mut box_clearances = 0;
    for player in result.player_stats.values() {
        if player.position_group == PlayerFieldPositionGroup::Defender {
            tackles += player.tackles;
            clearances += player.clearances;
            let zones = &player.zone_stats;
            box_clearances += zones.clearances_own_box + zones.clearances_own_six_yard;
        }
    }
    println!("backs {i} {tackles} {clearances} {box_clearances}");
    println!("reversals {i} {}", r.quick_reversals);
    println!(
        "guard {i} {} {} {} {} {} {} {} {} {} {:.4} {} {} {} {} {}",
        r.duplicate_ticks,
        r.outside_ticks,
        r.exposed_ticks,
        r.box_runner_ticks,
        r.handoffs,
        r.goal_side_backs,
        r.shots,
        stats.goals,
        stats.shots,
        stats.xg_total,
        stats.fouls,
        stats.progressive_carries,
        stats.successful_pressures,
        result.tally.defender_motion.state_changes,
        result.tally.defender_motion.ticks
    );
    for (k, c) in &r.segments {
        for reason in [
            Cause::NoAssignment,
            Cause::LateRead,
            Cause::Refusal,
            Cause::Movement,
        ] {
            if let Some(tick) = c.example_tick[reason as usize] {
                println!("example {i} {reason:?} {tick}");
            }
        }
        println!(
            "slice {i} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {:?}",
            k.defending,
            k.half,
            k.quarter_hour,
            u8::from(k.wide),
            u8::from(k.transition),
            c.carries,
            c.advancing,
            c.forward_ticks,
            c.opportunities,
            c.reachable_ticks,
            c.avoidable_ticks,
            c.unanswered,
            c.answered,
            c.response_ticks,
            c.worst.0,
            c.worst.1,
            c.worst.2,
            c.example_handover.unwrap_or(0),
            c.by_cause
        );
    }
    for line in &r.trace {
        println!("{line}");
    }
}

#[test]
#[ignore = "90 full-length matches with per-side opportunity counts"]
fn carry_batch() {
    let _seed = RandomEngine::hold_seed_for_test(0x5EA5);
    let _recording = RecordingGlobals::lock();
    let selected = var("OF_CARRY_FIXTURE")
        .ok()
        .map(|n| n.parse::<usize>().unwrap());
    assert!(selected.is_none_or(|i| i < 90));
    let start = Instant::now();
    for pair in 0..3 {
        let before = KeeperActionDiag::snapshot();
        let fixtures: Vec<_> = (pair * 30..pair * 30 + 30)
            .into_par_iter()
            .filter(|&i| selected.is_none_or(|pick| pick == i))
            .map(|i| (i, play(i, false)))
            .collect();
        if fixtures.is_empty() {
            continue;
        }
        // The existing keeper counters cover the whole process. Read
        // them only around a completed group in this isolated batch.
        let after = KeeperActionDiag::snapshot();
        println!(
            "keepers {pair} attempts={} gathered={} blocked={} fouls={}",
            after[11] - before[11],
            after[12] - before[12],
            after[13] - before[13],
            after[14] - before[14]
        );
        let mut stats = MatchCalibrationStats::new();
        for (i, result) in fixtures {
            describe(i, &result);
            stats.record(&result);
        }
        if selected.is_none() {
            assert_eq!(stats.matches, 30);
            assert!(
                stats.tally.ball_in_play_ms + stats.tally.dead_ms.iter().sum::<u64>()
                    >= 30 * 5_390_000
            );
            for line in stats.report_lines() {
                println!(
                    "band {pair} {} {:.4} {} {} {}",
                    line.name,
                    line.value,
                    line.accept_min,
                    line.accept_max,
                    line.in_band()
                );
            }
        }
        println!("elapsed {pair} {:?}", start.elapsed());
    }
    let backs = DefenderCensus::snapshot();
    println!(
        "defender challenges [won, missed, foul] block {:?} slide {:?}",
        backs.challenge_outcomes[0], backs.challenge_outcomes[1]
    );
    for (reason, count) in CLEAR_REASON_NAMES.into_iter().zip(ClearDiag::snapshot()) {
        println!("clearance decisions {reason} {count}");
    }
}

fn signature(result: &MatchResultRaw) -> u64 {
    let mut hash = DefaultHasher::new();
    hash.write(&to_vec(result).unwrap());
    hash.finish()
}

#[test]
#[ignore = "three complete recordings of the same fixture"]
fn carry_recording_parity() {
    let _seed = RandomEngine::hold_seed_for_test(0x5EA5);
    let _guard = RecordingGlobals::lock();
    let none = play(0, false);
    let full = play(0, true);
    MatchRuntime::set_recording_scope(RecordingScope::Goals);
    let goals = play(0, true);
    MatchRuntime::set_recording_scope(RecordingScope::Full);
    assert_eq!(none.tally.carries, full.tally.carries);
    assert_eq!(none.tally.carries, goals.tally.carries);
    println!("play signature {:016x}", signature(&none));
    for recorded in [full, goals] {
        assert_eq!(signature(&none), signature(&recorded));
    }
}
