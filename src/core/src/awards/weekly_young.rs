use super::cache::MondayAwardCache;
use super::weekly::{WeeklyAwardsTick, WeeklyPlayerHonour};
use crate::league::awards::{WeeklyAggregate, YOUNG_WEEKLY_MAX_AGE, YOUNG_WEEKLY_POW_MIN_SCORE};
use crate::league::player_of_week::{PlayerOfTheWeekAward, PlayerOfTheWeekSelector};
use crate::utils::DateUtils;
use crate::world::SimulatorData;
use chrono::NaiveDate;
use rayon::prelude::*;
use rustc_hash::FxHashMap;

/// Monday-only Young Player of the Week (age ≤ `YOUNG_WEEKLY_MAX_AGE`).
/// Mirrors `WeeklyAwardsTick` but filters the candidate set to under-20s
/// before scoring. Stored in `LeagueAwards::young_player_of_week`, not on
/// `League::player_of_week`, so the senior history stays untouched.
pub(crate) struct YoungWeeklyAwardsTick;

struct PendingYoungWeeklyAward {
    league_id: u32,
    winner_id: u32,
    award: PlayerOfTheWeekAward,
}

impl YoungWeeklyAwardsTick {
    pub(crate) fn run(data: &mut SimulatorData, cache: &MondayAwardCache) {
        let today = data.date.date();
        let pending = Self::collect(data, today, cache);
        Self::apply(data, pending);
    }

    fn collect(
        data: &SimulatorData,
        today: NaiveDate,
        cache: &MondayAwardCache,
    ) -> Vec<PendingYoungWeeklyAward> {
        let week_end = today;
        data.continents
            .par_iter()
            .flat_map(|c| c.countries.par_iter())
            .flat_map(|country| country.leagues.leagues.par_iter())
            .filter_map(|league| {
                if league.friendly {
                    return None;
                }
                if league.awards.has_young_player_of_week_for(week_end) {
                    return None;
                }

                let scores = cache.weekly_for(league.id)?;
                // Score-then-filter: identical scoring to the senior
                // award, then the eligibility gate runs over the
                // candidate aggregate to keep the tiebreak deterministic.
                let mut young: FxHashMap<u32, WeeklyAggregate> = FxHashMap::default();
                for (id, agg) in scores {
                    if data
                        .player(*id)
                        .map(|p| DateUtils::age(p.birth_date, today) <= YOUNG_WEEKLY_MAX_AGE)
                        .unwrap_or(false)
                    {
                        young.insert(*id, *agg);
                    }
                }
                // Score floor parallels Young TOTW: a thin U-20 pool
                // in a low-reputation league must not crown a 6.5-avg
                // padder. Below the floor, the league simply doesn't
                // have a Young POW that week.
                let (winner_id, agg) = PlayerOfTheWeekSelector::pick_winner_with_min_score(
                    &young,
                    YOUNG_WEEKLY_POW_MIN_SCORE,
                )?;

                let award = WeeklyAwardsTick::build_award(data, week_end, winner_id, &agg)?;

                Some(PendingYoungWeeklyAward {
                    league_id: league.id,
                    winner_id,
                    award,
                })
            })
            .collect()
    }

    fn apply(data: &mut SimulatorData, pending: Vec<PendingYoungWeeklyAward>) {
        for entry in pending {
            WeeklyAwardsTick::apply_honour(
                data,
                entry.league_id,
                entry.winner_id,
                &entry.award,
                WeeklyPlayerHonour::Young,
            );
            if let Some(league) = data.league_mut(entry.league_id) {
                league.awards.record_young_player_of_week(entry.award);
            }
        }
    }
}
