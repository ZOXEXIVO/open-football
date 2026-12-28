# viewer/broadcast Specification

## Purpose
Captures the existing observable behavior of the match replay viewer's camera and presentation system: how the picture is framed, moved, and handed between the automatic broadcast shot and viewer-driven controls.

## Requirements

### Requirement: Broadcast follow camera
The default TV camera SHALL show play from the side of the pitch. It SHALL pan, tilt and slide along the stand while keeping its height, distance from the touchline and field of view fixed during ordinary play. An active camera selection or special sequence retains its own framing.

#### Scenario: Default TV view
- **WHEN** the camera follows the ball at the default zoom during ordinary play
- **THEN** the camera stays 18 m above the pitch and 48 m back from the same touchline with a vertical field of view of 0.265 radians
- **AND** it slides along the stand by 80% of the distance its focus moves along the pitch, up to 36.75 m either side of halfway

#### Scenario: Play switches wings
- **WHEN** the ball travels from one touchline to the other
- **THEN** the camera follows the ball's position across the grass without anticipating the pass, changing zoom or following the ball's height
- **AND** a seek places the camera at the destination immediately, with the same side view and lens

#### Scenario: The ball stops
- **WHEN** the camera finishes following a ball that stays still
- **THEN** its position and aim settle to a stable picture even if frame intervals vary

#### Scenario: Ball leaves the pitch
- **WHEN** the ball goes out of play
- **THEN** the camera eases its aim back toward the center of the pitch rather than continuing to chase the ball's last position

### Requirement: Manual camera controls
The viewer SHALL let a viewer orbit the camera around the pitch, zoom the lens, and fly a free camera by hand, and SHALL provide a way to restore the default shot.

#### Scenario: Dragging to orbit
- **WHEN** the viewer holds the right or middle mouse button (or performs the equivalent one-finger touch drag) and drags
- **THEN** the camera orbits around the center of the pitch at a fixed distance, changing bearing and elevation within bounded limits, while it is not in a special moment or free-flight

#### Scenario: Scrolling to zoom
- **WHEN** the viewer scrolls the mouse wheel or performs a pinch gesture
- **THEN** the camera's field of view narrows or widens smoothly within a bounded range, applied on top of whatever shot currently owns the camera

#### Scenario: Flying free
- **WHEN** the viewer presses a movement key (WASD/arrows, Q/E) or uses the on-screen flight stick
- **THEN** the camera detaches from the automatic broadcast rig and moves freely in the pressed direction, continuing from its current on-screen position rather than jumping

#### Scenario: Resetting the view
- **WHEN** the viewer activates the reset control
- **THEN** the camera returns to its default position, default zoom, ball-following behavior, and any followed player or free flight is released

### Requirement: Following an individual player
The viewer SHALL offer an external follow shot for one player at a time. A left-click or tap selects the player for this shot and the viewer SHALL visually mark that player until released.

#### Scenario: Clicking a player
- **WHEN** the viewer left-clicks or taps a player's on-screen figure
- **THEN** the camera smoothly tightens and re-centers onto that player over roughly half a second, and a glowing blue ring marker appears on the ground beneath him

#### Scenario: Releasing the followed player
- **WHEN** the viewer left-clicks or taps empty grass, presses Escape, or otherwise takes back manual control of the camera
- **THEN** the camera smoothly widens back out to following the ball over the same rough half-second, and the ring marker disappears

#### Scenario: Followed player leaves the pitch
- **WHEN** the followed player is substituted off, sent off, or otherwise no longer present
- **THEN** the camera automatically releases the lock and resumes following the ball

### Requirement: Right-clicking a player selects a first-person view
The viewer SHALL enter first person on a completed right-click on a visible player of either team, including a goalkeeper. It SHALL use the same on-screen hit areas and overlap rules as external follow. The worker and in-page viewers SHALL give the same result and suppress the canvas context menu.

#### Scenario: Pick a moving player
- **WHEN** the viewer presses the right button over a player and releases it with only small pointer jitter as play moves on
- **THEN** the camera switches on release to the player under the initial press if that player is still present
- **AND** the press alone causes no camera change

#### Scenario: Change perspective or player
- **WHEN** the viewer right-clicks the player already marked in blue, or right-clicks another visible player from any camera
- **THEN** the selected player's eyes become the viewpoint, replacing any previous follow, first-person view or free flight
- **AND** the previous subject has no lingering blue ring or effect on the lens

#### Scenario: Drag across a player
- **WHEN** a right-button drag starts or ends over a player, even if the pointer returns to its starting point before the next frame
- **THEN** the drag operates the existing orbit or free-camera aiming control and never selects a player on release
- **AND** middle-button dragging remains available for the same manual controls

#### Scenario: Miss or cancel a click
- **WHEN** the viewer right-clicks empty grass or a playback or flight control, or a pending click is canceled by leaving the canvas, losing focus or losing the pointer
- **THEN** the gesture leaves the current camera selection and playback controls unchanged
- **AND** a later release cannot complete the canceled click

### Requirement: First-person framing follows the player's eyes
The viewer SHALL place the camera at the selected player's animated eye level, look in the direction the player's head faces, and keep the horizon level. The player's own figure, name, state label and focus ring SHALL stay out of this view. From the first frame in first person, the viewer SHALL hide floating surname labels for every player on both teams. Shirt lettering, names in match panels and optional debug state labels for other players SHALL retain their usual visibility. The camera SHALL preserve the replay's player and ball motion, timing and outcome.

#### Scenario: A defender backpedals and turns
- **WHEN** a defender retreats facing the play and then looks to one side
- **THEN** the camera travels backward with the defender and turns with the defender's gaze
- **AND** the ball can pass out of view when the player looks away

#### Scenario: A keeper dives and recovers
- **WHEN** the selected keeper crouches, dives, lands and stands up
- **THEN** the viewpoint follows the change in eye height, stays above the grass and keeps the horizon upright throughout
- **AND** the keeper's own geometry never blocks the picture

#### Scenario: Watch a nearby challenge
- **WHEN** another player and the ball are in front of the selected player
- **THEN** both appear from the player's perspective with the usual lighting and shadows
- **AND** the viewer can still pick that other player and operate the playback controls

#### Scenario: Enter player POV with both teams in view
- **WHEN** the viewer enters first person with a teammate and an opponent in sight
- **THEN** neither player has a floating surname, even on the first frame
- **AND** their printed shirt names and numbers remain visible where the shirts are in view

#### Scenario: Switch directly between players
- **WHEN** the viewer right-clicks another player while already in first person
- **THEN** the previous player can be seen and selected again when in view
- **AND** no floating surname appears for any player during or after the switch

#### Scenario: Show debug states in first person
- **WHEN** debug state labels are enabled and a visible teammate or opponent has a recorded state
- **THEN** the state still appears without a floating surname

#### Scenario: Pause, zoom and resume
- **WHEN** the viewer enters first person while paused or pauses, waits for data or reaches full time in first person
- **THEN** the viewpoint holds still with the player until the replay advances or the viewer changes the camera
- **AND** wheel or pinch zoom adjusts the field of view within limits while keeping the same eye position and direction
- **AND** floating surnames stay hidden without requiring playback to advance

#### Scenario: Seek or cross a clip boundary
- **WHEN** playback jumps to another time where the selected player is present
- **THEN** the first picture at the destination uses that player's pose at the new time without sweeping across the gap or showing floating surnames
- **AND** the existing transition for a jump between clips still plays

#### Scenario: An automatic shot would take the camera
- **WHEN** the viewer selects a player during the line-up or a celebration or substitution occurs while the selected player remains in play
- **THEN** the opening line-up yields on selection and automatic shots leave the selected player's view in control

### Requirement: Leaving a first-person view
The viewer SHALL release first person when the viewer chooses another camera or the selected player is no longer present. Every released player still in play SHALL immediately return to normal drawing and selection eligibility. The first frame outside first person SHALL restore the destination camera's usual labels for all eligible players, even while paused.

#### Scenario: Return to the broadcast
- **WHEN** the viewer presses Escape, left-clicks or taps empty grass, or activates camera reset in first person
- **THEN** the camera returns to the broadcast with no player selected
- **AND** the usual floating surnames return immediately, even if playback is paused
- **AND** reset also restores the default orbit and zoom

#### Scenario: Resume external follow
- **WHEN** the viewer left-clicks or taps another visible player while in first person
- **THEN** the external camera follows the newly selected player with the blue ring and the usual floating surnames

#### Scenario: Take manual control
- **WHEN** the viewer starts an orbit drag or uses a flight control while in first person
- **THEN** the camera releases the player and orbits the pitch or starts free flight from the current viewpoint, respectively

#### Scenario: The selected player goes off
- **WHEN** a substitution, dismissal or playback jump leaves the selected player absent
- **THEN** the camera returns to automatic broadcast coverage without inheriting a replacement player's viewpoint or retaining the old selection
- **AND** the usual surname labels return for eligible players still on the pitch

### Requirement: Substitution camera sequence
The viewer SHALL show a dedicated close-up camera sequence for a substitution: the incoming player(s)' faces, then a swing to view their names on their backs, then their run onto the pitch, before returning to the broadcast shot.

#### Scenario: Single substitution
- **WHEN** a substitution begins with one incoming player standing at the touchline
- **THEN** the camera moves close to that player's face, swings around behind him to show the name on his shirt, holds while he begins running on, and then eases back to the broadcast camera

#### Scenario: Multiple substitutions at once
- **WHEN** several players come on at the same stoppage
- **THEN** the camera pans along the row of incoming players' faces before swinging round to their backs, giving proportionally more time to the pan the more players are involved

#### Scenario: A bystander blocks the shot
- **WHEN** another player on the pitch stands between the camera and the substitute being shown
- **THEN** the camera moves closer to avoid the obstruction while widening its lens to keep the subject the same visual size, rather than showing the obstruction

### Requirement: Goal celebration camera
The viewer SHALL hold the camera on the ball briefly after a goal is scored, then shift attention to wherever players have gathered to celebrate, before returning to normal play framing.

#### Scenario: A goal is scored and celebrated
- **WHEN** the ball crosses the goal line and players subsequently gather in celebration
- **THEN** the camera stays on the netted ball briefly, then swings toward and tightens on the cluster of celebrating players, following whichever group is most tightly packed together

#### Scenario: No real celebration forms
- **WHEN** a goal is scored but players remain spread out or standing in normal defensive/attacking shape rather than gathering
- **THEN** the camera does not commit to a celebration shot and stays on ordinary play framing

### Requirement: Pre-match line-up ceremony
The viewer SHALL open certain matches with an uninterrupted camera sequence showing both teams standing in a line before kickoff, flying in from overhead, then passing along the row of players' faces, before cutting to the start of play.

#### Scenario: Match opens with a line-up
- **WHEN** a replay with a recorded starting line-up begins playback from the start
- **THEN** the camera descends from high over the center of the pitch, swings around the end of the line of players, and passes along their faces left to right before cutting to the normal match camera at kickoff

#### Scenario: Viewer skips the ceremony
- **WHEN** the viewer presses play, seeks, clicks a player, or otherwise interacts with playback while the line-up sequence is showing
- **THEN** the line-up sequence ends immediately and playback resumes from wherever it would normally be

### Requirement: Cut transition on playback jumps
The viewer SHALL visually signal when the replay's playhead jumps between non-contiguous recorded clips, rather than showing a jarring hard cut.

#### Scenario: Playback jumps to the next highlighted clip
- **WHEN** the playhead advances past the end of one recorded clip into the start of the next
- **THEN** the screen darkens instantly at the moment of the jump and then fades back to a clear picture over about half a second

#### Scenario: Playing at higher speed
- **WHEN** a clip-to-clip jump occurs while the viewer is playing back at a faster-than-normal speed
- **THEN** the fade-back-in completes proportionally faster, taking up correspondingly less of the following clip

### Requirement: Camera never leaves the playing area
The viewer SHALL keep every camera position, whether automatic or manually flown, within a bounded region around the pitch so the picture never shows an empty void or passes through solid scenery.

#### Scenario: Viewer flies to the edge of the allowed area
- **WHEN** the viewer flies the free camera outward from the pitch
- **THEN** the camera stops at a boundary some distance beyond the stands rather than continuing indefinitely, and stays above a minimum height above the ground
