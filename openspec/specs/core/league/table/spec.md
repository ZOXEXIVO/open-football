# core/league/table Specification

## Purpose
Owns the league table's row model and ranking: deterministic tie-break ordering and the separation between earned points and sanction deductions.

## Requirements

### Requirement: League table computation and tie-breaking
The table SHALL rank by effective points and the edition's ordered tiebreaks. Supported criteria SHALL include overall goal difference, goals scored, wins and points, goal difference and goals scored among the tied teams. A head-to-head criterion SHALL use the qualifying fixtures of the full tied set and reapply to a smaller tied set only where the rules require. Team ID SHALL give stable display order only. A required deciding match SHALL settle a contested sporting place before it is awarded.

#### Scenario: Two teams level on points, goal difference, and goals scored
- **WHEN** A beat B on their head-to-head record and the applicable next criterion is head-to-head points
- **THEN** A finishes ahead even if B has the smaller ID

#### Scenario: Three-way tie
- **WHEN** a three-way mini-table separates one team and the rules require reapplication
- **THEN** the remaining pair are compared using their mutual results and reversing fixture ingestion order gives the same answer

#### Scenario: No sporting separation
- **WHEN** all statistical criteria tie at a boundary requiring a playoff
- **THEN** the place remains pending until the deciding fixture finishes, even though the page displays both teams in a stable order

### Requirement: Points deductions are tracked separately from earned points
A league table row SHALL track earned points and any points deduction (from disciplinary or financial fair play sanctions) as separate values, and standings SHALL use the effective points (earned minus deduction, floored at zero) for ranking.

#### Scenario: Club sanctioned mid-season
- **WHEN** a financial fair play case resolves in a points deduction against a club
- **THEN** the club's earned points figure is unchanged, its recorded deduction total increases, and the table re-sorts using the reduced effective points
