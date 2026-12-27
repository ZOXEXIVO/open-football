//! A carrier stays in control until contact. Both physics paths settle the
//! encounter after applying this step's releases and before sampling poses.
use crate::r#match::engine::ball::ball::contest::body::KeeperBody;
use crate::r#match::engine::ball::ball::{Ball, KeeperResult};
use crate::r#match::engine::engine::FootballEngine;
use crate::r#match::events::{EventCollection, EventDispatcher};
use crate::r#match::goalkeepers::states::shared::{KeeperSmother, SmotherAttempt, SmotherOutcome};
use crate::r#match::player::events::{FoulCommitted, FoulSource, PlayerEvent};
use crate::r#match::player::keeper_motion::LowInterception;
use crate::r#match::{
    GameTickContext, MatchContext, MatchField, MatchPlayer, ResultMatchPositionData,
    StateProcessingContext,
};
#[cfg(feature = "match-logs")]
use crate::mid_run_diag::KeeperActionDiag;
use nalgebra::Vector3;

impl<const W: usize, const H: usize> FootballEngine<W, H> {
    pub(crate) fn resolve_smother(
        field: &mut MatchField,
        context: &mut MatchContext,
        tick: &GameTickContext,
        events: &mut EventCollection,
        data: &mut ResultMatchPositionData,
    ) -> bool {
        let Some((index, action, challenge)) =
            field.players.iter().enumerate().find_map(|(i, p)| {
                let action = p.keeper_motion.as_ref()?.action.as_ref()?;
                let challenge = action.challenge.filter(|c| !c.spent)?;
                Some((i, *action, challenge))
            })
        else {
            return false;
        };
        let keeper = &field.players[index];
        let runner = field.get_player(challenge.id);
        let b = &field.ball;
        let valid = keeper.can_play_ball()
            && !keeper.off_pitch
            && keeper.tactical_position.current_position.is_goalkeeper()
            && b.current_owner == Some(challenge.id)
            && b.controlled_by == b.current_owner
            && challenge
                .since
                .is_none_or(|t| b.carry_start_tick == t && b.carry_owner == b.current_owner)
            && !b.held_in_hands
            && b.cached_shot_target.is_none()
            && b.aerial_contest_winner.is_none()
            && b.awaiting_restart.is_none()
            && b.in_net.is_none()
            && b.kickoff_taker.is_none()
            && action.launched;
        let attempt = runner
            .filter(|r| valid && !r.off_pitch && r.can_play_ball() && r.team_id != keeper.team_id)
            .map(|r| Self::smother_contact(keeper, r, field, context, challenge.previous_gap));
        let id = keeper.id;
        let gap = b.position - keeper.position;
        let pending = field.players[index]
            .keeper_motion
            .as_mut()
            .and_then(|m| m.action.as_mut())
            .and_then(|a| a.challenge.as_mut())
            .expect("the challenge selected above");
        pending.spent = true;
        let Some(attempt) = attempt else { return false };
        if !attempt.ball_contact && !attempt.runner_contact {
            if action.flying() {
                pending.previous_gap = gap;
                pending.spent = false;
            } else {
                field.ball.keeper_contact(id, KeeperResult::Miss);
            }
            return false;
        }
        let ctx = StateProcessingContext {
            player: &field.players[index],
            context,
            tick_context: tick,
            in_state_time: 0,
        };
        let outcome = KeeperSmother::resolve(&ctx, &attempt);
        let event = match outcome {
            SmotherOutcome::Gathered => PlayerEvent::CaughtBall(id),
            SmotherOutcome::Blocked(away) => PlayerEvent::ClearBall(id, away),
            SmotherOutcome::Fouled(severity) => PlayerEvent::CommitFoul(FoulCommitted {
                fouler: id,
                fouled: challenge.id,
                severity,
                source: FoulSource::KeeperSmother,
                challenge: None,
            }),
            SmotherOutcome::Beaten => {
                field.ball.keeper_contact(id, KeeperResult::Miss);
                return false;
            }
        };
        #[cfg(feature = "match-logs")]
        let fouls = field.players[index].fouls_committed;
        events.add_player_event(event);
        EventDispatcher::dispatch(events, field, context, data, true);
        if matches!(outcome, SmotherOutcome::Blocked(_))
            && field.ball.last_touch_player_id == Some(id)
            && field.ball.current_owner.is_none()
        {
            // A low parry has the same short separation as a tackle
            // that knocks the ball loose. It is soon playable again.
            field.ball.flags.in_flight_state = Ball::KNOCK_SEPARATION;
            field.ball.claim_cooldown = 0;
        }
        #[cfg(feature = "match-logs")]
        match outcome {
            SmotherOutcome::Gathered
                if field.ball.held_in_hands && field.ball.current_owner == Some(id) =>
            {
                KeeperActionDiag::note(12)
            }
            SmotherOutcome::Blocked(_) if field.ball.last_touch_player_id == Some(id) => {
                KeeperActionDiag::note(13)
            }
            SmotherOutcome::Fouled(_) if field.players[index].fouls_committed > fouls => {
                KeeperActionDiag::note(14)
            }
            _ => {}
        }
        true
    }

    pub(crate) fn smother_contact(
        keeper: &MatchPlayer,
        runner: &MatchPlayer,
        field: &MatchField,
        context: &MatchContext,
        previous: Vector3<f32>,
    ) -> SmotherAttempt {
        let b = &field.ball;
        let motion = keeper.keeper_motion.unwrap();
        let action = motion.action.unwrap();
        let over = action.extension(motion.now);
        let gap = b.position - keeper.position;
        // Compare the swept gap in metres, including the vertical component.
        let step = gap - previous;
        let metric = |v: Vector3<f32>| Vector3::new(v.x / 8., v.y / 8., v.z);
        let movement = metric(step);
        let fraction =
            (-metric(previous).dot(&movement) / movement.norm_squared().max(1e-6)).clamp(0., 1.);
        let near = previous + step * fraction;
        let stretch = |d| LowInterception::hand_stretch(d, action.axis, over, keeper.height);
        let extension = stretch(near).min(stretch(gap));
        let legal = b.legal_keeper_contact(keeper, context);
        let hands = legal && extension <= 1.;
        let body = KeeperBody::of(keeper);
        let hit = body.intersects(keeper.position + previous, b.position);
        let feet = runner.position;
        let trip = body.intersects(feet, feet + Vector3::z() * 0.55)
            || (legal && stretch(feet - keeper.position) <= 1.);
        SmotherAttempt {
            carrier_id: runner.id,
            ball: b.position,
            ball_contact: (hands || hit) && b.within_possession_reach(keeper),
            runner_contact: trip,
            hands,
            stretch: if hands {
                extension
            } else {
                (near.xy().norm() / 8.).min(1.)
            },
        }
    }
}
