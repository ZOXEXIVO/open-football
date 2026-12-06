# core/club/team/squad Specification

## Purpose
Beyond its `contract_renewal` child, this directory's own files decide who is
protected from automatic disposal, who may be demoted out of the Main squad,
and how a fixture's match-squad, penalty taker and free-kick taker are
assembled for a `Team`.

## Requirements

### Requirement: Squad-asset protection classifies players from observable evidence, not hidden ability

Every automatic loan-out, release and transfer-listing decision SHALL assess standing from the club's record of playing level, match results, training performances, prior minutes, positional cover and the public record underlying the player's standing. An unassessed player SHALL remain protected. Numerical skill ratings and hidden ability values SHALL have zero influence on this assessment when the football evidence is fixed.

#### Scenario: Early-season player with a thin match sample

- **WHEN** the current season offers few matches and the club reviews the player's place
- **THEN** it uses documented earlier football and training already observed at this club, marks missing evidence as unknown and protects him from disposal if it cannot establish that he is surplus

### Requirement: Main-squad demotion requires a genuine football or administrative reason
A contracted player already carrying a want-away status (listed/requested/unhappy) SHALL remain match-selectable from the main squad unless the club has a specific justification to demote him — he has become surplus, has a serious discipline or absence issue, or credible positional cover exists that meets minimum condition, ability-gap and age thresholds.

#### Scenario: Unhappy but still-useful player is considered for demotion
- **WHEN** the administrative sweep evaluates demoting a listed player from the main squad
- **THEN** the demotion is blocked unless a specific qualifying reason is found, even though the player carries a want-away status

### Requirement: A permanent senior promotion requires a credible playing role

For an outfield development player the club SHALL assess the proposed first-team role against distinct senior options using dated observations, the standard of opposition, the minutes observed and the coach's confidence. A short position group, a roster below its target size, an unassessed incumbent or previous emergency inclusion alone SHALL be insufficient to establish the player's readiness. If the role is still beyond him and a suitable development side exists, the club SHALL provide a route back to regular development football at its ordinary squad review. An administrative move due to age SHALL respect the available age-eligible sides.

#### Scenario: The squad drops below its target after a sale
- **WHEN** a team loses a striker, its only available prospect has limited U19 evidence, and an eligible development side can field him
- **THEN** the club retains his development placement, can borrow him for a genuine fixture shortage and continues to treat the senior role as open

#### Scenario: A prospect already on the senior roster
- **WHEN** a prospect carried for emergency cover has no continuing senior role after senior options recover and his development side can offer matches
- **THEN** the next squad review restores a development placement or regular assignments there, including in an existing simulation

#### Scenario: Sustained evidence earns a senior role
- **WHEN** a teenager's performances and the club's training observations support the receiving side's standard in an available role
- **THEN** he can earn permanent promotion even with older candidates at the club

### Requirement: The club acts on the opportunities a developing player receives

At the owner's review the club SHALL compare the intended role, any agreed coaching work and competitive opportunity with the work delivered, eligible starts or minutes, standard of opposition and the staff's confidence in the evidence. It SHALL distinguish a player who struggled when given the opportunity from one who could not play or whom the club failed to use. It SHALL choose an attainable next step and review point through the coach's existing plan, a suitable club side, a consented loan or an evidenced change of objective. A revised intention SHALL grant neither attribute gains nor automatic selection. Senior promotions, goalkeeper duties, loan terms and signed promises retain their existing sporting and eligibility checks.

#### Scenario: Fit but repeatedly omitted

- **WHEN** a fit development player with good training evidence receives little of the eligible competitive football planned for him and the incumbent still occupies the shirt
- **THEN** the club commits a feasible opportunity at his level or seeks a borrower offering better football, and his unused minutes alone do not mark him as a failed prospect
- **AND** if the loan produces no willing borrower or the player declines, he stays under the owner's plan with a viable interim placement or a dated reassessment

#### Scenario: The same number of minutes after injury

- **WHEN** another player misses the same fixtures through injury and returns with little new playing evidence
- **THEN** the club bases the milestone on the opportunities he could take, arranges an appropriate reassessment after recovery, and can arrange temporary cover while retaining his longer-term role

#### Scenario: A loan changes a real squad decision

- **WHEN** an owned loanee returns with sustained competitive starts at the required level and the named home role is available
- **THEN** the club considers him in the next allocation of that role and revises any overlapping outside search
- **AND** integration is evidenced by his subsequent eligible home appearances and minutes
