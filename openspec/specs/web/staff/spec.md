# web/staff Specification

## Purpose
Describes the web pages available for a member of club staff, identified by staff id: a profile/attributes page
and a personal/psychological profile page, both scoped to the team the staff member currently works for.

## Requirements

### Requirement: Staff profile page

The system SHALL provide a staff overview by staff ID with identity, role, contract terms, coaching, goalkeeping, mental, knowledge and medical ratings, and a list of players the staff member has worked with. It SHALL preserve the assigned team's navigation and the Main team's contract link. The overview and personal tab SHALL show the localized original job title while the imported appointment is current, the current game role for subsequent appointments, and an annual label for annual pay.

#### Scenario: Requesting a staff member's profile

- **WHEN** a user requests the staff page for a valid staff ID
- **THEN** the system returns the role, age, birth date, nationality, current team, annual salary and expiry when contracted, and the full set of coaching, goalkeeping, mental, knowledge and medical ratings

#### Scenario: Unknown staff id

- **WHEN** the requested staff ID does not resolve to a staff member on any team
- **THEN** the system returns a not-found error even if that number identifies a player

#### Scenario: Known-players list

- **WHEN** the staff member has dossier records for players they have worked with
- **THEN** the system returns up to 24 resolvable active or retired players, warmest first with ties broken by most matches together
- **AND** each row gives a five-step regard label, spell and match counts, whether they work together now or how the relationship ended, and any medals and scars

#### Scenario: The appointment has a specialist title and no birth date

- **WHEN** an imported head doctor has no recorded birth date and comes from a country without a playable league
- **THEN** the overview identifies the nationality and shows an unknown age and birth date
- **AND** both profile tabs identify the head doctor by that title and show the same annual wage and expiry as the staff roster

### Requirement: Contracted to on a staff profile always identifies the Main team

Whenever a staff profile displays “Contracted to” in any supported language, the field SHALL show the employing club’s Main team name and link to that team’s page in the current language. This applies to every assignment, including B, Second, Reserve and youth teams. The title, subtitle and squad navigation SHALL retain the assigned team. The field SHALL NOT substitute a secondary squad if the Main team is unavailable.

#### Scenario: A coach works with the under-20s

- **WHEN** a reader opens the English profile of a coach assigned to Fiorentina U20
- **THEN** the contract line reads “Contracted to Fiorentina” and links to `/en/teams/fiorentina`
- **AND** the squad subtitle links to `/en/teams/fiorentina-u20`

#### Scenario: A coach works with a B or Second team

- **WHEN** the assigned squad appears first in the club’s team list and the Main team has its own display name
- **THEN** the translated contract label precedes the Main team’s exact name and the link opens the Main team in the selected language

#### Scenario: No usable Main team link

- **WHEN** the Main team has no usable slug or cannot be identified
- **THEN** the field shows the Main team’s name as plain text if known, or localized unknown text otherwise

### Requirement: Staff personal profile page
The system SHALL provide, for a staff member, a personal/psychological profile page: personality radar (eight
hidden traits), behavioural/coaching-style/license summary, fatigue and job satisfaction, recent performance
metrics, a recent-events feed, and — for scouting roles — a player-monitoring workload.

#### Scenario: Requesting the personal profile
- **WHEN** a user requests the personal page for a staff member
- **THEN** the system SHALL return the personality radar values, coaching style, license tier, fatigue and job
  satisfaction percentages, mental attribute ratings, contract salary/expiry, and up to 8 recent events
  (newest first) each flagged positive or negative

#### Scenario: Scouting-role monitoring workload
- **WHEN** the staff member holds a scouting position
- **THEN** the system SHALL additionally return every player they are currently monitoring, with target club,
  monitoring status, confidence percentage, observation counts, assessed ability/potential, and the latest
  recruitment-meeting vote when one exists

#### Scenario: Non-scouting role
- **WHEN** the staff member does not hold a scouting position
- **THEN** the system SHALL return an empty monitoring list rather than an error

### Requirement: The staff overview uses the imported person's photograph

The overview SHALL use the player's photo URL pattern `https://open-football.org/player/{staff_id}.png` with the imported staff ID, a player-style frame, the staff name as alternative text and the same photo attribution as player profiles. It SHALL use a local neutral placeholder for generated staff and unavailable photographs. A staff view SHALL never request a player's generated face as a fallback.

#### Scenario: An imported staff photo loads

- **WHEN** a reader opens `/en/staff/6701089` for Mikel Arteta and the photograph loads
- **THEN** the frame shows `https://open-football.org/player/6701089.png` with his name and DF11 attribution beside the profile details

#### Scenario: The image is missing or fails to decode

- **WHEN** an imported staff photo fails, even for an ID that also identifies a player
- **THEN** a neutral placeholder occupies the same frame without a broken image, photo attribution or further image requests

#### Scenario: A generated employee has no source photograph

- **WHEN** the overview is opened for a procedurally generated staff member
- **THEN** the placeholder is shown directly without requesting a remote photograph or showing photo attribution

### Requirement: Players he knows is a readable, responsive panel

When at least one dossier resolves, the overview SHALL present the translated heading and note with a five-column table for player, spells, matches, regard and standing. Column headings SHALL align with their values. The name SHALL link to the player's page in the active language. The standing SHALL have space for readable relationship text with individually separated, wrapping medal and scar labels. At narrower widths all five columns SHALL remain accessible without horizontal scrolling of the entire page.

#### Scenario: A relationship has several distinctions

- **WHEN** a reader views the English panel at 1280px with a “Loan ended” row, two medals and a scar
- **THEN** the relationship and each label are visually distinct and fit within the standing column, with numeric counts under their own headings
- **AND** the skill ratings above the panel keep their original layout

#### Scenario: A narrow screen displays translated text

- **WHEN** the profile is 360px wide and includes a long name, translated regard and several badges
- **THEN** the photo and identity remain readable and the table content stays accessible without clipping, overlapping text or page-wide overflow
- **AND** any horizontal scrolling is confined to the table and usable with the keyboard

#### Scenario: The employee has no displayable dossier

- **WHEN** the staff member has no records or none of the recorded players resolve
- **THEN** the heading, note and table are all absent
