# database/generators Specification

## Purpose
Defines the procedural generation behavior that fills in players, staff, clubs, leagues, and countries wherever the shipped seed data is absent, thin, or does not cover a given squad slot.

## Requirements

### Requirement: A fresh world always opens at a fixed, reproducible calendar point
New games SHALL open on 1 August 2026 and use that date for player ages, staff generation and initial club finances. A census or replay with an explicit reference date SHALL use that date for generation and open on 1 August of its year.

#### Scenario: A new game starts after the calendar year changes
- **WHEN** a new game is generated in 2027 or later
- **THEN** it SHALL open on 1 August 2026 in the 2026/27 season

### Requirement: The opening world uses the resolved football rules
The generator SHALL use the rules resolved for the loaded database when creating competitions and opening registrations. It SHALL apply documented player and club history before the first registration review.

#### Scenario: Domestic competitions open under different calendars
- **WHEN** two leagues are in seasons with different opening years on the first day of the world
- **THEN** each uses its own opening year to select its rule version, playoff places, discipline and table tiebreaks
- **AND** a configured domestic cup retains the profiles for its own competition

#### Scenario: National competitions have several editions
- **WHEN** the generator builds the initial national competition list
- **THEN** it selects one applicable configuration per competition for the finals year two years after the world's opening season starts
- **AND** the world retains the other editions for later lookups

#### Scenario: The opening squad includes a player with earlier registrations
- **WHEN** a player has documented registration periods, additional citizenship or an approved exception
- **THEN** the generator attaches that evidence to the identified player before reviewing his current registration
- **AND** an absent history supplies no invented prior training or clearance

#### Scenario: A rivalry is supplied for two simulated clubs
- **WHEN** the opening records identify a pair of rivals
- **THEN** each club lists the other exactly once even if one of them already recognised the rivalry

### Requirement: Procedurally generated players never collide in id with seed-supplied players
The procedural id sequence used for generated players SHALL be seeded past the highest id present in the external seed data before any generation begins, and re-seeded past the highest id present anywhere in the fully assembled world after generation completes.

#### Scenario: A generated filler player never reuses a seed-database id
- **WHEN** a club has no seed-supplied players for a given team and the generator fills that team procedurally
- **THEN** none of the generated players' ids SHALL collide with any id present in the seed player database

### Requirement: A club with any seed-supplied players is fully seed-backed at the senior level
When a club has seed-supplied players, all its squads, including U18 and U19, SHALL start with the records assigned to them. A squad with no assigned records starts empty. For a club without seed-supplied players, the academy generator fills its U18 and U19 squads.

#### Scenario: A senior team bucket with no seed records for that type is left empty rather than backfilled
- **WHEN** a club has seed player records but none of them place into a particular senior team type
- **THEN** that team type SHALL end up with zero players rather than being topped up procedurally

### Requirement: Seed-supplied players are placed into a squad primarily by age, with a senior-readiness override
For initial placement the generator SHALL choose the youngest available squad whose age limit the player meets in the opening calendar year, progressing through U18, U19, U20, U21 and U23 to the senior side. A player at least 17 years old whose recorded ability meets the club's senior floor for his position qualifies for initial senior placement. An explicit placement hint takes precedence when the club has the named squad.

When more than three goalkeepers qualify for the first team, the generator SHALL honour explicit first-team placements and fill the remaining goalkeeper roles by recorded current ability. It SHALL assign surplus keepers to an existing adult reserve side, or to the youngest available development side they qualify for on the simulation's opening date. A keeper with no eligible alternative stays with the first team.

#### Scenario: An age-ladder placement is overridden for an ability-proven teenager
- **WHEN** a 19-year-old seed-supplied forward's current ability is at or above the level of his club's established (21+) players at his position, given the club's reputation
- **THEN** he SHALL be placed in the club's senior squad rather than an age-appropriate youth squad

#### Scenario: The age floor holds regardless of ability below the minimum senior-ready age
- **WHEN** a seed-supplied player without an explicit placement is younger than 17
- **THEN** he SHALL be placed by the age ladder alone, never promoted to the senior squad by ability

#### Scenario: An explicit placement hint from the data always wins
- **WHEN** a seed-supplied player record carries an explicit team-type placement hint and the club has a matching squad bucket
- **THEN** he SHALL be placed in that bucket, overriding both the age ladder and the senior-readiness override

#### Scenario: An imported fourth keeper turns 21 just after opening day

- **WHEN** the three first-team jobs are filled, the fourth keeper has no explicit placement, the club has a U20 side and the keeper turns 21 the day after the season opens
- **THEN** an existing adult reserve side receives him first, and a club without one can register him with its U20s on opening day

### Requirement: Procedurally generated squads meet minimum size and position-coverage floors
The generator SHALL cover all four position groups in every procedurally filled squad. It SHALL generate three goalkeepers for a first team and two for each reserve or youth team. A generated first team SHALL have at least 25 players.

#### Scenario: A generated Main squad never falls below 25 players
- **WHEN** a Main team is generated procedurally and the randomised per-bucket counts sum below 25
- **THEN** additional outfield players SHALL be generated until the squad reaches 25

### Requirement: Procedurally generated player roles are distributed across the squad rather than clustered
Each generated player SHALL be assigned a squad role (e.g. Star, Starter, Rotation, Backup, Prospect, Fringe) drawn from a per-position, per-team-type quota so that top-tier roles cannot all land on one position group by chance.

#### Scenario: A Main squad's top roles are not all goalkeepers
- **WHEN** a Main team is generated procedurally
- **THEN** the Star/Starter role allocations SHALL be spread across defender/midfielder/striker buckets according to the team-type's role quota, not concentrated arbitrarily on goalkeepers

### Requirement: A generated player's current and potential ability derive continuously from context
A generated player's current ability SHALL be derived from a blend of team, league, and country reputation, modulated continuously by the player's assigned squad role and age (no hard reputation-tier branching); potential ability SHALL equal current ability plus a role-and-age-aware headroom, with prospects receiving materially more headroom than established stars.

#### Scenario: A young prospect carries a larger ability ceiling than an established veteran of equal current ability
- **WHEN** two generated players share the same current ability but one is assigned the Prospect role at a young age and the other the Starter role at an older age
- **THEN** the prospect's potential ability SHALL exceed the veteran's by a materially larger margin

### Requirement: Procedural generation is not reproducible; seed-record hydration is
Procedurally generated players SHALL draw from an entropy-seeded random stream (not reproducible across runs). Players hydrated from an external seed record SHALL draw from a stream seeded deterministically by that record's id, so the same seed record always hydrates to the same attributes.

#### Scenario: Re-hydrating the same seed record twice yields identical attributes
- **WHEN** the same external player record is hydrated into a player twice (e.g. across two fresh saves)
- **THEN** the resulting skill values, position, and body metrics SHALL be identical both times

#### Scenario: Two procedurally generated players from the same call are not forced identical
- **WHEN** two players are generated procedurally in the same process
- **THEN** their generated attributes SHALL NOT be guaranteed identical, and re-running generation SHALL NOT reproduce the same values

### Requirement: Foreign-player composition of a generated squad follows the best available authority
When filling a team procedurally, the generator SHALL prefer a league-specific foreign-player composition list when the league defines one; otherwise it SHALL derive a composition from the player's country's shipped transfer-market card (import corridors and foreign-player share); a country with neither SHALL fill entirely domestically.

#### Scenario: A country's shipped foreign-player share is honored when no league override exists
- **WHEN** a league has no foreign-player list of its own but its country ships a transfer card naming import corridors and a foreign-player share
- **THEN** the generated squad's expected proportion of foreign-sourced fillers SHALL equal the country's shipped foreign-player share, distributed across corridors in proportion to their weights

### Requirement: Nationality and region influence a generated player's skill profile
A generated player's skills SHALL receive an additive adjustment based on his nationality (or, absent a specific nationality rule, his continental region), reflecting recognizable but non-deterministic national playing-style tendencies. This adjustment MUST NOT make players from the same country identical to one another.

#### Scenario: Players from a country with an authored bias trend toward its profile without collapsing into uniformity
- **WHEN** many players are generated for a country that has an authored skill bias
- **THEN** the biased skills SHALL trend higher (or lower) on average than an otherwise-identical unbiased population, while individual players SHALL still vary from each other

### Requirement: A generated Main team always has exactly one manager and a viable backroom

A newly generated Main team SHALL start with exactly one permanent manager and a non-empty operational backroom scaled by team reputation. The generator SHALL retain every confirmed appointment, give the senior seat to a confirmed senior manager when present and generate only the shortfall against each role's normal staffing target. A team with no confirmed appointments SHALL use the existing procedural staffing rules. Non-Main appointments SHALL never create an additional senior or caretaker manager seat.

#### Scenario: Even the smallest generated club fields a manager and support staff

- **WHEN** a Main team is generated for a club of minimal reputation
- **THEN** its staff include exactly one manager and at least a minimal operational backroom

#### Scenario: A youth or reserve team never gets a second manager

- **WHEN** a non-Main team is generated with a recorded manager
- **THEN** the person keeps the recorded title and serves in a youth or coaching role without receiving a senior or caretaker manager seat
- **AND** the same rule applies if the person has to be placed with Main because no secondary squad exists

#### Scenario: The backroom is partially staffed

- **WHEN** the club has a confirmed senior manager and one coach for two coaching places
- **THEN** the generator keeps both people, adds one coach and generates no additional manager

#### Scenario: More than one unqualified senior manager

- **WHEN** multiple appointments claim the senior manager position
- **THEN** the latest recorded start wins the seat, preferring a known start over a missing one and the lowest staff ID on a tie
- **AND** the other appointments remain employed in coaching roles

### Requirement: Every generated Main team fields a goalkeeping coach

Every Main team SHALL start with at least one goalkeeper coach regardless of reputation. It SHALL keep all recorded goalkeeper coaches and generate exactly one if none is present.

#### Scenario: A minimal-reputation club still has a goalkeeping coach

- **WHEN** a Main team is generated for a club at the lowest reputation tier with no recorded goalkeeper coach
- **THEN** the generated staff include exactly one goalkeeper coach

#### Scenario: A club has multiple confirmed goalkeeper coaches

- **WHEN** Arsenal has two confirmed senior goalkeeper coaches
- **THEN** both appear on Main and the generator adds no further goalkeeper coach there

### Requirement: Scout market knowledge is seeded from the club's country's own trade patterns
A generated scout SHALL start with full knowledge of his employing club's home country and, when the country ships a transfer-market card, partial knowledge of a reputation-scaled number of foreign markets sampled from that country's import corridors (rather than generic regional knowledge). Countries without a shipped card fall back to a region-level corridor table.

#### Scenario: Scouts at clubs in different countries start knowing different foreign markets
- **WHEN** two clubs in different countries with different shipped import corridors each generate a scout
- **THEN** the two scouts' seeded foreign market knowledge SHALL reflect their respective countries' own import corridors, not a shared generic list

### Requirement: A hydrated player's visible ability agrees with his recorded ability

A player hydrated from a seed record with a recorded CA SHALL have attributes whose position-weighted score equals that
CA, or stays within the 6-point import tolerance of it when recorded attributes make the exact value unreachable. The
skill-derived CA SHALL never exceed the player's resolved PA.

#### Scenario: A record without attributes, anywhere on the scale
- **WHEN** records for any primary position and any CA from 1 to 200 are hydrated with PA equal to CA
- **THEN** each player's stored CA, his skill-derived CA and his PA all equal the recorded CA

#### Scenario: The drift allowance meets the potential ceiling
- **WHEN** a record's attributes would score above its CA and its PA equals its CA
- **THEN** the hydrated profile is fitted so its skill-derived CA does not exceed that PA

### Requirement: Partial attribute records keep their recorded values and plausible gaps

When a seed record carries only some attributes, the procedurally generated profile SHALL first be fitted to the
recorded CA, and the recorded values SHALL then be laid over it. Generated slots SHALL flex only within ×0.8..1.25 to
close any remaining gap. Recorded values SHALL move only when the gap left exceeds the import tolerance. In that case
the whole unflexed profile SHALL be scaled to the edge of the tolerance, so the record keeps its shape.

#### Scenario: An elite keeper recorded without most technical attributes
- **WHEN** a CA 178 goalkeeper is hydrated from a record that omits corners, crossing, finishing, long shots, long
  throws, marking and tackling
- **THEN** none of those unrecorded attributes collapses to the bottom of the scale, his recorded one-on-ones stays
  within 0.2 of its recorded value, and his CA is 178

#### Scenario: Missing slots can absorb the gap
- **WHEN** a record's gap to its CA can be closed by its missing slots within the flex band
- **THEN** the hydrated player scores exactly that CA, and every recorded value is unchanged

### Requirement: An unspecified recorded ability is derived, not stored

A seed record whose CA is 0 SHALL be treated as unspecified. The hydrated player's CA, and the reputation derived from
it, SHALL come from his generated skills. The hydrated player's CA SHALL NOT be stored as 0.

#### Scenario: A record with CA 0
- **WHEN** a record with CA 0 is hydrated
- **THEN** the player's stored CA equals his skill-derived CA, and his derived reputation uses that value

### Requirement: Resolving a potential band never rerolls the current player

A negative (scouting-band) PA SHALL be resolved from a random stream separate from the one that generates the
player's attributes and personality. Changing only a record's PA SHALL leave his current attributes and personality
unchanged.

#### Scenario: The same record with a fixed PA and with a PA band
- **WHEN** one record is hydrated once with a fixed PA and once with a negative PA band
- **THEN** both hydrations produce identical outfield and goalkeeping attributes and identical professionalism

### Requirement: A generated player's ability by age follows his position's maturation

The age modulation of a procedurally generated player's current ability SHALL follow the share of ability his
position's maturation families hold at his age:
- up to his peak, relative to the outfield reference the generator's age curve is set on;
- past his peak, the share that development's ageing leaves a regular of his position at that age.

A generated keeper SHALL therefore reach his peak share later, and hold it longer, than a generated outfielder. Up to
his peak, a generated outfield player's ability by age SHALL move by no more than 0.03 of his role's full value from
the generator's own age curve. A generated veteran's share SHALL be within 0.03 of the share a developed regular of
the same age and position holds of his peak.

#### Scenario: A 22-year-old keeper trails a 22-year-old striker
- **WHEN** a keeper and a striker of the same role, team and age 22 are generated many times
- **THEN** the keepers hold a smaller share of their role's full ability than the strikers

#### Scenario: A 34-year-old keeper outlasts a 34-year-old striker
- **WHEN** a keeper and a striker of the same role, team and age 34 are generated many times
- **THEN** the keepers hold a larger share of their role's full ability than the strikers

#### Scenario: A generated 35-year-old is still a footballer
- **WHEN** outfield players of every role are generated at age 35 many times
- **THEN** their mean ability is between 0.85 and 0.95 of their role's full value

#### Scenario: Outfield generation barely moves
- **WHEN** outfield players of every role are generated at every age from 17 to 30
- **THEN** his position's maturation moves the mean ability at each age and role by no more than 0.03 of the role's
  full value from what the generator's age curve alone gives

### Requirement: A generated player's age follows his squad role

A procedurally generated player's age SHALL be drawn from the shipped database's age distribution of real seasons for
his position kind and the appearance band his squad role stands for:
- a Star or Starter: 30 or more appearances;
- a Rotation player: 10 to 29;
- a Backup or Fringe player: 1 to 9;
- a Prospect: the team type's youngest ages.

Every draw SHALL stay within the team type's age range.

#### Scenario: Generated first-choice keepers are mostly in their mid-twenties
- **WHEN** many Main teams are generated procedurally
- **THEN** the median age of their Starter-role keepers is between 24 and 28, and no more than 15% of them are 20 or
  younger

#### Scenario: Backups are younger and wider-spread than starters
- **WHEN** many Main teams are generated procedurally
- **THEN** the median age of their Backup-role keepers is below the median age of their Starter-role keepers

### Requirement: A generated keeper's goalkeeping attributes follow the goalkeeping maturity curve

A procedurally generated or seed-hydrated keeper's generated goalkeeping attributes SHALL be shaped by the goalkeeping
family's maturity at his age, the curve that sizes development ceilings, rather than by a separate age table. The fit
to his target or recorded ability SHALL still apply afterwards.

#### Scenario: The generator and the ceilings agree on a keeper's age
- **WHEN** a keeper is generated at 20 with no recorded attributes
- **THEN** the goalkeeping share used to shape his attributes is the goalkeeping maturity at his age, the same value
  his development ceilings read

### Requirement: An imported club registration survives a missing employment record

When the database identifies a simulated club as a player's employer and omits the main contract block, the generator SHALL supply a finite contract active on the world opening date with a positive annual wage appropriate to the player and club. The same record and opening date SHALL produce the same terms. An inferred parent contract SHALL cover any current loan. An explicit source contract SHALL keep its recorded expiration, and a genuinely unattached player SHALL enter the free-agent pool.

#### Scenario: Current employment has no stated terms

- **WHEN** the same Betis player is imported twice for the same opening date with no contract block
- **THEN** both worlds open with identical wages and expiry for him at Betis, and the first expiry sweep records no departure on account of the omitted block

#### Scenario: The source supplies an expiry before opening

- **WHEN** a non-loaned player's recorded employment ended before opening and no later agreement exists
- **THEN** he goes through ordinary contract expiry and can enter free agency with the natural-expiry reason

#### Scenario: A free agent and a loanee both lack main terms

- **WHEN** one record has no club or loan and another has a simulated owner and a current loan to a different club
- **THEN** the first player opens unattached and the second opens only at the borrower, with employment at his parent covering the spell

### Requirement: Missing ratings form a plausible profile at the recorded ability

A new world SHALL limit extreme differences among estimated technical skills for the player's age, ability and exact position. It SHALL retain individual variation and distinct role strengths. It SHALL respect the existing CA fit, recorded-value protection, potential limit, age caps where applicable, and independent potential draw. A low supplied value SHALL NOT by itself trigger replacement or an upward adjustment. Player IDs SHALL NOT select exceptions to these rules.

For the following opening checks use 1 August 2026, seed 17 and the reference database identified by the development census. Define a key skill by a scoring weight above the arithmetic mean of the positive weights for the exact primary position. The key technical range is the maximum minus minimum raw rating across present key technical skills. Count source coverage over the 36 lasting outfield fields before filling missing values.

#### Scenario: An attacking midfielder with one supplied rating
- **WHEN** record 2000588349 opens at age 16 with CA 90, PA band −7, Determination 15 and equally rated AML, AMR and ST in that order
- **THEN** the primary position remains AML, stored and scored CA are both 90, resolved PA is 123 and Determination remains 15
- **AND** Crossing remains above Dribbling by at least 1 and at most 7 raw points, Crossing is below 17 and Dribbling is at least 9

#### Scenario: A complete central midfielder has two unusual ratings
- **WHEN** record 2000241044 opens with all 36 lasting outfield attributes supplied, recorded CA 128 and PA band −8
- **THEN** all 36 ratings retain their source values, including Marking 4, Long Throws 5, Tackling 7 and Technique 16
- **AND** the MC profile scores 133 within the existing tolerance, stored CA is 128 and resolved PA is 152

#### Scenario: A high estimate comes beside a supplied speciality
- **WHEN** a young player has a supplied Crossing of 18 and several missing values that can absorb the CA difference within their permitted range
- **THEN** Crossing remains 18 and only missing values move to meet the recorded ability
- **AND** if the remaining difference instead requires the existing whole-profile correction, that correction retains its existing tolerance and PA limit

#### Scenario: Repeating world creation
- **WHEN** the same source, date and ID are imported twice, or only the PA band changes without constraining the fit
- **THEN** the opening ratings, personality and body metrics agree, and no new variation comes from future potential
- **AND** missing CA still derives from the completed skills, readiness remains separate and absent keeper skills remain absent

### Requirement: Generated variety survives calibration against complete profiles

The opening comparison SHALL use fixed players and raw scores. It SHALL reduce extreme estimates without suppressing specialities. The comparison SHALL distinguish recorded, estimated and wholly procedural profiles. A missing reference population SHALL be reported as unverified.

#### Scenario: Young outfielders at comparable recorded ability
- **WHEN** the reference opening includes the same outfielders aged 15–18 with recorded CA 80–100 inclusive
- **THEN** among the 715 with zero or one supplied field, at most 5% have any estimated technical rating of 18 or higher, at most 5% have a key technical range of at least 10 and the median range is between 2 and 5.5 inclusive
- **AND** among the 951 with 2–35 supplied fields, at most 5% have an estimated technical rating of 18 or higher, with supplied high ratings counted separately
- **AND** the 307 complete controls retain their original import results

#### Scenario: A known profile is hidden for comparison
- **WHEN** the reference world's complete outfield records with IDs divisible by five are imported again with all playing ratings except Determination hidden, preserving other inputs
- **THEN** the mean absolute error against hidden key technical ratings is lower than the original generator's for ages 15–18 at recorded CA 80–100
- **AND** for ages 20–29 at recorded CA 125–155 the error increases by no more than 0.10 raw points, averaging first within each player then across players in each cohort

#### Scenario: Mature specialists and generated squads
- **WHEN** the existing 50 CA 150, PA 155 striker records without ratings are imported at the reference date
- **THEN** their mean highest lasting outfield skill exceeds 16.5 and the mean difference between each player's best and average lasting skill exceeds 3
- **AND** procedurally filled squad players retain their role and age constraints, country tendencies and variation, including the age ceiling when it prevents a young player reaching the requested CA

### Requirement: Each playable staff appointment belongs to one squad

On world creation every appointment for an enabled club SHALL appear exactly once with its supplied ID at that club. An available explicit team type hint SHALL take priority over the stated squad, then an exact squad match SHALL take priority over a fallback. Unqualified posts SHALL go to Main. Missing youth sides SHALL use the nearest available youth age limit, preferring the older side on ties. Missing reserve sides SHALL use Reserve, B, Second or the oldest available youth side in that order. A youth post without any youth side SHALL use an available reserve side in the same order. Main SHALL be the final fallback.

#### Scenario: Explicit assignment takes priority

- **WHEN** a record names U21 and explicitly points to an existing B team
- **THEN** only the B team lists that person and the parent club remains the employer

#### Scenario: The club fields a different age group

- **WHEN** Arsenal has Main, U20 and U18 teams, and the database assigns managers to the first team, U21 and U18
- **THEN** the senior appointment belongs to Main, the U21 appointment to U20 and the U18 appointment to U18
- **AND** the U21 appointment retains its recorded squad designation

#### Scenario: Generated staff cannot collide with imported people

- **WHEN** world construction fills vacancies or a club hires newly generated staff during play
- **THEN** each generated staff ID is unique among staff and greater than every staff ID supplied in the database
- **AND** imported people retain their IDs and imported origin when they change clubs

### Requirement: Imported staff keep their identities, titles and recorded strengths

The game SHALL support all 25 supplied positions, preserve the original job title for the appointment and assign existing game duties to each person. It SHALL retain names, nationality, supplied birthday, personal traits and directly representable professional ratings. A single goalkeeping rating SHALL apply to all three keeper coaching skills. For a fixed record, club and opening date, missing personal details, ratings and terms SHALL be reproducible. Generated values SHALL leave supplied ratings intact. Imported scouts SHALL receive the same employer-based market coverage rules as generated scouts.

#### Scenario: A real manager takes charge

- **WHEN** the supplied Arsenal appointment for Mikel Arteta opens on 1 August 2026
- **THEN** staff ID 6701089 is Arsenal's senior manager, born 26 March 1982, with nationality ID 796
- **AND** his people management is 16, motivation 19, tactical knowledge 17 and each keeper coaching skill 1

#### Scenario: A title has no dedicated game role

- **WHEN** a doctor, a performance analyst and a set piece coach join their recorded club
- **THEN** they retain their respective titles while serving as a physio, data analyst and coach respectively

#### Scenario: A sparse record is loaded twice

- **WHEN** the same scout with no birthday and only a recorded judging ability opens twice under the same conditions
- **THEN** both simulations use the same inferred birthday and professional ratings, keep the supplied judging ability and give the scout full knowledge of the employer's country

### Requirement: Every confirmed appointment starts active

The game SHALL treat confirmed staff at playable clubs as employed on opening day even when a recorded start is later. It SHALL keep a positive supplied annual wage and every expiration strictly after opening. It SHALL assign an estimated positive annual wage when missing or zero and use 30 June of the following year when the expiry is absent or on or before opening. These adjustments SHALL apply only at initial staff import. Normal contract expiry SHALL apply after that.

#### Scenario: A future start and a valid expiry

- **WHEN** Arteta's contract starts 7 October 2026 and expires 30 June 2030, and the world opens on 1 August 2026
- **THEN** he is already employed on 1 August with an annual wage of 19,500,000 and expiry of 30 June 2030

#### Scenario: Missing, expired and same-day terms

- **WHEN** a world opens on 1 August 2026 with staff whose contracts have no expiry, ended in 2025 or end on opening day
- **THEN** all three are employed through a replacement term expiring 30 June 2027, with positive annual wages
- **AND** the first expiry check keeps them employed and the replacement term can expire normally
