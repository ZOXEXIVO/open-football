//! An owner's permission to look for minutes belongs to one acquisition.
//! Advertising text and a depth recommendation cannot issue that permission.
use super::guard::LoanAssetGuard;
#[cfg(feature = "career-census")]
use super::observation::LoanLook;
use crate::club::player::mind::MindSituation;
use crate::club::player::mind::access::Blockage;
use crate::club::player::mind::objective::loans::LoanPreference;
use crate::transfers::deal::pitch::PitchClaim;
use crate::transfers::pipeline::{LoanOutReason, LoanOutStatus};
use crate::transfers::view::world::WorldPool;
use crate::{Club, Player, PlayerPlan, PlayerPlanRole, PlayerSquadStatus, TeamType};
use chrono::{Duration, NaiveDate};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReleaseGround {
    Development,
    Blocked,
    Promise,
    Owner,
    Cover,
    Contract,
    Choice,
    Board,
    Expired,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct LoanRelease {
    owner: u32,
    acquisition: NaiveDate,
    joined: Option<NaiveDate>,
    decided: NaiveDate,
    until: NaiveDate,
    ground: ReleaseGround,
    pub(crate) duties: Option<LoanPreference>,
    pub(crate) subsidy: Option<f32>,
    pub(crate) funded_below: Option<u16>,
}

impl LoanRelease {
    const REVIEW_DAYS: i64 = 28;
}

impl ReleaseGround {
    pub(crate) fn approved(self) -> bool {
        matches!(self, Self::Development | Self::Blocked)
    }
}

impl Player {
    pub(crate) fn promised_at_home(&self, owner: u32) -> bool {
        self.decision_history.recruitment_pledges.iter().any(|p| {
            p.pitch.club_id == owner
                && (p.coaching_review.is_none() && p.pitch.coaching.is_some()
                    || p.outcome.is_none() && matches!(p.pitch.claim, PitchClaim::Start { .. }))
        })
    }

    /// A squad rank can outlast the playing time that justified it.
    /// Reconsider it at a review using only this owner's opportunities.
    fn stalled_home_role(&self, owner: u32, day: NaiveDate) -> bool {
        let history = &self.mind.career.history;
        let fixtures = u16::from(MindSituation::TRACKED_APPS);
        let unused = history.follow_up.is_none()
            && history.home.eligible >= fixtures
            && history.home.starts == 0
            && history.home.minutes == 0;
        history.owner == owner
            && history.home.club == owner
            && self.needs_loan_minutes()
            && history.home.cause == Some(Blockage::SeniorOmissions)
            && self
                .squad_standing_view
                .is_some_and(|s| s.squad_tier == TeamType::Main)
            // Staff may propose a loan before a debut. Once he has
            // played, require the player's own current request.
            && self.mind.career.objective.map_or(unused, |o| {
                o.club == owner && o.chosen <= day && o.review >= day && o.accepts_placement()
            })
            && self.plan.as_ref().is_some_and(|plan| {
                plan.owner == Some(owner)
                    && plan.role != PlayerPlanRole::ImmediateStarter
                    && (day - plan.started).num_days() >= PlayerPlan::REVIEW_DAYS
                    && (unused || history.follow_up.is_some_and(|r| {
                        // A start or half a match resets the gap. A start
                        // last season cannot protect a place indefinitely.
                        r.first >= plan.started
                            && r.last <= day
                            && r.gap >= fixtures
                            && !self.established_home_role(owner, r.first, day)
                    }))
            })
    }

    fn home_promise(&self, owner: u32, day: NaiveDate) -> bool {
        let senior = |role: &PlayerSquadStatus| {
            matches!(
                role,
                PlayerSquadStatus::KeyPlayer
                    | PlayerSquadStatus::FirstTeamRegular
                    | PlayerSquadStatus::FirstTeamSquadRotation
                    | PlayerSquadStatus::MainBackupPlayer
            )
        };
        // A negotiated role follows the player across squads. The monthly
        // rank and the original internal plan are separate from that pledge.
        if self.promised_at_home(owner)
            || self.contract.as_ref().is_some_and(|c| {
                c.promised_squad_status
                    .as_ref()
                    .is_some_and(|(role, until)| day <= *until && senior(role))
            })
        {
            return true;
        }
        let ranked = self.contract.as_ref().is_some_and(|c| {
            senior(&c.squad_status)
                && self
                    .squad_standing_view
                    .is_none_or(|v| v.squad_tier == TeamType::Main)
        });
        let planned = self.signing_protection_active(day)
            && self.plan.as_ref().is_some_and(|plan| {
                plan.acquisition_known
                    && plan.role != PlayerPlanRole::Development
                    && plan.mandate.prospect_appraisal.is_none()
            });
        let starter = self.contract.as_ref().is_some_and(|c| {
            matches!(
                c.squad_status,
                PlayerSquadStatus::KeyPlayer | PlayerSquadStatus::FirstTeamRegular
            )
        });
        (ranked || planned) && (starter || !self.stalled_home_role(owner, day))
    }

    pub(crate) fn release_decision(&self, owner: u32, day: NaiveDate) -> Option<ReleaseGround> {
        use ReleaseGround::*;
        let plan = self.plan.as_ref()?;
        let approval = plan.release?;
        Some(
            if approval.owner != owner
                || plan.owner.is_some_and(|c| c != owner)
                || approval.acquisition != plan.started
                || approval.joined != self.last_transfer_date
            {
                Owner
            } else if day < approval.decided || day > approval.until {
                Expired
            } else if self.placement_held(day) || self.is_force_match_selection {
                Cover
            } else if !self.placement_authorised(day) {
                Choice
            } else if self
                .contract
                .as_ref()
                .is_none_or(|c| c.expiration <= day + Duration::days(90))
            {
                Contract
            } else if self.home_promise(owner, day) {
                Promise
            } else {
                approval.ground
            },
        )
    }

    pub(crate) fn release_deadline(&self, day: NaiveDate) -> Option<NaiveDate> {
        self.plan
            .as_ref()?
            .release
            .map(|a| a.until)
            .filter(|_| self.released_for_minutes(day))
    }

    pub(crate) fn released_for_minutes(&self, day: NaiveDate) -> bool {
        self.plan
            .as_ref()
            .and_then(|p| p.owner)
            .and_then(|id| self.release_decision(id, day))
            .is_some_and(ReleaseGround::approved)
    }
}

impl Club {
    fn release_ground(&self, p: &Player, day: NaiveDate, ground: ReleaseGround) -> ReleaseGround {
        use ReleaseGround::*;
        if p.plan
            .as_ref()
            .and_then(|p| p.owner)
            .is_some_and(|id| id != self.id)
        {
            return Owner;
        }
        if !ground.approved() {
            return ground;
        }
        if p.placement_held(day) || p.is_force_match_selection {
            return Cover;
        }
        if !p.open_to_placement(day) {
            return Choice;
        }
        if !p.placement_term_available(day) {
            return Contract;
        }
        if p.home_promise(self.id, day) {
            return Promise;
        }
        if self.transfer_plan.keeps_in_the_side(p, day)
            || !LoanAssetGuard::willingness_for(self, p, day).entertains()
        {
            return Board;
        }
        ground
    }

    /// A development spell keeps an existing wage on our books. A club
    /// trying to shed that liability cannot promise to take it all back.
    pub(crate) fn can_retain_salary(&self, player: &Player) -> bool {
        !self.finance.debt.standing.blocks_transfer_spending()
            && self.finance.balance.balance >= i64::from(player.owner_wage())
    }

    pub(crate) fn decide_release(
        &mut self,
        i: usize,
        id: u32,
        day: NaiveDate,
        reason: ReleaseGround,
    ) -> bool {
        let Some(p) = self.teams.teams[i].players.find(id) else {
            return false;
        };
        if p.is_on_loan() || p.move_is_agreed() || self.placement_committed(p) {
            return false;
        }
        let ground = self.release_ground(p, day, reason);
        let funded_below = self
            .teams
            .main()
            .filter(|_| ground.approved() && self.can_retain_salary(p))
            .map(|main| main.reputation.world);
        let p = self.teams.teams[i].players.find_mut(id).unwrap();
        p.reconcile_ownership(self.id, day);
        let Some(plan) = &mut p.plan else {
            return false;
        };
        let until = day
            + Duration::days(if ground.approved() {
                LoanRelease::REVIEW_DAYS
            } else {
                7
            });
        plan.release = Some(LoanRelease {
            owner: self.id,
            acquisition: plan.started,
            joined: p.last_transfer_date,
            decided: day,
            until,
            ground,
            duties: p.mind.career.history.preference,
            subsidy: plan.loan_subsidy,
            funded_below,
        });
        #[cfg(feature = "career-census")]
        LoanLook::detail(format_args!(
            "authority {day} {id} {} {ground:?} {until} {} {:?} {:?}",
            self.id, plan.started, plan.loan_subsidy, p.mind.career.history.preference
        ));
        if !ground.approved()
            && self
                .transfer_plan
                .loan_out_candidates
                .iter()
                .any(|c| c.player_id == id && c.reason.expects_guaranteed_minutes())
        {
            self.transfer_plan.hold_placement(id);
        }
        ground.approved()
    }

    /// Review the parent's permission on its last valid day. A bid for this
    /// registration prevents a new listing, but is no reason to abandon talks.
    /// Keep the original funding ceiling, duties and the buyer's deadlines.
    pub(crate) fn review_pending_releases(&mut self, day: NaiveDate, market: WorldPool<'_>) {
        for candidate in &self.transfer_plan.loan_out_candidates {
            let id = candidate.player_id;
            if candidate.status == LoanOutStatus::Completed
                || !candidate.reason.expects_guaranteed_minutes()
            {
                continue;
            }
            let Some(team) = self.teams.find_team_with_player(id) else {
                continue;
            };
            let Some(p) = team.players.find(id) else {
                continue;
            };
            let Some(mut approval) = p.plan.as_ref().and_then(|plan| plan.release) else {
                continue;
            };
            if approval.until != day
                || !market.negotiating_loan(self.id, id, p.registration)
                || !p.released_for_minutes(day)
                || p.established_home_role(self.id, approval.decided, day)
                || self.transfer_plan.keeps_in_the_side(p, day)
                || !LoanAssetGuard::willingness_for(self, p, day).entertains()
                || approval.funded_below.is_some() && !self.can_retain_salary(p)
            {
                continue;
            }
            approval.decided = day;
            approval.until = day + Duration::days(LoanRelease::REVIEW_DAYS);
            if let Some(plan) = self
                .teams
                .find_team_with_player_mut(id)
                .and_then(|t| t.players.find_mut(id))
                .and_then(|p| p.plan.as_mut())
            {
                plan.release = Some(approval);
                #[cfg(feature = "career-census")]
                LoanLook::detail(format_args!(
                    "authority {day} {id} {} {:?} {} {} {:?} {:?} renewed",
                    self.id,
                    approval.ground,
                    approval.until,
                    plan.started,
                    approval.subsidy,
                    approval.duties
                ));
            }
        }
    }

    /// Reassess an existing offer without resetting its visibility or sale terms.
    pub(crate) fn renew_releases(&mut self, day: NaiveDate) {
        let due: Vec<_> = self
            .transfer_plan
            .loan_out_candidates
            .iter()
            .filter(|c| c.reason.expects_guaranteed_minutes())
            .filter_map(|c| {
                let i = self
                    .teams
                    .teams
                    .iter()
                    .position(|t| t.players.contains(c.player_id))?;
                let p = self.teams.teams[i].players.find(c.player_id)?;
                let ground = p.plan.as_ref()?.release?.ground;
                (ground.approved()
                    && p.release_decision(self.id, day) == Some(ReleaseGround::Expired)
                    && !p.placement_held(day)
                    && !p.move_is_agreed()
                    && p.mind.career.history.home.starts < 2)
                    .then_some((i, p.id, ground))
            })
            .collect();
        for (i, id, reason) in due {
            self.decide_release(i, id, day, reason);
        }
    }

    pub(crate) fn release_conflict(
        &self,
        p: &Player,
        purpose: LoanOutReason,
        day: NaiveDate,
    ) -> bool {
        purpose.expects_guaranteed_minutes()
            && p.release_decision(self.id, day)
                .is_some_and(|r| !r.approved())
    }
}
