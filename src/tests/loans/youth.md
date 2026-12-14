# Youth placements and first-team minutes

The revised run delivered 15,790 more first-team minutes across two fewer loan registrations. The share of eligible spells with no minutes fell from 32.1% to 29.8%. Candidate evaluations rose 29.6%. This is a single seeded comparison.

## Matched census

Both runs used the [isolated loan census](README.md) with the fast match stub, seed 17, eight workers, full checks and countries 765, 771 and 776. The 215 days ran from 1 August 2026 through 3 March 2027 inclusive. The baseline used the working tree at `68343bc8f` before the youth changes. Both runs covered 216 clubs. The simulation starts partway through a transfer window and omits other countries. These are observations through the cutoff, including ongoing loans.

| Measure | Before | After |
|---|---:|---:|
| Candidate evaluations across routes | 66,479,034 | 86,146,581 |
| Distinct evaluated player, parent and borrower triples | 1,289,773 | 1,392,720 |
| Negotiations opened, including shortlists | 2,433 | 2,279 |
| Distinct triples in negotiations | 2,378 | 2,237 |
| Refusals recorded by the census | 1,315 | 1,235 |
| Withdrawals | 524 | 453 |
| Agreements withdrawn | 10 | 14 |
| Failed deliveries | 15 | 10 |
| Borrower registrations | 569 | 567 |
| Eligible first-team fixtures across spells | 6,995 | 6,872 |
| First-team starts | 2,314 | 2,487 |
| First-team minutes | 207,109 | 222,899 |
| Minutes per registration | 364.0 | 393.1 |
| Unused spells with at least one eligible game | 182 | 169 |
| Spells with no eligible game | 2 | 0 |
| Registrations at age 21 or younger | 300 | 296 |
| First-team minutes for that age group | 93,666 | 103,059 |
| Unused spells with eligibility in that age group | 127 | 123 |
| Keeper registrations | 9 | 6 |
| Keeper minutes | 2,460 | 2,880 |
| Share of eligible spells with no minutes | 32.1% | 29.8% |
| Share of eligible spells with no minutes at age 21 or younger | 42.3% | 41.6% |

The spells table counts each borrower registration once. Eligibility comes from first-team selection pools. First-team minutes exclude reserve and youth matches. The unused share excludes spells without an eligible game. Both runs had zero missing match records for the tracked spells.

## Timing and delivery

The opening date matters. January and February arrivals had less time to play before the cutoff.

| Registration period | Before spells | After spells | Before minutes | After minutes | Before unused with eligibility | After unused with eligibility |
|---|---:|---:|---:|---:|---:|---:|
| August to December | 115 | 108 | 110,552 | 115,905 | 23 | 12 |
| January to March 3 | 454 | 459 | 96,557 | 106,994 | 159 | 157 |

Of the players aged 21 or younger, 11 earlier arrivals went unused, down from 20. Among later arrivals the count rose from 107 to 112. One 18-year-old keeper on a 60% share accounted for all 2,880 keeper minutes in the revised run. The five winter keeper signings carried shares between 10% and 25% and played no first-team minutes in 39 eligible fixtures combined. The loan census records the signed share but cannot establish whether the parent had requested regular starts in those cases.

At the cutoff, 156 of 498 loans with a signed share and at least six eligible fixtures had reached the agreed minutes, compared with 149 of 490 before. This calculation uses the nearest whole minute to 90 times eligible fixtures times the agreed share. It excludes youth football and is separate from any appearance clause or formal recall decision.

## Workload and reconciliation

| Candidate checks by route | Before | After |
|---|---:|---:|
| Listed | 40,149,107 | 54,681,645 |
| Direct | 1,403,753 | 1,102,108 |
| Foreign | 21,358,282 | 25,657,012 |
| Broadcast | 3,567,892 | 4,705,801 |
| Invitation | 0 | 15 |

The census counts every `Evaluated` event, including repeated screens. Both distinct sets stayed below the reporting cap. The number of advertised player and parent pairs changed from 5,340 to 6,637. The listed route accounted for 14,532,538 of the 19,667,547 additional evaluations. Scans can revisit each listing on multiple days. Negotiation counts include shortlists and use the market and negotiation ID.

The invitation route also recorded 16,662 role projections before final pricing. Of these, 16,631 did not clear the minutes check. This work occurs before the invitation's `Evaluated` stage. Six named invitations opened talks and three led to registration. In market 765, talks 680 and 683 placed two U20 defenders who played 860 and 880 minutes. Talk 682 placed a midfielder who played 324 minutes in 13 eligible matches, 39 minutes below his 31% share.

Every registration matched a unique market and negotiation ID. There were no duplicate registrations by date, player, owner and borrower. There were 55 repeat approaches before and 42 after. No two negotiations for the same player, owner and borrower had overlapping date ranges beyond a shared boundary day.

Before the change, nine repeats opened on the day the preceding attempt closed. All nine coincided with the player's registration at a different borrower. The new reservation check blocks reopening from an old snapshot during that handover. The revised run had no same-day repeats.

## Youth match sheets

The new census observer joins the guest list at selection to the actual starting lineups by selection ID and matches the team's league ID. It reads friendly-classified youth fixtures separately. Across 6,220 team sheets, 61,839 starts went to residents, 5,833 to development guests and 748 to other supplements. Guest starters included 630 keepers and played 494,512 minutes in total.

Every side fielded eleven starters. No side exceeded one guest keeper or three guest outfield starters. No guest starter also played for another side that day. The baseline did not record guest identity. Controlled selection tests cover a resident behind plan, a settled keeper, simultaneous fixtures and a rescheduled fixture.

The `development` log fields are date, club, team, starter count, available guests, resident starts, guest starts, guest keeper starts, guest starter minutes and guest starters appearing more than once that day. These lines are independent of the loan report's first-team totals.

## Executable SHA-256

- Before `C5044DEC733B04FF74970E8921EB7DE4EFA864BCCD735F153AAD8797F6BD6EB8`
- After `74D7155765B45375C27411B7854CAA8AD9545C5E0AB853D23E5A1A1AE15AA4EC`
