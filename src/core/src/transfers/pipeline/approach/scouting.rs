use crate::transfers::pipeline::{ClubTransferPlan, DetailedScoutingReport};
use crate::transfers::scouting::recruitment::ScoutPlayerMonitoring;

/// The recruitment department's read on one player: the monitoring row,
/// the latest report, and the believed numbers they carry. Domestic and
/// foreign approach passes ask the same question, so the fallback chain
/// lives here rather than twice.
pub(crate) struct ScoutView<'a> {
    pub monitoring: Option<&'a ScoutPlayerMonitoring>,
    pub scouting_report: Option<&'a DetailedScoutingReport>,
    pub assessed: Option<(u8, u8)>,
    pub confidence: Option<f32>,
}

impl<'a> ScoutView<'a> {
    pub(super) fn for_player(plan: &'a ClubTransferPlan, player_id: u32) -> Self {
        let monitoring = plan
            .scout_monitoring
            .iter()
            .find(|m| m.player_id == player_id);
        let scouting_report = plan
            .scouting_reports
            .iter()
            .find(|r| r.player_id == player_id);
        let assessed = monitoring
            .map(|m| (m.current_assessed_ability, m.current_assessed_potential))
            .or_else(|| scouting_report.map(|r| (r.assessed_ability, r.assessed_potential)));
        let confidence = monitoring
            .map(|m| m.confidence)
            .or_else(|| scouting_report.map(|r| r.confidence));
        Self {
            monitoring,
            scouting_report,
            assessed,
            confidence,
        }
    }
}
