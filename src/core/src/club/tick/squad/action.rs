//! Typed squad decisions.
//!
//! A squad system that reaches into state another system owns emits one of
//! these actions. The action carries facts only; [`crate::club::tick::squad::apply::SquadApply`]
//! performs the mutation in a declared order.

use chrono::NaiveDate;

use crate::shared::CurrencyValue;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum SquadActionKind {
    RegisterContract,
    Move,
    List,
    StageLoan,
    Release,
    AssignSide,
}

#[derive(Debug, Clone)]
pub enum SquadAction {
    RegisterContract {
        player_id: u32,
        team_id: u32,
    },
    Move {
        player_id: u32,
        from_team_id: u32,
        to_team_id: u32,
        reason: &'static str,
        date: NaiveDate,
    },
    List {
        player_id: u32,
        team_id: u32,
        reason: &'static str,
        value: CurrencyValue,
        date: NaiveDate,
    },
    StageLoan {
        player_id: u32,
        purpose: &'static str,
        band: Option<f32>,
        date: NaiveDate,
    },
    Release {
        player_id: u32,
        reason: &'static str,
        date: NaiveDate,
    },
    AssignSide {
        player_id: u32,
        team_id: u32,
        day: NaiveDate,
    },
}

impl SquadAction {
    pub const fn kind(&self) -> SquadActionKind {
        match self {
            Self::RegisterContract { .. } => SquadActionKind::RegisterContract,
            Self::Move { .. } => SquadActionKind::Move,
            Self::List { .. } => SquadActionKind::List,
            Self::StageLoan { .. } => SquadActionKind::StageLoan,
            Self::Release { .. } => SquadActionKind::Release,
            Self::AssignSide { .. } => SquadActionKind::AssignSide,
        }
    }
}

/// Why the rebalance wants a player moved. The execution phase reads the
/// reason rather than a string: an overage player and a depth-cap surplus
/// must leave whatever it does to the squad they are on.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum MoveReason {
    /// Skill level ready for the first team.
    PromotionReady,
    Recall,
    /// Too old for the age-limited squad he is on.
    Overage,
    DevelopmentMinutes,
    /// Beyond the first team's depth cap at his position.
    SurplusAtPosition,
    /// An eligible youth side has a development role to fill.
    AgeGroup,
}

impl MoveReason {
    pub(crate) fn decision(self) -> &'static str {
        match self {
            Self::Recall => "dec_squad_keeper_recall",
            Self::PromotionReady => "dec_squad_senior_promotion",
            Self::DevelopmentMinutes => "dec_squad_regular_minutes",
            Self::Overage => "dec_squad_overage",
            Self::SurplusAtPosition => "dec_squad_positional_cover",
            Self::AgeGroup => "dec_squad_age_group",
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            MoveReason::Recall => "senior goalkeeper duty",
            MoveReason::PromotionReady => "skill level ready for first team",
            MoveReason::DevelopmentMinutes => "regular development football",
            MoveReason::Overage => "overage for current team",
            MoveReason::SurplusAtPosition => "surplus at position",
            MoveReason::AgeGroup => "back to his age group",
        }
    }
}

/// One roster move the rebalance has decided on.
pub(crate) struct PendingMove {
    pub(crate) from: usize,
    pub(crate) to: usize,
    pub(crate) player_id: u32,
    pub(crate) reason: MoveReason,
    /// The promotion is obvious enough that the squad it empties does not get
    /// a veto — see `SquadSize::PROMOTION_CLEAR_MARGIN`.
    pub(crate) clears_by_margin: bool,
    /// He was carrying a loan intent when the promotion fired, so the intent
    /// is withdrawn as part of the move.
    pub(crate) withdraws_loan: bool,
}

impl PendingMove {
    pub(crate) fn development(from: usize, to: usize, player_id: u32) -> Self {
        Self {
            from,
            to,
            player_id,
            reason: MoveReason::DevelopmentMinutes,
            clears_by_margin: false,
            withdraws_loan: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use chrono::NaiveDate;

    use super::{SquadAction, SquadActionKind};
    use crate::shared::{Currency, CurrencyValue};

    fn date() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 6, 1).expect("valid date")
    }

    #[test]
    fn every_decision_shape_can_be_constructed_without_a_club() {
        let value = CurrencyValue::new(1_000_000.0, Currency::Usd);
        let actions = [
            SquadAction::RegisterContract {
                player_id: 1,
                team_id: 10,
            },
            SquadAction::Move {
                player_id: 1,
                from_team_id: 10,
                to_team_id: 11,
                reason: "development",
                date: date(),
            },
            SquadAction::List {
                player_id: 1,
                team_id: 10,
                reason: "surplus",
                value,
                date: date(),
            },
            SquadAction::StageLoan {
                player_id: 1,
                purpose: "minutes",
                band: Some(0.6),
                date: date(),
            },
            SquadAction::Release {
                player_id: 1,
                reason: "surplus",
                date: date(),
            },
            SquadAction::AssignSide {
                player_id: 1,
                team_id: 11,
                day: date(),
            },
        ];

        assert_eq!(actions[0].kind(), SquadActionKind::RegisterContract);
        assert_eq!(actions[1].kind(), SquadActionKind::Move);
        assert_eq!(actions[2].kind(), SquadActionKind::List);
        assert_eq!(actions[3].kind(), SquadActionKind::StageLoan);
        assert_eq!(actions[4].kind(), SquadActionKind::Release);
        assert_eq!(actions[5].kind(), SquadActionKind::AssignSide);
    }
}
