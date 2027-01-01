# core/continent/national/world Specification

## Purpose
Owns the world-aware national-team pipeline: competition cycle calendars, qualifying-group scheduling, and the shared match-outcome path that updates player caps/goals/reputation, country Elo and country schedules for both continental qualifiers and global tournaments.

## Requirements

### Requirement: National-team competition cycles follow a modular calendar
Each national-team competition (World Cup, continental championship, etc.) SHALL determine whether a new qualifying cycle starts in a given year using its configured cycle length and offset, and SHALL derive the tournament year as two years after the qualifying start year.

#### Scenario: A competition configured with cycle_years=4 and cycle_offset=2 is checked in a qualifying year
- **WHEN** `(year + 2) % cycle_years == cycle_offset` holds for the given year
- **THEN** a new qualifying cycle starts that year for that competition

### Requirement: National-team match outcomes update world-wide player and country state
Every competitive international fixture SHALL apply one result for its edition and level across club borders. It SHALL reconcile both national schedules, level-specific caps and goals, appropriate reputation, ratings, exact playing stints including extra time, injury events, fatigue, recovery, readiness and development exposure. Shared physical effects SHALL follow the player back to his club while club competition statistics remain separate.

For continental and global competitions, the stored match result SHALL retain the ID, name and natural position of each temporary player on either team sheet, including unused substitutes. Each team sheet SHALL draw these details from its country's squad at the fixture's level.

#### Scenario: A player based on a different continent than his national team appears in a match
- **WHEN** a foreign-based international plays 120 minutes, suffers a knock and his result is delivered twice
- **THEN** both schedules record one result, he receives one cap, the correct goals and reputation, and his club sees one 120-minute load and the injury

#### Scenario: Generated players leave the national squad
- **WHEN** a later call-up replaces the senior or U21 squad after a match that used temporary players
- **THEN** both team sheets still identify the original starters and substitutes by ID, name and position, even in a copy of the result without replay positions
- **AND** generated players omitted from the match sheet or selected only at the other level are absent

### Requirement: Senior international reputation gain is weighted by country strength
A player's reputation gain from a senior international appearance SHALL scale with his country's reputation, bounded between 0.4x and 2.0x of the base gain, and SHALL scale further with goals scored (capped at 3 goals counted).

#### Scenario: A player from a very high-reputation country scores in a senior international
- **WHEN** a player from a country near the top of the reputation scale scores a goal in a senior match
- **THEN** his reputation gain is weighted toward the 2.0x multiplier ceiling rather than the 0.4x floor

### Requirement: U21 appearances never touch senior caps
An Under-21 national-team appearance SHALL increment only the player's U21 caps and goals; it SHALL NOT increment senior international appearances, senior goals, or fire the senior debut event.

#### Scenario: A player plays his first match for the U21 side
- **WHEN** a player who has never played for the senior side appears in a U21 fixture
- **THEN** his U21 apps increase, his senior international apps remain unchanged, and no senior debut event fires

### Requirement: A player's first senior cap fires a debut event once
The first senior international appearance for an previously uncapped player SHALL fire a durable national-team-debut happiness event.

#### Scenario: A previously uncapped player appears in a senior fixture
- **WHEN** a player with zero senior international apps plays in a senior international match
- **THEN** a national-team debut happiness event is recorded against him

### Requirement: National-team Elo updates after every match using the opponent's live rating
The two ratings SHALL use the same pre-match pair of live Elo ratings at the competing level. Senior and youth records SHALL be independent.

#### Scenario: Two countries play a fixture
- **WHEN** a senior game is completed
- **THEN** each side updates against the other’s rating at kickoff independent of processing order

#### Scenario: Youth upset
- **WHEN** a U21 underdog wins
- **THEN** only the corresponding youth ratings change

### Requirement: Knockout draws resolve without the away-goals rule; penalties decide unresolved ties
Level knockout fixtures SHALL follow their competition's extra-time and penalty policy without away goals. Missing or tied decisive scores SHALL trigger recovery before progression. No reputation or nominal home designation SHALL award a tie.

#### Scenario: A knockout fixture ends level and the engine recorded a shootout
- **WHEN** the shootout has a winner
- **THEN** that country advances

#### Scenario: Incomplete shootout
- **WHEN** the supplied kicks leave the score tied
- **THEN** the next round waits for a valid result

### Requirement: Tournament conclusion produces happiness events for every eligible squad member
The final result SHALL identify the edition’s actual winning and runner-up squads, issue their respective triumph and heartbreak outcomes once at the correct level, and preserve the result independently of later releases.

#### Scenario: A country wins a major tournament
- **WHEN** the squad is released after the final and another squad is subsequently called
- **THEN** the original winning squad retains the triumph, the opposing squad the defeat, and replacements receive neither

### Requirement: International friendlies are not simulated
International friendly fixtures SHALL remain scheduled but SHALL NOT be played through the match engine.

#### Scenario: A friendly fixture is due
- **WHEN** the simulator reaches the date of a scheduled international friendly
- **THEN** the fixture stays on the schedule but produces no simulated match result

### Requirement: National-team qualifying gives every round its own date
Every national-team qualifying group SHALL be scheduled so each round of its round-robin has its own date, and no national side (at a given team level) has two fixtures on one date.

Every qualifying date SHALL be a matchday of an international window. Each configured qualifying date names, by its month, the September, October, November or March window of the season it falls in. The configured dates that name the same window take that window's Thursday, Sunday and closing Tuesday, in their configured order. A configured qualifying date that names a month with no international window, and a window named by more than three configured dates, SHALL be rejected when the database is loaded.

When a group needs more rounds than the competition's configured qualifying dates, the calendar SHALL continue with the same windows in the following year(s). A round SHALL skip any date on which one of the group's sides already has a fixture in another campaign at the same team level. Rounds SHALL keep their order: a later round is never dated before an earlier one.

#### Scenario: The shipped qualifying calendar in 2027-28
- **WHEN** a qualifying campaign starting in 2027 uses the shipped configured dates (6 and 9 September, 11 and 14 October, 15 and 18 November, 22 and 25 March)
- **THEN** its dates are Thursday 2 and Sunday 5 September 2027, Thursday 7 and Sunday 10 October 2027, Thursday 11 and Sunday 14 November 2027, and Thursday 23 and Sunday 26 March 2028, all inside their windows and in that order

#### Scenario: A five-team group with eight configured dates
- **WHEN** a qualifying group of five sides is drawn against a calendar of eight configured dates
- **THEN** its ten rounds fall on ten different window matchdays: the eight derived from the configured dates, followed by the Thursday and Sunday of the next year's September window. No side plays twice on any date.

#### Scenario: A side already in another campaign
- **WHEN** a new qualifying campaign is drawn while one of its sides still has unplayed fixtures at the same team level in another campaign
- **THEN** none of the new group's rounds is dated on a day that side is already booked, and the new group's rounds take the next free window matchdays in order

#### Scenario: Senior and U21 campaigns on the same window
- **WHEN** a country's senior and U21 sides both have qualifiers in the same international window
- **THEN** their fixtures may share dates, because they are different sides

#### Scenario: A configured qualifying date in a month with no window
- **WHEN** the database configures a qualifying date in June for a national competition
- **THEN** loading the database fails with a message naming the competition and the month

### Requirement: Qualifying places are won on the field
Confederations SHALL reserve the edition’s host places and allocate the remaining places by published group positions, comparable results and playoff routes. An uneven group comparison SHALL apply the edition’s adjustment for unequal fixtures. The result SHALL be invariant to country and group storage order. A zone with insufficient automatic qualifiers SHALL resolve all reserved places through specified further qualifiers or reject its configuration.

#### Scenario: More group winners than places
- **WHEN** ten group winners contest five places through five published playoffs
- **THEN** only the five winners progress, even after the groups are reordered

#### Scenario: Insufficient automatic positions
- **WHEN** two groups are expected to fill four places and each yields only a single winner with no additional route
- **THEN** the configuration identifies the missing routes before drawing the groups

### Requirement: Finals use round-robin matchdays and correctly sized brackets
The finals schedule SHALL assign disjoint pairings to each round, give each side at most one fixture per day, meet the configured recovery interval across stages and respect existing bookings at that level. Unplaceable fixtures SHALL produce a scheduling error. The first knockout round SHALL be named from its entrants, with the correct dates and progression down to one final. A completed edition SHALL allow the next cycle to start.

#### Scenario: Three dates for four U21 countries
- **WHEN** A, B, C and D play on June 11, 14 and 17
- **THEN** each plays exactly once per date, faces each opponent once and has two clear days between matches

#### Scenario: Eight qualifiers
- **WHEN** four groups each send two teams
- **THEN** four quarter-finals, two semi-finals and one final yield one champion and a completed edition

#### Scenario: Inadequate dates
- **WHEN** the last two matches cannot fit the recovery interval
- **THEN** the edition reports the conflicting teams and dates without clamping both fixtures to the last day

### Requirement: International venues distinguish hosts from fixture order
The competition SHALL distinguish home, away, neutral and actual host or co-host venues. Home advantage SHALL depend on venue entitlement. Listing a team first at a neutral venue SHALL confer none.

#### Scenario: Neutral pair in reverse order
- **WHEN** two visiting countries exchange nominal home and away labels at the same finals venue
- **THEN** both have the same neutral venue modifiers as before

#### Scenario: Co-host at home
- **WHEN** one co-host plays at its own ground
- **THEN** only that actual home team receives the applicable home benefit
