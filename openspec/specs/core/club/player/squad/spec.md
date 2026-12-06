# core/club/player/squad Specification

## Purpose
Owns a player's squad-facing identity — his pathway stage and his set of status flags (listed, requested, unhappy, loan-listed, and the rest) that other modules read rather than mutate directly.

## Requirements

### Requirement: Signed players advertise availability through a fixed status set
A player SHALL carry a fixed, recognised set of availability statuses (transfer-listed, requested, unhappy, loan-listed) as the only statuses that mark him market-available, held as single-instance flags a reader can check without re-deriving availability from other state.

#### Scenario: Player re-affirmed as already listed
- **WHEN** a status the player already carries is added again
- **THEN** the add is a no-op and the original start date of the continuous spell is preserved, so "how long has he been listed" stays accurate

### Requirement: The owner holds one intention for each player across windows

During each spell of permanent ownership the club SHALL keep the reason it acquired or brought through the player, his present job, the future it currently intends for him, and the next decision it needs to make. The intention SHALL identify a season, window or contract decision date, a football or market condition the club can observe, and the role or person affected where a handover is intended. A club SHALL be able to retain a cornerstone, groom a successor, develop a player for sale, keep a veteran through a handover, or plan an orderly exit. An unresolved assessment SHALL carry a next observation and review date.

#### Scenario: An academy player needs another season

- **WHEN** a club graduates a midfielder it believes could take an incumbent's shirt next season, but his evidence is from youth football
- **THEN** his plan identifies the shirt, his development placement, the higher-standard football the staff need to see and when they will review it
- **AND** opening a new window preserves the objective without declaring him ready for the shirt

#### Scenario: An existing squad has no recorded acquisition case

- **WHEN** the club first evaluates a contracted player whose signing purpose or fee was never recorded
- **THEN** it forms a current intention from his contract, observed football and squad role, leaves unknown historical terms unknown, and preserves his tenure, protection already served and commitments

#### Scenario: A loan and a subsequent purchase

- **WHEN** a player goes on loan, changes borrower or returns to the parent
- **THEN** the same ownership plan continues and the borrower's playing-time agreement applies to its spell
- **AND** a later permanent purchase, including a buyout, closes the former ownership plan once and starts one from the acquiring club's terms

### Requirement: A change of intention is attributable to a change in evidence

The owner SHALL revisit the intention on its due review and before a decision affected by a material change in football, availability, contract, succession, funding or the player's expressed wishes. It SHALL retain the previous objective, the new objective, the date and the decisive evidence when the intention changes. Routine reviews on the same facts SHALL preserve the effective date, accrued opportunities, signed terms and pending actions. Reviewers SHALL use dated staff observations, eligible competitive football, known commitments and credible market information. Hidden ability and potential SHALL have no effect when that evidence is held fixed.

#### Scenario: A resale signing earns the starting job at home

- **WHEN** a player acquired for resale sustains first-team performances at the required standard and the home shirt opens
- **THEN** the owner can revise his future to continued first-team service, identify the evidence for that decision and use it in the next recruitment and contract reviews
- **AND** the original resale case remains available for comparison with the outcome

#### Scenario: A manager changes between reviews

- **WHEN** a new manager takes over just before a window
- **THEN** he can reassess a player's tactical role and the club can revise its intention if the football case changes, while the original mandate and agreed commitments remain attributable to their authors
- **AND** repeating the review on identical evidence produces no further transition, offer, listing or promise

### Requirement: A developing player's first review preserves uncertainty

When a club first reviews an owned development player, it SHALL use the player's role, relevant playing history and available staff observations. If those facts give the club too little evidence to decide his future, the club SHALL keep him under assessment, identify the football it needs to observe and set a review date. Playing for a B, Second or Reserve side and falling below the first team's promotion standard SHALL each be insufficient grounds for a sale decision. The player's contract type SHALL NOT determine whether his development counts.

#### Scenario: An unassessed teenager plays for a senior second team

- **WHEN** a 19-year-old second-team striker on full-time terms has a role at that level and the club lacks reliable evidence of his playing level or development ceiling
- **THEN** the club keeps a development or assessment plan with a dated review and he remains eligible for renewal
- **AND** the same evidence in an age-group side also leaves him eligible

#### Scenario: The club has enough evidence to move a player on

- **WHEN** reliable observations, opportunities already given and available positional cover establish that a player has no continuing role
- **THEN** the club can plan an exit and allow his deal to expire, including for a young player in the same squad as players it retains

#### Scenario: The next review still has little evidence

- **WHEN** the owner reviews the same player again with no new football or change of circumstances
- **THEN** the absence of new observations alone cannot turn his assessment into an instruction to sell
