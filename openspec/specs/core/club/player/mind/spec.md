# core/club/player/mind Specification

## Purpose
Owns the player's internal mind faculties — the sub-mind contract and the career/competitive/financial/professional/social organs that read his situation and form his mood, goals and plans.

## Requirements

### Requirement: Player mind faculties report silence, not false zero, when they have no view
A player's internal mind faculties SHALL report a mood contribution paired with a confidence value, and a faculty with nothing to go on SHALL report zero confidence (silent) rather than a confident neutral value.

#### Scenario: A faculty has no relevant memory to draw on
- **WHEN** a mood faculty is queried for a domain it has no evidence about
- **THEN** it returns a silent contribution (confidence zero) which downstream aggregation treats differently from an actual neutral verdict

### Requirement: A career plan follows from his anchors and outlasts a window

A player's career plan SHALL follow from his dream and his summit before it follows from this week's situation. A plan
SHALL NOT end because a transfer window closed with nothing done, or because a week went badly. It SHALL end when what
it was for has happened, when the facts that formed it have gone for long enough that it fades, or when the dream it
serves has been revised.

- A man reaching for a level above where he plays SHALL plan to step up once he has settled at his club, without
  waiting two seasons, and his conviction SHALL set how hard he holds the plan.
- A plan to step up or to go out on loan SHALL be judged the day after the country's main window, the longer of its
  two, has shut, by the whole of that market. A main window closed with no move SHALL keep the plan, count the attempt,
  and be something the dream's next review weighs. A shorter window in between SHALL count no attempt.
- A man who has arrived SHALL NOT plan to step up.
- A plan to step up SHALL end once his dream no longer reaches above his club, except that a returnee whose claim on a
  place went unanswered SHALL keep it until he plays.
- A plan to settle at his level SHALL form only for a man who has arrived, or whose dream asks for no more.
- A plan to finish at home SHALL form from that dream, and from a late career abroad as it does today.
- A plan to stay and lead SHALL form from a dream to belong here, and from long service as it does today.

The arcs that answer not playing (breaking through, going out on loan, stepping down to play) SHALL keep forming from
his situation. Each SHALL leave his dream unchanged.

#### Scenario: A window closes on a plan to step up

- **WHEN** a player planning to step up reaches the end of the main window with no move
- **THEN** he still plans to step up, with one more attempt counted

#### Scenario: A short window is not the attempt

- **WHEN** a player at a club on the European calendar plans in October to go out on loan, and January passes without one
- **THEN** his plan stands until the summer window has shut, with no attempt counted

#### Scenario: A plan to step up lasts

- **WHEN** a world of ambitious players at clubs below their dream plays several seasons
- **THEN** the median plan to step up lasts at least a season

#### Scenario: Nobody at the top wants a bigger club

- **WHEN** a regular has arrived at the level his dream names
- **THEN** he forms no plan to step up, however long he has been at the club

#### Scenario: Arrived and out of the side, he does not plan to step up

- **WHEN** a player who has arrived loses his place and his claim to it fails
- **THEN** he holds no plan to step up

#### Scenario: A returnee passed over keeps wanting a move

- **WHEN** a returnee whose claim on a place went unanswered plans to step up, with a dream that names no level
- **THEN** he keeps the plan until he plays

#### Scenario: A step up his dream no longer asks for ends

- **WHEN** a benched player who is not such a returnee holds a plan to step up that his dream no longer reaches for
- **THEN** the plan ends

#### Scenario: Not playing does not end a dream

- **WHEN** a 20-year-old reaching for the top goes out on loan to play
- **THEN** his plan is the loan and his dream is unchanged

### Requirement: A stalled player reads what is holding him back

When a player concludes he has stopped improving, the want he forms SHALL follow the cause his own development record
shows:
- little football at a standard that fits him: his wants for first-team football and for a loan SHALL gain that as
  evidence;
- coaching below what a player of his level needs: his want for a better coach SHALL form, as it does today;
- neither: only the want to keep improving SHALL form.

The read SHALL hold only what a player can know about himself: whether he is still gaining, how much football he has
had at a fitting standard, and whether he has outgrown the football he is given. It SHALL NOT carry his potential.

A player who is winding down SHALL form none of these wants.

#### Scenario: A prospect with no football
- **WHEN** an ambitious 20-year-old who has stopped improving played under 300 minutes of fitting football last season
- **THEN** his want to go out on loan gains evidence, and his want for a better coach does not form from the stall
  alone

#### Scenario: A regular who has outgrown his coaches
- **WHEN** a regular who has stopped improving has had a full season of fitting football under coaches well below his
  level
- **THEN** his want for a better coach forms

#### Scenario: A veteran
- **WHEN** a 34-year-old's level is falling
- **THEN** he forms no want about his development

### Requirement: A player chooses a next step he can act on

A player SHALL translate his existing dream, current plan and competing wants into at most one leading personal objective with a reason, a measure of progress, a review point and an alternative when one is credible. He SHALL be able to pursue it privately, ask for help or decline a proposed route. A private target creates no obligation for a coach. Decisions SHALL use only information the player has experienced or been told. A player with insufficient evidence can have no target.

#### Scenario: M01 A first foothold

- **WHEN** a released academy graduate with no senior minutes has a credible offer to train and compete for first-team cup involvement
- **THEN** he values that first route into senior football above an equivalent offer confined to youth matches and asks when he will be assessed

#### Scenario: M02 From debut to repeat involvement

- **WHEN** a prospect seeking a debut plays his first official minutes and remains behind the starter
- **THEN** his next target is repeated inclusion or meaningful minutes and the debut alone clears no regular-role target

#### Scenario: M03 A starter loses his position

- **WHEN** a regular loses his place after a tactical change but the manager offers a viable alternative duty
- **THEN** he can choose a trial in that duty and defer asking to leave until the agreed review

#### Scenario: M04 A reserve keeper needs starts

- **WHEN** a goalkeeper aiming to become first choice compares a run as the declared starter with a better-known club offering occasional bench places
- **THEN** he favours the supported starting route and judges progress by starts in goal

#### Scenario: M05 A failed audition

- **WHEN** a prospect gets a promised run and repeatedly struggles with an observed demand of the role
- **THEN** he can shift his immediate aim to that skill and request targeted coaching before a new audition

#### Scenario: M06 The target outlives a bad week

- **WHEN** one poor game briefly makes an alternative look marginally better while the original opportunity remains viable
- **THEN** he keeps his current target and review date

#### Scenario: M07 A route closes

- **WHEN** the club fills the only prospective vacancy with a long-term signing and tells the player he is out of contention
- **THEN** he brings his review forward and compares a specific alternative with waiting

### Requirement: Opportunities outside the club can change what matters this season

An opportunity or setback SHALL change the priority of relevant existing wants and the action, role or offer the player favours. International selection, honours and competitive standing SHALL require their own recorded evidence. A move, a conversation or a target SHALL leave the annual dream review and the highest level attained as a regular intact.

#### Scenario: M08 A call-up within reach

- **WHEN** a recent youth international is seeking a first senior call and a known squad selection approaches
- **THEN** a realistic run of senior football before selection becomes more valuable than a comparable role starting afterwards

#### Scenario: M09 Playing back into contention

- **WHEN** a previously capped player loses his national place while rarely playing for his club
- **THEN** he seeks a run in the role he played for his country and gives a suitable immediate loan more weight than before the omission

#### Scenario: M10 Called up but unused

- **WHEN** a player seeking his first cap is called up and stays on the bench
- **THEN** he values the recognition, retains the appearance target and gains no playing evidence from the call alone

#### Scenario: M11 A club qualifies without him

- **WHEN** a player targeting continental football is left off the continental competition list at two distinct registration reviews despite being eligible for inclusion
- **THEN** he asks about registration and discounts another promise of continental football without a feasible place

#### Scenario: M12 Finishing a promotion race

- **WHEN** a regular chasing promotion with his club has a credible chance to finish the campaign before a permanent move
- **THEN** he prefers a delayed start over an otherwise equivalent immediate exit while the race is live

#### Scenario: M13 Relegation with a route back

- **WHEN** two players with similar ambitions are relegated and only one is offered a credible leading role in a recovery plan
- **THEN** that player is more willing to stay through the next review and reconsiders if the plan fails

#### Scenario: M14 A first medal late in a career

- **WHEN** a veteran still seeking a first honour can contribute in rotation for a credible contender
- **THEN** he can trade starts for that opportunity and lowers this particular priority after earning the honour

#### Scenario: M15 A boyhood return too early

- **WHEN** a player's favourite club offers only a reserve place and he is close to an important senior breakthrough elsewhere
- **THEN** he can defer the return, retaining the attachment and giving a later credible approach fresh consideration

### Requirement: Personal ties and a finite career influence the next decision

The player SHALL be able to weigh continuity, responsibility, family settlement and future work against moving up. Reasons SHALL change with known relationships, actual duties, contract security and remaining opportunities. An unanswered aim SHALL influence his next feasible action without creating a fictitious vacancy, invitation or transfer request.

#### Scenario: M16 A captain in waiting

- **WHEN** a long-serving deputy seeking responsibility leads the side successfully during the captain's absence
- **THEN** he asks for a leadership role at renewal and values remaining more if the manager offers one he can deliver

#### Scenario: M17 Losing the armband

- **WHEN** a serving captain is replaced while still a regular and receives no explanation
- **THEN** he seeks a conversation about responsibility even with his playing-time target met

#### Scenario: M18 A stable home after repeated loans

- **WHEN** a player with a strong need to settle has moved repeatedly and adjusted well at the current borrower
- **THEN** a multi-year offer there gains weight against another equally good short loan, even with no wage advantage

#### Scenario: M19 Starting again abroad

- **WHEN** a player who has struggled to settle loses his only regular contact in the dressing room
- **THEN** his next request prioritises practical support or language work before a move, with a home route rising if isolation persists

#### Scenario: M20 An unfinished homecoming

- **WHEN** a veteran abroad has a viable route to his home country next summer but only a longer inflexible renewal now
- **THEN** he presses for a shorter term or an exit provision and can decline an otherwise adequate renewal

#### Scenario: M21 A last season passing on experience

- **WHEN** an experienced player considering coaching has already helped a younger teammate and can stay as reduced cover with mentoring duties
- **THEN** he values that concrete responsibility in his decision to keep playing and reassesses if the mentoring never happens

#### Scenario: M22 Leaving on his own terms

- **WHEN** a declining regular who values a planned farewell completes his agreed final campaign and has no credible role left
- **THEN** he favours retirement over another unsupported short contract, while a genuine playing role can keep a comparable player active

#### Scenario: M23 A late breakthrough changes the horizon

- **WHEN** a previously modest player sustains a higher standard as a regular and receives a credible invitation to progress
- **THEN** he can pursue the next challenge now and the evidence reaches his next scheduled dream review with its date, without an immediate change to the dream

### Requirement: Every player reviews his career against the football he wants

Every active player SHALL be eligible for the same career assessment at ordinary personal reviews and when a material change to his role, opportunities, contract or offers calls for a decision. A rating, squad designation, age band, club size, league, position, list status or method of arrival SHALL NOT select who receives it. The player SHALL compare the role and level he values with actual involvement, credible future work, feedback, trust, ties, financial security and attainable alternatives. Career stage and personal priorities SHALL affect the value of those alternatives. Contract rights, eligibility and authority SHALL constrain the actions available.

A player SHALL be able to keep a satisfactory arrangement, compete, ask for a different role, pursue an attainable move up, across or down, or reconsider his commitment. When there is too little evidence he can wait for a stated review without assuming a problem. The same choice on unchanged facts SHALL produce no duplicate requests, promises or moves.

#### Scenario: An established player at a smaller club

- **WHEN** a regular is meeting his objectives, values his role and sees no better opportunity
- **THEN** he can continue without an unnecessary request
- **AND** if his ambition and a later credible opportunity at a higher level support a move, he can reconsider while still playing regularly

#### Scenario: A former first choice loses his place

- **WHEN** an established international and a previously untested teammate both lose realistic access to the first team
- **THEN** both review the loss even at different levels of ability and can choose different actions based on their experience, priorities and credible alternatives

#### Scenario: A loaned player and an unattached player

- **WHEN** a player on loan is denied his agreed role and a free agent compares two genuine offers
- **THEN** the former can seek a review with the parties to the loan and the latter can weigh the roles against time without a club
- **AND** neither can grant a new loan or claim an offer that does not exist

### Requirement: A player recognises a sustained lack of opportunity

At a personal review a settled, available player SHALL distinguish an established absence of playable fixtures or an exhausted route to the team from an unknown schedule. He SHALL be able to recognise that he is blocked through his own experience and communicated opportunities even without a first-team appearance, a league record or an assessment of his ability. Repeated eligible omissions in a playing squad SHALL also inform that decision. These facts SHALL influence his personal objective without creating fictitious matches, poor performances, broken promises or playing-time complaints.

The player SHALL compare the expected benefit of waiting, asking for a specific opportunity, seeking a loan and moving permanently. His priorities, career stage, time already spent waiting, prior treatment and security SHALL affect the choice. The leading objective SHALL identify a reason, a measure of progress, a review date and a credible alternative where one exists. Private scouting, hidden ratings and interest the player has never been told about SHALL have no influence.

#### Scenario: An idle U20 keeper has no league record

- **WHEN** a settled, fit keeper has no games in his squad, no eligible internal opening and no credible senior trial, and wants to start playing
- **THEN** at the next personal review he can seek a first-choice loan and ask his manager to help even with zero recorded matches
- **AND** his record shows the objective, why competing at home is unlikely to work and when he will reconsider

#### Scenario: A substitute sees another route

- **WHEN** a senior outfielder keeps sitting through eligible games and his manager offers a feasible trial on the other flank before an agreed review
- **THEN** he can take the trial and defer his request until the review
- **AND** if the opportunity disappears or he is never used while eligible, he reconsiders instead of restarting the same trial on unchanged facts

#### Scenario: Two players on the same bench

- **WHEN** one player values regular football and the other actively prefers a genuine deputy role, stability and coaching at his current club
- **THEN** they can respectively seek a move and choose to stay, with different reasons and future reviews despite identical minutes

#### Scenario: Waiting for fixtures or recovery

- **WHEN** the team awaits a new calendar, a recent arrival is settling in, or injury, suspension or international duty accounts for the absence
- **THEN** that interval alone creates no conclusion that the club has denied him football and no attempt is charged against a route he could not take

### Requirement: An unanswered career objective changes the next decision

The player SHALL retain unresolved requests, credible promises, failed attempts and evidence of delivery across squad changes, seasons, contract extensions and loan returns with the same owner. A bench appearance without play, an isolated cameo, a new squad label or an unanswered listing SHALL NOT satisfy a regular football objective. Meaningful football with a borrower SHALL count as playing there while the question of a place at the parent remains open.

A player still seeking football SHALL review an unfulfilled loan plan after each main window, even without a first-team sample. Repeated failure SHALL increase the weight of a permanent opportunity at a realistic level against another season waiting. A count of windows or loans alone SHALL NOT mandate a transfer request. He SHALL be able to pursue that route earlier when a home opportunity closes, he has little time under contract or a suitable offer exists. His long-term dream stays subject to its own review.

#### Scenario: A loan listing survives two main windows

- **WHEN** a fit reserve prioritises playing, the parent offers no workable alternative, two main windows pass without a loan and he remains willing to move
- **THEN** by the second review he actively considers permanent first-team football at an attainable level even if he still has no match record and can ask to leave
- **AND** repeated checks and an intervening shorter window add no extra attempt

#### Scenario: The player gets the role he asked for

- **WHEN** a player asking to leave for football instead establishes himself in his intended role at home
- **THEN** the objective is answered by his actual involvement and the related desire to leave subsides under the existing withdrawal rules

#### Scenario: A returnee is still blocked

- **WHEN** a player returns from regular starts on loan and the promised home opportunity never arrives
- **THEN** he can prefer settling at the club that played him over another temporary move and need not repeat his original wait as a new arrival

### Requirement: Players respond to prolonged exclusion

A player's decisions SHALL take account of how long he has been available without senior football, his circumstances and his priorities. Waiting alone SHALL NOT mandate a sale or resignation.

#### Scenario: A prolonged wait

- **WHEN** an available player receives no football through successive windows
- **THEN** he can progress from asking for a role and requesting minutes through a loan, wider choices, a permanent move and a review of his career

### Requirement: A player's first-team ambition advances on delivered football

A player SHALL distinguish wanting a debut, seeking regular football and trying to win a role with a particular team. Only new official involvement relevant to the objective SHALL advance its playing measure. Each appearance, start or minute SHALL count once. The player SHALL retain his unresolved senior aim, time spent waiting and responses from his owner through youth play, squad changes, contract extensions and periods between schedules. A change of priority or a decision to abandon the aim SHALL remain distinguishable from achieving it.

#### Scenario: A neutral week in the reserves

- **WHEN** a goalkeeper with a first-team objective meets the low expectations of his reserve role, starts a youth game and receives several weekly reviews without a new senior appearance
- **THEN** his first-team objective gains no playing credit and no event reports it as achieved
- **AND** the youth game can still advance an appropriate development objective

#### Scenario: A debut and a prolonged wait

- **WHEN** a winger makes a first-team cameo in his first season and starts most of the youth side's games over the next two seasons without another senior appearance
- **THEN** the debut is recognised once, the regular-football objective stays unanswered and each unsuccessful main window informs the next choice
- **AND** a later loan registration alone leaves that aim open until the player earns the football he sought

#### Scenario: The player acts after an unanswered season

- **WHEN** an available player wants senior games, has no credible home route and completes a full season with none while already loan-listed
- **THEN** at the due review he seeks a concrete placement or follows up the existing request with the manager, subject to the existing conversation limits
- **AND** he compares a wider choice of jobs with waiting and any genuine permanent opportunity, records his preference and revisits an unanswered plan even when no club calls

#### Scenario: The spell delivers at another club

- **WHEN** the borrower gives the player the series of starts he wanted but the owner has yet to offer him a role
- **THEN** his target for starts away can be achieved once and the decision about establishing himself at home remains open

### Requirement: Allow time to grow into a senior role

The player's own expectations SHALL depend on completed birthdays, the opportunities he could take and commitments made in his current registration.

#### Scenario: An academy player in training
- **WHEN** a player under eighteen lacks senior appearances and the manager made no senior commitment
- **THEN** the absence of first-team football alone generates no demand for first-team minutes, transfer request or refusal to renew
- **AND** the club can still discuss development and a suitable placement

#### Scenario: A club interrupts a genuine commitment
- **WHEN** a young player loses an established senior role or the club breaks an explicit commitment
- **THEN** he can seek an explanation for that specific loss

#### Scenario: Turning eighteen
- **WHEN** a player reaches his eighteenth birthday without an established senior role
- **THEN** he has time to evaluate a path to minutes and prolonged eligible exclusion can change his choice

### Requirement: Competing football ambitions shape the next decision

Alongside one long-term dream, a player SHALL be able to retain several football aims with distinct evidence, urgency and importance. A review SHALL compare the feasible routes in light of his experience, outlook, relationships, time left and genuine opportunities. At most one aim SHALL lead his actions at a time. Choosing one route SHALL preserve other unresolved aims. A new priority SHALL explain the trade-off and leave the annual dream review intact.

#### Scenario: A favourite club offers a first appearance

- **WHEN** a young regular wants to play for his favourite club but its only credible offer is a single senior cup opportunity
- **THEN** he can prefer regular football elsewhere and reconsider a later offer with a sustained role
- **AND** if he accepts and makes his debut, it satisfies the debut aim alone

#### Scenario: Earning a lasting place in club history

- **WHEN** a long-serving starter seeking captaincy and lasting recognition compares staying with an offer to play in the Champions League
- **THEN** the chance of leading his team, his contribution to the club and the actual prospect of registration and matches abroad can each change the choice
- **AND** a captaincy appointment, sustained club distinction, a continental appearance and a trophy each require their own recorded evidence

#### Scenario: Following a manager or returning to an old club

- **WHEN** a player considers a credible reunion with a manager who backed him and an equally viable return to a former club
- **THEN** his separate histories with that coach and that club affect the order of the offers
- **AND** a vacancy closing can reverse his choice without erasing either attachment or creating another offer

### Requirement: The player weighs his remaining international opportunities

A player SHALL assess a first call, recall, cap and tournament appearance separately against known selection dates, actual squad decisions, qualification prospects and the role he can earn. International retirement SHALL weigh his recent involvement, national prospects, age, physical burden, club role and preferences. A birthday or cap count alone SHALL NOT decide it. These reviews SHALL follow a player on loan. A confirmed withdrawal SHALL end future selection eligibility once and leave his club career intact.

#### Scenario: One final tournament

- **WHEN** a 34-year-old regular with 20 senior caps remains in contention for a tournament his nation has qualified for
- **THEN** he can defer withdrawal for the tournament and review his decision after it
- **AND** an otherwise comparable player facing elimination, repeated omissions and heavy workload can step away earlier

#### Scenario: A loanee seeks a recall

- **WHEN** a player competing for a recall is omitted while eligible and a selection deadline approaches
- **THEN** a route offering relevant starts before selection gains weight over one opening afterwards
- **AND** a later recall as an unused substitute satisfies the selection aim without crediting a cap or a tournament appearance

#### Scenario: Elimination closes the route

- **WHEN** the national team can no longer qualify for the player's target tournament
- **THEN** his next review drops the urgency attached to that edition and considers the next realistic opportunity or retirement
