# core/transfers/squad Specification

## Purpose
Turns a club's roster into what it needs and what it would part with: the recruitment brief built against an objective, the continuous sell list a squad review produces, and the bounded emergency fill when a position group falls critically short.

## Requirements

### Requirement: A recruitment brief targets an objective, not a raw deficit

A club SHALL compare each shirt in the manager's formation with the board's ambition and divisional standard. The manager SHALL identify the position and duty, the football the team needs from it, whether the need is immediate cover, an upgrade or succession, and the case for giving someone already at the club the job. The resulting request SHALL retain its footballing reason, urgency, attainable standard and budget through assignment and review. A vacancy, injury or change of duties SHALL be able to revise or close an existing request for that job. Two coincident needs at one position with different purposes SHALL remain distinguishable.

The existing transformative, upgrade and cover tiers SHALL set the budget and required improvement. Sporting improvement SHALL be measured on compatible assessments supported by performances. A single technical, mental or physical skill threshold SHALL NOT establish either the vacancy or a player's fit.

#### Scenario: A transformative slot requires a large improvement and dominates the budget

- **WHEN** a brief slot is classified as tier A (transformative)
- **THEN** it requires at least an eight-point assessed gain, draws up to 60% of the transfer budget, and at most one such slot is briefed per window

#### Scenario: A cover slot has no minimum gain requirement

- **WHEN** a brief slot is classified as tier C (cover)
- **THEN** it has no minimum gain requirement and the club prefers a loan for that slot

#### Scenario: Two managers ask for different left-backs

- **WHEN** one team needs an overlapping left-back to progress the ball and another needs its left-back to contain wide attacks
- **THEN** the respective scout receives those distinct duties and can recommend different players from the same affordable pool on role-specific evidence

#### Scenario: The academy player has covered the vacancy

- **WHEN** the manager's proposed incumbent has repeatedly fulfilled the missing duty and the depth review finds sufficient cover
- **THEN** the manager can close the immediate request and keep any independently justified succession search distinct

#### Scenario: One poor match does not automatically open a search

- **WHEN** an established starter struggles once out of position, his regular work in the intended role is sound, and cover is sufficient
- **THEN** that appearance alone does not trigger a replacement request

### Requirement: Squad review classifies players onto a continuous sell list with a readiness score
The system SHALL score every contracted player against six additive sell motives (peak value, expiring contract, wage relief, cash need, plan surplus, and the player pushing to leave, plus a pathway-driven "mature sale" motive) and SHALL only market a player to outside buyers once his combined score clears a minimum readiness bar, capped at a maximum number of marketed players per club.

The ranked list SHALL be private. A club can invite a suitable buyer to make an offer without granting every buyer public sale terms. Squad surplus, a plan to sell later, a successful spell, a failed placement, a count of loans or seasons without football and a review score SHALL NOT by themselves authorise a public listing. The same distinction SHALL apply to squad trimming, contract reviews, returns and assessments of players with no senior appearances.

For discretionary marketing the club SHALL also read the player's current ownership plan. It SHALL keep a player it needs through a dated milestone off its voluntary sell list while the reason to retain him holds. It can invite offers for a planned sale when his conditions for going to market are met, including a credible handover for an important role. The list SHALL rank players eligible for voluntary marketing by combined readiness. A formal player request or a qualifying board demand SHALL retain its own origin and follow its own rules. A longer-term resale objective alone SHALL confer no public availability.

#### Scenario: A player below the readiness bar stays privately held
- **WHEN** a player's combined sell-motive score is below 0.35
- **THEN** he is not marketed to buyers even if one or more individual sell motives apply to him

#### Scenario: Marketed roster is capped
- **WHEN** more than 6 eligible players at a club would otherwise clear the readiness bar in the same pass
- **THEN** only the top 6 by score are marketed, sorted by combined readiness

#### Scenario: A winger was bought to sell eventually

- **WHEN** a trading club's leading winger reaches the sell-score threshold during a promotion run, his plan is to finish the campaign, and his intended successor is still on loan
- **THEN** he stays off the voluntary sell list and available to the coach while the club prepares the handover
- **AND** after the campaign, a ready successor and credible demand can place him on the list at the ordinary review

#### Scenario: A trading club would listen

- **WHEN** a reserve clears the marketing threshold, the owner can afford to keep him and a suitable loan could give him regular senior football
- **THEN** the club can discuss a private sale while arranging the loan and the player carries no public sale status, public sale price or public sale discount

#### Scenario: Another year without a first-team game

- **WHEN** a reserve has spent two seasons without senior appearances or has twice been underused on loan
- **THEN** his review weighs actual eligible opportunities, his wishes, contract security and alternative roles, with a higher standard for repeating a poor placement
- **AND** neither history alone results in a public sale or prevents a more suitable loan

### Requirement: Emergency squad fill applies looser but still bounded eligibility gates
The system SHALL trigger an emergency signing search when a position group falls below its minimum required size (goalkeeper 2, defender 7, midfielder 7, forward 4) or the total senior squad falls below 11 players, and SHALL score emergency candidates against reputation-gap and ability-band criteria that are looser than ordinary recruitment but still enforce a minimum acceptable score.

#### Scenario: Goalkeeper shortage triggers emergency fill
- **WHEN** a club's senior squad has fewer than 2 goalkeepers
- **THEN** an emergency signing slot is opened for the goalkeeper position

#### Scenario: Emergency candidates below the minimum score are rejected
- **WHEN** a candidate's emergency-fill suitability score is below 45.0
- **THEN** he is not selected to fill the emergency slot even if no better candidate is available that pass

### Requirement: A departure opens a vacancy the same day
When a player the club was picking leaves it, by sale, release or the end of a loan, the club SHALL record a vacancy
on that day. The vacancy SHALL hold what he was: the shirt he played, the level and ceiling the staff perceived, his
age, his stronger foot, his planned role, the fee received and the date. The club's recruitment review SHALL read the
vacancy on its next daily pass, whatever day of the week or month it is, and SHALL then decide what the shirt needs.

How much a departure matters SHALL be one continuous reading of the player's importance to this club: his planned
role and the share of football he was taking. A departing cover player SHALL open a vacancy that asks for little.

A vacancy SHALL be closed when a signing fills the shirt, or when the review judges that a player already at the
club holds the shirt at the departed player's level.

For an important departure the club SHALL verify that distinct available players can perform the required jobs at the intended standard after any reshuffle. An unresolved assessment, an emergency call-up, a scout report or the mere arrival of a player in the same position SHALL leave the replacement need and its existing recruitment budget in force.

#### Scenario: A sale on a Tuesday in August
- **WHEN** a club sells its first-choice striker on a Tuesday inside the transfer window
- **THEN** a search for a striker is open by Wednesday

#### Scenario: The heir is ready
- **WHEN** the sold player's planned heir is perceived at his level
- **THEN** the vacancy is closed by promotion and no search is opened for the shirt

#### Scenario: A squad player leaves
- **WHEN** a club sells its fourth-choice centre-back
- **THEN** the vacancy asks for cover at most, and nothing if the squad still has enough defenders

#### Scenario: The search survives a stopgap
- **WHEN** a youth striker makes an emergency appearance after a key sale and the club scouts two replacements but secures neither
- **THEN** the vacancy still requires recruitment and retains its reserved funds on the next review

#### Scenario: A signing actually covers the job
- **WHEN** a signing or an evidenced internal successor lets the club fill the departed player's role at the required standard without leaving another starting shirt uncovered
- **THEN** the club closes the vacancy once and releases the reservation

### Requirement: A vacancy is briefed against the man who left
A search opened by a vacancy SHALL look for a like-for-like replacement: a player for the same shirt, at a level
measured from the departed player's, on the stronger foot the shirt asks for, in an age band the club's philosophy
sets around its own habits. The level sought SHALL be the departed player's, lowered only as far as the club's
standing and money cannot reach it, and never below what the division's standard asks. The search SHALL carry its
own reason, a replacement, distinct from an upgrade, cover or succession.

A club that would not look for the same kind of player SHALL say why in the search itself: a change of formation
that removes the shirt, or a philosophy that replaces a peak-age player with a younger one.

#### Scenario: A star above the division's standard
- **WHEN** a club sells a striker far above its division's usual standard and its next striker is at that standard
- **THEN** the search asks for a striker near the sold player's level, not one at the division's standard

#### Scenario: A left-footed centre-back
- **WHEN** the sold player was the left-sided centre-back of a pair and was left-footed
- **THEN** the search prefers a left-footed centre-back

#### Scenario: A developing club
- **WHEN** a club whose philosophy is to develop and sell loses a 27-year-old
- **THEN** the search looks in a younger age band than he was, and at a level that reaches his within a season or two

#### Scenario: Out of reach
- **WHEN** no player at the sold player's level would join a club of this standing for the money it has
- **THEN** the level sought is the highest the club can reach

### Requirement: A vacancy has first call on the fee it came from
The money a club recycles from a sale SHALL be reserved first for the vacancy that sale opened, up to the cost of a
like-for-like replacement, before it is shared among the club's other needs. A vacancy closed by promotion SHALL
release its reservation to the rest of the budget.

#### Scenario: A club with no other money
- **WHEN** a club with an empty transfer budget sells a player for 80M and recycles half
- **THEN** the search for his replacement can spend up to that half, not a tier's fraction of it

#### Scenario: Closed from within
- **WHEN** the vacancy is closed by promoting the heir
- **THEN** the recycled money is free for the club's other needs

### Requirement: An open search for the same shirt is re-shaped to the vacancy
When a vacancy is recorded for a shirt the club is already searching for, the open search SHALL be re-shaped to the
vacancy: its level, its age band, its money and its urgency. The club SHALL NOT keep the older, smaller search and
drop the new need.

#### Scenario: A cover search becomes a replacement
- **WHEN** a club looking for a cover right-back sells its first-choice right-back
- **THEN** the open search now asks for a first-choice right-back with the vacancy's money

### Requirement: A replacement search is as urgent as the time left
The priority of a vacancy's search SHALL rise continuously with the departed player's importance and as the days
left in the transfer window fall. The search SHALL use the calendar of the club's own country. A vacancy recorded
after the window has closed SHALL be answered from players who can still be signed, and SHALL be carried, with its
reserved money, into the next window.

#### Scenario: Two weeks left
- **WHEN** a first-choice player is sold with fourteen days of the window left
- **THEN** his replacement search is ahead of every search the club has for cover or for the future

#### Scenario: After the deadline
- **WHEN** a first-choice player's sale completes on the last day of the window
- **THEN** the club looks at unattached players at once, and the search and its money are still there when the next window opens

### Requirement: Development purchases have an affordable route to football

A club SHALL be able to recruit several young players in a window, including several who play in the same position group. For each purchase the club SHALL record whether it intends to develop a player for its own side or for sale. It SHALL weigh the staff's confidence in his progress, available coaching, opportunities at home or at reachable borrowers, and the acquisition fee and wages it can carry. It SHALL protect money reserved for first-team vacancies. The same capacity assessment SHALL govern recruitment and immediate loan staging. Investment and succession reviews SHALL weigh expected future service and observed trajectory against the cost and time before the shirt opens. A fixed birthday or age gap to the incumbent SHALL NOT eliminate an otherwise supported candidate.

Players already owned in any squad, at domestic or foreign borrowers, and pending deals SHALL count once against the resources they use. A prospect who can play at home SHALL remain available for that role. A funded request for a place in a named U18 or U19 side counts as an opportunity at home, subject to that team's age eligibility and registration capacity. A first-team promise at the parent SHALL take precedence over a plan to send him away.

#### Scenario: Four young defenders have four routes

- **WHEN** a well-resourced club already has three defenders placed for development and can fund and supervise a fourth scouted defender at a distinct, willing borrower with minutes available
- **THEN** the fourth purchase and placement can proceed through the normal board, negotiation and loan decisions

#### Scenario: The last opportunity is already taken

- **WHEN** a youth graduate and a pending purchase would need the same remaining place, or paying for the purchase would consume money reserved for a first-team replacement
- **THEN** the club declines or defers the discretionary purchase until it can support both commitments

#### Scenario: A player turns 28 on the investment watch

- **WHEN** a monitored, affordable player who can improve the starting side turns 28 and his fit, fitness and expected service still support the price
- **THEN** the club can keep pursuing him and can still pass when the fee or contract term would make the investment poor

#### Scenario: A future first-choice player is ready now

- **WHEN** a newly acquired prospect projects into a usable first-team role at home and accepted a rotation or stronger promise there
- **THEN** completion retains him for the parent coach and does not stage an immediate loan

### Requirement: Promotion changes how a club fills its first-team vacancies

When its first team rises a rung on the country's senior league ladder, the club SHALL reassess its shirts, wage burden and finances against the new division. The resulting recruitment pressure SHALL recede as the club closes those gaps or gains the means to fund them. For each gap it SHALL compare a loan's fee and wage share with a permanent transfer or free signing, the wages and term each requires, and the expected contribution to the team. A gap the club cannot afford to fill permanently SHALL raise demand for an affordable loan that addresses it. Filling one shirt SHALL consume its money, registration room and promised minutes before the club commits to another. Only a genuine first-team promotion SHALL initiate that reassessment. Crossing a season boundary alone SHALL add no new incentive and erase no continuing need.

#### Scenario: Several top-club loans after going up

- **WHEN** a promoted side has three distinct gaps, three available players from stronger clubs who would play regularly, enough room to register and pay them, and insufficient capital to buy comparable players
- **THEN** it can recruit all three on loan in that window, with a separate credible role and consent for each

#### Scenario: A promoted club buys a long-term starter

- **WHEN** a promoted club can afford a suitable permanent starter and a loan would bring less football value for the commitment
- **THEN** it prefers the permanent deal

#### Scenario: The promotion has run its course

- **WHEN** one promoted team fills and funds its vacancies before midseason while another still has an unfunded shirt in its second season
- **THEN** the former's extra demand subsides and the latter can still borrow for that shirt through its ordinary recruitment brief

#### Scenario: A reserve side goes up

- **WHEN** only a reserve side changes rung or the main side moves between equivalent groups
- **THEN** the first team receives no promotion-specific recruitment signal

### Requirement: A planned handover survives a change of window

Where an important player's likely departure or planned change of role opens a future shirt, the club SHALL track the incumbent, the job, when it expects to need cover and the route it can support. It SHALL consider a distinct available internal player, a returning loanee and attainable outside candidates on their evidence, timing, budget, registration and existing commitments. A scouting file can justify preparing a search. The club SHALL distinguish readiness to pursue someone from secured cover, and SHALL count a player's minutes, a registration place and available funds once across simultaneous needs. An impending exit SHALL spend no expected sale proceeds. On an actual exit the existing vacancy and reinvestment rules SHALL take over once.

#### Scenario: A successor falls through between windows

- **WHEN** a club retains its first-choice striker for the spring while scouting his eventual successor, and the preferred candidate signs elsewhere before the summer window
- **THEN** the club preserves the reason and timing for the search, drops that candidate as cover and reopens or redirects one search for the job within its available budget

#### Scenario: Two players would hand over to the same deputy

- **WHEN** two starters could depart in the same window and a versatile deputy or one affordable outside target is the proposed replacement for both
- **THEN** the first supported handover consumes that player's availability and the associated resources, and the other handover requires a different route or a later date

#### Scenario: A graduate wins the job before the planned sale

- **WHEN** a graduate meets the staff's senior standard and can take the intended role without exposing another required shirt
- **THEN** the club can stop the overlapping purchase and direct discretionary funds elsewhere
- **AND** any later actual sale and resulting vacancy use the ordinary departure accounting once

### Requirement: Youth coaches recruit for a place in their own team

A U18 or U19 coach with a playing programme, or the club's delegate for youth recruitment, SHALL assess the positions in the youth team's formation against its available players and eligible academy graduates. A funded request for an uncovered position SHALL identify the coach or delegate, the team and its age limit. The club SHALL consider scouted prospects aged 16 through that limit and account for its transfer budget, wages and offers already committed to that place.

#### Scenario: An academy graduate can fill the vacancy

- **WHEN** an eligible graduate can take the open goalkeeping place in the youth team
- **THEN** the coach counts him as cover before deciding whether to request an outside goalkeeper

#### Scenario: A club with a full first team recruits for its U18s

- **WHEN** the first team is at its registration limit and a scouted 17-year-old at a lower-division club fits a funded U18 vacancy
- **THEN** the club can open an enquiry and offer a permanent development role with the U18s
- **AND** if the player agrees and the transfer completes, the club registers him with the named youth team and reserves no senior minutes

### Requirement: Succession and valuation follow the actual tactical vacancy

The club SHALL distinguish vacancies by team, incumbent, position, side, duty and expected dates through planning, scouting, valuation, promises and arrival. Each candidate SHALL be compared with the player whose work he would take on. Only observed suitability for the work SHALL justify cover from another position. A shared position group alone SHALL confer no succession claim. Multiple distinct needs in the same group SHALL compete for the same finite funds, minutes and registration places.

For each duty the depth chart SHALL distinguish first choice, rotation, emergency cover, development prospect, planned successor and external target. A category can remain empty. Recruitment urgency SHALL depend on readiness, durability and genuine opportunity across the chart.

#### Scenario: Cover is only temporary
- **WHEN** an injured first choice has only emergency cover and a prospect who needs another season
- **THEN** the club can seek a short-term alternative while preserving the prospect's development route and showing no ready successor

#### Scenario: The older full-back plays on the other side
- **WHEN** a club is preparing to replace its left-back and a right-back with no credible left-sided evidence is available
- **THEN** the right-back inherits neither the left-back's succession plan nor his benchmark for the fee and promised minutes

#### Scenario: Two defenders are due to leave
- **WHEN** the club has supported vacancies at left-back and centre-back with enough capacity for both
- **THEN** it can fund separate searches and judge each against the corresponding incumbent
- **AND** a signing committed to one role cannot cover overlapping starts in the other

#### Scenario: A genuine alternative position
- **WHEN** a right-back has also performed the requested left-sided role at a suitable level
- **THEN** the club can count that evidence when considering him for the left-sided vacancy, subject to his other commitments
