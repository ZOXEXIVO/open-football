use database::{DatabaseGenerator, DatabaseLoader, WorldStart};
use simulator_core::club::player::contract::{RENEWAL_OFFERED_LABEL, RENEWAL_REJECTED_LABEL};
use simulator_core::club::player::{OwnershipObjective, PlanReason};
use simulator_core::club::staff::perception::AbilityEstimator;
use simulator_core::context::NaiveDate;
use simulator_core::utils::random::engine::RandomEngine;
use simulator_core::world::SimulatorData;
use simulator_core::{FootballSimulator, MatchRuntime, PlayerStatusType, TeamType};

struct ExpiringSquad {
    club: u32,
    players: Vec<OpeningPlayer>,
}

struct OpeningPlayer {
    id: u32,
    assessed: bool,
    leaving: bool,
}

#[derive(Debug, PartialEq)]
struct ExpiryDecision {
    club: Option<u32>,
    contract: Option<(u32, NaiveDate)>,
    offers: usize,
    signatures: usize,
    refusals: usize,
    outgoing: Vec<(u32, NaiveDate, String)>,
}

impl ExpiringSquad {
    fn capture(world: &SimulatorData, club: u32, expiry: NaiveDate, expected: usize) -> Self {
        let squad = world
            .club(club)
            .unwrap()
            .teams
            .iter()
            .find(|t| t.team_type == TeamType::Second)
            .unwrap();
        let players: Vec<_> = squad
            .players
            .iter()
            .filter(|p| {
                !p.is_on_loan() && p.contract.as_ref().is_some_and(|c| c.expiration == expiry)
            })
            .map(|p| OpeningPlayer {
                id: p.id,
                assessed: AbilityEstimator::on(p, world.date.date())
                    .projection()
                    .is_some_and(|r| r.confidence >= 0.20),
                leaving: p.contract.as_ref().unwrap().is_transfer_listed
                    || [
                        PlayerStatusType::Lst,
                        PlayerStatusType::Req,
                        PlayerStatusType::Frt,
                    ]
                    .iter()
                    .any(|s| p.statuses.has(*s))
                    || p.pending_pre_contract().is_some(),
            })
            .collect();
        assert_eq!(players.len(), expected, "{}", squad.name);
        assert!(players.iter().any(|p| !p.assessed && !p.leaving));
        Self { club, players }
    }

    fn decisions(
        &self,
        world: &SimulatorData,
        country: u32,
        opening: NaiveDate,
    ) -> Vec<ExpiryDecision> {
        let history = &world
            .country(country)
            .unwrap()
            .transfer_market
            .transfer_history;
        self.players
            .iter()
            .map(|original| {
                let id = original.id;
                let roster = world.player_with_team(id);
                let pool = world.free_agents.iter().find(|p| p.id == id);
                assert_ne!(roster.is_some(), pool.is_some(), "registration of {id}");
                let (player, club) = roster
                    .map(|(p, t)| (p, Some(t.club_id)))
                    .unwrap_or_else(|| (pool.unwrap(), None));
                let count = |label| {
                    player
                        .decision_history
                        .items
                        .iter()
                        .filter(|d| d.date >= opening && d.decision == label)
                        .count()
                };
                let decision = ExpiryDecision {
                    club,
                    contract: player.contract.as_ref().map(|c| (c.salary, c.expiration)),
                    offers: count(RENEWAL_OFFERED_LABEL),
                    signatures: count("dec_contract_renewal_signed"),
                    refusals: count(RENEWAL_REJECTED_LABEL),
                    outgoing: history
                        .iter()
                        .filter(|t| {
                            t.from_club_id == self.club
                                && t.player_id == id
                                && t.transfer_date >= opening
                        })
                        .map(|t| (t.to_club_id, t.transfer_date, t.reason.key.clone()))
                        .collect(),
                };
                assert!(player.mailbox.is_empty(), "pending terms for {id}");
                assert!(decision.offers <= 1, "{id}: {decision:?}");
                assert_eq!(
                    decision.signatures + decision.refusals,
                    decision.offers,
                    "{id}"
                );
                if club == Some(self.club) {
                    assert!(
                        decision
                            .contract
                            .is_some_and(|(_, end)| end > opening && end < NaiveDate::MAX)
                    );
                    assert!(decision.outgoing.is_empty(), "{id}: {decision:?}");
                    assert_eq!((decision.signatures, decision.refusals), (1, 0), "{id}");
                } else {
                    assert_eq!(decision.signatures, 0, "{id}");
                    let closed = player
                        .closed_plans
                        .iter()
                        .find(|p| p.plan.owner == Some(self.club) && p.closed == opening)
                        .unwrap();
                    if decision.refusals == 0 {
                        assert!(
                            original.leaving
                                || (closed.plan.intention.objective == OwnershipObjective::Sell
                                    && (original.assessed
                                        || closed.plan.revisions.iter().any(|r| r.current.reason
                                            == PlanReason::PoorPerformances
                                            && r.evidence.is_some()))),
                            "no recorded reason to withhold renewal for {id}: {closed:?}"
                        );
                    }
                    let reason = if club.is_some() {
                        "pre_contract"
                    } else {
                        "dec_reason_contract_expired"
                    };
                    assert_eq!(
                        decision.outgoing,
                        [(club.unwrap_or(0), opening, reason.into())],
                        "{id}"
                    );
                }
                decision
            })
            .collect()
    }
}

#[tokio::test]
#[ignore = "two-day Russia replay with the shipped database and match stub"]
async fn russian_second_team_expiries() {
    const SPARTAK: u32 = 1529;
    const ZENIT: u32 = 1_301_108;
    let opening = NaiveDate::from_ymd_opt(2026, 8, 1).unwrap();
    let expiry = NaiveDate::from_ymd_opt(2026, 6, 30).unwrap();
    WorldStart::pin_generation_date(opening).unwrap();
    RandomEngine::set_seed(17);
    MatchRuntime::set_recordings_mode(false);
    MatchRuntime::init_engine_pool(2);
    let mut db = DatabaseLoader::load();
    let russia = db.club_by_id(SPARTAK).unwrap().country_id;
    db.countries.retain(|c| c.id == russia);
    let mut world = DatabaseGenerator::generate(&db);
    assert_eq!(world.date.date(), opening);
    let squads = [
        ExpiringSquad::capture(&world, SPARTAK, expiry, 25),
        ExpiringSquad::capture(&world, ZENIT, expiry, 16),
    ];
    let first = FootballSimulator::simulate(&mut world).await;
    assert_eq!(first.panicked_continents, 0);
    let outcomes = squads
        .each_ref()
        .map(|s| s.decisions(&world, russia, opening));
    for (squad, decisions) in squads.iter().zip(&outcomes) {
        let retained = decisions
            .iter()
            .filter(|d| d.club == Some(squad.club))
            .count();
        println!(
            "{} retained {retained}/{}",
            world.club(squad.club).unwrap().name,
            decisions.len()
        );
        if squad.club == SPARTAK {
            assert!(retained > decisions.len() / 2);
        }
    }
    assert_eq!(world.date.date(), opening.succ_opt().unwrap());
    let second = FootballSimulator::simulate(&mut world).await;
    assert_eq!(second.panicked_continents, 0);
    assert_eq!(
        squads
            .each_ref()
            .map(|s| s.decisions(&world, russia, opening)),
        outcomes
    );
}
