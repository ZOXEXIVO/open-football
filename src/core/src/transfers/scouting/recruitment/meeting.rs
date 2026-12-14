//! Weekly recruitment meeting.
//!
//! Brings the recruitment department together: every scout monitoring
//! a meeting-ready player casts a vote; chief scout (if present) gets
//! amplified weight; data analyst contributes a soft signal independent
//! of scouting; DoF / manager / head of recruitment sit in to weigh
//! board fit. The meeting produces `RecruitmentDecision` records that
//! gate downstream shortlist and board behaviour:
//!
//! * `PromoteToShortlist` — high consensus + budget OK → goes onto
//!   the shortlist with a meeting-stamped score multiplier.
//! * `AskBoardApproval` — high consensus, budget elevated → still
//!   shortlisted, but the board is more likely to pause (handled by
//!   the dossier path).
//! * `KeepMonitoring` — split or low-confidence; nothing happens
//!   downstream this week, scouts keep watching.
//! * `Reject` — vote consensus negative or risks fatal → adds to
//!   rejection blocklist.
//!
//! The implementation follows the rest of the pipeline's two-pass
//! borrow rule: an immutable read pass collects everything (scout
//! attributes, monitoring rows, request context, club context),
//! then a mutable pass writes the decision back into each club's
//! `ClubTransferPlan`.

use crate::transfers::pipeline::RecruitmentHorizon;
use chrono::{Datelike, NaiveDate};
use log::debug;
use std::collections::BTreeSet;

use crate::club::staff::StaffPosition;
use crate::transfers::gate::PursuitAction;
use crate::transfers::pipeline::{
    ClubTransferPlan, ReportRiskFlag, ShortlistCandidate, ShortlistCandidateStatus,
    TransferRequestStatus,
};
use crate::transfers::pipeline::{FileReading, ReportBasis, TransferNeedPriority, TransferRequest};
use crate::transfers::scouting::recruitment::{
    BoardRecruitmentDossier, RecruitmentDecision, RecruitmentDecisionType, RecruitmentMeeting,
    ScoutMonitoringSource, ScoutMonitoringStatus, ScoutPlayerMonitoring, ScoutVote,
    ScoutVoteChoice, ScoutVoteReason,
};
use crate::utils::IntegerUtils;
use crate::{Club, Staff, Team};
use crate::{Country, StaffEventType};
use chrono::Weekday;

/// Captured snapshot of a scout for vote calculation. Decoupling
/// from the live `Staff` borrow lets us compute votes in pass 1
/// without holding the country immutably across pass 2.
#[derive(Debug, Clone, Copy)]
struct ScoutSnapshot {
    staff_id: u32,
    is_chief: bool,
    judging_ability: u8,
    judging_potential: u8,
    /// Higher discipline = stricter scout. Drives the threshold for
    /// flipping Approve into StrongApprove and Monitor into Reject.
    discipline: u8,
    /// Adaptability lifts the scout's tolerance for unusual profiles.
    adaptability: u8,
    /// Determination doesn't change the choice but lifts the score
    /// weight a touch — a determined scout pushes their position harder.
    determination: u8,
    /// Tactical knowledge sharpens the role-fit reading.
    tactical_knowledge: u8,
}

/// Output of pass 1: a single decision plus its participants and
/// votes, ready to be stamped into the club's plan.
struct PendingMeeting {
    club_id: u32,
    meeting: RecruitmentMeeting,
    /// Players to surface to the manager via a staff event when the
    /// decision lands. Tuple is (staff_id, event_type).
    staff_events: Vec<(u32, StaffEventType)>,
    /// Players being added to the rejection blocklist in months.
    rejections: Vec<(u32, i64)>,
    /// `(player_id, request_id)` pairs the meeting promoted to the shortlist.
    promotions: Vec<PromotionPlan>,
}

struct PromotionPlan {
    basis: Option<ReportBasis>,
    player_id: u32,
    request_id: u32,
    consensus_score: f32,
    estimated_fee: f64,
    assessed_ability: u8,
    role_fit: f32,
    risk_flag_count: u8,
    chief_scout_support: bool,
    lead_scout_staff_id: Option<u32>,
    reading: FileReading,
}

/// The room, once it has been assembled: who is voting, what the analyst
/// brings, and the meeting record the votes are filed against.
struct MeetingRoom<'a> {
    voters: &'a [ScoutSnapshot],
    data_analyst_skill: Option<u8>,
}

/// What one meeting decided, accumulated as the agenda is worked through.
#[derive(Default)]
struct MeetingMinutes {
    votes: Vec<ScoutVote>,
    decisions: Vec<RecruitmentDecision>,
    agenda_request_ids: Vec<u32>,
    staff_events: Vec<(u32, StaffEventType)>,
    rejections: Vec<(u32, i64)>,
    promotions: Vec<PromotionPlan>,
}

/// What the room made of one name before the chair weighs it: the weighted
/// consensus, whether the chief scout is behind it, and every vote cast.
struct PlayerVoting {
    consensus_score: f32,
    chief_scout_support: bool,
    player_votes: Vec<ScoutVote>,
    total_weight: f32,
}

/// What the chair weighs once the room has spoken: the consensus, what the
/// club would be paying, and what the scouts believe they are getting.
struct MeetingCase<'a> {
    consensus_score: f32,
    budget_fit: f32,
    risk_flag_count: u8,
    board_risk_score: f32,
    data_support: bool,
    chief_scout_support: bool,
    estimated_fee: f64,
    assessed_ability: u8,
    role_fit: f32,
    request_id: Option<u32>,
    monitorings: &'a [&'a ScoutPlayerMonitoring],
    split: bool,
}

impl MeetingCase<'_> {
    fn recommendation(&self, critical: bool) -> (RecruitmentDecisionType, &'static str) {
        use RecruitmentDecisionType::*;
        if self.consensus_score >= 1.8 && self.budget_fit <= 1.4 && self.risk_flag_count <= 2 {
            if critical && self.chief_scout_support && self.consensus_score >= 2.5 {
                (
                    StartNegotiation,
                    "meeting_reason_critical_need_strong_consensus",
                )
            } else {
                (PromoteToShortlist, "meeting_reason_consensus_signing")
            }
        } else if self.consensus_score >= 1.0
            && (self.budget_fit > 1.4 || self.risk_flag_count >= 3)
        {
            (AskBoardApproval, "meeting_reason_elevated_risk_board")
        } else if self.consensus_score <= -1.5 || self.budget_fit > 2.0 {
            (Reject, "meeting_reason_votes_negative_or_budget")
        } else {
            (
                KeepMonitoring,
                "meeting_reason_split_or_insufficient_confidence",
            )
        }
    }
}

/// The vote after the chair has weighed it.
struct Consensus {
    score: f32,
    data_support: bool,
    board_risk_score: f32,
}

/// The department that meets, argues and votes.
pub struct MeetingPass;

impl MeetingPass {
    /// Public entry point. Run weekly (Monday) inside an open transfer
    /// window. Walks every initialised club, builds an agenda from the
    /// `ReportReady`/high-confidence monitoring rows + strong staff
    /// recommendations + shadow reports matching active requests, and
    /// produces a `RecruitmentMeeting` per club.
    ///
    /// No-op outside windows / non-Monday dates so it can be called
    /// unconditionally from the country tick.
    pub fn run_recruitment_meetings(country: &mut Country, date: NaiveDate) {
        if date.weekday() != Weekday::Mon {
            return;
        }

        let mut pending: Vec<PendingMeeting> = Vec::new();

        for club in &country.clubs {
            Self::hold_meeting(club, date, &mut pending);
        }

        Self::apply_meeting_outcomes(country, date, pending);
    }

    /// One club's weekly recruitment meeting: whose dossiers are ready, who
    /// the room votes for, and what that promotes. Read-only — the country
    /// is walked while deciding, so every decision is staged.
    fn hold_meeting(club: &Club, date: NaiveDate, pending: &mut Vec<PendingMeeting>) {
        let plan = &club.transfer_plan;
        if !plan.initialized {
            return;
        }
        if club.teams.teams.is_empty() {
            return;
        }
        let team = &club.teams.teams[0];
        let resolved = team.staffs.resolve_for_transfers();
        if resolved.scouts.is_empty() && resolved.director_of_football.is_none() {
            // No recruitment department to speak of — meeting is
            // skipped and the manager continues to drive shortlists.
            return;
        }

        // Build scout snapshots — one per real scout/chief on the books.
        let scout_snapshots = Self::scout_snapshots(&resolved.scouts);

        // Data analyst — soft signal, NOT a vote. Drives data_support
        // on each decision so the meeting can lean on objective
        // numbers when scout judgement is split.
        let data_analyst_skill: Option<u8> = team
            .staffs
            .find_by_position(StaffPosition::DataAnalyst)
            .map(|s| s.staff_attributes.data_analysis.judging_player_data);

        let chief_scout_id: Option<u32> = team
            .staffs
            .find_by_position(StaffPosition::ChiefScout)
            .map(|s| s.id);
        let head_of_recruitment_id: Option<u32> = team
            .staffs
            .find_by_position(StaffPosition::HeadOfRecruitment)
            .map(|s| s.id);
        let dof_id: Option<u32> = resolved.director_of_football.map(|s| s.id);
        let manager_id: Option<u32> = team.staffs.manager().map(|s| s.id);

        let voter_snapshots = Self::voter_snapshots(
            team,
            &scout_snapshots,
            [dof_id, head_of_recruitment_id, manager_id],
        );

        // Meeting participants — id list for the record.
        let participants = Self::meeting_participants(
            team,
            &scout_snapshots,
            [chief_scout_id, head_of_recruitment_id, dof_id, manager_id],
        );

        let meeting_id = club.transfer_plan.next_meeting_id;
        let mut meeting = RecruitmentMeeting::new(meeting_id, date);
        meeting.participants = participants.clone();

        let agenda_player_ids = Self::meeting_agenda(plan);
        if agenda_player_ids.is_empty() {
            return;
        }

        // Track which transfer requests came up in this meeting.
        let room = MeetingRoom {
            voters: &voter_snapshots,
            data_analyst_skill,
        };
        let mut minutes = MeetingMinutes::default();
        let staff_events = &mut minutes.staff_events;

        // Per-meeting attendance event for every participant.
        for staff_id in &participants {
            staff_events.push((*staff_id, StaffEventType::RecruitmentMeeting));
        }

        for player_id in &agenda_player_ids {
            Self::table_player(club, date, player_id, &room, &mut minutes);
        }

        meeting.player_votes = minutes.votes;
        meeting.decisions = minutes.decisions;
        meeting.agenda_request_ids = minutes.agenda_request_ids;

        pending.push(PendingMeeting {
            club_id: club.id,
            meeting,
            staff_events: minutes.staff_events,
            rejections: minutes.rejections,
            promotions: minutes.promotions,
        });
    }

    /// One snapshot per real scout or chief scout on the books.
    fn scout_snapshots(scouts: &[&Staff]) -> Vec<ScoutSnapshot> {
        scouts
            .iter()
            .filter_map(|s| {
                let pos = s.contract.as_ref().map(|c| &c.position)?;
                if !matches!(pos, StaffPosition::Scout | StaffPosition::ChiefScout) {
                    return None;
                }
                Some(ScoutSnapshot {
                    staff_id: s.id,
                    is_chief: matches!(pos, StaffPosition::ChiefScout),
                    judging_ability: s.staff_attributes.knowledge.judging_player_ability,
                    judging_potential: s.staff_attributes.knowledge.judging_player_potential,
                    discipline: s.staff_attributes.mental.discipline,
                    adaptability: s.staff_attributes.mental.adaptability,
                    determination: s.staff_attributes.mental.determination,
                    tactical_knowledge: s.staff_attributes.knowledge.tactical_knowledge,
                })
            })
            .collect()
    }

    /// The voting room: every scout, plus the recruitment principals.
    ///
    /// The principals (DoF, head of recruitment, manager) speak at the
    /// meeting too. Monitoring rows from the breakout watch and the
    /// listed-star / bargain sweeps are keyed to the DoF — who resolves to
    /// the MANAGER at clubs without one — and restricting votes to
    /// Scout/ChiefScout contracts left those rows permanently voteless:
    /// consensus never crossed a threshold and the same names churned
    /// through the agenda every Monday forever.
    fn voter_snapshots(
        team: &Team,
        scout_snapshots: &[ScoutSnapshot],
        principals: [Option<u32>; 3],
    ) -> Vec<ScoutSnapshot> {
        let mut voter_snapshots = scout_snapshots.to_vec();
        for id in principals.into_iter().flatten() {
            if voter_snapshots.iter().any(|s| s.staff_id == id) {
                continue;
            }
            if let Some(s) = team.staffs.find(id) {
                voter_snapshots.push(ScoutSnapshot {
                    staff_id: s.id,
                    is_chief: false,
                    judging_ability: s.staff_attributes.knowledge.judging_player_ability,
                    judging_potential: s.staff_attributes.knowledge.judging_player_potential,
                    discipline: s.staff_attributes.mental.discipline,
                    adaptability: s.staff_attributes.mental.adaptability,
                    determination: s.staff_attributes.mental.determination,
                    tactical_knowledge: s.staff_attributes.knowledge.tactical_knowledge,
                });
            }
        }
        voter_snapshots
    }

    /// Meeting participants — the scouts plus every principal who attends.
    /// The data analyst attends even though they don't vote.
    fn meeting_participants(
        team: &Team,
        scout_snapshots: &[ScoutSnapshot],
        principals: [Option<u32>; 4],
    ) -> Vec<u32> {
        let mut participants: Vec<u32> = Vec::new();
        for s in scout_snapshots {
            participants.push(s.staff_id);
        }
        for id in principals.into_iter().flatten() {
            if !participants.contains(&id) {
                participants.push(id);
            }
        }
        if let Some(da) = team.staffs.find_by_position(StaffPosition::DataAnalyst)
            && !participants.contains(&da.id)
        {
            participants.push(da.id);
        }
        participants
    }

    /// Agenda: meeting-ready monitoring + high-confidence active
    /// monitoring + strong staff recommendations + shadow reports tied to
    /// active requests. Capped at 12 to keep weekly meetings tractable.
    fn meeting_agenda(plan: &ClubTransferPlan) -> Vec<u32> {
        let mut agenda_player_ids: Vec<u32> = Vec::new();
        for m in &plan.scout_monitoring {
            if agenda_player_ids.len() >= 12 {
                break;
            }
            if m.is_ready_for_meeting() && !agenda_player_ids.contains(&m.player_id) {
                agenda_player_ids.push(m.player_id);
            }
        }
        // Strong staff recommendations push their candidates onto the
        // agenda even if no scout has logged enough observations yet.
        for rec in &plan.staff_recommendations {
            if rec.confidence >= 0.55
                && !agenda_player_ids.contains(&rec.player_id)
                && agenda_player_ids.len() < 12
            {
                agenda_player_ids.push(rec.player_id);
            }
        }
        // Shadow reports linked to currently-active requests get a turn.
        for shadow in &plan.shadow_reports {
            if agenda_player_ids.len() >= 12 {
                break;
            }
            let group = shadow.position_group;
            let has_open_request = plan.transfer_requests.iter().any(|r| {
                r.position.position_group() == group
                    && r.status != TransferRequestStatus::Fulfilled
                    && r.status != TransferRequestStatus::Abandoned
            });
            if has_open_request && !agenda_player_ids.contains(&shadow.report.player_id) {
                agenda_player_ids.push(shadow.report.player_id);
            }
        }
        agenda_player_ids
    }

    /// Pass 2 — write each club's decisions back into the country.
    fn apply_meeting_outcomes(
        country: &mut Country,
        date: NaiveDate,
        pending: Vec<PendingMeeting>,
    ) {
        // Pass 2: write decisions back into the country.
        for p in pending {
            if let Some(club) = country.clubs.iter_mut().find(|c| c.id == p.club_id) {
                let plan = &mut club.transfer_plan;
                plan.next_meeting_id = p.meeting.id + 1;

                // Apply decisions: promote / monitor / reject the
                // monitoring rows so downstream consumers can read
                // status without re-running the meeting.
                for d in &p.meeting.decisions {
                    match d.decision {
                        RecruitmentDecisionType::PromoteToShortlist
                        | RecruitmentDecisionType::AskBoardApproval
                        | RecruitmentDecisionType::StartNegotiation => {
                            // Only stamp Promoted when a PromotionPlan was
                            // actually queued — a decision with no linked
                            // request queues nothing, and stamping it
                            // "shortlisted" left a dead-end row claiming a
                            // shortlist entry that exists nowhere.
                            if d.transfer_request_id.is_none() {
                                continue;
                            }
                            Self::apply_verdict(
                                plan,
                                d,
                                ScoutMonitoringStatus::PromotedToShortlist,
                            );
                        }
                        RecruitmentDecisionType::Reject => {
                            Self::apply_verdict(plan, d, ScoutMonitoringStatus::Rejected);
                        }
                        RecruitmentDecisionType::KeepMonitoring => {
                            Self::apply_verdict(plan, d, ScoutMonitoringStatus::Active);
                        }
                    }
                }

                // Push promotions onto the relevant shortlists.
                for promo in p.promotions {
                    MeetingOutcome::apply_promotion(plan, promo);
                }

                // Rejection blocklist.
                for (player_id, months) in p.rejections {
                    plan.reject_player(player_id, date, months);
                }

                plan.push_recruitment_meeting(p.meeting);
            }

            // Emit staff events on each meeting participant.
            if let Some(club) = country.clubs.iter_mut().find(|c| c.id == p.club_id) {
                for team in &mut club.teams.teams {
                    for (staff_id, event) in &p.staff_events {
                        if let Some(staff) = team.staffs.find_mut(*staff_id) {
                            staff.add_event(event.clone());
                        }
                    }
                }
            }
        }
    }

    fn apply_verdict(
        plan: &mut ClubTransferPlan,
        decision: &RecruitmentDecision,
        status: ScoutMonitoringStatus,
    ) {
        for row in plan.scout_monitoring.iter_mut().filter(|m| {
            m.player_id == decision.player_id
                && m.is_active_interest()
                && (m.transfer_request_id.is_none()
                    || m.transfer_request_id == decision.transfer_request_id)
        }) {
            if status == ScoutMonitoringStatus::Active
                && row.status != ScoutMonitoringStatus::ReportReady
            {
                continue;
            }
            row.status = status;
            if let (Some(basis), Some(finding)) = (&mut row.basis, &decision.basis)
                && finding.question.is_some()
            {
                basis.question = finding.question;
            }
        }
    }

    /// Build a transient board dossier for a candidate sitting on a
    /// shortlist. Stays alongside the rest of the recruitment helpers
    /// so callers don't need to know the meeting internals.
    pub fn build_board_dossier(
        plan: &ClubTransferPlan,
        player_id: u32,
        request_id: u32,
    ) -> BoardRecruitmentDossier {
        let request = plan.transfer_requests.iter().find(|r| r.id == request_id);
        let monitorings: Vec<&ScoutPlayerMonitoring> = plan
            .scout_monitoring
            .iter()
            .filter(|m| {
                m.player_id == player_id
                    && m.has_source()
                    && request.is_some_and(|r| m.supports_request(r.id, r.duty))
            })
            .collect();

        let scout_votes = monitorings.len() as u8;
        let avg_confidence = if monitorings.is_empty() {
            0.0
        } else {
            monitorings.iter().map(|m| m.confidence).sum::<f32>() / monitorings.len() as f32
        };
        let avg_role_fit = if monitorings.is_empty() {
            1.0
        } else {
            monitorings.iter().map(|m| m.role_fit).sum::<f32>() / monitorings.len() as f32
        };
        let risk_flag_count = monitorings
            .iter()
            .map(|m| m.risk_flags.len() as u8)
            .max()
            .unwrap_or(0);
        let matches_watched = monitorings
            .iter()
            .flat_map(|m| &m.attended_fixtures)
            .collect::<BTreeSet<_>>()
            .len()
            .min(usize::from(u16::MAX)) as u16;

        // Pull the most recent decision against this player out of the
        // history. Most recent meetings have the freshest signal.
        let latest = plan
            .recruitment_meetings
            .iter()
            .rev()
            .flat_map(|m| m.decisions.iter())
            .find(|d| d.player_id == player_id && d.transfer_request_id == Some(request_id));
        let consensus_score = latest.map(|d| d.consensus_score).unwrap_or(0.0);
        let chief_scout_support = latest.map(|d| d.chief_scout_support).unwrap_or(false);
        let data_support = latest.map(|d| d.data_support).unwrap_or(false);

        let allocation = plan
            .transfer_requests
            .iter()
            .find(|r| r.id == request_id)
            .map(|r| r.budget_allocation.max(1.0))
            .unwrap_or(plan.total_budget.max(1.0));
        let estimated_fee = monitorings
            .iter()
            .map(|m| m.estimated_value)
            .next()
            .unwrap_or(0.0);
        let budget_fit = (estimated_fee / allocation) as f32;

        BoardRecruitmentDossier {
            player_id,
            scout_votes,
            chief_scout_support,
            avg_confidence,
            avg_role_fit,
            risk_flag_count,
            consensus_score,
            budget_fit,
            data_support,
            matches_watched,
        }
    }

    /// One name on the agenda: the room's votes, the consensus they reach,
    /// and what that decision promotes or rejects.
    fn table_player(
        club: &Club,
        date: NaiveDate,
        player_id: &u32,
        room: &MeetingRoom<'_>,
        minutes: &mut MeetingMinutes,
    ) {
        let plan = &club.transfer_plan;
        let reports: Vec<_> = plan
            .scout_monitoring
            .iter()
            .filter(|m| m.player_id == *player_id && m.is_active_interest())
            .collect();
        let mut jobs: Vec<_> = reports
            .iter()
            .filter_map(|m| Self::live_request(plan, &[m]))
            .collect();
        jobs.sort_unstable();
        jobs.dedup();
        if jobs.is_empty() {
            Self::assess_job(club, date, player_id, room, minutes, None, &reports);
        } else {
            for id in jobs {
                let Some(request) = plan.transfer_requests.iter().find(|r| r.id == id) else {
                    continue;
                };
                let reports: Vec<_> = reports
                    .iter()
                    .copied()
                    .filter(|m| m.supports_request(id, request.duty))
                    .collect();
                Self::assess_job(club, date, player_id, room, minutes, Some(id), &reports);
            }
        }
    }

    fn assess_job(
        club: &Club,
        date: NaiveDate,
        player_id: &u32,
        room: &MeetingRoom<'_>,
        minutes: &mut MeetingMinutes,
        request_id: Option<u32>,
        monitorings: &[&ScoutPlayerMonitoring],
    ) {
        let plan = &club.transfer_plan;
        let voter_snapshots = room.voters;
        let data_analyst_skill = room.data_analyst_skill;
        let agenda_request_ids = &mut minutes.agenda_request_ids;
        let staff_events = &mut minutes.staff_events;
        let rejections = &mut minutes.rejections;
        let promotions = &mut minutes.promotions;
        let votes = &mut minutes.votes;
        let decisions = &mut minutes.decisions;
        if let Some(id) = request_id
            && !agenda_request_ids.contains(&id)
        {
            agenda_request_ids.push(id);
        }

        // Aggregate role-fit, fee, etc from the strongest
        // monitoring so the dossier reflects the best-informed
        // scout's read.
        let strongest = Self::strongest_monitoring(monitorings);
        let estimated_fee = Self::monitored_fee(plan, *player_id, strongest);
        let assessed_ability = Self::monitored_ability(plan, *player_id, strongest);
        let role_fit = strongest.map(|m| m.role_fit).unwrap_or(1.0);
        let risk_flag_count = strongest.map(|m| m.risk_flags.len() as u8).unwrap_or(0);
        let budget_fit = (estimated_fee / Self::allocated_budget(plan, request_id)) as f32;

        // Cast a vote for each scout monitoring this player.
        let PlayerVoting {
            consensus_score,
            chief_scout_support,
            player_votes,
            total_weight,
        } = Self::poll_the_room(
            monitorings,
            voter_snapshots,
            budget_fit,
            *player_id,
            date,
            staff_events,
        );

        let Consensus {
            score: consensus_score,
            data_support,
            board_risk_score,
        } = Self::weigh_consensus(
            consensus_score,
            &player_votes,
            data_analyst_skill,
            assessed_ability,
            risk_flag_count,
            budget_fit,
            chief_scout_support,
            total_weight,
        );

        let split = player_votes.iter().any(|v| v.score > 0.0)
            && player_votes.iter().any(|v| v.score < 0.0);
        let decision = Self::chair_decides(
            club,
            *player_id,
            &MeetingCase {
                consensus_score,
                budget_fit,
                risk_flag_count,
                board_risk_score,
                data_support,
                chief_scout_support,
                estimated_fee,
                assessed_ability,
                role_fit,
                request_id,
                monitorings,
                split,
            },
            rejections,
            promotions,
        );

        debug!(
            "Recruitment meeting (club {}): player {} -> {:?} (consensus {:.2}, votes {})",
            club.id,
            *player_id,
            decision.decision,
            consensus_score,
            player_votes.len()
        );

        votes.extend(player_votes);
        decisions.push(decision);
    }

    /// The live transfer request this name is tied to, if any. Pick the
    /// first active request in the player's position group (we already
    /// restrict by group when assigning scouts, so this is essentially an
    /// alignment check). The stamped linkage must still point at a LIVE
    /// request — a need fulfilled by another signing (or vetoed) while the
    /// monitoring ran would otherwise get this player promoted onto its
    /// shortlist and pursued for an already-filled hole.
    fn live_request(
        plan: &ClubTransferPlan,
        monitorings: &[&ScoutPlayerMonitoring],
    ) -> Option<u32> {
        monitorings
            .iter()
            .filter_map(|m| m.transfer_request_id)
            .find(|id| {
                plan.transfer_requests.iter().any(|r| {
                    r.id == *id
                        && r.status != TransferRequestStatus::Fulfilled
                        && r.status != TransferRequestStatus::Abandoned
                })
            })
            .or_else(|| {
                // Shadow / staff-recommendation paths: align via the
                // assignment that surfaced the monitoring. Prefer the
                // request that commissioned that assignment; only if
                // it has since closed, scan for another open request
                // in the group whose age band overlaps the one the
                // player was observed under — group alone would let
                // a veteran watched for QualityUpgrade land on a
                // DevelopmentSigning shortlist.
                let origin = monitorings.first().and_then(|m| {
                    plan.scouting_assignments
                        .iter()
                        .find(|a| Some(a.id) == m.origin_assignment_id)
                });
                if let Some(origin) = origin {
                    let commissioned = plan.transfer_requests.iter().find(|r| {
                        r.id == origin.transfer_request_id
                            && r.status != TransferRequestStatus::Fulfilled
                            && r.status != TransferRequestStatus::Abandoned
                    });
                    commissioned
                        .or_else(|| {
                            plan.transfer_requests.iter().find(|r| {
                                r.position.position_group()
                                    == origin.target_position.position_group()
                                    && r.status != TransferRequestStatus::Fulfilled
                                    && r.status != TransferRequestStatus::Abandoned
                                    && r.duty == origin.duty
                                    && r.preferred_age_min <= origin.preferred_age_max
                                    && origin.preferred_age_min <= r.preferred_age_max
                            })
                        })
                        .map(|r| r.id)
                } else {
                    None
                }
            })
    }

    fn strongest_monitoring<'a>(
        monitorings: &'a [&'a ScoutPlayerMonitoring],
    ) -> Option<&'a ScoutPlayerMonitoring> {
        monitorings
            .iter()
            .max_by(|a, b| {
                a.has_source()
                    .cmp(&b.has_source())
                    .then_with(|| a.confidence.total_cmp(&b.confidence))
                    .then_with(|| b.scout_staff_id.cmp(&a.scout_staff_id))
            })
            .copied()
    }

    /// The fee the department believes he would cost: the best-informed
    /// scout's number, falling back to a staff recommendation or a shadow
    /// report.
    fn monitored_fee(
        plan: &ClubTransferPlan,
        player_id: u32,
        strongest: Option<&ScoutPlayerMonitoring>,
    ) -> f64 {
        strongest
            .map(|m| m.estimated_value)
            .or_else(|| {
                plan.staff_recommendations
                    .iter()
                    .find(|r| r.player_id == player_id)
                    .map(|r| r.estimated_fee)
            })
            .or_else(|| {
                plan.shadow_reports
                    .iter()
                    .find(|s| s.report.player_id == player_id)
                    .map(|s| s.report.estimated_value)
            })
            .unwrap_or(0.0)
    }

    /// The ability the department believes it is getting, with the same
    /// fallbacks the fee uses.
    fn monitored_ability(
        plan: &ClubTransferPlan,
        player_id: u32,
        strongest: Option<&ScoutPlayerMonitoring>,
    ) -> u8 {
        strongest
            .map(|m| m.current_assessed_ability)
            .or_else(|| {
                plan.staff_recommendations
                    .iter()
                    .find(|r| r.player_id == player_id)
                    .map(|r| r.assessed_ability)
            })
            .or_else(|| {
                plan.shadow_reports
                    .iter()
                    .find(|s| s.report.player_id == player_id)
                    .map(|s| s.report.assessed_ability)
            })
            .unwrap_or(0)
    }

    /// Budget allocation for the linked request.
    fn allocated_budget(plan: &ClubTransferPlan, request_id: Option<u32>) -> f64 {
        request_id
            .and_then(|id| plan.transfer_requests.iter().find(|r| r.id == id))
            .map(|r| r.budget_allocation.max(1.0))
            .unwrap_or(plan.total_budget.max(1.0))
    }

    /// The room's votes on one name, weighted by whose eye each belongs to.
    fn poll_the_room(
        monitorings: &[&ScoutPlayerMonitoring],
        voter_snapshots: &[ScoutSnapshot],
        budget_fit: f32,
        player_id: u32,
        date: NaiveDate,
        staff_events: &mut Vec<(u32, StaffEventType)>,
    ) -> PlayerVoting {
        let mut consensus_score: f32 = 0.0;
        let mut chief_scout_support = false;
        let mut player_votes: Vec<ScoutVote> = Vec::new();
        let mut total_weight: f32 = 0.0;
        for m in monitorings {
            let scout = match voter_snapshots
                .iter()
                .find(|s| s.staff_id == m.scout_staff_id)
            {
                Some(s) => *s,
                None => continue,
            };
            let (choice, reason) = MeetingOutcome::vote_from_monitoring(m, &scout, budget_fit);
            let mut weight = choice.weight();
            // Confidence dampens the vote — a low-confidence
            // approval doesn't count for as much as a deeply
            // informed one.
            weight *= m.confidence.max(0.4);
            // Determination amplifies a touch.
            weight *= 1.0 + (scout.determination as f32 / 80.0).min(0.25);
            if scout.is_chief {
                weight *= 1.5;
                if matches!(
                    choice,
                    ScoutVoteChoice::Approve | ScoutVoteChoice::StrongApprove
                ) {
                    chief_scout_support = true;
                }
            }
            let score = weight.clamp(-3.0, 3.0);
            consensus_score += score;
            total_weight += weight.abs();
            let vote = ScoutVote {
                basis: m.basis.clone(),
                scout_staff_id: scout.staff_id,
                player_id,
                vote: choice,
                score,
                confidence: m.confidence,
                reason,
                date,
            };
            player_votes.push(vote);
            // Surface a small staff event for the casting scout.
            let event = match choice {
                ScoutVoteChoice::StrongApprove | ScoutVoteChoice::Approve => {
                    StaffEventType::TargetRecommended
                }
                ScoutVoteChoice::Reject => StaffEventType::TargetRejected,
                _ => StaffEventType::RecruitmentMeeting,
            };
            staff_events.push((scout.staff_id, event));
        }

        PlayerVoting {
            consensus_score,
            chief_scout_support,
            player_votes,
            total_weight,
        }
    }

    /// What the chair makes of the raw vote before deciding: a heavy split
    /// knocks the consensus down, the analyst adds a flat nudge when he has
    /// one, and the risk score prices what the board is being asked for.
    fn weigh_consensus(
        mut consensus_score: f32,
        player_votes: &[ScoutVote],
        data_analyst_skill: Option<u8>,
        assessed_ability: u8,
        risk_flag_count: u8,
        budget_fit: f32,
        chief_scout_support: bool,
        total_weight: f32,
    ) -> Consensus {
        // Penalise heavy split — if half the votes are positive
        // and half negative, knock the consensus down.
        if !player_votes.is_empty() {
            let pos: f32 = player_votes
                .iter()
                .filter(|v| v.score > 0.0)
                .map(|v| v.score)
                .sum();
            let neg: f32 = player_votes
                .iter()
                .filter(|v| v.score < 0.0)
                .map(|v| v.score.abs())
                .sum();
            if pos > 0.0 && neg > 0.0 {
                let split_penalty = pos.min(neg) * 0.6;
                consensus_score -= split_penalty;
            }
        }

        // Data analyst soft signal — a flat boost if the data
        // shop's ability score is high and the player profile
        // numerically supports it. Doesn't override scout votes
        // but lifts close-call cases.
        let mut data_support = false;
        if let Some(da_skill) = data_analyst_skill {
            let skill_floor = 11; // ~mid-tier analytics shop
            if da_skill >= skill_floor && assessed_ability >= 100 {
                data_support = true;
                consensus_score += 0.4 + (da_skill as f32 - skill_floor as f32) * 0.05;
            }
        }

        // Board risk score — used by the dossier later. Higher
        // means more friction at the board level.
        let mut board_risk: f32 = 0.0;
        board_risk += (risk_flag_count as f32) * 0.15;
        if budget_fit > 1.2 {
            board_risk += (budget_fit - 1.2) * 0.6;
        }
        if !chief_scout_support {
            board_risk += 0.1;
        }
        if total_weight < 1.5 {
            // Thin discussion — board will be cautious.
            board_risk += 0.1;
        }
        let board_risk_score = board_risk.clamp(0.0, 1.5);

        Consensus {
            score: consensus_score,
            data_support,
            board_risk_score,
        }
    }

    /// The chair's call, driven by consensus and risk: reject him, watch him,
    /// put him on the shortlist, or ask the board for the money.
    fn chair_decides(
        club: &Club,
        player_id: u32,
        case: &MeetingCase<'_>,
        rejections: &mut Vec<(u32, i64)>,
        promotions: &mut Vec<PromotionPlan>,
    ) -> RecruitmentDecision {
        let plan = &club.transfer_plan;
        let consensus_score = case.consensus_score;
        let budget_fit = case.budget_fit;
        let risk_flag_count = case.risk_flag_count;
        let chief_scout_support = case.chief_scout_support;
        let estimated_fee = case.estimated_fee;
        let assessed_ability = case.assessed_ability;
        let request_id = case.request_id;
        // Decision logic — driven by consensus and risk.
        let active_request =
            request_id.and_then(|id| plan.transfer_requests.iter().find(|r| r.id == id));
        let priority_critical = active_request
            .map(|r| matches!(r.priority, TransferNeedPriority::Critical))
            .unwrap_or(false);

        let (mut decision_type, mut reason_key) = case.recommendation(priority_critical);

        let lead = Self::strongest_monitoring(case.monitorings);
        let mut basis = lead.and_then(|m| m.basis.clone());
        Self::apply_confidence_gate(
            case,
            lead,
            active_request,
            &mut decision_type,
            &mut reason_key,
            &mut basis,
        );

        let reading = plan.file_reading(player_id).copied();
        Self::apply_reading_gate(&mut decision_type, &mut reason_key, reading);

        // For Reject decisions, push onto the rejection blocklist for the
        // standard window (so re-scouting doesn't re-flag).
        if matches!(decision_type, RecruitmentDecisionType::Reject) {
            rejections.push((player_id, 6));
        }

        // For shortlist promotions / board asks / direct negotiations, queue
        // the candidate up for the pass-2 mutation.
        if matches!(
            decision_type,
            RecruitmentDecisionType::PromoteToShortlist
                | RecruitmentDecisionType::AskBoardApproval
                | RecruitmentDecisionType::StartNegotiation
        ) && let Some(req_id) = request_id
            && let Some(reading) = reading
        {
            let lead_scout = lead.map(|m| m.scout_staff_id);
            promotions.push(PromotionPlan {
                basis: basis.clone(),
                player_id,
                request_id: req_id,
                consensus_score,
                estimated_fee,
                assessed_ability,
                role_fit: case.role_fit,
                risk_flag_count,
                chief_scout_support,
                lead_scout_staff_id: lead_scout,
                reading,
            });
        }

        RecruitmentDecision {
            basis,
            player_id,
            transfer_request_id: request_id,
            decision: decision_type,
            consensus_score,
            chief_scout_support,
            data_support: case.data_support,
            board_risk_score: case.board_risk_score,
            budget_fit,
            reason_key,
        }
    }

    /// The room votes; the department's last reading of the move says how far
    /// the vote may take it. A vote the reading does not allow leaves the file
    /// as it is, to be watched further.
    fn apply_confidence_gate(
        case: &MeetingCase<'_>,
        lead: Option<&ScoutPlayerMonitoring>,
        active_request: Option<&TransferRequest>,
        decision_type: &mut RecruitmentDecisionType,
        reason_key: &mut &'static str,
        basis: &mut Option<ReportBasis>,
    ) {
        if !matches!(*decision_type, RecruitmentDecisionType::Reject)
            && (case.split || lead.is_none_or(|m| !m.has_source() || m.confidence < 0.45))
        {
            *decision_type = RecruitmentDecisionType::KeepMonitoring;
            *reason_key = "meeting_reason_split_or_insufficient_confidence";
            if let Some(basis) = basis {
                if case.split {
                    basis.question = Some("sc_watch_duty");
                } else {
                    basis.question.get_or_insert("sc_watch_minutes");
                }
            }
        }
        if lead.is_some_and(|m| m.source == ScoutMonitoringSource::StaffRecommendation)
            && active_request.is_none_or(|r| {
                basis.as_ref().is_none_or(|b| {
                    b.advice.is_none()
                        || b.reason.as_ref() != Some(&r.reason)
                        || b.duty != r.duty
                        || b.question.is_some()
                })
            })
            && !matches!(*decision_type, RecruitmentDecisionType::Reject)
        {
            *decision_type = RecruitmentDecisionType::KeepMonitoring;
            *reason_key = "meeting_reason_split_or_insufficient_confidence";
        }
    }

    /// The file reading caps what the meeting may recommend: no negotiation
    /// without `Negotiate`, no shortlist or board ask without `Shortlist`.
    fn apply_reading_gate(
        decision_type: &mut RecruitmentDecisionType,
        reason_key: &mut &'static str,
        reading: Option<FileReading>,
    ) {
        let allows = |action: PursuitAction| reading.is_some_and(|r| r.allows(action));
        if matches!(*decision_type, RecruitmentDecisionType::StartNegotiation)
            && !allows(PursuitAction::Negotiate)
        {
            *decision_type = RecruitmentDecisionType::PromoteToShortlist;
            *reason_key = "meeting_reason_consensus_signing";
        }
        if matches!(
            *decision_type,
            RecruitmentDecisionType::PromoteToShortlist | RecruitmentDecisionType::AskBoardApproval
        ) && !allows(PursuitAction::Shortlist)
        {
            *decision_type = RecruitmentDecisionType::KeepMonitoring;
            *reason_key = "meeting_reason_split_or_insufficient_confidence";
        }
    }
}

/// What a recruitment meeting does with its own conclusions: how a
/// scout's monitoring row becomes a vote, and how a promoted player
/// reaches the shortlist.
struct MeetingOutcome;

impl MeetingOutcome {
    /// Promotion handler — adds the player to the relevant shortlist if
    /// not already present. If the shortlist exists, the candidate is
    /// inserted with a meeting-stamped score multiplier reflecting the
    /// scout consensus. If no shortlist exists yet we create one (mirrors
    /// the staff-recommendation path).
    fn apply_promotion(plan: &mut ClubTransferPlan, promo: PromotionPlan) {
        let request_exists = plan
            .transfer_requests
            .iter()
            .any(|r| r.id == promo.request_id);
        if !request_exists {
            return;
        }
        // Score: weighted by consensus and role fit; risk flags reduce score.
        let consensus_factor = (promo.consensus_score / 4.0).clamp(0.0, 1.5);
        let role_factor = promo.role_fit.clamp(0.5, 1.25);
        let risk_factor = (1.0 - (promo.risk_flag_count as f32) * 0.06).max(0.5);
        let chief_factor = if promo.chief_scout_support { 1.05 } else { 1.0 };
        let score = ((promo.assessed_ability as f32 / 200.0) + 0.25 + consensus_factor)
            * role_factor
            * risk_factor
            * chief_factor;
        let candidate = ShortlistCandidate {
            basis: promo.basis.clone(),
            player_id: promo.player_id,
            score,
            estimated_fee: promo.estimated_fee,
            status: ShortlistCandidateStatus::Available,
        };
        let _ = promo.lead_scout_staff_id; // reserved for future shortlist surface

        // Insert AT the pursuit cursor so the meeting's pick is pursued
        // next. Re-sorting the whole vec corrupted the position-based cursor
        // mid-window: already-tried candidates shifted past the cursor and
        // were re-approached, while the promoted candidate could land BEHIND
        // it — promoted yet never pursued.
        let cursor = plan
            .shortlists
            .iter()
            .find(|s| s.transfer_request_id == promo.request_id)
            .map(|s| s.current_pursuit_index.min(s.candidates.len()));
        let allocation = plan
            .transfer_requests
            .iter()
            .find(|r| r.id == promo.request_id)
            .map(|r| r.budget_allocation)
            .unwrap_or(promo.estimated_fee);
        let opened = cursor.is_none();
        if plan.shortlist(
            promo.reading,
            promo.request_id,
            allocation,
            candidate,
            cursor,
        ) && opened
        {
            // Move the request status forward so downstream sees a shortlist.
            if let Some(req) = plan
                .transfer_requests
                .iter_mut()
                .find(|r| r.id == promo.request_id)
                && matches!(
                    req.status,
                    TransferRequestStatus::Pending | TransferRequestStatus::ScoutingActive
                )
            {
                req.status = TransferRequestStatus::Shortlisted;
            }
        }
    }

    /// Translate a single scout's monitoring row into a vote choice + reason.
    /// Pure function — no side effects, easy to unit test independently.
    fn vote_from_monitoring(
        m: &ScoutPlayerMonitoring,
        scout: &ScoutSnapshot,
        budget_fit: f32,
    ) -> (ScoutVoteChoice, ScoutVoteReason) {
        if m.confidence < 0.45 && m.attended_fixtures.len() < 3 {
            return (
                ScoutVoteChoice::NeedsMoreInfo,
                ScoutVoteReason::InsufficientConfidence,
            );
        }
        if m.risk_flags.contains(&ReportRiskFlag::CurrentlyInjured) {
            return (ScoutVoteChoice::Monitor, ScoutVoteReason::InjuryConcern);
        }
        if m.risk_flags.contains(&ReportRiskFlag::WageDemands) && budget_fit > 1.4 {
            return (ScoutVoteChoice::Reject, ScoutVoteReason::WageConcern);
        }
        if budget_fit > 2.0 {
            return (ScoutVoteChoice::Reject, ScoutVoteReason::TooExpensive);
        }
        if m.risk_flags.contains(&ReportRiskFlag::PoorAttitude) && scout.discipline >= 12 {
            return (ScoutVoteChoice::Reject, ScoutVoteReason::PoorAttitude);
        }

        // Role fit drives the headline judgement. Tactical knowledge
        // sharpens the read so a high-tactical scout is more confident
        // about a marginal fit.
        let tactical_lift = scout.tactical_knowledge as f32 / 30.0; // ~0.0..0.67
        let effective_fit = m.role_fit + tactical_lift * 0.05;

        if effective_fit < 0.85 && scout.adaptability < 12 {
            return (ScoutVoteChoice::Reject, ScoutVoteReason::PoorRoleFit);
        }

        let immediate = m
            .basis
            .as_ref()
            .and_then(|b| b.reason.as_ref())
            .is_some_and(|r| RecruitmentHorizon::for_reason(r) == RecruitmentHorizon::Immediate);
        let growth = if immediate {
            0.0
        } else {
            m.role_at_observation.map_or(0.0, |r| r.supported_growth())
        };

        // Strong-approval gates: high effective fit, healthy assessed
        // ability, no significant risks. Strict scouts (high discipline)
        // still vote Approve rather than StrongApprove unless the gap
        // between need and player is generous.
        if effective_fit >= 1.05 && m.confidence >= 0.7 && m.risk_flags.is_empty() {
            // High-assessed / high-potential player → StrongApprove.
            if growth > 8.0 {
                return (
                    ScoutVoteChoice::StrongApprove,
                    ScoutVoteReason::HighPotential,
                );
            }
            if m.current_assessed_ability >= 130 {
                return (ScoutVoteChoice::StrongApprove, ScoutVoteReason::ReadyNow);
            }
            if budget_fit < 0.7 {
                return (
                    ScoutVoteChoice::StrongApprove,
                    ScoutVoteReason::ValueOpportunity,
                );
            }
        }

        if effective_fit >= 1.0 && m.confidence >= 0.55 {
            return (ScoutVoteChoice::Approve, ScoutVoteReason::RoleFit);
        }

        // Moderate signals — keep monitoring.
        if growth > 12.0 && m.confidence >= 0.5 {
            return (ScoutVoteChoice::Monitor, ScoutVoteReason::HighPotential);
        }
        let _ = scout.judging_ability;
        let _ = scout.judging_potential;
        let _ = IntegerUtils::random(0, 1); // reserved for future stochastic tilt

        (
            ScoutVoteChoice::Monitor,
            ScoutVoteReason::InsufficientConfidence,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transfers::scouting::recruitment::ScoutMonitoringSource;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    fn baseline_scout(staff_id: u32) -> ScoutSnapshot {
        ScoutSnapshot {
            staff_id,
            is_chief: false,
            judging_ability: 14,
            judging_potential: 14,
            discipline: 12,
            adaptability: 14,
            determination: 14,
            tactical_knowledge: 13,
        }
    }

    fn fresh_monitoring(scout_id: u32, player_id: u32) -> ScoutPlayerMonitoring {
        let mut m = ScoutPlayerMonitoring::new(
            1,
            scout_id,
            player_id,
            ScoutMonitoringSource::TransferRequest,
            d(2026, 6, 1),
        );
        // Five observations - strong confidence
        for _ in 0..5 {
            m.record_observation(
                140,
                150,
                0.9,
                1.1,
                5_000_000.0,
                vec![],
                d(2026, 6, 5),
                false,
            );
        }
        m
    }

    #[test]
    fn strong_fit_high_confidence_yields_strong_approve_or_approve() {
        let scout = baseline_scout(1);
        let m = fresh_monitoring(1, 99);
        let (choice, _) = MeetingOutcome::vote_from_monitoring(&m, &scout, 0.6);
        assert!(matches!(
            choice,
            ScoutVoteChoice::StrongApprove | ScoutVoteChoice::Approve
        ));
    }

    #[test]
    fn injury_flag_yields_monitor_not_reject() {
        let scout = baseline_scout(1);
        let mut m = fresh_monitoring(1, 99);
        m.risk_flags = vec![ReportRiskFlag::CurrentlyInjured];
        let (choice, _) = MeetingOutcome::vote_from_monitoring(&m, &scout, 0.6);
        assert_eq!(choice, ScoutVoteChoice::Monitor);
    }

    #[test]
    fn poor_role_fit_with_low_adaptability_rejects() {
        let mut scout = baseline_scout(1);
        scout.adaptability = 8;
        let mut m = fresh_monitoring(1, 99);
        m.role_fit = 0.7;
        let (choice, reason) = MeetingOutcome::vote_from_monitoring(&m, &scout, 0.6);
        assert_eq!(choice, ScoutVoteChoice::Reject);
        assert_eq!(reason, ScoutVoteReason::PoorRoleFit);
    }

    #[test]
    fn over_budget_rejects() {
        let scout = baseline_scout(1);
        let m = fresh_monitoring(1, 99);
        let (choice, reason) = MeetingOutcome::vote_from_monitoring(&m, &scout, 2.5);
        assert_eq!(choice, ScoutVoteChoice::Reject);
        assert_eq!(reason, ScoutVoteReason::TooExpensive);
    }

    #[test]
    fn low_observation_count_yields_needs_more_info() {
        let scout = baseline_scout(1);
        let mut m = ScoutPlayerMonitoring::new(
            1,
            1,
            99,
            ScoutMonitoringSource::TransferRequest,
            d(2026, 6, 1),
        );
        m.record_observation(
            120,
            130,
            0.4,
            1.0,
            1_000_000.0,
            vec![],
            d(2026, 6, 1),
            false,
        );
        let (choice, _) = MeetingOutcome::vote_from_monitoring(&m, &scout, 0.6);
        assert_eq!(choice, ScoutVoteChoice::NeedsMoreInfo);
    }
}

#[cfg(test)]
mod chair_reading_tests {
    use super::*;
    use crate::PlayerPositionType;
    use crate::club::player::statistics::RecruitmentExperience;
    use crate::transfers::gate::{TransferMoveStage, TransferPlausibilityReason};
    use crate::transfers::pipeline::{FileObservation, TransferNeedReason, TransferRequest};
    use crate::transfers::scouting::recruitment::ScoutMonitoringSource;
    use crate::transfers::tests::kit::{TestClub, TestDate, TestPlayer};

    const PLAYER: u32 = 99;
    const REQUEST: u32 = 5;

    struct Fx;

    impl Fx {
        /// A club with one open request and a file on him read at
        /// `stage`, stopped by `reason`.
        fn club(
            priority: TransferNeedPriority,
            stage: TransferMoveStage,
            reason: Option<TransferPlausibilityReason>,
        ) -> Club {
            let mut club = TestClub::new(1).reputation(2_000).build();
            club.transfer_plan
                .transfer_requests
                .push(TransferRequest::new(
                    REQUEST,
                    PlayerPositionType::MidfielderCenter,
                    priority,
                    TransferNeedReason::QualityUpgrade,
                    90,
                    110,
                    1_000_000.0,
                ));
            club.transfer_plan.keep_file(
                FileReading {
                    stage,
                    stopped_by: reason,
                    read_on: TestDate::today(),
                },
                FileObservation {
                    scout_staff_id: 1,
                    player_id: PLAYER,
                    source: ScoutMonitoringSource::TransferRequest,
                    transfer_request_id: Some(REQUEST),
                    origin_assignment_id: None,
                    region: None,
                    assessed_ability: 140,
                    assessed_potential: 150,
                    confidence: 0.9,
                    role_fit: 1.1,
                    estimated_value: 900_000.0,
                    risk_flags: Vec::new(),
                    is_match: false,
                },
                TestDate::today(),
            );
            let player = TestPlayer::new(PLAYER)
                .position(PlayerPositionType::MidfielderCenter)
                .ability(140)
                .proven()
                .build();
            let evidence = RecruitmentExperience::read(&player, TestDate::today())
                .sample()
                .unwrap()
                .clone();
            club.transfer_plan.scout_monitoring[0].appearance_at_discovery =
                Some((TestDate::today(), evidence));
            club
        }

        /// The room's verdict on him: `consensus` with the chief behind it,
        /// at a fee inside the allocation.
        fn decide(club: &Club, consensus: f32) -> (RecruitmentDecision, Vec<PromotionPlan>) {
            let monitorings = club.transfer_plan.monitorings_for_player(PLAYER);
            let case = MeetingCase {
                consensus_score: consensus,
                budget_fit: 0.9,
                risk_flag_count: 0,
                board_risk_score: 0.2,
                data_support: true,
                chief_scout_support: true,
                estimated_fee: 900_000.0,
                assessed_ability: 140,
                role_fit: 1.1,
                request_id: Some(REQUEST),
                monitorings: &monitorings,
                split: false,
            };
            let mut rejections = Vec::new();
            let mut promotions = Vec::new();
            let decision =
                MeetingPass::chair_decides(club, PLAYER, &case, &mut rejections, &mut promotions);
            (decision, promotions)
        }
    }

    #[test]
    fn disagreement_keeps_the_job_and_the_fixture_on_file_for_another_viewing() {
        let date = TestDate::today();
        let mut club = Fx::club(
            TransferNeedPriority::Important,
            TransferMoveStage::CanCompleteMove,
            None,
        );
        let mut chief = club.transfer_plan.scout_monitoring[0].clone();
        let duty = club.transfer_plan.transfer_requests[0].duty;
        chief.basis = Some(ReportBasis {
            current: None,
            projection: None,
            fixture: None,
            advice: None,
            observer: Some(1),
            date,
            duty,
            reason: Some(TransferNeedReason::QualityUpgrade),
            evidence: chief
                .appearance_at_discovery
                .as_ref()
                .map(|(_, e)| e.clone()),
            attended: true,
            question: None,
            confidence: chief.confidence,
        });
        let mut other = chief.clone();
        other.scout_staff_id = 2;
        other.basis.as_mut().unwrap().observer = Some(2);
        other.role_fit = 0.60;
        club.transfer_plan.scout_monitoring = vec![chief, other];
        let voters = [1, 2].map(|id| ScoutSnapshot {
            staff_id: id,
            is_chief: id == 1,
            judging_ability: 17,
            judging_potential: 16,
            discipline: 15,
            adaptability: 7,
            determination: 16,
            tactical_knowledge: 15,
        });
        let room = MeetingRoom {
            voters: &voters,
            data_analyst_skill: Some(15),
        };
        let mut minutes = MeetingMinutes::default();
        MeetingPass::table_player(&club, date, &PLAYER, &room, &mut minutes);
        assert!(minutes.votes.iter().all(|v| {
            v.basis
                .as_ref()
                .is_some_and(|b| b.duty == duty && b.observer == Some(v.scout_staff_id))
        }));
        assert!(
            minutes.votes.iter().any(|v| v.score < 0.0)
                && minutes.votes.iter().any(|v| v.score > 0.0)
        );
        let decision = &minutes.decisions[0];
        assert_eq!(decision.decision, RecruitmentDecisionType::KeepMonitoring);
        assert_eq!(
            decision.basis.as_ref().unwrap().question,
            Some("sc_watch_duty")
        );
        assert!(minutes.promotions.is_empty());
        club.transfer_plan.scout_monitoring[1].role_fit = 1.22;
        let mut agreement = MeetingMinutes::default();
        MeetingPass::table_player(&club, date, &PLAYER, &room, &mut agreement);
        MeetingOutcome::apply_promotion(
            &mut club.transfer_plan,
            agreement.promotions.pop().unwrap(),
        );
        let rank = &club.transfer_plan.shortlists[0].candidates[0];
        let basis = rank.basis.as_ref().unwrap();
        assert_eq!(
            (basis.duty, basis.confidence, basis.reason.as_ref()),
            (duty, 0.9, Some(&TransferNeedReason::QualityUpgrade))
        );
        assert!(
            basis
                .evidence
                .as_ref()
                .unwrap()
                .example
                .context
                .fixture_id
                .is_some()
        );
    }

    #[test]
    fn a_well_rated_player_his_club_will_not_release_is_not_shortlisted() {
        let club = Fx::club(
            TransferNeedPriority::Important,
            TransferMoveStage::CanScoutQuietly,
            Some(TransferPlausibilityReason::ImportantPlayerAtMuchStrongerClub),
        );

        let (decision, promotions) = Fx::decide(&club, 2.2);

        assert_eq!(decision.decision, RecruitmentDecisionType::KeepMonitoring);
        assert!(promotions.is_empty());
        assert_eq!(club.transfer_plan.monitorings_for_player(PLAYER).len(), 1);
    }

    #[test]
    fn a_critical_need_does_not_open_talks_the_gate_would_refuse() {
        let club = Fx::club(
            TransferNeedPriority::Critical,
            TransferMoveStage::CanShowPublicInterest,
            Some(TransferPlausibilityReason::UnaffordableFee),
        );

        let (decision, promotions) = Fx::decide(&club, 3.0);

        assert_ne!(decision.decision, RecruitmentDecisionType::StartNegotiation);
        assert_eq!(
            decision.decision,
            RecruitmentDecisionType::PromoteToShortlist
        );
        assert_eq!(promotions.len(), 1);
    }

    #[test]
    fn a_critical_need_opens_talks_the_reading_allows() {
        let club = Fx::club(
            TransferNeedPriority::Critical,
            TransferMoveStage::CanCompleteMove,
            None,
        );

        let (decision, _) = Fx::decide(&club, 3.0);

        assert_eq!(decision.decision, RecruitmentDecisionType::StartNegotiation);
    }

    #[test]
    fn a_player_with_no_reading_is_only_watched() {
        let mut club = Fx::club(
            TransferNeedPriority::Critical,
            TransferMoveStage::CanCompleteMove,
            None,
        );
        club.transfer_plan.file_readings.clear();

        let (decision, promotions) = Fx::decide(&club, 3.0);

        assert_eq!(decision.decision, RecruitmentDecisionType::KeepMonitoring);
        assert!(promotions.is_empty());
    }
}
