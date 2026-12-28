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

### Requirement: Mentoring continues while partners work together

A mentoring pair SHALL remain eligible for repeated interactions while they share appropriate work. The club SHALL distinguish assignment, attended help, absence and completion. Each actual interaction SHALL count once toward the relationship, the mentor's coaching aim and any permitted development effect. Only Determination can change among visible skills through mentoring. Missed weeks SHALL give no credit. The club SHALL review prolonged inactivity and close completed or separated pairings, releasing both participants for reassignment.

Mentors SHALL have a recorded development objective and a review date. Repeated work on positioning, decision-making or preparation SHALL be able to change practice habits and tactical familiarity. Any resulting visible technical or tactical skill gains SHALL follow normal coaching and development limits.

#### Scenario: A midfielder teaches positioning

- **WHEN** a young midfielder repeatedly works on receiving under pressure with a trusted senior teammate
- **THEN** his role familiarity and choice of practice can change with the attended work and there is no immediate increase to his passing attribute

#### Scenario: An experienced player teaches a youngster

- **WHEN** a pair works together once in each of twelve weeks except two weeks missed through injury
- **THEN** ten interactions are recognised, the second attended week can satisfy a two-session aim and repeating a weekly review adds nothing
- **AND** the youngster gains no match minutes from mentoring

#### Scenario: The mentor leaves

- **WHEN** the senior player departs and another suitable mentor is available
- **THEN** the former pair stops accruing effects and the youngster can be paired again without erasing their history

### Requirement: The host squad includes its loanees

Social contact, chemistry, mentoring and standing SHALL include players training or playing with the squad regardless of ownership. Current influence SHALL depend on actual involvement. Parent and borrower SHALL retain distinct histories, with no simultaneous credit for the same contact.

#### Scenario: A borrowed starter settles

- **WHEN** a loanee shares training, matches and repeated conversations at the borrower
- **THEN** both he and his teammates can develop local bonds and affect host chemistry
- **AND** his parent records no shared sessions in his absence and the borrower stops accruing contact on return

### Requirement: Informal leaders influence their own groups

A squad SHALL recognise influential teammates beyond its appointed captains from sustained service, trust and support. Leaders SHALL be able to mediate a dispute or influence how teammates receive a decision according to the actual links involved. Loss of regular support SHALL be distinct from the later assessment of a sale and its sporting replacement. The same departure SHALL NOT generate duplicate grievances.

Influence SHALL distinguish tactical organisers, trusted veterans, academy representatives, prominent starters, mentors and emerging leaders wherever the squad provides evidence. A player can hold multiple responsibilities and the armband remains a separate appointment.

#### Scenario: A respected reserve leaves

- **WHEN** a respected veteran leaves a group of young players he regularly supported and an equally capable player fills the position
- **THEN** his former group loses that support and may need a new leader while unrelated players receive no automatic morale penalty
- **AND** matching his playing level satisfies the separate sporting replacement review

#### Scenario: A trusted teammate intervenes

- **WHEN** an informal leader trusted by both parties helps resolve a selection dispute
- **THEN** the relationship can improve more than after the same intervention by an unfamiliar teammate without changing the minutes owed
