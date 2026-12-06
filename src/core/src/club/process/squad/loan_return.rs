use super::pathway::{LoanReturnVerdict, PathwayReview};
use crate::LoanSpellVerdict;
use crate::club::finance::DevelopmentReturnReview;
use crate::club::player::squad::plan::OwnershipObjective;
use crate::club::staff::perception::AbilityEstimator;
use crate::transfers::deal::offer::PromisedSquadStatus;
use crate::transfers::pipeline::{
    RecruitmentHorizon, ShortlistCandidateStatus, TransferRequestStatus,
};
use crate::{Club, PathwayStage, Player, PlayerPlan, PlayerStatusType};
use chrono::NaiveDate;

#[derive(Clone, Copy)]
pub(crate) struct ReturnBid {
    pub buyer: u32,
    pub fee: i64,
    pub personal_terms_agreed: bool,
}

#[derive(Clone, Copy)]
pub(super) struct ReturnMarket {
    pub request: Option<u32>,
    outside_target: Option<u32>,
    borrower: u32,
    bid: Option<ReturnBid>,
    wants_out: bool,
}

impl ReturnMarket {
    pub fn read(
        club: &Club,
        player: &Player,
        bid: Option<ReturnBid>,
        day: NaiveDate,
    ) -> Option<Self> {
        player.plan.as_ref()?.mandate.development_objective()?;
        let spell = player
            .statistics_history
            .completed_loans
            .iter()
            .rev()
            .find(|s| s.parent_club_id == club.id && s.ended == day)?;
        let level = AbilityEstimator::observable_level(player);
        let plan = &club.transfer_plan;
        let request = plan
            .transfer_requests
            .iter()
            .filter(|r| {
                r.horizon() == RecruitmentHorizon::Immediate
                    && r.position.position_group() == player.position().position_group()
                    && r.handover.is_none_or(|job| {
                        player
                            .contract
                            .as_ref()
                            .is_some_and(|c| c.expiration > job.due.max(day))
                            && crate::RoleFamiliarity::level_for_slot(&player.positions, job.shirt)
                                >= 14.0
                    })
                    && matches!(
                        r.status,
                        TransferRequestStatus::Pending
                            | TransferRequestStatus::ScoutingActive
                            | TransferRequestStatus::Shortlisted
                    )
            })
            .min_by_key(|r| r.id);
        let target = request.and_then(|r| {
            let shortlist = plan
                .shortlists
                .iter()
                .find(|s| s.transfer_request_id == r.id)?;
            shortlist
                .candidates
                .iter()
                .filter(|c| c.status == ShortlistCandidateStatus::Available)
                .filter_map(|c| {
                    plan.scouting_reports
                        .iter()
                        .filter(|s| s.player_id == c.player_id)
                        .max_by_key(|s| s.assessed_ability)
                        .map(|s| (c.player_id, s.assessed_ability))
                })
                .max_by_key(|(_, ability)| *ability)
        });
        Some(Self {
            request: request
                .filter(|r| level >= r.min_ability && target.is_none_or(|t| level >= t.1))
                .map(|r| r.id),
            outside_target: target.map(|t| t.0),
            borrower: spell.borrower_club_id,
            bid,
            wants_out: player.statuses.has(PlayerStatusType::Req),
        })
    }

    pub fn decision(
        self,
        ordinary: LoanReturnVerdict,
        plan: &PlayerPlan,
        home_share: f32,
        verdict: LoanSpellVerdict,
    ) -> LoanReturnVerdict {
        if self.would_sell(plan, home_share) {
            return LoanReturnVerdict::sell(PathwayStage::SellAtPeak, 1.0);
        }
        if self.request.is_some()
            && home_share >= PathwayReview::ASKED_PLAYING_SHARE
            && matches!(
                verdict,
                LoanSpellVerdict::Standout | LoanSpellVerdict::Successful
            )
        {
            return LoanReturnVerdict::promote(
                PathwayStage::Rotation,
                PromisedSquadStatus::FirstTeamSquadRotation,
                PathwayReview::SUCCESSFUL_PROMISE_DAYS,
            );
        }
        ordinary
    }

    fn would_sell(self, plan: &PlayerPlan, home_share: f32) -> bool {
        let Some(bid) = self.bid else { return false };
        let basis = plan
            .mandate
            .prospect_appraisal
            .map_or(plan.mandate.approved_fee, |a| {
                a.expected_cost.max(plan.mandate.approved_fee)
            });
        let blocked = self.request.is_none() && home_share < 0.45;
        let trading = plan.intention.objective == OwnershipObjective::DevelopForSale;
        (self.wants_out || bid.personal_terms_agreed || blocked && trading)
            && bid.fee as f64 >= basis.max(1.0)
    }

    pub fn record(
        self,
        club: &mut Club,
        player: u32,
        decision: LoanReturnVerdict,
        home_share: f32,
        day: NaiveDate,
    ) {
        let stage = decision
            .stage
            .filter(|_| decision.loan_purpose.is_none())
            .unwrap_or_else(|| {
                club.teams
                    .find_team_with_player(player)
                    .and_then(|t| t.players.find(player))
                    .map_or(PathwayStage::Reassess, Player::pathway_stage)
            });
        let covered = self
            .request
            .filter(|_| decision.promise.is_some() && stage.is_first_team());
        if let Some(id) = covered {
            club.transfer_plan.cover_request_from_within(id);
        }
        if let Some(holding) = club.finance.development.active(player) {
            holding.returns.push(DevelopmentReturnReview {
                day,
                borrower: self.borrower,
                stage,
                home_share,
                outside_target: self.outside_target,
                covered_request: covered,
                bid: self.bid.map(|b| (b.buyer, b.fee)),
            });
        }
    }
}

impl Club {
    pub(super) fn return_to_main(&mut self, player: u32, from: usize, main: usize, day: NaiveDate) {
        let from_info = self.teams.teams[from].history_info();
        let to_info = self.teams.teams[main].history_info();
        let senior = self.teams.teams[from].team_type.is_own_team();
        if let Some(mut player) = self.teams.teams[from].players.take_player(&player) {
            player.on_intra_club_move(&from_info, &to_info, senior, true, day);
            self.teams.teams[main].players.add(player);
        }
    }
}
