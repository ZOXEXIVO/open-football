//! The group-stage format shared by every continental club competition.
//!
//! The Champions League, Europa League, Conference League and Copa
//! Libertadores all seed up to 32 clubs into eight groups of four, play the
//! same six group matchdays, then draw the eight group winners against the
//! runners-up into a two-legged round of 16. They differ only in their match
//! nights and labels, so the format lives here once and each competition
//! supplies its own weekdays.

use super::{CompetitionStage, ContinentalMatch, ContinentalMatchweek, GroupTable, KnockoutTie};
use crate::league::Season;
use chrono::Weekday;

/// One continental group stage: the draw, its fixture list and the round of
/// 16 draw that follows it.
pub(super) struct GroupStageFormat;

impl GroupStageFormat {
    /// Seed up to 32 clubs round-robin into groups of four.
    pub(super) fn draw_groups(clubs: &[u32]) -> Vec<GroupTable> {
        let count = clubs.len().min(32);
        let num_groups = (count / 4).clamp(1, 8);
        (0..num_groups)
            .map(|group| {
                let team_ids: Vec<u32> = (0..4)
                    .filter_map(|slot| clubs.get(group + slot * num_groups).copied())
                    .collect();
                GroupTable::new(&team_ids)
            })
            .collect()
    }

    /// Append the six group matchdays: each group plays every pair home and
    /// away, two matches per matchday, on the competition's own nights.
    pub(super) fn schedule_group_matches(
        matches: &mut Vec<ContinentalMatch>,
        groups: &[GroupTable],
        season_year: u16,
        weekdays: &[Weekday],
    ) {
        let season = Season::new(season_year);
        // Round-robin: 6 matches per group (each pair plays home & away).
        let fixtures = [
            (0, 1, 2, 3, 0), // MD1: 0v1, 2v3
            (2, 0, 3, 1, 1), // MD2: 2v0, 3v1
            (0, 3, 1, 2, 2), // MD3: 0v3, 1v2
            (3, 0, 2, 1, 3), // MD4: 3v0, 2v1 (reverse)
            (1, 0, 3, 2, 4), // MD5: 1v0, 3v2
            (0, 2, 1, 3, 5), // MD6: 0v2, 1v3
        ];

        for (group_idx, group) in groups.iter().enumerate() {
            let teams: Vec<u32> = group.rows.iter().map(|row| row.team_id).collect();
            if teams.len() < 4 {
                continue;
            }

            for (home_first, away_first, home_second, away_second, matchday) in fixtures {
                for (home, away) in [
                    (teams[home_first], teams[away_first]),
                    (teams[home_second], teams[away_second]),
                ] {
                    matches.push(ContinentalMatch {
                        home_team: home,
                        away_team: away,
                        date: ContinentalMatchweek::day(
                            &season,
                            ContinentalMatchweek::LEAGUE_PHASE[matchday],
                            weekdays,
                            group_idx,
                        ),
                        stage: CompetitionStage::GroupStage,
                        match_id: String::new(),
                        result: None,
                    });
                }
            }
        }
    }

    /// Draw each group winner against a runner-up (winner i vs runner-up
    /// i+1, wrapping).
    pub(super) fn knockout_ties(groups: &[GroupTable]) -> Vec<KnockoutTie> {
        let mut winners = Vec::new();
        let mut runners_up = Vec::new();
        for group in groups {
            if group.rows.len() >= 2 {
                let (winner, runner_up) = group.qualifiers();
                winners.push(winner);
                runners_up.push(runner_up);
            }
        }

        let num_ties = winners.len().min(runners_up.len());
        winners
            .iter()
            .enumerate()
            .take(num_ties)
            .map(|(index, &winner)| {
                let runner_up = (index + 1) % runners_up.len();
                KnockoutTie::new(winner, runners_up[runner_up])
            })
            .collect()
    }

    /// Append both legs of every round-of-16 tie, the return leg hosted by
    /// the second team.
    pub(super) fn schedule_round_of_16(
        matches: &mut Vec<ContinentalMatch>,
        ties: &[KnockoutTie],
        season_year: u16,
        weekdays: &[Weekday],
    ) {
        let season = Season::new(season_year);
        for (index, tie) in ties.iter().enumerate() {
            let first_leg = ContinentalMatchweek::leg(
                &season,
                &ContinentalMatchweek::ROUND_OF_16_FIRST_LEGS,
                weekdays,
                index,
            );
            let second_leg = ContinentalMatchweek::leg(
                &season,
                &ContinentalMatchweek::ROUND_OF_16_SECOND_LEGS,
                weekdays,
                index,
            );
            matches.push(ContinentalMatch {
                home_team: tie.home_team,
                away_team: tie.away_team,
                date: first_leg,
                stage: CompetitionStage::RoundOf16,
                match_id: String::new(),
                result: None,
            });
            matches.push(ContinentalMatch {
                home_team: tie.away_team,
                away_team: tie.home_team,
                date: second_leg,
                stage: CompetitionStage::RoundOf16,
                match_id: String::new(),
                result: None,
            });
        }
    }
}
