# Match engine calibration

The saved `.dev/match/baselines/realism-200.json` describes a particular engine revision. The following comparison uses three Premier League seasons as an independent reference. The engine is also used for other levels and styles of play, so a league mean is a diagnostic, never a quota for a match.

## Match totals

Each season has 380 fixtures. The last column covers all 1,140 fixtures. Home, draw and away are shares of results.

| Both sides together | 2023/24 | 2024/25 | 2025/26 | Combined |
|---|---:|---:|---:|---:|
| Goals | 3.279 | 2.934 | 2.750 | 2.988 |
| Expected goals | 3.147 | 2.888 | 2.796 | 2.944 |
| Shots | 27.584 | 25.918 | 24.997 | 26.166 |
| Shots on target | 9.868 | 9.100 | 8.374 | 9.114 |
| Corners | 10.837 | 10.297 | 9.997 | 10.377 |
| Fouls | 22.092 | 22.066 | 21.642 | 21.933 |
| Yellow cards | 4.174 | 4.050 | 3.747 | 3.990 |
| Red cards | 0.150 | 0.137 | 0.103 | 0.130 |
| Home wins | 46.1% | 40.8% | 42.6% | 43.2% |
| Draws | 21.6% | 24.5% | 27.4% | 24.5% |
| Away wins | 32.4% | 34.7% | 30.0% | 32.4% |

Source data come from Football-Data's English top division files for [2023/24](https://www.football-data.co.uk/mmz4281/2324/E0.csv), [2024/25](https://www.football-data.co.uk/mmz4281/2425/E0.csv) and [2025/26](https://www.football-data.co.uk/mmz4281/2526/E0.csv). Sum the home and away columns for each fixture and average the sums. Count the three values of `FTR` for the result shares. Expected goals come from the sum of [FotMob team xG](https://www.fotmob.com/leagues/47/stats/season/23685/teams/expected_goals_team/premier-league-trophies-teams) divided by 380 per season. Shot valuation differs between providers.

## Per team per match

Use 760 team appearances per season. FotMob identifies these seasons as [20720](https://www.fotmob.com/leagues/47/stats/season/20720/teams/total_tackle_team/premier-league-trophies-teams), [23685](https://www.fotmob.com/leagues/47/stats/season/23685/teams/total_tackle_team/premier-league-trophies-teams) and [27110](https://www.fotmob.com/leagues/47/stats/season/27110/teams/total_tackle_team/premier-league-trophies-teams). Links in the table identify the corresponding team statistics for the middle season.

| Team measure | 2023/24 | 2024/25 | 2025/26 | Combined |
|---|---:|---:|---:|---:|
| [Tackles](https://www.fotmob.com/leagues/47/stats/season/23685/teams/total_tackle_team/premier-league-trophies-teams) | 17.66 | 17.59 | 16.67 | 17.31 |
| [Interceptions](https://www.fotmob.com/leagues/47/stats/season/23685/teams/interception_team/premier-league-trophies-teams) | 8.30 | 7.94 | 8.28 | 8.17 |
| [Saves](https://www.fotmob.com/leagues/47/stats/season/23685/teams/saves_team/premier-league-trophies-teams) | 3.29 | 3.08 | 2.78 | 3.05 |
| [Clearances](https://www.fotmob.com/leagues/47/stats/season/23685/teams/effective_clearance_team/premier-league-trophies-teams) | 19.46 | 22.91 | 26.98 | 23.12 |
| [Estimated pass attempts](https://www.fotmob.com/leagues/47/stats/season/23685/teams/accurate_pass_team/premier-league-trophies-teams) | 470.5 | 446.7 | 437.0 | 451.4 |
| Pass completion | 82.9% | 83.7% | 82.5% | 83.0% |
| [Estimated cross attempts](https://www.fotmob.com/leagues/47/stats/season/23685/teams/accurate_cross_team/premier-league-trophies-teams) | 17.36 | 17.63 | 18.07 | 17.69 |
| Cross completion | 24.1% | 24.2% | 23.5% | 23.9% |

For counts, use the unrounded season totals. For passes and crosses, divide each club's reported completions per match by its success fraction before averaging over clubs. Rounding in both inputs makes attempts approximate. The combined percentages average the season rates.

### How to interpret the checks

- The 60 club seasons span 13.00–21.50 tackles, 5.92–9.95 interceptions and approximately 322–691 attempted passes per team. The checks use broad ranges of 13–22, 5–11 and 320–700 respectively. They flag large deviations across a batch. They are neither confidence intervals nor limits on individual teams.
- A tackle requires a challenge on the ball. Count credited dispossessions, including a ball knocked loose. Track failed attempts separately. The engine credits a live pass taken under control as an interception. [Opta's event definitions](https://www.statsperform.com/opta-event-definitions/) distinguish stepping into the passing lane from blocking the pass in place. Restarts and crosses can also differ in pass totals. Compare event rates alongside the video and the underlying contacts.
- [Opta's stoppage study](https://theanalyst.com/articles/premier-league-football-time-throw-ins-goal-kicks-substitutions-stats) reports goal-kick waits of 28.3, 29.4 and 30.1 seconds and a throw-in wait of 17.9 seconds in the partial 2025/26 sample. Delays overlap substitutions and treatment. [An earlier study](https://theanalyst.com/articles/guide-to-premier-league-time-wasting) measured just under 55 minutes in play. These figures help diagnose where time goes.
- The seeded harness uses two level-14 teams. The real sample includes mismatches. Report outcome shares and rare events with their sample size. One extra own goal moves a 100-game average by 0.01. The accuracy of a rare-event estimate needs more matches than a typical pass count.

## Repeat the comparison

From `.dev/match`, run the existing release harness with its match logging enabled.

```text
cargo run --release -- stats 100 14 14
cargo run --release -- realism 200
```

The first command includes movement, marking, keeper and possession diagnostics. The second uses the same match seeds as the stored 200-match comparison and exits unsuccessfully when a checked metric is outside its band. Squads are generated before seeding the match, so the exact lineups can vary. Only checked lines enter the pass count. Keep the saved snapshot for historical comparison.

### Results after the movement and possession changes

These are observations from two separate samples with both sides using 4-4-2. Values without a team qualifier combine both sides.

| Measure | 100 matches | 200 seeded matches | Premier League |
|---|---:|---:|---:|
| Goals | 2.720 | 2.710 | 2.988 |
| Expected goals | 2.821 | 2.854 | 2.944 |
| Shots | 26.060 | 25.925 | 26.166 |
| Fouls | 21.420 | 20.305 | 21.933 |
| Tackles per team | 17.285 | 16.613 | 17.308 |
| Interceptions per team | 27.480 | 27.047 | 8.172 |
| Pass attempts per team | 847.345 | 850.317 | ~451 |

The seeded run passed 39 of 58 checks. The earlier run before balancing passed 30 of 55. Both reported another 35 measurements with no threshold. The main discrepancies are high pass volume, frequent interceptions, too few corners and throw-ins, and almost 70 minutes of live play. Outfield players also switch states too often.

In the 100-match sample, four or more players clustered within three metres in 18% of final-third samples, down from 21% in the original 200-match sample. Attackers in the defending third had no defender within three metres in 35% of samples, up from 31%. Track both measurements. Better spacing can still leave attackers free. Distance alone does not measure whether the defender blocked a pass.

## Check skill effects

Use the same formation on both sides. Each command compares one position over six squad draws with three home-and-away pairs per draw. Each pair uses the same match seed for its two legs.

```text
cargo run --release -- gap 36 14 gk
cargo run --release -- gap 36 14 cb
cargo run --release -- gap 36 14 cm
cargo run --release -- gap 36 14 fw
```

The two starting lineups share a player draw for each position. The selected player has a position-specific skill score of 15 on one team and 7 on the other. The remaining players are level 14. These are whole skill profiles. Coaching, the chances created and small samples can all affect the observed difference. For single attributes, use controlled situations such as the first-touch tests in `engine/tests/midfielder_read_tests.rs`.

### Results from the paired comparison

The four comparisons below used 36 matches each with a 4-4-2 on both sides. Each pair alternated home advantage. Player labels in the logs refer to ability. The harness generates adults for both profiles.

| Position | Measure | 15/20 | 7/20 |
|---|---|---:|---:|
| Goalkeeper | Save rate | 70.2% | 59.5% |
| Centre-back | Miscontrols per appearance | 0.92 | 3.61 |
| Central midfielder | Pass completion | 89.9% | 65.0% |
| Forward | Dribble success | 62.7% | 47.3% |

These are examples of the effect of skill on play. They do not establish that the size of the effect is realistic. For example, the two keepers faced 4.75 and 5.42 shots on target per appearance, and the quality of those shots can differ.
