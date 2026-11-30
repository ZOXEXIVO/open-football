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
