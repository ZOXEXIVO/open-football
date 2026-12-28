# core/continent/regulations Specification

## Purpose
Owns the continent's regulatory ceilings: Financial Fair Play deficit limits that respond to economic health, and the foreign-player and youth-investment rules downstream enforcement reads.

## Requirements

### Requirement: Continental Financial Fair Play thresholds respond to economic health
Continental regulations SHALL adjust the FFP maximum permitted deficit based on the economic zone's health: a weak economy tightens the deficit ceiling, and a strong economy loosens it.

#### Scenario: Economic health falls below 0.5
- **WHEN** the continental economic health indicator is below 0.5 and FFP thresholds are updated
- **THEN** the maximum permitted deficit is reduced from its previous value

#### Scenario: Economic health rises above 0.8
- **WHEN** the continental economic health indicator is above 0.8 and FFP thresholds are updated
- **THEN** the maximum permitted deficit is increased from its previous value

### Requirement: Continental foreign-player and youth-investment regulations exist as configurable ceilings

Continental regulations SHALL support limits on foreign or non-EU players, locally trained places, minimum youth-academy investment and squad size. The applicable competition edition SHALL identify which limits apply and how each is measured. Defaults SHALL NOT impose a passport restriction or a squad format on a competition that does not use it.

#### Scenario: Regulations are constructed with defaults
- **WHEN** continental regulations are initialized with the existing default limits
- **THEN** a maximum non-EU player count of 3 and a homegrown minimum of 8 are available to competitions which explicitly adopt them
- **AND** a competition with only locally trained places does not acquire a non-EU ceiling

### Requirement: Continental lists follow the edition's admission and amendment rules

The competition edition SHALL govern list sizes, goalkeeper minima, training categories, youth eligibility, submission deadlines, changes between phases, previous appearances for other clubs and authorised emergency replacements. Qualification SHALL use the player's dated registration history and current spell. A loan SHALL grant no automatic place. The same requirements SHALL apply to initial and revised lists unless a specific exception permits otherwise.

#### Scenario: The 2026/27 Champions League senior list
- **WHEN** the club has two club-trained and six other association-trained players for List A
- **THEN** only four of the latter may fill the eight reserved places, so the club may submit at most 23 of the usual 25 players
- **AND** it needs at least two goalkeepers on List A and three across Lists A and B

#### Scenario: A young loanee and an academy player
- **WHEN** two players born on 1 January 2005 are considered for the 2026/27 Champions League List B and only one has been eligible at the club for two uninterrupted years since turning 15
- **THEN** the qualifying player may be submitted on List B by the applicable deadline
- **AND** the newly borrowed player requires List A unless his history satisfies a permitted alternative, including a qualifying loan interruption

#### Scenario: A January arrival has already played in Europe
- **WHEN** a club proposes four new eligible players by the Champions League knockout deadline under the ordinary three-addition rule
- **THEN** at most three may be added with the full revised list still compliant, including a player who appeared for a different club in the league phase
- **AND** a fourth addition requires a specific applicable exception

#### Scenario: A separate South American competition
- **WHEN** a Copa Libertadores edition defines its own squad size and permitted changes by round
- **THEN** it uses those limits and deadlines independently of Champions League Lists A and B
