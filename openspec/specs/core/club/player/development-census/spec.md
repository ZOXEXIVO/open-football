# core/club/player/development-census Specification

## Purpose
Defines the development census: a harness that follows every player of a stubbed world for several seasons and
reports how ability and attributes move by position, age, football played and place, beside the shipped database, so
that the balance of player development can be read from a whole world and compared between two builds.

## Requirements

### Requirement: The census follows every player of a stubbed world

The census SHALL build the shipped world, run it on the match stub, and read every player in a first team, reserve
side, youth side, academy or the free-agent pool:
- a snapshot of his age, position kind, ability, potential, place, club rank and every attribute on the opening day
  and on each anniversary of it;
- once a week, his official minutes, his friendly-flagged appearances, where he is and whether he is on loan.

It SHALL classify each player's year by his official minutes: a regular at 1,800 or more, rotation at 700 or more,
youth football below 700 with 15 or more friendly-flagged appearances, fringe with any other football, and none. A
player SHALL count as on loan for a year when he was on loan for half its weeks or more.

It SHALL group positions into nine kinds (keeper, centre-back, full-back and wing-back, defensive midfielder, central
midfielder, wide midfielder, attacking midfielder, winger, striker) and into four groups (keepers, defenders,
midfielders, forwards).

#### Scenario: A regular
- **WHEN** a player's official starts and substitute appearances over a year come to 1,800 minutes or more
- **THEN** his year is counted as a regular's

#### Scenario: A season-long loan
- **WHEN** a player is on loan for 40 of a year's 52 weekly readings
- **THEN** his year is counted as a loan

### Requirement: The census reads ability against the database

The census SHALL report, with the opening snapshot (the database as loaded) beside each later one:
- CA/PA percentiles (10th, 25th, median, 75th, 90th) by age and position group;
- the share of players at 0.98 of their potential or more, by age band and band of potential, for every year;
- the mean CA change over a year by age, position group and football played, with the first year apart from the
  later ones.

#### Scenario: The opening snapshot is the reference
- **WHEN** the census prints CA/PA by age for defenders
- **THEN** each age shows the opening world's percentiles beside the last year's

#### Scenario: The first year stands apart
- **WHEN** the census prints yearly CA change
- **THEN** the year in which the database's players first meet the model is a table of its own

### Requirement: The census reads profiles, not only ability

The census SHALL report, by position kind:
- the mean and the between-player spread of every attribute among main-team regulars aged 24 to 29, at the opening and
  at the last snapshot, naming every attribute whose mean moved by half a point or more;
- for the same men, in a first team at the opening and in a club at the end, the mean change of every attribute by
  their age at the opening;
- for men aged 28 and over at the opening, the share still in a club at the end and what they lost in pace,
  acceleration, agility, stamina, strength, jumping, passing, technique, decisions and positioning.

#### Scenario: A position drifting toward another
- **WHEN** full-backs' heading rises by three points in four seasons
- **THEN** the census names heading among the full-backs' movers, with its mean and spread before and after

### Requirement: The census answers the loan question

For players aged 17 to 22 at the start of a year with potential of 110 or more, the census SHALL report by where the
year was spent (on loan, first team, reserve side, youth side, no club) and football played: the number of players,
their mean official minutes and friendly-flagged appearances, their mean CA change, the football they banked and how
well it fitted them.

#### Scenario: Loaned regulars against those who stayed
- **WHEN** the census prints a year for 19-to-20-year-old defenders
- **THEN** regulars on loan, regulars at home, fringe players at home and youth-side players each have a row

### Requirement: The census reports where growth came from

The census SHALL report, from each player's own development record, the share of a year's attribute growth that came
from sessions, matches and maturation, the signed contribution of mentoring, and what ageing and lay-offs took, by age band, position group and
football played.

#### Scenario: A regular and an unused player
- **WHEN** the census prints the sources of growth for 19-to-22-year-olds
- **THEN** regulars show a share from matches and unused players show none

#### Scenario: An off-field contribution explains a residual
- **WHEN** mentoring reduces Determination by 0.02 and practice adds 0.05 to the same player's mental family during the same interval
- **THEN** the mental row shows both signed contributions and reconciles to +0.03 within 0.0001
- **AND** data collected without a mentoring source identifies it as unavailable instead of assuming zero

### Requirement: The census carries guard rows

So that a development fix cannot hide a failure elsewhere, the census SHALL also report, per year:
- players by place;
- the age profile of each group's regulars;
- first-team mean ability, mean age and head count by position kind and club tier;
- CA/PA and head count by age and place for players of 21 and under, and the football each place gives them;
- the share of 18-to-21-year-olds with 900 or more minutes of football at a standard that fits them;
- the number of players of each age from 14 to 22 with potential of 110, 130 and 150 or more.

#### Scenario: Talent supply
- **WHEN** the census prints its last year
- **THEN** it shows, for each age from 14 to 22, how many players have potential of 110, 130 and 150 or more, beside
  the opening world's count

### Requirement: Isolated careers can be printed for every position

A career grid SHALL print, for one seeded regular of each of nine positions run through the full daily pipeline: CA/PA
by age, the mean of each attribute family, how full each family is against its ceiling, the growth of each family by
source, the sessions attended, and the trajectory of every attribute. It SHALL also print the minutes ladder, the loan
paths, lost years, a season out injured, four potentials, and weekly growth by quarter-year of age from 14 to 20.

#### Scenario: Reading one position
- **WHEN** the grid is run
- **THEN** a reader can see, for a centre-back, his CA/PA at every age, every attribute at 18, 21, 25, 29, 33 and 36,
  and how much of each family's growth came from sessions and from matches

### Requirement: Two census reports can be compared

The census SHALL compare two of its reports row by row and print every figure that differs by more than the noise
between two runs of one build. Two runs of one build SHALL agree within 0.01 on every median and within one percentage
point on every share.

#### Scenario: A stage against the one before
- **WHEN** a report from before a change and one from after it are compared
- **THEN** every row that moved by more than the run-to-run noise is listed with both figures

### Requirement: A four-season census fits a development machine

A four-season census SHALL finish with resident memory below 30 GB. When free memory on the machine falls below a
floor, the census SHALL stop and report what it has measured.

#### Scenario: Four seasons
- **WHEN** the census runs four seasons of the shipped world on the stub
- **THEN** it finishes with resident memory below 30 GB and prints five yearly snapshots

### Requirement: Skill development is measurable at every exact position

The census SHALL report the opening distribution and each year's distribution and within-player change for every applicable technical, mental, physical and goalkeeping attribute by exact primary position. It SHALL retain the existing nine position kinds and four groups for comparison. Each row SHALL identify its population, sample size, mean, spread and median. Ability, potential, age, minutes played, place and loan status SHALL be available to compare like players. The report SHALL show entries and exits from each population alongside the players observed at both endpoints.

The opening reference SHALL distinguish recorded attribute values from values filled during world generation. An absent attribute, an empty position and a cohort too small for a balance judgement SHALL each be identifiable. Match readiness SHALL be reported as condition separately from lasting skill change.

#### Scenario: Full-backs conceal a change among wing-backs

- **WHEN** crossing falls among right wing-backs while the more numerous full-backs hold steady
- **THEN** the right wing-back row shows its own sample, spread and change alongside the full-back and combined rows

#### Scenario: An exact position has no recorded starters

- **WHEN** an exact position has no primary players in the source database but appears among generated players or as a shirt played
- **THEN** the source row shows its zero count and the census reports those other observations under their respective populations

### Requirement: Training exposure explains positional skill changes

The census SHALL report training opportunities, actual attendance, repetitions and quality by exact position and practised attribute, including specialist, individual and academy work where applicable. It SHALL distinguish ordinary and congested weeks, match and recovery days, and missed work through injury, recovery or lack of a session. It SHALL show relevant skills that received zero work among eligible players. It SHALL report remaining room for growth and the contribution of sessions, matches, maturation, ageing and lay-offs at the level of detail the development record supports.

#### Scenario: A winger practises a skill without gaining a point

- **WHEN** a winger attends the agreed crossing work while already at his crossing ceiling
- **THEN** the report shows the delivered repetitions, their quality, the limited room for growth and the measured change in crossing

#### Scenario: A position's unit misses a relied-on skill

- **WHEN** fit players of an exact position complete two ordinary one-match weeks without practising a skill whose scoring weight exceeds the mean of that position's positive weights
- **THEN** the census identifies the position, skill, eligible sample and sessions actually attended so the case can be replayed

### Requirement: Official minutes and development football are distinguishable

The census SHALL use individual match minutes or a reconstructable stint for the official playing-time bands. It SHALL retain starts, used and unused substitute places, the actual shirt when known, and match standard. It SHALL distinguish official senior minutes from friendly, reserve, youth and academy football and identify reserve sides playing in a senior competition. Each stint SHALL count once across a transfer, loan or statistics rollover. Where minutes are unknown, the census SHALL expose that coverage and leave a band uncertain if the missing stint could change the classification.

#### Scenario: Short appearances keep a player in the fringe group

- **WHEN** a player records forty five-minute senior substitute appearances and no other football in the year
- **THEN** the census records forty appearances, 200 official minutes and a fringe year

#### Scenario: A loan crosses the season boundary

- **WHEN** a loanee has 600 measured senior minutes at his parent and 200 at his borrower in the reporting year
- **THEN** the annual total is 800, the player's year is rotation, and the respective club spells show 600 and 200 minutes

### Requirement: The census distinguishes a stalled skill from an unchanged rating

The census SHALL compare full-precision values with the corresponding whole-number player ratings before and after a match day, between consecutive appearances and at yearly boundaries. It SHALL report sample sizes, the share with zero raw movement, the share with a gain below 0.10 points, the share with a visible increase and the distribution of raw changes. It SHALL report all 14 mental attributes and each lasting physical attribute for both groups alongside the existing outfield technical and keeper-specific comparisons. It SHALL exclude readiness and absent attributes, separate losses from small positive gains and distinguish a single unchanged skill from a whole unchanged family. It SHALL report whole-number crossings separately from overview progress indicators.

Reports SHALL distinguish age, position, origin, minutes, match standard, practice delivered, room under the applicable training and match ceilings, and remaining potential. They SHALL distinguish zero work, zero room and positive work with available room. Where a cause is unobserved, the report SHALL mark it unknown. The report SHALL separate changes due to a match from any other work on that date and state the precision of source attribution.

#### Scenario: Fractional progress under a whole number
- **WHEN** a player's passing moves from 12.100 to 12.135 while both profile readings show 12
- **THEN** the report counts a positive raw gain of 0.035, an unchanged displayed value and no raw stall for passing

#### Scenario: An appearance spans more than one source
- **WHEN** a player has a training gain between two appearances and match gains on the second date
- **THEN** the report distinguishes the net change since the first appearance from the match contribution on the second date
- **AND** a source known only for a family is reported at family level

#### Scenario: A keeper works on handling but cannot improve it
- **WHEN** a goalkeeper attends handling drills and plays regularly while handling is above both applicable limits
- **THEN** the report shows positive work, blocked handling and any gains in the other goalkeeper skills separately

#### Scenario: A keeper's decisions do not change
- **WHEN** a keeper has 1,980 senior minutes, no raw Decisions change and a gain in handling
- **THEN** Decisions shows its own opening and closing values, training and match limits, mature target, potential remaining and available evidence of work
- **AND** handling cannot mask a stalled mental skill, and minutes alone cannot prove which limit blocked it

#### Scenario: A practice limit moves during the season
- **WHEN** a player starts above the practice limit but has room during later drills
- **THEN** the report distinguishes the opening limits from observations at the time of work and leaves any unobserved cause unknown

### Requirement: Controlled careers and stubbed seasons can be compared

The census SHALL support a reproducible four-year comparison of the same opening profiles under training only, matches only, short appearances with practice, full appearances with practice and full appearances with doubled practice. It SHALL identify the selected skill, preserve the original cohort and report results separately for keepers and outfielders after one and four years.

The census SHALL also report four annual intervals of the ordinary simulation on the match stub. It SHALL separate the first year from later years and group by actual individual minutes. Each report SHALL identify the database, build, seed, starting date, workers, geographic coverage, completed days and any missing observations. Restricted populations SHALL be labelled separately from whole-world results.

#### Scenario: Same starting player, different work
- **WHEN** one copy plays 34 full matches per year and a second plays the same matches for 15 minutes each with identical targeted practice
- **THEN** the results show the chosen skill's raw and whole-number change for each copy and their difference at both anniversaries

#### Scenario: A regular changes clubs in July
- **WHEN** a player has 1,200 senior minutes before moving and 700 after moving within one August-to-August interval
- **THEN** he contributes one regular player-year with 1,900 minutes, gains spanning the season boundary and no duplicated work

#### Scenario: A small goalkeeper sample
- **WHEN** a country has only two young regular keepers in one year
- **THEN** the sample size and both outcomes remain visible and the report makes no population-wide claim from those two players

#### Scenario: Comparing careers at every age
- **WHEN** yearly outcomes are reported
- **THEN** the census distinguishes players under 17, aged 17–22, aged 23–29 and aged 30 or older, including players who decline or have no remaining room

### Requirement: Matched careers measure mental learning independently

The census SHALL compare the same opening player, position and chosen mental skill in the five existing four-year treatments, independently of the technical or keeper comparison. At years one and four it SHALL report counts, exclusions, raw and displayed gains, medians, zero-change shares, the shares meeting the mental growth targets and paired differences by treatment for keepers and outfielders separately. It SHALL preserve the full eligible population, including those with no mature room, in the diagnostic output. The ordinary season comparison SHALL keep age, position, minutes, origin and starting ability gap available, including players who leave the sample.

#### Scenario: Identical players with different minutes
- **WHEN** copies of one 19-year-old keeper practise Decisions once per week for 52 weeks with 34 appearances at 90 minutes, 15 minutes or no playing time
- **THEN** the first-year mental rows show the same starting value and respectively 3,060, 510 and zero minutes
- **AND** changes in keeper reflexes and a correction of stored opening ability count toward neither Decisions nor its displayed value

#### Scenario: Sparse data
- **WHEN** a player starts at the mature target or is lost between snapshots
- **THEN** the report identifies the reason, preserves the opening count and does not treat the missing or ineligible observation as successful progress

### Requirement: The census separates low projections from slow learning

The census SHALL compare isolated skills starting at 5 against uniformly weak profiles on the ideal PA 200 panel, including mental focus. It SHALL show the projected target, annual maximum, age snapshots and weekly ability attainment. The paired response comparison SHALL retain original eligibility even when rebalancing changes a target. Reports SHALL distinguish newly earned 16, 18, 19 and 20 ratings from existing strengths, and check the scale including players outside the regular sample.

#### Scenario: A low target reached
- **WHEN** a skill starting at 5 peaks at 5.85 with a target of 5.85
- **THEN** the report shows target attainment, positive movement and an unchanged whole rating

### Requirement: Peak timing distinguishes ability, potential and duration

The census SHALL follow the existing ideal panel of 216 academy profiles from 18 through 36, its four comparison paths and the nine ordinary regulars. Each career SHALL report the highest weekly skill-derived current ability, its share of potential, first and last ages at that maximum, number of weeks at it, median age of the weeks at it, first age at potential if attained, and weeks at or above 98% of the player's own maximum. A maximum still held at the end SHALL be marked as such. Match ratings, readiness and form SHALL NOT substitute for ability.

Group summaries SHALL distinguish treatment, position and potential. They SHALL give sample sizes, attainment counts, median and spread of individual peak ages and the first-at-potential distribution among achievers. Give each player equal weight, including those below potential in the peak summary. Record the input seed, work, opposition, ability at entry, timing, injury assumptions and observation cadence.

#### Scenario: A peak with a gap
- **WHEN** a player has weekly scores of 148, 150, 149, 150 and 147 against potential 150
- **THEN** the first and last best readings are weeks two and four, the player spent two weeks at the maximum, and all five weeks were at least 98% of it
- **AND** the midpoint of the ages at weeks two and four gives the median peak age, and week two gives first attainment

#### Scenario: A below-potential career and a long plateau
- **WHEN** one player spends one week at a best score below potential and another spends 100 weeks at potential
- **THEN** each contributes one peak age to the group, only the second contributes an age at potential, and the attainment denominator includes both

### Requirement: Measure development speed over multiple seasons

The career census SHALL measure skill-derived ability at ages 18 through 30 on the ideal schedule. Keep the same 72 player IDs for each combination of potential and opening ability, including an all-5 profile. Report first-year gains, the range after one season, the largest annual increase and the annual medians separately for each combination.

#### Scenario: Potential changes while starting ability stays fixed
- **WHEN** the same person starts with the same skills at CA 110 in several careers
- **THEN** the comparison pairs these careers by person and uses differences in their actual first-season gains

### Requirement: The census compares the weakest skills with strengths on the same player

The census SHALL retain each player's opening set of present trainable skills below 6 and strengths from 14 inclusive to 17 exclusive before applying development changes. It SHALL follow every selected skill at years one and four. It SHALL keep players with no delivered work, no mature room or no change in the denominator, show missing observations separately and preserve the existing comparisons of the highest-weighted skills.

For each player and practice group, report the count of weaknesses, how many received practice, how many gained at least 0.10 and how many crossed a whole rating. Compare mean raw gain across that player's weaknesses with mean raw gain across that player's strengths in the same group. Summarise the paired differences and the share favouring weaknesses with one vote per player per group. Report the Marking and Dribbling pair separately. Identify empty groups, zero-weight skills, exact opening position, age, origin, remaining potential and both development and official minutes.

#### Scenario: An average hides a stalled skill
- **WHEN** a player opens with three weak technical skills and one strength, the weaknesses gain 1.20, 0.20 and 0, and the strength gains 0.30
- **THEN** the report shows two of three gaining at least 0.10, one stalled skill and one paired difference of approximately +0.167
- **AND** the stalled skill remains in the next comparison even if another weakness has since crossed 6

#### Scenario: Elimoghale's first local year
- **WHEN** a snapshot pair shows Marking moving from 3 to 3.0668466 and Dribbling from 14 to 15.104
- **THEN** Marking counts as a small positive gain with no whole-rating change and Dribbling as a gain of 1.104 with one displayed point
- **AND** the paired difference favours Dribbling by approximately 1.037 points, regardless of the change in overall ability

### Requirement: The census accounts for redirected practice

The detailed comparison SHALL distinguish ordinary repetitions retained, repetitions given up and received, individual additions and specialist delivery. It SHALL show each skill's actual work by source, applicable limits, target, proposed and settled changes where observed. The comparison SHALL distinguish a prescribed drill from the ordinary training schedule. Missing evidence SHALL remain unknown. Observation SHALL NOT affect the simulation.

#### Scenario: A previously untrained skill starts receiving work
- **WHEN** a full-back with no Long Throws work in the original plan receives 0.01 repetitions from Crossing
- **THEN** the report shows 0.01 fewer repetitions for Crossing and 0.01 more for Long Throws, unchanged total repetitions and no additional session, specialist delivery or match credit
- **AND** it distinguishes a blocked attempt from one that earns a fractional point

#### Scenario: An annual snapshot lacks session detail
- **WHEN** only the annual skill values, family totals and minutes are known
- **THEN** the report gives the raw changes and leaves the individual drill and limiting cause unknown

### Requirement: The census explains how an opening rating was obtained

The reference comparison SHALL fix the 1 August 2026 opening, seed 17 and shipped database fingerprint `c2a6a9a6173bda56`. It SHALL report source coverage and the unadjusted, fitted and final raw values for the two reported players. Distinguish supplied values, estimates, shared keeper fields, changes made to reconcile ability, absent skills and readiness. Report recorded CA, stored CA, scored CA, resolved PA and primary position separately. Keep this information in opt-in diagnostics only.

For the comparison population report counts, medians, nearest-rank 90th percentiles and the frequency of technical ratings at least 18 and key technical ranges at least 10. Separate source coverage of 0–1, 2–35 and 36 valid lasting outfield ratings. Give exact position, age and ability bands, with keepers, procedural squad players and academy entrants separate. For hidden ratings use the original supplied values as the accuracy reference. Exclude missing fields from error calculations and show the number excluded.

#### Scenario: An apparently recorded player has generated skills
- **WHEN** player 2000588349 enters the reference opening with only Determination supplied
- **THEN** the report shows the supplied field and the estimated Crossing and Dribbling before and after the CA fit and overlay
- **AND** he counts in the sparse cohort even though he is a named database player

#### Scenario: A real weakness is raised for comparison
- **WHEN** the census compares complete outfield profiles aged 18–29 with recorded CA 125–155 to copies with each supplied technical rating below 6 lifted to 6
- **THEN** it reports the affected players and ratings, the increase in unrounded CA before offsets and the equivalent cost of holding that ability constant
- **AND** it shows the original and alternative values for 2000241044 and verifies that the comparison changes no actual opening or future random draw

#### Scenario: A held-out rating is hidden
- **WHEN** complete outfield profiles are masked for the generator comparison
- **THEN** both versions receive identical records, masks and player IDs and the report gives per-player errors, cohort sizes and paired changes
- **AND** a missing reference snapshot, different database or changed membership is identified before any threshold is declared met

### Requirement: The census distinguishes target quality from progress at the same ability

The comparison SHALL separate changed opening skills, projected targets and actual gains. For each frozen opening report the score at its unfocused mature targets and the score after retaining every higher opening rating, including scores above 200 before rounding or clipping. Record the affordable room, the largest shortfalls and the number of cases outside the one-point projection tolerance. A projected conflict SHALL be reported separately from an actual PA breach.

Use the five established country panels with their original dates and seeds, add both reported players explicitly and include the existing ordinary and ideal career panels. Compare unchanged rules, revised generation alone, revised development on identical openings and the combined change. Show the effect on actual ratings, strengths and specialities as well as target attainment. Keep the existing below-6 comparison and report key skills starting from 7 to below 16 separately.

#### Scenario: Only the starting ratings change
- **WHEN** a new opening has Dribbling 10 instead of 8 and both players subsequently gain 1
- **THEN** the difference at creation is 2 and the difference in earned gain is zero
- **AND** replaying the old raw opening with the new development rules isolates the effect of development

#### Scenario: An apparently affordable target assumes a loss
- **WHEN** a player of potential 152 has targets worth 152 but the higher of opening and target at each skill would score 154.38
- **THEN** the comparison reports a 2.38-point excess within rounding and identifies the opening strengths responsible
- **AND** the excess is neither a loss the player suffered nor a measured increase in ability

#### Scenario: A career passes an ability milestone
- **WHEN** the weekly score reaches 90%, 98% or 100% of potential for the first time, or reaches the career's highest weekly score
- **THEN** the report shows the date, actual skill vector, fixed opening targets, current limits where observed, raw and displayed gains, gap closed per skill and fraction of eligible key skills closing at least half the gap
- **AND** a skill starting at 8, targeting 12 and currently at 11 closes 75% even if another skill is already above target

#### Scenario: A career falls short or a target moves
- **WHEN** a player falls short of a milestone, has no eligible skills, changes role or plan, loses speed to age or has a missing observation
- **THEN** the report preserves the original player count and eligibility, identifies the applicable case and shows any target movement separately
- **AND** it compares the same players at both milestones with one vote per player, reports non-attainment and empty groups explicitly and never counts missing evidence as success

#### Scenario: Restricted and complete simulations differ
- **WHEN** the comparison includes prescribed careers, restricted stub seasons and a whole-world run
- **THEN** each result identifies its inputs, coverage, completed days, minutes and missing data, with partial runs marked incomplete
- **AND** enabling observation leaves player outcomes and simulation decisions unchanged

### Requirement: The census distinguishes group limits from individual skill limits

The detailed development comparison SHALL show each group's opening allocation, remaining amount before and after the event, applicable pace allowance, cost of accepted new highs and any room restricted by the current position. It SHALL distinguish raw skill points from CA costs and identify the opening position, current primary position and played position separately.

For observed work the report SHALL distinguish absence, no applicable work, an individual age or practice limit, a mature target, limited pace, exhausted group potential, an overall PA restriction and movement too small to represent or display. It SHALL show each applicable stage where several limits contribute. It SHALL distinguish a restored rating, a signed loss and a new high. Where the source only supports family totals or an annual reading, unobserved details SHALL remain unknown. Observation SHALL NOT alter any rating, decision or random draw.

#### Scenario: Another group still has room
- **WHEN** a passing drill offers positive work below the applicable Passing limit with available pace, no technical allocation left and 2.4 CA points left in judgement
- **THEN** the report shows zero accepted gain and identifies exhausted technique, the unaffected 2.4 in judgement and no overall PA block

#### Scenario: One group is paced during a mixed session
- **WHEN** eligible work in technique and judgement would cost 0.2 each, with only 0.05 of technical pace left and sufficient room in every other respect
- **THEN** the report shows the separate reductions to 0.05 and 0.2 within 0.0001 and attributes limited pace to technique alone
- **AND** the actual skill changes still reconcile to the correct sources and existing maturation families

#### Scenario: An unchanged rating in a young player
- **WHEN** Off the Ball rises from 6.572 to 6.866 over four years with a mature target of 7.330, a final practice limit of 6.747 and a match limit of 6.982
- **THEN** the comparison shows a raw gain of 0.294 within rounding, no whole-rating rise and a final match limit below 7
- **AND** snapshots alone cannot establish that every session was blocked or that an overview arrow appeared in the current development year

#### Scenario: Decline, recovery and missing history
- **WHEN** one player recovers 0.20 of a previously measured physical loss and a second has only an older annual report without allocations
- **THEN** the first shows positive restored skill, zero new cost and no change in available mental room
- **AND** the second shows unknown allocations without discarding the historical raw results

### Requirement: Career comparisons test group independence and mental development

The comparison SHALL separate the reference model, reserved growth alone and the final judgement adjustment on identical openings. Keep the ordinary daily schedule, prescribed drills and simulated world results separate. Identify model, data, date, seed, timing, position, treatment, delivered practice and actual minutes wherever available. Show all 14 mental attributes, outfield and goalkeeper skills and the eight lasting physical attributes. Report raw gains, unchanged skills, whole-rating changes and unspent amounts separately. Keep hidden ability, allocation and target evidence confined to diagnostic reports.

For each ordinary starter, substitute and unused career use the frozen skill selection in "Experience develops football judgement at different ages". Show original and revised targets, practice and match limits, gains after one and four years, per-player means and the group medians. Count players and skills separately. Retain the full comparison population alongside the selected sample. Include zero room, zero work, zero weight, high openings and missing observations in the appropriate coverage totals. Identify every difference in source data or sample membership before interpreting the thresholds.

#### Scenario: A target change cannot change the denominator
- **WHEN** two qualifying skills on one player gain 0.10 and 0.50 while a second player's only qualifying skill stays unchanged and its revised target moves outside the selection range
- **THEN** the comparison retains both players and all three skills, with player means 0.30 and 0 and a median of 0.15 within rounding
- **AND** a missing reading is separately identified and cannot be treated as evidence of improvement

#### Scenario: A player appears in more than one opening
- **WHEN** the comparison includes the original and revised openings of 2000588349 and the control 2000241044 alongside the five country panels
- **THEN** the two Raipan histories are labelled separately, the difference at creation is excluded from earned gains and no separate case is added to the panel counts
- **AND** reports for each history identify which inputs came from the database and which were estimated

#### Scenario: A career changes direction
- **WHEN** the same controlled careers are observed at 18, 22, 25, 27, 30, 32 and 35
- **THEN** each group shows remaining potential and individual rating changes, with the median of each player's change from 25 to 30 and from 30 to 32 computed separately for keepers and outfielders
- **AND** the report compares the small-club, supported, strong, unused and ideal paths, including players who never reach PA and those who peak early

#### Scenario: A drill in one group affects a later outcome
- **WHEN** a controlled replay adds work in another group and a whole-season comparison also changes match selection or training quality
- **THEN** the controlled report isolates the cost and pace effects under equal inputs, while the season report shows differences in exposure
- **AND** unobserved causes stay unknown and a partial simulation cannot count as a complete comparison
