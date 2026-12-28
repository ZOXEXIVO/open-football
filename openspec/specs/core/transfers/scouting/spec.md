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

### Requirement: An assignment needs a sporting reason to keep following a player
A club SHALL open or renew active monitoring from an assignment or attended match only when the move reaches the stage required for that search and the club has a sporting reason to follow the player for a particular role. For immediate cover, the available evidence SHALL make him a plausible option at the standard that job demands. For development, the evidence SHALL point to a relevant strength or progress that the club has a credible opportunity to develop. A scout with little evidence SHALL be able to follow a specific promising lead within the club's coverage and capacity and record what the next observation should establish. Low confidence, age, price, parent-club reputation and a matching position SHALL be insufficient on their own.

A routine check or a scout's decision to pass SHALL leave the observation available to the assignment. On its own it SHALL yield zero active watches, public expressions of interest, shortlist places or approaches. The club SHALL need fresh relevant evidence or a different suitable role to reverse a decision to pass.

#### Scenario: An ordinary reserve goalkeeper comes up in several searches
- **WHEN** several major clubs search for first-team goalkeepers and consider an affordable 18-year-old at a prominent club whose only displays are an ordinary reserve appearance and an ordinary domestic cup appearance, with no evidence that he meets their standard or offers a development opportunity
- **THEN** none of those searches starts active monitoring, including after repeated desk checks of the same evidence
- **AND** those checks produce no Interested Clubs entry or offer

#### Scenario: A scout at the reserve fixture passes
- **WHEN** a scout attends a reserve fixture for a goalkeeper brief, watches the goalkeeper play and concludes that his performance falls short of that brief
- **THEN** the assignment retains the dated firsthand observation and the club opens no active file from it

#### Scenario: The same goalkeeper could cover a smaller club's vacancy
- **WHEN** a club with an attainable goalkeeper vacancy judges that the same player's observed performances meet its backup standard and the move clears the stage required for the search
- **THEN** its scout can follow him privately even with a modest projection, and this decision alone does not declare public interest

#### Scenario: A major club sees a reason for a second look
- **WHEN** a major club with a suitable development opportunity sees a young keeper repeatedly claim difficult crosses against strong opposition but lacks evidence of his distribution under pressure
- **THEN** its scout can open a private file and record distribution under pressure as the question for the next covered match, even with low overall confidence

### Requirement: A scouting department closes a file when the case for it has gone
Once a week, each club SHALL read again every file it holds on another club's player: monitoring rows, watchlist places, staff recommendations and shortlist places. A file whose move no longer reaches the stage that kind of file needs SHALL be closed, and the club SHALL remember when it last read him and what stopped the move.

For ongoing assignment and match monitoring, the club SHALL also review the specific role and the evidence supporting further observation. It SHALL close unsupported follow-ups, including those created before this rule was introduced, while retaining dated observations and other independently supported files on the player. Reviewing the same evidence SHALL NOT count as a fresh viewing.

A club with a live negotiation for a player SHALL keep its file on him until the negotiation resolves.

#### Scenario: He moved out of the club's reach
- **WHEN** a club holds a monitoring row on a player who has since signed a contract at a wage the club could not hold for one shirt
- **THEN** the next weekly review closes the row

#### Scenario: A file that still stands is kept
- **WHEN** a club holds a monitoring row on a player whose standing still fits it and whose sporting case for that role still holds
- **THEN** the weekly review leaves the row and its observations as they are

#### Scenario: A negotiation holds the file open
- **WHEN** a club's standing no longer fits a player it is in live talks for
- **THEN** its file on him stays until the talks resolve

#### Scenario: A one-check file survives from an earlier version
- **WHEN** the club's only basis for keeping an old assignment file active is one inconclusive check months ago, with no credible follow-up for that brief and no live negotiation
- **THEN** the next weekly review ends active monitoring for that file in the club and player scouting views, even if the club could afford the player
- **AND** any independently supported file for another brief survives with its original observation date and count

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

A scout's firsthand match assessment SHALL belong to a specific covered fixture, player and observer. It SHALL reflect the minutes the player was on the pitch, role and opposition known to the scout, and recorded actions or rating for that fixture. An unused substitute, an omitted player and an abandoned visit with no observed play SHALL yield no firsthand playing assessment. Historical records SHALL retain their dates and source. Reviewing a past appearance can inform a report but SHALL NOT count as another match attended. The club SHALL distinguish an unrated appearance from a poor one.

#### Scenario: The target stays on the bench

- **WHEN** the target has a strong season record but never plays in the match the scout attends
- **THEN** the visit is recorded as attended and the player's firsthand sample and performance confidence do not increase

#### Scenario: The latest game contradicts the season average

- **WHEN** a scout watches an otherwise reliable midfielder repeatedly lose the ball under pressure in the role requested
- **THEN** the report can express that reservation, identify this match and preserve the stronger longer-term evidence

#### Scenario: Only the team sheet survived

- **WHEN** an old record confirms an appearance but lacks individual minutes, actions or a rating
- **THEN** the scout can credit the confirmed involvement and leaves the missing details unknown

#### Scenario: Training is separate from fixture attendance

- **WHEN** a scout watches an invited drill before any fixture involving the player
- **THEN** the club records no match visit, performance, minutes or appearance for that drill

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

### Requirement: Scouts follow the football played at the borrower

Active loans SHALL enter local and covered foreign scouting on the same sporting evidence as comparable owned players. Discovery SHALL include the fielding division, covered competitions, eligible assignments, breakouts, watchlists, staff leads and existing files. A continental appearance or a listing SHALL NOT be a prerequisite. The existing standing, sporting purpose, evidence thresholds, capacity and stage for each action SHALL apply. A loan from a major club alone SHALL confer no assessment of ability.

#### Scenario: S01 A loan within Italy

- **WHEN** a Serie A prospect moves to Serie B, starts regularly and meets the sporting and standing tests for a covered Serie B vacancy
- **THEN** an eligible rival can begin monitoring him in the next applicable search despite no continental games, prior file or listing

#### Scenario: S02 A breakout in a smaller division

- **WHEN** two otherwise equal, affordable loanees play comparable minutes and one stands out repeatedly in the requested duty
- **THEN** the stronger case earns earlier attention and can win the single follow-up visit

#### Scenario: S03 A familiar local opponent

- **WHEN** a club with limited scouting reach has an attainable opening and current evidence from a loanee in its own division
- **THEN** the loan can enter the local follow-up queue even if the club does not normally scout the parent's overseas league

#### Scenario: S04 An ordinary loan at a famous club

- **WHEN** the only distinguishing fact about an untested loanee is the reputation of his parent
- **THEN** that fact cannot establish a sporting reason to monitor or outscore relevant verified work by another candidate

#### Scenario: S05 An affordable next loan

- **WHEN** a player's permanent wage is beyond the observer but a later supported loan could fit the club's role, division and wage share
- **THEN** the club can follow that specific route and enquire about future availability without opening a purchase or a simultaneous loan

#### Scenario: S06 A return after a strong season

- **WHEN** a monitored player returns to the parent while an observer still needs his position
- **THEN** the club rechecks standing and availability and can revive or progress the existing case from borrower evidence without waiting for a parent appearance

#### Scenario: S07 The role goes away

- **WHEN** a club fills the future vacancy that justified following a loanee and has no other case or live talks
- **THEN** the next review closes that watch, retaining the observations and original dates

### Requirement: An attended game can reveal a player on either side

A scout actually covering a fixture SHALL be able to identify relevant performers on either team, including unexpected opponents. The observed performance SHALL identify the player, fielding side, fixture, opposition, assignment or subsequent question, observer, role, minutes and known actions or assessment. An opponent outside the original assignment SHALL need a supported follow-up for a real duty. One visit SHALL consume one visit's capacity. Only football observed or otherwise available to the club SHALL support its decisions.

The scout SHALL be able to identify a participant who normally belongs to another squad of the fielding club. A player named but unused provides no match evidence.

#### Scenario: A scout sees a first-team guest

- **WHEN** a scout attends a senior fixture and a player from the youth or reserve side takes the field in a relevant role
- **THEN** the scout can report the actual display for the first team under the player's existing identity, while an unused guest earns no report

#### Scenario: S08 The scout came to see the other team

- **WHEN** a scout covers a Serie B side and an opposing loanee repeatedly beats its full-back in a role the scout needs
- **THEN** the scout can open a private follow-up for that winger naming this fixture, the opponent he faced and what to check next

#### Scenario: S09 The unexpected keeper

- **WHEN** a scout watching forwards sees the opposing keeper excel under crosses and his club has a separate plausible goalkeeping need
- **THEN** the scout can refer the performance to the keeper search without grading the player as a forward or creating an unrelated offer

#### Scenario: S10 A defender makes the difference

- **WHEN** a centre-back on loan repeatedly neutralises the watched striker with relevant recorded actions but has no goals or assists
- **THEN** the defensive brief can favour him for another look without an attacking contribution

#### Scenario: S11 A player changes the game from the bench

- **WHEN** a loanee appears late against the covered side and plays well for a few minutes
- **THEN** the scout can report the impact and seek confirmation with less confidence than after sustained comparable play

#### Scenario: S12 A bigger test

- **WHEN** two otherwise comparable loanees meet the same duty and only one succeeds repeatedly against credible stronger opponents
- **THEN** the stronger test raises confidence for an opening at the higher standard

#### Scenario: S13 A second opinion contradicts the first

- **WHEN** a follow-up visit reveals a limitation relevant to the intended role after an outstanding first game
- **THEN** the club can lower its assessment, redirect the next question or pass while keeping both reports

#### Scenario: S14 The player never enters

- **WHEN** the scout attends but the named loanee stays on the bench or is ineligible against his parent
- **THEN** the visit can identify other performers, with no fresh playing assessment or negative grade for the unused player

#### Scenario: S15 Only the report reached the office

- **WHEN** a club saw a public performance summary or planned a visit it never made
- **THEN** it can use the permitted lead with its source and uncertainty but claims no firsthand attendance

#### Scenario: S16 One match appears on both assignments

- **WHEN** a scout covers both clubs and two searches reference the same performance before a weekly refresh
- **THEN** there is one visit by that scout and one exposure to the performance per observing club, with both relevant duties preserved

#### Scenario: S17 An opponent beyond reach

- **WHEN** the scout sees an exceptional loanee whose standing makes every proposed route implausible
- **THEN** the assignment can retain the factual sighting but produces no active monitoring, public interest or approach

### Requirement: Interest can progress without becoming universal

A club SHALL be able to compare an active loanee with owned, free and future candidates for the same job. Relevant recent evidence SHALL affect priority under scarcity. An unanswered question, elapsed time or a scout's attendance alone SHALL NOT count as an offer or a player's knowledge of interest.

#### Scenario: S18 A chance for a less heralded player

- **WHEN** a cheaper regular on loan repeatedly performs the needed job while a more prominent prospect has little usable evidence
- **THEN** the regular can win the shortlist place and progress to an owner enquiry

#### Scenario: S19 A lead grows cold

- **WHEN** an initial standout is followed by a long period without relevant evidence and no comparable role in which to test him
- **THEN** his priority falls in favour of fresh, attainable leads and no new observation is inferred

#### Scenario: S20 Silence after the visit

- **WHEN** an observer privately follows a loanee but makes no contact
- **THEN** the player cannot treat the watch as a competing offer, request an exit on the strength of the secret file or report an agreement

### Requirement: Scouts exchange private leads about emerging players

Scouts SHALL be able to share recent, attributable interest in players with sustained excellent performances in weaker leagues or youth football. Another club with a scout covering that market SHALL be able to prioritise its own assessment. Independent sources SHALL increase that priority within a bounded scouting workload. Repetition SHALL NOT manufacture new observations, ability, value, public interest or offers.

#### Scenario: S21 Word spreads from a smaller league

- **WHEN** a scout follows a player after a series of strong appearances in a lower division
- **THEN** another scout covering that market can hear who recommended him and when, and give him an earlier look for a relevant opening

#### Scenario: S22 A youth player makes a name for himself

- **WHEN** an academy player strings together excellent competitive displays without a senior appearance
- **THEN** a scout can pass on a lead identifying the youth side, role and original performance, while occasional friendly appearances alone generate no such lead

#### Scenario: S23 Independent interest gathers

- **WHEN** scouts from different clubs independently back the same player after seeing different performances
- **THEN** the player can rise further in a receiving scout's queue, with a limit on the combined lift and no increase to his assessed ability or confidence

#### Scenario: S24 The same story comes back around

- **WHEN** several people repeat the same account, the original scout hears it back or the weekly process runs twice
- **THEN** the originating club cannot endorse its own tip and one source or one performance contributes at most once without refreshing the original date

#### Scenario: S25 Talk dies down

- **WHEN** performances fall away, the player moves to another club or the last relevant evidence ages out
- **THEN** the old lead loses priority and expires without deleting the original reports

#### Scenario: S26 A lead is only a reason to look

- **WHEN** the receiving club has no suitable vacancy or coverage, cannot support the move, or has used its scouting capacity
- **THEN** the rumour cannot bypass those limits, count as an attended fixture, become a public offer or alter the player's expectations on its own

### Requirement: Youth performances can earn the first scouting file

The weekly scouting review SHALL consider recent sustained competitive youth form for attainable roles in covered markets throughout the year. It SHALL apply the existing youth breakout threshold and position weighting without a senior league reputation discount. For roles poorly described by goals and assists, repeated observed work relevant to the duty SHALL also qualify for consideration through a role assessment. Scouting SHALL support a first look without a prior file, staff tip, senior appearance or listing. An observer SHALL need coverage, capacity, an evidenced sporting purpose and a route permitted for private monitoring.

#### Scenario: A productive winger earns a first look

- **WHEN** a U19 winger with 18 goals and two assists in 19 starts and two substitute appearances is the only qualifying candidate for a covered development opening, the observing club has capacity and the move permits private scouting
- **THEN** the next weekly review opens a monitoring record for that player with the youth evidence and the duty to check
- **AND** a club in the same circumstances abroad can make the same discovery during a closed transfer window

#### Scenario: A goalkeeper attracts interest through his work

- **WHEN** a scout with one available visit compares two otherwise equal attainable youth keepers for a role demanding shot stopping and one repeatedly saves a greater share of comparable shots faced
- **THEN** the scout gives the stronger observed case priority without requiring a goal, assist or senior appearance

#### Scenario: A club passes or lacks capacity

- **WHEN** the run consists only of ordinary friendlies, the role is already covered with no development opportunity, the player is outside reach or the scouting department has no free capacity
- **THEN** the review opens no new monitoring record on that basis and creates no public interest or approach

### Requirement: A youth scouting case follows the attainable move

A club SHALL weigh an attainable development purchase and a supported loan independently. For a player already on loan it SHALL evaluate the date he can join and direct enquiries to his owner. It SHALL retain the evidence dates and distinguish private monitoring, declared interest, negotiations and completed registrations. Repeated reads of the same evidence SHALL neither refresh its age nor count as attended matches.

#### Scenario: Only a subsequent loan is affordable

- **WHEN** a covered U19 standout is on loan, the observer cannot afford a purchase, and a later loan fits the observer's vacancy, wage share and standing
- **THEN** the observer can open a private file and enquire about availability after the spell without opening a second active loan or claiming a current signing
- **AND** the current borrower and parent do not appear as outside scouts

#### Scenario: A scout follows up

- **WHEN** a new covered performance confirms the role, the owner can agree a future sale, the club approves the affordable candidate and the move reaches the relevant stages
- **THEN** the file can progress to a shortlist, genuine interest and talks with the owner for the permitted date, using the existing transfer records

#### Scenario: Last season's evidence grows old

- **WHEN** a club rereads a recent youth run across the season break and no new performances arrive
- **THEN** the original fixtures remain available with diminishing priority, a desk review adds no visit, and the file closes under ordinary freshness and relevance rules if no other case or live talks remain

### Requirement: Scouting decisions follow the latest supported level and development forecast

The recruiting club SHALL assess the requested duty on the same worldwide senior scale as coaches, using its own accessible evidence and the assigned scout's judgement. A match report SHALL distinguish the performance seen that day from the scout's assessment across the available record. The current opinion SHALL be able to rise or fall at the next review with relevant evidence. A review SHALL preserve the source, date and judgement of earlier reports and count each performance once, even when two scouts watched it.

A search for immediate help SHALL use current ability in the role and confidence in that ability. A development search SHALL weigh credible improvement with confidence in the projection separately. An unknown forecast SHALL supply no claimed growth. The distinction SHALL persist through monitoring, recommendation and shortlist decisions even where two candidates would show the same stars. Existing access, capacity, financial constraints and permitted stages of pursuit SHALL remain in effect.

#### Scenario: An optimistic report is revised down

- **WHEN** a scout originally projects a youth player to reach an elite level and later observes repeated struggles on moving up to comparable senior duties
- **THEN** the current file can lower its projection and prefer another credible development candidate at the next review
- **AND** the original dated assessment remains attributable to its author

#### Scenario: Readiness and development support different choices

- **WHEN** two attainable players in the same displayed Ability band have similar costs, one is more reliable for today's job and the other has a stronger, independently supported prospect of improvement with a place to develop
- **THEN** the immediate search can prefer the first and the development search can prefer the second
- **AND** replacing the second player's development evidence with a high-confidence assessment of current ability alone removes the advantage from projected improvement

#### Scenario: A second opinion on a debut

- **WHEN** two scouts disagree on one outstanding debut and a meeting reviews both reports twice
- **THEN** the file retains both views of one set of minutes, gains no further confidence from the repeat review and has no supported development trend from that game alone
- **AND** further distinct performances can resolve the disagreement without access to the selling club's private training

#### Scenario: A strong recommendation still needs a feasible move

- **WHEN** the revised assessment places a prospect first but the club can only monitor him privately
- **THEN** the club can keep following him within its coverage and capacity and cannot advance him to a shortlist or negotiation

### Requirement: A coach can introduce an underused player to a borrower's scouts

When the owner has evidence that a player could fill a reachable first-team opening, its staff SHALL be able to send a private loan recommendation naming the player, proposed duty, football sought and supported terms even without a recent senior appearance or a breakout performance. The recipient SHALL judge the lead against its own vacancy, accessible evidence, loan eligibility, coverage and scouting capacity. It SHALL be able to use an existing assessment or seek an observation that could resolve a specific uncertainty. The recommendation alone SHALL supply no independent assessment, viewing, public interest or offer.

#### Scenario: A keeper has one youth appearance

- **WHEN** the owner can support its recommendation, a covered smaller club needs a first-choice keeper, the loan permits private scouting, an available scout has a specific question about his handling and this is the only qualifying lead
- **THEN** the recipient follows up privately for that role even with one youth appearance, no senior appearances and no previous file
- **AND** a later independent report supporting the role can lead to negotiations through the ordinary checks

#### Scenario: A player has yet to play publicly

- **WHEN** the owner's coach has relevant local observations, a reachable club has a suitable vacancy and the player lacks a public assessment
- **THEN** the owner can propose an assessment and the borrower can use its own dated evidence or defer for an observable opportunity
- **AND** the borrower gains no access to the owner's private training records, hidden abilities or unsupported performance grades

#### Scenario: A recommendation is repeated

- **WHEN** the same recommendation reaches a club twice without new evidence, or its only relevant vacancy has been filled
- **THEN** the repeated contact adds no viewing or confidence and the club closes any follow-up that has lost its sporting basis
- **AND** a club outside reach or without available scouting capacity cannot use the referral to bypass those limits

### Requirement: A borrower can assess a recommended player without a fixture

When a recommended player lacks enough accessible playing evidence for a real senior opening and has no timely match to watch, a borrower with permission to scout that loan, coverage and available staff SHALL be able to arrange a private visit to a forthcoming relevant session with the owner. The vacancy and the proposed duty SHALL justify a specific question. An existing assignment for that exact duty SHALL NOT be a prerequisite. The visit SHALL use the same limited staff time as other scouting work. The club SHALL use sufficient existing evidence directly.

A recommendation or booking alone SHALL create no assessment, active monitoring, public interest, offer or claim on the player. A club SHALL end outstanding work when its vacancy, access, invitation or authority to pursue the player lapses. An unchanged refusal SHALL stand. Repeated messages SHALL neither duplicate a visit nor extend the life of an observation.

#### Scenario: A small club needs a starter

- **WHEN** a smaller club has an attainable opening for a first-choice keeper, its available manager covers scouting, it can privately pursue a recommended U20 player and no fixture can answer its question in time
- **THEN** the club can arrange to watch the player in goal without first opening a youth recruitment assignment
- **AND** the reserved staff time is unavailable for another visit at the same time

#### Scenario: Two players compete for one visit

- **WHEN** two recommendations qualify for the same vacancy and the club can cover only one observation
- **THEN** the club prioritises the stronger case for that job on available evidence and cost and defers the other
- **AND** neither a repeated invitation nor a famous parent gives the second player an extra visit

#### Scenario: The opening closes before the visit

- **WHEN** another signing fills the role or the owner withdraws the player before the session
- **THEN** the club cancels the follow-up, releases the unused capacity and gains no report

#### Scenario: The borrower already knows the player

- **WHEN** the borrower has adequate current observations for the proposed duty or can resolve its question from a covered performance
- **THEN** it uses that evidence without waiting for a training visit or counting a second viewing

### Requirement: A senior vacancy can lead to a permanent approach for a loanee

A club recruiting for immediate first-team use SHALL consider attainable current and returning loanees on current performance in the required role, actual minutes, availability at the required date and the full cost of a permanent deal. A modest or unknown forecast of improvement SHALL NOT exclude a player from that comparison. The borrower can use the football it has seen and a third club SHALL need its own accessible evidence. A club selecting the player SHALL pursue the owner through the appropriate purchase process, preserving valid observations and outstanding agreements at return.

#### Scenario: A rival needs a regular full-back

- **WHEN** a full-back proves himself on loan in a lower division, a covered rival's immediate vacancy can wait until his return, the rival ranks him first and a purchase is admissible
- **THEN** it approaches the owner for a permanent move after the spell even without a development assignment or evidence of high resale value
- **AND** if the player returns before talks begin, the club rechecks its case on the same dated performances without requiring another match at the parent

#### Scenario: The vacancy cannot wait

- **WHEN** the buyer needs a starter before a loan can lawfully end or could only pay a subsidised loan wage
- **THEN** the player cannot fill that permanent job on those terms and a later loan remains a separate decision

### Requirement: Investigate blocked players at stronger clubs

A borrower SHALL be able to seek evidence for a vacancy when an overlooked player at a stronger club has little senior exposure. The club SHALL distinguish uncertainty from an adverse assessment.

#### Scenario: An overlooked player

- **WHEN** a smaller club can afford a blocked reserve with relevant experience and needs evidence about his role
- **THEN** it can investigate the player within scouting capacity and judge the response using evidence available to the borrower

### Requirement: An opening or revised offer prompts a decision on existing evidence

When a senior duty opens or approved terms bring a previously unaffordable loan within reach, the recruiting club SHALL reconsider relevant known candidates at its next eligible review. It SHALL compare the available evidence with the actual job, incumbents and attainable alternatives. It SHALL approach a preferred candidate who clears the required stages, identify a specific question for observation, defer with a reason or pass. Reconsideration alone SHALL produce no new viewing, confidence or public interest.

#### Scenario: A youth regular already has reports

- **WHEN** a club holds current observations for a winger it could not buy, the owner offers a supported loan, a rotation duty opens and the winger now ranks first for that job on adequate evidence
- **THEN** the borrower opens loan talks at the next eligible review if it has capacity and the gate permits negotiation, without waiting for another appearance
- **AND** the evidence keeps its original dates and other clubs with no corresponding need acquire no interest

#### Scenario: A thin squad needs cover

- **WHEN** a small club identifies a senior deputy vacancy, can pursue an available keeper on the offered terms, lacks enough match evidence and has an observer available
- **THEN** it can seek an assessment for that duty even without a purchase search or an existing file on him
- **AND** an assessment below the required standard can end the case even when the offer costs nothing

### Requirement: A missed observation can be followed by a training visit

When a planned loan observation yields no usable performance, the club SHALL reassess the outstanding question at the next review. While the duty, permission, coverage, capacity, registration and time remain suitable, it SHALL use new relevant evidence or arrange one replacement observation at an upcoming relevant session within the original visit period. If neither is possible it SHALL record the obstacle and release unused capacity. Only football actually observed SHALL inform the private assessment.

#### Scenario: The goalkeeper never left the bench

- **WHEN** the player sits through the match the scout attended, the only open question concerns handling and an authorised keeper session and the observer are available before the window and visit expire
- **THEN** the borrower books that session in place of the inconclusive visit without waiting for it to expire
- **AND** the bench appearance earns no assessment and a completed observation leads to one decision for the borrower

#### Scenario: The follow-up falls through

- **WHEN** the player misses the replacement drill, the position is filled or the authorised visit period ends
- **THEN** the club records the missed observation or closure without inventing evidence or extending the visit by a repeated invitation
- **AND** any independently justified scouting record keeps its own evidence and dates

### Requirement: An exceptional youth result can prompt an early assessment

At the next weekly review a scout covering a competitive youth league SHALL consider a verified individual hat-trick or better from a single fixture for a relevant, attainable opening, including across borders and outside a registration window. A club with capacity, permission and no stronger competing case SHALL open a private follow-up identifying the original fixture and the duty to verify. This first look SHALL be independent of any newspaper selection and the minimum sample for sustained form. It SHALL NOT confer a season breakout, an attended observation, an ability increase, a public pursuit or an offer.

#### Scenario: A four-goal midfielder has only one youth appearance

- **WHEN** a winger scores four in a scheduled U18 league match, changes age group and has no match to watch, and an eligible foreign club covering that league has one suitable opening and a free scout
- **THEN** the club can identify the performance and, with permission, arrange a relevant training assessment even with no previous file
- **AND** the coach and scout can reach different judgements from subsequent evidence

#### Scenario: The report circulates without new evidence

- **WHEN** a newspaper, a scout and a repeated weekly review all refer to the same fixture
- **THEN** the club considers one dated performance and the lead loses priority and expires without corroboration
- **AND** an ordinary friendly or a league outside the scout's coverage supplies no such lead

### Requirement: A foreign club can seek its first assessment for a real vacancy

A club with a specific senior vacancy and permission to investigate a loan SHALL be able to pursue a publicly available player within its scouting reach without an invitation or an existing report from the owner. When current evidence is insufficient, it SHALL compare the value of resolving the uncertainty with its other scouting work. It SHALL use existing adequate evidence, seek permission for a relevant observation, or record a specific reason to pass or defer. Each club SHALL act only on information it can legitimately obtain.

#### Scenario: The borrower knows the league and the owner has no local contacts

- **WHEN** a smaller European club covers the player's league, needs a goalkeeper it can register, has capacity to investigate the only credible affordable candidate and lacks a reliable assessment of him
- **THEN** it seeks an assessment for that duty even if the club has never borrowed from his owner and the owner has no recent scouting file in its country
- **AND** if the player has no upcoming match, permission and an available observer can lead to a relevant training visit before the decision deadline

#### Scenario: A keeper could challenge a weak incumbent

- **WHEN** the current goalkeeper order is full, a starter has proved inadequate, there are uncommitted starts and a plausible unassessed candidate could compete for the job
- **THEN** the club can investigate whether he could earn those starts without first promising them
- **AND** the existing order stays in force until independent evidence supports a change under the normal goalkeeper review

#### Scenario: An assessment resolves the question

- **WHEN** a visit gives the borrower sufficient evidence that the player is its preferred feasible option and all approach conditions hold
- **THEN** it pursues terms at the next actionable review while the job remains open
- **AND** inadequate ability for the duty, an existing refusal or a filled position leads to a recorded decision without another identical visit

#### Scenario: Several searches converge on one scout

- **WHEN** a foreign search and the owner's recommendation identify the same player and duty while another player competes for the only available observation
- **THEN** the scout can book only one visit, selected on the sporting question, achievable terms and time available
- **AND** the other case keeps its reason and next action, and a repeated message cannot refresh a report or create public interest

#### Scenario: A club cannot observe the player

- **WHEN** the route is prohibited, the observer lacks coverage, the owner refuses access or no lawful appointment can be made in time
- **THEN** the club records the obstacle without generating an assessment or making an unsupported offer
- **AND** the owner's reputation and private knowledge of the player confer no scouting evidence

### Requirement: Scouting memory preserves distinct duties at the same position

The recruiting club SHALL retain the duty, side, observation date, source and confidence of its assessments across changes of brief. Its latest judgement for a vacancy SHALL weigh relevant evidence by reliability, recency and applicability to that duty. An observation in another role can inform transferable aspects of the job. A more recent observation alone SHALL NOT replace stronger evidence for the requested work. The same judgement SHALL inform further visits, loan projections, permanent approaches and sporting commitments.

#### Scenario: A defensive report follows an attacking one
- **WHEN** a full-back has struggled on the overlap but earns a more recent strong report for defending deep
- **THEN** an overlapping brief keeps the evidence about his attacking contribution
- **AND** the defensive grade cannot by itself justify promising attacking starts or cancelling a needed attacking assessment

#### Scenario: A single cameo and a reliable record
- **WHEN** a brief recent appearance conflicts with several well-observed starts in the same duty
- **THEN** staff can revisit the uncertainty without discarding the supported record
- **AND** repeated relevant performances can still change their assessment in either direction

#### Scenario: Hidden ratings do not change the club's offer
- **WHEN** observable evidence, reputation, commitments and decision seed stay fixed while an internal ability rating moves from 149 to 150
- **THEN** the club's assessment, role proposal and release conditions are unchanged
