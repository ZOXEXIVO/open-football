use crate::country::country::Country;
use crate::league::LeagueResult;
use crate::league::result::{CountryProcessCtx, DeferredGlobalOps, WorldSnapshot};
use crate::r#match::MatchResult;
use crate::shared::CountryLookupIndex;
use crate::utils::SimulationProfiler;

/// Apply shared club and player effects in fixture order, then award cup winners.
pub struct CountryLeagueFanout;

impl CountryLeagueFanout {
    pub fn run(
        country: &mut Country,
        world: WorldSnapshot<'_>,
        league_results: &mut [LeagueResult],
        lookup: &CountryLookupIndex,
        deferred: &mut DeferredGlobalOps,
    ) -> Vec<(u32, Vec<MatchResult>)> {
        let stage = SimulationProfiler::stage_scope("Distribute matches to clubs", 2)
            .labelled(|| country.name.clone());
        let mut ctx = CountryProcessCtx {
            country,
            date: world.date,
            country_info_ref: world.country_info,
            indexes_ref: world.indexes,
            deferred,
            lookup: Some(lookup),
        };
        let processed = league_results
            .iter_mut()
            .filter_map(|league| {
                let matches = league.take_processed(&mut ctx)?;
                Some((league.league_id, matches))
            })
            .collect();
        drop(stage);

        country.on_domestic_cup_winner_awards(world.date.date());
        country.on_playoff_winner_awards(world.date.date());
        processed
    }
}
