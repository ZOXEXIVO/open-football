use super::distances::TackleEngagement;
use crate::r#match::player::strategies::shared::passing::FlankPlay;
use crate::r#match::{
    GameTickContext, MatchPlayer, MatchPlayerLite, MovementEffort, StateProcessingContext,
    SteeringBehavior,
};
use nalgebra::Vector3;
use std::env::var;

/// Where a man closing the ball carrier stands: a stride off him,
/// goal-side, across the line from the carrier to the danger in our box,
/// leaning toward the carrier's run only as far as that run is a threat.
///
/// The goal centre alone is the wrong reference near the byline. From
/// the corner of the box its line runs along the goal line, where neither
/// a cross nor a cutback goes, so a closer aimed there was stood between
/// the winger and the byline and every delivery went past him. Through
/// the middle the goal, the runners and the run all lie ahead, and the
/// point is the goal-side jockey it always was.
#[derive(Debug, Clone, Copy)]
pub struct ClosingPoint {
    carrier: Vector3<f32>,
    carrier_velocity: Vector3<f32>,
    own_goal: Vector3<f32>,
    /// The carrier's top speed over the closer's — a ratio, so equally
    /// matched men read the same at every level.
    race: f32,
    field_width: f32,
    field_height: f32,
}

impl ClosingPoint {
    /// Two players can approach each other at twice running speed. Start
    /// braking while there is still room to meet the carrier, preserving
    /// the lateral step across his path. A chase from behind is unaffected.
    pub(crate) fn contain(
        player: &MatchPlayer,
        tick: &GameTickContext,
        desired: Vector3<f32>,
        cap: f32,
        minute: u32,
    ) -> Vector3<f32> {
        if !player.state.is_challenging() || tick.ball.restarting_team.is_some() {
            return desired;
        }
        let Some(id) = tick.ball.controlled_by.filter(|&id| {
            tick.ball.current_owner == Some(id)
                && tick
                    .roster
                    .get(id)
                    .is_some_and(|p| p.team_id != player.team_id)
        }) else {
            return desired;
        };
        let players = &tick.positions.players;
        let gap = players.position(id) - player.position;
        let distance = gap.norm();
        if !(0.01..80.0).contains(&distance) {
            return desired;
        }
        let axis = gap / distance;
        let incoming = -players.velocity(id).dot(&axis);
        if incoming < 0.0 {
            return Self::round_carrier(gap, players.velocity(id), desired, cap);
        }
        // A head-on close can require turning through a stop, so use
        // the smaller of the two stride budgets, per two simulation ticks.
        let budget = MovementEffort::challenge_budget(player, minute, true);
        let room = (distance - Self::STAND_OFF).max(0.0);
        let approach = (budget * room).sqrt() - incoming;
        let stride = desired.cap_magnitude(cap);
        stride - axis * (stride.dot(&axis) - approach).max(0.0)
    }

    /// Once the presser catches the runner, aiming through his back
    /// just matches his pace. Approach the nearer shoulder instead.
    fn round_carrier(
        gap: Vector3<f32>,
        run: Vector3<f32>,
        desired: Vector3<f32>,
        cap: f32,
    ) -> Vector3<f32> {
        if gap.norm_squared() > TackleEngagement::COMMIT.powi(2)
            || run.norm_squared() < 0.12_f32.powi(2)
        {
            return desired;
        }
        let along = run.normalize();
        let across = Vector3::new(-along.y, along.x, 0.0);
        let offset = -gap.dot(&across);
        let width = 6.0;
        if offset.abs() >= width || desired.dot(&along) <= 0.0 {
            return desired;
        }
        // Aim to be three quarters of a metre wide in a quarter second.
        let side = across * offset.signum();
        let lateral = (width - offset.abs()) / 25.0;
        let stride = desired.cap_magnitude(cap);
        (stride + side * (lateral - stride.dot(&side)).max(0.0)).cap_magnitude(cap)
    }

    /// The jockey distance (~1 m), inside the charge-down window and
    /// short of [`TackleEngagement::COMMIT`], so the challenge cadence
    /// still sees a man in range.
    pub const STAND_OFF: f32 = TackleEngagement::CONTACT * 0.8;

    /// How far off the carrier the closer stands. `OF_CLOSE_STAND_OFF`
    /// overrides for titration.
    ///
    /// **Measured, not chosen** (`stats 300 14 14`, always across the
    /// line): 8u → goals 2.70, tackles 9.8 a team, corners 5.7; 16u →
    /// goals 3.42, tackles 8.3, successful pressures 12.0 → 9.6, corners
    /// 6.9. Two metres off is a press that never arrives, everywhere on
    /// the pitch, so the corners it buys are paid for in goals.
    pub fn stand_off() -> f32 {
        use std::sync::OnceLock;
        static V: OnceLock<f32> = OnceLock::new();
        *V.get_or_init(|| Self::titrated("OF_CLOSE_STAND_OFF", Self::STAND_OFF))
    }

    /// Grass ahead of the carrier at which his run is fully a threat
    /// (~10 m, twice the room the crosser reads for his own run).
    /// `OF_CLOSE_ROOM_SCALE` overrides for titration. Taking the run
    /// weight to zero (always across) moved the closer onto the line on
    /// 19% of struck deliveries against 17%, and cross blocks and corners
    /// not at all, so the run keeps its weight.
    fn room_scale() -> f32 {
        use std::sync::OnceLock;
        static V: OnceLock<f32> = OnceLock::new();
        *V.get_or_init(|| Self::titrated("OF_CLOSE_ROOM_SCALE", 80.0))
    }

    /// How fast a pace edge fills the run weight: with the grass there,
    /// a carrier 20% quicker than his closer takes it all.
    /// `OF_CLOSE_RACE_GAIN` overrides for titration.
    fn race_gain() -> f32 {
        use std::sync::OnceLock;
        static V: OnceLock<f32> = OnceLock::new();
        *V.get_or_init(|| Self::titrated("OF_CLOSE_RACE_GAIN", 2.5))
    }

    fn titrated(key: &str, default: f32) -> f32 {
        var(key)
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(default)
    }
    /// Carrier speed, u/tick, below which the run he threatens is the
    /// straight line at the goal line rather than his heading.
    const HEADING_SPEED: f32 = 0.05;

    pub fn new(
        carrier: Vector3<f32>,
        carrier_velocity: Vector3<f32>,
        own_goal: Vector3<f32>,
        carrier_speed: f32,
        closer_speed: f32,
        field_width: f32,
        field_height: f32,
    ) -> Self {
        ClosingPoint {
            carrier,
            carrier_velocity,
            own_goal,
            race: carrier_speed / closer_speed.max(1.0e-3),
            field_width,
            field_height,
        }
    }

    /// The pursuit every tackling state uses: close the opponent on the
    /// ball, aiming where he will be rather than where he is now.
    pub fn pursuit(ctx: &StateProcessingContext) -> Option<Vector3<f32>> {
        let carrier = ctx.players().opponents().with_ball().next()?;
        Some(
            SteeringBehavior::Pursuit {
                target: Self::for_carrier(ctx, &carrier),
                target_velocity: Vector3::zeros(),
            }
            .calculate(ctx.player)
            .velocity,
        )
    }

    /// The lane to protect right now. It does not depend on the
    /// distance the closer still has to travel.
    pub fn for_carrier(ctx: &StateProcessingContext, carrier: &MatchPlayerLite) -> Vector3<f32> {
        Self::target(ctx, carrier, false)
    }

    /// Once the presser has read a pass, close the receiving lane from
    /// the goal side. Interceptors and the elected chaser have their own
    /// earlier decisions for a ball they can actually win on the way.
    pub fn press_reception(ctx: &StateProcessingContext) -> Option<Vector3<f32>> {
        let tick = ctx.tick_context;
        let end = tick.chase.path_end()?;
        if tick.ball.is_owned
            || tick.ball.pass_target != Some(end.receiver)
            || tick.positions.players.side(end.receiver)? == ctx.player.side?
            || !tick.chase.may_go(ctx.player.id)
        {
            return None;
        }
        let target = Self::goal_side(ctx, end.point, Self::STAND_OFF);
        Some(
            SteeringBehavior::Arrive {
                target,
                slowing_distance: TackleEngagement::COMMIT,
            }
            .calculate(ctx.player)
            .velocity,
        )
    }

    pub fn pressing(ctx: &StateProcessingContext, carrier: &MatchPlayerLite) -> Vector3<f32> {
        Self::target(ctx, carrier, true)
    }

    fn target(ctx: &StateProcessingContext, carrier: &MatchPlayerLite, lead: bool) -> Vector3<f32> {
        let players = &ctx.tick_context.positions.players;
        let own_goal = ctx.ball().direction_to_own_goal();
        let closing = Self::new(
            carrier.position,
            players.velocity(carrier.id),
            own_goal,
            players.max_speed(carrier.id),
            players.max_speed(ctx.player.id),
            ctx.context.field_size.width as f32,
            ctx.context.field_size.height as f32,
        );
        let point = closing.point(
            ctx.players()
                .opponents()
                .nearby_at(own_goal, FlankPlay::BOX_RANGE)
                .filter(|mate| mate.id != carrier.id)
                .map(|mate| mate.position),
        );
        if lead {
            closing.meet_run(point, ctx.player.position, players.max_speed(ctx.player.id))
        } else {
            point
        }
    }

    /// Pursuit's short prediction smooths a moving target over a few ticks.
    /// Coming across a forward run also needs a lead over the time it
    /// takes to close the gap. Fade it out inside the challenge window.
    fn meet_run(&self, point: Vector3<f32>, from: Vector3<f32>, speed: f32) -> Vector3<f32> {
        let v = self.carrier_velocity;
        if v.x * (self.own_goal.x - self.carrier.x) <= 0.0 {
            return point;
        }
        let gap = (self.carrier - from).xy().norm() - TackleEngagement::COMMIT;
        let ticks = (0.85 * gap / speed.max(0.01)).clamp(0.0, 120.0);
        // Near a byline preserve the lane across the delivery. Predict
        // only over grass the carrier can use before he runs out of room.
        let Some(heading) = v.try_normalize(0.001) else {
            return point;
        };
        let runway = (self.grass_along(heading) - TackleEngagement::DISENGAGE).max(0.0);
        point + (v * ticks).cap_magnitude(runway)
    }

    /// The point, given where the carrier's team-mates in our box stand.
    pub fn point(&self, box_mates: impl Iterator<Item = Vector3<f32>>) -> Vector3<f32> {
        let to_box = self.box_dir(box_mates);
        let run = self.run_dir();
        let weight = self.run_weight(run);
        let heading = ((1.0 - weight) * to_box + weight * run)
            .try_normalize(1.0e-4)
            .unwrap_or(to_box);
        self.carrier + heading * Self::stand_off()
    }

    /// Mean bearing from the carrier to our goal and to each of his
    /// team-mates in our box. Bearings rather than offsets, so a runner
    /// at the far post pulls no harder than one at the near post.
    fn box_dir(&self, box_mates: impl Iterator<Item = Vector3<f32>>) -> Vector3<f32> {
        let to_goal = self.bearing(self.own_goal);
        box_mates
            .fold(to_goal, |sum, mate| sum + self.bearing(mate))
            .try_normalize(1.0e-4)
            .unwrap_or(to_goal)
    }

    /// The run he threatens: his heading, falling back to the straight
    /// line at our goal line as he slows to a stand.
    fn run_dir(&self) -> Vector3<f32> {
        let at_goal_line = Vector3::new((self.own_goal.x - self.carrier.x).signum(), 0.0, 0.0);
        let heading = self.carrier_velocity + at_goal_line * Self::HEADING_SPEED;
        Vector3::new(heading.x, heading.y, 0.0)
            .try_normalize(1.0e-6)
            .unwrap_or(at_goal_line)
    }

    /// 0 stands the closer fully across the line to the box, 1 fully on
    /// the run: the grass the carrier has along it, times his pace edge.
    fn run_weight(&self, run: Vector3<f32>) -> f32 {
        let room = (self.grass_along(run) / Self::room_scale()).clamp(0.0, 1.0);
        let edge = (0.5 + Self::race_gain() * (self.race - 1.0)).clamp(0.0, 1.0);
        room * edge
    }

    /// Grass ahead of the carrier along `heading` before he runs out of
    /// pitch at a goal line or a touchline.
    fn grass_along(&self, heading: Vector3<f32>) -> f32 {
        let exit = |at: f32, step: f32, edge: f32| {
            if step > 1.0e-6 {
                (edge - at) / step
            } else if step < -1.0e-6 {
                -at / step
            } else {
                f32::INFINITY
            }
        };
        exit(self.carrier.x, heading.x, self.field_width)
            .min(exit(self.carrier.y, heading.y, self.field_height))
            .max(0.0)
    }

    fn bearing(&self, to: Vector3<f32>) -> Vector3<f32> {
        Vector3::new(to.x - self.carrier.x, to.y - self.carrier.y, 0.0)
            .try_normalize(1.0e-3)
            .unwrap_or_else(Vector3::zeros)
    }

    /// The `OF_CROSS_LINE_OFF` control arm: a point on the carrier's line
    /// to the goal centre, `stand_off` toward it, as every closer aimed
    /// before this rule.
    pub fn goal_side(
        ctx: &StateProcessingContext,
        carrier: Vector3<f32>,
        stand_off: f32,
    ) -> Vector3<f32> {
        let to_goal = (ctx.ball().direction_to_own_goal() - carrier)
            .try_normalize(0.01)
            .unwrap_or_else(|| Vector3::new(1.0, 0.0, 0.0));
        carrier + to_goal * stand_off
    }
}

/// Holding a position that is itself moving.
///
/// # Why this exists
///
/// `DefenderCoveringState` and `DefenderGuardingState` both end their
/// steering with a special case for "I have arrived", and both wrote it
/// as `opponent_velocity * 0.4` / `* 0.5` — travel the way my man is
/// travelling, at half his speed.
///
/// That is a defender being left behind, by construction. Whatever gap he
/// had at the moment he arrived grows at half the carrier's speed for as
/// long as he holds the point, and no amount of arriving correctly
/// survives it. It is also, exactly, the thing reported from the viewer:
/// *"they run parallel to the movement and don't try to take the ball"* —
/// written into two states as their terminal behaviour.
///
/// A man holding station on a moving one matches his velocity and
/// corrects whatever error is left. The correction is a gain on the error
/// itself, so it vanishes as he settles and there is no distance at which
/// his velocity changes character; the engine-wide speed clamp is the
/// only ceiling it needs.
pub struct StationKeeping;

impl StationKeeping {
    /// How hard the residual error is corrected, per tick.
    ///
    /// The error here is bounded by the states' own 2u arrival radius, so
    /// this contributes at most 0.3 u/tick — the same order as a
    /// defender's top speed (0.36-0.63) and therefore able to close the
    /// last stride, while being negligible once he is on the point.
    const GAIN: f32 = 0.15;

    /// The velocity that keeps a defender on a point moving with `man`.
    /// `error` is the vector from the defender to where he wants to be.
    pub fn hold(man_velocity: Vector3<f32>, error: Vector3<f32>) -> Vector3<f32> {
        man_velocity + error * Self::GAIN
    }

    /// Match the runner's velocity and close only as fast as the marker
    /// can brake relative to him. The budget is per two simulation ticks,
    /// so the stopping speed squared is budget times remaining distance.
    pub fn track_runner(
        ctx: &StateProcessingContext,
        minute: u32,
        man_velocity: Vector3<f32>,
        error: Vector3<f32>,
    ) -> Vector3<f32> {
        let brake = MovementEffort::accel_budget(ctx.player, minute, false);
        let closing = (error * Self::GAIN).cap_magnitude((brake * error.norm()).sqrt());
        (man_velocity + closing).cap_magnitude(ctx.player.max_speed_with_condition_cached())
    }
}

#[cfg(test)]
mod tests {
    use super::ClosingPoint;
    use nalgebra::Vector3;
    use std::iter::empty;

    const W: f32 = 840.0;
    const H: f32 = 545.0;

    /// Defending the right-hand goal, against a carrier attacking it.
    fn goal() -> Vector3<f32> {
        Vector3::new(W, H * 0.5, 0.0)
    }

    fn runners() -> [Vector3<f32>; 2] {
        [
            Vector3::new(790.0, 262.0, 0.0),
            Vector3::new(812.0, 290.0, 0.0),
        ]
    }

    fn closing(carrier: Vector3<f32>, velocity: Vector3<f32>, race: f32) -> ClosingPoint {
        ClosingPoint::new(carrier, velocity, goal(), 0.5 * race, 0.5, W, H)
    }

    fn heading(point: Vector3<f32>, from: Vector3<f32>) -> Vector3<f32> {
        (point - from).normalize()
    }

    #[test]
    fn a_pursuer_takes_the_near_shoulder_when_he_catches_the_runner() {
        for direction in [-1.0, 1.0] {
            let run = Vector3::x() * (direction * 0.45);
            let sprint = Vector3::x() * (direction * 0.55);
            for side in [-1.0, 1.0] {
                let gap = Vector3::new(5.0 * direction, side, 0.0);
                let aim = ClosingPoint::round_carrier(gap, run, sprint, 0.55);
                assert!(aim.y * side < 0.0 && aim.x * direction > 0.45);
                assert!(aim.norm() <= 0.5501);
                assert_eq!(
                    ClosingPoint::round_carrier(gap * 6.0, run, sprint, 0.55),
                    sprint
                );
            }
        }
    }

    #[test]
    fn at_the_byline_he_stands_across_the_line_to_the_box_whatever_the_race() {
        let carrier = Vector3::new(838.0, 455.0, 0.0);
        let running_at_it = Vector3::new(0.5, 0.0, 0.0);
        let to_box = closing(carrier, running_at_it, 1.0).box_dir(runners().into_iter());
        for race in [0.8, 1.0, 1.5] {
            let point = closing(carrier, running_at_it, race).point(runners().into_iter());
            let lean = heading(point, carrier).dot(&to_box);
            assert!(
                lean > 0.995,
                "race {race}: the closer leans off the line to the box ({lean})"
            );
            assert!(
                point.y < carrier.y,
                "race {race}: the closer is not inside the winger"
            );
        }
    }

    #[test]
    fn with_grass_ahead_a_quicker_carrier_pulls_him_toward_the_run() {
        let carrier = Vector3::new(700.0, 470.0, 0.0);
        let down_the_line = Vector3::new(0.5, 0.0, 0.0);
        let run = Vector3::new(1.0, 0.0, 0.0);
        let toward_run = |race: f32| {
            let point = closing(carrier, down_the_line, race).point(runners().into_iter());
            heading(point, carrier).dot(&run)
        };
        assert!(
            toward_run(1.2) > toward_run(0.9) + 0.05,
            "quick {} vs slow {}",
            toward_run(1.2),
            toward_run(0.9)
        );
    }

    #[test]
    fn through_the_middle_he_stands_goal_side_on_the_line_to_goal() {
        let carrier = Vector3::new(600.0, H * 0.5, 0.0);
        let at_goal = Vector3::new(0.5, 0.0, 0.0);
        let level_runners = [
            Vector3::new(780.0, H * 0.5 - 25.0, 0.0),
            Vector3::new(780.0, H * 0.5 + 25.0, 0.0),
        ];
        let point = closing(carrier, at_goal, 1.1).point(level_runners.into_iter());
        assert!(
            (point.y - carrier.y).abs() < 1.0e-3,
            "lateral shift {}",
            point.y - carrier.y
        );
        assert!(
            (point.x - carrier.x - ClosingPoint::stand_off()).abs() < 1.0e-3,
            "not a stand-off goal-side: {point:?}"
        );
    }

    #[test]
    fn with_nobody_in_the_box_he_stands_on_the_line_to_goal() {
        let carrier = Vector3::new(740.0, 120.0, 0.0);
        let standing = Vector3::zeros();
        let point = closing(carrier, standing, 0.9).point(empty());
        let to_goal = heading(goal(), carrier);
        let run = Vector3::new(1.0, 0.0, 0.0);
        let along = heading(point, carrier);
        assert!(
            along.dot(&to_goal) > 0.9 && along.dot(&run) > 0.0,
            "{along:?}"
        );
    }

    #[test]
    fn equally_matched_men_read_the_same_at_any_speed() {
        let carrier = Vector3::new(700.0, 470.0, 0.0);
        let velocity = Vector3::new(0.4, 0.05, 0.0);
        let slow = ClosingPoint::new(carrier, velocity, goal(), 0.40, 0.40, W, H);
        let fast = ClosingPoint::new(carrier, velocity, goal(), 0.62, 0.62, W, H);
        let (a, b) = (
            slow.point(runners().into_iter()),
            fast.point(runners().into_iter()),
        );
        assert!((a - b).norm() < 1.0e-4, "{a:?} vs {b:?}");
    }

    #[test]
    fn the_point_is_a_stand_off_from_the_carrier() {
        let carrier = Vector3::new(650.0, 400.0, 0.0);
        let point =
            closing(carrier, Vector3::new(0.3, -0.2, 0.0), 1.05).point(runners().into_iter());
        assert!(((point - carrier).norm() - ClosingPoint::stand_off()).abs() < 1.0e-3);
    }
}
