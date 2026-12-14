use super::jobs::AdviceJobs;
use crate::club::staff::coach::projection::ArrivalCandidate;
use crate::club::staff::perception::{CoachProfile, FootballObserver, RoleAssessment};
use crate::r#match::squad::selection::TacticalDuty;
use crate::transfers::gate::build::Suitor;
use crate::transfers::pipeline::RecruitmentHorizon;
use crate::transfers::pipeline::{
    PlayerSummary, RecommendationSource, ReportBasis, ShortlistCandidate, StaffRecommendation,
    TransferNeedReason, TransferRequest,
};
use crate::transfers::scouting::brief::{FollowUp, ScoutingJob};
use crate::transfers::scouting::config::ScoutingConfig;
use crate::transfers::squad::arrival::ArrivalProjection;
use crate::{Club, Country, PlayerPositionType, PlayerSquadStatus};
use chrono::NaiveDate;

/// The tip that brought the player to the club, retained on the completed move.
#[derive(Clone, Debug, PartialEq)]
pub struct AdviceOrigin {
    /// The staff member who filed the tip.
    pub staff: u32,
    /// The channel the tip came through.
    pub source: RecommendationSource,
    /// The day the tip was filed.
    pub filed: NaiveDate,
}

/// How a dated staff report bears on the job its candidate is attached to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AdviceSupport {
    /// No report backs this candidate; ordinary scouting and the board decide.
    #[default]
    NotAdvised,
    /// A report exists but no longer supports the candidate, job or terms.
    Unsupported,
    /// The report supports the candidate, job and promised terms as they stand.
    Supported,
}

/// The observer's reading and the job to which it applies. The request keeps
/// the sporting purpose even when its alternatives came from different staff.
#[derive(Clone, Debug)]
pub struct AdviceReport {
    pub origin: AdviceOrigin,
    pub(crate) role: RoleAssessment,
    pub(crate) candidate: ArrivalCandidate,
    pub(crate) position: PlayerPositionType,
    pub(crate) promise: PlayerSquadStatus,
    pub(crate) team: Option<u32>,
    pub(crate) due: Option<NaiveDate>,
}

impl AdviceReport {
    /// `NotAdvised` leaves an ordinary scout/market case to its existing hearing.
    pub(crate) fn support(
        country: &Country,
        club: &Club,
        r: &TransferRequest,
        top: &ShortlistCandidate,
        date: NaiveDate,
    ) -> AdviceSupport {
        if r.reason == TransferNeedReason::StaffRecommendation {
            return AdviceSupport::Unsupported;
        }
        let Some((basis, advice)) = top
            .basis
            .as_ref()
            .and_then(|b| b.advice.as_ref().map(|a| (b, a)))
        else {
            return if Self::needs_rebuild(club, r, top) {
                AdviceSupport::Unsupported
            } else {
                AdviceSupport::NotAdvised
            };
        };
        let observed = basis.evidence.as_ref().and_then(|e| e.example.context.date);
        let job = ScoutingJob::requested(r);
        let role = Self::latest_file(club, top.player_id, job, date)
            .filter(|(_, role)| role.latest_match > advice.role.latest_match)
            .map_or(advice.role, |(_, role)| role);
        let mut candidate = advice.candidate;
        candidate.level = role
            .for_shirt()
            .map_or(0, |reading| reading.level.round() as u8);
        let supported = advice.candidate.id == top.player_id
            && advice.position == r.position
            && advice.team == r.youth_team()
            && advice.promise == r.promised_status
            && advice.due == r.handover.map(|h| h.due)
            && basis.reason.as_ref() == Some(&r.reason)
            && basis.duty == r.duty
            && basis.observer.is_some()
            && basis.date <= date
            && observed.is_some_and(|d| d <= date)
            && basis.question.is_none()
            && job.follow_up(role) == FollowUp::Report
            && AdviceJobs::at(club, date).open(country, club, r, candidate, date);
        if supported {
            AdviceSupport::Supported
        } else {
            AdviceSupport::Unsupported
        }
    }

    fn needs_rebuild(club: &Club, request: &TransferRequest, top: &ShortlistCandidate) -> bool {
        request.reason == TransferNeedReason::StaffRecommendation
            || request.advice_opened.is_some()
            || (top.basis.is_none()
                && club
                    .transfer_plan
                    .staff_recommendations
                    .iter()
                    .any(|rec| rec.player_id == top.player_id))
    }

    fn named_candidate<'a>(
        club: &'a Club,
        request: &TransferRequest,
        player: u32,
    ) -> Option<&'a ShortlistCandidate> {
        club.transfer_plan
            .shortlists
            .iter()
            .find(|s| s.transfer_request_id == request.id)?
            .current_candidate()
            .filter(|c| c.player_id == player)
    }

    pub(crate) fn approved(
        country: &Country,
        club: &Club,
        r: &TransferRequest,
        player: u32,
        date: NaiveDate,
    ) -> bool {
        r.named_target == Some(player)
            && r.board_approved == Some(true)
            && Self::named_candidate(club, r, player).is_some_and(|c| {
                Self::support(country, club, r, c, date) == AdviceSupport::Supported
            })
    }

    pub(crate) fn still_agreed(country: &Country, negotiation: u32, date: NaiveDate) -> bool {
        let Some(talk) = country.transfer_market.negotiations.get(&negotiation) else {
            return false;
        };
        let legacy =
            talk.reason.key == TransferNeedReason::StaffRecommendation.as_signing_reason_key();
        let Some(club) = country.clubs.iter().find(|c| c.id == talk.buying_club_id) else {
            return !legacy && talk.reason.advice.is_none();
        };
        let request = talk.shortlist_request_id.and_then(|id| {
            club.transfer_plan
                .transfer_requests
                .iter()
                .find(|r| r.id == id)
        });
        let Some(r) = request else {
            return !legacy && talk.reason.advice.is_none();
        };
        let candidate = Self::named_candidate(club, r, talk.player_id);
        if talk.reason.advice.is_none() {
            return !legacy
                && r.reason != TransferNeedReason::StaffRecommendation
                && r.advice_opened.is_none()
                && !candidate.is_some_and(|c| {
                    Self::needs_rebuild(club, r, c)
                        || c.basis.as_ref().is_some_and(|b| b.advice.is_some())
                });
        }
        let current_origin = candidate
            .and_then(|c| c.basis.as_ref()?.advice.as_ref())
            .map(|report| &report.origin);
        let terms = talk.current_offer.personal_terms.as_ref();
        !legacy
            && current_origin.is_some()
            && current_origin == talk.reason.advice.as_ref()
            && AdviceJobs::live(r)
            && Self::approved(country, club, r, talk.player_id, date)
            && terms.is_some_and(|t| {
                t.youth_team == r.youth_team()
                    && ArrivalProjection::still_offered(country, club.id, t, date)
                    && t.squad_status_promise
                        .is_some_and(|promise| promise.as_squad_status() == r.promised_status)
                    && (r.youth_team().is_some()
                        || t.playing_time
                            .as_ref()
                            .is_some_and(|p| r.fits_shirt(p.position)))
            })
    }

    pub(crate) fn reading(
        club: &Club,
        observer: u32,
        home: u32,
        row: &PlayerSummary,
        position: PlayerPositionType,
        duty: TacticalDuty,
    ) -> RoleAssessment {
        let Some(staff) = club
            .teams
            .iter()
            .find_map(|team| team.staffs.find(observer))
        else {
            return RoleAssessment::default();
        };
        let knowledge = &staff.staff_attributes.knowledge;
        let familiarity = knowledge
            .familiarity_for(row.region)
            .max(knowledge.country_level(row.country_id));
        let penalty = ScoutingConfig::default()
            .region_penalty(home == row.country_id, familiarity > 0, familiarity)
            .max(1.0);
        let mut profile = CoachProfile::from_staff(staff);
        profile.judging_accuracy = f32::from(knowledge.judging_player_ability) / (20.0 * penalty);
        profile.potential_accuracy =
            f32::from(knowledge.judging_player_potential) / (20.0 * penalty);
        row.role(position, duty)
            .observed_by(FootballObserver::External(&profile), row.player_id)
    }

    fn latest_file(
        club: &Club,
        player: u32,
        job: ScoutingJob,
        date: NaiveDate,
    ) -> Option<(&ReportBasis, RoleAssessment)> {
        club.transfer_plan
            .scout_monitoring
            .iter()
            .filter(|m| m.player_id == player && m.last_observed <= date)
            .filter_map(|m| Some((m.basis.as_ref()?, m.role_at_observation?)))
            .filter(|(b, _)| {
                b.duty == job.duty
                    && b.advice.as_ref().is_none_or(|a| a.position == job.position)
                    && b.evidence.as_ref().is_some_and(|e| {
                        e.example
                            .position
                            .is_some_and(|p| p.position_group() == job.position.position_group())
                    })
            })
            .max_by_key(|(b, _)| (b.date, b.attended))
    }

    pub(crate) fn assess(
        club: &Club,
        suitor: &Suitor<'_>,
        row: &PlayerSummary,
        rec: &StaffRecommendation,
        request: &TransferRequest,
        date: NaiveDate,
    ) -> Option<(FollowUp, ReportBasis)> {
        let job = ScoutingJob::requested(request);
        let file = Self::latest_file(club, row.player_id, job, date);
        let public = Self::reading(
            club,
            rec.recommender_staff_id,
            suitor.country_id,
            row,
            job.position,
            job.duty,
        );
        let seen = suitor
            .tournaments
            .observed(&row.experience)
            .or_else(|| row.experience.sample())
            .or_else(|| row.youth.as_ref()?.sample());
        let (role, observer, observed, attended, evidence) = if let Some((b, role)) = file
            && public.latest_match <= role.latest_match
        {
            (role, b.observer?, b.date, b.attended, b.evidence.clone()?)
        } else {
            let evidence = seen?.clone();
            (
                public,
                rec.recommender_staff_id,
                public.latest_match?,
                false,
                evidence,
            )
        };
        let current = role.for_shirt()?;
        if observed > date || evidence.example.context.date.is_none_or(|d| d > date) {
            return None;
        }
        let mut decision = job.follow_up(role);
        if request.horizon() == RecruitmentHorizon::Development
            && row.age > request.preferred_age_max
            && role.supported_growth() < 1.0
        {
            decision = FollowUp::Pass;
        }
        if decision == FollowUp::Pass
            && current.confidence < 0.30
            && role.duty.is_some()
            && rec.assessed_ability >= request.min_ability
        {
            decision = FollowUp::Watch("sc_watch_duty");
        }
        let mut candidate = ArrivalCandidate::from_market(row);
        candidate.level = current.level.round() as u8;
        let origin = file
            .and_then(|(b, _)| {
                b.evidence
                    .as_ref()
                    .filter(|old| old.same_reading(&evidence))?;
                Some(b.advice.as_ref()?.origin.clone())
            })
            .unwrap_or_else(|| AdviceOrigin {
                staff: rec.recommender_staff_id,
                source: rec.source.clone(),
                filed: rec.date_recommended,
            });
        Some((
            decision,
            ReportBasis {
                current: role.for_shirt(),
                projection: role.projection(),
                fixture: file.and_then(|(b, _)| b.fixture).filter(|_| attended),
                advice: Some(Self {
                    origin,
                    role,
                    candidate,
                    position: job.position,
                    promise: request.promised_status.clone(),
                    team: request.youth_team(),
                    due: request.handover.map(|h| h.due),
                }),
                confidence: current.confidence,
                observer: Some(observer),
                date: observed,
                duty: job.duty,
                reason: Some(request.reason.clone()),
                evidence: Some(evidence),
                attended,
                question: match decision {
                    FollowUp::Watch(q) => Some(q),
                    _ => None,
                },
            },
        ))
    }
}
