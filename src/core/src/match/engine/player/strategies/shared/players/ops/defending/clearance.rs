//! **Getting rid of it** — when a player under pressure stops trying to
//! play and puts the ball away.
//!
//! Two places call for it, read the same way:
//!
//! * [`ClearanceCall`]: an outfielder under pressure in or near his area.
//! * [`TouchlineCall`]: anyone pinned against his own touchline in his own
//!   half, with an opponent within a stride, puts it out up the line.
//!   A carrier whose next touch would run into his own net also plays it
//!   away towards the flank, regardless of pressure.
//!
//! # The readings
//!
//! Three continuous readings, and a fourth that is the man himself.
//!
//! * **The squeeze.** How close the nearest opponent is. A man six metres
//!   away is pressure; a man two metres away is a decision made for you.
//! * **The danger.** How near his own goal the ball is. The same pressure
//!   on the edge of the D and on the six-yard line are not the same
//!   situation.
//! * **The out.** Not "is there a pass" — *is there a safe one*. A
//!   team-mate with a man on him is not an out; playing him in inside your
//!   own area is how a clearance becomes a chance. At the touchline, room
//!   to carry up the line is an out too.
//! * **The man.** `buildup_profile` is the composite for playing out from
//!   the back. A ball-playing defender rides pressure that makes a limited
//!   one get rid of it.

use crate::r#match::defenders::states::DefenderState;
use crate::r#match::defenders::states::shared::DefenderRead;
use crate::r#match::engine::ball::ball::{AerialReach, Ball, BallRoll, PlayerReach};
use crate::r#match::events::Event;
use crate::r#match::forwarders::states::shared::ForwardRead;
use crate::r#match::midfielders::states::shared::LaneAhead;
use crate::r#match::midfielders::states::shared::MidfielderRead;
use crate::r#match::player::events::{PassingEventContext, PlayerEvent};
use crate::r#match::player::state::PlayerState;
use crate::r#match::player::strategies::defenders::states::clearing::DefenderClearingState;
#[cfg(feature = "match-logs")]
use crate::r#match::player::strategies::players::ops::forward_shot_decision::mid_run_diag::ClearDiag;
use crate::r#match::player::strategies::shared::players::ops::defender_skill::DefenderSkillProfile;
use crate::r#match::player::strategies::shared::team::KeeperVoice;
use crate::r#match::shared_states::TackleEngagement;
use crate::r#match::{
    MatchContext, MatchPlayerLite, PlayerSide, StateChangeResult, StateProcessingContext,
};
#[cfg(feature = "match-logs")]
use crate::mid_run_diag::TouchlineCallDiag;
use nalgebra::Vector3;

/// What a defender who has the ball in his own area does with it.
///
/// Returned rather than acted on, so the branch that asked the question
/// is the branch that answers it. Nine separate ladders used to reach
/// `Clearing` and only one of them consulted [`ClearanceCall`]; the rest
/// sat ABOVE it and decided first.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DefensiveRelease {
    Clear,
    /// Play the out — this man.
    Outlet(u32),
    /// Over the touchline, up the line — see [`TouchlineCall`].
    PutOut,
}

impl DefensiveRelease {
    fn pass(ctx: &StateProcessingContext, target: u32) -> Event {
        Event::PlayerEvent(PlayerEvent::PassTo(
            PassingEventContext::builder()
                .with_from_player_id(ctx.player.id)
                .with_to_player_id(target)
                .with_reason("DEF_CLEARANCE_OUTLET")
                .build(ctx),
        ))
    }

    /// Turn the decision into the state change it implies.
    ///
    /// On the enum rather than on each state: `Running` and `Passing`
    /// both act on it, and a hand copy in the second silently dropped
    /// the clearance from the diagnostic that counts them.
    pub fn resolve(self, ctx: &StateProcessingContext) -> StateChangeResult {
        match self {
            Self::Clear => {
                #[cfg(feature = "match-logs")]
                ClearDiag::note(if ctx.ball().in_own_penalty_area() {
                    0
                } else {
                    9
                });
                StateChangeResult::with_defender_state(DefenderState::Clearing)
            }
            Self::Outlet(target) => StateChangeResult::with_defender_state_and_event(
                DefenderState::Standing,
                Self::pass(ctx, target),
            ),
            Self::PutOut => StateChangeResult::with_defender_state_and_event(
                DefenderState::Standing,
                TouchlineCall::put_out(ctx),
            ),
        }
    }
}

pub struct ClearanceCall;

impl ClearanceCall {
    /// A player tracking back has the same responsibilities in the box
    /// whatever his position on the teamsheet. Act on an actual touch
    /// before the normal state can wait, turn or play a retention pass.
    pub(crate) fn play_out(ctx: &StateProcessingContext) -> Option<StateChangeResult> {
        let ball = &ctx.tick_context.ball;
        if ball.controlled_by != Some(ctx.player.id)
            || ball.current_owner != Some(ctx.player.id)
            || ball.restarting_team.is_some()
            || ball.restart_taker.is_some()
            || ball.kickoff_taker.is_some()
            || ball.held_in_hands
            || matches!(ctx.player.state, PlayerState::Goalkeeper(_))
            || !ctx.ball().in_own_penalty_area()
            || !PlayerReach::can_strike_at(
                ctx.tick_context.positions.ball.position,
                ctx.player,
                false,
            )
        {
            return None;
        }
        let release = Self::decide(ctx)?;
        let next = match ctx.player.state {
            PlayerState::Defender(_) => PlayerState::Defender(DefenderRead::released(ctx)),
            PlayerState::Midfielder(_) => PlayerState::Midfielder(MidfielderRead::released(ctx)),
            PlayerState::Forward(_) => PlayerState::Forward(ForwardRead::released(ctx)),
            _ => return None,
        };
        let event = match release {
            DefensiveRelease::Clear => {
                #[cfg(feature = "match-logs")]
                ClearDiag::note(0);
                Event::PlayerEvent(DefenderClearingState::strike(ctx))
            }
            DefensiveRelease::Outlet(id) => DefensiveRelease::pass(ctx, id),
            DefensiveRelease::PutOut => TouchlineCall::put_out(ctx),
        };
        let mut result = StateChangeResult::with(next);
        result.events.add(event);
        Some(result)
    }

    fn retreating_towards_goal(ctx: &StateProcessingContext) -> bool {
        let Some(side) = ctx.player.side else {
            return false;
        };
        let goal = ctx.ball().direction_to_own_goal();
        let here = ctx.tick_context.positions.ball.position;
        let metre = ctx.context.field_size.width as f32 / 105.0;
        // Without an opponent he can still turn. Do not keep retreating
        // once he has entered the six-yard area with the ball.
        (here.x - goal.x).abs() < 5.5 * metre
            && (here.y - goal.y).abs() < 9.16 * metre
            && ctx.player.velocity.x * side.forward_dir_x() < -0.10
    }

    /// Allow a short build-up to a free player moving play forward on
    /// the same flank. Judge switches at the point they cross the middle,
    /// since even a receiver outside the box can be across the goalmouth.
    pub(crate) fn safe_box_pass(ctx: &StateProcessingContext, mate: &MatchPlayerLite) -> bool {
        let Some(side) = ctx.player.side else {
            return true;
        };
        let from = ctx.player.position;
        let width = ctx.context.field_size.width as f32;
        let metre = width / 105.0;
        if (from.x - side.own_goal_x(width)).abs() > 16.5 * metre
            || ctx.tick_context.ball.restarting_team.is_some()
        {
            return true;
        }
        let to = mate.position;
        let area = ctx.context.penalty_area(side == PlayerSide::Left);
        let mid = ctx.context.field_size.height as f32 * 0.5;
        if (from.y - mid) * (to.y - mid) < 0.0 && (from.y - mid).abs() > 2.0 * metre {
            let crossing = from + (to - from) * ((mid - from.y) / (to.y - from.y));
            if area.contains(&crossing) {
                return false;
            }
        }
        if !area.contains(&to) {
            return true;
        }
        let keeper = ctx
            .player
            .tactical_position
            .current_position
            .is_goalkeeper();
        let gain = side.forward_delta(from.x, to.x);
        let wide = (to.y - mid).abs() > 9.16 * metre;
        gain >= 4.0 * metre
            && (keeper || (wide && !ctx.players().opponents().exists(Self::SQUEEZE_FAR)))
            && ctx
                .tick_context
                .grid
                .opponents(mate.id, Self::OUTLET_MARKED)
                .next()
                .is_none()
            && ctx.player().has_clear_pass(mate.id)
    }

    /// An opponent this close is full pressure. 24u = 3 m — inside this
    /// he can reach the ball as you touch it.
    const SQUEEZE_NEAR: f32 = 24.0;
    /// …and beyond this he is not pressure at all. 72u = 9 m.
    const SQUEEZE_FAR: f32 = 72.0;

    /// Ball within this of your own goal is the danger zone. 132u =
    /// 16.5 m, the depth of the penalty area.
    const DANGER_DEPTH: f32 = 132.0;
    /// Also protect the space just outside the box, up to 28 m from goal.
    const APPROACH: f32 = 224.0;

    /// A team-mate with an opponent inside this is not an outlet. 56u =
    /// 7 m — near enough that the opponent reads the pass and arrives
    /// with it.
    const OUTLET_MARKED: f32 = 56.0;

    /// How far the pass search looks. Unchanged from the value the
    /// running state used, so the two calls see the same team-mates.
    const OUTLET_RANGE: f32 = 220.0;

    /// Where an ordinary defender's tolerance sits, and how much of it
    /// the `buildup_profile` is worth either way.
    ///
    /// At the centre a defender clears when the situation reads about
    /// 0.55 — squeezed and inside the area. The spread is deliberately
    /// wide: this is the one decision where a Rio Ferdinand and a
    /// journeyman visibly do different things with the same ball.
    const TOLERANCE_BASE: f32 = 0.40;
    const TOLERANCE_SKILL: f32 = 0.42;

    /// **The urgent on-ball choice**, or `None` when this is not one of
    /// those moments and the caller's own ladder applies.
    ///
    /// The whole point of returning it is that the caller cannot then
    /// reach a branch that answers the same question differently: a
    /// counter-attack outlet, a coach-tempo hold, an emergency pass and
    /// two separate `must_clear_under_pressure` ladders all used to run
    /// FIRST, so the model that knows about the squeeze, the danger and
    /// whether the out is genuinely an out was the last thing consulted
    /// and usually never reached at all.
    pub fn decide(ctx: &StateProcessingContext) -> Option<DefensiveRelease> {
        if !ctx.ball().in_own_penalty_area() {
            return Self::trapped_in_front_of_box(ctx);
        }
        // A defender reaches this decision before the shared touchline call.
        // Do not wait for a passing lane when the next touch would go in.
        if TouchlineCall::rolling_into_own_goal(ctx) {
            return Some(DefensiveRelease::PutOut);
        }
        let squeeze = Self::squeeze(ctx);
        if squeeze <= 0.0 && !Self::retreating_towards_goal(ctx) {
            return None;
        }
        let outlet = Self::outlet(ctx);
        if Self::clears(ctx, squeeze, outlet.is_some()) {
            return Some(DefensiveRelease::Clear);
        }
        Some(match outlet {
            Some(mate) => DefensiveRelease::Outlet(mate.id),
            None => DefensiveRelease::Clear,
        })
    }

    /// Outside the box, compare the press with the defender's next step.
    /// Running upfield only relieves pressure if it opens the gap.
    fn trapped_in_front_of_box(ctx: &StateProcessingContext) -> Option<DefensiveRelease> {
        if ctx.ball().distance_to_own_goal() > Self::APPROACH {
            return None;
        }
        const NEXT_STEP: f32 = 25.0; // 250 ms of movement
        let from = ctx.player.position;
        let away = ctx.player.side?.forward_dir_x();
        let trapped = ctx
            .players()
            .opponents()
            .nearby(Self::SQUEEZE_FAR)
            .any(|opponent| {
                let gap = opponent.position - from;
                let relative = opponent.velocity(ctx) - ctx.player.velocity;
                let next = gap + relative * NEXT_STEP;
                gap.xy().norm() <= TackleEngagement::CONTACT
                    || next.xy().norm() < Self::SQUEEZE_NEAR
                    || (gap.xy().norm() < Self::SQUEEZE_NEAR && ctx.player.velocity.x * away <= 0.0)
            });
        if !trapped {
            return None;
        }
        // Play the escape we actually checked. Falling through to the
        // general pass search can send it back into the same pressure.
        let outlet = ctx
            .players()
            .teammates()
            .nearby(144.0)
            .filter(|mate| Self::escapes_pressure(ctx, mate, 40.0))
            .filter_map(|mate| {
                let odds = ctx.player().clear_pass(mate.id)?;
                Some((mate.id, odds.price(1.0)))
            })
            .max_by(|a, b| a.1.total_cmp(&b.1));
        Some(outlet.map_or(DefensiveRelease::Clear, |(id, _)| {
            DefensiveRelease::Outlet(id)
        }))
    }

    /// An opponent can meet the next touch. Strike as soon as the ball
    /// is playable instead of spending another five AI ticks setting up.
    pub fn first_time(ctx: &StateProcessingContext) -> bool {
        ctx.player.has_ball(ctx)
            && ctx.tick_context.positions.ball.position.z <= AerialReach::VOLLEY
            && (ctx.ball().in_own_penalty_area()
                || ctx.ball().distance_to_own_goal() <= Self::APPROACH)
            && ctx.players().opponents().exists(Self::SQUEEZE_NEAR)
    }

    fn escapes_pressure(ctx: &StateProcessingContext, mate: &MatchPlayerLite, space: f32) -> bool {
        let Some(side) = ctx.player.side else {
            return false;
        };
        let from = ctx.player.position;
        let goal = ctx.ball().direction_to_own_goal();
        let ahead = side.forward_delta(from.x, mate.position.x);
        let across_goal =
            (from.y - goal.y) * (mate.position.y - goal.y) < 0.0 && ahead < Self::SQUEEZE_NEAR;
        ahead >= 0.0
            && !across_goal
            && !mate.tactical_positions.is_goalkeeper()
            && mate.distance(ctx) >= TackleEngagement::COMMIT
            && ctx
                .tick_context
                .grid
                .opponents(mate.id, space)
                .next()
                .is_none()
    }

    /// Should this defender clear it?
    ///
    /// Only ever consulted with the ball in his own penalty area — the
    /// caller owns that test, because outside the area the same reading
    /// produces a pass under pressure rather than a hoof.
    pub fn now(ctx: &StateProcessingContext) -> bool {
        let squeeze = Self::squeeze(ctx);
        Self::clears(ctx, squeeze, Self::outlet(ctx).is_some())
    }

    /// The call itself, on readings the caller has already taken.
    fn clears(ctx: &StateProcessingContext, squeeze: f32, has_outlet: bool) -> bool {
        if squeeze <= 0.0 {
            // Nobody near him. Playing out is the whole point of having
            // defenders who can.
            return false;
        }

        // No out at all, with anybody near him: it goes.
        if !has_outlet {
            return true;
        }

        let danger = Self::danger(ctx);
        // The squeeze is what makes the decision; the danger is what
        // makes it urgent. Multiplying rather than adding keeps a
        // completely unpressured defender on the ball however deep he is,
        // which is right — a centre-half with time on his own goal line
        // plays, he does not hoof.
        let situation = squeeze * (0.55 + 0.45 * danger);

        let profile = DefenderSkillProfile::from_ctx(ctx);
        // **"AWAY!"**
        //
        // The third of the keeper's calls — see [`KeeperVoice`]. He is
        // the man who can see whether there is anything on, and "get rid
        // of it" is the single most audible thing said in a penalty area.
        // Subtracted from the tolerance, so a commanding keeper's defender
        // clears sooner and a quiet keeper's tries to play; worth about
        // an eighth of the skill axis at the extremes, and exactly
        // nothing for a median keeper.
        let tolerance = Self::TOLERANCE_BASE
            + profile.buildup_profile.clamp(0.0, 1.0) * Self::TOLERANCE_SKILL
            - KeeperVoice::away_shout(ctx);
        situation > tolerance
    }

    /// How squeezed he is, 0..1, from the nearest opponent.
    fn squeeze(ctx: &StateProcessingContext) -> f32 {
        let nearest = ctx
            .players()
            .opponents()
            .all()
            .map(|o| (o.position - ctx.player.position).magnitude())
            .fold(f32::MAX, f32::min);
        if !nearest.is_finite() {
            return 0.0;
        }
        Self::squeeze_at(nearest)
    }

    /// The squeeze of an opponent `nearest` away.
    fn squeeze_at(nearest: f32) -> f32 {
        ((Self::SQUEEZE_FAR - nearest) / (Self::SQUEEZE_FAR - Self::SQUEEZE_NEAR)).clamp(0.0, 1.0)
    }

    /// How near our own goal the ball is, 0..1.
    fn danger(ctx: &StateProcessingContext) -> f32 {
        let own_goal = ctx.ball().direction_to_own_goal();
        let depth = (ctx.tick_context.positions.ball.position - own_goal).magnitude();
        (1.0 - depth / Self::DANGER_DEPTH).clamp(0.0, 1.0)
    }

    /// A pressured player must have a way out of the area. Filter first
    /// so a well-rated square pass cannot hide the free man up the line.
    fn outlet(ctx: &StateProcessingContext) -> Option<MatchPlayerLite> {
        let side = ctx.player.side?;
        let area = ctx.context.penalty_area(side == PlayerSide::Left);
        ctx.players()
            .teammates()
            .nearby(Self::OUTLET_RANGE)
            .filter(|mate| !area.contains(&mate.position))
            .filter(|mate| Self::escapes_pressure(ctx, mate, Self::OUTLET_MARKED))
            .filter(|mate| Self::safe_box_pass(ctx, mate))
            .filter_map(|mate| {
                let odds = ctx.player().clear_pass(mate.id)?;
                let gain = side.forward_delta(ctx.player.position.x, mate.position.x);
                Some((mate, odds.price(1.0 + gain / Self::OUTLET_RANGE)))
            })
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(mate, _)| mate)
    }
}

/// **Putting it out** — a man pinned against his own touchline in his own
/// half, with no safe out, plays the ball out of play up the line rather
/// than into the press or back across his goal. The four readings are the
/// clearance call's — the squeeze, the danger, the out and the man — and
/// the rule is the same for every role: a wide midfielder who has tracked
/// back is pinned exactly as a full-back is.
pub struct TouchlineCall;

impl TouchlineCall {
    /// Farther than four metres from touch he still has room for a
    /// turn or a touch away from the press. Use his normal decisions.
    const PINNED: f32 = 32.0;
    /// An opponent within a stride (2 m).
    const STRIDE: f32 = 16.0;
    /// Running room up the line that is an out on its own: the lane ahead
    /// at least this open (9 m clear).
    const ROOM: f32 = 0.5;
    /// The ball over the line: up it and out, ~20 m/s, low.
    const PUT_OUT_PACE: f32 = 1.6;
    const PUT_OUT_LIFT: f32 = 0.03;

    /// A retreating runner may still be turning as his last touch carries
    /// the ball inside a post. Give him one stride (half a second) to play
    /// it away, even if nobody is pressing. Use the actual roll, since
    /// the tactical velocity is zero while he controls the ball.
    fn rolling_into_own_goal(ctx: &StateProcessingContext) -> bool {
        const STRIDE_TICKS: f32 = 50.0;
        let ball = &ctx.tick_context.ball;
        let at = ctx.tick_context.positions.ball.position;
        if ball.controlled_by != Some(ctx.player.id)
            || ball.current_owner != Some(ctx.player.id)
            || ball.restart_taker.is_some()
            || ball.kickoff_taker.is_some()
            || at.z > Ball::DECK
            || ball.carry_velocity.z > 0.0
            || !ctx.ball().in_own_penalty_area()
            || !PlayerReach::can_strike_at(at, ctx.player, false)
        {
            return false;
        }
        let goal = ctx.ball().direction_to_own_goal();
        let roll = ball.carry_velocity;
        BallRoll::goal_crossing(at, roll, goal).is_some_and(|(_, distance)| {
            distance <= BallRoll::distance(roll.xy().norm(), STRIDE_TICKS)
        })
    }

    /// `Some(PutOut)` when he should put it out; `None` when this is not
    /// one of those moments and his own ladder applies.
    pub fn decide(ctx: &StateProcessingContext) -> Option<DefensiveRelease> {
        if Self::rolling_into_own_goal(ctx) {
            return Some(DefensiveRelease::PutOut);
        }
        if MatchContext::cross_touchline_off() || !ctx.player.has_ball(ctx) {
            return None;
        }
        let side = ctx.player.side?;
        let field_width = ctx.context.field_size.width as f32;
        let field_height = ctx.context.field_size.height as f32;
        let me = ctx.player.position;
        let progress = side.attacking_progress_x(me.x, field_width);
        if progress >= 0.5 || me.y.min(field_height - me.y) > Self::PINNED {
            return None;
        }
        #[cfg(feature = "match-logs")]
        TouchlineCallDiag::note(TouchlineCallDiag::PINNED);
        let nearest = ctx
            .players()
            .opponents()
            .all()
            .map(|o| (o.position - me).magnitude())
            .fold(f32::MAX, f32::min);
        if nearest > Self::STRIDE {
            return None;
        }
        let squeeze = ClearanceCall::squeeze_at(nearest);
        let danger = ((0.5 - progress) / 0.5).clamp(0.0, 1.0);
        let buildup = DefenderSkillProfile::from_ctx(ctx).buildup_profile;
        let has_out = Self::has_out(ctx);
        let puts_out = Self::puts_out(squeeze, danger, has_out, buildup);
        #[cfg(feature = "match-logs")]
        {
            TouchlineCallDiag::note(TouchlineCallDiag::PRESSED);
            if Self::puts_out(squeeze, danger, false, buildup) {
                TouchlineCallDiag::note(TouchlineCallDiag::PAST_TOLERANCE);
            }
            if has_out {
                TouchlineCallDiag::note(TouchlineCallDiag::WITH_AN_OUT);
            }
            if puts_out {
                TouchlineCallDiag::note(TouchlineCallDiag::PUT_OUT);
            }
        }
        puts_out.then_some(DefensiveRelease::PutOut)
    }

    /// The call on its readings: with an out he plays; without one, he puts
    /// it out once the squeeze — made urgent by the danger — passes what
    /// his ability to play out under pressure tolerates. The squeeze and
    /// the tolerance are [`ClearanceCall`]'s own.
    pub fn puts_out(squeeze: f32, danger: f32, has_out: bool, buildup: f32) -> bool {
        if has_out {
            return false;
        }
        let situation = squeeze * (0.55 + 0.45 * danger);
        situation
            > ClearanceCall::TOLERANCE_BASE
                + buildup.clamp(0.0, 1.0) * ClearanceCall::TOLERANCE_SKILL
    }

    /// A safe pass by the lane price every pass decision reads, or room to
    /// carry it on up the line.
    fn has_out(ctx: &StateProcessingContext) -> bool {
        // A ball back into the middle towards his own goal is a risky
        // escape when he has a man on him. Look for an unmarked outlet
        // up the line or square with space to take a touch.
        if ctx.players().teammates().nearby(120.0).any(|mate| {
            ctx.player.side.is_some_and(|side| {
                side.forward_delta(ctx.player.position.x, mate.position.x) >= -8.0
            }) && ctx
                .tick_context
                .grid
                .opponents(mate.id, 32.0)
                .next()
                .is_none()
                && ctx.player().has_clear_pass(mate.id)
        }) {
            return true;
        }
        let up_the_line =
            Vector3::new(ctx.player.side.map_or(1.0, |s| s.forward_dir_x()), 0.0, 0.0);
        // With contact already on him he cannot turn and accelerate
        // up the line unless he was moving that way to begin with.
        let moving = ctx.player.velocity.dot(&up_the_line) > 0.16;
        (moving || !ctx.players().opponents().exists(12.0))
            && LaneAhead::read_along(ctx, up_the_line).openness >= Self::ROOM
    }

    /// The ball over his own touchline, up the line, so the throw is taken
    /// further from his goal.
    pub fn put_out(ctx: &StateProcessingContext) -> Event {
        let field_height = ctx.context.field_size.height as f32;
        let forward = ctx.player.side.map_or(1.0, |s| s.forward_dir_x());
        let outward = if ctx.player.position.y < field_height * 0.5 {
            -1.0
        } else {
            1.0
        };
        let direction = Vector3::new(forward * 0.8, outward * 0.6, 0.0);
        Event::PlayerEvent(PlayerEvent::PutOut(
            ctx.player.id,
            Vector3::new(
                direction.x * Self::PUT_OUT_PACE,
                direction.y * Self::PUT_OUT_PACE,
                Self::PUT_OUT_LIFT,
            ),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::TouchlineCall;

    /// Closer pressure puts the ball out sooner.
    #[test]
    fn closer_pressure_puts_it_out_sooner() {
        assert!(TouchlineCall::puts_out(1.0, 0.5, false, 0.4));
        assert!(!TouchlineCall::puts_out(0.6, 0.5, false, 0.4));
    }

    /// The same pressure nearer his own goal puts it out sooner.
    #[test]
    fn a_spot_nearer_his_own_goal_puts_it_out_sooner() {
        assert!(TouchlineCall::puts_out(0.8, 1.0, false, 0.4));
        assert!(!TouchlineCall::puts_out(0.8, 0.0, false, 0.4));
    }

    /// A composed player who plays out from the back rides pressure that
    /// makes a limited one put it out.
    #[test]
    fn a_composed_player_rides_the_pressure_longer() {
        assert!(TouchlineCall::puts_out(0.9, 0.3, false, 0.2));
        assert!(!TouchlineCall::puts_out(0.9, 0.3, false, 0.8));
    }

    /// With an out he never puts it out, however hard he is pressed.
    #[test]
    fn with_an_out_he_plays() {
        assert!(!TouchlineCall::puts_out(1.0, 1.0, true, 0.0));
    }
}
