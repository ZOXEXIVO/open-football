# core/transfers/view Specification

## Purpose
Provides read-only projections of the world for the market to consult — resolving a player's identity, club, and a uniform market summary of him — without deciding anything itself.

## Requirements

### Requirement: A player-facing market summary surfaces valuation and career-pressure context uniformly
The system SHALL build a single player market summary — combining estimated value, contract status, position-group ranking, career-desire pressures, loan willingness, and seller-plausibility context — from the same construction path whether the caller is scanning the whole player pool or resolving one specific candidate, so both paths describe a given player identically.

The summary SHALL carry the two readings of the player that do not depend on who is asking: his level floor, and the wage he would ask to move. Every club SHALL read the same two figures for him on the same day.

Any player on the world pool SHALL resolve to his summary by his id, from any country. A caller that holds the live club and player records SHALL give the gate the same reading of him as a caller that holds his summary.

#### Scenario: Pool scan and single-candidate lookup agree
- **WHEN** the same player is resolved once through a country-wide pool scan and once through a direct single-player lookup in the same simulated week
- **THEN** both summaries report the same estimated value, position-group rank, and seller-plausibility fields for him

#### Scenario: A foreign player is found by his id
- **WHEN** a club's shortlist names a player registered in another country
- **THEN** his summary resolves, and the gate reads him as it would read a domestic player

#### Scenario: The live path and the summary path agree
- **WHEN** a negotiation reads a reserve-squad player from the live records, and a scan reads the same player from his summary on the same day
- **THEN** both give the gate the same ability, the same rank in his position group and the same expected wage

### Requirement: A loan has one market identity with separate football and ownership facts

Every market route SHALL be able to find a loanee once by player identity. The loan record SHALL distinguish the current borrower and squad, loan term and purchase rights, contracting owner and country, parent contract and known future commitment. The player's observed experience, fielding side and competition SHALL supply the sporting evidence. The owner SHALL supply authority to sell, contract runway, sale stance, price and its own need for the player. A projected destination SHALL remain separate until it registers him.

#### Scenario: V01 Same division as the observer

- **WHEN** a Serie A club lends a player to a Serie B club and a second Serie B club scans locally
- **THEN** the player is visible in Serie B and the seller is the Serie A club, with the owner's contract and full wage basis rather than the borrower's subsidised share

#### Scenario: V02 Three countries

- **WHEN** the player competes in a different country from the owner and the observer
- **THEN** local lookup, international lookup and a direct enquiry agree on the player, roles of the parties and terms, and the player's market reach reflects where he actually plays

#### Scenario: V03 A spell spans two squads

- **WHEN** a loanee changes squad at the borrower after a senior appearance
- **THEN** the same file retains his senior evidence and dates and any new youth football is attributed to the actual side

#### Scenario: V04 The borrower looks at its own player

- **WHEN** the borrowing club considers making the deal permanent
- **THEN** the player is a possible acquisition from the owner and occupies one place in its projected squad, with loan costs replaced by permanent terms on delivery

#### Scenario: V05 An unresolved owner

- **WHEN** a covered performance belongs to an imported loanee with no resolvable seller
- **THEN** the performance remains attributable and the inability to obtain the owner's agreement is explicit, with no invented sale, fee or club

#### Scenario: V06 A change after the weekly scan

- **WHEN** a loan ends or ownership changes between an observation and an approach
- **THEN** the next action uses the current authority and status, retains historical attribution and cannot proceed on a stale seller

### Requirement: Market records distinguish competitive youth form from senior experience

The market SHALL preserve a player's recent competitive youth performances separately from official senior football. Domestic searches, covered foreign searches and direct lookups on the same date SHALL agree on the available facts. The record SHALL identify the fielding side, competition, dates and role where known, including for a guest or loanee. It SHALL preserve known starts, substitute appearances, minutes, goals, assists and performance evidence. Missing details SHALL remain unknown. The registration holder, seller and fielding side SHALL retain their distinct meanings.

#### Scenario: An attacking midfielder plays only for the borrower's U19 side

- **WHEN** a player on loan from another country records 19 starts, two substitute appearances, 18 goals and two assists in the borrower's scheduled U19 league and has no senior appearances
- **THEN** a local lookup and a covered foreign search each find one player with 21 U19 appearances, 18 goals, two assists and zero senior appearances
- **AND** the U19 side receives credit for the performances and the contracting owner retains authority over a future move

#### Scenario: League fixtures and exhibitions share a statistics category

- **WHEN** a player scores twice in a scheduled youth league match and three times in a preseason friendly, then stays on the bench in the next league fixture
- **THEN** his competitive youth record includes one appearance and two goals, even when both played fixtures share the same statistics category
- **AND** a missing individual rating supplies no performance grade

#### Scenario: A guest changes squad across a season boundary

- **WHEN** a U20 player starts a U18 league fixture as an eligible guest, later changes his regular squad and the season rolls over
- **THEN** the market still attributes that recent performance once to the U18 side on its original date, including during the transfer window
- **AND** a later senior appearance contributes only to the appropriate senior record and future fixtures contribute nothing on the earlier date
