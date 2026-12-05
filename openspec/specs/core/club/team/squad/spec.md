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
