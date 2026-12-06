# core/club/team/squad/contract_renewal Specification

## Purpose
The club's contract-renewal pass decides which contracted players it offers fresh terms, when, and on what evidence.
A renewal is a verdict on a player the club has actually watched under his current deal.

## Requirements

### Requirement: A proactive renewal waits for evidence under the current deal
The club SHALL NOT make a proactive renewal offer on a contract until the player has served part of it, counted from
the contract's start. The required tenure SHALL be half of the contract's term, but never more than 180 days. It SHALL
apply whatever the squad-status threshold, Bosman pressure or final-month urgency would otherwise say. A contract with
no recorded start SHALL be treated as long-running. The expiry-day last-chance offer SHALL stay available regardless of
tenure.

#### Scenario: A one-year deal is not renewed the day after signing
- **WHEN** a player signed a one-year contract yesterday, and his squad status makes any contract with less than
  eighteen months left a renewal candidate
- **THEN** no renewal offer is made
- **AND** once 180 days have passed, if he still qualifies, the club may offer one

#### Scenario: A long-running contract is not delayed
- **WHEN** a player's contract started three years ago and has entered his renewal window
- **THEN** the tenure requirement does not delay the offer

#### Scenario: The expiry-day offer is unaffected
- **WHEN** a contract reaches its expiry day before the tenure requirement is met
- **THEN** the club's last-chance offer is still evaluated

### Requirement: Renewal decisions support the player's intended future

Once a proactive renewal is eligible, the owner SHALL consider the player's intended duration of service, successor readiness, loss of bargaining power before the next viable window, cost under the wage budget, the role it can promise and the player's willingness. It SHALL prioritise an affordable retention need over discretionary extensions. A bridge player can earn a short extension through a delayed handover. Extending a player for resale SHALL require contract control and a credible expected benefit after additional wages and costs. The decision to market now or to let a deal expire SHALL suppress incompatible proactive offers while that decision holds. The existing tenure rule, renewal cooldowns, expiry-day evaluation and the player's decision on terms SHALL continue to apply.

#### Scenario: The starter and the cover both want an extension

- **WHEN** both are eligible for renewal, only one increase fits within the club's wage budget, and it needs its starter through the following campaign while the cover's job ends this season
- **THEN** the starter's affordable offer takes priority and the club can allow the cover's contract to lapse
- **AND** if the expiry-day review still finds his job has ended, it lets the contract expire

#### Scenario: A development loan would run past the parent's control

- **WHEN** the parent intends to develop a player for a later sale, the proposed spell would use up his remaining contract and an extension could cover the spell and a later sale window
- **THEN** the parent weighs the realistic net return before offering eligible terms, and pursues that route only if it can secure the required control
- **AND** refusal or unaffordable terms reopen the choice between a shorter placement, a sale while under contract and accepting expiry

#### Scenario: A refusal before a key player's final window

- **WHEN** an important player declines the best credible renewal the club can afford and his last viable sale window approaches
- **THEN** the owner prepares succession and weighs a sale against keeping his services until expiry
- **AND** it can deliberately keep him for a promotion run and accept losing him for free

#### Scenario: The parent needs to act while the player is abroad

- **WHEN** a contracted loanee reaches the parent's renewal decision date while registered at a foreign borrower and the owner has wages for one offer
- **THEN** the owner can make the eligible offer there using its own wage budget, the borrower gains no claim on his permanent contract, and another renewal cannot spend the reserved increase

### Requirement: The owner resolves a developing player's expiring deal once

When a developing player's deal expires, including one already expired at world opening, the owner SHALL consider a renewal for an attainable role in its squads. If the owner has a place and can offer credible terms, a provisional assessment SHALL permit a final offer before release. The player SHALL decide on the terms. The owner SHALL resolve at most one final offer for that expiry, account for accepted wage increases and outstanding commitments across simultaneous decisions, and respect agreed moves and decisions to let a player leave.

#### Scenario: A second-team contract ended before the world opened

- **WHEN** a club opens on 1 August with an owned second-team player whose recorded deal ended on 30 June, it can fund his development role, and he accepts its offer
- **THEN** he stays registered with the club under a finite contract extending beyond opening, with no free-agent entry or outgoing transfer
- **AND** processing the following day produces no second offer or contract change for that expiry

#### Scenario: The player also requests an extension

- **WHEN** an eligible player asks for new terms on the day the club must settle the expiry
- **THEN** the club records at most one offer for that decision and the player receives one outcome, including on the next mailbox processing pass

#### Scenario: Two players compete for limited wage headroom

- **WHEN** two expiring development players will each accept a rise, the owner has headroom for only one rise, and neither will accept less
- **THEN** the owner can retain one on the improved terms and the other deal can lapse without the club committing the same money twice

#### Scenario: A departure goes ahead

- **WHEN** the club has a supported decision to release a player or the player refuses its final affordable terms, and no move to another club is agreed
- **THEN** his lapsed contract leads to one natural-expiry departure and he can enter free agency

#### Scenario: Another club already has an effective agreement

- **WHEN** the player's deal expires with a valid pre-contract ready to be fulfilled at another club and he declines his owner's final offer
- **THEN** the agreed move follows the existing pre-contract rules and the owner records one departure
