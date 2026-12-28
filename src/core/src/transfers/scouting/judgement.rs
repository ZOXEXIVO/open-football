//! What a scout concludes from what he can see.
//!
//! Three readings, all of them made from OBSERVABLE numbers and never from
//! hidden potential: how far a player might still grow, what the data
//! department makes of his output, and what the report has to flag as a
//! risk. They decide nothing on their own — the gates read them.

use crate::club::player::statistics::RecruitmentObservation;
use crate::club::staff::perception::{AbilityEstimator, RoleReading};
use crate::r#match::squad::selection::TacticalDuty;
use crate::transfers::pipeline::KnownPlayerMemory;
use crate::transfers::pipeline::processor::PlayerSummary;
use crate::transfers::pipeline::{ClubTransferPlan, ReportRiskFlag, TransferRequest};
use crate::transfers::scouting::breakout::{BreakoutPerformanceSignal, LeaguePerformanceLookup};
use crate::transfers::scouting::config::ScoutingConfig;
use crate::transfers::value::wage::BuyerLevelWage;
use crate::{Person, Player};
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

struct Opinion<'a> {
    evidence: &'a RecruitmentObservation,
    duty: TacticalDuty,
    level: u8,
    ceiling: u8,
    confidence: f32,
    value: f64,
    seen: NaiveDate,
    projection: Option<RoleReading>,
}

impl<'a> Opinion<'a> {
    fn memory(m: &'a KnownPlayerMemory, duty: TacticalDuty) -> Option<Self> {
        Some(Self {
            evidence: m.evidence.as_ref()?,
            duty,
            level: m.assessed_ability,
            ceiling: m.assessed_potential,
            confidence: m.confidence,
            value: m.estimated_fee,
            seen: m.last_seen,
            projection: m.projection,
        })
    }

    fn weight(&self, day: NaiveDate) -> f64 {
        let age = (day - self.seen).num_days();
        if self.level == 0 || !self.confidence.is_finite() || !(0..=180).contains(&age) {
            return 0.0;
        }
        let minutes = self.evidence.example.minutes.unwrap_or(45).min(450);
        let sample = (f64::from(minutes) / 90.0).sqrt();
        let recency = 0.5_f64.powf(age as f64 / 90.0);
        f64::from(self.confidence.clamp(0.0, 1.0)).powi(2) * sample * recency
    }

    fn supports(&self, brief: &TransferRequest) -> bool {
        self.duty == brief.duty && self.evidence.example.position == Some(brief.position)
    }
}

impl ScoutView {
    /// A scan can ask about thousands of players the club has never seen.
    /// Only players with a file need the date and role checks in `for_brief`.
    pub(crate) fn files(plan: &ClubTransferPlan) -> FxHashSet<u32> {
        plan.known_players
            .iter()
            .map(|m| m.player_id)
            .chain(plan.scouting_visits.iter().map(|v| v.memory.player_id))
            .chain(plan.shadow_reports.iter().map(|s| s.report.player_id))
            .chain(plan.scouting_reports.iter().map(|r| r.player_id))
            .chain(plan.scout_monitoring.iter().map(|m| m.player_id))
            .collect()
    }

    pub(crate) fn wage(
        self,
        player: &Player,
        date: NaiveDate,
        reputation: f32,
        league: u16,
    ) -> u32 {
        let level = self
            .assessed
            .map(|r| r.0)
            .unwrap_or_else(|| AbilityEstimator::level_on(player, date));
        BuyerLevelWage::evaluate(player, player.age(date), reputation, league, None, level)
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
        let mut visits = plan
            .scouting_visits
            .iter()
            .filter(|v| v.memory.player_id == id)
            .filter_map(|v| Opinion::memory(&v.memory, v.duty))
            .peekable();
        let memory = if visits.peek().is_none() {
            plan.known_player(id)
                .and_then(|m| Opinion::memory(m, TacticalDuty::for_shirt(m.position, None)))
        } else {
            None
        };
        let reports = plan
            .scouting_reports
            .iter()
            .chain(plan.shadow_reports.iter().map(|s| &s.report))
            .filter(|r| r.player_id == id)
            .filter_map(|r| {
                let b = r.basis.as_ref()?;
                Some(Opinion {
                    evidence: b.evidence.as_ref()?,
                    duty: b.duty,
                    level: r.assessed_ability,
                    ceiling: r.assessed_potential,
                    confidence: r.confidence,
                    value: r.estimated_value,
                    seen: b.date,
                    projection: b.projection,
                })
            });
        let watched = plan
            .scout_monitoring
            .iter()
            .filter(|m| m.player_id == id)
            .filter_map(|m| {
                let b = m.basis.as_ref();
                let evidence = b
                    .and_then(|b| b.evidence.as_ref())
                    .or_else(|| m.appearance_at_discovery.as_ref().map(|(_, e)| e))?;
                let duty = b
                    .map(|b| b.duty)
                    .or_else(|| m.role_at_observation.and_then(|r| r.played_duty))
                    .or_else(|| {
                        evidence
                            .example
                            .position
                            .map(|p| TacticalDuty::for_shirt(p, None))
                    })?;
                Some(Opinion {
                    evidence,
                    duty,
                    level: m.current_assessed_ability,
                    ceiling: m.current_assessed_potential,
                    confidence: m.confidence,
                    value: m.estimated_value,
                    seen: b.map_or(m.last_observed, |b| b.date),
                    projection: m.role_at_observation.and_then(|r| r.projection()),
                })
            });
        let opinions = visits
            .chain(memory)
            .chain(reports)
            .chain(watched)
            .filter(|o| brief.is_none_or(|b| o.supports(b)));
        Self::weigh(opinions, day)
    }

    fn weigh<'a>(opinions: impl Iterator<Item = Opinion<'a>>, day: NaiveDate) -> Self {
        // A report, its archived copy and a watch can all refer to one appearance.
        // Use the most reliable assessment of that performance only once.
        let mut samples: Vec<(Opinion<'a>, f64)> = Vec::new();
        for opinion in opinions {
            let weight = opinion.weight(day);
            if weight <= 0.0 {
                continue;
            }
            let previous = samples
                .iter_mut()
                .find(|(prior, _)| prior.evidence.same_fixture(opinion.evidence));
            match previous {
                Some(sample) if weight > sample.1 => *sample = (opinion, weight),
                None => samples.push((opinion, weight)),
                _ => {}
            }
        }
        let total: f64 = samples.iter().map(|s| s.1).sum();
        if total <= 0.0 {
            return Self::default();
        }
        let mean = |read: fn(&Opinion<'_>) -> f64| {
            samples
                .iter()
                .map(|(opinion, weight)| read(opinion) * (weight / total))
                .sum::<f64>()
        };
        let level = mean(|o| f64::from(o.level));
        let spread = samples
            .iter()
            .map(|(o, w)| (f64::from(o.level) - level).abs() * w / total)
            .sum::<f64>();
        let projections = samples
            .iter()
            .filter_map(|(o, w)| o.projection.map(|r| (r, *w)));
        let projected: f64 = projections.clone().map(|(_, w)| w).sum();
        Self {
            assessed: Some((
                level.round() as u8,
                mean(|o| f64::from(o.ceiling)).round() as u8,
            )),
            confidence: Some((mean(|o| f64::from(o.confidence)) / (1.0 + spread / 50.0)) as f32),
            estimated_value: mean(|o| o.value),
            projection: (projected > 0.0).then(|| RoleReading {
                level: projections
                    .clone()
                    .map(|(r, w)| f64::from(r.level) * w / projected)
                    .sum::<f64>() as f32,
                confidence: projections
                    .map(|(r, w)| f64::from(r.confidence) * w / projected)
                    .sum::<f64>() as f32,
            }),
        }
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
