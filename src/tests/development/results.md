# Player development results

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
