# core/match/squad/selection Specification

## Purpose
Determines the matchday squad for a fixture — eligibility, the starting XI, the bench, and how the opponent's known threat profile shapes those choices.

## Requirements

### Requirement: Matchday squad selection — eligibility
For a given fixture, the system SHALL determine each player's eligibility to be selected from hard eligibility blocks
that exclude him and soft eligibility limits (e.g. returning from injury) that penalize rather than exclude him.

The hard blocks SHALL be:
- injury;
- international duty;
- a suspension that applies in this fixture's competition;
- a cup tie: he has already appeared for another club in this season's edition of the competition;
- his loan: a borrowed player SHALL NOT be selected against the club that owns him;
- an agreed move: a player whose club has accepted a bid for him, or whose transfer is agreed, SHALL NOT be selected.

The agreed-move block SHALL give way only when the side could not otherwise name eleven players with a goalkeeper
among them. Every block SHALL be read from the party that owns the fact, and SHALL apply alike in league, domestic cup
and continental fixtures.

A player's transfer-market status short of an agreed move (listed, requested, unhappy) SHALL NOT make him ineligible.

#### Scenario: Injured player cannot be selected
- **WHEN** a player is currently injured
- **THEN** that player is hard-blocked from selection for the fixture regardless of other factors

#### Scenario: Player returning from injury can still be selected under pressure
- **WHEN** a player is in a recovery/return-to-fitness period but not hard-blocked
- **THEN** that player remains selectable with a penalty applied to their selection score rather than being excluded outright

#### Scenario: Cup-tied player excluded from a specific competition
- **WHEN** a player is cup-tied to a different club for the competition of the current fixture
- **THEN** that player is excluded from selection for that fixture even if eligible for other competitions

#### Scenario: A loanee does not face his parent club
- **WHEN** a club's fixture is against the club that owns one of its borrowed players
- **THEN** that player is not named in the eleven or on the bench, and he is selectable again for the next fixture

#### Scenario: A sending-off in Europe does not cost a league match
- **WHEN** a player is sent off in a continental tie and his club's next fixture is a league match
- **THEN** he is eligible for the league match and is blocked from his club's next continental tie

#### Scenario: An agreed move in a must-win match
- **WHEN** a club has accepted a bid for a starter and its next fixture is a must-win league match with a full squad available
- **THEN** he is not named in the eleven or on the bench

#### Scenario: An agreed move at a club that cannot name eleven
- **WHEN** the same club has only ten other eligible outfield players
- **THEN** he is selectable for that fixture

#### Scenario: A listed player stays selectable
- **WHEN** a player is transfer-listed and no bid for him has been accepted
- **THEN** he is eligible exactly as an unlisted player is

### Requirement: Matchday squad selection — fixture context and starting XI
The system SHALL choose the starting XI as one assignment of players to the shirts of the formation. The assignment
SHALL maximise, over the whole XI, each player's fit for his shirt today together with the football the manager's
plan owes him.

Fit SHALL reflect the coach's reading of position familiarity, demonstrated role performance, form, match readiness, medical advice, partnerships and the opponent's observed threats. Rotation discipline, star favouritism, academy trust, tactical flexibility and medical caution SHALL shape that judgement and how far the coach uses the room a fixture leaves. Where credible readings for a shirt overlap, the coach's ability to judge and work with youngsters and his willingness to take a risk SHALL influence whom he trusts to deliver today. A clear sustained gap for this job SHALL outweigh a preference for giving youth a chance.

The weight of the football owed SHALL be one continuous quantity, the room the fixture leaves. Room SHALL fall as the
fixture's stakes for this side rise, reaching nothing at a must-win, and SHALL rise when a fixture that matters more
to the club lies within a few days in any competition. The system SHALL NOT switch between named selection policies
at thresholds of importance. It SHALL NOT add a term keyed to the competition's name, the stage of a bracket, a
squad-status label or an age bracket.

The system SHALL classify the fixture and tactical objective from the competition and stakes. This covers routine league games, title races, relegation six-pointers, derbies, cup rounds, continental knockouts and friendlies, and objectives such as protecting a lead, chasing the game or developing players. League, domestic cup and continental fixtures SHALL use the same context from the side's stakes, its week, the opposition, club philosophy, goalkeeping advice and competition rules.

A player pinned by the manager SHALL start whenever he is eligible.

#### Scenario: Cup final classified distinctly from an early cup round
- **WHEN** the fixture is the last round of a domestic cup competition
- **THEN** it is classified as a cup final rather than a cup early-round or cup-knockout fixture, and selection weighs it accordingly

#### Scenario: Fixture congestion increases rotation pressure
- **WHEN** the selecting club has a competitive fixture in any competition within a few days of the current one
- **THEN** selection has more room to rotate than for a club with no nearby fixtures, in proportion to how much that other fixture matters against this one

#### Scenario: A cautious coach rotates less aggressively
- **WHEN** the responsible coach's profile reflects high conservatism and rotation discipline
- **THEN** the selection scoring favors sticking with established first-choice players over an otherwise-similar coach with low rotation discipline

#### Scenario: A must-win leaves no room
- **WHEN** a fixture's stakes for the selecting side are at their highest and a fit first choice with a clear advantage for today's shirt is well ahead of his planned share
- **THEN** he starts, and owed minutes carry zero selection weight

#### Scenario: Two near-equal fixtures are picked alike
- **WHEN** two fixtures differ in stakes by a small amount and nothing else differs
- **THEN** the two starting XIs differ by at most one player

#### Scenario: The same club is read the same way in Europe
- **WHEN** a club plays a continental tie
- **THEN** its selection reads the same philosophy, the same declared goalkeeping order and the same plan as in its league fixture that week

#### Scenario: A close call in a cup final

- **WHEN** an eligible young full-back has repeatedly dealt well with the type of winger he will face, has trained well, and the fit senior has a small advantage from a longer record
- **THEN** a youth-skilled coach prepared to trust those displays can start the youngster in the final, while a more cautious coach can start the senior on the same record
- **AND** the youngster can win that decision even with no minutes owed

#### Scenario: The youngster would be exposed

- **WHEN** the same prospect has repeatedly struggled with that assignment and the fit senior is clearly better supported for it
- **THEN** both coaches start the senior in the must-win, given the same eligibility, pins and formation

### Requirement: Matchday squad selection — opponent-aware threat profile

The system SHALL derive a continuous profile of an opponent's pace in play, aerial threat, pressing intensity, low-block likelihood, set pieces, wide threats on each flank and central overloads from its known shape and accessible match performances. Each threat SHALL fall back toward a neutral judgement when observations are sparse, stale or absent.

#### Scenario: Strong aerial opponent raises the aerial-threat signal

- **WHEN** covered matches repeatedly show the opponent winning aerial contests and creating chances from crosses
- **THEN** the coach gives aerial cover more weight in his matchups

#### Scenario: No opponent roster available falls back to neutral

- **WHEN** neither a usable roster nor relevant performance evidence is available
- **THEN** the coach uses a neutral profile

#### Scenario: A known roster with little observed football

- **WHEN** the club knows an opponent's names and shape but has yet to see how its wide players perform
- **THEN** the wide-threat estimate stays uncertain and changing those players' raw skills alone has no effect on selection

### Requirement: Matchday squad selection — bench composition
The system SHALL select a bench of the size the fixture's competition allows from the remaining eligible,
non-starting players.

The bench SHALL name exactly one goalkeeper whenever one is available. It SHALL name a second only when the
competition's bench has twelve places or more.

The outfield places SHALL first cover the starting XI: each line of the team on the pitch (central defence, the wide
defenders, central midfield, the wide and attacking players, the forward line) SHALL have a substitute the coach
would use there before any place is filled on quality alone. The remaining places SHALL consider tactical balance,
the planned match scenarios and the football the plan owes. When the fixture leaves room, one place SHALL go to a
player on a development role in the plan who is eligible and has a credible case for the job in this fixture.

For routine competitive selection the coach SHALL compare a developmental outfielder with eligible alternatives for the same job, whether the player is offered by a feeder side or already on the main roster. An unknown comparison, a vacant roster place, a single strong youth performance or an unused bench seat alone SHALL confer no readiness credit. When established players lack current graded displays, the coach SHALL consider their documented senior involvement, role and training. Selection SHALL respect existing fixture rules, manager pins and goalkeeper cover. If credible eligible options cannot cover a required line or complete the legal squad, the coach SHALL be able to select the best eligible emergency option for that fixture.

#### Scenario: Position coverage on the bench
- **WHEN** the starting XI is thin at a given position group relative to the rest of the squad
- **THEN** bench selection favors including cover for that position group over an otherwise higher-rated player at an already well-covered position

#### Scenario: A bench of seven never names two keepers
- **WHEN** a competition allows seven substitutes and the club has three fit goalkeepers
- **THEN** the bench names one goalkeeper and six outfield players

#### Scenario: A larger bench where the competition allows it
- **WHEN** a competition allows nine substitutes and the club has twenty fit outfield players
- **THEN** the bench names nine players

#### Scenario: A prospect's seat on a quiet night
- **WHEN** a fixture leaves a lot of room and the plan holds a fit prospect on a development role with credible evidence for the job
- **THEN** he is named on the bench ahead of a senior player who covers a line already covered

#### Scenario: No seat on a night that matters
- **WHEN** the fixture is a must-win
- **THEN** every bench place is filled for the match in front of the team

#### Scenario: Opening day with incomplete assessments
- **WHEN** the senior side can cover the XI and bench with fit players experienced at this standard and the only evidence for a development striker is a handful of lower-level appearances
- **THEN** the striker stays out of the routine senior squad, both when offered by a feeder team and when temporarily carried on the main roster

#### Scenario: A genuine shortage ends
- **WHEN** injuries leave a striker prospect as the best legal cover for a required role in a domestic or continental fixture and the established players return for the following game
- **THEN** he can travel for the first fixture and the coach reassesses him against the returning players for the next one

### Requirement: Rotation follows football owed, not the competition's name
How much of a first-choice XI a club fields SHALL follow from three readings only: the stakes of the fixture for that
club, the club's week across its competitions, and how far each player stands from the share of football the plan
gives him. A domestic cup tie, a continental tie and a league match with the same three readings SHALL be picked
alike.

#### Scenario: A small club hosts a giant in the cup
- **WHEN** a lower-division club meets a far stronger club in a domestic cup round with no other fixture that week
- **THEN** it fields its strongest available XI

#### Scenario: A giant visits a small club in an early round
- **WHEN** a strong club with a league match three days later meets a far weaker club in an early cup round
- **THEN** most of its XI are players behind their planned share, and a first-choice player who is himself behind his share may still start

#### Scenario: The league match before a decisive European night
- **WHEN** a club plays a routine league match three days before the second leg of a continental tie that is level
- **THEN** it rests several first-choice players in the league match and fields its strongest XI in the tie

#### Scenario: A group match with nothing on it
- **WHEN** a club's place in a continental group is already settled before its last group match
- **THEN** it picks that match as it would a league match with nothing on it

#### Scenario: A full week between league matches
- **WHEN** a club with no other competition plays league matches a week apart
- **THEN** its XI changes little from one match to the next

### Requirement: The goalkeeper is the declared one
The starting goalkeeper SHALL be the keeper the club's goalkeeping order declares for the fixture. That is the
declared number one whenever he is eligible, except in:
- a fixture of the competition declared as the deputy's, up to the round the declaration reaches;
- a fixture for which the goalkeeping department holds a live nomination that the manager acts on;
- a fixture from which the department advises resting a shaken number one and the manager acts on it.

When the declared keeper is not eligible, the next keeper in the declared order SHALL play. The system SHALL NOT
choose a goalkeeper by comparing per-match scores of fatigue, football owed, market status or loan fees, and a
congested week SHALL NOT rest a goalkeeper. A club with no declared order SHALL field its best eligible goalkeeper by
what its coaches can observe. A goalkeeper pinned by the manager SHALL play.

#### Scenario: A routine league match in a crowded week
- **WHEN** a club plays three matches in eight days and its number one is fit
- **THEN** he starts all three unless one of them belongs to the deputy's competition

#### Scenario: The deputy's cup
- **WHEN** the domestic cup is declared as the deputy's up to the quarter-final and the club plays a third-round tie
- **THEN** the deputy starts, whoever the opponent is

#### Scenario: Past the declared round
- **WHEN** the same club reaches the semi-final
- **THEN** the number one starts

#### Scenario: The number one is injured
- **WHEN** the declared number one is injured
- **THEN** the declared deputy starts every fixture until he returns

### Requirement: Selection reads only what a coach can observe

Formation fit, the depth chart, goalkeeper declarations and fallback, grooming, first-team call-ups from other club sides, starting shirts, bench cover, omissions and every emergency fill SHALL use the selecting staff's available football evidence. The declared keeper order, eligible manager pins, coverage and existing eligibility rules SHALL apply. Known positions, registration, fixture conditions and medical restrictions are available facts. Changes solely to numerical skills, current ability or potential ability SHALL leave every selection and its sporting reasons unchanged with the same evidence, identities and decision seed.

#### Scenario: Two keepers who look alike

- **WHEN** a goalkeeper’s raw skills and hidden ability change between two otherwise identical selection cases with the same observations and declarations
- **THEN** both cases produce the same goalkeeper order and matchday selection

#### Scenario: An emergency fill

- **WHEN** a side must fill a shirt without a natural specialist
- **THEN** it uses eligible cover with the strongest observed case or, with no evidence to distinguish candidates, a repeatable choice among eligible cover

#### Scenario: An opportunity changes the next team sheet

- **WHEN** a first-team substitute handles the assigned role well in a meaningful stint and repeats it in later matches
- **THEN** the subsequent assessment and competition for that shirt can improve
- **AND** being listed among unused substitutes contributes no playing performance

### Requirement: Every side of a club picks from a plan
A club's B, second, reserve and youth sides SHALL pick their teams by the same mechanism as the first team: fit for
the shirt and football owed under that side's plan, within the room the fixture leaves. What differs between sides
SHALL be one continuous weight, how far the side exists to develop players, which sizes the plan's shares toward the
players the staff believe in and widens the room an ordinary fixture leaves.

#### Scenario: A B team in a real league
- **WHEN** a B team in a senior league holds a 19-year-old the staff rate highly and a 26-year-old who is slightly better today
- **THEN** over a season the 19-year-old starts more of its matches

#### Scenario: A B team's decider
- **WHEN** the same B team plays a match that decides its promotion
- **THEN** it fields its strongest available XI

#### Scenario: A youth league fixture
- **WHEN** an under-18 side plays an ordinary league fixture
- **THEN** its minutes are shared across the squad by how much the club believes in each player, as before

### Requirement: A season of team sheets reads like football
Over a stubbed season, the first teams of top-division leagues SHALL produce team sheets inside the reference bands
the selection census carries.

#### Scenario: The settled league XI is kept
- **WHEN** the census reads XI changes from one league match to the next
- **THEN** the mean is between 1.5 and 3.0

#### Scenario: Cup ties are rotated, not replaced
- **WHEN** the census reads XI changes going into a domestic cup tie across all rounds and clubs
- **THEN** the mean is between 4.0 and 6.5

#### Scenario: European weeks are rotated
- **WHEN** the census reads XI changes after four days' rest or fewer
- **THEN** the mean is between 3.0 and 5.0

#### Scenario: Football is spread through the squad
- **WHEN** the census reads the share of a club's league starts taken by its eleven most-used players
- **THEN** the mean is between 68% and 77%

#### Scenario: Benches
- **WHEN** the census reads benches of nine or fewer
- **THEN** fewer than 1% name two goalkeepers

#### Scenario: Goalkeepers
- **WHEN** the census reads every starting XI of the season
- **THEN** no side starts an outfield player in goal while its club has a fit goalkeeper free that day

### Requirement: Reserve rotation preserves the senior matchday goalkeeper places

When releasing players for another club side, the club SHALL reserve the eligible keepers its competitive first team would name as starter and first goalkeeper substitute on the protected fixture dates. It SHALL use the fixture’s declared order, nomination, pins and eligibility when known, then reassess at selection if circumstances change. An assignment for match fitness or emergency cover SHALL last only for the fixture and SHALL respect donor cover, registration, bench limits and one side per player per day.

#### Scenario: Two teams play on Saturday

- **WHEN** the first team and second team play on the same day, the fit number one and deputy are on the main roster, and the second team could also use the deputy for minutes
- **THEN** the number one starts the ordinary league game and the deputy takes the first goalkeeper bench place, even if an unproven third keeper is fresher or further behind his planned minutes

#### Scenario: The deputy’s cup tie

- **WHEN** the next competitive match belongs to the deputy under the club’s cup declaration and both senior keepers can play
- **THEN** the deputy starts and the number one remains available for the first goalkeeper bench place, subject to any applicable manager pin or acted-on departmental advice

#### Scenario: A one-match call-up ends

- **WHEN** a competition suspension rules out the deputy, a development keeper is eligible and free to cover, and the deputy returns for the following league fixture
- **THEN** the development keeper can cover the first fixture, his permanent placement is preserved, and the eligible deputy resumes his usual job for the next fixture

#### Scenario: The deputy gets reserve football

- **WHEN** the deputy needs match fitness, meets the reserve competition rules and no first-team match in the protected window needs him
- **THEN** he can appear for the reserves and retain the same first-team role for the next senior fixture

### Requirement: Force Match Selection pins the player to the first team

When a club's first team has a competitive fixture, a player at that club with Force Match Selection set SHALL be placed with the first team for that fixture and SHALL start when he is eligible and a legal XI can accommodate him, regardless of the club side he is registered with and regardless of another side of the club playing that day. The first team's matchday pool SHALL include him even when another side of the club plays, and the side that fields him SHALL be the first team. A pinned player claimed by the first team SHALL represent no other club side on that day. Hard eligibility SHALL take precedence: a pinned player who cannot be named by the first team SHALL not be named by any of the club's sides on that day. On a day when the club's first team has no competitive fixture, the setting SHALL have no effect on match selection and his registered side SHALL select him by its ordinary rules. Sides below the first team SHALL not treat the setting as a forced start. Switching the setting on SHALL act only on match selection; with all football evidence held equal, toggling it SHALL leave his regular squad and his club's employment and market decisions identical. Minutes and performances he actually records can inform later decisions.

#### Scenario: Juventus and Juventus U20 play on the same day

- **WHEN** a fit, eligible forced winger belongs to Juventus U20 and both sides can field their own teams
- **THEN** he starts for Juventus' first team, appears on exactly one team sheet and remains on the U20 roster

#### Scenario: Palermo and Palermo U20 play on the same day

- **WHEN** a fit, eligible forced goalkeeper belongs to Palermo U20 and both sides can field their own teams
- **THEN** he starts in goal for Palermo's first team, appears on exactly one team sheet and remains on the U20 roster

#### Scenario: The first team has no competitive fixture

- **WHEN** the U20 side plays on a day when the first team has no competitive fixture
- **THEN** the setting forces no start and the U20 side selects him by its ordinary rules

#### Scenario: The pinned player is ineligible for the first team

- **WHEN** he is suspended for the first team's competition and the U20 side also plays that day
- **THEN** he is named by neither side that day

#### Scenario: The club assigns a forced reserve player to cover a first-team absence

- **WHEN** the first team has a competitive fixture, the club would assign him to cover the same absence with the setting off, and he is eligible to start
- **THEN** the senior side starts him and the setting adds no second claim on him; he remains on his regular squad

#### Scenario: A forced goalkeeper sits in the B team

- **WHEN** the first team has a competitive fixture, the forced goalkeeper is registered with the B side and he is eligible to start
- **THEN** he starts in goal for the first team

#### Scenario: A forced goalkeeper moves between squads

- **WHEN** the club moves a forced goalkeeper from its first team to its B side and the first team has a competitive fixture that day
- **THEN** he starts in goal for the first team and remains with the B side in his regular squad
- **AND** if he is suspended for the first team's competition, he is named by neither side

#### Scenario: Switching the setting on changes only match selection

- **WHEN** reviews of the same club are compared with the setting on and off and all football evidence is equal
- **THEN** his regular squad and his club's employment and market decisions are identical, and only the first team's matchday selection changes
