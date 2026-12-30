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

For the season in progress, the Statistics table SHALL show one Competition row for each distinct club competition played across all clubs and squads. It SHALL show each competition’s own name and figures, including starts, substitute appearances, position-specific statistics and average rating. It SHALL use a localized generic label for an unidentified competition. A known current senior division SHALL appear once even before a first senior appearance. Previous registrations with no games and empty friendly competitions SHALL add no rows.

#### Scenario: Active squad player
- **WHEN** a user requests the overview page for a player currently on a team's roster
- **THEN** the system SHALL return contract terms, Ability and Potential star rows based on the team's head coach's evidence when one is present, market value, skills,
  position coverage, loan direction when on loan, and one statistics row per competition (friendly and youth leagues first, then club cups and continental championships, then local senior leagues, then any national-team competitions played this season), each with appearances, goals and assists or goalkeeper figures, cards and rating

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

#### Scenario: Two youth leagues in the same season

- **WHEN** a player starts one Serie A U18 game for Juventus and two Premier League U19 games on loan at Spartak Moscow in the same season
- **THEN** Statistics shows separate Serie A U18 and Premier League U19 rows with one and two starts respectively
- **AND** neither row includes the other competition’s figures, and there is no additional friendly total

#### Scenario: A loan before the first senior game

- **WHEN** the current borrower is Spartak Moscow, the player has played only for Spartak U19 this season and his former Juventus registration has no games this season
- **THEN** Statistics shows Premier League U19 with its actual figures followed by Premier League with zero appearances
- **AND** there is no empty Serie A or Serie A U18 row

#### Scenario: Ordering a full season across countries

- **WHEN** the player has appeared in two friendly leagues, a domestic cup, a continental club championship, two local senior leagues and a national-team competition this season
- **THEN** both friendly leagues appear first, followed by the domestic cup and continental championship, then both local leagues, then the national-team competition
- **AND** reopening the page with the same results preserves the order and figures

### Requirement: Contracted to on a player profile always identifies the Main team

Whenever the player overview displays “Contracted to” in any supported language, it SHALL show the exact display name of the contracting club’s Main team and link to that team’s page in the current language. This applies to every squad, including B, Second, Reserve and all youth teams. The Main team’s name SHALL take precedence even when the club record has a different name. The title, subtitle and squad navigation SHALL retain the player’s actual assignment.

The field SHALL NOT fall back to another squad. If the Main team has no usable slug, its name SHALL appear as plain text. If the Main team cannot be identified, the field SHALL show the localized unknown value without a link.

#### Scenario: Alisherov plays for Fiorentina U20

- **WHEN** a reader opens Nursultan Alisherov’s English overview while he is contracted to Fiorentina and assigned to Fiorentina U20
- **THEN** the line reads “Contracted to Fiorentina” with “Fiorentina” linked to `/en/teams/fiorentina`
- **AND** the subtitle links “Fiorentina U20” to `/en/teams/fiorentina-u20`

#### Scenario: A B team has its own senior identity

- **WHEN** a player is assigned to Östersund B, which has its own senior league and appears before Östersund in the club’s team list
- **THEN** the English contract line links “Östersund” to `/en/teams/ostersund`
- **AND** the subtitle still identifies Östersund B and History retains the player’s B-team appearances

#### Scenario: A Second team and the club record have distinct names

- **WHEN** a player joins the Second team “City 2” at a club recorded as “City Football Club” whose Main team is “City” with slug `city-fc`
- **THEN** the English line reads “Contracted to City” and links to `/en/teams/city-fc`
- **AND** the subtitle still identifies City 2

#### Scenario: A player changes squads at the same club

- **WHEN** a player moves between Main, Reserve and youth squads while keeping his contract
- **THEN** the contract name and destination stay the same as the subtitle follows each move
- **AND** changing the page language translates the label and updates the link’s language prefix

#### Scenario: The Main team has no usable destination

- **WHEN** only a secondary squad has a usable page
- **THEN** the contract field shows the Main team’s name as plain text if known, or localized unknown text otherwise
- **AND** the field contains no link

#### Scenario: The overview shows another status

- **WHEN** the overview shows an incoming or outgoing loan, free agency or retirement
- **THEN** its existing status and loan direction where applicable remain intact and no “Contracted to” line is added

### Requirement: Player awards page
The system SHALL provide, for a player, an awards page summarizing career awards: a lifetime summary (weekly/
monthly/season/global totals), a past-12-months chart, and one block per league/competition the player has won
awards in (most recent first), each broken into weekly/monthly/season/silverware/global award tallies.
Domestic and continental cup wins SHALL count separately as team silverware in the appropriate competition.

#### Scenario: Player with award history
- **WHEN** a user requests the awards page for a player who has won at least one award
- **THEN** the system SHALL return the summary totals, the 12-month chart, and a league block per distinct
  league/competition (plus a global block for Continental/World Player of the Year, only when won), each block
  showing tallies for every award category won there

#### Scenario: Domestic and continental cup medals
- **WHEN** a player has won one domestic cup and one continental club cup
- **THEN** each win contributes once to the relevant competition's total and appears under its own cup category
- **AND** neither medal counts as an individual player of the year award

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

A dream chapter SHALL describe the change on its recorded date and identify the club it concerned when known. A loss of a place SHALL refer to where the player held it. A change in the club or level he aims for SHALL be distinguishable from winning or losing a role.

#### Scenario: Qualification for the Copa Libertadores
- **WHEN** the player's history contains a Copa Libertadores qualification event
- **THEN** the event names the Copa Libertadores group stage in the selected language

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

#### Scenario: A player loses his former place when he moves
- **WHEN** a player leaves Napoli for Juventus on 16 June 2028 and loses a place he had earned at Napoli
- **THEN** the loss names Napoli on 16 June and the separate transfer entry identifies Juventus as the destination
- **AND** the next assessment creates no second loss in the feed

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
per-competition breakdown, and season totals) plus career-aggregate totals. The page SHALL show the historical division and use `YYYY/YY` for every season. The opening year comes from the relevant league's campaign or the documented campaign for an older record. A league playing entirely in 2027 appears as `2027/28` in History.

Each visible row’s expansion SHALL show the senior division even at zero games and one line per other competition played during that spell. The expansion SHALL show each youth or friendly league by its recorded name under the club the player represented, including during an active loan. Friendly and youth appearances SHALL affect only the breakdown and SHALL leave the season and career totals and ratings unchanged.

#### Scenario: Requesting the history page
- **WHEN** a user requests the history page for a player
- **THEN** the system SHALL return one row per visible team, campaign, division and loan or permanent status, with the division played in that season, a competition breakdown for that row and aggregate totals across every season
- **AND** league and official club cup figures count once, with friendly figures confined to the breakdown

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

#### Scenario: An Italian first club and two Swedish loan campaigns

- **WHEN** a player's first record is Juventus U18 in 2026/27, he joins Östersund on loan on 1 August 2026 and his history is viewed on 15 August 2027
- **THEN** the complete order is Östersund 2027/28 (Loan), Östersund 2026/27 (Loan), Juventus 2026/27
- **AND** Juventus appears once under the first team, with zero appearances, no loan label and no invented fee
- **AND** the agreed 2028 season does not appear yet

#### Scenario: The competition rows belong to the displayed season

- **WHEN** the Swedish borrower has 20 league and one cup appearance in 2027, 13 league and one cup appearance in 2026 and the parent has none
- **THEN** the two loan rows show 21 and 14 appearances, their expansions give the corresponding league and cup numbers, and the career total is 35
- **AND** the zero-appearance parent row has its own zero league line and leaves the career rating unchanged

#### Scenario: A loan becomes a permanent move

- **WHEN** Bari buys its loanee for €2M after eight official appearances and he plays five permanent games in the same division and season
- **THEN** the table shows Bari with its fee and five games, then Bari with the loan label and eight games
- **AND** expanding each row shows only its own competitions and the two rows contribute thirteen appearances in total

#### Scenario: The buyout would add a second row with no games

- **WHEN** Bari buys its loanee for €2M in 2026/27 after eight games and he has no permanent appearance there that season
- **THEN** the table shows one Bari row with eight games and the localized equivalent of `Loan + 2M` in the fee column
- **AND** this holds on the day of purchase and after the season closes
- **AND** a 2027/28 permanent debut leaves the amount in 2026/27 and the later fee cell empty

#### Scenario: A loan becomes a free permanent signing

- **WHEN** Bari signs its loanee permanently for free after eight games and he makes no permanent appearance there in that campaign
- **THEN** the table shows one Bari row with eight games and the localized equivalent of `Loan + Free`
- **AND** if the player subsequently appears permanently in that campaign, the new permanent row carries the free-transfer label and the original row reads as a loan only

#### Scenario: A loan charge is distinct from a purchase

- **WHEN** a paid or free loan has no completed permanent purchase at that club
- **THEN** the loan row shows the localized loan label alone, including when a future purchase price was agreed

#### Scenario: Nava plays only for the borrower’s U19 side

- **WHEN** Sebastiano Nava has two recorded Premier League U19 starts on loan at Spartak Moscow and no senior games in 2026/27 and the reader expands that loan
- **THEN** the breakdown shows Premier League with zero and Premier League U19 with two starts and the corresponding goalkeeper figures and rating
- **AND** the loan row stays at zero official appearances, no Juventus row receives those starts and no separate Spartak Moscow U19 season row appears
- **AND** a third U19 start increases the same breakdown line to three

#### Scenario: Ribak plays for his own club’s U18 side

- **WHEN** Yoav Ribak has one Serie A U18 start and no senior games for Juventus in 2026/27 and the reader expands Juventus
- **THEN** the breakdown still shows Serie A with zero and Serie A U18 with one start, and the Juventus row contributes zero to career totals

#### Scenario: Each club retains its own games after a move

- **WHEN** a player has one Serie A U18 start at a visible Juventus registration and two Premier League U19 starts on loan at Spartak Moscow in the same season
- **THEN** expanding Juventus shows only the Italian youth start alongside its senior division and expanding Spartak shows only the two Russian youth starts alongside its senior division
- **AND** the same breakdowns remain after the loan ends and the season closes while those registrations remain visible

### Requirement: Career history shows every loan spell and only meaningful parent spells

The career history page SHALL represent every real loan spell, including the current borrower before the first game, a registered same-day cancellation and complete loan seasons with no appearances. A recorded loan with unknown dates SHALL remain visible. In a longer loan, omit an empty initial overlap when less than 30% remained on arrival and the loan continued. Omit an empty final overlap when it covered less than 40% before the loan ended. It SHALL retain the first recorded club even for an immediate loan from its youth squad. Only the earliest real career record has this protection. Non-owning squads such as youth and reserve teams SHALL NOT have separate rows.

The page SHALL show the current club, every official senior appearance and at least one entry per season with a real registration. A loan SHALL suppress the matching parent's empty registration unless it is the first record or the player is now back there. A fee, a free signing or the duration of a closed return SHALL NOT protect a redundant parent beside the loan. A club that buys its own loanee can already be represented by the loan row as specified above. A completed season without games or a loan keeps its last club and the protected career origin if distinct. When another club has appearances, a paid or free signing outside the loan keeps its own row. An earlier unplayed stay without a new signing adds no row solely for its duration.

#### Scenario: A new parent lends the player immediately

- **WHEN** Juventus buys an established Torino player for €2M or signs him for free, then lends him to Bari with no Juventus games
- **THEN** the table shows the Bari loan and prior Torino season without a Juventus row
- **AND** the Bari loan does not carry the Juventus fee or a free-transfer label

#### Scenario: Every permanent registration is empty

- **WHEN** an established player spends 70% of a finished season at Torino and the last 30% at Milan after a free signing, with no games at either club
- **THEN** the table shows Milan with the localized free-transfer label and zero appearances as the sole row for that season

#### Scenario: A loan row with no appearances still appears

- **WHEN** a player spends a season on loan and makes no senior appearance for the borrower
- **THEN** the career history still shows the loan row with the borrower and the loan flag
- **AND** the row is not dropped as an empty season

#### Scenario: A same-day cancellation differs from a rollover

- **WHEN** a registered loan to Bari ends on its first day and the player returns to Juventus that day
- **THEN** the table shows Juventus and the zero-game Bari loan in that order while the player is at Juventus
- **AND** a duplicate report of the cancellation adds no further row

#### Scenario: An empty overlap at the edge of a loan

- **WHEN** a borrower has the player for a full campaign and there is only an unplayed ten-day continuation into the next campaign before his return
- **THEN** the completed loan appears without a second zero-game borrower row
- **AND** the following parent season is still represented even if the player has no games

#### Scenario: A bare parent registration is hidden during a loan

- **WHEN** a player with an earlier Juventus 2025/26 record spends the following season on loan and has no appearances at Juventus in 2026/27
- **THEN** the empty Juventus 2026/27 row is hidden
- **AND** the loan remains visible and the earlier Juventus 2025/26 row stays below it

#### Scenario: A zero-appearance return to the parent is hidden

- **WHEN** a player returns from a loan and that parent campaign closes without a senior appearance while the loan represents the same period
- **THEN** the empty return is hidden even when it covers at least 40% of the season
- **AND** the loan and any preserved first registration remain visible

#### Scenario: A single official appearance keeps the parent row

- **WHEN** a player returns from a loan and makes one official senior appearance for the parent in that season
- **THEN** the parent row is shown above the loan
- **AND** it reports that appearance instead of being hidden as an empty registration

#### Scenario: A parent row with meaningful coverage is kept

- **WHEN** in a season without a loan an established player spends 60% or just 10% of the season at Juventus without playing after a €2M purchase, then joins Milan for €3M and plays ten games
- **THEN** the table shows ten games for Milan and zero for Juventus, with the respective fees
- **AND** if the initial purchase was an explicit free signing, the Juventus row carries the localized free-transfer label

#### Scenario: The debut record is kept

- **WHEN** a player's first career record is a zero-appearance parent registration
- **THEN** the page shows that first club once with or without a loan in its debut season
- **AND** a missing loan-source link does not erase the first club recorded in the career
- **AND** later empty parent registrations do not inherit that protection

#### Scenario: An active borrower with no games follows another club

- **WHEN** a player moves from a club where he has already appeared to an affiliate on loan in the same campaign and has yet to play for the borrower
- **THEN** the borrower appears first with its own club name, loan label and zero appearances
- **AND** this holds on the day of the move and after a season rollover while the loan continues

#### Scenario: A long stay without a signing is redundant beside a played club

- **WHEN** an established Torino player spends 60% of the season there without playing or signing a new deal, then joins Milan and plays ten times
- **THEN** the current campaign shows Milan alone and the preceding Torino season is unchanged

#### Scenario: A recorded loan is missing dates

- **WHEN** an older record has eighteen Juventus games and a Bari loan with no appearances or known dates
- **THEN** both rows remain with the loan label on Bari and zero extra matches

#### Scenario: A quiet year and a documented release

- **WHEN** an older career has Juventus in 2025/26 and 2027/28 and no indication that the player left
- **THEN** a Juventus row with zero games covers the missing season
- **AND** a confirmed release followed by an entire season without a club leaves that year out of the table

#### Scenario: A player is currently back at the parent

- **WHEN** a recall has restored the current parent registration in the same campaign and the player has not yet played there
- **THEN** the current club heads the table above the finished loan
- **AND** closing the return campaign with no games removes only the redundant return beside the loan

### Requirement: Career history keeps consecutive loan seasons contiguous

The page SHALL always show seasons in descending order, even when the current club has a lower opening year. Within this order, place consecutive seasons of an uninterrupted loan together whenever possible. A parent or unrelated affiliate SHALL NOT split the loan if the visible rows can be ordered without such a split. The borrower's own senior B or Second team results belong inside its corresponding campaign, after the first team if both played. A real inter-club move ends a loan and starts a distinct spell.

For rows tied on season and unaffected by continuing loans, the most recent qualifying visit comes first. This places a visible return above a loan in the same latest season and a pre-loan registration below it. Repeat visits of the same type to the same team in one campaign and division share one row in the position of the latest qualifying visit. Separate divisions retain separate rows with their own figures.

#### Scenario: Two consecutive loan seasons with a zero-appearance return

- **WHEN** a player spends two seasons on loan at the same borrower and the overlapping return campaign closes without an appearance at the parent
- **THEN** the closed return adds no row beside the loan
- **AND** the two loan seasons remain adjacent

#### Scenario: An early return from the final loan with meaningful coverage

- **WHEN** the final loan of a multi-season spell ends early in the season and the player appears for his parent in the rest of it
- **THEN** the parent row appears above that final loan
- **AND** the loan seasons remain adjacent

#### Scenario: An early return from the final loan without appearances

- **WHEN** a multi-season loan ends early and the player ends that campaign with no parent appearances
- **THEN** the closed return is hidden and any first club below the loan is preserved
- **AND** the loan seasons remain adjacent

#### Scenario: A pre-loan parent stop stays below

- **WHEN** a player has a visible parent spell before the loan in the same season and no visible return that season
- **THEN** that parent row stays below the loan
- **AND** it does not split the loan seasons

#### Scenario: A last-day return does not create a split

- **WHEN** a loan runs to the season's last day and the parent registration that follows has no in-season time, no fee and no continuation
- **THEN** the parent row is not shown between the loan seasons
- **AND** the loan seasons remain adjacent

#### Scenario: The third loan season begins abroad

- **WHEN** the same Östersund loan continues into 2028 and an empty parent registration has also been recorded during the loan
- **THEN** the page shows Östersund 2028/29, 2027/28 and 2026/27 in adjacent rows, each marked as a loan, followed by Juventus 2026/27
- **AND** the order holds even when the current 2028/29 row has no games

#### Scenario: A second team has its own senior results

- **WHEN** Östersund B fields the player for two official games during the middle campaign of a three-season Östersund loan
- **THEN** the order is Östersund 2028/29 with four, Östersund 2027/28 with 21, Östersund B 2027/28 with two, Östersund 2026/27 with fourteen, then Juventus 2026/27 with zero
- **AND** the four borrower rows carry the loan label and the two B-team matches count only for that team

#### Scenario: Only the second team plays senior games

- **WHEN** the player appears twice for Östersund B and he has no other senior games for the borrower that season
- **THEN** Östersund B on loan with two games is the only borrower row for that campaign
- **AND** the surrounding seasons retain the main team's loan rows

#### Scenario: A loan season with youth games only

- **WHEN** the only matches during the middle campaign are for Östersund U20
- **THEN** the table shows Östersund on loan with zero senior games between its first and last loan seasons
- **AND** the youth side has no separate season row and the youth games do not increase the senior total

#### Scenario: A genuine move separates two loans

- **WHEN** a player finishes a loan at A, plays for a different club B, then returns on a new loan to A in a later campaign
- **THEN** the table shows the later loan at A, the spell at B and the earlier loan at A in that order

#### Scenario: The later match has the smaller season number

- **WHEN** the player has eighteen Östersund appearances in 2026, makes five more in spring 2027, then plays eight times for Bari on loan before the Italian season closes
- **THEN** the table shows Östersund 2027/28 with five, Bari 2026/27 on loan with eight, then Östersund 2026/27 with eighteen from the previous Swedish season

#### Scenario: A later return has a smaller season number

- **WHEN** the player returns to Juventus in March 2027 after two calendar-year loan campaigns at Östersund and plays three games for Juventus
- **THEN** the order is Östersund 2027/28 on loan with two, Östersund 2026/27 on loan with fourteen, Juventus 2026/27 with three and Juventus 2025/26 with fifteen
- **AND** this order holds both while he is at Juventus and after he leaves in May

### Requirement: Player match log page
The system SHALL provide, for a player and an optional season filter, a chronological list of every match they
appeared in across their career (not merely their current team's schedule), with opponent, competition, home/away,
minutes played, goals credited to the player and result. The system SHALL keep the existing season assignments.

- League, youth sub-league, domestic cup and playoff matches use their own competition's season calendar.
- Continental ties use the season calendar of the domestic league of the club the player represented in the tie.
- An international uses the season of the player's nearest preceding club match, else the nearest following
  one, else the season calendar of their national team's country's top division.

For every listed appearance, a single localized column immediately between **Competition** and **Result** SHALL
show one white football icon per goal credited to the player, a thin vertical divider, and the player's whole
minutes with a prime (′). The count SHALL include goals from penalties during play and exclude own goals, shootout
kicks and other players' goals. The column heading and each row's visible minute-and-goal content SHALL be
horizontally centred within the column. When there are no icons, the cell SHALL omit the divider and centre the
minutes in the column.

The log SHALL retain each confirmed appearance when details are incomplete. It SHALL show the known figures for
that fixture independently, use an em dash (—) for unavailable minutes and omit unsupported icons. It SHALL
distinguish missing figures from recorded zeroes in the accessible text. The column SHALL keep the minutes and
icons legible and the score separate on narrow screens. The existing season controls, links and empty state
SHALL remain available as before.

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

#### Scenario: Two goals in a home win
- **WHEN** a player records 74 minutes and two of the home team's three goals in a 3–1 win
- **THEN** the cell immediately after Competition shows exactly two white football icons to the left of a thin divider and `74′` to its right
- **AND** the adjacent Result still links to the available match report with the same home and away score

#### Scenario: Column heading and contents are centred
- **WHEN** a reader views the matches page in any supported language
- **THEN** the Minutes & goals column heading and each row's visible goals-and-minutes content are horizontally
  centred within the column
- **AND** a scoring row keeps its football icons left of the divider and its minutes right of it, while a
  minutes-only row centres its lone minutes

#### Scenario: A short substitute appearance
- **WHEN** the player comes on for 18 minutes without scoring in an away match in which a teammate scores
- **THEN** the cell shows only `18′`, centred in the column without icons or a divider
- **AND** a different fixture in which the player stayed on the bench has no row

#### Scenario: Extra time and penalties
- **WHEN** the player records 120 minutes, converts a penalty during play, scores an own goal and converts a shootout kick
- **THEN** the cell shows `120′` with one football icon

#### Scenario: A late entry with no completed minute
- **WHEN** a substitute has a recorded appearance of zero whole minutes and zero goals
- **THEN** the row shows `0′` without a football icon

#### Scenario: Older appearances after a transfer
- **WHEN** a previous season includes three confirmed appearances without available match reports
- **AND** the first retains 61 minutes and one goal, the second retains only one goal, and the third has no individual figures
- **THEN** the first shows `61′` and one ball, the second shows `—` and one ball, and the third shows only `—`
- **AND** all three rows retain their original scores without broken match links

#### Scenario: International and youth matches
- **WHEN** the selected season contains an academy appearance of 47 minutes and a senior or U21 international of 23 minutes with one goal
- **THEN** the academy row shows `47′` and the international row shows `23′` with one football
- **AND** both remain in their existing chronological positions and season

#### Scenario: A hat-trick on a narrow screen
- **WHEN** a reader views a 90-minute hat-trick in any supported language at a narrow viewport
- **THEN** all three footballs, `90′` and the separate score are readable without overlap or clipping, using the table's horizontal scrolling where needed
- **AND** a screen reader receives one localized description of the minutes and goal count without announcing each decorative icon

#### Scenario: No recorded appearances
- **WHEN** the player has no match history
- **THEN** the existing localized empty state appears without an empty table or a fabricated appearance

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

The dream description SHALL state what remains to be achieved in the player's current circumstances. If a playing dream's club already qualifies, it SHALL describe earning, keeping or regaining a role there as appropriate. Where only service remains it SHALL describe that commitment. For a country goal it SHALL distinguish being home from wanting to return. The description SHALL NOT invent a transfer wish, a club affiliation or a promise to stay.

The latest change shown for the active dream SHALL name the event and give its date in the selected language. Only changes belonging to this dream since it formed and through the displayed game date qualify. If there is no later recorded change the page SHALL use the known formation date. It SHALL keep any abandoned dream and its date separate.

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

#### Scenario: Massalyga is back at Juventus
- **WHEN** the player is with Juventus U20 on 25 June 2028, the senior club exceeds his target, and all ten senior appearances in 2027/28 were as a substitute
- **THEN** the page shows the ambition to become a first-team regular at Juventus, with his conviction and without implying he needs to join a stronger club
- **AND** the target increase on 2 August 2027 is identified as such, distinct from formation on 1 August 2026 and the loan return on 28 January 2027

#### Scenario: A player is below his target and then returns
- **WHEN** a player on loan at a club below his target returns to a qualifying parent before the next weekly review
- **THEN** the description changes from the level he is pursuing to the place he still needs at the parent
- **AND** reading the page leaves his existing review and event dates unchanged

#### Scenario: A player wants to make a career
- **WHEN** a deputy at a major club aims to make a career at a modest professional level
- **THEN** the page describes earning regular football at his current club without implying a move to a smaller one

#### Scenario: A named club, service and a country are distinct goals
- **WHEN** the player is at his chosen club without regular starts, is already a regular there awaiting sufficient service, or is living his dream of finishing at home
- **THEN** the respective descriptions identify the place to earn, the service still to give or the homecoming already achieved

#### Scenario: A regular loses and later regains his place
- **WHEN** a regular loses his place at a qualifying club and subsequently wins it back
- **THEN** the page first describes regaining a place there and dates the loss, then shows him living the dream and dates the regain
- **AND** Events retains the original achievement date

#### Scenario: A new dream replaces an old one
- **WHEN** a player gives up one dream and forms a new one on the same day, then has a review with no further change
- **THEN** the active dream shows its own formation and the abandoned dream is described separately
- **AND** neither the unchanged review nor a later unrelated career event supplies the active dream's date

#### Scenario: No reliable current club
- **WHEN** an active player is unattached or the current club or its standing cannot be established
- **THEN** the page states only the known aim and supported progress, without claiming a place at the previous club or treating missing standing as low standing

### Requirement: Manual roster-editing actions
The system SHALL provide mutating actions, invoked against a specific player id, for an editor to directly alter
squad and market state: release to free agency, clear unhappy/injury flags, toggle forced match selection, cancel
an active loan, view/edit contract terms, execute a manual transfer, and execute a manual loan.

A manual transfer SHALL state the move as a fact and complete it through the same signing path the simulation's own
transfers use. It SHALL NOT be refused for the transfer window, the buying club's budget or squad room, or the route
between the two countries. Manual transfers, free-agent signings and loans SHALL bypass international clearance
and minimum signing age checks for that move alone. Subsequent simulated moves and contract negotiations SHALL
apply ordinary eligibility rules.

Only the club that owns a player can sell the player. A manual transfer SHALL therefore be refused for:

- a player who is out on loan, until the loan is cancelled;
- a move to the club the player is already at.

Neither refusal changes anything.

A manual loan SHALL require an existing parent agreement covering the entire spell and no pending pre-contract
or future purchase. The loan SHALL leave the parent agreement unchanged.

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
- **WHEN** an editor submits a valid loan with a destination club and an optional season count
- **THEN** the term defaults to one season and the requested count is bounded to one through five seasons
- **AND** the player joins the borrower under a loan that names the parent club and ends at the borrower's
  corresponding season close, using the default calendar when necessary
- **AND** the move appears once in transfer history
- **AND** the submitted deal SHALL have a zero upfront fee and no appearance fee, contingent payment, purchase clause, minimum appearances or promised playing time. The clubs SHALL share the wage under ordinary loan rules.
- **AND** the contract page SHALL show the loan wage and expiry and omit the match-fee row

#### Scenario: A requested loan outlasts the parent contract
- **WHEN** the requested spell ends in May and the player's parent agreement expires in March of the same year
- **THEN** the editor receives HTTP 400 and the contract, both rosters, finances, registration and history stay unchanged
- **AND** a separately agreed renewal covering May allows the editor to submit the same loan again

#### Scenario: An editor lends a minor abroad after a permanent transfer
- **WHEN** an editor transfers a 16-year-old to a foreign club and immediately loans him to a club in another country without separate clearance
- **THEN** both moves succeed and the loan names the new owner and borrower
- **AND** neither move adds a reusable registration approval

#### Scenario: An editor signs a player below the destination's minimum age
- **WHEN** an editor signs a 16-year-old from another club or from the free-agent pool in a country with a minimum signing age of 17
- **THEN** the club registers the player and the minimum age still applies to subsequent negotiations

#### Scenario: A loan conflicts with an agreed move
- **WHEN** the player has a pending pre-contract or future purchase
- **THEN** the editor receives HTTP 400 before the player moves or a loan is recorded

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

### Requirement: Manual transfer dialog pre-fills the current player value

When an editor opens the manual transfer dialog for a player who belongs to a club, the system SHALL prefill the transfer fee input with that player's current market value in US dollars, calculated the same way as the market value shown on the player's overview and transfers pages and rounded to the nearest whole dollar. The pre-filled value SHALL NOT be fixed at zero.

The fee input SHALL remain editable. Confirming the dialog SHALL submit the fee currently in the input, including an editor-entered value different from the prefill or an explicit zero. Clearing the field SHALL submit a zero fee.

For a player in the free-agent pool, the dialog SHALL continue to omit the fee input and the transfer SHALL submit a zero fee. If the player's current value cannot be retrieved, the dialog SHALL still open with a zero default fee so the editor can complete the transfer.

#### Scenario: Contracted player opens the transfer dialog
- **WHEN** an editor opens the manual transfer dialog for a player at a club whose current market value rounds to 2,500,000 dollars
- **THEN** the transfer fee input SHALL be pre-filled with that player's current market value in dollars, not 0

#### Scenario: Editor overrides the pre-filled fee
- **WHEN** an editor changes the pre-filled transfer fee to a different amount, or clears it, and confirms the dialog
- **THEN** the transfer action SHALL submit the fee currently in the field, with a cleared field submitted as zero

#### Scenario: Free-agent transfer still has no fee
- **WHEN** an editor opens the manual transfer dialog for a player in the free-agent pool
- **THEN** the dialog SHALL omit the transfer fee input and the transfer SHALL submit a zero fee

#### Scenario: Current value is unavailable
- **WHEN** the player's current value cannot be retrieved while opening the dialog for a contracted player
- **THEN** the dialog SHALL still open with a zero default fee and remain usable

### Requirement: The player transfers page explains a listing by its own reason
The player's transfers page SHALL show, beside a transfer or loan listing status, the reason recorded with the club
decision that listed him. A later, unrelated decision SHALL NOT be shown as the listing's reason. When the player
carries no listing, the page SHALL show no listing reason.

The Transfers page SHALL display each current public sale or loan listing once with its own type, price, publication date, status and recorded reason when known. A private assessment, request, internal sale plan or negotiation alone SHALL create no public listing or borrowed reason. Existing monitoring, interest and talks SHALL retain their separate meanings.

#### Scenario: A pathway change after the listing does not replace its reason
- **WHEN** the board loan-lists a player because he needs competitive matches, and a development-pathway change is
  recorded after that listing
- **THEN** the transfers page gives the loan listing's reason as "needs competitive matches"

#### Scenario: An unlisted player shows no listing reason
- **WHEN** a player carries no transfer or loan listing
- **THEN** the transfers page shows no listing reason, whatever his latest recorded decision is

#### Scenario: Only the loan is advertised

- **WHEN** a keeper is offered for loan at zero fee and another club makes a private purchase bid
- **THEN** the listings section contains the loan alone at zero fee with its own reason, and the purchase can appear in the negotiations section without a transfer-listed status

#### Scenario: Both listings exist

- **WHEN** an independently authorised sale and loan are both public
- **THEN** the page shows both sets of terms and reasons in either order of publication
- **AND** withdrawing one removes its listing and reason while the other remains accurate, including when its reason is unknown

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

### Requirement: Player pages omit the retired Development tab

In every supported language, player pages SHALL omit the Development tab and link. The remaining tabs SHALL retain their order and destinations.

Requests to the former `/{lang}/players/{player_slug}/development` URL in a supported language SHALL follow the standard missing-page flow and receive a temporary redirect to `/`.

#### Scenario: Reading a player profile in any supported language

- **WHEN** a reader opens a player page, including for a player with recorded development signings
- **THEN** the shared navigation contains no Development tab or link, and Relations follows Transfers

#### Scenario: Opening an old Development bookmark

- **WHEN** a reader requests the former Development URL in a supported language, using a canonical slug, a stale slug or a numeric player ID
- **THEN** the server returns a temporary redirect to `/`

### Requirement: Player history preserves continental interest evidence

Each dated record of continental interest SHALL retain the recruiting club, stage actually reached, and the known tournament, round and involvement that club saw.

#### Scenario: A scout watched the first leg

- **WHEN** a scout opens a file after a late substitute appearance in a Europa League quarter-final, the Transfers page is viewed, and the player starts the second leg a week later
- **THEN** the original watch retains the fielding side, tournament, round and substitute involvement the scout saw
- **AND** a later enquiry or offer is recorded at its own date and stage if the club makes one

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

### Requirement: Existing player pages explain the current aim and its turning points

The Personal page SHALL present a known next objective, reason, progress and next review alongside the current dream and career plan. Events SHALL explain consequential discussions, responses and turning points once in date order, with the actual speaker, club and role where known. Records SHALL remain understandable after a move. Text and dates SHALL respect the selected language. Missing facts SHALL stay unknown or be omitted.

#### Scenario: W01 An unemployed player finds work

- **WHEN** a reader opens the profile of a player who accepted a modest role after a long verified search
- **THEN** the page explains his desire to repay the chance and what he is trying to earn, without inventing pay demands or offers

#### Scenario: W02 An impression that lasted

- **WHEN** a player remembers a named training partner at a previous club with no competitive appearances
- **THEN** the view identifies shared training as the source of the ambition and the match record remains unchanged

#### Scenario: W03 A coach proposes a trial

- **WHEN** the player counters a plan, later agrees to a revised trial and another coach reviews it
- **THEN** the reader can distinguish the suggestion, agreed target, original speaker, reviewer, evidence and result without an event for every repeated session

#### Scenario: W04 A settled career

- **WHEN** a player has no current objective or no reliable imported evidence
- **THEN** the page renders without fabricated motives, blank labels or untranslated keys

### Requirement: Transfers distinguish observation, agreement and arrival

Existing scouting groups and Transfers SHALL distinguish the observing club, current borrower, selling owner and eventual buyer where applicable. A separately agreed purchase SHALL show its earliest date, outstanding condition or wait for registration and terminal outcome. Only actual registration SHALL enter completed transfer history. Existing loan direction, career rows and immediate editor rules SHALL remain intact.

#### Scenario: W05 A scout came to watch the opponent

- **WHEN** a loanee earns a private watch during an attended game
- **THEN** the relevant scout group can explain the fielding side, fixture and role, without adding public interest or restoring the removed appearance panel

#### Scenario: W06 A future signature

- **WHEN** a player signs subject to a borrower's option
- **THEN** the page shows the true seller, prospective destination and condition, retains the existing loan header and shows no completed sale

#### Scenario: W07 A delayed deal resolves

- **WHEN** the sale waits for the buyer's window and then either completes or lapses
- **THEN** the pending label clears, the reason and dates remain available and only a completed move has one permanent history entry

#### Scenario: W08 An immediate manual transfer

- **WHEN** the editor attempts an immediate permanent move while the loan remains active
- **THEN** the existing refusal remains in force and no future agreement is invented

### Requirement: Transfers and Events explain when and why a loan ended

The player's Transfers page SHALL keep the agreed end on the original loan and show the actual return date when recorded. For an early return it SHALL identify who initiated it, the recorded reason and the intended first-team role where known. The Events page SHALL present the same decision once, dated at the actual return, with the route, scheduled end and supporting facts. It SHALL retain the existing neutral, unrated decision treatment. Both pages SHALL use the selected language and describe only the facts attributable to that loan.

#### Scenario: An early return arranged by the borrower

- **WHEN** a borrower returns a player after a failed minutes review and the parent accepts him for a first-team midfield role
- **THEN** Transfers explains the early return alongside the original loan terms and signing reason without adding a transfer, duplicating the fee or changing the count
- **AND** Events names the borrower as initiator, the intended role at home and the recorded first-team minutes, eligible fixtures and promised share when known
- **AND** five youth appearances can appear in the separate performance review without suggesting five first-team appearances

#### Scenario: Two purposes for a parent recall

- **WHEN** one player is recalled to cover a goalkeeping emergency and another after a failed playing-time review
- **THEN** both pages distinguish the two purposes and identify the parent as initiator
- **AND** Events identifies the keeper vacancy and fixture for the first player and the reviewed playing-time evidence for the second

#### Scenario: A return predates the new evidence

- **WHEN** the recorded dates show a 28 October 2026 return ahead of 18 May 2027 but the record contains no reliable reason
- **THEN** the pages can report an early return with the known dates and leave the reason unknown
- **AND** neither a newspaper story, a subsequent listing, a later loan nor the review calendar supplies a cause

#### Scenario: A live loan, an expiry and an editor action

- **WHEN** a reader views a loan in progress, an ordinary expiry or a recorded editor cancellation
- **THEN** the active loan shows the scheduled end without a return, expiry carries no early-return claim and cancellation is identified as an editor action without a sporting motive
- **AND** a purchase in place or a direct onward transfer creates no fictitious return to the parent

#### Scenario: Repeated international loans

- **WHEN** two countries hold copies of the same deal and the same clubs later agree another loan
- **THEN** each loan appears once with its own outcome, independently of any current listing, and each actual return has one decision in Events
- **AND** if the records cannot be associated reliably the page omits the disputed detail

#### Scenario: A translated decision

- **WHEN** either page is viewed in any supported language after the player changes clubs
- **THEN** the decision names the original clubs with localized wording and dates, without untranslated keys, unfilled placeholders or a newly inferred reason

### Requirement: Published youth performances retain their level on the player News tab

When an edition publishes an exceptional youth performance, the player's News tab SHALL present the original goal count, age group, competition, opponent and score consistently with that edition in each supported press language. The report SHALL retain the fielding side after a later squad change. A fact absent from an older story SHALL remain unspecified.

#### Scenario: The player has since left the U18s

- **WHEN** a reader opens a U20 player's published report about his four goals against Sassuolo U18 in a 7–0 Serie A U18 win
- **THEN** the headline and body together identify the four goals and U18 match, including its competition, opponent and score
- **AND** the report neither credits those goals to the first team nor presents speculation about interest as a confirmed approach

### Requirement: Player overview shows earned attribute changes

The existing player overview SHALL keep the whole-number ratings and group layout. For each visible lasting attribute with a known comparison it SHALL indicate a rise or fall when its net change since the start of the current development year reaches 0.10 points in magnitude or crosses a displayed whole-number boundary. Use the player's first known date if later than 1 July. Compare the raw values before applying the existing whole-number display rule. An absent value, unchanged value, unavailable comparison or change solely to readiness, form or ability assessments SHALL produce no indicator.

The arrows SHALL scale with the ratings at approximately 65% of their font size and use a lighter weight. Each arrow SHALL provide the localized comparison date and change threshold in a tooltip and to screen readers. The overview SHALL omit the standalone explanation. The direction and attribute SHALL be understandable without colour, a mouse or a hover action in every supported language. The overview SHALL continue to hide stored current and potential ability, personal limits and coaching calculations, including in debug and embedded data. No Development tab or route SHALL be added.

#### Scenario: An improved decision still shows 12
- **WHEN** Decisions increases from 12.10 to 12.35 while Determination stays at 12.10
- **THEN** both still display 12, only Decisions shows a rise, and a screen reader can identify the direction and comparison date

#### Scenario: A small rating crossing and a small fluctuation
- **WHEN** Passing moves from 12.98 to 13.02 and Anticipation from 12.31 to 12.34
- **THEN** Passing displays 13 with a rise and Anticipation displays 12 without an indicator

#### Scenario: Ageing and recovery
- **WHEN** a player's Pace falls from 14.80 to 14.50 and readiness improves
- **THEN** Pace displays 14 with a fall and no improvement is shown for readiness

#### Scenario: A keeper changes club
- **WHEN** a loanee keeper improves goalkeeper passing by 0.20 across the move but ordinary passing is unchanged
- **THEN** the keeper's passing row marks a rise based on goalkeeper passing and the comparison keeps its original date

#### Scenario: No reliable baseline
- **WHEN** a player first enters the simulation, a new development year starts, or older data lacks comparable values
- **THEN** the overview omits unsupported movement, preserves the existing ratings and shows no previous year's change as current
