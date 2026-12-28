# core/club/team/training Specification

## Purpose
Defines when a club's squad trains and how the weekly training plan reads the fixture calendar: no training on match
days, and lighter plans only in genuinely congested weeks.

## Requirements

### Requirement: No training session runs on a match day

A club's plan for a date SHALL contain no sessions when that date is its next fixture. It SHALL also contain no
sessions when that date is its previous fixture, because the league plays before the clubs train.

#### Scenario: The day's match is already played
- **WHEN** a club plans its day after today's match has been filed as its previous fixture
- **THEN** today's plan has no sessions

### Requirement: Congestion is two competitive fixtures in the week around today

A week SHALL count as congested when the club has two or more competitive fixtures, played or upcoming, within three
days either side of today. When the league-side fixture window has not been written yet, the fallback count SHALL be
matches in the last seven days.

#### Scenario: One match a week
- **WHEN** a club plays only on Saturdays
- **THEN** no day of the season is planned as a double-match week

#### Scenario: A midweek fixture
- **WHEN** a club plays Saturday, Wednesday and Saturday
- **THEN** the days around the midweek fixture are planned as a double-match week

### Requirement: Each position unit practises its own craft

On every training day that is not the day after a match, a club's plan SHALL give each unit a session of its own
craft:
- keepers: goalkeeping;
- defenders: tackling, marking, heading and positioning;
- midfielders: passing, ball control or decision making;
- attackers: shooting, for every attacking position.

Wide players of any unit SHALL practise crossing at least once a week. Team sessions (shape, pressing, transition, set
pieces, match preparation, recovery) SHALL stay for the whole squad.

#### Scenario: A keeper's one-match week
- **WHEN** a club plays only on Saturdays
- **THEN** a keeper attends at least four goalkeeping sessions in the week

#### Scenario: A defender's one-match week
- **WHEN** a club plays only on Saturdays
- **THEN** a centre-back attends at least two sessions that practise tackling and marking

#### Scenario: A winger's one-match week
- **WHEN** a club plays only on Saturdays
- **THEN** a winger attends at least one shooting session and at least one crossing session

#### Scenario: A congested week still has unit work
- **WHEN** a club plays Saturday, Wednesday and Saturday
- **THEN** every unit has at least one session of its own craft between the three matches

### Requirement: No attribute a position relies on goes unpractised

Over any two weeks of an ordinary season, a player SHALL attend at least one session that practises each attribute his
position's ability scoring gives real weight to. In season, when the week is not congested, the plan SHALL hold one
session of strength or agility work, and speed work SHALL practise acceleration as well as pace.

#### Scenario: Every position, every relied-on attribute
- **WHEN** the plan for two ordinary one-match weeks is read for a player of each exact position
- **THEN** every attribute his position's scoring weights above the mean weight appears in a session he attends

#### Scenario: Strength in season
- **WHEN** a club plays only on Saturdays in mid-season
- **THEN** the week holds one strength or agility session

### Requirement: A session reports its work and does not change attributes

For each participant a session SHALL report the repetitions it gave each attribute and their quality: the coach who
took him, the facility, how well he executed the session, the squad's chemistry and his bond with the coach.
Repetitions SHALL rise with intensity and duration, less than in proportion. The report SHALL NOT depend on the
player's age or potential, and the session SHALL NOT change any attribute itself.

A session SHALL keep deciding its fatigue cost, physical load, injury risk, readiness gain and morale effect.

#### Scenario: The same session for a boy and a veteran
- **WHEN** an 18-year-old and a 33-year-old execute the same session equally well under the same coach
- **THEN** the work reported for them is the same, and what each gains from it is decided by his own development

#### Scenario: A double-length session does not teach double
- **WHEN** the same session runs for 45 minutes and for 90 minutes
- **THEN** the longer one reports more repetitions, and fewer than twice as many

### Requirement: A training partner can change a player's ambition

A shared session SHALL be able to leave a dated impression of a specific player, what the participant saw and a standard he wants to reach. Relevance, the observable standard demonstrated, shared work and the learner's response SHALL govern its strength. A comparable example at a smaller club SHALL qualify on the same evidence. Repeated contact SHALL have diminishing additional impact. Impression and motivation SHALL be independent of competitive experience.

#### Scenario: T01 No debut at the parent

- **WHEN** a reserve trains closely with a world-class first-team player on a shared skill, never makes an official appearance and goes on loan
- **THEN** he can still recall the example at the borrower and approach related work with greater focus than without the session

#### Scenario: T02 An unexpected example at the borrower

- **WHEN** an unused loanee trains with an exceptional veteran at the smaller club, then returns home without an official minute
- **THEN** the impression survives return, can motivate the next block of work at home and adds no senior minutes, rating, summit or assurance

#### Scenario: T03 A famous name on another pitch

- **WHEN** the same star attends a different squad session or misses training
- **THEN** the player's proximity to the name creates no shared-practice impression

#### Scenario: T04 Learning a particular craft

- **WHEN** a young full-back works alongside an outstanding crosser and a better-known striker in the same week
- **THEN** when improving delivery is his aim, the crosser's relevant example has greater influence on that work

#### Scenario: T05 A specialist in a small league

- **WHEN** a goalkeeper watches an exceptional senior keeper lead a shared distribution drill at a modest club
- **THEN** he can seek more distribution work even if neither the league nor the club has elite standing

#### Scenario: T06 An approachable mentor

- **WHEN** an admired player also gives repeated relevant help during shared work
- **THEN** the learner becomes more willing to seek that player's guidance than after observation alone, with no automatic friendship

#### Scenario: T07 A peer breaks through

- **WHEN** a former training partner earns a senior place through the same route the player is pursuing
- **THEN** the observed example strengthens belief in that route and can prompt a request for the same assessment

#### Scenario: T08 The standard becomes familiar

- **WHEN** a player has trained beside the same example every week and approaches the demonstrated standard
- **THEN** the additional motivational lift diminishes and a newly observed, higher relevant standard can redirect his focus

#### Scenario: T09 A long separation

- **WHEN** a player changes clubs twice after one vivid shared block and receives no further contact
- **THEN** he can still explain the origin of his aim months later while the effect fades and cannot grow from retelling

### Requirement: Purpose changes the work a player actually does

A player SHALL translate motivation into bounded effort and attention during appropriate attended work. The response SHALL depend on commitment, personality, fatigue, actual support and progress. Comparing like sessions with equal execution and effort SHALL preserve training quality for all ages and ceilings. Existing schedules, physical limits, development rules and selection authority SHALL apply.

#### Scenario: T10 A chance to repay the club

- **WHEN** a grateful signing works on a weakness his coach identified and is fresh enough to engage
- **THEN** his application is greater than in the same unsaturated session without the desire to justify his chance

#### Scenario: T11 Making the next review count

- **WHEN** a loanee knows his parent will review specific work soon and believes the route is open
- **THEN** he gives the agreed focus extra attention and the approaching date gives no equivalent lift to unrelated drills

#### Scenario: T12 Competing ambitions

- **WHEN** a player wants to impress a mentor, repay a club and earn a recall through the same session
- **THEN** the work reflects one bounded response and repeated reasons cannot multiply the repetitions, load or development reward

#### Scenario: T13 A difficult comparison

- **WHEN** a player with low confidence repeatedly falls far short of a model standard with no attainable intermediate step
- **THEN** his response can turn to discouragement, while a coach setting an achievable intermediate target can restore engagement

#### Scenario: T14 Effort without execution

- **WHEN** a player follows the agreed work diligently but performs the drill poorly
- **THEN** the coach can recognise application while still recording weak execution and requesting more practice

#### Scenario: T15 Too tired to impress

- **WHEN** a driven player is unavailable or limited to recovery in a congested week
- **THEN** he undertakes only permitted work and gains no missed exposure, extra session or negative diligence report for enforced absence

#### Scenario: T16 Training carries into a match

- **WHEN** two comparable players have different records of applying themselves to a rehearsed role
- **THEN** the resulting observed readiness or learned performance can support a different coach decision, while the private aim itself gives no direct match bonus

### Requirement: Goalkeepers practise distribution in their own skill set

In two ordinary one-match weeks, a fit goalkeeper attending his unit's work SHALL receive positive practice in goalkeeper first touch and goalkeeper passing alongside handling, reflexes and kicking. The goalkeeper's first touch and passing SHALL be assessed separately from the outfield attributes of the same names. The work SHALL fit within the unit's normal practice time, intensity and recovery limits.

#### Scenario: A squad goalkeeper learns to play out
- **WHEN** a goalkeeper attends two ordinary weeks of squad sessions with one Saturday fixture each week
- **THEN** his delivered work includes goalkeeper passing and goalkeeper first touch, as well as handling, reflexes and kicking
- **AND** his record distinguishes those goalkeeper repetitions from any generic ball work

#### Scenario: The same session reaches a keeper with no room to improve
- **WHEN** a goalkeeper at his passing ceiling completes the same distribution drill
- **THEN** the session still reports the goalkeeper passing work and development leaves his passing unchanged

#### Scenario: A missed session
- **WHEN** an injured keeper misses distribution work or a match day prevents a session
- **THEN** he gets no repetitions for the missed work, and the plan adds no compensating match-day session

#### Scenario: An outfielder joins a team passing drill
- **WHEN** an outfielder with absent goalkeeping skills attends the passing work
- **THEN** his goalkeeper passing and first touch stay absent

### Requirement: Squad practice reaches weaknesses outside the usual role

An attended active session SHALL share existing group repetitions across the player's weakest present skills, including those absent from the ordinary drill or given zero weight in the player's position. The compatible practice groups SHALL be outfield technique for outfielders, goalkeeper skills for keepers, the eight trainable judgement skills and physical skills including explosive attributes. Only groups already practised in the session SHALL supply or receive repetitions, within their own group. Missing skills, match readiness and the six other mental attributes SHALL be excluded from redistribution.

Over two ordinary one-match weeks, each skill below 6 in a group with attended ordinary work on a skill at 10 or higher SHALL receive practice. The lowest ratings SHALL take priority among equally exposed weaknesses. The distribution SHALL respond to current skills, independently of age, potential and hidden ceilings. Equal weaknesses with equal exposure SHALL share the opportunity. Uniform groups SHALL keep their original work.

#### Scenario: An attacker has several weaknesses
- **WHEN** a fit winger with Tackling 2, Marking 3, Heading 3, Positioning 3 and Strength 5 attends two ordinary weeks with technical, judgement and physical drills on strengths above 10 in each group
- **THEN** all five weaknesses receive positive repetitions without an individual plan
- **AND** the winger still practises shooting and crossing and receives no keeper work

#### Scenario: A full-back practises a skill unused by the position
- **WHEN** a full-back with Long Throws 3 and Crossing 15 attends crossing work with no scheduled Long Throws practice and the position gives Long Throws zero weight
- **THEN** the delivered work includes Long Throws and retains crossing practice

#### Scenario: A keeper works on distribution
- **WHEN** a keeper with goalkeeper Passing 3, goalkeeper First Touch 4 and Handling 15 attends goalkeeper training
- **THEN** the work covers both weak keeper skills and retains handling, reflexes and kicking
- **AND** generic outfield passing and first touch receive none of the redirected work

### Requirement: Extra coverage fits inside the original session

The player SHALL retain at least 80% of each ordinary drill component. Repetitions taken from stronger skills SHALL equal repetitions reassigned within each group. Individual plan additions and booked specialist work SHALL remain intact. Total repetitions, duration, intensity, physical load, fatigue cost, injury risk and readiness effects SHALL remain unchanged by the split. The session SHALL report the actual mix once. Redistribution alone SHALL NOT count as another session, specialist visit or match.

#### Scenario: A plan and a group drill coincide
- **WHEN** a 60-minute moderate session would supply 0.05 group repetitions of a strength and an additional 0.02 from an individual plan
- **THEN** the player keeps at least 0.04 of the group work and the full 0.02 addition, and at most 0.01 can move from that strength to weaknesses
- **AND** the total equals the unsplit session within rounding, with one accepted report

#### Scenario: A player cannot take extra practice
- **WHEN** a session is missed, cancelled, rejected as a duplicate, of zero duration or restricted to rest, recovery, rehabilitation or video
- **THEN** the player receives no redirected work from it and no credit to spend on a later day

### Requirement: Training follows the team's campaign and the player's availability

Each squad SHALL plan its rest, preparation and competitive work from its own campaign dates and actual fixtures. A live cup or playoff commitment SHALL prevent an automatic end to in-season preparation. Training and club camps SHALL respect matchday exclusions, recent workload, medical restrictions, international duty and actual return dates. An absence SHALL give no completed work, contact, coaching credit or failure of effort. Returning players SHALL train at a load appropriate to recovery.

#### Scenario: Opposite seasons

- **WHEN** one club is midway through a summer league in June and another has finished its last match and entered its break
- **THEN** only the second club uses its off-season programme
- **AND** a third club preparing for a playoff after its final league round still prepares for competition

#### Scenario: Two players are away on duty

- **WHEN** a senior international and an under-21 international miss a week of club sessions and only the senior plays extra time
- **THEN** neither receives club attendance, load or partner effects during duty and the senior's extra work can limit his first session back

### Requirement: The coach and partners reflect the session actually attended

Each participant's coaching quality, contact, feedback and impressions SHALL reflect the work delivered and the people involved in that session. An available fitness specialist SHALL lead ordinary endurance, strength and speed work, and the goalkeeping specialist SHALL lead keeper drills. An applicable individual assignment SHALL take precedence for its agreed work. Without the relevant specialist, the assigned training coach SHALL provide the session. Overlapping assignments SHALL create no extra repetitions or load.

#### Scenario: A new fitness specialist

- **WHEN** the club replaces a weak fitness coach with a stronger one while holding the squad coach, work and player execution constant
- **THEN** the quality of ordinary conditioning improves and the quality of a separate passing drill is unchanged

#### Scenario: Separate practice groups

- **WHEN** the keeper trains separately with the goalkeeper coach while an outfielder works individually on crossing before both attend team shape
- **THEN** only the shared team session supplies mutual contact and each coach receives credit only for the work delivered
