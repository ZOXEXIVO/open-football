# core/continent/rankings Specification

## Purpose
Owns the continent's country and club coefficient rankings, recalculated from continental competition performance, and the qualification spot counts they determine for the following cycle.

## Requirements

### Requirement: Continental rankings drive qualification spot counts
The association ranking SHALL use the edition’s continental points divided by the number of distinct entrants representing that association, accumulated over the configured completed seasons with deterministic sporting tiebreaks. No entrants SHALL yield no new points. Freeze the resulting order for the next allocation. An explicit starting order SHALL initialise an empty history. Domestic reputation and the number of inactive clubs SHALL NOT change a settled allocation.

#### Scenario: A country ranks in the top 4 of its continent
- **WHEN** a country ranks in positions 1–4 under a profile awarding four Champions League and two Europa League entries to those ranks
- **THEN** the next edition assigns those places exactly once even if reputation changes before its draw

#### Scenario: Non-participating clubs
- **WHEN** two entrants earn 12 points in total while twenty other clubs stay home
- **THEN** the association receives six points for the period regardless of the inactive teams
