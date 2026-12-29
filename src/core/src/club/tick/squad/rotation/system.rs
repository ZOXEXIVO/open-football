//! Matchday side assignment as a club system.

use chrono::{Duration, NaiveDate};

use crate::Club;
use crate::club::tick::tick::ClubTickResult;
use crate::club::tick::tick::{ClubSystem, ClubTickContext};
use crate::system::{Cadence, SystemId, SystemMeta, SystemOutcome};

use super::assignment::{MatchdayAssignmentPass, SideAssignment};

/// Applies a decision set to the club's players. The application is
/// idempotent: a player already on the decided side is left alone.
pub(crate) struct RotationApply;

impl RotationApply {
    pub(crate) fn apply(club: &mut Club, day: NaiveDate, assignments: &[SideAssignment]) -> usize {
        let mut changes = 0;
        for player in club
            .teams
            .teams
            .iter_mut()
            .flat_map(|team| team.players.players.iter_mut())
        {
            match assignments.iter().find(|a| a.player_id == player.id) {
                Some(found) => {
                    if player.assigned_side_on(day) != Some(found.team_id)
                        || player
                            .matchday_assignment
                            .is_some_and(|a| a.ordinary != found.ordinary)
                    {
                        player.on_matchday_assigned(day, found.team_id);
                        if let Some(assignment) = &mut player.matchday_assignment {
                            assignment.ordinary = found.ordinary;
                        }
                        changes += 1;
                    }
                }
                None => {
                    if player.assigned_side_on(day).is_some() {
                        player.on_matchday_assignment_withdrawn();
                        changes += 1;
                    }
                }
            }
        }
        changes
    }
}

pub struct RotationSystem {
    cadence: Cadence,
}

impl RotationSystem {
    pub const fn daily() -> Self {
        Self {
            cadence: Cadence::Daily,
        }
    }

    pub const fn on_demand() -> Self {
        Self {
            cadence: Cadence::OnDemand,
        }
    }

    /// The scheduled entry point: sides are settled for tomorrow, the day
    /// the matchday reads.
    pub(crate) fn assign_tomorrow(club: &mut Club, today: NaiveDate) -> usize {
        Self::settle(club, today + Duration::days(1))
    }

    /// Re-settle one day. Used when a fixture moves.
    pub(crate) fn run_on_demand(&self, club: &mut Club, day: NaiveDate) -> SystemOutcome {
        let changes = Self::settle(club, day);
        SystemOutcome::new(0, changes as u32)
    }

    fn settle(club: &mut Club, day: NaiveDate) -> usize {
        let assignments = MatchdayAssignmentPass::new(club, day).run();
        RotationApply::apply(club, day, &assignments)
    }
}

impl SystemMeta for RotationSystem {
    fn id(&self) -> SystemId {
        SystemId::new("club.rotation")
    }

    fn cadence(&self) -> Cadence {
        self.cadence
    }
}

impl ClubSystem for RotationSystem {
    fn run(
        &self,
        club: &mut Club,
        ctx: &ClubTickContext<'_>,
        _out: &mut ClubTickResult,
    ) -> SystemOutcome {
        if self.cadence != Cadence::Daily {
            return SystemOutcome::unchanged();
        }
        let changes = Self::assign_tomorrow(club, ctx.date());
        SystemOutcome::new(0, changes as u32)
    }
}

impl Club {
    /// After today's schedules open, the actual first-team fixture takes
    /// precedence over yesterday's prediction. Keep later decisions intact.
    pub(crate) fn reconcile_first_team_claims(
        &mut self,
        day: NaiveDate,
        main: Option<u32>,
        plays: impl Fn(u32) -> bool,
    ) {
        for player in self.teams.players_mut() {
            let today = player.matchday_assignment.filter(|a| a.date == day);
            if player.is_force_match_selection || today.is_some() {
                let ordinary = today.and_then(|a| a.ordinary).filter(|&side| plays(side));
                player.settle_matchday_claim(day, main, ordinary);
            }
        }
    }

    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "the rotation system settles directly; this is the crate entry point"
        )
    )]
    pub(crate) fn assign_matchday_sides(&mut self, today: NaiveDate) {
        RotationSystem::assign_tomorrow(self, today);
    }

    /// One of the club's sides has had a fixture moved. When either day is
    /// today, last night's decisions were made for a day that is no longer
    /// the one being played, and the club makes them again.
    pub fn on_fixture_rearranged(
        &mut self,
        team_id: u32,
        from: NaiveDate,
        to: NaiveDate,
        today: NaiveDate,
    ) {
        if let Some(team) = self.teams.teams.iter_mut().find(|t| t.id == team_id) {
            team.fixture_window.on_fixture_moved(from, to);
        }
        if from == today || to == today {
            RotationSystem::on_demand().run_on_demand(self, today);
        }
    }
}
