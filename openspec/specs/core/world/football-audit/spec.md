# core/world/football-audit Specification

## Purpose

Provide a repeatable assessment of whether football outcomes and their consequences remain coherent across competitions, player careers and multiple seasons.

## Requirements

### Requirement: Cross-season checks reproduce football outcomes
An opt-in audit SHALL exercise at least two independent seeds for ten consecutive seasons each and observe at least two complete senior global qualification-to-final cycles per seed, extending a run if required. Each report SHALL identify the build, data and rules versions, seed, simulation mode, dates, completed competitions and any failed invariant with the responsible participants and earliest offending event. Rerunning the same inputs SHALL reproduce the sporting checks. Observation SHALL leave sporting decisions unchanged.

#### Scenario: Two editions
- **WHEN** a later World Cup follows the first in the same world
- **THEN** the report verifies each entrant against that cycle’s routes, one champion per completed tournament, complete releases and absence of duplicate historical rewards

#### Scenario: An impossible calendar
- **WHEN** a U21 team is scheduled twice on one day
- **THEN** the check fails with the date, team, fixtures, edition and seed even if all final tables have a champion

#### Scenario: A missing final
- **WHEN** a due competition stops after the round of 16
- **THEN** the expected editions list reports the incomplete competition and last stage even if it is absent from the completion history

### Requirement: Reports distinguish football invariants from distributions
Each run SHALL test fixture and registration legality, participant uniqueness, valid suspensions, actual playing time, progression and club exchanges, awards, qualification, fiscal reconciliation and retained histories. It SHALL separately report sample counts and distributions by season and relevant league, role or cohort for development, academy progression, injuries, availability, retirement, promises, manager turnover, recruitment, loan outcomes, transfer activity, population, supporter pressure and competitive balance. Only explicit rules and declared acceptance checks SHALL determine failures. The report SHALL retain outliers and uncertainty.

#### Scenario: Unequal seasons
- **WHEN** one league plays 22 games and another 46
- **THEN** the report provides eligible opportunities, involvement shares and raw counts so load and retirement comparisons are interpretable

#### Scenario: A changed distribution
- **WHEN** a small league has unusually high draw frequency but no failed invariant or declared threshold
- **THEN** the report shows the deviation with its sample size and no intervention changes the simulated results
