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

#[test]
fn accelerated_legs_obey_the_same_period_decisions_and_participation_limits() {
    use crate::r#match::{MatchRules, MatchState, MatchTie, StateManager};
    let home = with_bench(rated(1, 100, 120), 150);
    let away = with_bench(rated(2, 200, 120), 250);
    let mut counted = [0; 3];
    for seed in 0..64 {
        for tie in [
            MatchTie::FirstLeg,
            MatchTie::ReturnLeg {
                first_home: 2,
                first_away: 1,
                goals: (2, 0),
                extra_time: true,
            },
            MatchTie::ReturnLeg {
                first_home: 2,
                first_away: 1,
                goals: (1, 0),
                extra_time: false,
            },
        ] {
            let mut cfg = MatchEngineConfig::seeded(seed);
            cfg.environment.tie = Some(tie);
            cfg.environment.rules = Some(MatchRules::classic());
            let raw = StubMatch::new(&home, &away, &cfg).play();
            let score = raw.score.as_ref().unwrap();
            let regulation = Score::new(1, 2);
            for goal in score
                .details
                .iter()
                .filter(|e| e.stat_type == MatchStatisticType::Goal && e.time < 90 * 60_000)
            {
                let stint = raw
                    .participation
                    .stints
                    .iter()
                    .find(|s| {
                        s.player_id == goal.player_id && (s.from_ms..s.to_ms).contains(&goal.time)
                    })
                    .unwrap();
                if stint.team_id == 1 {
                    regulation.increment_home_goals();
                } else {
                    regulation.increment_away_goals();
                }
            }
            let mut manager = StateManager::new();
            for state in [
                MatchState::FirstHalf,
                MatchState::HalfTime,
                MatchState::SecondHalf,
            ] {
                assert_eq!(manager.next_period(&regulation, Some(tie)), Some(state));
            }
            let next = manager.next_period(&regulation, Some(tie));
            assert_eq!(
                raw.match_time_ms == 120 * 60_000,
                next == Some(MatchState::ExtraTimeFirst)
            );
            assert_eq!(score.had_shootout(), tie.deciding() && tie.level(score));
            counted[usize::from(next.is_some()) + usize::from(score.had_shootout())] += 1;
            for s in &raw.participation.stints {
                let minutes = (s.to_ms - s.from_ms) / 60_000;
                assert_eq!(
                    u64::from(raw.player_stats[&s.player_id].minutes_played),
                    minutes
                );
            }
            for team in [1, 2] {
                assert!(
                    raw.substitutions
                        .iter()
                        .filter(|s| s.team_id == team)
                        .count()
                        <= 3
                );
            }
        }
    }
    assert!(counted.iter().all(|n| *n > 0));
}
