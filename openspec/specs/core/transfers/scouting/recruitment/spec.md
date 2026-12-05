# core/transfers/scouting/recruitment Specification

## Purpose
Runs the recruitment department's scouting effort: which of a club's open requests get a scout first, and how accurately a scout can judge a player given his skill and the market he is working in.

## Requirements

### Requirement: Scout assignment prioritizes a club's own open requests before general discovery
The system SHALL assign scouts to a club's open transfer requests first, ordered by request priority (critical before important before optional), before allocating scouts to opportunistic or general-discovery watching.

#### Scenario: Critical request gets first scout
- **WHEN** a club has one critical and one optional open transfer request and only one scout available to assign this pass
- **THEN** the scout is assigned to the critical request

### Requirement: Scout observation accuracy improves with skill and degrades in unfamiliar foreign markets

A scout's judging skill, familiarity with the standard of football, and the amount and variety of evidence SHALL govern the uncertainty of his assessment. Observations from unfamiliar foreign markets SHALL start with greater uncertainty on otherwise equal coverage. Better judges SHALL be better calibrated against later role performances across comparable cases. Even experienced scouts SHALL retain some uncertainty. Reports, meeting votes and recommendations SHALL distinguish the player’s demonstrated level, projected development, duty fit, confidence and a material outstanding question where evidence is incomplete.

#### Scenario: Foreign-market assessment is less accurate

- **WHEN** a scout first assesses otherwise comparable records from a familiar market and a foreign market he seldom covers
- **THEN** his assessment in the unfamiliar market carries a wider uncertainty range, and further relevant viewings can narrow it

#### Scenario: Two opinions on the same ninety minutes

- **WHEN** two scouts file differing opinions of one player from the same fixture and the weekly meeting reviews both
- **THEN** the meeting can consider both observations while counting one distinct match of player exposure
- **AND** rereading the file or retrying the same visit creates no extra confidence, minutes or votes

#### Scenario: Disagreement earns a second visit

- **WHEN** one scout recommends signing and a second doubts the player's ability in the requested duty after seeing him in a different tactical role
- **THEN** the recruitment meeting can keep monitoring with a specific question for the next covered fixture, and any subsequent promotion retains the original request and dated reports

### Requirement: The recruitment meeting acts on how far the move can go
The system SHALL let a recruitment meeting promote a player to a shortlist only when the gate reads the move as "may be shortlisted", and SHALL let it open a negotiation only when the gate reads it as "may open negotiation". The meeting SHALL read what the department last concluded about him: the stage the move reached, and what stopped it.

A vote the gate does not allow SHALL leave the file as it is, to be watched further.

#### Scenario: A well-rated player his club will not release
- **WHEN** the meeting's votes would promote a player whose move reaches "may be privately scouted" and no further, because his club would not release him
- **THEN** he is not put on a shortlist, and his file stays open

#### Scenario: A critical need does not open talks the gate would refuse
- **WHEN** a critical request and a strong consensus would open a negotiation for a player whose fee is beyond what the club can reach
- **THEN** no negotiation is opened
