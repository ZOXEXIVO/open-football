use crate::PlayerFieldPositionGroup;
use crate::r#match::engine::ball::ball::OffsideLine;
use crate::r#match::engine::goal::GOAL_WIDTH;
use crate::r#match::player::strategies::players::ops::clearance::ClearanceCall;
use crate::r#match::{MatchPlayerLite, PassEvaluator, PlayerSide, StateProcessingContext};
use nalgebra::Vector3;
use std::cmp::Ordering;

/// Operations for passing decision-making
pub struct PassingOperationsImpl<'p> {
    ctx: &'p StateProcessingContext<'p>,
}

impl<'p> PassingOperationsImpl<'p> {
    pub fn new(ctx: &'p StateProcessingContext<'p>) -> Self {
        PassingOperationsImpl { ctx }
    }

    /// Check if a pass direction is forward (toward opponent goal)
    pub fn is_forward_pass(&self, from_pos: &Vector3<f32>, to_pos: &Vector3<f32>) -> bool {
        match self.ctx.player.side {
            Some(PlayerSide::Left) => to_pos.x > from_pos.x,
            Some(PlayerSide::Right) => to_pos.x < from_pos.x,
            None => false,
        }
    }

    /// Check if passing to teammate would be a forward pass
    pub fn is_forward_pass_to(&self, teammate: &MatchPlayerLite) -> bool {
        self.is_forward_pass(&self.ctx.player.position, &teammate.position)
    }

    /// Where the pass would cross our line if the keeper missed his touch.
    /// Allow a metre outside the post for the passer's error.
    fn through_own_goal(from: Vector3<f32>, to: Vector3<f32>, goal: Vector3<f32>) -> bool {
        let dx = to.x - from.x;
        if dx.abs() < 1e-3 || dx * (goal.x - to.x) < 0.0 {
            return false;
        }
        let line_y = from.y + (goal.x - from.x) * (to.y - from.y) / dx;
        (line_y - goal.y).abs() <= GOAL_WIDTH + 8.0
    }

    /// A deliberate reset can wait for an angle. Emergency passes and
    /// clearances still have the option of using a central keeper.
    pub fn recycling_target(&self) -> Option<MatchPlayerLite> {
        let ctx = self.ctx;
        let from = ctx.player.position;
        // Slowing a game down rewards a deeper option. Stop doing that
        // in our box and let the normal build-up find a way out.
        let area = ctx
            .context
            .penalty_area(ctx.player.side? == PlayerSide::Left);
        if area.contains(&from) {
            return None;
        }
        let goal = ctx.ball().direction_to_own_goal();
        let defender = ctx.player.tactical_position.current_position.is_defender();
        let mut best: Option<(MatchPlayerLite, f32)> = None;
        for teammate in ctx.players().teammates().nearby(250.0) {
            let to = teammate.position;
            if (to - from).magnitude() < 15.0 {
                continue;
            }
            let group = teammate.tactical_positions.position_group();
            if group != PlayerFieldPositionGroup::Goalkeeper && area.contains(&to) {
                continue;
            }
            if group == PlayerFieldPositionGroup::Goalkeeper
                && (Self::through_own_goal(from, to, goal)
                    || ctx
                        .tick_context
                        .grid
                        .opponents(teammate.id, 40.0)
                        .next()
                        .is_some())
            {
                continue;
            }
            let Some(odds) = ctx.player().clear_pass(teammate.id) else {
                continue;
            };
            let nearby = ctx.tick_context.grid.opponents(teammate.id, 12.0).count();
            if nearby >= 2 {
                continue;
            }
            let mut score = match group {
                PlayerFieldPositionGroup::Goalkeeper if defender => 50.0,
                PlayerFieldPositionGroup::Goalkeeper => 45.0,
                PlayerFieldPositionGroup::Defender => 35.0,
                PlayerFieldPositionGroup::Midfielder if defender => 15.0,
                PlayerFieldPositionGroup::Midfielder => 10.0,
                _ => 0.0,
            };
            if (goal - to).norm_squared() < (goal - from).norm_squared() {
                score += 20.0;
            }
            if nearby == 0 {
                score += 15.0;
            }
            let score = odds.price(score);
            if best.is_none_or(|(_, top)| score > top) {
                best = Some((teammate, score));
            }
        }
        best.map(|(teammate, _)| teammate)
    }

    /// Read once per pass scan. A restart can exempt the receiver and
    /// the second-last opponent cannot set a line in the passer's own half.
    pub(crate) fn offside_line(&self, side: PlayerSide) -> Option<f32> {
        let ctx = self.ctx;
        if ctx
            .tick_context
            .ball
            .pass_origin_restart
            .is_offside_exempt()
        {
            return None;
        }
        OffsideLine::for_run(
            ctx.players().opponents().all().map(|p| p.position.x),
            side,
            ctx.context.field_size.width as f32 * 0.5,
        )
    }

    pub fn looks_onside(&self, runner: &MatchPlayerLite) -> bool {
        let Some(side) = self.ctx.player.side else {
            return false;
        };
        self.onside_weight(runner, side, self.offside_line(side)) > Self::LAST_RESORT
    }

    /// Keep a visibly offside player as a last resort if every other
    /// outlet is closed.
    const LAST_RESORT: f32 = 0.02;

    /// A fast runner can break the line between the passer's last look
    /// and the strike. A later break leaves more of that window onside.
    /// The referee still sees the positions at contact.
    pub(crate) fn onside_weight(
        &self,
        runner: &MatchPlayerLite,
        side: PlayerSide,
        line: Option<f32>,
    ) -> f32 {
        let Some(line) = line else {
            return 1.0;
        };
        let ctx = self.ctx;
        let ball_x = ctx.tick_context.positions.ball.position.x;
        let x = runner.position.x;
        if !OffsideLine::is_beyond(side, x, ball_x, line) {
            return 1.0;
        }
        let run = ctx.tick_context.positions.players.velocity(runner.id).x;
        let pace = run * side.forward_dir_x();
        if pace <= 0.0 {
            return Self::LAST_RESORT;
        }
        let vision = (ctx.player.skills.mental.vision / 20.0).clamp(0.0, 1.0);
        let advance = pace * (8.0 + 20.0 * (1.0 - vision));
        let limit = OffsideLine::onside_x(side, x, ball_x, line);
        let beyond = (x - limit).abs() - OffsideLine::TOLERANCE;
        let early = (1.0 - beyond / advance).clamp(0.0, 1.0);
        Self::LAST_RESORT + (1.0 - Self::LAST_RESORT) * early.powi(2)
    }

    /// Find a safe pass option when under pressure
    pub fn find_safe_pass_option(&self) -> Option<MatchPlayerLite> {
        self.find_safe_pass_option_with_distance(120.0)
    }

    /// Find a safe pass option with custom max distance
    pub fn find_safe_pass_option_with_distance(
        &self,
        max_distance: f32,
    ) -> Option<MatchPlayerLite> {
        // Prioritize closest teammates with clear passing lanes; pick the safest.
        self.ctx
            .players()
            .teammates()
            .nearby(max_distance)
            .filter(|t| ClearanceCall::safe_box_pass(self.ctx, t))
            .filter(|t| !self.is_teammate_under_pressure(t))
            .filter_map(|t| {
                let odds = self.ctx.player().clear_pass(t.id)?;
                // How "away from danger" the pass would be, for a ball that gets there.
                Some((t, odds.price(self.calculate_pass_safety(&t))))
            })
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(t, _)| t)
    }

    /// Find the best pass option using the PassEvaluator
    pub fn find_best_pass_option(&self) -> Option<(MatchPlayerLite, &'static str)> {
        PassEvaluator::find_best_pass_option(self.ctx, 300.0)
    }

    /// Find the best pass option with custom max distance
    pub fn find_best_pass_option_with_distance(
        &self,
        max_distance: f32,
    ) -> Option<(MatchPlayerLite, &'static str)> {
        PassEvaluator::find_best_pass_option(self.ctx, max_distance)
    }

    /// Calculate how safe a pass would be based on direction and receiver situation
    pub fn calculate_pass_safety(&self, target: &MatchPlayerLite) -> f32 {
        // Get vectors for calculations
        let pass_vector = target.position - self.ctx.player.position;
        let to_own_goal = self.ctx.ball().direction_to_own_goal() - self.ctx.player.position;

        // Calculate how much this pass moves away from own goal (higher is better)
        let pass_away_from_goal = -(pass_vector.normalize().dot(&to_own_goal.normalize()));

        // Calculate space around target player using pre-computed distances
        let space_factor = 1.0
            - (self
                .ctx
                .tick_context
                .grid
                .opponents(target.id, 20.0)
                .count() as f32
                * 0.2)
                .min(0.8);

        // Return combined safety score
        pass_away_from_goal + space_factor
    }

    /// Check if there are safe passing options available
    pub fn has_safe_passing_option(&self, teammates: &[MatchPlayerLite]) -> bool {
        teammates.iter().any(|teammate| {
            let has_clear_lane = self.ctx.player().has_clear_pass(teammate.id);
            let not_marked = !self.is_teammate_under_pressure(teammate);

            has_clear_lane && not_marked
        })
    }

    /// Check if a teammate is under pressure
    pub fn is_teammate_under_pressure(&self, teammate: &MatchPlayerLite) -> bool {
        // Use pre-computed distance lookup instead of scanning all opponents
        self.ctx
            .tick_context
            .grid
            .opponents(teammate.id, 16.0)
            .next()
            .is_some()
    }

    /// Find any teammate as a last resort option
    pub fn find_any_teammate(&self) -> Option<MatchPlayerLite> {
        self.find_any_teammate_with_distance(200.0)
    }

    /// Find any teammate with custom max distance
    pub fn find_any_teammate_with_distance(&self, max_distance: f32) -> Option<MatchPlayerLite> {
        // Get the closest teammate regardless of quality
        self.ctx
            .players()
            .teammates()
            .nearby(max_distance)
            .min_by(|a, b| {
                let dist_a = (a.position - self.ctx.player.position).magnitude();
                let dist_b = (b.position - self.ctx.player.position).magnitude();
                dist_a.partial_cmp(&dist_b).unwrap_or(Ordering::Equal)
            })
    }

    /// Check for forward passes to better positioned teammates
    pub fn has_forward_pass_to_better_teammate(
        &self,
        teammates: &[MatchPlayerLite],
        current_distance_to_goal: f32,
    ) -> bool {
        let player_pos = self.ctx.player.position;
        let opponent_goal_pos = self.ctx.player().opponent_goal_position();

        teammates.iter().any(|teammate| {
            let is_forward = self.is_forward_pass(&player_pos, &teammate.position);

            if !is_forward {
                return false;
            }

            let teammate_distance = (teammate.position - opponent_goal_pos).magnitude();
            let is_much_closer = teammate_distance < current_distance_to_goal * 0.6;
            let not_heavily_marked = !self.is_teammate_heavily_marked(teammate);
            let has_clear_lane = self.ctx.player().has_clear_pass(teammate.id);

            is_much_closer && not_heavily_marked && has_clear_lane
        })
    }

    /// Check if teammate is heavily marked
    pub fn is_teammate_heavily_marked(&self, teammate: &MatchPlayerLite) -> bool {
        let marking_distance = 16.0;
        let close_distance = 6.0;

        // Single scan at max distance, bucket by distance
        let mut markers = 0;
        let mut close_markers = 0;
        for (_id, dist) in self
            .ctx
            .tick_context
            .grid
            .opponents(teammate.id, marking_distance)
        {
            markers += 1;
            if dist <= close_distance {
                close_markers += 1;
            }
        }

        markers >= 2 || (markers >= 1 && close_markers > 0)
    }

    /// Check if there's a teammate in a dangerous attacking position
    pub fn has_teammate_in_dangerous_position(
        &self,
        teammates: &[MatchPlayerLite],
        current_distance_to_goal: f32,
    ) -> bool {
        let opponent_goal_pos = self.ctx.player().opponent_goal_position();

        teammates.iter().any(|teammate| {
            let teammate_distance = (teammate.position - opponent_goal_pos).magnitude();

            let in_attacking_position = teammate_distance < current_distance_to_goal * 1.1;

            let in_free_space = self
                .ctx
                .tick_context
                .grid
                .opponents(teammate.id, 24.0)
                .count()
                < 2;

            let teammate_velocity = self
                .ctx
                .tick_context
                .positions
                .players
                .velocity(teammate.id);
            let making_run = teammate_velocity.magnitude() > 0.30 && {
                let to_goal = opponent_goal_pos - teammate.position;
                teammate_velocity.normalize().dot(&to_goal.normalize()) > 0.5
            };

            let has_clear_pass = self.ctx.player().has_clear_pass(teammate.id);

            has_clear_pass && in_attacking_position && (in_free_space || making_run)
        })
    }

    /// Check for any good passing option (balanced assessment)
    pub fn has_good_passing_option(&self, teammates: &[MatchPlayerLite]) -> bool {
        teammates.iter().any(|teammate| {
            let has_clear_lane = self.ctx.player().has_clear_pass(teammate.id);
            let has_space = self
                .ctx
                .tick_context
                .grid
                .opponents(teammate.id, 20.0)
                .count()
                < 2;

            // Prefer forward passes
            let is_forward_pass = self.is_forward_pass_to(teammate);

            has_clear_lane && has_space && is_forward_pass
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_safe_back_pass_must_miss_the_posts_if_the_keeper_leaves_it() {
        for (x, sign) in [(0.0, 1.0), (840.0, -1.0)] {
            let goal = Vector3::new(x, 272.0, 0.0);
            let from = goal + Vector3::new(280.0 * sign, 140.0, 0.0);
            let risky = |dx, dy| {
                let to = goal + Vector3::new(dx * sign, dy, 0.0);
                PassingOperationsImpl::through_own_goal(from, to, goal)
            };
            // A keeper outside the near post can still be on the line to goal.
            assert!(risky(80.0, 40.0));
            assert!(!risky(80.0, 0.0));
            assert!(!risky(280.0, 0.0));
            assert!(!risky(320.0, 160.0));
        }
    }
}
