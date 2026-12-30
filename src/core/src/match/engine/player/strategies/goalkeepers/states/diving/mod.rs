use crate::r#match::engine::ball::ball::HandlingVerdict;
#[cfg(feature = "match-logs")]
use crate::r#match::engine::ball::ball::ownership::reception_diag::GATHER_SOURCE;
use crate::r#match::events::Event;
use crate::r#match::goalkeepers::states::shared::{
    ActivityIntensity, GoalkeeperCondition, KeeperBallClaim, KeeperFeetDecision,
};
use crate::r#match::goalkeepers::states::state::GoalkeeperState;
#[cfg(feature = "match-logs")]
use crate::r#match::player::diagnostics::keeper_census::{ClaimSite, KeeperCensus};
use crate::r#match::player::events::PlayerEvent;
use crate::r#match::player::keeper_motion::{KeeperActionKind, LowInterception};
use crate::r#match::player::strategies::players::ops::goalkeeper_skill::GoalkeeperSkillProfile;
use crate::r#match::{
    ConditionContext, MAX_OWNER_TRACK_DISTANCE, StateChangeResult, StateProcessingContext,
    StateProcessingHandler,
};
#[cfg(feature = "match-logs")]
use crate::mid_run_diag::KeeperActionDiag;
use nalgebra::Vector3;
#[cfg(feature = "match-logs")]
use std::sync::atomic::Ordering;

/// **The flight and the landing.** Once he is back on the turf he is a man
/// on the floor, and that is `GettingUp`'s: how long he stays down, what he
/// can reach from there, and getting up with the ball or without it.
#[derive(Default, Clone)]
pub struct GoalkeeperDivingState {}

impl GoalkeeperDivingState {
    /// The leap is applied as he enters the state, so his feet are read as
    /// a landing only after it has had a tick to lift him. A dive the
    /// physics save hands him has no leap at all, and this is all of it.
    /// AI ticks, 20 ms each.
    const TAKE_OFF_TICKS: u64 = 2;
}

impl StateProcessingHandler for GoalkeeperDivingState {
    fn process(&self, ctx: &StateProcessingContext) -> Option<StateChangeResult> {
        // Physics owns a committed shot through landing, including a spill.
        // A loose rebound must not turn into a second midair gather.
        if ctx.player.keeper_motion.is_some_and(|m| {
            m.loading()
                || m.action.is_some_and(|a| {
                    (a.kind == KeeperActionKind::Dive || a.challenge.is_some()) && a.flying()
                })
        }) {
            return None;
        }
        let landed = ctx.in_state_time >= Self::TAKE_OFF_TICKS && !ctx.player.is_airborne();
        if ctx.player.has_ball(ctx) {
            // …but only if he actually has it in his GLOVES. Ownership is
            // not a gather.
            //
            // Measured: 1.3 times a match the keeper is handed the ball at
            // his FEET while in this state — and **more than half of those
            // possessions were then taken off him**, because a ball on the
            // floor inside 5u goes to whichever player has the better
            // `calculate_tackling_score`, and a prone goalkeeper has the
            // worst in the match. It was the single largest remaining
            // source of "a player takes it off the keeper and scores".
            //
            // Same rule as `GoalkeeperHoldingState`: a keeper on top of a
            // loose ball in his own box picks it up, now, which is the
            // whole point of a smother.
            if !ctx.tick_context.ball.held_in_hands {
                return Some(StateChangeResult::with_goalkeeper_state(
                    match ctx.ball().handling_verdict() {
                        HandlingVerdict::Legal => GoalkeeperState::PickingUpBall,
                        _ => KeeperFeetDecision::without_hands(ctx),
                    },
                ));
            }
            // In his gloves he comes down with it, and stays down with it.
            if !landed {
                return None;
            }
            #[cfg(feature = "match-logs")]
            KeeperActionDiag::note(1);
            return Some(StateChangeResult::with_goalkeeper_state(
                GoalkeeperState::GettingUp,
            ));
        }
        if landed {
            return Some(StateChangeResult::with_goalkeeper_state(
                GoalkeeperState::GettingUp,
            ));
        }
        // In the air the catch is the one thing he can still do.
        self.is_ball_caught(ctx)
            .then(|| Self::gather_in_the_dive(ctx))
    }

    fn velocity(&self, _ctx: &StateProcessingContext) -> Option<Vector3<f32>> {
        Some(Vector3::zeros())
    }

    fn process_conditions(&self, ctx: ConditionContext) {
        // Diving is a very high intensity activity requiring maximum energy expenditure
        GoalkeeperCondition::new(ActivityIntensity::VeryHigh).process(ctx);
    }
}

impl GoalkeeperDivingState {
    /// He gathers it, and he STAYS DOWN.
    ///
    /// This used to return `Standing`, which put him back on his feet on
    /// the same tick his gloves closed — so the one thing that makes a
    /// save read as a save, a keeper on the floor with the ball, lasted
    /// 10 ms. Returning his own state is treated as "no transition" by the
    /// processor, so the event still fires, `in_state_time` keeps running,
    /// and the `has_ball` branch owns getting him up again.
    ///
    /// …and only in his hands where Law 12 lets him use them. A dive at a
    /// ball outside his area is a block with his body: he plays it with his
    /// feet, the same answer `Catching` gives.
    fn gather_in_the_dive(ctx: &StateProcessingContext) -> StateChangeResult {
        if !ctx.ball().handling_verdict().is_legal() {
            let mut result =
                StateChangeResult::with_goalkeeper_state(KeeperFeetDecision::without_hands(ctx));
            if !ctx.player.has_ball(ctx) {
                result
                    .events
                    .add_player_event(PlayerEvent::GainBall(ctx.player.id));
            }
            return result;
        }
        StateChangeResult::with_goalkeeper_state_and_event(
            GoalkeeperState::Diving,
            Event::PlayerEvent({
                #[cfg(feature = "match-logs")]
                GATHER_SOURCE[2].fetch_add(1, Ordering::Relaxed);
                PlayerEvent::CaughtBall(ctx.player.id)
            }),
        )
    }

    fn is_ball_caught(&self, ctx: &StateProcessingContext) -> bool {
        // A shot, live or settled, is the save model's alone: one
        // adjudication on the ball, which puts a held save in his hands.
        if ctx.tick_context.ball.cached_shot_target.is_some() {
            return false;
        }

        // He does not take a ball off a man's foot with his hands, on the
        // floor or otherwise — the same rule `GoalkeeperCatchingState`
        // carries. Winning it back from a carrier is [`KeeperSmother`],
        // which is a contest; this is a gather.
        if ctx.ball().is_owned() && !ctx.player.has_ball(ctx) {
            return false;
        }

        if let Some(m) = ctx.player.keeper_motion
            && let Some(a) = m.action.filter(|a| a.kind == KeeperActionKind::Smother)
        {
            // A lateral roll can cross the outstretched gloves without
            // heading towards his body. Test the actual dive axis.
            let gap = ctx.tick_context.positions.ball.position - ctx.player.position;
            if LowInterception::hand_stretch(gap, a.axis, a.extension(m.now), ctx.player.height)
                > 1.
            {
                return false;
            }
        } else if ctx.ball().distance() > 5.0 && !ctx.ball().is_towards_player_with_angle(0.6) {
            return false;
        }
        let ball_distance = ctx.ball().distance();

        let prof = GoalkeeperSkillProfile::from_ctx(ctx);

        // How far a diving keeper can get a hand on the ball. Scales with
        // skill, but bounded by `MAX_OWNER_TRACK_DISTANCE` for the same
        // hard reason as `effective_catch_distance` — see the note there.
        // This is where the dive ENDS, not how far he travels to make it
        // (that is `effective_dive_distance`, up to 48u), so gathering one
        // beyond the range a ball can be owned at left it dead on the grass
        // a tick later with its velocity already zeroed.
        let catch_distance =
            (6.0 + prof.dive_reach * 10.0 + prof.handling_profile * 4.0 + prof.shot_stopping * 4.0)
                .min(MAX_OWNER_TRACK_DISTANCE);
        if ball_distance > catch_distance {
            return false;
        }

        // ONE DIVE, ONE OPPORTUNITY, and the same gather as any other.
        #[cfg(feature = "match-logs")]
        KeeperCensus::claim_roll_in(ctx, ClaimSite::Diving);
        KeeperBallClaim::gathers_this_tick(ctx)
    }
}
