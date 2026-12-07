use super::{MoveReason, PendingMove};
use crate::{Club, Person, Player, PlayerStatusType, TeamType};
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
                    && !p.signing_protection_active(date)
                    && !p.move_is_agreed()
                    && !p.is_on_loan()
            })
            .collect();
        excess.sort_by_key(|p| (Reverse(p.age(date)), p.id));
        let fits = |p: &Player, to: usize| {
            teams[to]
                .team_type
                .development_age_cap()
                .is_none_or(|cap| p.age(date) <= cap)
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
            if counts[from] <= 1 && teams[from].league_id.is_some() {
                let Some(i) = excess.iter().position(|k| fits(k, from)) else {
                    continue;
                };
                moves.push(PendingMove::development(main, from, excess.remove(i).id));
                counts[from] += 1;
            }
            counts[from] -= 1;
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
            let destination = teams
                .iter()
                .enumerate()
                .filter(|(i, t)| {
                    *i != main
                        && t.team_type != TeamType::Main
                        && t.league_id.is_some()
                        && fits(p, *i)
                        && counts[*i] + usize::from(roles.reserve_programme == Some(t.id)) < 2
                })
                .min_by_key(|(i, t)| {
                    (
                        counts[*i],
                        t.team_type.development_age_cap().unwrap_or(u8::MAX),
                        t.id,
                    )
                });
            if let Some((to, _)) = destination {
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
