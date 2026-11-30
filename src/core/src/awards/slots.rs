use super::weekly::WeeklyAwardsTick;
use crate::PlayerFieldPositionGroup;
use crate::league::awards::{CandidateAggregate, TeamOfTheWeekSlot};
use crate::world::SimulatorData;

impl TeamOfTheWeekSlot {
    /// Build the denormalised row every team award stores. A player who
    /// has left the world since the match is skipped, exactly as the four
    /// award ticks each used to decide for themselves.
    pub(crate) fn from_candidate(
        data: &SimulatorData,
        player_id: u32,
        position_group: PlayerFieldPositionGroup,
        score: f32,
        aggregate: &CandidateAggregate,
    ) -> Option<Self> {
        let player = data.player(player_id)?;
        let (club_id, club_name, club_slug) = WeeklyAwardsTick::resolve_club_card(data, player_id);
        Some(Self {
            player_id,
            player_name: format!(
                "{} {}",
                player.full_name.display_first_name(),
                player.full_name.display_last_name()
            ),
            player_slug: player.slug(),
            club_id,
            club_name,
            club_slug,
            position_group,
            score,
            matches_played: aggregate.matches_played,
            goals: aggregate.goals,
            assists: aggregate.assists,
            // The printed value is the plain mean, matching the weekly and
            // monthly tables. Small-sample protection belongs to the
            // selector's appearance gate and regressed score, not here.
            average_rating: aggregate.average_rating(),
        })
    }
}
