use super::cache::MondayAwardCache;
use super::weekly_team::TeamHonour;
use crate::world::SimulatorData;

/// Monday-only Young Team of the Week. Reuses `TeamOfTheWeekSelector`
/// over the same week window but with the candidate set restricted to
/// players aged at most `YOUNG_WEEKLY_MAX_AGE` on the award date.
pub(crate) struct YoungTeamOfTheWeekTick;

impl YoungTeamOfTheWeekTick {
    pub(crate) fn run(data: &mut SimulatorData, cache: &MondayAwardCache) {
        let today = data.date.date();
        let pending = TeamHonour::Young.collect(data, today, cache);
        TeamHonour::Young.apply(data, pending);
    }
}
