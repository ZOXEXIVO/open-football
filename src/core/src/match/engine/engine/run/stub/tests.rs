use super::*;
use crate::r#match::engine::tests::stub_tests::{rated, with_bench};

#[test]
fn later_goals_cannot_change_an_earlier_substitution() {
    let home = with_bench(rated(1, 100, 120), 150);
    let away = with_bench(rated(2, 200, 120), 250);
    let minute = 60_000;
    let level = [15 * minute];
    let ahead_late = [15 * minute, 89 * minute, 90 * minute];
    let behind_late = [15 * minute, 88 * minute, 90 * minute];
    let mut exercised = 0;
    for seed in 1..=64 {
        for carry in [-1, 0, 1] {
            let mut config = MatchEngineConfig::seeded(seed);
            config.environment.first_leg_lead = carry;
            let changes = |timelines: [&[u64]; 2]| {
                let game = StubMatch::new(&home, &away, &config);
                let mut raw = MatchResultRaw::with_match_time(90 * minute);
                game.stints(true, 90 * minute, timelines, &mut raw);
                raw.substitutions
                    .into_iter()
                    .filter(|s| s.match_time_ms < 88 * minute)
                    .map(|s| (s.player_out_id, s.player_in_id, s.match_time_ms))
                    .collect::<Vec<_>>()
            };
            let expected = changes([&level, &level]);
            assert_eq!(
                expected,
                changes([&ahead_late, &level]),
                "seed {seed}, carry {carry}"
            );
            assert_eq!(
                expected,
                changes([&level, &behind_late]),
                "seed {seed}, carry {carry}"
            );
            exercised += expected.len();
        }
    }
    assert!(exercised > 192);
}
