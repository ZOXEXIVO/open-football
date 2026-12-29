# core/match/squad/selection Specification

## Purpose
Determines the matchday squad for a fixture — eligibility, the starting XI, the bench, and how the opponent's known threat profile shapes those choices.

## Requirements

### Requirement: Matchday squad selection — eligibility

For each fixture the club SHALL check the player's current spell, required registration or valid exemption, matchday limits, medical availability, international duty and applicable suspensions before selecting the XI or substitutes. Injury, absence on duty and any unsatisfied hard condition SHALL exclude the player. A recovery limit short of a medical block SHALL influence the coach's judgement without barring selection. Prior appearances and a loan against the parent SHALL block selection only when the competition, edition, phase and permitted loan terms require it.

The club SHALL normally withhold a player after an accepted bid or agreement for immediate departure. Only this precaution may be waived if the side cannot otherwise field eleven with a goalkeeper. Listing, a request to leave, unhappiness, an accepted future bid or a signed future transfer SHALL leave the player selectable for his currently registered side on sporting merit until the move takes effect. An agreement alone SHALL confer no playing rights on the future employer.

The same facts SHALL govern call-ups, pins, emergency fills, starting and bench eligibility, opportunity tracking and omission reasons. Ineligibility SHALL NOT count as a tactical snub or create a second registration grievance.

#### Scenario: Injured player cannot be selected
- **WHEN** a player is currently injured
- **THEN** that player is hard-blocked from selection for the fixture regardless of other factors

#### Scenario: Player returning from injury can still be selected under pressure
- **WHEN** a player is in a recovery/return-to-fitness period but not hard-blocked
- **THEN** that player remains selectable with a penalty applied to their selection score rather than being excluded outright

#### Scenario: A domestic omission includes the bench
- **WHEN** a domestic league requires a submitted list and a pinned senior keeper outside it has no valid exemption
- **THEN** he cannot be called up, start or sit on the bench even if no registered keeper is available
- **AND** he can play in a cup that admits him independently and gains no tactical omission for the league fixture

#### Scenario: Cup-tied player excluded from a specific competition
- **WHEN** a player appeared for another club in the same edition of a cup whose rules bar a second club
- **THEN** he is excluded for that cup and may play in a separate competition or a phase that permits his prior appearance
- **AND** merely sitting unused on the bench does not trigger an appearance-based restriction

#### Scenario: A loanee does not face his parent club
- **WHEN** the current league bars a borrowed player from facing his parent
- **THEN** he is absent from both the XI and the bench for that fixture
- **AND** he remains selectable against the parent in a UEFA tie where the rules permit it and he is registered

#### Scenario: A sending-off in Europe does not cost a league match
- **WHEN** a player is sent off in a continental tie and his club's next fixture is a league match
- **THEN** he is eligible for the league match and is blocked from his club's next continental tie

#### Scenario: An agreed move in a must-win match
- **WHEN** a club has accepted an immediate bid for a starter and its next fixture is a must-win league match with a full squad available
- **THEN** he is not named in the eleven or on the bench

#### Scenario: An agreed move at a club that cannot name eleven
- **WHEN** the player preparing for immediate departure is fit and eligible and the club has only ten other eligible players including a goalkeeper
- **THEN** he may complete the eleven and no registration rule or suspension is waived

#### Scenario: A listed player stays selectable
- **WHEN** a player is transfer-listed and no bid for him has been accepted
- **THEN** he is eligible exactly as an unlisted player is

#### Scenario: A signed pre-contract in spring
- **WHEN** a player signs to leave in July but remains his current club's best eligible choice in April
- **THEN** he may still start in April on merit and the coach may also plan minutes for his successor
- **AND** the July buyer cannot select him in April

#### Scenario: An accepted future bid during a live loan

- **WHEN** a loanee has an accepted bid for summer delivery and later agrees personal terms while playing for his borrower
- **THEN** he is as selectable as an otherwise identical loanee at both stages and his eligible matches still count towards the borrower's commitments

#### Scenario: A future buyer and a current owner are different opponents
- **WHEN** the borrower faces the future buyer and later the parent before the loan ends
- **THEN** the pending sale adds no block against the buyer and only an applicable parent restriction can bar him on account of the loan

#### Scenario: Registration must wait

- **WHEN** the player is back with his parent awaiting the buyer's window
- **THEN** only the current registration can support selection, subject to all ordinary competition restrictions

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

For every competitive first-team fixture, the club SHALL reserve each player with Force Match Selection set for the first team, regardless of his regular squad or other club fixtures that day. The first team SHALL consider him even when his usual side plays and SHALL start him when he is eligible and a legal XI can accommodate him. No other club side SHALL name him that day, including when a first-team restriction prevents his selection.

The club SHALL use the setting effective when it selects its teams. The setting SHALL survive season rollover and internal squad moves during a continuous spell with the playing club. A change made after the teams are selected SHALL leave the completed selection intact. When several pins cannot all fit the XI, the club SHALL use its deterministic choice among eligible pinned players for the available goalkeeper and outfield places.

Eligibility SHALL follow the actual competition and fixture. Only a suspension applicable to that fixture SHALL block a start on disciplinary grounds. Once the last required absence has been served, the club SHALL honour the setting at the next eligible competitive first-team fixture without another editor action. A future transfer agreement alone SHALL leave a player eligible at his present club until the move takes effect.

On a day with no competitive first-team fixture, the setting SHALL have no effect on match selection and the player's usual side SHALL select him by its ordinary rules. Sides below the first team SHALL NOT treat the setting as a forced start. Switching the setting on SHALL affect match selection only. With all football evidence held equal, toggling it SHALL leave his regular squad and his club's employment and market decisions identical. Minutes and performances he actually records can inform later decisions.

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
- **THEN** the senior side starts him and the setting adds no second claim on him. He remains on his regular squad

#### Scenario: A forced goalkeeper sits in the B team

- **WHEN** the first team has a competitive fixture, the forced goalkeeper is registered with the B side and he is eligible to start
- **THEN** he starts in goal for the first team

#### Scenario: A forced goalkeeper moves between squads

- **WHEN** the club moves a forced goalkeeper from its first team to its B side and the first team has a competitive fixture that day
- **THEN** he starts in goal for the first team and remains with the B side in his regular squad
- **AND** if he is suspended for the first team's competition, he is named by neither side

#### Scenario: Switching the setting on changes only match selection

- **WHEN** reviews of the same club are compared with the setting on and off and all football evidence is equal
- **THEN** his regular squad and his club's employment and market decisions are identical, and any differences are confined to matchday assignment and selection

#### Scenario: A Palermo U20 midfielder starts across the season boundary

- **WHEN** a fit U20 attacking midfielder at Palermo is pinned during one season, stays with the club and is eligible throughout the next season's opening league and cup fixtures with space in the XI
- **THEN** he starts each of those competitive fixtures for Palermo even with a full first-team roster and remains registered with Palermo U20
- **AND** each actual start counts once for the first team in the competition played

#### Scenario: A league suspension leaves the cup open

- **WHEN** the same player has one league-only suspension match left and the senior team plays a cup tie, then two league games, with no other restriction or competing pin
- **THEN** he starts the cup tie, misses the first league game and starts the second league game without being promoted or pinned again
- **AND** no other side names him on the suspended matchday and he receives no tactical omission for it

#### Scenario: An agreement for next season

- **WHEN** a fit pinned U20 player has signed a future move, his current club's first team and U20s both play and he remains eligible to start for the first team
- **THEN** he starts only for the current first team and his future employer gains no playing rights

#### Scenario: The manager changes the setting before selection

- **WHEN** a pin is withdrawn after the previous day's assignments and before the teams are selected
- **THEN** ordinary release and call-up rules apply, preserving any independent assignment and leaving no forced start

#### Scenario: A suspension belongs to another competition

- **WHEN** a pinned reserve has a continental-only ban and is eligible for the first team's league match with a place available
- **THEN** he starts that league match even when his previous availability assessment concerned the continental tie
- **AND** he remains suspended for the qualifying continental match

### Requirement: The player trace explains a first-team selection

When tracing one player, the system SHALL report his club's final decision for each competitive first-team fixture while he belongs to a club squad. It SHALL identify the fixture, competition, player, club, regular squad, effective matchday assignment, setting at selection time, candidate inclusion, eligibility and final outcome. The outcome SHALL distinguish a start, a bench place and absence. For a missed forced start it SHALL distinguish an eligibility or availability restriction, an assignment conflict, too many pins for the available places and an unexplained failure to offer or start an eligible player. Missing evidence SHALL remain explicit.

For a relevant suspension the trace SHALL identify its scope and show whether the completed fixture reduced the remaining term. Tracing SHALL leave assignments, selections, results and player state unchanged.

#### Scenario: A visitor fails a check before reaching the XI

- **WHEN** the traced player belongs to the U20s and a required registration is missing for the first team's league game
- **THEN** the trace identifies the active setting, regular side, league fixture and registration restriction even if the player never reached the selection pool

#### Scenario: A traced player serves a ban

- **WHEN** a traced pinned midfielder misses the league fixture that serves his one remaining match
- **THEN** the selection reports a league suspension and the completed result reports one match remaining before service and zero afterwards

#### Scenario: More pins than places

- **WHEN** two fit keepers are forced for the same first-team game and the traced keeper is the substitute
- **THEN** his final selection record identifies the competing pins and bench place once even if the team was assessed twice

#### Scenario: A player is no longer pinned

- **WHEN** the player was pinned for a previous game and the setting is off at the next selection
- **THEN** the next trace reports the setting off and the actual decision for that fixture without reinterpreting the earlier record

### Requirement: Continental competition squads have their own registration

Each club in the Champions League, Europa League, Conference League or Copa Libertadores SHALL submit its squad before its first applicable deadline and review it at the edition's permitted amendment points, including any knockout review. The list SHALL be renewed for each edition and remain independent of domestic registration and the matchday XI. Coaches SHALL use observable evidence for goalkeeper and positional cover within the applicable limits and training rules. Youth lists or exemptions SHALL require the relevant qualifications and timely submission where required.

Registration SHALL follow the player's spell across internal squad moves and end on departure. The same list SHALL apply to the XI, substitutes, call-ups and eligibility-based opportunity tracking. An emergency replacement SHALL require an authorised ground, approval, scope and duration under the competition rules. Neither a forced start nor temporary registration SHALL override other hard eligibility rules. Each ordinary review SHALL record one decision per considered player. An unplayed fixture or a matchday omission SHALL NOT amount to a registration rejection.

#### Scenario: Separate continental lists

- **WHEN** a club submits a squad for one continental competition
- **THEN** that list is specific to the club, competition and edition and leaves the domestic team and every other competition unchanged

#### Scenario: A large first team and an academy
- **WHEN** the edition permits 25 senior places, the club satisfies the training quotas and an academy player qualifies for a separate youth list
- **THEN** the club selects at most 25 seniors with goalkeeper and outfield cover and can submit the youngster separately
- **AND** changing only hidden ability cannot change the list

#### Scenario: A transfer between reviews
- **WHEN** a registered player returns on a different spell or a new senior signing or loanee joins between ordinary submissions
- **THEN** the manager may consider him at the next permitted opportunity and neither the old list nor a loan automatically admits him
- **AND** an internal change of squad during the existing spell retains any valid registration

#### Scenario: A player missing from the list

- **WHEN** a fit senior outside the active list is pinned for the continental fixture
- **THEN** he is ineligible for both the XI and the bench, and the fixture is not an eligible loan opportunity or a tactical omission for him

#### Scenario: A continental goalkeeper emergency
- **WHEN** a shortage meets the competition's emergency goalkeeper rule and the club receives approval for a named replacement
- **THEN** only that authorised cover is admitted for the approved period and all other hard blocks remain in force
- **AND** having fewer than eleven eligible players without an applicable exception grants no additional places

#### Scenario: The squad list and the team sheet differ

- **WHEN** a player is on the competition list but left out of several matchday squads
- **THEN** he has no registration grievance from those team sheets and a repeated list submission cannot add a second exclusion

### Requirement: Youth and reserve performances can earn a senior start

For a competitive first-team fixture the manager SHALL consider sustained, exceptional recent performances for the club's youth and reserve sides when deciding a close contest for an outfield shirt. The decision SHALL reflect minutes, the role played, the standard of the available alternatives, match readiness and the coach's trust in developing players. It SHALL use observable football evidence only. The opportunity SHALL scale continuously with the existing room for rotation and disappear at a must-win. Ordinary assessment of the player's merits SHALL continue at every level of importance.

The coach's willingness to risk a start and ability to work with young players SHALL influence the decision independently. A manager MAY use the chance to accelerate development, build transfer value and give other clubs a chance to see a prospect. The club's development policy and the player's limited senior exposure SHALL influence this motive. The comparison SHALL recognise scheduled youth league fixtures stored with friendlies and exclude ordinary friendlies. Only played football can provide development or market evidence.

The manager SHALL be able to take account of an active board recommendation for youth minutes or the exposure of a named player the board seeks to sell. Advice SHALL lapse with the underlying request. It SHALL remain subject to the coach's judgement, the same evidence, fitness and fixture constraints and the normal limit on the opportunity. Naming a player SHALL NOT settle a board commitment.

The opportunity SHALL operate within the existing whole-XI assignment. It SHALL preserve hard eligibility, one side per day, manager pins, the goalkeeper order, emergency cover and the player's regular squad. A call-up alone SHALL guarantee neither a place nor minutes.

#### Scenario: A youth full-back earns a first-team start

- **WHEN** an eligible youth full-back has put together several outstanding recent competitive displays in that role, the regular has only a small advantage and a more important match is close
- **THEN** a manager who trusts his academy can start the full-back in a lower-stakes fixture even with the regular available

#### Scenario: A reserve player wins a close contest

- **WHEN** a reserve outfielder has consistently impressed in the required role and is ready to compete at the senior standard
- **THEN** the manager can choose him for the first XI ahead of a fit regular and his usual squad stays unchanged

#### Scenario: The same shirt in a decider

- **WHEN** the same alternatives are compared in a must-win match
- **THEN** the extra opportunity disappears and the stronger regular starts, with both players still judged on their ordinary merits

#### Scenario: A misleading run of form

- **WHEN** the only case for a start is one great game, brief cameos, stale form, friendly appearances or success in a different role
- **THEN** there is no extra case for that shirt and hidden ability cannot change the decision

#### Scenario: A clear gap in readiness

- **WHEN** an outstanding performer for a lower side is well behind the regular for the job today or lacks a credible senior comparison
- **THEN** a routine first-team opportunity cannot erase the gap or supply the missing evidence

#### Scenario: A protected place or a conflicting fixture

- **WHEN** the regular is pinned, the candidate is ineligible or committed to another side, or the place belongs to the declared goalkeeper
- **THEN** the opportunity cannot override the restriction and the player cannot represent two sides on one day

#### Scenario: Two managers face the same choice

- **WHEN** a young player has earned a chance, both managers have the same evidence and a lower-stakes game offers room for a trial
- **THEN** a manager willing to take risks and skilled at working with youngsters can start him while a conservative manager keeps the regular

#### Scenario: A chance to develop and attract interest

- **WHEN** a coach at a club that develops and sells players compares credible prospects for a close contest
- **THEN** the coach can prefer a player who has had little senior exposure and would benefit from a first-team test, with that incentive diminishing as his senior record grows

#### Scenario: A senior appearance away from the usual squad

- **WHEN** a youth player is named for the first team and then plays competitive league minutes without changing his regular squad
- **THEN** the played minutes reach his development record and his senior display counts once toward the market assessment, while selection alone changes neither

#### Scenario: The board recommends youth minutes

- **WHEN** an active board commitment asks for youth minutes and a suitable prospect is close to the regular for a low-stakes fixture
- **THEN** the recommendation can influence a receptive manager's choice and a conservative manager can still start the regular

#### Scenario: The board requests a sale

- **WHEN** the board has asked for a specific player to be sold and the manager is weighing opportunities to showcase players
- **THEN** only that player can benefit from the request and a closed, expired or future request has no influence

### Requirement: Matchday comparisons preserve the selecting coach’s assessment for the duty

At selection time the coach SHALL use the latest assessment supported by his evidence for the requested shirt and duty, including distinctions within a displayed star band. Readiness today, recent form and the confidence in each SHALL remain distinct from projected development. Potential alone SHALL NOT make a player ready for a difficult assignment. The existing whole-team assignment, eligibility, pins, goalkeeper order, opposition, fitness and planned minutes SHALL still apply.

#### Scenario: Same stars and different cases for the role

- **WHEN** two eligible, equally fit strikers show the same Ability stars and one has a consistent advantage in the attacking work required today with all other selection factors equal
- **THEN** the coach can prefer that striker for the role even if the other has more upside or a higher pass completion rate

#### Scenario: New evidence arrives after the plan review

- **WHEN** a challenger repeatedly outperforms the incumbent at a comparable senior standard after the last plan review and clearly leads for today's duty in a must-win game
- **THEN** the next selection can reflect that advantage before the next monthly plan review
- **AND** an injury block or a valid manager pin still takes precedence

#### Scenario: Selection is independent of page views

- **WHEN** the same fixture is selected with identical evidence and decision seed before and after viewing player ratings or changing only hidden abilities and raw skills
- **THEN** the XI, bench and reasons stay the same

### Requirement: Consider agreed trials for their actual role

An active senior trial SHALL be considered at the agreed position in suitable competitive fixtures subject to evidence, eligibility, the goalkeeper order and sporting merit.

#### Scenario: A secondary position

- **WHEN** a player is offered a trial at a familiar secondary position
- **THEN** the coach can consider him there for suitable starts or a substitute opportunity without guaranteeing selection

### Requirement: Compare available players for the position in use

The coach SHALL consider credible positional evidence against actual competition for that position for both owned and borrowed players. A vacant position alone SHALL confer no readiness.

#### Scenario: Wide players and central competition
- **WHEN** strong central regulars raise the standard of the line but a wide player has credible evidence for the job on the wing
- **THEN** the coach can consider the wide player on merit against the available wide alternatives

#### Scenario: Limited arrival evidence
- **WHEN** the borrower lacks a current assessment of the agreed outfield position
- **THEN** a positive signing assessment may fill the gap at that club and position for up to 42 days during the active loan

### Requirement: A supported follow-up reaches the coach's next team selection

When the club identifies a credible next first-team fixture and duty for a player after a first appearance, the coach SHALL consider him in that duty in the normal matchday comparison, even if he is registered with a different squad and there is no emergency shortage. The coach SHALL use the player's observed performance in proportion to its duration, current training evidence, fitness, competitive context and alternatives. The outcome SHALL distinguish absence from the candidate pool, a lost comparison, an unused bench place and actual play, and reach the next squad review.

#### Scenario: A reserve earns another chance

- **WHEN** a reserve winger with sustained relevant performances earns a follow-up at right midfield, is available and eligible for the planned fixture and outranks the other candidates there under normal rotation
- **THEN** he can win that place despite a full senior roster and retains his regular registration
- **AND** he plays for at most one side that day and his actual position, starts and minutes count once

#### Scenario: The stronger player keeps his place

- **WHEN** the earlier cameo was an emergency appearance and the coach's current evidence favours another player in a decisive match
- **THEN** the coach can leave the newcomer out, record the reason and return the unresolved opportunity for review
- **AND** the earlier appearance alone awards no start, substitution or further trial

#### Scenario: A commitment conflicts with the proposed return

- **WHEN** a protected goalkeeper duty, manager pin, higher priority assignment, registration rule or fixture cancellation removes the proposed opportunity
- **THEN** the club preserves the binding constraint and reassesses the player at the next actionable review
- **AND** neither the unavailable place nor an unused bench selection delivers the proposed minutes
