# core/match/engine/ball Specification

## Purpose
Owns the ball itself — flight physics, boundary/goal detection, possession claims, contested duels for a loose or in-flight ball, and offside evaluation on passes.

## Requirements

### Requirement: Goal detection and scoring
A goal SHALL count once when the whole ball crosses the goal line between the posts and under the crossbar in legal play. The decision SHALL depend on the crossing, offences, restart type and subsequent touches. A shot label, intended target or recent shot SHALL have no bearing on whether a legal crossing scores. Once the goal is awarded, the scoring side SHALL receive the goal and its opponent the restart if play continues. Player credit SHALL be determined separately. A gap in attribution SHALL leave the scorer unknown and preserve the score.

The following rules apply to assigning own goals.
- When the last player to touch the ball belongs to the side whose goal it entered, the goal SHALL be an own goal against that player.
- The one exception is a shot by the other side that reached him untouched and was already heading on frame when he touched it. That goal SHALL stay the shooter's.
- How long the defender had the ball SHALL NOT decide whose goal it is.
- An own goal SHALL carry no assist.

#### Scenario: The runner carries an intercepted ball into his own net
- **WHEN** a player brings an opponent's pass under control and dribbles across his own goal line between the posts
- **THEN** the engine records an own goal against the carrier

#### Scenario: Own goal credited correctly
- **WHEN** a defending player deflects a cross into his own goal
- **THEN** the goal is added to the opposing team's tally and recorded as an own goal against the defending player, with no goal or assist for any attacker

#### Scenario: A shot on target deflected in is the shooter's goal
- **WHEN** a shot heading on frame touches a defender on its way and goes in
- **THEN** the goal is credited to the shooter

#### Scenario: A shot going wide turned in is an own goal
- **WHEN** a shot heading wide of the frame is turned into the net by a defender
- **THEN** the goal is recorded as an own goal against the defender

#### Scenario: A save that comes back in off a defender is an own goal
- **WHEN** the keeper parries a shot and the ball goes into the net off a team-mate of the keeper
- **THEN** the goal is recorded as an own goal against that team-mate, because the ball that reached him was no longer the shot

#### Scenario: A brief touch is still an own goal
- **WHEN** a defender gets the faintest touch to a low ball driven across his six-yard box and it goes in
- **THEN** the goal is recorded as an own goal against him, however short his touch

#### Scenario: An untouched cross curls into goal
- **WHEN** an open-play delivery crosses fully inside the frame without another touch or offence
- **THEN** the goal counts for the delivering side and its known kicker whether the delivery was recorded as a pass, cross or shot

#### Scenario: The crossing alone is insufficient
- **WHEN** a ball only partly crosses the line, passes outside a post, or enters the net after going out of play
- **THEN** no goal is awarded even if the last action was a shot

#### Scenario: Direct scoring depends on the restart
- **WHEN** a legal corner, throw-in or correctly signalled indirect free kick travels untouched into the opponents' net
- **THEN** the corner scores and the other two produce goal kicks
- **AND** an untouched throw-in entering the thrower's own goal produces a corner for the opposition

### Requirement: Pass interception contest
A pass in flight SHALL be contestable by defending players positioned to intercept it, evaluated once per opposing player at that player's closest point of approach to the ball's flight path, rather than being resolved once at the moment the ball is kicked.

#### Scenario: Defender positioned on the passing lane
- **WHEN** an opposing player's closest approach to the flight path of an in-progress pass falls within interception range
- **THEN** that player has a chance to win the ball determined by the contest at that closest-approach moment, not by a single check at the pass's origin

### Requirement: Ball possession claims and loose balls
The system SHALL track who currently owns the ball and how they came by it (received a pass, won a loose ball, intercepted, or tackled it away). It SHALL resolve claims on a ball nobody controls by proximity, and claims on a ball a player controls by the outcome of a challenge. It SHALL treat a ball received far outside close control range as not yet under control rather than as an automatically completed reception.

#### Scenario: Ball received well beyond control range stays loose
- **WHEN** a pass arrives near a team-mate but beyond the distance at which the ball is considered under a player's control
- **THEN** the ball is not credited as securely possessed by that player and remains contestable

#### Scenario: Possession source is attributed correctly
- **WHEN** a player gains the ball by winning a tackle rather than by receiving a pass
- **THEN** the resulting possession is attributed to a tackle-win rather than to a pass reception

#### Scenario: A ball taken off a carrier is a tackle-win
- **WHEN** a player takes the ball off an opponent who controls it, by whichever rule decides the challenge
- **THEN** the resulting possession is attributed to a tackle-win, and never to a loose ball

### Requirement: Offside detection on passes
The system SHALL snapshot every attacker's offside status at the moment a team-mate plays the ball, using the position of the ball, each attacker, and the second-last defender on the defending team, and SHALL apply a small tolerance to absorb positional ambiguity rather than flagging on exact coordinate equality. The snapshot SHALL remain valid until the ball is next deliberately played by any player — not for a fixed time — and the offence SHALL be committed by whichever attacker first becomes involved in play from an offside position, whether or not they were the intended receiver, including a ball that reaches them from a defender's deflection, a keeper's save or the woodwork. A deliberate play by a defender SHALL reset the snapshot. The offence SHALL restart with an indirect free kick to the defending side, and the passer's own decision-making SHALL account for the same offside line when choosing whether to attempt the pass.

#### Scenario: Receiver level with the second-last defender is not offside
- **WHEN** the receiver's position at the moment of the pass is within the tolerance band of the second-last defender's line
- **THEN** the receiver is not flagged offside

#### Scenario: Receiver clearly beyond the defensive line is offside
- **WHEN** the receiver is positioned significantly beyond the second-last defender toward the opponent's goal at the moment the ball is played
- **THEN** the pass is flagged offside once the receiver becomes involved in the passage of play, and play restarts with an indirect free kick

#### Scenario: Unintended attacker plays the ball from offside
- **WHEN** a pass intended for an onside team-mate is instead first played by a different attacker who was in an offside position when the ball was struck
- **THEN** that attacker is flagged offside

#### Scenario: Long ball in the air for longer than the old expiry
- **WHEN** a pass is in flight for more than three seconds and is then first played by an attacker who was in an offside position when it was struck
- **THEN** the attacker is flagged offside

#### Scenario: Rebound off the keeper to an offside attacker
- **WHEN** a shot is saved and the rebound is first played by an attacker who was in an offside position when the shot was struck
- **THEN** that attacker is flagged offside

### Requirement: A header requires the ball to reach the player's head
The contest may use the player's full jumping ability. For contact, every outfield role SHALL use the player's actual lift at that instant. All of these conditions must hold.

- The player is able to play the ball and within 0.75 m of it across the grass.
- The ball's centre is above the 1.45 m volley limit and at or below the player's jumping ceiling.
- The bottom of the ball, 0.11 m below its centre, is no higher than the player's head at 1.80 m plus current lift.

The same contact rule SHALL apply when resolving an awarded delivery, playing a header and accepting a headed shot in open play or from a set piece. The award alone SHALL NOT slow, redirect or relocate the ball. A header, knock-down, clearance or ball headed behind takes effect at the point of contact.

The award SHALL end without a header if the ball falls to boot height first, the winner leaves play, another player touches the ball or the delivery expires.

#### Scenario: A won cross is headed when it arrives
- **WHEN** the winner of a cross reaches the ball at heading height
- **THEN** the winner's role determines whether to head at goal, knock the ball down or clear it
- **AND** the same reach limits apply throughout the decision and the resulting contact

#### Scenario: A headed shot is checked at the strike
- **WHEN** a player attempts a header in open play or from a set piece after leaving the heading state
- **THEN** the shot type still requires the ball to be within the player's current heading reach
- **AND** a strike outside that reach leaves the ball on its flight

#### Scenario: Reach does not depend on the role
- **WHEN** a ball at head height is 0.6 m across the grass from a forward, from a midfielder and from a defender, each
  inside their heading reach and under their jumping ceiling
- **THEN** each of them can head it

#### Scenario: A head does not reach as far as a boot
- **WHEN** a ball at head height is 1.5 m across the grass from a player, a distance at which a ball at his feet would
  be his to kick
- **THEN** he cannot head it

#### Scenario: The winner is still rising
- **WHEN** a ball 2.4 m up is directly above a player capable of reaching it at the top of a jump
- **THEN** standing still or rising only 0.3 m leaves the ball out of reach
- **AND** a lift of 0.6 m brings it within reach at that same ball height

#### Scenario: A ball that drops to boot height is free
- **WHEN** a ball awarded to a contest winner falls to boot height before the winner has played it
- **THEN** the award is released at that height and any player may claim the ball, the winner included

#### Scenario: A ball above the winner's leap
- **WHEN** an awarded ball is still above the winner's jumping ceiling as it comes over them
- **THEN** no header is made until it comes down into reach, and nobody else may take the ball from the winner in
  the meantime

#### Scenario: A cross already on its way is not relaunched
- **WHEN** an open-play cross is already descending through heading height and its natural drop is within a stride of the winner
- **THEN** it continues on that flight toward its natural meeting point

#### Scenario: The cross reaches its target before the winner
- **WHEN** the delivery descends through the intended contact height while the winner is still too far away or too low
- **THEN** the ball continues along its flight with no braking or turn to help the winner
- **AND** the engine checks reach again as the ball drops until contact or the end of the award

#### Scenario: The ball drops straight down
- **WHEN** the ball is directly over its target and there is no horizontal direction for a new flight
- **THEN** it keeps its velocity and must pass the same arrival and contact checks before a header can change its path

#### Scenario: A winner who never arrives leaves the ball to anybody
- **WHEN** the winner does not get within reach before the delivery deadline
- **THEN** the award expires and any player may claim the ball

### Requirement: A pass in flight can be blocked by the men it passes
Every opponent a pass, cross included, passes on its way SHALL have one chance per flight to block it. The chance SHALL be one rule that changes continuously with the blocker's time to react, the time the ball takes to reach him:

- With almost no time, the block is a **charge-down**. It is decided by his body: how near the ball's line he stands, and whether the ball is below his standing reach when it gets to him.
  - The chance SHALL be greatest for a ball whose line runs through his body, and SHALL fall to a toe's at a metre off the line.
  - Its size SHALL be the largest that keeps blocked passes within the real 9 to 11 a team. A charge-down the size of the body stops a ball struck through a man square on, at equal standing, six times in ten. That size blocks about 32 passes a team while passers still strike the ball past a man a stride away, so the size stays below it until they stop doing so.
  - It SHALL NOT depend on where on the pitch the pass is played.
- With time to read the pass, the block is a **lunge**. It is decided by how well he reads it and how far he must stretch, below the height of a leg. It SHALL apply only toward his own goal, rising as the ball gets nearer to it.

Skill SHALL enter as a duel between the blocker and the striker's technique for that strike: crossing for a cross, passing otherwise. A blocker and a striker of equal standing SHALL produce the same block rate at every level of football.

A block SHALL turn the ball loose, not hand it to the blocker, except when it was struck into his feet and he controls it. The block SHALL count as his touch.

For a targeted pass expected to reach a defender below 0.9 m, the contest SHALL defer his single attempt until the ball is a stride or less from drawing level with him in either of these situations.

- The pass started inside his penalty area and the ball is still there.
- The pass started outside and targets a point inside, with an intended length no greater than the depth of the area. This applies from release, even while the ball is outside.

The passer SHALL assess the lane with the same timing and reach as the contest.

In either situation the same attempt SHALL account for the increased chance of a low ball striking the defender’s planted feet even if the active charge-down misses. Only a low exchange already inside the area SHALL increase his commitment to a lunge. The defender SHALL still need to reach the ball when it arrives. A missed attempt SHALL NOT grant another attempt on that flight.

#### Scenario: A ball struck into a man a stride away is charged down
- **WHEN** a pass is struck along a line through an opponent a stride from the striker, and the ball is below his standing reach as it reaches him
- **THEN** he has a chance of blocking it that does not depend on having read the pass, and it is greatest when he is square on the line

#### Scenario: Blocked passes stay at the real rate
- **WHEN** two sides of equal standing play a match
- **THEN** each side blocks between about 9 and 11 of the other's passes

#### Scenario: The charge-down applies anywhere on the pitch
- **WHEN** the same pass, struck into a man a stride away, is played once on the halfway line and once in front of the blocker's own goal
- **THEN** the charge-down chance is the same in both places

#### Scenario: A ball over him is not charged down
- **WHEN** a lofted delivery is already above an opponent's standing reach as it passes him a stride from the striker
- **THEN** he cannot block it

#### Scenario: No lunge far from his own goal
- **WHEN** a pass passes within leg's reach of an opponent who had time to read it, in the half his team attacks
- **THEN** he does not lunge at it, and only the charge-down, which fades with his time to react, can block it

#### Scenario: One chance per man per flight
- **WHEN** a pass passes the same opponent on one flight
- **THEN** that opponent has at most one chance to block it on that flight

#### Scenario: The rate does not walk with the level
- **WHEN** blockers and strikers of equal standing meet in the same situations at a low and at a high level of football
- **THEN** the share of passes blocked is the same at both levels

#### Scenario: A marker crosses the line of a short entry
- **WHEN** a low pass travels 10 m from outside the area to a receiver inside and a defender moves across its line before it reaches him
- **THEN** the defender keeps his one attempt until the last stride even if the ball is still outside the area
- **AND** the ball can pass him if he misses or moves out of reach

#### Scenario: A low exchange inside the area invites a lunge
- **WHEN** a low pass between two attackers in the area travels beyond a defender’s body but within leg reach and he has time to react
- **THEN** he commits more strongly to the lunge than on a short entry from outside
- **AND** an opponent beyond leg reach cannot block the pass

#### Scenario: A high delivery or a long entry keeps its usual timing
- **WHEN** the ball will reach the defender above 0.9 m, the intended pass from outside is longer than the depth of the area, or both the origin and the intended destination are outside
- **THEN** the defender uses the normal block timing and height limits

### Requirement: A block's deflection follows the blocker's time to react
Where a blocked ball goes SHALL follow the same time to react that decides the block. The less time the blocker had, the more of the ball's own line and pace the deflection SHALL keep. The more time he had, the more it SHALL be directed away from his own goal. A blocked ball that crosses the blocker's own goal line wide of the posts SHALL restart with a corner.

#### Scenario: A cross charged down near the goal line goes behind
- **WHEN** a cross struck from near the goal line toward the box is charged down a stride from the crosser
- **THEN** the deflection keeps much of the cross's line, and it can carry over the goal line for a corner

#### Scenario: A read block is directed away from goal
- **WHEN** a defender who had time to read a pass blocks it in front of his own goal
- **THEN** the deflection is sent away from his goal rather than along the pass's line

#### Scenario: A block over his own line is a corner
- **WHEN** a blocked ball crosses the blocker's own goal line wide of the posts
- **THEN** play restarts with a corner to the passing side

### Requirement: The first touch happens at the boot, and it decides the reception
A delivery (pass, cross, clearance or any other ball played to a man) SHALL travel untouched, at its own pace and on its own line, until it is within one stride of the player who takes it — the same reach at which a loose ball is claimed — and under his reach ceiling. The engine SHALL NOT alter a delivery's pace or line because its intended receiver is near it, is running to it, or has been booked as its receiver.

Ownership of a delivery, its first-touch outcome (clean, heavy or miscontrol) and its completion credit SHALL all be decided at that contact, on the same tick, with the pressure and arrival pace read at that moment.

A delivery whose remaining travel will not bring it within that reach of its receiver SHALL stay his to go and get: he moves to it and the ball keeps its own motion. A delivery he never reaches SHALL NOT be credited as received.

A ball coming to its receiver above the deck SHALL be subject to the same rule: it is not controlled until it is within reach across the grass and under his reach ceiling, and then its horizontal pace comes off at the body while it falls to his feet under gravity.

#### Scenario: A pass played through his feet
- **WHEN** a ground pass at 10 m/s is played through a stationary receiver's feet
- **THEN** the ball's pace and heading are unchanged on every tick until it is within one stride of him
- **AND** on the contact tick it becomes his and its pace drops, once, to his own pace
- **AND** it is not touched again before he plays it

#### Scenario: A pass that passes beside him
- **WHEN** a pass's line passes a stride and a half from a stationary receiver
- **THEN** the ball is not turned toward him and runs on untouched
- **AND** the receiver goes to it, and the pass is credited only when he reaches it

#### Scenario: The first touch is rolled where the ball is met
- **WHEN** the receiver meets the ball
- **THEN** the clean, heavy or miscontrol outcome is decided on that tick, with the pressure and arrival pace read then
- **AND** a heavy touch or miscontrol runs on from where the ball was met, never from the receiver's centre

#### Scenario: Taken out of the air
- **WHEN** a lofted ball comes down to its receiver
- **THEN** it is not controlled until it is within one stride across the grass and under his reach ceiling
- **AND** at that contact its horizontal pace comes off and it falls under gravity to his feet

#### Scenario: The recorded track of a reception
- **WHEN** a full match is recorded and its ball track is read at the recorder's 30 ms cadence
- **THEN** a received pass shows no change of pace or line before the contact sample and one pace step at it
- **AND** the ball moves at the receiver's pace from the contact, at no more than a slow walk relative to him

### Requirement: A carried ball moves with its carrier
While a player has the ball under control at his feet, the ball SHALL cross the grass at his pace, and the distance between the ball and his feet SHALL change at no more than a slow walking pace (1.25 m/s) on any axis. A carried ball SHALL NOT be relocated. Between any two ticks its position changes only by its own motion.

The same rule SHALL carry a ball in a goalkeeper's hands, with his hands as the anchor and a hand's pace as the bound, so a gathered or caught ball comes into his chest continuously. The anchor SHALL follow his actual height and posture through flight, landing and recovery. Hand control SHALL start at the successful handling contact and end at the recorded release or loss of control.

#### Scenario: Moving when he takes it
- **WHEN** a receiver running at 5 m/s takes a pass
- **THEN** on the next tick the ball is moving with him at his pace
- **AND** from then on it stays within the feet radius of him without ever jumping

#### Scenario: He turns
- **WHEN** a carrier turns through 180 degrees
- **THEN** the ball follows him to the point at his feet at no more than the bound
- **AND** it is never written onto his centre

#### Scenario: The keeper's gather
- **WHEN** a keeper gathers a ball off the deck or catches one at full stretch
- **THEN** the ball comes into his chest over a fraction of a second at a hand's pace on every axis
- **AND** it moves with him from then on

#### Scenario: He holds a diving save on the grass
- **WHEN** he catches at full extension and lands on his side
- **THEN** the ball comes down into his protected reach, stays below his lying reach limit once gathered and rises with his torso as he gets up
- **AND** there is no jump to standing chest height at contact, landing or recovery

#### Scenario: He catches above his head
- **WHEN** he claims the ball in the air and lands on his feet
- **THEN** the ball follows his descent as he draws it in, stays under control through landing and leaves his hands once when he distributes

### Requirement: A won contact cushions the ball
When a player wins the ball by interception, block or tackle, or is otherwise given a ball at his feet, the ball SHALL leave the contact under his control at his own pace. It SHALL NOT be stopped dead where it was met while he is moving, and it SHALL NOT run on along its old line. The change of pace SHALL happen on the contact tick and only there.

A grant to a player who is not within touch reach of the ball SHALL NOT be a touch: the ball keeps its own motion and he goes to it, or the grant is refused.

Outcomes that leave the ball loose — a deflection, a glance, a knocked-away tackle, a failed first touch — keep their own motion as specified elsewhere.

#### Scenario: An interception on the run
- **WHEN** a defender running across a lane at 5 m/s intercepts a 12 m/s pass
- **THEN** on the next tick the ball is moving with him at about 5 m/s
- **AND** it is neither lying still where it was met nor still travelling along the pass's line

#### Scenario: A standing interceptor
- **WHEN** a standing defender intercepts a pass a stride from his feet
- **THEN** the ball's pace drops to his on the contact tick
- **AND** it closes the last stride to his feet at no more than a slow walking pace, from where it was met

#### Scenario: A controlled block or tackle win
- **WHEN** a block or tackle leaves the winner in control
- **THEN** the ball is carried from the contact exactly as an intercepted ball is

### Requirement: Reception, carry and contact never relocate the ball
On every tick while the ball is in play, no reception, carry, grant or contact SHALL write the ball's position. The ball's position SHALL change only by its own motion — its velocity, the carry expressed as velocity, and collision resolution against a body or the woodwork within the tick's own travel. Placing the ball for a restart and the netting are the only relocations.

#### Scenario: The dribbler takes the ball over a line
- **WHEN** a live ball crosses a touchline or passes the goal line wide while still assigned to a player
- **THEN** the engine awards the throw-in, corner or goal kick without moving the ball back infield
- **AND** an active carry ends at the crossing
- **AND** a restart taker collecting a ball outside the pitch does not trigger a new award

#### Scenario: A clearance follows an interception
- **WHEN** the ball is assigned to an interceptor and his first action is to clear it out
- **THEN** his clearance counts as the last touch for the restart
- **AND** a player assigned a ball he has yet to touch does not supersede a previous deflection

#### Scenario: The relocation census
- **WHEN** a batch of matches is run under the whole-tick relocation census
- **THEN** the ball-update and dispatch stages book no relocation at or above the visible threshold outside the restart placement stages

### Requirement: Lofted-ball landing prediction
Players judging where a lofted ball will come down SHALL use a prediction that accounts for air drag and the first bounce, so that a chaser running to the predicted point arrives where the ball actually lands within control range.

#### Scenario: Long ball chased to the right spot
- **WHEN** a long lofted pass is played ahead of a running attacker
- **THEN** the attacker's predicted landing point is within control range of where the ball first becomes playable on the ground

### Requirement: Lane checks consider players
When a player evaluates whether a shooting or passing lane is clear, the lane check SHALL treat opponents on the line as obstructions with a body width consistent with the engine's unit scale, so that a lane through a defender is not reported clear.

#### Scenario: Defender on the shooting line
- **WHEN** a defender stands on the straight line between the ball and the goal within the lane's width
- **THEN** the lane is reported obstructed

### Requirement: A goalkeeper's save is decided once, where the shot meets him
Every shot that reaches a goalkeeper SHALL be adjudicated exactly once, by one save model. The adjudication SHALL read:
- the keeper's position;
- his posture at the moment of contact (set, moving, diving, or on the ground);
- how far across him the ball passes and how high it passes him;
- the shot's pace;
- his skills.

It SHALL produce one outcome:
- held;
- parried and kept in play;
- tipped over or round the frame;
- spilled in front of him;
- deflected, carrying on at reduced pace;
- beaten.

No second adjudication of the same shot SHALL exist anywhere else. Only a shot that would have entered the goal SHALL be counted as on target. A save SHALL be credited only for such a shot. A keeper may still touch or collect a ball that was heading wide or over, and that touch SHALL NOT count as a save.

#### Scenario: No shot is adjudicated twice
- **WHEN** a 100-match batch is played
- **THEN** every shot that reaches a keeper has exactly one adjudication, and the census shows no shot resolved by a second path

#### Scenario: A shot over the bar is not a save
- **WHEN** a keeper tips over a shot whose centre would have crossed the line above the bar
- **THEN** it is recorded as a shot off target and the keeper is not credited with a save, though the restart is still a corner

#### Scenario: A beaten shot stays beaten
- **WHEN** the adjudication decides a shot beats the keeper
- **THEN** no later tick of that flight gives the ball to him

### Requirement: A rebound comes to rest where a real one lies
A ball a goalkeeper does not hold SHALL leave him at the pace that brings it to rest at the distance its outcome describes. The distances, measured from where he met the ball, SHALL be:

| Outcome | Comes to rest |
|---|---|
| Spill | 1.5–6 m in front of him |
| Parry kept in play | 5–15 m from him, wide of the middle of his goal |
| Rebound off his body | within 5 m of him |
| Ball knocked away in a smother | within 5 m of him, away from his goal |
| Flapped cross | within 10 m of where he touched it |

No such ball SHALL travel the distance of a clearance. A ball a keeper knocks away, or punches, SHALL be booked to the keeper as the player who struck it, and SHALL be guarded against going toward his own goal on his account, not on the account of the opponent who had it.

#### Scenario: A spill drops in the box
- **WHEN** a keeper spills a shot he could not hold
- **THEN** the ball comes to rest between 1.5 m and 6 m in front of where he met it

#### Scenario: A smother knock-away goes away from his goal
- **WHEN** a keeper smothers at a striker's feet and knocks the ball away
- **THEN** the ball moves away from the keeper's goal, and the keeper is booked as the player who played it

#### Scenario: A flap stays near the goal
- **WHEN** a keeper flaps at a cross
- **THEN** the ball comes to rest within 10 m of where he touched it, where the attackers can still reach it

### Requirement: A goalkeeper uses his hands only where the Laws allow
A goalkeeper SHALL use his hands only on a ball inside his own penalty area that the Laws let him handle. This SHALL hold for every way a save or gather is made, including:
- a catch;
- a parry;
- a tip over or round the frame;
- a gather in a dive;
- a smother.

Outside his area he SHALL play the ball only with his body, his legs or his head. His reach there SHALL be only what those can cover.

#### Scenario: A dive outside the area
- **WHEN** a keeper who has come out of his area dives at a loose ball outside it
- **THEN** he does not take the ball into his hands, and plays it with his body or feet instead

#### Scenario: A shot met outside the area
- **WHEN** a shot reaches a keeper standing outside his penalty area
- **THEN** he can stop it only with his body or legs, and is never credited with a catch, a parry with the hands or a tip

### Requirement: An injured goalkeeper makes no saves
A goalkeeper who is down injured SHALL NOT make any save, catch, parry or claim. He SHALL stop a ball only by being struck by it, lying where he is.

#### Scenario: A shot while the keeper is down injured
- **WHEN** a shot is struck at goal while the keeper lies injured and play goes on
- **THEN** it can be stopped only by striking his body where he lies; he does not dive, catch, parry or move toward it

### Requirement: A high ball is contested once
A ball in the air SHALL be contested once in its flight, whether by the contest for a cross or corner or by the duel for another lofted pass. No other rule or player SHALL decide that flight again. The winner SHALL play the awarded header if the ball comes within reach during the award.

#### Scenario: A cross is not rolled twice
- **WHEN** a cross is decided by the aerial duel before it comes down into the cross contest's band
- **THEN** the cross contest does not decide it again

#### Scenario: A batch shows no flight decided twice
- **WHEN** a 100-match batch is played
- **THEN** no flight is decided by more than one aerial rule, and no player who has been awarded a high ball rolls again for it

#### Scenario: The winner carries it out
- **WHEN** a defender wins a high ball and reaches it in time
- **THEN** the defender's own decision puts him into his heading state and he plays the ball without another contest

### Requirement: A carried ball is taken by a challenge that is decided once
A player in possession SHALL lose the ball to an opponent only through a challenge that opponent makes, an interception or a block of a ball he has released, or his own loss of control. An opponent who is merely close to him SHALL NOT take it by being close.

A challenge SHALL be decided once, by both players' relevant attributes, the carrier's ability to carry the ball among them. It SHALL be able to be a foul, and the challenger SHALL NOT be able to challenge again at once. A ball taken off a carrier SHALL be credited to the player who took it as a tackle.

#### Scenario: Standing close is not winning it
- **WHEN** an opponent with the better tackling stands within 0.6 m of a carrier for a second
- **THEN** the ball changes hands only if a challenge is made and won, and never by a comparison of the two players alone

#### Scenario: The carrier's skill counts
- **WHEN** the same opponent challenges a poor carrier and an excellent one from within 0.6 m
- **THEN** the excellent carrier keeps the ball more often

#### Scenario: A missed challenge is not overruled
- **WHEN** a defender's challenge on a carrier is decided as a miss
- **THEN** the defender does not have the ball on any of the following ticks unless he wins it again after recovering

#### Scenario: The ball taken is a tackle
- **WHEN** a 100-match batch is played
- **THEN** every time a player takes the ball off an opponent who has it, a tackle is credited to him

#### Scenario: The duel does not open the game
- **WHEN** a 300-match batch is played
- **THEN** goals, shots, fouls and penalties per match stay inside their realism bands

### Requirement: A ball knocked away by a block or a tackle comes to rest where a real one lies
A ball that comes off a defender without being kept SHALL leave him at a pace that brings it to rest where a real one lies:
- a blocked shot that drops loose SHALL come to rest within 3 to 10 m of the blocker;
- a blocked shot turned sideways SHALL come to rest within 8 to 25 m of him;
- a ball knocked away by a tackle SHALL come to rest within 2 to 8 m of the challenge;
- a ball turned behind or wide SHALL still go out of play.

A blocked shot SHALL NOT leave the blocker faster than it reached him. A block SHALL be made only by a player within a lunge of the ball's line when the ball reaches him, and SHALL be recorded once, as a block.

#### Scenario: A blocked shot drops near the blocker
- **WHEN** a shot is blocked and drops loose with nobody touching it afterwards
- **THEN** it comes to rest within 3 to 10 m of the blocker, against a roll of 74 m or more before this change

#### Scenario: A tackled ball stays near the tackle
- **WHEN** a tackle knocks the ball loose and nobody touches it afterwards
- **THEN** it comes to rest within 2 to 8 m of the challenge, against 27 m before this change

#### Scenario: A deflection is no faster than the shot
- **WHEN** any shot is blocked
- **THEN** the ball's speed after the block is no greater than its speed before it

#### Scenario: The ball comes off the man
- **WHEN** a shot is blocked
- **THEN** the blocker is within a lunge of the ball when it changes direction

#### Scenario: A controlled block is a block
- **WHEN** a defender blocks a shot and keeps the ball
- **THEN** one block is recorded for him, and no interception

#### Scenario: Blocks stay in their band
- **WHEN** a 300-match batch is played
- **THEN** between 18% and 26% of shots are blocked

### Requirement: A player who cannot play the ball contests nothing
A player who is injured, or who is recovering from a challenge he has just missed, SHALL NOT intercept a pass, charge down or block a pass or a shot, or take the ball off an opponent, until he can play the ball again.

#### Scenario: A man on the ground does not intercept
- **WHEN** a pass travels within reach of a defender who is recovering from a missed slide
- **THEN** he does not intercept or block it

#### Scenario: An injured man takes nothing
- **WHEN** a carrier runs within 0.6 m of an opponent who is down injured
- **THEN** the ball does not change hands

### Requirement: A ball dropping with no intended receiver is contested once by the men under it
A ball in the air that was played to nobody in particular (a clearance, a deflection, a header away) SHALL be contested when it comes down into heading reach of players of both sides. The contest SHALL be decided once in the ball's flight, by both players' aerial attributes and by how hard the ball is for each of them to reach. It SHALL be the same single decision a high ball played to a named receiver gets, and no other rule and no player SHALL decide that flight again.

The winner SHALL play the header himself if he reaches the ball in time. When players of only one side can reach the ball, that side may play it without a contest or a second decision on contact.

#### Scenario: A clearance dropping in midfield
- **WHEN** a clearance comes down between two opposing midfielders who can both reach it
- **THEN** one contest decides which of them wins it, and only the winner may head it while the award lasts

#### Scenario: Decided once
- **WHEN** a 100-match batch is played
- **THEN** no dropping ball is decided by more than one aerial rule, and no player rolls for a ball already decided

#### Scenario: Nobody to beat
- **WHEN** a dropping ball can be reached by one midfielder and by no opponent
- **THEN** no contest is rolled, and the ball is his to play

#### Scenario: A second ball exists
- **WHEN** a 100-match batch is played
- **THEN** the batch reports how many dropping balls with no named receiver were contested per match, the count is above zero, and pass completion and goals per match stay inside their realism bands

### Requirement: A cross is booked by what it is and completed by its first contact
The following SHALL be booked as crosses:
- every delivery the crossing decision makes;
- every corner delivered into the penalty area;
- any other pass played from a wide area of the attacking third into the opponents' penalty area as a delivery, either lofted into it, or driven or pulled back across it.

A ball played along the ground to a team-mate standing at the edge of the area, or to a team-mate within 10 m of the passer, SHALL be booked as a pass.

A cross SHALL be booked as completed when the first player to play it after the strike is a team-mate of the crosser. That includes taking it under control, heading it, and striking it.

It SHALL be booked as not completed when the first player to play it is an opponent: a block, a header, a clearance, an interception, or a keeper's claim or punch. It SHALL also be booked as not completed when it leaves the pitch or comes to rest without anybody playing it. The booking SHALL be made once, at that first contact.

#### Scenario: A ground ball to the edge of the area is a pass
- **WHEN** a wide player plays the ball along the ground to a team-mate standing at the edge of the penalty area
- **THEN** it is booked as a pass, not a cross

#### Scenario: A lofted ball into the box from wide is a cross
- **WHEN** a player in a wide area of the attacking third lofts the ball into the penalty area, whichever decision chose the pass
- **THEN** it is booked as a cross

#### Scenario: A cross won in the air is completed
- **WHEN** an attacker wins the aerial contest for a cross and heads it
- **THEN** the cross is booked as completed

#### Scenario: A blocked cross is not completed
- **WHEN** a cross is blocked by the defender closing the crosser and runs loose to an attacker
- **THEN** the cross is booked as not completed, because the defender played it first

#### Scenario: A claimed cross is not completed
- **WHEN** the keeper claims or punches a cross before anybody else touches it
- **THEN** the cross is booked as not completed

### Requirement: A keeper touch is possible from the body position at contact

A successful hand contact SHALL be legal and reachable from the keeper's actual position, orientation, extension and height when the ball arrives. The single decision for a shot, aerial claim or smother SHALL distinguish a hand contact, a body contact and no contact. A possible save from a set stance SHALL include the step or push he has time to make. Once committed, he SHALL have only the reach left from that movement. An attempted action alone SHALL NOT confer a touch, possession or save credit.

A smother against a carrier SHALL be decided at most once against the player still in control when the keeper reaches the contest. The keeper's and carrier's abilities and the stretch required at that moment SHALL affect the outcome. A gather, knock-away or foul SHALL require the corresponding reachable contact. The ball SHALL remain in play under its existing control until a valid touch, release or stoppage changes it. The keeper SHALL NOT receive save credit for dispossessing a carrier.

#### Scenario: The cross is just out of reach
- **WHEN** the cross arrives above the hands he can raise at that instant, even though he could reach it at the peak of a different jump
- **THEN** the keeper cannot catch or punch it, and continues his landing without a second attempt on that flight

#### Scenario: He dives the wrong way
- **WHEN** a shot passes beyond the keeper's committed spread without intersecting his body
- **THEN** he is beaten and neither a later claim nor an extra reach across goal brings it back

#### Scenario: His body blocks the shot
- **WHEN** a shot hits the keeper's body outside his legal handling area
- **THEN** the contact is a body block and the ball remains free of his hands

#### Scenario: He tips or spills the ball
- **WHEN** the one save decision produces a tip, parry or spill
- **THEN** the ball separates at that contact with its prescribed rebound, and there is no intervening hold or second adjudication

#### Scenario: He gets his hands to a controlled ball
- **WHEN** a keeper pushes toward a ball he cannot yet touch and wins it from the carrier with a legal hand contact
- **THEN** the ball stays with the carrier until contact, then comes under the keeper's control once and stays with him through landing
- **AND** the recorded contact and start of the hold agree with that instant, with no shot or save credited

#### Scenario: The ball comes off him
- **WHEN** the keeper blocks the ball at the runner's feet without gathering it
- **THEN** it leaves from the contact point as a loose knock-away credited to the keeper with no intervening hold
- **AND** the same commitment cannot award another challenge or an automatic gather

#### Scenario: Handling is unavailable
- **WHEN** the ball cannot legally be handled at the moment it reaches the keeper
- **THEN** only reachable body or foot contact can stop it, with no hand reach, handling advantage or hold

#### Scenario: He misses or trips the runner
- **WHEN** a runner takes the ball beyond the committed keeper's reach
- **THEN** the keeper gets no touch or possession and must recover before challenging again
- **AND** a foul can be awarded only for contact with the runner, once and at the place of contact

#### Scenario: The carrier releases before contact
- **WHEN** the carrier shoots, passes or loses control after the keeper pushes off but before the challenge reaches him
- **THEN** the previous carry cannot award a gather, block or foul against that carrier
- **AND** the live ball is judged on its new path against the keeper's committed movement, with a single save decision for a shot and no second launch

### Requirement: Goal kicks start inside the goal area
The ball SHALL come to rest for the kick within the defending goal area, including its lines. The exit and collection points SHALL remain independent of where the player takes the kick.

#### Scenario: The ball exits by the corner flag
- **WHEN** an attacker puts the ball out near either corner and the goalkeeper fetches it
- **THEN** the ball is placed at most 5.5 m from the goal line and at most 5.5 m outside either post before the kick, at either end of the field
