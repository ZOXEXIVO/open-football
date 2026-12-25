# web/teams Specification

## Purpose
Describes the web pages available for a single team (squad): the squad roster, academy, finances, player-relations
web, schedule, scouting dashboard, staff roster, statistics, tactics/formation, transfer activity, and the team's
own newspaper — each identified by the team's URL slug.

## Requirements

### Requirement: Team squad page
The system SHALL provide, for a team identified by slug, a page listing every non-retired squad player plus any
players out on loan from this team, with per-player identity, ability, status and season-statistic fields.

For a rostered player the appearances, goals and average rating SHALL use the same current-season matches for the side displayed, across its competitions. A match counts for the side that fielded the player, including a guest appearance before a permanent promotion. The displayed loan rows SHALL use the borrower's fielding side. The view SHALL exclude unused bench selections from appearances and preserve uncertainty for historical totals whose side cannot be established.

#### Scenario: Requesting a team's squad
- **WHEN** a user requests the team page for a valid team slug
- **THEN** the system SHALL return each squad player with name, position, nationality, age, current/potential
  ability (as staff-perceived star ratings), market value, condition, captain/vice-captain flags, and season
  played/goals/rating, ordered by playing position

#### Scenario: Players out on loan
- **WHEN** one or more of the team's contracted players are out on loan at another club
- **THEN** the system SHALL include them in the squad listing flagged as loaned out, reflecting their current
  club's roster data rather than this team's

#### Scenario: Unknown team slug
- **WHEN** the requested team slug does not resolve to a team
- **THEN** the system SHALL return a not-found error

#### Scenario: Senior substitute with two youth starts
- **WHEN** a player starts twice, appears twice as a substitute and scores twice for the U19s, then makes three league and two continental substitute appearances without scoring for the first team
- **THEN** his first-team row shows zero starts, five substitute appearances, zero goals and a rating calculated only from his senior appearances

#### Scenario: A promoted player has an unattributed historical aggregate
- **WHEN** the side that fielded the player is known for some matches and an older aggregate spans multiple sides with no reliable split
- **THEN** the row uses attributable records and indicates incomplete coverage where needed, without assigning ambiguous games to his current side

### Requirement: Squad view switch

Every team Squad panel SHALL offer a compact **Details | Portraits** control at the upper right of its header. The existing Team squad page at `/{lang}/teams/{team_slug}` SHALL remain the default List view labeled Details. The Cards view labeled Portraits SHALL use `/{lang}/teams/{team_slug}/cards`. Both URLs SHALL keep the selected team and Squad tab active.

#### Scenario: Open a team page after viewing cards

- **WHEN** a reader opens `/en/teams/spartak-moscow`, even after visiting a Cards URL
- **THEN** Details is selected and the existing table retains its columns, player order, links, status indicators, star ratings and season figures
- **AND** the page contains no player card grid

#### Scenario: Switch views for the same team

- **WHEN** the reader selects Portraits on `/en/teams/spartak-moscow`
- **THEN** the browser opens `/en/teams/spartak-moscow/cards` with Portraits selected and the grid in place of the table
- **AND** selecting Details returns to `/en/teams/spartak-moscow`

#### Scenario: Follow a direct link in another language

- **WHEN** a reader opens or reloads `/en/teams/floriana/cards` and changes the language to Russian
- **THEN** the English page shows Floriana's cards and the Russian page at `/ru/teams/floriana/cards` keeps the same team and view
- **AND** the switch reads «Данные» and «Портреты» and the «Данные» link points to `/ru/teams/floriana`

#### Scenario: Locate and operate the switch

- **WHEN** either view is open, including at a viewport width of 360 CSS pixels
- **THEN** both choices are visible without scrolling the table sideways and the inactive choice is transparent over the header
- **AND** the uppercase labels have a thin vertical divider and no outer border
- **AND** the current choice uses the darker Squad panel background and brighter text without an underline and is identified as current to assistive technology
- **AND** a keyboard user can see focus and activate the other view

#### Scenario: Request cards for an unknown team

- **WHEN** the team slug in a Cards URL does not resolve
- **THEN** the page returns the same not-found response as List

### Requirement: Squad player cards

Cards SHALL show each player from the same team's List exactly once for the same game state. Each card SHALL use the regular Staff roster layout with a large portrait, the player's display name, compact position text, age in years and a national flag when available. The grid SHALL omit status and captaincy markers, loan styling, ability and potential stars, condition, morale, financial details and match statistics.

#### Scenario: Browse a squad by position

- **WHEN** the squad includes a player covering multiple positions, an incoming loanee and a player on loan elsewhere
- **THEN** each appears once under the group of their primary position, with the same name, position text and age as List
- **AND** populated groups appear in goalkeeper, defender, midfielder and forward order with localized headings and counts
- **AND** players retain their List order within each group and empty groups are absent

#### Scenario: Recognize and open a player

- **WHEN** a player has a working photograph
- **THEN** the card shows the same photograph and credit as the player profile
- **AND** selecting the card, portrait or name opens that player's profile in the current language
- **AND** the national flag and photo credit have separate links to the country page and the photo source respectively

#### Scenario: Show a player without a photograph

- **WHEN** a player is generated or an imported player's photograph fails to load
- **THEN** the card shows that player's generated profile portrait without a photo credit
- **AND** the player's name and profile link remain usable

#### Scenario: Browse cards on large and small screens

- **WHEN** a reader views the grid on a desktop or at 360 CSS pixels wide
- **THEN** the portraits match the regular Staff cards in size and proportions where space permits
- **AND** cards wrap left to right with each group starting on a new line
- **AND** a full-width caption bar sits directly below the portrait and above the player name
- **AND** compact positions wrap on the left while the bold age and its localized short unit stay together on the right against a light background
- **AND** long names and positions wrap without overlap or horizontal page scrolling

#### Scenario: Empty squad

- **WHEN** List has no players
- **THEN** Cards shows a localized empty message with no position headings and the view switch remains available

### Requirement: Team academy page
The system SHALL provide, for a Main or U18 team, an academy page summarizing the club's academy: level, tier,
pathway reputation, development identity, recruitment priorities, pipeline counts by phase, and each academy
player's readiness and risk flags.

#### Scenario: Requesting academy for an eligible team type
- **WHEN** a user requests the academy page for a Main or U18 team
- **THEN** the system SHALL return every academy player with position, age, ability ratings, readiness score,
  and injury/condition/jadedness risk flags, sorted by development phase then readiness then potential

#### Scenario: Requesting academy for an ineligible team type
- **WHEN** a user requests the academy page for a team type other than Main or U18 (e.g. Reserve, B, youth
  age-groups other than U18)
- **THEN** the system SHALL return a not-found error

### Requirement: Team finances page
The system SHALL provide, for a team competing under its own brand (Main, B, Second/Reserve-equivalent "own"
teams), a finances page with the club's current balance, budgets, income/expense breakdown, sponsorships and a
monthly history.

#### Scenario: Requesting finances for an own team
- **WHEN** a user requests the finances page for a team whose type is one that competes under its own brand
- **THEN** the system SHALL return the current balance (flagged positive/negative), transfer and wage budgets
  (or a "not set" label when unset), annual wage total across the club's teams, the latest completed month's
  income/expense breakdown by category, active sponsorship contracts, and up to 12 months of balance/income/
  expense history oldest-to-newest for charting

#### Scenario: Requesting finances for a non-own team
- **WHEN** a user requests the finances page for a team type that does not compete under its own brand
- **THEN** the system SHALL return a not-found error

### Requirement: Team player-relations page
The system SHALL provide, for a team, a social graph of player relationships within the dressing-room group the
team shares (Main+Reserve pooled, older youth squads pooled, or a self-contained squad), showing players who
have at least one strong positive or negative relationship.

#### Scenario: Requesting the relations graph
- **WHEN** a user requests the relations page for a team
- **THEN** the system SHALL return one node per player touched by a kept-tier relationship (bond, friendly,
  tension or rivalry), one edge per kept relationship pruned to each player's strongest threads, and summary
  counts per tier

#### Scenario: No qualifying relationships
- **WHEN** no pair of players in the pooled group has a relationship strong enough to be classified into a tier
- **THEN** the system SHALL return an empty node/edge set rather than an error

### Requirement: Team schedule page
The system SHALL provide, for a team, a combined fixture list across league, continental (Champions/Europa/
Conference League, Main squad only), and domestic cup competitions, filterable by season. League and cup fixtures
SHALL be filed under their own competition's season calendar. Continental fixtures SHALL be filed under the season
calendar of the team's own league.

#### Scenario: Requesting the full schedule
- **WHEN** a user requests the schedule page for a team with no season filter
- **THEN** the system SHALL show the fixtures of the season under way in the team's own league when that season has
  fixtures, else of the most recent season that has fixtures. The fixtures SHALL be sorted by date, each with
  opponent, home/away flag, competition name, and the result once played

#### Scenario: Filtering by season
- **WHEN** a user requests the schedule page with a `season` query parameter
- **THEN** the system SHALL return only fixtures filed under that season, and SHALL offer the seasons that have
  fixtures as navigable options

#### Scenario: Filtering by year
- **WHEN** a user requests the schedule page with the retired `year` query parameter and no `season` parameter
- **THEN** the system SHALL ignore the parameter and land as if no season were requested

#### Scenario: Autumn-spring campaign in progress
- **WHEN** the in-game date is 24 September 2026 and the team's league runs August to May
- **THEN** the default view SHALL be labelled `2026/27` and SHALL list the whole campaign, from its August fixtures
  through its May fixtures, including continental and cup fixtures dated in 2027

### Requirement: Team scouting dashboard page
The system SHALL provide, for a team, a scouting dashboard summarizing the club's scouting operation, including scout
workload, active player monitoring, filed scouting reports, scouting assignments, match-attendance assignments,
recruitment meetings (with decisions and votes), known players, shadow reports, and transfer requests.

#### Scenario: Requesting the scouting dashboard
- **WHEN** a user requests the scouting page for a team
- **THEN** the system SHALL return each dashboard section as recorded for that team's club, with monetary values
  formatted (rendering unset/zero amounts as a dash) and dates formatted for display

#### Scenario: A manager reads the left-back report

- **WHEN** a club opens an active request and a scout files a report against it
- **THEN** the existing request and report rows identify the intended position and duty, why the club wants it, the source and date of football seen, how strongly the scout backs the fit, and any reason to watch again
- **AND** missing information in an older report is marked unknown

### Requirement: Team staff page

The system SHALL provide a team roster of contracted staff grouped by department (management, coaching, scouting, medical, directors/other), plus a goalkeeping department panel when the club has one. Each member SHALL appear once under the department of their effective duties, with the localized original title for the current imported appointment. The name SHALL link to the staff profile in the current language.

#### Scenario: Requesting the staff roster

- **WHEN** a user requests the staff page for a team
- **THEN** the system returns every contracted staff member excluding those without a position or marked as free, grouped into department sections in a fixed department order
- **AND** each row shows role, nationality, age or an unknown indicator for an unrecorded birthday, contract end date and annual wage

#### Scenario: No goalkeeping department reviewed yet

- **WHEN** the club has not yet reviewed its goalkeeper room
- **THEN** the system omits the goalkeeping panel and leaves the staff roster available

#### Scenario: A specialist shares game duties with another employee

- **WHEN** a doctor and a physio work for the same squad
- **THEN** the medical section shows both people with their different localized titles
- **AND** each link opens the matching staff profile with the same title, annual pay and contract end date even if the ID occurs among players

#### Scenario: A later appointment replaces the original job

- **WHEN** an imported employee starts a different job through the simulation
- **THEN** the current team's roster and both profile tabs display the new role and the person's staff ID remains unchanged

### Requirement: Staff roster ordering

The Staff tab SHALL show the selected squad in fixed department order. The first populated department SHALL appear immediately below the team navigation. The roster SHALL omit the extra Staff heading, overall count and sorting controls on all screen sizes.

#### Scenario: Opening the roster with appointments in arbitrary order

- **WHEN** a team has a manager, an assistant, coaches, scouts, medical staff and directors in any input order
- **THEN** the head coach and assistant share the first row at the left
- **AND** ownership and directors, coaching, scouting and medical staff follow in separate visible groups with headings and counts
- **AND** each group begins on a new line and its cards wrap left to right with each line starting at the same left edge
- **AND** empty departments are omitted
- **AND** the manager precedes the assistant, the chief scout precedes scouts and the head of physio precedes physios
- **AND** people with the same duties appear in surname, given name and stable staff identity order

#### Scenario: Viewing staff portraits

- **WHEN** a reader opens the roster
- **THEN** every employee has a portrait with the player-page proportions and 1.5 times its width and height where space permits
- **AND** imported employees use their own staff photograph when available
- **AND** if a photograph is unavailable the frame shows the same neutral icon as the staff profile
- **AND** selecting the card, portrait or name opens the staff profile directly in a new tab and preserves the roster order in the original tab
- **AND** the nationality and photo credit links keep their own destinations

#### Scenario: Missing birthday or single name

- **WHEN** someone has no recorded birthday and someone else has a single display name
- **THEN** the age is shown as unknown wherever the age is displayed
- **AND** the single name is used as the display surname within the role

#### Scenario: Viewing staff on a small screen

- **WHEN** a reader uses the Staff tab at 360 CSS pixels wide or navigates with a keyboard
- **THEN** the reader can reach each staff profile and read localized names and job titles without overlapping content or horizontal page scrolling

#### Scenario: No eligible staff

- **WHEN** the selected team has no contracted staff with an assigned position
- **THEN** the roster shows the localized empty state without sorting controls or empty department headings

#### Scenario: The club has reviewed its goalkeepers

- **WHEN** a reader views the staff of a first team with a goalkeeper review
- **THEN** the keeper standings, specialist and advice remain separate and unchanged
- **AND** goalkeeper rows are never counted as staff appointments

### Requirement: Team staff portrait captions

The team Staff roster SHALL use the same caption bar as Squad portraits, with the localized appointment on the left and the member's age on the right.

#### Scenario: Browse staff portraits

- **WHEN** a reader opens the team Staff page
- **THEN** every portrait has a role and age bar directly below the photo or fallback icon
- **AND** a known age has a bold number and localized short unit, while a missing birthday produces the localized unknown label
- **AND** long roles wrap without obscuring the age, name or links
- **AND** the wide management cards retain their country, contract and wage details

### Requirement: Team statistics page
The system SHALL provide, for a team, a page of season playing statistics per squad player (appearances, goals,
assists, cards, shooting/passing/tackling figures, average rating).

#### Scenario: Requesting the stats page
- **WHEN** a user requests the stats page for a team
- **THEN** the system SHALL return every squad player's season statistics, ordered by a sample-size-regressed
  rating so a player with very few appearances cannot outrank established performers

### Requirement: Team tactics page
The system SHALL provide, for a team, the formation/lineup last used (or the team's persistent tactical plan
when no usable match history exists) mapped onto pitch positions, plus a short history of recently used
in-match shapes. Each historical slot SHALL use its recorded match rating where available. A fallback pick SHALL use the selecting club's observed role fit and label any estimate as such. Missing ratings SHALL display as unknown.

#### Scenario: Team has recorded match history
- **WHEN** the team has at least one match recording both a final tactic and a starting eleven
- **THEN** the system SHALL display that match's formation and starting eleven on the pitch, filling any slot
  whose recorded starter has since left the club with the best currently available player for that slot

#### Scenario: No usable match history
- **WHEN** the team has no match recording both a tactic and a starting eleven
- **THEN** the system SHALL fall back to the team's persistent tactical plan and pick the best available player
  per slot

#### Scenario: In-match tactical shifts
- **WHEN** one of the team's recent matches ended with a different shape than it started
- **THEN** the system SHALL flag that match's entry in the recent-shapes list as a shift and report the match
  minute the shape first changed

#### Scenario: The tactics view cannot reveal a hidden rating

- **WHEN** a user's team has an incomplete historic eleven and only the candidates' stored current abilities change
- **THEN** the recorded players, available replacements and displayed ratings stay the same for the same match and observer evidence

### Requirement: Team transfers page
The system SHALL provide, for a team and an optional season, a single page showing the current transfer list and
the completed incoming/outgoing permanent transfers and loans involving the team's club. The page SHALL present
the five sections without transfer sub-tabs, in a layout of at most two columns, in this order: Incoming
Transfers, Outgoing Transfers, Incoming Loans, Outgoing Loans, Transfer List. One season control SHALL filter
the four history sections, while the transfer list SHALL remain independent of the season filter and always be
shown.

#### Scenario: Requesting transfers for a season
- **WHEN** a user requests the team transfers page with a `season` query parameter (or omits it, defaulting to
  the current season)
- **THEN** the system SHALL return, for that season, every permanent transfer and loan in which the team's club
  was the buying or selling side (searched across all countries, since cross-border deals are recorded on the
  buying country), split into Incoming Transfers, Outgoing Transfers, Incoming Loans and Outgoing Loans, and
  offer every season with recorded activity for the club as a selectable option

#### Scenario: Single-page section order
- **WHEN** the team transfers page renders
- **THEN** all five sections SHALL be present at once in the order Incoming Transfers, Outgoing Transfers,
  Incoming Loans, Outgoing Loans, Transfer List, and the page SHALL NOT render transfer sub-tab navigation or
  hide sections behind tab panels

#### Scenario: Shared season filter
- **WHEN** the user changes the season control
- **THEN** all four history sections SHALL show the selected season and the transfer list SHALL continue to show
  the players currently on the team's transfer list, independent of the selected season

#### Scenario: Empty history sections
- **WHEN** one or more of the four history sections has no moves for the selected season
- **THEN** that section SHALL remain visible in its place with its empty-state message rather than being removed
  or hidden

#### Scenario: Legacy section anchors
- **WHEN** a user opens the page with one of the legacy anchors `#trf-incoming`, `#trf-outgoing`, `#trf-loans`
  or `#trf-list`
- **THEN** the page SHALL scroll to and highlight the corresponding section while leaving every section visible

#### Scenario: Narrow viewport
- **WHEN** the available width is too narrow for two columns
- **THEN** the sections SHALL stack in a single column without changing their order or hiding content

#### Scenario: Players currently transfer-listed
- **WHEN** the team has players on its transfer list
- **THEN** the system SHALL include them with their position and current market value, independent of the
  season filter

### Requirement: Team newspaper page
The system SHALL provide, for a team, a "newspaper" page of generated stories about the club and its players,
shown under the masthead of whichever squad runs the presses for that dressing room (a squad without its own
brand reads its parent's paper), with a tab badge counting published editions.

#### Scenario: Team runs its own presses
- **WHEN** the team's type is one that competes under its own brand
- **THEN** the system SHALL show that team's own editions under its own masthead

#### Scenario: Team has no press of its own
- **WHEN** the team's type has no brand of its own (e.g. Reserve, U19–U23)
- **THEN** the system SHALL show the club's Main-team editions under the Main team's masthead instead, and SHALL
  fall back to the team's own name (with no editions) if the club has no Main team

#### Scenario: No editions printed
- **WHEN** the covering team's newsroom has no issues
- **THEN** the system SHALL return the page in an empty state with a zero edition badge
