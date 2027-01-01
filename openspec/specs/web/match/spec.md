# web/match Specification

## Purpose
Defines the match-viewing page and its supporting streamed-replay data delivery: the scoreboard/squad page for a finished fixture and the chunked, gzip-compressed recording the in-browser 3D viewer fetches to play it back.

## Requirements

### Requirement: Match page renders the fixture scoreboard and squads
The system SHALL serve a match page at `/{lang}/match/{match_id}` showing the competition name, full-time score, both teams' goal-scorer lists (with minute and own-goal marker), player of the match, and each side's starting eleven and substitutes with position, rating, and substitution minutes.

The match page SHALL use the recorded team sheets for the scoreboard, desktop and mobile squad lists and any replay. A missing player profile SHALL leave the player's place and match events intact. Only players with profiles SHALL have profile links.

#### Scenario: Viewing a finished league match
- **WHEN** a client requests `/{lang}/match/{match_id}` for a match that has finished with recorded details
- **THEN** the response renders the home and away team names/slugs, the score, each goal event linked to the scorer's player page when a profile exists, the player-of-the-match name, and the starting/bench squads for both sides

#### Scenario: International fixture resolves team identity from countries
- **WHEN** the requested match's league is `international`
- **THEN** the "team" name, slug and colours are resolved from the two countries involved rather than from club/team records, and the venue defaults to a generic national-stadium description

#### Scenario: An international squad includes temporary players
- **WHEN** a senior or U21 match includes temporary players whose call-ups have since ended
- **THEN** the page uses each saved name first, then looks for the same ID in the country's current squad at that level if the name is missing
- **AND** the scoreboard, squad lists and replay use the same identity for each player, including the player of the match
- **AND** a scorer without a profile still appears with the goal minute, with an own goal marked and listed for the opposing side

#### Scenario: An older match has no surviving names for one side
- **WHEN** the match records both elevens but only eight home starters and no away players can still be identified
- **THEN** both desktop and mobile lists show all 22 starters and every recorded substitute in team sheet order
- **AND** each unidentified player has a localized label such as `Player 10`, numbered from one on each side with the bench following the starters
- **AND** ratings and substitution minutes remain attached to the original players, and the eight available profiles remain linked

#### Scenario: Match not found
- **WHEN** the requested `match_id` does not exist in the global match store nor in any league's or domestic cup's match collection
- **THEN** the system SHALL respond with a not-found error

#### Scenario: Match has no recorded details or score yet
- **WHEN** a match exists but its result details or score have not been computed
- **THEN** the system SHALL respond with a not-found error rather than a partially filled page

### Requirement: Match page configures an embedded 3D replay viewer
The system SHALL emit, inline in the page, a JSON configuration describing every player, goal, chance, substitution, venue and team colour needed by the WebAssembly match viewer to replay the fixture, and SHALL only offer the replay when match recordings are enabled and the viewer build is available.

#### Scenario: Recordings enabled and viewer available
- **WHEN** match recordings are enabled for the running instance and the WebAssembly viewer was built
- **THEN** the page includes the replay stage, loading UI, and a viewer configuration document listing players (with shirt number, appearance, starting/bench flag and available portrait URLs), goal/chance/substitution timelines, and venue capacity/attendance/reputation figures

#### Scenario: Replay tracks include players without profiles
- **WHEN** an international recording includes starters and substitutes who have no player profiles
- **THEN** the viewer receives every recorded ID once with its original side and starting status, so the opening lineups and later substitutions match the recording
- **AND** each player keeps an available shirt number or takes his team's one-based sheet number
- **AND** players without profiles use an appearance based on their ID and country, with no photo or face URL

#### Scenario: A stand-in's position is missing
- **WHEN** a player without a profile has no recorded tactical slot
- **THEN** the page and viewer use the first available position from his playing stints, his natural position or the position group in his match statistics, in that order
- **AND** without any of those, a starter takes his place in the starting formation with the goalkeeper first, and a substitute is labelled `SUB`

#### Scenario: Recordings enabled but viewer not built
- **WHEN** match recordings are enabled but the WebAssembly viewer was not built for this deployment
- **THEN** the page shows a message explaining the viewer is missing and how to add the required build target, instead of the replay stage

#### Scenario: Recordings disabled
- **WHEN** match recordings are disabled for the running instance
- **THEN** the page shows a message explaining recordings are off, without a viewer configuration or replay stage

### Requirement: The match page remains responsive while loading the replay engine
For a match with an available 3D replay, the match page SHALL keep the loading indicator repainting and allow navigation and page controls to respond while it downloads and prepares the WebAssembly viewer. It SHALL request the viewer assets for the build identified by the page and use the browser's normal HTTP caching for repeat visits to that build. The loader SHALL display localized status and use measured progress or the actual startup phase.

#### Scenario: First replay after a viewer build changes
- **WHEN** a match page references a viewer build the browser has not cached
- **THEN** the page loads the JavaScript and Wasm for that build, and the loader can repaint and the match page can handle input throughout download, preparation, and the transition into scene startup
- **AND** the loader advances from download status to engine preparation and the viewer's reported phases as that work progresses

#### Scenario: Opening a replay again on the same deployment
- **WHEN** the browser has a fresh cached copy of the active viewer build
- **THEN** it can reuse the cached assets and start the replay with the same responsive loader and readiness transition

#### Scenario: Download progress cannot be measured
- **WHEN** the browser cannot determine the fraction of viewer bytes received
- **THEN** the localized loading status remains active and advances when the engine reaches the next phase

#### Scenario: Viewer startup fails
- **WHEN** the viewer JavaScript or Wasm fails to load, the Wasm cannot be initialized, or the renderer reports an unrecoverable startup failure
- **THEN** the loader shows the localized failure state, and the scoreboard, squads, and navigation remain usable

#### Scenario: The browser supports a worker-owned WebGL2 canvas
- **WHEN** the page starts the replay on a browser that can render its canvas in a dedicated worker
- **THEN** the replay starts in the worker and the page continues to handle focus, viewport changes, fullscreen, and audio activation

#### Scenario: The user leaves a worker-hosted replay
- **WHEN** a match page with an active replay worker is left or restored from browser history
- **THEN** the departed page releases the worker and its canvas resources, and the restored match starts one fresh replay session

### Requirement: Match metadata endpoint reports chunk layout
The system SHALL serve replay metadata at `/api/match/{match_id}/metadata`, returning the chunk count, the duration each chunk covers, the total match duration, and — for a clipped recording — the list of `[start, end]` millisecond ranges the recording actually covers.

#### Scenario: Full recording has no segment list
- **WHEN** metadata is requested for a match recorded in full (not clipped to goals/chances)
- **THEN** the response omits the `segments` field entirely, which the client is expected to read as "the whole match is covered"

#### Scenario: Clipped recording reports its covered ranges
- **WHEN** metadata is requested for a match whose recording was clipped to goal/chance windows
- **THEN** the response includes a `segments` array of `[start_ms, end_ms]` pairs naming exactly the covered stretches

#### Scenario: No recording stored for the match
- **WHEN** metadata is requested for a match that has no recording files on disk (recordings were off, or nothing was written yet)
- **THEN** the system SHALL respond with a not-found error

### Requirement: Match chunk endpoint streams gzip-compressed replay windows
The system SHALL serve one replay chunk at `/api/match/{match_id}/chunk/{chunk_number}`, returning the chunk's bytes with `Content-Type: application/gzip` and `Content-Encoding: gzip`, without re-inflating them server-side.

#### Scenario: Requesting an existing chunk
- **WHEN** a client requests a chunk number that has a file on disk for the match
- **THEN** the system SHALL return the stored gzip bytes unchanged with the gzip content headers

#### Scenario: Requesting an empty or out-of-range chunk
- **WHEN** a client requests a chunk number for which no file was written (an empty window, or a number past the recording)
- **THEN** the system SHALL respond with a not-found error naming the missing chunk and match

### Requirement: Replay recordings are written per league in five-minute chunks
When a match finishes and recordings are enabled, the system SHALL split its position/event recording into fixed-duration windows, gzip-compress each non-empty window, and write them plus a metadata document under a per-league directory keyed by match id.

#### Scenario: A goal-only clipped recording skips empty windows
- **WHEN** a match's recording only covers goal moments and long stretches of the match have no recorded data
- **THEN** only the windows containing data are written to disk, and the metadata's chunk count still reflects the full number of windows across the match so chunk indices stay aligned to match time

#### Scenario: An unrecorded match still gets metadata
- **WHEN** a match is played with recordings switched off or produces no position data
- **THEN** the system SHALL still write a metadata document (with zero chunks) so the viewer can distinguish "not recorded" from "not yet written"

### Requirement: The full replay download is smaller on a cold visit

For each of the worker and page rendering paths, the match page SHALL require fewer encoded response body bytes for its replay software than the pre-replacement build. The gzipped WebAssembly module itself SHALL also be smaller. Both comparisons SHALL use freshly staged release builds with the same toolchain, optimization and compression settings, browser, fixture, enabled features and empty cache.

The total SHALL include all viewer modules, bindings, worker and host scripts, viewer-specific inline code and rendering assets required for the complete replay, including resources loaded after the first frame. Count each network transfer once at its encoded size. Measure inline viewer code separately using the same compression settings for both builds. Exclude unrelated page content, recording data, fixture configuration and the existing per-player portrait responses.

#### Scenario: An uncached match opens on either rendering path
- **WHEN** the same replay is loaded from a clean cache first with worker rendering and separately with in-page rendering
- **THEN** the compressed module and the total replay software bytes are each strictly smaller than the corresponding reference measurement on both paths
- **AND** the viewer uses the versioned assets of the active build and retains the existing repeat-visit caching behavior

#### Scenario: A smaller module shifts bytes to another file
- **WHEN** the compressed module shrinks but additional scripts, shader data, fonts or deferred resources bring the total to or above the corresponding reference size
- **THEN** the download comparison fails for that path

#### Scenario: Required files are missing or stale
- **WHEN** a staged asset is a placeholder, belongs to an earlier build or fails to load for the comparison
- **THEN** the incomplete download cannot count as a size reduction

### Requirement: Replay chunks carry the keeper action active in each recorded window

A new replay chunk containing keeper motion SHALL include it as optional data alongside the existing position tracks. A reader starting at the first playable instant of a chunk or retained clip SHALL be able to recover the active keeper action, its elapsed time and any current hold from that window. Only actions belonging to recorded play SHALL be exposed. A continuation SHALL NOT cause a second takeoff, contact or release.

#### Scenario: An action crosses five minutes
- **WHEN** a keeper takes off before a five-minute boundary and touches the ball after it
- **THEN** the later chunk opens in the correct phase of the same flight and includes the touch once at its match time
- **AND** loading both chunks produces the same action as following uninterrupted play

#### Scenario: A clipped replay opens during recovery
- **WHEN** the retained clip begins with the keeper down holding a catch and the preceding play was discarded
- **THEN** the clip opens with the correct recovery and hold without exposing a discarded contact or requiring the earlier chunk
- **AND** no motion record creates a chunk for an empty window, extends a clip or changes its start time

#### Scenario: Existing readers and delivery paths
- **WHEN** a local or worker-produced replay with keeper data is fetched through the existing metadata and chunk endpoints
- **THEN** a reader that ignores the extra data can still play the existing ball, player and available event tracks, with unchanged chunk indices and coverage
