use super::*;
use crate::club::player::mind::GoalKind;
use crate::club::player::mind::access::{Blockage, CareerAccess};
use crate::club::player::mind::objective::loans::LoanPreference;
use crate::club::player::mind::objective::{Action, Measure, Objective};
use crate::club::team::fitness::fixture_window::FixtureRun;
use crate::league::{ScheduleItem, ScheduleTour};
use crate::transfers::deal::{TransferNegotiation, TransferOffer};
use crate::transfers::pipeline::{LoanOutCandidate, LoanOutReason, LoanOutStatus};
use crate::transfers::tests::kit::{TestClub, TestCountry, TestDate, TestPlayer};
use crate::{PathwayStage, PlayerPlanRole, PlayerStatusType};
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
    let room = |fixtures, cup| JobCapacity {
        fixtures,
        eligible: fixtures,
        cup,
    };
    let late = JobCapacity {
        eligible: 12,
        ..room(30, 0)
    };
    assert!(starter.promise(late, 0.).is_none());
    assert!(!starter.delivers(starter, 0.7, 21, late));
    let limited = JobCapacity {
        eligible: 18,
        ..late
    };
    assert_eq!(starter.promise(limited, 0.), Some((0.6, 18)));
    assert_eq!(starter.promise(room(30, 0), 0.), Some((0.7, 21)));
    let updated = |forecast| LoanJob {
        forecast,
        ..starter
    };
    assert!(updated(0.82).delivers(starter, 0.70, 21, room(29, 0)));
    assert!(!updated(0.40).delivers(starter, 0.70, 21, room(30, 0)));
    assert!(!updated(0.82).delivers(starter, 0.70, 21, room(24, 0)));
    let deputy = LoanJob {
        term,
        duty: LoanDuty::Deputy,
        forecast: 0.1,
    };
    assert_eq!(deputy.promise(room(30, 2), 0.), Some((2. / 30., 2)));
    assert!(!deputy.delivers(deputy, 2. / 30., 2, room(30, 1)));
    assert_eq!(deputy.promise(room(30, 0), 0.), None);
    assert_eq!(deputy.promise(room(30, 2), 0.07), None);
    assert_eq!(deputy.promise(room(30, 4), 0.), None);
    let short = LoanJob {
        term,
        duty: LoanDuty::Rotation,
        forecast: 0.37,
    };
    assert_eq!(short.promise(room(5, 0), 0.2), Some((0.37, 1)));
    assert_eq!(short.promise(room(2, 0), 0.), None);
    assert_eq!(short.promise(room(5, 0), 0.4), None);
}

#[test]
fn a_full_order_can_warrant_observation_without_changing_the_coachs_choice() {
    use crate::StaffStub;
    let date = TestDate::today();
    for (level, expected) in [(71, true), (145, false)] {
        let mut world = Board::world();
        let prospect = Board::player(71, Shirt::Goalkeeper, 138);
        let request = Board::request(world.clubs[0].teams.main().unwrap(), &prospect);
        let club = &mut world.clubs[1];
        for id in 1..=3 {
            club.teams
                .main_mut()
                .unwrap()
                .players
                .add(Board::player(id, Shirt::Goalkeeper, level));
        }
        let room = club.keeper_room(date);
        let mut lead = StaffStub::build();
        let res = GoalkeepingDepartment::review(
            &room,
            &lead.keeper_plan,
            KeeperCoachAuthority::absent(),
            date,
        )
        .unwrap();
        lead.keeper_plan.commit(res, date);
        let first = lead.keeper_plan.number_one();
        club.teams.main_mut().unwrap().staffs.staffs.push(lead);
        let club = &world.clubs[1];
        let team = club.teams.main().unwrap();
        let board = LoanFootballBoard::new(&world, club, team, date, date + Duration::weeks(32));
        assert_eq!(board.contestable(request, 105, 0.).is_some(), expected);
        assert_eq!(team.staffs.keeper_plan().unwrap().number_one(), first);
    }
}

#[test]
fn an_optimistic_scout_cannot_promise_a_start_the_keeper_coach_would_refuse() {
    use crate::StaffStub;
    let date = TestDate::today();
    let mut world = Board::world();
    let club = &mut world.clubs[1];
    let team = club.teams.main_mut().unwrap();
    team.players.add(Board::player(1, Shirt::Goalkeeper, 104));
    let mut lead = StaffStub::build();
    let res = GoalkeepingDepartment::review(
        &club.keeper_room(date),
        &lead.keeper_plan,
        KeeperCoachAuthority::absent(),
        date,
    )
    .unwrap();
    lead.keeper_plan.commit(res, date);
    club.teams.main_mut().unwrap().staffs.staffs.push(lead);
    let club = &world.clubs[1];
    let team = club.teams.main().unwrap();
    let board = LoanFootballBoard::new(&world, club, team, date, date + Duration::weeks(32));
    for (record, expected) in [(84, 1), (156, 71)] {
        let player = Board::player(71, Shirt::Goalkeeper, record);
        let mut candidate = ArrivalCandidate::observed(&player, date);
        candidate.level = 156;
        assert_eq!(
            board.keeper_order(candidate).unwrap().number_one(),
            Some(expected)
        );
    }
    assert_eq!(team.staffs.keeper_plan().unwrap().number_one(), Some(1));
}

#[test]
fn two_keeper_drills_can_fill_a_clear_gap_only_while_the_evidence_is_current() {
    use crate::{PlayerClubContract, StaffStub};
    let date = TestDate::today();
    let mut world = Board::world();
    let club = &mut world.clubs[1];
    club.teams
        .main_mut()
        .unwrap()
        .players
        .add(Board::player(1, Shirt::Goalkeeper, 90));
    let mut lead = StaffStub::build();
    let authority = KeeperCoachAuthority::absent();
    let res =
        GoalkeepingDepartment::review(&club.keeper_room(date), &lead.keeper_plan, authority, date)
            .unwrap();
    lead.keeper_plan.commit(res, date);
    club.teams.main_mut().unwrap().staffs.staffs.push(lead);

    let mut player = TestPlayer::new(71)
        .age(19)
        .position(Shirt::Goalkeeper)
        .position_level(20)
        .fit()
        .build();
    let candidate = ArrivalCandidate::observed(&player, date);
    let team = world.clubs[1].teams.main().unwrap();
    let board = LoanFootballBoard::new(
        &world,
        &world.clubs[1],
        team,
        date,
        date + Duration::weeks(32),
    );
    for (grade, confirmed, expected) in [(140, false, 1), (102, true, 1), (140, true, 71)] {
        let reported = candidate.witnessed(grade, date, confirmed, TacticalDuty::Defend);
        assert_eq!(
            board.keeper_order(reported).unwrap().number_one(),
            Some(expected)
        );
    }
    assert_eq!(team.staffs.keeper_plan().unwrap().number_one(), Some(1));
    let club = &mut world.clubs[1];
    let mut loan = PlayerClubContract::new_loan(5000, date + Duration::days(120), 1, 10, club.id)
        .starting_on(date);
    loan.loan_arrival_assessment = Some((date, 140));
    loan.loan_drills_confirmed = true;
    player.contract_loan = Some(loan);
    club.teams.main_mut().unwrap().players.add(player);
    let previous = club.teams.main().unwrap().staffs.keeper_plan().unwrap();
    for (days, expected) in [(1, 71), (43, 1)] {
        let day = date + Duration::days(days);
        let next = GoalkeepingDepartment::review(&club.keeper_room(day), previous, authority, day)
            .unwrap();
        assert_eq!(next.number_one, Some(expected));
    }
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
        room.consider(20, 71, 24, 150, confidence, false);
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
fn injury_cover_ends_at_recovery_and_needs_both_permissions() {
    let mut world = Board::world();
    let day = TestDate::today();
    let end = day + Duration::weeks(32);
    let shirt = Shirt::DefenderRight;
    let team = world.clubs[1].teams.main_mut().unwrap();
    team.players.add(Board::player(22, shirt, 184));
    team.revise_coach_squad_plan(day, None);
    assert!(team.staffs.head_coach().squad_plan.entry(22).unwrap().share >= 0.5);
    let health = &mut team.players.find_mut(22).unwrap().player_attributes;
    health.is_injured = true;
    health.injury_days_remaining = 39;
    let p = Board::player(70, shirt, 119);
    let mut candidate = ArrivalCandidate::observed(&p, day);
    candidate.roles.retain(|r| r == shirt);
    let mut request = Board::request(world.clubs[0].teams.main().unwrap(), &p);
    request.preference.as_mut().unwrap().expires = day;
    let offer =
        |request| LoanPromise::plan(&world, 2, candidate, true, end, day, Some(request), 0.);
    let terms = offer(request).expect("five confirmed dates before the regular returns");
    let job = terms.loan_job.unwrap();
    assert_eq!(job.duty, LoanDuty::InjuryCover);
    assert_eq!(job.term.end, day + Duration::days(39));
    assert_eq!(terms.loan_expected_fixtures, Some(5));
    assert!((1..=5).contains(&terms.loan_min_appearances.unwrap()));
    assert_eq!(
        ArrivalProjection::role_check(&world, 2, &terms, day, day + Duration::days(1)),
        Ok(())
    );
    request.owner_allows_alternatives = false;
    assert!(offer(request).is_none());
    request.owner_allows_alternatives = true;
    request.preference.as_mut().unwrap().short_cover = false;
    assert!(offer(request).is_none());
}

#[test]
fn two_offers_share_a_single_position_and_cannot_promise_a_third_place() {
    let mut world = Board::world();
    let day = TestDate::today();
    let end = day + Duration::weeks(32);
    let mut booked = 0.0;
    for (id, duty) in [
        (71, Some(LoanDuty::Starter)),
        (72, Some(LoanDuty::Rotation)),
        (73, None),
    ] {
        let p = Board::player(id, Shirt::DefenderRight, 160);
        let mut candidate = ArrivalCandidate::observed(&p, day);
        candidate.roles.retain(|r| r == p.position());
        let request = Board::request(world.clubs[0].teams.main().unwrap(), &p);
        let terms = LoanPromise::plan(&world, 2, candidate, true, end, day, Some(request), 0.);
        assert_eq!(
            terms.as_ref().and_then(|t| t.loan_job).map(|j| j.duty),
            duty
        );
        if let Some(terms) = terms {
            booked += terms.playing_time.as_ref().unwrap().share;
            assert!(booked <= 1.0, "{booked} after player {id}");
            let offer = TransferOffer::default().with_personal_terms(terms);
            let mut n = TransferNegotiation::new(id, id, 0, 1, 2, offer, day, 0.4, 0.4, 24, 0.5);
            n.current_offer.offered_date = day;
            n.is_loan = true;
            world.transfer_market.negotiations.insert(id, n);
        }
    }
}

#[test]
fn a_deputy_can_count_only_a_drawn_tie_he_can_play() {
    use crate::league::DomesticCup;
    let mut world = Board::world();
    let day = TestDate::today();
    let team = world.clubs[1].teams.main().unwrap();
    let mut cup = DomesticCup::new(TestCountry::new(3).build().leagues.leagues.remove(0));
    let mut tour = ScheduleTour::new(1, 1);
    tour.items.push(ScheduleItem::new(
        3,
        "cup".into(),
        team.id,
        500,
        (day + Duration::days(11)).and_hms_opt(15, 0, 0).unwrap(),
        None,
    ));
    cup.league.schedule.tours.push(tour);
    world.domestic_cup = Some(cup);
    let board = LoanFootballBoard::new(
        &world,
        &world.clubs[1],
        team,
        day,
        day + Duration::weeks(32),
    );
    let mut candidate = ArrivalCandidate::observed(&Board::player(70, Shirt::Goalkeeper, 130), day);
    assert_eq!(board.deputy_ties(candidate, 1.), 1);
    candidate.access.parent_team = Some(500);
    assert_eq!(board.deputy_ties(candidate, 1.), 0);
    candidate.access.parent_team = None;
    candidate.access.fit = day + Duration::days(12);
    assert_eq!(board.deputy_ties(candidate, 1.), 0);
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

impl Board {
    fn approved() -> (Country, PersonalTermsOffer, NaiveDate) {
        let day = TestDate::today();
        let mut world = Self::world();
        let mut player = Self::player(71, Shirt::Goalkeeper, 138);
        let owner = &mut world.clubs[0];
        let request = Self::request(owner.teams.main().unwrap(), &player);
        let mut plan = player.default_plan(PlayerPlanRole::Development, PathwayStage::LoanOut, day);
        plan.loan_purpose = Some(LoanOutReason::NeedsFirstTeamMinutes);
        plan.loan_subsidy = Some(1.);
        player.assign_pathway(1, plan, day);
        player.mind.career.history.observe(
            1,
            day,
            CareerAccess {
                club: 1,
                team: 10,
                available: true,
                settled: true,
                cause: Some(Blockage::NoProgramme),
                ..Default::default()
            },
        );
        player.mind.career.history.preference = request.preference;
        player.mind.career.objective = Some(Objective {
            reason: GoalKind::GoOutOnLoan,
            plan: None,
            club: 1,
            action: Action::SeekPlacement,
            measure: Measure::Minutes,
            baseline: 0,
            progress: 0,
            target: 900,
            chosen: day,
            review: day + Duration::days(42),
            fallback: None,
            strength: 1.,
        });
        let candidate = ArrivalCandidate::observed(&player, day);
        owner.teams.main_mut().unwrap().players.add(player);
        owner
            .transfer_plan
            .loan_out_candidates
            .push(LoanOutCandidate {
                player_id: 71,
                placement: Some(request),
                reason: LoanOutReason::NeedsFirstTeamMinutes,
                status: LoanOutStatus::Negotiating,
                loan_fee: None,
                preferred_destination: Default::default(),
                from_pathway: true,
                band_target: None,
            });
        let end = day + Duration::weeks(32);
        let mut terms =
            LoanPromise::plan(&world, 2, candidate, true, end, day, Some(request), 0.).unwrap();
        terms.borrower_wage = Some(12000);
        (world, terms, day)
    }

    fn owner_player(world: &mut Country) -> &mut Player {
        world.clubs[0]
            .teams
            .main_mut()
            .unwrap()
            .players
            .find_mut(71)
            .unwrap()
    }
}

#[test]
fn ordinary_development_quotes_preserve_the_job_and_whole_appearances() {
    let quote = LoanPromise::ordinary_share;
    assert_eq!(quote(0.3085, 15., true, 0.), 0.27);
    assert_eq!(quote(0.3085, 15., true, 0.28), 0.30);
    assert_eq!(quote(0.3085, 15., false, 0.), 0.30);
    for (forecast, games) in [(0.25, 15.), (0.50, 35.), (0.60, 16.)] {
        assert_eq!(quote(forecast, games, true, 0.), forecast);
    }
    for forecast in 25..=95 {
        let share = forecast as f32 / 100.;
        for games in 1..=48 {
            let n = games as f32;
            let promised = quote(share, n, true, 0.);
            assert!(promised <= share);
            assert_eq!(
                (promised * n).floor(),
                (share * n).floor(),
                "{share} over {n}"
            );
        }
    }
}

#[test]
fn a_current_preferred_job_does_not_require_a_second_diagnosis_of_blockage() {
    let (mut country, terms, day) = Board::approved();
    let check =
        |country: &Country| LoanPromise::parent_check(&country.clubs[0], 2, 71, &terms, day);
    let player = Board::owner_player(&mut country);
    player.mind.career.history.home.cause = None;
    player.statistics = Default::default();
    player.cup_statistics = Default::default();
    player.plan.as_mut().unwrap().started = day - Duration::days(280);
    assert!(!player.needs_loan_minutes());
    assert_eq!(check(&country), Ok(()));
    Board::owner_player(&mut country)
        .mind
        .career
        .history
        .home
        .internal = true;
    assert_eq!(check(&country), Err(LoanCondition::Requirement));
    let player = Board::owner_player(&mut country);
    player.mind.career.history.home.internal = false;
    player.mind.career.history.home.cover = true;
    assert_eq!(check(&country), Err(LoanCondition::Cover));
    Board::owner_player(&mut country)
        .mind
        .career
        .history
        .home
        .cover = false;
    country.clubs[0].transfer_plan.loan_out_candidates.clear();
    assert_eq!(check(&country), Err(LoanCondition::Requirement));
}

#[test]
fn an_agreed_role_survives_the_end_of_the_search() {
    let (mut country, terms, day) = Board::approved();
    let check =
        |country: &Country, on| LoanPromise::parent_check(&country.clubs[0], 2, 71, &terms, on);
    assert_eq!(check(&country, day), Ok(()));
    let tomorrow = day + Duration::days(1);
    country.clubs[0].transfer_plan.loan_out_candidates[0]
        .placement
        .as_mut()
        .unwrap()
        .review_on = tomorrow;
    assert_eq!(check(&country, tomorrow), Ok(()));
    let row = country.clubs[0]
        .transfer_plan
        .loan_out_candidates
        .pop()
        .unwrap();
    let player = Board::owner_player(&mut country);
    player.statuses.add(day, PlayerStatusType::Trn);
    player
        .mind
        .career
        .history
        .preference
        .as_mut()
        .unwrap()
        .offered = tomorrow;
    assert_eq!(check(&country, tomorrow), Ok(()));
    country.clubs[0].transfer_plan.loan_out_candidates.push(row);
    Board::owner_player(&mut country)
        .mind
        .career
        .history
        .preference
        .as_mut()
        .unwrap()
        .expires = tomorrow;
    assert_eq!(check(&country, tomorrow), Ok(()));
    assert_eq!(check(&country, tomorrow.succ_opt().unwrap()), Ok(()));
}

#[test]
fn distinguish_the_same_job_in_a_reordered_lineup_from_a_lost_fixture() {
    let (mut country, mut terms, day) = Board::approved();
    let check = |country: &Country, terms: &PersonalTermsOffer| {
        ArrivalProjection::role_check(country, 2, terms, day, day)
    };
    assert_eq!(check(&country, &terms), Ok(()));
    terms.playing_time.as_mut().unwrap().position_slot = 1;
    assert_eq!(check(&country, &terms), Ok(()));
    terms.playing_time.as_mut().unwrap().position_slot = 0;
    country.clubs[1]
        .teams
        .main_mut()
        .unwrap()
        .fixture_window
        .domestic
        .upcoming
        .truncate(18);
    assert_eq!(check(&country, &terms), Err(LoanCondition::Fixtures));
}

#[test]
fn a_live_loan_can_register_after_the_search_deadline() {
    use crate::transfers::loan::observation::{LoanPhase, LoanReview};
    let (mut country, terms, day) = Board::approved();
    let offer = TransferOffer::default().with_personal_terms(terms);
    let mut talk = TransferNegotiation::new(1, 71, 0, 1, 2, offer, day, 0.4, 0.4, 24, 0.5);
    talk.is_loan = true;
    let last = day + Duration::days(3);
    Board::owner_player(&mut country)
        .mind
        .career
        .history
        .preference
        .as_mut()
        .unwrap()
        .expires = last;
    let review = |world: &Country, talk: &TransferNegotiation, when| {
        let owner = talk.selling_country_id.is_none().then_some(world);
        LoanReview::read(world, talk, day, when, LoanPhase::Club, owner)
    };
    assert_eq!(review(&country, &talk, last).veto(), None);
    assert_eq!(
        review(&country, &talk, last.succ_opt().unwrap()).parent,
        LoanCondition::Pass
    );
    talk.expiry_date = last;
    assert_eq!(
        review(&country, &talk, last).charges,
        LoanCondition::Deadline
    );
    talk.expiry_date = last + Duration::weeks(2);
    talk.selling_country_id = Some(3);
    assert_eq!(review(&country, &talk, last).parent, LoanCondition::Pending);
    assert_eq!(review(&country, &talk, last).veto(), None);
    let team = country.clubs[1].teams.main_mut().unwrap();
    team.fixture_window.domestic.upcoming.clear();
    assert!(review(&country, &talk, last).veto().is_some());
}

#[test]
fn an_offer_filed_on_the_last_day_can_complete_in_a_closed_window() {
    use crate::transfers::loan::observation::{LoanPhase, LoanReview};
    let (mut country, mut terms, day) = Board::approved();
    country.transfer_market.transfer_window_open = false;
    country.regulations.foreign_player_limit = Some(0);
    let preference = terms
        .placement_request
        .as_mut()
        .unwrap()
        .preference
        .as_mut()
        .unwrap();
    preference.expires = day;
    let p = Board::owner_player(&mut country);
    p.mind.career.history.preference = Some(*preference);
    p.mind.career.objective.as_mut().unwrap().review = day;
    p.statuses.add(day, PlayerStatusType::Trn);
    let offer = TransferOffer::default().with_personal_terms(terms);
    let mut talk = TransferNegotiation::new(1, 71, 0, 1, 2, offer, day, 0.4, 0.4, 24, 0.5);
    talk.is_loan = true;
    let after = day + Duration::days(1);
    let result = LoanReview::read(&country, &talk, day, after, LoanPhase::Club, Some(&country));
    assert_eq!(result.veto(), None);
    talk.accept();
    talk.expiry_date = after;
    let registered = LoanReview::read(
        &country,
        &talk,
        after,
        after,
        LoanPhase::Registration,
        Some(&country),
    );
    assert_eq!(registered.veto(), None);
    talk.created_date = after;
    let stale = LoanReview::read(
        &country,
        &talk,
        after,
        after,
        LoanPhase::Registration,
        Some(&country),
    );
    assert_eq!(stale.parent, LoanCondition::Expired);
}

#[test]
fn a_live_advert_cannot_replace_consent_cover_or_a_board_subsidy() {
    let (mut country, mut terms, day) = Board::approved();
    terms.borrower_wage = Some(6_000);
    let check =
        |country: &Country| LoanPromise::parent_check(&country.clubs[0], 2, 71, &terms, day);
    assert_eq!(check(&country), Ok(()));
    Board::owner_player(&mut country)
        .plan
        .as_mut()
        .unwrap()
        .loan_subsidy = Some(0.25);
    assert_eq!(check(&country), Err(LoanCondition::Support));
    let p = Board::owner_player(&mut country);
    p.plan.as_mut().unwrap().loan_subsidy = Some(0.50);
    p.mind.career.history.home.cover = true;
    assert_eq!(check(&country), Err(LoanCondition::Cover));
    let p = Board::owner_player(&mut country);
    p.mind.career.history.home.cover = false;
    p.mind.career.history.preference = None;
    assert_eq!(check(&country), Err(LoanCondition::Consent));
}

#[test]
fn only_an_independent_agreement_conflicts_with_a_protected_loan() {
    use crate::transfers::loan::observation::{LoanPhase, LoanReview};
    let (mut country, terms, day) = Board::approved();
    Board::owner_player(&mut country)
        .statuses
        .add(day, PlayerStatusType::Trn);
    let offer = TransferOffer::default().with_personal_terms(terms);
    let mut talk = TransferNegotiation::new(1, 71, 0, 1, 2, offer, day, 0.4, 0.4, 24, 0.5);
    talk.is_loan = true;
    let check = |world: &Country| {
        LoanReview::read(world, &talk, day, day, LoanPhase::Medical, Some(world)).parent
    };
    let sale = TransferNegotiation::new(
        2,
        71,
        1,
        1,
        3,
        TransferOffer::default(),
        day,
        0.4,
        0.4,
        24,
        0.5,
    );
    country.transfer_market.negotiations.insert(2, sale);
    assert_eq!(check(&country), LoanCondition::Pass);
    country
        .transfer_market
        .negotiations
        .get_mut(&2)
        .unwrap()
        .advance_to_medical(day);
    assert_eq!(check(&country), LoanCondition::Commitment);
    country
        .transfer_market
        .negotiations
        .get_mut(&2)
        .unwrap()
        .reject();
    assert_eq!(check(&country), LoanCondition::Pass);
}

#[test]
fn a_witnessed_striker_can_compete_for_centre_forward_without_inventing_a_winger() {
    use crate::{MatchTacticType, Tactics};
    let mut country = Board::world();
    country.clubs[1].teams.main_mut().unwrap().tactics = Some(Tactics::new(MatchTacticType::T433));
    let day = TestDate::today();
    let end = day + Duration::weeks(32);
    let player = TestPlayer::new(71)
        .age(19)
        .position(Shirt::Striker)
        .position_level(20)
        .fit()
        .build();
    let r = Board::request(country.clubs[0].teams.main().unwrap(), &player);
    let mut candidate = ArrivalCandidate::observed(&player, day);
    assert!(r.fits(Shirt::ForwardCenter));
    let reported = candidate.witnessed(156, day, true, r.duty);
    assert!(reported.roles.can_play(Shirt::ForwardCenter));
    assert!(!reported.roles.can_play(Shirt::ForwardRight));
    assert!(!reported.roles.can_play(Shirt::MidfielderCenter));
    let terms = LoanPromise::plan(&country, 2, reported, true, end, day, Some(r), 0.).unwrap();
    assert_eq!(
        terms.playing_time.as_ref().unwrap().position,
        Shirt::ForwardCenter
    );
    assert!(ArrivalProjection::still_offered(&country, 2, &terms, day));
    candidate.roles.retain(|p| p == Shirt::Striker);
    let limited = candidate.witnessed(156, day, true, r.duty);
    assert!(!limited.roles.can_play(Shirt::ForwardCenter));
    assert!(LoanPromise::plan(&country, 2, limited, true, end, day, Some(r), 0.).is_none());
}

#[test]
fn the_coach_can_prefer_a_start_and_still_deliver_the_original_rotation() {
    let country = Board::world();
    let day = TestDate::today();
    let end = day + Duration::weeks(32);
    let player = Board::player(71, Shirt::DefenderCenter, 160);
    let request = Board::request(country.clubs[0].teams.main().unwrap(), &player);
    let candidate = ArrivalCandidate::observed(&player, day);
    let preferred =
        LoanPromise::plan(&country, 2, candidate, true, end, day, Some(request), 0.).unwrap();
    assert_eq!(preferred.loan_job.unwrap().duty, LoanDuty::Starter);
    let mut agreed = preferred.clone();
    let job = agreed.loan_job.as_mut().unwrap();
    job.duty = LoanDuty::Rotation;
    job.forecast = 0.94;
    let role = agreed.playing_time.as_mut().unwrap();
    role.status = PlayerSquadStatus::FirstTeamSquadRotation;
    role.share = 0.4;
    role.position_slot = 1 - role.position_slot;
    agreed.loan_min_appearances = Some(12);
    assert!(ArrivalProjection::still_offered(&country, 2, &agreed, day));
    assert_eq!(agreed.loan_job.unwrap().duty, LoanDuty::Rotation);
    agreed.loan_job.as_mut().unwrap().duty = LoanDuty::InjuryCover;
    assert!(!ArrivalProjection::still_offered(&country, 2, &agreed, day));
}

#[test]
fn a_rivals_overlapping_commitment_blocks_only_the_occupied_job() {
    let (mut country, terms, day) = Board::approved();
    let mut rival = terms.clone();
    rival.arrival_assessment.as_mut().unwrap().id = 72;
    let offer = TransferOffer::default().with_personal_terms(rival);
    let mut n = TransferNegotiation::new(1, 72, 0, 1, 2, offer, day, 0.4, 0.4, 24, 0.5);
    n.current_offer.offered_date = day;
    n.is_loan = true;
    country.transfer_market.negotiations.insert(1, n);
    assert_eq!(
        ArrivalProjection::role_check(&country, 2, &terms, day, day),
        Err(LoanCondition::Commitment)
    );
    country
        .transfer_market
        .negotiations
        .get_mut(&1)
        .unwrap()
        .reject();
    assert!(ArrivalProjection::still_offered(&country, 2, &terms, day));
}

#[test]
fn the_same_loan_can_offer_relief_before_assent_but_must_fail_after_it() {
    use crate::shared::{Currency, CurrencyValue};
    use crate::transfers::deal::NegotiationPhase;
    use crate::transfers::loan::observation::{LoanPhase, LoanReview};
    for agreed in [false, true] {
        let (mut country, terms, day) = Board::approved();
        country.clubs[1].finance.transfer_budget = Some(CurrencyValue::new(0., Currency::Usd));
        let mut offer = TransferOffer::default().with_personal_terms(terms);
        offer.offering_club_id = 2;
        offer.offered_date = day;
        offer.base_fee.amount = 65_000.;
        let mut n = TransferNegotiation::new(1, 71, 0, 1, 2, offer, day, 0.4, 0.4, 24, 0.5);
        n.is_loan = true;
        n.phase = if agreed {
            NegotiationPhase::MedicalAndFinalization { started: day }
        } else {
            NegotiationPhase::PersonalTerms {
                started: day,
                round: 0,
            }
        };
        n.phase_expiry = day;
        let deadline = n.expiry_date;
        country.transfer_market.negotiations.insert(1, n);
        TransferNegotiation::revisit_loan(&mut country, 1, day);
        let talk = &country.transfer_market.negotiations[&1];
        assert_eq!(talk.counter_offers.len(), usize::from(!agreed));
        let check = LoanReview::read(&country, talk, day, day, LoanPhase::Medical, Some(&country));
        assert_eq!(check.veto().is_some(), agreed);
        assert_eq!(talk.expiry_date, deadline);
        assert_eq!(country.transfer_market.incoming_for(2, 0).count(), 1);
        if !agreed {
            assert!(matches!(
                talk.phase,
                NegotiationPhase::ClubNegotiation { .. }
            ));
            assert!(
                talk.current_offer
                    .personal_terms
                    .as_ref()
                    .unwrap()
                    .full_retention
            );
        }
    }
}
