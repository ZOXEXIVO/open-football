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

### Requirement: Development and squad management are observed in the same long-running world

The joint census SHALL follow one seeded shipped world using the normal daily simulation and the match stub from opening to its twelfth calendar anniversary. All observers SHALL read the same players, fixtures and dates for the entire requested period. It SHALL report the opening population, annual cohorts, promotions, intakes, loans and returns, permanent moves, releases and retirements. A sampled biography SHALL remain identifiable through changes of club, manager and squad. A player who first enters during the run SHALL contribute from entry.

The census SHALL produce a readable findings report and machine-readable tables with dates, population definitions, numerators, denominators, missing evidence and stable identifiers. Each run SHALL identify its build, database, seed, opening date, worker settings, match mode and completed horizon. A shortened or partially simulated world SHALL be marked incomplete with its last usable date. Observing the world SHALL preserve the outcome of an otherwise identical run.

#### Scenario: Selection still explains development in year eleven

- **WHEN** a prospect joins the academy in year six, goes on loan in year nine and becomes a first-team regular in year eleven
- **THEN** the reader can follow his training, skill changes, plans and actual eligible minutes through all three events in the same world

#### Scenario: A run ends early

- **WHEN** memory pressure stops a twelve-season run in year eight, or a continent fails to complete a daily tick
- **THEN** the output identifies the incomplete horizon and affected coverage, retains usable measurements and cannot pass twelve-season verification

### Requirement: Club strategy and memory can be followed through decisions

The census SHALL relate dated squad plans, named successors, player career aims and actual opportunities to the following seasons' roles, starts, loans, returns and departures. It SHALL report the number of eligible cases for each outcome by position, age, role and club philosophy, with elapsed time and still-open plans. It SHALL distinguish a change of manager, formation or incumbent from a plan refreshed without a change of circumstances.

For manager assurances and signed commitments it SHALL identify the player, speaker, club, subject, agreed terms, evidence available at review, outcome and any agreed revision. It SHALL report opportunities to judge, kept and missed terms, inconclusive, withdrawn, superseded by agreement and still-pending terms. It SHALL distinguish player recall and trust from the coach's current standing, opinion after separation and response at a reunion. When a later comparable conversation, plan review or selection occurs, its observed decision and available memory SHALL be identifiable. Counts of memories alone SHALL be insufficient evidence that a decision used them.

#### Scenario: The heir gets the shirt

- **WHEN** a named incumbent leaves, his heir becomes first choice and another prospect remains on loan
- **THEN** the report shows the prior plan, the departure, the new first choice, the heir's time to senior minutes and the other prospect's continuing spell

#### Scenario: A promise follows its speaker

- **WHEN** a player receives promised coaching, gets too few starts across judgeable fixtures and later meets the original coach again
- **THEN** his history distinguishes both terms and outcomes, the coach and club involved, and any subsequent use of their history or absence of retained evidence

### Requirement: Paired reports distinguish balance findings from changes in who played

The census SHALL compare an observation-only baseline and a corrected build using matched world inputs. It SHALL report pre-existing misses and newly changed rows against the database, documented selection bands, or same-build repeat variation as applicable. A positional balance finding SHALL include the affected cohort, comparable players, opportunity and training data, and a reproducible case. Thin or unobserved cohorts SHALL carry an explicit evidence status. The report SHALL include adjacent positions and roles so improvements and regressions are visible together.

#### Scenario: An apparent skill loss comes from turnover

- **WHEN** a position's mean passing drops because older regulars leave while the same-player cohort gains passing
- **THEN** the report exposes both results, sample sizes and departures and identifies the composition change

#### Scenario: A local fix can be judged

- **WHEN** a correction restores a missed training opportunity for one exact position
- **THEN** the comparison shows the baseline and corrected exposure, the subsequent skill trajectory, the matched reference and the neighbouring positions' results

### Requirement: The joint career census traces choices from opportunity to consequence

The shipped-world census SHALL follow dated opportunities, actions and outcomes across the same population through the twelfth calendar anniversary. It SHALL preserve the existing run identity, completeness checks, cohorts and comparison measures. It SHALL include imported and simulated cases separately, late entrants and inactive or retired careers. It SHALL relate an actual decision to the evidence available at the time, including unknowns, and report exposed populations, counts, denominators, missing evidence and unresolved cases in readable and machine-readable form.

#### Scenario: A01 A rescued player asks for a raise

- **WHEN** the census follows a free signing through a wage concern
- **THEN** the biography shows known unemployment and alternatives at acceptance, role, time since signing, current security, decision and reason for waiting or speaking

#### Scenario: A02 Inspiration with zero appearances

- **WHEN** a player trains with an exceptional teammate and moves without playing
- **THEN** the record links the exposure to later focus and observed work, distinguishes no opportunity from eligible omission and contains no manufactured competitive evidence

#### Scenario: A03 A disagreement between coaches

- **WHEN** a player on loan has incompatible targets, a change of manager and a subsequent placement
- **THEN** the biography identifies who knew what, the response, the commitments, their reviews, the resulting offer or rejection and actual minutes at the destination

#### Scenario: A04 From an opponent to a purchase

- **WHEN** a scout notices a loanee, the club agrees a deal during the loan and the player joins in a later season
- **THEN** the report can trace fixture, side, observer, role, stage changes and reasons, agreement, conditions, reservation, loan closure, registration and actual settlement across all parties

#### Scenario: A05 Players outside the initial sample

- **WHEN** a new academy player or a player signed during the run later appears in a flagged case
- **THEN** the case can be reconstructed by stable identity from first observation even if absent from the opening cohorts

### Requirement: Realism checks compare similar players and flag contradictions

The census SHALL compare players with similar role, age, level, opportunity and market context. It SHALL report distributions by club and competition level, position including keepers, pathway, domestic or foreign route and season. The report SHALL separate deterministic violations from unusual but explainable decisions. Missing, censored and too-small samples SHALL be explicit. A zero denominator SHALL yield no rate.

#### Scenario: A06 Patience and stagnation

- **WHEN** the report compares high-need arrivals with those who had alternatives at similar owed minutes and service
- **THEN** it gives time to concern, complaint and request separately, plus training effort, observed breach response, recovery, renewal and departure, flagging immediate ordinary demands and prolonged unexplained silence

#### Scenario: A07 A ladder or a loop

- **WHEN** loanees complete spells with different amounts of supported work and football
- **THEN** the report shows rates of reviews, auditions, actual parent involvement, improved and repeated placements, sales, releases and still-open outcomes with opportunity-adjusted denominators

#### Scenario: A08 The local market misses a performer

- **WHEN** a covered and attainable loanee with sustained relevant performances is never followed
- **THEN** the report distinguishes search coverage, observer capacity, original or opposing side, sporting pass, access refusal and a missing decision, and compares equivalent owned players

#### Scenario: A09 Deals in flight

- **WHEN** the reporting horizon ends while a future agreement is waiting for registration
- **THEN** the agreement contributes to the pending balance, with no sale, income or failed registration counted yet

#### Scenario: A10 A broken invariant

- **WHEN** a registration overlaps, a future move alone prevents selection, approval is missing, a settlement repeats or a nonparticipant gains a firsthand rating
- **THEN** the run identifies the first affected date and parties and cannot pass verification

#### Scenario: A11 A strange but plausible choice

- **WHEN** a starter drops several levels, a productive prospect is loaned repeatedly or a player declines the highest wage
- **THEN** the review includes dated alternatives, personal goals, sporting case and money, and records an explanation, a defect or insufficient evidence instead of automatically treating rarity as failure

### Requirement: Integrated verification separates balance from performance

Verification SHALL cover focused scenarios, end-to-end autonomous paths and matched long-world observations. A separate full match-engine check, when requested, SHALL include both transfer windows and a season turnover. When skipped, verification SHALL say so and make no full-engine season claims. Run comparisons SHALL identify build, data, seeds, observation period, workers, match mode, sampling and runtime. A stubbed run SHALL be identified separately from a full-engine run. The report SHALL identify the observed interval for control variation, leave full-period variation unknown if the repeat is stopped early, and show changes in selection, progression, fees, wages, loans, squad depth, free agents and unusual behaviours alongside time per simulated day and peak memory.

#### Scenario: A12 The same input without the new decisions

- **WHEN** baseline and changed worlds use matching starting facts and observer settings
- **THEN** the comparison identifies changes in rates and populations, pre-existing outliers and uncertainty from repeated runs

#### Scenario: A13 No naturally occurring rare case

- **WHEN** a valid conditional purchase never occurs in the sampled world
- **THEN** the census marks that route unobserved, requires separate controlled coverage and makes no frequency claim

#### Scenario: A14 A fast but incomplete run

- **WHEN** a continent fails, a requested horizon is shortened or an observer loses required data
- **THEN** the report records the last complete date and coverage gap and cannot claim comprehensive verification

### Requirement: The career census identifies long spells without football or a change of plan

The career census SHALL observe career choices across the full population and identify the first confirmed lack of playable fixtures or sustained eligible omissions for settled, fit players, including those never listed or contacted. It SHALL support comparisons by recorded ability at entry, with unknown values separate. Filtering the report SHALL leave the original cohorts, decisions and random sequence unchanged. A change in rating SHALL NOT move a player out of his original comparison group.

It SHALL follow the same players for up to ten complete seasons within the long run, including through loans, returns, renewals, transfers, free agency and retirement. It SHALL distinguish no football anywhere from no first-team football at the owner and record dates of objectives, requests, responses, decisions to stay, reviews, actual opportunities and competitive minutes. It SHALL report time to regular football, first external loan and permanent move, the share still idle with the same owner after one, two, five and ten full seasons, and the reasons some careers remained unresolved. It SHALL show counts, denominators, incomplete follow-up and unknown reasons separately, including breakdowns for big clubs, keepers, outfielders and lower-division destinations.

#### Scenario: Nobody contacted the player

- **WHEN** a report is filtered to entry ratings below 110 and a player rated 109 at entry never appears on a transfer list and remains without a competitive minute under the same owner for ten observed seasons
- **THEN** the report includes him in the below-110 denominator, identifies whether he ever reconsidered his position, and flags any missed reviews or unsupported renewals
- **AND** a comparable player entering at exactly 110 belongs to the comparison group

#### Scenario: Three very different careers

- **WHEN** one player plays regularly for a borrower, another chooses a documented deputy role without appearing and a third stays without games or a decision
- **THEN** the report distinguishes playing elsewhere, an explained choice to stay and an unexplained lack of action, even though all three have zero parent starts

#### Scenario: A departure without a new club

- **WHEN** a player declines an extension, becomes a free agent and signs for a smaller team months later
- **THEN** departure, unemployment, registration and actual use are dated separately and leaving alone earns no credit for minutes
- **AND** a player observed for only three seasons contributes no inferred five-year or ten-year outcome
