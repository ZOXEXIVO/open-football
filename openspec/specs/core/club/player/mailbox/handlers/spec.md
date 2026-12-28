# core/club/player/mailbox/handlers Specification

## Purpose
Owns how a player answers proposals sent to his mailbox — weighing a contract proposal's full package against the negotiator's skill and installing the resulting contract on acceptance.

## Requirements

### Requirement: A player's contract response weighs the negotiator's persuasive skill
The player's acceptance decision on a contract proposal SHALL factor in every offered term together (salary, bonuses, clauses, promised role) along with the staff member's negotiation skill, not salary alone.

#### Scenario: Club negotiates a long-term renewal for a first-team player
- **WHEN** the club sends a contract proposal that includes a loyalty bonus, a promised squad status and an appearance-based wage escalator
- **THEN** the player's acceptance decision factors in all offered terms together with the staff member's negotiation skill

### Requirement: An accepted renewal keeps the role the club promised
When a player accepts a contract renewal, three rules SHALL apply:
- An unexpired role promise on the contract being replaced SHALL carry over to the new contract with its original
  expiry.
- A renewal that promises a role above the player's current squad status SHALL bind that role as a promise, for the
  same period a signing promise binds. It replaces any lower promise that would otherwise carry over.
- A renewal that restates his current role SHALL NOT create a new binding promise.

#### Scenario: A promise survives an extension
- **WHEN** a player promised a first-team regular's role four months ago accepts an extension that states no role
- **THEN** the new contract carries the regular's promise until its original expiry
- **AND** the monthly squad-status pass cannot demote him below it before then

#### Scenario: A negotiated promotion binds
- **WHEN** a backup demands a rotation role as a renewal term and accepts the renewal that grants it
- **THEN** the rotation role binds as a floor on his squad status for one year from acceptance

#### Scenario: A restated role does not bind
- **WHEN** a key player accepts a renewal that restates his key role, and he holds no unexpired promise
- **THEN** the new contract carries no role promise

### Requirement: A renewal reads whether he has arrived

The player's own verdict on signing a renewal SHALL weigh his dream as well as his current wants.

A player living his dream at the renewing club SHALL have a reason to sign, whatever else he currently wants. A want to be paid more SHALL
stay a matter of terms for him and SHALL NOT become a refusal to sign at any price. A player who dreams of reaching the top
at a level above the renewing club SHALL have a reason not to tie himself down, in proportion to his conviction and his remaining career,
and SHALL still sign when the terms answer it, such as a shorter deal or a release clause.

Only the dreams of reaching the top and playing for a particular club SHALL contribute a reason to keep open a move to a higher level or a named club. This requires a known shortfall in the renewing club's standing or a known mismatch with the club named by the dream, respectively. If the destination qualifies and the player still needs regular starts there, the dream alone SHALL count as neutral. Other wants, promises and terms SHALL retain their independent effects.

#### Scenario: A star at his dream club hears a fair offer
- **WHEN** a player who has arrived, and who wants to be paid more, is offered terms at or above what he is worth
- **THEN** he signs

#### Scenario: A climber is slow to commit
- **WHEN** a 23-year-old with strong conviction in a dream above his club is offered an ordinary long renewal
- **THEN** his verdict argues against signing, by more than a content team-mate's

#### Scenario: A man with no dream left to chase
- **WHEN** a 31-year-old whose dream has settled into making a career is offered a fair renewal
- **THEN** his dream gives him no reason to refuse

#### Scenario: An understudy is already at the required level
- **WHEN** a young player with a strong conviction in a level dream considers renewing at a club above that level after a season of substitute appearances
- **THEN** the dream contributes no reason to seek a bigger club and no reward for being a regular
- **AND** he can still decline for a lack of first-team opportunities

#### Scenario: A named club offers a new deal
- **WHEN** a player wants to play for a particular club and is offered a renewal there before he has won a regular place
- **THEN** that dream alone supplies no reason to keep his options open for a move to that same club
- **AND** an otherwise identical offer from a different club still has to compete with his ambition to reach the named club

#### Scenario: An owner offers a renewal during a loan
- **WHEN** a player on loan at a smaller club receives an offer to extend his contract at a parent that meets his target level
- **THEN** the borrower’s lower standing supplies no reason to resist that renewal
- **AND** starts at the borrower cannot earn the reward for a regular place at the parent

### Requirement: A release clause can answer an ambition only when the exit is credible

A player weighing a renewal SHALL compare the release threshold, qualifying destinations and effective dates with the moves his performances, market standing and evidence of interest make attainable during the proposed term. A credible exit SHALL ease only the objection it addresses. Raising the threshold with all else fixed SHALL never make the player's exit more attractive. An unreachable clause SHALL leave his wish to step up or join a named club intact. A sufficiently short term can still preserve his route.

#### Scenario: An ambitious prospect compares two thresholds
- **WHEN** potential suitors at the player's target level could credibly offer €25 million but none could approach €200 million and he compares otherwise identical long renewals
- **THEN** the €25 million clause eases his concern about being tied down and the €200 million clause gives no such benefit
- **AND** neither clause resolves an independent dispute about his playing time

#### Scenario: The named destination is excluded
- **WHEN** the player's target club is in his current association and a low release threshold applies only to foreign buyers
- **THEN** the proposed clause gives him no route to that club
- **AND** a shorter deal that leaves him free when the opportunity arises can still appeal to him
