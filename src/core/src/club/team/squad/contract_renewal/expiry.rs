use super::{
    ContractRenewalManager, ProcessContractHandler, RenewalCandidate, RenewingClub,
    WageStructureSnapshot,
};
use crate::{Club, Player, PlayerContractProposal, PlayerResult};
use chrono::NaiveDate;
use rustc_hash::FxHashSet;

/// One expiring player waiting for the owner's final decision.
struct ExpiringPlayer<'a> {
    candidate: RenewalCandidate,
    player: &'a mut Player,
    salary: u32,
    pending: Option<PlayerContractProposal>,
    reserved: u32,
}

impl ContractRenewalManager {
    fn answer_expiry_offer(player: &mut Player, terms: PlayerContractProposal, date: NaiveDate) {
        ProcessContractHandler::process(player, terms, date, &mut PlayerResult::new(player.id));
    }

    /// Settle the owner's deals in renewal priority order. Earlier offers
    /// already reserve their raises until the player accepts or declines.
    pub(crate) fn settle_expiries(
        club: &mut Club,
        due: &FxHashSet<u32>,
        date: NaiveDate,
        league_reputation: u16,
        commitments: u32,
        renewed: &mut FxHashSet<u32>,
    ) {
        let Some(main) = club.first_team() else {
            return;
        };
        let (coach, skill, judgement) = Self::resolve_staff(main);
        let reputation = main.reputation.overall_score();
        let owner = RenewingClub::of(club.id, Some(main));
        let budget = club
            .finance
            .wage_budget
            .as_ref()
            .map(|b| b.amount.max(0.0) as u32);
        let mut structure = WageStructureSnapshot::from_team(main);
        structure.current_bill =
            WageStructureSnapshot::club_wide_bill(&club.teams.teams).saturating_add(commitments);
        let mut expiring = Vec::new();
        let mut outstanding = 0u64;
        for team in &mut club.teams.teams {
            for player in &mut team.players.players {
                if player.is_on_loan() {
                    continue;
                }
                let salary = player.contract.as_ref().map_or(0, |c| c.salary);
                if due.contains(&player.id) {
                    let pending = player.mailbox.take_expiry_offer();
                    if player.pending_pre_contract().is_some() {
                        if let Some(mut offer) = pending {
                            offer.renewing_club = Some(owner);
                            Self::answer_expiry_offer(player, offer, date);
                        }
                        continue;
                    }
                    if let Some(candidate) = Self::evaluate_for_expiry(player, date) {
                        let reserved = pending
                            .as_ref()
                            .map_or(0, |p| p.salary.saturating_sub(salary));
                        outstanding += u64::from(reserved);
                        expiring.push(ExpiringPlayer {
                            candidate,
                            player,
                            salary,
                            pending,
                            reserved,
                        });
                    }
                } else {
                    structure.current_bill = structure
                        .current_bill
                        .saturating_add(player.mailbox.pending_raise(salary));
                }
            }
        }
        expiring.sort_by_key(|case| case.candidate.priority());
        let mut highest = false;
        for ExpiringPlayer {
            candidate,
            player,
            salary,
            pending,
            reserved,
        } in expiring
        {
            outstanding = outstanding.saturating_sub(u64::from(reserved));
            let proposal = if let Some(mut terms) = pending {
                terms.renewing_club = Some(owner);
                terms
            } else {
                let pricing = WageStructureSnapshot {
                    current_bill: structure
                        .current_bill
                        .saturating_add(u32::try_from(outstanding).unwrap_or(u32::MAX)),
                    ..structure.clone()
                };
                let Some(terms) = Self::offer_for(
                    player,
                    owner,
                    &candidate,
                    date,
                    skill,
                    judgement,
                    reputation,
                    league_reputation,
                    budget,
                    &pricing,
                    highest,
                ) else {
                    continue;
                };
                Self::record_offer(player, date, &terms, &coach);
                terms
            };
            let match_highest = proposal.match_highest_earner;
            Self::answer_expiry_offer(player, proposal, date);
            if let Some(contract) = player.contract.as_ref().filter(|c| c.expiration > date) {
                structure.note_offer(player.id, salary, contract.salary);
                highest |= match_highest;
                player.clear_pre_contract();
                renewed.insert(player.id);
            }
        }
    }
}
