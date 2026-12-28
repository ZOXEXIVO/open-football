# core/club/systems Specification

## Purpose

Defines how player-related club work is decomposed into named systems and
executed on declared cadences, so each responsibility can be run, ordered and
tested independently, the club tick reads as a declarative plan, and the
club's observable behaviour stays unchanged.

## Requirements

### Requirement: Player-related club work is owned by named systems

Every player-related tick responsibility SHALL be owned by a named system that
declares its cadence and exposes one run entry point. The club, team and player
ticks SHALL execute those systems through a schedule, not through a
hand-written call sequence in a single function.

#### Scenario: A new player responsibility is added

- **WHEN** a new player-related rule is introduced
- **THEN** it is added as a named system with a declared cadence and registered in the schedule, without editing the tick's call sequence

#### Scenario: A system is removed or disabled

- **WHEN** a system is removed from or disabled in the schedule
- **THEN** the remaining systems still run in their declared order and the tick reports which systems were skipped

### Requirement: The club tick entry point is a declarative composition

The club tick entry point SHALL be a short delegation to a tick orchestrator.
The orchestrator SHALL expose the tick as a small set of named steps, and the
schedule SHALL expose the due systems; neither SHALL contain loops over
players, candidate sorting or ranking, roster mutation, or cadence
conditionals; those responsibilities SHALL live in a system or a named
decision step.

#### Scenario: The entry point is a delegation

- **WHEN** `Club::simulate` is read
- **THEN** its body delegates to the tick orchestrator and contains no loop, sort, ranking or roster mutation

#### Scenario: A phase needs candidate ranking

- **WHEN** a tick phase must rank players for a job
- **THEN** it calls a named ranking or order method and the entry point and phase method stay free of inline sorting

#### Scenario: A tick step is added or removed

- **WHEN** a new club tick step is introduced or an old one is retired
- **THEN** the change is made in the schedule and the entry point still reads as the same short delegation

#### Scenario: Clutter returns to the entry point

- **WHEN** a loop, sort, ranking pass or direct roster mutation is added to the club tick entry point
- **THEN** the source-structure check fails before the change can be merged

### Requirement: A system's run reads as collect, decide, apply

Each system's run method SHALL be a short composition of named steps.
Collection, decision and application SHALL be separate steps; sorting, min/max
selection, retain/swap-removal and multi-field player mutation SHALL NOT be
written inline in run.

#### Scenario: A ranking key changes

- **WHEN** a system's candidate order must change
- **THEN** the change is made in its named ranking or order method and the run sequence stays unchanged

#### Scenario: A decision is tested

- **WHEN** a test calls a system's decision step on prepared facts
- **THEN** it can assert the resulting typed decisions without mutating a player, team or club

#### Scenario: Application is tested

- **WHEN** a test applies a decision set to unchanged state twice
- **THEN** the second application adds no duplicate status, listing, move or history entry

### Requirement: Systems run independently against a prepared context

A system SHALL run against an explicitly prepared tick context and its owning
state without requiring the rest of the tick to have run first. Its decisions
and state changes SHALL be observable to a caller that runs it alone.

#### Scenario: Rotation is tested without a full club tick

- **WHEN** a test prepares a club, a fixture day and a rotation context, then runs only the rotation system
- **THEN** it can assert the resulting assignments without running finance, the board or a match

#### Scenario: A per-player system is tested in isolation

- **WHEN** a test prepares one player and a tick context, then runs only the injury system
- **THEN** it can assert the injury outcome without running the other player systems

### Requirement: Cadence and order are declared by the schedule

Each system SHALL declare one cadence — daily, weekly, weekly-or-monthly,
monthly, season start or on demand — and the schedule SHALL gate its execution.
The schedule SHALL execute systems in a declared order and SHALL reject a plan
whose dependencies are missing or ordered after a dependent system before any
system runs.

#### Scenario: A monthly system on an ordinary day

- **WHEN** the tick date is not a month beginning
- **THEN** monthly-cadence systems are skipped and daily and weekly systems still run

#### Scenario: A missing dependency

- **WHEN** a schedule is built with a system whose declared dependency is absent
- **THEN** construction fails before the tick mutates any club, team or player state

#### Scenario: A declared order is respected

- **WHEN** two systems both run on the same day and one declares the other as a dependency
- **THEN** the dependency runs first and any requested trace records that order

### Requirement: Decision and application are separated at ownership boundaries

When a system reaches a decision about a player it does not own, it SHALL
express the decision as typed data. The owning system SHALL apply those
decisions in a declared order. Applying the same decision set twice to unchanged
state SHALL NOT duplicate the effect.

#### Scenario: Utilization decisions are applied once

- **WHEN** the utilization system returns listing and loan decisions for a player
- **THEN** the owning system applies the status and market entry once, and a second application on unchanged state adds no duplicate status, listing or history entry

#### Scenario: Rebalance decisions are applied once

- **WHEN** the rebalance system returns a permanent squad move
- **THEN** the destination roster, career history and transfer-list entry move exactly once and a repeated review on the same evidence produces no further move

### Requirement: The squad façade composes distinct squad systems

The club's player-squad work SHALL be exposed through a squad façade whose run
composes distinct rotation, rebalance, pathway, utilization, promotion, trim,
loan, goalkeeping, departure and stranded systems. No sub-process SHALL be
implemented inline in the façade.

#### Scenario: A squad sub-system runs alone

- **WHEN** a caller runs only the utilization system on a prepared club
- **THEN** it produces its decisions without invoking rebalance, pathway, rotation or the other squad systems

#### Scenario: The full squad tick runs the due systems

- **WHEN** the club reaches a week beginning and a month beginning
- **THEN** every due squad sub-system runs once in the declared order and the tick reports their outcomes separately

### Requirement: Rotation is a first-class system

Matchday side assignment and rotation policy SHALL be owned by a rotation
system. It SHALL cover goalkeeper allocation, outfield shortfall cover, release
of players short of football, first-team pins of players whose Force Match
Selection is set, and re-settlement after a fixture moves, and it SHALL be
runnable without playing a match. On a day the first team has a competitive
fixture, it SHALL place each fit player at the club with Force Match Selection
set with the first team, whatever side he is registered with and whatever
fixtures the club's other sides have that day, and that placement SHALL last
only for the fixture.

#### Scenario: A fixture moves onto the day

- **WHEN** a club side's fixture is moved onto a day already settled
- **THEN** the rotation system re-settles that day and returns or reassigns the affected players

#### Scenario: A thin first team releases nobody

- **WHEN** a first team with a fixture the next day cannot spare any of the players it would name
- **THEN** the rotation system assigns none of them to another side

#### Scenario: Rotation alone leaves the match untouched

- **WHEN** the rotation system runs in isolation
- **THEN** no match is played and only matchday assignments change

#### Scenario: A pinned U20 player on a double matchday

- **WHEN** the first team and the U20 side both have a fixture and a U20 player with Force Match Selection set is fit to play
- **THEN** the rotation system places him with the first team for that day and the U20 side sees him as assigned to another side

#### Scenario: The first team is idle

- **WHEN** only the U20 side has a fixture and a U20 player has Force Match Selection set
- **THEN** the rotation system makes no first-team pin for that day

### Requirement: The player pipeline is a schedule with options

The per-player daily and weekly pipeline SHALL be composed from independent
systems for workload, injury, condition, readiness, transfer shock, mind,
development, life, contract, mailbox, transfer desire and assurances. The
academy SHALL reuse the same schedule with natural development disabled.

#### Scenario: The academy schedules development separately

- **WHEN** the academy runs the player schedule for a prospect
- **THEN** injury, condition, contract, mailbox and the other due systems run without applying natural development in this pass
- **AND** the academy's weekly training pass applies the due development period once

#### Scenario: A first-team player develops

- **WHEN** the first team runs the same player schedule on a week beginning
- **THEN** the development system runs and the player's natural development is applied once

#### Scenario: One player system is disabled

- **WHEN** a caller disables the mailbox system for a run
- **THEN** the other player systems still produce their outcomes and the player's mailbox is left unchanged

### Requirement: Observable behaviour and public entry points are preserved

The refactor SHALL preserve the observable behaviour of the club, team and
player ticks for the same inputs. Existing public entry points and result types
SHALL keep their signatures and shapes so existing callers compile unchanged.

#### Scenario: Existing behaviour tests pass

- **WHEN** the existing club, team and player behaviour tests run after the refactor
- **THEN** they pass without changing their expected outcomes

#### Scenario: A caller is unchanged

- **WHEN** a country, league, web or test caller invokes the club, team or player tick
- **THEN** it compiles and receives the same result shape as before

#### Scenario: The same inputs produce the same result

- **WHEN** a fixed club and a fixed sequence of dates are simulated before and after the refactor
- **THEN** the resulting club state and reported outcomes are equivalent

### Requirement: System execution is observable

A traced schedule SHALL report the identity, cadence, execution order, elapsed time
and decision or state-change counts of each system that ran. Club, team and player
ticks that consume only the simulation result SHALL run the same due systems in
the same order without reading a clock for each system or allocating a report buffer.

#### Scenario: A weekly trace lists the due systems

- **WHEN** a week-beginning tick completes with tracing enabled
- **THEN** the trace lists the weekly systems in the order they ran and the daily systems that ran alongside them

#### Scenario: Tracing does not change the result

- **WHEN** the same tick is run with tracing enabled and disabled
- **THEN** the resulting club, team and player state is identical
- **AND** the untraced run returns the same simulation result with no system reports

### Requirement: Parallel team execution is preserved

A club with multiple teams SHALL still simulate its teams in parallel where
they do not share mutable state. Club-level systems that need cross-team state
SHALL run sequentially, and the schedule SHALL declare which systems are safe
to run in parallel.

#### Scenario: A multi-team club simulates every side

- **WHEN** a club with a first team, reserve side and youth sides runs its tick
- **THEN** every side is simulated and no parallel system mutates another side's roster

#### Scenario: A cross-team system runs after the parallel phase

- **WHEN** a squad system needs to move players between sides
- **THEN** it runs in the sequential phase after the parallel team simulation has completed
