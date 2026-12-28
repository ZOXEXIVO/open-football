use crate::club::player::events::PositionLoad;
use crate::club::player::mind::KickoffMind;
use crate::club::player::traits::PlayerTrait;
#[cfg(feature = "match-logs")]
use crate::r#match::MatchTally;
#[cfg(feature = "match-logs")]
use crate::r#match::MovementEffort;
use crate::r#match::PlayerMatchEndStats;
use crate::r#match::defenders::states::DefenderState;
use crate::r#match::defenders::states::shared::DefenderCondition;
use crate::r#match::engine::adherence::Adherence;
#[cfg(feature = "match-logs")]
use crate::r#match::engine::ball::ball::stall::dead_ball_diag::MotionCensus;
use crate::r#match::engine::ball::ball::{Ball, GRAVITY_PER_TICK, RunOff};
use crate::r#match::engine::engine::MATCH_HALF_TIME_MS;
use crate::r#match::engine::flow::touchline::TouchlineStand;
use crate::r#match::engine::officiating::restart_shape::RestartShape;
use crate::r#match::engine::player::injury::{InjuryGrade, InjuryRisk};
use crate::r#match::engine::result::PlayerMatchPhysicalSnapshot;
use crate::r#match::engine::tactics::TacticalPositions;
use crate::r#match::engine::zones::MatchZone;
use crate::r#match::events::EventCollection;
use crate::r#match::forwarders::states::ForwardState;
use crate::r#match::forwarders::states::shared::ForwardCondition;
use crate::r#match::goalkeepers::states::shared::GoalkeeperCondition;
use crate::r#match::goalkeepers::states::state::GoalkeeperState;
use crate::r#match::midfielders::states::MidfielderState;
use crate::r#match::midfielders::states::shared::MidfielderCondition;
#[cfg(feature = "match-logs")]
use crate::r#match::player::diagnostics::defender_census::BackLine;
#[cfg(feature = "match-logs")]
use crate::r#match::player::diagnostics::motion_diag::{self, M_PER_UNIT};
use crate::r#match::player::keeper_motion::KeeperMotion;
use crate::r#match::player::memory::PlayerMemory;
use crate::r#match::player::state::{PlayerMatchState, PlayerState};
use crate::r#match::player::statistics::MatchPlayerStatistics;
use crate::r#match::player::strategies::players::ops::effective_skill::SkillBands;
use crate::r#match::player::strategies::players::ops::skill_composites as sc;
use crate::r#match::player::transition::TransitionSource;
#[cfg(feature = "match-logs")]
use crate::r#match::player::waypoints::census::WaypointCensus;
use crate::r#match::player::waypoints::{TacticalRoutes, WaypointExit, WaypointManager};
use crate::r#match::shared_states::{
    ChallengeKind, CounterPress, CounterPressCall, FatigueLoad, LostBall, RecoveryChallenge,
    TackleEngagement,
};
use crate::r#match::{
    ActivityIntensity, ConditionContext, GameTickContext, MatchContext, StateProcessingContext,
};
use crate::utils::DateUtils;
use crate::{
    PersonAttributes, Player, PlayerAttributes, PlayerFieldPositionGroup, PlayerPositionType,
    PlayerSkills, RoleLevels,
};
use chrono::NaiveDate;
use nalgebra::Vector3;
use std::fmt::*;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::club::staff::BenchAssessment;
use crate::club::staff::perception::AbilityEstimator;
use crate::club::staff::perception::FootballObserver;
#[cfg(feature = "match-logs")]
use crate::r#match::TransitionGraph;
#[cfg(feature = "match-logs")]
use crate::r#match::engine::ball::ball::teleport::PSITE_BOUNDARY;
#[cfg(feature = "match-logs")]
use crate::r#match::engine::ball::ball::teleport::PlayerTeleportCensus;
use crate::r#match::engine::officiating::restart_plan::RestartPlan;
#[cfg(debug_assertions)]
use log::debug;

/// Recent observations of a named teammate. Role pairs keep different
/// uses of the same two players separate after a change of shape.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct PartnerHistory {
    pub id: u32,
    pub shared: Vec<(PlayerPositionType, PlayerPositionType, u16)>,
    pub sessions: u8,
    pub communication: f32,
}

#[derive(Debug, Clone)]
pub struct MatchPlayer {
    pub bench_assessment: BenchAssessment,
    pub id: u32,
    pub position: Vector3<f32>,
    pub start_position: Vector3<f32>,
    pub attributes: PersonAttributes,
    pub team_id: u32,
    pub player_attributes: PlayerAttributes,
    pub skills: PlayerSkills,
    pub tactical_position: TacticalPositions,
    pub velocity: Vector3<f32>,
    /// Upward speed in **metres per tick**, and the reason it is not simply
    /// `velocity.z`.
    ///
    /// The two axes do not share a unit: `velocity.x/y` are 0.125 m grid
    /// units per 10 ms tick, while the vertical axis is metric — the same
    /// split the ball carries (see [`GRAVITY_PER_TICK`]). Folding a metric
    /// rise into the horizontal vector puts it inside the acceleration
    /// limiter and the `max_speed` clamp in `PlayerMatchState::process`,
    /// both of which take a 3-D norm, so a leap is scaled by a limit
    /// expressed in the wrong unit and then thrown away entirely by
    /// [`MatchPlayer::move_to`], which only ever integrated x and y.
    ///
    /// That is exactly what happened to the goalkeeper jump for as long as
    /// it existed: `GoalkeeperJumpingState` computed a textbook `sin` arc,
    /// spent part of the keeper's horizontal speed budget on it, and never
    /// moved him a millimetre. Kept apart here so it cannot happen again.
    pub vertical_speed: f32,
    /// Metres above the turf. Deliberately NOT `position.z`, which stays 0
    /// for every player exactly as it always has.
    ///
    /// `position` is a two-dimensional pitch coordinate with a vestigial
    /// third component, and the engine is full of helpers that treat it as a
    /// true 3-vector — `VectorExtensions::distance_to`, every
    /// `(ball - player).magnitude()` — while the ball's z is metres and the
    /// player's x/y are 0.125 m grid units. Putting a real height into
    /// `position.z` therefore silently adds the keeper's own leap to his
    /// distance from the ball, in the wrong unit, inside every reach and
    /// catch gate in the goalkeeper state machine. Measured: it moved
    /// save% by double digits.
    ///
    /// So the leap lives here instead, where nothing can read it by
    /// accident, and the recorder copies it into the sample's z on the way
    /// out (`MatchPositionData::write_match_positions`) so the replay still
    /// shows a keeper leaving the ground. Making those distance helpers
    /// genuinely 2-D-plus-height is the real fix, and a much larger one.
    pub height: f32,
    /// The apex, in metres, of the split-step he is on — zero on the
    /// ground and through any real leap.
    ///
    /// A goalkeeper's split-step is a hop of a few centimetres timed to the
    /// strike, and it is the one thing that separates a keeper who is
    /// *about to* save from one standing there: he lands as the ball
    /// leaves the foot and pushes off from the landing. It rides the same
    /// vertical axis as the leap, so the recording carries it for free,
    /// but it has to be told apart from a dive — a dive can push off FROM
    /// it (see [`MatchPlayer::leap`]), and the physics must not read a man
    /// on a split-step as a man already thrown at the ball. See
    /// [`MatchPlayer::hop`] and `KeeperSplitStep`.
    pub hop_apex: f32,
    /// Present only on the player currently assigned to goal.
    pub keeper_motion: Option<KeeperMotion>,
    /// The `y`, on the goal line, a goalkeeper has committed his dive to
    /// — `Some` only while he is in `Diving` and only when the dive was a
    /// GUESS rather than a read. See `KeeperPenaltyStance` and
    /// `KeeperShotDive::aim_y`.
    pub dive_aim: Option<f32>,
    pub side: Option<PlayerSide>,
    /// Where the REPLAY draws him while he is off the pitch — his place in
    /// the row in front of the dugout, and, during a substitution, the line
    /// he walks in or out along. `None` for anyone who is one of the eleven.
    ///
    /// Deliberately a second coordinate rather than a use of [`Self::position`]:
    /// everybody off the pitch is parked at the sentinel `(-500, -500)`
    /// because the bench is chained into the same proximity table the players
    /// are scanned in. See [`TouchlineStand`] for the whole argument.
    pub touchline: Option<TouchlineStand>,
    pub state: PlayerState,
    /// Ticks spent in the current `state`, counted in **AI ticks** (full
    /// `game_tick_inner` passes), not raw simulation ticks. The engine
    /// alternates full AI ticks with movement-only "light" ticks; only
    /// full ticks run the state machine, so this counter advances once
    /// per AI decision. Every per-state timeout (`in_state_time > N`) and
    /// the fatigue curve are calibrated in these units. Reset to 0 by
    /// [`MatchPlayer::transition_to`] (a true state-machine transition) and
    /// by [`MatchPlayer::redirect_to_fresh`] (the out-of-band loose-ball /
    /// reset overrides). See `game_tick_light` for why light ticks leave it
    /// alone.
    pub in_state_time: u64,
    /// The state occupied immediately BEFORE the current one, ignoring
    /// self-transitions. Read by the decision-commitment guard in
    /// [`PlayerMatchState::process`] to recognise a transition that
    /// merely undoes the last one; see `DecisionCommitment`.
    pub previous_state: Option<PlayerState>,
    pub statistics: MatchPlayerStatistics,
    pub use_extended_state_logging: bool,

    pub waypoint_manager: WaypointManager,

    pub memory: PlayerMemory,

    /// Accumulates fractional condition changes across ticks
    pub fatigue_accumulator: f32,

    /// Exertion level the AI assigned to this player on the last full
    /// tick — the same `ActivityIntensity` the fatigue model reads.
    /// Drives movement speed via `MovementEffort` so off-ball play
    /// jogs/cruises instead of pinning to a sprint. Written in
    /// `ConditionProcessor::process`; defaults to `Moderate` pre-kickoff.
    pub last_activity_intensity: ActivityIntensity,

    /// Cached waypoint vectors (only changes on substitution/half-time swap)
    cached_waypoints: Vec<Vector3<f32>>,

    /// Signature moves (PPMs) — read by decision helpers to bias behaviour.
    pub traits: Vec<PlayerTrait>,

    /// Yellow cards accumulated in this match. 2 → red.
    pub yellow_cards: u8,
    /// Fouls committed in this match. Feeds end-of-match stats.
    pub fouls_committed: u8,
    /// Gone from the pitch for the rest of the match — sent off, or carried
    /// off injured with no change left to replace him. Skip state
    /// processing, treat as off the field.
    pub off_pitch: bool,
    /// Ticks remaining before this player may attempt another tackle.
    /// Decremented each tick in `update()`. Blocks Tackling-state entry
    /// via `can_attempt_tackle()`. Prevents the Tackling-state machine
    /// from re-firing attempts via Standing/Running/Covering/etc. paths
    /// within the same second, which would otherwise produce 40+ fouls
    /// per team in the first 5 minutes of every match.
    pub tackle_cooldown: u16,
    /// Consecutive AI ticks this player has spent within
    /// [`TackleEngagement::CONTACT`] of an opposing ball carrier, while
    /// in a challenging state. Zero the moment either stops being true.
    ///
    /// # Why the commitment clock cannot be `in_state_time`
    ///
    /// [`TackleDecision`] rolls once per moment rather than per tick, and
    /// the moment it is trying to price is *a defender standing his man
    /// up*. `in_state_time` counts something else: ticks since he entered
    /// the `Tackling` state, which begins at up to 25u — the five
    /// box-emergency routes and `Pressing`'s own hand-off all send him in
    /// from outside contact — and an attempt is only ever rolled inside
    /// `CONTACT` (10u = 1.25 m). So the cadence was counting the RUN and
    /// the challenge together.
    ///
    /// Two things followed, and both are in the census. `is_eligible`
    /// is `% DECISION_INTERVAL_TICKS`, so the documented "entry always
    /// counts" roll fired while he was still three metres away with
    /// `reach` at its floor, and was then discarded by the distance guard
    /// that sits above it; by the time he actually arrived the phase had
    /// moved on and he waited out the rest of the interval doing nothing.
    /// Measured: **46% of the players in a `Tackling` state are inside
    /// contact**, and a carrier inside our own penalty area — where a
    /// possession lasts a second or two — drew 20 commit decisions a
    /// match between every defender on the pitch.
    ///
    /// Counting CONTACT instead makes the roll happen on the tick he
    /// arrives, which is when a real defender either goes or does not.
    pub contact_ticks: u16,
    /// AI ticks `Recovering` holds him for.
    pub(crate) recovery_ticks: u64,
    /// Ticks spent below the low-condition line since jadedness last rose.
    low_condition_ticks: u64,
    /// Consecutive AI ticks within [`RecoveryChallenge::REACH`] of an
    /// opposing carrier — the dwell a stretched challenge is a function
    /// of, as `contact_ticks` is for a block tackle. See
    /// [`Self::tick_contact_clock`] for why the two bands are separate
    /// clocks rather than one widened one.
    pub stretch_ticks: u16,
    /// Tagged reason for the next Shoot event. Set by each transition
    /// point that routes into the Shooting state (e.g. "FWD_RUN_PRIO05",
    /// "FWD_POINT_BLANK", "MID_POINT_BLANK_RUN"). The Shooting state
    /// reads this and attaches it to the emitted Shoot event so the
    /// per-match shot-reason log shows which code path fired the shot.
    /// Cleared after consumption.
    pub pending_shot_reason: Option<&'static str>,

    /// Where this player has been told to stand for the corner that is
    /// being taken, if one is. Written by the corner set-up teleport
    /// (`CornerShape::plan` decides it), read by `SetPieceHold` in the state
    /// dispatcher, cleared the moment the restart stops being a corner.
    ///
    /// A corner in this engine lives about a second and a half — the
    /// taker is teleported onto the ball and the cross leaves his boot
    /// 50 ms later — so the shape only has to survive that long. But
    /// without something pinning it, it does not: a midfielder dropped
    /// into his own six-yard box goes straight back to `Creating Space`
    /// and sprints out of the area while the ball is still in the air.
    pub set_piece_station: Option<Vector3<f32>>,

    /// Manager flag protecting this player from fatigue / development subs.
    /// Mirrored from `Player::is_force_match_selection` at squad-build time.
    pub is_force_match_selection: bool,

    /// Player's birth date, mirrored from the source `Player`. Read by the
    /// in-match substitution logic to apply age-appropriate protection
    /// thresholds for under-18 players (lower fatigue ceiling, condition
    /// floor that overrides the manager's force-selection flag).
    pub birth_date: NaiveDate,

    /// Match-time (in ms) at which the player entered the field.
    /// Starters are stamped with 0; substitutes are stamped with
    /// `context.total_match_time` at swap time. The end-of-match rating
    /// helper computes minutes-played as
    /// `(exit_or_now - entry_match_time_ms) / 60_000`, which fixes the
    /// previous behaviour where every player — even an 80th-minute sub —
    /// was credited with full match minutes.
    pub entry_match_time_ms: u64,
    /// True when the player entered via a forced (medical / emergency)
    /// substitution rather than a planned one. A planned sub was
    /// warming the touchline; a forced sub walks on cold and pays a
    /// larger post-entry settling penalty in `effective_skill`.
    pub entered_cold: bool,
    /// Last tick at which a pressure event was credited for this
    /// player. Used as a per-player cooldown so a defender shadowing
    /// the carrier across many ticks racks up one pressure per "press
    /// burst" rather than one per tick.
    pub last_pressure_tick: u64,

    /// Condition the player carried onto the pitch — kickoff for
    /// starters, swap-time for substitutes. Stamped once at
    /// construction (or at the substitution swap) and never mutated
    /// after that. Read by the engine end-of-match path to build the
    /// `PlayerMatchPhysicalSnapshot` that drives the post-match
    /// condition-drop formula on the persisted `Player`.
    pub starting_condition: i16,

    /// Recovery debt the player walked onto the pitch with — copied
    /// from `Player::load::recovery_debt` at construction (or at the
    /// substitution swap) and never mutated during the match. Read by
    /// the in-match condition processor so a player with heavy legs
    /// tires faster than a fresh player with the same NF/stamina, and
    /// so a back-to-back schedule shows up in the tick-by-tick drain
    /// not just the post-match summary. Lives on MatchPlayer (rather
    /// than reaching back through `PlayerLoad`) so the hot per-tick
    /// path doesn't touch the persisted simulator data.
    pub starting_recovery_debt: f32,

    /// Home-crowd arousal multiplier applied inside `effective_skill`
    /// (1.0 = neutral). Stamped once at match start from the match
    /// environment: home players slightly above 1.0, away players
    /// slightly below, both scaled by `crowd_intensity ×
    /// home_advantage`. This is the play-quality half of home
    /// advantage (the documented crowd-arousal / travel-discomfort
    /// effect, worth ~+0.35 home goals at equal strength in real
    /// football); the officiating half lives in
    /// `RefereeProfile::home_bias`. Flows through every skill-mediated
    /// action via `effective_skill`, so it shifts duels, passing,
    /// saves and finishing continuously instead of dialling any single
    /// outcome.
    pub crowd_arousal: f32,

    /// Pre-match performance settledness multiplier (1.0 = fully
    /// settled and match-sharp), stamped once at construction from
    /// `Player::match_performance_settledness`: transfer settling
    /// (linear recovery over the 84-day window, depth scaled by
    /// adaptability) × rustiness (`match_readiness` below the
    /// match-fit band). Consumed inside `effective_skill` alongside
    /// `crowd_arousal`, so an unsettled or rusty player genuinely
    /// plays worse across every skill-mediated action and the
    /// outcome-based rating dips on its own — no rating-side bias.
    /// Floor 0.90.
    pub settledness: f32,

    /// Pre-match form multiplier (1.0 = an ordinary day), stamped once
    /// at construction from `Player::matchday_form`. Mean 1.0 for every
    /// player; only its SPREAD varies, widened by youth and by low
    /// consistency / concentration / professionalism / composure.
    ///
    /// Consumed inside `effective_skill` alongside `settledness`, so a
    /// player having a bad day genuinely misplaces passes and loses
    /// duels rather than merely printing a lower number — and the
    /// outcome-based rating follows the stat line it always follows.
    /// See `club::player::personality::form` for why this belongs here
    /// and not at the rating layer.
    pub matchday_form: f32,
    /// The state of mind he brought to kickoff — assurance, belief, morale.
    /// Seeds his match psychology once the standard of the match is known;
    /// the match never reads his career. See `KickoffMind`.
    pub kickoff_mind: KickoffMind,
    /// His level in every role, so a re-lay or a substitution reads how well
    /// he knows the place he is put in.
    pub role_levels: RoleLevels,
    /// How much he believes in the head coach's plan, 0–1
    /// (`CoachPlayerBond::tactical_buy_in`); 0.5 with no coach to believe in.
    pub buy_in: f32,
    /// How closely he follows the plan, as last read.
    pub adherence: Adherence,
    /// The team-mates he has started alongside in the club's recent
    /// record; `None` with no record, when he counts as settled with all.
    pub started_with: Option<Vec<u32>>,
    pub partners: Vec<PartnerHistory>,
    pub restarts: RestartPlan,

    /// The worst injury he has picked up in this match, if any. Read by
    /// the treatment, the medical pass, his effective skill and, after the
    /// match, by the player himself through the physical snapshot.
    pub injury: Option<InjuryGrade>,
    /// Match time at which his treatment is over.
    pub treated_by_ms: u64,
    /// A ball his side lost, by him or near him, until he has reacted to it.
    pub lost_ball: Option<LostBall>,
    /// A save he made on his feet, waiting for his next decision to carry
    /// it out — see [`MatchPlayer::on_save_outcome`]. Spent by that decision.
    pub pending_save: Option<SaveOutcome>,
    /// What a goalkeeper coming for a high ball means to do with it, chosen
    /// as he commits and kept while he is on the claim.
    pub claim_intent: Option<ClaimIntent>,
    /// The challenge his last decision went into, for the challenging state
    /// to roll on the same tick. Cleared at the start of every AI tick.
    pub staged_challenge: Option<ChallengeKind>,
    /// A high ball a contest has given him to head — see
    /// [`MatchPlayer::on_aerial_award`]. Spent once no header is coming to
    /// him.
    pub aerial_award: bool,
    /// The aerial contest's decision on that claim, for the claim states to
    /// carry out — see [`MatchPlayer::on_claim_outcome`].
    pub pending_claim: Option<ClaimOutcome>,
    /// A goalkeeper's ground speed as the last shot at his goal was struck, in
    /// u/tick — see [`MatchPlayer::on_strike_seen`].
    pub strike_speed: f32,

    /// Memo for `skills.max_speed_with_condition(condition)` keyed on
    /// the condition value it was computed for. Skills are static
    /// in-match and condition only moves when the fatigue accumulator
    /// crosses a whole point, yet the fatigue processor, the velocity
    /// speed cap and every steering behaviour re-derive this value —
    /// 3-4 times per player per AI tick. Same pure function, same
    /// inputs ⇒ the memoized value is bit-identical (the accessor
    /// carries a debug oracle). Packed into one relaxed atomic (not a
    /// `Cell`) so `MatchPlayer` stays `Sync` — league/world harnesses
    /// share rosters across match threads.
    max_speed_memo: MaxSpeedMemo,

    /// Per-tick motion / state-churn accumulator for the runtime flicker
    /// tracer. Dev-only: the field, and every site that touches it,
    /// compile out without `match-logs`.
    #[cfg(feature = "match-logs")]
    pub(crate) motion_trace: motion_diag::MotionTrace,

    /// Memo for the fatigue processor's velocity curve, keyed on
    /// `(intensity_ratio_sq bits, sprint_peak bits)` — see
    /// `ConditionProcessor::velocity_fatigue_curve`. The curve costs a
    /// `sqrt` + `powf` per player per processed tick, yet its input is
    /// bit-stable across ticks whenever the player cruises at a steady
    /// velocity (every LOD-skipped tick, every settled `Arrive`). Plain
    /// tuple (not a `Cell`): the condition processor holds `&mut`, and a
    /// plain field keeps `MatchPlayer` `Sync`. The sentinel peak-bits `0`
    /// never matches a real key (sprint peaks are 7/9/10).
    pub(crate) velocity_fatigue_memo: (u32, u32, f32),

    /// The fatigue processor's per-player multipliers — see
    /// `FatigueLoad`. `None` until his first processed tick.
    pub(crate) fatigue_load: Option<FatigueLoad>,

    /// The fatigue model's bands and `decision_quality` as last priced —
    /// see [`MatchPlayer::refresh_skill_reads`]. `None` until the first
    /// refresh.
    skill_reads: Option<SkillReads>,
}

/// What a save left a keeper with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveOutcome {
    /// The ball is in his hands.
    Held,
    /// It came off him and is loose: tipped, parried, spilled or beaten.
    Loose,
}

/// How a goalkeeper means to play a high ball he comes for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClaimIntent {
    Catch,
    Punch,
}

/// How the aerial contest decided a goalkeeper's claim.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClaimOutcome {
    /// In his gloves.
    Caught,
    /// His fist met it: the punch is his to throw.
    Punched,
    /// He got to it and lost it, and it is loose near him.
    Flapped,
}

/// Everything a player's skill reads depend on that can move in a match.
/// Skills themselves are static in-match.
#[derive(Debug, Clone, Copy, PartialEq)]
struct SkillReadsKey {
    condition: i16,
    minute: u32,
    entry_match_time_ms: u64,
    entered_cold: bool,
    crowd_arousal: u32,
    settledness: u32,
    matchday_form: u32,
    injury: Option<InjuryGrade>,
}

impl SkillReadsKey {
    #[inline]
    fn of(player: &MatchPlayer, minute: u32) -> Self {
        SkillReadsKey {
            condition: player.player_attributes.condition,
            minute,
            entry_match_time_ms: player.entry_match_time_ms,
            entered_cold: player.entered_cold,
            crowd_arousal: player.crowd_arousal.to_bits(),
            settledness: player.settledness.to_bits(),
            matchday_form: player.matchday_form.to_bits(),
            injury: player.injury,
        }
    }
}

/// A player's [`SkillBands`] and `decision_quality`, with the key they
/// were priced on. Both are pure functions of that key, yet every
/// fatigue-aware skill read rebuilt the bands and the shape tether asks
/// for `decision_quality` on almost every player every tick. A plain
/// field, re-priced only through `&mut` (so `MatchPlayer` stays `Sync`),
/// and served only on an exact key match — a stale entry is never read,
/// the reader prices afresh instead.
#[derive(Debug, Clone, Copy)]
struct SkillReads {
    key: SkillReadsKey,
    bands: SkillBands,
    decision_quality: f32,
}

/// `(condition, max_speed)` packed into one `AtomicU64` (key in the high
/// half, `f32` bits in the low). Relaxed ordering is enough: the value is
/// a pure function of its key, so a racing writer can only store the
/// same bits.
#[derive(Debug)]
struct MaxSpeedMemo(AtomicU64);

impl MaxSpeedMemo {
    /// Real packed values keep the key in bits 32..48, so the top word
    /// never reaches `u64::MAX`.
    const EMPTY: u64 = u64::MAX;

    fn new() -> Self {
        MaxSpeedMemo(AtomicU64::new(Self::EMPTY))
    }

    #[inline]
    fn get(&self) -> Option<(i16, f32)> {
        let packed = self.0.load(Ordering::Relaxed);
        if packed == Self::EMPTY {
            return None;
        }
        Some(((packed >> 32) as u16 as i16, f32::from_bits(packed as u32)))
    }

    #[inline]
    fn set(&self, key: i16, value: f32) {
        let packed = ((key as u16 as u64) << 32) | value.to_bits() as u64;
        self.0.store(packed, Ordering::Relaxed);
    }
}

impl Clone for MaxSpeedMemo {
    fn clone(&self) -> Self {
        MaxSpeedMemo(AtomicU64::new(self.0.load(Ordering::Relaxed)))
    }
}

impl MatchPlayer {
    /// Age in whole years on `today`. Defined here (not on `Player`) so
    /// match-side code never has to reach back through the simulator
    /// data graph.
    #[inline]
    pub fn age_at(&self, today: NaiveDate) -> u8 {
        DateUtils::age(self.birth_date, today)
    }

    /// `skills.max_speed_with_condition(condition)` through the
    /// per-condition memo — see [`MatchPlayer::max_speed_memo`].
    #[inline]
    pub fn max_speed_with_condition_cached(&self) -> f32 {
        let condition = self.player_attributes.condition;
        if let Some((key, cached)) = self.max_speed_memo.get()
            && key == condition
        {
            debug_assert_eq!(
                cached.to_bits(),
                self.skills.max_speed_with_condition(condition).to_bits(),
                "max-speed memo mismatch"
            );
            return cached;
        }
        let value = self.skills.max_speed_with_condition(condition);
        self.max_speed_memo.set(condition, value);
        value
    }

    /// Read his attributes against the standard of football in this
    /// match: every one moved by the same number of points — see
    /// `MatchStandard::measure`. The memos priced on the old values go
    /// with them.
    pub fn measure_against(&mut self, outfield_points: f32, goalkeeping_points: f32) {
        self.skills.shift(outfield_points, goalkeeping_points);
        self.max_speed_memo = MaxSpeedMemo::new();
        self.skill_reads = None;
    }

    /// Re-price the memoized skill reads if anything they were priced on
    /// has moved. Called where those inputs move: at the top of every
    /// update (the minute) and on a condition change.
    pub fn refresh_skill_reads(&mut self, minute: u32) {
        if self.skill_reads_at(minute).is_some() {
            return;
        }
        let bands = SkillBands::priced(self, minute);
        self.skill_reads = Some(SkillReads {
            key: SkillReadsKey::of(self, minute),
            bands,
            decision_quality: sc::decision_quality_with(self, &bands),
        });
    }

    /// His condition has just moved; keep the skill reads priced on it.
    pub fn on_condition_changed(&mut self) {
        if let Some(reads) = self.skill_reads {
            self.refresh_skill_reads(reads.key.minute);
        }
    }

    /// The memoized bands, if they are current for `minute`.
    #[inline]
    pub fn current_skill_bands(&self, minute: u32) -> Option<SkillBands> {
        self.skill_reads_at(minute).map(|reads| reads.bands)
    }

    /// The memoized `decision_quality`, if it is current for `minute`.
    #[inline]
    pub fn current_decision_quality(&self, minute: u32) -> Option<f32> {
        self.skill_reads_at(minute)
            .map(|reads| reads.decision_quality)
    }

    #[inline]
    fn skill_reads_at(&self, minute: u32) -> Option<&SkillReads> {
        self.skill_reads
            .as_ref()
            .filter(|reads| reads.key == SkillReadsKey::of(self, minute))
    }
}

impl MatchPlayer {
    /// Fast trait lookup used inside hot decision paths.
    #[inline]
    pub fn has_trait(&self, t: PlayerTrait) -> bool {
        self.traits.contains(&t)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum PlayerSide {
    Left,
    Right,
}

impl PlayerSide {
    /// Forward direction along the pitch's x-axis: +1 toward larger x
    /// for Left teams, -1 for Right. The math everywhere else in the
    /// engine uses this — never write `match side { Left => 1.0, ... }`
    /// inline or you'll inevitably miss a sign and produce the
    /// "right-side never reaches attacking third" bug we hit before.
    #[inline]
    pub fn forward_dir_x(self) -> f32 {
        match self {
            PlayerSide::Left => 1.0,
            PlayerSide::Right => -1.0,
        }
    }

    /// The end the other team is defending.
    #[inline]
    pub fn opposite(self) -> PlayerSide {
        match self {
            PlayerSide::Left => PlayerSide::Right,
            PlayerSide::Right => PlayerSide::Left,
        }
    }

    /// Own-goal x for a team defending this end.
    #[inline]
    pub fn own_goal_x(self, field_width: f32) -> f32 {
        match self {
            PlayerSide::Left => 0.0,
            PlayerSide::Right => field_width,
        }
    }

    /// The pitch x that sits `progress` of the way from this side's own
    /// goal line to the opponent's — the inverse of
    /// [`attacking_progress_x`](Self::attacking_progress_x).
    #[inline]
    pub fn x_at_progress(self, progress: f32, field_width: f32) -> f32 {
        self.own_goal_x(field_width) + self.forward_dir_x() * progress * field_width
    }

    /// Attacking progress for an x-coordinate, normalised to [0.0, 1.0]:
    ///   0.0 = own goal line, 1.0 = opponent goal line.
    /// Use this everywhere a "what fraction of the pitch have we
    /// covered" check is needed (attacking third, defensive third,
    /// halfway thresholds). Replaces the legacy
    ///   `(x * forward_dir) / field_width`
    /// formula, which produced NEGATIVE values for right-side teams —
    /// that broke `> 0.66` (attacking third) tests by construction
    /// while leaving `< 0.33` (defensive third) accidentally correct.
    #[inline]
    pub fn attacking_progress_x(self, x: f32, field_width: f32) -> f32 {
        if field_width <= 0.0 {
            return 0.0;
        }
        let raw = match self {
            PlayerSide::Left => x / field_width,
            PlayerSide::Right => (field_width - x) / field_width,
        };
        raw.clamp(0.0, 1.0)
    }

    /// Forward delta along x: positive = toward opponent goal, negative
    /// = toward own goal. The right shape for "is this pass forward?",
    /// "did this player advance?", and any signed forward-progress
    /// arithmetic. Side-direction is baked in.
    #[inline]
    pub fn forward_delta(self, from_x: f32, to_x: f32) -> f32 {
        (to_x - from_x) * self.forward_dir_x()
    }

    /// Same as `forward_delta` but normalised by field width — gives a
    /// signed [-1.0, 1.0]-ish ratio for the cases that previously used
    /// `((to.x - from.x) * dir) / field_width`.
    #[inline]
    pub fn forward_delta_norm(self, from_x: f32, to_x: f32, field_width: f32) -> f32 {
        if field_width <= 0.0 {
            return 0.0;
        }
        self.forward_delta(from_x, to_x) / field_width
    }
}

impl MatchPlayer {
    /// Build a match player from the persisted `Player`. `now` is the
    /// matchday date, used to derive the pre-match settledness stamp
    /// (transfer-settling needs a calendar); `None` — synthetic squads
    /// and unit fixtures — skips the transfer component but still reads
    /// match-readiness rustiness from the player's own state.
    pub fn from_player(
        team_id: u32,
        player: &Player,
        position: PlayerPositionType,
        use_extended_state_logging: bool,
        now: Option<NaiveDate>,
    ) -> Self {
        let date = now.or_else(|| AbilityEstimator::latest(player));
        let bench_assessment = date.map_or_else(Default::default, |date| {
            BenchAssessment::from_player(player, position, FootballObserver::Public, date)
        });
        Self::with_assessment(
            team_id,
            player,
            position,
            use_extended_state_logging,
            now,
            bench_assessment,
        )
    }

    pub(crate) fn with_assessment(
        team_id: u32,
        player: &Player,
        position: PlayerPositionType,
        use_extended_state_logging: bool,
        now: Option<NaiveDate>,
        bench_assessment: BenchAssessment,
    ) -> Self {
        MatchPlayer {
            bench_assessment,
            id: player.id,
            position: Vector3::zeros(),
            start_position: Vector3::zeros(),
            attributes: player.attributes,
            team_id,
            player_attributes: player.player_attributes,
            skills: player.skills,
            velocity: Vector3::zeros(),
            vertical_speed: 0.0,
            height: 0.0,
            hop_apex: 0.0,
            keeper_motion: None,
            dive_aim: None,
            tactical_position: TacticalPositions::new(position, None),
            side: None,
            touchline: None,
            state: Self::default_state(position),
            in_state_time: 0,
            previous_state: None,
            statistics: MatchPlayerStatistics::new(),
            waypoint_manager: WaypointManager::new(),
            use_extended_state_logging,
            memory: PlayerMemory::new(),
            fatigue_accumulator: 0.0,
            last_activity_intensity: ActivityIntensity::Moderate,
            cached_waypoints: Vec::new(),
            traits: player.traits.clone(),
            yellow_cards: 0,
            fouls_committed: 0,
            off_pitch: false,
            tackle_cooldown: 0,
            contact_ticks: 0,
            low_condition_ticks: 0,
            recovery_ticks: 0,
            stretch_ticks: 0,
            pending_shot_reason: None,
            set_piece_station: None,
            is_force_match_selection: player.is_force_match_selection,
            birth_date: player.birth_date,
            entry_match_time_ms: 0,
            entered_cold: false,
            last_pressure_tick: 0,
            starting_condition: player.player_attributes.condition,
            starting_recovery_debt: player.load.recovery_debt,
            crowd_arousal: 1.0,
            settledness: player.match_performance_settledness(now),
            matchday_form: player.matchday_form(now),
            kickoff_mind: player.kickoff_mind(now),
            role_levels: RoleLevels::of(&player.positions),
            buy_in: 0.5,
            adherence: Adherence::NEUTRAL,
            started_with: None,
            partners: Vec::new(),
            restarts: RestartPlan::default(),
            injury: None,
            treated_by_ms: 0,
            lost_ball: None,
            pending_save: None,
            claim_intent: None,
            staged_challenge: None,
            aerial_award: false,
            pending_claim: None,
            strike_speed: 0.0,
            max_speed_memo: MaxSpeedMemo::new(),
            velocity_fatigue_memo: (0, 0, 0.0),
            fatigue_load: None,
            skill_reads: None,
            #[cfg(feature = "match-logs")]
            motion_trace: Default::default(),
        }
    }

    /// Input-style constructor used by the distributed worker wire
    /// layer to rebuild a `MatchPlayer` from the wire payload. Takes
    /// only the fields that meaningfully cross the network — engine
    /// runtime state (memory, waypoints, in-state timers, statistics,
    /// fatigue accumulator) is initialised to the same defaults
    /// `from_player` uses at kickoff, so the rebuilt player is
    /// indistinguishable from one freshly selected on the worker.
    #[allow(clippy::too_many_arguments)]
    pub fn from_inputs(
        id: u32,
        team_id: u32,
        position: [f32; 3],
        start_position: [f32; 3],
        attributes: PersonAttributes,
        player_attributes: PlayerAttributes,
        skills: PlayerSkills,
        tactical_position: PlayerPositionType,
        side: Option<PlayerSide>,
        traits: Vec<PlayerTrait>,
        birth_date: NaiveDate,
        is_force_match_selection: bool,
        starting_condition: i16,
        starting_recovery_debt: f32,
        settledness: f32,
        matchday_form: f32,
        kickoff_mind: KickoffMind,
        role_levels: RoleLevels,
        buy_in: f32,
        use_extended_state_logging: bool,
    ) -> Self {
        MatchPlayer {
            bench_assessment: Default::default(),
            id,
            position: Vector3::new(position[0], position[1], position[2]),
            start_position: Vector3::new(start_position[0], start_position[1], start_position[2]),
            attributes,
            team_id,
            player_attributes,
            skills,
            velocity: Vector3::zeros(),
            vertical_speed: 0.0,
            height: 0.0,
            hop_apex: 0.0,
            keeper_motion: None,
            dive_aim: None,
            tactical_position: TacticalPositions::new(tactical_position, side),
            side,
            touchline: None,
            state: Self::default_state(tactical_position),
            in_state_time: 0,
            previous_state: None,
            statistics: MatchPlayerStatistics::new(),
            waypoint_manager: WaypointManager::new(),
            use_extended_state_logging,
            memory: PlayerMemory::new(),
            fatigue_accumulator: 0.0,
            last_activity_intensity: ActivityIntensity::Moderate,
            cached_waypoints: Vec::new(),
            traits,
            yellow_cards: 0,
            fouls_committed: 0,
            off_pitch: false,
            tackle_cooldown: 0,
            contact_ticks: 0,
            low_condition_ticks: 0,
            recovery_ticks: 0,
            stretch_ticks: 0,
            pending_shot_reason: None,
            set_piece_station: None,
            is_force_match_selection,
            birth_date,
            entry_match_time_ms: 0,
            entered_cold: false,
            last_pressure_tick: 0,
            starting_condition,
            starting_recovery_debt,
            // Wire payloads predate the arousal field; the worker
            // re-stamps it at match start like the local path does.
            crowd_arousal: 1.0,
            // The pre-match settledness stamp is derived club-side (the
            // worker has no transfer calendar), so it crosses the wire
            // as a plain value.
            settledness,
            // Same for the form draw: it needs the matchday calendar,
            // which only the club side has.
            matchday_form,
            kickoff_mind,
            role_levels,
            buy_in,
            adherence: Adherence::NEUTRAL,
            started_with: None,
            partners: Vec::new(),
            restarts: RestartPlan::default(),
            injury: None,
            treated_by_ms: 0,
            lost_ball: None,
            pending_save: None,
            claim_intent: None,
            staged_challenge: None,
            aerial_award: false,
            pending_claim: None,
            strike_speed: 0.0,
            max_speed_memo: MaxSpeedMemo::new(),
            velocity_fatigue_memo: (0, 0, 0.0),
            fatigue_load: None,
            skill_reads: None,
            #[cfg(feature = "match-logs")]
            motion_trace: Default::default(),
        }
    }

    /// Build the per-match end-of-game stats snapshot for this player.
    /// Owns the field-by-field mapping so the engine end-of-match path
    /// and the substitution snapshot path don't drift. `minutes_played`
    /// is computed by the caller from `entry_match_time_ms` and the
    /// exit / now match time — see `engine.rs` and `substitutions.rs`.
    pub fn to_match_end_stats(&self, minutes_played: u16) -> PlayerMatchEndStats {
        PlayerMatchEndStats {
            shots_on_target: self.memory.shots_on_target as u16,
            shots_total: self.memory.shots_taken as u16,
            passes_attempted: self.statistics.passes_attempted,
            passes_completed: self.statistics.passes_completed,
            tackles: self.statistics.tackles,
            interceptions: self.statistics.interceptions,
            saves: self.statistics.saves,
            shots_faced: self.statistics.shots_faced,
            goals: self.statistics.goals_count(),
            assists: self.statistics.assists_count(),
            match_rating: 0.0,
            raw_match_rating: 0.0,
            xg: self.memory.xg_total,
            position_group: self.tactical_position.current_position.position_group(),
            fouls: self.fouls_committed as u16,
            yellow_cards: self.statistics.yellow_cards_count(),
            red_cards: self.statistics.red_cards_count(),
            minutes_played,
            key_passes: self.statistics.key_passes,
            progressive_passes: self.statistics.progressive_passes,
            progressive_carries: self.statistics.progressive_carries,
            successful_dribbles: self.statistics.successful_dribbles,
            attempted_dribbles: self.statistics.attempted_dribbles,
            successful_pressures: self.statistics.successful_pressures,
            pressures: self.statistics.pressures,
            blocks: self.statistics.blocks,
            clearances: self.statistics.clearances,
            passes_into_box: self.statistics.passes_into_box,
            crosses_attempted: self.statistics.crosses_attempted,
            crosses_completed: self.statistics.crosses_completed,
            aerial_duels: Some(self.statistics.aerial_duels),
            xg_chain: self.statistics.xg_chain,
            xg_buildup: self.statistics.xg_buildup,
            miscontrols: self.statistics.miscontrols,
            heavy_touches: self.statistics.heavy_touches,
            carry_distance: self.statistics.carry_distance,
            errors_leading_to_shot: self.statistics.errors_leading_to_shot,
            errors_leading_to_goal: self.statistics.errors_leading_to_goal,
            xg_prevented: self.statistics.xg_prevented,
            xg_faced: self.statistics.xg_faced,
            offsides: self.statistics.offsides,
            own_goals: self.statistics.own_goals_count(),
            zone_stats: self.statistics.zone_stats,
        }
    }

    /// Compute minutes spent on the pitch for this player given the
    /// current absolute match time (ms). Capped at 120 minutes so an
    /// extra-time match doesn't produce silly minute totals.
    pub fn minutes_played_at(&self, now_match_time_ms: u64) -> u16 {
        let elapsed = now_match_time_ms.saturating_sub(self.entry_match_time_ms);
        ((elapsed / 60_000) as u16).min(120)
    }

    /// Something has hurt him. He goes down, and how long for and what he
    /// can do afterwards is the severity's; a second injury in the same
    /// match only ever makes it worse.
    pub fn on_injury(&mut self, severity: InjuryGrade, now_ms: u64) {
        let worst = self.injury.map_or(severity, |had| had.max(severity));
        self.injury = Some(worst);
        self.treated_by_ms = now_ms + InjuryRisk::treatment_ms(severity);
        self.velocity = Vector3::zeros();
        self.transition_to(PlayerState::Injured, TransitionSource::EventHandler);
    }

    /// Whether he has started alongside `team_mate` in the club's recent
    /// record, or there is no record to say otherwise.
    pub fn has_started_with(&self, team_mate: u32) -> bool {
        self.started_with
            .as_ref()
            .is_none_or(|ids| ids.contains(&team_mate))
    }

    /// Read how closely he follows the plan, in a side whose familiarity
    /// with its formation is `side_familiarity`.
    pub fn read_adherence(&mut self, side_familiarity: f32) {
        self.adherence = Adherence::of(self, side_familiarity);
    }

    /// The ball has just been taken off him. What he does about it is
    /// his next decision.
    pub fn on_dispossessed(&mut self, tick: u64) {
        self.lost_ball = Some(LostBall {
            at: tick,
            himself: true,
        });
    }

    /// The ball has just been taken off a team-mate near him: whether he
    /// joins the press on it is his next decision.
    pub fn on_side_dispossessed(&mut self, tick: u64) {
        self.lost_ball.get_or_insert(LostBall {
            at: tick,
            himself: false,
        });
    }

    /// Acts on a lost ball still waiting for his reaction; true when he
    /// has gone after it.
    pub fn react_to_dispossession(
        &mut self,
        context: &MatchContext,
        tick_context: &GameTickContext,
    ) -> bool {
        let Some(lost) = self.lost_ball else {
            return false;
        };
        match CounterPress::call(self, lost, context, tick_context) {
            CounterPressCall::Wait => false,
            CounterPressCall::LetGo => {
                self.lost_ball = None;
                false
            }
            CounterPressCall::Press(state) => {
                self.lost_ball = None;
                self.redirect_to_fresh(state, TransitionSource::EventHandler);
                true
            }
        }
    }

    /// Back on his feet: a knock or a hurt once treatment is over. A
    /// serious injury does not get up — he is replaced or carried off.
    pub fn is_treated(&self, now_ms: u64) -> bool {
        self.injury != Some(InjuryGrade::Serious) && now_ms >= self.treated_by_ms
    }

    /// His match is over and he has to come off.
    pub fn needs_replacing(&self) -> bool {
        self.injury == Some(InjuryGrade::Serious)
    }

    pub fn is_hurt(&self) -> bool {
        self.injury == Some(InjuryGrade::Hurt)
    }

    /// His injury as a small number for a memo key: 0 fit, then by grade.
    /// An injury changes every skill read off him, so anything cached
    /// across ticks has to know about it.
    pub fn injury_rank(&self) -> u64 {
        self.injury.map_or(0, |grade| grade as u64 + 1)
    }

    /// What playing on with an injury costs him on every skill.
    pub fn injury_handicap(&self) -> f32 {
        match self.injury {
            None | Some(InjuryGrade::Knock) => 1.0,
            Some(InjuryGrade::Hurt) => 0.88,
            Some(InjuryGrade::Serious) => 0.72,
        }
    }

    /// Build the post-match physical snapshot for this player at the
    /// given absolute match time (substitution-off or full-time).
    /// Captures the starting tank, the current (drained) condition,
    /// and a high-intensity share that blends the position-group
    /// default with the player's actual high-intensity involvement
    /// (pressures, tackles, dribbles, crosses) so the persisted
    /// `Player::on_match_exertion` reflects how the player actually
    /// played, not just the position they nominally occupied. A
    /// fullback who pressed all match should bill more than one who
    /// sat in a low block.
    pub fn to_physical_snapshot(&self, now_match_time_ms: u64) -> PlayerMatchPhysicalSnapshot {
        let elapsed_ms = now_match_time_ms.saturating_sub(self.entry_match_time_ms);
        // Fractional minutes — `minutes_played_at` rounds down to a
        // u16 which loses information for cameo subs. The post-match
        // formula reads `duration = minutes / 90` so the fractional
        // resolution actually matters here.
        let minutes_played = (elapsed_ms as f32 / 60_000.0).min(120.0);
        let group = self.tactical_position.current_position.position_group();
        let position_default = PositionLoad::high_intensity_share(group);
        PlayerMatchPhysicalSnapshot {
            player_id: self.id,
            minutes_played,
            starting_condition: self.starting_condition,
            final_match_energy: self.player_attributes.condition,
            injury: self.injury,
            high_intensity_load_hint: Self::derive_high_intensity_hint(
                position_default,
                &self.statistics,
                minutes_played,
            ),
        }
    }

    /// Blend the position-group default high-intensity share with the
    /// observed action density (pressures, tackles, successful
    /// dribbles, crosses) so the post-match condition drop reflects
    /// how the player actually played. Keepers and defenders sitting
    /// deep stay near their position default; an attacking fullback
    /// who pressed every action will read materially higher.
    ///
    /// A "calibration baseline" of 0.50 actions/min maps to the
    /// position default; anything above lifts the hint linearly, up
    /// to a cap of 1.0 (the engine's mathematical ceiling). This is
    /// deliberately conservative — the position default is right for
    /// average involvement; behaviour-driven correction is a tilt,
    /// not a rewrite.
    pub(crate) fn derive_high_intensity_hint(
        position_default: f32,
        stats: &MatchPlayerStatistics,
        minutes_played: f32,
    ) -> f32 {
        if minutes_played < 1.0 {
            return position_default;
        }
        let hi_actions = stats.pressures as f32
            + stats.tackles as f32
            + stats.successful_dribbles as f32
            + stats.crosses_attempted as f32
            + stats.progressive_carries as f32;
        let per_min = hi_actions / minutes_played.max(1.0);
        // 0.50 actions/min ≈ the position default; deviation tilts the
        // hint by ±0.4 absolute at the extremes (per-min ≈ 0 → -0.4×,
        // per-min ≈ 1.5 → +0.4×). Clamped tightly so a stat-stuffer
        // can't pin the hint to 1.0 and a quiet game can't pin it to 0.
        const CAL_BASELINE: f32 = 0.50;
        const PER_MIN_GAIN: f32 = 0.40;
        let tilt = ((per_min - CAL_BASELINE) * PER_MIN_GAIN).clamp(-0.15, 0.20);
        (position_default + tilt).clamp(0.02, 1.0)
    }

    /// Consumes the tackle cooldown (ticks it down by 1). Called once per
    /// simulation tick from `update()`.
    #[inline]
    pub fn tick_tackle_cooldown(&mut self) {
        self.tackle_cooldown = self.tackle_cooldown.saturating_sub(1);
    }

    /// Can this player currently attempt a sliding tackle? False while the
    /// post-attempt cooldown is still counting down — regardless of which
    /// state routed them into Tackling.
    #[inline]
    pub fn can_attempt_tackle(&self) -> bool {
        self.tackle_cooldown == 0
    }

    /// Advance [`Self::contact_ticks`] and [`Self::stretch_ticks`].
    /// Called once per AI tick from `update()`, before the state machine
    /// runs, so a state asking `TackleDecision::is_eligible` this
    /// tick sees a clock that already includes it.
    ///
    /// "In contact" is deliberately the same question the `Tackling`
    /// states ask — an opposing carrier within
    /// [`TackleEngagement::CONTACT`] — and nothing about which state the
    /// player is in. A defender who is stood on the carrier's toes while
    /// nominally `Marking` is in contact in every sense that matters, and
    /// keying the clock to a state would reset it on every hand-off
    /// between the states that share one duel.
    ///
    /// # Why there are two of them
    ///
    /// `CONTACT` is the reach of a BLOCK tackle — front-on, a metre and a
    /// quarter, the challenge the engine has always modelled. A defender
    /// who has been gone past does not make that challenge and cannot:
    /// he stretches, pokes or slides, and a stretch reaches further than
    /// a block. [`RecoveryChallenge`] owns that action and needs its own
    /// dwell, because a defender travelling at the carrier's shoulder
    /// two metres off him accrues no contact at all — which is exactly
    /// the population the closing census measures running PARALLEL and
    /// never rolling anything.
    ///
    /// The two bands are disjoint in use: inside `CONTACT` only the block
    /// tackle fires, between `CONTACT` and [`RecoveryChallenge::REACH`]
    /// only the recovery one. Two clocks rather than one widened clock,
    /// because widening the existing one would move the block tackle's
    /// first decision out to two and a half metres, where the state's own
    /// distance guard discards it — the precise defect `contact_ticks`
    /// was introduced to fix.
    fn tick_contact_clock(&mut self, tick_context: &GameTickContext) {
        let gap = tick_context
            .ball
            .current_owner
            // A keeper with it in his gloves cannot be challenged at all
            // (Law 12), so standing next to him is not contact.
            .filter(|_| !tick_context.ball.held_in_hands)
            .and_then(|id| tick_context.positions.players.get(id))
            .filter(|holder| Some(holder.side) != self.side)
            .map(|holder| (holder.position - self.position).magnitude());
        self.contact_ticks = if gap.is_some_and(|g| g <= TackleEngagement::CONTACT) {
            self.contact_ticks.saturating_add(1)
        } else {
            0
        };
        self.stretch_ticks = if gap.is_some_and(|g| g <= RecoveryChallenge::REACH) {
            self.stretch_ticks.saturating_add(1)
        } else {
            0
        };
    }

    /// Start the post-tackle cooldown. Called right after any attempt
    /// resolves (success, miss, or foul).
    #[inline]
    pub fn start_tackle_cooldown(&mut self) {
        // ⚠ 3000 → 250, AND 3000 WAS NEVER THE 30 SECONDS IT CLAIMED.
        //
        // The comment this replaces reasoned entirely in seconds — "30s
        // halves the team-wide ceiling", "out of the next play for half a
        // minute" — and did its arithmetic in raw simulation ticks. But
        // `tick_tackle_cooldown` runs only on FULL AI ticks (`update`,
        // `lod_skip_update`), never on the movement-only light ones, and
        // an AI tick is 20 ms. 3000 of them is **sixty seconds of match
        // clock**: longer than any attacking phase, so one challenge
        // anywhere near our box removed that defender from the rest of
        // it. And because `can_attempt_tackle` gates ENTRY into every
        // `Tackling` state, it removed him from CONTAINING too — he could
        // not even stand the man up.
        //
        // It was also load-bearing for the wrong reason. The old figure
        // was fitted as the team-wide RATE LIMIT on attempts, at a time
        // when `TackleDecision` was, in its own words, decorative: a
        // per-tick roll that made a challenge a certainty inside a
        // second, so the cooldown was the only thing bounding volume.
        // That is no longer true — the commitment model is now a real
        // once-per-second-of-contact decision, priced by temperament,
        // cover, danger and the moment — so the rate limiter belongs
        // there, where it is continuous and skill-shaped, and this
        // constant can go back to being what its name says: the physical
        // recovery from a committed challenge.
        //
        // 250 ticks = 5 s. Get up, turn, re-engage.
        self.tackle_cooldown = 250;
    }

    /// Start the post-smother cooldown for a GOALKEEPER.
    ///
    /// Same field, deliberately different number. A defender's thirty
    /// seconds is a rate limit on the whole team's challenge COUNT — ten
    /// outfielders sharing one ball. A keeper's is not: there is one of him,
    /// he only ever gets to a 1-v-1 a couple of times a match, and the only
    /// thing that needs suppressing is the repeat — he goes down at a
    /// striker's feet, is beaten, is back on his feet 0.44 s later with the
    /// same striker still on the same ball, and commits again.
    ///
    /// 500 ticks = 10 s (an AI tick is 20 ms — the comment used to read
    /// "5 s", from the same tick-vs-millisecond slip corrected in
    /// [`Self::start_tackle_cooldown`]). Left where it is: the number was
    /// fitted by measuring repeat smothers, not derived from the unit, so
    /// it is the duration that was calibrated whatever it is called.
    /// Long enough that the attack he was beaten in has
    /// resolved, short enough that the next one still finds a keeper who
    /// will come. See `KeeperSmother`.
    #[inline]
    pub fn start_keeper_cooldown(&mut self) {
        self.tackle_cooldown = 500;
    }

    pub fn rebuild_waypoint_cache(&mut self) {
        self.cached_waypoints = self
            .tactical_position
            .tactical_positions
            .iter()
            .filter(|tp| tp.position == self.tactical_position.current_position)
            .flat_map(|tp| &tp.waypoints)
            .map(|(x, y)| Vector3::new(*x, *y, 0.0))
            .collect();
    }

    /// Full AI tick for this player. `field_index` is the player's slot
    /// in `field.players` — it lets the waypoint refresh read the
    /// position store by index instead of an id hash probe (the store's
    /// order is `field.players` then substitutes, so the slot maps 1:1;
    /// the accessor verifies the id and falls back to the probe).
    pub fn update(
        &mut self,
        field_index: usize,
        context: &MatchContext,
        tick_context: &GameTickContext,
        events: &mut EventCollection,
    ) {
        self.refresh_skill_reads(sc::minute_from_ms(context.total_match_time));
        self.tick_tackle_cooldown();
        // Before the state machine, so a `Tackling` state asking
        // `TackleDecision::is_eligible` this tick sees a clock that
        // already counts it — which is what makes the roll happen on the
        // tick he arrives.
        self.tick_contact_clock(tick_context);

        PlayerMatchState::process(self, context, tick_context, events);

        RestartShape::hold_opponent(self, context, tick_context);

        // The route index steers nobody while routes are disarmed; only
        // the census reads it then.
        if TacticalRoutes::armed() || cfg!(feature = "match-logs") {
            self.update_waypoint_index_at(field_index, tick_context);
        }

        // Move first, THEN clamp. Clamping before the move meant the
        // boundary check could never actually stop anyone leaving the
        // pitch — it corrected the position a tick late, and its
        // velocity-zeroing test read a stale position, so a player
        // steering outward was never stopped. He ended each tick a
        // fraction off-field (dumps caught x = -0.2) and was dragged
        // back the next, which is a velocity reversal per tick for as
        // long as his state kept pointing outward.
        self.move_to();
        self.check_boundary_collision(context, tick_context.ball.restart_taker);
        #[cfg(feature = "match-logs")]
        self.trace_motion(
            context,
            tick_context.positions.ball.position,
            tick_context.positions.ball.velocity,
        );
    }

    /// Reduced-cadence (LOD) update for a far-from-ball player in a
    /// passive movement state (see `play_players`): the per-state
    /// `velocity()`/`process()` pair — the expensive AI — is skipped
    /// this full tick, while everything calibration-coupled still runs
    /// at full rate:
    ///
    ///   * fatigue, at the intensity the state declared on its last
    ///     processed tick (the fatigue model is 75% velocity-driven and
    ///     velocity is unchanged on a skipped tick, so the drain matches
    ///     what a processed tick would have produced);
    ///   * `in_state_time` (state timeouts stay real-time — a skipped
    ///     tick counts exactly like a processed no-transition tick);
    ///   * the tackle cooldown and the periodic memory decay;
    ///   * motion integration (previous velocity carries, boundary
    ///     clamp applies — identical to a light tick).
    ///
    /// The player re-decides on the next full tick, ~20 ms later.
    /// `ball_pos` / `ball_vel` feed the `match-logs` motion trace only.
    #[cfg_attr(not(feature = "match-logs"), allow(unused_variables))]
    pub fn lod_skip_update(
        &mut self,
        context: &MatchContext,
        ball_pos: Vector3<f32>,
        ball_vel: Vector3<f32>,
        restart_taker: Option<u32>,
    ) {
        self.refresh_skill_reads(sc::minute_from_ms(context.total_match_time));
        self.tick_tackle_cooldown();
        // An LOD-skipped player is by definition far from the ball, so he
        // is not in contact with anybody — and leaving a stale count
        // standing would hand him a free decision the moment he is
        // processed again.
        self.contact_ticks = 0;
        self.stretch_ticks = 0;

        let half_ms = MATCH_HALF_TIME_MS as f32;
        let full_ms = half_ms * 2.0;
        let match_progress = (context.total_match_time as f32 / full_ms).clamp(0.0, 1.0);
        let intensity = self.last_activity_intensity;
        let group = self.tactical_position.current_position.position_group();
        let condition_ctx = ConditionContext {
            in_state_time: self.in_state_time,
            player: self,
            conditions: &context.conditions,
            match_progress,
            side_on_ball: false,
            ball_dead: false,
        };
        match group {
            PlayerFieldPositionGroup::Defender => {
                DefenderCondition::new(intensity).process(condition_ctx)
            }
            PlayerFieldPositionGroup::Midfielder => {
                MidfielderCondition::new(intensity).process(condition_ctx)
            }
            PlayerFieldPositionGroup::Forward => {
                ForwardCondition::new(intensity).process(condition_ctx)
            }
            // Goalkeepers never take the LOD path (`play_players` only
            // gates outfield passive states), but keep the dispatch
            // total so a future gate change can't silently skip GK
            // fatigue.
            PlayerFieldPositionGroup::Goalkeeper => {
                GoalkeeperCondition::new(intensity).process(condition_ctx)
            }
        }

        self.in_state_time += 1;
        // Move first, THEN clamp. Clamping before the move meant the
        // boundary check could never actually stop anyone leaving the
        // pitch — it corrected the position a tick late, and its
        // velocity-zeroing test read a stale position, so a player
        // steering outward was never stopped. He ended each tick a
        // fraction off-field (dumps caught x = -0.2) and was dragged
        // back the next, which is a velocity reversal per tick for as
        // long as his state kept pointing outward.
        self.move_to();
        self.check_boundary_collision(context, restart_taker);
        #[cfg(feature = "match-logs")]
        self.trace_motion(context, ball_pos, ball_vel);
    }

    /// Keep the player on the pitch — **unless he is the man fetching a
    /// ball that has gone off it.**
    ///
    /// `restart_taker` is `Ball::awaiting_restart`'s taker, passed down
    /// from each of the three call sites. For everybody else the bound is
    /// the pitch plus a unit, as it has always been. For him it is the
    /// run-off ([`RunOff`]), held [`RunOff::PLAYER_INSET`] short of the
    /// advertising hoardings so he is not drawn standing inside them.
    ///
    /// ⚠ **This clamp is why the ball could never leave the pitch.** A
    /// ball that runs out stops up to 4.6 m behind the byline;
    /// `AwaitedRestart::REACH` is 12 u = 1.5 m; a keeper pinned 12.5 cm
    /// past his own goal line can never get within that, so *every* goal
    /// kick would fall through to the backstop teleport — strictly worse
    /// than the artefact being fixed. The two halves land together or not
    /// at all.
    ///
    /// [`RunOff`]: crate::r#match::engine::ball::ball::RunOff
    /// [`RunOff::PLAYER_INSET`]: crate::r#match::engine::ball::ball::RunOff::PLAYER_INSET
    #[inline]
    pub fn check_boundary_collision(&mut self, context: &MatchContext, restart_taker: Option<u32>) {
        // Only a player at an edge can be clamped or lose velocity.
        // A restart taker's run-off area also contains the open pitch.
        #[cfg(not(feature = "match-logs"))]
        if self.position.x > 0.0
            && self.position.y > 0.0
            && self.position.x < context.field_size.width as f32 + 1.0
            && self.position.y < context.field_size.height as f32 + 1.0
        {
            return;
        }
        let (min_x, max_x, min_y, max_y) = if restart_taker == Some(self.id) {
            RunOff::player_bounds(
                context.field_size.width as f32,
                context.field_size.height as f32,
            )
        } else {
            (
                0.0,
                context.field_size.width as f32 + 1.0,
                0.0,
                context.field_size.height as f32 + 1.0,
            )
        };

        // Clamp position to field boundaries
        #[cfg(feature = "match-logs")]
        let before = self.position;
        self.position.x = self.position.x.clamp(min_x, max_x);
        self.position.y = self.position.y.clamp(min_y, max_y);
        // The control row. A clamp can only undo the step that took him
        // out, so it is bounded by a tick's travel (~0.6 u) and should
        // never appear in the census at all. If it does, somebody has put
        // a player outside the pitch by assignment — the sentinel a
        // sent-off player is stashed at, most likely, dragged back onto
        // the corner flag.
        #[cfg(feature = "match-logs")]
        PlayerTeleportCensus::note(PSITE_BOUNDARY, before, self.position);

        // Only stop velocity if player is trying to move OUT of bounds
        // Allow velocity that moves them back into the field
        if self.position.x <= min_x && self.velocity.x < 0.0 {
            // At left boundary, trying to move further left
            self.velocity.x = 0.0;
        } else if self.position.x >= max_x && self.velocity.x > 0.0 {
            // At right boundary, trying to move further right
            self.velocity.x = 0.0;
        }

        if self.position.y <= min_y && self.velocity.y < 0.0 {
            // At bottom boundary, trying to move further down
            self.velocity.y = 0.0;
        } else if self.position.y >= max_y && self.velocity.y > 0.0 {
            // At top boundary, trying to move further up
            self.velocity.y = 0.0;
        }
    }

    /// A TRUE state-machine transition: set the new state AND reset
    /// `in_state_time` to 0 so the destination's timers count from entry.
    ///
    /// Use this for the normal handler hand-off (`change_state`) and the
    /// set-piece teleport. The out-of-band overrides use
    /// [`redirect_to_fresh`](Self::redirect_to_fresh).
    ///
    /// `source` records WHY the transition happened for the
    /// transition-graph audit (see [`TransitionSource`]); in production
    /// (`match-logs` off) the recording compiles out.
    ///
    /// Pending cross-state handoffs are deliberately NOT cleared here:
    /// `pending_shot_reason` is written by the transition INTO `Shooting`
    /// and consumed there, so a blanket wipe would drop the shot-reason tag.
    #[inline]
    pub fn transition_to(&mut self, state: PlayerState, source: TransitionSource) {
        // Record BEFORE zeroing: `set_state_internal` reads the running
        // `in_state_time` as the dwell of the state being left, which is
        // the only signal that separates a normal transition from an
        // every-tick oscillation (see `motion_diag`).
        self.set_state_internal(state, source);
        self.in_state_time = 0;
    }

    /// Out-of-band override that RESETS `in_state_time`, so the
    /// destination's timers count from the moment the player was yanked
    /// into it.
    ///
    /// Fixes a genuine incoherence in the redirect path: the dispatcher
    /// ran the override tick with `override_state_time = 0` while the
    /// player's persisted counter kept climbing, so the destination saw 0
    /// on the entry tick and a stale (often huge) value on the very next
    /// one. A goalkeeper redirected into `TakeBall` after 300 ticks of
    /// `Standing` therefore hit `in_state_time > 200` on its SECOND tick
    /// and abandoned the chase immediately; the same stale timer made
    /// every defender leave `Standing` for `HoldingLine`, and every
    /// midfielder for `Running`, on the first tick after a goal reset.
    #[inline]
    pub fn redirect_to_fresh(&mut self, state: PlayerState, source: TransitionSource) {
        self.set_state_internal(state, source);
        self.in_state_time = 0;
    }

    /// The one place `self.state` is written. Both `transition_to` and
    /// `redirect_to_fresh` route through here, so the transition-graph audit sees
    /// every state change and the "no raw `.state =`" invariant has a
    /// single sanctioned site.
    #[inline]
    fn set_state_internal(&mut self, state: PlayerState, source: TransitionSource) {
        let _from = self.state;
        self.state = state;

        #[cfg(feature = "match-logs")]
        {
            TransitionGraph::record(_from, state, source);
            // Dwell = how long the player actually stayed. The graph
            // dedups edges, so only this number tells a real hand-off
            // apart from a per-tick oscillation.
            motion_diag::MotionDiagnostics::record_transition(
                self.id,
                _from,
                state,
                self.in_state_time,
                source,
                self.previous_state,
                &mut self.motion_trace.chain,
            );
            self.motion_trace.total_state_changes += 1;
        }
        #[cfg(not(feature = "match-logs"))]
        let _ = source;

        // A self-transition is not a move through the state sequence, so
        // it must not shift the history the commitment guard reads.
        if _from.compact_id() != state.compact_id() {
            self.previous_state = Some(_from);
        }
    }

    pub fn set_default_state(&mut self, source: TransitionSource) {
        self.reset_keeper_motion();
        let default = Self::default_state(self.tactical_position.current_position);
        // A restart rebuilds the formation: kickoff, goal reset, half or
        // extra-time restart, a substitute walking on. The player is
        // ENTERING their default state, so its timers must count from now
        // — the per-role `Standing` states all have timeouts (defenders
        // leave for `HoldingLine` after 100 ticks, midfielders for
        // `Running` after 8), and a carried-over timer fired every one of
        // them on the first tick after the whistle.
        self.redirect_to_fresh(default, source);
        self.rebuild_waypoint_cache();
    }

    /// He plays `position` for the rest of the match: its role, its route
    /// and the state the role starts from. A set-piece station belonged to
    /// the role he has left.
    pub fn take_position(&mut self, position: PlayerPositionType) {
        self.tactical_position.current_position = position;
        self.tactical_position.regenerate_waypoints(self.side);
        self.set_piece_station = None;
        self.set_default_state(TransitionSource::Substitution);
    }

    fn default_state(position: PlayerPositionType) -> PlayerState {
        match position.position_group() {
            PlayerFieldPositionGroup::Goalkeeper => {
                PlayerState::Goalkeeper(GoalkeeperState::Standing)
            }
            PlayerFieldPositionGroup::Defender => PlayerState::Defender(DefenderState::Standing),
            PlayerFieldPositionGroup::Midfielder => {
                PlayerState::Midfielder(MidfielderState::Standing)
            }
            PlayerFieldPositionGroup::Forward => PlayerState::Forward(ForwardState::Standing),
        }
    }

    /// Loose-ball signal from the ball layer (`BallEvent::TakeMe`):
    /// abandon whatever you're doing and go claim it.
    ///
    /// Ignored while the player is committed to an un-abortable action —
    /// the same guard `should_force_takeball` applies. Without it this
    /// path reproduced the exact bug the override guard fixes, one tick
    /// later and through a different door (the observed graph carried
    /// `Forward: Shooting -> Take Ball` tagged `event_handler`).
    pub fn run_for_ball(&mut self) {
        if self.state.is_committed_action() {
            return;
        }
        // Already chasing — leave the state alone. `redirect_to_fresh`
        // below zeroes `in_state_time`, so re-firing this on a player who
        // is ALREADY in TakeBall restarted their chase clock every tick
        // the signal repeated, and every give-up timeout inside TakeBall
        // (the goalkeeper's 120 / 200-tick abort, the outfield yields)
        // became unreachable: the player chased a ball they were never
        // going to reach until something else moved them.
        // `should_force_takeball` in `strategies::processor` has carried
        // this same guard from the start — the event path never got it.
        if matches!(
            self.state,
            PlayerState::Goalkeeper(GoalkeeperState::TakeBall)
                | PlayerState::Defender(DefenderState::TakeBall)
                | PlayerState::Midfielder(MidfielderState::TakeBall)
                | PlayerState::Forward(ForwardState::TakeBall)
        ) {
            return;
        }
        let target = match self.tactical_position.current_position.position_group() {
            PlayerFieldPositionGroup::Goalkeeper => {
                PlayerState::Goalkeeper(GoalkeeperState::TakeBall)
            }
            PlayerFieldPositionGroup::Defender => PlayerState::Defender(DefenderState::TakeBall),
            PlayerFieldPositionGroup::Midfielder => {
                PlayerState::Midfielder(MidfielderState::TakeBall)
            }
            PlayerFieldPositionGroup::Forward => PlayerState::Forward(ForwardState::TakeBall),
        };
        // Entering TakeBall — the chase starts now, so its give-up timers
        // must start now too (the goalkeeper variant bails at 120 / 200
        // ticks and a carried-over timer tripped both on entry).
        self.redirect_to_fresh(target, TransitionSource::EventHandler);
    }

    /// Take off, aiming to peak `apex_metres` above the turf.
    ///
    /// Asked for in apex rather than in launch speed for the same reason the
    /// ball's kicks are (see [`Ball::launch_speed_for_apex`]): apex is the
    /// property a human being can be measured against — a good standing jump
    /// lifts a keeper's hips about three quarters of a metre — where a launch
    /// speed in metres per tick means nothing to anybody.
    ///
    /// Ignored in mid-air. Nobody jumps twice off the same ground, and a
    /// state re-entered while the player is still up would otherwise hold him
    /// there indefinitely.
    ///
    /// …with one exception: a keeper on a split-step ([`Self::hop`]) may
    /// leave it for a dive. The split-step exists to be pushed off from —
    /// he lands and goes in one movement — and the hop is over inside the
    /// reaction time the dive has to wait out anyway, so refusing the dive
    /// here would silently delete the leap from every save that follows a
    /// hop: `Diving` fires its take-off once, on entry, and never again.
    #[inline]
    pub fn leap(&mut self, apex_metres: f32) {
        if apex_metres > 0.0 && (self.height <= 0.0 || self.hop_apex > 0.0) {
            self.vertical_speed = Ball::launch_speed_for_apex(apex_metres);
            self.hop_apex = 0.0;
        }
    }

    /// The split-step: a hop of `apex_metres` off both feet, from the
    /// ground only.
    ///
    /// Distinct from [`Self::leap`] in what it MEANS rather than in what it
    /// does to the height — a man on a split-step has not committed to
    /// anything, which is why a dive may still push off from it and why the
    /// physics reads him as on his feet (see [`Self::is_launched`]). Never
    /// from mid-air, and never on top of a leap: a keeper already up there
    /// is doing something else.
    #[inline]
    pub fn hop(&mut self, apex_metres: f32) {
        if apex_metres > 0.0 && self.height <= 0.0 && self.vertical_speed == 0.0 {
            self.vertical_speed = Ball::launch_speed_for_apex(apex_metres);
            self.hop_apex = apex_metres;
        }
    }

    /// True while both feet are off the ground.
    #[inline]
    pub fn is_airborne(&self) -> bool {
        self.height > 0.0
    }

    /// **Is he playing the ball IN THE AIR on this tick?**
    ///
    /// What lifts a strike's reach off the boot and onto his jumping
    /// ceiling — see
    /// [`PlayerReach::can_strike`](crate::r#match::engine::ball::ball::PlayerReach)
    /// and [`PlayerState::strikes_in_the_air`].
    ///
    /// # Why it is not simply `self.state`
    ///
    /// The tick order is: every player is processed (and his transition
    /// applied), THEN the events they emitted are dispatched — see
    /// `tick/driver.rs`. Every heading state emits its strike and leaves
    /// in the SAME `StateChangeResult`
    /// (`with_forward_state_and_event(Running, Shoot(Header))`), so by the
    /// time the header reaches `PlayerEventDispatcher` the man is already
    /// in `Running`. Asking `self.state` alone therefore refuses every
    /// header in the match: measured over 400 matches, open-play header
    /// shots went **635 → 0** the first time this was written that way.
    ///
    /// So three readings of one question:
    ///
    ///  * the state he is IN — a keeper's punch, an `AttackingCorner`;
    ///  * the state he came out of ON THIS TICK — the heading states,
    ///    bounded by `in_state_time` so a Running player does not carry an
    ///    aerial licence around for the rest of the half. The bound is
    ///    `<= 1` and not `== 0` because two different passes increment the
    ///    counter (`PlayerMatchState::process` and `MatchPlayer::update`)
    ///    and their order relative to the dispatch is not this rule's to
    ///    depend on;
    ///  * both feet off the ground — whatever he is nominally doing, a man
    ///    in the air is playing it in the air.
    #[inline]
    pub fn is_striking_in_the_air(&self) -> bool {
        self.state.strikes_in_the_air()
            || (self.in_state_time <= 1
                && self
                    .previous_state
                    .is_some_and(|state| state.strikes_in_the_air()))
            || self.is_airborne()
    }

    /// True while he is on a split-step — off the ground, but not thrown
    /// at anything. See [`Self::hop`].
    #[inline]
    pub fn is_hopping(&self) -> bool {
        self.hop_apex > 0.0
    }

    /// Off the ground AND committed — a dive or a leap, as opposed to the
    /// hop. The predicate the physics wants when it asks "had he thrown
    /// himself at it?": a keeper hit by the ball on his split-step was
    /// standing there, whatever his height says.
    #[inline]
    pub fn is_launched(&self) -> bool {
        self.is_airborne() && !self.is_hopping()
    }

    /// Where this player should be RECORDED: his pitch coordinate carrying
    /// his real height in the vertical slot the replay format expects.
    ///
    /// The two live apart inside the engine — see [`MatchPlayer::height`] —
    /// and are only brought back together here, on the way out to a file
    /// nothing makes decisions from.
    #[inline]
    pub fn recorded_position(&self) -> Vector3<f32> {
        Vector3::new(self.position.x, self.position.y, self.height)
    }

    /// One tick of free flight: the height and the rise a body at `height`
    /// climbing at `rise` has after `GRAVITY_PER_TICK` has had its turn. Both
    /// in metres and metres per tick — the vertical axis is metric where the
    /// horizontal one is grid units.
    ///
    /// A free function of the pair rather than a method so the trajectory can
    /// be checked against a stopwatch without standing up a whole match. The
    /// axis it integrates spent the engine's life being silently discarded by
    /// [`MatchPlayer::move_to`] (see [`MatchPlayer::vertical_speed`]), and
    /// nothing downstream complains when a height quietly disappears — so it
    /// gets a test rather than a comment.
    ///
    /// The turf is a floor, not a surface to fall through: a body already on
    /// it stays on it at rest instead of accumulating fall speed for the
    /// whole ninety minutes.
    #[inline]
    pub fn fall(height: f32, rise: f32) -> (f32, f32) {
        if !rise.is_finite() {
            return (height.max(0.0), 0.0);
        }
        let rise = rise - GRAVITY_PER_TICK;
        let height = height + rise;
        if !height.is_finite() || height <= 0.0 {
            (0.0, 0.0)
        } else {
            (height, rise)
        }
    }

    #[inline]
    pub fn move_to(&mut self) {
        if let Some(mut motion) = self.keeper_motion {
            motion.integrate(self);
            self.keeper_motion = Some(motion);
        }
        #[cfg(debug_assertions)]
        let old_position = self.position;

        // **The motion census.** See `dead_ball_diag::MOTION_TICKS`: this is
        // the one point every player's position is integrated at, so it is
        // the one place a distance-covered figure cannot miss a path.
        //
        // ⚠ Behind `match-logs` like every other diagnostic here, and it has
        // to be: this is the hottest loop in the engine — twenty-two players
        // a hundred times a second — and three atomics a tick is not a
        // measurement anybody should pay for in a shipped season.
        #[cfg(feature = "match-logs")]
        {
            let athletic = self.max_speed_with_condition_cached();
            let ceiling = athletic
                * MovementEffort::speed_fraction(
                    self.last_activity_intensity,
                    self.player_attributes.condition_percentage(),
                );
            MotionCensus::note(
                self.velocity.norm(),
                ceiling,
                athletic,
                self.last_activity_intensity,
                self.tactical_position.current_position.position_group()
                    == PlayerFieldPositionGroup::Goalkeeper,
                BackLine::of(self.tactical_position.current_position),
            );
        }

        // Apply velocity only if finite. `is_finite` rules out both NaN
        // and ±Infinity — either poisons the position, and a corrupt
        // position is excluded from the viewer recording so the player
        // literally disappears mid-match.
        if self.velocity.x.is_finite() {
            self.position.x += self.velocity.x;
        }

        if self.velocity.y.is_finite() {
            self.position.y += self.velocity.y;
        }

        // The vertical axis, integrated on its own terms. Only a leap ever
        // makes `vertical_speed` non-zero, so for twenty-one players out of
        // twenty-two on almost every tick this is one comparison and out.
        if self.vertical_speed != 0.0 || self.height != 0.0 {
            let (height, rise) = Self::fall(self.height, self.vertical_speed);
            self.height = height;
            self.vertical_speed = rise;
            // Landed: whatever hop he was on is over. The leap clears it
            // itself on take-off, so this is only ever the split-step
            // coming down on its own.
            if height <= 0.0 && rise == 0.0 {
                self.hop_apex = 0.0;
            }
        }

        // Last-resort salvage: if position is already corrupt from an
        // earlier tick (before the velocity guard was in place, or from
        // external code paths), reset to the player's tactical start
        // position. The player briefly teleports rather than vanishing.
        if let Some(mut motion) = self.keeper_motion {
            motion.finish_step(self);
            self.keeper_motion = Some(motion);
        }
        if !self.position.x.is_finite() || !self.position.y.is_finite() {
            // Counted, and it must read ZERO. A salvage is a teleport of
            // arbitrary size, but it only ever fires on a position that is
            // already NaN — so a non-zero row here is not a relocation
            // problem, it is the alarm that some velocity path is
            // producing non-finite numbers.
            #[cfg(feature = "match-logs")]
            {
                use crate::r#match::engine::ball::ball::teleport as tc;
                tc::PlayerTeleportCensus::note_firing(tc::PSITE_NAN_SALVAGE);
            }
            self.position = self.start_position;
            self.velocity = Vector3::zeros();
        }

        #[cfg(debug_assertions)]
        {
            // Check for abnormally large position changes
            let position_delta = self.position - old_position;
            let position_change = position_delta.norm();

            const MAX_REASONABLE_POSITION_CHANGE: f32 = 20.0;

            if position_change > MAX_REASONABLE_POSITION_CHANGE {
                debug!(
                    "Player {:?} position jumped abnormally! {} from: ({:.2}, {:.2}) to: ({:.2}, {:.2}), delta: ({:.2}, {:.2}), distance: {:.2}, velocity: ({:.2}, {:.2})",
                    self.state,
                    self.id,
                    old_position.x,
                    old_position.y,
                    self.position.x,
                    self.position.y,
                    position_delta.x,
                    position_delta.y,
                    position_change,
                    self.velocity.x,
                    self.velocity.y
                );
            }
        }
    }

    /// Sample this tick's motion for the runtime flicker tracer. Called
    /// right after `move_to` on every tick that advances the player —
    /// full AI ticks, LOD-skipped ticks and light ticks alike — so the
    /// measured path is the path the viewer actually renders.
    ///
    /// Accumulation is entirely player-local; only the closing of a
    /// one-second window touches the shared store.
    #[cfg(feature = "match-logs")]
    pub fn trace_motion(
        &mut self,
        context: &MatchContext,
        ball_pos: Vector3<f32>,
        ball_vel: Vector3<f32>,
    ) {
        let pos = self.position;
        let vel = self.velocity;
        let state = self.state;
        let group = match self.tactical_position.current_position.position_group() {
            PlayerFieldPositionGroup::Goalkeeper => 0u8,
            PlayerFieldPositionGroup::Defender => 1,
            PlayerFieldPositionGroup::Midfielder => 2,
            PlayerFieldPositionGroup::Forward => 3,
        };
        let id = self.id;
        let t_ms = context.total_match_time;
        let t = &mut self.motion_trace;

        if !t.seeded {
            t.seeded = true;
            t.win_start = pos;
            t.prev_pos = pos;
            t.prev_velocity = vel;
            return;
        }

        let step = (pos - t.prev_pos).norm();
        t.prev_pos = pos;
        t.win_path += step;
        t.win_ticks += 1;
        t.total_path_u += step as f64;
        t.total_ticks += 1;
        if step < motion_diag::STILL_STEP_U {
            t.win_still += 1;
        }

        // Direction reversal: this tick's velocity points back against the
        // last one, with both fast enough for the direction to be a
        // decision rather than float noise. Light ticks reuse the previous
        // velocity unchanged, so they can never register a false reversal.
        let same_state = t.last_state.map(|s| s.compact_id()) == Some(state.compact_id());
        if !same_state {
            if t.last_state.is_some() {
                t.win_state_changes += 1;
            }
            t.last_state = Some(state);
        }

        let prev = t.prev_velocity;
        let speed = vel.norm();
        let prev_speed = prev.norm();
        let reversed = speed > motion_diag::REVERSAL_MIN_SPEED_U
            && prev_speed > motion_diag::REVERSAL_MIN_SPEED_U
            && vel.dot(&prev) < 0.0;
        // A reversal taken at running speed is a visible twitch; one taken
        // at a crawl is a player settling onto a target.
        let fast = speed > motion_diag::REVERSAL_FAST_SPEED_U
            && prev_speed > motion_diag::REVERSAL_FAST_SPEED_U;
        motion_diag::MotionDiagnostics::note_tick(state, reversed && same_state, fast);

        // Keep the last few ticks so a reversal can be shown in context.
        t.ring[t.ring_idx] = (pos, vel);
        t.ring_idx = (t.ring_idx + 1) % motion_diag::RING;
        if reversed && same_state && fast {
            // Unwind the ring oldest-to-newest.
            let mut samples = Vec::with_capacity(motion_diag::RING);
            for k in 0..motion_diag::RING {
                let s = t.ring[(t.ring_idx + k) % motion_diag::RING];
                if s.0 != Vector3::zeros() || s.1 != Vector3::zeros() {
                    samples.push(s);
                }
            }
            motion_diag::MotionDiagnostics::capture_reversal(
                state, t_ms, id, samples, ball_pos, ball_vel,
            );
        }
        if reversed {
            t.win_reversals += 1;
            // A reversal with no state change under it means one state's
            // own velocity fn flipped direction — a steering problem.
            // With a state change, two states disagree about where to go
            // — a decision problem. The split decides which to fix.
            if same_state {
                t.win_reversals_in_state += 1;
            }
        }
        t.prev_velocity = vel;

        if t.win_ticks >= motion_diag::WINDOW_TICKS {
            let net = (pos - t.win_start).norm();
            motion_diag::MotionDiagnostics::record_window(
                id,
                group,
                t_ms,
                state,
                t.win_path,
                net,
                t.win_reversals,
                t.win_reversals_in_state,
                t.win_state_changes,
                t.win_still,
                t.win_ticks,
            );
            t.win_start = pos;
            t.win_path = 0.0;
            t.win_ticks = 0;
            t.win_reversals = 0;
            t.win_reversals_in_state = 0;
            t.win_state_changes = 0;
            t.win_still = 0;
        }
    }

    /// Only active players on the pitch can play the ball. A player on
    /// the floor after an injury or a missed challenge has to get up.
    #[inline]
    pub fn can_play_ball(&self) -> bool {
        !self.off_pitch && !matches!(self.state, PlayerState::Injured | PlayerState::Recovering)
    }

    /// The save model has settled a shot on him. In the air or on the floor
    /// the dive carries it out — it lands him, with the ball or without it.
    /// On his feet it waits for his next decision (`KeeperRead`), which
    /// takes a held ball into his body before he does anything with it.
    pub fn on_save_outcome(&mut self, outcome: SaveOutcome) {
        let down = matches!(
            self.state,
            PlayerState::Goalkeeper(GoalkeeperState::Diving | GoalkeeperState::GettingUp)
        );
        if !down {
            self.pending_save = Some(outcome);
        }
    }

    /// The aerial contest has decided the claim he came for. The claim is
    /// over; what is left is carrying it out.
    pub fn on_claim_outcome(&mut self, outcome: ClaimOutcome) {
        self.claim_intent = None;
        self.pending_claim = Some(outcome);
    }

    /// …or decided he never gets to it: somebody else plays the ball.
    pub fn on_claim_lost(&mut self) {
        self.claim_intent = None;
    }

    /// A shot at his goal has just been struck: how fast he was going is how
    /// set he was for it.
    pub fn on_strike_seen(&mut self) {
        self.strike_speed = self.velocity.xy().norm();
    }

    /// The referee let play go on after his foul. A challenge that fouled
    /// failed as a miss does, and costs him the same recovery.
    pub fn on_foul_played_on(&mut self, challenge: Option<ChallengeKind>) {
        if let Some(kind) = challenge {
            self.on_challenge_missed(kind);
        }
    }

    /// He has taken the ball off an opponent: a tackle won, booked where on
    /// the pitch it happened.
    pub fn on_tackle_won(&mut self, zone: Option<MatchZone>) {
        self.statistics.tackles += 1;
        if let Some(zone) = zone {
            self.statistics.note_tackle_zone(zone);
        }
    }

    /// A contest has given him a high ball to head: his own read takes him
    /// up for it at his next decision.
    pub fn on_aerial_award(&mut self) {
        self.aerial_award = true;
    }

    /// A high ball a contest gives him is played by his own heading state,
    /// which the ball waits for (`Ball::tick_aerial_delivery`).
    pub fn plays_his_own_header(&self) -> bool {
        matches!(
            self.tactical_position.current_position.position_group(),
            PlayerFieldPositionGroup::Defender
                | PlayerFieldPositionGroup::Midfielder
                | PlayerFieldPositionGroup::Forward
        )
    }

    /// He is up for a header: in his own heading state, off the ground.
    pub fn is_up_for_header(&self) -> bool {
        self.is_airborne()
            && matches!(
                self.state,
                PlayerState::Defender(DefenderState::Heading)
                    | PlayerState::Midfielder(MidfielderState::Heading)
                    | PlayerState::Forward(ForwardState::Heading)
            )
    }

    /// His challenge is made: he may not go in again at once, and a miss
    /// costs him the getting back up.
    pub fn on_challenge_spent(&mut self, missed: Option<ChallengeKind>) {
        self.start_tackle_cooldown();
        if let Some(kind) = missed {
            self.on_challenge_missed(kind);
        }
    }

    /// He went in and did not get it: he loses the time it takes to get back
    /// up, and no more. A man who wins the ball never comes here.
    pub fn on_challenge_missed(&mut self, kind: ChallengeKind) {
        self.recovery_ticks =
            kind.recovery_ticks(self.skills.physical.agility, self.skills.physical.balance);
        self.transition_to(PlayerState::Recovering, TransitionSource::Handler);
    }

    /// Stand him in `state` as if he had just entered it, ask `decide`, and
    /// put him back exactly as he was. Handlers read his state for their own
    /// hysteresis, so it has to really be set for the question to mean anything.
    pub(crate) fn trying_state<R>(
        &mut self,
        state: PlayerState,
        decide: impl FnOnce(&mut MatchPlayer) -> R,
    ) -> R {
        let (state_before, previous_before, time_before) =
            (self.state, self.previous_state, self.in_state_time);
        self.previous_state = Some(state_before);
        self.state = state;
        self.in_state_time = 0;
        let decided = decide(self);
        self.state = state_before;
        self.previous_state = previous_before;
        self.in_state_time = time_before;
        decided
    }

    /// One tick spent below the low-condition line. True once a whole
    /// `interval` of them has gone by, however many states it passed through.
    pub(crate) fn spent_low_condition_interval(&mut self, interval: u64) -> bool {
        self.low_condition_ticks += 1;
        if self.low_condition_ticks >= interval {
            self.low_condition_ticks = 0;
            true
        } else {
            false
        }
    }

    /// Fold this man's whole-match churn and distance into the batch tally.
    /// Keepers stay out: the bands describe outfield running.
    #[cfg(feature = "match-logs")]
    pub fn tally_motion(&self, tally: &mut MatchTally) {
        if self.tactical_position.current_position.position_group()
            == PlayerFieldPositionGroup::Goalkeeper
        {
            return;
        }
        let trace = &self.motion_trace;
        let path_mm = (trace.total_path_u * M_PER_UNIT as f64 * 1000.0) as u64;
        let motion = &mut tally.outfield_motion;
        motion.state_changes += trace.total_state_changes;
        motion.path_mm += path_mm;
        motion.ticks += trace.total_ticks;
        let role = match self.tactical_position.current_position.position_group() {
            PlayerFieldPositionGroup::Defender => Some(&mut tally.defender_motion),
            PlayerFieldPositionGroup::Midfielder => Some(&mut tally.midfielder_motion),
            PlayerFieldPositionGroup::Forward => Some(&mut tally.forward_motion),
            PlayerFieldPositionGroup::Goalkeeper => None,
        };
        if let Some(role) = role {
            role.state_changes += trace.total_state_changes;
            role.path_mm += path_mm;
            role.ticks += trace.total_ticks;
        }
    }

    pub fn heading(&self) -> f32 {
        self.velocity.y.atan2(self.velocity.x)
    }

    pub fn has_ball(&self, ctx: &StateProcessingContext<'_>) -> bool {
        ctx.ball().owner_id() == Some(self.id)
    }

    pub fn update_waypoint_index(&mut self, tick_context: &GameTickContext) {
        if self.cached_waypoints.is_empty() {
            self.rebuild_waypoint_cache();
        }
        self.waypoint_manager.update(
            &tick_context.positions.players.position(self.id),
            &self.cached_waypoints,
        );
    }

    /// `update_waypoint_index` with the player's known `field.players`
    /// slot — same stored position, one hash probe less per tick.
    fn update_waypoint_index_at(&mut self, field_index: usize, tick_context: &GameTickContext) {
        if self.cached_waypoints.is_empty() {
            self.rebuild_waypoint_cache();
        }
        self.waypoint_manager.update(
            &tick_context
                .positions
                .players
                .position_by_index(field_index, self.id),
            &self.cached_waypoints,
        );
    }

    pub fn get_waypoints_as_vectors(&self) -> &[Vector3<f32>] {
        &self.cached_waypoints
    }

    pub fn should_follow_waypoints(&self, ctx: &StateProcessingContext) -> bool {
        let exit = self.waypoint_exit(ctx);
        #[cfg(feature = "match-logs")]
        WaypointCensus::note(ctx, exit);
        exit.follows()
    }

    /// Which of `should_follow_waypoints`' exits applies — the same
    /// decision, named, so the census can attribute it.
    fn waypoint_exit(&self, ctx: &StateProcessingContext) -> WaypointExit {
        // The route is not a movement source. Checked first so the
        // census still counts the ask and still reads the geometry the
        // route WOULD have demanded — that comparison is the whole
        // evidence for the default. See `TacticalRoutes`.
        if !TacticalRoutes::armed() {
            return WaypointExit::Disarmed;
        }

        // Ball carrier doesn't follow waypoints — they move freely
        if self.has_ball(ctx) {
            return WaypointExit::Carrier;
        }

        // Best chaser pursues the ball, not waypoints
        if !ctx.ball().is_owned() && ctx.team().is_best_player_to_chase_ball() {
            return WaypointExit::Chaser;
        }

        // If any teammate is too close (< 12u, the natural "shoulder-
        // to-shoulder" bunching distance), follow waypoints back to
        // formation. This is the anti-grouping reinforcement: the
        // moment two of our players are crammed into one yard, one
        // of them peels off to their assigned tactical position. The
        // shorter of them (by id) peels, to avoid both trying to move
        // simultaneously.
        let me_id = self.id;
        let me_pos = self.position;
        let teammate_crowding = ctx.players().teammates().all().any(|t| {
            if t.id == me_id {
                return false;
            }
            let d_sq = (t.position - me_pos).norm_squared();
            if d_sq >= 144.0 {
                return false;
            } // 12² = 144
            // Only one of the pair peels (the lower id). Keeps the
            // behaviour deterministic per-tick and avoids both
            // leaving their post simultaneously.
            t.id > me_id
        });
        if teammate_crowding {
            return WaypointExit::Crowded;
        }

        // Everyone else follows waypoints to maintain tactical shape
        // Waypoints represent position-specific movement patterns that keep
        // formation spread and prevent clustering
        WaypointExit::Default
    }
}

#[derive(Copy, Clone, PartialEq)]
pub struct MatchPlayerLite {
    pub id: u32,
    pub position: Vector3<f32>,
    pub tactical_positions: PlayerPositionType,
}

impl MatchPlayerLite {
    pub fn has_ball(&self, ctx: &StateProcessingContext<'_>) -> bool {
        ctx.ball().owner_id() == Some(self.id)
    }

    pub fn velocity(&self, ctx: &StateProcessingContext<'_>) -> Vector3<f32> {
        ctx.tick_context.positions.players.velocity(self.id)
    }

    pub fn distance(&self, ctx: &StateProcessingContext<'_>) -> f32 {
        ctx.tick_context.grid.get(self.id, ctx.player.id)
    }
}

impl From<&MatchPlayer> for MatchPlayerLite {
    fn from(player: &MatchPlayer) -> Self {
        MatchPlayerLite {
            id: player.id,
            position: player.position,
            tactical_positions: player.tactical_position.current_position,
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::club::player::builder::PlayerBuilder;
    use crate::r#match::MatchPlayer;
    use crate::r#match::defenders::states::DefenderState;
    use crate::r#match::forwarders::states::ForwardState;
    use crate::r#match::midfielders::states::MidfielderState;
    use crate::r#match::player::state::PlayerState;
    use crate::r#match::player::transition::TransitionSource;
    use crate::shared::fullname::FullName;
    use crate::{
        PersonAttributes, PlayerAttributes, PlayerPosition, PlayerPositionType, PlayerPositions,
        PlayerSkills,
    };
    use chrono::NaiveDate;

    fn build_player(pos: PlayerPositionType) -> MatchPlayer {
        let player = PlayerBuilder::new()
            .id(1)
            .full_name(FullName::new("T".to_string(), "P".to_string()))
            .birth_date(NaiveDate::from_ymd_opt(2000, 1, 1).unwrap())
            .country_id(1)
            .attributes(PersonAttributes::default())
            .skills(PlayerSkills::default())
            .positions(PlayerPositions {
                positions: vec![PlayerPosition {
                    position: pos,
                    level: 18,
                }],
            })
            .player_attributes(PlayerAttributes::default())
            .build()
            .unwrap();
        MatchPlayer::from_player(1, &player, pos, false, None)
    }

    #[test]
    fn starter_minutes_count_full_90() {
        let p = build_player(PlayerPositionType::DefenderCenter);
        // entry_match_time_ms defaults to 0 (kickoff). At full time
        // the helper returns the elapsed minutes.
        let minutes = p.minutes_played_at(90 * 60_000);
        assert_eq!(minutes, 90);
    }

    #[test]
    fn substituted_in_player_minutes_only_count_post_entry() {
        // Substitute came on at the 70th minute; at full time their
        // minutes-played should be 20, not 90 — the rating helper
        // damps cameo bonuses based on this number, so an 80th-minute
        // sub posting a key pass shouldn't be rated like a starter.
        let mut p = build_player(PlayerPositionType::ForwardCenter);
        p.entry_match_time_ms = 70 * 60_000;
        let minutes = p.minutes_played_at(90 * 60_000);
        assert_eq!(minutes, 20);
    }

    #[test]
    fn match_end_stats_carry_substituted_minutes() {
        // The end-of-match snapshot accepts the minutes count from the
        // caller — the substitution path computes it via
        // `minutes_played_at` and writes the right value into the
        // resulting `PlayerMatchEndStats`.
        let mut p = build_player(PlayerPositionType::MidfielderCenter);
        p.entry_match_time_ms = 60 * 60_000;
        let minutes = p.minutes_played_at(90 * 60_000);
        let stats = p.to_match_end_stats(minutes);
        assert_eq!(stats.minutes_played, 30);
    }

    #[test]
    fn minutes_played_at_caps_at_120_for_extra_time() {
        let p = build_player(PlayerPositionType::DefenderCenter);
        // Pathological — 200 minute match should clamp to 120.
        let minutes = p.minutes_played_at(200 * 60_000);
        assert_eq!(minutes, 120);
    }

    #[test]
    fn transition_to_sets_state_and_resets_timer() {
        let mut p = build_player(PlayerPositionType::ForwardCenter);
        p.in_state_time = 137;
        p.transition_to(
            PlayerState::Forward(ForwardState::Dribbling),
            TransitionSource::Handler,
        );
        assert_eq!(p.state, PlayerState::Forward(ForwardState::Dribbling));
        assert_eq!(p.in_state_time, 0, "transition must reset the state timer");
    }

    #[test]
    fn redirect_to_fresh_resets_timer() {
        // Every entry into a timeout-driven state uses the fresh variant,
        // so the destination's guards count from the redirect.
        let mut p = build_player(PlayerPositionType::DefenderCenter);
        p.in_state_time = 137;
        p.redirect_to_fresh(
            PlayerState::Defender(DefenderState::TakeBall),
            TransitionSource::LooseBallOverride,
        );
        assert_eq!(p.state, PlayerState::Defender(DefenderState::TakeBall));
        assert_eq!(p.in_state_time, 0, "redirect_to_fresh must reset the timer");
    }

    #[test]
    fn run_for_ball_enters_takeball_with_a_fresh_timer() {
        // The chase starts at the redirect, so TakeBall's give-up timers
        // must start there too — a carried-over timer made the goalkeeper
        // variant abandon on its second tick.
        let mut p = build_player(PlayerPositionType::MidfielderCenter);
        p.in_state_time = 90;
        p.run_for_ball();
        assert_eq!(p.state, PlayerState::Midfielder(MidfielderState::TakeBall));
        assert_eq!(p.in_state_time, 0, "run_for_ball resets in_state_time");
    }

    #[test]
    fn run_for_ball_is_ignored_while_committed() {
        // A header already launched is not abandoned because the ball came
        // loose — the loose-ball claim passes to the next-closest player.
        let mut p = build_player(PlayerPositionType::ForwardCenter);
        p.transition_to(
            PlayerState::Forward(ForwardState::Heading),
            TransitionSource::Handler,
        );
        p.run_for_ball();
        assert_eq!(
            p.state,
            PlayerState::Forward(ForwardState::Heading),
            "committed action must survive the loose-ball signal"
        );
    }

    #[test]
    fn set_default_state_resets_the_timer() {
        // reset_players_positions / substitutions route through
        // set_default_state. A restart is an ENTRY into the default state,
        // so its timers start at the whistle — otherwise every defender
        // left Standing for HoldingLine on the first tick after a goal.
        let mut p = build_player(PlayerPositionType::DefenderCenter);
        p.transition_to(
            PlayerState::Defender(DefenderState::Marking),
            TransitionSource::Handler,
        );
        p.in_state_time = 250;
        p.set_default_state(TransitionSource::Reset);
        assert_eq!(p.state, PlayerState::Defender(DefenderState::Standing));
        assert_eq!(p.in_state_time, 0, "set_default_state resets the timer");
    }

    /// The vertical axis is the one that goes missing without anything
    /// downstream complaining. `move_to` integrated x and y only for the
    /// engine's whole life, so `GoalkeeperJumpingState` computed a textbook
    /// arc every tick into a value nobody applied — and the only symptom was
    /// a keeper who never left the ground. These pin the trajectory against
    /// a stopwatch and a tape measure so it cannot quietly vanish again.
    #[test]
    fn a_leap_peaks_where_it_was_aimed_and_comes_back_down() {
        let mut keeper = build_player(PlayerPositionType::Goalkeeper);
        keeper.leap(0.75);

        let mut peak = 0.0f32;
        let mut ticks = 0u32;
        loop {
            keeper.move_to();
            ticks += 1;
            peak = peak.max(keeper.height);
            if !keeper.is_airborne() {
                break;
            }
            assert!(ticks < 1000, "a leap that never lands");
        }

        // Stepwise integration undershoots the closed-form apex by about half
        // a tick of climb — 2.5% here, and 4% covers every height a
        // footballer reaches.
        assert!((peak - 0.75).abs() < 0.75 * 0.04, "peaked at {peak} m");
        // `2v/g` ticks at 10 ms each: 0.78 s off the ground for a 0.75 m
        // jump, which is what a human being does.
        assert!(
            (ticks as i64 - 78).abs() <= 2,
            "{ticks} ticks in the air, expected ~78"
        );
        assert_eq!(keeper.height, 0.0, "landed short of the turf");
        assert_eq!(keeper.vertical_speed, 0.0, "still climbing on the ground");
    }

    #[test]
    fn nobody_jumps_twice_off_the_same_ground() {
        let mut keeper = build_player(PlayerPositionType::Goalkeeper);
        keeper.leap(0.75);
        keeper.move_to();
        let climbing = keeper.vertical_speed;

        // A state re-entered mid-flight must not re-arm the take-off, or the
        // keeper hangs up there for as long as it keeps firing.
        keeper.leap(0.75);
        assert_eq!(keeper.vertical_speed, climbing);
    }

    #[test]
    fn a_split_step_is_a_hop_he_can_dive_out_of() {
        let mut keeper = build_player(PlayerPositionType::Goalkeeper);
        keeper.hop(0.05);
        assert!(keeper.is_hopping(), "the hop did not take");
        keeper.move_to();
        assert!(keeper.is_airborne() && !keeper.is_launched());

        // A second hop on top of the first is refused — he is up already.
        let rising = keeper.vertical_speed;
        keeper.hop(0.05);
        assert_eq!(keeper.vertical_speed, rising);

        // …but the dive is not: he pushes off from the split-step, and from
        // then on he is a launched keeper, not a hopping one.
        keeper.leap(0.50);
        assert!(!keeper.is_hopping());
        assert!(keeper.is_launched());
        let mut peak = 0.0_f32;
        let mut ticks = 0u32;
        while keeper.is_airborne() {
            keeper.move_to();
            peak = peak.max(keeper.height);
            ticks += 1;
            assert!(ticks < 1000, "a dive that never lands");
        }
        assert!(peak > 0.45, "the dive out of the hop peaked at {peak} m");
        assert_eq!(keeper.hop_apex, 0.0);
    }

    #[test]
    fn a_split_step_lands_and_clears_itself() {
        let mut keeper = build_player(PlayerPositionType::Goalkeeper);
        keeper.hop(0.05);
        let mut peak = 0.0_f32;
        let mut ticks = 0u32;
        loop {
            keeper.move_to();
            ticks += 1;
            peak = peak.max(keeper.height);
            if !keeper.is_airborne() {
                break;
            }
            assert!(ticks < 200, "a hop that never lands");
        }
        // Five centimetres, and about a fifth of a second off the ground —
        // a split-step, not a jump. The stepwise integration undershoots
        // the closed-form apex by about half a tick of climb, which on a
        // ten-tick climb is a tenth of it (4% on the 0.75 m leap above).
        assert!((peak - 0.05).abs() < 0.05 * 0.15, "peaked at {peak} m");
        assert!((15..=25).contains(&ticks), "{ticks} ticks in the air");
        assert!(!keeper.is_hopping(), "still on a hop after landing");
        assert_eq!(keeper.vertical_speed, 0.0);
    }

    #[test]
    fn a_player_on_the_turf_never_sinks_into_it() {
        let mut player = build_player(PlayerPositionType::MidfielderCenter);
        for _ in 0..500 {
            player.move_to();
        }
        assert_eq!(player.height, 0.0);
        assert_eq!(
            player.vertical_speed, 0.0,
            "gravity accumulated on a man standing still"
        );
    }
}
