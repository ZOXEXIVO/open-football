# core/club/player/contract Specification

## Purpose
Owns a player's contract data model — squad-status classification against a club's level anchor, bonuses, clauses, wage-escalation triggers, and the agent lens used to weigh negotiation.

## Requirements

### Requirement: Contract proposals carry a full negotiable package
A player's contract SHALL be composed of salary, term, bonuses (signing, loyalty, appearance, goals, clean sheets, promotion/relegation), release and buy-back style clauses, wage-escalation triggers, and a promised squad role, held together as one negotiable package rather than salary alone.

#### Scenario: Club negotiates a long-term renewal for a first-team player
- **WHEN** the club sends a contract proposal that includes a loyalty bonus, a promised squad status and an appearance-based wage escalator
- **THEN** the resulting contract carries all offered terms together, not salary alone

### Requirement: Playing agreements respect the player's age when he signs

The applicable association and season SHALL determine the minimum signing age, eligible agreement type and maximum term on the signing date. Proposals, renewals, transfers and the exercise of agreed options SHALL observe the same limits. A future start date SHALL NOT justify an impermissible term today. An invalid proposal SHALL require new agreement before it can replace existing commitments.

An editor may complete a manual transfer or free-agent signing below the minimum signing age. The destination's employment rules SHALL still govern subsequent contract negotiations.

#### Scenario: A 17-year-old signs under a three-year limit
- **WHEN** a player eligible for professional terms at 17 receives a five-year development offer under the English under-18 rules
- **THEN** he cannot sign that offer even if he will be 18 on arrival
- **AND** the parties can agree an eligible term of up to three years without changing his intended role

#### Scenario: A new offer after his birthday
- **WHEN** the same player considers a fresh offer on his eighteenth birthday
- **THEN** adult term limits apply to that offer and his existing deal has gained no additional years
