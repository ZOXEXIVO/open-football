use crate::r#match::engine::engine::FootballEngine;
use crate::r#match::shared_states::TackleEngagement;
use crate::r#match::{MatchField, MatchPlayer};
use nalgebra::Vector3;

impl<const W: usize, const H: usize> FootballEngine<W, H> {
    /// Apply body contact before the ball follows the carrier on either
    /// kind of tick. Winning the ball is still the challenge resolver's job.
    pub(crate) fn resolve_carrier_contact(field: &mut MatchField) {
        let ball = &field.ball;
        let Some(id) = ball.controlled_by else {
            return;
        };
        if ball.current_owner != Some(id)
            || ball.awaiting_restart.is_some()
            || ball.kickoff_taker.is_some()
            || ball.held_in_hands
            || ball.in_net.is_some()
        {
            return;
        }
        let Some(index) = field.player_index(id) else {
            return;
        };
        let (ahead, rest) = field.players.split_at_mut(index);
        let (carrier, behind) = rest.split_first_mut().expect("carrier index");
        if !Self::standing_outfielder(carrier) {
            return;
        }
        for marker in ahead.iter_mut().chain(behind) {
            if marker.team_id == carrier.team_id {
                continue;
            }
            let gap = marker.position - carrier.position;
            if gap.norm_squared() <= 8.0 * 8.0 && Self::standing_outfielder(marker) {
                Self::brace(gap, &mut carrier.velocity, &mut marker.velocity);
            }
        }
    }

    fn standing_outfielder(player: &MatchPlayer) -> bool {
        !player.off_pitch
            && player.can_play_ball()
            && !player.is_airborne()
            && !player.tactical_position.current_position.is_goalkeeper()
    }

    /// Ease into shoulder contact (half a metre between centres) over
    /// four physics ticks. Only the closing components can lose speed.
    /// A runner can roll round his man or match strides alongside him.
    fn brace(gap: Vector3<f32>, carrier: &mut Vector3<f32>, marker: &mut Vector3<f32>) {
        let distance = gap.norm();
        if distance < 0.001 {
            return;
        }
        let normal = gap / distance;
        let run = carrier.dot(&normal);
        let press = -marker.dot(&normal);
        // The next stride can still close the gap after this check. Ease
        // back out over the next few steps if already inside the cushion.
        let allowed = ((distance - TackleEngagement::SHOULDER) / 4.0).max(-0.06);
        let excess = run + press - allowed;
        if excess <= 0.0 {
            return;
        }
        let fraction = (excess / (run.max(0.0) + press.max(0.0)).max(0.001)).min(1.0);
        *carrier -= normal * (fraction * run.max(0.0));
        *marker += normal * (fraction * press.max(0.0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    type Engine = FootballEngine<840, 545>;

    #[test]
    fn a_head_on_close_slows_both_players_without_blocking_a_turn() {
        let mut run = Vector3::new(0.4, 0.1, 0.0);
        let mut press = Vector3::new(-0.3, -0.2, 0.0);
        Engine::brace(Vector3::x() * 4.0, &mut run, &mut press);
        assert_eq!(run, Vector3::y() * 0.1);
        assert_eq!(press, Vector3::y() * -0.2);
    }

    #[test]
    fn a_pursuer_cannot_run_through_the_ball_carrier_or_push_him_faster() {
        let mut run = Vector3::x() * 0.35;
        let mut press = Vector3::x() * 0.55;
        let mut gap = -Vector3::x() * 7.0;
        for _ in 0..100 {
            Engine::brace(gap, &mut run, &mut press);
            assert!((run.x - 0.35).abs() < 1e-6);
            gap += press - run;
            assert!(gap.x <= -3.99);
        }
        assert!(gap.x > -4.1);
    }

    #[test]
    fn a_carrier_moving_away_and_a_marker_recovering_are_free_to_separate() {
        let mut run = Vector3::x() * 0.45;
        let mut press = Vector3::x() * 0.28;
        let before = (run, press);
        Engine::brace(-Vector3::x() * 3.8, &mut run, &mut press);
        assert_eq!((run, press), before);
    }
}
