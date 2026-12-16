use crate::PlayerFieldPositionGroup;
use crate::r#match::{MatchPlayerLite, StateProcessingContext};
use nalgebra::Vector3;

pub struct PlayerOpponentsOperationsImpl<'b> {
    ctx: &'b StateProcessingContext<'b>,
}

impl<'b> PlayerOpponentsOperationsImpl<'b> {
    pub fn new(ctx: &'b StateProcessingContext<'b>) -> Self {
        PlayerOpponentsOperationsImpl { ctx }
    }
}

impl<'b> PlayerOpponentsOperationsImpl<'b> {
    pub fn all(&'b self) -> impl Iterator<Item = MatchPlayerLite> + 'b {
        self.ctx
            .tick_context
            .roster
            .iter_other_team(self.ctx.player.team_id)
            .map(|entry| MatchPlayerLite {
                id: entry.id,
                position: entry.position,
                tactical_positions: entry.position_type,
            })
    }

    #[inline]
    pub(crate) fn by_id(&self, id: u32) -> Option<MatchPlayerLite> {
        let entry = self.ctx.tick_context.roster.get(id)?;
        (entry.team_id != self.ctx.player.team_id).then_some(MatchPlayerLite {
            id: entry.id,
            position: entry.position,
            tactical_positions: entry.position_type,
        })
    }

    pub fn with_ball(&'b self) -> impl Iterator<Item = MatchPlayerLite> + 'b {
        // A keeper holding the ball owns it but cannot be pressed.
        self.ctx
            .ball()
            .carrier_id()
            .and_then(|id| self.by_id(id))
            .into_iter()
    }

    pub fn without_ball(&'b self) -> impl Iterator<Item = MatchPlayerLite> + 'b {
        let carrier = self.ctx.ball().carrier_id();
        self.all().filter(move |p| Some(p.id) != carrier)
    }

    pub fn nearby(&self, distance: f32) -> impl Iterator<Item = MatchPlayerLite> + 'b {
        self.ctx
            .tick_context
            .grid
            .opponents_full(
                self.ctx.player.id,
                self.ctx.player.team_id,
                self.ctx.player.position,
                distance,
            )
            .map(|(gp, _dist)| MatchPlayerLite {
                id: gp.id,
                position: gp.position,
                tactical_positions: gp.tactical_position,
            })
    }

    /// Same as `nearby`, but scans around an arbitrary world position
    /// instead of the player's own position. Routes through the spatial
    /// grid so a small cell window replaces the previous full-team scan.
    pub fn nearby_at(
        &self,
        center: Vector3<f32>,
        distance: f32,
    ) -> impl Iterator<Item = MatchPlayerLite> + 'b {
        self.ctx
            .tick_context
            .grid
            .opponents_full(
                self.ctx.player.id,
                self.ctx.player.team_id,
                center,
                distance,
            )
            .map(|(gp, _dist)| MatchPlayerLite {
                id: gp.id,
                position: gp.position,
                tactical_positions: gp.tactical_position,
            })
    }

    pub fn nearby_raw(&self, distance: f32) -> impl Iterator<Item = (u32, f32)> + 'b {
        self.ctx
            .tick_context
            .grid
            .opponents(self.ctx.player.id, distance)
    }

    pub fn exists(&self, distance: f32) -> bool {
        // `∃ opponent within r` ⇔ `nearest opponent dist² ≤ r²` over the
        // same grid entry set / center / squared distances the radius
        // query filters on — so one whole-board min per (player, tick)
        // (memoized below) answers every radius probed this tick.
        let tick = self.ctx.current_tick();
        let cached = self
            .ctx
            .tick_context
            .player_agg_cache
            .borrow_mut()
            .slot_mut(self.ctx.player.id, tick)
            .nearest_opponent_sq;
        let nearest_sq = match cached {
            Some(v) => {
                debug_assert_eq!(
                    v,
                    self.ctx
                        .tick_context
                        .grid
                        .nearest_dist_sq(self.ctx.player.id, false),
                    "nearest-opponent memo mismatch"
                );
                v
            }
            None => {
                let v = self
                    .ctx
                    .tick_context
                    .grid
                    .nearest_dist_sq(self.ctx.player.id, false);
                self.ctx
                    .tick_context
                    .player_agg_cache
                    .borrow_mut()
                    .slot_mut(self.ctx.player.id, tick)
                    .nearest_opponent_sq = Some(v);
                v
            }
        };
        debug_assert_eq!(
            nearest_sq <= distance * distance,
            self.ctx
                .tick_context
                .grid
                .opponents(self.ctx.player.id, distance)
                .any(|_| true),
            "opponents-exists fast path mismatch"
        );
        nearest_sq <= distance * distance
    }

    pub fn goalkeeper(&'b self) -> impl Iterator<Item = MatchPlayerLite> + 'b {
        self.opponents_by_position(
            PlayerFieldPositionGroup::Goalkeeper,
            self.ctx.player.team_id,
        )
    }

    pub fn forwards(&'b self) -> impl Iterator<Item = MatchPlayerLite> + 'b {
        self.opponents_by_position(PlayerFieldPositionGroup::Forward, self.ctx.player.team_id)
    }

    fn opponents_by_position(
        &'b self,
        position_group: PlayerFieldPositionGroup,
        team_id: u32,
    ) -> impl Iterator<Item = MatchPlayerLite> + 'b {
        // Walks the roster join's per-team index row — same subsequence
        // (entries order) the full-roster team filter yielded, touching
        // only the ~11 relevant entries.
        self.ctx
            .tick_context
            .roster
            .iter_other_team(team_id)
            .filter(move |entry| entry.position_type.position_group() == position_group)
            .map(|entry| MatchPlayerLite {
                id: entry.id,
                position: entry.position,
                tactical_positions: entry.position_type,
            })
    }
}
