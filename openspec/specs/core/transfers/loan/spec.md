# core/transfers/loan Specification

## Purpose
Prices and gates the loan market end to end: the three-party agreement score, the continuous eligibility discounts a destination is judged on, the passport-based pull toward home, and the seller-side broadcast that cascades an unplaced player to a wider market.

## Requirements

For loans, **Agreed loans register automatically throughout the year** takes precedence wherever an earlier scenario or rule treats a transfer window, submission deadline, full squad list or foreign-player quota as a barrier to registration. Separate permanent transfers and match eligibility keep their own rules.

### Requirement: A loan agreement is scored as a continuous product of four willingness factors
The system SHALL score a loan by multiplying the parent's willingness to lend, the borrower's appetite, the player's consent and financial affordability, each on a scale from 0 to 1. Ordinary speculative pairings below 0.01 SHALL be discarded. For a current search authorised by both player and owner, a borrower with independent evidence for a real duty SHALL use a positive product for ranking when the stated playing and financial conditions can be met. That product alone SHALL NOT bar a supported proposal from consideration. A refusal, zero willingness, a failed eligibility stage or inadequate capacity SHALL still prevent agreement.

#### Scenario: A pairing below the floor is dropped
- **WHEN** the product of willingness, appetite, consent, and affordability for an ordinary speculative pairing falls below 0.01
- **THEN** the pairing is excluded from candidate lists as too implausible to represent

#### Scenario: No single hard veto blocks a loan by itself
- **WHEN** one of the four loan-agreement factors (say, borrower appetite) is low but not zero
- **THEN** the overall pairing score falls and the ordinary floor applies to speculative pairings

#### Scenario: An actual offer overcomes a low estimate of interest

- **WHEN** a borrower has a single preferred eligible candidate with a positive product below 0.01, its own observation supports the job, both player and owner have invited that role on affordable terms and the negotiation stage is open
- **THEN** it opens talks within capacity and each party still decides on the resulting offer
- **AND** an identical product without that evidence or authority cannot create talks

### Requirement: Loan guard checks convert eligibility into continuous discounts, not hard vetoes
The system SHALL apply continuous discounts for competition for minutes, overqualification and limited foreign quota headroom. It SHALL preserve binding registration and capacity limits and check the actual job against what the parties will accept. A keeper seeking regular starts SHALL require credible first-choice football. A keeper expressly open to deputy duties SHALL be assessed against the available work of a deputy.

#### Scenario: Goalkeeper loan requires undisputed status
- **WHEN** a keeper requires first choice and the established number one outranks him by at least eight ability points and leaves only occasional cup appearances
- **THEN** the club cannot sign him on that request even with fully subsidised terms

#### Scenario: Overqualification is discounted rather than blocked, except at the position-group cap
- **WHEN** a loan candidate's ability exceeds the borrower's current best in that position by up to 25 points (or up to 40 for a genuinely developmental loanee)
- **THEN** the borrower discounts the loan's attractiveness and blocks a fourth player in that group without sufficient ability margin

#### Scenario: A real opening for a deputy

- **WHEN** the number one is rated eight or more points above an available keeper, the club needs a deputy, he is assessed as ready for that job and the role offers competitive use the player and owner both accept
- **THEN** the difference from the starter alone cannot prevent an approach or agreement
- **AND** a spare registration slot without a credible senior opportunity cannot satisfy a search for games

### Requirement: Home-country loan destination is determined strictly by passport
The system SHALL determine whether a loan destination counts as "home" for a player using only his nationality/passport country, never his current club's league or spoken language.

#### Scenario: A foreign-league player is still evaluated against his passport country
- **WHEN** a player currently plays abroad but holds a different nationality than his home-mood desires suggest
- **THEN** "home" loan matching is evaluated strictly against his passport country_id, independent of the league he currently plays in

### Requirement: Cross-border loan reputation gates relax for development players
The system SHALL ease cross-border reputation-gap tolerance according to the player's assessed development opportunity, career priorities, experience at that level and credible football on offer. The player's division floor, market reach and registration rules SHALL still apply. A birthday alone SHALL NOT close a route.

#### Scenario: Development player drops a national tier for minutes
- **WHEN** a 22-year-old with room to grow, meaningfully below his own club's standard, is offered a loan to a lower-reputation national league with guaranteed minutes
- **THEN** the country-reputation gate that would otherwise block the move is fully lifted for him

#### Scenario: Settled player keeps a tighter tolerance
- **WHEN** a settled starter who values continuity considers the same cross-region loan
- **THEN** his attachment and limited sporting gain give him a tighter tolerance than the player seeking development

#### Scenario: A later breakthrough abroad

- **WHEN** a 25-year-old has the same observed development need, a suitable destination abroad and a comparable wish for starts
- **THEN** he can receive a development allowance on that evidence

### Requirement: Unanswered loan and permanent listings cascade to a wider market over time
The system SHALL widen the pool of clubs a listed player is offered to as time passes without a match, stepping down reputation tiers and discounting price on a fixed cadence, while never fully abandoning a floor of value.

#### Scenario: Seller-side broadcast cascades down a reputation tier weekly
- **WHEN** a loan listing goes seven days without a matching response
- **THEN** the broadcast reach cascades down one reputation tier, floored by the asset's own willingness-to-cascade score rather than reaching zero

#### Scenario: A stale permanent listing discounts and widens after a grace period
- **WHEN** a permanent listing has gone unsold for 21 days
- **THEN** the club begins actively shopping the player itself, and each further unanswered 7-day window cascades the offer one reputation tier further

### Requirement: A loan staged to clear a stranded listing carries the board's wage subsidy
When a club stages a loan as the result of a stranded-listing review, the share of the player's wage the parent club
keeps paying SHALL be the subsidy its board set at that review. The borrower SHALL pay a correspondingly smaller share,
within the same bounds that limit every other loan wage split. For another purpose the usual subsidy SHALL apply unless the owner explicitly approves different terms within its authority for that job. A playing-time request SHALL NOT override a board limit.

#### Scenario: A more resolved board pays more of the wage
- **WHEN** two otherwise identical stranded players are loaned to the same borrower, one staged with a higher board subsidy than the other
- **THEN** the borrower pays a smaller share of the higher-subsidy player's wage, and the parent pays the rest

#### Scenario: Other loans are unchanged
- **WHEN** a player is loaned out for development, without a stranded-listing review or a separate funding decision
- **THEN** the wage split uses the subsidy his loan purpose already implies

### Requirement: A player's consent to a loan is walled by his level floor
The player's consent factor SHALL use the same floor for the proposed duty and term as the initial approach and personal appraisal. The following scale SHALL apply to the distance below that floor.

- unchanged at or above the floor
- falling linearly across the refusal span
- zero a full span under it, so the pairing cannot advance even through a supported search

His age, his months on the market and his own plan already widen the floor, so they SHALL NOT relieve this term a
second time. A destination country he knows nothing about SHALL remain a cost, relieved by resignation and by his plan,
and never a wall.

#### Scenario: Half a span under his floor
- **WHEN** a borrower's division sits half a refusal span under the player's floor
- **THEN** his consent is half what it would be with the same borrower at the floor

#### Scenario: A full span under his floor
- **WHEN** a borrower's division sits a full refusal span or more under the player's floor
- **THEN** his consent is zero, and the pairing is excluded from candidate lists however willing the parent and the
  borrower are

#### Scenario: A strange country is not a wall
- **WHEN** a borrower's division is at or above the player's floor, but in a country he has no familiarity with
- **THEN** unfamiliarity reduces his consent without eliminating it

### Requirement: A club does not lend a man it holds back

A parent club SHALL hold back from lending three kinds of player at its key-player level:

- a player inside the starting slots there, at any age
- an established player within reach of its best at his position, judged on current role, observed level and record, whether or not he currently ranks
  among the starters there
- a player who is starting most of the first team's matches, read off the first team's own team sheet and never off a
  season spent on loan elsewhere

Only his own request or his own plan to go out and play SHALL open the door, and then only while he is not starting
most of the matches. A loan listing, a pathway stage or any other decision of the club's own SHALL NOT open it. No route
to a loan SHALL stage, list, approach or agree one for a man the club holds back, at home or abroad.

#### Scenario: A star third in line at a giant

- **WHEN** an established 27-year-old at a giant's key level is third in line at his position, has started few recent matches, and
  has not asked to go
- **THEN** his club reads lending him as below the point it entertains the idea, and no loan is agreed for him

#### Scenario: A boy behind a better man

- **WHEN** a 21-year-old developing at the same level is third in line at his position with a credible case for more football elsewhere
- **THEN** a season away remains open to him

#### Scenario: A man well behind the best at his position

- **WHEN** a 27-year-old who only just reaches the club's key level sits well behind its best at his position and is
  not starting
- **THEN** the club reads him as a man who needs football elsewhere

#### Scenario: The club's own stamp is no consent

- **WHEN** a club's loan list, a depth sweep or its pathway names a 27-year-old at its key level who starts most of its
  matches
- **THEN** no loan is staged, listed or agreed for him

#### Scenario: He asked, and he is out of the side

- **WHEN** a player at the key level who is not starting has formally asked to go
- **THEN** a loan is open to him

#### Scenario: He asked, and he is in the side

- **WHEN** a player at the key level who starts most of the matches has asked to go
- **THEN** his club does not lend him, whether the borrower is at home or abroad

### Requirement: Every route to a loan asks whether the parent entertains it

A loan SHALL be staged, listed, approached or agreed only when the parent club's reading of lending him is at or above
the point where it entertains the idea, whichever route raised it: its own pathway, a squad sweep, an unsold listing, a
borrower's approach at home or abroad, or his own request. The reading SHALL weigh every previous spell for this owner by useful minutes, progress and player preference. Repeated poor placements SHALL raise the evidence required for another loan. A successful spell, a changed role, an injury vacancy or a player's request can justify a further loan at any career stage. The number of previous spells SHALL NOT decide eligibility on its own. Lending a reserve SHALL preserve the first team's available depth. When the parent declines, retaining, selling and releasing the player remain possible.

#### Scenario: A third season away for a man it is not developing

- **WHEN** a 26-year-old squad player has twice been underused on loan, has an affordable permanent route he prefers, and a borrower offers the same poor football
- **THEN** the parent pursues the permanent route or retains him

#### Scenario: A second spell

- **WHEN** the same player has had one spell and is not playing
- **THEN** a loan remains open to him

#### Scenario: A boy's third spell

- **WHEN** a 21-year-old below his club's level has been sent out twice
- **THEN** his prior football and the proposed opportunity determine whether a third loan is justified

#### Scenario: A reserve the first team does not need

- **WHEN** a reserve-squad player is loan-listed at a club whose first team is thin in his position
- **THEN** his listing reaches the loan market

#### Scenario: A further senior spell with a purpose

- **WHEN** an established player enjoyed two productive spells, prefers another to sitting out his parent contract, and a borrower has lost its starter and can fund the role
- **THEN** the parent can entertain a third loan through either a borrower approach or its own listing

### Requirement: A contract's clauses read the club that holds the contract

A clause in a loaned player's parent contract SHALL NOT read the squad or the wages of the club he is lent to.

#### Scenario: A loan to a richer club

- **WHEN** a player whose parent contract matches his club's top earner is on loan at a club paying far more
- **THEN** his parent contract is unchanged

### Requirement: Players weigh the football a loan offers against the football they would get at home

For destinations the shared move gate permits, the player's consent and personal-terms decision SHALL both reflect the difference between his credible role at the borrower and his prospects at home. The value of that difference SHALL depend on his own playing-time expectations, career plan and evidence about the borrower keeping its word to him. An open shirt at a smaller or newly promoted club can outweigh its lower standing. Promotion alone SHALL confer no attraction on the player. Parent willingness, the borrower's need, affordability, division floor, market reach and registration SHALL retain their distinct effects. Domestic scans, foreign scans, unsolicited approaches and seller broadcasts SHALL use the same sporting comparison.

#### Scenario: A fringe player favours a promoted starter's shirt

- **WHEN** a player asking for football compares two admissible offers of identical financial terms, one with a regular place at a promoted side and one with less playing time at a slightly more prestigious club
- **THEN** the credible increase in playing time can give the first offer the higher consent and personal-terms readings

#### Scenario: A regular wants to stay

- **WHEN** an established regular with strong attachment to his club would lose playing time by joining the promoted side
- **THEN** the project supplies no sporting inducement from promotion alone, and his club's protection and his right to decline apply

#### Scenario: The player's floor still matters

- **WHEN** an ordinary loan fails the player's division floor or a foreign player cannot be registered
- **THEN** even an available starting shirt cannot complete that loan

### Requirement: A parent considers coaching at a development placement

For a development loan the parent SHALL weigh the playing time the borrower can support, how well the playing standard fits the player and what the parent can observe about coaching in his position and training facilities. Comparable football at a better-supported placement SHALL rank higher. A good training ground by itself SHALL NOT satisfy a loan arranged to get a player meaningful competitive minutes.

#### Scenario: Two borrowers can play the same prospect

- **WHEN** two admissible borrowers can offer the same credible minutes at the same playing standard and cost, but the parent has evidence of better coaching for his position at one
- **THEN** that destination ranks higher for a development spell

#### Scenario: The best academy offers only a bench

- **WHEN** a club with excellent facilities cannot offer the meaningful competitive role a blocked prospect and his parent require
- **THEN** the facilities alone do not qualify the offer as a suitable development placement

### Requirement: A usable established player or veteran can move on loan

A senior cover or regular-role loan SHALL be available to a player whose observed level, fitness, availability, contract and intentions suit the spell. Every route SHALL allow an otherwise suitable player to be considered beyond age 34. The parent SHALL be able to lend a fit fringe veteran who wants football and can be spared. Career runway and the length and purpose of the offer SHALL influence the decision. A development search can still target youth. The parent's protection for players it is using SHALL apply. Both past placements and the opportunity now offered SHALL inform its willingness.

#### Scenario: A 35-year-old can fill a short-term vacancy

- **WHEN** a fit 35-year-old is on the fringe, asks to play, has enough contract left, and can be spared for an affordable half-season spell at a club in an acceptable division
- **THEN** both a buyer search and a seller broadcast can advance him for that job and his age alone cannot prevent an agreement

#### Scenario: The same veteran has no reason to move

- **WHEN** a settled veteran is already the regular at his parent, and a borrower offers only occasional cover
- **THEN** the parent can keep him and the player can decline the smaller role

### Requirement: A loan return resolves the owner's development decision

For a completed spell the owner SHALL judge competitive minutes and starts against the fixtures the player could actually play, the level of the opposition and the reliability of observed performance. An unobservable or insufficient sample of opportunities SHALL be recorded as inconclusive. Repeated eligible omissions SHALL count as evidence of underuse. A player with too few minutes for a performance rating SHALL receive no negative rating by default. The owner SHALL compare that evidence with its original purpose, the current depth chart, contract runway, the player's wishes and prior spells. It SHALL record one verdict and reason per return. A further development loan SHALL have a credible benefit to the player. An effective spell can be extended at a fitting level, while an unsuccessful one requires a materially different opportunity. A player whose ceiling fits another club can be offered there permanently at a price the market supports.

#### Scenario: A successful loan leads to first-team minutes

- **WHEN** a prospect performs well in meaningful minutes at a suitable level, returns ready and has a first-team opening at his parent
- **THEN** his parent allocates him a supportable first-team role and the coach can select him in that role

#### Scenario: A successful loan leads to a sale

- **WHEN** an otherwise successful prospect remains blocked at home, a permanent buyer offers a suitable role and a fee the board accepts for its resale project, and the player accepts terms
- **THEN** the player can complete the permanent move, the owner closes the development plan and the proceeds are recorded once

#### Scenario: Another loan needs a better opportunity

- **WHEN** a prospect has repeatedly spent eligible matches on the bench and the proposed destination offers the same playing time at the same level
- **THEN** the club seeks a materially different placement, a permanent market or a role at home before it will arrange another spell

#### Scenario: No eligible football to judge

- **WHEN** a loanee has been injured throughout the spell or no eligible fixtures were played
- **THEN** the review records insufficient evidence and assigns no failed-placement verdict on elapsed time alone

### Requirement: A borrower weighs the football a prospect has actually played

For a loan vacancy, the borrower SHALL use verified senior involvement in its interest and ordering of suitable candidates. It SHALL read the level and side of each spell, including a previous loan, in domestic searches, foreign searches and responses to a parent's offer. The borrower's need, its credible minutes, affordability, registration, the parent's willingness and the player's consent SHALL still govern agreement.

#### Scenario: Choosing whom to borrow

- **WHEN** two otherwise equivalent prospects are available on the same loan terms for a rotation vacancy and one has already played twice in senior competition at a relevant level
- **THEN** the borrower gives him greater consideration and can choose him for the approach in a domestic or covered foreign market

#### Scenario: A parent offers a player around

- **WHEN** a parent offers its prospect to a club that could use him and his previous senior starts were at a lower-division borrower
- **THEN** the receiving club weighs those starts at the borrower's level and attributes any separately earned first-team appearances to the parent

#### Scenario: A loan the parties cannot support

- **WHEN** the prospect has two elite cameos but the parent refuses release, the player refuses the destination, or the borrower cannot support the offered role
- **THEN** that proposal cannot complete on those terms

### Requirement: A planned development loan reaches a borrower with a reason to play the prospect

A parent intending to lend a new signing SHALL carry credible destinations from acquisition planning into its approaches. It SHALL compare available minutes in the player's position, standard of opposition, coaching, support for settling in, financial terms and timing. A borrower SHALL compare that player with its own players, affordable permanent or free signings and other loan offers for the vacancy. It SHALL be able to propose a wage share, duration, role or option to buy the parent and player can consider. A projected opening SHALL become a placement only after the parent, borrower and player agree and registration succeeds. Multiple deals SHALL respect competing claims on the same shirt and budget.

#### Scenario: A smaller club wants a winger for this season

- **WHEN** a promoted club has an open role its academy winger cannot yet fill, a permanent signing exceeds its budget, and a prospect is willing to come on an affordable wage share with meaningful minutes
- **THEN** the borrower can pursue and register him through the ordinary loan market, and the parent can prefer it over a more prestigious club offering only occasional appearances

#### Scenario: The borrower backs its own academy player

- **WHEN** the borrower's own player can provide comparable football at lower total cost, or it requires an option to buy that the parent rejects
- **THEN** it can decline and the parent's planned destination remains unfilled

#### Scenario: The expected shirt disappears

- **WHEN** a target borrower fills the position, the player declines the destination or the window closes after an unconditional purchase
- **THEN** the parent retains the contract and wage obligation, can approach another admissible borrower, or sets a credible role and review date at home. The record shows the actual outcome

### Requirement: Development on loan depends on football and support the player receives

A development loan SHALL have a purpose, an agreed role and a review point. The parent SHALL monitor eligible starts and minutes, position, standard, known training and coaching, settling-in evidence and the reliability of performances. The player's development SHALL follow work done and football played at an appropriate level. During the spell the parties SHALL be able to continue a productive placement, arrange support or discuss a change of role. Persistent eligible underuse SHALL be able to trigger a recall or a different placement when the contract, window and next opportunity allow it. The parent SHALL use previous delivery by that borrower as evidence in a later placement at the same club.

#### Scenario: Regular football at a suitable level

- **WHEN** comparable prospects spend a spell training, and one also plays sustained competitive minutes in his agreed position against suitably challenging opposition
- **THEN** his playing experience contributes to development and his parent's assessment, with the size of any improvement governed by the existing development model

#### Scenario: An unsettled player and an unused player need different interventions

- **WHEN** one loanee gets his agreed minutes but struggles with the language and a second has settled but is repeatedly omitted while eligible
- **THEN** the first can receive language or mentoring support and time to adjust, while the second can seek a minutes review with the borrower and an admissible recall if the shortfall persists

#### Scenario: An injury interrupts the spell

- **WHEN** a player misses the review period through injury or has too few eligible fixtures for a reliable assessment
- **THEN** the parent records the limits of the evidence, can review again when fit and assigns no underuse penalty to the borrower for that period

### Requirement: The owner acts on the loan review and the player's original purpose

At return or an agreed decision date the owner SHALL compare the original intention with current evidence, available first-team minutes, competing recruits, contract runway, the player's wishes and real offers. A prospect bought for resale SHALL be able to earn a first-team place, and one bought as a future starter SHALL be able to leave permanently when that route closes. Another development loan SHALL offer a credible benefit over the completed spell. A failed placement or a completed sale at a loss SHALL be a possible outcome. The career record SHALL distinguish a role offered from minutes actually played, and a forecast or listing from a completed sale and its realised financial result.

#### Scenario: The returnee wins the shirt

- **WHEN** a player originally bought for resale returns ready for a vacant senior role and his coach rates him ahead of an outside target
- **THEN** the club can revise its intention, close or reduce that external search and select the returnee, with integration measured from subsequent first-team minutes

#### Scenario: A future starter is sold after a successful loan

- **WHEN** the original succession opening has closed, a borrower or another club offers a suitable permanent role and a fee the owner accepts, and the player agrees terms
- **THEN** the sale can complete and its return is reported from settled receipts less attributable costs, including retained wages and sell-on payments, even when the result is a loss

#### Scenario: A second loan has to earn its place

- **WHEN** a player remains blocked at home after a season of repeated eligible omissions and two borrowers are available, one offering the same blocked role and the other a supported position with regular football
- **THEN** the owner can pursue the improved placement with the player's consent, and record a different plan or an open decision if that option falls through

### Requirement: Continental football played for a borrower can draw further loan or transfer interest

A borrower following a continental tournament SHALL be able to approach a prospect it first observed there for a suitable loan vacancy. During a spell, continental minutes actually played SHALL inform development reviews and future recruitment under the borrower's name. The parent and player SHALL be able to consider a borrower's continental schedule alongside the player's registration prospects and expected minutes when choosing a destination.

#### Scenario: Another club follows a Europa League loanee

- **WHEN** a teenager starts a Europa League knockout tie for his smaller borrowing club and another club with a loan vacancy watches the tournament
- **THEN** the watching club can enquire about a subsequent loan, and the parent can use those minutes at its return review even if the player has never played a European match for the parent

#### Scenario: Two potential borrowers offer different football

- **WHEN** a tournament participant cannot register the prospect for its remaining European fixtures and another club offers regular domestic starts appropriate to his level
- **THEN** the player and parent can favour the domestic starts, and the first club's participation supplies zero promised European minutes

### Requirement: The borrower can justify a loan recorded as a development signing

For both domestic and foreign loans the borrower SHALL assess candidates against the specific development request it intends to fill. It SHALL weigh that request's preferred ages gradually and require a credible prospect of improvement over the spell, supported by staff evidence and playing opportunity. A candidate who only meets an immediate need SHALL leave the development request open. The signing reason SHALL describe the request that actually justified the approach.

#### Scenario: The club also has a vacancy for senior cover

- **WHEN** the club has development and cover requests for the same position, and a fit 36-year-old offers immediate cover with no credible development case
- **THEN** either loan search can advance him for cover, and neither can use him to fulfill or record a development signing

#### Scenario: A late improver has a place to play

- **WHEN** a candidate has just passed the preferred upper age, repeated observations show improvement and the borrower can offer the role needed to continue it
- **THEN** he remains eligible for the development request at home and across a covered border, subject to the usual loan decisions

#### Scenario: Two equally promising candidates differ in age preference

- **WHEN** two candidates have equal playing opportunity, assessed progress, confidence, cost and availability and only one falls within the request's preferred ages
- **THEN** the borrower gives the in-range player greater weight in the selection for that request

### Requirement: One loan spans the borrower's internal squad changes

The borrower SHALL be able to place a player with any of its eligible squads throughout a manual or negotiated loan. An internal placement SHALL preserve the parent contract, the parties, dates and economic terms of the loan, the agreed playing role and accrued appearance records. Only the owner can offer the player's registration for sale or for a further loan. The borrower and parent SHALL assess promised football against the team and level for which the player actually appeared.

#### Scenario: A development placement during an active loan

- **WHEN** a loanee moves from the borrower's first team to U20 and later joins its first team again
- **THEN** the player has one active loan throughout, with one original loan transaction, no additional fee or market listing for either internal move, and an appearance credited once to the side he represented

#### Scenario: Youth minutes during a senior playing-time commitment

- **WHEN** a loan promises competitive first-team football and the player appears only for the borrower's U20s
- **THEN** his youth appearances count as youth football and the senior commitment remains unfulfilled for the existing loan review

#### Scenario: A loan ends while the player is with a different squad

- **WHEN** the loan expires or is cancelled through an available action while the player is with a youth or reserve side and no permanent acquisition is due that day
- **THEN** the return finds him there, restores him once to his parent club and preserves his record of football played for the borrower

#### Scenario: An acquisition falls due after a squad change

- **WHEN** a player finishes his loan with the borrower's U20s and his owner has agreed a valid permanent sale for that date
- **THEN** the loan closes from the actual squad with its record intact and the player joins the buyer once without a new spell of football at the parent

### Requirement: Loan completion and sporting treatment follow the deal terms

A completed editor loan SHALL use the ordinary loan lifecycle from registration with the borrower through return to the parent. For the same player, terms, football evidence and fixture conditions, the way the deal was initiated SHALL have no effect on squad placement, planned minutes, match eligibility, selection or fee settlement. The clubs SHALL retain the parent ownership, borrower registration, wage share, recall terms and career record produced by ordinary loan completion. A loan with an absent appearance fee SHALL supply zero fee-based playing-time entitlement and zero appearance payments.

#### Scenario: A young striker arrives on a fee-free loan

- **WHEN** an editor lends a 17-year-old striker with no playing-time promise and the borrower has fit, demonstrably stronger strikers to cover the same role
- **THEN** the coach SHALL apply the same squad review and competitive selection as for an otherwise identical standard loan with the same terms
- **AND** the move itself SHALL confer no minimum share of minutes or place on the bench. The striker SHALL remain eligible to earn a place or supply emergency cover under the ordinary rules.

#### Scenario: A fee-free loanee plays a competitive match

- **WHEN** a player on a loan with no appearance fee starts or comes on as a substitute
- **THEN** his playing record SHALL credit the appearance and both clubs SHALL book zero appearance-fee income and expense
- **AND** an ordinary contract carrying a positive appearance fee SHALL still settle its applicable start or substitute amount

#### Scenario: A loan spans squads and borders

- **WHEN** a player from a parent's second team joins another club on a manual loan, changes squads at the borrower and returns on expiry or cancellation
- **THEN** the clubs SHALL record one loan, preserve the identity and statistics of the departing squad, credit appearances to the side represented and close the active registration once
- **AND** the same lifecycle SHALL apply to a domestic and a cross-border move

### Requirement: A loan's term is resolved once against the borrower's calendar

Every loan SHALL have one resolved end date: an explicit agreed end as agreed, a season request against the borrower's league calendar, or a legacy month duration as calendar months from the offer date. The loan contract, completed-transfer record, career record and return SHALL all use that date. A multi-season loan SHALL end on the borrower's successive season closes. No path SHALL compute a different end date for the same loan.

#### Scenario: A two-season loan crosses calendars

- **WHEN** a player is lent for two seasons from a parent whose league closes in December to a borrower whose league closes in May
- **THEN** the loan ends at the borrower's second May close, not at the parent's December turnover
- **AND** the contract, the completed-transfer record and the career record all name that same end date

#### Scenario: A duration-only market loan carries its resolved end into the record

- **WHEN** a buying club agrees a loan with a duration but no explicit end date
- **THEN** the offer accessor resolves the end to that many calendar months from the offer date
- **AND** the completed-transfer record and the loan contract store that resolved date rather than a separately calculated month count

#### Scenario: A loan with no agreed term falls back to the borrower, not the owner

- **WHEN** an accepted deferred loan carries neither an end date nor a duration, and the borrower can be resolved
- **THEN** the loan ends on the borrower's next league season close
- **AND** the owner's calendar is used only when the borrower cannot be resolved

#### Scenario: A loan end is never earlier than its start

- **WHEN** the resolved season close is on or before the loan's start date
- **THEN** the loan is refused rather than registered with an invalid term
- **AND** neither club's roster, finances or history changes

### Requirement: A loan gives the player a personal test at a stated level

The player SHALL compare the gap between the football on offer and the standard he aspires to with the credible opportunity he has at his owner. The owner's standing, the player's own experience, his dream, ambition, purpose and what his coaches have actually told him SHALL influence the challenge he sets. A step down SHALL preserve the existing long-term dream. Neither the badge nor a personal target SHALL award the borrower any extra starts to distribute.

#### Scenario: L01 A prospect from a major club

- **WHEN** an ambitious prospect with a credible route at a high-level parent joins a weaker side for regular football
- **THEN** he starts aiming to demonstrate the standard needed back home and puts more effort into relevant training than a comparable player with no such challenge

#### Scenario: L02 A high bar without entitlement

- **WHEN** that prospect has never played a senior game for the parent and accepts a rotation role
- **THEN** he can expect more from himself without a higher promised share, proven level or a complaint about a regular role he never secured

#### Scenario: L03 An established player restarting

- **WHEN** a former top-flight regular accepts a temporary drop after losing his place
- **THEN** he targets reliable senior performances at the strongest attainable level and places greater weight on recovering his former role than a comparable player content to stay

#### Scenario: L04 A shop window instead of a return

- **WHEN** the owner explicitly says it intends to sell and gives no route back
- **THEN** the player can pursue performances for a permanent employer or higher-level opportunity elsewhere instead of treating a recall as assured

#### Scenario: L05 A temporary cover job

- **WHEN** an experienced keeper joins to cover a known absence and performs the agreed task until the incumbent returns
- **THEN** he can view the spell as successful and seek his next starting role without interpreting the agreed handover as rejection

#### Scenario: L06 A second home

- **WHEN** a player hoping to return is valued by the borrower, thrives in its system and learns that the parent has signed a long-term starter
- **THEN** he can ask the borrower about staying permanently before the spell ends while retaining his longer-term sporting ambition

### Requirement: Parent and borrower can coach the same player without sharing private knowledge

The owner SHALL be able to set a question for the spell, maintain contact and offer a dated assessment. The borrower SHALL control its training and selection. The parent SHALL learn about delivered work through actual reports, contact or visits, and about matches through accessible evidence. A player SHALL be able to report a problem, respond to a proposed intervention and know which party is responsible. Missing reports SHALL carry no adverse training judgement.

#### Scenario: L07 A development brief goes with the player

- **WHEN** a parent coach wants a midfielder to handle pressure in senior possession and the borrower can teach it
- **THEN** the player and borrower can agree how to demonstrate it and the owner sets a realistic date to look again

#### Scenario: L08 A report changes the next discussion

- **WHEN** the borrower sends the parent a dated report of progress in that work but has yet to select him
- **THEN** the parent can recognise application and ask how he will be tested in a match, keeping competitive readiness open

#### Scenario: L09 The parent sees the work firsthand

- **WHEN** a parent coach observes an aspect of performance a broad rating had obscured
- **THEN** specific feedback about the duty can change the next focus and the owner keeps the underlying match as one appearance

#### Scenario: L10 Different instructions

- **WHEN** the borrower wants the midfielder to screen the defence while the parent wants an attacking role
- **THEN** the player can raise the conflict, both sides can agree a compatible test or revisit the placement and the owner cannot command the next team sheet

#### Scenario: L11 A player feels forgotten

- **WHEN** a promised parent check-in passes repeatedly without contact despite opportunities and the borrower continues to support him
- **THEN** confidence in the route back falls independently of trust in the borrower and later substantive feedback can repair it

#### Scenario: L12 A language problem masks effort

- **WHEN** a loanee consistently attends but struggles with instructions and asks for help
- **THEN** the borrower can arrange a suitable partner, the parent can ask about progress and the original difficulty cannot by itself count as unwillingness

#### Scenario: L13 A recall is discussed

- **WHEN** a player is repeatedly overlooked while eligible and a role review fails to change his opportunities
- **THEN** the owner can examine a real opening and recall terms with him, while a blocked recall leads to another intervention or a plan for expiry

#### Scenario: L14 The coach back home leaves

- **WHEN** the player's advocate at the parent is replaced while he is away
- **THEN** the new coach can request updated evidence and reassess the route, while the borrower's promises remain with their actual speakers

### Requirement: A player earns the next level through evidence and opportunity

The player and owner SHALL reassess what a spell demonstrated at the agreed review and when it closes. For the same credible opportunity, sustained application reported to the owner together with reliable, role-relevant senior performance SHALL strengthen the case for a parent audition or a more challenging next loan above either alone. Where training is unknown the owner SHALL still consider match evidence on its merits. The next route SHALL account for actual competition, the position played, open minutes, prior delivery, contract runway, the player's wishes and real offers. A proposed move SHALL require fresh approval through the ordinary market.

#### Scenario: L15 A Serie B season earns an audition

- **WHEN** a prospect has strong practice reports and regularly meets his agreed duty in Serie B and the Serie A parent has room
- **THEN** the parent can bring him into senior preparation ahead of a comparable outside recruit, and subsequent selection decides whether he breaks through

#### Scenario: L16 Ready for more but blocked at home

- **WHEN** the same player is behind an established first choice and a stronger potential borrower can offer meaningful football
- **THEN** the parent and player prefer pursuing the stronger supported placement over repeating an equally supported lower-level spell

#### Scenario: L17 A club name hides a worse route

- **WHEN** the only higher-profile borrower offers a crowded bench while the present borrower can stretch the player in a new role against stronger opponents
- **THEN** the improved current placement can win and a prestige increase alone cannot qualify as progress

#### Scenario: L18 Strong practice with no appearances

- **WHEN** the player puts in excellent reported work but is repeatedly omitted while eligible
- **THEN** he can earn a fresh trial and retain inspiration, the placement records underuse and the owner cannot claim proven senior match readiness

#### Scenario: L19 Spectacular numbers in the wrong job

- **WHEN** a prospective holding midfielder scores regularly as a second striker at a weak level with little evidence of defensive work
- **THEN** the parent can seek a more relevant placement or reconsider his role without assuming he passed the original test

#### Scenario: L20 A difficult season in a relegated team

- **WHEN** a defender repeatedly performs his assigned duty well against strong opposition while his team loses
- **THEN** the owner can progress him ahead of a comparable defender with weak individual evidence on a winning team

#### Scenario: L21 One bright night

- **WHEN** a spectacular cameo follows a long uneven spell
- **THEN** it can earn another viewing while sustained relevant work carries the stronger case for a demanding permanent role

#### Scenario: L22 No fair test

- **WHEN** injury or ineligibility consumes the spell and there is no fair sample of work or matches
- **THEN** the player can restart the agreed challenge when available without a failed attempt attributed to poor performance or neglect

#### Scenario: L23 The loan cycle ends

- **WHEN** a player has repeatedly fulfilled assignments but has no credible parent opening and little contract runway
- **THEN** he can prefer a supported permanent role to another temporary spell and the parent can act on a genuine acceptable bid

#### Scenario: L24 The opening disappears

- **WHEN** an incumbent recovers or a better candidate commits after a promising review but before an audition
- **THEN** the parent explains the changed route and compares the remaining alternatives without recording a promotion or a failed audition that never happened

#### Scenario: L25 Proving it back home

- **WHEN** a player earns the proposed home trial and then receives sustained eligible first-team involvement in the target role
- **THEN** his claim can resolve on that involvement, while a return registration or friendly alone cannot fulfil it

### Requirement: A loan search compares the football staff can assess

A club SHALL define its minimum standard for a position from the role and evidence available to its staff on the decision date. The player's observed fit, the incumbent standard, the parent's alternatives, the squad average and the contribution of pending signings SHALL use comparable football evidence. No loan search, ranking or decision SHALL obtain an advantage by reading hidden current or potential ability. Staff MAY disagree when their knowledge differs.

#### Scenario: An unseen attribute changes

- **WHEN** two otherwise identical players have equal observable evidence and only their hidden ability or potential differs
- **THEN** with the same observers and random inputs their loan eligibility, ranking and terms remain the same for domestic, cross-border and parent-initiated approaches

#### Scenario: A prospect has an incomplete report

- **WHEN** a young player lacks enough evidence for the requested role
- **THEN** the club distinguishes uncertainty from a known shortfall and can seek evidence or defer without assuming an exact rating or guaranteeing an offer

#### Scenario: Evidence arrives in time

- **WHEN** a scout observes the prospect performing in the relevant role before the window closes
- **THEN** the borrower can reconsider the role with the new assessment and the information available at that time

### Requirement: A borrower assesses an actual opportunity

A borrowing club SHALL consider a candidate against the duties, available minutes and term of the job on offer. A broad position count or the request's minimum standard alone SHALL NOT stand in for the actual candidate in that assessment. The loan SHALL remain subject to registration capacity, credible opportunity, finance, prior commitments and consent. The benefit of a development loan SHALL include the player's likely football at home and at the borrower. A player under 18 or assigned to the parent's U18 squad SHALL be eligible for a lower-division loan when those conditions are met.

#### Scenario: A full defensive group lacks a right back

- **WHEN** the team has several centre backs, needs a right back and has a legal registration place and wage room
- **THEN** a suitable right back can reach an offer even if the club has reached its usual headcount for defenders and the minimum on the brief is below the best centre back's rating

#### Scenario: A lower division offers a meaningful role

- **WHEN** a prospect has limited opportunities at the parent, the level and support at a smaller club suit his development and the parties can agree on the terms
- **THEN** a request, parent recommendation or direct approach can produce a registered loan with a credible opportunity to play

#### Scenario: A lower-division club recruits from the U18s

- **WHEN** a 17-year-old in the parent's U18 squad has no first-team opening at home and a lower-division club can offer him regular senior football in his position
- **THEN** with consent, an affordable agreement and a legal place, the borrower can register him in its first team and the parent retains his contract

#### Scenario: The remaining programme cannot support the promised role

- **WHEN** the published schedule leaves the borrower without a match during the proposed spell
- **THEN** the borrower cannot promise a first-team appearance for that term and checks the remaining fixtures again before registration if the schedule changed during talks

#### Scenario: Promised minutes are already spoken for

- **WHEN** an incumbent or an overlapping commitment leaves insufficient football, or a borrower lacks a legal place or affordable terms
- **THEN** the deal may be refused even if the club has made no other loan signings, and a later unrelated opportunity remains available

### Requirement: Both clubs can initiate a placement for a blocked prospect

When staff identify an owned player who needs first-team football elsewhere and the owner is willing to lend him, the club SHALL carry the coach's intended role and required playing time into a targeted search. Staff SHALL use their market knowledge to recommend the player to reachable borrowers with credible opportunities, including for academy graduates and players already listed in an earlier window. A borrower SHALL also be able to initiate the approach independently. Both routes SHALL compare the player with available alternatives and check the same football, timing, financial, registration and consent constraints. The parent's recommendation alone SHALL convey no interest on the borrower's part.

The owner's approved purpose, requested role, minimum share of competitive first-team minutes and authorised wage contribution SHALL survive publication from every squad and a subsequent review of the same search. When a window closes the owner SHALL reassess the player before renewing the search. If the owner still wants the same placement, staff SHALL resume the search using any surviving genuine loan listing, its original date and the outcomes of earlier contacts. A loan badge, a stale market entry or the possibility of a later sale alone SHALL confer no authority to make a new offer.

#### Scenario: An existing academy keeper needs a club

- **WHEN** an owned U20 keeper remains blocked at home, a covered lower-division club needs a first choice, staff evidence supports him at that level and there is room for contact during the borrower's open window
- **THEN** the parent proposes him for that first-team job at the next applicable search, even without an acquisition mandate or previous loan
- **AND** if the borrower prefers him, can support the terms and clears the ordinary gates, it opens a loan negotiation with the owner

#### Scenario: A borrower goes looking first

- **WHEN** a smaller club needs a first-team full-back, has evidence that an unapproached prospect at a larger club fits the vacancy, and a loan is the best affordable admissible option
- **THEN** the borrower can initiate talks without waiting for an invitation and register the player once the clubs and player agree

#### Scenario: An unanswered listing reaches a new vacancy

- **WHEN** a listed player has no suitable destination on the first search and another reachable club later loses its starter
- **THEN** the next applicable review considers the new opening, preserves the original listing age and avoids repeating unchanged refused proposals
- **AND** a broadcast, an invitation and the borrower's own search for the same player and parties produce at most one live negotiation and one reservation

#### Scenario: A club needs more evidence

- **WHEN** a borrower has a plausible opening but insufficient evidence to promise the role
- **THEN** it can seek a relevant scouting observation within its capacity or defer, and a new report can change its answer
- **AND** an unsuitable role, a refusal, an unaffordable agreement or a closed registration route creates no completed placement

#### Scenario: A reserve listing carries the coach's request

- **WHEN** a coach requests a first-choice loan for a blocked U20 keeper, the board agrees to support his wages and the reserve squad publishes a zero-fee loan
- **THEN** the next applicable search uses that keeper's first-choice requirement and approved wage split, offers him to an eligible smaller club and retains one genuine listing at the published fee
- **AND** a repeated listing pass creates no second decision, advertisement or financial commitment

#### Scenario: Another window opens

- **WHEN** a search ends without a deal, the player remains blocked, his club renews its intention and an earlier loan listing is still available
- **THEN** staff resume targeted outreach at the next applicable search even if the club has recreated its candidate record
- **AND** a credible role at home, a withdrawal, a completed departure or a conflicting agreed move ends uncommitted outreach

### Requirement: A development loan for first-team minutes carries a feasible target

For a placement sought to resolve blocked development the parent SHALL specify the first-team opportunity it requires. The borrower SHALL propose a measurable share of eligible competitive first-team minutes for an identified position and term. The parties SHALL agree the share, term and role against the player's realistic opportunities at home, remaining fixtures, incumbent order and overlapping commitments. A goalkeeper seeking regular starts SHALL require a credible first-choice role. The club SHALL recheck the agreed opportunity before registration, budget it once in the coach's plan and preserve it through squad changes. The coach SHALL retain authority over individual selections.

#### Scenario: Two borrowers make different offers

- **WHEN** a parent wants regular starts for its keeper, a prestigious club offers only a deputy role and a suitable lower-division club can make him first choice
- **THEN** only the second offer meets the requirement, subject to the player's agreement and all other transfer conditions
- **AND** that club cannot pledge the same starts to a second arrival

#### Scenario: A vacancy disappears during talks

- **WHEN** another signing takes the promised minutes or the remaining schedule can no longer support the agreement
- **THEN** the parties must agree feasible revised terms or let the deal fall through, releasing any unused reservation without a duplicate charge or registration

#### Scenario: A loan has no promise

- **WHEN** a player is already on an editor or negotiated loan with no playing-time commitment
- **THEN** the review preserves that absence, ordinary selection and any independent welfare review without retroactively assigning a target or claiming a breach

### Requirement: The owner acts on delivery against the signed share

For a loan with an agreed first-team minutes share the owner SHALL compare competitive first-team minutes delivered with that share of eligible first-team opportunities over the spell. Reviews SHALL distinguish agreement delivery from performance quality and from any separate appearance minimum. After sufficient eligible evidence, a shortfall SHALL trigger a discussion of playing time and a further review. Continued shortfall SHALL trigger a decision on intervention or recall, subject to the contract, applicable dates, the player's wishes and a credible alternative. The owner SHALL retain the result for its next placement decision.

For either club to end a loan for underuse, the clubs SHALL have discussed the problem after at least six eligible competitive first-team fixtures and reviewed it after at least three further eligible fixtures in the same spell. A missed conversation or a repeated review of the same games SHALL NOT count. For a signed share the player SHALL have received less than half the minutes due both over the spell and since the discussion. A smaller deficit can lead to further support or review. Where no share was agreed, sustained exclusion can prompt a welfare discussion. Only complete exclusion from eligible first-team football over both periods can support an early return on that evidence alone, and no promise SHALL be inferred.

The player SHALL want to come back. The owner SHALL identify a position in which the player can be used in a competitive first-team fixture before the scheduled end, with a credible share of at least one quarter of available minutes that improves on both his use to date and his realistic remaining opportunity at the borrower. A speculative onward move, a reserve place or an intention to list him again SHALL NOT qualify. A parent acting on its own SHALL also hold a valid recall right. Otherwise the clubs SHALL keep the spell active and agree a further review or a plan for expiry.

#### Scenario: Minutes fall short despite regular substitute appearances

- **WHEN** the parties agreed 60 percent of first-team minutes, the settled player has played 300 minutes across ten eligible 90-minute fixtures and has met a separate minimum appearance count
- **THEN** the review records 540 minutes due and a 240-minute shortfall and the parent raises it with the borrower
- **AND** a later review at which the agreed share has been met clears the shortfall without a recall on that ground

#### Scenario: The borrower uses its youth team instead

- **WHEN** an eligible player appears only in the borrower's youth matches while the first team plays competitive fixtures
- **THEN** the youth minutes inform development and scouting but contribute zero toward the first-team target, even across a season change
- **AND** injury, suspension, genuine ineligibility and dates without a first-team fixture add no opportunity

#### Scenario: The problem persists after a discussion

- **WHEN** the borrower still falls short after a discussion following six eligible fixtures and three further eligible omissions, the parent can offer a better first-team role with meaningful minutes, the player wants to return and the recall is permitted
- **THEN** the parent can recall him once through the normal return process, preserving his football record and reassessing the home role
- **AND** if a recall is unavailable, the clubs retain the spell and a dated follow-up or plan for expiry without promising a conflicting placement

#### Scenario: An initial concern gives the borrower time to respond

- **WHEN** a player misses the first six eligible first-team games, the clubs discuss his role and two more eligible games pass alongside three youth fixtures and a suspension
- **THEN** the question remains open and neither club can end the loan for underuse yet
- **AND** repeated checks on consecutive days add no opportunities

#### Scenario: A small deficit calls for discussion

- **WHEN** a player has received 539 of 540 promised minutes and the club remains one minute short over the next three eligible fixtures
- **THEN** the clubs can discuss the shortfall but cannot end the loan on those figures
- **AND** receipt of exactly half the promised minutes in either period also precludes an early return for underuse

#### Scenario: The borrower responds

- **WHEN** a player completes 90 minutes in each of the three eligible matches after a minutes discussion but his cumulative minutes remain below his agreed share
- **THEN** the improved role prevents an early return for that shortfall and a later relapse requires a fresh discussion

#### Scenario: The parent can offer little more

- **WHEN** the player wants to leave after a failed review but the parent can offer only 15 percent of minutes, or its offer of 30 percent trails the borrower's credible 40 percent
- **THEN** both parties continue the loan and retain the review outcome

#### Scenario: No promised share

- **WHEN** a player has no signed minutes share, has been fit and completely unused for six eligible games and three more after a discussion, and the clubs and player agree a suitable first-team job at home
- **THEN** the borrower can propose an early return for sustained exclusion without recording a broken promise
- **AND** the same matches with no reliable eligibility record cannot support that decision

### Requirement: Unanswered recommendations reach new borrowers

At each due review without live talks, staff SHALL use their available contacts to reach additional suitable borrowers before repeating unchanged unsuccessful proposals. They SHALL consider lower divisions within the player's reach, identify a real first-team job in his position, and compare the football on offer with his options at home. They SHALL reconsider changed openings, evidence or terms on the existing review cadence and respect outstanding refusals. Each borrower SHALL make its own assessment. A lack of viable borrowers SHALL leave the player available for eligible football at home with a dated review.

For a stalled player abroad, staff SHALL prioritise reachable jobs in his home country when its football is strong enough for his development and a return suits him. For a player comfortable in his current country, or where home opportunities yield no interest, staff SHALL search the owner's league, equivalent groups and then lower domestic divisions in order before other reachable markets. Every opening remains subject to the same sporting and registration checks.

#### Scenario: A return home could restart development

- **WHEN** an unsettled foreign prospect has stalled and both his well-established home competition and the owner's league offer credible first-team vacancies
- **THEN** staff approach a suitable club back home first and stop if talks open
- **AND** if the home clubs decline or cannot take him, staff use remaining contacts on viable domestic openings

#### Scenario: Staying in the country suits him

- **WHEN** he is settled locally or his home league is too weak or outside the club's reach
- **THEN** staff look in the parent's first-team league and work down the domestic pyramid through divisions with a real role for him
- **AND** a player in a youth squad is assessed against senior divisions, including parallel regional groups at the same level

#### Scenario: The fourth club has a starting job

- **WHEN** three initially preferred clubs are unable to take a keeper because of a standing refusal, a covered starting job and an unavailable registration period, and a fourth reachable club can start him immediately
- **THEN** the fourth club receives the proposal in the same review if contact capacity is available

#### Scenario: An unanswered round uses all available contacts

- **WHEN** three genuine proposals use the review's capacity without opening talks and a fourth suitable borrower remains available
- **THEN** the next due review reaches the fourth club before returning to the same three on unchanged facts

#### Scenario: Two keepers need the same opening

- **WHEN** two owned keepers need regular starts and only one suitable first-choice role is available
- **THEN** the borrower can commit that role once and the other keeper's search continues for a different opening
- **AND** a later vacancy in a covered foreign market can lead to contact through the same review process

#### Scenario: A future sale depends on playing time

- **WHEN** a player earmarked for resale has an approved loan for playing time and a smaller club can meet his sporting and financial terms
- **THEN** staff pursue that opportunity even without a current buyer, public sale listing or purchase option
- **AND** actual appearances can inform later scouting and sale decisions under the existing rights, with no automatic sale, price increase or purchase obligation

### Requirement: A borrower values a funded offer for first-team starts

A parent seeking development or resale through competitive football SHALL quote the appearance payments the borrower could earn before the borrower decides. After an unsuccessful round of outreach the parent SHALL be able to improve the offer with an affordable, capped extra amount per competitive first-team start. The borrower SHALL weigh expected receipts once against the cost of the loan and feasible alternatives, using the role and fixtures it can actually offer. Raising a funded bonus SHALL increase the chance of a positive response in a close, otherwise viable decision. The club SHALL remain free to decline.

Expected receipts SHALL supply no cash, fee or wage headroom, sporting evidence, extra promised minutes or player consent. A richer offer SHALL preserve the existing requirements for parent release, eligibility, first-choice goalkeeper status where required, financial capacity, contract duration, timing, registration and agreement.

#### Scenario: A smaller club changes its decision

- **WHEN** a smaller club with a genuine starting vacancy can afford two comparable alternatives and the expected extra payment makes a previously second-ranked development loan the better deal
- **THEN** the borrower can choose that player and open talks on the improved terms
- **AND** across matched close decisions with the same football and random inputs more borrowers take up the improved offer than the ordinary offer

#### Scenario: The money cannot create an opportunity

- **WHEN** a keeper requires regular starts but only a deputy job is on offer, there are no eligible fixtures, the borrower cannot cover the required wage share or the player refuses
- **THEN** even the highest supported payment cannot complete the loan on those facts

#### Scenario: The parent can fund only one incentive

- **WHEN** two placements compete for the same remaining funds and the first offer commits them
- **THEN** the second cannot promise the same money and can proceed on affordable terms only
- **AND** failure of the first deal releases its unused commitment once without booking income for the borrower

### Requirement: Only delivered first-team starts earn the extra payment

The agreed extra amount per start and maximum total SHALL follow the offer through negotiation, registration and settlement at home and abroad. Only an actual competitive start for the borrowing club's first team during the spell SHALL earn the extra payment, once per fixture up to the agreed total. Ordinary appearance fees and their substitute rate SHALL keep their existing meaning. The extra payment SHALL confer no additional selection entitlement. Existing spells, fee waivers and deals without the new incentive SHALL keep their original terms.

#### Scenario: A start and a substitute appearance

- **WHEN** the ordinary fee is 1,000, the extra amount is 300 per first-team start with 600 available, and the player starts once and enters once as a substitute in two eligible matches
- **THEN** the parent pays and the borrower receives 1,300 and 400 respectively, leaving 300 of the extra amount available
- **AND** an unused bench place, a friendly, a reserve or youth start and an international appearance earn zero extra payment

#### Scenario: A foreign spell ends

- **WHEN** a cross-border borrower gives a player three eligible starts with an extra 300 per start and a maximum total of 600
- **THEN** each club records its side of exactly 600 in extra payments even if a result is processed twice
- **AND** recall or expiry releases any unearned balance without paying it or changing the ordinary appearance terms

### Requirement: An approved search for football follows the player's needs

When the owner authorises a search for playing time, it SHALL be available to any eligible player with a real need for the proposed role. The player's age, reputation, squad designation and ability band SHALL NOT by themselves determine access to targeted outreach. The player and owner SHALL retain their separate choices. An owner SHALL consider the proposed benefit, contract control and cover it actually needs before authorising a loan. The search SHALL respect the player's preferred level, the senior competition ladder, reachable foreign markets and actual opportunities.

#### Scenario: Two players at different career stages

- **WHEN** a teenage academy graduate and an experienced senior player returning to competition each have an approved placement request, no home opening and a reachable club with a suitable role
- **THEN** staff can recommend each player for his own role even if the senior player has no projected growth and the academy player has no public rating
- **AND** the same process can find a peer, a stronger side or a lower division depending on where the player can actually contribute

#### Scenario: An important player is needed at home

- **WHEN** an owner needs a player for a continuing first-team job and has a credible plan for him
- **THEN** his wish for more starts receives a review but does not bypass the owner's right to retain him

### Requirement: A borrower acts on new evidence for a real opening

For a player seeking regular football with the owner's approval, a borrower SHALL compare its own assessment for the actual duty with its incumbents, commitments and affordable alternatives. A supported provisional assessment SHALL permit a loan for immediate help when the role and level are credible, including where the player lacks a public rating, senior appearances or evidence of high future growth. The owner's development aim SHALL NOT require the borrower to justify a development signing.

New relevant evidence SHALL prompt a decision by that borrower at the next eligible review while its opening remains available. The borrower SHALL be able to follow up without waiting for the owner to approach every other club. Unchanged invitations SHALL respect the contact limit and existing refusals. The new evidence SHALL remain private to the observing club. The same role assessment and agreed costs SHALL inform the initial comparison, terms and recheck of the opportunity before registration.

#### Scenario: The smaller club makes the first approach

- **WHEN** a club with a senior vacancy has credible evidence for an unlisted substitute at another club, can offer him regular starts and cannot carry the normal wage contribution
- **THEN** it can propose a fee-free loan with the owner continuing to pay his salary without a prior invitation
- **AND** the owner can agree for the football, require a contribution for financial reasons or retain necessary cover, and the player can refuse
- **AND** any agreed zero contribution survives the budget checks and registration while the player's full salary remains payable and selection stays with the coach

#### Scenario: A Serie C club can start a keeper

- **WHEN** a listed U20 keeper has no recorded games, a Serie C club's own observation supports him as first choice, the job meets the requested minutes, the club prefers him on affordable terms and the ordinary checks pass
- **THEN** the club opens talks on its next eligible review despite the absence of a public rating
- **AND** if the parties agree and the opening remains available, he registers once and competes for starts under normal selection

#### Scenario: A covered foreign vacancy fits an outfielder

- **WHEN** a Russian Second Division club can scout and register a reserve full-back, both sides know the route, his own plans allow the level and the club's assessment supports the job at the offered wage share
- **THEN** it can pursue the loan even when it would decline a permanent purchase
- **AND** a club outside reach or unable to register him cannot use the invitation to bypass those restrictions

#### Scenario: A first-choice place is already taken

- **WHEN** an incumbent or another commitment leaves only backup minutes for a goalkeeper seeking regular starts
- **THEN** the club cannot make the requested promise even with favourable evidence and free terms
- **AND** if the opening disappears during talks the club must secure acceptable revised terms or let the deal fall through

#### Scenario: Better evidence is still insufficient

- **WHEN** the visitor finds the role too demanding or a cheaper suitable alternative wins
- **THEN** that club can decline and the owner can continue searching elsewhere without resetting the search or repeating an unchanged refusal

#### Scenario: Only the hidden rating changes

- **WHEN** a player's stored current ability changes from 109 to 110 with observations, circumstances, terms, decision makers and random inputs held fixed
- **THEN** the player's objective, contacts, assessments, offers, loan decisions and renewal decisions stay the same

### Requirement: Each spell leads to a decision the parties can pursue

At the end of a spell or a permitted earlier review the owner SHALL compare the player's current wishes, competitive work in the agreed role, previous delivery, probable home involvement, remaining contract and credible outside jobs. A further approved search SHALL carry forward what needs to improve. A player still blocked after a useful loan SHALL be able to pursue a permanent job with his borrower or a different club. When the owner agrees to sell, the club SHALL act through the appropriate permanent market and stop incompatible loan work. Each move requires its own agreement and registration.

#### Scenario: Two loans lead to a permanent job

- **WHEN** a player earns regular starts in a lower division, a second spell offers a more demanding viable role, he fulfils that role and a smaller club offers a permanent place while he remains blocked at home
- **THEN** the parties can complete both spells in turn and, on agreement to the sale and personal terms, register him permanently once at the permitted date
- **AND** the record preserves the minutes and clubs for each spell and closes the old search even if the player has aged out of youth football

#### Scenario: The borrower left him on the bench

- **WHEN** a loanee has been repeatedly left out while eligible and the same club offers the same role without a material improvement
- **THEN** the parties reconsider a different job, a permanent route or a real place at home before another loan and the unused spell confers no proof of poor play

#### Scenario: The search fails again

- **WHEN** a player has no willing suitor or declines all offers
- **THEN** the owner retains the lawful registration and the next decision has a date and a reason, including a decision to revisit sale or expiry
- **AND** the elapsed time alone never mandates a transfer, contract termination or number of loans

### Requirement: A search for playing time survives an unsuccessful market

At each due review the owner SHALL consider a loan from any squad independently of willingness to discuss a sale. The decision SHALL reflect actual opportunities at home, contract control, the player's current choices, previous delivery, club cover and plausible senior roles elsewhere. Staff SHALL be able to start or renew the search without any sale listing, recorded buyer, public scout or acquisition mandate. Each unsuccessful window SHALL lead to a dated reassessment. Continued need and renewed approval SHALL permit another search without an elapsed-time or spell-count limit.

An authorised placement SHALL retain its purpose, role, terms, valid assessments, refusal history and outstanding visits when a sale is discussed or advertised. Staff SHALL continue seeking additional suitable borrowers within their ordinary coverage and capacity. Loss of one club's interest SHALL close only work that no longer has a sporting basis. An actual withdrawal, loss of eligibility or binding incompatible move SHALL stop the affected work. Each borrower SHALL assess the cost and benefit of the loan on its own terms.

#### Scenario: An overseas lead fades

- **WHEN** a foreign U20 keeper's home-country lead closes, he still wants starts, the owner can spare him and a reachable lower domestic division has an affordable first-choice vacancy
- **THEN** the next eligible review with available capacity reaches the new borrower even with zero active watches and no senior games
- **AND** if evidence supports the role and all parties agree, the borrower can register him for a season through its league's season close without a public sale

#### Scenario: A scout has a visit booked

- **WHEN** a smaller club has arranged a private assessment, the owner also receives an unrelated permanent bid or authorises a public sale, and the opening and loan remain available
- **THEN** the visit and the borrower's next decision can proceed at the agreed loan fee and wage share even if it cannot afford to buy
- **AND** the sale adds no observation, extra subsidy, public interest or exemption from a refusal

#### Scenario: Two blocked keepers compete

- **WHEN** two owned reserves seek regular starts, one borrower can support only one first-choice keeper and another can offer only a place on the bench
- **THEN** at most one keeper secures that starting opportunity and staff keep seeking a different suitable role for the other
- **AND** if none exists he remains eligible at home with a reason and a next review, without a forced sale or artificial interest

#### Scenario: A further season is useful

- **WHEN** an outfielder earns regular starts in two successive spells, remains blocked after returning, has enough contract left and wants a third season in a suitable more demanding role
- **THEN** the owner can approve a third loan without first offering him for sale and without a public buyer
- **AND** each spell has its own role, actual minutes and return decision, and a later acceptable purchase can end the sequence

#### Scenario: Repeating a poor loan would waste a season

- **WHEN** a borrower has repeatedly omitted an eligible loanee and proposes the same job again
- **THEN** the owner can decline and seek different football, integrate him at home or consider a private sale
- **AND** neither an unavailable registration period nor an injury is counted as a season of eligible omissions

### Requirement: Plan and monitor deliverable roles

The borrower SHALL check the coach's realistic selection of the player in his proposed position before offering starts. The parent SHALL consider previous delivery and respond to continuing eligible exclusions without breaching recall terms.

#### Scenario: An overoptimistic projection

- **WHEN** a nominal starting vacancy is covered by a better available selection
- **THEN** the parties can discuss a smaller realistic job or decline it

#### Scenario: A loan produces no play

- **WHEN** three, six, nine and twelve eligible games pass without use
- **THEN** the clubs can identify the blockage, discuss it, reassess, and prepare alternatives subject to the existing minimum evidence, consent and registration rules
- **AND** preparation gives no second club rights over a registered loanee

### Requirement: A loan duty remains credible when an initial assessment runs out

The borrower SHALL distinguish the work supported by the initial evidence from the work that depends on a later assessment. Where the proposed use depends on temporary evidence, the club SHALL plan a realistic opportunity to reassess the player before that evidence expires. An unsupported extension of that assessment SHALL NOT justify a longer promise. A signed commitment SHALL remain visible to the club and player even when later evidence changes selection.

#### Scenario: Only brief cover is supported
- **WHEN** the proposed starter can compete during an injury but a full term lacks sufficient credible starts
- **THEN** the borrower can offer supported cover or rotation within the parties' conditions and cannot promise a season as first choice
- **AND** a new duty requires the relevant consents

#### Scenario: An eligible newcomer has no fresh report
- **WHEN** a dated arrival assessment is the only evidence for the agreed role and a permitted observation is available before expiry
- **THEN** the borrower seeks a current assessment using its own staff and actual work
- **AND** a missed observation supplies no grade and leaves the need for review visible

#### Scenario: New evidence changes the order
- **WHEN** new reliable local evidence supports a different choice for the position or the arrival reading expires without replacement
- **THEN** the coach uses current evidence and the existing rules for selection
- **AND** undelivered use remains owed and eligible omissions still reach the ordinary review without granting an automatic start

### Requirement: A club can borrow for distinct first-team duties

A borrower SHALL be able to pursue separate vacancies at the same position, including two goalkeeper loans from one or more eligible owners. It SHALL judge available football over each term with the candidate in the team, using the same evidence, timing, competition eligibility and incumbent order that guide the coach. Each pending or signed claim SHALL consume its role and available minutes once over overlapping dates. A first loan from an owner SHALL NOT itself consume every duty in the position group.

A search for football SHALL require a credible improvement over staying at home and at least one supportable competitive first-team appearance in the proposed term. The club SHALL distinguish its estimate of likely use from the role and share it can commit to. Only available opportunities supported by evidence SHALL justify a commitment. The coach SHALL retain control of selection.

#### Scenario: Two keepers arrive in one window

- **WHEN** a smaller club needs a starter and a deputy, the same parent can lend two keepers, the rules permit both registrations and their assessments, preferences and terms support the respective jobs
- **THEN** it can register both through separate agreements even if the starter's negotiation is still pending when the deputy is assessed
- **AND** one can hold a starting commitment of 70% while the other can agree two credible cup appearances in a 30-match term within the department's declared allocation
- **AND** neither receives a claim on the same starts and a third candidate cannot be offered either occupied job

#### Scenario: The deputy would never play

- **WHEN** a borrower has a fit starter and adequate backup, is out of the cup, has no relevant absence or other opening and could register a third keeper for free
- **THEN** the borrower cannot satisfy a search for games by offering an unallocated bench place or anticipating a hypothetical injury

#### Scenario: A challenger can win a job

- **WHEN** the staff have sufficient current evidence that the incoming keeper would be first choice under the ordinary goalkeeping review and no previous commitment prevents that change
- **THEN** they assess him for the starting job even if the current order already contains three keepers
- **AND** thin evidence or a higher parent reputation alone cannot displace a credible incumbent

#### Scenario: A shorter job can be useful

- **WHEN** a winger can rotate while another player is recovering, the owner and player accept the shorter period and the remaining eligible fixtures support the agreed use above his home opportunity
- **THEN** that job can be agreed even when a season-long regular role is unavailable
- **AND** the incumbent's return and other promises constrain both the dates and the football on offer

### Requirement: A parent can offer a loan at no cost to the borrower

For an approved search for first-team football, the owner SHALL consider retaining the whole contractual salary and waiving the loan fee at the initial decision and when ordinary terms prevent a useful placement. Where it can and wishes to fund the supported role, its concession SHALL reach the borrower before fee or wage screening removes the opportunity. The borrower SHALL be able to request this support. The owner SHALL consider actual opportunity, contract control, prior delivery, required savings and board authority. An expressly accepted deputy, rotation or temporary cover job SHALL qualify for consideration on its own merits.

An authorised free deal SHALL charge the borrower zero loan fee, zero wages and zero compulsory extras. It SHALL carry no compulsory purchase. The parent SHALL remain responsible for the full salary exactly once. Explicit zero and an unspecified amount SHALL remain distinct through publication, renewal, scouting, comparison, agreement, financial checks and settlement. A private concession SHALL affect only the job for which it was authorised. A public loan fee waiver SHALL preserve the listing's identity and leave any sale price independent.

#### Scenario: No transfer funds or wage room

- **WHEN** a club with no transfer or wage headroom has a genuine deputy vacancy, can register the keeper, all parties prefer this job to the alternatives and the parent authorises full support on a salary of 100,000
- **THEN** the borrower can assess, negotiate and register the player for zero cost, the keeper retains 100,000 in pay and the parent carries exactly 100,000 in annual salary
- **AND** the same terms apply through a parent invitation or a borrower's own enquiry in a domestic or covered foreign market

#### Scenario: A paid listing receives a private concession

- **WHEN** a borrower cannot pay the published loan fee and the owner authorises a fully funded offer for the proposed duty
- **THEN** the club can proceed at zero fee and wage contribution while the original public terms, listing date and any separate sale price remain intact
- **AND** a later explicit public waiver stays zero through every publication path even when a default fee could be calculated from the player's value

#### Scenario: The board requires savings

- **WHEN** the board permits payment of at most 30% of a 100,000 salary and the borrower cannot pay the other 70,000
- **THEN** the parties cannot complete that loan at zero cost under that authority
- **AND** full funding cannot override insufficient contract control, a closed window, registration limits, a binding move, a refusal or a repeat of an unchanged failed placement

### Requirement: A search changes course after an unsuccessful review

At each due review without a satisfactory agreement, staff SHALL use the player's current choices and the grounds for earlier outcomes to select the next feasible action. They SHALL pursue additional reachable duties within their coverage and capacity, reconsider previously unsuitable terms when the cause changes and carry unresolved work to the next review. One refusal SHALL NOT prevent progress with a different borrower. Ordinary selection and consideration of independent permanent offers SHALL continue until commitments conflict.

#### Scenario: No response to a starter search

- **WHEN** no reachable first-choice job remains, an idle keeper agrees to consider a specific lower division or deputy role and a covered club there offers an affordable opening
- **THEN** the next eligible review with capacity reaches the new opportunity even if there are no active watches
- **AND** an earlier unchanged refusal remains effective for its own proposal and the preferred role remains recorded

#### Scenario: Another window closes without a move

- **WHEN** a renewed search fails despite the approved alternatives and the player still has no senior route
- **THEN** the player and owner review the cause, any improved home role and realistic permanent options, retain a next action with a date and revisit the search when viable
- **AND** repeated failure alone creates no forced sale, contract termination or invented interest

### Requirement: A temporary hold preserves progress towards the next viable opening

During a genuine trial or cover obligation the owner SHALL preserve still-valid internal preparation, refusals and review dates while respecting any restriction on approaches. When the obligation ends, staff SHALL reassess authority and resume permitted work from the known position before the next viable opportunity passes where capacity allows. For an eligible search with no substantive contact, each due review SHALL consider changed circumstances and untried suitable borrowers within staff capacity, or identify the remaining obstruction and next decision. A staff review SHALL NOT imply consent to a loan, sale or public listing.

#### Scenario: The trial ends in the same window
- **WHEN** the player remains unused, is willing to discuss a loan and a known smaller club still needs his position
- **THEN** the owner checks current authority and can act on the known opening while the window permits
- **AND** a valid assessment need not be repeated solely because the trial interrupted outreach

#### Scenario: One player repeatedly consumes the review
- **WHEN** two eligible players share limited staff capacity and repeated unchanged checks on the first have reached no borrower while an untried suitable opening exists for the second
- **THEN** staff can reach the second player within the ordinary review budget and preserve a dated next action for the first
- **AND** no repeated screen counts as a new contact

#### Scenario: An earlier refusal remains current
- **WHEN** the player ruled out a particular duty and the only new event is the expiry of a home trial
- **THEN** the refusal remains effective for the unchanged duty and staff can consider a different permitted job

#### Scenario: A search has no route
- **WHEN** no legal, reachable and affordable opening exists or the owner still needs cover
- **THEN** staff retain a reason and a dated review without inventing interest or relisting the player for sale

#### Scenario: A different owner signs the player
- **WHEN** the player joins another club permanently while an interrupted search is waiting
- **THEN** the old owner cannot resume the search and private reports stay with the observing club
- **AND** the move earns no playing credit by itself

### Requirement: A secure return makes a temporary step down easier

For a player in need of games, a loan that adds credible football while preserving full pay, an enforceable return and remaining employment SHALL reduce the cost of stepping down and leaving his parent temporarily. With equal useful football and other considerations neutral, the player SHALL be more willing to take that loan than to make the same drop permanently. Greater eligible time lost SHALL make that flexibility more valuable until it reaches its limit. The player's communicated permission SHALL apply to the specified temporary conditions only. The club's financial contribution SHALL NOT change his pay or stand in for consent.

#### Scenario: A full salary and a job to return to
- **WHEN** a player wants games, has no home role and is offered the same lower-division starts through a protected loan or an otherwise equivalent permanent departure
- **THEN** he can accept the temporary step while declining the permanent commitment
- **AND** moving salary cost between the clubs leaves his decision unchanged

#### Scenario: A purchase clause changes the risk
- **WHEN** an optional future purchase leaves the player free to return while another proposal obliges him to stay permanently or leaves no employment after the spell
- **THEN** the first can retain the temporary advantage while the second receives no presumption of a secure return
- **AND** a binding commitment requires the relevant permanent terms and agreement

#### Scenario: A brief chance in the final window
- **WHEN** a player has few seasons left and an authorised short loan offers games before his next realistic opening
- **THEN** the shorter spell can be preferable to another idle window
- **AND** a term without useful fixtures, an unacceptable destination or an expired permission gains no exemption

### Requirement: Loan approval for a recent signing survives a change of squad

The owner SHALL resolve protection of a recent signing and authority for a development loan together before publishing or renewing the offer. Where an authorised placement remains consistent with the acquisition plan, a change of squad, listing wording or reason for seeking games SHALL preserve that authority for domestic and foreign approaches through registration. A new review of a blocked signing SHALL be able to authorise a placement on the evidence, subject to the player's choice, existing promises, contract, position coverage and board limits.

#### Scenario: A new goalkeeper moves to an inactive U20 team

- **WHEN** the owner has authorised an immediate development loan, the keeper moves from the first team to the U20s and staff renew his search for playing time in the same window
- **THEN** an otherwise suitable borrower can investigate, negotiate and register him in that window on the approved terms
- **AND** the new description of his need for games neither removes that permission nor creates a duplicate listing

#### Scenario: The owner cannot release a recent signing

- **WHEN** a promised senior job, necessary cover or another binding obligation prevents a loan
- **THEN** staff withhold or suspend the incompatible offer, record the actual restriction and revisit it when it ends
- **AND** a loan badge, a zero asking price or a generic recommendation cannot override that restriction

#### Scenario: Approval changes while clubs are talking

- **WHEN** a genuine restriction arises after a proposal or a permanent move changes the owner
- **THEN** affected clubs recheck the authority before relying on it, release invalid commitments once and preserve any independent sale terms
- **AND** new permission requires a decision by the current owner

### Requirement: Agreed loans register automatically throughout the year

The parties SHALL be able to agree loans throughout the year. On the agreed start date or, if later, once all mandatory clearances are effective, the borrower SHALL record the valid spell exactly once. A closed transfer window, a squad submission date, a full list or a foreign-player quota SHALL NOT by itself block the agreement or its recording on the club roster. Each competition's separate registration and match rules SHALL determine when the player may appear. Only fixtures the player could lawfully play SHALL support projections of starts and minutes, opportunity tracking or assessment of promises.

#### Scenario: An offer reaches the player after the search closes

- **WHEN** a borrower files an authorised bid on the last day of the search and personal terms and the medical finish after that date
- **THEN** the same job can proceed immediately while the agreed spell is still valid
- **AND** the expired search cannot authorise a fresh bid or a different duty

#### Scenario: A full list after a continental submission
- **WHEN** a foreign player joins on loan after the borrower has filled both its senior list and its foreign quota in a continental competition
- **THEN** the borrower records the spell and can use him in competitions where he is eligible
- **AND** he has no automatic continental place and those unavailable matches cannot support a promise of playing time

#### Scenario: No transfer window is open
- **WHEN** the owner authorises a development loan or a borrower has a scout appointment between windows
- **THEN** staff can publish the loan and complete the visit on schedule
- **AND** a valid agreement takes effect once on the approved terms even if the league does not admit him until a later submission

### Requirement: Approved searches can reach a new foreign market through borrower demand

For each approved search the owner SHALL consider credible, permitted enquiries about specific duties outside its established destination network. The owner SHALL retain its existing priority for a suitable return home and domestic divisions. After an unsuccessful round it SHALL use remaining or next available capacity for untried suitable openings, including foreign ones, before repeating failed comparisons on unchanged facts. A legitimate enquiry SHALL establish contact with that borrower for that job only. It SHALL confer no general access to a country's private recruitment plans.

#### Scenario: A domestic search has run out of useful openings

- **WHEN** a loan-listed winger has no suitable home-country or domestic job, clubs in two other European leagues seek his duty independently and one can offer the agreed minutes
- **THEN** the viable club can agree a loan without any previous player exchange between the countries or a prior owner scouting file there
- **AND** identical domestic rejections do not consume the next review ahead of that enquiry

#### Scenario: A new foreign opening competes with an earlier refusal

- **WHEN** one foreign club has an unchanged refusal, a second loses its incumbent and the owner cannot deal with a third under the existing route policy
- **THEN** staff consider the second club's new opportunity while preserving the refusal and excluding the closed route
- **AND** when all routes fail the club records the next review, keeps the player available for eligible home fixtures and invents no interest

### Requirement: A borrower compares the job and the terms it could actually accept

Before declining an approved placement for inadequate playing time or cost, the borrower SHALL distinguish a missing assessment from a supported rejection and compare each mutually acceptable duty over its own dates and fixtures. It SHALL compare the player with incumbents, commitments and affordable alternatives for that duty. When an ordinary offer fails on cost, the parties SHALL evaluate any authorised concession on the same job before excluding it. The resulting role and costs SHALL remain consistent through the parties' decisions and registration, subject to revalidation when circumstances change.

#### Scenario: A free goalkeeper loan is useful

- **WHEN** the player and owner accept a deputy role, actual cup fixtures can offer him more football than at home, evidence supports that allocation and the owner funds the full wage and waives all fees
- **THEN** a borrower with no transfer or wage headroom can choose him, agree that duty and register him without a compulsory payment or purchase
- **AND** the owner pays the salary once and the coach still selects the side

#### Scenario: A free listing still costs money

- **WHEN** the public loan fee is zero but the borrower must cover a wage share or match charge and no further concession is authorised
- **THEN** the borrower compares the actual cost and can decline it, and the offer is recorded separately from fully funded terms

#### Scenario: An alternative duty gives a better opportunity

- **WHEN** a full-season starting job is unavailable but a willing player can cover an absence or rotate in an eligible position on dates supported by the coach
- **THEN** the club can offer the agreed alternative on those dates and count each available start once
- **AND** an overlapping promise, unsupported future injury or place only on the bench supplies no available minutes

#### Scenario: A loan results in too little football

- **WHEN** a player registers but the borrower repeatedly omits him while eligible
- **THEN** the clubs compare actual first-team starts and minutes with the agreed duty and act under the existing spell review and return rules
- **AND** a successful registration alone cannot satisfy the original request for games

### Requirement: A loan requires parent contract coverage by consent

Before completing any loan or extending the spell, the parent SHALL hold an effective agreement covering the full proposed spell. A loan SHALL NOT create, extend or replace the player's parent contract. Where the proposed end exceeds that contract the parties SHALL agree a shorter spell, establish valid coverage through a separate renewal or valid exercise of an existing option, or decline the loan. The system SHALL recheck coverage at settlement.

#### Scenario: Coverage beyond a June return
- **WHEN** the loan ends in June and the player's parent agreement expires in December
- **THEN** the loan can complete with the December expiry unchanged and no additional year added

#### Scenario: A renewal was discussed but declined
- **WHEN** a loan would run through June, the parent agreement expires in March and the player declines renewal with no applicable option
- **THEN** the June loan cannot complete and the March expiry remains intact
- **AND** a shorter valid spell needs the consent of all three parties

#### Scenario: The player renews separately
- **WHEN** the parties have signed a valid renewal through next December before the June loan is settled
- **THEN** the loan can proceed on that coverage and returning early does not alter the renewal
