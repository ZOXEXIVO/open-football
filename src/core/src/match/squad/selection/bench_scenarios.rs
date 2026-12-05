use super::role_duty::TacticalDuty;
use super::scoring::ScoringEngine;
use crate::Player;
use crate::club::PlayerPositionType;
use crate::club::staff::PlayerMatchIntent;
use crate::club::staff::perception::RoleReading;

use super::model::{MatchTypeSignal, TacticalObjective};

/// Match-state scenario the bench should be ready for. The bench plan
/// is built from a weighted basket of these — instead of fixed
/// "DefensiveCover / MidfieldControl / …" roles, each scenario rewards
/// players whose profile actually solves that match state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BenchScenario {
    BackupGoalkeeper,
    ProtectLead,
    ChaseGoal,
    TacticalSwitchWide,
    TacticalSwitchCentral,
    FreshLegsPress,
    AerialPlanB,
    PenaltyShootout,
    YouthCameo,
    InjuryCoverDefence,
    InjuryCoverMidfield,
    InjuryCoverAttack,
}

/// Per-fixture weighting over [`BenchScenario`]. The selector reads it
/// to pick the bench: each scenario contributes to a bench candidate's
/// score proportional to its weight and the candidate's coverage.
#[derive(Debug, Clone)]
pub struct BenchScenarioPlan {
    pub weights: Vec<(BenchScenario, f32)>,
}

impl BenchScenarioPlan {
    /// Build the per-fixture weighting from the match type and the
    /// resolved tactical objective. Defaults follow the spec's tables.
    pub fn build(match_type: MatchTypeSignal, objective: TacticalObjective) -> Self {
        let mut weights = match (match_type, objective) {
            (MatchTypeSignal::CupFinal, _) | (MatchTypeSignal::ContinentalKnockout, _) => vec![
                (BenchScenario::BackupGoalkeeper, 0.12),
                (BenchScenario::InjuryCoverDefence, 0.10),
                (BenchScenario::InjuryCoverMidfield, 0.10),
                (BenchScenario::InjuryCoverAttack, 0.08),
                (BenchScenario::ChaseGoal, 0.16),
                (BenchScenario::ProtectLead, 0.16),
                (BenchScenario::PenaltyShootout, 0.12),
                (BenchScenario::TacticalSwitchWide, 0.06),
                (BenchScenario::TacticalSwitchCentral, 0.06),
                (BenchScenario::FreshLegsPress, 0.04),
            ],
            (MatchTypeSignal::CupEarlyRound, _) => vec![
                (BenchScenario::BackupGoalkeeper, 0.12),
                (BenchScenario::YouthCameo, 0.18),
                (BenchScenario::InjuryCoverDefence, 0.08),
                (BenchScenario::InjuryCoverMidfield, 0.08),
                (BenchScenario::InjuryCoverAttack, 0.08),
                (BenchScenario::FreshLegsPress, 0.14),
                (BenchScenario::ChaseGoal, 0.10),
                (BenchScenario::ProtectLead, 0.10),
                (BenchScenario::TacticalSwitchWide, 0.06),
                (BenchScenario::TacticalSwitchCentral, 0.06),
            ],
            (_, TacticalObjective::UnderdogAway | TacticalObjective::ProtectLead) => vec![
                (BenchScenario::BackupGoalkeeper, 0.12),
                (BenchScenario::ProtectLead, 0.20),
                (BenchScenario::FreshLegsPress, 0.14),
                (BenchScenario::AerialPlanB, 0.12),
                (BenchScenario::InjuryCoverDefence, 0.10),
                (BenchScenario::InjuryCoverMidfield, 0.09),
                (BenchScenario::InjuryCoverAttack, 0.08),
                (BenchScenario::ChaseGoal, 0.09),
                (BenchScenario::TacticalSwitchWide, 0.03),
                (BenchScenario::TacticalSwitchCentral, 0.03),
            ],
            (_, TacticalObjective::ChaseGame | TacticalObjective::FavoriteHome) => vec![
                (BenchScenario::BackupGoalkeeper, 0.12),
                (BenchScenario::ChaseGoal, 0.18),
                (BenchScenario::FreshLegsPress, 0.14),
                (BenchScenario::TacticalSwitchWide, 0.12),
                (BenchScenario::TacticalSwitchCentral, 0.10),
                (BenchScenario::ProtectLead, 0.10),
                (BenchScenario::InjuryCoverDefence, 0.08),
                (BenchScenario::InjuryCoverMidfield, 0.08),
                (BenchScenario::InjuryCoverAttack, 0.08),
            ],
            _ => vec![
                (BenchScenario::BackupGoalkeeper, 0.12),
                (BenchScenario::ChaseGoal, 0.14),
                (BenchScenario::ProtectLead, 0.14),
                (BenchScenario::FreshLegsPress, 0.12),
                (BenchScenario::TacticalSwitchWide, 0.08),
                (BenchScenario::TacticalSwitchCentral, 0.08),
                (BenchScenario::InjuryCoverDefence, 0.08),
                (BenchScenario::InjuryCoverMidfield, 0.08),
                (BenchScenario::InjuryCoverAttack, 0.08),
                (BenchScenario::AerialPlanB, 0.04),
                (BenchScenario::PenaltyShootout, 0.04),
            ],
        };

        // Penalty-shootout coverage on knockout ties when no starter is
        // a reliable taker is left to the bench scorer's penalty value
        // term — the weight is already pre-set above for finals.
        weights.retain(|(_, w)| *w > 0.0);
        BenchScenarioPlan { weights }
    }

    /// Fold a [`BenchScenarioScorer::coverage`] map into a single 0..1
    /// scenario-coverage score for a candidate.
    pub fn cover_score(&self, coverage: impl Fn(BenchScenario) -> f32) -> f32 {
        let mut acc = 0.0;
        for (scenario, weight) in &self.weights {
            acc += coverage(*scenario) * *weight;
        }
        acc.clamp(0.0, 1.0)
    }
}

/// Per-(scenario, player) coverage scorer. Returns 0..1 — the bench
/// scorer multiplies it by the plan weight and adds to the candidate's
/// total.
pub struct BenchScenarioScorer;

impl BenchScenarioScorer {
    pub(super) fn coverage(
        player: &Player,
        scenario: BenchScenario,
        engine: &ScoringEngine,
        intent: PlayerMatchIntent,
    ) -> f32 {
        let reading = |duty| engine.reading(player, duty);
        let role = |duty| reading(duty).duty.map_or(0.5, Self::strength);
        match scenario {
            BenchScenario::BackupGoalkeeper => {
                f32::from(player.positions.get_level(PlayerPositionType::Goalkeeper) > 0)
            }
            BenchScenario::ProtectLead => role(TacticalDuty::Defend),
            BenchScenario::ChaseGoal => role(TacticalDuty::Attack),
            BenchScenario::TacticalSwitchWide | BenchScenario::TacticalSwitchCentral => {
                Self::tactical_switch(player, scenario)
            }
            BenchScenario::FreshLegsPress => {
                role(TacticalDuty::Defend) * 0.65
                    + (player.player_attributes.condition_percentage() as f32) * 0.0035
            }
            BenchScenario::AerialPlanB => reading(TacticalDuty::Defend)
                .aerial
                .map_or(0.0, Self::strength),
            BenchScenario::PenaltyShootout => Self::penalty_value(player, engine),
            BenchScenario::YouthCameo => {
                if intent.development {
                    reading(TacticalDuty::Support)
                        .for_shirt()
                        .map_or(0.0, Self::strength)
                } else {
                    0.0
                }
            }
            BenchScenario::InjuryCoverDefence
            | BenchScenario::InjuryCoverMidfield
            | BenchScenario::InjuryCoverAttack => Self::injury_cover(player, scenario),
        }
    }

    fn strength(r: RoleReading) -> f32 {
        (0.5 + (r.level / 200.0 - 0.5) * r.confidence).clamp(0.0, 1.0)
    }

    fn has_any(player: &Player, targets: &[PlayerPositionType]) -> bool {
        targets
            .iter()
            .any(|&pos| player.positions.get_level(pos) > 0)
    }

    fn tactical_switch(player: &Player, scenario: BenchScenario) -> f32 {
        let targets: &[PlayerPositionType] = match scenario {
            BenchScenario::TacticalSwitchWide => &PlayerPositionType::WIDE,
            BenchScenario::TacticalSwitchCentral => &[
                PlayerPositionType::DefensiveMidfielder,
                PlayerPositionType::MidfielderCenter,
                PlayerPositionType::AttackingMidfielderCenter,
            ],
            _ => return 0.0,
        };
        if Self::has_any(player, targets) {
            1.0
        } else {
            0.0
        }
    }

    fn injury_cover(player: &Player, scenario: BenchScenario) -> f32 {
        let targets: &[PlayerPositionType] = match scenario {
            BenchScenario::InjuryCoverDefence => &[
                PlayerPositionType::DefenderCenter,
                PlayerPositionType::DefenderCenterLeft,
                PlayerPositionType::DefenderCenterRight,
                PlayerPositionType::DefenderLeft,
                PlayerPositionType::DefenderRight,
                PlayerPositionType::WingbackLeft,
                PlayerPositionType::WingbackRight,
                PlayerPositionType::Sweeper,
            ],
            BenchScenario::InjuryCoverMidfield => &[
                PlayerPositionType::DefensiveMidfielder,
                PlayerPositionType::MidfielderCenter,
                PlayerPositionType::MidfielderCenterLeft,
                PlayerPositionType::MidfielderCenterRight,
                PlayerPositionType::MidfielderLeft,
                PlayerPositionType::MidfielderRight,
                PlayerPositionType::AttackingMidfielderCenter,
            ],
            BenchScenario::InjuryCoverAttack => &[
                PlayerPositionType::Striker,
                PlayerPositionType::ForwardCenter,
                PlayerPositionType::ForwardLeft,
                PlayerPositionType::ForwardRight,
                PlayerPositionType::AttackingMidfielderLeft,
                PlayerPositionType::AttackingMidfielderRight,
            ],
            _ => return 0.0,
        };
        if Self::has_any(player, targets) {
            1.0
        } else {
            0.0
        }
    }

    pub(super) fn penalty_value(player: &Player, engine: &ScoringEngine) -> f32 {
        engine
            .reading(player, TacticalDuty::Support)
            .penalties
            .map_or(0.0, Self::strength)
    }
}
