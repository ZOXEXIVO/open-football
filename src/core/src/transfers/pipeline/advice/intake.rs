//! Weekly staff intake. Price and sporting evidence are judged against the buyer's job
//! before committing any of the competing alternatives to the plan.
use super::jobs::AdviceJobs;
use super::report::AdviceReport;
use crate::transfers::MarketMap;
use crate::transfers::gate::build::Suitor;
use crate::transfers::gate::{PursuitAction, TransferMovePlausibility};
use crate::transfers::pipeline::{
    ClubTransferPlan, FileObservation, FileReading, PlayerSummary, RecommendationSource,
    RecommendationType, RecruitmentHorizon, ReportBasis, ScoutMatchAssignment, ShortlistCandidate,
    ShortlistCandidateStatus, StaffRecommendation, TransferNeedReason, TransferRequest,
    TransferRequestStatus,
};
use crate::transfers::scouting::brief::FollowUp;
use crate::transfers::scouting::config::ScoutingConfig;
use crate::transfers::scouting::recruitment::ScoutMonitoringSource;
use crate::transfers::scouting::watch::FormWatch;
use crate::transfers::squad::SquadReviewPass;
use crate::transfers::view::player::CountryPlayerLookup;
use crate::transfers::view::world::WorldPool;
use crate::{Club, Country};
use chrono::{Duration, NaiveDate};
use rayon::prelude::*;

struct IntakeCandidate {
    request: TransferRequest,
    player_id: u32,
    existing: bool,
    watching: bool,
    reading: FileReading,
    basis: ReportBasis,
    score: f32,
    fee: f64,
    visit: Option<ScoutMatchAssignment>,
}

struct IntakeScan<'a> {
    country: &'a Country,
    club: &'a Club,
    lookup: &'a CountryPlayerLookup,
    suitor: Suitor<'a>,
    world: WorldPool<'a>,
    market_map: &'a MarketMap,
    date: NaiveDate,
    jobs: AdviceJobs,
}

impl IntakeScan<'_> {
    fn stage(&self, legacy_only: bool) -> Vec<IntakeCandidate> {
        let plan = &self.club.transfer_plan;
        let legacy = plan
            .transfer_requests
            .iter()
            .filter(|r| AdviceJobs::live(r) && r.reason == TransferNeedReason::StaffRecommendation)
            .flat_map(|r| {
                plan.shortlists
                    .iter()
                    .filter(move |s| s.transfer_request_id == r.id)
                    .flat_map(|s| s.candidates.iter().map(|c| c.player_id))
                    .chain(r.named_target)
            })
            .collect::<Vec<_>>();
        let recovered = legacy
            .iter()
            .filter(|player| {
                !plan
                    .staff_recommendations
                    .iter()
                    .any(|r| r.player_id == **player)
            })
            .filter_map(|&player| self.recorded_tip(player))
            .collect::<Vec<_>>();
        let mut candidates: Vec<_> = plan
            .staff_recommendations
            .iter()
            .chain(&recovered)
            .filter(|rec| {
                legacy.contains(&rec.player_id)
                    || !legacy_only
                        && ((self.date - Duration::days(7)..=self.date)
                            .contains(&rec.date_recommended)
                            || plan.scout_monitoring.iter().any(|m| {
                                m.player_id == rec.player_id
                                    && m.is_active_interest()
                                    && m.basis.as_ref().is_some_and(|b| b.question.is_some())
                            }))
            })
            .filter(|rec| !plan.is_rejected(rec.player_id, self.date))
            .filter_map(|rec| self.judge(rec))
            .collect();
        candidates.sort_by(|a, b| {
            b.score
                .total_cmp(&a.score)
                .then_with(|| a.fee.total_cmp(&b.fee))
                .then_with(|| a.player().cmp(&b.player()))
        });
        candidates
    }

    /// If the original referral aged off the agenda, its scout can put his dated file forward.
    fn recorded_tip(&self, player: u32) -> Option<StaffRecommendation> {
        let file = self
            .club
            .transfer_plan
            .scout_monitoring
            .iter()
            .filter(|m| m.player_id == player && m.last_observed <= self.date)
            .filter(|m| {
                m.basis
                    .as_ref()
                    .and_then(|b| b.evidence.as_ref())
                    .or_else(|| m.appearance_at_discovery.as_ref().map(|(_, e)| e))
                    .is_some_and(|e| e.example.context.date.is_some_and(|d| d <= self.date))
            })
            .max_by_key(|m| (m.last_observed, m.matches_watched))?;
        let original = file
            .basis
            .as_ref()
            .and_then(|b| b.advice.as_ref())
            .map(|a| &a.origin);
        Some(StaffRecommendation {
            player_id: player,
            recommender_staff_id: original.map_or(file.scout_staff_id, |o| o.staff),
            source: original.map_or(RecommendationSource::ScoutNetwork, |o| o.source.clone()),
            recommendation_type: RecommendationType::ReadyForStepUp,
            assessed_ability: file.current_assessed_ability,
            assessed_potential: file.current_assessed_potential,
            confidence: file.confidence,
            estimated_fee: file.estimated_value,
            date_recommended: original.map_or(file.last_observed, |o| o.filed),
        })
    }

    fn judge(&self, rec: &StaffRecommendation) -> Option<IntakeCandidate> {
        let row = self
            .lookup
            .find_summary(self.country, rec.player_id, self.date)
            .or_else(|| self.world.find(rec.player_id))?;
        if row.seller_id().is_none_or(|id| id == self.club.id) {
            return None;
        }
        let assessment = TransferMovePlausibility::read(
            &self.suitor,
            row,
            self.club.transfer_plan.scouting_terms(row, true),
            self.market_map,
        );
        let reading = FileReading::of(&assessment, self.date);
        if !reading.allows(PursuitAction::KeepFile) {
            return None;
        }
        let plan = &self.club.transfer_plan;
        let mut existing: Vec<_> = plan
            .transfer_requests
            .iter()
            .filter(|r| {
                AdviceJobs::live(r)
                    && !r.is_emergency_free_agent_depth()
                    && r.reason != TransferNeedReason::StaffRecommendation
                    && row.role_levels.can_play(r.position)
            })
            .collect();
        existing.sort_by_key(|r| {
            (
                r.priority.dashboard_sort_bucket(),
                ((1.0 - r.age_preference(row.age)) * 1000.0) as u16,
                r.id,
            )
        });
        let mut watch = None;
        for r in &existing {
            if let Some(action) = self.consider(rec, row, r, true, reading, &mut watch) {
                return Some(action);
            }
        }
        for r in self.jobs.proposals(self.club, row, self.date) {
            if existing.iter().any(|e| Self::same_opening(e, &r)) {
                continue;
            }
            if let Some(action) = self.consider(rec, row, &r, false, reading, &mut watch) {
                return Some(action);
            }
        }
        watch
    }

    /// A ready candidate ends the search; the first useful watch is kept for
    /// when no job can be filled outright.
    fn consider(
        &self,
        rec: &StaffRecommendation,
        row: &PlayerSummary,
        request: &TransferRequest,
        existing: bool,
        reading: FileReading,
        watch: &mut Option<IntakeCandidate>,
    ) -> Option<IntakeCandidate> {
        let action = self.for_job(rec, row, request, existing, reading)?;
        if action.watching {
            watch.get_or_insert(action);
            None
        } else {
            Some(action)
        }
    }

    fn same_opening(a: &TransferRequest, b: &TransferRequest) -> bool {
        a.position == b.position && a.duty == b.duty && a.same_job(b)
    }

    fn for_job(
        &self,
        rec: &StaffRecommendation,
        row: &PlayerSummary,
        request: &TransferRequest,
        existing: bool,
        reading: FileReading,
    ) -> Option<IntakeCandidate> {
        if row.loan.is_some() && request.horizon() == RecruitmentHorizon::Immediate {
            return None;
        }
        if existing
            && (request.budget_allocation <= 0.0 || rec.estimated_fee > request.budget_allocation)
        {
            return None;
        }
        let (decision, basis) =
            AdviceReport::assess(self.club, &self.suitor, row, rec, request, self.date)?;
        let report = basis.advice.as_ref()?;
        let watching = matches!(decision, FollowUp::Watch(_));
        let open = decision != FollowUp::Pass
            && self.jobs.open(
                self.country,
                self.club,
                request,
                report.candidate,
                self.date,
            );
        log::debug!(target: "recruitment_census",
            "intake day={} buyer={} player={} observer={:?} observed={} request={} purpose={:?} duty={:?} floor={} incumbent={:?} assessed={} confidence={} open={} decision={decision:?}",
            self.date, self.club.id, row.player_id, basis.observer, basis.date, request.id, request.reason, request.duty,
            request.min_ability, request.incumbent, report.candidate.level, basis.confidence, open);
        if decision == FollowUp::Pass
            || (!watching && (!open || !reading.allows(PursuitAction::Shortlist)))
        {
            return None;
        }
        let score = request.horizon().score(basis.current, basis.projection) / 200.0
            + basis.confidence * 0.1;
        let visit = watching
            .then(|| {
                let team = self
                    .country
                    .clubs
                    .iter()
                    .find(|c| c.id == row.club_id)?
                    .teams
                    .iter()
                    .find(|t| t.players.find(row.player_id).is_some())?;
                let scout = basis.observer?;
                let assignment = self
                    .club
                    .transfer_plan
                    .scouting_assignments
                    .iter()
                    .filter(|a| existing && !a.completed && a.transfer_request_id == request.id)
                    .map(|a| a.id)
                    .collect::<Vec<_>>();
                if assignment.is_empty() {
                    return None;
                }
                Some(ScoutMatchAssignment {
                    scout_staff_id: scout,
                    target_team_id: team.id,
                    target_club_id: row.club_id,
                    linked_assignment_ids: assignment,
                    last_attended: None,
                })
            })
            .flatten();
        Some(IntakeCandidate {
            request: request.clone(),
            player_id: row.player_id,
            existing,
            watching,
            reading,
            score,
            fee: rec.estimated_fee,
            basis,
            visit,
        })
    }
}

impl IntakeCandidate {
    fn player(&self) -> u32 {
        self.player_id
    }

    fn file(&self, plan: &mut ClubTransferPlan, rep: f32, request: Option<u32>) {
        let Some(report) = self.basis.advice.as_ref() else {
            return;
        };
        let Some(scout) = self.basis.observer else {
            return;
        };
        if request.is_some()
            && !plan
                .scout_monitoring
                .iter()
                .any(|m| m.for_observation(scout, self.player(), request))
            && let Some(origin) = plan.scout_monitoring.iter_mut().find(|m| {
                m.for_observation(scout, self.player(), None)
                    && m.source == ScoutMonitoringSource::StaffRecommendation
            })
        {
            origin.transfer_request_id = request;
        }
        let previous = plan
            .scout_monitoring
            .iter()
            .find(|m| m.for_observation(scout, self.player(), request));
        if previous.is_some_and(|m| {
            m.basis.as_ref().is_some_and(|b| {
                b.duty == self.basis.duty
                    && b.reason == self.basis.reason
                    && b.evidence
                        .as_ref()
                        .zip(self.basis.evidence.as_ref())
                        .is_some_and(|(a, b)| a.same_reading(b))
            })
        }) {
            return;
        }
        if previous.is_none()
            && plan
                .scout_monitoring
                .iter()
                .filter(|m| m.is_active_interest())
                .count()
                >= FormWatch::breakout_watch_monitor_cap(rep)
        {
            return;
        }
        if let Some(visit) = &self.visit
            && !plan
                .scout_match_assignments
                .iter()
                .any(|a| a.scout_staff_id == visit.scout_staff_id)
            && plan.scout_match_assignments.len()
                < ScoutingConfig::default()
                    .assignment
                    .max_match_assignments_per_club
        {
            plan.scout_match_assignments.push(visit.clone());
        }
        let level = report.candidate.level;
        let fit = f32::from(level) / f32::from(self.request.min_ability.max(1));
        plan.file_scout_observation(
            self.reading,
            FileObservation {
                scout_staff_id: scout,
                player_id: self.player(),
                source: ScoutMonitoringSource::StaffRecommendation,
                transfer_request_id: request,
                origin_assignment_id: None,
                region: None,
                assessed_ability: level,
                assessed_potential: report
                    .role
                    .projection()
                    .map_or(0, |r| r.level.round() as u8),
                confidence: self.basis.confidence,
                role_fit: if self.watching || report.role.duty.is_none() {
                    fit.min(self.basis.confidence)
                } else {
                    fit.min(1.25)
                },
                estimated_value: self.fee,
                risk_flags: Vec::new(),
                is_match: false,
            },
            self.basis.evidence.clone(),
            self.reading.read_on,
            Some((self.basis.clone(), report.role)),
        );
    }

    fn commit(mut self, plan: &mut ClubTransferPlan, rep: f32) {
        if self.watching {
            self.file(plan, rep, self.existing.then_some(self.request.id));
            return;
        }
        let matching = plan.transfer_requests.iter().find(|r| {
            AdviceJobs::live(r)
                && if self.existing {
                    r.id == self.request.id
                } else {
                    IntakeScan::same_opening(r, &self.request)
                }
        });
        let (id, budget) = if let Some(r) = matching {
            if self.fee > r.budget_allocation {
                return;
            }
            (r.id, r.budget_allocation)
        } else {
            let active = plan
                .transfer_requests
                .iter()
                .filter(|r| AdviceJobs::live(r));
            if active.clone().count() >= 8 {
                return;
            }
            let committed: f64 = active.map(|r| r.budget_allocation).sum();
            let free = (plan.available_budget() - committed).max(0.0);
            let budget = self
                .request
                .budget_allocation
                .max(self.fee)
                .max(free * self.request.tier.envelope_share())
                .min(free * SquadReviewPass::MAX_INVESTMENT_SHARE);
            if budget <= 0.0 || budget < self.fee {
                return;
            }
            self.request.advice_opened = Some(self.reading.read_on);
            self.request.id = plan.next_request_id();
            self.request.budget_allocation = budget;
            plan.transfer_requests.push(self.request.clone());
            (self.request.id, budget)
        };
        self.file(plan, rep, Some(id));
        self.shortlist(plan, id, budget);
    }

    fn shortlist(self, plan: &mut ClubTransferPlan, id: u32, budget: f64) {
        let player_id = self.player();
        let candidate = ShortlistCandidate {
            basis: Some(self.basis),
            player_id,
            score: self.score,
            estimated_fee: self.fee,
            status: ShortlistCandidateStatus::Available,
        };
        if let Some(previous) = plan
            .shortlists
            .iter_mut()
            .find(|s| s.transfer_request_id == id)
            .and_then(|s| s.candidates.iter_mut().find(|c| c.player_id == player_id))
        {
            if previous.status == ShortlistCandidateStatus::Available {
                let changed_terms = previous.estimated_fee != candidate.estimated_fee
                    || previous
                        .basis
                        .as_ref()
                        .and_then(|b| b.advice.as_ref())
                        .is_none_or(|a| {
                            a.promise != self.request.promised_status
                                || a.team != self.request.youth_team()
                                || a.due != self.request.handover.map(|h| h.due)
                        })
                    || previous.basis.as_ref().is_none_or(|b| {
                        b.reason.as_ref() != Some(&self.request.reason)
                            || b.duty != self.request.duty
                    });
                if changed_terms
                    && let Some(r) = plan
                        .transfer_requests
                        .iter_mut()
                        .find(|r| r.id == id && r.named_target == Some(player_id))
                {
                    r.board_approved = None;
                }
                *previous = candidate;
            }
        } else {
            plan.shortlist(self.reading, id, budget, candidate, None);
        }
        Self::rank_alternatives(plan, id);
        if let Some(r) = plan.transfer_requests.iter_mut().find(|r| r.id == id)
            && matches!(
                r.status,
                TransferRequestStatus::Pending | TransferRequestStatus::ScoutingActive
            )
        {
            r.status = TransferRequestStatus::Shortlisted;
        }
    }
    /// Keep the hearing or negotiation already in progress, and rank untried advice together.
    fn rank_alternatives(plan: &mut ClubTransferPlan, id: u32) {
        let pinned = plan
            .transfer_requests
            .iter()
            .any(|r| r.id == id && r.board_approved == Some(true));
        let Some(list) = plan
            .shortlists
            .iter_mut()
            .find(|s| s.transfer_request_id == id)
        else {
            return;
        };
        let start = list.current_pursuit_index + usize::from(pinned);
        let Some(remaining) = list.candidates.get_mut(start..) else {
            return;
        };
        let advised = |c: &ShortlistCandidate| {
            c.status == ShortlistCandidateStatus::Available
                && c.basis.as_ref().is_some_and(|b| b.advice.is_some())
        };
        for alternatives in remaining.split_mut(|c| !advised(c)) {
            alternatives.sort_by(|a, b| {
                b.score
                    .total_cmp(&a.score)
                    .then_with(|| a.estimated_fee.total_cmp(&b.estimated_fee))
                    .then_with(|| a.player_id.cmp(&b.player_id))
            });
        }
    }
}

pub(crate) struct RecommendationIntake;
impl RecommendationIntake {
    /// Legacy allocations were request envelopes. Only agreement debits the financial reserve.
    /// Keep terminal records, and let the next intake route their tips onto independently funded jobs.
    fn retire_legacy(plan: &mut ClubTransferPlan) {
        for r in &mut plan.transfer_requests {
            if AdviceJobs::live(r) && r.reason == TransferNeedReason::StaffRecommendation {
                r.status = TransferRequestStatus::Abandoned;
                r.board_approved = None;
                r.budget_allocation = 0.0;
                for list in plan
                    .shortlists
                    .iter_mut()
                    .filter(|s| s.transfer_request_id == r.id)
                {
                    list.allocated_budget = 0.0;
                }
            }
        }
    }

    pub(crate) fn review_legacy(
        country: &mut Country,
        world: WorldPool<'_>,
        market_map: &MarketMap,
        date: NaiveDate,
    ) {
        if country.clubs.iter().any(|c| {
            c.transfer_plan
                .transfer_requests
                .iter()
                .any(|r| AdviceJobs::live(r) && r.reason == TransferNeedReason::StaffRecommendation)
        }) {
            Self::process(country, world, market_map, date, true);
        }
    }

    pub(crate) fn run(
        country: &mut Country,
        world: WorldPool<'_>,
        market_map: &MarketMap,
        date: NaiveDate,
    ) {
        Self::process(country, world, market_map, date, false);
    }

    fn process(
        country: &mut Country,
        world: WorldPool<'_>,
        market_map: &MarketMap,
        date: NaiveDate,
        legacy_only: bool,
    ) {
        let lookup = CountryPlayerLookup::build(country);
        // A club's intake reads the country and changes only its own plan.
        // Match the staged decisions to clubs by their original roster order.
        let staged: Vec<_> = country
            .clubs
            .par_iter()
            .map(|club| {
                let legacy = club.transfer_plan.transfer_requests.iter().any(|r| {
                    AdviceJobs::live(r) && r.reason == TransferNeedReason::StaffRecommendation
                });
                if !legacy
                    && (legacy_only
                        || !club.transfer_plan.initialized
                        || club.transfer_plan.staff_recommendations.is_empty())
                {
                    return None;
                }
                let suitor = Suitor::of(country, club, date);
                let rep = suitor.standing;
                let actions = IntakeScan {
                    country,
                    club,
                    lookup: &lookup,
                    suitor,
                    world,
                    market_map,
                    date,
                    jobs: AdviceJobs::at(club, date),
                }
                .stage(legacy_only);
                Some((legacy, rep, actions))
            })
            .collect();

        country
            .clubs
            .par_iter_mut()
            .zip(staged)
            .for_each(|(club, review)| {
                let Some((legacy, rep, actions)) = review else {
                    return;
                };
                if legacy {
                    Self::retire_legacy(&mut club.transfer_plan);
                }
                for action in actions {
                    action.commit(&mut club.transfer_plan, rep);
                }
            });
    }
}

#[cfg(test)]
pub(super) mod tests;
