# core/transfers/deal Specification

## Purpose
Prices and sequences one transaction once a move is plausible: what a bidding war does to the fee, what the deadline does to a buyer's willingness, and the fixed phases a permanent negotiation walks through before it closes.

## Requirements

### Requirement: Competing bidders raise the price and the seller's willingness to engage
The system SHALL require any bid for a player under multi-club interest to exceed the current highest rival offer by a minimum raise before it counts as a real improvement, and SHALL increase the seller's willingness to negotiate as the number of rival bidders grows, with diminishing returns. Only comparable bids for the same type of move and delivery SHALL compete on price. The minimum raise determines whether a bid improves the price. It SHALL NOT prevent acceptance of another qualifying fee for a player who has gained value on loan.

#### Scenario: Minimum raise enforced against a rival's offer
- **WHEN** a club bids on a player who already has a comparable live rival offer
- **THEN** the new bid must exceed the rival offer by at least 4% to be treated as a genuine raise

#### Scenario: Seller willingness saturates with rival count
- **WHEN** a fourth rival club enters bidding for the same player
- **THEN** the seller's willingness-to-engage bonus from bidder count does not increase further, having already saturated at three rivals

### Requirement: Deadline pressure inflates offers only for slots the buyer cannot walk away from
The system SHALL scale a buyer's willingness to pay above asking price during the closing days of a transfer window according to how pressure ramps toward the deadline, and SHALL apply that premium only in proportion to how critical the vacancy is to the buyer.

#### Scenario: Transformative-need slot pays full deadline premium
- **WHEN** a buyer is filling a transformative (top-tier) need on the last day of the transfer window
- **THEN** it may pay up to 20% over asking price purely from deadline pressure

#### Scenario: Cover slot converts to a loan search instead of overpaying
- **WHEN** a buyer is filling a mere squad-cover need during deadline week
- **THEN** no deadline premium is applied and the club instead searches for a loan alternative

### Requirement: Negotiation proceeds through fixed sequential phases with an overall expiry
The system SHALL run a permanent-transfer negotiation through initial approach, club fee negotiation (up to a bounded number of rounds), personal-terms discussion, and medical/finalization, in that order, and SHALL expire the whole negotiation a fixed number of days after it was created if not resolved.

#### Scenario: Negotiation expires unresolved
- **WHEN** a negotiation has neither been accepted nor rejected by 45 days after its creation
- **THEN** its status becomes Expired

#### Scenario: A fee round cap limits haggling
- **WHEN** club fee negotiation reaches its maximum number of rounds without agreement
- **THEN** the negotiation moves toward rejection rather than continuing to haggle indefinitely

### Requirement: Opening wage offer is anchored and does not compound across rounds
The system SHALL fix the buyer's opening wage offer at the value used in the first personal-terms round and SHALL evaluate later wage rounds against that same anchor rather than compounding successive raises against each other.

#### Scenario: Wage anchor prevents compounding
- **WHEN** a negotiation goes through two wage rounds each individually raising the offer by 30%
- **THEN** the second round's raise is measured against the original anchor wage, not against the already-raised figure from the first round

### Requirement: A seller answers knowing how ready it is to replace the player

For a permanent offer the owner SHALL read its current intention for the player. It SHALL assess readiness to replace him on a scale from not at all to fully, using the level of available players behind him in his shirt, attainable targets the desk knows about, and the time left in the seller's window to complete a signing.

For a qualifying bid at or above the increased value of an active loanee, the mandatory fee acceptance rule SHALL take precedence over discretionary pricing, protection, readiness, net return and retention judgements. The club SHALL record the effect on its plans and honour existing rights. The following discretionary rules govern other offers.

The fee the seller seeks in negotiation SHALL rise continuously as readiness falls and as the player's importance to the club rises, for
buyers at home and abroad alike. When readiness is low, the player is a first choice and too few days remain to sign
a replacement, the seller SHALL decline the approach for this window unless the offer stands far above his value, a
release clause is met, the board's live sale demand for this player is met on its terms, or the player himself is forcing the move. A declined approach SHALL be remembered, so that
the buyer can return in the next window and the seller's desk prepares for it.

A candidate SHALL count toward readiness only if he plays the same shirt and stands near the player's level.

The seller SHALL judge its ability to field its formation after the proposed sale. Each available player can fill one simultaneous shirt, including a proven player covering a different primary position. A player already committed elsewhere, an unresolved comparison, or a recruitment target that cannot plausibly join in time SHALL supply no confirmed cover. If an ordinary voluntary sale would leave a required starting role uncovered and there is no workable replacement route, the seller SHALL hold or defer the deal. A documented exceptional offer, forced departure or applicable release clause can still take priority. Home and foreign approaches SHALL use the seller's decision-date coverage and window.

For a voluntary sale the seller SHALL compare the football the player can still give through the planned milestone, including his role in the current campaign and a credible future handover, with the net offer and the cost and timing of replacement. The comparison SHALL distinguish guaranteed cash, deferred or contingent receipts, wages saved, obligations owed and the board's existing fee floor. A planned resale can proceed when the offer and timing serve that purpose. A voluntary listing or sell-list entry invites bids and SHALL confer no exception to this decision.

At the seller's fee decision the club SHALL use its own current facts, including other departures already agreed in any buyer country. It SHALL record the specific basis for agreeing or holding, including any binding clause, named board demand, formal player pressure or exceptional fee it relied on. A seller's willingness to deal SHALL leave personal terms and the ordinary completion checks to their respective parties. A failed deal SHALL free its commitments and SHALL produce neither a departure nor spendable sale proceeds.

#### Scenario: An heir in the building
- **WHEN** a club is offered fair value for a starter whose planned heir is perceived at his level and whose handover is due
- **THEN** it negotiates as a willing seller

#### Scenario: Nobody behind him, three weeks left
- **WHEN** a club with no heir and no names behind a starter is approached with three weeks of the window left
- **THEN** it asks for clearly more than his value

#### Scenario: Deadline day
- **WHEN** the same club is approached on the last day of the window with an offer at his value
- **THEN** it declines for this window

#### Scenario: An offer it cannot refuse
- **WHEN** the offer on the last day is far above his value
- **THEN** the club may accept

#### Scenario: A cheap full-back is not a successor to a centre-back
- **WHEN** the only name the desk holds in the same position group plays a different shirt at a much lower level
- **THEN** the club's readiness to replace the starter is not raised by him

#### Scenario: Both strikers are needed
- **WHEN** a club fields two forwards, the other senior striker already occupies a shirt, another is away on loan, and the remaining prospect has only weak youth evidence
- **THEN** an ordinary bid for a starting striker is held or deferred if no feasible replacement is available, even early in the window

#### Scenario: A versatile starter can cover the sale
- **WHEN** the manager can field distinct, credible players in both forward roles and still fill the other starting shirts after the sale
- **THEN** the seller can negotiate the transfer on ordinary terms

#### Scenario: Simultaneous bids across windows
- **WHEN** another agreed departure removes the prospective replacement during foreign negotiations and the buyer's window outlasts the seller's
- **THEN** the seller revisits its ability to replace the player against its own deadline before committing to the second sale

#### Scenario: The listed captain loses his cover

- **WHEN** the club listed its captain expecting a successor, that successor becomes unavailable before the seller agrees the fee, and an ordinary bid arrives with no other timely replacement
- **THEN** the club holds or declines the bid, records the missing cover and revisits the sale when a credible route returns
- **AND** the outcome applies equally to a domestic and a cross-border bidder

#### Scenario: The fee on the headline is insufficient

- **WHEN** two offers have the same headline amount for a planned sale, but one leaves the seller too little guaranteed money after obligations to fund its only credible replacement in time
- **THEN** the seller can counter or defer that offer and engage with the one that supports its handover

#### Scenario: The owner loses control of the timing

- **WHEN** a buyer meets an applicable release clause for an essential starter whose successor is still a season away
- **THEN** the club honours the clause at the fee stage, records the uncovered role and prepares the search
- **AND** only a completed move opens the actual vacancy and credits the corresponding receipts

#### Scenario: An ordinary bid for a different player during a cash crisis

- **WHEN** the board has named one player and the receipts it needs by a deadline, and a buyer bids for a different important player at an ordinary fee
- **THEN** the club weighs its financial position but cannot use the other player's sale mandate to waive this player's sporting review

#### Scenario: A reduced asking price makes a routine fee look large

- **WHEN** a voluntary listing has been marked down, the player has since become essential, and an offer beats the old ask while remaining close to his current footballing value
- **THEN** the listing discount alone cannot qualify the offer for an exceptional-fee override

#### Scenario: Two clubs would answer the same offer differently

- **WHEN** a trading club has completed the development it bought its winger for, has cover and can realise its net return, while a solvent title contender values an otherwise comparable winger's continued service more highly through its run-in
- **THEN** the trading club can agree the ordinary fee now and the contender can defer on the same financial terms, with a sporting or financial reason recorded for each decision

### Requirement: A buyer that has just banked a fee is asked for more
A selling club SHALL raise its asking price to a buyer in proportion to how large the fees that buyer has received
this window are against the price asked, with diminishing effect, and more so when the buyer is replacing a player
it has just sold. A buyer with no fresh income SHALL be asked the ordinary price. A premium for the buyer's receipts SHALL NOT raise the mandatory acceptance threshold for an appreciating loanee.

#### Scenario: Flush with a record sale
- **WHEN** a club that received 100M last week asks about a 30M player
- **THEN** it is quoted more than a club with no sales would be

#### Scenario: A small sale
- **WHEN** a club that received 2M asks about the same player
- **THEN** it is quoted the ordinary price

### Requirement: The owner can agree a permanent sale during a loan

A borrower without purchase rights or a different club SHALL be able to negotiate with the contracting owner during permitted negotiation periods for delivery after the recorded spell. The ordinary sequence of fee talks, personal terms, medical and final agreement SHALL apply. The offer SHALL state the owner, current borrower, buyer, loan, proposed arrival, costs, promised role, conditions and final permitted registration date. The player's decision SHALL compare his real alternatives at delivery, including the owner's communicated plan, the borrower's treatment, other actual offers and the opportunity to progress. A fee agreement alone SHALL confer no right to the player.

#### Scenario: D01 The borrower bids in January

- **WHEN** a player on a season loan with no option has earned a permanent role, the borrower and owner agree a fee and the player accepts the terms
- **THEN** the parties can sign in January for the end of the spell and the player continues on loan until then

#### Scenario: D02 The opponent becomes the buyer

- **WHEN** a third club has progressed from a watched performance to an admissible offer, the owner accepts and the player agrees
- **THEN** the third club secures a future arrival from the owner while the borrower retains the loan and receives no sale proceeds

#### Scenario: D03 Two genuine suitors

- **WHEN** the borrower bids and a rival offers better terms while both negotiations are still open
- **THEN** the owner applies ordinary competition rules and the player can prefer the better supported role even if the other club offers more money

#### Scenario: D04 A chance back at the parent

- **WHEN** a player has received a credible senior audition at his parent and the buying club offers less than he needs
- **THEN** he can reject personal terms despite the accepted fee, retaining the existing loan and his opportunity at home

#### Scenario: D05 The team that let him down

- **WHEN** a borrower repeatedly missed the starts it promised and now promises the same role permanently
- **THEN** that delivery record weakens the renewed pitch once, and a credible rival can win despite the familiarity of the borrower

#### Scenario: D06 An owner needs him back

- **WHEN** the borrower wants to keep a player whose performances have made him the parent's best attainable successor
- **THEN** the parent can refuse or raise its price on that succession evidence even when the borrower relies on him

#### Scenario: D07 A window passes

- **WHEN** a signed agreement awaits summer delivery for longer than the ordinary negotiation expiry period
- **THEN** the agreement remains active until its separate settlement deadline, while unfinished negotiations still expire normally

#### Scenario: D08 A better price after signature

- **WHEN** the player excels after all parties sign and another club offers a higher fee
- **THEN** the executed agreement retains its price and priority, with no second sale, unapproved replacement of terms or repeated personal decision

### Requirement: Purchase rights and competing commitments are resolved once

A binding purchase obligation SHALL preclude a competing agreement. An unexercised option SHALL retain its original decision and priority. A competing deal under an option SHALL be explicitly conditional on its lapse and require the informed consent of its parties. A borrower holding an option SHALL use that right on its agreed terms. One player SHALL have at most one separately accepted future acquisition. Pending obligations and acquisition commitments SHALL consume the applicable future budget, payroll, registration room and role once. Only completion SHALL produce settlement and a completed move.

#### Scenario: D09 A prior obligation

- **WHEN** a buyer wants a player already bound to join the borrower at expiry
- **THEN** it cannot secure an alternative sale regardless of bid size

#### Scenario: D10 The borrower holds an option

- **WHEN** a third party and owner agree a fee and the player accepts subject to the borrower's existing option
- **THEN** the alternative remains conditional, the borrower retains its decision and the same player cannot be committed elsewhere

#### Scenario: D11 A conditional deal is displaced

- **WHEN** the board approves an option and the player takes it under its original terms
- **THEN** the alternative is closed with that reason and the third club recovers all reserved capacity without a purchase

#### Scenario: D12 Two offers finish together

- **WHEN** two admissible deals for the same player finish in different country passes on the same date
- **THEN** one winner follows the player's accepted preference and the ordinary bidding rules with stable resolution of ties, and losing cases release their commitments

#### Scenario: D13 One future place

- **WHEN** two deals would use the same last funded role or registration place at the same time
- **THEN** only the supportable commitment is secured and the other club search remains unresolved

#### Scenario: D14 A purchaser already pays part of the wage

- **WHEN** a borrower signs the player permanently for the next period
- **THEN** the current wage split stays in effect through the loan and the permanent wage counts once from registration

#### Scenario: D15 A sale is agreed but the money has not arrived

- **WHEN** the seller tries to spend expected receipts or the buyer pursues another player with money already committed
- **THEN** the seller has no realised proceeds and the buyer can use only its uncommitted funds

#### Scenario: D16 A competing pre-contract

- **WHEN** a binding future move already accounts for the player when another deal, renewal or repeat loan would conflict
- **THEN** the conflicting action cannot silently supersede it and the reason is attributable

#### Scenario: D17 A manager leaves after signature

- **WHEN** a buyer changes coach before the player arrives
- **THEN** agreed club terms survive and personal authorship stays with the original coach, with no extra chance to renegotiate a signed deal unilaterally

### Requirement: A loan refusal survives a change in approach route

A substantive refusal SHALL be remembered for the player, parent and borrower across the recruitment routes that could reopen the same proposal. An unchanged bid SHALL respect the existing reconsideration period. A material change relevant to the refusal MAY justify a new approach. A club's refusal SHALL NOT block another borrower or another player.

#### Scenario: A refused approach is offered back by the parent

- **WHEN** a parent declines to lend an important player and the same parties would reopen unchanged talks through a different route on the next day
- **THEN** the parties retain the refusal and the club remains free to consider other viable candidates

#### Scenario: The reason for refusal goes away

- **WHEN** the parent recruits cover, a real vacancy opens or a revised wage contribution resolves the stated objection
- **THEN** the parties may reconsider the relevant refusal, subject to all remaining conditions

### Requirement: Agreed football and terms survive consistent checks

Each decision SHALL assess the proposed loan as a temporary move with its term, proposed role, wage share and actual rights. The estimate of likely use SHALL remain separate from the agreed position, role, share, appearance minimum and term. At final checks the borrower SHALL be able to honour the agreement over the remaining eligible fixtures, the owner SHALL still authorise the specific job and the terms SHALL remain valid. A different estimate alone SHALL NOT invalidate a deliverable commitment. The parties SHALL be able to revisit a proposal while changes are permitted. A club SHALL NOT reject a loan because it counted the same offer or the same reserved place twice. Failure SHALL leave no new registration or duplicate charge.

#### Scenario: The borrower still has the same opening

- **WHEN** the player and clubs agree, the medical succeeds, the original role is still available and the loan fits the budget and registration rules
- **THEN** the borrower can register the player exactly once with the agreed terms and the parent retains ownership

#### Scenario: Another signing fills the opening first

- **WHEN** an independent arrival leaves insufficient football or capacity before the loan is completed
- **THEN** the club can withdraw, the change in circumstances is distinguishable from the original assessment and the failed loan releases its reservations

#### Scenario: A forecast falls but the agreement still fits

- **WHEN** the initial forecast of 90% becomes 82% before registration, the parties agreed 70% in the same position, the minimum appearances remain feasible and the other conditions hold
- **THEN** the club registers the player once with the agreed 70% share, counting its own reservation once and keeping the forecast distinct from the promise

#### Scenario: The previous terms no longer fit

- **WHEN** a competing commitment reduces available use to 40% against a promise of 70%, or the remaining fixtures cannot support the agreed appearance minimum
- **THEN** the original commitment fails the check and the reason distinguishes lost playing time from a change of parent authority, cost or eligibility
- **AND** failure without an agreed lawful revision leaves the original registration intact and releases or refunds the failed deal's commitments once, including across countries

### Requirement: The borrower needs a sporting reason to buy its loanee

When the borrower considers initiating a permanent bid on the strength of a loan spell, it SHALL assess a specific senior role from the first possible permanent registration date. It SHALL use evidence available to its staff on the review date, including the player's demonstrated work in that duty, the standard of opposition and confidence in the assessment. The player SHALL meet the club's standard for the proposed duty and improve on the alternative for those minutes after the loan. The comparison SHALL exclude the loanee himself and account for competing commitments.

Starts and minutes can prompt a review. They SHALL NOT by themselves establish the player's quality, a permanent vacancy or a future promise of starts. A favourable decision SHALL require a credible share of playing time and a fee within the borrower's limit. The method of arranging the loan and the Force Match Selection setting SHALL have no independent effect on this decision or the terms offered.

#### Scenario: An attacking midfielder plays every week but falls short

- **WHEN** a strong club reviews a two-season loan in the first January, the midfielder has started nearly every eligible game, and his performances to date put him below even the club's rotation standard with better cover available
- **THEN** the borrower opens no permanent talks even if it can afford the owner's 6.7M price and could give him occasional minutes
- **AND** it makes no purchase commitment, reserves no funds or squad place for him and leaves the current loan in force

#### Scenario: Two players have the same appearance record

- **WHEN** the same review is repeated with equal minutes and a performance record showing that the midfielder now meets a needed rotation role and improves on its alternative, and he is the only candidate with all terms and approach conditions satisfied
- **THEN** the borrower approaches the owner for that permanent role even without a separate scouting assignment or a forecast of further improvement
- **AND** the incumbent's superior ability as a starter does not disqualify the midfielder for rotation

#### Scenario: A selection override changes no bid

- **WHEN** identical observed football, terms, available roles and decision conditions are reviewed with Force Match Selection on and off, or with a manual and a negotiated loan
- **THEN** the borrower reaches the same decision and, if it bids, offers the same role, wage and fee with the same limit
- **AND** a later change in actual performance can affect a subsequent review

#### Scenario: There is a record of starts but no assessment of the duty

- **WHEN** the borrower has participation totals but lacks sufficient evidence to judge the proposed senior role
- **THEN** the review produces no permanent offer on those totals alone and can reconsider the player when relevant evidence arrives

#### Scenario: The place has already been promised

- **WHEN** an agreed arrival will take the available minutes for the loanee's only suitable duty before his permanent registration
- **THEN** the borrower cannot offer him those minutes or use this season's starts to justify buying him
- **AND** declining to bid leaves an eligible third club free to pursue its own agreement with the owner

### Requirement: The owner accepts a qualifying offer for a player who gained value on loan

For a player whose current valuation exceeds his valuation at the start of the active loan, the owner SHALL accept every admissible permanent offer whose guaranteed transfer fee equals or exceeds that current valuation. The comparison SHALL use the valuation at the seller's fee decision and include guaranteed instalments exactly once. Contingent payments, possible sell-on income, loan fees and wage savings SHALL add nothing to the qualifying amount. The owner SHALL neither demand more nor withhold acceptance on discretionary grounds. Other bids SHALL retain ordinary evaluation.

The buyer and player SHALL still agree terms. Registration SHALL follow the spell and respect prior options, obligations, binding agreements and the ordinary completion checks. A fee acceptance alone SHALL transfer no registration, create no public listing and settle no money. A signed agreement SHALL retain its terms through subsequent valuation changes.

#### Scenario: The borrower meets the new value exactly

- **WHEN** a keeper valued at 200,000 at departure is now worth 300,000, his owner wants him back and his borrower offers 250,000 up front and 50,000 guaranteed later without an option
- **THEN** the owner accepts the fee and the borrower can negotiate personal terms while the loan continues
- **AND** if the player agrees and all checks pass, the permanent registration and settlement occur once at the permitted date under the signed terms

#### Scenario: A bonus would be needed

- **WHEN** the current valuation is 300,000 and the highest guaranteed amount is 299,999 plus a possible 50,000 bonus
- **THEN** the offer has no mandatory acceptance and the owner can negotiate or decline
- **AND** an unchanged or lower valuation also leaves the decision to ordinary rules

#### Scenario: Two clubs meet the fee

- **WHEN** a borrower and a foreign club each submit eligible offers meeting the increased value before any agreement binds the player
- **THEN** the owner accepts both fees even if neither beats the other by four percent
- **AND** the player can choose either eligible role or reject both, with at most one signed acquisition and release of losing commitments

#### Scenario: A right already exists

- **WHEN** appreciation occurs under a binding purchase obligation or a borrower exercises a valid option
- **THEN** the existing terms and priority stand, even at a lower price, and no conflicting sale can be completed
- **AND** a rival offer while an option is unresolved can proceed only on the existing conditional terms

#### Scenario: Parallel offers for a player still at home

- **WHEN** an interested buyer and a different prospective borrower open talks for the same available reserve
- **THEN** neither fee is compared with the other and a pending bid or fee decision alone leaves the other route open
- **AND** the first binding outcome under the ordinary agreement rules stops incompatible work and releases losing reservations once, including across countries
- **AND** a failed move before delivery restores only currently approved availability without creating a registration or duplicating a charge

### Requirement: The parties can resolve an objection within the same loan talks

Before a loan becomes binding the player, parent and borrower SHALL each be able to identify a specific obstacle to an otherwise feasible agreement. When a supported alternative resolves that obstacle within the existing time and round limits, the parties SHALL have one opportunity to consider a revised package in the same negotiation. They SHALL reconsider affected terms, including any change in role, minimum use, term, fee or wage split, with the original player disposition. No party SHALL be committed to altered terms without consent.

An explicit final refusal, a binding incompatibility or exhaustion of the opportunity SHALL end this revision. An unchanged proposal SHALL respect the refusal across routes. A new enquiry before the refusal expires SHALL require a material change relevant to the specific objection. The outcome SHALL distinguish the party, stage and known reason for failure.

#### Scenario: The clubs close a financial gap

- **WHEN** a borrower explains that it cannot meet the standard wage share, the owner agrees to waive its fee and retain the whole salary for the approved role and the player accepts the terms
- **THEN** the negotiation can continue on the revised quote without reopening the old offer, creating a second reservation or reducing the player's salary
- **AND** if the only permitted quote is still unaffordable, negotiations end with the actual obstacle recorded

#### Scenario: The player asks for a shorter term

- **WHEN** a borrower can offer starts until its incumbent returns, the player would accept that period but objects to spending the rest of the season on the bench, and the parent can agree
- **THEN** the clubs and player can agree the shorter term using its actual fixtures, cost and registration dates within the current talks
- **AND** a revision that leaves no playable fixture fails and releases all unused commitments

#### Scenario: The role changes during talks

- **WHEN** a new arrival takes the starting job before the loan is binding and the parties are open to a real remaining deputy job
- **THEN** the borrower can propose the smaller duty with a fresh check and explicit agreement by both player and owner, including after an earlier personal decision
- **AND** if either still requires first choice, the borrower cannot complete a deputy deal or retry the same rejected role through a different route

#### Scenario: A binding agreement loses its opening

- **WHEN** the promised role becomes impossible after the terms are binding and no permitted revision exists
- **THEN** the parties follow the existing failure and settlement rules, with no unilateral downgrade or new opportunity to roll for acceptance

### Requirement: Test continuity of the actual loan before commitment

Before the player is asked to agree, the clubs SHALL check whether the proposed terms can reach registration within known deadlines. At each subsequent check they SHALL assess the original position, duty, dates, minimum use, contribution and permissions against current facts. A different preferred job, a refreshed advertisement or an equivalent place in an unchanged formation SHALL NOT by itself withdraw a feasible job. A required permission SHALL remain verifiable independently of a search record. A proposal with a known unresolved incompatibility SHALL NOT advance on the assumption that it will disappear.

#### Scenario: A routine refresh while talks continue
- **WHEN** the listing is replaced during agreed talks but owner registration, explicit approvals, conditions, role and availability still support the same loan
- **THEN** the unchanged agreement remains eligible for completion
- **AND** the player being protected for that very deal is no evidence of a conflicting move

#### Scenario: The coach now prefers another plan
- **WHEN** the coach would now offer a different duty first, or has reordered interchangeable places, but the original position and duty still meet the agreed use and all permissions remain current
- **THEN** the original proposal remains viable without a silent change to a different role or a new offer

#### Scenario: A permission ends too early
- **WHEN** the earliest possible registration falls after the authorised period or leaves fewer fixtures than the agreed minimum can use
- **THEN** the parties must resolve the issue before seeking personal agreement or stop the proposal on the known ground
- **AND** crossing the last valid date never extends approval by default

#### Scenario: A real change defeats an earlier approval
- **WHEN** a required permission expires, the owner loses control of the contract, support is revoked or the borrower commits the required football to a different arrival
- **THEN** the incompatible terms cannot be registered even if the earlier checks passed
- **AND** an unknown required permission cannot be inferred from a live advertisement

#### Scenario: A revised agreement is still permitted
- **WHEN** the original duty becomes unavailable and a shorter acceptable job can be offered within the existing revision, phase and time limits
- **THEN** every affected party can consider the change using the existing negotiation and disposition
- **AND** the new version supersedes the earlier one only with the required consent and carries a single reservation

### Requirement: One decision settles each attempted loan delivery

Domestic and cross-border delivery SHALL enforce the same current rights, costs, promised football and capacity at the point each authority decides. Every failed attempt SHALL leave the parties free of its own reservations and duplicate charges. Processing the same terminal result again SHALL have no additional effect.

#### Scenario: Two agreements compete for one position
- **WHEN** two players would use the same remaining starting place and one is registered before the other is delivered
- **THEN** the second decision respects the first commitment and releases only its own claims if it can no longer be delivered
- **AND** a genuinely independent duty remains available

#### Scenario: The parent withdraws before foreign delivery
- **WHEN** the receiving club has agreed but the parent can no longer release the player at the ordered cross-border handoff
- **THEN** the attempt fails without a new registration or duplicate financial effect
- **AND** replaying the failure leaves other negotiations and reservations intact
