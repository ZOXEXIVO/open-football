//! Run the full match loop on one thread without the diagnostic censuses.
//! `cargo test -p core --release --lib timed_seeded_matches -- --ignored --nocapture`
//! Set OF_PHASE_PROF=1 for a phase breakdown. Leave it unset for timing.

use super::kickoff_tests::{everybody_at, squad_with};
use crate::r#match::FootballEngine;
use serde_json::to_vec;
use std::hash::{DefaultHasher, Hasher};
use std::time::{Duration, Instant};

#[test]
#[ignore = "eight full matches for comparing optimized builds"]
fn timed_seeded_matches() {
    let mut total = Duration::ZERO;
    const MATCHES: u32 = 8;
    for i in 0..MATCHES {
        let level = [14.0, 9.0, 16.0, 12.0][i as usize % 4];
        let team = |id| {
            let mut squad = squad_with(id, id * 100, everybody_at(level));
            if i % 2 == 1 {
                let reserves = squad_with(id, id * 100 + 11, everybody_at(level - 2.0));
                squad.substitutes = reserves.main_squad.into_iter().take(7).collect();
            }
            squad
        };
        let (home, away) = (team(1), team(2));
        let seed = 0x9E37_79B9_7F4A_7C15u64.wrapping_mul(u64::from(i + 1));
        let start = Instant::now();
        let result =
            FootballEngine::<840, 545>::play_seeded(home, away, false, false, false, Some(seed));
        let elapsed = start.elapsed();
        total += elapsed;

        // Compare all serialized match statistics between builds on the
        // same toolchain. Keep serialization outside the timed interval.
        let mut hash = DefaultHasher::new();
        hash.write(&to_vec(&result).unwrap());
        println!("fixture {i}  {elapsed:.3?}  result {:016x}", hash.finish());
    }
    println!("mean per match {:.3?}", total / MATCHES);
}
