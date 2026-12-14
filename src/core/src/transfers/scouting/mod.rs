//! Discovery: who the club knows about, and how it came to know.
//!
//! The scout-assignment and report passes live in this file. [`watchlist`]
//! is the standing board of names, [`watch`] and [`breakout`] are the
//! year-round form sweep, [`exposure`] is who can see whom, [`desk`] is
//! how a club hires the scout that covers a market it does not work, and
//! [`recruitment`] is the department that meets and votes.

use crate::transfers::pipeline::RecruitmentHorizon;
use std::cmp::Reverse;
mod assignment;
mod attendance;
pub mod breakout;
pub(crate) mod brief;
pub mod config;
pub mod desk;
pub mod exposure;
pub mod judgement;
pub mod recruitment;
pub(crate) mod rumours;
pub(crate) mod tournament;
pub mod watch;
pub mod watchlist;

pub use desk::*;
pub use recruitment::*;
pub use watchlist::MarketKnowledge;

use crate::club::player::mind::observation::CareerComparison;
use crate::club::player::statistics::RecruitmentObservation;
use crate::club::staff::perception::{CoachProfile, FootballObserver, RoleAssessment, RoleReading};
use crate::r#match::squad::selection::TacticalDuty;
use crate::transfers::ReportBasis;
use crate::transfers::scouting::assignment::{CandidatePool, ClubScan};
use crate::transfers::scouting::brief::{FollowUp, ScoutingJob};
use crate::transfers::scouting::judgement::ScoutJudgement;
use crate::transfers::view::club::ClubView;
use crate::transfers::view::player::PlayerView;
use crate::transfers::view::world::{ForeignPool, WorldPool};
use chrono::{Datelike, NaiveDate};
use log::debug;

use crate::club::player::events::transfer_social::TransferInterestSignal;
use crate::club::player::language::Language;
use crate::club::{news::ScoutVisit, team::MatchHistoryItem};
use crate::transfers::MarketMap;
use crate::transfers::ScoutingRegion;
use crate::transfers::gate::build::Suitor;
use crate::transfers::gate::{MoveTerms, PursuitAction, TransferMovePlausibility};
use crate::transfers::loan::interest::InterestDraw;
use crate::transfers::pipeline::processor::PlayerSummary;
use crate::transfers::pipeline::{
    ClubTransferPlan, DetailedScoutingReport, FileObservation, FileReading, FileReview,
    PlayerObservation, ScoutMatchAssignment, ScoutingAssignment, ScoutingRecommendation,
    TransferNeedPriority, TransferRequest, TransferRequestStatus,
};
use crate::transfers::scouting::breakout::LeaguePerformanceLookup;
use crate::transfers::scouting::config::ScoutingConfig;
use crate::transfers::view::player::{PlayerSummaryBuilder, SummaryClubContext};
use crate::utils::IntegerUtils;
use crate::utils::PerformanceProfiler;
use crate::{
    Club, Country, Person, PlayerFieldPositionGroup, PlayerPositionType, PlayerStatusType, Staff,
    StaffEventType, StaffPosition, TeamType, TransferInterestSource, TransferInterestStage,
};
use crate::{Player, Team};
use chrono::Weekday;
use rayon::prelude::*;
use rustc_hash::{FxHashMap, FxHashSet};
use std::sync::Arc;

struct ScoutAssignmentAction {
    club_id: u32,
    assignment: ScoutingAssignment,
    request_id: u32,
}

struct ScoutingObservationResult {
    role: RoleAssessment,
    latest_match: Option<NaiveDate>,
    passed: bool,
    club_id: u32,
    assignment_id: u32,
    player_id: u32,
    assessed_ability: u8,
    assessed_potential: u8,
    is_new: bool,
}

struct ScoutingReportResult {
    club_id: u32,
    report: DetailedScoutingReport,
    assignment_id: u32,
}

impl ScoutingReportResult {
    fn apply(self, club: &mut Club) {
        let plan = &mut club.transfer_plan;
        if plan.scouting_reports.iter().any(|r| {
            r.player_id == self.report.player_id
                && r.assignment_id == self.assignment_id
                && r.basis.as_ref().map(|b| (b.observer, b.date, b.duty))
                    == self
                        .report
                        .basis
                        .as_ref()
                        .map(|b| (b.observer, b.date, b.duty))
        }) {
            return;
        }
        plan.scouting_reports.push(self.report);
        if let Some(assignment) = plan
            .scouting_assignments
            .iter_mut()
            .find(|a| a.id == self.assignment_id)
        {
            assignment.reports_produced += 1;
            assignment.completed = true;
        }
    }
}

struct MatchScoutAssignmentAction {
    club_id: u32,
    assignment: ScoutMatchAssignment,
}

struct MatchScoutingObservationResult {
    role: RoleAssessment,
    fixture: Option<RoleReading>,
    passed: bool,
    club_id: u32,
    assignment_id: u32,
    player_id: u32,
    assessed_ability: u8,
    assessed_potential: u8,
    evidence: RecruitmentObservation,
    scout: u32,
}

/// Per-club staged output of the parallel scouting scan (pass 1 of
/// `process_scouting`). Merged in club order and applied by pass 2, so
/// the apply order and dedup semantics match the old serial scan.
#[derive(Default)]
struct ClubScoutingStaged {
    observations: Vec<ScoutingObservationResult>,
    reports: Vec<ScoutingReportResult>,
    staff_events: Vec<(u32, u32, StaffEventType)>,
    /// `(club, scout, region, source country)` — a day spent watching a
    /// foreign player. Both axes accrue: the coarse region the older gates
    /// read, and the COUNTRY, which is the unit knowledge is actually
    /// measured in.
    familiarity_events: Vec<(u32, u32, ScoutingRegion, u32)>,
    /// `(scouting_club_id, player_id)` — the club identity travels with
    /// the target so the apply pass can emit the ScoutWatched beat with
    /// the interested club attached, not just stamp an anonymous `Wnt`.
    wanted_targets: Vec<(u32, u32)>,
    monitoring_updates: Vec<MonitoringUpdate>,
}

/// A viewing to file, staged by the read pass with the gate's reading of
/// the move and committed through the plan's door.
struct MonitoringUpdate {
    basis: Option<(ReportBasis, RoleAssessment)>,
    evidence: Option<RecruitmentObservation>,
    club_id: u32,
    reading: FileReading,
    seen: FileObservation,
}

/// A player a scout actually got to look at tonight, and the standing
/// assignment that sent him.
struct PlayerSeen<'a> {
    fixture: Option<RoleReading>,
    player: &'a Player,
    assignment: &'a ScoutingAssignment,
    evidence: RecruitmentObservation,
    estimated_value: f64,
    role: RoleAssessment,
    /// The gate's reading of a move for him.
    reading: FileReading,
}

/// One fixture a scout was sent to, and the side he was sent to watch.
struct MatchWatch<'a> {
    assignment: &'a ScoutMatchAssignment,
    target_club: &'a Club,
    target_team: &'a Team,
    fixture: &'a MatchHistoryItem,
    scout_name: Option<Arc<str>>,
    /// How good this scout's eye is — the spread on every read below.
    profile: CoachProfile,
    /// The scout's club, as every route reads it.
    suitor: &'a Suitor<'a>,
    /// The watched club, as every summary of its players reads it.
    target_ctx: SummaryClubContext,
}

impl MatchWatch<'_> {
    fn press_visit(&self, country: &Country, club: &Club, player: &Player) -> Option<ScoutVisit> {
        if club.id == self.target_club.id
            || self.fixture.match_id.is_empty()
            || self.fixture.rival_team_id == 0
            || !self.fixture.took_the_field(player.id)
        {
            return None;
        }
        let signal = PlayerView::domestic_interest_signal(
            country,
            club,
            self.target_club,
            player,
            TransferInterestStage::ScoutWatched,
            TransferInterestSource::ScoutAttendance,
        );
        Some(ScoutVisit {
            date: self.fixture.date.date(),
            fixture_id: Arc::clone(&self.fixture.match_id),
            team_id: self.target_team.id,
            opponent_team_id: self.fixture.rival_team_id,
            club_id: club.id,
            scout_id: self.assignment.scout_staff_id,
            scout_name: self.scout_name.clone(),
            player_id: player.id,
            notable: player.scout_visit_is_notable(&signal),
        })
    }

    fn scout_name(club: &Club, scout_id: u32) -> Option<Arc<str>> {
        let staff = club
            .teams
            .iter()
            .find_map(|team| team.staffs.find(scout_id))?;
        let name = format!(
            "{} {}",
            staff.full_name.first_name, staff.full_name.last_name
        );
        let name = name.trim();
        (!name.is_empty()).then(|| Arc::from(name))
    }
}

/// What one country's scouts saw at the weekend's fixtures. The read pass walks
/// every club while deciding, so nothing can be written until it is done —
/// which is what the `Pass 1` / `Pass 2` banners inside the old 399-line body
/// were describing.
struct MatchScoutingStaged {
    observations: Vec<MatchScoutingObservationResult>,
    reports: Vec<ScoutingReportResult>,
    attended_updates: Vec<(u32, u32, u32, NaiveDate)>,
    staff_events: Vec<(u32, u32, StaffEventType)>,
    monitoring_updates: Vec<MonitoringUpdate>,
    press_visits: Vec<ScoutVisit>,
}

/// What the scout made of one player at a live match, once the report
/// threshold was reached.
struct MatchFinding {
    decision: FollowUp,
    assessed_ability: u8,
    assessed_potential: u8,
    confidence: f32,
    recommendation: ScoutingRecommendation,
    report_ready: bool,
}

/// The scouting tick: assignments, observations, match reports and the shadow board.
pub struct ScoutingPass;

impl ScoutingPass {
    /// A pool filed under every group each player can play, in pool order.
    /// More than half a senior population is multi-position at identical
    /// competence, so bucketing on the primary label alone hid every wide
    /// forward who plays centre-forward from a club looking for one.
    fn by_group<'p>(
        pool: impl Iterator<Item = &'p PlayerSummary>,
    ) -> [Vec<&'p PlayerSummary>; PlayerFieldPositionGroup::COUNT] {
        let mut by_group: [Vec<&PlayerSummary>; PlayerFieldPositionGroup::COUNT] =
            Default::default();
        for p in pool {
            for group in PlayerFieldPositionGroup::ALL {
                if p.coverage.covers_group(group) {
                    by_group[group.index()].push(p);
                }
            }
        }
        by_group
    }

    pub fn assign_scouts(
        country: &mut Country,
        world: WorldPool<'_>,
        market_map: &MarketMap,
        date: NaiveDate,
    ) {
        let mut actions: Vec<ScoutAssignmentAction> = Vec::new();

        for club in &mut country.clubs {
            Self::close_covered_requests(club, date);
            Self::close_superseded_assignments(&mut club.transfer_plan);
            let plan = &club.transfer_plan;
            if !plan.initialized {
                continue;
            }

            let pending_requests = Self::assignable_scout_requests(plan);
            if pending_requests.is_empty() {
                continue;
            }

            let Some(team) = club.first_team() else {
                continue;
            };
            let resolved = team.staffs.resolve_for_transfers();

            let mut sorted_requests = pending_requests;
            Self::sort_scout_requests(&mut sorted_requests);

            let mut scout_idx = 0;
            let next_assign_id = plan.next_assignment_id;

            for (i, request) in sorted_requests.iter().enumerate() {
                let scout_id = if !resolved.scouts.is_empty() {
                    let s = resolved.scouts[scout_idx % resolved.scouts.len()];
                    scout_idx += 1;
                    Some(s.id)
                } else {
                    None
                };

                let mut assignment = ScoutingAssignment::new(
                    next_assign_id + i as u32,
                    request.id,
                    scout_id,
                    request.position,
                    request.min_ability,
                    request.preferred_age_min,
                    request.preferred_age_max,
                    request.budget_allocation,
                );
                assignment.horizon = request.horizon();
                assignment.duty = request.duty;
                assignment.reason = Some(request.reason.clone());
                assignment.priority = request.priority.clone();
                assignment.urgency = request.urgency;
                assignment.internal_cover = request.internal_cover;

                actions.push(ScoutAssignmentAction {
                    club_id: club.id,
                    assignment,
                    request_id: request.id,
                });
            }
        }

        let seeded_clubs = Self::stage_scout_assignments(country, actions);

        // After fresh assignments exist, seed any matching shadow reports
        // into the active window — saves clubs from cold-starting each window.
        Self::seed_shadow_reports(country, world, market_map, date, seeded_clubs);
    }

    fn close_superseded_assignments(plan: &mut ClubTransferPlan) {
        for assignment in plan
            .scouting_assignments
            .iter_mut()
            .filter(|a| !a.completed)
        {
            if let Some(request) = plan
                .transfer_requests
                .iter()
                .find(|r| r.id == assignment.transfer_request_id)
                && (matches!(
                    request.status,
                    TransferRequestStatus::Abandoned | TransferRequestStatus::Fulfilled
                ) || ScoutingJob::requested(request) != ScoutingJob::assigned(assignment))
            {
                assignment.completed = true;
            }
        }
    }

    fn close_covered_requests(club: &mut Club, date: NaiveDate) {
        use crate::transfers::pipeline::RecruitmentHorizon;
        let Some(team) = club.teams.main() else {
            return;
        };
        let coach = team.staffs.head_coach();
        let profile = CoachProfile::from_staff(coach);
        let observer = FootballObserver::Staff {
            profile: &profile,
            club: Some(club.id),
            team: Some(team.id),
        };
        let plan = &mut club.transfer_plan;
        for request in &mut plan.transfer_requests {
            if request.horizon() != RecruitmentHorizon::Immediate
                || !matches!(
                    request.status,
                    TransferRequestStatus::Pending
                        | TransferRequestStatus::ScoutingActive
                        | TransferRequestStatus::Shortlisted
                )
            {
                continue;
            }
            let Some(internal) = request.internal_cover.and_then(|id| team.players.find(id)) else {
                continue;
            };
            if internal.player_attributes.is_injured
                || !coach
                    .squad_plan
                    .entry(internal.id)
                    .is_some_and(|p| p.place == 0 && p.shirt == Some(request.position))
            {
                continue;
            }
            let show =
                RoleAssessment::read(internal, request.position, request.duty, observer, date);
            let earned = show
                .for_shirt()
                .is_some_and(|r| r.confidence >= 0.35 && r.level >= f32::from(request.min_ability));
            let covered = team.players.iter().any(|p| {
                p.id != internal.id
                    && !p.player_attributes.is_injured
                    && coach
                        .squad_plan
                        .entry(p.id)
                        .is_some_and(|e| e.shirt == Some(request.position) && e.place > 0)
            });
            if earned && covered {
                request.status = TransferRequestStatus::Fulfilled;
                for assignment in plan
                    .scouting_assignments
                    .iter_mut()
                    .filter(|a| a.transfer_request_id == request.id)
                {
                    assignment.completed = true;
                }
            }
        }
    }

    /// The requests still waiting for a scout.
    ///
    /// Only assignments still doing work reserve their request. A completed
    /// one has filed its report and stopped scouting, so counting it as
    /// "covered" is what stranded requests: an assignment closes after its
    /// FIRST report, and if that report produced no shortlist the request sat
    /// in `ScoutingActive` with a dead assignment attached and no way to earn
    /// another — the club had an open need nobody was looking for.
    fn assignable_scout_requests(plan: &ClubTransferPlan) -> Vec<&TransferRequest> {
        let assigned_request_ids: Vec<u32> = plan
            .scouting_assignments
            .iter()
            .filter(|a| !a.completed)
            .map(|a| a.transfer_request_id)
            .collect();

        let shortlisted_request_ids: Vec<u32> = plan
            .shortlists
            .iter()
            .map(|s| s.transfer_request_id)
            .collect();

        plan.transfer_requests
            .iter()
            .filter(|r| {
                // A request whose scouting round produced nothing is
                // re-scouted; one that already has a shortlist to work
                // through is not.
                matches!(
                    r.status,
                    TransferRequestStatus::Pending | TransferRequestStatus::ScoutingActive
                ) && !assigned_request_ids.contains(&r.id)
                    && !shortlisted_request_ids.contains(&r.id)
                    // Emergency depth requests are free-agent-only:
                    // zero budget, no scouting intent. Assigning a
                    // scout would pull them into the paid pipeline.
                    && !r.is_emergency_free_agent_depth()
            })
            .collect()
    }

    fn sort_scout_requests(requests: &mut [&TransferRequest]) {
        requests.sort_by(|a, b| {
            let priority_order = |p: &TransferNeedPriority| match p {
                TransferNeedPriority::Critical => 0,
                TransferNeedPriority::Important => 1,
                TransferNeedPriority::Optional => 2,
            };
            priority_order(&a.priority)
                .cmp(&priority_order(&b.priority))
                .then_with(|| b.urgency.total_cmp(&a.urgency))
        });
    }

    /// Pass 2 of [`Self::assign_scouts`] — write the staged assignments onto
    /// each club's plan and return the clubs that received one.
    fn stage_scout_assignments(
        country: &mut Country,
        actions: Vec<ScoutAssignmentAction>,
    ) -> Vec<u32> {
        let mut seeded_clubs: Vec<u32> = Vec::new();
        for action in actions {
            if let Some(club) = country.clubs.iter_mut().find(|c| c.id == action.club_id) {
                let plan = &mut club.transfer_plan;

                if let Some(req) = plan
                    .transfer_requests
                    .iter_mut()
                    .find(|r| r.id == action.request_id)
                {
                    req.status = TransferRequestStatus::ScoutingActive;
                }

                plan.next_assignment_id = action.assignment.id + 1;
                plan.scouting_assignments.push(action.assignment);
                if !seeded_clubs.contains(&club.id) {
                    seeded_clubs.push(club.id);
                }
            }
        }
        seeded_clubs
    }

    /// Seed any matching shadow reports into the active window. A report is
    /// read again first: a man who has since moved out of the club's standing
    /// seeds nothing.
    fn seed_shadow_reports(
        country: &mut Country,
        world: WorldPool<'_>,
        market_map: &MarketMap,
        date: NaiveDate,
        seeded_clubs: Vec<u32>,
    ) {
        for club_id in seeded_clubs {
            let Some(index) = country.clubs.iter().position(|c| c.id == club_id) else {
                continue;
            };
            let keeps: FxHashSet<u32> = {
                let club = &country.clubs[index];
                let suitor = Suitor::of(country, club, date);
                club.transfer_plan
                    .shadow_reports
                    .iter()
                    .map(|s| s.report.player_id)
                    .filter(|player_id| {
                        world.find(*player_id).is_some_and(|summary| {
                            TransferMovePlausibility::read(
                                &suitor,
                                summary,
                                MoveTerms::purchase(true).when_available(summary),
                                market_map,
                            )
                            .reaches(PursuitAction::KeepFile.needs())
                        })
                    })
                    .collect()
            };
            country.clubs[index]
                .transfer_plan
                .seed_active_reports_from_shadow(|player_id| keeps.contains(&player_id));
        }
    }

    // ============================================================
    // Step 3.5: Assign Scouts to Youth/Reserve Matches
    // ============================================================

    pub fn assign_scouts_to_matches(country: &mut Country, current_date: NaiveDate) {
        let actions = Self::match_assignment_actions(country, current_date);
        Self::apply_match_assignments(country, actions);
        debug!("assign_scouts_to_matches: completed scout-to-match assignments");
    }

    /// Pass 1 — immutable reads: which scouts should watch which youth or
    /// reserve side.
    fn match_assignment_actions(
        country: &Country,
        current_date: NaiveDate,
    ) -> Vec<MatchScoutAssignmentAction> {
        let mut actions: Vec<MatchScoutAssignmentAction> = Vec::new();

        for club in &country.clubs {
            let plan = &club.transfer_plan;
            if !plan.initialized {
                continue;
            }

            // Get active scouting assignments to know what positions/ages we're looking for
            let active_assignments: Vec<&ScoutingAssignment> = plan
                .scouting_assignments
                .iter()
                .filter(|a| !a.completed)
                .collect();

            if active_assignments.is_empty() {
                continue;
            }

            let Some(team) = club.first_team() else {
                continue;
            };
            let resolved = team.staffs.resolve_for_transfers();
            if resolved.scouts.is_empty() {
                continue;
            }

            let available_scouts =
                Self::available_match_scouts(plan, current_date, &resolved.scouts);
            if available_scouts.is_empty() {
                continue;
            }

            let max_assignments = available_scouts.len().min(
                ScoutingConfig::default()
                    .assignment
                    .max_match_assignments_per_club,
            );

            let team_scores =
                Self::scored_youth_teams(country, club, current_date, &active_assignments);

            // Assign scouts to the best-scoring teams
            let assignments_to_make = team_scores.len().min(max_assignments);
            for i in 0..assignments_to_make {
                let (target_team_id, target_club_id, _, _) = team_scores[i];
                let scout_id = available_scouts[i];

                // Link to relevant scouting assignment IDs
                let linked_ids: Vec<u32> = active_assignments.iter().map(|a| a.id).collect();

                actions.push(MatchScoutAssignmentAction {
                    club_id: club.id,
                    assignment: ScoutMatchAssignment {
                        scout_staff_id: scout_id,
                        target_team_id,
                        target_club_id,
                        linked_assignment_ids: linked_ids,
                        last_attended: None,
                    },
                });
            }
        }

        actions
    }

    /// Scouts not already watching a match side within the last week.
    fn available_match_scouts(
        plan: &ClubTransferPlan,
        current_date: NaiveDate,
        scouts: &[&Staff],
    ) -> Vec<u32> {
        // Don't re-assign scouts already watching a team
        let already_assigned_scout_ids: Vec<u32> = plan
            .scout_match_assignments
            .iter()
            .filter(|a| {
                a.last_attended
                    .map(|d| (current_date - d).num_days() < 7)
                    .unwrap_or(false)
            })
            .map(|a| a.scout_staff_id)
            .collect();

        scouts
            .iter()
            .map(|s| s.id)
            .filter(|id| !already_assigned_scout_ids.contains(id))
            .collect()
    }

    /// Score each youth/reserve team from other clubs by how many matching
    /// players it has, and order the worthwhile ones.
    fn scored_youth_teams(
        country: &Country,
        club: &Club,
        current_date: NaiveDate,
        active_assignments: &[&ScoutingAssignment],
    ) -> Vec<(u32, u32, u32, usize)> {
        let plan = &club.transfer_plan;
        // (team_id, club_id, tiebreak, score)
        let mut team_scores: Vec<(u32, u32, u32, usize)> = Vec::new();

        for other_club in &country.clubs {
            if other_club.id == club.id {
                continue;
            }

            for team in other_club.teams.iter() {
                // Only consider non-Main teams
                if matches!(team.team_type, TeamType::Main) {
                    continue;
                }

                // Skip teams already being watched (within 7 days)
                let already_watching = plan.scout_match_assignments.iter().any(|a| {
                    a.target_team_id == team.id
                        && a.last_attended
                            .map(|d| (current_date - d).num_days() < 7)
                            .unwrap_or(false)
                });
                if already_watching {
                    continue;
                }

                // Score: count how many players match any active scouting assignment criteria
                let mut score = 0usize;
                for player in &team.players.players {
                    let player_pos_group = player.position().position_group();
                    let player_age = player.age(current_date);

                    for assignment in active_assignments {
                        let target_group = assignment.target_position.position_group();
                        if player_pos_group == target_group {
                            score +=
                                (100.0 * assignment.age_preference(player_age)).round() as usize;
                            break;
                        }
                    }
                }

                if score > 0 {
                    team_scores.push((team.id, other_club.id, 0, score));
                }
            }
        }

        // Sort by score descending. The score is a small integer, so ties
        // are the common case — and a stable sort resolved every one of
        // them by club registration order, sending the scouts to the same
        // fixtures week after week. A per-pass tiebreak, drawn once per row
        // so the comparator stays a valid total order, rotates which of the
        // equally-worthwhile matches actually get watched.
        for row in team_scores.iter_mut() {
            row.2 = IntegerUtils::random(0, 10_000) as u32;
        }
        team_scores.sort_by(|a, b| b.3.cmp(&a.3).then(b.2.cmp(&a.2)));
        team_scores
    }

    /// Pass 2 — apply assignments, updating an existing watch of the same
    /// team rather than duplicating it.
    fn apply_match_assignments(country: &mut Country, actions: Vec<MatchScoutAssignmentAction>) {
        for action in actions {
            if let Some(club) = country.clubs.iter_mut().find(|c| c.id == action.club_id) {
                // Check if we already have an assignment for this team, update it
                if let Some(existing) =
                    club.transfer_plan
                        .scout_match_assignments
                        .iter_mut()
                        .find(|a| {
                            a.target_team_id == action.assignment.target_team_id
                                && a.scout_staff_id == action.assignment.scout_staff_id
                        })
                {
                    existing.linked_assignment_ids = action.assignment.linked_assignment_ids;
                } else {
                    club.transfer_plan
                        .scout_match_assignments
                        .push(action.assignment);
                }
            }
        }
    }

    // ============================================================
    // Step 3.75: Process Match-Day Scouting Observations
    // ============================================================

    pub fn process_match_scouting(country: &mut Country, current_date: NaiveDate) {
        let staged = Self::observe_matches(country, current_date);
        Self::apply_match_scouting(country, current_date, staged);
        debug!("process_match_scouting: completed match-day observations");
    }

    /// Pass 1 — what the scouts actually saw. Read-only.
    fn observe_matches(country: &Country, current_date: NaiveDate) -> MatchScoutingStaged {
        let mut staged = MatchScoutingStaged {
            observations: Vec::new(),
            reports: Vec::new(),
            attended_updates: Vec::new(),
            staff_events: Vec::new(),
            monitoring_updates: Vec::new(),
            press_visits: Vec::new(),
        };

        // Pass 1: Immutable reads
        for club in &country.clubs {
            let plan = &club.transfer_plan;
            // Read once per club, and only for a club whose scout actually
            // saw a match today.
            let mut suitor: Option<Suitor<'_>> = None;

            let mut attended: FxHashSet<_> = plan
                .scout_match_assignments
                .iter()
                .filter(|a| a.last_attended == Some(current_date))
                .map(|a| a.scout_staff_id)
                .collect();
            for match_assignment in &plan.scout_match_assignments {
                if match_assignment.last_attended == Some(current_date)
                    || CareerComparison::enabled()
                        && attended.contains(&match_assignment.scout_staff_id)
                {
                    continue;
                }
                // Find the target club + team. The selling club's market
                // context drives the estimated_value attached to the
                // scouting report (a player at Real Madrid is worth more
                // than the same skill set at a Maltese club).
                let target_club = country
                    .clubs
                    .iter()
                    .find(|c| c.id == match_assignment.target_club_id);
                let target_team =
                    target_club.and_then(|c| c.teams.find(match_assignment.target_team_id));

                let (target_club, target_team) = match (target_club, target_team) {
                    (Some(c), Some(t)) => (c, t),
                    _ => continue,
                };

                // Check if this team played today
                let Some(fixture) = target_team
                    .match_history
                    .items()
                    .last()
                    .filter(|fixture| fixture.date.date() == current_date)
                else {
                    continue;
                };

                let profile = club
                    .teams
                    .iter()
                    .find_map(|team| team.staffs.find(match_assignment.scout_staff_id))
                    .map(CoachProfile::from_staff)
                    .unwrap_or_else(|| CoachProfile {
                        coach_seed: match_assignment.scout_staff_id,
                        ..CoachProfile::neutral()
                    });

                // Mark attendance
                staged.attended_updates.push((
                    club.id,
                    match_assignment.target_team_id,
                    match_assignment.scout_staff_id,
                    current_date,
                ));
                staged.staff_events.push((
                    club.id,
                    match_assignment.scout_staff_id,
                    StaffEventType::MatchObserved,
                ));

                let suitor: &Suitor<'_> =
                    suitor.get_or_insert_with(|| Suitor::of(country, club, current_date));

                attended.insert(match_assignment.scout_staff_id);
                let watch = MatchWatch {
                    assignment: match_assignment,
                    target_club,
                    target_team,
                    fixture,
                    scout_name: MatchWatch::scout_name(club, match_assignment.scout_staff_id),
                    profile,
                    suitor,
                    target_ctx: SummaryClubContext::of(country, target_club, current_date, false),
                };
                Self::observe_target_team(country, club, &watch, current_date, &mut staged);
                if let Some(other) = watch.opponents(country, current_date) {
                    Self::observe_target_team(country, club, &other, current_date, &mut staged);
                }
            }
        }

        staged
    }

    /// File the relevant performances from the team this scout attended.
    fn observe_target_team(
        country: &Country,
        club: &Club,
        watch: &MatchWatch<'_>,
        current_date: NaiveDate,
        staged: &mut MatchScoutingStaged,
    ) {
        let side = watch.target_team;
        for player in side
            .players
            .iter()
            .filter(|p| watch.fixture.took_the_field(p.id))
        {
            Self::observe_player(country, club, watch, player, current_date, staged);
        }
        if CareerComparison::enabled() {
            for guest in watch.target_club.teams.guests_in(side.id, watch.fixture) {
                Self::observe_player(country, club, watch, guest, current_date, staged);
            }
        }
    }

    /// One player, as this scout read him tonight.
    fn observe_player(
        country: &Country,
        club: &Club,
        watch: &MatchWatch<'_>,
        player: &Player,
        current_date: NaiveDate,
        staged: &mut MatchScoutingStaged,
    ) {
        let plan = &club.transfer_plan;
        let target_club = watch.target_club;
        let target_team = watch.target_team;
        if club.id == target_club.id || player.parent_club_id() == Some(club.id) {
            return;
        }
        let assignments = || {
            plan.scouting_assignments
                .iter()
                .filter(|a| watch.supports(plan, a, player))
        };
        if assignments().next().is_none() {
            return;
        }

        // A scout at the match sees everyone; the club opens a file only on
        // a man the gate lets it watch. One country, so no geography.
        let summary = PlayerSummaryBuilder::build(
            country,
            target_club,
            &watch.target_ctx,
            target_team,
            player,
            current_date,
        );

        let Some(mut evidence) = RecruitmentObservation::from_fixture(
            player,
            &watch.fixture.match_id,
            target_team.id,
            current_date,
        ) else {
            return;
        };
        // Fixture ID, date and fielding team were matched above. Use the
        // actual lineup's opponent even for older imported appearance records.
        if watch.fixture.rival_team_id != 0 {
            Arc::make_mut(&mut evidence.example.context).opponent_team_id =
                Some(watch.fixture.rival_team_id);
        }
        let mut published = false;
        for assignment in assignments() {
            if staged.seen(
                club.id,
                assignment.id,
                player.id,
                watch.assignment.scout_staff_id,
            ) {
                continue;
            }
            let job = ScoutingJob::assigned(assignment);
            let assessment = TransferMovePlausibility::read(
                watch.suitor,
                &summary,
                job.terms(&summary),
                &MarketMap::default(),
            );
            if !published && assessment.reaches(PursuitAction::KeepFile.needs()) {
                staged
                    .press_visits
                    .extend(watch.press_visit(country, club, player));
                published = true;
            }
            let fixture = RoleAssessment::fixture(
                player.id,
                &evidence.example,
                assignment.target_position,
                assignment.duty,
                FootballObserver::External(&watch.profile),
                current_date,
            );
            let role = summary
                .role(assignment.target_position, assignment.duty)
                .observed_by(FootballObserver::External(&watch.profile), player.id);
            Self::record_observation(
                club,
                watch,
                &PlayerSeen {
                    fixture: fixture.for_shirt(),
                    player,
                    assignment,
                    evidence: evidence.clone(),
                    estimated_value: summary.estimated_value,
                    role,
                    reading: FileReading::of(&assessment, current_date),
                },
                current_date,
                staged,
            );
        }
    }

    /// File the scout’s judgement of this fixture and the outlook from dated performances.
    fn record_observation(
        club: &Club,
        watch: &MatchWatch<'_>,
        seen: &PlayerSeen<'_>,
        current_date: NaiveDate,
        staged: &mut MatchScoutingStaged,
    ) {
        let config = ScoutingConfig::default();
        let player = seen.player;
        let assignment = seen.assignment;
        let prior = assignment
            .observations
            .iter()
            .find(|o| o.player_id == player.id);
        let assessed_ability = seen.role.for_shirt().map_or(0, |r| r.level.round() as u8);
        let projection = seen.role.projection();
        let assessed_potential = projection.map_or(0, |r| r.level.round() as u8);
        let fresh = prior.is_none_or(|o| {
            !o.fixtures
                .iter()
                .any(|f| f.evidence.same_fixture(&seen.evidence))
        });
        let final_obs_count = prior.map_or(0, |o| o.fixtures.len()) + usize::from(fresh);
        let confidence = PlayerObservation::after(prior, &seen.evidence);
        let match_rating = seen
            .evidence
            .example
            .performance
            .and_then(|line| line.rating);
        let recommendation = Self::match_recommendation(
            &config,
            assignment,
            match_rating,
            assessed_ability,
            assessed_potential,
            seen.role,
        );
        let report_ready = final_obs_count >= config.assignment.match_report_threshold as usize;
        let job = ScoutingJob::assigned(assignment);
        let decision = if !seen.reading.allows(PursuitAction::KeepFile)
            || player.is_on_loan() && !seen.reading.allows(job.action())
        {
            FollowUp::Pass
        } else if report_ready {
            job.assess(seen.role, confidence)
                .with_verdict(&recommendation)
        } else {
            job.follow_up(seen.role).with_verdict(&recommendation)
        };
        staged.observations.push(MatchScoutingObservationResult {
            role: seen.role,
            fixture: seen.fixture,
            passed: decision == FollowUp::Pass,
            club_id: club.id,
            assignment_id: assignment.id,
            player_id: player.id,
            assessed_ability,
            assessed_potential,
            evidence: seen.evidence.clone(),
            scout: watch.assignment.scout_staff_id,
        });
        if decision != FollowUp::Pass {
            Self::file_match_finding(
                club,
                watch,
                seen,
                current_date,
                MatchFinding {
                    decision,
                    assessed_ability,
                    assessed_potential,
                    confidence,
                    recommendation,
                    report_ready,
                },
                staged,
            );
        }
    }

    /// Match rating influences recommendation tier: a hot match boosts a
    /// borderline player into StrongBuy territory, a poor match drops them.
    fn match_recommendation(
        config: &ScoutingConfig,
        assignment: &ScoutingAssignment,
        match_rating: Option<f32>,
        assessed_ability: u8,
        assessed_potential: u8,
        role: RoleAssessment,
    ) -> ScoutingRecommendation {
        let expected = assignment.horizon.assess(role).round() as i16;
        let rec_cfg = &config.recommendation;
        let rating_boost = match_rating.is_some_and(|r| r > rec_cfg.match_rating_good);
        let rating_penalty = match_rating.is_some_and(|r| r < rec_cfg.match_rating_poor_max);

        if rating_penalty {
            if expected >= i16::from(assignment.min_ability) {
                ScoutingRecommendation::Consider
            } else {
                ScoutingRecommendation::Pass
            }
        } else if rating_boost
            && assignment.horizon == RecruitmentHorizon::Development
            && role.supported_growth() >= 1.0
            && expected >= assignment.min_ability as i16 + rec_cfg.stats_tier1_bonus
            && assessed_potential > assessed_ability
        {
            ScoutingRecommendation::StrongBuy
        } else {
            // Fall through to the standard recommendation tiers,
            // bypassing the youth/stats bonuses (they would
            // double-count the match-rating influence above).
            config.for_brief(assignment, expected, assessed_ability, assessed_potential)
        }
    }

    /// File the supported match finding and any completed report for this job.
    fn file_match_finding(
        club: &Club,
        watch: &MatchWatch<'_>,
        seen: &PlayerSeen<'_>,
        current_date: NaiveDate,
        finding: MatchFinding,
        staged: &mut MatchScoutingStaged,
    ) {
        let match_assignment = watch.assignment;
        let player = seen.player;
        let assignment = seen.assignment;

        let estimated_value = seen.estimated_value;

        let player_age = player.age(current_date);
        let (contract_months, _) = player
            .contract
            .as_ref()
            .map(|c| {
                let days = (c.expiration - current_date).num_days().max(0);
                ((days / 30).min(i16::MAX as i64) as i16, c.salary)
            })
            .unwrap_or((0, 0));
        let risk_flags = ScoutJudgement::evaluate_risk_flags(
            player.player_attributes.is_injured,
            None,
            player_age,
            contract_months,
            player.player_attributes.world_reputation,
            ClubView::club_world_reputation(club),
        );
        let role_fit = assignment.role_fit(seen.role);

        let mut basis = ReportBasis::for_assignment(
            assignment,
            Some(match_assignment.scout_staff_id),
            current_date,
            Some(seen.evidence.clone()),
            true,
            seen.role,
        );
        basis.fixture = seen.fixture;
        if let FollowUp::Watch(question) = finding.decision {
            basis.question = Some(question);
        }
        staged.monitoring_updates.push(MonitoringUpdate {
            basis: Some((basis.clone(), seen.role)),
            evidence: Some(seen.evidence.clone()),
            club_id: club.id,
            reading: seen.reading,
            seen: FileObservation {
                scout_staff_id: match_assignment.scout_staff_id,
                player_id: player.id,
                source: ScoutMonitoringSource::MatchStandout,
                transfer_request_id: Some(assignment.transfer_request_id),
                origin_assignment_id: Some(assignment.id),
                region: None,
                assessed_ability: finding.assessed_ability,
                assessed_potential: finding.assessed_potential,
                confidence: finding.confidence,
                role_fit,
                estimated_value,
                risk_flags: risk_flags.clone(),
                is_match: true,
            },
        });

        if finding.report_ready && finding.decision == FollowUp::Report {
            staged.reports.push(ScoutingReportResult {
                club_id: club.id,
                report: DetailedScoutingReport {
                    basis: Some(basis),
                    player_id: player.id,
                    assignment_id: assignment.id,
                    assessed_ability: finding.assessed_ability,
                    assessed_potential: finding.assessed_potential,
                    confidence: finding.confidence,
                    estimated_value,
                    recommendation: finding.recommendation,
                    role_fit,
                    risk_flags,
                },
                assignment_id: assignment.id,
            });
        }
    }

    /// Pass 2 — write what they saw onto the clubs, the staff and the books.
    fn apply_match_scouting(
        country: &mut Country,
        current_date: NaiveDate,
        staged: MatchScoutingStaged,
    ) {
        let MatchScoutingStaged {
            observations,
            reports,
            attended_updates,
            staff_events,
            monitoring_updates,
            press_visits,
        } = staged;
        country.scout_visits.record(current_date, press_visits);
        // Pass 2: Apply observations, reports, and attendance updates
        for obs in observations {
            if let Some(club) = country.clubs.iter_mut().find(|c| c.id == obs.club_id)
                && let Some(assignment) = club
                    .transfer_plan
                    .scouting_assignments
                    .iter_mut()
                    .find(|a| a.id == obs.assignment_id)
            {
                let job = ScoutingJob::assigned(assignment);
                let request = assignment.transfer_request_id;
                if !assignment.has_observation_for(obs.player_id) {
                    let mut first = PlayerObservation::new(
                        obs.player_id,
                        obs.assessed_ability,
                        obs.assessed_potential,
                        current_date,
                    );
                    first.observation_count = 0;
                    assignment.observations.push(first);
                }
                if let Some(existing) = assignment.find_observation_mut(obs.player_id) {
                    existing.last_screen = Some((job, Some(current_date)));
                    existing.passed = obs.passed;
                    existing.file_view(
                        obs.evidence,
                        obs.scout,
                        obs.role,
                        obs.fixture,
                        current_date,
                    );
                }
                if obs.passed {
                    let live = country
                        .transfer_market
                        .has_active_negotiation_for(obs.player_id, club.id);
                    club.transfer_plan
                        .pass_on_scout_file(obs.player_id, obs.scout, request, live);
                }
            }
        }

        for report in reports {
            if let Some(club) = country.clubs.iter_mut().find(|c| c.id == report.club_id) {
                report.apply(club);
            }
        }

        // Update last_attended dates
        for (club_id, team_id, scout, date) in attended_updates {
            if let Some(club) = country.clubs.iter_mut().find(|c| c.id == club_id)
                && let Some(match_assign) = club
                    .transfer_plan
                    .scout_match_assignments
                    .iter_mut()
                    .find(|a| a.target_team_id == team_id && a.scout_staff_id == scout)
            {
                match_assign.last_attended = Some(date);
            }
        }

        // Apply monitoring updates — match-context scouting.
        for update in monitoring_updates {
            if let Some(club) = country.clubs.iter_mut().find(|c| c.id == update.club_id) {
                club.transfer_plan.file_scout_observation(
                    update.reading,
                    update.seen,
                    update.evidence,
                    current_date,
                    update.basis,
                );
            }
        }

        // Push staff events for scouts
        for (club_id, staff_id, event_type) in staff_events {
            if let Some(staff) = country
                .club_mut(club_id)
                .and_then(|c| c.teams.staff_mut(staff_id))
            {
                staff.add_event(event_type);
            }
        }
    }

    // ============================================================
    // Step 4: Scouting Observations
    // ============================================================

    /// Collect player summaries from a country for cross-country scouting.
    /// `stage_parent_loan` stages each parent's view of lending him, which
    /// only the foreign loan scan reads off the world pool.
    pub fn collect_player_pool(
        country: &Country,
        date: NaiveDate,
        stage_parent_loan: bool,
    ) -> Vec<PlayerSummary> {
        // Capture the mode before Rayon dispatch so fixture-local controls
        // and full-world controls use exactly the same population.
        let include_loans = CareerComparison::enabled();
        // Per club, in parallel. Every summary is built from that club's own
        // roster plus country-constant facts, so the clubs are disjoint, and
        // the ordered flatten leaves the pool in exactly the sequence the
        // serial walk produced — the scouting partitions and the data
        // pre-filter's sort both read that order. This is the country's
        // domestic pool AND, once per country, its slice of the world pool.
        country
            .clubs
            .par_iter()
            .map(|club| {
                let mut players = Vec::new();
                let ctx = SummaryClubContext::of(country, club, date, stage_parent_loan);
                for (team, player) in club.teams.players_by_side() {
                    if !include_loans && player.is_on_loan() {
                        continue;
                    }
                    players.push(PlayerSummaryBuilder::build(
                        country, club, &ctx, team, player, date,
                    ));
                }
                players
            })
            .collect::<Vec<Vec<PlayerSummary>>>()
            .into_iter()
            .flatten()
            .collect()
    }

    /// Regions a club's scouting NETWORK can spot talent in, widening
    /// CONTINUOUSLY with reputation — there is no hard tier cutoff. Every club
    /// knows its own backyard; as a club grows it extends its net outward along
    /// its real transfer corridors (ordered by historical flow weight), and the
    /// world's giants reach across the entire globe. Breadth is
    /// `overall_score`-proportional (0..1 → a fraction of all regions), so a club
    /// that climbs the reputation ladder gains reach smoothly rather than
    /// flipping on at an arbitrary "Elite" line. Returned home-outward, so the
    /// caller can read it as "the regions this club reaches, nearest first".
    pub(super) fn reputation_scout_regions(
        home: ScoutingRegion,
        overall_score: f32,
    ) -> Vec<ScoutingRegion> {
        // Home-outward ordering: own region, then trade corridors (authored
        // highest-weight-first), then any region off the corridor map.
        let mut ordered: Vec<ScoutingRegion> = Vec::with_capacity(ScoutingRegion::all().len());
        ordered.push(home);
        for (region, _weight) in home.transfer_corridors() {
            if !ordered.contains(region) {
                ordered.push(*region);
            }
        }
        for region in ScoutingRegion::all() {
            if !ordered.contains(region) {
                ordered.push(*region);
            }
        }
        // Reputation sets how deep into that ordering the club reaches — and a
        // big club's scouting punches ABOVE its raw reputation share (it invests
        // in a global network), saturating at full world coverage. So the top
        // tiers (Continental and up) reach most or all of the world while smaller
        // clubs stay near home: with the boost, a club is global once its
        // overall_score clears ~0.77 (high-Continental / Elite). A minnow still
        // gets only its backyard.
        const REACH_BOOST: f32 = 1.3;
        let total = ordered.len() as f32;
        let reach_fraction = (overall_score.clamp(0.0, 1.0) * REACH_BOOST).min(1.0);
        let budget = (reach_fraction * total).round() as usize;
        ordered.truncate(budget.max(1)); // always at least the home backyard
        ordered
    }

    pub fn process_scouting(
        country: &mut Country,
        foreign_players: ForeignPool<'_>,
        date: NaiveDate,
        market_map: &MarketMap,
    ) {
        if !country.clubs.iter().any(|club| {
            club.transfer_plan
                .scouting_assignments
                .iter()
                .any(|job| !job.completed)
        }) {
            return;
        }
        // Single source of truth for observation/error/recommendation/risk-flag tuning.
        let config = ScoutingConfig::default();
        // Scoring-chart + recent-award lookup, built once so the data
        // pre-filter can fold each candidate's breakout score into its rank.
        let performance_lookup = PerformanceProfiler::stage("scout_performance_lookup", 4, || {
            LeaguePerformanceLookup::build(country)
        });

        // Reuse collect_player_pool for the domestic pool — the body of this
        // loop used to be a copy-paste of that function, doubling the work
        // that already runs once per country to build the shared foreign
        // pool. Now it runs once.
        let all_players: Vec<PlayerSummary> =
            PerformanceProfiler::stage("scout_domestic_pool", 4, || {
                Self::collect_player_pool(&*country, date, false)
            });

        // Partition both candidate pools by position group ONCE per country.
        // Every assignment scans only its own group's slice — the other
        // three groups were rejected by `player_filter`'s position check
        // anyway, but each assignment used to pay a full-pool walk (clubs ×
        // assignments × world pool) to find that out. Relative order inside
        // a group is preserved, so the filtered candidate sequences — and
        // everything downstream (data-prefilter sort, observation picks) —
        // are identical to the unpartitioned scan.
        // A player is filed under EVERY group he can play, not just the one
        // his primary label falls in. More than half a senior population is
        // multi-position at identical competence, so that label is an
        // arbitrary pick among equals — bucketing on it alone meant a
        // striker whose record happened to list a wing first sat in the
        // midfield bucket and no club searching for a centre-forward ever
        // walked past him. Same relative order inside each bucket, so the
        // filtered sequences (and the data-prefilter sort that reads them)
        // stay deterministic.
        let partition = PerformanceProfiler::stage_scope("scout_partition_pools", 4);
        let candidates = CandidatePool::new(all_players.iter(), foreign_players.iter());

        // Pass 1 (PARALLEL): each club's scan is read-only — over the
        // shared pools, the country, and its own plan — and stages its
        // results on a per-club struct, so the clubs fan out across the
        // rayon pool instead of running head-to-tail inside the
        // country's serial tail. Merging in club order below keeps the
        // applied sequence identical to the old single-threaded scan;
        // the RNG draws come from the executing worker's thread-seeded
        // stream, the same order-of-execution dependence the world tick
        // already has at country granularity.
        drop(partition);

        let scan = PerformanceProfiler::stage_scope("scout_club_scan", 4);
        let country_ref: &Country = country;
        let staged_per_club: Vec<ClubScoutingStaged> = country_ref
            .clubs
            .par_iter()
            .map(|club| {
                Self::scout_club_assignments(
                    country_ref,
                    club,
                    &candidates,
                    &performance_lookup,
                    &config,
                    date,
                    market_map,
                )
            })
            .collect();

        drop(scan);

        let apply = PerformanceProfiler::stage_scope("scout_apply", 4);
        // The only cross-club effect: the `Wnt` / `Sct` badge lands on the
        // TARGET, who plays for somebody else. Everything else a club
        // staged is about that club, so it stays with it for the parallel
        // apply below. Membership set instead of `Vec::contains` — the
        // dedup was quadratic in the day's target count.
        let mut seen_targets: FxHashSet<(u32, u32)> = FxHashSet::default();
        let mut wanted_targets: Vec<(u32, u32)> = Vec::new();
        for staged in &staged_per_club {
            for target in &staged.wanted_targets {
                if seen_targets.insert(*target) {
                    wanted_targets.push(*target);
                }
            }
        }

        Self::apply_scouting_results(country, staged_per_club, wanted_targets, date);
        drop(apply);
    }

    /// One club's scouting scan — pass 1 of [`Self::process_scouting`],
    /// hoisted per club so the scan parallelizes. Strictly read-only:
    /// every mutation is staged on the returned [`ClubScoutingStaged`].
    #[allow(clippy::too_many_arguments)]
    fn scout_club_assignments(
        country: &Country,
        club: &Club,
        candidates: &CandidatePool<'_>,
        performance_lookup: &LeaguePerformanceLookup,
        config: &ScoutingConfig,
        date: NaiveDate,
        market_map: &MarketMap,
    ) -> ClubScoutingStaged {
        if club
            .transfer_plan
            .scouting_assignments
            .iter()
            .all(|job| job.completed)
        {
            return ClubScoutingStaged::default();
        }
        ClubScan::new(country, club, performance_lookup, config, date, market_map).run(candidates)
    }

    /// Pass 2 of [`Self::process_scouting`] — apply the merged staged
    /// results against the mutable country.
    #[allow(clippy::too_many_arguments)]
    /// Pass 2 of [`Self::process_scouting`] — commit the staged scan.
    ///
    /// Every event a club staged is about that club (its assignments, its
    /// scouts and their reports), so the commit fans back out across
    /// `clubs.par_iter_mut()` zipped with the staged results. It used to be
    /// six flat vectors drained through `country.clubs.iter_mut().find(id)`,
    /// which is a club scan per event — on a deep pyramid that scan, not the
    /// scouting itself, was the pass.
    ///
    /// The `Wnt` / `Sct` badges are the exception: they land on the target,
    /// who plays for another club. They used to walk every club, team and
    /// player in the country PER TARGET (twice — once more inside
    /// `local_interest_signal`); now the beats are resolved in one parallel
    /// read pass and stamped in one parallel walk.
    fn apply_scouting_results(
        country: &mut Country,
        staged_per_club: Vec<ClubScoutingStaged>,
        wanted_targets: Vec<(u32, u32)>,
        date: NaiveDate,
    ) {
        // Resolve the interest beats before the mutable pass — each one
        // reads the whole country to find the target and his club.
        let country_ref: &Country = country;
        let wanted_signals: Vec<(u32, Option<TransferInterestSignal>)> = wanted_targets
            .par_iter()
            .map(|(scout_club_id, player_id)| {
                (
                    *player_id,
                    PlayerView::local_interest_signal(
                        country_ref,
                        *scout_club_id,
                        *player_id,
                        TransferInterestStage::ScoutWatched,
                        TransferInterestSource::ScoutAttendance,
                    ),
                )
            })
            .collect();
        // Grouped by target, in the order the clubs staged them, so a
        // player watched by several clubs hears from them in the same
        // sequence the serial loop delivered.
        let mut signals_by_player: FxHashMap<u32, Vec<usize>> = FxHashMap::default();
        for (index, (player_id, _)) in wanted_signals.iter().enumerate() {
            signals_by_player.entry(*player_id).or_default().push(index);
        }

        let market = &country.transfer_market;
        country
            .clubs
            .par_iter_mut()
            .zip(staged_per_club.into_par_iter())
            .for_each(|(club, staged)| {
                Self::apply_club_scouting(club, staged, date, |player, buyer| {
                    market.has_active_negotiation_for(player, buyer)
                });
            });

        Self::stamp_scout_interest(country, &wanted_signals, &signals_by_player, date);
    }

    /// Commit one club's staged scan onto its own plan and staff.
    fn apply_club_scouting(
        club: &mut Club,
        staged: ClubScoutingStaged,
        date: NaiveDate,
        negotiating: impl Fn(u32, u32) -> bool,
    ) {
        debug_assert!(
            staged.observations.iter().all(|o| o.club_id == club.id),
            "scouting: staged results must belong to their own club"
        );

        for obs in staged.observations {
            if let Some(assignment) = club
                .transfer_plan
                .scouting_assignments
                .iter_mut()
                .find(|a| a.id == obs.assignment_id)
            {
                let job = ScoutingJob::assigned(assignment);
                let scout = assignment.scout_staff_id;
                let request = assignment.transfer_request_id;
                if obs.is_new {
                    assignment.observations.push(PlayerObservation::new(
                        obs.player_id,
                        obs.assessed_ability,
                        obs.assessed_potential,
                        date,
                    ));
                }
                if let Some(row) = assignment.find_observation_mut(obs.player_id) {
                    row.review(obs.role, date);
                    row.last_screen = Some((job, obs.latest_match));
                    row.passed = obs.passed;
                }
                if obs.passed
                    && let Some(scout) = scout
                {
                    club.transfer_plan.pass_on_scout_file(
                        obs.player_id,
                        scout,
                        request,
                        negotiating(obs.player_id, club.id),
                    );
                }
            }
        }

        for report in staged.reports {
            report.apply(club);
        }

        for update in staged.monitoring_updates {
            club.transfer_plan.file_scout_observation(
                update.reading,
                update.seen,
                update.evidence,
                date,
                update.basis,
            );
        }

        for (_club_id, staff_id, event_type) in staged.staff_events {
            if let Some(staff) = club.teams.staff_mut(staff_id) {
                staff.add_event(event_type);
            }
        }

        // A day spent watching a foreign player accrues on BOTH
        // axes: the region the older gates read, and the country,
        // which is where a scout actually builds knowledge.
        // Watching Colombians for two seasons makes a man who knows
        // Colombia, not South America.
        for (_club_id, staff_id, region, source_country) in staged.familiarity_events {
            if let Some(staff) = club.teams.staff_mut(staff_id) {
                let knowledge = &mut staff.staff_attributes.knowledge;
                knowledge.accrue_region_day(region);
                knowledge.accrue_country_day(source_country);
            }
        }
    }

    /// Newly scouted players: stamp the market badges and let the player
    /// hear about it. `Wnt` (wanted) and `Sct` (being watched) were
    /// formerly anonymous; the ScoutWatched beat goes through the
    /// structured interest funnel, whose surfacing gate keeps everyday
    /// scout attendance out of the feed unless the club gap or an
    /// emotional link (former / favourite / rival club) makes it news.
    fn stamp_scout_interest(
        country: &mut Country,
        wanted_signals: &[(u32, Option<TransferInterestSignal>)],
        signals_by_player: &FxHashMap<u32, Vec<usize>>,
        date: NaiveDate,
    ) {
        if signals_by_player.is_empty() {
            return;
        }
        country.clubs.par_iter_mut().for_each(|club| {
            for player in club.teams.players_mut() {
                let Some(indexes) = signals_by_player.get(&player.id) else {
                    continue;
                };
                if !player.statuses.has(PlayerStatusType::Wnt) {
                    player.statuses.add(date, PlayerStatusType::Wnt);
                }
                if !player.statuses.has(PlayerStatusType::Sct) {
                    player.statuses.add(date, PlayerStatusType::Sct);
                }
                for index in indexes {
                    if let Some(signal) = wanted_signals[*index].1.as_ref() {
                        player.on_transfer_interest_signal(signal);
                    }
                }
            }
        });
    }

    /// Once a week every club re-reads the files it holds on other clubs'
    /// players and closes those whose case has gone. Read in parallel, one
    /// club per worker; each club commits only its own review.
    pub fn review_files(
        country: &mut Country,
        world: WorldPool<'_>,
        market_map: &MarketMap,
        date: NaiveDate,
    ) {
        if date.weekday() != Weekday::Mon {
            return;
        }
        let country_ref: &Country = country;
        let reviews: Vec<FileReview> = country_ref
            .clubs
            .par_iter()
            .map(|club| {
                let suitor = Suitor::of(country_ref, club, date);
                club.transfer_plan.review_files(
                    &suitor,
                    world,
                    market_map,
                    |player_id| {
                        country_ref
                            .transfer_market
                            .has_active_negotiation_for(player_id, club.id)
                    },
                    date,
                )
            })
            .collect();
        country
            .clubs
            .par_iter_mut()
            .zip(reviews.into_par_iter())
            .for_each(|(club, review)| club.transfer_plan.apply_review(review));
    }

    /// Reassess archived scouting reports when a newer public performance answers the same brief.
    pub fn refresh_shadow_reports(country: &mut Country, date: NaiveDate) {
        if date.weekday() != Weekday::Mon {
            return;
        }
        let config = ScoutingConfig::default();

        let players: FxHashMap<_, _> = country
            .clubs
            .iter()
            .flat_map(|c| c.teams.iter())
            .flat_map(|t| t.players.iter())
            .map(|p| (p.id, p))
            .collect();
        let mut updates = Vec::new();
        for club in &country.clubs {
            updates.extend(Self::shadow_updates_for_club(club, &players, date, &config));
        }
        for (club_id, player_id, current, forecast, basis) in updates {
            if let Some(shadow) = country
                .clubs
                .iter_mut()
                .find(|c| c.id == club_id)
                .and_then(|c| {
                    c.transfer_plan
                        .shadow_reports
                        .iter_mut()
                        .find(|s| s.report.player_id == player_id)
                })
            {
                shadow.observed_ability = current.level.round() as u8;
                shadow.report.assessed_ability = shadow.observed_ability;
                shadow.report.assessed_potential = forecast.map_or(0, |p| p.level.round() as u8);
                shadow.report.confidence = current.confidence;
                shadow.report.basis = Some(basis);
                shadow.recorded_on = date;
            }
        }
    }

    /// One club's refreshed shadow reports: the oldest archives first, up to
    /// this week's refresh allowance, each re-read against the latest
    /// performance for its assigned shirt.
    fn shadow_updates_for_club(
        club: &Club,
        players: &FxHashMap<u32, &Player>,
        date: NaiveDate,
        config: &ScoutingConfig,
    ) -> Vec<(u32, u32, RoleReading, Option<RoleReading>, ReportBasis)> {
        let plan = &club.transfer_plan;
        let scout = club
            .teams
            .iter()
            .flat_map(|t| t.staffs.iter())
            .filter(|s| {
                s.contract.as_ref().is_some_and(|c| {
                    matches!(c.position, StaffPosition::Scout | StaffPosition::ChiefScout)
                })
            })
            .max_by_key(|s| {
                (
                    s.staff_attributes.knowledge.judging_player_ability,
                    Reverse(s.id),
                )
            });
        let profile = scout.map(CoachProfile::from_staff);
        let observer = profile
            .as_ref()
            .map_or(FootballObserver::Public, FootballObserver::External);

        let mut candidates: Vec<_> = plan
            .shadow_reports
            .iter()
            .filter(|s| s.recorded_on < date)
            .collect();
        candidates.sort_by_key(|s| (s.recorded_on, s.report.player_id));

        let mut updates = Vec::new();
        for shadow in candidates
            .into_iter()
            .take(config.shadow_refresh_count(plan.shadow_reports.len()))
        {
            let Some(&player) = players.get(&shadow.report.player_id) else {
                continue;
            };
            let assignment = plan
                .scouting_assignments
                .iter()
                .find(|a| a.id == shadow.report.assignment_id);
            let duty = assignment
                .map(|a| a.duty)
                .or_else(|| shadow.report.basis.as_ref().map(|b| b.duty))
                .unwrap_or_else(|| TacticalDuty::for_shirt(player.position(), None));
            let shirt = assignment.map_or_else(|| player.position(), |a| a.target_position);
            let Some(evidence) = Self::new_shadow_example(player, shirt, shadow.recorded_on, date)
            else {
                continue;
            };
            let read = RoleAssessment::read(player, shirt, duty, observer, date);
            let Some(current) = read.for_shirt() else {
                continue;
            };
            let forecast = read.projection();
            let basis = ReportBasis {
                current: Some(current),
                projection: forecast,
                fixture: None,
                advice: None,
                confidence: current.confidence,
                observer: scout.map(|s| s.id),
                date,
                duty,
                reason: assignment.and_then(|a| a.reason.clone()),
                evidence: Some(evidence),
                attended: false,
                question: (current.confidence < 0.30).then_some("sc_watch_minutes"),
            };
            updates.push((club.id, player.id, current, forecast, basis));
        }
        updates
    }

    /// The latest dated performance for the assigned shirt since the previous report.
    fn new_shadow_example(
        player: &Player,
        shirt: PlayerPositionType,
        since: NaiveDate,
        date: NaiveDate,
    ) -> Option<RecruitmentObservation> {
        let (at, fixture, team) = player
            .public_appearances(date)
            .filter(|row| {
                row.position
                    .is_some_and(|p| p.position_group() == shirt.position_group())
                    && row.performance.is_some()
            })
            .filter_map(|row| {
                Some((
                    row.context.date?,
                    row.context.fixture_id.as_deref()?,
                    row.context.team_id?,
                ))
            })
            .filter(|(at, _, _)| *at > since)
            .max()?;
        RecruitmentObservation::from_fixture(player, fixture, team, at)
    }

    /// Higher reputation = more likely to be discovered (media exposure, word of mouth).
    /// A player with 5000 world_rep is ~6x more likely to be picked than one with 0.
    fn pick_reputation_weighted<'a>(players: &[&'a &PlayerSummary]) -> &'a PlayerSummary {
        if players.len() <= 1 {
            return players.first().unwrap();
        }

        // Weight = base(1.0) + reputation bonus (0.0 to 5.0)
        // Uses max of world and home reputation for visibility
        let weights: Vec<f32> = players
            .iter()
            .map(|p| {
                let rep = p.world_reputation.max(p.home_reputation) as f32;
                1.0 + (rep / 2000.0).min(5.0)
            })
            .collect();

        let total: f32 = weights.iter().sum();
        let roll = IntegerUtils::random(0, (total * 100.0) as i32) as f32 / 100.0;

        let mut cumulative = 0.0;
        for (i, w) in weights.iter().enumerate() {
            cumulative += w;
            if roll < cumulative {
                return players[i];
            }
        }

        players.last().unwrap()
    }
}

#[cfg(test)]
mod briefs;

#[cfg(test)]
mod scout_reach_tests {
    use super::*;

    /// Scouting reach widens continuously with reputation — no hard tier line.
    #[test]
    fn reach_scales_continuously_with_reputation() {
        let home = ScoutingRegion::WesternEurope;
        let total = ScoutingRegion::all().len();

        // A giant reaches the whole world...
        let giant = ScoutingPass::reputation_scout_regions(home, 1.0);
        assert_eq!(giant.len(), total);

        // ...a minnow only its own backyard...
        let minnow = ScoutingPass::reputation_scout_regions(home, 0.0);
        assert_eq!(minnow, vec![home]);

        // ...and clubs in between land strictly in between, monotonically.
        let small = ScoutingPass::reputation_scout_regions(home, 0.3);
        let big = ScoutingPass::reputation_scout_regions(home, 0.7);
        assert!(minnow.len() < small.len());
        assert!(
            small.len() < big.len(),
            "small {} >= big {}",
            small.len(),
            big.len()
        );
        assert!(big.len() < giant.len());

        // A Continental club (a second-tier giant, ~0.65) reaches MOST of the
        // world — the reach boost lifts the upper tiers toward global.
        let continental = ScoutingPass::reputation_scout_regions(home, 0.65);
        assert!(
            continental.len() >= 12,
            "Continental reach {} should be near-global",
            continental.len()
        );

        // Home is always covered and always first (nearest-out ordering).
        assert_eq!(small[0], home);
        assert_eq!(big[0], home);
    }

    /// A top European club reaches the talent-rich corridors (South America,
    /// West/North Africa) so it can scout a wonderkid there, sign him, and loan
    /// him out — the whole point of global scouting for a giant.
    #[test]
    fn top_european_club_reaches_talent_corridors() {
        let reach = ScoutingPass::reputation_scout_regions(ScoutingRegion::WesternEurope, 0.85);
        assert!(reach.contains(&ScoutingRegion::SouthAmerica));
        assert!(reach.contains(&ScoutingRegion::WestAfrica));
        assert!(reach.contains(&ScoutingRegion::NorthAfrica));
    }
}

#[cfg(test)]
mod match_scouting_gate_tests {
    use super::*;
    use crate::PlayerPositionType;
    use crate::club::player::statistics::TestDisplay;
    use crate::club::team::MatchHistoryItem;
    use crate::r#match::PlayerMatchEndStats;
    use crate::r#match::TeamScore;
    use crate::transfers::pipeline::ScoutingAssignment;
    use crate::transfers::tests::kit::{TestClub, TestCountry, TestDate, TestPlayer};

    struct Fx;

    impl Fx {
        const SCOUT: u32 = 501;
        const AFFORDABLE: u32 = 21;
        const OUT_OF_REACH: u32 = 22;

        fn appearance(country: &mut Country, player: u32, date: NaiveDate, id: &str, minutes: u16) {
            let shirt = PlayerPositionType::MidfielderCenter;
            let team = &mut country.clubs[1].teams.teams[0];
            let line = PlayerMatchEndStats::neutral(shirt.position_group(), minutes, 7.3);
            TestDisplay::fixture(
                team.players.find_mut(player).unwrap(),
                date,
                shirt,
                &line,
                TeamType::Main,
                id,
                team.id,
                minutes == 90,
            );
        }

        fn midfielder(id: u32, salary: u32) -> Player {
            TestPlayer::new(id)
                .position(PlayerPositionType::MidfielderCenter)
                .ability(130)
                .age(25)
                .skills_match_ability()
                .contract_until(salary, TestDate::on(2029, 6, 30))
                .build()
        }

        /// A small club whose scout attends a big club's match today, sent
        /// for a central midfielder.
        fn country() -> Country {
            let today = TestDate::today();
            let mut buyer = TestClub::new(1).reputation(2_000).build();
            let mut assignment = ScoutingAssignment::new(
                7,
                70,
                Some(Self::SCOUT),
                PlayerPositionType::MidfielderCenter,
                60,
                16,
                35,
                1_000_000.0,
            );
            assignment.completed = false;
            buyer.transfer_plan.scouting_assignments.push(assignment);
            buyer
                .transfer_plan
                .scout_match_assignments
                .push(ScoutMatchAssignment {
                    scout_staff_id: Self::SCOUT,
                    target_team_id: 20,
                    target_club_id: 2,
                    linked_assignment_ids: vec![7],
                    last_attended: None,
                });
            let mut seller = TestClub::new(2)
                .reputation(7_000)
                .players(vec![
                    Self::midfielder(Self::AFFORDABLE, 60_000),
                    Self::midfielder(Self::OUT_OF_REACH, 40_000_000),
                ])
                .build();
            seller.teams.teams[0]
                .match_history
                .add(MatchHistoryItem::new(
                    today.and_hms_opt(0, 0, 0).unwrap(),
                    99,
                    (
                        TeamScore::new_with_score(20, 2),
                        TeamScore::new_with_score(99, 0),
                    ),
                ));
            TestCountry::new(1).clubs(vec![buyer, seller]).build()
        }
    }

    /// The scout sees both men; the club opens a file only on the one the
    /// gate lets it watch.
    #[test]
    fn an_attended_senior_game_can_reveal_a_guest() {
        use crate::transfers::tests::kit::TestTeam;
        let mut country = Fx::country();
        let today = TestDate::today();
        let role = PlayerPositionType::MidfielderCenter;
        let id = Fx::AFFORDABLE;
        let teams = &mut country.clubs[1].teams;
        let main = teams.main_mut().unwrap();
        let mut guest = main.players.take_player(&id).unwrap();
        guest.birth_date = TestDate::on(today.year() - 19, 1, 1);
        let line = PlayerMatchEndStats::neutral(role.position_group(), 90, 8.3);
        TestDisplay::fixture(
            &mut guest,
            today,
            role,
            &line,
            TeamType::Main,
            "senior",
            main.id,
            true,
        );
        let item = main.match_history.items()[0]
            .clone()
            .with_fixture("senior".into(), 1, None);
        main.match_history.add(item.clone());
        teams.teams.push(
            TestTeam::new(22)
                .club_id(2)
                .team_type(TeamType::U19)
                .players(vec![guest])
                .build(),
        );
        assert!(
            ScoutingPass::observe_matches(&country, today)
                .observations
                .is_empty()
        );
        let main = country.clubs[1].teams.main_mut().unwrap();
        main.match_history
            .add(item.with_starting_eleven(vec![(id, role)]));
        let staged = ScoutingPass::observe_matches(&country, today);
        assert_eq!(staged.observations.len(), 1);
        let report = &staged.observations[0];
        assert_eq!(report.player_id, id);
        assert_eq!(report.evidence.example.minutes, Some(90));
        assert_eq!(report.evidence.example.context.team_id, Some(20));
        ScoutingPass::apply_match_scouting(&mut country, today, staged);
        assert!(country.clubs[0].transfer_plan.scouting_assignments[0].has_observation_for(id));
        assert!(
            ScoutingPass::observe_matches(&country, today)
                .observations
                .is_empty()
        );
    }

    #[test]
    fn a_standout_the_gate_does_not_let_his_club_watch_gets_no_file() {
        let mut country = Fx::country();
        let today = TestDate::today();
        for week in 0..3 {
            let at = today + chrono::Duration::weeks(week);
            let id = format!("attended-{at}");
            let shirt = PlayerPositionType::MidfielderCenter;
            for player in [Fx::AFFORDABLE, Fx::OUT_OF_REACH] {
                Fx::appearance(&mut country, player, at, &id, 90);
            }
            country.clubs[1].teams.teams[0].match_history.add(
                MatchHistoryItem::new(
                    at.and_hms_opt(12, 0, 0).unwrap(),
                    99,
                    (
                        TeamScore::new_with_score(20, 2),
                        TeamScore::new_with_score(99, 0),
                    ),
                )
                .with_fixture(id.into(), 1, None)
                .with_starting_eleven(vec![(Fx::AFFORDABLE, shirt), (Fx::OUT_OF_REACH, shirt)]),
            );
            ScoutingPass::process_match_scouting(&mut country, at);
            ScoutingPass::process_match_scouting(&mut country, at);
        }
        let plan = &country.clubs[0].transfer_plan;
        assert!(
            !plan.monitorings_for_player(Fx::AFFORDABLE).is_empty(),
            "the standout the club could pay is filed"
        );
        assert!(
            plan.monitorings_for_player(Fx::OUT_OF_REACH).is_empty(),
            "the one on a wage it could never hold is not"
        );
    }

    #[test]
    fn only_a_playing_member_of_the_exact_fixture_supplies_a_visit() {
        let today = TestDate::today();
        for (starters, substitutes, expected) in [
            (
                vec![(Fx::AFFORDABLE, PlayerPositionType::MidfielderCenter)],
                vec![],
                true,
            ),
            (vec![], vec![Fx::AFFORDABLE], true),
            (
                vec![(99, PlayerPositionType::MidfielderCenter)],
                vec![],
                false,
            ),
            (vec![], vec![], false),
        ] {
            let mut country = Fx::country();
            let minutes = if substitutes.contains(&Fx::AFFORDABLE) {
                7
            } else {
                90
            };
            if expected {
                Fx::appearance(&mut country, Fx::AFFORDABLE, today, "match-20-99", minutes);
            }
            let history = &mut country.clubs[1].teams.teams[0].match_history;
            history.add(
                history.items()[0]
                    .clone()
                    .with_fixture("match-20-99".into(), 1, None)
                    .with_starting_eleven(starters)
                    .with_substitutes_used(substitutes),
            );

            let staged = ScoutingPass::observe_matches(&country, today);
            assert_eq!(staged.observations.len(), usize::from(expected));
            if let Some(obs) = staged.observations.first() {
                assert_eq!(
                    (obs.player_id, obs.evidence.example.minutes),
                    (Fx::AFFORDABLE, Some(u32::from(minutes)))
                );
            }
            assert!(country.scout_visits.iter().next().is_none());
            ScoutingPass::apply_match_scouting(&mut country, today, staged);

            let assignment = &country.clubs[0].transfer_plan.scouting_assignments[0];
            assert_eq!(assignment.has_observation_for(Fx::AFFORDABLE), expected);
            let player = country.clubs[1].teams.teams[0]
                .players
                .find(Fx::AFFORDABLE)
                .unwrap();
            assert!(player.happiness.recent_events.is_empty());
            let visit = country.scout_visits.iter().next();
            assert_eq!(visit.is_some(), expected);
            if let Some(visit) = visit {
                assert_eq!(
                    (visit.club_id, visit.scout_id, visit.player_id),
                    (1, Fx::SCOUT, Fx::AFFORDABLE)
                );
                assert_eq!(
                    (visit.team_id, visit.opponent_team_id, visit.date),
                    (20, 99, today)
                );
                assert_eq!(visit.fixture_id.as_ref(), "match-20-99");
                assert!(!visit.notable, "a quiet visit should still be recorded");
            }
        }
    }

    #[test]
    fn two_scouts_can_describe_the_same_seven_minutes_once() {
        let date = TestDate::today();
        let id = "seven-minute-appearance";
        let mut country = Fx::country();
        let mut second = country.clubs[0].transfer_plan.scout_match_assignments[0].clone();
        second.scout_staff_id += 1;
        country.clubs[0]
            .transfer_plan
            .scout_match_assignments
            .push(second);
        Fx::appearance(&mut country, Fx::AFFORDABLE, date, id, 7);
        let history = &mut country.clubs[1].teams.teams[0].match_history;
        history.add(
            history.items()[0]
                .clone()
                .with_fixture(id.into(), 1, None)
                .with_substitutes_used(vec![Fx::AFFORDABLE]),
        );
        for _ in 0..2 {
            ScoutingPass::process_match_scouting(&mut country, date);
        }
        let plan = &country.clubs[0].transfer_plan;
        let obs = &plan.scouting_assignments[0].observations[0];
        assert_eq!(
            (
                obs.fixtures.len(),
                obs.first_hand_minutes(),
                obs.observation_count
            ),
            (1, 7, 1)
        );
        assert_eq!(
            obs.fixtures[0]
                .scouts
                .iter()
                .map(|s| s.0)
                .collect::<Vec<_>>(),
            [Fx::SCOUT, Fx::SCOUT + 1]
        );
        assert!(obs.confidence < 0.05);
        let views = &obs.fixtures[0].scouts;
        assert!(
            views
                .iter()
                .all(|(_, v)| v.date == date && v.fixture.is_some() && v.projection.is_none())
        );
        assert_ne!(views[0].1.fixture, views[1].1.fixture);
        assert!(obs.projection.is_none());
        assert!(
            plan.scout_match_assignments
                .iter()
                .all(|assignment| assignment.last_attended == Some(date))
        );
        assert_eq!(plan.monitorings_for_player(Fx::AFFORDABLE).len(), 2);
    }

    #[test]
    fn only_a_new_appearance_can_change_the_visiting_scouts_reading() {
        use crate::club::player::training::{SessionReport, observation::TrainingPlace};
        use crate::transfers::scouting::recruitment::meeting::MeetingPass;
        use crate::{
            PlayerSkills, StaffClubContract, StaffCollection, StaffStatus, StaffStub, TrainingType,
        };
        use chrono::Duration;

        let monday = TestDate::on(2026, 7, 27);
        let id = Fx::AFFORDABLE;
        let shirt = PlayerPositionType::MidfielderCenter;
        let watch = |country: &mut Country, day: i64, grade| {
            let date = TestDate::today() + Duration::days(day);
            // The buyer requests a follow-up on the same brief after each report.
            country.clubs[0].transfer_plan.scouting_assignments[0].completed = false;
            let name = format!("away-{day}");
            let team = &mut country.clubs[1].teams.teams[0];
            let line = PlayerMatchEndStats::neutral(shirt.position_group(), 90, grade);
            TestDisplay::fixture(
                team.players.find_mut(id).unwrap(),
                date,
                shirt,
                &line,
                TeamType::Main,
                &name,
                team.id,
                true,
            );
            let mut item = team.match_history.items()[0].clone();
            item.date = date.and_hms_opt(0, 0, 0).unwrap();
            team.match_history.add(
                item.with_fixture(name.into(), 1, None)
                    .with_starting_eleven(vec![(id, shirt)]),
            );
            ScoutingPass::process_match_scouting(country, date);
        };
        let read = |country: &Country| {
            let plan = &country.clubs[0].transfer_plan;
            let assignment = &plan.scouting_assignments[0];
            let obs = &assignment.observations[0];
            let file = &plan.monitorings_for_player(id)[0];
            let role = file.role_at_observation.unwrap();
            let last = obs.fixtures.last().unwrap();
            let recommendation = ScoutingPass::match_recommendation(
                &ScoutingConfig::default(),
                assignment,
                last.evidence.example.performance.unwrap().rating,
                obs.assessed_ability,
                obs.assessed_potential,
                role,
            );
            (
                role,
                obs.first_hand_minutes(),
                obs.confidence,
                file.matches_watched,
                file.confidence,
                last.scouts.clone(),
                recommendation,
                plan.scouting_reports
                    .iter()
                    .map(|r| r.recommendation.clone())
                    .collect::<Vec<_>>(),
            )
        };
        let run = |private: bool, hidden: bool, meetings: bool| {
            let mut country = Fx::country();
            let mut scout = StaffStub::build();
            scout.id = Fx::SCOUT;
            scout.contract = Some(StaffClubContract::new(
                100_000,
                TestDate::on(2029, 6, 30),
                StaffPosition::Scout,
                StaffStatus::Active,
            ));
            country.clubs[0].teams.teams[0].staffs = StaffCollection::new(vec![scout]);
            country.clubs[0].transfer_plan.initialized = true;
            let p = country.clubs[1].teams.teams[0]
                .players
                .find_mut(id)
                .unwrap();
            if hidden {
                p.player_attributes.current_ability = 1;
                p.player_attributes.potential_ability = 200;
                p.skills = PlayerSkills::flat_for_ability(198);
            }
            if private {
                for day in 1..=16 {
                    p.training_history.record_session(&SessionReport {
                        drill: None,
                        registration: p.registration,
                        date: TestDate::today() - Duration::days(day),
                        place: TrainingPlace {
                            club: Some(2),
                            team: Some(20),
                        },
                        coach: 55,
                        position: shirt,
                        session: TrainingType::Passing,
                        ordinal: 0,
                        grade: 9.2,
                    });
                }
            }
            watch(&mut country, 0, 8.6);
            let debut = read(&country);
            assert!(debut.0.projection().is_none());
            for day in [7, 14, 21] {
                watch(&mut country, day, 7.1);
            }
            let before = read(&country);
            assert_eq!((before.1, before.3), (360, 4));
            assert!(!before.7.is_empty());
            if meetings {
                for _ in 0..2 {
                    MeetingPass::run_recruitment_meetings(&mut country, monday);
                }
                assert!(
                    !country.clubs[0]
                        .transfer_plan
                        .recruitment_meetings
                        .is_empty()
                );
                assert_eq!(before, read(&country));
            }
            watch(&mut country, 28, 5.3);
            let after = read(&country);
            assert_eq!(after.1, 450);
            assert_ne!(before.0.for_shirt(), after.0.for_shirt());
            (debut, before, after)
        };
        let reference = run(false, false, false);
        assert_eq!(reference, run(true, false, false));
        assert_eq!(reference, run(false, true, false));
        assert_eq!(reference, run(false, false, true));
    }

    #[test]
    fn planned_visits_and_pool_reviews_supply_no_match_evidence() {
        let mut country = Fx::country();
        let today = TestDate::today() + chrono::Duration::days(1);
        ScoutingPass::process_match_scouting(&mut country, today);
        assert!(
            country.clubs[0].transfer_plan.scout_match_assignments[0]
                .last_attended
                .is_none()
        );
        assert!(country.scout_visits.iter().next().is_none());

        let pool_review = ClubScoutingStaged {
            observations: vec![ScoutingObservationResult {
                role: Default::default(),
                latest_match: None,
                passed: false,
                club_id: 1,
                assignment_id: 7,
                player_id: Fx::AFFORDABLE,
                assessed_ability: 130,
                assessed_potential: 135,
                is_new: true,
            }],
            reports: Vec::new(),
            staff_events: Vec::new(),
            familiarity_events: Vec::new(),
            wanted_targets: Vec::new(),
            monitoring_updates: Vec::new(),
        };
        ScoutingPass::apply_club_scouting(&mut country.clubs[0], pool_review, today, |_, _| false);
        assert!(
            country.clubs[0].transfer_plan.scouting_assignments[0]
                .has_observation_for(Fx::AFFORDABLE)
        );
        assert!(country.scout_visits.iter().next().is_none());
    }
}

#[cfg(test)]
mod shadow_seed_tests {
    use super::*;
    use crate::PlayerPositionType;
    use crate::transfers::pipeline::{ShadowReport, TransferNeedReason};
    use crate::transfers::tests::kit::{TestClub, TestCountry, TestDate, TestSummary};
    use crate::transfers::view::world::WorldPoolIndex;

    struct Fx;

    impl Fx {
        fn shadow(player_id: u32) -> ShadowReport {
            ShadowReport {
                report: DetailedScoutingReport {
                    basis: None,
                    player_id,
                    assignment_id: 1,
                    assessed_ability: 110,
                    assessed_potential: 120,
                    confidence: 0.8,
                    estimated_value: 500_000.0,
                    recommendation: ScoutingRecommendation::Buy,
                    role_fit: 1.0,
                    risk_flags: Vec::new(),
                },
                position_group: PlayerFieldPositionGroup::Midfielder,
                observed_ability: 110,
                recorded_on: TestDate::on(2026, 1, 31),
            }
        }
    }

    /// A new window reads last window's reports again before they seed
    /// anything: the man who has since moved out of the club's standing
    /// seeds no report.
    #[test]
    fn a_report_from_last_window_is_read_again_before_it_is_used() {
        let mut club = TestClub::new(1).reputation(2_000).build();
        club.transfer_plan.initialized = true;
        club.transfer_plan
            .transfer_requests
            .push(TransferRequest::new(
                5,
                PlayerPositionType::MidfielderCenter,
                TransferNeedPriority::Important,
                TransferNeedReason::QualityUpgrade,
                90,
                110,
                1_000_000.0,
            ));
        club.transfer_plan.shadow_reports.push(Fx::shadow(30));
        club.transfer_plan.shadow_reports.push(Fx::shadow(31));
        let mut country = TestCountry::new(1)
            .league_reputation(2_000)
            .clubs(vec![club])
            .build();

        let still_in_reach = TestSummary::new(30)
            .club_id(2)
            .league(2_000, 0.2)
            .salary(80_000)
            .build();
        let moved_on = TestSummary::new(31)
            .club_id(3)
            .league(8_000, 0.85)
            .ability(150)
            .reputation(7_000)
            .salary(9_000_000)
            .build();
        let pool = vec![still_in_reach, moved_on];
        let index = WorldPoolIndex::build(&pool);
        ScoutingPass::assign_scouts(
            &mut country,
            WorldPool::new(&pool, &index),
            &MarketMap::default(),
            TestDate::today(),
        );

        let seeded: Vec<u32> = country.clubs[0]
            .transfer_plan
            .scouting_reports
            .iter()
            .map(|r| r.player_id)
            .collect();
        assert_eq!(seeded, vec![30]);
    }
}

#[cfg(test)]
mod review_tests {
    use super::*;
    use crate::PlayerPositionType;
    use crate::shared::{Currency, CurrencyValue};
    use crate::transfers::deal::negotiation::TransferNegotiation;
    use crate::transfers::deal::offer::TransferOffer;
    use crate::transfers::gate::{TransferMoveStage, TransferPlausibilityReason};
    use crate::transfers::pipeline::{
        ShortlistCandidate, ShortlistCandidateStatus, TransferNeedReason,
    };
    use crate::transfers::scouting::recruitment::ScoutMonitoringSource;
    use crate::transfers::tests::kit::{TestClub, TestCountry, TestDate, TestSummary};
    use crate::transfers::view::world::WorldPoolIndex;

    const STILL_FITS: u32 = 30;
    const MOVED_ON: u32 = 31;

    struct Fx;

    impl Fx {
        fn monday() -> NaiveDate {
            TestDate::on(2026, 7, 6)
        }

        fn seen(player_id: u32) -> FileObservation {
            FileObservation {
                scout_staff_id: 1,
                player_id,
                source: ScoutMonitoringSource::StaffRecommendation,
                transfer_request_id: None,
                origin_assignment_id: None,
                region: None,
                assessed_ability: 110,
                assessed_potential: 120,
                confidence: 0.7,
                role_fit: 1.0,
                estimated_value: 500_000.0,
                risk_flags: Vec::new(),
                is_match: false,
            }
        }

        /// A small club holding a file on each man, both read as fitting
        /// when they were filed.
        fn country() -> Country {
            let mut club = TestClub::new(1).reputation(2_000).build();
            let filed = FileReading {
                stage: TransferMoveStage::CanCompleteMove,
                stopped_by: None,
                read_on: TestDate::today(),
            };
            for player_id in [STILL_FITS, MOVED_ON] {
                club.transfer_plan
                    .keep_file(filed, Fx::seen(player_id), TestDate::today());
            }
            TestCountry::new(1)
                .league_reputation(2_000)
                .clubs(vec![club])
                .build()
        }

        /// One man still on a wage the club can carry; the other has since
        /// signed at a big club on a wage it could not hold for one shirt.
        fn pool() -> Vec<PlayerSummary> {
            vec![
                TestSummary::new(STILL_FITS)
                    .club_id(2)
                    .league(2_000, 0.2)
                    .salary(80_000)
                    .build(),
                TestSummary::new(MOVED_ON)
                    .club_id(3)
                    .league(2_000, 0.85)
                    .salary(9_000_000)
                    .build(),
            ]
        }

        fn review(country: &mut Country) {
            let pool = Fx::pool();
            let index = WorldPoolIndex::build(&pool);
            ScoutingPass::review_files(
                country,
                WorldPool::new(&pool, &index),
                &MarketMap::default(),
                Fx::monday(),
            );
        }

        fn negotiate(country: &mut Country, player_id: u32) {
            let offer = TransferOffer::new(
                CurrencyValue::new(5_000_000.0, Currency::Usd),
                1,
                Fx::monday(),
            );
            let negotiation = TransferNegotiation::new(
                7001,
                player_id,
                0,
                3,
                1,
                offer,
                Fx::monday(),
                0.7,
                0.18,
                27,
                10.0,
            );
            country
                .transfer_market
                .negotiations
                .insert(7001, negotiation);
        }
    }

    #[test]
    fn a_man_who_moved_out_of_reach_has_his_file_closed() {
        let mut country = Fx::country();

        Fx::review(&mut country);

        let plan = &country.clubs[0].transfer_plan;
        assert!(plan.monitorings_for_player(MOVED_ON).is_empty());
        let reading = plan.file_reading(MOVED_ON).copied().unwrap();
        assert_eq!(reading.read_on, Fx::monday());
        assert!(!reading.allows(PursuitAction::KeepFile));
        assert_eq!(
            reading.stopped_by,
            Some(TransferPlausibilityReason::UnaffordableWages),
            "the club remembers why"
        );
    }

    #[test]
    fn a_file_that_still_stands_is_kept_as_it_is() {
        let mut country = Fx::country();
        let before = country.clubs[0]
            .transfer_plan
            .monitorings_for_player(STILL_FITS)
            .iter()
            .map(|m| (m.times_watched, m.confidence, m.last_observed))
            .collect::<Vec<_>>();

        Fx::review(&mut country);

        let plan = &country.clubs[0].transfer_plan;
        let after = plan
            .monitorings_for_player(STILL_FITS)
            .iter()
            .map(|m| (m.times_watched, m.confidence, m.last_observed))
            .collect::<Vec<_>>();
        assert_eq!(before.len(), 1);
        assert_eq!(after, before);
        assert!(
            plan.file_reading(STILL_FITS)
                .is_some_and(|r| r.allows(PursuitAction::KeepFile) && r.read_on == Fx::monday())
        );
    }

    /// A shortlist whose next name has moved out of reach: the review
    /// closes his place, the cursor moves on to the man still in reach, and
    /// a list it empties sends the request back to be searched again.
    #[test]
    fn a_closed_shortlist_place_does_not_hold_the_cursor() {
        let mut country = Fx::country();
        let plan = &mut country.clubs[0].transfer_plan;
        plan.transfer_requests.push(TransferRequest::new(
            5,
            PlayerPositionType::MidfielderCenter,
            TransferNeedPriority::Important,
            TransferNeedReason::QualityUpgrade,
            90,
            110,
            1_000_000.0,
        ));
        plan.transfer_requests[0].status = TransferRequestStatus::Shortlisted;
        let filed = FileReading {
            stage: TransferMoveStage::CanCompleteMove,
            stopped_by: None,
            read_on: TestDate::today(),
        };
        for player_id in [MOVED_ON, STILL_FITS] {
            plan.shortlist(
                filed,
                5,
                1_000_000.0,
                ShortlistCandidate {
                    basis: None,
                    player_id,
                    score: 0.5,
                    estimated_fee: 500_000.0,
                    status: ShortlistCandidateStatus::Available,
                },
                None,
            );
        }

        Fx::review(&mut country);

        let plan = &country.clubs[0].transfer_plan;
        let list = &plan.shortlists[0];
        assert_eq!(
            list.candidates[0].status,
            ShortlistCandidateStatus::Unavailable
        );
        assert_eq!(
            list.current_candidate().map(|c| c.player_id),
            Some(STILL_FITS)
        );
        assert_eq!(
            plan.transfer_requests[0].status,
            TransferRequestStatus::Shortlisted
        );
    }

    #[test]
    fn a_shortlist_the_review_empties_reopens_its_request() {
        let mut country = Fx::country();
        let plan = &mut country.clubs[0].transfer_plan;
        plan.transfer_requests.push(TransferRequest::new(
            5,
            PlayerPositionType::MidfielderCenter,
            TransferNeedPriority::Important,
            TransferNeedReason::QualityUpgrade,
            90,
            110,
            1_000_000.0,
        ));
        plan.transfer_requests[0].status = TransferRequestStatus::Shortlisted;
        plan.shortlist(
            FileReading {
                stage: TransferMoveStage::CanCompleteMove,
                stopped_by: None,
                read_on: TestDate::today(),
            },
            5,
            1_000_000.0,
            ShortlistCandidate {
                basis: None,
                player_id: MOVED_ON,
                score: 0.5,
                estimated_fee: 500_000.0,
                status: ShortlistCandidateStatus::Available,
            },
            None,
        );

        Fx::review(&mut country);

        let plan = &country.clubs[0].transfer_plan;
        assert!(plan.shortlists[0].all_exhausted());
        assert_eq!(
            plan.transfer_requests[0].status,
            TransferRequestStatus::Pending
        );
    }

    #[test]
    fn a_negotiation_holds_the_file_open() {
        let mut country = Fx::country();
        Fx::negotiate(&mut country, MOVED_ON);

        Fx::review(&mut country);

        let plan = &country.clubs[0].transfer_plan;
        assert_eq!(plan.monitorings_for_player(MOVED_ON).len(), 1);
        assert!(
            plan.file_reading(MOVED_ON)
                .is_some_and(|r| !r.allows(PursuitAction::KeepFile))
        );
    }

    /// A board approval marks his rows as negotiating before any talks
    /// open; with none live, the mark holds nothing at the review.
    #[test]
    fn a_negotiating_mark_with_no_talks_does_not_hold_the_file() {
        let mut country = Fx::country();
        country.clubs[0]
            .transfer_plan
            .set_monitoring_status_for_player(MOVED_ON, ScoutMonitoringStatus::Negotiating);

        Fx::review(&mut country);

        assert!(
            country.clubs[0]
                .transfer_plan
                .monitorings_for_player(MOVED_ON)
                .is_empty()
        );
    }

    #[test]
    fn the_review_runs_on_mondays_only() {
        let mut country = Fx::country();
        let pool = Fx::pool();
        let index = WorldPoolIndex::build(&pool);

        ScoutingPass::review_files(
            &mut country,
            WorldPool::new(&pool, &index),
            &MarketMap::default(),
            Fx::monday().succ_opt().unwrap(),
        );

        assert_eq!(
            country.clubs[0]
                .transfer_plan
                .monitorings_for_player(MOVED_ON)
                .len(),
            1
        );
    }
}
