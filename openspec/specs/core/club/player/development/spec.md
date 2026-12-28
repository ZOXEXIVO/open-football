# core/club/player/development Specification

## Purpose
Defines how a player's attributes change, in one place: the profile he grows toward, per-attribute ceilings from
his potential, his age and the football he has banked, the work sessions and matches do, what age and idle weeks
take back, and the record of every change by source.

## Requirements

### Requirement: Development ceilings read maturity as a share of ability

The ordinary ceiling for each attribute SHALL be the player's blueprint weight for that attribute multiplied by a base level. That base level SHALL be the level at which his blueprint scores `held_share × PA` for his position. The held share SHALL start from the maturity of the attribute's family at his fractional age, read at his own pace of maturing. Experience earned in well-prepared appearances SHALL be able to bring that family toward maturity sooner, up to full maturity. The system SHALL then reduce the share by the family's match-only share in proportion to the football he has not banked.

For an existing technical skill, goalkeeping skill or mental skill listed below that starts above the ordinary ceiling in a developing profile, the system SHALL also account for the player's starting level. Where his potential and mature profile allow improvement, subsequent maturation and banked football SHALL open room above that starting level without requiring the ordinary ceiling to catch up first. The adjustment SHALL be bounded by the player's own mature target and converge with the ordinary ceiling at full maturity and full football. It SHALL preserve the advantage of banked football. A player's registration, transfer, loan, birthday or season rollover SHALL NOT reset his starting level.

Once decline begins, each attribute's ceiling SHALL carry that attribute's own retention at his care, in place of its family's mean. A ceiling for a present attribute SHALL be clamped to 1..20. A ceiling change alone SHALL NOT change a technical, goalkeeping or mental skill. An absent attribute SHALL stay absent.

The eligible mental skills SHALL be Anticipation, Composure, Concentration, Decisions, Off the Ball, Positioning, Teamwork and Vision. The adjustment SHALL preserve the player's own order of strengths within the family when setting targets. Aggression, Bravery, Determination, Flair, Leadership and Work Rate SHALL retain their existing sources of learning and SHALL receive no extra opening or practice allowance.

When a key judgement skill starts low and has a small positive gap to its mature target, suitable football SHALL open more of that gap during development, including when the opening skill is at or below the ordinary ceiling. This extra access SHALL taper away for strong openings and wide gaps. It SHALL preserve the mature target, individual timing, the advantage of relevant appearances and the distinction between practice and match limits. It SHALL provide no extra room without banked football and no skill increase without work.

#### Scenario: A teenager's mind trails his peak
- **WHEN** ceilings are computed for a PA 180 central midfielder who is a regular starter, at 17½ and at 28½
- **THEN** his decisions ceiling at 17½ sits at least 4 points below the ceiling at 28½

#### Scenario: Roles reach their potential alike
- **WHEN** careers of every outfield role develop under identical conditions
- **THEN** each role ends close to the same share of its PA, because each player's ceilings are sized to his own blueprint and his position's scoring weights

#### Scenario: A young keeper already handles better than his age curve predicts
- **WHEN** a 20-year-old keeper starts with handling 14, an ordinary ceiling below 13, a mature handling target above 14 and room within his potential
- **THEN** his opening handling stays 14
- **AND** a season of regular fitting football and handling drills can raise it while the ordinary ceiling is still below 14

#### Scenario: A transfer cannot renew an initial advantage
- **WHEN** identical young defenders receive the same dated work and football, and one changes club and returns on loan with no change of position or training focus
- **THEN** their technical and eligible mental ceilings and skill changes agree within rounding throughout both moves

#### Scenario: A mature specialist with no remaining room
- **WHEN** a skill already meets or exceeds its mature target and the player continues to practise it
- **THEN** the adjustment gives no further growth and does not cut the skill

#### Scenario: The keeper reads play better than the ordinary age limit suggests
- **WHEN** a fit 20-year-old keeper opens with Decisions 12, an ordinary limit below 12, a mature target of 14 and at least 15 ability points in reserve, and plays 34 full matches at their level with weekly Decisions work
- **THEN** Decisions stays 12 at creation and gains at least 0.10 over the year even if the ordinary limit remains below 12
- **AND** an identical keeper without work stays at 12 despite any change to the limit

#### Scenario: A winger learns when to make a run
- **WHEN** a young winger with Off the Ball at 6.6 and a mature target of 7.4 has progressed partway from opening to maturity and regular fitting appearances have opened additional room
- **THEN** the match limit for that key skill is higher than with the same opening, age and no football, and remains at or below 7.4
- **AND** a relevant drill can consolidate a portion of that earned room, never the entire extra match allowance

#### Scenario: A full season out
- **WHEN** a young player with room in all 14 mental attributes spends a year with no sessions, matches or mentoring
- **THEN** all 14 mental ratings stay unchanged, even if his development limits rise
- **AND** a birthday, promotion or return to training grants no accumulated mental points

### Requirement: Matches open the last share of each age

Each maturation family SHALL have a match-only share of its maturity, and speed SHALL have none. The shares SHALL be
fitted against the shipped database:
- a regular starter SHALL reach his position group's real ability-by-age spread (see "Careers track the real
  ability-by-age spread");
- a player who never plays SHALL finish near its weakest tenth.

A player SHALL be held below his age's full share by that fraction, in proportion to the football he has not banked
(see "Football is banked for a career, by how well it fits him"). A player whose football is fully banked SHALL reach
the full share.

#### Scenario: A regular starter against a squad player who only trains
- **WHEN** two otherwise identical players develop from 17 to 28, one starting every week and one never playing
- **THEN** at 28 the one who never played holds at least 0.10 of his potential less if he is an outfielder, and at
  least 0.15 less if he is a keeper

#### Scenario: A career without a match
- **WHEN** an outfielder of median character at an average club trains from 17 to 28 and never plays
- **THEN** his CA/PA at 28 is between 0.65 and 0.82

#### Scenario: A regular who loses his place
- **WHEN** a player whose attributes sit on his regular's ceilings stops playing
- **THEN** his ceilings do not fall, and none of his attributes is reduced by it

#### Scenario: A month on the bench does not undo two seasons
- **WHEN** a player who has started every week for two seasons plays no minutes for 30 days
- **THEN** the football he has banked is unchanged, and so are his ceilings apart from what his age moves

#### Scenario: A keeper needs football more than an outfielder
- **WHEN** a keeper and a central midfielder of the same PA each develop from 19 to 23, once as weekly starters and
  once never playing
- **THEN** at 23 the keeper's gap in CA/PA between the starter and the unused career is larger than the midfielder's

### Requirement: Ceilings gate growth and never cut

An attribute already above its ceiling SHALL keep its value and SHALL NOT gain further until the ceiling rises past it.

#### Scenario: A prodigy above his age ceiling
- **WHEN** a 17-year-old's decisions already exceed his age ceiling
- **THEN** the development tick and training leave his decisions at their current value rather than lowering them

### Requirement: Maturation curves are continuous in age

The maturity of each family SHALL be a function of fractional age that runs between the family's knots along a
monotone cubic, its slope continuous everywhere and flat at the first and last knot, and holds level outside them. No
family's maturity SHALL move by more than 0.002 in any one week between ages 14 and 37. The following ordering SHALL
hold:

- mental maturity trails physical maturity through the late teens
- speed arrives before strength
- speed declines before the mind does
- keepers' goalkeeping maturity peaks latest

#### Scenario: A week never moves a ceiling by a step
- **WHEN** maturity is sampled at every week from age 14 to 37 for every family
- **THEN** no consecutive pair of weeks differs by more than 0.002

#### Scenario: Maturity rises without dips through development
- **WHEN** maturity is sampled every quarter-year from 15 to 28 for the families that grow through that span
- **THEN** it never decreases

### Requirement: The development rating reads league and cup games together

The rating multiplier SHALL use the player's regressed average rating over league and cup games combined, with the
combined count of official games.

#### Scenario: A youngster blooded only in the cups
- **WHEN** a player has official appearances only in cup competitions
- **THEN** his development rating comes from those cup ratings rather than being read as zero

### Requirement: Careers track the real ability-by-age spread

Seeded whole-career simulations, run through the full daily pipeline, SHALL satisfy the following:

- a career is a pure function of its inputs
- CA never exceeds PA, and attributes stay on the 1..20 scale for twenty seasons
- a regular starter of median character at a mid-table club ends every season between his position group's database
  lower and upper quartiles for his age: keepers from 22 to 30, and defenders, midfielders and forwards from 21 to 29,
  each against its own group's spread
- growth slows season by season without stalling
- the best environment and character reach the top of the real spread, and the worst reach its weakest tenth
- outfielders peak in their late twenties and keepers later
- veterans hold the share of their peak that "Age takes a share of what a player has, pace first" bounds
- keepers outlast outfielders, and more professional players age better

#### Scenario: A typical career at 24
- **WHEN** a PA 150 outfield regular starter of median character at an average club reaches 24
- **THEN** his CA/PA sits between his position group's database 25th and 75th percentiles for 24-year-olds (defenders
  0.810 and 0.891, midfielders 0.814 and 0.891, forwards 0.825 and 0.906)

#### Scenario: A typical keeper career at 24
- **WHEN** a PA 150 regular starting keeper of median character at an average club reaches 24
- **THEN** his CA/PA sits between the database's keeper 25th and 75th percentiles for 24-year-olds (0.767 and 0.862)

#### Scenario: A young regular keeper is not ahead of the real ones
- **WHEN** a PA 150 regular starting keeper of median character at an average club reaches 22
- **THEN** his CA/PA sits below the database's keeper 90th percentile for 22-year-olds (0.819)

### Requirement: A world's keepers break through on the real timetable

A seeded multi-season world run SHALL satisfy the following from its third season on:

- keeper seasons with 30 or more league appearances SHALL have a median age between 24 and 28 (database: 26)
- no more than 15% of them SHALL belong to keepers aged 20 or younger (database: 11.2%)
- between 15% and 32% of them SHALL belong to keepers aged 22 or younger (database: 23.9%)
- outfield seasons with 30 or more league appearances SHALL keep a median age between 23 and 26 (database: 24)

Among keepers aged 17 or younger when the world starts who reach a 30-appearance league season within ten seasons,
the median age of the first such season SHALL be between 21 and 24 (database: 22).

#### Scenario: Regular keepers are mostly in their mid-twenties
- **WHEN** a world is run for five seasons and its keeper seasons with 30 or more league appearances are counted from
  the third season on
- **THEN** their median age is between 24 and 28 and no more than 15% belong to keepers aged 20 or younger

#### Scenario: A young keeper's first full season comes in his early twenties
- **WHEN** a world is run for ten seasons and every keeper aged 17 or younger at its start is followed
- **THEN** among those who reach a 30-appearance league season, the median age of the first one is between 21 and 24

### Requirement: A player's attributes change only through his own development

After a player is created, his technical, mental, physical and goalkeeping attributes SHALL change only through his
own development. Training sessions, academy sessions, matches and mentoring SHALL report what happened, and his
development SHALL decide what changes. Match readiness is a condition, not an attribute, and is outside this rule.

#### Scenario: The academy and a youth squad are one rule
- **WHEN** two identical 16-year-olds do the same session at the same quality, one in an academy and one in a youth
  squad
- **THEN** their attributes change by the same amounts

#### Scenario: Nothing else writes an attribute
- **WHEN** the source of every module other than the player's development, the generators and profile fitting is
  checked
- **THEN** none of it assigns a player's attribute

### Requirement: A player grows into his own profile

Each player SHALL have a blueprint of individual mature targets based on the relative strengths of his opening profile. Together, the unfocused targets SHALL be sized to his potential for his position under the existing projection tolerance. His ceilings and growth SHALL follow his personal blueprint. Players at the same position SHALL retain their distinct profiles.

An individual training plan SHALL tilt the profile toward its attribute by a bounded amount within the remaining share of the affected skill group. Other groups' targets, limits and unused potential SHALL stay unchanged by the choice of plan. Starting, changing or removing a plan SHALL NOT grant points.

#### Scenario: The blueprint is worth his potential
- **WHEN** a profile sitting on every target of a player's blueprint is scored for his position
- **THEN** it scores within 1 point of his potential

#### Scenario: A winger stays a winger
- **WHEN** a right winger whose crossing is above his finishing at 18 develops to 29 as a regular
- **THEN** his crossing is still above his finishing

#### Scenario: A full-back does not become a centre-back
- **WHEN** a PA 150 left-back who starts at 18 with crossing 12 and heading 10 develops to 29 as a regular
- **THEN** his heading is still below his crossing, and none of his marking, tackling and positioning has reached 20

#### Scenario: Targets keep his order
- **WHEN** a player's blueprint is built
- **THEN** within each attribute family its targets stand in the order of his attributes

#### Scenario: Two centre-backs stay different
- **WHEN** two centre-backs of the same potential develop from 18 to 28 under the same conditions, one starting 3
  points quicker and the other 3 points better in the air
- **THEN** at 28 the first is still at least 2 points quicker and the second at least 2 points better in the air

#### Scenario: Character is not a position's
- **WHEN** a winger whose aggression and bravery are his two lowest mental attributes at 18 develops to 29
- **THEN** they are still his two lowest mental attributes, apart from any that started within one point of them

#### Scenario: A specialty plan polishes its skill
- **WHEN** a player with group and individual room follows an effective individual plan for one attribute for a season
- **THEN** that attribute ends higher than it would have without the plan, and his ability does not exceed his
  potential

#### Scenario: A dribbling plan leaves the mind and body alone
- **WHEN** a winger begins an individual Dribbling plan, switches to a mental plan and then ends it without intervening work
- **THEN** the first plan can tilt only his technical targets and the second only judgement
- **AND** his unfocused targets return, his physical peaks never change and all remaining group amounts match the starting amounts

### Requirement: Attributes grow from the work done on them

The only sources of an attribute increase SHALL be sessions that practise it, match football in a position that uses it, physical maturation of a growing body for physical and explosive attributes, and an actual mentoring interaction for Determination. Mentoring SHALL only affect Determination among the visible skills. Its signed change SHALL respect the player's present attributes, the 1–20 scale and potential. A positive change SHALL respect remaining room and neither direction SHALL overshoot the mentor's value.

Work SHALL count for more at a more plastic age, from a better session, and for a more professional, more ambitious
and fresher player. Work SHALL be measured against the player’s own skill range. The pace of improvement under sustained excellent work SHALL depend on remaining ability as specified below.
Growth SHALL slow as an attribute nears its ceiling and stop at it. An attribute a player does not have (zero) SHALL
stay absent.

#### Scenario: A player with no club
- **WHEN** a 22-year-old without a club spends a year with no session and no match
- **THEN** none of his technical or mental attributes rises

#### Scenario: What the squad trains matters
- **WHEN** two identical defenders train for a season, one with his unit's defending sessions and one without them
- **THEN** the first ends the season with higher tackling and marking

#### Scenario: Better coaching, more growth
- **WHEN** two identical 19-year-olds below their ceilings do the same sessions for a season, one under a coach of 17
  and one under a coach of 6
- **THEN** the first gains more

#### Scenario: A regular's growth has named sources
- **WHEN** a regular develops from 18 to 24
- **THEN** sessions and matches together account for at least three quarters of his attribute growth, and each of them
  for at least a quarter

#### Scenario: An outfielder's goalkeeping stays absent
- **WHEN** an outfielder whose goalkeeping attributes are zero trains for a season
- **THEN** they are still zero

#### Scenario: A mentor shapes determination
- **WHEN** a compatible mentor with higher Determination helps a player with room to improve it
- **THEN** the actual gain is positive and recorded exactly once under mentoring, with zero minutes or practice added
- **AND** a later influence toward a lower value records the actual negative change, leaving unrelated skills untouched

#### Scenario: A capped or missing skill
- **WHEN** mentoring would increase an absent Determination or push skill-derived current ability above potential
- **THEN** the absent attribute remains absent and only an affordable change to a present attribute may be recorded

### Requirement: Football is banked for a career, by how well it fits him

Every match SHALL add to the football a player has banked, for each maturation family, in proportion to:
- his minutes;
- how well the match's standard of football fits his own standard: most for football near his standard or a little
  above it, less for football far above it, and least for football far below it;
- how plastic he is at his age, so the same football banks less the older he is.

Banked football SHALL NOT fade and SHALL NOT change when he changes club. Friendlies, youth-league and reserve-league
games SHALL be credited by the same rule, on their own standard. Academy sessions SHALL bank the games they contain at
the academy's standard.

#### Scenario: A loan beats the youth side once he has outgrown it
- **WHEN** a PA 160 prospect whose standard is above his club's youth league spends the seasons from 18 to 21 in one of
  three ways: starting on loan for a senior side whose football fits him, starting for the youth side, or unused in
  the first team
- **THEN** at 22 the loan leaves him at least 0.02 of his potential above the youth side and at least 0.05 above the
  bench

#### Scenario: Youth football suits a boy
- **WHEN** a 16-year-old plays a season in a youth league whose standard is close to his own
- **THEN** his football is banked at the full rate for his age

#### Scenario: Overmatched
- **WHEN** a 16-year-old plays senior football far above his standard
- **THEN** each minute banks less than a minute of football at his own standard

#### Scenario: A loan leaves its mark
- **WHEN** a player returns to his club after a season on loan
- **THEN** his banked football is what it was on the last day of the loan

#### Scenario: A lifetime of youth football
- **WHEN** a player plays only youth-league football from 17 to 28
- **THEN** at 28 he holds at least 0.06 of his potential less than a senior regular under the same conditions

### Requirement: Football missed young is only partly made up

A player who plays little while his families are maturing SHALL end below a player who played throughout, and SHALL
recover part of the difference, not all of it, once he plays.

#### Scenario: Bench years cost
- **WHEN** two identical prospects become first-team regulars at 22, one after four seasons as a regular elsewhere and
  one after four seasons unused
- **THEN** at 26 the second is still at least 0.02 of his potential below the first

#### Scenario: Eight lost years
- **WHEN** an outfielder plays no match until 25 and starts every week from then on
- **THEN** at 30 he is at least 0.04 of his potential below a regular since 17, and at least 0.03 above a player who
  never played

### Requirement: Potential is reached alike at every level, and rarely in full

Under identical conditions, players of different potential SHALL hold the same share of their potential at each age. A
regular of median character at an average club SHALL peak between 0.90 and 0.96 of his potential.

#### Scenario: A low and a high potential
- **WHEN** a PA 90 and a PA 180 regular develop from 17 to 35 under identical conditions
- **THEN** their CA/PA differ by no more than 0.03 at any age from 21 to 35

#### Scenario: An ordinary regular's peak
- **WHEN** a PA 150 regular of median character at an average club reaches his best season
- **THEN** his CA/PA is between 0.90 and 0.96

### Requirement: Age takes a share of what a player has, pace first

Past an attribute's decline age, a player SHALL lose each week a share of that attribute's level, not a fixed number
of points. The share SHALL depend on the attribute and his age, fitted to the shipped database's attributes by age:
- pace and acceleration go first and furthest;
- agility and stamina follow;
- strength, jumping, balance and technique barely move;
- no mental attribute falls before 34.

Natural fitness and professionalism SHALL slow the loss. A player's position SHALL NOT change it.

#### Scenario: A regular from 29 to 35
- **WHEN** a PA 150 outfield regular of median natural fitness and professionalism ages from 29 to 35
- **THEN** his pace and his acceleration each fall by 2 to 4 points, his agility and his stamina each by 1 to 3, his
  strength, jumping and balance each by no more than 1, each technical attribute by no more than 1, and no mental
  attribute falls

#### Scenario: Ability at 35
- **WHEN** a regular reaches 35
- **THEN** an outfielder holds between 0.85 and 0.95 of his peak CA, and a keeper at least 0.93

#### Scenario: No attribute collapses
- **WHEN** a player reaches 38
- **THEN** none of his attributes is below half its highest value

#### Scenario: The same share at every potential
- **WHEN** a PA 90 and a PA 180 regular reach 35 under identical conditions
- **THEN** the shares of their peak CA they hold differ by no more than 0.03

#### Scenario: A professional ages better
- **WHEN** two identical regulars reach 35, one with natural fitness and professionalism of 18 and one with 6
- **THEN** the first holds more of his peak CA

### Requirement: Time passes for a player who is not working

The weekly development SHALL run for every player, whether he is fit, injured or without a club. A player who does no
session and plays no match SHALL gain nothing from them and SHALL age like any other. After four weeks without work
his physical and explosive attributes SHALL give back a small share of their level, no more than a tenth, which
training SHALL return faster than it was first built.

#### Scenario: A season out at 32
- **WHEN** a regular misses a whole season injured at 32 and then plays on
- **THEN** at 33 his CA is below a healthy twin's, and at no later age is it above

#### Scenario: A season out at 20
- **WHEN** a regular misses a whole season injured at 20 and then plays on
- **THEN** at 21 his CA is below a healthy twin's, at 26 his CA/PA is within 0.02 of the twin's, and at no age is his
  CA above the twin's

#### Scenario: A long injury costs sharpness of body
- **WHEN** a 24-year-old returns from six months out
- **THEN** his pace and strength are lower than on the day he was hurt, and within six months of training they are
  back within 0.3 of it

### Requirement: Players mature at their own pace

Each player SHALL have a timing: how far ahead of or behind his age he matures, within a year and a half either way.
Every age-dependent part of development SHALL read his age moved by his timing. The timing SHALL fade to nothing
between 22 and 26.

A generated or academy player SHALL draw his timing when he is created. A player loaded from the database SHALL get the
timing that puts his recorded ability on his own curve, within the same bounds.

#### Scenario: An early and a late developer
- **WHEN** two otherwise identical 17-year-olds develop as regulars, one maturing a year early and one a year late
- **THEN** at 19 the first is at least 0.04 of his potential ahead, and at 27 they are within 0.02 of each other

#### Scenario: A recorded prodigy keeps growing
- **WHEN** a world is built containing an 18-year-old recorded at 0.75 of his potential, and he plays the season as a
  regular
- **THEN** his ability rises during that season

### Requirement: No birthday changes the pace of development

Every age-dependent quantity in development SHALL be continuous in fractional age.

#### Scenario: The sixteenth birthday
- **WHEN** a youth-side regular is followed week by week from 14 to 20
- **THEN** at each birthday his mean weekly growth over the 13 weeks after it is within 15% of the 13 weeks before it

### Requirement: A player's development can be read back

For the current season and the one before, the system SHALL keep each player's attribute change by source (sessions,
matches, maturation, ageing, lay-off and mentoring) and by family, the football he banked, and how well that football fitted him.

For each present lasting skill the system SHALL also provide its net change from a known opening value in the current development year and the actual start date of that comparison. The year starts on 1 July. A player first observed later SHALL use that later date. A move, a new training focus or a loan return SHALL preserve that comparison. A new year SHALL start a fresh comparison independently of the career's original starting levels. Missing evidence SHALL remain unknown.

#### Scenario: A season adds up
- **WHEN** a season ends
- **THEN** the sum of the player's recorded changes equals the change in his attributes over the season, within
  rounding

#### Scenario: An unused player
- **WHEN** a squad player trains all season and plays no match
- **THEN** his record shows growth from sessions and none from matches

#### Scenario: A change of club and a new development year
- **WHEN** a player's Decisions moves from 12.10 to 12.30 before a loan and to 12.40 at the borrower by 30 June
- **THEN** the net change since the comparison began is +0.30 within rounding
- **AND** the next year's comparison starts before the first change of that year and leaves the previous year's source totals intact

### Requirement: A world's players start with the careers they have had

When a world is built, every player SHALL be given:
- football banked from every season in his record, credited at the age he played it, or from his squad role when he
  has no recorded season;
- a timing, as "Players mature at their own pace" requires;
- a blueprint from his recorded profile.

A player created during play SHALL start with no banked football, a drawn timing and a blueprint from his generated
profile.

#### Scenario: A regular on the world's first day
- **WHEN** a world is built containing a 25-year-old with 30 or more appearances in each of his last five recorded
  seasons
- **THEN** his football is fully banked on the first day

#### Scenario: A third keeper who has never played
- **WHEN** a world is built containing a 24-year-old keeper with no recorded appearance who ranks third at his club
- **THEN** less than a fifth of his football is banked

### Requirement: A world keeps the database's shape

A seeded world run for four seasons on the stub SHALL satisfy the following at its last yearly snapshot. Ratios are
read among players in club squads with potential of 110 or more, by position group, against the shipped database.

- The median CA/PA at each age from 22 to 33 SHALL be within 0.03 of the database's.
- The median CA/PA at each age from 34 to 36 SHALL be within 0.05 of the database's.
- The share of players aged 25 to 29 at 0.98 of their potential or more SHALL be between 5% and 15% in each band of
  potential (under 110, 110 to 139, 140 and over).
- Among main-team regulars aged 24 to 29 of each position kind, no attribute's mean SHALL differ from the database's
  by more than 1.5, no more than three by more than 1.0, and the spread of attributes between players SHALL be within
  10% of the database's.
- Men aged 22 to 27 in a top-500 first team at the start SHALL gain between 3 and 8 CA over the four seasons.
- Regulars aged 19 to 22 SHALL gain at least twice the CA of squad members of the same age who played no football, and
  players without a club no more than a quarter of it.
- For regulars aged 22 to 30, the mean CA change of the first season SHALL be within 1.5 of later seasons' at the same
  age.

#### Scenario: Ability does not pile up on potential
- **WHEN** the census reads its last snapshot
- **THEN** between 5% and 15% of 25-to-29-year-olds stand at 0.98 of their potential or more in each band of potential,
  and each group's median CA/PA from 22 to 33 is within 0.03 of the database's

#### Scenario: Veterans are still footballers
- **WHEN** the census reads its last snapshot
- **THEN** each group's median CA/PA at 34, 35 and 36 is within 0.05 of the database's

#### Scenario: Positions keep their identity
- **WHEN** the census compares main-team regulars aged 24 to 29 of each position kind with the database's
- **THEN** no attribute's mean has moved by more than 1.5, at most three by more than 1.0, and the spread between
  players is within 10% of the database's

#### Scenario: Football shows in the world
- **WHEN** the census reads a year's CA change among 19-to-22-year-olds
- **THEN** regulars gained at least twice what unused squad members gained, and players without a club at most a
  quarter of a regular's gain

#### Scenario: The database meets the model without a jump
- **WHEN** the census compares the first season's CA change with later seasons' for regulars aged 22 to 30
- **THEN** they differ by no more than 1.5 at any age

### Requirement: Remaining development is available throughout a career

The opening adjustment and practice rule SHALL be available to all players with work and remaining room regardless of age, origin and squad. They SHALL respect the plasticity, retention, potential and maturity of the individual. They SHALL apply to the eight eligible mental skills as well as technical and goalkeeper skills. The existing base maturation curves, unaided physical maturation and individual ageing rules SHALL remain in force. A player SHALL gain no mental skill from the passage of time alone.

#### Scenario: An established player earns another chance to improve
- **WHEN** a player in his prime or a veteran has room under his retained target, remaining potential and useful football
- **THEN** his technical, goalkeeping or eligible mental skills can respond to the work at his own plasticity
- **AND** reaching an age boundary does not grant, reset or withdraw credit

### Requirement: Practice can consolidate football already earned

Targeted sessions SHALL be able to use a bounded portion of the extra room that a player's football has already opened in a technical, goalkeeping or eligible mental skill. Only football SHALL unlock that extra room. Where football opens additional room, the maximum reachable through practice alone SHALL remain below the full match ceiling. The same football SHALL NOT be banked twice. The player's record SHALL attribute each gain to the work that produced it.

#### Scenario: A midfielder practises a pass between matches
- **WHEN** a young midfielder with banked football is above his training limit for a player who never played, below his practice limit with that football and below his potential, and attends a passing drill
- **THEN** his passing rises, the gain is recorded under sessions and his minutes, match gains and banked football are unchanged

#### Scenario: An unused keeper cannot train his way to a regular's limit
- **WHEN** a keeper with no football banked reaches the handling ceiling available without games and keeps training
- **THEN** handling remains at that ceiling until age or football opens more room
- **AND** a player who neither trains nor plays gains no technical or goalkeeping points

#### Scenario: A defender consolidates positioning
- **WHEN** a defender has earned extra room for Positioning, is above the no-match limit and below the resulting practice limit, has potential remaining and attends a positioning drill
- **THEN** Positioning improves from the session, the player's minutes and banked football are unchanged, and the session cannot reach the full match limit
- **AND** a drill with no Positioning work gives no direct Positioning gain

### Requirement: Young regulars develop their position's skills

The controlled comparison SHALL follow recorded club players aged 17–22 whose potential exceeds their opening skill-derived ability by at least 15 and whose highest-weighted present technical skill starts below 18. For keepers the chosen skill SHALL be the highest-weighted present goalkeeper skill. The comparison SHALL use the player's opening position and the same players in every treatment.

With weekly practice of the chosen skill and 34 full matches at a fitting standard per year, at least 80% of outfielders and 70% of keepers SHALL gain 0.10 points or more in that skill in year one. Over four years at least 92% of outfielders and 88% of keepers SHALL gain 0.25 points or more. The first-year median gain for each group SHALL exceed that of the same players given 15 minutes per match or no matches with identical practice. These are cohort targets. Individual matches SHALL NOT guarantee a skill increase.

#### Scenario: A spell of useful football
- **WHEN** a fit 19-year-old central midfielder and a fit 19-year-old goalkeeper each play six full matches at their own standard in their primary position with at least one point of room in first touch and goalkeeper reflexes respectively, and adequate potential
- **THEN** each player's named skill gains at least 0.01 points from matches over that spell, even when its displayed whole number stays unchanged
- **AND** unused substitutes with no other work receive no match credit

#### Scenario: A raw skill gain counts separately from overall ability
- **WHEN** a player's current ability rises through physical or mental gains or a correction of the opening recorded ability while the chosen skill is unchanged
- **THEN** he counts as unchanged in the technical or goalkeeper comparison

#### Scenario: Improvements stay within the career limits
- **WHEN** the controlled comparison and the established daily career grid run with the revised rules
- **THEN** no skill exceeds 20, no player's scored ability exceeds potential, and the existing career limits for regulars, unused players, injuries, ageing and the later peak of keepers continue to hold

### Requirement: Potential can be realised through work in a suitable environment

A player SHALL be able to reach his potential in his skill-derived ability with sustained effective football and exceptional training conditions. The rate SHALL depend on the work he receives, his own capacity and how well the football fits him. No threshold of club size or reputation SHALL be required. The rules SHALL preserve individual variation, slower development with restricted opportunities, the potential budget and age-related decline.

#### Scenario: An outstanding prospect plays regularly
- **WHEN** the same 18-year-old PA 200 profiles play regularly and train with effective coaches through ages 22 and 25
- **THEN** both outfielders and keepers can develop new displayed 16s in their own skill set and make gains of more than three raw points
- **AND** the comparison reports how many do so and how many of their unused peers do

#### Scenario: An exceptional career reaches potential
- **WHEN** highly committed players start regularly against suitable opposition and receive excellent training over their development years
- **THEN** careers reaching CA equal to PA are possible for outfielders and keepers, measured from their actual skills with the normal scoring rule
- **AND** a player never receives an increase in ability merely because a peak age is reached

#### Scenario: Applying training in matches
- **WHEN** a player does effective work in training and then plays
- **THEN** the benefit from his preparation falls with the time since his sessions and depends on his actual minutes, the fit of the opposition and his ability to take in the work
- **AND** unused players accumulate no match experience, session work is never recorded as minutes, and breaks in play do not erase already earned experience

#### Scenario: A smaller club offers regular starts
- **WHEN** identical players start in a weaker competition with different coaching and facilities
- **THEN** players can make substantial progress there and better training accelerates it
- **AND** playing regularly there can outperform training without playing at a large club

### Requirement: Relevant mental skills respond to sustained practice and playing time

The controlled comparison SHALL use the five existing country samples (764, 765, 771, 776 and 798) at 1 August 2026, seed 17 except 29 for 798. Include recorded squad players aged 17–22 whose potential exceeds opening skill-derived ability by at least 15. Select each player's highest positively weighted, present eligible mental skill in the opening position, resolving ties by the last skill in registry order. For the response test keep selected skills below 18 with at least 0.50 points of room to the original opening mature target before rebalancing weak skills. Fix eligibility before comparing treatments and report all exclusions.

With weekly practice and 34 full matches per year at a fitting standard, at least 75% of each of the outfielder and keeper samples SHALL gain 0.10 raw points in year one and at least 85% SHALL gain 0.25 by year four. Each group's first-year median gain SHALL exceed the medians for identical practice with 15 minutes or zero minutes per game. Existing technical, goalkeeping, injury, ageing, role identity and potential limits SHALL still apply.

#### Scenario: First-year gains survive a static rating
- **WHEN** the selected skill rises from 12.20 to 12.35 over the first year
- **THEN** it counts toward the 0.10 target with zero whole-rating change, regardless of any change in overall ability

#### Scenario: Experience in the late twenties
- **WHEN** a fit 27-year-old midfielder has a point of room under both applicable Decisions limits and ample potential and receives suitable minutes and decision-making work for a season
- **THEN** Decisions increases while the same player without this work or football earns no Decisions gain
- **AND** the development rules still allow speed to fall while judgement improves

### Requirement: Weak skills can benefit from substantial remaining potential

The initial blueprint SHALL allow a low, present skill used by the opening position to benefit from the remaining gap between skill-derived ability and PA. Support SHALL taper with the size of that gap and the opening strength. The adjustment SHALL preserve PA, the order of targets within families, the absence of missing skills and the existing exclusion of less trainable mental attributes. It SHALL NOT give an immediate gain, increase the global learning rate or reset on a move or a change of focus. Actual changes retain the existing sources and scale.

#### Scenario: An isolated weakness at high potential
- **WHEN** copies of the 72 ideal PA 200 prospects start at age 18 with just their positional skill or just Decisions set to 5 before projecting their targets
- **THEN** the median difference in personal bests, paired by player against the original projection, is at least two displayed points in each selected skill under sustained ideal work
- **AND** a mental plan can improve Decisions further while the full profile remains limited by PA

#### Scenario: A uniformly weak profile and an exhausted profile
- **WHEN** all present lasting skills start at 5 or the player has no potential left
- **THEN** no blanket bonus is added to the existing profile and no ability is granted at creation

### Requirement: Remaining ability sets a sustainable pace

Under excellent training and fitting full matches the sustainable rate of earned progress SHALL rise with the opening gap between PA and current ability scored from actual skills. The combined rate SHALL remain bounded even for the largest gaps. Each group’s rate SHALL taper with its own remaining allocation. The gap SHALL NOT grant any work, unlock a skill, change PA, or replace the need for good coaching, fitness, aptitude and appropriate football. Sessions and matches on the same day SHALL share the limit within each group. Unused rate in one group SHALL NOT accelerate work in another. A season boundary, move or prolonged period without work SHALL NOT allow a season of progress to be stored for later.

#### Scenario: An outstanding prospect still takes years
- **WHEN** the fixed ideal panel at PA 200 starts at skill-derived CA 55, 90, 110 or with all present lasting skills at 5
- **THEN** after one season all gain at most 30 CA and remain below CA 140
- **AND** these players keep developing across multiple seasons under those conditions

#### Scenario: Comparable players have different potential
- **WHEN** the same 72 ideal profiles at CA 110 receive PA 125, 150, 175 and 200 with no other changes
- **THEN** each increase in potential increases the median paired first-season gain
- **AND** only actual attribute gains count, including when recorded CA is stale

#### Scenario: Two drills compete only within their group
- **WHEN** one player exhausts today's technical pace with passing work and an identical player does not, then both get the same positive Decisions work with identical quality, absorption, preparation, ceilings, position, available judgement pace and ample PA
- **THEN** the Decisions gains agree within 0.0001, while extra technical work that day cannot exceed the first player's remaining technical pace
- **AND** the same protection applies to technical practice following intensive judgement work and keeper work following physical practice

### Requirement: Exceptional careers keep distinct peaks

The system SHALL allow exceptional careers to realise potential through work while preserving different peak ages. For the fixed ideal careers followed from 18 through 36, at least 80% of keepers and 80% of outfielders SHALL reach their potential in rounded skill-derived ability. Compute one peak age per player as the median age of all weekly readings tied for their best rounded ability. The median of those ages SHALL fall between 26 and 31 for the outfield group and between 27 and 34 for keepers, with the keeper median at least one year later. Each group's individual peak ages SHALL span more than one completed age. These are cohort checks. No player SHALL be awarded, denied or held at an ability by a calendar deadline.

The ideal panel SHALL use seed 17, eight profiles per position at each PA of 100, 150 and 200 for the existing nine career positions, neutral maturation timing and an opening ability of 55% of potential rounded to the nearest point. Each player SHALL start every senior game at their current standard, train with coaching 20 and full facilities, have professionalism and ambition 20, receive rating 8 and miss no work through random injury. These inputs are for the controlled comparison only.

#### Scenario: A regular can peak below potential
- **WHEN** a player reaches a best weekly ability of 149 against potential 150 and subsequently declines
- **THEN** the player's peak is 149 and the career has no date at potential

#### Scenario: Goalkeepers develop later without a forced birthday
- **WHEN** the ideal and ordinary careers are compared by position
- **THEN** the keeper group reaches its best weeks later in each comparison and the established ordinary-career bounds still hold
- **AND** training alone, time on the bench and prolonged injury retain their existing disadvantages

### Requirement: The lowest trainable ratings earn the most from comparable work

Development SHALL give the greatest gain in raw skill points to the lowest present trainable ratings when useful work, ability remaining, plasticity and room to grow are comparable. The advantage SHALL diminish as the skill improves and be absent at 16 and above. It SHALL apply to outfield technique, keeper craft, the eight eligible judgement skills and trained physical and explosive skills. It SHALL NOT give extra growth to the other six mental skills, change unaided maturation or slow ageing.

Where the player has potential remaining, an isolated weakness below 6 SHALL be able to earn early gains from actual practice even with a small or zero positional weight. The player's own strengths and remaining ability SHALL bound the room opened. A zero-weight attribute SHALL receive no match work in a position that does not use it. Changing a ceiling, loading a player, switching plans, a move or a season boundary SHALL NOT award points or restart development.

#### Scenario: Learning the basics takes priority
- **WHEN** three technical skills at 3, 5 and 15 receive equal positive practice with two points of usable room apiece, equal plasticity and enough potential that no gain reaches a limit
- **THEN** the gain at 3 is greater than the gain at 5, which is greater than the positive gain at 15
- **AND** exchanging the skills' names while holding those conditions equal preserves this ordering

#### Scenario: A full-back learns Long Throws through practice
- **WHEN** a fit 18-year-old full-back with Long Throws 3, Crossing 15, at least 40 ability points remaining and no positional weight for Long Throws receives 52 weekly crossing sessions of 60 minutes at moderate intensity and normal quality, with no individual plan
- **THEN** Long Throws gains at least 0.10 from sessions, without changing its ability weight
- **AND** a copy playing only in that position without practice gains nothing in Long Throws

#### Scenario: No automatic correction
- **WHEN** a skill is absent, has no applicable work, or already meets its applicable limit, or the player's scored ability has reached potential
- **THEN** the new rules grant no gain to that skill even if its rating is the lowest
- **AND** zero-weight practice alone cannot bypass exhaustion of potential

### Requirement: Regular development improves several weaknesses together

A player SHALL be able to narrow several large gaps under an ordinary training schedule while continuing to improve strengths. The comparison SHALL use raw changes within the same player, including the actual effects of positional emphasis, ceilings and the potential budget. The rules SHALL preserve target order within families, the existing bounds on ability and peak timing, and the benefits of playing and specialising. No individual match SHALL guarantee a gain.

For the following one-year checks use the ordinary daily career calendar, average coaching (11) and facilities (0.50), starting every scheduled game in the opening position at a fitting standard, rating 7 and no missed work through injury. Use seed 17, no individual focus and the session mix generated for that role. The numerical thresholds are acceptance checks on fixed careers.

#### Scenario: The reported winger develops both sides of his game
- **WHEN** the recorded 1 August 2026 opening profile of player 2000487699 starts with Tackling 2, Marking 3, Heading 3, Positioning 3 and Dribbling 14, and a second copy starts with Dribbling 15 and the same potential, each projected from its own opening skills
- **THEN** after one year each copy reaches at least 4 in Marking and gains more raw points in Marking than in Dribbling
- **AND** Tackling, Heading and Positioning each gain at least 0.10, Dribbling also improves and remains above all four

#### Scenario: A keeper develops across three areas
- **WHEN** a fit 18-year-old keeper of potential 150 with goalkeeper Passing 3, Positioning 4 and Strength 5, all other present lasting keeper, mental and physical skills at 11, neutral timing and median character follows the same schedule
- **THEN** each of the three weak skills gains at least 0.10 in the first year, with positive session work in each
- **AND** the keeper retains stronger Handling than goalkeeper Passing, and no gain is credited to generic outfield passing for keeper practice

#### Scenario: Progress still fits the player
- **WHEN** the same profiles continue for four years or move club with identical work and no role change
- **THEN** no present skill leaves the 1–20 scale, skill-derived ability stays within potential and transfers alone make no difference
- **AND** the reported player's Dribbling remains above Marking and the keeper's Handling remains above goalkeeper Passing

### Requirement: Well-rounded growth extends across recorded careers

The ordinary schedule above SHALL also be tested on recorded squad players aged 17–22 with at least 15 points between potential and opening skill-derived ability in the five existing country samples on 1 August 2026. Use seed 17 for 764, 765, 771 and 776 and seed 29 for 798. Compare the same opening sets of present skills below 6 and from 14 to below 17 within each practice group. Include zero-weight skills and retain players whose weak skills never receive work or never have room.

#### Scenario: Strengths and weaknesses share a season
- **WHEN** the players with both sets in a group complete one year of ordinary training and regular play
- **THEN** the median per-player difference between mean weak gain and mean strong gain is positive for outfield technique, keeper skills, judgement and physical skills separately
- **AND** the comparison reports the size of each group and the two gains separately

#### Scenario: Several technical weaknesses respond
- **WHEN** outfield players in that comparison start with three or more weak technical skills and at least one technical strength
- **THEN** at least half improve three or more of those weak skills by at least 0.10 raw points each in the first year

### Requirement: Personal targets account for strengths a player already has

For a player starting below potential with an attainable PA, newly established mature targets without an individual plan SHALL fit the player's potential both on their own and when higher opening values are retained. The system SHALL use the opening position's unrounded scoring scale for this comparison, including the endpoints. Each score SHALL be within one CA point of PA. This tolerance applies only to projected profiles. Actual rounded ability SHALL never exceed PA.

A key skill has a scoring weight above the mean of all positive weights at the exact primary position. The projection SHALL make room for an unusually low key skill relative to that player's stronger skills in the same family, including weaknesses at or above 7. The allowance SHALL diminish with remaining potential and disappear by rating 16. It SHALL preserve the order of targets within maturation families, allow specialisation and leave absent skills absent. The six mental attributes outside the existing judgement group, readiness and unaided physical maturation SHALL receive no new allowance.

#### Scenario: An opening strength is already above its projection
- **WHEN** a young midfielder starts with Pace 14 and a preliminary projection would require Pace to fall below 14 to fit all the proposed gains
- **THEN** the final targets together with the higher opening values fit PA within one point and no skill is reduced at creation
- **AND** the same check holds for the frozen reference openings, generated squad and academy fixtures, including keepers and PA 200 cases

#### Scenario: The original winger is projected independently of the generator fix
- **WHEN** the frozen 1 August 2026 opening of 2000588349 with Crossing 18.38, Dribbling 7.95, Off the Ball 6.43, scored CA 90 and PA 123 receives its first projection without an individual plan
- **THEN** the mature Dribbling target is at least 11, the Crossing target remains higher and their difference is at most 8 raw points
- **AND** Off the Ball has a mature target at least 0.25 raw points above its opening and all actual ratings remain unchanged until earned changes occur

#### Scenario: Several weaker skills compete for the same potential
- **WHEN** a player has several low key skills, a strong speciality, a low non-key skill and little potential remaining
- **THEN** the combined allowance respects the same budget, keeps the speciality above the weaker skills in its family and preserves the existing opportunity for basic practice in a low non-key skill
- **AND** a uniform family receives no extra allowance from relative weakness, and an exhausted player receives no additional gain

#### Scenario: Existing careers and changes of circumstances
- **WHEN** a player with established targets is loaded, transferred, loaned, promoted or passes into a new season without changing position or focus
- **THEN** the existing targets, career opening and earned history survive, with no free gain or deduction
- **AND** a different position or focus can change applicable limits but cannot start a second career opening or reset remaining potential

### Requirement: Earned progress reaches the player's own key skills near potential

Training and meaningful appearances SHALL let a developing player close gaps to individual targets across outfield technique or keeper craft, the eight trainable judgement skills and trained physical skills including speed. Progress SHALL remain conditional on work for that skill, plasticity, the applicable training or match limit, existing pace and remaining ability. An improvement in CA alone SHALL NOT grant skill points. There is no common minimum at PA.

Use the existing seed 17 ideal career panel of 216 profiles from ages 18 through 36, with no individual plan. For each present key skill in these groups whose initial mature target exceeds its opening by at least 1, measure the share of the gap closed as `(current − opening) / (target − opening)` bounded to 0–1. Use the same opening, target and skills at every reading within a career. Compute each player's mean across eligible skills and retain players with no gains. Use the first weekly readings at or above 90% and 98% of PA in rounded skill-derived ability. Report non-attainment separately.

#### Scenario: A prospect approaches potential
- **WHEN** the same ideal careers reach both milestones
- **THEN** separately for outfielders and keepers, the median player closes at least 80% of the measured gap by 98% of PA and the median paired change from 90% to 98% is positive
- **AND** in each group at least 75% of these players close at least half the opening gap in at least three quarters of their eligible key skills
- **AND** the established attainment, peak timing, minutes, injury, position identity and ageing checks still hold, including at least 80% reaching PA in each group

#### Scenario: A high-level player still has a speciality
- **WHEN** the ideal outfielders at PA 150 and 200 first reach 98% of PA
- **THEN** in each potential band at least 85% have a range below 10 raw points across their present key technical skills
- **AND** the median range is at least 2 points, the group can still earn new displayed 18s at PA 200 and a weakness outside the key skills need not disappear

#### Scenario: The two reported players have ordinary careers
- **WHEN** the frozen original openings of 2000588349 and 2000241044 follow four years of the existing ordinary starter calendar with coaching 11, facilities 0.50, fitting opposition, rating 7, no focus and no injuries
- **THEN** the winger gains at least 0.5 raw points in Dribbling and 0.10 in Off the Ball and retains stronger Crossing
- **AND** the midfielder gains at least one raw point each in Marking and Long Throws while both remain below Technique
- **AND** with the revised generator both players still improve in those same skills, with opening differences reported separately from earned progress

#### Scenario: A key skill receives no useful work
- **WHEN** an absent skill, a skill without applicable work, a skill at its effective ceiling or a player already at PA would benefit from the new preference
- **THEN** the preference provides no gain, including for a zero-cost skill
- **AND** a club change, stale stored ability, repeated same-day work or a period of inactivity cannot bypass those limits

#### Scenario: A keeper practises distribution while another player ages
- **WHEN** a keeper below his passing target receives eligible goalkeeper passing work and a veteran receives judgement practice while his speed declines
- **THEN** the keeper's progress applies to goalkeeper Passing and gives no extra generic Passing
- **AND** judgement can improve without compensating the veteran's natural speed loss, changing session load, crediting extra minutes or duplicating a growth source

### Requirement: Physical peaks stay personal throughout a career

Newly projected players SHALL have a separate upper bound for each lasting physical rating, based on its opening value and the maturation remaining in its family. Unaided physical maturation and physical work SHALL use only the applicable physical group's reserved share of PA. Explosive attributes and the pair Strength and Stamina SHALL have independent shares. Training focus, a move or a new season SHALL NOT reset those bounds. The existing maturation and ageing curves SHALL continue to apply. An attribute ageing more slowly SHALL NOT gain extra room from another attribute's decline.

#### Scenario: Equal potential and different physical ability
- **WHEN** two otherwise similar teenagers have different opening speed and stamina and receive the same work
- **THEN** each can improve within his own limits, with the weaker athlete retaining a lower ceiling even under a fitness plan
- **AND** neither gains skills when the profile is established

#### Scenario: Strength holds longer than speed
- **WHEN** a regularly playing prospect matures and continues playing into his thirties
- **THEN** speed matures before strength and declines earlier, with no sudden change at the thirtieth birthday
- **AND** the loss of stamina cannot lift strength above the player's attainable peak

#### Scenario: A keeper already has a mature body
- **WHEN** retaining a keeper's physical strengths reduces the ability available for his craft
- **THEN** useful football can open a greater share of his affordable keeper targets while training alone receives no extra match credit
- **AND** an exceptional skill can reach its limit before the whole family matures without raising PA or offsetting late-career decline

#### Scenario: Recovery preserves the cost of earlier gains
- **WHEN** a player earns Pace 14, loses speed during a layoff, trains back to his retained pre-layoff level and later slows with age
- **THEN** restoring the loss uses no second share of potential and gives no new personal high
- **AND** neither loss increases the room available to Strength, Dribbling or Decisions, and recovery cannot undo age-related decline

### Requirement: Each skill group has its own share of potential

The player SHALL reserve the improvement available at the career opening in six groups. Each lasting attribute SHALL belong to exactly one group.

| Group | Attributes |
| --- | --- |
| Outfield technique | All 14 technical attributes |
| Goalkeeping | All 13 goalkeeper attributes, including keeper Passing and First Touch |
| Judgement | Anticipation, Composure, Concentration, Decisions, Off the Ball, Positioning, Teamwork, Vision |
| Other mental attributes | Aggression, Bravery, Determination, Flair, Leadership, Work Rate |
| Explosive | Acceleration, Agility, Balance, Jumping, Natural Fitness, Pace |
| Strength and stamina | Strength, Stamina |

Shares SHALL reflect the positive differences from the actual opening to attainable, unfocused mature targets, priced at the opening position on the unrounded CA scale. A projected decline, absent attribute, duplicate field or match readiness SHALL contribute nothing. A positive affordable demand SHALL receive a positive share. Where total demand exceeds what remains to PA, groups SHALL receive proportional shares of that remaining amount. If a target is unattainable, the unused amount SHALL remain unavailable. A player already at or above PA on entry SHALL receive no new allocation.

The sum of the reserved amounts SHALL fit the remaining potential. Gains SHALL use only the applicable group, including in an event with several groups. Unused room SHALL NOT move between groups. Neither normal rounding, the projection tolerance nor the 200 ceiling on displayed ability SHALL create spendable potential. From a valid opening an accepted gain SHALL never take skill-derived CA above PA.

#### Scenario: An inexpensive mental gain follows an expensive drill
- **WHEN** an isolated check of lifetime limits has 2 CA points left in technique, 3 in judgement and 1 in the explosive group, and the proposed gains submitted to those limits cost 4 in technique and 0.6 in judgement
- **THEN** the technical gains cost 2 and the judgement gains cost 0.6 within 0.0001, leaving 0, 2.4 and 1 in those groups
- **AND** a later technical session cannot spend any of the remaining 3.4 even if the player is still below PA

#### Scenario: More demand than the player can afford
- **WHEN** the only projected positive costs are 6 for keeping and 4 for judgement, while unrounded ability leaves 8 to PA
- **THEN** the shares are 4.8 and 3.2 within 0.0001, including when a physical target would require a loss
- **AND** no rating changes during allocation and generic passing receives no duplicate goalkeeper credit

#### Scenario: A fraction of a point can be spent only once
- **WHEN** a player's unrounded ability is 199.2 against PA 200 and two fully funded groups each have 0.4 remaining
- **THEN** the combined new cost cannot exceed 0.8 even when rounding or clipping the result would show 200
- **AND** the existing restrictions on weak skills, unpriced practice and upward mentoring at rounded PA still hold

#### Scenario: Price and learning opportunity are distinct
- **WHEN** a full-back with spare technical room practises present, zero-weight Long Throws, then plays a position that gives Long Throws zero weight
- **THEN** the drill can improve it within its own limits without reducing other allocations, the appearance supplies no Long Throws work and absent skills stay absent
- **AND** an exhausted player cannot use a zero price to bypass PA

### Requirement: Earned gains stay with the player's career

Only accepted improvements above a skill's previous career high SHALL consume new potential. At first observation an existing recorded layoff SHALL retain its recoverable level within personal limits, with that recovery already accounted for when setting the new allocations. An actual loss SHALL remain a loss and SHALL NOT replenish any allowance. Restoring prior performance SHALL require an existing eligible source and respect the player's retained limits and PA. Growth by source SHALL reconcile to actual signed skill movements within 0.0001 per maturation family, including restoration.

Allocations SHALL persist through club, role and season changes. Repricing a profile in a new primary position SHALL preserve the original spending limits and the relative protection of remaining shares when the new position has less room. A more favourable price SHALL NOT increase a group's original allowance. A change of position alone SHALL NOT rewrite skills, raise PA or reset experience. An already over-limit profile SHALL gain nothing further while over the limit.

#### Scenario: A mentor moves Determination in both directions
- **WHEN** an actual mentor interaction increases Determination to a personal high and later interactions reduce it and restore it to that high
- **THEN** only the initial increase can consume fresh potential in the other mental group and none changes the judgement allocation
- **AND** each signed change is recorded once under mentoring, without practice, minutes or a change to unrelated ratings

#### Scenario: A more expensive position
- **WHEN** the same career has 4 of 10 remaining points in judgement and the new primary position can accommodate only 6 of those 10 after retaining earlier highs
- **THEN** no more than 2.4 of the 6 can go to judgement and spending it preserves the other groups' protected room
- **AND** a return to the original position restores no spent capacity, even after several changes of position

#### Scenario: Existing and new careers
- **WHEN** a recorded, generated or academy player first enters development, or an established player lacks group history
- **THEN** use the remaining prospects of the current unfocused profile once, retaining existing targets, ratings, timing, physical limits, football, current comparison and ledger
- **AND** repeated initialization, graduation, July, a loan and its return cannot change amounts or add gains by themselves

### Requirement: Experience develops football judgement at different ages

Relevant drills and fitting minutes SHALL let players improve the judgement skills they actually practise or use. Anticipation, Decisions and Vision SHALL respond to reading play, Off the Ball and Positioning to movement in the relevant role, Composure and Concentration to relevant preparation and play, and Teamwork to coordinated play or practice. An individual mental focus SHALL continue to target Decisions and Composure. The other six mental attributes SHALL keep their existing sources. Only an actual mentoring interaction SHALL supply mentoring credit and its only visible effect SHALL be on Determination.

Use the five ordinary career panels defined in "Well-rounded growth extends across recorded careers". Before changing development, fix the present key judgement skills starting below 9 with a positive unfocused target gap of at most 1 point. A key skill has above-mean positive positional weight. Average the raw gains of the fixed skills per player, then take the median across those players, including stalls. Keep the two Raipan openings separate from those totals.

#### Scenario: The low opening has room for a useful improvement
- **WHEN** the fixed panel completes four years of ordinary practice and starts
- **THEN** the median per-player gain is at least 0.27 for outfielders and 0.30 for keepers, each higher than its reference starter median, with starters ahead of 25-minute substitutes and substitutes ahead of unused players on the same calendar
- **AND** the existing prescribed practice, positional identity, ability, ageing and ideal peak checks continue to hold for both groups

#### Scenario: The revised Raipan opening
- **WHEN** player 2000588349 starts at Off the Ball 6.572, Decisions 8.033 and Dribbling 9.860 within 0.001, scored CA 90 and PA 123, and follows the four-year ordinary starter calendar from 1 August 2026
- **THEN** Off the Ball gains at least 0.45 raw points, Decisions at least 0.80 and Dribbling at least 1.50, with Crossing still higher than Dribbling
- **AND** Off the Ball gains more than in the unused training-only copy, and the original frozen opening still meets its distinct existing requirements

#### Scenario: A player reads the game better as speed falls
- **WHEN** the 216 fixed seed 17 profiles from "Exceptional careers keep distinct peaks" follow the existing small-club starter path with coaching 6, facilities 0.20, standard 0.54, rating 8 and no missed work
- **THEN** between 25 and 30 the median within-player gain in Decisions is at least 0.50 and the median change in Pace is negative, separately for keepers and outfielders
- **AND** a matched player without any relevant work receives no Decisions gain from passing time or declining speed

#### Scenario: A targeted drill has specific effects
- **WHEN** an otherwise idle player with room and pace receives only positive Decisions and Composure repetitions from an individual mental focus
- **THEN** both improve from sessions, all twelve other mental skills remain unchanged and no football is banked
- **AND** adding genuine pressing practice can still train Work Rate through its own group without spending judgement room on that attribute

### Requirement: Keepers learn throughout a playing career at any club

Developing goalkeepers SHALL be able to improve goalkeeping and football judgement through appropriate practice and appearances at clubs of any standing, including loans. Better coaching and facilities SHALL speed up progress in the matched comparison. Existing ability, group, skill and age limits SHALL still apply. The model SHALL NOT grant skill points for a club name, a loan agreement or time spent idle.

#### Scenario: A young keeper moves on loan
- **WHEN** the recorded 1 August 2026 opening of 2000425725 follows the ordinary calendar with 16, 4, 24 and 41 full starts, basic coaching 6 and facilities 0.20, including opposition below his standard
- **THEN** his keeper skills and football judgement improve during each of the last two seasons, he shows a whole keeper rating increase by the end, and he learns more keeper skills than a training-only copy
- **AND** at the same minutes and standard, coaching 17 and facilities 0.85 yield greater overall keeper gains without changing his personal targets or PA

#### Scenario: No transfer bonus or passive growth
- **WHEN** a young keeper trains without playing, a second copy is completely idle, and a third receives the same work after changing club
- **THEN** practice can improve keeper skills and judgement, the idle copy receives neither and the move itself changes no rating, bank or spending allowance

### Requirement: Players can learn a different position through sustained work

A player SHALL be able to develop familiarity with a credible alternative position through relevant coaching and actual use. Existing skill fit, transferable experience, age, progress and staff assessment SHALL influence the trial, its duration and its outcome. Selection and subsequent planning SHALL reflect observed readiness and performance. An emergency assignment alone SHALL NOT establish a new primary position. Conversion SHALL preserve the original development limits, earned skills, experience and potential.

#### Scenario: An ageing winger adapts

- **WHEN** a winger losing pace has suitable passing and judgement, practises a central role and performs well there over a sustained run
- **THEN** he can earn regular selection in the new position and his next plan can recognise the change
- **AND** changing his primary position confers no immediate skill gain or recovery of pace

#### Scenario: The trial fails

- **WHEN** a player covers at full-back once and subsequent work exposes persistent defensive weaknesses
- **THEN** the coach can end the trial and retain his previous role without crediting a completed conversion

### Requirement: Retirement reflects the football actually available

A player's end-of-season decision SHALL compare senior competitive involvement with the opportunities he could take across all his playing spells in that campaign. The comparison SHALL account for actual minutes, starts, competition and role, including domestic and continental cups. Injury, suspension, international absence and a lack of scheduled opportunities SHALL remain distinguishable from being dropped. Age, decline, ambition, a viable future role, mentoring responsibilities and a planned farewell SHALL remain separate considerations.

#### Scenario: Full campaigns of different lengths

- **WHEN** two otherwise identical veterans complete every minute of their respective 22-match and 34-match seasons with no other competitive fixtures
- **THEN** both receive the same full-involvement adjustment to retirement risk

#### Scenario: Two veteran deputies

- **WHEN** one goalkeeper starts every eligible cup tie across two spells and another is passed over in equivalent ties, with neither playing in the league
- **THEN** the cup regular gets credit for those starts once and receives a smaller retirement push from underuse

#### Scenario: An injury costs the entire campaign

- **WHEN** a veteran misses all scheduled fixtures through injury
- **THEN** his health can affect retirement but no missed selection or reduced-role explanation arises from those fixtures alone

### Requirement: A coaching ambition can become a football job

A retiring player with coaching ambitions SHALL be able to pursue a staff role on the evidence of actual mentoring, leadership, football experience and preparation. A club SHALL judge the candidate against a real opening and its coaching needs. Appointment SHALL preserve personal identity, relevant relationships and the completed playing career. Interest alone SHALL confer neither a job nor instant coaching proficiency.

#### Scenario: A former captain becomes a coach

- **WHEN** a retired captain who repeatedly mentored prospects is selected for an open youth coaching role
- **THEN** his staff career begins once with his relevant experience and former pupils still recognisable, and his playing record remains closed

#### Scenario: There is no opening

- **WHEN** a retiring player expresses interest in coaching but no suitable position is available
- **THEN** he can remain a candidate without displacing an incumbent or occupying a playing slot
