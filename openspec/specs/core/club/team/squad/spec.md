# core/club/team/squad Specification

## Purpose
Beyond its `contract_renewal` child, this directory's own files decide who is
protected from automatic disposal, who may be demoted out of the Main squad,
and how a fixture's match-squad, penalty taker and free-kick taker are
assembled for a `Team`.

## Requirements

### Requirement: Squad-asset protection classifies players from observable evidence, not hidden ability

Every automatic loan-out, release and transfer-listing decision SHALL assess standing from the club's record of playing level, match results, training performances, prior minutes, positional cover and the public record underlying the player's standing. An unassessed player SHALL remain protected. Numerical skill ratings and hidden ability values SHALL have zero influence on this assessment when the football evidence is fixed.

#### Scenario: Early-season player with a thin match sample

- **WHEN** the current season offers few matches and the club reviews the player's place
- **THEN** it uses documented earlier football and training already observed at this club, marks missing evidence as unknown and protects him from disposal if it cannot establish that he is surplus

### Requirement: Main-squad demotion requires a genuine football or administrative reason
A contracted player already carrying a want-away status (listed/requested/unhappy) SHALL remain match-selectable from the main squad unless the club has a specific justification to demote him — he has become surplus, has a serious discipline or absence issue, or credible positional cover exists that meets minimum condition, ability-gap and age thresholds.

#### Scenario: Unhappy but still-useful player is considered for demotion
- **WHEN** the administrative sweep evaluates demoting a listed player from the main squad
- **THEN** the demotion is blocked unless a specific qualifying reason is found, even though the player carries a want-away status

### Requirement: A permanent senior promotion requires a credible playing role

For an outfield development player the club SHALL assess the proposed first-team role against distinct senior options using dated observations, the standard of opposition, the minutes observed and the coach's confidence. A short position group, a roster below its target size, an unassessed incumbent or previous emergency inclusion alone SHALL be insufficient to establish the player's readiness. If the role is still beyond him and a suitable development side exists, the club SHALL provide a route back to regular development football at its ordinary squad review. An administrative move due to age SHALL respect the available age-eligible sides.

#### Scenario: The squad drops below its target after a sale
- **WHEN** a team loses a striker, its only available prospect has limited U19 evidence, and an eligible development side can field him
- **THEN** the club retains his development placement, can borrow him for a genuine fixture shortage and continues to treat the senior role as open

#### Scenario: A prospect already on the senior roster
- **WHEN** a prospect carried for emergency cover has no continuing senior role after senior options recover and his development side can offer matches
- **THEN** the next squad review restores a development placement or regular assignments there, including in an existing simulation

#### Scenario: Sustained evidence earns a senior role
- **WHEN** a teenager's performances and the club's training observations support the receiving side's standard in an available role
- **THEN** he can earn permanent promotion even with older candidates at the club

### Requirement: The club acts on the opportunities a developing player receives

At the owner's review the club SHALL compare the intended role, any agreed coaching work and competitive opportunity with the work delivered, eligible starts or minutes, standard of opposition and the staff's confidence in the evidence. It SHALL distinguish a player who struggled when given the opportunity from one who could not play or whom the club failed to use. It SHALL choose an attainable next step and review point through the coach's existing plan, a suitable club side, a consented loan or an evidenced change of objective. A revised intention SHALL grant neither attribute gains nor automatic selection. Senior promotions, goalkeeper duties, loan terms and signed promises retain their existing sporting and eligibility checks.

#### Scenario: Fit but repeatedly omitted

- **WHEN** a fit development player with good training evidence receives little of the eligible competitive football planned for him and the incumbent still occupies the shirt
- **THEN** the club commits a feasible opportunity at his level or seeks a borrower offering better football, and his unused minutes alone do not mark him as a failed prospect
- **AND** if the loan produces no willing borrower or the player declines, he stays under the owner's plan with a viable interim placement or a dated reassessment

#### Scenario: The same number of minutes after injury

- **WHEN** another player misses the same fixtures through injury and returns with little new playing evidence
- **THEN** the club bases the milestone on the opportunities he could take, arranges an appropriate reassessment after recovery, and can arrange temporary cover while retaining his longer-term role

#### Scenario: A loan changes a real squad decision

- **WHEN** an owned loanee returns with sustained competitive starts at the required level and the named home role is available
- **THEN** the club considers him in the next allocation of that role and revises any overlapping outside search
- **AND** integration is evidenced by his subsequent eligible home appearances and minutes

### Requirement: Permanent squad moves fill distinct first-team roles

At a squad review the club SHALL account for distinct starting and cover roles in its projected first team. Each promotion SHALL fill an open role or displace one distinct incumbent on sufficient observed evidence. The club SHALL reassess the remaining places after each proposed change. A shortage of players elsewhere in the squad SHALL NOT create another place in an already covered role. Short-term rotation, missed starts and temporary matchday cover alone SHALL NOT make a continuing first-team role surplus.

#### Scenario: Several prospects clear the same comparison

- **WHEN** three development full-backs each have a stronger observed case than the same reserve full-back and there is only one available first-team role for them
- **THEN** at most one takes that place, the club keeps the players needed elsewhere in the formation, and an immediate repeat review with the same evidence produces no further moves

#### Scenario: A congested week

- **WHEN** a first-choice outfielder rests for two fixtures and an established rotation player covers him, with both roles still in the coach’s plan
- **THEN** both retain their first-team places and a prospect needs a separate sporting case to displace either

#### Scenario: An ordinary youngster is already correctly placed

- **WHEN** a young keeper or outfielder belongs to a playing second team or an age-eligible U18, U19 or U21 side, his age group can field its team, and he has no evidenced senior job
- **THEN** successive squad reviews keep him there, including after a one-off first-team call-up, until a sporting or age-eligibility change justifies a move

### Requirement: First-team goalkeeper placement reflects the jobs in goal

A club SHALL plan for a first choice, a deputy and a third goalkeeper. It SHALL use the same roles for recalls, routine demotions and surplus listings, considering keepers in every club squad. A sole registered third keeper behind an established first choice and deputy can retain the role while he waits for competitive minutes. Permanent promotion from a development side requires evidence that the keeper can cover the senior role. A market listing or temporary match assignment alone leaves an established role in place. An agreed departure, an administrative restriction or football evidence that changes the hierarchy SHALL trigger reassessment.

For a surplus keeper who can move, the club SHALL prefer a place offering regular football. An adult reserve side can register him between seasons or when it already has two keepers. Placement in a youth squad SHALL respect its size limit and his age on the day of the move. The club can offer an adult surplus keeper for loan or transfer when it has no eligible destination.

#### Scenario: The squad is short of outfield players

- **WHEN** the senior squad falls below its size target, both senior goalkeeper jobs are filled and the available academy keepers have only sparse lower-level evidence and no planned third-keeper job
- **THEN** none is permanently promoted to fill the headcount, and the outfield need stays open

#### Scenario: An existing squad has six teenage keepers and its deputy is in the second team

- **WHEN** the club reviews a first team holding its number one and six development keepers without a continuing senior job, a listed but available and demonstrably stronger deputy is in its second team, and age-eligible development sides have playing opportunities
- **THEN** the next ordinary squad review restores the deputy to the main roster and places the excess keepers with sides that can use them, subject to roster locks and age eligibility
- **AND** subsequent weekly and monthly reviews with the same evidence preserve those placements without duplicate move, listing or breakthrough events

#### Scenario: Three senior keepers and an established reserve side

- **WHEN** five adult keepers are registered with the first team, three hold the senior roles and the two surplus keepers can move to an adult reserve side that already has two keepers and no league assignment
- **THEN** the next ordinary squad review leaves three with the first team and four with the reserves

#### Scenario: The registered third keeper has no competitive minutes

- **WHEN** the first choice and deputy remain in place and the department has identified no replacement for their sole registered understudy
- **THEN** the third keeper retains his first-team place across subsequent reviews

#### Scenario: A club has only one senior-standard goalkeeper

- **WHEN** the only remaining candidates have insufficient evidence for permanent senior promotion
- **THEN** the club keeps the deputy vacancy visible, can use the best eligible temporary cover and respects the registration options the club actually has

### Requirement: The club reviews every player's regular squad on sporting grounds

At its ordinary weekly squad review the club SHALL consider its owned players and incoming loanees for movement in either direction among the first team, second team, B team, reserves and age-group sides it operates. It SHALL use the player's age on the registration date, the receiving side's rules, observed readiness for the role, positional cover and the prospect of regular football. With the same football evidence, eligibility and commitments, its decision SHALL be independent of ownership, method of arrival and the Force Match Selection setting. A continuing senior job or an agreed playing role SHALL be weighed in the review. The club SHALL retain the current eligible placement when there is no better supported role.

#### Scenario: An incoming winger has a route to regular U20 football

- **WHEN** a 19-year-old winger on loan is on the first-team roster, established senior players cover his role, he has no continuing senior job or senior commitment, the U20s can use him regularly and he exceeds the U18 registration age
- **THEN** the next ordinary review places him with the U20s, including when his loan was already running before this behavior was introduced
- **AND** the same review places an otherwise equivalent owned winger there under the same conditions

#### Scenario: A senior role opens during a loan

- **WHEN** a borrowed U20 player meets the observed standard for a first-team vacancy, the youth side has cover and the coach identifies a continuing senior role for him
- **THEN** the review promotes him during the same loan and keeps him there while that role and the evidence hold

#### Scenario: A development player progresses between sibling squads

- **WHEN** a 17-year-old can fill an available U20 role on his observed football, his U18 side has cover, and a senior role is beyond his current level
- **THEN** the review can move him directly from U18 to U20, with the same decision for a loanee as for an owned player

#### Scenario: Senior cover and a club with limited squads

- **WHEN** an incoming adult is needed as the senior deputy goalkeeper and every other side at his club is age-restricted below his age
- **THEN** he remains with the first team, and repeated reviews with the same evidence leave the roster stable

#### Scenario: Forced selection stays on through a demotion and a later promotion

- **WHEN** the winger qualifies for the move to U20, Force Match Selection is active and only the setting differs from an otherwise identical review
- **THEN** the club makes the same move to U20 and the setting stays active
- **AND** if his observed progress later earns him a senior role, the setting stays active through promotion

#### Scenario: A fixture assignment has its own duration

- **WHEN** a player normally based with a development side is called up for one senior fixture to cover a vacancy
- **THEN** the club can select him for that fixture, he can represent only one side that day, and the assignment alone leaves his regular squad in place

### Requirement: The club allocates development opportunities across its squads

At the weekly squad review the club SHALL compare each developing player's planned and delivered football with the realistic opportunities in the sides it operates. It SHALL consider upcoming fixtures, duty, observed readiness, eligible starts and minutes, competing players, existing commitments and required cover. Each fixture supplies one starting place in goal and finite places in each outfield role. The club SHALL account for opportunities already allocated to others. It SHALL respect eligibility for a regular squad move separately from permission to play as a guest. The same football assessment SHALL apply to owned and borrowed players.

#### Scenario: Four keepers in a U20 side with no programme

- **WHEN** four keepers share a U20 squad without a playing programme, senior duties are filled, and the playing U18s have a genuine opening for one eligible keeper
- **THEN** the review gives that place to the best supported eligible candidate and evaluates the remaining three against the remaining opportunities
- **AND** an ordinary repeat review on the same facts produces no duplicate moves and does not displace the new incumbent

#### Scenario: A full U18 squad can use a guest

- **WHEN** the U18s have a full roster, their fit keepers are ahead of their planned starts, and an idle U20 keeper eligible only as a guest has the strongest claim under the receiving coach's rotation plan
- **THEN** the guest starts that fixture without changing his regular registration and the start counts once for the U18s
- **AND** the next review credits those minutes to him alone and considers the other eligible keepers who still need games

#### Scenario: A guest would take football owed to another player

- **WHEN** a resident keeper is due his run, a guest breaches the competition quota, or the guest is needed for protected cover or another match that day
- **THEN** the club preserves those obligations, credits the guest no minutes and keeps his need for football open

#### Scenario: An outfielder can play elsewhere in the club

- **WHEN** a development winger has little chance to play for the U21s, the second team needs his role and the coach has evidence he can play at that level
- **THEN** the club uses the credible second-team role before seeking a loan for the same football and reviews the player's actual involvement there

### Requirement: Unused opportunities trigger a new decision

At the next pathway or utilisation review the club SHALL revisit a developing player who remains blocked, including a player already listed for loan. Repeated eligible omissions and a side with no viable programme SHALL each trigger a search for a better route. An unused nomination, bench place, squad move or listing SHALL confer no playing credit. The review SHALL distinguish temporary absence or an unpublished schedule from a known lack of games. It SHALL record the chosen action, reason and next review in the existing plan. A lack of opportunity alone SHALL NOT establish poor performance or justify disposal.

#### Scenario: Guest invitations produce no starts

- **WHEN** a keeper has been offered to the U18s for several eligible fixtures but has not played, senior roles remain filled and no other internal placement offers regular football
- **THEN** the club seeks a suitable development loan for a releasable owned keeper and keeps him available for eligible matches while it searches
- **AND** for an incoming loanee the borrower revisits his placement with the owner and cannot offer him to a third club

#### Scenario: A break in the season

- **WHEN** the playing side is between seasons awaiting its next schedule or the player missed fixtures while injured
- **THEN** those dates create no eligible omissions, the club sets a reassessment and it preserves the player's existing role unless other evidence supports a change

#### Scenario: The club has no suitable destination

- **WHEN** a club has no other eligible team and cannot find a credible borrower, or the player declines the move
- **THEN** the player keeps a lawful interim placement with a dated review and the club reconsiders him when an opening appears
- **AND** the same decision applies at a smaller club without a specialist goalkeeping coach

### Requirement: Protect a viable place in the team

The club SHALL judge a home trial against the competitive football delivered before expiry, consider a new opportunity after a failed search, and weigh existing routes to first-team football before automatic recruitment.

#### Scenario: An outside signing would block the last opening

- **WHEN** a club can already field the required players and has adequate cover and a reserve ready to compete
- **THEN** an automatic depth signing requires a sporting reason, while manual moves remain available

#### Scenario: A trial reaches its deadline

- **WHEN** the player has already delivered the agreed starts in the position
- **THEN** the review recognises his work even on the first review after expiry

### Requirement: A full season without first-team use requires an owner decision

At the first squad review after the owner's main-team campaign closes, the club SHALL account once for each player it owned continuously from the first through the last competitive fixture. It SHALL distinguish first-team use at home and on loan from other senior, reserve and youth football. The review SHALL count confirmed starts and entries as a substitute in first-team league, domestic cup and continental club games, across changes of squad and registration. It SHALL distinguish incomplete coverage and a season of enforced absence from an observed season without use. Existing earlier reviews SHALL continue.

For a player without a first-team appearance at either club the owner SHALL obtain the player's view and open or revise an active senior loan search by the next available registration opportunity when he is available, receptive, can be spared and has sufficient contract. A decision to defer SHALL identify the specific obstacle or better opportunity, who will act and a next review. Staff SHALL revisit that decision when circumstances change or the review falls due. An existing advertisement alone SHALL NOT count as action.

#### Scenario: An idle reserve and a youth regular

- **WHEN** a manually acquired U20 keeper with one youth game and an automatically acquired winger with 25 youth appearances have been available for a full campaign, neither made a first-team appearance, both want games and the club can lend them
- **THEN** staff start or revise a search for each by the first viable window even if the keeper has no league row and the winger has no formal transfer request
- **AND** crossing the statistics reset, republishing a listing or repeating the review creates no duplicate case or permission

#### Scenario: The substitute comes on in stoppage time

- **WHEN** a reserve makes one confirmed first-team substitute appearance in a domestic or continental cup with zero completed minutes and is later reassigned
- **THEN** the season has one first-team appearance even if the result is applied twice and ordinary reviews of his lack of minutes continue
- **AND** a friendly start, an international cap and an unused senior bench place alone would leave the count at zero

#### Scenario: A different calendar and incomplete coverage

- **WHEN** a club plays a calendar-year campaign, one player joined before the first competitive fixture, another signed halfway through and a third has an uncertain registration history
- **THEN** the full-season decision runs for the first player on the local calendar and records partial and unknown coverage for the others without inventing a season of exclusion
- **AND** a player injured or otherwise ineligible throughout receives a recovery or eligibility review while the club's own choice to keep a fit player in the reserves cannot excuse a missed review

#### Scenario: The owner can offer something better

- **WHEN** the staff offer a fit prospect a specific senior trial with fixtures before its deadline, or he already plays regularly for a B side in a senior league at a better standard than the available loans
- **THEN** the club can retain him on those stated grounds with a dated check on actual play, keeping the B side's appearances distinct
- **AND** if the trial produces no play while available and the other conditions for lending hold, staff resume the search at the next eligible review without repeating the unchanged trial

#### Scenario: Cover and a loan in progress

- **WHEN** the club needs its only credible deputy until a replacement recovers and another owned player is away on an active loan
- **THEN** the owner records the cover need and revisits it on recovery, and uses the existing spell review for the loanee
- **AND** neither keeper protection nor loan status erases the review and the borrower cannot arrange an onward loan

### Requirement: A home trial has a real opportunity and a timely outcome

Before a trial can postpone a search for first-team minutes, the owner SHALL identify an attainable position, a suitable upcoming competitive opportunity and a date to review the outcome. The club SHALL take account of simultaneous claims across its teams and the remaining time to pursue another route. The trial SHALL be reconsidered when the opening disappears, at the end of the relevant fixtures or on the due date. A short appearance SHALL remain recorded separately from delivery of the agreed trial and evidence of a continuing job.

#### Scenario: Two players compete for the same trial
- **WHEN** only one place can be made available to two reserves targeting the same fixture and position
- **THEN** the club cannot justify holding both out of the market on the strength of the same single opportunity
- **AND** the player without the place receives a decision on another route

#### Scenario: The fixture is cancelled near a deadline
- **WHEN** the sole suitable fixture vanishes and a pending review would fall after the last realistic date to pursue an alternative
- **THEN** the club reconsiders the plan at the next actionable review while time remains
- **AND** no missed match is charged to the player and the vanished fixture cannot justify another hold

#### Scenario: A short appearance without a continuing role
- **WHEN** an outfielder earns five minutes at the end of a game and the coach cannot offer further football
- **THEN** the appearance counts once in his record and the unmet trial leads to a decision on his next opportunity

#### Scenario: The trial succeeded before the review
- **WHEN** an outfielder delivered the agreed trial on its last eligible day and the owner next meets after expiry
- **THEN** the club credits the trial and considers the resulting role before opening an unnecessary search

#### Scenario: A blocked young keeper
- **WHEN** an academy keeper has no active programme and the senior first choice and deputy still have real duties
- **THEN** staff may consider eligible development football with his consent without manufacturing an adult grievance, a transfer request or a promised senior start

### Requirement: An outstanding youth performance reaches the senior coach

The next weekly squad review SHALL bring a verified hat-trick or better in a competitive youth fixture to the senior coach, including for a guest or a player who has since moved to another squad within the club. The coach SHALL weigh the actual duty, opposition, age group, minutes and other evidence and record a follow-up or a reason to maintain the current plan. One such match SHALL be sufficient to trigger consideration before a season of form exists.

#### Scenario: An age limit moves a four-goal scorer to a squad without games

- **WHEN** a right midfielder has one senior substitute appearance, scores four in his only U18 league start, and moves to an inactive U20 team three days later
- **THEN** the coach sees the four goals and U18 level when deciding on a senior assessment, a regular playing side or a placement at the next review
- **AND** the goals remain in the youth record, the senior follow-up stays open and the age restriction still applies

#### Scenario: The coach has evidence against immediate promotion

- **WHEN** the player dominated much younger opposition but has yet to perform his intended duty in first-team training
- **THEN** the coach can arrange a further assessment or record why another playing route is preferable without making a selection promise

### Requirement: The owner follows up an isolated first-team appearance

At the next weekly review after a player's first competitive first-team appearance for this owner, the club SHALL identify his next realistic opportunity, the evidence for it and when to review it. The review SHALL cover manual and automatic arrivals, academy players and guests from other squads. It SHALL retain the first appearance in the record even when it lasted less than a minute. It SHALL distinguish a continuing senior role from a single appearance, including one outside a formal trial.

When the player has no continuing role, the club SHALL reconsider his route by the next review after three further eligible first-team fixtures without a start or meaningful use, earlier if his opportunity disappears or waiting would cost a viable window. Another brief substitute appearance alone SHALL NOT restart the wait. The club SHALL compare actual minutes, duties and upcoming fixtures with a credible trial, regular development football and a permitted placement. It SHALL retain a decision and a due date across squad changes and season boundaries.

#### Scenario: An emergency substitute returns to the reserves

- **WHEN** a new winger plays five minutes as cover, returns to the U20s and misses the next three eligible senior fixtures while the regular winger is fit
- **THEN** the club records one appearance and five minutes, and decides whether he can compete for a particular upcoming fixture or needs another route
- **AND** if there is no suitable home role and he and the owner agree to seek a loan, staff pursue it in time for the next viable registration opportunity, even though he had an appearance this season

#### Scenario: A second brief entry and a change of season

- **WHEN** a player without an established role makes another stoppage-time appearance and a season ends before his follow-up is resolved
- **THEN** both appearances count, the player remains outside the zero-appearance cohort and his outstanding review survives the reset
- **AND** the same result processed twice adds no appearance or second review

#### Scenario: The player has earned a role

- **WHEN** a player follows his debut with the agreed starts in his position and the club can continue to field him
- **THEN** the coach updates his role from that evidence and closes the outstanding follow-up without staging an unnecessary loan

#### Scenario: Some dates were unavailable

- **WHEN** injury, suspension, international duty or a binding registration restriction prevents participation
- **THEN** the affected fixtures do not consume eligible chances and the club reviews the route on recovery or a change in eligibility
- **AND** leaving a fit, eligible player off the matchday list counts as a missed opportunity

### Requirement: An occasional guest game leaves a missing programme visible

A club SHALL distinguish its player's regular programme from occasional guest use. At each due review it SHALL test whether the next available competitive fixtures actually offer the player a sustainable role. A lone guest appearance SHALL NOT defer action for an otherwise idle player until that appearance expires from recent history. A confirmed absence of fixtures SHALL prompt a decision even without an eligible omission. The owner SHALL consider the player's age, development, permission, actual cover needs and available matches across all squads.

#### Scenario: Four goalkeepers share a squad without fixtures

- **WHEN** one keeper played once as a guest, another is required for senior cover, the regular squad has no league or fixtures and there is only one credible development place
- **THEN** the club allocates that place at most once, records the specific cover obligation and decides separately how to find games for each remaining keeper
- **AND** a willing, releasable keeper can be offered for a suitable competitive loan while remaining available for eligible matches at home

#### Scenario: A younger player already has a working route

- **WHEN** a young midfielder is playing regularly for a suitable academy team or his registered league is waiting to publish its fixtures
- **THEN** staff can continue the development plan or recheck the calendar on a stated date, without inventing a senior grievance, a missing competition or compulsory loan
