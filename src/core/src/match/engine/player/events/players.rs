#[cfg(feature = "match-logs")]
use self::shot_accuracy_diag::ShotAccuracyDiag;
use crate::PlayerFieldPositionGroup;
use crate::club::player::PlayerTrait;
#[cfg(feature = "match-logs")]
use crate::lane_diag::LaneCensus;
use crate::r#match::engine::ball::ball::AwaitedRestart;
use crate::r#match::engine::ball::ball::FoulWalk;
use crate::r#match::engine::ball::ball::KeeperResult;
use crate::r#match::engine::ball::ball::MAX_OWNER_TRACK_DISTANCE;
use crate::r#match::engine::ball::ball::RestartQuiet;
#[cfg(feature = "match-logs")]
use crate::r#match::engine::ball::ball::block_diag::StrikeOrigin;
use crate::r#match::engine::ball::ball::contest::save::SaveModel;
#[cfg(feature = "match-logs")]
use crate::r#match::engine::ball::ball::diagnostics::block_diag::BlockDiag;
#[cfg(feature = "match-logs")]
use crate::r#match::engine::ball::ball::diagnostics::delivery_diag::{DeliveryCensus, TouchKind};
#[cfg(feature = "match-logs")]
use crate::r#match::engine::ball::ball::diagnostics::flight_diag::FlightDiag;
#[cfg(feature = "match-logs")]
use crate::r#match::engine::ball::ball::diagnostics::goal_kick_diag::{
    GoalKickCensus, GoalKickRelease,
};
use crate::r#match::engine::ball::ball::motion::{Carrier, SpinModel};
#[cfg(feature = "match-logs")]
use crate::r#match::engine::ball::ball::ownership::reception_diag::CREDIT_CONTROL;
#[cfg(feature = "match-logs")]
use crate::r#match::engine::ball::ball::ownership::reception_diag::FATE_STRUCK;
#[cfg(feature = "match-logs")]
use crate::r#match::engine::ball::ball::ownership::reception_diag::FATE_STRUCK_DIST_X100;
#[cfg(feature = "match-logs")]
use crate::r#match::engine::ball::ball::ownership::reception_diag::GRANT_OUT_OF_REACH;
#[cfg(feature = "match-logs")]
use crate::r#match::engine::ball::ball::ownership::reception_diag::SECURE_OUT_OF_REACH;
#[cfg(feature = "match-logs")]
use crate::r#match::engine::ball::ball::ownership::reception_diag::SHOT_CLAIMED;
#[cfg(feature = "match-logs")]
use crate::r#match::engine::ball::ball::ownership::reception_diag::SHOT_NO_TARGET;
#[cfg(feature = "match-logs")]
use crate::r#match::engine::ball::ball::strike_diag::GrantPath;
#[cfg(feature = "match-logs")]
use crate::r#match::engine::ball::ball::strike_diag::StrikeCensus;
use crate::r#match::engine::ball::ball::{
    AerialReach, Ball, DeadBall, FlightProtection, GRAVITY_PER_TICK, GoalOrigin, PlayerReach,
    PossessionSource,
};
use crate::r#match::engine::environment::EnvModifiers;
use crate::r#match::engine::flow::context::MATCH_TIME_INCREMENT_MS;
use crate::r#match::engine::flow::context::PendingAdvantage;
#[cfg(feature = "match-logs")]
use crate::r#match::engine::flow::goal::GOAL_HEIGHT;
use crate::r#match::engine::flow::rng::MatchRng;
use crate::r#match::engine::goal::GOAL_WIDTH as GOAL_MOUTH_HALF_WIDTH;
use crate::r#match::engine::officiating::management::{
    CounterAttackThreat, Dissent, ProfessionalFoul,
};
use crate::r#match::engine::officiating::referee::{
    ContactLocation, FoulCallContext, RefereeProfile,
};
use crate::r#match::engine::officiating::restart_shape::RestartShape;
use crate::r#match::engine::player::injury::{InjuryCause, InjuryGrade, InjuryRisk, MatchInjury};
#[cfg(feature = "match-logs")]
use crate::r#match::engine::psychology::lapse::lapse_diag::LapseDiag;
use crate::r#match::engine::psychology::{
    ActionLapse, LapseFamily, NegativeEvent, PositiveEvent, PsychState,
};
use crate::r#match::engine::result::DeadTime;
use crate::r#match::engine::set_pieces::{FreeKickBand, SetPieces};
use crate::r#match::engine::zones::MatchZone;
use crate::r#match::engine::zones::Progression;
use crate::r#match::events::{Event, EventCollection};
use crate::r#match::goalkeepers::states::shared::KeeperAerialClaim;
use crate::r#match::goalkeepers::states::state::GoalkeeperState;
#[cfg(feature = "match-logs")]
use crate::r#match::player::diagnostics::defender_census::DefenderCensus;
#[cfg(feature = "match-logs")]
use crate::r#match::player::diagnostics::defender_census::{DeflectionKind, TakeRule};
#[cfg(feature = "match-logs")]
use crate::r#match::player::diagnostics::keeper_census::KeeperCensus;
#[cfg(feature = "match-logs")]
use crate::r#match::player::diagnostics::midfielder_census::MidfielderCensus;
use crate::r#match::player::events::gk_claim::GkClaimContest;
#[cfg(feature = "match-logs")]
use crate::r#match::player::events::gk_claim::gk_claim_diag;
use crate::r#match::player::events::{PassingEventContext, ShootingEventContext};
use crate::r#match::player::state::PlayerState;
use crate::r#match::player::statistics::MatchStatisticType;
use crate::r#match::player::strategies::passing::{CrossModel, CrossType};
use crate::r#match::player::strategies::players::HeaderStrike;
use crate::r#match::player::strategies::players::ShotSkillInputs;
use crate::r#match::player::strategies::players::ShotSkillProfile;
use crate::r#match::player::strategies::players::ops::dead_ball_strike::{
    DeadBallStrike, FreeKickShot, PenaltyKick,
};
use crate::r#match::player::strategies::players::ops::effective_skill::{
    ActionContext as EffSkillCtx, EffectiveSkill,
};
#[cfg(feature = "match-logs")]
use crate::r#match::player::strategies::players::ops::forward_shot_decision::time_band_diag::{
    self, TimeBandDiag,
};
use crate::r#match::player::strategies::players::ops::goalkeeper_skill::{
    GoalkeeperSkillInputs, GoalkeeperSkillProfile,
};
use crate::r#match::player::strategies::players::ops::skill_composites as sc;
use crate::r#match::player::strategies::players::ops::xg::ShotType;
use crate::r#match::shared_states::{BlockChallenge, ChallengeKind, TackleOutcome};
use crate::r#match::{
    ChanceDetail, GoalDetail, GoalPosition, HighlightSelector, MatchContext, MatchField,
    MatchPlayer, OffsideLine, OffsideSnapshot, PassOriginRestart, PlayerSide,
    ResultMatchPositionData, ShotTarget,
};
#[cfg(feature = "match-logs")]
use crate::mid_run_diag::CardDiag;
#[cfg(feature = "match-logs")]
use crate::mid_run_diag::FoulCensus;
#[cfg(feature = "match-logs")]
use crate::mid_run_diag::KeeperGatherDiag;
#[cfg(feature = "match-logs")]
use crate::mid_run_diag::RestartCensus;
#[cfg(feature = "match-logs")]
use crate::mid_run_diag::SetPieceDiag;
use log::debug;
use nalgebra::Vector3;
use std::cmp;
use std::env::var;
use std::sync::OnceLock;
#[cfg(feature = "match-logs")]
use std::sync::atomic::Ordering;

// ───────────────────────────────────────────────────────────────────────────
// Save-accounting diagnostic counters. Trace each save event's credit pair
// to find why `saves > shots_on_target` (the impossible 145% baseline).
// Each save site increments both `saves_credited[site]` and
// `on_target_paired[site]` — divergence pinpoints where on_target is
// missed (shooter not found, etc.) or where saves are double-credited.
// match-logs feature only.
// ───────────────────────────────────────────────────────────────────────────
/// Why a shot did or didn't produce a key pass. The engine emits ~2 key
/// passes per team per match against a real ~7-8, and the counter alone
/// cannot say whether the TAGGING is broken or whether the engine's shots
/// genuinely don't arrive from a pass to the shooter. These split the
/// two: `SHOTS` vs `NO_LINK` (no completed pass on record at all) vs
/// `WRONG_RECEIVER` (a pass completed, but to someone other than the
/// player who ended up shooting) vs `CREDITED`.
#[cfg(feature = "match-logs")]
/// Why shots end up off target.
///
/// The population on-target rate is set by three independent forced-miss
/// rolls (`wide_miss_chance`, `over_bar_chance`, `miskick_probability`)
/// plus the aim band, and the aim band is documented as NOT being the
/// lever. Without a breakdown, re-tuning that rate means moving two
/// numbers and re-running until it lands — this makes it arithmetic
/// instead. Every counter is per shot struck.
#[cfg(feature = "match-logs")]
pub mod shot_accuracy_diag {
    pub struct ShotAccuracyDiag;
    use std::sync::atomic::{AtomicU64, Ordering};

    /// Shots that reached the aiming code.
    pub static SHOTS: AtomicU64 = AtomicU64::new(0);
    /// The wide-miss roll fired (target pushed outside a post).
    pub static WIDE_FIRED: AtomicU64 = AtomicU64::new(0);
    /// The over-bar roll fired (apex skied clear of the crossbar).
    pub static OVER_FIRED: AtomicU64 = AtomicU64::new(0);
    /// The miskick roll fired (target smeared up to 1.5 goal-widths).
    pub static MISKICK_FIRED: AtomicU64 = AtomicU64::new(0);
    /// Final aim point landed between the posts.
    pub static AIM_INSIDE_POSTS: AtomicU64 = AtomicU64::new(0);
    /// Aim between the posts AND not skied — the shots that can be
    /// on target once they reach the goal line.
    pub static AIM_ON_FRAME: AtomicU64 = AtomicU64::new(0);

    /// **The same accounting, split by the shooter's FINISHING.**
    ///
    /// Accuracy is driven by `execution_skill`, a blend in which finishing
    /// is the heaviest term — but nothing measured whether the gradient
    /// survives to the outcome, and two of the three terms that set it are
    /// clamped (`on_target_skill_multiplier` saturates at 1.30, i.e. the
    /// whole top half of the skill range gets the same value). A skill
    /// axis that is flat where it matters is not an axis.
    ///
    /// Three tiers by the raw `finishing` attribute — poor (≤8), ordinary,
    /// elite (≥14) — each `[struck, on frame]`.
    pub static BY_FINISHING: [[AtomicU64; 2]; 3] = [const { [const { AtomicU64::new(0) }; 2] }; 3];

    /// Σ of `execution_skill` ×1000 over `SHOTS`, i.e. the population
    /// anchor any centred accuracy term has to sit on.
    pub static EXECUTION_SUM: AtomicU64 = AtomicU64::new(0);

    /// **The accuracy edge, split into the two halves that make it.**
    ///
    /// `accuracy_edge` is `(POPULATION_EXECUTION − execution_skill) ×
    /// ACCURACY_SPREAD + low_condition_penalty × CONDITION_DRAG`, and
    /// the two halves have opposite obligations: the skill half is
    /// CENTRED, so it must average ~0 in every division, while the
    /// fatigue half is deliberately one-sided and therefore free to
    /// track the division's legs. Read per level (`dev_match levels`)
    /// they say which of the two is pricing the pyramid — a question no
    /// aggregate at a single level can answer, and the reason the
    /// on-target rate could slope 31.0% → 36.3% across the range with
    /// every constant in the chain apparently centred.
    ///
    /// Both stored ×1000 with a +1.0 offset so a signed edge survives an
    /// unsigned counter (`accuracy_edge` is clamped to −0.40..0.80).
    pub static EDGE_SUM: AtomicU64 = AtomicU64::new(0);
    pub static CONDITION_SUM: AtomicU64 = AtomicU64::new(0);

    /// Offset applied to the two sums above so a negative edge fits an
    /// unsigned counter.
    const SIGNED_OFFSET: f32 = 1.0;

    /// **The deflection channel.** `LANE_SUM` is Σ `defenders_in_lane`
    /// over the off-target shots that ran the lane scan (`LANE_SCANS`),
    /// and `DEFLECTED` is how many of them were redirected onto the
    /// frame.
    ///
    /// Instrumented because the aim comes out FLAT across the pyramid
    /// (36.0-37.6% on frame at every level) while the engine's measured
    /// on-target rate slopes 32.4% → 37.4%. Everything the shooter does
    /// is therefore innocent, and what is left between his boot and the
    /// goal line is traffic.
    pub static LANE_SCANS: AtomicU64 = AtomicU64::new(0);
    pub static LANE_SUM: AtomicU64 = AtomicU64::new(0);
    pub static DEFLECTED: AtomicU64 = AtomicU64::new(0);

    /// Σ of the launch force ×1000 over `SHOTS` — how hard the ball was
    /// actually struck.
    ///
    /// `power_multiplier` is priced against the match by
    /// `ShotSkillProfile`, but it only trims the number this multiplies:
    /// `shoot_goal_power` is the number, and it is read off raw
    /// attributes. If this column slopes across the pyramid then a
    /// lower-division shot travels slower to the same goal, defended by
    /// a keeper whose save chance IS priced against the match — and a
    /// slower ball spends longer in front of the bodies between it and
    /// the net.
    pub static FORCE_SUM: AtomicU64 = AtomicU64::new(0);

    impl ShotAccuracyDiag {
        /// Mean launch force over every shot.
        pub fn mean_force() -> f32 {
            let shots = SHOTS.load(Ordering::Relaxed);
            if shots == 0 {
                return 0.0;
            }
            FORCE_SUM.load(Ordering::Relaxed) as f32 / shots as f32 / 1000.0
        }
        /// Record one off-target shot's lane scan and whether it deflected.
        #[inline]
        pub fn note_lane(defenders_in_lane: u32, deflected: bool) {
            LANE_SCANS.fetch_add(1, Ordering::Relaxed);
            LANE_SUM.fetch_add(defenders_in_lane as u64, Ordering::Relaxed);
            if deflected {
                DEFLECTED.fetch_add(1, Ordering::Relaxed);
            }
        }
        /// Mean defenders in the lane of an off-target shot.
        pub fn mean_lane_defenders() -> f32 {
            let scans = LANE_SCANS.load(Ordering::Relaxed);
            if scans == 0 {
                return 0.0;
            }
            LANE_SUM.load(Ordering::Relaxed) as f32 / scans as f32
        }
        /// Share of ALL shots struck that were rescued onto the frame by a
        /// deflection.
        pub fn deflected_share() -> f32 {
            let shots = SHOTS.load(Ordering::Relaxed);
            if shots == 0 {
                return 0.0;
            }
            DEFLECTED.load(Ordering::Relaxed) as f32 / shots as f32
        }
        /// Record one shot's accuracy edge and the fatigue half of it.
        #[inline]
        pub fn note_edge(edge: f32, condition_drag: f32) {
            EDGE_SUM.fetch_add(
                ((edge + SIGNED_OFFSET) * 1000.0).max(0.0) as u64,
                Ordering::Relaxed,
            );
            CONDITION_SUM.fetch_add(
                ((condition_drag + SIGNED_OFFSET) * 1000.0).max(0.0) as u64,
                Ordering::Relaxed,
            );
        }
        /// Mean total accuracy edge over every shot — positive is a miss
        /// penalty, and it should be near zero for a population the centring
        /// constant describes.
        pub fn mean_edge() -> f32 {
            Self::mean_of(&EDGE_SUM)
        }
        /// …and the fatigue half of it on its own.
        pub fn mean_condition_drag() -> f32 {
            Self::mean_of(&CONDITION_SUM)
        }
        /// Mean of a signed sum, undoing the offset.
        fn mean_of(sum: &AtomicU64) -> f32 {
            let shots = SHOTS.load(Ordering::Relaxed);
            if shots == 0 {
                return 0.0;
            }
            sum.load(Ordering::Relaxed) as f32 / shots as f32 / 1000.0 - SIGNED_OFFSET
        }
    }

    /// **The same accounting, split by what KIND of shot it was.**
    ///
    /// Indexed by `ShotType` in declaration order; each row is
    /// `[struck, on frame, Σ execution_skill ×1000]`.
    ///
    /// Written because `heading` had no way of reaching a headed STRIKE:
    /// the type was classified on the event and then narrowed to the two
    /// dead balls before it reached the profile, so a header off a corner
    /// was executed on `finishing`, `technique` and `balance` as though it
    /// had been hit with the instep. Nothing in the harness could see
    /// that, because every shot census in the file buckets by DISTANCE or
    /// by the decision that produced it — never by the action.
    ///
    /// Read the execution column first: it says which skills the strike
    /// was resolved on, which is the thing the fix changes. The on-frame
    /// column is the KPI (`heading` → headed-shot conversion).
    pub const SHOT_TYPES: usize = 10;
    pub static BY_SHOT_TYPE: [[AtomicU64; 3]; SHOT_TYPES] =
        [const { [const { AtomicU64::new(0) }; 3] }; SHOT_TYPES];
    pub const SHOT_TYPE_NAMES: [&str; SHOT_TYPES] = [
        "foot open play",
        "header",
        "volley",
        "one-v-one",
        "cutback",
        "set-piece header",
        "long shot",
        "rebound",
        "penalty",
        "direct free kick",
    ];

    impl ShotAccuracyDiag {
        pub fn note_shot_type(slot: usize, on_frame: bool, execution_skill: f32) {
            if slot >= SHOT_TYPES {
                return;
            }
            BY_SHOT_TYPE[slot][0].fetch_add(1, Ordering::Relaxed);
            if on_frame {
                BY_SHOT_TYPE[slot][1].fetch_add(1, Ordering::Relaxed);
            }
            BY_SHOT_TYPE[slot][2].fetch_add(
                (execution_skill.clamp(0.0, 1.0) * 1000.0) as u64,
                Ordering::Relaxed,
            );
        }
        /// `[[struck, on frame, Σ execution ×1000]; ShotType]`.
        pub fn shot_type_snapshot() -> [[u64; 3]; SHOT_TYPES] {
            let mut out = [[0u64; 3]; SHOT_TYPES];
            for (t, row) in out.iter_mut().enumerate() {
                for (i, slot) in row.iter_mut().enumerate() {
                    *slot = BY_SHOT_TYPE[t][i].load(Ordering::Relaxed);
                }
            }
            out
        }
        /// Which tier a `finishing` attribute (1-20) falls in.
        pub fn finishing_tier(finishing: f32) -> usize {
            if finishing <= 8.0 {
                0
            } else if finishing >= 14.0 {
                2
            } else {
                1
            }
        }
        pub fn note_finishing(tier: usize, on_frame: bool) {
            if tier < 3 {
                BY_FINISHING[tier][0].fetch_add(1, Ordering::Relaxed);
                if on_frame {
                    BY_FINISHING[tier][1].fetch_add(1, Ordering::Relaxed);
                }
            }
        }
        /// `[[struck, on frame]; poor / ordinary / elite]`.
        pub fn finishing_snapshot() -> [[u64; 2]; 3] {
            let mut out = [[0u64; 2]; 3];
            for (t, row) in out.iter_mut().enumerate() {
                for (i, slot) in row.iter_mut().enumerate() {
                    *slot = BY_FINISHING[t][i].load(Ordering::Relaxed);
                }
            }
            out
        }
        /// Zero every counter. `dev_match levels` calls it before each level
        /// so the accuracy columns describe THAT division rather than the
        /// sweep's running total — the same reason `time_band_diag` is reset
        /// there.
        ///
        /// ⚠ The three running SUMS have to be in here with the counts they
        /// are divided by. `EXECUTION_SUM` was not, so any mean read after a
        /// reset divided a stale total by a fresh shot count — invisible
        /// while nothing reset this module, which was the case until the
        /// level sweep started reading it.
        pub fn reset() {
            for c in [
                &SHOTS,
                &WIDE_FIRED,
                &OVER_FIRED,
                &MISKICK_FIRED,
                &AIM_INSIDE_POSTS,
                &AIM_ON_FRAME,
                &EXECUTION_SUM,
                &EDGE_SUM,
                &CONDITION_SUM,
                &LANE_SCANS,
                &LANE_SUM,
                &DEFLECTED,
                &FORCE_SUM,
            ] {
                c.store(0, Ordering::Relaxed);
            }
            for row in BY_FINISHING.iter() {
                for c in row.iter() {
                    c.store(0, Ordering::Relaxed);
                }
            }
            for row in BY_SHOT_TYPE.iter() {
                for c in row.iter() {
                    c.store(0, Ordering::Relaxed);
                }
            }
        }
        pub fn snapshot() -> [u64; 6] {
            [
                SHOTS.load(Ordering::Relaxed),
                WIDE_FIRED.load(Ordering::Relaxed),
                OVER_FIRED.load(Ordering::Relaxed),
                MISKICK_FIRED.load(Ordering::Relaxed),
                AIM_INSIDE_POSTS.load(Ordering::Relaxed),
                AIM_ON_FRAME.load(Ordering::Relaxed),
            ]
        }
        /// Mean `execution_skill` over every shot that reached the aiming
        /// code — **the number `POPULATION_EXECUTION` has to equal**, and
        /// therefore the one thing in this module that is a maintenance
        /// instrument rather than a report.
        ///
        /// The constant centres both forced-miss rolls, so the whole
        /// population's on-target rate is untouched only while the two
        /// agree. `EXECUTION_SUM` existed for this and nothing printed it,
        /// which is how the constant came to sit 0.07 above the blend it
        /// is supposed to track — worth about three points of on-target
        /// rate charged to every shooter in the game.
        pub fn mean_execution() -> f32 {
            let shots = SHOTS.load(Ordering::Relaxed);
            if shots == 0 {
                return 0.0;
            }
            EXECUTION_SUM.load(Ordering::Relaxed) as f32 / shots as f32 / 1000.0
        }
    }
}

pub mod key_pass_diag {
    use crate::r#match::engine::ball::ball::PossessionSource;
    pub struct KeyPassDiag;
    use std::sync::atomic::{AtomicU64, Ordering};

    pub static SHOTS: AtomicU64 = AtomicU64::new(0);
    pub static NO_LINK: AtomicU64 = AtomicU64::new(0);
    pub static WRONG_RECEIVER: AtomicU64 = AtomicU64::new(0);
    pub static STALE_WINDOW: AtomicU64 = AtomicU64::new(0);
    pub static CREDITED: AtomicU64 = AtomicU64::new(0);
    /// Shots by how the shooter acquired the ball, indexed by
    /// `PossessionSource::index()`. Answers what feeds shots when a pass
    /// doesn't.
    pub static SUPPLY: [AtomicU64; PossessionSource::COUNT] = [
        AtomicU64::new(0),
        AtomicU64::new(0),
        AtomicU64::new(0),
        AtomicU64::new(0),
        AtomicU64::new(0),
    ];

    impl KeyPassDiag {
        pub fn reset() {
            for c in [&SHOTS, &NO_LINK, &WRONG_RECEIVER, &STALE_WINDOW, &CREDITED] {
                c.store(0, Ordering::Relaxed);
            }
            for c in SUPPLY.iter() {
                c.store(0, Ordering::Relaxed);
            }
        }
        /// Shot counts per `PossessionSource`, in `PossessionSource::NAMES` order.
        pub fn supply_snapshot() -> [u64; PossessionSource::COUNT] {
            let mut out = [0u64; PossessionSource::COUNT];
            for (i, c) in SUPPLY.iter().enumerate() {
                out[i] = c.load(Ordering::Relaxed);
            }
            out
        }
        /// `(shots, no_link, wrong_receiver, stale_window, credited)`
        pub fn snapshot() -> (u64, u64, u64, u64, u64) {
            (
                SHOTS.load(Ordering::Relaxed),
                NO_LINK.load(Ordering::Relaxed),
                WRONG_RECEIVER.load(Ordering::Relaxed),
                STALE_WINDOW.load(Ordering::Relaxed),
                CREDITED.load(Ordering::Relaxed),
            )
        }
    }
}

#[cfg(feature = "match-logs")]
pub mod save_accounting_stats {
    use std::array::from_fn;
    pub struct SaveAccountingStats;
    use std::sync::atomic::{AtomicU64, Ordering};

    /// Index meaning: 0=parry 1=catch 2=clear 3=body.
    ///
    /// `body` is [`KeeperBody`](crate::r#match::engine::ball::ball::contest::body::KeeperBody)
    /// — the shot that hit the man rather than his hands. Its own column
    /// because it is not a parry: a parry is a save he made, and this is
    /// one that was made for him by standing in the right place. Lumping
    /// the two together would hide the whole population the volume was
    /// added to catch.
    pub static SITE_LABELS: [&str; 4] = ["parry", "catch", "clear", "body"];
    pub static SAVES_CREDITED: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];
    pub static SHOTS_FACED_INC: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];
    pub static ON_TARGET_PAIRED: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];
    /// Site fired but the previous_owner / shooter could not be found in
    /// the live players slice — save was credited but on_target was NOT.
    /// This is the primary suspect for saves > on_target.
    pub static SHOOTER_MISSING: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];
    /// Site fired but `previous_owner` itself was None.
    pub static PREVIOUS_OWNER_NONE: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];
    /// On-goal credit (path 4): shot reached the net, scorer credited
    /// with on_target. No save here.
    pub static ON_TARGET_FROM_GOAL: AtomicU64 = AtomicU64::new(0);
    // Save-pipeline visibility — how many shot ticks reach the save check
    // (within reach window) and how often the keeper actually engages.
    pub static SAVE_TICKS_REACHED: AtomicU64 = AtomicU64::new(0);
    pub static SAVE_TICKS_OUT_OF_REACH: AtomicU64 = AtomicU64::new(0);
    pub static SAVE_TICKS_PAST_GOAL_LINE: AtomicU64 = AtomicU64::new(0);
    pub static SAVE_PHYSICS_FIRED: AtomicU64 = AtomicU64::new(0);
    pub static SAVE_PHYSICS_PASSED: AtomicU64 = AtomicU64::new(0);

    // ── Physics-save credit delivery ────────────────────────────────────
    //
    // A physics save is EARNED inside `Ball::try_save_shot` but can only be
    // BOOKED a phase later, once the tick loop has `&mut field.players`. The
    // hand-off is `Ball::pending_save_credit`, and every way it can be lost
    // between the two is counted here — the columns in the accounting table
    // are equal to each other and to nothing else, which is exactly the kind
    // of coincidence that has to be measured rather than inferred.
    /// Physics save resolved and a credit was staged for delivery.
    pub static PENDING_STAGED: AtomicU64 = AtomicU64::new(0);
    /// Physics save resolved but `previous_owner` was None, so there was no
    /// shooter to pair the save with and nothing was staged at all.
    pub static PENDING_NO_SHOOTER: AtomicU64 = AtomicU64::new(0);
    /// Staged credit successfully booked against keeper and shooter.
    pub static PENDING_DELIVERED: AtomicU64 = AtomicU64::new(0);
    /// Staged for a shot going wide or over: his outcome was carried out
    /// and nothing was booked.
    pub static PENDING_OFF_FRAME: AtomicU64 = AtomicU64::new(0);
    /// Dropped at delivery: one of the two ids was not on the field.
    pub static PENDING_LOST_NO_PLAYER: AtomicU64 = AtomicU64::new(0);
    /// Dropped at delivery: keeper and shooter were team-mates.
    pub static PENDING_LOST_SAME_TEAM: AtomicU64 = AtomicU64::new(0);

    impl SaveAccountingStats {
        pub fn reset() {
            for arr in [
                &SAVES_CREDITED,
                &SHOTS_FACED_INC,
                &ON_TARGET_PAIRED,
                &SHOOTER_MISSING,
                &PREVIOUS_OWNER_NONE,
            ] {
                for a in arr.iter() {
                    a.store(0, Ordering::Relaxed);
                }
            }
            ON_TARGET_FROM_GOAL.store(0, Ordering::Relaxed);
        }
        pub fn snapshot() -> Snapshot {
            let read = |arr: &[AtomicU64; 4]| from_fn(|i| arr[i].load(Ordering::Relaxed));
            Snapshot {
                saves: read(&SAVES_CREDITED),
                on_target: read(&ON_TARGET_PAIRED),
                shooter_missing: read(&SHOOTER_MISSING),
                prev_owner_none: read(&PREVIOUS_OWNER_NONE),
                on_target_goal: ON_TARGET_FROM_GOAL.load(Ordering::Relaxed),
            }
        }
    }

    pub struct Snapshot {
        pub saves: [u64; 4],
        pub on_target: [u64; 4],
        pub shooter_missing: [u64; 4],
        pub prev_owner_none: [u64; 4],
        pub on_target_goal: u64,
    }
}

/// Helper struct to encapsulate player passing skills and condition.
/// Skill fields are already fatigue-folded via `effective_skill` —
/// callers should not multiply by raw condition again. The remaining
/// `availability_factor` covers ONLY independent physical-availability
/// effects (chronic fitness, jadedness from cumulative load) that
/// `effective_skill` doesn't model.
struct PassSkills {
    passing: f32,
    technique: f32,
    vision: f32,
    composure: f32,
    concentration: f32,
    flair: f32,
    long_shots: f32,
    crossing: f32,
    /// Independent of skill condition — captures fitness*(1-jadedness)
    /// only. Lightly applied to power consistency / miskick rates so
    /// it isn't a second fatigue penalty stacked on top of effective
    /// skills.
    availability_factor: f32,
}

/// The passer's aim before targeting error is priced: who is striking,
/// where the receiver is running, and the distance the ball must cover.
struct PassAim {
    passer_position: Vector3<f32>,
    passer_side: Option<PlayerSide>,
    passer_team_id: u32,
    skills: PassSkills,
    overall_quality: f32,
    ideal_target: Vector3<f32>,
    pass_origin: Vector3<f32>,
    horizontal_distance: f32,
}

/// The point the ball is actually aimed at, after skill error, mishit
/// rolls and swing, plus the shape the cross-spin solver needs.
struct PassPlacement {
    actual_target: Vector3<f32>,
    swing_units: f32,
    actual_horizontal_distance: f32,
}

/// The solved launch: the velocity the ball leaves with and the shape it
/// was solved as.
struct PassLaunch {
    velocity: Vector3<f32>,
    trajectory_type: TrajectoryType,
}

/// What the strike was, as the cross bookkeeping sees it.
struct PassShape {
    declared_cross: Option<CrossType>,
    was_cross: bool,
    booked_cross: bool,
    #[cfg_attr(not(feature = "match-logs"), allow(dead_code))]
    lofted: bool,
}

/// The shooter's body and technical snapshot at the moment of the strike.
struct ShotShooter {
    condition_pct: f32,
    position: Vector3<f32>,
    side: Option<PlayerSide>,
    technique_skill: f32,
    finishing_skill: f32,
    long_shot_skill: f32,
    team_id: u32,
    composure01: f32,
}

/// The bodies around the shooter and the keeper's distance.
struct ShotPressure {
    close_5u: u32,
    close_10u: u32,
    ring_24u: u32,
    gk_distance: Option<f32>,
}

/// Everything a shot reads before aiming: the shooter's profile, the goal
/// frame, the pressure around him and the keeper's distance.
struct ShotSetup {
    minute: u32,
    shot_type: ShotType,
    force: f32,
    wall_stopper: Option<u32>,
    shooter_position: Vector3<f32>,
    shooter_side: Option<PlayerSide>,
    shooter_team_id: u32,
    technique_skill: f32,
    finishing_skill: f32,
    long_shot_skill: f32,
    profile: ShotSkillProfile,
    goal_center: Vector3<f32>,
    goal_left_post: f32,
    goal_right_post: f32,
    ball_to_goal_vector: Vector3<f32>,
    horizontal_distance: f32,
    pressure_5u: u32,
    pressure_10u: u32,
    pressure_24u: u32,
    desperation: f32,
    finisher_head: Option<PsychState>,
}

/// The aim point and the forced-miss outcomes that shape it.
struct ShotPlacement {
    dead_ball: Option<DeadBallStrike>,
    #[cfg_attr(not(feature = "match-logs"), allow(dead_code))]
    y_target_unclamped: f32,
    actual_target: Vector3<f32>,
    clamped_y_target: f32,
    original_y_target: f32,
    deflected: bool,
    curl_units: f32,
    accuracy_edge: f32,
    finisher_head: Option<PsychState>,
    #[cfg_attr(not(feature = "match-logs"), allow(dead_code))]
    forced_wide: bool,
    #[cfg_attr(not(feature = "match-logs"), allow(dead_code))]
    miskicked: bool,
}

/// The solved strike, before it is written onto the ball.
struct ShotLaunch {
    final_velocity: Vector3<f32>,
    struck_apex: f32,
    on_target: bool,
}

/// Where the strike crosses the defending goal line, and what the keeper
/// is allowed to know about it.
struct ShotCrossing {
    defending_side: PlayerSide,
    goal_line_x: f32,
    goal_line_y: f32,
    goal_line_z: f32,
    true_goal_line_y: f32,
    shooter_threat: f32,
    seen_from: Vector3<f32>,
    ticks_to_goal: f32,
}

impl PassSkills {
    /// Build a fatigue-aware skill snapshot. Skill values pass through
    /// `effective_skill` so a tired player produces lower passing
    /// numbers without each call site having to apply the band itself.
    /// `minute` should be the current match minute (0..=120). Use
    /// `MatchContext::total_match_time / 60_000` to derive it.
    fn from_player(player: &MatchPlayer, minute: u32) -> Self {
        let tech = EffSkillCtx::technical(minute);
        let mental = EffSkillCtx::mental(minute);

        // Floors lowered from 0.10 to 0.02 so the bottom of the 1-20
        // range visibly separates: a skill-1 player now lands at 0.05
        // (raw) rather than being lifted to the same 0.10 as a skill-2.
        // Flair was already unfloored.
        let passing = (EffectiveSkill::apply(player, player.skills.technical.passing, tech) / 20.0)
            .clamp(0.02, 1.0);
        let technique = (EffectiveSkill::apply(player, player.skills.technical.technique, tech)
            / 20.0)
            .clamp(0.02, 1.0);
        let vision = (EffectiveSkill::apply(player, player.skills.mental.vision, mental) / 20.0)
            .clamp(0.02, 1.0);
        let composure = (EffectiveSkill::apply(player, player.skills.mental.composure, mental)
            / 20.0)
            .clamp(0.02, 1.0);
        let concentration =
            (EffectiveSkill::apply(player, player.skills.mental.concentration, mental) / 20.0)
                .clamp(0.02, 1.0);
        let flair = (EffectiveSkill::apply(player, player.skills.mental.flair, mental) / 20.0)
            .clamp(0.0, 1.0);
        let long_shots = (EffectiveSkill::apply(player, player.skills.technical.long_shots, tech)
            / 20.0)
            .clamp(0.02, 1.0);
        let crossing = (EffectiveSkill::apply(player, player.skills.technical.crossing, tech)
            / 20.0)
            .clamp(0.02, 1.0);
        // Availability factor — independent of `effective_skill`'s
        // condition handling. Captures chronic fitness (long-term shape)
        // and jadedness (cumulative load not yet recovered). Lightly
        // applied so we don't double-stack on top of the per-skill
        // condition penalty.
        let fitness_factor = (player.player_attributes.fitness as f32 / 10000.0).clamp(0.5, 1.0);
        let jadedness_penalty = (player.player_attributes.jadedness as f32 / 10000.0) * 0.20;
        let availability_factor = (fitness_factor - jadedness_penalty).clamp(0.70, 1.0);

        Self {
            passing,
            technique,
            vision,
            composure,
            concentration,
            flair,
            long_shots,
            crossing,
            availability_factor,
        }
    }

    /// Overall passing quality. Skills are already fatigue-aware; the
    /// availability factor adds a small independent penalty for
    /// chronic fitness / jadedness without re-applying condition.
    fn overall_quality(&self) -> f32 {
        let base_quality = self.passing * 0.5 + self.technique * 0.3 + self.vision * 0.2;
        // 0.70..1.00 gives a max ~30% softening from chronic load — the
        // skill values already ship the per-match condition curve.
        base_quality * self.availability_factor
    }
}

/// What is standing between a passer and their target.
struct LaneTraffic {
    /// Distance ALONG the lane to the nearest opponent inside the lane
    /// corridor, in game units. `f32::MAX` when the lane is clear.
    nearest: f32,
}

impl Default for LaneTraffic {
    fn default() -> Self {
        LaneTraffic { nearest: f32::MAX }
    }
}

/// Different trajectory styles for passes
/// Each type represents a different flight time and arc height to reach the same target
#[derive(Debug, Clone, Copy)]
enum TrajectoryType {
    /// Ground pass - minimal flight time, almost zero arc (fastest)
    Ground,
    /// Low driven pass - short flight time, low arc (fast and direct)
    LowDriven,
    /// Medium arc - moderate flight time, balanced trajectory
    MediumArc,
    /// High arc - longer flight time, high parabolic arc (for distance/obstacles)
    HighArc,
    /// Chip - very high arc over short distance (for beating defenders)
    Chip,
    /// A modelled cross. The shape comes from the [`CrossType`] the
    /// crossing state chose, NOT from lane traffic — a cross is played
    /// over the traffic by definition, so routing it through the
    /// obstacle-driven selector produced the contradiction documented in
    /// `passing::cross`: the only deliveries that qualified as crosses
    /// were the ones with a clear lane, and a clear lane meant "keep it
    /// on the deck".
    Cross(CrossType),
}

impl TrajectoryType {
    /// Whether the launch solver should buy a ballistic arc (apex-first)
    /// rather than keeping the calibrated rolling speed and adding lift.
    fn is_ballistic(self) -> bool {
        match self {
            TrajectoryType::MediumArc | TrajectoryType::HighArc | TrajectoryType::Chip => true,
            TrajectoryType::Cross(ct) => ct.is_lofted(),
            _ => false,
        }
    }

    /// Column in `flight_diag::PASS_SHAPES`.
    #[cfg(feature = "match-logs")]
    fn diag_index(self) -> usize {
        match self {
            TrajectoryType::Ground => 0,
            TrajectoryType::LowDriven => 1,
            TrajectoryType::MediumArc => 2,
            TrajectoryType::HighArc => 3,
            TrajectoryType::Chip => 4,
            TrajectoryType::Cross(ct) if !ct.is_lofted() => 5,
            TrajectoryType::Cross(_) => 6,
        }
    }
}

/// A foul: who made it, on whom, how hard, what kind of offence, and the
/// challenge it came from when it was one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FoulCommitted {
    pub fouler: u32,
    /// The man the contact was made on: the carrier for a challenge on the
    /// ball, the man held for a holding foul.
    pub fouled: u32,
    pub severity: FoulSeverity,
    pub source: FoulSource,
    pub challenge: Option<ChallengeKind>,
}

/// How dirty was the foul — drives card probabilities.
/// `Normal`: shirt pull, mistimed challenge → occasional yellow.
/// `Reckless`: studs-up, late, from behind → high yellow, sometimes red.
/// `Violent`: denial of goalscoring opportunity or violent conduct → direct red.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FoulSeverity {
    Normal,
    Reckless,
    Violent,
}

/// What the offence was, the way a referee's report lists it. Carried on
/// the foul event so the whistled, booked and sent-off rates can be read
/// per source rather than as one number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FoulSource {
    Tackle,
    Holding,
    KeeperSmother,
    ProfessionalFoul,
    Dissent,
    TimeWasting,
    Handball,
}

impl FoulSource {
    pub const COUNT: usize = 7;
    pub const NAMES: [&'static str; Self::COUNT] = [
        "tackle",
        "holding",
        "smother",
        "professional",
        "dissent",
        "time-wasting",
        "handball",
    ];

    pub fn index(self) -> usize {
        match self {
            FoulSource::Tackle => 0,
            FoulSource::Holding => 1,
            FoulSource::KeeperSmother => 2,
            FoulSource::ProfessionalFoul => 3,
            FoulSource::Dissent => 4,
            FoulSource::TimeWasting => 5,
            FoulSource::Handball => 6,
        }
    }
}

#[derive(Debug, Clone)]
pub enum PlayerEvent {
    Goal(u32, bool),
    Assist(u32),
    BallCollision(u32),
    TacklingBall(u32),
    BallOwnerChange(u32),
    PassTo(PassingEventContext),
    /// `(clearer_id, velocity)` — hoof it away, head it on, punch it clear.
    ///
    /// ⚠ **It used to carry no player id and check nothing**, which made
    /// it the one strike handler with no reach at all: a velocity written
    /// onto the ball by whoever happened to be in a clearing state, from
    /// wherever the ball happened to be. The id is what lets it be
    /// refused out of reach exactly as `PassTo` is — see
    /// [`PlayerReach::can_strike`](crate::r#match::engine::ball::ball::PlayerReach).
    ClearBall(u32, Vector3<f32>),
    /// `(clearer_id, velocity)` — a clearance he miscued: struck as hit,
    /// wherever that is, and his giveaway if an opponent gets to it.
    MiscuedClearance(u32, Vector3<f32>),
    /// `(header_id, velocity)` — a header knocked down into the space ahead
    /// of him: struck as a clearance is, and booked as neither a clearance
    /// nor a shot.
    KnockDown(u32, Vector3<f32>),
    /// `(player_id, velocity)` — the ball played over his own touchline
    /// under pressure, up the line: struck and booked as a clearance.
    PutOut(u32, Vector3<f32>),
    RushOut(u32),
    Shoot(ShootingEventContext),
    MovePlayer(u32, Vector3<f32>),
    /// `(player_id, apex_metres)` — take this player off the ground.
    ///
    /// A leap is normally requested by the state machine on the tick a
    /// player commits to an aerial action (see
    /// `PlayerMatchState::leap_apex`). The ball's own passes decide some
    /// aerial contests themselves — an interception plucked out of the
    /// air is the clearest — and they hold the players immutably, so they
    /// ask for the jump instead of performing it. Without this a defender
    /// took balls at head height standing perfectly still, which is the
    /// single most visible wrong thing in the 3D replay.
    Leap(u32, f32),
    StayInGoal(u32),
    MoveBall(u32, Vector3<f32>),
    CommunicateMessage(u32, &'static str),
    OfferSupport(u32),
    ClaimBall(u32),
    GainBall(u32),
    CaughtBall(u32),
    /// A foul, as the state that committed it states it. The dispatcher
    /// decides the whistle, the restart and the cards.
    CommitFoul(FoulCommitted),
    Offside(u32, Vector3<f32>), // (offside_player_id, position_for_free_kick)
    /// A booking with no foul behind it — time-wasting, dissent.
    Caution(u32, FoulSource),
    /// A keeper kept the ball in his hands past the referee's count.
    HeldTooLong(u32),
    /// A shot struck this man's arm; true when it was going in.
    Handball(u32, bool),
    /// The ball was just taken off this man (the first) by an opponent (the
    /// second).
    Dispossessed(u32, u32),
    /// This man's challenge is made; `Some` the kind he missed with.
    ChallengeSpent(u32, Option<ChallengeKind>),
    /// A keeper let through a shot he had saved. The shot goes on, and the
    /// error leading to it is his.
    Howler(u32),
    RequestHeading(u32, Vector3<f32>),
    RequestShot(u32, Vector3<f32>),
    RequestBallReceive(u32),
    TakeBall(u32),
}

#[cfg(feature = "match-logs")]
impl PlayerEvent {
    /// Index into the ball-relocation census's per-event table.
    ///
    /// Written out rather than derived from the discriminant so that
    /// adding a variant cannot silently renumber the existing rows — the
    /// labels live in
    /// [`teleport::EVENT_LABELS`](crate::r#match::engine::ball::ball::teleport::EVENT_LABELS)
    /// and the two lists have to agree.
    pub fn census_slot(&self) -> usize {
        match self {
            PlayerEvent::Goal(..) => 0,
            PlayerEvent::Assist(..) => 1,
            PlayerEvent::BallCollision(..) => 2,
            PlayerEvent::TacklingBall(..) => 3,
            PlayerEvent::BallOwnerChange(..) => 4,
            PlayerEvent::PassTo(..) => 5,
            PlayerEvent::ClearBall(..)
            | PlayerEvent::MiscuedClearance(..)
            | PlayerEvent::KnockDown(..)
            | PlayerEvent::PutOut(..) => 6,
            PlayerEvent::RushOut(..) => 7,
            PlayerEvent::Shoot(..) => 8,
            PlayerEvent::MovePlayer(..) => 9,
            PlayerEvent::Leap(..) => 10,
            PlayerEvent::StayInGoal(..) => 11,
            PlayerEvent::MoveBall(..) => 12,
            PlayerEvent::CommunicateMessage(..) => 13,
            PlayerEvent::OfferSupport(..) => 14,
            PlayerEvent::ClaimBall(..) => 15,
            PlayerEvent::GainBall(..) => 16,
            PlayerEvent::CaughtBall(..) => 17,
            PlayerEvent::CommitFoul(..) => 18,
            PlayerEvent::Offside(..) => 19,
            PlayerEvent::RequestHeading(..) => 20,
            PlayerEvent::RequestShot(..) => 21,
            PlayerEvent::RequestBallReceive(..) => 22,
            PlayerEvent::TakeBall(..) => 23,
            PlayerEvent::Caution(..) => 24,
            PlayerEvent::HeldTooLong(..) => 25,
            PlayerEvent::Handball(..) => 26,
            PlayerEvent::Dispossessed(..) => 27,
            PlayerEvent::Howler(..) => 28,
            PlayerEvent::ChallengeSpent(..) => 29,
        }
    }
}

/// Foul / advantage / direct free-kick wall logic. Groups the
/// behaviours that the dispatcher used to host as scattered statics:
/// card-probability computation, advantage window resolution, deferred
/// card application, and direct free-kick wall checks. All methods are
/// associated functions on the unit struct — no instance state — but
/// living here keeps the foul lifecycle in one cohesive place rather
/// than mixed into the broader `PlayerEventDispatcher`.
pub struct FoulResolver;

impl FoulResolver {
    /// Resolve any pending advantage: if the fouled team has lost
    /// possession inside the referee's window, whistle the foul back
    /// and award the restart. If the window expires (or the advantage
    /// materialised into a shot / deep entry), settle the card without
    /// stopping play. Called once per tick from the engine loop.
    pub fn tick_advantage(field: &mut MatchField, context: &mut MatchContext) {
        let adv = match context.pending_advantage {
            Some(a) => a,
            None => return,
        };
        let now = context.current_tick();
        let owner_team = field
            .ball
            .current_owner
            .and_then(|id| field.players.iter().find(|p| p.id == id))
            .map(|p| p.team_id);
        let possession_with_fouled = owner_team == Some(adv.fouled_team_id);

        // Possession lost inside the window → pull play back.
        if now < adv.expire_tick && !possession_with_fouled && owner_team.is_some() {
            context.pending_advantage = None;
            // Free-kick protection.
            if field.ball.current_owner.is_some() {
                field.ball.claim_cooldown = 150;
                field.ball.flags.in_flight_state = 150;
                field.ball.contested_claim_count = 0;
            }
            PlayerEventDispatcher::award_restart_for_foul(
                adv.fouler_id,
                adv.severity,
                adv.spot,
                field,
                context,
            );
            PlayerEventDispatcher::apply_card_decision(
                adv.fouler_id,
                adv.severity,
                adv.source,
                adv.yellow_prob,
                adv.red_prob,
                field,
                context,
            );
            return;
        }

        // Window expired (advantage played) → just settle the card,
        // play continues without restart.
        if now >= adv.expire_tick {
            context.pending_advantage = None;
            PlayerEventDispatcher::apply_card_decision(
                adv.fouler_id,
                adv.severity,
                adv.source,
                adv.yellow_prob,
                adv.red_prob,
                field,
                context,
            );
        }
    }

    /// Build the marginal-call context for the referee gate in
    /// `handle_commit_foul_event`. Folds severity into a contact
    /// magnitude, determines the contact location (penalty box vs
    /// clear vs normal contact), figures out which side is fouled for
    /// the home-bias check, and computes a match temperature from
    /// derby intensity plus the cumulative foul count.
    pub fn build_call_context(
        fouler_id: u32,
        severity: FoulSeverity,
        source: FoulSource,
        spot: Vector3<f32>,
        field: &MatchField,
        context: &MatchContext,
    ) -> FoulCallContext {
        // A man brought down on purpose is a foul nobody misses, however
        // light the contact.
        let location = if Self::contact_in_a_penalty_box(spot, field) {
            ContactLocation::PenaltyBox
        } else if severity != FoulSeverity::Normal || source == FoulSource::ProfessionalFoul {
            ContactLocation::ClearFoul
        } else {
            ContactLocation::Normal
        };
        let contact_severity = match severity {
            FoulSeverity::Normal => 0.25,
            FoulSeverity::Reckless => 0.65,
            FoulSeverity::Violent => 0.92,
        };
        let fouled_team_is_home = Self::fouled_side_is_home(fouler_id, field);
        // The deeper into a heated match, the more marginal contacts the
        // referee whistles. Caps at 0.7 from foul history so derby
        // intensity can still nudge it the rest of the way.
        let temp_from_fouls = (field
            .players
            .iter()
            .map(|p| p.fouls_committed as f32)
            .sum::<f32>()
            / 30.0)
            .clamp(0.0, 0.7);
        let match_temperature =
            (temp_from_fouls + context.environment.derby_intensity * 0.3).clamp(0.0, 1.0);
        FoulCallContext {
            contact_severity,
            match_temperature,
            fouled_team_is_home,
            location,
            deliberate: source == FoulSource::ProfessionalFoul,
        }
    }

    /// True if the ball is inside either team's penalty area at the
    /// moment of the foul — used by the marginal-call gate to bump
    /// strictness through `ContactLocation::PenaltyBox`.
    fn contact_in_a_penalty_box(spot: Vector3<f32>, field: &MatchField) -> bool {
        let field_w = field.size.width as f32;
        let field_h = field.size.height as f32;
        let scale = field_w / 105.0;
        let area_w = 40.32 * scale;
        let area_depth = 16.5 * scale;
        let y = spot.y;
        let x = spot.x;
        let in_y = y >= (field_h - area_w) * 0.5 && y <= (field_h + area_w) * 0.5;
        if !in_y {
            return false;
        }
        x <= area_depth || x >= field_w - area_depth
    }

    /// True if the side being fouled is the home team. Reads ball
    /// ownership; falls back to the fouler's opponent when the ball is
    /// loose at the moment of the contact.
    fn fouled_side_is_home(fouler_id: u32, field: &MatchField) -> bool {
        let owner_team = field
            .ball
            .current_owner
            .and_then(|id| field.players.iter().find(|p| p.id == id))
            .map(|p| p.team_id);
        if let Some(team) = owner_team {
            return team == field.home_team_id;
        }
        let fouler_team = field
            .players
            .iter()
            .find(|p| p.id == fouler_id)
            .map(|p| p.team_id);
        fouler_team != Some(field.home_team_id)
    }

    /// Roll a wall-block check for a direct free-kick shot: the man in the
    /// wall it hits, if it does. Beyond shooting range there is no wall.
    /// The wall's corridor from the ball toward goal: 7.5 to 11 m out, and
    /// within a couple of metres of the line.
    const WALL_NEAREST: f32 = 60.0;
    const WALL_FURTHEST: f32 = 90.0;
    const WALL_HALF_WIDTH: f32 = 20.0;

    pub fn wall_blocks_direct_fk(
        shooter_id: u32,
        field: &MatchField,
        context: &MatchContext,
        pre_distance: f32,
    ) -> Option<u32> {
        let band = FreeKickBand::from_distance(pre_distance);
        if matches!(band, FreeKickBand::Far) {
            return None;
        }
        // Wide angle: the goal's narrow visible-width drops as the
        // shooter drifts laterally. Approximate via the y-deviation
        // from goal centre vs. field height.
        let field_h = context.field_size.height as f32;
        let center_y = field_h * 0.5;
        let shooter_side = field
            .players
            .iter()
            .find(|p| p.id == shooter_id)
            .and_then(|p| p.side);
        let shooter_y = field
            .players
            .iter()
            .find(|p| p.id == shooter_id)
            .map(|p| p.position.y)
            .unwrap_or(center_y);
        let is_wide_angle = (shooter_y - center_y).abs() > field_h * 0.18;

        let wall_size = SetPieces::wall_size_for(band, is_wide_angle).clamp(2, 8);
        // The men actually standing on the line between ball and goal at
        // the restraining distance — not whoever happens to be nearest.
        let goal_x = match shooter_side {
            Some(PlayerSide::Left) => context.field_size.width as f32,
            _ => 0.0,
        };
        let goal = Vector3::new(goal_x, center_y, 0.0);
        let ball = field.ball.position;
        let to_goal = Vector3::new(goal.x - ball.x, goal.y - ball.y, 0.0);
        let reach = to_goal.norm();
        let dir = if reach > 0.0 {
            to_goal / reach
        } else {
            to_goal
        };
        let across = |p: &MatchPlayer| {
            let rel = Vector3::new(p.position.x - ball.x, p.position.y - ball.y, 0.0);
            let along = rel.dot(&dir);
            (along, (rel - dir * along).norm())
        };
        let wall: Vec<&MatchPlayer> = field
            .players
            .iter()
            .filter(|p| {
                p.id != shooter_id
                    && !p.off_pitch
                    && p.tactical_position.current_position.position_group()
                        != PlayerFieldPositionGroup::Goalkeeper
                    && p.side != shooter_side
            })
            .filter(|p| {
                let (along, off) = across(p);
                (Self::WALL_NEAREST..=Self::WALL_FURTHEST).contains(&along)
                    && off <= Self::WALL_HALF_WIDTH
            })
            .collect();
        let wall_n = (wall_size as usize).min(wall.len());
        if wall_n == 0 {
            return None;
        }
        let mut bravery_sum = 0.0;
        let mut positioning_sum = 0.0;
        for d in wall.iter().take(wall_n) {
            bravery_sum += d.skills.mental.bravery;
            positioning_sum += d.skills.mental.positioning;
        }
        let avg_bravery = (bravery_sum / wall_n as f32 / 20.0).clamp(0.0, 1.0);
        let avg_positioning = (positioning_sum / wall_n as f32 / 20.0).clamp(0.0, 1.0);

        // Taker error: 1.0 - finishing skill (proxy — the lower the
        // taker's finishing, the more often they hit the wall).
        let taker_error = field
            .players
            .iter()
            .find(|p| p.id == shooter_id)
            .map(|p| 1.0 - (p.skills.technical.finishing / 20.0).clamp(0.0, 1.0))
            .unwrap_or(0.5);

        let p = SetPieces::wall_block_prob(avg_positioning, avg_bravery, taker_error, band);
        if !context.rng.bernoulli(p) {
            return None;
        }
        wall.iter()
            .take(wall_n)
            .min_by(|a, b| across(a).1.total_cmp(&across(b).1))
            .map(|p| p.id)
    }
}

/// Which handler is about to write a velocity onto the ball.
///
/// All four share one reach rule — see
/// [`PlayerEventDispatcher::strike_in_reach`] — and this is what lets
/// the census, the console line and the guard itself name the same
/// thing. `PassTo` had a reach of its own (horizontal only), `Shoot` had
/// none at all, `MoveBall` borrowed the possession test and `ClearBall`
/// did not even carry a player id.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StrikeKind {
    Pass,
    Shot,
    Clearance,
    /// A dribbling touch — `MoveBall` sets a velocity as well as taking
    /// possession, so it is a strike as much as a grant.
    Carry,
}

impl StrikeKind {
    /// What the replay console says when one of these is refused, and
    /// the only place those words are written. See
    /// [`PlayerEventDispatcher::dispatch`], which prints them.
    pub fn refusal(self) -> &'static str {
        match self {
            StrikeKind::Pass => "the passer could not reach the ball",
            StrikeKind::Shot => "the shooter could not reach the ball",
            StrikeKind::Clearance => "the clearer could not reach the ball",
            StrikeKind::Carry => "he could not reach the ball to carry it",
        }
    }

    /// Row in [`strike_diag::Handler`](crate::r#match::engine::ball::ball::strike_diag::Handler).
    #[cfg(feature = "match-logs")]
    fn census_slot(self) -> usize {
        #[cfg(feature = "match-logs")]
        use crate::r#match::engine::ball::ball::strike_diag::Handler;
        match self {
            StrikeKind::Pass => Handler::PASS,
            StrikeKind::Shot => Handler::SHOOT,
            StrikeKind::Clearance => Handler::CLEAR,
            StrikeKind::Carry => Handler::MOVE,
        }
    }
}

pub struct PlayerEventDispatcher;

impl PlayerEventDispatcher {
    /// Handle one player event, and book whatever it did to the ball
    /// against the event's own name.
    ///
    /// The player layer runs after `Ball::update` in the same tick and
    /// writes the ball directly, so the ball's own per-stage census cannot
    /// see any of it — the whole-tick census books one `dispatch` row, and
    /// this is what splits that row by handler. See
    /// [`teleport`](crate::r#match::engine::ball::ball::teleport).
    ///
    /// # The console line is written HERE, after the handler has run
    ///
    /// `events/dispatcher.rs` used to record every `PlayerEvent` at
    /// EMISSION — before any handler's reach check — and the replay
    /// viewer's console (`recording/playback.rs`, `EventLog`) printed it
    /// as `Player: PassTo(...)`. A refused pass therefore still showed up
    /// as a pass, which is exactly the wrong thing for a defect reported
    /// as *"I see a ball pass event when the ball is flying"*: the
    /// console was corroborating an event that never happened.
    ///
    /// So the line is written from here, where the outcome is known. A
    /// pass in the console is a pass that was struck; a refusal says so
    /// and says why.
    pub fn dispatch(
        event: PlayerEvent,
        field: &mut MatchField,
        context: &mut MatchContext,
        match_data: &mut ResultMatchPositionData,
    ) -> Vec<Event> {
        #[cfg(feature = "match-logs")]
        let census = (
            event.census_slot(),
            field.ball.position,
            field.ball.velocity,
            field.ball.current_owner,
        );
        // `TakeBall` was never logged — it sets no ball state at all and
        // fires every tick for every chaser.
        let described = (context.logging_enabled && !matches!(event, PlayerEvent::TakeBall(_)))
            .then(|| format!("{:?}", event));
        let mut refusal: Option<&'static str> = None;
        let out = Self::dispatch_one(event, field, context, match_data, &mut refusal);
        if let Some(line) = described {
            let when = context.total_match_time;
            match_data.add_match_event(
                when,
                "player",
                match refusal {
                    Some(why) => format!("REFUSED {line} — {why}"),
                    None => line,
                },
            );
        }
        #[cfg(feature = "match-logs")]
        {
            #[cfg(feature = "match-logs")]
            use crate::r#match::engine::ball::ball::arrival_diag::ArrivalCensus;
            #[cfg(feature = "match-logs")]
            use crate::r#match::engine::ball::ball::strike_diag::GrantPath;
            #[cfg(feature = "match-logs")]
            use crate::r#match::engine::ball::ball::teleport::TeleportCensus;
            let (slot, before, velocity, owner) = census;
            TeleportCensus::note_event(
                slot,
                TeleportCensus::magnitude(before, field.ball.position),
            );
            // Whichever handler handed the ball over, it is booked from
            // where the ball was before the handler ran.
            if let Some(taker) = field.ball.current_owner.filter(|&id| Some(id) != owner)
                && field.ball.awaiting_restart.is_none()
                && let Some(man) = field.get_player(taker).map(|p| p.position)
            {
                field.ball.granted_at = field.ball.current_tick_cached;
                field.ball.arrival = Some(ArrivalCensus::open(
                    GrantPath::EVENT,
                    before,
                    velocity,
                    field.ball.last_step,
                    man,
                ));
            }
        }
        out
    }

    /// The dead-ball guards that stop any touch while the ball is in the
    /// net or waiting for a restart. Returns the console's refusal line
    /// when the event may not touch it.
    fn dead_ball_refusal(event: &PlayerEvent, field: &MatchField) -> Option<&'static str> {
        // The ball is in the net: the whistle has gone and nothing anybody
        // does with it counts.
        //
        // This is a one-tick window — `handle_goal_reset` freezes the world
        // at the end of the same tick the goal is scored in — but the events
        // queued during that tick are still waiting to be dispatched, and
        // several of them WRITE the ball: a keeper beaten on his line is
        // within `KICKABLE_DISTANCE` of a ball that has just crossed it, so a
        // pass or a clearance he asked for a moment earlier would drag it
        // straight back out of the goal. (The old engine hid this by
        // teleporting everybody into formation mid-dispatch, so the reach
        // check failed by accident.)
        //
        // Allow-list rather than deny-list: `Goal` and `Assist` ARE the goal
        // — they are queued by the goal handler itself and credit it — and
        // the rest are bookkeeping the goal does not invalidate.
        if field.ball.in_net.is_some() {
            let touches_the_ball = matches!(
                event,
                PlayerEvent::PassTo(_)
                    | PlayerEvent::Shoot(_)
                    | PlayerEvent::ClearBall(_, _)
                    | PlayerEvent::MiscuedClearance(_, _)
                    | PlayerEvent::KnockDown(_, _)
                    | PlayerEvent::PutOut(_, _)
                    | PlayerEvent::MoveBall(_, _)
                    | PlayerEvent::ClaimBall(_)
                    | PlayerEvent::GainBall(_)
                    | PlayerEvent::CaughtBall(_)
                    | PlayerEvent::TakeBall(_)
                    | PlayerEvent::TacklingBall(_)
                    | PlayerEvent::BallCollision(_)
                    | PlayerEvent::BallOwnerChange(_)
                    | PlayerEvent::RequestHeading(_, _)
                    | PlayerEvent::RequestShot(_, _)
                    | PlayerEvent::RequestBallReceive(_)
            );
            if touches_the_ball {
                return Some("the ball is in the net");
            }
        }

        // The ball is OUT OF PLAY, waiting for its restart taker to walk to
        // it. Nobody may touch it — see [`DeadBall`], which owns the whole
        // argument and the trace behind it.
        //
        // Same shape as the `in_net` guard above and for the same reason:
        // the ball's own update pins a dead ball and strips its owner every
        // tick, then returns, so the ONLY way one can move is a player
        // event dispatched afterwards. `secure_ball_for` snaps the ball to
        // the player's feet, so each of those is a visible 1-2 m jump and a
        // jump back on the next tick.
        //
        // `TakeBall` is deliberately not on the list: it sets no ball state
        // at all (`run_for_ball`), and it is how `tick_awaited_restart`
        // keeps sending the taker. It is still refused for everybody else,
        // because twenty-one players converging on a ball they may not
        // touch is the other half of the same artefact.
        let taker = field.ball.awaiting_restart.map(|r| r.taker_id)?;
        let touches_the_ball = matches!(
            event,
            PlayerEvent::PassTo(_)
                | PlayerEvent::Shoot(_)
                | PlayerEvent::ClearBall(_, _)
                | PlayerEvent::MiscuedClearance(_, _)
                | PlayerEvent::KnockDown(_, _)
                | PlayerEvent::PutOut(_, _)
                | PlayerEvent::MoveBall(_, _)
                | PlayerEvent::ClaimBall(_)
                | PlayerEvent::GainBall(_)
                | PlayerEvent::CaughtBall(_)
                | PlayerEvent::TacklingBall(_)
                | PlayerEvent::BallCollision(_)
                | PlayerEvent::BallOwnerChange(_)
                | PlayerEvent::RequestHeading(_, _)
                | PlayerEvent::RequestShot(_, _)
                | PlayerEvent::RequestBallReceive(_)
        ) || matches!(event, PlayerEvent::TakeBall(id) if *id != taker);
        if !touches_the_ball {
            return None;
        }
        // Counted BEFORE the arm is consulted, so `OF_DEAD_BALL=off`
        // reports the same pressure it then goes on to apply.
        #[cfg(feature = "match-logs")]
        {
            let from_goalkeeper = Self::actor_of(event).is_some_and(|id| {
                field
                    .players
                    .iter()
                    .any(|p| p.id == id && p.tactical_position.current_position.is_goalkeeper())
            });
            RestartCensus::note_dead_ball_event(from_goalkeeper);
        }
        DeadBall::armed().then_some("the ball is dead, waiting for its restart")
    }

    /// The pass strike and everything it books: reach, offside, pressure,
    /// cross classification, lane census and the ball's pass metadata.
    fn dispatch_pass_to(
        pass_event_model: PassingEventContext,
        field: &mut MatchField,
        context: &mut MatchContext,
        match_data: &mut ResultMatchPositionData,
        refusal: &mut Option<&'static str>,
        remaining_events: &mut Vec<Event>,
    ) {
        #[cfg(feature = "match-logs")]
        GoalKickCensus::note_intent(
            &mut field.ball.goal_kick_track,
            pass_event_model.from_player_id,
            GoalKickRelease::intent_of(pass_event_model.reason),
        );
        // You can only kick a ball you can reach — across the
        // grass, and up the vertical axis. Without the first, a
        // player in a passing state rewrote the ball's velocity
        // from anywhere on the pitch (see `KICKABLE_DISTANCE`);
        // without the second, a Running-state midfielder passed
        // it off the top of his own head. Ownership isn't
        // required: a first-time pass off a ball arriving at your
        // feet is legal, and the ball settles to its owner
        // anyway, so reach covers both.
        if !Self::strike_in_reach(
            StrikeKind::Pass,
            pass_event_model.from_player_id,
            false,
            field,
            context.current_tick(),
        ) {
            *refusal = Some(StrikeKind::Pass.refusal());
            return;
        }
        if Self::offside_on_strike(
            pass_event_model.from_player_id,
            field,
            context,
            remaining_events,
        ) {
            return;
        }
        #[cfg(feature = "match-logs")]
        context
            .forward_census
            .borrow_mut()
            .note_pass_struck(pass_event_model.from_player_id);
        let snapshot = Self::prepare_pass_snapshot(&pass_event_model, field, context, match_data);
        let passer_id = pass_event_model.from_player_id;
        let pass_target = pass_event_model.pass_target;
        let (passer_position, passer_side, passer_team) = field
            .get_player(passer_id)
            .map(|p| (p.position, p.side, p.team_id))
            .unwrap_or((Vector3::zeros(), None, 0));
        // ── Pressure producer ─────────────────────────────────
        // Opponents within the pressing radius (~8u) of the
        // passer at emit time are credited with a pressure
        // event. Per-player cooldown prevents a single
        // shadowing defender from generating one pressure per
        // tick across a multi-second press burst. Pressers are
        // stashed on the ball so the interception handler can
        // promote them to "successful pressure" if the same
        // pass is intercepted within the response window.
        Self::credit_pressures_on_pass(passer_id, passer_position, passer_team, field, context);
        let shape = Self::strike_pass_shape(
            pass_event_model,
            passer_position,
            passer_side,
            pass_target,
            field,
            context,
        );
        let declared_cross = shape.declared_cross;
        let was_cross = shape.was_cross;
        let booked_cross = shape.booked_cross;
        #[cfg(feature = "match-logs")]
        DeliveryCensus::on_strike(
            field,
            context,
            passer_id,
            declared_cross,
            booked_cross,
            shape.lofted,
            pass_target,
        );
        // A modelled cross arms the open-play aerial contest: the
        // delivery is aimed at a patch of the box, so it must be
        // contestable rather than reserved for one named receiver
        // (see `resolve_cross_contest`). Ground deliveries resolve
        // through the normal reception path and stay disarmed.
        field.ball.cross_contest_resolved =
            !declared_cross.map(|ct| ct.is_lofted()).unwrap_or(false);
        field.ball.pending_cross_type = declared_cross;
        // Who closed the crosser, in which state, and whether he
        // stood on the delivery's line — `CrossPriceCensus`.
        #[cfg(feature = "match-logs")]
        Self::note_cross_price(
            field,
            context,
            passer_id,
            passer_position,
            passer_team,
            pass_target,
            declared_cross,
            passer_side,
        );
        Self::apply_pass_metadata(
            field,
            context,
            passer_id,
            passer_position,
            passer_team,
            pass_target,
            was_cross,
            booked_cross,
            declared_cross,
            snapshot,
        );
    }

    /// Build the offside snapshot and record the pass intent on the
    /// match sheet.
    fn prepare_pass_snapshot(
        pass_event_model: &PassingEventContext,
        field: &MatchField,
        context: &mut MatchContext,
        match_data: &mut ResultMatchPositionData,
    ) -> Option<OffsideSnapshot> {
        // Build (but don't yet fire) the offside snapshot. The
        // resolver fires only when the receiver becomes active —
        // touches the ball, claims, or actively challenges. This
        // matches how offside is judged in real football: the
        // referee waits to see if the receiver gets involved
        // before raising the flag.
        //
        // Set-piece restarts (goal kicks, corners, throw-ins)
        // are exempt by rule. Normal goalkeeper open-play passes
        // are NOT exempt — the previous "exempt all GK passes"
        // shortcut hid genuine offsides on long GK clearances.
        let snapshot = Self::build_offside_snapshot(
            pass_event_model.from_player_id,
            field.ball.pass_origin_restart,
            field,
            context.current_tick(),
        );
        Self::note_offside_trap(
            pass_event_model.from_player_id,
            pass_event_model.to_player_id,
            snapshot.as_ref(),
            field,
            context,
        );
        if match_data.is_tracking_events() {
            match_data.add_pass_event(
                context.total_match_time,
                pass_event_model.from_player_id,
                pass_event_model.to_player_id,
            );
        }
        snapshot
    }

    /// Strike the pass and classify its shape as the cross bookkeeping
    /// reads it.
    fn strike_pass_shape(
        pass_event_model: PassingEventContext,
        passer_position: Vector3<f32>,
        passer_side: Option<PlayerSide>,
        pass_target: Vector3<f32>,
        field: &mut MatchField,
        context: &MatchContext,
    ) -> PassShape {
        // A delivery the crossing model built declares itself. Any
        // OTHER pass is still geometry-classified at emit time —
        // passer in a wide channel delivering toward the box — so
        // it picks up the dedicated crossing-skill error term (a
        // low-crossing player's cross sails harder off-target than
        // their open-play pass would).
        let declared_cross = pass_event_model.cross_type;
        let was_cross = declared_cross.is_some()
            || passer_side.is_some_and(|side| {
                CrossModel::is_cross(passer_position, pass_target, side, context)
            });
        let lofted = Self::handle_pass_to_event(pass_event_model, field, context, was_cross);
        // **Booked** as a cross by what it is, once its shape is known:
        // a delivery the model built, a corner, or a ball lofted — or
        // driven or pulled back — into the box from wide. The flag
        // above stays what the strike and the keeper read.
        let booked_cross = if MatchContext::cross_booking_off() {
            was_cross
        } else {
            declared_cross.is_some()
                || passer_side.is_some_and(|side| {
                    CrossModel::books_as_cross(passer_position, pass_target, lofted, side, context)
                })
        };
        PassShape {
            declared_cross,
            was_cross,
            booked_cross,
            lofted,
        }
    }

    /// Tag the struck pass on the ball: passer window, lane census, cross
    /// booking, offside snapshot and the restart origin that survives the
    /// kick.
    #[allow(clippy::too_many_arguments)]
    fn apply_pass_metadata(
        field: &mut MatchField,
        context: &MatchContext,
        passer_id: u32,
        passer_position: Vector3<f32>,
        passer_team: u32,
        pass_target: Vector3<f32>,
        was_cross: bool,
        booked_cross: bool,
        declared_cross: Option<CrossType>,
        snapshot: Option<OffsideSnapshot>,
    ) {
        // Tag the ball with the passer for pass-accuracy
        // accounting. Lives for a short window (150 ticks)
        // and is cleared on opponent touch — see ball.rs
        // `pending_pass_passer` docs.
        #[cfg(feature = "match-logs")]
        {
            #[cfg(feature = "match-logs")]
            use crate::r#match::engine::ball::ball::ownership::reception_diag;
            reception_diag::EMITTED.fetch_add(1, Ordering::Relaxed);
            if field.ball.pending_pass_passer.is_some() {
                reception_diag::SUPERSEDED.fetch_add(1, Ordering::Relaxed);
            }
        }
        field.ball.pending_pass_passer = Some(passer_id);
        field.ball.pending_pass_set_tick = context.current_tick();
        #[cfg(feature = "match-logs")]
        Self::note_pass_lane(
            field,
            context,
            passer_id,
            passer_position,
            passer_team,
            pass_target,
            was_cross,
        );
        let _ = declared_cross;
        field.ball.pending_pass_origin = Some(passer_position);
        field.ball.pending_pass_target = Some(pass_target);
        field.ball.pending_pass_was_cross = was_cross;
        if booked_cross {
            if let Some(passer) = field.get_player_mut(passer_id) {
                passer.statistics.add_cross_attempt();
            }
            if !MatchContext::cross_booking_off() {
                field.ball.on_cross_struck(passer_id, passer_team);
            }
        }
        field.ball.offside_snapshot = snapshot;
        // After the kick, restart context decays back to OpenPlay —
        // EXCEPT a corner cross, which keeps its Corner origin through
        // the flight. That keeps the pushed-up centre-backs in
        // AttackingCorner (is_team_attacking_corner) and lets the
        // discrete corner aerial contest fire on the in-flight
        // delivery (engine `resolve_corner_contest`); the origin
        // decays to OpenPlay on the next touch / interception as usual.
        if !(was_cross && field.ball.pass_origin_restart == PassOriginRestart::Corner) {
            field.ball.pass_origin_restart = PassOriginRestart::OpenPlay;
        }
    }

    /// The crosser's closest marker, the state he was in and whether he
    /// stood on the delivery's line. Diagnostic only.
    #[cfg(feature = "match-logs")]
    fn note_cross_price(
        field: &MatchField,
        context: &MatchContext,
        passer_id: u32,
        passer_position: Vector3<f32>,
        passer_team: u32,
        pass_target: Vector3<f32>,
        declared_cross: Option<CrossType>,
        passer_side: Option<PlayerSide>,
    ) {
        if let Some(cross_type) = declared_cross
            && field.ball.pass_origin_restart == PassOriginRestart::OpenPlay
            && field.get_player(passer_id).is_some()
            && let Some(side) = passer_side
        {
            #[cfg(feature = "match-logs")]
            use crate::r#match::engine::ball::ball::block_diag::CrossPriceCensus;
            use crate::r#match::engine::ball::ball::contest::pass_block::{PassBlock, StrikeLine};
            let minute = sc::minute_from_ticks(context.current_tick());
            let across = Vector3::new(
                pass_target.x - passer_position.x,
                pass_target.y - passer_position.y,
                0.0,
            );
            if let Some(direction) = across.try_normalize(1.0e-4) {
                let (pace, lift) = cross_type.launch(across.norm(), &context.conditions);
                let line = StrikeLine {
                    from: passer_position,
                    direction,
                    pace,
                    lift,
                    delivery: PassBlock::technique(
                        field.get_player(passer_id).expect("checked above"),
                        minute,
                        true,
                    ),
                    defending_side: side.opposite(),
                };
                let field_width = context.field_size.width as f32;
                let closer = field
                    .players
                    .iter()
                    .filter(|p| {
                        p.team_id != passer_team
                            && !p.tactical_position.current_position.is_goalkeeper()
                    })
                    .map(|p| (p, (p.position - passer_position).magnitude()))
                    .filter(|(_, gap)| *gap < CrossPriceCensus::CLOSER_RADIUS)
                    .min_by(|a, b| a.1.total_cmp(&b.1));
                match closer {
                    Some((p, _)) => {
                        let on_line = PassBlock::reaches(&line, p.position, field_width);
                        CrossPriceCensus::note_strike(p.state.compact_id() as usize, on_line);
                    }
                    None => CrossPriceCensus::note_strike(CrossPriceCensus::NO_CLOSER, false),
                }
            }
        }
    }

    /// The lane census at the strike: who could intercept, and how the
    /// block price puts the passer's state on this exact pass.
    #[cfg(feature = "match-logs")]
    fn note_pass_lane(
        field: &mut MatchField,
        context: &MatchContext,
        passer_id: u32,
        passer_position: Vector3<f32>,
        passer_team: u32,
        pass_target: Vector3<f32>,
        was_cross: bool,
    ) {
        use crate::r#match::engine::ball::ball::CONTROL_DISTANCE;
        use crate::r#match::engine::ball::ball::contest::interception::InterceptionContest;
        let lane = pass_target - passer_position;
        let length = (lane.x * lane.x + lane.y * lane.y).sqrt().max(1.0e-3);
        let (dx, dy) = (lane.x / length, lane.y / length);
        // The passer's own pricing of this lane, as
        // `PassEvaluator::calculate_interception_risk` does it.
        let minute = sc::minute_from_ticks(context.current_tick());
        let pace = Ball::pass_pace(length, &context.conditions);
        let delivery = field
            .get_player(passer_id)
            .map_or(0.5, |p| sc::passing_execution(p, minute));
        let mut risk = 0.0_f32;
        let mut at_strike: Vec<(u32, f32)> = Vec::new();
        for p in field.players.iter().filter(|p| p.team_id != passer_team) {
            let ox = p.position.x - passer_position.x;
            let oy = p.position.y - passer_position.y;
            let along = ox * dx + oy * dy;
            let perp = if along > 0.0 && along < length {
                (ox - along * dx).hypot(oy - along * dy)
            } else {
                f32::MAX
            };
            at_strike.push((p.id, perp));
            if along <= 0.0 || along >= length - CONTROL_DISTANCE {
                continue;
            }
            let read = sc::interception(p, minute);
            let arrives = along / pace;
            let miss = InterceptionContest::closing_miss(
                perp,
                arrives,
                read,
                p.max_speed_with_condition_cached(),
            );
            if miss < InterceptionContest::REACH {
                risk = risk.max(InterceptionContest::chance(
                    miss,
                    pace,
                    arrives,
                    0.0,
                    read,
                    delivery,
                    InterceptionContest::is_set_for_it(perp),
                ));
            }
        }
        let mut census = LaneCensus::open(passer_team, risk);
        for (id, perp) in at_strike {
            census.note_at_strike(id, perp);
        }
        field.ball.lane_census = Some(census);
        // The block price the striker's lane price puts on this
        // exact pass, and the state he struck it from.
        if let Some(passer) = field.get_player(passer_id)
            && let Some(side) = passer.side
        {
            use crate::r#match::MatchPlayerLite;
            #[cfg(feature = "match-logs")]
            use crate::r#match::engine::ball::ball::block_diag::StrikeOrigin;
            use crate::r#match::engine::ball::ball::contest::pass_block::{PassBlock, StrikeLine};
            let line = StrikeLine {
                from: passer_position,
                direction: Vector3::new(dx, dy, 0.0),
                pace,
                lift: 0.0,
                delivery: PassBlock::technique(passer, minute, was_cross),
                defending_side: side.opposite(),
            };
            let field_width = context.field_size.width as f32;
            let price = field
                .players
                .iter()
                .filter(|p| p.team_id != passer_team)
                .map(|p| {
                    let lite = MatchPlayerLite {
                        id: p.id,
                        position: p.position,
                        tactical_positions: p.tactical_position.current_position,
                    };
                    PassBlock::priced(&line, &lite, p, minute, field_width)
                })
                .fold(0.0_f32, f32::max);
            field.ball.strike_origin = Some(StrikeOrigin::pass(
                passer.state.compact_id() as usize,
                price,
            ));
        }
    }

    /// The shot strike: reach, offside, key-pass linking, the giveaway
    /// and failed-claim ledgers, then the shot itself.
    fn dispatch_shoot(
        shoot_event_model: ShootingEventContext,
        field: &mut MatchField,
        context: &mut MatchContext,
        match_data: &mut ResultMatchPositionData,
        refusal: &mut Option<&'static str>,
        _remaining_events: &mut Vec<Event>,
    ) {
        // **The guard this handler never had.** `PassTo` has
        // carried a reach check for a long time and `Shoot` had
        // none at all — any player in a shooting state rewrote
        // the ball's velocity from wherever he stood, at whatever
        // height the ball was, including out of the air over his
        // own head. Everything below this line credits a shot, so
        // it has to come first.
        if !Self::strike_in_reach(
            StrikeKind::Shot,
            shoot_event_model.from_player_id,
            // The shot says what it is: a header is a header
            // whatever state the emitter has already moved on to.
            shoot_event_model.shot_type == ShotType::Header,
            field,
            context.current_tick(),
        ) {
            *refusal = Some(StrikeKind::Shot.refusal());
            return;
        }
        if Self::offside_on_strike(
            shoot_event_model.from_player_id,
            field,
            context,
            _remaining_events,
        ) {
            return;
        }
        // Capture field dimensions up-front so the log block
        // below (which runs under &Player borrow) doesn't try
        // to re-borrow field.size. Feature-gated so the capture
        // compiles away when logs are off.
        #[cfg(feature = "match-logs")]
        let field_w = field.size.width as f32;
        #[cfg(feature = "match-logs")]
        let field_h = field.size.height as f32;

        // Record shot at team level for cooldown. Log reason +
        // source context only when `match-logs` feature is
        // enabled (see `core/src/match/logs.rs`).
        if let Some(player) = field.get_player(shoot_event_model.from_player_id) {
            let team_id = player.team_id;
            let tick = context.current_tick();
            #[cfg(feature = "match-logs")]
            {
                let pos = player.position;
                let goal_dist = if let Some(side) = player.side {
                    let goal_x = match side {
                        PlayerSide::Left => field_w,
                        PlayerSide::Right => 0.0,
                    };
                    let goal_y = field_h / 2.0;
                    ((pos.x - goal_x).powi(2) + (pos.y - goal_y).powi(2)).sqrt()
                } else {
                    0.0
                };
                let pos_tag = match player.tactical_position.current_position.position_group() {
                    PlayerFieldPositionGroup::Goalkeeper => "GK",
                    PlayerFieldPositionGroup::Defender => "DEF",
                    PlayerFieldPositionGroup::Midfielder => "MID",
                    PlayerFieldPositionGroup::Forward => "FWD",
                };
                match_log_info!(
                    "SHOT team={} pos={} player={} state={} reason={} dist={:.1} tick={}",
                    team_id,
                    pos_tag,
                    shoot_event_model.from_player_id,
                    player.state,
                    shoot_event_model.reason,
                    goal_dist,
                    tick
                );
            }
            context.coach_for_team_mut(team_id).record_shot(tick);
        }
        if let Some(player) = field.get_player_mut(shoot_event_model.from_player_id) {
            player.pending_shot_reason = None;
        }
        let shooter_id = shoot_event_model.from_player_id;
        let now_tick = context.current_tick();
        let shooter_team = field.get_player(shooter_id).map(|p| p.team_id);
        let direct_assister_id = Self::credit_key_pass(shooter_id, shooter_team, field, context);
        Self::charge_giveaway_on_shot(shooter_team, now_tick, field, context);
        Self::charge_failed_claim_to_shot(shooter_team, now_tick, field, context);
        Self::handle_shoot_event(
            shoot_event_model,
            field,
            context,
            match_data,
            direct_assister_id,
        );
    }

    /// Opta's key pass: the last completed pass before a shot, with no
    /// time window beyond one possession phase. Returns the direct
    /// assister when the link credits.
    fn credit_key_pass(
        shooter_id: u32,
        shooter_team: Option<u32>,
        field: &mut MatchField,
        context: &MatchContext,
    ) -> Option<u32> {
        // ── Key-pass linking ──────────────────────────────────
        // The shooter just received a completed pass within the
        // key-pass window — the passer earns a key pass. Reads
        // `last_completed_pass_*` (populated by
        // `credit_completed_pass` when the receiver claimed the
        // ball) rather than `pending_pass_*` (which the
        // completion path already cleared). Without the
        // separate snapshot the receive-then-shoot sequence
        // would silently drop the assist link.
        //
        // To avoid double-credit when the same passer also
        // appears as `pending_pass_passer` (can happen if the
        // shooter intercepted a NEW outgoing pass and shot in
        // the same tick), null `last_completed_pass_*` after
        // crediting.
        //
        // Capture the direct assister BEFORE clearing — the xG
        // buildup distribution in `handle_shoot_event` needs it
        // to exclude the assister from buildup credit. Without
        // this snapshot, the clear below races the buildup read.
        let now_tick = context.current_tick();
        // Opta's key-pass definition has NO time window: it is simply
        // the last pass before a shot. A 3s cap excluded every
        // receive-turn-carry-shoot sequence — the engine's
        // dominant chance shape — so only ~1.2 key passes per
        // TEAM were tagged against a real ~9, starving the
        // creative credit that keeps forwards and midfielders in
        // their rating bands. 12s still bounds it to one
        // possession phase; the possession-change nulls below do
        // the real work.
        const KEY_PASS_WINDOW_TICKS: u64 = 1200;
        let mut direct_assister_id: Option<u32> = None;
        #[cfg(feature = "match-logs")]
        {
            key_pass_diag::SHOTS.fetch_add(1, Ordering::Relaxed);
            if field.ball.last_completed_pass_receiver_id.is_none() {
                key_pass_diag::NO_LINK.fetch_add(1, Ordering::Relaxed);
            }
            // How the shooter came by the ball. The key-pass
            // counter says a pass DIDN'T feed this shot; this
            // says what did instead.
            key_pass_diag::SUPPLY[field.ball.possession_source.index()]
                .fetch_add(1, Ordering::Relaxed);
        }
        if let (Some(passer_id), Some(receiver_id)) = (
            field.ball.last_completed_pass_passer_id,
            field.ball.last_completed_pass_receiver_id,
        ) {
            let elapsed = now_tick.saturating_sub(field.ball.last_completed_pass_tick);
            let in_window = elapsed <= KEY_PASS_WINDOW_TICKS;
            let receiver_is_shooter = receiver_id == shooter_id;
            let passer_not_shooter = passer_id != shooter_id;
            let passer_team = field.get_player(passer_id).map(|p| p.team_id);
            let same_team = passer_team.is_some() && passer_team == shooter_team;
            if in_window && receiver_is_shooter && passer_not_shooter && same_team {
                if let Some(passer) = field.get_player_mut(passer_id) {
                    passer.statistics.add_key_pass();
                }
                direct_assister_id = Some(passer_id);
                #[cfg(feature = "match-logs")]
                key_pass_diag::CREDITED.fetch_add(1, Ordering::Relaxed);
            }
            #[cfg(feature = "match-logs")]
            {
                if !receiver_is_shooter {
                    key_pass_diag::WRONG_RECEIVER.fetch_add(1, Ordering::Relaxed);
                } else if !in_window {
                    key_pass_diag::STALE_WINDOW.fetch_add(1, Ordering::Relaxed);
                }
            }
            // Single-credit guarantee: even if the shot resolves
            // into a goal that fires another event, the link is
            // gone after the first read. Only clear on a SUCCESSFUL
            // credit — clearing after a failed test meant one
            // rebound or blocked effort destroyed the link for the
            // genuine next attempt in the same phase.
            if direct_assister_id.is_some() {
                field.ball.last_completed_pass_passer_id = None;
                field.ball.last_completed_pass_receiver_id = None;
            }
        }
        direct_assister_id
    }

    /// A keeper who has just flapped a cross is charged the moment the
    /// attacking side gets a shot away from it. Held on the ball (not
    /// promoted into the error lanes) so the rating bills this incident
    /// exactly once.
    fn charge_failed_claim_to_shot(
        shooter_team: Option<u32>,
        now_tick: u64,
        field: &mut MatchField,
        context: &mut MatchContext,
    ) {
        // ── Failed claim leading to shot ──────────────────────
        const FAILED_CLAIM_WINDOW_TICKS: u64 = 600; // ~6s
        if let Some(gk_id) = field.ball.pending_failed_claim_gk_id {
            #[cfg(feature = "match-logs")]
            gk_claim_diag::FLAP_SHOTS_SEEN.fetch_add(1, Ordering::Relaxed);
            let in_window = now_tick.saturating_sub(field.ball.pending_failed_claim_tick)
                <= FAILED_CLAIM_WINDOW_TICKS;
            let gk_team = field.get_player(gk_id).map(|p| p.team_id);
            if in_window && gk_team.is_some() && gk_team != shooter_team {
                if !field.ball.pending_failed_claim_charged {
                    if let Some(gk) = field.get_player_mut(gk_id) {
                        gk.statistics.note_gk_failed_claim_to_shot();
                    }
                    context.psychology.record_negative(
                        gk_id,
                        NegativeEvent::ErrorLeadingToShot,
                        now_tick,
                    );
                    #[cfg(feature = "match-logs")]
                    gk_claim_diag::FLAP_TO_SHOT.fetch_add(1, Ordering::Relaxed);
                    field.ball.pending_failed_claim_charged = true;
                }
            } else {
                #[cfg(feature = "match-logs")]
                gk_claim_diag::FLAP_DROPPED.fetch_add(1, Ordering::Relaxed);
                field.ball.pending_failed_claim_gk_id = None;
                field.ball.pending_failed_claim_charged = false;
            }
        }
    }

    /// A man who was offside when a team-mate last played the ball plays
    /// it now without ever having had it — a header, a volley, a touch on.
    /// The flag goes up instead of the strike. A man who owns the ball was
    /// judged when he gained it.
    fn offside_on_strike(
        striker_id: u32,
        field: &mut MatchField,
        context: &MatchContext,
        remaining_events: &mut Vec<Event>,
    ) -> bool {
        if field.ball.current_owner == Some(striker_id) {
            return false;
        }
        let mut flagged = EventCollection::with_capacity(2);
        if !field
            .ball
            .flag_offside_striker(context, &field.players, striker_id, &mut flagged)
        {
            return false;
        }
        remaining_events.extend(flagged.drain());
        true
    }

    /// **The one reach guard every strike goes through.**
    ///
    /// XY within `KICKABLE_DISTANCE`, and the ball no higher than what he
    /// is striking it with: a boot reaches [`AerialReach::VOLLEY`]; a
    /// state that has declared itself aerial reaches his jumping ceiling.
    /// See [`PlayerReach::can_strike`] and
    /// [`PlayerState::strikes_in_the_air`].
    ///
    /// A refusal is not a deadlock. Nothing here starts a timer and
    /// nothing schedules a retry: the state asks again next tick, and the
    /// ball is half a metre lower because gravity has had it for 10 ms.
    /// The half second a controlled ball takes to come off the chest and
    /// reach the feet falls out of the physics rather than being written
    /// down anywhere. `strike_diag` counts every refusal against the
    /// ticks the same player then took to strike for real, which is the
    /// proof rather than the claim.
    ///
    /// `kind` and `tick` are read by the census alone, so both are unused
    /// with `match-logs` off — the guard itself is the same rule either
    /// way, which is the point of taking them here rather than counting
    /// at four call sites.
    #[cfg_attr(not(feature = "match-logs"), allow(unused_variables))]
    fn strike_in_reach(
        kind: StrikeKind,
        striker_id: u32,
        declared_aerial: bool,
        field: &MatchField,
        tick: u64,
    ) -> bool {
        let Some(player) = field.players.iter().find(|p| p.id == striker_id) else {
            return false;
        };
        // Three ways a strike declares itself aerial, and the strike's own
        // word comes first: a `Shoot` carries `ShotType::Header`, which
        // says so outright and needs no inference. Otherwise it is the man
        // — the state he is in, the heading state he left on this very
        // tick, or both feet off the ground
        // ([`MatchPlayer::is_striking_in_the_air`]) — or the winner of a
        // decided aerial contest, whose heading state is applied on the
        // tick the delivery arrives and so may not be up yet.
        let aerial = declared_aerial
            || player.is_striking_in_the_air()
            || field.ball.pending_aerial_strike == Some(striker_id);
        // A keeper's fist reaches what his claim committed him to.
        let reached = if player.state == PlayerState::Goalkeeper(GoalkeeperState::Punching) {
            KeeperAerialClaim::within_reach(player, field.ball.position)
        } else {
            PlayerReach::can_strike(&field.ball, player, aerial)
        };
        #[cfg(feature = "match-logs")]
        if reached {
            #[cfg(feature = "match-logs")]
            use crate::r#match::engine::ball::ball::strike_diag::StrikeCensus;
            let keeper = player.tactical_position.current_position.is_goalkeeper();
            StrikeCensus::note_strike(kind.census_slot(), field.ball.position.z, aerial, keeper);
            StrikeCensus::note_restrike(striker_id, tick);
        } else {
            #[cfg(feature = "match-logs")]
            use crate::r#match::engine::ball::ball::ownership::reception_diag;
            #[cfg(feature = "match-logs")]
            use crate::r#match::engine::ball::ball::strike_diag::StrikeCensus;
            reception_diag::OUT_OF_REACH.fetch_add(1, Ordering::Relaxed);
            StrikeCensus::note_refusal(kind.census_slot(), striker_id, tick);
        }
        reached
    }

    /// The four ball-away events share one strike path; classified here
    /// so the dispatcher can route them before the main event table.
    fn is_clearance_event(event: &PlayerEvent) -> bool {
        matches!(
            event,
            PlayerEvent::ClearBall(_, _)
                | PlayerEvent::MiscuedClearance(_, _)
                | PlayerEvent::KnockDown(_, _)
                | PlayerEvent::PutOut(_, _)
        )
    }

    fn dispatch_one(
        event: PlayerEvent,
        field: &mut MatchField,
        context: &mut MatchContext,
        match_data: &mut ResultMatchPositionData,
        refusal: &mut Option<&'static str>,
    ) -> Vec<Event> {
        let mut remaining_events = Vec::new();
        if context.logging_enabled {
            match event {
                PlayerEvent::TakeBall(_) | PlayerEvent::ClaimBall(_) => {}
                _ => debug!("Player event: {:?}, tick = {}", event, context.time.time),
            }
        }
        if let Some(why) = Self::dead_ball_refusal(&event, field) {
            *refusal = Some(why);
            return remaining_events;
        }
        if Self::is_clearance_event(&event) {
            Self::dispatch_clearance_event(event, field, context, refusal, &mut remaining_events);
            return remaining_events;
        }
        match event {
            PlayerEvent::PassTo(model) => {
                Self::dispatch_pass_to(
                    model,
                    field,
                    context,
                    match_data,
                    refusal,
                    &mut remaining_events,
                );
            }
            PlayerEvent::Shoot(model) => {
                Self::dispatch_shoot(
                    model,
                    field,
                    context,
                    match_data,
                    refusal,
                    &mut remaining_events,
                );
            }
            PlayerEvent::Goal(id, auto) => Self::handle_goal_event(id, auto, field, context),
            PlayerEvent::Assist(id) => Self::handle_assist_event(id, field, context),
            PlayerEvent::BallCollision(id) => Self::handle_ball_collision_event(id, field),
            PlayerEvent::TacklingBall(id) => {
                Self::record_team_possession_if_switch(id, field, context);
                Self::handle_tackling_ball_event(id, field, context);
            }
            PlayerEvent::BallOwnerChange(id) => {
                Self::handle_ball_owner_change_event(id, field, context)
            }
            PlayerEvent::ClaimBall(id) => Self::dispatch_claim_ball(id, field, context),
            PlayerEvent::MoveBall(id, velocity) => {
                if !Self::dispatch_move_ball(id, velocity, field, context) {
                    *refusal = Some(StrikeKind::Carry.refusal());
                    return remaining_events;
                }
            }
            PlayerEvent::GainBall(id) => Self::handle_gain_ball_event(id, field, context),
            PlayerEvent::CaughtBall(id) => Self::handle_caught_ball_event(id, field, context),
            PlayerEvent::MovePlayer(id, position) => {
                Self::handle_move_player_event(id, position, field)
            }
            PlayerEvent::Leap(id, apex) => Self::handle_leap_event(id, apex, field),
            PlayerEvent::ChallengeSpent(id, missed) => {
                if let Some(player) = field.get_player_mut(id) {
                    player.on_challenge_spent(missed);
                }
            }
            PlayerEvent::Dispossessed(id, taker) => {
                Self::dispatch_dispossessed(id, taker, field, context)
            }
            PlayerEvent::Howler(id) => {
                if !Self::handle_howler(id, field, context) {
                    return remaining_events;
                }
            }
            PlayerEvent::TakeBall(id) => Self::handle_take_ball_event(id, field),
            PlayerEvent::RequestBallReceive(id) => {
                Self::handle_request_ball_receive(id, field, context)
            }
            PlayerEvent::CommitFoul(foul) => Self::handle_commit_foul_event(foul, field, context),
            PlayerEvent::Offside(id, _) => Self::handle_offside_event(id, field),
            PlayerEvent::Handball(id, goal_bound) => {
                Self::whistle_handball(id, goal_bound, field, context)
            }
            PlayerEvent::HeldTooLong(id) => {
                Self::dispatch_held_too_long(id, field, context, &mut remaining_events)
            }
            PlayerEvent::Caution(id, source) => Self::dispatch_caution(id, source, field, context),
            _ => {} // Ignore unsupported events
        }
        remaining_events
    }

    /// A dispossession records the change and credits the taker in one
    /// place.
    fn dispatch_dispossessed(
        player_id: u32,
        taker: u32,
        field: &mut MatchField,
        context: &mut MatchContext,
    ) {
        field.on_dispossessed(player_id, context.current_tick());
        Self::credit_take(taker, Some(player_id), field, context);
    }

    /// A booking that came from outside a foul challenge still runs the
    /// normal card path.
    fn dispatch_caution(
        player_id: u32,
        source: FoulSource,
        field: &mut MatchField,
        context: &mut MatchContext,
    ) {
        Self::apply_card_decision(
            player_id,
            FoulSeverity::Normal,
            source,
            1.0,
            0.0,
            field,
            context,
        );
    }

    /// A clearance-family event, unpacked into the shared strike path.
    #[cfg_attr(not(feature = "match-logs"), allow(unused_variables))]
    fn dispatch_clearance_event(
        event: PlayerEvent,
        field: &mut MatchField,
        context: &mut MatchContext,
        refusal: &mut Option<&'static str>,
        remaining_events: &mut Vec<Event>,
    ) {
        let (clearer_id, velocity, miscued, credited, put_out, goal_kick_intent) = match event {
            PlayerEvent::ClearBall(id, velocity) => (id, velocity, false, true, false, true),
            PlayerEvent::MiscuedClearance(id, velocity) => (id, velocity, true, true, false, false),
            PlayerEvent::KnockDown(id, velocity) => (id, velocity, false, false, false, false),
            PlayerEvent::PutOut(id, velocity) => (id, velocity, false, true, true, false),
            _ => return,
        };
        #[cfg(feature = "match-logs")]
        if goal_kick_intent {
            GoalKickCensus::note_intent(
                &mut field.ball.goal_kick_track,
                clearer_id,
                GoalKickRelease::Clearance,
            );
        }
        Self::strike_clearance(
            clearer_id,
            velocity,
            miscued,
            credited,
            field,
            context,
            refusal,
            remaining_events,
        );
        #[cfg(feature = "match-logs")]
        if put_out && field.ball.last_touch_player_id == Some(clearer_id) {
            field.ball.last_touch_kind = TouchKind::PutOut;
        }
    }

    /// Claiming possession also records a team possession switch.
    fn dispatch_claim_ball(player_id: u32, field: &mut MatchField, context: &mut MatchContext) {
        Self::record_team_possession_if_switch(player_id, field, context);
        Self::handle_claim_ball_event(player_id, field, context);
    }

    /// A dribbling touch writes a velocity onto the ball, so it answers
    /// to the strike rule as well as to the possession one: nobody
    /// dribbles a ball at head height.
    fn dispatch_move_ball(
        player_id: u32,
        ball_velocity: Vector3<f32>,
        field: &mut MatchField,
        context: &MatchContext,
    ) -> bool {
        if !Self::strike_in_reach(
            StrikeKind::Carry,
            player_id,
            false,
            field,
            context.current_tick(),
        ) {
            return false;
        }
        Self::handle_move_ball_event(player_id, ball_velocity, field, context);
        true
    }

    /// A keeper howler: the shot goes on through him, with a giveaway
    /// already charged so the ledger closes on the same terms as any
    /// other. Returns whether the keeper still exists.
    fn handle_howler(keeper_id: u32, field: &mut MatchField, context: &mut MatchContext) -> bool {
        let Some(keeper_team) = field.get_player_mut(keeper_id).map(|keeper| {
            keeper.statistics.add_error_leading_to_shot();
            keeper.team_id
        }) else {
            return false;
        };
        // The shot goes on through him: a giveaway already charged,
        // so the ledger closes on the same terms as any other.
        let tick = context.current_tick();
        field
            .ball
            .stamp_giveaway(keeper_id, keeper_team, tick, true, LapseFamily::Save);
        field.ball.giveaway_charged = true;
        field.ball.pending_error_to_shot_player_id = Some(keeper_id);
        #[cfg(feature = "match-logs")]
        LapseDiag::note_charge(LapseFamily::Save, (tick / 6_000) as u32);
        context.psychology.record_negative(
            keeper_id,
            NegativeEvent::ErrorLeadingToShot,
            context.current_tick(),
        );
        true
    }

    /// A keeper holding the ball too long concedes a corner through the
    /// ball's own holding rule.
    fn dispatch_held_too_long(
        keeper_id: u32,
        field: &mut MatchField,
        context: &mut MatchContext,
        remaining_events: &mut Vec<Event>,
    ) {
        let mut corner = EventCollection::with_capacity(2);
        field
            .ball
            .concede_corner_for_holding(keeper_id, context, &field.players, &mut corner);
        remaining_events.extend(corner.drain());
    }

    fn handle_goal_event(
        player_id: u32,
        is_auto_goal: bool,
        field: &mut MatchField,
        context: &mut MatchContext,
    ) {
        let scorer_team_id = field.get_player(player_id).map(|p| p.team_id);
        if let Some(team_id) = scorer_team_id {
            context.on_goal((team_id == context.field_home_team_id) != is_auto_goal);
        }
        let origin = field
            .ball
            .in_net
            .map_or_else(|| field.ball.goal_origin(is_auto_goal), |net| net.origin);
        if origin == GoalOrigin::Penalty
            && let Some(kick) = context.penalty_misses.iter().position(|&t| t == player_id)
        {
            context.penalty_misses.swap_remove(kick);
        }
        // Stale scorer id (sent off / subbed between shot and goal
        // resolution) — no goal recorded for the player, but the score
        // line and ball-state cleanup downstream still need to run.
        if !Self::record_goal_statistics(player_id, is_auto_goal, origin, field, context) {
            return;
        }

        if !is_auto_goal {
            Self::credit_conceded_goal(scorer_team_id, is_auto_goal, field, context);
        }
        field.ball.clear_shot_metadata();
        field.ball.pending_failed_claim_gk_id = None;
        field.ball.pending_failed_claim_charged = false;
        field.ball.close_giveaway();

        context.score.add_goal_detail(GoalDetail {
            player_id,
            stat_type: MatchStatisticType::Goal,
            is_auto_goal,
            time: context.total_match_time,
            origin,
        });

        Self::record_goal_psychology(player_id, is_auto_goal, scorer_team_id, field, context);
        // The restart used to happen here — formation rebuild, ball back on
        // the centre spot — as well as in the ball-event handler and again in
        // `handle_goal_reset`, three times on the tick the ball crossed the
        // line. It now belongs solely to the end of the post-goal window (see
        // `GoalCelebration`), because putting the ball on the centre spot the
        // instant it goes in is exactly what left it looking like it stopped
        // dead on the goal line. `Ball::enter_net` has already dropped the
        // ownership and pass state this used to clear by hand.
    }

    /// The scorer's own line: goal, on-target credit and the finishing
    /// diagnostics. Returns whether the scorer still exists.
    fn record_goal_statistics(
        player_id: u32,
        is_auto_goal: bool,
        origin: GoalOrigin,
        field: &mut MatchField,
        context: &MatchContext,
    ) -> bool {
        let Some(player) = field.get_player_mut(player_id) else {
            return false;
        };
        player
            .statistics
            .add_goal(context.total_match_time, is_auto_goal, origin);

        // Goal stands → credit on-target to the real scorer. Own goals
        // aren't counted as an on-target shot for the defender that
        // deflected the ball.
        if !is_auto_goal {
            player.memory.credit_shot_on_target();
            #[cfg(feature = "match-logs")]
            {
                save_accounting_stats::ON_TARGET_FROM_GOAL.fetch_add(1, Ordering::Relaxed);
                let band =
                    TimeBandDiag::band_for_minute(sc::minute_from_ms(context.total_match_time));
                time_band_diag::GOALS_BY_BAND[band].fetch_add(1, Ordering::Relaxed);
            }
        }
        true
    }

    /// What the goal costs the conceding side: the keeper's shot faced,
    /// the giveaway promoted to an error, and a flapped claim billed.
    fn credit_conceded_goal(
        scorer_team_id: Option<u32>,
        is_auto_goal: bool,
        field: &mut MatchField,
        context: &mut MatchContext,
    ) {
        let shot_xg = field.ball.last_shot_xgot;
        if let Some(scoring_team) = scorer_team_id {
            let conceding_gk_id = field
                .players
                .iter()
                .find(|p| {
                    p.team_id != scoring_team
                        && p.tactical_position.current_position.position_group()
                            == PlayerFieldPositionGroup::Goalkeeper
                })
                .map(|p| p.id);
            if let Some(gk_id) = conceding_gk_id
                && let Some(gk) = field.get_player_mut(gk_id)
            {
                gk.statistics.note_shot_faced(shot_xg, false);
            }
        }
        // Promote a pending error-to-shot into an error-to-goal.
        // Layer the own-box-extra zone counter when the original
        // giveaway happened inside the giver's own box — the rating
        // helper applies an extra penalty on top of the base
        // errors_leading_to_goal hit.
        let giver_conceded = (scorer_team_id == field.ball.last_giveaway_team_id) == is_auto_goal;
        if let Some(giver_id) = field.ball.pending_error_to_shot_player_id
            && giver_conceded
        {
            let was_own_box = field.ball.last_giveaway_was_own_box;
            if let Some(giver) = field.get_player_mut(giver_id) {
                giver.statistics.add_error_leading_to_goal();
                if was_own_box {
                    giver.statistics.note_error_to_goal_own_box();
                }
            }
            context.psychology.record_negative(
                giver_id,
                NegativeEvent::ErrorLeadingToGoal,
                context.current_tick(),
            );
        }
        // Promote a pending failed claim into a failed-claim-to-goal.
        // NB deliberately NOT also stamping `errors_leading_to_goal`:
        // the rating de-dups nested mistake counters, and billing one
        // flapped cross through both lanes is the triple-counting bug
        // that once buried a one-conceded keeper in the disaster band.
        if let Some(gk_id) = field.ball.pending_failed_claim_gk_id {
            let conceding_side = scorer_team_id
                .and_then(|t| field.get_player(gk_id).map(|p| p.team_id != t))
                .unwrap_or(false);
            if conceding_side && let Some(gk) = field.get_player_mut(gk_id) {
                gk.statistics.note_gk_failed_claim_to_goal();
                context.psychology.record_negative(
                    gk_id,
                    NegativeEvent::ErrorLeadingToGoal,
                    context.current_tick(),
                );
            }
        }
    }

    /// Psychology nudges: scorer gains confidence; conceding GK takes a
    /// hit, and momentum swings to the scoring side.
    fn record_goal_psychology(
        player_id: u32,
        is_auto_goal: bool,
        scorer_team_id: Option<u32>,
        field: &MatchField,
        context: &mut MatchContext,
    ) {
        let tick = context.current_tick();
        if !is_auto_goal {
            context
                .psychology
                .record_positive(player_id, PositiveEvent::Goal, tick);
        } else {
            context
                .psychology
                .record_negative(player_id, NegativeEvent::Mistake, tick);
        }
        if let Some(scoring_team) = scorer_team_id {
            let is_home_scoring = scoring_team == field.home_team_id;
            // Goal momentum delta for the scoring side. Auto-goals also
            // shift momentum toward the side that profited.
            let scoring_side_is_home = if is_auto_goal {
                !is_home_scoring
            } else {
                is_home_scoring
            };
            context
                .psychology
                .record_team_event(scoring_side_is_home, 0.35, tick);
            // Conceding side's keeper takes a confidence hit.
            let conceding_gk_id = field
                .players
                .iter()
                .find(|p| {
                    p.team_id != scoring_team
                        && p.tactical_position.current_position.position_group()
                            == PlayerFieldPositionGroup::Goalkeeper
                })
                .map(|p| p.id);
            if let Some(gk_id) = conceding_gk_id {
                context
                    .psychology
                    .record_negative(gk_id, NegativeEvent::GoalConceded, tick);
            }
        }
    }

    fn handle_assist_event(player_id: u32, field: &mut MatchField, context: &mut MatchContext) {
        let player = field.get_player_mut(player_id).unwrap();

        context.score.add_goal_detail(GoalDetail {
            player_id,
            stat_type: MatchStatisticType::Assist,
            time: context.total_match_time,
            is_auto_goal: false,
            origin: GoalOrigin::OpenPlay,
        });

        player.statistics.add_assist(context.total_match_time);
    }

    fn handle_ball_collision_event(player_id: u32, field: &mut MatchField) {
        let player = field.get_player_mut(player_id).unwrap();

        if player.skills.technical.first_touch > 10.0 {
            // Handle player gaining control of the ball after collision
        }
    }

    fn handle_tackling_ball_event(
        player_id: u32,
        field: &mut MatchField,
        context: &mut MatchContext,
    ) {
        let ball_pos = field.ball.position;
        // Capture the carrier (= dispossessed player) BEFORE
        // secure_ball_for nulls them out — the tackle handler treats
        // the previous owner as the dribbler losing a duel.
        let dispossessed_id = field.ball.current_owner.filter(|&id| id != player_id);
        let zone = field
            .get_player(player_id)
            .and_then(|player| Self::zone_for_player(player, ball_pos, context));
        if let Some(player) = field.get_player_mut(player_id) {
            player.on_tackle_won(zone);
        }
        // A player dispossessed while shielding or preparing to pass
        // has not necessarily tried to dribble past the tackler.
        if let Some(dispossessed) = dispossessed_id
            && field.ball.carry_owner == Some(dispossessed)
            && field.ball.challenged_by(player_id)
            && let Some(p) = field.get_player_mut(dispossessed)
        {
            p.statistics.add_failed_dribble();
            field.ball.carry_opponents = [None; 3];
        }
        let carrier_velocity = dispossessed_id
            .and_then(|id| field.get_player(id))
            .map_or(Vector3::zeros(), |p| p.velocity);
        let minute = sc::minute_from_ms(context.total_match_time);
        let kept = match field.players.iter().find(|p| p.id == player_id) {
            Some(tackler) => {
                let control = sc::defensive_duel(tackler, minute);
                field
                    .ball
                    .on_tackle_won(tackler, control, carrier_velocity, &context.rng)
            }
            None => true,
        };
        #[cfg(feature = "match-logs")]
        {
            let tick = context.current_tick();
            let tackler_position = field.get_player(player_id).map(|p| p.position);
            let census = context.defender_census.get_mut();
            if kept {
                census.tag_take(TakeRule::Tackle, player_id, tick);
            } else if let Some(at) = tackler_position {
                census.note_deflection(
                    DeflectionKind::TackleKnock,
                    field.ball.position,
                    field.ball.velocity,
                    at,
                    tick,
                );
            }
        }
        if kept {
            if Self::secure_ball_for(player_id, field) {
                if let Some(team_id) = field.get_player(player_id).map(|p| p.team_id) {
                    field.ball.note_possession(team_id);
                }
                // The one acquisition that never passes through the
                // ball-event dispatcher, so it labels itself.
                field
                    .ball
                    .note_possession_source(player_id, PossessionSource::Tackle);
            }
        } else if let Some(id) = dispossessed_id {
            // Knocked off him all the same — `secure_ball_for` tells the
            // loser on the kept branch.
            field.on_dispossessed(id, context.current_tick());
        }
        // A clean tackle still put a body into him.
        if let Some(victim) = dispossessed_id
            && let Some(severity) =
                MatchInjury::roll_contact(field, context, victim, InjuryRisk::CLEAN_TACKLE_IMPULSE)
        {
            MatchInjury::befall(field, context, victim, InjuryCause::Contact, severity);
        }
    }

    fn handle_ball_owner_change_event(
        player_id: u32,
        field: &mut MatchField,
        context: &MatchContext,
    ) {
        let carrier = field.ball.current_owner;
        if Self::secure_ball_for(player_id, field) {
            Self::credit_take(player_id, carrier, field, context);
        }
    }

    /// The ball has come to `taker` off `carrier`, who had it at his feet:
    /// a ball taken off an opponent is a tackle won, whichever rule decided
    /// it.
    fn credit_take(
        taker: u32,
        carrier: Option<u32>,
        field: &mut MatchField,
        context: &MatchContext,
    ) {
        let Some(carrier) = carrier.filter(|id| *id != taker) else {
            return;
        };
        let team = |id: u32| field.get_player(id).map(|p| p.team_id);
        if team(carrier).is_none() || team(carrier) == team(taker) {
            return;
        }
        let ball = field.ball.position;
        let zone = field
            .get_player(taker)
            .and_then(|player| Self::zone_for_player(player, ball, context));
        if let Some(player) = field.get_player_mut(taker) {
            player.on_tackle_won(zone);
        }
    }

    /// Classify a position from a player's defensive perspective.
    /// Returns None if the player has no side assigned (shouldn't
    /// happen on field, but stays defensive).
    pub(crate) fn zone_for_player(
        player: &MatchPlayer,
        position: Vector3<f32>,
        context: &MatchContext,
    ) -> Option<MatchZone> {
        let side = player.side?;
        let field_w = context.field_size.width as f32;
        let is_home = side == PlayerSide::Left;
        let own = context.penalty_area(is_home);
        let opp = context.penalty_area(!is_home);
        Some(MatchZone::classify(position, side, field_w, own, opp))
    }

    /// Pressing radius — defenders within this distance of the
    /// passer at pass-emit time are credited with a pressure event.
    /// 8u in field coordinates (~1m at the engine's 1u≈0.125m scale —
    /// close-range pressing distance).
    pub(crate) const PRESSURE_RADIUS_SQ: f32 = 8.0 * 8.0;
    /// Per-player cooldown between pressure events (in ticks ≈ 100/s).
    /// 200 ticks ≈ 2 seconds. Without this a single defender shadowing
    /// the carrier across a buildup phase would post 50+ pressures per
    /// match. Real high-pressing midfielders sit around 25-40 per 90.
    pub(crate) const PRESSURE_COOLDOWN_TICKS: u64 = 200;

    /// Distribute a shot's xG across the chain participants. Returns a
    /// list of `(player_id, chain_credit, buildup_credit)` ready to
    /// apply to player statistics — `buildup_credit` is `None` for the
    /// shooter and the direct assister (already rewarded elsewhere).
    ///
    /// Pure function over `recent_passers`-style input so it can be
    /// unit-tested without spinning up a `MatchField`. Both pools split
    /// across the unique participants of the chain so a single player
    /// appearing multiple times in the ring buffer can't accumulate the
    /// per-event credit linearly.
    pub(crate) fn distribute_xg_credit<I>(
        recent_passers: I,
        shooter_id: u32,
        direct_assister_id: Option<u32>,
        xg: f32,
    ) -> Vec<(u32, f32, Option<f32>)>
    where
        I: IntoIterator<Item = u32>,
    {
        if xg <= 0.0 {
            return Vec::new();
        }
        const CHAIN_FRACTION: f32 = 0.30;
        const BUILDUP_FRACTION: f32 = 0.20;
        let chain_pool = xg * CHAIN_FRACTION;
        let buildup_pool = xg * BUILDUP_FRACTION;

        let mut unique_ids: Vec<u32> = Vec::new();
        for pid in recent_passers {
            if !unique_ids.contains(&pid) {
                unique_ids.push(pid);
            }
        }
        if unique_ids.is_empty() {
            return Vec::new();
        }

        let buildup_count = unique_ids
            .iter()
            .filter(|&&pid| pid != shooter_id && Some(pid) != direct_assister_id)
            .count();
        let chain_per = chain_pool / unique_ids.len() as f32;
        let buildup_per = if buildup_count > 0 {
            buildup_pool / buildup_count as f32
        } else {
            0.0
        };

        unique_ids
            .into_iter()
            .map(|pid| {
                let buildup = if pid != shooter_id && Some(pid) != direct_assister_id {
                    Some(buildup_per)
                } else {
                    None
                };
                (pid, chain_per, buildup)
            })
            .collect()
    }

    /// Producer: at pass-emit time, scan opponents within the pressing
    /// radius and credit them with a `pressures` event (subject to the
    /// per-player cooldown). The set of pressers is also stamped on
    /// the ball so a downstream `Intercepted` can promote them to
    /// `successful_pressures` when the close-range presence forced the
    /// turnover.
    pub(crate) fn credit_pressures_on_pass(
        passer_id: u32,
        passer_position: Vector3<f32>,
        passer_team: u32,
        field: &mut MatchField,
        context: &MatchContext,
    ) {
        let now = context.current_tick();
        // Reset the press snapshot — each new pass starts a clean slate.
        field.ball.pressers_at_pass = [0; 4];
        field.ball.pressers_at_pass_count = 0;

        // Two-pass borrow dance: collect ids first (immutable iter),
        // then bump stats (mutable get_player_mut per id).
        let mut presser_ids: [u32; 4] = [0; 4];
        let mut count: u8 = 0;
        for player in field.players.iter() {
            if player.id == passer_id || player.team_id == passer_team {
                continue;
            }
            if player.off_pitch {
                continue;
            }
            let dx = player.position.x - passer_position.x;
            let dy = player.position.y - passer_position.y;
            if dx * dx + dy * dy > Self::PRESSURE_RADIUS_SQ {
                continue;
            }
            if (count as usize) < presser_ids.len() {
                presser_ids[count as usize] = player.id;
                count += 1;
            }
        }
        // Only stash pressers who actually received `add_pressure()`.
        // Cooldown shadows are excluded so a downstream interception
        // cannot promote them to `successful_pressures` — that would
        // produce `successful_pressures > pressures` and let coach
        // press-success rates exceed 1.0.
        let mut credited_ids: [u32; 4] = [0; 4];
        let mut credited_count: u8 = 0;
        for &id in presser_ids.iter().take(count as usize) {
            if let Some(presser) = field.get_player_mut(id) {
                let in_cooldown =
                    now.saturating_sub(presser.last_pressure_tick) < Self::PRESSURE_COOLDOWN_TICKS;
                if !in_cooldown {
                    presser.statistics.add_pressure();
                    presser.last_pressure_tick = now;
                    if (credited_count as usize) < credited_ids.len() {
                        credited_ids[credited_count as usize] = id;
                        credited_count += 1;
                    }
                }
            }
        }
        field.ball.pressers_at_pass = credited_ids;
        field.ball.pressers_at_pass_count = credited_count;
    }

    /// Single completion path: increment `passes_completed`, classify
    /// progressive / cross / box-entry, then clear the pass-window
    /// metadata. Both the "intended receiver claimed cleanly"
    /// (`BallEvent::PassCompleted`) flow and the "ball claimed by a
    /// teammate during the pass window" fallback in
    /// `handle_claim_ball_event` route through here, so the two
    /// branches produce identical stats and never double-credit.
    pub(crate) fn credit_completed_pass(
        receiver_id: u32,
        passer_id: u32,
        field: &mut MatchField,
        context: &MatchContext,
    ) {
        let origin = field.ball.pending_pass_origin;
        let target = field.ball.pending_pass_target;
        let was_cross = field.ball.pending_pass_was_cross;
        if let Some(passer) = field.get_player_mut(passer_id) {
            passer.statistics.passes_completed =
                passer.statistics.passes_completed.saturating_add(1);
        }
        #[cfg(feature = "match-logs")]
        {
            if let (Some(origin), Some(aim)) = (origin, field.ball.pending_pass_aim.or(target)) {
                FlightDiag::note_pass_completed((aim - origin).xy().norm());
            }
            if was_cross
                && MatchContext::cross_booking_off()
                && let Some((kind, slot)) = field.ball.delivery_identity
            {
                field.ball.delivery_tally.booked_completed[kind][slot] += 1;
            }
        }
        if let (Some(origin), Some(target)) = (origin, target) {
            Self::classify_completed_pass(
                passer_id,
                receiver_id,
                origin,
                target,
                was_cross,
                field,
                context,
            );
        }
        // Snapshot the completed pass for the shot-after-pass key-pass
        // linker. MUST happen before clearing the pending-pass envelope
        // — the pending fields stop tracking the pass at this point,
        // but the key-pass window extends past completion until the
        // receiver shoots, passes again, or loses the ball.
        field
            .ball
            .record_completed_pass(passer_id, receiver_id, context.current_tick());
        field.ball.last_completed_pass_cutback = origin
            .zip(field.get_player(receiver_id))
            .is_some_and(|(origin, receiver)| Self::is_cutback(origin, receiver, field));
        field.ball.clear_pending_pass_metadata();
        // Pass completed — the pressers at emit time did NOT force a
        // turnover, so don't credit a successful pressure. Clear the
        // snapshot so it can't be reused by an unrelated future event.
        field.ball.pressers_at_pass_count = 0;
    }

    /// A ball pulled back from the byline: played from within twelve
    /// metres of the goal line the receiver is attacking, and back toward
    /// his own half.
    fn is_cutback(origin: Vector3<f32>, receiver: &MatchPlayer, field: &MatchField) -> bool {
        const FROM_THE_BYLINE: f32 = 1.0 - 96.0 / 840.0;
        receiver.side.is_some_and(|side| {
            side.attacking_progress_x(origin.x, field.size.width as f32) >= FROM_THE_BYLINE
                && side.forward_delta(origin.x, receiver.position.x) < 0.0
        })
    }

    /// Deterministic first-touch quality roll. When a pass is claimed,
    /// the receiver's `first_touch / technique / composure` composite
    /// gates whether the touch was clean, a heavy touch (kept the ball
    /// but lost tempo), or — rarely, for very weak receivers under
    /// heavy pressure — a miscontrol. The carrier always keeps the ball
    /// here; the engine's physics handle the kept-but-loose case
    /// implicitly through follow-on positions, while this records the
    /// stat-line evidence the rating helper consumes via
    /// `touch_quality`. Pure deterministic seeding (receiver id × tick)
    /// keeps replays reproducible.
    /// **A/B switch: take squad QUALITY out of the first-touch model.**
    ///
    /// `OF_TOUCH_FLAT=1` pins every receiver's control composite to the
    /// population value below; `OF_TOUCH_FLAT=<0..1>` pins it to that
    /// value instead. Pressure still varies, so the model keeps working —
    /// only its response to how good the players are is removed.
    ///
    /// It exists because this curve is one of the three channels through
    /// which a squad's skill level reaches the SCORELINE, and it is by
    /// far the widest: `first_touch_loss_probability` is `(1-c)^2.5` and
    /// `(1-c)^2` in a composite that runs ≈0.29 for a fourth-tier squad
    /// against ≈0.78 for an elite one, so the same reception fails 34% of
    /// the time at the bottom of the pyramid and 2.5% at the top. Measured
    /// over 300 matches a level, miscontrols run **87 per team at level 4
    /// and 2.9 at level 20** against a real 8-15 that does not move
    /// between divisions at all. Every one of those is a loose ball, and
    /// in the defending third it is a chance conceded.
    ///
    /// Flip it on and re-run a level sweep to see how much of the
    /// engine's goals-per-level curve this channel alone carries, as
    /// against chance supply and the shot-appetite roll.
    fn flat_touch_composite() -> Option<f32> {
        static FLAT: OnceLock<Option<f32>> = OnceLock::new();
        *FLAT.get_or_init(|| match var("OF_TOUCH_FLAT") {
            Ok(v) if v == "1" => Some(0.62),
            Ok(v) => v.parse::<f32>().ok().map(|f| f.clamp(0.0, 1.0)),
            Err(_) => None,
        })
    }

    /// First-touch quality producer for a reception the live first-touch
    /// roll let through clean: a receiver with weak technique /
    /// first_touch can still fluff it (miscontrol) or kill it with a heavy
    /// touch — particularly when defenders are close. The carrier keeps
    /// the ball here, so this records a stat-only signal; the rating
    /// helper drags accordingly via `touch_quality`. A reception the live
    /// roll already failed is not rolled again.
    pub(crate) fn maybe_record_first_touch_loss(
        receiver_id: u32,
        field: &mut MatchField,
        context: &MatchContext,
    ) {
        let (composite01, pressure_count, _) = match field.get_player(receiver_id) {
            Some(p) => {
                let s = &p.skills;
                // Decisions folded in (FM-parity skill pass, 2026-07):
                // control is not only feet — choosing the wrong touch
                // (taking a ball into traffic, controlling into a
                // closing lane) is the classic low-Decisions giveaway,
                // and without it a weak-mentals winger with a good
                // first touch never leaked control at all.
                let composite = s.technical.first_touch * 0.35
                    + s.technical.technique * 0.15
                    + s.mental.composure * 0.20
                    + s.mental.anticipation * 0.15
                    + s.mental.decisions * 0.15;
                // The note at `flat_touch_composite` names this curve as one
                // of the channels through which a squad's skill level
                // reaches the SCORELINE: read against the whole game it
                // failed the same reception 34% of the time in the fourth
                // tier and 2.5% at the top. The squads are measured against
                // the standard of the match (`MatchStandard::measure`), so
                // it does not; `OF_TOUCH_FLAT` pins the composite outright.
                let comp01 = (composite / 20.0).clamp(0.0, 1.0);
                let pos = p.position;
                let team = p.team_id;
                /// How close an opponent has to be to make a reception
                /// awkward, in GAME UNITS (1u = 0.125 m). 20u = 2.5 m.
                ///
                /// This was `6.0`, which is **0.75 m** — close enough to
                /// be touching him. `first_touch_loss_probability` is
                /// tuned against "2 close opponents" (its doc-comment
                /// quotes the curve at that pressure), and two opponents
                /// inside 0.75 m of a receiver essentially never happens,
                /// so the pressured lane of a curve built around it was
                /// dead and every reception resolved on the unforced lane
                /// alone. 2.5 m is a defender near enough to commit to the
                /// ball as it arrives, which is what the curve means.
                ///
                /// The same sub-metre literal is elsewhere in the pressure
                /// family — `is_under_immediate_pressure` uses 5.0 while
                /// its doc-comment says "within 1m" (5u is 0.625 m).
                const PRESSURE_RADIUS: f32 = 20.0;
                let opp_close = field
                    .players
                    .iter()
                    .filter(|q| q.team_id != team)
                    .filter(|q| (q.position - pos).magnitude() < PRESSURE_RADIUS)
                    .count();
                let comp01 = Self::flat_touch_composite().unwrap_or(comp01);
                (comp01, opp_close, ())
            }
            None => return,
        };

        let minute = sc::minute_from_ms(context.total_match_time);
        let composite01 = (composite01 + context.conditions.touch(minute)).clamp(0.0, 1.0);
        let bad_touch_prob = Self::first_touch_loss_probability(composite01, pressure_count);
        // ⚠ NO PROBABILITY FLOOR. This used to be
        // `if bad_touch_prob < 0.02 { return; }`, which is not a cheap
        // early-out — it is a rule, and the rule was "anyone better than
        // about 2% never loses a touch at all".
        //
        // An average level-14 receiver (composite ≈ 0.62) with nobody
        // inside the pressure radius computes **1.6%**, so he sat under
        // the floor and was perfectly immune on every unpressured
        // reception — which is most of them. Combined with the sub-metre
        // pressure radius above, almost every reception in the game
        // returned here having resolved nothing.
        if bad_touch_prob <= 0.0 {
            return;
        }

        // Deterministic per-event roll. Mixing tick × receiver_id × a
        // wide odd multiplier scatters consecutive ticks evenly across
        // the [0,1) interval — match-engine call sites can repeat the
        // same receive across re-simulation and get identical stats.
        let tick = context.current_tick();
        let seed = (receiver_id as u64).wrapping_mul(0x9E3779B97F4A7C15)
            ^ tick.wrapping_mul(0xBF58476D1CE4E5B9);
        let roll = ((seed >> 11) & 0xFFFFFF) as f32 / 16_777_215.0;
        if roll >= bad_touch_prob {
            return;
        }

        // Severity split — how bad the bad touch was.
        //
        // `roll` is already known to be below `bad_touch_prob`, so
        // `roll / bad_touch_prob` is uniform on [0,1): one draw decides
        // both whether the touch failed and how badly, with no second
        // call into the RNG.
        //
        // ⚠ THE `composite01 < 0.45` GATE IS GONE. It required a receiver
        // to be BELOW 9/20 on the composite before he could register a
        // miscontrol at all, so every touch an ordinary player lost was
        // filed as a "heavy touch" and the miscontrol column belonged to
        // the worst players in the game alone. Good players lose control
        // of a ball too — less often, which is what the probability above
        // is for. A skill threshold on top of a skill-driven probability
        // charges the same attribute twice and puts a cliff in the middle
        // of a continuous model.
        //
        // The share that counts as an outright miscontrol instead rises
        // continuously as the receiver gets worse: a poor touch under
        // pressure is more often gone entirely, a good player's rare
        // failure is usually just heavy. Centres on ~1/3 at an average
        // composite, which is the ~2:1 heavy:miscontrol ratio the harness
        // reports against.
        let severity = roll / bad_touch_prob;
        let severe_share = (0.18 + (1.0 - composite01) * 0.38).clamp(0.15, 0.60);
        if let Some(p) = field.get_player_mut(receiver_id) {
            if severity < severe_share {
                p.statistics.add_miscontrol();
            } else {
                p.statistics.add_heavy_touch();
            }
        }
    }

    /// Pure first-touch-loss probability formula. Returns a value in
    /// `[0.0, 0.30]`. Two lanes:
    ///
    ///   * **Pressured** — the original curve, amplified by close
    ///     opponents: a weak receiver under a press visibly leaks.
    ///   * **Unforced** — pressure-independent (FM-parity skill pass,
    ///     2026-07): a low-composite player fluffs touches even
    ///     unmarked. Without this lane a weak-mentals player at a
    ///     dominant club in a weak league (rarely pressured) never
    ///     registered a single loss of control all season, so nothing
    ///     in his skill profile reached the rating.
    ///
    /// Tuned so (2 close opponents): composite ≈ 0.25 → capped 30%,
    /// ≈ 0.50 → ~26%, ≈ 0.75 → ~5%. The `^2.5` / `^2` curves keep
    /// elite reception virtually immune in both lanes.
    /// Extracted as a pure function so the gradient is unit-testable
    /// without standing up a `MatchField`.
    ///
    /// # Scale
    ///
    /// The lane coefficients were `0.10` / `0.05` and are now 5× that,
    /// keeping their 2:1 ratio. The old pair was never wrong about SHAPE —
    /// it was calibrated while two things upstream were quietly discarding
    /// most of its output: a `bad_touch_prob < 0.02` early return that made
    /// every unpressured average receiver immune, and a 0.75 m pressure
    /// radius that meant the "2 close opponents" this curve is quoted at
    /// essentially never occurred. With both fixed the curve finally
    /// reaches the pitch, and at its old scale it still produced only
    /// **2.7 miscontrols per team per match against a real 8-15**.
    ///
    /// Titrated on miscontrols/team, 200 matches at L14:
    ///
    /// | scale | miscontrols | heavy touches |
    /// |-------|-------------|---------------|
    /// | before any fix | 1.1 | 2.6 |
    /// | 1.0× (structural fixes only) | 2.7 | 6.1 |
    /// | 3.6× | 7.2 | 16.0 |
    /// | 5.0×, cap 0.30 | 9.6 | 21.2 |
    /// | **5.0×, cap 0.55** | **9.8** | **21.6** |
    /// | real | 8-15 | ~2× miscontrols |
    ///
    /// Note the last step: raising the ceiling moved the population rate
    /// by 0.2 while restoring the skill and pressure gradients the clamp
    /// had flattened. That is the signature of a rail doing its job rather
    /// than doing the modelling.
    ///
    /// Nothing else moved: pass accuracy 78.8% (a miscontrol is charged to
    /// the RECEIVER, so the passer's completion is untouched), tackles
    /// 17.7, on-target 33.4%, saves/on-target 68.0%, goals 26.0.
    ///
    /// ⚠ The response is SUB-LINEAR — 3.6× on the coefficients bought only
    /// 2.6× on the outcome, because the `0.30` clamp starts binding on the
    /// pressured weak-receiver cases that the scale-up is aimed at. Expect
    /// the same when tuning further, and raise the clamp rather than the
    /// coefficients if the tail is what needs to move.
    #[inline]
    pub(crate) fn first_touch_loss_probability(composite01: f32, pressure_count: usize) -> f32 {
        /// Worst any reception can be. The floor of a footballer's ability
        /// to control a ball is not zero — even the worst player in the
        /// game, mobbed, gets it under control more often than not.
        ///
        /// Raised 0.30 → 0.55 alongside the 5× scale-up, because at 5× the
        /// old ceiling stopped being a safety rail and became the model:
        /// a 0.25-composite receiver under 3 opponents computed 0.82 and a
        /// 0.50-composite one computed 0.31, so BOTH pinned to 0.30 and the
        /// skill axis flattened to nothing in exactly the region the
        /// scale-up was aimed at. `weak_receiver_has_higher_loss_probability_than_strong`
        /// and `pressure_amplifies_loss_probability` both caught it, which
        /// is what they are for — a clamp that binds across half the domain
        /// is a silent loss of gradient.
        const MAX_LOSS: f32 = 0.55;
        let c = composite01.clamp(0.0, 1.0);
        let pressure_mult = 1.0 + (pressure_count.min(4) as f32) * 0.6;
        let pressured = (1.0 - c).powf(2.5) * 0.50 * pressure_mult;
        let unforced = (1.0 - c).powi(2) * 0.25;
        (pressured + unforced).clamp(0.0, MAX_LOSS)
    }

    /// Classify a completed pass and bump the passer's per-zone /
    /// chance-creation counters. Called from `credit_completed_pass`
    /// after `passes_completed` has been credited. Public to the
    /// crate so the ball-event dispatcher can stay thin.
    pub(crate) fn classify_completed_pass(
        passer_id: u32,
        _receiver_id: u32,
        origin: Vector3<f32>,
        target: Vector3<f32>,
        was_cross: bool,
        field: &mut MatchField,
        context: &MatchContext,
    ) {
        use crate::r#match::engine::zones::{LateralLane, MatchZone};

        let passer_side = match field.get_player(passer_id).and_then(|p| p.side) {
            Some(s) => s,
            None => return,
        };
        let field_w = context.field_size.width as f32;
        let field_h = context.field_size.height as f32;
        let is_home = passer_side == PlayerSide::Left;
        let opp_box = context.penalty_area(!is_home);

        let target_in_final_third =
            passer_side.attacking_progress_x(target.x, field_w) >= 2.0 / 3.0;
        let origin_in_final_third =
            passer_side.attacking_progress_x(origin.x, field_w) >= 2.0 / 3.0;

        // Never from the defending 40% of the pitch: a long ball out of
        // defence moves the ball but is not progression.
        let passer_team = field.get_player(passer_id).map(|p| p.team_id);
        let reach = passer_team.and_then(|team| field.ball.pass_reach.furthest(team));
        let is_progressive = passer_side.attacking_progress_x(origin.x, field_w) >= 0.4
            && Progression::is_progressive(passer_side, origin, target, reach, field_w, &opp_box);
        if let Some(team) = passer_team {
            field
                .ball
                .pass_reach
                .note(team, Progression::depth(passer_side, target, field_w));
        }

        let target_in_box = opp_box.contains(&target);
        let own_box = context.penalty_area(is_home);
        let endpoint_zone = MatchZone::classify(target, passer_side, field_w, own_box, opp_box);

        // Lateral-lane classification (origin & target).
        let origin_lane = LateralLane::classify(origin.y, field_h);
        let target_lane = LateralLane::classify(target.y, field_h);
        let from_half_space = matches!(
            origin_lane,
            LateralLane::HalfSpaceLeft | LateralLane::HalfSpaceRight
        );
        let from_central = matches!(origin_lane, LateralLane::CentralLane);
        // Switch of play: long lateral diagonal across the pitch's
        // y-axis. Tight definition — origin lane and target lane must
        // BOTH be wide-or-half-space AND on opposite sides of centre.
        let switch_of_play = {
            let opposite_sides = matches!(
                (origin_lane, target_lane),
                (LateralLane::WideLeft, LateralLane::WideRight)
                    | (LateralLane::WideLeft, LateralLane::HalfSpaceRight)
                    | (LateralLane::HalfSpaceLeft, LateralLane::WideRight)
                    | (LateralLane::HalfSpaceLeft, LateralLane::HalfSpaceRight)
                    | (LateralLane::WideRight, LateralLane::WideLeft)
                    | (LateralLane::WideRight, LateralLane::HalfSpaceLeft)
                    | (LateralLane::HalfSpaceRight, LateralLane::WideLeft)
                    | (LateralLane::HalfSpaceRight, LateralLane::HalfSpaceLeft)
            );
            // Switch must also cover meaningful y-distance — ≥ 35% of
            // pitch height. Filters out short outside-channel passes
            // that happen to clip lane boundaries.
            let lateral_distance = (target.y - origin.y).abs();
            let lateral_threshold = field_h * 0.35;
            opposite_sides && lateral_distance >= lateral_threshold
        };

        if let Some(passer) = field.get_player_mut(passer_id) {
            if is_progressive {
                passer.statistics.add_progressive_pass();
                if target_in_final_third && !origin_in_final_third {
                    passer.statistics.note_progressive_pass_into_final_third();
                }
            }
            if target_in_box {
                passer.statistics.add_pass_into_box();
                // Origin-lane breakdown for box-entry passes —
                // half-space and central balls beat compact defences
                // and earn a small extra credit on top of the regular
                // box-entry line.
                if from_half_space {
                    passer.statistics.note_half_space_pass_into_box();
                } else if from_central {
                    passer.statistics.note_central_pass_into_box();
                }
            }
            if was_cross && MatchContext::cross_booking_off() {
                passer.statistics.add_cross_completed();
            }
            if switch_of_play {
                passer.statistics.note_switch_of_play();
            }
            // Future GK command-zone hookup point: an aerial cross that
            // ends inside the GK's own box could be a "claim candidate"
            // — leaving the marker for Slice C.
            let _ = endpoint_zone;
        }
    }

    /// How hard a closing opponent degrades pass execution: an ABSOLUTE
    /// targeting-error addition of `press01 · transmission ·
    /// skill_budget · GAIN` game units, where `skill_budget` is the
    /// same `0.3 + shortfall^1.5 · 9` curve the base error uses
    /// (passing-led) and `transmission` is the composure-led press
    /// resistance ([`Self::press_transmission`]).
    ///
    /// Why this exists: the error model prices WHO is striking the ball
    /// — skill, fatigue, distance — but nothing in it priced the man
    /// closing him down. A pass under two closing bodies was struck as
    /// cleanly as one in acres, which is exactly backwards: pressured
    /// execution is where real passes die, and composure under pressure
    /// is where passing skill separates. Measured before the change
    /// (`OF_PIN=passing:6:18`, n=250): a twelve-point swing of `passing`
    /// across a whole side moved team pass accuracy **−0.4pp** and the
    /// scoreline by less than the ±0.2 noise band — the marquee passing
    /// attribute was outcome-inert because unpressured targeting error
    /// (≈0.5 m for a POOR passer on a 20 m ball) never converts inside
    /// a 5 m receiver-claim radius.
    ///
    /// Why ABSOLUTE and not a multiplier: both were measured. A
    /// multiplier of the distance-scaled base did nothing at any dose —
    /// gain 10 at the 5 m pressure radius moved population accuracy
    /// 0.1pp — because `distance_error_factor` crushes the base to
    /// ~0.9u on a median 5 m pass and a doubled centimetre is still a
    /// centimetre. A hurried ball misses by a metre-plus at ANY
    /// distance; the pressured component therefore does not scale with
    /// how far the pass travels.
    ///
    /// `OF_PASS_PRESS_GAIN=<f32>` overrides for titration; `0` disables
    /// exactly (no addition, no extra RNG draws, bit-identical stream).
    const PASS_PRESS_ERROR_GAIN: f32 = 3.0;

    fn pass_press_gain() -> f32 {
        static GAIN: OnceLock<f32> = OnceLock::new();
        *GAIN.get_or_init(|| {
            var("OF_PASS_PRESS_GAIN")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(Self::PASS_PRESS_ERROR_GAIN)
        })
    }

    /// Size of the targeting-error budget between the best and worst
    /// passer in the game, in game units before distance scaling.
    ///
    /// Set against completion by length (`dev_match stats`, PASS SHAPE):
    /// with the error growing on the square of the distance, 28 lands
    /// short passes in the low 90s, medium in the mid 80s and long balls
    /// near 70%, against a real ~90 / 80-85 / 50-60. It was 16 on a
    /// linear distance term, which completed every band over 80% — but
    /// that was measured while a receiver raced up the ball's path for
    /// everything played to him, and so collected sprayed deliveries a
    /// man taking the ball where it was played no longer reaches.
    const PASS_ERROR_SPREAD: f32 = 28.0;

    /// Scales the lead a pass is played in front of its receiver's run.
    /// `OF_PASS_LEAD=0` aims straight at him — the control for asking how
    /// much of a wayward delivery is the LEAD rather than the passer.
    fn pass_lead_scale() -> f32 {
        static SCALE: OnceLock<f32> = OnceLock::new();
        *SCALE.get_or_init(|| {
            var("OF_PASS_LEAD")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(1.0)
        })
    }

    /// How far a pass's pace strays from the one it was meant to have,
    /// either way, for the poorest passer in the game. `OF_PASS_WEIGHT`
    /// overrides for titration.
    const PASS_WEIGHT_SPREAD: f32 = 0.35;

    fn pass_weight_spread() -> f32 {
        static SPREAD: OnceLock<f32> = OnceLock::new();
        *SPREAD.get_or_init(|| {
            var("OF_PASS_WEIGHT")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(Self::PASS_WEIGHT_SPREAD)
        })
    }

    fn pass_error_spread() -> f32 {
        static SPREAD: OnceLock<f32> = OnceLock::new();
        *SPREAD.get_or_init(|| {
            var("OF_PASS_SPREAD")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(Self::PASS_ERROR_SPREAD)
        })
    }

    /// How far the forced-miss rolls swing either side of
    /// `POPULATION_EXECUTION` for the best and worst finisher in the
    /// game. CENTRED on the population anchor, so this is a spread, not
    /// a dose — it cannot move the aggregate on-target rate, only how
    /// far skill separates around it. `OF_SHOT_ACC_SPREAD` overrides
    /// for titration.
    ///
    /// 1.5 was titrated 2026-08-31: at the historical 0.90 a 6:18
    /// side-wide `finishing` pin measured Δ −0.14 goals (inside the
    /// noise band — the marquee finishing attribute effectively
    /// invisible); at 1.5 the same pin measures ≈ −0.35..−0.4 while
    /// the population on-target rate stays 34-36% and goals stay in
    /// their band (centred design holds only while
    /// `POPULATION_EXECUTION` tracks the printed `mean execution` —
    /// the wider the spread, the more an anchor drift costs, so keep
    /// them matched).
    fn shot_accuracy_spread() -> f32 {
        static SPREAD: OnceLock<f32> = OnceLock::new();
        *SPREAD.get_or_init(|| {
            var("OF_SHOT_ACC_SPREAD")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(1.5)
        })
    }

    /// How much of the press reaches this passer's feet, 0..1 — the
    /// composure-led resistance in pure form (inputs 0..1,
    /// fatigue-folded, match-priced — `PassSkills` values at the live
    /// call site). Composure carries 0.5 because the press is beaten in
    /// the head first and the feet second; technique and passing split
    /// the rest. `pub(crate)` so the contract tests pin the shape
    /// without standing up a `MatchField`.
    pub(crate) fn press_transmission(composure01: f32, technique01: f32, passing01: f32) -> f32 {
        let resist = (composure01 * 0.5 + technique01 * 0.25 + passing01 * 0.25).clamp(0.0, 1.0);
        (1.0 - resist).powf(1.2)
    }

    /// How much a nearby leader's voice shields the passer from the
    /// press, 0..~0.22. The loudest organiser among teammates within
    /// 15 m counts (`on_field_leadership` — leadership-led, fatigue-
    /// aware, keeper voice included via its own branch); the damp
    /// scales with his composite. Zero when nobody worth hearing is in
    /// range or `OF_VOICE_DAMP_OFF=1`.
    fn voice_damp(
        field: &MatchField,
        passer_team_id: u32,
        passer_id: u32,
        passer_position: Vector3<f32>,
        minute: u32,
    ) -> f32 {
        use std::sync::OnceLock;
        static OFF: OnceLock<bool> = OnceLock::new();
        if *OFF.get_or_init(|| var("OF_VOICE_DAMP_OFF").is_ok()) {
            return 0.0;
        }
        const VOICE_RANGE: f32 = 120.0;
        let mut best = 0.0f32;
        for mate in field
            .players
            .iter()
            .filter(|q| q.team_id == passer_team_id && q.id != passer_id)
        {
            if (mate.position - passer_position).magnitude() > VOICE_RANGE {
                continue;
            }
            let lead = sc::on_field_leadership(mate, minute);
            if lead > best {
                best = lead;
            }
        }
        best * 0.22
    }

    /// Pressure on the passer at the moment of the strike, 0..1.
    /// Distance-of-the-nearest does the work — full effect with a man
    /// at contact range (≤8u = 1 m), nothing beyond 40u = 5 m — and a
    /// second body inside the radius adds the "no safe side to open
    /// onto" surcharge.
    ///
    /// 40u is the football-analytics "pressure event" convention (a
    /// defender within ~5 yards of the man on the ball), not a tuned
    /// number. It matters here because the engine's carriers release
    /// early: the carrier's own `is_under_immediate_pressure` gate is
    /// 5u, so almost no pass is struck with an opponent inside 3 m —
    /// measured at REACH=24u, a gain of 10 on the multiplier moved
    /// population pass accuracy by 0.1pp because press01 was ~0 at
    /// essentially every strike. The defender who ARRIVES during the
    /// backswing-plus-first-metres is the pressure a real passer feels,
    /// and at closing speed that is a 4-5 m starting distance.
    /// How far a snatched pass is thrown off its target on each axis, in
    /// units: up to 5 m, far enough that the man pressing him is as likely
    /// to get it as the man it was meant for.
    const SNATCH_THROW: f32 = 40.0;

    /// Chance a pass played with the press at `press01` is snatched off
    /// its target: his lapse rate for a pass, as hard as he is pressed.
    pub(crate) fn pressed_snatch_chance(
        passer: &MatchPlayer,
        state: Option<&PsychState>,
        press01: f32,
    ) -> f32 {
        ActionLapse::probability(LapseFamily::Pass, passer, state) * press01
    }

    pub(crate) fn pass_press01(
        players: &[MatchPlayer],
        passer_team_id: u32,
        passer_position: Vector3<f32>,
    ) -> f32 {
        const CONTACT: f32 = 8.0;
        const REACH: f32 = 40.0;
        let mut nearest = f32::MAX;
        let mut inside: u32 = 0;
        for q in players.iter().filter(|q| q.team_id != passer_team_id) {
            let d = (q.position - passer_position).magnitude();
            if d < REACH {
                inside += 1;
            }
            if d < nearest {
                nearest = d;
            }
        }
        if nearest >= REACH {
            return 0.0;
        }
        let closing = 1.0 - ((nearest - CONTACT) / (REACH - CONTACT)).clamp(0.0, 1.0);
        let crowd = if inside >= 2 { 0.3 } else { 0.0 };
        (closing + crowd).clamp(0.0, 1.0)
    }

    /// Strikes the pass. Returns whether the ball went up rather than
    /// along the deck — the shape a cross is booked by.
    fn handle_pass_to_event(
        event_model: PassingEventContext,
        field: &mut MatchField,
        context: &MatchContext,
        was_cross: bool,
    ) -> bool {
        let minute = sc::minute_from_ms(context.total_match_time);
        let rng = &context.rng;
        let aim = Self::pass_strike_aim(&event_model, field, minute);
        let max_position_error =
            Self::pass_error_budget(&event_model, &aim, field, context, minute, was_cross);
        let placement =
            Self::pass_placed_target(&event_model, &aim, max_position_error, field, context, rng);
        let launch = Self::pass_launch(&event_model, &aim, &placement, field, context, rng);
        Self::apply_pass_strike(
            &event_model,
            &aim,
            &placement,
            &launch,
            field,
            context,
            was_cross,
        );
        launch.trajectory_type.is_ballistic()
    }

    /// The passer's aim point, leading the receiver by a skill-scaled
    /// slice of the estimated flight.
    fn pass_strike_aim(
        event_model: &PassingEventContext,
        field: &mut MatchField,
        minute: u32,
    ) -> PassAim {
        // Only increment attempts here. `passes_completed` is bumped when
        // the intended receiver actually claims the ball (see
        // `handle_claim_ball_event`). Previously both were bumped at
        // emit-time, so the metric was "passes emitted" — 99% accuracy
        // regardless of whether the ball reached the target. Real-football
        // pass accuracy sits around 85%; the inflated metric hid the
        // fact that our possession loop wasn't losing the ball often
        // enough via wayward passes.
        if let Some(passer) = field.get_player_mut(event_model.from_player_id) {
            passer.statistics.passes_attempted += 1;
        }

        // Extract player skills and condition
        let player = field.get_player(event_model.from_player_id).unwrap();
        let passer_position = player.position;
        let passer_side = player.side;
        let passer_team_id = player.team_id;
        let skills = PassSkills::from_player(player, minute);

        // Calculate overall quality for accuracy - affected by condition
        let overall_quality = skills.overall_quality();

        // Calculate ideal target position — lead the pass toward receiver's movement
        let receiver_pos = event_model.pass_target;
        let receiver_velocity = field
            .get_player(event_model.to_player_id)
            .map(|p| p.velocity)
            .unwrap_or(Vector3::zeros());

        // Lead pass: target where the receiver will be when the ball
        // arrives. Ground-pass flight time is `distance * 0.015 * 1.15`
        // ÷ friction ≈ 70-95 ticks across short/medium passes. Elite
        // passers predict this correctly; poor passers under- or
        // over-estimate, so the lead itself is skill-dependent.
        //
        // Flight-time estimate: we aim `lead_ticks` ahead along the
        // receiver's current velocity, where `lead_ticks` = a fraction
        // of true flight time determined by vision + passing quality.
        //
        // A delivery aimed at a SPACE (a cross into a zone of the box)
        // skips this entirely: the aim point already encodes where the
        // runner is going, so leading it a second time would push the ball
        // through the back of the six-yard box.
        let pass_distance_est = (receiver_pos - passer_position).magnitude();
        let flight_time_est = (pass_distance_est * 0.85).clamp(25.0, 95.0);
        // Vision = how well we anticipate the receiver's run.
        // Passing = technical precision on the pass itself.
        let anticipation = (skills.vision * 0.6 + skills.passing * 0.4).clamp(0.0, 1.0);
        // Skilled passers lead fully; poor passers lead most of the way.
        // Widened base from 0.40 → 0.60 after the pass-accuracy audit
        // showed average-anticipation passers were under-leading by
        // enough that receivers arrived at the ball 3-6u short — just
        // outside the tightest receiver claim windows, enough passes
        // failed to push team accuracy to 72% instead of the 85% target.
        let lead_fraction = 0.60 + anticipation * 0.35; // 0.60..0.95
        let lead_ticks = if event_model.target_is_space {
            0.0
        } else {
            flight_time_est * lead_fraction * Self::pass_lead_scale()
        };
        let ideal_target = receiver_pos + receiver_velocity * lead_ticks;

        // Always use passer's position as pass origin — ball position may lag behind
        let pass_origin = passer_position;
        let ideal_pass_vector = ideal_target - pass_origin;
        let horizontal_distance = Self::calculate_horizontal_distance(&ideal_pass_vector);

        PassAim {
            passer_position,
            passer_side,
            passer_team_id,
            skills,
            overall_quality,
            ideal_target,
            pass_origin,
            horizontal_distance,
        }
    }

    /// How far off the ideal point the ball may be struck: the skill
    /// budget, the distance and delivery shape, and the man closing him
    /// down.
    fn pass_error_budget(
        event_model: &PassingEventContext,
        aim: &PassAim,
        field: &MatchField,
        context: &MatchContext,
        minute: u32,
        was_cross: bool,
    ) -> f32 {
        let skills = &aim.skills;
        // Skill-based targeting error.
        //
        // Concentration MODULATES the passing composite rather than
        // multiplying it down. As a bare product, `accuracy_factor` was
        // quadratic in a uniform attribute set — an all-10 player read
        // 0.24, an all-14 player 0.46 — so the entire population sat
        // bunched at the top of the error curve and only the last few
        // attribute points bought anything. Keeping the band at
        // 0.70..1.00 leaves concentration a real say (a lapse is worth
        // 30% of your accuracy) without collapsing the scale everyone
        // else is measured on.
        let accuracy_factor =
            (aim.overall_quality * (0.70 + 0.30 * skills.concentration)).clamp(0.0, 1.0);

        // Distance-based error, with the square of the distance: a long
        // ball is struck harder and in the air for longer, and real
        // completion falls away much faster than its length. Linear, a
        // 40 m ball missed by barely more than a 30 m one and long passes
        // completed 82% against a real 50-60%.
        let distance_error_factor = (aim.horizontal_distance / 250.0).powi(2).clamp(0.05, 4.0);

        // **The error has to be able to miss.**
        //
        // Everything downstream of this number — the receiver's claim at
        // `CONTROL_DISTANCE`, the first-touch stretch term, the
        // interception lane — reads a ball that is already at the
        // receiver's feet, so an error budget that cannot clear 12u is
        // an error budget that cannot change an outcome. The previous
        // `shortfall^1.5 * 9.0` topped out at 9.3u BEFORE distance
        // scaling and ~1.2 m after it at a typical 22 m pass: measured
        // with `OF_PIN=passing:20:1:out`, a 19-point swing in the
        // attribute across a whole side moved team pass accuracy
        // **0.6pp**, and pinning the whole passing / technique / vision
        // / concentration composite moved it the same 0.6pp. The
        // attribute was decorative.
        //
        // The exponent shapes where the cost lands — 1.8 keeps the top
        // half of the range cheap (a good passer's error grows slowly)
        // and makes the bottom expensive. At the mean 22 m pass, mean
        // radial arrival error by uniform attribute level:
        //
        //   20 → 0.03 m    16 → 0.13 m    14 → 0.22 m
        //   10 → 0.44 m     6 → 0.70 m     1 → 1.03 m
        //
        // The squads are measured against the standard of the match, so
        // a fourth-tier passer is judged against fourth-tier football and
        // the spread is WITHIN a match. `OF_PASS_SPREAD=<f32>` overrides.
        //
        // ⚠ This curve is NOT what makes passing skill matter, and
        // nothing here should be titrated as if it were.
        // `try_pass_target_claim` tests the receiver's distance to the
        // ball EVERY TICK while he runs at it, so the delivery does not
        // have to arrive near him — it has to arrive somewhere he can
        // get to before the window closes. Measured: raising the budget
        // until the mean arrival error was 3.3 m, more than double
        // `CONTROL_DISTANCE`, left team pass accuracy at 87.4% — dead
        // flat. Targeting error buys TIME, not turnovers. Until the
        // target's claim expires when the ball has overrun him, the
        // ceiling on this whole channel is ~2pp.
        let shortfall = (1.0 - accuracy_factor).clamp(0.0, 1.0);
        let skill_budget = 0.3 + shortfall.powf(1.8) * Self::pass_error_spread();
        let base_max_position_error = skill_budget * distance_error_factor;

        // Crossing-specific error multiplier. Crosses are a distinct
        // skill from open-play passing — a low-crossing winger sails
        // the ball over the target far more than their open-play passes
        // suggest. The PassEvaluator's `crossing > 0.4` gate decides
        // whether the player ENTERS the crossing state, but until now
        // execution used the same passing/technique/vision error
        // budget as any other pass. Result: a skill=1 winger somehow
        // hit crosses as accurately as their flat passes — unrealistic.
        //
        // The multiplier scales with `1 - crossing_skill`, so:
        //   crossing 0.95 (elite): ×1.0  (no extra error)
        //   crossing 0.50 (good):  ×1.25
        //   crossing 0.20 (poor):  ×1.80
        //   crossing 0.05 (lowest): ×2.10
        // Applied multiplicatively on top of the base error, so even
        // an elite passer's cross is somewhat looser than their
        // open-play pass at the same distance, which matches real
        // football where crosses are a notoriously low-percentage skill.
        let max_position_error = if was_cross {
            // A corner is delivered with the corner-taking composite, read
            // against the standard of the match like every other pass skill;
            // `corners` decides who takes them and, here, how well.
            let delivery = if field.ball.pass_origin_restart == PassOriginRestart::Corner {
                field
                    .get_player(event_model.from_player_id)
                    .map_or(skills.crossing, |taker| {
                        sc::set_piece_delivery(taker, minute)
                    })
            } else {
                skills.crossing
            };
            let crossing_shortfall = (1.0 - delivery).clamp(0.0, 1.0);
            // A CORNER is not an open-play cross. It is struck from a
            // stationary ball, unpressured, with the taker free to pick
            // their spot — so it should not inherit the full open-play
            // crossing penalty. It did, and because that penalty scales
            // with skill it hit youth football hardest: only 11.6% of
            // youth corner deliveries reached a centre-back's heading
            // range vs 19.3% at senior level (targeting was fine at both
            // — 99% were aimed AT a CB), which is most of why youth
            // defenders scored 4% of goals against a real ~10%.
            let cross_multiplier = if field.ball.pass_origin_restart == PassOriginRestart::Corner {
                1.0 + crossing_shortfall.powf(1.2) * 0.35
            } else {
                1.0 + crossing_shortfall.powf(1.2) * 1.2
            };
            // Not every cross is equally hard. A pull-back from the byline
            // is a short square ball; a whipped delivery that has to drop
            // inside the six-yard box ahead of a keeper is the hardest ball
            // in the game. `CrossType::difficulty` carries that spread so
            // the delivery MIX matters, not just the crosser's rating.
            let type_difficulty = event_model
                .cross_type
                .map(|ct| ct.difficulty())
                .unwrap_or(1.0);
            // …and the wind carries a high ball off its line.
            base_max_position_error
                * cross_multiplier
                * type_difficulty
                * (1.0 - context.conditions.cross_accuracy)
        } else if event_model.reason == "DEF_COUNTER_ATTACK" {
            // Counter-attack outlet: the passer just won the ball and
            // had a clear moment to look up. Real football's "the
            // unpressed long ball" is a high-completion pass — the
            // passer isn't being closed down because the opposition
            // hasn't reorganised yet. Tightened 0.50 → 0.35 because
            // the 0.50 multiplier still produced 30-40% turnover on
            // long counter balls (the long-distance distance_error
            // multiplied through), and the resulting failed counters
            // burned weak team's possession faster than the safe-pass
            // baseline they were replacing. A real counter-attack
            // outlet completes ~75% of the time; 0.35 brings the
            // engine closer to that band without crossing into elite-
            // through-ball territory.
            base_max_position_error * 0.35
        } else {
            base_max_position_error
        };

        // ── EXECUTION UNDER PRESSURE ─────────────────────────────────
        // Everything above prices the striker in isolation; this prices
        // the man closing him down — as an ABSOLUTE addition, because a
        // hurried ball misses by a metre-plus at any pass distance (see
        // `PASS_PRESS_ERROR_GAIN` for why a multiplier measured null).
        // The addition reuses the base curve's passing-led skill budget
        // and gates it through the composure-led transmission, so the
        // elite passer under press keeps his level and the poor one
        // sprays. A corner or free-kick taker is unpressed by geometry
        // (opponents retreat), so dead balls pay nothing without
        // needing a special case.
        let press01 = Self::pass_press01(&field.players, aim.passer_team_id, aim.passer_position);
        if press01 <= 0.0 {
            return max_position_error;
        }
        // A leader within earshot talks the man on the ball
        // through the press — "time", "man on", "turn". The
        // voice reduces how much of the pressure reaches the
        // strike, not the pressure itself. This is
        // `leadership`'s one on-pitch execution channel: its
        // other hosts (shape organisation ±15%, chaos damp) are
        // deliberately narrow team-level bands, and a 6:18 pin
        // across a side measured +0.25 — null. The attribute's
        // heavyweight usage is out-of-match by design
        // (chemistry, dressing room, captaincy); this term is
        // the honest in-match complement, not a scoreline dial.
        // `OF_VOICE_DAMP_OFF=1` disables exactly.
        let press01 = press01
            * (1.0
                - Self::voice_damp(
                    field,
                    aim.passer_team_id,
                    event_model.from_player_id,
                    aim.passer_position,
                    minute,
                ));
        // The press is beaten in the head first, so his head
        // decides how much of it reaches the strike too.
        let transmission =
            Self::press_transmission(skills.composure, skills.technique, skills.passing)
                * ActionLapse::factor(
                    LapseFamily::Press,
                    context.psychology.get(event_model.from_player_id),
                );
        max_position_error + press01 * transmission * skill_budget * Self::pass_press_gain()
    }

    /// Add the skill and mishit error draws, keep the target in play, and
    /// bend a lofted delivery back onto it.
    fn pass_placed_target(
        event_model: &PassingEventContext,
        aim: &PassAim,
        max_position_error: f32,
        field: &mut MatchField,
        context: &MatchContext,
        rng: &MatchRng,
    ) -> PassPlacement {
        let mut target_error_x = rng.jitter(0.0, max_position_error);
        let mut target_error_y = rng.jitter(0.0, max_position_error);

        // Miskick chance — heavily gated by technique. Elite technique
        // basically never miskicks; poor technique (≤6) fires wild ~8%
        // of the time (5th-power curve concentrates miskicks among
        // genuinely unskilled players). Previous cubic curve produced
        // ~5% even for average players, which muddied the skill signal.
        let miskick_chance = (1.0 - aim.skills.technique).powi(5) * 0.25;
        if rng.random_range(0.0f32..1.0) < miskick_chance {
            target_error_x += rng.random_range(-8.0f32..8.0);
            target_error_y += rng.random_range(-8.0f32..8.0);
        }

        // A passer rushed by the press snatches at it. Not the miskick a
        // poor technician hits anywhere — the one a nervous man hits when
        // the man is on him. The draw is taken whatever the switch says,
        // so the seeded stream stays aligned between the A/B arms.
        if let Some(passer) = field.get_player(event_model.from_player_id) {
            let press01 =
                Self::pass_press01(&field.players, aim.passer_team_id, aim.passer_position);
            let lapse =
                Self::pressed_snatch_chance(passer, context.psychology.get(passer.id), press01);
            let snatched = rng.random_range(0.0f32..1.0) < lapse;
            #[cfg(feature = "match-logs")]
            if press01 > 0.0 {
                LapseDiag::note(LapseFamily::Pass, snatched);
            }
            if snatched {
                target_error_x += rng.random_range(-Self::SNATCH_THROW..Self::SNATCH_THROW);
                target_error_y += rng.random_range(-Self::SNATCH_THROW..Self::SNATCH_THROW);
            }
        }

        // The radial the ball will arrive OFF its ideal point — stashed
        // on the ball so the first-touch resolver can price receiving a
        // wayward delivery (see `pending_pass_error`). Swing is excluded
        // on purpose: a swung cross is aimed off and bent BACK onto its
        // target, so it arrives where it was meant to.
        field.ball.pending_pass_error =
            (target_error_x * target_error_x + target_error_y * target_error_y).sqrt();
        // The spot the receiver is running to, which is what the ball
        // has to reach for the pass to stay his. Kept alongside the
        // error rather than derived from it because the ball's ARRIVAL
        // misses for reasons the targeting jitter never sees — a
        // mis-weighted strike dies short or runs through, and that is
        // as much a bad pass as a sprayed one.
        field.ball.pending_pass_aim = Some(aim.ideal_target);

        let mut actual_target = Vector3::new(
            aim.ideal_target.x + target_error_x,
            aim.ideal_target.y + target_error_y,
            0.0,
        );
        Self::keep_pass_target_in_play(
            &mut actual_target,
            aim.passer_position,
            aim.passer_side,
            field.size.width as f32,
        );

        // ── SWING ────────────────────────────────────────────────────
        // An aerial cross is whipped, and whether it swings in toward
        // goal or away from it is the difference between a ball the
        // keeper can come for and one he cannot. As with a curled shot,
        // the delivery is aimed OFF the target and bent back onto it —
        // the ball genuinely arcs across the box, but the crosser still
        // hits what he meant to hit.
        //
        // Sign is unbiased (in-swinger vs out-swinger), so this adds
        // shape rather than a systematic drift.
        let swing_units = match event_model.cross_type {
            Some(ct) if ct.is_lofted() => {
                let sign: f32 = if rng.random_range(0.0f32..1.0) < 0.5 {
                    -1.0
                } else {
                    1.0
                };
                // Up to ~2 m of swing for an elite crosser; a poor one
                // barely bends it because he cannot get across the ball.
                sign * rng.random_range(0.25f32..1.0) * 16.0 * aim.skills.crossing
            }
            _ => 0.0,
        };
        let swing_perp = if swing_units.abs() > f32::EPSILON {
            Vector3::new(
                actual_target.x - aim.pass_origin.x,
                actual_target.y - aim.pass_origin.y,
                0.0,
            )
            .try_normalize(1.0e-4)
            .map(|d| Vector3::new(-d.y, d.x, 0.0))
        } else {
            None
        };
        if let Some(perp) = swing_perp {
            actual_target -= perp * swing_units;
        }

        let actual_pass_vector = actual_target - aim.pass_origin;
        let actual_horizontal_distance = Self::calculate_horizontal_distance(&actual_pass_vector);

        PassPlacement {
            actual_target,
            swing_units,
            actual_horizontal_distance,
        }
    }

    /// SAFETY: keep pass target away from BOTH goals.
    /// Own goal: obvious — no one passes into their own net.
    /// Opposing goal: a pass aimed within a few yards of the opponent
    /// goal line with even a small error scoots straight into the net
    /// as an unowned ball → `check_goal` credits the passer → logged
    /// as a "goal" that never involved a Shoot event. Logs showed
    /// 10-15 of these per team per match, which was the primary
    /// source of 20+ goal scorelines. Passes should always land in
    /// playable space — clearances and shots have their own explicit
    /// paths for getting the ball across a goal line.
    fn keep_pass_target_in_play(
        actual_target: &mut Vector3<f32>,
        passer_position: Vector3<f32>,
        passer_side: Option<PlayerSide>,
        field_width: f32,
    ) {
        let goal_safety_margin = 20.0;
        match passer_side {
            Some(PlayerSide::Left) => {
                // Own goal at x ≈ 0; opposing goal at x ≈ field_width.
                if actual_target.x < goal_safety_margin {
                    actual_target.x = passer_position.x.max(goal_safety_margin);
                }
                if actual_target.x > field_width - goal_safety_margin {
                    actual_target.x = field_width - goal_safety_margin;
                }
            }
            Some(PlayerSide::Right) => {
                // Own goal at x ≈ field_width; opposing goal at x ≈ 0.
                if actual_target.x > field_width - goal_safety_margin {
                    actual_target.x = passer_position.x.min(field_width - goal_safety_margin);
                }
                if actual_target.x < goal_safety_margin {
                    actual_target.x = goal_safety_margin;
                }
            }
            _ => {}
        }
    }

    /// Solve the launch: ground pace, or a ballistic arc when the shape
    /// calls for it, then the weight of the strike.
    fn pass_launch(
        event_model: &PassingEventContext,
        aim: &PassAim,
        placement: &PassPlacement,
        field: &MatchField,
        context: &MatchContext,
        rng: &MatchRng,
    ) -> PassLaunch {
        let actual_pass_vector = placement.actual_target - aim.pass_origin;

        // Rolling delivery speed — the pace a ground pass has to leave the
        // foot at to arrive. The trajectory solver below either uses this
        // as-is (driven / ground balls) or replaces it with a ballistic
        // solution (lofted balls).
        let rolling_velocity = Self::calculate_horizontal_velocity(
            &actual_pass_vector,
            event_model.pass_force,
            &context.conditions,
        );

        // Determine trajectory type based on context, not just distance
        let passer = field.get_player(event_model.from_player_id).unwrap();
        let passer_team_id = passer.team_id;
        let passer_is_goalkeeper = passer.tactical_position.current_position.is_goalkeeper();

        // A modelled cross carries its own shape. Everything else is
        // chosen from lane traffic and distance. Keeping these separate is
        // the whole point — see the `TrajectoryType::Cross` doc.
        let trajectory_type = match event_model.cross_type {
            Some(ct) => TrajectoryType::Cross(ct),
            None => Self::select_trajectory_type_contextual(
                placement.actual_horizontal_distance,
                &aim.skills,
                rng,
                &aim.passer_position,
                &placement.actual_target,
                passer_team_id,
                &field.players,
            ),
        };

        // Goalkeeper long kicks must always be high arcs (goal kicks from
        // penalty area). Threshold rescaled with the bands above: 60u was
        // 7.5 m, so a keeper rolling the ball to a centre-back's feet was
        // being told to launch it. 240u = 30 m is a genuine long kick.
        //
        // The keeper's old `max_z * 1.5` height bonus is gone with the rest
        // of the height model — the solver now derives the height from the
        // range, and if the range is beyond what the gravity constant
        // permits it drives the ball instead (see `calculate_pass_velocity`).
        let trajectory_type =
            if passer_is_goalkeeper && placement.actual_horizontal_distance > 240.0 {
                TrajectoryType::HighArc
            } else {
                trajectory_type
            };

        // Solve the whole launch vector at once — see
        // `calculate_pass_velocity` for why the z-component can never be
        // computed independently of the horizontal one.
        let mut final_velocity = Self::calculate_pass_velocity(
            &actual_pass_vector,
            &rolling_velocity,
            trajectory_type,
            &aim.skills,
            rng,
        );

        // Check for NaN or infinity
        if final_velocity.x.is_nan()
            || final_velocity.y.is_nan()
            || final_velocity.z.is_nan()
            || final_velocity.x.is_infinite()
            || final_velocity.y.is_infinite()
            || final_velocity.z.is_infinite()
        {
            // Fallback to a safe default velocity. The `z` is an apex in
            // metres solved into a launch speed, not a raw number — the
            // 0.3 this used to carry meant a 46 m apex.
            let safe_direction = actual_pass_vector.normalize();
            final_velocity = Vector3::new(
                safe_direction.x * 1.5,
                safe_direction.y * 1.5,
                Ball::launch_speed_for_apex(1.5),
            );
        }

        // **The weight of it.** The error above is where the pass goes; this
        // is how hard it was hit, and a poor passer over- and under-hits.
        // It used to be drawn into `pass_force`, which the pace model folds
        // into a ±10% fine-tune, so it moved the delivery by a percent or
        // two and every pass in the match arrived perfectly weighted.
        let weight = rng.jitter(
            1.0,
            (1.0 - aim.overall_quality) * Self::pass_weight_spread(),
        );
        final_velocity.x *= weight;
        final_velocity.y *= weight;

        // Safety net only — `calculate_pass_velocity` is budgeted by
        // construction, so this should never bind. It clamps the
        // HORIZONTAL speed alone, along its own direction, and leaves the
        // height out of it.
        //
        // Never clamp the magnitude of a ballistic vector. That is what
        // broke the pass model: `v * (CAP / |v|)` shrinks the forward
        // component along with the vertical one, and because range goes as
        // v² a modest-looking ×0.42 rescale left 18% of the distance. A
        // goalkeeper's 50 m kick came out as a 4 m-high pop that landed
        // 1.8 m from his own boot, which then fed a pick-up → kick →
        // pick-up cycle he never escaped.
        let horizontal_sq =
            final_velocity.x * final_velocity.x + final_velocity.y * final_velocity.y;
        if horizontal_sq > Self::MAX_PASS_VELOCITY * Self::MAX_PASS_VELOCITY {
            let scale = Self::MAX_PASS_VELOCITY / horizontal_sq.sqrt();
            final_velocity.x *= scale;
            final_velocity.y *= scale;
        }

        #[cfg(feature = "match-logs")]
        Self::note_pass_flight(
            event_model,
            aim,
            placement,
            final_velocity,
            trajectory_type,
            field,
        );

        PassLaunch {
            velocity: final_velocity,
            trajectory_type,
        }
    }

    /// The delivery-shape census for one struck pass. Diagnostic only.
    #[cfg(feature = "match-logs")]
    fn note_pass_flight(
        event_model: &PassingEventContext,
        aim: &PassAim,
        placement: &PassPlacement,
        final_velocity: Vector3<f32>,
        trajectory_type: TrajectoryType,
        field: &MatchField,
    ) {
        let traffic = Self::scan_passing_lane(
            &aim.passer_position,
            &placement.actual_target,
            aim.passer_team_id,
            &field.players,
        );
        let traffic_lifted = event_model.cross_type.is_none()
            && traffic.nearest < f32::MAX
            && !matches!(
                trajectory_type,
                TrajectoryType::Ground | TrajectoryType::LowDriven
            );
        let backward = aim.passer_side.is_some_and(|s| {
            s.forward_delta(aim.passer_position.x, placement.actual_target.x) < -8.0
        });
        let field_w = field.size.width as f32;
        let field_h = field.size.height as f32;
        let centre_y = field_h * 0.5;
        let wide = (placement.actual_target.y - centre_y).abs() > field_h * 0.30;
        let in_opp_box = |p: &Vector3<f32>| {
            let depth = match aim.passer_side {
                Some(PlayerSide::Left) => field_w - p.x,
                Some(PlayerSide::Right) => p.x,
                None => f32::MAX,
            };
            depth < 132.0 && (p.y - centre_y).abs() < 161.0
        };
        let into_box = event_model.cross_type.is_none()
            && in_opp_box(&placement.actual_target)
            && !in_opp_box(&aim.passer_position);
        FlightDiag::note_pass(
            placement.actual_horizontal_distance,
            trajectory_type.diag_index(),
            traffic_lifted,
            Ball::apex_for_launch(final_velocity.z.max(0.0)),
            backward,
            wide,
            into_box,
        );
    }

    /// Apply the strike to the ball: velocity, swing spin, release and
    /// the receiver's in-flight protection.
    #[cfg_attr(not(feature = "match-logs"), allow(unused_variables))]
    fn apply_pass_strike(
        event_model: &PassingEventContext,
        aim: &PassAim,
        placement: &PassPlacement,
        launch: &PassLaunch,
        field: &mut MatchField,
        context: &MatchContext,
        was_cross: bool,
    ) {
        let final_velocity = launch.velocity;
        let passer = field.get_player(event_model.from_player_id).unwrap();
        let passer_is_goalkeeper = passer.tactical_position.current_position.is_goalkeeper();
        // Apply ball physics
        field.ball.velocity = final_velocity;

        // Rotation that produces the swing solved for above. With a
        // constant lateral acceleration `a` over flight time `T` the
        // deflection is `d = ½aT²`, and the Magnus term contributes
        // `a_perp = C·ω_z·|v|`, so `ω_z = 2·d·|v| / (C·dist²)`. Solving it
        // from the deflection rather than picking a spin figure is what
        // guarantees the ball still arrives where the crosser aimed.
        // Solved, then CLAMPED — `dist²` in the denominator means a short
        // delivery asked to swing asks for a physically impossible
        // rotation, and an unclamped Magnus force is a catapult. See
        // `SpinModel::clamped`.
        field.ball.spin = if placement.swing_units.abs() > f32::EPSILON {
            let speed =
                (final_velocity.x * final_velocity.x + final_velocity.y * final_velocity.y).sqrt();
            if speed > 0.05 && placement.actual_horizontal_distance > 1.0 {
                SpinModel::clamped(Vector3::new(
                    0.0,
                    0.0,
                    2.0 * placement.swing_units * speed
                        / (SpinModel::MAGNUS_COEFF
                            * placement.actual_horizontal_distance
                            * placement.actual_horizontal_distance),
                ))
            } else {
                Vector3::zeros()
            }
        } else {
            Vector3::zeros()
        };

        // Remember who put this ball into play, from where. Two consumers:
        // the degenerate self-recollect cycle (`blocked_recollect_player`)
        // and, when the releaser is a keeper, Law 12's second-touch bar.
        field.ball.note_release(
            event_model.from_player_id,
            aim.passer_position,
            context.current_tick(),
        );
        // A deliberate kick by a field player arms the back-pass
        // prohibition against his own keeper. A keeper's own distribution
        // does not — that is the second-touch rule above, and
        // `is_backpass_to` excludes him from his own bar anyway.
        if !passer_is_goalkeeper {
            #[cfg(feature = "match-logs")]
            {
                field.ball.touch_kind_hint = Some(if was_cross {
                    TouchKind::Cross
                } else {
                    TouchKind::Pass
                });
            }
            field.ball.note_deliberate_kick(
                event_model.from_player_id,
                aim.passer_team_id,
                context.current_tick(),
            );
        }

        // Record the passer in recent passers history before clearing
        // ownership. The team and tick ride along so the assist resolver
        // can tell a teammate's pass from an opponent's and a live chain
        // from a stale one.
        field.ball.record_passer(
            event_model.from_player_id,
            aim.passer_team_id,
            context.current_tick(),
        );

        field.ball.previous_owner = field.ball.current_owner;
        field.ball.current_owner = None;
        field.ball.pass_target_player_id = Some(event_model.to_player_id);

        // In-flight protection window — keeps the intended receiver's
        // 40u claim privilege live until the ball actually arrives.
        //
        // Why: ground passes decay at 0.985/tick (1.5% per tick). Solving
        // x(t) = v0(1 - 0.985^t)/0.015 with v0 = d × 0.015 × overshoot
        // gives an actual arrival time of ~135-170 ticks for a 30u pass,
        // ~190-260 for a 60u, ~260-340 for a 100u+. Prior window of
        // 40/60/80 ticks covered only the first 25-30% of the flight —
        // once it expired, anyone within 5u of the CURRENT (still mid-
        // flight) ball position could claim, and the chasing defender
        // typically beat the intended receiver to it. Population pass
        // accuracy sat at ~50% vs real-football ~85% for that reason.
        // Sizing the window to match the physical flight time keeps the
        // receiver's priority through arrival; defenders still get the
        // ball when the receiver doesn't actually reach the landing spot.
        // Size the window to the ball's ACTUAL flight rather than to a
        // distance band. Solving `d(T) = v0 (1 - k^T) / (1 - k)` for T
        // gives the tick the ball reaches its target; the fixed
        // 120/180/240 bands were hand-fitted to the old friction and
        // under-covered the longer, more realistic flights the fixed
        // `GROUND_FRICTION` produces. An expired window is not harmless:
        // it ends the receiver's exclusive claim mid-pass and lets the
        // ball be taken in open play — the same failure the shot path
        // had (see the `ticks_to_goal` window in `handle_shoot_event`).
        // 1.35 margin absorbs the receiver's last stride.
        //
        // Both legs read the DELIVERED velocity. They used to read the
        // pre-clamp horizontal speed, which after the magnitude rescale
        // was up to 5× what the ball actually left with — so the window
        // was sized for a 50 m flight the ball never made, and stayed
        // armed for four seconds over a ball lying still. Nothing but the
        // intended receiver may claim inside the window (see
        // `Ball::process_ownership`), so an oversized one is not a
        // harmless over-estimate: it freezes the ball in place while the
        // designated chaser jogs alongside it unable to touch it.
        // Lives in [`FlightProtection`] now, so the clearance, the punt
        // and the punch can be sized off the same physics instead of off
        // a flat 40-tick literal that expired two and a half seconds
        // before the ball came down.
        field.ball.flags.in_flight_state =
            FlightProtection::for_pass(final_velocity, placement.actual_horizontal_distance);
    }

    fn calculate_horizontal_distance(ball_pass_vector: &Vector3<f32>) -> f32 {
        (ball_pass_vector.x * ball_pass_vector.x + ball_pass_vector.y * ball_pass_vector.y).sqrt()
    }

    fn calculate_horizontal_velocity(
        ball_pass_vector: &Vector3<f32>,
        pass_force: f32,
        conditions: &EnvModifiers,
    ) -> Vector3<f32> {
        let horizontal_direction =
            Vector3::new(ball_pass_vector.x, ball_pass_vector.y, 0.0).normalize();
        let distance = (ball_pass_vector.x * ball_pass_vector.x
            + ball_pass_vector.y * ball_pass_vector.y)
            .sqrt();

        // The pace is the ball's own model — shared with the passer's lane
        // pricing, so the two see the same delivery. `pass_force`
        // (0.3-2.0) only fine-tunes it: skilled players weight the pass
        // better, normalised to 0.90-1.1 so it never drives the physics.
        let skill_modifier = 0.90 + (pass_force.clamp(0.3, 2.0) - 0.3) * 0.12;

        horizontal_direction * (Ball::pass_pace(distance, conditions) * skill_modifier)
    }

    /// There must be room to clip the ball over a marker. Estimate its
    /// height at the crossing from the same parabola the kick uses.
    fn lift_over_marker(distance: f32, along: f32, skills: &PassSkills) -> f32 {
        if along <= 0.0 || along >= distance {
            return 0.0;
        }
        let shape = if distance < 200.0 {
            TrajectoryType::Chip
        } else {
            TrajectoryType::MediumArc
        };
        let share = along / distance;
        let height = 4.0 * share * (1.0 - share) * Self::target_apex(shape, distance);
        let clearance = ((height - 1.0) / 1.5).clamp(0.0, 1.0);
        let execution = (skills.technique + skills.passing) * 0.5;
        clearance * skills.vision * execution
    }

    /// Pick the shape of a pass from how far it has to travel and whether
    /// a body is stood in the line of it. When clear, the odds of lifting
    /// the pass increase with its length from 25 to 60 metres.
    fn select_trajectory_type_contextual(
        horizontal_distance: f32,
        skills: &PassSkills,
        rng: &MatchRng,
        from_position: &Vector3<f32>,
        to_position: &Vector3<f32>,
        passer_team_id: u32,
        players: &[MatchPlayer],
    ) -> TrajectoryType {
        let traffic = Self::scan_passing_lane(from_position, to_position, passer_team_id, players);
        let metres = horizontal_distance * 0.125;

        // 0 at 25 m → 1 at 60 m.
        let air = ((metres - 25.0) / 35.0).clamp(0.0, 1.0);
        // Of the lofted balls, the hoist takes over from the clip.
        let hoist = ((metres - 32.0) / 28.0).clamp(0.0, 1.0);
        // Of the balls on the deck, the drive takes over from the roll.
        let drive = ((metres - 12.0) / 20.0).clamp(0.0, 1.0);

        let lift = Self::lift_over_marker(horizontal_distance, traffic.nearest, skills);
        if lift > 0.0 && rng.bernoulli(lift * (1.0 - air)) {
            return if metres < 25.0 {
                TrajectoryType::Chip
            } else {
                TrajectoryType::MediumArc
            };
        }

        if rng.bernoulli(air) {
            // A poor striker of a long ball hoists it; a good one clips it
            // flatter and faster.
            let long_ball = (skills.long_shots + skills.vision + skills.crossing) / 3.0;
            let high_p = (hoist + (0.5 - long_ball) * 0.3).clamp(0.0, 1.0);
            return if rng.bernoulli(high_p) {
                TrajectoryType::HighArc
            } else {
                TrajectoryType::MediumArc
            };
        }

        if rng.bernoulli(drive) {
            TrajectoryType::LowDriven
        } else {
            TrajectoryType::Ground
        }
    }

    /// How far down the passing lane the closest opponent stands.
    ///
    /// Only active opponents can contest a delivery.
    fn scan_passing_lane(
        from_position: &Vector3<f32>,
        to_position: &Vector3<f32>,
        passer_team_id: u32,
        players: &[MatchPlayer],
    ) -> LaneTraffic {
        const LANE_WIDTH: f32 = 12.0; // Width of the passing lane corridor (accounts for player reach and movement)

        let lane = *to_position - *from_position;
        let pass_distance = lane.magnitude();
        let Some(pass_direction) = lane.try_normalize(1e-4) else {
            return LaneTraffic::default();
        };

        let mut traffic = LaneTraffic::default();
        for player in players {
            // Only count opponents
            if player.team_id == passer_team_id || player.off_pitch {
                continue;
            }

            // Vector from passer to player
            let to_player = player.position - *from_position;

            // Project player onto pass line to find closest point
            let projection_length = to_player.dot(&pass_direction);

            // Player must be between passer and target
            if projection_length < 0.0 || projection_length > pass_distance {
                continue;
            }

            // Calculate perpendicular distance to pass line
            let projection_point = *from_position + pass_direction * projection_length;
            let perpendicular_distance = (player.position - projection_point).magnitude();

            if perpendicular_distance < LANE_WIDTH {
                traffic.nearest = traffic.nearest.min(projection_length);
            }
        }
        traffic
    }

    /// How high, in metres, each delivery style is meant to peak.
    ///
    /// Apex is the knob a footballer actually turns — "keep it down",
    /// "clip it over him", "hang it up to the back post". It also happens
    /// to be the only one that is expressible here: the horizontal axis is
    /// in game units and the vertical one in metres (see
    /// `GRAVITY_PER_TICK`), so a launch ANGLE has no meaning, while an
    /// apex and a range between them pin the trajectory exactly.
    ///
    /// It replaces the old `calculate_max_z_velocity` height CAP, which was
    /// a knob on top of an independently-computed z velocity — one degree
    /// of freedom too many for a trajectory that is already determined, and
    /// the one that produced 68-84° launches on ordinary passes.
    ///
    /// Longer deliveries climb higher, as they must to hang up long enough
    /// to arrive.
    fn target_apex(trajectory_type: TrajectoryType, distance_units: f32) -> f32 {
        let metres = distance_units * 0.125;
        match trajectory_type {
            // Rolling — a couple of centimetres, so the ball rides bumps
            // rather than grinding along at exactly z = 0.
            TrajectoryType::Ground => 0.02,
            // Skimming drive: off the deck, never above the ankle. Not
            // required to arrive on the fly — it lands early and runs on.
            TrajectoryType::LowDriven => (0.06 + metres * 0.005).clamp(0.06, 0.30),
            // The workhorse lofted ball — over a leg, onto his chest.
            TrajectoryType::MediumArc => (1.0 + metres * 0.075).clamp(1.0, 5.0),
            // Cross, switch, goal kick. A 50 m kick peaks at 10 m and hangs
            // ~2.9 s, which is what a real one does.
            TrajectoryType::HighArc => (2.0 + metres * 0.16).clamp(2.0, 12.0),
            // Dinked over a defender standing right in front of you.
            TrajectoryType::Chip => (1.2 + metres * 0.12).clamp(1.2, 3.5),
            // The crossing model owns its own shape — a floated ball to
            // the back post and a driven ball across the six-yard line
            // are different deliveries, not one delivery with different
            // aim.
            TrajectoryType::Cross(ct) => ct.apex_metres(distance_units),
        }
    }

    /// Horizontal speed ceiling for a pass, in u/tick. 3.2 u/tick = 40 m/s
    /// — elite piledriver territory, never beaten by a real outfield pass,
    /// and the same figure `MAX_SHOT_VELOCITY` uses.
    ///
    /// Purely horizontal. With the vertical axis in metres the two
    /// components no longer share a scale, so there is no meaningful
    /// magnitude to cap — and, more to the point, no way for a magnitude
    /// cap to eat the forward pace again. It also sits under the ball's
    /// global `MAX_VELOCITY` (8.0), whose clamp DOES rescale.
    const MAX_PASS_VELOCITY: f32 = 3.2;

    /// Solve the full launch vector for a pass.
    ///
    /// The horizontal and vertical components of a kick are not independent
    /// — they are two projections of one trajectory — so they have to be
    /// produced together. The previous code computed them separately (a
    /// rolling speed here, a "z velocity" there), discovered the pair broke
    /// the speed cap, and rescaled the vector to fit. That is the bug behind
    /// every symptom in the pass model: rescaling preserves the launch
    /// ANGLE, and since range goes as v² it destroys the range. With z
    /// dominating the vector 5-10×, the surviving horizontal component was a
    /// fifth of what was intended and passes went up instead of forward.
    ///
    /// Two regimes, and neither one ever rescales:
    ///
    /// * **Ballistic** (lofted styles). Pick the apex, which fixes the
    ///   vertical speed and therefore the hang time; the horizontal speed
    ///   is then just `range / hang`, so the ball LANDS on its target.
    /// * **Driven** (flat styles, and any loft the horizontal cap cannot
    ///   buy). Keep the calibrated rolling delivery speed untouched and add
    ///   only the small lift the style asks for. The ball skims and rolls
    ///   in — which is what a driven pass does.
    ///
    /// Solving apex-first rather than angle-first is what makes this work
    /// across the two unit systems on the ball's axes (units horizontally,
    /// metres vertically — see `GRAVITY_PER_TICK`): both halves are derived
    /// from quantities that are meaningful on their own axis, and never
    /// from a ratio between them.
    fn calculate_pass_velocity(
        pass_vector: &Vector3<f32>,
        rolling_velocity: &Vector3<f32>,
        trajectory_type: TrajectoryType,
        skills: &PassSkills,
        rng: &MatchRng,
    ) -> Vector3<f32> {
        let distance = Self::calculate_horizontal_distance(pass_vector);
        let direction = Vector3::new(pass_vector.x, pass_vector.y, 0.0)
            .try_normalize(1e-4)
            .unwrap_or_else(|| Vector3::new(1.0, 0.0, 0.0));

        // Weighting error. A mis-hit delivery is under- or over-struck —
        // it drops short or sails long — so the error belongs on the
        // SPEED, not on the height. Loft is the harder skill, so the
        // lofted styles read the crossing / long-ball composite.
        let execution = match trajectory_type {
            // A dink over a defender is touch and nerve, not power.
            TrajectoryType::Chip => {
                (skills.technique * 0.5 + skills.flair * 0.25 + skills.passing * 0.25)
                    * skills.availability_factor
            }
            TrajectoryType::HighArc => {
                (skills.overall_quality() + skills.long_shots + skills.crossing) / 3.0
            }
            // A cross is struck with the crossing foot, so the weighting
            // reads the crossing skill first — an elite winger hangs the
            // ball where he means to; a full-back sails it through.
            TrajectoryType::Cross(_) => {
                (skills.crossing * 0.6 + skills.technique * 0.25 + skills.passing * 0.15)
                    * skills.availability_factor
            }
            _ => skills.overall_quality(),
        };
        let weighting = rng.jitter(1.0, (1.0 - execution) * 0.14);

        if trajectory_type.is_ballistic() {
            let planned = Self::target_apex(trajectory_type, distance);
            // A ball the planned arc cannot carry under the pace cap is
            // struck higher: with the pace capped, height is hang time and
            // hang time is range. Only the longest balls ever need it.
            for apex in [planned, planned * 1.5, planned * 2.0] {
                let vertical = Ball::launch_speed_for_apex(apex);
                if Ball::hang_ticks(vertical) <= 1.0 {
                    break;
                }
                // Solved against the drag the ball will actually fly
                // through: `distance / hang` is a drag-free parabola, and
                // every long ball landed a tenth of its length short. A
                // cross comes down through head height at its man rather
                // than landing at his feet: it is a ball to be attacked.
                let horizontal = match trajectory_type {
                    TrajectoryType::Cross(_) => {
                        Ball::launch_for_arrival(distance, vertical, 0.0, AerialReach::ATTACKED)
                    }
                    _ => Ball::launch_for_range(distance, vertical, 0.0),
                } * weighting;
                if horizontal.is_finite() && horizontal <= Self::MAX_PASS_VELOCITY {
                    return Vector3::new(
                        direction.x * horizontal,
                        direction.y * horizontal,
                        vertical,
                    );
                }
            }
            // The ball would have to be struck harder than a pass to cover
            // the ground before it lands, however high — drive it instead.
            // Falls through rather than launching something that cannot
            // reach.
        }

        // Driven / grounded. `rolling_velocity` is already sized to arrive
        // under friction, so it is used verbatim; the lift is whatever the
        // style asks for, which keeps the ball's shape sane without
        // stealing any of its forward pace.
        let lift_apex = match trajectory_type {
            TrajectoryType::Ground => Self::target_apex(TrajectoryType::Ground, distance),
            // A ground cross keeps its own shape — a driven ball skims the
            // grass, a cutback rolls. Falling back to the generic
            // LowDriven apex here would flatten the two into one delivery.
            TrajectoryType::Cross(ct) => ct.apex_metres(distance),
            // A loft that could not be bought still leaves the deck a
            // little — it is a driven ball, not a pass along the carpet.
            _ => Self::target_apex(TrajectoryType::LowDriven, distance),
        };
        let lift = Ball::launch_speed_for_apex(lift_apex) * rng.random_range(0.85..1.15);

        // A ground cross is struck HARD. `rolling_velocity` is weighted to
        // arrive at a pace a receiver can take, which is right for a pass
        // to feet and wrong for a ball fizzed across the six-yard box: the
        // danger of a driven cross is precisely that nobody has time on
        // it. Bounded by the same horizontal cap every pass respects.
        let pace = match trajectory_type {
            TrajectoryType::Cross(ct) => ct.ground_pace_scale(),
            _ => 1.0,
        };
        let driven = Vector3::new(rolling_velocity.x * pace, rolling_velocity.y * pace, 0.0);
        let speed = (driven.x * driven.x + driven.y * driven.y).sqrt();
        let scale = if speed > Self::MAX_PASS_VELOCITY {
            Self::MAX_PASS_VELOCITY / speed
        } else {
            1.0
        };

        Vector3::new(driven.x * scale, driven.y * scale, lift.max(0.0))
    }

    /// Records a possession gain on the claimant's team coach if this
    /// claim represents a team switch (previous owner was on the other
    /// team, or there was no previous owner). Used by `MatchCoach::can_shoot`
    /// to gate shots behind a build-up window.
    fn record_team_possession_if_switch(
        claimant_id: u32,
        field: &MatchField,
        context: &mut MatchContext,
    ) {
        let claimant_team = match field.players.iter().find(|p| p.id == claimant_id) {
            Some(p) => p.team_id,
            None => return,
        };
        let previous_team = field
            .ball
            .previous_owner
            .and_then(|pid| field.players.iter().find(|p| p.id == pid))
            .map(|p| p.team_id);
        let switched = previous_team != Some(claimant_team);
        if switched {
            let tick = context.current_tick();
            context
                .coach_for_team_mut(claimant_team)
                .record_possession_gain(tick);
        }
    }

    fn handle_claim_ball_event(player_id: u32, field: &mut MatchField, context: &mut MatchContext) {
        // A claim from out of reach is not a reception — it is a booking
        // that `Ball::move_to` cancels next tick, having already consumed
        // `pass_target_player_id` and the pass window with it. The
        // reception histogram says legitimate claims are 100% inside this
        // range, so nothing real is refused here.
        if !Self::can_take_possession(player_id, field) {
            return;
        }

        // Nobody claims a ball out of a goalkeeper's gloves.
        //
        // The sibling handlers (`secure_ball_for`, `handle_move_ball_event`)
        // have carried this guard for a while and this one never did. It has
        // not been reachable in practice — a gather sets `claim_cooldown` to
        // 700 ticks and the branch below refuses every claim while that runs
        // — but "unreachable behind a timer" is not the same as "cannot
        // happen", and the failure mode if the timer ever lapses first is
        // not a lost ball, it is a CORRUPT one: this path would hand an
        // outfielder a ball still flagged `held_in_hands`, which
        // `check_ball_ownership` then refuses to take off him for the rest
        // of the match. The keeper-possession census counts this at slot 9
        // and it reads zero; the guard is what keeps it there.
        if field.ball.held_in_hands && field.ball.current_owner != Some(player_id) {
            return;
        }

        // CLAIM COOLDOWN: Prevent rapid ping-pong between players
        // If the ball was just claimed by someone else, reject this claim
        const CLAIM_COOLDOWN_TICKS: u32 = 15; // ~250ms at 60fps - time before ball can change hands

        // IN-FLIGHT CHECK: If ball was just passed, only allow the intended receiver to claim
        // This prevents the passer from reclaiming via a stale ClaimBall event that was
        // generated before the PassTo event cleared ownership in the same tick
        if field.ball.flags.in_flight_state > 0 {
            if let Some(target_id) = field.ball.pass_target_player_id {
                if player_id != target_id {
                    return; // Reject claim from non-target during in-flight
                }
            } else {
                // Ball is in flight with no target (e.g., shot) - reject all claims
                return;
            }
        }

        // If there's a cooldown active and this player doesn't already own the ball
        if field.ball.claim_cooldown > 0
            && let Some(current_owner) = field.ball.current_owner
            && current_owner != player_id
        {
            // Ball was just claimed by someone else - reject this claim
            return;
        }

        // If there's already an owner and they're different from the claimer
        // Only allow the claim if enough time has passed (ownership_duration check)
        if let Some(current_owner) = field.ball.current_owner {
            if current_owner == player_id {
                // Already owns the ball (e.g. try_pass_target_claim already set ownership)
                // Don't reset previous_owner — it tracks who passed to us
                return;
            }

            let team = |id: u32| field.get_player(id).map(|p| p.team_id);
            if team(current_owner) != team(player_id) && !MatchContext::takeover_duel_off() {
                // A claim on an opponent's carried ball is a challenge,
                // decided as the scan's is, not won by waiting long enough.
                if !Self::claim_is_won(player_id, current_owner, field, context) {
                    return;
                }
            } else {
                // Reject if current owner hasn't held ball long enough
                // (prevents ping-pong).
                let min_duration = if field.ball.contested_claim_count > 3 {
                    60
                } else {
                    25
                };
                if field.ball.ownership_duration < min_duration {
                    return;
                }
            }

            // Allow claim with escalated cooldown
            #[cfg(feature = "match-logs")]
            context.defender_census.borrow_mut().tag_take(
                TakeRule::ClaimOwned,
                player_id,
                context.current_tick(),
            );
            field.ball.previous_owner = Some(current_owner);
            field.ball.current_owner = Some(player_id);
            Self::touch_on_taking(player_id, field, context.current_tick());
            Self::credit_take(player_id, Some(current_owner), field, context);
            field.ball.pass_target_player_id = None;
            field.ball.ownership_duration = 0;
            field.ball.contested_claim_count += 1;
            let cooldown = if field.ball.contested_claim_count > 6 {
                90
            } else if field.ball.contested_claim_count > 3 {
                45
            } else {
                CLAIM_COOLDOWN_TICKS
            };
            field.ball.claim_cooldown = cooldown;
            field.ball.flags.in_flight_state = cooldown as usize;
            return;
        }

        // No current owner - normal claim.
        Self::resolve_pending_pass_on_control(player_id, field, context);
        field.ball.previous_owner = field.ball.current_owner;
        field.ball.current_owner = Some(player_id);
        Self::touch_on_taking(player_id, field, context.current_tick());
        field.ball.pass_target_player_id = None;
        field.ball.ownership_duration = 0;
        field.ball.claim_cooldown = CLAIM_COOLDOWN_TICKS;
        field.ball.flags.in_flight_state = 30;
    }

    fn handle_move_ball_event(
        player_id: u32,
        ball_velocity: Vector3<f32>,
        field: &mut MatchField,
        context: &MatchContext,
    ) {
        // Nobody dribbles a ball out of a keeper's hands either.
        if field.ball.held_in_hands && field.ball.current_owner != Some(player_id) {
            return;
        }
        // Nor dribbles one he is nowhere near — this grants ownership as
        // well as setting a velocity, so it can strand the ball the same
        // way the catch did.
        if !Self::can_take_possession(player_id, field) {
            return;
        }
        let carrier = field.ball.current_owner;
        let taking = carrier != Some(player_id);
        field.ball.previous_owner = carrier;
        field.ball.current_owner = Some(player_id);
        if taking {
            let tick = field.ball.current_tick_cached;
            Self::touch_on_taking(player_id, field, tick);
            Self::credit_take(player_id, carrier, field, context);
        }
        // Carrying it, therefore not holding it.
        field.ball.held_in_hands = false;

        field.ball.velocity = ball_velocity;
    }

    fn handle_gain_ball_event(player_id: u32, field: &mut MatchField, context: &MatchContext) {
        let carrier = field.ball.current_owner;
        if !Self::secure_ball_for(player_id, field) {
            return;
        }
        Self::credit_take(player_id, carrier, field, context);
        Self::resolve_pending_pass_on_control(player_id, field, context);
        if let Some(team_id) = field.get_player(player_id).map(|p| p.team_id) {
            field.ball.note_possession(team_id);
        }
        field.ball.flags.in_flight_state = 100;
    }

    /// Settle the live pass window against a player who has just taken
    /// control of the ball.
    ///
    /// A teammate of the passer completes the pass — whether or not they
    /// were the intended target, and whichever route they took to the
    /// ball. This used to live only in the `ClaimBall` handler, so the
    /// other two ways a player gains control (`GainBall`, `TakeBall`)
    /// silently booked the pass as a failure: they set ownership and
    /// nulled `pass_target_player_id` without ever looking at the pass
    /// window. With deliveries no longer credited on contact at 100u,
    /// those two routes carry a large share of real receptions, and the
    /// omission was the single biggest term in the measured pass
    /// accuracy.
    ///
    /// Keys off `pending_pass_passer` rather than `pass_target_player_id`
    /// because the target flag gets nulled by many unrelated paths
    /// (set-pieces, clearances, save handoffs) while the passer flag
    /// tracks the real pass window.
    pub(crate) fn resolve_pending_pass_on_control(
        player_id: u32,
        field: &mut MatchField,
        context: &MatchContext,
    ) {
        let Some(passer_id) = field.ball.pending_pass_passer else {
            return;
        };
        if passer_id == player_id {
            return;
        }
        let same_team = field
            .players
            .iter()
            .find(|p| p.id == player_id)
            .and_then(|claimant| {
                field
                    .players
                    .iter()
                    .find(|p| p.id == passer_id)
                    .map(|passer| claimant.team_id == passer.team_id)
            })
            .unwrap_or(false);
        if same_team {
            // Single completion path, shared with `BallEvent::PassCompleted`
            // — increments `passes_completed`, classifies progressive /
            // cross / box-entry, and clears the metadata.
            #[cfg(feature = "match-logs")]
            CREDIT_CONTROL.fetch_add(1, Ordering::Relaxed);
            Self::credit_completed_pass(player_id, passer_id, field, context);
            Self::maybe_record_first_touch_loss(player_id, field, context);
            field
                .ball
                .note_possession_source(player_id, PossessionSource::PassReception);
        } else {
            // Opponent won the pass — accuracy window ends. A pass that went
            // astray is the passer's giveaway; one he read and collected is
            // still a turnover.
            let astray = field.ball.pass_went_astray();
            field.ball.clear_pending_pass_metadata();
            if astray {
                Self::lose_ball(passer_id, LapseFamily::Pass, field, context);
            } else {
                Self::note_turnover(passer_id, field, context);
            }
        }
    }

    /// The first shot an opponent gets away within the response window
    /// of a giveaway charges the giver, once. The charge is held on
    /// `pending_error_to_shot_player_id` so the goal handler can promote it
    /// if the attack converts — off this shot or a rebound.
    pub(crate) fn charge_giveaway_on_shot(
        shooter_team: Option<u32>,
        now_tick: u64,
        field: &mut MatchField,
        context: &mut MatchContext,
    ) {
        const ERROR_TO_SHOT_WINDOW_TICKS: u64 = 600; // ~6s
        let (Some(giver_id), Some(giver_team)) = (
            field.ball.last_giveaway_player_id,
            field.ball.last_giveaway_team_id,
        ) else {
            return;
        };
        let in_window =
            now_tick.saturating_sub(field.ball.last_giveaway_tick) <= ERROR_TO_SHOT_WINDOW_TICKS;
        if !in_window || field.ball.giveaway_charged || Some(giver_team) == shooter_team {
            return;
        }
        if let Some(giver) = field.get_player_mut(giver_id) {
            giver.statistics.add_error_leading_to_shot();
        }
        field.ball.giveaway_charged = true;
        field.ball.pending_error_to_shot_player_id = Some(giver_id);
        #[cfg(feature = "match-logs")]
        if let Some(family) = field.ball.last_giveaway_family {
            LapseDiag::note_charge(family, (now_tick / 6_000) as u32);
        }
        context
            .psychology
            .record_negative(giver_id, NegativeEvent::ErrorLeadingToShot, now_tick);
    }

    /// Stamp `giver_id` as having given the ball away through his own
    /// failed execution — see `Ball::stamp_giveaway`. Returns the zone he
    /// lost it in.
    pub(crate) fn give_away(
        giver_id: u32,
        family: LapseFamily,
        field: &mut MatchField,
        context: &MatchContext,
    ) -> Option<MatchZone> {
        let ball_pos = field.ball.position;
        let (team, zone) = field
            .get_player(giver_id)
            .map(|p| (p.team_id, Self::zone_for_player(p, ball_pos, context)))?;
        field.ball.stamp_giveaway(
            giver_id,
            team,
            context.current_tick(),
            zone.is_some_and(|z| z.is_own_box()),
            family,
        );
        zone
    }

    /// A giveaway the opposition already has hold of: stamped, and booked
    /// as a turnover.
    pub(crate) fn lose_ball(
        giver_id: u32,
        family: LapseFamily,
        field: &mut MatchField,
        context: &MatchContext,
    ) {
        Self::give_away(giver_id, family, field, context);
        Self::note_turnover(giver_id, field, context);
    }

    /// The ball has gone to the other side off `giver_id`: booked as a
    /// dangerous turnover when it was in his own third, so the rating docks
    /// it even if no shot follows.
    pub(crate) fn note_turnover(giver_id: u32, field: &mut MatchField, context: &MatchContext) {
        let ball_pos = field.ball.position;
        if let Some(zone) = field
            .get_player(giver_id)
            .and_then(|p| Self::zone_for_player(p, ball_pos, context))
            && (zone.is_own_box() || zone.is_own_third())
            && let Some(giver) = field.get_player_mut(giver_id)
        {
            giver.statistics.note_dangerous_turnover(zone);
        }
    }

    /// May `player_id` be handed the ball right now?
    ///
    /// The backstop behind every ownership grant that does NOT snap the
    /// ball to the player (`secure_ball_for` does, so it is exempt from
    /// the HORIZONTAL half — not from the vertical one, which it makes
    /// itself). `Ball::move_to` has always refused to track a ball to an
    /// owner beyond `MAX_OWNER_TRACK_DISTANCE` — the problem was that it
    /// refused a tick late, after the handler had zeroed the velocity,
    /// leaving a dead ball sitting in mid-pitch. Asking before anything
    /// is mutated gives the same answer while the ball is still flying.
    ///
    /// # …and on the vertical axis too
    ///
    /// This is the only reach test on the event path, and it used to
    /// measure the XY plane alone: `ClaimBall`, `GainBall`,
    /// `TacklingBall`, `MoveBall` and `BallOwnerChange` could all be
    /// granted a ball directly overhead however high it was. Decoded off
    /// one recording, `ClaimBall(207)` at 6.6 m and `ClaimBall(206)` at
    /// 5.9 m, from a tackling state whose own gate only asked whether the
    /// ball was in flight. Height is now
    /// [`PlayerReach`](crate::r#match::engine::ball::ball::PlayerReach)'s
    /// answer, and it is the player's own.
    ///
    /// Not a substitute for the states getting their own reach right: this
    /// is the net under them, and `reception_diag::GRANT_OUT_OF_REACH` is
    /// how many times a state asked for something impossible.
    fn can_take_possession(player_id: u32, field: &MatchField) -> bool {
        // A ball an engine-level aerial contest has awarded to SOMEBODY
        // ELSE is spoken for — the winner's header resolves it, and any
        // grant here (the keeper's state-machine gathers most of all —
        // his states bypass the claim scan entirely) re-rolls a duel the
        // contest already settled. The delivery trace showed exactly
        // this: won corner deliveries arrived and the defending keeper's
        // gather took the hanging ball off the winner's head within
        // ticks, every time.
        if field
            .ball
            .aerial_contest_winner
            .is_some_and(|w| w != player_id)
        {
            return false;
        }
        let Some(player) = field.players.iter().find(|p| p.id == player_id) else {
            return false;
        };
        if !player.can_play_ball() {
            return false;
        }
        if field.ball.within_possession_reach(player) {
            #[cfg(feature = "match-logs")]
            StrikeCensus::note_grant(GrantPath::EVENT, field.ball.position.z);
            return true;
        }
        #[cfg(feature = "match-logs")]
        GRANT_OUT_OF_REACH.fetch_add(1, Ordering::Relaxed);
        false
    }

    /// Taking the ball is touching it, and the ball's last touch is what
    /// the byline reads: a ball a defender won off an attacker and then
    /// lost over his own line was still the attacker's, a goal kick.
    /// A claim on an opponent's carried ball, decided as the challenge it
    /// is (`BlockChallenge`): his challenge is spent either way, a foul is
    /// whistled and a miss puts him down.
    fn claim_is_won(
        claimer: u32,
        carrier: u32,
        field: &mut MatchField,
        context: &mut MatchContext,
    ) -> bool {
        let (Some(challenger), Some(owner)) =
            (field.get_player(claimer), field.get_player(carrier))
        else {
            return false;
        };
        if !challenger.can_attempt_tackle() {
            return false;
        }
        let outcome = BlockChallenge::between(challenger, owner, context)
            .resolve(&context.rng, context.psychology.get(claimer));
        let missed = (outcome == TackleOutcome::Missed).then_some(ChallengeKind::Block);
        if let Some(player) = field.get_player_mut(claimer) {
            player.on_challenge_spent(missed);
        }
        if let TackleOutcome::Foul(severity) = outcome {
            Self::handle_commit_foul_event(
                FoulCommitted {
                    fouler: claimer,
                    fouled: carrier,
                    severity,
                    source: FoulSource::Tackle,
                    challenge: Some(ChallengeKind::Block),
                },
                field,
                context,
            );
        }
        outcome == TackleOutcome::Won
    }

    fn touch_on_taking(player_id: u32, field: &mut MatchField, tick: u64) {
        if let Some(team_id) = field.get_player(player_id).map(|p| p.team_id) {
            field.ball.record_touch(player_id, team_id, tick, true);
        }
    }

    /// A won ball goes to `player_id` — the chokepoint for `GainBall`,
    /// `TacklingBall` and `BallOwnerChange`. Inside his touch it is a touch
    /// where the ball is, leaving the contact at his pace; inside the
    /// owner-tracking cap it is his to collect and keeps its own motion;
    /// beyond that there is no ball for him to have won and the grant is
    /// refused. Returns whether he got it.
    fn secure_ball_for(player_id: u32, field: &mut MatchField) -> bool {
        let Some(player) = field.players.iter().find(|p| p.id == player_id) else {
            return false;
        };
        // **Nobody wins a tackle on a ball over his head** — not a rate but
        // whether the action is physically possible, on every path. See
        // [`PlayerReach::under_ceiling`].
        if !PlayerReach::under_ceiling(&field.ball, player) {
            #[cfg(feature = "match-logs")]
            GRANT_OUT_OF_REACH.fetch_add(1, Ordering::Relaxed);
            return false;
        }
        // A grant to somebody who was never at the ball. It used to be
        // written to his feet; it stays visible as
        // `reception_diag::SECURE_OUT_OF_REACH`.
        let gap = (player.position.x - field.ball.position.x)
            .hypot(player.position.y - field.ball.position.y);
        if gap > MAX_OWNER_TRACK_DISTANCE {
            #[cfg(feature = "match-logs")]
            SECURE_OUT_OF_REACH.fetch_add(1, Ordering::Relaxed);
            return false;
        }
        let touch = PlayerReach::can_touch(&field.ball, player).then(|| Carrier::of(player));
        // You cannot take the ball out of a goalkeeper's gloves.
        //
        // `held_in_hands` was enforced on the ownership layer — the claim
        // scan, the interception check — but NOT here, and this is the
        // chokepoint every tackle, gain-ball and owner-change event goes
        // through. So opponents kept stripping held balls, the keeper kept
        // re-gathering, and the counters show exactly that shape: 184
        // gathers a match against a real 8-12, at a mean hold of 1.74 s —
        // shorter than the two-second minimum a keeper is supposed to hold
        // for, which is only possible if it is being taken off him.
        //
        // Downstream that was the whole ball game: `carrier_id` suppresses
        // pressing while the ball is held, so a quarter of every match ran
        // with the defending half of the engine switched off.
        //
        // …and that includes his OWN. The test used to exempt the holder,
        // which reads as harmless until you notice what the last line of
        // this function does: it lowers `held_in_hands`. So any path that
        // re-secured the ball for the keeper already holding it opened his
        // gloves without anybody touching the ball — and all three callers
        // are "somebody won it at their feet", which is not something that
        // can happen to a ball nobody is allowed to touch.
        if field.ball.held_in_hands {
            return false;
        }
        #[cfg(feature = "match-logs")]
        if field.ball.cached_shot_target.is_some() {
            SHOT_CLAIMED.fetch_add(1, Ordering::Relaxed);
        }
        // ⚠ **The ball is never moved to him.** This used to be an
        // unconditional `ball.position = player.position; z = 0` — 41
        // relocations a match at a mean of 1.1 m, the most frequent in the
        // engine. A ball beyond his touch is his to collect: the TakeBall
        // override sends him to it (`should_force_takeball`).
        // He has the ball, so a throw-in in progress is over — and this
        // path records no touch, which is the only reason it has to say
        // so itself. See `Ball::settle_throw_in`.
        let team_id = field.get_player(player_id).map(|p| p.team_id);
        let tick = field.ball.current_tick_cached;
        field.ball.settle_throw_in(player_id, team_id, tick);
        #[cfg(feature = "match-logs")]
        StrikeCensus::note_grant(GrantPath::EVENT, field.ball.position.z);
        field.ball.previous_owner = field.ball.current_owner;
        field.ball.current_owner = Some(player_id);
        Self::touch_on_taking(player_id, field, tick);
        if let Some(loser) = field.ball.previous_owner.filter(|&id| id != player_id)
            && field
                .get_player(loser)
                .is_some_and(|p| Some(p.team_id) != team_id)
        {
            field.on_dispossessed(loser, tick);
        }
        field.ball.pass_target_player_id = None;
        if let Some(carrier) = touch {
            field.ball.touch(player_id, carrier);
        }
        field.ball.flags.in_flight_state = 0;
        field.ball.cached_shot_target = None;
        // Won at the feet — a tackle, an interception, a block. The
        // caught-ball path re-raises this immediately for the one case
        // that is genuinely a catch.
        field.ball.held_in_hands = false;
        true
    }

    /// The frame a strike is judged against: the centre of the goal the
    /// shooter is attacking.
    ///
    /// `target` is the striker's INTENT — the goal mouth for a shot at
    /// goal, a point upfield for a defensive clearance (those are
    /// dispatched as Shoot events too, and keep their own target). It
    /// used to be read straight into `goal_center`, i.e. as the middle
    /// of the goal, with the posts derived from it. Any aim offset the
    /// state machine had already applied therefore MOVED THE POSTS with
    /// it, and `handle_shoot_event`'s own placement roll added a second,
    /// independent offset on top. The two compounded: a confident
    /// finisher aimed ~46u (5.8 m) off centre — two metres outside the
    /// post — while the `on_target` check, reading the same displaced
    /// frame, reported the strike as hitting the target. Struck from the
    /// six-yard box that trajectory runs almost parallel to the goal
    /// line and dribbles out for a goal kick, which is what "he missed
    /// from two metres and the ball just stopped next to the goal" looks
    /// like from the stands.
    fn resolve_goal_frame(
        target: Vector3<f32>,
        shooter_side: Option<PlayerSide>,
        goal_positions: &GoalPosition,
    ) -> Vector3<f32> {
        let attacking_goal = match shooter_side {
            Some(PlayerSide::Left) => goal_positions.right,
            Some(PlayerSide::Right) => goal_positions.left,
            None => return target,
        };
        // Aimed INTO that goal mouth ⇒ the frame is the goal, wherever
        // inside it the player was trying to put the ball. Anything
        // else — a clearance hoofed upfield — keeps its own target.
        if (target - attacking_goal).magnitude() <= GOAL_MOUTH_HALF_WIDTH {
            attacking_goal
        } else {
            target
        }
    }

    /// How far off centre a shooter INTENDS to place the ball, bounded
    /// by the frame he is aiming into.
    ///
    /// A striker picks the corner he can actually hit: the intended
    /// point is pulled back inside the posts by most of his own spread,
    /// so aim + a typical error still lands between them. Unbounded, the
    /// intended point sat within ~4u (0.5 m) of the post at EVERY range
    /// for a good finisher, so the random band alone decided the outcome
    /// of chances the player had already done the hard part of creating.
    /// Only 0.75 of the spread is given back — ambitious placement still
    /// finds the side-netting, which is what the side-netting is for.
    ///
    /// ⚠ Currently reached only from tests: `handle_shoot_event` inlines the
    /// unbounded half of this and drops `max_y_error`, so the frame bound the
    /// tests below assert is NOT live in a match.
    #[allow(dead_code)]
    fn intended_corner_reach(placement_skill: f32, max_y_error: f32) -> f32 {
        let safe_reach =
            (GOAL_MOUTH_HALF_WIDTH - max_y_error * 0.75).max(GOAL_MOUTH_HALF_WIDTH * 0.20);
        (GOAL_MOUTH_HALF_WIDTH * (0.42 + placement_skill * 0.48)).min(safe_reach)
    }

    /// The upward launch of a shot, in metres per tick, that peaks it at
    /// `apex` metres. A ball struck from above that height — a header, a
    /// volley off the knee — is aimed DOWN instead, to cross at it: read as
    /// a climb from wherever the ball was, every header from head height
    /// rose another metre and sailed over the bar.
    fn shot_rise(apex: f32, from_height: f32, distance: f32, pace: f32) -> f32 {
        if apex >= from_height {
            return Ball::launch_speed_for_apex(apex - from_height);
        }
        let ticks = distance / pace.max(0.1);
        (apex - from_height) / ticks + 0.5 * GRAVITY_PER_TICK * ticks
    }

    /// The strike before it is aimed: shooter profile, goal frame,
    /// pressure and the wall. `None` means the ball is already on the
    /// line and merely needs the gentle push.
    fn shot_setup(
        shoot_event_model: &ShootingEventContext,
        field: &mut MatchField,
        context: &mut MatchContext,
    ) -> Option<ShotSetup> {
        // Half-width of the goal in game units — the engine's own
        // constant, not a copy of it, so the strike model and the
        // goal-line test can never disagree about where the posts are.
        const GOAL_WIDTH: f32 = GOAL_MOUTH_HALF_WIDTH;
        const MIN_SHOT_DISTANCE: f32 = 1.0; // Minimum distance to prevent NaN from normalization

        let minute = sc::minute_from_ticks(shoot_event_model.tick);
        let pre_distance = (shoot_event_model.target - field.ball.position).magnitude();

        // A direct free kick the wall stops is struck INTO the wall: aimed
        // through the man it hits at body height, and the block contest
        // takes it off him when it gets there. Deflecting it at the taker's
        // foot looped it on towards goal for the keeper to walk out and
        // catch.
        let wall_stopper = if shoot_event_model.shot_type == ShotType::DirectFreeKick {
            FoulResolver::wall_blocks_direct_fk(
                shoot_event_model.from_player_id,
                field,
                context,
                pre_distance,
            )
        } else {
            None
        };

        let shooter = Self::shot_shooter_snapshot(field, shoot_event_model.from_player_id);
        let condition_pct = shooter.condition_pct;
        let shooter_position = shooter.position;
        let shooter_side = shooter.side;
        let technique_skill = shooter.technique_skill;
        let finishing_skill = shooter.finishing_skill;
        let long_shot_skill = shooter.long_shot_skill;
        let shooter_team_id = shooter.team_id;
        let composure01 = shooter.composure01;

        let desperation = Self::shot_desperation(context, shooter_team_id, composure01, minute);

        let pressure = Self::shot_pressure(
            field,
            shoot_event_model.from_player_id,
            shooter_side,
            shooter_position,
        );
        let pressure_5u = pressure.close_5u;
        let pressure_10u = pressure.close_10u;
        let pressure_24u = pressure.ring_24u;

        let profile = Self::shot_skill_profile(
            shoot_event_model,
            field,
            minute,
            pre_distance,
            &pressure,
            condition_pct,
        );

        // The goal frame comes from the PITCH, never from the event.
        let goal_center = Self::resolve_goal_frame(
            shoot_event_model.target,
            shooter_side,
            &context.goal_positions,
        );

        // Calculate goal bounds
        let goal_left_post = goal_center.y - GOAL_WIDTH;
        let goal_right_post = goal_center.y + GOAL_WIDTH;

        // Calculate distance to goal
        let ball_to_goal_vector = goal_center - field.ball.position;
        let horizontal_distance = (ball_to_goal_vector.x * ball_to_goal_vector.x
            + ball_to_goal_vector.y * ball_to_goal_vector.y)
            .sqrt();

        if horizontal_distance < MIN_SHOT_DISTANCE {
            Self::shot_too_close_push(field, shoot_event_model, ball_to_goal_vector);
            return None;
        }

        let finisher_head = context
            .psychology
            .get(shoot_event_model.from_player_id)
            .copied();

        Some(ShotSetup {
            minute,
            shot_type: shoot_event_model.shot_type,
            force: shoot_event_model.force as f32,
            wall_stopper,
            shooter_position,
            shooter_side,
            shooter_team_id,
            technique_skill,
            finishing_skill,
            long_shot_skill,
            profile,
            goal_center,
            goal_left_post,
            goal_right_post,
            ball_to_goal_vector,
            horizontal_distance,
            pressure_5u,
            pressure_10u,
            pressure_24u,
            desperation,
            finisher_head,
        })
    }

    /// Snapshot the bits of shooter state the profile is built from, so
    /// the setup can read them without juggling overlapping borrows.
    fn shot_shooter_snapshot(field: &MatchField, shooter_id: u32) -> ShotShooter {
        let player = field.get_player(shooter_id).unwrap();
        ShotShooter {
            condition_pct: (player.player_attributes.condition as f32 / 10_000.0).clamp(0.0, 1.0),
            position: player.position,
            side: player.side,
            technique_skill: (player.skills.technical.technique / 20.0).clamp(0.1, 1.0),
            finishing_skill: (player.skills.technical.finishing / 20.0).clamp(0.1, 1.0),
            long_shot_skill: (player.skills.technical.long_shots / 20.0).clamp(0.1, 1.0),
            team_id: player.team_id,
            composure01: (player.skills.mental.composure / 20.0).clamp(0.0, 1.0),
        }
    }

    /// The ball is already at the goal: give it a gentle push rather than
    /// asking a normalisation to divide by nothing.
    fn shot_too_close_push(
        field: &mut MatchField,
        shoot_event_model: &ShootingEventContext,
        ball_to_goal_vector: Vector3<f32>,
    ) {
        let direction = if ball_to_goal_vector.x.abs() > 0.01 {
            Vector3::new(ball_to_goal_vector.x.signum(), 0.0, 0.0)
        } else {
            Vector3::new(1.0, 0.0, 0.0) // Default direction
        };
        field.ball.previous_owner = Some(shoot_event_model.from_player_id);
        field.ball.current_owner = None;
        field.ball.velocity = direction * 2.0; // Gentle push
        field.ball.flags.in_flight_state = 20;
    }

    /// Build the unified shot profile from the same inputs the pre-shot
    /// decision saw.
    fn shot_skill_profile(
        shoot_event_model: &ShootingEventContext,
        field: &MatchField,
        minute: u32,
        pre_distance: f32,
        pressure: &ShotPressure,
        condition_pct: f32,
    ) -> ShotSkillProfile {
        let inputs = ShotSkillInputs {
            distance: pre_distance,
            minute,
            condition_pct,
            pressure_count_5u: pressure.close_5u,
            pressure_count_10u: pressure.close_10u,
            // We don't have shot_clarity here, but `has_clear_shot` is
            // the gating signal the pre-shot xG used too.
            shot_clarity: 1.0,
            has_clear_shot: true,
            gk_distance: pressure.gk_distance,
            is_sprinting_or_recent_sprint: false,
            // Classified once, on the event, by `ShootingEventBuilder`.
            //
            // Passed through WHOLE. It used to be narrowed to the two
            // dead balls and everything else flattened to open play,
            // which is why `ShotType::Header` — set at five call sites
            // and resolved by the builder — reached the profile as a foot
            // shot: `heading` won the aerial duel and then `finishing`
            // struck the ball.
            shot_type: shoot_event_model.shot_type,
        };
        let player = field.get_player(shoot_event_model.from_player_id).unwrap();
        ShotSkillProfile::from_player(player, &inputs)
    }

    /// Desperation factor — the missing half of the chasing dynamic.
    /// The tactical layer already makes trailing teams shoot MORE
    /// (risk lift, PushForward/AllOutAttack); real football's
    /// counterweight is that they convert WORSE — snatched first-time
    /// finishes, shots through traffic, hero-ball from bad angles.
    /// (Documented as systematic xG underperformance when chasing.)
    /// Without the counterweight, the trailer's volume push converts
    /// at full quality, which manufactures equalizers and is one of
    /// the levers behind the measured +18pp draw-correlation surplus
    /// at equal strength. Continuous in deficit and clock; calm
    /// finishers (composure) shed up to half the penalty.
    fn shot_desperation(
        context: &MatchContext,
        shooter_team_id: u32,
        composure01: f32,
        minute: u32,
    ) -> f32 {
        if !context.behavioral_score_visible() {
            return 0.0;
        }
        let home_goals = context.score.home_team.get() as i16;
        let away_goals = context.score.away_team.get() as i16;
        let own_diff = if shooter_team_id == context.field_home_team_id {
            home_goals - away_goals
        } else {
            away_goals - home_goals
        };
        let deficit01 = ((-own_diff).max(0) as f32 / 2.0).min(1.0);
        // Onset aligned with the coach's PushForward window (55')
        // so every minute of elevated chasing VOLUME carries the
        // conversion counterweight. Score-blind A/B measurement
        // showed the score-reactive regime alone carries the whole
        // +17pp draw-correlation surplus — the volume half of the
        // chase was modeled without the quality half.
        let late01 = ((minute as f32 - 55.0) / 30.0).clamp(0.0, 1.0);
        // Scaled with the regime's gain, and it MUST be — this is the
        // conversion counterweight to the chasing VOLUME lift in
        // `compute_risk_appetite`. Leave it at full strength while the
        // volume half is turned down and the pairing inverts: a
        // trailing side would shoot no more than usual and convert
        // worse. See `MatchContext::SCORE_REACTION_GAIN`.
        deficit01 * late01 * (1.0 - composure01 * 0.5) * MatchContext::score_reaction_gain()
    }

    /// Pressure counts: scan opposing-side players close to the
    /// shooter. We don't have the StateProcessingContext grid here,
    /// so a small linear scan is used; the population of opponents
    /// is bounded (<=11) so the cost is negligible.
    fn shot_pressure(
        field: &MatchField,
        shooter_id: u32,
        shooter_side: Option<PlayerSide>,
        shooter_position: Vector3<f32>,
    ) -> ShotPressure {
        let mut pressure_5u: u32 = 0;
        let mut pressure_10u: u32 = 0;
        // Wider band for the recorded xG's pressure discount. 5u and 10u
        // are 0.63m and 1.25m — close enough to be standing on the
        // shooter's foot, and measured they are almost always zero, so a
        // discount built on them moved population xG by 2%. A defender
        // closing to ~3m is what a real xG model reads as pressure, and
        // it is what actually separates a free strike from a hurried
        // one. Kept separate rather than widening the two above, which
        // the shot-accuracy error model is calibrated against.
        let mut pressure_24u: u32 = 0;
        if let Some(side) = shooter_side {
            for other in field.players.iter() {
                if other.id == shooter_id {
                    continue;
                }
                if other.side == Some(side) {
                    continue;
                }
                let d = (other.position - shooter_position).magnitude();
                if d <= 5.0 {
                    pressure_5u += 1;
                }
                if d <= 10.0 {
                    pressure_10u += 1;
                }
                if d <= 24.0 {
                    pressure_24u += 1;
                }
            }
        }
        // Distance to opposing GK (any opponent goalkeeper).
        let gk_distance = field
            .players
            .iter()
            .filter(|p| p.side != shooter_side)
            .find(|p| {
                matches!(
                    p.tactical_position.current_position.position_group(),
                    PlayerFieldPositionGroup::Goalkeeper
                )
            })
            .map(|gk| (gk.position - shooter_position).magnitude());
        ShotPressure {
            close_5u: pressure_5u,
            close_10u: pressure_10u,
            ring_24u: pressure_24u,
            gk_distance,
        }
    }

    /// The aim band: how far off centre a shot may be struck, from the
    /// profile's random error scale and the pressure, body and distance
    /// multipliers.
    fn shot_error_budget(setup: &ShotSetup, context: &MatchContext) -> f32 {
        let profile = &setup.profile;
        let horizontal_distance = setup.horizontal_distance;
        let execution_skill = profile.execution_skill;
        // Overall shot accuracy now flows from the unified profile —
        // execution_skill is already skill-curved, fatigue-aware, and
        // pressure-discounted, so a 5/20 finisher tops out around
        // ~0.10 instead of inheriting elite spread through linear
        // blends. `on_target_skill_multiplier` adds the smoothstep
        // poor/elite shaping (poor_penalty knocks 20% off, elite_lift
        // adds 5%).
        let base_accuracy = profile.on_target_skill_multiplier * execution_skill;

        // Distance penalty multiplier for base_accuracy — close range should be very accurate
        let distance_penalty = if horizontal_distance > 200.0 {
            0.10
        } else if horizontal_distance > 150.0 {
            0.16
        } else if horizontal_distance > 100.0 {
            0.26
        } else if horizontal_distance > 70.0 {
            0.42
        } else if horizontal_distance > 50.0 {
            0.58
        } else if horizontal_distance > 30.0 {
            0.74
        } else if horizontal_distance > 15.0 {
            0.85
        } else {
            0.92
        };
        // Wind takes a long shot off its line; it barely touches a short one.
        const LONG_SHOT: f32 = 144.0;
        let wind = if horizontal_distance > LONG_SHOT {
            1.0 + context.conditions.shot_accuracy_long
        } else {
            1.0
        };
        let adjusted_accuracy = base_accuracy * distance_penalty * wind;

        // Base error: scaled by the unified profile's
        // `random_error_scale`, the per-shot pressure / body / condition
        // multipliers, and a distance term. Min-error floors are
        // boosted by `poor_penalty` so a 5/20 player has a hard floor
        // they can't aim under even at 6u.
        // Aim error is ANGULAR, so the lateral miss it produces at the
        // goal line grows with the distance the ball travels. The old
        // 0.75 floor flattened that below 60u (7.5 m): a two-metre
        // tap-in was sprayed exactly as widely as a strike from the
        // penalty spot, and at point-blank range that band alone decided
        // whether the ball went in or a metre wide. 0.18 leaves the
        // calibrated band from 60u outwards untouched and lets it fall
        // away properly underneath.
        let distance_error = (horizontal_distance / 80.0).clamp(0.75, 3.0);
        let pressure_error =
            1.0 + profile.pressure_penalty * 0.55 + (setup.pressure_5u as f32) * 0.04;
        let body_error = 1.0 + (1.0 - profile.body_control) * 0.30;
        let condition_error = 1.0 + profile.low_condition_penalty * 0.45;
        // Base y-error tightened progressively: 34 → 22 → 16. Goal
        // half-width 29u. With pressure / body / distance multipliers
        // stacking up to ~2.5×, even 22u resolved to a 35-50u random
        // band for many long shots — wider than the goal — and the
        // resulting on-target rate sat at ~22% vs real ~33%. 16u with
        // damped pressure / body / condition multipliers keeps spread
        // realistic for both clean strikes and scrambling ones.
        // NOT the lever for the population on-target rate, despite
        // setting the aim band. Measured 2026-08-08: 16 → 13.5 left the
        // rate at 28.3% (from 28.6%). At a 29u half-goal this band is
        // already tight enough that most aims land between the posts —
        // the rate is set by the explicit `wide_miss_chance` /
        // `over_bar_chance` / `miskick_probability` rolls below, which
        // fire independently of it.
        let max_y_error_raw = 16.0
            * distance_error
            * pressure_error
            * body_error
            * condition_error
            * profile.random_error_scale
            * (1.0 + setup.desperation * 0.38)
            * (1.0 - adjusted_accuracy * 0.55);
        let min_error = if horizontal_distance < 18.0 {
            3.0 + profile.poor_penalty * 3.0
        } else if horizontal_distance < 30.0 {
            4.0 + profile.poor_penalty * 4.0
        } else if horizontal_distance < 60.0 {
            6.0 + profile.poor_penalty * 5.5
        } else {
            8.5 + profile.poor_penalty * 7.5
        };
        max_y_error_raw.clamp(min_error, 60.0)
    }

    /// The dead-ball strike, when this is a penalty or a direct free
    /// kick: its placement, apex, pace and dip are decided by the kick
    /// model rather than the open-play aim.
    fn shot_dead_ball(
        shoot_event_model: &ShootingEventContext,
        setup: &ShotSetup,
        field: &MatchField,
        context: &mut MatchContext,
    ) -> Option<DeadBallStrike> {
        let rng = &context.rng;
        // Target placement — driven by `placement_skill`, and bounded by
        // the frame the shooter is aiming into (see
        // `intended_corner_reach`). Spec for the corner/centre split:
        //   central_rate = clamp(0.68 - placement_skill * 0.58, 0.10, 0.68)
        //
        // Resolved AFTER the error budget precisely so it can be bounded
        // by it.
        // A penalty is a miss until it goes in as one — the goal handler
        // takes it off again.
        let execution_skill = setup.profile.execution_skill;
        if shoot_event_model.shot_type == ShotType::Penalty {
            context
                .penalty_misses
                .push(shoot_event_model.from_player_id);
        }
        match shoot_event_model.shot_type {
            ShotType::Penalty => Some(PenaltyKick::strike(execution_skill, rng)),
            ShotType::DirectFreeKick => Some(FreeKickShot::strike(
                execution_skill,
                setup.horizontal_distance,
                (FreeKickBand::from_distance(setup.horizontal_distance) != FreeKickBand::Far)
                    .then_some(RestartShape::WALL_DISTANCE),
                // The line from the ball through the man it hits, carried
                // on to the goal line.
                setup
                    .wall_stopper
                    .and_then(|id| field.get_player(id))
                    .filter(|man| (man.position.x - field.ball.position.x).abs() > 1.0)
                    .map(|man| {
                        let ball = field.ball.position;
                        let reach = (setup.goal_center.x - ball.x) / (man.position.x - ball.x);
                        ball.y + (man.position.y - ball.y) * reach - setup.goal_center.y
                    }),
                rng,
            )),
            _ => None,
        }
    }

    /// Where the shot is aimed: the preferred corner, the skill error, the
    /// forced wide/miskick rolls, a deflection, the clamp and the curl.
    fn shot_placement(
        shoot_event_model: &ShootingEventContext,
        setup: &ShotSetup,
        field: &MatchField,
        context: &mut MatchContext,
    ) -> ShotPlacement {
        let dead_ball = Self::shot_dead_ball(shoot_event_model, setup, field, context);
        let rng = &context.rng;
        const GOAL_WIDTH: f32 = GOAL_MOUTH_HALF_WIDTH;
        let goal_center = setup.goal_center;
        let goal_left_post = setup.goal_left_post;
        let goal_right_post = setup.goal_right_post;
        let horizontal_distance = setup.horizontal_distance;
        let max_y_error = Self::shot_error_budget(setup, context);
        let placement_skill = setup.profile.placement_skill;
        let pressure_penalty = setup.profile.pressure_penalty;
        let ideal_y_target =
            Self::shot_ideal_y_target(dead_ball, placement_skill, goal_center.y, rng);

        // A dead ball's placement already carries its own error.
        let y_error = if dead_ball.is_some() {
            0.0
        } else {
            rng.random_range(-max_y_error..max_y_error)
        };
        let actual_y_target = ideal_y_target + y_error;

        // Wide-miss chance now leans on the unified profile so a
        // 5/20 finisher pulls shots wide far more often than an elite.
        // Real Opta on-target rate is ~33% across all distances;
        // calibrated downward to land population on-target near that.
        // Bases cut ~40% (0.030/0.060/0.100/0.150) 2026-08-08. This roll
        // and `over_bar_chance` are what actually set the population
        // on-target rate — the aim band above is tight enough that most
        // targets already fall between the posts, so tightening it moved
        // the rate 28.6% → 28.3% and nothing else. Measured 28.3%
        // against the real ~32-33% this model is written against, and
        // on-target volume is what caps goals/match: at 13.1 shots per
        // team a 32% rate lands 2.47 goals on the engine's own
        // arithmetic against the 2.21 it was producing.
        // Re-raised 2026-08-11, ~3.2x (0.018/0.036/0.060/0.090 -> below).
        //
        // The 2026-08-08 cut took these down ~40% to lift on-target from
        // 28.3% toward the real ~33%; the engine changed underneath them
        // since and the same bases were producing 43.8%.
        //
        // The `off-target causes` diagnostic (added alongside this) showed
        // why that was not a tuning miss but a modelling one: the three
        // forced-miss rolls between them pushed only 15% of shots off
        // target, so **83.4% of every shot struck left the boot aimed
        // between the posts and under the bar**. Real football is nowhere
        // near that — roughly 43% of shots are struck wide or over. The
        // aim band cannot fix it (documented above: tightening it
        // 16 -> 13.5 moved the rate 28.6% -> 28.3% and nothing else),
        // because at a 29u half-goal almost every aim already lands
        // between the posts. These rolls are the lever.
        //
        // Measured at 5x60 matches, this setting moves on-target
        // 43.8% -> 38.7% and on-frame-at-strike 83.4% -> 64%, and it
        // costs something: conversion of on-target shots rises
        // 31.6% -> 35.2% (real 30) and keeper save rate falls
        // 68.4% -> 64.8% (real 67). That is not the aim model being
        // wrong, it is the SHOT MIX: forcing shots off the frame removes
        // long-range attempts preferentially, so what survives is closer
        // and converts better. The engine strikes from **10.1 m on
        // average against a real ~17 m** — until shot SELECTION moves
        // out, a realistic aim model cannot land on-target at 33%
        // without distorting conversion. Pushing these bases a further
        // 25% was tried and reverted: on-target reached 39.2% but
        // conversion hit 40.8% and saves 59.2%, i.e. all cost, no gain.
        // Raised ~1.5x 2026-08-13, with `over_bar_base` below. Every
        // previous titration of this pair was made while ~73% of all
        // shots were being picked out of the air by a defender within a
        // tick of the strike (see `try_intercept`), so the population
        // these rolls were calibrated against was the ~11% of shots that
        // survived — and those were the short ones. With shots now
        // living their full flight, on-frame-at-strike measured 63%
        // against a real ~52% (Opta: ~33% on target plus ~19% blocked).
        let wide_base = Self::shot_wide_base(horizontal_distance);
        // ── WHO STRUCK IT ─────────────────────────────────────────────
        //
        // The two forced-miss rolls set the population on-target rate
        // between them (they account for 72% of every shot struck), and
        // the shooter barely entered either. Here it was an additive
        // `(1 - exec) * 0.05 + poor * 0.03` — at most **0.08** against a
        // distance base running 0.132 to 0.483 — and in `over_bar_chance`
        // it was 0.05 against a base up to 0.253, reading `technique`
        // rather than finishing at all.
        //
        // Measured, that left finishing decorative: aim-on-frame ran
        // **33.7% for a poor finisher (≤8) against 38.4% for an elite one
        // (≥14)** — 4.7 points across the whole attribute range, where
        // real football spreads it by twenty (a top striker puts ~45-50%
        // of his shots on target, a poor one ~25-30%).
        //
        // The comment this replaces explains exactly how it got that way:
        // the terms were TRIMMED (0.07/0.05 → 0.05/0.03) because a weak
        // shooter's misses compounded across four independent penalties
        // and dragged the low-division on-target rate under the real 33%.
        // That is the right observation and the wrong repair. Shrinking a
        // quality term to protect a population mean deletes the axis; the
        // fix is to CENTRE it, so the average shooter is untouched and the
        // spread opens either side of him. Same discipline as
        // `SaveModel::strike_power` and `GoalkeeperSkillProfile::
        // POPULATION_READ`.
        //
        // Multiplicative on the distance base, deliberately: a poor
        // finisher is only slightly worse than a good one from six yards
        // and much worse from twenty-five, which is what the bases already
        // encode. Additive would have punished the tap-in equally.
        //
        // Two components, because finishing fails in two different ways.
        // The MULTIPLICATIVE half says a poor finisher is much worse from
        // range and only slightly worse from six yards, which is right.
        // On its own it is not enough: once the shot mix is realistic most
        // shots are close, the distance bases there are small (0.132 wide,
        // 0.067 over), and scaling a small number by 1.4 changes nothing —
        // measured, the finishing spread collapsed from 16.7 points to 3
        // the moment the supply fix moved the mix inside the box. The
        // ADDITIVE half is the scuffed tap-in: a fixed way of missing that
        // does not care how far out you are, and the thing a bad finisher
        // is actually famous for.
        // …and a tired player shoots like a worse one, on the same axis.
        //
        // Legs are the second input to the same quantity: a man who has
        // run himself out loses the clean contact and the placement in
        // exactly the way a poor finisher never had them, which is why
        // shooting accuracy falls through the last twenty minutes of a
        // real match. It had a term — `low_condition_penalty * 0.03`, i.e.
        // at most **0.0165** against a distance base running to 0.483 —
        // and that is not a term, it is a rounding error. Fully spent, a
        // player's shooting was indistinguishable from fresh.
        //
        // One-sided, deliberately, and NOT centred like the skill half.
        // Fatigue is a cost, not a redistribution: a fresh player shoots
        // exactly as he did and a tired one worse, so the population mean
        // moves by however much of the match is played on empty — which is
        // the real effect and the one worth having.
        let accuracy_edge = Self::shot_accuracy_edge(setup);
        let finisher_head = setup.finisher_head;
        let wide_miss_chance = Self::shot_wide_chance(
            setup,
            wide_base,
            accuracy_edge,
            pressure_penalty,
            finisher_head,
        );
        #[cfg(feature = "match-logs")]
        Self::note_shot_edge(
            shoot_event_model,
            accuracy_edge,
            setup.profile.low_condition_penalty,
            setup.profile.execution_skill,
        );

        let (actual_y_target, forced_wide, miskicked) = Self::shot_forced_miss(
            shoot_event_model,
            setup,
            dead_ball,
            actual_y_target,
            wide_miss_chance,
            accuracy_edge,
            finisher_head,
            goal_left_post,
            goal_right_post,
            goal_center.y,
            rng,
        );
        let (actual_y_target, original_y_target, deflected) = Self::shot_deflection(
            shoot_event_model,
            setup,
            actual_y_target,
            goal_left_post,
            goal_right_post,
            goal_center.y,
            field,
            rng,
        );
        let y_target_unclamped = actual_y_target;
        // Clamp to reasonable bounds — allow shots to miss by up to 3x goal width
        let max_miss_distance = GOAL_WIDTH * 3.0;
        let clamped_y_target = actual_y_target.clamp(
            goal_left_post - max_miss_distance,
            goal_right_post + max_miss_distance,
        );

        let curl_units = Self::shot_curl(shoot_event_model, setup, field, rng);
        // Calculate final shot direction. The keeper's projection further
        // down reads this LAUNCH line, so he is genuinely beaten by the
        // part of the bend he doesn't read — see `KEEPER_CURL_READ`.
        let launch_y_target = clamped_y_target - curl_units;
        let actual_target = Vector3::new(goal_center.x, launch_y_target, 0.0);

        ShotPlacement {
            dead_ball,
            y_target_unclamped,
            actual_target,
            clamped_y_target,
            original_y_target,
            deflected,
            curl_units,
            accuracy_edge,
            finisher_head,
            forced_wide,
            miskicked,
        }
    }

    /// The distance ladder for the wide-miss roll: close shots rarely
    /// miss the frame, long ones often do.
    fn shot_wide_base(horizontal_distance: f32) -> f32 {
        if horizontal_distance < 30.0 {
            0.132
        } else if horizontal_distance < 60.0 {
            0.247
        } else if horizontal_distance < 100.0 {
            0.357
        } else {
            0.483
        }
    }

    /// The finishing-quality diagnostic split at the strike. Diagnostic
    /// only, but it is what the accuracy calibration is read from.
    #[cfg(feature = "match-logs")]
    fn note_shot_edge(
        shoot_event_model: &ShootingEventContext,
        accuracy_edge: f32,
        low_condition_penalty: f32,
        execution_skill: f32,
    ) {
        const CONDITION_DRAG: f32 = 0.55;
        shot_accuracy_diag::SHOTS.fetch_add(1, Ordering::Relaxed);
        shot_accuracy_diag::EXECUTION_SUM.fetch_add(
            (execution_skill * 1000.0).max(0.0) as u64,
            Ordering::Relaxed,
        );
        ShotAccuracyDiag::note_edge(accuracy_edge, low_condition_penalty * CONDITION_DRAG);
        shot_accuracy_diag::FORCE_SUM.fetch_add(
            (shoot_event_model.force as f32 * 1000.0).max(0.0) as u64,
            Ordering::Relaxed,
        );
    }

    /// Shot height as the APEX of the strike in metres: headers steer
    /// down or flat, long shots rise, close shots stay low. Returns the
    /// apex and the environmental height variation still to apply.
    fn shot_apex(
        setup: &ShotSetup,
        horizontal_distance: f32,
        technique_skill: f32,
        finishing_skill: f32,
        long_shot_skill: f32,
        rng: &MatchRng,
    ) -> (f32, f32, f32) {
        // Calculate z-velocity based on shot style and player skills
        let shot_style: f32 = rng.random_range(0.0..1.0);
        let height_variation: f32 = rng.random_range(0.85..1.15);
        // Shot height, expressed as the APEX of the strike in metres and
        // converted to a launch speed by the shared ballistics helper.
        //
        // These used to be raw z velocities on a vertical axis whose
        // gravity was 160× too strong in metres, so the bands were fitted
        // to that: a "rising shot" at 3.0 climbed 3 m and was back on the
        // deck 25 units later, and every shot bounced its way to goal.
        // Restated as apexes they say what they mean, and the ball now
        // FLIES to the target — a 1.5 m apex from 25 m arrives at about
        // waist height, a 2.2 m one at the top corner.
        let apex_metres = if HeaderStrike::armed() && setup.shot_type.is_header() {
            // A header is met at head height and steered from there: down
            // in front of the line, flat at the frame or up under the bar.
            // It is never rolled along the deck, which is what the foot
            // bands below aim six in ten close shots at — and headed into
            // the turf at the goal line, those bounced up into the
            // keeper's gloves.
            if shot_style < 0.35 {
                rng.random_range(0.15..0.50)
            } else if shot_style < 0.8 {
                rng.random_range(0.50..1.60)
            } else {
                rng.random_range(1.60..2.30)
            }
        } else if horizontal_distance > 100.0 {
            // Long-range shot - varied heights (technique matters more)
            if shot_style < 0.4 {
                rng.random_range(0.15..0.60) * technique_skill // Low driven (40%)
            } else if shot_style < 0.8 {
                rng.random_range(0.60..1.60) * technique_skill // Normal (40%)
            } else {
                rng.random_range(1.60..2.60) * long_shot_skill // Rising shot (20%)
            }
        } else if horizontal_distance > 50.0 {
            // Medium-range shot - mostly low (finishing matters more)
            if shot_style < 0.6 {
                rng.random_range(0.05..0.35) * finishing_skill // Very low (60%)
            } else if shot_style < 0.9 {
                rng.random_range(0.35..1.00) * technique_skill // Medium (30%)
            } else {
                rng.random_range(1.00..2.00) * technique_skill // High (10%)
            }
        } else {
            // Close-range shot - very low and varied (finishing is key)
            if shot_style < 0.7 {
                rng.random_range(0.02..0.20) * finishing_skill // Ground shot (70%)
            } else if shot_style < 0.95 {
                rng.random_range(0.7..1.3) * finishing_skill // Rising (25%)
            } else {
                rng.random_range(1.3..2.0) * technique_skill // Chip (5%)
            }
        };
        // Add spin/environmental variation to height
        let vertical_spin_variation = rng.random_range(0.90..1.10);
        (apex_metres, height_variation, vertical_spin_variation)
    }

    /// Over-the-bar miss chance: distance-dependent, on the same centred
    /// accuracy axis as the wide-miss roll.
    fn shot_goes_over_bar(
        setup: &ShotSetup,
        placement: &ShotPlacement,
        accuracy_edge: f32,
        finisher_head: Option<PsychState>,
        rng: &MatchRng,
    ) -> bool {
        const ACCURACY_SCUFF: f32 = 0.14;
        let horizontal_distance = setup.horizontal_distance;
        // Over-the-bar miss chance: distance-dependent. Real football
        // data: close-range shots go over ~5%, long range ~20%. Earlier
        // 0.04/0.08/0.14/0.20 bases + 0.20 accuracy scaling were OK when
        // over-bar shots were silently counted on-target (the counting
        // bug just fixed). Now that over-bar shots correctly do nothing,
        // the same bases produce too many accuracy-less misses. Cut
        // bases ~40% and scaling 0.20 → 0.12 so the on-target rate can
        // recover toward the real ~33%.
        // Bases cut ~40% (0.015/0.030/0.055/0.080) 2026-08-08, alongside
        // `wide_base` — the two forced-miss rolls are the same class and
        // together they, not the aim band, set the population on-target
        // rate.
        // Re-raised 2026-08-11 alongside `wide_base`, same reasoning and
        // the same ratio — the two forced-miss rolls are one lever and
        // must move together or the wide/over split distorts.
        let over_bar_base = if horizontal_distance < 30.0 {
            0.067
        } else if horizontal_distance < 60.0 {
            0.132
        } else if horizontal_distance < 100.0 {
            0.178
        } else {
            0.253
        };
        // Same centred quality term as `wide_miss_chance` — one accuracy
        // axis for both rolls rather than two half-axes, and the same
        // reason the additive pair it replaces (0.025 + 0.025, reading
        // technique rather than finishing) could not move the outcome.
        let over_bar_chance = ActionLapse::scaled(
            LapseFamily::Finish,
            over_bar_base * (1.0 + accuracy_edge) + accuracy_edge * ACCURACY_SCUFF * 0.6,
            finisher_head.as_ref(),
        );
        let shot_goes_over_bar = match placement.dead_ball {
            Some(kick) => kick.over,
            None => rng.random_range(0.0f32..1.0) < over_bar_chance,
        };
        #[cfg(feature = "match-logs")]
        if placement.dead_ball.is_none() {
            LapseDiag::note(
                LapseFamily::Finish,
                placement.forced_wide || placement.miskicked || shot_goes_over_bar,
            );
        }
        shot_goes_over_bar
    }

    /// The on-frame diagnostic split by finishing tier and shot type.
    #[cfg(feature = "match-logs")]
    fn note_shot_frame_outcome(
        setup: &ShotSetup,
        placement: &ShotPlacement,
        shot_goes_over_bar: bool,
        finishing_skill: f32,
    ) {
        const GOAL_WIDTH: f32 = GOAL_MOUTH_HALF_WIDTH;
        use std::sync::atomic::Ordering as AtomicOrdering;
        let on_frame = !shot_goes_over_bar
            && (placement.y_target_unclamped - setup.goal_center.y).abs() <= GOAL_WIDTH;
        if shot_goes_over_bar {
            shot_accuracy_diag::OVER_FIRED.fetch_add(1, AtomicOrdering::Relaxed);
        } else if on_frame {
            shot_accuracy_diag::AIM_ON_FRAME.fetch_add(1, AtomicOrdering::Relaxed);
        }
        // …and the same outcome split by the man who struck it. See
        // `shot_accuracy_diag::BY_FINISHING`.
        ShotAccuracyDiag::note_finishing(
            ShotAccuracyDiag::finishing_tier(finishing_skill * 20.0),
            on_frame,
        );
        // …and by what KIND of shot it was, which is the axis the
        // taxonomy exists for and the one nothing measured. See
        // `shot_accuracy_diag::BY_SHOT_TYPE`.
        ShotAccuracyDiag::note_shot_type(
            match setup.shot_type {
                ShotType::FootOpenPlay => 0,
                ShotType::Header => 1,
                ShotType::Volley => 2,
                ShotType::OneVOne => 3,
                ShotType::Cutback => 4,
                ShotType::SetPieceHeader => 5,
                ShotType::LongShot => 6,
                ShotType::Rebound => 7,
                ShotType::Penalty => 8,
                ShotType::DirectFreeKick => 9,
            },
            on_frame,
            setup.profile.execution_skill,
        );
    }

    /// The striker's preferred point inside the frame: a corner for a
    /// placed finish, centre for a safe one, or the dead ball's own line.
    fn shot_ideal_y_target(
        dead_ball: Option<DeadBallStrike>,
        placement_skill: f32,
        goal_center_y: f32,
        rng: &MatchRng,
    ) -> f32 {
        const GOAL_WIDTH: f32 = GOAL_MOUTH_HALF_WIDTH;
        if let Some(kick) = dead_ball {
            return goal_center_y + kick.offset;
        }
        let central_rate = (0.68 - placement_skill * 0.58).clamp(0.10, 0.68);
        let side_rate = (1.0 - central_rate) * 0.5;
        let target_preference = rng.random_range(0.0..1.0);
        let corner_reach = GOAL_WIDTH * (0.42 + placement_skill * 0.48);
        if target_preference < side_rate {
            goal_center_y - corner_reach
        } else if target_preference < side_rate * 2.0 {
            goal_center_y + corner_reach
        } else {
            goal_center_y + rng.random_range(-GOAL_WIDTH * 0.3..GOAL_WIDTH * 0.3)
        }
    }

    /// The centred finishing-quality edge on the miss axis.
    fn shot_accuracy_edge(setup: &ShotSetup) -> f32 {
        const POPULATION_EXECUTION: f32 = 0.533;
        const CONDITION_DRAG: f32 = 0.55;
        ((POPULATION_EXECUTION - setup.profile.execution_skill) * Self::shot_accuracy_spread()
            + setup.profile.low_condition_penalty * CONDITION_DRAG
            + setup.profile.contact_drag)
            .clamp(-0.40, 0.80)
    }

    /// The wide-miss probability for this strike, on the same centred
    /// finishing-quality axis as the over-the-bar roll.
    fn shot_wide_chance(
        setup: &ShotSetup,
        wide_base: f32,
        accuracy_edge: f32,
        pressure_penalty: f32,
        finisher_head: Option<PsychState>,
    ) -> f32 {
        const ACCURACY_SCUFF: f32 = 0.14;
        ActionLapse::scaled(
            LapseFamily::Finish,
            wide_base * (1.0 + accuracy_edge)
                + accuracy_edge * ACCURACY_SCUFF
                + pressure_penalty * 0.04
                + setup.desperation * 0.08,
            finisher_head.as_ref(),
        )
    }

    /// The two forced-miss rolls: struck wide, then a miskick that moves
    /// the aim again. Returns the new aim and which rolls fired.
    #[allow(clippy::too_many_arguments)]
    #[cfg_attr(not(feature = "match-logs"), allow(unused_variables))]
    fn shot_forced_miss(
        shoot_event_model: &ShootingEventContext,
        setup: &ShotSetup,
        dead_ball: Option<DeadBallStrike>,
        mut actual_y_target: f32,
        wide_miss_chance: f32,
        accuracy_edge: f32,
        finisher_head: Option<PsychState>,
        goal_left_post: f32,
        goal_right_post: f32,
        goal_center_y: f32,
        rng: &MatchRng,
    ) -> (f32, bool, bool) {
        const GOAL_WIDTH: f32 = GOAL_MOUTH_HALF_WIDTH;
        let forced_wide = dead_ball.is_none() && rng.random_range(0.0f32..1.0) < wide_miss_chance;
        if forced_wide {
            #[cfg(feature = "match-logs")]
            shot_accuracy_diag::WIDE_FIRED.fetch_add(1, Ordering::Relaxed);
            let extra_wide = rng.random_range(GOAL_WIDTH * 0.2..GOAL_WIDTH * 1.5);
            if rng.random_range(0.0f32..1.0) < 0.5 {
                actual_y_target = goal_right_post + extra_wide;
            } else {
                actual_y_target = goal_left_post - extra_wide;
            }
        }

        // Miskick chance — sourced from the unified profile so it
        // includes the smoothstep poor-penalty contribution rather
        // than a single technique^3 read.
        let miskicked = dead_ball.is_none()
            && rng.random_range(0.0f32..1.0)
                < ActionLapse::scaled(
                    LapseFamily::Finish,
                    setup.profile.miskick_probability,
                    finisher_head.as_ref(),
                );
        if miskicked {
            #[cfg(feature = "match-logs")]
            shot_accuracy_diag::MISKICK_FIRED.fetch_add(1, Ordering::Relaxed);
            actual_y_target += rng.random_range(-GOAL_WIDTH * 1.5..GOAL_WIDTH * 1.5);
        }

        #[cfg(feature = "match-logs")]
        if (actual_y_target - goal_center_y).abs() <= GOAL_WIDTH {
            shot_accuracy_diag::AIM_INSIDE_POSTS.fetch_add(1, Ordering::Relaxed);
        }
        let _ = (shoot_event_model, accuracy_edge);
        (actual_y_target, forced_wide, miskicked)
    }

    /// Deflection on the way to goal: only off-target shots are
    /// candidates, and a body in the lane can put one back inside the
    /// frame. Returns the new aim, the pre-deflection aim for the
    /// keeper's read, and whether it deflected.
    fn shot_deflection(
        shoot_event_model: &ShootingEventContext,
        setup: &ShotSetup,
        actual_y_target: f32,
        goal_left_post: f32,
        goal_right_post: f32,
        goal_center_y: f32,
        field: &MatchField,
        rng: &MatchRng,
    ) -> (f32, f32, bool) {
        const GOAL_WIDTH: f32 = GOAL_MOUTH_HALF_WIDTH;
        // ── Deflection on the way to goal ───────────────────────────────
        //
        // Real Opta data: 3-5% of all Premier League goals come from
        // shots that took a deflection off a defender or attacker. The
        // engine had no representation of this — every off-target shot
        // sailed cleanly into the stands. Without a stochastic floor,
        // weak teams at extreme skill gaps never beat strong GKs because
        // their own poor placement crushed every shot's threat.
        //
        // Model: only OFF-TARGET shots are deflection candidates. If a
        // defender is roughly in the lane between shooter and goal,
        // there's a per-defender chance the shot ricochets back inside
        // the goal frame. Aim is biased toward corners (a deflection
        // off a leg / hip doesn't fall back to the centre of the goal —
        // that's where the keeper was already set).
        //
        // The deflected flag is forwarded into `cached_shot_target` so
        // the GK's save probability damps appropriately — without that,
        // the deflection actively HURT weak teams (it redirected a
        // would-be-wide shot to on-target where the GK then saved it).
        let was_offtarget = actual_y_target < goal_left_post || actual_y_target > goal_right_post;
        let goal_dir = (setup.goal_center - setup.shooter_position).normalize();
        let shot_lane_distance = (setup.goal_center - setup.shooter_position).magnitude();
        let mut defenders_in_lane: u32 = 0;
        if was_offtarget
            && shot_lane_distance > 10.0
            && let Some(side) = setup.shooter_side
        {
            for other in field.players.iter() {
                if other.id == shoot_event_model.from_player_id {
                    continue;
                }
                if other.side == Some(side) {
                    continue;
                }
                let to_other = other.position - setup.shooter_position;
                let along = to_other.dot(&goal_dir);
                if along < 3.0 || along > shot_lane_distance - 3.0 {
                    continue;
                }
                let proj = setup.shooter_position + goal_dir * along;
                let perp = (other.position - proj).magnitude();
                // Lane half-width 12u (~1.5m) — defenders within
                // sliding / outstretched-leg / chest-block range of
                // the shot path. Tightening below this and the
                // deflection rate collapsed because defenders rarely
                // stand RIGHT in the shot line — they're a couple of
                // metres either side.
                if perp < 12.0 {
                    defenders_in_lane += 1;
                }
            }
        }
        // Per-defender 4% chance, capped at 14% total. Sized so the
        // per-shot deflection rate on off-target shots in a crowded box
        // is ~10-14% — matching real PL's deflected-goal share.
        // Per-defender chance scaled so a crowded box (3-4 defenders in
        // the shot lane) reaches a ~12-14% deflection rate. Real Opta
        // shot-block / deflection data sits in that band. Solo shots
        // from outside the box rarely deflect (no body to clip).
        //
        // Set-piece bonus: shots originating from a corner / direct FK
        // arrive into a crowded box where the keeper's sight is
        // partially obstructed and bodies are everywhere — the chaos
        // factor that drives real football's "shock corner goal" upset
        // narrative. Bumps the deflection ceiling by 0.12 so set-piece
        // off-target attempts have a meaningful chance of redirecting
        // past the keeper.
        let is_set_piece = matches!(
            field.ball.pass_origin_restart,
            PassOriginRestart::Corner | PassOriginRestart::DirectFreeKick
        );
        let setpiece_bonus = if is_set_piece { 0.12 } else { 0.0 };
        let deflection_chance = (defenders_in_lane as f32 * 0.04 + setpiece_bonus).min(0.26);
        let deflected = was_offtarget && rng.random_range(0.0f32..1.0) < deflection_chance;
        #[cfg(feature = "match-logs")]
        if was_offtarget {
            ShotAccuracyDiag::note_lane(defenders_in_lane, deflected);
        }
        // Save the pre-deflection trajectory: when a deflection fires, the
        // GK shouldn't track the new trajectory in mid-flight — real
        // deflections happen close to arrival and the keeper has already
        // committed to the original line. We keep `original_y_target` for
        // building the GK's cached intercept point further down so they
        // sprint toward the off-target path while the ball arcs into the
        // corner. Without this the GK would just reposition mid-flight
        // and reach the deflected target with no penalty.
        let original_y_target = actual_y_target;
        let actual_y_target = if deflected {
            // Bias to the FAR corner (|offset| 0.78..0.97 of goal half-
            // width = 22.6u..28.1u from centre). Beyond the strong
            // keeper's lateral reach (~19u) but inside the 29u post.
            let side_sign: f32 = if rng.random_range(0.0f32..1.0) < 0.5 {
                -1.0
            } else {
                1.0
            };
            let corner_offset = rng.random_range(0.78f32..0.97);
            goal_center_y + side_sign * corner_offset * GOAL_WIDTH
        } else {
            actual_y_target
        };
        (actual_y_target, original_y_target, deflected)
    }

    /// The bend of the strike: technique first, then the `CurlsBall`
    /// trait, applied to the launch line and solved back by the spin.
    fn shot_curl(
        shoot_event_model: &ShootingEventContext,
        setup: &ShotSetup,
        field: &MatchField,
        rng: &MatchRng,
    ) -> f32 {
        // ── CURL ─────────────────────────────────────────────────────
        // A curled shot is not aimed at where it ends up: the striker
        // aims OUTSIDE the target and bends the ball back onto it. So the
        // launch line is offset by `-curl_units` here and the spin set
        // below brings it back over the flight, which is the only way to
        // get a bending shot that still arrives where it was meant to.
        //
        // How much bend a player gets is technique first (you have to
        // strike across the ball cleanly to spin it) and then the
        // `CurlsBall` trait, which is exactly what that trait describes
        // and which nothing in the ball physics had ever read.
        let curls_ball = field
            .get_player(shoot_event_model.from_player_id)
            .is_some_and(|p| p.has_trait(PlayerTrait::CurlsBall));
        // Most strikes are hit through the ball and barely bend.
        // 1.4 m of bend over a 25 m shot is a genuine whipped effort;
        // a specialist gets close to twice that.
        let ceiling = if curls_ball { 20.0 } else { 11.0 };
        let side_sign: f32 = if rng.random_range(0.0f32..1.0) < 0.5 {
            -1.0
        } else {
            1.0
        };
        // Skewed low: `u²` keeps the median bend small so the
        // straight-struck shot stays the norm.
        let u: f32 = rng.random_range(0.0f32..1.0);
        side_sign * u * u * ceiling * setup.technique_skill
    }

    /// The struck ball: power, flight height, the over-the-bar roll and
    /// the velocity clamp.
    fn shot_launch(
        setup: &ShotSetup,
        placement: &ShotPlacement,
        field: &MatchField,
        rng: &MatchRng,
    ) -> ShotLaunch {
        // Shot velocity cap. Field is 840u = 105m, so 1u = 0.125m, and at
        // 100-tick/s simulation a cap of 5.6 u/tick meant 70 m/s (~252 km/h)
        // — about 2× the real-world top shot speed (~35 m/s = 2.8 u/tick).
        // Keepers covering 1.16 u/tick laterally had only 9 ticks of shot
        // flight from 50u out (~10u of coverage) against a 29u half-goal:
        // any shot aimed outside the central 15u bypassed the save check.
        // Calibrated to real-world peak shot speed — elite piledrivers now
        // arrive in ~18 ticks instead of ~9, matching the ~3.75× shot/player
        // speed ratio observed in real football (vs. the engine's prior ~10×).
        const MAX_SHOT_VELOCITY: f32 = 3.2;
        let profile = &setup.profile;
        let dead_ball = placement.dead_ball;
        let actual_target = placement.actual_target;
        let horizontal_distance = setup.horizontal_distance;
        let technique_skill = setup.technique_skill;
        let finishing_skill = setup.finishing_skill;
        let long_shot_skill = setup.long_shot_skill;
        let accuracy_edge = placement.accuracy_edge;
        let finisher_head = placement.finisher_head;

        // Skill-based power multiplier — sourced from the unified
        // profile's `power_skill` so a low-strength / low-technique
        // shot can't accidentally inherit the same power as an elite.
        let power_multiplier = 0.95 + (profile.power_skill * 0.35); // Range: 0.95 to 1.30

        // Calculate horizontal velocity with skill-based power
        let shot_vector = actual_target - field.ball.position;
        let horizontal_direction = Vector3::new(shot_vector.x, shot_vector.y, 0.0).normalize();
        let base_horizontal_velocity = setup.force * power_multiplier * 1.6;

        // Add power randomness (better players have more consistent power)
        let power_consistency = 0.96 + (technique_skill * 0.08); // 0.96 to 1.04
        let power_random = rng.random_range(power_consistency - 0.04..power_consistency + 0.04);
        let horizontal_velocity = match placement.dead_ball.and_then(|kick| kick.pace) {
            Some(pace) => horizontal_direction * pace,
            None => horizontal_direction * base_horizontal_velocity * power_random,
        };

        let (apex_metres, height_variation, vertical_spin_variation) = Self::shot_apex(
            setup,
            horizontal_distance,
            technique_skill,
            finishing_skill,
            long_shot_skill,
            rng,
        );
        let shot_goes_over_bar =
            Self::shot_goes_over_bar(setup, placement, accuracy_edge, finisher_head, rng);
        #[cfg(feature = "match-logs")]
        Self::note_shot_frame_outcome(setup, placement, shot_goes_over_bar, finishing_skill);

        let struck_apex = if let Some(kick) = dead_ball {
            kick.apex
        } else if shot_goes_over_bar {
            // Skied. Peaks well clear of the 2.44 m crossbar whatever the
            // range, so the ball is over it at any plausible crossing time.
            rng.random_range(4.0..12.0)
        } else {
            (apex_metres * height_variation * vertical_spin_variation).clamp(0.0, 4.0)
        };
        let z_velocity = Self::shot_rise(
            struck_apex,
            field.ball.position.z,
            horizontal_distance,
            (horizontal_velocity.x * horizontal_velocity.x
                + horizontal_velocity.y * horizontal_velocity.y)
                .sqrt(),
        );

        // Calculate final velocity
        let mut final_velocity =
            Vector3::new(horizontal_velocity.x, horizontal_velocity.y, z_velocity);

        // CRITICAL: Validate and clamp velocity to prevent cosmic-speed shots
        // Check for NaN or infinity
        if final_velocity.x.is_nan()
            || final_velocity.y.is_nan()
            || final_velocity.z.is_nan()
            || final_velocity.x.is_infinite()
            || final_velocity.y.is_infinite()
            || final_velocity.z.is_infinite()
        {
            // Fallback to a safe default velocity toward the goal. Both
            // components were pre-metric: 5.0 u/tick is 62 m/s and a `z`
            // of 1.0 is a 510 m apex.
            let safe_direction = (setup.goal_center - field.ball.position).normalize();
            final_velocity = Vector3::new(
                safe_direction.x * 2.4,
                safe_direction.y * 2.4,
                Ball::launch_speed_for_apex(1.5),
            );
        }

        // Clamp velocity magnitude to maximum realistic shot speed
        let velocity_magnitude = final_velocity.norm();
        if velocity_magnitude > MAX_SHOT_VELOCITY {
            final_velocity *= MAX_SHOT_VELOCITY / velocity_magnitude;
        }

        // Record shot in player memory. A shot counts as "on target" only
        // if the frame of the goal is actually threatened — the y-aim lies
        // between the posts AND we didn't just roll "over the bar" above.
        // The over-bar branch sets z-velocity to 3.0-6.0 (guaranteed clear
        // of crossbar at 8.0), so those shots fly into the stands. Before
        // this check, `on_target` counted them because it only looked at y,
        // producing a ~49% conversion leak where on-target shots were
        // neither saved nor scored — they just sailed over, off-screen.
        let on_target = placement.clamped_y_target >= setup.goal_left_post
            && placement.clamped_y_target <= setup.goal_right_post
            && !shot_goes_over_bar;

        ShotLaunch {
            final_velocity,
            struck_apex,
            on_target,
        }
    }

    /// The shot's recorded xG: location, angle and pressure, in real Opta
    /// units, credited to the shooter's memory.
    fn record_shot_xg(
        setup: &ShotSetup,
        shoot_event_model: &ShootingEventContext,
        field: &mut MatchField,
    ) -> f32 {
        let xg = {
            // xG is a location-based chance value (Opta convention), so the
            // shooter's per-shot xG records the BASE chance regardless of
            // whether the strike actually threatened the goal — a skied
            // 0.78xG penalty still counts as 0.78 xG. Earlier code scaled
            // this by 0.15 for off-target shots, which collapsed
            // population xG to 0.2/team (real Opta ~1.3) and inflated
            // goals-vs-xG dramatically because actual conversion ran on
            // the unweighted shot count.
            //
            // The keeper's ledger is a different concept entirely and no
            // longer derives from this number at all: a GK is measured on
            // what a league-average keeper would have conceded from the
            // strike that actually arrived, which is stamped separately as
            // `last_shot_xgot` once the shot's crossing point is projected.
            // Convert to REAL xG units for recording. The decision-time curve
            // deliberately runs ~3x hot (every gameplay gate — min_xg floors,
            // the willingness quality pull, the Tier bars — is calibrated
            // against it), but the RECORDED stat feeds player pages, the
            // rating model and the calibration harness, all of which expect
            // real Opta units where population xG/shot is ~0.11 and xG
            // tracks actual conversion. Scaling here keeps gameplay bit-for
            // bit identical while making every reported figure honest.
            // 0.41 makes recorded xG track ACTUAL conversion per position
            // (FWD 0.113 xG vs 10.2% conv, MID 0.066 vs 6.6%) — the property
            // that defines a calibrated xG model, and what stops the rating
            // layer charging forwards for chances they did not really have.
            //
            // ⚠ 0.45 → 0.97, 2026-09-06, BECAUSE THAT PROPERTY HAD BROKEN.
            //
            // The invariant this constant exists to hold is the sentence
            // above: recorded xG tracks actual conversion. Re-measured over
            // 600 fixtures at level 14 it did not, by more than a factor of
            // two — **population xG/shot 0.048 against goals/shot 0.104**,
            // `xG per team 0.72` against a real ~1.3, and a goals-vs-xG delta
            // of **+1.60** against a real ~0.0. Per line: FWD 0.044 xG
            // against 9.8% conversion, MID 0.066 against 12.3%.
            //
            // Nothing moved the SCALE; the two discounts stacked underneath
            // it did. The angle factor and the pressure factor were each
            // added later, each correctly, and each multiplies this product —
            // and the pressure one bites hard now that the box actually has
            // bodies in it (49% of shots are struck with a defender inside
            // 1 m). Two correct terms and one stale constant.
            //
            // The direction matters for the rating layer, and it is the
            // opposite of the failure the note above describes.
            // `RatingVolume::XG_TO_REAL` is identity precisely because this
            // site is supposed to deliver real units, so an xG that is half
            // of conversion means the clinical (goals-over-xG) bonus pays on
            // every forward in the game while the wasted-xG drag can never
            // fire — the mirror image of the bug 0.41 was chosen to fix.
            //
            // 0.97 is 0.45 scaled by the measured ratio (0.104 / 0.048). It
            // is a pure multiplier, so the population lands where the
            // arithmetic says. `HighlightSelector::MIN_XG` is scaled by the
            // same factor in the same change — its own doc says it is
            // calibrated against this scale and against a population mean,
            // and both move together or the chance shortlist changes meaning.
            const XG_REPORT_SCALE: f32 = 0.97;
            // Angle discrimination. The profile at this site is built with
            // `shot_clarity: 1.0, has_clear_shot: true`, so the recorded xG
            // was pure DISTANCE — a byline effort from 6m priced identically
            // to a central one. Real xG falls off hard with the shooting
            // angle, and without it forwards (who take the tight-angle
            // chances) read as permanently wasteful while central arriving
            // midfielders read as clinical. Pure geometry, available here:
            // the share of the goal mouth actually visible from the ball.
            let angle_factor = {
                let x_dist = setup.ball_to_goal_vector.x.abs().max(1.0);
                let y_off = setup.ball_to_goal_vector.y.abs();
                const HALF_GOAL: f32 = 29.0;
                let near = (y_off - HALF_GOAL).max(0.0);
                let far = y_off + HALF_GOAL;
                let visible = (far / x_dist).atan() - (near / x_dist).atan();
                let central = 2.0 * (HALF_GOAL / x_dist).atan();
                if central > 1e-4 {
                    (visible / central).clamp(0.0, 1.0).powf(0.7)
                } else {
                    1.0
                }
            };
            // Pressure discount. The recorded xG was a function of DISTANCE
            // and ANGLE only — a strike with a defender's leg across it
            // priced identically to a free one from the same spot. Real xG
            // models all read the closing defender, and its absence here was
            // measurable: across 4 runs of `stats 300 14 14` the engine
            // scored **2.21 against its own 2.60 xG**, underperforming its
            // chance model by 15% in a way real teams do not, and the
            // per-line conversion-to-xG ratios came apart — MID 0.78-0.88 and
            // FWD 0.78-0.89 (open-play shots, pressured, over-priced).
            //
            // It also got worse the moment `DefensiveRecovery` put bodies
            // back in the box: a pressure-blind curve overstates a pressured
            // shot by more, so the better the defending got, the more the
            // recorded xG drifted above the goals it was supposed to predict.
            // That is why every shot-volume lever failed to move goals — the
            // extra shots were pressured ones being priced as free.
            //
            // `pressure_24u` (3m) is inclusive of `pressure_10u`, so the
            // 1.25-3m ring is their difference and carries about half the
            // weight of a body genuinely on top of the shot.
            let close_pressure = setup.pressure_10u as f32;
            let ring_pressure = setup.pressure_24u.saturating_sub(setup.pressure_10u) as f32;
            let pressure_factor =
                (1.0 - close_pressure * 0.20 - ring_pressure * 0.10).clamp(0.35, 1.0);
            setup
                .profile
                .expected_xg(setup.horizontal_distance, true)
                .clamp(0.0, 0.82)
                * angle_factor
                * pressure_factor
                * XG_REPORT_SCALE
        };
        if let Some(shooter) = field.get_player_mut(shoot_event_model.from_player_id) {
            shooter.memory.record_shot(shoot_event_model.tick);
            shooter.memory.record_shot_xg(shoot_event_model.tick, xg);
        }
        xg
    }

    /// The chance shortlist and xG-chain distribution for one shot.
    #[cfg_attr(not(feature = "match-logs"), allow(unused_variables))]
    fn record_shot_chance(
        shoot_event_model: &ShootingEventContext,
        setup: &ShotSetup,
        launch: &ShotLaunch,
        xg: f32,
        direct_assister_id: Option<u32>,
        field: &mut MatchField,
        context: &mut MatchContext,
        match_data: &mut ResultMatchPositionData,
    ) {
        let on_target = launch.on_target;
        // ── Chance candidate ─────────────────────────────────────────
        // A strike good enough to be worth watching again if it doesn't go
        // in. Whether it WAS one is decided at full time — this shot has
        // not even arrived yet, let alone been saved — so both the match
        // sheet and the recording take it on spec and `HighlightSelector`
        // cuts them back together in `build_result`. See `ChanceDetail`.
        //
        // Gated on the same bar the selector uses so the recorder never
        // holds ten seconds of footage for a shot the shortlist could not
        // have picked: a hopeful thirty-yarder is not a chance, and there
        // are far more of those in a match than there are of these.
        if xg >= HighlightSelector::MIN_XG {
            let struck_at = context.total_match_time;
            if let Some(team_id) = field
                .get_player(shoot_event_model.from_player_id)
                .map(|shooter| shooter.team_id)
            {
                context.chances.push(ChanceDetail {
                    player_id: shoot_event_model.from_player_id,
                    team_id,
                    time: struck_at,
                    xg,
                    on_target,
                });
                match_data.mark_chance(struck_at);
            }
        }
        #[cfg(feature = "match-logs")]
        {
            use std::sync::atomic::Ordering;
            let minute = setup.minute;
            let horizontal_distance = setup.horizontal_distance;
            let band = TimeBandDiag::band_for_minute(minute);
            time_band_diag::SHOTS_BY_BAND[band].fetch_add(1, Ordering::Relaxed);
            if on_target {
                time_band_diag::ON_TARGET_BY_BAND[band].fetch_add(1, Ordering::Relaxed);
            }
            time_band_diag::XG_X1000_BY_BAND[band]
                .fetch_add((xg * 1000.0) as u64, Ordering::Relaxed);
            let dband = TimeBandDiag::band_for_distance(horizontal_distance);
            time_band_diag::SHOTS_BY_DIST[dband].fetch_add(1, Ordering::Relaxed);
            if on_target {
                time_band_diag::ON_TARGET_BY_DIST[dband].fetch_add(1, Ordering::Relaxed);
            }
            if let Some(sh) = field.get_player(shoot_event_model.from_player_id) {
                let g = match sh.tactical_position.current_position.position_group() {
                    crate::PlayerFieldPositionGroup::Goalkeeper => 0,
                    crate::PlayerFieldPositionGroup::Defender => 1,
                    crate::PlayerFieldPositionGroup::Midfielder => 2,
                    crate::PlayerFieldPositionGroup::Forward => 3,
                };
                time_band_diag::SHOTS_BY_POS_DIST[g][dband].fetch_add(1, Ordering::Relaxed);
            }
            if dband == 1 {
                time_band_diag::EMITTED_MID_BAND
                    [TimeBandDiag::emit_tag_index(shoot_event_model.reason)]
                .fetch_add(1, Ordering::Relaxed);
            }
            if dband == 0 {
                time_band_diag::EMITTED_CLOSE_BAND
                    [TimeBandDiag::emit_tag_index(shoot_event_model.reason)]
                .fetch_add(1, Ordering::Relaxed);
            }
            if dband == 2 {
                time_band_diag::EMITTED_EDGE_BAND
                    [TimeBandDiag::emit_tag_index(shoot_event_model.reason)]
                .fetch_add(1, Ordering::Relaxed);
            }
            time_band_diag::XG_X1000_BY_DIST[dband]
                .fetch_add((xg * 1000.0) as u64, Ordering::Relaxed);
        }

        // ── xG chain / buildup distribution ──────────────────────────
        // The shooter's recent attacking partners share a small slice
        // of the shot's xG so a midfielder who set up the chance gets
        // some signal even when the shot misses or the assister is
        // someone else. `recent_passers` is a 5-deep ring updated on
        // every successful kick from a teammate.
        //
        // - xg_chain: anyone who touched the ball in the chain
        //   (including shooter and direct assister).
        // - xg_buildup: same set MINUS shooter and direct assister
        //   (the shooter already gets the shot's xG via memory.xg, the
        //   assister's value is already captured separately).
        //
        // The total chain pool (xg * 0.30) and buildup pool (xg * 0.20)
        // are split across the unique participants of the chain. Without
        // the split, a player who appeared in the ring multiple times
        // accumulated the per-event credit linearly — a single shot
        // with the same passer at indices 0/2/4 produced 3× the buildup
        // it should. Per-player caps in `rating.rs` clip the worst case,
        // but the raw stat reported on the match sheet was still wrong.
        let shooter_id = shoot_event_model.from_player_id;
        if xg > 0.0 {
            // Restrict the chain to the shooter's own team. The ring
            // survives a turnover (an interception hands the ball over
            // without clearing it), so an unfiltered read was paying
            // xg_chain / xg_buildup to the defenders and keeper who had
            // just been dispossessed — credit for the chance they
            // conceded.
            let shooter_team = field.get_player(shooter_id).map(|p| p.team_id);
            let credits = Self::distribute_xg_credit(
                field
                    .ball
                    .recent_passers
                    .iter()
                    .filter(|e| Some(e.team_id) == shooter_team)
                    .map(|e| e.player_id),
                shooter_id,
                direct_assister_id,
                xg,
            );
            for (pid, chain_credit, buildup_credit) in credits {
                if let Some(p) = field.get_player_mut(pid) {
                    p.statistics.record_xg_chain(chain_credit);
                    if let Some(buildup) = buildup_credit {
                        p.statistics.record_xg_buildup(buildup);
                    }
                }
            }
        }
    }

    /// Arm the shot-lifecycle census (diagnostic only). See
    /// `Ball::census_shot_fate`.
    #[cfg(feature = "match-logs")]
    fn note_shot_strike_census(
        setup: &ShotSetup,
        shoot_event_model: &ShootingEventContext,
        field: &mut MatchField,
        context: &mut MatchContext,
    ) {
        use std::sync::atomic::Ordering;
        FATE_STRUCK.fetch_add(1, Ordering::Relaxed);
        FATE_STRUCK_DIST_X100.fetch_add(
            (setup.horizontal_distance * 100.0) as u64,
            Ordering::Relaxed,
        );
        field.ball.census_shot_live = true;
        field.ball.census_shot_dist = setup.horizontal_distance;
        field.ball.census_shot_side = setup.shooter_side;
        if let Some(side) = setup.shooter_side {
            let tick = context.current_tick();
            context
                .keeper_census
                .get_mut()
                .note_strike(field, side.opposite(), tick);
        }
        let _ = shoot_event_model;
    }

    /// Project where the ball crosses the goal line and commit the
    /// keeper's intercept target, or clear it when the shot is not going
    /// there.
    fn cache_shot_target(
        setup: &ShotSetup,
        placement: &ShotPlacement,
        shoot_event_model: &ShootingEventContext,
        launch: &ShotLaunch,
        field: &mut MatchField,
        context: &mut MatchContext,
    ) {
        let Some(crossing) =
            Self::shot_crossing(setup, placement, shoot_event_model, launch, field, context)
        else {
            #[cfg(feature = "match-logs")]
            SHOT_NO_TARGET.fetch_add(1, Ordering::Relaxed);
            field.ball.cached_shot_target = None;
            return;
        };
        // Keep the strike live for its whole flight.
        //
        // The flat 40 ticks set above is shorter than most shots
        // take to reach the line: at typical struck speeds a
        // 92u (11.5 m) effort is 45-60 ticks in the air. Once
        // the window lapsed, `check_ball_ownership` resumed and
        // any player within 5u simply picked the shot out of the
        // air in open play — no save, no block, no goal, no shot
        // going out. Measured: only 23% of shots ever resolved
        // as a save or a goal, against ~80% that were struck
        // between the posts, and the missing ~58% left no trace
        // in any outcome counter.
        //
        // A struck ball has to resolve AS a shot: saved, blocked,
        // in, or out of play. The 1.3 margin covers the drag and
        // gravity the constant-velocity projection ignores; the
        // floor keeps tap-ins protected and the ceiling stops a
        // mishit dribbling toward goal from freezing possession.
        field.ball.flags.in_flight_state = ((crossing.ticks_to_goal * 1.8) as usize).clamp(40, 320);
        field.ball.last_shot_xgot = SaveModel::expected_goal_on_target(
            crossing.true_goal_line_y - field.size.height as f32 * 0.5,
            launch.final_velocity.norm(),
            crossing.goal_line_z,
            setup.horizontal_distance,
        );
        // Positional-defending credit. Every other defensive
        // counter in the model is an EVENT — a tackle, an
        // interception, a clearance — and a defender who defends
        // by being in the right place produces none of them.
        // This is the one that pays for the position itself:
        // goal-side of the ball and inside the lane the shot is
        // travelling down, measured at the moment it is struck.
        // See `ZoneStats::shots_covered_in_position`.
        Self::credit_shot_coverage(
            field,
            crossing.defending_side,
            crossing.goal_line_x,
            crossing.goal_line_y,
        );
        #[cfg(feature = "match-logs")]
        Self::note_shot_defensive_census(
            field,
            context,
            shoot_event_model,
            crossing.defending_side,
            crossing.goal_line_x,
            crossing.goal_line_y,
        );
        let target = ShotTarget {
            goal_line_y: crossing.goal_line_y,
            goal_line_z: crossing.goal_line_z,
            defending_side: crossing.defending_side,
            deflected: placement.deflected,
            save_rolled: false,
            block_rolled: setup.wall_stopper.is_some(),
            blocked_by: setup.wall_stopper.map(|id| (id, context.rng.unit_f32())),
            shooter_threat: crossing.shooter_threat,
            struck_from: field.ball.position,
            seen_from: crossing.seen_from,
        };
        field.ball.last_shot_on_frame = target.struck_on_frame(&context.goal_positions);
        field.ball.cached_shot_target = Some(target);
    }

    /// The crossing point and the keeper's read of it. `None` means the
    /// strike is not heading toward the goal line inside the projection
    /// window.
    fn shot_crossing(
        setup: &ShotSetup,
        placement: &ShotPlacement,
        shoot_event_model: &ShootingEventContext,
        launch: &ShotLaunch,
        field: &MatchField,
        context: &MatchContext,
    ) -> Option<ShotCrossing> {
        let shooter_side = setup.shooter_side?;
        let field_width = field.size.width as f32;
        let defending_side = match shooter_side {
            PlayerSide::Left => PlayerSide::Right,
            PlayerSide::Right => PlayerSide::Left,
        };
        let goal_line_x = match defending_side {
            PlayerSide::Left => 0.0,
            PlayerSide::Right => field_width,
        };
        let dx = goal_line_x - field.ball.position.x;
        let vx = launch.final_velocity.x;
        // Only cache if the shot is actually heading toward that
        // goal — otherwise projection time is negative or infinite
        // and the cache would mislead the keeper.
        if !((dx > 0.0 && vx > 0.1) || (dx < 0.0 && vx < -0.1)) {
            return None;
        }
        let ticks_to_goal = (dx / vx).abs();
        let goal_line_y = if placement.deflected {
            // GK reads the ORIGINAL trajectory until the
            // deflection happens; the redirect arrives after
            // they've committed to the line. By storing the
            // pre-deflection y here, the keeper's velocity()
            // arrives at the wrong spot and the actual ball
            // (which uses the deflected `final_velocity` below)
            // sails past into the far corner.
            placement.original_y_target
        } else {
            // Straight-line projection of the LAUNCH velocity —
            // which, on a curled shot, is not where the ball ends
            // up. A keeper does read spin, but late and
            // incompletely: he sets for most of the bend and the
            // rest beats him. That residual is what makes a curled
            // finish worth striking, and it is bounded so curl
            // can't quietly rewrite the save calibration.
            const KEEPER_CURL_READ: f32 = 0.65;
            field.ball.position.y
                + launch.final_velocity.y * ticks_to_goal
                + placement.curl_units * KEEPER_CURL_READ
        };
        // ── The keeper does not know where it is going ────────
        //
        // This cache is what the goalkeeper states steer onto, so
        // whatever it says is where he will be standing when the
        // ball arrives. Handing him the exact crossing point
        // means `lateral_error` collapses to ~0, `reach_ratio`
        // with it, and every save resolves at `CENTRED_BASE` —
        // the 0.88 "keeper is standing where the ball is going"
        // ceiling. Measured consequence: an 82% population save
        // rate against a real 67%, and it was not the save
        // model's calibration at fault, it was that the model's
        // hardest case never occurred.
        //
        // A keeper reads the striker's body and commits; he is
        // beaten by placement inside a couple of metres all the
        // time. The error shrinks with flight time, because a
        // ball he can watch for longer is one he reads better —
        // so a close-range piledriver beats him more often than a
        // 25-yard effort, which is the right way round.
        // …and HOW BADLY he reads it is a property of the keeper.
        //
        // This term had no keeper in it. The error was a constant
        // scaled only by flight time, so the one quantity that
        // decides whether a set keeper is standing in the right
        // place was identical for an international and a youth
        // third choice — all keeper quality lived downstream in
        // the save roll. Reading the striker's body is exactly
        // what `positioning` / `anticipation` / `decisions` /
        // `concentration` are for, and the profile already blends
        // them into one number.
        //
        // CENTRED on the population, not widened: an average
        // keeper (0.5) gets 1.0× and the population save rate is
        // untouched, while the band opens ±30% around it. The same
        // discipline `SaveModel::strike_power` documents — an
        // uncentred quality term does not add a skill axis, it
        // silently recalibrates the whole model.
        let (goal_line_y, true_goal_line_y, seen_from) = Self::keeper_read_line(
            field,
            context,
            setup,
            shoot_event_model,
            defending_side,
            goal_line_y,
            dx,
            ticks_to_goal,
            launch.final_velocity.x,
            launch.final_velocity.y,
            placement.dead_ball,
        );
        // **The arrival height, integrated rather than solved.**
        //
        // This was a drag-free arc — `z + vz·t − ½g·t²` over
        // `t = dx/vx` — and both halves of that are the launch
        // state, so it assumed the ball keeps its launch speed all
        // the way to the line. It does not (see `AIR_DRAG_PER_TICK`,
        // which documents a 26% shortfall at keeper kicking
        // speeds), the real flight takes longer, and gravity acts
        // for all of it: measured over 250 matches the prediction
        // ran **+0.37 m high**, so shots arriving in the top corner
        // were read as going over the bar and
        // `KeeperShotDive::should_launch` declined to move for
        // them. See [`Ball::ballistic_crossing`].
        //
        // The lateral projection above is deliberately left alone —
        // drag is isotropic, so `vy/vx` and therefore the crossing
        // `y` survive it exactly. Only the vertical axis was biased.
        let goal_line_z = Ball::ballistic_crossing(
            field.ball.position,
            launch.final_velocity,
            field.ball.spin,
            goal_line_x,
        )
        .map(|(_, z, _)| z)
        .unwrap_or_else(|| {
            (field.ball.position.z + launch.final_velocity.z * ticks_to_goal
                - 0.5 * GRAVITY_PER_TICK * ticks_to_goal * ticks_to_goal)
                .max(0.0)
        });
        // Stamp who struck it, in the units the save contest
        // scores. Read here rather than at save time: the save
        // resolves several ticks downstream, where the shooter
        // is no longer the ball's `previous_owner` on every
        // path and his fatigue bands have already moved on.
        let shooter_threat = field
            .get_player(shoot_event_model.from_player_id)
            .map(|p| sc::shot_threat(p, setup.minute))
            .unwrap_or(SaveModel::NEUTRAL_THREAT);
        Some(ShotCrossing {
            defending_side,
            goal_line_x,
            goal_line_y,
            goal_line_z,
            true_goal_line_y,
            shooter_threat,
            seen_from,
            ticks_to_goal,
        })
    }

    /// Where the keeper believes the ball will cross, and how far his read
    /// is from the truth. Returns both lines and the point he sees it from.
    #[allow(clippy::too_many_arguments)]
    fn keeper_read_line(
        field: &MatchField,
        context: &MatchContext,
        setup: &ShotSetup,
        shoot_event_model: &ShootingEventContext,
        defending_side: PlayerSide,
        goal_line_y: f32,
        dx: f32,
        ticks_to_goal: f32,
        vx: f32,
        vy: f32,
        dead_ball: Option<DeadBallStrike>,
    ) -> (f32, f32, Vector3<f32>) {
        /// How far off the true crossing point a keeper's committed line
        /// can be, in game units, before the flight-time scaling. 18u is
        /// 2.25 m — the width a placed shot beats a set keeper by.
        const KEEPER_PLACEMENT_READ: f32 = 18.0;
        // ── The keeper does not know where it is going ────────
        //
        // This cache is what the goalkeeper states steer onto, so
        // whatever it says is where he will be standing when the
        // ball arrives. Handing him the exact crossing point
        // means `lateral_error` collapses to ~0, `reach_ratio`
        // with it, and every save resolves at `CENTRED_BASE` —
        // the 0.88 "keeper is standing where the ball is going"
        // ceiling. Measured consequence: an 82% population save
        // rate against a real 67%, and it was not the save
        // model's calibration at fault, it was that the model's
        // hardest case never occurred.
        //
        // A keeper reads the striker's body and commits; he is
        // beaten by placement inside a couple of metres all the
        // time. The error shrinks with flight time, because a
        // ball he can watch for longer is one he reads better —
        // so a close-range piledriver beats him more often than a
        // 25-yard effort, which is the right way round.
        // …and HOW BADLY he reads it is a property of the keeper.
        //
        // This term had no keeper in it. The error was a constant
        // scaled only by flight time, so the one quantity that
        // decides whether a set keeper is standing in the right
        // place was identical for an international and a youth
        // third choice — all keeper quality lived downstream in
        // the save roll. Reading the striker's body is exactly
        // what `positioning` / `anticipation` / `decisions` /
        // `concentration` are for, and the profile already blends
        // them into one number.
        //
        // CENTRED on the population, not widened: an average
        // keeper (0.5) gets 1.0× and the population save rate is
        // untouched, while the band opens ±30% around it. The same
        // discipline `SaveModel::strike_power` documents — an
        // uncentred quality term does not add a skill axis, it
        // silently recalibrates the whole model.
        let keeper_read = field
            .players
            .iter()
            .find(|p| {
                p.side == Some(defending_side)
                    && p.tactical_position.current_position.position_group()
                        == PlayerFieldPositionGroup::Goalkeeper
                    && !p.off_pitch
            })
            .map(|k| {
                GoalkeeperSkillProfile::from_player(
                    k,
                    &GoalkeeperSkillInputs {
                        minute: sc::minute_from_ms(context.total_match_time),
                        condition_pct: k.player_attributes.condition_percentage() as f32,
                    },
                )
                .positioning
            })
            .unwrap_or(0.5);
        // A free kick is hidden behind its wall until it is over it,
        // so the keeper reads the flight he sees, from the wall on.
        let to_line = Vector3::new(dx, vy * ticks_to_goal, 0.0);
        let seen_from = match dead_ball {
            Some(_)
                if shoot_event_model.shot_type == ShotType::DirectFreeKick
                    && setup.wall_stopper.is_none()
                    && FreeKickBand::from_distance(setup.horizontal_distance)
                        != FreeKickBand::Far =>
            {
                field.ball.position
                    + to_line.normalize() * RestartShape::WALL_DISTANCE.min(to_line.norm())
            }
            _ => field.ball.position,
        };
        let hidden = (seen_from - field.ball.position).xy().norm() / vx.abs();
        let read_error = {
            let seen = ((ticks_to_goal - hidden) / 120.0).clamp(0.0, 1.0);
            KEEPER_PLACEMENT_READ
                * (1.0 - seen * 0.55)
                * (1.0 + (GoalkeeperSkillProfile::POPULATION_READ - keeper_read) * 0.60)
        };
        // Diagnostic switch: with `OF_GK_READ_OFF` set, the keeper
        // reads the crossing point exactly. The A/B control for the
        // placement read — it moves the population save rate, so
        // "what does the read error cost?" cannot be answered by
        // reading the diff. The draw is taken either way so the
        // seeded RNG stream stays phase-aligned between the arms;
        // same pattern as `SaveModel::save_when_beaten`.
        let drawn = context.rng.jitter(0.0, read_error);
        static READ_OFF: OnceLock<bool> = OnceLock::new();
        // Kept unshadowed: the post-shot expectation below is a
        // property of the STRIKE and must not carry the keeper's
        // mistake — the same rule its own note states about
        // reading where he was standing.
        let true_goal_line_y = goal_line_y;
        let goal_line_y = if *READ_OFF.get_or_init(|| var("OF_GK_READ_OFF").is_ok()) {
            true_goal_line_y
        } else {
            true_goal_line_y + drawn
        };
        (goal_line_y, true_goal_line_y, seen_from)
    }

    /// The positional-defending credit: goal-side of the ball and inside
    /// the lane the shot is travelling, at the instant of the strike.
    fn credit_shot_coverage(
        field: &mut MatchField,
        defending_side: PlayerSide,
        goal_line_x: f32,
        goal_line_y: f32,
    ) {
        let ball_x = field.ball.position.x;
        let ball_y = field.ball.position.y;
        let span_x = goal_line_x - ball_x;
        let span_y = goal_line_y - ball_y;
        let span = (span_x * span_x + span_y * span_y).sqrt().max(1.0);
        for p in field.players.iter_mut() {
            if p.side != Some(defending_side)
                || p.tactical_position.current_position.position_group()
                    == PlayerFieldPositionGroup::Goalkeeper
            {
                continue;
            }
            let goal_side = match defending_side {
                PlayerSide::Left => p.position.x < ball_x,
                PlayerSide::Right => p.position.x > ball_x,
            };
            if !goal_side {
                continue;
            }
            let cross = ((p.position.x - ball_x) * span_y - (p.position.y - ball_y) * span_x).abs();
            if cross / span <= 60.0 {
                p.statistics.note_shot_covered_in_position();
            }
        }
    }

    /// Defensive picture at the strike — see `block_diag`.
    #[cfg(feature = "match-logs")]
    fn note_shot_defensive_census(
        field: &MatchField,
        context: &mut MatchContext,
        shoot_event_model: &ShootingEventContext,
        defending_side: PlayerSide,
        goal_line_x: f32,
        goal_line_y: f32,
    ) {
        let ball_x = field.ball.position.x;
        let ball_y = field.ball.position.y;
        let ball_to_goal = (goal_line_x - ball_x).abs();
        let (mut goalside, mut near_line) = (0u64, 0u64);
        let (mut def_seen, mut def_depth_sum) = (0u64, 0.0f32);
        // How much space the shooter actually had. Measured
        // from the BALL rather than from the shooter's body:
        // it is the ball a defender has to reach, and the
        // shot models read their pressure counts around the
        // striking player at the same instant.
        let mut nearest_def = f32::MAX;
        for p in &field.players {
            if p.side != Some(defending_side)
                || p.tactical_position.current_position.position_group()
                    == PlayerFieldPositionGroup::Goalkeeper
            {
                continue;
            }
            // How deep the BACK LINE actually is, whether or
            // not it is goal-side of the ball — this is what
            // says "the line never dropped" as opposed to
            // "the line dropped but scattered". Defender
            // group only: averaging all ten outfielders lets
            // their forwards, camped on the halfway line,
            // dominate the mean and hide the back four
            // entirely.
            if p.tactical_position.current_position.position_group()
                == PlayerFieldPositionGroup::Defender
            {
                def_seen += 1;
                def_depth_sum += (goal_line_x - p.position.x).abs();
                if let PlayerState::Defender(ds) = p.state {
                    BlockDiag::note_defender_state(ds as usize);
                }
            }
            nearest_def = nearest_def.min((p.position.x - ball_x).hypot(p.position.y - ball_y));
            let is_goalside = match defending_side {
                PlayerSide::Left => p.position.x < ball_x,
                PlayerSide::Right => p.position.x > ball_x,
            };
            if !is_goalside {
                continue;
            }
            goalside += 1;
            // Perpendicular offset from the straight line the
            // ball is taking to its target.
            let span_x = goal_line_x - ball_x;
            let span_y = goal_line_y - ball_y;
            let span = (span_x * span_x + span_y * span_y).sqrt().max(1.0);
            let cross = ((p.position.x - ball_x) * span_y - (p.position.y - ball_y) * span_x).abs();
            if cross / span <= 30.0 {
                near_line += 1;
            }
        }
        if nearest_def < f32::MAX {
            BlockDiag::note_shot_pressure(nearest_def);
        }
        MidfielderCensus::note_strike(
            field,
            shoot_event_model.from_player_id,
            &context.penalty_area(defending_side == PlayerSide::Left),
        );
        context
            .forward_census
            .get_mut()
            .note_shot_struck(shoot_event_model.from_player_id);
        BlockDiag::note_strike(
            goalside,
            near_line,
            ball_to_goal,
            if def_seen == 0 {
                0.0
            } else {
                def_depth_sum / def_seen as f32
            },
        );
    }

    fn handle_shoot_event(
        shoot_event_model: ShootingEventContext,
        field: &mut MatchField,
        context: &mut MatchContext,
        match_data: &mut ResultMatchPositionData,
        direct_assister_id: Option<u32>,
    ) {
        let Some(setup) = Self::shot_setup(&shoot_event_model, field, context) else {
            return;
        };
        let placement = Self::shot_placement(&shoot_event_model, &setup, field, context);
        let launch = Self::shot_launch(&setup, &placement, field, &context.rng);
        let xg = Self::record_shot_xg(&setup, &shoot_event_model, field);
        Self::record_shot_chance(
            &shoot_event_model,
            &setup,
            &launch,
            xg,
            direct_assister_id,
            field,
            context,
            match_data,
        );
        Self::apply_shot_release(
            &setup,
            &placement,
            &launch,
            &shoot_event_model,
            field,
            context,
        );
        Self::apply_shot_spin(&setup, &placement, &launch, field);
        // Shorter flight protection for shots — allows defenders/GK to claim sooner
        field.ball.flags.in_flight_state = 40;
        #[cfg(feature = "match-logs")]
        Self::note_shot_strike_census(&setup, &shoot_event_model, field, context);
        Self::cache_shot_target(
            &setup,
            &placement,
            &shoot_event_model,
            &launch,
            field,
            context,
        );
    }

    /// Hand the struck ball to the world: the shooter's touch, the
    /// offside snapshot, the ownership reset and the launch velocity.
    fn apply_shot_release(
        setup: &ShotSetup,
        placement: &ShotPlacement,
        launch: &ShotLaunch,
        shoot_event_model: &ShootingEventContext,
        field: &mut MatchField,
        context: &MatchContext,
    ) {
        // Stash the shooter so the GK ledger hooks (save / catch / parry
        // / goal handlers) can resolve him without re-deriving. The
        // per-shot expectation itself is stamped below, once the shot's
        // projected crossing point is known — it is a function of WHERE
        // the ball is going, which this point in the handler does not
        // know yet.
        #[cfg(feature = "match-logs")]
        {
            #[cfg(feature = "match-logs")]
            use crate::r#match::engine::ball::ball::arrival_diag::ShotTiming;
            let now = context.current_tick();
            let since_grant = (field.ball.current_owner == Some(shoot_event_model.from_player_id))
                .then(|| now.saturating_sub(field.ball.granted_at));
            let buckets = ShotTiming::buckets(
                since_grant,
                now.saturating_sub(field.ball.last_release_tick),
            );
            ShotTiming::note_shot(buckets);
            field.ball.shot_timing = Some(buckets);
        }
        field.ball.last_shot_shooter_id = Some(shoot_event_model.from_player_id);
        field.ball.last_shot_struck_tick = context.current_tick();
        field.ball.last_shot_on_frame = false;
        // His strike is the ball's last touch. A header or a volley is
        // struck off a ball he never owned, and left on whoever touched it
        // before — the defender who headed the cross out — a shot he put
        // wide was given as a corner. Uncontrolled: a strike is not a
        // possession, and it does not spend a set piece's touches.
        #[cfg(feature = "match-logs")]
        {
            field.ball.touch_kind_hint = Some(TouchKind::Shot);
        }
        field.ball.record_touch(
            shoot_event_model.from_player_id,
            setup.shooter_team_id,
            context.current_tick(),
            false,
        );
        // A shot is a team-mate playing the ball: a rebound off the keeper
        // or the post to a man who was offside when it was struck is
        // offside.
        field.ball.offside_snapshot = Self::build_offside_snapshot(
            shoot_event_model.from_player_id,
            field.ball.pass_origin_restart,
            field,
            context.current_tick(),
        );
        #[cfg(feature = "match-logs")]
        {
            field.ball.last_shot_struck_dist = setup.horizontal_distance;
        }
        // Cleared here so a shot whose target cannot be projected (the
        // `else` arm below) can never leave the previous shot's value on
        // the ball for the next keeper credit to pick up.
        field.ball.last_shot_xgot = 0.0;

        field.ball.previous_owner = Some(shoot_event_model.from_player_id);
        field.ball.current_owner = None;
        field.ball.pass_target_player_id = None;
        // Shot arms the carry tracker — clear the carry; if a goal /
        // save resolves, no carry credit is owed for the player who
        // just shot.
        field.ball.carry_owner = None;
        // Likewise clear pass metadata — a shot ends the live pass
        // window and the receiver-becomes-shooter case has already
        // been credited by the dispatch site above.
        field.ball.clear_pending_pass_metadata();
        field.ball.velocity = launch.final_velocity;
        let _ = placement;
    }

    /// Rotation to match the strike: sidespin solved from the curl offset
    /// and topspin on a rising effort.
    fn apply_shot_spin(
        setup: &ShotSetup,
        placement: &ShotPlacement,
        launch: &ShotLaunch,
        field: &mut MatchField,
    ) {
        // Rotation to match the strike. Two axes, both of them real:
        //
        // * SIDESPIN, solved so the Magnus force bends the ball back by
        //   exactly the `curl_units` the launch line was offset by. With
        //   constant lateral acceleration `a` over flight time `T`, the
        //   deflection is `d = ½aT²`, and the Magnus term contributes
        //   `a_y = C·ω_z·v_x`, so `ω_z = 2d / (T²·C·v_x)`.
        // * TOPSPIN on a rising strike, which is what makes a long-range
        //   effort dip back under the bar. The apex-solved parabola is
        //   symmetric and can never dip on its own.
        let final_velocity = launch.final_velocity;
        let vx = final_velocity.x;
        let vy = final_velocity.y;
        let speed = (vx * vx + vy * vy).sqrt();
        let mut spin = Vector3::zeros();
        if speed > 0.05 && vx.abs() > 0.05 && setup.horizontal_distance > 1.0 {
            let ticks = setup.horizontal_distance / speed;
            if ticks > 1.0 {
                let accel_y = 2.0 * placement.curl_units / (ticks * ticks);
                spin.z = accel_y / (SpinModel::MAGNUS_COEFF * vx);
            }
            // A shot struck to rise is struck with the laces over the
            // top of the ball. Scaled by how high the strike was
            // aimed, so a low drive carries none — unless the kick has
            // already decided its topspin, which its flight was solved
            // with.
            let dir = Vector3::new(vx / speed, vy / speed, 0.0);
            match placement.dead_ball.and_then(|kick| kick.dip) {
                Some(dip) => spin += SpinModel::from_strike(dir, 0.0, -dip, 1.0),
                None => {
                    let rise = (launch.struck_apex - 0.8).max(0.0) / 3.0;
                    if rise > 0.0 {
                        spin +=
                            SpinModel::from_strike(dir, 0.0, -rise * 0.55, setup.technique_skill);
                    }
                }
            }
        }
        // The curl term above is solved by division (`accel_y / vx`),
        // so a shot struck slowly across the face of goal can ask for
        // a rotation no human generates. Clamped for the same reason
        // the cross path is — see `SpinModel::clamped`.
        field.ball.spin = SpinModel::clamped(spin);
    }

    /// Book a save credited outside the physics path under its
    /// `save_accounting_stats` site.
    #[cfg(feature = "match-logs")]
    #[inline]
    fn dbg_save_credit(site: usize, had_shooter: bool, prev_owner_none: bool, shooter_found: bool) {
        use std::sync::atomic::Ordering;
        save_accounting_stats::SAVES_CREDITED[site].fetch_add(1, Ordering::Relaxed);
        save_accounting_stats::SHOTS_FACED_INC[site].fetch_add(1, Ordering::Relaxed);
        if shooter_found {
            save_accounting_stats::ON_TARGET_PAIRED[site].fetch_add(1, Ordering::Relaxed);
        }
        if !had_shooter || prev_owner_none {
            save_accounting_stats::PREVIOUS_OWNER_NONE[site].fetch_add(1, Ordering::Relaxed);
        }
        if had_shooter && !shooter_found {
            save_accounting_stats::SHOOTER_MISSING[site].fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Book one state-machine gather into [`KeeperGatherDiag`]: how far the
    /// ball was, how fast it was still going, what the keeper was doing, and
    /// whether the shot it belonged to was ever going to hit the goal.
    #[cfg(feature = "match-logs")]
    fn census_gather(player_id: u32, field: &MatchField, context: &MatchContext) {
        let Some(player) = field.players.iter().find(|p| p.id == player_id) else {
            return;
        };
        let gap = (player.position.x - field.ball.position.x)
            .hypot(player.position.y - field.ball.position.y);
        let diving = player.state == PlayerState::Goalkeeper(GoalkeeperState::Diving);
        if let PlayerState::Goalkeeper(s) = player.state {
            KeeperGatherDiag::note_state(s, player.is_airborne());
        }
        let shot = field.ball.cached_shot_target.as_ref().map(|t| {
            let (goal_x, goal_y) = match t.defending_side {
                PlayerSide::Left => (context.goal_positions.left.x, context.goal_positions.left.y),
                PlayerSide::Right => (
                    context.goal_positions.right.x,
                    context.goal_positions.right.y,
                ),
            };
            let (frame_y, frame_z) = field.ball.projected_crossing(goal_x);
            (
                (frame_y - goal_y).abs() > GOAL_MOUTH_HALF_WIDTH,
                frame_z > GOAL_HEIGHT,
            )
        });
        KeeperGatherDiag::note_grant(
            gap,
            field.ball.velocity.norm(),
            player.is_airborne(),
            diving,
            shot,
        );
        #[cfg(feature = "match-logs")]
        use crate::r#match::engine::ball::ball::frame_trace::FrameTrace;
        if FrameTrace::captures_gathers() {
            FrameTrace::open(format!(
                "GATHER gk={} {} h={:.2} gap={:.1}u ({:.2}m) ballv={:.2} shot={}",
                player_id,
                player.state,
                player.height,
                gap,
                gap * 0.125,
                field.ball.velocity.norm(),
                match shot {
                    Some((true, _)) => "WIDE",
                    Some((_, true)) => "OVER",
                    Some(_) => "on-frame",
                    None => "none",
                },
            ));
        }
    }

    fn handle_caught_ball_event(player_id: u32, field: &mut MatchField, context: &MatchContext) {
        // You cannot catch a ball you are not near. Checked BEFORE the save
        // credit below, deliberately: a catch resolved while the ball was
        // still metres away was being booked as a save for a shot the
        // keeper never reached, which is how saves/on-target climbed above
        // its calibrated 67%.
        if !Self::can_take_possession(player_id, field) {
            #[cfg(feature = "match-logs")]
            KeeperGatherDiag::note_refused();
            return;
        }
        #[cfg(feature = "match-logs")]
        Self::census_gather(player_id, field, context);
        #[cfg(feature = "match-logs")]
        if let Some(target) = field.ball.cached_shot_target.as_ref()
            && field.get_player(player_id).and_then(|p| p.side) == Some(target.defending_side)
        {
            KeeperCensus::note_machine(target.save_rolled);
        }

        // Detect saves: ball was moving and came from an opponent
        let ball_was_moving = field.ball.velocity.norm_squared() > 0.25;
        let last_owner_team = field.ball.previous_owner.and_then(|prev_id| {
            field
                .players
                .iter()
                .find(|p| p.id == prev_id)
                .map(|p| p.team_id)
        });
        let gk_team = field
            .players
            .iter()
            .find(|p| p.id == player_id)
            .map(|p| p.team_id);
        let opponent_ball =
            ball_was_moving && last_owner_team.is_some() && last_owner_team != gk_team;

        // Save credit requires both: the ball was moving from an opponent
        // AND the catch resolves a real shot (cached_shot_target set).
        // Without the shot gate, every cross / through-ball / clearance
        // that ends in the keeper's hands counted as a save — pushing
        // saves/on-target above 100% (more "saves" than on-target shots).
        if opponent_ball {
            // ONE SHOT, ONE ROLL — and the physics may already have had it.
            //
            // `Ball::try_save_shot` latches `save_rolled` BEFORE it rolls.
            // When the keeper is beaten it returns without clearing
            // `cached_shot_target`, because the ball is still live and still
            // a shot. So a shot the physics had already adjudicated as BEATEN
            // arrived here with its cache armed, and any subsequent gather —
            // off the post, off a defender, a ball dying at his feet — was
            // booked as a save he had already been measured as not making.
            //
            // `save_rolled` is exactly the right discriminator: false means
            // the physics never adjudicated this shot at all (it was gathered
            // before it reached the arrival window — a cross plucked out of
            // the air, a long shot claimed early), and those ARE saves.
            let already_adjudicated = field
                .ball
                .cached_shot_target
                .as_ref()
                .is_some_and(|t| t.save_rolled);
            let was_shot = field.ball.cached_shot_target.is_some() && !already_adjudicated;
            if was_shot && field.ball.shot_on_frame(&context.goal_positions) {
                let shooter_id = field.ball.previous_owner;
                let shot_xg = field.ball.last_shot_xgot;
                if let Some(player) = field.get_player_mut(player_id) {
                    player.statistics.note_shot_faced(shot_xg, true);
                }
                let mut shooter_found = false;
                if let Some(sid) = shooter_id
                    && let Some(shooter) = field.get_player_mut(sid)
                {
                    shooter.memory.credit_shot_on_target();
                    shooter_found = true;
                }
                #[cfg(feature = "match-logs")]
                Self::dbg_save_credit(1, shooter_id.is_some(), shooter_id.is_none(), shooter_found);
                let _ = shooter_found;
                field.ball.clear_shot_metadata();
            } else if was_shot {
                // Going wide or over: he has collected it, and it was no save.
                field.ball.clear_shot_metadata();
            } else {
                Self::credit_command_moment(player_id, field, context);
            }
        }

        if let Some(team_id) = field.get_player(player_id).map(|p| p.team_id) {
            let carrier = field
                .ball
                .controlled_by
                .filter(|id| field.ball.current_owner == Some(*id));
            Self::credit_take(player_id, carrier, field, context);
            field
                .ball
                .take_into_hands(player_id, team_id, context.current_tick());
        }
    }

    /// A gather of an opponent's ball that reads as commanding the box is
    /// credited as one — earned rather than granted (see [`GkClaimContest`]
    /// on why ~15 gathers a match were being counted as commanding the
    /// box). The weight IS the probability, so a half-contested ball counts
    /// half the time. Whether a claim holds is the aerial contest's.
    fn credit_command_moment(player_id: u32, field: &mut MatchField, context: &MatchContext) {
        let is_keeper = field.players.iter().any(|p| {
            p.id == player_id
                && p.tactical_position.current_position.position_group()
                    == PlayerFieldPositionGroup::Goalkeeper
        });
        if !is_keeper {
            return;
        }
        let situation = GkClaimContest::assess(field, player_id);
        #[cfg(feature = "match-logs")]
        gk_claim_diag::GATHERS.fetch_add(1, Ordering::Relaxed);
        if context.rng.unit_f32() >= situation.command_weight {
            return;
        }
        #[cfg(feature = "match-logs")]
        gk_claim_diag::COMMAND_MOMENTS.fetch_add(1, Ordering::Relaxed);
        if let Some(gk) = field.get_player_mut(player_id) {
            gk.statistics.note_gk_command_action();
        }
    }

    fn handle_move_player_event(player_id: u32, position: Vector3<f32>, field: &mut MatchField) {
        // Stale event ids (sent-off player, halftime swap mid-tick)
        // are no-ops rather than crashes.
        if let Some(player) = field.get_player_mut(player_id) {
            #[cfg(feature = "match-logs")]
            {
                use crate::r#match::engine::ball::ball::teleport as tc;
                tc::PlayerTeleportCensus::note_firing(tc::PSITE_MOVE_PLAYER);
                tc::PlayerTeleportCensus::note(tc::PSITE_MOVE_PLAYER, player.position, position);
            }
            player.position = position;
        }
    }

    /// Take a player off the ground. `MatchPlayer::leap` is a no-op for
    /// anyone already airborne, so a repeated request during a contest
    /// cannot hold him up there.
    fn handle_leap_event(player_id: u32, apex: f32, field: &mut MatchField) {
        if let Some(player) = field.get_player_mut(player_id) {
            player.leap(apex);
        }
    }

    /// Whose event is this? Diagnostic only: the dead-ball census splits
    /// refused events by whether a goalkeeper raised them, because that
    /// split is what identified the artefact in the first place.
    ///
    /// `ClearBall` carries a velocity and no id — it applies to whoever
    /// holds the ball — so it reports `None` rather than guessing.
    #[cfg(feature = "match-logs")]
    fn actor_of(event: &PlayerEvent) -> Option<u32> {
        match event {
            PlayerEvent::PassTo(pass) => Some(pass.from_player_id),
            PlayerEvent::Shoot(shot) => Some(shot.from_player_id),
            PlayerEvent::ClearBall(id, _)
            | PlayerEvent::MiscuedClearance(id, _)
            | PlayerEvent::KnockDown(id, _)
            | PlayerEvent::PutOut(id, _)
            | PlayerEvent::BallCollision(id)
            | PlayerEvent::TacklingBall(id)
            | PlayerEvent::BallOwnerChange(id)
            | PlayerEvent::MoveBall(id, _)
            | PlayerEvent::ClaimBall(id)
            | PlayerEvent::GainBall(id)
            | PlayerEvent::CaughtBall(id)
            | PlayerEvent::RequestHeading(id, _)
            | PlayerEvent::RequestShot(id, _)
            | PlayerEvent::RequestBallReceive(id)
            | PlayerEvent::TakeBall(id) => Some(*id),
            _ => None,
        }
    }

    fn handle_take_ball_event(player_id: u32, field: &mut MatchField) {
        if let Some(player) = field.get_player_mut(player_id) {
            player.run_for_ball();
        }
    }

    fn handle_request_ball_receive(player_id: u32, field: &mut MatchField, context: &MatchContext) {
        // Only allow if ball is close and either unowned or this player is the target
        let is_target = field.ball.pass_target_player_id == Some(player_id);
        let is_unowned = field.ball.current_owner.is_none();

        if !is_target && !is_unowned {
            return;
        }

        // Copy ball position to avoid borrow conflict
        let ball_pos = field.ball.position;

        // Height off HIS reach rather than off yet another 2.8 literal —
        // this was the fourth copy of that number. The 3.5u radius is a
        // reception distance and stays a reception distance.
        let Some((distance, in_reach)) =
            field.players.iter().find(|p| p.id == player_id).map(|p| {
                let dx = p.position.x - ball_pos.x;
                let dy = p.position.y - ball_pos.y;
                (
                    (dx * dx + dy * dy).sqrt(),
                    PlayerReach::under_ceiling(&field.ball, p),
                )
            })
        else {
            return;
        };

        if distance < 3.5 && in_reach {
            // Taking control settles the live pass window — see
            // `resolve_pending_pass_on_control`.
            Self::resolve_pending_pass_on_control(player_id, field, context);
            let carrier = field.ball.current_owner;
            field.ball.previous_owner = carrier;
            field.ball.current_owner = Some(player_id);
            Self::credit_take(player_id, carrier, field, context);
            field.ball.pass_target_player_id = None;
            field.ball.ownership_duration = 0;
            field.ball.claim_cooldown = 15;
            field.ball.flags.in_flight_state = 0;
        }
    }

    /// A foul is a contact first and an offence second. Whether it hurt
    /// the man fouled is rolled before the referee decides anything, so the
    /// referee can see it — he does not play advantage over an injured
    /// player — and it is applied after the whistle, so the physio holds the
    /// free kick rather than a drop ball replacing it.
    fn handle_commit_foul_event(
        foul: FoulCommitted,
        field: &mut MatchField,
        context: &mut MatchContext,
    ) {
        let victim = field.get_player(foul.fouled).map(|p| p.id);
        // Where the offence was: on the man fouled, which is the ball for a
        // challenge on the carrier and somewhere else for a shirt pulled
        // off it.
        let spot = victim
            .and_then(|id| field.get_player(id))
            .map_or(field.ball.position, |p| p.position);
        let injury = victim.and_then(|victim| {
            MatchInjury::roll_contact(
                field,
                context,
                victim,
                InjuryRisk::foul_impulse(foul.severity),
            )
            .map(|hurt| (victim, hurt))
        });
        let stops_play = injury.is_some_and(|(_, hurt)| hurt > InjuryGrade::Knock);
        Self::whistle_foul(foul, spot, stops_play, field, context);
        if let Some((victim, hurt)) = injury {
            MatchInjury::befall(field, context, victim, InjuryCause::Contact, hurt);
        }
    }

    /// Handball where it happened — a penalty in his own area — and a
    /// card more likely when the shot was going in. Most blocks off an arm
    /// are not deliberate and get no card at all.
    fn whistle_handball(
        player_id: u32,
        goal_bound: bool,
        field: &mut MatchField,
        context: &mut MatchContext,
    ) {
        let Some(spot) = field.get_player(player_id).map(|p| p.position) else {
            return;
        };
        Self::award_restart_for_foul(player_id, FoulSeverity::Normal, spot, field, context);
        let now = context.total_match_time;
        if let Some(p) = field.get_player_mut(player_id) {
            p.fouls_committed = p.fouls_committed.saturating_add(1);
            p.statistics.add_foul(now);
        }
        let (yellow, red) = if goal_bound {
            (0.35, 0.15)
        } else {
            (0.15, 0.0)
        };
        Self::apply_card_decision(
            player_id,
            FoulSeverity::Normal,
            FoulSource::Handball,
            yellow,
            red,
            field,
            context,
        );
    }

    fn whistle_foul(
        foul: FoulCommitted,
        spot: Vector3<f32>,
        injury_stops_play: bool,
        field: &mut MatchField,
        context: &mut MatchContext,
    ) {
        let FoulCommitted {
            fouler: fouler_id,
            severity,
            source,
            ..
        } = foul;
        Self::note_foul_census(fouler_id, field, context);
        // Referee marginal-call gate. The tackling code emits a foul
        // whenever a contact passes its `committed_foul` roll; the
        // referee then decides whether to actually blow the whistle.
        // Clear / violent fouls are near-certain to be called; normal
        // contact is genuinely referee-dependent (a strict referee
        // calls more, a lenient one waves play on). The card decision
        // is computed only when the whistle goes — a missed call costs
        // nobody a yellow.
        let call_ctx =
            FoulResolver::build_call_context(fouler_id, severity, source, spot, field, context);
        let call_prob = context
            .referee
            .foul_call_prob(&context.environment, call_ctx);
        if context.rng.unit_f32() >= call_prob {
            // Missed / waved-on contact. Nothing is recorded: no foul
            // stat, no card, no restart. Play continues. This is the
            // marginal-call behaviour that lets a lenient referee
            // produce a low-foul match without changing the underlying
            // tackle / press model.
            if let Some(fouler) = field.get_player_mut(fouler_id) {
                fouler.on_foul_played_on(foul.challenge);
            }
            return;
        }

        // A foul inside an advantage window ends it: the first offence is
        // still owed its card, and play is stopped for this one.
        if let Some(first) = context.pending_advantage.take() {
            Self::apply_card_decision(
                first.fouler_id,
                first.severity,
                first.source,
                first.yellow_prob,
                first.red_prob,
                field,
                context,
            );
        }

        let Some((card_yellow_prob, card_red_prob)) = Self::foul_cards(foul, spot, field, context)
        else {
            return;
        };

        if Self::play_advantage(
            foul,
            spot,
            injury_stops_play,
            card_yellow_prob,
            card_red_prob,
            field,
            context,
        ) {
            return;
        }

        Self::stop_play_for_foul(foul, spot, card_yellow_prob, card_red_prob, field, context);
    }

    /// Foul-source census: which STATE decided this contact, and was the
    /// ball in the fouler's own box at the time (i.e. is this a penalty
    /// candidate). Recorded before the referee gate so the emitted rate
    /// and the whistled rate can be told apart. Restraining the tackle
    /// model cut tackles 22.4 → 18.3 and moved the penalty rate by
    /// nothing at all, which means the box fouls are being emitted
    /// somewhere else — this says where.
    #[cfg_attr(not(feature = "match-logs"), allow(unused_variables))]
    fn note_foul_census(fouler_id: u32, field: &MatchField, context: &MatchContext) {
        #[cfg(feature = "match-logs")]
        if let Some(f) = field.players.iter().find(|p| p.id == fouler_id) {
            let in_box = f
                .side
                .map(|s| {
                    context
                        .penalty_area(s == PlayerSide::Left)
                        .contains(&field.ball.position)
                })
                .unwrap_or(false);
            FoulCensus::note(
                f.motion_trace.decided_in.unwrap_or(f.state).compact_id(),
                in_box,
            );
        }
    }

    /// Card probabilities for this contact, computed only once the
    /// whistle has gone.
    fn foul_cards(
        foul: FoulCommitted,
        spot: Vector3<f32>,
        field: &MatchField,
        context: &MatchContext,
    ) -> Option<(f32, f32)> {
        let FoulCommitted {
            fouler: fouler_id,
            severity,
            source,
            ..
        } = foul;
        let match_second = context.total_match_time;
        let card_modifier = context.referee.card_modifier(&context.environment);
        match source {
            FoulSource::ProfessionalFoul => {
                Self::professional_foul_cards(fouler_id, spot, field, context)
            }
            FoulSource::KeeperSmother | FoulSource::Tackle | FoulSource::Holding => {
                Self::denial_cards(foul, spot, field, context).or_else(|| {
                    Self::compute_card_probs(
                        fouler_id,
                        severity,
                        field,
                        match_second,
                        card_modifier,
                    )
                })
            }
            _ => Self::compute_card_probs(fouler_id, severity, field, match_second, card_modifier),
        }
    }

    /// Advantage: if the fouled team kept possession, the ball is in a
    /// good attacking position, and the foul wasn't violent, the referee
    /// waves play on. The pending advantage is stashed on context; the
    /// per-tick advantage check resolves it later. Violent fouls always
    /// stop play — `should_play_advantage` hard-blocks them on
    /// severity >= 0.85. Returns whether the advantage was played.
    fn play_advantage(
        foul: FoulCommitted,
        spot: Vector3<f32>,
        injury_stops_play: bool,
        card_yellow_prob: f32,
        card_red_prob: f32,
        field: &mut MatchField,
        context: &mut MatchContext,
    ) -> bool {
        let FoulCommitted {
            fouler: fouler_id,
            severity,
            source,
            ..
        } = foul;
        let severity_score = match severity {
            FoulSeverity::Normal => 0.20,
            FoulSeverity::Reckless => 0.60,
            FoulSeverity::Violent => 0.90,
        };
        let (fouled_team_id, attack_value, possession_retained) =
            Self::estimate_advantage_inputs(fouler_id, field);
        // No advantage over a man who cannot go on: he was hurt, or he was
        // brought down precisely so that he could not.
        if !(fouled_team_id.is_some()
            && !injury_stops_play
            && source != FoulSource::ProfessionalFoul
            && context.referee.should_play_advantage(
                attack_value,
                possession_retained,
                severity_score,
            ))
        {
            return false;
        }
        let fouled_team_id = fouled_team_id.expect("checked above");
        let start_tick = context.current_tick();
        let window = context.referee.advantage_window_ticks() as u64;
        context.pending_advantage = Some(PendingAdvantage {
            fouler_id,
            start_tick,
            expire_tick: start_tick + window,
            fouled_team_id,
            severity,
            source,
            spot,
            yellow_prob: card_yellow_prob,
            red_prob: card_red_prob,
        });
        // Foul still counts for the player's fouls_committed
        // tally even though play continues.
        if let Some(p) = field.get_player_mut(fouler_id) {
            p.fouls_committed = p.fouls_committed.saturating_add(1);
            p.statistics.add_foul(context.total_match_time);
            p.on_foul_played_on(foul.challenge);
        }
        true
    }

    /// No advantage — proceed to the immediate restart / card path.
    fn stop_play_for_foul(
        foul: FoulCommitted,
        spot: Vector3<f32>,
        card_yellow_prob: f32,
        card_red_prob: f32,
        field: &mut MatchField,
        context: &mut MatchContext,
    ) {
        let FoulCommitted {
            fouler: fouler_id,
            severity,
            source,
            ..
        } = foul;
        // Free-kick protection: the victim gets time without being challenged.
        if field.ball.current_owner.is_some() {
            field.ball.claim_cooldown = 150; // ~2.5 seconds of protection
            field.ball.flags.in_flight_state = 150;
            field.ball.contested_claim_count = 0;
        }
        Self::award_restart_for_foul(fouler_id, severity, spot, field, context);

        // Count the foul for the player (advantage path counted it above).
        if let Some(p) = field.get_player_mut(fouler_id) {
            p.fouls_committed = p.fouls_committed.saturating_add(1);
            p.statistics.add_foul(context.total_match_time);
        }

        Self::apply_card_decision(
            fouler_id,
            severity,
            source,
            card_yellow_prob,
            card_red_prob,
            field,
            context,
        );

        // …and he has something to say about it.
        if let Some(fouler) = field.get_player(fouler_id)
            && !fouler.off_pitch
            && context.rng.unit_f32() < Dissent::caution_chance(fouler, &context.referee)
        {
            Self::apply_card_decision(
                fouler_id,
                FoulSeverity::Normal,
                FoulSource::Dissent,
                1.0,
                0.0,
                field,
                context,
            );
        }
    }

    /// A foul that stopped a promising attack is a caution whatever the
    /// contact; one that denied an obvious goal-scoring opportunity is a
    /// sending-off, as far as the referee reads it so.
    fn professional_foul_cards(
        fouler_id: u32,
        spot: Vector3<f32>,
        field: &MatchField,
        context: &MatchContext,
    ) -> Option<(f32, f32)> {
        let fouler = field.get_player(fouler_id)?;
        let goal = match fouler.side? {
            PlayerSide::Left => context.goal_positions.left,
            PlayerSide::Right => context.goal_positions.right,
        };
        let threat = CounterAttackThreat::from_positions(
            spot,
            goal,
            fouler.position,
            field
                .players
                .iter()
                .filter(|p| p.team_id == fouler.team_id && p.id != fouler_id && !p.off_pitch)
                .map(|p| {
                    (
                        p.position,
                        p.tactical_position.current_position.is_goalkeeper(),
                    )
                }),
        );
        Some((1.0, ProfessionalFoul::red_card_prob(threat)))
    }

    /// A foul on a man through on goal, judged as Law 12 judges a denied
    /// obvious goal-scoring opportunity — see
    /// [`ProfessionalFoul::denial_cards`]. A challenge, a tackle or a
    /// keeper going down at the ball, is a genuine attempt to play it; a
    /// man held is not. A man held is only denied a chance when the ball
    /// is his or is on its way to him: the law weighs the likelihood of
    /// his having it.
    fn denial_cards(
        foul: FoulCommitted,
        spot: Vector3<f32>,
        field: &MatchField,
        context: &MatchContext,
    ) -> Option<(f32, f32)> {
        let FoulCommitted {
            fouler: fouler_id,
            source,
            ..
        } = foul;
        if source == FoulSource::Holding
            && field.ball.current_owner != Some(foul.fouled)
            && field.ball.pass_target_player_id != Some(foul.fouled)
        {
            return None;
        }
        let fouler = field.get_player(fouler_id)?;
        let side = fouler.side?;
        let goal = match side {
            PlayerSide::Left => context.goal_positions.left,
            PlayerSide::Right => context.goal_positions.right,
        };
        let threat = CounterAttackThreat::from_positions(
            spot,
            goal,
            fouler.position,
            field
                .players
                .iter()
                .filter(|p| p.team_id == fouler.team_id && p.id != fouler_id && !p.off_pitch)
                .map(|p| {
                    (
                        p.position,
                        p.tactical_position.current_position.is_goalkeeper(),
                    )
                }),
        );
        let in_area = context
            .penalty_area(side == PlayerSide::Left)
            .contains(&spot);
        ProfessionalFoul::denial_cards(threat, in_area, source != FoulSource::Holding)
    }

    /// Compute the (yellow_prob, red_prob) pair for the foul. Reads
    /// the fouler's skills/personality/foul history. Returns None if
    /// the fouler can't be found (red-card race condition).
    fn compute_card_probs(
        fouler_id: u32,
        severity: FoulSeverity,
        field: &MatchField,
        _match_second: u64,
        card_modifier: f32,
    ) -> Option<(f32, f32)> {
        let player = field.players.iter().find(|p| p.id == fouler_id)?;

        let aggression = player.skills.mental.aggression / 20.0;
        let composure = player.skills.mental.composure / 20.0;
        let teamwork = player.skills.mental.teamwork / 20.0;
        let dirtiness = player.attributes.dirtiness / 20.0;
        let temperament = player.attributes.temperament / 20.0;
        let sportsmanship = player.attributes.sportsmanship / 20.0;

        let persistent = if player.fouls_committed >= 3 {
            0.15
        } else {
            0.0
        };

        // Second-booking reluctance: real referees demand a clearly
        // card-worthy offence before showing a booked player the
        // second yellow — game management, not box-ticking. Without
        // this, mechanically-booked repeat foulers pushed reds to
        // ~0.65/match (real ~0.15) once the foul-rate fix landed.
        // Damping deepened 0.40 -> 0.15. The note above records reds
        // hitting 0.65/match the last time the foul rate rose; fouls have
        // since roughly doubled again (a second, non-tackle foul source
        // was added), and 0.40 put them straight back at 0.60. A booked
        // player picking up a second is genuinely rare — real football
        // sends off ~0.15-0.20 a match against ~7 bookings.
        let booked_damp = if player.yellow_cards >= 1 { 0.06 } else { 1.0 };

        let aggressor_factor = (aggression * 0.40 - composure * 0.12 - teamwork * 0.08
            + dirtiness * 0.18
            + (1.0 - temperament) * 0.10
            - sportsmanship * 0.10)
            .clamp(-0.25, 0.70);

        let (y, r) = match severity {
            FoulSeverity::Normal => (
                (0.04 + aggressor_factor * 0.18 + persistent * 0.6).clamp(0.02, 0.18),
                0.0_f32,
            ),
            // ⚠ RECKLESS IS A CAUTION. In the Laws that word is the
            // DEFINITION of a yellow card — "acts with disregard to the
            // danger to, or consequences for, an opponent" — and the
            // sending-off tier is the separate one above it, "using
            // excessive force or endangering the safety of an opponent",
            // which this engine models as `Violent`. A straight red for
            // the last genuine red offence, denying an obvious goalscoring
            // opportunity, is modelled separately again in
            // `officiating::management::professional_foul`.
            //
            // So a direct-red band on THIS tier is a third route to a
            // sending-off that the Laws do not have, and it was producing
            // most of them. Measured with the `CARD SOURCE CENSUS`:
            // **REDS 0.395/match = second-yellow 0.090 + direct-reckless
            // 0.285 + direct-violent 0.020** against a real 0.15-0.20.
            // 6.79 reckless fouls are whistled a match and each carried a
            // 1-8% red, so this one band out-produced every legitimate
            // route combined — 72% of all red cards in the game.
            //
            // The ceiling had already been cut 0.18 → 0.08 in the 2026-06
            // discipline round on exactly this reasoning ("reckless is
            // yellow-card territory... direct reds from a reckless (not
            // violent) challenge are rare"); it needed to go to a token
            // tail, not a smaller tax. What survives is the borderline
            // case a referee upgrades on the day.
            FoulSeverity::Reckless => (
                (0.45 + aggressor_factor * 0.30 + persistent * 0.8).clamp(0.30, 0.85),
                (0.005 + aggressor_factor * 0.018 + persistent * 0.1).clamp(0.002, 0.020),
            ),
            FoulSeverity::Violent => (0.10_f32, (0.70 + aggressor_factor * 0.30).clamp(0.60, 1.0)),
        };
        let (lo_y, hi_y, lo_r, hi_r) = match severity {
            FoulSeverity::Normal => (0.02, 0.18, 0.0, 0.0),
            FoulSeverity::Reckless => (0.30, 0.85, 0.002, 0.020),
            FoulSeverity::Violent => (0.0, 0.20, 0.60, 1.0),
        };
        Some((
            (y * card_modifier * booked_damp).clamp(lo_y * booked_damp, hi_y),
            (r * card_modifier).clamp(lo_r, hi_r),
        ))
    }

    /// Estimate the post-foul attack value for the referee's advantage
    /// check. Returns the fouled team's id (None if it can't be
    /// inferred), an attack_value in 0..1, and whether the fouled team
    /// currently retains possession.
    fn estimate_advantage_inputs(fouler_id: u32, field: &MatchField) -> (Option<u32>, f32, bool) {
        let fouler = match field.players.iter().find(|p| p.id == fouler_id) {
            Some(p) => p,
            None => return (None, 0.0, false),
        };
        let fouler_team = fouler.team_id;
        let owner_team = field
            .ball
            .current_owner
            .and_then(|id| field.players.iter().find(|p| p.id == id))
            .map(|p| p.team_id);
        let fouled_team_id = if let Some(t) = owner_team {
            if t == fouler_team { None } else { Some(t) }
        } else if fouler_team == field.home_team_id {
            Some(field.away_team_id)
        } else {
            Some(field.home_team_id)
        };
        let possession_retained = owner_team == fouled_team_id;
        let attack_value = if let Some(team) = fouled_team_id {
            let bx = field.ball.position.x;
            let target_right = team == field.home_team_id;
            let progress = if target_right {
                (bx / (field.size.width as f32)).clamp(0.0, 1.0)
            } else {
                (1.0 - bx / (field.size.width as f32)).clamp(0.0, 1.0)
            };
            let base = 0.30 + progress * 0.40;
            let center_y = field.size.height as f32 / 2.0;
            let centrality =
                1.0 - ((field.ball.position.y - center_y).abs() / center_y).clamp(0.0, 1.0);
            let nudge = 0.05 * centrality;
            (base + nudge).clamp(0.0, 1.0)
        } else {
            0.0
        };
        (fouled_team_id, attack_value, possession_retained)
    }

    /// Apply the rolled card decision (yellow / red / second-yellow)
    /// to the fouler. Shared between the immediate-whistle path and
    /// the advantage-resolution path.
    pub(crate) fn apply_card_decision(
        fouler_id: u32,
        severity: FoulSeverity,
        source: FoulSource,
        card_yellow_prob: f32,
        card_red_prob: f32,
        field: &mut MatchField,
        context: &mut MatchContext,
    ) {
        let match_second = context.total_match_time;
        let roll_red = context.rng.unit_f32();
        let roll_yellow = context.rng.unit_f32();

        let direct_red = roll_red < card_red_prob;
        let got_yellow = !direct_red && roll_yellow < card_yellow_prob;

        #[cfg(feature = "match-logs")]
        {
            #[cfg(feature = "match-logs")]
            use crate::mid_run_diag::CardDiag;
            CardDiag::note(0);
            CardDiag::note(match severity {
                FoulSeverity::Normal => 5,
                FoulSeverity::Reckless => 6,
                FoulSeverity::Violent => 7,
            });
            if direct_red {
                CardDiag::note(match severity {
                    FoulSeverity::Violent => 4,
                    _ => 3,
                });
            }
        }

        context.tally.note_whistled(source);

        if !direct_red && !got_yellow {
            return;
        }

        // Re-enabled red cards. The unified foul model + GK violent
        // recalibration brought foul frequency into the spec band, so
        // sending players off no longer cascades into half-empty teams.
        // Direct reds and second yellows both fully send the fouler off.
        let (second_yellow, ends_with_red, temperament_for_psych) = {
            let player = match field.get_player_mut(fouler_id) {
                Some(p) => p,
                None => return,
            };
            let temperament = player.attributes.temperament;
            if direct_red {
                player.statistics.add_red_card(match_second);
                context.tally.note_card(source, true);
                (false, true, temperament)
            } else {
                player.yellow_cards = player.yellow_cards.saturating_add(1);
                player.statistics.add_yellow_card(match_second);
                let promoted = player.yellow_cards >= 2;
                #[cfg(feature = "match-logs")]
                CardDiag::note(if promoted { 2 } else { 1 });
                context.tally.note_card(source, false);
                if promoted {
                    context.tally.note_card(source, true);
                    player.statistics.add_red_card(match_second);
                }
                (promoted, promoted, temperament)
            }
        };

        // The name goes in the book before play restarts.
        let pause_ms = if ends_with_red {
            RefereeProfile::SENDING_OFF_PAUSE_MS
        } else {
            RefereeProfile::BOOKING_PAUSE_MS
        };
        let until = context.current_tick() + pause_ms / MATCH_TIME_INCREMENT_MS;
        if let Some(restart) = field.ball.awaiting_restart.as_mut() {
            restart.hold_until(DeadTime::Booking, until);
        }

        // Psychology: a yellow raises nervousness (low-temperament
        // players take a bigger hit); both yellow and red drop
        // confidence via `record_negative`. Tick taken from the
        // outer event so the per-event ordering is preserved.
        let psych_tick = context.current_tick();
        context
            .psychology
            .apply_yellow_card(fouler_id, temperament_for_psych);
        context
            .psychology
            .record_negative(fouler_id, NegativeEvent::YellowCard, psych_tick);

        if ends_with_red && let Some(team_id) = field.get_player(fouler_id).map(|p| p.team_id) {
            field.take_off(fouler_id, context.coach_for_team(team_id).spare_line());
            context.on_sending_off(team_id);
            // Roster effectively changed (one fewer active player) —
            // invalidate the cached team skill composites.
            context.invalidate_skill_aggregates();

            if second_yellow {
                debug!(
                    "Second yellow → red: player {} at {}s (severity {:?})",
                    fouler_id, match_second, severity
                );
            } else {
                debug!(
                    "Direct red: player {} at {}s (severity {:?})",
                    fouler_id, match_second, severity
                );
            }
        } else {
            debug!(
                "Yellow card: player {} at {}s (severity {:?})",
                fouler_id, match_second, severity
            );
        }
    }

    /// Build an offside snapshot at pass-kick. The actual offside call
    /// fires later, when the receiver becomes active — see
    /// `evaluate_offside_snapshot`.
    /// Everybody in an offside position as `passer_id` plays the ball —
    /// see [`OffsideSnapshot`].
    fn build_offside_snapshot(
        passer_id: u32,
        origin: PassOriginRestart,
        field: &MatchField,
        tick: u64,
    ) -> Option<OffsideSnapshot> {
        if origin.is_offside_exempt() {
            return None;
        }
        let passer = field.players.iter().find(|p| p.id == passer_id)?;
        let passer_side = passer.side?;
        let defending = match passer_side {
            PlayerSide::Left => PlayerSide::Right,
            PlayerSide::Right => PlayerSide::Left,
        };
        let line_x = OffsideLine::second_last(
            field
                .players
                .iter()
                .filter(|p| p.side == Some(defending) && !p.off_pitch)
                .map(|p| p.position.x),
            passer_side,
        )?;
        let snapshot = OffsideSnapshot::at_kick(
            origin,
            passer_id,
            passer_side,
            field.ball.position.x,
            line_x,
            field.size.half_width as f32,
            field
                .players
                .iter()
                .filter(|p| p.side == Some(passer_side) && !p.off_pitch)
                .map(|p| (p.id, p.position.x)),
            tick,
        );
        #[cfg(feature = "match-logs")]
        if snapshot.is_some() {
            RestartCensus::note_offside_snapshot();
            if let Some(setter) = field
                .players
                .iter()
                .find(|p| p.side == Some(defending) && !p.off_pitch && p.position.x == line_x)
            {
                DefenderCensus::note_offside_line(setter);
            }
        }
        snapshot
    }

    /// A ball played to the runner the other side's line had stepped up
    /// past: the trap sprung if he was left offside, beaten otherwise.
    fn note_offside_trap(
        passer_id: u32,
        receiver_id: u32,
        snapshot: Option<&OffsideSnapshot>,
        field: &MatchField,
        context: &mut MatchContext,
    ) {
        let Some(passer_team) = field.get_player(passer_id).map(|p| p.team_id) else {
            return;
        };
        let defending = if passer_team == field.home_team_id {
            field.away_team_id
        } else {
            field.home_team_id
        };
        let stepped_past = context
            .defence_plan_for_team(defending)
            .line_step
            .is_some_and(|call| call.runner == receiver_id);
        if stepped_past {
            context
                .tally
                .note_offside_trap(snapshot.is_some_and(|s| s.flags(receiver_id)));
        }
    }

    /// Legacy direct check kept for any in-tree callers that still want
    /// pass-creation-time offside (none should remain after the delayed
    /// resolver).
    #[allow(dead_code)]
    fn is_receiver_offside(receiver_id: u32, passer_id: u32, field: &MatchField) -> bool {
        let receiver = match field.players.iter().find(|p| p.id == receiver_id) {
            Some(p) => p,
            None => return false,
        };

        // Verify passer exists
        if !field.players.iter().any(|p| p.id == passer_id) {
            return false;
        }

        let receiver_side = match receiver.side {
            Some(s) => s,
            None => return false,
        };

        let half_width = field.size.half_width as f32;
        let ball_x = field.ball.position.x;
        let receiver_x = receiver.position.x;

        // Tolerance to avoid marginal false positives
        const TOLERANCE: f32 = 1.0;

        match receiver_side {
            PlayerSide::Left => {
                // Left side attacks right: opponent goal at x = field_width
                // Must be in opponent's half (past halfway)
                if receiver_x < half_width {
                    return false;
                }
                // Must be ahead of the ball (closer to opponent goal)
                if receiver_x <= ball_x + TOLERANCE {
                    return false;
                }
                // Collect all opponents (Right side players)
                // Right side's own goal is at x = field_width
                // Sort DESCENDING so [0] = closest to their goal (GK), [1] = second-to-last
                let mut opponent_xs: Vec<f32> = field
                    .players
                    .iter()
                    .filter(|p| p.side == Some(PlayerSide::Right))
                    .map(|p| p.position.x)
                    .collect();
                opponent_xs.sort_by(|a, b| b.partial_cmp(a).unwrap_or(cmp::Ordering::Equal));

                if opponent_xs.len() < 2 {
                    return false;
                }
                let second_last_x = opponent_xs[1];

                // Offside if receiver is beyond (greater x) the second-to-last opponent
                receiver_x > second_last_x + TOLERANCE
            }
            PlayerSide::Right => {
                // Right side attacks left: opponent goal at x = 0
                // Must be in opponent's half (before halfway)
                if receiver_x > half_width {
                    return false;
                }
                // Must be ahead of the ball (closer to opponent goal, i.e. smaller x)
                if receiver_x >= ball_x - TOLERANCE {
                    return false;
                }
                // Collect all opponents (Left side players)
                // Left side's own goal is at x = 0
                // Sort ASCENDING so [0] = closest to their goal (GK), [1] = second-to-last
                let mut opponent_xs: Vec<f32> = field
                    .players
                    .iter()
                    .filter(|p| p.side == Some(PlayerSide::Left))
                    .map(|p| p.position.x)
                    .collect();
                opponent_xs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(cmp::Ordering::Equal));

                if opponent_xs.len() < 2 {
                    return false;
                }
                let second_last_x = opponent_xs[1];

                // Offside if receiver is beyond (smaller x) the second-to-last opponent
                receiver_x < second_last_x - TOLERANCE
            }
        }
    }

    /// Handle an offside event: stop the ball, award a free kick to the nearest opponent.
    /// The offside itself: one statistic, and nothing else.
    ///
    /// This used to run the whole restart — it wrote the ball to the spot
    /// where the offside player stood when the pass was played, awarded
    /// possession to the nearest opponent, and staged a
    /// `pending_set_piece_teleport` to put him on top of it. That is two
    /// relocations on every one of the 9-12 offsides a match: the ball by
    /// the length of the receiver's run, and a defender out of thin air.
    ///
    /// `Ball::award_offside` now settles all of it on the tick the flag
    /// goes up — where the offence happened, with nothing moved and the
    /// taker walking — so the only thing left for the handler is the
    /// player's own count.
    fn handle_offside_event(offside_player_id: u32, field: &mut MatchField) {
        if let Some(player) = field.players.iter_mut().find(|p| p.id == offside_player_id) {
            player.statistics.offsides += 1;
        }
    }

    /// Identify the goalkeeper who is about to clear a shot, if any.
    /// Returns `Some(gk_id)` when the current ball owner is a GK *and*
    /// the ball is mid-flight from a real shot (`cached_shot_target` set)
    /// *and* there is a real shooter to credit on-target to. Without the
    /// shooter check, dead-ball restarts where `previous_owner` is None
    /// (goal kicks, corners, kickoffs after goals) credit phantom saves
    /// that have no paired on-target — pushing the saves/SOT ratio above
    /// 100%.
    fn gk_clearing_shot(field: &MatchField) -> Option<u32> {
        let clearer_id = field.ball.current_owner?;
        // A shot the physics has already rolled belongs to that roll — see
        // `handle_caught_ball_event`. Only an unadjudicated shot can be
        // cleared for a save here.
        if field
            .ball
            .cached_shot_target
            .as_ref()
            .is_none_or(|t| t.save_rolled)
        {
            return None;
        }
        // Real shot has a real shooter, otherwise this is residual cache
        // state surviving a dead-ball restart and we must not credit.
        let prev = field.ball.previous_owner?;
        if prev == clearer_id {
            return None;
        }
        // Iterate directly because `MatchField::get_player` takes `&mut
        // self`; we only need a read here and want to keep the borrow
        // immutable so the caller can re-borrow `field` mutably afterward.
        let clearer = field.players.iter().find(|p| p.id == clearer_id)?;
        if clearer.tactical_position.current_position.position_group()
            != PlayerFieldPositionGroup::Goalkeeper
        {
            return None;
        }
        // Verify the shooter is from the OTHER team — otherwise this is
        // a teammate clearance, not a save.
        let shooter = field.players.iter().find(|p| p.id == prev)?;
        if shooter.team_id == clearer.team_id {
            return None;
        }
        Some(clearer_id)
    }

    /// Hoof it away, head it on, punch it clear.
    ///
    /// `clearer_id` is who struck it. It is used for the reach guard in
    /// `dispatch` and to book his touch on a ball he did not own, and for
    /// nothing else: the clearance credit, the zone, the own-goal safety
    /// and the release that arms Law 12 deliberately still read
    /// `current_owner`, exactly as they always did.
    ///
    /// That looks inconsistent and is not. Most of this event's emitters
    /// do not own the ball when they strike it: a midfielder's knock-down
    /// and a forward's flick-on are headers off a ball hanging in the
    /// air, and a keeper's punch is a ball that is nobody's. Reading the
    /// id into those lines would hand every one of them a `clearances`
    /// credit they have never had — and `clearances` is a rating input
    /// (`RatingMath::sat(clearances, 6.0)`), so it would move ratings as
    /// a side effect of a reach fix. Whether a flick-on is a clearance is
    /// a real question; it is not this one.
    /// Refused from out of reach exactly as `PassTo` is. This is the
    /// handler that used to carry no player id and check nothing at all,
    /// and it is how a defender in a tackling state hooked a clearance out
    /// of a ball 6.6 m over his head.
    /// `credited`: whether a ball struck away in his own half counts as his
    /// clearance — a knock-down does not.
    #[allow(clippy::too_many_arguments)]
    fn strike_clearance(
        clearer_id: u32,
        velocity: Vector3<f32>,
        miscued: bool,
        credited: bool,
        field: &mut MatchField,
        context: &MatchContext,
        refusal: &mut Option<&'static str>,
        remaining_events: &mut Vec<Event>,
    ) {
        if !Self::strike_in_reach(
            StrikeKind::Clearance,
            clearer_id,
            false,
            field,
            context.current_tick(),
        ) {
            *refusal = Some(StrikeKind::Clearance.refusal());
            return;
        }
        if Self::offside_on_strike(clearer_id, field, context, remaining_events) {
            return;
        }
        Self::handle_clear_ball_event(clearer_id, velocity, miscued, credited, field, context);
    }

    fn handle_clear_ball_event(
        clearer_id: u32,
        velocity: Vector3<f32>,
        miscued: bool,
        credited: bool,
        field: &mut MatchField,
        context: &MatchContext,
    ) {
        // Punches / dive-parries from a shot: the GK touched a real
        // attempt-on-goal and steered it away. The catching path
        // (handle_caught_ball_event) already credits saves; this is the
        // companion that closes the long-standing gap where punched and
        // parried shots stayed at zero saves regardless of effort.
        let gk_shot_id = Self::gk_clearing_shot(field);
        let gk_save_id = gk_shot_id.filter(|_| {
            field
                .ball
                .cached_shot_target
                .is_some_and(|t| t.struck_on_frame(&context.goal_positions))
        });
        let is_gk_shot_save = gk_save_id.is_some();
        // A knock-down is a header, and so is a ball cleared off the head.
        #[cfg(feature = "match-logs")]
        let kind = if !credited || field.ball.position.z > AerialReach::VOLLEY {
            TouchKind::Head
        } else {
            TouchKind::Clearance
        };
        // A ball cleared out of the air was never his, so nothing else
        // books the contact: put behind, it is his side that concedes the
        // corner.
        if field.ball.current_owner != Some(clearer_id)
            && let Some(team_id) = field.get_player(clearer_id).map(|p| p.team_id)
        {
            #[cfg(feature = "match-logs")]
            {
                field.ball.touch_kind_hint = Some(kind);
            }
            field
                .ball
                .record_touch(clearer_id, team_id, context.current_tick(), false);
        }
        #[cfg(feature = "match-logs")]
        if field.ball.last_touch_player_id == Some(clearer_id) {
            field.ball.last_touch_kind = kind;
        }
        Self::credit_clearing_save(field, gk_shot_id, gk_save_id);

        // Clearance cap, HORIZONTAL only — the vertical axis is in metres
        // and shares no scale with it, so there is no total magnitude worth
        // capping. See `Ball::MAX_CLEARANCE_SPEED`.
        //
        // Was a 7.0 cap on the whole vector, which (a) mixed the two unit
        // systems and (b) rescaled, so a big hoof lost forward travel to
        // stay inside the budget — the same defect the pass path had.
        let horizontal_speed = (velocity.x * velocity.x + velocity.y * velocity.y).sqrt();
        let capped_velocity = if horizontal_speed > Ball::MAX_CLEARANCE_SPEED {
            let scale = Ball::MAX_CLEARANCE_SPEED / horizontal_speed;
            Vector3::new(velocity.x * scale, velocity.y * scale, velocity.z)
        } else {
            velocity
        };

        if miscued {
            Self::give_away(clearer_id, LapseFamily::Clearance, field, context);
        }

        // The man who struck it, not the ball's owner: a keeper who knocks
        // the ball off a striker's feet is not the owner, and a punch has
        // none. A strike in his own half is a clearance, guarded and
        // credited; one in the opponents' half is a knock-down or a glance.
        let field_width = context.field_size.width as f32;
        let ball_x = field.ball.position.x;
        let (clearer_team_id, clears_own_half) = field
            .get_player(clearer_id)
            .map(|p| {
                let own_half = p.side.is_some_and(|side| {
                    (ball_x - side.own_goal_x(field_width)).abs() <= field_width * 0.5
                });
                (Some(p.team_id), own_half)
            })
            .unwrap_or((None, false));
        let capped_velocity = Self::steer_clearance_upfield(
            clearer_id,
            capped_velocity,
            !miscued,
            clears_own_half,
            field,
        );

        // **Was this ball in a goalkeeper's hands a moment ago?**
        //
        // Read BEFORE the release below, which lowers the flag. A ball
        // struck out of the gloves is distribution — the punt, the
        // drop-kick, the long kick a keeper picks when nobody is on — and
        // it is not a defensive clearance however hard it is hit. The ball
        // was dead in his hands; there was nothing to clear.
        //
        // It matters beyond bookkeeping: `clearances` is a rating input
        // (`RatingMath::sat(clearances, 6.0)`), so counting ten punts a
        // match as clearances would saturate every goalkeeper's defensive
        // term every week regardless of how he played — the volume-pays
        // failure the keeper rating model exists to avoid.
        let from_the_gloves = field.ball.held_in_hands;
        if from_the_gloves {
            field.ball.keeper_contact(clearer_id, KeeperResult::Drop);
        } else if field.get_player(clearer_id).is_some_and(|p| {
            p.keeper_motion
                .and_then(|m| m.action)
                .is_some_and(|a| a.goes_down())
        }) {
            field.ball.keeper_contact(clearer_id, KeeperResult::Block);
        }

        // A clearance is a release: it ends any hold and, for a keeper,
        // arms Law 12's second-touch bar until somebody else plays it.
        let from = field.ball.position;
        field
            .ball
            .note_release(clearer_id, from, context.current_tick());
        #[cfg(feature = "match-logs")]
        {
            field.ball.strike_origin = Some(StrikeOrigin::clearance());
        }
        Self::credit_clearance(
            field,
            clearer_id,
            credited,
            is_gk_shot_save,
            from_the_gloves,
            clears_own_half,
            context,
        );
        Self::release_cleared_ball(field, capped_velocity, clearer_team_id);
    }

    /// Book a punched or parried shot as the save the catching path would
    /// have booked, and pair it with the shooter's on-target credit.
    fn credit_clearing_save(
        field: &mut MatchField,
        gk_shot_id: Option<u32>,
        gk_save_id: Option<u32>,
    ) {
        if let Some(gk_id) = gk_save_id {
            // Capture shooter BEFORE we mutate the field — the previous
            // owner is the player whose shot the GK is now clearing.
            let shooter_id = field.ball.previous_owner.filter(|&sid| sid != gk_id);
            if let Some(gk) = field.get_player_mut(gk_id) {
                gk.statistics.saves += 1;
                gk.statistics.shots_faced += 1;
            }
            let mut shooter_found = false;
            if let Some(sid) = shooter_id
                && let Some(shooter) = field.get_player_mut(sid)
            {
                shooter.memory.credit_shot_on_target();
                shooter_found = true;
            }
            #[cfg(feature = "match-logs")]
            Self::dbg_save_credit(2, shooter_id.is_some(), shooter_id.is_none(), shooter_found);
            let _ = shooter_found;
        }
        if gk_shot_id.is_some() {
            field.ball.cached_shot_target = None;
        }
    }

    /// SAFETY: Prevent clearances from going toward own goal. A clearance
    /// should always go AWAY from own goal, never toward it — unless he
    /// miscued it, which is the one that can.
    fn steer_clearance_upfield(
        clearer_id: u32,
        mut capped_velocity: Vector3<f32>,
        not_miscued: bool,
        clears_own_half: bool,
        field: &MatchField,
    ) -> Vector3<f32> {
        if not_miscued
            && clears_own_half
            && let Some(clearer) = field.get_player(clearer_id)
        {
            match clearer.side {
                Some(PlayerSide::Left) => {
                    // Own goal at x ≈ 0 — clearance must go forward (positive x)
                    if capped_velocity.x < 0.0 {
                        capped_velocity.x = capped_velocity.x.abs();
                    }
                }
                Some(PlayerSide::Right) => {
                    // Own goal at x ≈ field_width — clearance must go backward (negative x)
                    if capped_velocity.x > 0.0 {
                        capped_velocity.x = -capped_velocity.x.abs();
                    }
                }
                _ => {}
            }
        }
        capped_velocity
    }

    /// Clearance credit. A GK who just deflected a real shot away is
    /// already getting the save — crediting a clearance on top would
    /// double-stamp the action, so the shot-save branch is excluded here.
    /// Outfielders and a GK doing routine sweeper work both get clearance
    /// credit + the zone classification.
    fn credit_clearance(
        field: &mut MatchField,
        clearer_id: u32,
        credited: bool,
        is_gk_shot_save: bool,
        from_the_gloves: bool,
        clears_own_half: bool,
        context: &MatchContext,
    ) {
        if !credited || is_gk_shot_save || from_the_gloves || !clears_own_half {
            return;
        }
        let ball_pos = field.ball.position;
        if let Some(clearer) = field.get_player_mut(clearer_id) {
            clearer.statistics.add_clearance();
            let zone = Self::zone_for_player(clearer, ball_pos, context);
            if let Some(zone) = zone {
                clearer.statistics.note_clearance_zone(zone);
            }
            // Sweeper credit: a keeper who clears the ball from
            // OUTSIDE his own box has come out to sweep, which is
            // command of the area. A clearance from inside the box
            // is not — that is a keeper using his feet, and it was
            // the dominant producer of `gk_command_actions`
            // (~12/match against a real-football 1-3). It mattered
            // well beyond its own small credit: `>= 3` promotes the
            // keeper to the `GkBusy` evidence tier and `>= 2` to the
            // top clean-sheet tier, so every keeper cleared both
            // bars every week no matter how he played.
            if zone.is_some_and(|z| !z.is_own_box())
                && clearer.tactical_position.current_position.position_group()
                    == PlayerFieldPositionGroup::Goalkeeper
            {
                clearer.statistics.note_gk_command_action();
            }
        }
    }

    /// Put the cleared ball into play: loose, owned by nobody, and
    /// protected for the whole of its flight.
    fn release_cleared_ball(
        field: &mut MatchField,
        capped_velocity: Vector3<f32>,
        clearer_team_id: Option<u32>,
    ) {
        // Apply the clearing velocity to the ball
        field.ball.velocity = capped_velocity;

        // Clear ownership - ball is now loose
        field.ball.previous_owner = field.ball.current_owner;
        field.ball.current_owner = None;
        field.ball.pass_target_player_id = None;
        // A defender or keeper hoofing it away ends the attacking phase,
        // so the chain goes. But `ClearBall` is also how an attacking
        // midfielder's knock-down / flick-on is modelled (see
        // `midfielders::states::heading`), and that keeps the move — and
        // the cross that started it — alive.
        if let Some(team_id) = clearer_team_id {
            field.ball.note_possession(team_id);
        } else {
            field.ball.clear_pass_history();
        }

        // **The flight protection has to cover the flight.**
        //
        // This was a flat `40` — 0.4 s — for a clearance that hangs for
        // the better part of three seconds. `can_intercept_ball` and the
        // tackling states ask `!is_in_flight()` and nothing else, so for
        // the remaining 2.5 s of the arc they were cleared to go for a
        // ball 6 m over their heads. Sized off the arc now, exactly as
        // the pass path is; see [`FlightProtection::for_launch`] for why
        // a clearance's window is the flight and a pass's is the flight
        // plus the roll.
        field.ball.flags.in_flight_state =
            FlightProtection::for_launch(capped_velocity, field.ball.position.z);
    }

    /// Award a free-kick or penalty restart to the victim's team after a
    /// foul. Penalty if the foul occurred inside the fouler's penalty
    /// area, otherwise a direct free kick at the ball's current position.
    /// Picks the taker dynamically by skill score (penalty: penalty_taking
    /// composite; FK: free_kicks composite). Idempotent on missing data:
    /// returns silently if fouler/victim team can't be resolved.
    pub(crate) fn award_restart_for_foul(
        fouler_id: u32,
        _severity: FoulSeverity,
        foul_pos: Vector3<f32>,
        field: &mut MatchField,
        context: &mut MatchContext,
    ) {
        // ⚠ **The ball is already dead, waiting for a different restart.**
        //
        // Play is stopped: a throw-in, a corner or a goal kick has been
        // awarded and its taker is walking to it. A foul off the ball
        // during that is a real thing and the CARD for it is real — that
        // is settled by `handle_commit_foul_event` before this is called,
        // and is untouched. What cannot happen is the restart changing:
        // the ball is not in play, so there is nothing to stop and nothing
        // to move.
        //
        // Measured on the whole-tick relocation census, this was
        // **2.1 relocations a match at a mean of 3.4 m, of which 193 of
        // 212 were on a ball that was already dead** — the last row of the
        // `dispatch` census with any weight in it. Same defect as the one
        // [`DeadBall`](crate::r#match::engine::ball::ball::DeadBall)
        // removed from the ball-touching events, reached through a door it
        // does not guard: a foul is not a touch.
        if field.ball.awaiting_restart.is_some() {
            return;
        }
        // Resolve fouler + side; the victim is everyone on the OTHER side.
        let Some(fouler_side) = field
            .players
            .iter()
            .find(|p| p.id == fouler_id)
            .and_then(|p| p.side)
        else {
            return;
        };
        let victim_side = match fouler_side {
            PlayerSide::Left => PlayerSide::Right,
            PlayerSide::Right => PlayerSide::Left,
        };

        // Penalty if the foul (ball location) is inside the fouler's
        // penalty area — i.e. the box defending the fouler's goal.
        let pa = match fouler_side {
            PlayerSide::Left => context.penalty_area(true),
            PlayerSide::Right => context.penalty_area(false),
        };
        let in_penalty_area = pa.contains(&foul_pos);
        #[cfg(feature = "match-logs")]
        {
            #[cfg(feature = "match-logs")]
            use crate::r#match::player::strategies::players::ops::forward_shot_decision::mid_run_diag;
            use std::sync::atomic::Ordering;
            if in_penalty_area {
                mid_run_diag::PENALTY_AWARDED.fetch_add(1, Ordering::Relaxed);
            } else {
                mid_run_diag::DIRECT_FK_AWARDED.fetch_add(1, Ordering::Relaxed);
            }
        }
        Self::stamp_foul_zone(
            fouler_id,
            fouler_side,
            foul_pos,
            in_penalty_area,
            field,
            context,
        );

        let Some((restart_pos, taker_id)) = Self::choose_foul_restart(
            fouler_side,
            victim_side,
            in_penalty_area,
            foul_pos,
            field,
            context,
        ) else {
            return;
        };
        // Measure the taker's penalty composite ONCE per awarded penalty.
        // Noting it where the profile is built instead would weight the
        // mean by how many ticks he stands over the ball, and the value
        // exists to centre `PENALTY_EXECUTION_REFERENCE` on the
        // population of penalties — one sample per penalty.
        #[cfg(feature = "match-logs")]
        if in_penalty_area && let Some(taker) = field.players.iter().find(|p| p.id == taker_id) {
            let minute = sc::minute_from_ms(context.total_match_time);
            SetPieceDiag::note_penalty(sc::penalty_execution(taker, minute));
        }

        let origin = if in_penalty_area {
            PassOriginRestart::Penalty
        } else {
            PassOriginRestart::DirectFreeKick
        };
        let walked = Self::place_foul_ball(
            field,
            context,
            taker_id,
            restart_pos,
            in_penalty_area,
            origin,
        );
        field.ball.pending_restart_stations = RestartShape::plan(
            origin,
            &field.players,
            taker_id,
            restart_pos,
            field.size.width as f32,
            field.size.height as f32,
        );
        if !walked {
            // `OF_FOUL_WALK=off`: he is handed the ball and placed on it.
            field.ball.pending_set_piece_teleport = Some((taker_id, restart_pos));
            return;
        }
        Self::stage_foul_restart(field, context, taker_id, restart_pos, origin);
    }

    /// Tag the fouler's stats with the zone-aware bumps the rating helper
    /// consumes. Penalty-conceded fouls and DEF/GK fouls in the team's own
    /// third both carry extra rating penalties on top of the per-foul base.
    fn stamp_foul_zone(
        fouler_id: u32,
        fouler_side: PlayerSide,
        foul_pos: Vector3<f32>,
        in_penalty_area: bool,
        field: &mut MatchField,
        context: &MatchContext,
    ) {
        let field_w = context.field_size.width as f32;
        let foul_progress = fouler_side.attacking_progress_x(foul_pos.x, field_w);
        let in_own_third = foul_progress < 1.0 / 3.0;
        if let Some(fouler) = field.get_player_mut(fouler_id) {
            if in_penalty_area {
                fouler.statistics.note_penalty_foul_conceded();
            }
            if in_own_third {
                let pos_group = fouler.tactical_position.current_position.position_group();
                if matches!(
                    pos_group,
                    PlayerFieldPositionGroup::Defender | PlayerFieldPositionGroup::Goalkeeper
                ) {
                    fouler.statistics.note_own_third_def_foul();
                }
            }
        }
    }

    /// Restart position: penalty spot vs foul spot. Penalty spot is 88u
    /// from the defending goal line on the centre y axis. Picks a taker
    /// from the victim's on-field players — penalty uses the penalty-taking
    /// composite, a free kick the free-kick composite.
    fn choose_foul_restart(
        fouler_side: PlayerSide,
        victim_side: PlayerSide,
        in_penalty_area: bool,
        foul_pos: Vector3<f32>,
        field: &MatchField,
        context: &MatchContext,
    ) -> Option<(Vector3<f32>, u32)> {
        let field_w = context.field_size.width as f32;
        let field_h = context.field_size.height as f32;
        let restart_pos = if in_penalty_area {
            let px = match fouler_side {
                PlayerSide::Left => 88.0_f32.min(field_w * 0.5),
                PlayerSide::Right => (field_w - 88.0_f32).max(field_w * 0.5),
            };
            Vector3::new(px, field_h * 0.5, 0.0)
        } else {
            // Tiny inset so the ball isn't sitting on a boundary.
            let x = foul_pos.x.clamp(2.0, field_w - 2.0);
            let y = foul_pos.y.clamp(2.0, field_h - 2.0);
            Vector3::new(x, y, 0.0)
        };

        let taker_id = if in_penalty_area {
            Self::pick_penalty_taker(field, victim_side)
        } else {
            Self::pick_free_kick_taker(field, victim_side, restart_pos)
        }?;
        Some((restart_pos, taker_id))
    }

    /// Put the ball on the restart spot and hand the taker his touch.
    /// Returns whether the taker walks to it (the live path) rather than
    /// being placed on it (`OF_FOUL_WALK=off`).
    fn place_foul_ball(
        field: &mut MatchField,
        context: &MatchContext,
        taker_id: u32,
        restart_pos: Vector3<f32>,
        in_penalty_area: bool,
        origin: PassOriginRestart,
    ) -> bool {
        let ball = &mut field.ball;
        // ⚠ **x and y only.** `restart_pos.z` is 0, and a foul is
        // whistled on a ball that is very often in the air — so writing
        // the whole vector dropped the ball to the grass in one 10 ms
        // tick. Measured on the whole-tick relocation census: `CommitFoul`
        // was 3.3 relocations a match at a mean of 2.9 m, and the mean is
        // 2.9 m *because* it is the drop — 23u is exactly a ball at head
        // height being put on the floor.
        //
        // The height needs nothing written: the taker owns the ball from
        // here, and the carry walks it down at 10 cm a
        // tick. Same rule, same reason, as `Ball::award_goal_kick`, whose
        // doc-comment records the identical mistake on the identical axis.
        ball.position.x = restart_pos.x;
        ball.position.y = restart_pos.y;
        ball.velocity = Vector3::zeros();
        ball.previous_owner = ball.current_owner;
        // ⚠ **NOBODY OWNS IT AND THE TAKER WALKS.**
        //
        // This used to hand the taker the ball on the spot and stage a
        // `pending_set_piece_teleport` to put him on it next tick — the
        // last restart in the engine still doing that. Every other one was
        // converted: the throw-in, the goal kick, the corner and the
        // OFFSIDE free kick all award an `AwaitedRestart` and send the
        // taker with `TakeMe`, and he runs there under ordinary AI.
        //
        // The offside free kick is the exact template — same restart, same
        // `take_from: None` (a foul is committed on the pitch, so the ball
        // is dead where it lies and taken from where it lies), same
        // `settled: true`. See `Ball::award_offside`.
        //
        // Measured on the player-relocation census: `set_piece:taker` was
        // **27.7 firings a match at a mean of 6.1 m**, and fouls are ~11.4
        // of them.
        let walked = FoulWalk::armed();
        ball.current_owner = if walked { None } else { Some(taker_id) };
        ball.ownership_duration = 0;
        ball.claim_cooldown = if walked {
            0
        } else if in_penalty_area {
            200
        } else {
            90
        };
        ball.flags.in_flight_state = if walked {
            0
        } else if in_penalty_area {
            200
        } else {
            60
        };
        ball.contested_claim_count = 0;
        ball.pass_target_player_id = None;
        ball.recent_passers.clear();
        ball.cached_shot_target = None;
        ball.offside_snapshot = None;
        // Play has stopped: whatever giveaway set this attack going is
        // over, and a goal from the set piece is not its error.
        ball.close_giveaway();
        ball.pass_origin_restart = origin;
        let team_id = field
            .players
            .iter()
            .find(|p| p.id == taker_id)
            .map(|p| p.team_id)
            .unwrap_or(0);
        field
            .ball
            .record_touch(taker_id, team_id, context.current_tick(), true);
        walked
    }

    /// Send the taker to the ball under ordinary AI: the awaited restart
    /// carries the spot, the origin and the patience sized off the walk.
    fn stage_foul_restart(
        field: &mut MatchField,
        context: &MatchContext,
        taker_id: u32,
        restart_pos: Vector3<f32>,
        origin: PassOriginRestart,
    ) {
        field.ball.awaiting_restart = Some(AwaitedRestart {
            take_from: None,
            settled: true,
            carrying: false,
            taker_id,
            spot: restart_pos,
            origin,
            awarded_tick: context.current_tick(),
            // A penalty taker is chosen for his penalties, not for where
            // he happens to be standing, so he can be the length of the
            // pitch away — the same argument `patience_ticks` makes for
            // the goalkeeper at a goal kick. Sized off the walk.
            patience_ticks: field
                .players
                .iter()
                .find(|p| p.id == taker_id)
                .map(|p| AwaitedRestart::patience_for((p.position - restart_pos).magnitude()))
                .unwrap_or(AwaitedRestart::PATIENCE_TICKS),
            settled_tick: None,
            hold: None,
            quiet: RestartQuiet::default(),
        });
        // No explicit `TakeMe` here, and none is needed: this handler has
        // no `EventCollection`, and `tick_awaited_restart`'s own nudge
        // fires on `waited % NUDGE_TICKS == 0` — which is true on the
        // restart's very first tick. He is sent before he could have
        // moved anyway.
    }

    fn pick_penalty_taker(field: &MatchField, victim_side: PlayerSide) -> Option<u32> {
        use crate::r#match::engine::set_pieces::{SetPieces, TakerScore};
        field
            .players
            .iter()
            .filter(|p| {
                p.side == Some(victim_side)
                    && !p.off_pitch
                    && p.tactical_position.current_position.position_group()
                        != PlayerFieldPositionGroup::Goalkeeper
            })
            .map(|p| TakerScore {
                player_id: p.id,
                score: SetPieces::score_penalty_taker(
                    p.skills.technical.penalty_taking,
                    p.skills.technical.finishing,
                    p.skills.mental.composure,
                    p.attributes.pressure,
                    p.skills.technical.technique,
                    0.0,
                ),
            })
            .max_by(|a, b| {
                a.score
                    .partial_cmp(&b.score)
                    .unwrap_or(cmp::Ordering::Equal)
            })
            .map(|t| t.player_id)
    }

    fn pick_free_kick_taker(
        field: &MatchField,
        victim_side: PlayerSide,
        restart_pos: Vector3<f32>,
    ) -> Option<u32> {
        use crate::r#match::engine::set_pieces::{SetPieces, TakerScore};
        field
            .players
            .iter()
            .filter(|p| {
                p.side == Some(victim_side)
                    && !p.off_pitch
                    && p.tactical_position.current_position.position_group()
                        != PlayerFieldPositionGroup::Goalkeeper
            })
            .map(|p| {
                let dx = p.position.x - restart_pos.x;
                let dy = p.position.y - restart_pos.y;
                let dist = (dx * dx + dy * dy).sqrt();
                // Distance penalty: a player 200u away isn't realistically
                // walking over to take a quick free kick.
                let dist_penalty = (dist / 200.0).clamp(0.0, 1.0) * 0.20;
                let base = SetPieces::score_free_kick_taker(
                    p.skills.technical.free_kicks,
                    p.skills.technical.technique,
                    p.skills.technical.long_shots,
                    p.skills.technical.crossing,
                    p.skills.mental.vision,
                    p.skills.mental.composure,
                    p.attributes.pressure,
                );
                TakerScore {
                    player_id: p.id,
                    score: base - dist_penalty,
                }
            })
            .max_by(|a, b| {
                a.score
                    .partial_cmp(&b.score)
                    .unwrap_or(cmp::Ordering::Equal)
            })
            .map(|t| t.player_id)
    }
}

#[cfg(test)]
mod pass_ballistics_tests {
    use super::{PassSkills, PlayerEventDispatcher, TrajectoryType};
    use crate::r#match::engine::ball::ball::Ball;
    use crate::r#match::engine::environment::EnvModifiers;
    use crate::r#match::engine::flow::rng::MatchRng;
    use nalgebra::Vector3;

    /// A competent but unremarkable passer, so the execution jitter is
    /// small and the assertions read the model rather than the dice.
    fn skills() -> PassSkills {
        PassSkills {
            passing: 0.8,
            technique: 0.8,
            vision: 0.8,
            composure: 0.8,
            concentration: 0.8,
            flair: 0.8,
            long_shots: 0.8,
            crossing: 0.8,
            availability_factor: 1.0,
        }
    }

    /// `calculate_horizontal_velocity`'s output for the same vector — the
    /// rolling delivery the solver is handed.
    fn rolling(vector: &Vector3<f32>) -> Vector3<f32> {
        PlayerEventDispatcher::calculate_horizontal_velocity(vector, 1.0, &EnvModifiers::default())
    }

    fn solve(distance: f32, trajectory: TrajectoryType, seed: u64) -> Vector3<f32> {
        let vector = Vector3::new(distance, 0.0, 0.0);
        PlayerEventDispatcher::calculate_pass_velocity(
            &vector,
            &rolling(&vector),
            trajectory,
            &skills(),
            &MatchRng::from_seed(seed),
        )
    }

    /// Horizontal distance in game units covered before the ball first
    /// touches down.
    fn air_range(v: &Vector3<f32>) -> f32 {
        let vh = (v.x * v.x + v.y * v.y).sqrt();
        vh * Ball::hang_ticks(v.z)
    }

    /// Peak height in metres.
    fn apex(v: &Vector3<f32>) -> f32 {
        Ball::apex_for_launch(v.z)
    }

    #[test]
    fn a_skillful_passer_can_clip_over_a_marker_when_the_arc_clears_him() {
        let lift = PlayerEventDispatcher::lift_over_marker;
        let mut passer = skills();
        let middle = lift(160.0, 80.0, &passer);
        assert!(middle > 0.0 && middle < 1.0);
        assert_eq!(lift(160.0, f32::MAX, &passer), 0.0);
        assert_eq!(lift(160.0, 4.0, &passer), 0.0);
        assert_eq!(lift(160.0, 156.0, &passer), 0.0);
        passer.vision *= 0.5;
        assert!(lift(160.0, 80.0, &passer) < middle);
    }

    #[test]
    fn a_delivery_travels_further_than_it_climbs() {
        // The user-visible form of the contract, and the exact thing that
        // was reported: "the ball bounces twice as high as the player and
        // falls to the ground". A ball that peaks higher than it advances
        // is a shell, not a pass — whatever its nominal style.
        //
        // Both sides in METRES: the horizontal axis is in game units, the
        // vertical one is not (see `GRAVITY_PER_TICK`), and comparing them
        // raw is exactly the class of mistake this whole area was full of.
        for &trajectory in &[
            TrajectoryType::Ground,
            TrajectoryType::LowDriven,
            TrajectoryType::MediumArc,
            TrajectoryType::HighArc,
            TrajectoryType::Chip,
        ] {
            for distance in [20.0, 60.0, 120.0, 240.0, 400.0, 700.0] {
                for seed in 0..8 {
                    let v = solve(distance, trajectory, seed);
                    let climbed = apex(&v);
                    let travelled = air_range(&v) * 0.125;
                    assert!(
                        travelled > climbed,
                        "{trajectory:?} over {distance}u climbed {climbed:.2} m \
                         but only travelled {travelled:.2} m"
                    );
                }
            }
        }
    }

    #[test]
    fn lofted_passes_hang_for_a_realistic_time() {
        // The point of fixing the gravity constant. A 30 m cross hangs
        // around 2 s in real football; with gravity 160× too strong in
        // metres it hung for 0.5 s, and the only way to cover ground in
        // that window was to strike the ball at 85 m/s.
        let v = solve(240.0, TrajectoryType::HighArc, 2);
        let seconds = Ball::hang_ticks(v.z) / 100.0;
        assert!(
            (1.5..3.5).contains(&seconds),
            "30 m cross hung for {seconds:.2} s"
        );

        // …and it is struck at a speed a human leg can produce. 1u = 0.125 m
        // over a 10 ms tick, so 1 u/tick = 12.5 m/s.
        let speed = (v.x * v.x + v.y * v.y).sqrt() * 12.5;
        assert!(speed < 30.0, "30 m cross struck at {speed:.0} m/s");
    }

    #[test]
    fn a_lofted_pass_lands_on_its_target() {
        // Inside the range the gravity constant permits, an arced ball is
        // solved ballistically and must arrive — not drop a fifth of the
        // way and roll. Tolerance covers the execution jitter, which is
        // applied to the speed (range goes as v², so ±14% of speed is
        // roughly ±30% of range).
        for distance in [80.0, 160.0, 200.0] {
            let v = solve(distance, TrajectoryType::MediumArc, 3);
            let landed = air_range(&v);
            assert!(
                landed > distance * 0.60 && landed < distance * 1.45,
                "medium arc over {distance}u first bounced at {landed:.0}u"
            );
        }
    }

    #[test]
    fn a_long_ball_actually_gets_airborne() {
        // A raking diagonal is supposed to FLY — well above a defender's
        // head, and land near its man. Flattening these was the failure
        // mode the second time round: the arcs were geometrically correct
        // but unaffordable, so every one of them fell through to the
        // driven fallback.
        for &distance in &[240.0_f32, 400.0, 560.0] {
            for seed in 0..8 {
                let v = solve(distance, TrajectoryType::HighArc, seed);
                assert!(
                    apex(&v) > 4.0,
                    "{:.0} m ball peaked at {:.1} m — barely off the deck",
                    distance * 0.125,
                    apex(&v)
                );
                let landed = air_range(&v);
                assert!(
                    landed > distance * 0.60,
                    "long ball first bounced at {landed:.0}u of {distance}u"
                );
            }
        }
    }

    #[test]
    fn a_loft_that_cannot_arrive_is_driven_not_shelled() {
        // A medium arc peaks at 5 m at most, which buys ~2 s of hang; the
        // length of the pitch inside that window would need a 52 m/s pass.
        // The solver must fall back to a driven ball that keeps its full
        // rolling pace, NOT launch the steepest thing it can afford.
        let distance = 840.0;
        let v = solve(distance, TrajectoryType::MediumArc, 5);
        let vh = (v.x * v.x + v.y * v.y).sqrt();
        let reference = rolling(&Vector3::new(distance, 0.0, 0.0)).norm();

        assert!(
            (vh - reference).abs() < 1e-3,
            "driven fallback must keep the rolling delivery speed: {vh:.3} vs {reference:.3}"
        );
        // A driven long ball skips off the deck; it does not arc.
        assert!(
            apex(&v) < 1.5,
            "fallback peaked at {:.2} m — that is an arc, not a drive",
            apex(&v)
        );
    }

    #[test]
    fn every_launch_respects_the_horizontal_cap() {
        // Honoured by construction so the ball's global `MAX_VELOCITY`
        // clamp — which DOES rescale, and would re-introduce the original
        // bug — can never fire on a pass.
        for &trajectory in &[
            TrajectoryType::Ground,
            TrajectoryType::LowDriven,
            TrajectoryType::MediumArc,
            TrajectoryType::HighArc,
            TrajectoryType::Chip,
        ] {
            for distance in [5.0, 40.0, 120.0, 300.0, 840.0] {
                for seed in 0..8 {
                    let v = solve(distance, trajectory, seed);
                    let vh = (v.x * v.x + v.y * v.y).sqrt();
                    assert!(
                        vh <= PlayerEventDispatcher::MAX_PASS_VELOCITY + 1e-3,
                        "{trajectory:?} over {distance}u struck at {vh:.2} u/tick"
                    );
                    // Nothing goes into orbit either.
                    assert!(
                        apex(&v) < 15.0,
                        "{trajectory:?} peaked at {:.1} m",
                        apex(&v)
                    );
                }
            }
        }
    }

    #[test]
    fn a_zero_length_pass_does_not_produce_nan() {
        // Degenerate input: target on top of the passer. `normalize()` on a
        // zero vector would poison the ball's position through the whole
        // recording.
        let vector = Vector3::new(0.0, 0.0, 0.0);
        let v = PlayerEventDispatcher::calculate_pass_velocity(
            &vector,
            &Vector3::new(0.0, 0.0, 0.0),
            TrajectoryType::HighArc,
            &skills(),
            &MatchRng::from_seed(1),
        );
        assert!(v.x.is_finite() && v.y.is_finite() && v.z.is_finite());
    }
}

#[cfg(test)]
mod xg_distribution_tests {
    use super::PlayerEventDispatcher;

    fn credit_for(out: &[(u32, f32, Option<f32>)], pid: u32) -> Option<(f32, Option<f32>)> {
        out.iter()
            .find(|(id, _, _)| *id == pid)
            .map(|(_, c, b)| (*c, *b))
    }

    #[test]
    fn assister_excluded_from_buildup() {
        // Chain: passer P1 → P2 (assister, last completed pass) → shooter S.
        // Recent passers contains [P1, P2] (S is shooter, not in passers).
        // Buildup must credit only P1 — P2 is the direct assister.
        let recent = vec![1, 2];
        let credits = PlayerEventDispatcher::distribute_xg_credit(
            recent,
            99,      // shooter
            Some(2), // assister
            0.40,
        );
        let p1 = credit_for(&credits, 1).expect("P1 must be credited");
        let p2 = credit_for(&credits, 2).expect("P2 must be credited (chain)");
        assert!(p1.1.is_some(), "P1 buildup should be set");
        assert!(p2.1.is_none(), "assister P2 must be excluded from buildup");
    }

    #[test]
    fn shooter_excluded_from_buildup() {
        // Shooter appearing in recent_passers (e.g. they kicked it earlier
        // in the chain) gets chain credit but not buildup.
        let recent = vec![1, 2, 99];
        let credits = PlayerEventDispatcher::distribute_xg_credit(recent, 99, Some(2), 0.50);
        let s = credit_for(&credits, 99).expect("shooter chain credit");
        assert!(s.1.is_none(), "shooter must not get buildup credit");
    }

    #[test]
    fn third_player_in_chain_still_receives_buildup() {
        // Passer P1 (deeper in chain), P2 assister, S shooter — P1 still
        // earns buildup even though P2/S are excluded.
        let recent = vec![1, 2];
        let credits = PlayerEventDispatcher::distribute_xg_credit(recent, 99, Some(2), 0.40);
        let p1 = credit_for(&credits, 1).expect("P1 in chain");
        assert!(p1.1.is_some(), "third-player buildup must be present");
        // Pool is xg * 0.20 = 0.08, split across 1 eligible player.
        let buildup = p1.1.unwrap();
        assert!(
            (buildup - 0.40 * 0.20).abs() < 1e-4,
            "P1 should receive the entire buildup pool — got {}",
            buildup
        );
    }

    #[test]
    fn duplicate_recent_passers_credited_once() {
        // Same passer appears 3 times in the ring; chain credit and
        // buildup credit must each fire ONCE for that player.
        let recent = vec![1, 1, 1];
        let credits = PlayerEventDispatcher::distribute_xg_credit(recent, 99, None, 0.40);
        assert_eq!(credits.len(), 1, "dedupe — one entry per unique id");
        let (pid, chain, buildup) = credits[0];
        assert_eq!(pid, 1);
        // Chain pool 0.40 * 0.30 = 0.12, divided by 1 unique = 0.12.
        assert!((chain - 0.12).abs() < 1e-4);
        // Buildup pool 0.40 * 0.20 = 0.08, divided by 1 unique = 0.08.
        assert!((buildup.unwrap() - 0.08).abs() < 1e-4);
    }

    #[test]
    fn buildup_does_not_scale_linearly_with_duplicate_ring_entries() {
        // Same chain ([1, 1, 2, 2, 1]) once and a deduped equivalent
        // ([1, 2]) must produce the same TOTAL credit per player —
        // duplicates can't inflate buildup.
        let dup_credits =
            PlayerEventDispatcher::distribute_xg_credit(vec![1u32, 1, 2, 2, 1], 99, None, 0.40);
        let unique_credits =
            PlayerEventDispatcher::distribute_xg_credit(vec![1u32, 2], 99, None, 0.40);
        // Both must be length 2 and credit the same per-player amounts.
        assert_eq!(dup_credits.len(), 2);
        assert_eq!(unique_credits.len(), 2);
        for &(pid, chain_a, build_a) in dup_credits.iter() {
            let (chain_b, build_b) = credit_for(&unique_credits, pid).expect("paired credit");
            assert!(
                (chain_a - chain_b).abs() < 1e-4,
                "chain credit for {} differs: dup {} vs unique {}",
                pid,
                chain_a,
                chain_b
            );
            match (build_a, build_b) {
                (Some(a), Some(b)) => assert!((a - b).abs() < 1e-4),
                (None, None) => {}
                _ => panic!("buildup presence differs for {}", pid),
            }
        }
    }

    #[test]
    fn pool_total_bounded_by_xg_fractions() {
        // Aggregate buildup credit summed across all eligible players
        // must equal the pool — 0.40 * 0.20 = 0.08 — regardless of
        // how many participants there are.
        let recent = vec![1, 2, 3, 4]; // 4 unique participants
        let credits = PlayerEventDispatcher::distribute_xg_credit(recent, 99, None, 0.40);
        let total_buildup: f32 = credits.iter().map(|(_, _, b)| b.unwrap_or(0.0)).sum();
        assert!(
            (total_buildup - 0.08).abs() < 1e-4,
            "total buildup pool should be 0.08, got {}",
            total_buildup
        );
        let total_chain: f32 = credits.iter().map(|(_, c, _)| *c).sum();
        assert!(
            (total_chain - 0.12).abs() < 1e-4,
            "total chain pool should be 0.12, got {}",
            total_chain
        );
    }
}

#[cfg(test)]
mod shot_aim_tests {
    use super::{GOAL_MOUTH_HALF_WIDTH, PlayerEventDispatcher};
    use crate::r#match::{GoalPosition, PlayerSide};
    use nalgebra::Vector3;

    /// 840u × 545u, the pitch the shot model is calibrated against.
    fn goals() -> GoalPosition {
        GoalPosition {
            left: Vector3::new(0.0, 272.5, 0.0),
            right: Vector3::new(840.0, 272.5, 0.0),
        }
    }

    #[test]
    fn frame_is_the_goal_centre_wherever_inside_the_mouth_the_player_aims() {
        // The regression: the posts must NOT travel with the aim. Any
        // intent inside the goal mouth resolves to the same frame, so
        // the strike model's own placement roll is the only offset the
        // ball ever receives. Before, an aim 20u off centre moved both
        // posts 20u with it and the placement roll then added a second
        // ~25u on top — a strike 2 m outside the near post that the
        // on-target check happily called on target.
        let g = goals();
        let centre = g.right;
        for offset in [-28.0, -20.0, -5.0, 0.0, 5.0, 20.0, 28.0] {
            let intent = Vector3::new(centre.x, centre.y + offset, 0.0);
            let frame =
                PlayerEventDispatcher::resolve_goal_frame(intent, Some(PlayerSide::Left), &g);
            assert_eq!(frame, centre, "aim offset {offset} must not move the frame");
        }
    }

    #[test]
    fn each_side_is_framed_by_the_goal_it_attacks() {
        let g = goals();
        assert_eq!(
            PlayerEventDispatcher::resolve_goal_frame(g.right, Some(PlayerSide::Left), &g),
            g.right
        );
        assert_eq!(
            PlayerEventDispatcher::resolve_goal_frame(g.left, Some(PlayerSide::Right), &g),
            g.left
        );
    }

    #[test]
    fn a_clearance_keeps_its_own_target() {
        // Defensive clearances are dispatched as Shoot events too. They
        // aim at open space, so they must not be re-pointed at a goal.
        let g = goals();
        let upfield = Vector3::new(400.0, 120.0, 0.0);
        assert_eq!(
            PlayerEventDispatcher::resolve_goal_frame(upfield, Some(PlayerSide::Left), &g),
            upfield
        );
    }

    #[test]
    fn intended_placement_stays_inside_the_posts_at_point_blank() {
        // A finisher's aim plus his own spread has to land between the
        // posts, or the chance was decided by the dice rather than by
        // him. Point-blank spread is ~3u (0.4 m) after the angular
        // distance term; even an elite placer must leave room for it.
        for placement_skill in [0.1_f32, 0.35, 0.6, 0.9, 1.0] {
            for max_y_error in [3.0_f32, 5.2, 8.0] {
                let reach =
                    PlayerEventDispatcher::intended_corner_reach(placement_skill, max_y_error);
                assert!(
                    reach + max_y_error * 0.75 <= GOAL_MOUTH_HALF_WIDTH + 1e-3,
                    "aim {reach} + spread {max_y_error} escapes the frame \
                     (placement {placement_skill})"
                );
                assert!(reach > 0.0, "a shooter always aims somewhere");
            }
        }
    }

    #[test]
    fn better_placers_still_aim_closer_to_the_post() {
        // The bound must not flatten the skill axis it sits on top of.
        let spread = 3.0;
        let poor = PlayerEventDispatcher::intended_corner_reach(0.15, spread);
        let elite = PlayerEventDispatcher::intended_corner_reach(0.90, spread);
        assert!(
            elite > poor,
            "elite placement {elite} must out-reach poor {poor}"
        );
    }

    #[test]
    fn a_wild_spread_still_leaves_a_target_to_aim_at() {
        // A 60u spread (the model's ceiling, a scrambled long shot)
        // exceeds the goal entirely; the shooter still aims at the
        // frame rather than at a degenerate zero-width point.
        let reach = PlayerEventDispatcher::intended_corner_reach(0.5, 60.0);
        assert!(reach >= GOAL_MOUTH_HALF_WIDTH * 0.20 - 1e-3);
    }
}

#[cfg(test)]
mod first_touch_loss_tests {
    use super::PlayerEventDispatcher;

    /// Skill-loss curve must be strictly decreasing in composite skill.
    /// A 5/20 receiver must register a clearly higher loss probability
    /// than a 15/20 receiver, holding pressure constant.
    #[test]
    fn weak_receiver_has_higher_loss_probability_than_strong() {
        for opp in 0..=3 {
            let weak = PlayerEventDispatcher::first_touch_loss_probability(0.25, opp);
            let avg = PlayerEventDispatcher::first_touch_loss_probability(0.50, opp);
            let elite = PlayerEventDispatcher::first_touch_loss_probability(0.85, opp);
            assert!(
                weak > avg && avg > elite,
                "monotonic in skill (opp={}): weak={} avg={} elite={}",
                opp,
                weak,
                avg,
                elite
            );
        }
    }

    /// Pressure must amplify the probability — same receiver under
    /// two close opponents should fluff more than the same receiver
    /// unmarked.
    #[test]
    fn pressure_amplifies_loss_probability() {
        let no_pressure = PlayerEventDispatcher::first_touch_loss_probability(0.40, 0);
        let two_close = PlayerEventDispatcher::first_touch_loss_probability(0.40, 2);
        assert!(
            two_close > no_pressure * 1.5,
            "pressure must amplify: 0 opp = {} vs 2 opp = {}",
            no_pressure,
            two_close
        );
    }

    /// Elite receivers (≥ 0.85 composite) should land near-immune to
    /// pressure-induced fluffs — well under 2% even under heavy press.
    #[test]
    fn elite_receiver_virtually_immune_to_pressure() {
        let elite_heavy_press = PlayerEventDispatcher::first_touch_loss_probability(0.90, 4);
        assert!(
            elite_heavy_press < 0.02,
            "elite receiver under heavy press shouldn't trip the producer: got {}",
            elite_heavy_press
        );
    }

    /// Cap holds — even 0-skill under maximum pressure can't exceed
    /// the ceiling. See `MAX_LOSS`; raised 0.30 → 0.55 when the lane
    /// coefficients went to 5×, because at that scale the old value was
    /// binding across the whole weak-and-pressured region rather than
    /// catching an outlier.
    #[test]
    fn loss_probability_capped() {
        let worst = PlayerEventDispatcher::first_touch_loss_probability(0.0, 10);
        assert!(worst <= 0.55 + 1e-6, "cap violated: got {}", worst);
    }

    /// The ceiling must stay a RAIL, not the model: an ordinary receiver
    /// under ordinary pressure has to sit clear of it, or the skill and
    /// pressure axes flatten into it and the two gradient tests above
    /// start passing only by accident.
    #[test]
    fn ordinary_reception_is_nowhere_near_the_cap() {
        let ordinary = PlayerEventDispatcher::first_touch_loss_probability(0.62, 2);
        assert!(
            ordinary < 0.30,
            "an average receiver under two-man pressure should be well under the rail, got {ordinary}"
        );
    }

    /// Clamping protects against out-of-range composite inputs.
    #[test]
    fn out_of_range_composite_clamped() {
        let neg = PlayerEventDispatcher::first_touch_loss_probability(-1.0, 2);
        let over = PlayerEventDispatcher::first_touch_loss_probability(2.0, 2);
        // negative skill clamps to 0 → max probability under that pressure
        let zero = PlayerEventDispatcher::first_touch_loss_probability(0.0, 2);
        // skill > 1 clamps to 1.0 → zero probability
        assert!(
            (neg - zero).abs() < 1e-6,
            "negative composite must clamp to 0: got {}",
            neg
        );
        assert!(
            over < 1e-6,
            "composite > 1 must clamp to 1 (zero prob): got {}",
            over
        );
    }
}
