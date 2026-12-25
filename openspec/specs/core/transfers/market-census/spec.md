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

### Requirement: Compare promised roles with actual consideration and use

An opt-in report SHALL distinguish the proposed duty and forecast, signed terms, eligible matches, admission for the relevant position, selection, use and delivery. It SHALL retain the first known reason for an eligible omission and separate unavailability, missing records and open spells. It SHALL report changes in offered jobs and completed placements alongside forecast error without changing decisions or random draws.

#### Scenario: A strong score hides a missed opportunity
- **WHEN** one eligible loan player never enters consideration for the position and another reaches the bench but remains unused
- **THEN** the two histories show different grounds for zero minutes and both count as eligible unused spells

#### Scenario: A change in the roles offered
- **WHEN** several proposed starting jobs become rotation offers or never reach signature
- **THEN** the comparison retains the original duties and separately reports signed duties, participation, signed forecast error and actual minutes
- **AND** a withdrawn offer has no fictitious delivered share

#### Scenario: A short spell has no eligible fixtures
- **WHEN** the player is injured through the only games or a spell is still open at the cutoff
- **THEN** the report separates the case from completed loans with eligible games and no use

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

### Requirement: Follow the outcome of each trial and interrupted search in date order

Opt-in observation SHALL link the owner decision and trial interval to the intended position, planned and eligible fixtures, actual involvement, next decision and renewed contact. It SHALL distinguish use before the invitation, during the trial and afterwards, and follow players without contact or a trial on the same calendar. Repeated reviews and overlapping routes SHALL preserve distinct player counts and leave decisions and random draws unchanged.

#### Scenario: Home minutes came first
- **WHEN** a player appeared in September then had an unused trial in January
- **THEN** the September appearance remains on his season record and cannot count as use during or after the January trial

#### Scenario: A different route provides the football
- **WHEN** a player is not used in his trial and later plays after a loan or permanent move
- **THEN** the report shows the interrupted search, subsequent route, time to first use, starts and minutes with the receiving team

#### Scenario: There is no subsequent observation
- **WHEN** a player has a complete entry season and the simulation ends before a complete following season
- **THEN** the player remains in the entry population and cannot count as a completed unused follow-up

### Requirement: Explain when a feasible loan stopped being deliverable

For each version of a loan proposal, opt-in observation SHALL identify the party, phase, date, earlier assessment and decisive condition at a failed check. It SHALL distinguish contradictions already present, actual changes, elapsed permissions and unknown history. Counts SHALL distinguish earlier refusals, withdrawals, pending talks, unresolved evidence and registered moves, leaving the simulation and its random sequence unchanged.

#### Scenario: A parent check changes
- **WHEN** the parent authorises a job and later needs the player to cover an injured incumbent
- **THEN** the report shows the last supporting decision and the first conflicting parent decision with its reason and timing
- **AND** the event counts once and contributes no refusal by the player

#### Scenario: A forecast changes after an offer
- **WHEN** a borrower still meets its agreed share at a lower forecast but subsequently loses enough fixtures to miss the agreed minimum
- **THEN** the report attributes any resulting withdrawal to the lost capacity at the decisive check

#### Scenario: The old offer has no comparable earlier record
- **WHEN** an observation starts during an existing negotiation with no recorded earlier permission
- **THEN** the earlier state remains unknown and the final check is recorded independently

### Requirement: Explain what the player would have lost by waiting

The opt-in report SHALL distinguish the alternatives known at the decision from later activity. For loans and permanent approaches it SHALL identify the observed eligible wait, playing prospects at home and away, term, return security, relevant competing opportunities, stage, decision and known grounds. It SHALL separate a player refusal from a club check, expiry, an unavailable approach or an unknown outcome and preserve simulation choices and random draws.

#### Scenario: A season contains an earlier decision and a later bid
- **WHEN** a player rejects a loan and receives a permanent bid in the next window
- **THEN** the first decision shows the alternatives then known, separately from the later approach and the season's total offers

#### Scenario: The mix of offered roles changes
- **WHEN** two runs produce different proportions of cover and starting roles
- **THEN** the comparison reports decisions and actual football by role gain, alternative and move type with denominators for each stage
- **AND** a missing cause remains unknown and cannot establish a refusal based on level

### Requirement: A standout can be traced from the field to the next decision

The opt-in report SHALL distinguish the verified youth performance, senior staff review, editorial decision, covered scouts with relevant openings, private follow-ups, independent observations and subsequent minutes. It SHALL keep the original fixture identity through changes of squad and distinguish a pass from missing information.

#### Scenario: A visible result yields no public pursuit

- **WHEN** one exceptional match triggers an internal review and a private scouting enquiry but no offer
- **THEN** the report shows which decisions occurred, their evidence and the next step or reason for stopping, even with zero publicly interested clubs

### Requirement: The census follows isolated appearances and players with no regular fixtures

The opt-in report SHALL follow players from arrival, first senior appearance or loss of a viable playing programme, including those who receive no review, listing or offer. It SHALL retain the existing complete zero-appearance cohort and separately identify a sole substitute appearance, subsequent brief entries, repeated starts and sustained minutes. It SHALL distinguish actual play at the owner, borrower and later clubs from youth and other senior football. It SHALL show opportunities remaining, eligible omissions, reasons for holds, time to the next appearance and start, review decisions and missing observations.

#### Scenario: An entry near the final whistle

- **WHEN** a substitute enters once for zero completed minutes and never starts
- **THEN** the report shows one appearance, zero positive minutes and zero starts, and keeps him visible in the isolated-appearance follow-up
- **AND** a player observed only until the day of his debut remains distinguishable from one who missed ten subsequent eligible fixtures

#### Scenario: The regular squad has no matches

- **WHEN** a goalkeeper plays one youth match as a guest while his regular squad has no programme
- **THEN** the report identifies both facts, separates real absences and preserves his case even if no loan search began

### Requirement: The census explains where a domestic or foreign opportunity ended

For each owner, player and registration period the report SHALL distinguish the grounds for authority or protection, advertised and authorised costs, reachable markets, actual enquiries, scouting decisions, visits, assessed duties, offers, responses, registrations and delivered minutes. It SHALL separate independent borrower searches from invitations, distinguish previous market contacts from new ones, identify the first observed obstacle and report subsequent progress. Distinct participants, jobs, negotiations and spells SHALL be countable separately from repeated checks. An unobserved step SHALL remain unknown.

#### Scenario: A player is visible abroad and has no public interest

- **WHEN** three foreign clubs each evaluate him five times, one books a private visit and none advances to a public pursuit
- **THEN** the report shows three distinct evaluating clubs, fifteen evaluations, one booking and no public interest
- **AND** a missing assessment is distinguishable from a poor assessment, a genuine lack of fixtures, a parent hold and a financial refusal

#### Scenario: Two paths lead to one deal

- **WHEN** a private enquiry and a parent recommendation lead to the same registration after a fee revision
- **THEN** the report preserves both origins and the change in terms, counts the deal and subsequent starts once and distinguishes waived fees from full salary support

#### Scenario: A higher transfer count hides worse access to football

- **WHEN** a candidate build registers more loans but fewer previously blocked keepers play, or removes credible opportunities for other players
- **THEN** the matched report exposes those losses alongside gains, with counts and denominators by seed, position, arrival route, market and funding
- **AND** a change in observers or worker count leaves decisions, finances, team sheets and random draws unchanged

### Requirement: The market census follows each spell without a club

An opt-in report SHALL follow players already unattached at opening and subsequent entrants, including those with no interest. It SHALL distinguish a known release from first observation, a review from a concrete offer, distinct offering clubs from repeated contacts, and club checks from player decisions. It SHALL record the first offer date, route, known obstacles, terms, refusals, outstanding talks and final disposition. A successful placement SHALL require a completed registration from the pool. Observation SHALL preserve decisions and random draws.

#### Scenario: An imported player has no recorded release

- **WHEN** a player enters the opening pool without a reliable release date and receives no offer for the next 90 days
- **THEN** the report shows 90 observed days without an offer, an unknown prior duration and zero offering clubs
- **AND** it distinguishes a lack of reachable jobs from known failed checks and missing evidence

#### Scenario: Two clubs approach on the same day

- **WHEN** one club reviews a player three times and revises its proposal, a second club offers terms the same day and the player joins the second club
- **THEN** the report counts two distinct offering clubs, one first-offer date and one registration
- **AND** it identifies the winning route and terms without counting the other club's proposal as a second placement

#### Scenario: The player becomes available again

- **WHEN** a signed player is released again and later retires from the pool
- **THEN** his two spells show one registration and one retirement, each against its own entry
- **AND** pre-contracts, same-day domestic moves before pool entry and other zero-fee moves stay separate

#### Scenario: Observation is switched off

- **WHEN** the same seeded fixture runs with observation enabled and disabled
- **THEN** its offers, decisions, contracts, finances, registrations and next random draw agree

### Requirement: A comparison shows both recruitment and the cost of processing it

For matched three-season runs the report SHALL identify the build, opening population, data, dates, seed, match mode and worker configuration. It SHALL give counts and denominators for first offers within 90 days, registrations within 365 days and spells still open after 365 and 730 days. It SHALL separate retirement, unknown exits and incomplete follow-up. It SHALL show each season and the complete run, including elapsed simulation time, CPU time, measured parallel activity and time spent processing the market.

#### Scenario: The pool shrinks because players retire

- **WHEN** more players retire and the same number find clubs in two otherwise comparable cohorts
- **THEN** the report shows the extra retirements separately and gives no additional placement credit

#### Scenario: The simulation ends mid-search

- **WHEN** a player enters with 100 days left in the run and remains unsigned
- **THEN** he contributes to the 90-day comparison and is shown as incomplete at both longer horizons

#### Scenario: Parallel work narrows late in the simulation

- **WHEN** the revised market finishes in similar total time but uses fewer busy cores during country processing in the third season
- **THEN** the comparison exposes that season's change in parallel activity alongside throughput, market workload and time in serial settlement
