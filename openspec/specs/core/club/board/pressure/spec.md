# core/club/board/pressure Specification

## Purpose
The pressure capability accumulates discrete supporter, media, dressing-room, financial and regulatory events into slow-moving gauges that colour board confidence rather than dictating it, scaled by how sensitive the ownership archetype is to outside opinion.

## Requirements

### Requirement: Supporter/media pressure is a slow gauge scaled by ownership sensitivity
Board pressure SHALL accumulate from discrete supporter-facing events (derby results, relegation form, star departures/arrivals) into slow-moving 0-100 gauges, and the effect of those events on board confidence SHALL scale with the owner's sensitivity to supporter opinion.

#### Scenario: Reckless rich owner vs. member-owned club face the same derby loss
- **WHEN** two clubs with different ownership types suffer the same derby loss
- **THEN** the supporter-pressure delta is identical in raw terms but its effect on board confidence differs according to each owner's supporter sensitivity

### Requirement: Supporters judge the club in context
Supporter events SHALL consider established expectations, history, local identity, opponent strength, venue, rivalry, actual race boundaries and the sporting project. Survival, title contention, progress, youth pathways and cup ambitions SHALL have distinct weights at appropriate clubs. Apply pressure from real events once, with the existing gradual decay and ownership sensitivity.

#### Scenario: Credible survival
- **WHEN** a promoted team achieves safety while a title contender finishes at the same relative standard
- **THEN** the same league finish need not generate the same supporter reaction

#### Scenario: A derby loss
- **WHEN** a local rival wins at home against the supported club and an equally rated unrelated opponent wins an equivalent match
- **THEN** the derby increases supporter pressure more under equal conditions

#### Scenario: No relegation event
- **WHEN** a team stays bottom of a closed league for a month
- **THEN** poor form can cause pressure but no relegation event occurs
