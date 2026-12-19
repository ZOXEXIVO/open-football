# Squad depth, free loans and the next season

## What the public histories show

The reference save was at 14 August 2027 when these pages were read. Only the permanent moves on 1 August 2026 are inputs to the replay. The simulator chooses every loan, lineup, sale and return decision.

| Player | Permanent move and fee | Evidence in the reference save |
| --- | --- | --- |
| [Daniil Lukin](https://open-football.org/en/players/2000383909-daniil-lukin/history) | Spartak Moscow to Juventus, 40,000 | One U18 game, no Serie A appearance. |
| [Raffaele Huli](https://open-football.org/en/players/2000425725-raffaele-huli/history) | Juventus to Cherno More, 100,000 | Ten U18 games, then a [free listing](https://open-football.org/en/players/2000425725-raffaele-huli/transfers) after moving up. |
| [Sebastiano Nava](https://open-football.org/en/players/2000386590-sebastiano-nava/history) | Juventus to Spartak Moscow, 100,000 | Three league games for Spartak Moscow 2. |
| [Ruslan Pichienko](https://open-football.org/en/players/2000456939-ruslan-pichienko/history) | Spartak Moscow to Juventus, 50,000 | One U18 game, no Serie A appearance. |
| [Luciano Sokolic](https://open-football.org/en/players/2000515716-luciano-sokolic/history) | River Plate to Juventus, 100,000 | No league appearances for Juventus. [Loaned to Lokomotiv Sofia](https://open-football.org/en/players/2000515716-luciano-sokolic/transfers) on 8 August 2027. |
| [Riccardo Radu](https://open-football.org/en/players/2000294239-riccardo-radu/history) | Juventus to Spartak Moscow, 8,000 | Nineteen U19 games. [Loaned to Shakhter Donetsk](https://open-football.org/en/players/2000294239-riccardo-radu/transfers) on 10 August 2027. |
| [Nikita Massalyga](https://open-football.org/en/players/2000372588-nikita-massalyga/history) | Spartak Moscow to Juventus, 150,000 | One cup substitute appearance for Juventus. He started 26 of 28 games for Lokomotiv Gorna Oryahovitsa, with seven goals and eight assists. |
| [Destiny Elimoghale](https://open-football.org/en/players/2000487699-destiny-elimoghale/history) | Juventus to Spartak Moscow, 80,000 | One senior substitute appearance and 17 U19 appearances. |
| [Dell](https://open-football.org/en/players/2000378966-dell/history) | Bahia to Juventus, 1,300,000 | Two Serie A substitute appearances and 18 U18 appearances. |

Massalyga [returned on 25 May](https://open-football.org/en/players/2000372588-nikita-massalyga/transfers). His [event history](https://open-football.org/en/players/2000372588-nikita-massalyga/events) includes a playing-time promise, a demand for first-team football and a board decision to loan him out on 19 July. The transfer page showed no live loan listing. Public records do not reveal which private decision stopped a deal.

The replay also includes three same-day transactions which affect the squads and budgets. Vélez joined Juventus from Deportivo Cali for 50,000, Raipan joined Spartak from Colo-Colo for 100,000 and Shaparenko joined Cherno More from Dynamo Kyiv for 13 million. See the [Juventus](https://open-football.org/en/teams/juventus/transfers?season=2026), [Spartak](https://open-football.org/en/teams/spartak-moscow/transfers?season=2026) and [Cherno More](https://open-football.org/en/teams/cherno-more/transfers?season=2026) ledgers. Dell's displayed 1.3M is rounded. The replay uses 1,300,000, the default manual squad status and generated contracts. The original save, private assessments and random state were unavailable.

## Decisions checked in the simulator

- **Staff and board.** A plan to develop an asset for sale used to prevent loans as well as sales. A settled reserve who has no viable programme or is repeatedly omitted can now be released for minutes while the owner retains his rights. The decision still checks contract control, cover, the player's intentions, home promises, and the board's willingness and ability to pay.
- **Discovery.** Smaller clubs previously skipped the normal foreign search. A public salary-backed placement from a stronger club on the same continent can reach a club without a scout based there. A position on the shopping list is optional. The borrower can look at improving its second choice even with a full complement of starters. A deferred visit uses a screening slot and leaves the limited calls available for clubs able to respond.
- **Evidence and offers.** An average newcomer failing to displace an incumbent used to prevent a scout seeing a possible upgrade. The new route pays for a look with scout time. A report, tactical compatibility, projected competitive minutes, a permitted term, financial and registration checks and consent still govern an offer. A striker's observed duty can transfer to the compatible central forward role. Private PA is used only by the separate analysis.
- **Return.** Previous release authority was tied to the old registration. The owner now takes a fresh decision before staging another loan. The previous borrower can be approached when its market opens after a useful completed spell, even when both windows were closed at expiry. A declined buyout, missed promise or poor use disqualifies that lead. Club staff revisit missing entries on a live return plan, respecting a new home role or withdrawal.

### Why enquiries used to disappear

The parent could receive a specific enquiry, add the club to its list and still never answer. Two subsequent sorts put speculative domestic contacts ahead of the live question. That mattered whenever more than six candidates competed for the next review. In the regional trial before the change to how enquiries were ranked, 73 clubs asked about Pichienko by 10 September. Only 26 of them received a response and just two completed an assessment. The revised order honours the player's home preference and an existing follow-up first, then considers the playing time each interested club expects to offer. A request for that position is optional. Repeated approaches still rotate, with up to six screens and three substantive contacts per review.

A second problem occurred after a friendly or youth debut. In an earlier trial all 2,939 January projections of Pichienko's suitability used a rating of 1 after a single youth match. Staff now use their own training evidence to target a suitable level when the public record is thin. A borrower can watch the player and use its own report, including for a goalkeeper. The player can still be judged on an established record. Short senior appearances remain usable in the goalkeeper order. Neither a scout's private report nor the owner's training grades are shared with other clubs.

On return from a loan, the player's preference for a permanent move can initially close the loan route. Preseason reassessment clears old decisions. A later staff recommendation used to put the player back into the loan plan while protection for a recent signing still prevented publication. The owner now reviews that recommendation against the current registration, including before the first competitive fixture. An active refusal, home promise or pending move still takes precedence.

## Checking selection after the loan

The baseline used the logic at `d8b01a6d1` with the same replay inputs and trace columns. The baseline and initial market revision had executable hashes beginning with `124BDD1E` and `78F5FA0B`. Each comparison starts with the same players on 1 August 2026.

The market revision exposed a second problem. With the regional squads, unused first loans rose from 33 to 80 in seed 17 and from 35 to 64 in seed 29. Looking at **all** completed new outfield loans in seed 17, including repeat spells, 74 ended without a minute. Of those, 63 players had to wait more than ten days for their first available fixture and were already outside the ordinary selection group when it came. In 65 cases the most common omission was exclusion from the starting group. The second seed produced 62 unused outfield loans with 46 outside the ordinary group after that initial wait.

A regression test reproduced the loss of information. The club saw a player with a short youth appearance train for two weeks. Its own review had enough evidence to retire the initial scouting grade. The selector still capped the weight of all that training at one fifth of the old game, too little to consider the player. The revised selector can use a current review for the contracted position and duty when the ordinary record is inconclusive. The same evidence is available when choosing substitutes. Good and bad reviews count, and a different role, a different club or an expired loan cannot claim the assessment.

Counting only drills for one duty in the review did not fix the aggregate problem. In the 270-day diagnostic replay (seed 17, `1B00F47B`), 429 outfield loans signed from December to February had more than ten days between signing and the first available competitive fixture. At that fixture 120 players missed the ordinary group. The trace showed 118 below the selector's confidence threshold of 0.20. For 111 of those, the borrower's own broader practice record combined with match evidence reached the threshold. In many cases the scouting report had expired before the league restarted.

The selector now applies the usual lower weight to other drills in the same position group and keeps match evidence. Only the borrowing coach can use the current spell's sessions for the promised role. The signing report still expires. A reliable normal assessment takes precedence, and the player still competes for his place. The `loan_evidence` trace records the date, player, borrower, role, selection grade and confidence, local grade and confidence, remaining arrival assessment and confirmation flag for an eligible loanee outside the ordinary group.

### What can still stop a free loan

In the initial unedited market test, 803 negotiations had a plan, zero charges and a purchase option in the last terms. Five ended with a price rejection. Of 865 comparable negotiations without a purchase option, five also ended with a price rejection. Pichienko's 8 July 2027 rejection in the initial regional seed 29 had a 420,000 purchase option. The price label alone cannot establish that the clause caused the rejection.

Across the initial unedited replay's 658 withdrawn negotiations with no fee, salary contribution or match fee, the final review most often cited a change to expected playing time (249) or expired permission from the parent (200). Competing bids can be withdrawn for the same player.

## Results with the revised selector and market

The executable for this comparison starts with `55B8B453`. This version includes the market and selection changes and precedes the separate Italy and Romania test below. The unedited and regional runs cover 518 days through 31 December 2027. The world covers 426 days through 30 September 2027. Arrows compare the baseline and revised versions within each run. These simulations use the match stub. The same seed fixes the inputs, but different decisions change later squads and random draws.

In the revised regional runs, 33 of 425 and 25 of 413 outfield players who waited more than ten days for a first available game were outside the ordinary group when it came. In the baseline the counts were 60 of 342 and 56 of 328. This comparison uses December to February signings with an available game before May. The number of these delayed starters who still had no minutes by May was 42 and 32, compared with 35 and 27 in the baseline. Being considered does not guarantee selection.

## Nine careers in the regional replays

Each cell gives distinct interested clubs, loan destination if any, and total competitive first-team minutes at all clubs. The same permanent moves were made in both versions.

| Player | Seed 17 before | Seed 17 after | Seed 29 before | Seed 29 after |
| --- | --- | --- | --- | --- |
| Lukin | 18 · 0 min | 36 · 0 min | 10 · 0 min | 38 · 0 min |
| Huli | 1 · 1,890 min | 10 · Radnik Krizevci · 1,560 min | 1 · 131 min | 1 · 0 min |
| Nava | 13 · 0 min | 5 · Irkutsk · 1,620 min | 14 · PSK Pervorechenskoe · 1,890 min | 3 · 0 min |
| Pichienko | 20 · Kalamata · 1,740 min | 78 · 0 min | 22 · 0 min | 78 · Kampaniakos then Dravinja · 2,970 min |
| Sokolic | 8 · Panserraikos · 3,211 min | 93 · 0 min | 23 · 0 min | 95 · 0 min |
| Radu | 17 · Dinamo Stavropol · 210 min | 1 · Dinamo Vologda · 1,350 min | 5 · 0 min | 1 · Torpedo Miass · 1,710 min |
| Massalyga | 5 · ND Gorica · 2,084 min | 27 · ND Gorica then Segesta · 3,075 min | 16 · San Martín SJ · 2,956 min | 25 · Kastrioti Krujë then Volna · 3,659 min |
| Elimoghale | 8 · 0 min | 28 · 26 min | 6 · 0 min | 25 · 0 min |
| Dell | 5 · 4,021 min | 23 · 3,145 min | 9 · 115 min | 19 · 4,118 min |

Massalyga agreed a second free loan on 3 July in seed 17 and 20 July in seed 29, playing 1,323 and 1,678 minutes on those spells. Pichienko went out twice in seed 29. Radu had only one suitor in each run, but both offers led to regular football. Dell earned a starting role at Juventus.

Lukin had completed assessments from 19 clubs in seed 17 and 14 in seed 29. Neither run produced a private projection of half the starts. Sokolic reached that projection at Druzhba in seed 29. The club deferred for capacity on 12 August 2026 and declined the next day. The borrower's willingness was the weakest part of the joint offer score. Both players had a new review dated 25 January 2028. Elimoghale ended seed 17 seeking a loan and seed 29 in the academy. Nava's second run ended with a sale objective and a January review. These players still risk losing a season.

## Reproduction

Use the [loan census build](README.md) with the match stub, eight workers and a fresh process for every run. The two regional seeds are 17 and 29. The full database uses seed 17. The smaller control uses seed 41 and no editor transfers. Run the same command with the pre-change logic and identical instrumentation for the baseline.

```powershell
$env:LOAN_SEED = '17'
$env:LOAN_COUNTRIES = '752,760,761,772,776,791,795,800,1649,1651,1652,1653'
$env:LOAN_WORKERS = '8'
$env:LOAN_DAYS = '518'
$env:LOAN_JUVENTUS = 'returns'
$env:LOAN_KEEPER_REVIEWS = '1'
$env:LOAN_CHECKS = 'full'
$env:LOAN_BUILD = (Get-FileHash -LiteralPath $exe.FullName).Hash
& $exe.FullName --ignored --exact tests::loans::opening_market_cohorts --nocapture > target/opening.log
& $exe.FullName --ignored --exact tests::loans::shipped_loan_market --nocapture > target/after.log
python -B src/tests/loans/playing_time.py target/after.log --juventus
python -B src/tests/loans/placement_outcomes.py target/before.log target/after.log --cohort target/opening.log --opportunities
```

Use UTF-8 logs. The comparisons accept gzip-compressed match logs too. For the unedited control remove `LOAN_JUVENTUS` and use `752,761,772,776,795`. The world uses `all` for 426 days. Use `LOAN_CHECKS=deals` on these two runs. Keep opening exports separate by country selection and seed.

Each interested club counts once per player if it sent an enquiry or went straight to loan negotiations. A screening alone does not count. Enquiries, completed assessments, negotiations and registered loans are separate events. The opening cohort includes all registered ages. The first competitive appearance refers to the observed period, including scheduled youth leagues. Senior minutes come from first-team match sheets. A sustained loan means two starts or, for an outfielder, 180 minutes. A return needs a completed first loan and 90 further observed days. A repeat is a new registration by the same owner within those 90 days. The two sets of returnees may differ. The match stub cannot establish what would happen in the full match engine.
