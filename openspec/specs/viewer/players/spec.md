# viewer/players Specification

## Purpose
Captures the existing observable behavior of the match replay viewer's players module: how the twenty-two footballers and the ball are drawn, dressed, animated and reacted to a recorded match, purely from positions and match events streamed to the viewer.

## Requirements

### Requirement: Player motion is derived from recorded positions, not simulated
A player's on-screen running, turning, pace and posture SHALL be computed each frame from the recorded position track sampled at the current playhead time. For keepers the viewer SHALL use the recorded facing, action and contact information where available. Posing SHALL preserve the recorded root path, timing, free ball path and outcome. The viewer SHALL NOT run an independent simulation or move a ball into reach to manufacture a save.

During replay, motion SHALL advance on the playhead clock so a replay that is paused, waiting for data or finished is a still picture. During the pre-match line-up, motion SHALL advance in real time while the line-up holds the playhead.

After any discontinuity, a player SHALL be drawn in the stride that the recording implies at the new time. He SHALL NOT ease in from the state he was in before the jump.

#### Scenario: A player accelerates out of a stationary start
- **WHEN** the position track shows a player covering increasing ground between consecutive sampled frames
- **THEN** the viewer eases the player's drawn speed and heading toward the values implied by that ground covered, rather than snapping instantly to them

#### Scenario: A gap in the recording is crossed
- **WHEN** the distance between two consecutive samples for a player exceeds the teleport threshold
- **THEN** the viewer treats the frame as a discontinuity (a restart or seek) instead of drawing the player sliding across the gap at an extreme speed

#### Scenario: A paused replay is a still picture
- **WHEN** playback is paused, is waiting for recording data, or has stopped at full time
- **THEN** every player holds exactly the pose he had on the last frame the playhead moved, breathing, gestures and settling included
- **AND** when play resumes, he resumes from that pose

#### Scenario: The line-up stays alive while the playhead is held
- **WHEN** the pre-match line-up has the picture and the playhead is held at its start
- **THEN** the players standing in the line keep breathing and shifting their weight at real-time pace

#### Scenario: A cut lands in stride
- **WHEN** the playhead jumps, whether by a scrub, by a cut to the next recorded clip, or at the end of the line-up
- **THEN** on the first frame after the jump, each player's pace, heading and lean match what the recording implies around the new time, as closely as if the replay had played through to that time

#### Scenario: He takes over in goal
- **WHEN** a substitute or outfielder becomes the active keeper during play
- **THEN** the viewer follows his own recorded keeper motion from the handover and any previous keeper loses that role

### Requirement: Goalkeeper animation reflects saves, dives and the ball
The goalkeeper SHALL load through the last supported step, push off, extend toward the recorded interception, absorb the landing and recover into the next action. His hips, trunk, head, legs and gloves SHALL move in sequence, with the recorded takeoff, contact and landing as fixed points. Contact or a change in the ball's flight SHALL NOT turn the airborne body toward the outgoing ball.

The keeper's head SHALL track the incoming ball relative to his turning shoulders, then follow the gloves through contact and a gather. The neck turn SHALL be bounded by elapsed match time. A deflection may briefly leave his sight. A seek, placement or return to view SHALL discard the previous head turn.

#### Scenario: The shoulders turn during a save
- **WHEN** the low tip, diving catch and standing parry are played to either side at 60 fps
- **THEN** the neck turns less than 9 degrees per frame from 200 ms before contact to 150 ms after it
- **AND** during the last 100 ms through contact the head faces within 42 degrees of the ball

#### Scenario: The recorded track shows the keeper leaving the ground
- **WHEN** the keeper's recorded height rises above the airborne threshold following a normal (non-teleported, non-hop) run-up
- **THEN** the viewer loads the legs in the lead-up, drives the flight pose along the committed direction, and blends out of the jump pose once the recorded height returns to the ground

#### Scenario: A shot is saved and held
- **WHEN** a catch is recorded or a legacy track shows a gathered ball settling and staying in his gloves across frames
- **THEN** the gloves close around it and the elbows and shoulders give briefly after contact as he draws it in
- **AND** he protects it through landing and recovery until release

#### Scenario: A recorded two-handed catch absorbs the shot
- **WHEN** the ball reaches both gloves and the keeper secures it
- **THEN** the hands yield immediately and slow as they draw the ball into the chest
- **AND** the fingers close over the first 95 ms of a catch, while a scoop already supports the ball with closed hands at the start of the hold

#### Scenario: The recorded ball returns to the keeper's centre while he is on his side
- **WHEN** the keeper catches a shot in flight and retains possession as he lands, kneels and stands
- **THEN** the ball is at its recorded position at contact and thereafter travels between the gloves toward the keeper's chest
- **AND** both supporting glove surfaces stay within 5 cm of the ball surface throughout the two-handed hold
- **AND** the ball stays outside his face and torso, never sinks below the turf and does not jump forward when he stands

#### Scenario: A jump to claim a cross
- **WHEN** the keeper jumps for a high delivery
- **THEN** the supporting leg extends, the free knee drives up, the trunk stays upright and the hands reach above the head as the ball arrives
- **AND** his feet come down under him and the knees and hips yield on landing, including after a missed claim
- **AND** when he secures the cross, the elbows bend continuously as the hands lower the ball in front of his face

#### Scenario: Diving left or right
- **WHEN** he pushes across goal for a shot
- **THEN** the push leads the hips off the ground, the torso turns over the leading side, the nearer arm reaches first and the trailing leg follows
- **AND** he takes the landing on his side, folds the limbs to absorb it and uses a knee and available support to rise without spinning or translating a rigid prone body

#### Scenario: Saving at ground level
- **WHEN** the keeper smothers at a player's feet
- **THEN** his hips lower, his hands lead toward the grass and his body closes behind them, without the overhead reach or vertical spring of a high claim
- **AND** the knees fold as he goes down and both gloves gather the ball above the turf before he rises

#### Scenario: He scoops up a rolling ball
- **WHEN** he slows to gather a ball he may handle without going to ground
- **THEN** he shortens his last steps, bends the knees and hips, brings both palms down behind the ball and draws it in as he straightens
- **AND** he does not stand upright reaching through his legs or lift the ball before the recorded gather

#### Scenario: The ball bounces into a standing scoop
- **WHEN** the keeper gathers a bouncing ball with both hands and straightens
- **THEN** the ball stays in front of his torso and clear of his face as his elbows fold
- **AND** both gloves remain within 5 cm of the ball surface throughout the gather

#### Scenario: He sets and stays on his feet
- **WHEN** he makes a readiness hop or saves a reachable shot standing
- **THEN** the hop stays compact, the standing save uses a supported reach and neither produces a full dive or a fall

#### Scenario: A close shot requires a standing lunge
- **WHEN** the keeper has little time to meet a shot to either side from a set position
- **THEN** he prepares his hands before contact, loads the knee on the reaching side and braces with the other leg
- **AND** the lower the shot, the further he lowers his hips while keeping a supporting foot on the turf

### Requirement: Goals trigger a shared, time-limited team reaction
The viewer SHALL use the latest goal at or before the playhead and the side credited with it to time both teams' reactions. The scoring side's celebration SHALL hold for a fixed interval and then fade. A conceding outfielder who pauses SHALL show disappointment briefly while standing upright and release the gesture as he turns to walk. A save, landing, recovery or ball carry SHALL take priority over the reaction.

#### Scenario: The playhead moves just past a goal's recorded time
- **WHEN** the current match clock is at or just after a goal event's time and no goal follows it
- **THEN** the side credited with the goal begins celebrating, including for an own goal
- **AND** conceding players finish their last movement before reacting individually

#### Scenario: The playhead is far from any goal
- **WHEN** the current match clock has no goal in the fixture's list at or before it, or the reaction window for the most recent goal has fully faded
- **THEN** no player on the pitch is drawn with any elation or despair from this system

#### Scenario: Outfielders pause after conceding
- **WHEN** conceding outfielders come to rest during the celebration
- **THEN** their reactions vary between hands on head, hands on hips, a head shake and a lowered chin
- **AND** the gestures end even if players remain stationary and the scoring side is still celebrating

#### Scenario: A defender starts walking back
- **WHEN** a defender leaves his standing position after conceding
- **THEN** his torso stays upright with the natural lean of his stride and his arms swing freely
- **AND** he neither holds a standing reaction nor walks with his hands on his knees

#### Scenario: A save attempt or ball retrieval overlaps the reaction
- **WHEN** the goalkeeper is landing or getting up, or a player picks up and carries the ball
- **THEN** the reaction preserves the support needed to rise and the hand positions needed to hold the ball

### Requirement: Squad members are visually individualized
Each player's build, stride length, running cadence, arm carriage, stance at rest, and reaction style SHALL be derived deterministically from that player's own identifier, so that a squad does not read as one animation repeated twenty-two times, while consecutive player ids do not produce visibly correlated appearances.

#### Scenario: Two players of the same height run at the same pace
- **WHEN** two on-pitch players share a height band but have different ids
- **THEN** their stride length, bounce, elbow bend and running stance differ, rather than both playing an identical run cycle

#### Scenario: Skin, hair and eye coloring is requested for a player
- **WHEN** the viewer builds a player's appearance
- **THEN** skin, hair and eye tones come from the values supplied for that player (reflecting nationality) rather than being derived from the player's numeric id, while non-meaningful traits (build, stride, stance, boot color) are derived from the id

### Requirement: Kit colors are chosen for readability, not copied verbatim
Each side's shirt, shorts, socks, trim and printed numbers/names SHALL be derived from the club's registered colors with contrast rules applied, and goalkeepers SHALL always wear one of two fixed keeper colors distinct from both outfield kits, so that all four kits stay visually distinguishable from each other and from the pitch.

#### Scenario: A club's registered colors are too close together
- **WHEN** a club's background and foreground colors do not separate enough to read as two colors
- **THEN** the shorts fall back to a fixed light or dark neutral chosen by the shirt's own brightness, instead of repeating the near-identical foreground color

#### Scenario: Both goalkeepers are in frame together
- **WHEN** the home and away goalkeepers are both visible at once
- **THEN** they wear two different fixed shades of the same keeper color family, distinguishable from each other and from the grass

### Requirement: A player's face is a real photograph when one is available, never a hybrid
Every player SHALL have a complete generated face, skin and hair from first display. After dressing the player the viewer SHALL try his supplied photograph first, then his supplied drawn portrait if the photograph is absent, unusable, blocked or times out. The first usable picture SHALL replace the frontal features as one coherent image, with matching hair and skin treatment on that player alone. No failed or pending request SHALL leave a blank face or partial repaint.

#### Scenario: A player's photograph fetch fails or is blocked
- **WHEN** the photograph URL 404s, is cross-origin blocked, or the request never resolves
- **THEN** the viewer falls back to the drawn portrait URL if one was supplied, and if that also fails the player keeps the face, skin tone and hair the viewer originally drew for him

#### Scenario: A photograph arrives successfully
- **WHEN** a player's photograph is fetched, decoded and its background keyed out
- **THEN** the viewer repaints that player's face sheet with the photograph, retones his skin and shared-limb materials to the nearest shared tone sampled from the picture, and hides the drawn hair cap so his own photographed hair shows

#### Scenario: Pictures are unavailable or slow
- **WHEN** a starter or substitute has no picture URLs, both sources fail or an image is still pending
- **THEN** he has visible eyes, brows, nose, mouth and a continuous skin and hair treatment on his own shaped head from the first frame he is shown
- **AND** playback and the opening reveal proceed without waiting for a portrait

#### Scenario: A late response arrives after fallback
- **WHEN** an expired photo request completes after the drawn portrait has been accepted
- **THEN** the accepted face remains stable and no other player sharing the kit or skin tone changes

### Requirement: Portrait fetching is rate-limited to protect frame time and network priority
The viewer SHALL space out portrait requests and fold at most one decoded picture into the scene per frame, rather than issuing or applying a whole squad's worth of picture fetches at once.

#### Scenario: A full squad is dressed for kickoff in quick succession
- **WHEN** many players are sent for pictures within the same few frames
- **THEN** requests go out one at a time with a minimum real-time spacing between them, and decoded pictures already waiting are applied to the scene no faster than one per rendered frame

### Requirement: Garment surfaces deform continuously with the underlying body rig
Shirts and shorts SHALL be built as a single continuous surface that follows the chest, pelvis and limb joints of the pose beneath them, rather than as separate rigid pieces, so that sleeves and cuffs do not visibly separate from the arms and legs they cover as a player moves.

#### Scenario: A player raises an arm during play
- **WHEN** the shoulder joint rotates through its running or reaching pose
- **THEN** the sleeve and cuff mesh deforms with the arm's skin weights so the cloth and the arm move together without a seam or gap opening at the join

### Requirement: Planted feet hold their place on the turf
A player on his feet SHALL keep each sole that has come down on the grass at the point where it landed, until his stride lifts it. The leg SHALL bend to keep reaching that point as the body moves over it.

If a foot could only be kept in place by stretching the leg past its reach, the foot SHALL come up off the grass toward that point, as at toe-off, rather than slide across it. A standing player whose held foot he has turned too far over, or drifted too far from, SHALL step it back under him.

The same rule SHALL hold at every pace and in every direction of movement, for outfielders and goalkeepers alike. Only a foot that is swinging at the ball is exempt.

#### Scenario: Running through a turn
- **WHEN** a running player changes direction
- **THEN** each planted sole stays where it landed until it lifts, the boot pivoting on it, and the turn is made across successive footfalls rather than by the feet sliding on the grass

#### Scenario: A standing player shifted slightly by the recording
- **WHEN** a standing player's recorded position moves a few centimetres back and forth
- **THEN** his soles stay where they are and his body sways over them

#### Scenario: A foot left behind is re-planted
- **WHEN** a standing player's recorded position drifts so far that one of his planted feet could only be held by over-reaching
- **THEN** he takes a step that brings that foot back under him

#### Scenario: Starting and stopping
- **WHEN** a player accelerates out of a standing start or pulls up from a run
- **THEN** no planted sole slides across the grass, and the change of pace is taken across his footfalls

#### Scenario: The kicking foot is free
- **WHEN** a player swings at the ball
- **THEN** the striking foot follows its swing, and only the standing foot is held to the grass

### Requirement: Outfielders keep the play in view at moderate pace
During live play, an outfielder's body SHALL face a direction between his direction of travel and the ball. The balance SHALL vary continuously with his pace and the angle between the two directions.
- At walking pace, he SHALL face the ball.
- As his pace rises, he SHALL turn toward where he runs.
- He SHALL make that turn at a lower pace when moving across the ball's line than when moving directly away from it.

There SHALL be no single pace at which his facing flips between the two.

His legs SHALL step in the direction he actually travels. He backpedals or shuffles sideways under a body that faces the play.

After conceding, a returning outfielder SHALL turn smoothly toward his next recorded step and face along his path even at a slow walk. Only continuous movement within the current clip SHALL guide this turn.

#### Scenario: A defender retreats at jogging pace
- **WHEN** an outfielder moves directly away from the ball at about 2.5 m/s during live play
- **THEN** his body faces the ball and his legs backpedal with a running cycle

#### Scenario: A player sprints away from the ball
- **WHEN** an outfielder moves away from the ball at sprinting pace
- **THEN** he faces where he runs

#### Scenario: A player shuffles across the play
- **WHEN** an outfielder moves across the ball's line at walking to jogging pace during live play
- **THEN** his body faces the ball, his legs side-step, and he turns to face where he runs as his pace rises

#### Scenario: Pace hovering around the old switching pace
- **WHEN** an outfielder's pace hovers around 1.1 m/s
- **THEN** his facing changes smoothly with pace and does not flip back and forth between the ball and his direction of travel

#### Scenario: Running at the ball
- **WHEN** an outfielder moves toward the ball
- **THEN** he faces where he runs at every pace

#### Scenario: A slow walk away from the net in an older recording
- **WHEN** a defender faces the net, pauses for 1.6 seconds after conceding and then walks away at 0.875 m/s
- **THEN** he begins turning during the pause and faces the direction of travel by the first step
- **AND** he walks forward along the recorded path at the recorded pace without turning back to watch the ball

#### Scenario: Seeking into the walk
- **WHEN** playback jumps into the middle of the return walk
- **THEN** the first frame shows the player facing along his recorded path in a walking pose without replaying the standing reaction

#### Scenario: A placement or cut follows the pause
- **WHEN** the next change of position is a restart placement or belongs to another clip
- **THEN** the player does not anticipate the jump by turning or stepping toward the new position

### Requirement: The stride stays readable at fast playback
The drawn leg cycle SHALL NOT advance by more than a quarter of a stride between two drawn frames. When playback speed, frame rate and a player's pace together would need more than that, his legs SHALL cycle at that limit, and his feet are allowed to fall behind the ground he covers.

#### Scenario: Fast-forward
- **WHEN** playback runs at 16× and a player sprints
- **THEN** his legs are seen swinging forward through each stride and never wheel backwards

#### Scenario: Ordinary speeds are untouched
- **WHEN** playback runs at 1× or 2× on a display drawing 60 frames a second
- **THEN** every player's stride is drawn exactly as it would be without this limit

### Requirement: Player detail follows on-screen size
Each footballer SHALL be drawn at a level of geometric detail chosen from how tall he appears on screen. The finest level SHALL be used only when the camera is close to him, and no player SHALL be drawn finer than his device class allows. A player whose on-screen size sits near the boundary between two levels SHALL NOT switch between them from one frame to the next.

Every level SHALL show the same kit, number, name and face.

#### Scenario: Broadcast view
- **WHEN** the camera shows the play from the gantry at its rest zoom
- **THEN** the players are drawn at the coarse level, wearing the same kit, numbers, names and faces as at the finer levels

#### Scenario: Flown close
- **WHEN** the camera is flown to arm's length of a player
- **THEN** he is drawn at the finest level his device allows

#### Scenario: Hovering near a boundary
- **WHEN** a player's on-screen height hovers around a switching size
- **THEN** he changes level at most once for each time he crosses the boundary, and not on every frame

#### Scenario: Handheld device
- **WHEN** the viewer runs on a handheld device
- **THEN** no player is drawn finer than the handheld level, however close the camera

### Requirement: Locomotion remains stable across recording sample boundaries

At ordinary playback speeds, a player's pace, travel direction, and body lean SHALL reflect sustained recorded movement rather than rounding changes at individual recording samples. Steady movement SHALL produce a steady stride, and displacement confined to the existing standing-motion tolerance SHALL NOT repeatedly start a running cycle or reverse the player's facing. The viewer SHALL preserve the recorded position and contact timeline while smoothing these animation cues.

#### Scenario: A steady jog crosses quantized samples
- **WHEN** a player follows a straight, constant-speed track containing the recorder's normal position quantization
- **THEN** his stride and lean remain steady across sample boundaries without repeated braking, acceleration, or alternating turns
- **AND** his root position continues to match the viewer's recorded-position interpolation at each playhead time

#### Scenario: A steady forward jog at two metres per second
- **WHEN** an outfielder jogs at 2 m/s for three seconds of recorded play after settling into stride
- **THEN** he covers six metres at a cadence of 2.6 to 2.95 steps per second after accounting for individual stride length
- **AND** changing playback speed changes the time taken to show those steps without moving their recorded endpoints

#### Scenario: A standing player jitters within the standing tolerance
- **WHEN** recorded positions move back and forth within the standing-motion tolerance without sustained travel
- **THEN** the player remains standing with planted feet and does not repeatedly start stepping or turn to face each displacement

#### Scenario: Nearby recording data is not loaded
- **WHEN** the current recorded position is available but neighboring samples used to infer motion are unavailable
- **THEN** the viewer uses the available contiguous movement evidence without predicting a path through missing data or delaying playback to obtain animation context
- **AND** additional context arriving during uninterrupted playback does not reset the stride or snap the body into a different pose

### Requirement: Changes of pace and direction carry through the supporting step

Starting, stopping, and changing travel direction SHALL coordinate the player's stride, supporting leg, pelvis, and trunk. A continuous movement transition SHALL preserve stride phase, ease body orientation and lean, and preserve valid foot contacts until toe-off. Forward running, backpedalling, and side-stepping SHALL blend through their shared direction of travel without switching the legs to an unrelated phase. The existing fast-playback stride limit SHALL continue to take precedence when full ground-speed matching is impossible.

#### Scenario: Standing to sprinting and back to rest
- **WHEN** a continuous recorded track accelerates a player from rest to a sprint and then brakes to a stop
- **THEN** his first steps grow into the run, his trunk responds to acceleration and braking, and his final step takes his weight into a supported stance
- **AND** neither transition resets the leg cycle or slides a planted sole to obtain the next pose

#### Scenario: A runner curves and reverses
- **WHEN** a player curves through a turn and reverses his travel direction while staying on his feet
- **THEN** his body orientation, hip opening, lean, and step direction change continuously without a one-frame flip
- **AND** the viewer preserves his recorded path while the feet release and replant as required by their reach

#### Scenario: A defender changes between a shuffle and a backpedal
- **WHEN** a defender or goalkeeper changes between sideways and backward movement while facing the play
- **THEN** the feet continue stepping in his actual travel direction through the transition
- **AND** the transition preserves the current step and does not snap the pelvis between separate directional poses

### Requirement: Ball actions join and leave locomotion continuously

Entering or leaving a strike, reception, goalkeeper save, or goalkeeper recovery SHALL blend from the player's current locomotion pose and return to a pose consistent with his current recorded movement. The striking or receiving foot SHALL be released when the action requires it, while a valid supporting-foot contact SHALL remain planted. Blending SHALL preserve recorded ball-contact and take-off times rather than shifting the event to make the pose easier to draw.

#### Scenario: A player passes while running
- **WHEN** a running player strikes a recorded pass
- **THEN** his hips and trunk turn into the strike from the current stride, the striking foot is free, and he returns to locomotion without a pose snap or stride restart
- **AND** the strike meets the ball at the recorded contact time

#### Scenario: A player receives and immediately moves away
- **WHEN** a reception is followed by continued running or another ball action
- **THEN** the receiving pose blends into the next supported step or action without freezing the legs or abruptly restoring a default run pose

#### Scenario: A goalkeeper recovers into movement
- **WHEN** the recording shows a goalkeeper landing and moving again
- **THEN** recovery gives way continuously to the required movement, without snapping upright or carrying a fully sprawled pose along the ground

### Requirement: Locomotion is consistent across normal playback cadences

For continuous recorded movement after two seconds of common warm-up, playback at 30, 60, or 120 rendered frames per second and at 0.25x, 0.5x, 1x, or 2x SHALL produce comparable locomotion at matching playhead times. On deterministic locomotion fixtures, speed SHALL differ by no more than 0.2 m/s, facing by no more than 5 degrees, and pelvis, trunk, hip, and knee rotations by no more than 10 degrees relative to the 60-fps, 1x reference. Comparisons SHALL exclude intervals where the existing per-frame stride limit activates; that limit SHALL retain its current fast-playback behavior.

All added motion state SHALL obey existing pause, buffering, full-time, line-up, and discontinuity behavior. A relocation SHALL NOT contribute acceleration, braking, or foot contact carried from its previous location.

#### Scenario: Different displays show the same turn
- **WHEN** the same warmed-up locomotion fixture is played at the specified frame rates and ordinary speeds and compared at common playhead times without stride limiting
- **THEN** speed, facing, and body rotations stay within the stated tolerances

#### Scenario: Playback pauses or waits for a chunk
- **WHEN** the replay stops advancing while a player is in a movement transition
- **THEN** his complete pose and all transition state remain frozen until playback advances again

#### Scenario: A seek or placement interrupts a transition
- **WHEN** playback seeks, jumps to a different recorded clip, or a player is instantaneously placed elsewhere
- **THEN** movement cues and foot contacts are reconstructed from the destination's contiguous recording, without a braking impulse, turn, or planted foot inherited from the previous location

#### Scenario: Playback runs at sixteen times normal speed
- **WHEN** 16x playback would advance a player's legs by more than a quarter stride per rendered frame
- **THEN** the stride remains limited to a quarter cycle per frame and does not wheel backward

### Requirement: Footballers have individual three-dimensional head shapes

The viewer SHALL give each footballer a stable head shape derived from his identity. The untextured head SHALL show a forehead and brow, recessed eye sockets, a projecting nose, cheekbones, a jaw angle, a distinct chin and a transition under the jaw into the neck. These features SHALL shape the surface itself. No detail level SHALL reduce the head to an oval with a face painted on it.

#### Scenario: Inspect the silhouette without the picture
- **WHEN** a head is viewed from the front, three quarters and the side with a neutral surface and hair hidden
- **THEN** its front outline narrows from the cheeks through the jaw to the chin
- **AND** its profile shows the nose ahead of the eye sockets, a break below the lower lip and a chin ahead of the throat

#### Scenario: Compare a starting eleven at the same scale
- **WHEN** the starting eleven of the review fixture are shown with the same lighting and normalized head height
- **THEN** at least four distinct head profiles can be distinguished by differences in jaw width, cheek contour and chin or brow projection independently of coloring, hair and overall size

#### Scenario: Follow one player through a change in detail
- **WHEN** a camera approaches and retreats across the available detail levels, including while a portrait arrives
- **THEN** the same brow, cheek, jaw and chin profile stays with that player, with aligned eyes, a continuous neck and no exposed scalp through fitted hair
- **AND** seeking back or replaying the lineup restores the same identity

### Requirement: Athletic proportions vary independently of overall size

The viewer SHALL vary the shoulder-to-waist taper and upper and lower limb fullness across player identities independently of overall height and girth. Proportions SHALL remain stable across dressing, substitution and camera changes, and SHALL preserve the existing movement, shirt printing and recorded contacts.

#### Scenario: Compare equal-height players
- **WHEN** two reference players with different builds are shown at the same height and normalized shoulder width
- **THEN** their torso taper and limb contours still differ, and both collars meet their necks and both pairs of sleeves meet their arms

#### Scenario: Inspect a sprint and a diving save
- **WHEN** a player turns and strikes or a goalkeeper reaches and lands
- **THEN** their clothing follows their joints without holes or detached lettering, and foot plants, glove contact and the recorded root path keep their existing timing and positions

### Requirement: Keeper footwork follows the actual approach

The keeper SHALL show the engine's turn and travel through weight transfer, foot placement, hip rotation and a head that tracks play within a natural neck turn. A running approach to collect the ball SHALL use forward strides with the chest facing into the approach. A controlled retreat SHALL keep the play in view. Speed changes and crossings of the ball past the body SHALL NOT cause a one-frame reversal.

#### Scenario: The ball passes behind one shoulder
- **WHEN** a retreating keeper turns to pursue a ball behind him
- **THEN** he pivots through a supported step and runs toward the interception with his chest and advancing feet facing into the run
- **AND** he does not continue a backward running cycle toward the ball or slide a planted foot to complete the turn

#### Scenario: Moving along the line and retreating
- **WHEN** he moves across the goal to close an angle and then gives ground while play remains in front
- **THEN** the leading foot opens the shuffle, the other foot recovers under him, and he can backpedal or cross-step while watching play

#### Scenario: A split step leads into a dive
- **WHEN** a keeper moving at pace hops, lands and pushes off for a recorded dive
- **THEN** his hands stay ready throughout the hop and plant without a running arm swing between them
- **AND** the recorded side determines the leading arm even before the keeper starts moving sideways

### Requirement: Keeper hands follow the football action

The keeper SHALL keep his arms relaxed at rest, ready in front of his body under threat and free to balance during movement. His shoulders, elbows, wrists and fingers SHALL work within their joint ranges. A ball action or support on the ground SHALL take priority over idle movement and goal reactions. The viewer SHALL NOT cycle the keeper through unsolicited pointing, waving, urging, hands on hips or exaggerated arm and head gestures.

#### Scenario: Long quiet passage followed by danger
- **WHEN** the keeper watches distant play for 30 seconds before a shot develops
- **THEN** he breathes, shifts his weight subtly and tracks the play, with no repeating hand signals
- **AND** he brings his hands forward as he sets without first completing an idle gesture

#### Scenario: Different ways of meeting the ball
- **WHEN** a recording identifies a catch, punch, parry or fingertip save and is sampled at its exact contact time
- **THEN** the contacting glove surface meets the ball within 5 cm, with two supporting gloves for a secured two-handed catch, a closed fist for a punch and an open hand for a parry or tip
- **AND** a ball knocked away gets one follow-through without a cradle or a hand following the rebound

#### Scenario: A miss, body block or back-pass
- **WHEN** a ball goes past the keeper untouched, strikes his body or is played legally at his feet
- **THEN** he may complete an attempted reach but there is no invented glove impact, catch or hand possession

#### Scenario: An older recording has an impossible reach
- **WHEN** an older recording lacks a contact point and the ball passes beyond the keeper's anatomical reach
- **THEN** he extends only as far as he can, respecting the original ball and player paths without stretching his limbs

#### Scenario: He distributes from his hands
- **WHEN** he throws the ball or drops it for a kick
- **THEN** the gloves support the ball until the recorded release, then separate into the appropriate follow-through without a second grab
- **AND** for a throw he shifts his weight, clears the ball past his chest and transfers it to one palm before the ball resumes its free path at release

#### Scenario: Conceding during a dive
- **WHEN** the ball enters the net while he is falling
- **THEN** the team reaction shows through restrained posture and gaze, preserving the landing, any supporting arm and the subsequent get-up

### Requirement: Keeper movement is reproducible in replay

At 30, 60 and 120 rendered frames per second and 0.25×, 0.5×, 1× and 2× playback, the keeper SHALL show the same action, side and outcome at matching playhead times. Each transition SHALL occur on the first frame at or after its recorded time. Between transitions the existing locomotion tolerances SHALL hold. The hand contact tolerance applies when sampled at the exact contact time.

#### Scenario: Replaying and seeking through a save
- **WHEN** the same save is played continuously, paused, buffered or sought into during flight and recovery
- **THEN** the pose freezes whenever the playhead stops, and the same phase, contact side and hold are restored at the destination without replaying the push or impact
- **AND** fast playback retains the stride limit and skips elapsed poses without delaying the ball action

#### Scenario: Boots leave the turf at takeoff
- **WHEN** the cross, punch, diving catch and low tip fixtures play at 60 fps from 100 ms before takeoff through the next ten frames
- **THEN** neither sole moves 25 cm or more between successive frames as the keeper releases the planted foot

#### Scenario: Arms pass through a high or low reach
- **WHEN** the high claim, punch, low pickup and running gather fixtures play at 60 fps from 150 ms before contact to 400 ms after it
- **THEN** each shoulder and elbow turns less than 45 degrees between successive frames

#### Scenario: Changing frame rate while the keeper reaches
- **WHEN** a diving catch, smother, standing parry or low tip is replayed at the specified rates
- **THEN** at matching times outside stride-limited frames, each shoulder, elbow and wrist is within 10 degrees of its rotation at 60 fps and 1× speed

### Requirement: Running hands and arms move with the whole stride

During forward walking and running without a ball action, each advancing thigh SHALL be accompanied by the opposite arm driving forward. The shoulders SHALL counter the pelvis, the elbow SHALL fold on the forward swing and open behind the body, and the forearm and hand SHALL rotate and settle through each reversal. The hands SHALL stay relaxed, clear of the shirt and thighs, and free of abrupt flips. The movement SHALL vary with pace, direction, effort and the player's established individual style.

#### Scenario: A player accelerates from walking through a jog to a sprint
- **WHEN** the same player increases speed on a straight run
- **THEN** the low, loose walking swing develops into a bent-elbow jog and a stronger forward drive with the opposite elbow moving behind the trunk
- **AND** each forward hand arcs slightly inward, the palm changes orientation as the forearm turns, and the wrist follows the reversal without snapping or crossing through the torso

#### Scenario: A runner cuts, brakes and comes to rest
- **WHEN** the runner plants to change direction and then slows to a stop
- **THEN** the outside arm opens for balance, the hips and knees take the load and the shoulders counter the turn
- **AND** the hands settle after the last supported step without a stride restart, sliding support foot or continued pumping at rest

#### Scenario: A defender changes direction while facing play
- **WHEN** a jog becomes a lateral shuffle and then a backpedal
- **THEN** the arms open to balance each lateral step and return to a compact swing as the player retreats
- **AND** the head stays oriented toward play within the existing facing limits

### Requirement: Football actions have distinct preparation and recovery

The player's supporting leg, trunk, gaze and arms SHALL show the effort and direction of the current ball action. A contact, landing or two-handed hold SHALL take priority over running and incidental gestures. The player SHALL return to the movement indicated by the replay without changing the recorded path or the timing or result of any touch.

#### Scenario: A free runner signals for a pass
- **WHEN** an unmarked outfielder runs into space in support of a teammate in possession
- **THEN** he can check his marker, look towards the ball and briefly raise the arm nearest the passer while the opposite arm keeps swinging
- **AND** he returns to his stride and tracks the incoming pass in time for the reception

#### Scenario: A player lines up a restart
- **WHEN** a stationary outfielder stands over a still ball and its departure is recorded in the same continuous clip
- **THEN** he turns into the line of the kick, loads the supporting leg and draws the striking foot back before the swing
- **AND** a rolling ball, a placement or a departure in another clip gives no such preparation

#### Scenario: A player takes a pass into a dribble
- **WHEN** a running player cushions an incoming ball and carries it away
- **THEN** the receiving leg yields, the free arm opens to balance the first touch and the player takes compact steps over the ball with the arms held wider than in an unobstructed run
- **AND** no extra touch is drawn between recorded contacts

#### Scenario: A defender closes down the ball carrier
- **WHEN** the recording shows an opponent pressing from either side while the ball remains under close control
- **THEN** the carrier shields with his body and touches with the foot away from the marker
- **AND** the marker can jockey without a tackle event, and both players ease out of the contest as they separate

#### Scenario: The defender puts a foot in
- **WHEN** a nearby defender has a recorded tackle attempt in the current clip
- **THEN** he loads the supporting leg, extends the other foot once at the attempt and recovers with the same foot even if the ball changes sides
- **AND** proximity or a prolonged tackling state alone produces no lunge or change of possession

#### Scenario: A short pass and a powerful shot
- **WHEN** the same player plays a low-power pass and a high-power strike with the same foot
- **THEN** the pass has a shorter backswing, less trunk rotation and a smaller counter-arm sweep than the shot
- **AND** for either foot the hips lead the shoulders, the supporting sole holds through contact and the follow-through rejoins the next step

#### Scenario: An aerial header and a throw-in
- **WHEN** a player heads a ball in the air or takes a two-handed throw-in
- **THEN** the header uses raised arms for balance, a trunk and head drive through contact and bent knees on landing
- **AND** the throw-in brings both hands behind and over the head together through release before lowering them into the next pose

### Requirement: A cushioned header follows the recorded turn of the ball

The viewer SHALL recognize a soft knock-down when a fast descending cross turns back at heading height and drops away slowly. It SHALL use consecutive 30 ms samples including the last full interval before the touch, since a sample spanning the impact can hide the incoming pace. Only an eligible player less than 0.75 m away across the grass at contact may be assigned this inferred header.

#### Scenario: A corner is headed down before a shot
- **WHEN** the recorded corner turns back at 2.4 m with the receiver in reach but no lift in the player's position track
- **THEN** at 30, 60 and 120 fps the viewer shows one jump with the forehead within 3 cm of the ball surface at contact
- **AND** the player lands before the following shot, which is played with the foot

#### Scenario: The viewer seeks to the knock-down
- **WHEN** the playhead jumps directly to the instant of the cushioned header and pauses
- **THEN** the forehead meets the ball on the first frame and the contact stays in place while paused

#### Scenario: The flight gives insufficient evidence for a header
- **WHEN** the cross only slows along its line, continues an uninterrupted drop, strikes the goal frame or lacks consecutive samples around the turn
- **THEN** the viewer infers no cushioned header
- **AND** even a matching turn produces no jump or strike if no player is within heading reach

### Requirement: Goalkeepers distinguish body blocks and loose-ball responses

The active keeper SHALL vary the pose according to the recorded action, side, height, contact result and possession. A body block SHALL keep the gloves clear of the impact. A deflection or spill SHALL have one distinct response and SHALL NOT imply a catch. A later action SHALL take over at its own recorded time. The existing takeoff, landing, reach limits and 5 cm glove contact tolerance SHALL continue to apply.

#### Scenario: A low body block and a chest-height body block
- **WHEN** a keeper on his feet blocks a shot below knee height or at chest height with his body
- **THEN** the low block drops the hips, bends the trailing knee inward behind the planted leg and spreads the hands, while the higher block braces the trunk and draws the elbows in
- **AND** neither block adds a dive, glove strike or hand possession

#### Scenario: A missed reach leads into a block and a gather
- **WHEN** a keeper misses with his hands, blocks the shot with his body and gathers the loose ball soon afterwards
- **THEN** his legs brace through the miss and reach full support at the block
- **AND** the brace eases out over at most 290 ms, ending by the next catch or scoop without awarding possession early

#### Scenario: A firm parry and a fingertip tip
- **WHEN** the keeper parries a shot or tips it at full stretch on either side
- **THEN** the parry shows an open palm and a short yielding elbow, while the tip keeps a longer arm, extended fingers and a brief wrist deflection
- **AND** the keeper completes the committed landing without turning toward the rebound or pulling the ball in

#### Scenario: A low deflection coincides with landing
- **WHEN** the keeper tips or palms a shot away as his lower arm reaches the grass
- **THEN** the supporting elbow yields and the free arm balances the reach according to the type of save
- **AND** the landing keeps both wrists and extended palms clear of the turf even when a palm is lower than its wrist
- **AND** the hips settle without a bounce or a running step, and the ball continues on its recorded path

#### Scenario: A spill with and without a second gather
- **WHEN** the ball spills from the keeper's reach
- **THEN** the hands separate, the keeper regains support and the gaze returns to the loose ball as recovery permits
- **AND** a later recorded scoop or catch brings the hands together again at that contact, while an escaping ball leaves the hands empty

#### Scenario: A miss or incomplete information
- **WHEN** a shot misses the keeper, the keeper loses possession or a replay lacks reliable action or contact evidence
- **THEN** the keeper completes only the movement supported by the available recording, with no fabricated block, recoil, second reach or possession
- **AND** earlier recordings remain playable using the existing movement and sustained-hold evidence

### Requirement: Added motion stays synchronized with replay

All new poses SHALL follow the replay clock and the existing line-up, pause, cut, fast playback and keeper handover rules. At matching times on the ordinary locomotion fixtures after two seconds of warm-up, local shoulder, elbow and wrist rotations SHALL each stay within 10 degrees of the 60 fps, 1× reference at 30, 60 and 120 fps and 0.25×, 0.5×, 1× and 2× speed outside stride-limited frames.

#### Scenario: Changing frame rate or speed
- **WHEN** the same run, turn and keeper sequence play at the specified rates
- **THEN** arm rotations during locomotion meet the tolerance, and the keeper shows the same action, side and outcome on the first frame at or after each recorded transition
- **AND** at 16× the arms follow the capped leg cycle and a skipped contact never triggers a delayed reaction

#### Scenario: A pause, cut or keeper change interrupts movement
- **WHEN** the viewer pauses, waits for data, reaches full time, seeks into a recovery, crosses a clip gap or shows a substitute taking over in goal
- **THEN** a stopped playhead holds the entire pose, and a discontinuity or role change uses only the destination player's available movement and action evidence
- **AND** no hand swing, impact, hold or recovery carries over from the previous location or keeper
