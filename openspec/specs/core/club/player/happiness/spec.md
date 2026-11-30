# core/club/player/happiness Specification

## Purpose
Beyond the `types/*` children, this directory's own files derive a player's
own career expectation and compute the weekly morale-factor processing
(playing-time frustration, club fit, coach credibility) that feeds his mood.

## Requirements

### Requirement: A player's career expectation can diverge from his assigned squad status
A player SHALL form his own belief about the playing-time share he deserves from his club-assigned squad label, his level-adjusted match-experience history, and his ambition — and this belief SHALL only ever raise his expected share above the club's own label, never lower it.

#### Scenario: Ambitious player outperforms his backup label
- **WHEN** a player labelled as backup has banked a full season of starts on loan and carries high ambition
- **THEN** his personally expected start share is computed above the club's backup-derived baseline, while a player with low ambition and the same history expects no more than the club's baseline implies

### Requirement: The playing-time morale factor shares the complaint gate
The weekly playing-time morale factor SHALL read neutral whenever the match-opportunity gate says the player's
minutes cannot be judged yet. That covers four cases:
- no eligible official matches since he joined;
- still inside the post-transfer hard grace window;
- below his squad status's minimum match sample;
- labelled NotNeeded.

This SHALL be the same gate that governs playing-time complaints, playing-time events and broken playing-time
promises.

#### Scenario: A frozen-out player is neutral about minutes
- **WHEN** a player labelled NotNeeded has sat out twenty eligible official matches
- **THEN** his playing-time factor is zero
- **AND** his wish to leave is carried by other signals, not by a minutes grievance

#### Scenario: A backup below his sample is neutral
- **WHEN** a backup has had fewer eligible official matches than a backup's minimum match sample
- **THEN** his playing-time factor is zero

### Requirement: Playing-time frustration grows with the matches a player is owed
When a player's involvement falls short of the share he expects, his frustration SHALL grow with the number of
matches he is owed. Matches owed are his expected start share multiplied by the eligible matches, less his weighted
involvement. Every squad status SHALL share one patience curve:
- a few owed matches are shrugged off;
- beyond that, frustration builds;
- it saturates at the factor's floor.

A squad status SHALL affect frustration only through the share it leads the player to expect, never through a
status-specific severity.

#### Scenario: A benched key player complains
- **WHEN** a key player past the grace window has been left out of all ten eligible official matches
- **THEN** his playing-time factor is at or below the playing-time complaint threshold

#### Scenario: An unused backup is restless, not aggrieved, early on
- **WHEN** a mid-career backup at full ability weighting has had no involvement in twenty eligible official matches
- **THEN** his playing-time factor is negative but above the major-concern band
- **AND** it is clearly milder than the benched key player's

#### Scenario: A barren season hardens a backup's grievance
- **WHEN** a young, ambitious backup has had no involvement across a full season of eligible official matches
- **THEN** his playing-time factor reaches the playing-time complaint threshold

#### Scenario: The same deficit brings the same frustration
- **WHEN** two players with the same ability weighting and career stake are owed the same number of matches under
  different squad statuses
- **THEN** their playing-time factors are equal

### Requirement: How much minutes matter scales with career stake
The magnitude of playing-time frustration SHALL scale continuously with the player's career stake. The stake rises
with the prime years he has left and with his ambition. It falls as his career winds down, with no age step. A veteran
SHALL still feel some frustration when he is owed matches.

#### Scenario: A young ambitious player against a veteran
- **WHEN** an ambitious 23-year-old and a 35-year-old are owed the same number of matches under the same squad
  status
- **THEN** the younger player's frustration is the larger
- **AND** the veteran's playing-time factor is still negative

#### Scenario: No birthday cliff
- **WHEN** a player turns 31
- **THEN** his career stake, and so his frustration for the same owed matches, changes by no more than the continuous
  drift of one day

### Requirement: Concern over a sold player waits for the club's answer
When a club sells a player who mattered to it, his ambitious and senior team-mates SHALL NOT react on the day of the
sale. The club SHALL be given a period of grace, which ends when the transfer window closes or after a few weeks,
whichever comes first. At its end each such team-mate SHALL judge what the club did:
- concern, when nobody at or near the departed player's level holds his shirt, by promotion or by signing;
- no reaction, when the shirt is held at about his level;
- encouragement, when the player who came in is clearly better.

How much a departure matters SHALL be read from the player's importance to this club, his planned role and the share
of football he was taking, on one continuous scale. It SHALL NOT be read from his fame alone: a small club feels the
loss of its best player, and a great club does not feel the loss of a reserve, however well known.

#### Scenario: Sold and replaced within the window
- **WHEN** a club sells its first-choice striker and signs a striker of similar level two weeks later
- **THEN** no team-mate records concern about the sale

#### Scenario: Sold and not replaced
- **WHEN** the window closes with the shirt held by a player well below the departed striker's level
- **THEN** ambitious and senior team-mates record concern, naming the sale

#### Scenario: The heir steps up
- **WHEN** the shirt is taken by a young player the staff perceive at the departed player's level
- **THEN** no team-mate records concern

#### Scenario: A small club's best player
- **WHEN** a lower-division club sells the player its team was built around, unknown outside his country
- **THEN** his team-mates judge the sale as they would a famous player's at a great club

#### Scenario: A famous reserve
- **WHEN** a great club sells a well-known player who was planned as cover
- **THEN** no team-mate reacts

### Requirement: The player's experience of a loan informs his trust in the borrower

A loanee SHALL assess the agreed role against his starts and competitive minutes over eligible fixtures at that borrower. Any explicit appearance clause SHALL also be assessed on its own appearance count. A series of short substitute appearances can fulfil an appearance clause while leaving a regular-role expectation unmet. The playing-time grace period, minimum sample and patience curve SHALL govern concerns. The player's reaction to the same shortfall SHALL reflect his career stake. Sustained delivery or shortfall SHALL inform his trust in a subsequent role offered by that borrower, including a subsequent loan or optional permanent offer. Trust learned from one spell SHALL survive the return and SHALL be applied once to that sporting promise.

#### Scenario: A kept promise earns credibility

- **WHEN** a borrower gives a loanee the regular football it promised across a sufficient eligible sample and later offers him comparable terms again
- **THEN** he regards its playing-time promise more favourably than an otherwise identical promise from a borrower that persistently underused him

#### Scenario: Five-minute cameos meet only the appearance clause

- **WHEN** a player promised a regular role reaches his numerical appearance target through brief substitutions and has persistently fallen short of his promised involvement
- **THEN** the appearances are credited, and the role shortfall can cause frustration and a request for a review or recall under the loan terms

#### Scenario: A break in the schedule is neutral

- **WHEN** an injured or ineligible loanee accrues no eligible fixtures during the assessment period, or a new arrival has yet to clear the ordinary grace and sample checks
- **THEN** that period creates no minutes grievance, loss of trust or underuse-driven recall

#### Scenario: One disagreement across a return

- **WHEN** a spell with a recorded broken promise closes and its return is processed again
- **THEN** the borrower-specific experience survives the change of club and the same episode causes no duplicate penalty

### Requirement: A player remembers what persuaded him to join

The player SHALL remember a signed personal pitch by speaker, club, content, competition or role, and review date. A starting role SHALL be judged on eligible starts and the agreed period. A positional promise SHALL be judged on actual assignments when the player could play. Being invited to compete for a place SHALL create no expectation of guaranteed starts. A title challenge SHALL be judged on meaningful contention as the agreed campaign develops. Sharing the lead on opening day alone SHALL provide insufficient evidence. An explicit title-winning claim SHALL be judged on the recorded winner. His response SHALL reflect the importance he attached to the claim, its credibility when he heard it and subsequent circumstances. The player's record SHALL explain a kept, missed, withdrawn, renegotiated or unobservable promise. One outcome SHALL update trust once.

#### Scenario: The club finishes second on the last day

- **WHEN** a club stays in contention until the final fixture and finishes second
- **THEN** a player promised a title challenge can consider the pledge fulfilled, while a player explicitly promised the championship can be disappointed and trust the coach less

#### Scenario: Minutes mattered more than a medal

- **WHEN** the club wins the title but regularly omits a fit player whose reason for signing was the promised starting shirt
- **THEN** the title is recorded and his unmet personal commitment can still cause a grievance

#### Scenario: A coach leaves before or during the promise

- **WHEN** a manager who approached the player departs
- **THEN** an unsigned player can reconsider and a signed player remembers who spoke and what happened under each manager, without attributing the predecessor's words to the successor

#### Scenario: Minutes outside the promised position

- **WHEN** a player who signed to return to the wing regularly plays at full-back again and asks about the role
- **THEN** a string of starts fulfils any agreed involvement but can leave a positional grievance, and the player can accept a revised role or remember the original pledge
