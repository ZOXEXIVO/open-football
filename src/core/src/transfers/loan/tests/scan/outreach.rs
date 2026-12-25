use super::*;
use crate::SimulatorData;
use crate::club::player::statistics::TeamInfo;
use crate::competitions::global::GlobalCompetitions;
use crate::continent::Continent;
use crate::transfers::scouting::visit::LoanVisit;
use crate::transfers::squad::development::DevelopmentMarket;

struct Outreach;

impl Outreach {
    fn world(borrowers: u32) -> SimulatorData {
        let day = Fx::monday();
        let team = |name: &str| TeamInfo {
            name: name.into(),
            slug: name.into(),
            league_name: "league".into(),
            league_slug: "league".into(),
            reputation: 5500,
        };
        let joined = day - Duration::days(160);
        let mut recruited = Fx::keeper(200, 80, 145, 19, false);
        recruited.on_transfer(&team("other"), &team("parent"), 100_000.0, joined);
        let mut promoted = Fx::keeper(201, 78, 145, 18, false);
        promoted.on_academy_graduation(&team("parent"), joined);
        let mut youth = Fx::team(
            11,
            1,
            TeamType::U20,
            4100,
            vec![recruited, promoted, Fx::keeper(202, 53, 95, 16, false)],
        );
        youth.league_id = None;
        let senior = (101..=103)
            .map(|id| Fx::keeper(id, 122, 122, 27, false))
            .collect();
        let parent = Fx::club(
            1,
            vec![Fx::team(10, 1, TeamType::Main, 5500, senior), youth],
            12_000_000,
        );
        let mut clubs = vec![parent];
        for id in 2..2 + borrowers {
            let shirt = Fx::keeper(300 + id, 60, 61, 23, false);
            let mut borrower = Fx::club(
                id,
                vec![Fx::team(id * 10, id, TeamType::Main, 5400, vec![shirt])],
                6_000_000,
            );
            borrower.transfer_plan.initialized = true;
            clubs.push(borrower);
        }
        let country = TestCountry::new(1)
            .code("GB-ENG")
            .league_reputation(5000)
            .clubs(clubs)
            .build();
        let continent = Continent::new(1, "Europe".into(), vec![country], vec![]);
        SimulatorData::new(
            day.and_hms_opt(12, 0, 0).unwrap(),
            vec![continent],
            GlobalCompetitions::new(vec![]),
        )
    }

    fn approve(data: &mut SimulatorData, day: NaiveDate) {
        let club = data.country_mut(1).unwrap().club_mut(1).unwrap();
        club.review_pathways(day);
        for id in [200, 201] {
            let p = club.teams.teams[1].players.find_mut(id).unwrap();
            assert!(
                p.loan_purpose()
                    .is_some_and(|r| r.expects_guaranteed_minutes()),
                "{id} {:?}",
                p.loan_purpose()
            );
            p.plan.as_mut().unwrap().loan_subsidy = Some(0.85);
            p.statuses.add(day, PlayerStatusType::Loa);
        }
    }

    fn publish(data: &mut SimulatorData, day: NaiveDate) {
        let c = data.country_mut(1).unwrap();
        LoanPipeline::process_loan_out_listings(c, day);
    }

    fn review(data: &mut SimulatorData, day: NaiveDate) {
        let market = DevelopmentMarket::world(data);
        LoanPipeline::review_placements(data, &market, day);
    }

    fn third_division() -> (SimulatorData, NaiveDate) {
        Self::third_division_at(80)
    }

    fn third_division_at(level: u8) -> (SimulatorData, NaiveDate) {
        Self::listed_keeper(level, false)
    }

    fn stage_keeper(level: u8, new_signing: bool) -> (SimulatorData, NaiveDate) {
        use crate::club::player::training::SessionReport;
        use crate::club::player::training::observation::TrainingPlace;
        use crate::club::team::fitness::fixture_window::FixtureRun;
        use crate::{StaffClubContract, StaffPosition, StaffStatus, StaffStub, TrainingType};
        let day = Fx::monday();
        let mut data = Self::world(1);
        let country = data.country_mut(1).unwrap();
        country.code = "IT".into();
        let mut league = country.leagues.leagues[0].clone();
        league.id = 3;
        league.name = "Serie C".into();
        league.settings.tier = 3;
        league.reputation = 4000;
        country.leagues.leagues.push(league);
        let team = country.clubs[1].teams.main_mut().unwrap();
        team.league_id = Some(3);
        // The visitor's only reading supports these remaining fixtures.
        // There is no evidence for a further run after his report lapses.
        let dates = [20, 25, 30, 35, 40].map(|d| day + Duration::days(d));
        team.fixture_window.domestic = FixtureRun::dated(&dates, &[], 0.6);
        let mut manager = StaffStub::build();
        manager.id = 91;
        manager.contract = Some(StaffClubContract::new(
            40_000,
            day + Duration::days(540),
            StaffPosition::Manager,
            StaffStatus::Active,
        ));
        team.staffs.staffs.push(manager);
        let club = &mut country.clubs[0];
        let mut p = TestPlayer::new(200)
            .age(19)
            .position(PlayerPositionType::Goalkeeper)
            .on(day)
            .fit()
            .contract_until(10_000, day + Duration::days(1000))
            .build();
        p.player_attributes.current_ability = level;
        p.player_attributes.potential_ability = level + 10;
        for days in 1..=12 {
            p.training_history.record_session(&SessionReport {
                drill: None,
                registration: p.registration,
                date: day - Duration::days(days),
                place: TrainingPlace {
                    club: Some(1),
                    team: Some(11),
                },
                session: TrainingType::GoalkeeperTraining,
                ordinal: 0,
                coach: 12,
                position: p.position(),
                grade: 9.0,
            });
        }
        if new_signing {
            use crate::PlayerSquadStatus;
            p.last_transfer_date = Some(day);
            p.contract.as_mut().unwrap().squad_status = PlayerSquadStatus::NotYetSet;
        }
        *club.teams.teams[1].players.find_mut(200).unwrap() = p;
        if new_signing {
            club.on_pathway_loan_staged(200, LoanOutReason::DevelopmentPathway, day);
        }
        club.on_pathway_loan_staged(200, LoanOutReason::NeedsGameTime, day);
        if new_signing {
            let p = club.teams.teams[1].players.find(200).unwrap();
            assert!(p.released_for_minutes(day), "{:?}", p.plan);
            assert_eq!(p.loan_purpose(), Some(LoanOutReason::NeedsGameTime));
        }
        (data, day)
    }

    fn listed_keeper(level: u8, new_signing: bool) -> (SimulatorData, NaiveDate) {
        let (mut data, day) = Self::stage_keeper(level, new_signing);
        Self::publish(&mut data, day);
        Self::review(&mut data, day);
        let buyer = data.club(2).unwrap();
        assert_eq!(
            buyer.transfer_plan.loan_visits.len(),
            1,
            "{:?}",
            data.club(1).unwrap().transfer_plan.placement_searches
        );
        assert!(buyer.transfer_plan.scouting_assignments.is_empty());
        assert!(buyer.transfer_plan.known_player(200).is_none());
        assert!(
            data.country(1)
                .unwrap()
                .transfer_market
                .negotiations
                .is_empty()
        );
        (data, day)
    }

    fn abroad(known: bool, quota: bool, budget: f64) -> (SimulatorData, NaiveDate) {
        Self::abroad_at(known, quota, budget, 3)
    }

    fn abroad_at(known: bool, quota: bool, budget: f64, weeks: i64) -> (SimulatorData, NaiveDate) {
        let (mut home, first) = LoanPipeline::right_back_market(false);
        let day = first + Duration::weeks(weeks);
        let mut borrower = home.clubs.pop().unwrap();
        let mut foreign = TestCountry::new(2)
            .code("ru")
            .league_reputation(3_000)
            .build();
        let league = &mut foreign.leagues.leagues[0];
        league.id = 3;
        league.name = "Russian Second Division".into();
        league.settings.tier = 3;
        let squad = borrower.teams.main_mut().unwrap();
        squad.league_id = Some(3);
        for p in &mut squad.players.players {
            p.country_id = 2;
        }
        let payroll = squad.get_annual_salary();
        borrower.finance.wage_budget = Some(CurrencyValue::new(
            f64::from(payroll) + budget,
            Currency::Usd,
        ));
        if known {
            home.clubs[0].loan_placements.record_placement(2, day);
            borrower.market_ledger.record_signing(1, day);
        }
        foreign.clubs.push(borrower);
        foreign.regulations.foreign_player_limit = Some(if quota { 1 } else { 0 });
        home.transfer_market.listings.clear();
        let p = home.clubs[0].teams.teams[1].players.find_mut(200).unwrap();
        TestDisplay::at_level(p, day, 82);
        p.contract.as_mut().unwrap().salary = 40_000;
        p.happiness.starter_ratio = 0.0;
        home.clubs[0].on_pathway_loan_staged(200, LoanOutReason::NeedsFirstTeamMinutes, day);
        let p = home.clubs[0].teams.teams[1].players.find_mut(200).unwrap();
        p.plan.as_mut().unwrap().loan_subsidy = Some(0.85);
        let mut data = SimulatorData::new(
            day.and_hms_opt(12, 0, 0).unwrap(),
            vec![Continent::new(
                1,
                "Europe".into(),
                vec![home, foreign],
                vec![],
            )],
            GlobalCompetitions::new(vec![]),
        );
        Self::publish(&mut data, day);
        (data, day)
    }
}

impl LoanPipeline {
    /// Used by the country publication pass, before it creates any listing.
    pub(crate) fn blocked_keepers() -> (SimulatorData, NaiveDate) {
        let day = Fx::monday();
        let mut data = Outreach::world(1);
        Outreach::approve(&mut data, day);
        (data, day)
    }
}

#[test]
fn a_foreign_brief_cannot_override_a_players_choice_or_a_filled_role() {
    use crate::club::player::mind::access::{Blockage, CareerAccess};
    use crate::club::player::mind::objective::Action;
    for filled in [false, true] {
        let (mut data, day) = Outreach::abroad(true, true, 20_000.0);
        if filled {
            let team = data.club_mut(2).unwrap().teams.main_mut().unwrap();
            for id in 311..314 {
                let mut rb = TestPlayer::new(id)
                    .on(day)
                    .country_id(2)
                    .position(PlayerPositionType::DefenderRight)
                    .position_level(20)
                    .age(25)
                    .fit()
                    .build();
                TestDisplay::at_level(&mut rb, day, 115);
                team.players.add(rb);
            }
        } else {
            let p = data.club_mut(1).unwrap().teams.teams[1]
                .players
                .find_mut(200)
                .unwrap();
            p.mind.career.history.observe(
                1,
                day,
                CareerAccess {
                    club: 1,
                    available: true,
                    settled: true,
                    cause: Some(Blockage::NoProgramme),
                    ..Default::default()
                },
            );
            p.review_objective(&p.mind_situation(day, 1, "gb"), day, 1);
            p.mind.career.objective.as_mut().unwrap().action = Action::Settle;
        }
        Outreach::review(&mut data, day);
        assert!(
            data.country(2)
                .unwrap()
                .transfer_market
                .negotiations
                .is_empty()
        );
    }
}

impl Outreach {
    fn scan_opening(data: &mut SimulatorData, day: NaiveDate) {
        Self::scan_market(data, day, true);
    }

    fn scan_market(data: &mut SimulatorData, day: NaiveDate, familiar: bool) {
        Self::scan_pool(data, day, familiar, 0);
    }

    fn scan_pool(data: &mut SimulatorData, day: NaiveDate, familiar: bool, extra: u32) {
        use crate::transfers::market::knowledge::PlacementReachIndex;
        use crate::transfers::market::map::CorridorWeight;
        use crate::transfers::scouting::ScoutingPass;
        use crate::transfers::view::world::{WorldPool, WorldPoolIndex};
        use crate::{StaffClubContract, StaffPosition, StaffStatus, StaffStub};
        // The leagues trade with one another, although these two clubs
        // have never placed a player with one another.
        let info = data.country_info.get_mut(&2).unwrap();
        info.code = "be".into();
        info.transfer_profile.import.push(CorridorWeight {
            country_id: 1,
            weight: 0.8,
            money: false,
        });
        data.rebuild_market_map();
        let map = data.market_map.clone();
        let mut world = ScoutingPass::collect_player_pool(data.country(1).unwrap(), day, true);
        let offer = world.iter().find(|p| p.player_id == 200).unwrap().clone();
        assert_eq!(offer.observable_level, 0);
        assert!(offer.placement.is_some() && offer.is_loan_listed);
        world.extend((0..extra).map(|id| {
            let mut other = offer.clone();
            other.player_id = 1000 + id;
            other
        }));
        let index = WorldPoolIndex::build(&world);
        let country = data.country_mut(2).unwrap();
        let mut scout = StaffStub::build();
        scout.id = 520;
        scout.contract = Some(StaffClubContract::new(
            35_000,
            day + Duration::days(730),
            StaffPosition::Scout,
            StaffStatus::Active,
        ));
        if familiar {
            scout
                .staff_attributes
                .knowledge
                .known_regions
                .push(offer.region);
        }
        country.clubs[0]
            .teams
            .main_mut()
            .unwrap()
            .staffs
            .staffs
            .push(scout);
        for _ in 0..2 {
            LoanPipeline::scan_foreign_loan_market(
                country,
                WorldPool::new(&world, &index).foreign(2),
                day,
                &map,
                &PlacementReachIndex::default(),
            );
        }
    }

    fn delivered(data: &mut SimulatorData, date: NaiveDate) {
        use crate::club::player::statistics::AppearanceCompetition;
        use crate::r#match::{PlayerMatchEndStats, SelectionContext};
        let team = data.club_mut(2).unwrap().teams.main_mut().unwrap();
        assert!(team.players.contains(200));
        let ctx = SelectionContext {
            date,
            ..Default::default()
        };
        let squad = team.get_enhanced_match_squad(&[], &ctx);
        assert!(
            squad.main_squad.iter().any(|p| p.id == 200),
            "{:?}",
            squad.main_squad.iter().map(|p| p.id).collect::<Vec<_>>()
        );
        let p = data.player_mut(200).unwrap();
        let shirt = p.position();
        let stats = PlayerMatchEndStats::neutral(shirt.position_group(), 90, 6.8);
        TestDisplay::record_for_team(p, date, shirt, &stats, TeamType::Main);
        let mut ctx = (*p.statistics.appearance_evidence().last().unwrap().context).clone();
        ctx.club_id = Some(2);
        ctx.team_id = Some(20);
        ctx.competition = Some(AppearanceCompetition::League);
        p.observe_loan_role_fixture(&ctx, true, Some((true, 90)));
        let record = &p.placement().unwrap().opportunities;
        assert_eq!((record.starts, record.minutes), (1, 90));
    }
}

#[test]
fn a_local_club_can_scout_a_free_upgrade_without_a_request_or_a_foreign_network() {
    use crate::TeamReputation;
    use crate::transfers::loan::release::ReleaseGround;
    let _seed = RandomEngine::hold_seed_for_test(17);
    for (subsidy, enquiries) in [(0.85, 0), (1.0, 1)] {
        let (mut data, day) = Outreach::abroad(false, true, 0.);
        let parent = data.club_mut(1).unwrap();
        parent.teams.main_mut().unwrap().reputation = TeamReputation::new(8600, 8600, 8600);
        let player = parent.teams.teams[1].players.find_mut(200).unwrap();
        player.plan.as_mut().unwrap().loan_subsidy = Some(subsidy);
        player.country_id = 3;
        player.birth_date = day - Duration::days(19 * 365);
        player.statistics = Default::default();
        player.happiness.appearances_tracked = 0;
        assert!(parent.decide_release(1, 200, day, ReleaseGround::Blocked));
        let country = data.country_mut(2).unwrap();
        country.code = "be".into();
        let club = &mut country.clubs[0];
        club.transfer_plan.transfer_requests.clear();
        let team = club.teams.main_mut().unwrap();
        team.reputation = TeamReputation::new(2400, 2400, 2400);
        let formation = *team.tactics().positions();
        for (p, &position) in team
            .players
            .players
            .iter_mut()
            .zip(formation.iter().skip(1))
        {
            p.positions.positions[0].position = position;
            p.statistics = Default::default();
            TestDisplay::at_level(p, day, 60);
        }
        assert!(
            team.players
                .iter()
                .any(|p| p.position() == PlayerPositionType::DefenderRight)
        );
        Outreach::scan_market(&mut data, day, false);
        let country = data.country(2).unwrap();
        let leads = &country.clubs[0].transfer_plan.loan_enquiries;
        assert_eq!(leads.len(), enquiries, "{leads:?}");
        assert!(
            leads
                .iter()
                .all(|l| l.player == 200 && l.request.is_none() && l.wage == 0)
        );
        assert!(country.transfer_market.negotiations.is_empty());
    }
}

impl Outreach {
    fn unfamiliar(stream: u32) -> (SimulatorData, NaiveDate) {
        let (mut data, day) = Outreach::abroad(false, true, 20_000.);
        let source = data.club(1).unwrap();
        assert_eq!(source.loan_placements.knowledge(2, day), 0.);
        let player = data.player_mut(200).unwrap();
        player.country_id = 3;
        player.statistics = Default::default();
        let country = data.country_mut(2).unwrap();
        country.code = "be".into();
        let team = country.clubs[0].teams.main_mut().unwrap();
        let positions = *team.tactics().positions();
        let rest = positions
            .iter()
            .filter(|&&s| s != PlayerPositionType::DefenderRight);
        for (p, &position) in team.players.players.iter_mut().zip(rest) {
            p.positions.positions[0].position = position;
            p.statistics = Default::default();
            TestDisplay::at_level(p, day, 85);
        }
        country.transfer_market.next_negotiation_id = stream;
        (data, day)
    }
}

#[test]
fn a_large_foreign_shortlist_asks_the_same_questions_with_one_or_many_workers() {
    use rayon::ThreadPoolBuilder;
    let _seed = RandomEngine::hold_seed_for_test(17);
    let replay = |workers| {
        ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                RandomEngine::with_country_stream(7, || {
                    let (mut data, day) = Outreach::unfamiliar(7);
                    Outreach::scan_pool(&mut data, day, true, 4200);
                    let plan = &data.club(2).unwrap().transfer_plan;
                    let questions: Vec<_> = plan
                        .loan_enquiries
                        .iter()
                        .map(|q| (q.player, q.request, q.rank()))
                        .collect();
                    assert!(!questions.is_empty());
                    (questions, RandomEngine::gen_f64())
                })
            })
    };
    assert_eq!(replay(1), replay(4));
}

#[test]
fn an_unfamiliar_borrower_can_request_one_specific_job_without_opening_the_country() {
    let _seed = RandomEngine::hold_seed_for_test(17);
    let mut signed = false;
    for stream in [7, 17, 29, 43, 61, 89, 107, 120] {
        RandomEngine::with_country_stream(stream, || {
            let (mut data, day) = Outreach::unfamiliar(stream as u32);
            Outreach::scan_opening(&mut data, day);
            let country = data.country(2).unwrap();
            let questions = &country.clubs[0].transfer_plan.loan_enquiries;
            assert_eq!(questions.len(), 1, "{questions:?}");
            assert_eq!(questions[0].player, 200);
            let mut question = questions[0];
            assert!(country.transfer_market.negotiations.is_empty());
            // Published evidence arrives between the private question and
            // the owner's next review. It can save the scout a second trip.
            TestDisplay::at_level(data.player_mut(200).unwrap(), day, 82);
            Outreach::review(&mut data, day);
            let plan = &data.club(2).unwrap().transfer_plan;
            assert!(plan.loan_enquiries.is_empty());
            question.day = day + Duration::days(1);
            assert!(question.repeated(plan));
            question.request = None;
            assert!(question.repeated(plan));
            let original = question.wage;
            question.wage = 0;
            assert!(!question.repeated(plan));
            question.wage = original;
            question.day = day + Duration::days(7);
            assert!(!question.repeated(plan));
            assert_eq!(data.club(1).unwrap().loan_placements.knowledge(2, day), 0.);
            if data
                .country(2)
                .unwrap()
                .transfer_market
                .negotiations
                .values()
                .any(|t| t.player_id == 200)
                && LoanPipeline::settle_loan(&mut data, 2, 200, day)
            {
                let (p, team) = data.player_with_team(200).unwrap();
                assert!(p.is_on_loan() && team.club_id == 2);
                Outreach::delivered(&mut data, day + Duration::days(10));
                signed = true;
            }
        });
    }
    assert!(signed);
}

impl Outreach {
    fn untried_visit(stream: u64, potential: u8) -> (SimulatorData, NaiveDate, LoanVisit) {
        use crate::TrainingType;
        use crate::club::player::training::SessionReport;
        use crate::club::player::training::observation::TrainingPlace;
        use crate::club::team::fitness::fixture_window::FixtureRun;
        use crate::transfers::loan::release::ReleaseGround;
        let (mut data, day) = Outreach::abroad_at(false, true, 20_000., 0);
        let p = data.player_mut(200).unwrap();
        p.birth_date = day - Duration::days(19 * 365);
        p.player_attributes.current_ability = 78;
        p.player_attributes.potential_ability = potential;
        p.plan.as_mut().unwrap().loan_subsidy = Some(1.0);
        p.country_id = 3;
        p.statistics = Default::default();
        p.happiness.appearances_tracked = 0;
        for days in 1..=12 {
            p.training_history.record_session(&SessionReport {
                drill: None,
                registration: p.registration,
                date: day - Duration::days(days),
                place: TrainingPlace {
                    club: Some(1),
                    team: Some(11),
                },
                session: TrainingType::Defending,
                ordinal: 0,
                coach: 12,
                position: p.position(),
                grade: 9.0,
            });
        }
        assert!(
            data.club_mut(1)
                .unwrap()
                .decide_release(1, 200, day, ReleaseGround::Blocked)
        );
        let country = data.country_mut(2).unwrap();
        country.code = "be".into();
        let team = country.clubs[0].teams.main_mut().unwrap();
        let dates: Vec<_> = (0..30).map(|i| day + Duration::days(24 + 7 * i)).collect();
        team.fixture_window.domestic = FixtureRun::dated(&dates, &[], 0.6);
        let positions = *team.tactics().positions();
        let rest = positions
            .iter()
            .filter(|&&s| s != PlayerPositionType::DefenderRight);
        for (p, &position) in team.players.players.iter_mut().zip(rest) {
            p.positions.positions[0].position = position;
            p.statistics = Default::default();
            TestDisplay::at_level(p, day, 85);
        }
        country.transfer_market.next_negotiation_id = stream as u32;
        Outreach::scan_opening(&mut data, day);
        assert_eq!(data.club(2).unwrap().transfer_plan.loan_enquiries.len(), 1);
        Outreach::review(&mut data, day);
        let first = data.club(2).unwrap().transfer_plan.loan_visits[0].clone();
        (data, dates[0], first)
    }

    fn untried_followup(stream: u64, potential: u8) -> (SimulatorData, NaiveDate, LoanVisit) {
        let (mut data, fixture, first) = Self::untried_visit(stream, potential);
        first.deliver_for_test(data.player_mut(200).unwrap(), 11.5);
        Outreach::review(&mut data, first.scheduled + Duration::days(1));
        let plan = &data.club(2).unwrap().transfer_plan;
        assert_eq!(plan.loan_visits.len(), 1);
        let second = plan.loan_visits[0].clone();
        assert!(second.scheduled > first.scheduled, "{second:?}");
        assert!(!second.confirmed());
        assert!(
            data.country(2)
                .unwrap()
                .transfer_market
                .negotiations
                .is_empty()
        );
        (data, fixture, first)
    }

    fn untried_bid(stream: u64, potential: u8) -> (SimulatorData, NaiveDate, NaiveDate, String) {
        use crate::club::staff::perception::AbilityEstimator;
        let (mut data, fixture, first) = Self::untried_followup(stream, potential);
        let second = data.club(2).unwrap().transfer_plan.loan_visits[0].clone();
        second.deliver_for_test(data.player_mut(200).unwrap(), 11.);
        let next = second.scheduled + Duration::days(1);
        Outreach::review(&mut data, next);
        let p = data.player_mut(200).unwrap();
        assert_eq!(p.statistics.total_games(), 0);
        assert_eq!(AbilityEstimator::level_on(p, next), 0);
        assert!(data.club(2).unwrap().transfer_plan.loan_visits[0].confirmed());
        let market = &data.country(2).unwrap().transfer_market;
        let offer = &market
            .negotiations
            .values()
            .find(|n| n.player_id == 200)
            .unwrap()
            .current_offer;
        let terms = offer.personal_terms.as_ref().unwrap();
        assert!(terms.full_retention && offer.honours_retention());
        assert_eq!(
            (
                offer.base_fee.amount,
                terms.borrower_wage,
                terms.loan_match_fee
            ),
            (0., Some(0), Some(0))
        );
        let comparison = format!("{first:?} {second:?} {offer:?}");
        let reading = terms.arrival_assessment.unwrap();
        assert!(reading.access.private && reading.access.confirmed);
        assert_eq!(reading.access.assessed, second.scheduled);
        (data, next, fixture, comparison)
    }
}

#[test]
fn an_unseen_full_back_can_be_invited_again_after_an_internal_move() {
    use std::mem::take;
    let _seed = RandomEngine::hold_seed_for_test(17);
    RandomEngine::with_country_stream(7, || {
        let (mut data, _, first) = Outreach::untried_visit(7, 100);
        let day = first.invited + Duration::days(1);
        let owner = data.club_mut(1).unwrap();
        let p = owner.teams.teams[1].players.take_player(&200).unwrap();
        owner
            .teams
            .teams
            .push(Fx::team(12, 1, TeamType::U18, 4100, vec![p]));
        let mut practice = first.clone();
        practice.team = 12;
        practice.scheduled = day;
        practice.deliver_for_test(owner.teams.teams[2].players.find_mut(200).unwrap(), 11.);
        // The player is between adverts. A question may wait, but the
        // old appointment cannot be switched to the new training ground.
        let candidates = take(&mut owner.transfer_plan.loan_out_candidates);
        Outreach::review(&mut data, day);
        let plan = &data.club(2).unwrap().transfer_plan;
        assert!(plan.loan_visits.is_empty());
        assert_eq!(plan.recent_enquiries.len(), 1);
        assert!(plan.recent_enquiries[0].interrupted());
        let next = day + Duration::days(1);
        data.club_mut(1).unwrap().transfer_plan.loan_out_candidates = candidates;
        Outreach::review(&mut data, next);
        let plan = &data.club(2).unwrap().transfer_plan;
        assert_eq!(plan.loan_visits.len(), 1);
        let new = &plan.loan_visits[0];
        assert_eq!(
            (new.team, new.invited, new.registration),
            (12, next, first.registration)
        );
        assert!(new.scheduled > next && !new.assessed() && !new.reviewed);
        assert!(
            data.country(2)
                .unwrap()
                .transfer_market
                .negotiations
                .is_empty()
        );
    });
}

#[test]
fn an_interrupted_visit_cannot_renew_expired_consent_or_cross_a_registration() {
    let _seed = RandomEngine::hold_seed_for_test(17);
    for reason in ["expires", "registration", "observed", "withdrawn", "week"] {
        RandomEngine::with_country_stream(7, || {
            let (mut data, _, first) = if reason == "observed" {
                Outreach::untried_followup(7, 100)
            } else {
                Outreach::untried_visit(7, 100)
            };
            let mut day = first.scheduled + Duration::days(2);
            let owner = data.club_mut(1).unwrap();
            let mut p = owner.teams.teams[1].players.take_player(&200).unwrap();
            match reason {
                "expires" => day = first.invited + Duration::days(29),
                "registration" => p.registration += 1,
                "withdrawn" => p.mind.career.history.home.cover = true,
                _ => {}
            }
            owner
                .teams
                .teams
                .push(Fx::team(12, 1, TeamType::U18, 4100, vec![p]));
            owner.transfer_plan.loan_out_candidates.clear();
            Outreach::review(&mut data, day);
            if reason == "week" {
                let plan = &data.club(2).unwrap().transfer_plan;
                let q = &plan.recent_enquiries[0];
                assert!(q.same_squad(first.registration, 12));
                assert!(!q.same_squad(first.registration, 11));
                assert!(!q.same_squad(first.registration + 1, 12));
                Outreach::review(&mut data, day + Duration::days(7));
            }
            let plan = &data.club(2).unwrap().transfer_plan;
            assert!(plan.loan_visits.is_empty(), "{reason}");
            // An independent question about the public listing may still be on file.
            assert!(
                plan.recent_enquiries.iter().all(|q| !q.interrupted()),
                "{reason}"
            );
            assert!(
                data.country(2)
                    .unwrap()
                    .transfer_market
                    .negotiations
                    .is_empty()
            );
        });
    }
}

#[test]
fn a_temporary_signing_blocks_the_offer_but_preserves_the_booked_second_drill() {
    let _seed = RandomEngine::hold_seed_for_test(17);
    RandomEngine::with_country_stream(7, || {
        let (mut data, _, _) = Outreach::untried_followup(7, 100);
        let second = data.club(2).unwrap().transfer_plan.loan_visits[0].clone();
        let day = second.scheduled;
        let mut rival = TestPlayer::new(409)
            .age(25)
            .position(PlayerPositionType::DefenderRight)
            .on(day)
            .fit()
            .build();
        TestDisplay::at_level(&mut rival, day, 151);
        data.club_mut(2)
            .unwrap()
            .teams
            .main_mut()
            .unwrap()
            .players
            .add(rival);
        Outreach::review(&mut data, day);
        let plan = &data.club(2).unwrap().transfer_plan;
        assert!(plan.visiting(second.observer, day));
        assert_eq!(plan.loan_visits.len(), 1);
        assert!(!plan.loan_visits[0].assessed());
        second.deliver_for_test(data.player_mut(200).unwrap(), 11.);
        Outreach::review(&mut data, day + Duration::days(1));
        let filed = &data.club(2).unwrap().transfer_plan.loan_visits[0];
        assert!(filed.confirmed() && !filed.answered);
        assert!(
            data.country(2)
                .unwrap()
                .transfer_market
                .negotiations
                .is_empty()
        );
        data.club_mut(2)
            .unwrap()
            .teams
            .main_mut()
            .unwrap()
            .players
            .take_player(&409)
            .unwrap();
        Outreach::review(&mut data, day + Duration::days(2));
        assert!(
            data.country(2)
                .unwrap()
                .transfer_market
                .has_active_negotiation_for(200, 2)
        );
    });
}

#[test]
fn a_live_loan_bid_gets_an_owner_review_before_the_release_lapses() {
    use crate::PlayerStatusType;
    use crate::transfers::view::world::{WorldPool, WorldPoolIndex};
    let _seed = RandomEngine::hold_seed_for_test(17);
    for (case, expected) in [
        ("foreign", true),
        ("domestic", true),
        ("withdrawn", false),
        ("lapsed", false),
        ("sale", false),
        ("different registration", false),
        ("cover", false),
        ("promise", false),
        ("short contract", false),
        ("late review", false),
    ] {
        RandomEngine::with_country_stream(7, || {
            let (mut data, day, _, _) = Outreach::untried_bid(7, 100);
            let end = data.player(200).unwrap().release_deadline(day).unwrap();
            let tomorrow = end + Duration::days(1);
            let review = if case == "late review" { tomorrow } else { end };
            data.date = review.and_hms_opt(0, 0, 0).unwrap();
            let n = data
                .country_mut(2)
                .unwrap()
                .transfer_market
                .negotiations
                .values_mut()
                .find(|n| n.player_id == 200)
                .unwrap();
            n.expiry_date = tomorrow + Duration::days(2);
            match case {
                "domestic" => n.selling_country_id = None,
                "withdrawn" => n.reject(),
                "lapsed" => n.expiry_date = end,
                "sale" => n.is_loan = false,
                _ => {}
            }
            let p = data.player_mut(200).unwrap();
            p.statuses.add(day, PlayerStatusType::Bid);
            if case == "foreign" {
                p.statuses.add(end, PlayerStatusType::Trn);
            }
            match case {
                "different registration" => p.registration += 1,
                "cover" => p.mind.career.history.home.cover = true,
                "promise" => {
                    p.contract.as_mut().unwrap().promised_squad_status =
                        Some((PlayerSquadStatus::FirstTeamRegular, tomorrow))
                }
                "short contract" => {
                    p.contract.as_mut().unwrap().expiration = end + Duration::days(60)
                }
                _ => {}
            }
            let index = WorldPoolIndex::build(&[]).with_market(&data);
            let owner = data.club_mut(1).unwrap();
            owner.review_loan_window(review, false, WorldPool::new(&[], &index));
            owner.renew_releases(tomorrow);
            let p = data.player(200).unwrap();
            assert!(p.move_is_agreed());
            assert_eq!(
                p.released_for_minutes(tomorrow),
                expected,
                "{case} {:?}",
                p.plan
            );
        });
    }
}

#[test]
fn an_owners_deadline_waits_for_the_foreign_reply_then_reviews_the_same_registration_once() {
    use crate::PathwayStage;
    use crate::transfers::view::world::{WorldPool, WorldPoolIndex};
    let _seed = RandomEngine::hold_seed_for_test(17);
    RandomEngine::with_country_stream(7, || {
        let (mut data, day, _, _) = Outreach::untried_bid(7, 100);
        let registration = data.player(200).unwrap().registration;
        let index = WorldPoolIndex::build(&[]).with_market(&data);
        let market = WorldPool::new(&[], &index);
        assert!(market.negotiating_loan(1, 200, registration));
        assert!(!market.negotiating_loan(2, 200, registration));
        assert!(!market.negotiating_loan(1, 200, registration + 1));
        let owner = data.club_mut(1).unwrap();
        owner.review_loan_window(day, true, market);
        assert_eq!(
            owner.transfer_plan.deferred_loan_reviews,
            [(200, registration)]
        );
        assert_eq!(
            data.player(200).unwrap().pathway_stage(),
            PathwayStage::LoanOut
        );
        data.country_mut(2)
            .unwrap()
            .transfer_market
            .negotiations
            .values_mut()
            .find(|n| n.player_id == 200)
            .unwrap()
            .reject();
        let index = WorldPoolIndex::build(&[]).with_market(&data);
        let market = WorldPool::new(&[], &index);
        assert!(!market.negotiating_loan(1, 200, registration));
        let owner = data.club_mut(1).unwrap();
        owner.transfer_plan.loan_out_candidates.clear();
        owner.review_loan_window(day + Duration::days(1), false, market);
        assert!(owner.transfer_plan.deferred_loan_reviews.is_empty());
        assert_eq!(
            data.player(200).unwrap().pathway_stage(),
            PathwayStage::Reassess
        );
        let p = data.player(200).unwrap();
        assert!(!p.move_is_agreed() && !p.released_for_minutes(day + Duration::days(1)));
    });
}

#[test]
fn a_foreign_club_can_sign_an_outfielder_before_his_first_official_appearance() {
    use crate::transfers::view::world::{WorldPool, WorldPoolIndex};
    let _seed = RandomEngine::hold_seed_for_test(17);
    let mut signed = false;
    for stream in [7, 17, 29, 43, 61, 89, 107, 120] {
        let run = |potential| {
            RandomEngine::with_country_stream(stream, || {
                let (mut data, next, fixture, comparison) =
                    Outreach::untried_bid(stream, potential);
                let market = &data.country(2).unwrap().transfer_market;
                let reading = market
                    .negotiations
                    .values()
                    .find(|n| n.player_id == 200)
                    .unwrap()
                    .current_offer
                    .personal_terms
                    .as_ref()
                    .unwrap()
                    .arrival_assessment
                    .unwrap();
                let index = WorldPoolIndex::build(&[]).with_market(&data);
                data.club_mut(1).unwrap().review_loan_window(
                    next,
                    true,
                    WorldPool::new(&[], &index),
                );
                let agreed = LoanPipeline::settle_loan(&mut data, 2, 200, next);
                if agreed {
                    let (p, team) = data.player_with_team(200).unwrap();
                    assert!(p.is_on_loan() && team.club_id == 2);
                    assert_eq!((p.owner_wage(), p.roster_wage()), (40_000, 0));
                    let loan = p.contract_loan.as_ref().unwrap();
                    assert_eq!(
                        loan.loan_arrival_assessment,
                        Some((next - Duration::days(1), reading.level))
                    );
                    assert!(loan.arrival_grade(2, next + Duration::days(43)).is_none());
                    Outreach::delivered(&mut data, fixture);
                }
                (comparison, agreed, RandomEngine::gen_f64())
            })
        };
        let result = run(80);
        assert_eq!(run(120), result);
        assert_eq!(run(180), result);
        signed |= result.1;
    }
    assert!(signed);
}

#[test]
fn an_unplayed_outfielder_can_get_one_revised_offer_before_signing() {
    use crate::transfers::deal::{NegotiationPhase, TransferNegotiation};
    use crate::transfers::loan::observation::{LoanCondition, LoanPhase, LoanReview};
    let _seed = RandomEngine::hold_seed_for_test(17);
    RandomEngine::with_country_stream(7, || {
        let (mut data, day, _, _) = Outreach::untried_bid(7, 100);
        let country = data.country_mut(2).unwrap();
        let n = country
            .transfer_market
            .negotiations
            .values_mut()
            .next()
            .unwrap();
        n.phase = NegotiationPhase::ClubNegotiation {
            started: day,
            round: 1,
        };
        n.phase_expiry = day;
        let id = n.id;
        let old = n.current_offer.personal_terms.as_mut().unwrap();
        old.playing_time.as_mut().unwrap().share = 1.;
        old.loan_min_appearances = old.loan_expected_fixtures;
        let expiry = n.expiry_date;
        let read = |country: &Country| {
            LoanReview::read(
                country,
                &country.transfer_market.negotiations[&id],
                day,
                day + Duration::days(3),
                LoanPhase::Club,
                None,
            )
        };
        let report = read(country);
        assert_eq!(report.role, LoanCondition::Forecast, "{report:?}");
        for veto in [
            LoanReview {
                phase: LoanPhase::Medical,
                ..report
            },
            LoanReview {
                parent: LoanCondition::Cover,
                ..report
            },
            LoanReview {
                capacity: LoanCondition::Wage,
                ..report
            },
        ] {
            assert!(!TransferNegotiation::reoffer_minutes(country, veto));
        }
        assert!(
            TransferNegotiation::reoffer_minutes(country, report),
            "{report:?}"
        );
        assert!(!TransferNegotiation::reoffer_minutes(country, report));
        assert_eq!(read(country).veto(), None);
        let n = &country.transfer_market.negotiations[&id];
        assert_eq!(n.expiry_date, expiry);
        assert!(n.funded_placement());
        let n = country.transfer_market.negotiations.get_mut(&id).unwrap();
        n.current_offer.base_fee.amount = 1.;
        assert!(!n.funded_placement());
        n.current_offer.base_fee.amount = 0.;
        n.current_offer
            .personal_terms
            .as_mut()
            .unwrap()
            .borrower_wage = Some(1);
        assert!(!n.funded_placement());
        n.current_offer
            .personal_terms
            .as_mut()
            .unwrap()
            .borrower_wage = Some(0);
        n.is_loan = false;
        assert!(!n.funded_placement());
        n.is_loan = true;
        assert_eq!(n.counter_offers.len(), 1);
        assert!(matches!(
            n.phase,
            NegotiationPhase::ClubNegotiation { round: 2, .. }
        ));
        let old = n.counter_offers[0].personal_terms.as_ref().unwrap();
        let new = n.current_offer.personal_terms.as_ref().unwrap();
        assert_eq!(old.loan_end, new.loan_end);
        assert_eq!(old.playing_time.as_ref().unwrap().share, 1.);
        let share = new.playing_time.as_ref().unwrap().share;
        assert!((0.25..1.).contains(&share));
        assert!(new.loan_min_appearances.unwrap() > 0);
        assert_eq!((new.borrower_wage, new.loan_match_fee), (Some(0), Some(0)));
        assert!(n.current_offer.honours_retention());
    });
}

#[test]
fn a_foreign_borrower_without_wage_room_sees_the_authorised_package() {
    use crate::transfers::loan::release::ReleaseGround;
    use crate::transfers::view::world::{WorldPool, WorldPoolIndex};
    let _seed = RandomEngine::hold_seed_for_test(17);
    for known in [true, false] {
        let mut signed = false;
        for stream in [7, 17, 29, 43, 61, 89, 107, 120] {
            RandomEngine::with_country_stream(stream, || {
                let (mut data, day) = Outreach::abroad(known, true, 0.);
                data.country_mut(2)
                    .unwrap()
                    .transfer_market
                    .next_negotiation_id = stream as u32;
                let p = data.club_mut(1).unwrap().teams.teams[1]
                    .players
                    .find_mut(200)
                    .unwrap();
                p.plan.as_mut().unwrap().loan_subsidy = Some(1.);
                p.contract.as_mut().unwrap().salary = 100_000;
                if !known {
                    // A home-country introduction can lead to registration
                    // even without an existing route between the two clubs.
                    p.country_id = 2;
                    assert!(data.club_mut(1).unwrap().decide_release(
                        1,
                        200,
                        day - Duration::days(27),
                        ReleaseGround::Blocked
                    ));
                }
                Outreach::review(&mut data, day);
                let market = &data.country(2).unwrap().transfer_market;
                let offer = &market
                    .negotiations
                    .values()
                    .find(|n| n.player_id == 200)
                    .unwrap()
                    .current_offer;
                assert!(offer.personal_terms.as_ref().unwrap().full_retention);
                assert!(offer.honours_retention());
                let terms = offer.personal_terms.as_ref().unwrap();
                assert_eq!(terms.borrower_wage, Some(0));
                assert_eq!(terms.loan_match_fee, Some(0));
                assert_eq!(offer.base_fee.amount, 0.);
                if !known {
                    // This offer arrives just before the parent's review.
                    // Deliver it through the ordinary medical and registration.
                    let end = day + Duration::days(1);
                    assert_eq!(data.player(200).unwrap().release_deadline(day), Some(end));
                    data.date = end.and_hms_opt(0, 0, 0).unwrap();
                    let index = WorldPoolIndex::build(&[]).with_market(&data);
                    data.club_mut(1).unwrap().review_loan_window(
                        end,
                        false,
                        WorldPool::new(&[], &index),
                    );
                    assert!(
                        data.player(200)
                            .unwrap()
                            .released_for_minutes(end + Duration::days(1))
                    );
                }
                if LoanPipeline::settle_loan(&mut data, 2, 200, day) {
                    let (p, team) = data.player_with_team(200).unwrap();
                    assert_eq!(team.club_id, 2);
                    let loan = p.contract_loan.as_ref().unwrap();
                    assert_eq!((p.owner_wage(), p.roster_wage()), (100_000, 0));
                    assert_eq!((loan.salary, loan.parent_wage_share_pct()), (0, 100));
                    signed = true;
                }
            });
        }
        assert!(signed, "previous club contact={known}");
    }
}

#[test]
fn a_players_home_or_previous_club_can_introduce_a_third_tier_borrower() {
    let _seed = RandomEngine::hold_seed_for_test(17);
    for (passport, former, quota, expected) in [
        (1, None, true, false),
        (2, None, true, true),
        (1, Some(2), true, true),
        (1, Some(2), false, true),
    ] {
        RandomEngine::with_country_stream(17, || {
            let (mut data, day) = Outreach::abroad(false, quota, 20_000.);
            let player = data.player_mut(200).unwrap();
            player.country_id = passport;
            player.sold_from = former.map(|club| (club, 40_000.0));
            Outreach::review(&mut data, day);
            let buyer = data.country(2).unwrap();
            let offered = buyer
                .transfer_market
                .negotiations
                .values()
                .any(|n| n.player_id == 200 && n.is_loan);
            assert_eq!(
                offered, expected,
                "passport={passport}, last={former:?}, quota={quota}"
            );
        });
    }
}

#[test]
fn a_foreign_full_back_can_take_a_covered_third_tier_vacancy_on_loan_only() {
    use crate::transfers::view::club::ClubView;
    let _seed = RandomEngine::hold_seed_for_test(17);
    for (known, quota, budget) in [(false, true, 20_000.0), (true, true, 100.0)] {
        let (mut data, day) = Outreach::abroad(known, quota, budget);
        Outreach::review(&mut data, day);
        assert!(
            data.country(2)
                .unwrap()
                .transfer_market
                .negotiations
                .is_empty(),
            "known={known} quota={quota} budget={budget}"
        );
    }
    let mut signed = false;
    for stream in [7, 17, 29, 43, 61, 89, 107, 120] {
        RandomEngine::with_country_stream(stream, || {
            let (mut data, day) = Outreach::abroad(true, false, 20_000.0);
            let country = data.country_mut(2).unwrap();
            country.transfer_market.next_negotiation_id = stream as u32;
            assert!(!ClubView::can_reserve_wage(country, 2, 200, 40_000));
            Outreach::review(&mut data, day);
            let market = &data.country(2).unwrap().transfer_market;
            let talk = market
                .negotiations
                .values()
                .find(|t| t.player_id == 200)
                .unwrap_or_else(|| {
                    panic!(
                        "no loan for the requested shirt: {:?}",
                        data.club(1).unwrap().transfer_plan.placement_searches
                    )
                });
            let terms = talk.current_offer.personal_terms.as_ref().unwrap();
            assert!(matches!(terms.borrower_wage, Some(1..=20_000)));
            assert!(terms.playing_time.as_ref().unwrap().share >= 0.25);
            assert!(talk.staged_stance.is_some());
            if LoanPipeline::settle_loan(&mut data, 2, 200, day) {
                let (p, team) = data.player_with_team(200).unwrap();
                assert_eq!((team.club_id, team.league_id), (2, Some(3)));
                assert_eq!(p.statistics.total_games(), 0);
                assert!(p.is_on_loan());
                signed = true;
            }
        });
    }
    assert!(signed);
}

#[test]
fn booking_a_visit_invalidates_another_projection_for_the_same_pair() {
    use crate::transfers::loan::foreign::{Invitation, InvitationRound};
    use crate::transfers::loan::placement::Reply;
    let _seed = RandomEngine::hold_seed_for_test(17);
    let (mut data, day) = Outreach::third_division();
    let visit = data
        .club_mut(2)
        .unwrap()
        .transfer_plan
        .loan_visits
        .pop()
        .unwrap();
    let mut round = InvitationRound::default();
    round.prepare(&data, day, [(1, 2)].into_iter());
    round.prepare_contacts(&data, day);
    let mut offer = Invitation::new(&data, 1, 200, day).unwrap();
    offer.project(&data, &round, 1, 2, visit.fee, None, 0);
    assert_eq!(
        offer.send(&mut data, 1, 2, Some(visit.fee), 0, &mut round),
        Reply::Booked
    );
    assert_eq!(
        offer.send(&mut data, 1, 2, Some(visit.fee), 0, &mut round),
        Reply::Skipped("existing_lead")
    );
    assert_eq!(data.club(2).unwrap().transfer_plan.loan_visits.len(), 1);
}

#[test]
fn a_reserved_shirt_invalidates_a_second_report_from_the_same_morning() {
    let _seed = RandomEngine::hold_seed_for_test(17);
    RandomEngine::with_country_stream(7, || {
        let (mut data, _) = Outreach::third_division();
        let plan = &mut data.club_mut(2).unwrap().transfer_plan;
        let visit = plan.loan_visits[0].clone();
        let day = visit.scheduled + Duration::days(1);
        // Both reports pass the initial check. The first opens negotiations
        // and the live market must close the other before restoring it.
        plan.loan_visits.push(visit.clone());
        let p = data.club_mut(1).unwrap().teams.teams[1]
            .players
            .find_mut(200)
            .unwrap();
        visit.deliver_for_test(p, 12.0);
        Outreach::review(&mut data, day);
        let market = &data.country(1).unwrap().transfer_market;
        assert!(market.has_active_negotiation_for(200, 2));
        let visits = &data.club(2).unwrap().transfer_plan.loan_visits;
        assert_eq!(visits.len(), 1);
        assert!(visits[0].answered);
    });
}

#[test]
fn concurrent_searches_respect_the_last_slot_in_the_same_order_across_workers() {
    use rayon::ThreadPoolBuilder;
    let _seed = RandomEngine::hold_seed_for_test(17);
    let replay = |threads| {
        ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .unwrap()
            .install(|| {
                RandomEngine::with_country_stream(7, || {
                    let day = Fx::monday();
                    let mut data = Outreach::world(7);
                    Outreach::approve(&mut data, day);
                    Outreach::publish(&mut data, day);
                    for club in &mut data.country_mut(1).unwrap().clubs {
                        club.transfer_plan.max_concurrent_negotiations = 1;
                    }
                    Outreach::review(&mut data, day);
                    let mut talks: Vec<_> = data
                        .country(1)
                        .unwrap()
                        .transfer_market
                        .negotiations
                        .values()
                        .map(|n| (n.player_id, n.buying_club_id))
                        .collect();
                    talks.sort_unstable();
                    assert_eq!(talks.len(), 2);
                    assert_ne!(talks[0].1, talks[1].1);
                    let plan = &data.club(1).unwrap().transfer_plan;
                    assert_eq!(plan.placement_searches[&201].last_contact(talks[0].1), None);
                    talks
                })
            })
    };
    assert_eq!(replay(1), replay(4));
}

#[test]
fn identical_scout_visits_offers_and_decisions_across_workers_and_private_ratings() {
    use rayon::ThreadPoolBuilder;
    use rayon::prelude::*;
    let _seed = RandomEngine::hold_seed_for_test(17);
    let replay = |workers, level| {
        ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                [7u64, 17, 29, 43, 61, 89, 107, 120]
                    .into_par_iter()
                    .map(|stream| {
                        RandomEngine::with_country_stream(stream, || {
                            let (mut data, _) = Outreach::third_division_at(level);
                            let visit = data.club(2).unwrap().transfer_plan.loan_visits[0].clone();
                            let day = visit.scheduled + Duration::days(1);
                            data.country_mut(1)
                                .unwrap()
                                .transfer_market
                                .next_negotiation_id = stream as u32;
                            let p = data.club_mut(1).unwrap().teams.teams[1]
                                .players
                                .find_mut(200)
                                .unwrap();
                            visit.deliver_for_test(p, 12.0);
                            Outreach::review(&mut data, day);
                            let talk = data
                                .country(1)
                                .unwrap()
                                .transfer_market
                                .negotiations
                                .values()
                                .find(|t| t.player_id == 200)
                                .unwrap();
                            let offer = format!("{visit:?} {:?}", talk.current_offer);
                            let decided = LoanPipeline::settle_loan(&mut data, 1, 200, day);
                            (offer, decided, RandomEngine::gen_f64())
                        })
                    })
                    .collect::<Vec<_>>()
            })
    };
    let reference = replay(1, 109);
    assert!(reference.iter().any(|r| r.1));
    for (workers, level) in [(4, 109), (1, 110), (4, 55), (2, 160)] {
        assert_eq!(replay(workers, level), reference);
    }
}

#[test]
fn a_foreign_keeper_can_earn_a_free_loan_at_home_without_an_existing_club_contact() {
    use crate::club::staff::perception::AbilityEstimator;
    let _seed = RandomEngine::hold_seed_for_test(17);
    for (code, tier) in [("it", 3), ("ro", 1)] {
        let mut signed = false;
        for stream in [7, 17, 29, 43, 61, 89, 107, 120] {
            RandomEngine::with_country_stream(stream, || {
                let (mut setup, day) = Outreach::stage_keeper(80, true);
                let mut owner = setup.continents.remove(0).countries.remove(0);
                owner.code = "ru".into();
                let buyer = owner.clubs.pop().unwrap();
                let mut host = TestCountry::new(2)
                    .code(code)
                    .league_reputation(4000)
                    .clubs(vec![buyer])
                    .build();
                let mut league = owner.leagues.leagues.pop().unwrap();
                league.settings.tier = tier;
                league.name = "Host league".into();
                host.leagues.leagues = vec![league];
                host.transfer_market.next_negotiation_id = stream as u32;
                let p = owner.clubs[0].teams.teams[1].players.find_mut(200).unwrap();
                p.country_id = 2;
                p.plan.as_mut().unwrap().loan_subsidy = Some(1.);
                let mut data = SimulatorData::new(
                    setup.date,
                    vec![Continent::new(
                        1,
                        "Europe".into(),
                        vec![owner, host],
                        vec![],
                    )],
                    GlobalCompetitions::new(vec![]),
                );
                Outreach::publish(&mut data, day);
                Outreach::review(&mut data, day);
                let plan = &data.club(2).unwrap().transfer_plan;
                assert!(plan.scouting_assignments.is_empty());
                assert_eq!(plan.loan_visits.len(), 1, "{code}");
                let visit = plan.loan_visits[0].clone();
                let date = visit.scheduled + Duration::days(1);
                let p = data.player_mut(200).unwrap();
                visit.deliver_for_test(p, 12.);
                assert_eq!(AbilityEstimator::level_on(p, date), 0);
                Outreach::review(&mut data, date);
                if LoanPipeline::settle_loan(&mut data, 2, 200, date) {
                    let (p, team) = data.player_with_team(200).unwrap();
                    assert_eq!((team.club_id, team.league_id), (2, Some(3)));
                    assert_eq!(p.statistics.total_games(), 0);
                    assert_eq!(p.roster_wage(), 0);
                    signed = true;
                }
            });
        }
        assert!(signed, "{code} tier {tier}");
    }
}

#[test]
fn an_unrated_u20_keeper_reaches_a_serie_c_job_through_one_private_visit() {
    use crate::club::staff::perception::AbilityEstimator;
    let _seed = RandomEngine::hold_seed_for_test(17);
    let mut signed = false;
    for stream in [7, 17, 29, 43, 61, 89, 107, 120] {
        RandomEngine::with_country_stream(stream, || {
            let (mut data, day) = Outreach::listed_keeper(80, true);
            let visit = data.club(2).unwrap().transfer_plan.loan_visits[0].clone();
            assert!(visit.scheduled > day);
            use crate::club::board::sale::ForcedSaleTarget;
            use crate::shared::{Currency, CurrencyValue};
            use crate::transfers::{TransferListing, TransferListingType};
            let c = data.country_mut(1).unwrap();
            c.clubs[0].board.open_sale_mandate(
                ForcedSaleTarget {
                    player_id: 200,
                    asking_price: 90_000_000.0,
                },
                0.0,
                day,
            );
            c.clubs[0].teams.teams[1]
                .players
                .find_mut(200)
                .unwrap()
                .on_listed_by_club("dec_reason_wage_relief", day);
            c.transfer_market.add_listing(TransferListing::new(
                200,
                1,
                11,
                CurrencyValue::new(90_000_000.0, Currency::Usd),
                day,
                TransferListingType::Transfer,
            ));
            assert!(
                c.transfer_market
                    .listings
                    .iter()
                    .any(|row| row.player_id == 200 && row.is_live_sale())
            );
            assert_eq!(
                c.clubs[1].transfer_plan.loan_visits[0].scheduled,
                visit.scheduled
            );
            assert_eq!(visit.observer, 91);
            let date = visit.scheduled + Duration::days(1);
            data.country_mut(1)
                .unwrap()
                .transfer_market
                .next_negotiation_id = stream as u32;
            let p = data.club_mut(1).unwrap().teams.teams[1]
                .players
                .find_mut(200)
                .unwrap();
            visit.deliver_for_test(p, 12.0);
            assert_eq!(AbilityEstimator::level_on(p, date), 0);
            for _ in 0..2 {
                Outreach::review(&mut data, date);
                let market = &data.country(1).unwrap().transfer_market;
                let mut talks = market.negotiations.values().filter(|n| n.player_id == 200);
                let talk = talks
                    .next()
                    .expect("the observer acts before the next owner round");
                assert!(talks.next().is_none());
                let terms = talk.current_offer.personal_terms.as_ref().unwrap();
                assert!(terms.playing_time.as_ref().unwrap().share >= 0.50);
                assert!(terms.arrival_assessment.unwrap().level > 0);
            }
            if LoanPipeline::settle_loan(&mut data, 1, 200, date) {
                let (p, team) = data.player_with_team(200).unwrap();
                assert_eq!((team.club_id, team.league_id), (2, Some(3)));
                assert_eq!(p.statistics.total_games(), 0);
                assert_eq!(AbilityEstimator::level_on(p, date), 0);
                assert_eq!(
                    p.contract_loan.as_ref().unwrap().expiration,
                    LoanPipeline::season_end(data.country(1).unwrap(), 2, date)
                );
                signed = true;
            }
        });
    }
    assert!(signed);
}

#[test]
fn expired_overseas_visits_leave_both_u20_keepers_free_to_find_one_local_job() {
    let (mut data, day) = LoanPipeline::blocked_keepers();
    let (booked, _) = Outreach::third_division();
    let mut abroad = Fx::club(
        7,
        vec![Fx::team(70, 7, TeamType::Main, 4500, vec![])],
        500_000,
    );
    for id in [200, 201] {
        let p = data.club_mut(1).unwrap().teams.teams[1]
            .players
            .find_mut(id)
            .unwrap();
        p.country_id = 2;
        assert_eq!(p.statistics.total_games(), 0);
        let mut old = booked.club(2).unwrap().transfer_plan.loan_visits[0].clone();
        old.borrower = 7;
        old.player = id;
        old.invited = day - Duration::days(30);
        abroad.transfer_plan.loan_visits.push(old);
    }
    let mut home = data.continents[0].countries.remove(0);
    let mut league = home.leagues.leagues[0].clone();
    league.settings.tier = 3;
    league.id = 3;
    home.leagues.leagues.push(league);
    home.clubs[1].teams.main_mut().unwrap().league_id = Some(3);
    let overseas = TestCountry::new(2).clubs(vec![abroad]).build();
    let mut data = SimulatorData::new(
        day.and_hms_opt(12, 0, 0).unwrap(),
        vec![Continent::new(
            1,
            "Europe".into(),
            vec![home, overseas],
            vec![],
        )],
        GlobalCompetitions::new(vec![]),
    );
    Outreach::publish(&mut data, day);
    Outreach::review(&mut data, day);
    assert!(data.club(7).unwrap().transfer_plan.loan_visits.is_empty());
    let country = data.country(1).unwrap();
    let talks: Vec<_> = country
        .transfer_market
        .negotiations
        .values()
        .filter(|n| n.buying_club_id == 2)
        .collect();
    assert_eq!(talks.len(), 1);
    let n = talks[0];
    let terms = n.current_offer.personal_terms.as_ref().unwrap();
    assert!(terms.playing_time.as_ref().unwrap().share >= 0.50);
    let other = if n.player_id == 200 { 201 } else { 200 };
    let plan = &data.club(1).unwrap().transfer_plan;
    assert!(plan.placement_searches.contains_key(&other));
    assert!(
        plan.loan_out_candidates
            .iter()
            .any(|c| c.player_id == other && c.placement.is_some())
    );
}

#[test]
fn a_filled_shirt_or_withdrawal_cancels_the_trip() {
    for withdraw in [false, true] {
        let (mut data, day) = Outreach::third_division();
        if withdraw {
            data.club_mut(1).unwrap().teams.teams[1]
                .players
                .find_mut(200)
                .unwrap()
                .statuses
                .remove(PlayerStatusType::Loa);
        } else {
            data.club_mut(2)
                .unwrap()
                .teams
                .main_mut()
                .unwrap()
                .players
                .add(Fx::keeper(409, 151, 152, 25, false));
        }
        Outreach::review(&mut data, day + Duration::days(1));
        assert!(data.club(2).unwrap().transfer_plan.loan_visits.is_empty());
    }
}

#[test]
fn a_vacancy_lost_after_the_session_defers_the_offer_without_erasing_the_report() {
    let (mut data, _) = Outreach::third_division();
    let visit = data.club(2).unwrap().transfer_plan.loan_visits[0].clone();
    visit.deliver_for_test(data.player_mut(200).unwrap(), 12.0);
    data.club_mut(2)
        .unwrap()
        .teams
        .main_mut()
        .unwrap()
        .players
        .add(Fx::keeper(409, 151, 152, 25, false));
    for offset in [1, 2] {
        let day = visit.scheduled + Duration::days(offset);
        Outreach::review(&mut data, day);
        let plan = &data.club(2).unwrap().transfer_plan;
        assert_eq!(plan.loan_visits.len(), 1);
        let filed = &plan.loan_visits[0];
        assert!(filed.assessed() && filed.reviewed && !filed.answered);
        assert_eq!(filed.scheduled, visit.scheduled);
        assert!(!plan.visiting(visit.observer, day));
        assert!(
            data.country(1)
                .unwrap()
                .transfer_market
                .negotiations
                .is_empty()
        );
    }
    data.club_mut(2)
        .unwrap()
        .teams
        .main_mut()
        .unwrap()
        .players
        .take_player(&409)
        .unwrap();
    Outreach::review(&mut data, visit.scheduled + Duration::days(3));
    assert!(
        data.country(1)
            .unwrap()
            .transfer_market
            .has_active_negotiation_for(200, 2)
    );
    let filed = &data.club(2).unwrap().transfer_plan.loan_visits[0];
    assert_eq!(
        (filed.invited, filed.scheduled),
        (visit.invited, visit.scheduled)
    );
    assert!(filed.answered);
}

#[test]
fn a_direct_bid_must_meet_the_search_approved_after_it_was_opened() {
    use crate::transfers::squad::arrival::LoanPromise;
    let (data, day) = LoanPipeline::blocked_keepers();
    let country = data.country(1).unwrap();
    let end = LoanPipeline::season_end(country, 2, day);
    let mut terms = LoanPromise::domestic(country, 2, 1, 200, true, end, day).unwrap();
    // The borrower made his offer before the owner issued a request for starts.
    terms.placement_request = None;
    let parent = country.club(1).unwrap();
    assert!(LoanPromise::matches_parent(parent, 2, 200, &terms, day));
    terms.playing_time.as_mut().unwrap().share = 0.25;
    assert!(!LoanPromise::matches_parent(parent, 2, 200, &terms, day));
}

#[test]
fn a_cost_objection_can_change_one_quote_without_repricing_a_paid_listing() {
    use crate::club::player::mind::access::{Blockage, CareerAccess, LoanUse, Obstacle};
    let (mut data, day) = LoanPipeline::blocked_keepers();
    Outreach::publish(&mut data, day);
    let country = data.country_mut(1).unwrap();
    let end = LoanPipeline::season_end(country, 2, day);
    let listing = country
        .transfer_market
        .listings
        .iter_mut()
        .find(|l| l.player_id == 200)
        .unwrap();
    listing.asking_price.amount = 83_000.;
    let p = country.clubs[0].teams.teams[1]
        .players
        .find_mut(200)
        .unwrap();
    let mut s = p.mind_situation(day, 1, "");
    s.access = CareerAccess {
        club: 1,
        team: 11,
        available: true,
        settled: true,
        cause: Some(Blockage::NoProgramme),
        fixtures: Some(0),
        ..Default::default()
    };
    s.ambition = 19.;
    s.loyalty = 3.;
    s.contract_days_left = 950;
    p.mind.career.history.observe(1, day, s.access);
    p.mind
        .career
        .history
        .stalled(Obstacle::Cost, day - Duration::days(7));
    p.review_objective(&s, day, 1);
    let fee = listing.asking_price.amount;
    assert_eq!(p.loan_support(day).quote(2, fee, end), fee);
    p.plan.as_mut().unwrap().loan_subsidy = Some(1.);
    assert_eq!(p.loan_support(day).quote(2, fee, end), 0.);
    p.mind.career.history.last_loan = Some(LoanUse {
        missed_promise: false,
        club: 2,
        ended: day,
        eligible: 18,
        starts: 0,
        minutes: 0,
    });
    assert_eq!(p.loan_support(day).quote(2, fee, end), fee);
    assert_eq!(p.loan_support(day).quote(3, fee, end), 0.);
    assert_eq!(
        (listing.asking_price.amount, listing.listed_date),
        (83_000., day)
    );
}

#[test]
fn funding_requires_an_open_shirt_control_and_permission_to_keep_the_wage() {
    use crate::transfers::squad::arrival::LoanPromise;
    let (mut data, day) = LoanPipeline::blocked_keepers();
    let country = data.country_mut(1).unwrap();
    let end = LoanPipeline::season_end(country, 2, day);
    let terms = |c: &Country| LoanPromise::domestic(c, 2, 1, 200, true, end, day);
    let p = country.clubs[0].teams.teams[1]
        .players
        .find_mut(200)
        .unwrap();
    p.contract.as_mut().unwrap().salary = 100_000;
    p.plan.as_mut().unwrap().loan_subsidy = Some(0.30);
    assert_eq!(terms(country).unwrap().borrower_wage, Some(70_000));
    country.clubs[1].finance.wage_budget = Some(CurrencyValue::new(1.0, Currency::Usd));
    assert!(terms(country).is_none());
    let p = country.clubs[0].teams.teams[1]
        .players
        .find_mut(200)
        .unwrap();
    p.plan.as_mut().unwrap().loan_subsidy = Some(1.0);
    assert_eq!(terms(country).unwrap().borrower_wage, Some(0));
    let p = country.clubs[0].teams.teams[1]
        .players
        .find_mut(200)
        .unwrap();
    let support = p.loan_support(day);
    assert!(!support.available(2, 100.0, end));
    assert!(!support.regular(0.49, 0.1));
    assert!(!support.regular(0.60, 0.60));
    assert!(!support.available(2, 0.0, p.contract.as_ref().unwrap().expiration));
    p.plan.as_mut().unwrap().loan_purpose = Some(LoanOutReason::FinancialRelief);
    assert!(terms(country).is_none());
}

#[test]
fn a_borrower_can_approach_an_unlisted_senior_and_register_him_on_the_parents_payroll() {
    use crate::club::player::mind::access::{Blockage, CareerAccess};
    let _seed = RandomEngine::hold_seed_for_test(17);
    let mut arrived = false;
    for stream in [7, 17, 29, 43, 61, 89, 107, 120] {
        RandomEngine::with_country_stream(stream, || {
            let (mut country, day) = LoanPipeline::right_back_market(false);
            country.transfer_market.next_negotiation_id = stream as u32;
            country.transfer_market.listings.clear();
            let player = country.clubs[0].teams.teams[1]
                .players
                .find_mut(200)
                .unwrap();
            player.statuses.remove(PlayerStatusType::Loa);
            player.happiness.starter_ratio = 0.0;
            player.contract.as_mut().unwrap().salary = 100_000;
            player.mind.career.history.observe(
                1,
                day,
                CareerAccess {
                    club: 1,
                    team: 11,
                    available: true,
                    settled: true,
                    fixtures: Some(0),
                    cause: Some(Blockage::NoProgramme),
                    ..Default::default()
                },
            );
            country.clubs[1].finance.wage_budget = Some(CurrencyValue::new(1.0, Currency::Usd));
            LoanPipeline::scan_loan_market(&mut country, day);
            let talk = country
                .transfer_market
                .negotiations
                .values()
                .find(|n| n.player_id == 200)
                .expect("a real opening can prompt an uninvited enquiry");
            assert!(talk.is_unsolicited);
            assert_eq!(talk.current_offer.base_fee.amount, 0.0);
            let terms = talk.current_offer.personal_terms.as_ref().unwrap();
            assert_eq!(terms.borrower_wage, Some(0));
            assert_eq!(terms.loan_match_fee, Some(0));
            assert!(terms.playing_time.as_ref().unwrap().share >= 0.45);
            let mut world = SimulatorData::new(
                day.and_hms_opt(12, 0, 0).unwrap(),
                vec![Continent::new(1, "Europe".into(), vec![country], vec![])],
                GlobalCompetitions::new(vec![]),
            );
            if LoanPipeline::settle_loan(&mut world, 1, 200, day) {
                let (p, team) = world.player_with_team(200).unwrap();
                assert_eq!(team.club_id, 2);
                assert_eq!(p.contract.as_ref().unwrap().salary, 100_000);
                assert_eq!((p.owner_wage(), p.roster_wage()), (100_000, 0));
                let loan = p.contract_loan.as_ref().unwrap();
                assert_eq!((loan.salary, loan.parent_wage_share_pct()), (0, 100));
                arrived = true;
            }
        });
    }
    assert!(arrived);
}

#[test]
fn an_unbacked_badge_sale_wrong_owner_or_agreed_move_cannot_restart_a_search() {
    let day = Fx::monday();
    for case in 0..5 {
        let mut data = Outreach::world(1);
        Outreach::approve(&mut data, day);
        Outreach::publish(&mut data, day);
        let c = data.country_mut(1).unwrap();
        let row = c
            .transfer_market
            .listings
            .iter_mut()
            .find(|l| l.player_id == 200)
            .unwrap();
        match case {
            0 => row.origin = TransferListingOrigin::SyntheticUnsolicited,
            1 => row.club_id = 99,
            2 => row.listing_type = TransferListingType::Transfer,
            3 => {
                c.club_mut(1).unwrap().teams.teams[1]
                    .players
                    .find_mut(200)
                    .unwrap()
                    .statuses
                    .add(day, PlayerStatusType::Trn);
            }
            _ => c
                .club_mut(1)
                .unwrap()
                .transfer_plan
                .loan_out_candidates
                .clear(),
        }
        Outreach::review(&mut data, day);
        assert!(
            !data
                .country(1)
                .unwrap()
                .transfer_market
                .has_active_negotiation_for(200, 2)
        );
    }
}

#[test]
fn the_search_survives_reassessment_and_ends_on_withdrawal_or_departure() {
    let day = Fx::monday();
    for withdrawn in [false, true] {
        let mut data = Outreach::world(1);
        Outreach::approve(&mut data, day);
        Outreach::publish(&mut data, day);
        let c = data.country_mut(1).unwrap();
        let young = Fx::keeper(222, 115, 150, 17, true);
        c.club_mut(2).unwrap().academy.players.add(young);
        Outreach::review(&mut data, day);
        let club = data.country_mut(1).unwrap().club_mut(1).unwrap();
        assert_eq!(
            club.transfer_plan.placement_searches[&200].last_contact(2),
            Some(day)
        );
        club.on_window_closed(day + Duration::days(27));
        let next = day + Duration::days(140);
        Outreach::review(&mut data, next);
        let club = data.country_mut(1).unwrap().club_mut(1).unwrap();
        club.on_pathway_loan_staged(200, LoanOutReason::NeedsGameTime, next);
        assert_eq!(
            club.transfer_plan.placement_searches[&200].last_contact(2),
            Some(day)
        );
        if withdrawn {
            club.transfer_plan.loan_withdrawals.push(200);
        } else {
            club.teams.teams[1].players.take_player(&200);
        }
        Outreach::review(&mut data, next);
        let club = data.country(1).unwrap().club(1).unwrap();
        assert!(!club.transfer_plan.placement_searches.contains_key(&200));
    }
}

#[test]
fn borrowers_filled_since_the_morning_do_not_consume_the_six_screens() {
    let day = Fx::monday();
    let mut data = Outreach::world(7);
    Outreach::approve(&mut data, day);
    Outreach::publish(&mut data, day);
    data.club_mut(1)
        .unwrap()
        .transfer_plan
        .loan_out_candidates
        .retain(|c| c.player_id == 200);
    let market = DevelopmentMarket::world(&data);
    for id in 2..8 {
        data.club_mut(id)
            .unwrap()
            .transfer_plan
            .max_concurrent_negotiations = 0;
    }
    LoanPipeline::review_placements(&mut data, &market, day);
    let country = data.country(1).unwrap();
    assert!(country.transfer_market.has_active_negotiation_for(200, 8));
    let search = &country.club(1).unwrap().transfer_plan.placement_searches[&200];
    assert_eq!(search.last_contact(8), Some(day));
    assert!((2..8).all(|id| search.last_contact(id).is_none()));
}

#[test]
fn the_fourth_club_hears_now_after_skips_and_next_week_after_three_real_answers() {
    for skip in [true, false] {
        let day = Fx::monday();
        let mut data = Outreach::world(4);
        Outreach::approve(&mut data, day);
        Outreach::publish(&mut data, day);
        let c = data.country_mut(1).unwrap();
        c.club_mut(1)
            .unwrap()
            .transfer_plan
            .loan_out_candidates
            .retain(|c| c.player_id == 200);
        for id in 2..5 {
            let club = c.club_mut(id).unwrap();
            if skip {
                club.transfer_plan.record_loan_approach(200, day);
            } else {
                club.academy
                    .players
                    .add(Fx::keeper(400 + id, 115, 150, 17, true));
            }
        }
        let opened = |data: &SimulatorData| {
            data.country(1)
                .unwrap()
                .transfer_market
                .has_active_negotiation_for(200, 5)
        };
        Outreach::review(&mut data, day);
        assert_eq!(opened(&data), skip);
        if !skip {
            Outreach::review(&mut data, day + Duration::days(6));
            assert!(!opened(&data));
            Outreach::review(&mut data, day + Duration::days(7));
            assert!(opened(&data));
        }
    }
}

#[test]
fn a_new_opening_in_a_known_foreign_market_brings_forward_review() {
    let day = Fx::monday();
    let mut data = Outreach::world(1);
    let home = data.country_mut(1).unwrap();
    let mut other = home.clubs.pop().unwrap();
    other.teams.teams[0]
        .players
        .add(Fx::keeper(444, 132, 140, 27, false));
    home.clubs[0].loan_placements.record_placement(2, day);
    let foreign = TestCountry::new(2)
        .code("GB-SCT")
        .league_reputation(5000)
        .clubs(vec![other])
        .build();
    let home = data.continents[0].countries.pop().unwrap();
    let continent = Continent::new(1, "Europe".into(), vec![home, foreign], vec![]);
    let mut data = SimulatorData::new(data.date, vec![continent], GlobalCompetitions::new(vec![]));
    Outreach::approve(&mut data, day);
    Outreach::publish(&mut data, day);
    Outreach::review(&mut data, day);
    let request = PlacementRequest::of(data.country(1).unwrap().club(1).unwrap(), 200).unwrap();
    assert_eq!(request.review_on, day + Duration::days(7));
    assert!(
        data.country(2)
            .unwrap()
            .transfer_market
            .negotiations
            .is_empty()
    );
    data.country_mut(2).unwrap().clubs[0].teams.teams[0]
        .players
        .take_player(&444);
    Outreach::review(&mut data, day + Duration::days(1));
    let c = data.country(2).unwrap();
    assert!(c.transfer_market.has_active_negotiation_for(200, 2));
    assert_eq!(c.transfer_market.negotiations.len(), 1);
}

#[test]
fn a_return_home_precedes_the_local_league_only_when_useful() {
    use crate::context::HomeLeagueTable;
    let day = Fx::monday();
    for (wants, settled, strong, prior_placement, rejected, abroad) in [
        (true, true, true, true, false, true),
        (false, true, true, true, false, false),
        (false, false, true, true, false, true),
        (true, false, false, true, false, false),
        // A player can introduce his home market without a prior club loan.
        // A settled player still prefers the equivalent local opportunity.
        (true, false, true, false, false, true),
        (false, true, true, false, false, false),
        (true, false, true, true, true, false),
    ] {
        let mut data = Outreach::world(2);
        let c = data.country_mut(1).unwrap();
        let mut foreign = c.clubs.pop().unwrap();
        if rejected {
            foreign.transfer_plan.record_loan_approach(200, day);
        }
        c.home_leagues = HomeLeagueTable::new(
            [(2, if strong { 6500 } else { 3200 })]
                .into_iter()
                .collect(),
        );
        if prior_placement {
            c.clubs[0].loan_placements.record_placement(2, day);
        }
        let player = c.clubs[0].teams.teams[1].players.find_mut(200).unwrap();
        player.country_id = 2;
        player.home_pull.wanted = wants;
        player.contract.as_mut().unwrap().started = Some(day - Duration::days(420));
        player.happiness.starter_ratio = 0.0;
        player.languages.clear();
        player.attributes.adaptability = if settled { 20.0 } else { 1.0 };
        player.attributes.professionalism = if settled { 20.0 } else { 1.0 };
        let foreign = TestCountry::new(2)
            .code("GB-SCT")
            .league_reputation(6500)
            .clubs(vec![foreign])
            .build();
        let home = data.continents[0].countries.pop().unwrap();
        let continent = Continent::new(1, "Europe".into(), vec![home, foreign], vec![]);
        let mut data =
            SimulatorData::new(data.date, vec![continent], GlobalCompetitions::new(vec![]));
        Outreach::approve(&mut data, day);
        Outreach::publish(&mut data, day);
        Outreach::review(&mut data, day);
        assert_eq!(
            data.country(2)
                .unwrap()
                .transfer_market
                .has_active_negotiation_for(200, 3),
            abroad,
            "{wants} {settled} {strong} {prior_placement} {rejected}"
        );
        assert_eq!(
            data.country(1)
                .unwrap()
                .transfer_market
                .has_active_negotiation_for(200, 2),
            !abroad
        );
    }
}

#[test]
fn an_outfield_asset_can_seek_minutes_without_a_sale_listing() {
    let day = Fx::monday();
    let mut data = Outreach::world(1);
    let forward = |id, level| {
        TestPlayer::new(id)
            .position(PlayerPositionType::Striker)
            .position_level(18)
            .age(if id == 400 { 19 } else { 26 })
            .on(day)
            .ability(level)
            .proven()
            .fit()
            .contract_until(10_000, NaiveDate::from_ymd_opt(2030, 6, 30).unwrap())
            .build()
    };
    let c = data.country_mut(1).unwrap();
    let owner = c.club_mut(1).unwrap();
    for id in 401..405 {
        owner.teams.teams[0].players.add(forward(id, 125));
    }
    owner.teams.teams[1].players.add(forward(400, 82));
    owner.on_pathway_loan_staged(400, LoanOutReason::AssetValueProtection, day);
    c.club_mut(2).unwrap().teams.teams[0]
        .players
        .add(forward(408, 60));
    LoanPipeline::process_loan_out_listings(c, day);
    Outreach::review(&mut data, day);
    let c = data.country(1).unwrap();
    assert_eq!(
        c.transfer_market
            .get_listing_by_player(400)
            .unwrap()
            .listing_type,
        TransferListingType::Loan
    );
    assert!(c.transfer_market.has_active_negotiation_for(400, 2));
}

#[test]
fn a_newly_affordable_winger_can_use_the_buyers_existing_youth_report() {
    use crate::club::player::statistics::{
        AppearanceTotal, RecruitmentObservation, youth::tests::YouthRun,
    };
    use crate::transfers::pipeline::KnownPlayerMemory;
    use crate::transfers::scouting::judgement::ScoutView;
    use std::sync::Arc;
    let day = Fx::monday();
    let mut world = Outreach::world(2);
    let country = world.country_mut(1).unwrap();
    let shirt = PlayerPositionType::MidfielderLeft;
    let winger = |id, level| {
        TestPlayer::new(id)
            .position(shirt)
            .position_level(19)
            .age(if id == 400 { 19 } else { 26 })
            .on(day)
            .ability(level)
            .fit()
            .contract_until(10_000, day + Duration::days(900))
            .build()
    };
    let mut young = winger(400, 82);
    let mut latest = None;
    for i in 0..21 {
        let mut row = YouthRun::game(day, i);
        let c = Arc::make_mut(&mut row.context);
        c.club_id = Some(1);
        c.team_id = Some(11);
        c.team_type = Some(TeamType::U20);
        row.is_loan = false;
        row.position = Some(shirt);
        latest = Some(row.clone());
        young.friendly_statistics.add_appearance_evidence(row);
    }
    let evidence = RecruitmentObservation {
        example: latest.unwrap(),
        side_total: AppearanceTotal {
            appearances: 21,
            starts: Some(19),
            minutes: Some(1750),
        },
    };
    TestDisplay::at_level(&mut young, day - Duration::days(120), 82);
    let seen = evidence.example.context.date.unwrap();
    let owner = country.club_mut(1).unwrap();
    for id in 401..405 {
        let mut senior = winger(id, 125);
        TestDisplay::at_level(&mut senior, day, 125);
        owner.teams.teams[0].players.add(senior);
    }
    owner.teams.teams[1].players.add(young);
    owner.on_pathway_loan_staged(400, LoanOutReason::NeedsFirstTeamMinutes, day);
    let buyer = country.club_mut(2).unwrap();
    buyer
        .transfer_plan
        .remember_known_player(KnownPlayerMemory {
            player_id: 400,
            position: shirt,
            position_group: shirt.position_group(),
            age: 19,
            last_known_club_id: 1,
            last_known_country_id: 1,
            projection: None,
            evidence: Some(evidence),
            last_seen: seen,
            assessed_ability: 90,
            assessed_potential: 115,
            confidence: 0.85,
            estimated_fee: 4_000_000.,
            official_appearances_seen: 0,
            friendly_appearances_seen: 8,
        });
    assert!(
        ScoutView::for_player(&country.club(3).unwrap().transfer_plan, 400, day)
            .assessed
            .is_none()
    );
    LoanPipeline::process_loan_out_listings(country, day);
    Outreach::review(&mut world, day);
    let club = world.club(2).unwrap();
    assert_eq!(
        club.transfer_plan.known_player(400).unwrap().last_seen,
        seen
    );
    assert!(club.transfer_plan.loan_visits.is_empty());
    let market = &world.country(1).unwrap().transfer_market;
    let bid = market
        .negotiations
        .values()
        .find(|t| t.player_id == 400 && t.buying_club_id == 2)
        .unwrap_or_else(|| {
            panic!(
                "search {:?}",
                world.club(1).unwrap().transfer_plan.placement_searches
            )
        });
    let terms = bid.current_offer.personal_terms.as_ref().unwrap();
    assert_eq!(terms.arrival_assessment.unwrap().level, 90);
}

#[test]
fn training_can_prompt_a_private_question_without_granting_a_public_grade() {
    use crate::TrainingType;
    use crate::club::player::training::SessionReport;
    use crate::club::player::training::observation::TrainingPlace;
    use crate::transfers::pipeline::ScoutingAssignment;
    let day = Fx::monday();
    let mut data = Outreach::world(1);
    let country = data.country_mut(1).unwrap();
    let club = country.club_mut(1).unwrap();
    let slot = PlayerPositionType::Goalkeeper;
    let mut player = TestPlayer::new(410)
        .age(19)
        .position(slot)
        .on(day)
        .fit()
        .contract_until(10_000, NaiveDate::from_ymd_opt(2030, 6, 30).unwrap())
        .build();
    for i in 1..=15 {
        player.training_history.record_session(&SessionReport {
            drill: None,
            registration: 1,
            date: day - Duration::days(i),
            place: TrainingPlace {
                club: Some(1),
                team: Some(11),
            },
            session: TrainingType::GoalkeeperTraining,
            ordinal: 0,
            coach: 1,
            position: slot,
            grade: 7.0,
        });
    }
    club.teams.teams[1].players.add(player);
    club.on_pathway_loan_staged(410, LoanOutReason::NeedsGameTime, day);
    let request = PlacementRequest::of(club, 410).unwrap();
    assert_eq!(request.level, 0);
    let mut assignment = ScoutingAssignment::new(1, 1, Some(12), slot, 40, 16, 24, 1_000_000.0);
    assignment.duty = request.duty;
    country
        .club_mut(2)
        .unwrap()
        .transfer_plan
        .scouting_assignments
        .push(assignment);
    LoanPipeline::process_loan_out_listings(country, day);
    Outreach::review(&mut data, day);
    Outreach::review(&mut data, day + Duration::days(7));
    let c = data.country_mut(1).unwrap();
    let searches = c.club(1).unwrap().transfer_plan.placement_searches.clone();
    let plan = &mut c.club_mut(2).unwrap().transfer_plan;
    assert_eq!(plan.loan_leads.len(), 1, "{:?}", searches);
    assert!(plan.scouting_assignments[0].observations.is_empty());
    assert!(plan.known_player(410).is_none());
    plan.scouting_assignments[0].completed = true;
    Outreach::review(&mut data, day + Duration::days(8));
    assert!(
        data.country(1)
            .unwrap()
            .club(2)
            .unwrap()
            .transfer_plan
            .loan_leads
            .is_empty()
    );
}

impl Outreach {
    fn stalled() -> SimulatorData {
        let day = Fx::monday();
        let mut data = Self::world(1);
        Self::approve(&mut data, day);
        // Keep the upfront price fixed when isolating the start incentive.
        Fx::loan_list(data.country_mut(1).unwrap(), 200, 1, 11);
        Self::publish(&mut data, day);
        let c = data.country_mut(1).unwrap();
        c.club_mut(1)
            .unwrap()
            .transfer_plan
            .loan_out_candidates
            .retain(|c| c.player_id == 200);
        c.club_mut(1).unwrap().transfer_plan.total_budget = 10_000.;
        c.club_mut(2)
            .unwrap()
            .academy
            .players
            .add(Fx::keeper(401, 115, 150, 17, true));
        Self::review(&mut data, day);
        let c = data.country_mut(1).unwrap();
        assert!(c.transfer_market.negotiations.is_empty());
        c.club_mut(2).unwrap().academy.players.take_player(&401);
        data
    }

    fn alternative(data: &mut SimulatorData, fee: f64) {
        use crate::transfers::pipeline::{
            KnownPlayerMemory, ShortlistCandidate, ShortlistCandidateStatus, TransferNeedPriority,
            TransferNeedReason, TransferRequest, TransferShortlist,
        };
        let plan = &mut data
            .country_mut(1)
            .unwrap()
            .club_mut(2)
            .unwrap()
            .transfer_plan;
        let position = PlayerPositionType::Goalkeeper;
        plan.transfer_requests.push(TransferRequest::new(
            1,
            position,
            TransferNeedPriority::Important,
            TransferNeedReason::QualityUpgrade,
            60,
            90,
            100_000.0,
        ));
        plan.shortlists
            .push(
                TransferShortlist::new(1, 100_000.0).with_candidates(vec![ShortlistCandidate {
                    player_id: 501,
                    basis: None,
                    score: 1.0,
                    estimated_fee: fee,
                    status: ShortlistCandidateStatus::Available,
                }]),
            );
        plan.remember_known_player(KnownPlayerMemory {
            projection: None,
            evidence: None,
            player_id: 501,
            last_known_club_id: 5,
            last_known_country_id: 1,
            position,
            position_group: position.position_group(),
            age: 22,
            assessed_ability: 90,
            assessed_potential: 100,
            confidence: 0.9,
            estimated_fee: fee,
            last_seen: Fx::monday(),
            official_appearances_seen: 8,
            friendly_appearances_seen: 0,
        });
    }
}

#[test]
fn the_borrower_can_prefer_a_funded_offer_in_matched_close_decisions() {
    use crate::transfers::loan::incentive::Quote;
    use crate::transfers::squad::arrival::LoanPromise;
    let day = Fx::monday() + Duration::days(7);
    let sample = Outreach::stalled();
    let c = sample.country(1).unwrap();
    let terms = LoanPromise::domestic(c, 2, 1, 200, true, LoanPipeline::season_end(c, 2, day), day)
        .unwrap();
    let ordinary = Quote::read(&terms, day, 20_000, 0.0, 0);
    let improved = Quote::read(&terms, day, 20_000, 0.0, 10_000);
    assert!(improved.net < ordinary.net);
    let _seed = RandomEngine::hold_seed_for_test(1);
    let mut counts = [0, 0];
    for run in 1..=12 {
        let alternative = improved.net + (ordinary.net - improved.net) * (run as f64 - 2.) / 8.;
        for (index, wins) in counts.iter_mut().enumerate() {
            RandomEngine::with_country_stream(run, || {
                let mut data = Outreach::stalled();
                Outreach::alternative(&mut data, alternative);
                let market = DevelopmentMarket::world(&data);
                LoanPipeline::review_offers(&mut data, &market, day, index == 1);
                *wins += usize::from(
                    data.country(1)
                        .unwrap()
                        .transfer_market
                        .has_active_negotiation_for(200, 2),
                );
            });
        }
    }
    assert!(
        counts[1] > counts[0] && counts[0] > 0 && counts[1] < 12,
        "{counts:?}"
    );
    println!(
        "matched ordinary {} improved {} eligible 12",
        counts[0], counts[1]
    );
}

#[test]
fn one_commitment_survives_a_counter_and_releases_on_failure() {
    let day = Fx::monday() + Duration::days(7);
    let mut data = Outreach::stalled();
    data.country_mut(1)
        .unwrap()
        .club_mut(1)
        .unwrap()
        .transfer_plan
        .total_budget = 450.0;
    let market = DevelopmentMarket::world(&data);
    LoanPipeline::review_offers(&mut data, &market, day, true);
    let c = data.country_mut(1).unwrap();
    assert_eq!(StartBonus::funds(c.club(1).unwrap()), 0);
    let n = c.transfer_market.negotiations.values_mut().next().unwrap();
    let terms = n.current_offer.personal_terms.as_ref().unwrap();
    let bonus = terms.loan_start_bonus.unwrap();
    assert_eq!(bonus.limit, 450);
    assert_eq!(bonus.per_start, terms.loan_match_fee.unwrap() / 4);
    let mut counter = n.current_offer.clone();
    counter.personal_terms = None;
    n.counter_offer(counter);
    assert_eq!(
        n.current_offer
            .personal_terms
            .as_ref()
            .unwrap()
            .loan_start_bonus,
        Some(bonus)
    );
    let club = c.club_mut(1).unwrap();
    club.transfer_plan.reset_for_window();
    club.transfer_plan.total_budget = 450.0;
    DevelopmentMarket::world(&data).reconcile_incentives(&mut data);
    let c = data.country_mut(1).unwrap();
    assert_eq!(StartBonus::funds(c.club(1).unwrap()), 0);
    c.transfer_market
        .negotiations
        .values_mut()
        .next()
        .unwrap()
        .reject();
    for _ in 0..2 {
        DevelopmentMarket::world(&data).reconcile_incentives(&mut data);
        let c = data.country(1).unwrap();
        assert_eq!(StartBonus::funds(c.club(1).unwrap()), 450);
        assert_eq!(c.club(2).unwrap().finance.balance.income_loan_fees, 0);
    }
}

#[test]
fn the_same_funding_cannot_support_two_invitations_on_one_day() {
    let day = Fx::monday();
    let mut data = Outreach::world(2);
    Outreach::approve(&mut data, day);
    Outreach::publish(&mut data, day);
    let home = data.country_mut(1).unwrap();
    home.clubs[0].transfer_plan.total_budget = 450.0;
    for club in &mut home.clubs[1..] {
        club.academy
            .players
            .add(Fx::keeper(400 + club.id, 115, 150, 17, true));
    }
    Outreach::review(&mut data, day);
    let c = data.country_mut(1).unwrap();
    assert!(c.transfer_market.negotiations.is_empty());
    for club in &mut c.clubs[1..] {
        club.academy.players.take_player(&(400 + club.id));
    }
    let market = DevelopmentMarket::world(&data);
    LoanPipeline::review_offers(&mut data, &market, day + Duration::days(7), true);
    let c = data.country(1).unwrap();
    let deals = &c.transfer_market.negotiations;
    assert_eq!(deals.len(), 2);
    let mut caps: Vec<_> = deals
        .values()
        .filter_map(|n| {
            n.current_offer
                .personal_terms
                .as_ref()?
                .loan_start_bonus
                .map(|b| (n.player_id, b.limit))
        })
        .collect();
    caps.sort_unstable();
    assert_eq!(caps, vec![(200, 450)]);
    assert_eq!(c.clubs[0].transfer_plan.loan_commitments, 450);
}

#[test]
fn a_new_domestic_vacancy_does_not_repeat_the_whole_search() {
    let day = Fx::monday();
    let mut data = Outreach::world(2);
    Outreach::approve(&mut data, day);
    Outreach::publish(&mut data, day);
    let home = data.country_mut(1).unwrap();
    home.clubs[0]
        .transfer_plan
        .loan_out_candidates
        .retain(|c| c.player_id == 200);
    home.clubs[1]
        .academy
        .players
        .add(Fx::keeper(444, 115, 150, 17, true));
    home.clubs[2].teams.teams[0]
        .players
        .add(Fx::keeper(445, 132, 140, 27, false));
    Outreach::review(&mut data, day);
    let c = data.country_mut(1).unwrap();
    assert!(c.transfer_market.negotiations.is_empty());
    c.clubs[2].teams.teams[0].players.take_player(&445);
    let next = day + Duration::days(1);
    Outreach::review(&mut data, next);
    let c = data.country(1).unwrap();
    let search = &c.clubs[0].transfer_plan.placement_searches[&200];
    assert_eq!(search.last_contact(2), Some(day));
    assert_eq!(search.last_contact(3), Some(next));
    assert!(c.transfer_market.has_active_negotiation_for(200, 3));
}

#[test]
fn observing_a_renewed_search_preserves_the_offer_and_random_stream() {
    use crate::transfers::loan::observation::{LoanLook, Outreach as Event};
    use std::cell::RefCell;

    thread_local! {
        static TRACE: RefCell<Vec<(LoanLook,Event)>> = const { RefCell::new(Vec::new()) };
    }
    let _seed = RandomEngine::hold_seed_for_test(29);
    let first = Fx::monday();
    let next = NaiveDate::from_ymd_opt(2026, 7, 6).unwrap();
    let run = || {
        RandomEngine::with_country_stream(42, || {
            let mut data = Outreach::world(2);
            Outreach::approve(&mut data, first);
            Outreach::publish(&mut data, first);
            let country = data.country_mut(1).unwrap();
            for club in &mut country.clubs[1..] {
                club.teams.teams[0]
                    .players
                    .add(Fx::keeper(400 + club.id, 132, 140, 27, false));
            }
            Outreach::review(&mut data, first);
            let country = data.country_mut(1).unwrap();
            country.transfer_market.check_transfer_window(false);
            country.clubs[0].on_window_closed(first + Duration::days(27));
            country.transfer_market.check_transfer_window(true);
            for club in &mut country.clubs[1..] {
                club.teams.teams[0].players.take_player(&(400 + club.id));
            }
            country.clubs[1]
                .academy
                .players
                .add(Fx::keeper(445, 135, 150, 17, true));
            let club = &mut country.clubs[0];
            TestDisplay::at_level(club.teams.teams[1].players.find_mut(200).unwrap(), next, 80);
            club.on_pathway_loan_staged(200, LoanOutReason::NeedsGameTime, next);
            LoanPipeline::process_loan_out_listings(country, next);
            data.date = next.and_hms_opt(12, 0, 0).unwrap();
            Outreach::review(&mut data, next);
            Outreach::review(&mut data, next);
            let talks = &data.country(1).unwrap().transfer_market.negotiations;
            assert_eq!(talks.len(), 1);
            let talk = talks.values().next().unwrap();
            let terms = talk.current_offer.personal_terms.as_ref().unwrap();
            assert_eq!(
                terms.placement_request.unwrap().review_on,
                next + Duration::days(7)
            );
            (
                talk.buying_club_id,
                format!("{:?}", talk.current_offer),
                RandomEngine::gen_f64(),
            )
        })
    };
    let off = run();
    let paused = Outreach::replay_held_visits(1);
    assert!(paused.iter().any(|r| r.1));
    assert_eq!(paused, Outreach::replay_held_visits(8));
    assert!(LoanLook::install_outreach(|look, event| {
        if look.player == 200 && look.parent == 1 {
            TRACE.with(|trace| trace.borrow_mut().push((look, event)));
        }
    }));
    assert_eq!(off, run());
    let events = TRACE.take();
    for workers in [1, 8] {
        assert_eq!(paused, Outreach::replay_held_visits(workers));
    }
    let replies: Vec<_> = events
        .iter()
        .filter_map(|(look, event)| match event {
            Event::Reply(reason) => Some((look.date, look.borrower, *reason)),
            _ => None,
        })
        .collect();
    assert!(
        events
            .iter()
            .any(|(look, event)| look.date == first
                && matches!(event, Event::Review { jobs: 0, .. }))
    );
    assert_eq!(replies, vec![(next, 2, "alternative"), (next, 3, "opened")]);
    assert_eq!(
        events
            .iter()
            .filter(|(_, e)| matches!(e, Event::Quote { .. }))
            .count(),
        2
    );

    // A previous listing can outlive an acquisition commitment. The owner
    // still reviews the case but should not call clubs it cannot deal with.
    let mut held = Outreach::world(2);
    Outreach::approve(&mut held, first);
    Outreach::publish(&mut held, first);
    let parent = held.country_mut(1).unwrap().club_mut(1).unwrap();
    let row = parent
        .transfer_plan
        .loan_out_candidates
        .iter_mut()
        .find(|c| c.player_id == 200)
        .unwrap();
    row.reason = LoanOutReason::NeedsGameTime;
    row.placement = None;
    parent.teams.teams[1]
        .players
        .find_mut(200)
        .unwrap()
        .last_transfer_date = Some(first);
    Outreach::review(&mut held, first);
    assert!(matches!(
        TRACE
            .take()
            .into_iter()
            .filter(|(_, e)| matches!(e, Event::Review { .. }))
            .collect::<Vec<_>>()
            .as_slice(),
        [(
            _,
            Event::Review {
                jobs: 0,
                reason: "parent_hold",
                ..
            }
        )]
    ));
}

#[test]
fn the_senior_pyramid_sets_the_order_even_for_a_keeper_in_an_unregistered_u20() {
    let day = Fx::monday();
    for available in (2..=5).rev() {
        let mut data = Outreach::world(4);
        let c = data.country_mut(1).unwrap();
        // Reverse club ID order. A tie between equally suitable jobs must
        // favour the current division, its peers, then the best lower rung.
        for (club, id, tier) in [(2, 4, 3), (3, 3, 2), (4, 2, 1), (5, 1, 1)] {
            if id != 1 {
                let mut league = c.leagues.leagues[0].clone();
                league.id = id;
                league.settings.tier = tier;
                c.leagues.leagues.push(league);
            }
            let borrower = c.club_mut(club).unwrap();
            borrower.teams.teams[0].league_id = Some(id);
            if club > available {
                borrower.transfer_plan.record_loan_approach(200, day);
            }
        }
        assert_eq!(c.clubs[0].league_id(), Some(1));
        assert_eq!(c.clubs[0].teams.teams[1].league_id, None);
        Outreach::approve(&mut data, day);
        Outreach::publish(&mut data, day);
        Outreach::review(&mut data, day);
        let market = &data.country(1).unwrap().transfer_market;
        assert!(
            market.has_active_negotiation_for(200, available),
            "{available}"
        );
        assert_eq!(
            market
                .negotiations
                .values()
                .filter(|n| n.player_id == 200)
                .count(),
            1
        );
    }
}

impl Outreach {
    fn replay_held_visits(workers: usize) -> Vec<(String, bool, f64)> {
        use rayon::ThreadPoolBuilder;
        use rayon::prelude::*;
        ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                [7u64, 17, 29, 43, 61, 89, 107, 120]
                    .into_par_iter()
                    .map(|stream| {
                        RandomEngine::with_country_stream(stream, || {
                            let (mut data, day) = Self::third_division();
                            let next = Self::pause_assessed_visit(
                                &mut data,
                                day,
                                stream.is_multiple_of(2),
                            );
                            let country = data.country_mut(1).unwrap();
                            country.transfer_market.next_negotiation_id = stream as u32;
                            let owner = country.club_mut(1).unwrap();
                            let p = owner.teams.teams[1].players.find_mut(200).unwrap();
                            p.mind.career.history.home.cover = false;
                            p.mind.career.history.home.trial = None;
                            owner.on_pathway_loan_staged(
                                200,
                                LoanOutReason::NeedsFirstTeamMinutes,
                                next,
                            );
                            Self::publish(&mut data, next);
                            Self::review(&mut data, next);
                            let talk = data
                                .country(1)
                                .unwrap()
                                .transfer_market
                                .negotiations
                                .values()
                                .find(|t| t.player_id == 200)
                                .unwrap();
                            let offer = format!("{} {:?}", talk.buying_club_id, talk.current_offer);
                            let signed = LoanPipeline::settle_loan(&mut data, 1, 200, next);
                            (offer, signed, RandomEngine::gen_f64())
                        })
                    })
                    .collect()
            })
    }

    fn pause_assessed_visit(data: &mut SimulatorData, day: NaiveDate, cover: bool) -> NaiveDate {
        use crate::club::player::mind::access::RoleTrial;
        let mut visit = data.club(2).unwrap().transfer_plan.loan_visits[0].clone();
        let assessed = visit.scheduled + Duration::days(1);
        let p = data.club_mut(1).unwrap().teams.teams[1]
            .players
            .find_mut(200)
            .unwrap();
        visit.deliver_for_test(p, 12.0);
        let team = &data.club(1).unwrap().teams.teams[1];
        assert!(visit.attend(
            data.club(2).unwrap(),
            team.players.find(200).unwrap(),
            team,
            assessed
        ));
        assert!(visit.assessed());
        data.club_mut(2).unwrap().transfer_plan.loan_visits[0] = visit;
        let owner = data.club_mut(1).unwrap();
        let p = owner.teams.teams[1].players.find_mut(200).unwrap();
        p.mind.career.history.owner = 1;
        p.mind.career.history.unresolved = Some(day);
        p.mind.career.history.waiting_days = 94;
        if cover {
            p.mind.career.history.home.cover = true;
        } else {
            let last = assessed + Duration::days(4);
            p.mind.career.history.home.trial = Some(RoleTrial {
                started: Some(assessed),
                fixture: Some(last),
                last_fixture: Some(last),
                ..RoleTrial::new(p.position(), last, 0)
            });
        }
        owner.transfer_plan.hold_placement(200);
        assert!(!p.open_to_placement(assessed));
        assert!(
            owner
                .transfer_plan
                .loan_out_candidates
                .iter()
                .all(|c| c.player_id != 200)
        );
        Self::review(data, assessed);
        assert!(
            data.country(1)
                .unwrap()
                .transfer_market
                .negotiations
                .is_empty()
        );
        assert_eq!(
            data.club(1).unwrap().transfer_plan.placement_searches[&200].last_contact(2),
            Some(day)
        );
        assert!(data.club(2).unwrap().transfer_plan.loan_visits[0].assessed());
        assessed + Duration::days(5)
    }
}

#[test]
fn an_assessment_survives_a_trial_or_cover_until_a_newly_authorised_review() {
    for cover in [false, true] {
        let (mut data, day) = Outreach::third_division();
        let next = Outreach::pause_assessed_visit(&mut data, day, cover);
        let owner = data.club_mut(1).unwrap();
        let p = owner.teams.teams[1].players.find_mut(200).unwrap();
        p.mind.career.history.home.cover = false;
        p.mind.career.history.home.trial = None;
        assert_eq!(p.mind.career.history.waiting_days, 94);
        owner.on_pathway_loan_staged(200, LoanOutReason::NeedsFirstTeamMinutes, next);
        Outreach::publish(&mut data, next);
        Outreach::review(&mut data, next);
        assert!(
            data.country(1)
                .unwrap()
                .transfer_market
                .has_active_negotiation_for(200, 2)
        );
        let visits = &data.club(2).unwrap().transfer_plan.loan_visits;
        assert_eq!(visits.len(), 1);
        assert_eq!(visits[0].invited, day);
        assert!(visits[0].assessed());
    }
}

#[test]
fn paused_work_cannot_follow_a_move_outlive_its_evidence_or_override_control() {
    for case in ["sold", "agreed", "contract", "expired", "registration"] {
        let (mut data, day) = Outreach::third_division();
        let mut next = Outreach::pause_assessed_visit(&mut data, day, true);
        let owner = data.club_mut(1).unwrap();
        let team = &mut owner.teams.teams[1];
        let p = team.players.find_mut(200).unwrap();
        match case {
            "sold" => {
                team.players.take_player(&200);
            }
            "agreed" => p.statuses.add(next, PlayerStatusType::Trn),
            "contract" => p.contract.as_mut().unwrap().expiration = next + Duration::days(89),
            "registration" => p.registration += 1,
            _ => next = day + Duration::days(29),
        }
        Outreach::review(&mut data, next);
        assert!(
            data.country(1)
                .unwrap()
                .transfer_market
                .negotiations
                .is_empty(),
            "{case}"
        );
        assert!(
            data.club(2).unwrap().transfer_plan.loan_visits.is_empty(),
            "{case}"
        );
        if matches!(case, "sold" | "agreed" | "contract") {
            assert!(
                !data
                    .club(1)
                    .unwrap()
                    .transfer_plan
                    .placement_searches
                    .contains_key(&200),
                "{case}"
            );
        }
    }
}

#[test]
fn an_untried_player_reaches_the_only_borrower_before_an_unchanged_repeat() {
    let day = Fx::monday();
    let mut data = Outreach::world(1);
    Outreach::approve(&mut data, day);
    Outreach::publish(&mut data, day);
    let list = &mut data.club_mut(1).unwrap().transfer_plan.loan_out_candidates;
    let second = list.remove(list.iter().position(|c| c.player_id == 201).unwrap());
    data.club_mut(2)
        .unwrap()
        .transfer_plan
        .record_loan_approach(200, day);
    Outreach::review(&mut data, day);
    let plan = &mut data.club_mut(1).unwrap().transfer_plan;
    assert_eq!(plan.placement_searches[&200].last_contact(2), None);
    plan.loan_out_candidates.push(second);
    let next = day + Duration::days(7);
    Outreach::review(&mut data, next);
    let market = &data.country(1).unwrap().transfer_market;
    assert!(market.has_active_negotiation_for(201, 2));
    assert!(!market.has_active_negotiation_for(200, 2));
    let parent = data.club(1).unwrap();
    assert!(PlacementRequest::of(parent, 200).unwrap().review_on > next);
    assert_eq!(
        parent.transfer_plan.placement_searches[&200].last_contact(2),
        None
    );
}

#[test]
fn an_empty_market_has_a_dated_review_without_a_conversation() {
    use crate::club::player::mind::access::Obstacle;
    let day = Fx::monday();
    let mut data = Outreach::world(0);
    Outreach::approve(&mut data, day);
    Outreach::publish(&mut data, day);
    let p = data.club_mut(1).unwrap().teams.teams[1]
        .players
        .find_mut(200)
        .unwrap();
    p.mind.career.history.unresolved = Some(day);
    for week in 0..=2 {
        let next = day + Duration::weeks(week);
        Outreach::review(&mut data, next);
        let club = data.club(1).unwrap();
        let p = club.teams.teams[1].players.find(200).unwrap();
        let review = p.mind.career.history.outreach.unwrap();
        assert_eq!(review.obstacle, Obstacle::Vacancy);
        assert_eq!(review.last, next);
        assert_eq!(
            PlacementRequest::of(club, 200).unwrap().review_on,
            next + Duration::days(7)
        );
        assert!(
            data.country(1)
                .unwrap()
                .transfer_market
                .negotiations
                .is_empty()
        );
    }
}

#[test]
fn a_missing_loan_badge_needs_owner_approval_before_republication() {
    let day = Fx::monday();
    let (mut data, _) = LoanPipeline::blocked_keepers();
    Outreach::publish(&mut data, day);
    let owner = data.club_mut(1).unwrap();
    let p = owner.teams.teams[1].players.find_mut(200).unwrap();
    p.statuses.remove(PlayerStatusType::Loa);
    let purpose = p.loan_purpose().unwrap();
    p.mind.career.history.home.cover = true;
    owner.on_pathway_loan_staged(200, purpose, day);
    Outreach::publish(&mut data, day);
    let owner = data.club_mut(1).unwrap();
    let p = owner.teams.teams[1].players.find_mut(200).unwrap();
    assert!(!p.statuses.has(PlayerStatusType::Loa));
    p.mind.career.history.home.cover = false;
    owner.on_pathway_loan_staged(200, purpose, day);
    Outreach::publish(&mut data, day);
    let owner = data.club(1).unwrap();
    assert!(
        owner.teams.teams[1]
            .players
            .find(200)
            .unwrap()
            .statuses
            .has(PlayerStatusType::Loa)
    );
    assert_eq!(
        data.country(1)
            .unwrap()
            .transfer_market
            .listings
            .iter()
            .filter(|l| l.player_id == 200)
            .count(),
        1
    );
}
