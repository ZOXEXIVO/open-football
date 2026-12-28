# core/competitions Specification

## Purpose
Assembles and simulates global international tournaments (e.g. a World Cup) by aggregating continental qualification results into a single worldwide competition and progressing it match by match.

## Requirements

### Requirement: Tournament assembly is date-gated to a single annual trigger
An edition SHALL open assembly once on June 1 of its tournament year. A blocked draw SHALL retain that specific assembly attempt for correction before play. Retrying it SHALL require a corrected field and leave no duplicate fixtures.

#### Scenario: Non-trigger date
- **WHEN** a date other than June 1 is processed with no pending assembly
- **THEN** no new tournament is assembled

#### Scenario: Correction before kickoff
- **WHEN** an allocation rejected on June 1 is corrected before the first match
- **THEN** the original assembly can complete once, using that edition's own qualification records

### Requirement: Tournament year is derived from a fixed qualifying lead time
The system SHALL treat a competition configuration as due for assembly only when its qualifying cycle started exactly two years before the candidate tournament year.

#### Scenario: Configuration not due
- **WHEN** a competition's qualifying cycle did not start two years prior to the current year
- **THEN** that configuration is skipped for tournament assembly this cycle

### Requirement: Duplicate tournament assembly is prevented
The system SHALL NOT create a new tournament instance for a competition/year combination that already has an active tournament.

#### Scenario: Tournament already active
- **WHEN** a tournament for the same competition id and cycle year already exists
- **THEN** assembly for that configuration is skipped

### Requirement: Global tournament fields qualified teams from every continent
Global assembly SHALL collect only completed qualifying outcomes for the requested competition, level and cycle. It SHALL reconcile automatic hosts, direct confederation places and intercontinental playoff winners, counting each country once. The field SHALL match the configured size before any draw. Invalid or incomplete allocations SHALL identify the edition, missing or conflicting routes and affected places. A corrected submission SHALL be safe to retry without generating duplicate tournaments.

#### Scenario: No continent has qualified teams
- **WHEN** no qualifying campaign has produced results for the requested cycle
- **THEN** no empty competition is assembled and an older completed edition contributes no entrants

#### Scenario: Qualified teams exceed the tournament capacity
- **WHEN** more distinct countries are supplied than the tournament permits
- **THEN** the conflicting allocations are reported and no input-order truncation occurs

#### Scenario: Underfilled global competition
- **WHEN** only 28 eligible countries are supplied to a 32-team edition
- **THEN** the draw identifies four missing places and creates no partial groups

#### Scenario: Host already counted
- **WHEN** a host also reaches a direct qualifying position
- **THEN** the published replacement rule fills that place with a distinct eligible team

### Requirement: Newly assembled tournaments start in the group stage
A tournament created by assembly SHALL begin in the group stage phase with its groups drawn for the given year.

#### Scenario: Assembly completes
- **WHEN** a tournament is successfully assembled for a competition and year
- **THEN** its phase is set to group stage and its groups are drawn before any fixtures are played

### Requirement: Daily fixtures are resolved per active tournament phase
The system SHALL determine each active tournament's fixtures scheduled for a given date according to whether the tournament is in the group stage or knockout phase, and SHALL produce no fixtures for tournaments in any other phase.

#### Scenario: Group stage tournament on a matchday
- **WHEN** an active tournament is in the group stage and has fixtures scheduled for the current date
- **THEN** those group fixtures are included in today's matches

#### Scenario: Knockout stage tournament on a matchday
- **WHEN** an active tournament is in the knockout phase and has fixtures scheduled for the current date
- **THEN** those knockout fixtures are included in today's matches

### Requirement: Knockout draws are resolved via penalty shootout, with a deterministic fallback
A level knockout after the prescribed playing periods SHALL advance only the country that wins a valid penalty shootout. The fallback for an invalid response SHALL be to retain the unresolved fixture for recovery, report the failure and resume the required decision without duplicating any match consequences.

#### Scenario: Shootout was played
- **WHEN** the away country wins the shootout
- **THEN** the away country advances and the kicks stay outside its football goal total

#### Scenario: Shootout scores are also tied
- **WHEN** a tied shootout is submitted as complete
- **THEN** no home win is assumed and the bracket waits for a decision

#### Scenario: No shootout was played on a level knockout fixture
- **WHEN** the result lacks the required shootout
- **THEN** the fixture is flagged for recovery and neither reputation nor randomness awards a winner

### Requirement: Match results are recorded against the originating tournament and phase
Recording a fixture result SHALL update only the specific tournament, phase, group or bracket, and fixture slot that the fixture was drawn from.

#### Scenario: Group stage result recorded
- **WHEN** a group-stage fixture result is submitted
- **THEN** it is written to that tournament's matching group and fixture slot

#### Scenario: Knockout result recorded
- **WHEN** a knockout fixture result is submitted, including any penalty-shootout winner
- **THEN** it is written to that tournament's matching knockout bracket and fixture slot

### Requirement: Tournament phase transitions are checked once per simulated pass
After matches for the day are simulated, the system SHALL check every active tournament for phase completion, advancing group-stage tournaments to knockout once groups conclude and progressing knockout tournaments round by round.

#### Scenario: Groups complete
- **WHEN** all group fixtures for a tournament in the group stage have been played
- **THEN** the tournament's completion is evaluated and it may progress out of the group stage

#### Scenario: Knockout round complete
- **WHEN** a tournament in the knockout phase has results for its current round
- **THEN** the knockout bracket is progressed toward the next round

### Requirement: The contemporary World Cup starts with 48 countries
The shipped 2026 format SHALL fill twelve four-team groups. Each group’s first two and the best eight thirds under published comparison rules SHALL enter a round of 32 using the edition’s group-to-bracket mapping. Historical 32-team editions SHALL retain eight groups and a round of 16.

#### Scenario: A full modern cycle
- **WHEN** all 48 places are settled and the group stage finishes
- **THEN** 144 team appearances produce 72 group matches and 32 distinct qualifiers, including eight thirds

#### Scenario: The hosts use their confederation's places
- **WHEN** the 2026 field is assembled
- **THEN** 46 direct places include the three automatic hosts within their confederation's allocation and two intercontinental playoff winners take the remaining places

#### Scenario: Subsequent cycle
- **WHEN** a country missed qualification after reaching the previous finals
- **THEN** it does not reappear via the old qualifying record
