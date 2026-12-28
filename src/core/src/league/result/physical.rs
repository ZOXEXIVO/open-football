use super::LeagueResult;
use super::data_access::LeagueProcessAccess;
use crate::club::player::events::match_exertion::MatchWork;
use crate::r#match::{MatchResult, MatchResultRaw};
use chrono::NaiveDate;

impl LeagueResult {
    pub(super) fn apply_post_match_physical_effects<D: LeagueProcessAccess>(
        result: &MatchResult,
        details: &MatchResultRaw,
        data: &mut D,
        is_friendly: bool,
        date: NaiveDate,
    ) {
        for side in [&details.left_team_players, &details.right_team_players] {
            let development = data.team(side.team_id).is_some_and(|team| {
                team.team_type.is_youth() || team.team_type.is_senior_reserve()
            });
            let work = if development && !result.friendly {
                MatchWork::Development
            } else if is_friendly {
                MatchWork::Friendly
            } else {
                MatchWork::Competitive
            };
            for &id in side.main.iter().chain(&side.substitutes_used) {
                if let Some(player) = data.player_mut(id) {
                    player.apply_match_exposure(
                        details,
                        side.team_id,
                        side.main.contains(&id),
                        date,
                        &result.id,
                        work,
                    );
                }
            }
        }
    }
}
