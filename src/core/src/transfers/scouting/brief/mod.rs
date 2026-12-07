use crate::PlayerPositionType;
use crate::club::staff::perception::RoleAssessment;
use crate::r#match::squad::selection::TacticalDuty;
use crate::transfers::gate::PursuitAction;
use crate::transfers::pipeline::{
    RecruitmentHorizon, ScoutingAssignment, ScoutingRecommendation, TransferRequest,
};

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
                .is_some_and(|r| r.confidence >= 0.35 && r.level >= floor)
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
        let expected = self.horizon.expected_level(
            current.level.round() as u8,
            projection.map_or(0, |p| p.level.round() as u8),
            current.confidence,
        );
        if expected < floor {
            return below_standard;
        }
        if self.horizon == RecruitmentHorizon::Development {
            let growth = projection.is_some_and(|p| p.level > current.level);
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
