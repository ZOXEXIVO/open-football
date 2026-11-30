# core/club/player/career-census Specification

## Purpose
Defines the career census: a development harness that follows cohorts of different kinds of player through whole
careers in a stubbed world, so the realism of a career can be read as a biography and counted as a rate.

## Requirements

### Requirement: The census follows cohorts of different kinds of player

The census SHALL select cohorts from the world shortly after clubs have first assigned squad status, by facts about
each player and his club, and follow every selected man until the run ends or he retires. The cohorts SHALL be:

- elite stars: prime-age regulars at the biggest clubs
- prospects at those clubs
- wonderkids at smaller clubs
- ambitious climbers at mid-sized clubs
- settled regulars of ordinary ambition at mid-sized clubs
- fringe players at big clubs
- club servants: loyal men with long service at one club
- unsettled foreigners
- veterans still regular at big clubs
- lower-league professionals
- backup goalkeepers at big clubs
- free agents

Selection SHALL NOT depend on a random draw. No man SHALL belong to two cohorts.

#### Scenario: Cohorts are not empty because statuses are unset

- **WHEN** the census starts on a freshly generated world
- **THEN** it selects after the first squad-status pass, and every cohort holds men

#### Scenario: A run follows a man to the end

- **WHEN** a followed man moves club, goes out on loan, becomes a free agent or retires
- **THEN** he stays in his cohort and his biography records it

### Requirement: The census prints a biography a reader can follow

For a sample of each cohort the census SHALL print a dated biography. It SHALL hold one line a year (age, ability,
reputation, wage, club and its rank, division, role, share of starts, contract left, last season's appearances, goals
and rating, plan, strongest wants, and dream once he has one) and one line per event (each move with its fee and
reason, each request and withdrawal with its reasons, each listing, renewal and refusal, each dream turn, and
retirement).

#### Scenario: Reading one career

- **WHEN** a reader opens the biography of a followed star
- **THEN** every move shows the club and division on both sides, the fee, the recorded reason, whether he was listed or
  asking, and what he wanted at the time

### Requirement: The census counts the moves a reader would question

The census SHALL report each of these as a count and, where a denominator applies, as a rate per 100 player-seasons, by
club size, role and age band, naming the worst cases:

- regulars who left for nothing, split into contract expiry, pay-off and other routes
- regulars paid off while still starting
- regulars dropping a division or more
- players released and re-signed by the same club within a year
- players making two permanent moves within a year
- players returning within a year to the club that sold them
- transfer requests per man, requests that lasted under a fortnight, and requests with no reason
- listings of regulars, by reason, and men still listed after their own request ended
- plans to step up held at the biggest clubs
- moves to a rival of a club the player counts as a favourite
- retirements of men still regular

It SHALL also report how long wants and plans last and what ended them, how many dreams were lived, revised or let go,
and, by club size over time, the world's reputation, wages and fees, with the highest of each.

It SHALL report guard rows so a fix cannot hide a new failure: moves per season by type, squads short of a position,
the size of the free-agent pool and the average stay on it.

#### Scenario: A rate has a denominator

- **WHEN** the census reports regulars leaving for nothing at elite clubs
- **THEN** it gives the count, the player-seasons at risk and the rate per 100

### Requirement: The census shows whether clubs judge players by what they did

The census SHALL report, among regulars of similar ability at clubs of similar size, how a season's rating relates to
the following season's role, new contract and departure.

#### Scenario: A good season matters

- **WHEN** regulars of similar ability are split by their season rating
- **THEN** the census reports each group's share promoted in role, renewed, listed and sold the following season

### Requirement: The census can compare a world with and without the anchors

One build of the census SHALL be able to run with the career anchors disarmed, so their effect can be measured on the
same code. Disarmed, decisions SHALL read as if a player held no anchors.

#### Scenario: One build, two arms

- **WHEN** the census is run with the anchors disarmed
- **THEN** it reports the same rows, and no decision reads a summit or a dream

### Requirement: A whole-career run fits on a development machine

A run of twelve simulated seasons SHALL complete on a 64 GB machine. The census MAY shorten what the world keeps of past
matches to achieve this, and SHALL print its resident memory at each report.

#### Scenario: Twelve seasons

- **WHEN** the census runs for twelve simulated seasons
- **THEN** it finishes with resident memory below 50 GB

### Requirement: The census follows the outcomes of recruiting and placing players

The census SHALL distinguish academy graduates and bought prospects, including young players with modest assessed ceilings, established starters and fringe players, and late-career regulars and reserves. It SHALL follow already selected players through loans, return to the parent, first-team involvement, later permanent moves, time without a club and retirement. Imported spells SHALL be identifiable separately from deals generated during the run.

It SHALL report counts and denominators for loans in and out per club-season, the share of eligible minutes promised and played, spells with too little evidence, repeated unproductive loans, time to a first-team role or permanent move, and outcomes for newly promoted clubs compared with continuing clubs in the same division. For purchased prospects it SHALL distinguish positive and negative realised returns from known proceeds and attributable costs, deals still open and cases with an unknown cost basis. A listing, unrealised valuation or return to the parent roster SHALL NOT count as a profitable sale or as first-team integration.

#### Scenario: A club's loan activity can be reconstructed

- **WHEN** the census follows a club through promotion and the following season
- **THEN** it reports its incoming loans and purchases, the loanees' actual use, and the corresponding counts and denominators for continuing clubs with comparable finances and positional needs

#### Scenario: A resale and an integration have different evidence

- **WHEN** one bought prospect is sold after a loan, a second plays regular competitive minutes at home and a third remains on the books without playing
- **THEN** the census reports the first player's realised result if his costs are known, the second player's measured home involvement and the third player's still-open outcome

#### Scenario: A smaller move is part of the career

- **WHEN** a modest-ceiling player or veteran finds regular football through a loan, a cheaper permanent transfer or a free signing and later retires
- **THEN** his biography shows the offer or move purpose where known, playing time and sentiment during the spell, its resolution and the eventual retirement

#### Scenario: Incomplete evidence is visible

- **WHEN** an imported loan has no observed promise, a released player has an unknown acquisition cost, or a spell has no eligible matches
- **THEN** the relevant comparison reports the missing evidence explicitly and excludes it from the rate that requires it

### Requirement: The census shows how exceptional recruitment approaches affect careers

The census SHALL report personal invitations per eligible negotiation and the shares declined, accepted and completed, grouped by the stated reason. For completed moves it SHALL follow role and sporting claims to a kept, missed or unresolved outcome. It SHALL also report ordinary negotiations, repeat loans and both sides of previously used age cutoffs with their denominators. Rare cases are possible and explainable. Routine moves SHALL remain the majority across representative seeded runs.

#### Scenario: A player signs for his former coach

- **WHEN** a sampled player receives an invitation from a former manager, chooses his club and later sees the promise reviewed
- **THEN** his biography shows the coach, reason, offer, response and actual outcome, and retries count as one invitation

#### Scenario: Distributions include players who said no

- **WHEN** the census reports a season of coach approaches and recruitment outside preferred ages
- **THEN** it shows how many players were considered, approached, declined and actually moved, alongside comparable ordinary moves
