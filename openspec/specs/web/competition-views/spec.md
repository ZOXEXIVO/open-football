# web/competition-views Specification

## Purpose
Describes the web pages that show standings, brackets and results for continental, national-team, and domestic
competitions: UEFA-style group+knockout competitions (Champions League, Europa League, Conference League), Copa
Libertadores, national-team competitions (World Cup and continental qualifiers/tournaments), domestic league
standings (with associated awards, transfer and newspaper tabs), domestic cups, and grouped-competition playoffs.

## Requirements

### Requirement: Continental club competition standings page
The supported Champions League, Europa League, Conference League and Libertadores pages SHALL render the selected edition’s stage, group tables or single league table as appropriate, including club name, played, wins, draws, defeats, goals for and against and points. They SHALL show qualification boundaries, qualifying ties, playoffs, previous rounds, each leg, aggregates, shootouts and the confirmed winner as applicable. Preserve localised routes and unknown-club handling.

#### Scenario: Competition has started
- **WHEN** a 36-team European edition reaches the playoffs
- **THEN** the page shows one table with direct, playoff and exit boundaries, followed by the actual bracket and resolved teams

#### Scenario: Competition has not started
- **WHEN** no draw has run
- **THEN** the page labels the competition as not started and renders empty standings and ties without an error

#### Scenario: Unknown club reference
- **WHEN** a referenced club cannot be resolved
- **THEN** its placeholder name and empty slug keep the page usable

#### Scenario: Historical or Libertadores groups
- **WHEN** a four-team group format is active
- **THEN** each group has its own table and the bracket preserves both legs where played

### Requirement: National-team competition standings page
The system SHALL provide a page listing all national-team competitions (global tournaments and continental
qualifiers/tournaments) with their groups and knockout brackets, and a per-competition page reachable by a
slug derived from the competition's name.

#### Scenario: Listing all competitions
- **WHEN** a user requests the national competitions index for a language
- **THEN** the system SHALL return every live competition instance not yet excluded (a completed instance with no
  champion is excluded), each with its confederation label (FIFA for global scope, the continental body otherwise),
  phase, team level, group standings and knockout fixtures

#### Scenario: Selecting one competition by slug
- **WHEN** a user requests a national competition page with a specific competition slug
- **THEN** the system SHALL return only the competition(s) matching that configuration id, and the page title
  SHALL be that competition's name

#### Scenario: Tournament groups supersede qualifying groups
- **WHEN** a competition instance has tournament groups populated
- **THEN** the system SHALL display the tournament groups instead of the qualifying groups

### Requirement: Domestic league standings page
The system SHALL provide, for a given domestic league identified by its country slug and league slug, a page with the
league table, the current/upcoming round's fixtures, continental-reputation cross-links, and top
scorers/assisters/rated players for that league and season.

#### Scenario: Requesting a non-cup league by slug
- **WHEN** a user requests a league page for a slug that resolves to a non-cup league
- **THEN** the system SHALL return the standings table (each row with played/win/draw/lost/goals/points and a
  qualification/promotion/relegation zone marker where applicable), a legend of the zones present, the schedule
  for the most recently started round plus the next round once it is within a day of kickoff, and top-10 lists
  of scorers, assisters and rated players computed from that league's own match records

#### Scenario: Requesting a cup or playoff league by slug
- **WHEN** the slug resolves to a league flagged as a cup
- **THEN** the system SHALL redirect to that competition's playoff bracket page if it is a grouped-competition
  playoff, or to its cup bracket page otherwise, rather than rendering a standings table

#### Scenario: Split-season competition
- **WHEN** the league uses a split season (e.g. Apertura/Clausura)
- **THEN** the system SHALL label the live standings with the current tournament name and additionally provide an
  annual aggregate table across every zone of the competition

### Requirement: Domestic league match highlights

The domestic league overview SHALL display Fixtures & Results without waiting for Decision scoring. With a valid scoring batch, it SHALL tint the full row of the completed match with the highest fan-interest score on the ordered 0–3 scale. It SHALL also tint the runner-up's row when the next-highest score is at least 2. It SHALL provide a localized accessible label on each highlighted match's score link, resolve ties in panel order, and preserve the placement, score, and links of each fixture.

#### Scenario: More than two matches qualify

- **WHEN** the completed rows in display order receive scores of 2.4, 2.4, 2.8, and 1.9
- **THEN** the first and third rows SHALL be tinted in their original positions

#### Scenario: One match qualifies

- **WHEN** exactly one completed match scores 2 or higher
- **THEN** only that match's row SHALL be tinted

#### Scenario: All matches score below the noteworthy threshold

- **WHEN** all completed matches score below 2
- **THEN** only the highest-rated match's row SHALL be tinted

#### Scenario: Highlights are unavailable

- **WHEN** no Decision connection is saved, scoring is pending, or the scoring batch is unusable
- **THEN** the panel SHALL show the fixtures and results with their default row backgrounds

#### Scenario: Results change before the highlight lookup

- **WHEN** the displayed result set differs from the set available to score when the highlight lookup starts
- **THEN** the page SHALL show no highlights from the different result set

### Requirement: Domestic league awards page
The system SHALL provide, for a league, a page of individual and team awards: the latest Player of the Week /
Young Player of the Week, latest Team of the Week / Young Team of the Week, Team of the Year, the current
month's snapshot (player of month, team of month, stat leaders, match count), recent weekly awards, an archive
of past monthly snapshots, and season-level highlights (player/young player of season, top scorer, top assists,
golden glove).

#### Scenario: No awards recorded yet
- **WHEN** a league has not yet produced any weekly, monthly or season awards
- **THEN** the system SHALL return the awards page with each award section empty/`None` rather than erroring

#### Scenario: Monthly snapshot selection
- **WHEN** the league has one or more archived monthly snapshots
- **THEN** the system SHALL show the most recent snapshot as the "current month" and list the remaining
  snapshots (skipping the most recent) as the monthly archive, newest-first, capped at 8 entries

### Requirement: Domestic league newspaper page
The system SHALL provide, for a league, a monthly "newspaper" page of generated news stories about clubs and
players in that league, with a tab badge counting the number of published editions.

#### Scenario: League has published editions
- **WHEN** a league's newsroom holds one or more issues
- **THEN** the system SHALL return the issues newest-first, each with its own masthead, date, mood, lead/secondary/
  run stories, and each story crediting the specific club it concerns

#### Scenario: No editions yet
- **WHEN** the league's newsroom has no issues
- **THEN** the system SHALL return the page in an empty state with no issues and a zero/absent edition badge

### Requirement: Domestic league transfers page
The system SHALL provide, for a league and an optional season, a page of completed transfers involving that
league's clubs and any pending transfer negotiations involving those clubs.

#### Scenario: Filtering by season
- **WHEN** a user requests the league transfers page with a `season` query parameter
- **THEN** the system SHALL return only completed transfers recorded for that season year, and SHALL offer the
  full range of seasons with recorded transfer history as selectable options; omitting the parameter SHALL
  default to the current season

#### Scenario: Completed transfer row detail
- **WHEN** a completed transfer involving a league club is listed
- **THEN** each row SHALL include the player's position, nationality, age, origin and destination clubs
  (or a "free agent" label when there is no origin/destination club), the fee (or a "free" label when the fee is
  zero), whether it was a loan, and the transfer date, ordered by playing position

### Requirement: Domestic cup bracket page
The system SHALL provide, for a domestic cup identified by slug, a page showing the full knockout bracket
(rounds, ties, byes), the champion once decided, and top scorers/assisters for that cup's matches.

#### Scenario: Requesting a cup slug
- **WHEN** a user requests the cup page for a slug that resolves to a domestic cup (not a league standings page
  and not a grouped playoff)
- **THEN** the system SHALL return every round with its ties (each tie showing goals, penalty-shootout tallies
  when applicable, and the winner) and any byes teams received advancing without playing

#### Scenario: Cup decided
- **WHEN** the final round holds exactly one played tie
- **THEN** the system SHALL report the cup as decided and identify the champion; otherwise it SHALL report the
  furthest round reached as the current stage

#### Scenario: Wrong competition type for the slug
- **WHEN** the slug resolves to a non-cup league or to a grouped-competition playoff
- **THEN** the system SHALL redirect to that competition's own page (league standings, or the playoff bracket)
  instead of rendering the cup bracket

### Requirement: Domestic cup and playoff history page
The system SHALL provide a roll-of-honour page for a domestic cup or grouped-competition playoff, listing past
champions and runners-up per edition (and, for MLS-style formats, past Supporters' Shield winners), most recent
first, along with the count of editions and of distinct winning clubs.

#### Scenario: Cup history
- **WHEN** a user requests the history page for a domestic cup slug
- **THEN** the system SHALL return every past champion/runner-up recorded on that cup, newest edition first

#### Scenario: Playoff history with a shield
- **WHEN** a user requests the history page for a grouped-competition playoff that tracks a Supporters' Shield
- **THEN** the system SHALL additionally return the shield's past winners, separate from the championship rows

### Requirement: Grouped-competition playoff bracket page
The system SHALL provide, for a grouped-competition playoff (e.g. an MLS-style conference/cross-conference
bracket) identified by slug, a page with the bracket organized into sections (one per conference plus a
cross-conference final when the format calls for it, or a single unlabelled section for merged brackets), the
champion once decided, entrant count, round count, and top scorers/assisters for the playoff's matches.

#### Scenario: Per-conference bracket
- **WHEN** the playoff format has more than one conference bracket
- **THEN** the system SHALL return one labelled section per conference (named after that conference's league)
  plus, if a cross-conference final exists, a centered closing section labelled as the final

#### Scenario: Series vs. single-game ties
- **WHEN** a bracket tie is a best-of-N series
- **THEN** each card SHALL show the series win tally per side plus one score chip per game (including
  not-yet-played placeholder chips while the series is undecided); a single-game tie SHALL instead show the
  game score and any penalty-shootout tally directly

### Requirement: League pages are addressed under their country
The system SHALL serve each domestic league's overview, newspaper, transfers and awards pages at
`/{lang}/leagues/{country_slug}/{league_slug}` followed by no suffix, `/newspaper`, `/transfers` or `/awards`
respectively, where `{country_slug}` is the slug of the country that runs the league. Every link the site renders to a
league page, or to one of its tabs, SHALL use this address.

#### Scenario: Canonical address renders the page
- **WHEN** a user requests `/en/leagues/france/ligue-1/transfers` and `ligue-1` is run by the country `france`
- **THEN** the system SHALL render that league's transfers page

#### Scenario: Links to a league carry its country
- **WHEN** any page links to a league (country overview, left menu, league tab bar, team header, match scoreboard,
  watchlist row, player history or awards, Team of the Week event, reputation list)
- **THEN** the link SHALL be `/{lang}/leagues/{country_slug}/{league_slug}`, plus the tab suffix where one applies

### Requirement: A league reached under the wrong country moves permanently to its own address
The system SHALL identify a league by its league slug alone, and SHALL check the country segment against the league's
own country. When the segment differs (another country, an unknown country, or a country slug not yet folded), the
system SHALL respond `301 Moved Permanently`, with a `Location` of the league's own address on the same tab.

#### Scenario: Wrong country segment
- **WHEN** a user requests `/en/leagues/spain/ligue-1/awards` and `ligue-1` is run by `france`
- **THEN** the system SHALL respond 301 with `Location: /en/leagues/france/ligue-1/awards`

#### Scenario: Unknown league slug
- **WHEN** the league slug resolves to no league, whatever the country segment
- **THEN** the system SHALL return a not-found error

### Requirement: Pre-country league URLs redirect permanently to the country-scoped address
The system SHALL keep answering `/{lang}/leagues/{league_slug}` and its `/newspaper`, `/transfers` and `/awards` tabs.
Each SHALL respond `301 Moved Permanently` (not 308) to the league's country-scoped address, with the tab segment and
the query string carried over unchanged.

#### Scenario: Old tab link with a query
- **WHEN** a user requests `/en/leagues/ligue-1/transfers?season=2025`
- **THEN** the system SHALL respond 301 with `Location: /en/leagues/france/ligue-1/transfers?season=2025`

#### Scenario: Old overview link
- **WHEN** a user requests `/en/leagues/ligue-1`
- **THEN** the system SHALL respond 301 with `Location: /en/leagues/france/ligue-1`

#### Scenario: Old link to a league that no longer exists
- **WHEN** the old URL's league slug resolves to no league
- **THEN** the system SHALL return a not-found error

### Requirement: Qualification and advancement displays match sporting decisions
National, domestic, cup and playoff pages SHALL report the edition’s actual entrants, qualification cutoffs, competition level, stages, unresolved places, byes, leg scores, shootouts and champion as applicable. Show an interdivision or promotion decider as a contest for a place, distinct from a title final. Domestic zones SHALL reflect effective points, conditional places and closed leagues.

#### Scenario: U21 versus World Cup
- **WHEN** eight teams enter the U21 knockout and 32 enter the contemporary World Cup knockout
- **THEN** the first rounds are displayed as quarter-finals and round of 32 respectively

#### Scenario: A playoff for promotion
- **WHEN** a club wins the last promotion place via a playoff
- **THEN** the standings and bracket agree on the promoted team without awarding it the league title

#### Scenario: An undecided shootout
- **WHEN** the deciding result is incomplete
- **THEN** the bracket shows no winner and history records no trophy until settled
