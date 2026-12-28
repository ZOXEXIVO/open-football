use crate::config::SimulatorConfig;
use crate::utils::SimulationProfiler;
use crate::world::SimulatorData;

/// Settling the world back down once every match this tick has been
/// played: release the international flags, move the newly contractless
/// into the pool, and refresh the derived structures that the tick's
/// movements invalidated.
pub struct Epilogue;

impl Epilogue {
    pub fn run(data: &mut SimulatorData, config: &SimulatorConfig) {
        let today = data.date.date();

        // AFTER all matches, continent and global alike — a tournament
        // final on the release date should be played before the squad's
        // flags are cleared.
        let phase = SimulationProfiler::phase_scope("Release national team players", 0);
        data.process_world_national_team_release();
        drop(phase);

        // Move any player whose contract was cleared this tick (positional
        // surplus, free-transfer release, contract expiry) off their old
        // team's roster and into the global free-agent pool, so the player
        // page header and contract panel agree.
        //
        // This tick's cross-country matching already read the free-agent
        // snapshot built before the matchday, so a player swept here first
        // becomes visible to OTHER countries' clubs next tick — a
        // deliberate one-tick latency, not same-tick global matching. His
        // own country released and could re-sign him within this tick's
        // matchday pass, which clears expired contracts inline.
        let phase = SimulationProfiler::phase_scope("Move released players to free agency", 0);
        data.sweep_released_to_free_agents();
        drop(phase);

        // Whatever moved today — transfers, releases, squad rebalances,
        // graduations, staff turnover — only the rosters that changed are
        // walked again.
        let phase = SimulationProfiler::phase_scope("Reconcile world indexes", 0);
        data.reconcile_indexes();
        drop(phase);

        // Catches players created today — youth intake, regens, new clubs
        // — within one tick.
        let phase = SimulationProfiler::phase_scope("Fill missing player histories", 0);
        data.seed_missing_player_histories();
        data.seed_missing_player_assurance();
        data.seed_missing_player_anchors();
        drop(phase);

        // Cadence lives on the config (default: first of every month).
        // Cheap — a BTreeMap range walk over evicted dates only.
        let _phase = SimulationProfiler::phase_scope("Trim stored matches", 0);
        if config.is_trim_day(today) {
            data.match_store.trim(today);
        }
    }
}
