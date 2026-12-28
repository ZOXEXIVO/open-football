//! A crowded parent, two wide players with one old cameo each and three
//! goalkeepers. The calendar is local and the players have no senior row.
use crate::PlayerPositionType as Shirt;
use crate::club::player::mind::access::campaign::{CampaignDates, NextAction};
use crate::club::player::statistics::TestDisplay;
use crate::club::player::statistics::{AppearanceCompetition, youth::tests::YouthRun};
use crate::club::team::fitness::fixture_window::FixtureRun;
use crate::competitions::global::GlobalCompetitions;
use crate::continent::Continent;
use crate::country::result::CountryResult;
use crate::country::result::transfers::{DeferredTransfer, TransferExecutor};
use crate::league::{DomesticCup, ScheduleItem, ScheduleTour};
use crate::r#match::{SelectionCompetition, SelectionContext};
use crate::transfers::loan::{LoanPipeline, PlacementRequest};
use crate::transfers::pipeline::LoanOutReason;
use crate::transfers::squad::development::DevelopmentMarket;
use crate::transfers::tests::kit::{TestClub, TestCountry, TestPlayer, TestTeam};
use crate::utils::random::engine::RandomEngine;
use crate::{Club, Player, SimulatorData, TeamType};
use chrono::{Duration, NaiveDate};
use std::sync::Arc;

struct Careers;
impl Careers {
    fn monday() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 1, 5).unwrap()
    }

    fn player(id: u32, shirt: Shirt, level: u8, age: u8) -> Player {
        TestPlayer::new(id)
            .on(Careers::monday())
            .age(age)
            .position(shirt)
            .position_level(19)
            .ability(level)
            .skills_match_ability()
            .fit()
            .contract_until(20_000, Careers::monday() + Duration::days(1200))
            .build()
    }

    fn outfield(first: u32, level: u8) -> Vec<Player> {
        use Shirt::*;
        [
            DefenderLeft,
            DefenderCenterLeft,
            DefenderCenterRight,
            DefenderRight,
            MidfielderLeft,
            MidfielderCenterLeft,
            MidfielderCenterRight,
            MidfielderRight,
            Striker,
            Striker,
        ]
        .into_iter()
        .enumerate()
        .map(|(i, shirt)| {
            let mut p = Self::player(first + i as u32, shirt, level, 26);
            TestDisplay::at_level(&mut p, Careers::monday(), level);
            p
        })
        .collect()
    }

    fn world() -> SimulatorData {
        let day = Self::monday();
        let team = |id, owner, kind, score, players| {
            TestTeam::new(id)
                .club_id(owner)
                .name(&format!("t{id}"))
                .team_type(kind)
                .reputation(score)
                .players(players)
                .build()
        };
        let club = |id, teams, balance| {
            TestClub::new(id)
                .name(&format!("Club{id}"))
                .balance(balance)
                .teams(teams)
                .build()
        };
        let mut senior = Self::outfield(100, 135);
        senior.extend((111..114).map(|id| {
            let mut keeper = Self::player(id, Shirt::Goalkeeper, 139, 27);
            TestDisplay::at_level(&mut keeper, day, 139);
            keeper
        }));
        let main = team(10, 1, TeamType::Main, 6800, senior);
        let mut youth = team(11, 1, TeamType::U20, 4000, vec![]);
        youth.league_id = None;
        let owner = club(1, vec![main, youth], 80_000_000);
        let mut small = team(20, 2, TeamType::Main, 4800, Self::outfield(300, 78));
        let dates: Vec<_> = (1..=20).map(|w| day + Duration::weeks(w)).collect();
        small.fixture_window.domestic = FixtureRun::dated(&dates, &[], 0.1);
        let mut buyer = club(2, vec![small], 2_500_000);
        buyer.transfer_plan.initialized = true;
        let incoming = vec![
            Self::player(501, Shirt::Goalkeeper, 94, 20),
            Self::player(502, Shirt::Goalkeeper, 86, 19),
            Self::player(503, Shirt::Goalkeeper, 42, 18),
            Self::player(504, Shirt::MidfielderLeft, 87, 19),
            Self::player(505, Shirt::MidfielderRight, 77, 18),
        ];
        let seller = club(
            3,
            vec![team(30, 3, TeamType::Main, 5100, incoming)],
            3_000_000,
        );
        let extra = club(
            4,
            vec![team(40, 4, TeamType::Main, 5200, vec![])],
            1_000_000,
        );
        let mut c = TestCountry::new(1)
            .code("GB-ENG")
            .league_reputation(5000)
            .clubs(vec![owner, buyer, seller, extra])
            .build();
        let mut cup = DomesticCup::new(TestCountry::new(3).build().leagues.leagues.remove(0));
        let mut round = ScheduleTour::new(1, 1);
        for (i, d) in [46, 67].into_iter().enumerate() {
            round.items.push(ScheduleItem::new(
                3,
                format!("tie-{i}"),
                20,
                40,
                (day + Duration::days(d)).and_hms_opt(15, 0, 0).unwrap(),
                None,
            ));
        }
        cup.league.schedule.tours.push(round);
        c.domestic_cup = Some(cup);
        SimulatorData::new(
            day.and_hms_opt(12, 0, 0).unwrap(),
            vec![Continent::new(1, "Europe".into(), vec![c], vec![])],
            GlobalCompetitions::new(vec![]),
        )
    }

    fn season(p: &mut Player, day: NaiveDate) {
        let last = day - Duration::days(7);
        let first = last - Duration::days(280);
        let mut season = CampaignDates::first(2025, first);
        if p.id >= 504 {
            let mut cameo = YouthRun::game(first, 20);
            let ctx = Arc::make_mut(&mut cameo.context);
            ctx.club_id = Some(1);
            ctx.team_id = Some(10);
            ctx.team_type = Some(TeamType::Main);
            ctx.competition = Some(AppearanceCompetition::League);
            cameo.position = Some(p.position());
            cameo.is_loan = false;
            p.statistics.add_appearance_evidence(cameo);
        }
        let games = if p.id == 504 { 21 } else { 1 };
        for n in 0..games {
            let mut row = YouthRun::game(last, n);
            let c = Arc::make_mut(&mut row.context);
            c.club_id = Some(1);
            c.team_id = Some(11);
            c.team_type = Some(TeamType::U20);
            row.is_loan = false;
            row.position = Some(p.position());
            p.friendly_statistics.add_appearance_evidence(row);
        }
        p.account_for_season(1, first, season, true, false);
        for week in 1..=40 {
            let date = first + Duration::weeks(week);
            season.played(date, true);
            season.closed = date == last;
            p.account_for_season(1, date, season, true, false);
        }
        let record = p.mind.career.history.campaign.unwrap();
        assert!(record.needs_games(), "{record:?}");
        assert_eq!(record.usage.youth, games as u16);
    }
}

impl Careers {
    fn register_keeper(world: &mut SimulatorData, id: u32, day: NaiveDate, level: u8) {
        use crate::club::player::mind::access::{Blockage, CareerAccess};
        use crate::club::player::mind::objective::loans::{LoanDuty, LoanPreference};
        use crate::transfers::squad::arrival::LoanPromise;
        let day_in = day - Duration::days(395);
        let transfer = DeferredTransfer::unnegotiated(id, 1, 3, 1, 1, 100_000., 5000, None);
        assert!(TransferExecutor::editor_transfer(world, &transfer, day_in));
        let p = world.player_mut(id).unwrap();
        TestDisplay::at_level(p, day, level);
        let mut s = p.mind_situation(day, 1, "");
        s.access = CareerAccess {
            club: 1,
            team: 10,
            available: true,
            settled: true,
            fixtures: Some(0),
            cause: Some(Blockage::NoProgramme),
            ..Default::default()
        };
        s.ambition = 19.;
        s.loyalty = 3.;
        s.contract_days_left = 950;
        p.mind.career.history.observe(1, day, s.access);
        p.review_objective(&s, day, 1);
        let end = day + Duration::days(150);
        p.mind.career.history.preference = Some(LoanPreference {
            preferred: LoanDuty::Starter,
            alternative: Some(LoanDuty::Deputy),
            short_cover: false,
            lower_division: Some(2000),
            offered: day,
            expires: day + Duration::days(28),
            through: end,
        });
        world.club_mut(1).unwrap().on_pathway_loan_staged(
            id,
            LoanOutReason::NeedsFirstTeamMinutes,
            day,
        );
        let c = world.country(1).unwrap();
        let req = PlacementRequest::of(&c.clubs[0], id).unwrap();
        let terms = LoanPromise::domestic(c, 2, 1, id, true, end, day)
            .unwrap_or_else(|| panic!("{id}: {req:?} room {:?}", c.clubs[1].keeper_room(day)));
        let duty = terms.loan_job.unwrap().duty;
        assert_eq!(
            duty,
            if id == 501 {
                LoanDuty::Starter
            } else {
                LoanDuty::Deputy
            }
        );
        let mut offer = DeferredTransfer::unnegotiated(id, 1, 1, 1, 2, 0., 5000, None);
        offer.is_loan = true;
        offer.personal_terms = Some(terms);
        assert!(TransferExecutor::one(world, &offer, day));
    }

    fn starter(club: &Club, date: NaiveDate, cup: bool) -> u32 {
        let team = club.teams.main().unwrap();
        let mut context = SelectionContext {
            date,
            keeper_brief: club.keeper_selection_brief(date),
            ..Default::default()
        };
        if cup {
            context.competition = SelectionCompetition::DomesticCup {
                round: 1,
                total_rounds: 4,
                own_reputation: 4800,
                opponent_reputation: 2500,
            };
            context.match_importance = 0.25;
        }
        let squad = team.get_enhanced_match_squad(&[], &context);
        assert_eq!(squad.main_squad.len(), 11);
        squad
            .main_squad
            .iter()
            .find(|p| p.id == 501 || p.id == 502)
            .unwrap()
            .id
    }

    fn fixture(world: &mut SimulatorData, date: NaiveDate, cup: bool) -> u32 {
        use crate::r#match::PlayerMatchEndStats;
        let selected = Self::starter(world.club(2).unwrap(), date, cup);
        let mut sheet = Self::player(selected, Shirt::Goalkeeper, 90, 20);
        let stats = PlayerMatchEndStats::neutral(Shirt::Goalkeeper.position_group(), 90, 6.8);
        TestDisplay::record_for_team(&mut sheet, date, Shirt::Goalkeeper, &stats, TeamType::Main);
        let mut ctx = (*sheet
            .statistics
            .appearance_evidence()
            .last()
            .unwrap()
            .context)
            .clone();
        ctx.club_id = Some(2);
        ctx.team_id = Some(20);
        ctx.competition = Some(if cup {
            AppearanceCompetition::DomesticCup
        } else {
            AppearanceCompetition::League
        });
        for id in [501, 502] {
            world.player_mut(id).unwrap().observe_loan_role_fixture(
                &ctx,
                true,
                (selected == id).then_some((true, 90)),
            );
        }
        selected
    }
}

#[test]
fn two_keepers_at_one_small_club_are_chosen_by_the_coach_and_return_to_their_owner() {
    use crate::{StaffClubContract, StaffPosition, StaffStatus, StaffStub};
    let _seed = RandomEngine::hold_seed_for_test(17);
    let mut world = Careers::world();
    let day = Careers::monday();
    let mut coach = StaffStub::build();
    coach.id = 78;
    coach.contract = Some(StaffClubContract::new(
        25_000,
        day + Duration::days(500),
        StaffPosition::GoalkeeperCoach,
        StaffStatus::Active,
    ));
    coach.staff_attributes.goalkeeping.shot_stopping = 18;
    coach.staff_attributes.goalkeeping.handling = 18;
    coach.staff_attributes.knowledge.judging_player_ability = 18;
    world
        .club_mut(2)
        .unwrap()
        .teams
        .main_mut()
        .unwrap()
        .staffs
        .staffs
        .push(coach);
    Careers::register_keeper(&mut world, 501, day, 105);
    Careers::register_keeper(&mut world, 502, day, 97);
    let borrower = world.club_mut(2).unwrap();
    borrower.review_goalkeeping_department(day + Duration::days(30));
    let plan = borrower.keeper_plan().unwrap();
    assert!(plan.deputy_competition().is_some(), "{plan:?}");
    assert_eq!(
        Careers::fixture(&mut world, day + Duration::days(42), false),
        501
    );
    assert_eq!(
        Careers::fixture(&mut world, day + Duration::days(46), true),
        502
    );
    for id in [501, 502] {
        let usage = world.player(id).unwrap().loan_usage();
        assert_eq!((usage.eligible, usage.starts, usage.minutes), (2, 1, 90));
    }
    let end = day + Duration::days(150);
    CountryResult::process_loan_returns(&mut world, 1, end);
    for id in [501, 502] {
        let (p, team) = world.player_with_team(id).unwrap();
        assert_eq!(team.club_id, 1);
        assert!(p.contract_loan.is_none());
        assert_eq!(p.statistics_history.completed_loans.len(), 1);
    }
}

#[test]
fn a_new_keepers_dated_assessment_stays_local_and_lapses_without_a_fresh_reading() {
    use crate::club::staff::goalkeeping::RoomKeeper;
    let _seed = RandomEngine::hold_seed_for_test(17);
    let mut world = Careers::world();
    let day = Careers::monday();
    Careers::register_keeper(&mut world, 501, day, 105);
    let p = world.player(501).unwrap();
    let (_, grade) = p
        .contract_loan
        .as_ref()
        .unwrap()
        .loan_arrival_assessment
        .unwrap();
    let public = RoomKeeper::read(p, 20, TeamType::Main, day).level;
    let mut copy = p.clone();
    copy.contract_loan.as_mut().unwrap().loan_arrival_assessment = None;
    assert_eq!(
        RoomKeeper::read(&copy, 20, TeamType::Main, day).level,
        public
    );
    let club = world.club(2).unwrap();
    assert_eq!(club.keeper_room(day).get(501).unwrap().level, grade);
    let later = day + Duration::days(43);
    let after = club.keeper_room(later).get(501).unwrap().level;
    world
        .player_mut(501)
        .unwrap()
        .contract_loan
        .as_mut()
        .unwrap()
        .loan_arrival_assessment = None;
    let club = world.club(2).unwrap();
    assert_eq!(club.keeper_room(later).get(501).unwrap().level, after);
}

#[test]
fn the_same_five_careers_get_an_owner_review_after_manual_and_market_arrivals() {
    let _seed = RandomEngine::hold_seed_for_test(17);
    for manual in [true, false] {
        let day = Careers::monday();
        let mut data = Careers::world();
        for id in 501..=505 {
            let deal = DeferredTransfer::unnegotiated(id, 1, 3, 1, 1, 100_000., 5000, None);
            // The youngest professional has reached his seventeenth birthday.
            let joined = day - Duration::days(365);
            assert!(if manual {
                TransferExecutor::editor_transfer(&mut data, &deal, joined)
            } else {
                TransferExecutor::one(&mut data, &deal, joined)
            });
            Careers::season(data.player_mut(id).unwrap(), day);
        }
        let parent = data.club_mut(1).unwrap();
        parent.rebalance_squads(day);
        parent.review_pathways(day);
        LoanPipeline::process_loan_out_listings(data.country_mut(1).unwrap(), day);
        let jobs = DevelopmentMarket::world(&data);
        LoanPipeline::review_placements(&mut data, &jobs, day);
        for id in 501..=505 {
            let p = data.player(id).unwrap();
            let record = p.mind.career.history.campaign.unwrap();
            let decision = record
                .decision
                .unwrap_or_else(|| panic!("{id}: {record:?}"));
            assert!(decision.due > day);
            assert!(matches!(
                decision.action,
                NextAction::SeekLoan | NextAction::Cover(..) | NextAction::ReviewChoice
            ));
        }
        let market = &data.country(1).unwrap().transfer_market;
        assert!(!market.negotiations.values().any(|n| n.player_id == 503));
        assert!(data.player(503).unwrap().contract_loan.is_none());
    }
}
