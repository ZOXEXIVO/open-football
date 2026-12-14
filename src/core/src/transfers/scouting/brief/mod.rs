use crate::PlayerPositionType;
use crate::club::player::mind::observation::CareerComparison;
use crate::club::staff::perception::RoleAssessment;
use crate::r#match::squad::selection::TacticalDuty;
use crate::transfers::gate::{MoveTerms, PursuitAction};
use crate::transfers::pipeline::{ClubTransferPlan, PlayerSummary};
use crate::transfers::pipeline::{
    RecruitmentHorizon, ScoutingAssignment, ScoutingRecommendation, TransferRequest,
};
use chrono::NaiveDate;

/// The sporting terms a scout was asked to judge. A change of job makes an old
/// decision worth reconsidering even if the player has not played again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ScoutingJob {
    pub position: PlayerPositionType,
    pub duty: TacticalDuty,
    horizon: RecruitmentHorizon,
    minimum: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FollowUp {
    Pass,
    Watch(&'static str),
    Report,
}

impl FollowUp {
    pub fn with_verdict(self, recommendation: &ScoutingRecommendation) -> Self {
        // A specific question warrants another visit even when the scout could
        // not recommend buying today. Only settled cases go to the meeting.
        if self == Self::Report && *recommendation == ScoutingRecommendation::Pass {
            Self::Pass
        } else {
            self
        }
    }
}

impl ScoutingJob {
    pub fn assigned(a: &ScoutingAssignment) -> Self {
        Self {
            position: a.target_position,
            duty: a.duty,
            horizon: a.horizon,
            minimum: a.min_ability,
        }
    }

    pub fn requested(r: &TransferRequest) -> Self {
        Self {
            position: r.position,
            duty: r.duty,
            horizon: r.horizon(),
            minimum: r.min_ability,
        }
    }

    /// Give a scarce visit to a player who has actually shown the duty.
    /// Leave close calls and new prospects in the ordinary discovery draw.
    pub(super) fn priority<'a>(
        self,
        plan: &ClubTransferPlan,
        candidates: &[&'a PlayerSummary],
        date: NaiveDate,
    ) -> Option<&'a PlayerSummary> {
        if !CareerComparison::enabled()
            || candidates.len() < 2
            || !candidates
                .iter()
                .any(|c| c.loan.is_some() || c.youth.is_some() || plan.tip_priority(c, date) > 0.0)
        {
            return None;
        }
        let mut best = None;
        let mut high = 0.0;
        let mut second = 0.0;
        for &player in candidates {
            let role = player
                .youth
                .as_ref()
                .filter(|y| {
                    y.total.appearances >= 6
                        && self.position.position_group() == player.position_group
                })
                .map(|y| y.duties[self.duty.index()])
                .filter(|r| r.duty.is_some_and(|d| d.confidence >= 0.25))
                .unwrap_or_else(|| player.role(self.position, self.duty));
            let Some(current) = role.for_shirt() else {
                continue;
            };
            let Some(day) = role.latest_match.filter(|d| *d <= date) else {
                continue;
            };
            let age = (date - day).num_days() as f32;
            let freshness = (1.0 - (age - 21.0).max(0.0) / 90.0).max(0.0);
            let level = self.horizon.assess(role);
            let score = level * current.confidence * freshness + plan.tip_priority(player, date);
            if score > high {
                second = high;
                high = score;
                best = Some(player);
            } else {
                second = score.max(second);
            }
        }
        best.filter(|_| high >= 30.0 && high - second >= 6.0)
    }

    pub fn terms(self, target: &PlayerSummary) -> MoveTerms {
        let terms = MoveTerms::purchase(true);
        match self.horizon {
            RecruitmentHorizon::Immediate => terms,
            RecruitmentHorizon::Development => terms.when_available(target),
        }
    }

    pub fn action(self) -> PursuitAction {
        match self.horizon {
            RecruitmentHorizon::Immediate => PursuitAction::FillNow,
            RecruitmentHorizon::Development => PursuitAction::KeepFile,
        }
    }

    pub fn follow_up(self, role: RoleAssessment) -> FollowUp {
        self.assess(role, role.for_shirt().map_or(0.0, |r| r.confidence))
    }

    pub fn assess(self, role: RoleAssessment, confidence: f32) -> FollowUp {
        let floor = f32::from(self.minimum);
        let aerial_lead = self.horizon == RecruitmentHorizon::Development
            && self.position.is_goalkeeper()
            && role
                .aerial
                .is_some_and(|r| r.confidence >= 0.10 && r.level >= floor)
            && role.aerial_standard.is_some_and(|level| level >= floor);
        let below_standard = if aerial_lead {
            FollowUp::Watch("sc_watch_distribution")
        } else {
            FollowUp::Pass
        };
        let Some(current) = role.for_shirt() else {
            return below_standard;
        };
        let projection = role.projection();
        let expected = self.horizon.assess(role);
        if expected < floor {
            return below_standard;
        }
        if self.horizon == RecruitmentHorizon::Development {
            let growth =
                projection.is_some_and(|p| (p.level - current.level) * p.confidence >= 1.0);
            let strength = role.duty.is_some_and(|r| r.level >= floor);
            if !growth && !strength {
                return below_standard;
            }
            if !growth && confidence < 0.30 {
                return FollowUp::Watch("sc_watch_trend");
            }
        }
        if confidence < 0.30 {
            FollowUp::Watch("sc_watch_duty")
        } else {
            FollowUp::Report
        }
    }
}

#[cfg(test)]
mod tests;
