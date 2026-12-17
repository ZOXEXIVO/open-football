# core/club/player/development-census Specification

## Purpose
Defines the development census: a harness that follows every player of a stubbed world for several seasons and
reports how ability and attributes move by position, age, football played and place, beside the shipped database, so
that the balance of player development can be read from a whole world and compared between two builds.

## Requirements

### Requirement: The census follows every player of a stubbed world

The census SHALL build the shipped world, run it on the match stub, and read every player in a first team, reserve
side, youth side, academy or the free-agent pool:
- a snapshot of his age, position kind, ability, potential, place, club rank and every attribute on the opening day
  and on each anniversary of it;
- once a week, his official minutes, his friendly-flagged appearances, where he is and whether he is on loan.

It SHALL classify each player's year by his official minutes: a regular at 1,800 or more, rotation at 700 or more,
youth football below 700 with 15 or more friendly-flagged appearances, fringe with any other football, and none. A
player SHALL count as on loan for a year when he was on loan for half its weeks or more.

It SHALL group positions into nine kinds (keeper, centre-back, full-back and wing-back, defensive midfielder, central
midfielder, wide midfielder, attacking midfielder, winger, striker) and into four groups (keepers, defenders,
midfielders, forwards).

#### Scenario: A regular
- **WHEN** a player's official starts and substitute appearances over a year come to 1,800 minutes or more
- **THEN** his year is counted as a regular's

#### Scenario: A season-long loan
- **WHEN** a player is on loan for 40 of a year's 52 weekly readings
- **THEN** his year is counted as a loan

### Requirement: The census reads ability against the database

The census SHALL report, with the opening snapshot (the database as loaded) beside each later one:
- CA/PA percentiles (10th, 25th, median, 75th, 90th) by age and position group;
- the share of players at 0.98 of their potential or more, by age band and band of potential, for every year;
- the mean CA change over a year by age, position group and football played, with the first year apart from the
  later ones.

#### Scenario: The opening snapshot is the reference
- **WHEN** the census prints CA/PA by age for defenders
- **THEN** each age shows the opening world's percentiles beside the last year's

#### Scenario: The first year stands apart
- **WHEN** the census prints yearly CA change
- **THEN** the year in which the database's players first meet the model is a table of its own

### Requirement: The census reads profiles, not only ability

The census SHALL report, by position kind:
- the mean and the between-player spread of every attribute among main-team regulars aged 24 to 29, at the opening and
  at the last snapshot, naming every attribute whose mean moved by half a point or more;
- for the same men, in a first team at the opening and in a club at the end, the mean change of every attribute by
  their age at the opening;
- for men aged 28 and over at the opening, the share still in a club at the end and what they lost in pace,
  acceleration, agility, stamina, strength, jumping, passing, technique, decisions and positioning.

#### Scenario: A position drifting toward another
- **WHEN** full-backs' heading rises by three points in four seasons
- **THEN** the census names heading among the full-backs' movers, with its mean and spread before and after

### Requirement: The census answers the loan question

For players aged 17 to 22 at the start of a year with potential of 110 or more, the census SHALL report by where the
year was spent (on loan, first team, reserve side, youth side, no club) and football played: the number of players,
their mean official minutes and friendly-flagged appearances, their mean CA change, the football they banked and how
well it fitted them.

#### Scenario: Loaned regulars against those who stayed
- **WHEN** the census prints a year for 19-to-20-year-old defenders
- **THEN** regulars on loan, regulars at home, fringe players at home and youth-side players each have a row

### Requirement: The census reports where growth came from

The census SHALL report, from each player's own development record, the share of a year's attribute growth that came
from sessions, from matches and from maturation, and what ageing and lay-offs took, by age band, position group and
football played.

#### Scenario: A regular and an unused player
- **WHEN** the census prints the sources of growth for 19-to-22-year-olds
- **THEN** regulars show a share from matches and unused players show none

### Requirement: The census carries guard rows

So that a development fix cannot hide a failure elsewhere, the census SHALL also report, per year:
- players by place;
- the age profile of each group's regulars;
- first-team mean ability, mean age and head count by position kind and club tier;
- CA/PA and head count by age and place for players of 21 and under, and the football each place gives them;
- the share of 18-to-21-year-olds with 900 or more minutes of football at a standard that fits them;
- the number of players of each age from 14 to 22 with potential of 110, 130 and 150 or more.

#### Scenario: Talent supply
- **WHEN** the census prints its last year
- **THEN** it shows, for each age from 14 to 22, how many players have potential of 110, 130 and 150 or more, beside
  the opening world's count

### Requirement: Isolated careers can be printed for every position

A career grid SHALL print, for one seeded regular of each of nine positions run through the full daily pipeline: CA/PA
by age, the mean of each attribute family, how full each family is against its ceiling, the growth of each family by
source, the sessions attended, and the trajectory of every attribute. It SHALL also print the minutes ladder, the loan
paths, lost years, a season out injured, four potentials, and weekly growth by quarter-year of age from 14 to 20.

#### Scenario: Reading one position
- **WHEN** the grid is run
- **THEN** a reader can see, for a centre-back, his CA/PA at every age, every attribute at 18, 21, 25, 29, 33 and 36,
  and how much of each family's growth came from sessions and from matches

### Requirement: Two census reports can be compared

The census SHALL compare two of its reports row by row and print every figure that differs by more than the noise
between two runs of one build. Two runs of one build SHALL agree within 0.01 on every median and within one percentage
point on every share.

#### Scenario: A stage against the one before
- **WHEN** a report from before a change and one from after it are compared
- **THEN** every row that moved by more than the run-to-run noise is listed with both figures

### Requirement: A four-season census fits a development machine

A four-season census SHALL finish with resident memory below 30 GB. When free memory on the machine falls below a
floor, the census SHALL stop and report what it has measured.

#### Scenario: Four seasons
- **WHEN** the census runs four seasons of the shipped world on the stub
- **THEN** it finishes with resident memory below 30 GB and prints five yearly snapshots

### Requirement: Skill development is measurable at every exact position

The census SHALL report the opening distribution and each year's distribution and within-player change for every applicable technical, mental, physical and goalkeeping attribute by exact primary position. It SHALL retain the existing nine position kinds and four groups for comparison. Each row SHALL identify its population, sample size, mean, spread and median. Ability, potential, age, minutes played, place and loan status SHALL be available to compare like players. The report SHALL show entries and exits from each population alongside the players observed at both endpoints.

The opening reference SHALL distinguish recorded attribute values from values filled during world generation. An absent attribute, an empty position and a cohort too small for a balance judgement SHALL each be identifiable. Match readiness SHALL be reported as condition separately from lasting skill change.

#### Scenario: Full-backs conceal a change among wing-backs

- **WHEN** crossing falls among right wing-backs while the more numerous full-backs hold steady
- **THEN** the right wing-back row shows its own sample, spread and change alongside the full-back and combined rows

#### Scenario: An exact position has no recorded starters

- **WHEN** an exact position has no primary players in the source database but appears among generated players or as a shirt played
- **THEN** the source row shows its zero count and the census reports those other observations under their respective populations

### Requirement: Training exposure explains positional skill changes

The census SHALL report training opportunities, actual attendance, repetitions and quality by exact position and practised attribute, including specialist, individual and academy work where applicable. It SHALL distinguish ordinary and congested weeks, match and recovery days, and missed work through injury, recovery or lack of a session. It SHALL show relevant skills that received zero work among eligible players. It SHALL report remaining room for growth and the contribution of sessions, matches, maturation, ageing and lay-offs at the level of detail the development record supports.

#### Scenario: A winger practises a skill without gaining a point

- **WHEN** a winger attends the agreed crossing work while already at his crossing ceiling
- **THEN** the report shows the delivered repetitions, their quality, the limited room for growth and the measured change in crossing

#### Scenario: A position's unit misses a relied-on skill

- **WHEN** fit players of an exact position complete two ordinary one-match weeks without practising a skill whose scoring weight exceeds the mean of that position's positive weights
- **THEN** the census identifies the position, skill, eligible sample and sessions actually attended so the case can be replayed

### Requirement: Official minutes and development football are distinguishable

The census SHALL use individual match minutes or a reconstructable stint for the official playing-time bands. It SHALL retain starts, used and unused substitute places, the actual shirt when known, and match standard. It SHALL distinguish official senior minutes from friendly, reserve, youth and academy football and identify reserve sides playing in a senior competition. Each stint SHALL count once across a transfer, loan or statistics rollover. Where minutes are unknown, the census SHALL expose that coverage and leave a band uncertain if the missing stint could change the classification.

#### Scenario: Short appearances keep a player in the fringe group

- **WHEN** a player records forty five-minute senior substitute appearances and no other football in the year
- **THEN** the census records forty appearances, 200 official minutes and a fringe year

#### Scenario: A loan crosses the season boundary

- **WHEN** a loanee has 600 measured senior minutes at his parent and 200 at his borrower in the reporting year
- **THEN** the annual total is 800, the player's year is rotation, and the respective club spells show 600 and 200 minutes

### Requirement: The census distinguishes a stalled skill from an unchanged rating

The census SHALL compare full-precision values with the corresponding whole-number player ratings before and after a match day, between consecutive appearances and at yearly boundaries. It SHALL report sample sizes, the share with zero raw movement, the share with a gain below 0.10 points, the share with a visible increase and the distribution of raw changes. It SHALL separate each outfield technical skill from the goalkeeper skills shown for keepers, exclude readiness and absent attributes, and distinguish a single unchanged skill from a whole unchanged family.

Reports SHALL distinguish age, position, origin, minutes, match standard, practice delivered, room under the applicable training and match ceilings, and remaining potential. They SHALL distinguish zero work, zero room and positive work with available room. Where a cause is unobserved, the report SHALL mark it unknown. The report SHALL separate changes due to a match from any other work on that date and state the precision of source attribution.

#### Scenario: Fractional progress under a whole number
- **WHEN** a player's passing moves from 12.100 to 12.135 while both profile readings show 12
- **THEN** the report counts a positive raw gain of 0.035, an unchanged displayed value and no raw stall for passing

#### Scenario: An appearance spans more than one source
- **WHEN** a player has a training gain between two appearances and match gains on the second date
- **THEN** the report distinguishes the net change since the first appearance from the match contribution on the second date
- **AND** a source known only for a family is reported at family level

#### Scenario: A keeper works on handling but cannot improve it
- **WHEN** a goalkeeper attends handling drills and plays regularly while handling is above both applicable limits
- **THEN** the report shows positive work, blocked handling and any gains in the other goalkeeper skills separately

### Requirement: Controlled careers and stubbed seasons can be compared

The census SHALL support a reproducible four-year comparison of the same opening profiles under training only, matches only, short appearances with practice, full appearances with practice and full appearances with doubled practice. It SHALL identify the selected skill, preserve the original cohort and report results separately for keepers and outfielders after one and four years.

The census SHALL also report four annual intervals of the ordinary simulation on the match stub. It SHALL separate the first year from later years and group by actual individual minutes. Each report SHALL identify the database, build, seed, starting date, workers, geographic coverage, completed days and any missing observations. Restricted populations SHALL be labelled separately from whole-world results.

#### Scenario: Same starting player, different work
- **WHEN** one copy plays 34 full matches per year and a second plays the same matches for 15 minutes each with identical targeted practice
- **THEN** the results show the chosen skill's raw and whole-number change for each copy and their difference at both anniversaries

#### Scenario: A regular changes clubs in July
- **WHEN** a player has 1,200 senior minutes before moving and 700 after moving within one August-to-August interval
- **THEN** he contributes one regular player-year with 1,900 minutes, gains spanning the season boundary and no duplicated work

#### Scenario: A small goalkeeper sample
- **WHEN** a country has only two young regular keepers in one year
- **THEN** the sample size and both outcomes remain visible and the report makes no population-wide claim from those two players

#### Scenario: Comparing careers at every age
- **WHEN** yearly outcomes are reported
- **THEN** the census distinguishes players under 17, aged 17–22, aged 23–29 and aged 30 or older, including players who decline or have no remaining room
