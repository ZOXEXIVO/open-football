use super::assurance::{
    AssuranceObservation, AssuranceSource, ConsequenceContext, StandingConsequence,
};
use super::{ManagerPromise, ManagerPromiseKind, Player, pledge::RecruitmentPledge};
use crate::club::player::mind::observation::CareerComparison;
use crate::club::staff::coach::standing::{CoachStanding, StandingEvidence};
use crate::transfers::deal::pitch::PitchClaim;
use crate::{PlayerPositionType, PromiseKind, SimulatorData, Staff};
use chrono::NaiveDate;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssuranceSubject {
    Manager(ManagerPromiseKind),
    Coaching,
}

impl AssuranceSubject {
    pub fn label(self) -> &'static str {
        use ManagerPromiseKind::*;
        match self {
            Self::Coaching => "Coaching",
            Self::Manager(PlayingTime) => "PlayingTime",
            Self::Manager(StartingRole) => "StartingRole",
            Self::Manager(PreferredPosition) => "PreferredPosition",
            Self::Manager(TacticalRole) => "TacticalRole",
            Self::Manager(LoanDevelopment) => "LoanDevelopment",
            Self::Manager(TransferPermission) => "TransferPermission",
            Self::Manager(ContractReview) => "ContractReview",
            Self::Manager(Captaincy) => "Captaincy",
            Self::Manager(SportingProject) => "SportingProject",
        }
    }

    fn football(self) -> bool {
        matches!(
            self,
            Self::Manager(
                ManagerPromiseKind::StartingRole
                    | ManagerPromiseKind::PlayingTime
                    | ManagerPromiseKind::LoanDevelopment
            )
        )
    }

    pub(crate) fn morale_topic(self) -> PromiseKind {
        use ManagerPromiseKind::*;
        match self {
            Self::Manager(StartingRole | PlayingTime | LoanDevelopment) => PromiseKind::PlayingTime,
            Self::Manager(TacticalRole | PreferredPosition) => PromiseKind::TacticalRole,
            Self::Manager(Captaincy) => PromiseKind::SquadStatus,
            Self::Manager(ContractReview) => PromiseKind::ContractRenewal,
            Self::Manager(TransferPermission | SportingProject) | Self::Coaching => {
                PromiseKind::Other
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct AssuranceOrigin {
    pub registration: u32,
    pub club: Option<u32>,
    pub spell_began: Option<NaiveDate>,
    pub source: AssuranceSource,
    pub position: Option<PlayerPositionType>,
    pub known_assignments: u16,
    pub in_position: u16,
    pub evidence: super::duties::Delivery,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AssuranceId {
    pub registration: u32,
    pub player: u32,
    pub speaker: Option<u32>,
    pub club: Option<u32>,
    pub spell_began: Option<NaiveDate>,
    pub subject: AssuranceSubject,
    pub made_on: NaiveDate,
    pub source: AssuranceSource,
}

impl AssuranceId {
    pub fn ordinary(player: u32, p: &ManagerPromise) -> Self {
        Self {
            player,
            speaker: p.made_by_staff_id,
            club: p.origin.club,
            registration: p.origin.registration,
            spell_began: p.origin.spell_began,
            subject: AssuranceSubject::Manager(p.kind),
            made_on: p.made_on,
            source: p.origin.source,
        }
    }

    pub fn signed(p: &RecruitmentPledge, coaching: bool) -> Self {
        let subject = if coaching {
            AssuranceSubject::Coaching
        } else {
            AssuranceSubject::Manager(match p.pitch.claim {
                PitchClaim::Start { .. } => ManagerPromiseKind::StartingRole,
                PitchClaim::PlayPosition(_) | PitchClaim::Compete(_) => {
                    ManagerPromiseKind::PreferredPosition
                }
                PitchClaim::WinTitle { .. } | PitchClaim::Challenge { .. } => {
                    ManagerPromiseKind::SportingProject
                }
            })
        };
        Self {
            player: p.pitch.player_id,
            speaker: Some(p.pitch.manager_id),
            club: Some(p.pitch.club_id),
            registration: p.registration,
            spell_began: Some(p.signed_on),
            subject,
            made_on: p.signed_on,
            source: AssuranceSource::SignedPledge {
                opening: p.pitch.opening_id,
                proposed_on: p.pitch.proposed_on,
            },
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct AssuranceOutcome {
    pub id: AssuranceId,
    pub reviewed: NaiveDate,
    pub deadline: NaiveDate,
    pub target: u16,
    pub delivered_required: Option<(u16, u16)>,
    pub kept: bool,
    pub(super) awaiting_coach: bool,
}

impl AssuranceOutcome {
    pub(super) fn new(
        id: AssuranceId,
        reviewed: NaiveDate,
        deadline: NaiveDate,
        target: u16,
        delivered_required: Option<(u16, u16)>,
        kept: bool,
    ) -> Self {
        Self {
            id,
            reviewed,
            deadline,
            target,
            delivered_required,
            kept,
            awaiting_coach: id.speaker.is_some() && id.subject.football(),
        }
    }

    pub(crate) fn apply_to(self, staff: &mut Staff, date: NaiveDate) {
        if self.id.speaker != Some(staff.id) {
            return;
        }
        let known = staff
            .coach_memory
            .standing_of(self.id.player)
            .map(|s| (s.score, s.debt));
        let standing = staff.coach_memory.standing_for_promise(self.id.player);
        self.apply_standing(standing, known, date);
    }

    fn apply_standing(
        self,
        standing: &mut CoachStanding,
        known: Option<(f32, f32)>,
        date: NaiveDate,
    ) {
        if self.kept {
            StandingEvidence::promise_kept(standing);
        } else {
            StandingEvidence::promise_broken(standing);
        }
        self.observe(date, known, Some((standing.score, standing.debt)));
    }

    fn observe(self, date: NaiveDate, before: Option<(f32, f32)>, after: Option<(f32, f32)>) {
        if let Some(obs) = AssuranceObservation::reader() {
            obs.standing(
                self.id.player,
                ConsequenceContext {
                    date,
                    club: self.id.club,
                    speaker: self.id.speaker,
                },
                StandingConsequence {
                    kept: self.kept,
                    term: Some(self.id),
                    event_age_days: (date - self.reviewed)
                        .num_days()
                        .clamp(0, i64::from(u16::MAX)) as u16,
                    before,
                    after,
                },
            );
        }
    }

    pub(crate) fn deliver(self, data: &mut SimulatorData) {
        let Some(speaker) = self.id.speaker else {
            return;
        };
        let date = data.date.date();
        let team_id = data.staff_with_team(speaker).map(|(_, team)| team.id);
        let staff = if let Some(id) = team_id {
            data.team_mut(id).and_then(|t| t.staffs.find_mut(speaker))
        } else {
            data.free_agent_staff.iter_mut().find(|s| s.id == speaker)
        };
        if let Some(staff) = staff {
            self.apply_to(staff, date);
        } else if let Some(standings) = data.retired_coach_standings.get_mut(&speaker) {
            let known = standings.get(&self.id.player).map(|s| (s.score, s.debt));
            self.apply_standing(standings.entry(self.id.player).or_default(), known, date);
        } else {
            self.observe(date, None, None);
        }
    }
}

impl Player {
    pub(crate) fn claim_assurances(&mut self, speaker: Option<u32>) -> Vec<AssuranceOutcome> {
        self.decision_history
            .assurance_outcomes
            .iter_mut()
            .filter(|r| r.awaiting_coach && speaker.is_none_or(|id| r.id.speaker == Some(id)))
            .map(|record| {
                record.awaiting_coach = false;
                *record
            })
            .collect()
    }

    pub(super) fn remember_settlement(&mut self, outcome: AssuranceOutcome, weight: f32) -> bool {
        let history = &mut self.decision_history.assurance_outcomes;
        if history.iter().any(|r| r.id == outcome.id) {
            return false;
        }
        history.retain(|r| r.awaiting_coach || (outcome.reviewed - r.reviewed).num_days() <= 180);
        history.push(outcome);
        CareerComparison::settled(outcome);
        let id = outcome.id;
        let date = outcome.reviewed;
        if let Some(speaker) = id.speaker {
            let actors = [(speaker, weight)];
            if outcome.kept {
                self.remember_promise_episodes(date, id.club, &actors, &[]);
            } else {
                self.remember_promise_episodes(date, id.club, &[], &actors);
            }
        }
        true
    }

    pub(super) fn record_settlement(&mut self, outcome: AssuranceOutcome, weight: f32) {
        if !self.remember_settlement(outcome, weight) {
            return;
        }
        let (kept, missed) = if outcome.kept {
            (weight, 0.0)
        } else {
            (0.0, weight)
        };
        self.apply_promise_morale(kept, missed, outcome.id, outcome.reviewed);
    }
}
