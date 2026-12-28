# core/club/team/tactics Specification

## Purpose
Owns the system a club's side plays: which formation its head coach chooses, the moments at which the coach chooses it again, and the formation a match is played in.

## Requirements

### Requirement: The coach chooses the system on taking charge and when the squad changes
A side's formation SHALL be chosen by its head coach from two things: the coach's preferences, and the players fit to play. It SHALL be chosen when the world is created, when a new head coach takes charge, and when a transfer window closes. It SHALL NOT change at any other time.

#### Scenario: A new coach brings a system
- **WHEN** a new head coach takes charge of a side
- **THEN** the side's formation is chosen again from the new coach's preferences and the players fit to play

#### Scenario: A rebuilt squad
- **WHEN** a transfer window closes after a side has signed and sold players
- **THEN** the side's formation is chosen again from the squad as it now stands

#### Scenario: Nothing changes between those moments
- **WHEN** no new coach takes charge and no window closes between two matches
- **THEN** the side starts both matches in the same formation

### Requirement: A match is played in the side's own system
In every competitive match a side SHALL start in its own formation. It SHALL answer the opponent through its game plan. It SHALL NOT swap to a shape keyed on the opponent's formation. No single coaching attribute threshold SHALL switch the answer to the opponent on or off.

#### Scenario: The opponent's shape does not pick ours
- **WHEN** a side whose formation is 4-4-2 plays an opponent in 4-3-3
- **THEN** it starts the match in 4-4-2

#### Scenario: No threshold
- **WHEN** two coaches whose tactical knowledge is 13 and 14 manage the same side against the same opponent
- **THEN** both start in the side's own formation, and how far each plan answers the opponent differs only by the continuous difference between the two coaches

### Requirement: The side takes set pieces according to its match plan
The coach SHALL name first choices and deputies for penalties, free kicks by range and corners from each side, along with a shootout order and attacking and defensive routines. The plan SHALL use football evidence available to the coach including preferred foot, delivery, finishing, confidence and rehearsals. Designations SHALL follow player identities across changes of ends. At each restart the team SHALL use the planned eligible taker or next eligible deputy. When none remains, the coach SHALL choose from eligible participants using the same evidence. The match SHALL reflect the chosen routine in player assignments and ball delivery.

#### Scenario: Opposite feet for inswinging corners
- **WHEN** the plan assigns a right-footed taker on the attacking left and a left-footed taker on the attacking right
- **THEN** each takes the assigned side's inswinging corners before and after the change of ends

#### Scenario: The squad rehearses a short corner
- **WHEN** the coach selects its practised short routine and the receiver is available
- **THEN** a team-mate offers the planned short outlet, the taker considers that delivery and defenders follow their selected marking duties

#### Scenario: Different free-kick assignments
- **WHEN** the coach names separate specialists for a shot in range and a long delivery
- **THEN** each takes the corresponding restart while available and the selected runners prepare for the delivery

#### Scenario: A specialist leaves
- **WHEN** the first penalty taker has been substituted and the first deputy dismissed
- **THEN** the next available nominee takes the penalty and the shootout order retains only eligible players, filling any gaps from the remaining participants

#### Scenario: Confidence can change a close choice
- **WHEN** two equally practised and equally capable candidates differ in current confidence
- **THEN** the more confident player has an advantage when the coach sets the order, without guaranteeing conversion
