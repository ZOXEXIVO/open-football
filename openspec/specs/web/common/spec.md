# web/common Specification

## Purpose
Defines the shared web scaffolding behaviors that every page and route relies on: static asset serving, unmatched-route handling, stylesheet bundle integrity, canonical player-page resolution, star-rating display, and season-based fixture navigation.

## Requirements

### Requirement: Unmatched requests redirect to a language-prefixed URL or 404
The system SHALL serve any request that matches no other route through a fallback handler that first attempts to serve it as a static asset, then, for a page-shaped path missing a supported language prefix, redirects permanently to the same path under the default language.

#### Scenario: Path is a known static asset
- **WHEN** the requested path resolves to an embedded asset (e.g. under `static/`)
- **THEN** the system SHALL serve that asset's bytes with an appropriate content type and cache-control header

#### Scenario: Path under static/ is missing
- **WHEN** the requested path starts with `static/` but no such embedded asset exists
- **THEN** the system SHALL respond with a plain not-found response rather than a language redirect

#### Scenario: Page path is missing its language segment
- **WHEN** the requested path's first segment is not a supported language code and the path is not empty
- **THEN** the system SHALL respond with a permanent redirect to the same path prefixed with the default language

#### Scenario: Empty path with no language prefix
- **WHEN** the requested path is empty
- **THEN** the system SHALL respond with a plain not-found response rather than a redirect

### Requirement: Compressed-only assets are transparently served
The system SHALL serve an asset that is embedded only in gzip form under its uncompressed name, returning the stored gzip bytes as-is to a client that accepts gzip, and inflating them server-side for a client that does not.

#### Scenario: Client accepts gzip
- **WHEN** a request for a gzip-only embedded asset carries `Accept-Encoding: gzip`
- **THEN** the system SHALL return the stored compressed bytes with `Content-Encoding: gzip` and the asset's real MIME type

#### Scenario: Client does not accept gzip
- **WHEN** a request for a gzip-only embedded asset has no `Accept-Encoding: gzip`
- **THEN** the system SHALL inflate the bytes and return them uncompressed with the asset's real MIME type

### Requirement: A player slug resolves to its canonical page across employment states
The system SHALL resolve a `{player_slug}` path segment to the player it names by checking, in order, players on a team, free agents, and retired players, and SHALL redirect a non-canonical slug to the canonical `{id}-{name}` form.

#### Scenario: Slug is already canonical
- **WHEN** a player-scoped page is requested with the slug exactly matching the player's canonical `{id}-{name}` form
- **THEN** the system SHALL render the page for that player directly

#### Scenario: Slug is stale or numeric-only
- **WHEN** a player-scoped page is requested with a slug that resolves to a real player but does not match his current canonical slug (e.g. a bare numeric id, or a name that has since changed)
- **THEN** the system SHALL respond with a permanent redirect to the canonical URL, preserving any sub-path such as a contract tab

#### Scenario: Slug does not resolve to any player
- **WHEN** the leading digits of the slug match no active, free-agent, or retired player
- **THEN** the system SHALL respond with a not-found error

### Requirement: Historical player references degrade gracefully to a slug
The system SHALL build a `{id}-{name}` link for a player referenced from historical data (e.g. a past transfer or loan record) by preferring the player's live canonical slug when he can still be resolved, falling back to slugifying the stored name, and finally falling back to the bare numeric id.

#### Scenario: Referenced player still resolvable
- **WHEN** a historical record's player id still resolves to a live or retired player
- **THEN** the generated slug SHALL be that player's own canonical slug

#### Scenario: Referenced player no longer indexed
- **WHEN** a historical record's player id resolves to no live or retired player, but a stored display name is available
- **THEN** the system SHALL slugify the stored name into an `{id}-{name}` link

#### Scenario: No usable stored name
- **WHEN** slugifying the stored name yields an empty string
- **THEN** the system SHALL fall back to the bare numeric id as the link, which the canonical-slug redirect resolves on click

### Requirement: Ability and potential are shown as absolute half-star ratings

The player overview, team squad, academy, national-team squad, country free-agent list, and watchlist SHALL each show five star positions for Ability and five for Potential wherever they show a player's rating fields. Each known field SHALL show the observer's estimate on one absolute senior scale from 1 to 5 in half-star steps. One star means well short of established senior professional standard, three means a dependable senior professional and five means world-class. Ability SHALL describe current senior level. Potential SHALL describe the projected sustainable senior peak. Youth and senior sides SHALL share these meanings. Every half-star step SHALL be attainable in both fields without a prescribed team distribution. The filled portions of provisional full and half stars SHALL use gray (`#858585`). A field SHALL turn yellow when its own evidence reaches the coaching model's firm-assessment confidence. Unfilled positions SHALL stay muted. An estimate SHALL identify the observer and assessment status. Where no estimate exists, the row SHALL show five muted positions and a localized accessible description of the missing assessment. All states SHALL use the same star positions.

The squad, player overview and watchlist SHALL agree for the same player, observer, role, date and evidence. Both fields for a rostered player SHALL use the team’s head coach when present. A youth side without a head coach SHALL use the real coach responsible for its youth training when available. An academy view SHALL use the responsible coach for its team and academy group. A parent club viewing a player out on loan SHALL keep its own perspective and exclude the borrower's private training. With no responsible coach, the view SHALL use the public record and identify that source.

In a club scouting report the observer SHALL be the recruiting club. Public, club-independent views SHALL use the accessible playing record. Both ratings and any ordering by them SHALL use the same observer's estimates and be independent of hidden current ability, hidden potential and raw skill composites. For a rating sort, a missing estimate SHALL rank after all known values. A subsequent view SHALL reflect new evidence as of the simulated date without itself adding observations.

#### Scenario: Potential floor never sits below current ability

- **WHEN** both assessments exist and the projected rating falls below the same observer's current rating
- **THEN** the displayed potential stars are floored at the current stars and keep their own confidence

#### Scenario: Potential is read through a team's own coaching staff

- **WHEN** a team's own coach has enough training and match evidence for a firm projection
- **THEN** its player view displays that coach’s estimate with yellow rating stars and its confidence, and a visiting club's scouting report displays the opinion justified by its own evidence

#### Scenario: No employing club to judge the player

- **WHEN** the player is a free agent or retired
- **THEN** the page uses a club-independent assessment of recorded play for current level and any supported projection, and shows five muted positions for each missing assessment

#### Scenario: A prospect with no recorded football

- **WHEN** the current coach has yet to establish a player's level or development from performances
- **THEN** the club view shows his working estimate in gray, using his remembered judgement or his first impression from the player's standing and age
- **AND** changing only hidden ability, potential, or raw skills leaves that estimate unchanged

#### Scenario: Current level is assessed before potential

- **WHEN** the coach has a firm current-level assessment of 2.5 stars and lacks evidence to establish a development projection
- **THEN** Ability shows two full yellow stars, one half-yellow star, and two muted unfilled positions
- **AND** Potential shows the coach's provisional projection in gray, with the remaining positions muted

#### Scenario: Zero is a supported estimate

- **WHEN** an available assessment would have rounded to zero stars under the previous scale
- **THEN** the estimate remains known and displays 1/5 with its observer and assessment status on the new scale
- **AND** a legacy zero that represents a missing assessment remains unknown

#### Scenario: The lowest estimate is distinct from missing evidence

- **WHEN** a public view has a current estimate at the bottom of the scale and no supported forecast
- **THEN** Ability shows one filled star, four muted positions and the accessible score 1/5 with its source and status
- **AND** Potential shows five muted positions with a localized unknown description and no numeric score

#### Scenario: One scale spans youth and senior football

- **WHEN** a group of known assessments spans every half-star step from the lowest senior readiness to sustained world-class performance and includes a young player with much stronger projected than current ability
- **THEN** both columns can display all nine steps, the standout senior receives five Ability stars and the young player can display low Ability and high Potential
- **AND** removing the strongest player from the roster leaves the other ratings unchanged

#### Scenario: A youth team has a vacant manager seat

- **WHEN** a youth team has no head coach and an assigned youth coach has observed its players in training
- **THEN** the youth squad, player overview and watchlist show that coach’s assessments
- **AND** if the squad has no responsible coach, all three show the public assessment with any unsupported field marked unknown

#### Scenario: The player goes on loan

- **WHEN** a loan player's borrower observes new private training and the parent has received no new report or match evidence
- **THEN** his borrower squad and player overview can reflect that training while the parent’s loan row and the public national squad cannot

#### Scenario: Refresh and ordering

- **WHEN** newly available performances change the coach's current estimate and projection enough to cross half-star boundaries
- **THEN** the next squad, player and on-team watchlist views for that observer show the revised pair and repeated requests leave both values and confidence unchanged
- **AND** the academy potential tie-break and country free-agent ability sort each use their own displayed observer's estimate with missing values last within the existing sort group

### Requirement: Season-based fixture navigation only reaches seasons with matches
The system SHALL compute a season stepper for any fixture list whose matches have each been filed under a season (identified by the year the season opened). The stepper SHALL land on the requested season if it has matches, else the season under way when the caller supplies one and it has matches, else the most recent season that has matches. It SHALL only offer previous/next links to adjacent seasons that actually contain matches. Each stop SHALL be displayed by its season label: `YYYY/YY` when any match filed under that season belongs to a competition whose seasons cross the new year, otherwise the single year. Links SHALL address a season by a `season` query parameter carrying the season's opening year.

#### Scenario: No requested season and season in progress
- **WHEN** no season is requested, the caller supplies the season under way, and that season has matches
- **THEN** the stepper selects the season under way

#### Scenario: No season under way supplied
- **WHEN** no season is requested and the caller supplies no season under way
- **THEN** the stepper selects the most recent season that has matches

#### Scenario: Requested season has no matches
- **WHEN** the requested season is not among the seasons that have matches
- **THEN** the stepper falls back to the season under way if it has matches, else the most recent season that does

#### Scenario: Empty fixture list
- **WHEN** the fixture list has no matches in any season
- **THEN** the system SHALL produce no stepper at all, and the page SHALL show its empty state instead

#### Scenario: Adjacent seasons with no matches are skipped
- **WHEN** stepping forward or backward from the selected season
- **THEN** the next/previous link SHALL point to the nearest season that actually has matches, skipping any silent seasons in between

#### Scenario: Mixed calendars on one list
- **WHEN** a list holds season 2025 with only calendar-year competition matches, and season 2026 with matches from both a calendar-year league and an autumn-spring league
- **THEN** the stops SHALL read `2025` and `2026/27`

#### Scenario: Legacy year parameter
- **WHEN** a page is requested with the retired `year` query parameter and no `season` parameter
- **THEN** the parameter SHALL be ignored and the stepper SHALL land as if no season were requested

### Requirement: Generated stylesheet bundle integrity is guarded
The build-time-generated, minified CSS bundle SHALL preserve calc() operator spacing, media-query combinator spacing, and other minification-sensitive constructs required for the browser to parse it correctly.

#### Scenario: Minifier collapses a calc() operator's spacing
- **WHEN** the generated bundle contains a `calc()` expression whose binary `+`/`-` operator lost the whitespace on one side
- **THEN** this SHALL be treated as a defect in the generated bundle, since the declaration becomes invalid in every browser

### Requirement: Sitemap lists language roots, about pages, senior league pages and first-team pages
The system SHALL serve `/sitemap.xml` as an XML urlset with absolute `https://open-football.org` URLs and today's date as `lastmod`. For every supported language it SHALL list:

- the language root and the About page, monthly
- once a world is loaded, every senior (non-friendly) league at its country-scoped address and every first-team (Main) page, daily

Friendly (youth/reserve) leagues, domestic cups, playoff brackets and non-first teams SHALL NOT be listed.

#### Scenario: Senior league listed in every language
- **WHEN** a crawler fetches `/sitemap.xml` and France runs Ligue 1
- **THEN** the sitemap contains `https://open-football.org/{lang}/leagues/france/ligue-1` with a daily change frequency, for each supported language

#### Scenario: Friendly league omitted
- **WHEN** a country runs a friendly (youth/reserve) league
- **THEN** that league's page does not appear in the sitemap

#### Scenario: No world loaded
- **WHEN** the sitemap is requested before a world is loaded
- **THEN** it lists only the language roots and About pages
