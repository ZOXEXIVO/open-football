# viewer/art Specification

## Purpose
Captures the existing, observable visual behavior of the replay viewer's generated art assets — faces, portraits, shirt lettering, perimeter boards, netting, turf, and the crowd — all painted at startup rather than loaded from external files.

## Requirements

### Requirement: Local surfaces are complete before optional player pictures arrive

The viewer SHALL generate the initial player faces, kits, numbers, names, name plates, perimeter boards, goal netting, turf, football, stadium seating, spectators and sky locally by their first visible frame. Only the player photograph and drawn portrait URLs supplied by the host SHALL be eligible for network image requests.

#### Scenario: Replay opens with no network image requests
- **WHEN** a match with no player picture URLs opens
- **THEN** the first revealed scene has complete player and ground surfaces without any network image request or visible loading gap

#### Scenario: The host provides photographs and portraits
- **WHEN** a replay opens with picture URLs
- **THEN** all image requests are confined to those sources and a delay or failure leaves every surface fully drawn

### Requirement: Player faces are shown as photographs, generated portraits fill in the rest
The viewer SHALL project the player's own usable photograph onto the front of his shaped head, with a generated portrait as fallback. It SHALL preserve facial proportions using one scale for both axes and place the eyes, nose and mouth on the corresponding facial features. The sides, back, underside and any uncovered edge SHALL remain opaque and use the player's skin, hair, eye color, brow weight, beard and baldness, matching the accepted picture's cheek and hair tones.

#### Scenario: A player with a known photograph takes the field
- **WHEN** the viewer accepts a player's photograph
- **THEN** his photograph appears on the front of his head, orthographically projected and scaled so his measured inter-pupil distance matches the head model's eye spacing, and the rest of the head (not covered by the photo) is filled with a generated face toned to match the photograph's cheek and hair coloring

#### Scenario: A player's face never shows a hole or a mismatched patch
- **WHEN** a photograph is too narrow, too short, or missing for a player
- **THEN** a fully generated face covers the head until a usable picture is available, without a transparent gap or a discolored patch

#### Scenario: An oblique close-up reveals the sides
- **WHEN** the lineup camera passes a photographed player and the viewer orbits toward the back
- **THEN** there is one pair of eyes, one nose and one mouth, with no second set of features at the edge, stretched cheek, rectangular photo border, hard color seam or duplicate hairline

### Requirement: Shirts are lettered with numbers, back names, and a front name plate
Every outfield shirt SHALL carry a squad number on the back, the player's surname above it when it can be printed, and a rounded name plate on the front showing the surname in the kit's print color knocked out of a plate in the shirt's own color; all lettering SHALL be drawn in capitals using one of two compiled-in typefaces (a Latin face and a wider-coverage fallback face), with unsupported accented characters folded to their closest plain Latin equivalent rather than dropped as a blank box.

#### Scenario: A name uses only accented Latin characters the primary face supports
- **WHEN** a player's surname (e.g. "Conceição") is printed on the back of his shirt
- **THEN** every character is set in the same typeface as the rest of the viewer's labels, printed as spelled rather than stripped of its accents

#### Scenario: A name contains no character either compiled-in face can draw
- **WHEN** a player's surname folds to nothing under both typefaces
- **THEN** the shirt is printed with its number alone and no blank or placeholder lettering appears where the name would go

#### Scenario: A short surname on the front name plate
- **WHEN** a two-letter surname such as "LI" is placed on the front name plate
- **THEN** the plate is still drawn wide enough to read as a name badge rather than shrinking to a near-square patch around the letters

### Requirement: Perimeter boards show a sponsor lockup that repeats around the pitch
Each perimeter hoarding SHALL display a lockup of a mark (initials in a rounded tile), a wordmark, a divider, and an address sharing one baseline, tiled repeatedly along the board's length with visible air between repeats; if none of the sponsor's text can be drawn by either compiled-in face, the board SHALL render as a plain, unlettered panel in the board's base color instead of an empty or broken texture.

#### Scenario: A sponsor lockup is viewed edge-on from the broadcast camera
- **WHEN** the camera views a perimeter board nearly end-on along the touchline
- **THEN** the lettering remains legible along the board's full length rather than blurring away on the far half

#### Scenario: Sponsor text cannot be rendered by any available face
- **WHEN** a hoarding is given text with no drawable characters in either typeface
- **THEN** the board is shown as a plain colored panel with no advertising, rather than an empty or corrupted texture

### Requirement: Goal netting visibly moves and reads as cord, not a flat sheet

Both goals SHALL show a continuous grid of softly edged, off-white cords with open spaces between them. At rest the spacing between adjacent cords SHALL be approximately 12 cm across the back, sides and roof. Cords SHALL have enough apparent thickness to remain visible during play, with a shaded profile and small, distinct joins at close range. The pattern SHALL stay attached to the net as it stretches and recovers.

#### Scenario: Looking through the back and side of a goal
- **WHEN** a close camera looks through the back of either goal and moves around a corner towards the side and roof
- **THEN** roughly 60 openings span the width of the back, with similarly spaced strands on the other faces and continuous edging at their joins
- **AND** crossings have visible relief, the centres of the openings are clear and the ball and players remain visible through overlapping faces

#### Scenario: The broadcast camera pans and pulls away
- **WHEN** the camera moves from a close oblique view to normal broadcast distance and then to a wide view
- **THEN** the net remains distinct from the white frame and play remains legible through it
- **AND** finer strands soften smoothly as they become too small to resolve, without flashing, crawling dots, moving bands or a solid veil

#### Scenario: The ball strikes the net
- **WHEN** the goal net deforms after a shot
- **THEN** nearby cords curve around the ball, their crossings move with the pocket and the openings change shape as the ripple passes
- **AND** the pattern returns to its original alignment after release and settling, without sliding across the net or separating at a seam

### Requirement: Turf is painted as a mown lawn with visible mowing stripes
Healthy turf SHALL show dense, individually oriented grass blades, most laid flat by mowing, with some upright blades and scattered pale cut tips. Where mowing reverses between passes, the pitch SHALL show alternating light and dark bands. A plain field SHALL retain directional grass texture without imposed bands. Blade relief, cut tips, worn areas and paint edges SHALL remain fixed to the turf and resolve smoothly with distance.

Within each pass, groups of flattened blades SHALL follow the cut with small, irregular differences between tufts. The dominant direction SHALL reverse on the next pass. Changes in color, relief and lighting SHALL preserve that direction without visible waves across the grass or ripples traveling with the camera.

At normal broadcast distance, healthy turf SHALL show subtle, irregular changes in green tone, density and reflected light over areas several metres across. These variations SHALL extend through the mowing passes. Fine blade detail SHALL soften with distance without covering the field in uniform speckle or a glossy sheen.

Worn patches SHALL change both the visible grass cover and the way the ground catches light. Compressed grass SHALL have less raised blade detail, thinning areas SHALL show broken tufts and dry stems, and exposed earth SHALL have a matte, granular appearance free of grass tips and mowing stripes.

#### Scenario: A wide shot of the pitch is shown
- **WHEN** the camera frames the whole playing surface of a well-kept striped field
- **THEN** alternating bands remain visible as broad changes in reflected light across a continuous grass surface

#### Scenario: The camera drops to the goalmouth and pans away
- **WHEN** a low shot crosses the painted goal area, worn patches and adjacent grass before returning to the gantry
- **THEN** blade clumps, flattened or exposed patches and paint over the grass are distinguishable nearby
- **AND** the wide view has no visible tile boundaries, crawling grain, harsh repeating scratches or flashing markings

#### Scenario: A diagonal blade crosses a texture corner
- **WHEN** a close view follows a curved blade across the edge or corner of a repeating grass tile
- **THEN** the blade tapers from a shaded root to a lighter tip without gaps, doubled edges or a change of lean at the seam
- **AND** the relief follows the same curve as the blade's colour, with pale ends on cut blades and green tips on taller blades missed by the mower

#### Scenario: Following the cut at grass level
- **WHEN** the camera travels down a mowing pass and crosses into the next one
- **THEN** nearby tufts have a coherent direction within the pass and lie the other way across the soft transition
- **AND** the grain has no visible swirls, periodic bends or repeated grid of clumps

#### Scenario: Panning and zooming over the same patch
- **WHEN** a broadcast pan and a low oblique camera move across a striped field and a plain field, including while playback is paused
- **THEN** the same tufts and worn areas stay in place as finer detail fades smoothly with distance
- **AND** where several blades share a pixel, their colours blend towards the venue's grass colour while larger patches of growth remain visible
- **AND** there are no traveling light bands, rippling shadows in the grass, shimmering edges or artificial stripes on the plain field

#### Scenario: The broadcast follows a pass across open grass
- **WHEN** a sideline camera frames play between the penalty area and halfway, with open grass in the foreground, on a plain and a striped field
- **THEN** broader patches of denser and thinner growth remain visible as the fine texture softens toward the far touchline
- **AND** no repeated flecks, regular weave or uniform yellow-green grain dominates the open grass
- **AND** the ball, boots, contact shadows and white lines remain distinct in both sun and shade

#### Scenario: The camera looks across a heavily worn patch
- **WHEN** a low camera moves from healthy grass across the edge of a worn goalmouth to exposed ground and back
- **THEN** the raised tips and directional highlights diminish through flattened tufts and dry stubble to dull earth
- **AND** small clumps of surviving grass break up the transition without a hard outline, a smooth colour wash or a mowing stripe continuing across bare soil

### Requirement: The crowd is painted as individually distinguishable spectators
When the crowd is enabled, stand seating SHALL show spectators wearing mostly neutral, desaturated coats, with the home club's colors worn only in blocks tied to allegiance and the visiting club's colors worn only in the away end. Each spectator's head SHALL be textured as a full wrapped head (front, sides, and back) with the more detailed painting concentrated on the front-facing quarter, so faces remain legible at typical broadcast distance. Clothing SHALL show distinct collars, folds and combinations of outerwear, hats and scarves. These features SHALL stay with their wearers throughout the replay.

#### Scenario: The camera pans across the home end and the away end
- **WHEN** the broadcast camera shows both ends of the stadium
- **THEN** the home end shows spectators in mostly neutral coats with a share in the home club's colors, and the away end's visiting block shows spectators in the away club's colors, with no bright club colors scattered through the neutral blocks between them

#### Scenario: Seats are seen from close range and then across the pitch
- **WHEN** the camera pans through a populated block and then zooms out
- **THEN** neighboring supporters differ in clothing, head treatment and posture, with shaded fabric visible at close range
- **AND** individual details merge into stable blocks at distance without repeating rows of identical figures or colors leaking across heads

### Requirement: Playback and event markers are drawn as simple vector icons
The transport controls (play, pause, altitude/lift arrows) and the match-timeline event markers (a goal ball, a missed-chance exclamation mark, a substitution double-arrow) SHALL each be rendered as small, antialiased flat-white icons on transparent backgrounds, distinct enough in silhouette from one another that they are not confused at icon size (e.g. the goal marker is not confused with the plain playhead disc).

#### Scenario: A goal is marked on the match timeline
- **WHEN** a goal event marker is placed on the timeline
- **THEN** it renders as a ball shape with panel detail cut out of it rather than a plain filled circle, so it is visually distinct from the timeline's playhead marker

### Requirement: Player materials remain distinct as the camera moves

Shirt and shorts fabric SHALL show seams, folds and a fine weave at close range. Ribbing SHALL distinguish socks and cuffs, and boots SHALL have a smoother finish than fabric. Surface detail SHALL follow the moving garment, preserve kit and goalkeeper contrast and leave printed names, numbers and plates legible.

#### Scenario: The substitution camera turns around a player
- **WHEN** the camera moves from the player's front to his back and he starts running
- **THEN** seams and knit detail stay attached to the cloth, trim stays within its borders and no pattern crosses the printed lettering or skin

#### Scenario: The camera pulls back to normal play
- **WHEN** the same players shrink to broadcast size and the shot pans
- **THEN** fine threads resolve to stable team colors without flicker, shimmering stripes or color bleeding from adjacent surfaces
