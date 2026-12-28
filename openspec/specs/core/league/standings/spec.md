# core/league/standings Specification

## Purpose
Owns the league's derived-from-results state that is not the table itself: aggregate statistics and rankings, and per-team streak/rivalry/race dynamics.

## Requirements

### Requirement: Match results update league statistics and player rankings
Processing a finished match SHALL update the league's aggregate statistics (goals, results distribution, competitive-balance signal) and refresh top-scorer, top-assist, and clean-sheet rankings, scoped strictly to players on teams competing in that league.

#### Scenario: Country with multiple divisions
- **WHEN** a country has a Tier-2 striker with more goals than the Tier-1 league's leading scorer
- **THEN** the Tier-1 league's top-scorer ranking is computed only from Tier-1 teams and does not surface the Tier-2 player

### Requirement: Team streaks and rivalry dynamics update after each match
After each match result, the league SHALL update each team's winning, unbeaten and losing streak counters and derby/rivalry recognition, and periodically refresh title-race, relegation-battle, and European-qualification-race framing from the current table. The league SHALL NOT keep a separate per-team momentum value.

#### Scenario: Team on a winning run
- **WHEN** a team wins several consecutive matches
- **THEN** its winning-streak counter increases with each win, and its losing-streak counter resets to zero

### Requirement: Clinching depends on remaining sporting possibilities
A club SHALL receive a title milestone once when the title is mathematically certain. The test SHALL use the actual remaining fixtures of every contender, effective points, available points per match, governing tiebreaks and any title playoff. Games in hand, unplayed stages and rescheduled fixtures SHALL count. The milestone SHALL report the leader’s own remaining fixtures.

#### Scenario: Third place still has games in hand
- **WHEN** the leader is clear of second but third can still overtake by winning its games in hand
- **THEN** no title is announced

#### Scenario: A long season
- **WHEN** a 46-game division is checked on days after game 38 and the leader finally clinches with three left
- **THEN** the counts remain valid and exactly one title milestone states three games to spare

#### Scenario: Playoff crown
- **WHEN** a club wins the regular standings of a playoff-crowned league
- **THEN** no title is declared until the final is decided

### Requirement: Score records and goalkeeper rankings reflect completed play
Highest scoring match SHALL compare the sum of both teams’ goals, excluding shootout kicks. Clean sheets SHALL be attributed to eligible keepers from their actual stints, concession times and league qualification criteria. Replaying a result SHALL leave both rankings unchanged.

Post-match relationships SHALL recognise service together only over overlapping stints. Scorer recognition SHALL follow the recorded scoring side and credit.

#### Scenario: An own goal and a change of partners
- **WHEN** a defender scores an own goal and two opposing centre-backs take turns playing the same position in a clean sheet
- **THEN** the defender receives no scorer admiration from his team and the centre-backs earn no partnership credit for shared minutes

#### Scenario: Five followed by three
- **WHEN** 5–0 is followed by 2–1
- **THEN** the record still names the 5–0 fixture

#### Scenario: Clean-sheet leader
- **WHEN** an eligible keeper finishes two league games without conceding and has a separate cup clean sheet
- **THEN** the league ranking shows two, including after recomputation

### Requirement: Rivalries have sporting histories
Historical and local rivalries SHALL retain their provenance. Repeated title races, consequential knockout ties and contentious recorded football incidents SHALL be able to create or intensify a sporting rivalry. The competitive component SHALL decay without renewed contention. Match importance, news and supporter reactions SHALL use the same pair and intensity.

#### Scenario: Repeated deciders
- **WHEN** two clubs with no recorded historical rivalry repeatedly contest finals and later spend seasons apart
- **THEN** sporting intensity rises and subsequently falls while a recorded historical derby elsewhere persists
