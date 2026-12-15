# web/face Specification

## Purpose
Capture the existing behavior of the procedural player face/avatar generation system: what player data drives it, what visual features it covers, how it guarantees consistency, and how it is served over HTTP.

## Requirements

### Requirement: Deterministic per-player appearance
The system SHALL derive a player's generated visual appearance entirely from the player's identifier and record data, such that the same player id and inputs always produce the identical rendered image.

#### Scenario: Repeated requests for the same player
- **WHEN** a portrait is generated twice for the same player id with the same age, ancestry distribution, build, aggression, and jersey color inputs
- **THEN** the two generated images are byte-for-byte identical

#### Scenario: Different players produce different appearances
- **WHEN** portraits are generated for different player ids
- **THEN** the sampled visual traits (hairstyle, eye shape, face shape, beard, skeletal proportions, etc.) vary independently between players rather than repeating a fixed set of templates

### Requirement: Appearance driven by player attributes
The system SHALL vary each player's generated appearance with simulation age, nationality-derived ancestry mix, weight relative to height and personality-derived expression. Changing age or build alone SHALL preserve the player's characteristic eye spacing, feature shapes, underlying bone structure, distinguishing marks and base coloring.

#### Scenario: Age affects presentation
- **WHEN** a player's age is supplied to the generator
- **THEN** players aged 23 and under retain a full hairline and are never bald, players under 20 have no beard or moustache, and greying and denser facial hair become possible with age

#### Scenario: A player ages through a career
- **WHEN** the same player is rendered at 17, 26, 31 and 38 with all other inputs fixed
- **THEN** the younger face has smoother skin and softer jaw definition, the adult face has more defined cheeks and jaw, and the veteran shows additional changes around the eyes and between the nose and mouth
- **AND** the age progression remains visible with the scalp and facial hair obscured
- **AND** fine lines follow the individual brow, lids and cheeks without giving every veteran the same pattern of creases

#### Scenario: A birthday changes grooming eligibility
- **WHEN** a player turns 20 or crosses another facial hair, hairline or greying threshold
- **THEN** eligible hair changes leave the same recognizable face, with no sudden change of pose, eye shape, nose, mouth or identifying marks

#### Scenario: Body build affects facial fullness
- **WHEN** the same player is rendered below, near and above the athletic reference weight for a fixed height
- **THEN** cheek hollows soften, the lower face fills out and the neck broadens across the sequence, with corresponding changes in shadow beneath the cheeks and chin
- **AND** the eyes and nose keep their positions and the entire head does not scale with weight

#### Scenario: Height or weight is missing or extreme
- **WHEN** a record has missing or implausible measurements or falls outside the supported build range
- **THEN** the generator uses its existing defaults for unusable fields and bounds the result so the jaw, chin and neck stay connected and facial features stay inside the face

#### Scenario: Personality affects expression
- **WHEN** a player has low temperament or high dirtiness or both
- **THEN** lowered, drawn brows, heavier lids and a tighter mouth give the player a harder expression than a calmer player with the same facial features

#### Scenario: Nationality affects ancestry-linked traits
- **WHEN** a player's nationality maps to a known ancestry distribution for that country
- **THEN** the generator samples the skin tone band, hair and eye color palettes, eye-shape family and facial-feature proportions consistently with that distribution

#### Scenario: No distribution is available
- **WHEN** the player's country has no known ancestry distribution
- **THEN** the generator uses the mixed default distribution for the same traits

### Requirement: Covers a defined set of visual features
The system SHALL render a complete head portrait composed of a consistent set of facial and body features for every player.

#### Scenario: Full feature set present
- **WHEN** a portrait is generated for any player
- **THEN** the output includes skin-toned head and neck shading, ears, eyes (including iris, pupil, lids, and catchlights), eyebrows, nose, mouth, scalp hair (or an appropriate bald/receding treatment), and, when applicable for the player's age and ancestry class, facial hair (beard and/or moustache)

#### Scenario: Facial hair presence follows age and ancestry
- **WHEN** a player is under 20 years old
- **THEN** no beard or moustache is drawn, and growth likelihood and style otherwise scale with age and the player's ancestry-linked growth density

### Requirement: Two renderable presentation frames
The system SHALL support generating the same underlying head in at least two distinct presentation frames: a full studio portrait with background, shoulders, and jersey, and a head-only cutout on a transparent background with no studio elements.

#### Scenario: Portrait frame includes studio elements
- **WHEN** the portrait frame is requested
- **THEN** the rendered image includes a background card, shoulders rendered in a club or fallback jersey color, and a vignette

#### Scenario: Cutout frame omits studio elements and preserves the head
- **WHEN** the cutout frame is requested for the same player and inputs as a portrait
- **THEN** the rendered image contains no background card, no shoulders/jersey, and no vignette, while the head itself (shape, tone, and features) is unchanged from the portrait rendering of the same player

### Requirement: Jersey color reflects club affiliation
The system SHALL color the shoulders/jersey shown in the portrait frame using the player's current club's colors when the player is affiliated with a club, and SHALL fall back to a deterministic per-player color when no club affiliation is known.

#### Scenario: Player with a club
- **WHEN** a player is found to be registered to a club with defined colors
- **THEN** the jersey drawn in the portrait uses that club's color

#### Scenario: Player without a club
- **WHEN** a player has no resolvable club affiliation (e.g. a free agent)
- **THEN** the jersey uses a color derived deterministically from the player's id rather than a random or unset color

### Requirement: Served as an HTTP image resource
The system SHALL expose the generated portrait as an image over an HTTP route keyed by player id, returned as an SVG image, and cacheable long-term.

#### Scenario: Requesting a known player's face image
- **WHEN** a client requests the face image route for an existing player id
- **THEN** the response is served with an SVG image content type and a long-lived, immutable cache-control header

#### Scenario: Requesting an unknown player
- **WHEN** a client requests the face image route for a player id that does not exist in the current simulation data
- **THEN** the system responds with a not-found result rather than a generated image

#### Scenario: Requesting the cutout variant
- **WHEN** a client requests the face image route with a cutout query flag set
- **THEN** the head-only cutout frame is returned instead of the default full portrait frame

### Requirement: Portraits show natural proportions and facial depth at display size
The generated SVG SHALL show individually proportioned features under a consistent light, with detail visible across the supported skin tones and builds. At profile size the revised portraits SHALL show a clear improvement over matched v16 portraits in eye proportions, nose and mouth definition, and the transition from cheeks through jaw to neck.

#### Scenario: Compare the same player at profile size and in detail
- **WHEN** matched portraits are viewed in the 95 × 110 profile frame and at 200 × 250
- **THEN** the lids frame and partly cover the irises, the gaze aligns, and the whites and catchlights sit within the eye openings
- **AND** the bridge, tip and wings of the nose give the nostrils a visible surrounding form
- **AND** the lips have distinct planes and corners, with a visible transition from lower lip to chin and from jaw to neck
- **AND** hair and beard edges follow the head and mouth without a floating edge, solid outline or gap

#### Scenario: View a row of small avatars
- **WHEN** the same faces appear at 44 pixels wide
- **THEN** their silhouettes, gaze and expressions remain distinct and fine detail does not turn into dark bands, speckle or bright dots that obscure the features

#### Scenario: Project the cutout onto the replay head
- **WHEN** the transparent variant of a reviewed portrait is displayed in the existing match viewer
- **THEN** the same face fits the viewer's eye, nose and chin positions without stretching, a second hairline or an opaque background

### Requirement: Revised faces reach existing fallback consumers
The system SHALL serve self-contained vector portraits and cutouts through the existing face route. A revision of the artwork SHALL change the cache version used by both frames while preserving the existing preference for usable photographs.

#### Scenario: A browser already holds v16
- **WHEN** a page requests a generated portrait or the replay requests a drawn cutout after the upgrade
- **THEN** each uses the new version on `/api/players/{player_id}/face.svg`, the replay retains `cutout=1`, and the cached v16 entry cannot satisfy either new URL
- **AND** unversioned and legacy version requests for a known player still return SVG on a cache miss

#### Scenario: A photograph loads or fails
- **WHEN** a player with a photograph source is displayed
- **THEN** a usable photograph keeps priority and an unavailable photograph falls back to the revised drawing without any extra remote assets required by the SVG

### Requirement: Bounded SVG generation and browser rendering time
For the same fixed set of player inputs on the same machine, median uncached SVG generation time per face and median browser decode and rasterization time per face SHALL each be at most 115% of the corresponding v16 baseline. The limits SHALL apply independently to the portrait and cutout, with browser comparisons at matching display sizes and settings.

#### Scenario: Measure SVG generation
- **WHEN** the original v16 and revised generators produce the same batches of portraits and cutouts in equivalent optimized builds without response caching
- **THEN** each frame's median batch time per face is at most 1.15 times its v16 value

#### Scenario: Measure the browser cost of actual pixels
- **WHEN** the same browser renders previously uncached SVGs from both versions through completed rasterization at avatar and profile size for portraits and 200 × 250 for cutouts, excluding network and server time
- **THEN** each size and frame meets its own 1.15 times limit
- **AND** a faster generation time cannot offset a browser overrun or vice versa
