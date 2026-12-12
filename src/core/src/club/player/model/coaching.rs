//! Informal work agreed at the training ground. A place in the team is never owed.
mod request;
mod review;

use super::assurance::AssuranceSource;
use super::settlement::{AssuranceId, AssuranceSubject};
use crate::club::player::development::SkillKey;
use crate::club::player::mind::objective::Action;
use crate::club::staff::CoachPlayerBond;
use crate::transfers::deal::coaching::CoachingBlock;
use crate::{Player, PlayerPositionType, SkillType, Staff, Team};
use chrono::{Duration, NaiveDate};
pub use review::{Feedback, WorkRecord};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reply {
    Accept,
    JointTrial,
    Decline,
    Defer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Advice {
    Practise,
    Compete,
    ProtectConfidence,
    ChallengePreparation,
    CorrectTechnique,
    ContinueTrial,
    EndTrial,
    ExplainCover,
    ExplainOmission,
    SeekPlacement,
    MissedReview,
    Interrupted,
}

#[derive(Debug, Clone, Copy)]
pub struct CoachingPlan {
    pub id: AssuranceId,
    pub team: u32,
    pub requested: bool,
    pub focus: SkillKey,
    pub position: Option<PlayerPositionType>,
    pub share: f32,
    pub specialist: Option<u32>,
    pub block: Option<CoachingBlock>,
    pub target: u16,
    pub review: NaiveDate,
    pub reply: Reply,
    pub effort_target: f32,
    pub work: WorkRecord,
    pub extension: bool,
    pub last_delay: Option<NaiveDate>,
    pub feedback: Option<Feedback>,
}

impl CoachingPlan {
    pub(crate) fn propose(
        player: &Player,
        team: &Team,
        manager: &Staff,
        date: NaiveDate,
        share: f32,
        heard: bool,
    ) -> Self {
        let pending = player.current_coaching();
        let requested = player.wants_work(date);
        let id = AssuranceId {
            registration: player.registration,
            player: player.id,
            speaker: Some(manager.id),
            club: Some(team.club_id),
            spell_began: player.contract_loan.as_ref().and_then(|c| c.started),
            subject: AssuranceSubject::Coaching,
            made_on: date,
            source: AssuranceSource::PrivateTalk,
        };
        let position = Self::vacancy(player, team);
        let concern = player.observed_difficulty(date);
        let volunteered = player.volunteered_work(date);
        let focus = if position.is_some() {
            SkillKey::Tackling
        } else {
            volunteered
                .or(concern.map(|(skill, _)| skill))
                .unwrap_or_else(|| player.selection_concern())
        };
        let recovery = player.limited_work();
        let mut plan = Self {
            id,
            team: team.id,
            requested,
            focus,
            position,
            share,
            specialist: None,
            block: None,
            target: 4,
            review: date + Duration::days(42),
            reply: Reply::Defer,
            effort_target: 10.0,
            work: WorkRecord::default(),
            extension: false,
            last_delay: None,
            feedback: None,
        };
        if let Some(old) = pending
            && old.focus == focus
            && old.team == team.id
        {
            plan.target = plan.target.saturating_sub(old.work.applied.min(3));
        }
        let no_slot = !plan.reserve(team, pending.is_some(), concern);
        let bond = CoachPlayerBond::build(player, manager, date);
        let trust = player.personal_promise_trust(manager.id, None, Some(date));
        let willing = bond.training_receptiveness + trust * 0.05;
        let settled = share >= 0.55 && player.attributes.adaptability < 10.0;
        plan.reply = if !heard || willing < 0.1 || (settled && position.is_some()) {
            Reply::Decline
        } else if no_slot
            || recovery
            || willing < 0.24
            || player.coaching_at(date).is_some() && pending.is_none()
        {
            plan.review = date + Duration::days(14);
            Reply::Defer
        } else if position.is_some() && volunteered == Some(SkillKey::Finishing) {
            if manager.staff_attributes.mental.man_management >= 9 {
                Reply::JointTrial
            } else {
                Reply::Decline
            }
        } else {
            Reply::Accept
        };
        if !plan.accepted() {
            plan.specialist = None;
            plan.block = None;
        }
        plan
    }

    fn vacancy(player: &Player, team: &Team) -> Option<PlayerPositionType> {
        use PlayerPositionType::*;
        let role = match player.position() {
            MidfielderLeft | AttackingMidfielderLeft | ForwardLeft => DefenderLeft,
            MidfielderRight | AttackingMidfielderRight | ForwardRight => DefenderRight,
            _ => return None,
        };
        let covered = team
            .players
            .by_position(&role)
            .iter()
            .any(|p| p.id != player.id && !p.limited_work());
        (team.tactics().positions().contains(&role) && !covered).then_some(role)
    }

    fn reserve(&mut self, team: &Team, successor: bool, concern: Option<(SkillKey, u8)>) -> bool {
        let day = self.id.made_on;
        let available = |s: &Staff| CoachingBlock::has_capacity(team, s, day, self.review);
        if self.focus == SkillKey::GkHandling {
            if !matches!(concern, Some((SkillKey::GkHandling, n)) if n >= 2) {
                return true;
            }
            self.specialist = team
                .staffs
                .goalkeeper_coach()
                .filter(|s| s.staff_attributes.goalkeeping.handling >= 10 && available(s))
                .map(|s| s.id);
            return self.specialist.is_some();
        }
        let focus = match self.focus {
            SkillKey::Tackling => SkillType::Tackling,
            SkillKey::Crossing => SkillType::Crossing,
            SkillKey::Dribbling => SkillType::Dribbling,
            SkillKey::Heading => SkillType::Heading,
            _ => return true,
        };
        let specialist = team
            .staffs
            .iter()
            .filter(|s| CoachingBlock::can_coach(s, focus) && available(s))
            .max_by_key(|s| s.staff_attributes.coaching.working_with_youngsters);
        let Some(s) = specialist else {
            // A normal unit drill remains feasible without a specialist on the staff.
            return !successor
                && !team
                    .staffs
                    .iter()
                    .any(|s| CoachingBlock::can_coach(s, focus));
        };
        self.specialist = Some(s.id);
        self.block = Some(CoachingBlock {
            focus,
            specialist: s.id,
            days: self.target,
            starts_on: day,
            review_on: self.review,
        });
        true
    }

    fn accepted(&self) -> bool {
        matches!(self.reply, Reply::Accept | Reply::JointTrial)
    }

    pub(crate) fn active(&self, player: &Player) -> bool {
        self.id.registration == player.registration && self.accepted() && self.feedback.is_none()
    }
}

impl Player {
    pub(crate) fn current_coaching(&self) -> Option<&CoachingPlan> {
        self.decision_history
            .coaching_plans
            .iter()
            .rev()
            .find(|p| p.active(self))
    }

    pub(crate) fn has_coaching_slot(
        &self,
        specialist: u32,
        start: NaiveDate,
        end: NaiveDate,
    ) -> bool {
        self.current_coaching().is_some_and(|p| {
            p.specialist == Some(specialist) && p.review >= start && p.id.made_on <= end
        })
    }

    fn limited_work(&self) -> bool {
        self.player_attributes.is_injured || self.player_attributes.is_in_recovery()
    }

    fn selection_concern(&self) -> SkillKey {
        use PlayerPositionType::*;
        match self.position() {
            Goalkeeper => SkillKey::GkHandling,
            DefenderLeft
            | DefenderRight
            | WingbackLeft
            | WingbackRight
            | MidfielderLeft
            | MidfielderRight
            | AttackingMidfielderLeft
            | AttackingMidfielderRight
            | ForwardLeft
            | ForwardRight => SkillKey::Crossing,
            Striker | ForwardCenter => SkillKey::Finishing,
            DefensiveMidfielder | Sweeper | DefenderCenter | DefenderCenterLeft
            | DefenderCenterRight => SkillKey::Tackling,
            _ => SkillKey::Passing,
        }
    }

    fn volunteered_work(&self, today: NaiveDate) -> Option<SkillKey> {
        self.objective_request(today)?;
        match self.mind.career.objective?.action {
            Action::Practise(skill) => Some(skill),
            _ => None,
        }
    }

    pub(crate) fn coaching_conversation(
        &self,
        team: &Team,
        share: f32,
        speaker: u32,
        day: NaiveDate,
        heard: bool,
    ) -> Option<CoachingPlan> {
        let manager = team.staffs.social_head_coach()?;
        if manager.id != speaker
            || team.players.find(self.id).is_none()
            || !self.can_discuss_work(day)
        {
            return None;
        }
        if let Some(old) = self.current_coaching()
            && (old.id.speaker == Some(speaker) || day >= old.review)
        {
            return self.review_work(*old, manager, day, share);
        }
        let mut proposal = CoachingPlan::propose(self, team, manager, day, share, heard);
        if self.decisive_omissions(day) {
            proposal.explain_duty(self, day);
        } else if self.observed_difficulty(day) == Some((SkillKey::GkHandling, 1))
            && manager.staff_attributes.mental.man_management >= 12
        {
            proposal.support_keeper(self, manager, day);
        }
        Some(proposal)
    }

    pub(crate) fn agree_coaching(&mut self, proposal: CoachingPlan) {
        if proposal.id.registration != self.registration || proposal.id.player != self.id {
            return;
        }
        if let Some(saved) = self
            .decision_history
            .coaching_plans
            .iter_mut()
            .find(|p| p.id == proposal.id)
        {
            if saved.feedback.is_some() || !saved.accepted() {
                return;
            }
            *saved = proposal;
            self.apply_feedback(proposal);
            return;
        }
        if proposal.accepted() && proposal.feedback.is_none() {
            if let Some(previous) = self.current_coaching().copied() {
                self.interrupt_work(previous, proposal.id.made_on);
            }
            if let Some(position) = proposal.position {
                self.mind.career.football.role_trial = Some((position, proposal.review));
            }
        }
        let history = &mut self.decision_history.coaching_plans;
        if history.len() >= 8
            && let Some(i) = history.iter().position(|p| {
                p.feedback.is_some() || !p.accepted() || p.id.registration != self.registration
            })
        {
            history.remove(i);
        }
        history.push(proposal);
        if proposal.feedback.is_some() {
            self.apply_feedback(proposal);
        }
    }
}

#[cfg(test)]
mod tests;
