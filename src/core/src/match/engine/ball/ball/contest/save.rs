//! **The save** — the goalkeeper's physics-layer shot-stopping contest,
//! and the model that prices it.

use crate::PlayerFieldPositionGroup;
use crate::r#match::ball::events::BallEvent;
use crate::r#match::engine::ball::ball::contest::body::{KeeperBody, KeeperSpread};
use crate::r#match::engine::ball::ball::frame::GoalFrame;
#[cfg(feature = "match-logs")]
use crate::r#match::engine::ball::ball::frame_trace::FrameTrace;
#[cfg(feature = "match-logs")]
use crate::r#match::engine::ball::ball::knock_diag::{KnockEnd, KnockSource};
#[cfg(feature = "match-logs")]
use crate::r#match::engine::ball::ball::strike_diag::{GrantPath, StrikeCensus};
use crate::r#match::engine::ball::ball::{
    AerialReach, Ball, BallRoll, GRAVITY_PER_TICK, KeeperResult, ShotTarget,
};
use crate::r#match::engine::goal::{GOAL_HEIGHT, GOAL_WIDTH, GoalPosition};
#[cfg(feature = "match-logs")]
use crate::r#match::engine::player::events::players::save_accounting_stats;
use crate::r#match::engine::psychology::Psychology;
use crate::r#match::engine::psychology::{ActionLapse, LapseFamily};
use crate::r#match::events::EventCollection;
use crate::r#match::goalkeepers::states::shared::{KeeperAppetite, KeeperShotReaction};
use crate::r#match::goalkeepers::states::state::GoalkeeperState;
#[cfg(feature = "match-logs")]
use crate::r#match::player::diagnostics::keeper_census::{KeeperCensus, SaveSettlement};
use crate::r#match::player::events::PlayerEvent;
use crate::r#match::player::state::PlayerState;
use crate::r#match::player::strategies::players::ops::effective_skill::{
    ActionContext as EffSkillCtx, EffectiveSkill,
};
use crate::r#match::player::strategies::players::ops::goalkeeper_skill::{
    GoalkeeperSkillInputs, GoalkeeperSkillProfile,
};
use crate::r#match::player::strategies::players::ops::skill_composites as sc;
use crate::r#match::{MatchContext, MatchPlayer, PassOriginRestart, PlayerSide};
#[cfg(feature = "match-logs")]
use crate::mid_run_diag::KeeperActionDiag;
#[cfg(feature = "match-logs")]
use crate::mid_run_diag::KeeperCommitDiag;
#[cfg(feature = "match-logs")]
use crate::mid_run_diag::KeeperDepthDiag;
#[cfg(feature = "match-logs")]
use crate::mid_run_diag::KeeperGatherDiag;
#[cfg(feature = "match-logs")]
use crate::mid_run_diag::KeeperGuardDiag;
#[cfg(feature = "match-logs")]
use crate::mid_run_diag::KeeperHandlingDiag;
#[cfg(feature = "match-logs")]
use crate::mid_run_diag::SAVE_PARRY_FIRED;
#[cfg(feature = "match-logs")]
use crate::mid_run_diag::SaveContactDiag;
#[cfg(feature = "match-logs")]
use crate::mid_run_diag::ShotHeightDiag;
use nalgebra::Vector3;
use std::env::var;
use std::sync::OnceLock;
#[cfg(feature = "match-logs")]
use std::sync::atomic::Ordering;

/// The physics-layer shot-stopping curve.
///
/// Kept on a struct rather than inline in [`Ball::try_save_shot`] so the
/// live path and the spread regression test read the SAME numbers. The
/// inline version was flattened to a 4.8%-wide skill band at one point
/// and nothing caught it: no test pinned the slope, and equal-level
/// harness runs can't see it (both keepers are equally good, so the
/// population save% is unchanged whatever the slope is). The gap only
/// shows when quality differs — which is the normal case on the live
/// site, and the reason youth keepers were performing like
/// internationals.
pub(crate) struct SaveModel;

impl SaveModel {
    /// Where a parry kept in play is sent to rest, in units from where he met
    /// it: 5.5-14 m, inside the 5-15 m it must stop in by the error of
    /// solving its drop and bounce.
    const PARRY_REST: (f32, f32) = (44.0, 112.0);
    /// How much of a parry kept in play goes out from his goal against how
    /// much goes across it: mostly wide, enough out to stay on the pitch.
    const PARRY_OUT: f32 = 0.5;
    /// Of the shots that beat him while he was in range of them, the share
    /// he still gets a touch to: this much of a ball straight at him, none
    /// at full stretch.
    const DEFLECT_SHARE: f32 = 0.4;
    /// The pace a deflected ball keeps.
    const DEFLECTED_PACE: (f32, f32) = (0.55, 0.85);
    /// How far a touch can turn it away from his hand, as a share of its
    /// pace across its line.
    const DEFLECT_TURN: f32 = 0.25;

    /// **How high a keeper can play a shot with his feet on the floor.**
    ///
    /// Deliberately head height rather than `AerialReach::STANDING` (2.2 m)
    /// or `KeeperAerialClaim::standing_ceiling` (2.65 m). Those describe a
    /// keeper who has *come* for a ball with his arms already above his
    /// head — a cross he has read for a second and a half. A keeper set for
    /// a shot has his hands at chest height and a tenth of a second: what
    /// he can take without leaving the floor is what he can get a hand to
    /// in front of his own body.
    pub const SET_CEILING: f32 = AerialReach::HEAD;

    /// The bottom of the same envelope: below this he is not bending down
    /// for it, he is going down with it. Mid-shin — a ball at hip or knee
    /// height in front of him is a standing gather, one skidding along the
    /// floor to his side is the most ordinary diving save in football.
    const GATHER_FLOOR: f32 = 0.45;

    /// What a metre of climb, and a metre of stoop, are worth in units of
    /// lateral gap.
    ///
    /// ⚠ **DERIVED EXCHANGE RATES, not taste calls.** A dive buys a keeper
    /// 2.5-3.5 m sideways (`KeeperShotSave::base_reach` × the wedge
    /// projection) and 0.6-0.8 m upward (`PlayerMatchState::leap_apex` on
    /// `Diving`, plus his arms). His reach is therefore an ELLIPSE about
    /// four times wider than it is tall, and comparing a point against an
    /// ellipse means scaling the short axis before taking the distance.
    /// Re-derive from those two if either moves.
    ///
    /// Going DOWN is cheaper than going up — gravity is on his side and he
    /// has his whole body length to lay out — so the floor side of the
    /// envelope is half the price. Asymmetric on purpose: a keeper reaches
    /// a low ball to his side far more easily than a high one.
    const CLIMB_COST: f32 = 4.0;
    const STOOP_COST: f32 = 2.0;

    /// Units to the metre on the horizontal grid. The vertical axis is
    /// metric and the horizontal one is not — see `MatchPlayer::height`.
    const UNITS_PER_METRE: f32 = 8.0;

    /// The lateral gap a ball at `ball_z` is WORTH, on top of however far
    /// across him it is going.
    ///
    /// # Why the dive decision needs a vertical axis at all
    ///
    /// It had none, and neither does `SaveModel::wedge`: both measure how
    /// far the keeper's `y` is from the crossing `y` and nothing else. So a
    /// shot from twenty-five yards into the top corner, struck dead in line
    /// with him, produced `gap ≈ 0` → *"he can step to this one"* → he
    /// stayed on his feet, arms down, and the ball went over his head. A
    /// shot skidding into the bottom corner produced the same answer for
    /// the same reason.
    ///
    /// **That is the whole of the report and it is not a rare case.**
    /// Measured off twelve recorded matches, of the twenty-nine on-frame
    /// goals struck from 18 m+ four crossed him at **1.95-2.55 m** and
    /// eleven at **under 0.4 m**, with lateral gaps as small as **6 cm** —
    /// and in every one of those his recorded height stayed at exactly
    /// 0.00 m for the whole flight. From the stands that is a goalkeeper
    /// watching a long shot go past him without moving, which is what was
    /// reported.
    ///
    /// A ball inside the band he can take standing costs nothing, so an
    /// ordinary chest-height shot — where the population save rate is
    /// calibrated — is priced exactly as it was before. This only ever ADDS
    /// gap, and only outside his own stance.
    pub fn climb_gap(ball_z: f32, set_ceiling: f32) -> f32 {
        let over = (ball_z - set_ceiling).max(0.0) * Self::CLIMB_COST;
        let under = (Self::GATHER_FLOOR - ball_z.max(0.0)).max(0.0) * Self::STOOP_COST;
        (over + under) * Self::UNITS_PER_METRE
    }

    /// His own ceiling: 1.68 m for a keeper who waits for the ball to come
    /// down to him, 1.92 m for one who plays it above his own head. That
    /// is `aerial_reach` / `jumping` / `command_of_area`, which is what
    /// `aerial_command` already blends.
    ///
    /// ⚠ Written as a BAND rather than as `SET_CEILING × quality` on
    /// purpose. `aerial_command` is a `keeper_curve`d composite and does
    /// not centre on 0.5 — the same reason
    /// `GoalkeeperSkillProfile::POPULATION_READ` exists at 0.479 for the
    /// positioning composite — so a multiplicative term here would have to
    /// be centred on a measured mean of *this* composite, and would go
    /// stale the moment its weights moved. A band needs no such constant:
    /// both ends are physical statements about how high a man plays a ball
    /// standing up, and the worst a population-mean error can do is shift
    /// the middle of it by a centimetre.
    pub(crate) fn set_ceiling(prof: &GoalkeeperSkillProfile) -> f32 {
        const SPAN: f32 = 0.24;
        Self::SET_CEILING - SPAN * 0.5 + prof.aerial_command.clamp(0.0, 1.0) * SPAN
    }

    /// 18 m: a strike from beyond the area is a long shot.
    pub const LONG_RANGE: f32 = 144.0;

    /// Geometric ceiling for a dead-centre shot. Pure geometry — the
    /// keeper is standing where the ball is going.
    /// Re-anchored 0.88 → 0.76. The old value was calibrated for a
    /// keeper genuinely standing on the ball's line, which was ALWAYS
    /// true while the shot cache handed him the exact crossing point —
    /// so the geometric ceiling applied to essentially every shot and
    /// the population save rate sat at 82% against a real 67%. With the
    /// keeper's committed line now carrying a reading error, the
    /// dead-centre case is rare again and the ceiling can be what it
    /// says it is: the chance for a shot hit straight at him.
    ///
    /// Re-anchored 0.82 → 0.99 (with `STRETCH_PENALTY` 0.58 → 0.42)
    /// 2026-08-13, when shots started reaching the keeper at all. Every
    /// previous setting of this pair was calibrated against a population
    /// in which ~73% of shots were picked out of the air by an outfield
    /// defender within a tick of the strike (see `try_intercept`), so the
    /// keeper only ever faced the ~11% that survived — the short ones,
    /// hit from 73u against 102u for the population. With the full
    /// distribution arriving, the same curve saved 56% of what it faced
    /// against a real ~67%.
    ///
    /// ⚠ The population save rate belongs HERE, in the geometry, and not
    /// in `SKILL_FLOOR`. Lifting the floor instead was tried and is what
    /// `keeper_skill_spread_stays_wide` and
    /// `an_ordinary_duel_holds_the_calibrated_population_save_rate` exist
    /// to catch: the multiplier is a CONTEST pinned at `FLOOR + SLOPE/2`
    /// for an even duel, so raising the floor both breaks level-parity
    /// and squeezes the keeper-quality axis against `MAX_SAVE` — at 0.86
    /// the spread between the worst keeper alive and the best collapsed
    /// to 12.9 points against a real ~20.
    ///
    /// # 2026-08-20 — 1.03 → 1.12, for the population save rate
    ///
    /// Measured 61.9% saves/on-target against the harness's real ~67%,
    /// stable across four independent 400-match runs (61.9 / 61.7 / 60.0 /
    /// 61.9) and unmoved by the score-reactive regime, so it is a property
    /// of this curve and not of the football around it.
    ///
    /// The arithmetic is direct. Of 2856 on-target shots the physics roll
    /// adjudicated 2597 and passed 1689 — a 65.0% hit rate — and the state
    /// machine added 80, for 1769 saves. Reaching 67% needs 1914, i.e. the
    /// roll at ~70.6%. An ordinary duel is `skill_multiplier` 0.68 against
    /// a mean realised 0.65, so the mean `geometric_base` in force is
    /// 0.956, which back-solves to a mean reach ratio of 0.42; holding
    /// that ratio and asking for 0.706/0.68 = 1.038 gives this value. The
    /// clamp at `MAX_SAVE` does not bind on the way — an elite keeper on a
    /// dead-centre shot reaches 1.12 × 0.82 = 0.92 exactly, so the ceiling
    /// still means what it says.
    ///
    /// ⚠ It goes HERE and not in `SKILL_FLOOR` — see the note there.
    /// Paired with `SHOT_BAR_BASE`, which was carrying the opposite error:
    /// too few shots converting too well.
    ///
    /// ⚠ The arithmetic above quotes an ordinary duel at 0.68, which is
    /// what `skill_multiplier` returned at the time. It returns 0.58 since
    /// the keeper was given a body — see [`Self::SKILL_FLOOR`], which also
    /// answers this note's "not in `SKILL_FLOOR`" and why that argument
    /// does not run in the other direction. The derivation is kept as
    /// written because it is a record of how this value was reached, not a
    /// live calculation.
    const CENTRED_BASE: f32 = 1.12;
    /// How much of that ceiling a full-stretch shot gives away.
    const STRETCH_PENALTY: f32 = 0.42;
    /// Save probability for the worst keeper alive on a centred shot,
    /// before geometry: `SKILL_FLOOR`. Real weak top-flight keepers save
    /// ~58% of what they face across a season; elite ones ~78%.
    /// Re-anchored 0.54 → 0.57 when the multiplier became a contest.
    /// Under the old absolute model the realised multiplier was
    /// `0.54 + mean_skill·SLOPE`, which at the mid-high levels the
    /// goals-per-match calibration was built on averaged ~0.72; the
    /// contest instead pins every ordinary duel at
    /// `FLOOR + SLOPE/2` at EVERY level, so leaving the floor alone
    /// silently moved the population save rate down and pushed
    /// goals/match from ~2.4 to ~2.8. The floor now carries the level
    /// that the skill term used to supply.
    ///
    /// NOT the lever for population goals/match, despite carrying the
    /// population level for save RATE. Measured 2026-08-08: dropping it
    /// 0.57 → 0.54 moved neither goals (2.28 → 2.22, inside noise) nor
    /// save% (68.5% → 68.9%). Roughly half of all credited saves come
    /// from the GK state machine rather than this physics roll (`SAVE
    /// PIPELINE`: 725 of 1482), so a 4% relative cut here is ~2%
    /// overall — below the run-to-run floor. Reach for shot volume or
    /// the willingness roll instead.
    ///
    /// ⚠ THAT MEASUREMENT PREDATES THE SAVE-CREDIT LEAK FIX (2026-08-16)
    /// and its central premise was void. Physics saves were being staged
    /// on `Ball::pending_save_credit` and then DELETED by the dead-ball
    /// clear before delivery, which is why the physics roll looked like it
    /// accounted for only half the credited saves. With delivery at 100%
    /// the split is **85% physics** (10720 of 12665), so a cut here now
    /// carries most of the way through — which is what the 0.57 → 0.54
    /// re-measurement below tested.
    ///
    /// **Back to 0.54, deliberately.** With honest accounting the engine
    /// measured saves/on-target at 71.3%, against the harness's stated
    /// real ~67%. 0.54 puts an ordinary duel back on `FLOOR + SLOPE/2` =
    /// **0.68**. The keeper-quality axis is untouched — only the level
    /// moves, and it moves at every division equally because the
    /// multiplier is a contest.
    ///
    /// # 2026-08-25 — 0.54 → 0.45, because the keeper stopped being
    /// permeable
    ///
    /// He was given a BODY ([`KeeperBody`](super::body::KeeperBody)), and
    /// this constant had been silently carrying the fact that he did not
    /// have one.
    ///
    /// Measured with the volume's own A/B (`OF_KEEPER_BODY=off`, `dev_match
    /// stats` at L14; the `KEEPER BODY` census counts the sweep in BOTH
    /// arms, so the control reports the pass-throughs it is allowing):
    /// **3.1 balls a match travelled straight through a goalkeeper, 0.46 of
    /// them live shots on frame.** That is 18% of every goal the engine
    /// scored. Stopping them moved saves/on-target 68.0% → 74.4% and
    /// goals/match 2.55 → 1.99, both away from the harness's real
    /// references (~67% and ~2.5).
    ///
    /// So the hands were priced to save 68% of what reached them *while
    /// the man they belong to was permeable*. With him solid they are
    /// over-generous by exactly the body's share, and the population level
    /// has to give it back. Swept, three 300-match runs a point:
    ///
    /// | ordinary duel | saves/on-target | goals |
    /// |---------------|-----------------|-------|
    /// | 0.68          | 74.4%           | 1.99  |
    /// | 0.61          | 70.2%           | 2.30  |
    /// | 0.57          | 67.9%           | 2.49  |
    ///
    /// 0.57 puts the engine back where it stood before the body existed —
    /// 68.0% and 2.55 — with 0.46 goals a match no longer passing through a
    /// man. **[`Self::SKILL_SLOPE`] moves with it**, by the same 0.838, so
    /// only the level changes and not the shape; see its note for why that
    /// is not optional.
    ///
    /// # Why here and not in `CENTRED_BASE`
    ///
    /// That constant's note says the population save rate belongs in the
    /// geometry and not in this floor, and it is right about the move it
    /// was written against — LIFTING the floor, which squeezes the
    /// keeper-quality axis against `MAX_SAVE`. Neither half of that
    /// objection survives the opposite direction: lowering it moves AWAY
    /// from the ceiling, and level-parity is a property of the contest's
    /// FORM (`skill_multiplier` scores a difference) rather than of where
    /// its floor sits. Both guards the warning names —
    /// `keeper_skill_spread_stays_wide` and
    /// `an_evenly_matched_duel_is_the_same_in_every_division` — hold at the
    /// new pair.
    ///
    /// And the shapes are not interchangeable, which decides it.
    /// `save_probability` is `(geometric_base − speed_penalty) ×
    /// skill_multiplier`, so scaling the multiplier is a uniform RELATIVE
    /// cut on every shot, while scaling `CENTRED_BASE` leaves the pace term
    /// at full size and quietly widens the pace axis — a shape change,
    /// pinned by `an_ordinary_strike_costs_the_keeper_nothing_on_pace`.
    /// "His hands are uniformly less decisive now that his body is doing
    /// part of the work" is a level statement, so it belongs on the level
    /// term.
    ///
    /// ⚠ The better long-term fix is on the SHOT side and is not this. The
    /// same runs report `shots per xG` at 22.6 against a real ~10 and a
    /// goals-vs-xG delta of +1.3, i.e. the engine takes far too many
    /// low-quality shots and converts them far too well; the permeable
    /// keeper was one of the things paying for that. Rebuilding chance
    /// quality would let this floor go back up. Until then it carries the
    /// difference, as it always has.
    ///
    /// # 2026-10-09 — 0.45 → 0.46, because the keeper makes mistakes now
    ///
    /// A lapse on a granted save is, `ActionLapse::HOWLER_SHARE` of the
    /// time, a howler: the shot goes on through him. Three `dev_match
    /// stats 300 14 14` runs an arm took the population from 68.0% saves
    /// and 3.10 goals under `OF_MIND_OFF` to 66.4% and 3.31 with the
    /// keeper's head in force. The hands give that share back, and
    /// [`Self::SKILL_SLOPE`] moves by the same ~1.02 so only the level
    /// changes.
    ///
    /// # 2026-11-16 — 0.46 → 0.51, because a save is credited on frame only
    ///
    /// A catch of a shot going wide stopped counting as a save, the shot is
    /// adjudicated once, and the keeper is set on the bisector at a set
    /// keeper's shuffle. `dev_match realism 600`: 62.1% saves and 2.91
    /// goals at 0.46, 64.3% and 2.66 at 0.51, an ordinary duel 0.58 → 0.64.
    /// [`Self::SKILL_SLOPE`] moves by the same 1.103.
    const SKILL_FLOOR: f32 = 0.51;
    /// Width of the keeper-quality band.
    ///
    /// Mean skill (0.5) lands on `FLOOR + SLOPE/2` = **0.64**, which is
    /// what `an_ordinary_duel_holds_the_calibrated_population_save_rate`
    /// pins. It read 0.68 until the keeper was given a body — see the
    /// re-derivation on [`Self::SKILL_FLOOR`].
    ///
    /// # 2026-08-25 — 0.28 → 0.235, and it MUST move with the floor
    ///
    /// The width had never moved before, and dropping the level alone
    /// looked like the conservative choice. It is not: the band is
    /// `FLOOR..FLOOR+SLOPE`, so cutting only the floor leaves the same
    /// absolute width sitting on a lower base and quietly WIDENS the
    /// keeper-quality axis in the terms that matter — 0.54..0.82 is a
    /// factor of 1.52 between the worst keeper alive and the best,
    /// 0.43..0.71 is 1.65.
    ///
    /// `stretch_beats_an_elite_keeper_more_than_skill_saves_him` is what
    /// caught it, and it is the right guard: a full-stretch shot must beat
    /// an elite keeper more often than a centred one beats a weak keeper,
    /// which is the statement that GEOMETRY dominates SKILL. That holds iff
    /// `geometric_base(1)/geometric_base(0) < FLOOR/(FLOOR+SLOPE)`
    /// — 0.625 against 0.659 at the old pair, and against 0.606 with the
    /// floor cut on its own, i.e. skill had started to outrank placement at
    /// the extremes. Scaling both by the same 0.838 leaves the ratio at
    /// 0.657 and every shape property intact, and moves only the level the
    /// measurement asked for.
    ///
    /// ⚠ **No harness run can see this.** `dev_match stats 14 14` plays
    /// equal-quality squads, so every duel resolves at `FLOOR + SLOPE/2`
    /// whatever the slope is, and the population save rate is identical for
    /// both pairs. The width is pinned by test and by test only — this one
    /// and `keeper_skill_spread_stays_wide`, which is the same lesson from
    /// the other direction.
    ///
    /// Be careful which figure you are chasing: the harness prints "real
    /// ~67%" while `skill_multiplier`'s own header cites "a real ~69-71%
    /// at every level". Both are defensible against real football and
    /// they are not the same target. Between 2026-08-08 and 2026-08-16
    /// the floor sat at 0.57 (an ordinary duel = 0.71) while three
    /// separate prose comments still advertised 0.68, so the code and its
    /// documentation disagreed about which of the two was in force.
    ///
    /// 2026-10-09: 0.235 → 0.24, with the floor.
    /// 2026-11-16: 0.24 → 0.265, with the floor.
    const SKILL_SLOPE: f32 = 0.265;
    const MIN_SAVE: f32 = 0.08;
    const MAX_SAVE: f32 = 0.92;

    /// Geometric save chance by how far the keeper has to stretch
    /// (0 = shot straight at him, 1 = at the limit of his reach).
    #[inline]
    pub(crate) fn geometric_base(reach_ratio: f32) -> f32 {
        let r = reach_ratio.clamp(0.0, 1.0);
        Self::CENTRED_BASE - r * r * Self::STRETCH_PENALTY
    }

    /// Ticks a keeper needs, from set, to reach full stretch. 0.45 s at
    /// 100 engine ticks a second — the reaction plus the dive — **put
    /// through the engine's own time base**. Inside that he is still
    /// getting there and only part of his reach is available, which is why
    /// a shot from six yards beats keepers a shot from twenty-five does
    /// not.
    ///
    /// # 2026-09-06 — the missing tempo conversion
    ///
    /// It was a flat wall-clock 45, and it is the ONLY term that decides
    /// whether a keeper gets a save roll at all: `ready` scales his reach
    /// by `flight-from-the-strike-to-him / this`, and `try_save_shot`
    /// returns without rolling when the gap beats the result. Every other
    /// keeper duration in the model is stated in this engine's time base
    /// through [`KeeperShotReaction::SHOT_TEMPO`] — the reaction, the
    /// settling window, the plant, the foot speeds — because this engine's
    /// shots fly at 32.9 m/s against football's 23, so a flight that takes
    /// a real keeper 0.7 s takes this one 0.5. That constant's own note
    /// says the honest fix is to "state the conversion once and put every
    /// duration and speed through it"; this one was left out of it, so the
    /// clock that prices his reach ran 43% slower than the clock that
    /// prices everything else he does.
    ///
    /// What it cost is a keeper who has COME OUT. `ready` is measured on
    /// the flight to HIM, so meeting a man at the edge of the box turns a
    /// 20 m shot's 490 ms into 150 ms and prices his hands at the reflex
    /// floor. Measured over 200 matches at L14, on-frame arrivals split by
    /// how far off his line he was standing (`KEEPER BY HIS OWN DEPTH`):
    ///
    /// | off his line | gap to cover | his reach | no save roll at all |
    /// |---|---|---|---|
    /// | 4-7 m  | 1.22 m | 2.61 m | 24% |
    /// | 7-11 m | 1.45 m | 1.52 m | 37% |
    /// | 11 m + | 1.30 m | 1.33 m | **52%** |
    ///
    /// The gap he has to cover does not grow with depth — his own
    /// positioning and read error dominate the angle compression coming
    /// out is supposed to buy him — but his reach halves, and at 11 m+ he
    /// sits at the bottom of this ramp with 1.33 m of reach against a
    /// 1.30 m gap. From the stands that is a goalkeeper who comes to meet
    /// a one-on-one, dives, and is never once adjudicated as able to reach
    /// it. `KeeperShotDive::should_launch` is a separate and far more
    /// generous test (`DESPAIR_REACH` is 3.5x his reach), so he goes for
    /// every one of them: 9.39 dives a keeper a match against a real 2-4.
    ///
    /// ⚠ This term owns the FLIGHT axis and nothing else. The
    /// population level that moves with it belongs on
    /// [`Self::SKILL_FLOOR`], and the close-range band belongs on
    /// [`KeeperSpread::SPREAD`] — a shot struck from inside 11 m is in
    /// the air about 14 ticks, so the ramp this scales is near zero there
    /// and his stance is the whole of what he covers.
    const FULL_STRETCH_TICKS: f32 = 45.0 * KeeperShotReaction::SHOT_TEMPO;

    /// Share of a comfortable save a median keeper HOLDS.
    ///
    /// The base of the hold/tip/spill split — see the note at the
    /// `hold_difficulty` call site in `try_save_shot` for why that split
    /// stopped being two additive sums. Set so that a median keeper on an
    /// ordinary strike, taken where the population takes them, holds
    /// something over half of what he saves, which is what real
    /// goalkeepers do.
    pub(crate) const HOLD_BASE: f32 = 0.71;
    /// …and how much of it the pace and the stretch take away. At the
    /// measured population difficulty this turns `HOLD_BASE` into the
    /// realised hold rate.
    pub(crate) const HOLD_DIFFICULTY: f32 = 1.30;
    /// Population mean of `scaled_handling` — the value the hold terms
    /// read, NOT the raw 1-20 attribute and NOT 0.5.
    ///
    /// ⚠ Measured, from the `KEEPER HANDLING` block in `dev_match stats`,
    /// which prints it beside the raw mean for exactly this purpose.
    /// The squads are measured against the goalkeeping standard of the
    /// match, so this sits near the middle by construction — but "near"
    /// is not "at", and an uncentred quality
    /// term does not add a skill axis, it silently recalibrates the split.
    /// Re-fit it from the harness if the shift or the scaling moves.
    pub(crate) const POPULATION_HANDLING: f32 = 0.530;
    /// How wide the hold rate opens between the worst pair of hands in the
    /// game and the best. 1.10 puts a 1/20 handler at ~0.42× a median
    /// keeper's hold rate and a 20/20 handler at ~1.52×, before the clamp.
    pub(crate) const HANDS_SPREAD: f32 = 1.10;
    /// Of the saves he cannot hold, the share a median keeper still puts
    /// somewhere safe — round the post or wide of it — rather than back
    /// off his palms into the six-yard box.
    pub(crate) const SAFE_SHARE: f32 = 0.68;
    /// Ceiling on the angle projection. Physically it runs away as the
    /// keeper closes on the ball, and past a certain point the model stops
    /// describing a save and starts describing a block.
    const MAX_PROJECTION: f32 = 2.0;

    // ── The tip over the bar ──────────────────────────────────────────
    //
    // A safe parry used to have one shape: sideways, flat, round the
    // post — `velocity.z = 0` whatever the height the ball was taken at.
    // A shot into the top corner that the keeper got his fingertips to
    // therefore left his hands at 2.2 m travelling horizontally to a point
    // beside the post, which is not a save anybody has seen. The save a
    // keeper makes on a ball above his head is the other one: he turns it
    // UP and OVER the bar, and the picture — a man at full stretch, the
    // ball looping over the crossbar, the corner flag — is the most
    // recognisable in goalkeeping. Both endings are the same corner, so
    // this moves where the ball goes and nothing that is counted.

    /// Contact height, in metres, above which a safe parry goes over the
    /// bar rather than round the post. Chest-height and below he steers
    /// it wide; above his head — 1.75 m is the top of an upright keeper's
    /// chest, so this is a ball he has reached up for — the hands are
    /// under the ball and the only way to turn it is upward.
    pub(crate) const TIP_OVER_HEIGHT: f32 = 1.75;
    /// …or the height the shot was going to cross the line at. A ball
    /// dipping under the bar is played the same way even when the contact
    /// itself is a shade lower than the bar above.
    pub(crate) const TIP_OVER_CROSSING: f32 = 1.90;
    /// How far above the bar the tipped ball crosses the line, in metres.
    /// Enough that the crossbar's own swept cylinder (`GoalFrame`) cannot
    /// catch it on the way out, with the drag the solve below ignores
    /// paid for — measured through the real integrator by the tests.
    pub(crate) const TIP_OVER_CLEARANCE: f32 = 0.50;
    /// The pace of a tipped ball across the ground, in u/tick, and the
    /// fewest ticks it takes to reach the line. A keeper on his own line
    /// tips it almost straight up; the floor is what keeps the solve from
    /// asking for eighty metres a second of climb over one tick of
    /// travel, and 12 ticks of rise from the line is a ball looping four
    /// or five metres over the bar, which is what one looks like.
    const TIP_OUT_SPEED: f32 = 1.2;
    const TIP_MIN_TICKS: f32 = 12.0;
    /// Lateral spray on the tip, in radians either side of straight back
    /// — a fingertip contact, not an aimed one.
    pub(crate) const TIP_SPRAY: f32 = 0.15;

    /// A/B control: `OF_KEEPER_TIP=off` keeps every safe parry round the
    /// post. Same pattern and purpose as `KeeperPunt::armed` — read once
    /// per process. Debug infrastructure, do not remove.
    pub(crate) fn tip_over_armed() -> bool {
        use std::sync::OnceLock;
        static ARMED: OnceLock<bool> = OnceLock::new();
        *ARMED.get_or_init(|| var("OF_KEEPER_TIP").as_deref() != Ok("off"))
    }

    /// Does a safe parry from `contact_z` on a shot crossing at
    /// `crossing_z` go over the bar?
    pub(crate) fn tips_over(contact_z: f32, crossing_z: f32) -> bool {
        contact_z >= Self::TIP_OVER_HEIGHT || crossing_z >= Self::TIP_OVER_CROSSING
    }

    /// The velocity of a ball tipped from `contact` — x/y in game units,
    /// z in metres, like every ball position — so that it crosses the goal
    /// line at `exit_x` [`Self::TIP_OVER_CLEARANCE`] above the bar,
    /// `spray` radians off straight back.
    ///
    /// The horizontal legs are solved in game units per tick and the
    /// vertical one in metres per tick, and the two never meet: the only
    /// thing they share is the flight time. Gravity alone; the drag the
    /// physics applies on top is a couple of per cent over a flight this
    /// short and is inside the clearance.
    pub(crate) fn tip_over_velocity(
        contact: Vector3<f32>,
        exit_x: f32,
        spray: f32,
    ) -> Vector3<f32> {
        let along = exit_x - contact.x;
        let dist = along.abs().max(1.0);
        let ticks = (dist / Self::TIP_OUT_SPEED).max(Self::TIP_MIN_TICKS);
        let vx = along.signum() * dist / ticks;
        let vy = vx.abs() * spray.tan();
        let target_z = GOAL_HEIGHT + Self::TIP_OVER_CLEARANCE;
        let vz = (target_z - contact.z + 0.5 * GRAVITY_PER_TICK * ticks * ticks) / ticks;
        Vector3::new(vx, vy, vz.max(0.0))
    }

    /// **The angle the keeper is covering, priced properly.**
    ///
    /// # The defect this replaces
    ///
    /// Both save paths asked one question: how far is the keeper's `y`
    /// from the `y` at which the ball crosses the goal line. That is the
    /// right question for a keeper standing ON the line, and the wrong one
    /// for every other keeper, because a keeper off his line is *between*
    /// the ball and the goal — he covers a WEDGE, and the same dive covers
    /// proportionally more of the mouth the further out he is. Priced flat
    /// at the goal line, every metre he advanced to narrow the angle
    /// counted as a metre of error instead.
    ///
    /// The consequence was total and invisible: the strategy that
    /// maximised saves under it was to **stand dead centre on the goal
    /// line and never move**. A median keeper reaches 26u and the goal is
    /// 29u to a post, so a keeper who never leaves the middle of his line
    /// covers 90% of the mouth by width, while the keeper who plays the
    /// angle correctly — which is what `KeeperRestPosition` builds, and
    /// what real keepers do — reads as out of position by construction.
    /// Measured over 60 matches: **22% of every shot that arrived inside
    /// the frame never reached the save roll at all, the keeper a mean
    /// 6.10 m from the crossing point** — the reported "he is on the other
    /// side of the goal and it goes in". No amount of state-machine work
    /// could move that number, because the state machine was being
    /// punished for getting it right.
    ///
    /// # The model
    ///
    /// Two terms, and they pull AGAINST each other — which is exactly why
    /// a keeper's decision to come out is a decision at all rather than
    /// free:
    ///
    /// * **Projection.** From the striker's eye the keeper's body subtends
    ///   an angle; extended to the goal line that shadow is `r` times his
    ///   real width, where `r = ball_depth / (ball_depth − keeper_depth)`
    ///   measures the two along the goal-to-goal axis. Both where he is
    ///   covering and how much he covers scale by it.
    /// * **Time.** Coming to meet it costs him the flight time he needs to
    ///   get to full stretch. The ball reaches a keeper six metres out
    ///   sooner than one on his line, so the closer he comes the less of
    ///   his reach he can actually deploy.
    ///
    /// A keeper on his line gets `r = 1` and a full flight to read it, so
    /// this is **bit-identical to the old test for him** — the calibration
    /// it was tuned on is preserved, and only the behaviour that was being
    /// wrongly punished changes.
    pub(crate) fn wedge(
        struck_from: Vector3<f32>,
        ball_speed: f32,
        keeper: Vector3<f32>,
        base_reach: f32,
        goal_x: f32,
        goal_line_y: f32,
    ) -> (f32, f32) {
        let ball_depth = (struck_from.x - goal_x).abs();
        let keeper_depth = (keeper.x - goal_x).abs();
        let gap = ball_depth - keeper_depth;

        let reach = KeeperSpread::reach(
            base_reach,
            Self::flight_ratio(struck_from, ball_speed, keeper),
        );

        // Level with the ball or beyond it: he has been passed, there is
        // no wedge left to cover and only his own body is in the way.
        if gap <= 1.0 || ball_depth <= 1.0 {
            return ((keeper.y - goal_line_y).abs(), reach);
        }

        let projection = (ball_depth / gap).clamp(1.0, Self::MAX_PROJECTION);
        // Where his body shadows the goal line, seen from the strike.
        let shadow_y = struck_from.y + (keeper.y - struck_from.y) * projection;
        ((shadow_y - goal_line_y).abs(), reach * projection)
    }

    /// **The same reach, priced where the CONTACT happens.**
    ///
    /// [`Self::wedge`] answers an *ex ante* question — how much of the goal
    /// mouth does his body shadow, seen from the striker — and that is the
    /// right question for a keeper deciding whether to leave his feet for a
    /// ball whose line he has not read yet. It is the wrong one for the
    /// adjudication, which happens when the ball is level with him: by then
    /// there is no shadow left to argue about, only a gap between his hands
    /// and the ball.
    ///
    /// # This is not a recalibration
    ///
    /// For a ball travelling in a straight line the two are the SAME TEST.
    /// `wedge` magnifies both the gap and the reach by the identical
    /// projection `P`, so the ratio it feeds `geometric_base` — and the
    /// `lateral > reach` gate — are unchanged by dividing it out:
    ///
    /// ```text
    /// shadow_y − goal_line_y = (keeper.y − ball_y_at_his_plane) · P
    /// reach                  = base_reach · ready · P
    /// ```
    ///
    /// The credit for narrowing the angle survives too, and for the reason
    /// `wedge` documents: coming out compresses the band of `y` the ball can
    /// be in when it reaches him, so a fixed reach covers more of it.
    ///
    /// # Where they part company, and why the plane wins there
    ///
    /// A ball that BENDS. `ShotTarget`'s sidespin is solved so the Magnus
    /// force is worth the whole `curl_units` the launch line was offset by,
    /// so the crossing at the goal line is not the linear extension of the
    /// ball's line through the keeper — and a shot that passed within a
    /// metre of his hands could still be scored against a crossing point
    /// three metres away, because it bent after it had already beaten him.
    /// Measured: after the adjudication moved onto the ball's real crossing,
    /// **7.8% of the shots that passed within a metre of him were still
    /// called out of his reach**. Priced here, the ball is where it is.
    ///
    /// A keeper who `committed` to a guess is already flying along the
    /// line he chose, and no flight time buys him a reach out of it. One
    /// caught moving at the strike started `late_ticks` late, and his
    /// stretch for it starts late with him.
    pub(crate) fn contact(
        struck_from: Vector3<f32>,
        ball_speed: f32,
        keeper: Vector3<f32>,
        base_reach: f32,
        ball_y_at_his_plane: f32,
        committed: bool,
        late_ticks: f32,
    ) -> (f32, f32) {
        let ready = if committed {
            0.0
        } else {
            (Self::flight_ratio(struck_from, ball_speed, keeper)
                - late_ticks / Self::FULL_STRETCH_TICKS)
                .max(0.0)
        };
        (
            (keeper.y - ball_y_at_his_plane).abs(),
            KeeperSpread::reach(base_reach, ready),
        )
    }

    /// Flight to HIM as a share of the time a full dive takes — the time
    /// he has to extend, not the time it takes the ball to reach the
    /// goal, and unclamped because [`Self::settle`] reads past 1.
    #[inline]
    pub(crate) fn flight_ratio(
        struck_from: Vector3<f32>,
        ball_speed: f32,
        keeper: Vector3<f32>,
    ) -> f32 {
        ((struck_from - keeper).magnitude() / ball_speed.max(0.05)) / Self::FULL_STRETCH_TICKS
    }
    /// Speed at which a strike starts to beat a keeper on pace alone, in
    /// game units per tick (1 u/tick = 12.5 m/s). Below this he has time
    /// to set himself and how hard it was hit does not matter.
    const HARD_STRUCK: f32 = 1.2;
    /// Speed above `HARD_STRUCK` at which the curve reaches half its
    /// ceiling. `MAX_SHOT_VELOCITY` is 3.2, so the hardest strike the
    /// engine can produce sits on the half-way point and the curve
    /// saturates smoothly beyond it rather than clipping.
    const SPEED_HALF_SPAN: f32 = 2.0;
    /// Width of the pace axis for a keeper with no reflexes at all.
    const SPEED_SPREAD: f32 = 0.44;
    /// Where an ORDINARY strike sits on that curve — measured as the mean
    /// speed of shots arriving at the save roll (`GOALKEEPER ACTION
    /// CENSUS`: **2.62 u/tick**, 13 687 shots over 200 matches at L14),
    /// pushed through `pace_position`. Subtracting it is what makes the
    /// term a SPREAD rather than a tax: the average shot in the game costs
    /// the keeper nothing, a rocket costs him, and a tame effort hands him
    /// a little back.
    ///
    /// **Re-derive it from the census whenever the strike model moves.**
    /// It is the whole of this term's calibration: set 0.09 too low it
    /// took saves/on-target from 77.3% to 72.6% on its own, with the
    /// shape of the curve unchanged.
    const ORDINARY_PACE: f32 = 0.4169;

    /// Position of a strike on the pace curve, 0..1 and strictly
    /// increasing in speed at every input. Kept separate so
    /// `ORDINARY_PACE` above can be quoted in the same units.
    #[inline]
    fn pace_position(speed: f32) -> f32 {
        let excess = (speed - Self::HARD_STRUCK).max(0.0);
        excess / (excess + Self::SPEED_HALF_SPAN)
    }

    /// Speed an ORDINARY shot arrives at, in game units per tick —
    /// measured off `GOALKEEPER ACTION CENSUS` (2.63 u/tick over 14 068
    /// shots, 200 matches at L14). The anchor every "how hard was it hit"
    /// term in the goalkeeping model is centred on, here and in the
    /// goalkeeper states.
    pub(crate) const ORDINARY_STRIKE: f32 = 2.63;
    /// Half-width of the strike-speed band. `MAX_SHOT_VELOCITY` is 3.2 and
    /// a ball sheds pace in flight, so ±1.4 covers everything from a
    /// scuffed effort to a piledriver.
    const STRIKE_SPAN: f32 = 1.4;

    /// How much harder than an ORDINARY shot this one was, −1..1.
    ///
    /// **Centred, and that is the point.** Every keeper site that reads
    /// shot power feeds it into an additive difficulty sum, so an
    /// uncentred 0..1 term does not just restore the power axis, it makes
    /// every shot in the game harder and drops the population save rate
    /// with it. A signed deviation spreads the difficulty around an
    /// ordinary strike instead: a rocket is harder, a scuffed one easier,
    /// and the average shot is exactly what it was.
    #[inline]
    pub(crate) fn strike_power(speed: f32) -> f32 {
        ((speed - Self::ORDINARY_STRIKE) / Self::STRIKE_SPAN).clamp(-1.0, 1.0)
    }

    /// How much of the geometric ceiling the ball's PACE takes away —
    /// negative for a shot struck softer than average.
    ///
    /// ⚠ **UNITS — this was inert.** Both call sites computed
    /// `(speed − 3.0).max(0) * 0.08`, written when a shot could leave the
    /// boot at 5.6 u/tick. `MAX_SHOT_VELOCITY` is now **3.2**, and a ball
    /// sheds pace in flight, so `speed − 3.0` was **at most 0.2** and the
    /// penalty at most **0.016** — three decimal places below anything
    /// that could move a save. How hard a shot was struck had, in
    /// practice, no effect on whether the keeper saved it, which is why a
    /// powerful finisher gained nothing from his power and a keeper with
    /// elite reflexes gained nothing from his.
    ///
    /// Rebuilt as a saturating curve **centred on an ordinary strike**,
    /// which is what keeps it calibration-neutral: restoring an axis that
    /// had gone flat must not also move the population save rate, and a
    /// one-sided penalty does (measured, an uncentred version took
    /// saves/on-target 77.3% → 68.8% in one step). Monotone at any input
    /// because the post-shot expectation is pinned on that — a clamped
    /// line made a rocket and a firm shot worth exactly the same.
    ///
    /// `reflexes01` is the keeper's normalised reflexes: a quick keeper
    /// gives away half as much to pace as a slow one.
    #[inline]
    pub(crate) fn speed_penalty(speed: f32, reflexes01: f32) -> f32 {
        (Self::pace_position(speed) - Self::ORDINARY_PACE)
            * Self::SPEED_SPREAD
            * (1.0 - reflexes01.clamp(0.0, 1.0) * 0.5)
    }

    /// Threat value standing in for "an ordinary shooter" on the paths
    /// that build a shot target without a striker behind it (tests,
    /// synthesised targets).
    ///
    /// Not 0.5: the two composites do not share a population mean, and
    /// an *ordinary* striker measures [`Self::CONTEST_BALANCE`] above an
    /// ordinary keeper. Feeding that here is what makes a mid-skill
    /// keeper facing a mid-skill striker resolve to the calibrated
    /// `FLOOR + SLOPE/2` — see [`Self::SKILL_FLOOR`], which owns that level.
    pub(crate) const NEUTRAL_THREAT: f32 = 0.5 + Self::CONTEST_BALANCE;

    /// How far a quality mismatch can swing the duel. At 1.0 a keeper a
    /// full point of composite better than the striker would pin the
    /// multiplier at its ceiling; 1.30 makes the realistic ±0.25 spread
    /// within a division cover most of the band while keeping the
    /// extremes reachable only by genuine mismatches.
    const CONTEST_SPREAD: f32 = 1.30;

    /// Constant offset between the two composites' population means, so
    /// that an *ordinary* duel resolves to 0.5 rather than to whatever
    /// the two blends happen to average.
    ///
    /// `gk_shot_stopping` and `shot_threat` read different attributes,
    /// and the generator does not hand those attributes the same
    /// population mean — measured over generated squads (`dev_match
    /// audit_contest`), `shot_threat` runs ~0.11 above `gk_shot_stopping`
    /// for forwards, ~0.03 for midfielders and ~0.01 for defenders.
    /// Shot-weighted across the lines that actually shoot, that lands
    /// near 0.08. Without the correction every duel in the game was
    /// biased toward the shooter and goals/match jumped 2.3 → 3.0.
    ///
    /// What makes the contest work is not this constant but the fact
    /// that the offset is FLAT: the same audit shows the forward gap
    /// moving only −0.113 → −0.097 from level 1 to level 20, so one
    /// constant centres the duel at every level. Re-derive it from
    /// `audit_contest` if either composite's weights change.
    const CONTEST_BALANCE: f32 = 0.08;

    /// Keeper-quality multiplier on the geometric chance — scored as a
    /// **contest**. `skill` is the keeper's `gk_shot_stopping` composite
    /// and `threat` the striker's `shot_threat`, both 0..1 and both
    /// linear blends so they share a scale.
    ///
    /// Level-to-level parity (~69% save rate in every division) is a
    /// property of the *relative* quality of the two men, and reading
    /// the keeper's absolute ability cannot produce it: squads scale
    /// with the division, so an absolute bar makes a lower-division
    /// keeper worse without making the strikers he faces any less
    /// dangerous. Measured, that slid save% from 75.8% at levels 16-20
    /// to 61.3% at 1-5, against a real ~69-71% at every level, and the
    /// gap was almost exactly the multiplier's own span: on a dead-centre
    /// shot a weak keeper sat at 0.512 and an elite one at 0.635.
    ///
    /// An equal-quality duel returns `SKILL_FLOOR + SKILL_SLOPE/2` =
    /// **0.58**, so this is calibration-neutral at the mean while
    /// removing the drift.
    /// Crucially it does NOT delete the keeper axis, which the previous
    /// flat-multiplier attempts did: a keeper better than the strikers
    /// he faces still saves more, and that difference is now measured
    /// against his actual opposition rather than against the whole game.
    #[inline]
    pub(crate) fn skill_multiplier(skill: f32, threat: f32) -> f32 {
        let edge = skill.clamp(0.0, 1.0) - threat.clamp(0.0, 1.0) + Self::CONTEST_BALANCE;
        let advantage = (0.5 + edge * Self::CONTEST_SPREAD).clamp(0.0, 1.0);
        Self::SKILL_FLOOR + advantage * Self::SKILL_SLOPE
    }

    /// Flight at which a keeper is half as settled as he will ever be,
    /// as a share of [`Self::FULL_STRETCH_TICKS`].
    const SETTLE_HALF_SPAN: f32 = 1.0;
    /// Where an ORDINARY flight sits on that curve — the population mean
    /// of [`Self::settle_position`], NOT the position of the mean flight
    /// (the curve is concave, and the two differ).
    ///
    /// A committed dive now excludes arrivals outside the actual reach.
    /// The 200-match keeper census found 948 / 579 / 475 / 18 arrivals
    /// in the four shot-range bands. Weight d / (d + 10.34 m) at 9,
    /// 14.5, 22 and 30 m by those counts. The 10.34 m is ORDINARY_STRIKE
    /// times FULL_STRETCH_TICKS in metres. Re-centre when the mix changes.
    const ORDINARY_SETTLE: f32 = 0.552;
    /// Width of the flight axis, in units of the geometric ceiling.
    ///
    /// Fitted to the end the reach axis cannot reach: a shot from 22-30 m
    /// is saved ~88% of what arrives on target against a flat 77% before
    /// this existed, with the 11-16.5 m band — which was already right at
    /// ~70% — held in place by the centring.
    const SETTLE_SPREAD: f32 = 4.0;
    /// …and the most a short flight can take off him.
    ///
    /// Without it the term runs away at the near end: the position curve
    /// is concave, so the closest band sits further below the mean than
    /// the furthest sits above it, and fitting the far end alone drove a
    /// shot from eight metres to a 45% save rate against a real ~55%. A
    /// keeper set for a strike he barely sees still has his stance, his
    /// reflexes and his body in the way — the same statement
    /// [`KeeperSpread`] makes about his reach, and the reason that floor
    /// exists too.
    const SETTLE_FLOOR: f32 = -0.30;

    /// A/B control: `OF_SAVE_SETTLE=off` removes the flight axis.
    pub(crate) fn settle_armed() -> bool {
        use std::sync::OnceLock;
        static ARMED: OnceLock<bool> = OnceLock::new();
        *ARMED.get_or_init(|| var("OF_SAVE_SETTLE").as_deref() != Ok("off"))
    }

    /// Position of a flight on that curve, 0..1 and strictly increasing.
    #[inline]
    fn settle_position(flight: f32) -> f32 {
        let f = flight.max(0.0);
        f / (f + Self::SETTLE_HALF_SPAN)
    }

    /// **How much of the geometric ceiling the FLIGHT is worth** —
    /// negative for a strike he had no time to set for, positive for one
    /// he read all the way.
    ///
    /// The save model is otherwise lateral-only, and its one distance
    /// term saturates: `reach` stops growing once the flight covers a
    /// full stretch, which happens at 10.9 m, so an 11 m shot and a 30 m
    /// shot were priced identically. Measured, that is exactly what the
    /// engine did — `reach_ratio` 0.37 against 0.30 across that whole
    /// range, and save rates of 74% and 76% against a real 70% and 88%.
    /// Football's save rate varies along TIME more than along anything
    /// else, and this is the axis that carries it.
    ///
    /// Centred on the population mean, which is what keeps restoring the
    /// axis from also moving the level — the same discipline, and the
    /// same reason, as [`Self::speed_penalty`] and [`Self::strike_power`].
    /// ⚠ Measured on the flight to the GOAL and never to the keeper.
    /// How long a shot is in the air is a property of the strike; billing
    /// it to where he chose to stand would charge him for coming out a
    /// second time, on top of the reach term — which is the exact defect
    /// [`KeeperSpread`] exists to undo, and it reappears here in full if
    /// this reads his own position (measured: coming out went from worth
    /// +16 points to worth −34).
    #[inline]
    pub(crate) fn settle_from_strike(
        struck_from: Vector3<f32>,
        ball_speed: f32,
        goal: Vector3<f32>,
    ) -> f32 {
        Self::settle(Self::flight_ratio(struck_from, ball_speed, goal))
    }

    /// The physical reach test has already charged the keeper for time
    /// spent reacting before he could push. A shot reaching his stance
    /// even earlier still catches him unprepared for the remaining share
    /// of that delay. A long sight of the strike keeps its normal benefit.
    fn contact_settle(settle: f32, ready: f32) -> f32 {
        settle - settle.min(0.0) * ready.clamp(0.0, 1.0)
    }

    #[inline]
    pub(crate) fn settle(flight: f32) -> f32 {
        if !Self::settle_armed() {
            return 0.0;
        }
        ((Self::settle_position(flight) - Self::ORDINARY_SETTLE) * Self::SETTLE_SPREAD)
            .max(Self::SETTLE_FLOOR)
    }

    /// Full per-shot save probability for the physics roll.
    #[inline]
    pub(crate) fn save_probability(
        reach_ratio: f32,
        speed_penalty: f32,
        settle: f32,
        skill: f32,
        threat: f32,
        env_handling_delta: f32,
    ) -> f32 {
        ((Self::geometric_base(reach_ratio) - speed_penalty + settle)
            * Self::skill_multiplier(skill, threat)
            + env_handling_delta)
            .clamp(Self::MIN_SAVE, Self::MAX_SAVE)
    }

    /// Reference point for the spread guard: an ordinary centred shot
    /// from an ordinary striker, no speed penalty, no weather.
    #[cfg(test)]
    #[inline]
    pub(crate) fn centred_save_probability(skill: f32) -> f32 {
        Self::save_probability(0.0, 0.0, 0.0, skill, Self::NEUTRAL_THREAT, 0.0)
    }

    // ── Post-shot expectation (xGoT) ────────────────────────────────
    //
    // What a *league-average* keeper would have conceded from this exact
    // strike. The rating model needs it to separate a keeper from the
    // defence in front of him: `goals_prevented` is only an honest
    // measure of shot-stopping if the expectation it subtracts knows
    // whether the shots were corner-bound rockets or tame efforts down
    // the middle. Every input below is a property of the STRIKE — where
    // it is going, how fast, how high — and none of them is a property
    // of the keeper, which is what makes the resulting expectation
    // something he can be measured against rather than something he
    // moves by playing well.

    /// Reach of a population-mean keeper, in game units. The live model
    /// is `20 + agility01·8 + reflexes01·4` (see [`Ball::try_save_shot`]);
    /// at the mid-band agility/reflexes generated squads carry (~0.55
    /// normalised) that lands on ~26u. Fixed rather than read from the
    /// keeper on purpose — a keeper with elite reach would otherwise
    /// lower his own expectation and cancel his own advantage.
    const REFERENCE_REACH: f32 = 26.0;

    /// Normalised reflexes of that same reference keeper, feeding the
    /// speed penalty exactly as the live path does.
    const REFERENCE_REFLEXES: f32 = 0.55;

    /// Multiplier an evenly-matched duel resolves to — the contest's own
    /// definition of "ordinary keeper against the striker who hit it"
    /// ([`Self::skill_multiplier`] with `edge == 0`). Using it here is
    /// what keeps the expectation level-invariant: it is the same
    /// relative bar in every division, so a lower-division keeper is not
    /// judged against a top-flight keeper's hands.
    const NEUTRAL_MULTIPLIER: f32 = Self::SKILL_FLOOR + Self::SKILL_SLOPE * 0.5;

    /// Probability that a league-average keeper concedes this strike —
    /// the engine's own post-shot expected-goal value for one shot on
    /// target.
    ///
    /// `lateral` is the shot's placement measured from the GOAL CENTRE
    /// (not from where the keeper happens to be standing), `speed` the
    /// ball's velocity magnitude, `height` its projected height at the
    /// line. Deliberately built from [`Self::geometric_base`] and the
    /// same speed penalty the live roll uses, so the expectation and the
    /// outcome are produced by one model: whatever calibration moves the
    /// save rate moves the bar it is measured against by the same
    /// amount.
    pub(crate) fn expected_goal_on_target(
        lateral: f32,
        speed: f32,
        height: f32,
        strike_distance: f32,
    ) -> f32 {
        // Beyond a league-average keeper's dive there is no save to
        // make — the live path returns before rolling in exactly this
        // case, so the expectation has to agree.
        if lateral.abs() > Self::REFERENCE_REACH {
            return 1.0 - Self::MIN_SAVE;
        }
        let reach_ratio = (lateral.abs() / Self::REFERENCE_REACH).clamp(0.0, 1.0);
        let speed_penalty = Self::speed_penalty(speed, Self::REFERENCE_REFLEXES);
        // Height is not in the live geometric term (the save model is
        // lateral-only), but a ball lifted toward the angle is measurably
        // harder and ignoring it would let a keeper's expectation read
        // the same for a rolling shot and one under the bar. Kept small
        // so the lateral geometry stays dominant.
        let height_penalty = (height / GOAL_HEIGHT).clamp(0.0, 1.0) * Self::HEIGHT_PENALTY;
        // …and the flight a keeper ON HIS LINE would have had, which is a
        // property of the strike like everything else here. Without it the
        // expectation reads the same for a tap-in and a thirty-yarder
        // placed identically, while the live roll — which this has to
        // agree with — now separates them by most of its range.
        let settle = Self::settle(strike_distance / speed.max(0.05) / Self::FULL_STRETCH_TICKS);
        let save = ((Self::geometric_base(reach_ratio) - speed_penalty - height_penalty + settle)
            * Self::NEUTRAL_MULTIPLIER)
            .clamp(Self::MIN_SAVE, Self::MAX_SAVE);
        1.0 - save
    }

    /// How much of the geometric ceiling a shot lifted to the crossbar
    /// gives away for the reference keeper. Small next to
    /// `STRETCH_PENALTY` (0.42) — going wide beats a keeper far more
    /// often than going high.
    const HEIGHT_PENALTY: f32 = 0.10;
}

/// The shot, its keeper and the plane the save resolves on — read once,
/// carried through every phase of the adjudication.
struct ShotSave<'a> {
    target: ShotTarget,
    keeper: &'a MatchPlayer,
    goal_x: f32,
    goal_y: f32,
    #[cfg(feature = "match-logs")]
    frame_y: f32,
    frame_z: f32,
    on_frame: bool,
}

/// The keeper's fatigue-adjusted attributes, scaled to 0..1 where a term
/// reads them as shares rather than raw ratings.
struct SaveSkills {
    scaled_handling: f32,
    scaled_reflexes: f32,
    scaled_agility: f32,
    scaled_concentration: f32,
    scaled_punching: f32,
    scaled_strength: f32,
}

impl SaveSkills {
    fn read(keeper: &MatchPlayer, minute: u32) -> Self {
        // Route through `effective_skill` so a tired keeper has worse
        // reach / handling / reflexes than a fresh one. Routing minute
        // is taken from `MatchContext::total_match_time`.
        let tech_ctx = EffSkillCtx::technical(minute);
        let mental_ctx = EffSkillCtx::mental(minute);
        let expl_ctx = EffSkillCtx::explosive(minute);
        let handling = EffectiveSkill::apply(keeper, keeper.skills.goalkeeping.handling, tech_ctx);
        let reflexes = EffectiveSkill::apply(keeper, keeper.skills.goalkeeping.reflexes, tech_ctx);
        let agility = EffectiveSkill::apply(keeper, keeper.skills.physical.agility, expl_ctx);
        // Concentration acts on the catch / parry split — focused
        // keepers catch cleaner, distracted ones parry into danger.
        let concentration =
            EffectiveSkill::apply(keeper, keeper.skills.mental.concentration, mental_ctx);
        // …and the two that decide what an UNHELD ball does. `punching` had
        // no path to the save outcome at all — it reached only
        // `GoalkeeperSkillProfile::parry_control` and the punch decision in
        // `GoalkeeperPunchingState`, neither of which runs on an ordinary
        // shot — so the attribute a keeper is bought for when he cannot
        // hold anything did nothing on the shots he could not hold.
        let punching = EffectiveSkill::apply(keeper, keeper.skills.goalkeeping.punching, tech_ctx);
        let strength = EffectiveSkill::apply(keeper, keeper.skills.physical.strength, expl_ctx);
        Self {
            scaled_handling: ((handling - 1.0) / 19.0).clamp(0.0, 1.0),
            scaled_reflexes: ((reflexes - 1.0) / 19.0).clamp(0.0, 1.0),
            scaled_agility: ((agility - 1.0) / 19.0).clamp(0.0, 1.0),
            scaled_concentration: ((concentration - 1.0) / 19.0).clamp(0.0, 1.0),
            scaled_punching: ((punching - 1.0) / 19.0).clamp(0.0, 1.0),
            scaled_strength: ((strength - 1.0) / 19.0).clamp(0.0, 1.0),
        }
    }
}

/// How far off the ball is from what he can reach, and the scaled skills
/// the roll and the handling split read.
struct SaveReach {
    minute: u32,
    ready: f32,
    scaled_handling: f32,
    scaled_reflexes: f32,
    scaled_punching: f32,
    scaled_strength: f32,
    scaled_concentration: f32,
    reach: f32,
    gap: f32,
    #[cfg(feature = "match-logs")]
    base_reach: f32,
    #[cfg(feature = "match-logs")]
    lateral_error: f32,
    #[cfg(feature = "match-logs")]
    extended: bool,
    #[cfg(feature = "match-logs")]
    late: f32,
    #[cfg(feature = "match-logs")]
    depth_band: Option<usize>,
}

/// Where the ball met him: the height it must leave from, and — under the
/// diagnostic build — the gap the contact census reads.
struct SaveContact {
    z: f32,
    #[cfg(feature = "match-logs")]
    gap: f32,
    #[cfg(feature = "match-logs")]
    height: f32,
    #[cfg(feature = "match-logs")]
    along: f32,
    #[cfg(feature = "match-logs")]
    across: f32,
}

/// The handling split: what he holds, what he pushes safe, and the roll
/// that decides between them.
struct SavePlan {
    contact: SaveContact,
    #[cfg(feature = "match-logs")]
    ball_speed: f32,
    #[cfg(feature = "match-logs")]
    scaled_handling: f32,
    #[cfg(feature = "match-logs")]
    hold_difficulty: f32,
    lapsed: bool,
    outcome_roll: f32,
    p_catch: f32,
    p_safe: f32,
}

impl Ball {
    /// How far in front of him a fumbled save comes to rest.
    const FUMBLE_REACH_MIN: f32 = 16.0;
    const FUMBLE_REACH_SPAN: f32 = 20.0;
    /// How far either side of the ball's line a fumble lands.
    const FUMBLE_SCATTER: f32 = 10.0;

    /// Goalkeeper save check. Runs during shot flight: when the ball
    /// approaches the goal line and the defending keeper's body is
    /// within reach of the shot's trajectory, roll a skill-weighted
    /// save. The keeper state machine's `is_catch_successful` path
    /// timed saves to player-state ticks that didn't line up with the
    /// ball's physics step — saves fired too early or too late, and
    /// shots past the keeper cleared into the net. A physics-level
    /// save runs every ball tick with fresh ball position and commits
    /// the ball to the keeper at the moment of contact.
    /// Diagnostic switch: with `OF_SAVE_AT_LINE` set, the save resolves
    /// when the ball reaches the GOAL LINE again, as it did before the
    /// contact point was moved onto the keeper.
    ///
    /// The A/B control for that change. It moves which of the two layered
    /// save paths adjudicates a shot — the physics roll or the keeper state
    /// machine's own catch — and therefore the population save rate, so
    /// "what did this cost?" cannot be answered by reading the diff. Same
    /// pattern and purpose as `OF_SHAPE_OFF` / `OF_KEEPER_SERVO`; read once
    /// per process. Debug infrastructure — do not remove.
    fn save_at_line() -> bool {
        static AT_LINE: OnceLock<bool> = OnceLock::new();
        *AT_LINE.get_or_init(|| var("OF_SAVE_AT_LINE").is_ok())
    }

    /// Diagnostic switch: with `OF_SAVE_BEATEN` set, a keeper the ball has
    /// already gone past gets his old second adjudication at the goal line.
    ///
    /// The A/B control for that removal. It decides whether a shot that has
    /// beaten the keeper can still be saved, so it moves the population save
    /// rate and "what did this cost?" cannot be answered by reading the
    /// diff. Same pattern and purpose as [`Self::save_at_line`]. Debug
    /// infrastructure — do not remove.
    fn save_when_beaten() -> bool {
        static BEATEN: OnceLock<bool> = OnceLock::new();
        *BEATEN.get_or_init(|| var("OF_SAVE_BEATEN").is_ok())
    }

    /// Where the ball is projected to cross `goal_x`, as `(y, z)`.
    ///
    /// The real thing: [`Ball::ballistic_crossing`] integrates the same
    /// drag-then-gravity-then-step sequence the physics runs, so this and
    /// the flight cannot drift apart. It replaced a closed-form
    /// extrapolation of the ball's current state, which is exact on the
    /// lateral axis (drag is isotropic, so `vy/vx` survives it) and biased
    /// high on the vertical one.
    ///
    /// **This is the TRUTH of the shot**, and the distinction matters:
    /// `ShotTarget::goal_line_y` is what the keeper BELIEVES, and is
    /// deliberately wrong. Anything asking "was he actually in the way"
    /// must read this; anything asking "where is he going" must read his
    /// belief. See `try_save_shot`.
    ///
    /// Falls back to the ball's current position when it is not travelling
    /// toward that line, because then there is no crossing to project.
    pub(crate) fn projected_crossing(&self, goal_x: f32) -> (f32, f32) {
        if Self::save_at_line() {
            return (self.position.y, self.position.z);
        }
        match Ball::ballistic_crossing(self.position, self.velocity, self.spin, goal_x) {
            Some((y, z, _)) => (y, z),
            None => (self.position.y, self.position.z),
        }
    }

    /// Is the cached shot, on the ball's present flight, on frame at the
    /// goal it was struck at? See [`GoalFrame::holds`].
    pub(crate) fn shot_on_frame(&self, goals: &GoalPosition) -> bool {
        self.cached_shot_target.is_some_and(|target| {
            let goal = match target.defending_side {
                PlayerSide::Left => goals.left,
                PlayerSide::Right => goals.right,
            };
            let (y, z) = self.projected_crossing(goal.x);
            GoalFrame::holds(y - goal.y, z)
        })
    }

    /// **A touch he could not stop it with.** It carries on, slower and
    /// turned a little away from his hand. Whether the touch kept it out is
    /// where it now goes: off the frame it was a save, credited as one when
    /// the shot was `on_frame` before he touched it; on it, it is still a
    /// beaten shot on its way in.
    fn deflect_off(
        &mut self,
        keeper: &MatchPlayer,
        goal_x: f32,
        goal_y: f32,
        on_frame: bool,
        context: &MatchContext,
    ) {
        let pace = SaveModel::DEFLECTED_PACE.0
            + context.rng.unit_f32() * (SaveModel::DEFLECTED_PACE.1 - SaveModel::DEFLECTED_PACE.0);
        let flat = Vector3::new(self.velocity.x, self.velocity.y, 0.0);
        let speed = flat.norm();
        let away = (self.position.y - keeper.position.y).signum();
        let turn = Vector3::new(
            0.0,
            away * speed * SaveModel::DEFLECT_TURN * context.rng.unit_f32(),
            0.0,
        );
        let turned = (flat + turn).try_normalize(1e-6).unwrap_or(flat) * speed * pace;
        self.keeper_contact(keeper.id, KeeperResult::Tip);
        self.velocity = Vector3::new(turned.x, turned.y, self.velocity.z * pace);
        let tick = self.current_tick_cached;
        self.record_touch(keeper.id, keeper.team_id, tick, false);
        #[cfg(feature = "match-logs")]
        KeeperCensus::note_physics(SaveSettlement::Deflected);
        let (y, z) = self.projected_crossing(goal_x);
        if GoalFrame::holds(y - goal_y, z) {
            return;
        }
        if let Some(shooter_id) = self.previous_owner {
            self.pending_save_credit = Some((keeper.id, shooter_id));
            self.pending_save_on_frame = on_frame;
            self.pending_save_spot_kick = self
                .phase_origin
                .as_ref()
                .is_some_and(|o| o.restart == PassOriginRestart::Penalty && o.only_taker);
            #[cfg(feature = "match-logs")]
            save_accounting_stats::PENDING_STAGED.fetch_add(1, Ordering::Relaxed);
        }
        self.cached_shot_target = None;
    }

    pub fn try_save_shot(
        &mut self,
        context: &MatchContext,
        players: &[MatchPlayer],
        events: &mut EventCollection,
    ) {
        let Some(save) = self.shot_save_window(context, players) else {
            return;
        };
        let Some(reach) = self.shot_save_reach(context, &save) else {
            // A reach test can fail on the approach and succeed as his
            // shoulder reaches the plane. Only settle a miss once the
            // ball has passed, before any second attempt can start.
            if (self.position.x - save.keeper.position.x) * self.velocity.x >= 0.0
                && save.keeper.keeper_motion.and_then(|m| m.action).is_some()
            {
                if let Some(t) = &mut self.cached_shot_target {
                    t.save_rolled = true;
                }
                self.keeper_contact(save.keeper.id, KeeperResult::Miss);
            }
            return;
        };
        let Some(ball_speed) = self.roll_save(context, &save, &reach) else {
            return;
        };
        let Some(plan) = self.save_handling_plan(context, &save, &reach, ball_speed, events) else {
            return;
        };
        let tick = self.stage_save_credit(&save);
        if plan.outcome_roll < plan.p_catch {
            self.save_hold(&save, &plan, tick, events);
            return;
        }
        if plan.outcome_roll < plan.p_safe {
            self.save_parry(context, players, &save, &plan, tick);
            return;
        }
        self.save_spill(context, players, &save, &plan, tick, events);
    }

    /// The shot, the keeper and the plane the save resolves on — everything
    /// the reach roll needs before it can price anything.
    fn shot_save_window<'p>(
        &mut self,
        context: &MatchContext,
        players: &'p [MatchPlayer],
    ) -> Option<ShotSave<'p>> {
        let (target, keeper, goal_x, goal_y) = self.shot_save_target(context, players)?;
        self.shot_save_plane(target, keeper, goal_x)?;
        self.shot_save_frame(target, keeper, goal_x, goal_y)
    }

    /// The cached shot, the defending keeper, and which goal he defends.
    fn shot_save_target<'p>(
        &mut self,
        context: &MatchContext,
        players: &'p [MatchPlayer],
    ) -> Option<(ShotTarget, &'p MatchPlayer, f32, f32)> {
        let shot_target = self.cached_shot_target?;
        if self.current_owner.is_some() || self.flags.in_flight_state == 0 {
            return None;
        }

        let (goal_x, goal_y) = match shot_target.defending_side {
            PlayerSide::Left => (context.goal_positions.left.x, context.goal_positions.left.y),
            PlayerSide::Right => (
                context.goal_positions.right.x,
                context.goal_positions.right.y,
            ),
        };

        // Find the defending keeper. Read BEFORE the arrival window,
        // because he is what the window is measured against — see
        // `save_plane_x` below.
        // …not one lying injured, who saves nothing: whatever he stops he stops
        // by being hit where he lies, which is `KeeperBody`'s.
        let keeper = players.iter().find(|p| {
            p.side == Some(shot_target.defending_side)
                && p.tactical_position.current_position.position_group()
                    == PlayerFieldPositionGroup::Goalkeeper
                && !p.off_pitch
                && p.can_play_ball()
        })?;

        // Reject balls that have already crossed the goal line. Using
        // `.abs()` below meant a shot 2u behind the goal at goal_y+15
        // still satisfied "close to goal line" and "moving toward goal"
        // and got saved out of thin air — the visible bug: ball flies
        // past the goal, then teleports into the keeper's hands. Once
        // the ball is past the line (goal or goal kick, depending on Y),
        // the shot is over.
        let past_goal_line = match shot_target.defending_side {
            PlayerSide::Left => self.position.x < goal_x,
            PlayerSide::Right => self.position.x > goal_x,
        };
        if past_goal_line {
            #[cfg(feature = "match-logs")]
            save_accounting_stats::SAVE_TICKS_PAST_GOAL_LINE.fetch_add(1, Ordering::Relaxed);
            self.cached_shot_target = None;
            return None;
        }
        Some((shot_target, keeper, goal_x, goal_y))
    }

    /// **The save resolves where the KEEPER is, not where the goal is.**
    ///
    /// This window used to be measured against the goal line, and that is
    /// the wrong plane for every keeper who is not standing on it. The reach
    /// model (`SaveModel::wedge`) correctly prices a keeper off his line as
    /// covering a WEDGE — he is between the ball and the goal, so the same
    /// dive covers more of the mouth — but the resolution then waited for
    /// the ball to reach the LINE, several ticks after it had already gone
    /// past him. Measured over 40 matches (`SaveContactDiag`), the point the
    /// ball turned at sat a mean **3.5 m from the man credited with turning
    /// it, 2.2 m of it along the goal-to-goal axis**, and **half of all shot
    /// resolutions had nobody within 2.5 m at all**. On screen that is a ball
    /// bouncing off empty space on the goal line and flying back out to a
    /// follow-up shot, which is exactly how it was reported.
    ///
    /// The plane is his, clamped so it is never behind the goal line.
    ///
    /// **And it STAYS his once the ball is past him.** It used to fall back
    /// to the goal LINE for a keeper the ball had already gone by, on the
    /// reading that the line is his last chance. It is not a chance at all —
    /// he is behind the ball — and what the fallback actually bought was a
    /// second adjudication metres up the pitch from him. The reach test
    /// below returns WITHOUT latching `save_rolled` (deliberately: it is a
    /// positioning outcome, not a roll), so a shot that beat him at his own
    /// plane had the window re-open at the goal line and got rolled again,
    /// this time with his position — which has moved since — feeding
    /// `wedge`. When that second roll came off, the catch branch wrote the
    /// ball onto his coordinate, and a ball a metre from crossing the line
    /// teleported four and a half metres BACKWARDS into his gloves. That is
    /// the reported bug, verbatim: *"it flies through his hands and into the
    /// goal, and then instantly flips back into the goalkeeper's hands."*
    /// Measured off recorded matches: 114 of them in 3 000 goal clips, up to
    /// 4.7 m of pull-back, 27 of them beyond 3 m.
    ///
    /// Measuring against his own plane bounds it without a tolerance
    /// constant. The arrival window below is ±2.5 ticks of flight wide and
    /// centred on HIM, so the ball can be at most a couple of ticks past him
    /// when the roll fires — a trailing hand, which is real — and once it is
    /// beyond that the window closes and stays closed.
    fn shot_save_plane(
        &self,
        target: ShotTarget,
        keeper: &MatchPlayer,
        goal_x: f32,
    ) -> Option<f32> {
        let keeper_plane = match target.defending_side {
            PlayerSide::Left => keeper.position.x.max(goal_x),
            PlayerSide::Right => keeper.position.x.min(goal_x),
        };
        let beaten = (keeper_plane - self.position.x) * (goal_x - self.position.x).signum() <= 0.0;
        let save_plane_x = if Self::save_at_line() || (beaten && Self::save_when_beaten()) {
            goal_x
        } else {
            keeper_plane
        };

        let dist_to_plane = (self.position.x - save_plane_x).abs();
        let ball_vx = self.velocity.x.abs().max(0.5);
        if dist_to_plane > ball_vx * 2.5 {
            #[cfg(feature = "match-logs")]
            save_accounting_stats::SAVE_TICKS_OUT_OF_REACH.fetch_add(1, Ordering::Relaxed);
            return None;
        }
        Some(save_plane_x)
    }

    /// The ball has reached him. Anything off the frame is a MISS, and the
    /// shot is over — retire it.
    ///
    /// Retiring matters as much as not saving it. `cached_shot_target` is
    /// what `gk_clearing_shot` reads to decide that a keeper who has just
    /// gathered the ball made a save, and it credits the shooter an on-target
    /// shot at the same time. Leaving the cache armed on a miss meant every
    /// skied or wide shot the keeper subsequently collected — which is most
    /// of them, since the restart is his goal kick — was booked as a save on
    /// target.
    ///
    /// That is why the on-target rate would not respond to the aim model:
    /// forcing 8 percentage points more shots off the frame moved the
    /// measured rate by ~2, because the misses were being credited anyway.
    /// The over-the-bar test in particular used to sit ABOVE the
    /// arrival-window check and return without clearing, so it fired
    /// mid-flight on any shot whose apex cleared 2.8 m and left the cache
    /// armed for the rest of the flight.
    ///
    /// Measured at the projected CROSSING rather than at the ball's current
    /// position. The two are the same thing when the keeper is on his line —
    /// which is the case the whole save model was calibrated on, so this is
    /// bit-identical there — and they part company by exactly the distance
    /// the window above now opens early. Reading the ball's live position
    /// instead would let a shot that is on-frame two metres out but climbing
    /// over the bar reach the save roll, which is not a change to when a
    /// save happens but a change to what counts as a shot on target.
    fn shot_save_frame<'p>(
        &mut self,
        target: ShotTarget,
        keeper: &'p MatchPlayer,
        goal_x: f32,
        goal_y: f32,
    ) -> Option<ShotSave<'p>> {
        let (frame_y, frame_z) = self.projected_crossing(goal_x);
        // Does the keeper's own idea of the arrival height — the strike-time
        // arc every one of his height decisions reads — agree with the ball?
        // See `ShotHeightDiag`.
        #[cfg(feature = "match-logs")]
        ShotHeightDiag::note(target.goal_line_z, frame_z, GOAL_HEIGHT);
        let off_frame_high = frame_z > 2.8;
        let off_frame_wide = (frame_y - goal_y).abs() > GOAL_WIDTH + 1.0;
        if off_frame_high || off_frame_wide {
            #[cfg(feature = "match-logs")]
            if FrameTrace::captures_misses() {
                FrameTrace::open(format!(
                    "MISS {} crossing y={:+.1}u past the post, z={:.2} m; gk at gap {:.1}u ({:.2} m)",
                    if off_frame_wide { "WIDE" } else { "OVER" },
                    (frame_y - goal_y).abs() - GOAL_WIDTH,
                    frame_z,
                    (keeper.position.x - self.position.x)
                        .hypot(keeper.position.y - self.position.y),
                    (keeper.position.x - self.position.x)
                        .hypot(keeper.position.y - self.position.y)
                        * 0.125,
                ));
            }
            self.cached_shot_target = None;
            return None;
        }
        // Inside that envelope he still goes for it, but only a ball that
        // would have gone in is a shot on target and a save.
        let on_frame = GoalFrame::holds(frame_y - goal_y, frame_z);

        // One shot, one roll — see `ShotTarget::save_rolled`.
        if target.save_rolled {
            return None;
        }
        #[cfg(feature = "match-logs")]
        save_accounting_stats::SAVE_TICKS_REACHED.fetch_add(1, Ordering::Relaxed);

        // Ball must still be traveling toward that goal line.
        let moving_toward_goal = match target.defending_side {
            PlayerSide::Left => self.velocity.x < -0.2,
            PlayerSide::Right => self.velocity.x > 0.2,
        };
        if !moving_toward_goal {
            return None;
        }

        // Frame test already applied above, where a miss also retires
        // the shot. The keeper was resolved at the top, because the
        // arrival window is measured against him.
        Some(ShotSave {
            target,
            keeper,
            goal_x,
            goal_y,
            #[cfg(feature = "match-logs")]
            frame_y,
            frame_z,
            on_frame,
        })
    }

    /// What the keeper can physically reach, and how far off it the ball is
    /// when it gets to him.
    fn shot_save_reach(
        &mut self,
        context: &MatchContext,
        save: &ShotSave<'_>,
    ) -> Option<SaveReach> {
        let minute = sc::minute_from_ms(context.total_match_time);
        if !KeeperBody::reaches_shot(save.keeper, self.position, self.velocity) {
            return None;
        }
        let skills = SaveSkills::read(save.keeper, minute);
        let base_reach = Self::save_base_reach(&skills);

        // His posture at contact. A keeper committed to a guessed dive is
        // already flying along his line; one on the floor has no dive left
        // in him at all, and nothing higher than a man lying down can get a
        // glove to. Either way he has his spread and no more.
        let grounded = save.keeper.state == PlayerState::Goalkeeper(GoalkeeperState::GettingUp);
        let extended = save.keeper.dive_aim.is_some() || grounded;
        let profile = GoalkeeperSkillProfile::from_player(
            save.keeper,
            &GoalkeeperSkillInputs {
                minute,
                condition_pct: (save.keeper.player_attributes.condition as f32 / 10_000.0)
                    .clamp(0.0, 1.0),
            },
        );
        // Still moving as it was struck: the reaction he gave away is time
        // he does not have to stretch.
        let reaction = KeeperShotReaction::reaction_ticks(&profile);
        let late = reaction * KeeperShotReaction::moving_penalty(save.keeper);
        let seen =
            KeeperShotReaction::seen_ticks(&save.target, self.position, self.velocity.norm());
        let (lateral_error, reach) = SaveModel::contact(
            save.target.seen_from,
            self.velocity.norm(),
            save.keeper.position,
            base_reach,
            self.position.y,
            extended,
            late,
        );
        let reach = if grounded && self.position.z > KeeperBody::HANDS_LYING {
            0.0
        } else {
            reach
        };
        // …and how high it is: a ball above his hands or below his shins
        // costs gap as well as its width, priced as the dive decision prices
        // it (`SaveModel::climb_gap`) but read off where the ball is as it
        // reaches him. On the floor the cap above is the whole of it.
        let climb = if grounded {
            0.0
        } else {
            SaveModel::climb_gap(self.position.z, SaveModel::set_ceiling(&profile))
        };
        let gap = lateral_error.hypot(climb);
        let reach = SaveReach {
            minute,
            ready: seen / (reaction + late),
            scaled_handling: skills.scaled_handling,
            scaled_reflexes: skills.scaled_reflexes,
            scaled_punching: skills.scaled_punching,
            scaled_strength: skills.scaled_strength,
            scaled_concentration: skills.scaled_concentration,
            reach,
            gap,
            #[cfg(feature = "match-logs")]
            base_reach,
            #[cfg(feature = "match-logs")]
            lateral_error,
            #[cfg(feature = "match-logs")]
            extended,
            #[cfg(feature = "match-logs")]
            late,
            #[cfg(feature = "match-logs")]
            depth_band: None,
        };
        #[cfg(feature = "match-logs")]
        let reach = SaveReach {
            depth_band: self.note_save_contact_census(save, &reach),
            ..reach
        };
        if gap > reach.reach {
            // He was not there to be beaten. Counted separately from the
            // saves he loses on the roll — this is a POSITIONING outcome,
            // and lumping the two together is what let the keeper's
            // whereabouts during the build-up go unmeasured. See
            // `KeeperGuardDiag`.
            #[cfg(feature = "match-logs")]
            {
                KeeperGuardDiag::note(10);
                KeeperGuardDiag::add(11, (lateral_error * 100.0) as u64);
                KeeperCensus::note_beyond_reach();
            }
            return None;
        }
        #[cfg(feature = "match-logs")]
        KeeperGuardDiag::note(12);
        Some(reach)
    }

    /// **How much of the GOAL his reach is worth.** See `SaveModel::wedge`:
    /// measuring the gap flat at the goal line charged him for every metre he
    /// came to narrow the angle. Identical to the old test for a keeper on
    /// his line.
    ///
    /// # Scored against the ball, not against his read
    ///
    /// This used to pass `shot_target.goal_line_y`, and that number is the
    /// keeper's BELIEF: it carries `KEEPER_PLACEMENT_READ`'s jitter, the 35%
    /// of the curl he does not read, and — on a deflection — the whole
    /// pre-deflection line. All three exist so that placement, curl and
    /// deflection beat a keeper, and all three are supposed to beat him by
    /// putting his BODY in the wrong place. Feeding the same number to the
    /// adjudication made them beat him by decree instead, and the two are not
    /// the same thing.
    ///
    /// Measured over 250 matches before this changed: the number the save was
    /// scored against sat a mean **1.94 m** from the ball's real crossing;
    /// **37.7%** of on-frame arrivals were declared beyond his reach against
    /// **20.0%** on the truth, so **19.6% of every shot on target was a shot
    /// he was physically in range of that got no save roll at all**; and of
    /// the **half** of all arrivals that passed within a metre of him,
    /// **15.4%** were adjudicated as having beaten him. On screen that is a
    /// ball going straight past a keeper who does not react — reported as "he
    /// dives the wrong way" and "he doesn't save long shots", and invisible
    /// to every save counter in the harness because the keeper's steering and
    /// the scorer shared the mistake.
    ///
    /// The ball's own position is what it is priced against, through
    /// [`SaveModel::contact`] rather than `wedge`: the same test for a
    /// straight ball — the projection divides out of the ratio — and the
    /// honest one for a bending shot, which by the time this runs has already
    /// passed him. See its note.
    ///
    /// The off-frame test two blocks up reads the same live ballistics
    /// (`projected_crossing`), so a shot can no longer be "on frame" by one
    /// number and adjudicated by another two metres away.
    ///
    /// ⚠ The DECISION sites stay on the belief, deliberately:
    /// `KeeperShotDive::should_launch`, `KeeperShotReaction::crossing_y` and
    /// `crossing_at` all read `goal_line_y`, because a keeper commits on what
    /// he has read. Only the question "was he in the way" reads the ball.
    ///
    /// The population save rate this moved was re-derived into `base_reach`
    /// and the close-range band — see their notes.
    fn save_base_reach(skills: &SaveSkills) -> f32 {
        // Diving reach in game units. Field is 840u = 105m, so 1u = 0.126m
        // (half-goal 29u = 3.66m matches real 3.66m). Every keeper, even a
        // youth-level one, can physically dive across most of the goal
        // — skill determines whether they *catch* the ball, not whether
        // they can reach it. The previous 10u floor made corner shots
        // literally unreachable for weak keepers, so blowouts in youth
        // leagues (hnd=1, ref=1) pushed matches to 10+ goals. New reach:
        //   skills 1   → 20u (2.5m, two thirds of the way to the post)
        //   skills 10  → 26u (3.2m, covers most of the goal)
        //   skills 20  → 32u (4.0m, elite full-stretch — beyond the post)
        //
        // Intercept 20 → 23 on 2026-08-20, half of the re-derivation the
        // removal of the beaten-keeper adjudication forced. The other half
        // was the close-range band, now [`KeeperSpread::SPREAD`]. The
        // SLOPE is untouched: the spread between the worst keeper alive and
        // the best is still 12u, so nothing about the keeper-quality axis
        // moves.
        //
        // ── …AND THE REACH IS MEASURED AGAINST THIS MATCH ──────────────
        //
        // `SaveModel::skill_multiplier` was rewritten as a CONTEST for
        // exactly one reason, and its own note states it: "squads scale
        // with the division, so an absolute bar makes a lower-division
        // keeper worse without making the strikers he faces any less
        // dangerous". The geometry was left absolute, and it carries the
        // same bias — the half-goal is a fixed 29u whatever league you
        // are in, so a reach that grows with the keeper's own attributes
        // covers a steadily larger share of it as everyone improves.
        //
        // Measured, `dev_match levels 300 4 20 2`, equal squads: saves
        // per shot on target ran **56.6% at level 4 to 70.7% at level
        // 18**, against a real ~68% at every level of every pyramid — and
        // the contest multiplier was already flat across that whole
        // sweep, so what remained was the geometry.
        //
        // The squads are measured against the goalkeeping standard of the
        // match at kickoff (`MatchStandard::measure`), so the 23/8/4
        // numbers above are untouched where they were fitted; within a
        // division the agile keeper still reaches further than the
        // heavy-legged one.
        // Intercept 23 → 20 on 2026-08-24, half of the re-derivation the
        // move onto the ball's real crossing forced. The other half is
        // the close-range band, now [`KeeperSpread::SPREAD`]. The SLOPE
        // is untouched again: the spread between the worst keeper alive
        // and the best is still 12 u, so nothing about the keeper-quality
        // axis moves.
        20.0 + skills.scaled_agility * 8.0 + skills.scaled_reflexes * 4.0
    }

    /// One roll for the shot: the only save adjudication, latched before it
    /// is taken.
    fn roll_save(
        &mut self,
        context: &MatchContext,
        save: &ShotSave<'_>,
        reach: &SaveReach,
    ) -> Option<f32> {
        // **No hands outside his area.** A catch, a parry and a tip are all
        // made with the hands; out there he can put only his body in the
        // way, and that contact is `KeeperBody`'s, not a save. The Laws test
        // the ball; this tests him, and the two differ only for a keeper
        // standing on the edge of his area with the ball inside it.
        let area = context.penalty_area(save.keeper.side == Some(PlayerSide::Left));
        if !self.legal_keeper_contact(save.keeper, context)
            || !((area.min.x..=area.max.x).contains(&save.keeper.position.x)
                && (area.min.y..=area.max.y).contains(&save.keeper.position.y))
        {
            if let Some(t) = self.cached_shot_target.as_mut() {
                t.save_rolled = true;
            }
            #[cfg(feature = "match-logs")]
            KeeperCensus::note_physics(SaveSettlement::Beaten);
            return None;
        }

        // Base save chance: 1.12 for a ball at him, 0.70 at full stretch
        // (`SaveModel::geometric_base`), before pace and skill take their share.
        let reach_ratio = (reach.gap / reach.reach).clamp(0.0, 1.0);

        // Shot-speed penalty — elite shots beat keepers more often. Shared
        // with the post-shot expectation so the two cannot drift apart;
        // see `SaveModel::speed_penalty` for why the old inline form was
        // returning ~0.01 for every shot in the game.
        let ball_speed = self.velocity.norm();
        #[cfg(feature = "match-logs")]
        {
            KeeperActionDiag::note(9);
            KeeperActionDiag::add(10, (ball_speed * 100.0).max(0.0) as u64);
        }
        let speed_penalty = SaveModel::speed_penalty(ball_speed, reach.scaled_reflexes);

        // Keeper quality. The composite blend (`gk_shot_stopping`) feeds
        // reflexes, handling, agility, positioning, concentration,
        // anticipation and one_on_ones through `effective_skill`, so a
        // tired keeper late in the match plays worse.
        let skill = sc::gk_shot_stopping(save.keeper, reach.minute);
        // Per-SHOT save probability (single roll — see `save_rolled`).
        // The curve lives on `SaveModel` so it can be pinned by test.
        //
        // History worth keeping: this slope has been flattened twice to
        // buy level-to-level save% parity, ending at `0.667 + 0.032·skill`
        // — a 4.8%-wide band between the worst keeper alive and the best.
        // That does hold ~67% at every level, but only by making keeper
        // ability irrelevant: a 17-year-old debutant saved shots like an
        // international and rated like one. Parity has to come from shot
        // quality scaling with the shooters (placement feeds `reach_ratio`,
        // power feeds `speed_penalty` — both already do), not from
        // deleting the axis. Restored to a real spread; the population
        // mean is unchanged because mean skill lands mid-band.
        //
        // NB the save path is LAYERED: this roll compounds with the GK
        // state machine's own `GkProfile::save_probability` sigmoid
        // (goalkeeper_skill.rs, deliberately compressed to steepness
        // 1.40). Keeper quality is restored at THIS boundary only —
        // cranking both is what caused the oscillation the comment
        // history in both files records.
        //
        // Environment shifts keeper handling — heavy rain spills more,
        // wind on cross-claims has a subtler effect (the keeper still
        // sets feet under a regular shot).
        let env_handling_delta = context.conditions.goalkeeper_handling;
        let save_prob = SaveModel::save_probability(
            reach_ratio,
            speed_penalty,
            // …and how long he had to read it. The reach term saturates
            // at a full stretch and cannot tell an 11 m strike from a
            // 30 m one; see [`SaveModel::settle`].
            SaveModel::contact_settle(
                SaveModel::settle_from_strike(
                    save.target.seen_from,
                    ball_speed,
                    Vector3::new(save.goal_x, save.goal_y, 0.0),
                ),
                reach.ready,
            ),
            skill,
            save.target.shooter_threat,
            env_handling_delta,
        );

        // Latch BEFORE rolling: whatever this roll decides is final for
        // this shot, so a beaten keeper doesn't get a second chance on
        // the next tick of the same flight.
        if let Some(t) = self.cached_shot_target.as_mut() {
            t.save_rolled = true;
        }

        #[cfg(feature = "match-logs")]
        save_accounting_stats::SAVE_PHYSICS_FIRED.fetch_add(1, Ordering::Relaxed);

        if context.rng.unit_f32() >= save_prob {
            // Beaten — but a ball he was in range of may still take a touch
            // off him on its way past.
            if context.rng.unit_f32() < SaveModel::DEFLECT_SHARE * (1.0 - reach_ratio) {
                self.deflect_off(
                    save.keeper,
                    save.goal_x,
                    save.goal_y,
                    save.on_frame,
                    context,
                );
                return None;
            }
            #[cfg(feature = "match-logs")]
            KeeperCensus::note_physics(SaveSettlement::Beaten);
            self.keeper_contact(save.keeper.id, KeeperResult::Miss);
            return None; // Keeper beaten — shot goes on.
        }
        #[cfg(feature = "match-logs")]
        save_accounting_stats::SAVE_PHYSICS_PASSED.fetch_add(1, Ordering::Relaxed);
        #[cfg(feature = "match-logs")]
        {
            #[cfg(feature = "match-logs")]
            use crate::mid_run_diag::{KeeperQualityDiag as Q, KeeperRangeDiag as R};
            let strike = (save.target.struck_from
                - Vector3::new(save.goal_x, save.goal_y, save.target.struck_from.z))
            .magnitude();
            R::note(R::band(strike), 4);
            Q::note(Q::band(skill), 3);
            KeeperDepthDiag::note(reach.depth_band.unwrap_or(usize::MAX), 5);
        }
        Some(ball_speed)
    }

    /// **What he DOES with the save, and HANDLING is what decides it.**
    ///
    /// Held, tipped round the post, or spilled back into the six-yard box:
    /// three endings a viewer can tell apart, and the only three that say
    /// whether the man in goal has a pair of hands. This used to be two
    /// additive sums with clamps —
    ///
    ///   catch  = (0.12 + handling·0.26 + positioning·0.10 + …
    ///             − power·0.18 − stretch·0.18).clamp(0.04, 0.62)
    ///   safe   = (0.20 + reflexes·0.10 + handling·0.07 + …).clamp(0.12, 0.52)
    ///
    /// — and both halves of that were wrong in the same way.
    ///
    /// **The clamp-floor ratchet.** An additive skill term inside a floored
    /// expression is RECTIFIED: on a hard shot taken at full stretch the sum
    /// went negative and every keeper alive landed on the 0.04 floor
    /// together, so exactly where handling should matter most it did not
    /// enter at all. The project rule is that a skill term into a floored
    /// expression must be multiplicative; see the corner `att_win` note in
    /// the skill audit.
    ///
    /// **And the population was wrong.** Measured over 300 matches at
    /// `SQUAD_SPREAD=3`: the WORST handler in the game held 22% of his saves
    /// and spilled 45% of them back into danger, the best held 36% and
    /// spilled 27%. Real keepers hold the majority of what they save and put
    /// almost none of it back into the six-yard box.
    ///
    /// Rebuilt as a difficulty and a multiplier, the shape the rest of this
    /// file uses. `hold_difficulty` is the pace on it and how far out on the
    /// edge of his reach he took it — both already signed against an
    /// ordinary strike. `hands` is CENTRED on the measured population mean of
    /// the same scaled value the term reads, so a median keeper multiplies by
    /// exactly 1.0 and the calibrated split is untouched while the band opens
    /// around it.
    fn save_handling_plan(
        &mut self,
        context: &MatchContext,
        save: &ShotSave<'_>,
        reach: &SaveReach,
        ball_speed: f32,
        events: &mut EventCollection,
    ) -> Option<SavePlan> {
        let shot_power_norm = SaveModel::strike_power(ball_speed);
        let reach_stretch = (reach.gap / reach.reach).clamp(0.0, 1.0);
        // **What he DOES with the save, and HANDLING is what decides it.**
        //
        // Held, tipped round the post, or spilled back into the six-yard
        // box: three endings a viewer can tell apart, and the only three
        // that say whether the man in goal has a pair of hands. This used
        // to be two additive sums with clamps —
        //
        //   catch  = (0.12 + handling·0.26 + positioning·0.10 + …
        //             − power·0.18 − stretch·0.18).clamp(0.04, 0.62)
        //   safe   = (0.20 + reflexes·0.10 + handling·0.07 + …).clamp(0.12, 0.52)
        //
        // — and both halves of that were wrong in the same way.
        //
        // **The clamp-floor ratchet.** An additive skill term inside a
        // floored expression is RECTIFIED: on a hard shot taken at full
        // stretch the sum went negative and every keeper alive landed on
        // the 0.04 floor together, so exactly where handling should matter
        // most it did not enter at all. The project rule is that a skill
        // term into a floored expression must be multiplicative; see the
        // corner `att_win` note in the skill audit.
        //
        // **And the population was wrong.** Measured over 300 matches at
        // `SQUAD_SPREAD=3`: the WORST handler in the game held 22% of his
        // saves and spilled 45% of them back into danger, the best held
        // 36% and spilled 27%. Real keepers hold the majority of what they
        // save and put almost none of it back into the six-yard box.
        //
        // Rebuilt as a difficulty and a multiplier, the shape the rest of
        // this file uses. `hold_difficulty` is the pace on it and how far
        // out on the edge of his reach he took it — both already signed
        // against an ordinary strike. `hands` is CENTRED on the measured
        // population mean of the same scaled value the term reads, so a
        // median keeper multiplies by exactly 1.0 and the calibrated split
        // is untouched while the band opens around it.
        let hold_difficulty = (shot_power_norm * 0.55 + reach_stretch * 0.45).clamp(0.0, 1.0);
        let hands = (1.0
            + (reach.scaled_handling - SaveModel::POPULATION_HANDLING) * SaveModel::HANDS_SPREAD
            + (reach.scaled_concentration - 0.5) * 0.24)
            .max(0.0);
        // A long shot skidding off a wet surface is the one he spills.
        let skid = if (save.target.struck_from - Vector3::new(save.goal_x, save.goal_y, 0.0)).norm()
            > SaveModel::LONG_RANGE
        {
            1.0 - context.conditions.long_shot_rebound_chance
        } else {
            1.0
        };
        // His head: how much he dares hold, and whether this one slips.
        // The lapse draw is taken whatever the switch says, so the seeded
        // stream stays aligned between the A/B arms.
        let psych = context.psychology.get(save.keeper.id);
        let appetite = psych.map_or(0.0, Psychology::keeper_appetite);
        let lapsed = context.rng.unit_f32()
            < ActionLapse::probability(LapseFamily::Save, save.keeper, psych);
        let howled = context.rng.unit_f32() < ActionLapse::HOWLER_SHARE;
        // The one he should have saved and did not: the shot goes on,
        // through him, and the error is his.
        if lapsed && howled {
            #[cfg(feature = "match-logs")]
            KeeperCensus::note_physics(SaveSettlement::Howler);
            self.keeper_contact(save.keeper.id, KeeperResult::Miss);
            events.add_player_event(PlayerEvent::Howler(save.keeper.id));
            return None;
        }
        let catch_prob = (SaveModel::HOLD_BASE
            * (1.0 - hold_difficulty * SaveModel::HOLD_DIFFICULTY)
            * hands
            * skid
            * KeeperAppetite::hold_share(appetite))
        .clamp(0.05, 0.95);
        // Of the ones he cannot hold, the share he still puts somewhere
        // safe — round the post, or wide of it — rather than back off his
        // palms into the danger area. Expressed as a SHARE of the ones he
        // does not hold, so the three outcomes are a genuine decomposition
        // and improving his hands cannot quietly increase the spills.
        // PUNCHING leads it, and that is the point: getting a ball he
        // cannot catch AWAY from goal is a strength-and-technique job, not
        // a reflex one. Handling still carries a share — a keeper with a
        // pair of hands steers a parry rather than being hit by it — and
        // strength decides whether it clears the six-yard box at all.
        // Multiplicative and centred, for the same reason `hands` is.
        let safe_share = (SaveModel::SAFE_SHARE
            * (1.0
                + (reach.scaled_punching - SaveModel::POPULATION_HANDLING) * 0.55
                + (reach.scaled_handling - SaveModel::POPULATION_HANDLING) * 0.35
                + (reach.scaled_strength - 0.5) * 0.20
                + (reach.scaled_reflexes - 0.5) * 0.20))
            .clamp(0.15, 0.95);
        let safe_parry_prob = (1.0 - catch_prob) * safe_share;

        let outcome_roll = context.rng.unit_f32();
        // A lapse is the save he should have held or pushed clear and
        // spilled instead — into his own six-yard box, charged to him.
        let (p_catch, p_safe) = if lapsed {
            (0.0, 0.0)
        } else {
            (catch_prob, (catch_prob + safe_parry_prob).min(0.92))
        };

        // How far the point the ball is about to turn at is from the only
        // man who could have turned it. See `SaveContactDiag`.
        #[cfg(feature = "match-logs")]
        let d = self.position - save.keeper.position;
        let contact = SaveContact {
            // The height the contact happened at, kept. This used to be
            // `self.position.z = 0.0` for every outcome, which put a shot
            // saved at head height on the grass on the frame it was saved —
            // the ball dropped a metre and a half in one tick with nothing
            // to explain it. A keeper's hands are where the ball is, and
            // where the ball goes next is decided per outcome below.
            z: self.position.z,
            // 8 units to the metre — the vertical axis is metric, the two
            // horizontal ones are the 0.125 m grid.
            #[cfg(feature = "match-logs")]
            gap: (d.x * d.x + d.y * d.y + (d.z * 8.0) * (d.z * 8.0)).sqrt(),
            #[cfg(feature = "match-logs")]
            height: self.position.z,
            #[cfg(feature = "match-logs")]
            along: d.x,
            #[cfg(feature = "match-logs")]
            across: d.y,
        };
        Some(SavePlan {
            contact,
            #[cfg(feature = "match-logs")]
            ball_speed,
            #[cfg(feature = "match-logs")]
            scaled_handling: reach.scaled_handling,
            #[cfg(feature = "match-logs")]
            hold_difficulty,
            lapsed,
            outcome_roll,
            p_catch,
            p_safe,
        })
    }

    /// Stage the save credit before clearing the shot target. This marker is
    /// consumed by the event-dispatch step so the GK earns a save in the stats
    /// sheet and the shooter's on-target count increments. Without this, the
    /// physics save changes ball state (catch/parry) but bypasses the
    /// state-machine save events that were the only path crediting saves —
    /// leaving ~90% of resolved shots stat-less.
    fn stage_save_credit(&mut self, save: &ShotSave<'_>) -> u64 {
        self.previous_owner = self.current_owner.or(self.previous_owner);
        self.pass_target_player_id = None;
        if let Some(shooter_id) = self.previous_owner {
            self.pending_save_credit = Some((save.keeper.id, shooter_id));
            self.pending_save_on_frame = save.on_frame;
            self.pending_save_spot_kick = self
                .phase_origin
                .as_ref()
                .is_some_and(|o| o.restart == PassOriginRestart::Penalty && o.only_taker);
            #[cfg(feature = "match-logs")]
            save_accounting_stats::PENDING_STAGED.fetch_add(1, Ordering::Relaxed);
        } else {
            #[cfg(feature = "match-logs")]
            save_accounting_stats::PENDING_NO_SHOOTER.fetch_add(1, Ordering::Relaxed);
        }
        self.cached_shot_target = None;
        let tick = self.current_tick_cached;
        self.pass_origin_restart = PassOriginRestart::OpenPlay;
        tick
    }

    /// **Clean catch — and a catch means the ball is IN HIS GLOVES.**
    ///
    /// This used to set `current_owner` and nothing else, on the belief that
    /// the `Claimed` event below routed through `secure_ball_for`. It does
    /// not: `Claimed` becomes a `ClaimBall` player event, and that handler's
    /// first branch is "already owns the ball — return". So the one gather a
    /// keeper makes most often, the save he catches, never raised
    /// `held_in_hands`, and every consequence of the flag was lost with it:
    ///
    ///   * `carry_height` is 0 without it, so the replay drew these
    ///     possessions with the ball lying on the grass by his boots
    ///     — "the goalkeeper holds it at his feet";
    ///   * `carrier_id` reports him as a CARRIER, so the opposition
    ///     press a man holding the ball;
    ///   * `check_ball_ownership` treats it as a ball at his feet
    ///     and hands it to the best tackler within 5u the moment
    ///     `claim_cooldown` lapses — and the worst tackler on the
    ///     pitch is the goalkeeper.
    ///
    /// Measured over 12 matches before the fix: 84% of the keeper's
    /// possession WAS in his gloves, but the remaining 16% — 382 ticks a
    /// match — was spent standing on the ball, 40% of that in
    /// `HoldingBall`, the state whose entire meaning is that the ball is in
    /// his hands. He was robbed 1.5 times a match off his feet and never
    /// once out of his gloves, which is the two reported symptoms in one
    /// number. See `reception_diag::KEEPER_BALL`.
    ///
    /// Handling still has to be LEGAL. A shot is never a back-pass and never
    /// his own second touch, so the area is the only test that can fail — a
    /// sweeper-keeper who heads a shot clear from outside his box keeps his
    /// feet.
    ///
    /// **His hands are where the BALL is — so leave it there.** This used to
    /// write his own coordinate into the ball, which is the same defect the
    /// parry branches had before `contact_z` was kept, on the other two axes.
    /// A save resolves anywhere inside the reach `wedge` prices — up to
    /// `base_reach`, 2.5 to 4 m — so on every caught save the ball jumped
    /// that far in a single 10 ms tick, onto his chest, and then a second
    /// time up to `carry_height`. Measured across 4 000 recorded goal clips:
    /// 2 706 gathers, a median jump of 0.39 m, 306 of them over a metre and
    /// 27 over three.
    ///
    /// Stopping it where it was caught and letting the ordinary
    /// owner-tracking draw it in is both continuous and true to what
    /// happened: he takes it at full stretch and brings it into his body
    /// over the next tenth of a second (`Ball::move_to`'s glove rate and
    /// `CARRY_RATE`). Nobody can take it off him meanwhile — `held_in_hands`
    /// is raised below and `check_ball_ownership` returns on it — and
    /// `move_to` will not disown it for the distance either, for the same
    /// reason.
    fn save_hold(
        &mut self,
        save: &ShotSave<'_>,
        plan: &SavePlan,
        tick: u64,
        events: &mut EventCollection,
    ) {
        #[cfg(not(feature = "match-logs"))]
        let _ = plan;
        #[cfg(feature = "match-logs")]
        {
            KeeperCensus::note_physics(SaveSettlement::Held);
            SaveContactDiag::note(
                0,
                plan.contact.gap,
                plan.contact.height,
                plan.contact.along,
                plan.contact.across,
            );
            KeeperGatherDiag::note_physics(plan.contact.gap);
            KeeperHandlingDiag::note(
                save.keeper.skills.goalkeeping.handling,
                0,
                plan.ball_speed,
                plan.scaled_handling,
                plan.hold_difficulty,
            );
        }
        self.pending_save_site = 1; // catch
        #[cfg(feature = "match-logs")]
        {
            StrikeCensus::note_grant(GrantPath::CONTEST, self.position.z);
            self.open_arrival(GrantPath::CONTEST, save.keeper.position);
        }
        self.velocity = Vector3::zeros();
        self.spin = Vector3::zeros();
        self.current_owner = Some(save.keeper.id);
        self.flags.in_flight_state = 0;
        self.claim_cooldown = 200;
        // In his area by the test above the roll, so in his gloves.
        self.gather_in_hands(save.keeper.id, save.keeper.team_id, tick);
        events.add_ball_event(BallEvent::Claimed(save.keeper.id));
    }

    /// Parried OUT for a corner, round the post, or spilled. The outcome
    /// roll already decided which; this routes it.
    fn save_parry(
        &mut self,
        context: &MatchContext,
        players: &[MatchPlayer],
        save: &ShotSave<'_>,
        plan: &SavePlan,
        tick: u64,
    ) {
        self.pending_save_site = 0; // parry — over the bar, round the post, or wide of it
        #[cfg(feature = "match-logs")]
        {
            SAVE_PARRY_FIRED.fetch_add(1, Ordering::Relaxed);
            KeeperHandlingDiag::note(
                save.keeper.skills.goalkeeping.handling,
                1,
                plan.ball_speed,
                plan.scaled_handling,
                plan.hold_difficulty,
            );
            SaveContactDiag::note(
                1,
                plan.contact.gap,
                plan.contact.height,
                plan.contact.along,
                plan.contact.across,
            );
        }
        let goal_y_for_side = match save.keeper.side {
            Some(PlayerSide::Left) => context.goal_positions.left.y,
            Some(PlayerSide::Right) => context.goal_positions.right.y,
            None => self.position.y,
        };
        let to_top = self.position.y < goal_y_for_side;
        let exit_x = match save.keeper.side {
            Some(PlayerSide::Left) => context.goal_positions.left.x,
            Some(PlayerSide::Right) => context.goal_positions.right.x,
            None => self.position.x,
        };
        let share = ((plan.outcome_roll - plan.p_catch) / (plan.p_safe - plan.p_catch).max(1e-3))
            .clamp(0.0, 1.0);

        if SaveModel::tip_over_armed() && SaveModel::tips_over(plan.contact.z, save.frame_z) {
            self.keeper_contact(save.keeper.id, KeeperResult::Tip);
            self.save_tip_over(save, plan, exit_x, share);
            return;
        }

        let off_centre = self.position.y - goal_y_for_side;
        if share >= (off_centre.abs() / GOAL_WIDTH).clamp(0.0, 1.0) {
            self.keeper_contact(save.keeper.id, KeeperResult::Parry);
            self.save_parry_kept_in_play(context, players, save, plan, tick, off_centre);
            return;
        }
        #[cfg(feature = "match-logs")]
        KeeperCensus::note_physics(SaveSettlement::Tipped);

        self.keeper_contact(save.keeper.id, KeeperResult::Tip);
        self.save_parry_out(save, plan, tick, to_top, goal_y_for_side, exit_x);
    }

    /// **Over the bar.** A ball he has reached UP for is turned upward — see
    /// the note at `SaveModel::TIP_OVER_HEIGHT`. It crosses the line between
    /// the posts above the crossbar, and `check_over_goal` gives the corner
    /// off his touch exactly as the endline resolver does for the ball round
    /// the post below. Everything else about the ending is the same: loose,
    /// his last touch, uncontestable for the run to the line, no
    /// `Intercepted`.
    ///
    /// The spray comes off the outcome roll already drawn rather than a
    /// fresh one, so the A/B arms consume the same RNG stream and can be
    /// compared match for match.
    fn save_tip_over(&mut self, save: &ShotSave<'_>, plan: &SavePlan, exit_x: f32, share: f32) {
        #[cfg(feature = "match-logs")]
        {
            KeeperActionDiag::note(17);
            KeeperCensus::note_physics(SaveSettlement::Tipped);
        }
        let spray = (share - 0.5) * 2.0 * SaveModel::TIP_SPRAY;
        self.velocity = SaveModel::tip_over_velocity(self.position, exit_x, spray);
        self.position.z = plan.contact.z;
        self.current_owner = None;
        let ticks = (exit_x - self.position.x).abs() / self.velocity.x.abs().max(1e-3);
        self.flags.in_flight_state = ticks.ceil() as usize + 12;
        self.claim_cooldown = 30;
        self.record_touch(
            save.keeper.id,
            save.keeper.team_id,
            self.current_tick_cached,
            false,
        );
        #[cfg(feature = "match-logs")]
        self.close_keeper_knock(KnockEnd::Cleared);
    }

    /// **Round the post, or wide of it and kept in play.** Near the post the
    /// push takes it round for a corner; from the middle of his goal the same
    /// push puts it on the grass wide of him, at rest 5-15 m away, where it
    /// is anybody's. How near the post it was decides how often it goes
    /// round.
    fn save_parry_kept_in_play(
        &mut self,
        context: &MatchContext,
        players: &[MatchPlayer],
        save: &ShotSave<'_>,
        plan: &SavePlan,
        tick: u64,
        off_centre: f32,
    ) {
        #[cfg(feature = "match-logs")]
        KeeperCensus::note_physics(SaveSettlement::Parried);
        let wide = if off_centre.abs() < 1.0 {
            if context.rng.unit_f32() < 0.5 {
                -1.0
            } else {
                1.0
            }
        } else {
            off_centre.signum()
        };
        let into_pitch = match save.keeper.side {
            Some(PlayerSide::Left) => 1.0,
            Some(PlayerSide::Right) => -1.0,
            None => 0.0,
        };
        let rest = SaveModel::PARRY_REST.0
            + context.rng.unit_f32() * (SaveModel::PARRY_REST.1 - SaveModel::PARRY_REST.0);
        let way = Vector3::new(into_pitch * SaveModel::PARRY_OUT, wide, 0.0).normalize();
        let target = Vector3::new(
            (self.position.x + way.x * rest).clamp(3.0, self.field_width - 3.0),
            (self.position.y + way.y * rest).clamp(3.0, self.field_height - 3.0),
            0.0,
        );
        let to = Vector3::new(target.x - self.position.x, target.y - self.position.y, 0.0);
        let dist = to.norm().max(1.0);
        let speed = BallRoll::speed_to_rest_at_from(dist, plan.contact.z, 0.0);
        self.velocity = Vector3::new(to.x / dist * speed, to.y / dist * speed, 0.0);
        self.position.z = plan.contact.z;
        self.current_owner = None;
        self.previous_owner = Some(save.keeper.id);
        self.last_rebound_tick = tick;
        self.flags.in_flight_state = 10;
        self.claim_cooldown = 0;
        self.record_touch(save.keeper.id, save.keeper.team_id, tick, false);
        #[cfg(feature = "match-logs")]
        self.note_keeper_knock(save.keeper, KnockSource::Other, players);
        #[cfg(not(feature = "match-logs"))]
        let _ = players;
    }

    /// Parried OUT for a corner — and it TRAVELS there. This used to resolve
    /// POSITIONALLY: the ball was written just past the byline, wide of the
    /// post, on the tick of the save. That is a mean 6.5 m teleport
    /// (`flight_diag`'s `save_shot` stage: 1.8 a match, worst 12.6 m), and on
    /// screen it is a shot vanishing from in front of the keeper and
    /// reappearing beside the corner flag — the same class of artefact as the
    /// catch teleport above, and the reason it looked like the ball "flies
    /// off to nowhere" around the goal.
    ///
    /// It was written that way because the first attempt gave the ball a
    /// DIRECTION and let it run: the keeper is near his line, so a ball
    /// merely pushed outward had only reached the post by the time it crossed
    /// the byline and about half of them fell inside for a goal kick. The fix
    /// for that is not to stop the ball travelling, it is to aim it at the
    /// point it has to leave the pitch through. Aimed at `(goal line,
    /// outside the post)`, a straight run crosses the byline exactly there
    /// whatever the keeper's own position, so the endline resolver awards the
    /// corner as reliably as the teleport did — and the ball gets there in
    /// about a fifth of a second, which is what a tip round the post looks
    /// like.
    fn save_parry_out(
        &mut self,
        save: &ShotSave<'_>,
        plan: &SavePlan,
        tick: u64,
        to_top: bool,
        goal_y_for_side: f32,
        exit_x: f32,
    ) {
        let exit_y = if to_top {
            (goal_y_for_side - GOAL_WIDTH - 10.0).max(3.0)
        } else {
            (goal_y_for_side + GOAL_WIDTH + 10.0).min(self.field_height - 3.0)
        };
        /// Ticks the tipped ball takes to reach the byline. 18 is
        /// 0.18 s — the ball comes off his fingertips still carrying
        /// most of the pace it arrived with.
        const PARRY_OUT_TICKS: f32 = 18.0;
        let dx = exit_x - self.position.x;
        let dy = exit_y - self.position.y;
        let dist = (dx * dx + dy * dy).sqrt().max(1.0);
        let out_speed = (dist / PARRY_OUT_TICKS).clamp(0.8, 3.0);
        self.velocity.x = (dx / dist) * out_speed;
        self.velocity.y = (dy / dist) * out_speed;
        self.velocity.z = 0.0;
        // Off his hands at the height his hands were — same rule as the
        // spilled parry below.
        self.position.z = plan.contact.z;
        self.current_owner = None;
        // Nobody gets a touch on a ball that has been tipped round the
        // post: the window covers the whole run to the byline, so the
        // corner cannot be cancelled by a follow-up claim on the way.
        self.flags.in_flight_state = PARRY_OUT_TICKS as usize + 12;
        self.claim_cooldown = 30;
        self.record_touch(save.keeper.id, save.keeper.team_id, tick, false);
        // A tip round the post IS a save, and the ball is meant to go
        // out. Closed here rather than left to the generic out-of-play
        // ending, which would otherwise book a completed save as a
        // keeper putting the ball out under his own touch — see
        // [`knock_diag`](crate::r#match::engine::ball::ball::knock_diag).
        #[cfg(feature = "match-logs")]
        self.close_keeper_knock(KnockEnd::Cleared);
        // NB: do NOT emit Intercepted here — its ClaimBall follow-up
        // forces ownership onto the keeper, which CANCELS the corner
        // (the ball must stay loose and cross out). The save is already
        // booked via `pending_save_credit`, and `record_touch` marks the
        // keeper as last toucher so the endline resolver awards the
        // corner to the attackers.
    }

    /// Dangerous parry — ball spills off the keeper's hands. Arms the
    /// rebound window so the attacking team's follow-up shot isn't
    /// killed by the team shot-spacing gate.
    fn save_spill(
        &mut self,
        context: &MatchContext,
        players: &[MatchPlayer],
        save: &ShotSave<'_>,
        plan: &SavePlan,
        tick: u64,
        events: &mut EventCollection,
    ) {
        #[cfg(feature = "match-logs")]
        {
            KeeperCensus::note_physics(if plan.lapsed {
                SaveSettlement::Fumbled
            } else {
                SaveSettlement::Spilled
            });
            SaveContactDiag::note(
                2,
                plan.contact.gap,
                plan.contact.height,
                plan.contact.along,
                plan.contact.across,
            );
            KeeperHandlingDiag::note(
                save.keeper.skills.goalkeeping.handling,
                2,
                plan.ball_speed,
                plan.scaled_handling,
                plan.hold_difficulty,
            );
        }
        self.keeper_contact(save.keeper.id, KeeperResult::Spill);
        self.pending_save_site = 0; // parry — spilled
        self.last_rebound_tick = tick;
        // Real goalkeepers under pressure push the ball toward the side
        // they're already diving, not back into the central goalmouth
        // where the attacking team gets a free tap-in. The previous
        // ±15u y-spread around the ball position landed ~50% of parries
        // in the six-yard tap-in lane.
        let (drop_x, drop_y) = self.spill_point(context, save.keeper, plan.lapsed);
        let dx = drop_x - self.position.x;
        let dy = drop_y - self.position.y;
        let dist = (dx * dx + dy * dy).sqrt().max(1.0);
        // Spill speed: the pace that leaves it at rest on the drop point,
        // where the box contest happens. Read as a fraction of the shot's
        // pace it left at 0.6-1.3 u/tick, which a ball on the grass rolls
        // 40-90 m on (`BallRoll::range`).
        let parry_speed = BallRoll::speed_to_rest_at_from(dist, plan.contact.z, 0.0);
        self.velocity.x = (dx / dist) * parry_speed;
        self.velocity.y = (dy / dist) * parry_speed;
        // **A spill comes off his hands at the height his hands were, and
        // then it falls.** Every save used to slam the ball to `z = 0` on
        // the tick it resolved, so a shot pushed away at chest height
        // dropped a metre and a half in one frame with nothing to explain
        // it — the same class of artefact as the deflection happening away
        // from the keeper, on the other axis. Left at the contact height
        // with no upward push, the ordinary integrator drops it: 1.2 m
        // takes about half a second, which is the whole of the drop zone
        // the direction model above already aims for.
        self.position.z = plan.contact.z;
        self.velocity.z = 0.0;
        self.current_owner = None;
        // Flight window 30 → 10 ticks: the genuine time a spilled ball
        // is ungatherable. At 30 the entire rebound lived inside the
        // claims-locked window — and because `previous_owner` stayed the
        // SHOOTER, try_intercept treated the spill as an attacker pass,
        // making DEFENDERS the only players able to win it. Setting the
        // keeper as previous owner (he is physically the last player the
        // ball came off) flips the intercept population to its realistic
        // one — attackers pouncing on the spill — through the untouched
        // existing gate, and the keeper's own bounce-back reclaim still
        // lets him smother a ball that dies at his feet.
        self.previous_owner = Some(save.keeper.id);
        self.flags.in_flight_state = 10;
        self.claim_cooldown = 0;
        self.record_touch(save.keeper.id, save.keeper.team_id, tick, false);
        if plan.lapsed {
            self.stamp_giveaway(
                save.keeper.id,
                save.keeper.team_id,
                tick,
                true,
                LapseFamily::Save,
            );
        }
        // The spill is the classic first link of a knock-chain: it comes
        // off his gloves at a metre a second and lands in his own six-yard
        // box. See [`knock_diag`](crate::r#match::engine::ball::ball::knock_diag).
        #[cfg(feature = "match-logs")]
        self.note_keeper_knock(save.keeper, KnockSource::Spill, players);
        #[cfg(not(feature = "match-logs"))]
        let _ = players;
        events.add_ball_event(BallEvent::Intercepted(
            save.keeper.id,
            self.previous_owner,
            false,
        ));
    }

    /// Where a spilled ball comes to rest. A lapse is the ball he should
    /// have held squirming loose and dying a couple of metres in front of
    /// him, where the loose-ball contest decides whether he or the man
    /// following in gets there first.
    fn spill_point(
        &self,
        context: &MatchContext,
        keeper: &MatchPlayer,
        lapsed: bool,
    ) -> (f32, f32) {
        let keeper_side = keeper.side;
        let drop_distance = if lapsed {
            Self::FUMBLE_REACH_MIN + context.rng.unit_f32() * Self::FUMBLE_REACH_SPAN
        } else {
            12.0 + context.rng.unit_f32() * 18.0
        };
        let drop_x = match keeper_side {
            Some(PlayerSide::Left) => keeper.position.x + drop_distance,
            Some(PlayerSide::Right) => keeper.position.x - drop_distance,
            None => keeper.position.x,
        };
        // Outward y-bias: push the ball *away* from the goal centre. If
        // the ball was already lateral, push further laterally; for
        // central shots, pick a random side and push 14-30u outward.
        let goal_center_y = match keeper_side {
            Some(PlayerSide::Left) => context.goal_positions.left.y,
            Some(PlayerSide::Right) => context.goal_positions.right.y,
            None => self.field_height * 0.5,
        };
        let outward_sign = if (self.position.y - goal_center_y).abs() < 1.0 {
            if context.rng.unit_f32() < 0.5 {
                -1.0
            } else {
                1.0
            }
        } else {
            (self.position.y - goal_center_y).signum()
        };
        // A fumble is not steered: it squirms off his gloves in front of
        // him, into the lane the shooter is following in on.
        let outward_offset = if lapsed {
            (context.rng.unit_f32() - 0.5) * 2.0 * Self::FUMBLE_SCATTER
        } else {
            (14.0 + context.rng.unit_f32() * 16.0) * outward_sign
        };
        let drop_y = self.position.y + outward_offset + (context.rng.unit_f32() - 0.5) * 10.0;
        (
            drop_x.clamp(0.0, self.field_width),
            drop_y.clamp(0.0, self.field_height),
        )
    }
    /// How well his positioning served him on THIS shot, split by every
    /// question the keeper census asks. Recorded before the reach test so
    /// both outcomes are in the same denominator.
    #[cfg(feature = "match-logs")]
    fn note_save_contact_census(&self, save: &ShotSave<'_>, reach: &SaveReach) -> Option<usize> {
        self.note_keeper_commit_census(save, reach);
        self.note_keeper_guard_census(save.keeper, reach);
        self.note_keeper_quality_census(save.keeper, reach);
        self.note_keeper_range_census(save, reach);
        self.note_keeper_depth_census(save, reach)
    }

    /// …and the same reach scored against what he BELIEVED, which is what
    /// this used to be adjudicated on. Kept as the standing regression
    /// guard: the two columns it prints must stay apart (his read really is
    /// wrong, on purpose) while the "within a metre of him and called beyond
    /// his reach" row stays near zero. The belief is brought into the
    /// keeper's own plane the same way `KeeperShotDive::crossing_at` does, so
    /// the two columns are the same measurement of two different balls. See
    /// `KeeperCommitDiag`.
    #[cfg(feature = "match-logs")]
    fn note_keeper_commit_census(&self, save: &ShotSave<'_>, reach: &SaveReach) {
        let keeper = save.keeper;
        let target = save.target;
        let span = target.struck_from.x - save.goal_x;
        let travelled = if span.abs() < 1.0 {
            1.0
        } else {
            ((target.struck_from.x - keeper.position.x) / span).clamp(0.0, 1.0)
        };
        let believed_y =
            target.struck_from.y + (target.goal_line_y - target.struck_from.y) * travelled;
        let (read_error, _) = SaveModel::contact(
            target.struck_from,
            self.velocity.norm(),
            keeper.position,
            reach.base_reach,
            believed_y,
            reach.extended,
            reach.late,
        );
        KeeperCommitDiag::note_physical(
            self.position.y - keeper.position.y,
            reach.gap > reach.reach,
        );
        KeeperCommitDiag::note_arrival(
            believed_y - self.position.y,
            read_error,
            reach.lateral_error,
            reach.reach,
        );
    }

    #[cfg(feature = "match-logs")]
    fn note_keeper_guard_census(&self, keeper: &MatchPlayer, reach: &SaveReach) {
        let m = &keeper.skills.mental;
        let read = (m.positioning + m.anticipation + m.decisions + m.concentration) / 80.0;
        let (n_slot, sum_slot) = if read >= 0.60 {
            (17, 18)
        } else if read <= 0.45 {
            (19, 20)
        } else {
            (usize::MAX, usize::MAX)
        };
        KeeperGuardDiag::note(n_slot);
        KeeperGuardDiag::add(sum_slot, (reach.lateral_error * 100.0) as u64);
        // …and the same split by whether he had already left his feet
        // for it. See `KeeperShotDive`: a keeper who dives during the
        // flight ought to be NEARER the crossing point than one still
        // shuffling toward it, and if he is not the dive is aimed at
        // the wrong place.
        let diving = keeper.state == PlayerState::Goalkeeper(GoalkeeperState::Diving);
        let (arrivals, error) = if diving { (22, 23) } else { (24, 25) };
        KeeperGuardDiag::note(arrivals);
        KeeperGuardDiag::add(error, (reach.lateral_error * 100.0) as u64);
    }

    #[cfg(feature = "match-logs")]
    fn note_keeper_quality_census(&self, keeper: &MatchPlayer, reach: &SaveReach) {
        // …and the same arrival split by the KEEPER, so quality is visible in
        // whether he goes for it as well as in whether he stops it. See
        // `KeeperQualityDiag`; needs `SQUAD_SPREAD` set or every keeper in
        // the run is the same player.
        #[cfg(feature = "match-logs")]
        use crate::mid_run_diag::KeeperQualityDiag as Q;
        let skill = sc::gk_shot_stopping(keeper, reach.minute);
        let band = Q::band(skill);
        Q::note(band, 0);
        if reach.gap > reach.reach {
            Q::note(band, 1);
        }
        let diving = keeper.state == PlayerState::Goalkeeper(GoalkeeperState::Diving);
        if diving {
            Q::note(band, 2);
        }
        Q::add(band, 4, (skill * 1000.0).max(0.0) as u64);
    }

    #[cfg(feature = "match-logs")]
    fn note_keeper_range_census(&self, save: &ShotSave<'_>, reach: &SaveReach) {
        // …and the same arrival split by HOW FAR IT WAS STRUCK FROM.
        // "Beyond his reach" means one thing at six yards and the
        // opposite at twenty-five. See `KeeperRangeDiag`.
        #[cfg(feature = "match-logs")]
        use crate::mid_run_diag::KeeperRangeDiag as R;
        let strike = (save.target.struck_from
            - Vector3::new(save.goal_x, save.goal_y, save.target.struck_from.z))
        .magnitude();
        let band = R::band(strike);
        R::note(band, 0);
        if reach.gap > reach.reach {
            R::note(band, 1);
        }
        R::add(band, 2, (reach.lateral_error * 100.0).max(0.0) as u64);
        R::add(band, 3, (reach.reach * 100.0).max(0.0) as u64);
        let diving = save.keeper.state == PlayerState::Goalkeeper(GoalkeeperState::Diving);
        if diving {
            R::note(band, 6);
        }
        R::add(
            band,
            7,
            ((save.target.struck_from - self.position).magnitude() / self.velocity.norm().max(0.05)
                * 10.0)
                .max(0.0) as u64,
        );
    }

    /// …and the same arrival split by HIS OWN DEPTH, scored a second time
    /// against the crossing at the goal line. "Beyond his reach" means one
    /// thing for a keeper on his line and the opposite for one who has come
    /// out to meet it — see `KeeperDepthDiag`, which is what
    /// `SaveModel::FULL_STRETCH_TICKS` is derived against.
    #[cfg(feature = "match-logs")]
    fn note_keeper_depth_census(&self, save: &ShotSave<'_>, reach: &SaveReach) -> Option<usize> {
        #[cfg(feature = "match-logs")]
        use crate::mid_run_diag::KeeperDepthDiag as D;
        let depth = (save.keeper.position.x - save.goal_x).abs();
        let band = D::band(depth);
        let err_at_line = (save.keeper.position.y - save.frame_y).abs();
        D::note(band, 0);
        D::add(band, 2, (reach.lateral_error * 100.0).max(0.0) as u64);
        D::add(band, 3, (reach.reach * 100.0).max(0.0) as u64);
        D::add(band, 4, (err_at_line * 100.0) as u64);
        D::add(band, 6, (depth * 100.0) as u64);
        if reach.gap > reach.reach {
            D::note(band, 1);
            if err_at_line <= reach.reach {
                D::note(band, 7);
            }
        }
        Some(band)
    }
}
#[cfg(test)]
mod tests {
    use super::{KeeperSpread, SaveModel};
    use nalgebra::Vector3;

    #[test]
    fn a_reachable_reflex_save_does_not_pay_the_reaction_delay_twice() {
        let goal = Vector3::new(0.0, 270.0, 0.0);
        let close = goal + Vector3::x() * 44.0;
        let far = goal + Vector3::x() * 200.0;
        let speed = SaveModel::ORDINARY_STRIKE;
        let before = |from| SaveModel::settle(SaveModel::flight_ratio(from, speed, goal));
        assert!(before(close) < 0.0);
        let at = |from, ready| SaveModel::contact_settle(before(from), ready);
        assert_eq!(at(close, 0.0), before(close));
        assert!(at(close, 0.5) > before(close) && at(close, 0.5) < 0.0);
        assert_eq!(at(close, 1.0), 0.0);
        assert_eq!(at(far, 1.0), before(far));
    }

    /// **The close-range save rate lives in his STANCE, and nothing else
    /// can move it.**
    ///
    /// A shot from six yards is in the air about nine ticks, so the ramp
    /// is near zero and he is priced at `KeeperSpread::SPREAD × projection`
    /// and nothing else. That band is the largest single block of goals in
    /// the model, so it is worth a test saying out loud which constant
    /// owns it — `FULL_STRETCH_TICKS` looks like it does and barely enters.
    #[test]
    fn a_point_blank_strike_is_priced_by_his_stance_alone() {
        // Three metres out, keeper on his line: 24 u at 2.6 u/tick is ~9
        // ticks of flight against a 31-tick ramp.
        let keeper = Vector3::new(0.0, 270.0, 0.0);
        let (_, reach) = SaveModel::wedge(
            Vector3::new(24.0, 270.0, 0.0),
            2.6,
            keeper,
            26.0,
            0.0,
            270.0,
        );
        let stance = KeeperSpread::reach(26.0, 0.0);
        assert!(
            reach > stance && reach < stance + (26.0 - stance) * 0.40,
            "a point-blank strike must be priced near his stance of {stance:.2}, got \
             {reach:.2} — if the ramp is carrying this band, FULL_STRETCH_TICKS is \
             silently carrying the close-range save rate"
        );
        // …and the ramp still has to be worth something over the band
        // where he genuinely does have time to start moving.
        let (_, ramped) = SaveModel::wedge(
            Vector3::new(48.0, 270.0, 0.0),
            2.6,
            keeper,
            26.0,
            0.0,
            270.0,
        );
        assert!(
            ramped > reach + 0.01,
            "at six metres the ramp must have added to his stance, got {ramped:.2} \
             against {reach:.2} — a keeper gets credit for the extra tenth of a second"
        );
        // …and the stance has to be a real body, not a token one: this is
        // what he covers against a shot from six yards, and it is the whole
        // of why that band is survivable at all.
        assert!(stance > 5.0 && stance < 12.0, "stance {stance:.2} u");
    }

    /// **Coming out to meet a shot has to PAY, on the probability the
    /// keeper is actually scored on.**
    ///
    /// The property whose absence was the bug. A time-bought reach is
    /// proportional to the gap between him and the strike, and so is the
    /// ball's lateral spread at his plane, so the ratio `contact` feeds
    /// [`SaveModel::geometric_base`] came out flat across every depth he
    /// might advance to — measured at 46.9% from 2 m to 8 m off his line,
    /// which made narrowing the angle worth exactly nothing.
    ///
    /// `narrowing_the_angle_pays_and_being_off_it_costs_more` below reads
    /// like this test and is not: it scores `wedge` rather than the
    /// adjudicating function, on an absolute margin rather than a
    /// probability, with all three of its arms past the depth at which the
    /// ramp saturates. It cannot see this.
    #[test]
    fn coming_out_pays() {
        // Central strike from 12 m (96 u), placed 3 m (24 u) off centre,
        // keeper perfectly on the goal→ball line at each depth.
        const STRIKE_X: f32 = 96.0;
        const AIM: f32 = 24.0;
        let goal_y = 270.0;
        let chance = |depth: f32| {
            let keeper = Vector3::new(depth, goal_y, 0.0);
            let ball_y = goal_y + AIM * (STRIKE_X - depth) / STRIKE_X;
            let struck_from = Vector3::new(STRIKE_X, goal_y, 0.0);
            let (lateral, reach) =
                SaveModel::contact(struck_from, 2.76, keeper, 26.0, ball_y, false, 0.0);
            if lateral > reach {
                return 0.0;
            }
            SaveModel::save_probability(
                lateral / reach,
                0.0,
                // Through the same entry point the live roll uses, so
                // that billing the flight to the keeper instead of the
                // goal — which reverses this whole property — fails here.
                SaveModel::settle_from_strike(struck_from, 2.76, Vector3::new(0.0, goal_y, 0.0)),
                0.5,
                SaveModel::NEUTRAL_THREAT,
                0.0,
            )
        };
        let mut previous = chance(0.0);
        for step in 1..=10 {
            // 8 u = 1 m.
            let here = chance(step as f32 * 8.0);
            assert!(
                here > previous + 1e-4,
                "{step} m off his line must beat {:.1} m, got {here:.4} against \
                 {previous:.4} — if this is flat, his reach is being bought with \
                 flight time alone and his own width is not in the model",
                step as f32 - 1.0
            );
            previous = here;
        }
    }

    /// The two ends of [`KeeperSpread::reach`], read through the function
    /// that adjudicates on it.
    ///
    /// The upper one is what makes this change safe: a flight long enough
    /// to reach full stretch is scored against `base_reach` exactly, so
    /// every calibration ever taken at range is untouched by construction.
    #[test]
    fn the_ramp_runs_from_his_stance_to_full_stretch() {
        let goal_y = 270.0;
        let keeper = Vector3::new(0.0, goal_y, 0.0);
        // A ball already on top of him: no flight left to buy anything.
        let (_, set) = SaveModel::contact(keeper, 2.6, keeper, 26.0, goal_y, false, 0.0);
        assert!(
            (set - KeeperSpread::reach(26.0, 0.0)).abs() < 1e-3,
            "with no flight he still fills his own stance, got {set:.3}"
        );
        // …and a shot from 30 m, which is more ramp than there is.
        let (_, full) = SaveModel::contact(
            Vector3::new(240.0, goal_y, 0.0),
            2.6,
            keeper,
            26.0,
            goal_y,
            false,
            0.0,
        );
        assert!(
            (full - 26.0).abs() < 1e-3,
            "a full flight is priced at his whole reach, got {full:.3}"
        );
        // A keeper who went on a guess buys nothing with the same flight.
        let (_, guessed) = SaveModel::contact(
            Vector3::new(240.0, goal_y, 0.0),
            2.6,
            keeper,
            26.0,
            goal_y,
            true,
            0.0,
        );
        assert!(
            (guessed - KeeperSpread::reach(26.0, 0.0)).abs() < 1e-3,
            "a committed dive covers his stance and no more, got {guessed:.3}"
        );
    }

    /// A keeper standing ON his line must get exactly the treatment he got
    /// before the wedge existed. Everything about the population save rate
    /// was calibrated on that case, so if this drifts the calibration has
    /// been moved without anyone deciding to move it.
    #[test]
    fn a_keeper_on_his_line_is_priced_exactly_as_before() {
        let struck_from = Vector3::new(150.0, 300.0, 0.0);
        let keeper = Vector3::new(0.0, 285.0, 0.0);
        let (error, reach) = SaveModel::wedge(struck_from, 2.6, keeper, 26.0, 0.0, 270.0);
        assert!(
            (error - 15.0).abs() < 0.01,
            "on the line the error is the plain lateral gap, got {error:.2}"
        );
        assert!(
            (reach - 26.0).abs() < 0.01,
            "…and his full reach is available for a shot from 19 m, got {reach:.2}"
        );
    }

    /// Coming out to narrow the angle has to PAY, and it has to pay for
    /// the right reason: the same body covers more of the goal the further
    /// from it he stands. Before the wedge this was strictly punished —
    /// every metre off his line counted as a metre of error — which made
    /// standing dead centre on the line the optimal strategy in the engine
    /// and turned `KeeperRestPosition`'s angle model into a liability.
    #[test]
    fn narrowing_the_angle_pays_and_being_off_it_costs_more() {
        // Shot from 19 m, wide right. The goal centre is y = 270.
        let struck_from = Vector3::new(150.0, 300.0, 0.0);
        let goal_line_y = 255.0; // aimed back across, to the far post
        let on_the_line = Vector3::new(0.0, 270.0, 0.0);
        let advanced_on_angle = Vector3::new(50.0, 280.0, 0.0);
        let advanced_off_angle = Vector3::new(50.0, 295.0, 0.0);

        let deficit = |k| {
            let (e, r) = SaveModel::wedge(struck_from, 2.6, k, 26.0, 0.0, goal_line_y);
            e - r
        };
        assert!(
            deficit(advanced_on_angle) < deficit(on_the_line),
            "coming out ON the angle must improve his chance of reaching it"
        );
        assert!(
            deficit(advanced_off_angle) > deficit(advanced_on_angle),
            "…and coming out on the WRONG angle must cost more than staying home, \
             because the same error is magnified by the distance"
        );
    }

    /// **The same placement has to be more saveable the further out it
    /// was struck from**, and by a lot.
    ///
    /// The reach axis cannot say this: `reach` stops growing once the
    /// flight covers a full stretch, which happens at 10.9 m, so an 11 m
    /// strike and a 30 m strike arrive with the same `reach_ratio` to
    /// within a few hundredths. Football's save rate varies along time
    /// more than along anything else — ~70% saved from the edge of the
    /// box against ~88% from 25 m — and [`SaveModel::settle`] is the only
    /// term carrying it.
    #[test]
    fn a_shot_from_range_is_more_saveable_than_the_same_one_from_close() {
        let goal_y = 270.0;
        let keeper = Vector3::new(0.0, goal_y, 0.0);
        // The same lateral gap and the same pace at every range, so only
        // the flight differs.
        let chance = |strike_x: f32| {
            let struck_from = Vector3::new(strike_x, goal_y, 0.0);
            let (lateral, reach) = SaveModel::contact(
                struck_from,
                SaveModel::ORDINARY_STRIKE,
                keeper,
                26.0,
                goal_y + 8.0,
                false,
                0.0,
            );
            SaveModel::save_probability(
                (lateral / reach).min(1.0),
                0.0,
                SaveModel::settle(SaveModel::flight_ratio(
                    struck_from,
                    SaveModel::ORDINARY_STRIKE,
                    keeper,
                )),
                0.5,
                SaveModel::NEUTRAL_THREAT,
                0.0,
            )
        };
        // 8 u = 1 m: six yards, the edge of the box, and twenty-five.
        let close = chance(44.0);
        let edge = chance(132.0);
        let range = chance(200.0);
        assert!(
            range > edge + 0.05 && edge > close + 0.05,
            "save probability must climb with the range it was struck from: \
             close {close:.3} edge {edge:.3} range {range:.3}"
        );
        // …and the axis has to be worth something real, not a rounding.
        // Real saves/on-target runs ~40% at six yards against ~88% at
        // twenty-five; the physics roll carries about half of that (the
        // keeper state machine adds the rest), so a third of the span is
        // the floor on what this term must produce.
        assert!(
            range - close > 0.33,
            "the flight axis must span more than a third: close {close:.3} range {range:.3}"
        );
    }

    /// The keeper-quality axis must stay wide enough that a youth keeper
    /// and an international are visibly different players.
    ///
    /// This guard exists because the slope was silently flattened to a
    /// 4.8-point band and no test noticed: equal-level harness runs can't
    /// see it (both keepers are equally good, so the population save rate
    /// is identical whatever the slope is), and every other GK test feeds
    /// hand-built stat lines that never touch this curve. Real
    /// within-league season save rates run ~58% for the worst regular
    /// starter to ~78% for an elite one — a ~20-point spread.
    #[test]
    fn keeper_skill_spread_stays_wide() {
        let worst = SaveModel::centred_save_probability(0.0);
        let best = SaveModel::centred_save_probability(1.0);
        let spread = best - worst;
        assert!(
            spread >= 0.15,
            "keeper quality must move the save rate by >= 15 points on a centred shot; \
             worst {worst:.3} best {best:.3} spread {spread:.3}"
        );
        assert!(
            best > worst,
            "save probability must increase with keeper skill"
        );
    }

    /// The POPULATION save rate must not move: ~67% saves/on-target is
    /// what every goals-per-match number depends on.
    ///
    /// Band re-anchored 0.66-0.70 → 0.69-0.73 when the multiplier became
    /// a contest. It is pinning the same physical quantity, but the
    /// quantity is now reached differently: the old model realised
    /// `0.54 + mean_skill·SLOPE` — which varied by division — while an
    /// ordinary duel here always resolves to `FLOOR + SLOPE/2`, so the
    /// floor absorbs the level the skill term used to supply. Measured
    /// at the calibration reference (`dev_match stats 200 14 14`),
    /// saves/on-target is 66.7% against a real ~67%, and goals/match
    /// 2.59 against a real ~2.5.
    ///
    /// ⚠ AND BACK TO 0.66-0.70 (2026-08-16), with the floor. The 66.7%
    /// quoted above was measured through the save-credit leak — physics
    /// saves staged on `Ball::pending_save_credit` were deleted by the
    /// dead-ball clear before they could be booked, so roughly a third of
    /// the engine's own saves never reached the counter. **Every
    /// saves/on-target figure recorded in this file before that date is
    /// understated**, including the 66.7% that justified the 0.69-0.73
    /// band. With delivery at 100% the same 0.57 floor measured 71.3%.
    ///
    /// ⚠ AND DOWN TO 0.55-0.59 (2026-08-25), with the floor again, when
    /// the keeper was given a body ([`super::body::KeeperBody`]) and 0.46
    /// goals a match stopped passing through his chest. The band is not
    /// drifting: it tracks one constant, which tracks one measured
    /// quantity — see the sweep on [`SaveModel::SKILL_FLOOR`]. Measured at
    /// 0.43, three 300-match runs at L14: saves/on-target 67.7 / 67.2 /
    /// 68.8% (mean 67.9) against a real ~67%, goals/match 2.47 / 2.59 /
    /// 2.42 (mean 2.49) against a real ~2.5 — which is where the engine
    /// stood before the body existed (68.0% / 2.55), reached with the
    /// pass-throughs gone.
    #[test]
    fn an_ordinary_duel_holds_the_calibrated_population_save_rate() {
        // An evenly-matched duel — which is what a division's average
        // keeper faces every week, at every level.
        let mid = SaveModel::skill_multiplier(0.5, SaveModel::NEUTRAL_THREAT);
        // 0.62-0.66, centred on `SKILL_FLOOR + SKILL_SLOPE/2` = 0.64. The
        // band was 0.69-0.73 while the floor sat at 0.57, 0.66-0.70 at
        // 0.54, moved down when the keeper was given a body and the hands
        // stopped having to cover for it, and up again when a save came to
        // be credited only on frame — see the note on `SKILL_FLOOR`.
        // Widening it to span them all would defeat the
        // point: the whole job of this test is to fail when the population
        // save level drifts.
        assert!(
            (0.62..=0.66).contains(&mid),
            "an ordinary duel must stay in the calibrated 0.62-0.66 band, got {mid:.3}"
        );
    }

    /// The contest must be LEVEL-INVARIANT: scale both men together, as
    /// a division does, and the duel must not move.
    ///
    /// This is the property the absolute-skill multiplier lacked, and
    /// the reason engine save% slid ~15 points from the top division to
    /// the bottom. The composite pair is measured to keep a flat offset
    /// as level rises (`dev_match audit_contest`), so walking a keeper
    /// and a striker up the scale together must leave the multiplier
    /// where it started.
    #[test]
    fn an_evenly_matched_duel_is_the_same_in_every_division() {
        // gk / striker composites measured at levels 1, 10 and 20.
        let divisions = [(0.255, 0.368), (0.511, 0.620), (0.787, 0.884)];
        let mults: Vec<f32> = divisions
            .iter()
            .map(|(gk, striker)| SaveModel::skill_multiplier(*gk, *striker))
            .collect();
        let spread = mults.iter().cloned().fold(f32::MIN, f32::max)
            - mults.iter().cloned().fold(f32::MAX, f32::min);
        assert!(
            spread <= 0.02,
            "an ordinary keeper facing an ordinary striker must resolve the same in \
             every division; got {mults:?} (spread {spread:.3})"
        );
    }

    /// ...but a mismatch inside one division must still be visible.
    /// Parity must not be bought by making every keeper the same keeper,
    /// which is what the earlier flat-multiplier attempts did.
    #[test]
    fn quality_still_separates_keepers_within_a_division() {
        let striker = 0.620;
        let weak = SaveModel::skill_multiplier(0.40, striker);
        let strong = SaveModel::skill_multiplier(0.65, striker);
        assert!(
            strong - weak >= 0.05,
            "a better keeper must still save more against the same striker; \
             weak {weak:.3} strong {strong:.3}"
        );
    }

    /// The pace term must be a SPREAD, not a tax. It was rebuilt because
    /// the old form was inert (see `SaveModel::speed_penalty`), and the
    /// first working version promptly moved the population save rate by
    /// nearly five points — restoring a dead axis must not also re-calibrate
    /// the game. An ordinary strike is the zero point.
    ///
    /// This also pins `ORDINARY_PACE` to `ORDINARY_STRIKE`: the two are one
    /// measurement expressed twice, and re-deriving the speed from the
    /// census without re-deriving the pace anchor is exactly how the
    /// population save rate walks off unnoticed.
    #[test]
    fn an_ordinary_strike_costs_the_keeper_nothing_on_pace() {
        for reflexes in [0.0f32, 0.55, 1.0] {
            let p = SaveModel::speed_penalty(SaveModel::ORDINARY_STRIKE, reflexes);
            assert!(
                p.abs() < 0.005,
                "an average-paced shot must be pace-neutral at reflexes {reflexes}, got {p:.3}; \
                 ORDINARY_PACE must equal pace_position(ORDINARY_STRIKE)"
            );
        }
        assert!(
            SaveModel::strike_power(SaveModel::ORDINARY_STRIKE).abs() < 1e-6,
            "the state machine's power term must be centred on the same strike"
        );
    }

    /// …and either side of it, power has to matter — in both directions.
    ///
    /// Monotone everywhere and STRICTLY so above `HARD_STRUCK`. Below that
    /// the curve is deliberately flat: a ball arriving under ~15 m/s gives
    /// the keeper time to set himself and how hard it was hit stops
    /// mattering, so 0.0 and 0.8 u/tick are worth the same. The strict
    /// half is what the post-shot expectation depends on — a clamped
    /// version of this curve made a rocket and a firm shot identical, and
    /// `expected_goal_on_target_reads_placement_power_and_height` is the
    /// test that catches it.
    #[test]
    fn pace_is_monotone_and_cuts_both_ways() {
        let mut previous = f32::MIN;
        for speed in [0.0f32, 0.8, 1.2, 2.0, 2.63, 3.2, 5.0, 8.0, 12.0] {
            let p = SaveModel::speed_penalty(speed, 0.55);
            assert!(
                p >= previous,
                "a harder strike must never cost the keeper LESS; \
                 {speed} u/tick gave {p:.3} against {previous:.3}"
            );
            if speed > SaveModel::HARD_STRUCK {
                assert!(
                    p > previous,
                    "above the set-yourself speed it must be strictly increasing; \
                     {speed} u/tick gave {p:.3} against {previous:.3}"
                );
            }
            previous = p;
        }
        assert!(
            SaveModel::speed_penalty(0.5, 0.55) < 0.0,
            "a tame effort must be EASIER than an ordinary one, not merely no harder"
        );
    }

    /// Reflexes are what a keeper answers pace with, so they have to be
    /// the thing that shrinks it.
    #[test]
    fn reflexes_halve_what_pace_takes_away() {
        let slow = SaveModel::speed_penalty(3.2, 0.0);
        let quick = SaveModel::speed_penalty(3.2, 1.0);
        assert!(slow > 0.0 && quick > 0.0);
        assert!(
            (quick / slow - 0.5).abs() < 0.01,
            "an elite reactor must give away half what a slow one does; \
             slow {slow:.3} quick {quick:.3}"
        );
    }

    /// Geometry still dominates placement: a shot at the limit of the
    /// keeper's reach must be much harder than one hit at him, whoever
    /// is in goal.
    #[test]
    fn stretch_beats_an_elite_keeper_more_than_skill_saves_him() {
        let t = SaveModel::NEUTRAL_THREAT;
        let elite_stretched = SaveModel::save_probability(1.0, 0.0, 0.0, 1.0, t, 0.0);
        let weak_centred = SaveModel::save_probability(0.0, 0.0, 0.0, 0.0, t, 0.0);
        assert!(
            elite_stretched < weak_centred,
            "a full-stretch shot must beat an elite keeper more often than a centred one \
             beats a weak keeper; elite {elite_stretched:.3} weak {weak_centred:.3}"
        );
    }

    // ── Post-shot expectation ───────────────────────────────────────

    /// The keeper's expectation must READ the strike. A corner-bound
    /// shot, a rocket and a ball lifted under the bar each have to be
    /// worth more than the tame equivalent, or `goals_prevented` is back
    /// to assuming every shot on target was the same shot — which is the
    /// bug the whole post-shot model exists to remove.
    #[test]
    fn expected_goal_on_target_reads_placement_power_and_height() {
        let tame = SaveModel::expected_goal_on_target(0.0, 4.0, 0.2, 150.0);
        let corner = SaveModel::expected_goal_on_target(22.0, 4.0, 0.2, 150.0);
        let rocket = SaveModel::expected_goal_on_target(0.0, 8.0, 0.2, 150.0);
        let lifted = SaveModel::expected_goal_on_target(0.0, 4.0, 2.2, 150.0);
        assert!(
            corner > tame,
            "placement must raise the expectation: tame {tame:.3} corner {corner:.3}"
        );
        assert!(
            rocket > tame,
            "power must raise the expectation: tame {tame:.3} rocket {rocket:.3}"
        );
        assert!(
            lifted > tame,
            "height must raise the expectation: tame {tame:.3} lifted {lifted:.3}"
        );
        // Placement is the dominant axis — that is what `STRETCH_PENALTY`
        // (0.58) against `HEIGHT_PENALTY` (0.10) says, and it is what
        // real post-shot models find too.
        assert!(
            corner - tame > lifted - tame,
            "placement must move the expectation more than height; \
             corner {corner:.3} lifted {lifted:.3} tame {tame:.3}"
        );
    }

    /// Bounded by construction, and the rating's difficulty clamp is
    /// derived from these bounds — if they move, `keeper::DIFFICULTY_MAX`
    /// has to move with them.
    #[test]
    fn expected_goal_on_target_stays_within_the_save_models_own_bounds() {
        for lateral in [0.0f32, 5.0, 15.0, 25.9, 26.1, 40.0] {
            for speed in [0.0f32, 3.0, 6.0, 12.0] {
                for height in [0.0f32, 1.0, 2.44, 4.0] {
                    let x = SaveModel::expected_goal_on_target(lateral, speed, height, 150.0);
                    assert!(
                        (1.0 - SaveModel::MAX_SAVE..=1.0 - SaveModel::MIN_SAVE).contains(&x),
                        "xGoT out of the save model's own range at \
                         lateral={lateral} speed={speed} height={height}: {x:.3}"
                    );
                }
            }
        }
    }

    /// It must not read the KEEPER. Nothing in the signature can carry
    /// him, and that is the point being pinned: the moment the
    /// expectation moves with the man it is measuring, a well-positioned
    /// keeper shrinks his own bar and cancels the advantage his
    /// positioning earned. Sign is measured from the goal CENTRE, so
    /// mirrored placements are worth exactly the same.
    #[test]
    fn expected_goal_on_target_is_symmetric_about_the_goal_centre() {
        for lateral in [1.0f32, 9.0, 18.0, 27.0] {
            let left = SaveModel::expected_goal_on_target(-lateral, 5.0, 1.0, 150.0);
            let right = SaveModel::expected_goal_on_target(lateral, 5.0, 1.0, 150.0);
            assert_eq!(
                left.to_bits(),
                right.to_bits(),
                "mirrored strikes must be worth the same at lateral {lateral}"
            );
        }
    }
}
