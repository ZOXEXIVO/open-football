# core/transfers/pipeline/advice/scan Specification

## Purpose
Generates and intakes staff transfer advice each week: what scouts and staff surface as recommendations, which of those recommendations are still fresh enough to act on, how many open requests a club may carry at once, and the weekly diagnosis of why an available player has not moved.

## Requirements

### Requirement: Recommendation intake only considers recent staff advice
The system SHALL only fold a staff transfer recommendation into an open or new transfer request if it was filed within the last 7 days.

#### Scenario: Stale recommendation is ignored
- **WHEN** a scout recommendation was filed 10 days ago and has not yet been acted on
- **THEN** the weekly recommendation-intake pass does not consider it for opening or extending a request

### Requirement: A club's active transfer request count is capped

The system SHALL cap the number of simultaneously active (non-terminal) transfer requests a club may hold, and SHALL refuse to open a new recommendation-driven request once that cap is reached. Requests funded earlier in the same intake SHALL count against the cap and available budget before another request opens.

#### Scenario: Eighth request blocked

- **WHEN** a club already has 8 active transfer requests
- **THEN** a new recommendation-driven request is not opened until an existing one resolves

#### Scenario: One remaining request slot

- **WHEN** a club with seven active requests receives several fundable recommendations for distinct openings in one pass
- **THEN** it finishes with at most eight active requests, and new allocations fit the uncommitted funds available to it

### Requirement: Weekly market circulation diagnoses why each publicly available player has not moved
The system SHALL run a weekly circulation pass over every publicly available player, tagging each with a status (already-interested, too-early-to-buy, blocked-with-reason, or open) based on listing age and a scan of plausible buyers, subject to a per-country scan budget.

#### Scenario: A very recent listing reads as too early
- **WHEN** a player listing is under 14 days old
- **THEN** the circulation pass tags him "too early" rather than running the full buyer scan

#### Scenario: Scan budget exhaustion keeps the previous diagnosis
- **WHEN** a country's circulation pass has already performed 200 full buyer scans in the current weekly pass
- **THEN** further players keep their previous diagnosis rather than receiving a fresh scan that week

### Requirement: A breakout player must clear a discoverability threshold to enter scouting attention
The system SHALL compute a 0-100 breakout score for standout non-star performers from position-weighted output, discounted by league reputation (except for youth squads), and SHALL only treat a player as a breakout once that score clears a fixed threshold.

#### Scenario: Breakout threshold gates discovery
- **WHEN** a player's breakout score is 45.0 or higher
- **THEN** he becomes eligible to enter club watchlists and recommendation flows as a breakout candidate

#### Scenario: A player's own desire to leave can lower his discovery bar
- **WHEN** a player privately wants to leave and the watching league's reputation exceeds his own club's league reputation by 1200 or more
- **THEN** his effective breakout/discovery bar is lowered, down to a floor of 22.0

### Requirement: Staff advice and its intake act only on a player the gate has read
The system SHALL file a staff recommendation only for a player whose move the gate reads as at least "may be privately scouted", and SHALL open a transfer request or a shortlist place from a recommendation only when the gate reads the move as at least "may be shortlisted". This SHALL hold for every source of advice: the scout network, scouts' memories of players seen, expiring contracts, bargains, loans and players seeking game time.

A recommended player who cannot be read, at home or abroad, SHALL be dropped. He SHALL NOT pass because no reading was available.

#### Scenario: A remembered foreign player the club can no longer reach
- **WHEN** a scout's memory names a foreign player whose standing no longer fits the club
- **THEN** no recommendation is filed for him, and no file is opened

#### Scenario: Intake does not open a request for an unreadable player
- **WHEN** a recommendation names a player who no longer resolves to a readable player
- **THEN** intake opens no transfer request and no shortlist place for him

#### Scenario: A recommendation the club could act on
- **WHEN** a recommendation names a player whose move the gate reads as "may be shortlisted"
- **THEN** intake may fold it into an open request or open a new one, within the club's request cap

### Requirement: Actionable foreign staff advice can lead to a permanent purchase in later seasons

A club SHALL be able to discover and act on fresh staff advice about a player at a club in a covered foreign association in each season. A current, readable recommendation SHALL be able to reach a funded request, shortlist, board decision, negotiation and paid permanent registration when the participants agree and the applicable sporting, financial, window and registration conditions are satisfied. The club SHALL respect advice freshness, capacity, scout reach and the ordinary reasons for refusal.

#### Scenario: A later-window recommendation completes abroad

- **WHEN** two season rollovers have passed, staff identify a reachable player abroad for a funded need, the board approves, the clubs and player agree terms and registration is open
- **THEN** the buyer can register one permanent transfer for the agreed positive fee with the correct selling and buying clubs

#### Scenario: A valid reason stops the same route

- **WHEN** the same candidate would occupy a required foreign registration slot and the buyer has none available
- **THEN** the purchase cannot register and that reason is visible in the census

### Requirement: A recommendation earns a role in the buying club's plans

Before funding a request or shortlisting a recommended player, the club SHALL identify the position, duty, purpose, relevant dates and attainable standard independently of that player's rating and price. It SHALL compare the player with available internal options and overlapping arrivals on those terms. A tip can reveal an unplanned opportunity when staff can show a material improvement, a cover need or a viable development place. The original source of advice and the sporting reason SHALL both remain identifiable through the board decision and any resulting purchase.

#### Scenario: An elite club receives a tip below its upgrade standard

- **WHEN** a club with established senior keepers and available cover seeks a goalkeeper upgrade at 143 and receives an affordable tip assessed at 119 with 68% confidence and no evidence supporting another job
- **THEN** the upgrade retains its standard and budget, the tip creates zero new funded requests or shortlist places, and the club makes no offer for him on that evidence

#### Scenario: A club actually needs a backup

- **WHEN** the same candidate's observed football supports a different club's vacant backup role, the club has no available internal cover for that period and the terms fit its resources
- **THEN** staff can shortlist him for cover and progress the move through the ordinary board, negotiation and registration stages

#### Scenario: A strong foreign player reveals an upgrade

- **WHEN** a club has no open search at a position and a scout brings independent, credible evidence that an attainable player from a smaller league would improve the occupied role
- **THEN** the club can open a funded upgrade case against the incumbent, shortlist the player and complete the purchase if the ordinary conditions hold

### Requirement: Advice carries the quality of evidence for the proposed duty

Every source of advice SHALL distinguish evidence supporting discovery from evidence supporting a judgement about the job. The latter SHALL reflect dated performances available to the observer, duties, minutes, level of opposition, familiarity and staff judging ability. A development case SHALL identify the relevant progress or strength and a credible route to football. Recording, forwarding or reviewing the same observation SHALL preserve its original source and evidential weight. Public interest, price and the absence of an observed ceiling SHALL establish neither suitability nor upside.

#### Scenario: A goalkeeper attracts interest after one good match

- **WHEN** a scout learns of a strong lower-division performance and has a specific question about how the keeper would cope with the proposed duty at the buyer's level
- **THEN** the club can schedule a covered follow-up within its capacity, with the question recorded
- **AND** passing the same tip from scout to director or presenting it at a meeting produces no extra match viewing or automatic full role fit

#### Scenario: Better evidence changes the decision

- **WHEN** subsequent distinct, accessible performances support the keeper in that duty against comparable opposition
- **THEN** the updated role assessment can progress him for an available job, with the observer, dates and supporting evidence retained

### Requirement: Alternatives compete for the same funded opening

The club SHALL rank qualified recommendations for one opening as alternatives on one request and budget. It SHALL account for pending commitments over the intended period and recheck any material change before bidding and before agreeing terms. When the evidence or role behind an unsigned recommendation is insufficient, the club SHALL defer or decline it and preserve the original observations. This SHALL apply equally to domestic, foreign and previously opened recommendation-driven cases.

#### Scenario: Two keepers arrive in one weekly intake

- **WHEN** two qualified tips compete for one backup role in the same week and no distinct need exists
- **THEN** both can compete on one funded shortlist, its allocation is counted once, and at most one purchase can fill that role
- **AND** repeating the intake creates zero additional places or reservations

#### Scenario: Two genuine needs in one position

- **WHEN** the club needs senior cover this season and has a separately funded, supervised development place with a feasible route to football
- **THEN** it can pursue different goalkeepers for those roles if it can meet both commitments

#### Scenario: An approved tip loses its role

- **WHEN** a loan arrival or a fit returning keeper fills the only job on which a pending purchase depended, after board approval and before agreement
- **THEN** the club withdraws or defers the pursuit, or obtains fresh agreement for a different independently supported role

#### Scenario: An older approved request comes up for action

- **WHEN** a pending staff request carries a candidate-derived minimum and its evidence and role cannot be substantiated when next reviewed
- **THEN** that approval cannot authorize a further bid or agreement, and the player remains eligible for a fresh assessment if circumstances change
