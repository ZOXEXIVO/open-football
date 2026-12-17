# core/transfers/market-census Specification

## Purpose

The transfer-market census follows staff recommendations through the decisions that lead to a registration and relates top-division roster changes to the movements behind them.

## Requirements

### Requirement: The census accounts for the outcome of paid staff recommendations

The census SHALL report candidate supply, filed recommendations, intake, shortlist, board decisions, approaches, negotiations and completed registrations for domestic and cross-border permanent pursuits. It SHALL identify rejections, deferrals and still-open cases at each relevant stage, retain the staff origin when a different request supplies the eventual signing reason, and reconcile completed deals with deduplicated registration history. Cross-border status SHALL use the selling and buying clubs' associations. Deals and fees SHALL be assigned to August–July seasons by actual registration date.

#### Scenario: A staff tip fills an existing cover request

- **WHEN** a scout recommends a player abroad, the tip fills an existing cover request, and the player signs for a fee after the season changes
- **THEN** the report links the tip to one cross-border paid registration in the season he signed, preserves the cover reason and distinguishes the deal from registrations carrying the staff-recommendation reason

#### Scenario: Repeated scans and a failed settlement

- **WHEN** the same pursuit is inspected on successive days, or a proposed deal falls through before registration
- **THEN** each decision can be traced to that pursuit and only a completed, deduplicated registration contributes a fee or acquisition

### Requirement: The census accounts for changes in top-division nationality shares

For every profiled top division the census SHALL report its top-division main-squad headcount, players with a foreign nationality, observed share and profile share at opening and at each annual checkpoint. It SHALL account for changes in both headcounts through roster entries and exits, including squad moves and changes of division membership. It SHALL report how many divisions finish within ten percentage points of their profile.

#### Scenario: A domestic move changes the foreign share

- **WHEN** a foreign national already playing in the same association joins a top-division main squad from a lower division
- **THEN** the roster account shows a foreign member entering the measured population and the transfer counts as domestic

#### Scenario: Promotion changes the measured population

- **WHEN** a club enters the top division with its existing players
- **THEN** the checkpoint accounts for its players through division membership and closes to the observed foreign and total headcounts

### Requirement: Distinguish repeated evaluations from real loan negotiations

An opt-in report SHALL distinguish listings, candidate evaluations, distinct player and club combinations, approaches, negotiations, withdrawals, refusals, pending outcomes and completed registrations. It SHALL preserve the date and reason at the relevant decision, distinguish a binding restriction from the weakest factor in a combined judgement, and distinguish an unrecorded reason from a sporting refusal. Observation SHALL NOT alter decisions or the random sequence.

#### Scenario: A candidate is evaluated daily and declined once

- **WHEN** multiple staff evaluate the same possibility across several days before one negotiation is rejected
- **THEN** the report shows the repeated evaluations, one negotiation, its terminal stage and reason and zero registrations

#### Scenario: The window ends with a pending offer

- **WHEN** one offer is still pending and another agreement fails before delivery
- **THEN** neither counts as a registration and the pending offer is distinguishable from the failed delivery

#### Scenario: The observer is disabled

- **WHEN** a seeded fixture is run with and without observation
- **THEN** the choices, agreed terms, registrations and random sequence agree

### Requirement: Benchmark new loans against real seasons in the same divisions

The report SHALL identify the real source, season, scope, simulated dates, build, seed, match mode and participating clubs. It SHALL assign each arrival once by actual registration date and receiving division for that season. It SHALL show loan starts, active spells, players, zero-loan clubs, outbound loans, fee transfers and free signings separately. It SHALL compare matching league and tier windows, with explicit denominators, incomplete observations and differences in simulated coverage.

#### Scenario: The arrivals ledger mixes internal and external moves

- **WHEN** a club takes a fee-bearing loan, returns a player, promotes an academy player and signs a free agent
- **THEN** it records one new loan and one free signing, and a separate subsequent permanent registration can count only on its effective date

#### Scenario: A club is promoted and signs nobody on loan

- **WHEN** the club moves up a division between seasons and borrows no players in the new season
- **THEN** it contributes to the correct denominator and the zero-loan count, with neither inherited loans nor returns inflating new business

#### Scenario: A registration does not lead to a match

- **WHEN** a completed spell ends with no appearance and a second spell has yet to finish
- **THEN** the report counts both new registrations and separates closed usage, zero eligible opportunities, missing observations and open spells when reporting starts, appearances and minutes

### Requirement: The loan report explains what happened to a blocked player

The opt-in loan report SHALL follow each owner and player from an approved search through distinct borrower contacts, responses, negotiations, registrations and eligible first-team use. It SHALL identify the date and known reason for no contact, deferral or refusal, distinguish repeated reviews from new borrowers and separate quoted payments, expected receipts and amounts earned. A borrower's decision to open talks SHALL be distinct from the player's decision, a signed deal and registration. Observation SHALL preserve simulation choices and random draws.

#### Scenario: The search spans two windows

- **WHEN** no reachable job exists in the first window and two clubs consider the renewed request in the next, one seeking evidence and one opening talks
- **THEN** the report shows the unsuccessful review, two distinct borrowers, one decision to open talks and the actual outcome of those talks
- **AND** a repeated evaluation, a pending negotiation or a missing observation adds no registration or inferred rejection

#### Scenario: Comparing offers and results

- **WHEN** matched runs use ordinary terms and improved start payments for the same eligible opportunities
- **THEN** the report gives counts and denominators for borrowers opening talks, registered loans, first-team starts and minutes, and spells with eligible games but no use
- **AND** it separates incomplete spells and cases with no opportunity, reconciles earned extras with both clubs' accounts and reports keepers separately from outfield players

### Requirement: The market report explains why a player did or did not receive an offer

The opt-in report SHALL distinguish a lack of reachable openings, an unaffordable fee or wage, insufficient evidence, unavailable scouting capacity, a private visit, an assessment, a sporting rejection, an alternative, a refusal, a negotiation and registration. It SHALL retain the first known obstacle at the relevant decision even when a player also lacks a public assessment. It SHALL report distinct players and parties, dates, roles, divisions and actual eligible first-team use. Private work alone SHALL count as neither declared interest nor a bid.

#### Scenario: A missing public rating masks a different problem

- **WHEN** a borrower fails the wage test for an unrated player before assessing his role
- **THEN** the report shows the wage obstacle and no independent verdict on his football
- **AND** it distinguishes that outcome from a solvent club with no evidence, a club waiting for a visit and a club that assessed and passed

#### Scenario: The scout returns with evidence

- **WHEN** the same borrower defers twice, watches a drill, opens talks once and registers the player
- **THEN** the report separates the two evaluations, one borrower, one observation, one negotiation and one registration, then links his actual starts and minutes

### Requirement: The loan report accounts for reviews before any borrower is reached

The opt-in report SHALL follow each reviewed player and owner across windows, including decisions with zero contacts. It SHALL distinguish loan approval, renewal, deferral and withdrawal, willingness to discuss a private sale, public sale opening and withdrawal with grounds, and competing commitments. A private purchase approach SHALL remain separate from public sale exposure. The report SHALL link each spell to actual eligible senior use and subsequent loans or permanent moves. It SHALL distinguish fee decisions, binding agreements and registrations and identify missing observations. Observation SHALL preserve decisions and random draws.

#### Scenario: A review never reaches a borrower

- **WHEN** one reserve is retained for cover, another has an approved search without a suitable opening and a third loses an interested club before any bid
- **THEN** the report shows the three distinct outcomes with dates and known reasons, without inferring any rejection from an absent report

#### Scenario: Three seasons with the same owner

- **WHEN** a reserve is reviewed several times, registers twice on loan and then joins the second borrower permanently through a private agreement
- **THEN** the report counts one player, two spells with separate starts and minutes, one permanent registration and zero public sales advertised
- **AND** it shows the opening and decision valuations, guaranteed offer and fee outcome for the qualifying sale

#### Scenario: Comparing policy outcomes

- **WHEN** two matched runs cover the same complete windows
- **THEN** the report gives counts and denominators for players publicly listed for sale, loan-only searches, distinct borrowers, registrations, repeat spells and players still without senior football
- **AND** it separates keepers from outfield players, all owned players from blocked reserves and ongoing spells from closed spells with eligible matches but no use

### Requirement: Follow unused players from a completed season to their next games

The opt-in loan report SHALL identify all players with a complete observed campaign under one owner and zero official first-team appearances at home or on loan. Inclusion SHALL be independent of squad, age, acquisition method, listing, contact and subsequent outcome. Report separately the players with other senior football, youth football alone or no recorded play, those unavailable throughout, incomplete evidence and partial campaigns. Keepers and outfielders, manual and automatic arrivals, and cases with no staff action SHALL be distinguishable.

For each eligible player the report SHALL link the review and player preference to distinct borrowers considered, reasons for exclusion before contact, actual contacts, observations, offers and revisions, each party's answer, the decisive final check, registration and actual first-team use. It SHALL distinguish the forecast, signed role, enforceable share, costs to each club and actual starts and minutes. A missing decision or cause SHALL remain visible as missing. Observation SHALL preserve decisions and random draws.

#### Scenario: A search never reaches a borrower

- **WHEN** three otherwise eligible players finish a season unused, one receives no review, another has no reachable job and a third loses the only possible borrower on price before an approach
- **THEN** the denominator includes all three, the report identifies three different outcomes and it infers no player refusal or negotiation

#### Scenario: One start and one unused deputy

- **WHEN** two keepers from the same owner register with one borrower on separate terms after several evaluations and a counteroffer, one plays and the other completes his spell unused despite eligible fixtures
- **THEN** the report shows two distinct placements, their roles and financial terms, the revised negotiation once, one player with senior minutes on loan and one unused eligible spell
- **AND** an open spell, a spell with no eligible fixture and missing observation cannot enter the unused eligible count

### Requirement: Measure whether the wait for first-team football ends

For matched simulation runs the report SHALL give counts, denominators and follow-up periods for players reaching first-team use on loan, at home or after a permanent departure, including time to first appearance, first positive minutes, starts, minutes and delivery against the agreed role. It SHALL track consecutive complete campaigns with no first-team appearance through at least the fourth campaign where observable. A player who changes clubs without playing SHALL remain distinguishable from a player who earns football. Unknown follow-up SHALL be reported separately.

Comparisons SHALL identify build, input world, dates, seed, participating countries, match mode and worker count. They SHALL show outcomes for matched entrants and each run's own qualifying population by seed and position group, including no-contact cases, fully supported loans, repeated spells, unused players and early returns.

#### Scenario: Different paths after the first unused season

- **WHEN** one player earns regular starts at home, one plays for a borrower in a lower division, one is released and remains without a game, and one stays with his owner and spends three further full seasons unused
- **THEN** the report credits the first two with their respective football, records the third player's departure without playing credit and identifies the fourth player's second, third and fourth unused seasons
- **AND** a player observed for two seasons supplies no inferred third or fourth season

#### Scenario: A change increases signings without use

- **WHEN** a matched run produces more registered loans but no additional players with first-team minutes
- **THEN** the report shows the registration increase separately from the unchanged football outcome and shows how many eligible players never played
- **AND** disabling the report on the same build preserves moves, agreed terms, final state and subsequent random draws
