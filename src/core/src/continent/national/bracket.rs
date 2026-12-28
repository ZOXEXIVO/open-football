//! Knockout entrants in bracket order. Consecutive pairs play one another,
//! their winners form the next pair, and so on through the final.
//!
//! The letters in world_cup_2026.txt are the opponents of group winners
//! E I G D A L B K in that order. Each line identifies one set of thirds.
//! [FIFA 2026 Annexe C](https://digitalhub.fifa.com/m/636f5c9c6f29771f/original/FWC2026_regulations_EN.pdf)
//! [EURO 2028 art. 21](https://documents.uefa.com/r/Regulations-of-the-UEFA-European-Football-Championship-2026-28/Article-21-Match-system-final-tournament-knockout-stage-Online)
//! [CAF art. 75](https://www.cafonline.com/media/2c0jm3gj/afcon-regulations.pdf)
//! [U21 art. 17](https://documents.uefa.com/r/Regulations-of-the-UEFA-European-Under-21-Championship-2025-27/Article-17-Match-system-final-tournament-Online)

use super::{NationalTeamCompetition, QualifyingGroup};
use std::cmp::Reverse;

pub(super) struct FinalsDraw;

impl FinalsDraw {
    pub fn entrants(edition: &NationalTeamCompetition) -> Result<Vec<u32>, String> {
        let config = &edition.config;
        let format = &config.tournament;
        let mut groups: Vec<_> = edition.tournament_groups.iter().collect();
        groups.sort_by_key(|group| group.id);
        if groups.len() != format.group_count as usize
            || groups.iter().enumerate().any(|(index, group)| {
                group.id as usize != index
                    || group.standings.len() != format.teams_per_group as usize
                    || group.standings.len() < format.advance_per_group as usize
            })
        {
            return Err("incomplete group standings".into());
        }
        let thirds = format.best_third_placed as usize;
        if format.advance_per_group != 2 || (thirds > 0 && format.teams_per_group < 3) {
            if thirds != 0 {
                return Err("best thirds require two automatic places and a third finisher".into());
            }
            return Ok(groups
                .iter()
                .flat_map(|group| {
                    group
                        .standings
                        .iter()
                        .take(format.advance_per_group as usize)
                        .map(|s| s.country_id)
                })
                .collect());
        }
        Self::bracket(edition, &groups, thirds)
    }

    fn bracket(
        edition: &NationalTeamCompetition,
        groups: &[&QualifyingGroup],
        thirds: usize,
    ) -> Result<Vec<u32>, String> {
        let config = &edition.config;
        let first = |letter: u8| groups[(letter - b'A') as usize].standings[0].country_id;
        let second = |letter: u8| groups[(letter - b'A') as usize].standings[1].country_id;
        let field = match (groups.len(), thirds) {
            (12, 8) => {
                let t = Self::thirds(groups, 8, include_str!("world_cup_2026.txt"))?;
                // FIFA 2026 art. 12.6–12.9. M74/77 v M73/75, M83/84 v M81/82,
                // M76/78 v M79/80 and M86/88 v M85/87.
                vec![
                    [first(b'E'), t[0]],
                    [first(b'I'), t[1]],
                    [second(b'A'), second(b'B')],
                    [first(b'F'), second(b'C')],
                    [second(b'K'), second(b'L')],
                    [first(b'H'), second(b'J')],
                    [first(b'D'), t[3]],
                    [first(b'G'), t[2]],
                    [first(b'C'), second(b'F')],
                    [second(b'E'), second(b'I')],
                    [first(b'A'), t[4]],
                    [first(b'L'), t[5]],
                    [first(b'J'), second(b'H')],
                    [second(b'D'), second(b'G')],
                    [first(b'B'), t[6]],
                    [first(b'K'), t[7]],
                ]
            }
            (6, 4) if config.continent_id == Some(0) => {
                // CAF art. 75.6, columns A, B, C, D.
                let t = Self::thirds(
                    groups,
                    4,
                    "CDAB CABE CABF DABE DABF EABF CDAE CDAF CAFE DAFE CDBE CDBF ECBF EDBF CDFE",
                )?;
                vec![
                    [second(b'A'), second(b'C')],
                    [first(b'D'), t[3]],
                    [first(b'B'), t[1]],
                    [first(b'F'), second(b'E')],
                    [first(b'E'), second(b'D')],
                    [first(b'C'), t[2]],
                    [second(b'B'), second(b'F')],
                    [first(b'A'), t[0]],
                ]
            }
            (6, 4) => {
                // UEFA EURO art. 21.04, columns B, C, E, F.
                let t = Self::thirds(
                    groups,
                    4,
                    "ADBC AEBC AFBC DEAB DFAB EFBA EDCA FDCA EFCA EFDA EDBC FDCB FECB FEDB FEDC",
                )?;
                vec![
                    [first(b'B'), t[0]],
                    [first(b'A'), second(b'C')],
                    [first(b'F'), t[3]],
                    [second(b'D'), second(b'E')],
                    [first(b'E'), t[2]],
                    [first(b'D'), second(b'F')],
                    [first(b'C'), t[1]],
                    [second(b'A'), second(b'B')],
                ]
            }
            (4, 0) if config.team_level.is_under21() => {
                // UEFA Under-21 2025–27 art. 17.03–04.
                vec![
                    [first(b'A'), second(b'C')],
                    [first(b'C'), second(b'A')],
                    [first(b'B'), second(b'D')],
                    [first(b'D'), second(b'B')],
                ]
            }
            (1, 0) => vec![[first(b'A'), second(b'A')]],
            (n, 0) if n.is_power_of_two() => (0..2)
                .flat_map(|parity| (parity..n).step_by(2))
                .map(|index| {
                    [
                        groups[index].standings[0].country_id,
                        groups[index ^ 1].standings[1].country_id,
                    ]
                })
                .collect(),
            _ => {
                return Err(format!(
                    "missing bracket mapping for {} groups and {thirds} thirds",
                    groups.len()
                ));
            }
        };
        Ok(field.into_iter().flatten().collect())
    }

    /// The order of qualifying thirds determines membership only. Identify
    /// the row by the set of advancing groups, independent of input order.
    fn thirds(groups: &[&QualifyingGroup], count: usize, routes: &str) -> Result<Vec<u32>, String> {
        let mut ranked: Vec<_> = groups.iter().map(|g| (g.id, &g.standings[2])).collect();
        // Published football measures, with the frozen draw order for
        // equal records when no fair-play scores were supplied.
        ranked.sort_by_key(|(_, s)| Reverse((s.points, s.goal_difference(), s.goals_for)));
        let advancing: Vec<u8> = ranked
            .iter()
            .take(count)
            .map(|(id, _)| b'A' + *id)
            .collect();
        routes
            .split_ascii_whitespace()
            .find(|row| row.len() == count && row.bytes().all(|letter| advancing.contains(&letter)))
            .map(|row| {
                row.bytes()
                    .map(|letter| groups[(letter - b'A') as usize].standings[2].country_id)
                    .collect()
            })
            .ok_or_else(|| {
                format!(
                    "no third-place mapping for {:?}",
                    String::from_utf8_lossy(&advancing)
                )
            })
    }
}
