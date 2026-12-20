//! What a scout concludes from what he can see.
//!
//! Three readings, all of them made from OBSERVABLE numbers and never from
//! hidden potential: how far a player might still grow, what the data
//! department makes of his output, and what the report has to flag as a
//! risk. They decide nothing on their own — the gates read them.

use crate::club::staff::perception::RoleReading;
use crate::transfers::pipeline::processor::PlayerSummary;
use crate::transfers::pipeline::{ClubTransferPlan, ReportRiskFlag, TransferRequest};
use crate::transfers::scouting::breakout::{BreakoutPerformanceSignal, LeaguePerformanceLookup};
use crate::transfers::scouting::config::ScoutingConfig;
use chrono::NaiveDate;
use rustc_hash::FxHashSet;

/// The best documented assessment still available to the recruitment department.
#[derive(Clone, Copy, Default)]
pub(crate) struct ScoutView {
    pub assessed: Option<(u8, u8)>,
    pub projection: Option<RoleReading>,
    pub confidence: Option<f32>,
    pub estimated_value: f64,
}

impl ScoutView {
    /// A scan can ask about thousands of players the club has never seen.
    /// Only players with a file need the date and role checks in `for_brief`.
    pub(crate) fn files(plan: &ClubTransferPlan) -> FxHashSet<u32> {
        plan.known_players
            .iter()
            .map(|m| m.player_id)
            .chain(plan.scouting_reports.iter().map(|r| r.player_id))
            .chain(plan.scout_monitoring.iter().map(|m| m.player_id))
            .collect()
    }

    pub(crate) fn for_player(plan: &ClubTransferPlan, id: u32, day: NaiveDate) -> Self {
        Self::for_brief(plan, id, day, None)
    }

    pub(crate) fn for_brief(
        plan: &ClubTransferPlan,
        id: u32,
        day: NaiveDate,
        brief: Option<&TransferRequest>,
    ) -> Self {
        let recent = |seen: NaiveDate| (0..=180).contains(&(day - seen).num_days());
        let memory = plan
            .known_player(id)
            .filter(|m| {
                m.evidence.is_some()
                    && recent(m.last_seen)
                    && brief.is_none_or(|r| r.fits_shirt(m.position))
            })
            .map(|m| {
                (
                    m.assessed_ability,
                    m.assessed_potential,
                    m.confidence,
                    m.estimated_fee,
                    m.last_seen,
                    m.projection,
                )
            });
        let reports = plan
            .scouting_reports
            .iter()
            .filter(|r| {
                r.player_id == id
                    && r.basis.as_ref().is_some_and(|b| {
                        recent(b.date)
                            && b.evidence.as_ref().is_some_and(|e| {
                                brief.is_none_or(|r| {
                                    r.duty == b.duty
                                        && e.example.position.is_some_and(|p| r.fits_shirt(p))
                                })
                            })
                    })
            })
            .map(|r| {
                (
                    r.assessed_ability,
                    r.assessed_potential,
                    r.confidence,
                    r.estimated_value,
                    r.basis.as_ref().map_or(day, |b| b.date),
                    r.basis.as_ref().and_then(|b| b.projection),
                )
            });
        let watched = plan
            .scout_monitoring
            .iter()
            .filter(|m| {
                m.player_id == id
                    && recent(m.last_observed)
                    && brief.is_none_or(|r| {
                        m.basis.as_ref().is_some_and(|b| {
                            b.duty == r.duty
                                && b.evidence
                                    .as_ref()
                                    .and_then(|e| e.example.position)
                                    .is_some_and(|p| r.fits_shirt(p))
                        })
                    })
                    && (m.basis.as_ref().is_some_and(|b| b.evidence.is_some())
                        || m.appearance_at_discovery.is_some())
            })
            .map(|m| {
                (
                    m.current_assessed_ability,
                    m.current_assessed_potential,
                    m.confidence,
                    m.estimated_value,
                    m.last_observed,
                    m.role_at_observation.and_then(|r| r.projection()),
                )
            });
        memory
            .into_iter()
            .chain(reports)
            .chain(watched)
            .filter(|&(level, _, confidence, ..)| level > 0 && confidence > 0.0)
            .max_by(|a, b| a.4.cmp(&b.4).then_with(|| a.2.total_cmp(&b.2)))
            .map_or_else(
                Self::default,
                |(level, ceiling, confidence, value, _, projection)| Self {
                    projection,
                    assessed: Some((level, ceiling)),
                    confidence: Some(confidence),
                    estimated_value: value,
                },
            )
    }
}

/// The scout's readings.
pub(crate) struct ScoutJudgement;

impl ScoutJudgement {
    /// Derive risk flags for a scouted player from their observable signals.
    /// Buyer rep is passed in so we can flag wage demands that blow the budget.
    /// Thresholds (determination floor, age cutoff, contract-month window,
    /// rep gap) live in `ScoutingConfig::risk_flags`.
    pub(crate) fn evaluate_risk_flags(
        is_injured: bool,
        determination: Option<f32>,
        age: u8,
        contract_months_remaining: i16,
        player_world_rep: i16,
        buyer_world_rep: i16,
    ) -> Vec<ReportRiskFlag> {
        ScoutingConfig::default().risk_flags_for(
            is_injured,
            determination,
            age,
            contract_months_remaining,
            player_world_rep,
            buyer_world_rep,
        )
    }

    /// Performance-adjusted data score used as a pre-scouting filter.
    /// Weights ability, form (rating × appearances), raw output (G+A), and
    /// the performance-breakout signal — so a high-output player whose
    /// *results* outrun his level rises up the data department's shortlist
    /// and actually gets watched, instead of being buried behind
    /// higher-ability names. The breakout term is league-reputation
    /// discounted inside the signal, so a flat-track scorer in a weak
    /// division doesn't leapfrog proven quality.
    pub(crate) fn player_data_score(p: &PlayerSummary, perf: &LeaguePerformanceLookup) -> f32 {
        let ability = p.skill_ability as f32 * 0.4;
        let form = p.average_rating * (p.appearances.min(40) as f32 / 4.0);
        let output = ((p.goals + p.assists).min(30)) as f32 * 0.3;
        let breakout = BreakoutPerformanceSignal::compute(&perf.breakout_inputs(
            p.player_id,
            p.position_group,
            p.goals,
            p.assists,
            p.appearances,
            p.average_rating,
            p.age,
            p.seller_ctx.league_reputation,
        ));
        ability + form + output + breakout.score * 0.2 + p.experience.recognition() * 5.0
    }
}
