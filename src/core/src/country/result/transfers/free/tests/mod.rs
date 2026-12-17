//! Free-market tests, split off the pass they exercise.

mod emergency;
mod expiry;
mod terms;

use super::{ArrivalCandidate, EmergencyGroupSlot, PlayerFieldPositionGroup};
use crate::RoleLevels;

struct FreeArrivalFixture;

impl FreeArrivalFixture {
    fn observed(
        id: u32,
        group: PlayerFieldPositionGroup,
        level: u8,
        age: u8,
        nationality: u32,
    ) -> ArrivalCandidate {
        let position = EmergencyGroupSlot::representative_position(group);
        ArrivalCandidate {
            access: Default::default(),
            record: Default::default(),
            registration: 0,
            evidence: None,
            id,
            position,
            roles: RoleLevels::natural(position),
            level,
            age,
            nationality,
        }
    }
}
