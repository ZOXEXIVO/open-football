use super::{MatchScoutingStaged, MatchWatch};
use crate::club::player::mind::observation::CareerComparison;
use crate::club::player::statistics::RecruitmentObservation;
use crate::transfers::pipeline::{
    ClubTransferPlan, PlayerObservation, ScoutingAssignment, TransferRequestStatus,
};
use crate::transfers::view::player::SummaryClubContext;
use crate::{Country, Player};
use chrono::NaiveDate;

impl<'a> MatchWatch<'a> {
    /// Match the other club's actual lineup. A scheduled opponent or a
    /// second game at the same ground on the same day isn't enough.
    pub(super) fn opponents(&self, country: &'a Country, day: NaiveDate) -> Option<Self> {
        if !CareerComparison::enabled() || self.fixture.match_id.is_empty() {
            return None;
        }
        let team = country.team(self.fixture.rival_team_id)?;
        let club = country.club(team.club_id)?;
        let fixture = team.match_history.items().iter().rev().find(|f| {
            f.date.date() == day
                && f.match_id == self.fixture.match_id
                && f.rival_team_id == self.target_team.id
        })?;
        Some(Self {
            assignment: self.assignment,
            target_club: club,
            target_team: team,
            fixture,
            profile: self.profile.clone(),
            scout_name: self.scout_name.clone(),
            suitor: self.suitor,
            target_ctx: SummaryClubContext::of(country, club, day, false),
        })
    }

    pub(super) fn supports(
        &self,
        plan: &ClubTransferPlan,
        job: &ScoutingAssignment,
        player: &Player,
    ) -> bool {
        if job.completed || player.positions.get_level(job.target_position) == 0 {
            return false;
        }
        let linked = self.assignment.linked_assignment_ids.contains(&job.id);
        let request = plan
            .transfer_requests
            .iter()
            .find(|r| r.id == job.transfer_request_id);
        let live = request.is_some_and(|r| {
            !matches!(
                r.status,
                TransferRequestStatus::Abandoned | TransferRequestStatus::Fulfilled
            )
        });
        if linked {
            return !CareerComparison::enabled() || request.is_none() || live;
        }
        CareerComparison::enabled()
            && live
            && self.target_team.id != self.assignment.target_team_id
            && request.is_some_and(|r| r.position == job.target_position && r.duty == job.duty)
    }
}

impl MatchScoutingStaged {
    pub(super) fn seen(&self, club: u32, job: u32, player: u32, scout: u32) -> bool {
        self.observations
            .iter()
            .rev()
            .take_while(|o| o.club_id == club)
            .any(|o| o.assignment_id == job && o.player_id == player && o.scout == scout)
    }
}

impl PlayerObservation {
    pub(crate) fn weight(evidence: &RecruitmentObservation) -> f32 {
        let minutes = evidence.example.minutes.map_or(9.0, |m| m as f32);
        if !CareerComparison::enabled() {
            return minutes / 90.0;
        }
        let context = &evidence.example.context;
        let standard = context
            .opponent_reputation
            .zip(context.league_reputation)
            .filter(|(opponent, league)| *opponent > 0 && *league > 0)
            .map_or(0.0, |(opponent, league)| {
                (f32::from(opponent) - f32::from(league)) / 12000.0
            });
        minutes / 90.0 * (1.0 + standard.clamp(-0.2, 0.2))
    }

    pub(super) fn after(prior: Option<&Self>, current: &RecruitmentObservation) -> f32 {
        let samples = prior.map_or(0.0, |o| {
            o.fixtures
                .iter()
                .filter(|f| {
                    f.evidence.example.context.fixture_id != current.example.context.fixture_id
                })
                .map(|f| Self::weight(&f.evidence))
                .sum::<f32>()
        }) + Self::weight(current);
        samples / (samples + 2.0)
    }
}
