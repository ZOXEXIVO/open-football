# core/continent/competitions Specification

## Purpose
Defines the structural rules of continental club competitions: who qualifies from each domestic league, how the group and knockout stages are organized, and when and on which weekday their fixtures fall.

## Requirements

### Requirement: Continental qualification bands follow coefficient rank
Each competition SHALL publish its edition’s access list from the frozen association coefficient order. It SHALL distinguish direct entry, qualifying rounds, cup and holder routes and fallback places. Ranking positions SHALL map to the same places in standings, board decisions and actual draws. Overlapping routes SHALL resolve without duplicated main-stage entrants.

#### Scenario: Top-ranked European country gets four Champions League places
- **WHEN** the access list grants four Champions League places to each of the top four associations
- **THEN** eligible finishers 1–4 from one such association receive the published routes independent of reputation

#### Scenario: A country outside the top 20 gets no Europa League band
- **WHEN** the legacy list grants no Europa League places outside the top 20 and the association ranks 21st
- **THEN** its table displays no such band and retains any Conference route

### Requirement: Continental competitions are scoped to their home continent
Only Europe SHALL run UEFA-style tiers (Champions League, Europa League, Conference League), and only South America SHALL run Copa Libertadores; other continents receive no continental qualification tiers.

#### Scenario: A non-European, non-South-American continent requests qualification tiers
- **WHEN** the continent is neither Europe nor South America
- **THEN** the list of continental tiers for that continent is empty

### Requirement: A country's qualifying league is its non-friendly top flight
League-based entries SHALL use the completed competitive senior top flight for the designated source season. Grouped and split leagues SHALL use all applicable zones and the configured aggregate or playoff result. Separate cup and holder routes SHALL remain available under the access list.

#### Scenario: A country has multiple divisions
- **WHEN** a lower division and a friendly league coexist with one senior top flight
- **THEN** only the top flight supplies league places

#### Scenario: A split campaign
- **WHEN** the second zone provides the annual aggregate winner and the new league season begins before the draw
- **THEN** the recorded winner retains its entry regardless of zone ordering or the new table

### Requirement: Copa Libertadores field is capped
The Libertadores group stage SHALL have 32 confirmed clubs. If routes exceed capacity, the specified qualifying rounds and reallocations SHALL settle the field before the draw. No excess entry SHALL be removed by input order.

#### Scenario: Ten South American nations are ranked
- **WHEN** the access list awards 32 direct places across ten associations
- **THEN** 32 distinct confirmed clubs enter and all receive fixtures

### Requirement: Continental cup group stage and knockout structure
Every confirmed entrant SHALL receive the scheduled fixtures of the selected format. The legacy format and Libertadores SHALL support four-club double round-robin groups, six matches per club over six matchdays, ranked by points, goal difference and goals scored then published tiebreaks. The top two advance. Contemporary UEFA editions SHALL instead use the league phase below. Each completed stage SHALL create its next round once, through quarter-finals, semi-finals and one decisive final. Preserve all earlier ties and the champion.

#### Scenario: A qualified club field of at least 8 clubs is drawn
- **WHEN** 32 confirmed clubs enter the legacy draw
- **THEN** eight groups each play 12 matches over six dates, then 16, eight, four and two clubs contest successive rounds and one champion is recorded

#### Scenario: Fewer than 8 clubs are available for a draw
- **WHEN** fewer than eight clubs or a field incompatible with the configured format are supplied
- **THEN** the incomplete draw reports the missing places without discarding clubs, starting a partial stage or paying participation money

### Requirement: Two-legged knockout ties resolve by aggregate, then shootout
Neither a first-leg draw nor the second-leg score alone SHALL decide a two-leg tie. After the second leg, aggregate goals by team SHALL decide without away goals. A level aggregate SHALL use the edition’s extra-time policy followed by penalties if still required. Goals in extra time SHALL count once in the aggregate. Shootout kicks SHALL remain separate and identify their teams despite reversed venues.

#### Scenario: Aggregate is level and a shootout result is supplied
- **WHEN** A hosts a goalless first leg and B hosts a goalless return and wins the shootout 5–4
- **THEN** B advances and the aggregate remains 0–0

#### Scenario: Aggregate is level and no shootout is supplied
- **WHEN** each home team wins 1–0 and the required deciding period or shootout is missing
- **THEN** the tie remains unresolved with a visible error until a valid decisive result arrives

#### Scenario: Draw on the night
- **WHEN** A wins 2–0 and the second leg ends 1–1
- **THEN** A advances 3–1 without extra time

### Requirement: Continental club fixtures fall on their competition's weekday
Every continental club-competition fixture SHALL be placed on its competition's real matchday weekday. The fixture falls inside the season week that the competition's calendar names for that matchday or leg. This is the same season week grid the international windows use: week 0 begins on the first Monday on or after 29 August. The weekdays are:
- Champions League: Tuesday or Wednesday, with the draw's groups or ties split between the two days.
- Europa League and Conference League: Thursday.
- Copa Libertadores: Tuesday, Wednesday or Thursday, with groups or ties split across the three days.
- Copa Libertadores single-match final: Saturday.

No continental club fixture SHALL be dated inside an international window. At least one Saturday SHALL lie between each window's closing day and the next continental fixture. The Champions League, Europa League and Conference League matchdays that share a number SHALL fall in the same season week. Placement SHALL be deterministic for a given draw. It SHALL hold for every season year, not just years in which a nominal date happens to fall on the right weekday.

#### Scenario: A Europa League group matchday whose nominal date is a Saturday
- **WHEN** the Europa League group stage is drawn in 2026, a year in which the first matchday's former nominal date (19 September 2026) is a Saturday
- **THEN** that matchday's fixtures are dated on Thursday 17 September 2026, the Thursday of season week 2

#### Scenario: Champions League groups are drawn
- **WHEN** the Champions League group stage is drawn
- **THEN** every group-stage fixture falls on a Tuesday or Wednesday, each group plays all six matchdays on the same weekday, and both weekdays are used when there are at least two groups

#### Scenario: Knockout legs are scheduled
- **WHEN** a continental competition schedules a two-legged knockout round
- **THEN** both legs of every tie fall on the competition's weekdays, and the second leg is later than the first

#### Scenario: Placement across several seasons
- **WHEN** the same competition is drawn in 2026, 2027 and 2028
- **THEN** no group-stage or knockout fixture in any of those years falls on a Saturday or Sunday, except a Copa Libertadores single-match final

#### Scenario: No continental night inside a window
- **WHEN** every continental competition is scheduled for each season from 2026 to 2060
- **THEN** no group-stage, knockout or final fixture is dated inside an international window

#### Scenario: A free weekend after every window
- **WHEN** an international window closes on its Tuesday
- **THEN** the next continental fixture of any competition comes after at least one Saturday on which clubs can play a league round with their internationals back

#### Scenario: The three UEFA competitions share their weeks
- **WHEN** the Champions League, Europa League and Conference League schedule the same group matchday or knockout leg
- **THEN** all three fall in the same Monday-to-Sunday week

### Requirement: A club is drawn into at most one continental club competition's field
The competition SHALL track each confirmed main-stage entrant by club and edition across all tiers. A qualifying route SHALL be distinguished from admission to a field. Transfer to a lower tier during qualifying SHALL require the earlier route to have ended and the edition to authorise that path.

#### Scenario: A season's draws are inspected together
- **WHEN** the main-stage draws have completed
- **THEN** every participating club appears once across all fields and each reported entrant has fixtures

### Requirement: A continental tie states what it is worth to each side
For every continental club fixture, the competition SHALL compute an importance score between 0.0 and 1.0 for each
side separately, on the same scale the domestic competitions use.

In a group stage the score SHALL read how much the result can still change the side's fate in its group: high while
qualification is open, and low once the side's place is settled either way. In a two-legged knockout tie the second
leg SHALL read the aggregate score: a level or close tie is a must-win, and a tie already decided by a wide margin is
not. A final SHALL be a must-win.

#### Scenario: A group already won
- **WHEN** a club has secured first place in its group before the last group match
- **THEN** its importance for that match is low, and its opponent's is high if the opponent can still qualify

#### Scenario: A second leg in the balance
- **WHEN** a second leg starts with the aggregate score level
- **THEN** both sides' importance is at the top of the scale

#### Scenario: A second leg already settled
- **WHEN** a side starts a second leg four goals ahead on aggregate
- **THEN** its importance is well below a must-win

### Requirement: A continental fixture is built like a domestic one
A continental fixture SHALL give each side's selection the same matchday context a domestic fixture gives: the stakes
for that side, the club's week across competitions, the club's philosophy, the goalkeeping department's word, the
competition's bench size and eligibility rules, and the club's own first team.

#### Scenario: The keeper order in Europe
- **WHEN** a club with a declared goalkeeping order plays a continental tie
- **THEN** its selection is given that order

#### Scenario: A league match three days later
- **WHEN** a club's continental tie is followed by a league match in three days
- **THEN** the tie's selection is told so

### Requirement: Contemporary European league phases produce complete brackets
The Champions League, Europa League and Conference League SHALL each admit 36 clubs to one table. Each club SHALL face eight distinct opponents in the first two competitions and six in the third, half at home. Respect the configured pots, association restrictions, competition nights and recovery windows. Top eight advance directly to the round of 16. Positions 9–24 play two-legged playoffs for the remaining eight places. Positions 25–36 exit. Use two legs through the semi-finals, then a single neutral final. Assess importance against reachable league-phase boundaries.

#### Scenario: Three draws
- **WHEN** the contemporary UEFA formats are selected
- **THEN** the league phases have 144, 144 and 108 fixtures respectively and each club plays once on each of its matchdays

#### Scenario: Eighth versus ninth
- **WHEN** two clubs at the cutoff end eighth and ninth after tiebreaks
- **THEN** eighth goes directly through and ninth must win a playoff, with no losing entrant silently admitted elsewhere

#### Scenario: Final scheduled
- **WHEN** the semi-finals finish and the date is checked against domestic and international commitments
- **THEN** the two winners meet once at a neutral venue and later ticks create no duplicate fixtures
