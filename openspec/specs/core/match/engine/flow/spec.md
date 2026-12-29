# core/match/engine/flow Specification

## Purpose
Owns the match clock and the produced match result — the scoreline, its derived outcome, highlights, and each player's end-of-involvement physical snapshot.

## Requirements

### Requirement: Match clock and stoppage time
The match clock SHALL advance in fixed increments for the duration of each timed period, and SHALL accumulate additional (stoppage) time within a period up to a bounded cap rather than extending a period indefinitely. The stoppage added to a period SHALL be derived from the dead-ball time actually measured in that period — restarts awaited, goal celebrations, substitutions, injury treatment and deliberate delay — passed through the referee's profile, rather than from fixed per-event constants, so that a period with more stoppages ends later and a period with none ends on time.

#### Scenario: Stoppage accumulates during a period
- **WHEN** the engine measures dead-ball time during the first or second half or an extra-time period
- **THEN** that period's effective end time is extended by the referee's allowance for that dead time, up to the period's stoppage cap

#### Scenario: Stoppage not recorded outside a timed period
- **WHEN** dead-ball time is measured while the match is in an interval, a shootout, or has ended
- **THEN** it has no effect on any period's length

#### Scenario: Busier period gets more stoppage
- **WHEN** two otherwise-identical periods differ only in that one contains two substitutions and an injury treatment
- **THEN** the busier period's stoppage time is strictly greater than the other's

### Requirement: The conceding side regroups for kick-off
During the goal stoppage, the engine SHALL give each outfielder regrouping for the conceding side an individual pause and walking pace. These players SHALL head directly for their assigned kick-off positions. The goalkeeper SHALL have time to recover, and the player collecting the ball SHALL follow the retrieval sequence. The engine SHALL preserve the scheduled restart and the sequence of random draws used for play.

#### Scenario: Defenders are running when the goal goes in
- **WHEN** several defenders are chasing the ball toward their goal and a teammate will retrieve it
- **THEN** they slow down along their existing paths, stopping at the goal line if necessary
- **AND** they pause, set off at different times and build up to their respective walking speeds over the first stride

#### Scenario: A player is already in position
- **WHEN** a player assigned to regroup is stationary at his kick-off position when his side concedes
- **THEN** he stays there throughout the stoppage

#### Scenario: A player has a long way back
- **WHEN** an outfielder still has ground to cover after the initial walk
- **THEN** he builds into a jog toward the same position and slows as he arrives
- **AND** he can make this transition while the scoring side is still celebrating

#### Scenario: The goalkeeper and the player retrieving the ball
- **WHEN** the goalkeeper has just been beaten and an outfielder is fetching the ball
- **THEN** the keeper stays at the site of the save attempt to recover while the outfielder goes to the net
- **AND** the rest of the side can return to their positions independently of the collection

#### Scenario: The same goal is simulated again
- **WHEN** the same players concede at the same match time under the same conditions
- **THEN** the pauses and paces repeat, the next random draw for play is unchanged and kick-off remains scheduled for the same time

### Requirement: Match result recording
The result SHALL preserve the goals and their details for this match, each team's total after any extra time, the outcome of this fixture and any separate shootout tally. A single-match decider SHALL use the shootout winner when level. For a two-leg tie the result SHALL distinguish the score on the night, the aggregate and the team advancing. Each kick and its outcome SHALL belong to the team that took it regardless of home order or kicking order.

#### Scenario: Regulation score decides the outcome
- **WHEN** a match ends with the two teams' goal tallies unequal after any extra time
- **THEN** the recorded outcome favors the team with the higher tally, regardless of any shootout data present

#### Scenario: Shootout breaks a level tie
- **WHEN** a single-match decider's regulation-plus-extra-time score is level and a penalty shootout took place
- **THEN** the recorded outcome favors whichever side won the shootout, and a level shootout is never itself recorded as the deciding state

#### Scenario: The winner on the night goes out
- **WHEN** A won at home 1–0 and B wins the return match 1–0 after any required extra time, then A wins the kicks 5–4
- **THEN** the result records the return win for B, 1–1 on aggregate, five shootout goals for A and qualification for A

### Requirement: Player physical snapshot at match exit
Every participant's minutes, performance and physical load SHALL cover entry until substitution, permanent injury departure, dismissal or final whistle, whichever ends participation first. The exit snapshot SHALL be retained at full time. The event record SHALL preserve each caution and dismissal with its player, time and cause once, including cards for players who subsequently leave. A dismissal SHALL consume no substitution.

#### Scenario: Substituted player's stats freeze at the substitution
- **WHEN** a player is replaced before full time
- **THEN** that player's recorded minutes played and physical snapshot reflect the moment of substitution

#### Scenario: An early sending-off
- **WHEN** a starter is shown a direct red after 15 elapsed minutes
- **THEN** his line records 15 minutes, one dismissal and his condition at departure, even if the match goes to extra time

#### Scenario: A substitute receives a second caution
- **WHEN** a substitute enters after 60 elapsed minutes and receives his second yellow after 75
- **THEN** his line has 15 minutes, both cautions and one dismissal caused by the second caution
- **AND** the team uses only the original substitution and no further action is credited to him

### Requirement: The match result carries the standard of football
Every completed match SHALL record, in its result, the standard of football the match read from both sides at kickoff.
The value SHALL be the same one the match used for the whole of its play. A result produced by a remote match worker
SHALL carry the same value as a result produced locally for the same fixture, squads and seed.

#### Scenario: A completed match reports its standard
- **WHEN** a competitive match completes
- **THEN** its result includes the standard of football read at kickoff

#### Scenario: Local and remote results agree
- **WHEN** the same fixture, squads and seed are played once locally and once on a remote match worker
- **THEN** both results report the same standard of football

### Requirement: The match result records missed penalties
Every completed match SHALL record, in its result, each in-play penalty that was not scored and who took it. This sits
beside the record of which keeper saved each penalty. A result produced by a remote match worker SHALL carry the same
record as a result produced locally for the same fixture, squads and seed.

For a shootout the result SHALL record each attempt separately with its taker, team, opposing keeper, order and outcome. A save, a kick wide or over, and a miss off the frame SHALL remain distinguishable. Only a keeper stop SHALL credit a save. Missing evidence in older records SHALL remain unknown.

#### Scenario: A missed penalty is recorded against its taker
- **WHEN** a player's in-play penalty is saved or goes wide during a match
- **THEN** the match result records that he missed a penalty

#### Scenario: A scored penalty is not a miss
- **WHEN** a player scores an in-play penalty
- **THEN** the match result records no missed penalty for him

#### Scenario: Local and remote results agree on misses
- **WHEN** the same fixture, squads and seed are played once locally and once on a remote match worker
- **THEN** both results record the same missed penalties

#### Scenario: Three unsuccessful kicks yield one save
- **WHEN** kicks against one keeper are saved, hit the post and go wide respectively
- **THEN** three takers have failed to score and the keeper receives exactly one save

### Requirement: Fixture-derived environment and referee
Every match SHALL be played in an environment (weather, pitch condition, crowd intensity, home advantage, importance, derby intensity) derived from its fixture — date, venue, competition and the two clubs — and officiated by a referee profile that varies between matches, with the draw seeded so that the same fixture and seed always produce the same environment and referee. A friendly SHALL receive a lower importance and crowd than a competitive fixture at the same venue.

#### Scenario: Two fixtures differ in environment
- **WHEN** two matches at different venues on different dates are simulated
- **THEN** their environments and referee profiles are not required to be identical, and over a season each weather and pitch value occurs with non-zero frequency

#### Scenario: Same fixture and seed reproduce the environment
- **WHEN** the same fixture is simulated twice with the same seed
- **THEN** both runs use the same environment and referee profile

### Requirement: Environment modifiers have live consumers
Every modifier the environment declares (first touch, pass and cross accuracy, ball roll and pass speed, fatigue rate, injury risk, keeper handling, card rate) SHALL be consumed by at least one live decision or physics step, so that no declared modifier is inert in a real match.

#### Scenario: Wet pitch slows the ball and heavy legs tire faster
- **WHEN** a match is played in heavy rain on a muddy pitch
- **THEN** ground passes travel shorter, first touches fail more often and players lose condition faster than in the same match played in clear weather on a normal pitch

### Requirement: The match result records how each side was managed
Every completed match SHALL record, for each side:
- the plan it started with;
- each change to its plan, with the minute and the moment that prompted it;
- the minute of its own first change of formation;
- its half-time talk.

#### Scenario: A managed match is recorded
- **WHEN** a side changes formation in the 58th minute after conceding, and its opponent never changes
- **THEN** the result records the change for that side alone, with the 58th minute and the goal as its moment, and records no change for the opponent

#### Scenario: Each side's change minute is its own
- **WHEN** both sides change formation, one in the 46th minute and one in the 71st
- **THEN** each side's record carries its own minute

### Requirement: A remote match is managed by the same coach
Everything that decides how a side is managed SHALL reach a match played on a remote worker as it reaches a local one: the coach's temperament and preferred football, the side's familiarity with its formation, and each player's familiarity with the role and buy-in to the coach. The same fixture, squads and seed SHALL produce the same plans, the same plan changes and the same half-time talks whether played locally or remotely.

#### Scenario: Local and remote agree
- **WHEN** the same fixture, squads and seed are played once locally and once on a remote match worker
- **THEN** both results record the same plans, plan changes and half-time talks for both sides

#### Scenario: An old worker is not used
- **WHEN** a remote worker speaks an earlier protocol that cannot carry the coach
- **THEN** it is not given matches, and the matches are played elsewhere

### Requirement: A position recording identifies the goalkeeper's movement and contacts

For each active keeper, position recordings SHALL preserve facing, movement intent, the timing and direction of a committed action, the actual contact or miss, hand possession, release, landing and recovery. The timing SHALL distinguish actions that fall between ordinary position samples. The recorded facts SHALL match the simulated action and use the same match clock as the ball and player tracks. Capture SHALL be independent of optional event logging.

#### Scenario: A catch occurs between two position samples
- **WHEN** a keeper catches a cross between consecutive position samples and lands holding it
- **THEN** the recording identifies the keeper, the takeoff, the contact time and location, the start of hand control and the landing in their original order
- **AND** a later release retains its own time and kind even with event logging disabled

#### Scenario: A similar movement has a different result
- **WHEN** two attempts with similar flight paths end in a punch and a miss
- **THEN** the recording distinguishes the committed attempts and identifies contact only for the punch

#### Scenario: An outfielder replaces a sent-off keeper
- **WHEN** the player assigned to goal changes during a match
- **THEN** subsequent keeper motion belongs to the new keeper from the time he takes over, with no inherited action or hold

#### Scenario: Recording is switched off
- **WHEN** the same seeded match is run with position recording disabled, clipped and full
- **THEN** keeper movements, contacts, scores and player statistics agree across runs
- **AND** with positions disabled no keeper motion track is produced

### Requirement: Match execution preserves football context and outcomes
A worker SHALL receive the same edition rules, team identities, prior leg score, coaching instructions, partnership evidence and set-piece designations as a local match. With the same engine, inputs and seed, local play, remote play and local retry SHALL agree on decisions, events, stints, outcomes and qualification. An incompatible worker SHALL be bypassed.

#### Scenario: A return leg crosses the worker boundary
- **WHEN** a seeded return leg with a dismissed starter, an interval substitution and a shootout runs locally and through a worker round trip
- **THEN** both runs agree on the active roles, replacement takers, cards, minutes, kick order, results and advancing team
