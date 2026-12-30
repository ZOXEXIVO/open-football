# core/country/rules Specification

## Purpose
Owns the declarative squad-registration rulebook (`CountryRegulations`): which countries get nationality-based foreign-player and homegrown limits, and the pure decision helpers (who gets omitted, whether a wage bill breaches a cap) that other modules consume without themselves knowing the rule.

## Requirements

### Requirement: Salary cap is opt-in and reports overage without auto-remediation

`salary_cap_exceeded` SHALL report true only when a cap is configured and the total annual wage bill exceeds it; with no cap configured it always reports false. The regulations layer itself SHALL NOT auto-remediate an over-cap squad.

#### Scenario: No salary cap is configured
- **WHEN** `salary_cap_exceeded` is checked against any wage total
- **THEN** it returns false

### Requirement: Domestic registration applies competition and season rules

For each club, competition and edition the system SHALL distinguish limits on squad submission from matchday restrictions. Each rule SHALL identify the players it counts, its effective dates, exemptions, permitted amendments and any training requirement. Passport, association membership, club training and association training SHALL be evaluated separately. A player's training record SHALL retain dated club and association registrations including loans and internal moves, counting overlapping periods only once. Unverified time SHALL NOT earn training credit.

#### Scenario: An explicit passport limit
- **WHEN** a domestic rule with a limit of 14 foreign registrations is selected for Turkey using either "tr" or "TUR"
- **THEN** both lookups return the same limit and exempt players consume no restricted places
- **AND** a league with only a non-EU rule does not acquire a domestic-passport test

#### Scenario: Two players swap nationality and training histories
- **WHEN** under Premier League rules a foreign national has three entire seasons or 36 months of qualifying registration at FA or FAW clubs by the end of the season in which he turns 21 and an English national has trained entirely abroad
- **THEN** the former counts as homegrown and the latter does not
- **AND** a missing training history is flagged for review without presuming qualification from the passport

#### Scenario: A short senior list and an exempt youngster
- **WHEN** a club submits 18 non-homegrown seniors, six homegrown seniors and a qualifying under-21 player under a 25-place rule allowing at most 17 non-homegrown seniors
- **THEN** the club may register 23 of those seniors and use the exempt youngster separately
- **AND** if the birth cutoff is 1 January 2005, a player born that day qualifies by age while one born the day before does not

### Requirement: Domestic registration decisions govern the entire spell

At each permitted submission the club SHALL choose a lawful squad from observable evidence, taking account of goalkeeper and positional cover, commitments and permitted exemptions. Equal choices SHALL be resolved deterministically. Each decision SHALL be specific to the player's spell, competition and submission, with an effective date and a reason for exclusion. A later valid admission SHALL end the earlier block. Internal squad moves SHALL preserve rights and departure SHALL end them. Transfers, loans and free agents SHALL be subject to the same applicable admission rules.

#### Scenario: The final foreign place is needed in goal
- **WHEN** the rule permits two foreign players, four count and only one of the four can supply the required goalkeeper cover
- **THEN** a lawful list retains the goalkeeper and at most one other counted player
- **AND** changing only a hidden rating leaves that list unchanged

#### Scenario: Registration changes after a January departure
- **WHEN** a previously omitted player receives a place in a permitted January amendment
- **THEN** his block ends on the effective date and only for that edition
- **AND** a return on a new spell requires a separate valid admission

### Requirement: International moves of minors require a valid clearance

Every recruiting route SHALL identify changes of registration association, including signings of unattached players, loans and each leg of a loan-back. Before committing to an immediate move and again before completing it, the clubs SHALL check the player's age at registration, the applicable rule and the status of any required approval. A restricted under-18 move SHALL require an evidenced exception and the applicable authority's clearance. A permitted conditional future agreement SHALL confer no early registration or playing rights. A failed or pending clearance SHALL leave the current spell and transfer settlement intact.

An editor's manual transfer, free-agent signing or loan SHALL grant clearance for that registration only. The system SHALL record the new registration without adding an approval for later moves.

#### Scenario: A cross-border loan at 17
- **WHEN** a 17-year-old registered in Norway is proposed for a loan to Russia without an approved exception
- **THEN** the move cannot take effect even if the player holds a Russian passport or the clubs agree a permanent move with a loan back
- **AND** a permitted move deferred to age 18 must pass the remaining checks again on its effective date

#### Scenario: An approved exception
- **WHEN** the authority approves a documented exception for this player and receiving club before his eighteenth birthday
- **THEN** that move can proceed subject to the other rules and no different destination inherits the approval

### Requirement: Domestic disciplinary scope survives a change of club

Association rules SHALL define which domestic competitions share sanctions and how to recognise an outstanding ban on transfer. Each edition's card thresholds SHALL use qualifying team matches. Postponements, friendlies and fixtures outside the stated scope SHALL NOT advance the relevant count or serve a ban.

#### Scenario: A match is postponed before the cutoff
- **WHEN** a team has played 18 league matches, its next fixture is postponed and the player receives a fifth caution in the subsequent completed league game
- **THEN** that game counts as the team's 19th for an inclusive 19-match threshold irrespective of the scheduled round or player's appearance count

#### Scenario: A suspended player changes clubs
- **WHEN** a player with one league-only match remaining joins a club in the same league which next plays a domestic cup tie
- **THEN** the transfer and the cup tie leave the suspension intact and he misses the new club's next qualifying league match
