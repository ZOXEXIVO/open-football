# core/club/transfers Specification

## Purpose
The club's transfers capability owns its recruitment identity and its offer construction: what kind of players it wants, how hard it negotiates, and the full personal-terms package it puts in front of a target, all derived from board vision and financial stance.

## Requirements

### Requirement: Recruitment identity is composed of four independent policies
The club's transfer recruitment behaviour SHALL be governed by four separate, independently configurable policies — what to sign (philosophy/stance/preference/age), how hard to negotiate, how much to protect resale value, and domestic bias — derived from board vision and financial stance rather than a single scalar aggressiveness value.

#### Scenario: Two clubs share a financial stance but different signing preferences
- **WHEN** two clubs both run a balanced financial stance but one board prefers domestic youth and the other prefers proven experience
- **THEN** their recruitment policies diverge on age preference and domestic bias while their negotiation discipline can remain aligned, because the policies are set independently

### Requirement: Contract proposals carry a full negotiable package
The club SHALL be able to offer a player a contract proposal composed of salary, term, bonuses (signing, appearance, goals, promotion/relegation), release clauses and installment/sell-on terms, and a promised squad role, built from the club's own recruitment and negotiation policy rather than a single flat figure.

#### Scenario: Club negotiates a permanent signing for a first-team role
- **WHEN** the club's transfer strategy builds an offer for a target it intends to promise a first-team role
- **THEN** the resulting personal-terms package prices the wage against that promised status, and attaches signing bonus, agent fee, release-clause and installment terms according to the club's own financial stance and negotiation policy rather than a value computed independently of what was promised

### Requirement: A signing's promised role never exceeds his arrival projection

When the club builds personal terms for a paid signing, the role promise SHALL be the lower of the role its recruitment brief planned and the squad status it projects on arrival from its own assessment. A club SHALL NOT promise a role that its own depth chart gives to somebody else.

For a loan the borrowing club SHALL also cap the offer by the share its coach can give the player for the agreed spell. The player and parent SHALL see the proposed role and scale of competitive involvement before agreement. The signed role and target SHALL travel with the deal through completion. A change that requires a weaker promise before signature SHALL require a fresh appraisal by the parties. A change in the squad after signature SHALL leave the agreed terms in force.

#### Scenario: A successor bought behind the number one

- **WHEN** the club buys a goalkeeper to succeed its current number one, and its own assessment ranks him second in the group
- **THEN** the promise is at most the backup role he will hold

#### Scenario: An upgrade that clears the incumbent keeps the planned promise

- **WHEN** the club buys an upgrade that its own assessment ranks first in his group
- **THEN** the promise is the role the brief planned, capped only by the club's level

#### Scenario: A small borrower offers more football

- **WHEN** a small club can offer a starting shirt for half a season and a larger club can offer only rotation for the same term
- **THEN** their offers reflect their respective roles and remaining fixtures, and each signed loan contract records the role and target the player accepted

#### Scenario: The shirt disappears during negotiations

- **WHEN** a borrower commits the proposed starting shirt to another player before a loan is signed
- **THEN** the borrower reoffers a supportable role or withdraws, and an acceptance of the original promise cannot complete the changed offer

### Requirement: A manager can personally invite a particular player to join

A manager SHALL occasionally choose to approach a particular candidate when the club has an opening and a tactical fit, shared history or sporting aim gives him a reason to intervene. He can put a player he knows forward for the opening before the shortlist is drawn up. An invitation can accompany an admissible permanent, free-agent or loan negotiation. The player SHALL be able to ask for clarity about a job, choose ordinary terms without a special pledge, prefer another offer or stay. A player who turns down the pitch can reconsider if the role or circumstances materially change. The recruitment record SHALL identify the coach, the reason for contact, what he offered and the player's response. Routine negotiations SHALL proceed without a personal invitation. Repeated scans or counteroffers about the same opportunity SHALL NOT generate fresh persuasion.

#### Scenario: A former coach calls about a vacant shirt

- **WHEN** a promoted club needs a player to organise its defence, its manager previously trusted an available veteran outside the current shortlist in that role and can offer the starts
- **THEN** he can put the veteran forward through the ordinary recruitment checks, invite him personally, and the player can choose that project over an otherwise better-paid bench role

#### Scenario: The same words meet different memories

- **WHEN** two otherwise comparable players receive the same offer from a manager, one remembers him keeping his word and the other remembers a broken promise
- **THEN** the first can give his pitch more weight, and the second can turn it down

#### Scenario: Routine cover

- **WHEN** a club negotiates an affordable deal for a cover player and the manager has no special case to make
- **THEN** the deal can reach completion on its ordinary terms without a personal appeal

### Requirement: A sporting pitch records the claim the coach actually made

A coach SHALL be able to offer a specific starting role, to promise that his club will challenge for a named championship or to claim that it will win it within a stated horizon. A coach can also offer to use a player in a particular position his shape supports. A starting or positional promise SHALL name a feasible role and review period. An invitation to compete for a shirt SHALL carry no promise of starting it. The player SHALL weigh a sporting claim against his goals and available evidence about the club, the competition and the person speaking. A bold, weakly supported claim can be discounted or damage the pitch. An invitation SHALL neither override registration or affordability nor alter the sporting result.

#### Scenario: A chance to win a medal

- **WHEN** a title contender approaches a player who wants a medal and the club proposes a smaller role than a competing bidder
- **THEN** he can choose the title project, while a player whose priority is regular football can choose the other club

#### Scenario: A winger wants to play on the wing again

- **WHEN** a player has been covering at full-back and asks whether a manager plans to use him on the wing, where he prefers to play
- **THEN** the manager can offer that position if his shape supports it, explain that the player will have to compete for it, or let the player walk away

#### Scenario: A survival team promises the championship

- **WHEN** the coach claims his club will win the league this season but its squad and table position offer little support
- **THEN** the player can discount the claim or distrust the pitch, and the championship continues to be decided by the competition

### Requirement: A recruiting manager can offer a development commitment the player can judge

In an admissible paid transfer, loan or free signing, a manager SHALL be able to offer an individual coaching focus with a measurable amount of work and a review date. He SHALL ground it in the player's needs and the staff and training time available at the destination. He SHALL state any playing-time undertaking separately, in terms of the starts or minutes his squad plan can support over eligible fixtures. Existing commitments to other players SHALL count against what he can offer. A player SHALL weigh the offer against his recent senior football, career priorities, alternatives and past experience of that coach or club. He SHALL be able to accept, ask for clarity, take ordinary terms or decline. Only agreed terms SHALL bind the parties, beginning when the player joins.

#### Scenario: An offer to a recently released winger

- **WHEN** two clubs offer the same attainable rotation role and wage, and one manager with a credible record offers an agreed block of crossing work by a review date
- **THEN** a winger who wants that development values that offer more and can choose it, and his signed terms preserve the focus, target, promised involvement, speaker and review date

#### Scenario: A prospect wants matches more than coaching

- **WHEN** a prospect with recent first-team involvement wants regular football and weighs a credible smaller-club role against prestigious training alongside an established starter
- **THEN** he can prefer the credible minutes, seek clarification or turn down the move on the same financial terms

#### Scenario: The manager has already offered the shirt

- **WHEN** a buyer or borrower has committed the available starts to an incumbent, or cannot provide the proposed specialist training
- **THEN** it can offer a supportable alternative or ordinary terms, and a material change to an offer already accepted in principle requires a fresh player decision

#### Scenario: A pre-contract takes effect on arrival

- **WHEN** the player accepts the manager's development offer in February for a July arrival, or a borrower makes it for a half-season loan
- **THEN** credited work begins on arrival and the review falls within the agreed spell, including a new decision if the offer's basis changes before signature

### Requirement: The board chooses a development purpose for each acquisition

Before bidding for a prospect, the buyer SHALL compare the value of future first-team service with a plausible return from developing and selling him. It SHALL consider who holds the shirt, when it may open, assessed progress and uncertainty, contract length, likely demand, fee, wages, other acquisition costs and a credible route to football. Club strategy SHALL influence the decision. Two purchases by the same well-resourced club SHALL be able to have different objectives, including when that club primarily competes for trophies. The board SHALL retain its original objective and reason when later circumstances change. A first-team role promised at home SHALL take precedence over a proposed immediate loan.

#### Scenario: One buyer sees two different futures

- **WHEN** a title contender can fund and supervise two prospects, one has a credible route to succeed an ageing starter and the other is blocked long term but has credible resale demand and a distinct willing borrower
- **THEN** it can buy the first for future service and the second for development and sale, protecting money and shirts already committed

#### Scenario: A high future fee still makes a poor purchase

- **WHEN** the plausible proceeds after fees, retained wages and sell-on obligations do not cover the investment, and the player has little prospect of a first-team role
- **THEN** the board can decline or keep watching even though it could afford the asking price today

### Requirement: A seller can negotiate a continuing interest in a prospect

A seller considering an offer SHALL weigh immediate receipts, the difficulty of replacing the player's football and credible future proceeds. It SHALL be able to prefer a deal with a sell-on share or an agreed loan back for a period when that better serves its interests. Both clubs and the player SHALL agree to a loan back under the applicable registration and loan rules. The value of a conditional term SHALL depend on how likely it is to be delivered. Actual payments and player registrations SHALL be recorded once.

#### Scenario: The seller wants to finish the season with its starter

- **WHEN** a smaller club needs its young starter for a promotion campaign and two acceptable bids differ in whether he can stay on loan through season end
- **THEN** it can favour the loan-back proposal, and a deal conditional on that spell can close only when both agreements can take effect

#### Scenario: Cash today or a share of the next sale

- **WHEN** one bid offers more guaranteed cash and another offers less cash plus a sell-on share supported by genuine resale prospects
- **THEN** a seller needing cash now can choose the first and one able to wait can choose the second, with the sell-on recognised as a receipt only when payable and settled

### Requirement: The player decides whether to sign for a club planning to lend him

When immediate first-team football is unlikely and a loan is material to the proposed move, the buyer SHALL disclose the expected home role, the likely loan route, what a borrower has actually agreed and when the parent will review the player's prospects. The player SHALL weigh this against staying or taking another attainable offer. Signing for the parent SHALL leave him a separate decision on a specific loan. A material change to terms he relied on before signing SHALL reopen that decision.

#### Scenario: A permanent shirt at a smaller club

- **WHEN** a teenager who wants continuity compares a smaller club offering regular minutes with a bigger club offering similar wages and an uncertain placement
- **THEN** he can take the smaller club's offer, while a player who values its coaching and accepts the proposed route can choose the bigger club

#### Scenario: The first-team promise contradicts the loan plan

- **WHEN** the player signed on a binding promise to play for the parent's first team and a borrower asks for him immediately
- **THEN** the parent honours the agreed role unless the player accepts a revised plan, and the borrower still needs his consent

### Requirement: Autonomous clubs buy and place prospects in ordinary transfer windows

Across comparable seasons, well-resourced clubs with funded development places and willing borrowers SHALL complete more purchases followed by registered development loans when credible prospects also play in a position covered by a senior search. Clubs with a binding budget, a stronger owned prospect or no credible placement SHALL be able to pass. Verification SHALL follow the same players from their original searches through paid registration, a completed loan and its outcome. It SHALL count eligible club windows, failed or open placements and players still developing when observation ends.

#### Scenario: An ordinary market produces a purchase and a loan

- **WHEN** a title contender starts a window with a funded senior search and a credible succession need in the same position, its scouts can discover an affordable prospect, and a smaller club and the player would accept a development loan
- **THEN** normal scouting, bidding, signing and loan negotiation can register him first with the buyer and then with the borrower, without supplying a completed purchase or a preset loan

#### Scenario: Measuring a buying strategy over several seasons

- **WHEN** matched multi-season runs compare the original market with the revised one across equivalent club budgets, prospects and available borrowers
- **THEN** the comparison shows purchases followed by actual loans per eligible buying-club window, how often the borrower played the prospect, subsequent first-team use at the owner and net results of completed sales, with losses and unfinished careers visible

### Requirement: A recruitment decision carries its intended use into ownership

For a paid transfer or a free signing the club SHALL compare the candidate's attainable job over the intended term with the players who could do it from within, including graduates, eligible returnees and arrivals already agreed. It SHALL consider who gives up minutes, when any future opening is expected, commitments already made, and the fee, wages and registration room the role consumes. A bid for immediate service, succession or resale SHALL retain its distinct justification. A material change before agreement SHALL trigger a review of the proposed job and fresh consent to any weakened promise. Completion SHALL carry the agreed terms and acquisition objective into the owner's plan. A permanent arrival without a negotiated case SHALL still receive the existing role-derived mandate.

#### Scenario: A veteran can bridge one campaign

- **WHEN** an academy defender is credibly on course for next season, needs senior evidence this season, and a veteran will accept an affordable short deal for the current vacancy
- **THEN** the club can prefer the veteran to an otherwise similar signing demanding several seasons as first choice
- **AND** the veteran's plan identifies the handover and the graduate keeps his route to assessed senior football

#### Scenario: A cheap signing would consume a promised shirt

- **WHEN** an affordable free agent needs the same starting role the club has committed to a returning player who will be available and ready by registration
- **THEN** the club offers only a supportable alternative, keeps watching or withdraws, and an incompatible promise cannot reach signature

#### Scenario: A trading club makes two different bets

- **WHEN** the same club can afford a young starter it needs for its own side and a second prospect blocked at home with a credible borrower and a positive expected net return
- **THEN** it can give the first a future in its team and the second a resale objective, each with a separate route to football
- **AND** if the second player's only placement falls through before agreement, the club revises or drops his acquisition case

### Requirement: The desk checks its past delivery before committing to the same route

When a proposed acquisition depends on the club's ability to develop, place or replace a player, the desk SHALL use recent comparable outcomes it can substantiate. Relevant evidence includes the minutes it actually provided, placements that succeeded or fell through, a handover still outstanding, and net receipts already realised on comparable sales. Forecast fees and unplayed promised minutes SHALL remain forecasts. A credible change in capacity or opportunity SHALL allow the club to pursue the route again.

#### Scenario: An apparent development place has repeatedly failed to materialise

- **WHEN** an earlier signing is still waiting for the only plausible borrower or the same share of a first-team shirt, and the desk considers another prospect depending on that opportunity
- **THEN** the club discounts that route and defers the second deal unless it can provide a distinct credible place
- **AND** a later affordable placement with actual capacity can reopen the case

#### Scenario: Apparent profits did not survive settlement

- **WHEN** two clubs consider comparable resale projects and one has repeatedly realised much less from similar deals after retained wages and sell-on obligations than its forecasts assumed
- **THEN** its desk gives the same optimistic resale forecast less weight, can bid less or pass, and can still pursue the player for a justified first-team role
