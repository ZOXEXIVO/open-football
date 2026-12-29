//! Casting: who is doing what while the goal is being celebrated, fixed
//! once at the moment the ball crosses the line.

use nalgebra::Vector3;

/// What one player is doing while the goal is being celebrated.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Role {
    /// The scorer. Runs away from the goal toward the corner, and gets mobbed.
    Hero,
    /// A team-mate near enough to chase the hero down and pile on.
    Mob,
    /// A team-mate too far away to get there — the goalkeeper, the far-side
    /// full-back. He sets off, arms up, gets a fraction of the way, and gives
    /// it up. Nobody sprints ninety metres to a pile-on that will have broken
    /// up before they arrive.
    DistantJoy,
    /// The conceding player who goes and gets the ball out of the net.
    Retriever,
    /// Finish the last stride, pause, then walk directly to the restart.
    Regroup { leave_ms: u64, walk: f32 },
}

impl Role {
    /// Vary the pause and pace independently, without drawing from the match RNG.
    /// Keep the beaten keeper on his landing spot long enough to get up.
    pub(crate) fn regroup(id: u32, goal_ms: u64, chasing: bool, keeper: bool) -> Self {
        let mixed = (id ^ goal_ms as u32).wrapping_mul(2_654_435_761);
        let leave_ms = if keeper {
            4_200
        } else if chasing {
            1_900 + u64::from(mixed % 1_600)
        } else {
            2_200 + u64::from(mixed % 2_200)
        };
        // 1.05–1.45 m/s, a little brisker when behind.
        let walk = 0.084 + ((mixed >> 16) % 33) as f32 * 0.001 + if chasing { 0.012 } else { 0. };
        Self::Regroup { leave_ms, walk }
    }
}

/// One player's part in the celebration, fixed at the moment of the goal.
pub(crate) struct CastMember {
    pub(crate) id: u32,
    pub(crate) role: Role,
    /// The starting point for a distant team-mate's run toward the scorer.
    pub(crate) anchor: Vector3<f32>,
    pub(crate) station: Vector3<f32>,
}
