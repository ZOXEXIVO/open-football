# Squad depth, free loans and the next season

For the current rules and the latest replays, see [automatic loan registration](#automatic-loan-registration). The earlier runs below document the separate changes to scouting, selection and follow-up after a return.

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
- **Evidence and offers.** An average newcomer failing to displace an incumbent used to prevent a scout seeing a possible upgrade. The new route pays for a look with scout time. A report, tactical compatibility, projected competitive minutes, a permitted term, funding and consent still govern an offer. A striker's observed duty can transfer to the compatible central forward role. Private PA is used only by the separate analysis.
- **Return.** Previous release authority was tied to the old registration. The owner now takes a fresh decision before staging another loan. After a useful spell the owner can approach the previous borrower again, even if both windows are closed. A declined buyout, missed promise or poor use disqualifies that lead. Club staff revisit missing entries on a live return plan, respecting a new home role or withdrawal.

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

### Players with an active search in both runs

The comparison below matches a player with the same top-division owner in both runs. Each owner had at least one potential destination for that player. The PA band comes from the opening cohort and is only used for analysis. Interest counts clubs enquiring or negotiating with this owner during the replay. Loan outcomes use the first registration from that owner on or after the first search with a destination. A lower division means tier two or lower in the receiving country. Overseas and lower-division loans can overlap.

| Top-division searches for players with PA 80–120 | Unedited | Regional 17 | Regional 29 | World |
| --- | ---: | ---: | ---: | ---: |
| Same player and owner | 1,455 | 4,498 | 4,518 | 11,954 |
| At least one interested club | 418 → 666 | 1,343 → 2,565 | 1,327 → 2,560 | 3,297 → 6,284 |
| At least two clubs | 287 → 545 | 748 → 2,044 | 769 → 2,023 | 1,955 → 4,921 |
| Reached negotiations | 120 → 347 | 541 → 1,279 | 538 → 1,243 | 1,378 → 3,007 |
| Signed a loan | 65 → 221 | 286 → 712 | 271 → 698 | 705 → 1,673 |
| Joined a lower division | 53 → 176 | 248 → 599 | 240 → 595 | 471 → 1,049 |
| Joined a club abroad | 26 → 112 | 153 → 502 | 135 → 471 | 416 → 1,208 |
| Played senior minutes on loan | 62 → 213 | 249 → 656 | 245 → 646 | 673 → 1,589 |

### All opening players

The group above excludes people whose owners never found a possible destination in one or both builds. For the entire starting population, the world had 1,606 more players recording senior minutes. It also had 742 fewer players going on loan. More offers reached untried outfielders and fewer reached keepers. In the full PA band 99 fewer players signed loans despite increased interest.

| Opening group | Unedited | Regional 17 | Regional 29 | World |
| --- | ---: | ---: | ---: | ---: |
| All players | 10,384 | 31,097 | 31,101 | 95,310 |
| PA 80–120 | 7,041 | 21,417 | 21,425 | 62,490 |
| Goalkeepers | 1,126 | 3,333 | 3,333 | 10,424 |
| Same returnees in both runs | 41 | 68 | 64 | 366 |

| Measure | Unedited | Regional 17 | Regional 29 | World |
| --- | ---: | ---: | ---: | ---: |
| Players with interest | 1,577 → 1,725 | 5,271 → 6,036 | 5,127 → 6,007 | 15,825 → 17,535 |
| At least two clubs | 1,000 → 1,279 | 3,131 → 4,525 | 3,057 → 4,431 | 9,674 → 12,904 |
| Distinct player and club pairs | 6,704 → 12,241 | 21,705 → 40,018 | 21,196 → 40,392 | 81,862 → 142,579 |
| Players in negotiations | 939 → 966 | 3,718 → 3,693 | 3,625 → 3,644 | 11,088 → 10,171 |
| Players loaned | 519 → 538 | 1,979 → 1,914 | 1,929 → 1,853 | 5,926 → 5,184 |
| First loan fully funded | 148 → 365 | 706 → 1,257 | 690 → 1,215 | 1,702 → 3,093 |
| First loan abroad | 161 → 241 | 714 → 1,039 | 629 → 955 | 2,637 → 3,103 |
| Loan before first competitive game | 69 → 159 | 119 → 427 | 121 → 412 | 413 → 1,226 |
| Sustained use on those early loans | 63 → 156 | 104 → 410 | 104 → 391 | 360 → 1,130 |
| Senior minutes at any club | 6,365 → 6,573 | 20,567 → 21,225 | 20,646 → 21,171 | 62,270 → 63,876 |

| Measure | Unedited | Regional 17 | Regional 29 | World |
| --- | ---: | ---: | ---: | ---: |
| PA 80–120 · interest | 1,054 → 1,218 | 3,511 → 4,290 | 3,481 → 4,304 | 9,762 → 11,586 |
| PA 80–120 · loan | 314 → 393 | 1,236 → 1,336 | 1,217 → 1,278 | 3,365 → 3,266 |
| PA 80–120 · loan before first game | 49 → 120 | 76 → 325 | 80 → 301 | 230 → 781 |
| PA 80–120 · sustained use on early loan | 46 → 117 | 66 → 312 | 70 → 283 | 201 → 725 |
| PA 80–120 · sustained use on any first loan | 294 → 367 | 1,054 → 1,184 | 1,060 → 1,122 | 3,024 → 2,889 |
| Outfield · interest | 1,352 → 1,485 | 4,619 → 5,356 | 4,481 → 5,325 | 13,549 → 15,339 |
| Outfield · loan | 464 → 487 | 1,814 → 1,773 | 1,753 → 1,717 | 5,466 → 4,761 |
| Outfield · loan before first game | 28 → 129 | 57 → 380 | 59 → 365 | 205 → 1,057 |
| Outfield · sustained use on early loan | 25 → 127 | 46 → 365 | 50 → 346 | 174 → 970 |
| Outfield · sustained use on any first loan | 438 → 456 | 1,599 → 1,590 | 1,563 → 1,517 | 5,007 → 4,246 |
| Goalkeepers · interest | 225 → 240 | 652 → 680 | 646 → 682 | 2,276 → 2,196 |
| Goalkeepers · loan | 55 → 51 | 165 → 141 | 176 → 136 | 460 → 423 |
| Goalkeepers · loan before first game | 41 → 30 | 62 → 47 | 62 → 47 | 208 → 169 |
| Goalkeepers · sustained use on early loan | 38 → 29 | 58 → 45 | 54 → 45 | 186 → 160 |
| Goalkeepers · sustained use on any first loan | 51 → 44 | 114 → 112 | 129 → 109 | 362 → 362 |

### Playing time and returns

The world produced fewer second loans within 90 days of return. Restricting the comparison to the same 366 returnees, repeat loans also dropped, though nine more players played senior minutes within 90 days. The sixth fixture can fall after that period. These are counts of players, including for the rows about minutes. A player can have competitive minutes without meeting the sustained use threshold.

| Measure | Unedited | Regional 17 | Regional 29 | World |
| --- | ---: | ---: | ---: | ---: |
| Senior minutes on first loan | 501 → 522 | 1,766 → 1,756 | 1,740 → 1,684 | 5,694 → 4,966 |
| Sustained use on first loan | 489 → 500 | 1,713 → 1,702 | 1,692 → 1,626 | 5,369 → 4,608 |
| Unused / closed first loans | 1/188 → 3/192 | 33/1,092 → 36/1,092 | 35/1,101 → 21/1,052 | 34/1,737 → 39/1,673 |
| Returned, with 90 days observed | 187 → 192 | 348 → 383 | 342 → 340 | 1,697 → 1,625 |
| Repeat loan within 90 days | 60 → 38 | 91 → 69 | 86 → 66 | 472 → 307 |
| Senior minutes within 90 days | 76 → 50 | 193 → 144 | 185 → 122 | 831 → 661 |
| Played by sixth fixture / observable | 124/187 → 105/192 | 214/345 → 174/382 | 198/342 → 163/340 | 946/1,351 → 786/1,314 |
| Same returnees · repeat loan | 13 → 7 | 18 → 13 | 8 → 13 | 74 → 61 |
| Same returnees · senior minutes in 90 days | 11 → 13 | 33 → 29 | 25 → 29 | 168 → 177 |
| Same returnees · played by sixth fixture | 21 → 22 | 37 → 35 | 27 → 33 | 176 → 194 |

### Why some established players stopped getting offers

In the first world comparison the decline was concentrated among players born before 2006. Of 17,605 in that group whose owners found possible destinations only in the baseline build, 14,445 received at least one refusal with the reason `Promise` in the revision. Reasons can overlap. Many still played at home or elsewhere, so a dropped search alone does not establish a lost season.

| Birth year | Players | At least one new loan before → after |
| --- | ---: | ---: |
| 2006 onwards | 37,098 | 2,068 → 3,443 |
| 2002 to 2005 | 24,555 | 2,207 → 1,131 |
| 2001 or earlier | 33,657 | 1,651 → 610 |

The new release check was treating an internal backup or rotation rank as a continuing promise. A player with a brief appearance could reopen the decision after six missed opportunities, but someone who had never appeared had no debut record to check. A much earlier start could also protect a place long after the player dropped out of the side.

In the next build staff can use eligible omissions for an unused player at a normal review. When he has already appeared, a current request for a placement and a gap in meaningful playing time are required. A start or half a match resets that gap. The club still checks recent use, cover, the current plan and the player's choice. Explicit commitments, immediate starter plans and key or regular starter status remain protected. The analysis groups players by the age reached in the opening calendar year.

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

## Nine careers in the world replay

Replaying the transfers in a world of 2,075 clubs produced these outcomes through 30 September 2027, using the same two builds as the regional comparison. Minutes include all senior clubs and only competitive football.

| Player | Interested clubs | First-team minutes | Loans in the revised run |
| --- | ---: | ---: | --- |
| Lukin | 79 → 37 | 0 → 0 | None |
| Huli | 3 → 2 | 90 → 0 | None |
| Nava | 17 → 8 | 0 → 0 | None |
| Pichienko | 284 → 345 | 0 → 0 | None |
| Sokolic | 234 → 328 | 0 → 0 | None |
| Radu | 11 → 6 | 630 → 2,250 | Ostrovets |
| Massalyga | 50 → 132 | 3,092 → 3,409 | CS Dinamo Bucharest then Spartak Pleven |
| Elimoghale | 12 → 29 | 0 → 81 | None |
| Dell | 133 → 190 | 75 → 3,381 | Aston Villa |

Massalyga played 2,531 minutes in Romania and 878 on his second loan in Bulgaria. Dell played 3,006 at Aston Villa and 375 for Juventus. Radu started 25 games in Belarus. Pichienko and Sokolic had 16 and 14 completed assessments respectively with no negotiation. The high number of enquiries alone is a poor measure of success.

## Serie C and Romania

In the world run Spartak's 65 destination lists for Nava and 32 for Radu never included Italy or Romania. Independent enquiries could arrive, but no club in Serie C or the Romanian leagues received a scouting appointment for either player. The owner was relying on its own established contacts and scouting network. It could overlook a league where the player had just been under contract.

The focused run adds Romania to the countries needed to reproduce the transfers. It includes all three Serie C groups and both Romanian divisions. It covers 426 days with seeds 17 and 29. The comparison starts at `55B8B453`.

- The owner can ask a player's representatives for introductions in his home country and the country of his previous club. Those introductions apply to the individual search. They do not give the parent a permanent network in another country. A convincing offer of more minutes can beat a domestic option. A player with no preference keeps the local option when the opportunities are equal.
- A reserve appearance with little evidence can still justify a scout visit. The first team can still use a short senior appearance in evaluating a goalkeeper. The player has to earn his assessment in the role being discussed.
- With only the search and evidence changes (`8EC7CD6C`, seed 17), Serie C clubs booked visits for both men on 2 August. On 3 August the owner put one player in its second team and the other in the U19s. Both listings vanished. All six visits were cancelled. A move to another development squad now preserves a published search if the owner's original permission is still valid. Each scout has to book again with the correct squad.
- In the next diagnostic run (`A001009A`, seed 17), only two of 30 visits for Nava produced usable reports in the opening window. There were 15 replacement appointments after a missed observation. Staff can now suggest an earlier, relevant drill if the player was unused in his latest eligible reserve or youth game for that side. The observer still needs a free diary slot and must actually see that session. An appearance, a different squad or a new registration invalidates that reason to prefer training.

### What happened after the scout visit

In the next two runs (`5A7ACCE5`), Bari assessed Nava and Spezia assessed Radu in August 2026 in seed 17. In seed 29 Giana Erminio assessed Nava and Universitatea Craiova assessed Radu. At Craiova a preliminary check suggested a chance of half the starts. The actual report put Radu at 89 against an incumbent at 100. The staff would not promise the role. Spezia ran into capacity constraints. A speculative check, an appointment and a credible offer are different stages.

Two separate decisions could also prevent registration.

- A nominal rotation or backup role could veto publication for a player who never made his debut or stopped getting picked. After the plan review, staff now check the player's recent selection record, repeated omissions and willingness to move. A regular starter, a negotiated promise, emergency cover and a real trial still take priority.
- In seed 29 of `DBE2CFD1`, Legion asked for Radu on 29 January 2027, offering 76% of starts with no fee or wages. Personal terms began on 2 February, the last day of Spartak's permission. On 3 and 4 February the owner recorded an expired release but could not renew it because of that very bid. The medical went ahead and delivery failed on 5 February with `ParentRightsLost`. On the last valid day, a live loan bid for the same registration now triggers an owner review. The board reassesses the home role, promises, consent, contract and funding. The original terms remain in force and live negotiations retain their deadline. A test follows an outfield player through this review to a fully funded international registration. Another covers a withdrawn bid, expired offer, changed registration, transfer for sale, new promise, short contract, emergency cover and a late review.

In August 2027 of `5A7ACCE5` the two players ran into different obstacles.

- Vis Pesaro in Serie C made a free offer for Nava on 25 August. It was a deputy job with one projected start in 30. Dobrudzha had also made an offer. Spartak then needed emergency goalkeeping cover. By 30 August the owner had withdrawn the listing and the deputy option was gone. Both medicals ended in a failed registration. The emergency still takes priority.
- In seed 29 Torpedo Miass offered Radu a starting place on 22 August, revised on 25 August. His permission lasted through 30 August. On 28 August the clubs scheduled delivery for 31 August and rejected the offer as expired. Angusht also missed the same deadline. For a job with explicit player permission, the clubs now schedule replies with enough time left for personal terms and the medical where possible. Each remaining stage needs at least one day. This earlier scheduling change alone still left some bids too late for the player to reply.

## Automatic loan registration

A valid loan registers when the parties finish the deal. Both clubs can be outside a transfer window. The borrower can already have a full squad, no free foreign places and a submitted continental list. The loanee keeps an automatic place for that spell, including after a change of round. He still competes for the shirt. Injuries, suspensions, cup ties and the rule about playing against his parent still affect individual fixtures. A permanent purchase has its own registration rules.

The original search deadline determines whether the player authorised a new approach. The same offer can reach personal terms, a medical and registration after that date. Its role and original permission travel with it. An expired spell, a changed owner, an unfunded wage, a withdrawn offer or a genuine change to the job can still stop the deal.

An intermediate run (`E349AB75`, nine countries, seed 17) showed why changing only the list checks was insufficient. Of 59 offers filed before 10 September 2026 with zero to three days of search permission left, 24 passed the clubs' checks and then expired at personal terms. Eleven more lost consent. None registered by 1 October. The personal decision, comparison with other offers, role review and owner checks now distinguish the filing date from the reply date.

### What happened to late bids

The comparator is the last build with accelerated replies and ordinary registration rules (`93B4B73F`). The updated build (`EB8E124A`) also keeps authorised searches and scout visits active between windows. The simulations can generate different offers. These counts describe the effect of the combined changes.

The full database replay followed 95,310 players for 106 days, from 1 August through 14 November 2026, with seed 17 and the same twelve permanent transfers. The timing check follows the first concrete job in each negotiation filed before 1 October with zero to three days of search permission left. The market, negotiation and player identify a bid. A counteroffer counts once.

| Full database | Earlier | Automatic registration |
| --- | ---: | ---: |
| Late bids | 134 | 296 |
| Registered after the search closed | 0 | 88 |
| Fully funded by the parent among those 88 | 0 | 84 |
| Senior minutes at the borrower by 14 November among those 88 | 0 | 87 |
| All loan registrations, including repeat spells | 1,039 | 4,038 |
| Fully funded registrations | 579 | 2,776 |
| Loan spells with senior minutes by 14 November | 1,012 | 3,620 |
| October registrations | 0 | 982 |

The earlier run recorded 11 squad capacity objections at review. The new one recorded no objections for squad capacity or foreign quotas. The changed timing leaves more spells starting near the observation cutoff. In the new run 413 registrations came in November alone. A player with no minutes by that cutoff may still play later.

Massalyga joined Pohronie in the Slovak second division on 14 August and played 1,021 senior minutes on a fully funded loan. Dell went to FC Villefranche on 3 September with a fee and a wage contribution. The same run illustrates a remaining gap between enquiries and actual bids. By the cutoff 527 clubs had asked about Pichienko and 545 about Sokolic. Only six and one respectively had recorded an assessment. Neither had entered negotiations.

### Senior football and returns with automatic registration

Each column compares the earlier build with automatic registration for the same starting population. The unedited run covers 518 days. The two regional runs cover 426 days each. Late bids count the entire run here, including unresolved offers at the cutoff. The other rows count players. Sustained use means at least two starts or, for outfield players, 180 senior minutes on the first loan.

| Measure | Unedited 41 | Regional 17 | Regional 29 |
| --- | ---: | ---: | ---: |
| Opening players | 10,384 | 27,974 | 27,979 |
| Players with senior minutes at any club | 6,544 → 7,006 | 18,470 → 19,752 | 18,475 → 19,732 |
| Players attracting interest | 1,949 → 2,969 | 6,187 → 8,836 | 6,192 → 8,947 |
| First loans | 656 → 1,570 | 1,937 → 4,588 | 1,938 → 4,580 |
| First loans fully funded by the owner | 463 → 1,131 | 1,320 → 3,377 | 1,325 → 3,332 |
| First loans abroad | 254 → 720 | 906 → 2,007 | 874 → 2,011 |
| First loan before any competitive appearance | 160 → 375 | 358 → 1,132 | 318 → 1,153 |
| Sustained use on those early loans | 154 → 357 | 323 → 1,059 | 292 → 1,078 |
| Unused / closed first loans | 5/221 → 19/892 | 18/398 → 64/2,111 | 14/405 → 53/2,115 |
| Goalkeepers with sustained use | 54 → 151 | 105 → 349 | 101 → 352 |
| Outfield players with sustained use | 561 → 1,272 | 1,638 → 3,703 | 1,654 → 3,735 |
| PA 80–120 with a loan | 442 → 1,096 | 1,304 → 3,130 | 1,294 → 3,121 |
| PA 80–120 with sustained use | 407 → 999 | 1,160 → 2,765 | 1,178 → 2,790 |
| Late bids registered / filed | 0/214 → 96/579 | 2/658 → 311/1,699 | 1/759 → 324/1,762 |
| Same returnees with another loan / players | 30/139 → 37/139 | 41/243 → 46/243 | 42/228 → 44/228 |
| Same returnees with senior minutes in 90 days | 36 → 31 | 96 → 95 | 101 → 88 |
| Same returnees with senior minutes by the sixth parent fixture / observed | 77/139 → 76/139 | 89/191 → 94/196 | 96/188 → 87/190 |

In the unedited simulations, 1,669 players with PA 80–120 had the same top-division owner and a search with destinations in both builds. Of these, 245 → 534 went on loan, 204 → 458 joined a lower division and 235 → 517 played senior minutes for the borrower. PA is a reporting attribute only.

Among players who returned and could be followed for 90 days in both builds, repeat loans increased in all three runs. Fewer played senior minutes in those 90 days in all three. Counting through six subsequent fixtures at the parent gives mixed results. Immediate registration improves access to a first loan more consistently than it improves the period after a return.

### The nine careers with automatic registration

Each cell gives the borrowers in order and senior minutes on loan / outside a loan. The simulator chose all destinations. A zero covers the observed period only.

| Player | Seed 17 | Seed 29 |
| --- | --- | --- |
| Lukin | No loan · 0 / 0 | No loan · 0 / 0 |
| Huli | Pobeda · 0 / 90 | No loan · 0 / 270 |
| Nava | No loan · 0 / 0 | Kvant, Cherepovets · 1,080 / 0 |
| Pichienko | Nosta · 1,641 / 0 | No loan · 0 / 0 |
| Sokolic | Ceahlăul Piatra Neamț · 270 / 0 | Chacarita Juniors, AlbinoLeffe · 900 / 0 |
| Radu | Nart · 1,260 / 0 | No loan · 0 / 0 |
| Massalyga | Cherepovets, Volna · 1,005 / 0 | Etar, Arzignano · 2,486 / 0 |
| Elimoghale | No loan · 0 / 0 | No loan · 0 / 93 |
| Dell | No loan · 0 / 1,769 | Druzhba · 739 / 4 |

- Massalyga registered with Cherepovets on 28 October 2026 and with Volna on 24 August 2027. In the other run he played 2,204 minutes at Etar, then 282 at Arzignano in Serie C. All four were fully funded.
- Sokolic reached Ceahlăul in Romania's second division on 12 September 2027 in seed 17. In seed 29 he followed Chacarita Juniors with AlbinoLeffe in Serie C on 11 May.
- Nava and Radu each drew enquiries from Serie C and Romania. In seed 29 Nava registered with Kvant on 26 December 2026 and Cherepovets on 5 September 2027. In seed 17 Tver and Dinamo Vladivostok lost consent before Nava's search deadline. Nart withdrew when its forecast changed. Radu joined Nart on 17 January 2027 in that run.
- Lukin had no loan negotiation. Of 27 clubs with a recorded assessment in seed 17, the last invitation replies from 12 cited insufficient minutes and ten found no role. In seed 29 the same reasons accounted for 14 and 13 of 38 clubs. Registration was never reached. Huli's September 2027 loan in seed 17 had produced no senior minutes by 30 September.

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

Use UTF-8 logs. The comparisons accept gzip-compressed match logs too. In `--opportunities`, `late_search_bids` uses the first recorded job with explicit permission in each negotiation. For the unedited control remove `LOAN_JUVENTUS` and use `752,761,772,776,795`. The world uses `all` for 426 days. Use `LOAN_CHECKS=deals` on these two runs. For the automatic registration check on the full database use 106 days and follow August and September filings through 14 November. For the Italy and Romania comparison use `760,776,790,791,800,1649,1651,1652,1653`, 426 days, seeds 17 and 29, `LOAN_JUVENTUS=returns` and `LOAN_CHECKS=full`. Keep opening exports separate by country selection and seed.

Each interested club counts once per player if it sent an enquiry or went straight to loan negotiations. A screening alone does not count. Enquiries, completed assessments, negotiations and registered loans are separate events. The opening cohort includes all registered ages. The first competitive appearance refers to the observed period, including scheduled youth leagues. Senior minutes come from first-team match sheets. A sustained loan means two starts or, for an outfielder, 180 minutes. A return needs a completed first loan and 90 further observed days. A repeat is a new registration by the same owner within those 90 days. The two sets of returnees may differ. The match stub cannot establish what would happen in the full match engine.
