# Five seasons of loans and first-team opportunities

Across four seeds, the share of completed loans with eligible fixtures but no minutes fell from **22.4% to 19.6%**. The improvement held in every seed. However, of the same 35,804 players who had already missed a complete campaign in both simulations, **138 fewer** played the next season. The new policy delivered more football per loan while reaching fewer of these players.

The comparison starts from the [previously corrected policy](unused-campaigns.md). The new policy checks the role against the coach's selection, follows up omissions, considers competition across the club and uses evidence of real demand when a player weighs a move. The simulations change these decisions together. They cannot isolate the effect of any single rule.

## Who moved and played

| All moves or eligible closed loans | Before | After |
| --- | ---: | ---: |
| Paid permanent moves | 5,265 | 4,800 |
| Zero-fee permanent moves, including free agents | 31,171 | 27,843 |
| Loan registrations | 17,802 | 18,703 |
| Loans with no minutes | 3,685 / 16,436 | 3,382 / 17,260 |
| Total minutes on eligible loans | 20,655,446 | 23,636,355 |
| Paid moves down a domestic division or more | 1,070 | 979 |
| Zero-fee moves down | 1,007 | 678 |
| Loans down | 8,023 | 8,636 |
| Loans down with minutes | 5,753 / 7,503 | 6,398 / 8,058 |
| Minutes on eligible loans down | 10,606,035 | 12,115,078 |

Loan minutes rose 14.4% while total moves fell from 54,238 to 51,346. Fewer permanent moves accompanied the increase in loans. The comparison cannot tell which individual sales a loan displaced.

| Seed | Eligible loans without minutes, before | After | Matched players | Played next season, before | After |
| --- | ---: | ---: | ---: | ---: | ---: |
| 17 | 925 / 4,095 | 859 / 4,372 | 8,945 | 446 | 447 |
| 29 | 911 / 4,053 | 830 / 4,275 | 8,876 | 447 | 393 |
| 41 | 934 / 4,154 | 860 / 4,286 | 9,028 | 470 | 400 |
| 53 | 915 / 4,134 | 833 / 4,327 | 8,955 | 451 | 436 |

## Did players accept a lower division?

More players reached personal terms with a domestic lower-division borrower. Counting each player once per seed, 9,377 reached that stage before and 9,548 after. Of those, 5,709 and 5,907 respectively registered on at least one such deal. The rejection rate per negotiation went up.

| Lower-division loan offers | Explicit player refusals before | After |
| --- | ---: | ---: |
| All that reached personal terms | 7,250 / 35,500 (20.4%) | 8,041 / 37,035 (21.7%) |
| Improved to regular football | 4,653 / 23,953 (19.4%) | 3,912 / 20,049 (19.5%) |
| Improved to a smaller share | 2,245 / 10,841 (20.7%) | 3,650 / 16,072 (22.7%) |
| No improvement over home | 352 / 706 (49.9%) | 479 / 914 (52.4%) |
| Only loan to reach terms that year | 407 / 4,475 (9.1%) | 461 / 4,632 (10.0%) |
| Only loan and improved to regular football | 177 / 2,580 (6.9%) | 158 / 2,107 (7.5%) |

The mix changed. Fewer offers promised regular football and more promised cover. Even within the cover group refusals increased. An explicit rejection can reflect the package, trust, timing or the player's plans. The record does not identify a refusal based on division alone.

### Checking the opening potential bands

These groups are retrospective checks. The new decisions use the player's circumstances, the coach's assessment and the job on offer. The opening potential values come from a separate process.

| Opening potential | Loans down, before → after | Eligible loans down without minutes | Players with minutes after a shared unused season |
| --- | ---: | ---: | ---: |
| Below 80 | 166 → 139 | 42 / 139 → 28 / 126 | 201 → 164 of 4,478 |
| 80 through 110 | 1,472 → 1,601 | 296 / 1,346 → 244 / 1,456 | 558 → 534 of 12,893 |
| Above 110 | 6,243 → 6,774 | 1,395 / 5,936 → 1,378 / 6,408 | 781 → 743 of 7,361 |

Each world started with 5,018 players in the middle band. Across the four seeds, the number reaching terms on a loan down rose from 1,956 to 2,036. Those registering at least once rose from 1,176 to 1,245. Minutes on eligible downward loans rose from 1,639,519 to 1,936,972. The zero-minute rate fell from 22.0% to 16.8%. Paid moves down fell from 197 to 166 and zero-fee moves down from 289 to 225.

There were 7,285 → 8,177 lower-division loan negotiations in that band. Of those reaching personal terms, explicit player refusals rose from 850 / 5,255 (16.2%) to 1,209 / 5,842 (20.7%). When only one loan reached terms in the year, registrations rose from 563 to 617 and refusals from 88 / 1,038 (8.5%) to 122 / 1,159 (10.5%). For a sole offer improving to regular football, refusals were 29 / 551 and 30 / 472.

### When the player expected nothing at home

Consider the narrower situation in which a lower-division club offered regular football, the home forecast was zero and no other loan reached terms that year. The recorded outcomes distinguish a personal refusal from a later failure to honour the proposed deal.

| Population and policy | Reached terms | Registered | Player refused | Failed borrower role check | Failed parent check | Other |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| All before | 645 | 339 | 42 | 121 | 128 | 15 |
| All after | 463 | 246 | 42 | 90 | 70 | 15 |
| Opening potential 80–110 before | 171 | 89 | 7 | 34 | 39 | 2 |
| Opening potential 80–110 after | 139 | 64 | 8 | 35 | 28 | 4 |

In the last row, 63 of the 75 unsigned deals failed [checks before the medical](../../core/src/country/result/transfers/negotiations.rs). The borrower must still have the promised position, time and fixtures. The parent must still have authority to lend on the agreed conditions, including any salary support. The logs do not distinguish every reason a check failed.

The same issue occurs in the wider market. Of 37,035 lower-division talks reaching terms after the change, 15,449 failed these checks, down from 15,777 of 35,500. Of the 15,449, the parent check accounted for 10,233 and the role check for 5,216. This is a reason to investigate why the original offer stopped being available before relaxing the player's standards further.

## Players already without a first-team appearance

In both builds, 38,472 players qualified with the same owner, position group and season. For 2,668 the next campaign was incomplete in at least one build. The following comparison keeps the other 35,804.

| Outcome in the next campaign | Before | After |
| --- | ---: | ---: |
| Had any minutes | 1,814 (5.07%) | 1,676 (4.68%) |
| Goalkeepers who played, of 4,668 | 293 | 282 |
| Outfield players who played, of 31,136 | 1,521 | 1,394 |
| Played at home | 1,178 | 1,148 |
| Played on loan | 296 | 283 |
| Played elsewhere | 421 | 311 |
| Home minutes | 348,831 | 349,188 |
| Loan minutes | 292,891 | 340,917 |
| Minutes elsewhere | 357,492 | 313,105 |
| Starts in total | 10,575 | 10,676 |
| Owner approved a search | 30,219 | 25,605 |
| Any borrower contact | 2,793 | 2,393 |
| Entered negotiations | 1,210 | 1,052 |
| Registered on loan | 615 | 518 |
| Home trial recorded | 396 | 1,329 |
| Both a trial and minutes at home | 33 | 35 |

The new run gave minutes to 1,097 players who had none before. Another 1,235 went the other way. The largest drop was in players getting football elsewhere. The extra home trials rarely coincided with senior minutes. Increasing trial counts alone is a poor measure of success.

The smaller number of searches also changed who got as far as a decision. Within this matched group, lower-division talks reaching personal terms fell from 1,081 to 976. Explicit refusals rose from 115 to 155. Among players aged 18–20 at entry, contacts fell from 1,594 to 1,246. The difference extends beyond the younger academy players.

### Comparing the entrants in each build

The earlier build had 61,778 qualifying entrants and 53,158 with complete follow-up. The new build had 60,686 and 52,358 respectively. Of those with follow-up, 3,989 → 3,961 played in the next season. The keeper count fell from 546 to 488, while outfield players rose from 3,443 to 3,473. The number playing on loan rose from 651 to 700. These populations change with the policy, which is why the matched comparison above matters.

The entrants in each build registered on 1,305 → 1,278 loans. One spell was open at each cutoff. Across all closed eligible spells, minutes rose from 738,795 to 951,578. Loans with zero minutes fell from 649 / 1,304 (49.8%) to 577 / 1,277 (45.2%). Of those unused loans, 579 → 519 offered at least 15 eligible fixtures. Recorded targets were met on 275 → 374 loans. Early returns rose from 18 to 22.

| Selected duties for those entrants | No minutes before → after | Mean forecast | Mean agreed | Mean delivered | Met target |
| --- | ---: | ---: | ---: | ---: | ---: |
| Outfield starter | 230 / 441 → 151 / 258 | 75.8% → 79.7% | 67.9% → 69.5% | 20.9% → 22.0% | 80 → 51 |
| Outfield rotation | 116 / 233 → 167 / 353 | 27.7% → 34.8% | 27.5% → 31.5% | 13.7% → 19.2% | 53 → 99 |
| Starting keeper | 9 / 34 → 7 / 30 | 88.6% → 87.0% | 70.0% → 69.7% | 46.3% → 51.3% | 15 → 14 |

Starting jobs remain overestimated. The proportion of unused outfield starters actually rose from 52.2% to 58.5% as fewer were signed. The keeper sample is small. A further check should follow the promised position through availability, the coach's shortlist and the actual team sheet, particularly when the assessment made on arrival expires.

### Age and expectations

Among players attached to a club at generation, first observations of a personal aim to seek a placement before age 18 fell from 6,826 to zero. A personal aim to move fell from 2,801 to zero. First observations of an aim to seek an assessment rose from 2,465 to 4,613. There were still 15 first observations of a role discussion before 18 and 52 loans before 18. A player with real senior commitments can raise a concern and an owner can still arrange development football.

Among players aged 18–20, first observations of a role discussion rose from 1,161 to 10,776. For this age group across the whole opening population, loans rose from 1,658 to 1,717 and eligible loans ending unused fell from 462 / 1,656 to 352 / 1,703. These age rows count events as players age through the simulation.

## How to read the counts

[Counts by seed](unused-follow-up.tsv) use the first complete season in which a player had one owner and no official first-team appearance. `own` takes each build's entrants. `paired` requires the same seed, player, owner, opening year and position group to qualify in both builds. `enrolled` includes cases without a complete next season. Only `complete` cases contribute outcomes. Follow the original owner's calendar even after a transfer. Count the same player in different seeds separately.

Home, loan and other clubs count players with positive minutes in the next campaign. One player can contribute to several columns. Starts include all three. `no_appearance` counts players without an appearance and `no_minutes` also counts a debut lasting zero minutes. In paired rows, `played_only_here` counts players with minutes here and no appearance in the other build. `home_only_here` restricts those players to ones with minutes at the parent.

Record activity with the entry owner from the day after the entry season's last match through the next season's last match. Count a player once per action. Contact includes a visit, a substantive reply including a refusal, a new negotiation or a registration. A vacancy check alone does not count. A trial and home minutes can occur in either order. These figures cannot establish that the trial caused a selection.

Duty rows use each build's own entrants with complete follow-up. Count every registration from the entry owner within that same interval, then observe the whole spell through the simulation cutoff. The last terms before registration supply the duty and forecast. `Other` has no recorded duty. Exclude open loans and closed loans without known eligible fixtures from the minutes and target comparisons. Each eligible loan contributes equally to mean shares. Divide its minutes by 90 times its eligible fixtures. Compare against the agreed share at registration and the coach's forecast for that job. A recorded target is met only if all its conditions were met.

[Market counts](unused-market.tsv) include arrivals at every age across all five years. A paid move has a positive fee. A free move has no fee and includes free agents. A step down means joining a lower division within the same country, using the most recent division on or before that date. Cross-border moves, unknown divisions and arrivals without an owning club are outside that count. Compare talks at opening and signed moves at registration. A promotion between those dates can change the classification.

Loan talks count each market and negotiation ID once even if the package changes. The refusal percentage uses talks recorded in personal terms as its denominator and final explicit player rejections of personal terms as its numerator. The rejection code does not identify which part of the offer caused the refusal. A regular job here means the last personal terms offered at least 45% of minutes and improved on the home projection. Other improvements count as cover. `paired_down_terms` counts talks for paired players from the entry owner inside each follow-up interval. Withdrawals, medical failures and unknown reasons do not count as player refusals.

`players_at_terms` counts each player once per seed and group for lower-division loan talks reaching terms. `players_registered` counts those who signed at least one of those deals. The `sole_` columns restrict talks to one loan negotiation reaching terms per player in an August–July year, using the opening date and counting all potential borrowers, including clubs abroad. The same player can count again the next year. The logs do not rule out concurrent offers for a permanent transfer. The `sole_regular_zero` columns require a regular role and a recorded home projection of zero. For withdrawals with the reason `SquadNoLongerNeedsHim`, join the recorded `RoleChanged` and `ParentRightsLost` checks on market and negotiation ID.

Age and potential rows cover the 13,136 players attached to a club at generation. The all-market row also includes free agents and later entrants. Ages use completed birthdays on the event date, or the end of the earlier build's entry season for the paired comparison. For each player and each action, `first_` counts its earliest observation in the owner review. A recorded intention is distinct from a submitted transfer request. Potential is the resolved opening value, including any randomised database bands. It is read separately for reporting. Player records across seeds are repeated observations of the same starting world.

## Verification and limits

All four runs reached 1 August 2031. The new build observed 111,544 loan negotiations. It linked 18,694 registrations to those talks and ended with no agreement awaiting delivery. The move count includes nine additional loan registrations without a linked negotiation. The baseline reader reproduced the published entry, contact, registration, appearance, start and minutes counts for seeds 17 and 29 in both position groups.

For seeds 17 and 29, rerun the new build for all five seasons with `LOAN_CHECKS=off`. Ordered moves, loan contracts, registration records, every offer version, final rosters, balances, free agents, random draws and end dates matched exactly. The negotiation updates matched after excluding the observed route and agreement date and mapping observer-only failure labels back to the underlying withdrawal or rejection.

| Seed | Moves | Loan registrations | Offer versions | Negotiation updates | Roster rows | Clubs | Free agents |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 17 | 12,732 | 4,751 | 37,699 | 120,554 | 12,984 | 216 | 3,439 |
| 29 | 12,881 | 4,624 | 36,088 | 115,275 | 13,198 | 216 | 3,415 |

A separate 45-day check on seed 17 compared one worker with eight, then eight with observation disabled. The same checks matched for 120 moves, 104 loan registrations, 944 offer versions, 2,778 negotiation updates, 14,108 roster rows, 216 clubs and 4,533 free agents.

The workspace build, default core tests, architecture tests, loan tests and seven reader tests passed. A separate earlier run of the core tests under the optimized `fast` profile failed the existing `add_event_with_double_specialized_payload_panics_in_debug` test. That test expects a debug assertion, which the profile disables. It passed in the default build.

These are simulations of three countries with simplified matches. The controls check reproducibility. They cannot establish real-world transfer rates or confirm the same delivery rates in the full match engine.

## Reproducing the comparison

Use the [loan census](README.md) with the [original inputs](unused-campaigns.md), 1,826 days from 1 August 2026 through 31 July 2031, England, Germany and Italy (`765,771,776`), eight workers, `match-stub` and full observation. There were 216 clubs, 13,136 players at clubs and 4,184 free agents at the start. The comparison holds the separate player development work fixed.

| Build | SHA-256 of executable |
| --- | --- |
| Before, previously corrected policy | `373BA94E0D62170C1978D4107546F24D0202BF5490A81EC0785EC81EE37ABECC` |
| After, market and selection changes | `29EBED2353BC941A95937F91F7A43B977D4549C1FE28F7399D2D0C885197C1F3` |

Save the full logs as `target/unused-corrected-{seed}-full.log` for seeds 17, 29, 41 and 53. Use Python 3.9 or later and ripgrep. From the repository root, run

```sh
python -B src/tests/loans/compare_minutes.py --before unused-corrected
```

For each new run set `LOAN_ENTRANTS` to the corresponding `target/unused-corrected-{seed}-entrants.tsv`. The census reads these keys after the last tick. Save the new logs as `target/unused-share-{seed}-full.log`. For each seed also run `tests::loans::opening_market_cohorts` alone in a fresh process with the same executable, countries, date, seed and workers, `LOAN_CHECKS=off`, `--ignored --exact` and `--nocapture`. Save standard output in UTF-8 as `target/unused-sharecohort-{seed}.log`. The process exits before the first tick. To produce both tables under `target/` and check the reader, run

```sh
python -B src/tests/loans/compare_minutes.py --before unused-corrected --after unused-share --cohorts unused-sharecohort
python -B -m unittest discover -s src/tests/loans -p test_compare_minutes.py
```
