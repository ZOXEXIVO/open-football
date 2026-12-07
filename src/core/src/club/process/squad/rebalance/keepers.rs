use super::{MoveReason, PendingMove};
use crate::club::process::squad::SeniorKeeperRoles;
use crate::{Club, Person, Player, PlayerFieldPositionGroup, PlayerStatusType};
use chrono::NaiveDate;
use std::cmp::Reverse;

impl Club {
    pub(super) fn keeper_placements(
        &self,
        main: usize,
        date: NaiveDate,
    ) -> (Vec<PendingMove>, Vec<(u32, u8)>) {
        let teams = &self.teams.teams;
        let roles = self.senior_keeper_roles(date);
        let mut counts: Vec<_> = teams
            .iter()
            .map(|t| {
                t.players
                    .iter()
                    .filter(|p| p.positions.is_goalkeeper())
                    .count()
            })
            .collect();
        let mut excess: Vec<_> = teams[main]
            .players
            .iter()
            .filter(|p| {
                p.positions.is_goalkeeper()
                    && !roles.contains(p.id)
                    && !p.is_force_match_selection
                    && !p.has_protected_senior_signing(date)
                    && !p.move_is_agreed()
                    && !p.is_on_loan()
            })
            .collect();
        excess.sort_by_key(|p| (Reverse(p.age(date)), p.id));
        let outfield: Vec<_> = teams
            .iter()
            .zip(&counts)
            .map(|(t, n)| t.players.len() - n)
            .collect();
        let destination = |p: &Player, counts: &[usize], leaving: Option<usize>| {
            SeniorKeeperRoles::development_team(teams, p.birth_date, date, |i| {
                let keepers = counts[i] - usize::from(Some(i) == leaving);
                (keepers, outfield[i] + keepers)
            })
        };
        let mut moves = Vec::new();
        for id in [roles.first, roles.deputy, roles.third]
            .into_iter()
            .flatten()
        {
            let Some((from, p)) = teams
                .iter()
                .enumerate()
                .filter(|(i, _)| *i != main)
                .find_map(|(i, t)| t.players.find(id).map(|p| (i, p)))
            else {
                continue;
            };
            if p.is_force_match_selection {
                continue;
            }
            let donor_needs_cover = counts[from] <= 1 && teams[from].has_playing_programme(date);
            if donor_needs_cover
                || counts[main] >= PlayerFieldPositionGroup::Goalkeeper.ideal_squad_depth()
            {
                let exchange = excess.iter().enumerate().find_map(|(i, k)| {
                    let to = if donor_needs_cover {
                        teams[from]
                            .team_type
                            .accepts_development_age(k.birth_date, date)
                            .then_some(from)
                    } else {
                        destination(k, &counts, Some(from))
                    };
                    to.map(|to| (i, to))
                });
                let Some((i, to)) = exchange else { continue };
                moves.push(PendingMove::development(main, to, excess.remove(i).id));
                counts[to] += 1;
                counts[main] -= 1;
            }
            counts[from] -= 1;
            counts[main] += 1;
            moves.push(PendingMove {
                from,
                to: main,
                player_id: id,
                reason: MoveReason::for_keeper(p, &teams[main].slug, date),
                clears_by_margin: true,
                withdraws_loan: p.statuses.has(PlayerStatusType::Loa)
                    || self
                        .transfer_plan
                        .loan_out_candidates
                        .iter()
                        .any(|c| c.player_id == id),
            });
        }
        let mut blocked = Vec::new();
        for p in excess {
            if let Some(to) = destination(p, &counts, None) {
                moves.push(PendingMove::development(main, to, p.id));
                counts[to] += 1;
            } else if roles.emergency != Some(p.id) {
                blocked.push((p.id, p.age(date)));
            }
        }
        (moves, blocked)
    }
}

impl MoveReason {
    fn for_keeper(p: &Player, senior_slug: &str, date: NaiveDate) -> Self {
        if p.age(date) <= 21
            && !p
                .statistics_history
                .current
                .iter()
                .any(|spell| spell.team_slug == senior_slug)
            && !p
                .statistics_history
                .items
                .iter()
                .any(|spell| spell.team_slug == senior_slug)
        {
            MoveReason::PromotionReady
        } else {
            MoveReason::Recall
        }
    }
}
