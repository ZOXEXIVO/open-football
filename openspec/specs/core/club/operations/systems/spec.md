# core/club/operations/systems Specification

## Purpose

Defines how the club's non-player operations — board, academy, finance,
treasury, manager and ownership work, and the season reset — are owned by named
systems with declared cadence and order, so each can run, be tested and evolve
independently while the club's observable behaviour stays unchanged.

## Requirements

### Requirement: Non-player club work is owned by named systems

Every non-player club tick responsibility SHALL be owned by a named system that
declares its cadence and exposes one run entry point. The club tick SHALL
execute those systems through a schedule rather than a call sequence inside a
single adapter.

#### Scenario: A new board or academy responsibility is added

- **WHEN** a new non-player club rule is introduced
- **THEN** it is added as a named system with a declared cadence and registered in the schedule, without editing the tick's call sequence

#### Scenario: An operations system is removed or disabled

- **WHEN** an operations system is removed from or disabled in the schedule
- **THEN** the remaining systems still run in their declared order and any trace lists only those that ran

### Requirement: The board's day is a schedule of named systems

The board's tick SHALL be composed from distinct systems for reading income,
bootstrapping personality, electing directors, the season-start review, the
monthly review and takeover watch, and signalling a manager search. No one of
these responsibilities SHALL be implemented inline in a single board tick.

#### Scenario: A monthly review runs without a season start

- **WHEN** the tick date is a month beginning but not a season start
- **THEN** the monthly review and takeover-watch system runs and the season-start system is skipped

#### Scenario: The board systems run in declared order

- **WHEN** a season-start board tick runs
- **THEN** the income read precedes the season-start review and the review precedes the manager-search signal

### Requirement: The academy's day is a schedule of named systems

The academy's tick SHALL be composed from distinct systems for the per-prospect
player pass, pathway review, academy training, intake, minimum-player top-up,
and club-side promotion and release. The per-prospect pass SHALL reuse the
shared player schedule with natural development disabled for that pass. The
weekly academy training system SHALL apply the due development period before
recording the prospect's training work.

#### Scenario: An intake morning

- **WHEN** the tick date is the academy's intake day
- **THEN** the intake system produces and registers the new prospects and reports the intake count and golden flag

#### Scenario: An ordinary academy day

- **WHEN** the tick date is not an intake day or a month beginning
- **THEN** intake and pathway review are skipped while the prospect player pass and academy training follow their own cadences

### Requirement: The club's money is a schedule of named systems

The club's finance and treasury work SHALL be composed from distinct systems for
opening the month, expiring and renewing sponsorships, billing wages and
revenue, charging monthly costs, servicing debt, deploying surplus cash,
settling lump-sum bonuses, and selling for wage relief.

#### Scenario: An ordinary day in the middle of a month

- **WHEN** the tick date is not a month beginning
- **THEN** the monthly ledger, revenue, cost and debt systems are skipped and the club's balance is unchanged by them

#### Scenario: A month begins in distress

- **WHEN** the tick date is a month beginning and the club is in distress
- **THEN** the debt and wage-relief systems run after the monthly ledger and the resulting obligations follow the existing escalation ladder

### Requirement: Manager and ownership operations are named systems

Coach-state refresh, the manager review window, the weekly dressing-room mind,
the monthly operation audit, ownership refresh and the season-start reset SHALL
each be their own system with a declared cadence.

#### Scenario: A weekly mind pass

- **WHEN** the tick date is a week beginning
- **THEN** the weekly mind system updates impressions and runs the manager's situated think exactly once

#### Scenario: A season reset

- **WHEN** the tick date is a season start
- **THEN** the season reset system resets the season guards, recomputes budgets and resets the players for pre-season exactly once

### Requirement: Board, academy and team work still runs in parallel

The club SHALL keep a parallel group system that runs the team simulation, the
board schedule and the academy schedule as one parallel unit where they do not
share mutable state. The shared schedule SHALL remain sequential; the group
composes its sub-schedules internally.

#### Scenario: A multi-team club simulates every side

- **WHEN** a club with a first team, reserve side and youth sides runs its tick
- **THEN** every side is simulated and no parallel sub-schedule mutates another side's roster

#### Scenario: A cross-team operation runs after the parallel phase

- **WHEN** a club-level system needs to move players between sides after the parallel group
- **THEN** it runs in the sequential phase in its declared order

### Requirement: An operations system runs in isolation

A non-player system SHALL run against an explicitly prepared tick context and
its owning state without requiring the rest of the tick to have run first. Its
decisions and state changes SHALL be observable to a caller that runs it alone.

#### Scenario: The board review is tested without a club tick

- **WHEN** a test prepares a board and a board context, then runs only the monthly review system
- **THEN** it can assert the resulting confidence, mood and decisions without running finance, the academy or a match

#### Scenario: The treasury month is tested alone

- **WHEN** a test prepares a club balance and a month-beginning context, then runs only the monthly ledger system
- **THEN** it can assert the month history and distress classification without running the board or the academy

### Requirement: Cadence and order are declared by the schedule

Each operations system SHALL declare one cadence — daily, weekly,
weekly-or-monthly, monthly, season start or on demand — and the schedule SHALL
gate its execution. The schedule SHALL reject a plan whose dependencies are
missing or ordered after a dependent system before any system runs.

#### Scenario: A monthly system on an ordinary day

- **WHEN** the tick date is not a month beginning
- **THEN** monthly-cadence systems are skipped and daily and weekly systems still run

#### Scenario: A missing dependency

- **WHEN** a schedule is built with an operations system whose declared dependency is absent
- **THEN** construction fails before the tick mutates any club state

### Requirement: The tick entry point stays a declarative composition

The club tick entry point SHALL remain a short delegation to a tick orchestrator
that runs a schedule. Neither the entry point nor the orchestrator SHALL contain
loops over players, candidate sorting or ranking, roster mutation, or cadence
conditionals; those SHALL live in an operations system or a named decision step.

#### Scenario: The entry point is a delegation

- **WHEN** the club tick entry point is read
- **THEN** its body delegates to the orchestrator and contains no loop, sort, ranking or roster mutation

#### Scenario: Clutter returns to the entry point

- **WHEN** a loop, sort, ranking pass or direct roster mutation is added to the club tick entry point
- **THEN** the source-structure check fails before the change can be merged

### Requirement: Observable behaviour and public entry points are preserved

The refactor SHALL preserve the observable behaviour of the club tick for the
same inputs. Public entry points and result types SHALL keep their signatures
and shapes so country, league, web, database and test callers compile unchanged.

#### Scenario: Existing behaviour tests pass

- **WHEN** the existing club, board, academy, finance and treasury behaviour tests run after the refactor
- **THEN** they pass without changing their expected outcomes

#### Scenario: The same inputs produce the same result

- **WHEN** a fixed club and a fixed sequence of dates are simulated before and after the refactor
- **THEN** the resulting club state and reported outcomes are equivalent

### Requirement: Operations system execution is observable

When tracing is enabled, the schedule SHALL report the identity, cadence,
execution order, elapsed time and decision or state-change counts of the
operations systems that ran. Board, academy and finance schedules SHALL omit
per-system timing and reports in an ordinary simulation and collect them when
simulation profiling is enabled. Tracing SHALL NOT affect simulation outcomes.

#### Scenario: A season-start trace lists the due systems

- **WHEN** a season-start tick completes with tracing enabled
- **THEN** the trace lists the season-start systems in the order they ran alongside the daily ones

#### Scenario: Tracing does not change the result

- **WHEN** the same tick is run with tracing enabled and disabled
- **THEN** the resulting club state is identical
- **AND** a system that is due still applies its decisions even when no report is collected
