# core/club/staff/perception Specification

## Purpose
The perception capability supplies every staff-observable read of a player —
assessed current ability, development ceiling and biased impressions — built only
from evidence a coach could actually see.

## Requirements

### Requirement: Staff perception classifies a player's current level from observable evidence, not hidden ability

For a given role and date the staff assessment SHALL express the player's demonstrated level, recent form, expected development and the confidence supported for each. It SHALL use only records available to the observer by that date. Club coaches can use witnessed or reported work in their own training group, match performances, and the player's record across spells. A visiting scout's match assessment SHALL use accessible past match performances and what the scout has seen in covered fixtures. For an invited loan assessment the visiting club SHALL also be able to form a provisional opinion for the proposed duty from relevant work its observer witnesses in a specifically authorised future training session. The visitor SHALL have no access to the owner's grades, other sessions or private reports. Playing position, opposition, competition standard, recency, actual minutes and extent of coverage SHALL qualify that evidence. Appearances and experience SHALL inform how well a player has demonstrated he can play at a standard.

Ratings for particular duties SHALL reflect what the player had an opportunity to do. A quiet spell with no relevant chances to act SHALL add little evidence about that duty. Match volume SHALL increase the confidence supported by a record without by itself proving superiority. A projection of development SHALL need evidence of progress over time. Missing minutes, missing event detail and a training session a player missed SHALL be distinguishable from a poor performance. Without supporting evidence the respective assessment SHALL be unknown. In every case, changing stored current ability, potential ability, raw skill ratings or an aggregate reconstructed from those ratings while holding observations fixed SHALL leave the assessment unchanged.

The visiting club SHALL keep the source, observer, player, duty and session date with its own assessment. A drill alone SHALL support at most a provisional level for that loan role. It SHALL confer no public rating, match experience, established senior record or growth forecast. Independent competitive evidence for the same duty SHALL carry more weight. A second reading of the same work SHALL add no confidence.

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

#### Scenario: An invited scout watches a goalkeeper

- **WHEN** a listed goalkeeper with no match record completes a relevant drill after the owner has arranged for a named scout to attend
- **THEN** the visiting club can form a tentative opinion in goal with limited confidence and the observation's actual date
- **AND** a second club with no observer, the public record and the player's appearance totals remain unchanged

#### Scenario: The visit supplies no relevant evidence

- **WHEN** the player misses the session, only does recovery work or completes no drill relevant to the question the scout came to answer
- **THEN** the club gains no evidence for that duty and the absence supplies no negative grade

#### Scenario: A repeat visit and an independent match

- **WHEN** staff review the same witnessed drill twice and later see the keeper struggle repeatedly in competitive matches
- **THEN** the drill counts once, the competitive record can lower the assessment and the earlier opinion retains its source and date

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

### Requirement: Ability measures demonstrated performance on one worldwide senior scale

Ability SHALL estimate the senior level a player can sustain in the assessed role today. The same football SHALL have the same meaning across clubs, squad labels and seasons for the same observer. Sustained exceptional performances against strong senior opposition SHALL be able to establish world-class Ability. A club name, squad rank, reputation, minutes alone or isolated outstanding event SHALL be insufficient. Evidence from youth football, friendlies and training SHALL reflect how well it transfers to senior competition.

The assessment SHALL distinguish duties using observable actions and opportunities, minutes, competition and opposition. A goalkeeper with no shots to face or a defender with no duels SHALL receive no evidence about those particular skills from those events. Missing details SHALL limit confidence. Hidden ability, hidden potential, raw skills and aggregates of those skills SHALL have no influence with observable football held fixed.

#### Scenario: An ordinary player and a standout play in the same league

- **WHEN** a striker repeatedly gets shots on target and scores against strong senior opponents while a teammate has comparable minutes and passing but consistently offers little threat despite similar chances
- **THEN** the former earns a higher attacking assessment and can reach the world-class range while the latter remains below it

#### Scenario: A player changes squads without playing

- **WHEN** only a player's squad label, current employer or the strength of his teammates changes and the observer, role, time and available evidence stay fixed
- **THEN** his current and projected senior levels stay the same

#### Scenario: Similar grades in different competitions

- **WHEN** comparable role performances with similar grades are sustained against elite senior opponents and against age-group opponents
- **THEN** the senior record supports a higher current senior level, and the youth record still distinguishes the stronger and weaker performers in that competition

#### Scenario: Role evidence amid missing detail

- **WHEN** two keepers face comparable shots over several matches and one consistently saves more, while a third faces no shots
- **THEN** the better stopper rates higher for shot stopping and the third remains untested for it
- **AND** changing only hidden player ratings or the engine’s aggregate squad skills leaves the assessments unchanged

### Requirement: Potential forecasts an attainable senior peak independently of current readiness

Potential SHALL estimate the highest senior level the observer reasonably expects the player to sustain from now on. A supported projection SHALL use progress across distinct periods, role performance, difficulty of the football and evidence of adapting to greater demands. Development stage and the observer's judgement of youth SHALL temper the forecast. Age, membership of a youth team and a single performance SHALL NOT establish growth. A known projection SHALL be at least that observer's current level with its own confidence. An unsupported forecast SHALL remain missing from evidence-based decisions. A coach's provisional first impression SHALL remain distinguishable from a supported forecast.

#### Scenario: Two prospects with similar readiness

- **WHEN** two young players finish at similar current levels but one shows sustained rapid improvement and repeats it in progressively harder fixtures while the other has been steady against the same opposition
- **THEN** the improver receives the higher projection and can have exceptional senior Potential while still well below that level today

#### Scenario: A false sign of progress

- **WHEN** a player's grades rise only after moving to much easier fixtures, or after a single exceptional cameo
- **THEN** the change alone earns no established upgrade to his projected senior peak

#### Scenario: A veteran and a late improver

- **WHEN** a veteran sustains a well documented plateau while another player of the same age shows sustained progress at comparable or higher difficulty
- **THEN** the veteran can have Potential equal to Ability and the later improver can earn a higher projection despite his age

### Requirement: Each observer reassesses the player as evidence changes

An assessment SHALL be reproducible for a given observer, player, role, date and evidence. Observers SHALL be able to differ because of how they value conflicting role evidence, recent form and likely development. Judging ability and potential, experience with young players, familiarity and independent coverage SHALL affect reliability. A coach's private knowledge SHALL stay with that coach except for reports available to the relevant staff. The public assessment SHALL use the accessible playing record alone.

New or corrected evidence SHALL affect the next assessment for which it is available. Sustained improvement and decline SHALL be able to revise either estimate up or down. A short reversal SHALL affect form more than an established level. Inactivity SHALL reduce certainty without adding poor performances. Repeated reads, duplicate evidence and future observations SHALL add no weight. Previously filed decisions SHALL retain their evidence and time.

#### Scenario: Different opinions with the same evidence

- **WHEN** two equally informed coaches differ in how they value ball progression versus defensive reliability and assess a player with conflicting evidence in that role
- **THEN** their assessments can differ even with the same judging accuracy
- **AND** each coach reproduces his own assessment on repeated reads

#### Scenario: Private work and a change of coach

- **WHEN** a player improves in training and a new manager later takes charge
- **THEN** the responsible staff can revise their assessment, the new manager uses only his own knowledge and accessible reports, and an external scout and the public see no change from those sessions

#### Scenario: The improved player loses ground

- **WHEN** a sustained improvement against comparable opponents is followed by one poor game and later a prolonged decline
- **THEN** Ability and Potential can rise on the improvement, the one poor game affects form more than established Ability, and both ratings can fall after sustained decline
- **AND** the later projection stays at or above the revised Ability, even when both fall below the prior projection

#### Scenario: Evidence is corrected and later goes stale

- **WHEN** an appearance is corrected on the same simulated day, duplicated at season rollover and followed by a long absence
- **THEN** the next assessment uses the corrected appearance exactly once, confidence can fade during the absence, and later results do not alter an earlier filed opinion
