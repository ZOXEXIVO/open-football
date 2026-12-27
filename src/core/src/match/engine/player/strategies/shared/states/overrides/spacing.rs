use crate::r#match::{GameTickContext, MatchPlayer};
use nalgebra::Vector3;

/// Keep two off-ball assignments from taking players into the same
/// footprint. Only change the component closing the last half metre.
pub struct OffBallSpacing;

impl OffBallSpacing {
    const LOOK: f32 = 8.0;
    const GAP: f32 = 5.0;

    pub fn adjust(
        player: &MatchPlayer,
        tick: &GameTickContext,
        mut velocity: Vector3<f32>,
        limit: f32,
    ) -> Vector3<f32> {
        let ball = &tick.ball;
        if player
            .set_piece_station
            .is_some_and(|s| (s - player.position).norm_squared() < Self::LOOK.powi(2))
            || player.tactical_position.current_position.is_goalkeeper()
            || player.state.is_committed_action()
            || ball.restart_taker == Some(player.id)
            || ball.current_owner == Some(player.id)
            || ball.pass_target == Some(player.id)
        {
            return velocity;
        }
        let dead = ball.restarting_team.is_some();
        let contest = !dead
            && (player.state.is_challenging()
                || player.state.is_take_ball()
                || (tick.positions.ball.position - player.position).norm_squared() < 32.0 * 32.0);
        // After a team-mate has taken control the other runner still
        // has momentum. Give the carrier room on his very first stride.
        if contest
            && !ball.current_owner.is_some_and(|id| {
                ball.controlled_by == Some(id)
                    && tick
                        .roster
                        .get(id)
                        .is_some_and(|p| p.team_id == player.team_id)
            })
        {
            return velocity;
        }
        let (mates, opponents) = tick
            .grid
            .separation_neighbours(player, Self::LOOK, Self::LOOK);
        for (other, gap) in mates.chain(opponents) {
            if contest && ball.current_owner != Some(other.id) {
                continue;
            }
            let away = (player.position - other.position)
                .try_normalize(0.001)
                .unwrap_or_else(|| {
                    if player.id < other.id {
                        Vector3::x()
                    } else {
                        -Vector3::x()
                    }
                });
            let drift = tick.positions.players.velocity(other.id);
            // Some handlers request a direction at many times top speed.
            // Compare attainable strides before taking the closing component
            // out. The normal acceleration and effort limits still apply.
            velocity = velocity.cap_magnitude(limit);
            let required = (Self::GAP - gap) * 0.06;
            velocity += away * (required - (velocity - drift).dot(&away)).max(0.0);
        }
        velocity
    }
}
