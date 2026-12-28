# core/continent/result Specification

## Purpose
Owns the continent's periodic tick orchestration: gating competition draws to their calendar dates, collecting each draw's qualified clubs with one-competition-per-club enforcement, and applying the cooldown-gated year-end award outcome.

## Requirements

### Requirement: Continental competition draws occur on fixed calendar dates
Each edition SHALL own its draw dates, including qualifying rounds and knockout draws, scoped to the organising continent. Legacy defaults SHALL use 15 August for Champions League, 16 August for Libertadores, 20 August for Europa League and 25 August for Conference League, with a mid-December knockout draw where applicable. A draw SHALL wait for its feeders to resolve, use the completed qualification record and run only once on the due date or first valid catch-up.

#### Scenario: It is August 15 in a European continent
- **WHEN** the legacy European Champions League draw is due and all qualifying outcomes are known
- **THEN** it proceeds using that edition’s qualifiers even if domestic tables have reset

#### Scenario: It is August 16 in a non-South-American continent
- **WHEN** the Libertadores date arrives outside South America
- **THEN** no Libertadores draw runs

#### Scenario: Late qualifier
- **WHEN** the last qualifying tie finishes after the planned draw but before the next stage
- **THEN** the draw runs once with its winner and no fixture is backdated

### Requirement: A club enters one continental club competition a season
A club SHALL occupy at most one main continental field per season. Reconcile overlapping league, cup and holder routes by the edition's precedence and eligible reallocation rules before confirmation. Qualification SHALL use frozen source tables rather than a live table between draws. A qualifying exit may feed another tier only through an explicit route that closes the previous entry.

#### Scenario: A club moves up the table between two draws
- **WHEN** a Europa League entrant rises in the new domestic table before the Conference League draw
- **THEN** the new standings have no effect on either field

#### Scenario: Cup and league routes overlap
- **WHEN** a cup winner also qualifies for the higher tier through the league
- **THEN** the club keeps its higher place and the vacated place goes to the next eligible side under that edition’s rules

### Requirement: Continental Player of the Year nomination and award are cooldown-gated
Year-end continental player awards SHALL nominate the top three ranked players and crown one winner, applying a nomination happiness event to each of the top three and an award happiness event plus reputation impact to the winner, both gated by a cooldown so repeated recomputation does not double-fire.

#### Scenario: The year-end award computation runs twice in quick succession
- **WHEN** the continental award outcome is applied a second time within the cooldown window
- **THEN** the nomination and award happiness events do not fire again for the same players

### Requirement: Continental participation and finals settle by edition
Only confirmed stage entrants SHALL receive their corresponding participation payments, exactly once. A resolved final SHALL durably record its winner, runner-up, participants, managers and contributions and settle trophies, sporting aspirations, reputation, prize amounts and reactions against those records immediately. A subsequent draw or repeat processing SHALL preserve that history and its single settlement.

#### Scenario: More nominations than places
- **WHEN** 52 clubs are nominated for a 32-club field and twenty fail in qualifying
- **THEN** only the 32 confirmed clubs receive the main-stage bonus and a rejected draw pays none

#### Scenario: An edition is replaced before December
- **WHEN** a final concludes in May, a new edition opens in August and annual awards run in December
- **THEN** the original participants retain the result and effects once, even after changing clubs
