# core/transfers/value Specification

## Purpose
Prices what a player, a signing, and a wage are worth: the seller's asking figure, what a specific signing is worth to a specific buyer given who it displaces, and the ceiling a buyer can actually offer in wages.

## Requirements

### Requirement: An asking price defaults to a market-value calculation adjusted for listing and request status
The system SHALL price a player's asking figure from the club's own set ledger price when present, and otherwise from his computed market value discounted for a public permanent sale listing or a formal transfer request, and adjusted by the seller's financial distress. Seeking, advertising or withdrawing a loan, inviting a private purchase bid and creating a negotiation record SHALL each leave the player's underlying value and permanent asking price unchanged on identical evidence. The public sale discount SHALL apply only to an actual public sale. The request discount SHALL apply only to a formal transfer request.

#### Scenario: Listed and transfer-requested discounts stack
- **WHEN** a player is both transfer-listed and has formally requested a move, and his club's ledger has not set an explicit asking price
- **THEN** his asking price is his base market value multiplied by 0.9 for being listed and by 0.85 for the transfer request

#### Scenario: A distressed seller asks under value, a solvent seller asks over
- **WHEN** the selling club's balance is negative
- **THEN** the asking price is discounted by the distress multiplier (0.9×). A solvent seller applies the existing premium (1.1×)

#### Scenario: An owner lends a prospect at no fee

- **WHEN** a player with no transfer request is valued before and after his club advertises him for loan at zero fee and then withdraws that offer, with every other input fixed
- **THEN** his underlying value, scouting estimate and permanent asking price stay the same throughout
- **AND** a later independent sale listing receives the ordinary listing adjustment once

### Requirement: A signing's sporting value is judged against who it actually displaces
The system SHALL compute the sporting benefit of a signing relative to whichever player he actually takes minutes from — the promised incumbent at full commitment, or a blended deputy level scaled by the promised playing-time share for a partial role — rather than against the best player already in that position group.

#### Scenario: A bench-role signing is priced against the deputy, not the starter
- **WHEN** a candidate is being evaluated for a squad-cover role rather than the starting shirt
- **THEN** his contribution is computed relative to the club's own backup player's level, not the first-choice starter's level

#### Scenario: A signing who is not an upgrade on the man he displaces earns no value
- **WHEN** a candidate's believed ability does not exceed the level of the player whose minutes he would actually take
- **THEN** the deal's sporting benefit is zero rather than negative

### Requirement: A wage offer ceiling combines the buyer's own level, wage-budget headroom, and owner-subsidy envelope
The system SHALL cap the wage a club can offer at the greatest of its own reputation-implied wage stretched by a fixed factor, remaining room under the board's wage mandate net of any owner subsidy already counted there, or the club's remaining season allocation of an owner-subsidy envelope split across signing tiers.

#### Scenario: Owner subsidy is not double-counted
- **WHEN** a club's wage mandate already includes its owner's subsidy figure
- **THEN** the wage-headroom term used for the ceiling calculation has that subsidy amount subtracted back out before being combined with the separate owner-envelope term

#### Scenario: Concurrent negotiations reserve their share of the same tier envelope
- **WHEN** a club has multiple open negotiations in the same brief tier on the same day
- **THEN** each negotiation's ceiling reflects the tier envelope's remaining balance after reserving what the other open negotiations would draw if they completed

### Requirement: Market value reads football played as a continuous record
The part of a player's market value that comes from his football SHALL be a continuous function of how much he has
played and how well, with no step between one count of appearances and the next.

- For the same quality of performance, more football SHALL never lower the value.
- A small sample SHALL be read with caution: one or two appearances, good or bad, SHALL move the value little.
- The record SHALL carry the previous season with a weight that fades as the current season fills, so that the
  value does not move on the day a season's statistics are archived.
- A player with no football at all in the period SHALL be valued below one who has played regularly at the same
  level, by an amount that grows with how long he has gone without.

#### Scenario: A debut
- **WHEN** a player with no appearances this season makes his first, with an ordinary rating
- **THEN** his market value does not fall

#### Scenario: One poor cameo
- **WHEN** a player's only appearance is a poor twenty minutes
- **THEN** his value moves by a small amount, not by a band

#### Scenario: The season turns
- **WHEN** a regular's season statistics are archived at the end of the season
- **THEN** his market value on the next day is within a small margin of the day before

#### Scenario: A year on the bench
- **WHEN** two players of the same level and age differ only in that one played thirty matches and the other none
- **THEN** the one who played is valued higher

### Requirement: A loan has comparable opening and current valuations

The owner SHALL compare the player's value at the start of the active spell with his current value at the fee decision. Both valuations SHALL use the same currency, precision, owner market basis and valuation method, using the contract and observed football available at each date. Public sale discounts, loan terms, requests, bids, asking prices and changes of playing squad alone SHALL contribute no gain. Only a strictly higher current valuation with two known positive values for the same spell SHALL count as appreciation. An unknown opening value SHALL remain unknown for that spell.

#### Scenario: An improved keeper

- **WHEN** an owner values a keeper at 200,000 at registration and at 300,000 after sustained competitive starts on loan
- **THEN** the gain is 100,000 and the threshold for qualifying offers is 300,000, irrespective of the loan fee or the borrower's share of wages

#### Scenario: A new spell and an older record

- **WHEN** a returning player starts another spell at 300,000 and remains worth 300,000
- **THEN** appreciation in the first spell gives the next buyer no automatic acceptance
- **AND** a historical spell with no comparable starting value uses ordinary sale rules even when the current estimate is available

### Requirement: The borrower sets a fee limit for keeping a loanee

Before making a discretionary bid to keep a loanee, the borrowing club SHALL set a finite maximum fee based on the contribution it expects in the proposed permanent role, its confidence, the minutes available, the alternative for those minutes, the full proposed annual wage and its ordinary board spending policy. The fee SHALL also fit available funds for the arrival. Unallocated transfer funds, the owner's asking price and appreciation during the loan SHALL NOT by themselves establish value to the borrower. A missing or non-positive valuation by the borrower SHALL preclude a paid bid.

The opening offer and every increase SHALL respect that maximum after rounding and include all guaranteed instalments once. An owner willing to sell at a particular fee SHALL NOT oblige the borrower to offer it. Existing option and obligation terms and signed prices SHALL remain binding under their existing conditions.

#### Scenario: A wealthy borrower would pay much less than the owner requires

- **WHEN** the borrower can spend 15M but values a permanent role at most at 400,000, and the owner will only release the player at his increased valuation of 6.7M
- **THEN** the borrower makes no offer and commits no funds
- **AND** a higher available transfer budget alone cannot make the deal worthwhile with the same board valuation

#### Scenario: The player is worth keeping at the increased valuation

- **WHEN** the owner values a loanee at 200,000 at departure and 300,000 at review, the borrower's maximum is 300,000 and all other conditions for the sole preferred candidate are met
- **THEN** the borrower can offer exactly 300,000 and the owner's mandatory fee acceptance still applies if the valuation holds
- **AND** a signed deal retains that fee if the player subsequently loses value before registration

#### Scenario: The owner negotiates an ordinary sale

- **WHEN** a willing owner quotes 400,000 for an unlisted loanee without a known increase in value and the borrower has a maximum of 420,000
- **THEN** the opening bid cannot exceed 420,000 even if the usual premium would raise it above that figure
- **AND** if the seller insists on more than 420,000 the borrower ends talks without breaching its limit through a counteroffer, rounding, deferred payments or deadline pressure

#### Scenario: A cheap loan would become an expensive contract

- **WHEN** the loan wage is fully subsidised and the player's full proposed permanent wage leaves no positive fee justified for the role
- **THEN** the borrower makes no paid offer even with ample wage and transfer budgets
- **AND** changing only the loan subsidy while holding the permanent terms, assessment and available funds fixed leaves the maximum fee unchanged
