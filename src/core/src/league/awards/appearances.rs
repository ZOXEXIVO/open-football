//! One walk over a set of match results, yielding every player who
//! appeared.
//!
//! Player of the Week and the season/monthly awards fold the same
//! `PlayerMatchEndStats` into their own aggregates; without a shared walk
//! each re-implemented "skip friendlies, skip detail-less results, split
//! home and away, chain starters and used substitutes" — four copies of
//! the same rules that had to be kept in sync by hand.

use crate::r#match::MatchResult;
use crate::r#match::engine::result::PlayerMatchEndStats;

/// One player's line in one match, normalised for award folding.
pub struct Appearance<'a> {
    pub player_id: u32,
    pub stats: &'a PlayerMatchEndStats,
    pub is_motm: bool,
    pub team_won: bool,
    pub is_starter: bool,
    /// Goals conceded by this player's side.
    pub goals_against: u8,
}

/// Visit every appearance in a set of match results.
pub struct AppearanceWalk;

impl AppearanceWalk {
    /// Visit every appearance in `matches`. Friendly matches and matches
    /// without `details` (no player stats — typically AI-batched) are skipped.
    pub fn for_each<'a, I, F>(matches: I, mut visit: F)
    where
        I: IntoIterator<Item = &'a MatchResult>,
        F: FnMut(Appearance<'a>),
    {
        for m in matches {
            if m.friendly {
                continue;
            }
            let Some(details) = m.details.as_ref() else {
                continue;
            };
            let home_id = m.home_team_id;
            let home_goals = m.score.home_team.get();
            let away_goals = m.score.away_team.get();
            let motm = details.player_of_the_match_id;

            for side in [&details.left_team_players, &details.right_team_players] {
                let is_home = side.team_id == home_id;
                let (scored, conceded) = if is_home {
                    (home_goals, away_goals)
                } else {
                    (away_goals, home_goals)
                };
                let team_won = scored > conceded;

                for (player_id, is_starter) in side
                    .main
                    .iter()
                    .map(|id| (*id, true))
                    .chain(side.substitutes_used.iter().map(|id| (*id, false)))
                {
                    let Some(stats) = details.player_stats.get(&player_id) else {
                        continue;
                    };
                    visit(Appearance {
                        player_id,
                        stats,
                        is_motm: motm == Some(player_id),
                        team_won,
                        is_starter,
                        goals_against: conceded,
                    });
                }
            }
        }
    }
}
