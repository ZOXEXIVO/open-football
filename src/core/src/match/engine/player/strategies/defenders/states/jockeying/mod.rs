use crate::r#match::defenders::states::DefenderState;
use crate::r#match::defenders::states::shared::{
    ActivityIntensity, DefenderCondition, DefenderRead, ReadLevel,
};
use crate::r#match::events::Event;
use crate::r#match::player::events::{FoulCommitted, FoulSeverity, FoulSource, PlayerEvent};
use crate::r#match::player::strategies::shared::players::ops::defender_skill::DefenderSkillProfile;
use crate::r#match::shared_states::{
    BlockChallenge, ChallengeKind, ClosingPoint, RecoveryChallenge, TackleDecision,
    TackleEngagement, TacticalFoul,
};
use crate::r#match::{
    ConditionContext, MatchContext, StateChangeResult, StateProcessingContext,
    StateProcessingHandler, SteeringBehavior,
};
use nalgebra::Vector3;

/// Contain the carrier until a standing tackle is possible or a runner
/// exposes the ball to a slide just beyond standing reach. If the carrier
/// gets past, close down again. A pass or reassignment ends this duel.
#[derive(Default, Clone)]
pub struct DefenderJockeyingState {}

impl StateProcessingHandler for DefenderJockeyingState {
    fn process(&self, ctx: &StateProcessingContext) -> Option<StateChangeResult> {
        if let Some(change) = DefenderRead::change_above(ctx, ReadLevel::Engage) {
            return Some(change);
        }
        let Some(carrier) = ctx.players().opponents().with_ball().next() else {
            return Some(DefenderRead::change(ctx));
        };
        if !DefenderRead::is_man_for_carrier(ctx) {
            return Some(DefenderRead::change(ctx));
        }
        let distance = carrier.distance(ctx);
        if distance > TackleEngagement::DISENGAGE || !DefenderRead::is_goal_side(ctx, &carrier) {
            return Some(StateChangeResult::with_defender_state(
                DefenderState::Pressing,
            ));
        }
        if TacticalFoul::commits_now(ctx, carrier.position) {
            return Some(StateChangeResult::with_defender_state_and_event(
                DefenderState::HoldingLine,
                Event::PlayerEvent(PlayerEvent::CommitFoul(FoulCommitted {
                    fouler: ctx.player.id,
                    fouled: carrier.id,
                    severity: FoulSeverity::Normal,
                    source: FoulSource::ProfessionalFoul,
                    challenge: None,
                })),
            ));
        }
        // A single decision per tick. Stay on our feet if we can block.
        let kind = if distance <= TackleEngagement::CONTACT {
            (ctx.player.can_attempt_tackle()
                && TackleDecision::is_eligible(ctx)
                && ctx
                    .context
                    .rng
                    .bernoulli(TackleDecision::commits_now(ctx, distance)))
            .then_some(ChallengeKind::Block)
        } else {
            RecoveryChallenge::defender_slides(ctx, &carrier).then_some(ChallengeKind::Slide)
        }?;
        Some(
            StateChangeResult::with_defender_state(DefenderState::Tackling)
                .with_staged_challenge(kind),
        )
    }

    fn velocity(&self, ctx: &StateProcessingContext) -> Option<Vector3<f32>> {
        let carrier = ctx.players().opponents().with_ball().next()?;
        let station = if MatchContext::cross_line_off() {
            ClosingPoint::goal_side(ctx, carrier.position, ClosingPoint::STAND_OFF)
        } else {
            ClosingPoint::for_carrier(ctx, &carrier)
        };
        let def_profile = DefenderSkillProfile::from_ctx(ctx);
        Some(
            SteeringBehavior::Pursuit {
                target: station,
                target_velocity: Vector3::zeros(),
            }
            .calculate(ctx.player)
            .velocity
                * if BlockChallenge::duel_off() {
                    def_profile.tackle_speed_boost()
                } else {
                    1.0
                }
                + ctx.player().separation_velocity() * 0.15,
        )
    }

    fn process_conditions(&self, ctx: ConditionContext) {
        // A man backing off cannot match a carrier at full stride.
        let tier = if BlockChallenge::duel_off() {
            ActivityIntensity::VeryHigh
        } else {
            ActivityIntensity::High
        };
        DefenderCondition::new(tier).process(ctx);
    }
}
