use super::*;
use crate::club::player::statistics::{AppearanceCompetition, TestDisplay};
use crate::club::staff::perception::FootballObserver;
use crate::club::team::MatchHistoryItem;
use crate::competitions::global::GlobalCompetitions;
use crate::continent::Continent;
use crate::r#match::PlayerMatchEndStats;
use crate::r#match::TeamScore;
use crate::r#match::engine::result::player_stats::AerialDuels;
use crate::shared::{Currency, CurrencyValue};
use crate::transfers::MarketMap;
use crate::transfers::deal::negotiation::TransferNegotiation;
use crate::transfers::deal::offer::TransferOffer;
use crate::transfers::gate::build::Suitor;
use crate::transfers::gate::{MoveTerms, TransferMovePlausibility};
use crate::transfers::pipeline::{ScoutMatchAssignment, TransferNeedPriority, TransferNeedReason};
use crate::transfers::scouting::{
    CandidatePool, LeaguePerformanceLookup, ScoutingConfig, ScoutingPass,
};
use crate::transfers::scouting::{
    ScoutMonitoringSource, ScoutMonitoringStatus, ScoutPlayerMonitoring,
};
use crate::transfers::tests::kit::{TestClub, TestCountry, TestDate, TestPlayer};
use crate::transfers::view::world::{WorldPool, WorldPoolIndex};
use crate::world::SimulatorData;
use crate::{Club, Country, Player, PlayerSkills, PlayerStatusType, TeamType};
use chrono::{Duration, NaiveDate};
use std::iter::empty;
use std::sync::Arc;

struct KeeperSearch;

impl KeeperSearch {
    const GK: PlayerPositionType = PlayerPositionType::Goalkeeper;
    const ORDINARY: u32 = 91;
    const PROSPECT: u32 = 92;

    fn august() -> NaiveDate {
        TestDate::on(2026, 8, 1)
    }
    fn november() -> NaiveDate {
        TestDate::on(2026, 11, 18)
    }

    fn negotiation(id: u32, buyer: u32, day: NaiveDate) -> TransferNegotiation {
        TransferNegotiation::new(
            77,
            id,
            0,
            9,
            buyer,
            TransferOffer::new(CurrencyValue::new(10_000.0, Currency::Usd), buyer, day),
            day,
            0.5,
            0.1,
            18,
            12.0,
        )
    }

    fn appearance(p: &mut Player, day: NaiveDate, squad: TeamType, crosses: bool) {
        let mut line = PlayerMatchEndStats::neutral(Self::GK.position_group(), 90, 6.4);
        if crosses {
            // His claims stand out even on two difficult days as a shot stopper.
            line.shots_faced = 7;
            line.saves = 1;
            line.match_rating = 5.1;
            line.aerial_duels = Some(AerialDuels {
                attempts: 8,
                wins: 8,
            });
        }
        let id = day.to_string();
        TestDisplay::fixture(p, day, Self::GK, &line, squad, &id, 90, true);
        let mut row = p.statistics.appearance_evidence().last().unwrap().clone();
        let context = Arc::make_mut(&mut row.context);
        context.opponent_reputation = Some(if crosses { 9500 } else { 3500 });
        if squad == TeamType::Main {
            context.competition = Some(AppearanceCompetition::DomesticCup);
        }
        p.statistics.add_appearance_evidence(row);
    }

    fn keeper(id: u32) -> Player {
        let mut p = TestPlayer::new(id)
            .position(Self::GK)
            .on(Self::august())
            .age(18)
            .contract_until(9_000, TestDate::on(2028, 6, 30))
            .build();
        p.statuses.add(Self::august(), PlayerStatusType::Lst);
        Self::appearance(
            &mut p,
            Self::august(),
            TeamType::Second,
            id == Self::PROSPECT,
        );
        Self::appearance(
            &mut p,
            Self::november(),
            TeamType::Main,
            id == Self::PROSPECT,
        );
        p
    }

    fn buyer(id: u32, minimum: u8, reason: TransferNeedReason) -> Club {
        let mut club = TestClub::new(id)
            .reputation(if id == 3 { 3000 } else { 8000 })
            .balance(50_000_000)
            .build();
        club.transfer_plan.total_budget = 5_000_000.0;
        let request = TransferRequest::new(
            1,
            Self::GK,
            TransferNeedPriority::Important,
            reason.clone(),
            minimum,
            minimum + 6,
            2_000_000.0,
        );
        let mut assignment =
            ScoutingAssignment::new(1, 1, Some(100 + id), Self::GK, minimum, 16, 35, 2_000_000.0);
        assignment.reason = Some(reason);
        assignment.horizon = request.horizon();
        club.transfer_plan.transfer_requests.push(request);
        club.transfer_plan.scouting_assignments.push(assignment);
        club
    }

    fn country() -> Country {
        TestCountry::new(1)
            .league_reputation(6000)
            .clubs(vec![
                Self::buyer(1, 140, TransferNeedReason::QualityUpgrade),
                Self::buyer(2, 130, TransferNeedReason::QualityUpgrade),
                Self::buyer(3, 54, TransferNeedReason::DepthCover),
                Self::buyer(4, 140, TransferNeedReason::DevelopmentSigning),
                TestClub::new(9)
                    .reputation(6500)
                    .players(vec![
                        Self::keeper(Self::ORDINARY),
                        Self::keeper(Self::PROSPECT),
                    ])
                    .build(),
            ])
            .build()
    }
}

impl KeeperSearch {
    fn scan(country: &mut Country, player: u32, day: NaiveDate) {
        let summaries = ScoutingPass::collect_player_pool(country, day, false);
        let pool = CandidatePool::new(summaries.iter().filter(|s| s.player_id == player), empty());
        let mut config = ScoutingConfig::default();
        config.observation.daily_chance_base_pct = 100;
        let lookup = LeaguePerformanceLookup::build(country);
        let map = MarketMap::default();
        let staged: Vec<_> = country
            .clubs
            .iter()
            .map(|club| {
                ScoutingPass::scout_club_assignments(
                    country, club, &pool, &lookup, &config, day, &map,
                )
            })
            .collect();
        let wanted = staged
            .iter()
            .flat_map(|s| s.wanted_targets.iter().copied())
            .collect();
        ScoutingPass::apply_scouting_results(country, staged, wanted, day);
    }

    fn attend(country: &mut Country, id: u32, day: NaiveDate) {
        let fixture = day.to_string();
        country.clubs[4].teams.teams[0].match_history.add(
            MatchHistoryItem::new(
                day.and_hms_opt(12, 0, 0).unwrap(),
                99,
                (
                    TeamScore::new_with_score(90, 1),
                    TeamScore::new_with_score(99, 1),
                ),
            )
            .with_fixture(fixture.into(), 1, None)
            .with_starting_eleven(vec![(id, Self::GK)]),
        );
        for club in &mut country.clubs[..4] {
            club.transfer_plan
                .scout_match_assignments
                .push(ScoutMatchAssignment {
                    scout_staff_id: 200 + club.id,
                    target_team_id: 90,
                    target_club_id: 9,
                    linked_assignment_ids: vec![1],
                    last_attended: None,
                });
        }
        for _ in 0..2 {
            ScoutingPass::process_match_scouting(country, day);
        }
    }

    fn review(country: &mut Country, day: NaiveDate) {
        let summaries = ScoutingPass::collect_player_pool(country, day, false);
        let index = WorldPoolIndex::build(&summaries);
        ScoutingPass::review_files(
            country,
            WorldPool::new(&summaries, &index),
            &MarketMap::default(),
            day,
        );
    }
}

#[test]
fn keeper_search_records_checks_and_only_shows_clubs_with_a_job_for_him() {
    let mut country = KeeperSearch::country();
    let august = KeeperSearch::august();
    let ordinary = KeeperSearch::ORDINARY;
    let prospect = KeeperSearch::PROSPECT;
    KeeperSearch::scan(&mut country, ordinary, august);
    KeeperSearch::scan(&mut country, prospect, august);
    KeeperSearch::scan(&mut country, ordinary, TestDate::on(2026, 8, 2));
    let small = &country.clubs[2].transfer_plan;
    assert_eq!(
        small.monitorings_for_player(ordinary).len(),
        1,
        "affordable backup"
    );
    assert_eq!(small.monitorings_for_player(ordinary)[0].times_watched, 1);
    assert!(small.scouting_reports.is_empty());
    assert_eq!(
        country.clubs[3]
            .transfer_plan
            .monitorings_for_player(prospect)[0]
            .basis
            .as_ref()
            .unwrap()
            .question,
        Some("sc_watch_distribution")
    );
    let day = KeeperSearch::november();
    KeeperSearch::attend(&mut country, ordinary, day);
    for club in &country.clubs[..2] {
        let observation = club.transfer_plan.scouting_assignments[0]
            .observations
            .iter()
            .find(|o| o.player_id == ordinary)
            .unwrap();
        assert_eq!(
            (observation.first_hand_minutes(), observation.last_observed),
            (90, day)
        );
        assert_eq!(observation.fixtures.len(), 1);
        assert_eq!(observation.fixtures[0].scouts[0].0, 200 + club.id);
        assert_eq!(
            club.transfer_plan.scout_match_assignments[0].last_attended,
            Some(day)
        );
        assert!(
            club.transfer_plan
                .monitorings_for_player(ordinary)
                .is_empty()
        );
        assert!(club.transfer_plan.scouting_reports.is_empty());
        assert!(club.transfer_plan.shortlists.is_empty());
    }
    let visits = country.clubs[2]
        .transfer_plan
        .monitorings_for_player(ordinary);
    assert_eq!(visits.len(), 2);
    assert_eq!(visits.iter().map(|r| r.matches_watched).sum::<u16>(), 1);
    let firsthand = visits.iter().find(|r| r.matches_watched == 1).unwrap();
    assert_eq!(firsthand.times_watched, 1);
    assert!((firsthand.confidence - 1.0 / 3.0).abs() < 0.001);
    let basis = firsthand.basis.as_ref().unwrap();
    assert_eq!(
        (basis.observer, basis.question),
        (Some(203), Some("sc_watch_duty"))
    );
    assert_eq!(
        basis.evidence.as_ref().unwrap().example.context.date,
        Some(day)
    );
    KeeperSearch::review(&mut country, TestDate::on(2026, 11, 23));
    let mut data = SimulatorData::new(
        day.and_hms_opt(12, 0, 0).unwrap(),
        vec![Continent::new(1, "Europe".into(), vec![country], vec![])],
        GlobalCompetitions::new(vec![]),
    );
    let rows = data.player_monitoring_details(ordinary);
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().all(|r| r.club_id == 3 && r.status == "active"));
    for club in [1, 2, 3, 4] {
        let dashboard = data.club_scouting_dashboard(club);
        assert_eq!(
            dashboard
                .active_monitoring
                .iter()
                .filter(|r| r.player_id == ordinary)
                .count(),
            rows.iter().filter(|r| r.club_id == club).count()
        );
    }
    assert!(
        data.player_monitoring_details(prospect)
            .iter()
            .any(|r| r.club_id == 4)
    );
    assert!(data.clubs_interested_in_player(ordinary).is_empty());
    data.continents[0].countries[0]
        .transfer_market
        .negotiations
        .insert(77, KeeperSearch::negotiation(ordinary, 3, day));
    assert_eq!(
        data.clubs_interested_in_player(ordinary)
            .into_iter()
            .map(|(club, _, _)| club)
            .collect::<Vec<_>>(),
        vec![3]
    );
}

#[test]
fn a_first_desk_check_without_performances_stays_on_the_assignment() {
    let mut country = KeeperSearch::country();
    let id = KeeperSearch::ORDINARY;
    country.clubs[4].teams.teams[0]
        .players
        .find_mut(id)
        .unwrap()
        .statistics = Default::default();
    for day in [KeeperSearch::august(), TestDate::on(2026, 8, 2)] {
        KeeperSearch::scan(&mut country, id, day);
        for club in &country.clubs[..4] {
            let plan = &club.transfer_plan;
            let observation = plan.scouting_assignments[0]
                .observations
                .iter()
                .find(|o| o.player_id == id)
                .unwrap();
            assert_eq!(observation.observation_count, 1);
            assert_eq!(observation.last_observed, KeeperSearch::august());
            assert!(plan.monitorings_for_player(id).is_empty());
            assert!(plan.scouting_reports.is_empty() && plan.shortlists.is_empty());
        }
        assert!(country.transfer_market.negotiations.is_empty());
        assert!(
            !country.clubs[4].teams.teams[0]
                .players
                .find(id)
                .unwrap()
                .statuses
                .has(PlayerStatusType::Wnt)
        );
    }
    let plan = &mut country.clubs[0].transfer_plan;
    plan.scouting_assignments[0].completed = true;
    let mut next = plan.scouting_assignments[0].clone();
    next.id = 2;
    next.completed = false;
    next.observations.clear();
    plan.scouting_assignments.push(next);
    KeeperSearch::scan(&mut country, id, TestDate::on(2026, 8, 3));
    assert!(
        country.clubs[0].transfer_plan.scouting_assignments[1]
            .observations
            .is_empty()
    );
}

#[test]
fn weekly_review_reads_legacy_files_for_each_job_and_respects_actual_talks() {
    let mut country = KeeperSearch::country();
    let day = KeeperSearch::august();
    let id = KeeperSearch::ORDINARY;
    let plan = &mut country.clubs[2].transfer_plan;
    let mut second = plan.transfer_requests[0].clone();
    second.id = 2;
    second.min_ability = 150;
    plan.transfer_requests.push(second);
    for (row_id, request) in [(1, 1), (2, 2)] {
        let mut row = ScoutPlayerMonitoring::new(
            row_id,
            100 + row_id,
            id,
            ScoutMonitoringSource::TransferRequest,
            day,
        );
        row.transfer_request_id = Some(request);
        row.origin_assignment_id = (request == 1).then_some(1);
        row.record_observation(79, 79, 0.14, 0.9, 10_000.0, vec![], day, false);
        if request == 2 {
            row.status = ScoutMonitoringStatus::Negotiating;
        }
        plan.scout_monitoring.push(row);
    }
    let negotiation = KeeperSearch::negotiation(id, 3, day);
    country.transfer_market.negotiations.insert(77, negotiation);
    let monday = TestDate::on(2026, 8, 3);
    KeeperSearch::review(&mut country, monday);
    assert_eq!(
        country.clubs[2]
            .transfer_plan
            .monitorings_for_player(id)
            .len(),
        2
    );
    country.transfer_market.negotiations.remove(&77);
    for _ in 0..2 {
        KeeperSearch::review(&mut country, monday);
        let rows = country.clubs[2].transfer_plan.monitorings_for_player(id);
        assert_eq!(rows.len(), 1);
        assert_eq!(
            (rows[0].id, rows[0].times_watched, rows[0].last_observed),
            (1, 1, day)
        );
    }
}

#[test]
fn a_new_brief_or_new_football_can_reverse_a_pass_and_produce_a_report() {
    let mut country = KeeperSearch::country();
    let id = KeeperSearch::ORDINARY;
    let august = KeeperSearch::august();
    KeeperSearch::attend(&mut country, id, august);
    for club in &country.clubs[..2] {
        assert!(club.transfer_plan.monitorings_for_player(id).is_empty());
        assert!(club.transfer_plan.scouting_assignments[0].has_observation_for(id));
    }
    let tomorrow = TestDate::on(2026, 8, 2);
    let plan = &mut country.clubs[0].transfer_plan;
    plan.transfer_requests[0].min_ability = 60;
    plan.scouting_assignments[0].min_ability = 60;
    KeeperSearch::scan(&mut country, id, tomorrow);
    assert_eq!(
        country.clubs[0]
            .transfer_plan
            .monitorings_for_player(id)
            .len(),
        1
    );
    assert!(
        country.clubs[1]
            .transfer_plan
            .monitorings_for_player(id)
            .is_empty()
    );

    let later = TestDate::on(2027, 5, 1);
    let keeper = country.clubs[4].teams.teams[0]
        .players
        .find_mut(id)
        .unwrap();
    for week in 0..8 {
        let day = later - Duration::weeks(week);
        let mut line = PlayerMatchEndStats::neutral(KeeperSearch::GK.position_group(), 90, 9.0);
        line.saves = 9;
        line.shots_faced = 10;
        TestDisplay::fixture(
            keeper,
            day,
            KeeperSearch::GK,
            &line,
            TeamType::Main,
            &day.to_string(),
            90,
            true,
        );
        let mut evidence = keeper
            .statistics
            .appearance_evidence()
            .iter()
            .find(|e| e.context.date == Some(day))
            .unwrap()
            .clone();
        Arc::make_mut(&mut evidence.context).opponent_reputation = Some(9500);
        keeper.statistics.add_appearance_evidence(evidence);
    }
    country.clubs[1].finance.transfer_budget =
        Some(CurrencyValue::new(95_000_000.0, Currency::Usd));
    country.clubs[1].transfer_plan.scouting_assignments[0].max_budget = 85_000_000.0;
    country.clubs[1].transfer_plan.transfer_requests[0].budget_allocation = 85_000_000.0;
    let job = ScoutingJob::assigned(&country.clubs[1].transfer_plan.scouting_assignments[0]);
    let summary = ScoutingPass::collect_player_pool(&country, later, false);
    let player = summary.iter().find(|p| p.player_id == id).unwrap();
    let role = player.role(job.position, job.duty);
    assert_eq!(job.follow_up(role), FollowUp::Report, "{role:?}");
    let suitor = Suitor::of(&country, &country.clubs[1], later);
    let assessed = TransferMovePlausibility::read(
        &suitor,
        player,
        MoveTerms::purchase(true),
        &MarketMap::default(),
    );
    assert!(
        assessed.reaches(job.action().needs()),
        "{}",
        assessed.diagnostics.explain()
    );
    KeeperSearch::scan(&mut country, id, later);
    let plan = &country.clubs[1].transfer_plan;
    assert_eq!(plan.monitorings_for_player(id).len(), 1, "{role:?}");
    assert!(plan.scouting_reports.iter().any(|r| r.player_id == id));
}

#[test]
fn ordinary_reserve_and_cup_displays_have_different_buyers_than_an_evidenced_strength() {
    let mut country = KeeperSearch::country();
    for ability in [1, 199] {
        for player in country.clubs[4].teams.teams[0].players.iter_mut() {
            player.skills = PlayerSkills::flat_for_ability(ability);
            player.player_attributes.current_ability = ability;
            player.player_attributes.potential_ability = ability;
        }
        for date in [KeeperSearch::august(), KeeperSearch::november()] {
            for club in &country.clubs[..4] {
                let job = ScoutingJob::assigned(&club.transfer_plan.scouting_assignments[0]);
                for p in country.clubs[4].teams.teams[0].players.iter() {
                    let role = RoleAssessment::read(
                        p,
                        job.position,
                        job.duty,
                        FootballObserver::Public,
                        date,
                    );
                    assert_eq!(role.latest_match, Some(date));
                    let decision = job.follow_up(role);
                    let follows = club.id == 3 || (club.id == 4 && p.id == KeeperSearch::PROSPECT);
                    assert_eq!(
                        decision != FollowUp::Pass,
                        follows,
                        "{date} {} {}",
                        club.id,
                        p.id
                    );
                    if club.id == 4 && follows {
                        assert_eq!(decision, FollowUp::Watch("sc_watch_distribution"));
                    }
                }
            }
        }
    }
}

mod borrower;

#[test]
fn one_youth_game_can_prompt_a_single_private_loan_visit() {
    use crate::transfers::LoanOutReason;
    use crate::transfers::loan::LoanPipeline;
    let date = KeeperSearch::august();
    let mut c = KeeperSearch::country();
    let mut p = TestPlayer::new(495)
        .position(KeeperSearch::GK)
        .on(date)
        .age(18)
        .contract_until(9_000, TestDate::on(2030, 6, 30))
        .build();
    KeeperSearch::appearance(&mut p, date, TeamType::U18, false);
    let seller = c.club_mut(9).unwrap();
    seller.teams.teams[0].players.add(p);
    seller.on_pathway_loan_staged(495, LoanOutReason::NeedsGameTime, date);
    LoanPipeline::process_loan_out_listings(&mut c, date);
    let pool = ScoutingPass::collect_player_pool(&c, date, false);
    let target = pool.iter().find(|p| p.player_id == 495).unwrap();
    let buyer = c.club_mut(3).unwrap();
    let job = &mut buyer.transfer_plan.scouting_assignments[0];
    job.duty = target.placement.unwrap().duty;
    job.min_ability = 1;
    let lead = LoanLead::consider(buyer, target, date).unwrap();
    buyer.transfer_plan.loan_leads.push(lead);
    assert!(buyer.transfer_plan.known_player(495).is_none());
    KeeperSearch::scan(&mut c, 495, date);
    let visits = |c: &Country| {
        c.club(3).unwrap().transfer_plan.scouting_assignments[0]
            .observations
            .iter()
            .filter(|o| o.player_id == 495)
            .map(|o| o.observation_count)
            .sum::<u32>()
    };
    assert_eq!(visits(&c), 1);
    KeeperSearch::scan(&mut c, 495, date + Duration::days(1));
    assert_eq!(visits(&c), 1);
}
