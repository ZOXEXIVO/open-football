# Loan census

Run the ignored test alone. It installs process-wide worker pools and observation hooks. For example, in PowerShell

```powershell
cargo test -p open_football --profile fast --features match-stub tests::loans
$exe = Get-ChildItem target/fast/build/open_football/*/out/*.exe | Sort-Object LastWriteTime -Descending | Select-Object -First 1
$env:LOAN_BUILD = (Get-FileHash -LiteralPath $exe.FullName).Hash
$env:LOAN_SEED = '17'
$env:LOAN_WORKERS = '8'
$env:LOAN_DAYS = '1096'
$env:LOAN_COUNTRIES = '765,771,776'
$env:LOAN_CHECKS = 'full'
& $exe.FullName --ignored --exact tests::loans::shipped_loan_market --nocapture > target/loans.log
```

Use `all` for the shipped international market. Use `deals` to skip detailed candidate checks or `off` for a control without observers. Run each seed in its own process with a separate UTF-8 output file. In Windows PowerShell 5 use the executable's standard output redirection through `Start-Process -RedirectStandardOutput` to avoid UTF-16 conversion.

## Juventus and blocked players

The [nine-player replay](returns.md) uses `LOAN_JUVENTUS=returns` for the August 2026 moves involving Juventus, Spartak Moscow and Cherno More. It follows the next registration window after the first loan. The original `LOAN_JUVENTUS=1` scenario remains available.

Use `playing_time.py run.log.gz --juventus` to see each signing's opening owner, last plan, first-team minutes, loans and borrower activity. The `markets` rows use the country and tier in the month of the event. They count distinct clubs at each step from enquiry through booking, assessment, negotiation and signing. A club can approach directly. A screening alone does not count as interest. The editor's `bought` row identifies the seller. The programme and transfer receipt identify the new owner.

Use `placement_outcomes.py before.log.gz after.log.gz --cohort opening.log --opportunities` to compare players with the same opening data, including all ages, both position groups, and PA 80–120. The age groups use the age reached in the opening calendar year. `top_division_PA80-120` includes the whole opening top-tier group. `shared_top_searches_PA80-120` selects the same player and top-tier owner with possible destinations in both runs. `shared_returnees` compares the same players with 90 days of observation after their first completed spell in each run. See the [replay results and commands](returns.md#reproduction).

The [scouting comparison](scouting.md) follows assessment workload, interrupted visits and playing time. Run `python -B src/tests/loans/playing_time.py first-46.log.gz --visits` with `LOAN_CHECKS=deals` or `full`. The report counts a second assessment separately and counts the player once. It groups scouts by borrower and staff ID. A `relocated` row records an outstanding question after a squad move. The report follows the same player, owner and borrower from that day and counts each pair once per outcome. Older logs have no relocation marker.

The `arrivals` section of `placement_outcomes.py` follows a signing's first 90 days. Among players who debuted for the owner as substitutes, `isolated_short` counts those who played once and had fewer than six later club fixtures in those 90 days. The separate `six_following` group requires six further club fixtures during the observed spell, including dates beyond day 90. Of that group, `repeat_by_six` counts another senior appearance up to and including the sixth fixture, and `no_repeat_in_spell` counts those still waiting when observation or employment ended. A senior game on loan counts. Fixture dates alone cannot establish individual availability.

In the Juventus replay, `--player` includes private `recheck` rows for the six tracked players. Read the decision date, player, borrower, projected start, position, candidate level and forecast share first. Next come possible rivals with public grades and days to availability, reserved shares, formation and access to fixtures. A missing forecast can explain a cancellation. A rival's public grade is only one part of the coach's assessment.

The [next balance comparison](balance.md) tracks repeat enquiries, lost appointments, goalkeeper selection and the same players through May. Use `python -B src/tests/loans/playing_time.py first-46.log.gz --enquiries` on a run with `LOAN_CHECKS=deals` or `full`. Each `asked` row counts once, even when a borrower returns. A pair identifies the player, parent and borrower. A later assessment or signing for that pair can come through either an invitation or the borrower's own search.

Set `LOAN_KEEPER_REVIEWS=1` for the pre-tick order at each active goalkeeper loan. The `--player` report includes `gloves` rows with the date, player, borrower, arrival grade, confirmation flag, current staff grade, standing first choice, matchday first choice, his grade and the matchday deputy. Zero means no recorded grade or player. The brief is the coach's recommendation. Only a `field` row confirms a senior appearance.

The [playing-time comparison](playing-time.md) follows the same five purchases and a keeper already at Juventus. To reproduce it, use the test executable above in a new process for each of seeds 17 and 29. Set these variables before starting each run.

```powershell
$env:LOAN_DAYS = '303'
$env:LOAN_COUNTRIES = '752,761,772,776,791,795,1649,1653'
$env:LOAN_JUVENTUS = '1'
$env:LOAN_CHECKS = 'full'
$log = "target/juve-$env:LOAN_SEED.log"
$process = Start-Process -FilePath $exe.FullName -ArgumentList '--ignored','--exact','tests::loans::shipped_loan_market','--nocapture' -RedirectStandardOutput $log -WindowStyle Hidden -Wait -PassThru
if ($process.ExitCode) { throw "Simulation failed with exit code $($process.ExitCode)" }
python -B src/tests/loans/playing_time.py $log --juventus
python -B src/tests/loans/playing_time.py $log --player 2000372588
Remove-Item Env:LOAN_JUVENTUS
```

The case checks owners and promised roles before play. The daily snapshots distinguish a public listing from public interest. An enquiry is private and a visit can end without an assessment. A projection records the candidate level, public incumbent level if available, keeper order, dated and undated games, provisional evidence and forecast. A hypothetical vacancy is a reason to watch. Only a registration starts a loan.

For matched runs use `python -B src/tests/loans/placement_outcomes.py before.log.gz after.log.gz`. The reader uses the first recorded reserve blockage, including players with no search, then counts later playing time and completed spells. Its fixed comparison uses the baseline date and player in both worlds. Independent cohorts use their own dates. The original database supplies nationalities solely for reporting.

To count every player on an opening club roster by position, use the separate pre-season export described below. The latest export includes the primary position before any player changes clubs. Earlier exports still work for the PA comparison. The position report follows senior play at any club, including existing loans. Only loans registered during the run contribute to `new_loan` and each qualifying loan must reach the playing threshold on its own. Each player counts once per metric, even after multiple loans.

```powershell
python -B src/tests/loans/placement_outcomes.py before.log.gz after.log.gz --cohort opening.log --by-position positions.tsv
```

Use `--year 2026` to select the first campaign in a 416-day run. The fixed substitute comparison keeps the same owner, player and complete season in both runs. It requires six later owner fixtures even if every unavailable date in the baseline season came after the first appearance. The arrival comparison follows observed employer changes with 90 days of ownership and at least six senior fixtures. It reports shorter spells and short calendars separately. The Juventus editor case has its own daily monitor.

Add `--cohort opening.log` to compare players with generated PA from 80 through 120. Generate the opening log using `tests::loans::opening_market_cohorts` with the same seed, countries and workers and `LOAN_CHECKS=off`. This export runs in a separate process before the first tick. The report follows each at-home player's first spell with the original club, with a separate breakdown for clubs starting in the top division. Counts with `pre_` require that the event happened before the first observed senior appearance or on the same day. Playing time on those loans includes later games. `unused_twice` requires consecutive complete seasons without a senior appearance. An earlier build without dates for youth appearances has no comparable count of players with no games at any level.

To follow players who had no official game at any level when the loan started, replay the same build and seed to a later date. For example, use the unchanged 46-day and 303-day worlds. The following command checks all opening registrations, senior appearances and first game dates against the longer run before exporting starts, minutes, costs and the final promise for each original spell.

```powershell
python -B src/tests/loans/placement_outcomes.py first-46.log.gz through-may.log.gz --cohort opening.log --follow-first-loans first-loans.tsv
```

## Unused campaigns

The [loan role calibration](loan-calibration.md) links the first proposal and signed job to each borrower registration. The comparison exports offers, spell-level errors and summaries by duty. It also tracks eligibility, admission to the starting group and actual use from the team sheets.

The [five-season comparison](unused-campaigns.md) starts with every player who spent a complete observed campaign under one owner without a first-team appearance. It follows them across changes of club, including players who received no search or offer.

The [four-seed follow-up](unused-follow-up.md) compares that policy with the new selection, recruitment and loan reviews. It tracks who played at home, who got a loan and how often the borrower delivered the promised role. The [counts by seed and role](unused-follow-up.tsv) and [market outcomes by cohort](unused-market.tsv) come from [compare_minutes.py](compare_minutes.py).

[Loan agreements through registration](registration.md) follows each version of a proposal from the offer to its settlement. It distinguishes early exits, withdrawals, player refusals and registration receipts, then checks the football delivered.

[Waiting, alternatives and transfer decisions](transfer-choices.md) compares protected loans with permanent offers over five seasons. It follows player answers through registration and first-team use, including a separate check on players who had already missed a full campaign.

## Early returns

The [early return comparison](early-returns.md) follows each new registration to its actual end and counts first-team use at the parent club while the loan would still have been in force. Each `outcome` line carries the player ID, registration, owner, borrower, start, agreed end, observed end or cutoff, route, early-return flag, elapsed days, home appearances and home minutes. Use `full` or `deals` to capture decisions. The `off` control can verify moves and terms but cannot identify return causes.

## Reserve loans alongside sales

These match-stub runs use England, Germany and Italy (765, 771, 776), eight workers, full observations, seeds 17 and 29, and 1,096 days from 1 August 2026 through 31 July 2029. Each season covers August through July, including winter and summer activity within that interval. Opening August 2026 does not include any earlier summer business. Other trading partners are outside the sample. The comparison measures simulated decisions and senior usage in this population. It cannot identify why a particular real-world scout lost interest.

The baseline executable was built from `cd8a5d6294f22f6f3ca5953585a0e5b930e8e9f3` with measurement instrumentation and other work already in progress. Its SHA-256 was `ED36FEF17C77F6FDBAEBAB055B93AB01A0D39CC5DCA0B633523CA3AFAA98C160`. Seed 17 recorded 7,050 moves and seed 29 recorded 7,206. For seed 17 the multisets of move, contract, final state and random-draw records matched the observer-off control exactly (8,761 records). The next draws were 0.3927160856486176, 0.09745612824730032 and 0.9176189870378594.

| Baseline seed | Season | Owners' players | Public sales | Blocked keepers | Public | Loan spells | Blocked outfield | Public | Loan spells |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|
| 17 | 2026/27 | 15,594 | 3,974 | 753 | 233 | 0 | 4,526 | 1,439 | 84 |
| 17 | 2027/28 | 16,185 | 6,682 | 646 | 399 | 1 | 4,629 | 2,382 | 46 |
| 17 | 2028/29 | 15,940 | 6,648 | 449 | 240 | 1 | 3,940 | 1,802 | 26 |
| 29 | 2026/27 | 15,554 | 3,986 | 757 | 240 | 2 | 4,500 | 1,421 | 88 |
| 29 | 2027/28 | 16,157 | 6,668 | 662 | 376 | 0 | 4,553 | 2,340 | 58 |
| 29 | 2028/29 | 16,093 | 6,580 | 449 | 270 | 1 | 3,824 | 1,734 | 25 |

### Reading the results

Each player counts once per owner in the selected interval. A blocked reserve was outside the main squad with a recorded home blockage and no internal route. A player blocked in any season belongs to the three-season cohort throughout, so its counts can differ from sums of season rows. Public sale incidence counts distinct owner and player pairs with an open, genuine permanent advertisement. A private marketing decision or bid alone does not count. A search without any public sale in the interval counts as loan-only.

- `borrowers` counts distinct clubs reached through visits, substantive replies, talks or registrations. `contacts` counts distinct combinations of owner, player and borrower. A vacancy screen alone counts toward neither. `destinations` counts clubs that actually registered someone.
- `talks` and `agreements` use the buying market and negotiation ID. The owner's `fee_or_move_agreed` flag includes accepted bids before personal terms. `spells` counts registrations at the borrower. A later registration from the same owner counts as a repeat even across seasons. `after_loan` counts subsequent permanent registrations from that owner.
- Starts, minutes, unused spells and eligible omissions use completed spells with known eligible senior fixtures. `unused_players` counts owners’ players with no minutes across their eligible completed spells. Open spells, incomplete observations, spells without eligible fixtures and injuries have separate columns. A player with only an open spell contributes no unused spell.
- The `ground_` columns count distinct public listings by reason. A player can have several grounds over time. `club` and `request` identify the origin where the baseline lacked a more specific reason. `fee_appreciated` and `fee_ordinary` count the last comparable fee review per purchase negotiation. These reviews do not establish consent or delivery.

Use `--player` with an ID from a log to follow its decisions across owners. The timeline keeps dated reviews with no contacts, each fee comparison and each spell's usage. The `plan` details give squad, position, preferred action, fallback, player review, owner decision, grounds and next review in that order. The `reply` details include the borrower, first obstacle and outcome when screening data is available.

### First replay and corrections

The first replay used executable SHA-256 `09782CE987AA4FEA945BD3E80AF78CCC5074E37918B2E06EC8822B08EABE7A06`. It exposed a timing issue in seed 17. On 28 August 2028, club 710 offered keeper 2000406772 a 25% share. Owner 734 approved a search for regular starts on 31 August. The earlier offer registered on 2 September and yielded no minutes in 41 eligible matches. The owner now checks its latest role requirement at medical clearance where available and again before registration across countries. An accepted fee alone also leaves the loan search open through personal terms.

### Three complete seasons after correction

The corrected executable had SHA-256 `796E4BA924457B0FFD073B79D7CA601D6EA980C2496A55CFFC904370F31E9EC6`. Both runs used the same base revision and settings as the baseline. Seed 17 recorded 6,846 moves and seed 29 recorded 6,815. Other work in the shared checkout also changed between builds. The results describe these matched runs. Player paths and cohort membership can change from the first different decision, so the comparison cannot isolate the effect of one code change.

Public sale incidence fell from 11,961 of 22,400 (53.40%) to 115 of 20,817 (0.55%) in seed 17 and from 11,875 of 22,579 (52.59%) to 109 of 20,795 (0.52%) in seed 29. It fell in every season for both roles in both cohorts. All 224 corrected cases across the two seeds recorded a player insisting on a permanent departure. No board mandate or urgent loss led to publication in these runs. Controlled tests cover those grounds. The baseline included contract stalemates (388 and 397 players respectively), underuse (99 and 109) and cases with only a club or request origin recorded.

The tables show **baseline → corrected**. Each “All” row includes the blocked players of that role. The [season results and grounds](reserve-outcomes.tsv) contain the `--owners` counts for each season and the full interval, with the run identified by seed and phase. A numeric window gives the August start year. An absent count is recorded as zero.

| Seed | Players | Owned | Public | Public rate | Loan-only | Borrowers | Contacts | Spells | Repeats |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|
| 17 | Blocked keepers | 994 → 946 | 738 → 0 | 74.25% → 0.00% | 239 → 926 | 12 → 23 | 17 → 32 | 3 → 8 | 0 → 0 |
| 17 | Blocked outfield | 7,466 → 6,895 | 4,721 → 4 | 63.23% → 0.06% | 2,497 → 6,647 | 206 → 204 | 12,294 → 12,901 | 233 → 354 | 49 → 54 |
| 17 | All keepers | 2,456 → 2,098 | 1,597 → 2 | 65.02% → 0.10% | 396 → 1,480 | 52 → 83 | 91 → 215 | 21 → 37 | 1 → 1 |
| 17 | All outfield | 19,944 → 18,719 | 10,364 → 113 | 51.97% → 0.60% | 4,641 → 11,816 | 216 → 216 | 18,181 → 25,471 | 1,688 → 3,021 | 313 → 790 |
| 29 | Blocked keepers | 984 → 930 | 730 → 0 | 74.19% → 0.00% | 247 → 913 | 9 → 16 | 12 → 29 | 3 → 2 | 0 → 0 |
| 29 | Blocked outfield | 7,435 → 6,969 | 4,670 → 7 | 62.81% → 0.10% | 2,520 → 6,696 | 198 → 204 | 11,870 → 13,339 | 259 → 325 | 50 → 55 |
| 29 | All keepers | 2,445 → 2,071 | 1,604 → 2 | 65.60% → 0.10% | 422 → 1,479 | 50 → 71 | 83 → 178 | 28 → 38 | 0 → 2 |
| 29 | All outfield | 20,134 → 18,724 | 10,271 → 107 | 51.01% → 0.57% | 4,760 → 11,926 | 214 → 216 | 17,726 → 25,538 | 1,647 → 3,017 | 314 → 799 |

| Seed | Players | Closed eligible | Eligible fixtures | Starts | Minutes | Unused spells | Unused players | Open | Later sales |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|
| 17 | Blocked keepers | 3 → 8 | 51 → 250 | 26 → 92 | 2,340 → 8,280 | 1 → 4 | 1 → 4 | 0 → 0 | 1 → 1 |
| 17 | Blocked outfield | 208 → 279 | 5,839 → 7,677 | 2,422 → 3,164 | 218,919 → 283,022 | 41 → 69 | 36 → 63 | 25 → 75 | 14 → 27 |
| 17 | All keepers | 19 → 30 | 556 → 998 | 272 → 399 | 24,510 → 35,913 | 8 → 7 | 8 → 7 | 2 → 7 | 7 → 9 |
| 17 | All outfield | 1,517 → 2,660 | 41,890 → 73,314 | 20,674 → 34,591 | 1,837,725 → 3,071,455 | 302 → 619 | 278 → 432 | 171 → 361 | 203 → 291 |
| 29 | Blocked keepers | 2 → 2 | 33 → 48 | 7 → 3 | 630 → 270 | 1 → 1 | 1 → 1 | 1 → 0 | 1 → 0 |
| 29 | Blocked outfield | 227 → 270 | 6,369 → 7,527 | 2,769 → 3,178 | 245,800 → 282,870 | 42 → 67 | 40 → 60 | 32 → 55 | 26 → 34 |
| 29 | All keepers | 23 → 31 | 605 → 1,012 | 308 → 608 | 27,750 → 54,985 | 6 → 4 | 6 → 4 | 5 → 7 | 11 → 4 |
| 29 | All outfield | 1,491 → 2,651 | 41,062 → 74,750 | 20,912 → 34,578 | 1,850,822 → 3,067,479 | 285 → 663 | 266 → 473 | 156 → 366 | 208 → 300 |

All loan registrations matched contracts and usage records. The four runs had no incomplete spells or closed spells without an eligible fixture. In the corrected runs, 149 of 274 comparable fee reviews in seed 17 and 112 of 215 in seed 29 met the appreciation rule. Later sales include any subsequent permanent move from the same owner.

More blocked outfield players got senior minutes in both seeds. More also finished eligible loans without playing. For blocked keepers the samples were small. Seed 17 gained 66 starts across five additional spells. In seed 29 two eligible spells delivered four fewer starts. The third baseline spell was still open at cutoff.

### Following the corrected keeper decisions

In seed 17, U20 keeper 2000266424 preferred a permanent job and accepted a loan alternative. Owner 1173 renewed his search for starts on 1 June 2027. Club 2213 offered a 90% share, registered him on 21 June without a sale and started him in all 31 eligible games through 28 April 2028. He played 2,790 minutes.

Seed 29 had two baseline loans for blocked keepers in 2026/27 and none in that season of the corrected run.

- Keeper 2000288702 had played no minutes across 19 eligible games in his baseline loan. In the corrected January and February screens, 11 checks at ten clubs found no role, four checks found insufficient capacity and two found too few minutes. His owner renewed the search on 1 February.
- Keeper 2000407546 had made seven starts at club 605 in the baseline. In the corrected run he received an 89% offer from 43018336 on 30 June 2027. Deal 776/1539 failed the role check on 7 July at finalization. Owner 602 renewed the search on 12 July. All three of the cohort's offers in that season failed the role check. A lost opening did not trigger a sale.

Across seed 29's three seasons, the blocked keeper cohort had 15 loan negotiations. Ten failed the final role check and the seller declined three. The two registrations both offered a 90% share. Club 1413274 started keeper 2000258147 in three of 39 eligible matches. Club 1116 gave keeper 2000272465 no minutes in nine. The offers measure the role projected at registration. Actual selection still depends on the borrower.

Neither replay recorded a loan registration for the 2028/29 blocked keeper cohort during that season. In seed 17 the baseline loan for 2000490626 produced eight starts. In the replay, his previous destination 7983734 reported a full squad on 29 January 2029. His owner renewed the search on 1 February. In seed 29 the baseline loan for 2000560553 was still open at cutoff. His corrected June review recorded a preference to compete at home and deferred a loan.

### Outfield opportunities

In 2026/27 blocked outfield registrations fell from 84 to 76 in seed 17 and from 88 to 79 in seed 29. Starts rose from 825 to 925 and from 834 to 1,074 respectively. Tracking the same players and owners helps explain what happened to the earlier opportunities.

- Of the 61 and 60 owner and player pairs with baseline minutes from those spells, 33 and 37 had no loan from that owner in the entire replay. None of those pairs appeared on a public sale listing.
- Ten of the 33 and eight of the 37 reached loan talks. Of their 25 negotiations, 13 lost the proposed role, six met a seller refusal, three failed on price, two failed on personal terms and one recorded a refusal without a specific cause. Among the remaining 52 pairs, 50 had a recorded search. The most frequent first obstacle per pair was no role for 22, insufficient minutes for 20 and capacity for seven. Three had no screening reply.

In seed 29 in 2027/28, blocked outfield registrations rose from 58 to 90 but unused spells rose from five to 26 and starts fell from 915 to 804. For example, owner 639 renewed the search for U20 player 2000325665 on 1 August 2027. Club 831366 offered a 71% share and registered him on 10 August. He went unused in 31 eligible matches through 28 April 2028. His owner advertised a new loan on 1 June. Across all three seasons the number of blocked outfield players with minutes rose from 135 to 181 in seed 17 and from 149 to 172 in seed 29.

### A private purchase after appreciation

In seed 17, owner 628 lent player 2000225286 to club 931 on 25 August 2026. On 15 January 2027 the owner's assessment had risen from 6,200,000 to 11,000,000. The borrower offered exactly 11,000,000 in negotiation 771/603. The agreement appeared on 19 January. The loan continued through 17 May with 30 starts and 2,441 minutes in 32 eligible senior fixtures. The permanent registration for 11,000,000 appeared once on 1 June. The dates and values are visible in the `fee`, `purchase`, `usage` and `move` rows for this player.

## Three-country diagnosis before corrections

Base `0973707a0` with measurement changes, fast match-stub executable SHA-256 `54A1A4D4F1A7D7A20DFEC5672C29A610DF52CD80B128EC210795D7A618E9E4BB`. England, Germany and Italy, seed 17, eight workers, 1 August 2026 through 3 March 2027 inclusive. This starts mid-window and omits trading partners. All three windows in the generated tables are incomplete.

| Decision | Checks | Distinct player, owner and borrower triples |
|---|---:|---:|
| Loan scans and broadcasts | 28,164,184 | 1,015,829 |
| Parent closed | 478,912 | 44,786 |
| No registration place | 13,148,872 | 433,080 |
| No projected role | 13,700,231 | 695,973 |
| Role projected | 679,617 | 90,457 |
| Fee room exhausted | 614 | 265 |
| Wage room exhausted | 156,484 | 13,603 |
| Joint score passes | 11,158 | 5,521 |

The distinct set did not truncate. There were 5,621 advertised listings for 5,393 player–parent pairs, plus 775 synthetic listings. The scans and broadcasts produced 1,394 approaches and opened 1,389 negotiations. Shortlists opened 1,386 more. Across all routes the 2,775 negotiations involved 2,264 triples. There were 1,314 importance refusals, 268 other seller refusals, 266 borrower withdrawals, 263 player refusals, 255 price refusals before agreement, 230 unrecorded reasons and one failed medical. Of 178 agreements, six failed reservation and 172 matched one borrower registration each. No talks remained open. Only five spells had ended.

### Cases

- **Repeat defect.** Market 776, talks 1 and 2. On 3 August Lecce (1141) offered player 2000374818 to Sassuolo (3800256). On 4 August the parent called him too important. The listing route reopened the same day at the same zero fee and 74,649 annual contribution. Both proposed shares were under 0.01%. This pairing had six broadcasts and twelve listing approaches. Across the trace, 223 bids followed a refusal by at most one day, including 166 importance refusals and 34 transitions between broadcast and listing. The short interval alone cannot prove unchanged circumstances.
- **Request defect.** On 14 August Barnet (605) skipped right-back request 2 at minimum 76 before testing a player. The line check used the minimum as a hypothetical arrival. This happened 8,599 times across all roles. The trace cannot say how many would have passed the remaining checks.
- **Binding restrictions.** On 1 August player 2000175081 of 2247 failed the place check at 935 (36 main players) and the separate football projection at 899. These are different failures. Market 765 talk 2152 for 2000366395 failed its medical on 1 February 2027.
- **Needs further evidence.** Market 765 talk 4 for 2000189651 at 656 was withdrawn on 14 August at medical. Market 776 talk 488 for 2000295883 at 1181 failed reservation on 9 January despite a zero fee. The generic price code does not establish a cash shortage. Market 765 talk 93 for 2000110071 closed without a reason on 20 August.
- **U18 opportunities.** Six of eight players younger than 18 went to a lower tier. Player 2000582006, age 16, signed on 6 September and played 1,852 minutes in 23 appearances by cutoff. Keeper 2000560976, also 16, went down a tier on 26 August and had zero minutes in 34 eligible matches. Both spells remained open.

## Reading the evidence

- The run table gives seed, mode, workers, executable digest and exact dates. The talks table keeps the last state per market and negotiation, the opening date, final observed terms, any agreement date and the separate diagnostic decision. The log retains intermediate phases. A price code at reservation alone cannot explain a withdrawal. The residual shortlist label identifies approaches outside the instrumented scans and broadcasts.
- Each counted loan had one player in the borrower's squads at receipt, a borrower contract matching the end date, a parent contract and the expected owner. The report checks both clubs and the player against the final negotiation, counts moves without a negotiation ID separately and rejects inconsistent totals. Identical receipts share a registration key. Later spells for the same player count separately. `signed` and `loan_players` count distinct people per receiving club and window. The league totals sum those club counts.
- The club table includes every participating club even when there were no arrivals. It checks the receiving division at registration, then groups that club's summer and season business by the division after promotion at the 3 September checkpoint. Snapshots of main squad size, salary commitments, loan stock, young players, promises, keepers, fee reservations and wage budget use the last club observation by that checkpoint, usually 1 September. `active_opening` uses the start of the window. These are stocks, separate from new signings.
- `roster_salaries` sums annual parent contract salaries on the main roster. It includes the full salary for borrowed players and omits retained wages for players away. For payroll impact, `loan_wages` sums the actual annual borrower contributions on new loans at registration. These are annual rates on incoming deals. They can span different parts of a year. Neither series measures cash paid. `promises` is the stock of manager promises, separate from the loan minimums.
- The annual comparison uses all incoming spells in June–May. The market census uses August–July. Summer runs 1 June through 3 September inclusive and counts known first-team arrivals. Outbound includes all squads. Non-main sources include reserve and B teams. Some original sender teams were missing in the baseline. The corrected probe reads the parent team from the loan contract when available. `under18` uses age on the registration date. `u18_squad` uses the sending team. A drop in tier requires two ranked divisions of the same country. These counts can overlap.
- Usage follows each cohort to the end of its loan or the run cutoff, including matches after its signing window. Closed, observed spells supply appearances with positive minutes, starts and minutes in competitive first-team fixtures. Eligible means available for selection. Zero eligible fixtures, eligible but unused, missing observations and open loans are separate. Among zero-eligibility spells, `no_team_fixtures` counts those without an observed borrower match from the day after signing through the end of the spell, when the club has fixture coverage and the run has no missing games. Non-main minutes are separate too. The promise comparison uses the contracted minimum appearances against observed first-team appearances. Injuries, early returns and fixture counts can explain a shortfall. `youth_minutes` and `youth_games` cover non-loanees aged 21 or younger and competitive first-team fixtures in the window.
- [UEFA European Club Talent and Competition Landscape, September 2026](https://cdn.vev.design/private/aTCxVXgBbmVvmw45NvpIseApVuy2/3d37u0-uefa-european-club-talent-and-competition-landscape-september-2026.pdf#page=29) gives summer 2026 senior signings on page 29 and 2025/26 outbound and inbound loan averages and usage on pages 46–47. See also page 110. For each comparison, multiply each rate by the participating clubs in that division that year and divide the sum by the total club observations. Scotland is missing from the simulation. The same June–May cut is used for summer-calendar countries. Calendar years, competition schedules, junior coverage and the simplified match mode all limit comparability.

## Regression coverage

| Scenario | Evidence |
|---|---|
| Repeated observations, disabled observer and negotiation identity | `daily_looks_share_a_pair_but_do_not_create_talks`, `observing_repeated_loan_scans_preserves_the_offer_registration_and_next_draws` |
| Pending offers, failed agreements and receipts | `agreement_alone_is_not_delivery_and_ids_are_local`, `test_receipts_and_unsettled_talks` |
| Paid loans, internal moves, promotions, repeats, zero and missing usage | `loan_audit_a16_counts_external_registrations_only`, `test_arrivals_and_membership` |
| Hidden ability, incomplete evidence, a new report and its expiry | `loan_evidence_survives_hidden_changes`, `loan_pricing_uses_the_assessed_minutes_and_the_parent_can_offer_a_starting_shirt` |
| Right-back vacancy, full squad, overlapping commitments, inadequate wages | `a_full_defensive_group_can_borrow_an_u18_right_back_for_the_lower_division`, `a_borrower_without_wage_room_cannot_claim_a_funded_clubs_target` |
| Development, senior cover and player preference | `lower_tier_right_back_can_register_from_the_u18s_or_as_senior_cover`, `a_division_under_his_floor_is_not_football_he_plays` |
| U18 offer and delivery across a break in the schedule | `a_lower_division_must_have_fixtures_left_for_an_u18_loan` |
| Loss of the parent contract before delivery | `parent_contract_lost_before_registration_cancels_the_loan_and_returns_the_fee` |
| Refusal across routes, new cover, other parties and expiry | `new_first_team_need_stops_a_parent_invitation_until_cover_or_expiry` |
| New acquisitions, inherited youth plans and loan returns | `same_window_signing_is_protected_before_the_owner_or_borrower_calls`, `a_pathway_for_an_existing_u18_player_is_not_a_new_purchase`, `returning_to_the_parent_does_not_make_an_u18_a_new_purchase` |
| Agreed shirt still available or taken before delivery, refund and replay | `a_paid_loan_keeps_its_shirt_or_refunds_the_reservation_if_an_arrival_takes_it`, `replaying_an_agreed_loan_keeps_its_registration_and_fee_settled_once` |

## Three-country replay after corrections

Same countries, dates, seed and workers. Final fast match-stub executable SHA-256 `37DF606EE45AC52EA2FFBFD22B7077BDCD25DD60A19CF86780A5AC988B1A3431`. A first replay (`A35229FE…`) found another mismatch. On 26 and 28 August 2026 Newcastle turned down player 2000570153 at the same 127,887 contribution and 80% share. A new teammate could change cover while leaving a recent signing commitment intact. The signing test failed on that build. All searches now check the owner's registration calendar before asking. A recorded return to the same parent does not establish a purchase. The owner can still open a development pathway for an acquisition.

| Measure | Before | Final |
|---|---:|---:|
| Evaluations | 28,164,184 | 66,479,034 |
| Distinct triples evaluated | 1,015,829 | 1,289,773 |
| Negotiations / distinct triples | 2,775 / 2,264 | 2,433 / 2,378 |
| Importance refusals | 1,314 | 12 |
| Next-day or same-day attempts after failure | 223 | 10 |
| Agreements / reservations lost / delivery failures | 178 / 6 / 0 | 594 / 10 / 15 |
| Registered / closed at cutoff | 172 / 5 | 569 / 27 |
| Under 18 / moved down domestically | 8 / 6 | 74 / 52 |

The final scans no longer skip whole requests on a group count. There were 682,196 distinct triples with insufficient evidence and 347,497 below the brief. Projected roles covered 117,086 triples and 20,004 passed joint pricing. Evaluation work increased. These overlapping sets cannot be added. Nine of the ten rapid reattempts followed an unrecorded reason and one a failed medical. None followed an importance refusal. The original Lecce pairing never opened. The remaining 12 importance decisions were fresh sporting assessments, including goalkeeper 2000452464 on 22 August 2026. A changed role stopped talk 765/2 on 18 August. Talk 776/449 failed reservation on 6 January 2027 despite a zero fee. Talk 776/23 failed delivery on 22 August 2026. These two records do not establish which individual condition failed. Nine of the fifteen delivery failures had a changed role, schedule or commitment at the final check. The other six remain unclassified.

The 52 younger players moving down included 50 from U18 squads. Another 49 aged 18 or older also went down from those squads. Arsenal’s 16-year-old 2000582006 joined Barnet on 28 August 2026, first played on 12 September and reached 2,496 minutes in 33 appearances and 30 starts. At West Bromwich Albion, Arsenal’s 16-year-old 2000581936 made 29 starts while Bournemouth’s 16-year-old 2000580014, signed on 26 August, was unused in 36 eligible matches. Both deals were still active. The 215-day trace leaves 542 loans open.

An intermediate full-world check (build `69950BE5…`) caught a contract failure on 30 June 2027, talk 791/1930 for player 58039316 from Krasnodar to Rubin. The borrower had a loan record but the parent ownership assertion failed. The new regression `parent_contract_lost_before_registration_cancels_the_loan_and_returns_the_fee` reproduced a registration after the contract was removed. It now checks a missing, due or expired contract, both rosters, the fee refund and the history. Two cross-border test fixtures and the loan history fixture now supply a valid parent contract for successful moves.

The next build (`1E18CB18…`) recorded the missing rights and withdrew talk 791/1930 on the same day. Its full-market fixture check reproduced a 7–15 December 2026 loan for 16-year-old 2000588044 from the second tier to Deportivo Merlo in the third. The borrower played on 5 December and then on 6 February. A weekly estimate still promised one appearance. `a_lower_division_must_have_fixtures_left_for_an_u18_loan` failed before the correction. The projection now reads the published league programme plus known cup dates, uses the workload estimate for unpublished programmes or longer terms and rechecks the remaining opportunities against the agreement at delivery.

## Shipped international market

Use `LOAN_COUNTRIES=all`, `LOAN_CHECKS=deals`, `LOAN_DAYS=1096`, `LOAN_WORKERS=14` and a separate process for each seed. The baseline uses the first build above with seed 17. The corrected runs use the final build above with seeds 17 and 29. Each covers 1 August 2026 through 31 July 2029 inclusive with simplified matches. Each club contributes once per complete window, including clubs with no incoming players.

Use 2027/28 and 2028/29 for the June–May benchmark and summers 2027 and 2028 for the senior comparison. The first and last June–May and summer windows are partial. Use the three complete August–July windows to reconcile all moves. The two corrected runs are pooled by club observation. The paired checks use seed 17 alone. Roster and market paths can diverge from the first different decision, even with a fixed seed.

There were 2,075 clubs in 142 divisions across 69 countries. Every incoming loan reconciled with a unique contract at the borrower. Club, league and spell tables agreed on starts, appearances and minutes. The observer reported no missing games or loan usage records. The direct column covers registrations without their own negotiation ID.

| Run | Negotiations | Matched to talks | Direct | Loans | Closed | Open spells | Open talks |
|---|---:|---:|---:|---:|---:|---:|---:|
| Before 17 | 132,513 | 6,014 | 6 | 6,020 | 5,406 | 614 | 349 |
| Final 17 | 91,565 | 18,841 | 5 | 18,846 | 16,359 | 2,487 | 427 |
| Final 29 | 90,628 | 18,726 | 6 | 18,732 | 16,510 | 2,222 | 403 |

### Competition comparison

Each rate is incoming loans per club. The first column after the sample is the number of club observations across the two corrected runs. The baseline uses half that denominator. The next two columns after the baseline show the two complete windows pooled across seeds. The spread is the population standard deviation across club observations. Zero counts clubs without a new loan in that window.

| Sample | Observations | Before 17 | 2027 start | 2028 start | Final mean | UEFA | Spread | Range | Zero |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| Annual, 19 top divisions | 1,240 | 0.90 | 4.23 | 2.68 | 3.45 | 3.25 | 2.86 | 0–15 | 229 |
| Summer, 19 divisions | 1,304 | 0.68 | 3.39 | 2.19 | 2.79 | 2.29 | 2.53 | 0–13 | 306 |
| Championship, summer | 96 | 0.98 | 4.38 | 1.52 | 2.95 | 2.50 | 2.46 | 0–11 | 19 |
| Serie B, summer | 80 | 0.40 | 1.88 | 1.70 | 1.79 | 5.10 | 2.17 | 0–10 | 31 |
| 2. Bundesliga, summer | 72 | 1.14 | 5.39 | 2.72 | 4.06 | 2.70 | 2.69 | 0–12 | 7 |

The annual sample covers 310 clubs per season. The summer sample covers 326 clubs across 16 top divisions and the three second tiers above. The annual rates were 3.49 for seed 17 and 3.42 for seed 29. The year-to-year fall was larger than the seed difference. Both seeds fell below the benchmark in 2028/29. The pooled result hides opposite errors. Serie A averaged 2.00 against 5.50 and Portugal 1.85 against 4.00, while Denmark reached 4.71 against 1.80 and Germany 4.60 against 3.30. The simulation recorded 6,833 outbound spells in the annual sample, including 2,505 from outside main squads. This is 5.51 spells per club against 11.53. Coverage of the lower pyramid and the destinations available to youth players limits that comparison.

### Playing time

The signed column counts distinct people per club and window across all types of signing. Only closed spells contribute usage. All denominators below except the baseline cover both final seeds. The second-tier rows are part of the summer total.

| Sample | Signed | Loans | Closed | Played | Started at least once | Appearances | Starts | Minutes |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| Annual before 17 | 5,584 | 557 | 545 | 449 | 441 | 7,236 | 5,775 | 516,153 |
| Annual final | 13,313 | 4,283 | 4,186 | 3,646 | 3,517 | 62,003 | 52,634 | 4,631,755 |
| Summer final | 9,719 | 3,636 | 3,636 | 3,275 | 3,208 | 67,752 | 58,169 | 5,098,963 |
| Championship | 711 | 283 | 283 | 256 | 254 | 7,543 | 6,586 | 572,061 |
| Serie B | 456 | 143 | 143 | 120 | 118 | 2,690 | 2,241 | 198,905 |
| 2. Bundesliga | 731 | 292 | 292 | 268 | 266 | 5,979 | 5,123 | 447,718 |

Of 4,283 annual loans, 2,346 carried fees and 97 remained open. The 1,011 club observations with new loans accounted for 4,277 distinct borrower–player registrations within their windows. The baseline had 314 zero-loan observations out of 620. In the annual comparison, participation rose from 82.4% to 87.1% and starts from 80.9% to 84.0%. UEFA reports 98% and 90% respectively across all 20 top leagues. Average minutes per closed spell rose from 947 to 1,106.

The number of unused spells still warrants attention. With seed 17 the annual cohort went from 73 eligible but unused out of 545 closed spells to 272 out of 2,109, alongside a fall from 23 to three spells with no eligible match. The pooled annual sample had 534 eligible but unused and six with no opportunity. Across the world, 5,592 of 32,869 closed loans were unused despite eligibility. Of those, 5,242 had at least five eligible games. There were 378 returns to the same borrower on consecutive loans, 27 following at least five unused opportunities and 14 with at least five on both spells. No player had overlapping new loan spells. Higher volume leaves more unused players in absolute terms.

### U18 players going down a division

These are domestic drops across all three August–July windows. The age and sending team categories overlap in 636 registrations. Both include moves down by more than one division.

| Group | Loans | Closed | Played | Started at least once | Starts | Minutes |
|---|---:|---:|---:|---:|---:|---:|
| Under 18, before 17 | 37 | 35 | 21 | 15 | 154 | 14,695 |
| Under 18, final 17 | 400 | 341 | 253 | 225 | 2,639 | 232,173 |
| Under 18, final 29 | 425 | 376 | 258 | 223 | 2,586 | 228,714 |
| Under 18, pooled | 825 | 717 | 511 | 448 | 5,225 | 460,887 |
| From U18 squads, pooled | 1,402 | 1,206 | 832 | 723 | 8,333 | 736,867 |

In seed 29, Brighton's 16-year-old 2000560556 joined fourth-tier Colchester United on 26 August 2026, debuted on 12 September and played 3,780 minutes in 42 starts. Across both seeds 206 completed spells for under-18 players moving down had no minutes despite eligibility and another 108 spells were open. The move gives a player a chance to earn senior football. Selection and subsequent development remain uncertain.

### Permanent business, payroll and development

These are means for the same annual top-flight sample. The September observations include existing players. The annual loan contribution column in the club table sums new contracts signed over the window. Youth minutes are first-team minutes per team game for non-loanees aged 21 or younger.

| Per club unless indicated | Before 17 | Final 17 | Both final seeds |
|---|---:|---:|---:|
| Paid / free permanent arrivals | 3.86 / 4.28 | 3.17 / 4.08 | 3.17 / 4.18 |
| Annual contributions on new loans, millions | 0.83 | 2.49 | 2.50 |
| Gross roster salaries, millions | 39.70 | 39.79 | 39.77 |
| Active loans / main squad size | 0.76 / 32.49 | 3.08 / 32.31 | 3.08 / 32.29 |
| Keepers / manager promises | 3.46 / 11.13 | 3.40 / 11.29 | 3.38 / 11.44 |
| Players aged 21 or younger | 5.95 | 6.36 | 6.28 |
| Youth minutes per team game | 77.76 | 72.46 | 73.11 |

Seed 17 had 555 top-flight club seasons shared by both builds. Within that matched group, paid arrivals fell from 3.96 to 3.22 and free arrivals from 4.12 to 3.96 as loans rose from 0.89 to 3.48. Across all annual observations, permanent fees in that seed fell from 11.91 billion to 8.65 billion. No fee reservation remained at the September snapshots. In the summer sample, 2.68 paid and 1.99 free arrivals per club were below the published 4.77 and 2.48. A higher share of young players on the roster coincided with fewer minutes for young non-loanees. Minutes measure opportunity, and these runs do not establish the effect on long-term skill growth.

Annual appearance commitments were missed in 1,611 of 2,315 closed spells with a minimum. In 698 the observed eligible games were already below that minimum. The rest had enough eligible games to meet the count. Across all divisions 214 of 509 closed goalkeeper loans were eligible but unused. The four wide midfield and forward positions accounted for 2,996 of 5,592 unused spells with eligible games. A missed commitment can follow a selection decision, changed availability or an early end. The dated cases below show why these require separate checks.

The two corrected simulations ran side by side. They took 7,374 and 7,077 seconds of simulation time against 4,790 for the baseline. This is a material workload for a full census. The timings include observation and competing processes, so they cannot isolate the cost of the new checks.

### Fixture check

For spells observed to close by 31 July 2027, compare the intermediate build `1E18CB18…` and the final build in the same full markets. Count matches after the signing date up to and including the last observed day. The last column isolates spells that lasted to at least the agreed end.

| Build and seed | Closed | No team games | No eligible games | Eligible but unused | Minimum above team games at full term |
|---|---:|---:|---:|---:|---:|
| Intermediate 17 | 4,064 | 469 | 505 | 788 | 1,268 |
| Final 17 | 3,401 | 1 | 4 | 639 | 0 |
| Intermediate 29 | 4,083 | 443 | 484 | 788 | 1,176 |
| Final 29 | 3,387 | 3 | 10 | 680 | 0 |

In the final runs 331 minimums still exceeded observed team games after an early end. The only full-term spell without a match was a same-day sale and loan back. On 28 August 2026 Atlantas paid Utenis 19,000 for 2001041973 and left him there until 15 November. That registration carried no minimum and no separate loan negotiation ID. The calendar check addresses contracts which cannot deliver the offered role. A coach can still leave an available player out. The two builds have different cohorts, so the count difference cannot identify individual loans prevented.

### Cases requiring further evidence

- **Repetition.** In seed 17, Hamrun Spartans borrowed Birkirkara winger 2000132922 on 8 January and 9 June 2027 at the same 68,000 fee. The role rose from 86% to 90% and the second term was much longer. He was unused in five and then 23 eligible matches. The record establishes repeated underuse even after a revised offer. It does not show the coach's alternatives on each match day.
- **Competing roles.** On 6 January 2027 Cheltenham Town borrowed 2000202612 for 11 appearances in 23 expected matches. He played 13 minutes in two appearances. Defensive midfielder 28124414, signed on 8 September 2026 for 25 appearances in 43, made 36 starts. Both minimums fitted the longer programme. Adding the two initial shares would ignore the earlier player's four months of football before the second deal.
- **Keepers.** In seed 29, Naft Tehran took 2001042715 from a U18 squad on 17 August 2026 and promised 26 appearances. On 24 August it added 2000510515 on a 15% share with a later end date. The first made three starts in 26 eligible fixtures, the second made 25 in 25 and was bought on 18 June 2027. The outcomes show competition and a missed promise. The log lacks the health and depth chart at each decision, so this is insufficient to identify a duplicate reservation.
- **Recruitment mix.** Aris Thessaloniki signed 15 loans, four paid and eight free transfers in seed 17 from 1 June 2027 to 31 May 2028. The baseline had zero, 11 and seven. Twelve of the 15 loanees played. On 8 July 2027 the club took 83111598 at an annual contribution of 1,614,818 and he played 1,556 minutes. Getafe had 12 paid and four free arrivals in 2028/29 before the change, then one and ten, even though its own loans fell from three to two. Displacement cannot account for every difference.
- **Payroll.** In 2028/29 Celta went from one loan to 12 in seed 17. Annual contributions on those deals rose from 687,587 to 22,196,908. The 28 June 2028 arrival of 67276230 accounted for 7,805,408 and 2,481 minutes. Ten of the 12 played and all five minimums were missed.
- **Youth football.** From 1 June 2027 to 31 May 2028 Roma went from one loan to five in seed 17. The squad had ten young players at each September snapshot, yet young non-loanees dropped from 10,096 minutes in 52 matches to 1,058 in 41. The club borrowed 18108540 on 8 July and he played 3,140 minutes. Competition schedules and other signings changed too.

## Verification

- The final core transfer, negotiation, coach projection and squad status filters passed 1,242 tests by default and 1,243 with `match-stub`. Three fast census tests in the application also passed, with the shipped simulation ignored by default and executed separately.
- `cargo test --workspace` passed 7,252 tests with no failures. The 27 ignored cases cover 14 core calibration, selection, size and diagnostic tests, one baseline regenerator, three database audits or selection tests, the career journey and eight web previews or media fixtures. This command excludes the feature-gated census. Regression failures found during development included hidden pending levels and option values, youth assignment on delivery, protection blocking the owner's own pathway, and invitations to bid on protected acquisitions. The final focused and workspace runs passed.
- `cargo build --workspace` succeeded. The web build printed its match viewer size. There were no compiler or Clippy warnings. `cargo test -p core --test function_structure` passed 13 tests and skipped the baseline regenerator. Strict OpenSpec validation passed. The regression and simulation checks cover all 18 change scenarios across deals, loan opportunities and market measurement.
