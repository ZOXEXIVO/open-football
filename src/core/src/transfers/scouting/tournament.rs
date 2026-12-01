use crate::club::player::statistics::{RecruitmentExperience, RecruitmentObservation};
use crate::r#match::FixtureContext;
use crate::transfers::market::region::ScoutingRegion;
use crate::{Club, Country};

/// The tournaments the department follows beyond its ordinary league patch.
/// A scout assigned to a participating side can also see its individual tie.
pub(crate) struct TournamentCoverage {
    europe: bool,
    south_america: bool,
    assigned: Vec<u32>,
}

impl TournamentCoverage {
    pub(crate) fn of(club: &Club, country: &Country) -> Self {
        let mut europe = false;
        let mut south_america = false;
        if let Some(team) = club.teams.main() {
            let staff = team.staffs.resolve_for_transfers();
            let standing = team.reputation.overall_score();
            let department = !staff.scouts.is_empty() || staff.director_of_football.is_some();
            let travels = department && standing >= 0.30;
            let global = staff.scouts.len() >= 2 && standing >= 0.70;
            let knows = |region| {
                staff
                    .scouts
                    .iter()
                    .any(|s| s.staff_attributes.knowledge.known_regions.contains(&region))
            };
            europe = global
                || (travels
                    && (country.continent_id == FixtureContext::EUROPE
                        || knows(ScoutingRegion::WesternEurope)));
            south_america = global
                || (travels
                    && (country.continent_id == FixtureContext::SOUTH_AMERICA
                        || knows(ScoutingRegion::SouthAmerica)));
        }
        let assigned = club
            .transfer_plan
            .scout_match_assignments
            .iter()
            .map(|a| a.target_team_id)
            .collect();
        Self {
            europe,
            south_america,
            assigned,
        }
    }

    pub(crate) fn reach(&self, experience: &RecruitmentExperience, geography: f32) -> f32 {
        if self.observed(experience).is_some() {
            geography.max(0.65)
        } else {
            geography
        }
    }

    pub(crate) fn observed<'a>(
        &self,
        experience: &'a RecruitmentExperience,
    ) -> Option<&'a RecruitmentObservation> {
        experience.tournament_where(|index, appearance| {
            let context = &appearance.example.context;
            (index == 4 && self.south_america)
                || (index <= 3 && self.europe)
                || [context.team_id, context.opponent_team_id]
                    .into_iter()
                    .flatten()
                    .any(|id| self.assigned.contains(&id))
        })
    }
}
