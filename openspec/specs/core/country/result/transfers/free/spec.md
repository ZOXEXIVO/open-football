# core/country/result/transfers/free Specification

## Purpose
The country's daily free-agent market decides which unattached or out-of-contract players a club signs, against
which request, and in what role. A free signing must answer a real squad need, and the player must be told the truth
about his place.

## Requirements

### Requirement: A free-agent signing meets the terms of the request it fills

A club SHALL use the ability floor of its open request and rank eligible free agents using the request's preferred age range, expected service, price and suitability for the job. Crossing a preferred birthday SHALL change the ranking gradually. Competition eligibility rules SHALL still apply. A zero fee MAY lower a floor based on playing level. The required improvement over an incumbent SHALL still apply in full. A player's career pressure SHALL affect his own acceptance.

#### Scenario: A desperate keeper below the incumbent cannot fill an upgrade request

- **WHEN** the available keepers fall below the improvement required over the current number one
- **THEN** the club leaves the request open

#### Scenario: A cover request admits a zero-fee candidate just below its level floor

- **WHEN** a cover request has no improvement requirement and the candidate meets its discounted level floor
- **THEN** the club may sign him

#### Scenario: An available successor crosses the preferred age

- **WHEN** an otherwise suitable free agent passes the preferred upper age between the search and the offer
- **THEN** the club can still sign him for the succession request and weigh the service he would give after the handover

#### Scenario: The request's age band binds

- **WHEN** two free agents offer equal ability, suitability, expected service and costs, and only one is within the request's preferred range
- **THEN** the club ranks the candidate within the range first and keeps the other eligible

### Requirement: No free-agent signing lands surplus on arrival

Before making a binding commitment, the club SHALL assess the forecast squad at the joining date for every free-agent route. Request matching, staged depth negotiations, emergency fills, market clearing and pre-contracts for senior roles SHALL assess the actual vacancy and decline a player forecast to arrive surplus. A signing can displace a weaker incumbent and a squad too thin to field a side may still take available cover. For a named U18 or U19 vacancy the club SHALL assess the youth team's need, registration room and the player's eligibility at arrival. Both routes SHALL respect the club's budget, registration policy and existing commitments. A subsequent change of assessment SHALL NOT void a signed deal.

#### Scenario: A fourth keeper below the third is refused
- **WHEN** a club already carries three senior goalkeepers and a free agent considered for its first team ranks below all three
- **THEN** the club declines the proposed senior signing

#### Scenario: A better keeper may displace the weakest
- **WHEN** a free agent would outrank the club's third goalkeeper
- **THEN** the squad-fit rule does not block him, though every other gate still applies

#### Scenario: Market clearing skips stocked position groups
- **WHEN** the market-clearing pass looks for a landing club for a long-unemployed goalkeeper
- **THEN** a club where he would arrive surplus is not a candidate, however well his quality band fits it

#### Scenario: A deal in flight is dropped once the position fills
- **WHEN** a staged free-agent pursuit or proposed pre-contract reaches its final review and the position has filled before signature
- **THEN** the club declines to make the commitment if the player would now arrive surplus

### Requirement: A free agent is offered the role his arrival would give him

The offered role SHALL reflect the projected squad on the joining date. For a first-team signing the club SHALL apply its monthly status criteria and level cap to the candidate and his position group, accounting for actual competition for the intended side and duty. A named U18 or U19 arrival SHALL carry a prospect role with the agreed youth team. The offer SHALL govern acceptance and any sporting promise. The club MAY offer a more modest role than the projection. A senior backup or lower offer carries no squad-status promise.

#### Scenario: A third keeper is offered a backup's role
- **WHEN** a free agent would rank behind the buying club's two best goalkeepers
- **THEN** the offer prices a backup role and installs no role promise
- **AND** the squad status he holds after the next monthly pass is the role he was offered

#### Scenario: A real upgrade is promised what he will get
- **WHEN** a free agent would rank first in his group and clears the club's key-player level
- **THEN** he is offered and promised a key role
- **AND** the monthly pass does not demote him below it while the promise binds

#### Scenario: A pre-contract uses the same projection
- **WHEN** a club agrees a pre-contract for a first-team role with a player whose contract at another domestic club is expiring
- **THEN** the promised role reflects his projected rank for the intended duty at arrival within the buyer's first-team position group

#### Scenario: A U19 recruit turns 20 before a pre-contract takes effect

- **WHEN** a player is 19 today and a domestic club has an open U19 role
- **THEN** the club can offer that role for a joining date through the day before his 20th birthday, subject to the other signing conditions
- **AND** a joining date on or after his 20th birthday makes him ineligible for that offer

#### Scenario: A nominal gap at full-back
- **WHEN** a free right-back would rank above the club's left-backs but has no evidence he can perform their job and two established right-backs are ahead of him
- **THEN** the left-sided vacancy cannot justify promising him a regular starting role

### Requirement: A free agent's acceptance respects his level floor

A free agent SHALL carry a level floor read from his ability, his name and his held summit, with no current division
to cap it, and with his career pressure acting as his market resignation so the floor falls the longer he stays
unsigned. His willingness to sign SHALL drop as the buyer's division sits further under that floor, on every route that
asks him: request matching, staged depth negotiations, emergency fills and the market-clearing pass. A pre-contract
SHALL read the floor of the employed player he still is.

This SHALL only narrow what he will accept. It SHALL NOT lower what a club asked for, and it SHALL NOT stop a player's
floor falling far enough for him to find a club.

#### Scenario: Days out of a top-flight club
- **WHEN** a 29-year-old who was a regular in an 8800 division last season has been a free agent for a few days, and a
  club in a 5000 division offers him a key role
- **THEN** he refuses

#### Scenario: A year unsigned
- **WHEN** the same player has been unsigned for over a year and the same club offers again
- **THEN** his floor has fallen far enough that the division no longer stops him signing

#### Scenario: A journeyman has no such objection
- **WHEN** a free agent who has only ever been a regular in a 3000 division is offered a place in a 3000 division
- **THEN** the floor does not reduce his willingness at all

#### Scenario: An employed man's pre-contract
- **WHEN** a regular in a 9000 division, near the end of his deal, is considered for a pre-contract by a club in a 6000
  division
- **THEN** the club is not an acceptable buyer for him

### Requirement: Zero-fee recruitment can act on verified senior appearances

A club SHALL be able to discover and rank a free agent on verified football from before his release, starting with his first senior appearance. Request matching, staged depth recruitment, emergency recruitment and market clearing SHALL receive the same evidence when they consider him. A domestic pre-contract search SHALL read the still-employed player's current evidence. At equal fit and terms, fresh appearances at a meaningful level SHALL increase priority from the first eligible search, including when a club can already see both names. Familiar markets and scouting coverage SHALL determine who hears about him. The role on arrival, vacancy, wage and signing costs, registration and the player's willingness SHALL still govern the signing.

#### Scenario: Two former Madrid academy players become free agents today

- **WHEN** a club with one affordable vacancy considers two newly released 18-year-olds of equal assessed level, position, wage, role fit and release date, and only one played two ordinary official first-team cup cameos
- **THEN** the club ranks the player who played higher and can offer him a contract on its first eligible pass, including when it recruits through the international free-agent pool

#### Scenario: The final months of the contract

- **WHEN** the same prospect makes a senior appearance while eligible for a domestic pre-contract and is later evaluated as unattached
- **THEN** both searches recognise the same appearance once, and only the unattached search applies time spent unemployed

#### Scenario: Emergency cover and market clearing

- **WHEN** a club has one shirt available and two otherwise equal affordable candidates qualify for an emergency or market-clearing pass
- **THEN** recent verified senior involvement can give one candidate priority for that shirt, subject to that route's own urgency and eligibility rules

#### Scenario: A famous last club cannot pay a wage or open a shirt

- **WHEN** the only interested club cannot afford the prospect's wages, would receive him as surplus or cannot register him
- **THEN** those appearances earn no signing there, and an eligible alternative can fill the request

#### Scenario: A prospect stays unsigned

- **WHEN** a player spends several seasons without adding to his two senior appearances
- **THEN** the appearances are still attributable to his former side, their weight in recruitment falls, and his willingness to take a suitable smaller club's offer can increase with unemployment

### Requirement: Continental interest follows the player onto the free market

From the first eligible search after release, clubs following a tournament SHALL be able to find a free agent through the verified continental appearances he made for his former club or a borrower. In a pool with additional eligible tournament observers those appearances SHALL attract more distinct interested clubs than comparable domestic-only football. An existing observer SHALL be able to renew its interest as the fee or availability changes. A club offering a development signing at zero transfer fee SHALL identify the credible home or loan role, check wage and signing costs and disclose how certain the placement is. The player SHALL be able to choose a competing offer for immediate football. If he or his agent discloses a live competing offer, the other club SHALL be able to improve terms within its budget and available role, stand by its offer or withdraw.

#### Scenario: A Europa League prospect is released tomorrow

- **WHEN** two newly released teenagers have equal roles, costs and minutes, only one played those minutes in the Europa League, and two foreign clubs have tournament coverage, suitable vacancies and room to offer
- **THEN** additional clubs can consider the Europa League player immediately, including a club that never approached his former employer, and he can receive competing offers while he is still free

#### Scenario: A free agent can choose the club that will play him

- **WHEN** a well-resourced club offers a free agent a development contract with a credible proposed loan and a smaller club offers a first-team role now on comparable wages
- **THEN** he can choose the smaller club, and if the proposed loan route loses its only viable opening the first club must reassess the offer against its home role and commitments

#### Scenario: An actual second offer changes the negotiation

- **WHEN** a released teenager's Europa League appearances bring two offers and his agent tells the first club that the second offers more starts
- **THEN** the first club can revise its supported role or wage within its limits, or let him choose the rival, and a private scout visit alone gives the agent no competing offer to cite

### Requirement: A free signing for development needs a credible development role

A club SHALL fulfill a development request with a free signing only when its assessment supports improvement and it can offer a credible role for that development. This SHALL apply when a matching player is the only available candidate and when another unresolved request covers the same position. The club SHALL weigh preferred ages gradually and carry the selected purpose into the offer and registration.

#### Scenario: An experienced free agent offers only immediate cover

- **WHEN** a 42-year-old is available at an affordable wage and meets the positional and playing-level requirements, but the club has no evidence or role supporting his further development
- **THEN** the development request stays open and any signing through a genuine cover request records the cover reason

#### Scenario: An out-of-range free agent has documented progress

- **WHEN** a free agent outside the preferred ages has credible evidence of improvement, a viable development role and acceptable terms
- **THEN** the club can pursue him for development and the registration carries the purpose on which the offer was made

### Requirement: An unattached player weighs a lifeline against real choices

A genuine free agent SHALL weigh time without a club, missed windows, recent demand and credible alternatives against the role, security and terms on offer. At high need with no other viable offer he SHALL be willing to take almost any supportable role, including modest cover. A choice SHALL still respect his level floor, employment terms, destination, club fit, affordability and registration. The same evidence SHALL inform ordinary, staged, emergency, clearing and global recruitment.

#### Scenario: F01 A chance after a lost season

- **WHEN** a player unemployed for a season with maximum pressure and no alternatives is offered the only affordable, viable backup contract at a level he accepts
- **THEN** he accepts the modest role and wage even when a comparable newly released regular would hold out

#### Scenario: F02 A free agent with a queue

- **WHEN** a recently released top-flight starter has two live offers of regular football at his level and receives a much weaker offer as cover
- **THEN** he can reject cover, and a zero transfer fee gives the bidder no entitlement to his signature

#### Scenario: F03 A rival offer expires

- **WHEN** a long-unemployed player's only competing offer expires before he decides
- **THEN** his willingness to accept the remaining viable job rises compared with the same decision while both offers were live

#### Scenario: F04 A string of failed approaches

- **WHEN** scouts watch a free agent, a club withdraws and another offers terms he cannot accept
- **THEN** these events supply no live alternative and repeated failure can shift his next preference towards security

#### Scenario: F05 Short rescue or longer security

- **WHEN** a player with little time left to earn compares equally viable offers, a slightly better paid emergency spell and a lower paid contract lasting the next full season
- **THEN** strong need for security can favour the longer guarantee, while a player seeking a quick return to a higher level can take the shorter route

#### Scenario: F06 The risk of another release

- **WHEN** the last club to release a player returns with the same temporary role and an unfamiliar club offers a comparable secure route
- **THEN** the prior release can reduce his faith in the former club's assurances without changing the assessed vacancy

#### Scenario: F07 No job to offer

- **WHEN** a desperate candidate cannot be registered or would fail the club's existing surplus check
- **THEN** his willingness cannot produce a signing

### Requirement: The circumstances of accepting a free offer survive registration

The chosen offer SHALL carry the player's reasons and strength of relief into his new spell once. The comparison SHALL exclude the chosen bid itself, duplicate contacts and later information. Failed, rejected or superseded deals SHALL create no gratitude. Missing employment history SHALL remain unknown.

#### Scenario: F08 The club that took a chance

- **WHEN** a heavily pressured player accepts his only viable offer through any free-agent route and registration succeeds
- **THEN** he starts with stronger gratitude towards that club and a stronger desire to justify the chance than a comparable player choosing among good offers

#### Scenario: F09 A rival bids during processing

- **WHEN** two countries submit viable offers before a decision and the same bids are processed in reverse worker order
- **THEN** the same alternatives inform the eventual winner's arrival and only the actual signing starts a new spell

#### Scenario: F10 A signature agreed while employed

- **WHEN** a regular signs a zero-fee pre-contract before his employment expires or moves on a negotiated zero fee
- **THEN** he gains no rescue effect from the fee or intervening administrative delay

#### Scenario: F11 An uncertain past

- **WHEN** an imported free agent lacks a reliable release date and has no verified earlier offers
- **THEN** his eventual signature reflects the observed search period and cannot imply a year of unemployment before observation

### Requirement: An open request reaches beyond the same few free agents

For an unfilled request the club SHALL distinguish reviewing a candidate from making him an offer. Within a bounded search it SHALL be able to reach another qualified free agent when earlier reviews produce no offer. Repeated searches SHALL give comparable candidates with a prolonged wait since their last offer a chance to be approached. Sporting fit, verified appearances, the request's purpose and required improvement SHALL retain their weight. A club SHALL respect its existing limits on offers and signings.

#### Scenario: The fourth defender is available

- **WHEN** a club has one unfilled request, the first three eligible defenders receive no approach that day and a fourth suitable free agent passes the approach and funding checks
- **THEN** the fourth can receive terms on that pass
- **AND** the first three reviews produce no offers, refusals or claims on the vacancy

#### Scenario: A crowded shortlist stays open

- **WHEN** the same funded request remains open across repeated searches and four equally suitable free agents have each waited at least 90 observed days without an offer
- **THEN** each can reach the club's approach decision across those searches even if their input order never changes
- **AND** a player with a current offer gains no priority for a supposed lack of demand

#### Scenario: A long wait cannot supply an upgrade

- **WHEN** the only overlooked candidate falls short of a required improvement, lacks a credible development role or would arrive surplus
- **THEN** the club leaves that request open regardless of how long he has been without a club

### Requirement: A free agent can find cover work where he last played

When a free agent qualifies for the early search for cover, the market SHALL recognise a verified previous employer in the buying country as local football experience, independently of nationality. The club SHALL still need visibility, a suitable role, an eligible destination and registration room under the player's actual nationality. An unknown former employer SHALL supply no additional connection.

#### Scenario: A foreign defender released locally

- **WHEN** a Brazilian released by a Portuguese club qualifies for early cover and another Portuguese club has a suitable affordable opening and a foreign place
- **THEN** that club can approach him before the wider search opens
- **AND** a comparable player last employed in Brazil with no Portuguese connection receives no such early access through this rule

#### Scenario: A familiar player still needs a foreign place

- **WHEN** the same Portuguese club has exhausted its foreign allowance or is the club that just released him
- **THEN** the local connection cannot produce an offer there

### Requirement: Clubs offer cover on terms they can honour

In early and long-term searches for cover, a free agent SHALL be able to reach another suitable club if the first club cannot support the job or the terms. The club SHALL weigh actual need, familiarity, assessed level, the projected role and total cost. When the ordinary cover wage exceeds available payroll, a club SHALL be able to propose an affordable one-season deal to a flexible free agent within the existing employment and wage limits. The player SHALL decide on the actual terms, retaining his level floor and alternatives. A review that fails before contact SHALL create no offer or player refusal.

#### Scenario: The first club has spent its wages

- **WHEN** two clubs can use a defender, the first cannot fund even the minimum viable contract and the second can offer a suitable job
- **THEN** the second can make an offer on the same search and only its proposal reaches the player

#### Scenario: A season without a club

- **WHEN** a long-unemployed player and a club needing cover can agree a one-season backup contract within available wages and above the applicable floors
- **THEN** the club can make that offer even if its usual quote exceeds its budget
- **AND** a successful registration uses the wage, duration and role he agreed and creates no starting promise

#### Scenario: No realistic job

- **WHEN** every visible club lacks an attainable role, registration room or enough uncommitted funds to make an admissible offer
- **THEN** the player stays available without an invented bid, an early retirement or an unrelated request being marked complete

### Requirement: Competing searches respect existing commitments

A club SHALL count a concrete approach to a free agent once per day across overlapping searches and honour any active talks. Independent clubs SHALL retain the ability to compete. A vacancy, the associated wages and the player's registration SHALL each be committed at most once. The result of resolving the same offers SHALL be independent of worker completion order.

#### Scenario: Two routes reach the same club

- **WHEN** a club has opened personal terms with a free agent and either clearing search reaches the same opportunity
- **THEN** the club sends no duplicate offer and cannot commit the same place to another player

#### Scenario: Two countries compete for one player

- **WHEN** two countries submit viable offers and the player chooses one that remains valid through registration
- **THEN** either order of processing produces one new contract, one pool departure and one registration with the chosen club
- **AND** the other club releases its reservation and retains any unmet need

### Requirement: A club can assess an unattached player without a match record

The free-agent search SHALL use a short position-specific training assessment when a fit player has no public playing level. It SHALL preserve demonstrated match evidence when available and SHALL keep the training assessment separate from verified appearances, development potential and public history.

#### Scenario: An unassessed player demonstrates his position
- **WHEN** a player without a public rating completes the assessment after entering the free-agent pool
- **THEN** the same estimated level is available for recruitment and registration
- **AND** ordinary visibility, sporting, financial and registration requirements still apply

### Requirement: A binding pre-contract survives a change in sporting plans

A signed future deal SHALL reserve the agreed role's capacity, budget and projected registration space from its effective date across all recruiting routes. A reservation SHALL NOT itself grant playing rights. At arrival the club SHALL honour the signed deal once and replace its reservation with the actual commitment. A new manager, weaker scouting report, filled position or unavailable place on a competition list SHALL NOT cancel the deal. A failed submission SHALL record the specific restriction and next opportunity for registration. Early termination SHALL require mutual agreement or a valid ground under the agreement or applicable rules.

#### Scenario: The club recruits another left-back
- **WHEN** a player signs a pre-contract in January for a July start at left-back and a new manager prefers another signing in June
- **THEN** the July arrival still takes effect and processing it twice creates one spell
- **AND** a subsequent proposal cannot spend the same promised minutes or registration space

#### Scenario: There is no place on the list
- **WHEN** the competition reduces its permitted squad size after signature and the club cannot register the incoming player at the first submission
- **THEN** the player joins as agreed and remains unavailable for that competition until admitted
- **AND** the club can plan a later submission or negotiate an agreed exit without treating an omission as a cancellation
