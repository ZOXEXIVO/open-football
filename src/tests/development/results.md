# Player development results

The largest improvement was in players who previously made no progress at all. Across [31,998 regular player-years matched in two four-season worlds](#regulars-in-both-worlds), the count with a completely unchanged technical or goalkeeper skill set fell from **1,796 to 553**. The number with a higher displayed rating rose more slowly, from **4,770 to 5,138**.

- In [ideal careers](#can-a-player-actually-reach-pa), 198 of 216 reached their potential, up from zero. [A smaller club](#club-size-and-regular-football) can be a better fit than a stronger league or a place on the bench.
- With [real starting skills and hypothetical PA 200](#giving-real-starting-profiles-a-hypothetical-pa-of-200), 328 of 381 outfielders and 23 of 23 keepers who began without a 16 earned one by 22 under good coaching with regular starts.
- Large gains remained rare in an ordinary world. Only 19 of 5,551 young players with at least 5,400 senior minutes gained four points in a single skill. [The world still has too few young regulars and too few players close to high potential](#world-balance-still-needs-attention).

Reproduce the measurements with [the census commands and run settings](README.md). The comparison reads raw skill values and their displayed integer parts independently. An increase in current ability (CA) can reflect another skill or the correction of a recorded value. It is insufficient evidence of technical progress.

## Controlled comparison

The five countries supplied 7,553 recorded squad players aged 17–22 with at least 15 points of potential (PA) above skill-derived CA. The threshold comparison omits 38 selected skills already at 18 or higher. Each row uses the same 6,677 outfield players or 838 keepers, each tracked on the most heavily weighted present attribute in the relevant family. Each player gets 34 full matches at their own standard and 52 weekly sessions per year.

| Rules | Outfield ≥0.10 in year 1 | Keeper ≥0.10 in year 1 | Outfield ≥0.25 by year 4 | Keeper ≥0.25 by year 4 |
| --- | ---: | ---: | ---: | ---: |
| Original | 69.63% | 52.86% | 92.23% | 75.89% |
| Fit the mature profile | 69.88% | 49.76% | 95.33% | 74.82% |
| Also credit opening strengths | 82.09% | 75.06% | 98.26% | 89.98% |
| Also let training use 25% of earned room (trial) | 84.71% | 75.18% | 98.28% | 89.98% |
| Require an initial gap of 0.35 and use 3% in training (trial) | 74.18% | 64.68% | 97.57% | 89.86% |
| Opening strengths by position and 3% practice share | 82.30% | 75.06% | 98.26% | 89.98% |
| Also apply recent training in matches | 82.30% | 75.18% | 98.26% | 89.98% |

All 7,553 opening IDs, ages, positions, scores, recorded abilities, selected keys and initial values matched across stages. The final build was `b2c620046f61b661`. Practice in this comparison directly targets the selected skill. Changing the mix of repetitions in squad drills only affects the season simulations.

The 25% trial let the centre-back who spent his career in the youth league finish too close to a senior regular. Four bench seasons also cost too little. Applying the same early correction to every skill made low- and high-potential strikers diverge too far in the share of their peak retained at 35. A hard minimum gap of 0.35 passed the career tests but left 138 outfield and 22 keeper skills completely flat after a year.

The final rule lets strengths priced at or above the opening position’s average positive weight follow the fraction of remaining development earned. For secondary strengths the fourth power of that fraction opens the room more gradually. A skill can always use its ordinary ceiling if higher. The initial weights used to distinguish the two paths stay fixed. Only the player’s work turns room into an increase. Sessions can use 3% of the extra room earned in matches. Recent training improves the effectiveness of match work as a player accumulates experience. The potential budget and retention curves stay in force.

### Median gain in year one

| Work | Outfield before | Outfield after | Keeper before | Keeper after |
| --- | ---: | ---: | ---: | ---: |
| Practice alone | 0.1051 | 0.1125 | 0.0000 | 0.0362 |
| Practice and 15 minutes | 0.1270 | 0.1289 | 0.0076 | 0.0535 |
| Matches alone, 90 minutes | 0.2930 | 0.2896 | 0.1464 | 0.2400 |
| Practice and 90 minutes | 0.3215 | 0.3153 | 0.1464 | 0.2401 |
| Double practice and 90 minutes | 0.3307 | 0.3236 | 0.1464 | 0.2405 |

The outfield median fell slightly while the group below 0.10 shrank. The final comparison had zero completely flat selected skills under the full workload. Previously 964 outfielders and 320 keepers were flat in year one, including 29 and 62 already at or above the selected mature target. No such starting targets remained in this sample after fitting. These results concern players selected for remaining potential. A player already at a mature target in play can still be blocked.

| Practice and 90 minutes | 95th percentile before → after | Maximum before → after | Number gaining a whole rating before → after |
| --- | ---: | ---: | ---: |
| Outfield year 1 | 2.405 → 2.406 | 5.207 → 5.208 | 2,550 → 2,648 |
| Keeper year 1 | 2.311 → 1.901 | 4.665 → 4.671 | 258 → 271 |
| Outfield year 4 | 4.268 → 4.255 | 7.900 → 7.902 | 4,743 → 4,989 |
| Keeper year 4 | 3.872 → 3.482 | 6.906 → 6.911 | 557 → 653 |

## Daily career grid

The daily simulation covers ages 18 through 36 inclusive with the corrected snapshot labels. These examples show CA divided by PA for an average club, PA 150 and character 12. Both runs use the same starting profiles.

| Regular starter | Age 21 before → after | Age 24 before → after | Age 30 before → after | Age 35 before → after | Age 36 before → after |
| --- | ---: | ---: | ---: | ---: | ---: |
| Keeper | .733 → .747 | .827 → .840 | .920 → .927 | .900 → .900 | .880 → .880 |
| Centre-back | .800 → .807 | .873 → .873 | .953 → .953 | .900 → .900 | .880 → .880 |
| Central midfielder | .800 → .800 | .873 → .873 | .940 → .940 | .847 → .847 | .813 → .813 |
| Striker | .813 → .813 | .880 → .880 | .940 → .940 | .840 → .840 | .800 → .800 |

At 24 a keeper starting every game reached .840, rotation .793, youth .773, substitute .733 and unused .673. At 33 the regular keeper still held .927. The existing career tests passed for role identity, potential, early and late development, minutes, loans, injuries, ageing and source attribution. The six-match tests separately check a midfielder’s first touch and a keeper’s reflexes, including zero-minute controls. The focused suites passed 196 active tests with default features and 222 with `match-stub` including the 25 stub tests. The ignored career grid, peak and PA 200 tables also completed.

## Observation cost

Four separate 14-day runs used Denmark, seed 17 and four workers. Each processed the same 48 fixtures. Within each build the closing signatures agreed between the annual observer and detailed training observation. These short measurements were taken on a shared machine and include variation from concurrent builds and replays.

| Build and observer | Seconds elapsed | Seconds in simulation | Peak sampled resident MB | Decision signature |
| --- | ---: | ---: | ---: | --- |
| Original, annual | 3.64 | 3.53 | 629 | `5df0c7a11665f203` |
| Original, detailed | 5.08 | 3.59 | 629 | `5df0c7a11665f203` |
| Final, annual | 2.68 | 2.59 | 643 | `a37d72dff457acc8` |
| Final, detailed | 4.02 | 2.59 | 647 | `a37d72dff457acc8` |

The player struct grew from 6,680 to 6,712 bytes on this build. Players with an opening strength ahead of its ordinary ceiling can also have a separate 120-byte allocation. The detailed runs spend extra time writing per-player observations. The annual runs retain the same lineup and season bookkeeping.

## Four seasons in Denmark, Germany and Switzerland

Each of the three runs per country completed 1,461 days without a missing result, unknown stint or failed continent. Annual and appearance changes reconciled with the five family sources to within 0.0001. Each set of three countries produced 9,088 fixtures. The `base` and `final` rows use the original seeds. The `repeat` rows use seed 43. All three sets had identical opening profiles in each country. The simulations used an active working tree with other work on loans in progress. Selection and subsequent moves can differ. The controlled comparison isolates the development inputs.

### What changes between appearances

Each cell gives **base / final / repeat**. Pairs are qualifying appearances at most 14 days apart. Flat means the entire relevant family was unchanged. A visible rise means at least one displayed value increased. Both measures include all work since the previous appearance. Day and match-only ledger values are available separately. The annual columns include all tracked players, including free agents. Blocked means work was observed with no opening room in the family. The ceiling may move during the year. No family observation in this table had unknown exposure.

| Age and group | Pairs | Flat % | Visible rise % | Annual observations | No work % | Blocked % |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| U17 OF | 77 / 37 / 27 | 7.8 / 0.0 / 11.1 | 2.6 / 2.7 / 11.1 | 9356 / 9389 / 9351 | 0.0 / 0.0 / 0.0 | 2.2 / 0.5 / 0.6 |
| U17 GK | 11 / 1 / 1 | 0.0 / 0.0 / 0.0 | 9.1 / 0.0 / 0.0 | 770 / 753 / 755 | 0.0 / 0.0 / 0.0 | 4.0 / 0.1 / 0.1 |
| 17-22 OF | 9693 / 8305 / 7916 | 19.2 / 1.3 / 1.1 | 2.2 / 2.7 / 2.2 | 10070 / 10053 / 10146 | 10.5 / 10.6 / 10.7 | 9.5 / 4.6 / 4.7 |
| 17-22 GK | 720 / 582 / 592 | 15.7 / 0.0 / 0.0 | 1.9 / 3.3 / 3.7 | 1063 / 1066 / 1033 | 15.1 / 15.4 / 14.9 | 7.9 / 3.9 / 3.9 |
| 23-29 OF | 32403 / 33700 / 33733 | 8.8 / 2.9 / 2.7 | 0.6 / 0.8 / 0.7 | 9253 / 9164 / 9219 | 53.0 / 53.4 / 53.7 | 10.5 / 3.5 / 3.7 |
| 23-29 GK | 4211 / 3996 / 4204 | 29.7 / 2.4 / 2.4 | 0.5 / 1.1 / 1.3 | 915 / 922 / 913 | 56.1 / 56.3 / 56.4 | 17.6 / 6.7 / 6.5 |
| 30+ OF | 18046 / 17899 / 18041 | 1.0 / 0.5 / 0.5 | 1.3 / 1.4 / 1.3 | 9240 / 9270 / 9320 | 83.1 / 83.5 / 83.5 | 3.9 / 2.3 / 2.3 |
| 30+ GK | 3515 / 3850 / 3686 | 10.6 / 5.1 / 5.3 | 0.4 / 0.3 / 0.4 | 1000 / 1013 / 1000 | 71.8 / 72.5 / 73.1 | 10.0 / 5.1 / 5.4 |

Ratings are still shown as whole numbers. At ages 23–29, raw stalls between outfield appearances fell from 8.8% to 2.9% while visible increases rose only from 0.6% to 0.8%. Keepers of the same ages went from 29.7% to 2.4% flat. Small age groups vary with selection and repeated observations of the same people.

### Regular player-years

OF covers 14 outfield technical skills and GK covers 13 goalkeeper skills. The year columns give **regular years / completely flat / at least one visible rise**. Net is the median annual sum of raw changes over the family. Declines count years with a negative sum. The last column gives **players regular in all four seasons / those with a visible rise in at least one year**, grouped by age at the first snapshot. An omitted group had zero regular years. No under-17 keeper met the minutes threshold.

| Run, age and group | Year 1 | Years 2–4 | Net | Declines | Four-year regulars |
| --- | ---: | ---: | ---: | ---: | ---: |
| base 17-22 OF | 111 / 16 / 21 | 206 / 13 / 55 | 0.545 | 0 | 30 / 14 |
| base 17-22 GK | 9 / 3 / 1 | 16 / 1 / 5 | 0.383 | 0 | 5 / 2 |
| base 23-29 OF | 225 / 19 / 17 | 807 / 39 / 60 | 0.382 | 61 | 61 / 10 |
| base 23-29 GK | 39 / 16 / 0 | 106 / 12 / 12 | 0.329 | 0 | 32 / 6 |
| base 30+ OF | 75 / 0 / 0 | 410 / 1 / 4 | -0.499 | 443 | 9 / 0 |
| base 30+ GK | 19 / 2 / 0 | 85 / 3 / 3 | 0.078 | 35 | 11 / 0 |
| final U17 OF | — | 1 / 0 / 1 | 0.622 | 0 | 0 / 0 |
| final 17-22 OF | 93 / 1 / 22 | 167 / 2 / 55 | 0.659 | 0 | 28 / 18 |
| final 17-22 GK | 8 / 0 / 1 | 9 / 0 / 3 | 0.686 | 0 | 2 / 2 |
| final 23-29 OF | 240 / 7 / 21 | 862 / 13 / 88 | 0.420 | 47 | 76 / 12 |
| final 23-29 GK | 37 / 2 / 2 | 98 / 1 / 18 | 0.758 | 0 | 27 / 7 |
| final 30+ OF | 90 / 0 / 0 | 394 / 0 / 6 | -0.486 | 435 | 15 / 0 |
| final 30+ GK | 24 / 2 / 0 | 95 / 0 / 4 | 0.082 | 46 | 16 / 0 |
| repeat 17-22 OF | 92 / 0 / 18 | 169 / 2 / 46 | 0.677 | 0 | 28 / 22 |
| repeat 17-22 GK | 6 / 0 / 0 | 13 / 0 / 6 | 0.965 | 0 | 3 / 3 |
| repeat 23-29 OF | 251 / 9 / 18 | 839 / 14 / 84 | 0.396 | 42 | 72 / 10 |
| repeat 23-29 GK | 41 / 2 / 2 | 102 / 1 / 20 | 0.760 | 0 | 30 / 7 |
| repeat 30+ OF | 92 / 0 / 1 | 402 / 0 / 7 | -0.503 | 454 | 15 / 0 |
| repeat 30+ GK | 21 / 2 / 0 | 89 / 0 / 5 | 0.285 | 34 | 12 / 0 |

In the final replay three outfield regulars aged 17–22 had a flat year. One started at potential, one at the mature targets and one without room under the opening match limits. Of the 20 flat outfield years at 23–29, twelve started at or beyond potential and seven started with all technical skills at or above the mature targets. Of the three flat keeper years at 23–29, two were at potential and one had no opening room. Most older outfielders experienced a net decline. Ageing still applies even when one trained attribute improves.

All 271 regular keeper-years in the replay and 272 in the repeat received goalkeeper passing and first touch work. None of the 274 original keeper-years received either. Handling, reflexes and kicking received work in every one of those years in every build.

### Same-player comparison

Match the same opening player, country and season, requiring regular minutes in both builds. A player can appear in several years. The first count is common years, followed by years regular only before or only after among the identical opening profiles. The other cells show before → after on the common sample. Later entrants are excluded here. The last three columns refer to changes in the relevant family.

| Comparison, age and group | Common / lost / new | Median minutes | Median net | Flat | Visible |
| --- | ---: | ---: | ---: | ---: | ---: |
| Final 17–22 OF | 116 / 199 / 141 | 2,438.5 → 2,504 | 0.544 → 0.645 | 8 → 0 | 30 → 33 |
| Final 17–22 GK | 10 / 12 / 7 | 2,130 → 2,085 | 0.227 → 0.520 | 3 → 0 | 0 → 1 |
| Final 23–29 OF | 533 / 499 / 569 | 2,497 → 2,574 | 0.335 → 0.400 | 30 → 7 | 38 → 41 |
| Final 23–29 GK | 109 / 36 / 26 | 2,430 → 2,356 | 0.251 → 0.691 | 26 → 3 | 8 → 11 |
| Final 30+ OF | 226 / 259 / 258 | 2,589.5 → 2,509.5 | -0.480 → -0.444 | 0 → 0 | 1 → 2 |
| Final 30+ GK | 88 / 16 / 31 | 2,418.5 → 2,445 | 0.061 → 0.152 | 5 → 2 | 3 → 4 |
| Repeat 17–22 OF | 94 / 221 / 165 | 2,439.5 → 2,506 | 0.544 → 0.712 | 7 → 2 | 22 → 24 |
| Repeat 17–22 GK | 7 / 15 / 12 | 2,370 → 2,970 | 0.000 → 0.717 | 4 → 0 | 0 → 1 |
| Repeat 23–29 OF | 453 / 579 / 637 | 2,574 → 2,537 | 0.314 → 0.367 | 35 → 10 | 31 → 35 |
| Repeat 23–29 GK | 114 / 31 / 29 | 2,475 → 2,745 | 0.252 → 0.663 | 26 → 3 | 10 → 13 |
| Repeat 30+ OF | 236 / 249 / 258 | 2,589.5 → 2,551 | -0.511 → -0.504 | 1 → 0 | 1 → 3 |
| Repeat 30+ GK | 76 / 28 / 34 | 2,810 → 2,835 | 0.148 → 0.302 | 5 → 2 | 1 → 3 |

No under-17 player was regular in both samples. Over the four intervals 132 / 134 / 125 players who began an interval at a club disappeared from the next country snapshot in the base / final / repeat runs. Another 2,032 / 2,214 / 2,263 went from attached to free. These observations are excluded from the regular tables. A disappearance alone does not establish a retirement.

### Individual histories

The [original histories](README.md#before-the-change) are the reference. Each row gives the selected raw skill at opening and at each available anniversary. When a player leaves the sample, the row stops at the last available reading.

| Player | Run | Senior minutes in successive seasons | Skill and readings |
| --- | --- | --- | --- |
| 2000180889 | Final | 2,472 / 2,912 / 2,683 / 3,198 | Passing 12.645 → 12.654 → 12.682 → 12.704 → 12.727 |
| 2000180889 | Repeat | 157 / 0 / 110 / 96 | Passing 12.645 → 12.646 → 12.648 → 12.649 → 12.65 |
| 2000423323 | Final | 61 / 70 / 0 / 0 | Marking 12 → 12.002 → 12.006 → 12.009 → 12.009 |
| 2000423323 | Repeat | 17 / 144 / 0 / 14 | Marking 12 → 12.002 → 12.003 → 12.003 → 12.004 |
| 2000175080 | Final | 2,250 / 390 / 480 / 300 | Handling 14 → 14.112 → 14.198 → 14.319 → 14.397 |
| 2000175080 | Repeat | 2,970 / 300 / 90 / 0 | Handling 14 → 14.179 → 14.237 → 14.263 → 14.27 |
| 2000111044 | Final | 2,070 / 2,100 / 1,980 / 1,740 | Handling 12.848 → 12.924 → 13.079 → 13.226 → 13.346 |
| 2000111044 | Repeat | 1,890 / 2,100 / 360 / 120 | Handling 12.848 → 12.911 → 13.074 → 13.094 → 13.104 |

The German keeper initially played 3,060 minutes without any gain in handling. In the revised runs he developed less after losing his starting place and still displayed 14 by the fourth anniversary. The Swiss keeper crossed from 12 to 13. The German centre-back and right-back also changed playing time between runs. The fixed-work regressions in `development/tests/replay.rs` isolate the effect of the growth rules from changes in selection.

### How much did anyone gain in a single skill?

These are players aged 17–22 on opening day who appeared in all five snapshots with at least 5,400 senior minutes in total. They can have uneven minutes across the four years. The gain columns are based on each player's largest change from opening to closing in one technical or goalkeeper skill. The last column counts players who developed any new displayed 16 in that family.

| Run and group | Players | At least 30 CA below PA initially | Highest PA | Median best gain | Maximum gain | New 16 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Original outfield | 190 | 40 | 172 | 0.572 | 2.880 | 9 |
| Revised outfield | 179 | 25 | 178 | 0.694 | 2.639 | 8 |
| Repeat outfield | 170 | 32 | 178 | 0.619 | 1.802 | 6 |
| Original keeper | 9 | 1 | 134 | 1.224 | 1.850 | 0 |
| Revised keeper | 7 | 0 | 166 | 1.290 | 1.751 | 0 |
| Repeat keeper | 9 | 0 | 166 | 1.206 | 1.735 | 1 |

No player in this sample gained three points in a single skill. The revised outfielders who started at least 30 CA below PA recorded a median best gain of 1.141. Few players had both substantial room and sufficient minutes. The following controlled comparisons separate those factors.

## Can a player actually reach PA?

The test starts 216 academy profiles at age 18 with 55% of potential, rounded to the closest CA. Each player takes five paths through age 36, for 1,080 careers per build. Every week the test scores the attributes using the player's position and checks that this gives the stored CA. Reaching PA means that the normal integer ability score reached the player's potential. It does not require every attribute to reach 20.

For the ideal path I used professionalism and ambition of 20, full senior starts, a match rating of 8, coaches at 20, facilities at 1.00 and opposition that keeps pace with the player. The test removes injury luck. These are deliberately favourable careers. The original measurements used the same tests against commit `1baedf534` with only the test harness and the test-only academy roll exposed. The other comparisons use the [workloads described here](README.md#high-potential-careers).

**Original careers reached PA in 0 of 216 cases. The revised careers reached it in 198 of 216.** The age column is the median age of the first weekly reading at PA among those who reached it. Peak is the median of each player's highest weekly CA.

| PA | Group | Original peak | Revised peak | Reached PA | Age at PA | Median CA at 36 |
| ---: | --- | ---: | ---: | ---: | ---: | ---: |
| 100 | Outfield | 96 | 100 | 60/64 | 27.05 | 87 |
| 100 | Keeper | 94.5 | 100 | 8/8 | 26.45 | 94 |
| 150 | Outfield | 144 | 150 | 57/64 | 27.02 | 133 |
| 150 | Keeper | 142 | 150 | 8/8 | 26.30 | 142 |
| 200 | Outfield | 192 | 200 | 57/64 | 26.92 | 181 |
| 200 | Keeper | 190 | 200 | 8/8 | 26.16 | 190 |

The starting profile's projected targets together could score PA. In practice the last skills matured after earlier ones declined. At PA 200 the original median maximum allowed by all age ceilings together was only 99.0% for outfielders and 96.8% for keepers. Learning slowed again close to each ceiling.

Effective practice now prepares a player for matches, with a one-week half-life between sessions. The player builds experience from actual minutes weighted by the fit of the competition, preparation and ability to absorb work. The square of the accumulated share of 330 effective matches determines how much sooner skills can mature. It also lets a prepared player use matches to refine skills close to his limits. A trial using a linear share of 180 matches brought ideal careers to PA around age 23, weakened the cost of the bench and sometimes made an outgrown youth competition more useful than a senior loan. That trial was rejected. The calibrated version applies retention after maturity so experience cannot reverse ageing.

### Club size and regular football

For these PA 200 players starting at 110 the match rating and personal commitment are the same in every playing path. Each cell gives **outfield / keeper** median CA. Each path includes the same 64 outfielders and eight keepers.

| Path | Age 22 | Age 25 | Peak before | Peak after |
| --- | ---: | ---: | ---: | ---: |
| Unused at a strong club | 153 / 128.5 | 162 / 140.5 | 170 / 152 | 170 / 155.5 |
| Small club, regular | 150.5 / 139 | 163 / 156.5 | 174 / 175 | 174 / 176 |
| Same competition, better coaching and facilities | 156 / 142 | 167 / 161 | 177 / 175 | 179 / 184 |
| Same improved training in a stronger league | 177 / 164 | 192 / 191 | 191 / 189 | 198 / 200 |
| Ideal path | 179 / 169.5 | 196 / 196 | 192 / 190 | 200 / 200 |

The smaller club plays at 0.54 match strength. Its coaching rises from 6 to 17 and facilities from 0.20 to 0.85 in the supported path. The stronger league plays at 0.74. The supported small club gave both groups a higher peak than the strong club's bench. The outfielders on the bench still led the basic small club at 22. Playing at a low level can become less useful as a player outgrows the opposition. Changing only reputation left the skills identical in the regression test.

The competition that fits a player changes with his ability. The table shows how many players reached 90% of PA and the median age among those who reached that point. Each cell gives outfield / keeper results, with the same 64 / 8 players at each PA.

| PA | Well-coached small club, count | Age | Stronger league, count | Age |
| ---: | ---: | ---: | ---: | ---: |
| 100 | 64 / 8 | 22.85 / 23.93 | 64 / 8 | 24.40 / 25.78 |
| 150 | 64 / 8 | 25.25 / 25.35 | 64 / 8 | 23.65 / 25.02 |
| 200 | 29 / 8 | 29.76 / 30.06 | 64 / 8 | 22.82 / 23.74 |

At PA 100, 43 of 64 outfielders and all eight keepers reached their full potential at the well-coached smaller club. None reached it in the stronger league, where the opposition was too far above them. At PA 200, nobody reached 200 while staying at a constant 0.54 match strength. More difficult opposition helped those players. The eight keeper cases per potential are a small sample. These schedules establish reachability and isolate the effect of minutes. They do not predict how often players will earn those starts in a simulated league.

## What a PA 200 player can learn between 18 and 25

The academy comparison used 1,152 profiles across nine positions, four starting ability levels and seven setups. The profiles matched the original build exactly at 18, including every starting skill. No player started at a displayed 16. The seven copies of each player shared the same profile, giving 8,064 careers per build. Professionalism and ambition were 12. The club in this table has coaches at 17, facilities at 0.85 and a match standard of 0.64. Each player starts every senior fixture.

A new 16 is a raw score of at least 16 in any outfield technical attribute or, for a keeper, in any goalkeeper attribute. All players in this table had a raw value above 15 by 22. Some still displayed 15. The gain columns are the median of each player's largest gain in a single relevant skill. They are measured from 18.

| Starting CA | Group | New 16 by 22, original → revised | New 16 by 25, original → revised | Best gain by 22, revised | Best gain by 25, original → revised |
| ---: | --- | ---: | ---: | ---: | ---: |
| 90 | Outfield | 256 → 256 of 256 | 256 → 256 of 256 | 5.90 | 6.30 → 6.50 |
| 90 | Keeper | 30 → 32 of 32 | 32 → 32 of 32 | 6.03 | 6.80 → 7.33 |
| 110 | Outfield | 256 → 256 of 256 | 256 → 256 of 256 | 4.49 | 4.94 → 5.13 |
| 110 | Keeper | 31 → 30 of 32 | 32 → 32 of 32 | 4.69 | 5.55 → 6.07 |
| 130 | Outfield | 256 → 256 of 256 | 256 → 256 of 256 | 3.09 | 3.59 → 3.80 |
| 130 | Keeper | 32 → 30 of 32 | 32 → 32 of 32 | 2.91 | 4.25 → 4.59 |
| 150 | Outfield | 252 → 254 of 256 | 256 → 256 of 256 | 1.68 | 1.83 → 2.37 |
| 150 | Keeper | 27 → 29 of 32 | 31 → 32 of 32 | 1.56 | 2.37 → 2.79 |

The original model already allowed exceptional academy players to pass 15. Some individual players reached that threshold later after the change. The two revised CA 110 keepers whose best skills were still 15.38 and 15.72 at 22 reached 17.08 and 17.44 by 25. At the higher starting CA of 150, a gain of two or three points remains common because the strongest attributes can already start at the age cap of 15.5.

### Which skills actually change?

Group medians for the CA 110 starters above, with 32 players in each position. The values come directly from the skill array. The [shot decision](../../core/src/match/engine/player/strategies/forwarders/states/shooting/mod.rs), [stub scoring and passing weights](../../core/src/match/engine/engine/run/stub/mod.rs) and [shootout keeper evaluation](../../core/src/match/engine/engine/run/shootout.rs) read the underlying attributes, so a change can affect play before it crosses a displayed integer.

| Skill | At 18 | At 22 | At 25 | At 25 on original rules |
| --- | ---: | ---: | ---: | ---: |
| Central defender marking | 13.96 | 18.67 | 19.40 | 19.12 |
| Central midfielder passing | 13.68 | 17.67 | 18.41 | 18.16 |
| Striker finishing | 13.81 | 19.02 | 19.67 | 19.50 |
| Keeper reflexes | 12.25 | 15.74 | 17.88 | 17.19 |

The older synthetic career grid gives all 13 keeper attributes the same starting distribution and can give an 18-year-old agility near 20. Its early stress test at CA 110 found only 1 of 32 keepers displaying a 16 by 22 and 5 by 25 at an average club, before the match preparation adjustment. The academy generator uses different keeper archetypes and an age cap. The average-club figures with those profiles were 27 and 32. The two cohorts answer different questions.

### Playing time and training at starting CA 110

Columns show outfield / keeper results, with 256 outfielders and 32 keepers in each row. The first five setups use the same competition. Basic means coaches at 6 and facilities at 0.20. Average uses 11 and 0.50. Enhanced uses 17 and 0.85. Only the last row increases match strength to 0.74.

| Training and minutes | Median CA at 22 | Median CA at 25 | Players gaining ≥4 in a skill by 22 | Players gaining ≥4 by 25 |
| --- | ---: | ---: | ---: | ---: |
| Enhanced, unused | 152 / 128.5 | 161 / 141 | 30 / 0 | 94 / 3 |
| Enhanced, alternate starts | 157 / 142.5 | 167 / 161.5 | 56 / 1 | 199 / 26 |
| Basic, regular | 161 / 152.5 | 171 / 169 | 225 / 19 | 249 / 32 |
| Average, regular | 163 / 153 | 172 / 169 | 224 / 19 | 249 / 32 |
| Enhanced, regular | 165 / 158 | 176 / 176 | 235 / 26 | 253 / 32 |
| Enhanced, regular in stronger league | 171.5 / 158 | 187 / 185 | 246 / 25 | 256 / 32 |

The ability score and the 16 threshold tell only part of the story. Even with no matches, 239 outfielders and 20 keepers at the enhanced club displayed a 16 by 22. Across the entire unused group, only 30 outfielders and no keeper had added four raw points to any one skill. Regular starts took those counts to 235 and 26.

## Giving real starting profiles a hypothetical PA of 200

The [recorded-profile comparison](README.md#starting-from-the-shipped-players) uses all 496 recorded 18-year-old squad players with skill-derived CA from 90 to 150 in the opening world. It keeps all raw starting values and positions. Median starting CA was 95 for the 470 outfielders and 92 for the 26 keepers. Both builds used identical opening profiles and seven prescribed paths per player, for 3,472 careers per build. PA, maturation timing, prior minutes, age within the year, availability and personal circumstances are controlled. These are hypothetical careers.

Of those players, 381 outfielders and 23 keepers started without a displayed 16 in the relevant family. The first two results columns count only those players. The other columns include everyone. The comparison uses the same enhanced training and match standard of 0.64 as the academy table.

| Group and opportunity | First 16 by 22 | First 16 by 25 | Gain over 3 in one skill by 22 | Median best gain by 22 | Median CA at 22 | Median CA at 25 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Outfield, original regulars | 309 | 350 | 439 | 4.77 | 159 | 171 |
| Outfield, revised unused | 209 | 265 | 312 | 3.51 | 144 | 157 |
| Outfield, revised rotation | 250 | 328 | 389 | 4.00 | 151 | 166 |
| Outfield, revised regulars | 328 | 361 | 455 | 4.97 | 162 | 175 |
| Keepers, original regulars | 21 | 23 | 26 | 4.96 | 142.5 | 163 |
| Keepers, revised unused | 10 | 19 | 8 | 2.66 | 115.5 | 130.5 |
| Keepers, revised rotation | 16 | 23 | 21 | 3.69 | 131.5 | 158 |
| Keepers, revised regulars | 23 | 23 | 26 | 5.56 | 150 | 174.5 |

Among revised regulars at 22, 457 outfielders had a raw technical skill above 15 and 417 displayed at least 16. All 26 keepers displayed at least 16. At 25 those counts were 467, 450 and 26 respectively. The original model could also produce large improvements. Its clearest limitation in the ideal tests was reaching the last few points of potential.

For the 61 strikers the median finishing score rose from 12 to 17.45 at 22 and 18.28 at 25. For the 26 keepers, median reflexes rose from 12.42 to 17.57 and 19.73. The corresponding original readings at 25 were 17.94 and 18.73. With only basic coaching and facilities at the same match standard, revised regulars reached median CA 169 outfield and 164 in goal at 25. Playing against stronger opposition with enhanced training gave 187 and 182.

Individual results vary by skill. The keeper profile `2000380083` started at 11 in handling and reflexes. Regular starts took him to 15.21 and 15.25 by 22 and to 17.21 and 17.22 by 25. His aerial reach at 25 was lower than on the original rules (18.18 versus 19.86). The midfielder `2000381365` started at CA 136. His marking rose from 15.625 to 17.25 and 17.85, and his passing from 14.65 to 16.76 and 17.41. Even at PA 200, a well-developed starting skill can gain only two or three points.

## Full-world comparison

Both `match-stub` worlds ran from 1 August 2026 through 1 August 2030, using 16 country workers, one global Rayon thread and seed 17. All 99,494 opening census records matched across 2,075 clubs in 69 countries. Each build completed 1,461 consecutive ticks without a missing result. The annual runs used no detailed training observer. Timings and peak working set include variation in machine load. The runs were sequential and the game can make different selection and transfer decisions. Other loan work was in progress in this checkout.

| Build | Matches | Closing players | Elapsed hours | Time outside simulation | Peak sampled resident GB |
| --- | ---: | ---: | ---: | ---: | ---: |
| Original `cf8b4553d8821238` | 259,073 | 222,280 | 6.90 | 16.39 s | 20.65 |
| Revised `b2c620046f61b661` | 259,178 | 222,672 | 7.55 | 15.32 s | 25.62 |

### Regulars in both worlds

Of **31,998** matched player-years, **1,796 → 553** showed no raw change anywhere in the relevant skill family. Years with a visible rise increased **4,770 → 5,138**. Each row matches the same players in the same year with at least 1,800 senior minutes in both runs. Minutes and net skill changes are medians. A veteran who declines counts as having changed. The first-year observations are also included in the four-year totals.

| Age and group | Common years | Median minutes | Median family change | Flat | Visible rise | First year only, flat out of common players |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| U17 outfield | 11 | 2,156 → 1,980 | 1.764 → 1.823 | 1 → 1 | 7 → 7 | 1 → 1 of 10 |
| 17–22 outfield | 4,156 | 2,427.5 → 2,428 | 0.687 → 0.789 | 392 → 76 | 1,496 → 1,596 | 231 → 38 of 2,046 |
| 17–22 keeper | 384 | 2,700 → 2,700 | 1.006 → 1.151 | 30 → 7 | 199 → 209 | 25 → 5 of 201 |
| 23–29 outfield | 15,691 | 2,524 → 2,517 | 0.411 → 0.428 | 828 → 294 | 2,303 → 2,484 | 410 → 137 of 5,029 |
| 23–29 keeper | 2,154 | 2,790 → 2,790 | 0.427 → 0.582 | 355 → 87 | 497 → 537 | 218 → 48 of 716 |
| 30+ outfield | 7,332 | 2,486 → 2,486 | -0.499 → -0.483 | 10 → 2 | 93 → 118 | 1 → 0 of 2,123 |
| 30+ keeper | 2,270 | 2,820 → 2,790 | 0.015 → 0.087 | 180 → 86 | 175 → 187 | 80 → 42 of 616 |

No under-17 keeper met this condition. The four-year group with at least 5,400 total senior minutes answers a different question. Here every opening 17–22-year-old with complete observations qualifies regardless of which seasons provided the minutes. The largest single-skill improvement per person was usually modest.

| Group | Players | Highest PA | Median best gain | Maximum gain | Gained >3 | Gained ≥4 | New 16 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Original outfield | 5,201 | 194 | 0.667 | 5.386 | 80 | 17 | 546 |
| Revised outfield | 5,225 | 194 | 0.713 | 5.305 | 74 | 17 | 557 |
| Original keeper | 336 | 166 | 1.298 | 4.629 | 23 | 5 | 30 |
| Revised keeper | 326 | 166 | 1.290 | 4.655 | 11 | 2 | 24 |

Only 19 of the revised 5,551 players gained at least four points in one skill. All 19 started at least 30 CA below PA. Large gains are possible but uncommon with the starting profiles and opportunities this world provided. Even the PA 198 midfielder `2000381365` received just 166 senior minutes in the revised four years (326 in the original). His skill-derived CA rose from 136 to 147 and passing from 14.65 to 14.82. The PA 160 keeper `2000380083` received zero senior minutes in either world. His revised handling reached 11.44 and reflexes 11.41. Compare their [prescribed PA 200 careers](#giving-real-starting-profiles-a-hypothetical-pa-of-200) with the different potential and opportunities in mind.

### Examples at smaller clubs

Of the same 5,551 players, 74 outfielders and 11 keepers gained more than three points in a single skill. Here are three of the largest gains. The players appeared at the same club at every anniversary. The ranks use opening world reputation among 2,133 main teams in the source database, with team ID breaking ties. Ratings are raw values rounded to two decimals.

| Club and rank | Player and ages | Senior minutes by year | CA and PA | Attribute at opening and each anniversary |
| --- | --- | --- | --- | --- |
| Dinamo Stavropol, 1,993 | Midfielder `2000383780`, 18–22 | 2,765 / 3,281 / 3,024 / 2,588 | 36 → 66 of 87 | Dribbling 13.67 → 16.42 → 18.08 → 18.75 → 18.97 |
| Mika, 1,874 | Keeper `2000427578`, 19–23 | 2,846 / 2,790 / 2,880 / 2,910 | 57 → 75 of 95 | Aerial reach 14.12 → 16.56 → 17.59 → 18.33 → 18.78 |
| Uberlândia, 1,789 | Keeper `2000438451`, 21–25 | 1,530 / 2,970 / 3,060 / 3,240 | 67 → 91 of 112 | Reflexes 13.41 → 15.63 → 16.66 → 17.35 → 17.88 |

These are individual strengths in otherwise much weaker profiles. For example, the Mika keeper's reflexes rose only from 5.64 to 5.75. He also improved his aerial reach in the original run, reaching 18.41. These cases show what can happen away from the top clubs. The controlled copies isolate the effect of the rule change.

### Playing time and age

For attached players with PA at least 110 aged 19–22 at the start of each interval, regulars played at least 1,800 senior minutes. Unused players had zero minutes in the ledger at any level. Free players were unattached at both endpoints. Counts and mean changes in recorded CA are **original → revised**. Each row is a new population.

| Year | Regular count | Regular gain | Unused count | Unused gain | Free count | Free gain |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 1,877 → 1,874 | 3.84 → 3.65 | 742 → 803 | 4.31 → 4.23 | 91 → 92 | -2.28 → -2.21 |
| 2 | 1,498 → 1,509 | 3.03 → 3.01 | 1,718 → 1,358 | 2.11 → 2.45 | 312 → 310 | -1.35 → -1.36 |
| 3 | 1,040 → 1,036 | 3.14 → 3.02 | 1,169 → 797 | 1.75 → 2.18 | 1,229 → 1,262 | -1.35 → -1.35 |
| 4 | 610 → 591 | 3.26 → 3.10 | 703 → 319 | 1.02 → 1.17 | 1,280 → 1,445 | -0.88 → -0.85 |

In both builds, only year four met the existing goal of double the unused group's gain. The two populations started in very different places. In the revised first year regulars averaged 21.04 years of age and 25.91 points of remaining ability. Unused players averaged 19.51 years and 40.29 points left. Only 91 of 803 unused players started in main squads. Scoring skills at both endpoints removes a starting CA correction. That gave regulars 3.00 → 2.91 and unused players 3.72 → 3.63 in year one. The controlled comparisons give a cleaner measure of what minutes added to the same player.

At ages 22–30 the largest absolute difference between first-year and later mean CA gain was 0.714 → 0.776, within the 1.5 target. Of 7,012 players aged 22–27 in the leading 500 teams at opening, 6,753 → 6,760 could be followed to the last snapshot. Their mean CA gain was 2.55 → 2.63, below the 3–8 target in both. Veteran regulars aged 30+ still lost ability. In year four, outfield mean CA changes were -2.17 → -2.15 (4,627 → 4,479 players) and keeper changes were -0.89 → -0.88 (816 → 847).

### World balance still needs attention

The [existing world targets](../../../openspec/specs/core/club/player/development/spec.md) cover more than individual skill response. Several already failed in the original run. The change leaves those targets in place.

| Position | Ages 22–33 within 0.03 of opening median CA/PA | Largest gap | Ages 34–36 within 0.05 | Largest gap |
| --- | ---: | ---: | ---: | ---: |
| Defender | 5 → 6 of 12 | 0.060 → 0.059 | 2 → 2 of 3 | 0.066 → 0.066 |
| Midfielder | 5 → 6 of 12 | 0.072 → 0.072 | 0 → 0 of 3 | 0.092 → 0.089 |
| Forward | 5 → 5 of 12 | 0.085 → 0.085 | 2 → 3 of 3 | 0.066 → 0.044 |
| Keeper | 4 → 4 of 12 | 0.088 → 0.081 | 3 → 3 of 3 | 0.038 → 0.035 |

The largest differences were shortfalls. At 24, keeper median CA/PA was 0.828 at opening, 0.740 in the original world and 0.746 in the revised world. At 36 the corresponding midfield values were 0.858, 0.766 and 0.770. Among club players aged 25–29 the share at or above 98% of PA remained below the 5–15% target for both higher bands.

| PA band | Opening | Original year four | Revised year four |
| --- | ---: | ---: | ---: |
| Below 110 | 10.59% of 8,656 | 5.97% of 10,839 | 6.08% of 10,680 |
| 110–139 | 8.40% of 8,892 | 1.19% of 9,887 | 1.28% of 9,606 |
| 140+ | 7.33% of 1,160 | 0.85% of 1,535 | 0.85% of 1,523 |

Every position with at least 100 regulars aged 24–29 in both snapshots met the three profile tests in both builds. These limit the maximum change in a skill mean to 1.5, the count of means more than one point away to three and the change in spread to 10%. Some smaller groups missed a limit. The revised central attacking midfield sample had a 1.526 maximum gap (42 opening and 46 closing). Both wingback groups missed a limit in the revised run, including a new miss on the left with 24 opening and 15 closing. The separate left, centre and right forward samples had five players or fewer at either endpoint and unstable spreads. The full position breakdown is in `world.py` output.

In seasons three and four, the 30-league-appearance sample contained 1,645 → 1,611 keeper seasons at median age 30 → 31, above the 24–28 range. The share aged 20 or under was 2.92% → 2.11%, within the 15% upper limit. The share aged 22 or under was 5.78% → 5.09%, below the 15–32% range. The 11,450 → 11,174 outfield seasons had median age 28 in both builds, above 23–26. Of 1,373 keepers aged 17 or younger at opening, 11 → 18 reached a first 30-game league season. The revised counts at ages 18 through 21 were 2, 4, 4 and 8. Four seasons cannot establish the ten-season breakthrough target.
