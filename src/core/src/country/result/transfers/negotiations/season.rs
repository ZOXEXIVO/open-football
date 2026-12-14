use crate::club::board::mandate::{MandateAuthor, MandatePurpose, SigningMandate};
use crate::club::player::OwnershipObjective;
use crate::club::player::statistics::TestDisplay;
use crate::continent::Continent;
use crate::country::result::transfers::execution::TransferExecutor;
use crate::league::{LeagueTable, ScheduleItem, ScheduleTour};
use crate::transfers::deal::negotiation::SellerAgreement;
use crate::transfers::market::{TransferListingOrigin, TransferListingType};
use crate::transfers::pipeline::TransferNeedReason;
use crate::transfers::squad::SquadReviewPass;
use crate::utils::random::engine::RandomEngine;
use crate::{
    ClubPhilosophy, ContractClause, ContractClauseType, FootballSimulator, GlobalCompetitions,
    PathwayStage, PlayerPlan,
};
use chrono::Duration;
use std::future::Future;
use std::task::{Context, Poll, Waker};

struct SeasonCase;

#[derive(Debug, Eq, PartialEq)]
struct SeasonOutcome {
    agreement: Option<SellerAgreement>,
    receipts: i64,
    net: Option<i64>,
    vacancies: usize,
    played: bool,
    unresolved: usize,
    closure_count: usize,
    held: bool,
}

impl SeasonCase {
    const FEE: f64 = 28_000_000.0;

    fn world(date: NaiveDate) -> SimulatorData {
        let template = Ff::foreign_round(date, Self::FEE, false, false);
        let mut country = template.country(1).unwrap().clone();
        let mut opponent = template.country(2).unwrap().clubs[0].clone();
        let main = country.clubs[0].teams.main().unwrap();
        let mut opponents = main.players.players.clone();
        for p in &mut opponents {
            p.id += 1000;
        }
        let other = opponent.teams.main_mut().unwrap();
        other.players = PlayerCollection::new(opponents);
        other.tactics = main.tactics.clone();
        opponent.finance = ClubFinances::new(200_000_000, Vec::new());
        opponent.finance.transfer_budget = Some(CurrencyValue::new(100_000_000.0, Currency::Usd));
        country.clubs.push(opponent);
        country.leagues.leagues[0].table = LeagueTable::new(&[10, 20]);
        let club = &mut country.clubs[0];
        let main = club.teams.main_mut().unwrap();
        main.captain_id = Some(109);
        let player = main.players.find_mut(109).unwrap();
        let issued = date - Duration::days(450);
        let mandate = SigningMandate::new(
            MandatePurpose::Prospect,
            player.position().position_group(),
            25,
            issued,
            MandateAuthor::Board,
        )
        .for_owner(&ClubPhilosophy::DevelopAndSell)
        .with_money(2_000_000.0, 50_000.0);
        let mut plan = PlayerPlan::from_mandate(mandate, issued);
        plan.stage = PathwayStage::Starter;
        plan.owner = Some(1);
        plan.intention.objective = OwnershipObjective::Sell;
        plan.intention.shirt = Some(player.position());
        plan.intention.horizon = Ff::d(2027, 6, 30);
        player.plan = Some(plan);
        club.finance
            .development
            .acquire(109, issued, Some(mandate), Some(2_000_000), 20_000);
        SimulatorData::new(
            date.and_hms_opt(0, 0, 0).unwrap(),
            vec![Continent::new(
                1,
                "Europe".into(),
                vec![country],
                Vec::new(),
            )],
            GlobalCompetitions::new(Vec::new()),
        )
    }

    fn bid(
        world: &mut SimulatorData,
        date: NaiveDate,
        player: u32,
        fee: f64,
        id: u32,
    ) -> Option<SellerAgreement> {
        let country = world.country_mut(1).unwrap();
        country.transfer_market.complete_listings_for_player(player);
        country
            .transfer_market
            .add_listing(TransferListing::new_with_origin(
                player,
                1,
                10,
                CurrencyValue::new(
                    if player == 109 {
                        20_000_000.0
                    } else {
                        fee * 0.75
                    },
                    Currency::Usd,
                ),
                date,
                TransferListingType::Transfer,
                if date.month() == 1 {
                    TransferListingOrigin::SyntheticUnsolicited
                } else {
                    TransferListingOrigin::SellerListed
                },
            ));
        let listing = country
            .transfer_market
            .listings
            .iter()
            .rposition(|l| l.player_id == player)
            .unwrap();
        let offer = TransferOffer::new(CurrencyValue::new(fee, Currency::Usd), 2, date);
        let mut n = TransferNegotiation::new(
            id,
            player,
            listing as u32,
            1,
            2,
            offer,
            date,
            0.75,
            0.4,
            27,
            0.5,
        );
        n.phase = NegotiationPhase::ClubNegotiation {
            started: date,
            round: 3,
        };
        n.phase_expiry = date;
        country.transfer_market.negotiations.insert(id, n);
        NegotiationPass::decide_seller_fees(world, date);
        world.country(1).unwrap().transfer_market.negotiations[&id].seller_agreement
    }

    fn fixture(world: &mut SimulatorData) {
        let dt = world.date;
        let league = &mut world.country_mut(1).unwrap().leagues.leagues[0];
        league.schedule.tours.push(ScheduleTour {
            num: 20,
            items: vec![ScheduleItem::new(
                league.id,
                league.slug.clone(),
                10,
                20,
                dt,
                None,
            )],
        });
    }

    fn tick(world: &mut SimulatorData, tracked: u32) -> u32 {
        let mut future = std::pin::pin!(FootballSimulator::simulate(world));
        let Poll::Ready(result) = future
            .as_mut()
            .poll(&mut Context::from_waker(Waker::noop()))
        else {
            panic!("the daily simulator yielded outside its worker pool");
        };
        assert_eq!(result.panicked_continents, 0);
        result
            .match_results
            .iter()
            .filter_map(|m| m.details.as_ref()?.player_stats.get(&tracked))
            .map(|s| u32::from(s.minutes_played))
            .sum()
    }

    fn settle(world: &mut SimulatorData, id: u32, player: u32, fee: f64, date: NaiveDate) {
        let country = world.country_mut(1).unwrap();
        country
            .transfer_market
            .negotiations
            .get_mut(&id)
            .unwrap()
            .advance_to_medical(date);
        let deal = NegotiationPass::negotiation_data(country, id).unwrap();
        let mut outcomes = NegotiationOutcomes {
            deferred: Vec::new(),
            free_agent_signings: Vec::new(),
            free_agent_rejected_ids: Vec::new(),
            player_signals: Vec::new(),
        };
        NegotiationPass::medical_passed(
            country,
            1,
            &deal,
            id,
            date,
            &mut TransferActivitySummary::new(),
            false,
            false,
            &mut outcomes,
        );
        let sale = outcomes
            .deferred
            .pop()
            .expect("a passed medical reserves a funded registration");
        assert_eq!((sale.player_id, sale.fee), (player, fee));
        assert!(TransferExecutor::one(world, &sale, date));
        assert!(!TransferExecutor::one(world, &sale, date));
    }

    /// Both branches start with the same fit XI and the same reports. Only
    /// the named deputy's availability differs when the summer bid arrives.
    fn summer_team(seller: &mut Club, date: NaiveDate, injured: bool) {
        use crate::{MatchTacticType, Tactics};
        let tactics = Tactics::new(MatchTacticType::T442);
        let team = seller.teams.main_mut().unwrap();
        for p in team.players.players.iter_mut() {
            if !(100..=110).contains(&p.id) && p.id != 199 {
                continue;
            }
            let slot = if p.id == 199 {
                9
            } else {
                (p.id - 100) as usize
            };
            p.positions.positions[0].position = tactics.positions()[slot];
            p.player_attributes.is_injured = injured && p.id == 199;
            p.player_attributes.injury_days_remaining = if p.player_attributes.is_injured {
                28
            } else {
                0
            };
            p.player_attributes.condition = 10000;
            p.clear_pre_contract();
            for unavailable in [
                PlayerStatusType::Trn,
                PlayerStatusType::Bid,
                PlayerStatusType::Int,
                PlayerStatusType::IntU21,
                PlayerStatusType::Req,
            ] {
                p.statuses.remove(unavailable);
            }
            TestDisplay::at_level(p, date, if p.id == 199 { 170 } else { 140 });
        }
        team.tactics = Some(tactics);
        team.revise_coach_squad_plan(date, None);
        team.captain_id = Some(109);
    }

    fn summer(mut world: SimulatorData, injured: bool, binding: bool) -> SeasonOutcome {
        let date = world.date.date();
        let buyer = world.club_mut(2).unwrap();
        buyer.finance.transfer_budget = Some(CurrencyValue::new(100_000_000.0, Currency::Usd));
        buyer.finance.wage_budget = Some(CurrencyValue::new(20_000_000.0, Currency::Usd));
        // The buyer started as a copy of the seller, including the captain
        // and his higher-rated deputy. Give this bid an actual opening in
        // the buyer's XI. The seller's cover still varies by scenario.
        let squad = &mut buyer.teams.main_mut().unwrap().players;
        for id in [1109, 1199] {
            if let Some(forward) = squad.find_mut(id) {
                forward.player_attributes.is_injured = true;
                forward.player_attributes.injury_days_remaining = 28;
            }
        }
        let seller = world.club_mut(1).unwrap();
        // This bid tests the seller's discretion over cover. The intervening
        // season may have produced a binding board order, tested separately.
        seller.board.sale_mandate = None;
        seller.philosophy = if injured {
            ClubPhilosophy::SignToCompete
        } else {
            ClubPhilosophy::DevelopAndSell
        };
        Self::summer_team(seller, date, injured);
        let captain = seller
            .teams
            .main_mut()
            .unwrap()
            .players
            .find_mut(109)
            .unwrap();
        captain.statuses.add(date, PlayerStatusType::Lst);
        if binding {
            captain
                .contract
                .as_mut()
                .unwrap()
                .clauses
                .push(ContractClause::new(
                    15_000_000,
                    ContractClauseType::MinimumFeeRelease,
                ));
        }
        let balance = seller.finance.balance.balance;
        let agreement = Self::bid(&mut world, date, 109, Self::FEE, 77);
        let n = &world.country(1).unwrap().transfer_market.negotiations[&77];
        let held = n.rejection_reason == Some(NegotiationRejectionReason::PlayerTooImportant);
        if agreement.is_some() {
            Self::settle(&mut world, 77, 109, Self::FEE, date);
        }
        let club = world.club(1).unwrap();
        let receipts = club.finance.balance.balance - balance;
        let vacancies = club
            .transfer_plan
            .vacancies
            .iter()
            .filter(|v| v.departed.player_id == 109)
            .count();
        let net = club.finance.development.players[&109][0].realised_net();
        SquadReviewPass::evaluate_squads(world.country_mut(1).unwrap(), date);
        let unresolved = world
            .club(1)
            .unwrap()
            .transfer_plan
            .transfer_requests
            .iter()
            .filter(|r| {
                r.reason == TransferNeedReason::Replacement
                    && r.incumbent.is_some_and(|p| p.player_id == 109)
            })
            .count();
        let closure_count = world
            .club(if agreement.is_some() { 2 } else { 1 })
            .unwrap()
            .teams
            .iter()
            .find_map(|team| team.players.find(109))
            .unwrap()
            .closed_plans
            .iter()
            .filter(|p| p.plan.owner == Some(1))
            .count();
        let tracked = if agreement.is_some() && !injured {
            199
        } else {
            109
        };
        Self::fixture(&mut world);
        let minutes = Self::tick(&mut world, tracked);
        SeasonOutcome {
            agreement,
            receipts,
            net,
            vacancies,
            played: minutes > 0,
            unresolved,
            closure_count,
            held,
        }
    }
}

#[test]
fn an_owners_winter_bid_and_summer_handover_replay_from_the_same_world() {
    let _seed = RandomEngine::hold_seed_for_test(1701);
    // The test runner assigns a different thread id in a full suite. Pin the
    // opening world and winter as well as both summer branches below.
    let mut world = RandomEngine::with_country_stream(116, || {
        let winter = Ff::d(2027, 1, 28);
        let mut world = SeasonCase::world(winter);
        assert_eq!(
            SeasonCase::bid(&mut world, winter, 109, SeasonCase::FEE, 8801),
            None
        );
        assert_eq!(
            world.country(1).unwrap().transfer_market.negotiations[&8801].rejection_reason,
            Some(NegotiationRejectionReason::PlayerTooImportant)
        );
        SeasonCase::fixture(&mut world);
        let mut minutes = 0;
        while world.date.date() < Ff::d(2027, 8, 2) {
            minutes += SeasonCase::tick(&mut world, 109);
        }
        assert!(minutes > 0);
        assert_ne!(
            Season::from_date(winter).start_year,
            Season::from_date(world.date.date()).start_year
        );
        // Each summer bid arrives with the rest of the seller's XI uncommitted.
        world
    });
    // Other simultaneous sales are exercised in the ordered fee-round tests.
    world
        .country_mut(1)
        .unwrap()
        .transfer_market
        .negotiations
        .retain(|_, deal| deal.selling_club_id != 1 || !deal.reserves_arrival());
    let (mut held, mut covered, mut binding_exits, mut searches, mut realised) = (0, 0, 0, 0, 0);
    for (injured, binding) in [(false, false), (true, false), (true, true)] {
        let run = || {
            RandomEngine::with_country_stream(117, || {
                SeasonCase::summer(world.clone(), injured, binding)
            })
        };
        let outcome = run();
        let sold = !injured || binding;
        assert_eq!(outcome.agreement.is_some(), sold, "{outcome:?}");
        if binding {
            assert_eq!(outcome.agreement, Some(SellerAgreement::ReleaseClause));
        }
        assert_eq!(
            outcome.receipts,
            if sold { SeasonCase::FEE as i64 } else { 0 }
        );
        assert_eq!(outcome.net.is_some(), sold);
        assert_eq!(outcome.vacancies, usize::from(sold));
        assert!(outcome.played, "{outcome:?}");
        assert_eq!(outcome.closure_count, usize::from(sold));
        held += usize::from(outcome.held);
        covered += usize::from(outcome.agreement == Some(SellerAgreement::Marketed));
        binding_exits += usize::from(outcome.agreement == Some(SellerAgreement::ReleaseClause));
        searches += outcome.unresolved;
        realised += outcome.net.unwrap_or(0);
        assert_eq!(outcome, run());
    }
    assert_eq!((held, covered, binding_exits, searches), (1, 1, 1, 1));
    assert!(realised > 0 && realised < 2 * SeasonCase::FEE as i64);

    let run_surplus = || {
        RandomEngine::with_country_stream(118, || {
            let mut world = world.clone();
            let date = world.date.date();
            let mut spare = Ff::player(
                221,
                60,
                28,
                400,
                PlayerSquadStatus::NotNeeded,
                Ff::far_contract(),
            );
            spare.statuses.add(date, PlayerStatusType::Lst);
            world
                .club_mut(1)
                .unwrap()
                .teams
                .main_mut()
                .unwrap()
                .players
                .add(spare);
            world.club_mut(2).unwrap().finance.transfer_budget =
                Some(CurrencyValue::new(10_000_000.0, Currency::Usd));
            let balance = world.club(1).unwrap().finance.balance.balance;
            let result = SeasonCase::bid(&mut world, date, 221, 1_000_000.0, 8803);
            assert_eq!(result, Some(SellerAgreement::Marketed));
            SeasonCase::settle(&mut world, 8803, 221, 1_000_000.0, date);
            let seller = world.club(1).unwrap();
            let moved = world
                .club(2)
                .unwrap()
                .teams
                .iter()
                .any(|t| t.players.contains(221));
            (usize::from(moved), seller.finance.balance.balance - balance)
        })
    };
    let surplus = run_surplus();
    assert_eq!(surplus, (1, 1_000_000));
    assert_eq!(surplus, run_surplus());
}
