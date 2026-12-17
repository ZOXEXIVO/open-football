use super::*;
use crate::club::player::mind::objective::loans::LoanPreference;
use crate::club::team::fitness::fixture_window::FixtureRun;
use crate::league::{ScheduleItem, ScheduleTour};
use crate::transfers::deal::{TransferNegotiation, TransferOffer};
use crate::transfers::pipeline::LoanOutReason;
use crate::transfers::tests::kit::{TestClub, TestCountry, TestDate, TestPlayer};
use crate::{Player, PlayerPositionType as Shirt, Team};
use chrono::Duration;

struct Board;
impl Board {
    fn player(id: u32, shirt: Shirt, level: u8) -> Player {
        TestPlayer::new(id)
            .age(24)
            .position(shirt)
            .position_level(20)
            .ability(level)
            .skills_match_ability()
            .fit()
            .proven()
            .contract_until(12000, TestDate::today() + Duration::days(800))
            .build()
    }
    fn request(team: &Team, p: &Player) -> PlacementRequest {
        let start = TestDate::today();
        let mut r =
            PlacementRequest::recommend(team, p, LoanOutReason::NeedsFirstTeamMinutes, start)
                .unwrap();
        r.preference = Some(LoanPreference {
            preferred: LoanDuty::Starter,
            alternative: Some(if p.position().is_goalkeeper() {
                LoanDuty::Deputy
            } else {
                LoanDuty::Rotation
            }),
            short_cover: true,
            lower_division: Some(1500),
            offered: start,
            expires: start + Duration::days(42),
            through: start + Duration::days(365),
        });
        r.owner_allows_alternatives = true;
        r
    }
    fn world() -> Country {
        let day = TestDate::today();
        let mut club = TestClub::new(2).build();
        let dates: Vec<_> = (1..=30).map(|d| day + Duration::weeks(d)).collect();
        club.teams.main_mut().unwrap().fixture_window.domestic =
            FixtureRun::dated(&dates, &[], 0.5);
        TestCountry::new(1)
            .clubs(vec![TestClub::new(1).build(), club])
            .build()
    }
}

#[test]
fn an_undrawn_league_supports_a_full_season_only_until_actual_dates_are_known() {
    let mut country = TestCountry::new(1)
        .clubs((1..=4).map(|id| TestClub::new(id).build()).collect())
        .build();
    let start = NaiveDate::from_ymd_opt(2027, 6, 12).unwrap();
    let end = NaiveDate::from_ymd_opt(2028, 5, 31).unwrap();
    let kickoff = NaiveDate::from_ymd_opt(2027, 8, 8).unwrap();
    let count = |world: &Country, day, until| {
        let club = world.club(2).unwrap();
        LoanFootballBoard::new(world, club, club.teams.main().unwrap(), day, until)
            .fixtures_in_term()
    };
    assert_eq!(count(&country, start, end), 6);
    assert_eq!(count(&country, start, kickoff), 0);
    assert_eq!(count(&country, kickoff, end), 0);
    let mut tour = ScheduleTour::new(1, 1);
    tour.items.push(ScheduleItem::new(
        1,
        "first".into(),
        country.club(2).unwrap().teams.main().unwrap().id,
        country.club(3).unwrap().teams.main().unwrap().id,
        kickoff.and_hms_opt(15, 0, 0).unwrap(),
        None,
    ));
    country.league_mut(1).unwrap().schedule.tours.push(tour);
    assert_eq!(count(&country, start, end), 1);
    assert_eq!(count(&country, start, kickoff), 0);
    assert_eq!(count(&country, kickoff, end), 0);
}

#[test]
fn the_forecast_is_not_the_agreement_and_only_drawn_games_can_be_promised() {
    let start = TestDate::today();
    let term = LoanTerm {
        start,
        end: start + Duration::days(280),
    };
    let starter = LoanJob {
        term,
        duty: LoanDuty::Starter,
        forecast: 0.90,
    };
    assert_eq!(starter.promise(30, 0, 0.), Some((0.7, 21)));
    let updated = |forecast| LoanJob {
        forecast,
        ..starter
    };
    assert!(updated(0.82).delivers(starter, 0.70, 21, 29, 0));
    assert!(!updated(0.40).delivers(starter, 0.70, 21, 30, 0));
    assert!(!updated(0.82).delivers(starter, 0.70, 21, 24, 0));
    let deputy = LoanJob {
        term,
        duty: LoanDuty::Deputy,
        forecast: 0.1,
    };
    assert_eq!(deputy.promise(30, 2, 0.), Some((2. / 30., 2)));
    assert!(!deputy.delivers(deputy, 2. / 30., 2, 30, 1));
    assert_eq!(deputy.promise(30, 0, 0.), None);
    assert_eq!(deputy.promise(30, 2, 0.07), None);
    assert_eq!(deputy.promise(30, 4, 0.), None);
    let short = LoanJob {
        term,
        duty: LoanDuty::Rotation,
        forecast: 0.37,
    };
    assert_eq!(short.promise(5, 0, 0.2), Some((0.37, 1)));
    assert_eq!(short.promise(2, 0, 0.), None);
    assert_eq!(short.promise(5, 0, 0.4), None);
}

#[test]
fn a_supported_challenger_can_change_the_declared_order_but_a_weak_read_cannot() {
    let date = TestDate::today();
    let mut world = Board::world();
    world.clubs[1]
        .teams
        .main_mut()
        .unwrap()
        .players
        .add(Board::player(1, Shirt::Goalkeeper, 91));
    let club = &world.clubs[1];
    let mut room = club.keeper_room(date);
    let authority = KeeperCoachAuthority::absent();
    let mut previous = KeeperRoomPlan::default();
    let result = GoalkeepingDepartment::review(&room, &previous, authority, date).unwrap();
    previous.commit(result, date);
    assert_eq!(previous.number_one(), Some(1));
    for (confidence, id) in [(0.15, 1), (0.85, 71)] {
        room.consider(20, 71, 24, 150, confidence);
        let next = GoalkeepingDepartment::review(&room, &previous, authority, date).unwrap();
        assert_eq!(next.number_one, Some(id));
    }
}

#[test]
fn a_dated_starter_offer_ignores_its_own_reservation_and_needs_the_fixtures() {
    let mut world = Board::world();
    let date = TestDate::today();
    let end = date + Duration::weeks(32);
    let player = Board::player(71, Shirt::Goalkeeper, 138);
    let request = Board::request(world.clubs[0].teams.main().unwrap(), &player);
    let candidate = ArrivalCandidate::observed(&player, date);
    let terms =
        LoanPromise::plan(&world, 2, candidate, true, end, date, Some(request), 0.).unwrap();
    let role = terms.playing_time.as_ref().unwrap();
    assert_eq!(terms.loan_job.unwrap().duty, LoanDuty::Starter);
    assert_eq!(role.share, 0.70);
    assert_eq!(terms.loan_min_appearances, Some(21));
    let offer = TransferOffer::default().with_personal_terms(terms.clone());
    let mut n = TransferNegotiation::new(1, 71, 0, 1, 2, offer, date, 0.4, 0.4, 24, 0.5);
    n.is_loan = true;
    world.transfer_market.negotiations.insert(1, n);
    assert!(ArrivalProjection::still_offered(&world, 2, &terms, date));
    world.clubs[1]
        .teams
        .main_mut()
        .unwrap()
        .fixture_window
        .domestic
        .upcoming
        .truncate(29);
    assert!(ArrivalProjection::still_offered(&world, 2, &terms, date));
    let rival = Board::player(72, Shirt::Goalkeeper, 140);
    assert!(
        LoanPromise::plan(
            &world,
            2,
            ArrivalCandidate::observed(&rival, date),
            true,
            end,
            date,
            Some(request),
            0.
        )
        .is_none()
    );
    world.clubs[1]
        .teams
        .main_mut()
        .unwrap()
        .fixture_window
        .domestic
        .upcoming
        .truncate(18);
    assert!(!ArrivalProjection::still_offered(&world, 2, &terms, date));
}

#[test]
fn a_keeper_without_a_cup_tie_cannot_be_promised_the_rest_of_a_starters_share() {
    let mut world = Board::world();
    let date = TestDate::today();
    world.clubs[1]
        .teams
        .main_mut()
        .unwrap()
        .players
        .add(Board::player(1, Shirt::Goalkeeper, 138));
    let player = Board::player(71, Shirt::Goalkeeper, 126);
    let request = Board::request(world.clubs[0].teams.main().unwrap(), &player);
    let team = world.clubs[1].teams.main().unwrap();
    let board = LoanFootballBoard::new(
        &world,
        &world.clubs[1],
        team,
        date,
        date + Duration::weeks(32),
    );
    let candidate = ArrivalCandidate::observed(&player, date);
    assert_eq!(board.keeper_order(candidate).unwrap().number_one(), Some(1));
    assert!(board.work(candidate, request, 0.).is_none());
}
