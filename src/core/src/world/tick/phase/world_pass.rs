use crate::club::board::manager::ManagerMarketTick;
use crate::club::team::squad::ContractRenewalManager;
use crate::competitions::simulation::GlobalCompetitionSimulator;
use crate::country::result::transfers::free::audit::FreeAgentMarketAuditor;
use crate::r#match::MatchResult;
use crate::utils::SimulationProfiler;
use crate::world::SimulatorData;
use crate::world::free_agents::LoanWageSettlement;
use chrono::Datelike;

/// The passes only the world level can run, because both sides of each
/// one can sit in different countries: managers moving between clubs, a
/// parent club's share of a loanee's wages, and the competitions whose
/// entrants are drawn from everywhere.
pub struct WorldPass;

impl WorldPass {
    pub fn run(data: &mut SimulatorData, games: &mut Vec<MatchResult>) {
        let today = data.date.date();
        let phase = SimulationProfiler::phase_scope("Review registrations and loans", 0);
        SimulationProfiler::phase("Expire registrations", 1, || {
            data.expire_external_registrations(today)
        });
        SimulationProfiler::phase("Update campaigns", 1, || {
            data.account_for_campaigns(today, games)
        });
        SimulationProfiler::phase("Review loan placements", 1, || {
            data.review_placements(today)
        });
        drop(phase);

        // Order within the manager market is load-bearing — see
        // `ManagerMarketTick::run` for the dependency rationale.
        let phase = SimulationProfiler::phase_scope("Update the manager market", 0);
        ManagerMarketTick::run(data, today);
        drop(phase);

        let phase = SimulationProfiler::phase_scope("Monthly loan wages and free agents", 0);
        if today.day() == 1 {
            Self::monthly(data);
        }
        drop(phase);

        let _phase = SimulationProfiler::phase_scope("Run global competitions", 0);
        GlobalCompetitionSimulator::simulate(data, games);
    }

    /// First of the month: settle what the borrowers did not cover,
    /// resolve the long sits in the free-agent pool, and log where the
    /// pool's tail came from before zeroing the counters that measure it.
    fn monthly(data: &mut SimulatorData) {
        let today = data.date.date();

        LoanWageSettlement::settle(data);
        ContractRenewalManager::review_owners(data, today);

        // Long-unemployed free agents eventually hang up the boots.
        // Gated internally on `free_since` >= 12mo, with a deterministic
        // hard bound so unlucky rolls can't strand anyone in the pool for
        // multiple seasons.
        data.process_free_agent_retirements(today);

        // One debug line per 12-month-plus free agent explaining why
        // they're unsigned, then the aggregate: pool size, days-free
        // distribution with mean career pressure per cohort, the in/out
        // flow split by route, and the dominant block reasons. Both are
        // no-ops unless debug logging is enabled.
        FreeAgentMarketAuditor::log_long_term(data, today);
        FreeAgentMarketAuditor::log_pool_stats(data, today);
        // Reset after the log so next month measures only its own flow.
        data.free_agent_flow.reset();
    }
}
