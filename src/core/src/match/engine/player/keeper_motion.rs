//! Horizontal units are eighths of a metre per 10 ms tick. A request survives
//! a light tick, but steering and braking advance on the physics clock.
mod flight;
mod low;
use crate::club::player::skills::GoalkeeperSpeedContext;
use crate::r#match::engine::ball::ball::frame::GoalFrame;
use crate::r#match::engine::ball::ball::{BallRoll, LOOSE_CLAIM_DISTANCE};
use crate::r#match::engine::goal::GOAL_WIDTH;
use crate::r#match::goalkeepers::states::shared::{
    KeeperAerialClaim, KeeperDelivery, KeeperFeetDecision, KeeperOneOnOne, KeeperRestPosition,
    KeeperSetPieceStance, KeeperSetPosition, KeeperSweepLimit,
};
use crate::r#match::goalkeepers::states::state::GoalkeeperState;
use crate::r#match::player::state::PlayerState;
use crate::r#match::player::strategies::players::ops::goalkeeper_skill::GoalkeeperSkillProfile;
use crate::r#match::{Ball, MatchPlayer, PassOriginRestart, PlayerSide, StateProcessingContext};
pub use flight::{KeeperAction, KeeperActionKind};
pub(crate) use low::LowInterception;
use nalgebra::Vector3;

use serde::Serialize;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub enum KeeperIntent {
    #[default]
    Set,
    Retreat,
    Approach,
    Backing,
    Distribute,
    Recover,
}

#[derive(Clone, Copy, Debug)]
pub struct KeeperMotion {
    pub facing: Vector3<f32>,
    pub support: i8,
    pub intent: KeeperIntent,
    pub now: u64,
    pub action: Option<KeeperAction>,
    /// Runner and depth when he planted. Written only on accepted footwork.
    pub(crate) stand_off: Option<(u32, f32)>,
    request: Option<Footwork>,
}

#[derive(Clone, Copy, Debug)]
struct Footwork {
    target: Option<Vector3<f32>>,
    velocity: Vector3<f32>,
    watch: Vector3<f32>,
    limit: f32,
    grip: f32,
    shot_step: bool,
}

#[derive(Clone, Copy)]
struct Stride {
    turn: f32,
    drive: f32,
    brake: f32,
}

impl Stride {
    fn of(player: &MatchPlayer) -> Self {
        let physical = &player.skills.physical;
        let fresh =
            0.65 + 0.35 * (player.player_attributes.condition as f32 / 10_000.0).clamp(0.0, 1.0);
        let agility = physical.agility.clamp(1.0, 20.0) * fresh;
        let power = physical.acceleration.clamp(1.0, 20.0) * fresh;
        Self {
            turn: 0.040 + 0.0028 * agility,
            drive: 0.005 + 0.00052 * power,
            brake: 0.008 + 0.00065 * agility,
        }
    }

    /// Time to turn, build speed and plant. The peak comes from the sum of
    /// the acceleration and stopping distances, capped by the running speed.
    fn arrival(
        &self,
        player: &MatchPlayer,
        delta: Vector3<f32>,
        reach: f32,
        cap: f32,
        deadline: f32,
    ) -> f32 {
        let distance = delta.norm();
        let gap = (distance - reach).max(0.0);
        if gap < 0.01 {
            return 0.0;
        }
        let axis = delta / distance;
        let speed = player.velocity.dot(&axis);
        let loss = (-speed).max(0.0) / self.brake;
        let initial = speed.max(0.0).min(cap);
        let gap = gap + 0.5 * loss * (-speed).max(0.0);
        let peak = ((2.0 * gap + initial * initial / self.drive)
            / (self.drive.recip() + self.brake.recip()))
        .sqrt()
        .min(cap)
        .max(initial);
        let build = (peak - initial) / self.drive;
        let brake = peak / self.brake;
        let cruise =
            (gap - 0.5 * ((initial + peak) * build + peak * brake)).max(0.0) / peak.max(0.01);
        // The meeting search only needs a yes/no answer. Even an instant
        // turn misses this sample, so skip the angle for unreachable points.
        if loss + build + cruise + brake > deadline {
            return f32::INFINITY;
        }
        let facing = player.keeper_motion.map_or(axis, |m| m.facing);
        let turn = facing.dot(&axis).clamp(-1.0, 1.0).acos() / self.turn;
        turn.max(loss) + build + cruise + brake
    }
}

impl KeeperMotion {
    const ROLL_HORIZON: f32 = 240.0;
    const RUN: f32 = 2.0 / 12.5;
    const SET: f32 = 4.0 / 12.5;

    pub fn new(side: PlayerSide) -> Self {
        Self {
            facing: Vector3::x() * side.forward_dir_x(),
            support: 1,
            intent: KeeperIntent::Set,
            now: 0,
            action: None,
            stand_off: None,
            request: None,
        }
    }

    pub(crate) fn launch_span(player: &MatchPlayer, ticks: f32) -> f32 {
        let cap = player.skills.goalkeeper_max_speed(
            player.player_attributes.condition,
            GoalkeeperSpeedContext::Explosive,
        );
        (ticks - 1.).clamp(0., 29.) * cap + 1.
    }

    pub(crate) fn arrival(player: &MatchPlayer, point: Vector3<f32>, reach: f32) -> f32 {
        let cap = player.skills.goalkeeper_max_speed(
            player.player_attributes.condition,
            GoalkeeperSpeedContext::Active,
        );
        Stride::of(player).arrival(
            player,
            Self::flat(point - player.position),
            reach,
            cap,
            f32::INFINITY,
        )
    }

    fn flat(mut v: Vector3<f32>) -> Vector3<f32> {
        v.z = 0.0;
        v
    }

    /// Intersect the actual decaying roll with the turn and plant time.
    pub(crate) fn meeting(ctx: &StateProcessingContext) -> Vector3<f32> {
        Self::ground_interception(ctx).0
    }

    /// Steering still needs an aim when a pass is beyond reach. A keeper
    /// deciding to leave goal also needs to know if he can make contact.
    pub(crate) fn ground_interception(ctx: &StateProcessingContext) -> (Vector3<f32>, bool) {
        let ball = &ctx.tick_context.positions.ball;
        let start = Self::flat(ball.position);
        let velocity = Self::flat(ball.velocity);
        let speed = velocity.norm();
        let Some(axis) = velocity.try_normalize(BallRoll::STOPPED) else {
            return (start, true);
        };
        let at = |t| start + axis * BallRoll::distance(speed, t);
        let player = ctx.player;
        let stride = Stride::of(player);
        let cap = player.skills.goalkeeper_max_speed(
            player.player_attributes.condition,
            GoalkeeperSpeedContext::Active,
        );
        // As he accelerates, the earliest possible touch can move just
        // outside his sweep limit. The ball may still roll into the area
        // he defends. Look for a later touch there before giving up.
        let defending = matches!(
            player.state,
            PlayerState::Goalkeeper(GoalkeeperState::TakeBall | GoalkeeperState::ComingOut)
        ) && !ctx.tick_context.ball.is_owned
            && ctx.tick_context.ball.pass_target != Some(player.id)
            && ctx.tick_context.ball.restart_taker.is_none();
        let limit = defending.then(|| GoalkeeperSkillProfile::from_ctx(ctx));
        let arrives = |when| {
            let point = at(when);
            let delta = Self::flat(point - player.position);
            stride.arrival(player, delta, LOOSE_CLAIM_DISTANCE, cap, when) <= when
                && limit
                    .as_ref()
                    .is_none_or(|prof| KeeperSweepLimit::covers(ctx, point, prof))
        };
        let mut lo = 0.0;
        // A fast pass may be within a stride for only a few ticks. Search up to
        // its closest point before considering a chase beyond the keeper.
        let along = (ctx.player.position - start).dot(&axis);
        let mut hi = if along > 0.0 {
            BallRoll::ticks_to(speed, along)
        } else {
            BallRoll::rest_ticks(speed)
        }
        .min(Self::ROLL_HORIZON);
        // Crossing deliveries can enter and leave reach before stopping.
        for n in 1..=8 {
            let when = hi * n as f32 / 8.0;
            if arrives(when) {
                hi = when;
                break;
            }
            lo = when;
        }
        // No sample was reachable. The last sample was hi itself, so
        // bisecting the now empty interval would just test it five times.
        if lo == hi {
            return (at(hi), hi >= BallRoll::rest_ticks(speed));
        }
        for _ in 0..5 {
            let mid = (lo + hi) * 0.5;
            if arrives(mid) {
                hi = mid;
            } else {
                lo = mid;
            }
        }
        (at(hi), true)
    }

    /// A keeper stranded beyond the near post needs to recover the
    /// shooting angle before he can set. Finish with the normal shuffle.
    fn recover_angle(ctx: &StateProcessingContext) -> Option<Vector3<f32>> {
        let ball = &ctx.tick_context.positions.ball;
        let goal = ctx.ball().direction_to_own_goal();
        let p = ctx.player;
        let returning = p.keeper_motion.is_some_and(|m| {
            m.intent == KeeperIntent::Retreat && m.request.is_some_and(|r| r.target.is_some())
        });
        if (!returning && (p.position.y - goal.y).abs() < 32.0)
            || KeeperSetPieceStance::pending(ctx).is_some()
        {
            return None;
        }
        let read = GoalkeeperSkillProfile::from_ctx(ctx).positioning;
        let point = KeeperSetPosition::guard_point(
            goal,
            KeeperRestPosition::anticipated(ball.position, ball.velocity, read),
            ctx.context.field_size.width as f32,
            read,
        );
        // Finish the running stride facing the retreat before turning
        // to watch the ball again. The last metre is a set shuffle.
        if returning && p.velocity.norm() > Self::SET {
            return Some(point);
        }
        let threshold = if returning { 8.0 } else { 28.0 };
        ((p.position.y - point.y).abs() > threshold).then_some(point)
    }

    /// Cover a ball rolling between the posts even when it started as a
    /// cross or its intended receiver has missed it. This only directs
    /// footwork. Contact, handling restrictions and shot credit are unchanged.
    pub(crate) fn goal_line_cover(ctx: &StateProcessingContext) -> Option<Vector3<f32>> {
        let flight = &ctx.tick_context.ball;
        if !matches!(
            ctx.player.state,
            PlayerState::Goalkeeper(
                GoalkeeperState::Standing
                    | GoalkeeperState::Walking
                    | GoalkeeperState::PreparingForSave
                    | GoalkeeperState::ReturningToGoal
                    | GoalkeeperState::ComingOut
                    | GoalkeeperState::TakeBall
            )
        ) {
            return None;
        }
        if flight.controlled_by.is_some()
            || flight.held_in_hands
            || flight.cached_shot_target.is_some()
            || flight.restart_taker.is_some()
            || flight.kickoff_taker.is_some()
            || flight
                .aerial_award_for
                .is_some_and(|id| id != ctx.player.id)
            || ctx.ball().blocked_from_recollecting()
            || KeeperDelivery::is_his(ctx)
        {
            return None;
        }
        let ball = &ctx.tick_context.positions.ball;
        let goal = ctx.ball().direction_to_own_goal();
        let depth = ball.position.x - goal.x;
        if let Some(point) = Self::cover_through_ball(ctx, goal, depth) {
            return Some(point);
        }
        if depth * ctx.player.side?.forward_dir_x() <= 0.0
            || depth.abs() > 176.0
            || ball.position.z > KeeperAerialClaim::MIN_HEIGHT
        {
            return None;
        }
        let (y, distance) = BallRoll::goal_crossing(ball.position, ball.velocity, goal)?;
        let backpass = match flight.deliberate_kick_by {
            Some((id, _)) if id == ctx.player.id => return None,
            Some((_, team)) => team == ctx.player.team_id,
            None => false,
        };
        let station = if backpass {
            // Stay at his depth to play a misplaced pass with his feet.
            (ctx.player.position.x - goal.x).abs().min(44.0)
        } else {
            // Leave aerial deliveries to the claim logic. Use the same
            // 2.4 second horizon as the ground interception search.
            let speed = ball.velocity.xy().norm();
            if ball.position.z > GoalFrame::BALL_RADIUS
                || ball.velocity.z > 0.0
                || distance > BallRoll::distance(speed, Self::ROLL_HORIZON)
                || KeeperSetPieceStance::pending(ctx).is_some()
            {
                return None;
            }
            // On an acute cross, shuffling at his current depth would take
            // him well outside the post. Take the shortest route to the
            // segment in front of goal, within the six-yard box.
            let line = Vector3::new(goal.x, y, 0.0);
            let axis = Self::flat(ball.velocity) / speed;
            let along = (line - ctx.player.position).dot(&axis);
            (along * axis.x.abs()).clamp(0.0, 44.0)
        };
        let fraction = (station / depth.abs()).min(0.85);
        Some(Vector3::new(
            goal.x + fraction * depth,
            y + fraction * (ball.position.y - y),
            0.0,
        ))
    }

    /// A keeper high off his line may have time to get across a diagonal
    /// pass but no time to retreat to the six-yard box. Start covering as
    /// it drops, taking the shortest route across its remaining path.
    fn cover_through_ball(
        ctx: &StateProcessingContext,
        goal: Vector3<f32>,
        depth: f32,
    ) -> Option<Vector3<f32>> {
        let ball = &ctx.tick_context.positions.ball;
        let keeper = ctx.player;
        let dir = keeper.side?.forward_dir_x();
        let station = (keeper.position.x - goal.x) * dir;
        let distance = depth * dir;
        let speed = -ball.velocity.x * dir;
        if station <= 44.0
            || distance <= 0.0
            || speed <= BallRoll::STOPPED
            || (ball.velocity.z > 0.0 && ball.position.z > KeeperAerialClaim::MIN_HEIGHT)
            || distance > speed * Self::ROLL_HORIZON
            || !ctx.ball().on_own_side()
            || ctx.tick_context.ball.pass_target.is_none()
            || ctx
                .tick_context
                .ball
                .deliberate_kick_by
                .is_some_and(|(_, team)| team == keeper.team_id)
            || KeeperSetPieceStance::pending(ctx).is_some()
        {
            return None;
        }
        let (y, z, _) = Ball::ballistic_crossing(ball.position, ball.velocity, ball.spin, goal.x)?;
        if !GoalFrame::holds(y - goal.y, z) {
            return None;
        }
        let line = Vector3::new(goal.x, y, 0.0);
        let path = Self::flat(ball.position) - line;
        let part = (keeper.position - line).dot(&path) / path.norm_squared();
        Some(line + path * part.clamp(0.0, 0.95))
    }

    /// Forward travel remaining if he starts braking now.
    pub(crate) fn stopping_depth(ctx: &StateProcessingContext, dir: f32) -> f32 {
        let v = (ctx.player.velocity.x * dir).max(0.0);
        let grip = (1.0 + ctx.context.conditions.acceleration).clamp(0.5, 1.5);
        v * v / (2.0 * Stride::of(ctx.player).brake * grip)
    }

    /// Give a teammate running back through the goalmouth room to turn.
    /// The ordinary resting tolerance can leave him level with the carrier
    /// by the time the ball comes loose. Cover the angle without claiming it.
    fn cover_teammate(ctx: &StateProcessingContext) -> Option<Vector3<f32>> {
        let ball = &ctx.tick_context.ball;
        let carrier = ball.controlled_by?;
        let side = ctx.player.side?;
        let dir = side.forward_dir_x();
        if carrier == ctx.player.id
            || ball.carry_velocity.x * dir >= -Self::RUN
            || ctx.tick_context.positions.players.side(carrier) != Some(side)
            || ball.restart_taker.is_some()
            || ball.kickoff_taker.is_some()
        {
            return None;
        }
        let goal = ctx.ball().direction_to_own_goal();
        let at = ctx.tick_context.positions.ball.position;
        // Only between the posts and closer than the penalty spot.
        if !(0.0..=88.0).contains(&((at.x - goal.x) * dir)) || (at.y - goal.y).abs() > GOAL_WIDTH {
            return None;
        }
        let read = GoalkeeperSkillProfile::from_ctx(ctx).positioning;
        let point = KeeperSetPosition::guard_point(
            goal,
            KeeperRestPosition::anticipated(at, ball.carry_velocity, read),
            ctx.context.field_size.width as f32,
            read,
        );
        ((point.x - ctx.player.position.x) * dir < 0.).then_some(point)
    }

    fn retreat_point(ctx: &StateProcessingContext, state: GoalkeeperState) -> Option<Vector3<f32>> {
        match state {
            GoalkeeperState::PreparingForSave => Self::recover_angle(ctx),
            GoalkeeperState::Standing | GoalkeeperState::Walking => Self::cover_teammate(ctx),
            GoalkeeperState::ReturningToGoal => {
                // After a sweep he may still be sprinting away from his goal.
                // Give the feet the recovery point so they brake immediately.
                // Moving up with play still uses ordinary positioning effort.
                let point = KeeperRestPosition::for_keeper(ctx);
                let excess = (ctx.player.position.x - point.x) * ctx.player.side?.forward_dir_x();
                (excess > KeeperRestPosition::SET_DEADZONE).then_some(point)
            }
            _ => None,
        }
    }

    /// Follow the actual first touch until the ball settles at his feet or
    /// reaches his hands. An assignment alone carries no control.
    fn reception(
        ctx: &StateProcessingContext,
        state: GoalkeeperState,
    ) -> Option<(KeeperIntent, Vector3<f32>)> {
        let player = ctx.player;
        let ball = &ctx.tick_context.ball;
        if ball.current_owner != Some(player.id)
            || ball.held_in_hands
            || state == GoalkeeperState::GettingUp
        {
            return None;
        }
        if ball.controlled_by != Some(player.id) {
            // His feet still need to meet the pass. A short shuffle puts
            // him in its lane even when he cannot turn and run in time.
            let point = Self::meeting(ctx);
            let intent = if (point - player.position).norm() < 10.0 {
                KeeperIntent::Set
            } else {
                KeeperIntent::Approach
            };
            return Some((intent, point));
        }
        let at = ctx.tick_context.positions.ball.position;
        match state {
            // The first touch is still rolling. Lead by the stopping
            // distance at its pace so he can keep up while braking.
            GoalkeeperState::TakeBall => {
                let v = Self::flat(ball.carry_velocity);
                let lead = v * (0.5 * v.norm() / Stride::of(player).brake);
                let profile = GoalkeeperSkillProfile::from_ctx(ctx);
                Some((
                    KeeperIntent::Approach,
                    KeeperSweepLimit::contain(ctx, at + lead, &profile),
                ))
            }
            // First-touch control starts outside scoop range. Finish the
            // last shuffle even if the ball has already stopped.
            GoalkeeperState::PickingUpBall => Some((KeeperIntent::Set, at)),
            GoalkeeperState::Distributing if KeeperFeetDecision::needs_step(ctx) => {
                let offset = Self::flat(at - player.position).cap_magnitude(Ball::AT_FEET);
                Some((KeeperIntent::Distribute, at - offset))
            }
            _ => None,
        }
    }

    fn destination(
        &mut self,
        ctx: &StateProcessingContext,
        velocity: Vector3<f32>,
    ) -> (KeeperIntent, Option<Vector3<f32>>) {
        let player = ctx.player;
        let ball = &ctx.tick_context.ball;
        if ball.restart_carrier == Some(player.id) {
            return (KeeperIntent::Approach, player.set_piece_station);
        }
        if ball.restart_taker == Some(player.id) {
            return if let Some(mark) = ball.restart_mark {
                (KeeperIntent::Backing, Some(mark))
            } else {
                (
                    KeeperIntent::Approach,
                    Some(ctx.tick_context.positions.ball.position),
                )
            };
        }
        let PlayerState::Goalkeeper(state) = player.state else {
            return (KeeperIntent::Set, None);
        };
        // A live strike supersedes the stand-off point of a duel. The
        // handler has already applied the reaction delay and step speed.
        if ball.cached_shot_target.is_some() && state != GoalkeeperState::GettingUp {
            return (KeeperIntent::Set, None);
        }
        // The general arrival tolerance lets him stand more than half
        // a metre off his line. Finish the shuffle to his penalty stance
        // with the same braking steps as a live positioning adjustment.
        if ball.pass_origin_restart == PassOriginRestart::Penalty
            && let Some(mark) = KeeperSetPieceStance::point(ctx)
        {
            return (KeeperIntent::Set, Some(mark));
        }
        if let Some((intent, point)) = Self::reception(ctx, state) {
            return (intent, Some(point));
        }
        if let Some(point) = Self::goal_line_cover(ctx) {
            return (KeeperIntent::Approach, Some(point));
        }
        if player.claim_intent.is_some()
            && let Some(a) = player.keeper_motion.and_then(|m| m.action)
            && !a.launched
            && !a.goes_down()
        {
            return (KeeperIntent::Approach, Some(Self::flat(a.target)));
        }
        if let Some(point) = Self::retreat_point(ctx, state) {
            return (KeeperIntent::Retreat, Some(point));
        }
        match state {
            GoalkeeperState::OneOnOne => {
                let (point, hold) =
                    KeeperOneOnOne::plan(ctx, &GoalkeeperSkillProfile::from_ctx(ctx));
                self.stand_off = hold;
                let watch = ctx.tick_context.positions.ball.position - player.position;
                // Short corrections across a dribbler's path are a set
                // shuffle. Keep watching him while he changes direction.
                let correction = point - player.position;
                let intent = if correction.norm_squared() <= 8.0 * 8.0 {
                    KeeperIntent::Set
                } else if correction.dot(&watch) < 0.0 {
                    KeeperIntent::Retreat
                } else {
                    KeeperIntent::Approach
                };
                (intent, Some(point))
            }
            GoalkeeperState::TakeBall
            | GoalkeeperState::ComingOut
            | GoalkeeperState::PickingUpBall
                if !ball.is_owned && ball.cached_shot_target.is_none() =>
            {
                let profile = GoalkeeperSkillProfile::from_ctx(ctx);
                let target = KeeperAerialClaim::assess(ctx)
                    .map_or_else(|| Self::meeting(ctx), |c| c.meeting_point);
                (
                    KeeperIntent::Approach,
                    Some(KeeperSweepLimit::contain(ctx, target, &profile)),
                )
            }
            GoalkeeperState::GettingUp => (KeeperIntent::Recover, None),
            GoalkeeperState::HoldingBall
            | GoalkeeperState::Throwing
            | GoalkeeperState::Distributing
            | GoalkeeperState::Kicking
            | GoalkeeperState::Clearing => (KeeperIntent::Distribute, None),
            _ if velocity.dot(&(ctx.tick_context.positions.ball.position - player.position))
                < 0.0 =>
            {
                (KeeperIntent::Retreat, None)
            }
            _ => (KeeperIntent::Set, None),
        }
    }

    pub(crate) fn request(
        mut self,
        ctx: &StateProcessingContext,
        velocity: Vector3<f32>,
        limit: f32,
    ) -> Self {
        self.now = ctx.context.total_match_time;
        if self.action.is_some_and(|a| a.flying()) {
            return self;
        }
        let velocity = if velocity.iter().all(|n| n.is_finite()) {
            Self::flat(velocity)
        } else {
            Vector3::zeros()
        };
        self.stand_off = None;
        let (intent, mut target) = self.destination(ctx, velocity);
        if self.intent == intent
            && intent == KeeperIntent::Approach
            && self.stand_off.is_none()
            && let Some(old) = self.request.and_then(|r| r.target)
            && target.is_some_and(|p| (p - old).norm_squared() < 1.0)
        {
            target = Some(old);
        }
        self.intent = intent;
        let shot = ctx.tick_context.ball.cached_shot_target.filter(|shot| {
            intent == KeeperIntent::Set && Some(shot.defending_side) == ctx.player.side
        });
        // Keep the chest square to the strike. Following the ball's bearing
        // all the way past the near shoulder turns a lateral save into a lunge.
        let ball = ctx.tick_context.positions.ball.position;
        let watch = match shot {
            Some(s)
                if s.save_rolled
                    || (ball.x - ctx.player.position.x) * s.defending_side.forward_dir_x()
                        <= 0. =>
            {
                self.facing
            }
            Some(s) => Self::flat(s.struck_from - ctx.player.position),
            None => Self::flat(ball - ctx.player.position),
        };
        let limit = match intent {
            KeeperIntent::Backing => limit.min(0.22),
            KeeperIntent::Retreat
                if target.is_some_and(|p| (p - ctx.player.position).norm() > 20.0)
                    && matches!(
                        ctx.player.state,
                        PlayerState::Goalkeeper(
                            GoalkeeperState::PreparingForSave | GoalkeeperState::ReturningToGoal
                        )
                    ) =>
            {
                ctx.player.skills.goalkeeper_max_speed(
                    ctx.player.player_attributes.condition,
                    GoalkeeperSpeedContext::Active,
                )
            }
            KeeperIntent::Set | KeeperIntent::Retreat
                if ctx.tick_context.ball.cached_shot_target.is_none()
                    && ctx.player.state
                        != PlayerState::Goalkeeper(GoalkeeperState::ReturningToGoal) =>
            {
                limit.min(Self::SET)
            }
            _ => limit,
        };
        self.request = Some(Footwork {
            target,
            velocity,
            watch,
            limit,
            grip: (1.0 + ctx.context.conditions.acceleration).clamp(0.5, 1.5),
            shot_step: shot.is_some(),
        });
        self
    }

    fn turn(&mut self, axis: Vector3<f32>, rate: f32) {
        let Some(axis) = axis.try_normalize(0.001) else {
            return;
        };
        let cross = self.facing.x * axis.y - self.facing.y * axis.x;
        let dot = self.facing.dot(&axis);
        let angle = if cross.abs() < 1e-4 && dot < 0.0 {
            rate * self.support as f32
        } else {
            cross.atan2(dot).clamp(-rate, rate)
        };
        if angle.abs() > 0.01 {
            self.support = if angle > 0.0 { 1 } else { -1 };
        }
        let (s, c) = angle.sin_cos();
        self.facing = Vector3::new(
            c * self.facing.x - s * self.facing.y,
            s * self.facing.x + c * self.facing.y,
            0.0,
        )
        .normalize();
    }

    /// Scale routine footwork with the threat. The keeper takes a step
    /// every 10 ms, so even half a dive's drive is a very sharp movement.
    /// Keep the full response for a shot, a claim or a specific recovery
    /// point, and allow him to brake a sprint before settling.
    fn positioning_effort(player: &MatchPlayer, request: Footwork) -> f32 {
        if request.shot_step || request.target.is_some() {
            return 1.0;
        }
        let close = match player.state {
            PlayerState::Goalkeeper(
                GoalkeeperState::Standing
                | GoalkeeperState::Walking
                | GoalkeeperState::ReturningToGoal,
            ) => 0.32,
            PlayerState::Goalkeeper(GoalkeeperState::PreparingForSave) => 1.0,
            _ => return 1.0,
        };
        if player.velocity.norm_squared() > Self::SET * Self::SET {
            return close;
        }
        // Ease the shuffle for a distant pass once he has braked to
        // setting speed. A shot or an explicit target keeps full effort.
        let urgency = ((160.0 - request.watch.norm()) / 80.0).clamp(0.0, 1.0);
        // A position adjustment is a shuffle even near the box. Reserve
        // the explosive push for a strike or a specific interception.
        let close = 0.16 + (close - 0.32) * 0.4 * urgency;
        // Ease off between 8 and 24 m from the ball.
        let space = ((request.watch.norm() - 64.0) / 128.0).clamp(0.0, 1.0);
        close + (0.08 - close) * space
    }

    pub(super) fn advance(&mut self, player: &MatchPlayer) -> Vector3<f32> {
        let Some(r) = self.request else {
            return player.velocity;
        };
        let stride = Stride::of(player);
        let current = player.velocity;
        let mut goal = r.velocity;
        if r.shot_step
            && !player.is_hopping()
            && !player.is_airborne()
            && player.dive_aim.is_none()
            && let Some(action) = self
                .action
                .filter(|a| a.kind == KeeperActionKind::Dive && !a.launched)
        {
            // Plant towards the committed meeting point while the legs load.
            // Recompute the airborne travel from the actual plant at push-off.
            goal = action
                .takeoff(player, self.now)
                .cap_magnitude(Self::SET * 0.65);
        } else if let Some(target) = r.target {
            let delta = Self::flat(target - player.position);
            let d = delta.norm();
            let speed = (2.0 * stride.brake * r.grip * (d - 0.35).max(0.0))
                .sqrt()
                .min(r.limit);
            goal = delta.try_normalize(0.001).unwrap_or_default() * speed;
            if self.intent == KeeperIntent::Backing && r.velocity.norm_squared() < 1e-6 {
                goal = Vector3::zeros();
            }
        }
        let approach = self.intent == KeeperIntent::Approach;
        let face = match self.intent {
            KeeperIntent::Approach => goal,
            KeeperIntent::Distribute => player
                .side
                .map_or(self.facing, |s| Vector3::x() * s.forward_dir_x()),
            KeeperIntent::Recover => self.facing,
            KeeperIntent::Retreat if current.norm() > Self::SET && goal.norm() <= Self::SET => {
                current
            }
            KeeperIntent::Retreat if goal.norm() > Self::SET => {
                goal + r.watch.try_normalize(0.01).unwrap_or_default() * 0.22
            }
            _ => r.watch,
        };
        let braking = current.dot(&goal) < 0.0 && current.norm() > Self::RUN;
        if !braking || !approach {
            self.turn(face, stride.turn);
        }
        if approach {
            let forward = goal
                .try_normalize(0.001)
                .map_or(0.0, |v| v.dot(&self.facing));
            if braking || forward <= 0.0 {
                goal = Vector3::zeros();
            } else {
                goal *= forward;
            }
        }
        let delta = goal.cap_magnitude(r.limit) - current;
        let accel = if r.shot_step {
            // A set keeper pushes off the support foot for a single
            // reactive step. Still brake any contrary run before reversing.
            if current.dot(&goal) < 0. && current.norm() > Self::RUN {
                stride.brake
            } else {
                r.limit * 0.25
            }
        } else if current.dot(&delta) < 0.0 {
            stride.brake
        } else {
            stride.drive
        };
        // A lower limit changes the next stride's goal. Losing the existing
        // momentum still costs a sequence of braking steps.
        let effort = Self::positioning_effort(player, r);
        let next = current + delta.cap_magnitude(accel * r.grip * effort);
        if self.intent == KeeperIntent::Recover {
            // Landing dissipates the dive, including an event-driven dive
            // with no tracked flight. A grounded keeper can only scramble.
            next.cap_magnitude(r.limit)
        } else {
            next
        }
    }
}

impl MatchPlayer {
    pub(crate) fn keeper_anchor(&self) -> Option<Vector3<f32>> {
        let motion = self.keeper_motion?;
        let (axis, over) = if let Some(action) = motion.action.filter(|a| a.goes_down()) {
            (action.axis, action.extension(motion.now))
        } else {
            (
                motion.facing,
                if self.state == PlayerState::Goalkeeper(GoalkeeperState::GettingUp) {
                    1.0
                } else {
                    0.0
                },
            )
        };
        // Position is in pitch units. Only height is in metres.
        let mut centre = self.position + motion.facing * (1.65 * over) + axis * (4.4 * over);
        centre.z = self.height + 1.15 - 0.85 * over;
        Some(centre)
    }

    pub(crate) fn reset_keeper_motion(&mut self) {
        let active = !self.off_pitch && self.tactical_position.current_position.is_goalkeeper();
        if active || self.keeper_motion.is_some() {
            self.keeper_motion = self.side.filter(|_| active).map(KeeperMotion::new);
            self.height = 0.0;
            self.vertical_speed = 0.0;
            self.hop_apex = 0.0;
            self.dive_aim = None;
            self.claim_intent = None;
            self.pending_save = None;
            self.pending_claim = None;
        }
    }
}
