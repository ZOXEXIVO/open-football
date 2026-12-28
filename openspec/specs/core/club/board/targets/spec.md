# core/club/board/targets Specification

## Purpose
The targets capability derives each season's board mandate — transfer budget, wage budget and owner subsidy — from continuous financial and ambition signals, and tracks in-season adjustments to that mandate separately from its base values.

## Requirements

### Requirement: Board mandate flows from continuous financial and ambition signals
The board SHALL derive each season's transfer budget, wage budget and owner subsidy from free cash, ambition, regulatory standing and owner backing, rather than from a small set of discrete club-size tiers, and SHALL track in-season adjustments separately from the base mandate.

#### Scenario: Board cuts the budget mid-season
- **WHEN** the board reduces the transfer mandate during a financial crisis
- **THEN** the cut is recorded as a mandate adjustment distinct from the base `transfer_budget`, so a later monthly recompute of the base budget does not silently undo the cut

### Requirement: Boards assess the sporting project against real opportunities
Each club SHALL have an ordered multi-season sporting project with measurable milestones, assessment dates and a named responsible tenure. Format, attainable competition places, expected standard, resources, injuries and points still available SHALL inform confidence and objectives. Project credibility SHALL affect manager evaluation, recruitment, retention and willingness to back the project. Changing coach SHALL preserve club achievements and distinguish decisions made by each tenure.

#### Scenario: A closed conference
- **WHEN** a club drops into the bottom three of a zero-relegation conference with a playoff line
- **THEN** the board assesses the playoff gap and form without a survival target or relegation penalty

#### Scenario: Survival before qualification
- **WHEN** a newly promoted club stays up and then meets its agreed academy target in the second season
- **THEN** both stages remain recorded and subsequent performance is assessed against the next milestone

#### Scenario: Project stalls
- **WHEN** a board repeatedly misses stated steps toward continental football
- **THEN** otherwise equivalent targets and current players can prefer a club offering a more credible route and the review records the missed steps

### Requirement: Boards assess the football played
A style review SHALL use a representative sample of observed matches with opponent, manpower and score context. Evaluate retention and progression, high recoveries and engagement height, speed after regains, box entries and chances created, dangerous concessions, or academy minutes and progression according to the mandate. Insufficient evidence SHALL defer the style judgement.

#### Scenario: Same formation, different football
- **WHEN** two 4-3-3 teams have comparable results but only one sustains the mandated high press
- **THEN** that team receives the stronger pressing assessment

#### Scenario: A change of shape
- **WHEN** a manager changes formation while sustaining the same observable possession and progression over comparable matches
- **THEN** shape alone introduces no style penalty

### Requirement: Stadium expansion requires sustained demand
An expansion decision SHALL compare dated home gates to usable capacity and consider ordinary fixtures, sell-outs, unmet demand, supporter trends, sporting prospects, board intent and financial capacity. Away and neutral fixtures SHALL NOT count as home demand.

#### Scenario: Good run in a half-empty ground
- **WHEN** five wins and a sell-out derby follow persistently low ordinary occupancy
- **THEN** the temporary form uplift alone cannot justify expansion

#### Scenario: Demand beyond capacity
- **WHEN** the club repeatedly sells out ordinary home matches, has unmet demand and can fund an expansion
- **THEN** the board can approve the project with a recorded attendance basis
