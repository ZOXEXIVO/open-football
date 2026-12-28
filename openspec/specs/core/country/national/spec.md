# core/country/national Specification

## Purpose
Owns the national-team pipeline: candidate scouting and call-up policy per team level, and match-day squad rotation for fixtures.

## Requirements

### Requirement: National-team call-up policy differs between senior and U21 levels

Senior selectors SHALL scout club first teams without an age cap and target 23 players in ordinary windows or 26 at tournament finals. U21 selectors SHALL target 23 players, scout all club squads and exclude senior call-ups before shortlisting players meeting the competition's birth-date cutoff for the entire cycle. Outside an edition with a cutoff, use actual age on the selection date with a maximum of 21. Only eligible, available players who have not retired internationally SHALL be considered. A club-only suspension SHALL NOT exclude a player.

Both levels SHALL shortlist by position and preserve three specialist goalkeeper places through final selection. Fit club deputies with few appearances remain eligible. The selector SHALL fill those places with real keepers first and use a stand-in for each remaining goalkeeper vacancy within the squad limit. Outfield stand-ins are available below 16 real senior selections or 14 real U21 selections.

#### Scenario: A U21 candidate pool is being assembled
- **WHEN** U21 selection scouts a club's roster
- **THEN** players are drawn from Main, Reserve, B, Second, U23, U21, U20, U19, and U18 teams, and candidates outside the applicable birth cohort are excluded

#### Scenario: Outfield candidates dominate the scouting rankings

- **WHEN** at least three eligible real goalkeepers are available and higher-rated outfield candidates could fill the entire shortlist
- **THEN** the final squad includes three real goalkeepers, including after any swaps for tactical cover

#### Scenario: Only one real goalkeeper is available

- **WHEN** a senior side has one eligible real goalkeeper and enough outfield candidates to fill its 23-player squad
- **THEN** it selects the goalkeeper, two goalkeeper stand-ins and 20 real outfield players

#### Scenario: A player turns 22 between qualifying and the final
- **WHEN** the player meets the cycle’s birth cutoff and later exceeds age 21
- **THEN** he remains eligible for that edition while an older player born one day before the cutoff stays excluded

#### Scenario: Club ban only
- **WHEN** a fit international is suspended only in his domestic league
- **THEN** national selectors can consider him without serving his club ban

### Requirement: National-team match-day rotation favors freshness and, in low-stakes fixtures, experimentation

Starting-XI selection for a national-team fixture SHALL adjust each candidate's positional merit score by a freshness term (non-positive, larger swing for outfield players than goalkeepers, dampened in knockout fixtures) and an experimentation term that opens room for uncapped players in low-stakes (friendly/group-stage) fixtures; knockout fixtures SHALL field the strongest-fit XI with minimal rotation.

#### Scenario: A goalkeeper has just played and is not fully fresh
- **WHEN** the freshness delta is computed for a goalkeeper versus an outfield player with identical recent-match history
- **THEN** the goalkeeper's freshness penalty is smaller (dampened by a 0.4 factor) than the outfield player's

#### Scenario: A knockout fixture is being selected
- **WHEN** match-day importance is `Peak` (knockout)
- **THEN** the freshness swing is reduced relative to competitive or friendly fixtures, and experimentation for uncapped players is minimized

### Requirement: National selectors judge the football available to their staff

Senior and U21 call-ups, replacements and first-eleven selection SHALL use performances the national staff could access in club and international football, their own international match observations and reported fitness and availability. Senior and U21 pool rules, positional balance, freshness and the existing approach to experimentation by match importance SHALL apply. A difference confined to a club’s private training, numerical player skills or underlying abilities SHALL leave national decisions unchanged.

#### Scenario: An uncapped player earns a call-up

- **WHEN** a candidate has a run of strong performances in the required role at a covered club and has never played for that national side
- **THEN** his national coach can call him up on that record and can update his assessment from his subsequent international appearances

#### Scenario: A knockout selection with identical evidence

- **WHEN** only the hidden abilities and raw skills of a candidate change before a senior or U21 selection with the same records, fitness and seed
- **THEN** the call-up, emergency replacement order and matchday choices are identical

### Requirement: International duty follows the actual campaign
Selection and release SHALL follow the country, team level, fixtures, preparation dates and active tournament roster. Ordinary windows SHALL follow the international calendar. A finals call-up SHALL apply only to participants, from their authorised preparation through their last obligation. A player SHALL belong to at most one active squad and return to club availability after release subject to actual physical and disciplinary state.

#### Scenario: No finals for this country
- **WHEN** a non-qualifier reaches June 10 or an unrelated U21 tournament opens
- **THEN** no blanket senior release or call-up occurs

#### Scenario: Elimination in the group stage
- **WHEN** an eliminated country has no more obligations and another side reaches the final
- **THEN** only the eliminated squad is released after its last match while finalists stay available through the final
