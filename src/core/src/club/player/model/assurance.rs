use super::pledge::RecruitmentPledge;
use super::{ManagerPromise, Player, PlayerUsage};
use crate::club::player::InteractionTopic;
use crate::club::staff::coach::dossier::{SeparationCause, SpellOpening};
use crate::club::staff::coach::memory::CoachMemory;
use crate::{PromiseKind, Staff};
use chrono::NaiveDate;
use std::sync::{Arc, OnceLock};

/// The occasion on which the player actually heard the terms.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AssuranceSource {
    #[default]
    Unspecified,
    SquadRole,
    Agreement(super::duties::Duty),
    PrivateTalk,
    SignedPledge {
        opening: u32,
        proposed_on: NaiveDate,
    },
}

#[derive(Clone, Copy, Debug, Default)]
pub struct AssuranceOffer {
    pub source: AssuranceSource,
    pub club: Option<u32>,
    pub speaker: Option<u32>,
    pub target: Option<u16>,
    pub public: bool,
}

#[derive(Clone, Copy)]
pub struct ReviewEvidence {
    pub player: u32,
    pub date: NaiveDate,
    pub club: Option<u32>,
    pub usage: PlayerUsage,
    pub minimum_loan_appearances: Option<u16>,
    pub opportunity_judgeable: bool,
    pub in_preferred_position: bool,
    pub high_squad_status: bool,
}

#[derive(Clone, Copy, Debug)]
pub enum AssuranceReview {
    CoveredByPledge,
    NoEligibleFixture,
    AwaitingOpportunities,
    Unobservable,
    Kept,
    Missed,
}

impl ReviewEvidence {
    pub(crate) fn report(self, promise: &ManagerPromise, decision: AssuranceReview) {
        if self.date >= promise.deadline
            && let Some(reader) = AssuranceObservation::reader()
        {
            reader.reviewed(self, promise, decision);
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ConsequenceContext {
    pub date: NaiveDate,
    pub club: Option<u32>,
    pub speaker: Option<u32>,
}

pub struct MoraleConsequence {
    pub topic: PromiseKind,
    pub term: Option<super::settlement::AssuranceId>,
    pub kept_weight: f32,
    pub broken_weight: f32,
    pub relationship_before: f32,
    pub relationship_after: f32,
}

pub struct StandingConsequence {
    pub kept: bool,
    pub event_age_days: u16,
    pub before: Option<(f32, f32)>,
    pub after: Option<(f32, f32)>,
    pub term: Option<super::settlement::AssuranceId>,
}

#[derive(Clone, Copy, Debug)]
pub enum SignedEvent {
    Signed,
    RevisionOffered,
    RevisedTerms,
    SuccessorAnswer,
    CoachingReviewed,
    SportingTermReviewed,
    PendingAtCheckpoint,
}

#[derive(Clone, Copy, Debug)]
pub enum WorkingSpell {
    Opened(SpellOpening),
    Parted(SeparationCause),
    Evicted,
}

#[derive(Clone, Copy, Debug)]
pub struct LoanReview {
    pub expected_appearances: u16,
    pub actual_appearances: u16,
    pub minutes_share: f32,
    pub severity: f32,
    pub role_trust: Option<f32>,
}

pub struct TalkReading {
    pub topic: InteractionTopic,
    pub chance: f32,
    pub accepted: bool,
    pub personal_trust: f32,
    pub credibility: Option<u8>,
}

pub trait AssuranceObserver: Send + Sync {
    fn spell_ended(&self, player: &Player);
    fn issued(
        &self,
        player: &Player,
        offer: AssuranceOffer,
        promise: &ManagerPromise,
        previous: Option<&ManagerPromise>,
    );
    fn reviewed(
        &self,
        evidence: ReviewEvidence,
        promise: &ManagerPromise,
        decision: AssuranceReview,
    );
    fn morale(&self, player: u32, context: ConsequenceContext, change: MoraleConsequence);
    fn standing(&self, player: u32, context: ConsequenceContext, change: StandingConsequence);
    fn signed(&self, date: NaiveDate, pledge: &RecruitmentPledge, event: SignedEvent);
    fn loan(
        &self,
        player: &Player,
        date: NaiveDate,
        review: Option<LoanReview>,
        stage: &'static str,
    );
    fn talk_draw(&self, player: &Player, manager: &Staff, date: NaiveDate, talk: TalkReading);
    fn plan(&self, player: &Player, manager: &Staff, context: ConsequenceContext);
    fn spell(&self, player: u32, manager: &Staff, context: ConsequenceContext, event: WorkingSpell);
    fn inactive(
        &self,
        owner: u32,
        date: NaiveDate,
        record: &CoachMemory,
        previous_trust: f32,
        previous_score: f32,
    );
    fn talk(
        &self,
        player: &Player,
        context: ConsequenceContext,
        topic: InteractionTopic,
        success: bool,
    );
}

static OBSERVER: OnceLock<Arc<dyn AssuranceObserver>> = OnceLock::new();

pub struct AssuranceObservation;

impl AssuranceObservation {
    pub fn install(reader: Arc<dyn AssuranceObserver>) -> bool {
        OBSERVER.set(reader).is_ok()
    }

    pub(crate) fn reader() -> Option<&'static dyn AssuranceObserver> {
        OBSERVER.get().map(Arc::as_ref)
    }
}
