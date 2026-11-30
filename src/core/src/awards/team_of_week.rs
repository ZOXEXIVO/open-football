use super::cache::MondayAwardCache;
use super::weekly_team::TeamHonour;
use crate::world::SimulatorData;

/// Monday-only Team of the Week selection. Builds an XI per league with
/// the canonical 1-4-4-2 quotas and emits `TeamOfTheWeekSelection` to each
/// selected player.
pub(crate) struct TeamOfTheWeekTick;

impl TeamOfTheWeekTick {
    pub(crate) fn run(data: &mut SimulatorData, cache: &MondayAwardCache) {
        let week_end = data.date.date();
        let pending = TeamHonour::Senior.collect(data, week_end, cache);
        TeamHonour::Senior.apply(data, pending);
    }
}
