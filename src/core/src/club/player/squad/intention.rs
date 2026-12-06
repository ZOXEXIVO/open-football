use crate::club::board::mandate::{MandatePurpose, ProspectObjective, SigningMandate};
use crate::club::player::happiness::LoanSpellVerdict;
use crate::league::Season;
use crate::{ClubPhilosophy, MatchTacticType, PathwayStage, PlayerPositionType};
use chrono::{Duration, NaiveDate};

/// Facts that can change the decision before the next scheduled look.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct OwnershipContext {
    pub(crate) manager: u32,
    pub(crate) formation: Option<MatchTacticType>,
    pub(crate) shirt: PlayerPositionType,
    pub(crate) place: Option<u8>,
    pub(crate) counterpart_available: Option<bool>,
    pub(crate) expiry: NaiveDate,
    pub(crate) cash_pressure: bool,
    pub(crate) requested: bool,
    pub(crate) injured: bool,
    pub(crate) philosophy: ClubPhilosophy,
}

/// The decision an owner expects to take at the horizon, independently of today's placement.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OwnershipObjective {
    Retain,
    Succeed,
    DevelopForService,
    DevelopForSale,
    Bridge,
    Sell,
    RunDown,
    Assess,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PlanMilestone {
    CompetitiveMinutes,
    SeniorStandard,
    ReadySuccessor,
    SaleWindow,
    ContractExpiry,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PlanReason {
    Acquisition,
    Graduation,
    ExistingRole,
    EarnedRole,
    MissedOpportunity,
    PoorPerformances,
    Handover,
    ContractControl,
    Campaign,
    NoRole,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct OwnershipIntention {
    pub objective: OwnershipObjective,
    pub shirt: Option<PlayerPositionType>,
    pub counterpart: Option<u32>,
    pub horizon: NaiveDate,
    pub milestone: PlanMilestone,
    pub reason: PlanReason,
}

impl OwnershipIntention {
    pub fn campaign_end(date: NaiveDate) -> NaiveDate {
        let season = Season::from_date(date);
        let end = season.end_date();
        if end >= date {
            end
        } else {
            Season::new(season.start_year + 1).end_date()
        }
    }

    pub(super) fn opening(mandate: SigningMandate, stage: PathwayStage, date: NaiveDate) -> Self {
        use OwnershipObjective::*;
        if let Some(job) = mandate.bridge {
            return Self {
                objective: Bridge,
                shirt: Some(job.shirt),
                counterpart: Some(job.player),
                horizon: job.available,
                milestone: PlanMilestone::ReadySuccessor,
                reason: PlanReason::Acquisition,
            };
        }
        let (objective, milestone) = match mandate.purpose {
            MandatePurpose::Heir { .. } => (Succeed, PlanMilestone::SeniorStandard),
            MandatePurpose::Prospect | MandatePurpose::Asset => {
                let resale = mandate.development_objective() == Some(ProspectObjective::Resale)
                    || mandate.purpose == MandatePurpose::Asset;
                (
                    if resale {
                        DevelopForSale
                    } else {
                        DevelopForService
                    },
                    PlanMilestone::SeniorStandard,
                )
            }
            _ if stage.is_terminal() => (Sell, PlanMilestone::SaleWindow),
            MandatePurpose::Cover => (Bridge, PlanMilestone::ReadySuccessor),
            _ => (Retain, PlanMilestone::CompetitiveMinutes),
        };
        Self {
            objective,
            milestone,
            shirt: None,
            counterpart: mandate
                .incumbent_id()
                .or_else(|| mandate.prospect_appraisal.and_then(|a| a.incumbent)),
            horizon: mandate
                .handover()
                .or_else(|| mandate.prospect_appraisal.map(|a| a.review_on))
                .unwrap_or_else(|| Self::campaign_end(date)),
            reason: PlanReason::Acquisition,
        }
    }

    pub(crate) fn wants_extension(self, expiry: NaiveDate) -> bool {
        use OwnershipObjective::*;
        match self.objective {
            Sell | RunDown => false,
            Bridge => self.horizon > expiry,
            _ => true,
        }
    }

    pub(crate) fn renewal_priority(self, expiry: NaiveDate) -> u8 {
        use OwnershipObjective::*;
        match self.objective {
            Retain | Succeed if self.horizon >= expiry => 3,
            Retain | Succeed | DevelopForSale | DevelopForService => 2,
            Bridge if self.horizon > expiry => 1,
            _ => 0,
        }
    }

    pub fn holds_through(&self, date: NaiveDate) -> bool {
        matches!(
            self.objective,
            OwnershipObjective::DevelopForSale
                | OwnershipObjective::Bridge
                | OwnershipObjective::RunDown
                | OwnershipObjective::Sell
        ) && date < self.horizon
    }

    pub fn next_review(&self, date: NaiveDate, days: i64) -> NaiveDate {
        let next = date + Duration::days(days);
        if self.horizon > date {
            next.min(self.horizon)
        } else {
            next
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IntentionEvidence {
    Home {
        eligible: u16,
        minutes: u32,
        shortfall_percent: u8,
        coaching_owed: bool,
        at_standard: bool,
    },
    Loan {
        eligible: u16,
        minutes: u32,
        verdict: LoanSpellVerdict,
    },
    Contract {
        expiry: NaiveDate,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IntentionRevision {
    pub date: NaiveDate,
    pub evidence: Option<IntentionEvidence>,
    pub previous: OwnershipIntention,
    pub current: OwnershipIntention,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::club::board::mandate::MandateAuthor;
    use crate::{PlayerFieldPositionGroup, PlayerPlan};

    #[test]
    fn starter_can_be_sold_after_the_campaign_without_rewriting_the_signing() {
        let date = NaiveDate::from_ymd_opt(2031, 1, 1).unwrap();
        let signing = SigningMandate::new(
            MandatePurpose::Starter,
            PlayerFieldPositionGroup::Forward,
            24,
            date,
            MandateAuthor::Manager,
        )
        .with_money(3_000_000.0, 100_000.0);
        let mut plan = PlayerPlan::from_mandate(signing, date);
        let original = plan.intention;
        let sale = OwnershipIntention {
            objective: OwnershipObjective::Sell,
            reason: PlanReason::Handover,
            milestone: PlanMilestone::ReadySuccessor,
            counterpart: Some(12),
            ..original
        };
        assert!(plan.revise_intention(sale, date));
        assert!(plan.intention.holds_through(date));
        assert!(!plan.revise_intention(sale, date));
        assert_eq!(plan.stage, PathwayStage::Starter);
        assert_eq!(plan.revisions[0].previous, original);
        for n in 1..16 {
            plan.revise_intention(
                OwnershipIntention {
                    counterpart: Some(n),
                    ..sale
                },
                date,
            );
        }
        assert_eq!(plan.revisions.len(), 8);
        assert_eq!(plan.mandate, signing);
    }
}
