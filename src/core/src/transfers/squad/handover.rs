use crate::club::board::mandate::{MandateIncumbent, PlannedShirt};
use crate::club::player::{OwnershipIntention, PlanReason};
use crate::r#match::squad::selection::TacticalDuty;
use crate::transfers::pipeline::{Handover, TransferRequest, TransferRequestStatus};
use crate::{Club, Person, Player, Team};
use chrono::NaiveDate;

impl TransferRequest {
    pub(super) fn for_handover(mut self, player: &Player, team: &Team, date: NaiveDate) -> Self {
        let plan = player.plan();
        let shirt = team
            .staffs
            .head_coach()
            .squad_plan
            .entry(player.id)
            .and_then(|e| e.shirt)
            .or_else(|| plan.and_then(|p| p.intention.shirt))
            .unwrap_or(self.position);
        let due = plan.map_or_else(
            || OwnershipIntention::campaign_end(date),
            |p| p.intention.horizon,
        );
        let contract = player.contract.as_ref();
        self.position = shirt;
        self.duty = TacticalDuty::for_shirt(shirt, team.tactics.as_ref());
        self.incumbent = Some(MandateIncumbent {
            player_id: player.id,
            age: player.age(date),
        });
        self.handover = Some(Handover {
            team_id: team.id,
            duty: self.duty,
            incumbent: player.id,
            owned_since: plan
                .map(|p| p.started)
                .or_else(|| contract.and_then(|c| c.started)),
            shirt,
            due: contract.map_or(due, |c| due.min(c.expiration)),
        });
        self
    }
}

pub(super) struct HandoverReview;

impl HandoverReview {
    pub fn reconcile(
        club: &mut Club,
        mut requests: Vec<TransferRequest>,
        date: NaiveDate,
    ) -> Vec<TransferRequest> {
        let Some(main) = club.teams.main() else {
            return requests;
        };
        let mut jobs = Vec::new();
        for r in requests
            .iter()
            .chain(club.transfer_plan.transfer_requests.iter().filter(|r| {
                !matches!(
                    r.status,
                    TransferRequestStatus::Abandoned | TransferRequestStatus::Fulfilled
                )
            }))
        {
            if let Some(job) = r.handover
                && !jobs.iter().any(|&(known, _)| known == job)
            {
                jobs.push((job, r.ideal_ability));
            }
        }
        let mut reserved = Vec::new();
        let mut closed = Vec::new();
        for (job, required) in jobs {
            if let Some(id) = club.handover_successor(job, required, &reserved, date) {
                reserved.push(id);
                closed.push(job);
            }
        }
        requests.retain(|r| r.handover.is_none_or(|job| !closed.contains(&job)));
        let mut resolved = Vec::new();
        for r in &mut club.transfer_plan.transfer_requests {
            let Some(job) = r.handover else { continue };
            if matches!(
                r.status,
                TransferRequestStatus::Fulfilled | TransferRequestStatus::Abandoned
            ) {
                continue;
            }
            if closed.contains(&job) {
                resolved.push(r.id);
            } else if !requests.iter().any(|new| new.handover == Some(job))
                && main.players.find(job.incumbent).is_none_or(|p| {
                    let renewed = r.clone().for_handover(p, main, date);
                    renewed.handover != Some(job)
                })
            {
                r.status = TransferRequestStatus::Abandoned;
            }
        }
        for id in resolved {
            club.transfer_plan.cover_request_from_within(id);
        }
        requests
    }
}

impl PlannedShirt {
    pub(super) fn promised(player: &Player, date: NaiveDate) -> Option<Self> {
        use crate::club::player::OwnershipObjective;
        let plan = player.plan()?;
        let contract = player.contract.as_ref()?;
        let shirt = plan.intention.shirt?;
        if player.move_is_agreed() || player.player_attributes.is_injured {
            return None;
        }
        let loan = player.contract_loan.as_ref();
        let available = if let Some(loan) = loan {
            if loan.loan_future_fee_obligation
                || !(plan.stage.is_first_team()
                    || matches!(
                        plan.intention.objective,
                        OwnershipObjective::Retain | OwnershipObjective::Succeed
                    ))
                || (player.happiness.official_minutes_since_join < 360
                    && player.statistics.played < 4)
            {
                return None;
            }
            loan.expiration
        } else if plan.intention.objective == OwnershipObjective::Succeed
            || (plan.intention.reason == PlanReason::Graduation
                && plan.intention.counterpart.is_some())
        {
            plan.intention.horizon
        } else {
            return None;
        };
        (contract.expiration > available.max(date)).then_some(Self {
            player: player.id,
            shirt,
            available,
        })
    }

    pub(super) fn for_shirt(
        country: &crate::Country,
        club: &Club,
        shirt: crate::PlayerPositionType,
        date: NaiveDate,
    ) -> Option<Self> {
        let homes = club
            .teams
            .iter()
            .flat_map(|t| t.players.iter())
            .filter(|p| !p.is_on_loan())
            .filter_map(|p| Self::promised(p, date));
        let market = country.transfer_market.development.as_deref();
        let loans = market.into_iter().flat_map(|m| m.returning_shirts(club.id));
        let local = country
            .clubs
            .iter()
            .filter(|_| market.is_none())
            .flat_map(|c| c.teams.iter())
            .flat_map(|t| t.players.iter())
            .filter(|p| p.is_loaned_out_from(club.id))
            .filter_map(|p| Self::promised(p, date));
        homes
            .chain(loans)
            .chain(local)
            .filter(|r| r.shirt == shirt)
            .min_by_key(|r| (r.available, r.player))
    }
}
