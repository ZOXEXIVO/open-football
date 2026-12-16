use crate::r#match::events::Event;
use crate::r#match::midfielders::states::MidfielderState;
use crate::r#match::midfielders::states::shared::{
    ActivityIntensity, MidfielderCondition, MidfielderRead,
};
use crate::r#match::player::events::{PassingEventContext, PlayerEvent};
use crate::r#match::player::strategies::shared::passing::CrossModel;
use crate::r#match::{
    ConditionContext, MatchPlayerLite, StateChangeResult, StateProcessingContext,
    StateProcessingHandler,
};

#[derive(Default, Clone)]
pub struct MidfielderSwitchingPlayState {}

impl StateProcessingHandler for MidfielderSwitchingPlayState {
    fn process(&self, ctx: &StateProcessingContext) -> Option<StateChangeResult> {
        if !ctx.player.has_ball(ctx) {
            return Some(MidfielderRead::change(ctx));
        }

        // Check if there's a good opportunity to switch play
        if let Some(teammate_id) = self.find_switch_play_target(ctx) {
            return Some(StateChangeResult::with_midfielder_state_and_event(
                MidfielderRead::released(ctx),
                Event::PlayerEvent(PlayerEvent::PassTo(
                    PassingEventContext::builder()
                        .with_from_player_id(ctx.player.id)
                        .with_to_player_id(teammate_id)
                        .with_reason("MID_SWITCHING_PLAY")
                        .build(ctx),
                )),
            ));
        }

        // No switch on: any pass, decided now.
        Some(StateChangeResult::with_midfielder_state(
            MidfielderState::Passing,
        ))
    }

    fn process_conditions(&self, ctx: ConditionContext) {
        // Switching play is low intensity - tactical passing
        MidfielderCondition::new(ActivityIntensity::Low).process(ctx);
    }
}

impl MidfielderSwitchingPlayState {
    /// A genuine switch finds space on the opposite flank. A supporting
    /// full-back can be a little deeper, but a long pass all the way
    /// back to the defence loses the advantage of the overload.
    pub(crate) fn free_flank(ctx: &StateProcessingContext, receiver: &MatchPlayerLite) -> bool {
        let Some(side) = ctx.player.side else {
            return false;
        };
        let height = ctx.context.field_size.height as f32;
        let centre = height * 0.5;
        let from = ctx.player.position;
        let to = receiver.position;
        (from.y < centre) != (to.y < centre)
            && (from.y - to.y).abs() > height * 0.30
            && (to.y - centre).abs() > height * 0.20
            && side.forward_delta(from.x, to.x) >= -64.0
            && ctx
                .tick_context
                .grid
                .opponents(receiver.id, 48.0)
                .next()
                .is_none()
            && !CrossModel::is_cross(from, to, side, ctx.context)
            && ctx.player().passing().looks_onside(receiver)
            && ctx.player().has_clear_pass(receiver.id)
    }

    fn find_switch_play_target(&self, ctx: &StateProcessingContext) -> Option<u32> {
        // Find the best position to switch play to
        let player_position = ctx.player.position;

        // Use the same free flank that triggered the switch. A marked
        // full-back behind play is a recycle option on the next read.
        let goal = ctx.player().opponent_goal_position();
        let my_goal_distance = (goal - player_position).magnitude();
        // The man the team put on the far touchline is the man a switch
        // is FOR. Scored rather than filtered, like everything else here,
        // and worth about as much as a genuinely free opponent-free
        // pocket — because that is what he is, by construction.
        let far_holder = {
            let team = ctx.team();
            let wide = team.wide_plan();
            wide.far_holder()
        };
        let score = |teammate: &MatchPlayerLite| -> f32 {
            let space = self.calculate_space_around_player(ctx, teammate);
            // Ground the switch gains or gives up, in units, folded into
            // the same score. Bounded so it breaks ties and outranks a
            // marginally freer man without ever vetoing the only option.
            let gained = my_goal_distance - (goal - teammate.position).magnitude();
            let assigned = if far_holder == Some(teammate.id) {
                5.0
            } else {
                0.0
            };
            space + (gained / 40.0).clamp(-6.0, 6.0) + assigned
        };

        ctx.players()
            .teammates()
            .all()
            .filter(|teammate| Self::free_flank(ctx, teammate))
            .filter_map(|teammate| {
                let odds = ctx.player().clear_pass(teammate.id)?;
                Some((teammate.id, odds.price(score(&teammate))))
            })
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(id, _)| id)
    }

    fn calculate_space_around_player(
        &self,
        ctx: &StateProcessingContext,
        player: &MatchPlayerLite,
    ) -> f32 {
        // Calculate the amount of free space around a player
        let space_radius = 10.0; // Adjust the radius as needed
        let num_opponents_nearby = ctx
            .tick_context
            .grid
            .opponents(player.id, space_radius)
            .count();

        space_radius - num_opponents_nearby as f32
    }
}
