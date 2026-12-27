use crate::r#match::engine::ball::ball::flight::motion::SpinModel;
use crate::r#match::engine::ball::ball::{AerialReach, Ball};
use crate::r#match::engine::environment::EnvModifiers;
use nalgebra::Vector3;

/// One step along a projected flight. Any change in position, velocity
/// or spin forces a fresh projection, including deflections and saves.
#[derive(Clone, Copy, PartialEq)]
struct FlightSample {
    position: Vector3<f32>,
    velocity: Vector3<f32>,
    spin: Vector3<f32>,
}

impl FlightSample {
    fn advance(&mut self) {
        let speed = Ball::flight_speed(self.velocity);
        if speed > AIR_DRAG_FLOOR {
            self.velocity -= (AIR_DRAG_PER_TICK * speed) * self.velocity;
        }
        self.velocity.z -= GRAVITY_PER_TICK;
        self.velocity += SpinModel::magnus_accel(self.spin, self.velocity);
        self.spin = SpinModel::decayed(self.spin);
        self.position += self.velocity;
        if self.position.z < 0.0 {
            self.position.z = 0.0;
        }
    }
}

pub(crate) struct LandingForecast {
    expected: FlightSample,
    landing: Vector3<f32>,
}

/// Per-tick rolling-friction decay for a ball on the ground: each tick
/// its horizontal speed is multiplied by `1 - GROUND_FRICTION`.
///
/// Derived from the real figure rather than fitted: a football on grass
/// loses roughly **15% of its speed per second**. At 100 ticks to the
/// second that is `k^100 = 0.85`, so `k = 0.85^(1/100) = 0.998375` and
/// the coefficient is 0.001625.
///
/// It was 0.006 — a 45%/s loss, ~3.7× real. That single number is why
/// `calculate_horizontal_velocity` had to aim every pass 79-157% BEYOND
/// its target (the old `overshoot` table): with the ball dying that fast,
/// a pass weighted to arrive at its man arrived at walking pace or not at
/// all, so the code compensated by hitting it 5-12 m too far. Both halves
/// are fixed together; neither works alone.
///
/// Shared so the physics and the pass-weighting can never disagree again
/// — they were separate literals in `motion.rs` and `players.rs`.
pub const GROUND_FRICTION: f32 = 0.0016;

/// Downward acceleration applied to an airborne ball, in **m/tick²**.
///
/// # The ball's vertical axis is in METRES
///
/// `x` and `y` are in game units (1u = 0.125 m); `z` is in metres. The
/// engine has always said so — `GOAL_HEIGHT` is annotated "crossbar height
/// in meters (z-axis is in meters)", and every reach threshold in the
/// engine (`PLAYER_JUMP_REACH` 3.5, `is_aerial` 2.3, the receiver ceiling
/// 2.8, the heading band 1.4-2.5) is a sane figure in metres and a
/// nonsense one in units. What did NOT honour the convention was the
/// motion: gravity and the launch velocities were written in units, so a
/// ball climbing to "4.0" was climbing four metres' worth of threshold at
/// four units' worth of speed.
///
/// This constant is the reconciliation. At 10 ms a tick,
/// `9.81 m/s² × (0.01 s)² = 9.81e-4 m/tick²`. It replaces `9.81 * 0.016`
/// (= 0.157), which was 160× too strong in metres — the ball fell like a
/// stone, so nothing could hang, so the pass solver had to fire lofted
/// balls at 85 m/s to get them anywhere, and clearances and shots were
/// each hand-fitted to that in their own units.
///
/// Consequences, all of them wanted: hang times become real (a 30 m cross
/// hangs ~2.3 s instead of ~0.5 s), lofted passes come back inside normal
/// pass speeds, and every height threshold in the engine starts meaning
/// what it says.
///
/// Every site that integrates or inverts vertical motion MUST read this
/// (or the helpers below) rather than carry its own literal — the physics,
/// the landing projection, the pass solver, the shot arc, the clearance
/// and the cross-chase all used to hold private copies of `9.81`-something
/// in three different unit systems.
pub const GRAVITY_PER_TICK: f32 = 9.81 * 0.01 * 0.01;

/// Quadratic air drag on an airborne ball: each tick its velocity loses
/// `AIR_DRAG_PER_TICK * |v| * v`.
///
/// The physics has always applied this — `-C·|v|·v / mass · 0.016` with
/// `C = 0.04` and `mass = 0.43` — but as three private literals inside
/// `update_velocity`, so **nothing that solves a trajectory could see
/// it**. Every ballistic solver in the engine (the pass loft, the
/// clearance, the landing projection) therefore inverts gravity alone and
/// assumes the ball keeps its launch speed all the way down.
///
/// It does not, and the error is not small. Integrated against this
/// constant, a ball struck to peak 20 m up travels **297u where the
/// drag-free `distance / hang_ticks` answer promises 404u** — a 26%
/// shortfall at a keeper's kicking speeds, rising past 40% for the
/// hardest-struck long balls. A goalkeeper's hoof "aimed at the halfway
/// line" from his own six-yard box lands around the edge of his own
/// centre circle.
///
/// [`Ball::launch_for_range`] inverts the real thing. Shared as a
/// constant for the same reason [`GRAVITY_PER_TICK`] is: the physics and
/// anything that inverts the physics must not be able to drift apart.
pub const AIR_DRAG_PER_TICK: f32 = 0.04 * 0.016 / 0.43;

/// Below this speed the physics stops applying drag at all — mirrored
/// here so the solver's flight and the real one agree tick for tick.
pub(crate) const AIR_DRAG_FLOOR: f32 = 0.1;

/// Game units to the metre: the ground plane is in units, height in
/// metres.
const U_PER_M: f32 = 8.0;

/// Fraction of vertical speed a ball keeps when it hits the turf.
///
/// Football bounce retention on grass is ~25-35%. The previous 0.6
/// produced trampoline bounces where a lofted clearance bounced to 30 m+
/// and stayed airborne (above `PLAYER_JUMP_REACH`) for 3-5 cycles before a
/// defender could claim. 0.3 keeps the second bounce low enough to reach
/// on the return trip.
///
/// Shared with [`Ball::ballistic_crossing`] for the same reason
/// [`GRAVITY_PER_TICK`] and [`GROUND_FRICTION`] are: a projection of the
/// flight and the flight itself must not be able to drift apart.
pub(crate) const BOUNCE_COEFFICIENT: f32 = 0.3;

/// **How long the ball is IN FLIGHT** — `Ball::flags.in_flight_state`,
/// in ticks.
///
/// The window during which the ball belongs to its flight rather than to
/// whoever is standing nearest: `handle_claim_ball_event` refuses every
/// claim but the intended receiver's while it runs, and the tackling
/// states' `can_intercept_ball` asks `!is_in_flight()` before going for
/// the ball at all.
///
/// # Why it has to come from the physics
///
/// The pass path has computed it from the arc for a while
/// ([`Self::for_pass`]). Every other launch site wrote a flat literal —
/// `handle_clear_ball_event` used **40 ticks, 0.4 s**, for clearances
/// that hang for the better part of three seconds. So a defender whose
/// state only asks "is it in flight" was cleared to go for a ball that
/// was still 6 m up, two and a half seconds before it came down, which
/// is the second half of the mid-air claim: the reach rule
/// ([`PlayerReach`](crate::r#match::engine::ball::ball::PlayerReach))
/// makes the grant impossible, and this stops the state asking.
///
/// Two shapes, because a pass and a hoof are protecting different
/// things. A pass is protecting a RECEIVER, so its window has to cover
/// the roll to his feet as well as the arc. A clearance, a punch and a
/// hooked header have no receiver — nobody is entitled to them — so what
/// they protect is the part of the flight that is out of everybody's
/// reach.
pub struct FlightProtection;

impl FlightProtection {
    /// Absorbs the receiver's last stride.
    const MARGIN: f32 = 1.35;
    /// Never shorter than the old flat pass window…
    const MIN_TICKS: usize = 60;
    /// …and never longer than four seconds, whatever the arithmetic says.
    const MAX_TICKS: usize = 400;
    /// The flat window a clearance used to get, kept as the floor: a
    /// hoof struck along the deck still gets its 0.4 s of separation
    /// before anybody may claim it back.
    const MIN_LAUNCH_TICKS: usize = 40;

    /// A pass, aimed at a man: the airborne leg plus the roll to him.
    ///
    /// `velocity` is the DELIVERED velocity, in the ball's own mixed
    /// units, and `horizontal_distance` the ground the pass has to cover
    /// in game units.
    pub fn for_pass(velocity: Vector3<f32>, horizontal_distance: f32) -> usize {
        let vh = (velocity.x * velocity.x + velocity.y * velocity.y)
            .sqrt()
            .max(0.01);
        let air_ticks = Self::air_ticks(velocity);
        // Rolling leg: whatever distance the arc did not cover.
        let rolling_distance = (horizontal_distance - vh * air_ticks).max(0.0);
        let decay_fraction = rolling_distance * GROUND_FRICTION / vh;
        let roll_ticks = if decay_fraction >= 0.95 {
            // Struck barely hard enough to arrive — hold it open.
            400.0
        } else {
            (1.0 - decay_fraction).ln() / (1.0 - GROUND_FRICTION).ln()
        };
        (((air_ticks + roll_ticks) * Self::MARGIN) as usize).clamp(Self::MIN_TICKS, Self::MAX_TICKS)
    }

    /// A launch with no aim point — a clearance, a punt, a punch, a
    /// header hooked behind.
    ///
    /// The window runs from the strike until the ball comes back down
    /// through [`AerialReach::HIGHEST`], the ceiling of the best leaper
    /// there could be. That is the model in one line: *a ball above a
    /// man's reach is nobody's until it comes down*, and "comes down"
    /// means back inside somebody's reach — not "lands".
    ///
    /// # Why it ends there and not at the landing
    ///
    /// The window is an EXCLUSION as well as a protection (see
    /// `Ball::process_ownership`): while it runs, `check_ball_ownership`
    /// does not execute and `try_intercept` does. Carrying it all the way
    /// to the turf would hand the last 0.3 s of every clearance — the
    /// part where the ball is descending back through head height — to
    /// the interception roll instead of to the claim scan, and
    /// interceptions are a calibrated number this has no business
    /// moving. Ending it at the ceiling leaves both of those exactly
    /// where they were: `try_intercept` no-ops above 3.1 m anyway
    /// (`AerialReach::ceiling(20.0)`), and the scan gets the descent it
    /// always got.
    ///
    /// What changes is the only thing that was wrong — what
    /// `is_in_flight()` tells the STATES. A defensive header hangs for
    /// 2.9 s and this used to be a flat 40 ticks, so for 2.5 s of it the
    /// tackling states were told the ball was there to be won.
    ///
    /// A ball that never leaves anybody's reach (a driven clearance
    /// along the deck) keeps the old flat window: there is nothing to
    /// protect, only the brief separation that stops the clearer
    /// re-collecting his own hoof.
    pub fn for_launch(velocity: Vector3<f32>, launch_height: f32) -> usize {
        Self::for_rebound(velocity, launch_height).max(Self::MIN_LAUNCH_TICKS)
    }

    /// A block has neither a receiver nor a kicker to protect. The contact
    /// cooldown separates touches. Only an unreachable arc needs more time.
    pub fn for_rebound(velocity: Vector3<f32>, launch_height: f32) -> usize {
        // A ball already on its way down has no apex left to reach.
        let apex = launch_height.max(0.0) + Ball::apex_for_launch(velocity.z.max(0.0));
        if apex <= AerialReach::HIGHEST {
            return 0;
        }
        // Up to the apex…
        let rise = velocity.z.max(0.0) / GRAVITY_PER_TICK;
        // …and back down to the highest reach on the pitch.
        let fall = (2.0 * (apex - AerialReach::HIGHEST) / GRAVITY_PER_TICK).sqrt();
        ((rise + fall) as usize).min(Self::MAX_TICKS)
    }

    /// Ticks a ball launched at `velocity.z` spends off the deck.
    #[inline]
    fn air_ticks(velocity: Vector3<f32>) -> f32 {
        Ball::hang_ticks(velocity.z)
    }
}

impl Ball {
    /// The pace a pass over `distance` game units leaves the boot at,
    /// before the passer's own power and error — the strike's model, and
    /// the passer's when he prices a lane, so both see the same ball.
    /// Firm enough to still be travelling on arrival against friction on
    /// a normal pitch; the surface then takes pace off it (mud) or puts
    /// pace on it (a wet or a dry, fast one), so a heavy pitch holds
    /// the ball up short.
    #[inline]
    pub fn pass_pace(distance: f32, conditions: &EnvModifiers) -> f32 {
        const BASE_SPEED: f32 = 0.55;
        const SPEED_PER_UNIT: f32 = 0.0028;
        let delivery = (BASE_SPEED + distance * SPEED_PER_UNIT).clamp(0.50, 2.20);
        let arriving = distance * GROUND_FRICTION * 1.25;
        delivery.max(arriving) * (1.0 + conditions.ball_roll_speed + conditions.pass_speed)
    }

    /// Vertical launch speed (m/tick) that peaks at `apex` metres.
    ///
    /// Apex is the natural way to ask for a trajectory: it is the one
    /// property of a kick a player actually aims at ("clip it over him",
    /// "put it on his head", "row Z"), it reads in metres so it can be
    /// sanity-checked against a human being, and it is unit-clean — the
    /// alternative, a launch angle, cannot be expressed at all when the
    /// horizontal and vertical axes carry different units.
    #[inline]
    pub fn launch_speed_for_apex(apex_metres: f32) -> f32 {
        (2.0 * GRAVITY_PER_TICK * apex_metres.max(0.0)).sqrt()
    }

    /// How long a ball launched at `vertical_speed` (m/tick) stays up, in
    /// ticks, before returning to the height it left from.
    #[inline]
    pub fn hang_ticks(vertical_speed: f32) -> f32 {
        2.0 * vertical_speed.max(0.0) / GRAVITY_PER_TICK
    }

    /// Peak height in metres of a ball launched at `vertical_speed`.
    #[inline]
    pub fn apex_for_launch(vertical_speed: f32) -> f32 {
        vertical_speed * vertical_speed / (2.0 * GRAVITY_PER_TICK)
    }

    /// Ground covered, in units, by a ball struck at `horizontal` u/tick
    /// and `vertical` m/tick from `launch_height` metres up, before it
    /// first comes back down to the turf.
    ///
    /// Integrates the same drag-then-gravity-then-step sequence
    /// `update_velocity` and `apply_movement` run, so the answer is what
    /// the ball will actually do rather than what a drag-free parabola
    /// says it will do. No spin term: the sites that need this solve for
    /// an unspun ball, and a Magnus force that curls the flight would
    /// make "the range" a function of the aim direction.
    pub fn ballistic_range(horizontal: f32, vertical: f32, launch_height: f32) -> f32 {
        /// Long enough for the highest legal ball in football (a 40 m apex
        /// hangs ~5.7 s) and a hard stop on a caller asking for nonsense.
        const MAX_TICKS: u32 = 900;
        let mut vx = horizontal.max(0.0);
        let mut vz = vertical;
        let mut x = 0.0f32;
        let mut z = launch_height.max(0.0);
        for _ in 0..MAX_TICKS {
            let speed = Self::flight_speed(Vector3::new(vx, 0.0, vz));
            if speed > AIR_DRAG_FLOOR {
                let decay = AIR_DRAG_PER_TICK * speed;
                vx -= decay * vx;
                vz -= decay * vz;
            }
            vz -= GRAVITY_PER_TICK;
            x += vx;
            z += vz;
            if z <= 0.0 {
                return x;
            }
        }
        x
    }

    /// Horizontal launch speed (u/tick) that drops the ball `range` units
    /// away, given how high it is going and where it is struck from.
    ///
    /// The inverse of [`Ball::ballistic_range`], found by bisection: range
    /// is monotone in the launch speed, so this needs no derivative and no
    /// starting guess, and it is deterministic — which matters, because
    /// every trajectory in this engine has to replay identically.
    ///
    /// Saturates at [`Self::MAX_BALLISTIC_HORIZONTAL`]. A range nobody can
    /// physically kick that far comes back as the hardest strike available,
    /// which lands short — the honest answer, and the one that keeps a
    /// weak keeper's punt shorter than a strong one's instead of quietly
    /// solving him a rocket.
    pub fn launch_for_range(range: f32, vertical: f32, launch_height: f32) -> f32 {
        let target = range.max(0.0);
        let (mut lo, mut hi) = (0.0f32, Self::MAX_BALLISTIC_HORIZONTAL);
        // 14 halvings of a 4 u/tick bracket resolve to 0.0002 u/tick,
        // three orders of magnitude finer than any speed difference that
        // means anything on the pitch.
        for _ in 0..14 {
            let mid = 0.5 * (lo + hi);
            if Self::ballistic_range(mid, vertical, launch_height) < target {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        0.5 * (lo + hi)
    }

    /// Upper bound of the bisection bracket — 4 u/tick is 50 m/s, harder
    /// than any human strikes a football, so the solver can never be the
    /// thing that limits a realistic kick.
    const MAX_BALLISTIC_HORIZONTAL: f32 = 4.0;

    /// Ground covered, and ticks taken, before a ball struck at
    /// `horizontal` u/tick and `vertical` m/tick from `launch_height`
    /// first comes back **down** through `arrival_height`.
    ///
    /// # Why this and not [`ballistic_range`](Self::ballistic_range)
    ///
    /// `ballistic_range` answers "where does it land", which is the right
    /// question for a clearance and the wrong one for a delivery that is
    /// supposed to meet somebody's head. A cross aimed to land at a
    /// forward's feet passes over his head a stride earlier and arrives
    /// at his boots travelling down hard; a cross aimed to ARRIVE at
    /// 2.5 m is the one he can attack. Same integration, different exit
    /// condition — see [`Self::ballistic_launch_arriving_at`].
    ///
    /// Returns `(range_units, ticks)`. A ball launched below
    /// `arrival_height` and never reaching it returns its full range.
    pub fn ballistic_arrival(
        horizontal: f32,
        vertical: f32,
        launch_height: f32,
        arrival_height: f32,
    ) -> (f32, u32) {
        /// Same bound as `ballistic_range`, and for the same reason.
        const MAX_TICKS: u32 = 900;
        let mut vx = horizontal.max(0.0);
        let mut vz = vertical;
        let mut x = 0.0f32;
        let mut z = launch_height.max(0.0);
        let floor = arrival_height.max(0.0);
        for tick in 0..MAX_TICKS {
            let speed = Self::flight_speed(Vector3::new(vx, 0.0, vz));
            if speed > AIR_DRAG_FLOOR {
                let decay = AIR_DRAG_PER_TICK * speed;
                vx -= decay * vx;
                vz -= decay * vz;
            }
            vz -= GRAVITY_PER_TICK;
            x += vx;
            z += vz;
            // Descending only: a ball climbing THROUGH head height on its
            // way up has not arrived anywhere.
            if vz <= 0.0 && z <= floor {
                return (x, tick + 1);
            }
            if z <= 0.0 {
                return (x, tick + 1);
            }
        }
        (x, MAX_TICKS)
    }

    /// The horizontal speed that puts [`Self::ballistic_arrival`] at
    /// `range`. Bisection over the same bracket as
    /// [`launch_for_range`](Self::launch_for_range).
    pub fn launch_for_arrival(
        range: f32,
        vertical: f32,
        launch_height: f32,
        arrival_height: f32,
    ) -> f32 {
        let target = range.max(0.0);
        let (mut lo, mut hi) = (0.0f32, Self::MAX_BALLISTIC_HORIZONTAL);
        for _ in 0..14 {
            let mid = 0.5 * (lo + hi);
            if Self::ballistic_arrival(mid, vertical, launch_height, arrival_height).0 < target {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        0.5 * (lo + hi)
    }

    /// The launch vector that carries the ball from `origin` to `target`'s
    /// x/y **arriving at `target.z` on the way down**, peaking `apex`
    /// metres above where it was struck — plus how many ticks that flight
    /// takes.
    ///
    /// This is what a resolver should use instead of writing a decided
    /// outcome's position into the ball. The contest still picks the
    /// winner at the instant the delivery is struck; the ball then
    /// actually travels to him, and the header happens when it gets
    /// there. See `FootballEngine::resolve_corner_contest`.
    pub fn ballistic_launch_arriving_at(
        origin: Vector3<f32>,
        target: Vector3<f32>,
        apex: f32,
    ) -> Option<(Vector3<f32>, u32)> {
        let to_target = Vector3::new(target.x - origin.x, target.y - origin.y, 0.0);
        let direction = to_target.try_normalize(1.0e-4)?;
        let vertical = Self::launch_speed_for_apex(apex);
        let range = to_target.norm();
        let horizontal = Self::launch_for_arrival(range, vertical, origin.z, target.z);
        let (_, ticks) = Self::ballistic_arrival(horizontal, vertical, origin.z, target.z);
        Some((
            Vector3::new(direction.x * horizontal, direction.y * horizontal, vertical),
            ticks,
        ))
    }

    /// The whole launch vector that drops the ball on `target`, peaking
    /// `apex` metres up, struck from `launch_height` metres.
    ///
    /// Returns `None` when origin and target coincide — there is no
    /// direction to launch along.
    pub fn ballistic_launch(
        origin: Vector3<f32>,
        target: Vector3<f32>,
        apex: f32,
        launch_height: f32,
    ) -> Option<Vector3<f32>> {
        let to_target = Vector3::new(target.x - origin.x, target.y - origin.y, 0.0);
        let direction = to_target.try_normalize(1.0e-4)?;
        let vertical = Self::launch_speed_for_apex(apex);
        let horizontal = Self::launch_for_range(to_target.norm(), vertical, launch_height);
        Some(Vector3::new(
            direction.x * horizontal,
            direction.y * horizontal,
            vertical,
        ))
    }

    /// How fast the ball is travelling, in units a tick, with its climb or
    /// fall counted in the same units as its run across the ground. Air
    /// drag grows with this speed and the safety cap bounds it; summed
    /// raw, a metre of height counted an eighth of a unit and a lofted
    /// ball flew as if it were barely climbing.
    #[inline]
    pub fn flight_speed(velocity: Vector3<f32>) -> f32 {
        let vertical = velocity.z * U_PER_M;
        (velocity.x * velocity.x + velocity.y * velocity.y + vertical * vertical).sqrt()
    }

    /// Flight distance and remaining pace after the last bounce of a
    /// short, spin-free deflection. Follow the same steps as live play.
    pub(super) fn rebound_flight(speed: f32, height: f32, rise: f32) -> (f32, f32) {
        let mut ball = FlightSample {
            position: Vector3::new(0.0, 0.0, height),
            velocity: Vector3::new(speed, 0.0, rise),
            spin: Vector3::zeros(),
        };
        for _ in 0..600 {
            if ball.position.z <= 0.0 {
                if ball.velocity.z < 0.0 {
                    Self::bounce_on_turf(&mut ball.velocity, &mut ball.spin);
                }
                if ball.velocity.z == 0.0 {
                    break;
                }
            }
            ball.advance();
        }
        (ball.position.x, ball.velocity.x)
    }

    /// Apply the turf bounce to a ball's velocity and spin. The caller has
    /// already pinned the ball to the ground; this covers the vertical
    /// reflection, the surface kick, the spin the turf keeps, and the
    /// horizontal speed cap that stops a bounce from adding energy.
    pub(super) fn bounce_on_turf(velocity: &mut Vector3<f32>, spin: &mut Vector3<f32>) {
        let descent = -velocity.z * U_PER_M;
        velocity.z = -velocity.z * BOUNCE_COEFFICIENT;
        let incoming = (velocity.x * velocity.x + velocity.y * velocity.y).sqrt();
        let (kick, retained) = SpinModel::bounce_kick(*spin, *velocity);
        velocity.x += kick.x;
        velocity.y += kick.y;
        *spin *= retained;
        let after = (velocity.x * velocity.x + velocity.y * velocity.y).sqrt();
        // The turf checks the ball in proportion to the normal impulse.
        // Match the horizontal units before comparing the two components.
        // Skimming drives skip on, steep punts lose pace at each bounce.
        let loss = (0.42 * descent).clamp(0.05 * incoming, 0.55 * incoming);
        if after > 1.0e-6 {
            // Preserve a checking spin kick. Topspin cannot add energy.
            let scale = (incoming - loss) / after.max(incoming);
            velocity.x *= scale;
            velocity.y *= scale;
        }
        if velocity.z.abs() < 0.012 {
            velocity.z = 0.0;
        }
    }

    /// Where a ball in flight first comes down where a man can play it.
    ///
    /// The same flight [`Ball::update_velocity`] runs — drag, gravity and
    /// spin, in the same order as [`Self::ballistic_crossing`] — to its
    /// first contact with the turf, the bounce applied there once, and on
    /// to where it next comes down, or to where it settles onto the deck
    /// if the bounce left nothing in it. A drag-free parabola lands a long
    /// ball a quarter of its length too far, and every chaser runs to that
    /// point.
    pub fn ballistic_landing(
        from: Vector3<f32>,
        velocity: Vector3<f32>,
        spin: Vector3<f32>,
    ) -> Vector3<f32> {
        Self::project_landing(FlightSample {
            position: from,
            velocity,
            spin,
        })
        .0
    }

    /// An uninterrupted flight has the same landing point at its next
    /// sample. Stop reusing it at ground contact, where the allowance of
    /// one future bounce starts over, or if the solver ran out of ticks.
    pub fn update_landing_cache(&mut self) {
        if self.position.z <= 0.1 || self.current_owner.is_some() {
            self.landing_forecast = None;
            self.cached_landing_position = self.position;
            return;
        }
        let mut sample = FlightSample {
            position: self.position,
            velocity: self.velocity,
            spin: self.spin,
        };
        let (landing, complete) = match &self.landing_forecast {
            Some(forecast) if forecast.expected == sample => (forecast.landing, true),
            _ => Self::project_landing(sample),
        };
        self.cached_landing_position = self.bounded_landing(landing);
        self.landing_forecast = complete.then(|| {
            sample.advance();
            LandingForecast {
                expected: sample,
                landing,
            }
        });
    }

    fn project_landing(mut sample: FlightSample) -> (Vector3<f32>, bool) {
        /// Long enough for the highest ball in football and its bounce.
        const MAX_TICKS: u32 = 900;
        let mut bounced = false;
        for _ in 0..MAX_TICKS {
            let p = sample.position;
            if p.z <= 0.0 && sample.velocity.z < 0.0 {
                if bounced {
                    return (Vector3::new(p.x, p.y, 0.0), true);
                }
                bounced = true;
                sample.position.z = 0.0;
                Self::bounce_on_turf(&mut sample.velocity, &mut sample.spin);
            }
            if p.z <= 0.0 && sample.velocity.z <= 0.0 {
                return (Vector3::new(p.x, p.y, 0.0), true);
            }
            sample.advance();
        }
        (
            Vector3::new(sample.position.x, sample.position.y, 0.0),
            false,
        )
    }

    /// **Where a ball in flight really crosses the plane `x = plane_x`**,
    /// as `(y, z, ticks)`.
    ///
    /// Integrates the same drag-then-gravity-then-step sequence
    /// `update_velocity` and `apply_movement` run, for the same reason
    /// [`Self::ballistic_range`] does: the closed-form answer assumes the
    /// ball keeps its launch speed all the way to the line, and it does
    /// not.
    ///
    /// # Why the two axes are not equally wrong
    ///
    /// Drag is isotropic, so `x` and `y` decay together and the ratio
    /// `vy/vx` — hence the crossing **y** — survives a drag-free
    /// projection intact. The crossing **z** does not: gravity is not
    /// proportional to velocity, so a flight that really takes longer than
    /// `dx / vx` drops further than the closed form says. Measured over
    /// 250 matches before this existed, `ShotTarget::goal_line_z` ran
    /// **+0.37 m high** (1.42 predicted against the ball's own 1.05), and
    /// `KeeperShotDive::should_launch` refuses to move for anything above
    /// `GOAL_HEIGHT + CROSSBAR_MARGIN` — so **2.8% of every on-frame
    /// arrival was a shot the keeper wrote off as going over that came in
    /// under the bar**, and he wrote it off by standing still, which no
    /// save counter can see. That is the "he doesn't go for long shots"
    /// half of the report.
    ///
    /// Returns `None` when the ball is not travelling toward that plane.
    /// A ball that reaches the turf first keeps going along it — drag and
    /// [`GROUND_FRICTION`] both, the way the physics does — because a low
    /// driven shot that skips once still arrives, on the deck, which is
    /// exactly what the caller needs to be told.
    pub fn ballistic_crossing(
        from: Vector3<f32>,
        velocity: Vector3<f32>,
        spin: Vector3<f32>,
        plane_x: f32,
    ) -> Option<(f32, f32, f32)> {
        /// A shot is in the air for well under a second; 400 ticks is four
        /// of them and a hard stop on a ball that is barely moving.
        const MAX_TICKS: u32 = 400;
        let toward = (plane_x - from.x).signum();
        if velocity.x * toward <= 1.0e-3 {
            return None;
        }
        let mut v = velocity;
        let mut p = from;
        let mut s = spin;
        for tick in 0..MAX_TICKS {
            // ── The same sequence `Ball::update_velocity` runs, in the
            // same order. Every branch here mirrors one there, and the
            // pairing is pinned by
            // `the_crossing_solver_agrees_with_the_physics_it_inverts`.
            //
            // From the deck an upward strike is already in flight.
            if p.z <= 0.0 && v.z < 0.0 {
                p.z = 0.0;
                Self::bounce_on_turf(&mut v, &mut s);
            }
            let rolling = p.z <= 0.0 && v.z <= 0.0;
            if rolling {
                v.x -= GROUND_FRICTION * v.x;
                v.y -= GROUND_FRICTION * v.y;
                if v.z <= 0.0 {
                    v.z = 0.0;
                    p.z = 0.0;
                }
            } else {
                let speed = Self::flight_speed(v);
                if speed > AIR_DRAG_FLOOR {
                    let decay = AIR_DRAG_PER_TICK * speed;
                    v -= decay * v;
                }
                v.z -= GRAVITY_PER_TICK;
                // ⚠ MAGNUS TOO. It is the only force here not parallel to
                // travel, and on a shot it is not a rounding term — the
                // sidespin term is solved so that the bend is worth the
                // whole `curl_units` the launch line was offset by.
                // `ballistic_range` ignores spin deliberately, because it
                // solves for an unspun clearance; a projection of a REAL
                // ball in flight cannot.
                v += SpinModel::magnus_accel(s, v);
                s = SpinModel::decayed(s);
            }
            let previous = p;
            p += v;
            if p.z < 0.0 {
                p.z = 0.0;
            }
            if (p.x - plane_x) * toward >= 0.0 {
                // Land it ON the plane rather than at the end of the tick
                // that overshot it: at 2.6 u/tick a whole tick is 33 cm of
                // y and the wedge is scored in centimetres.
                let span = p.x - previous.x;
                let share = if span.abs() > 1.0e-6 {
                    ((plane_x - previous.x) / span).clamp(0.0, 1.0)
                } else {
                    1.0
                };
                return Some((
                    previous.y + (p.y - previous.y) * share,
                    (previous.z + (p.z - previous.z) * share).max(0.0),
                    tick as f32 + share,
                ));
            }
            if v.x * toward <= 1.0e-3 {
                // It has died before the line — there is no crossing.
                return None;
            }
        }
        None
    }
}

#[cfg(test)]
mod ballistic_solver_tests {
    use super::*;

    /// A punt-shaped ball: 20 m apex, struck from a keeper's chest.
    const PUNT_APEX: f32 = 20.0;
    const HAND_HEIGHT: f32 = 1.15;

    /// The whole reason the solver exists. `distance / hang_ticks` is the
    /// drag-free answer every ballistic site in the engine used, and the
    /// ball is not drag-free — so the ball landed a quarter short of every
    /// aim point.
    #[test]
    fn ignoring_air_drag_lands_the_ball_a_quarter_short() {
        let vertical = Ball::launch_speed_for_apex(PUNT_APEX);
        let hang = Ball::hang_ticks(vertical);
        // What the old solver would fire to "cover 404u in the hang time".
        let naive_horizontal = 404.0 / hang;
        let actually_travelled = Ball::ballistic_range(naive_horizontal, vertical, HAND_HEIGHT);
        assert!(
            actually_travelled < 404.0 * 0.80,
            "drag-free solve should fall well short, travelled {actually_travelled}u of 404u"
        );
    }

    #[test]
    fn solved_launch_lands_where_it_was_aimed() {
        let vertical = Ball::launch_speed_for_apex(PUNT_APEX);
        for range in [200.0f32, 340.0, 480.0, 540.0] {
            let horizontal = Ball::launch_for_range(range, vertical, HAND_HEIGHT);
            let landed = Ball::ballistic_range(horizontal, vertical, HAND_HEIGHT);
            assert!(
                (landed - range).abs() < 4.0,
                "aimed {range}u, landed {landed}u"
            );
        }
    }

    #[test]
    fn a_range_beyond_any_human_leg_saturates_instead_of_solving_a_rocket() {
        let vertical = Ball::launch_speed_for_apex(PUNT_APEX);
        let horizontal = Ball::launch_for_range(5_000.0, vertical, HAND_HEIGHT);
        assert!(
            horizontal <= Ball::MAX_BALLISTIC_HORIZONTAL,
            "solver must not exceed its own bracket, got {horizontal}"
        );
    }

    /// The solver and the physics are two descriptions of one flight. If
    /// they can disagree, every aim point in the engine is a guess — so
    /// fly a real `Ball` through `update_velocity` / `apply_movement` and
    /// require it to come down where the solver said it would.
    #[test]
    fn the_solver_agrees_with_the_physics_it_inverts() {
        let vertical = Ball::launch_speed_for_apex(PUNT_APEX);
        let horizontal = Ball::launch_for_range(480.0, vertical, HAND_HEIGHT);

        let mut ball = Ball::with_coord(840.0, 545.0);
        ball.position = Vector3::new(100.0, 272.0, HAND_HEIGHT);
        ball.velocity = Vector3::new(horizontal, 0.0, vertical);
        ball.spin = Vector3::zeros();

        let start_x = ball.position.x;
        let mut flown = 0.0;
        for _ in 0..900 {
            ball.update_velocity();
            ball.apply_movement();
            if ball.position.z <= 0.0 {
                flown = ball.position.x - start_x;
                break;
            }
        }
        assert!(
            (flown - 480.0).abs() < 8.0,
            "solver promised 480u, the physics flew {flown}u"
        );
    }

    /// The same agreement test for [`Ball::ballistic_crossing`], on the
    /// axis that actually bit: a shot's height when it gets to the line.
    ///
    /// `ShotTarget::goal_line_z` is what every keeper height decision reads
    /// — the over-the-bar write-off in `KeeperShotDive::should_launch`, the
    /// same gate in `KeeperShotSave::roll`, and `PlayerMatchState::leap_apex`
    /// — and he acts on it by NOT MOVING, which no save counter can see. So
    /// the projection and the flight have to agree to centimetres.
    #[test]
    fn the_crossing_solver_agrees_with_the_physics_it_inverts() {
        // A shot's shape: struck hard and flat-ish from 25 m, aimed to
        // arrive high, and spinning — the case the closed form was worst
        // at and the one the report was about.
        // ⚠ Several of these are struck from `z == 0.0` on purpose. That
        // is what MOST shots in a real match look like — the ball is on
        // the deck and the strike gives it its vertical speed — and it is
        // the case a `z <= 0` rolling test silently destroys, by taking
        // the ground branch on tick one and zeroing the launch. Every
        // such shot then projects as arriving on the grass. Measured in a
        // real run while that was live: mean projected arrival 0.25 m
        // against the ball's own 1.00 m.
        for (launch_z, speed, rise, spin) in [
            (0.0f32, 2.6f32, 0.030f32, Vector3::zeros()),
            (0.0, 3.19, 0.033, Vector3::new(0.0, 0.0, -0.04)),
            (0.0, 2.87, 0.040, Vector3::new(0.0, 0.0, -0.44)),
            (0.0, 2.45, 0.126, Vector3::new(0.33, 0.41, -0.09)),
            (0.2, 2.0, 0.045, Vector3::zeros()),
            (0.62, 2.62, 0.114, Vector3::new(0.31, 0.44, 0.55)),
            (1.01, 3.01, 0.021, Vector3::new(0.0, 0.0, -0.32)),
            (0.0, 2.6, 0.030, Vector3::new(0.0, 0.0, 0.4)),
            (0.0, 2.6, 0.045, Vector3::new(0.0, -0.5, 0.0)),
            (0.0, 1.4, 0.060, Vector3::new(0.0, 0.3, 0.2)),
        ] {
            let from = Vector3::new(640.0, 272.0, launch_z);
            let velocity = Vector3::new(-speed, 0.15, rise);
            let plane_x = 440.0;

            let (y, z, ticks) = Ball::ballistic_crossing(from, velocity, spin, plane_x)
                .expect("a shot travelling at the plane has a crossing");

            let mut ball = Ball::with_coord(840.0, 545.0);
            ball.position = from;
            ball.velocity = velocity;
            ball.spin = spin;
            let mut flown = 0u32;
            let (mut real_y, mut real_z) = (f32::NAN, f32::NAN);
            for tick in 0..400 {
                let previous = ball.position;
                ball.update_velocity();
                ball.apply_movement();
                if ball.position.x <= plane_x {
                    let span = ball.position.x - previous.x;
                    let share = if span.abs() > 1.0e-6 {
                        ((plane_x - previous.x) / span).clamp(0.0, 1.0)
                    } else {
                        1.0
                    };
                    real_y = previous.y + (ball.position.y - previous.y) * share;
                    real_z = previous.z + (ball.position.z - previous.z) * share;
                    flown = tick;
                    break;
                }
            }
            assert!(
                real_z.is_finite(),
                "the physics never reached the plane (speed {speed}, rise {rise})"
            );
            assert!(
                (z - real_z).abs() < 0.12,
                "height: solver {z:.3} m, physics {real_z:.3} m \
                 (speed {speed}, rise {rise}, spin {spin:?}, {ticks:.1} vs {flown} ticks)"
            );
            assert!(
                (y - real_y).abs() < 2.0,
                "across: solver {y:.2}u, physics {real_y:.2}u (speed {speed}, spin {spin:?})"
            );
        }
    }
    /// Struck from the hands the ball gets a free fall the same kick off
    /// the deck has to buy back, so a punt out-carries a goal kick.
    #[test]
    fn a_ball_struck_from_the_hands_carries_further_than_one_off_the_floor() {
        let vertical = Ball::launch_speed_for_apex(PUNT_APEX);
        let from_hands = Ball::ballistic_range(1.6, vertical, HAND_HEIGHT);
        let off_the_deck = Ball::ballistic_range(1.6, vertical, 0.0);
        assert!(
            from_hands > off_the_deck,
            "hands {from_hands}u vs deck {off_the_deck}u"
        );
    }
}
