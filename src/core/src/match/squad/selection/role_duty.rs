use crate::Player;
use crate::club::PlayerPositionType;
use crate::club::staff::perception::{FootballObserver, RoleAssessment};
use chrono::NaiveDate;

use super::model::OpponentSelectionProfile;
use crate::RoleFamiliarity;
use crate::club::tactics::Tactics;

/// Whether the slot expects a defensive, supporting, or attacking duty.
/// A full-back's duty determines which recorded actions count towards his fit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum TacticalDuty {
    Defend,
    Support,
    Attack,
}

impl TacticalDuty {
    pub fn for_shirt(slot: PlayerPositionType, tactics: Option<&Tactics>) -> Self {
        use crate::club::tactics::TacticalStyle;
        use PlayerPositionType::*;
        match slot {
            DefenderLeft | DefenderRight | WingbackLeft | WingbackRight => {
                match tactics.map(|t| t.tactical_style()) {
                    Some(
                        TacticalStyle::Attacking
                        | TacticalStyle::WidePlay
                        | TacticalStyle::WingPlay,
                    ) => Self::Attack,
                    Some(TacticalStyle::Possession) => Self::Support,
                    _ if matches!(slot, WingbackLeft | WingbackRight) => Self::Support,
                    _ => Self::Defend,
                }
            }
            Goalkeeper | Sweeper | DefenderCenter | DefenderCenterLeft | DefenderCenterRight
            | DefensiveMidfielder => Self::Defend,
            MidfielderCenter | MidfielderCenterLeft | MidfielderCenterRight => Self::Support,
            _ => Self::Attack,
        }
    }

    pub(crate) fn fits_shirt(
        self,
        wanted: PlayerPositionType,
        position: PlayerPositionType,
    ) -> bool {
        wanted == position
            || (wanted.position_group() == position.position_group()
                && Self::for_shirt(position, None) == self
                && RoleFamiliarity::conversion(wanted, position) >= 0.8)
    }

    pub fn as_i18n_key(self) -> &'static str {
        match self {
            Self::Defend => "sc_duty_defend",
            Self::Support => "sc_duty_support",
            Self::Attack => "sc_duty_attack",
        }
    }

    pub fn index(self) -> usize {
        match self {
            Self::Defend => 0,
            Self::Support => 1,
            Self::Attack => 2,
        }
    }
}

/// Football role associated with the selected shirt and duty.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectionRoleProfile {
    SweeperKeeper,
    LineKeeper,
    BallPlayingCentreBack,
    StopperCentreBack,
    DefensiveFullback,
    OverlappingFullback,
    HoldingMidfielder,
    BallWinner,
    DeepPlaymaker,
    BoxToBoxMidfielder,
    AdvancedPlaymaker,
    TouchlineWinger,
    InvertedWinger,
    PressingForward,
    TargetForward,
    Poacher,
}

/// Stateless resolver from `(PlayerPositionType, TacticalDuty)` to a
/// [`SelectionRoleProfile`]. The duty defaults to `Support` when the
/// caller doesn't carry an explicit per-slot duty in the tactic
/// definition yet — the result is a sensible neutral profile.
pub struct RoleProfileResolver;

impl RoleProfileResolver {
    pub fn resolve(slot: PlayerPositionType, duty: TacticalDuty) -> SelectionRoleProfile {
        use PlayerPositionType::*;
        match (slot, duty) {
            (Goalkeeper, TacticalDuty::Defend) => SelectionRoleProfile::LineKeeper,
            (Goalkeeper, _) => SelectionRoleProfile::SweeperKeeper,
            (DefenderCenter | DefenderCenterLeft | DefenderCenterRight, TacticalDuty::Support)
            | (DefenderCenter | DefenderCenterLeft | DefenderCenterRight, TacticalDuty::Attack) => {
                SelectionRoleProfile::BallPlayingCentreBack
            }
            (DefenderCenter | DefenderCenterLeft | DefenderCenterRight, TacticalDuty::Defend) => {
                SelectionRoleProfile::StopperCentreBack
            }
            (DefenderLeft | DefenderRight, TacticalDuty::Defend) => {
                SelectionRoleProfile::DefensiveFullback
            }
            (DefenderLeft | DefenderRight | WingbackLeft | WingbackRight, _) => {
                SelectionRoleProfile::OverlappingFullback
            }
            (DefensiveMidfielder, TacticalDuty::Defend) => SelectionRoleProfile::HoldingMidfielder,
            (DefensiveMidfielder, _) => SelectionRoleProfile::BallWinner,
            (
                MidfielderCenter | MidfielderCenterLeft | MidfielderCenterRight,
                TacticalDuty::Defend,
            ) => SelectionRoleProfile::HoldingMidfielder,
            (
                MidfielderCenter | MidfielderCenterLeft | MidfielderCenterRight,
                TacticalDuty::Support,
            ) => SelectionRoleProfile::BoxToBoxMidfielder,
            (
                MidfielderCenter | MidfielderCenterLeft | MidfielderCenterRight,
                TacticalDuty::Attack,
            ) => SelectionRoleProfile::DeepPlaymaker,
            (AttackingMidfielderCenter, _) => SelectionRoleProfile::AdvancedPlaymaker,
            (
                AttackingMidfielderLeft
                | AttackingMidfielderRight
                | MidfielderLeft
                | MidfielderRight,
                TacticalDuty::Defend,
            ) => SelectionRoleProfile::TouchlineWinger,
            (
                AttackingMidfielderLeft
                | AttackingMidfielderRight
                | MidfielderLeft
                | MidfielderRight,
                _,
            ) => SelectionRoleProfile::InvertedWinger,
            (Striker, TacticalDuty::Defend) => SelectionRoleProfile::PressingForward,
            (Striker, TacticalDuty::Support) => SelectionRoleProfile::TargetForward,
            (Striker | ForwardCenter, TacticalDuty::Attack) => SelectionRoleProfile::Poacher,
            (ForwardCenter, _) => SelectionRoleProfile::TargetForward,
            (ForwardLeft | ForwardRight, _) => SelectionRoleProfile::InvertedWinger,
            _ => SelectionRoleProfile::BoxToBoxMidfielder,
        }
    }
}

/// Blends positional familiarity with the observed duty grade and its confidence.
pub struct RoleDutyFitScorer;

impl RoleDutyFitScorer {
    pub fn from_read(player: &Player, slot: PlayerPositionType, assessment: RoleAssessment) -> f32 {
        let familiarity = RoleFamiliarity::level_for_slot(&player.positions, slot) / 20.0;
        let evidence = assessment.duty.map_or(0.5, |r| {
            0.5 + (r.level / 200.0 - 0.5) * (0.25 + 0.75 * r.confidence)
        });
        (familiarity * 0.35 + evidence * 0.65).clamp(0.0, 1.0)
    }

    pub fn score(player: &Player, slot: PlayerPositionType, duty: TacticalDuty) -> f32 {
        let latest = player
            .public_appearances(NaiveDate::MAX)
            .filter_map(|row| row.context.date)
            .max();
        let assessment = latest.map_or_else(RoleAssessment::default, |date| {
            RoleAssessment::read(player, slot, duty, FootballObserver::Public, date)
        });
        Self::from_read(player, slot, assessment)
    }
}

pub struct OpponentMatchupScorer;

impl OpponentMatchupScorer {
    pub fn from_reads(
        attack: RoleAssessment,
        defend: RoleAssessment,
        support: RoleAssessment,
        slot: PlayerPositionType,
        opponent: &OpponentSelectionProfile,
    ) -> f32 {
        let quality = |read: RoleAssessment| {
            read.duty
                .map_or(0.0, |r| (r.level - 95.0) / 50.0 * r.confidence)
        };
        let width = match slot {
            PlayerPositionType::DefenderLeft | PlayerPositionType::WingbackLeft => {
                opponent.wide_threat_left - 0.4
            }
            PlayerPositionType::DefenderRight | PlayerPositionType::WingbackRight => {
                opponent.wide_threat_right - 0.4
            }
            _ => 0.0,
        };
        let defensive = if slot.is_defender() || slot.is_goalkeeper() {
            opponent.pace_threat - 0.4 + width
        } else {
            0.0
        };
        let aerial = if slot.is_defender() || slot.is_goalkeeper() {
            defend
                .aerial
                .map_or(0.0, |r| (r.level - 100.0) / 50.0 * r.confidence)
                * (opponent.aerial_threat - 0.4)
        } else {
            0.0
        };
        (aerial
            + quality(defend) * defensive
            + quality(support) * (opponent.pressing_intensity - 0.4)
            + quality(attack) * (opponent.low_block_likelihood - 0.3))
            .clamp(-1.5, 1.5)
    }

    #[cfg(test)]
    pub fn score(
        player: &Player,
        slot: PlayerPositionType,
        opponent: &OpponentSelectionProfile,
    ) -> f32 {
        let latest = player
            .public_appearances(NaiveDate::MAX)
            .filter_map(|row| row.context.date)
            .max();
        let read = |duty| {
            latest.map_or_else(RoleAssessment::default, |date| {
                RoleAssessment::read(player, slot, duty, FootballObserver::Public, date)
            })
        };
        Self::from_reads(
            read(TacticalDuty::Attack),
            read(TacticalDuty::Defend),
            read(TacticalDuty::Support),
            slot,
            opponent,
        )
    }
}
