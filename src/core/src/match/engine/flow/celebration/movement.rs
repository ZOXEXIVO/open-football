//! How a celebrating player is actually moved: the steering step, the
//! bound that keeps him on (or just behind) the pitch, and the stable
//! per-player offset that gives a pile-on a shape.
//!
//! Split out from the choreography because it is the only part of the
//! window that touches a player's coordinates directly, and because the
//! offset must stay a hash rather than a draw — see the module note on
//! the shared RNG stream.

use super::choreography::GoalCelebration;
use crate::r#match::MatchPlayer;
use crate::r#match::engine::ball::ball::net::GoalNet;
#[cfg(feature = "match-logs")]
use crate::r#match::engine::ball::ball::teleport::PSITE_BOUNDARY;
#[cfg(feature = "match-logs")]
use crate::r#match::engine::ball::ball::teleport::PlayerTeleportCensus;
use nalgebra::Vector3;
use std::f32::consts::TAU;

impl GoalCelebration {
    /// Nobody walks through a touchline, even in a celebration.
    const TOUCHLINE_MARGIN: f32 = 12.0;
    /// One 10 ms step at 7.5 m/s². Choreography runs at twice the
    /// frequency of live outfield decisions.
    const STRIDE_CHANGE: f32 = 0.006;

    /// Run out the last stride in its original direction. A defender on
    /// the line must stop there rather than coast through the net.
    pub(crate) fn brake(player: &mut MatchPlayer, width: f32, height: f32) {
        let mut velocity = player.velocity - player.velocity.cap_magnitude(Self::STRIDE_CHANGE);
        let x = player.position.x;
        velocity.x = velocity.x.clamp((-x).min(0.), (width - x).max(0.));
        Self::step(player, velocity, width, height);
    }

    /// Move `player` toward `target` at `speed` units per tick.
    pub(crate) fn steer(
        player: &mut MatchPlayer,
        target: Vector3<f32>,
        speed: f32,
        field_width: f32,
        field_height: f32,
    ) {
        let dx = target.x - player.position.x;
        let dy = target.y - player.position.y;
        let distance = (dx * dx + dy * dy).sqrt();
        if speed <= 0.0 || distance < 0.05 {
            Self::step(player, Vector3::zeros(), field_width, field_height);
            return;
        }

        // A runner can still be chasing the ball in the opposite
        // direction as the goal goes in. Brake into the turn and leave
        // enough room to slow down again at the celebration or restart.
        let change = Self::STRIDE_CHANGE;
        let arrival = (change * change + 2.0 * change * distance).sqrt() - change;
        let desired = Vector3::new(dx, dy, 0.0) * (speed.min(arrival) / distance);
        let velocity = player.velocity + (desired - player.velocity).cap_magnitude(change);
        Self::step(player, velocity, field_width, field_height);
    }

    fn step(player: &mut MatchPlayer, velocity: Vector3<f32>, field_width: f32, field_height: f32) {
        (player.height, player.vertical_speed) =
            MatchPlayer::fall(player.height, player.vertical_speed);
        player.velocity = velocity;
        if velocity == Vector3::zeros() {
            return;
        }

        // A celebration can take a player behind the goal line — that is
        // where the corner flag is, and it is where the ball is — but not
        // off the pitch entirely. The bound is the back of the BAGGED net
        // rather than the net's nominal depth: a ball driven in hard sits
        // inside the mesh's give, and a keeper who can only reach the back
        // bar can never quite get to it.
        let reach_behind = GoalNet::DEPTH + GoalNet::GIVE_BACK;
        #[cfg(feature = "match-logs")]
        let before = player.position + velocity;
        player.position.x =
            (player.position.x + velocity.x).clamp(-reach_behind, field_width + reach_behind);
        // A player already nearer the line can step back in at his own pace.
        let y = player.position.y;
        player.position.y = (y + velocity.y).clamp(
            y.min(Self::TOUCHLINE_MARGIN),
            y.max(field_height - Self::TOUCHLINE_MARGIN),
        );
        // The celebration's own boundary, booked against the same
        // `boundary_clamp` control row as the match one: it can only undo
        // the step that took him out, so it should never appear either.
        #[cfg(feature = "match-logs")]
        PlayerTeleportCensus::note(PSITE_BOUNDARY, before, player.position);
    }

    /// A stable per-player offset direction, so the pile-on has a shape.
    ///
    /// A hash of the id rather than a draw from the match RNG: the stream is
    /// shared with every calibrated roll in the engine and a celebration must
    /// not consume from it.
    pub(crate) fn spread(player_id: u32, index: usize) -> Vector3<f32> {
        let mixed = player_id
            .wrapping_mul(2_654_435_761)
            .wrapping_add(index as u32);
        let angle = (mixed % 3600) as f32 * (TAU / 3600.0);
        let radius = 0.5 + ((mixed >> 12) % 100) as f32 / 100.0;
        Vector3::new(angle.cos() * radius, angle.sin() * radius, 0.0)
    }
}
