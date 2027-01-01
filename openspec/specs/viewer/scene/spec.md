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
The viewer SHALL show slow, irregular colour variation across the pitch without a uniform fill or visible repeating tiles. The most pronounced wear SHALL be visible at normal broadcast distance just in front of both goals. A broken stretch of flattened and thinning turf SHALL run laterally between the posts inside each goal area, with irregular scuffs where the goalkeeper stands, pushes off and lands. The two ends SHALL differ in detail.

The viewer SHALL show smaller scuffs around the penalty spots and centre spot, with lighter, scattered wear in the centre circle, through midfield and along the wide touchline channels. Wear SHALL taper into intact grass and stay off the surrounding apron. As upkeep declines, the area of thin cover and the amount of exposed soil SHALL increase continuously. The patches SHALL stay fixed to the pitch throughout a replay.

#### Scenario: Goalmouths appear more worn than the wings
- **WHEN** the pitch surface is rendered at any upkeep level
- **THEN** the ground directly in front of each goal, the penalty spots, and the centre spot show more wear than the quieter flanks of the pitch, and the amount of wear increases as upkeep declines

#### Scenario: The broadcast shows each goalkeeper's area
- **WHEN** the camera frames each end in turn with the goal and penalty spot in view
- **THEN** the strongest scuffs sit between the posts on the field side of the goal line, extend farther sideways than upfield and fade before the penalty spot
- **AND** patches of surviving grass interrupt the wear at different places at each end, without mirrored outlines, a filled oval or a uniformly bare six-yard box

#### Scenario: The same goalmouth at different grounds
- **WHEN** the same angle and field style are compared at high, intermediate and low upkeep
- **THEN** a well-kept goalmouth remains green with small visible flattened patches, an intermediate one shows thinning turf and dry roots, and a poorly kept one shows larger broken areas of exposed earth
- **AND** the goal line, goal-area markings and penalty mark stay legible and aligned at every level

#### Scenario: Play moves through midfield and out wide
- **WHEN** the view passes from a penalty mark across the centre circle and along a touchline
- **THEN** there are small disturbed patches around the restart marks and intermittent scuffs along busy routes, lighter than the wear in either goalmouth
- **AND** the wear leaves gaps of healthy grass, with no continuous ring, tramlines, or damage beyond the pitch

#### Scenario: The camera follows the ball over the touchline
- **WHEN** a low camera shows the playing surface and the surrounding apron together
- **THEN** both show the venue's grass blades and irregular patches of growth in fixed locations
- **AND** the raised blade detail, scuffs and exposed soil stay on the playing surface

#### Scenario: Revisiting a worn area
- **WHEN** the viewer pauses, seeks away and returns to a goalmouth, or reopens the same recording at a different rendering quality
- **THEN** the same major scuffs occupy the same locations relative to the posts and paint, independent of the goalkeeper's current position and the path taken through playback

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

The viewer SHALL start a net response only when the recorded ball is inside the goal and touches the net. The pocket SHALL follow the contact point and the depth of the recorded push. Only the struck goal SHALL move.

A driven shot SHALL send a wave from the pocket across the back, sides and roof. The connected net SHALL swing past its resting position and recoil with decreasing amplitude. A stronger strike SHALL produce a larger response. The sides and roof SHALL yield less than the slack back for comparable impacts.

The swing SHALL subside even while the ball remains against the cords. Static contact SHALL retain only the pocket needed to accommodate the ball. After release the net SHALL settle back to its hanging shape. An outside ball SHALL never initiate or renew motion.

#### Scenario: A ball settling in the net bulges the mesh around it
- **WHEN** the recorded ball comes to rest inside the back of the goal netting
- **THEN** the net surrounds the visible ball at its resting depth without cutting through it, and the surrounding motion dies away
- **AND** the pocket stays still until the ball moves away, after which the cords return to their resting positions

#### Scenario: A shot that misses leaves the net still
- **WHEN** the recorded ball crosses the goal line outside a post or above the bar
- **THEN** the net stays still even if the ball later curves behind the post or drops below crossbar height behind the goal

#### Scenario: A driven finish and a soft roll reach the back
- **WHEN** a hard shot and a slower ball reach the same part of the back net in separate plays
- **THEN** the net stays still between crossing the line and first contact, then yields first at the ball and later at more distant cords
- **AND** the harder impact sends a larger ripple through the surrounding net while the opposite goal remains still
- **AND** the ball keeps its recorded path and the net shows no sustained oscillation or repeated impacts from a stationary ball

#### Scenario: A driven shot sets the whole net moving
- **WHEN** a driven shot hits the middle of the back and the ball drops away
- **THEN** the motion reaches both sides and the roof after the initial impact
- **AND** the distant cords swing back through their resting positions and settle after progressively smaller swings

#### Scenario: A high or angled finish catches a corner
- **WHEN** a ball inside either goal presses against a side or the roof and reaches the adjoining panel
- **THEN** the touching portions bend in their respective outward directions and remain joined throughout impact and recovery
- **AND** the seam follows the captured ball even if the ball moves beyond the resting corner, while the attachments stay fixed and the ball remains visible inside the pocket

### Requirement: Goal nets hang from fixed attachments

Both goals SHALL have rectangular side panels. The rear suspension points SHALL sit 1.9 m behind the goal line at crossbar height (2.44 m). The net SHALL hang with slight slack. Its attachments to the posts, crossbar, ground line and two rear suspension points SHALL remain fixed. The seams between the back, sides and roof SHALL move with the net and stay joined throughout the swing. The goal mouth SHALL remain open.

#### Scenario: An empty goal seen from the side
- **WHEN** play is away from either goal and the camera passes the side of the goal
- **THEN** the roof edges run level from the crossbar to the rear corners, the roof sags gently between the edges and the back bows slightly between its attachments
- **AND** the net stays still, meets the ground and frame without gaps and never covers the entrance

### Requirement: Goal net motion follows the replay clock

The viewer SHALL show the same net shape at a given match time for the same available contiguous recording, independent of display frame rate, playback speed or how that time was reached. It SHALL discard motion from the previous passage on a discontinuity.

#### Scenario: Inspecting a shot in slow motion
- **WHEN** the viewer pauses during impact, moves the camera and resumes at another speed
- **THEN** the pocket and the swing of the entire net remain frozen while paused and resume in step with the ball
- **AND** at matching playhead times the shape agrees with uninterrupted playback

#### Scenario: Revisiting a goal
- **WHEN** playback seeks from a moving net to before the shot, then directly into the impact and its recovery with the same samples loaded
- **THEN** the net is at rest before the shot and matches normal playback on the first frame at each destination

#### Scenario: A clip ends or the ball is placed for a restart
- **WHEN** a clip gap, missing ball track or instantaneous placement separates the current picture from the preceding contact
- **THEN** neither goal inherits a pocket or ripple from the earlier passage
- **AND** the viewer shows only contact supported by the destination recording, with no wave inferred from travel across the gap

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

### Requirement: Mowing passes stay straight across the pitch

The center of each mowing transition SHALL follow a straight line parallel to the selected mowing direction. Adjacent passes SHALL maintain their assigned widths from one side of the pitch to the other. The transition MAY soften over individual tufts. Upkeep, rendering quality and camera movement SHALL preserve the layout.

#### Scenario: Looking down on the selected field
- **WHEN** any of the twenty home styles is viewed from above at high or low upkeep
- **THEN** transverse passes remain parallel to the goal lines and longitudinal passes remain parallel to the touchlines with the chosen number of bands
- **AND** the boundaries neither bow nor oscillate, plain styles remain unstriped and the pitch has no visible gaps

#### Scenario: Old or unrecognized field selection
- **WHEN** the field selection is absent, zero or unknown
- **THEN** the original default stripe count and orientation use the same straight transitions as the home styles
- **AND** the pitch perimeter, markings, goals, wear locations and alignment of players and ball remain unchanged
