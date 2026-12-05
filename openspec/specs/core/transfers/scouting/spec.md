# core/transfers/scouting Specification

## Purpose
Beyond its `recruitment/` child, this directory's own files run one club's
scouting day: assignment scanning and observation (`assignment.rs`), the
performance-breakout discoverability signal (`breakout.rs`), tunable scouting
config (`config.rs`), the scout-market desk that opens and closes scouting
corridors (`desk.rs`), available-player market-exposure scoring
(`exposure.rs`), what a scout concludes from observable signals
(`judgement.rs`), the year-round breakout watch (`watch.rs`), and the club's
standing watchlist of names (`watchlist.rs`).

## Requirements

### Requirement: A breakout player must clear a discoverability threshold to enter scouting attention
The system SHALL compute a 0-100 breakout score for standout non-star performers from position-weighted output, discounted by league reputation (except for youth squads), and SHALL only treat a player as a breakout once that score clears a fixed threshold.

#### Scenario: Breakout threshold gates discovery
- **WHEN** a player's breakout score is 45.0 or higher
- **THEN** he becomes eligible to enter club watchlists and recommendation flows as a breakout candidate

#### Scenario: A player's own desire to leave can lower his discovery bar
- **WHEN** a player privately wants to leave and the watching league's reputation exceeds his own club's league reputation by 1200 or more
- **THEN** his effective breakout/discovery bar is lowered, down to a floor of 22.0

### Requirement: Every scouting route opens a file through the shared gate
The system SHALL open or deepen a club's scouting attention on a player only on the gate's reading of that move, whichever route found him:

- the scan a scout runs for an open transfer request;
- a match a scout attends, and a domestic cup tie that shows a player to the clubs watching;
- the year-round breakout watch;
- the standing watchlist and the files opened from it;
- a report carried over from an earlier window;
- a name recalled from the club's memory of players it has seen.

A route that watches all year SHALL ask for "may be privately scouted". The request scan, which is filling a shirt in the window it is shopping in, SHALL ask for "may open negotiation".

The reputation of the country a player plays in SHALL NOT decide whether a club may watch him. His level, his wage and the club's market decide, as the gate reads them.

#### Scenario: A watchlist does not hold a player the gate would not let the club watch
- **WHEN** the weekly watchlist refresh considers a top-flight squad player for a club in a division he refuses, and he would be the largest improvement on the club's incumbent
- **THEN** he is not put on the club's watchlist, and no file is opened on him

#### Scenario: A report from last window is read again before it is used
- **WHEN** a new window opens and a club holds a report from the last one on a player who has since moved to a division and a wage the club's standing no longer fits
- **THEN** the report seeds no assignment and no file

#### Scenario: A standout in a match the scout attended
- **WHEN** a scout attending a reserve match sees a standout whom the gate does not let his club watch
- **THEN** no file is opened on him

#### Scenario: A countryman abroad may be watched from a smaller country
- **WHEN** a club in a small country considers a countryman on the fringe of a club in a far stronger country, whose floor has widened to the club's division and whose asking wage the club could hold
- **THEN** the club may watch him, although the country he plays in outranks its own

### Requirement: The standing watchlist ranks improvement among players the club could pursue
The system SHALL fill each briefed shirt's watchlist from players whose standing fits the club, and SHALL rank them by how much they would improve on the incumbent. How far a player stands above the club SHALL NOT by itself put him on the list.

A shirt briefed with no fee envelope SHALL watch only players who could come without a fee: those their club would lend, and those whose contracts are running out.

#### Scenario: The best player in the world pool is not the first name on a small club's board
- **WHEN** a small club's shirt has two candidates: a far stronger player whose standing does not fit the club, and a modest improvement whose standing does
- **THEN** only the second is on its watchlist

#### Scenario: A shirt with no fee envelope
- **WHEN** a shirt is briefed with no fee envelope and its candidates are a player under a long contract whom his club is not lending, and a player his club has listed for loan
- **THEN** only the loan-listed player is on its watchlist

### Requirement: A scouting department closes a file when the case for it has gone
Once a week, each club SHALL read again every file it holds on another club's player: monitoring rows, watchlist places, staff recommendations and shortlist places. A file whose move no longer reaches the stage that kind of file needs SHALL be closed, and the club SHALL remember when it last read him and what stopped the move.

A club with a live negotiation for a player SHALL keep its file on him until the negotiation resolves.

#### Scenario: He moved out of the club's reach
- **WHEN** a club holds a monitoring row on a player who has since signed a contract at a wage the club could not hold for one shirt
- **THEN** the next weekly review closes the row

#### Scenario: A file that still stands is kept
- **WHEN** a club holds a monitoring row on a player whose standing still fits it
- **THEN** the weekly review leaves the row and its observations as they are

#### Scenario: A negotiation holds the file open
- **WHEN** a club's standing no longer fits a player it is in live talks for
- **THEN** its file on him stays until the talks resolve

### Requirement: The desk keeps names behind every starter the club may lose
For each first-choice player the club may lose, the recruitment desk SHALL hold a short standing list of players who
could take his shirt at his level, kept current by the same weekly reading as the rest of its files. A starter is one
the club may lose when any of these holds, each adding to one continuous likelihood: the club has put him on the
market, he has asked to leave, another club has approached for him, his contract is running down, his age is near
the point his position declines, or his level stands well above the club's own.

The names SHALL be players the club could plausibly sign: within reach of its standing and of the fee the starter
would bring. The list SHALL be judged against the starter himself, not against the division's standard.

#### Scenario: A star other clubs want
- **WHEN** a club's best midfielder has drawn two approaches this season and stands well above the club's level
- **THEN** the desk holds names of midfielders near his level whom the club could sign with his fee

#### Scenario: A settled regular
- **WHEN** a 26-year-old first choice has a long contract, no suitors and no wish to leave
- **THEN** the desk holds no list behind him

#### Scenario: Out of reach
- **WHEN** a player at the starter's level would never join a club of this standing
- **THEN** he is not on the list, however good a replacement he would be

### Requirement: A vacancy with names behind it does not start from nothing
When a vacancy opens for a shirt the desk holds names behind, those names SHALL be the search's first candidates and
the scouting already done on them SHALL count. The club SHALL be able to approach the best of them without repeating
the observation a new search needs. A vacancy with no names behind it SHALL go through the ordinary search.

#### Scenario: Ready on the day
- **WHEN** a club sells a starter it held three scouted names behind
- **THEN** it can make its first approach within days, not after a fresh round of scouting

#### Scenario: A sale nobody saw coming
- **WHEN** a settled regular is sold to an offer the club could not refuse and the desk held no list
- **THEN** the search runs as any new search does, at the vacancy's urgency

### Requirement: The recruiting club ranks candidates for the job it is offering

A search to play now SHALL rank candidates on observed positional fit, attainable playing standard, availability, cost and confidence. A modest assessed ceiling or small resale margin SHALL allow a player to compete for such a job on permanent, free or loan terms. A development search SHALL also value credible growth, the quality of evidence for it and a viable place to play. The search, shortlist and board hearing SHALL carry the same purpose. Staff assessments SHALL use observable evidence and scouting uncertainty. A birthday or an undisclosed ability ceiling SHALL NOT establish a prospect's case by itself.

#### Scenario: A useful young professional moves down a level

- **WHEN** a smaller club has a senior vacancy and an affordable 21-year-old with little assessed growth would improve that shirt more than a costlier, less ready prospect
- **THEN** the club ranks the ready player first for the vacancy and can open the permanent negotiation through the usual gate

#### Scenario: The same player can be borrowed

- **WHEN** the same club cannot fund the transfer fee, the parent would lend him, and its share of his wage is affordable
- **THEN** its loan search can advance him for that same senior job even with modest growth and ordinary match ratings

#### Scenario: A scout has a different brief

- **WHEN** two teenagers cost the same and would contribute equally today, but repeated observations support greater growth for one and both have viable places to develop
- **THEN** a development shortlist ranks the better-evidenced upside higher

#### Scenario: Depth has a use for experience

- **WHEN** an experienced player can fill a short cover need better than a younger candidate of comparable cost, and the player's fitness and availability support the term
- **THEN** the club can rank him first for that brief

### Requirement: Preferred ages express a club's taste in a player

Scouting assignments, shortlist fallbacks and the board SHALL treat preferred ages as gradual preferences for a typical career trajectory. Observed progress, position, current contribution, fitness, contract horizon and a viable role SHALL determine whether an unusual candidate merits pursuit. Football eligibility rules specific to the competition still apply. A coach's personal interest SHALL be attributable to a player the club could plausibly pursue.

#### Scenario: A late-developing goalkeeper

- **WHEN** a goalkeeper with a recent sustained improvement and a credible succession role passes the once-preferred upper age of a development search
- **THEN** the club can still scout, shortlist and pursue him on that evidence

#### Scenario: A birthday between observation and negotiation

- **WHEN** an otherwise identical senior candidate crosses a preferred age during the week between observation and negotiation
- **THEN** his age preference changes gradually and the club can carry the same evidence through both stages

### Requirement: A first-team appearance can earn a prospect a scouting visit

A recruiting club SHALL weigh verified senior involvement when deciding whom to observe for an attainable role and whom to advance on comparable assessments. The evidence SHALL have positive weight from the first appearance, including an ordinary substitute display. Its weight SHALL reflect the standing of the side and competition, the club's coverage, how recently the player played and the amount of football he completed. Additional appearances SHALL have diminishing marginal weight. Strong independent evidence of suitability SHALL be able to outweigh a few appearances at a famous club. Private observation, shortlisting and negotiation SHALL continue to require their respective move stages.

#### Scenario: One scouting visit available

- **WHEN** a club covers the Spanish market, both candidates are within reach for the same role, and two otherwise equivalent teenagers differ only in two recent Real Madrid first-team cameos
- **THEN** the club gives earlier scouting attention to the one who played, even with no goals, assists or standout rating, and can open a private file explaining that choice

#### Scenario: Two appearances on different stages

- **WHEN** a scout covers both competitions equally and two comparable prospects have played the same minutes with the same ordinary performances, one for a prominent first team at a higher competitive level
- **THEN** that player attracts more initial attention, and if both later earn equal assessments for an affordable vacancy his experience can decide who receives the paid approach

#### Scenario: A starter makes the stronger case

- **WHEN** a paid-transfer search for immediate cover compares that prospect with a similarly affordable player whose sustained starts at the required level give stronger evidence of positional fit and readiness
- **THEN** the regular can rank first and receive the approach

#### Scenario: The evidence ages and travels only as far as the club can scout

- **WHEN** otherwise equal candidates have the same two appearances at the same level, one this month and the other several seasons ago
- **THEN** the recent pair earns more attention in a covered market, and a club whose standing or market reach precludes private scouting opens a file on neither player

### Requirement: Scouts can act on a future signing alongside today's vacancy

A recruitment department SHALL be able to open a development search when senior positions are filled or a separate first-team search is already funded. It SHALL compare a scouted player's current level, observed trajectory, the uncertainty of that assessment, expected cost and routes to suitable competitive football with the alternatives already available to the club. The purpose and evidence SHALL reach the shortlist and the board. The available fee, wages, supervision and viable playing opportunities SHALL limit the number of simultaneous projects.

#### Scenario: An established winger and a future winger

- **WHEN** a club is recruiting a senior winger and its scouts identify an affordable teenager in the same position with a credible two-season route to the first team through a smaller club
- **THEN** both searches can progress in the same window, each against its own budget and intended role

#### Scenario: There is a better prospect already at the club

- **WHEN** a purchase and an academy graduate would use the same remaining loan opportunity and the graduate makes the stronger sporting case at lower cost
- **THEN** the club can prioritise the graduate and defer the purchase or keep watching the external player

#### Scenario: Two cameos start the inquiry

- **WHEN** a high-profile debut brings a prospect to a scout's attention but gives little evidence of his likely progress or a future buyer
- **THEN** the club can request another observation, and approving a development purchase still requires a credible sporting or financial case

### Requirement: Continental appearances draw interest from a wider set of clubs

A club covering a senior continental tournament SHALL be able to discover a prospect through a match he played there even if it seldom scouts his domestic league. A verified appearance in the Champions League, Europa League, Conference League or Copa Libertadores SHALL widen his potential audience according to the tournament's reach and each club's own scouting resources. Among eligible clubs with comparable vacancies, terms and assessments, recent continental appearances SHALL lead to interest from more distinct clubs than otherwise equivalent domestic appearances when additional clubs cover the tournament. The effect SHALL be observable in clubs opening files and, where their assessments and available roles support it, in enquiries and offers. The weight of the evidence SHALL reflect the competition, known round, opposition, recency and actual involvement. Repeated observations of one player by one club SHALL count once at each stage of interest.

#### Scenario: Two Europa League cameos draw a new foreign enquiry

- **WHEN** two otherwise comparable, affordable 18-year-olds play the same minutes with ordinary ratings for similar sides, one in two Europa League ties and one in two domestic fixtures, and a foreign club with a suitable vacancy watches the tournament but rarely scouts that league
- **THEN** the European appearances can bring the first player onto that club's watchlist and lead it to enquire through its normal transfer search, in addition to the clubs already watching him at home

#### Scenario: The scout can distinguish a cameo from a run of knockout starts

- **WHEN** the same scout sees one prospect's late Champions League group-stage cameo and another's several recent knockout starts against strong opponents, with comparable performances per minute
- **THEN** both receive attention and the scout has stronger grounds to advance the regular starter to an approach for a demanding role

#### Scenario: The round matters even at equal minutes

- **WHEN** two comparable prospects play the same minutes against similarly strong opposition in the same continental competition, one in a decisive semi-final and one in a low-stakes early match
- **THEN** a club covering both gives more weight to the semi-final appearance and can identify the round that influenced its decision

#### Scenario: Tournament coverage has a limit

- **WHEN** a Brazilian teenager plays in the Copa Libertadores and one interested club covers that competition while another has neither tournament nor domestic coverage
- **THEN** the first can discover him through the match, the second gains no scouting file from it, and each counts only stages it actually reaches

### Requirement: A scouting visit records what happened in the watched fixture

A scout's firsthand assessment SHALL belong to a specific covered fixture, player and observer. It SHALL reflect the minutes the player was on the pitch, role and opposition known to the scout, and recorded actions or rating for that fixture. An unused substitute, an omitted player and an abandoned visit with no observed play SHALL yield no firsthand playing assessment. Historical records SHALL retain their dates and source. Reviewing a past appearance can inform a report but SHALL NOT count as another match attended. The club SHALL distinguish an unrated appearance from a poor one.

#### Scenario: The target stays on the bench

- **WHEN** the target has a strong season record but never plays in the match the scout attends
- **THEN** the visit is recorded as attended and the player's firsthand sample and performance confidence do not increase

#### Scenario: The latest game contradicts the season average

- **WHEN** a scout watches an otherwise reliable midfielder repeatedly lose the ball under pressure in the role requested
- **THEN** the report can express that reservation, identify this match and preserve the stronger longer-term evidence

#### Scenario: Only the team sheet survived

- **WHEN** an old record confirms an appearance but lacks individual minutes, actions or a rating
- **THEN** the scout can credit the confirmed involvement and leaves the missing details unknown

### Requirement: The recruiting club compares candidates on performances relevant to the brief

Pool scans, match attendance, watchlists, carried files, staff tips, shortlists and emergency recruitment SHALL judge sporting fit from accessible past performances and the club's own observations. Position, availability, market reach, fee, wages and the existing rules for pursuing a move SHALL still constrain which candidates can progress. Public reputation or a high-profile appearance can draw attention. The standard reached or ability projected for a duty SHALL need relevant evidence. A candidate with little coverage and a plausible route to the job SHALL be eligible for further observation within the department's existing capacity.

#### Scenario: A full-back performs the job the manager requested

- **WHEN** two attainable players have comparable playing time at left-back, one regularly advances the ball and creates chances while the other repeatedly stops wide attacks
- **THEN** changing the brief between overlapping and defensive duties can reverse their order on the same recorded football

#### Scenario: A prospect with little coverage gets a look

- **WHEN** the club needs cover, its reachable pool includes an eligible player with a credible appearance or playing-position lead but too little match evidence to compare him, and the scout has capacity
- **THEN** it can send the scout for another look and record which part of the role needs checking

#### Scenario: The market scan cannot filter by an invisible player rating

- **WHEN** only a player's raw skills or hidden abilities change and all known football, terms, club decisions, market facts, observer and seed stay fixed
- **THEN** the same candidates are discoverable, and that player's invitation to watch, report, shortlist and recruitment recommendation are unchanged
