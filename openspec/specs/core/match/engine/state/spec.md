# core/match/engine/state Specification

## Purpose
Owns the match's period state machine — the ordered progression from kickoff through full time, extra time and a penalty shootout when required.

## Requirements

### Requirement: Match lifecycle progression
The match SHALL proceed from its initial state through the first half, half time and second half in that order. The competition's edition, round, leg and deciding rules SHALL determine the remaining periods. A first leg SHALL finish after normal time. A deciding leg SHALL use the first-leg goals and current goals by team identity across venue changes. Only a tie still level under its rules SHALL proceed to the prescribed decider. When required, extra time SHALL have two periods and an interval. A shootout SHALL follow only when required to decide a remaining tie. The match SHALL then end.

A toss and the winning side's decision SHALL determine the opening kick and ends for normal time and again for extra time. Within each pair of periods the teams SHALL change ends at the interval and the other team SHALL kick off the second period. An awarded penalty SHALL be resolved before a timed period ends.

#### Scenario: Normal-time fixture with a winner
- **WHEN** a league match completes its second half with the scores not level
- **THEN** the match transitions directly to its end state without extra time or a shootout

#### Scenario: Knockout fixture level after normal time
- **WHEN** a single-match knockout requiring extra time ends normal time level
- **THEN** the match proceeds into two extra-time periods separated by an interval, with a change of ends at that interval, and, if still level afterward, into a penalty shootout to determine the outcome

#### Scenario: Penalty awarded as time expires
- **WHEN** a penalty is awarded and the period's clock, including stoppage time, reaches its end before the kick is taken
- **THEN** the period continues until the penalty kick is resolved and ends immediately afterwards

#### Scenario: A drawn first leg
- **WHEN** a two-leg tie begins with a 1–1 draw
- **THEN** the first leg finishes at 1–1 without extra time or kicks

#### Scenario: A draw on the return night
- **WHEN** A beat B 2–0 at home and the return match at B ends normal time 1–1
- **THEN** A advances 3–1 on aggregate after normal time

#### Scenario: A non-draw on the return night needs a decider
- **WHEN** A won the first leg 1–0 and B leads the return 1–0 after normal time
- **THEN** a competition requiring extra time plays both periods, and a competition requiring immediate penalties proceeds straight to the shootout
- **AND** under the extra-time rule a lone goal by A in those periods settles the tie for A without kicks
