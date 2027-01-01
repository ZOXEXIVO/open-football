use crate::club::player::skills::GoalkeeperSpeedContext;
use crate::r#match::goalkeepers::states::shared::{
    ActivityIntensity, GoalkeeperCondition, KeeperDelivery, KeeperGoalKick, KeeperRead,
    KeeperSweepLimit, ReadLevel, Reading,
};
use crate::r#match::player::keeper_motion::KeeperMotion;
use crate::r#match::player::strategies::players::ops::goalkeeper_skill::GoalkeeperSkillProfile;
use crate::r#match::player::strategies::shared::states::{LooseBallChase, LooseBallSeparation};
use crate::r#match::{
    ConditionContext, StateChangeResult, StateProcessingContext, StateProcessingHandler,
    SteeringBehavior,
};
#[cfg(feature = "match-logs")]
use crate::mid_run_diag::KeeperChaseDiag;
use nalgebra::Vector3;

#[derive(Default, Clone)]
pub struct GoalkeeperTakeBallState {}

impl StateProcessingHandler for GoalkeeperTakeBallState {
    fn process(&self, ctx: &StateProcessingContext) -> Option<StateChangeResult> {
        // He has won the race, or something bigger than the race has come
        // up: the read above the loose ball. What happens to a ball he has
        // won is decided there, not by jogging home with it at his feet —
        // and his but beyond his feet is still the chase, so that door
        // leaves him here. A shot struck at his goal stops the chase: every
        // sibling state that can leave him off his line read it and this
        // one did not, so a keeper who had committed to a loose ball kept
        // sprinting at it for the whole flight — measured on recordings,
        // long-range goals whose entire keeper state track reads
        // `Take Ball`.
        match KeeperRead::above(ctx, ReadLevel::LooseBall) {
            Reading::Go(change) => {
                Self::note_exit(ctx, 4);
                return Some(change);
            }
            Reading::Mine => return None,
            Reading::Clear => {}
        }

        // Close enough to gather — if it is his to gather, the question
        // every other door into a claim asks. A dead ball is nobody's, so
        // the man waiting over his own goal kick stays here instead of
        // catching it and then catching it again when it is handed to him.
        if let Some(gather) = KeeperRead::gather(ctx) {
            Self::note_exit(ctx, 5);
            return Some(gather);
        }

        // Somebody has it — or he has just played it himself, which is the
        // same statement about whose ball it is. See [`KeeperDelivery`];
        // the restart taker is exempt inside the predicate, so a keeper
        // walking to his own goal kick is untouched by this.
        if ctx.ball().is_owned() {
            Self::note_exit(ctx, 1);
            return KeeperRead::from(ctx, ReadLevel::Threat).go();
        }
        if KeeperDelivery::is_his(ctx) {
            Self::note_exit(ctx, 2);
            return KeeperRead::from(ctx, ReadLevel::Threat).go();
        }
        if ctx.tick_context.ball.restart_taker != Some(ctx.player.id)
            && ctx.tick_context.ball.pass_target != Some(ctx.player.id)
            // He may have no time to plant at the predicted meeting
            // point and still be running across to block the goal line.
            && !KeeperRead::can_sweep(ctx)
            && KeeperMotion::goal_line_cover(ctx).is_none()
        {
            Self::note_exit(ctx, 3);
            return KeeperRead::from(ctx, ReadLevel::Threat).go();
        }

        // ⚠ **Neither timeout applies to the taker of a restart.**
        //
        // Both were written for a keeper who has come off his line after a
        // loose ball and lost the race: giving up after a couple of
        // seconds and going back to his goal is right, because somebody
        // else has the ball. A goal kick is the opposite situation. He is
        // the only man on the pitch allowed to touch it, nobody is racing
        // him, and it may be lying four metres behind his own goal after
        // running out — a walk that comfortably exceeds 200 ticks.
        //
        // Time him out and `clamp_sweep_range` in `Standing` steers him
        // straight back in front of his goal, the 40-tick `TakeMe` nudge
        // drags him out again, and the pair runs as a two-cycle until the
        // patience bound teleports the ball to him — which is the artefact
        // the walk exists to remove. Same shape as the `RestartHold`
        // exemption from the loose-ball election, and for the same reason:
        // a dead ball is not a loose ball.
        if ctx.tick_context.ball.restart_taker != Some(ctx.player.id) {
            // A long through ball can take more than 120 decisions to
            // arrive. The live race above still has him getting there.
            if ctx.in_state_time > 120
                && ctx.ball().distance() > 10.0
                && !(KeeperRead::sweeping(ctx) && KeeperRead::incoming(ctx))
            {
                Self::note_exit(ctx, 6);
                return KeeperRead::from(ctx, ReadLevel::Threat).go();
            }

            // Hard timeout after 200 ticks regardless
            if ctx.in_state_time > 200 {
                Self::note_exit(ctx, 6);
                return KeeperRead::from(ctx, ReadLevel::Threat).go();
            }
        }

        None
    }

    fn velocity(&self, ctx: &StateProcessingContext) -> Option<Vector3<f32>> {
        // Where the ball can be MET, and never past the edge of his own
        // ground. `process` decides when the chase is over; the
        // containment here is what stops him overrunning it and then
        // having to sprint back, which is the version of the same bug
        // that shows from the stands as a keeper with his back to the
        // play. The restart taker is exempt for the reason given there.
        //
        // He used to be steered at the ball's live position by a bare
        // `Seek` — the purest tail chase in the engine, with no lead of
        // any kind — and the loose-ball chase census measured him aimed
        // ahead of the ball on 10% of samples against the outfield's
        // 34%. `KeeperSweepLimit` still has the last word on how far out
        // he may go; this only decides where he is going.
        //
        // **The goal kick's run-up.** While the restart holds a mark for
        // him he walks to it and stands on it — the ball is placed and is
        // going nowhere. Once the mark is gone he is running in, and the
        // chase steering below is exactly the run. See `KeeperGoalKick`.
        if ctx.tick_context.ball.restart_taker == Some(ctx.player.id)
            && let Some(mark) = ctx.tick_context.ball.restart_mark
        {
            if ctx.tick_context.ball.restart_set
                || (ctx.player.position - mark).magnitude() < KeeperGoalKick::MARK_REACH * 0.5
            {
                return Some(Vector3::zeros());
            }
            return Some(
                SteeringBehavior::Arrive {
                    target: mark,
                    slowing_distance: 6.0,
                }
                .calculate(ctx.player)
                .velocity
                    * KeeperGoalKick::BACKING_PACE,
            );
        }
        let target = KeeperMotion::meeting(ctx);
        let target = if ctx.tick_context.ball.restart_taker == Some(ctx.player.id) {
            target
        } else {
            KeeperSweepLimit::contain(ctx, target, &GoalkeeperSkillProfile::from_ctx(ctx))
        };

        // A keeper sprinting off their line to claim a loose ball moves
        // like one rushing out, not like one shuffling along the six-yard
        // box. `Seek` caps at the OUTFIELD base speed, and the movement
        // integrator then applies the goalkeeper `Active` ceiling — so
        // without scaling here the ceiling can never bind and the keeper
        // arrives at walking pace. Scale by the same agility/acceleration
        // profile the ceiling is derived from, capped so this stays a
        // ceiling-filling multiplier and never outruns it.
        let gk_ceiling = ctx.player.skills.goalkeeper_max_speed(
            ctx.player.player_attributes.condition,
            GoalkeeperSpeedContext::Active,
        );
        let base_speed = ctx.player.max_speed_with_condition_cached();
        let urgency = if base_speed > 0.0 {
            (gk_ceiling / base_speed).clamp(1.0, 1.5)
        } else {
            1.0
        };
        let max_speed = base_speed * urgency;

        // The meeting point already includes the ball's travel.
        let mut arrive_velocity = SteeringBehavior::Arrive {
            target,
            slowing_distance: 6.0,
        }
        .calculate(ctx.player)
        .velocity
            * urgency;

        // Add separation force to prevent player stacking, ramped down as
        // he closes on the ball. Shared with every other `TakeBall` state;
        // see `LooseBallChase::apply_separation`. The cap is his own
        // urgency-scaled chase ceiling, not the outfield base.
        const SEPARATION: LooseBallSeparation = LooseBallSeparation::new(0.4, 10.0);
        LooseBallChase::apply_separation(ctx, target, &mut arrive_velocity, SEPARATION, max_speed);

        Some(arrive_velocity)
    }

    fn process_conditions(&self, ctx: ConditionContext) {
        // Taking ball requires high intensity as goalkeeper moves to claim the ball
        GoalkeeperCondition::with_velocity(ActivityIntensity::High).process(ctx);
    }
}

impl GoalkeeperTakeBallState {
    /// Book which of this state's five exits fired, and whether it fired on
    /// the tick he arrived — see [`KeeperChaseDiag`]. An exit on the entry
    /// tick is the override and this state disagreeing about the same ball,
    /// which is a different defect from a chase that ran and was lost.
    #[inline]
    fn note_exit(_ctx: &StateProcessingContext, _reason: usize) {
        #[cfg(feature = "match-logs")]
        KeeperChaseDiag::note_exit(_reason, _ctx.in_state_time == 0);
    }
}
