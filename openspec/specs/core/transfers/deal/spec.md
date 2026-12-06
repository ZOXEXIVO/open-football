# core/transfers/deal Specification

## Purpose
Prices and sequences one transaction once a move is plausible: what a bidding war does to the fee, what the deadline does to a buyer's willingness, and the fixed phases a permanent negotiation walks through before it closes.

## Requirements

### Requirement: Competing bidders raise the price and the seller's willingness to engage
The system SHALL require any bid for a player under multi-club interest to exceed the current highest rival offer by a minimum raise before it counts as a real improvement, and SHALL increase the seller's willingness to negotiate as the number of rival bidders grows, with diminishing returns.

#### Scenario: Minimum raise enforced against a rival's offer
- **WHEN** a club bids on a player who already has a live rival offer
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
it has just sold. A buyer with no fresh income SHALL be asked the ordinary price.

#### Scenario: Flush with a record sale
- **WHEN** a club that received 100M last week asks about a 30M player
- **THEN** it is quoted more than a club with no sales would be

#### Scenario: A small sale
- **WHEN** a club that received 2M asks about the same player
- **THEN** it is quoted the ordinary price
