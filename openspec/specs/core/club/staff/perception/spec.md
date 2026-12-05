# core/club/staff/perception Specification

## Purpose
The perception capability supplies every staff-observable read of a player —
assessed current ability, development ceiling and biased impressions — built only
from evidence a coach could actually see.

## Requirements

### Requirement: Staff perception classifies a player's current level from observable evidence, not hidden ability

For a given role and date the staff assessment SHALL express the player's demonstrated level, recent form, expected development and the confidence supported for each. It SHALL use only records available to the observer by that date. Club coaches can use witnessed or reported work in their own training group, match performances, and the player's record across spells. A visiting scout's playing assessment SHALL use accessible past match performances and what the scout has seen in covered fixtures. Playing position, opposition, competition standard, recency, actual minutes and extent of coverage SHALL qualify that evidence. Appearances and experience SHALL inform how well a player has demonstrated he can play at a standard.

Ratings for particular duties SHALL reflect what the player had an opportunity to do. A quiet spell with no relevant chances to act SHALL add little evidence about that duty. Match volume SHALL increase the confidence supported by a record without by itself proving superiority. A projection of development SHALL need evidence of progress over time. Missing minutes, missing event detail and a training session a player missed SHALL be distinguishable from a poor performance. Without supporting evidence the respective assessment SHALL be unknown. In every case, changing stored current ability, potential ability, raw skill ratings or an aggregate reconstructed from those ratings while holding observations fixed SHALL leave the assessment unchanged.

#### Scenario: Early-season player with a thin match sample

- **WHEN** a teenager has yet to play for the first team but has repeatedly delivered in reserve matches and first-team training
- **THEN** his coach can form a tentative opinion for that role from those sessions and matches and can distinguish it from proven performance at senior level
- **AND** an observer with no record of his football has no assessment

#### Scenario: An outside scout cannot see the selling club's training

- **WHEN** only the player's private training performances improve and his club receives those reports
- **THEN** the home coach can revise his view and an outside scout with the same match evidence as before gives the same report

#### Scenario: Form and track record tell different stories

- **WHEN** an established midfielder has three poor games after a long run of good performances at the same standard
- **THEN** his recent-form assessment falls and the longer record continues to count toward his established level
- **AND** a promising debut in that shirt contributes less certainty than a run of full matches

#### Scenario: A late improver

- **WHEN** a player begins regularly creating chances against stronger opposition after a season in which he rarely did so
- **THEN** an observer with both sets of performances can revise the development projection upwards even if the stored potential stays fixed

### Requirement: Staff perceive a player's state of mind from observable evidence
A staff member's view of a player's state of mind (how assured he is at a standard, how confident and how nervous he
is) SHALL be built only from evidence the staff member could observe:
- his errors;
- his willingness to act, such as claims attempted, risks taken and passes played forward;
- his match ratings;
- where and how much he has been playing.

The view SHALL NOT read the player's assurance, self-belief, morale or nerves directly:
- **Judgement:** its accuracy SHALL improve with the staff member's judgement and with the number of observations.
- **Determinism:** its noise SHALL be deterministic for a given staff member, player and week.
- **Silence:** with no observations to go on, the view SHALL be silent (zero confidence) rather than a confident
  neutral reading.

#### Scenario: A better judge reads him more accurately
- **WHEN** two staff members with different judgement observe the same player over the same matches
- **THEN** the better judge's perception of his state of mind is, on average over many players, closer to the
  player's actual state

#### Scenario: Nothing seen, nothing claimed
- **WHEN** a staff member has no observations of a player who has not played in the period
- **THEN** his perception of that player's state of mind reports zero confidence

#### Scenario: Errors are noticed
- **WHEN** a keeper makes errors leading to goals in consecutive matches
- **THEN** the staff's perceived confidence of that keeper falls

### Requirement: Coaches and scouts form stable individual judgements

Judging ability, judging potential, work with youngsters, familiarity and individual tendencies SHALL affect how an observer interprets evidence. Conflicting displays SHALL allow two observers to reach different opinions. More relevant, independent observations and greater judging skill SHALL improve the reliability of estimates across comparable cases when assessed against subsequent performances. The same observer reading the same evidence at the same simulated time SHALL return the same opinion, including after a repeated evaluation. A decision SHALL keep its original evidence and time.

#### Scenario: Two observers agree about the match and disagree about the player

- **WHEN** a risk-tolerant youth coach and a cautious coach consider the same midfielder’s recent strong displays and sparse senior record
- **THEN** they can record different readiness judgements while attributing them to the same minutes and performances
- **AND** opening either assessment again reproduces that observer’s opinion

#### Scenario: A coach moves clubs

- **WHEN** a coach who watched the player leaves and his successor has only the club's filed records
- **THEN** the successor can use the filed records with his own judgement, and the departed coach's private observations retain their original attribution

#### Scenario: An untested part of the role

- **WHEN** a centre-back completes a match in which his side dominates possession and he faces no recorded aerial challenges
- **THEN** the scout can credit his observed passing and leaves his aerial defending untested

#### Scenario: The strongest teenager in a youth game

- **WHEN** a teenager repeatedly wins physical contests against younger opponents, with no evidence of improvement or exposure at the intended senior standard
- **THEN** staff can credit the contests he won and keep their projection to senior football uncertain
