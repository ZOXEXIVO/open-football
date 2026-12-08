//! The club end of the academy pipeline as named systems.
//!
//! These passes move players between the academy and the youth sides, so they
//! run in the club's sequential phase, after the parallel team pass.

use crate::Club;
use crate::club::news::ClubAffair;
use crate::club::tick::tick::{ClubSystem, ClubTickContext, ClubTickResult};
use crate::system::{Cadence, SystemId, SystemMeta, SystemOutcome};

const SEASON_RESET: SystemId = SystemId::new("club.season_reset");

/// The weekly rescue when a youth side cannot put eleven players on the pitch.
pub struct AcademyCallUpSystem;

impl SystemMeta for AcademyCallUpSystem {
    fn id(&self) -> SystemId {
        SystemId::new("academy.emergency_call_ups")
    }

    fn cadence(&self) -> Cadence {
        Cadence::Weekly
    }
}

impl ClubSystem for AcademyCallUpSystem {
    fn run(
        &self,
        club: &mut Club,
        ctx: &ClubTickContext<'_>,
        out: &mut ClubTickResult,
    ) -> SystemOutcome {
        let callups = club.process_youth_emergency_callups(ctx.date());
        out.academy_transfers.extend(callups);
        SystemOutcome::new(0, 1)
    }
}

/// Graduation day: academy boys enter the youth pathway, and the club dates
/// the batch it moved.
pub struct AcademyGraduationSystem;

impl SystemMeta for AcademyGraduationSystem {
    fn id(&self) -> SystemId {
        SystemId::new("club.academy_graduation")
    }

    fn cadence(&self) -> Cadence {
        Cadence::SeasonStart
    }

    fn dependencies(&self) -> &'static [SystemId] {
        &[SEASON_RESET]
    }
}

impl ClubSystem for AcademyGraduationSystem {
    fn run(
        &self,
        club: &mut Club,
        ctx: &ClubTickContext<'_>,
        out: &mut ClubTickResult,
    ) -> SystemOutcome {
        let (academy_transfers, released_players) = club.process_academy_graduations(ctx.date());
        if !academy_transfers.is_empty() {
            out.record_affair(
                ClubAffair::AcademyGraduationBatch {
                    count: academy_transfers.len() as u16,
                },
                ctx.date(),
            );
        }
        out.academy_transfers = academy_transfers;
        out.academy_released_players = released_players;
        SystemOutcome::new(0, 1)
    }
}
