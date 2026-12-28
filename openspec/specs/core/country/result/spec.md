# core/country/result Specification

## Purpose
Owns season-boundary result processing for a country: reputation updates, once-a-season squad-registration enforcement, preseason recovery, end-of-season trophy/promotion/prize distribution, domestic cup awards, and the monthly loan-return/recall cadence.

## Requirements

### Requirement: Country reputation moves from league competitiveness, international success, and transfer activity
A country's domestic reputation SHALL be bounded to 0–10000 and reviewed once per completed assessment period. It SHALL use recent senior competitive balance, measured continental performance and any transfer evidence limited to that period. Replaying a day, adding youth divisions, having famous clubs or counting historic deals again SHALL confer no extra success. Domestic standing, youth development, international team strength and association coefficients SHALL remain distinguishable.

#### Scenario: A country has zero clubs with high team reputation
- **WHEN** less famous entrants win continental matches
- **THEN** their actual success contributes even though none crosses a reputation threshold

#### Scenario: A country has completed more than 50 transfers in the reputation window
- **WHEN** the next period begins without further transfers
- **THEN** those transfers confer no new activity and repeated daily reads leave scores unchanged

### Requirement: Squad registration enforcement fires once per season and produces a durable event
Season opening SHALL enforce the main team list for each applicable domestic competition. Each omitted senior player SHALL get one durable event per actual omission decision. A lawful later registration window or exemption SHALL update eligibility from its effective date. Rechecking an unchanged list SHALL create no new event. Unrelated youth and reserve lists SHALL be unaffected.

#### Scenario: A country has no foreign-player limit configured
- **WHEN** no other registration restrictions apply
- **THEN** the review omits nobody and leaves other squads untouched

#### Scenario: Readmission
- **WHEN** a player omitted at opening is added on a permitted review date
- **THEN** the earlier omission remains in history, future fixtures use the revised list and omitted status no longer blocks that list

### Requirement: Preseason training camps rebuild match readiness only

During preseason, the country SHALL give every available club player one off-season camp day per tick, scaled by the club's
training-facility quality. A camp day SHALL raise a non-injured player's match readiness toward a ceiling of 20. It
SHALL NOT change stamina or any other technical, mental, physical or goalkeeping attribute. Those change only through
the development tick and the club's training sessions. Injured players and players released to a national side SHALL be skipped entirely.

#### Scenario: A player is injured during a preseason tick
- **WHEN** preseason training camps process a club's roster
- **THEN** an injured player's match readiness and stamina are left unchanged that tick

#### Scenario: A fit player's summer in camp
- **WHEN** preseason camps run every off-season day for a fit player
- **THEN** his match readiness rises with facility quality, and his stamina, concentration, composure, decisions, first
  touch, passing and technique are not raised by the camps

#### Scenario: International during camp
- **WHEN** a club camp overlaps a call-up
- **THEN** the club camp adds no readiness to the absent player

### Requirement: Season-end trophy and promotion events are fired once per league table

At season end, every non-friendly league with a completed final table SHALL award a league-title trophy event to its
champion. The title SHALL be softened in a league that sends sides up to a division above it.

Promotion events (a promotion achievement and a PromotionCelebration) SHALL go to exactly the sides the season-end swap
moves up into a higher division, and to no other side. None of these SHALL receive one:

- a reserve side barred from going up
- a side whose group was allotted fewer places than its own promotion places
- every side of a league that no division relegates into

Grouped competitions crowned by a playoff SHALL NOT fire a table-based title event for the zone/conference topper.

#### Scenario: A lower-tier league's champion also gains promotion
- **WHEN** a tier-2+ league crowns a table-top club that the swap moves up
- **THEN** that club's players receive both a softened TrophyWon event (prestige 0.6) and a full PromotionCelebration event

#### Scenario: A reserve side tops a lower-tier table
- **WHEN** a B team whose first team plays in the tier directly above wins a tier-2 league that promotes two sides
- **THEN** the B team's players receive the softened TrophyWon event but no PromotionCelebration
- **AND** the two sides that actually go up in its place each receive a promotion achievement and a
  PromotionCelebration event

#### Scenario: A group allotted fewer places than it declares
- **WHEN** a division relegating three sits above two groups that each declare two promotion places
- **THEN** the second group's runner-up, who stays down, receives no promotion event

#### Scenario: A league is crowned via a playoff bracket
- **WHEN** a league's settings mark it as playoff-crowned
- **THEN** the table-top finisher does not receive a table-based league-title event; the eventual playoff winner is awarded separately

### Requirement: Prize money and TV revenue are distributed by a top-heavy quadratic curve

End-of-season prize money and merit-based TV revenue SHALL be distributed across a league table using a quadratic decay by finishing position (better position gets disproportionately more), normalized so the shares sum to the full pool; TV revenue additionally splits 50% equally among all clubs and 50% by the same merit curve.

#### Scenario: A league table is processed for season awards
- **WHEN** prize money is distributed across a completed final table
- **THEN** the champion's share of the prize pool is larger than any lower-placed club's share, following the quadratic position-decay curve

### Requirement: Domestic cup winner awards require an appearance in the winning campaign

A domestic cup's winner-fan-out SHALL award the trophy happiness event and reputation impact only to players who actually appeared in a winning-campaign match (per that player's cup competition statistics); unused substitutes and players who never made the squad receive nothing, and involvement scales the event's magnitude by appearance count with an extra bonus for having played in the final itself.

#### Scenario: No player on the winning roster has any recorded cup appearance
- **WHEN** the domestic cup resolves and every eligible check finds zero cup statistics entries
- **THEN** no trophy achievement or player award is applied that tick, and the win is deferred rather than silently dropped

### Requirement: Loan returns process on a monthly cadence and route buyout options correctly

The monthly scan for surplus returns SHALL remain confined to the 1st and days 28+. Contractual expiry SHALL be processed on the resolved date, including mid-month, or on the first catch-up pass. An existing option or obligation SHALL be resolved before any purchase separately agreed for after the loan. An expiring loan with a stored
purchase obligation SHALL always execute the buyout.

A borrower SHALL exercise a stored purchase option only when its board approves the purchase. The board SHALL apply the same considerations it uses for a negotiated signing.

- The player's squad role on loan indicates the purpose of the purchase.
- The board values that purpose against the best players the borrower owns in that position and compares its valuation with the fee.
- The board's confidence in the evidence from the loan season grows with appearances.
- The club must be able to afford the fee.

A player who has recently asked to make the loan permanent SHALL earn the deal more of the board's stretch.

When the board turns the option down, the option SHALL lapse and the player's decision record SHALL attribute the decision to the board. The player SHALL follow any valid conditional agreement that now becomes effective. Otherwise he SHALL return to the parent club.

An exercised option SHALL then need the player's own signature. He SHALL appraise a permanent deal at the borrower as he would any personal terms. He SHALL treat his loan squad role as the promised role, weigh the borrower's division against his level floor and regard his owner as the club he would leave.

When he refuses, the option SHALL lapse and the decision record SHALL attribute the refusal and its cause to the player. He SHALL follow any valid conditional agreement that now becomes effective. Otherwise he SHALL return to his parent club.

A buyout he signs SHALL count as a move he chose. So SHALL an executed obligation, which he agreed to with the loan. He
SHALL NOT remember either as being sold against his will.

#### Scenario: A loan carries a binding obligation to buy
- **WHEN** the loan expires and an obligation-to-buy fee is stored
- **THEN** the buyout always executes regardless of the player's appearance count or rating

#### Scenario: A loan carries an option to buy and the borrower cannot afford the fee
- **WHEN** the loan expires, only an option is stored and the borrowing club cannot afford the fee
- **THEN** the option lapses and the player is returned to the parent club instead of being purchased

#### Scenario: A board does not buy a body for its bench
- **WHEN** a loanee who spent the season as cover has no competing agreement and the option costs more than the board's valuation of that role
- **THEN** the option lapses, the player returns to the parent club, and the decision record shows the option turned
  down by the board

#### Scenario: A board buys the starter it cannot replace
- **WHEN** a loanee who started the season ends the loan with an option priced inside the board's valuation of a
  starter, at a borrower whose own best player in that position is clearly weaker
- **THEN** the board approves the purchase and the player is asked to sign

#### Scenario: Appearances are evidence, not a gate
- **WHEN** two loanees of the same ability, role and option fee end their loans at the same borrower, one after
  twenty-five appearances and one after eight
- **THEN** the board values the player it watched less at no more than the one it watched more

#### Scenario: An international declines the option of a third-tier club
- **WHEN** a fifty-cap international owned by a top-flight giant ends a season of starts at a third-tier borrower
  whose board approves its option and no other agreement exists
- **THEN** the option lapses, he returns to the giant, and his decision record shows the declined buyout attributed to
  him

#### Scenario: The same option is signed in his own division
- **WHEN** the same season and the same option are at a borrower in his parent club's division
- **THEN** he signs, ownership passes to the borrower, and he stays where he played

#### Scenario: A signed buyout is not a sale against his will
- **WHEN** a buyout he signed completes
- **THEN** he carries no memory of having been sold against his will by his parent club

#### Scenario: An executed obligation is not a sale against his will
- **WHEN** a loan's obligation to buy executes at a borrower under his floor
- **THEN** ownership passes to the borrower, and he carries no memory of having been sold against his will by his
  parent club

#### Scenario: A mid-month loan expires

- **WHEN** a loan ends on 15 May while there is no monthly surplus review
- **THEN** the spell closes on its due pass and any applicable purchase rights are resolved that day

### Requirement: Warehoused loan surplus can be returned early, independent of loan expiry

For a loanee outside the borrower's plans with no pending permanent purchase, the borrower SHALL weigh sustained unused eligible opportunities against the agreed role, evidence quality, the prospect of future minutes and the remaining term. Where the role is unknown, only observed opportunity and use SHALL support a review. Settlement time and match samples SHALL determine how confident the club is in that reading. Crossing a calendar date or fixture count alone SHALL NOT initiate an early return. A completed low-use cover assignment or an absence with no eligible opportunities SHALL NOT count as underuse. A place outside the depth chart SHALL justify review only.

The borrower SHALL initiate an early return only if the player is fit, there is no purchase option, obligation or pending permanent deal, and a review of the player's actual position, available fixtures and competing commitments confirms there is no realistic prospect of restoring his role. The borrower SHALL need a completed playing-time discussion and follow-up, continuing underuse, the player's willingness and the parent's acceptance of a better first-team role under the loan review requirements. The borrower SHALL NOT end the loan unilaterally or act as a substitute for a blocked parent recall. Expiry and purchase decisions SHALL retain their existing dates and precedence.

#### Scenario: A loaned-in player has played 2 games in 100 days and sits outside the club's positional depth chart

- **WHEN** the monthly return scan finds a player with two appearances in twelve eligible fixtures over 100 days, behind his agreed involvement, outside the borrower's kept group and without a purchase option
- **THEN** the borrower can raise a review, and the player remains on loan unless the follow-up and agreed football plan justify ending it

#### Scenario: A long absence contains too little opportunity

- **WHEN** the same player has had only two eligible fixtures because of injury or a break in official competition
- **THEN** that limited opportunity supplies insufficient evidence for an early return on this ground

#### Scenario: A short cover commitment was met

- **WHEN** a settled backup has played the small share agreed for his cover role and the other conditions for an early surplus return hold
- **THEN** the borrower cannot use underuse to end that spell

#### Scenario: Levadiakos has played the prospect only in its U18s

- **WHEN** a loan runs from 3 September 2026 through 18 May 2027, the player has five U18 appearances and no first-team minutes by 28 October, the borrower has played seven senior fixtures and Spartak can only offer its reserves or another search
- **THEN** the borrower keeps the loan active, even if its surplus assessment is high
- **AND** the monthly review produces no return, second listing or new registration

#### Scenario: A borrower can no longer offer the agreed position

- **WHEN** a settled player remains excluded after a discussion and follow-up, his position is covered for the remaining term, there is no purchase commitment, and he and his parent agree to his available first-team role at home
- **THEN** the borrower can return him once on a permitted surplus review date with the failed placement and agreed role recorded

#### Scenario: A refused recall cannot become a borrower decision

- **WHEN** the owner cannot exercise a recall and the borrower can still restore the role or has made no independent proposal
- **THEN** the player stays on loan even if the owner wants him back

### Requirement: A parent exercises a recall for a current first-team need

The parent SHALL recall only on an existing recall date with an open contractual right, sufficient time served and remaining, and a fit, eligible player. It SHALL either meet the conditions for a reviewed playing-time recall or demonstrate an emergency. An emergency SHALL require a documented loss of cover, an unfilled position for an upcoming competitive first-team fixture before the loan ends, no suitable available alternative at the club and a loanee capable of filling that position in time. The emergency alone can justify acting without a playing-time review. A low position-group count, complaint, request to return or open clause alone SHALL NOT authorise a recall.

#### Scenario: Emergency cover for a specific match

- **WHEN** the parent's available keepers are injured, there is no eligible internal replacement for a scheduled league match and a fit keeper can return under his recall clause in time
- **THEN** the parent can recall a suitable keeper even if his loan is thriving and records the vacancy and match that prompted the decision

#### Scenario: A thin group still has cover

- **WHEN** the parent has fewer defenders than usual but can cover its upcoming fixture with a fit, eligible player from another squad
- **THEN** no emergency recall occurs
- **AND** an uncovered right-back position cannot justify recalling a centre-back unable to play there

#### Scenario: The recall cannot help

- **WHEN** the clause is closed, there is no confirmed competitive match before expiry or the loanee cannot be registered or selected in time
- **THEN** the club cannot exercise an emergency recall

### Requirement: An early return fulfils one current plan

Before ending a loan early the clubs SHALL recheck the same active loan, the applicable rights and the opportunity at home. They SHALL fill each vacancy only once across squads and countries. The parent SHALL apply the approved first-team plan on arrival without guaranteeing selection. If the purpose has disappeared, the loan SHALL continue. A permitted early return SHALL preserve applicable future transfer dates, finances and player history. Contractual expiry, buyout and authorised editor cancellation SHALL remain independent.

#### Scenario: A vacancy changes before the return

- **WHEN** the incumbent recovers or the club fills the only opening before the proposed return takes effect
- **THEN** the loanee stays with the borrower and no return decision or financial change is recorded

#### Scenario: Two borrowers have cover for the same job

- **WHEN** two loaned players in different countries could cover one emergency and a return pass runs twice
- **THEN** only one player comes back to the first-team plan, the other loan continues and only one registration and settlement occurs
- **AND** the returning player is neither relegated to the reserves nor offered for another loan as part of this return

#### Scenario: Another agreement is waiting

- **WHEN** a valid emergency recall brings home a player whose agreed sale cannot register until July
- **THEN** the return leaves the agreed earliest sale date intact and the player receives no conflicting new loan

### Requirement: Season-end promotion and relegation keep every division at constant size

Once every non-friendly league and every required playoff in the country have finished, the system SHALL swap sides across each
non-split league's lower boundary. It SHALL use the frozen final tables and the places the league ladder allots to that
boundary.

- The worst-placed eligible sides in automatic places and the sides relegated by a completed playoff SHALL go down. An upper side winning its retention tie stays.
- Each lower league SHALL send up its top eligible automatic qualifiers and confirmed promotion playoff winners within its allotted places. A protected reserve ceiling SHALL apply before playoff entry.
- Automatic places SHALL rank champions first across the lower leagues, ahead of runners-up. Contested places SHALL follow the bracket results.
- Relegated and promoted counts SHALL always be equal. When either side has fewer candidates than allotted, both SHALL
  be cut to the smaller count, dropping the lowest-ranked promotions first.
- Each lower league SHALL take back exactly as many relegated sides as it sent up. Relegated sides SHALL be dealt
  worst-first, one per lower league in turn in league-id order, skipping leagues whose vacancies are filled.

#### Scenario: A single division above two regional groups
- **WHEN** a six-team division relegating four sits above two groups of four that promote two each
- **THEN** the top two of both groups go up
- **AND** the bottom four go down worst-first into the first group, the second group, the first group and the second
  group, and the divisions end at six, four and four sides

#### Scenario: Ranked groups inside one tier
- **WHEN** a Gold group relegates two into a Silver group of the same tier, and Silver relegates four into four regional
  zones that promote one each
- **THEN** two sides swap each way between Gold and Silver, Silver's bottom four go one into each zone, every zone
  champion goes up into Silver, and every division keeps its size

#### Scenario: Third place loses the playoff
- **WHEN** third loses and fifth wins the reserved promotion place following two automatic promotions
- **THEN** the two automatic clubs and fifth move up, three come down and only confirmed promoted teams receive the celebration

### Requirement: A reserve side is never promoted into its first team's tier

A club's non-first team that plays in a league (B team, reserve, "2" side, U23, Jong side) SHALL NOT be promoted into a
league whose tier is the same as, or higher than, the tier its club's first team plays in. When such a side finishes
inside the promotion places, it SHALL stay where it is and the next eligible side in that table SHALL go up in its
place. A reserve side MAY still be relegated.

#### Scenario: A B team tops the division below its first team
- **WHEN** a club's B team finishes first in tier 2 while its first team plays in tier 1, and tier 2 promotes one side
- **THEN** the B team stays in tier 2, the tier-2 runner-up is promoted, and the bottom side of tier 1 is relegated in
  exchange

#### Scenario: A reserve side two tiers below its first team
- **WHEN** a reserve side tops tier 3 while its first team plays in tier 1
- **THEN** it is promoted into tier 2 like any other side

### Requirement: A team in a senior division moves only on its own result

A club's team that plays in a non-friendly division SHALL change division at the season-end swap only when that team is
itself promoted or relegated. It SHALL end the swap in the division it moved into.

When a club's first team changes division, only the club's sub-teams that play in youth or friendly competitions SHALL
follow it, into the matching youth or friendly competition of the first team's new division.

#### Scenario: A promoted B team stays promoted
- **WHEN** a club's B team is promoted from tier 3 to tier 2 while its first team stays in tier 1
- **THEN** after the swap the B team plays in the tier-2 division, and that division has as many sides as it had before
  the swap

#### Scenario: A first team's relegation leaves its B team where it plays
- **WHEN** a club's first team is relegated from tier 1 to tier 2 while its B team plays in tier 3
- **THEN** the B team still plays in tier 3, and the club's youth sides follow the first team to the youth
  competitions matching tier 2

### Requirement: Parachute entitlements follow first-team tier changes, not group swaps

When a season-end swap moves a club's first team across a tier boundary:

- a club whose first team was relegated SHALL start a parachute entitlement from the tier it left, at season zero,
  replacing any running entitlement
- a club whose first team was promoted SHALL lose any parachute entitlement

When the swap is between ranked groups of the same tier, no club's parachute entitlement SHALL change.

#### Scenario: Dropping from Gold to Silver inside one tier
- **WHEN** a Gold first team whose club carries a parachute from tier 2, one season elapsed, is relegated into Silver
  of the same tier
- **THEN** the entitlement is still from tier 2 with one season elapsed, and the club of the Silver side promoted in
  its place gains none

#### Scenario: Dropping out of the tier
- **WHEN** a Silver first team in tier 3 is relegated into a tier-4 zone
- **THEN** its club starts a parachute entitlement from tier 3 at season zero

### Requirement: The season-end statistics snapshot separates the season played from the season opening

When a country's new season starts, the system SHALL freeze every player's closing season into their career history and
open their next-season spell. Two divisions apply to each team the player is rostered at:
- the closing season SHALL be filed under the division the team played it in, even when the season-end swap has
  already moved the team
- the next-season spell SHALL open under the division the team plays the coming season in

A player on a youth or reserve squad SHALL have both rows filed under the club's first team, using the first team's
division for the closing season and the first team's division for the coming season.

When the snapshot catches up on seasons whose snapshot was missed, every season except the most recent SHALL open its
successor in the same division it was filed under. Only the most recent season's successor SHALL open in the division
the team moved into.

#### Scenario: A promoted club's players open the new season in the higher division
- **WHEN** a club plays the 2029/30 season in Serie C/C, the season-end swap promotes it to Serie B, and the 2030/31
  snapshot then runs
- **THEN** each of its players' 2029/30 rows SHALL be filed under Serie C/C
- **AND** each player's open 2030/31 spell at the club SHALL be labelled Serie B

#### Scenario: A relegated club's players open the new season in the lower division
- **WHEN** a club plays a season in tier 1 and the swap relegates it to tier 2 before the snapshot runs
- **THEN** its players' closing-season rows SHALL be filed under tier 1 and their new-season spells SHALL open under tier 2

#### Scenario: The promotion year freezes under the division it was played in
- **WHEN** the promoted club stays in Serie B for the whole of 2030/31 and the 2031/32 snapshot runs
- **THEN** each player's frozen 2030/31 row at the club SHALL be filed under Serie B

#### Scenario: A loanee at a promoted club
- **WHEN** a player on loan at a club that has just been promoted is snapshotted with the loan continuing into the new
  season
- **THEN** the new-season loan spell SHALL open under the club's new division and keep its loan flag

#### Scenario: A youth player whose club's first team changed division
- **WHEN** a player on a club's under-19 squad is snapshotted after the first team was relegated
- **THEN** the closing season SHALL be filed under the first team with the first team's old division, and the new
  season SHALL open under the first team with its new division

#### Scenario: An academy graduate starts in the season he joined for
- **WHEN** a club's academy graduates a player on its season-start day, after the closing season's matches and before
  that day's snapshot
- **THEN** the player SHALL have no row for the closing season, and his first row SHALL be the season now starting,
  under the club's first team

#### Scenario: An unmoved club
- **WHEN** a club stays in the same division across the season-end swap
- **THEN** its players' closing-season rows and new-season spells SHALL both carry that division

### Requirement: An unpriced binding purchase settles at current player value

A binding loan purchase SHALL settle at its recorded fee, including a recorded zero. When the binding clause has no price, the borrower SHALL buy the player at expiry for his current player value in his loan team and league. The borrower payment, parent receipt, player history and completed transfer SHALL use the same amount. The binding clause SHALL protect the spell from a surplus return before expiry.

#### Scenario: The imported contract omits the binding fee

- **WHEN** a binding loan expires with an undisclosed price and the player's current value has changed during the spell
- **THEN** the borrower takes ownership and both clubs settle once at the value on the expiry scan, even if the borrower's remaining transfer budget is lower

#### Scenario: The loan has no purchase clause

- **WHEN** a loan expires with no recorded fee, binding purchase or separately agreed future acquisition
- **THEN** the player follows the ordinary return process

### Requirement: A club cannot settle a purchase of its own player

A purchase SHALL have distinct owning and acquiring clubs. Encountering a self-loan in a running world SHALL clear its loan links, retain one owned player under his existing main terms and produce zero purchase, sale, instalment, departure or transfer-history activity. Reprocessing the same event SHALL have no further effect.

#### Scenario: An existing self-loan reaches a buyout scan twice

- **WHEN** Marseille already owns and fields a player whose malformed loan names Marseille on both sides, with an option or an obligation worth $38 million
- **THEN** the two scans leave one owned registration, the original main contract and the same club accounts, with no purchase decision or history row

#### Scenario: A distinct borrower owes its parent a fee

- **WHEN** an obligation between two simulated clubs comes due and settlement is retried
- **THEN** the borrower acquires the player once, the parent receives the fee once and the history contains one permanent acquisition

### Requirement: A loan ending without a simulated parent reaches a final disposition

The first scheduled return scan at or after expiry SHALL close the borrower registration and the loan spell once. A named external parent with continuing employment rights SHALL retain the player until those rights expire. A player with no remaining employer SHALL enter the free-agent pool once under his original identity. A continuing loan SHALL remain effective until a contractual reason to end it arises. A return SHALL preserve spell evidence and SHALL create no purchase or sale. A binding purchase with a distinct identified seller SHALL settle on its existing terms.

#### Scenario: The parent exists outside the simulated leagues

- **WHEN** the borrower’s loan ends on 30 June and the named outside parent has the player under contract through the following December
- **THEN** the first due scan removes him from the borrower and records his return to that parent, he stays off the free-agent market during that contract, and he becomes available once it expires

#### Scenario: Employment ended or no owner was recorded

- **WHEN** an expired loan has no remaining parent contract, as with Jonan Tan, or its only parent identifier is zero and there is no employment record
- **THEN** the first due scan closes the spell and places that player in the pool once, preserving his borrower history across subsequent scans

#### Scenario: A foreign parent is reachable

- **WHEN** the parent is present in another simulated country and the loan ends without a buyout
- **THEN** its team receives the same player with his main terms and completed spell, and the borrower no longer registers him

#### Scenario: An outside parent is named on a live loan

- **WHEN** the parent is absent from the simulated leagues and a scan runs before the loan is due, with no early-return or recall decision
- **THEN** the player continues at the borrower on the recorded terms

#### Scenario: An identified outside seller has a binding purchase clause

- **WHEN** the borrower owes a fee under a genuine obligation to buy from a named external parent and the loan comes due
- **THEN** one payment to that seller and one permanent registration close the spell, and a later scan cannot settle it again

### Requirement: A future acquisition takes effect only after the actual spell closes

A loan SHALL close once with its history, payments, involvement and review evidence preserved. After existing purchase rights resolve, the first eligible registration day on or after both closure and the agreed earliest date SHALL deliver a valid acquisition. The buyer's registration calendar, owner rights, existing obligations, contract, reservations, quotas and active parties SHALL be checked before transfer. An absent, conflicting or invalid agreement SHALL leave the player with the ordinary lawful employer or free-agent disposition and release all inapplicable commitments. A later pass SHALL be safe to repeat.

#### Scenario: R01 A clean handover to the borrower

- **WHEN** the owner agreed a sale to the borrower without an option and registration is open at expiry
- **THEN** the player's registered service continues there under one permanent deal and the finished loan remains distinct

#### Scenario: R02 A handover to a third club

- **WHEN** the owner agreed a sale to a third club, all conditions hold and the window is open at expiry
- **THEN** the player's loan closes and he joins the buyer once on that date with no intervening parent appearance, artificial home promise, second loan or duplicate vacancy

#### Scenario: R03 An option lapses

- **WHEN** the borrower's board or the player declines the option and a valid conditional third-party agreement exists
- **THEN** the refusal remains attributable and the other agreement can proceed under its signed terms

#### Scenario: R04 Calendars differ

- **WHEN** the borrower closes its season in May and the buyer can first register the player in July
- **THEN** the player returns to the parent under the surviving contract, the loan wage split ends and the pending deal completes on the first permitted July date if valid

#### Scenario: R05 A permitted early recall

- **WHEN** the parent exercises a valid recall before the contracted end while a future sale exists
- **THEN** the loan closes early, the agreement keeps its earliest delivery date and the buyer cannot accelerate it unilaterally

#### Scenario: R06 A cancellation changes the facts

- **WHEN** an authorised editor action cancels a loan or changes facts essential to a pending sale
- **THEN** the loan action follows its ordinary rules and the deal is rechecked, preserving its earliest date if valid or recording its failure and freeing all reservations if incompatible

#### Scenario: R07 A hard registration failure

- **WHEN** a temporary registration obstacle remains when the buyer's agreed final registration day has passed
- **THEN** the deal closes unfulfilled with a reason, the player remains with the proper employer and no fee, acquisition, new wage or phantom appearance is recorded

#### Scenario: R08 The owner loses employment rights

- **WHEN** the parent contract ends before delivery and the player has no other employer
- **THEN** the paid acquisition cannot settle, any pending reservation clears and the ordinary free-agent process takes the player once

#### Scenario: R09 One spell crosses borders and squads

- **WHEN** the owner, borrower and buyer are in different countries and the player is in the borrower's youth team when a season boundary and expiry coincide
- **THEN** the correct side's performances are preserved, the buyer receives the same player and the owner alone receives the agreed seller entitlement

#### Scenario: R10 A settlement is retried

- **WHEN** a delivery pass runs again after success or cancellation
- **THEN** the final owner, registration, staff promises, transfer record, fees, wage obligations, clauses, club accounts and career history match one successful pass or one cancellation

### Requirement: Qualification reactions follow official entries
The country SHALL distinguish projected places from confirmed routes. Player and club reactions SHALL identify the competition and stage actually earned, including entry through a cup or playoff. No reputation threshold alone SHALL trigger an achievement.

#### Scenario: South American qualifier
- **WHEN** a Brazilian team earns a Libertadores berth
- **THEN** it receives the appropriate South American qualification outcome once and no European qualification event
