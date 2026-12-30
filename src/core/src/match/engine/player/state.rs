use crate::PlayerFieldPositionGroup;
use crate::club::player::skills::GoalkeeperSpeedContext;
#[cfg(feature = "match-logs")]
use crate::r#match::PlayerSide;
use crate::r#match::defenders::states::DefenderState;
use crate::r#match::engine::ball::ball::AerialReach;
#[cfg(feature = "match-logs")]
use crate::r#match::engine::ball::ball::flight_diag::FlightDiag;
use crate::r#match::events::EventCollection;
use crate::r#match::forwarders::states::ForwardState;
use crate::r#match::goalkeepers::states::shared::{KeeperDebug, KeeperSplitStep};
use crate::r#match::goalkeepers::states::state::GoalkeeperState;
use crate::r#match::midfielders::states::MidfielderState;
#[cfg(feature = "match-logs")]
use crate::r#match::player::diagnostics::keeper_census::ClaimEnd;
#[cfg(feature = "match-logs")]
use crate::r#match::player::diagnostics::motion_diag::StateCensus;
use crate::r#match::player::keeper_motion::LowInterception;
#[cfg(feature = "match-logs")]
use crate::r#match::player::strategies::players::ops::forward_shot_decision::time_band_diag::QUEUED_SHOT_LOST;
#[cfg(feature = "match-logs")]
use crate::r#match::player::strategies::players::ops::forward_shot_decision::time_band_diag::TimeBandDiag;
use crate::r#match::player::strategies::players::ops::skill_composites as sc;
use crate::r#match::player::transition::TransitionSource;
use crate::r#match::shared_states::{
    ChallengeKind, ClosingPoint, LooseBallChase, OffBallSpacing, ShapeTempo,
};
use crate::r#match::{
    Ball, ClaimIntent, GameTickContext, MatchContext, MatchPlayer, MovementEffort,
    PassOriginRestart, StateProcessingContext, StateProcessingResult,
};
#[cfg(feature = "match-logs")]
use crate::mid_run_diag::KeeperActionDiag;
#[cfg(feature = "match-logs")]
use std::sync::atomic::Ordering;

use nalgebra::Vector3;
use std::fmt::Display;
use std::fmt::Formatter;
use std::fmt::Result;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PlayerState {
    Injured,
    Recovering,
    Goalkeeper(GoalkeeperState),
    Defender(DefenderState),
    Midfielder(MidfielderState),
    Forward(ForwardState),
}

impl PlayerState {
    pub(crate) fn is_intercepting(self) -> bool {
        matches!(
            self,
            Self::Defender(DefenderState::Intercepting)
                | Self::Midfielder(MidfielderState::Intercepting)
                | Self::Forward(ForwardState::Intercepting)
        )
    }

    /// Closing a man down or going in on him — what makes a carry past him
    /// a take-on rather than a run past somebody who was standing there.
    pub fn is_challenging(&self) -> bool {
        matches!(
            self,
            PlayerState::Defender(
                DefenderState::Pressing | DefenderState::Jockeying | DefenderState::Tackling
            ) | PlayerState::Midfielder(
                MidfielderState::Pressing | MidfielderState::Jockeying | MidfielderState::Tackling
            ) | PlayerState::Forward(
                ForwardState::Pressing | ForwardState::Jockeying | ForwardState::Tackling
            )
        )
    }

    /// Cheap integer ID for fast dedup — avoids `to_string()` allocation.
    /// Each (outer variant, inner variant) pair maps to a unique u16.
    ///
    /// Replays store a state's display name, not this id, so it is an
    /// in-process key: the census tables and the transition recorder index
    /// on it. The inner `*s as u16` reads the inner enum's **explicit**
    /// discriminant (every state enum pins them), and `compact_id_snapshot`
    /// in this file's tests fails loudly if any value drifts — so it never
    /// silently depends on variant order.
    #[inline]
    pub fn compact_id(&self) -> u16 {
        match self {
            PlayerState::Injured => 0,
            PlayerState::Recovering => 1,
            PlayerState::Goalkeeper(s) => 100 + (*s as u16),
            PlayerState::Defender(s) => 200 + (*s as u16),
            PlayerState::Midfielder(s) => 300 + (*s as u16),
            PlayerState::Forward(s) => 400 + (*s as u16),
        }
    }

    /// Length of any table indexed by `compact_id`: the forward band is the
    /// highest, and its `ALL` ends on its highest discriminant.
    pub const COMPACT_SLOTS: usize =
        400 + ForwardState::ALL[ForwardState::ALL.len() - 1] as usize + 1;

    /// Every state in the engine's universe, role-then-declaration order.
    /// The single source of truth for the transition-graph audit and the
    /// compact-id stability snapshot. Built from each role's `ALL`
    /// registry, so adding a state in one place flows through here.
    pub fn all() -> Vec<PlayerState> {
        let mut states = Vec::with_capacity(
            2 + GoalkeeperState::ALL.len()
                + DefenderState::ALL.len()
                + MidfielderState::ALL.len()
                + ForwardState::ALL.len(),
        );
        states.push(PlayerState::Injured);
        states.push(PlayerState::Recovering);
        states.extend(GoalkeeperState::ALL.map(PlayerState::Goalkeeper));
        states.extend(DefenderState::ALL.map(PlayerState::Defender));
        states.extend(MidfielderState::ALL.map(PlayerState::Midfielder));
        states.extend(ForwardState::ALL.map(PlayerState::Forward));
        states
    }

    /// States a player may occupy with no inbound transition: the per-role
    /// kickoff defaults the match *starts* in (via `set_default_state`)
    /// before any transition fires. The transition-graph audit exempts
    /// these from the "every state has an inbound edge" rule.
    pub fn entry_states() -> [PlayerState; 4] {
        [
            PlayerState::Goalkeeper(GoalkeeperState::Standing),
            PlayerState::Defender(DefenderState::Standing),
            PlayerState::Midfielder(MidfielderState::Standing),
            PlayerState::Forward(ForwardState::Standing),
        ]
    }

    /// States reserved / not wired into the in-match state machine.
    ///
    /// Empty: every state in the universe is now reachable. The audit
    /// treats reserved states as both entry (no inbound required) and
    /// terminal (no outbound required); keeping the hook (rather than
    /// deleting it) means a future placeholder state has a documented
    /// home instead of silently tripping the reachability guard.
    pub fn reserved_states() -> [PlayerState; 0] {
        []
    }

    /// True while the player is mid-way through a physical action that a
    /// real footballer cannot abort: a keeper already committed to a dive
    /// or a claim, a header already launched, a clearance, shot or cross
    /// being struck.
    ///
    /// The engine's out-of-band loose-ball redirects (the universal
    /// `should_force_takeball` override and the ball's `TakeMe` signal)
    /// used to yank players out of exactly these states — the observed
    /// transition graph carried `Goalkeeper: Diving -> Take Ball`,
    /// `Forward: Heading -> Take Ball` and `Defender: Tackling -> Take
    /// Ball` edges. Committed players are skipped by those redirects AND
    /// excluded from the loose-ball chase table
    /// ([`LooseBallChase`](crate::r#match::LooseBallChase)), so the
    /// designation passes to the next-closest teammate instead of
    /// stranding the ball.
    ///
    /// Deliberately narrow: only sub-second actions belong here. Longer
    /// deliberative states (`Passing`, `Distributing`,
    /// `SwitchingPlay`) stay interruptible so a player can never be
    /// frozen out of a chase for a meaningful stretch of play. Even if
    /// every nearby player were committed, the per-state
    /// `is_best_player_to_chase_ball` path still claims loose balls, so
    /// this can never deadlock possession.
    /// Any of the four position-group TakeBall states — the loose-ball
    /// chase. Used by the stall diagnostic to separate "a state everybody
    /// passes through on the way into possession" from "a state that
    /// holds the ball and does nothing".
    pub fn is_take_ball(&self) -> bool {
        matches!(
            self,
            PlayerState::Goalkeeper(GoalkeeperState::TakeBall)
                | PlayerState::Defender(DefenderState::TakeBall)
                | PlayerState::Midfielder(MidfielderState::TakeBall)
                | PlayerState::Forward(ForwardState::TakeBall)
        )
    }

    /// **This state plays the ball IN THE AIR.**
    ///
    /// The one thing that lifts a strike's reach off the boot and onto
    /// the player's jumping ceiling — see
    /// [`PlayerReach::can_strike`](crate::r#match::engine::ball::ball::PlayerReach).
    ///
    /// Real football, in one line: a ball above the boot is either
    /// brought down and then kicked, or played first time with the head
    /// — and the second of those is a DECISION somebody takes, not
    /// something a Running state does by accident. Measured before this
    /// existed, the engine played 18 passes and 5 clearances a match off
    /// the top of somebody's head from states that had decided nothing of
    /// the kind, and struck 210 passes a match from between the knee and
    /// the head against a real few-percent volley share.
    ///
    /// The heading states are the outfield half. The keeper's is his
    /// aerial work — the punch, the standing leap at a cross, the dive,
    /// the claim — every one of which already carries its own leap bar
    /// (`KeeperAerialClaim::leap_ceiling`), so this only agrees with what
    /// those states have already decided. `AttackingCorner` is here
    /// because it owns its own header: the corner contest's winners are
    /// usually in it, and `apply_pending_aerial_strike` deliberately does
    /// not override it.
    pub fn strikes_in_the_air(&self) -> bool {
        matches!(
            self,
            PlayerState::Defender(DefenderState::Heading | DefenderState::AttackingCorner)
                | PlayerState::Midfielder(MidfielderState::Heading)
                | PlayerState::Forward(ForwardState::Heading)
                | PlayerState::Goalkeeper(
                    GoalkeeperState::Punching
                        | GoalkeeperState::Jumping
                        | GoalkeeperState::Diving
                        | GoalkeeperState::Catching
                )
        )
    }

    pub fn is_committed_action(&self) -> bool {
        match self {
            // An injured player is on the floor — they chase nothing.
            PlayerState::Injured => true,
            // Nor does a man getting back up from a challenge he missed.
            PlayerState::Recovering => true,
            // Only the strike itself — the dive, the leap, the punch, the
            // claim. `PreparingForSave` is deliberately NOT here: it is a
            // set STANCE the keeper can hold for a long time, not an
            // un-abortable action, and freezing them in it stops them
            // coming off their line for a loose ball. `HoldingBall` is
            // likewise excluded — the ball is owned, so the loose-ball
            // redirects cannot fire anyway.
            // A keeper on the floor getting up is in the same position as a
            // man recovering from a challenge.
            PlayerState::Goalkeeper(s) => matches!(
                s,
                GoalkeeperState::Diving
                    | GoalkeeperState::Jumping
                    | GoalkeeperState::Catching
                    | GoalkeeperState::Punching
                    | GoalkeeperState::GettingUp
            ),
            // ⚠ `Tackling` IS NOT ONE. It is CONTAINMENT.
            //
            // The challenge itself resolves and transitions out inside a
            // single `process()` — there is no multi-tick lunge to
            // protect. What the flag actually froze was up to 600 ms of
            // standing a carrier up, during which the defender was
            // dropped from the chase table, ignored the loose-ball
            // override and the `TakeMe` redirect, and was exempt from the
            // transition-reversal hold that damps every other two-cycle
            // in the engine. A man jockeying two metres from a ball that
            // has just come loose is precisely the man who should go for
            // it.
            PlayerState::Defender(s) => matches!(
                s,
                DefenderState::Heading
                    | DefenderState::Clearing
                    | DefenderState::Shooting
                    | DefenderState::Crossing
                    | DefenderState::AttackingCorner
            ),
            PlayerState::Midfielder(s) => matches!(
                s,
                MidfielderState::Heading
                    | MidfielderState::Shooting
                    | MidfielderState::DistanceShooting
                    | MidfielderState::Crossing
            ),
            PlayerState::Forward(s) => matches!(
                s,
                ForwardState::Shooting
                    | ForwardState::Finishing
                    | ForwardState::Heading
                    | ForwardState::Crossing
            ),
        }
    }
}

impl Display for PlayerState {
    fn fmt(&self, f: &mut Formatter) -> Result {
        match self {
            PlayerState::Injured => write!(f, "Injured"),
            PlayerState::Recovering => write!(f, "Recovering"),
            PlayerState::Goalkeeper(state) => write!(f, "Goalkeeper: {}", state),
            PlayerState::Defender(state) => write!(f, "Defender: {}", state),
            PlayerState::Midfielder(state) => write!(f, "Midfielder: {}", state),
            PlayerState::Forward(state) => write!(f, "Forward: {}", state),
        }
    }
}

/// How long a player is committed to a decision before he is allowed to
/// simply undo it.
///
/// # The problem this exists for
///
/// The engine re-runs every player's full decision tree on every AI tick
/// — one every 20 ms. Nothing anywhere required a decision to survive
/// longer than that. Measured over a real match (`dev_match trace`), the
/// consequence was that **90% of all state transitions left the state
/// after one tick or less**, players changed state ~9 times a second, and
/// **73% of transitions went straight back to the state just left**.
///
/// The cause is always the same shape: two states answering one question
/// with slightly different predicates, so a player satisfies both at
/// once. `Pressing` commits to a challenge inside 25u while `Tackling`
/// breaks off outside 10u; `Returning` finishes its run at 80u from the
/// mark while `Running` sends it back whenever the ball is 50u away. Each
/// such pair is a two-cycle with no exit, and the engine has a dozen of
/// them. The worst are worth fixing individually — and are fixed — but
/// the defect is structural: nothing was stopping the machine from
/// oscillating in the first place.
///
/// # The constraint
///
/// A footballer cannot reverse a decision faster than they can make one.
/// Choice reaction time in sport is ~150-250 ms; the engine's decision
/// tick is 20 ms, so re-deciding every tick is not a modelling choice,
/// it is physically impossible. This applies that latency — and only to
/// the pathological case: a transition BACK to the state the player just
/// came from, while the current decision is still younger than his own
/// reaction time. Any transition to a genuinely new state is untouched,
/// so nothing here can trap a player anywhere.
///
/// Latency is the player's own: reading the game quickly is what
/// `decisions`, `anticipation` and `concentration` describe, so a sharp
/// midfielder corrects himself in ~120 ms and a poor one takes ~200 ms.
pub struct DecisionCommitment;

impl DecisionCommitment {
    /// Reaction latency in AI ticks (one AI tick = 20 ms of match time).
    /// 6 ticks = 120 ms for an elite reader of the game, 10 ticks =
    /// 200 ms for a poor one — the human choice-reaction band.
    const FASTEST_TICKS: f32 = 6.0;
    const SLOWEST_TICKS: f32 = 10.0;

    /// This player's own latency before he may reverse a decision.
    fn latency_ticks(player: &MatchPlayer) -> u64 {
        let m = &player.skills.mental;
        // Mean of the three attributes that describe how fast a player
        // reads a changing picture, on 1..20.
        let sharpness = ((m.decisions + m.anticipation + m.concentration) / 3.0).clamp(1.0, 20.0);
        let t = (sharpness - 1.0) / 19.0;
        (Self::SLOWEST_TICKS - t * (Self::SLOWEST_TICKS - Self::FASTEST_TICKS)).round() as u64
    }

    /// Should this transition be held back for a tick?
    ///
    /// True only when ALL of the following hold:
    ///   * the destination is exactly the state we came from — a
    ///     reversal, not progress;
    ///   * the current decision is younger than the player's reaction
    ///     latency;
    ///   * the transition carries no event, so nothing has actually been
    ///     executed (a pass, a claim, a foul) that must not be lost;
    ///   * neither end is a committed physical action — a strike, a
    ///     header, a dive resolves the moment it is decided.
    ///
    /// This rate-limits a reversal and does not stop one: holding one leg
    /// only sets how fast a two-cycle runs. Removing what causes them is the
    /// work of the doors and of [`DecisionResolver`]. What it still earns, once
    /// they have landed, is the reversal neither can see: one whose destination
    /// would have kept him. Measured without it, exits within a tick of entry
    /// went from 20% to 36%.
    ///
    /// Being ON THE BALL is deliberately NOT an exemption. It was one at
    /// first, on the reasoning that the picture changes under a carrier's
    /// feet and must stay reactive — but the exemption is what left the
    /// two largest loops in the engine undamped once the off-ball ones
    /// were fixed: `Forward: Passing <-> Forward: Shooting` (~14,400 round
    /// trips a match) and `Forward: Passing <-> Forward: Running`
    /// (~9,500). It is also redundant. A carrier who actually DOES
    /// something — plays the pass, strikes the ball — emits an event, and
    /// event-carrying results are exempt on the line above; one who
    /// merely changes his mind about what he might do is exactly the case
    /// this guard exists for. A real player cannot re-decide a pass into
    /// a shot and back twice in a tenth of a second either.
    fn holds(
        player: &MatchPlayer,
        target: PlayerState,
        result: &StateProcessingResult,
        context: &MatchContext,
        tick: &GameTickContext,
    ) -> bool {
        if player.state == PlayerState::Injured {
            return false;
        }
        if result.events.has_events() {
            return false;
        }
        if target.is_committed_action() || player.state.is_committed_action() {
            return false;
        }
        let Some(previous) = player.previous_state else {
            return false;
        };
        if previous.compact_id() != target.compact_id() {
            return false;
        }
        let latency = Self::latency_ticks(player);
        // After giving up a local mark, take a recovery stride before
        // reversing that decision in the same phase. A fresh possession,
        // ball in reach or a physical action needs an immediate read.
        let recovering = matches!(
            player.state,
            PlayerState::Midfielder(MidfielderState::HoldingShape | MidfielderState::TrackingBack)
                | PlayerState::Defender(DefenderState::HoldingLine | DefenderState::TrackingBack)
        );
        let marking = matches!(
            target,
            PlayerState::Midfielder(MidfielderState::Guarding)
                | PlayerState::Defender(DefenderState::Marking)
        );
        let same_play = u64::from(tick.ball.control_ticks) > player.in_state_time.saturating_mul(2)
            && tick.ball.pass_target.is_none()
            && tick.ball.cached_shot_target.is_none()
            && (tick.positions.ball.position - player.position).norm_squared() > 48.0 * 48.0;
        player.in_state_time < latency
            || (recovering
                && marking
                && same_play
                && player.in_state_time < latency * 2
                && context
                    .plans_as_read(player.team_id, player.adherence.job_latency())
                    .1
                    .mark_of(player.id)
                    .is_none())
    }
}

/// What a decision came to once every state it handed on to had its say.
#[derive(Default)]
pub(crate) struct ResolvedDecision {
    /// Where he ends the tick. `None` when the chain came back to a state it
    /// had already been in: he stays where he was and his timer keeps running.
    pub landing: Option<PlayerState>,
    /// The state that performed an action on the way, which is recorded as
    /// visited however briefly he was in it.
    pub performer: Option<PlayerState>,
    pub events: Option<EventCollection>,
    pub shot_reason: Option<&'static str>,
    pub dive_aim: Option<f32>,
    pub low: Option<Box<LowInterception>>,
    /// The first claim intent any state on the way committed him to.
    pub claim_intent: Option<ClaimIntent>,
    /// The state he was tried in went in and missed.
    pub missed_challenge: Option<ChallengeKind>,
}

/// A decision resolves within its tick. Each state owns its own exits and
/// nothing obliges an entry door to agree with its destination, so a player
/// could be handed on or back by a state that did nothing with him, one AI
/// tick at a time: 39% of all exits came within one tick of entry. This asks
/// the destination's decision now, on the same evidence, and only occupies a
/// state he could stay in.
///
/// A longer guard cannot do this. It slows an oscillation without stopping it,
/// and what it delays is the very reversal the destination would have refused.
pub struct DecisionResolver;

impl DecisionResolver {
    const MAX_HOPS: usize = 3;

    /// Anything carrying an event or a shot reason takes effect as it is, as
    /// does a move into or out of an action that cannot be abandoned.
    pub(crate) fn applies(
        player: &MatchPlayer,
        target: PlayerState,
        result: &StateProcessingResult,
    ) -> bool {
        !result.events.has_events()
            && result.shot_reason.is_none()
            && result.missed_challenge.is_none()
            && !target.is_committed_action()
            && !player.state.is_committed_action()
    }

    /// Follow `first` until a state keeps him. `decide` is what each state
    /// would decide with him standing in it.
    pub(crate) fn resolve(
        player: &mut MatchPlayer,
        first: PlayerState,
        mut decide: impl FnMut(&mut MatchPlayer) -> StateProcessingResult,
    ) -> ResolvedDecision {
        let mut visited = [player.state.compact_id(), first.compact_id(), 0, 0, 0];
        let mut at = first;
        let mut claim_intent = None;
        for seen in 2..2 + Self::MAX_HOPS {
            let outcome = player.trying_state(at, &mut decide);
            claim_intent = claim_intent.or(outcome.claim_intent);
            if outcome.claim_intent.is_some() {
                player.claim_intent = outcome.claim_intent;
            }
            if outcome.staged_challenge.is_some() {
                player.staged_challenge = outcome.staged_challenge;
            }
            if outcome.start_tackle_cooldown {
                player.start_tackle_cooldown();
            }
            if outcome.missed_challenge.is_some() {
                return ResolvedDecision {
                    performer: Some(at),
                    missed_challenge: outcome.missed_challenge,
                    ..ResolvedDecision::default()
                };
            }
            let acted = outcome.events.has_events();
            let armed = outcome.shot_reason.is_some();
            let handed_on = outcome
                .state
                .filter(|next| next.compact_id() != at.compact_id());
            let Some(next) = handed_on else {
                return ResolvedDecision {
                    landing: Some(at),
                    events: acted.then_some(outcome.events),
                    shot_reason: outcome.shot_reason,
                    dive_aim: outcome.dive_aim,
                    claim_intent,
                    ..ResolvedDecision::default()
                };
            };
            if acted || armed || next.is_committed_action() {
                return ResolvedDecision {
                    landing: Some(next),
                    performer: acted.then_some(at),
                    low: outcome.low,
                    events: acted.then_some(outcome.events),
                    shot_reason: outcome.shot_reason,
                    dive_aim: outcome.dive_aim,
                    claim_intent,
                    ..ResolvedDecision::default()
                };
            }
            if visited[..seen].contains(&next.compact_id()) {
                return ResolvedDecision::default();
            }
            visited[seen] = next.compact_id();
            at = next;
        }
        ResolvedDecision {
            landing: Some(at),
            claim_intent,
            ..ResolvedDecision::default()
        }
    }
}

/// What the state handler and its decision chain decided this tick.
struct TransitionOutcome {
    state: Option<PlayerState>,
    shot_reason: Option<&'static str>,
    chain_dive: Option<f32>,
    chain_claim: Option<ClaimIntent>,
    low: Option<LowInterception>,
}

/// The speed cap this tick may move under, and the athlete's raw sprint
/// capability before effort multipliers.
struct SpeedCeiling {
    max_speed: f32,
    sprint_capability: f32,
}

pub struct PlayerMatchState;

impl PlayerMatchState {
    pub fn process(
        player: &mut MatchPlayer,
        context: &MatchContext,
        tick_context: &GameTickContext,
        events: &mut EventCollection,
    ) {
        let player_position_group = player.tactical_position.current_position.position_group();
        let state_before_overrides = player.state;
        #[cfg(feature = "match-logs")]
        let could_challenge = player.can_attempt_tackle();

        let state_change_result =
            Self::run_handler(player, player_position_group, context, tick_context);
        let new_state = Self::held_state(player, &state_change_result, context, tick_context);

        #[cfg(feature = "match-logs")]
        if state_before_overrides.compact_id() != player.state.compact_id()
            && let Some(after_handler) = new_state
        {
            StateCensus::note_double_hop(state_before_overrides, player.state, after_handler);
        }

        let outcome = Self::resolve_transition(
            player,
            context,
            tick_context,
            events,
            &state_change_result,
            new_state,
        );
        let new_state = outcome.state;
        Self::commit_shot_reason(
            player,
            context,
            &state_change_result,
            new_state,
            outcome.shot_reason,
        );

        // A staged save or claim is read by one decision, the one that has
        // just run.
        player.pending_save = None;
        player.pending_claim = None;

        if let Some(state) = new_state {
            Self::apply_state(
                player,
                context,
                tick_context,
                &state_change_result,
                state,
                &outcome,
            );
        } else {
            #[cfg(feature = "match-logs")]
            if player.state == PlayerState::Goalkeeper(GoalkeeperState::Diving) {
                KeeperActionDiag::note(7);
            }
            player.in_state_time += 1;
        }

        // Yielding a loose-ball chase can put the player straight into
        // Heading inside the handler, bypassing apply_state altogether.
        if player.state != state_before_overrides {
            Self::leap_on_entry(player, tick_context.positions.ball.position.z);
        }
        Self::apply_split_step(player, player_position_group, context, tick_context);

        if state_change_result.velocity.is_some() || player.keeper_motion.is_some() {
            let velocity = state_change_result.velocity.unwrap_or_default();
            Self::apply_velocity(
                player,
                context,
                tick_context,
                player_position_group,
                &state_change_result,
                velocity,
            );
        }

        Self::note_tick(player, tick_context, player_position_group);
        #[cfg(feature = "match-logs")]
        if tick_context.ball.current_owner.is_some()
            && player_position_group != PlayerFieldPositionGroup::Goalkeeper
        {
            let ctx = StateProcessingContext {
                player,
                context,
                tick_context,
                in_state_time: player.in_state_time,
            };
            context.carry_census.borrow_mut().decision(
                &ctx,
                state_before_overrides,
                state_change_result.velocity,
                // A challenge may have happened in a subsequent handler
                // while resolving the decision in the same tick.
                could_challenge && !player.can_attempt_tackle(),
            );
        }

        if state_change_result.events.has_events() {
            events.add_from_collection(state_change_result.events);
        }
    }

    fn run_handler(
        player: &mut MatchPlayer,
        player_position_group: PlayerFieldPositionGroup,
        context: &MatchContext,
        tick_context: &GameTickContext,
    ) -> StateProcessingResult {
        player.staged_challenge = None;
        player.aerial_award &= tick_context.ball.awaits_header_from(player.id);
        let state_change_result =
            player_position_group.process(player.in_state_time, player, context, tick_context);
        if state_change_result.staged_challenge.is_some() {
            player.staged_challenge = state_change_result.staged_challenge;
        }

        #[cfg(feature = "match-logs")]
        {
            player.motion_trace.decided_in = Some(player.state);
        }

        if state_change_result.start_tackle_cooldown {
            player.start_tackle_cooldown();
        }

        // Decision commitment: a transition that merely undoes the last
        // one is held until the player has had time to actually re-read
        // the picture (see `DecisionCommitment`). Resolved here, before
        // anything else consumes the result, so the shot-reason bookkeeping
        // and the transition itself see one consistent decision.
        #[cfg(feature = "match-logs")]
        if state_change_result.missed_challenge.is_some() {
            player.motion_trace.after_miss_ticks = StateCensus::AFTER_MISS_TICKS;
        }
        state_change_result
    }

    fn held_state(
        player: &MatchPlayer,
        state_change_result: &StateProcessingResult,
        context: &MatchContext,
        tick_context: &GameTickContext,
    ) -> Option<PlayerState> {
        state_change_result
            .state
            // A handler returning its OWN state is not a transition, it is
            // a handler that meant `None`. Treating it as one reset
            // `in_state_time` to zero, so every `in_state_time > N` guard
            // inside that state became unreachable for as long as the
            // condition producing the self-return held — the state could
            // never time out of itself. Observed on `Midfielder: Running`
            // and `Forward: Running`, both of which carry timeout-driven
            // exits. Dropping it here fixes every such handler at once and
            // leaves the timer running, which is what a no-op tick means.
            .filter(|target| target.compact_id() != player.state.compact_id())
            .filter(|target| {
                let held = DecisionCommitment::holds(
                    player,
                    *target,
                    state_change_result,
                    context,
                    tick_context,
                ) && !Self::read_new_press(player, *target, context, tick_context);
                #[cfg(feature = "match-logs")]
                if held {
                    StateCensus::note_hold(player.state, *target);
                }
                !held
            })
    }

    // A local intervention can end just before the side actually hands
    // this player the press. His role has already asked to engage again.
    // A new instruction is independent of that earlier local decision.
    fn read_new_press(
        player: &MatchPlayer,
        target: PlayerState,
        context: &MatchContext,
        tick_context: &GameTickContext,
    ) -> bool {
        if !target.is_challenging() || player.state.is_challenging() {
            return false;
        }
        let Some(owner) = tick_context.ball.controlled_by else {
            return false;
        };
        let delay = player.adherence.job_latency();
        let (_, plan) = context.plans_as_read(player.team_id, delay);
        plan.new_pressure(
            player.id,
            owner,
            context.current_tick().saturating_sub(delay),
        )
    }

    fn resolve_transition(
        player: &mut MatchPlayer,
        context: &MatchContext,
        tick_context: &GameTickContext,
        events: &mut EventCollection,
        state_change_result: &StateProcessingResult,
        new_state: Option<PlayerState>,
    ) -> TransitionOutcome {
        if let Some(kind) = state_change_result.missed_challenge {
            player.on_challenge_missed(kind);
        }
        // A claim is his from the moment he commits to it: every state the
        // chain tries next reads it off him.
        if state_change_result.claim_intent.is_some() {
            player.claim_intent = state_change_result.claim_intent;
        }
        let resolved = new_state
            .filter(|first| DecisionResolver::applies(player, *first, state_change_result))
            .map(|first| {
                let decision = DecisionResolver::resolve(player, first, |p| {
                    PlayerFieldPositionGroup::decide(p, context, tick_context)
                });
                #[cfg(feature = "match-logs")]
                match decision.landing {
                    None if decision.missed_challenge.is_some() => {}
                    None => StateCensus::note_refusal(player.state, first),
                    Some(landing) if landing.compact_id() != first.compact_id() => {
                        StateCensus::note_shortcut(player.state, landing)
                    }
                    Some(_) => {}
                }
                decision
            });
        let (new_state, chain_reason, chain_dive, chain_claim) = match &resolved {
            Some(decision) => (
                decision.landing,
                decision.shot_reason,
                decision.dive_aim,
                decision.claim_intent,
            ),
            None => (new_state, None, None, None),
        };
        let low = state_change_result
            .low
            .as_deref()
            .or_else(|| resolved.as_ref()?.low.as_deref())
            .copied();
        let shot_reason = state_change_result.shot_reason.or(chain_reason);
        if let Some(ResolvedDecision {
            performer: Some(performer),
            ..
        }) = &resolved
        {
            Self::change_state(player, *performer);
            #[cfg(feature = "match-logs")]
            {
                player.motion_trace.decided_in = Some(*performer);
            }
        }
        if let Some(ResolvedDecision {
            missed_challenge: Some(kind),
            ..
        }) = &resolved
        {
            player.on_challenge_missed(*kind);
        }
        if let Some(chain_events) = resolved.and_then(|decision| decision.events) {
            events.add_from_collection(chain_events);
        }

        TransitionOutcome {
            state: new_state,
            shot_reason,
            chain_dive,
            chain_claim,
            low,
        }
    }

    fn commit_shot_reason(
        player: &mut MatchPlayer,
        context: &MatchContext,
        state_change_result: &StateProcessingResult,
        new_state: Option<PlayerState>,
        shot_reason: Option<&'static str>,
    ) {
        #[cfg(not(feature = "match-logs"))]
        let _ = (context, state_change_result);
        // Stash the shot reason on the player. The Shooting state will
        // consume and clear this when it composes the Shoot event.
        // A reason-less transition to any non-shot state invalidates a
        // stale flag: every Shooting-state abort (lost ball, cooldown,
        // range) used to leave the reason armed, so the NEXT entry into
        // Shooting — from any path — skipped the unified shot helper
        // entirely and fired ungated. A blocked shot must not convert
        // into a guaranteed free shot later.
        if let Some(reason) = shot_reason {
            player.pending_shot_reason = Some(reason);
        } else if let Some(new_state) = new_state
            && !Self::is_shot_emitting_state(new_state)
        {
            // A STRUCK shot leaves the same way a lost one does, so the
            // event has to be what separates them.
            //
            // The shooting states return `Running` + a `Shoot` event and
            // no `shot_reason` (the reason was consumed to build the
            // event), which lands here — so every armed shot that
            // actually FIRED was being counted as destroyed. The harness
            // read 632 "queued shots lost" against 985 shots taken and
            // the number was almost entirely successful strikes.
            //
            // A player who struck the ball emits an event; one who was
            // pulled out of the strike — lost possession, cooldown, a
            // handler yanking him elsewhere — emits none. Anything
            // event-carrying is therefore a resolution, not a loss.
            // NB an armed player who leaves on a DIFFERENT event (laying
            // it off instead) is not counted either; that is a decision
            // reversal rather than a dropped strike and belongs to the
            // pass-deferral counters.
            #[cfg(feature = "match-logs")]
            if player.pending_shot_reason.is_some() && !state_change_result.events.has_events() {
                let goal_x = match player.side {
                    Some(PlayerSide::Left) => context.field_size.width as f32,
                    _ => 0.0,
                };
                let dx = player.position.x - goal_x;
                let dy = player.position.y - context.field_size.height as f32 / 2.0;
                let d = (dx * dx + dy * dy).sqrt();
                QUEUED_SHOT_LOST[TimeBandDiag::band_for_distance(d)]
                    .fetch_add(1, Ordering::Relaxed);
            }
            player.pending_shot_reason = None;
        }
    }

    fn apply_state(
        player: &mut MatchPlayer,
        context: &MatchContext,
        tick_context: &GameTickContext,
        state_change_result: &StateProcessingResult,
        state: PlayerState,
        outcome: &TransitionOutcome,
    ) {
        Self::change_state(player, state);
        // A committed dive keeps the side it committed to for as long
        // as it lasts, and no longer — see `MatchPlayer::dive_aim`.
        player.dive_aim = if state == PlayerState::Goalkeeper(GoalkeeperState::Diving) {
            state_change_result.dive_aim.or(outcome.chain_dive)
        } else {
            None
        };
        // A claim lasts while he is in the states it is made in.
        match state {
            PlayerState::Goalkeeper(keeper) if keeper.is_claim() => {
                if let Some(intent) = state_change_result.claim_intent.or(outcome.chain_claim) {
                    player.claim_intent = Some(intent);
                }
            }
            _ => {
                // Out of the claim states undecided: he never got to it.
                #[cfg(feature = "match-logs")]
                context
                    .keeper_census
                    .borrow_mut()
                    .claim_end(player.id, ClaimEnd::Lost);
                player.claim_intent = None;
            }
        }
        // A player who has just committed to leaving the ground does so
        // now, on the tick he decided. The rise lives outside `velocity`
        // and outside everything below — see `MatchPlayer::vertical_speed`
        // for why a metric axis cannot travel inside a vector the
        // horizontal speed limits are going to normalise.
        if let Some(mut motion) = player.keeper_motion {
            motion.commit(
                &StateProcessingContext {
                    player,
                    context,
                    tick_context,
                    in_state_time: player.in_state_time,
                },
                outcome.low.as_ref(),
            );
            if motion
                .action
                .is_some_and(|a| a.challenge.is_some() && !a.launched)
                && outcome.low.is_some()
            {
                player.start_keeper_cooldown();
                #[cfg(feature = "match-logs")]
                KeeperActionDiag::note(11);
            }
            player.keeper_motion = Some(motion);
        }
        Self::note_keeper_entry(player, state);
    }

    fn leap_on_entry(player: &mut MatchPlayer, aerial_height: f32) {
        let state = player.state;
        let apex = Self::leap_apex(player, state, aerial_height);
        #[cfg(feature = "match-logs")]
        if matches!(
            state,
            PlayerState::Defender(DefenderState::Heading)
                | PlayerState::Midfielder(MidfielderState::Heading)
                | PlayerState::Forward(ForwardState::Heading)
        ) {
            FlightDiag::note_header(apex.is_some());
        }
        if let Some(apex) = apex {
            player.leap(apex);
        }
    }

    #[cfg(feature = "match-logs")]
    fn note_keeper_entry(player: &MatchPlayer, state: PlayerState) {
        // Keeper actions are counted HERE rather than inside the
        // states themselves, so every inbound route is counted exactly
        // once whoever decided it — including the physics save, which
        // transitions him from outside the state machine entirely.
        match state {
            PlayerState::Goalkeeper(GoalkeeperState::Diving) => KeeperActionDiag::note(0),
            PlayerState::Goalkeeper(GoalkeeperState::Punching) => KeeperActionDiag::note(2),
            // A missed punch comes down in `Jumping` on the leap it was
            // already on.
            PlayerState::Goalkeeper(GoalkeeperState::Jumping) if !player.is_airborne() => {
                KeeperActionDiag::note(4)
            }
            _ => {}
        }
    }

    #[cfg(not(feature = "match-logs"))]
    fn note_keeper_entry(_player: &MatchPlayer, _state: PlayerState) {}

    fn apply_split_step(
        player: &mut MatchPlayer,
        player_position_group: PlayerFieldPositionGroup,
        context: &MatchContext,
        tick_context: &GameTickContext,
    ) {
        // The split-step. Applied here beside the leap rather than inside
        // any one state, because the keeper can be in any of half a dozen
        // states on the tick a shot is struck and the hop belongs to the
        // strike, not to the state. `hop` refuses a man already off the
        // ground, so a keeper who has just taken off for a dive above is
        // left alone. See `KeeperSplitStep`.
        // …and how set he was for it, latched as it is struck whether or not
        // he could hop: a keeper caught in the air is not set either.
        if player_position_group != PlayerFieldPositionGroup::Goalkeeper
            || !KeeperSplitStep::in_strike_window(player, tick_context)
        {
            return;
        }
        player.on_strike_seen();
        let ctx = StateProcessingContext {
            player,
            context,
            tick_context,
            in_state_time: player.in_state_time,
        };
        if let Some(apex) = KeeperSplitStep::apex(&ctx) {
            #[cfg(feature = "match-logs")]
            KeeperActionDiag::note(16);
            player.hop(apex);
        }
    }

    fn apply_velocity(
        player: &mut MatchPlayer,
        context: &MatchContext,
        tick_context: &GameTickContext,
        player_position_group: PlayerFieldPositionGroup,
        state_change_result: &StateProcessingResult,
        velocity: Vector3<f32>,
    ) {
        let ceiling = Self::speed_ceiling(
            player,
            context,
            tick_context,
            player_position_group,
            state_change_result,
        );
        if let Some(motion) = player.keeper_motion {
            let ctx = StateProcessingContext {
                player,
                context,
                tick_context,
                in_state_time: player.in_state_time,
            };
            player.keeper_motion = Some(motion.request(&ctx, velocity, ceiling.max_speed));
        } else {
            let velocity =
                OffBallSpacing::adjust(player, tick_context, velocity, ceiling.max_speed);
            let velocity = ClosingPoint::contain(
                player,
                tick_context,
                velocity,
                ceiling.max_speed,
                sc::minute_from_ms(context.total_match_time),
            );
            let velocity = Self::follow_touch(player, tick_context, velocity);
            // The restart taker may need to collect a ball beyond the line.
            let velocity = if tick_context.ball.restart_taker == Some(player.id) {
                velocity
            } else {
                MovementEffort::approach_boundary(
                    player.position,
                    &context.field_size,
                    velocity,
                    ceiling.max_speed,
                )
            };
            Self::integrate_velocity(player, context, &ceiling, velocity);
        }
    }

    /// A runner can cushion a pass a stride before he can tap it again.
    /// Finish that stride before turning away, or he spends the next few
    /// seconds repeatedly losing and reclaiming the same rolling ball.
    fn follow_touch(
        player: &MatchPlayer,
        tick: &GameTickContext,
        requested: Vector3<f32>,
    ) -> Vector3<f32> {
        let ball = &tick.ball;
        if ball.controlled_by != Some(player.id)
            || ball.current_owner != Some(player.id)
            || ball.restart_taker.is_some()
            || ball.kickoff_taker.is_some()
            || !matches!(
                player.state,
                PlayerState::Defender(DefenderState::Running | DefenderState::Passing)
                    | PlayerState::Midfielder(
                        MidfielderState::Running
                            | MidfielderState::Dribbling
                            | MidfielderState::Passing
                    )
                    | PlayerState::Forward(
                        ForwardState::Running | ForwardState::Dribbling | ForwardState::Passing
                    )
            )
        {
            return requested;
        }
        let at = tick.positions.ball.position;
        if at.z > Ball::DECK || Ball::at_feet(at, player.position) {
            return requested;
        }
        // Keep his chosen run if it already takes him through the touch.
        // Otherwise match the roll and close the gap over a short step.
        // Normal turning, acceleration and boundary limits still apply.
        const STEP_TICKS: f32 = 20.;
        let roll = ball.carry_velocity;
        let gap = at - player.position;
        let closing = requested - roll;
        let ticks = (gap.xy().dot(&closing.xy()) / closing.xy().norm_squared().max(1e-6))
            .clamp(0., STEP_TICKS);
        if (gap - closing * ticks).xy().norm_squared() <= Ball::AT_FEET.powi(2) {
            return requested;
        }
        Vector3::new(roll.x + gap.x / STEP_TICKS, roll.y + gap.y / STEP_TICKS, 0.)
    }

    fn speed_ceiling(
        player: &mut MatchPlayer,
        context: &MatchContext,
        tick_context: &GameTickContext,
        player_position_group: PlayerFieldPositionGroup,
        state_change_result: &StateProcessingResult,
    ) -> SpeedCeiling {
        let mut max_speed = if player_position_group == PlayerFieldPositionGroup::Goalkeeper {
            let speed_context = match player.state {
                PlayerState::Goalkeeper(gk) => Self::goalkeeper_speed_context(gk),
                // An outfielder standing in for a sent-off keeper keeps
                // their own speed model — they are not a goalkeeper.
                _ => GoalkeeperSpeedContext::Positioning,
            };
            player
                .skills
                .goalkeeper_max_speed(player.player_attributes.condition, speed_context)
        } else {
            player.max_speed_with_condition_cached()
        };
        // Sprint capability BEFORE the carry / effort multipliers —
        // the acceleration bound below is a property of the athlete,
        // not of how hard they happen to be working this tick.
        let sprint_capability = max_speed;

        max_speed = Self::carrier_speed_ceiling(
            player,
            context,
            tick_context,
            player_position_group,
            max_speed,
        );
        max_speed = Self::off_ball_speed_ceiling(
            player,
            context,
            tick_context,
            player_position_group,
            state_change_result,
            max_speed,
        );
        max_speed = Self::dead_ball_speed_ceiling(
            player,
            context,
            tick_context,
            player_position_group,
            sprint_capability,
            max_speed,
        );

        SpeedCeiling {
            max_speed,
            sprint_capability,
        }
    }

    fn carrier_speed_ceiling(
        player: &MatchPlayer,
        context: &MatchContext,
        tick_context: &GameTickContext,
        player_position_group: PlayerFieldPositionGroup,
        mut max_speed: f32,
    ) -> f32 {
        // Ball-carrier speed ceiling. Real football: carrying the
        // ball costs ~15-25% of top sprint for an average player —
        // they keep the ball in stride, look up, protect it. Elite
        // carriers (Mbappé/Messi) lose almost nothing.
        //
        // Routes through `movement_speed_with_ball` so dribbling +
        // technique + pace + acceleration + agility + balance all
        // contribute, and so fatigue/late-game effects propagate
        // through `effective_skill`.
        //
        // ⚠ THE CARRIER IS SPRINTING TOO, AND NO SPRINT HERE IS
        // UNCAPPED.
        //
        // The carry multiplier used to be the carrier's ONLY ceiling,
        // because the `MovementEffort` branch below deliberately skips
        // him. So he was measured against his own raw top speed while
        // every player chasing him was measured against a FRACTION of
        // his — 0.95 flat out, 0.78 in a `High` state. The two
        // ceilings are set by unrelated code and nothing compared
        // them, so the race was decided before either man moved.
        //
        // Measured (`dead_ball_diag::CHASE_SAMPLES`, n=6.3M carrier
        // ticks over 60 fixtures): the man on the ball had a ceiling
        // of **0.525 u/tick against his nearest opponent's 0.450**,
        // and the chaser was the slower of the pair on **89% of
        // ticks**. That is the whole of "the defender just runs
        // alongside him and never gets there" — he is not steering
        // badly, he is forbidden to arrive. Downstream it is also why
        // midfielders completed 18.1 dribbles and made 60.1
        // progressive carries a match (real ~1 and ~2), and why
        // defenders produced 25.2 pressures for 1.12 successes
        // (real ~11 for ~3.5).
        //
        // So the carrier is capped at the same flat-out ceiling
        // anybody sprinting off the ball gets, and the carry cost
        // applies on top of it. An elite carrier then matches a
        // defender running flat out and everybody else is a little
        // slower, which is the real relationship.
        //
        // The band is also re-anchored. `0.78 + composite * 0.42`
        // clamped at 1.00 reaches its ceiling at composite 0.524 —
        // below the population mean — so for essentially every
        // professional the whole of `movement_speed_with_ball`
        // resolved to the same number and none of those six
        // attributes reached anything. `0.80 + composite * 0.20`
        // spans 0.81 (worst carrier under fatigue) to 1.00 (elite)
        // with no clamp collapse, so the skill stays live across the
        // range the game actually generates.
        if tick_context.ball.current_owner == Some(player.id)
            && player_position_group != PlayerFieldPositionGroup::Goalkeeper
        {
            let minute = sc::minute_from_ms(context.total_match_time);
            max_speed *= MovementEffort::carrier_ceiling(
                player,
                minute,
                player.player_attributes.condition_percentage(),
            );
            max_speed = Self::reception_speed(player, tick_context, max_speed);
        }
        max_speed
    }

    /// Cushioning a ball that comes across the body takes some of the
    /// first stride. A runner fed in stride can keep his pace. Base the
    /// recovery on the touch, independently of any changes of AI state.
    pub(crate) fn reception_speed(player: &MatchPlayer, tick: &GameTickContext, full: f32) -> f32 {
        let ball = &tick.ball;
        if ball.control_ticks >= 120 || ball.controlled_by != Some(player.id) {
            return full;
        }
        let Some(touch) = ball.reception.filter(|r| r.by == player.id) else {
            return full;
        };
        let incoming = touch.velocity.xy();
        let pace = incoming.norm();
        let along = incoming.dot(&player.velocity.xy()) / pace.max(0.01);
        let in_stride = (along / full.max(0.01)).clamp(0.0, 1.0);
        let skill = (player.skills.technical.first_touch + player.skills.physical.agility) / 40.0;
        let time = 120.0 - 70.0 * skill.clamp(0.0, 1.0);
        let remaining = (1.0 - ball.control_ticks as f32 / time).max(0.0);
        let brake = (pace / 1.2).min(1.0) * (1.0 - in_stride) * remaining;
        full * (1.0 - 0.55 * brake)
    }

    fn off_ball_speed_ceiling(
        player: &MatchPlayer,
        context: &MatchContext,
        tick_context: &GameTickContext,
        player_position_group: PlayerFieldPositionGroup,
        state_change_result: &StateProcessingResult,
        mut max_speed: f32,
    ) -> f32 {
        // Off-ball effort: a player jogs to reposition and only
        // sprints to press / chase / break in behind. Scale the speed
        // cap by the effort the state itself declared this tick (the
        // same `ActivityIntensity` the fatigue model reads), so
        // off-ball movement stops pinning to a full sprint — the
        // condition diagnostic had ~77% of outfield ticks in the top
        // band. This caps the top speed only: a velocity already below
        // the ceiling (a decelerating `Arrive`, a slow walk vector) is
        // untouched. On-ball carriers keep the carry model applied
        // above; goalkeepers keep their context-managed speed.
        if player_position_group != PlayerFieldPositionGroup::Goalkeeper
            && tick_context.ball.current_owner != Some(player.id)
        {
            // …but a shape recall is a RECOVERY RUN, and must not be
            // throttled by the state the player was drifting in.
            //
            // `ShapeDiscipline` builds its recall at full top speed on
            // purpose. The states a player drifts out of shape in are
            // the low-effort ones — `Standing` is `Recovery` (0.12),
            // `Returning` and `CreatingSpace` are `Moderate` (0.52) —
            // so without this floor the recall was computed at 1.0 and
            // then served at an amble, and the tether could never close
            // the gap it was measuring. Flooring at the pull is exact
            // rather than approximate: `pull` is literally the share of
            // the final velocity that IS the recall, so this permits
            // the recovery component and nothing more.
            let effort = MovementEffort::speed_fraction(
                player.last_activity_intensity,
                player.player_attributes.condition_percentage(),
            );
            // …times the player's APPETITE for that effort:
            // `work_rate` decides how much of a sub-maximal band he
            // actually uses all match, `determination` whether he
            // keeps using it when it is late or his team is behind.
            // See `MovementEffort::effort_appetite` — both terms are
            // population-centred at ~1.0 and the product is clamped
            // so nobody exceeds his conditioned ceiling.
            let minute = sc::minute_from_ms(context.total_match_time);
            let (own, opp) = if player.team_id == context.field_home_team_id {
                (context.score.home_team.get(), context.score.away_team.get())
            } else {
                (context.score.away_team.get(), context.score.home_team.get())
            };
            let appetite = MovementEffort::effort_appetite(
                player,
                player.last_activity_intensity,
                minute,
                own < opp,
            );
            max_speed *= (effort * appetite)
                .min(1.0)
                .max(state_change_result.shape_recall_pull)
                .max(state_change_result.effort_floor);
            max_speed = Self::positioning_speed(player, context, tick_context, max_speed);
        }
        max_speed
    }

    /// Pace a positional adjustment by how soon the ball can reach it.
    /// A target in the formation shifts on every pass, including passes
    /// on the far side. Do not spend a sprint on each of those shifts.
    pub(crate) fn positioning_speed(
        player: &MatchPlayer,
        context: &MatchContext,
        tick: &GameTickContext,
        requested: f32,
    ) -> f32 {
        if tick.ball.restart_taker.is_some() {
            return requested;
        }
        if let Some(end) = tick.chase.path_end()
            && end.uncontested
            && !tick.ball.is_owned
            && tick.ball.pass_target == Some(end.receiver)
            && tick.positions.ball.position.z <= LooseBallChase::GROUND_H
            && tick.positions.ball.cross_drop.is_none()
            && end.tick > 20.0
            && (player.state.is_challenging()
                || (player.state.is_take_ball() && player.id == end.receiver))
        {
            // Leave 0.2 s to set for the touch. Keep a margin for the
            // build-up to speed and a jog for short adjustments.
            let gap = (end.point - player.position).xy().norm();
            let required = gap / (end.tick - 20.0);
            let full = player.max_speed_with_condition_cached();
            return requested.min((1.5 * required).max(0.55 * full));
        }
        if tick.ball.pass_target == Some(player.id) {
            return requested;
        }
        let ball = tick.positions.ball.position;
        let Some(side) = player.side else {
            return requested;
        };
        let progress = side.attacking_progress_x(ball.x, context.field_size.width as f32);
        let distance = (ball - player.position).xy().norm();
        // A long recovery or overlap starts as a run. Open the stride for
        // a ball nearby, a direct threat to goal, or a run behind the line.
        if matches!(
            player.state,
            PlayerState::Defender(
                DefenderState::Overlapping | DefenderState::Covering | DefenderState::TrackingBack
            ) | PlayerState::Midfielder(MidfielderState::TrackingBack)
        ) {
            let attack = player.state == PlayerState::Defender(DefenderState::Overlapping);
            let depth = if attack { progress } else { 1.0 - progress };
            let urgency = ((depth - 0.55) * 4.0)
                .max(1.0 - distance / 192.0)
                .clamp(0.0, 1.0);
            let fraction = 0.70 + 0.30 * urgency;
            return requested.min(fraction * player.max_speed_with_condition_cached());
        }
        let danger = match player.state {
            PlayerState::Defender(DefenderState::Marking | DefenderState::HoldingLine)
            | PlayerState::Midfielder(MidfielderState::Guarding) => 1.0 - progress,
            PlayerState::Midfielder(MidfielderState::AttackSupporting)
            | PlayerState::Forward(ForwardState::CrossReceiving) => progress,
            PlayerState::Defender(
                DefenderState::Walking | DefenderState::PushingUp | DefenderState::Returning,
            )
            | PlayerState::Midfielder(
                MidfielderState::Walking
                | MidfielderState::HoldingShape
                | MidfielderState::HoldingWidth
                | MidfielderState::Returning,
            )
            | PlayerState::Forward(
                ForwardState::Walking
                | ForwardState::HoldingShape
                | ForwardState::HoldingWidth
                | ForwardState::Returning,
            ) => 0.0,
            // Pressing, recovery runs, interceptions and runs in behind
            // already have their own urgency and physical limits.
            _ => return requested,
        };
        // A defender adjusting to a switch still needs his covering
        // pace beyond the immediate pressure radius. The state already
        // slows him as he approaches his station or matches a runner.
        let pressure = (1.0 - distance / 144.0).clamp(0.0, 1.0);
        let nearby = if matches!(player.state, PlayerState::Defender(_)) {
            // Moving across one channel calls for a jog. Keep the full
            // closing pace for immediate pressure and danger in the box.
            pressure.max(ShapeTempo::cover_urgency(distance) / 3.0)
        } else {
            pressure
        };
        let final_third = ((danger - 0.66) / 0.22).clamp(0.0, 1.0);
        // A central player stranded a line away has to close the gap
        // before the next turnover, even when the ball is on the far wing.
        let recall = if matches!(
            player.state,
            PlayerState::Midfielder(MidfielderState::HoldingShape | MidfielderState::Returning)
                | PlayerState::Forward(ForwardState::HoldingShape | ForwardState::Returning)
                | PlayerState::Defender(DefenderState::PushingUp | DefenderState::Returning)
        ) {
            context
                .shape_for_team(player.team_id)
                .anchor_of(player.id)
                .map_or(0.0, |anchor| {
                    ((anchor.x - player.position.x).abs() - 64.0) / 128.0
                })
                .clamp(0.0, 0.8)
        } else {
            0.0
        };
        let urgency = nearby.max(final_third).max(recall);
        // With the play farther away a smaller share of the player's
        // stride is needed to adjust his position. Keep a smooth transition
        // beyond the immediate pressure radius.
        let walk =
            player.max_speed_with_condition_cached() * (0.15 + 0.19 * 192.0 / (192.0 + distance));
        requested.min(walk + (requested - walk).max(0.0) * urgency)
    }

    fn dead_ball_speed_ceiling(
        player: &MatchPlayer,
        context: &MatchContext,
        tick_context: &GameTickContext,
        player_position_group: PlayerFieldPositionGroup,
        sprint_capability: f32,
        mut max_speed: f32,
    ) -> f32 {
        // A keeper retrieving and placing a dead ball normally walks.
        // He can hurry when chasing a result. The run-up is a separate
        // phase and keeps its normal acceleration.
        if tick_context.ball.restart_taker == Some(player.id)
            && tick_context.ball.pass_origin_restart == PassOriginRestart::GoalKick
            && player_position_group == PlayerFieldPositionGroup::Goalkeeper
            && tick_context.ball.restart_mark.is_none()
        {
            let hurry = context.restart_hurry(player.team_id);
            return max_speed.min(0.14 + (max_speed - 0.14).max(0.0) * hurry);
        }
        if let Some(team) = tick_context.ball.restarting_team
            && player_position_group != PlayerFieldPositionGroup::Goalkeeper
        {
            max_speed = max_speed.min(
                sprint_capability
                    * MovementEffort::dead_ball_ceiling(
                        context.restart_hurry(team),
                        player.player_attributes.condition_percentage(),
                    ),
            );
        }
        max_speed
    }

    fn integrate_velocity(
        player: &mut MatchPlayer,
        context: &MatchContext,
        ceiling: &SpeedCeiling,
        velocity: Vector3<f32>,
    ) {
        // NaN/Inf guard: state velocity functions compose many
        // divisions and normalizations, and any zero-magnitude vector
        // put through `.normalize()` anywhere upstream produces a
        // NaN that propagates into player.velocity → player.position
        // → the recording → the viewer renders nothing. Catch it
        // here at the single integration point so no state has to
        // remember to self-sanitize. Non-finite → zero this tick.
        let finite = velocity.x.is_finite() && velocity.y.is_finite() && velocity.z.is_finite();
        let velocity = if finite { velocity } else { Vector3::zeros() };

        if MovementEffort::ramp_legacy() {
            Self::apply_twitch_limit(player, context, ceiling, velocity);
        } else {
            let minute = sc::minute_from_ms(context.total_match_time);
            player.velocity = MovementEffort::sprint_ramp(
                player,
                minute,
                velocity,
                ceiling.max_speed,
                ceiling.sprint_capability,
                1.0 + context.conditions.acceleration,
            );
        }
    }

    fn apply_twitch_limit(
        player: &mut MatchPlayer,
        context: &MatchContext,
        ceiling: &SpeedCeiling,
        velocity: Vector3<f32>,
    ) {
        // ACCELERATION LIMIT — a player is a body with momentum, so
        // this tick's velocity is reachable from last tick's only
        // within the limits of what they can push against the ground.
        //
        // Enforcing the bound HERE, at the one place every state's
        // velocity passes through, means no state can bypass it and
        // no caller can compose its way around it: almost every
        // caller composes steering results (`Arrive{..}.velocity +
        // separation_velocity()`), and a few scale one past top speed
        // (`RunningInBehind`'s `Seek` times up to 1.45).
        //
        // Outfielders get the real momentum model —
        // `MovementEffort::sprint_ramp`, where `acceleration` sets
        // the per-tick budget in physical units (a 20–30 m/s² burst) and
        // `agility` the braking/turning multiplier. Before it, the
        // bound below was the only one, and at 0.25–0.55 u/tick it
        // allowed a full stop-to-sprint change in 1–2 AI ticks
        // (150–350 m/s²): every race was settled by top speed alone
        // and the `acceleration` attribute was kinematically inert —
        // a 6 and an 18 differed by ~2 cm off a standing start.
        //
        // Goalkeepers keep the legacy twitch bound: their explosive
        // lateral band and `SaveModel` reach are one calibrated
        // budget (see `goalkeeper_max_speed`), and pushing keeper
        // dive travel through outfield sprint physics would shrink
        // the goal he defends. The legacy bound also remains the
        // engine-wide A/B control via `OF_RAMP_LEGACY=1`.
        //
        // The twitch history, which is why a bound exists at all:
        // with no momentum, two competing pulls — a state steering a
        // defender back to his mark and personal-space steering him
        // off it — do not settle at a balance point, they alternate:
        // full velocity one way, full velocity back, at 50 Hz.
        // Measured, **88% of all velocity reversals happened with no
        // state change under them** (`dev_match trace`), i.e. inside
        // a single state's own steering. The ramp's far tighter
        // budget suppresses that signature even harder than the
        // twitch bound did.
        let agility_normalized = 0.8 + (player.skills.physical.agility - 1.0) / 19.0;
        let max_accel = ceiling.sprint_capability
            * agility_normalized
            * 0.7
            * (1.0 + context.conditions.acceleration);
        let delta = velocity - player.velocity;
        let delta_sq = delta.norm_squared();
        let velocity = if delta_sq > max_accel * max_accel && delta_sq > 0.0 {
            player.velocity + delta * (max_accel / delta_sq.sqrt())
        } else {
            velocity
        };

        let velocity_sq = velocity.norm_squared();
        let max_speed_sq = ceiling.max_speed * ceiling.max_speed;

        if velocity_sq > max_speed_sq && velocity_sq > 0.0 {
            let velocity_magnitude = velocity_sq.sqrt();
            player.velocity = velocity * (ceiling.max_speed / velocity_magnitude);
        } else {
            player.velocity = velocity;
        }
    }

    #[cfg(feature = "match-logs")]
    fn note_tick(
        player: &mut MatchPlayer,
        tick_context: &GameTickContext,
        player_position_group: PlayerFieldPositionGroup,
    ) {
        let step = player.velocity.norm();
        StateCensus::note_tick(
            player.state,
            tick_context.ball.restart_taker == Some(player.id),
            tick_context.ball.current_owner == Some(player.id),
            step,
            player.last_activity_intensity,
        );
        if player_position_group != PlayerFieldPositionGroup::Goalkeeper {
            StateCensus::note_outfield_speed(step, player.motion_trace.after_miss_ticks > 0);
        }
        if player.state == PlayerState::Injured {
            StateCensus::note_injured_tick(
                tick_context.ball.current_owner == Some(player.id),
                tick_context.ball.restart_taker == Some(player.id),
            );
        }
        player.motion_trace.after_miss_ticks =
            player.motion_trace.after_miss_ticks.saturating_sub(1);
    }

    #[cfg(not(feature = "match-logs"))]
    fn note_tick(
        _player: &mut MatchPlayer,
        _tick_context: &GameTickContext,
        _player_position_group: PlayerFieldPositionGroup,
    ) {
    }

    /// Headers use the same timed rise as before. Keeper launches have their own load.
    fn leap_apex(player: &MatchPlayer, state: PlayerState, ball_height: f32) -> Option<f32> {
        match state {
            // Every outfield aerial challenge. The apex is measured from
            // the ball, so a low header is a low jump and a ball at the
            // very top of his range is a full one.
            PlayerState::Defender(DefenderState::Heading)
            | PlayerState::Midfielder(MidfielderState::Heading)
            | PlayerState::Forward(ForwardState::Heading) => {
                let apex =
                    AerialReach::header_leap_for(ball_height, player.skills.physical.jumping);
                (apex > 0.0).then_some(apex)
            }
            _ => None,
        }
    }

    /// Movement band for each goalkeeper state.
    ///
    /// EXHAUSTIVE on purpose — the previous `_ => Casual` catch-all quietly
    /// put `TakeBall` in the idle band, so a keeper who committed to
    /// chasing a loose ball capped at 0.65× base speed: SLOWER than the
    /// 0.75-1.0× `Positioning` band they get while simply standing on
    /// their line. `Punching`, likewise, declared `VeryHigh` exertion
    /// while being speed-capped as if idle. Listing every variant means a
    /// newly added GK state fails the build instead of silently
    /// inheriting the idle cap.
    fn goalkeeper_speed_context(state: GoalkeeperState) -> GoalkeeperSpeedContext {
        match state {
            // Off his feet: one push, and then he goes where he threw
            // himself. Its own band because a dive that travels at sprint
            // speed makes diving pointless — see `GoalkeeperSpeedContext`.
            GoalkeeperState::Diving => GoalkeeperSpeedContext::Dive,
            // Reflex actions — the punch, the jump.
            GoalkeeperState::Jumping | GoalkeeperState::Punching => {
                GoalkeeperSpeedContext::Explosive
            }
            // The set: adjusting the angle at a shuffle, not a sprint.
            GoalkeeperState::PreparingForSave if !KeeperDebug::set_pace_off() => {
                GoalkeeperSpeedContext::Positioning
            }
            GoalkeeperState::PreparingForSave => GoalkeeperSpeedContext::Explosive,
            // Actively covering ground: rushing off the line, closing on a
            // claim, sprinting to a loose ball.
            // Closing down a man through on goal is the same running.
            GoalkeeperState::Catching
            | GoalkeeperState::ComingOut
            | GoalkeeperState::TakeBall
            | GoalkeeperState::OneOnOne => GoalkeeperSpeedContext::Active,
            // On the floor: a scramble.
            GoalkeeperState::GettingUp => GoalkeeperSpeedContext::Grounded,
            // Reading the game and adjusting the angle.
            GoalkeeperState::Standing
            | GoalkeeperState::ReturningToGoal
            | GoalkeeperState::PickingUpBall => GoalkeeperSpeedContext::Positioning,
            // Ball under control or in hand — minimal movement.
            GoalkeeperState::Walking
            | GoalkeeperState::HoldingBall
            | GoalkeeperState::Distributing
            | GoalkeeperState::Throwing
            | GoalkeeperState::Kicking
            | GoalkeeperState::Clearing => GoalkeeperSpeedContext::Casual,
        }
    }

    fn change_state(player: &mut MatchPlayer, state: PlayerState) {
        // Normal state-machine hand-off: a state handler returned a new
        // state via `StateChangeResult`. Routed through the single
        // transition API so the timer reset and graph audit are uniform.
        player.transition_to(state, TransitionSource::Handler);
    }

    /// States that legitimately carry a `pending_shot_reason` into a
    /// Shoot event. A reason-less transition to any OTHER state clears
    /// the flag (see `process`) so an aborted shot can't arm a free,
    /// helper-bypassing shot on a later Shooting entry.
    fn is_shot_emitting_state(state: PlayerState) -> bool {
        matches!(
            state,
            PlayerState::Forward(
                ForwardState::Shooting | ForwardState::Heading | ForwardState::Finishing
            ) | PlayerState::Midfielder(
                MidfielderState::Shooting
                    | MidfielderState::DistanceShooting
                    | MidfielderState::Heading
            ) | PlayerState::Defender(DefenderState::Shooting | DefenderState::Heading)
        )
    }
}

#[cfg(test)]
mod state_id_tests {
    use super::PlayerState;
    use crate::r#match::defenders::states::DefenderState;
    use crate::r#match::forwarders::states::ForwardState;
    use crate::r#match::goalkeepers::states::state::GoalkeeperState;
    use crate::r#match::midfielders::states::MidfielderState;
    use std::collections::BTreeSet;

    #[test]
    fn role_discriminants_are_strictly_increasing_and_unique() {
        // `ALL` must list every variant in ascending discriminant order.
        // Reorder a variant and its discriminant no longer climbs, failing
        // here before any table indexed by it is misnumbered.
        //
        // Equality with the slot index is NOT required: retiring a state
        // leaves a permanent hole in the id space (the GK band has holes
        // at 1, 13, 15, 16, 20) so a surviving id never changes meaning.
        fn assert_ascending<S: Copy + Into<u16>>(all: &[S], role: &str) {
            let mut prev: Option<u16> = None;
            for (i, s) in all.iter().enumerate() {
                let id: u16 = (*s).into();
                if let Some(p) = prev {
                    assert!(p < id, "{role}::ALL[{i}] discriminant {id} must exceed {p}");
                }
                prev = Some(id);
            }
        }
        // `as u16` per role — the enums don't share a trait, so map first.
        let gk: Vec<u16> = GoalkeeperState::ALL.iter().map(|s| *s as u16).collect();
        let df: Vec<u16> = DefenderState::ALL.iter().map(|s| *s as u16).collect();
        let mf: Vec<u16> = MidfielderState::ALL.iter().map(|s| *s as u16).collect();
        let fw: Vec<u16> = ForwardState::ALL.iter().map(|s| *s as u16).collect();
        assert_ascending(&gk, "GoalkeeperState");
        assert_ascending(&df, "DefenderState");
        assert_ascending(&mf, "MidfielderState");
        assert_ascending(&fw, "ForwardState");

        // Every band must stay inside the recorder's dense window
        // (`BAND_WIDTH = 25` in `transition::recorder`) or the seen-edge
        // bitmap silently falls back to the Mutex path.
        for (role, ids) in [
            ("GoalkeeperState", &gk),
            ("DefenderState", &df),
            ("MidfielderState", &mf),
            ("ForwardState", &fw),
        ] {
            let max = ids.iter().copied().max().unwrap();
            assert!(max < 25, "{role} discriminant {max} outgrew the id band");
        }
    }

    #[test]
    fn compact_id_snapshot() {
        // Pin the entire id space. If a state is added, removed, reordered
        // or renumbered, this fails, so the change is made on purpose.
        //
        // The GK band deliberately has holes (101 / 113 / 115 / 116 / 120)
        // where `Resting`, `Passing`, `Tackling`, `Shooting` and `Running` were
        // retired, and the forward band two, at 414 and 418, where `Assisting`
        // and `Resting` were.
        // Ids are never reused. Recordings store names, so they decode
        // whatever the ids do; the census tables are what the ids index.
        let all = PlayerState::all();
        assert_eq!(all.len(), 2 + 18 + 21 + 22 + 20, "state count changed");
        assert_eq!(GoalkeeperState::ALL.len(), 18);
        assert_eq!(DefenderState::ALL.len(), 21);
        assert_eq!(MidfielderState::ALL.len(), 22);
        assert_eq!(ForwardState::ALL.len(), 20);

        let mut ids: Vec<u16> = all.iter().map(|s| s.compact_id()).collect();
        let unique: BTreeSet<u16> = ids.iter().copied().collect();
        assert_eq!(unique.len(), ids.len(), "compact_ids must be unique");

        ids.sort_unstable();
        let mut expected: Vec<u16> = vec![0, 1]; // Injured, Recovering
        // 18 GK — 101/113/115/116/120 retired, ids never reused.
        expected.extend([
            100, 102, 103, 104, 105, 106, 107, 108, 109, 110, 111, 112, 114, 117, 118, 119, 121,
            122,
        ]);
        // 21 DEF (222 = Jockeying) — 203 `Resting` and 218 `Guarding` retired.
        expected.extend((200..=222u16).filter(|id| *id != 203 && *id != 218));
        // 22 MID (321 = Jockeying, 322 = HoldingShape, 323 = TrackingBack) —
        // 301 `Distributing` and 312 `Resting` retired.
        expected.extend((300..=323u16).filter(|id| *id != 301 && *id != 312));
        // 20 FWD (419 = HoldingWidth, 420 = Jockeying, 421 = HoldingShape) —
        // 414 `Assisting` and 418 `Resting` retired, never reused.
        expected.extend((400..=421u16).filter(|id| *id != 414 && *id != 418));
        assert_eq!(ids, expected, "compact_id space drifted");

        // Anchor a few named states so an intra-band reorder is caught
        // even though the band-set check above would not notice it.
        assert_eq!(PlayerState::Injured.compact_id(), 0);
        assert_eq!(PlayerState::Recovering.compact_id(), 1);
        assert_eq!(
            PlayerState::Goalkeeper(GoalkeeperState::Standing).compact_id(),
            100
        );
        // Survivors kept their pre-removal ids across the GK holes.
        assert_eq!(
            PlayerState::Goalkeeper(GoalkeeperState::PreparingForSave).compact_id(),
            117
        );
        assert_eq!(
            PlayerState::Goalkeeper(GoalkeeperState::TakeBall).compact_id(),
            119
        );
        assert_eq!(
            PlayerState::Goalkeeper(GoalkeeperState::OneOnOne).compact_id(),
            121
        );
        assert_eq!(
            PlayerState::Goalkeeper(GoalkeeperState::GettingUp).compact_id(),
            122
        );
        assert_eq!(
            PlayerState::Defender(DefenderState::AttackingCorner).compact_id(),
            219
        );
        assert_eq!(
            PlayerState::Defender(DefenderState::Crossing).compact_id(),
            220
        );
        assert_eq!(
            PlayerState::Midfielder(MidfielderState::Guarding).compact_id(),
            318
        );
        assert_eq!(
            PlayerState::Midfielder(MidfielderState::Heading).compact_id(),
            319
        );
        assert_eq!(
            PlayerState::Forward(ForwardState::CrossReceiving).compact_id(),
            411
        );
    }

    #[test]
    fn no_state_is_reserved_any_more() {
        // Injured used to be reserved — implemented but with no inbound
        // transition. It is now wired to the in-match injury roll, so the
        // reserved set is empty and the reachability guard covers every
        // state in the universe.
        assert!(PlayerState::reserved_states().is_empty());
        assert!(!PlayerState::entry_states().contains(&PlayerState::Injured));
        assert_eq!(PlayerState::Injured.compact_id(), 0);
    }

    #[test]
    fn committed_actions_are_short_physical_ones() {
        use crate::r#match::midfielders::states::MidfielderState;

        // A keeper already committed to a dive, and a header already
        // launched, must be shielded from the loose-ball redirects.
        assert!(PlayerState::Goalkeeper(GoalkeeperState::Diving).is_committed_action());
        assert!(PlayerState::Forward(ForwardState::Heading).is_committed_action());
        assert!(PlayerState::Defender(DefenderState::Clearing).is_committed_action());
        assert!(PlayerState::Midfielder(MidfielderState::Heading).is_committed_action());
        assert!(PlayerState::Injured.is_committed_action());

        // …but `Tackling` is CONTAINMENT, not an action. The challenge
        // resolves inside one `process()`; the state itself is a man
        // standing his opponent up, and freezing him out of the chase for
        // the 600 ms he does it is how a ball that comes loose at his feet
        // goes to somebody else.
        assert!(!PlayerState::Defender(DefenderState::Tackling).is_committed_action());
        assert!(!PlayerState::Midfielder(MidfielderState::Tackling).is_committed_action());
        assert!(!PlayerState::Forward(ForwardState::Tackling).is_committed_action());

        // Deliberative / positional states stay interruptible so nobody is
        // frozen out of a chase for a meaningful stretch of play.
        assert!(!PlayerState::Forward(ForwardState::Passing).is_committed_action());
        assert!(!PlayerState::Midfielder(MidfielderState::SwitchingPlay).is_committed_action());
        assert!(!PlayerState::Defender(DefenderState::HoldingLine).is_committed_action());
        assert!(!PlayerState::Goalkeeper(GoalkeeperState::Standing).is_committed_action());
        assert!(!PlayerState::Goalkeeper(GoalkeeperState::TakeBall).is_committed_action());
    }
}
