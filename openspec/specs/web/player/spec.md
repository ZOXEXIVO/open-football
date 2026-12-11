# web/player Specification

## Purpose
Describes the web pages and mutating actions available for a single player, identified by slug: overview
(attributes/statistics), awards, contract, career-events feed, career history, match log, relations web, personal
profile (personality/happiness/mind), and manual roster-editing actions (release, transfer, loan, contract edit).

## Requirements

### Requirement: Player overview page
The system SHALL provide, for a player identified by slug, an overview page with identity, technical/mental/
physical/goalkeeping skill ratings, contract summary, market value, position map, loan status, and a
per-competition statistics breakdown for the season in progress. The header SHALL always show separate Ability and Potential star ratings using the shared presentation for available and missing assessments.

#### Scenario: Active squad player
- **WHEN** a user requests the overview page for a player currently on a team's roster
- **THEN** the system SHALL return contract terms, Ability and Potential star rows based on the team's head coach's evidence when one is present, market value, skills,
  position coverage, loan direction when on loan, and one statistics row per competition (friendly, cups, league,
  then any national-team competitions played this season), each with played/goals/assists/cards/rating

#### Scenario: Retired or free-agent player
- **WHEN** the resolved player has no current team (retired or unattached)
- **THEN** the system SHALL return the overview with no contract, no team-scoped fields, and a subtitle of
  "retired" or "free agent" as appropriate, still including career statistics rows and both star rows based on the accessible playing record

#### Scenario: Debug query parameter
- **WHEN** a user requests the page with a `debug` query parameter present
- **THEN** the system SHALL additionally return the existing condition, fitness, form, injury and training diagnostics
- **AND** the response SHALL omit the stored current ability and potential ability from visible text, hidden fields, scripts and serialized data for active, unattached and retired players

#### Scenario: Slug redirect
- **WHEN** the requested player slug does not match the player's canonical current slug
- **THEN** the system SHALL redirect to the canonical slug

### Requirement: Player awards page
The system SHALL provide, for a player, an awards page summarizing career awards: a lifetime summary (weekly/
monthly/season/global totals), a past-12-months chart, and one block per league/competition the player has won
awards in (most recent first), each broken into weekly/monthly/season/silverware/global award tallies.

#### Scenario: Player with award history
- **WHEN** a user requests the awards page for a player who has won at least one award
- **THEN** the system SHALL return the summary totals, the 12-month chart, and a league block per distinct
  league/competition (plus a global block for Continental/World Player of the Year, only when won), each block
  showing tallies for every award category won there

#### Scenario: Player with no awards
- **WHEN** the player has never won an award
- **THEN** the system SHALL return the page with zeroed summary tiles, no chart, and no league blocks

### Requirement: Player contract page
The system SHALL provide, for a player, a contract page with current club contract detail (salary, dates, squad
status, transfer-listed state, bonuses, clauses) and, when applicable, loan contract detail (parent/borrower,
loan salary, match fee, wage contribution, minimum appearances).

#### Scenario: Contracted player
- **WHEN** the player holds an active club contract
- **THEN** the system SHALL return salary (weekly and annual), contract type, squad status, shirt number, start/
  expiry dates with a human-readable remaining-time label, transfer-listed status, and every bonus and clause on
  the contract with localized labels and formatted values

#### Scenario: Player currently out on loan
- **WHEN** the player has an active loan contract
- **THEN** the system SHALL additionally return the loan's parent and borrowing clubs, loan salary and
  expiration, and optional match-fee/wage-contribution/minimum-appearance terms

#### Scenario: Free agent
- **WHEN** the player has no contract
- **THEN** the system SHALL return the page with no contract detail, no bonuses, and no clauses

### Requirement: Player career-events feed page
The system SHALL provide, for a player, a chronological feed combining four sources: happiness events (things
that happened to him), decision-register entries (roster/contract decisions the club made about him), mind
journal notes (his own formed wants and convictions), and career chapters (the turning points of his career) — each
event carrying a positive/negative/big classification and, where available, cause/evidence detail and a follow-up hint.

#### Scenario: Requesting the events feed
- **WHEN** a user requests the events page for a player
- **THEN** the system SHALL return happiness events (routine noise filtered out), every decision-register row
  (unlimited, unlike the happiness feed which is capped), every mind journal note and every career chapter, merged and
  sorted newest-first

#### Scenario: Legacy Decisions tab link
- **WHEN** a user requests the retired `/decisions` URL for a player
- **THEN** the system SHALL respond with a permanent redirect to the player's events page

#### Scenario: A chapter in the feed
- **WHEN** a player's feed includes the day he arrived at the level he dreamed of
- **THEN** the event names the club and the division, and is classified as big and positive

### Requirement: Player events severity and mood filter
The player's events page SHALL let the reader filter the feed by severity and by mood.

Every card SHALL belong to exactly one severity bucket: Minor, Moderate, Serious or Major when the card carries that
severity, and Unrated when it carries none. Unrated covers decision-register rows, mind-journal notes, and happiness
events with no attached context. Every card SHALL also belong to exactly one mood bucket: Positive, Negative or
Neutral, matching the card's existing positive/negative/neutral classification.

The page SHALL show one compact filter toolbar above the feed, holding two visibly separate groups. Each group SHALL
have its own localised label: a Severity group (Minor, Moderate, Serious, Major, Unrated) and a Mood group (Positive,
Negative, Neutral). Each toggle SHALL be a small chip showing a dot in its bucket's accent colour and its localised
label, with no card count. Every chip SHALL be on when the page loads, and a switched-off chip SHALL look switched
off. Assistive technology SHALL announce each group by its visible label. A card SHALL be visible only when both its
severity chip and its mood chip are on.

Filtering SHALL happen in the browser without a page reload or a new request. The filter state SHALL NOT be written
to the URL and SHALL NOT persist across page loads. Adding the filter SHALL NOT change which cards the feed contains,
their order, or how each card is rendered.

#### Scenario: All tiles on at page load
- **WHEN** a user opens the events page for a player with a non-empty feed
- **THEN** the page SHALL show a Severity group with five chips and a Mood group with three chips, each chip on,
  with a label and no count
- **AND** every card in the feed SHALL be visible

#### Scenario: The two groups read as separate filters
- **WHEN** the filter toolbar is shown
- **THEN** each group SHALL be preceded by its own label ("Severity", "Mood" in English), and the two groups SHALL
  be visually divided from each other
- **AND** each group SHALL be exposed to assistive technology as a group named by that label

#### Scenario: Compact on desktop
- **WHEN** the events page is viewed at desktop width (1280px) in English
- **THEN** both groups SHALL sit on a single toolbar line no taller than one chip plus its padding

#### Scenario: Buckets with no cards still show a tile
- **WHEN** a player's feed contains no Major cards
- **THEN** the Major chip SHALL still appear, and toggling it SHALL leave the visible cards unchanged

#### Scenario: Unchecking a severity tile hides its cards
- **WHEN** the user switches off the Minor chip
- **THEN** every Minor card SHALL be hidden, every other card SHALL stay visible, and the Minor chip SHALL look
  switched off
- **AND** switching the Minor chip back on SHALL show those cards again in their original positions

#### Scenario: Unrated tile covers every card without a severity
- **WHEN** the user switches off only the Unrated chip
- **THEN** every decision-register row, every mind-journal note and every happiness event without a severity
  SHALL be hidden
- **AND** every card with a Minor, Moderate, Serious or Major pill SHALL stay visible

#### Scenario: Unchecking a mood tile hides its cards
- **WHEN** the user switches off only the Neutral chip
- **THEN** every neutral card (including every decision-register row) SHALL be hidden, and every positive and
  negative card SHALL stay visible

#### Scenario: Severity and mood combine
- **WHEN** the user leaves only the Serious and Major severity chips and only the Negative mood chip on
- **THEN** exactly the cards that are both Serious-or-Major and negative SHALL be visible

#### Scenario: Visible count follows the filter
- **WHEN** the user changes any chip
- **THEN** the panel's card count SHALL show the number of cards now visible

#### Scenario: Every card filtered out
- **WHEN** the chips that are on leave no visible card
- **THEN** the panel SHALL show a localised line saying no events match the selected filters, distinct from the
  "no events recorded yet" empty state
- **AND** switching on a chip that brings any card back SHALL remove that line

#### Scenario: Empty feed shows no filter
- **WHEN** a player has no events at all
- **THEN** the page SHALL show the existing "no events recorded yet" empty state and SHALL NOT show the filter
  toolbar

#### Scenario: Keyboard operation
- **WHEN** a keyboard user tabs to a chip and presses Space
- **THEN** the chip SHALL toggle exactly as a pointer click does, with a visible focus indicator

#### Scenario: Localised labels in every locale
- **WHEN** the events page is requested in any supported locale (`en`, `de`, `es`, `fr`, `ja`, `pt`, `ru`, `tr`,
  `zh`)
- **THEN** both group labels, every chip label and the filtered-empty line SHALL render in that locale's own copy,
  never as a raw i18n key

#### Scenario: Phone-width layout
- **WHEN** the events page is viewed at phone width (640px or narrower)
- **THEN** each group SHALL sit on its own line with its label in front, its chips SHALL wrap within the panel, and
  the page SHALL NOT scroll horizontally

### Requirement: Player career history page
The system SHALL provide, for a player, a season-by-season career table (club, loan flag, transfer fee, division,
per-competition breakdown, and season totals) plus career-aggregate totals.

#### Scenario: Requesting the history page
- **WHEN** a user requests the history page for a player
- **THEN** the system SHALL return one row per season played, each attributing the correct division for that
  historical season (not the club's current division), a competition breakdown (league/cups/friendly) per row,
  and aggregate career totals across every season

#### Scenario: Season in progress after a division change
- **WHEN** a player's club was promoted or relegated at the last season end and the user requests the history page
  during the new season
- **THEN** the in-progress season's row SHALL name the division the club is playing that season in, the same division
  the club's own page and fixtures show, and SHALL NOT name the division the club left
- **AND** the season just closed SHALL still name the division the club played it in

#### Scenario: Retired or free-agent player
- **WHEN** the player has no current team
- **THEN** the system SHALL still return the full season history and career totals, with team-scoped page chrome
  omitted

### Requirement: Career history shows every loan spell and only meaningful parent spells

The career history page SHALL show a loan row for every loan spell, even with zero appearances. A parent-club row SHALL appear when the player made at least one official senior appearance there or carries a fee proving a real spell. A zero-appearance, no-fee parent row SHALL appear only when no visible loan row represents the season and it is the season's sole record or covers at least 40% of the season's days. A recorded loan return or debut/origin status SHALL NOT by itself make it visible.

#### Scenario: A loan row with no appearances still appears

- **WHEN** a player spends a season on loan and makes no senior appearance for the borrower
- **THEN** the career history still shows the loan row with the borrower and the loan flag
- **AND** the row is not dropped as an empty season

#### Scenario: A bare parent registration is hidden during a loan

- **WHEN** a player is on loan for the season and has a zero-appearance parent registration covering no meaningful part of it
- **THEN** the parent row is hidden
- **AND** the loan row alone represents that season

#### Scenario: A zero-appearance return to the parent is hidden

- **WHEN** a player returns from a loan, makes no appearance for the parent, pays no fee, and the loan row is visible
- **THEN** the parent row is hidden even when its registration covers at least 40% of the season
- **AND** the loan row alone represents that season

#### Scenario: A single official appearance keeps the parent row

- **WHEN** a player returns from a loan and makes one official senior appearance for the parent in that season
- **THEN** the parent row is shown above the loan
- **AND** it reports that appearance instead of being hidden as an empty registration

#### Scenario: A parent row with meaningful coverage is kept

- **WHEN** a season has no visible loan row and a zero-appearance parent row covers at least 40% of that season's days
- **THEN** the parent row is shown

#### Scenario: The debut record is kept

- **WHEN** a player's first senior season is a zero-appearance parent registration and no visible loan row represents the season
- **THEN** that debut row is shown
- **AND** a debut registration in a season represented by a loan is hidden
- **AND** later empty parent registrations do not inherit that protection

### Requirement: Career history keeps consecutive loan seasons contiguous

When a loan is followed by a return to the parent and the parent row is visible, the parent row SHALL appear above the loan it returned from. A visible parent registration that did not follow a loan SHALL stay below the loan. A hidden zero-appearance parent registration SHALL NOT split consecutive loan seasons, which SHALL remain adjacent.

#### Scenario: Two consecutive loan seasons with a zero-appearance return

- **WHEN** a player spends two seasons on loan at the same borrower and returns to a parent where he makes no appearance and pays no fee
- **THEN** the parent registration is not shown
- **AND** the two loan seasons remain adjacent

#### Scenario: An early return from the final loan with meaningful coverage

- **WHEN** the final loan of a multi-season spell ends early in the season and the player appears for his parent in the rest of it
- **THEN** the parent row appears above that final loan
- **AND** the loan seasons remain adjacent

#### Scenario: An early return from the final loan without appearances

- **WHEN** the final loan of a multi-season spell ends early in the season and the player makes no parent appearance in the rest of it
- **THEN** the parent row is not shown
- **AND** the loan seasons remain adjacent

#### Scenario: A pre-loan parent stop stays below

- **WHEN** a player has a visible parent spell before the loan in the same season
- **THEN** that parent row stays below the loan
- **AND** it does not split the loan seasons

#### Scenario: A last-day return does not create a split

- **WHEN** a loan runs to the season's last day and the parent registration that follows has no in-season time, no fee and no continuation
- **THEN** the parent row is not shown between the loan seasons
- **AND** the loan seasons remain adjacent

### Requirement: Player match log page
The system SHALL provide, for a player and an optional season filter, a chronological list of every match they
appeared in across their career (not merely their current team's schedule), with opponent, competition, home/away
and result. Each match SHALL be filed under a season as follows:
- a league, youth sub-league, domestic cup or playoff match under its own competition's season calendar;
- a continental tie under the season calendar of the domestic league of the club the player represented in it;
- an international under the same season as the player's nearest preceding club match, else the nearest following
  one, else the season calendar of their national team's country's top division.

#### Scenario: Requesting the full match log
- **WHEN** a user requests the matches page for a player with no season filter
- **THEN** the system SHALL gather every match on record for that player from match records rather than the
  current team's fixture list, including youth football, pre-transfer matches and matches from a spell between
  clubs, and SHALL show the most recent season that has matches

#### Scenario: Filtering by season
- **WHEN** a user requests the matches page with a `season` query parameter
- **THEN** the system SHALL return only the matches filed under that season and offer the seasons with recorded
  matches as navigable options

#### Scenario: Filtering by year
- **WHEN** a user requests the matches page with the retired `year` query parameter and no `season` parameter
- **THEN** the system SHALL ignore the parameter and show the most recent season that has matches

#### Scenario: Autumn-spring campaign stays together
- **WHEN** a player's league runs August to May and they played in it in October 2026 and March 2027
- **THEN** both matches SHALL appear under the same `2026/27` stop

#### Scenario: Calendar-year league
- **WHEN** a player's league runs February to December and they played in it in March 2026 and November 2026
- **THEN** both matches SHALL appear under a stop labelled `2026`

#### Scenario: International during the club season
- **WHEN** a player whose club league runs August to May earns a cap in March 2027, after a club match in that
  league in February 2027
- **THEN** the cap SHALL appear under the `2026/27` stop alongside that club football

#### Scenario: Continental tie of a calendar-year club
- **WHEN** a player's club plays in a calendar-year domestic league and they appear in a continental tie in March
  2027
- **THEN** the tie SHALL appear under the `2027` stop, alongside that club's 2027 league campaign

### Requirement: Player relations page
The system SHALL provide, for a player, an ego-centered social graph showing that player plus every teammate in
their shared dressing-room pool with whom they have a bond/friendship/tension/rivalry-tier relationship.

#### Scenario: Player with a squad
- **WHEN** a user requests the relations page for a player currently on a team
- **THEN** the system SHALL return the player as the graph's root node plus each directly related teammate, with
  tier counts

#### Scenario: Player with no squad
- **WHEN** the player is a free agent or retired
- **THEN** the system SHALL return an empty graph rather than an error

### Requirement: Player personal profile page
The system SHALL provide, for a player, a personal/psychological profile: personality radar (eight hidden
traits), morale reading with a positive/negative happiness-factor ledger, current concerns, manager relationship,
favourite clubs, biographical info (age, languages, condition, contract), reputation ladder (current/home/world),
his dream and how it stands, his summit, career plan, active wants, and remembered-club sentiment. A happiness factor
SHALL be listed among current concerns only when the ledger itself rates it a major concern. The club's development
pathway SHALL describe a planned loan as a plan while the player is still at his club, and as a loan only while he is
actually away.

#### Scenario: Requesting the personal profile
- **WHEN** a user requests the personal page for a player
- **THEN** the system SHALL return the personality radar values, a morale score with a named band and a summary
  sentence describing which way the happiness ledger leans, the ledger split into "weighing on him" and "lifting
  him" factors (each sorted strongest first, neutral factors omitted), current concerns, manager bond (when a
  relationship exists), and the reputation ladder across current/home/world reputation

#### Scenario: Player with an active career plan
- **WHEN** the player's mind holds a formed career plan
- **THEN** the system SHALL return the plan's arc, stage, whether it has been voiced, an optional deadline, the
  lowest level he will accept, and the board's mandate purpose when the club bought him for one

#### Scenario: Player with no memories of the current club
- **WHEN** the player has no recorded memory of his current club (e.g. just signed, or currently a free agent)
- **THEN** the system SHALL omit the "what he remembers" block rather than rendering it empty

#### Scenario: A minor factor stays off the concerns headline
- **WHEN** the player's playing-time factor is weighing on him but sits above the major-concern band
- **THEN** it appears in the "weighing on him" ledger as a concern and is not listed among current concerns

#### Scenario: A planned loan reads as a plan
- **WHEN** the club's pathway has marked the player for a loan and he is still at the club
- **THEN** the club's view of him reads "To be loaned out"

#### Scenario: A player away on loan reads as on loan
- **WHEN** the club's pathway has him on a loan and he is currently away at the borrowing club
- **THEN** the club's view of him reads "Out on loan"

#### Scenario: His dream is shown in words
- **WHEN** a user requests the personal page of a player with a dream
- **THEN** the page states what he dreams of, in a sentence that names the club or the level, how firmly he holds it,
  and whether it is alive, being lived, or given up, with the date it last turned

#### Scenario: His summit is shown
- **WHEN** a player has been a regular at some level
- **THEN** the page names the division and club of his summit and when he reached it
- **AND** a player who has never been a regular anywhere shows no summit rather than an empty one

#### Scenario: A retired player's page tells how it ended
- **WHEN** a user requests the personal page of a retired player
- **THEN** the page states whether he lived his dream, and his summit

#### Scenario: New text exists in every language
- **WHEN** the page or the feed is viewed in any supported language
- **THEN** every dream, summit, chapter and refusal line is translated, and no raw key is shown

### Requirement: Manual roster-editing actions
The system SHALL provide mutating actions, invoked against a specific player id, for an editor to directly alter
squad and market state: release to free agency, clear unhappy/injury flags, toggle forced match selection, cancel
an active loan, view/edit contract terms, execute a manual transfer, and execute a manual loan.

A manual transfer SHALL state the move as a fact and complete it through the same signing path the simulation's own
transfers use. It SHALL NOT be refused for the transfer window, the buying club's budget or squad room, or the route
between the two countries. An editor's move is a decision already taken, not a request for one.

Only the club that owns a player can sell the player. A manual transfer SHALL therefore be refused for:

- a player who is out on loan, until the loan is cancelled;
- a move to the club the player is already at.

Neither refusal changes anything.

#### Scenario: Manual release to free agency
- **WHEN** an editor triggers the release action for a rostered player
- **THEN** the system SHALL move the player to the global free-agent pool, clear his contract, record a transfer-
  history entry crediting the release, seed his free-agent market state, and clean up any stale listings,
  transfer-list entries, scouting interest and live negotiations referencing him

#### Scenario: Manual transfer
- **WHEN** an editor submits a transfer action for a player at another club, with a destination club id and an
  optional fee
- **THEN** the system SHALL complete the move as a negotiated permanent transfer completes. That covers:
  - a new contract carrying the squad role the destination depth chart gives the player;
  - the buying board's mandate, and a plan made from it;
  - the fee booked on both clubs: the seller's sale, with its own mandate closed, and the buyer's purchase;
  - the player's sell-on obligations settled;
  - the move on the player's decision record.
- **AND** it SHALL record the deal in transfer history

#### Scenario: Manual signing from the free-agent pool
- **WHEN** an editor submits a transfer action for a player in the free-agent pool
- **THEN** the system SHALL complete the signing as a simulated free-agent signing completes. That covers:
  - a new contract carrying the squad role the destination depth chart gives the player;
  - the buying board's mandate, and a plan made from it;
  - the signing on the player's decision record.
- **AND** it SHALL record the signing in transfer history

#### Scenario: A manual transfer ignores the market's gates
- **WHEN** an editor moves a player to a club with a shut transfer window, an exhausted budget and a full squad
- **THEN** the move completes, and the buying club's books show the fee as spent

#### Scenario: A player on loan is sold by the owner, not the borrower
- **WHEN** an editor submits a transfer action for a player currently out on loan
- **THEN** the request is refused and nothing changes, and once the loan is cancelled the same transfer completes
  with the owning club as the seller

#### Scenario: Manual loan
- **WHEN** an editor submits a loan action with a destination club id and a season count
- **THEN** the system SHALL move the player to the destination roster under a loan contract that references the
  original parent club, set the loan expiration from the borrower league's season end (or a default), adding one
  year per additional requested season, extend the parent contract to cover the loan if needed, and record the loan
  in transfer history
- **AND** the submitted deal SHALL have a zero upfront fee and no appearance fee, contingent payment, purchase clause, minimum appearances or promised playing time. The clubs SHALL share the wage under ordinary loan rules.
- **AND** the contract page SHALL show the loan wage and expiry and omit the match-fee row

#### Scenario: A two-season loan crosses a different calendar
- **WHEN** an editor lends a player for two seasons from a parent whose league closes in December to a borrower whose league closes in May
- **THEN** the loan SHALL expire at the borrower's second May close, not at the parent's December turnover halfway through that season

#### Scenario: A manual loan cannot duplicate an active spell
- **WHEN** the editor submits the loan a second time for a player already on loan, or names the player's own club as the borrower
- **THEN** the action SHALL refuse the request and preserve both clubs' rosters, finances, registration and history

#### Scenario: Editing contract terms
- **WHEN** an editor submits a new salary and/or expiration date (and, if the player is on loan, loan terms) that
  are not already expired
- **THEN** the system SHALL update the contract (and loan, if present, capped to not outlive the parent contract)
  and reject the request if any submitted date is not in the future

### Requirement: The player transfers page explains a listing by its own reason
The player's transfers page SHALL show, beside a transfer or loan listing status, the reason recorded with the club
decision that listed him. A later, unrelated decision SHALL NOT be shown as the listing's reason. When the player
carries no listing, the page SHALL show no listing reason.

#### Scenario: A pathway change after the listing does not replace its reason
- **WHEN** the board loan-lists a player because he needs competitive matches, and a development-pathway change is
  recorded after that listing
- **THEN** the transfers page gives the loan listing's reason as "needs competitive matches", not the pathway stage

#### Scenario: An unlisted player shows no listing reason
- **WHEN** a player carries no transfer or loan listing
- **THEN** the transfers page shows no listing reason, whatever his latest recorded decision is

### Requirement: The player transfers page shows scouting clubs with league context and reputation order

The Scout Monitoring table at `/{lang}/players/{player_slug}/transfers` SHALL group monitoring entries by club identity. Each club SHALL appear as one group with a single Club cell that covers all of the club's scout rows. The Club cell SHALL show the monitoring club's name with its country flag when available. The flag SHALL have an accessible country name in the page language. The club name SHALL link to its team page when a team URL is available. The current senior first-team league SHALL appear below the club name in smaller type and link to the league's canonical country-scoped overview in the current language when that route can be resolved. Distinct clubs that share a display name SHALL remain separate groups.

Every monitoring entry SHALL keep its own row within its club group, retaining its scout name or recruitment department label, status, confidence, watch counts, and any last-observed date. Entries within a group SHALL keep their relative order from the monitoring summary.

The table SHALL show club groups in descending order of the club's senior first-team world reputation. Groups tied on reputation SHALL keep the order of their first entry from the monitoring summary. Groups with unavailable reputation SHALL follow groups with a known value. The panel SHALL count monitoring entries, including multiple entries for the same club and summary entries that have no named scout — not the number of club groups.

#### Scenario: A scouting club has country and league information

- **WHEN** a player has a monitoring entry for Amkar and Amkar's current senior league is Russian Second Division B Ural-Volga
- **THEN** Amkar's single Club cell SHALL show the Russian flag identified as Russia on the English page, Amkar linked to `/en/teams/amkar-perm`, and Russian Second Division B Ural-Volga linked to `/en/leagues/russia/russian-second-division-b-ural-volga` on the line below
- **AND** the URLs and accessible labels SHALL follow the requested language when viewing a localized page

#### Scenario: Club context is incomplete

- **WHEN** some country, current league, or team-route information is unavailable
- **THEN** the group SHALL still show the club name and all available context
- **AND** the club and league names SHALL appear as plain text when each name is known but its destination is unavailable, and any unknown country flag or league name SHALL be omitted

#### Scenario: Several scouts of one club share a single club cell

- **WHEN** a club has two or more monitoring entries for the player, including entries with different scouts, statuses, or confidence values
- **THEN** the club name, flag, and league SHALL be written once for that club and visually cover all of its scout rows
- **AND** each entry SHALL keep its own row with its scout name or recruitment department label, status, confidence, watch counts, and last-observed date
- **AND** the panel count SHALL include every one of the club's entries

#### Scenario: Scouts within a club keep their summary order

- **WHEN** a club's monitoring entries have different last-observed dates in the monitoring summary
- **THEN** the rows inside the club's group SHALL keep the summary's relative order, most recent observation first

#### Scenario: Distinct clubs sharing a display name stay separate

- **WHEN** two different clubs with the same display name both monitor the player
- **THEN** each club SHALL have its own group and its own Club cell, and their entries SHALL NOT be merged

#### Scenario: The higher-reputation club appears first

- **WHEN** the monitoring summary contains a lower-reputation club with a newer observation and a higher-reputation club whose file has an older observation or only summary information
- **THEN** the higher-reputation club's group SHALL appear first
- **AND** each row SHALL retain its scout name or recruitment department label, status, confidence, watch counts, and any last-observed date

#### Scenario: Equal or unavailable world reputation

- **WHEN** several clubs have equal senior first-team world reputation and other clubs have no known reputation
- **THEN** the tied groups SHALL retain the relative order of their first entry from the monitoring summary, with unavailable ratings appearing after every known rating, including zero

#### Scenario: Narrow layout and keyboard navigation

- **WHEN** the table is wider than the available panel space
- **THEN** the table SHALL scroll horizontally inside the panel and keep all six columns, including Last Observed, reachable without page-level horizontal scrolling from the table
- **AND** the table's scroll region SHALL have a localized accessible label and a visible keyboard focus indicator

#### Scenario: No scouting records

- **WHEN** a player has no monitoring entries
- **THEN** the panel SHALL show a count of zero and the localized empty-state message in place of the table

### Requirement: Player Transfers omits the appearance-based interest panel and preserves its history

In every supported language, `/{lang}/players/{player_slug}/transfers` SHALL omit the entire “Scouting and transfer interest” section, including its heading, rows and focusable scroll region. Scout Monitoring SHALL continue to show and count its own monitoring entries. Interested Clubs SHALL continue to show its existing list.

Viewing the page SHALL preserve the club’s dated decisions and original appearance evidence for internal recruitment use.

#### Scenario: A monitored player has a watch and an enquiry on file

- **WHEN** a reader opens the player’s Transfers page in any supported language
- **THEN** the page shows Scout Monitoring once, with its existing club groups, scout rows and entry count
- **AND** the response omits the localized decisions heading, table and scroll region even though both dated decisions exist

#### Scenario: A player has historical interest and no current monitoring

- **WHEN** a reader opens the Transfers page for a player who has a dated interest decision and no monitoring entries
- **THEN** Scout Monitoring shows a count of zero and its localized empty state, and the page omits the decisions panel
- **AND** the club can still retrieve its decision after the request

### Requirement: Player news leads with the facts that distinguish the story

For hat-tricks, substitute contributions, playing-time concerns, assist-led loan reports, scout sightings and sourced transfer rumours, the player News tab SHALL show a localized headline and body whose angle reflects the recorded situation. Each supported situation SHALL have at least two distinct headline/body pairs in each supported press language. Within a pair, the lead and supporting detail SHALL agree. Older stories lacking the new detail SHALL use factual wording supported by what the edition holds.

#### Scenario: Two hat-tricks tell different stories

- **WHEN** one player scores three in a 3–3 draw with North End and another scores three in a 4–0 win over City
- **THEN** the two reports SHALL frame one as sharing the points and the other as victory, naming each opponent and score when displaying the full story.

#### Scenario: A report has fewer facts

- **WHEN** an older hat-trick story records the player and goal count alone
- **THEN** the paper SHALL credit the player with his goals in the selected language, omitting any invented opponent, result, time or quotation.

#### Scenario: A player reads the same edition in another language

- **WHEN** a reader opens an assist-only substitute story in any supported language
- **THEN** the headline and body SHALL convey the assist in that language, with the same match facts, readable names and filled placeholders.

#### Scenario: A scout changes clubs after a return visit

- **WHEN** a reader opens an issue about City's return to watch Mora against North End, after the scout has joined another employer
- **THEN** both pages SHALL still identify City as the watching club and North End as the opponent in that edition. If the scout's name was unavailable at publication, the copy SHALL identify the visitor by club alone.

#### Scenario: A rumour becomes a transfer story

- **WHEN** an agent sounding is reported in one edition and a formal approach is reported in a later one
- **THEN** reopening the first cutting SHALL show the original agent attribution and level of certainty in both its headline and body.

### Requirement: Repeated player coverage varies across published editions

When a weekly paper publishes another enriched story about the same player in the same situation, and its last such report is on that paper's shelf, it SHALL use a different headline/body pair from that report. The player and club pages SHALL show the same published pair for the same story in a given language, including after a later edition appears. The editor's eligibility rules SHALL apply before phrasing is chosen.

#### Scenario: A provider adds a fourth assist

- **WHEN** a parent paper publishes a player's fourth-assist report after having published his third-assist report
- **THEN** the new headline and body SHALL use a different formulation, distinguishable even after substituting the same names and figures into both pairs.

#### Scenario: Reopening the cutting

- **WHEN** a reader returns to the earlier issue after the player changes clubs or accumulates more assists
- **THEN** the earlier report SHALL still give its original tally, borrowing side and phrasing on both the player's and publishing club's News pages.

### Requirement: Clubs retain appearance-led interest and the player Events page explains manager commitments

The simulation SHALL retain each club’s appearance-based watches, enquiries and offers with the date, stage, fielding side, known competition and involvement. Clubs SHALL continue recording new decisions under the existing rules. The evidence behind each decision SHALL remain available internally after a loan return, release or move.

The Events page SHALL show agreed coaching or playing-time commitments and their reviews, with the manager, date, target, delivered evidence and outcome as available. These records SHALL remain readable after a loan return, release or move. Unknown details SHALL be omitted or described as unknown, and the explanations SHALL use the selected language.

#### Scenario: Reading why a club followed a released player

- **WHEN** a club with a suitable vacancy acts on two first-team substitute appearances and a reader opens the free agent’s Transfers page
- **THEN** the recruiting club can still retrieve the fielding side and the two substitute appearances as evidence for the stage it reached

#### Scenario: Following a manager's word across a move

- **WHEN** a player leaves after his manager delivered the training he promised but missed the agreed share of starts
- **THEN** the Events page at the new club identifies the original manager, review date and separate outcomes with the available sessions and eligible starts

#### Scenario: An old record only identifies appearances

- **WHEN** an interest decision relied on an imported record with two verified appearances and unknown minutes
- **THEN** its internal evidence retains the two appearances and the minutes remain unknown

### Requirement: Player history preserves continental interest evidence and explains development signings

Each dated record of continental interest SHALL retain the recruiting club, stage actually reached, and the known tournament, round and involvement that club saw.

The Development tab at `/{lang}/players/{player_slug}/development` SHALL appear immediately after Transfers on every player page. It SHALL show a localized empty state when the player has no recorded development signings.

The Development page SHALL connect a development signing to its stated purpose, the destination and terms actually agreed, support or role reviews and the return decision. A completed sale, subsequent first-team minutes or another agreed loan SHALL be distinguished from an intention. When a financial outcome is reported it SHALL use settled proceeds and costs and identify an unknown cost basis.

#### Scenario: A scout watched the first leg

- **WHEN** a scout opens a file after a late substitute appearance in a Europa League quarter-final, the Transfers page is viewed, and the player starts the second leg a week later
- **THEN** the original watch retains the fielding side, tournament, round and substitute involvement the scout saw
- **AND** a later enquiry or offer is recorded at its own date and stage if the club makes one

#### Scenario: Following a player from purchase to return

- **WHEN** a prospect bought for future first-team service spends a season on loan, receives a review of his eligible minutes and subsequently plays regular senior football for his parent
- **THEN** his history identifies the original intention, borrower, agreed role, actual involvement at both clubs and the date the parent gave him his opportunity

#### Scenario: Following a sale at a loss

- **WHEN** the parent sells a development signing whose known acquisition costs and retained wages exceed the settled receipts
- **THEN** the career account can explain the loss, and a comparable spell with missing purchase costs shows an unknown net result

### Requirement: The player pages explain a change of playing squad

The player overview loan header SHALL show the loan direction and the club on the other side of the loan: for a player loaned in, the header SHALL name the lending club; for a player loaned out, it SHALL name the borrowing club. The header SHALL NOT show the player's current team as a separate team line. For a permanent change of squad within a club, the player's Events feed SHALL show the date, the previous and new squads and the sporting or eligibility reason in the selected language. A review that confirms his placement or a call-up for one fixture SHALL produce zero permanent-move entries.

#### Scenario: Loaned-in player header

- **WHEN** a user opens the profile of a player loaned from Spartak Moscow to Bari U20
- **THEN** the header SHALL show "On loan" with "Loan from Spartak Moscow" and SHALL NOT show a "Team Bari U20" line

#### Scenario: Loaned-out player header

- **WHEN** a user opens the profile of a player loaned from his parent club to a borrowing club
- **THEN** the header SHALL show "On loan" with the borrowing club and SHALL NOT show the borrowing club's team as a separate team line

#### Scenario: First team to U20 for regular football

- **WHEN** a borrower moves a winger from its first team to its U20s for regular football and the user opens his profile
- **THEN** the loan line names his parent club, the U20 roster lists him as an incoming loanee, and his Events feed explains the move once

#### Scenario: A one-game senior call-up

- **WHEN** the winger subsequently appears for the first team as cover for a fixture
- **THEN** the loan header still names his parent club and the call-up creates no permanent promotion entry
