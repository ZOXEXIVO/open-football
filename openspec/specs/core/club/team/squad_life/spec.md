# core/club/team/squad_life Specification

## Purpose
Squad life owns the ongoing membership state of a team's squad — captaincy, mentorship, chemistry, social standing and the monthly squad-status label each player carries — as the baseline other domains read rather than re-deriving.

## Requirements

### Requirement: Assigned squad status is a rank-derived baseline, never lowered by a player's own belief

The monthly squad review SHALL rank players within their position group on observed role performances available to the club at the review date. The assigned label SHALL remain a floor for the player's own playing-time expectations. The review SHALL preserve signing promises and recognize proven loan spells. An unassessed player SHALL keep his existing role and remain protected against automatic disposal.

#### Scenario: Ambitious player outperforms his backup label
- **WHEN** a player labelled as backup has banked a full season of starts on loan and carries high ambition
- **THEN** his personally expected start share is computed above the club's backup-derived baseline, while a player with low ambition and the same history expects no more than the club's baseline implies

#### Scenario: An unassessed player comes up for review

- **WHEN** a player has a promised role and the club has insufficient performances to rank him
- **THEN** the promise and his existing role are preserved and changing his hidden abilities cannot lower his standing

### Requirement: A newcomer's arrival status comes from the monthly squad-status ranking

The club SHALL use the same observed position-group ranking and club-level ceiling to project the role in a signing offer and to assign it at the next monthly review. A candidate without a supporting performance record SHALL have an unassessed projection.

#### Scenario: The projection matches the first monthly pass

- **WHEN** a player signs after being projected as a backup and the recorded football and position group stay the same
- **THEN** the next monthly review assigns the backup role even if his raw skills or hidden abilities have changed

#### Scenario: A goalkeeper beyond the backup slots projects as not needed

- **WHEN** observed role performances place an assessed goalkeeper fourth in a group that already holds three goalkeepers
- **THEN** his projected arrival status is NotNeeded
