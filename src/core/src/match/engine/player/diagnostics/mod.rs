#[cfg(feature = "match-logs")]
use crate::r#match::PlayerSide;

/// Index helpers shared by the per-role censuses, so left and right line
/// up the same way in every counter array.
#[cfg(feature = "match-logs")]
pub(crate) struct CensusIndex;

#[cfg(feature = "match-logs")]
impl CensusIndex {
    /// Speed bands (m/s) every role's movement census buckets into.
    pub const BAND_EDGES: [f32; 4] = [0.2, 2.0, 4.0, 5.5];

    pub fn side(side: PlayerSide) -> usize {
        match side {
            PlayerSide::Left => 0,
            PlayerSide::Right => 1,
        }
    }

    pub fn band(speed_mps: f32) -> usize {
        Self::BAND_EDGES
            .iter()
            .position(|edge| speed_mps <= *edge)
            .unwrap_or(Self::BAND_EDGES.len())
    }
}

/// Who takes the ball off a carrier and how, each duel, header and job a
/// defender has, which situations each state acts on, and how he moves.
#[cfg(feature = "match-logs")]
pub mod carry_census;
#[cfg(feature = "match-logs")]
pub mod defender_census;
/// How a forward moves, the job each assignment gives him, each run in
/// behind, his duels and headers, the shots and passes his states ask for,
/// which situations each state acts on, and how long he keeps the ball.
#[cfg(feature = "match-logs")]
pub mod forward_census;
/// How each shot and high ball a keeper faces is decided, the rebound, the
/// time he spends down after a dive and his readiness phases.
#[cfg(feature = "match-logs")]
pub mod keeper_census;
/// How a midfielder moves, the job each assignment gives him, his duels,
/// headers and dropping balls, which situations each state acts on, and how
/// long he keeps a ball he receives.
#[cfg(feature = "match-logs")]
pub mod midfielder_census;
/// Runtime position-flicker / state-churn tracer. Dev diagnostic only —
/// the whole module (and every call site) compiles out without
/// `match-logs`, so production pays nothing.
#[cfg(feature = "match-logs")]
pub mod motion_diag;
