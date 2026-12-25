use crate::{ClubTeamEntity, OdbStaff};
use chrono::NaiveDate;
use core::{Staff, StaffPosition, TeamType};
use std::cmp::Reverse;
use std::collections::HashMap;

#[cfg(test)]
mod tests;

/// Resolve posts against the club's real squads once, including folded B teams.
pub(super) struct Appointments {
    teams: HashMap<TeamType, (u32, u16)>,
}

impl Appointments {
    pub(super) fn for_club(
        teams: &[ClubTeamEntity],
        rows: &[&OdbStaff],
        opening: NaiveDate,
    ) -> HashMap<u32, Vec<Staff>> {
        let sides = Self {
            teams: teams
                .iter()
                .map(|t| (t.team_type.parse().unwrap(), (t.id, t.reputation.world)))
                .collect(),
        };
        let manager = rows
            .iter()
            .filter(|r| r.appointment().position() == StaffPosition::Manager)
            .max_by_key(|r| (r.contract.started, Reverse(r.id)))
            .map(|r| r.id);
        let mut assigned = HashMap::<u32, Vec<Staff>>::new();
        for row in rows {
            let side = sides.placement(row);
            let (id, rep) = sides.teams[&side];
            let senior = side == TeamType::Main && manager == Some(row.id);
            assigned
                .entry(id)
                .or_default()
                .push(row.hire(opening, rep, senior));
        }
        assigned
    }

    fn placement(&self, row: &OdbStaff) -> TeamType {
        if let Some(hint) = row.team_type_hint.as_deref().and_then(|v| v.parse().ok())
            && self.teams.contains_key(&hint)
        {
            return hint;
        }
        let Some(side) = row.appointment().squad else {
            return TeamType::Main;
        };
        if self.teams.contains_key(&side) {
            return side;
        }
        let reserve = [TeamType::Reserve, TeamType::B, TeamType::Second]
            .into_iter()
            .find(|t| self.teams.contains_key(t));
        let ages = self
            .teams
            .keys()
            .filter_map(|&t| t.development_age_cap().map(|age| (age, t)));
        if let Some(target) = side.development_age_cap() {
            ages.min_by_key(|&(age, _)| (age.abs_diff(target), Reverse(age)))
                .map(|(_, t)| t)
                .or(reserve)
        } else {
            reserve.or_else(|| ages.max_by_key(|&(age, _)| age).map(|(_, t)| t))
        }
        .unwrap_or(TeamType::Main)
    }
}
