use crate::PlayerFieldPositionGroup;
use crate::r#match::defenders::states::shared::DefenderRead;
use crate::r#match::defenders::states::{DefenderState, DefenderStrategies};
use crate::r#match::engine::ball::ball::Ball;
use crate::r#match::engine::engine::MATCH_HALF_TIME_MS;
use crate::r#match::engine::environment::EnvModifiers;
use crate::r#match::events::{Event, EventCollection};
use crate::r#match::forwarders::states::shared::ForwardRead;
use crate::r#match::forwarders::states::{ForwardState, ForwardStrategies};
use crate::r#match::goalkeepers::states::shared::{
    KeeperAerialClaim, KeeperBallClaim, KeeperDelivery, KeeperSweepLimit,
};
use crate::r#match::goalkeepers::states::state::{GoalkeeperState, GoalkeeperStrategies};
use crate::r#match::midfielders::states::shared::MidfielderRead;
use crate::r#match::midfielders::states::{MidfielderState, MidfielderStrategies};
#[cfg(feature = "match-logs")]
use crate::r#match::player::diagnostics::defender_census::{DefenderCensus, DispatchRedirect};
#[cfg(feature = "match-logs")]
use crate::r#match::player::diagnostics::forward_census::ForwardCensus;
#[cfg(feature = "match-logs")]
use crate::r#match::player::diagnostics::midfielder_census::MidfielderCensus;
#[cfg(feature = "match-logs")]
use crate::r#match::player::diagnostics::motion_diag::DoorCensus;
use crate::r#match::player::memory::PlayerMemory;
use crate::r#match::player::state::PlayerState;
use crate::r#match::player::state::PlayerState::{Defender, Forward, Goalkeeper, Midfielder};
#[cfg(feature = "match-logs")]
use crate::r#match::player::strategies::players::ops::goalkeeper_skill::GoalkeeperSkillProfile;
use crate::r#match::player::strategies::shared::PlayerOperationsImpl;
use crate::r#match::player::strategies::shared::PlayersOperationsImpl;
use crate::r#match::player::strategies::shared::states::{
    KeeperReleaseSpace, KickoffDelivery, RestartCarry, SetPieceHold, SetPieceKick, ThrowInDelivery,
};
use crate::r#match::player::transition::TransitionSource;
use crate::r#match::shared_states::{ChallengeKind, CommonInjuredState, CommonRecoveringState};
use crate::r#match::team::{ShapeDiscipline, TeamOperationsImpl};
use crate::r#match::{
    BallOperationsImpl, ClaimIntent, GameTickContext, MatchContext, MatchPlayer, PlayerSide,
};
#[cfg(feature = "match-logs")]
use crate::mid_run_diag::KeeperMotionDiag;
#[cfg(feature = "match-logs")]
use crate::mid_run_diag::KeeperPairDiag;
#[cfg(feature = "match-logs")]
use crate::mid_run_diag::ShapeCensus;
use log::debug;
use nalgebra::Vector3;
use std::env::var;
#[cfg(feature = "match-logs")]
use std::panic::Location;
use std::sync::OnceLock;

/// Whether the loose-ball election stands down while the ball is out of
/// play, and who is exempt from it.
///
/// A dead ball is not a loose ball: only the awarded taker may touch it,
/// and he is not racing anybody for it. Both halves of the election
/// disagreed — [`should_yield_takeball`](PlayerFieldPositionGroup::
/// should_yield_takeball) threw the taker out of `TakeBall` the moment a
/// teammate stood nearer the spot (for a goal kick, always), and
/// `should_force_takeball` sent the other twenty-one at a ball they are
/// not allowed to have.
///
/// `OF_RESTART_HOLD=off` restores the old behaviour so the two can be
/// measured against each other: the change lands during ~5% of the match
/// (157 awaited restarts × 1.8 s), so it moves more than the restart
/// itself and the aggregate has to be checked rather than assumed.
pub struct RestartHold;

impl RestartHold {
    /// False when `OF_RESTART_HOLD=off` — the election runs on dead balls
    /// exactly as it used to.
    pub fn armed() -> bool {
        static ON: OnceLock<bool> = OnceLock::new();
        *ON.get_or_init(|| {
            var("OF_RESTART_HOLD")
                .map(|v| v != "off" && v != "0")
                .unwrap_or(true)
        })
    }

    /// The taker a pending restart belongs to, or `None` when the ball is
    /// in play (or the hold is switched off).
    #[inline]
    pub fn taker(tick_context: &GameTickContext) -> Option<u32> {
        if !Self::armed() {
            return None;
        }
        tick_context.ball.restart_taker
    }
}

pub trait StateProcessingHandler {
    /// Decide whether the state should transition or emit an event this tick.
    fn process(&self, _ctx: &StateProcessingContext) -> Option<StateChangeResult> {
        None
    }
    /// Per-tick velocity contribution. Default: no movement from this state.
    fn velocity(&self, _ctx: &StateProcessingContext) -> Option<Vector3<f32>> {
        None
    }
    /// Side-effects after the state resolves. Default: no-op.
    fn process_conditions(&self, _ctx: ConditionContext) {}
}

#[cfg(feature = "match-logs")]
pub mod chase_diag {
    pub struct ChaseDiag;
    use std::sync::atomic::{AtomicU64, Ordering};

    /// Times the dispatcher forced a player into TakeBall, and times it
    /// yielded him back out. If the two are close and both large, the
    /// chase DESIGNATION is flip-flopping rather than the ball changing
    /// hands — the hysteresis is not holding.
    pub static FORCE: AtomicU64 = AtomicU64::new(0);
    pub static YIELD: AtomicU64 = AtomicU64::new(0);
    /// Of the forces, how many happened while a delivery was in flight.
    pub static FORCE_IN_FLIGHT: AtomicU64 = AtomicU64::new(0);

    impl ChaseDiag {
        pub fn reset() {
            for c in [&FORCE, &YIELD, &FORCE_IN_FLIGHT] {
                c.store(0, Ordering::Relaxed);
            }
        }
        pub fn snapshot() -> (u64, u64, u64) {
            (
                FORCE.load(Ordering::Relaxed),
                YIELD.load(Ordering::Relaxed),
                FORCE_IN_FLIGHT.load(Ordering::Relaxed),
            )
        }
    }
}

/// Why the loose-ball election takes a chase off the man running it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TakeBallYield {
    /// He released it and may not have it straight back.
    RecollectBar,
    /// It is his own side's pass to somebody else.
    TeammatesPass,
    /// A team-mate is meaningfully quicker to it.
    Hysteresis,
    /// A decided aerial contest has given it to a man on his side, who goes
    /// up for it himself.
    AerialAward,
}

impl PlayerFieldPositionGroup {
    pub fn process(
        &self,
        in_state_time: u64,
        player: &mut MatchPlayer,
        context: &MatchContext,
        tick_context: &GameTickContext,
    ) -> StateProcessingResult {
        // Universal loose-ball override. Applied once at dispatch time so
        // every state benefits without needing its own copy of the guard.
        // Without this, the "designated chaser" selected by distance could
        // be in a state (Shooting, Finishing, Pressing, Dribbling, …) that
        // had no idea to abandon its current job and claim the ball — and
        // the ball would sit untouched while everyone assumed someone else
        // was going for it.
        //
        // The symmetric case also matters: a player already IN TakeBall
        // who's no longer the closest (ball rolled past them, teammate
        // got closer) should yield back to Running. Without the yield,
        // chasers pile up over time because TakeBall only exits on
        // ownership, not on "someone else is a better chaser now".
        // `redirect_to_fresh` zeroes the PERSISTED counter as well as the
        // dispatch value. The two used to disagree — dispatch saw 0 while
        // `player.in_state_time` kept climbing — so the destination state
        // read 0 on its entry tick and a stale value on the next one.
        // That is what made a goalkeeper redirected into `TakeBall` trip
        // its own `in_state_time > 200` give-up guard on tick two and
        // flap straight back to `Standing`.
        #[cfg(feature = "match-logs")]
        let (census_before, census_redirect) = {
            use std::sync::atomic::Ordering;
            let redirect = if let Some(why) = Self::takeball_yield(*self, player, tick_context) {
                chase_diag::YIELD.fetch_add(1, Ordering::Relaxed);
                DispatchRedirect::Yield(DefenderCensus::chase_yield(why, tick_context))
            } else if Self::should_force_takeball(*self, player, context, tick_context) {
                chase_diag::FORCE.fetch_add(1, Ordering::Relaxed);
                if tick_context.ball.is_in_flight_state > 0 {
                    chase_diag::FORCE_IN_FLIGHT.fetch_add(1, Ordering::Relaxed);
                }
                DispatchRedirect::Force
            } else {
                DispatchRedirect::None
            };
            (player.state, redirect)
        };
        let override_state_time = if Self::should_yield_takeball(*self, player, tick_context) {
            let destination = Self::yield_state_for(*self, player, context, tick_context);
            player.redirect_to_fresh(destination, TransitionSource::LooseBallOverride);
            0
        } else if Self::should_force_takeball(*self, player, context, tick_context) {
            player.redirect_to_fresh(
                Self::takeball_state_for(*self),
                TransitionSource::LooseBallOverride,
            );
            0
        } else if player.react_to_dispossession(context, tick_context) {
            0
        } else {
            in_state_time
        };

        let player_state = player.state;
        let state_processor =
            StateProcessor::new(override_state_time, player, context, tick_context);

        let mut result = match player_state {
            // Common states
            PlayerState::Injured => state_processor.process(CommonInjuredState::default()),
            PlayerState::Recovering => state_processor.process(CommonRecoveringState::default()),
            // // Specific states
            Goalkeeper(state) => GoalkeeperStrategies::process(state, state_processor),
            Defender(state) => DefenderStrategies::process(state, state_processor),
            Midfielder(state) => MidfielderStrategies::process(state, state_processor),
            Forward(state) => ForwardStrategies::process(state, state_processor),
        };
        // Universal corner-shape hold, applied at dispatch for the same
        // reason as the loose-ball override above: a corner puts twenty
        // players somewhere their own state did not choose, and not one of
        // the four state machines knows to stay there. See `SetPieceHold`.
        SetPieceHold::apply(player, tick_context, &mut result);
        // …and the man carrying a dead ball back to the spot it is taken
        // from, for every restart rather than only the corner. LAST, and
        // deliberately an outright override: the ball rides on his
        // position while he carries it, so anything that moves him moves
        // it. See `RestartCarry`.
        RestartCarry::apply(player, tick_context, &mut result);
        #[cfg(feature = "match-logs")]
        if *self != PlayerFieldPositionGroup::Goalkeeper {
            let redirect = if census_redirect == DispatchRedirect::None
                && census_before.compact_id() != player_state.compact_id()
            {
                DispatchRedirect::Dispossessed
            } else {
                census_redirect
            };
            let ctx = StateProcessingContext {
                in_state_time: override_state_time,
                player: &*player,
                context,
                tick_context,
            };
            match *self {
                PlayerFieldPositionGroup::Defender => {
                    DefenderCensus::note_dispatch(&ctx, census_before, redirect, &result)
                }
                PlayerFieldPositionGroup::Midfielder => {
                    MidfielderCensus::note_dispatch(&ctx, census_before, redirect, &result)
                }
                PlayerFieldPositionGroup::Forward => {
                    ForwardCensus::note_dispatch(&ctx, census_before, redirect, &result)
                }
                PlayerFieldPositionGroup::Goalkeeper => {}
            }
        }
        result
    }

    /// What the state he is in would decide right now, and nothing more. The
    /// dispatcher's overrides are not consulted: they have had their say on
    /// this tick already.
    pub(crate) fn decide(
        player: &mut MatchPlayer,
        context: &MatchContext,
        tick_context: &GameTickContext,
    ) -> StateProcessingResult {
        let player_state = player.state;
        let mut processor =
            StateProcessor::new(player.in_state_time, player, context, tick_context);
        processor.decide_only = true;
        match player_state {
            PlayerState::Injured | PlayerState::Recovering => StateProcessingResult::new(),
            Goalkeeper(state) => GoalkeeperStrategies::process(state, processor),
            Defender(state) => DefenderStrategies::process(state, processor),
            Midfielder(state) => MidfielderStrategies::process(state, processor),
            Forward(state) => ForwardStrategies::process(state, processor),
        }
    }

    /// TakeBall variant for this position group. Outfield players commit
    /// to claiming a loose ball the same way; goalkeepers get their own
    /// TakeBall which handles the "only if near my box" rules internally.
    #[inline]
    fn takeball_state_for(group: PlayerFieldPositionGroup) -> PlayerState {
        match group {
            PlayerFieldPositionGroup::Goalkeeper => {
                PlayerState::Goalkeeper(GoalkeeperState::TakeBall)
            }
            PlayerFieldPositionGroup::Defender => PlayerState::Defender(DefenderState::TakeBall),
            PlayerFieldPositionGroup::Midfielder => {
                PlayerState::Midfielder(MidfielderState::TakeBall)
            }
            PlayerFieldPositionGroup::Forward => PlayerState::Forward(ForwardState::TakeBall),
        }
    }

    /// Where a player handed out of `TakeBall` goes: an outfielder reads the
    /// game as any player of his role without the ball does; a keeper goes
    /// back to reading the game.
    fn yield_state_for(
        group: PlayerFieldPositionGroup,
        player: &MatchPlayer,
        context: &MatchContext,
        tick_context: &GameTickContext,
    ) -> PlayerState {
        match group {
            PlayerFieldPositionGroup::Goalkeeper => {
                PlayerState::Goalkeeper(GoalkeeperState::Standing)
            }
            PlayerFieldPositionGroup::Defender => {
                let ctx = StateProcessingContext {
                    in_state_time: 0,
                    player,
                    context,
                    tick_context,
                };
                PlayerState::Defender(DefenderRead::resolve(&ctx))
            }
            PlayerFieldPositionGroup::Midfielder => {
                let ctx = StateProcessingContext {
                    in_state_time: 0,
                    player,
                    context,
                    tick_context,
                };
                PlayerState::Midfielder(MidfielderRead::resolve(&ctx))
            }
            PlayerFieldPositionGroup::Forward => {
                let ctx = StateProcessingContext {
                    in_state_time: 0,
                    player,
                    context,
                    tick_context,
                };
                PlayerState::Forward(ForwardRead::resolve(&ctx))
            }
        }
    }

    /// True when this player is in TakeBall but another teammate is
    /// strictly-closer to the ball. Releases the chase so the pack doesn't
    /// accumulate ex-chasers who overshot or got passed by the ball.
    /// True when this player is mid-way through an action a real
    /// footballer cannot abort. Committed players are skipped by BOTH
    /// loose-ball redirects and are absent from the chase table, so the
    /// designation naturally falls to the next-closest teammate.
    #[inline]
    fn is_committed(player: &MatchPlayer) -> bool {
        player.state.is_committed_action()
    }

    fn keeper_wins(
        player: &MatchPlayer,
        context: &MatchContext,
        tick_context: &GameTickContext,
    ) -> bool {
        KeeperBallClaim::is_favourite(&StateProcessingContext {
            player,
            context,
            tick_context,
            in_state_time: player.in_state_time,
        })
    }

    /// A decided aerial contest is delivering the ball to a man on his side
    /// who goes up for it himself.
    fn spoken_for_by_his_side(player: &MatchPlayer, tick_context: &GameTickContext) -> bool {
        tick_context
            .ball
            .aerial_award_for
            .is_some_and(|id| tick_context.positions.players.side(id) == player.side)
    }

    // `pub(crate)` so `goal_kick_tests` can put the question directly. The
    // election is a pure function of the frozen tick snapshot, and driving
    // it through a whole engine tick would test the dispatcher instead.
    pub(crate) fn should_yield_takeball(
        group: PlayerFieldPositionGroup,
        player: &MatchPlayer,
        tick_context: &GameTickContext,
    ) -> bool {
        Self::takeball_yield(group, player, tick_context).is_some()
    }

    /// Why a player in `TakeBall` gives the chase up, or `None` while it is
    /// still his. See [`Self::should_yield_takeball`].
    pub(crate) fn takeball_yield(
        _group: PlayerFieldPositionGroup,
        player: &MatchPlayer,
        tick_context: &GameTickContext,
    ) -> Option<TakeBallYield> {
        if !matches!(
            player.state,
            PlayerState::Goalkeeper(GoalkeeperState::TakeBall)
                | PlayerState::Defender(DefenderState::TakeBall)
                | PlayerState::Midfielder(MidfielderState::TakeBall)
                | PlayerState::Forward(ForwardState::TakeBall)
        ) {
            return None;
        }
        // If the ball has been claimed, TakeBall's own `process` will
        // handle the transition to Running. Don't front-run it.
        if tick_context.ball.is_owned {
            return None;
        }
        // **The taker of a dead ball is not in a race.** See
        // `BallMetadata::restart_taker`: the election below asks whether a
        // teammate is nearer, and for a goal kick one nearly always is, so
        // the keeper was thrown out of `TakeBall` on the tick after every
        // nudge and never covered a metre.
        if RestartHold::taker(tick_context) == Some(player.id) {
            return None;
        }
        // …and the mirror of the Law 15 bar in `should_force_takeball`:
        // a thrower who cannot claim his own throw yields the chase, or
        // he stands in `TakeBall` over a ball nothing will ever let him
        // have while the man who should be collecting it stands off.
        if tick_context.ball.recollect_blocked_player == Some(player.id) {
            return Some(TakeBallYield::RecollectBar);
        }
        if Self::spoken_for_by_his_side(player, tick_context) {
            return Some(TakeBallYield::AerialAward);
        }
        // Mirror of the receiving rule in `should_force_takeball`: the
        // intended receiver holds the chase however close a teammate
        // gets, and his teammates drop it. The two must agree or a
        // player oscillates between being forced in and yielded out.
        if tick_context.ball.is_in_flight_state > 0
            && let Some(target_id) = tick_context.ball.pass_target
        {
            if target_id == player.id {
                return None;
            }
            if tick_context.positions.players.side(target_id) == player.side {
                return Some(TakeBallYield::TeammatesPass);
            }
        }
        let my_side = player.side?;
        let my_cost = tick_context.chase.cost_of(player.id)?;
        // Hysteresis: only yield if a teammate is MEANINGFULLY quicker
        // to the ball. Otherwise tick-to-tick jitter in movement swaps
        // the designation between teammates every tick, turning the
        // chase into a ping-pong where each player keeps yielding to the
        // other and nobody commits long enough to cover the final few
        // units into the claim radius.
        //
        // ⚠ AND IT HAS TO BE WIDER WHILE THE BALL IS IN THE AIR, because
        // then the target itself is moving: `landing_position` slides as
        // the ball travels, so "first man to where it will land" is a
        // different player from tick to tick and a small margin on a
        // moving point buys nothing.
        //
        // Measured (when the margin was 8 u of distance — 16 ticks is
        // the same margin at a sprint): **4,987 forces and 17,505 yields
        // a match, 98% of the forces during a delivery in flight** —
        // three and a half yields per force, and `Midfielder: Running
        // <-> Take Ball` the second largest loop in the engine (~20,500
        // round trips per three matches).
        //
        // ⚠ …AND SUPPRESSING IT COSTS GOALS. Both ways of doing so were
        // measured over three runs each, and both lose in proportion to
        // how much churn they remove:
        //
        //   | variant                    | yields/match | goals |
        //   |----------------------------|--------------|-------|
        //   | as written (8u)            | 17,505       | 4.4   |
        //   | 40u margin while in flight | ~15,100      | 4.95  |
        //   | hold the chase all flight  | 9,952        | 5.25  |
        //
        // The re-election IS the defending. Because `landing_position`
        // moves, asking every tick is how the man who is ACTUALLY first
        // to where the ball ends up gets there; freezing the designation
        // at the first tick of a delivery commits the wrong man and the
        // pass completes. The churn is a symptom of a moving target, not
        // a bug in the hand-off, and `Midfielder: Running <-> Take Ball`
        // stays near the top of the loop table because of it.
        //
        // Same lesson as the `Running <-> Marking` loop in
        // `defenders/states/marking`: in this engine a two-state cycle is
        // often load-bearing. Measure the match, not the loop count.
        const HYSTERESIS_TICKS: f32 = 16.0;
        let yield_threshold = my_cost - HYSTERESIS_TICKS;
        // "Any same-side row (excluding me) quicker than the threshold"
        // ⇔ the side's min cost excluding me beats the threshold — read
        // from the once-per-tick chase table instead of re-scanning the
        // roster for every player.
        let result = match tick_context.chase.best_other(my_side, player.id) {
            Some(best) => best.cost < yield_threshold,
            None => false,
        };
        debug_assert_eq!(
            result,
            Self::yield_takeball_scan(player, tick_context, yield_threshold, my_side),
            "loose-ball yield chase-table mismatch"
        );
        result.then_some(TakeBallYield::Hysteresis)
    }

    /// Reference implementation of the yield scan — the pre-table
    /// per-player roster walk. Kept as the debug oracle: every table
    /// answer is recomputed and compared in debug/test builds.
    #[allow(dead_code)]
    fn yield_takeball_scan(
        player: &MatchPlayer,
        tick_context: &GameTickContext,
        yield_threshold: f32,
        my_side: PlayerSide,
    ) -> bool {
        tick_context.chase.rows().iter().any(|row| {
            row.id != player.id && row.side == my_side && row.eligible && row.cost < yield_threshold
        })
    }

    /// True when this player should ignore their current-state logic and
    /// sprint to claim a loose ball. Fires when:
    ///   - The ball is not owned (free, not in-flight-with-intent),
    ///   - This player is the strictly-first teammate to it by the chase
    ///     table's time (we want exactly one claimant, not the tolerance
    ///     band of `is_best_player_to_chase_ball`),
    ///   - Not already in TakeBall (don't re-trigger and reset timers).
    pub(crate) fn should_force_takeball(
        group: PlayerFieldPositionGroup,
        player: &MatchPlayer,
        context: &MatchContext,
        tick_context: &GameTickContext,
    ) -> bool {
        // Mid-action — a keeper already committed to a dive, a header
        // already launched, a clearance being struck. Real footballers
        // cannot abandon these, and the observed transition graph carried
        // exactly those edges (`Goalkeeper: Diving -> Take Ball`,
        // `Forward: Heading -> Take Ball`) before this guard. The player
        // is also absent from the chase table while committed, so the
        // claim passes to the next-closest teammate rather than being
        // dropped.
        if Self::is_committed(player)
            || (player.state == PlayerState::Goalkeeper(GoalkeeperState::PickingUpBall)
                && tick_context.ball.restart_taker.is_none()
                && (tick_context.positions.ball.position - player.position).norm() < 14.0)
        {
            return false;
        }

        // Already chasing — leave the state alone.
        if matches!(
            player.state,
            PlayerState::Goalkeeper(GoalkeeperState::TakeBall)
                | PlayerState::Defender(DefenderState::TakeBall)
                | PlayerState::Midfielder(MidfielderState::TakeBall)
                | PlayerState::Forward(ForwardState::TakeBall)
        ) {
            return false;
        }

        // An owned ball is loose to nobody — except its owner, whose ball
        // is his to go and collect when nothing else will bring it: not at
        // his feet, not in his gloves, and not running on to within his
        // touch by itself (that one his touch takes, and he keeps the state he
        // was deciding in — a receiver who was sent to fetch every arriving
        // pass lost the first-time shot and the one-touch lay-off, and
        // shots fell 13.5 to 11.7 a match for it).
        if tick_context.ball.is_owned {
            let ball = &tick_context.positions.ball;
            return tick_context.ball.current_owner == Some(player.id)
                && !tick_context.ball.held_in_hands
                && !Ball::at_feet(ball.position, player.position)
                && !Ball::will_reach(
                    ball.position,
                    ball.velocity,
                    ball.landing_position,
                    player.position,
                );
        }

        // A ball OUT OF PLAY is loose in the sense this test means and in
        // no other: nobody but its taker may touch it, and everyone else
        // converging on it is twenty-one players running at a ball they
        // are not allowed to have. See `BallMetadata::restart_taker`.
        if let Some(taker) = RestartHold::taker(tick_context) {
            return taker == player.id;
        }

        // **And a throw-in he took himself is a ball HE is not allowed to
        // have** — Law 15, until somebody else plays it. The ownership
        // layer already refuses him the claim
        // (`Ball::blocked_recollect_player`), but refusing the claim
        // without calling off the chase is the worst of both: he is the
        // man nearest the touchline, so he wins the race to his own
        // throw, stands over the ball he may not take, and the delivery
        // dies there. See `BallMetadata::recollect_blocked_player`.
        if tick_context.ball.recollect_blocked_player == Some(player.id) {
            return false;
        }

        // A high ball a decided contest is delivering to a man who goes up
        // for it himself is his, as a pass in the air is its target's: he
        // is not sent chasing it, and his team-mates stand off.
        if Self::spoken_for_by_his_side(player, tick_context) {
            return false;
        }

        // A pass in the air belongs to its target — see the deadlock
        // described on `BallMetadata::pass_target`. He is his side's
        // chaser and his teammates stand off; the defending side keeps
        // its normal designation so it can contest the ball the moment
        // it comes free.
        if tick_context.ball.is_in_flight_state > 0
            && let Some(target_id) = tick_context.ball.pass_target
        {
            if target_id == player.id {
                return true;
            }
            if tick_context.positions.players.side(target_id) == player.side {
                return false;
            }
        }

        // The keeper's territory tests below are against where the ball
        // comes down: a lofted clearance is his to sweep at the bounce,
        // not at the apex. `landing_position == position` for ground
        // balls. The election itself no longer reads this — it prices
        // the chase in time along the ball's path (`ChasePath`).
        let ball_pos = tick_context.positions.ball.landing_position;

        // Goalkeepers only claim balls near their box — the outfield
        // claimants handle anything further. Prevents the GK sprinting
        // 80m for a loose ball when a defender is 2m from it. GK will
        // transition to TakeBall via their own Standing/Walking guard
        // when the ball actually threatens their area.
        if group == PlayerFieldPositionGroup::Goalkeeper {
            // **A SHOT AT HIS OWN GOAL IS NOT A LOOSE BALL TO CHASE.**
            //
            // A struck shot is unowned and carries no `pass_target`, so
            // every guard above waves it through, and it lands inside the
            // 60 u radius below by definition — it is aimed at his goal. So
            // the override pulled the keeper out of `PreparingForSave` and
            // into `TakeBall` on the tick a shot came within 7.5 m, and
            // `TakeBall` does not set him: he ran AT the ball like an
            // outfielder going for a loose one, at the `Active` band, with
            // none of `KeeperShotReaction::on_foot`'s set-keeper cap on him.
            // (`Catching` and `Diving` were safe by being committed actions;
            // the set stance deliberately is not, and that was the hole.)
            //
            // ⚠ **This chase was carrying part of the population save
            // rate.** Removing it costs 0.25 goals/match on its own, because
            // the ground it covered in the last 7.5 m of a flight is ground
            // the geometry never credited him with. That is re-derived where
            // it belongs — in `SaveModel::FULL_STRETCH_TICKS`, see the note
            // there — and NOT bought back by letting him sprint at shots.
            //
            // What he does about a shot belongs to the save states, all of
            // it: `KeeperShotReaction` for the set and the read,
            // `KeeperShotDive` for the dive, `KeeperShotSave` for the roll.
            if tick_context
                .ball
                .cached_shot_target
                .as_ref()
                .is_some_and(|t| Some(t.defending_side) == player.side)
            {
                return false;
            }
            // **…AND NOT THE BALL HE HAS JUST PLAYED HIMSELF.**
            //
            // An untouched throw is unowned and carries no `pass_target`
            // once its window lapses, so every guard above waves it
            // through, and it is inside 60 u of him for the first second
            // of its travel by construction — he threw it. Measured off a
            // recording, this is one of eight doors that between them had
            // the keeper chasing 73% of his own deliveries a mean 12 m up
            // the pitch. See `KeeperDelivery`.
            if tick_context.ball.delivered_by == Some(player.id)
                && !KeeperDelivery::follow_allowed()
            {
                return false;
            }

            // **…AND NOT A BALL IN THE AIR, which is a different question
            // with a different model.**
            //
            // `GoalkeeperTakeBallState` is a GROUND chase: it steers to
            // `LooseBallChase::meeting_point`, which flattens the ball to
            // the turf and rolls it forward under `BallRoll` — an answer
            // that means nothing about a cross thirty metres up. What a
            // keeper does about a ball in the air is `KeeperAerialClaim`,
            // which projects the flight, finds the first point inside his
            // own area and inside his reach, and asks whether he is
            // favourite for it; it is wired into `Standing`,
            // `PreparingForSave` and `ComingOut`, so declining here does
            // not leave the ball unclaimed, it hands it to the model built
            // for it.
            //
            // Measured: with the give-up below aligned on the landing
            // point and this gate absent, gathers went from **31.7-32.6
            // over five runs to 33.2-34.7 over six** — cleanly separated,
            // and the wrong way against a real 8-12 that the engine
            // already overshoots four times over. With it back they read
            // 32.4-34.1, which overlaps both, so this recovers the move
            // but the sample is too small to say how much of it.
            if tick_context.positions.ball.position.z > KeeperAerialClaim::MIN_HEIGHT {
                return false;
            }
            if (ball_pos - player.position).norm_squared() > 60.0 * 60.0
                || !Self::keeper_wins(player, context, tick_context)
            {
                return false;
            }
            // **…AND ONLY FOR A BALL INSIDE THE GROUND A KEEPER DEFENDS.**
            //
            // The test above is purely relative to HIM: 60 u of anywhere on
            // the pitch. So a keeper who had correctly pushed up to sweep
            // was forced onto a loose ball seven metres away and thirty
            // metres from his own goal out by the touchline — and
            // `GoalkeeperTakeBallState` is a bare `Seek` at the ball with a
            // four-second timeout and no territory of its own, so from there
            // he simply followed it. Measured over 200 matches, states other
            // than the sweep and the recovery accounted for 17% of every
            // tick he spent beyond 25 m from his goal.
            //
            // The bound here is the NARROWEST territory any keeper has, so
            // that the state he is forced into — which applies his own,
            // wider one — never hands him straight back. See
            // [`KeeperSweepLimit::innermost`].
            let goal = match player.side {
                Some(PlayerSide::Right) => context.goal_positions.right,
                Some(PlayerSide::Left) | None => context.goal_positions.left,
            };
            if KeeperSweepLimit::ball_has_left(
                player.id,
                tick_context,
                goal,
                KeeperSweepLimit::innermost(),
            ) {
                return false;
            }
        }

        // Am I the strictly-first teammate to it? Tie-break by player id
        // so two players at exactly equal cost don't both trigger.
        //
        // CRITICAL: use the live position store (via the chase table)
        // rather than `context.players` (a static snapshot taken at
        // match start, frozen thereafter). With the snapshot, every
        // player compared their *current* position against every
        // teammate's *match-start* position — all of them thought they
        // were closest, all of them flipped to TakeBall at once.
        //
        // Team membership is derived from `side` because the live store
        // doesn't carry team_id. Sent-off players are stashed at
        // (-500, -500), so they naturally lose any race — no explicit
        // filter needed.
        let my_side = match player.side {
            Some(s) => s,
            None => return false,
        };
        let result = tick_context.chase.is_designated(my_side, player.id);
        debug_assert_eq!(
            result,
            Self::force_takeball_scan(player, tick_context, my_side),
            "loose-ball force chase-table mismatch"
        );
        result
    }

    /// Reference implementation of the force scan — the pre-table
    /// per-player roster walk, kept as the debug oracle.
    #[allow(dead_code)]
    fn force_takeball_scan(
        player: &MatchPlayer,
        tick_context: &GameTickContext,
        my_side: PlayerSide,
    ) -> bool {
        let Some(mine) = tick_context.chase.rows().iter().find(|r| r.id == player.id) else {
            return true;
        };
        // Not until he has read the strike — see `LooseBallChase::update`.
        if !mine.eligible {
            return false;
        }
        let my_cost = mine.cost;
        for row in tick_context.chase.rows() {
            if row.id == player.id || row.side != my_side || !row.eligible {
                continue;
            }
            if row.cost < my_cost {
                return false;
            }
            if row.cost == my_cost && row.id < player.id {
                return false;
            }
        }

        true
    }
}

pub struct StateProcessor<'p> {
    /// Ask the state's decision and nothing else: no fatigue, no movement.
    decide_only: bool,
    in_state_time: u64,
    player: &'p mut MatchPlayer,
    context: &'p MatchContext,
    tick_context: &'p GameTickContext,
}

impl<'p> StateProcessor<'p> {
    pub fn new(
        in_state_time: u64,
        player: &'p mut MatchPlayer,
        context: &'p MatchContext,
        tick_context: &'p GameTickContext,
    ) -> Self {
        StateProcessor {
            decide_only: false,
            in_state_time,
            player,
            context,
            tick_context,
        }
    }

    pub fn process<H: StateProcessingHandler>(self, handler: H) -> StateProcessingResult {
        if self.decide_only {
            let ctx = self.into_ctx();
            let mut result = StateProcessingResult::new();
            if let Some(change) = handler.process(&ctx) {
                result.merge_state_change(change);
            }
            return result;
        }

        // Match progress drives the late-game fatigue curve. Uses the
        // match half-time constant so debug / release builds both give
        // the correct 0..1 progression over their configured match length.
        let half_ms = MATCH_HALF_TIME_MS as f32;
        let full_ms = half_ms * 2.0;
        let match_progress = (self.context.total_match_time as f32 / full_ms).clamp(0.0, 1.0);
        let side_on_ball = self.tick_context.possession.held_by(self.player.team_id);
        let ball_dead = RestartHold::taker(self.tick_context).is_some();
        let condition_ctx = ConditionContext {
            in_state_time: self.in_state_time,
            player: self.player,
            conditions: &self.context.conditions,
            match_progress,
            side_on_ball,
            ball_dead,
        };

        // Process player conditions
        handler.process_conditions(condition_ctx);

        self.process_inner(handler)
    }

    pub fn process_inner<H: StateProcessingHandler>(self, handler: H) -> StateProcessingResult {
        let player_id = self.player.id;
        let need_extended_state_logging = self.player.use_extended_state_logging;

        let processing_ctx = self.into_ctx();
        let mut result = StateProcessingResult::new();

        // Give the keeper space to distribute: teammates open out and
        // opponents without a pressing duty leave his area. Ahead of
        // `ShapeDiscipline` — the attacking plan's box slots are inside
        // the area he has to vacate, so shaping this would pull him
        // straight back in. It also has to sit outside the `if let`,
        // because the states that stand still return no velocity at all
        // and a striker idling on the six-yard line is the case being
        // fixed. See [`KeeperReleaseSpace`].
        if let Some((out, effort)) = KeeperReleaseSpace::retreat(&processing_ctx) {
            result.velocity = Some(out);
            result.effort_floor = effort;
        } else if let Some(velocity) = handler.velocity(&processing_ctx) {
            // Positional discipline first: keep the state's own intent
            // inside the space the team plan gave this player. Applied
            // here — the one point every state's movement converges on —
            // rather than inside twenty state machines that cannot see
            // each other. See `ShapeDiscipline`.
            let (shaped, pull) = ShapeDiscipline::apply_with_pull(&processing_ctx, velocity);
            result.shape_recall_pull = pull;
            result.velocity = Some(shaped);
        }

        // Shape census — one sample per AI tick per player, at the single
        // point every state passes through. See `ShapeCensus`.
        #[cfg(feature = "match-logs")]
        {
            let moving = result.velocity.is_some_and(|v| v.magnitude() > 0.02);
            let anchor = processing_ctx.team().my_anchor();
            let axis_lag = processing_ctx.player.side.map_or(0.0, |s| {
                s.forward_delta(anchor.x, processing_ctx.player.position.x)
            });
            ShapeCensus::note(
                processing_ctx.player.state.compact_id(),
                (processing_ctx.player.position - anchor).magnitude(),
                axis_lag,
                moving,
            );
            Self::note_keeper_guard(&processing_ctx, moving);
            Self::note_keeper_motion(&processing_ctx, result.velocity);
            Self::note_keeper_excursion(&processing_ctx);
            Self::note_keeper_retreat(&processing_ctx, result.velocity);
        }

        // **He is taking a throw-in.** Ahead of the handler and instead
        // of it: the ball is in his hands and rides on his position, so
        // anything his state machine would do with it — a dribble, a run
        // into the shape, a step towards a marker — walks the throw-in
        // away from the line. See [`ThrowInDelivery`].
        if ThrowInDelivery::taking(&processing_ctx) {
            result.velocity = Some(Vector3::zeros());
            if let Some(throw) = ThrowInDelivery::deliver(&processing_ctx) {
                result.events.add(throw);
            }
            return result;
        }

        // **He is taking a kick-off.** Same reasoning, same restart
        // shape: the ball is dead on the centre mark and the only thing
        // he may do is play it, so his state machine — which would send a
        // lone striker off up the pitch with it — does not get the tick.
        // See [`KickoffDelivery`].
        if KickoffDelivery::taking(&processing_ctx) {
            result.velocity = Some(Vector3::zeros());
            if let Some(kick) = KickoffDelivery::deliver(&processing_ctx) {
                result.events.add(kick);
            }
            return result;
        }

        // **He is standing over a free kick or a penalty.** The same again:
        // he shoots it or plays it, and his state machine would walk it off
        // the mark. See [`SetPieceKick`].
        if SetPieceKick::taking(&processing_ctx) {
            result.velocity = Some(Vector3::zeros());
            if let Some(kick) = SetPieceKick::deliver(&processing_ctx) {
                result.events.add(kick);
            }
            return result;
        }

        if let Some(change) = handler.process(&processing_ctx) {
            // Extended per-player state trace — only a real transition is
            // worth a line; event-only results keep the current state.
            if need_extended_state_logging && let Some(state) = change.state {
                debug!("Player, Id={}, State {:?}", player_id, state);
            }
            // Keeper state churn. A transition out of a state he entered
            // less than 300 ms ago is not a decision he made, it is two
            // gates disagreeing — see [`KeeperMotionDiag`]. A self-return
            // is not a transition at all (states use it to hold, so the
            // event fires and `in_state_time` keeps running) and counting
            // those would drown the signal.
            #[cfg(feature = "match-logs")]
            if let PlayerState::Goalkeeper(from) = processing_ctx.player.state {
                if let Some(PlayerState::Goalkeeper(to)) =
                    change.state.filter(|s| *s != processing_ctx.player.state)
                {
                    let quick = processing_ctx.in_state_time <= 15;
                    KeeperMotionDiag::note_transition(quick);
                    // …and WHICH two states, because the scalar above has
                    // never once been enough to act on. See `KeeperPairDiag`.
                    KeeperPairDiag::note(from as usize, to as usize, quick);
                } else if change
                    .state
                    .is_some_and(|s| s != processing_ctx.player.state)
                {
                    KeeperMotionDiag::note_transition(processing_ctx.in_state_time <= 15);
                }
            }
            // Fold the handler's result in. `merge_state_change` moves the
            // events across WHETHER OR NOT a transition occurred — an
            // event-only result (state == None) must still reach the
            // EventDispatcher. Dropping those was the cause of the
            // CrossReceiving "ground ball rolls through the receiver" bug.
            result.merge_state_change(change);
        }

        result
    }

    /// One MOTION sample per keeper per AI tick, unconditionally — see
    /// [`KeeperMotionDiag`]. Deliberately not gated on the ball being in
    /// his third the way [`Self::note_keeper_guard`] is: the question this
    /// answers is what he does while it is NOT, which is most of a match.
    #[cfg(feature = "match-logs")]
    fn note_keeper_motion(ctx: &StateProcessingContext, velocity: Option<Vector3<f32>>) {
        #[cfg(feature = "match-logs")]
        use crate::mid_run_diag::KeeperMotionDiag;

        if !matches!(ctx.player.state, PlayerState::Goalkeeper(_)) {
            return;
        }
        let goal = ctx.ball().direction_to_own_goal();
        let ball = ctx.tick_context.positions.ball.position;
        let v = velocity.unwrap_or_else(Vector3::zeros);
        let speed = v.magnitude();
        KeeperMotionDiag::note_tick(
            KeeperMotionDiag::band((ball - goal).magnitude()),
            speed,
            speed <= 0.02,
            (ctx.player.position.x - goal.x).abs(),
        );
        // How sharply he is changing direction. A keeper adjusting his
        // angle turns gently; one being pulled between two targets by a
        // state machine that cannot make its mind up reverses, and that
        // is what reads from the stands as chasing the ball.
        if speed > 0.02 {
            let prev = ctx.tick_context.positions.players.velocity(ctx.player.id);
            if prev.magnitude() > 0.02 {
                let cos = (v.normalize().dot(&prev.normalize())).clamp(-1.0, 1.0);
                KeeperMotionDiag::note_heading(cos.acos());
            }
        }
    }

    /// One RETREAT sample per keeper per AI tick — see
    /// [`KeeperRetreatDiag`], which exists because the drawn defect
    /// *"he turns his back when there are opponents in the area"* has an
    /// engine half: the viewer only opens his heading when he is genuinely
    /// travelling, so how much of his recovery is spent above a jog with an
    /// attack arriving is the quantity a facing fix cannot see.
    ///
    /// ⚠ Read off the APPLIED velocity — last tick's, out of the position
    /// snapshot — and not off `result.velocity`, which is the state's
    /// REQUEST and is still to be capped by `goalkeeper_max_speed`, the
    /// carry model and the acceleration bound in
    /// [`PlayerState`](crate::r#match::PlayerState). A speed census taken
    /// on the request measures what the state machine asked for, which is
    /// not what anybody watching sees.
    #[cfg(feature = "match-logs")]
    fn note_keeper_retreat(ctx: &StateProcessingContext, _velocity: Option<Vector3<f32>>) {
        #[cfg(feature = "match-logs")]
        use crate::mid_run_diag::KeeperRetreatDiag;

        let PlayerState::Goalkeeper(gk_state) = ctx.player.state else {
            return;
        };
        let goal = ctx.ball().direction_to_own_goal();
        // A penalty area is 16.5 m deep, and RADIALLY from the goal centre
        // is how the viewer's own threat term reads it — one claim about
        // "there are men at my goal", not two. 132u = 16.5 m.
        const AREA_DEPTH: f32 = 132.0;
        let besieged = ctx
            .players()
            .opponents()
            .nearby_at(goal, AREA_DEPTH)
            .next()
            .is_some();
        let speed = ctx
            .tick_context
            .positions
            .players
            .velocity(ctx.player.id)
            .magnitude();
        KeeperRetreatDiag::note_tick(
            speed,
            gk_state == GoalkeeperState::ReturningToGoal,
            besieged,
            ctx.ball().distance(),
        );
    }

    /// One EXCURSION sample per keeper per AI tick, unconditionally — see
    /// [`KeeperExcursionDiag`]. Separate from [`Self::note_keeper_motion`]
    /// because that one, like every gate it was written alongside, measures
    /// the excursion on the DEPTH axis only: a keeper at the corner flag
    /// registers there as being on his goal line.
    #[cfg(feature = "match-logs")]
    fn note_keeper_excursion(ctx: &StateProcessingContext) {
        #[cfg(feature = "match-logs")]
        use crate::mid_run_diag::KeeperExcursionDiag as D;

        let PlayerState::Goalkeeper(gk_state) = ctx.player.state else {
            return;
        };
        let goal = ctx.ball().direction_to_own_goal();
        let keeper = ctx.player.position;
        let radial = (keeper - goal).magnitude();
        let lateral = (keeper.y - goal.y).abs();
        let depth = (keeper.x - goal.x).abs();
        // Half the width of a penalty area, in engine units: 40.32 m at
        // 8 units to the metre, halved.
        const HALF_AREA_WIDTH: f32 = 161.28;
        const AREA_DEPTH: f32 = 132.0;

        D::note(0);
        D::add(1, (radial * 100.0) as u64);
        D::peak(2, (radial * 100.0) as u64);
        D::add(3, (lateral * 100.0) as u64);
        D::peak(4, (lateral * 100.0) as u64);

        let band = if radial < 48.0 {
            0
        } else if radial < 88.0 {
            1
        } else if radial < 132.0 {
            2
        } else if radial < 200.0 {
            3
        } else if radial < 256.0 {
            4
        } else {
            5
        };
        D::note(5 + band);

        let wide = lateral > HALF_AREA_WIDTH;
        if wide {
            D::note(11);
        }
        if wide || depth > AREA_DEPTH {
            D::note(12);
        }

        if radial > 200.0 {
            if wide {
                D::note(13);
            }
            // …and was the ball even in play? A keeper fetching a ball that
            // has run out for his own goal kick walks wherever it went,
            // including to the corner flag, and he is entitled to: it is a
            // dead ball and nobody may touch it but him. Counted separately
            // so the residual in this census can be read for what it is
            // rather than as the behaviour the census was added to catch.
            if ctx.tick_context.ball.restart_taker.is_some() {
                D::note(26);
                if wide {
                    D::note(27);
                }
            }
            D::note(match gk_state {
                GoalkeeperState::ComingOut => 14,
                GoalkeeperState::Standing => 15,
                GoalkeeperState::Walking => 16,
                GoalkeeperState::ReturningToGoal => 17,
                GoalkeeperState::PreparingForSave => 18,
                _ => 19,
            });
            if !ctx.ball().is_owned() {
                D::note(23);
            } else if ctx.players().opponents().with_ball().next().is_some() {
                D::note(24);
            }
            let ball = ctx.tick_context.positions.ball.position;
            if (ball.y - goal.y).abs() > HALF_AREA_WIDTH {
                D::note(25);
            }
        }

        if matches!(gk_state, GoalkeeperState::ComingOut) {
            D::add(20, (radial * 100.0) as u64);
            D::note(21);
            D::peak(22, (radial * 100.0) as u64);
        }
    }

    /// One position sample per keeper per AI tick, on ticks where the ball
    /// is live in his defensive third. See [`KeeperGuardDiag`] for what the
    /// numbers mean and why an event counter cannot answer the question.
    #[cfg(feature = "match-logs")]
    fn note_keeper_guard(ctx: &StateProcessingContext, moving: bool) {
        #[cfg(feature = "match-logs")]
        use crate::mid_run_diag::KeeperGuardDiag;

        let PlayerState::Goalkeeper(gk_state) = ctx.player.state else {
            return;
        };
        let goal = ctx.ball().direction_to_own_goal();
        let ball = ctx.tick_context.positions.ball.position;
        // Live ball, in the third he is responsible for. 300u = 37.5 m.
        if (ball - goal).magnitude() > 300.0 || !ctx.ball().on_own_side() {
            return;
        }

        let keeper = ctx.player.position;
        let to_ball = ball - goal;
        let span = to_ball.norm();
        let rel = keeper - goal;
        // Perpendicular distance from the goal-centre→ball line: the
        // bisector he is supposed to be standing on.
        let off_angle = if span > 1.0 {
            (rel.x * to_ball.y - rel.y * to_ball.x).abs() / span
        } else {
            0.0
        };
        let ball_wide = ball.y - goal.y;
        let keeper_wide = keeper.y - goal.y;

        KeeperGuardDiag::note(0);
        KeeperGuardDiag::add(1, (off_angle * 100.0).max(0.0) as u64);
        KeeperGuardDiag::add(2, ((keeper.x - goal.x).abs() * 100.0) as u64);
        // Does reading the game buy anything? Split the same measurement
        // by the keeper's own positioning composite — the one that blends
        // positioning / anticipation / decisions / concentration.
        let read = GoalkeeperSkillProfile::from_ctx(ctx).positioning;
        let (ticks_slot, sum_slot) = if read >= 0.55 {
            (13, 14)
        } else if read <= 0.40 {
            (15, 16)
        } else {
            (usize::MAX, usize::MAX)
        };
        KeeperGuardDiag::note(ticks_slot);
        KeeperGuardDiag::add(sum_slot, (off_angle * 100.0).max(0.0) as u64);
        KeeperGuardDiag::add(21, (read * 1000.0).max(0.0) as u64);
        // Ball 5 m or more off centre and he is displaced toward the far
        // post. There is no reading of the game in which that is right.
        if ball_wide.abs() > 40.0
            && keeper_wide.abs() > 10.0
            && ball_wide.signum() != keeper_wide.signum()
        {
            KeeperGuardDiag::note(3);
        }
        if !moving {
            KeeperGuardDiag::note(4);
        }

        // A man carrying the ball at him, inside 25 m — the situation the
        // report is about.
        let carrier = ctx
            .players()
            .opponents()
            .with_ball()
            .next()
            .is_some_and(|o| (o.position - keeper).magnitude() < 200.0);
        if carrier {
            KeeperGuardDiag::note(5);
            KeeperGuardDiag::add(9, (off_angle * 100.0).max(0.0) as u64);
            match gk_state {
                GoalkeeperState::ComingOut => KeeperGuardDiag::note(6),
                GoalkeeperState::ReturningToGoal => KeeperGuardDiag::note(7),
                GoalkeeperState::Standing | GoalkeeperState::Walking => KeeperGuardDiag::note(8),
                _ => {}
            }
        }
    }

    pub fn into_ctx(self) -> StateProcessingContext<'p> {
        StateProcessingContext::from(self)
    }

    /// Immutable view of the same situation [`Self::process`] will hand
    /// the state handler. `process` consumes the processor, so a
    /// per-group dispatcher that needs to inspect the context before
    /// (or alongside) dispatching reads it here instead.
    pub fn ctx(&self) -> StateProcessingContext<'_> {
        StateProcessingContext {
            in_state_time: self.in_state_time,
            player: self.player,
            context: self.context,
            tick_context: self.tick_context,
        }
    }
}

pub struct ConditionContext<'sp> {
    pub in_state_time: u64,
    pub player: &'sp mut MatchPlayer,
    /// The weather and the pitch: heat and mud tire legs faster.
    pub conditions: &'sp EnvModifiers,
    /// Match progress 0.0..1.0 (0 = kickoff, 1.0 = 90'). Feeds the
    /// second-half fatigue-curve: recovery slows and sprint cost rises
    /// as the match progresses, so late-game players genuinely fade.
    pub match_progress: f32,
    pub side_on_ball: bool,
    pub ball_dead: bool,
}

pub struct StateProcessingContext<'sp> {
    pub in_state_time: u64,
    pub player: &'sp MatchPlayer,
    pub context: &'sp MatchContext,
    pub tick_context: &'sp GameTickContext,
}

impl<'sp> StateProcessingContext<'sp> {
    #[inline]
    pub fn ball(&'sp self) -> BallOperationsImpl<'sp> {
        BallOperationsImpl::new(self)
    }

    #[inline]
    pub fn player(&'sp self) -> PlayerOperationsImpl<'sp> {
        PlayerOperationsImpl::new(self)
    }

    #[inline]
    pub fn players(&'sp self) -> PlayersOperationsImpl<'sp> {
        PlayersOperationsImpl::new(self)
    }

    #[inline]
    pub fn team(&'sp self) -> TeamOperationsImpl<'sp> {
        TeamOperationsImpl::new(self)
    }

    #[inline]
    pub fn memory(&self) -> &PlayerMemory {
        &self.player.memory
    }

    #[inline]
    pub fn current_tick(&self) -> u64 {
        self.context.current_tick()
    }
}

impl<'sp> From<StateProcessor<'sp>> for StateProcessingContext<'sp> {
    fn from(value: StateProcessor<'sp>) -> Self {
        StateProcessingContext {
            in_state_time: value.in_state_time,
            player: value.player,
            context: value.context,
            tick_context: value.tick_context,
        }
    }
}

pub struct StateProcessingResult {
    pub state: Option<PlayerState>,
    pub velocity: Option<Vector3<f32>>,
    pub events: EventCollection,
    /// Propagated up from the per-state `StateChangeResult`. Consumed by
    /// `state.rs` to bump `player.tackle_cooldown`.
    pub start_tackle_cooldown: bool,
    /// …and the goalkeeper's much shorter one. See
    /// [`StateChangeResult::start_keeper_cooldown`].
    pub start_keeper_cooldown: bool,
    /// The side a goalkeeper has committed a dive to. See
    /// [`StateChangeResult::dive_aim`].
    pub dive_aim: Option<f32>,
    /// See [`StateChangeResult::claim_intent`].
    pub claim_intent: Option<ClaimIntent>,
    /// Tagged reason to attach to the next Shoot event fired by this
    /// player. Matches the pass-reason pattern. Written to
    /// `player.pending_shot_reason` by `state.rs` so the Shooting state
    /// can read it when composing the event.
    pub shot_reason: Option<&'static str>,
    /// How hard `ShapeDiscipline` is recalling this player, 0..`MAX_PULL`.
    ///
    /// Consumed by `state.rs` as a FLOOR on the movement speed cap. The
    /// recall is built at the player's full top speed on purpose — the
    /// thing being modelled is a recovery run — but the cap that follows
    /// is keyed to whatever state he happens to be drifting in, and those
    /// are the low tiers: `Standing` is `Recovery` (0.12) and `Returning`
    /// / `CreatingSpace` are `Moderate` (0.52). So a forward 17 m out of
    /// shape was recalled at full speed and then throttled to an amble,
    /// which is precisely what the tether exists to stop. Without this
    /// floor the block measured **54.2 m while defending against a
    /// planned 31.3 m and a real 35-45 m**.
    pub shape_recall_pull: f32,
    /// A second FLOOR on the movement speed cap, for velocities imposed
    /// from outside the state machine.
    ///
    /// Same mechanism and the same reason as `shape_recall_pull`: the cap
    /// `state.rs` applies is keyed to whatever `ActivityIntensity` the
    /// player's CURRENT state declared, and the low tiers are near-total
    /// (`Recovery` is 0.12 of top speed). An override that replaces the
    /// state's own velocity is therefore served at the pace of a state it
    /// is no longer following — a striker told to leave the keeper's area
    /// while nominally `Standing` backs away at a twelfth of walking pace.
    /// See [`KeeperReleaseSpace`].
    pub effort_floor: f32,
    /// He went in and did not get it. See [`StateChangeResult::missed_challenge`].
    pub missed_challenge: Option<ChallengeKind>,
    /// See [`StateChangeResult::staged_challenge`].
    pub staged_challenge: Option<ChallengeKind>,
}

impl Default for StateProcessingResult {
    fn default() -> Self {
        Self::new()
    }
}

impl StateProcessingResult {
    pub fn new() -> Self {
        StateProcessingResult {
            state: None,
            velocity: None,
            events: EventCollection::new(),
            start_tackle_cooldown: false,
            start_keeper_cooldown: false,
            dive_aim: None,
            claim_intent: None,
            shot_reason: None,
            shape_recall_pull: 0.0,
            effort_floor: 0.0,
            missed_challenge: None,
            staged_challenge: None,
        }
    }

    /// Fold a per-state [`StateChangeResult`] into this processing result.
    ///
    /// Events propagate together with a state transition. The tackle-
    /// cooldown and shot-reason side-channels propagate unconditionally —
    /// they're consumed regardless of whether the state changed.
    ///
    /// EVENTS REQUIRE A TRANSITION. A handler that emits an event without
    /// one (`state == None`) has that event dropped. This is a real
    /// constraint on state authors, not an accident: propagating
    /// event-only results globally un-masks goalkeeper save events the
    /// engine's scoring calibration was built around (GK saves jump from
    /// ~54% to ~96% of shots on target and dev_match goals/match collapse
    /// ~10×, 0.60 → 0.05), so the contract stays as-is until a dedicated
    /// recalibration pass.
    ///
    /// The one state that violated it — `ForwardCrossReceivingState`'s
    /// ground-ball `RequestBallReceive`, which is why cutbacks rolled
    /// straight through the receiver — now pairs its event with the state
    /// the forward actually moves into. `event_only_result_is_dropped`
    /// below pins the contract so the next author hits a failing test
    /// rather than a silently vanishing event.
    pub fn merge_state_change(&mut self, change: StateChangeResult) {
        self.start_tackle_cooldown = change.start_tackle_cooldown;
        self.start_keeper_cooldown = change.start_keeper_cooldown;
        self.dive_aim = change.dive_aim;
        self.claim_intent = change.claim_intent;
        self.shot_reason = change.shot_reason;
        self.missed_challenge = change.missed_challenge;
        self.staged_challenge = change.staged_challenge;
        if change.state.is_some() {
            self.state = change.state;
            self.events = change.events;
        }
    }
}

pub struct StateChangeResult {
    pub state: Option<PlayerState>,

    pub events: EventCollection,

    /// Defender signalled "I just attempted a tackle" — the state.rs
    /// update loop consumes this and bumps `player.tackle_cooldown` so
    /// the next ~100 ticks of Tackling-state entries short-circuit
    /// without rolling an attempt. Must live on the result (not be
    /// applied directly in the state) because `ctx.player` is an
    /// immutable borrow inside the state processor.
    pub start_tackle_cooldown: bool,
    /// Same signal for a GOALKEEPER who has just gone to ground at a
    /// carrier's feet. Its own flag because the two cooldowns are wildly
    /// different lengths and for different reasons: a defender's is thirty
    /// seconds and exists to hold the whole team's tackle COUNT down to a
    /// realistic one, while a keeper's is a few seconds and exists only so
    /// that a smother he loses does not repeat on the tick he gets up. Sharing
    /// the defender's constant would leave a beaten keeper standing and
    /// watching the next man through for half a minute.
    /// See `MatchPlayer::start_keeper_cooldown`.
    pub start_keeper_cooldown: bool,
    /// **Where a goalkeeper has committed a dive to**, as a `y` on the
    /// goal line, carried with the transition into `Diving`.
    ///
    /// A penalty is a guess made at the strike, and the guess has to be
    /// rolled once and then kept: `Diving` re-aims every tick, so a side
    /// re-rolled per tick is a keeper changing his mind in mid-air. It
    /// rides the result for the same reason the cooldown does — the state
    /// that decides it holds `ctx.player` immutably — and
    /// `PlayerMatchState::process` writes it onto `MatchPlayer::dive_aim`
    /// as he leaves his feet. See `KeeperPenaltyStance`.
    pub dive_aim: Option<f32>,
    /// How a goalkeeper committing to a high ball means to play it, carried
    /// onto `MatchPlayer::claim_intent` the same way.
    pub claim_intent: Option<ClaimIntent>,
    /// Tag the NEXT Shoot event fired by this player with this reason.
    /// Set by transitions to the Shooting state so the resulting
    /// Shoot event carries the decision-path context. Mirrors how
    /// pass events carry `with_reason(...)` — see Shooting state
    /// for the consumer.
    pub shot_reason: Option<&'static str>,
    /// He went in and did not get it. Carried on the result for the same
    /// reason as the cooldown, and `PlayerMatchState::process` hands it to
    /// `MatchPlayer::on_challenge_missed`.
    pub missed_challenge: Option<ChallengeKind>,
    /// The challenge he is going into: staged on him for the challenging
    /// state, which rolls it once, on entry, in the same tick.
    pub staged_challenge: Option<ChallengeKind>,
}

impl Default for StateChangeResult {
    fn default() -> Self {
        Self::new()
    }
}

impl StateChangeResult {
    pub fn new() -> Self {
        StateChangeResult {
            state: None,
            events: EventCollection::new(),
            start_tackle_cooldown: false,
            start_keeper_cooldown: false,
            dive_aim: None,
            claim_intent: None,
            shot_reason: None,
            missed_challenge: None,
            staged_challenge: None,
        }
    }

    /// The challenge he goes into: see [`Self::staged_challenge`].
    pub fn with_staged_challenge(mut self, kind: ChallengeKind) -> Self {
        self.staged_challenge = Some(kind);
        self
    }

    /// He went in and missed. `MatchPlayer::on_challenge_missed` takes it from
    /// here.
    pub fn with_missed_challenge(kind: ChallengeKind) -> Self {
        StateChangeResult {
            missed_challenge: Some(kind),
            ..Self::new()
        }
    }

    /// Tag the next Shoot event fired by this player with `reason`.
    /// Fluent helper to keep transition sites readable —
    /// `StateChangeResult::with_forward_state(Shooting).with_shot_reason("FWD_PRIO_06")`.
    pub fn with_shot_reason(mut self, reason: &'static str) -> Self {
        self.shot_reason = Some(reason);
        self
    }

    #[cfg_attr(feature = "match-logs", track_caller)]
    pub fn with(state: PlayerState) -> Self {
        #[cfg(feature = "match-logs")]
        DoorCensus::note(Location::caller());
        StateChangeResult {
            state: Some(state),
            ..Self::new()
        }
    }

    #[cfg_attr(feature = "match-logs", track_caller)]
    pub fn with_goalkeeper_state(state: GoalkeeperState) -> Self {
        #[cfg(feature = "match-logs")]
        DoorCensus::note(Location::caller());
        StateChangeResult {
            state: Some(Goalkeeper(state)),
            ..Self::new()
        }
    }

    #[cfg_attr(feature = "match-logs", track_caller)]
    pub fn with_goalkeeper_state_and_event(state: GoalkeeperState, event: Event) -> Self {
        #[cfg(feature = "match-logs")]
        DoorCensus::note(Location::caller());
        StateChangeResult {
            state: Some(Goalkeeper(state)),
            events: EventCollection::with_event(event),
            ..Self::new()
        }
    }

    #[cfg_attr(feature = "match-logs", track_caller)]
    pub fn with_defender_state(state: DefenderState) -> Self {
        #[cfg(feature = "match-logs")]
        DoorCensus::note(Location::caller());
        StateChangeResult {
            state: Some(Defender(state)),
            ..Self::new()
        }
    }

    #[cfg_attr(feature = "match-logs", track_caller)]
    pub fn with_defender_state_and_event(state: DefenderState, event: Event) -> Self {
        #[cfg(feature = "match-logs")]
        DoorCensus::note(Location::caller());
        StateChangeResult {
            state: Some(Defender(state)),
            events: EventCollection::with_event(event),
            ..Self::new()
        }
    }

    #[cfg_attr(feature = "match-logs", track_caller)]
    pub fn with_midfielder_state(state: MidfielderState) -> Self {
        #[cfg(feature = "match-logs")]
        DoorCensus::note(Location::caller());
        StateChangeResult {
            state: Some(Midfielder(state)),
            ..Self::new()
        }
    }

    #[cfg_attr(feature = "match-logs", track_caller)]
    pub fn with_midfielder_state_and_event(state: MidfielderState, event: Event) -> Self {
        #[cfg(feature = "match-logs")]
        DoorCensus::note(Location::caller());
        StateChangeResult {
            state: Some(Midfielder(state)),
            events: EventCollection::with_event(event),
            ..Self::new()
        }
    }

    #[cfg_attr(feature = "match-logs", track_caller)]
    pub fn with_forward_state(state: ForwardState) -> Self {
        #[cfg(feature = "match-logs")]
        DoorCensus::note(Location::caller());
        StateChangeResult {
            state: Some(Forward(state)),
            ..Self::new()
        }
    }

    #[cfg_attr(feature = "match-logs", track_caller)]
    pub fn with_forward_state_and_event(state: ForwardState, event: Event) -> Self {
        #[cfg(feature = "match-logs")]
        DoorCensus::note(Location::caller());
        StateChangeResult {
            state: Some(Forward(state)),
            events: EventCollection::with_event(event),
            ..Self::new()
        }
    }

    pub fn with_event(event: Event) -> Self {
        StateChangeResult {
            events: EventCollection::with_event(event),
            ..Self::new()
        }
    }

    pub fn with_events(events: EventCollection) -> Self {
        StateChangeResult {
            events,
            ..Self::new()
        }
    }
}

#[cfg(test)]
mod merge_tests {
    use super::{StateChangeResult, StateProcessingResult};
    use crate::r#match::events::Event;
    use crate::r#match::forwarders::states::ForwardState;
    use crate::r#match::player::events::PlayerEvent;
    use crate::r#match::player::state::PlayerState;
    use std::fs::read_dir;
    use std::fs::read_to_string;
    use std::path::Path;

    #[test]
    fn state_transition_with_event_propagates_both() {
        // A transition that also carries an event keeps both halves — this
        // is how every save / shot / pass event reaches the dispatcher.
        let mut result = StateProcessingResult::new();
        result.merge_state_change(StateChangeResult::with_forward_state_and_event(
            ForwardState::Heading,
            Event::PlayerEvent(PlayerEvent::RequestBallReceive(3)),
        ));

        assert_eq!(
            result.state,
            Some(PlayerState::Forward(ForwardState::Heading))
        );
        assert!(result.events.has_events());
    }

    #[test]
    fn event_only_result_is_dropped() {
        // The merge contract: events ride along with a transition. An
        // event with no state change is NOT propagated — propagating them
        // globally un-masks goalkeeper save events and collapses scoring
        // (see `merge_state_change`). If this assertion ever flips, it
        // must land together with a GK recalibration.
        //
        // State authors: if you need to emit an event, transition. The
        // `with_*_state_and_event` constructors exist for exactly this.
        let mut result = StateProcessingResult::new();
        result.merge_state_change(StateChangeResult::with_event(Event::PlayerEvent(
            PlayerEvent::RequestBallReceive(7),
        )));

        assert!(result.state.is_none());
        assert!(
            !result.events.has_events(),
            "event-only results are dropped (see merge_state_change)"
        );
    }

    #[test]
    fn no_state_emits_an_event_without_transitioning() {
        // Source-level guard for the merge contract above: an
        // `event_only` result is silently discarded, so no state handler
        // may construct one. `ForwardCrossReceivingState` used to, and its
        // ground-ball receive request vanished every time — cutbacks
        // rolled straight through the forward.
        let states_dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("src")
            .join("match")
            .join("engine")
            .join("player")
            .join("strategies");

        struct Scanner;
        impl Scanner {
            fn walk(dir: &Path, hits: &mut Vec<String>) {
                let Ok(entries) = read_dir(dir) else {
                    return;
                };
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.is_dir() {
                        Self::walk(&path, hits);
                        continue;
                    }
                    if path.extension().and_then(|e| e.to_str()) != Some("rs") {
                        continue;
                    }
                    // The processor itself defines and tests the helpers.
                    if path.file_name().and_then(|f| f.to_str()) == Some("processor.rs") {
                        continue;
                    }
                    let Ok(src) = read_to_string(&path) else {
                        continue;
                    };
                    if src.contains("StateChangeResult::with_event(")
                        || src.contains("StateChangeResult::with_events(")
                    {
                        hits.push(path.display().to_string());
                    }
                }
            }
        }

        let mut hits = Vec::new();
        Scanner::walk(&states_dir, &mut hits);
        assert!(
            hits.is_empty(),
            "state handler(s) build an event-only StateChangeResult, whose events \
             the merge drops — pair the event with a transition via \
             `with_*_state_and_event`: {hits:?}"
        );
    }

    #[test]
    fn side_channels_propagate_without_state_change() {
        // The tackle-cooldown and shot-reason side-channels DO propagate
        // regardless of state — a tackle that keeps the current state still
        // starts its cooldown.
        let mut result = StateProcessingResult::new();
        let mut change = StateChangeResult::new();
        change.start_tackle_cooldown = true;
        change.shot_reason = Some("TEST");
        result.merge_state_change(change);

        assert!(result.start_tackle_cooldown);
        assert_eq!(result.shot_reason, Some("TEST"));
        assert!(result.state.is_none());
    }
}
