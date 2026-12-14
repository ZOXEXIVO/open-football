# viewer/app Specification

## Purpose
Capture the existing observable behavior of the match replay viewer's top-level application layer: how it starts up, reports its loading progress, configures itself from the hosting page, and adapts its rendering quality and resolution to the machine it is running on.

## Requirements

### Requirement: Staged scene bring-up with progress reporting
The viewer SHALL construct its opening scene over multiple frames rather than in a single frame, and SHALL report its build progress to the hosting page as a sequence of named phases (starting, building, recording, squad, ready) so the page can render a loading indicator that reflects real progress. The viewer SHALL keep the hosting page able to repaint and respond to input while preparing the graphics pipelines required for the opening scene and the first visible players.

#### Scenario: Opening a match for the first time
- **WHEN** a viewer session is started for a match
- **THEN** the hosting page receives a sequence of progress notifications naming each phase the viewer passes through, ending with a "ready" notification, and each notification includes how many build steps are complete out of the total

#### Scenario: A phase is only reported once
- **WHEN** the viewer remains in the same phase across multiple frames
- **THEN** the hosting page is not sent duplicate notifications for that phase; a notification is only sent when the phase changes

#### Scenario: The opening scene needs uncached graphics pipelines
- **WHEN** a cold viewer session prepares the pipelines needed to draw the stadium and squad
- **THEN** the hosting page can repaint the loader and process input while those pipelines are prepared
- **AND** the viewer reports ready after the pipeline-dependent first draw and the existing settling condition are satisfied

#### Scenario: The browser renders the replay in a worker
- **WHEN** the worker initializes a transferred WebGL2 canvas, including on a browser without parallel shader polling
- **THEN** the viewer runs the replay and its rendering on the worker, reports the same startup phases to the page, and allows the page to repaint and handle input during driver work
- **AND** the replay responds to existing camera and playback controls, canvas resizes, device quality choices, and audio controls

### Requirement: Overlay stays up until players are visibly on the pitch
The viewer SHALL keep the loading state active until footballers have actually been drawn on screen (not merely constructed) and a short settling delay has elapsed, so that the frame in which player materials first compile does not appear as a visible stall inside the reveal.

#### Scenario: Squad rendered after the recording loads
- **WHEN** the recording data has arrived and a player becomes visible on the pitch
- **THEN** the viewer waits a short real-time interval after that player is first drawn before declaring the "ready" phase

#### Scenario: A goalless recording with nobody to draw
- **WHEN** the loaded recording contains no player positions to play back, or the hosting page explicitly requested an empty pitch
- **THEN** the viewer declares "ready" without waiting for any player to appear, so the loading indicator is not left showing indefinitely

### Requirement: Configuration supplied by the hosting page
The viewer SHALL be configured entirely by a document supplied by the hosting page at startup, containing the recording location, the two teams' identities and colors, the full player roster with appearance data, match events (goals, notable chances, substitutions), venue facts, and display label text; fields absent from an older document SHALL fall back to sensible defaults rather than causing a failure.

#### Scenario: Older document without team names
- **WHEN** the configuration document has no team name fields
- **THEN** the viewer still renders correctly, simply presenting no team name text alongside the team colors

#### Scenario: Older document without venue information
- **WHEN** the configuration document has no venue fields
- **THEN** the viewer treats the match as being played at a large, comfortably full stadium

### Requirement: Diagnostic overrides reachable from the page address
The viewer SHALL accept a set of optional overrides in its configuration (device class, crowd size, squad presence, render scale, chunk read-ahead, debug overlay, performance overlay) that let a user force scene characteristics that would otherwise be auto-detected, so that a failure that leaves no error trace on a handheld device can still be diagnosed by trying the scene both ways.

#### Scenario: Forcing a handheld build on a desktop browser
- **WHEN** the configuration explicitly names the device class as handheld
- **THEN** the viewer builds the reduced scene sized for constrained memory regardless of what its own detection would have concluded

#### Scenario: An invalid override value
- **WHEN** an override field contains a value the viewer does not recognize
- **THEN** the viewer falls back to its own automatic decision for that setting instead of failing or silently picking an arbitrary option

### Requirement: Rendering quality adapts downward based on measured frame cost
The viewer SHALL measure how long each displayed frame takes and, after allowing an initial settling period for the scene to finish loading, SHALL reduce its multisample rendering quality if frame times remain in a sustained "struggling" range across multiple consecutive measurements; this reduction happens at most once per session and is never reversed.

#### Scenario: Sustained slow frames on an underpowered machine
- **WHEN** frame times stay in the struggling range for two consecutive measurement windows after the settling period has passed
- **THEN** the viewer switches to its lower-sampling rendering path and does not attempt to raise quality again for the remainder of the session

#### Scenario: A momentary stall is not mistaken for a slow machine
- **WHEN** a single frame takes an extremely long time (for example because the browser tab was backgrounded or paused)
- **THEN** the viewer does not treat this as evidence the machine is struggling and does not reduce quality because of it

### Requirement: Draw resolution scales down when the display cannot be kept up with
Independently of the sampling quality decision, the viewer SHALL periodically review measured frame cost and, when the display is being missed on sustained consecutive reviews, SHALL step the replay's drawn resolution down through a fixed sequence of progressively smaller sizes while preserving the on-screen aspect ratio; this only ever steps down, never back up.

#### Scenario: A machine that cannot sustain full resolution
- **WHEN** two consecutive periodic reviews find the frame rate falling behind the display's refresh
- **THEN** the viewer redraws the replay into a smaller image stretched to fill the same on-screen area, and continues to monitor for further reductions

#### Scenario: A machine comfortably keeping up
- **WHEN** frame timings are consistently within the comfortable range
- **THEN** the viewer leaves the replay's resolution at its current setting and never increases it again once any reduction has occurred

### Requirement: Scene sizing adapts to constrained-memory devices
The viewer SHALL detect whether it is likely running on a handheld device (based on pointer/touch characteristics, user agent, and the graphics adapter actually opened) and, when so, SHALL build a smaller scene and cap render target size to reduce the chance the browser tab is terminated for excessive memory use; this device classification is corrected at most once, downward only, once the real graphics adapter is known.

#### Scenario: A touch device is detected
- **WHEN** the browser reports any of several touch or handheld indicators
- **THEN** the viewer builds the constrained-memory scene variant from the start

#### Scenario: The graphics adapter reveals a handheld device the initial probe missed
- **WHEN** the actual graphics adapter opened for rendering turns out to be a touch-enabled Apple device after the viewer initially assumed a full-size desktop
- **THEN** the viewer corrects its device classification to handheld before the scene is built further, and does not revert this correction later

### Requirement: Session reports its own resource usage
The viewer SHALL be able to report, at any point in its lifecycle, how much memory it currently holds across the major categories of scene content (crowd, ground, textures, squad geometry, per-player materials, render targets, and recording data) plus the browser's committed memory, so that a session that fails without leaving any browser error trace can still be diagnosed from what was last shown on screen.

#### Scenario: The viewer reaches the ready phase
- **WHEN** the viewer completes its bring-up and reports the "ready" phase to the hosting page
- **THEN** it also emits a one-time summary of everything currently held in memory, broken down by category

#### Scenario: A device class is included with every progress update
- **WHEN** any progress phase is reported to the hosting page
- **THEN** the notification includes the current memory usage figures and which device-size classification the viewer is using, so the state at the moment of a failure is visible on screen

### Requirement: A still frame does no scene work
When nothing the picture depends on has changed since the previous frame, the viewer SHALL NOT re-pose any player, and SHALL NOT rewrite any transform, visibility or interface element. A paused replay with a still camera is the main case. Such a replay SHALL cost a small fraction of a playing one.

#### Scenario: Paused with a still camera
- **WHEN** playback is paused and the camera is not moving
- **THEN** the frame-cost readout shows the viewer's own update work at no more than a third of its cost during play, what is left being the fixed cost of running its systems at all
- **AND** no player, ball, shadow, name plate or interface element is rewritten from frame to frame

#### Scenario: Flying the camera over a paused replay
- **WHEN** playback is paused and the viewer flies the camera
- **THEN** only the camera and what is drawn relative to it (the sky backdrop and the name plates) change from frame to frame, and every player keeps his pose

#### Scenario: Interface at rest
- **WHEN** the clock label, the speed label and the transport bar have nothing new to show
- **THEN** none of them is rewritten, and the interface layout is not recomputed for them

### Requirement: Crowd geometry follows the rendering tier
The crowd's figures SHALL be built at a level of geometric detail chosen by the same rendering-tier decision, made before the scene is built, that chooses the squad's detail and the antialiasing. A machine that draws the squad at reduced detail SHALL therefore draw the crowd at reduced detail too.

Reducing the crowd's detail SHALL NOT change how many spectators there are, where they sit, or what they wear. The explicit crowd override SHALL still force either level.

#### Scenario: A desktop on the post-processed tier
- **WHEN** the viewer settles on the post-processed tier on a desktop before the scene is built
- **THEN** the crowd is built from the reduced figure, with the same seats, density and colours as on the multisampled tier

#### Scenario: The page asks for the full crowd
- **WHEN** the configuration explicitly asks for the full crowd
- **THEN** the full figure is built whatever the tier

#### Scenario: A handheld device
- **WHEN** the viewer runs on a handheld device and the page asks for no crowd override
- **THEN** no crowd is built, as before

### Requirement: Broadcast playback meets device targets and preserves frame pacing

During a 60-second foreground replay of the reference large fixture at normal speed with 22 players and the default device settings, the viewer SHALL sustain at least 60 fps on the reference desktop and 30 fps on the reference physical handheld. Sustained fps is the number of frames drawn divided by elapsed playback test time, rounded to the nearest whole fps. The reference devices, browser versions, display settings, recording and camera path SHALL be fixed before collecting the original viewer baseline.

For each device, the median and 95th percentile of whole-frame times SHALL each stay within 5% above the original viewer's corresponding measurement in matched runs. The viewer SHALL meet the targets without reducing the effective resolution, sampling quality, player detail or crowd coverage relative to that baseline. The comparisons SHALL use the median result of three runs per build for each metric.

#### Scenario: The desktop shows a packed fixture
- **WHEN** the default 1920 × 1080 desktop broadcast follows the ball across the pitch with spectators visible
- **THEN** playback meets the 60 fps target and both frame-time limits with the same or better effective settings

#### Scenario: The physical handheld plays the same fixture
- **WHEN** the same recording plays in landscape on the reference handheld at its usual viewport with its default crowd setting
- **THEN** playback meets the 30 fps target and both frame-time limits without an additional quality drop, a browser reload or a lost rendering context

#### Scenario: A fast machine still exceeds the frame target after slowing down
- **WHEN** average fps exceeds the device target but the median or 95th percentile frame time rises by more than 5% in the matched comparison
- **THEN** the performance check fails for that device

### Requirement: Richer artwork stays within startup and memory budgets

Under the same cold-start conditions for each reference device, median time from opening the replay to the ready signal SHALL stay within 10% above baseline. Peak committed Wasm memory and reported scene asset bytes through startup and playback SHALL each stay within 10% above baseline. Comparisons SHALL use three matched runs and the median for each metric. The opening scene SHALL remain responsive on both supported hosting paths without waiting for player pictures.

#### Scenario: Open with an empty browser cache
- **WHEN** the replay starts on a worker-owned canvas or the page fallback with player pictures delayed
- **THEN** the loader continues to repaint and accept input, the first visible players have complete faces, and the viewer reaches ready within the startup budget

#### Scenario: Revisit players and both ends of the stadium
- **WHEN** the same lineup, goal and substitution are revisited after the roster's pictures have settled and the required recording intervals are resident
- **THEN** the memory limits hold and repeated camera changes or seeks do not accumulate additional copies of player or stadium resources

### Requirement: Both replay hosts run without Bevy

The embedded viewer and standalone match viewer SHALL build, run and pass their tests without Bevy. Their resolved dependencies, including optional and test dependencies, SHALL contain no Bevy packages. The delivered replay SHALL use one WebAssembly renderer for both the worker-owned canvas and the in-page canvas. Neither path SHALL load a second engine or require graphics capabilities beyond the existing WebGL2 browser baseline.

#### Scenario: Clean viewer build
- **WHEN** the viewer is built from its locked dependencies for the browser and its native tests run
- **THEN** the dependency inventory and staged viewer contain no Bevy crates, plugins or engine assets
- **AND** the embedded and standalone hosts can each start the resulting build with their existing configuration and recording data

#### Scenario: Rendering in a worker is unavailable
- **WHEN** a browser can render WebGL2 on the page but cannot transfer the canvas to a rendering worker
- **THEN** the same viewer build plays the recording on the page with working controls, sound, progress reporting and device quality selection
- **AND** the browser requests no alternative renderer

#### Scenario: Rendering fails after transfer
- **WHEN** a worker has taken ownership of the canvas and cannot create the required graphics resources or loses its context
- **THEN** the viewer reports failure to its host and stops rendering without starting a second session on the transferred canvas

### Requirement: Cold startup and peak memory improve on each device

For the same complete replay at equivalent quality, the viewer SHALL reach ready sooner and use less peak memory than the pre-replacement viewer. Median cold time to ready, median peak committed Wasm bytes and median peak reported scene asset bytes SHALL each be strictly lower. Compare each metric independently over three matched runs per build on the reference desktop and physical handheld, separately for worker rendering where supported and in-page rendering. A gain on another device or metric SHALL NOT offset a tie or regression. The existing startup, memory and playback budgets remain in force.

Measure elapsed time from opening the match page with an empty cache to the ready notification after the complete first playable picture and existing settling interval. Measure each memory peak from initialization through the same 60 seconds of foreground play with 22 players and the same subsequent portrait, seek, camera and resize sequence. Use identical resource categories, accounting boundaries and quality settings for both builds, including transient resources and any equivalent allocations moved outside Wasm.

#### Scenario: An uncached replay starts on either path
- **WHEN** the same large fixture starts from a cold cache on a supported path with the same network conditions and portrait delays
- **THEN** the median time to ready is shorter than for that path on the reference build
- **AND** the opening shot already shows the complete stadium and visible players, accepts input and has no deferred initialization stall when play starts

#### Scenario: Memory use rises after startup
- **WHEN** the viewer loads portraits, follows the ball across the pitch, revisits a goal and substitution and resizes the picture
- **THEN** the median of the per-run peak committed Wasm bytes and the median of the per-run peak held asset bytes are both below their corresponding reference values
- **AND** repeated visits do not accumulate extra copies of geometry, textures, recording data or render targets

#### Scenario: A faster load conceals higher memory use
- **WHEN** a candidate downloads fewer bytes and starts faster but equals or exceeds either reference memory peak on the handheld
- **THEN** the comparison fails even if the desktop improves and the original memory allowance is met

### Requirement: Replay presentation matches the reference at equal quality

The viewer SHALL preserve or improve visible detail, legibility, motion continuity and lighting compared with the last pre-replacement viewer. The comparison SHALL use aligned stills and moving sequences from the same recordings, portrait inputs, camera paths, playhead times and frame steps on the same display and device settings. Actual resolution, antialiasing quality, shadow coverage, player detail and crowd coverage SHALL meet or exceed the reference for each device tier. The existing frame pacing, memory, startup and paused-work limits SHALL continue to apply.

#### Scenario: Broadcast play crosses the penalty area
- **WHEN** the same passage of a packed fixture is viewed at broadcast distance and then from near the goal
- **THEN** the ball, pitch lines, mowing direction, grass wear, skinned kits, crowd blocks and contact shadows remain as distinct and stable as in the reference
- **AND** player and ball placement, foot plants, a strike, a keeper dive and a net deflection retain their recorded timing with no new sliding, clipping, flicker or gaps in clothing

#### Scenario: A close-up crosses detail levels
- **WHEN** a lineup or substitution shows a player from the front, side and back before returning to live play, with a photograph, a drawn portrait or a local fallback
- **THEN** the player's profile, facial features, coloring, hair, physique, garment detail, number and lettering retain their identity and clarity throughout the shot
- **AND** a delayed picture causes no blank frame, mismatched body or change to a teammate

#### Scenario: The picture and controls agree across hosts
- **WHEN** a viewer follows a player, pauses, scrubs across a clip gap, resumes, watches a goal and reaches full time using the same inputs on the worker and page paths
- **THEN** the same player, camera framing, score, celebration, cut, audio events and result appear at corresponding moments
- **AND** the labels, timeline markers, controls and cards remain as legible as the reference and respond at their drawn locations after resizing and fullscreen changes

#### Scenario: Performance is measured on a lower quality setting
- **WHEN** the candidate achieves its frame target by shrinking the scene, dropping shadow detail, simplifying the squad or reducing the crowd below the reference at the same settings
- **THEN** the quality comparison fails even if the replay starts faster and draws more frames

#### Scenario: The handheld runs the constrained scene
- **WHEN** the same recording runs on the reference physical handheld with its default quality settings
- **THEN** the crowd remains off, the empty stands retain their detail, the squad and pitch match the handheld reference, and the touch controls and labels remain clear at the display resolution
