use super::opportunity::Opportunity;
use crate::club::player::model::usage::PlayerUsage;
use crate::club::player::squad::intention::IntentionEvidence;
use crate::club::player::squad::intention::OwnershipContext;
use crate::club::player::squad::plan::{
    OwnershipIntention, OwnershipObjective, PlanMilestone, PlanReason,
};
use crate::club::staff::perception::{
    CoachProfile, FootballObserver, RoleAssessment, SeniorRole, SeniorStandard,
};
use crate::r#match::squad::selection::TacticalDuty;
use crate::transfers::squad::ledger::LedgerContext;
use crate::transfers::squad::ledger::LedgerPressure;
use crate::{Club, PathwayStage, Player, PlayerPlan, PlayerPlanRole, PlayerStatusType, Team};
use chrono::NaiveDate;
use rustc_hash::FxHashMap;
use std::cell::OnceCell;

#[derive(Clone, Copy)]
pub(super) struct FootballReview {
    pub context: OwnershipContext,
    pub eligible: u16,
    developing: bool,
    assessed_projection: bool,
    had_opportunities: bool,
    minutes: u32,
    shortfall: f32,
    training_owed: bool,
    ready: bool,
    senior_games: f32,
    trend: f32,
}

impl OwnershipContext {
    fn read(
        club: &Club,
        main: &Team,
        player: &Player,
        expiry: NaiveDate,
        pressure: &LedgerPressure,
    ) -> Self {
        let coach = main.staffs.head_coach();
        let entry = coach.squad_plan.entry(player.id);
        let shirt = entry
            .and_then(|e| e.shirt)
            .unwrap_or_else(|| player.position());
        Self {
            manager: coach.id,
            formation: main.tactics.as_ref().map(|t| t.tactic_type),
            shirt,
            place: entry.map(|e| e.place),
            counterpart_available: player
                .plan
                .as_ref()
                .and_then(|p| p.intention.counterpart)
                .map(|id| {
                    main.players
                        .find(id)
                        .is_some_and(|p| !p.player_attributes.is_injured && !p.move_is_agreed())
                }),
            expiry,
            cash_pressure: pressure.cash_need >= 0.5 || pressure.wage_pressure >= 0.75,
            requested: player.statuses.has(PlayerStatusType::Req),
            injured: player.player_attributes.is_injured,
            philosophy: club.philosophy,
        }
    }
}

impl Club {
    pub(crate) fn refresh_ownership(&mut self, date: NaiveDate) {
        let Some(main) = self.teams.main() else {
            return;
        };
        let pressure = LedgerPressure::of(&LedgerContext::of(self));
        let changed = self
            .teams
            .iter()
            .flat_map(|team| team.players.iter())
            .any(|player| {
                if player.is_on_loan() || player.positions.primary().is_none() {
                    return false;
                }
                let Some(contract) = &player.contract else {
                    return false;
                };
                let Some(plan) = &player.plan else {
                    return true;
                };
                plan.last_context
                    != Some(OwnershipContext::read(
                        self,
                        main,
                        player,
                        contract.expiration,
                        &pressure,
                    ))
            });
        if changed {
            self.review_pathways(date);
        }
    }
}

impl FootballReview {
    pub fn squad(
        club: &Club,
        main: &Team,
        date: NaiveDate,
        pressure: &LedgerPressure,
    ) -> FxHashMap<u32, Self> {
        let standard = OnceCell::new();
        let coach = main.staffs.head_coach();
        let profile = CoachProfile::from_staff(coach);
        let observer = FootballObserver::Staff {
            profile: &profile,
            club: Some(club.id),
            team: Some(main.id),
        };
        let mut reviews = FxHashMap::default();
        for (team, player) in club
            .teams
            .iter()
            .flat_map(|t| t.players.iter().map(move |p| (t, p)))
            .filter(|(_, p)| !p.is_on_loan() && p.positions.primary().is_some())
        {
            let Some(contract) = &player.contract else {
                continue;
            };
            let entry = coach.squad_plan.entry(player.id);
            let context = OwnershipContext::read(club, main, player, contract.expiration, pressure);
            if player
                .plan
                .as_ref()
                .is_some_and(|p| !p.review_due(date) && p.last_context == Some(context))
            {
                continue;
            }
            let shirt = context.shirt;
            let duty = TacticalDuty::for_shirt(shirt, main.tactics.as_ref());
            let assessment = RoleAssessment::read(player, shirt, duty, observer, date);
            let senior = SeniorRole::from_assessment(player, shirt, main, date, assessment);
            let usage = PlayerUsage::at_club(player);
            let development = Opportunity::read(team, player, date);
            let training_owed = player.decision_history.recruitment_pledges.iter().any(|p| {
                p.pitch.club_id == club.id
                    && p.signed_on <= date
                    && p.pitch.coaching.is_some_and(|b| {
                        p.coaching_days < b.days
                            && p.eligible_coaching_days >= b.days
                            && date <= b.review_on + chrono::Duration::days(60)
                    })
            });
            reviews.insert(
                player.id,
                Self {
                    context,
                    eligible: usage.eligible.max(development.eligible),
                    developing: SeniorRole::developmental(player, date),
                    assessed_projection: assessment
                        .projection()
                        .is_some_and(|r| r.confidence >= 0.20),
                    had_opportunities: usage.minutes >= 360
                        || senior.involvement >= 4.0
                        || player.appearances_for_side(team.id, shirt, date) >= 4,
                    minutes: usage.minutes,
                    shortfall: entry
                        .map_or_else(|| development.shortfall(), |e| e.shortfall(player)),
                    training_owed,
                    ready: senior.level(main, shirt).is_some_and(|l| {
                        l.saturating_add(5)
                            >= standard
                                .get_or_init(|| SeniorStandard::of(main, date))
                                .at(shirt)
                    }),
                    senior_games: senior.involvement,
                    trend: assessment.trend.map_or(0.0, |r| r.level * r.confidence),
                },
            );
        }
        reviews
    }

    /// An ungraded season can show involvement. To end development the club
    /// also needs a dated assessment, opportunities and cover for his shirt.
    pub fn blocks_exit(&self, proposed: PathwayStage, ahead: u8, role: PlayerPlanRole) -> bool {
        if proposed != PathwayStage::MoveOn {
            return false;
        }
        if !(self.developing || role == PlayerPlanRole::Development) {
            return false;
        }
        let unproven = !self.assessed_projection || !self.had_opportunities;
        let still_improving = self.ready || self.training_owed || self.trend > 0.0;
        let no_cover = ahead == 0 && self.context.place.is_none_or(|place| place == 0);
        unproven || still_improving || no_cover
    }

    pub fn stage(&self, plan: &PlayerPlan, proposed: PathwayStage, youth: bool) -> PathwayStage {
        if self.context.injured || plan.stage == PathwayStage::LoanOut {
            return plan.stage;
        }
        let developing = matches!(
            plan.intention.objective,
            OwnershipObjective::DevelopForSale
                | OwnershipObjective::DevelopForService
                | OwnershipObjective::Succeed
                | OwnershipObjective::Assess
        );
        if developing && self.eligible >= 4 {
            if self.ready
                && self.senior_games >= 4.0
                && self.minutes >= 360
                && self.context.place == Some(0)
                && self.trend >= 0.0
                && !youth
            {
                return PathwayStage::Starter;
            }
            if self.shortfall >= 0.60 && self.context.place.is_some_and(|p| p > 0) {
                return PathwayStage::LoanOut;
            }
            if proposed == PathwayStage::MoveOn && (self.training_owed || self.minutes < 360) {
                return PathwayStage::Reassess;
            }
        }
        if developing && proposed == PathwayStage::MoveOn && !self.had_opportunities {
            return PathwayStage::Reassess;
        }
        if developing
            && self.eligible >= 6
            && self.minutes >= 450
            && self.senior_games >= 4.0
            && self.trend <= -3.0
            && !self.ready
            && !self.training_owed
            && !youth
        {
            return PathwayStage::MoveOn;
        }
        proposed
    }

    pub fn review(&self, plan: &mut PlayerPlan, stage: PathwayStage, date: NaiveDate) {
        use OwnershipObjective::*;
        let current = plan.intention;
        let mut next = OwnershipIntention {
            shirt: Some(self.context.shirt),
            ..current
        };
        if !self.context.injured {
            let decision = match stage {
                PathwayStage::Core | PathwayStage::Starter
                    if self.ready
                        && self.senior_games >= 4.0
                        && self.minutes >= 360
                        && self.context.place == Some(0)
                        && matches!(
                            current.objective,
                            DevelopForSale | DevelopForService | Succeed | Assess
                        ) =>
                {
                    Some((
                        Retain,
                        PlanMilestone::CompetitiveMinutes,
                        PlanReason::EarnedRole,
                    ))
                }
                PathwayStage::MoveOn
                    if (self.minutes >= 360 && self.senior_games >= 4.0 && self.trend < 0.0)
                        || (self.had_opportunities
                            && self.assessed_projection
                            && self.trend <= 0.0) =>
                {
                    Some((
                        Sell,
                        PlanMilestone::SaleWindow,
                        PlanReason::PoorPerformances,
                    ))
                }
                PathwayStage::SellAtPeak if current.objective != Sell => {
                    Some((Sell, PlanMilestone::ReadySuccessor, PlanReason::Campaign))
                }
                PathwayStage::LoanOut if self.shortfall >= 0.60 => Some((
                    current.objective,
                    PlanMilestone::SeniorStandard,
                    PlanReason::MissedOpportunity,
                )),
                _ => None,
            };
            if let Some((objective, milestone, reason)) = decision {
                next.objective = objective;
                next.milestone = milestone;
                next.reason = reason;
                if objective != current.objective {
                    next.horizon = if reason == PlanReason::PoorPerformances {
                        date
                    } else {
                        OwnershipIntention::campaign_end(date).min(self.context.expiry)
                    };
                }
            } else if next.shirt != current.shirt {
                next.reason = PlanReason::Handover;
            }
        }
        plan.revise_with_evidence(
            next,
            date,
            Some(IntentionEvidence::Home {
                eligible: self.eligible,
                minutes: self.minutes,
                shortfall_percent: (self.shortfall.clamp(0.0, 1.0) * 100.0).round() as u8,
                coaching_owed: self.training_owed,
                at_standard: self.ready,
            }),
        );
        plan.last_context = Some(self.context);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        ClubPhilosophy, MatchTacticType, PlayerFieldPositionGroup, PlayerPlanRole,
        PlayerPositionType,
    };

    #[test]
    fn opportunity_review_distinguishes_omission_injury_improvement_and_struggle() {
        let date = NaiveDate::from_ymd_opt(2028, 1, 1).unwrap();
        let mut plan = PlayerPlan::from_existing(
            PlayerPlanRole::Development,
            PathwayStage::Prospect,
            PlayerFieldPositionGroup::Forward,
            19,
            date,
        );
        let mut football = FootballReview {
            context: OwnershipContext {
                manager: 2,
                formation: Some(MatchTacticType::T442),
                shirt: PlayerPositionType::Striker,
                place: Some(1),
                counterpart_available: None,
                expiry: date + chrono::Duration::days(730),
                cash_pressure: false,
                requested: false,
                injured: false,
                philosophy: ClubPhilosophy::Balanced,
            },
            eligible: 8,
            developing: true,
            assessed_projection: true,
            had_opportunities: true,
            minutes: 0,
            shortfall: 1.0,
            training_owed: false,
            ready: true,
            senior_games: 0.0,
            trend: 0.0,
        };
        let stage = |f: &FootballReview, p: &PlayerPlan| f.stage(p, PathwayStage::Rotation, false);
        assert_eq!(stage(&football, &plan), PathwayStage::LoanOut);
        football.context.injured = true;
        assert_eq!(stage(&football, &plan), PathwayStage::Prospect);
        football.context.injured = false;
        football.context.place = Some(0);
        football.minutes = 625;
        football.senior_games = 7.0;
        football.shortfall = 0.0;
        football.trend = 5.0;
        assert_eq!(stage(&football, &plan), PathwayStage::Starter);
        football.ready = false;
        football.trend = -6.0;
        assert_eq!(stage(&football, &plan), PathwayStage::MoveOn);
        football.training_owed = true;
        assert_eq!(stage(&football, &plan), PathwayStage::Rotation);
        football.training_owed = false;
        football.review(&mut plan, PathwayStage::MoveOn, date);
        assert_eq!(plan.intention.reason, PlanReason::PoorPerformances);
    }
}
