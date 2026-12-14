# Ability and Potential calibration

The two comparisons answer different questions. The replay holds each player's evidence fixed to measure forecast quality. The season runs let decisions affect appearances, development and future records.

## Frozen public evidence

The baseline run at `7d39f26af` with census instrumentation recorded public opinions on 30 January 2027. The revised estimator saw only the records available by that date. Thresholds, weights and observer settings stayed fixed during evaluation.

The sample takes players with an ID divisible by 16 and dated club evidence and excludes mixed international records. Of 5,826 players, 1,001 had no later club appearance on file and 2,842 had insufficient comparable rated minutes or context in at least one period. The remaining 1,983 supplied the pairs below. Missing follow-up carries no penalty.

| Measure | Pairs | Baseline public | Revised public | Skilled observer | Less skilled observer |
| --- | --- | --- | --- | --- | --- |
| Later grade | 33,632 | 71.47% | 72.10% | 72.17% | 68.50% |
| Later duty actions | 33,590 | 68.43% | 71.17% | 71.25% | 66.73% |
| Grade improvement | 7,450 | 45.85% | 51.07% | 51.07% | 50.63% |
| Duty action improvement | 7,451 | 45.15% | 48.67% | 48.46% | 50.05% |

Each percentage is the share of pairs ordered correctly. The revised public model improved on the baseline in all four comparisons. **Short-term improvement remains close to chance.** The less skilled observer did better on change in duty actions. Several pairs share the same players, so these percentages describe the sample. A season gives limited evidence about career peaks.

- Each player needs 270 rated minutes in the primary position group on both sides of the cutoff. Pairs share a position group and duty. In each period their majority youth status must agree, their minutes must be within a factor of two and their minutes-weighted competition standing must be within 400 points.
- The grade is minutes-weighted. The action measure uses save rate for keepers. Outfield counts per 90 use recoveries, blocks and successful pressures less errors for defence, progression plus twice chances created plus assists for support, and non-penalty goals plus assists plus one quarter of shots on target and completed crosses for attack.
- The comparison uses unrounded levels. For improvement it uses projected headroom with a maximum earlier grade gap of 0.20. It excludes tied outcomes and missing predictions across all four columns and gives tied predictions half credit.
- Judging accuracy was 0.95 and 0.20 with otherwise neutral profiles and seed 17. In a separate controlled check of 64 left-backs, the skilled observer had a lower Brier score for reaching level 97 in the later match (0.0386 vs 0.0573) and smaller mean squared level error (1.56 vs 44.20).

Public Ability occupied **eight bands** in the replay, up from six. Potential occupied **nine**, up from six. Missing Ability stayed at 360 and missing Potential fell from 3,678 to 2,572. The revised display starts at one star for a known estimate. Half-star increases begin at position-adjusted levels 55, 70, 85, 100, 115, 135, 155 and 175. The selection and ranking comparisons retain differences within bands.

## Two seasons with live decisions

Both runs use the shipped database, generation date 1 August 2026, seed 17, 32 workers, 365 days and the match stub. Counts cover active team rows. The opening totals already differ by 23 players. The replay above provides the like-for-like comparison.

| Date | Run | Rows | Ability firm | Provisional | Missing | Mean confidence | Potential firm | Provisional | Missing | Mean confidence |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 2026-08-01 | Baseline | 95,342 | 0 | 95,342 | 0 | 0.0% | 0 | 95,342 | 0 | 0.0% |
| 2026-08-01 | Revised | 95,365 | 0 | 95,365 | 0 | 0.0% | 0 | 95,365 | 0 | 0.0% |
| 2027-01-30 | Baseline | 108,899 | 26,305 | 82,594 | 0 | 40.9% | 4,381 | 104,518 | 0 | 10.3% |
| 2027-01-30 | Revised | 108,714 | 18,488 | 90,226 | 0 | 28.3% | 7,876 | 100,838 | 0 | 16.3% |
| 2027-08-01 | Baseline | 112,772 | 40,358 | 70,990 | 1,424 | 44.4% | 3,424 | 99,360 | 9,988 | 8.9% |
| 2027-08-01 | Revised | 113,623 | 24,207 | 89,381 | 35 | 30.8% | 5,362 | 108,029 | 232 | 18.9% |

Mean confidence uses known fields and the integer percentages shown on the page. A provisional opinion can include a coach’s first impression. The following counts compare known readings on consecutive dates. Gap percentages use only rows with both fields known on that date.

| Date | Run | Ability down / same / up | Potential down / same / up | Equal stars | Potential at least one star higher |
| --- | --- | --- | --- | --- | --- |
| 2027-01-30 | Baseline | 12,883 / 39,092 / 36,774 | 17,458 / 38,901 / 32,390 | 63.3% | 6.1% |
| 2027-01-30 | Revised | 11,266 / 18,981 / 58,408 | 17,072 / 20,238 / 51,345 | 70.2% | 6.6% |
| 2027-08-01 | Baseline | 12,456 / 86,580 / 5,313 | 18,068 / 66,721 / 12,097 | 65.3% | 5.7% |
| 2027-08-01 | Revised | 18,156 / 72,721 / 15,664 | 25,912 / 63,900 / 16,540 | 73.7% | 5.1% |

### Final distributions

| Run | Field | 0 | 0.5 | 1 | 1.5 | 2 | 2.5 | 3 | 3.5 | 4 | 4.5 | 5 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Baseline | Ability | 1 | 3 | 50 | 4,346 | 42,956 | 60,864 | 3,114 | 14 | 0 | 0 | 0 |
| Baseline | Potential | 0 | 0 | 2 | 737 | 18,551 | 61,557 | 20,706 | 1,225 | 6 | 0 | 0 |
| Revised | Ability | 0 | 0 | 6,216 | 27,118 | 29,285 | 22,278 | 17,229 | 9,129 | 2,210 | 123 | 0 |
| Revised | Potential | 0 | 0 | 3,150 | 19,095 | 29,394 | 26,300 | 20,535 | 11,660 | 2,994 | 260 | 3 |

The next table counts occupied half-star bands for Ability and Potential. It also shows how much known Ability remains concentrated at 2 or 2.5 stars. Example squads include the parent club’s view of its loanees. League groups use reputation below 4,000, from 4,000 to 7,499, and 7,500 or higher. Youth teams are grouped separately.

| Group | Baseline rows | Bands A / P | A at 2 or 2.5 | Revised rows | Bands A / P | A at 2 or 2.5 |
| --- | --- | --- | --- | --- | --- | --- |
| all | 112,772 | 8 / 7 | 93.2% | 113,623 | 8 / 9 | 45.4% |
| Goalkeeper | 11,849 | 8 / 7 | 88.7% | 11,747 | 8 / 9 | 33.7% |
| Defender | 43,828 | 6 / 6 | 94.0% | 44,521 | 8 / 8 | 44.4% |
| Midfielder | 41,644 | 6 / 6 | 94.9% | 41,842 | 8 / 8 | 49.3% |
| Forward | 15,451 | 5 / 5 | 90.0% | 15,513 | 8 / 8 | 46.6% |
| lower | 22,179 | 5 / 6 | 98.3% | 23,141 | 7 / 8 | 74.4% |
| middle | 35,004 | 7 / 6 | 95.3% | 33,567 | 8 / 9 | 37.3% |
| top | 6,445 | 5 / 5 | 85.4% | 5,927 | 8 / 9 | 15.7% |
| youth | 49,144 | 7 / 7 | 90.4% | 50,988 | 7 / 8 | 41.0% |
| u19 | 38,492 | 7 / 7 | 89.3% | 38,260 | 7 / 8 | 38.3% |
| 19-22 | 33,790 | 6 / 6 | 96.5% | 34,143 | 8 / 9 | 53.8% |
| 23-29 | 30,262 | 7 / 5 | 94.8% | 30,511 | 8 / 9 | 47.7% |
| 30+ | 10,228 | 5 / 5 | 92.6% | 10,709 | 8 / 8 | 37.5% |
| palermo | 36 | 3 / 3 | 88.9% | 33 | 5 / 4 | 12.1% |
| real-madrid | 21 | 3 / 3 | 23.8% | 20 | 5 / 5 | 10.0% |
| palermo-u18 | 21 | 3 / 4 | 95.2% | 21 | 4 / 4 | 52.4% |
| real-madrid-u18 | 12 | 2 / 4 | 100.0% | 17 | 4 / 4 | 52.9% |

The counts, confidence totals and band distributions reconcile for all 218 dated segments in each run. At the final snapshot, 52 combinations of position, competition and age had at least 50 rows each. In those groups, the largest share in one Ability band fell from 93.1% to 59.7%. The most concentrated revised group was midfielders under 19 in lower leagues. Lower leagues still cluster around two stars, consistent with the senior starter standard at those competition levels.

Palermo and Real Madrid together went from 53 of 57 first-team rows at 2.5 or 3 stars to 18 of 53. Each senior team occupied five Ability bands and each U18 team occupied four. Real Madrid U18 had no opening rows. The example names only select census rows. No club or player has a guaranteed rating.

**Equal stars remain common.** In the two senior examples, 48 of 53 revised rows had the same stars in both fields. A flat or falling trend projects to today's level. A positive estimate can also remain in the same half-star band. The public sample from the revised season had 3,131 known projections, including 1,578 with positive headroom. The full season produced three five-star Potential readings and no five-star Ability. The controlled campaigns reach all nine bands for both fields at every position group. The highest current band requires sustained high-quality senior play.

### Decisions and runtime

The plan table counts active rows with a plan entry and averages their promised share of minutes within each role. The following table compares actual appearances and recruitment activity.

| Role | Baseline | Mean share | Revised | Mean share |
| --- | --- | --- | --- | --- |
| Cornerstone | 13,718 | 75.2% | 13,105 | 77.7% |
| Starter | 37,424 | 76.8% | 39,888 | 78.3% |
| Rotation | 28,120 | 30.1% | 30,935 | 29.2% |
| Cup keeper | 2,467 | 12.5% | 2,708 | 11.8% |
| Succession heir | 815 | 14.8% | 333 | 18.6% |
| Development pathway | 725 | 27.3% | 84 | 21.0% |
| Cover | 14,215 | 15.0% | 15,484 | 9.3% |
| Shop window | 14,677 | 33.9% | 10,497 | 32.1% |
| Outside plans | 261 | 0.0% | 274 | 0.0% |

| Outcome | Baseline | Revised |
| --- | --- | --- |
| Season runtime | 2,078.2 s | 2,642.1 s |
| Matches | 65,745 | 65,745 |
| Sheets | 130,882 | 130,882 |
| Keeper starts | 130,882 | 130,882 |
| Keeper changes on consecutive sheets | 27,429 | 24,816 |
| Top-tier most-used keeper start share | 86.419% | 92.094% |
| Top-tier first keeper in cups | 20.397% | 40.205% |
| Top-tier leading eleven start share | 73.137% | 77.038% |
| League substitutes per team, tiers 1 and 2 | 2.982 | 2.983 |
| League changes between league fixtures, tier 1 | 2.579 | 1.859 |
| Goals per match | 2.775 | 2.783 |
| Eligible selections aged 21 or younger | 1,862,295 | 1,828,244 |
| Starts aged 21 or younger | 789,313 (42.38%) | 781,627 (42.75%) |
| Sub appearances aged 21 or younger | 225,158 | 229,104 |
| Sub minutes aged 21 or younger | 4,137,159 | 4,224,801 |
| Start on next eligible sheet after coming on | 28.32% | 25.48% |
| 2027-01-30 reports | 135,728 | 167,033 |
| Strong Buy / Buy / Consider | 86,251 / 33,051 / 16,426 | 118,506 / 47,972 / 555 |
| Shortlists | 11,180 | 10,897 |
| 2027-08-01 reports | 117,246 | 146,074 |
| Strong Buy / Buy / Consider | 76,630 / 27,537 / 13,079 | 104,080 / 41,978 / 16 |
| Shortlists | 12,680 | 13,651 |

### Interpreting the changes

- **Development plans became rarer.** A player behind a starter now needs more than eight confidence-weighted points of growth to earn the development role through the depth chart. In the revised season's public sample, 424 players cleared eight points before confidence weighting and 116 cleared it afterwards. A manager’s actual decision also uses the specific duty, private evidence and incumbent. The chance of starting when eligible for players aged 21 or younger stayed close to baseline, while their chance of starting after a substitute appearance fell.
- **Scouts issued many more positive reports.** A report already has to clear the brief's minimum. An immediate candidate at the minimum qualifies for Buy. For development, a known projection now clears the current-level floor. In the original public sample 551 of 2,148 known projections were below current level. All 3,131 known projections in the revised season’s public sample met the floor. This removes one route to Consider. A weak individual outing or an unsupported projection can still leave a candidate at Consider. The report totals count dated opinions, so they can include several on one player. Shortlists still require separate decisions and permission to proceed.
- **Rotation fell.** Across top-tier clubs, each club's most-used keeper averaged 92.1% of starts, above the existing 77.5–83% reference range. Changes entering a domestic cup fell from 4.99 to 3.08 per sheet and changes on four days’ rest or less from 4.87 to 2.84. Eleven of 18 season diagnostics fell outside their reference bands, up from seven. These are descriptive checks. No rating thresholds were adjusted after seeing these outcomes.
- **The measured run took 27.1% longer.** The timers include sampling and evidence output and exclude compilation before the test starts. Both runs overlapped other builds or tests. These measurements include machine load and different recruitment workloads. They cannot isolate the estimator’s cost.

The season run used the frozen decision code. A subsequent lookup fix handles a stale training assignment after a coach leaves. That fallback only applies where the earlier lookup would have panicked. Both seasons completed without such a panic.

## Reproduce the checks

Run the ignored census in its own process. It installs world-level observer hooks. The OpenSpec change’s `calibration` folder contains the baseline instrumentation patch for `7d39f26af`, run summaries, snapshot tables by group and hashes of the two evidence files. The generated JSONL files stay in the local `target` directory.

For a new baseline, apply `baseline.patch` to a separate checkout of that revision, set `OF_RATING_SAMPLE` to an absolute path for `ratings-before.jsonl`, and run the first test below there. The patch only adds the census and its serialization and display adapters. Preserve the resulting file for the paired test. Running both comparisons on the revised model would discard the original opinions.

From the revised workspace in PowerShell, with the baseline file available at `target/ratings-before.jsonl`, run

```powershell
$env:OF_CENSUS_DAYS = '365'
$env:OF_RATING_SAMPLE = 'target/ratings-after.jsonl'
cargo test -p open_football --profile fast --features match-stub shipped_world_selection_census -- --ignored --nocapture
$env:OF_RATING_SAMPLE = 'target/ratings-before.jsonl'
cargo test -p open_football --profile fast --features match-stub replay_rating_forecasts -- --ignored --nocapture
cargo test -p core --lib calibrated_forecasts_are_scored_against_later_football -- --nocapture
cargo test -p core --profile fast --lib controlled_selection_replay -- --ignored --nocapture
```

The optimized full-engine replay ran seeds 1701 through 1732 with one and 32 workers. Team sheets, late changes, scores, minutes, scouting readings and subsequent lineups agreed across worker counts. On the observed team, 351 appearances changed public level by more than 0.1 points when only the assessed duty switched from defend to support.
