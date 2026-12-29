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

A player who serves a first-team suspension SHALL receive credit for a completed first-team fixture he misses within its scope when his current club spell and the competition's registration rules permit service. This includes a player based with another side of the club. An internal squad change, absence from the coach's shortlist or the state of Force Match Selection SHALL have no effect on service. A restriction on playing in the fixture due to the suspension itself SHALL NOT prevent service.

Only the qualifying side's fixture SHALL reduce the outstanding term. The issuing match, a fixture for which the player lacks the required playing registration, a different side's unrelated appearance and repeated processing of the same match SHALL NOT reduce it. A competition change or season rollover SHALL preserve any unserved term required by the rules. A fully served suspension SHALL cease to block selection.

#### Scenario: Sent off in a continental tie
- **WHEN** a player receives a continental-only suspension on Wednesday
- **THEN** he can play on Saturday in the domestic league and misses his next continental tie

#### Scenario: Sent off in the league
- **WHEN** a league red carries into domestic cups and the cup is next
- **THEN** he misses the cup tie and serves one match while his league-only caution ban remains

#### Scenario: A ban in each
- **WHEN** a player holds a league-only ban and a continental ban and represents his country
- **THEN** the international is unaffected and neither ban is reduced

#### Scenario: A U20 player serves a senior league suspension

- **WHEN** a midfielder registered with the U20s incurs a one-match caution suspension playing for the first team, remains registered for the league and misses the next completed first-team league game
- **THEN** that game reduces the suspension from one match to zero, even if he was absent from the candidate pool
- **AND** the same qualifying absence serves the same term with Force Match Selection on or off

#### Scenario: The following season opens with a cup tie

- **WHEN** the midfielder ends the season with one match to serve in that league, the rules carry the suspension forward, and his first team then plays a domestic cup tie and two fixtures in that league
- **THEN** the suspension permits the cup tie and remains outstanding until he misses the first qualifying league fixture
- **AND** he is free of that suspension for the second league fixture

#### Scenario: A player moves squads between team selection and result processing

- **WHEN** the senior side completes a qualifying match without a suspended player, and the club moves him between its senior and reserve squads before applying the result
- **THEN** one match is served, regardless of the squad that holds his registration when the result is applied
- **AND** a simultaneous development match and a repeated copy of the senior result serve no further matches

#### Scenario: Admission is pending

- **WHEN** a suspended youth player has no place or exemption on a required senior list and misses a league game, then gains admission and misses the next qualifying game
- **THEN** only the fixture after admission counts towards his suspension
- **AND** a stayed or overturned sanction consumes no matches during the stay or after the ruling
