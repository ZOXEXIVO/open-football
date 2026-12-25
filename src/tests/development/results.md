# Player development results

## Goalkeeper development on loan

[Raffaele Huli’s history](https://open-football.org/en/players/2000425725-raffaele-huli/history) listed 16 and 4 games for Spartak Moscow 2, then 24 for Floriana and 41 for Astrakhan. His [profile](https://open-football.org/en/players/2000425725-raffaele-huli) on 25 August 2030 compared ratings only since 1 July. Neither page gives us the original skill values or how much work he did in the save.

[The replay](README.md#replaying-a-lower-division-goalkeeper-career) starts on 1 August 2026 with his country 776 profile, age 18, scored CA 86, PA 130, timing +1.5 and no prior minutes. The database supplied no skill ratings for this opening. The generator estimated them all. We used the four season averages of 6.57, 6.19, 6.10 and 6.24 and assumed 90 minutes per appearance. The two loan years use 2,160 and 3,690 minutes. We held club conditions constant through each path to isolate the effect of the work.

A keeper could start above his age limit and have plenty of potential, yet get almost no access to it. A skill with a low positional weight could have only one sixteenth of its remaining gap available halfway through maturation. The revised limit opens some of that room earlier for goalkeeping and eight judgement skills. Coaching, practice and games determine how much he learns. A change of club on its own earns nothing.

Each number below is a gain from the opening. Keeping sums 13 skills, judgement sums eight. A visible change means a keeper skill crossed an integer boundary. It can differ from a change arrow for the current season.

| Huli at standard 0.40 | Minutes | Keeping | Judgement | Reflexes | Handling | Decisions | Visible keeper skills |
|---|---:|---:|---:|---:|---:|---:|---:|
| Previous judgement model after four years | 7,650 | 1.322 | 0.740 | 0.466 | 0.203 | 0.565 | 0 |
| Basic, 2027 | 1,440 | 0.227 | 0.226 | 0.048 | 0.019 | 0.052 | 0 |
| Basic, 2028 | 1,800 | 0.615 | 0.595 | 0.121 | 0.053 | 0.119 | 0 |
| Basic, 2029 | 3,960 | 1.406 | 1.297 | 0.266 | 0.117 | 0.307 | 0 |
| Basic, 2030 | 7,650 | 2.589 | 2.211 | 0.474 | 0.207 | 0.562 | 2 |
| Better support, 2030 | 7,650 | 3.990 | 3.117 | 0.584 | 0.263 | 0.652 | 3 |
| Basic training alone, 2030 | 0 | 1.781 | 1.395 | 0.330 | 0.154 | 0.243 | 0 |
| Idle, 2030 | 0 | 0 | 0 | 0 | 0 | 0 | 0 |

Basic means coaching 6 and facilities 0.20. With coaching 17 and facilities 0.85 at the same standard, he passed two whole ratings a year earlier. The extra room did more for the spread of skills than for Decisions alone. At a lower standard of 0.30 with basic coaching he still gained 2.48 keeper points and 2.11 in judgement. The small club playing closer to his level at 0.54 gave him 5.49 and 4.50. With better support against much stronger opposition at 0.74 he gained 4.77 and 3.82. The best club for a player can depend on the fit of the games as well as coaching quality.

We gave all 838 keepers in the five panels the same schedules and season ratings. In **each** of the last two seasons all 838 with basic support at 0.40 gained both keeper skills and judgement. Over four years, all gained more of both with games than with training alone. Better support with the same games increased the keeper sum for all 838 and judgement for 821. These are counts of people, each compared with his own other careers.

| Four-year path | Median keeping | Median judgement | Keepers with a visible keeper gain |
|---|---:|---:|---:|
| Basic training alone | 5.177 | 0.878 | 687 |
| Basic with 85 starts | 6.906 | 1.770 | 725 |
| Better support with 85 starts | 8.122 | 2.128 | 742 |
| Ordinary starter with 161 starts and fitting opposition | 13.893 | 4.117 | 836 |

A faster trial opened `1 − (1 − u)^1.2` of the remaining skill gap at earned progress `u`. It improved two more keepers visibly on the basic schedule but reduced the ideal peak age difference to 0.97 years under varied timing. The chosen rule mixes 55% early progress `u × (2 − u)` with 45% of the existing late curve `u⁴`, only where it offers more room. At 60% the existing check on how much ability low and high PA keepers retain at 35 failed. These are calibration choices. The rule cannot spend another group's allowance, raise a personal target or turn an idle birthday into an improvement.

### Repeating the career checks

The latest application `4f275fcd8d13e84c` and core runner `925a3b8d56e1006f` use the same reference database and seed sets as [the earlier comparison](#separate-potential-and-judgement-through-experience). That comparison's final column describes the judgement model before this goalkeeper change. The 7,553 openings and both sets of separate cases matched. All 20,145 outfield careers retained their previous results. The revised Raipan starter again gained 0.451 in Off the Ball, 1.038 in Decisions and 1.780 in Dribbling. The ten-day observation check again matched all four reports and decision signature `4edc274c843aa6ee`, with 1,074 group records in the trace.

Of the 838 keeper starters, 185 had a qualifying narrow judgement gap, one skill each. Among their 838 positional keys, 349 were too high, 287 too wide and 17 had no positive gap. There were no missing observations. The starter, substitute and training-only medians in those 185 skills were 0.083 / 0.023 / 0.003 at one year and **0.390 / 0.176 / 0.049** at four. The respective four-year visible counts were 67 / 40 / 11. The outfield starter median remained 0.352.

All 838 starters improved both keeper skills and judgement in raw terms over four years. Of these, 726 gained a whole judgement point somewhere. The two without a whole keeper increase spread 6.45 and 8.04 points over the 13 skills, their largest single gains being 0.986 and 0.941. Compared with the reference, 40 gained less keeper skill and four gained less judgement by more than 0.0001 in year one. By year four only one keeper sum was down, by 0.011. All judgement sums were higher. An individual skill can still grow more slowly.

The median remaining keeper and judgement allocations went from 22.69 / 7.53 initially to 18.53 / 6.58 at one year and 11.39 / 3.58 at four. Median total unspent across all six groups at four years was 16.69. Among the 85 keepers reaching 90% of PA in that time, the median keeper gain at the milestone was 8.45. Under the separate prescribed drills, 786 / 838 and 606 / 735 met the year-one keeper and judgement thresholds, then 836 / 838 and 698 / 735 the four-year thresholds. The first-year medians with 90 / 15 / 0 minutes were 0.317 / 0.065 / 0.046 for keeping and 0.194 / 0.045 / 0.033 for judgement. Of the 75 with weak and strong keeper skills, 62 developed weaknesses faster. Their median paired advantage was 0.747.

### Mental development across positions

Players in every position can develop football judgement with practice and games. Age affects the room to learn. Players need relevant work, available potential and room in the skill itself. Work Rate, Determination, Leadership, Aggression, Bravery and Flair follow their own sources. For example, pressing can train Work Rate and mentoring can change Determination.

In the ordinary four-year comparisons all 7,553 young starters improved at least one of the eight judgement skills. An improvement crossed a whole rating for 6,496 of 6,715 outfielders and 726 of 838 keepers. In the separate fixed small-club careers the 216 starters cover nine positions with 24 players each. Each row compares the end and start of the interval within the same player. Positive sums and Decisions changes exceed 0.0001. A visible change counts anyone whose integer rating rose in any of the eight skills.

| Ages | Positive judgement sum | Improved Decisions | Visible judgement gain | Median Decisions change | Median Pace change |
|---|---:|---:|---:|---:|---:|
| 18–25 | 216 | 215 | 216 | +3.190 | +1.788 |
| 25–30 | 216 | 215 | 212 | +0.885 | −0.282 |
| 30–32 | 216 | 215 | 149 | +0.180 | −0.603 |
| 32–35 | 216 | 212 | 140 | +0.143 | −1.479 |

At ages 25–30, 214 gained Anticipation, 215 Composure, 214 Concentration, 215 Decisions, 207 Off the Ball, 215 Positioning, 210 Teamwork and 210 Vision. These fixed high-potential players had uninterrupted practice and games. Other players can plateau with less work or smaller gaps to their targets.

### Learning later in a career

The fixed careers keep all 216 openings, targets and schedules across five paths. Each table cell below sums the changes in 13 keeper skills and eight judgement skills separately within each keeper, then takes the two medians. All 24 small-club starters gained in both sums over each interval.

| Keeper path, seed 17 | Age 18–25 | 25–30 | 30–32 | 32–35 | Reached PA | Median peak age |
|---|---:|---:|---:|---:|---:|---:|
| Small club | 25.98 / 13.02 | 5.76 / 4.43 | 1.79 / 1.04 | 1.76 / 0.79 | 0 | 32.72 |
| Supported | 29.25 / 15.85 | 7.24 / 4.93 | 2.79 / 0.29 | 2.32 / 0.01 | 2 | 32.65 |
| Strong | 33.37 / 16.78 | 9.10 / 4.25 | 1.87 / 0.04 | 0.23 / 0.01 | 0 | 31.13 |
| Unused but training | 16.81 / 7.42 | 4.53 / 3.65 | 2.33 / 0.39 | 2.33 / 0.15 | 0 | 32.85 |
| Ideal | 36.76 / 19.05 | 7.37 / 1.81 | 0.44 / 0.06 | 0.03 / 0.01 | 24 | 29.07 |

At the small club the paired median gain in Decisions from age 25 to 30 was 0.789 while Pace fell by 0.349. From 30 to 32 they changed by +0.107 and −0.581. At 18 / 22 / 25 / 27 / 30 / 32 / 35 the median Decisions readings were 8.86 / 10.66 / 11.26 / 11.57 / 12.04 / 12.12 / 12.14. Median remaining allocation at the same ages was 66.94 / 35.83 / 23.91 / 19.34 / 13.84 / 11.31 / 9.05. Under ideal conditions the median remaining amount reached zero by 30. From 32 to 35 only 13 of those 24 gained more than 0.0001 net across their keeper skills. Early gains and individual limits leave less to learn later.

Under ideal conditions keepers closed a median 75.9% of their key skill gaps at 90% of PA and 93.1% at 98%. Their median peak age was 29.07 against 27.93 for outfielders. In the varied-timing repeat the ages were 28.98 and 27.94. Small-club keepers had a paired Decisions gain of 0.910 and Pace loss of 0.231 from 25 to 30 in that repeat. Both seeds produced 24 / 24 keeper and 167 / 192 outfield ideal PA careers with all weeks observed. The existing seed 43 shortfall in outfield technical spread at PA 150 stayed at 48 / 64.

In the 72-player speed check the median first-year gains from 110 at PA 125 / 150 / 175 / 200 were 1 / 5 / 14 / 21. Every profile improved again and the highest first-year CA stayed 133. The 8,064 high-potential careers had identical openings and all 64,512 readings stayed on scale. The median best CA for the enhanced unused path went from 158 in the reference to 159. The other six medians held.

### Four seasons in the three countries

Each seed set combines countries 764, 771 and 798 with four workers. The first uses 17 / 17 / 29 and the repeat uses 43. The latest model and reference each covered 9,088 matches per set and all five snapshots through 1 August 2030. All 16,320 opening rows matched in each set. One attempt in 798 with seed 29 stopped at day 315 on the system memory guard with process peak 0.668 GB. Only the complete retry contributes here.

There were no missing minutes or match results, duplicate IDs, out-of-scale lasting ratings or scored PA breaches. All 834,625 family totals reconciled within 0.0001. Across 127,862 latest balance readings no original allocation changed and no remaining amount increased. Timings reflect concurrent work.

| Set, reference → latest | Seconds | Peak GB | Regular player-seasons before exclusions | Matched | Only reference / only latest |
|---|---:|---:|---:|---:|---:|
| First | 3,567 → 3,575 | 0.947 → 0.930 | 2,018 → 2,061 | 1,127 | 891 / 933 |
| Repeat | 3,466 → 3,096 | 0.950 → 0.946 | 2,027 → 2,081 | 1,139 | 886 / 940 |

The latest populations at the four anniversaries were 20,044 / 9,936 / 8,603 / 8,959 and 20,056 / 10,035 / 8,615 / 8,974. At the final reading the respective age bands under 17 / 17–22 / 23–29 / 30+ had 2,768 / 4,051 / 1,407 / 733 and 2,746 / 4,077 / 1,435 / 716. Keeper / defence / midfield / attack counts were 704 / 2,865 / 3,744 / 1,646 and 742 / 2,848 / 3,754 / 1,630. The counts of lasting ratings of 18 or higher were 179 / 29 and 174 / 29 for outfielders / keepers. Mean PA less scored CA was 19.65 / 25.87 and 19.59 / 26.70. See the [earlier comparison](#separate-potential-and-judgement-through-experience) for the corresponding reference populations.

The [regular sample](README.md#replaying-a-lower-division-goalkeeper-career) requires 1,800 senior minutes. It excludes generated records (0 → 1 in the first set, 2 → 2 in the repeat). The table shows median changes against the reference on matched records. Flat means the whole technique or keeper profile stayed unchanged. Visible counts records with at least one upward integer crossing in that profile.

| Set and regulars | Pairs | Minutes | Decisions | Technique or keeping | Flat | Visible |
|---|---:|---:|---:|---:|---:|---:|
| First, outfield | 932 | 2,532 → 2,508 | 0.118 → 0.123 | 0.410 → 0.406 | 12 → 12 | 224 → 215 |
| First, keepers | 195 | 2,700 → 2,868 | 0.0065 → 0.0063 | 0.423 → 0.616 | 5 → 12 | 21 → 17 |
| Repeat, outfield | 929 | 2,510 → 2,559 | 0.120 → 0.131 | 0.441 → 0.420 | 16 → 16 | 230 → 222 |
| Repeat, keepers | 210 | 2,771 → 2,640 | 0.0078 → 0.0094 | 0.443 → 0.619 | 5 → 12 | 21 → 21 |

Four players account for the seven extra flat keeper seasons in each set. All four started at scored PA, aged 28–31, with no keeper allocation. Physical losses could let them earn extra keeper ratings under the reference rules. The separate allocations prevent that exchange. Across the two sets, the latest model had 26 and 21 regular keeper seasons at ages 17–22 with scored room. Every one showed gains in keeping and judgement, including all five and eight with time on loan. Of the three and five loan records qualifying in both models, median keeping rose from 0.95 to 1.56 and 0.93 to 2.04. Judgement rose from 0.08 to 0.30 and 0.08 to 0.41. These are small samples with changing match selection.

For players aged 17–22 at the opening with five readings and 5,400 minutes in total, the matched samples included 79 / 115 outfielders and 6 / 5 keepers. Median four-year Decisions gains for outfielders fell from 0.856 to 0.785 and 0.861 to 0.760. Their minutes fell from 7,998 to 7,925 and 7,483 to 7,248. The keeper gains across 13 skills went from 4.42 to 5.34 and 3.71 to 6.46, with minutes from 9,070 to 8,550 and 7,590 to 6,750. These season results include changes in exposure and team decisions.

## Separate potential and judgement through experience

[Reproduction commands](README.md#replaying-separate-potential-and-judgement) use the 1 August 2026 match stub, starting from `346c9f070`. The embedded database was `0d7652f58baa83c5` (SHA-256 `338D6E47BF13EA24AACCE4C8FD227D7EC6590E1C634AB2473F636B45DE526BD9`). Freeze it for all three builds. This differs from the older `c2a6a9a6173bda56` world. The new population has 99,519 players in 2,075 clubs, 25 more players than the historical opening.

| Model | Application | Core career runner |
|---|---|---|
| Reference | `aa18d67e1c3ff0ed` | `1ebcc04a0500f3a1` |
| Shares alone | `0008b8012a409ef1` | `f2280cfb3f515c27` |
| Shares and judgement | `1b41441ea1429bd9` | `905f2847a22e3b9d` |

The isolated comparisons kept unrelated workspace edits out of the model differences. A second shares-only reporter (`5e52311243c40b85`) added timing and pace to identical career results. The final focused-training report (core `f076a91acaf0340d`) uses the same fitted target as the player. For each seed this corrected just the target column of 72 focused trials. The single-player JSON also matched byte for byte. The three world profile exports were byte-identical and the next random draw was 0.096610844 in each. The 95,080 eligible openings and 890 of 1,000 academy draws all passed the one-point projection checks. The worst retained errors were 0.99947 and 0.99756. The remaining 4,439 and 110 had no scored room. No profile was unreachable.

The world used seed 17 and 16 country workers. The five restricted panels used four workers, one global Rayon thread and seed 17 except 29 for 798. Their counts were 764 (861), 765 (2,902), 771 (527), 776 (2,959) and 798 (304). All 7,553 distinct recorded profiles and the two separate cases matched the earlier revised openings by ID and field. The careers used 14 Rayon workers, unchanged opening timing and 22,659 country paths per model. The same three roles were replayed on each case in both vintages.

With and without extra observation, ten days of country 764 gave identical players, stints, source totals, balances and decisions (`4edc274c843aa6ee`). The 1,074 final group readings reconciled accepted costs with the change in remaining potential, including 48 losses and two restorations. Observing a restoration consumed no additional potential.

### Why the winger appeared stuck

In the revised opening, [Felipe Raipan](https://open-football.org/en/players/2000588349-felipe-raipan) started at 6.572 Off the Ball. Under the reference rules his four-year starter replay reached 6.866. Even his match limit was only 6.982. The player page displays the integer part of the skill, so both ratings read 6. The replay cannot establish which sessions were blocked in the live save or whether an arrow appeared in a particular development year.

The same player with separate shares still gained 0.294. The extra match access raised his gain to 0.451, reaching **7.024** under a limit of 7.197. The practice limit moved from 6.747 to 6.753. His training-only copy gained 0.142 and the 25-minute substitute gained 0.172. Training with no appearances and a year entirely without work are different cases. The latter earns no mental growth.

These are raw points from the same calendar. Each starter played 14,490 official minutes over four years with coaching 11, facilities 0.50, fitting opponents, rating 7 and no injury or individual plan. The two openings are separate estimates of the same youngster (birth 3 March 2010, AML, AMR and ST at 20, timing +1.5, no prior bank). Only Determination 15 came from the data. The other 35 outfield skills were estimated. Both openings scored 90 at PA 123. Their raw costs were 90.416 and 89.863. Opening differences are excluded from earned gains.

| Opening and skill | Start | Mature target | Reference and shares alone, gain at 4 years | Final gain at 1 year | Final gain at 4 years |
|---|---:|---:|---:|---:|---:|
| Original Off the Ball | 6.427 | 7.020 | 0.228 | 0.037 | 0.352 |
| Decisions | 7.856 | 9.935 | 0.975 | 0.141 | 0.975 |
| Dribbling | 7.954 | 11.879 | 2.879 | 1.416 | 2.879 |
| Crossing | 18.383 | 19.547 | 0.593 | 0.090 | 0.593 |
| Revised Off the Ball | 6.572 | 7.330 | 0.294 | 0.048 | 0.451 |
| Decisions | 8.033 | 10.241 | 1.038 | 0.151 | 1.038 |
| Dribbling | 9.860 | 12.720 | 1.780 | 0.523 | 1.780 |
| Crossing | 13.756 | 16.816 | 1.615 | 0.267 | 1.615 |

The older profile still displays 6 for Off the Ball. Its final match limit is 6.915. Adžić (2000241044, MC, 36 supplied ratings, 84 previous appearances, timing +1.5) kept the same opening and results across all builds. Under regular play Marking rose from 4 by 2.894, Long Throws from 5 by 1.720 and Technique from 16 by 0.241. His recorded 128, skill-derived 133 and potential 152 are distinct. His case also occurs in 776 and contributes no extra vote.

For the revised starter, four of eight judgement ratings crossed a whole number. Work Rate also improved under its existing learning rules. Positive changes can remain invisible, as with Vision. Leadership began above its target.

| Mental skill | Start | Raw gain, year 1 | Raw gain, year 4 | Whole change, year 4 |
|---|---:|---:|---:|---:|
| Aggression | 6.769 | 0 | 0 | 0 |
| Anticipation | 8.513 | 0.0003 | 0.650 | 1 |
| Bravery | 7.066 | 0 | 0.002 | 0 |
| Composure | 8.195 | 0.113 | 0.932 | 1 |
| Concentration | 6.195 | 0.005 | 0.041 | 0 |
| Decisions | 8.033 | 0.151 | 1.038 | 1 |
| Determination | 15.000 | 0 | 0.482 | 0 |
| Flair | 7.331 | 0 | 0.067 | 0 |
| Leadership | 5.063 | 0 | 0 | 0 |
| Off the Ball | 6.572 | 0.048 | 0.451 | 1 |
| Positioning | 6.827 | 0.009 | 0.045 | 0 |
| Teamwork | 5.453 | 0.032 | 0.187 | 0 |
| Vision | 8.308 | 0.0002 | 0.504 | 0 |
| Work Rate | 9.471 | 0.233 | 1.651 | 2 |

### How much the adjustment reaches

The fixed sample takes present key judgement skills starting below 9 with a positive opening gap of at most 1. Each player contributes their mean. The full sample includes 6,715 outfielders and 838 keepers. In order, the exclusions from their eight judgement skills were 32,616 / 5,866 below or at the key weight threshold, 9,281 / 349 at 9 or higher, 73 / 17 with no room and 9,565 / 287 with a larger gap. There were no absent judgement readings, missing weeks or unpractised judgement skills among starters. Each selected starter skill improved in raw terms.

| Fixed sample and role | Players | Skills | Reference at 4 years | Shares at 4 years | Final at 1 year | Final at 4 years | Whole increases at 4 years |
|---|---:|---:|---:|---:|---:|---:|---:|
| Outfield starter | 1,514 | 2,185 | 0.2180 | 0.2180 | 0.0336 | 0.3520 | 657 |
| Substitute | 1,514 | 2,185 | 0.1067 | 0.1067 | 0.0127 | 0.1256 | 268 |
| Unused | 1,514 | 2,185 | 0.0706 | 0.0706 | 0.0061 | 0.0707 | 156 |
| Keeper starter | 185 | 185 | 0.2877 | 0.2877 | 0.0812 | 0.3790 | 67 |
| Substitute | 185 | 185 | 0.1408 | 0.1408 | 0.0217 | 0.1697 | 40 |
| Unused | 185 | 185 | 0.0458 | 0.0458 | 0.0027 | 0.0459 | 11 |

The reference and shares alone had 436 and 51 whole increases on the selected starters. Across all eight judgement skills every starter gained something. In the final careers 6,496 outfielders and 681 keepers crossed a whole rating somewhere, up from 6,463 and 674. There were still 586 and 1,008 unchanged individual ratings respectively. The four-year minutes were 14,490, 4,025 and zero for the three paths. Unused copies still train and may enter with prior football.

The calibration preserves the mature target. It lets banked football open a larger fraction of a small gap in a low, positionally important judgement skill. The effect tapers between starts of 7 and 10 and gaps of 1 and 2. The quadratic response gave Raipan 0.430. Raising practice's share from 3% to 10% with almost full football weighting yielded 0.441. Keeping 3% and blending in cubic progress gave 0.448 at 25% and 0.451 at 30%, the first passing step of five percentage points. Neither a birthday nor a displayed rating triggers a gain. This is a simulation calibration on the stated sample.

The following balances are unrounded CA units. For the country samples each column is a separate median. A physical decline does not return credit. Individual recovery can restore a prior high without a second charge.

| Player or population | Technique | Keeper | Judgement | Other mental | Explosive | Strength and stamina |
|---|---:|---:|---:|---:|---:|---:|
| Revised Raipan at opening | 18.229 | 0 | 6.584 | 3.726 | 2.292 | 2.307 |
| After 1 year | 15.956 | 0 | 6.332 | 3.601 | 2.268 | 2.307 |
| After 4 years | 8.274 | 0 | 4.161 | 2.740 | 0.282 | 1.782 |
| Outfield at opening | 11.103 | 0 | 11.446 | 2.797 | 2.464 | 3.192 |
| After 4 years | 4.946 | 0 | 6.111 | 1.835 | 0.495 | 1.620 |
| Keepers at opening | 0 | 22.690 | 7.532 | 1.731 | 0.683 | 0.473 |
| After 4 years | 0 | 12.031 | 4.199 | 1.213 | 0.125 | 0.373 |

### What reserving ability costs

Compare each of the 7,553 starters with the same person in the reference. Sum signed raw gains within a group, then count people whose sum fell by more than 0.01 points. Both versions use the same fixture calendar. Relative to the reference, recorded practice differed in 909 careers with shares alone and in 4,082 with the final model. The counts at this threshold were identical in both comparisons. The isolated mixed-work tests hold delivered work fixed. The following comparisons include any downstream changes in work.

| Group | Outfield after 1 / 4 years (6,715) | Keepers after 1 / 4 years (838) |
|---|---:|---:|
| Outfield technique or keeper craft | 599 / 541 | 115 / 7 |
| Judgement | 8 / 2 | 6 / 0 |
| Other mental attributes | 50 / 29 | 7 / 0 |

These are the largest individual first-year shortfalls in each comparison. Limits and gains are raw skills. Pace is available credit at the anniversary and remaining potential is the group's balance, both in CA. Each reading shows one date. It cannot establish which earlier drill was constrained.

| Player | Skill | Reference gain | Shares alone | Practice / match limits | Pace | Remaining |
|---|---|---:|---:|---:|---:|---:|
| 2000386922 | Tackling | 4.045 | 1.951 | 13.644 / 14.136 | 0.023 | 23.392 |
| 2000294240 | Composure | 1.341 | 1.288 | 13.582 / 14.234 | 1.274 | 26.220 |
| 2000503985 | Work Rate | 3.008 | 2.039 | 20 / 20 | 0.005 | 2.961 |
| 2000189976 | Reflexes | 2.543 | 2.227 | 15.231 / 16.039 | 1.338 | 28.636 |
| 2000462494 | Concentration | 2.597 | 2.539 | 13.181 / 13.932 | 0.872 | 23.519 |
| 2000383101 | Bravery | 2.609 | 2.235 | 14.405 / 16.152 | 0.299 | 5.478 |

By year four the largest individual technical difference against the player was 0.272 in Penalty Taking for 2000386922. His year-four technical balance was 9.366 CA. The group still had lifetime room even after a slow start.

### Practice and keeper checks

For ordinary starters compare the mean gain from openings below 6 and the mean from 14 up to 17. Each column gives a median across people with both bands in the same practice group. The paired column takes the difference first.

| Group | Players | Weak | Strong | Paired difference | Positive difference |
|---|---:|---:|---:|---:|---:|
| Outfield technique | 1,001 | 0.913 | 0.366 | 0.430 | 694 |
| Keeper skills | 75 | 1.031 | 0.225 | 0.746 | 63 |
| Judgement | 61 | 0.286 | 0.152 | 0.026 | 36 |
| Physical | 231 | 0.563 | 0.321 | 0.169 | 147 |

Among 30,395 weak openings there were 2,713 unpriced skills and eight without practice. Of 430 outfielders with three or more weak technical skills and a strength, 419 gained at least 0.10 in three weaknesses. The median net keeper gain after four years was 12.921. At first reaching 90% of PA the 38 reference keepers and 38 with shares alone gained a median 7.185 across their 13 skills. The 39 final keepers gained 7.317. The different milestone populations limit that comparison.

The prescribed drills use a separate weekly trial and 34 matches per year. Counts show gains of at least 0.10 after one year or 0.25 after four. The historical mental selection excluded 360 outfielders and 103 keepers. The final column compares first-year medians with full, 15-minute and no appearances under the same practice.

| Prescribed skill | People | Reference, 1 / 4 years | Shares, 1 / 4 | Final, 1 / 4 | Final 90 / 15 / 0 min |
|---|---:|---:|---:|---:|---:|
| Outfield technique | 6,715 | 5,595 / 6,612 | 5,595 / 6,612 | 5,595 / 6,612 | 0.326 / 0.146 / 0.129 |
| Keeper craft | 838 | 770 / 836 | 770 / 836 | 770 / 836 | 0.307 / 0.061 / 0.044 |
| Outfield judgement | 6,355 | 5,140 / 6,233 | 5,142 / 6,233 | 5,331 / 6,321 | 0.227 / 0.074 / 0.051 |
| Keeper judgement | 735 | 564 / 690 | 564 / 690 | 602 / 697 | 0.188 / 0.042 / 0.030 |

### Age and opportunity on the same careers

Each treatment used the same 216 seed 17 profiles, 192 outfielders and 24 keepers. Opening skills, positions, targets, PA, scheduled minutes and observed weeks matched between builds across all 1,080 careers. The small-club starters had coaching 6, facilities 0.20, standard 0.54, match rating 8 and no missed work. Each comparison below takes a player's own change before computing the median. The PA counts show reference → final. The separate shares alone gave the same counts as the final model. Peak age is each player's median age among weeks tied for the highest rounded ability, then the median across players. Everyone contributes a peak, including those who never reached PA.

| Path | Reached PA | Final peak age | Decisions 25–30 | Pace 25–30 | Decisions 30–32 | Pace 30–32 | Unspent CA at 30 |
|---|---:|---:|---:|---:|---:|---:|---:|
| Outfield small | 0 → 0 | 30.33 | +0.891 | −0.269 | +0.185 | −0.606 | 12.72 |
| Supported | 38 → 39 | 30.34 | +0.921 | −0.392 | +0.123 | −0.623 | 6.30 |
| Strong | 1 → 0 | 29.23 | +0.675 | −0.418 | 0 | −0.624 | 0.53 |
| Unused | 0 → 0 | 29.75 | +0.799 | −0.372 | +0.017 | −0.622 | 23.20 |
| Ideal | 169 → 167 | 27.93 | +0.350 | −0.418 | 0 | −0.624 | 0.04 |
| Keeper small | 0 → 0 | 32.61 | +0.789 | −0.350 | +0.106 | −0.581 | 14.04 |
| Supported | 5 → 2 | 32.62 | +0.520 | −0.391 | 0 | −0.582 | 5.21 |
| Strong | 0 → 0 | 31.16 | +0.498 | −0.394 | 0 | −0.582 | 1.40 |
| Unused | 0 → 0 | 33.23 | +0.604 | −0.387 | +0.057 | −0.582 | 37.85 |
| Ideal | 24 → 24 | 29.07 | +0.211 | −0.394 | 0 | −0.582 | 0 |

The reference small-club paired changes at 25–30 were +0.891 / −0.267 and +0.789 / −0.350. This later learning already existed. Separate shares protect the room for it. In these careers the larger effect comes earlier, when experience unlocks a low key rating. The example age curves show medians **at** each age. Their differences can disagree with the paired changes above.

| Small-club median | 18 | 22 | 25 | 27 | 30 | 32 | 35 |
|---|---:|---:|---:|---:|---:|---:|---:|
| Outfield Decisions | 8.61 | 11.18 | 11.99 | 12.36 | 12.94 | 13.18 | 13.28 |
| Pace | 13.10 | 14.82 | 15.03 | 15.09 | 14.64 | 13.96 | 12.41 |
| Strength | 9.23 | 10.81 | 11.29 | 11.58 | 11.74 | 11.73 | 11.48 |
| Passing | 10.33 | 12.52 | 12.97 | 13.25 | 13.42 | 13.38 | 13.05 |
| Unspent CA | 66.94 | 27.68 | 20.02 | 16.19 | 12.72 | 11.55 | 10.55 |
| Keeper Decisions | 8.86 | 10.66 | 11.27 | 11.57 | 12.04 | 12.12 | 12.14 |
| Pace | 13.35 | 13.97 | 14.02 | 14.03 | 13.67 | 13.11 | 11.83 |
| Strength | 11.78 | 12.91 | 13.36 | 13.63 | 13.77 | 13.73 | 13.46 |
| Reflexes | 9.98 | 12.64 | 13.62 | 13.89 | 14.24 | 14.51 | 14.76 |
| Unspent CA | 66.94 | 36.70 | 24.20 | 19.51 | 14.04 | 11.46 | 9.17 |

All ideal careers reached 90% and 98% of PA. At those readings the median fraction of the original key gaps closed was 0.830 → 0.972 for outfielders and 0.761 → 0.932 for keepers, with paired changes +0.142 / +0.165. All closed half the gap in at least three quarters of measured skills. Twenty-five outfielders missed PA, up from 23. All keepers reached PA. Ideal peaks ranged from age 27.38 to 28.64 and 28.74 to 29.44 respectively. Nobody peaked before 26. The medians for weeks at peak were 103 / 67.5 and for weeks within 2% of peak 313 / 332.

At PA 150 and 200, 57 / 64 and 61 / 64 ideal outfielders had a key technical range below 10 on first reaching 98% of PA. Median ranges were 7.25 and 5.95. At PA 200 they earned 163 new 18s. With one opening set to 5, the median displayed best improved by four for the positional skill and two for Decisions against the historical `five.txt`. A mental plan improved the raw Decisions best in all 72, by a median 1.545 against 1.850 in the reference.

With seed 43 and varied timing, small-club Decisions and Pace changed by +0.811 / −0.237 for outfielders and +0.882 / −0.231 for keepers at 25–30. Ideal peak medians were 27.94 and 28.98. Attainment was 167 / 192 and 24 / 24 against 168 / 192 and 24 / 24. The 98% closures were 0.972 and 0.934. The technical range check at PA 150 fell short of 85% in **both** reference and final careers (48 / 64). PA 200 had 62 / 64 in both. The shares-only repeat had the same range counts and final PA attainment. This sensitivity run changes the cohort and timing together.

In the 72-player speed comparison, the largest first-year CA gains at PA 200 from all fives, 55, 90 and 110 were 8, 25, 25 and 23, versus 6, 23, 23 and 23. The highest ending CA was 133 and every profile improved again. At CA 110, median gains at PA 125 / 150 / 175 / 200 were 1 / 4.5 / 14 / 21. Paired increments were 3 / 9 / 7. Each group's pace uses its original share and remaining balance, with 42 days of carry. The common annual factor rises from 21 to 30 with football. An earlier trial with a starting rate of 18 left just three CA between the starter and benched defender at age 26 and failed the lost-years test.

The separate high-potential skill table contained 8,064 matching careers with 64,512 readings per model. The median highest observed CA remained 171 for average starters, 155 for average unused players and 186 for elite starters. All lasting ratings stayed within scale.

The PA 160 centre-back reached 82.5% at 22 on a regular loan at an average club, compared with 77.5% on the elite youth side and 73.1% on the bench. In the separate injury check he reached 73.3% at 21 after missing age 20 versus 79.3% when healthy. By 24 the two were at 86.0% and 86.7%.

### Matched seasons with independent shares

Twelve restricted processes covered 764, 771 and 798 under the two models, first with seeds 17 / 17 / 29 and then with 43 throughout. Every process finished 1,461 consecutive days through 1 August 2030, five snapshots and 2,192 / 5,036 / 1,860 matches respectively. The reference and final had identical openings by country and ID. There were no missing results or minutes, duplicate IDs, out-of-scale lasting ratings, scored PA breaches or observation issues. All 834,990 source totals reconciled within 0.0001. Across 127,945 final balance readings, allocations stayed fixed and no remaining amount increased.

| Set | Seconds summed across countries | Largest sampled GB | Regular player-seasons | Matched records | Reference only / final only |
|---|---:|---:|---:|---:|---:|
| First | 3,567 → 3,679 | 0.947 → 0.927 | 2,018 → 2,033 | 1,140 | 878 / 893 |
| 43 | 3,466 → 3,289 | 0.950 → 0.928 | 2,027 → 2,065 | 1,120 | 905 / 944 |

Each set opened with 16,320 players including 1,544 keepers and 12,552 free agents. Player counts on the four later dates were 20,049 / 9,936 / 8,620 / 8,987 → 20,042 / 9,931 / 8,611 / 8,986 in the first set and 20,042 / 10,005 / 8,605 / 8,963 → 20,058 / 10,039 / 8,636 / 9,002 in the repeat. Free-agent departures explain much of the second-year drop. Timing varied with concurrent work.

| Population | Under 17 / 17–22 / 23–29 / 30+ | GK / defence / midfield / attack | Lasting ratings ≥18, outfield / GK | Mean PA minus scored CA, outfield / GK |
|---|---|---|---:|---:|
| Opening | 263 / 2,680 / 5,430 / 7,947 | 1,544 / 7,909 / 5,358 / 1,509 | 796 / 90 | 17.13 / 17.30 |
| First, reference end | 2,734 / 4,095 / 1,425 / 733 | 701 / 2,895 / 3,721 / 1,670 | 184 / 26 | 19.60 / 26.28 |
| First, final end | 2,773 / 4,052 / 1,424 / 737 | 701 / 2,889 / 3,759 / 1,637 | 174 / 23 | 19.75 / 26.26 |
| 43, reference end | 2,757 / 4,056 / 1,430 / 720 | 715 / 2,876 / 3,750 / 1,622 | 172 / 29 | 19.38 / 25.97 |
| 43, final end | 2,778 / 4,047 / 1,441 / 736 | 702 / 2,905 / 3,769 / 1,626 | 184 / 26 | 19.50 / 26.01 |

Require 1,800 senior minutes and a club at each end. Exclude generated IDs before matching regulars (none in the first set, 2 → 1 in the repeat). Pair by country, year, ID, age, opening position and PA. Minutes, Decisions gains and net gains across 14 technical or 13 keeper skills are medians. A flat profile changed none of those 14 or 13 skills. A visible improvement counts a player once per interval.

| Matched regulars | Pairs | Minutes | Decisions | Net technique or keeping | Flat | Visible increase |
|---|---:|---:|---:|---:|---:|---:|
| First, outfield | 947 | 2,545 → 2,515 | 0.121 → 0.128 | 0.402 → 0.393 | 15 → 15 | 207 → 212 |
| First, keepers | 193 | 2,700 → 2,700 | 0.0061 → 0.0063 | 0.422 → 0.413 | 5 → 12 | 21 → 19 |
| 43, outfield | 904 | 2,550 → 2,561 | 0.122 → 0.127 | 0.427 → 0.411 | 18 → 18 | 212 → 200 |
| 43, keepers | 216 | 2,861 → 2,595 | 0.0082 → 0.0094 | 0.491 → 0.477 | 5 → 11 | 22 → 16 |

Four keepers account for all 13 additional flat player-seasons across repeats. They were 28–31 and already at scored PA when the world opened. All had zero reserved keeper growth. The reference let some earn new keeper skills after other attributes declined. Under the new rule a fall in physical ability creates no new keeper allocation. This is a cost of preserving the lifetime limit even with regular minutes.

At ages 17–22 on entry, 167 → 173 and 195 → 182 players had all five readings and at least 5,400 minutes. Among the 95 and 104 matched outfielders the median four-year Decisions gains were 0.784 → 0.757 and 0.765 → 0.730, with minutes 7,566 → 7,494 and 7,483 → 7,199. Median CA gains were 8 → 7 and 7 → 6.5. Only five and four keepers matched. The ordinary starter advantage for the selected low ratings does not establish a general advantage under changing selection, injuries, opposition and training.

## Attribute profiles on 1 August 2026

The original checkout `497c72303` (stub build `d9d42ffaf2725c50`) reproduced all 99,494 opening rows of `8dde0387bcbdf37e` with database `c2a6a9a6173bda56`, seed 17, 16 country workers and one global Rayon worker. The earlier interrupted run contributes just that opening. The application with observations (`512cef7e385acd4d`) reproduced the five original `df60bfbd645de18e` opening, panel and prescribed technical files byte for byte. Ten days in Germany with and without detailed observation gave identical player files and decisions `d610a2ef73cb5eae`. Both world opening processes drew 0.096610844 next.

### Where the opening comes from

Both players have timing +1.5 years. Raipan’s AML, AMR and ST and Adžić’s MC, AML and AMC are tied at 20 in that order. Raipan has no prior appearances or banked football. Adžić has 84 recorded appearances. His technical, mental, physical, explosive and keeper banks are 0.96562, 0.77083, 1, 1 and 0.50652. The table shows the original build. Neither profile required a whole-profile correction after flexing missing slots.

| Player and field | Supplied | Estimate | CA fit | Overlay | Final | Mature target |
|---|---:|---:|---:|---:|---:|---:|
| Raipan, Crossing | — | 15.016 | 18.498 | 18.498 | 18.383 | 19.813 |
| Dribbling | — | 6.497 | 8.004 | 8.004 | 7.954 | 9.094 |
| Off the Ball | — | 5.250 | 6.468 | 6.468 | 6.427 | 6.929 |
| Determination | 15 | 6.162 | 7.591 | 15 | 15 | 19.488 |
| Adžić, Marking | 4 | 7.391 | 8.488 | 4 | 4 | 8.595 |
| Long Throws | 5 | 7.930 | 9.107 | 5 | 5 | 8.595 |

Raipan has one supplied outfield rating and 35 estimates. His recorded, stored and scored CA are all 90, raw 90.416, PA 123. Adžić keeps all 36 ratings including Tackling 7 and Technique 16. His recorded and stored CA are 128, scored 133, raw 133.453, PA 152. The two duplicate keeper fields and readiness are outside the 36. On copies of the 1,948 complete outfield records aged 18–29 with recorded CA 125–155, lifting technical ratings below six to six changed 1,694 ratings in 940 records, averaging 0.524 CA per affected player. For Adžić, Marking 4 → 6 and Long Throws 5 → 6 raised raw CA to 134.247. Offsetting 0.794 CA through Technique alone would lower it by 0.778.

### Projection cost before any work

The original Rust projections agree with the independent estimates to their published precision. Raipan’s targets cost 123 and retaining higher opening values gives 123.085. Adžić’s cost 152 and 154.382 respectively. For instance, the latter assumes Pace could fall from 14 to 13.430, Agility from 13 to 12.490 and Balance from 13 to 12.490. These differences measure competing demands on PA. No loss or actual PA breach follows from this calculation.

| Original panel | Players | Retained cost > PA + 1 | > PA + 3 |
|---|---:|---:|---:|
| 764 | 861 | 160 | 53 |
| 765 | 2,902 | 495 | 165 |
| 771 | 527 | 240 | 116 |
| 776 | 2,959 | 801 | 247 |
| 798 | 304 | 51 | 19 |
| Outfield | 6,715 | 1,250 | 334 |
| Keeper | 838 | 497 | 266 |

Of 3,199 sparse outfielders, 231 had a key technical range ≥10 on arrival and 894 in their targets. Across the original world 24,553 of 95,034 eligible projections missed by over one point with strengths retained (maximum 14.324). The separate 1,000 academy draws had 703 misses in 890 eligible cases (maximum 9.153). Already at potential were 4,460 and 110 respectively. Neither sample had unreachable PA or a target-only miss.

### Estimating missing ratings

The generator changes only technical residuals through age 18, before CA fitting. For standard normal draw z it uses z / √(1 + 1.75z²). A 0.05 grid used 582 sparse and 725 partial outfielders whose IDs are not divisible by five. At 1.40 the calibration median was 5.475 but the full opening median was 5.555. I replaced the point estimate criterion with the one-sided 95% upper bound (rank 312 of 582) before reading any held-out errors. The first passing step was 1.75, with median 5.314 and upper bound 5.486 versus 5.509 at 1.70. This choice used the full sample to detect instability, so the frequency check is descriptive. The hidden values remained separate.

| Supplied slots, ages 15–18, recorded CA 80–100 | Players | Estimated technical ≥18 | Key technical range ≥10 | Median | Nearest-rank p90 |
|---|---:|---:|---:|---:|---:|
| 0–1 | 715 | 222 → 8 | 169 → 18 | 7.648 → 5.360 | 11.635 → 8.343 |
| 2–35 | 951 | 89 → 3 | 40 → 4 | 4.000 → 3.922 | 8.175 → 6.982 |
| 36 | 307 | 0 → 0 | 1 → 1 | 3 → 3 | 6 → 6 |

No player in those groups had a supplied technical 18 at opening. All 307 complete controls matched in every field. The small differences from the design’s rounded percentiles come from reporting the actual nearest-rank observations here. Raipan’s revised Crossing and Dribbling were 10.988 and 7.876 before the fit, 13.843 and 9.922 after it, then 13.756 and 9.860 after the overlay and flex. Off the Ball opened at 6.572. The original 90 CA, 123 PA and Determination 15 survived. Adžić’s entire opening matched.

| Masked sample | Players | Hidden key skills | Mean absolute error per player |
|---|---:|---:|---:|
| Calibration, 15–18 and CA 80–100 | 256 | 1,157 | 2.711 → 1.994 |
| Held out, same band | 51 | 234 | 2.939 → 2.067 |
| Calibration, 20–29 and CA 125–155 | 1,498 | 6,396 | 2.330 → 2.330 |
| Held out, same band | 427 | 1,814 | 2.262 → 2.262 |

All references were present, with zero excluded fields. Both runs hid every playing value except Determination. Among 96,931 recorded players all IDs, ages, primary positions and potentials matched. Skill-derived CA changed for 184. Procedural players cannot all be paired by ID because the generated squads changed. The table gives separate distributions. Keeper ranges use key keeper skills. Technical 18s count the 14 general technical fields even for keepers.

| Opening population | Count | Median age | Median scored CA | Median key range | Estimated technical ≥18 | Range ≥10 |
|---|---:|---:|---:|---:|---:|---:|
| Recorded outfield | 86,410 | 22 | 84 | 4 | 2,316 → 847 | 2,496 → 960 |
| Recorded keeper | 10,521 | 22 | 78 | 4 | 455 → 162 | 141 → 141 |
| Procedural outfield | 1,522 → 1,523 | 20 | 54 | 4.972 → 4.566 | 23 → 28 | 24 → 22 |
| Procedural keeper | 195 | 21 → 20 | 53 | 3.986 → 4.073 | 1 → 2 | 0 → 2 |
| Academy outfield | 756 → 780 | 16 | 23 | 6.099 → 6.032 | 0 | 30 → 34 |
| Academy keeper | 90 | 16 | 5.5 → 3 | 3.037 → 3.282 | 0 | 0 |

The 50 CA 150, PA 155 strikers retained the same 17.91 average best rating and 5.30 best-minus-mean spread at the reference date. The generation-only build was `3edb013a239f732c`. With the original projection its 3,199 sparse panel outfielders had 22 opening ranges and 341 target ranges at least ten. The projected conflicts above one CA barely moved, to 1,250 outfielders and 493 keepers.

### Pricing gains on frozen openings

The first target-only comparison retained each opening strength, took the greater of ordinary low-skill support and the relative key target, then scaled the proposed gains together. With original generation (`3802a600698ae4f5`) all 95,034 eligible world projections met the one-point limit. The five exports were byte-identical to their original inputs and all 1,747 panel conflicts cleared. Among 3,199 sparse outfielders the count of target ranges ≥10 fell from 894 to 611. With revised generation (`ac4f0d4d229b4180`) all 95,080 eligible world players and 890 of 1,000 academy draws passed. Another 4,439 and 110 respectively were at PA. None were unreachable.

The core replay (`a6a5dacda0acf6ad`) gave Raipan a Dribbling target of 12.103 instead of 9.094. He reached 9.499 after one year and 11.031 after four, with Off the Ball 6.465 and 6.700. Crossing reached 18.474 and 18.982. For Adžić the Marking and Long Throws targets fell from 8.595 to 8.038 and 8.172. He reached 6.165 and 6.087 after one year, 6.978 and 6.778 after four. His four-year gains were 0.391 and 0.194 smaller. With revised generation Raipan started at 9.860 in Dribbling and reached 10.514 and 11.834. Adžić was unchanged between openings.

On original openings, 909 of 923 ordinary starters with at least three weak technical skills and a strength improved three by at least 0.10. All four median weak-minus-strong differences were positive. In the fixed ideal panel 169 of 192 outfielders and all 24 keepers reached PA. At 98%, median closure was 97.18% and 93.34%. At PA 150 and 200 respectively, 57 and 61 of 64 had key technical ranges below ten.

Two earlier checks identified displacement. With the same revised openings, 41 keepers who had gained 0.10 in Decisions in the first prescribed year fell below it and none crossed the other way. Their median target fell from 9.692 to 9.519 and their gain from 0.107 to 0.092. Only 518 of 735 passed, against 559 with generation alone. The target change on original openings gave 519 against 560. A centre-back also fell outside the required one-to-three point Stamina decline from 29 to 35. These trials used the original training and match response throughout.

### Keeping the role while fitting the budget

A second fit protects gains already projected for the role and the player's physical development when the total cost exceeds PA. It uses the existing eighth-power price preference relative to the most expensive skill at the position. It can reserve at most one more ordinary gain before scaling. The key-skill and protected targets compete by taking the larger value. The final fraction still charges every positive gain together. The projection preserves unpriced and excluded mental weights where order and cost allow, then checks the compact targets again at the actual PA.

The table separates the starting value from earned progress on the ordinary calendar. Each starter played 14,490 official minutes over four years, or 15,075 including friendlies. “Development” replays the original opening with revised targets. For Adžić the original and generation-only rows coincide, as do development and both.

| Player and field | Rules | Start | Target | Year 1 | Year 4 | Four-year gain |
|---|---|---:|---:|---:|---:|---:|
| Raipan, Dribbling | Original | 7.954 | 9.094 | 8.060 | 8.592 | 0.639 |
| | Generation | 9.860 | 11.661 | 10.035 | 10.879 | 1.019 |
| | Development | 7.954 | 12.003 | 9.442 | 10.943 | 2.989 |
| | Both | 9.860 | 12.956 | 10.523 | 11.848 | 1.988 |
| Off the Ball | Original | 6.427 | 6.929 | 6.454 | 6.619 | 0.192 |
| | Generation | 6.572 | 7.234 | 6.608 | 6.827 | 0.255 |
| | Development | 6.427 | 7.029 | 6.459 | 6.659 | 0.232 |
| | Both | 6.572 | 7.342 | 6.614 | 6.871 | 0.298 |
| Crossing | Original | 18.383 | 19.813 | 18.494 | 19.113 | 0.730 |
| | Generation | 13.756 | 17.275 | 14.170 | 15.684 | 1.927 |
| | Development | 18.383 | 19.573 | 18.475 | 18.989 | 0.606 |
| | Both | 13.756 | 17.058 | 14.048 | 15.504 | 1.748 |
| Adžić, Marking | Original | 4 | 8.595 | 6.395 | 7.369 | 3.369 |
| | Both | 4 | 8.044 | 6.168 | 6.983 | 2.983 |
| Long Throws | Original | 5 | 8.595 | 6.216 | 6.972 | 1.972 |
| | Both | 5 | 8.178 | 6.089 | 6.781 | 1.781 |
| Technique | Original | 16 | 16.922 | 16.058 | 16.286 | 0.286 |
| | Both | 16 | 16.759 | 16.047 | 16.234 | 0.234 |

Raipan’s combined Dribbling advantage after four years splits into 1.906 at creation and 1.349 more earned. Crossing stayed higher, with a much smaller opening advantage. The original winger's projected Crossing lead fell from 10.718 to 7.570. Retaining opening strengths scored 123.055 on his frozen opening and 123.069 on the revised one. Adžić's retained score fell to 152.203. His Marking improved by almost three but finished just below a displayed seven. The original four-year skill-derived CAs were 106 and 141. With both changes they were 105 and 140.

With the combined rules, the 25-minute copies played 4,025 official minutes and the unused copies trained without playing. In starter, substitute and unused order, Raipan gained 1.988 / 1.215 / 0.839 in Dribbling and 0.298 / 0.162 / 0.145 in Off the Ball. Adžić gained 2.983 / 2.787 / 2.662 in Marking and 1.781 / 1.587 / 1.471 in Long Throws.

### Ideal careers at the same ability

Both core executables (`b99f6f0c9df60117` and `2725ab587d10e138`) ran 1,080 careers per seed, five paths for 216 profiles. The ideal path started at 55% of PA rounded to the nearest point, with neutral timing, coaching 20, full facilities, fitting starts at rating 8, ambition and professionalism 20, no individual focus and no missed work. Each contributed 939 Mondays and 65,520 official minutes from age 18 through 36. Neither run missed a week. Every ideal player had at least one eligible skill, reached both percentage milestones and closed half the gap in at least three quarters of those skills by 98%.

The table shows median player closure, with one vote per person. The change column uses individual paired changes between milestones, in percentage points. Eligibility is fixed within a career. A new target can change which skills have at least one point of room between versions. The peak column uses each player's first best week.

| Seed 17, fixed timing | People | Skills | 90% | 98% | Change | At PA | Peak |
|---|---:|---:|---:|---:|---:|---:|---:|
| Original outfield | 192 | 2,323 | 82.23% | 97.08% | +14.92 | 99.90% | 99.85% |
| Revised outfield | 192 | 2,342 | 82.91% | 97.17% | +14.30 | 99.90% | 99.86% |
| Original keeper | 24 | 124 | 76.10% | 93.25% | +17.21 | 99.13% | 99.13% |
| Revised keeper | 24 | 124 | 76.01% | 93.30% | +17.38 | 99.10% | 99.10% |

At 98%, the mean of players' mean eligible ratings and gains was 14.462 / +3.720 → 14.441 / +3.726 outfield and 13.505 / +3.992 → 13.502 / +3.989 in goal. No eligible skill was flat. At PA the outfield denominator was 167 people with 2,005 skills originally and 169 with 2,052 afterwards. The remaining 25 → 23 never reached PA. All 24 keepers reached PA in both runs. No career exceeded PA.

| Outfield range at 98% | Below ten out of 64 | Median range | New displayed 18 in a key technical skill |
|---|---:|---:|---:|
| Fixed PA 150 | 42 → 57 | 9.406 → 7.254 | 45 → 40 |
| Fixed PA 200 | 41 → 61 | 8.361 → 5.946 | 59 → 59 |
| Varied PA 150 | 33 → 48 | 9.871 → 7.618 | 56 → 54 |
| Varied PA 200 | 43 → 62 | 7.609 → 5.699 | 63 → 63 |

For timing, first take the median age of all weeks tied for each player's best rounded skill-derived CA. Group medians moved from 28.021 to 28.031 outfield and 29.028 to 29.119 in goal. Individual ages spanned 27.364–29.426 and 28.764–29.522. The keeper lead increased from 1.007 to 1.088 years.

**Sensitivity.** Seed 43 with varied timing also had complete 90% and 98% observations and full breadth. For outfielders the eligible skill count moved from 2,296 to 2,303, median closure at 98% from 97.04% to 97.14% and paired change from +14.77 to +14.51 points. For keepers the counts were 130 → 131, closure 93.42% → 93.61% and paired change +16.29 → +16.71. PA attainment was 166 → 169 out of 192 and 24 → 24 out of 24. Peak ages moved from 28.050 to 28.026 and 28.932 to 28.999. The 0.973-year lead and the PA 150 range improved but both still miss the fixed-panel standards in this sensitivity run.

### Ordinary careers across all five countries

Each version replayed 7,553 players in three roles with 209 observed Mondays, no missing observations and both anniversaries. All starters received the same minutes. These medians first average each person's skills, then give one vote to each player. Both skill sets use original membership even for an estimate that moved to another band. The key band is 7 to below 16 in the trainable groups. Below six uses all present outfield technical or keeper craft skills.

| Fixed band | People | Skills | Measure | Original | Generation | Development | Both |
|---|---:|---:|---|---:|---:|---:|---:|
| Outfield key | 6,715 | 74,251 | Target | 12.083 | 12.069 | 12.088 | 12.070 |
| | | | Year 1 gain | 0.306 | 0.302 | 0.301 | 0.296 |
| | | | Year 4 gain | 1.000 | 0.992 | 0.988 | 0.983 |
| | | | Year 4 level | 11.285 | 11.263 | 11.268 | 11.245 |
| Keeper key | 838 | 4,796 | Target | 11.844 | 11.851 | 11.889 | 11.899 |
| | | | Year 1 gain | 0.232 | 0.234 | 0.200 | 0.200 |
| | | | Year 4 gain | 0.884 | 0.891 | 0.821 | 0.821 |
| | | | Year 4 level | 11.004 | 11.003 | 10.955 | 10.956 |
| Outfield below six | 5,795 | 18,109 | Year 4 gain | 1.874 | 1.793 | 1.800 | 1.722 |
| | | | Year 4 level | 6.881 | 6.889 | 6.803 | 6.815 |
| Keeper below six | 678 | 2,820 | Year 4 gain | 1.912 | 1.927 | 1.760 | 1.756 |
| | | | Year 4 level | 6.436 | 6.431 | 6.259 | 6.262 |

Against original development on the same raw openings, 15,837 outfield key targets rose and 41,158 fell by more than 0.00001. Four-year gains increased in 16,681 and decreased in 37,524. For keepers 1,673 targets rose and 2,412 fell, with 1,114 larger and 2,368 smaller gains. Pricing existing strengths costs some progress elsewhere.

With both changes, exactly flat four-year key readings fell from 6,417 to 4,457 outfield and from 1,108 to 656 for keepers. Of the revised flat readings, 4,043 and 656 had no higher opening target. The remaining 414 had repetitions and a higher target. The annual snapshots do not establish whether work and room coincided or how each event settled. Their cause is unknown. One keeper's Acceleration fell by 0.0000019 in every version. Neither of the two flat readings in the frozen below-six outfield group was unique to the combined version.

| Starter outcome | Original | Generation | Development | Both |
|---|---:|---:|---:|---:|
| Outfield reaching 90% | 1,091 | 1,079 | 839 | 829 |
| Keeper reaching 90% | 49 | 49 | 2 | 2 |
| Outfield median CA gain / closing share of PA | 18 / 84.96% | 17 / 84.88% | 17 / 84.71% | 17 / 84.67% |
| Keeper median CA gain / closing share of PA | 16 / 82.42% | 16 / 82.42% | 15 / 81.08% | 15 / 81.08% |

The drop in ordinary 90% attainment is a regression, especially for keepers. Neither 98% nor PA was reached within four years under any version. Two outfield starters had no eligible one-point gap after the revised projection, against none before. They remain in the cohort. Median opening CA and remaining points were 68 / 33 and 65 / 34 in every version.

On the original openings the year-one median weak-minus-strong difference moved from +0.097 to +0.360 for 1,782 outfield technical pairs, +0.850 to +0.808 for 75 keeper pairs, +0.00012 to +0.020 for 62 judgement pairs and +0.305 to +0.332 for 229 physical pairs. Of 923 with three or more weak technical skills, 910 → 907 improved three by at least 0.10. Reclassifying at the revised opening gives 1,001 / 75 / 61 / 231 pairs with medians +0.428 / +0.808 / +0.026 / +0.300 and 420 of 430 meeting the breadth test.

### Prescribed work and earlier career checks

Development alone (`7c84c720c5637135`) reproduced all five original opening files. The combined application (`aa89409f5bafb2ee`) reproduced all five generation-only openings and the generation-only annual opening. No eligible player missed either projection bound in either world. The largest retained excess was 0.99947 and the revised academy maximum was 0.98394. The count with any weight at its limit fell from 3,118 to 911 in the world and from 788 to 346 in the 1,000 academy draws. Of 3,199 sparse panel outfielders, 894 original target ranges of at least ten became 341 with generation alone, 609 with development alone and 196 with both.

The table counts players gaining at least 0.10 after 52 weeks and 0.25 after 208, with identical weekly practice and 34 full matches per year. The last column gives first-year median gains with 90, 15 and zero match minutes in the combined build. The technical comparison excluded 38 outfielders already at 18. The earlier `measure-*` judgement selection excluded 48 outfielders and 29 keepers already at target plus 312 and 74 with less than 0.50 room. These exclusions stayed fixed.

| Family | People | Original | Generation | Development | Both | Median 90 / 15 / 0 |
|---|---:|---:|---:|---:|---:|---:|
| Outfield technique | 6,677 | 5,726 / 6,632 | 5,753 / 6,636 | 5,604 / 6,575 | 5,607 / 6,579 | 0.335 / 0.158 / 0.141 |
| Keeper craft | 838 | 743 / 836 | 746 / 836 | 735 / 833 | 737 / 832 | 0.237 / 0.061 / 0.046 |
| Outfield judgement | 6,355 | 5,061 / 6,195 | 5,150 / 6,239 | 5,071 / 6,193 | 5,163 / 6,234 | 0.233 / 0.078 / 0.053 |
| Keeper judgement | 735 | 560 / 694 | 559 / 692 | 569 / 692 | 570 / 692 | 0.184 / 0.043 / 0.031 |

The ordinary, prescribed, ageing and ideal thresholds passed with the revised targets alone. The training split, work response, minutes, event costs for identical proposals, pace, settlement and ledger rules remain unchanged. The centre-back's Stamina loss again fell within 1–3. Replaying a session, a move or a stale stored CA gives no second budget.

- In 648 pace cases the maximum first-year PA 200 gains from all fives, 55, 90 and 110 were still 6, 23, 23 and 23. The largest ending CA was 133. Every path improved again through year four. For the 72 players starting at 110 the median first-year gains at PA 125 / 150 / 175 / 200 changed from 2 / 4 / 15 / 22 to 1 / 4 / 14 / 22. Paired increments were 3 / 10 / 7.
- Compared to the original isolated `five.txt` projections, median displayed best improvements changed from +3 to +4 for the positional skill, +2 to +2 for Decisions and +3 to +5 for Pace. All 72 mental plans improved Decisions further, with a median raw benefit of 1.855 against 1.791.
- The seven-path PA 200 grid covered 8,064 careers. By 22, 1,024 of 1,024 elite outfield starters and 80 of 128 keepers earned a new technical or keeper 16, against 1,024 and 117. By 25 all did. Counts with a new 18 at 25 fell from 1,011 to 999 and 120 to 78. Counts gaining over three in a skill by 25 fell from 965 to 922 and 128 to 113. Among the 288 enhanced-club players at CA 110, median Decisions growth to 25 was 4.941 for starters, 3.989 in rotation and 2.866 unused, versus 5.144 / 4.190 / 2.774. Median Aggression growth stayed zero.
- The ten-day Germany control with both changes yielded matching annual and detailed player files and decisions `edf79d95770a1cff`. The two flat Long Throws readings from the frozen below-six sample were 2000391033 and 2000455430. With revised openings they started at 7.591 and 7.310, with room and zero recorded repetitions. Both were flat with either development model.

### Reproduction check

A fresh combined build (`043ad9d84f40c850`) reproduced all seven opening experiment files, the four panel files for 798 and the ten-day Germany player file byte for byte. Decisions matched `edf79d95770a1cff`. Replaying both named profiles and the 304-player panel gave identical JSON records after sorting the six and 912 career rows respectively. This checks inputs, membership, raw values, targets, limits and earned gains across all three roles. The named profiles remain separate from the five-country totals.

### Matched restricted seasons

The original `d9d42ffaf2725c50` and combined `aa89409f5bafb2ee` stub applications each ran countries 764, 771 and 798 in separate processes, four country workers and one Rayon thread. The first set used seeds 17, 17 and 29. The repeat used 43 throughout. Every run completed 1,461 consecutive days through 1 August 2030, five snapshots and 2,192 / 5,036 / 1,860 matches respectively. There were no missing results, minutes or ledger intervals, duplicate snapshot IDs, reported observation issues, out-of-scale lasting skills or scored PA breaches. All 834,930 family totals reconciled within 0.0001. Seconds sum elapsed time across three runs. Concurrent work varied, so these are resource observations.

| Set | Seconds, original → combined | Largest sampled GB | Regular player-seasons | Matched records | Original only / combined only |
|---|---:|---:|---:|---:|---:|
| First | 2,659 → 2,476 | 0.955 → 0.962 | 2,002 → 2,043 | 1,028 | 971 / 1,012 |
| 43 | 2,337 → 2,296 | 0.975 → 0.958 | 2,030 → 2,053 | 1,023 | 1,007 / 1,029 |

Each set opened with 16,320 players, including 1,544 keepers. In order of ages under 17, 17–22, 23–29 and 30+, the counts were 263 / 2,680 / 5,430 / 7,947. The first set closed at 2,773 / 4,025 / 1,427 / 712 → 2,720 / 4,116 / 1,441 / 722, including 707 → 698 keepers. The repeat closed at 2,746 / 4,066 / 1,443 / 731 → 2,764 / 4,052 / 1,434 / 710, including 703 → 693 keepers. The restricted populations include free agents. Their composition changes substantially under both rules.

The regular threshold is 1,800 actual senior minutes and a club at each end. Before matching, remove generated IDs (3 / 3 player-seasons in the first set and 0 / 1 in the repeat). The table matches recorded players in the same year, country, age, opening position and PA. Minutes, Decisions gains and signed sums across the technical or keeper family are medians. A displayed increase counts a person once per interval.

| Set and family | Matched | Minutes | Decisions | Family gain | Flat | Displayed increase |
|---|---:|---:|---:|---:|---:|---:|
| First outfield | 836 | 2,588 → 2,537 | 0.124 → 0.121 | 0.425 → 0.419 | 11 → 11 | 178 → 177 |
| First keeper | 192 | 2,445 → 2,790 | 0.002 → 0.013 | 0.499 → 0.309 | 4 → 4 | 17 → 13 |
| 43 outfield | 819 | 2,559 → 2,530 | 0.126 → 0.115 | 0.360 → 0.360 | 7 → 10 | 180 → 184 |
| 43 keeper | 204 | 2,805 → 2,760 | 0.006 → 0.011 | 0.481 → 0.322 | 5 → 5 | 16 → 14 |

For ages 17–22 at entry with five snapshots and at least 5,400 total minutes, the first set qualified 188 → 181 and the repeat 171 → 191. Among the 79 / 91 matched outfielders, four-year median minutes were 7,617 → 7,295 and 7,515 → 8,034. Median skill-derived CA gains were 8 → 7 in both. The largest single technical gain per person had median 1.376 → 1.357 and 1.148 → 1.083. Only four and five keepers were matched, at 8,715 → 9,120 and 7,230 → 8,220 minutes. Their median CA gains were 6 → 3.5 and 7 → 5 and their median best single-skill gains 1.314 → 0.720 and 1.553 → 1.074. The small samples and different minutes limit attribution.

### Full world comparison stopped early

The original `d9d42ffaf2725c50` annual run stopped at the user's request after **611 of 1,461 days** through 3 April 2028. It recorded 113,505 matches, no missing results, 16,573 seconds elapsed and 15.745 GB peak sampled resident memory. The first anniversary contained 192,385 players. Across the 97,770 players present at both snapshots, all 488,850 family totals reconciled within 0.0001. No opening or first-anniversary snapshot showed missing minutes, a scored PA breach or an out-of-scale lasting skill.

Only the first annual interval is complete. The combined `aa89409f5bafb2ee` world was cancelled before it started. No matched full-world outcome is available. The earlier interrupted 688-day run remains separate.

### What the comparisons tell us

The strongest evidence supports the change to estimated youth ratings. The held-out teenage error fell about 30%. With the original development model, 49 of 838 ordinary keepers reached 90% of PA on each set of openings. With the revised development model, just 2 of 838 reached that milestone on either set. The median closing share of PA moved from 82.42% to 81.08%. The drop was especially pronounced among players approaching 90%.

The loss goes beyond that threshold. In the two restricted samples the median net keeper skill gain fell by 38% and 33%. In the first sample, median minutes rose. Different match opportunities may contribute, but the fixed-calendar result also shows a slowdown at equal minutes. The ideal careers still achieved strong gap closure. That measures progress toward each version's own targets and cannot establish equal growth in absolute ratings.

Even the improved weak-versus-strong difference needs care. On the same original outfield openings, the median first-year gain across weak technical skills fell from 0.930 to 0.898, while the median gain across strengths fell from 0.729 to 0.429. The larger relative advantage coexists with slower growth in both bands. Raipan's Dribbling is a clear individual improvement. The ordinary panel gives little evidence of a general acceleration of weak skills.

### Follow-up on keeper development and individual physical limits

The replay with build `8031f237f7e1e65f` uses the same revised openings, calendars and three roles as the earlier combined run. The two versions had identical starting skills for all 838 keepers. The comparison below concerns controlled careers. The restricted and full-world observations above predate this follow-up.

The earlier projection let some keepers finance skill gains with physical losses that never happened. Charging for the body they already had narrowed their remaining keeper targets. Of the 49 original starters reaching 90%, all 49 had this problem. Their mean keeper skill gains over four years, weighted by positional CA cost, went from 8.45 points originally to 5.74 after pricing and 7.53 here. Thirty of the original 49 reached 90% again, along with eight others.

The new fit preserves the slope of a keeper speciality that can reach 20 early when the budget permits. Where keeping existing physical strengths consumes some remaining ability, meaningful football opens a greater share of the affordable keeper targets. The adjustment reaches full strength when the cost is a quarter of the remaining ability. It gives no extra room without football and fades at the age-adjusted upper limit. Training still consolidates the same fraction of match progress.

| Four years, 838 keeper starters | Previous combined | Follow-up |
|---|---:|---:|
| Reached 90% of PA | 2 | 38 |
| Median share of PA at year four | 81.08% | 82.05% |
| Median CA gain | 15 | 16 |
| Median gain summed across keeper skills | 12.18 | 12.92 |
| Median Reflexes gain | 1.43 | 1.59 |
| Median Handling gain | 1.00 | 1.12 |
| Pace gain of at least 0.10 | 240 | 518 |

Median keeper skill gains for substitutes went from 7.10 to 7.11 and for unused keepers from 6.15 to 5.95. Among 6,715 outfield starters, 90% attainment moved from 829 to 820. Their median CA gain remained 17. No starter reached 98% in four years. On the original frozen cases Raipan gained 2.879 in Dribbling and 0.228 in Off the Ball and retained stronger Crossing. Adžić gained 2.894 in Marking and 1.720 in Long Throws.

**Physical development.** Each lasting physical attribute receives a separate bound at the first projection. Its maximum gain is `1.5 + opening × (0.15 + remaining family maturation)`. The limit rounds to tenths and stops at 20. The actual target competes for PA and can be lower. A developing body can reserve up to a quarter of its remaining physical maturation share times the opening rating, reduced proportionally for less than 60 CA left. Released capacity goes to technique or keeper skills. A change of club or training plan cannot raise the bound.

| Opening rating across 7,553 starters | Players | Median after four years | Largest gain before | Largest gain now |
|---|---:|---:|---:|---:|
| Pace below 7 | 381 | 6.97 | 3.47 | 2.68 |
| Pace 14 or higher | 581 | 15.09 | 4.68 | 4.68 |
| Strength below 7 | 787 | 6.66 | 5.78 | 2.79 |
| Strength 14 or higher | 280 | 15.60 | 4.65 | 4.65 |

Of the 381 slower players, 361 gained at least 0.10 in Pace. None exceeded 8.69 at year four. Keeper 2000478998 started with Pace 3, Strength 1, Handling 13 and Reflexes 13. He finished at 4.87, 2.75, 13.69 and 13.70. Before this follow-up he finished at 6.47, 6.78, 13.51 and 13.51. The seed 17 projection audit had zero misses beyond one CA among 95,080 eligible opening players and 890 eligible academy intakes, including with existing strengths retained.

**Ageing and keeper experience.** In the first trial (`7e04ab6fc84c48b0`), ideal outfielders' median Strength rose from 12.28 at 30 to 12.69 at 35. A stamina loss was raising the limit for strength. Each physical rating now also respects its own retained peak after 27. This change alone (`825cdba66f17eafc`) left all 22,659 ordinary career records unchanged, but the median ideal peak ages of 27.935 and 28.860 were only 0.925 years apart. The final model uses 420 effective, well-prepared appearances for keeper experience instead of 405. Other families stay at 330. All 38 ordinary keepers who had reached 90% still did so.

With seed 17 and fixed timing, the median peak age was 27.935 for outfielders and 29.095 for keepers, a 1.160-year gap. All 216 ideal careers reached 98% of PA. At that milestone, median closure of the individual key skill gaps was 97.17% for outfielders and 93.11% for keepers. In total 169 of 192 outfielders and 24 of 24 keepers reached PA. No week exceeded PA. The table shows group medians on the same careers at each age.

| Group and rating | 18 | 22 | 27 | 30 | 35 |
|---|---:|---:|---:|---:|---:|
| Outfield Pace | 13.10 | 15.26 | 15.26 | 14.77 | 12.54 |
| Outfield Stamina | 11.02 | 13.93 | 14.97 | 14.61 | 12.51 |
| Outfield Strength | 9.23 | 11.33 | 12.19 | 12.18 | 11.88 |
| Keeper Pace | 13.35 | 14.11 | 14.10 | 13.73 | 11.88 |
| Keeper Strength | 11.78 | 13.46 | 14.23 | 14.23 | 13.82 |
| Keeper Reflexes | 9.98 | 13.39 | 15.50 | 15.79 | 15.74 |

In the separate 8,064-career PA 200 grid, 75 of 128 elite keeper starters earned a new displayed keeper 18 by age 22, up from 4. By 25 the count rose from 78 to 119. Among 1,024 elite outfield starters the count with a new technical 18 by 25 fell from 999 to 968. The varied timing figures in the earlier section apply only to the earlier builds.

## Practice across the whole profile

A low rating could get stuck even when the player practised it. The model projected only the height above 110/19, about 5.79. A low opening skill could end up with a mature target barely above its starting value. Secondary skills above the ordinary limit also had to wait for the fourth power of elapsed development. Extra repetitions did little while those limits were closed.

The revised drill keeps at least 90% of every ordinary component and all individual additions. Booked work stays protected. Up to 10% moves to lower ratings within the same active practice group. The player’s current shortfall and spread determine the share, with preference for skills missing from the drill. The advantage fades to zero by 7. A uniform group supplies no transfer. Matches still use the actual position.

At creation the fit allows several weaknesses to share the remaining potential, including unpriced skills. It resizes the profile at the same potential, protecting important positional strengths and physical development from the combined cost. Readiness no longer enters the order constraint on lasting physical skills. Weak secondary skills can use more of the progress earned since creation. The response to useful work rises by at most a factor of two, tapers with the same shortfall as the practice split and still ends at the applicable limit. No work is banked from an absence. An existing fitted profile keeps its original targets.

### Ordinary daily careers

The [reproduction procedure](README.md#comparing-weaknesses-with-strengths) starts on 1 August 2026. Countries 764, 765, 771 and 776 contributed 861, 2,902, 527 and 2,959 players at seed 17. Country 798 contributed 304 at seed 29. All 7,553 were recorded squad players aged 17–22 with at least 15 ability points remaining. Opening exports from application builds `eef8ea37fae3708c` and `df60bfbd645de18e` were byte-identical in each country. Both used database `c2a6a9a6173bda56`. The original prescribed reports also matched the earlier paced build byte for byte.

Core builds `af040a3627948c58` (original), `c7c8233476f904c6` (practice split) and `94402a461e9326b2` (complete) each yielded 135,954 player, role, group and anniversary rows. Opening bands and minutes matched throughout. No readings were missing. The first experiment shared 10% of strong drill components. On its own it raised the number of practised weak technical skills from 3,296 to all 5,062 among players with both bands. Just 20 of the 923 with at least three technical weaknesses improved three by 0.10, up from 15. With the new limits and response **910 of 923** passed in year one and **922** by year four. The higher practice shares were unnecessary.

Starter results below use the mean raw gain per player within each opening band. Each median difference is calculated from pairs on the same player. The two band medians can belong to different people. “Ahead” counts players whose mean weak gain exceeded their mean strength gain.

| Group | Year | Players | Median weak gain | Median strength gain | Original median difference | Revised median difference | Ahead | Flat weak skills |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Outfield technique | 1 | 1,782 | 0.930 | 0.729 | −1.027 | +0.097 | 947 | 0 / 5,062 |
| Keeper craft | 1 | 75 | 1.172 | 0.229 | −0.439 | +0.850 | 65 | 0 / 225 |
| Judgement | 1 | 62 | 0.316 | 0.319 | −0.633 | +0.00012 | 31 | 9 / 78 |
| Physical | 1 | 229 | 0.644 | 0.295 | −0.233 | +0.305 | 159 | 4 / 282 |
| Outfield technique | 4 | 1,782 | 1.743 | 2.015 | −2.394 | −0.455 | 714 | 0 / 5,062 |
| Keeper craft | 4 | 75 | 1.900 | 1.414 | −2.012 | +0.518 | 45 | 0 / 225 |
| Judgement | 4 | 62 | 0.818 | 1.714 | −2.487 | −0.848 | 18 | 9 / 78 |
| Physical | 4 | 229 | 1.405 | 0.772 | −0.657 | +0.556 | 157 | 0 / 282 |

**Judgement was effectively tied in year one.** Only 62 players had both bands. In year four, strengths gained more in judgement and outfield technique as the early advantage faded. The mean level of the opening strengths stayed above the mean of the opening weaknesses in every paired starter row at both readings. Among the 99 outfield players with Marking below 6 and Dribbling from 14 to below 17, Marking gained more for 72 after one year and 56 after four. The original counts were zero at both readings.

Include players without strengths to see how many skills still stalled. These are counts of skills for regular starters in year one. A zero-weight skill stays in the figures even if it gets no match work.

| Group | Players with weak skills only / strengths only / neither | Weak skills | Zero weight | Practised | Gained ≥0.10 before → after | Flat before → after | Crossed a whole rating |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Outfield technique | 4,013 / 365 / 555 | 18,109 | 814 | 18,102 | 517 → 17,823 | 677 → 0 | 14,806 |
| Keeper craft | 603 / 66 / 94 | 2,820 | 903 | 2,819 | 30 → 2,599 | 940 → 3 | 2,049 |
| Judgement | 3,826 / 322 / 3,343 | 9,103 | 894 | 9,103 | 67 → 729 | 6,080 → 1,600 | 483 |
| Physical | 1,259 / 1,956 / 4,109 | 1,832 | 185 | 1,832 | 451 → 1,745 | 773 → 43 | 1,194 |

By year four, 3,959 of the 9,103 weak judgement ratings had gained 0.10, up from 1,059 originally. Another 1,596 remained exactly flat. The fit respects the order of stronger mental attributes, including those outside training. These counts alone cannot identify the cause of an individual stall.

The next table gives the median paired difference for each role. Starters played 3,600 official minutes and 3,780 development minutes in year one, then 14,490 and 15,075 cumulatively by year four. The corresponding substitute totals were 1,000 and 1,180, then 4,025 and 4,610. Unused players trained with zero minutes.

| Group | Year 1 starter / substitute / unused | Year 4 starter / substitute / unused |
| --- | ---: | ---: |
| Outfield technique | +0.097 / +0.148 / +0.173 | −0.455 / +0.019 / +0.115 |
| Keeper craft | +0.850 / +0.915 / +0.893 | +0.518 / +0.965 / +1.094 |
| Judgement | +0.00012 / +0.036 / +0.033 | −0.848 / −0.023 / +0.057 |
| Physical | +0.305 / +0.275 / +0.255 | +0.556 / +0.480 / +0.435 |

A larger difference can reflect slower strength growth. In every group, the median weak gain and median strength gain each ranked starters above substitutes above unused players at both readings. For example, four-year technical strength gains were 2.015, 1.297 and 1.108 respectively. The corresponding weak gains were 1.743, 1.489 and 1.355.

### Examples and checks on the rest of the career

For 2000487699 the recorded opening scored 81 against potential 150. A second copy changed Dribbling before fitting. Under regular starts, both retained higher Dribbling than their four opening weaknesses through the fourth anniversary.

| First-year ending value | Original | Practice split | Complete |
| --- | ---: | ---: | ---: |
| Marking from 3, Dribbling started at 14 | 3.106 | 3.138 | 4.858 |
| Dribbling from 14 | 15.568 | 15.543 | 15.286 |
| Marking from 3, Dribbling started at 15 | 3.072 | 3.092 | 4.857 |
| Dribbling from 15 | 16.615 | 16.588 | 16.345 |

For the first copy Tackling rose from 2 to 3.616, Heading from 3 to 5.461 and Positioning from 3 to 3.230. The second reached 3.616, 5.455 and 3.211 respectively. The 18-year-old keeper’s distribution rose from 3 to 5.546, Positioning from 4 to 5.667 and Strength from 5 to 6.229. Handling reached 11.354. Generic outfield Passing gained nothing. The full-back test checks that 52 ordinary Crossing sessions can raise unpriced Long Throws by at least 0.10. Match-only work in that position gave zero gain.

**Prescribed practice.** Use the same highest-weight keys and eligibility as the earlier five-country comparison. Each row gives the count passing 0.10 at week 52 and 0.25 at week 208. The medians use the same practice with 90, 15 and zero minutes in each of 34 annual matches.

| Skill | Players | First year | Fourth year | First-year median gain at 90 / 15 / 0 minutes |
| --- | ---: | ---: | ---: | ---: |
| Outfield technique | 6,677 | 5,726 (85.76%) | 6,632 (99.33%) | 0.353 / 0.169 / 0.151 |
| Keeper craft | 838 | 743 (88.66%) | 836 (99.76%) | 0.310 / 0.098 / 0.066 |
| Outfield judgement | 6,355 | 5,061 (79.64%) | 6,195 (97.48%) | 0.233 / 0.075 / 0.051 |
| Keeper judgement | 735 | 560 (76.19%) | 694 (94.42%) | 0.178 / 0.041 / 0.029 |

Thirty-eight primary skills started at 18 or higher. The original judgement panel excluded 463 players. Against that original fit 3,349 judgement targets rose and 3,745 fell. Reselecting would admit 152 players and remove 87. The comparison retains the original panel. Keeper judgement lost ground against the previous 80.27% and 99.73%, though both revised results clear the 75% and 85% requirements. The earlier attempts that spread potential without protecting role skills also missed the keeper judgement requirement. Some faster variants compressed early and late development or reduced the cost of sitting out. Those trials were discarded.

**Career checks.** The nine ordinary PA 150 starters peaked at 139–142 in skill-derived ability. The median of weekly peak ages was 29.97 for the eight outfielders and 31.97 for the keeper. In the enhanced-coaching grid at PA 200, the 1,152 copies per path had median ability 176 as starters, 167 in rotation and 161 when unused at age 25.

Of the 216 ideal careers, 167 of 192 outfielders and 24 of 24 keepers reached PA. The previous outfield count was 168. Median peak ages were 28.021 and 29.028, a narrow pass on the one-year separation. Individual peak ages ranged from 27.34 to 29.42 and from 28.63 to 29.54 respectively. All weekly ability readings respected PA.

For the 72 paired PA 200 profiles with one skill reset to 5, median displayed personal bests rose by three points for the positional skill and two for Decisions compared with the original `five.txt` projections. A mental plan improved the raw Decisions best in all 72, with a median additional 1.79. At PA 200 the maximum first-year gains from all fives, CA 55, 90 and 110 were 6, 23, 23 and 23 CA. The highest first-year ending ability was 133. Every path continued improving between years one and four. At CA 110 the median first-year gains for PA 125, 150, 175 and 200 were 2, 4, 15 and 22. Median paired increments were 2, 10.5 and 6.

### Observed season in country 771

The restricted match-stub simulation ran for 365 days to 1 August 2027 at seed 17 with four workers. Compare `df60bfbd645de18e` with the first year of `8dde0387bcbdf37e`. Both sides had the same 1,487 weak trainable ratings among 538 recorded players aged 17–22 with an annual skill interval, across all playing times and ability gaps. The same opening skill can contribute to both sources. A blocked event means the current rating met or exceeded the applicable limit when there was work.

| Observation | Earlier season | Revised season |
| --- | ---: | ---: |
| Skills with session work | 697 | 871 |
| Blocked session events / positive work events | 46,702 / 107,239 | 14,182 / 590,568 |
| Skills with match work | 816 | 818 |
| Blocked match events / positive work events | 4,003 / 13,665 | 363 / 13,296 |
| Exactly flat skills | 1,207 | 607 |
| Gained at least 0.10 | 70 | 764 |

An event here is one skill in one session or match. Sharing a drill generates more skill observations inside the same session. Across the annual skill rows the largest absolute discrepancy between recorded repetitions and retained plus received plus individual work was below 0.00006. The ten-day observation control produced identical `players.txt` files and the same decision fingerprint `d610a2ef73cb5eae`.

Player 2000332435 had 2,485 development minutes, against 2,601 in the earlier season. Marking previously rose from 3 to 3.0000005 despite 52 positive sessions and 34 matches. Now 0.882 retained repetitions plus 1.192 redirected repetitions led to 1.618 points from practice. Match work added 0.398. The skill reached 5.017. Tackling rose from 4 to 5.097 and Positioning from 3 to 5.840. Dribbling remained strongest among these four at 14.266. Selection and minutes can diverge once the simulation changes.

This observed comparison ends after one year. The four-year results above are controlled careers. The earlier world run stopped after 688 days, so its later anniversaries remain unavailable. Neither the controlled example nor the earlier world observations establish the training history behind the public player page.

## Judgement and career peaks

There is no single peak birthday. These measurements follow lasting skills. Match form, readiness, the first week at potential and the midpoint of a player's best weeks answer different questions. [Reproduction steps](README.md#judgement-mentoring-and-peak-age) describe the samples and the two reporting periods.

### How much can a prospect improve in one season?

A larger gap between potential ability (PA) and current ability (CA) supports faster progress. It used to permit extreme first seasons. Even after correcting weak targets, a prospect starting at CA 55 with PA 200 could reach CA 140 in a year. One with every lasting skill at 5 could reach CA 120.

The [annual comparison](README.md#first-season-and-multi-season-development-speed) follows **648 careers**, 72 per row. Players start at age 18 with top coaching, full facilities, professionalism and ambition 20, full starts at their own standard, rating 8 and no injury downtime. Each score is calculated from skills. In the four CA 110 rows the very same profiles receive different PA. The previous column uses the adjusted weak-skill targets without the new rate limit. Other columns use both changes. Values are medians except for the full range at 19.

| Starting CA | PA | Previous CA at 19 | CA at 19 (range) | 20 | 21 | 22 | 25 | 28 |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 (all 5s) | 200 | 117 | 7 (7–7) | 31 | 58 | 86 | 163 | 195 |
| 55 | 200 | 132 | 77 (76–78) | 101 | 127 | 152 | 191 | 199 |
| 90 | 200 | 137 | 112 (110–113) | 135 | 158 | 173.5 | 194 | 200 |
| 110 | 125 | 112 | 112 (111–113) | 115 | 119 | 123 | 125 | 125 |
| 110 | 150 | 114 | 114 (112–117) | 122 | 129 | 135 | 148 | 150 |
| 110 | 175 | 125 | 125 (114–130) | 137 | 148 | 156 | 171 | 175 |
| 110 | 200 | 140 | 132 (119–133) | 153 | 168 | 178 | 195 | 200 |
| 130 | 200 | 144 | 144 (133–150) | 158.5 | 171 | 180 | 196 | 200 |
| 150 | 200 | 155 | 155 (152–157) | 164 | 175 | 183 | 197 | 200 |

At CA 110 the median first-year gains were 2, 4, 15 and 22 as PA rose. The largest first-year increase across the revised panel was 23. Players already near CA 140 could still cross it. There is no calendar rule or CA 140 barrier. All 5s give a raw ability score of −15, displayed as 1, so the first 16 points of progress are hidden by the lower end of the ability scale. This is an extreme test case.

[The rate calculation](../../core/src/club/player/development/work.rs) measures the remaining gap **g** before each session or match, using unrounded ability from actual skills with a floor of 1. The sustainable pace of earned work in CA per year is **(18 + 12 × f) × g / (g + 10)**. Here **f** is the mean of the five fractions of football experience earned, from 0 to 1. At a gap of 10 the sustainable rate is half the maximum. Up to six weeks of capacity can cover a productive spell. Training and matches share it across days, seasons and clubs. Proposed gains scale together if they exceed it. No time off grants ability. Maturation of the body, ageing, layoffs and mentoring retain separate rules.

These are game balance choices. [SI's player manual](https://community.sports-interactive.com/sigames-manual/football-manager-2024/players-r4958/) describes training, matches, individual attributes and mentoring. [SI's description of career variation](https://www.footballmanager.com/features/smarter-transfers-squad-building-and-finance) allows earlier or later breakthroughs. [The official site's youth development guide](https://www.footballmanager.com/the-dugout/top-tips-youth-development-fm26) describes later improvement in mental skills. None gives a numerical formula that can be used to establish exact parity.

### What stopped Decisions

The earlier build (`0491467cc`, annual binary `ca85adf45ab33d93`, database `c2a6a9a6173bda56`) produced 96 regulars in Denmark's first season. **87** gained a mental skill and **13** showed an increased whole rating. Across four seasons there were 370 regular player-seasons from 210 different players. Of these, 331 had a mental gain and 67 a whole-number rise. Among the 130 with five complete snapshots and at least 5,400 cumulative senior minutes, the counts were 122 and 43. Seven had no mental movement. All seven started at 25 or older with no more than eight points of remaining ability.

The detailed build (`44dcb8d4835af9e1`) reproduced the opening data. With the observer on and off, 14 days produced identical snapshots, stints, source records and decision signature `6567c8d51e46d35c`. The revised annual and detailed runs likewise agreed on all three files and the signature `1cc01a86fb762548`. Both builds processed 48 fixtures. With the observer off and on, the original took 3.29 and 5.83 seconds and the revision 3.18 and 4.78 seconds. The revised player struct occupies 6,944 bytes, up from 6,888, with a separate allocation for the current comparison. A full observed year reproduced the earlier Denmark counts. These examples show why aggregate team minutes alone cannot diagnose a stall.

| Player and skill | Start → end | Practice attempts blocked | Priced matches blocked | Highest observed practice / match limit | Mature target |
| --- | ---: | ---: | ---: | ---: | ---: |
| 2000138535, Decisions | 10.141 → 10.141 | 120/120 | 22/22 | 8.988 / 9.693 | 11.594 |
| 2000138535, Handling | 8.297 → 8.351 | 306/309 | 0/22 | 8.302 / 8.462 | 9.712 |
| 2000133282, Decisions | 8.859 → 8.859 | 579/579 | 27/27 | 7.721 / 8.171 | 10.050 |
| 2000133282, Anticipation | 12.797 → 12.855 | 176/176 | 8/27 | 12.511 / 13.239 | 16.283 |

The keeper played 1,980 senior minutes. All 14 mental attributes were flat, even though he had 32 ability points left at the last observed Decisions work. The midfielder played 2,104 minutes, improved nine mental attributes and crossed no integer. His Anticipation gain came from matches after the applicable limit moved. A blocked attempt had positive work and no room. A proposed gain can also round to zero or be reduced by the potential budget.

In the revised Denmark season, the same keeper got 1,980 minutes. Decisions went from 10.141 to 10.268. All 124 drills were still capped, but all 22 matches now had room. The midfielder got 1,820 minutes and Decisions moved from 8.859 to 8.902. He had 22 drills with room and 24 matches with room. Neither rating crossed a whole number. Almost all the midfielder's gain came from matches. Across the new first-year regulars, 85 of 90 improved a mental attribute and nine saw a higher whole rating. Selection changed, so the five-country fixed comparison below isolates the effect of the rules.

The original four-season run had 210 distinct regulars and the revision had 214. Only 148 player-seasons qualified in both runs with the same opening profile. Of 370 original player-seasons, 331 had a mental gain, 67 crossed a whole point upward and 36 stayed completely flat. The corresponding figures were 345, 80 and 13 in 368 revised player-seasons. Flat keeper seasons fell from 32/75 to 12/79. The revised annual ledger explained all 57,200 applicable family changes. The original had 221 residuals above 0.0001, with no separate mentoring source.

The keeper finished at 10.346 in Decisions under the old rules and 10.866 under the revised rules. His senior minutes went from 6,690 to 7,920. The midfielder finished at 8.870 and 9.056 respectively. He crossed from 8 to 9 in his third revised year. His minutes fell from 7,949 to 5,081, below the four-year cutoff. Across all players with five complete snapshots and 5,400 minutes, the median Decisions change was +0.382 for 130 players originally and +0.486 for 143 in the revised run. Whole-point rises in Decisions went from 21 to 31. Median Aggression growth was zero in both samples.

### Five-country comparison

Of 7,553 recorded prospects aged 17–22 with at least 15 points of room, 6,355 outfielders and 735 keepers had at least half a point available on their chosen judgement skill. The other 463 remained in the reports. For outfielders 48 were already at target and 312 had less than half a point left. The equivalent keeper counts were 29 and 74. No prospect lacked a key or was excluded by the rating cap. The extra trial left the original technical and keeper files byte-identical before the rules changed.

Each percentage below is the share gaining at least 0.10 after 52 weeks or 0.25 after 208 weeks under full minutes with practice. Values are pooled over the same five panels and computed independently by group.

| Rules | Outfield, first / fourth year | Keepers, first / fourth year |
| --- | ---: | ---: |
| Original mental limits | 55.23% / 88.53% | 25.85% / 75.65% |
| Opening adjustment only | 80.14% / 98.66% | 80.54% / 99.86% |
| Also consolidate 3% of earned room | 80.30% / 98.66% | 80.54% / 99.86% |
| Judgement before redistributing weak skills | 80.17% / 96.82% | 80.54% / 99.59% |
| Revised targets and development speed | 80.08% / 96.85% | 80.27% / 99.73% |
| Revised technical or keeper skill | 82.27% / 98.31% | 75.18% / 90.45% |

Build `8dde0387bcbdf37e` used the same database. All 7,553 records matched the frozen opening panel, including excluded players. The new projection changed the selected mental target for 3,012 players, including small shifts as the profile was resized to PA. The selected target rose for 113 and fell for 2,899, with a median reduction of 0.006 among those losing room. Only 76 rises and 64 reductions exceeded 0.10. Recomputing eligibility would add 13 and remove one. Another 33 moved between reasons for exclusion. The original denominators were retained.

With 3,060, 510 and zero minutes respectively, the median first-year judgement gains were 0.235, 0.076 and 0.052 for outfielders and 0.181, 0.044 and 0.034 for keepers. Within each player, the median full-minus-short gains were 0.127 and 0.135. At full minutes 1,777 outfielders and 152 keepers gained a whole rating in year one, rising to 5,145 and 541 in year four. No selected skill was flat in this treatment. The technical comparisons retained 6,677 outfielders and 838 keepers.

The opening adjustment made most of the difference. Practice used only 3% of additional room earned through football. The training-only copies can start with football already banked. A judgement skill initially at or below the ability scale’s zero (110/19) has no height to extrapolate. When scaling leaves a little room, the revised rule grants early relief in proportion to the fraction of the mature value still available. The ordinary limit still catches up. Giving those low values the full allowance had shifted a PA 90 striker’s best rounded reading from 83 to 84 without a corresponding increase at 35. The smaller allowance preserved the existing three-percentage-point retention check across potential levels.

### Measuring the best weeks

The original 216 ideal careers attained PA in 174/192 outfield cases and 24/24 goalkeeper cases. At each position 24 played. ML reached PA 9 times, AMR 21, and every other position 24. All 18 misses were one point short. All 1,080 rows across the five paths retained the original scores and attainment dates when the weekly report was extended. On the separate PA 200, CA 110 panel, all 288 regulars displayed a Decisions rise by 25. The median gain was 5.144 for starters and 2.846 for the same prospects training without matches. Median Aggression growth was zero.

Keepers first reached potential at a median 26.28, earlier than the outfield median 27.00. Counting each player's median age at their own best weekly score instead gave **28.17 for keepers and 28.02 for outfielders**. The ordinary PA 150 starters already showed later keeper peaks, 31.84 versus 29.93. Only the preparedness term used for goalkeeping maturity needed a longer horizon.

The first calibration kept ordinary preparation and response at 330 effective appearances and tested goalkeeper craft from 330 to 460 in steps of ten, then individual counts near the crossing. Before changing weak targets, 403 gave keepers a median peak of 29.0089, just short of a full year later than 28.0164 for outfielders. At 404 it was 29.0185. With the projection and pace changes, 403 and 404 gave 29.0137 and 29.0233, both short of 28.0260 plus a year. **405** gave 29.0329. Eleven keepers first reached PA at 27 and thirteen at 28. Median first attainment was 28.00 for keepers and 27.04 for outfielders.

| Revised path | Outfield at PA | Median peak age (range) | Keeper at PA | Median peak age (range) | Median weeks at ≥98% of own best, outfield / keeper |
| --- | ---: | --- | ---: | --- | ---: |
| Ideal | 168/192 | 28.03 (27.34–29.26) | 24/24 | 29.03 (28.63–29.64) | 332 / 381.5 |
| Strong | 4/192 | 29.28 (28.20–31.08) | 0/24 | 31.14 (30.48–32.56) | 265.5 / 287 |
| Supported small club | 43/192 | 30.26 (27.87–32.37) | 7/24 | 33.05 (29.56–34.17) | 281.5 / 304.5 |
| Small club | 0/192 | 30.27 (28.59–32.07) | 0/24 | 33.00 (31.25–33.83) | 277 / 322.5 |
| Strong club, unused | 0/192 | 29.73 (27.82–30.79) | 0/24 | 33.26 (30.73–33.73) | 285 / 323.5 |
| Ordinary regulars | 0/8 | 29.98 (28.97–30.85) | 0/1 | 32.07 | 231 / 277 |

Median time at the best rounded ability was 107.5 weeks for ideal outfielders and 109.5 for keepers. Changing weak targets reduced ideal outfield attainment from 174 to 170. Pacing the work reduced it to 168. All 24 misses finished one point short at their best. The position counts out of 24 were ML 6, AMR 21, ST 22, DC 23 and 24 at every other position. In the fixed strong-league environment, keeper attainment fell from 16 to zero, though the median career best was still 99% of PA. At the supported small club keeper attainment went from eight to seven. Unused keepers reached a median 75.3% of PA. A later peak on its own says little about the level achieved.

With drawn maturation timing at seed 17, 166/192 outfielders and 24/24 keepers reached PA, with median peak ages of 28.04 and 29.09. At seed 43 the respective counts and median ages were 167/192 and 24/24, 28.06 and 28.95 with neutral timing, then 166/192 and 24/24, 28.06 and 28.92 with drawn timing. Keepers still peaked later, by less than a year in both seed-43 runs. The fixed panel is a regression check. It cannot establish a universal age gap.

On the revised CA 110 panel, median Decisions growth by age 25 was 5.156 for starters, 4.192 for rotation players and 2.783 without matches. All 288 starters displayed an increase. Median Aggression growth was still zero. The early and late midfielder regression gave an exact 6/150 lead at 19. Computing that difference before division avoids rounding the two ratios separately and retains the 4% threshold.

### How high can one skill go?

A player can develop a **20**. A high overall ability also allows quite modest ratings in some important skills. Potential constrains a weighted profile. A particular attribute needs a high enough personal target and enough suitable work to get there. Small remaining gaps matter because the displayed number is the integer part of the raw skill.

The [individual rating replay](README.md#high-individual-ratings) used **496 recorded 18-year-olds** with their own potential, opening skills and positions. The three copies of each player started at the same skill-derived ability between 90 and 150. The average and unused copies shared a club. Ideal support provided fitting opposition, full starts, rating 8, top coaching and full facilities. Professionalism and ambition stayed at 12 in all three. No random injury cost playing time. The replay sampled each July from 18 through 36. It does not assume that a player's best skill coincided with the week of their highest ability.

A new 18 requires **the same skill** to start below 18 and reach at least 18. Someone who already had an 18 can earn another. Counts below are players, each counted once per row. The positional skill is one predefined attribute per position, for example Finishing for a striker or Passing for a central midfielder.

| Skill group | Players | New 18 unused | New 18 average starter | New 18 ideal starter | New 20 ideal starter | Gained ≥4 in one skill, ideal |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Outfield technical | 470 | 36 | 94 | 110 | 33 | 57 |
| Outfield positional skill | 470 | 11 | 27 | 28 | 10 | 27 |
| Outfield mental | 470 | 35 | 296 | 344 | 64 | 437 |
| Outfield Decisions | 470 | 2 | 26 | 26 | 3 | 174 |
| Outfield lasting physical | 470 | 6 | 11 | 14 | 1 | 12 |
| Goalkeeping | 26 | 3 | 14 | 17 | 4 | 19 |
| Keeper Decisions | 26 | 0 | 0 | 0 | 0 | 1 |

Under ideal support, the median outfielder’s best technical rating was 16.07 raw. The median best in the single positional skill was 13.97. Only 124 of 470 had a projected target that allowed a new technical 18. Of those, 110 achieved it. In 346 profiles the mature target itself ruled it out. All 28 with room for a new 18 in the single positional skill reached it. Among keepers, 18 could earn a new goalkeeping 18 and 17 did. Just one reached 16 in Decisions. The highest keeper Decisions target was 16.51.

The high mental totals also need context. In the ideal outfield group, 170 developed a new 18 in Flair, 155 in Work Rate and 141 in Determination. Only 26 did so in Decisions. The concentration of very high ratings in some mental skills warrants further comparison with real player distributions. It argues against raising all skill gains together.

At the average club, no starter developed a new technical, mental or goalkeeping 20. Eighteen outfielders reached [19.99, 20) in a technical skill from below that range, eight in a mental skill and one keeper in a goalkeeping skill. A value such as 19.999435 still displays 19. The [growth calculation](../../core/src/club/player/development/work.rs) reduces the response as the gap closes. The integer display and the 20-point ceiling were preserved.

| Recorded profile under ideal support | PA | Age 18 | 22 | 25 | 28 | 31 | Best July |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Striker 2000376107, Finishing | 159 | 13.40 | 17.82 | 18.74 | 19.10 | 19.02 | 19.10 |
| Striker 2000379552, Decisions | 154 | 12.00 | 16.01 | 17.69 | 18.52 | 18.57 | 18.57 |
| Keeper 2000261756, Reflexes | 136 | 13.00 | 16.24 | 17.73 | 18.25 | 18.45 | 18.99 |

The exceptional academy sample gives a different answer. In the ideal 18–36 careers, 44/64, 58/64 and 64/64 outfielders developed a technical 18 at PA 100, 150 and 200 respectively. The corresponding counts of new technical 20s were 12, 28 and 50. Before the new projection and pace, the last count was 54. On the recorded profiles the same changes reduced ideal outfielders earning a new technical 18 from 112 to 110 and a mental 18 from 345 to 344. An outstanding individual strength is possible even at modest overall potential. Recording the extra ratings reproduced all 1,080 weekly peak rows exactly.

In the separate CA 110, PA 200 comparison with enhanced training and regular starts, nobody opened with an 18. By 25, 244/256 outfielders had a technical 18, 29/32 keepers had a goalkeeping 18 and 269/288 had a mental 18. One, nine and 83 respectively had reached 20. Under the original rules, two more outfielders reached a technical 18. The other counts at 18 were identical and the counts at 20 were one, ten and 83.

### Can a skill starting at 5 reach its potential?

**The ceiling was limiting weak skills.** [The projection](../../core/src/club/player/development/blueprint.rs) extrapolates only height above 110/19 ≈ 5.79. A 5 has no such height. In a strong profile, scaling the whole player to PA left that skill little room. Under the earlier rule, all 72 prospects with isolated Decisions at 5 still displayed 5 at 22, even with ideal training and matches. Every one eventually got within 0.10 of their personal target. A faster rate alone could not give a skill with a target of 6 room to reach 12.

The new rule gives low, positionally relevant skills a share of the opening PA–CA gap. It gives less support as the gap shrinks and the starting skill rises. It preserves the order of strengths within each family, then resizes the full profile to the same PA. It changes no current rating. A mental development plan can give Decisions more of the same budget.

The [comparison](README.md#starting-at-five) follows eight PA 200 academy profiles per position in nine positions from 18 to 36 with the ideal schedule. Change one skill in a fresh copy of the CA 110 prospect before projecting targets, or set every present lasting skill to 5. The latter also changes Determination and Work Rate and produces repeated shapes. The earlier columns use the build before the new projection and rate limit. All other columns show the revised careers. Values are median July readings. Attainment is measured weekly.

| Skill starting at 5 | Opening CA | Earlier best | Revised target | At 22 | At 25 | Revised best | Best still displayed 5, earlier → revised | CA 200, earlier → revised |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| One positional skill | 103 | 6.09 | 8.70 | 7.91 | 8.51 | 8.70 | 20 → 0 | 62 → 54 |
| Decisions | 103.5 | 6.22 | 7.96 | 6.61 | 7.71 | 7.96 | 9 → 2 | 58 → 53 |
| Decisions with mental focus | 103.5 | 7.66 | 9.78 | 8.16 | 9.48 | 9.78 | 0 → 0 | 63 → 58 |
| Pace | 98 | 6.28 | 9.26 | 9.11 | 9.26 | 9.26 | 15 → 0 | 68 → 59 |
| All 5s, positional skill | 1 | 16.32 | 16.32 | 13.51 | 15.13 | 16.32 | 0 → 0 | 20 → 8 |
| All 5s, Decisions | 1 | 16.32 | 16.32 | 11.90 | 15.53 | 16.32 | 0 → 0 | 20 → 8 |

Pairing by player before taking medians, the improvement in **displayed** best was +3 for the isolated positional skill, +2 for Decisions, +2 for focused Decisions and +3 for Pace. All 72 isolated positional skills now reached 8. For Decisions 36 reached 8, rising to 64 with focus, of whom 34 reached 10. Only 23 still displayed 5 in Decisions at 22 without focus. The two whose best stayed at 5 had low personal targets. These are individual maxima and need not coincide with a player's best overall week.

When all skills start equal, the full target is (200 + 110)/19 ≈ 16.32. All 72 still reached 16 in the positional skill and Decisions. The slower start cost some overall ability. Eight reached 200, 40 peaked at 197 and 24 at 196. In 64 cases Aggression stayed at 5.

In the unedited ideal PA 200 panel, 64 outfield technical skills originally displayed 5. Median best went from 6.43 to 8.58 and the highest from 7.28 to 9.05. For 51 mental skills the median went from 6.21 to 6.34 and the highest from 7.32 to 8.47. Fourteen were still unchanged. This sample includes less trainable attributes and skills with no positional weight. Each player can contribute several skills.

### Four seasons in Denmark, Germany and Switzerland

These runs used the original rules with observations (`44dcb8d4835af9e1`) and the revision (`8dde0387bcbdf37e`). The first set used seeds 17, 17 and 29. The repeat used seed 43 in all three countries. Within each set, every one of the 5,804, 5,564 and 4,952 opening profiles matched across builds. The sets can contain the same people. Each run covered 1,461 consecutive days with 2,192, 5,036 and 1,860 fixtures respectively, no missing results or stints, no interval issues and no unavailable ledger readings.

The original ledger left 1,333 annual discrepancies above 0.0001 across the two sets. The detailed table had 1,380, including its annual rows. The legacy format cannot attribute the residuals to an individual source. With mentoring recorded, **all 333,668 applicable annual family rows and all 2,904,892 detailed rows reconciled**. All revised annual readings of present lasting attributes were on the 1–20 scale. A practice session and a match can both contribute on the same day. The scheduling issue [described previously](README.md#fixture-discrepancy) remains.

The new speed limit affected about 0.92% of positive practice exposures and 1.19% of positive match exposures, counting one exposure per skill worked, including attempts already at a ceiling in the denominator. The two sets together recorded 2,090,149 reduced proposals among 226,298,564 practice exposures and 511,477 among 43,128,576 match exposures. These counts use annual intervals alone to avoid double counting.

Each pair below reads original → revised. Regulars played at least 1,800 senior minutes in a year with a club at both ends. The four-year group has known minutes across all five observations and at least 5,400 minutes in total, at any opening age.

| Sample | First set | Repeat |
| --- | ---: | ---: |
| Distinct regular players across the three runs | 959 → 981 | 977 → 973 |
| Regular player-seasons | 1,983 → 2,028 | 2,042 → 2,015 |
| Mental gain in any skill | 1,732 → 1,833 | 1,798 → 1,813 |
| Mental whole-number rise | 375 → 433 | 413 → 447 |
| Entire mental family flat | 195 → 133 | 192 → 141 |
| Decisions flat | 380 → 221 | 381 → 238 |
| Decisions whole-number rise | 129 → 163 | 144 → 164 |
| Four-year players | 685 → 684 | 730 → 700 |
| Four-year mental gain / whole-number rise | 622 / 206 → 634 / 232 | 672 / 256 → 637 / 261 |
| Sum of elapsed seconds across countries | 2,401 → 2,278 | 2,312 → 2,223 |
| Largest sampled resident MB | 933 → 931 | 936 → 946 |

These rows require regular minutes in the **same year in both runs** and an identical opening profile. Each count of flat or visible movement refers to the whole mental family or the whole primary skill family (technical for outfielders, goalkeeping for keepers). Match counts, minutes and opponents may still differ.

| Set and role | Common | Original only / revised only | Mental flat | Mental visible | Primary flat | Primary visible |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| First, outfield | 920 | 793 / 836 | 32 → 30 | 191 → 203 | 11 → 13 | 104 → 106 |
| First, keeper | 192 | 73 / 74 | 112 → 66 | 2 → 4 | 5 → 5 | 20 → 21 |
| Repeat, outfield | 897 | 876 / 840 | 38 → 35 | 182 → 203 | 15 → 16 | 93 → 93 |
| Repeat, keeper | 206 | 62 / 71 | 114 → 75 | 7 → 9 | 5 → 5 | 21 → 18 |

The largest reduction in mental stalls was among keepers. Most gains were below a whole rating. In the matched sample technical stalls rose slightly in both runs. Across all regular seasons, lasting physical skills had at least one rise in 1,526 → 1,571 and 1,569 → 1,546 cases. Net physical losses still occurred in 977 → 1,002 and 1,022 → 1,032 cases. Some players gained in one skill and lost in another. Technical stalls across all regulars rose from 15/1,718 to 27/1,762 in the first set but fell from 26/1,773 to 18/1,738 in the repeat.

#### How often do high ratings emerge in four seasons?

Restrict the four-year sample to opening ages 17–22. In the revised first set, 160 outfielders qualified with median PA 130, a median potential gap of 22 and 26 with at least 30 points available. The repeat had 175 with median PA 132 and a median gap of 23. Only nine and ten keepers qualified. A new rating means the same skill started below the threshold and ended at or above it.

| New rating | First set | Repeat |
| --- | ---: | ---: |
| Technical 16, outfield | 8/147 → 5/160 | 4/181 → 7/175 |
| Technical 18, outfield | 0/147 → 1/160 | 2/181 → 1/175 |
| Goalkeeping 18 | 2/14 → 1/9 | 1/13 → 1/10 |
| Mental 16, both roles | 27/161 → 32/169 | 33/194 → 37/185 |
| Mental 18, both roles | 6/161 → 3/169 | 6/194 → 7/185 |
| Lasting physical 18, both roles | 1/161 → 0/169 | 0/194 → 0/185 |

One repeat outfielder already had a technical 20 at opening and retained it. No one in these young samples earned a new 20. The revised median best technical gain was 0.69 in the first set and 0.71 in the repeat. The corresponding goalkeeper gains were 1.33 and 0.95. A four-point rise was rare even with regular minutes. The longer controlled replay above shows why it matters to distinguish time, opportunity, potential and the player's individual target.

### Whole world through the first anniversary

**The final world run stopped early at the user's request.** It covered 688 of 1,461 days, through 19 June 2028, with 124,879 fixtures and no missing results in completed ticks. At that point elapsed time was 17,405 seconds and peak resident memory was 16.16 GB. The original build reached the same date in 19,095 seconds at 16.38 GB. These timings include other machine activity. They do not predict the final peak. Build `8dde0387bcbdf37e` and baseline `ca85adf45ab33d93` used the same database `c2a6a9a6173bda56`, seed 17 and 16 country workers on the match stub.

The last complete comparison joins 1 August 2026 to 1 August 2027. All 99,494 opening profiles matched. The revised year included 65,745 fixtures, 97,812 retained players, 94,577 arrivals and 1,682 departures. All 391,248 applicable family rows reconciled within 0.0001. No present lasting skill fell outside 1–20 at either snapshot. The table counts only players with clubs at both ends and at least 1,800 senior minutes under **both** rules. Median senior minutes were 2,533 originally and 2,532 after the change. Individual minutes and opponents can differ.

| Among 8,476 matched regulars | Original | Revised |
| --- | ---: | ---: |
| No change in Decisions | 2,251 | 820 |
| Any rise in Decisions | 6,019 | 7,455 |
| Median Decisions change | +0.0725 | +0.0999 |
| No mental attribute changed | 998 | 590 |
| A mental rating rose by at least one whole number | 1,347 | 1,398 |
| Entire technical group flat, 7,311 outfielders | 136 | 141 |
| At least one technical rating rose, outfielders | 1,102 | 1,097 |
| Entire goalkeeping group flat, 1,165 keepers | 65 | 65 |
| At least one goalkeeping rating rose, keepers | 168 | 168 |

Flat mental profiles fell from 602 to 281 among keepers and from 396 to 309 among outfielders. The small loss of five technical crossings is a trade-off in this sample. In the wider regular population, a lasting physical rating rose in 1,207 of 14,372 original and 1,218 of 14,337 revised player-seasons. Net physical losses numbered 5,622 in each. Mental stalls also fell among rotation players (1,205/17,855 to 703/18,023) and those without recorded appearances (1,055/3,273 to 379/3,363). Training and mentoring can still occur without a match.

Among club players aged 25–29 the share within 2% of PA after year one was 9.44% → 9.34% below PA 110, 6.32% → 6.31% at PA 110–139 and 5.11% → 5.21% at PA 140+. The **original** four-year world finished at 5.98%, 1.40% and 0.90% respectively. The latter two missed the 5–15% target. The original top-500 group gained 2.86 CA against a 3–8 target. Neither miss can be judged fixed or worsened from a single revised year. The full age and role distributions, regular versus unused growth, first versus later seasons, keeper breakthrough and full-run resource limits also remain unverified at their specified horizons. The older world study below concerns a different change.

## Earlier technical and goalkeeping comparison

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

Every position with at least 100 regulars aged 24–29 in both snapshots met the three profile tests in both builds. These limit the maximum change in a skill mean to 1.5, the count of means more than one point away to three and the change in spread to 10%. Some smaller groups missed a limit. The revised central attacking midfield sample had a 1.526 maximum gap (42 opening and 46 closing). Both wingback groups missed a limit in the revised run, including a new miss on the left with 24 opening and 15 closing. The separate left, centre and right forward samples had five players or fewer at either endpoint and unstable spreads.

In seasons three and four, the 30-league-appearance sample contained 1,645 → 1,611 keeper seasons at median age 30 → 31, above the 24–28 range. The share aged 20 or under was 2.92% → 2.11%, within the 15% upper limit. The share aged 22 or under was 5.78% → 5.09%, below the 15–32% range. The 11,450 → 11,174 outfield seasons had median age 28 in both builds, above 23–26. Of 1,373 keepers aged 17 or younger at opening, 11 → 18 reached a first 30-game league season. The revised counts at ages 18 through 21 were 2, 4, 4 and 8. Four seasons cannot establish the ten-season breakthrough target.
