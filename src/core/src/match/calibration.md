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

### Matched movement and tempo check, 27 December 2026

The `carry_batch` test seeds the lineups and the match. I compared commit `d01c82824` with the revised movement, passing and shooting decisions. The same 30 seeds ran once per formation pair, giving 90 full matches per version. Starters were level 14 and substitutes level 11. The pairing means carry equal weight. Goal totals include own goals.

| Measure | Before | After | 4-4-2 vs 4-4-2 | 4-2-3-1 vs 4-3-3 | 3-5-2 vs 4-4-2 |
|---|---:|---:|---:|---:|---:|
| Pass attempts per team | 870.2 | 627.7 | 627.4 | 627.1 | 628.5 |
| Shots | 14.99 | 23.14 | 23.50 | 24.27 | 21.67 |
| Expected goals | 1.73 | 2.77 | 2.71 | 2.88 | 2.72 |
| Goals | 1.86 | 2.42 | 2.37 | 2.53 | 2.37 |
| Minutes in play | 70.62 | 60.88 | 61.00 | 59.37 | 62.28 |

The revised means fall within 40 of 58 checked ranges, up from 30. The scoring mean is sensitive to two lopsided matches. Removing the 8–1 and 7–1 results would give 2.28 goals. Pass attempts still exceed the league mean above. Interceptions remain high at 14.59 per team and corners low at 5.21 per match. The share of eligible runs with no defensive response fell from 8.82% to 4.59%, while the share of box runner time with no opposing outfielder within three metres rose from 9.96% to 18.97%.

For fixtures 0, 30, 31, 32 and 60, I sampled all players at 25 Hz over the first 20 minutes. I measured speed from 0.4-second displacements, differenced consecutive speeds over 0.4 seconds, then averaged player percentiles. Outfield 99th-percentile acceleration fell from 5.82 to 3.46 m/s². Goalkeepers went from 5.87 to 3.23 m/s². The same windows of [Metrica Sports sample games 1 and 2](https://github.com/metrica-sports/sample-data) gave 2.50 and 2.47 for outfielders, 1.59 and 1.49 for goalkeepers. The two examples give context for the remaining gap.

Run the fixture batch from the workspace root with `cargo test -p core --profile fast --features match-logs --lib carry_batch_tests::carry_batch -- --ignored --nocapture`. The local `artifacts/tempo` directory holds the position audit, two interactive replays and the optional test instrumentation.

The separate `realism 200` release run with generated level-14 squads averaged 630.29 passes per team, 28.33 shots, 3.24 xG and 2.95 goals per match. Those measures were inside the existing bands. The overall run returned a failure with 34 of 58 checks inside range. Crosses (15.82), corners (4.99) and fouls (14.99) were low. Interceptions (12.83 per team) and dribble success (65.6%) were high. The generated players differ from the uniform lineups in the paired comparison.

### Matched role and crossing check, 27 December 2026

I repeated the uniform-squad comparison above against `1ce7fecd5` with the same 30 seeds per pairing. The last three columns show the revised engine. The separate movement sample covers all players and substitutes at 25 Hz for 18 complete matches per version. Nine more matched fixtures using 1-3-3-3 cover the sweeper, bringing the movement sample to all 22 positions. The extra games are excluded from the following figures.

| Measure | Before | After | 4-4-2 vs 4-4-2 | 4-2-3-1 vs 4-3-3 | 3-5-2 vs 4-4-2 |
|---|---:|---:|---:|---:|---:|
| Pass attempts per team | 627.7 | 599.4 | 597.2 | 593.6 | 607.5 |
| Shots | 23.14 | 22.04 | 22.33 | 22.47 | 21.33 |
| Expected goals | 2.77 | 2.65 | 2.65 | 2.70 | 2.61 |
| Goals including own goals | 2.42 | 2.20 | 2.07 | 2.30 | 2.23 |
| Crosses | 15.61 | 22.67 | 21.20 | 25.63 | 21.17 |
| Save rate | 71.5% | 72.9% | 74.2% | 71.7% | 72.9% |

During live play, a player's outward velocity fell from over 3 m/s to under 0.5 m/s within 40 ms at a pitch edge 211 times before and four times after anticipatory braking. Wide entries into the keeper's one-on-one state fell from 47 to zero. Entries with the attacker within 16 m of goal went from 25 to 26. The first 20 minutes in the same five fixtures as above still showed high acceleration at the 99th percentile, 3.49 m/s² for outfielders and 3.05 m/s² for keepers.

The opposition received tactical possession for at least 0.2 s while an untouched cross was above 3.1 m on 17 of 59 high crosses before and none of 138 after. The median closest approach by the intended receiver when the ball was playable went from 2.19 m to 1.16 m. Cross completion fell from 33.4% to 24.8%.

The former strike calculation put 386 of 426 sampled shots at or above 38 m/s. The revised sample had none of 392. Median initial horizontal speed was 18.86 m/s for six headers and 28.13 m/s for the other 386 shots. The final 90 matches produced 617 save rolls at a mean 1.982 pitch units per tick, close to the 1.97 used for keeper timing. Keeping the former save probabilities with the new strike speeds had produced 76.5% saves and 1.96 goals per match. Scaling the keeper skill floor and slope together brought saves back into range.

The matched batch met 35 of 58 checked ranges, down from 40. Goals remained below the 2.30 lower bound. Keeper time down fell to 0.41 s. Unanswered carries fell from 4.59% to 4.36%. Uncovered box runner time fell from 74.9 to 64.4 player-seconds per game, while its share of total box runner time rose from 18.97% to 20.76%. The local `artifacts/roles` directory contains the full comparison, all position rows, four interactive replays and the optional test instrumentation.

A separate `realism 100` run from `.dev/match` used a diagnostic build with LTO disabled and generated level-14 squads. Shots (28.19), expected goals (3.36), goals (2.83) and saves (71.2%) were within range. Pass attempts averaged 600.01 per team. The command exited unsuccessfully with 31 of 58 checks in range. Draws (40%), fouls (14.66), corners (5.40), defender distance (9.08 km per 90) and keeper time down (0.44 s) remained outside the bands. These games have no paired baseline.

### Matched pressure and movement check, 27 December 2026

The preceding role and crossing check is the baseline here. I kept its 30 seeds across three formation pairings, including 18 complete matches recorded at 25 Hz per version. Nine extra matches per version covered the sweeper. The comparison uses synthetic matches. A shared seed gives comparable starting conditions, but the plays diverge.

| Measure | Before | After |
|---|---:|---:|
| Encounters within 1.25 m in 18 games | 9,914 | 8,556 |
| Of those, player centres under 45 cm apart | 2,213 | 157 |
| Of those, crossing with possession retained | 225 | 6 |
| Time under 45 cm with established control in 18 games | 482.76 s | 19.36 s |
| Unanswered carries in 90 games | 4.36% | 4.10% |
| Shots per game | 22.04 | 23.83 |
| Goals per game including own goals | 2.20 | 2.31 |
| Passes attempted per team | 599.39 | 576.84 |
| Dribbles attempted per game | 25.39 | 17.18 |
| Dribble success | 63.8% | 52.9% |
| Successful pressures per game | 21.01 | 17.27 |
| Tackles per team | 14.69 | 14.49 |

An encounter follows the same live outfield owner and opponent within reach. A crossing requires the line between them to rotate more than 90 degrees, the carrier to advance across the initial gap and possession to continue. This can include a sharp turn. Three remaining crossings were within 40 ms of the first frame of control. In three others, the ball had an assigned owner without established control. Contact slows the closing component of a standing pair's movement. It does not award possession.

In the first 20 minutes of fixtures 0, 30, 31, 32 and 60, mean player acceleration at the 99th percentile fell from 3.49 to 3.28 m/s² for outfielders and from 3.05 to 2.39 for keepers. These still exceed the two tracking samples above. Over full matches, all 22 positions had lower 99th percentiles. The sweeper played deeper than the median centre-back in 78.7% of sampled defensive play, up from 76.5%. Abrupt stops at a pitch edge rose from four to eleven.

The former parry around the post aimed for a 0.18 s flight even when the keeper had come well off his line. The new speed depends on the incoming pace and the angle of deflection. Across 90 games the ball left the keeper faster than the last recorded horizontal shot speed on 21 of 557 sampled touches before and none of 616 after. The last shot sample can precede contact. In fixture 30 at 37:28, with the movement changes already applied, the same 27.79 m/s shot came off the diving keeper at 37.50 m/s before the parry fix and 22.53 m/s after. Both went for a corner. Keeper time down rose from 0.41 to 0.74 s because the diagnostic now follows the committed dive and excludes the preparation hop. Physical recovery time is unchanged.

Successful pressures require a nearby opponent at pass release and a subsequent regain. Live passes with an opponent closer than 45 cm fell from 74.90 to 1.88 per game. Those with the nearest opponent 45 cm to 1 m away rose from 193.19 to 218.06. These distances precede the pressure cooldown. Unanswered carries fell in every time segment, while the avoidable share of reachable ticks rose from 2.43% to 2.48%. Uncovered box runner time fell from 64.38 to 62.21 player-seconds per game and its share rose from 20.76% to 21.14%.

The matched batch met 39 of 58 checks, up from 35. Resampling the 30 seeds across all three pairings gave exploratory 95% intervals of +0.53 to +3.07 shots and −4.84 to −2.62 successful pressures per game. The change in goals excluding own goals remains uncertain (−0.26 to +0.63). Dribble attempts and pressure wins fell below their target ranges. Corners, fouls and defender distance remained low.

The separate generated-squad run of `realism 100` in `.dev/match` with LTO disabled produced 28.45 shots, 3.44 expected goals and 3.14 goals per game, with 574.3 passes per team. It exited with status 1 because only 34 of 58 checks were in range. The local `artifacts/continuation/report.html` links to the position data, four replays, individual incidents, calibration results and reproduction notes.

### Defender challenges and clearances, 30 December 2026

The comparison used revision `e1769d656` with and without the defender changes. Both runs used the same 30 seeds for each of three formation pairings, with starters at 14 and substitutes at 11. The matches diverge after different decisions. The figures cover both teams.

| Measure | Before | After |
|---|---:|---:|
| Defender standing tackles won / attempted in 90 matches | 1,388 / 2,452 | 1,392 / 2,450 |
| Defender slides won / attempted in 90 matches | 46 / 171 | 100 / 289 |
| Fouls from defender slides in 90 matches | 43 | 50 |
| Credited defender tackles per match | 16.10 | 16.80 |
| Defender clearances per match, including headers | 19.56 | 22.94 |
| Of those, inside the penalty area | 11.64 | 10.06 |
| Fouls per match, all players | 27.20 | 26.99 |
| Shots per match | 22.03 | 20.80 |
| Goals per match including own goals | 2.21 | 2.20 |

A defender keeping pace alongside a runner could spend the duel beyond the 1.25 m standing range while still close enough to play the ball. A slide now covers that opening up to 1.875 m. Both players and the ball must be within reach. A win can knock the ball free. Credited tackles also include other changes of possession, so the two challenge rows alone do not give the total.

The extra clearances came outside the box. Defenders can now read an approaching challenge and clear earlier if no safe pass is available. Resampling the 30 seeds across all three pairings gave a 95% interval of +2.00 to +4.72 defender clearances per match. The effect on total defender tackles is less certain (−0.46 to +1.82).

For the flight check, a temporary trace followed kicks from the defender clearing state in the defending half through the first bounce, intervening touch or exit from play. It excluded headers, passes to a named teammate and miscues. The median distance across the ground rose from 30.0 to 39.8 m. The number reaching the other half during this flight rose from 2 of 1,078 to 133 of 1,335. Under immediate pressure, 132 of 382 clean kicks crossed halfway after the change. A wide clearance can reach safety without crossing halfway.

Run `cargo test -p core --profile fast --features match-logs --lib carry_batch_tests::carry_batch -- --ignored --nocapture` to repeat the match comparison. The `backs` rows give the fixture number, defender tackles, clearances and clearances inside the box. The summary separates standing and sliding attempts, then reports clearance decisions by reason.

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
