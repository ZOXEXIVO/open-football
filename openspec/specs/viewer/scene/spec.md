# viewer/scene Specification

## Purpose
Captures the existing observable behaviour of the match replay viewer's stadium scene: the pitch surface, stands, crowd, goal netting, and sky, as built from a recorded match and a venue's fixture data.

## Requirements

### Requirement: Regulation pitch geometry
The viewer SHALL render a playing surface sized to a regulation pitch (105 x 68.125 metres) with markings (penalty areas, goal areas, centre circle, penalty spots, corner arcs) positioned to match the dimensions the match engine simulated on, so recorded player and ball positions line up with the drawn pitch and goal frame.

#### Scenario: Recorded positions land on the drawn pitch
- **WHEN** a recorded match position is converted from engine grid units to world space
- **THEN** the resulting point lies within a pitch 105 metres long and 68.125 metres wide, centred on the world origin, with the vertical axis left in metres unscaled

### Requirement: Graded playing surface condition
The viewer SHALL retain the existing twenty home field styles, including plain, transverse and longitudinal patterns. Venue upkeep SHALL continuously affect grass color, stripe contrast where present, localized wear, marking color and perimeter lighting within the selected style. Neither the style nor the condition SHALL move any marking or change the alignment of recorded positions.

#### Scenario: A well-kept ground shows a mown, tended pitch
- **WHEN** the venue's fixture indicates a well-supported, well-funded club
- **THEN** the rendered pitch shows a saturated green surface with visible mowing stripes where the style uses them, minimal goalmouth wear, and crisp white markings

#### Scenario: A modest ground shows a neglected pitch
- **WHEN** the venue's fixture indicates a small, poorly-supported club
- **THEN** the rendered pitch shows a paler, less saturated surface, faint or absent mowing stripes, more pronounced bare patches around goalmouths and the centre/penalty spots, and weathered, greyer markings

#### Scenario: An old or unknown field style is played
- **WHEN** a fixture omits the field style, supplies zero or supplies an unknown identifier
- **THEN** the viewer uses its original default mowing pattern with the upgraded surface treatment and venue upkeep

#### Scenario: Play the same recording on different home surfaces
- **WHEN** the selected field style changes between plain, transverse and longitudinal at the same upkeep
- **THEN** the approved pattern and stripe orientation are preserved for each identifier, and lines, goals, players and ball coincide across the three views

### Requirement: Worn and uneven turf detail
The viewer SHALL show localized wear on the pitch surface concentrated where play actually happens (the goalmouths, penalty spots, centre circle, wide touchline channels, and the middle of the pitch), and SHALL show slow, irregular colour variation across the turf rather than a uniform flat colour or a visibly repeating tile pattern.

#### Scenario: Goalmouths appear more worn than the wings
- **WHEN** the pitch surface is rendered at any upkeep level
- **THEN** the ground directly in front of each goal, the penalty spots, and the centre spot appear more discoloured/worn than the flanks of the pitch, and the amount of wear scales with how poorly kept the ground is

### Requirement: Stadium scaled to the fixture
The viewer SHALL build a stand (terracing) around the pitch whose height, footprint, and wraparound around the corners scale continuously with the hosting club's drawing power (its typical attendance and reputation), rather than from a small fixed set of stadium sizes.

#### Scenario: A big club's ground is taller and wraps further
- **WHEN** the venue belongs to a club with a large typical gate and high reputation
- **THEN** the stand is built with more rows of terracing, a taller crest, and wraps further around the corners of the pitch than a small club's ground

#### Scenario: A small or youth venue gets a minimal terrace
- **WHEN** the venue belongs to a very small or youth/academy side
- **THEN** the stand is built at the minimum row count the scene ever produces, rather than disappearing or growing arbitrarily thin

### Requirement: Stand occupancy reflects the specific fixture
When spectators are enabled, the viewer SHALL fill a share of usable seats based on the home club's typical attendance and the appeal of this fixture. The share SHALL stay above empty and below capacity. Aisles, landings, entrances and railings SHALL be excluded from spectator placement. For the same fixture, full and reduced desktop detail SHALL preserve the same occupants, seats, allegiance and clothing.

#### Scenario: A visit from a prestigious side fills more seats
- **WHEN** the visiting side has notably higher reputation than the home side
- **THEN** the rendered crowd occupies a larger share of the stand than it would for a visit from a lower-reputation side, up to a near-capacity but never completely full house

#### Scenario: An academy fixture is sparsely attended
- **WHEN** the venue is flagged as a youth venue
- **THEN** the rendered crowd is sparse regardless of the parent club's usual attendance figures

#### Scenario: Compare a busy end at two detail levels
- **WHEN** the same large fixture is replayed at full and reduced desktop detail
- **THEN** the same seats are occupied with the same supporter colors, clear access routes and no bodies floating above steps or intersecting rails

#### Scenario: Spectators are disabled
- **WHEN** the viewer uses the default handheld setting or the explicit crowd-off setting
- **THEN** the stands contain no figures, crowd gestures or floating accessories

### Requirement: Crowd seating is visually uneven, not uniform
The viewer SHALL distribute spectators unevenly across a stand: massed most densely in the area directly behind the goal ends, thinning toward the corners and along the touchline stands, and clumped in patches rather than spread as an even, evenly-spaced sprinkle across every seat.

#### Scenario: The area behind the goal reads as the densest part of the crowd
- **WHEN** a stand behind a goal is rendered
- **THEN** the section directly behind the goal is visibly denser with spectators than the far corners of the same stand

#### Scenario: End stands and side stands wear different colours
- **WHEN** the crowd is rendered in an end stand versus a touchline (side) stand
- **THEN** the end stand shows a noticeably higher proportion of spectators in the home or away club's colours than the touchline stand, which is mostly neutral coats

### Requirement: Goal netting deforms with the ball, only inside the goal
The viewer SHALL visually bulge the goal netting outward at the point the ball is pressing on it whenever the recorded ball position is inside the goal volume, continue a brief decaying wobble after the ball stops pushing, and leave the netting completely undisturbed for any ball position that is not inside the goal (including shots that miss wide or fly over the crossbar).

#### Scenario: A ball settling in the net bulges the mesh around it
- **WHEN** the recorded ball comes to rest inside the back of the goal netting
- **THEN** the netting mesh is displaced outward around that contact point by an amount consistent with how far the ball has pushed past the panel, and the displacement fades to flat after the ball stops moving

#### Scenario: A shot that misses wide leaves the net still
- **WHEN** the recorded ball crosses the goal-line plane outside the width of the goalposts, or passes above the crossbar
- **THEN** none of the goal netting panels show any deformation

### Requirement: Sky forms a seamless backdrop that follows the camera
The viewer SHALL render a continuous sky gradient surrounding the stadium that recentres on the camera as the camera moves, so the horizon never appears to slide relative to the camera and the stands never appear to run out into empty space at their back edges.

#### Scenario: Flying the camera down the touchline keeps the horizon steady
- **WHEN** the replay camera translates across the pitch during playback
- **THEN** the sky backdrop is repositioned to stay centred on the camera each frame, so the horizon remains at a constant apparent height rather than sliding past

### Requirement: Stadium lighting keeps the match readable

The viewer SHALL light players, ball, ground and stands consistently from all replay cameras. Directional shading SHALL reveal facial contours and fabric folds, with softer shadows at ground contact and beneath seating, rails and overhangs. Distant stands SHALL recede in contrast while both teams, the ball and pitch lines remain distinct in direct light and shade.

#### Scenario: An aerial ball crosses the penalty area
- **WHEN** a player runs across a painted line under a rising and falling ball
- **THEN** grounded boots and the ball at rest appear in contact with the grass, the airborne ball separates from its ground shadow, and the ball remains trackable over both grass and paint

#### Scenario: The camera turns from the lineup toward the far end
- **WHEN** a close-up rotates from the lit side of a player to the shaded side and pulls back
- **THEN** both sides show facial features, white shirts retain folds, dark kits remain distinct and the distant crowd does not obscure the far touchline

### Requirement: Venue architecture divides stands into usable seating blocks

Each stand SHALL have distinguishable seat backs, concrete steps, access aisles and railings with visible depth and contact shading. Seating colors SHALL reflect the home ground. Large tiered stands SHALL also have recessed entrances, separated tiers and a structural fascia. Architecture SHALL scale with the venue, leave the pitch unobstructed from supported camera positions and remain visible when spectators are disabled.

#### Scenario: A large ground fills the background
- **WHEN** the broadcast camera pans along a tiered stand and a closer shot looks back from behind a goal
- **THEN** the same blocks, aisles, entrances, rails and tier edges align across both shots, with recessed openings and clear paths through the crowd
- **AND** the near stand, including its new features, never blocks the view of play

#### Scenario: A small or empty ground
- **WHEN** the replay opens at a minimal terrace or with spectators disabled
- **THEN** structural detail, seat spacing and shadows remain visible, the minimal terrace has no artificial upper tier and empty seats have no painted-in supporters

### Requirement: Supporters react to the recorded score

When the crowd is enabled, the viewer SHALL show seated, leaning and standing groups with varied gestures and orientation. A recorded goal SHALL briefly raise arms or scarves among groups supporting the credited team, with differences in timing within that end. The reaction SHALL follow the replay clock and keep supporters at their assigned seats.

#### Scenario: An own goal credits the away team
- **WHEN** the recording awards the visitors a goal scored by a home player
- **THEN** groups in the visiting block celebrate in staggered motion and settle by the end of the team reaction, while the home end does not celebrate

#### Scenario: Pause and seek through a celebration
- **WHEN** playback pauses, buffers or seeks into and out of a goal reaction
- **THEN** gestures freeze with the paused picture, resume at replay speed and show the same state at the same recorded time whether reached by playing or seeking
- **AND** no gesture persists before the goal or after its reaction window
