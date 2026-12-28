# core/club/player/transfer Specification

## Purpose
Owns a player's own transfer-market posture — big-stage pull, free-agent state, market-availability processing and the availability/block-reason diagnosis for a signed, market-exposed player.

## Requirements

### Requirement: Big-stage pull escalates through inclination, mood and formal request
A player's desire to move to a bigger competition SHALL be modeled as one continuous score with three tiers of consequence — a silent inclination the market can act on, a visible recurring mood event with a morale drag, and a formal transfer request — and escalation to a request SHALL require persistence of the itch or a denied move, not a period of unhappiness.

#### Scenario: A good player in a sub-elite league has gone unbought
- **WHEN** a player's big-stage pull has persisted for a season without an incoming bid, or a concrete move for him was blocked
- **THEN** the player's own transfer request is triggered even though he was not previously unhappy

### Requirement: A durable block-reason diagnosis explains a stalled availability
When the market fails to produce interest in a signed, market-available player, the player's transfer state SHALL retain a ranked reason explaining why, refreshed on every scan.

#### Scenario: Listed player draws no interest after weeks on the market
- **WHEN** a transfer-listed player has been scanned by the market repeatedly with no plausible buyer found
- **THEN** the block reason is recorded (ranked from a shallow "no plausible buyer" up to richer, closer-to-a-deal reasons) and refreshed on every scan, rather than leaving the absence of interest unexplained

### Requirement: A player answers a settlement offer from his own market prospects and his wish to play
Offered a mutual termination, a player SHALL name the least settlement he will accept. That figure is the wages left
on his contract, less:

- what he expects to earn elsewhere over the same span, from the wage his ability commands at the level his
  sights have fallen to, net of the time he expects to spend finding a club
- a premium for getting back to football, which grows with the time he has gone without first-team football, his
  ambition, and a standing transfer request or unhappiness

The more he belongs where he is, the less of those two deductions he SHALL allow. A man who has arrived and is still
playing there SHALL ask for all his remaining wages, because no settlement pays for what he would be giving up. Being
kept out of the side SHALL wear this down, so a frozen-out man prices his exit as before.

The figure SHALL NOT be negative, and it SHALL NOT depend on why he was listed.

#### Scenario: A starved player with a market asks for little
- **WHEN** a 25-year-old who has been frozen out for a season, holds a transfer request, and could earn nearly his current wage elsewhere is offered a settlement
- **THEN** the least he will accept is a small fraction of his remaining wages

#### Scenario: A veteran without a market holds out for his money
- **WHEN** a 33-year-old on a large wage, whose ability commands a fraction of it elsewhere and who shows little ambition, is offered a settlement
- **THEN** the least he will accept is close to all of his remaining wages

#### Scenario: Wanting to play lowers the price of leaving
- **WHEN** two players are otherwise identical, but one holds a transfer request and has gone a season without first-team football while the other is content
- **THEN** the player who wants out names the lower settlement

#### Scenario: A man living his dream is not for sale at any settlement
- **WHEN** a 25-year-old who has arrived at the level he dreamed of, starting most matches, could earn the same wage elsewhere and is offered a settlement
- **THEN** the least he will accept is all of his remaining wages

### Requirement: A player's level floor is the lowest division he will play in
A player SHALL carry a level floor on the league-reputation scale (0–10000), made of a standing and a tolerance.

The strongest of the following three claims SHALL determine standing.

- the division his observable ability places him at, on the same curve clubs' starter baselines are measured on
- his market reputation, carried further by senior international caps (full reach at about thirty caps)
- the division he plays in now, scaled by how much of a regular he is there, counted only once enough of his matches
  have been seen

The standing SHALL NOT exceed the higher of the division he plays in now and his held summit, when either is known. A
player with neither known has no cap on his standing.

The tolerance SHALL be one division's step-down for a player who has not recently been a regular at his standing. It
SHALL narrow to half of that for a recent regular there in his prime, and return to a full step-down as his summit's
hold fades or as he passes thirty. It SHALL narrow the same way, in proportion, as far as his observable ability alone
starts a side in the division he plays in, growing in as the youth band closes and fading as he passes thirty. It SHALL
widen continuously with youth (most at sixteen, nothing extra from twenty-three). It SHALL also widen with months
unsold or benched and with his own career plan to step down a level, each only as far as his ability falls short of
the division he plays in.

How far a division sits under the floor SHALL read from zero at the floor to one at a full refusal span under it. It
SHALL read zero when either the division's reputation or the player's standing is unknown. A division at or above the
one he plays in now SHALL always read zero.

These rules determine the ordinary floor. When the player expressly agrees to consider a lower division for a specific temporary role and term, his floor for that loan SHALL include the agreed level. The change SHALL apply only within those conditions and while current. His ordinary standing, summit, permanent floor and willingness to consider other jobs SHALL remain independent.

#### Scenario: An international does not play in the third tier
- **WHEN** a 27-year-old fifty-cap international whose ability starts a top-flight side, with no record as a regular at
  that level, has just been signed by a top-flight giant (8750) and not yet picked, and is measured against that
  country's second (5500) and third (3500) divisions
- **THEN** the second division sits at or above his floor and the third sits a full refusal span under it

#### Scenario: A prime regular does not drop a division
- **WHEN** a 28-year-old who has started most of last season in a 9500 division is measured against that country's
  second division (7000) and against another country's top flight (8750)
- **THEN** the second division sits a full refusal span under his floor and the other top flight sits at or above it

#### Scenario: A frozen-out regular keeps his floor for a year
- **WHEN** the same player was dropped from the side four months ago
- **THEN** his floor still reads as a recent regular's

#### Scenario: A man good enough for his division does not drop one to play
- **WHEN** a 25-year-old backup whose observable ability starts a side in the 9500 division he plays in, with no record
  as a regular there, is measured against that country's second division (7000) and another country's top flight
  (8750), with and without a plan to prove himself on loan, and after a season on the bench without agreeing to consider a particular lower-level job
- **THEN** the second division sits a full refusal span under his floor and the other top flight sits at or above it,
  in every case
- **AND** at 34, with the plan, the second division sits at or above his floor

#### Scenario: A backup can go down to play
- **WHEN** a 24-year-old who has never been a regular in a 9500 division plays there as a backup, and is measured
  against that country's second division (7000)
- **THEN** the second division sits at or above his floor

#### Scenario: A fall is not measured from the last fall
- **WHEN** a 27-year-old regular in a 9000 division moved a year ago to a 6000 division, and is measured against a 4000
  division
- **THEN** the 4000 division sits a full refusal span under his floor
- **AND** the 6000 division he plays in reads as not under his floor at all

#### Scenario: The strongest claim stands
- **WHEN** one player's ability reads lower than his name, and another's name reads lower than the top-flight
  division he starts nearly every match in
- **THEN** the first player's standing is his name, and the second's is that division

#### Scenario: The floor never sits above the division he already plays in
- **WHEN** a player whose name reads as top-flight plays in the second division and has never been a regular higher up
- **THEN** his standing is capped at the second division's reputation

#### Scenario: The tolerance widens with youth, months unsold and a plan to step down
- **WHEN** players aged 16, 19 and 23 with no market resignation and no plan are compared, and a 27-year-old who is
  fully resigned, or fully committed to stepping down, is compared with one who is neither
- **THEN** the tolerance falls from 16 to 19 to 23 and is flat from 23 onward, and is wider for the resigned and for the
  committed 27-year-old
- **AND** a season unsold lets the international above stop refusing the third division outright

#### Scenario: No view objects to nothing
- **WHEN** either the division's reputation or the player's standing is unknown
- **THEN** the division reads as not under his floor at all

#### Scenario: The same division for a temporary and permanent job

- **WHEN** the 25-year-old agrees to consider regular starts in the second division for the remainder of this campaign
- **THEN** that job is within his loan floor for the agreed term, while an unapproved deputy job and a permanent move retain his ordinary floor
- **AND** the temporary choice expires if he withdraws it or the agreed opportunity lapses

### Requirement: A transfer request takes persistence and stands until it is answered

A player SHALL make a formal transfer request only after his reasons have held continuously for two weeks. Once made,
the request SHALL stand until he moves, or until no reason has held for thirty days, when he SHALL withdraw it with a
dated record. A reason returning inside those thirty days SHALL continue the same request.

Two events with his manager SHALL each make a player mean to leave at the next registration window: his manager refusing
him in a playing-time talk, and a falling-out with his manager. Each SHALL be a named reason that makes a request at
once from when clubs may first agree terms for him in that window until it shuts, and SHALL then be spent. A refusal
SHALL be a reason only while he starts less often than he expects to. Until it is spent, a player who holds either SHALL
raise no talk with his manager, and his friction with the manager SHALL escalate no further, as if he had already asked.
Every standing request SHALL carry at least one reason, whichever route made it. A player SHALL raise a playing-time or
loan talk no sooner than that talk's cooldown allows, whether his plan or his benching raises it.

A player who has arrived SHALL raise no reason that asks for a bigger stage: outgrowing his club, ambition mismatch, a
stronger league, a new challenge, or continental football.

A player planning to step up SHALL name first-team football as his reason only when the plan came from his claim on a
place at his club, after a loan, going unanswered, and only while he is out of the side, read from his recent starts and
from last season's there. Any other player planning to step up asks for a bigger club.

#### Scenario: A one-day reason makes no request
- **WHEN** a key player's reason to leave fires for a single day and stops
- **THEN** he makes no request and nothing is listed

#### Scenario: A refused talk waits for the window
- **WHEN** a player's manager turns down his playing-time talk three months before the summer window opens
- **THEN** he makes no request and raises no talk until a fortnight before the window opens, when clubs may first agree
  terms for him
- **AND** then he asks, naming the refusal as his reason, if he is still starting less often than he expects to

#### Scenario: A refusal is spent with its window
- **WHEN** the window a refused player asked in shuts with him unsold
- **THEN** the refusal is no longer a reason, and his request lapses thirty days later unless another reason holds

#### Scenario: Back in the side by the window, he does not ask
- **WHEN** a refused player is starting as often as he expects to while the window is open
- **THEN** he makes no request, and the refusal is spent when the window shuts

#### Scenario: A falling-out asks in the window whatever his minutes
- **WHEN** a player who starts every week has fallen out with his manager and the window is open
- **THEN** he asks, naming the falling-out as his reason

#### Scenario: He does not ask the same thing every week
- **WHEN** a benched player's last playing-time talk is a week old and its cooldown has two weeks to run
- **THEN** he raises no talk that week, and no refusal can make him a request

#### Scenario: Every request says why
- **WHEN** any player holds a standing request
- **THEN** at least one reason can be read from it

#### Scenario: A flickering reason is one request
- **WHEN** a player's reason fires and lapses repeatedly for four months, never lapsing for thirty days
- **THEN** he has made one request in those four months

#### Scenario: A request lapses with a record
- **WHEN** a player's only reason to leave has been gone for thirty days and he has not moved
- **THEN** he withdraws his request, and his record shows the date

#### Scenario: Nobody at the top asks for a bigger stage
- **WHEN** a player has arrived at one of the world's biggest clubs
- **THEN** he raises no reason asking for a bigger stage, whatever his ambition

#### Scenario: A returnee passed over asks for football
- **WHEN** a player back from a loan, whose claim on a place went unanswered, plans to step up from a club that is still
  not starting him
- **THEN** he asks to leave, naming first-team football as his reason

#### Scenario: A backup who means to step up does not ask for football
- **WHEN** a backup who has not come back from a loan plans to step up from a club that is not starting him
- **THEN** he does not ask for first-team football

#### Scenario: Starting less than he hoped is not being out of the side
- **WHEN** a returnee planning to step up starts most matches, though less often than he expects to
- **THEN** he does not ask for first-team football

### Requirement: Being listed by his club is not asking to go

A move SHALL read as his own doing only when he had asked, formally or through what he wanted at the time. A club
listing him SHALL NOT read as his asking. A player sold while listed who had not asked SHALL remember being sold
against his will.

#### Scenario: Listed and sold while wanting to stay
- **WHEN** a player with no request, who wants to stay, is listed by his club and sold
- **THEN** he remembers being sold against his will by that club

#### Scenario: He asked
- **WHEN** a player with a standing request is listed and sold
- **THEN** he holds nothing against the club for it

### Requirement: A man in the side lets an unanswered request drop

A player with a standing transfer request who is starting most of his club's matches SHALL let it drop when two
transfer windows have closed on it with him still listed and unsold, with a dated record that nobody came for him. He
SHALL NOT make another request for a year, except through an event with his manager. The listing he asked for SHALL then
be withdrawn as for any request that ends. What he wants SHALL NOT change because the request dropped.

#### Scenario: Two windows and nobody came
- **WHEN** a player starting most of his club's matches has a standing request through two window closes with no move
- **THEN** he withdraws it, and his listing comes down the next day

#### Scenario: A man out of the side goes on asking
- **WHEN** the same request stands for a player who is not starting
- **THEN** it stands for as long as his reasons hold

#### Scenario: Not again inside the year
- **WHEN** his reasons to leave keep holding after he let the request drop
- **THEN** he makes no new request for a year, and may make one after it

#### Scenario: A falling-out does not wait
- **WHEN** he falls out with his manager inside that year
- **THEN** he asks to leave at once

### Requirement: A player can follow up an unanswered request for football

A player SHALL be able to take a due career decision to the manager while loan-listed or for sale if no agreement answers it. The manager SHALL address the actual request through an attainable role and review, a search for a suitable loan, consideration of a permanent departure, or a reason for declining and a next decision date. The player's record SHALL distinguish a private intention, a conversation, the answer, a formal transfer request and the outcome. A listing initiated by the club alone SHALL confer no player consent.

An expressed preference to move down for regular football SHALL inform which admissible offers the player considers and, if it persists, his existing request for first-team football. Ordinary cooldowns, existing grievance and request periods, live commitments, withdrawal and the player's right to decline SHALL apply. A loan enquiry alone SHALL NOT make a formal transfer request.

At a due review the player SHALL distinguish a preference for a permanent job with a loan as an acceptable alternative from an insistence on permanent departure. A request for first-team football, an unanswered search or unhappiness alone SHALL NOT imply refusal of a loan or authority to advertise a sale. The manager SHALL consider an acceptable placement even while willing to hear private bids. An explicit decision to reject loans, a credible current home trial, required cover or a conflicting agreed move SHALL still prevent an incompatible search.

#### Scenario: Already listed and still waiting

- **WHEN** a reserve's promised search has reached its review without a move, he asks what happens next, the topic is available and no agreement or pending grievance precludes a talk
- **THEN** the manager addresses the unsuccessful search despite the loan listing
- **AND** the response leaves one actionable plan and no duplicate listing, promise or repeated talk on the same facts

#### Scenario: The player wants to leave permanently

- **WHEN** a blocked player maintains a wish to move down for regular football for the ordinary two-week period, no trial is in progress and no other reason has already opened a request
- **THEN** he makes one request for first-team football and his owner reassesses the loan plan and opportunities for a permanent move before the next viable window
- **AND** if he insists on leaving permanently and rules out loans, the owner ends uncommitted loan work and honours the request to sell

#### Scenario: He prefers a lasting job but would take a season of starts

- **WHEN** a blocked player asks to move down for regular football, names a loan as an acceptable alternative and his club approves the search
- **THEN** the manager can seek that placement and consider private bids without a public sale listing or a second transfer request
- **AND** the request, review date and right to decline a specific offer survive a change of squad

#### Scenario: A smaller club offers an immediate job

- **WHEN** a settled reserve seeking regular football can join a smaller club permanently on acceptable terms or move to another crowded bench on similar terms
- **THEN** the credible job can win even without a previous loan and the player can still reject an unsuitable division, role or wage

#### Scenario: The owner refuses release

- **WHEN** the club needs the player for genuine cover and declines his request
- **THEN** he can retain his aim for the next eligible review, with the refusal recorded and no invented offer, competing commitment or premature release

### Requirement: The player can propose a different route to senior games

At a due review of a stalled search a player who wants football SHALL compare his best realistic home opportunity and known offers with a temporary drop in level, a shorter term and a different role. His preferences SHALL reflect time spent waiting, prior treatment, likely use, career goals and personal circumstances. He SHALL be able to communicate acceptable alternatives, including one he would take only if a preferred job is unavailable. The owner SHALL retain his conditions and the review date. A listing, manager request or passage of time alone SHALL confer no consent.

#### Scenario: An ambitious prospect chooses a smaller team

- **WHEN** a player asking for games has waited a full season, has been told there is no immediate first-team opening and prefers a season starting in a lower division to another year in a reserve squad
- **THEN** he asks his club to approach suitable teams at that level without first demanding a permanent transfer
- **AND** he can preserve his ambition to return and decline a specific offer that fails to provide the role

#### Scenario: The preferred jobs are gone

- **WHEN** a keeper has received no suitable offer of regular starts and considers a named short spell covering an injured starter preferable to staying idle
- **THEN** he can make that alternative available to staff at the next review while a keeper who still insists on regular starts keeps that condition
- **AND** neither decision creates a public sale listing or an agreement with a borrower

### Requirement: Learn from the available market

A player SHALL be able to revise his acceptable level when eligible inactivity accumulates without a credible path or demand, including when there are too few appearances for a reliable start ratio. This evidence SHALL be independent of hidden potential.

#### Scenario: An unanswered search
- **WHEN** repeated efforts to find football fail while the player is available and blocked
- **THEN** the player can widen the range of acceptable jobs without requiring a public sale listing
- **AND** repeated checks of the same vacancy do not independently increase the pressure

#### Scenario: Alternatives become real
- **WHEN** a current approach or bid, an active trial or a credible home route offers a new option
- **THEN** the player suspends the extra concession attributable to an unanswered search

#### Scenario: An offer is the only offer
- **WHEN** the buyer and owner agree a fee and approach the player
- **THEN** the player evaluates this job without treating the same buyer as an alternative
- **AND** a different club reaching personal terms can restore leverage until that alternative lapses

### Requirement: The cost of waiting for competitive football changes a player's choices

A player seeking senior football SHALL become more willing to consider and accept otherwise viable moves as time he could have played passes without a credible route. With the desire to play, missed opportunities and alternatives held constant, losing the next opportunity SHALL carry more weight when less playing career remains. He SHALL be able to widen the level, duties or duration he will consider at a due review, including without a public listing or a reliable sample of senior starts. The response SHALL be bounded and independent of hidden current and potential ability.

#### Scenario: A season passes without a route
- **WHEN** a settled senior player has no realistic starts, wants football and has waited through a further eligible window without a viable alternative
- **THEN** his willingness to consider attainable work at a smaller club increases until he has exhausted the concessions he is willing to make
- **AND** a useful loan and an affordable permanent job can both enter his search

#### Scenario: A short remaining career
- **WHEN** two otherwise comparable players face another half-season without football, both want immediate games and neither has reached maximum flexibility
- **THEN** the player with less playing time left in his career gives greater weight to playing now

#### Scenario: A young player grows into the first team
- **WHEN** an academy player turns 18 after playing regularly for the youth side without a senior commitment
- **THEN** his academy years supply no accumulated senior grievance and he has time to settle
- **AND** an interrupted explicit senior commitment can still prompt a discussion at any age

#### Scenario: The apparent wait includes enforced absence
- **WHEN** a player misses fixtures through injury, suspension or compulsory absence, has a period without fixtures or appears repeatedly in scouting scans on the same day
- **THEN** those events add no eligible time lost or extra failed windows
- **AND** a pre-existing unresolved wait remains distinguishable from the absence

#### Scenario: A cameo and a sustained return
- **WHEN** a blocked player makes one late substitute appearance and subsequently earns a regular job
- **THEN** the cameo alone cannot erase the whole wait and the sustained return reduces the pressure to move

### Requirement: Only attainable alternatives justify postponing football

The player SHALL compare the available job with staying and with other credible choices known to him at that decision, including viable loans and permanent transfers. Bargaining power SHALL reflect the quality, timing and likelihood of those choices. A routine enquiry, an unplayable role or the very bid under consideration SHALL NOT by itself cancel the cost of waiting.

#### Scenario: Two routes to one offer
- **WHEN** a borrower approaches twice and an earlier interested club has withdrawn
- **THEN** the player sees one job and no rival from those events

#### Scenario: The other job cannot help
- **WHEN** another club is discussing terms but its position is incompatible or its start date misses the player's available period
- **THEN** that discussion supplies no immediate alternative to playing now

#### Scenario: A second club offers a real choice
- **WHEN** a different club has a compatible live permanent job offering secure terms and timely starts while the player considers a loan
- **THEN** the player can prefer that job
- **AND** an offer first received later cannot change the earlier decision

### Requirement: A player's departure has an effective date

A player's market status SHALL distinguish interest, an accepted bid, preparation for immediate departure and a signed commitment to move later. A future departure SHALL preserve the current club's right to select him until the move takes effect, subject to his registration and the fixture rules. The record SHALL identify the destination and relevant date or condition. Only incompatible commitments SHALL prevent further moves. Resolving a separate negotiation SHALL leave existing agreements intact.

#### Scenario: A January agreement for summer
- **WHEN** the player agrees to join a rival after his current contract expires in June
- **THEN** his club can plan his replacement and select him in the spring
- **AND** the future employer has no playing rights and the player cannot sign a conflicting agreement

#### Scenario: A second negotiation expires
- **WHEN** an earlier enquiry expires after a future deal with another club has become binding
- **THEN** the player's departure still names the agreed club and date and his current availability is unchanged

#### Scenario: Immediate talks collapse
- **WHEN** an imminent transfer falls through at the medical
- **THEN** protection specific to that transfer ends and the player's existing injury or competition restrictions remain
