# core/league/rules Specification

## Purpose
Owns the league's disciplinary and financial fair play regulations: suspension bookkeeping from match events and the escalating sanction lifecycle for clubs breaching financial thresholds.

## Requirements

### Requirement: Disciplinary tracking from match events
Each completed match SHALL update a player's applicable caution counters and suspensions exactly once. Rules SHALL define match-count cutoffs by team, accumulation thresholds, second cautions, direct dismissals, offence-specific lengths, review and expiry. A dismissed player SHALL leave immediately. A second caution causing dismissal SHALL NOT also trigger an unintended duplicate ban.

#### Scenario: Player receives a yellow card that crosses the threshold
- **WHEN** in the English league profile a player receives his fifth league booking in his club’s 19th game
- **THEN** a one-game league ban applies, while a fifth first reached in game 20 incurs no five-card ban

#### Scenario: Higher threshold
- **WHEN** the tenth booking is reached by the club’s 32nd league fixture under the same profile
- **THEN** the ten-card threshold issues two league games and a cup caution has no part in the count

#### Scenario: Player sent off directly
- **WHEN** one direct dismissal is assigned three matches and another offence carries one
- **THEN** the respective bans are three and one, regardless of earlier cautions

### Requirement: Financial fair play case lifecycle
Only an opted-in competition with jurisdiction SHALL assess each participating club over its configured accounting window. It SHALL open one case for a deficit beyond its warning band outside cooldown. The bands SHALL escalate from warning to fine, capped points deduction or dated embargo according to severity. A hearing SHALL deliver a recorded decision. Applicable appeal and stay rules SHALL determine the effective date. The responsible competition and club SHALL apply or reverse each consequence exactly once and retain the history.

#### Scenario: Club deficit just above the warning band
- **WHEN** an enrolled club crosses only the warning threshold
- **THEN** a warning case opens with a hearing after the configured delay and a club in a disabled competition receives no case

#### Scenario: Club deficit far above the points-deduction band
- **WHEN** an excess goes beyond the deduction band but remains below the next sanction
- **THEN** the deduction scales with excess up to the configured cap

#### Scenario: Case reaches its hearing date
- **WHEN** a fine and an embargo against different clubs each become effective and the hearing is processed twice
- **THEN** one debit appears for the first club and the second is barred from the activities named until expiry

#### Scenario: Club already under cooldown
- **WHEN** the latest concluded case remains within its cooldown
- **THEN** the same exposure creates no second case

#### Scenario: Successful appeal
- **WHEN** an applied deduction is overturned before the table closes
- **THEN** the effective table is corrected once, earned points remain unchanged and both decisions are retained

### Requirement: A suspension is served in the competitions it was given in
A sanction SHALL state the competitions and editions in which it applies. Each missed eligible fixture in that scope SHALL discharge one match, once. Postponements, friendlies outside the scope and unrelated matches SHALL discharge none. Concurrent sanctions, transfers, appeals and season boundaries SHALL preserve the policy for each offence.

#### Scenario: Sent off in a continental tie
- **WHEN** a player receives a continental-only suspension on Wednesday
- **THEN** he can play on Saturday in the domestic league and misses his next continental tie

#### Scenario: Sent off in the league
- **WHEN** a league red carries into domestic cups and the cup is next
- **THEN** he misses the cup tie and serves one match while his league-only caution ban remains

#### Scenario: A ban in each
- **WHEN** a player holds a league-only ban and a continental ban and represents his country
- **THEN** the international is unaffected and neither ban is reduced
