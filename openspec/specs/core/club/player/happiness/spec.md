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

### Requirement: A developing player can discuss his next opportunity with his manager

When a player has broken into the senior side and the opportunities that follow fall short of his sporting aims, he SHALL be able to ask his manager about the next step through a private talk. The manager SHALL be able to explain competition for a place, agree to attainable involvement, or agree to a specific block of coaching with a review date. The player's ambitions, prior minutes, current opportunities and trust SHALL affect his response. A reply that only invites him to compete SHALL create no guaranteed minutes. Repeated talks about the same unchanged opportunity SHALL respect the existing conversation cooldown.

#### Scenario: The next appearance is slow to come

- **WHEN** a young winger makes his first two appearances, remains available, and then repeatedly misses out while seeking more football
- **THEN** he can ask where he stands, hear the actual role his manager can offer and accept it or remain concerned

#### Scenario: An honest answer from the manager

- **WHEN** the winger asks for starts that the squad plan cannot support and his manager can offer only a chance to compete and a block of crossing work
- **THEN** the player can agree to the coaching alone, and only that undertaking comes due

### Requirement: The player reviews the football and coaching his manager delivered

For an agreed development commitment made in a private talk or when joining, the player SHALL review the agreed focus and amount of coached work actually received during the review period. He SHALL assess any promised starts or minute share against eligible fixtures over that period. Repeated eligible omissions SHALL count as missed opportunities. Injury, ineligibility and the absence of scheduled opportunities SHALL be accounted for separately. Evidence too thin for a verdict SHALL yield an inconclusive outcome. Delivery and a substantiated breach SHALL move trust and morale in their respective directions and inform a later conversation or offer. The same undertaking SHALL have one outcome across contract, loan and conversation records. A successor SHALL be able to discuss continuing or revising it with the player, with the original terms and speaker preserved.

#### Scenario: Coaching delivered, starts missed

- **WHEN** a winger receives the agreed crossing sessions but gets only late cameos across a sufficient run of eligible fixtures despite an agreed starting share
- **THEN** he judges the coaching kept even if his crossing rating stands still, can raise the missed starts with his manager and gives a later promise of starts from that speaker less weight

#### Scenario: A plan exists only on paper

- **WHEN** the player is fit through the review period and the staff repeatedly train without giving him the agreed work despite enough suitable training opportunities
- **THEN** the coaching promise is recorded as missed with its reason and the player's trust falls

#### Scenario: Injury leaves too little evidence

- **WHEN** injury or the schedule removes the opportunities required to judge the agreement
- **THEN** the review records insufficient evidence with a neutral trust outcome

#### Scenario: The borrower changes manager

- **WHEN** a borrowing manager leaves after making a development commitment and his successor proposes a different plan
- **THEN** the player can accept the change or hold the club to the original agreement, and reviewing the spell again on return applies each agreed undertaking's consequence once

### Requirement: The player weighs how he expects to settle and reacts to the move he experiences

Before a paid move, free signing or loan, the player SHALL be able to weigh the proposed role, tactical fit, working language, familiar teammates or coaches and support the destination can plausibly supply. After arrival, actual contact, language progress, coaching, role and opportunities SHALL influence settling in, confidence in the plan and initial playing readiness. The player and manager SHALL be able to act on a difficulty while the spell is in progress. How the club responds SHALL inform later talks about staying, extending the loan or moving on. A return or repeat loan SHALL take account of relationships and experience that still apply at that destination.

#### Scenario: The same player considers two unfamiliar clubs

- **WHEN** two borrowers offer similar wages and minutes but one has a former teammate, a role the player knows and a coach who speaks his working language
- **THEN** the player can prefer that destination, and a domestic move to an unfamiliar role and dressing room can also take time to settle

#### Scenario: Help after a difficult first month

- **WHEN** a new signing struggles to follow tactical instructions, and his manager pairs him with a suitable mentor and regularly trains him in the promised position
- **THEN** the work they actually do can improve his adjustment and readiness over subsequent weeks, and his next conversation reflects the support he received

#### Scenario: The promised welcome never happens

- **WHEN** a player raises an adjustment problem, the agreed support fails to materialise through eligible weeks and the club asks him to extend his loan
- **THEN** he can cite the unresolved problem, ask for a change or decline the extension, even if his promised minutes were delivered

#### Scenario: A return to familiar teammates

- **WHEN** a loanee returns to a parent where he already knows the language and several teammates but now faces a new manager and role
- **THEN** his adjustment reflects the relationships that remain and the tactical work still ahead, and his loan experience stays part of his career record

### Requirement: Ordinary manager assurances retain their subject and speaker through review

An assurance made through a squad-role announcement or a private talk SHALL remain attributable to its player, speaker when known, originating club or spell, subject, agreed period and terms. A reaffirmation SHALL preserve the original evidence window. A replacement agreed with the player SHALL identify the prior terms it supersedes. A commitment also represented by a signed pledge or loan SHALL have one review outcome for each distinct term.

The player's response and the later credibility of a comparable assurance SHALL use the actual subject, speaker and evidence. Starts, appearances, played position and delivered coaching work SHALL each be judged in their own units. Playing-time judgements SHALL respect the applicable opportunity, grace and sample rules. Insufficient evidence SHALL carry a neutral trust consequence. Reprocessing an outcome SHALL preserve its original attribution and total effect.

#### Scenario: Two promises settle on the same day

- **WHEN** one coach misses a playing-time promise and another fulfils a contract-review promise to the same player on the same day
- **THEN** the player can attribute each outcome to its speaker and subject, and each later review sees the corresponding experience

#### Scenario: An assurance is repeated mid-window

- **WHEN** a manager repeats an active assurance after several eligible omissions without agreeing new terms with the player
- **THEN** the original review date, baseline and the omissions already observed still count

#### Scenario: A legacy promise has no speaker

- **WHEN** a prior assurance with sufficient sporting evidence falls due without an identifiable speaker
- **THEN** the player can judge delivery and the outcome carries unknown authorship, with no personal credit or blame assigned to a named coach

### Requirement: Gratitude changes the response to a shortfall

Gratitude SHALL belong to the club that provided an opportunity. It SHALL raise the threshold for escalating routine dissatisfaction over minutes, pay or status for a sustained period and increase purposeful effort. The ordinary opportunity gate, owed matches, raw frustration, agreed terms, eligibility and trust verdicts SHALL remain measurable independently. The same incident SHALL receive patience once across complaints, mood escalation and requests. Serious breaches SHALL remain actionable.

#### Scenario: H01 Quietly waiting his turn

- **WHEN** an otherwise content, highly grateful cover signing and a comparable ordinary signing have the same judgeable minutes deficit that just triggers an ordinary complaint
- **THEN** the grateful player feels the same raw playing-time shortfall but holds back the complaint and escalation

#### Scenario: H02 Months of patience

- **WHEN** that moderate shortfall remains at the ordinary complaint threshold across the first six months with no serious breach and the role stays credible
- **THEN** a maximum-gratitude arrival continues to tolerate it after the usual arrival grace has ended and remains more engaged in appropriate practice

#### Scenario: H03 A modest first wage

- **WHEN** a rescued signing is still earning the modest wage he accepted and comparable colleagues earn somewhat more
- **THEN** he postpones a routine pay demand longer than a comparable arrival, while retaining his right to negotiate at renewal

#### Scenario: H04 Happy to start in the reserves

- **WHEN** a player who knowingly accepted a modest route spends the first planned block at that level and receives the agreed reviews
- **THEN** he can treat it as a chance to prove himself and tolerate his initial status without waiving future progression

#### Scenario: H05 The break finally comes

- **WHEN** a grateful reserve wins a sustained senior role on merit
- **THEN** his first aim changes from justifying the chance to keeping the role, and he can later seek recognition for the added responsibility

#### Scenario: H06 Season on the sidelines

- **WHEN** a fit player who was promised regular involvement is left out through a sufficient run of eligible fixtures
- **THEN** the broken pledge receives its ordinary verdict on schedule and he can challenge it despite gratitude

#### Scenario: H07 Patience runs out

- **WHEN** a rescued player has no explicit guarantee but suffers persistent severe eligible underuse with no viable route
- **THEN** the tolerance erodes enough to allow a complaint and, subject to normal persistence, a request to leave

#### Scenario: H08 Leaving on good terms

- **WHEN** the player outgrows the club that rescued him and gets a credible higher offer
- **THEN** gratitude can make him discuss timing or a renewal first but cannot veto an independently justified ambition

#### Scenario: H09 A new employer

- **WHEN** he moves on and encounters the same moderate shortfall elsewhere
- **THEN** the previous club's extra tolerance no longer applies and his past attachment can still inform a later reunion

### Requirement: Treatment can reinforce or exhaust goodwill

A player's response SHALL distinguish the club, the coach and the person who delivered help. Sustained treatment SHALL change his willingness to trust a plan, volunteer a concern or accept a later offer. The initial relief SHALL decline with security and time, and SHALL NOT refresh on an internal move, routine renewal or replay of an old event.

#### Scenario: H10 A coach stands by an injured recruit

- **WHEN** a club keeps its agreed support in place through a long absence and offers a realistic return when cleared
- **THEN** the player gives more weight to a renewal there and to the responsible coach's later guidance

#### Scenario: H11 A different man takes over

- **WHEN** the manager who helped the player leaves but the club continues the agreed work
- **THEN** the club retains its goodwill, the departing coach keeps personal credit and the successor has to earn his own

#### Scenario: H12 A public setback after private reassurance

- **WHEN** a manager privately backs a player and then repeatedly leaves him out without delivering or revising the stated plan
- **THEN** the discrepancy increases the player's need for an explanation and weakens the next comparable reassurance from that coach

#### Scenario: H13 A second chance honoured

- **WHEN** the coach acknowledges a missed opportunity, agrees a replacement and delivers it
- **THEN** the player regains some confidence in that coach without deleting the original missed undertaking

#### Scenario: H14 A player finally secure

- **WHEN** a grateful signing becomes established and renews on normal terms, then moves between squads
- **THEN** the initial tolerance declines towards ordinary levels without a second rescue effect and the player can assert his current expectations

### Requirement: The player distinguishes rest from losing his place

The player's view of his current starting role SHALL use eligible competitive first-team decisions, with a recorded reason for each omission. Friendlies, enforced absence and documented planned rest SHALL leave the estimate unchanged. A tactical omission or a rival winning the place SHALL count even if explained. A credible prior explanation and subsequent follow-through SHALL temper the personal grievance. Repeated exclusions beyond the agreed rest SHALL count as selection decisions. Explanations SHALL NOT erase eligible fixtures from the minutes owed or change signed terms.

The explanation SHALL distinguish poor form, tactical fit, a younger competitor, fitness protection, return from injury, agreed rest and suspension. Credible evidence of competition for a place SHALL allow different responses according to the player's outlook, including working to regain the place or seeking a move. Calendar days without fixtures SHALL NOT count as snubs.

#### Scenario: A successor gives the player a fresh start

- **WHEN** an excluded player requests a move solely because he lost his place and a new manager restores sustained meaningful starts
- **THEN** the player can withdraw the request on the new evidence without rewriting his history with the previous coach

#### Scenario: An established starter rests

- **WHEN** a starter misses a friendly, sits out on medical advice and then rests for a previously agreed rotation
- **THEN** his estimated starting role is unchanged and none of these decisions is treated as a tactical rejection
- **AND** the eligible rotation still contributes to a promise measured over all available competitive games

#### Scenario: A rival wins the shirt

- **WHEN** two otherwise comparable regulars are repeatedly left out for tactical reasons and only one receives an honest explanation followed by the promised reassessment
- **THEN** both register reduced standing and the explained decision causes less damage to trust, with the same measured playing shortfall

### Requirement: Personal trust follows the coach who earned it

Rapport, remembered assistance, disputes and testimony about a coach SHALL retain the identities of the people involved, the tenure and the underlying event. A player SHALL distinguish personal experience from a teammate's account and avoid counting the same incident twice. A change of manager SHALL preserve club goodwill and outstanding club obligations. Only relevant prior dealings or credible testimony about the incoming manager SHALL inform his initial personal standing.

#### Scenario: A new manager inherits a broken relationship

- **WHEN** a coach who repeatedly broke his word leaves and a successor with no history takes over
- **THEN** the old coach retains responsibility, the club's obligation survives and the successor begins without that personal penalty
- **AND** the successor can earn trust by agreeing and delivering a revised plan

#### Scenario: A former teammate vouches for the coach

- **WHEN** a teammate describes how the new manager protected him after mistakes and repeats the same story a week later
- **THEN** the account can inform the listener's expectations once and leaves his personal history with that manager unchanged

### Requirement: Each promised duty has its own test of delivery

An agreed football pledge SHALL state the responsible speaker and club, applicable squad, duty, competition or rounds when relevant, eligible opportunities, measure and review period. Reviews SHALL use actual service in that duty and the applicable opportunity and sample rules. Absent or insufficient opportunities SHALL leave a verdict inconclusive. An agreed replacement SHALL preserve prior evidence and record when new terms take effect. A unilateral role change SHALL NOT cancel the original pledge.

#### Scenario: A cup goalkeeper starts in the league

- **WHEN** the declared deputy is promised the domestic cup through the semi-final, starts four league games and is passed over for all eligible ties with sufficient evidence to judge
- **THEN** he has zero qualifying starts and the cup pledge is missed
- **AND** starting the final cannot repair it

#### Scenario: No eligible cup tie

- **WHEN** the club is eliminated before the deputy is cleared to play
- **THEN** his cup commitment is unobservable and causes no personal blame

#### Scenario: Rotation, youth and tactical commitments

- **WHEN** a prospect receives his agreed youth rotation minutes but remains in the youth squad through every promised senior audition and never plays the agreed tactical duty
- **THEN** the rotation agreement is met and the separate promises of a senior trial and tactical duty are missed when their evidence thresholds are reached

#### Scenario: A promise to consider the captaincy

- **WHEN** a player is offered consideration for the next vacancy and the manager evaluates him fairly but appoints another leader
- **THEN** the consideration is delivered and a separate promise of the appointment itself would remain unfulfilled

#### Scenario: A loan and the armband

- **WHEN** a club promises to seek a loan and separately promises captaincy, then actively pursues suitable borrowers and names someone else captain
- **THEN** the agreed search can be delivered without a completed move and a loan listing gives no captaincy credit
- **AND** an offer of vice-captaincy supersedes the original duty only if the player agrees
