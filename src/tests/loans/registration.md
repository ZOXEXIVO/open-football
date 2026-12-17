# Loan agreements through registration

The candidate registered 315 more lower-division loans in four five-season simulations. It also generated 14,956 more approaches. The share of approaches leading to registration fell from 16.3% to 13.2%. In the matched cohort of previously unused players, 99 fewer reached competitive first-team games in the following season. **These results do not establish an overall improvement in playing time.**

## From first approach to registration

Each negotiation belongs to one market. A fee counter or a material revision creates a new version within it. Each talk contributes one final outcome, including a pending outcome on the last day. Registration requires a receipt. The reader reconciled the receipts against terminal outcomes and counted superseded versions separately.

Lower-division talks here are domestic approaches to a player at a higher tier on the opening date of the negotiation. The [market table](registration-market.tsv) also counts completed moves by division on the day of the move. A change of division in between can change that count. The [checks table](registration-checks.tsv) follows the original talks throughout. The [player and job table](registration.tsv) separates the opening cohorts from matched players and observed spells.

| Seed | Run | All talks | Versions | Registered | Lower-division talks | Reached terms | Registered from those talks |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 17 | before | 27,884 | 41,232 | 4,663 | 13,154 | 9,401 | 2,143 |
| 17 | after | 32,956 | 48,394 | 4,691 | 16,926 | 4,409 | 2,169 |
| 29 | before | 28,510 | 42,311 | 4,802 | 13,471 | 9,474 | 2,215 |
| 29 | after | 32,879 | 47,890 | 4,869 | 17,132 | 4,632 | 2,266 |
| 41 | before | 28,226 | 41,530 | 4,675 | 13,194 | 9,307 | 2,135 |
| 41 | after | 32,973 | 47,933 | 4,857 | 17,143 | 4,614 | 2,298 |
| 53 | before | 28,454 | 41,745 | 4,679 | 13,419 | 9,389 | 2,192 |
| 53 | after | 33,117 | 48,142 | 4,895 | 16,993 | 4,557 | 2,267 |
| Total | before | 113,074 | 166,818 | 18,819 | 53,238 | 37,571 | 8,685 |
| Total | after | 131,925 | 192,359 | 19,312 | 68,194 | 18,212 | 9,000 |

## Where lower-division talks ended

An early exit occurs before the first invitation to personal terms. A late outcome follows at least one invitation in the negotiation. The player can still be waiting for a decision when the clubs withdraw. Only an explicit refusal of personal terms counts as a player refusal. The other refusal column includes failed club talks and other rejections. An unresolved cause remains in the withdrawal total.

| Run and stage | Talks | Other refusals | Withdrawals or failed delivery | Player refusals | Registered | Pending |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Baseline, early | 15,667 | 15,519 | 0 | 0 | 0 | 148 |
| Baseline, late | 37,571 | 4,299 | 16,537 | 8,027 | 8,685 | 23 |
| Candidate, early | 49,982 | 16,407 | 33,328 | 0 | 0 | 247 |
| Candidate, late | 18,212 | 3,215 | 2,371 | 3,610 | 9,000 | 16 |

Of the 76,534 baseline versions in this group, 23,296 were superseded. The candidate superseded 28,494 of 96,688. The final state of a negotiation counts once. The closing check of a superseded version stays in the detailed history.

| Withdrawals | Parent | Borrower role | Terms | Capacity | Unknown party | Total | Unresolved cause | Previous check passed |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Baseline, late | 10,928 | 5,506 | 2 | 50 | 51 | 16,537 | 1,085 | 7,512 |
| Candidate, early | 24,431 | 8,795 | 27 | 75 | 0 | 33,328 | 211 | 9,207 |
| Candidate, late | 374 | 1,960 | 0 | 34 | 3 | 2,371 | 74 | 2,368 |

The last two columns overlap the preceding counts. An unresolved cause means either no decisive condition or a failed projection whose underlying cause is unknown. A previous pass refers to the same party and version immediately before the final conflicting sequence. No foreign approval is inferred from silence. An unavailable earlier assessment is a distinct question from an unknown current cause.

| Withdrawals | Conflict already at offer | Changed since a pass | Permission elapsed | Unknown origin |
| --- | ---: | ---: | ---: | ---: |
| Baseline, late | 7,851 | 6,448 | 1,199 | 1,039 |
| Candidate, early | 17,814 | 6,624 | 8,621 | 269 |
| Candidate, late | 0 | 2,363 | 5 | 3 |

Permission expiry takes precedence in this breakdown even when an earlier check passed. The two most common early candidate conditions were a failed parent requirement (15,162) and an elapsed permission (8,621). The reader keeps the underlying parent, borrower, cost and capacity checks for each version even when several fail together.

### Comparison with the earlier study

The [earlier study](unused-follow-up.md#when-the-player-expected-nothing-at-home) counted parent and role withdrawals under `SquadNoLongerNeedsHim` after the negotiation reached terms. Applying that narrower definition here gives the following comparison. The starting workspace has changed since that study. Its figures serve as context for the controlled pair.

| Run | Reached terms | Parent | Borrower role | Combined |
| --- | ---: | ---: | ---: | ---: |
| Prior study | 37,035 | 10,233 | 5,216 | 15,449 |
| Instrumented baseline | 37,571 | 10,894 | 5,282 | 16,176 |
| Candidate | 18,212 | 347 | 1,758 | 2,105 |

The share registered among talks reaching terms rose from 23.1% to 49.4%. Many failures moved earlier. Across both stages the total number of withdrawals and failed deliveries grew from 16,537 to 35,699. A lower late failure rate alone gives a misleading picture of the change.

A sole regular offer means only one loan reached terms for that player in the August–July year, including other markets. The offered share had to be at least 45% and the forecast at home had to be zero. The population itself changes when clubs stop offers earlier.

| Run | Reached terms | Registered | Player refused | Role | Parent | Other |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Prior study | 463 | 246 | 42 | 90 | 70 | 15 |
| Baseline | 478 | 256 | 30 | 103 | 68 | 21 |
| Candidate | 454 | 363 | 33 | 38 | 7 | 13 |
| Baseline, opening potential 80–110 | 135 | 62 | 7 | 38 | 25 | 3 |
| Candidate, opening potential 80–110 | 119 | 92 | 7 | 14 | 2 | 4 |

## Tracing the first difference

The instrumented baseline observed each market and offer version independently. These cases informed the [fixed club and player fixtures](../../core/src/transfers/squad/arrival/jobs/tests.rs). The fixtures change one fact at a time. Market traces establish the recorded check and its timing. They cannot establish that a failed deal would have succeeded after a different decision.

| Seed | Market / negotiation / version | Player | Last support | First conflict | Terminal check |
| --- | --- | --- | --- | --- | --- |
| 29 | 776 / 880 / 1 | 18110528 | 30 Jan 2027, offer | 1 Feb, club agreement, missing search entry | 3 Feb, parent. The borrower still passed. The reason for removing the entry is unknown. |
| 17 | 765 / 895 / 0 | 2000031618 | 4 Jan 2027, club agreement | 5 Jan, permission elapsed | 6 Jan, parent. A failed projection also appeared on 5 Jan. |
| 17 | 765 / 961 / 1 | 2000160511 | 5 Jan 2027, revised rotation job | 7 Jan, a different duty ranked first | 8 Jan, borrower. The original job's feasibility in the simulation is unknown. |
| 17 | 771 / 219 / 0 | 49039789 | 4 Jan 2027, club agreement | 5 Jan, insufficient projected appearances | 6 Jan, borrower. The job required 13 appearances at a 70% share. |
| 17 | 771 / 60 / 0 | 15088649 | No local parent assessment | 25 Aug 2026, registration | Owner control failed at handoff. The prior state is unknown. |

In the controlled replay, a changed review date alone passed. Removing only the search row failed the old parent check. The same offer still had the owner's plan and the player's permission. The old borrower check rejected an otherwise identical place with a different slot number. Removing enough fixtures to leave 18 for a minimum of 21 also failed. The first pair isolates dependence on bookkeeping. The second fixture change removes real capacity.

In the candidate, player 2000238784's English loan to club 646 (seed 17, market 765, negotiation 1045, version 1) still passed on 8 January 2027. On 10 January, the scheduled reply and medical put registration on 12 January. The permission ended on 11 January. The club stopped the approach before a personal decision. The borrower also reported a duty conflict. This counts as one parent withdrawal and no player refusal.

## Did previously unused players play?

The matched cohort contains each player's first complete campaign without a competitive first-team appearance, with the same seed, player, season and owner in both runs. Of 39,415 matching entries, 36,465 have complete next-season results in both. The other 2,950 stay outside the outcome denominator. A player can play for more than one club. The home, loan and other columns count players with minutes on each route and can overlap.

| Seed | Run | Complete pairs | Played | Home | On loan | Other club | All starts | Loan minutes |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 17 | before | 9,146 | 505 | 334 | 64 | 126 | 3,618 | 95,795 |
| 17 | after | 9,146 | 461 | 281 | 77 | 120 | 3,288 | 90,838 |
| 29 | before | 9,056 | 475 | 319 | 79 | 103 | 3,267 | 107,540 |
| 29 | after | 9,056 | 457 | 286 | 72 | 108 | 3,051 | 92,770 |
| 41 | before | 9,096 | 471 | 288 | 77 | 125 | 3,410 | 98,786 |
| 41 | after | 9,096 | 443 | 267 | 82 | 106 | 3,408 | 105,875 |
| 53 | before | 9,167 | 455 | 278 | 63 | 128 | 3,253 | 73,936 |
| 53 | after | 9,167 | 446 | 275 | 68 | 115 | 3,037 | 84,718 |
| Total | before | 36,465 | 1,906 | 1,219 | 283 | 482 | 13,548 | 376,057 |
| Total | after | 36,465 | 1,807 | 1,109 | 299 | 449 | 12,784 | 374,201 |

The proportion playing fell from 5.23% to 4.96%. All four seeds had fewer players reaching games. Across the four seeds, 1,098 played only in the candidate and 1,197 played only in the baseline. Goalkeepers account for 57 of the net loss of 99, with 310 of 4,737 playing in the baseline and 253 in the candidate. Outfield participation fell from 1,596 to 1,554 of 31,728.

An alternative count follows each run's own entrants. Here 4,110 of 52,048 complete baseline entries and 3,954 of 52,150 candidate entries played. More of these players got minutes on loan (618 to 705), while fewer played at home (2,343 to 2,173). These populations differ. The paired comparison above holds the entry identity fixed.

### Eligible loan spells

These spells began with the entry owner between the end of the unused campaign and the end of follow-up. A spell counts once when closed with observed eligible fixtures. Its whole-spell minutes can extend beyond the player's follow-up calendar. Target delivery uses the recorded result against the agreed terms. An open spell or a spell with no observable opportunity supplies no unused outcome.

| Seed | Run | Eligible spells for matched players | No minutes | Starts | Minutes | Met target / known |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| 17 | before | 127 | 64 | 1,127 | 98,199 | 37 / 127 |
| 17 | after | 133 | 57 | 1,065 | 94,288 | 31 / 133 |
| 29 | before | 142 | 62 | 1,225 | 110,020 | 40 / 142 |
| 29 | after | 145 | 72 | 1,097 | 95,797 | 34 / 145 |
| 41 | before | 132 | 53 | 1,141 | 101,079 | 43 / 132 |
| 41 | after | 152 | 69 | 1,212 | 107,811 | 30 / 152 |
| 53 | before | 128 | 65 | 841 | 74,638 | 29 / 128 |
| 53 | after | 150 | 82 | 964 | 85,824 | 31 / 150 |
| Total | before | 529 | 244 | 4,334 | 383,936 | 149 / 529 |
| Total | after | 580 | 280 | 4,338 | 383,720 | 126 / 580 |

The candidate added 51 eligible spells for matched players, 36 more spells without minutes and four more starts. Minutes fell by 216. Target delivery fell from 28.2% to 21.7%. Among matched outfield players, 136 of 488 spells met the target in the baseline and 111 of 538 in the candidate.

Across the entire market, eligible spells grew from 17,363 to 17,831. Unplayed spells grew from 3,460 to 3,522 (19.9% to 19.8%). Minutes fell from 23,707,291 to 23,672,040 and starts from 270,138 to 269,167. Target delivery rose from 10,121 of 17,363 to 10,482 of 17,831 (58.3% to 58.8%). These market totals mask the poorer delivery for matched players.

### Dated checks on adverse outcomes

Of the 1,197 who played only in the baseline, 985 had no recorded visit, reply, negotiation or registration with the entry owner in the candidate follow-up. For 1,038 there was no recorded talk opening in that period. Of the 159 with a talk, 102 had at least one withdrawal and 80 had a registration. These last groups can overlap. To reproduce this split, select rows with positive baseline minutes and zero candidate minutes from `registration-changes.tsv`. Count blank candidate contacts, then join the candidate version rows by seed, player and entry owner. Keep final versions opened between first contact and the last day of follow-up.

The following cases are from seed 17. Timings and terms changed between runs, so a player match does not establish that a specific change caused the difference.

- **An authority expired.** Player 2000300034 recorded 3,056 minutes and 36 starts on loan to club 731 in the baseline. In the candidate, Italian negotiation 1981 opened on 2 July 2027 for a 70% share at club 43156731. Permission ran through 5 July. The club check on 6 July put registration on 9 July. The parent had yet to decide at the border, but the written permission already ruled out that timetable. The player had no next-season minutes.
- **The remaining fixtures could no longer support the minimum.** Player 29190715 played 4,017 minutes elsewhere in the baseline. English negotiation 13164 proposed 11 appearances from 17 fixtures on 26 January 2029. On 30 January the borrower could no longer sustain 11 at its forecast for a 2 February start. Parent and capacity checks passed. The log does not identify a particular cancelled fixture.
- **A signed job went unused.** Player 27137335 had 3,202 minutes at club 699 in the baseline. English negotiation 10051 offered a 25.9% rotation share with 11 appearances at club 646 on 14 July 2028. The club and personal checks on 18 and 19 July passed, as did medical and registration on 20 July. The contract carried the same share, minimum, 715,463 annual contribution and 18,340 match fee. He played zero minutes across 48 eligible games. There is no recorded contradiction at registration. The reason for subsequent selection remains unknown.
- **A home opportunity disappeared.** Goalkeeper 29073362 started 43 games at club 695 in the baseline. The candidate recorded a cover assignment on 21 February 2028, a renewed search on 6 March and free agency on 19 March. There was no recorded loan negotiation to withdraw in that follow-up.
- **A player gained games.** Player 2000471424 had no next-season minutes in the baseline. English negotiation 3466 offered 30% and 13 appearances on 19 June 2027. Registration followed on 25 June. He started 42 times for 3,448 minutes in the matched season and finished the full spell with 43 starts and 3,573 minutes.
- **A completed loan still fell short.** Italian negotiation 4162 registered player 43318320 with club 2194 on 8 January 2028. A 30% rotation job required six appearances. He came on once for 12 minutes in 21 eligible fixtures. The baseline offer to the same club on the same opening date was a 70% starting job and failed the preference check. The two packages were materially different.

The adverse traces include missed opportunities without any negotiation, real vetoes and unused registered jobs. They did not establish a faulty veto or a changed contract at registration. The controlled fixtures isolate the continuity fixes. The simulations leave the reasons for later selection and the wider change in home minutes unresolved.

## Reproducing the comparison

Both builds used a copy of the same starting workspace, including the development changes present at the start. The copy excluded concurrent changes to the player's choice of alternatives. The baseline includes the loan observations and the previous decision rules. The candidate adds continuity checks. The SHA-256 of the embedded `src/database/src/data/database.db` was `1d7d6266008e24d73a18f1c914beba79030baac9ce3f34ee65370cca7c3165c2`.

| Build | SHA-256 of the test executable |
| --- | --- |
| Instrumented baseline | `fbad05fc9a3052f67277499f164d606dcedb1dedb92119cc9c7a1686705f6396` |
| Candidate | `9fac4f084a96f9e9a2fa25fb36de8305c2c3e6d0d8eb9270701f4f4de6cb00a8` |

Follow the [five-season protocol](unused-follow-up.md#reproducing-the-comparison) with a fresh process for each seed (17, 29, 41, 53), build and control. Both runs begin with 216 clubs, 13,136 players at clubs and 4,184 free agents. Use the fast profile, `match-stub`, eight workers, England, Germany and Italy (`765,771,776`), full observation and 1,826 days from 1 August 2026 through 31 July 2031.

For each build, run the first 45 days of seed 17 separately with one and eight workers and `LOAN_CHECKS` set to `off` and `full`. Compare the four logs with the reader's `--controls` option. All four settings within each build gave identical ordered choices, packages, registrations, contracts, moves, balances, final rosters and next four draws.

| Build | Talk records | Packages | Moves | Registrations and contracts | Club balances | Players at clubs | Free agents |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Baseline | 2,980 | 1,037 | 115 | 96 | 216 | 14,110 | 4,532 |
| Candidate | 2,676 | 1,052 | 105 | 88 | 216 | 14,108 | 4,534 |

Save the full baseline logs as `target/continuity-before-{seed}-full.log`. Generate the baseline cohort keys, then give the matching file to each candidate process in `LOAN_ENTRANTS`. The test reads the file only after the last tick. Save the candidate logs as `target/continuity-after-{seed}-full.log` and the separate opening samples as `target/continuity-aftercohort-{seed}.log`. The last command also produces the version histories and dated player changes under `target/`. For archived `.log.gz` files, put `gzip` on the path used by ripgrep.

```sh
python -B src/tests/loans/compare_minutes.py --before continuity-before
python -B -m unittest discover -s src/tests/loans -p test_compare_minutes.py
python -B src/tests/loans/compare_minutes.py --before continuity-before --after continuity-after --cohorts continuity-aftercohort --output registration
```
