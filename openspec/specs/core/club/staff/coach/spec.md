# core/club/staff/coach Specification

## Purpose
The manager's standing plan for his squad: a role for every shirt of the formation he plays, the share of the
season's football each role carries, a ledger of how far each player is from his share, and the commitments that set
floors on it. Selection, renewals, the shop window and succession read the plan; nothing else decides them.

## Requirements

### Requirement: The plan gives every shirt of the formation a first choice and the men behind him
A manager's plan SHALL be built on the formation his team plays. For each shirt it SHALL name a first choice, and
behind him the players who would be used there, ordered by the level his staff perceive and by how well each plays
that position. A player who can play several shirts SHALL be planned in the one where the squad needs him most.

A player's planned role SHALL follow from where he stands for a shirt: built around, a starter, a rotation player, a
deputy with a competition of his own, an heir being groomed for a named incumbent, a prospect on a development path,
cover, in the shop window, or not in the plans. The plan SHALL read only what coaches can observe.

The plan SHALL be revised monthly, on a change of formation, and on the day a player joins or leaves. A new manager
SHALL start a plan of his own.

#### Scenario: A back four
- **WHEN** a manager plays four defenders and has six fit ones
- **THEN** the plan names four of them as first choices for the four shirts, and the other two behind

#### Scenario: A change of shape
- **WHEN** the manager changes from four defenders to three
- **THEN** the plan is revised and names three first-choice defenders

#### Scenario: A full-back who also plays on the wing
- **WHEN** a player is the squad's best left-back and its third-best left winger
- **THEN** he is planned as the left-back

#### Scenario: A trusted man keeps his role
- **WHEN** the manager has started a defender in every match for two months and a marginally stronger defender arrives
- **THEN** the plan keeps the incumbent as first choice for that shirt until the newcomer has shown more

### Requirement: Planned shares add up to the football there is
Each planned role SHALL carry a share of the team's football over the season. Summed over the squad, the shares SHALL
equal the football the formation plays: eleven shirts for every minute of every competitive fixture the club expects.

How the football of one shirt is divided between its first choice and the men behind him SHALL be continuous in:
- how many fixtures the club expects this season across its competitions, a busier club spreading football wider;
- the manager's own tendency to rotate;
- the gap in level between the first choice and the next man;
- the demands of the position, a goalkeeper sharing least.

#### Scenario: A club with one competition
- **WHEN** a club expects league fixtures a week apart and little else
- **THEN** its first choices are planned for most of the football and its cover for little

#### Scenario: A club in Europe
- **WHEN** a club expects sixty fixtures in the season
- **THEN** each outfield first choice is planned for a smaller share and each player behind him for a larger one

#### Scenario: The shares add up
- **WHEN** the shares of every player in a plan are summed
- **THEN** the total is the football of eleven shirts

#### Scenario: A clear gap
- **WHEN** a shirt's first choice is far better than the next man
- **THEN** the first choice is planned for nearly all of that shirt's football

### Requirement: The plan keeps a ledger of football owed
For every player the plan SHALL keep how much football he has had since his role was set and how much his share
would have given him, counted in the fixtures he was eligible for. The difference, in matches, is the football he is
owed or is ahead by. Fixtures he missed through injury, suspension or international duty SHALL NOT count as owed.

The ledger SHALL be the one reading of "this player needs football" that selection, the bench and the release of
players to the club's other sides use, for every role alike.

Each eligible fixture SHALL earn the share in force at that fixture and credit the actual football played. When the share is revised within the same role and spell, the plan SHALL carry the accrued balance forward and apply the revised share from its effective date. A repeated review on the same facts SHALL preserve the balance. A new role or a new spell SHALL open its own observation period.

#### Scenario: A rotation player left out for a month
- **WHEN** a rotation player planned for a third of the football has not played in five eligible fixtures
- **THEN** he is owed more than a match, and that is what selection reads

#### Scenario: A starter who has played everything
- **WHEN** a first choice has started every fixture of a crowded month
- **THEN** he is ahead of his share, and that is what selection reads

#### Scenario: Injured for six weeks
- **WHEN** a player misses six weeks injured
- **THEN** he is owed nothing for those weeks when he returns

#### Scenario: A revised share only changes future opportunities

- **WHEN** a player has played 450 minutes in ten eligible fixtures on a 60% share and the manager revises his share to 30% in the same role
- **THEN** he is still owed one match at the review and is owed 1.3 matches after the next eligible omission

### Requirement: Commitments set a floor under a player's share
A player's planned share SHALL NOT be below what the club has committed to him:
- the appearances a loan agreement names, for a borrowed player;
- the role the board bought him for, for a signing still inside the period its mandate covers;
- a promise the manager made him, until it is kept or broken.

When commitments ask for more football than a shirt has, the plan SHALL keep them in that order and SHALL record that
the later ones cannot be kept.

#### Scenario: A loan with agreed appearances
- **WHEN** a club borrows a player on an agreement that names twenty appearances
- **THEN** his planned share is at least what twenty appearances need, whatever his rank

#### Scenario: A marquee signing
- **WHEN** the board buys a player as a starter and the manager's depth chart places him second for his shirt
- **THEN** he is planned at a starter's share while the mandate holds

### Requirement: A player the club is selling is put in the shop window
A player SHALL hold the shop-window role when the club has decided to sell him and has put him on the market, and
only then. The role SHALL carry a share of football in fixtures that leave room, friendlies and pre-season included,
sized by how much being seen can still raise his price: larger for a player whose value has fallen for want of
football, and nothing for a player whose price would not move. The role SHALL end when the club takes him off the
market, when a move for him is agreed, or when the board's review decides otherwise.

A manager who has frozen a player out SHALL give the shop-window share only as far as his relationship with the
board requires.

#### Scenario: A listed player in pre-season
- **WHEN** a club lists a 27-year-old regular in June
- **THEN** he is planned for a real share of the pre-season friendlies and of the early fixtures that leave room

#### Scenario: A stalled player nobody is selling
- **WHEN** a 26-year-old has not played for two seasons and the club has not put him on the market
- **THEN** he does not hold the shop-window role

#### Scenario: The move is agreed
- **WHEN** the club accepts a bid for a player in the shop window
- **THEN** the role ends and he is not selected

### Requirement: A departure moves the man behind up
On the day a player leaves the club, the plan SHALL be revised for the shirts he held. The next man for each shirt
SHALL take the role above his own, and an heir groomed for the departed player SHALL become the first choice.

#### Scenario: The starter is sold
- **WHEN** a club sells its first-choice left-back and has an heir planned behind him
- **THEN** on the day of the sale the heir is the planned first choice at left-back

#### Scenario: The right shirt
- **WHEN** the same club also has a strong young centre-back
- **THEN** the centre-back's role does not change because a left-back was sold

### Requirement: A prospect's share follows the staff's belief in him
A player on a development role SHALL be planned a share that rises continuously with how far the staff believe he
will go beyond his present level and with how close he is to the level of the man ahead of him, and that is larger at
a club whose philosophy is to develop players. The share SHALL NOT step at a birthday.

#### Scenario: Two prospects of different ages
- **WHEN** a 22-year-old and a 20-year-old stand equally far behind the same first choice and the staff believe in them equally
- **THEN** they are planned equal shares

#### Scenario: A developing club
- **WHEN** the same prospect is held by a club whose philosophy is to develop and sell
- **THEN** his planned share is larger than at a club that buys to compete

### Requirement: The borrower can project and honour the share it offers a loanee

Before the borrower offers a loan the coach SHALL project the candidate into the shirts of the main team's formation using staff assessments, the incumbent order, the expected fixture load and football already committed. The projection SHALL count the player only once across the shirts he covers. The coach SHALL budget the signed borrower commitment in the minutes plan and use actual eligible involvement to update what is owed. A board mandate issued by the owning club SHALL reserve football only in the owner's team. Fixture eligibility, selection on merit, match stakes and the goalkeeper order SHALL continue to govern individual team sheets.

#### Scenario: A regular loan enters the coach's plan

- **WHEN** a borrower signs a regular for an open shirt, he stays eligible and other commitments do not change
- **THEN** that share is present in the coach's plan and each eligible omission increases the football owed to him

#### Scenario: The same shirt was offered twice

- **WHEN** a second loanee would compete for minutes already promised to a signed or committed first choice
- **THEN** the coach's projection for the second player uses the share still available for that shirt

#### Scenario: A returning goalkeeper needs another destination

- **WHEN** the declared number one at the prospective borrower would leave a goalkeeper seeking regular starts only a deputy's share
- **THEN** the club cannot offer that player the number one's football

#### Scenario: The parent bought a future starter

- **WHEN** a player carries a succession mandate from his parent but agreed only a rotation role with his borrower
- **THEN** the borrower budgets its rotation commitment and assigns no minutes for the parent's succession mandate

### Requirement: The forecast reflects opportunities to reach a competitive team sheet

A coach offering a position SHALL assess the player's realistic chance of entering consideration and winning that position over the remaining competitive fixtures. The assessment SHALL account for known availability, fitness and registration restrictions, tactical suitability, confidence, the likely selection context and overlapping commitments across the team. A player or position SHALL contribute no more football than is available during the overlap. Unknown future outcomes, hidden ability and another club's private ratings SHALL supply no evidence.

#### Scenario: An attractive comparison outside the starting group
- **WHEN** an outfielder would outscore the incumbent in isolation but the coach lacks the evidence needed to consider him for competitive starts in that role
- **THEN** those fixtures cannot justify a starting promise
- **AND** he can still be considered for supported rotation minutes under ordinary readiness rules

#### Scenario: An injury spans the break
- **WHEN** the incumbent is expected back before the next competitive match despite being absent for several weeks
- **THEN** the empty dates yield no promised starts
- **AND** a different player covering five confirmed fixtures can be assessed for those fixtures only

#### Scenario: Competition for two positions
- **WHEN** a versatile incumbent can play in two positions, one has a protected starter and the other has a pending overlapping commitment
- **THEN** the coach allocates the incumbent and each commitment only once across the available team places
- **AND** a newcomer cannot receive football already owed elsewhere

#### Scenario: An undrawn competition
- **WHEN** a keeper can obtain documented cup duties but further rounds depend on progression
- **THEN** only the supported programme contributes to his projected opportunities
- **AND** neither an undrawn tie nor an emergency bench place becomes a promised start

#### Scenario: A genuine vacancy
- **WHEN** the coach has reliable evidence for an eligible newcomer, the starter is leaving before the term and no other player is promised the resulting starts
- **THEN** the newcomer can still receive a credible starting offer despite limited senior history

### Requirement: A coach owns the playing-time promise he uses in recruitment

For a personal starting-role commitment the coach SHALL identify the shirt, duration and share he intends to offer, including any temporary cover while an incumbent is unavailable. The signed commitment SHALL reserve a feasible share and remain visible through selection and review. If an early recovery, tactical change or new signing alters that plan, the coach can explain and propose revised terms. The player's agreement SHALL be required to replace an existing commitment. A manager change before signature SHALL trigger a fresh decision if the personal undertaking mattered. After signature the club SHALL honour its agreed terms and retain the identity of the person who gave his word.

#### Scenario: Cover during an injury

- **WHEN** a manager invites a player to start during an incumbent's recovery and to compete for rotation afterwards
- **THEN** the offer records both parts, and using him as agreed after the incumbent returns fulfils the stated commitment

#### Scenario: A different manager inherits the side

- **WHEN** the coach who made a signed playing-time promise leaves
- **THEN** the club retains the commitment, the successor can discuss the role with the player, and the original promise is attributed to the coach who made it

#### Scenario: An injured starter returns early

- **WHEN** a coach offered a loanee six weeks of starts and his incumbent returns to fitness after three
- **THEN** he can uphold the promise or discuss the remaining weeks with the loanee, who can accept rotation or hold him to the original undertaking

### Requirement: The manager receives an attributable football promise outcome once

When a named coach's promise of football is settled, the coach's own record for the player SHALL reflect that specific outcome once. A broken promise of minutes SHALL register what the coach owes the player while preserving his assessment of the player's merit. This SHALL work for a player the coach has yet to select. A successor SHALL respect an inherited signed club obligation, with its authorship retained. Unknown authorship SHALL remain explicit.

#### Scenario: A broken promise to a player who never got on

- **WHEN** an eligible player misses every opportunity, his named manager's minutes promise is judged broken, and the same settlement is observed again at the next weekly review
- **THEN** the manager incurs one promise debt for this player and his assessment of the player's footballing merit is unaffected by his own failure

#### Scenario: The successor spoke about something else

- **WHEN** the successor has made a separate assurance to the player when the predecessor's signed starting-role undertaking falls due
- **THEN** personal credit or blame belongs to the predecessor and the successor's own assurance is reviewed on its own evidence

### Requirement: A coach and player negotiate an attainable next step

Either party SHALL be able to initiate a private discussion of a personal objective. A coach SHALL respond from known evidence, his communication style, actual authority, staff capacity, competing demands and feasible minutes. The player SHALL be able to accept, challenge, defer or decline. Each actionable agreement SHALL identify its participants, target, opportunity, evidence needed and review point. Advice and invitations to compete SHALL create no guaranteed minutes.

#### Scenario: C01 Asking on arrival

- **WHEN** a new free signing asks how to earn a place and the coach can offer only cover
- **THEN** the coach can identify one selection concern, offer work on it and schedule a review without promising a start

#### Scenario: C02 A reserved player

- **WHEN** a hesitant newcomer keeps a difficulty private and his coach notices repeated trouble following a drill
- **THEN** an attentive coach can initiate a check-in while a less attentive one has less basis to intervene before the player speaks

#### Scenario: C03 Two views of the same role

- **WHEN** a winger wants to score goals but the coach wants recovery runs in the position on offer
- **THEN** the player can counter with a trial combining both demands and the review measures the terms actually agreed

#### Scenario: C04 A player says no

- **WHEN** a coach proposes retraining a settled starter for a vacancy the player has little wish to fill
- **THEN** the player can decline, retain his previous commitment and face the ordinary competition for his original position

#### Scenario: C05 A route out of a tactical dead end

- **WHEN** a coach offers a trial at full-back to a blocked wide player who accepts
- **THEN** the coach assigns related work, reviews actual use in the trial role and can continue or abandon the change on evidence

#### Scenario: C06 One specialist and two requests

- **WHEN** two players need the same limited coaching slot and only one can be served before the review date
- **THEN** the coach prioritises the supported claim and offers a later date or different work to the other without promising both the slot

#### Scenario: C07 A private wish stays private

- **WHEN** a player hopes for a national call-up and has given no indication of it
- **THEN** the coach cannot use the private wish, but once told can discuss an attainable club role without promising international selection

#### Scenario: C08 A trusted former coach

- **WHEN** a coach who delivered a similar development plan in an earlier spell proposes a demanding new block
- **THEN** the player is more receptive than to an otherwise equivalent proposal from someone who repeatedly abandoned his plans

### Requirement: Feedback distinguishes application, performance and opportunity

Feedback SHALL be grounded in what this coach observed, how it relates to the agreed objective and what the player could control. Its reception SHALL depend on trust, temperament and past feedback. Reviews SHALL distinguish delivered coaching, completed work, match evidence, opportunity and responsibility. Repetition of the same evidence SHALL NOT create new verdicts or bypass conversation cooldowns.

#### Scenario: C09 The player does his part

- **WHEN** a reserve consistently meets the training target while the starter continues to excel
- **THEN** the coach acknowledges completion and can offer a realistic audition or explain the blockage, leaving unplayed matches ungraded

#### Scenario: C10 A gifted player coasts

- **WHEN** a regular performs well in matches but repeatedly falls short of a feasible effort commitment in observed sessions
- **THEN** the coach can challenge his preparation and review it separately while preserving the positive match assessment

#### Scenario: C11 Praise after a setback

- **WHEN** a prospect applies an agreed correction in several sessions after a difficult debut
- **THEN** specific recognition from a trusted coach strengthens willingness to try the role again more than repeating generic reassurance

#### Scenario: C12 One costly mistake

- **WHEN** a nervous goalkeeper makes one high-profile error after a reliable run
- **THEN** a supportive coach can protect confidence with a focused review and keep the existing order while still recording the error

#### Scenario: C13 A recurring problem

- **WHEN** the same keeper repeatedly mishandles the same type of cross under comparable pressure
- **THEN** the coach can request specialist work and reconsider the order on fresh evidence, explaining what would earn another chance

#### Scenario: C14 Different reactions to challenge

- **WHEN** two players with different responses to criticism receive the same blunt but supported feedback
- **THEN** one can increase application and the other can seek a private explanation or lose confidence without any change to the underlying performance

#### Scenario: C15 Coming back gradually

- **WHEN** a previously injured player is cleared only for limited work when an agreed trial falls due
- **THEN** the coach can agree a graduated return and postpone the unobservable part, preserving earlier evidence and giving no blame for restricted opportunities

#### Scenario: C16 Team success hides a personal problem

- **WHEN** a regular contributor is repeatedly omitted for decisive matches despite a strong general share
- **THEN** he can ask about trust in those fixtures and receive an explanation specific to the duty without a false general minutes breach

#### Scenario: C17 The pathway is genuinely blocked

- **WHEN** a player meets his objectives over successive reviews but there is still no supportable place
- **THEN** the coach can recommend a different placement or a permanent route, and the player can prefer to stay and compete

#### Scenario: C18 The coach changes his mind

- **WHEN** a replacement manager inherits a plan whose footballing rationale has disappeared
- **THEN** he can use the completed work in a new proposal and the player's refusal leaves signed terms and original authorship intact

#### Scenario: C19 Following up counts

- **WHEN** a coach schedules a review, has a genuine chance to hold it and repeatedly fails to do so
- **THEN** the player loses confidence in the process and can reopen the issue once eligible, with no invented verdict on a football promise

### Requirement: The manager revises depth and development plans from his own assessments

At each existing plan review the manager SHALL compare players in the duty required by each shirt using his own current assessment, evidence quality and trust. A credible change in his projected senior level for a player SHALL be able to alter succession plans and development opportunities separately from the player's readiness to start. Differences within a displayed half-star band SHALL remain available. A provisional first impression alone SHALL confer no earned role. The manager SHALL respect existing playing commitments, declared goalkeeper roles and the available minutes for each shirt.

#### Scenario: A change of tactics alters the depth chart

- **WHEN** a manager switches from a defensive to an overlapping full-back and two equally familiar candidates have sustained advantages in opposite duties
- **THEN** the stronger overlapping player can move ahead in the revised plan even if the two players display the same Ability stars

#### Scenario: A prospect earns and later loses a succession case

- **WHEN** repeated work against stronger opponents raises a prospect's supported projection above the expected standard for the incumbent's shirt and subsequent sustained evidence later lowers it
- **THEN** the manager can first increase and later reduce his development share at the respective reviews, subject to commitments
- **AND** neither projection alone displaces a clearly stronger first choice today

#### Scenario: The new manager has a different view

- **WHEN** the replacement manager gives different weight to the same mixed record and has no access to the outgoing coach's private impressions
- **THEN** his first plan reflects his own assessment while the former manager's record and the club's existing commitments retain their attribution

### Requirement: Coaching authority is independent of staff order

For each team the serving manager SHALL have precedence over a caretaker, then an assistant and finally an authorised stand-in. Selection, planning, observations, team talks, player discussions, credibility and settlement of promises SHALL agree on the person in charge for the date. A delegated action SHALL identify its actual speaker and the scope of delegation. A vacant position SHALL confer no invented personal history.

#### Scenario: The manager joins after his assistants

- **WHEN** a permanent manager joins a staff containing a coach and assistant in either order
- **THEN** the manager owns his new plan, selection decisions and match observations, and is the default speaker in the dressing room
- **AND** neither subordinate acquires the manager's decisions or personal credit

#### Scenario: An interim appointment

- **WHEN** the seat is vacant, a caretaker takes charge and an assistant delivers a delegated conversation
- **THEN** the caretaker owns selection and the assistant is recorded as speaker, including after a permanent appointment

### Requirement: A manager carries a football identity between jobs

A manager SHALL retain recognisable preferences for style, tactical adjustment, selection, recruitment and developing young players across appointments. Current players, evidence of performance, competition rules and club constraints SHALL influence how he adapts. He SHALL form a fresh club plan while retaining attributable experience with individuals. Prior trust, a debut, protection after mistakes or a dispute SHALL be able to affect an approach and the player's response without bypassing assessment, eligibility or consent.

Preferences SHALL include build-up, pressing, block height, risk, rotation, use of experienced players, communication and adaptation to the match. The coach's actual choices SHALL remain sensitive to opponents, player readiness and score.

#### Scenario: A coach changes clubs

- **WHEN** a coach who prefers pressing and promotes youngsters takes over a squad lacking the fitness for sustained pressure
- **THEN** he can reduce the pressing demand while prioritising suitable recruits and development opportunities consistent with his preferences
- **AND** he carries no old club's depth order or playing-time budget into the job

#### Scenario: A reunion after a breakthrough

- **WHEN** a manager compares two similarly qualified recruits for a vacancy after giving one his debut and backing him through a poor run
- **THEN** that experience can favour a reunion while a past dispute can weaken it
- **AND** the appointment alone creates no vacancy, guaranteed start or transfer
