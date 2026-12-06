//! **Delivering a decided aerial contest** — the arm the aerial contest
//! finishes through, for a cross and a corner alike.
//!
//! It used to end with a straight write of `b.position`, which is the
//! "ball teleports on corners" report. The result now reaches the winner
//! on the ball's own flight, or turned the last stride onto him, and is
//! applied on arrival.

use crate::r#match::engine::ball::ball::Ball;
#[cfg(feature = "match-logs")]
use crate::r#match::engine::ball::ball::teleport as tc;
use crate::r#match::engine::ball::ball::{
    AerialDelivery, AerialOutcome, AerialReach, DeliveryIntent, FlightProtection, KICKABLE_DISTANCE,
};
use crate::r#match::engine::engine::*;
#[cfg(feature = "match-logs")]
use crate::mid_run_diag::HEADED_BEHIND_FIRED;
use nalgebra::Vector3;
use std::env::var;
#[cfg(feature = "match-logs")]
use std::sync::atomic::Ordering;

/// The resolved shape of one aerial delivery: who it is for, where it is
/// aimed, and what he will do when it arrives.
struct AerialDeliveryPlan {
    winner_pos: Vector3<f32>,
    winner_id: u32,
    head_height: f32,
    target: Vector3<f32>,
    outcome: AerialOutcome,
    outcome_is_header: bool,
}

impl<const W: usize, const H: usize> FootballEngine<W, H> {
    /// How far short of the winner a cross is aimed, in units. 1.2u
    /// (15 cm) sits inside every role's heading reach, including the
    /// midfielder's 2.0u.
    pub(crate) const CROSS_DROP_BEHIND: f32 = 1.2;

    /// Does this defensive header go BEHIND for a corner rather than
    /// upfield? See the call site in [`resolve_cross_contest`].
    ///
    /// Depth decides it, because depth is what removes the option: a
    /// header met on the edge of the area can be sent anywhere, one met
    /// on the six-yard line with the ball travelling across you can only
    /// go one way. The share rises steeply as the goal line approaches
    /// and is zero outside the area, so ordinary defensive headers in and
    /// around the box still play the ball out as they always did.
    /// Put the ball over the defender's own byline, wide of the post.
    ///
    /// The other half of [`heads_it_behind`](Self::heads_it_behind) and of
    /// the corner contest's cleared branch: once the decision is taken,
    /// both need the same hooked, high, short trajectory, and both need it
    /// to finish OUTSIDE the posts — a clearance across the face of goal
    /// is an own goal, not a clearance.
    /// Send a decided aerial contest's ball to the man who won it — by
    /// flying it there, not by writing it onto his head.
    ///
    /// # The teleport this replaces
    ///
    /// Both contests used to finish with `b.position = winner_pos - dir *
    /// n`. Measured over 40 matches at level 14 with the whole-tick
    /// relocation census, `resolve_corner_contest` alone was **1.9
    /// relocations a match at a mean of 25 m, every one of them large
    /// enough for a replay to show** — the largest thing left in the
    /// engine moving the ball with no flight under it that is not a
    /// restart placing a dead ball on its spot. That is the "the ball
    /// teleports on corners" report, exactly.
    ///
    /// The duel stays where it was. What changes is that its result is
    /// now delivered by [`Ball::ballistic_launch_arriving_at`], which
    /// solves the arc that puts the ball on the winner's head at
    /// `arrival_height` **on the way down**, and the outcome is applied
    /// when the ball gets there. See [`AerialDelivery`].
    ///
    /// `behind` is how far short of the winner the ball is aimed, in
    /// units — the two contests use different values and the difference
    /// is load-bearing (a midfielder's heading reach is 2.0u, which the
    /// corner's own 2.0u drop sat exactly on the boundary of).
    /// Ticks of slack past the solved flight before the delivery is
    /// abandoned. Half a second: the winner is running while the ball is
    /// in the air, so the arrival test has to tolerate him being a
    /// stride from where the arc was solved to.
    const DELIVERY_GRACE_TICKS: u64 = 50;

    pub(crate) fn deliver_to_winner(
        field: &mut MatchField,
        winner_idx: usize,
        attacked_goal: Vector3<f32>,
        previous_owner: Option<u32>,
        behind: f32,
        intent: DeliveryIntent,
        force_heading: bool,
        source: usize,
    ) {
        // Read only by the arming census.
        #[cfg(not(feature = "match-logs"))]
        let _ = source;
        let plan = Self::aerial_delivery_plan(field, winner_idx, attacked_goal, behind, intent);
        field.ball.current_owner = None;
        field.ball.previous_owner = previous_owner;
        if plan.outcome_is_header {
            // Every heading state reads this to take a clean-contact roll
            // instead of re-deciding the duel. Set at the strike rather
            // than on arrival because the winner's own state machine uses
            // it to decide to go and attack the ball in the first place.
            field.ball.aerial_contest_winner = Some(plan.winner_id);
        }

        let kept = Self::kept_delivery_flight(field, &plan);
        // Not lifted again: it carries on at about its own pace and drops
        // the last of the way onto him, which is his stride to meet it.
        let launch = Ball::ballistic_launch_arriving_at(field.ball.position, plan.target, 0.0);

        #[cfg(feature = "match-logs")]
        Self::note_delivery_arming(source, &field.ball, &plan, kept, launch);

        if let Some((velocity, aim, ticks)) = kept
            .map(|(drop, ticks)| (field.ball.velocity, drop, ticks))
            .or_else(|| launch.map(|(velocity, ticks)| (velocity, plan.target, ticks)))
        {
            Self::arm_aerial_delivery(field, plan, velocity, aim, ticks, force_heading);
        } else {
            Self::apply_aerial_outcome_now(field, plan, force_heading);
        }
    }

    /// The winner, the aim point and the outcome the delivery is solved
    /// for. Pure geometry: no ball state is written here.
    fn aerial_delivery_plan(
        field: &MatchField,
        winner_idx: usize,
        attacked_goal: Vector3<f32>,
        behind: f32,
        intent: DeliveryIntent,
    ) -> AerialDeliveryPlan {
        let winner_pos = field.players[winner_idx].position;
        let winner_id = field.players[winner_idx].id;
        let to_goal = attacked_goal - winner_pos;
        let dir = if to_goal.magnitude() > 0.01 {
            to_goal.normalize()
        } else {
            Vector3::new(1.0, 0.0, 0.0)
        };
        // He heads it where it reaches him: at head height, or lower if it
        // is already coming in under that.
        let head_height = (field.ball.position.z - 0.3).clamp(1.2, AerialReach::ATTACKED);
        let target = Vector3::new(
            winner_pos.x - dir.x * behind,
            winner_pos.y - dir.y * behind,
            head_height,
        );
        // The calibrated hang, unchanged: −0.02 m/tick walks the ball down
        // through the [1.4, 2.5] heading band over ~40 ticks, and 0.12
        // u/tick of goalward drift keeps it inside the 6u header reach for
        // all of them, so ANY winner's state machine gets a valid tick.
        //
        // Each intent becomes the outcome that will be struck WHERE THE
        // BALL ARRIVES — the geometry of a hook and of a clearance both
        // depend on where he actually meets it, which is not where the
        // contest was decided. See [`DeliveryIntent`].
        let outcome_is_header = matches!(intent, DeliveryIntent::Header);
        let outcome = match intent {
            DeliveryIntent::Header => AerialOutcome::Header {
                drift: Vector3::new(dir.x * 0.12, dir.y * 0.12, -0.02),
            },
            DeliveryIntent::HookedBehind => AerialOutcome::HookedBehind {
                attacked_goal,
                field_height: field.size.height as f32,
            },
            // `clear_apex` and not `apex`: the outer one is the height of
            // the DELIVERY to him, this is the height of the clearance he
            // strikes when it gets there.
            DeliveryIntent::Cleared {
                range,
                apex: clear_apex,
                turn,
            } => AerialOutcome::Cleared {
                attacked_goal,
                range,
                apex: clear_apex,
                turn,
            },
        };

        AerialDeliveryPlan {
            winner_pos,
            winner_id,
            head_height,
            target,
            outcome,
            outcome_is_header,
        }
    }

    /// **A ball already in the heading band is not launched again.**
    ///
    /// The contest fires on a ball descending through [1.5, 2.9] m with
    /// the winner a stride and a jump from where it comes down, and a
    /// second launch there is a ball nobody touched taking off again.
    ///
    /// Measured over 200 matches before this existed, per arming:
    ///
    /// | source | armed at | to travel | turned | peak |
    /// |---|---|---|---|---|
    /// | corner won | 2.07 m | 27.3 m | 6° | 7.07 m |
    /// | corner behind | 2.07 m | 23.2 m | 3° | 7.07 m |
    /// | **open cross** | **2.82 m** | **3.0 m** | **41°, 19% past 90°** | **6.82 m** |
    ///
    /// Four metres straight up to travel three, 4.45 times a match,
    /// with nobody within a stride of it. That is the reported *"the
    /// ball bounces off an invisible object above the player"*.
    ///
    /// The ball is already where the delivery was going to put it, so
    /// it keeps its own flight and the delivery is aimed at where that
    /// flight actually arrives. `PlayerReach::can_strike` at the
    /// arrival is still what makes the winner reach it, and the
    /// deadline is still what ends it if he never does.
    ///
    /// `OF_DELIVERY_RELAUNCH=1` restores the unconditional launch.
    fn kept_delivery_flight(
        field: &MatchField,
        plan: &AerialDeliveryPlan,
    ) -> Option<(Vector3<f32>, u32)> {
        if MatchContext::delivery_relaunch_flat() {
            return None;
        }
        // Descending, and no higher than a man can head it: this
        // contest was resolved in mid-flight, not at a strike.
        field
            .ball
            .natural_drop(AerialReach::ATTACKED)
            .filter(|_| field.ball.velocity.z <= 0.0 && field.ball.position.z <= AerialReach::HIGHEST)
            // …and only if it comes down on him. A man a stride off its
            // line who has won it meets it; left on its own flight it
            // dropped beside him and nobody headed it.
            .filter(|(drop, _)| (drop - plan.winner_pos).xy().norm() <= KICKABLE_DISTANCE)
    }

    /// Arm a delivery that has a flight to run: the ball keeps the solved
    /// velocity and the outcome waits on `aerial_delivery`.
    fn arm_aerial_delivery(
        field: &mut MatchField,
        plan: AerialDeliveryPlan,
        velocity: Vector3<f32>,
        aim: Vector3<f32>,
        ticks: u32,
        force_heading: bool,
    ) {
        #[cfg(feature = "match-logs")]
        tc::TeleportCensus::note_delivery_armed(ticks);
        let b = &mut field.ball;
        b.velocity = velocity;
        // Hold the loose-ball machinery off for the whole flight:
        // `in_flight_state > 0` is what keeps `check_ball_ownership`
        // from handing a travelling delivery to whoever is nearest.
        b.flags.in_flight_state = ticks as usize + Self::DELIVERY_GRACE_TICKS as usize;
        b.aerial_delivery = Some(AerialDelivery {
            winner_id: plan.winner_id,
            target: aim,
            outcome: plan.outcome,
            arrival_height: plan.head_height,
            deadline_tick: b.current_tick_cached + ticks as u64 + Self::DELIVERY_GRACE_TICKS,
            force_heading,
        });
    }

    /// Neither arm has anything to fly: the ball is not in the band, and
    /// it is already standing on the target so there is no arc to solve
    /// either. Apply the outcome now; the "relocation" is under a unit.
    fn apply_aerial_outcome_now(
        field: &mut MatchField,
        plan: AerialDeliveryPlan,
        force_heading: bool,
    ) {
        // A `Header` outcome is a HOLD in the heading band, over
        // in a tick — its own guard (`aerial_contest_winner`) is
        // what protects it. A `HookedBehind` is a real 5 m arc,
        // and the window has to cover it or the states are sent
        // at a ball still climbing. See
        // [`FlightProtection::for_launch`].
        let b = &mut field.ball;
        b.flags.in_flight_state = match plan.outcome {
            AerialOutcome::Header { drift } => {
                b.velocity = drift;
                1
            }
            AerialOutcome::HookedBehind {
                attacked_goal,
                field_height,
            } => {
                b.record_aerial_contact(plan.winner_id);
                #[cfg(feature = "match-logs")]
                HEADED_BEHIND_FIRED.fetch_add(1, Ordering::Relaxed);
                b.velocity = Ball::hook_behind_velocity(b.position, attacked_goal, field_height);
                FlightProtection::for_launch(b.velocity, b.position.z)
            }
            // …and so is a headed clear: a 6 m arc that has to
            // travel twenty metres, which nothing may claim off
            // him while it is still going up.
            AerialOutcome::Cleared {
                attacked_goal,
                range,
                apex: clear_apex,
                turn,
            } => {
                b.record_aerial_contact(plan.winner_id);
                b.velocity = Ball::skew(
                    Ball::headed_clear_velocity(b.position, attacked_goal, range, clear_apex),
                    turn,
                );
                FlightProtection::for_launch(b.velocity, b.position.z)
            }
            AerialOutcome::HeadedAway { velocity, .. } => {
                b.record_aerial_contact(plan.winner_id);
                b.velocity = velocity;
                FlightProtection::for_launch(b.velocity, b.position.z)
            }
        };
        // There is no delivery to carry the heading transition, so
        // it is stashed straight away — the arrival is now.
        if force_heading {
            b.pending_aerial_strike = Some(plan.winner_id);
        }
    }

    /// What the arming ACTUALLY did, not what the unused arc would have
    /// done — booked at the strike, in the units the census reads.
    #[cfg(feature = "match-logs")]
    fn note_delivery_arming(
        source: usize,
        b: &Ball,
        plan: &AerialDeliveryPlan,
        kept: Option<(Vector3<f32>, u32)>,
        launch: Option<(Vector3<f32>, u32)>,
    ) {
        /// Metres per game unit on the horizontal axes — the census
        /// reports distances in metres and these two are in units.
        const M_PER_U: f32 = 0.125;
        /// Under this the ball is not meaningfully travelling, so the
        /// arc it is given cannot be said to have TURNED it.
        /// 0.05 u/tick is 0.6 m/s.
        const ARMED_IN_FLIGHT: f32 = 0.05;

        // What the arming ACTUALLY did, not what the unused arc would
        // have done: a flight that is kept turns the ball by nothing
        // and peaked before it ever got here.
        let flat = Vector3::new(b.velocity.x, b.velocity.y, 0.0);
        let moving = flat.norm() > ARMED_IN_FLIGHT;
        let turn = launch
            .filter(|_| kept.is_none())
            .map(|(v, _)| Vector3::new(v.x, v.y, 0.0))
            .filter(|to| moving && to.norm() > 1.0e-4)
            .map(|to| flat.angle(&to).to_degrees())
            .unwrap_or(0.0);
        let peak = b.position.z;
        tc::TeleportCensus::note_delivery_arming(
            source,
            moving,
            turn,
            b.position.z,
            peak,
            (plan.target.x - b.position.x).hypot(plan.target.y - b.position.y) * M_PER_U,
            b.natural_drop(AerialReach::ATTACKED).map(|(drop, _)| {
                (drop.x - plan.winner_pos.x).hypot(drop.y - plan.winner_pos.y) * M_PER_U
            }),
            kept.is_some(),
        );
    }

    pub(crate) fn hook_it_behind(
        field: &mut MatchField,
        from: Vector3<f32>,
        attacked_goal: Vector3<f32>,
    ) {
        #[cfg(feature = "match-logs")]
        HEADED_BEHIND_FIRED.fetch_add(1, Ordering::Relaxed);
        let field_height = field.size.height as f32;
        // The geometry lives on `Ball` so this and the arrival of an
        // `AerialDelivery` that resolved to `HookedBehind` strike the
        // same clearance. See `Ball::hook_behind_velocity`.
        let velocity = Ball::hook_behind_velocity(from, attacked_goal, field_height);

        let b = &mut field.ball;
        // ⚠ NO POSITION WRITE. The only caller left passes the BALL's own
        // position as `from` (`resolve_cross_contest`'s cleared branch),
        // so the header happens where the ball is. The corner contest used
        // to pass the CLEARER's position with the ball still at the flag,
        // which wrote it the width of the box in one tick; that path now
        // flies the delivery to him first.
        b.velocity = velocity;
        b.current_owner = None;
        // A hooked header goes up 5 m and hangs. `1` said it was
        // back in play on the next tick, so the states asking
        // `!is_in_flight()` were sent at a ball still climbing —
        // see [`FlightProtection::for_launch`].
        b.flags.in_flight_state = FlightProtection::for_launch(velocity, b.position.z);
        b.pass_target_player_id = None;
        b.clear_pending_pass_metadata();
    }

    pub(crate) fn heads_it_behind(
        header_at: Vector3<f32>,
        attacked_goal: Vector3<f32>,
        field_width: f32,
        context: &mut MatchContext,
    ) -> bool {
        /// Outside this there is always a way out. 150u ≈ 18.75 m.
        const BEHIND_DEPTH: f32 = 150.0;

        // ⚠ The curve was re-shaped 2026-08-31 against the measured
        // resolve-depth distribution, exactly as the old warning here
        // demanded. The previous form (`0.55 · urgency²` over a 130u
        // window) was quadratic in a variable that is ~0.0-0.26 where
        // contests actually resolve (12-16 m out — the drop zones of
        // floated and whipped deliveries), so it returned **~1%** and
        // the corner-source census had "delivery HOOKED behind" at
        // 0.45/match against the real ~3.5-4 of a ~10.4-corner match.
        // The defender who wins that header is facing his own goal
        // with the ball whipped across him — heading it behind is the
        // NORMAL outcome under pressure at that depth, not a goal-line
        // desperation. On the line he has no choice left, so the share
        // there is all of them: ~29% at 12 m and ~10% at 16 m, which put
        // 15% of the engine's ~18 headed clears a match behind (2.7 a
        // match, 300 matches at L14) against the real ~3.5-4 above. At
        // 0.50 it was 7%, half the share this curve was written for.
        // `OF_BEHIND_LINE` overrides the at-line share for titration.
        let depth = (header_at.x - attacked_goal.x).abs();
        if depth > BEHIND_DEPTH || field_width <= 0.0 {
            return false;
        }
        // 1.0 on the goal line, 0 at the edge of the window.
        let urgency = 1.0 - depth / BEHIND_DEPTH;
        context
            .rng
            .bernoulli(Self::behind_at_line() * urgency.powf(1.2))
    }

    /// Share of headed clears that go behind when the header is right
    /// on the goal line. `OF_BEHIND_LINE` overrides for titration.
    fn behind_at_line() -> f32 {
        use std::sync::OnceLock;
        static V: OnceLock<f32> = OnceLock::new();
        *V.get_or_init(|| {
            var("OF_BEHIND_LINE")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(1.0)
        })
    }
}
