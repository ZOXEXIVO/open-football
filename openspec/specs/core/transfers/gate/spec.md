# core/transfers/gate Specification

## Purpose
Decides whether a prospective move may happen at all — the staged plausibility model, the player's own appraisal of an offer, and the squad-fit and quota checks a buyer must clear.

## Requirements

### Requirement: Staged eligibility gate for every move
The system SHALL evaluate every prospective transfer or loan through an ordered sequence of eligibility stages (from "may be privately scouted" through "may be shortlisted," "may show public interest," "may open negotiation," "may agree personal terms," to "may complete") and SHALL only allow a downstream action once the move has cleared every stage up to and including the one that action requires.

Every route by which a club opens, keeps or advances attention on another club's player SHALL read this one gate, and SHALL name the stage its action needs:

- keeping a file on him, a place on a watchlist, or a staff recommendation needs "may be privately scouted";
- a place on a shortlist, or a transfer request opened for him, needs "may be shortlisted";
- interest shown in public needs "may show public interest";
- talks with his club need "may open negotiation".

A route that is filling a shirt in the window it is shopping in MAY ask for a later stage than its action needs. No route SHALL decide the question by a rule of its own, and no route SHALL be given a yes or a no in place of the stage the move reached and what stopped it.

The gate SHALL read the same club and the same player the same way on every route. What a route cannot supply SHALL NOT read as favourable:

- a move's market reach SHALL always be the club's own reach into that market;
- a player who cannot be read SHALL NOT be pursued.

#### Scenario: Move blocked before negotiation
- **WHEN** a club wants to open formal negotiations for a player who has not cleared the negotiation-eligibility stage
- **THEN** the system refuses to create a negotiation and reports the blocking reason instead

#### Scenario: A move that may be watched but not approached
- **WHEN** a club's year-round watch reads a key player his club will not release, who would play in the club's division, whom the club could pay, and whose market the club works
- **THEN** the move reaches "may be privately scouted" and the club may keep a file on him
- **AND** no shortlist place, public interest or negotiation follows

#### Scenario: The same pair reads the same on every route
- **WHEN** the request scan, the breakout watch and the staff's advice each consider the same player for the same club on the same day
- **THEN** each is given the same stage and the same blocking reason

#### Scenario: A player who cannot be read is not pursued
- **WHEN** a foreign name in a club's memory no longer resolves to a readable player
- **THEN** no recommendation, transfer request or shortlist place is made for him

### Requirement: Player availability is graded, not boolean
The system SHALL classify how available a player is on a graded scale (none, soft, real, forced) rather than as a single yes/no flag, driven by signals such as a triggered release clause, a formal transfer request, a matching listing, near-expiring contract with an affordable fee, financial distress at the selling club, or informal unhappiness/agent circulation.

#### Scenario: Release clause forces availability
- **WHEN** a buyer triggers a player's release clause
- **THEN** the player's availability is graded "forced," bypassing the sporting-importance and reputation-drop checks that would otherwise apply

#### Scenario: Real availability from a formal transfer request
- **WHEN** a player has formally requested a transfer and a club matching the request's deal type approaches
- **THEN** the player's availability is graded "real," which unlocks the importance/step-down hard gate and waives the wage-floor requirement for that approach

### Requirement: Hard reject rules protect important players from unsolicited poaching
The system SHALL reject an unsolicited approach for an important player at a materially stronger club when no availability signal is present, using continuous thresholds on player importance and the sporting/reputation gap rather than fixed categories.

#### Scenario: Important player refuses an unsolicited step-down
- **WHEN** a club with importance ≥0.78 to his current side is approached unsolicited by a club representing a sporting drop of ≥0.16, with no availability signal open
- **THEN** the approach is hard-rejected before negotiation can start

#### Scenario: Prime-age domestic starter resists a smaller step-down
- **WHEN** an important player aged 23–30 is approached unsolicited for a domestic move representing a sporting drop of ≥0.19, with no opening signal
- **THEN** the approach is hard-rejected

### Requirement: Registered-foreigner quota limits, but rarely fully blocks, a signing
The system SHALL treat a buying club's registered-foreigner quota as a continuous factor that discourages recruiting further foreign players as it fills, and SHALL only hard-block a foreign signing outright when the buyer is already at or over its quota.

#### Scenario: Quota fully consumed blocks a foreign signing
- **WHEN** a club is at or over its registered-foreigner quota and the candidate is a foreign player
- **THEN** the signing is blocked outright

#### Scenario: Quota nearly full only discourages
- **WHEN** a club has one registration slot remaining under its foreign quota
- **THEN** the club may still complete a foreign signing, though the fit assessment reads reduced room

### Requirement: Squad fit exempts promising youth and short-handed groups
The system SHALL treat a candidate as squad-surplus (blocking recruitment) when his assessed ability sits well below the squad average for his position group or he would rank outside the group's depth cap, but SHALL exempt promising young players and SHALL bypass the fit check when the position group is short-handed.

#### Scenario: Promising youth is exempt from the surplus check
- **WHEN** a candidate is 23 or younger with believed potential more than 10 points above his believed current ability
- **THEN** he is not treated as squad-surplus, unless the club's development quota for that position is already full

#### Scenario: Short-handed group bypasses the fit gate
- **WHEN** a position group's current size plus one signing would still fall below the club's depth cap
- **THEN** the squad-fit check is bypassed because the club needs bodies regardless of surplus concerns

### Requirement: Player-side appraisal weighs money against sporting, role, and personal factors
The system SHALL evaluate whether a player accepts a move as a single utility score summed across weighted axes, and
SHALL accept the move only when that utility, plus a fixed per-negotiation random disposition, exceeds zero. The axes
are:

- money
- sporting trajectory
- promised role
- destination prestige
- home pull
- pressure to leave
- attachment to the current club
- personal circumstance and memory
- fit with his own career plan
- the level floor
- his career, including his long-term dream and the competing opportunities in this particular job

The level-floor axis SHALL be zero or negative:

- Its penalty SHALL grow with how far the division he would play in sits under his level floor.
- The penalty SHALL be discounted by the weight money carries for him at that point of his career. A payday late in a
  career, or on an expiring deal, can buy a division a player in his prime refuses.
- When either the destination's division or his floor cannot be read, the axis SHALL be zero.
- When a refusal's cause is named, the level-floor axis SHALL count toward a sporting step-down.

The career axis SHALL combine a long-term dream with an assessment of the opportunity on offer.
The dream component SHALL follow the same rules for domestic and foreign moves.

- A permanent move toward the level his dream names SHALL pay, and a move away from it SHALL cost, in proportion to his
  conviction. Nothing SHALL be paid for going beyond that level.
- An offer from the club his dream names SHALL earn the full dream benefit unless his current need for playing time defers the move.
- A cost from the dream SHALL be discounted by the weight money carries for him, as on the level-floor axis.
- A loan SHALL leave the long-term dream unchanged and contribute nothing through that component.
- Without a dream or the evidence needed to compare it to the offer, the dream component SHALL be zero.

Only a job with a projected share of starts SHALL contribute through competing ambitions. The player SHALL
compare a possible debut for a favourite club, international selection, continental football, a reunion or
return with what he could give up at his current club, including captaincy and a lasting place in its history.
The strongest consideration SHALL contribute to the decision. The appraisal SHALL identify that aim and,
where available, the alternative it displaces. If the combined career cost is the largest reason for refusal,
the refusal SHALL name his career.

A goal the dream feeds, such as going home or staying, SHALL reach the appraisal only through its existing axis, and
SHALL NOT be counted again on this one.

#### Scenario: A raised offer that reaches the player's number is guaranteed accepted
- **WHEN** a club raises an offer so that the computed utility plus the player's disposition exceeds zero
- **THEN** the player accepts; the acceptance is not re-rolled at the higher offer

#### Scenario: A sporting step-down needs a compensating wage
- **WHEN** a move represents a sporting step-down for an ambitious player
- **THEN** the money axis must be raised enough to offset the sporting-axis penalty before total utility can turn positive

#### Scenario: A loan a division under his floor is refused whatever the push
- **WHEN** a 27-year-old international at a top-flight giant, listed, unhappy, asking to leave and promised a
  first-team shirt, is offered a loan into a division a full refusal span under his floor
- **THEN** he refuses, and the cause is a sporting step-down
- **AND** the same offer from a club one division nearer, at or above his floor, is accepted

#### Scenario: Late in a career the floor is for sale
- **WHEN** a 33-year-old with the same floor, on an expiring deal, is offered a large wage and a key-player role in
  that same division
- **THEN** the level-floor penalty is small and he accepts
- **AND** a 27-year-old offered a smaller raise there still refuses

#### Scenario: An unread division objects to nothing
- **WHEN** the destination's division or the player's floor cannot be read
- **THEN** the level-floor axis contributes nothing to his utility

#### Scenario: A star at a giant does not sign for a second-tier club
- **WHEN** a 22-year-old key player who has arrived at one of the world's biggest clubs is listed by it and offered a
  large wage and a key role by a club in a division well under his floor
- **THEN** he refuses, and the cause is a sporting step-down or his career

#### Scenario: A climber takes the step
- **WHEN** two otherwise identical players are offered the same move to a bigger club at the same wage, and one has
  strong conviction in a dream above his club while the other wants only to make a career
- **THEN** the career axis is positive for the climber and zero for the other, and the climber is the likelier to accept

#### Scenario: His club calls
- **WHEN** a player whose dream names a club is offered terms by that club at less than he earns
- **THEN** the career axis pays in full, and he accepts a cut he would refuse elsewhere

#### Scenario: A loan leaves the dream alone
- **WHEN** a 20-year-old reaching for the top is offered a loan to a smaller club with no competing opportunity
- **THEN** his long-term dream adds no cost to the loan and the career axis contributes nothing

#### Scenario: A favourite club offers too little football
- **WHEN** a player prioritises first minutes, a starting role or games before selection and his favourite club projects fewer starts than he has at home and less than a quarter of its games
- **THEN** the appraisal withholds the full dream benefit while still weighing the actual opportunity
- **AND** with no projection, an offer solely as a prospect for the future also defers that benefit

#### Scenario: A debut competes with selection for a tournament
- **WHEN** a player can make a rare start for his favourite club or play regularly in the required role elsewhere before selection
- **THEN** regular starts can outweigh the debut and the appraisal records which aim was displaced
- **AND** an offer that starts too late or in the wrong position gives no advantage toward that selection

#### Scenario: An attractive destination has no projected role
- **WHEN** a former coach invites the player back but the club has no estimate of his share of starts
- **THEN** the invitation alone contributes no competing ambition to the appraisal

#### Scenario: A move that serves nothing he wants
- **WHEN** a move's level is below where he plays and the career axis is the largest cost, and he refuses
- **THEN** the refusal names his career as the cause

### Requirement: Reservation wage is derived, not separately authored
The system SHALL derive a player's minimum acceptable wage algebraically as the wage at which his total appraisal utility equals zero, rather than computing it from an independent formula.

#### Scenario: Reservation wage reflects a compensable step-down
- **WHEN** a player's sporting-axis penalty from a step-down is known
- **THEN** his reservation wage is exactly the wage that offsets that penalty and every other axis to zero net utility

### Requirement: A club pursues a player only when their standing fits
Before any other stage, the gate SHALL check the player's acceptable level, the club's ability to afford his wage and its market reach. When any one fails, the move SHALL NOT reach "may be privately scouted". The club SHALL neither keep a file for that move nor take a later action on it. The reason SHALL name the fact that failed.

**His level.** He would play in the division the club's first team plays in. The division SHALL be read against his level floor, never against the club's reputation, and for every buyer, however close its reputation is to his club's.

- For a purchase, a division less than a full refusal span under his floor SHALL pass. A division further under it SHALL pass only when the most the club could hold for his shirt reaches the wage at which, by his own appraisal, money alone carries him there. That wage SHALL rise the more of his career and his contract he still has to run, and SHALL fall toward what he earns late in a career or on an expiring deal.
- For a loan, the gate SHALL use the player's current floor for the communicated role and term, including an expressly accepted lower level. Any division below that applicable floor SHALL fail. A player who has formally requested a transfer SHALL be exempt, and his own appraisal of the terms decides. A forced route SHALL be exempt.
- An unread division or an unread floor SHALL object to nothing.
- Youth, months unsold and a plan to step down SHALL widen pursuit by the same amount as they widen his floor.

**His wage.** The club could pay him.

- For a purchase, the most the club could hold for his shirt SHALL reach the wage he would ask to move. The personal appraisal SHALL supply the wage at which a move that changes nothing else about his football is worth making to him. Whatever pushes him to leave SHALL lower it and whatever holds him where he is SHALL raise it, continuously. No category of player SHALL be exempt from the comparison.
- What the club could hold for his shirt SHALL be the greatest of its own pay for a player like him stretched as far as it stretches for any signing, the room its wage structure gives one shirt and its owner's envelope.
- For a loan, the club's share of the wage he already has SHALL be within what it can carry. A valid offer to retain the full wage SHALL give the borrower zero wage cost for that qualifying job from the first check. Conditional support SHALL be checked against the actual duty, dates and authority before talks.

**Its market.** The club's reach into his market, from the corridor between the countries and what the club itself knows of it, SHALL meet the market floor. A route forced by a release clause, a player who has formally asked to leave, and a player listed long enough to be resigned to it SHALL pass regardless, because in each his own side is reaching out.

The current terms and the player's communicated conditions SHALL apply to the move being considered. Apart from a change in those conditions, temporary events and unrelated offers SHALL NOT decide whether the file may exist. Whether his club would release him and whether the fee is within reach SHALL cap how far the move goes, as the later stages already do.

#### Scenario: A club in a division he refuses keeps no file on him
- **WHEN** a 20-year-old squad player at a top-flight club, with four years on his contract, is a candidate for a club whose division sits a full refusal span under his floor and which could hold less for his shirt than he earns
- **THEN** the move does not reach "may be privately scouted", by any route, and the reason names his level

#### Scenario: A big name in a weak division is read by its division
- **WHEN** a club whose reputation is within one tier of a giant's plays in a division a full refusal span under the floor of that giant's key player, and cannot pay what carries him there
- **THEN** it does not pursue him, although its reputation alone would have let it

#### Scenario: Late in a career the floor is for sale to a club that can pay it
- **WHEN** a 33-year-old on an expiring deal and a 26-year-old with four years left share a floor a full refusal span above a division, and a club in that division could hold half as much again as either man's wage for one shirt
- **THEN** the club may pursue the 33-year-old
- **AND** it does not pursue the 26-year-old

#### Scenario: Months unsold widen who may pursue him
- **WHEN** a listed backup's floor has fallen, over months unsold, to within a refusal span of a club's division
- **THEN** his level no longer stops that club

#### Scenario: A club that cannot pay him
- **WHEN** a settled 27-year-old squad player earning 3.5M a year is read by a club in a division he would play in, whose own level pays a player like him 0.6M and which has 1M of room for one shirt
- **THEN** the move does not reach "may be privately scouted", and the reason names his wage

#### Scenario: A player pushed out asks less
- **WHEN** the same player has been listed by his club and left out for months, so that the wage he would ask to move has fallen under what that club could hold for his shirt
- **THEN** his wage no longer stops that club

#### Scenario: A club with no way into his market
- **WHEN** a player is read by a club in a country that neither imports from the country he plays in nor from his own, and that has no scout and no signing of its own there, so that its reach is under the market floor
- **THEN** the club keeps no file on him
- **AND** once he formally asks to leave, the market no longer stops that club

#### Scenario: A loan into a division under his floor
- **WHEN** a borrower whose club reputation is still top-flight after relegation now plays two divisions under an international's floor
- **THEN** the loan is not pursued, and the reason names his level

#### Scenario: A transfer request leaves a loan to him
- **WHEN** the same international has formally requested a transfer
- **THEN** his level does not stop the approach, and the borrower's division is weighed in his own appraisal of the terms

#### Scenario: What his club would do is not standing
- **WHEN** a club's standing fits a first-team regular whose club would not sell him
- **THEN** the club may keep a file on him, and the move goes no further until his club's position changes

#### Scenario: A reserve invites interest at a lower level

- **WHEN** a fit reserve with no formal transfer request authorises a lower division for a rotation loan, his club offers to retain all wages for that job and a covered borrower can register him but has no wage room
- **THEN** the club can assess him privately for that role and progress through the ordinary stages when it can support the job
- **AND** a parent invitation, the borrower's own enquiry and a covered cross-border search apply the same conditions

#### Scenario: The concession has limits

- **WHEN** a club can offer only an excluded role, the player withdraws his willingness to step down, or the owner requires a contribution that club cannot afford
- **THEN** the affected loan loses the benefit of that concession at the next check and cannot advance on the previous terms
- **AND** a separate purchase or another valid opportunity retains its own assessment

### Requirement: A club is read one way by every route
The system SHALL read a buying club's side of any move from one account of the club, taken once for a pass: the division its first team plays in, its standing, what it could hold for one shirt, the fee it can reach, and the markets it knows. Every route and every stage SHALL use that account.

- The first team SHALL be the club's main squad.
- The fee it can reach SHALL be the gate's affordable ceiling. When the club's finance holds no transfer budget, every route SHALL fall back to the same figure, the budget on its transfer plan.
- No route SHALL read the club's standing, division, wage room or fee reach by a rule of its own.

#### Scenario: Two routes cannot disagree about the club
- **WHEN** the domestic approach and the foreign approach read the same club on the same day
- **THEN** both read the same standing, the same division, the same wage ceiling for a given player and the same fee reach

#### Scenario: A club with no budget on its books
- **WHEN** a club's finance holds no transfer budget and its transfer plan holds one
- **THEN** every route reads the plan's budget as the fee it can reach

### Requirement: Fee affordability gates negotiation
The system SHALL block a permanent-move negotiation unless the buyer can fund the fee for the player. Whether the buyer can fund his wage SHALL be read earlier, as part of standing fit. A player's availability SHALL NOT waive the wage comparison. It lowers what he asks.

#### Scenario: Fee ceiling blocks a permanent move
- **WHEN** a player's estimated value exceeds the buyer's affordable ceiling (1.40 times its transfer budget, floored at 25% of wage budget for emergency funding)
- **THEN** the permanent-move negotiation is blocked on fee grounds

#### Scenario: Availability lowers the ask instead of waiving the test
- **WHEN** a player his club has listed, who has been frozen out for months, is read by a club that could hold less for his shirt than he earns now but more than he would now ask
- **THEN** the wage side does not stop the move
- **AND** a club that could hold less than he would ask does not open talks for him, listed or not

### Requirement: A purchase for after the loan has an independent route through the move gate

The staged gate SHALL distinguish a purchase for registration after the loan from an immediate purchase and from a subsequent loan enquiry. A live loan alone SHALL cap immediate execution. It SHALL NOT cap a valid future purchase at private scouting. Identical parties, evidence, dates and terms SHALL yield the same stage and reason through every route. The gate SHALL apply the existing standing tests, ownership, willingness, fit, affordability, market calendars, registration and personal terms to the relevant action and date.

During a loan in which the player's value has risen, the borrower and covered third clubs SHALL be able to pursue a private purchase for delivery after the spell. A buyer able to meet the current valuation SHALL be able to prepare the bid. An actual qualifying bid SHALL satisfy the owner's willingness to sell even under a plan to retain the player. A private opportunity SHALL confer no public sale status. Contract rights, prior commitments, buyer eligibility and the player's decision SHALL remain independent.

#### Scenario: G01 The owner is open to a future sale

- **WHEN** a Serie B club can afford and register the player at the proposed date, the owner can sell and both parties are willing
- **THEN** the purchase can progress through shortlist, public interest where relevant, negotiation and agreement while the loan runs, with completion waiting for delivery

#### Scenario: G02 Immediate cover cannot wait

- **WHEN** a club needs someone to play before the active loan ends
- **THEN** this player cannot fill that immediate need, even if a separate funded future search could pursue him

#### Scenario: G03 The parent protects a successor

- **WHEN** the parent intends to keep the player and the borrower has classified him as surplus without any independent basis for overriding the owner's protection
- **THEN** the borrower's opinion gives no sale authority and eligible observers can remain at private scouting

#### Scenario: G04 The borrower wants to keep him

- **WHEN** a borrower with no option has an attainable permanent role and a willing owner
- **THEN** the club can enter ordinary fee negotiations for delivery after the loan without first releasing the player

#### Scenario: G05 Subsidy masks the wage

- **WHEN** a club could carry the borrower's wage contribution but cannot meet the player's permanent wage ask
- **THEN** a purchase fails the wage test even if a plausible later loan remains available

#### Scenario: G06 The current division does not decide the next one

- **WHEN** a player accepted a temporary drop but his permanent level floor or role needs rule out settling there
- **THEN** he can reject a permanent proposal despite thriving on loan, and a stronger admissible destination can still pursue him

#### Scenario: G07 A small budget and a large fee

- **WHEN** a club meets the player's standing but cannot fund the parent's asking terms
- **THEN** it can retain an otherwise justified file and cannot negotiate beyond its affordable ceiling

#### Scenario: G08 Only one party can sell

- **WHEN** the buyer is the owner, the seller cannot be established or the seller lacks rights through the proposed delivery date
- **THEN** the approach cannot reach a paid agreement and the recorded reason distinguishes self-purchase, missing authority or expiring rights

#### Scenario: G09 A club asks about next season

- **WHEN** a second potential borrower has a suitable future role during the spell
- **THEN** it can register a nonbinding enquiry and re-evaluate after return, with no overlapping loan registration, promise of availability or displacement of a permanent commitment

#### Scenario: A protected player appreciates on loan

- **WHEN** a covered buyer has a suitable job, can fund the player's full terms and offers his increased current value during an eligible period for an admissible future registration
- **THEN** the offer reaches the owner despite its intention to keep him and the absence of a public listing
- **AND** neither an immediate purchase during the loan nor an incompatible signed commitment is permitted

### Requirement: A player evaluates the temporary job he agreed to consider

A loan appraisal SHALL compare the duty, credible use over the term and prospects after it with the player's realistic home opportunity and actual alternatives. It SHALL use his current conditions for the loan and preserve his full contractual pay regardless of the split between clubs. When the only objection is the previously unacceptable division and the offer meets the player's newly stated conditions, the former level restriction SHALL no longer defeat his choice. A changed offer SHALL use the player's original disposition in that negotiation. Private scouting or the owner's preference alone SHALL NOT count as player agreement.

#### Scenario: An attractive short spell

- **WHEN** a player seeking a first-team opportunity agrees to consider a specific lower division for a short run of starts, the job is credible, his salary is protected and he prefers it to all actual alternatives
- **THEN** he accepts those personal terms even if he would have declined the division before his review
- **AND** replacing the supported starts with a role he ruled out leaves him free to decline

#### Scenario: Paying his salary once

- **WHEN** the parties revise only which club pays the player's existing salary, from a shared wage to full parent payment
- **THEN** the player's financial assessment is unchanged and the borrower is assessed on the revised contribution
- **AND** changing the split supplies no additional role, personal consent or new random disposition

### Requirement: Compare the football in a smaller club's offer

The player SHALL compare the attainable share of a suitable role against his current opportunities for both a permanent offer and a loan. Low demand can reduce the premium over fair pay with regard to financial security, without granting consent.

#### Scenario: Same drop with different jobs
- **WHEN** a blocked player with few options weighs a regular role and another bench place at the same lower level
- **THEN** the regular role can justify a larger sporting compromise subject to the player's preferences and trust
- **AND** the terms still require approval by the player and clubs

#### Scenario: An untested player and a blocked player
- **WHEN** a player without a reliable senior sample has a verified record of waiting without football
- **THEN** the club and player compare the proposed role with the actual home plan or the documented absence of a role
- **AND** a neutral default share or a run of reserve starts cannot establish him as a senior regular
- **AND** a new arrival without evidence of exclusion keeps his initial expectations

### Requirement: Additional attainable football has value across admissible moves

The value a player places on extra football SHALL reflect the credible gain over staying, his need for games, the fixtures available and his confidence in the promise. As an eligible wait grows, an offer meeting his stated conditions and improving his football SHALL become more attractive until his willingness reaches its limit. A nominal status boundary SHALL NOT be the sole reason to disregard an improvement. The same evidence SHALL inform domestic and foreign approaches, personal terms and the derivation of a permanent reservation wage. Previously agreed terms, the player's current minimum conditions and the disposition for this negotiation SHALL remain effective.

#### Scenario: A player accepts what he once passed up
- **WHEN** a player with no alternative and a marginally insufficient offer is assessed again at a later independent review after prolonged eligible inactivity, with the same proposed terms and disposition
- **THEN** the value of playing now can turn the earlier refusal into acceptance without a new random draw or an increase in pay
- **AND** an outstanding refusal still prevents reopening unchanged talks during its protected period

#### Scenario: An honest rotation place
- **WHEN** a player with no home minutes would accept rotation and a borrower offers a credible share just below the ordinary regular role on the correct side of the pitch
- **THEN** those minutes carry value and a small change across the regular boundary changes the playing benefit gradually
- **AND** a keeper expressly seeking starts can still rule out an unused deputy role

#### Scenario: A deal offers no football
- **WHEN** a player is impatient but the proposed move merely exchanges one unused bench for another or has no remaining eligible match
- **THEN** that move gains no additional value from the prospect of playing now

#### Scenario: The package and the decision date are the same
- **WHEN** a domestic and a cross-border approach have identical known jobs, obligations, personal circumstances, eligibility and disposition
- **THEN** the player's valuation of time and job security is the same
- **AND** a new wage round retains the original disposition and a sufficient permitted raise still satisfies the derived reservation
