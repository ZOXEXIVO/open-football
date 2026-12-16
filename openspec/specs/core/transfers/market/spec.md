# core/transfers/market Specification

## Purpose
Owns market state and market geography: the per-country transfer-window calendar, the cross-country affinity that prices where a player could plausibly move, and the decay of an unbid asking price over time.

## Requirements

### Requirement: Transfer window calendars are country-specific and gate registration and negotiation separately
The system SHALL maintain a distinct transfer-window calendar per country (or group of countries sharing a football calendar) and SHALL allow formal negotiation to begin before a window opens and continue briefly after it closes, while restricting registration completion strictly to the open window. A country's calendar SHALL repeat every year, so that the next window to open, a window that crosses New Year, and the negotiation band before a window that opens on 1 January read correctly on every day of the year.

#### Scenario: Negotiation opens ahead of the formal window
- **WHEN** a window is due to open in fewer than 14 days
- **THEN** clubs may begin formal negotiation for a move even though the window has not yet opened

#### Scenario: Registration is refused outside the open window
- **WHEN** a negotiation reaches agreement but the transfer window is currently closed and no longer within its post-close negotiation grace period
- **THEN** the move cannot be registered until the next window opens

#### Scenario: The next window is known after the year's last one
- **WHEN** a country on the European calendar has shut its summer window and its January window is three months off
- **THEN** its next window reads as opening on 1 January of the next year

#### Scenario: Talks open in December for the January window
- **WHEN** it is 20 December in a country on the European calendar
- **THEN** clubs may negotiate for the January window, and nothing can be registered until it opens

#### Scenario: A window across New Year is open in January
- **WHEN** it is 15 January in a country whose off-season window runs from December to January
- **THEN** that window is open, and the market's weekly evaluation of its clubs carries on through January

### Requirement: Market affinity between countries reflects nationality, geography, and money-led exceptions
The system SHALL compute the plausibility of a player moving to a given country from a blend of nationality-corridor strength, a "shop window" effect for players already playing outside their home country, diaspora presence, and league-region structural priors, and SHALL allow a money-led override that bypasses the ordinary corridor when the destination has sufficient import capacity.

#### Scenario: A move to the player's own nationality is always fully plausible
- **WHEN** a club is considering signing a player who holds the buying country's own nationality
- **THEN** the affinity score for that move is 1.0

#### Scenario: Money-led override bypasses corridor strength but not import capacity
- **WHEN** a move is flagged as money-led (owner-benefactor signing) to a country with high import capacity
- **THEN** the ordinary nationality/geography corridor is bypassed, but the move is still capped by the destination country's import capacity

#### Scenario: Political route restrictions block specific country pairs
- **WHEN** a transfer or loan is attempted between a Russian club and a Ukrainian club on or after 2022-02-24
- **THEN** the move is blocked regardless of any other eligibility signal, since the system blocks specific country pairs when a real-world political restriction applies, evaluated symmetrically from the historically accurate date

### Requirement: An unbid market listing decays in asking price over time
The system SHALL reduce the asking price of a player listing that receives no bids, on a fixed weekly cadence, down to
a floor fraction of the listing's anchor price. The anchor is the price set when the player was listed, or the price
the seller last re-anchored it to.

#### Scenario: Listing decays toward its floor
- **WHEN** a player listing has gone seven days without a bid
- **THEN** its asking price decreases by 5%, continuing weekly until it reaches 60% of its anchor price, below which it does not decay further

#### Scenario: A re-anchored listing decays from its new anchor
- **WHEN** the seller re-anchors a listing to a lower price than it was first listed at
- **THEN** weekly decay continues from the new anchor, down to 60% of that anchor rather than 60% of the original listing price

### Requirement: A listing records its market exposure and the market's best named price
Every seller-listed permanent listing SHALL count the days it has been available while its country's transfer window
was open. Days while the window is shut SHALL NOT be counted. The listing SHALL also keep the highest fee from a bid
the seller rejected for price, for the life of the listing.

#### Scenario: Exposure counts only open-window days
- **WHEN** a listing stays available through thirty days of an open window and then sixty days of a closed one
- **THEN** its recorded exposure is thirty days

#### Scenario: A rejected bid is remembered
- **WHEN** the seller rejects two bids on a listing for price, of 1.5M and then 2M
- **THEN** the listing's best named price is 2M, and it stays 2M after both negotiations are cleared from the market

### Requirement: A listing made because he asked ends when he stops asking

A permanent listing SHALL record whether it exists because the player asked to go, through a standing request for a permanent exit, or because the club decided to sell him. His asking SHALL NOT set the club's own decision to sell.

When the player stops insisting on a permanent exit without a move, a listing that exists because he asked SHALL be withdrawn that day, and his
record SHALL show it. A live negotiation on that sale SHALL hold the withdrawal until it resolves. A listing the club decided on for
its own reasons SHALL NOT be withdrawn by this rule. If the club independently authorises a public sale for a player already listed at his own request,
the listing SHALL become the club's, with the club's reason.

Withdrawal SHALL remove the sale advertisement, sale badge, standing sale instruction and its influence on his appraisal. A continuing request for football and an independently authorised loan SHALL retain their own status and history.

#### Scenario: He stopped asking
- **WHEN** a regular who asked to leave has withdrawn his request and has no live negotiation
- **THEN** his listing is withdrawn that day, and that sale broadcast can no longer reach buyers

#### Scenario: A bid is on the table
- **WHEN** his request ends while a purchase bid for him is pending
- **THEN** the listing stands until that negotiation resolves, and is then withdrawn if no move happened

#### Scenario: The club wants him gone for its own reasons
- **WHEN** his request ends while the club has independently justified a public sale to resolve an urgent wage shortfall
- **THEN** he stays listed, under the club's reason

#### Scenario: No badge is left behind
- **WHEN** a listing is withdrawn this way
- **THEN** he carries no sale badge and no sale flag, and the renewal pass may offer him terms again

#### Scenario: He would now accept a loan

- **WHEN** he withdraws his demand to leave permanently, the club has no independent reason to advertise a sale and there is a separate approved loan with a live borrower
- **THEN** the public sale comes down that day and the loan talks remain valid

### Requirement: A club's decision to sell reaches the market from any of its squads

A club SHALL make public sale advertising a last resort. It SHALL require a current, recorded reason specific to the player. A standing insistence on a permanent exit or a binding board demand naming him qualifies. A voluntary public sale SHALL require evidence that keeping, renewing, lending and private sale efforts cannot meet a concrete need in time, such as a critical wage shortfall or impending loss of the registration after renewal failed. An ordinary willingness to sell, unhappiness or a request for more football alone SHALL remain insufficient.

Once authorised, a public sale SHALL reach buyers at the next open listing opportunity from any squad. The market SHALL check for an existing genuine sale for the current owner. A badge, a loan or a private negotiation alone SHALL NOT count. The club's authorised decision survives ordinary signing patience, a return from loan, a withdrawn loan candidacy or an unresolved grievance. A new coach's review of inherited discretionary listings can defer the club's own decision. The owner SHALL revisit its grounds at window close and on a material change, withdrawing an unsupported sale at the next review subject to existing talks and commitments.

#### Scenario: A reserve the club listed
- **WHEN** the club has listed a player registered with its reserve squad, who carries the listed badge and the club's sale decision but has no listing
- **THEN** the next open window gives him a listing a buyer can act on

#### Scenario: A loan candidacy the club no longer means
- **WHEN** a man back in the side carries an old loan candidacy the club no longer entertains, and a public sale has independent approval or he insists on leaving permanently
- **THEN** the next open window gives him a listing

#### Scenario: A loan the club still means goes first

- **WHEN** a club approves a season away for a reserve it would also sell privately and has no independent reason to advertise a sale
- **THEN** it offers him on loan immediately and a buyer can approach the owner privately while that search continues

#### Scenario: A loan remains the only public offer

- **WHEN** an owner renews a search for a willing reserve through successive windows, including days 179, 180 and 181 of availability, with no independent grounds for a public sale
- **THEN** only the loan is advertised, even if the club would accept a private bid
- **AND** elapsed time produces no sale decision, exposure, markdown, sale broadcast or review as an unsold asset

#### Scenario: A last resort becomes necessary

- **WHEN** renewal has failed for a player near expiry, his club cannot afford to lose him for nothing, a loan would exhaust its remaining rights and private approaches have failed
- **THEN** a recorded decision can make him publicly available for sale at the next open opportunity
- **AND** if he subsequently renews and the reason ends, the club withdraws the sale at review unless an independent reason or active sale negotiation remains

#### Scenario: Home from a loan and listed
- **WHEN** a club lists a man on the day he comes home from a loan, with the window open
- **THEN** he is listed in that window

#### Scenario: A signing the club has decided to sell
- **WHEN** a binding board demand requires the sale of a man the club signed this season before it has seen him play
- **THEN** he gets a listing, while the pass's own reading of him still waits out the club's patience

#### Scenario: A grumbling regular the club has listed
- **WHEN** the club has independent grounds to list a useful man who has been unhappy for a few weeks
- **THEN** he gets a listing

### Requirement: Sale and loan availability are independent

When both actions have current authority the market SHALL allow one genuine loan advertisement and one genuine sale advertisement per owner and player until an incompatible move is agreed or the relevant authority ends. Each SHALL retain its own terms, date, origin, negotiations and publicity. A private bid SHALL create no public advertisement. Each route SHALL be usable regardless of which opened first and SHALL count the player's possible departure once for squad cover.

#### Scenario: An existing public sale and a supported loan

- **WHEN** a board mandates a sale, the club also approves a subsidised loan and the player is willing to consider both
- **THEN** the sale remains available at its own asking price and the loan at its own fee and wage share in either publication order
- **AND** repeated publication, squad reassignment and six months of exposure create no duplicate and convert neither listing into the other

#### Scenario: Only one authority ends

- **WHEN** a loan is withdrawn while a valid sale remains open, or the sale is withdrawn while the loan remains approved
- **THEN** only the affected route stops and the other keeps its original date, terms and valid contacts

#### Scenario: An old sale has no current justification

- **WHEN** a player listed under a previous policy reaches review with no continuing grounds for public sale, no sale talks and a renewed placement request
- **THEN** his club retires the sale, preserves historical decisions and pursues the authorised loan without carrying over sale exposure or price
