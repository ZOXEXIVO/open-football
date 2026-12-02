# core/transfers/market-census Specification

## Purpose

The transfer-market census follows staff recommendations through the decisions that lead to a registration and relates top-division roster changes to the movements behind them.

## Requirements

### Requirement: The census accounts for the outcome of paid staff recommendations

The census SHALL report candidate supply, filed recommendations, intake, shortlist, board decisions, approaches, negotiations and completed registrations for domestic and cross-border permanent pursuits. It SHALL identify rejections, deferrals and still-open cases at each relevant stage, retain the staff origin when a different request supplies the eventual signing reason, and reconcile completed deals with deduplicated registration history. Cross-border status SHALL use the selling and buying clubs' associations. Deals and fees SHALL be assigned to August–July seasons by actual registration date.

#### Scenario: A staff tip fills an existing cover request

- **WHEN** a scout recommends a player abroad, the tip fills an existing cover request, and the player signs for a fee after the season changes
- **THEN** the report links the tip to one cross-border paid registration in the season he signed, preserves the cover reason and distinguishes the deal from registrations carrying the staff-recommendation reason

#### Scenario: Repeated scans and a failed settlement

- **WHEN** the same pursuit is inspected on successive days, or a proposed deal falls through before registration
- **THEN** each decision can be traced to that pursuit and only a completed, deduplicated registration contributes a fee or acquisition

### Requirement: The census accounts for changes in top-division nationality shares

For every profiled top division the census SHALL report its top-division main-squad headcount, players with a foreign nationality, observed share and profile share at opening and at each annual checkpoint. It SHALL account for changes in both headcounts through roster entries and exits, including squad moves and changes of division membership. It SHALL report how many divisions finish within ten percentage points of their profile.

#### Scenario: A domestic move changes the foreign share

- **WHEN** a foreign national already playing in the same association joins a top-division main squad from a lower division
- **THEN** the roster account shows a foreign member entering the measured population and the transfer counts as domestic

#### Scenario: Promotion changes the measured population

- **WHEN** a club enters the top division with its existing players
- **THEN** the checkpoint accounts for its players through division membership and closes to the observed foreign and total headcounts
