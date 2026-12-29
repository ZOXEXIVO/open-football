use crate::r#match::engine::context::PenaltyArea;
use crate::r#match::{DefensiveDuty, StateProcessingContext};
use nalgebra::Vector3;

/// Where a player's engagement with the ball carrier starts, where the
/// challenge actually goes in, and where he lets the carrier go.
///
/// # Why this exists
///
/// Every role had its own pair of numbers for the same decision, and in
/// every case the two overlapped. Defenders committed to `Tackling` inside
/// 25u and broke off outside 10u; midfielders committed inside **50u**;
/// forwards inside 30u. A carrier anywhere in the overlap satisfied both
/// the commit and the break-off condition at once, so the player
/// alternated between the two states on consecutive AI ticks. Measured
/// per match: `Defender: Tackling` was entered and left within a single
/// tick **100% of the time**, and the three role pairs together ran ~36k
/// round trips (`dev_match trace`). Across a 30-match batch the `Tackling`
/// states were entered 2.05 MILLION times to produce 14k actual
/// challenges — 142 entries per attempt.
///
/// # The rule
///
/// Three ordered distances, shared by every role, because none of this is
/// role-specific — it is how close two people have to be for one to
/// challenge the other. `COMMIT` is where the player decides to engage;
/// inside `CONTACT` the challenge is made; between them he simply keeps
/// closing, which is what the `Tackling` states' own Pursuit velocity has
/// always done. Only once the carrier is past `DISENGAGE` — outside the
/// distance that triggered the commitment in the first place — does he
/// break off. The ordering `CONTACT < COMMIT < DISENGAGE` is what makes
/// the hand-off one-way instead of a two-cycle.
pub struct TackleEngagement;

impl TackleEngagement {
    /// Two standing players have half a metre between their centres
    /// at shoulder contact. The remaining gap measures reach.
    pub const SHOULDER: f32 = 4.0;

    pub fn proximity(distance: f32, reach: f32) -> f32 {
        ((reach - distance) / (reach - Self::SHOULDER)).clamp(0.0, 1.0)
    }

    /// Contact range — the challenge itself (~1.25 m). Unchanged from the
    /// defenders' original threshold, so how and when a tackle is actually
    /// attempted is untouched.
    pub const CONTACT: f32 = 10.0;
    /// Close enough to commit to engaging (~2 m). A player further out
    /// than this presses the space rather than diving in.
    ///
    /// The roles previously used 25u, 30u and 50u — the last of these
    /// (~6 m) a distance at which nobody can challenge anybody. Tightening
    /// to contact range itself was tried and is worse: it costs goals
    /// (2.03 → 1.40 per match over 30) without touching the tackle count,
    /// which turns out to be insensitive to this distance — successful
    /// tackles held at 92.8/team across 25u, 16u and 10u commits. The
    /// engine's tackle VOLUME lives in the attempt model, not in the
    /// engagement geometry, and is left alone here.
    pub const COMMIT: f32 = 16.0;
    /// The carrier has got away (~3 m) — break off. Strictly outside
    /// `COMMIT`; that gap is what makes the hand-off one-way, and it is
    /// where the containment run lives: a player who has committed keeps
    /// closing through this band instead of being handed back out of the
    /// state on the tick after he entered it.
    pub const DISENGAGE: f32 = 24.0;

    /// Should this player commit to a challenge on a carrier at `distance`?
    ///
    /// Distance is the smallest part of it. The other two conditions are
    /// the ones every `Tackling` state checks on ENTRY and hands the
    /// player straight back out on — so `Pressing` has to check them
    /// before sending him, or the pair is a two-cycle by construction:
    ///
    ///   * the per-player tackle cooldown. A player who has just lunged
    ///     cannot lunge again, so `Tackling` returns him immediately.
    ///     Containing on his feet is also the right football answer.
    ///   * the closest-teammate duel gate. Only the designated engager
    ///     challenges; everyone else covers. `Forward: Pressing <->
    ///     Forward: Tackling` ran ~6,100 round trips a match purely on
    ///     this one — the forward was committed by distance, refused by
    ///     the duel gate, and sent back to be committed again.
    ///
    /// Neither check changes how many tackles are ATTEMPTED — both were
    /// already enforced inside `Tackling` before any attempt is rolled.
    /// They only stop the state being entered to be left again.
    /// …and the duel gate has to accept the TEAM PLAN's answer, not only
    /// the chase election's.
    ///
    /// `is_best_player_to_chase_ball` asks the chase table, which prices
    /// the race to the ball in time. That is the right question for a
    /// loose ball nobody owns, and the wrong one entirely for "who challenges
    /// the man carrying the ball at our box", where the defender is by
    /// definition the man. Measured, it inverted the whole ladder:
    /// **0.47 tackles per defender per match against 3.01 per forward**,
    /// with a real distribution of ~1.6 / ~1.0 the other way up, and
    /// `Defender: Tackling` below 0.25% of all ticks.
    ///
    /// `DefensivePlan` already nominates exactly one engager per side,
    /// by distance and with no positional thumb on the scale, and every
    /// other part of the defensive model treats that nomination as
    /// authoritative. Accepting it here is what lets the nominated man
    /// actually go in.
    pub fn should_commit(ctx: &StateProcessingContext, distance: f32) -> bool {
        distance < Self::COMMIT && ctx.player.can_attempt_tackle() && Self::may_engage_carrier(ctx)
    }

    /// **Who is allowed to challenge the man on the ball.**
    ///
    /// One engager in open play — it is what stopped four defenders
    /// converging on one carrier and rolling four independent foul
    /// chances — and two inside our own area, where every defence in
    /// football goes man-to-man because the cost of losing him is a goal.
    ///
    /// The chase election is the fallback and not an alternative: a race
    /// to the ball priced in time is the right question for a loose ball
    /// and the wrong one entirely for
    /// "who challenges the man carrying the ball at our box", where the
    /// defender is by definition the man. Read as an alternative it
    /// measured **2.74 tackles per forward per match against a real
    /// ~0.8**, with defenders on 1.37 against ~1.6. The plan nominates
    /// nobody for a ball at rest by design, which is exactly the case the
    /// election is left to answer.
    /// The nearest outfielder to a carrier who has run into him can also
    /// take over when the nominated presser is outside the release
    /// distance. This handles a carrier beating the press between plan
    /// refreshes.
    ///
    /// Inside the area, allow help only while the first defender is
    /// still closing. Keep a second defender on his marked runner.
    /// The local check also lets a nearby player intervene when the
    /// planned presser is too far away to challenge.
    pub fn may_engage_carrier(ctx: &StateProcessingContext) -> bool {
        Self::is_nominated_presser(ctx)
            || ctx.player().defensive().is_box_emergency_for_me()
            || Self::carrier_ran_into_him(ctx)
            || (ctx.team().defensive_plan().presser().is_none()
                && ctx.team().is_best_player_to_chase_ball())
    }

    /// A carrier running into an outfielder, whatever his position, cannot
    /// be protected by a distant pressing assignment. Only the nearest
    /// outfielder may take over, and an existing presser within engagement
    /// range keeps the duel.
    fn carrier_ran_into_him(ctx: &StateProcessingContext) -> bool {
        if ctx
            .player
            .tactical_position
            .current_position
            .is_goalkeeper()
        {
            return false;
        }
        let Some(carrier) = ctx.players().opponents().with_ball().next() else {
            return false;
        };
        let distance = carrier.distance(ctx);
        // Keep permission through the same release band as Tackling.
        if distance >= Self::DISENGAGE {
            return false;
        }
        let presser = ctx.team().defensive_plan().presser();
        !ctx.players().teammates().all().any(|mate| {
            if mate.tactical_positions.is_goalkeeper() {
                return false;
            }
            let gap = (mate.position - carrier.position).magnitude();
            (Some(mate.id) == presser && gap < Self::DISENGAGE)
                || gap < distance
                || (gap == distance && mate.id < ctx.player.id)
        })
    }

    /// True when the team plan has made this player the engager.
    pub fn is_nominated_presser(ctx: &StateProcessingContext) -> bool {
        matches!(ctx.team().my_duty(), DefensiveDuty::Press)
    }
}

/// Where a marker goes to his man, and where he gives him up.
///
/// # Why this exists
///
/// The same defect [`TackleEngagement`] was built to remove, in the
/// marking states, and left in place for a documented reason that has
/// since stopped being true.
///
/// `DefenderRunningState` broke shape to go and mark a man at 150u
/// (18.75 m); `DefenderMarkingState` gave him up at
/// `ideal_marking_distance * 2` — **14-28u, i.e. 1.75-3.5 m**. Every man
/// between the two satisfied both conditions at once, so the pair ran as
/// a two-tick oscillator: measured with `dev_match trace`, ~191,000
/// `Running <-> Marking` loops across three matches, an order of
/// magnitude above anything else in the engine. The midfield had the same
/// break with the numbers closer together (enter at 150u, give up at
/// `MAX_GUARD_RANGE` 100u).
///
/// **The old release figure was a STEERING distance being used as a state
/// boundary.** `ideal_marking_distance` is how close a marker wants to
/// stand — 1.75-3.5 m, correct — and has nothing to say about when he
/// abandons the man. Using it as the exit meant a defender who was doing
/// his job perfectly well from four metres was handed out of the state on
/// the next tick.
///
/// # Why it is safe to close now, when it was not before
///
/// `defensive_shape_ownership` records this pair being closed
/// hysteretically once before and REVERTED: the loop went away but the
/// match got worse on every axis (goals 4.4 → 5.2), because pinning a
/// defender in `Marking` let him follow his man clean out of the line.
/// Two things have changed since:
///
///   * `DefensiveLine::hold_shape` is now applied inside `Marking`'s own
///     steering, so the target he is pinned onto is clamped to his zone.
///     That is exactly the "until `Marking`'s own steering is shape-safe"
///     condition the revert note left open.
///   * `Marking` now takes the man the **team plan** assigned rather than
///     re-picking one locally every tick. The earlier experiment pinned
///     defenders onto a locally-chosen argmax that swapped between
///     candidates on sub-metre movement — pinning made that worse by
///     construction. An assigned man is exclusive, and was chosen because
///     this defender was the nearest free body to him.
///
/// The ordering `ENGAGE < RELEASE` is the whole point, and it is the same
/// invariant `TackleEngagement` documents: a state whose give-up
/// condition overlaps its own entry condition is a two-cycle.
pub struct MarkEngagement;

impl MarkEngagement {
    /// Close enough that a marker breaks shape to go to his man (~19 m).
    /// Unchanged — this is the figure both `Running` states already used.
    pub const ENGAGE: f32 = 150.0;
    /// …and far enough that he has genuinely lost him (~25 m). Strictly
    /// outside `ENGAGE`, so the hand-off is one-way.
    pub const RELEASE: f32 = 200.0;

    /// Give a nearby runner his marker before a second player closes
    /// the ball. At the top of the area a cutback receiver can check
    /// back a few steps without losing that marker.
    pub(crate) fn box_threat(
        area: PenaltyArea,
        ball: Vector3<f32>,
        man: Vector3<f32>,
        velocity: Vector3<f32>,
    ) -> bool {
        if area.contains(&man) {
            return true;
        }
        if (ball - man).xy().norm_squared() > Self::ENGAGE.powi(2) {
            return false;
        }
        const RUN_TICKS: f32 = 100.0; // one second at the current pace
        let at_edge = (man.x - man.x.clamp(area.min.x, area.max.x)).abs()
            <= TackleEngagement::DISENGAGE
            && (area.min.y..=area.max.y).contains(&man.y);
        (at_edge && area.contains(&ball)) || area.contains(&(man + velocity * RUN_TICKS))
    }
}
