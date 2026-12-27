use super::*;
use crate::PlayerPositionType as Shirt;
use crate::transfers::gate::TransferPlausibilityReason;
use crate::transfers::pipeline::{PlayerObservation, TransferRequestStatus};
use crate::transfers::scouting::ScoutingPass;
use crate::transfers::view::player::PlayerSummaryBuilder;
use crate::{ClubFinancialBalance, PlayerClubContract};

struct Division;
impl Division {
    const WINGER: Shirt = Shirt::AttackingMidfielderRight;
    const TARGET: u32 = 81;
    const SCOUT: u32 = 304;
    fn day() -> NaiveDate {
        TestDate::on(2026, 11, 16)
    }
    fn player(id: u32, shirt: Shirt, loan: bool) -> Player {
        let mut p = TestPlayer::new(id)
            .position(shirt)
            .on(Self::day())
            .age(19)
            .contract_until(24_000, TestDate::on(2029, 6, 30))
            .build();
        if loan {
            p.contract_loan = Some(
                PlayerClubContract::new_loan(8_000, TestDate::on(2027, 6, 30), 1, 10, 2)
                    .starting_on(TestDate::on(2026, 7, 1)),
            );
        }
        p
    }
    fn job(c: &mut Club, idx: u32, shirt: Shirt) {
        let reason = TransferNeedReason::DevelopmentSigning;
        let mut req = TransferRequest::new(
            idx,
            shirt,
            TransferNeedPriority::Important,
            reason.clone(),
            65,
            80,
            10_000_000.0,
        );
        let mut job =
            ScoutingAssignment::new(idx, idx, Some(Self::SCOUT), shirt, 65, 16, 24, 10_000_000.0);
        let duty = match shirt {
            Shirt::DefenderCenter | Shirt::Goalkeeper => TacticalDuty::Defend,
            _ => TacticalDuty::Attack,
        };
        req.duty = duty;
        job.duty = duty;
        job.reason = Some(reason);
        job.horizon = req.horizon();
        c.transfer_plan.scouting_assignments.push(job);
        c.transfer_plan.transfer_requests.push(req);
    }
    fn country(shirt: Shirt) -> Country {
        let mut buyer = TestClub::new(4)
            .balance(40_000_000)
            .reputation(5500)
            .build();
        buyer.finance.wage_budget = Some(CurrencyValue::new(2_000_000.0, Currency::Usd));
        buyer.finance.transfer_budget = Some(CurrencyValue::new(15_000_000.0, Currency::Usd));
        Self::job(&mut buyer, 1, Shirt::Striker);
        Self::job(&mut buyer, 2, shirt);
        buyer
            .transfer_plan
            .scout_match_assignments
            .push(ScoutMatchAssignment {
                scout_staff_id: Self::SCOUT,
                target_club_id: 3,
                target_team_id: 30,
                linked_assignment_ids: vec![1],
                last_attended: None,
            });
        let owner = TestClub::new(1).reputation(6200).build();
        let host = TestClub::new(2)
            .reputation(3500)
            .players(vec![Self::player(Self::TARGET, shirt, true)])
            .build();
        let mut c = TestCountry::new(1)
            .name("Italy")
            .code("it")
            .league_reputation(4800)
            .clubs(vec![owner, host, TestClub::new(3).build(), buyer])
            .build();
        c.leagues.leagues[0].name = "Serie B".to_string();
        c
    }
    fn games(p: &mut Player, day: NaiveDate, grade: f32) {
        for i in 0..6 {
            Self::display(p, day - Duration::weeks(i), 90, grade, 4800);
        }
    }
    fn display(p: &mut Player, day: NaiveDate, minutes: u16, grade: f32, opposition: u16) {
        let pos = p.position();
        let mut line = PlayerMatchEndStats::neutral(pos.position_group(), minutes, grade);
        if grade > 7.0 {
            match pos {
                Shirt::Goalkeeper => {
                    line.aerial_duels = Some(AerialDuels {
                        attempts: 7,
                        wins: 7,
                    });
                    line.saves = 6;
                    line.shots_faced = 6;
                }
                Shirt::DefenderCenter => {
                    line.interceptions = 6;
                    line.blocks = 4;
                    line.successful_pressures = 9;
                    line.pressures = 10;
                }
                _ => {
                    line.crosses_attempted = 7;
                    line.crosses_completed = 6;
                    line.progressive_carries = 7;
                    line.key_passes = 5;
                }
            }
        }
        TestDisplay::fixture(
            p,
            day,
            pos,
            &line,
            TeamType::Main,
            &day.to_string(),
            20,
            minutes == 90,
        );
        let mut evidence = p.statistics.appearance_evidence().last().unwrap().clone();
        let ctx = Arc::make_mut(&mut evidence.context);
        ctx.club_id = Some(2);
        ctx.opponent_team_id = Some(30);
        ctx.opponent_reputation = Some(opposition);
        ctx.league_reputation = Some(4800);
        ctx.side.league_name = "Serie B".into();
        evidence.is_loan = p.is_on_loan();
        p.statistics.add_appearance_evidence(evidence);
    }
    fn game(c: &mut Country, day: NaiveDate, minutes: u16, grade: f32, opposition: u16) {
        let player = c.player_mut(Self::TARGET).unwrap();
        let pos = player.position();
        if minutes > 0 {
            Self::display(player, day, minutes, grade, opposition);
        }
        for (club, side, other) in [(2, 20, 30), (3, 30, 20)] {
            let mut item = MatchHistoryItem::new(
                day.and_hms_opt(16, 0, 0).unwrap(),
                other,
                (
                    TeamScore::new_with_score(side, 1),
                    TeamScore::new_with_score(other, 0),
                ),
            )
            .with_fixture(day.to_string().into(), 1, None);
            if side == 20 && minutes == 90 {
                item = item.with_starting_eleven(vec![(Self::TARGET, pos)]);
            } else if side == 20 && minutes > 0 {
                item = item.with_substitutes_used(vec![Self::TARGET]);
            }
            c.club_mut(club)
                .unwrap()
                .teams
                .main_mut()
                .unwrap()
                .match_history
                .add(item);
        }
    }
    fn visit(c: &mut Country, day: NaiveDate, minutes: u16, grade: f32, opposition: u16) {
        Self::game(c, day, minutes, grade, opposition);
        for _ in 0..2 {
            ScoutingPass::process_match_scouting(c, day);
        }
    }
    fn observed(c: &Country) -> &PlayerObservation {
        &c.club(4).unwrap().transfer_plan.scouting_assignments[1].observations[0]
    }
    fn prepare() -> Country {
        let mut c = Self::country(Self::WINGER);
        Self::games(c.player_mut(Self::TARGET).unwrap(), Self::day(), 8.2);
        c
    }
    fn preferred(c: &Country, date: NaiveDate) -> Option<u32> {
        let summaries = ScoutingPass::collect_player_pool(c, date, false);
        let candidates = summaries.iter().collect::<Vec<_>>();
        let job = ScoutingJob::assigned(&c.club(4).unwrap().transfer_plan.scouting_assignments[1]);
        job.priority(&c.club(4).unwrap().transfer_plan, &candidates, date)
            .map(|p| p.player_id)
    }
    fn add_rival(c: &mut Country, level: f32, loan: bool, day: NaiveDate) {
        let mut p = Self::player(82, Self::WINGER, loan);
        if level > 0.0 {
            Self::games(&mut p, day, level);
        }
        c.club_mut(2)
            .unwrap()
            .teams
            .main_mut()
            .unwrap()
            .players
            .add(p);
    }
}
#[test]
fn scouting_s01() {
    let day = Division::day();
    for loan in [true, false] {
        let id = Division::TARGET;
        let mut c = Division::country(Division::WINGER);
        let player = c.player_mut(id).unwrap();
        if !loan {
            player.contract_loan = None;
        }
        Division::games(player, day, 8.2);
        KeeperSearch::scan(&mut c, id, day);
        let files = c.club(4).unwrap().transfer_plan.monitorings_for_player(id);
        assert_eq!(files.len(), 1, "player {id}");
        let basis = files[0].basis.as_ref().unwrap();
        assert!(!basis.attended);
        assert_eq!(
            basis.evidence.as_ref().unwrap().example.context.competition,
            Some(AppearanceCompetition::League)
        );
    }
}
#[test]
fn scouting_s02() {
    let mut c = Division::prepare();
    Division::add_rival(&mut c, 6.6, true, Division::day());
    assert_eq!(Division::preferred(&c, Division::day()), Some(81));
}
#[test]
fn scouting_s03() {
    let mut c = Division::prepare();
    let day = Division::day();
    let summary =
        PlayerSummaryBuilder::one(&c, c.club(2).unwrap(), c.player(81).unwrap(), day).unwrap();
    let mut loan = summary.loan.unwrap();
    let seller = Arc::make_mut(&mut loan).authority.as_mut().unwrap();
    seller.country = 777;
    seller.code = "br".to_owned();
    c.transfer_market.loan_market.insert(81, loan);
    KeeperSearch::scan(&mut c, 81, day);
    assert_eq!(
        c.club(4)
            .unwrap()
            .transfer_plan
            .monitorings_for_player(81)
            .len(),
        1
    );
}
#[test]
fn scouting_s04() {
    let mut c = Division::country(Division::WINGER);
    Division::add_rival(&mut c, 7.4, false, Division::day());
    assert_eq!(Division::preferred(&c, Division::day()), Some(82));
    KeeperSearch::scan(&mut c, 81, Division::day());
    assert!(
        c.club(4)
            .unwrap()
            .transfer_plan
            .monitorings_for_player(81)
            .is_empty()
    );
}
#[test]
fn scouting_s05() {
    let c = Division::prepare();
    let day = Division::day();
    let mut s =
        PlayerSummaryBuilder::one(&c, c.club(2).unwrap(), c.player(81).unwrap(), day).unwrap();
    s.asking_wage = 10_000_000.0;
    s.parent_subsidy = 0.85;
    let suitor = Suitor::of(&c, c.club(4).unwrap(), day);
    let read = |terms: MoveTerms| {
        TransferMovePlausibility::read_at(&suitor, &s, terms.when_available(&s), 1.0)
    };
    assert_eq!(
        read(MoveTerms::purchase(true)).blocking_reason,
        Some(TransferPlausibilityReason::UnaffordableWages)
    );
    assert_eq!(
        read(MoveTerms::loan(true)).blocking_reason,
        Some(TransferPlausibilityReason::FutureEnquiry)
    );
    assert!(c.transfer_market.negotiations.is_empty());
}
#[test]
fn scouting_s06() {
    let mut c = Division::prepare();
    let day = Division::day();
    KeeperSearch::scan(&mut c, 81, day);
    let mut p = c
        .club_mut(2)
        .unwrap()
        .teams
        .main_mut()
        .unwrap()
        .players
        .take_player(&81)
        .unwrap();
    p.contract_loan = None;
    c.club_mut(1)
        .unwrap()
        .teams
        .main_mut()
        .unwrap()
        .players
        .add(p);
    KeeperSearch::review(&mut c, day + Duration::weeks(1));
    let rows = c.club(4).unwrap().transfer_plan.monitorings_for_player(81);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].last_observed, day);
    assert!(
        rows[0]
            .basis
            .as_ref()
            .unwrap()
            .evidence
            .as_ref()
            .unwrap()
            .example
            .is_loan
    );
}
#[test]
fn scouting_s07() {
    let mut c = Division::prepare();
    let day = Division::day();
    KeeperSearch::scan(&mut c, 81, day);
    let plan = &mut c.club_mut(4).unwrap().transfer_plan;
    assert!(!plan.monitorings_for_player(81).is_empty());
    plan.transfer_requests[1].status = TransferRequestStatus::Fulfilled;
    KeeperSearch::review(&mut c, day + Duration::weeks(1));
    let plan = &c.club(4).unwrap().transfer_plan;
    assert!(plan.monitorings_for_player(81).is_empty());
    assert_eq!(
        plan.scouting_assignments[1].observations[0].last_observed,
        day
    );
}
#[test]
fn scouting_s08() {
    let mut c = Division::country(Division::WINGER);
    Division::visit(&mut c, Division::day(), 90, 8.3, 5300);
    let row = Division::observed(&c);
    assert_eq!(row.first_hand_minutes(), 90);
    let game = &row.fixtures[0].evidence.example;
    assert_eq!(
        (game.context.team_id, game.context.opponent_team_id),
        (Some(20), Some(30))
    );
    assert!(game.is_loan && game.performance.unwrap().progressive_carries > 0);
    let file = c.club(4).unwrap().transfer_plan.monitorings_for_player(81)[0];
    let basis = file.basis.as_ref().unwrap();
    assert!(basis.attended && basis.question.is_some());
}
#[test]
fn scouting_s09() {
    let mut c = Division::country(Shirt::Goalkeeper);
    Division::visit(&mut c, Division::day(), 90, 8.2, 7700);
    let plan = &c.club(4).unwrap().transfer_plan;
    assert!(plan.scouting_assignments[0].observations.is_empty());
    let row = Division::observed(&c);
    assert_eq!(
        row.fixtures[0]
            .evidence
            .example
            .performance
            .unwrap()
            .aerial_duels
            .unwrap()
            .wins,
        7
    );
    assert!(plan.shortlists.is_empty());
    assert!(!plan.monitorings_for_player(81).is_empty());
}
#[test]
fn scouting_s10() {
    let mut c = Division::country(Shirt::DefenderCenter);
    Division::visit(&mut c, Division::day(), 90, 7.7, 4800);
    let row = Division::observed(&c);
    let line = row.fixtures[0].evidence.example.performance.unwrap();
    assert_eq!((line.goals, line.assists), (0, 0));
    assert!(line.recoveries > 0 && line.blocks > 0 && !row.passed);
}
#[test]
fn scouting_s11() {
    let read = |minutes| {
        let mut c = Division::country(Division::WINGER);
        Division::visit(&mut c, Division::day(), minutes, 8.5, 5000);
        let row = Division::observed(&c);
        assert!(!row.passed);
        row.confidence
    };
    assert!(read(9) < read(90));
}
#[test]
fn scouting_s12() {
    let read = |opposition| {
        let mut c = Division::country(Division::WINGER);
        for n in 0..2 {
            Division::visit(
                &mut c,
                Division::day() + Duration::weeks(n),
                90,
                8.0,
                opposition,
            );
        }
        Division::observed(&c).confidence
    };
    assert!(read(8100) > read(4100));
}
#[test]
fn scouting_s13() {
    let mut c = Division::country(Division::WINGER);
    Division::visit(&mut c, Division::day(), 90, 8.6, 6500);
    let before = Division::observed(&c).assessed_ability;
    Division::visit(&mut c, Division::day() + Duration::weeks(1), 90, 4.7, 6500);
    let after = Division::observed(&c);
    assert_eq!(after.fixtures.len(), 2);
    assert!(after.assessed_ability < before);
}

#[test]
fn scouting_s14() {
    let mut c = Division::country(Division::WINGER);
    Division::visit(&mut c, Division::day(), 0, 8.5, 5000);
    let plan = &c.club(4).unwrap().transfer_plan;
    assert_eq!(
        plan.scout_match_assignments[0].last_attended,
        Some(Division::day())
    );
    assert!(plan.scouting_assignments[1].observations.is_empty());
    assert!(c.scout_visits.iter().next().is_none());
}
#[test]
fn scouting_s15() {
    let mut c = Division::prepare();
    let day = Division::day();
    ScoutingPass::process_match_scouting(&mut c, day);
    KeeperSearch::scan(&mut c, 81, day);
    assert_eq!(Division::observed(&c).first_hand_minutes(), 0);
    let plan = &c.club(4).unwrap().transfer_plan;
    assert!(plan.scout_match_assignments[0].last_attended.is_none());
    assert!(
        !plan.monitorings_for_player(81)[0]
            .basis
            .as_ref()
            .unwrap()
            .attended
    );
}
#[test]
fn scouting_s16() {
    let mut c = Division::country(Division::WINGER);
    let day = Division::day();
    let buyer = c.club_mut(4).unwrap();
    Division::job(buyer, 3, Division::WINGER);
    let plan = &mut buyer.transfer_plan;
    plan.transfer_requests[2].duty = TacticalDuty::Support;
    plan.scouting_assignments[2].duty = TacticalDuty::Support;
    plan.scout_match_assignments.push(ScoutMatchAssignment {
        scout_staff_id: Division::SCOUT,
        target_club_id: 2,
        target_team_id: 20,
        linked_assignment_ids: vec![2, 3],
        last_attended: None,
    });
    Division::game(&mut c, day, 90, 8.2, 5000);
    let staged = ScoutingPass::observe_matches(&c, day);
    assert_eq!(staged.staff_events.len(), 1);
    assert_eq!(staged.press_visits.len(), 1);
    ScoutingPass::apply_match_scouting(&mut c, day, staged);
    ScoutingPass::process_match_scouting(&mut c, day);
    let plan = &c.club(4).unwrap().transfer_plan;
    assert_eq!(plan.appearance_interest[&81].len(), 1);
    for job in &plan.scouting_assignments[1..] {
        assert_eq!(job.observations.len(), 1);
        assert_eq!(job.observations[0].first_hand_minutes(), 90);
    }
}
#[test]
fn scouting_s17() {
    let mut c = Division::country(Division::WINGER);
    c.player_mut(81).unwrap().contract.as_mut().unwrap().salary = 85_000_000;
    Division::visit(&mut c, Division::day(), 90, 8.6, 6500);
    assert!(Division::observed(&c).passed);
    let plan = &c.club(4).unwrap().transfer_plan;
    assert!(plan.monitorings_for_player(81).is_empty() && plan.shortlists.is_empty());
}
#[test]
fn scouting_s18() {
    let mut c = Division::prepare();
    let day = Division::day();
    Division::add_rival(&mut c, 0.0, false, day);
    let star = c.player_mut(82).unwrap();
    star.player_attributes.world_reputation = 6900;
    star.contract.as_mut().unwrap().salary = 160_000;
    assert_eq!(Division::preferred(&c, day), Some(81));
    let summary =
        PlayerSummaryBuilder::one(&c, c.club(2).unwrap(), c.player(81).unwrap(), day).unwrap();
    let suitor = Suitor::of(&c, c.club(4).unwrap(), day);
    let reading = TransferMovePlausibility::read_at(
        &suitor,
        &summary,
        MoveTerms::purchase(true).when_available(&summary),
        1.0,
    );
    assert_eq!(summary.seller_id(), Some(1));
    assert!(
        reading.reaches(PursuitAction::Shortlist.needs()),
        "{reading:?}"
    );
}
#[test]
fn scouting_s19() {
    let mut c = Division::prepare();
    let later = Division::day() + Duration::days(120);
    Division::add_rival(&mut c, 7.3, true, later);
    assert_eq!(Division::preferred(&c, later), Some(82));
    assert_eq!(
        c.player(81).unwrap().statistics.appearance_evidence().len(),
        6
    );
}
#[test]
fn scouting_s20() {
    let mut c = Division::country(Division::WINGER);
    Division::visit(&mut c, Division::day(), 20, 8.5, 5000);
    let plan = &c.club(4).unwrap().transfer_plan;
    assert_eq!(plan.monitorings_for_player(81).len(), 1);
    assert!(c.transfer_market.negotiations.is_empty());
    let player = c.player(81).unwrap();
    assert!(player.happiness.recent_events.is_empty());
    assert!(!player.move_is_agreed());
}

impl TestCountry {
    pub(crate) fn senior_loan_market(day: NaiveDate) -> Country {
        let shirt = Shirt::DefenderRight;
        let mut country = Division::country(shirt);
        country.transfer_market.transfer_window_open = true;
        let p = country.player_mut(Division::TARGET).unwrap();
        p.birth_date = TestDate::on(2001, 1, 1);
        p.contract.as_mut().unwrap().is_transfer_listed = true;
        p.skills = PlayerSkills::flat_for_ability(115);
        let second = p.contract_loan.take();
        let ended = TestDate::on(2026, 6, 30);
        p.contract_loan = Some(
            PlayerClubContract::new_loan(8_000, ended, 1, 10, 3)
                .starting_on(TestDate::on(2025, 8, 1)),
        );
        p.happiness.eligible_official_matches_since_join = 30;
        p.happiness.starts_since_join = 21;
        p.happiness.official_minutes_since_join = 1_900;
        p.close_loan_evidence(3, ended);
        p.begin_registration();
        p.contract_loan = second;
        p.begin_registration();
        p.happiness.eligible_official_matches_since_join = 10;
        p.happiness.starts_since_join = 8;
        p.happiness.official_minutes_since_join = 694;
        Division::games(p, day - Duration::weeks(6), 7.3);

        let buyer = country.club_mut(4).unwrap();
        let request = &mut buyer.transfer_plan.transfer_requests[1];
        request.reason = TransferNeedReason::FormationGap;
        request.preferred_age_max = 32;
        let job = &mut buyer.transfer_plan.scouting_assignments[1];
        job.horizon = request.horizon();
        job.reason = Some(request.reason.clone());
        job.preferred_age_max = 32;
        for i in (1..=4).rev() {
            Division::visit(&mut country, day - Duration::weeks(i), 90, 7.4, 5400);
        }
        let buyer = country.club_mut(4).unwrap();
        let job = &mut buyer.transfer_plan.scouting_assignments[1];
        let reading = job
            .observations
            .iter_mut()
            .find(|r| r.player_id == Division::TARGET)
            .expect("the third party must actually observe the full-back");
        assert!(reading.fixtures.len() >= 2 && reading.assessed_ability >= 65);
        reading.assessed_potential = 0;
        country
    }

    pub(crate) fn senior_loan_bids(country: &mut Country, day: NaiveDate) {
        let summaries = ScoutingPass::collect_player_pool(country, day, false);
        let index = WorldPoolIndex::build(&summaries);
        let pool = WorldPool::new(&summaries, &index);
        country.seek_post_loan_signings(pool, &MarketMap::default(), day);
    }

    pub(crate) fn rival_loan_bids(first: NaiveDate) -> (SimulatorData, u32) {
        use crate::transfers::{TransferListing, TransferListingType};
        let mut country = Division::country(Division::WINGER);
        country.transfer_market.transfer_window_open = true;
        country.transfer_market.add_listing(TransferListing::new(
            Division::TARGET,
            1,
            10,
            CurrencyValue::new(1_000_000.0, Currency::Usd),
            first,
            TransferListingType::Transfer,
        ));
        let player = country.player_mut(Division::TARGET).unwrap();
        player.contract.as_mut().unwrap().is_transfer_listed = true;
        player.skills = PlayerSkills::flat_for_ability(115);
        // A good, affordable spell, short of the level that prices both
        // buyers out of the market.
        Division::games(player, first - Duration::weeks(6), 7.3);
        {
            player.happiness.eligible_official_matches_since_join = 10;
            player.happiness.starts_since_join = 8;
            player.happiness.official_minutes_since_join = 694;
        }
        let host = country.club_mut(2).unwrap();
        host.finance.transfer_budget = Some(CurrencyValue::new(15_000_000.0, Currency::Usd));
        host.finance.wage_budget = Some(CurrencyValue::new(2_000_000.0, Currency::Usd));
        for month in 1..=12 {
            let mut closed = ClubFinancialBalance::new(10_000_000);
            closed.income = 3_000_000;
            host.finance
                .history
                .add(TestDate::on(2026, month, 1), closed);
        }
        {
            for i in (1..=4).rev() {
                Division::visit(&mut country, first - Duration::weeks(i), 90, 7.4, 5400);
            }
            assert!(Division::observed(&country).fixtures.len() >= 2);
        }
        let summaries = ScoutingPass::collect_player_pool(&country, first, false);
        let index = WorldPoolIndex::build(&summaries);
        let pool = WorldPool::new(&summaries, &index);
        country.seek_post_loan_signings(pool, &MarketMap::default(), first);
        assert_eq!(country.transfer_market.negotiations.len(), 2);
        let data = SimulatorData::new(
            first.and_hms_opt(9, 0, 0).unwrap(),
            vec![Continent::new(1, "Europe".into(), vec![country], vec![])],
            GlobalCompetitions::new(vec![]),
        );
        (data, Division::TARGET)
    }
}

#[test]
fn one_visit_goes_to_repeated_shot_stopping() {
    use crate::club::player::statistics::youth::tests::YouthRun;
    let date = Division::day();
    let mut c = Division::country(Shirt::Goalkeeper);
    let squad = &mut c.club_mut(2).unwrap().teams.main_mut().unwrap().players;
    squad.add(Division::player(82, Shirt::Goalkeeper, true));
    for p in &mut squad.players {
        for n in 0..21 {
            let mut row = YouthRun::game(date, n);
            row.position = Some(Shirt::Goalkeeper);
            let line = row.performance.as_mut().unwrap();
            line.group = Shirt::Goalkeeper.position_group();
            line.saves = [if p.id == 82 { 9 } else { 5 }, 10];
            line.goals = 0;
            line.assists = 0;
            p.friendly_statistics.add_appearance_evidence(row);
        }
    }
    assert_eq!(Division::preferred(&c, date), Some(82));
    for p in &mut c
        .club_mut(2)
        .unwrap()
        .teams
        .main_mut()
        .unwrap()
        .players
        .players
    {
        p.player_attributes.current_ability = if p.id == 82 { 1 } else { 199 };
        p.player_attributes.potential_ability = p.player_attributes.current_ability;
    }
    assert_eq!(Division::preferred(&c, date), Some(82));
}

struct AcademyWatch;
impl AcademyWatch {
    fn market(funded: bool) -> Country {
        use crate::club::player::statistics::youth::tests::YouthRun;
        let mut c = Division::country(Shirt::AttackingMidfielderCenter);
        c.club_mut(2)
            .unwrap()
            .teams
            .main_mut()
            .unwrap()
            .players
            .players = vec![YouthRun::player(Division::day())];
        let buyer = c.club_mut(4).unwrap();
        buyer.transfer_plan.initialized = true;
        if funded {
            use crate::club::board::SeasonTargets;
            buyer.board.season_targets = Some(SeasonTargets {
                wage_budget: 30_000_000,
                transfer_budget: 60_000_000,
                max_squad_size: 30,
                ..Default::default()
            });
            buyer.teams.main_mut().unwrap().players.add(
                TestPlayer::new(555)
                    .position(Shirt::DefenderLeft)
                    .contract_until(1_000_000, TestDate::on(2029, 6, 30))
                    .build(),
            );
            buyer.finance.wage_budget.as_mut().unwrap().amount = 30_000_000.0;
            buyer.finance.transfer_budget.as_mut().unwrap().amount = 60_000_000.0;
        } else {
            buyer.finance.transfer_budget.as_mut().unwrap().amount = 0.0;
        }
        c
    }

    fn review(c: &mut Country, date: NaiveDate) {
        use crate::transfers::scouting::watch::FormWatch;
        let pool = ScoutingPass::collect_player_pool(c, date, false);
        let index = WorldPoolIndex::build(&pool);
        FormWatch::scan_breakout_form(
            c,
            WorldPool::new(&pool, &index).foreign(c.id),
            &MarketMap::default(),
            date,
        );
        KeeperSearch::review(c, date);
    }
}

#[test]
fn a_single_four_goal_game_can_open_an_unconfirmed_file_once() {
    use crate::club::player::statistics::youth::tests::YouthRun;
    use crate::utils::random::engine::RandomEngine;
    let _seed = RandomEngine::hold_seed_for_test(17);
    let day = Division::day();
    let mut c = AcademyWatch::market(false);
    let p = c
        .club_mut(2)
        .unwrap()
        .teams
        .main_mut()
        .unwrap()
        .players
        .find_mut(71)
        .unwrap();
    p.friendly_statistics = Default::default();
    p.friendly_statistics
        .add_appearance_evidence(YouthRun::four_goals(day));
    for _ in 0..2 {
        AcademyWatch::review(&mut c, day);
    }
    let plan = &c.club(4).unwrap().transfer_plan;
    assert_eq!(plan.youth_lead(71).unwrap().observed, day);
    assert_eq!(plan.monitorings_for_player(71).len(), 1);
    assert!(c.transfer_market.negotiations.is_empty());
    AcademyWatch::review(&mut c, day + Duration::weeks(4));
    assert!(c.club(4).unwrap().transfer_plan.youth_lead(71).is_none());
}

#[test]
fn the_weekly_review_keeps_the_supported_route_only_while_the_job_exists() {
    use crate::utils::random::engine::RandomEngine;
    let _seed = RandomEngine::hold_seed_for_test(17);
    use crate::transfers::pipeline::InterestStage;
    let date = Division::day();
    for funded in [false, true] {
        let mut c = AcademyWatch::market(funded);
        for _ in 0..2 {
            AcademyWatch::review(&mut c, date);
        }
        let plan = &c.club(4).unwrap().transfer_plan;
        let lead = plan
            .youth_lead(71)
            .expect("one covered lead in a closed window");
        assert_eq!((lead.owner, lead.loan), (1, !funded));
        assert_eq!(plan.monitorings_for_player(71).len(), 1);
        assert_eq!(
            plan.appearance_interest[&71]
                .iter()
                .filter(|e| e.stage == InterestStage::Enquiry)
                .count(),
            usize::from(!funded)
        );
        assert!(c.transfer_market.negotiations.is_empty());
        c.club_mut(4)
            .unwrap()
            .transfer_plan
            .transfer_requests
            .clear();
        AcademyWatch::review(&mut c, date + Duration::weeks(1));
        assert!(
            c.club(4)
                .unwrap()
                .transfer_plan
                .monitorings_for_player(71)
                .is_empty()
        );
    }
}

#[test]
fn a_private_youth_file_does_not_invent_visits_or_public_interest() {
    let date = Division::day();
    let mut c = AcademyWatch::market(true);
    for days in [0, 0, 7] {
        AcademyWatch::review(&mut c, date + Duration::days(days));
    }
    let plan = &c.club(4).unwrap().transfer_plan;
    let row = plan.monitorings_for_player(71)[0];
    assert_eq!((row.matches_watched, row.training_or_data_checks), (0, 1));
    let basis = row.basis.as_ref().unwrap();
    assert_eq!(basis.date, date - Duration::days(10));
    assert_eq!(
        basis.evidence.as_ref().unwrap().example.context.team_id,
        Some(29)
    );
    assert!(!basis.attended && basis.question.is_some());
    let mut data = SimulatorData::new(
        date.and_hms_opt(9, 0, 0).unwrap(),
        vec![Continent::new(1, "Europe".into(), vec![c], vec![])],
        GlobalCompetitions::new(vec![]),
    );
    assert_eq!(data.player_monitoring_details(71).len(), 1);
    assert!(data.clubs_interested_in_player(71).is_empty());
    data.country_mut(1)
        .unwrap()
        .transfer_market
        .negotiations
        .insert(77, KeeperSearch::negotiation(71, 4, date));
    assert_eq!(data.clubs_interested_in_player(71).len(), 1);
    let c = data.country_mut(1).unwrap();
    c.transfer_market.negotiations.clear();
    AcademyWatch::review(c, date + Duration::weeks(27));
    assert!(data.player_monitoring_details(71).is_empty());
}

#[test]
fn the_foreign_watch_requires_both_reach_and_room() {
    use crate::transfers::ScoutingRegion;
    use crate::transfers::scouting::watch::FormWatch;
    let date = Division::day();
    for (covered, full) in [(true, false), (false, false), (true, true)] {
        let mut source = AcademyWatch::market(false);
        let mut buyer = source.clubs.pop().unwrap();
        let rep = buyer.teams.main().unwrap().reputation.overall_score();
        if full {
            for i in 0..FormWatch::breakout_watch_monitor_cap(rep) as u32 {
                buyer
                    .transfer_plan
                    .scout_monitoring
                    .push(ScoutPlayerMonitoring::new(
                        i,
                        304,
                        1000 + i,
                        ScoutMonitoringSource::StaffRecommendation,
                        date,
                    ));
            }
        }
        let mut country = TestCountry::new(3)
            .code("it")
            .league_reputation(4800)
            .clubs(vec![buyer])
            .build();
        let mut pool = ScoutingPass::collect_player_pool(&source, date, false);
        if !covered {
            pool[0].region = ScoutingRegion::from_country(5, "nz");
        }
        let index = WorldPoolIndex::build(&pool);
        FormWatch::scan_breakout_form(
            &mut country,
            WorldPool::new(&pool, &index).foreign(3),
            &MarketMap::default(),
            date,
        );
        assert_eq!(
            country
                .club(4)
                .unwrap()
                .transfer_plan
                .youth_lead(71)
                .is_some(),
            covered && !full
        );
    }
}
