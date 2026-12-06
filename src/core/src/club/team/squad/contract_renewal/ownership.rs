use super::*;
use crate::{Club, SimulatorData};
use rustc_hash::FxHashMap;
use std::cmp::Reverse;

struct RenewalDecision {
    owner: u32,
    player: u32,
    offer: Option<(PlayerContractProposal, String)>,
}

impl ContractRenewalManager {
    pub(crate) fn review_owners(world: &mut SimulatorData, date: NaiveDate) {
        let countries = world.continents.iter().flat_map(|c| &c.countries);
        let mut loans = FxHashMap::<u32, Vec<&Player>>::default();
        for p in countries
            .clone()
            .flat_map(|c| &c.clubs)
            .flat_map(|c| c.teams.iter())
            .flat_map(|t| t.players.iter())
        {
            if let Some(owner) = p.contract_loan.as_ref().and_then(|c| c.loan_from_club_id) {
                loans.entry(owner).or_default().push(p);
            }
        }
        let mut decisions = Vec::new();
        for country in countries {
            for club in &country.clubs {
                let pending =
                    crate::transfers::view::club::ClubView::incoming_payroll(country, club.id, 0)
                        as u32;
                Self::owner_decisions(
                    club,
                    loans.get(&club.id).map_or(&[], Vec::as_slice),
                    pending,
                    date,
                    &mut decisions,
                );
            }
        }
        for decision in decisions {
            let Some(player) = world.player_mut(decision.player) else {
                continue;
            };
            if let Some((proposal, coach)) = decision.offer {
                Self::deliver(player, date, proposal, &coach);
            } else {
                player.review_contract_control(date);
                let revision = player.plan().and_then(|p| {
                    p.revisions
                        .last()
                        .filter(|r| r.date == date)
                        .map(|&r| (p.started, r))
                });
                if let Some((spell, revision)) = revision
                    && let Some(club) = world.club_mut(decision.owner)
                {
                    club.board
                        .mandate_ledger
                        .record_revision(decision.player, spell, revision);
                }
            }
        }
    }

    fn owner_decisions(
        club: &Club,
        away: &[&Player],
        pending: u32,
        date: NaiveDate,
        decisions: &mut Vec<RenewalDecision>,
    ) {
        let Some(main) = club.teams.main() else {
            return;
        };
        let mut candidates = Vec::new();
        for idx in [club.teams.main_index(), club.teams.reserve_index()]
            .into_iter()
            .flatten()
        {
            let team = &club.teams.teams[idx];
            for candidate in Self::collect_candidates(team, date) {
                if let Some(player) = team.players.find(candidate.player_id) {
                    candidates.push((candidate, player, team));
                }
            }
        }
        for &player in away {
            if let Some(candidate) = Self::evaluate_for_parent(player, date, main.team_type) {
                candidates.push((candidate, player, main));
            }
        }
        candidates.sort_by_key(|(c, _, _)| {
            (
                Reverse(c.plan_priority),
                Reverse(c.final_panic || c.bosman_pressure),
                c.months_remaining,
                Reverse(Self::status_priority(&c.effective_status)),
                c.player_id,
            )
        });
        let home = club.teams.iter().flat_map(|t| t.players.iter());
        let reserved = home
            .clone()
            .filter(|p| !p.is_on_loan())
            .chain(away.iter().copied())
            .map(|p| {
                let salary = p.contract.as_ref().map_or(0, |c| c.salary);
                p.mailbox
                    .pending()
                    .map(|m| {
                        let PlayerMessageType::ContractProposal(proposal) = &m.message_type;
                        proposal.salary.saturating_sub(salary)
                    })
                    .max()
                    .unwrap_or(0)
            })
            .fold(pending, u32::saturating_add);
        let mut bill = away.iter().map(|p| p.owner_wage()).fold(
            WageStructureSnapshot::club_wide_bill(&club.teams.teams).saturating_add(reserved),
            u32::saturating_add,
        );
        let budget = club
            .finance
            .wage_budget
            .as_ref()
            .map(|b| b.amount.max(0.0) as u32);
        let mut structures = FxHashMap::default();
        let mut highest = false;
        for (c, player, team) in candidates {
            let structure = structures
                .entry(team.id)
                .or_insert_with(|| WageStructureSnapshot::from_team(team));
            structure.current_bill = bill;
            let (coach, skill, judgement) = Self::resolve_staff(team);
            let offer = Self::offer_for(
                player,
                &c,
                date,
                skill,
                judgement,
                team.reputation.overall_score(),
                main.reputation.world,
                budget,
                structure,
                highest,
            );
            if let Some(proposal) = &offer {
                highest |= proposal.match_highest_earner;
                structure.note_offer(
                    player.id,
                    player.contract.as_ref().map_or(0, |c| c.salary),
                    proposal.salary,
                );
                bill = structure.current_bill;
            }
            if offer.is_none() && budget.is_none() && player.pending_contract_ask.is_none() {
                continue;
            }
            decisions.push(RenewalDecision {
                owner: club.id,
                player: player.id,
                offer: offer.map(|p| (p, coach)),
            });
        }
    }
}
