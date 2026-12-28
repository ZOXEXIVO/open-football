# database/loaders Specification

## Purpose
Defines how the embedded seed database is deserialized into in-memory domain entities, including id resolution, filtering of disabled content, structural folding of satellite clubs, and deduplication of duplicate player records.

## Requirements

### Requirement: The compiled database is parsed exactly once per process
Loading the embedded database SHALL decompress and parse it on first access only; every subsequent load request within the same process SHALL reuse the already-parsed result rather than re-parsing.

#### Scenario: Repeated load calls do not re-parse
- **WHEN** the database is loaded multiple times during a single process's lifetime (e.g. by multiple independent loaders)
- **THEN** the underlying decompress-and-parse work SHALL occur only once, with all callers sharing the same parsed result

### Requirement: Competition rules are resolved and validated before generation
The loader SHALL resolve football affiliations and competition rules once with the compiled database. It SHALL retain the source and version of each profile and select the latest one effective by the national finals year or the club season's opening year. A supported version 1.0 database MAY omit the football rules extension. Defaults SHALL NOT conceal invalid supplied rules.

#### Scenario: An explicit national profile starts in 2026
- **WHEN** a competition's only supplied profile takes effect in 2026
- **THEN** a lookup for 2024 finds no applicable profile and a lookup for 2026 returns the supplied version
- **AND** hosts named only for 2026 do not carry over to a later edition

#### Scenario: A legacy database has no rules extension
- **WHEN** a supported database supplies the original national competition records without the optional extension
- **THEN** the loader applies the defaults for those competitions and leaves absent registration evidence empty
- **AND** an unsupported database version still fails to load

#### Scenario: A supplied rule would make a draw impossible
- **WHEN** the number of qualifying places is short, a host is unknown or duplicated, or a required match date is invalid
- **THEN** loading fails before world generation and the error identifies the competition, edition and defective rule

### Requirement: Country codes resolve to numeric ids consistently and case-insensitively
Every entity that carries a raw country code (clubs, leagues, name pools) SHALL have that code resolved to the corresponding country's numeric id at load time. An unknown or empty code SHALL resolve to a defined sentinel (id 0). An enabled league SHALL still require an identifiable governing association for its competition rules.

#### Scenario: An unrecognized country code does not abort loading
- **WHEN** an entity's country code does not match any loaded country and no mandatory association is missing
- **THEN** its resolved country id SHALL be 0, and loading SHALL continue for the rest of the dataset

#### Scenario: An enabled league needs an association
- **WHEN** an enabled league's country code does not resolve
- **THEN** its rules use its numeric country ID if that association is known
- **AND** if neither identifies an association, loading reports the affected league and missing association

#### Scenario: Country code lookups by id are always normalized to lowercase
- **WHEN** a country's code is looked up by its numeric id
- **THEN** the returned code SHALL be lowercase regardless of how it was cased in the source data

### Requirement: Disabled leagues and their clubs are excluded from the loaded tree
A league marked not enabled SHALL be excluded from the loaded league collection. A club whose primary team belongs to a disabled (or otherwise absent) league SHALL be excluded from the loaded club collection.

#### Scenario: A club without a live top-level league disappears from the loaded set
- **WHEN** a club's Main team references a league id that is not among the enabled leagues
- **THEN** that club SHALL NOT appear in the loaded clubs collection

### Requirement: Satellite reserve-team clubs are folded into their parent club, not loaded standalone
A club record flagged as belonging to a parent club (a satellite directory such as a "B team" or numbered reserve side) SHALL NOT appear as its own entry in the loaded clubs collection. Its single team SHALL instead be attached to the referenced parent club as an additional team entry, carrying the enclosing league's id.

#### Scenario: A satellite club's id is unreachable as a standalone club after loading
- **WHEN** the source data models a reserve team as a separate club directory with a parent-club reference
- **THEN** looking up that reserve team's id in the loaded clubs collection SHALL fail, and it SHALL instead be found as a team entry inside its parent club

#### Scenario: The folded-in team keeps its original id and carries the enclosing competition's id
- **WHEN** a satellite team is folded into its parent
- **THEN** the resulting team entry SHALL retain the satellite's own id and name, and SHALL be stamped with the league id of the competition it was found in

### Requirement: Named domestic cups and transfer cards resolve onto countries case-insensitively and independently
A country's named domestic cup SHALL be resolved by folding the cup table's country-slug field with the same URL-safe fold applied to the country's own slug, and matching the two. A country's transfer-market card SHALL be resolved by matching the country's trimmed, lowercased code against the transfer table's code field. Neither resolution depends on the other, and either MAY be absent for a given country without affecting the other.

#### Scenario: A country with a cup but no transfer card (or vice versa) loads correctly
- **WHEN** a country's slug matches an entry in the domestic-cup table but its code has no match in the transfer-card table
- **THEN** the country SHALL load with its domestic cup populated and its transfer card left absent

#### Scenario: A cup keyed by display text follows its country through the fold
- **WHEN** the cup table names its country "czech republic"
- **THEN** the cup SHALL resolve onto the country loaded with slug `czech-republic`

### Requirement: Club identity, team, and league lookups by id are O(1) after first use
Once a database entity collection is loaded, resolving a club, sub-team, or league by its numeric id SHALL not require a linear scan of the full collection on repeated lookups.

#### Scenario: Repeated id lookups do not re-scan the full collection
- **WHEN** many club-by-id or league-by-id lookups are performed after the dataset is loaded
- **THEN** each lookup after the first SHALL resolve via a precomputed index rather than scanning every club or league record

### Requirement: A duplicate player record (same id, differing loan presence) collapses to exactly one, favoring the loan-bearing copy

The loader SHALL keep one record per player ID. A loan between distinct identified clubs that runs through or beyond the world opening date SHALL take precedence over a loan that ended earlier, a self-loan or a loanless borrower copy. The chosen record SHALL supply both the owner and the loan terms. Among otherwise equally authoritative records the loader SHALL keep export order and retain the player's original place in the index. A genuine expired loan that is the only evidence of ownership SHALL retain enough information to settle its return.

#### Scenario: A loanee exported twice (once at the parent club with a loan block, once at the borrowing club without one) collapses to a single record retaining the loan

- **WHEN** a player appears under his parent with an active loan and under the borrower without the loan block
- **THEN** the borrower fields one copy and the parent and loan terms come from the parent record

#### Scenario: Two parents name the same borrower

- **WHEN** Pablo Viudez's records name borrower 120939 and loans from club 93 ending 30 June 2026 and club 130849 ending 31 December 2026, and the world opens on 1 August 2026
- **THEN** either input order yields one player at 120939 on loan from 130849 until 31 December, with no opening-day release caused by the discarded record

### Requirement: Players are indexed by the club that physically fields them, not their contractual owner
The loaded player index SHALL group players by the club where they physically play: an on-loan player is indexed under the borrowing club, not the contractual parent club, and the parent club's squad listing SHALL NOT include him.

#### Scenario: A loaned player's parent club does not list him in its squad
- **WHEN** a player record carries a parent club id and an active loan to a different club
- **THEN** querying the parent club's squad SHALL NOT return that player, while querying the borrowing club's squad SHALL

### Requirement: Free agents are indexed separately from any club squad
A player record with no parent club and no loan SHALL be routed into a dedicated free-agent list and SHALL NOT occupy any synthetic or zero-value club bucket.

#### Scenario: A clubless player never appears under a club id of zero
- **WHEN** a player record has no club id and no loan
- **THEN** that player SHALL be retrievable from the free-agent list and SHALL NOT be retrievable via any club-squad lookup, including a lookup for club id 0

### Requirement: The highest supplied player id is discoverable for id-sequence seeding
The loaded player index SHALL expose the maximum player id present across both clubbed and free-agent records, so that any downstream id generator can seed past it and avoid collisions.

#### Scenario: The maximum id spans both clubbed and free-agent players
- **WHEN** the loaded dataset's highest player id belongs to a free agent rather than a clubbed player
- **THEN** the exposed maximum id SHALL still reflect that free agent's id

### Requirement: Country slugs are folded to a URL-safe form at load
Each loaded country's slug SHALL be its source slug transliterated to ASCII and lowercased, with every run of other characters collapsed to a single hyphen and no leading or trailing hyphen. Every resulting slug SHALL be non-empty and contain only `a-z`, `0-9` and `-`. Folding SHALL NOT make two distinct source slugs equal.

#### Scenario: Display-text slugs become URL-safe
- **WHEN** the source data gives the slugs "south africa" and "côte d'ivoire"
- **THEN** the loaded countries carry `south-africa` and `cote-d-ivoire`

#### Scenario: Folding keeps countries distinct
- **WHEN** all countries are loaded
- **THEN** the number of distinct folded slugs equals the number of distinct source slugs

### Requirement: A league group without a declared level loads at level 0
A league group record that omits its level SHALL load as level 0, a regional group. A declared level SHALL be carried unchanged into the runtime league.

#### Scenario: Legacy group record
- **WHEN** a league's group record has no level field
- **THEN** the loaded group's level SHALL be 0

#### Scenario: Ranked group record
- **WHEN** a league's group record declares level 1
- **THEN** the runtime league's group carries level 1

### Requirement: A loan to the owning club is an owned registration

When a source loan names its own nonzero club as borrower, the loader SHALL disregard that loan before assigning the physical registration or interpreting its clauses. The player's valid main contract and any genuine current loan selected from a duplicate SHALL retain their authority.

#### Scenario: A club appears on both sides of a purchase obligation

- **WHEN** the only record places the player on loan from his club to itself with a future fee
- **THEN** that club fields him once as an owned player and carries neither a borrower marker nor a buyout clause from that loan

### Requirement: Staff can be retrieved by employing club independently of players

The loader SHALL expose each staff record once under its recorded employer and support repeated employer lookups without scanning all staff. It SHALL preserve the existing enabled club filter. Staff presence, ID overlap and the `player_staff` flag SHALL leave player identity, registration, loan handling, deduplication and free-agent membership unchanged.

#### Scenario: A staff ID also belongs to a player

- **WHEN** a player on loan and a staff member at another club share an ID, with or without the player-staff flag
- **THEN** the staff lookup by employer returns the appointment once and the player remains with the borrower under the original loan

#### Scenario: A staff member has no matching player

- **WHEN** a flagged staff record has no corresponding player
- **THEN** the appointment remains available and no player is created

#### Scenario: An employer is excluded

- **WHEN** a club's Main league is disabled
- **THEN** its appointments remain in the source collection and are absent from every playable club's roster

### Requirement: The highest staff ID is available before world generation

The loader SHALL expose the maximum staff ID across the entire document independently of the player maximum, including staff whose employers are filtered out. Empty staff input SHALL have no maximum.

#### Scenario: The largest ID belongs to an excluded appointment

- **WHEN** staff IDs 19 and 2000594431 are supplied and the second appointment belongs to an excluded club
- **THEN** the highest supplied staff ID is 2000594431 regardless of the highest player ID
