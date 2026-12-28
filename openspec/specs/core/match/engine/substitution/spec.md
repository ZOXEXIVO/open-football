# core/match/engine/substitution Specification

## Purpose
Owns when and how a team makes a substitution — the pressure that drives the decision, the bounded windows and change limits, and resolving an injured player at the next medical check.

## Requirements

### Requirement: Substitution timing (bench pressure)
The likelihood that a team makes a substitution at a given moment SHALL be driven by a continuous combination of factors — time remaining, goal difference (chasing a deficit or protecting a lead), the fitness of the most fatigued starters, any acute trouble (a card, a costly error, a collapsing individual performance), and the responsible coach's own tendencies — rather than by fixed substitution windows tied to specific match minutes.

#### Scenario: Trailing team substitutes earlier than a level team
- **WHEN** two otherwise-identical matches differ only in that one team is behind on the scoreline in the second half
- **THEN** the trailing team's first substitution becomes available earlier in the match than the level team's

#### Scenario: Half-time substitutions are effectively free
- **WHEN** a team wants to make a change at half time
- **THEN** that change requires less accumulated pressure to occur than the same change would during open play

### Requirement: Substitution windows and change limits
The applicable competition rules SHALL determine the total changes and opportunities allowed to each side. All changes by a side during the same stoppage SHALL consume one opportunity where applicable, regardless of how many decisions were made during that stoppage. Both sides SHALL account independently. At half time, between normal time and extra time, and at the extra-time interval, a change SHALL count toward the player limit and use no opportunity. The change SHALL take effect before the next kickoff. Any unused allowance SHALL carry into extra time, with an additional change and opportunity only where permitted.

#### Scenario: Multiple changes bundled into one stoppage
- **WHEN** a team brings on more than one substitute during the same dead-ball stoppage in a timed period
- **THEN** only one substitution window is counted as spent

#### Scenario: Extra time grants a usable extra change
- **WHEN** a team has used all its stoppages and changes in normal time and the match goes to extra time under rules permitting an additional change and opportunity
- **THEN** the team can still make one further change in extra time

#### Scenario: The interval closes before play starts
- **WHEN** a manager makes a change during any of the three intervals and a separate one at the first stoppage after the restart
- **THEN** the incoming player starts the next period, the second change uses an opportunity and both count against the player limit
- **AND** enabling or disabling substitution replay leaves the change times and players unchanged

#### Scenario: No extra allowance
- **WHEN** a side has used all its changes and the competition grants no extra change in extra time
- **THEN** it cannot introduce another substitute even during a free interval

### Requirement: Injury substitution resolution
An injured player SHALL be resolved by the severity decided in the match: a serious injury SHALL be substituted at the next dead ball when the team has a change available and otherwise SHALL leave the pitch, leaving the team short-handed; a hurt player SHALL be substituted when the bench pressure and the player's diminished state warrant it and otherwise SHALL continue diminished; a knock SHALL not force a change. Exhaustion (condition below the critical threshold without an injury) SHALL be recorded as a fatigue change, not an injury. A half-time or interval rest SHALL NOT clear an injury. A player who has been sent off SHALL never be selected for a forced change.

#### Scenario: Injured player with a substitute available
- **WHEN** a player sustains a serious injury and their team still has a change available at the next dead ball
- **THEN** the team replaces the injured player with a substitute, recorded with an injury reason

#### Scenario: Injured player with no substitutes remaining
- **WHEN** a player sustains a serious injury and their team has no changes left
- **THEN** the player leaves the pitch and the team finishes with one fewer player, while a hurt player in the same situation returns to play diminished once treatment is complete

#### Scenario: Hurt player continues diminished
- **WHEN** a player sustains a hurt-severity injury and the bench pressure does not warrant a change
- **THEN** the player returns to play in their role with reduced effective ability for the remainder of the match

#### Scenario: Exhausted player is not an injury
- **WHEN** an uninjured player's condition falls below the critical threshold and they are replaced
- **THEN** the change is recorded with a fatigue reason and no injury is recorded for the player after the match

### Requirement: The bench reads the coach's match
What the bench is asked for (attackers, defenders, a midfielder or fresh legs) SHALL come from two things: the coach's commitment reading, and the coach's read of the run of play that the side on the pitch is playing to. The bench SHALL see the real score from the same moment the pitch does. The bench's timing SHALL stay within its calibration:
- about four and a half changes a team;
- a first change around the hour, with half-time a minority of first changes;
- no player taken off at the tick the player came on, and no discretionary change of a player who has played under 15 minutes.

#### Scenario: A side chasing the match brings on attackers
- **WHEN** a side's commitment reading is chasing the match and it makes a discretionary change
- **THEN** the bench is asked for an attacking player

#### Scenario: The bench sees the score with the pitch
- **WHEN** a side goes two goals behind in the 20th minute
- **THEN** its bench reads the deficit from that moment, as its players on the pitch do

#### Scenario: The bench keeps its rhythm
- **WHEN** 400 equal-strength matches are played with benches
- **THEN** each team makes 4.0 to 5.0 changes on average, and the first change comes on average between the 55th and the 66th minute
- **AND** no player is taken off at the tick the player came on, and no discretionary change takes off a player who has played under 15 minutes

### Requirement: The coach can give a prospect a meaningful stint as the match changes

When a legal change is available, the coach SHALL reassess the job to be done from the current score, time remaining, stakes of the tie, run of play that the coach has seen, medical needs, and the players still available. The comparison SHALL use pre-match role evidence, the football the plan owes, and the coach's trust, youth coaching and risk tolerance. A manageable late spell SHALL raise the chance to introduce a credible prospect. A demanding situation SHALL favour a substitute who has demonstrated the specific job it needs, including a young player. Protecting a tired youngster, forced changes, keeper cover, existing change limits and the cost of spending the last window SHALL retain their place in the decision.

Only football actually played SHALL feed the next assessment. A fixed age bonus, a fixed substitution minute or a minimum lead SHALL NOT decide every case.

The incoming-player comparison, emergency goalkeeper choice and injury replacements SHALL be independent of hidden abilities and raw skill ratings for fixed observations, availability and decision state. A locally played fixture, a delegated fixture and a locally retried fixture SHALL carry the same coach's player assessments and match intentions.

#### Scenario: An opportunity late in a settled match

- **WHEN** a team controls a two-goal lead late on, a fit prospect has shown he can do the tiring starter's job, and there is a legal change available
- **THEN** a coach who trusts the prospect can send him on, including after the 85th minute, and the record credits his actual time and actions

#### Scenario: The lead disappears before the change

- **WHEN** a manager intended to give a novice minutes but the opponents equalise before the change is committed and an experienced substitute better fits the new need
- **THEN** the coach can revise the discretionary decision and leave the novice on the bench

#### Scenario: A young attacker can help win a tight match

- **WHEN** a tied match needs penetration on the right, the young substitute has shown it repeatedly, and the available senior covers a different duty
- **THEN** the coach can choose the young attacker to win the game even though there is no lead to protect

#### Scenario: Medical necessity uses the last change

- **WHEN** there is one legal change left and a seriously injured keeper can be replaced by the reserve keeper
- **THEN** that replacement takes priority and the prospect's planned appearance earns no minutes

#### Scenario: The same manager on a remote match worker

- **WHEN** a seeded fixture with a named coach and a planned late appearance is evaluated locally and through the worker's squad round trip with identical evidence and match state
- **THEN** the coach chooses the same incoming player, outgoing player and timing, including if the coordinator replays the original fixture locally after a worker failure
