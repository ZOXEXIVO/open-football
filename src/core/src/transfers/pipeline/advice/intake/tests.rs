use super::*;
use crate::PlayerPositionType;
use crate::club::staff::perception::{CoachProfile, FootballObserver};
use crate::r#match::squad::selection::TacticalDuty;
use crate::shared::{Currency, CurrencyValue};
use crate::transfers::gate::MoveTerms;
use crate::transfers::market::{TransferListing, TransferListingType};
use crate::transfers::pipeline::TransferNeedPriority;
use crate::transfers::pipeline::approach::ApproachPass;
use crate::transfers::pipeline::shortlist::ShortlistPass;
use crate::transfers::pipeline::{KnownPlayerMemory, PlayerSummary, StaffRecommendations};
use crate::transfers::scouting::recruitment::ScoutPlayerMonitoring;
use crate::transfers::tests::kit::{TestClub, TestCountry, TestDate, TestPlayer};
use crate::transfers::view::player::PlayerSummaryBuilder;
use crate::transfers::view::world::WorldPoolIndex;
use crate::utils::random::engine::RandomEngine;
use crate::{Player, PlayerClubContract, PlayerSquadStatus, PlayerStatusType, StaffStub};

pub(crate) struct Window {
    pub(crate) home: Country,
    pub(crate) seller: Country,
    pub(crate) foreign: bool,
}

impl Window {
    pub(crate) fn date() -> NaiveDate {
        TestDate::on(2026, 8, 3)
    }

    fn player(id: u32, position: PlayerPositionType, level: u8) -> Player {
        TestPlayer::new(id)
            .on(Self::date())
            .position(position)
            .ability(level)
            .fit()
            .skills_match_ability()
            .proven()
            .contract_until(30_000, TestDate::on(2029, 6, 30))
            .squad_status(PlayerSquadStatus::FirstTeamSquadRotation)
            .build()
    }

    pub(crate) fn market(stocked: bool, foreign: bool) -> Self {
        let pos = if foreign {
            PlayerPositionType::MidfielderCenter
        } else {
            PlayerPositionType::Goalkeeper
        };
        let mut squad = vec![Self::player(11, pos, if foreign { 86 } else { 147 })];
        if foreign {
            for id in 21..27 {
                squad.push(Self::player(id, pos, 86));
            }
        }
        if stocked {
            squad.push(Self::player(12, pos, 142));
            let mut loan = Self::player(13, pos, 128);
            loan.contract_loan = Some(PlayerClubContract::new_loan(
                30_000,
                TestDate::on(2027, 6, 30),
                99,
                990,
                1,
            ));
            squad.push(loan);
        }
        let mut buyer = TestClub::new(1)
            .reputation(if stocked { 8_500 } else { 4_000 })
            .balance(100_000_000)
            .players(squad)
            .build();
        let mut scout = StaffStub::build();
        scout.id = 501;
        scout.staff_attributes.knowledge.judging_player_ability = 18;
        scout.staff_attributes.knowledge.seed_country(2, 90);
        buyer.teams.main_mut().unwrap().staffs.staffs.push(scout);
        buyer.finance.wage_budget = Some(CurrencyValue::new(30_000_000.0, Currency::Usd));
        buyer.finance.transfer_budget = Some(CurrencyValue::new(60_000_000.0, Currency::Usd));
        let plan = &mut buyer.transfer_plan;
        plan.initialized = true;
        plan.total_budget = 60_000_000.0;
        plan.next_request_id = 70;
        if stocked {
            plan.transfer_requests.push(TransferRequest::new(
                65,
                pos,
                TransferNeedPriority::Important,
                TransferNeedReason::QualityUpgrade,
                143,
                150,
                8_000_000.0,
            ));
        }
        let mut players = Vec::new();
        for (id, level, fee) in [
            (81, if foreign { 113 } else { 119 }, 220_000.0),
            (82, 116, 93_000.0),
        ] {
            let mut target = Self::player(id, pos, level);
            target
                .statuses
                .add(Self::date() - Duration::days(60), PlayerStatusType::Lst);
            if foreign {
                target.contract.as_mut().unwrap().expiration = TestDate::on(2027, 3, 31);
                players.extend((90..95).map(|id| Self::player(id, pos, 125)));
            }
            players.push(target);
            plan.staff_recommendations.push(StaffRecommendation {
                player_id: id,
                recommender_staff_id: 501,
                source: RecommendationSource::ScoutNetwork,
                recommendation_type: RecommendationType::ReadyForStepUp,
                assessed_ability: level,
                assessed_potential: level,
                confidence: 0.68,
                estimated_fee: fee,
                date_recommended: Self::date(),
            });
            if foreign {
                break;
            }
        }
        let tip_ids: Vec<_> = plan
            .staff_recommendations
            .iter()
            .map(|r| (r.player_id, r.estimated_fee))
            .collect();
        let country = if foreign { 2 } else { 1 };
        let seller = TestClub::new(70)
            .location_country_id(country)
            .reputation(3_200)
            .players(players)
            .build();
        let mut seller = TestCountry::new(country)
            .code(if foreign { "es" } else { "it" })
            .league_reputation(3_500)
            .clubs(vec![seller])
            .build();
        let mut home = TestCountry::new(1)
            .code("it")
            .league_reputation(6_000)
            .clubs(vec![buyer])
            .build();
        for (id, fee) in tip_ids {
            let listing = TransferListing::new(
                id,
                70,
                seller.clubs[0].teams.main().unwrap().id,
                CurrencyValue::new(fee, Currency::Usd),
                Self::date(),
                TransferListingType::Transfer,
            );
            if foreign {
                seller.transfer_market.add_listing(listing);
            } else {
                home.transfer_market.add_listing(listing);
            }
        }
        if !foreign {
            home.clubs.append(&mut seller.clubs);
        }
        Self {
            home,
            seller,
            foreign,
        }
    }

    fn summaries(&self) -> Vec<PlayerSummary> {
        let (country, seller) = if self.foreign {
            (&self.seller, &self.seller.clubs[0])
        } else {
            (&self.home, &self.home.clubs[1])
        };
        seller
            .teams
            .main()
            .unwrap()
            .players
            .iter()
            .map(|p| PlayerSummaryBuilder::one(country, seller, p, Self::date()).unwrap())
            .collect()
    }

    pub(crate) fn intake(&mut self) {
        let rows = self.summaries();
        let idx = WorldPoolIndex::build(&rows);
        StaffRecommendations::process_staff_recommendations(
            &mut self.home,
            WorldPool::new(&rows, &idx),
            &MarketMap::default(),
            Self::date(),
        );
    }
}

#[test]
fn stocked_keeper_intake() {
    let mut fx = Window::market(true, false);
    fx.intake();
    let plan = &fx.home.clubs[0].transfer_plan;
    let rows: Vec<_> = plan
        .transfer_requests
        .iter()
        .map(|r| (r.id, r.min_ability, r.budget_allocation))
        .collect();
    let lists: Vec<_> = plan
        .shortlists
        .iter()
        .map(|s| (s.transfer_request_id, s.candidates[0].player_id))
        .collect();
    assert_eq!(rows, [(65, 143, 8_000_000.0)]);
    assert!(lists.is_empty());
}

#[test]
fn backup_and_foreign_upgrade_are_affordable_observed_and_approachable() {
    for foreign in [false, true] {
        let fx = Window::market(false, foreign);
        let club = &fx.home.clubs[0];
        for row in fx.summaries() {
            let gate = TransferMovePlausibility::read(
                &Suitor::of(&fx.home, club, Window::date()),
                &row,
                MoveTerms::purchase(true),
                &MarketMap::default(),
            );
            if row.player_id >= 90 {
                continue;
            }
            assert!(
                gate.reaches(PursuitAction::Negotiate.needs()),
                "{:?}",
                gate.blocking_reason
            );
            assert!(club.transfer_plan.available_budget() > row.estimated_value);
            assert!(row.experience.sample().unwrap().side_total.appearances >= 2);
            let profile =
                CoachProfile::from_staff(club.teams.main().unwrap().staffs.find(501).unwrap());
            let duty = TacticalDuty::for_shirt(row.position, None);
            let role = row
                .role(row.position, duty)
                .observed_by(FootballObserver::External(&profile), row.player_id);
            assert!(role.for_shirt().unwrap().confidence >= 0.3);
        }
    }
}

#[test]
fn the_buyer_sets_the_job_and_all_three_intake_paths_keep_the_observer() {
    for existing in [false, true] {
        let mut fx = Window::market(false, false);
        if existing {
            let mut r = TransferRequest::new(
                40,
                PlayerPositionType::Goalkeeper,
                TransferNeedPriority::Important,
                TransferNeedReason::DepthCover,
                94,
                105,
                3_000_000.0,
            );
            r.promised_status = PlayerSquadStatus::MainBackupPlayer;
            fx.home.clubs[0].transfer_plan.transfer_requests.push(r);
        }
        let second = fx.home.clubs[0]
            .transfer_plan
            .staff_recommendations
            .pop()
            .unwrap();
        fx.intake();
        fx.home.clubs[0]
            .transfer_plan
            .staff_recommendations
            .push(second);
        fx.intake();
        let plan = &fx.home.clubs[0].transfer_plan;
        assert_eq!(plan.transfer_requests.len(), 1);
        let r = &plan.transfer_requests[0];
        let floor = r.min_ability;
        let funded = r.budget_allocation;
        if existing {
            assert_eq!(floor, 94);
        }
        assert_eq!(r.reason, TransferNeedReason::DepthCover);
        let list = &plan.shortlists[0];
        assert_eq!(list.allocated_budget, funded);
        assert_eq!(list.candidates.len(), 2);
        let scores: Vec<_> = list
            .candidates
            .iter()
            .map(|c| {
                let b = c.basis.as_ref().unwrap();
                assert_eq!(b.duty, r.duty);
                assert_eq!(b.reason.as_ref(), Some(&r.reason));
                assert_eq!(b.observer, Some(501));
                assert!(b.date < Window::date());
                let advice = b.advice.as_ref().unwrap();
                assert_eq!(advice.origin.source, RecommendationSource::ScoutNetwork);
                assert_eq!(advice.origin.filed, Window::date());
                assert!(b.evidence.as_ref().unwrap().side_total.minutes.unwrap() >= 180);
                (c.player_id, c.score)
            })
            .collect();
        let p = fx.home.clubs[1]
            .teams
            .main_mut()
            .unwrap()
            .players
            .find_mut(81)
            .unwrap();
        p.player_attributes.current_ability = 1;
        p.player_attributes.potential_ability = 200;
        let rec = &mut fx.home.clubs[0].transfer_plan.staff_recommendations[0];
        rec.assessed_ability = 42;
        rec.estimated_fee /= 2.0;
        fx.intake();
        let plan = &fx.home.clubs[0].transfer_plan;
        assert_eq!(
            (
                plan.transfer_requests[0].min_ability,
                plan.transfer_requests[0].budget_allocation
            ),
            (floor, funded)
        );
        assert_eq!(
            plan.shortlists[0]
                .candidates
                .iter()
                .map(|c| (c.player_id, c.score))
                .collect::<Vec<_>>(),
            scores
        );
    }
    let mut fx = Window::market(false, true);
    fx.intake();
    let r = &fx.home.clubs[0].transfer_plan.transfer_requests[0];
    assert_eq!(r.reason, TransferNeedReason::QualityUpgrade);
    assert!(r.incumbent.is_some());
}

#[test]
fn one_match_prompts_a_question_and_independent_matches_answer_it() {
    use crate::club::player::statistics::TestDisplay;
    use crate::transfers::pipeline::ScoutingAssignment;
    let mut fx = Window::market(false, false);
    let date = Window::date();
    let pos = PlayerPositionType::Goalkeeper;
    let plan = &mut fx.home.clubs[0].transfer_plan;
    plan.staff_recommendations.truncate(1);
    let mut r = TransferRequest::new(
        12,
        pos,
        TransferNeedPriority::Important,
        TransferNeedReason::DepthCover,
        92,
        100,
        4_000_000.0,
    );
    r.promised_status = PlayerSquadStatus::MainBackupPlayer;
    plan.transfer_requests.push(r);
    plan.scouting_assignments.push(ScoutingAssignment::new(
        5,
        12,
        Some(501),
        pos,
        92,
        20,
        32,
        4_000_000.0,
    ));
    let p = fx.home.clubs[1]
        .teams
        .main_mut()
        .unwrap()
        .players
        .find_mut(81)
        .unwrap();
    p.statistics = Default::default();
    TestDisplay::record(p, date - Duration::days(7), pos, 8.5);
    fx.intake();
    let plan = &fx.home.clubs[0].transfer_plan;
    assert!(plan.shortlists.is_empty());
    assert_eq!(plan.scout_match_assignments.len(), 1);
    let row = &plan.scout_monitoring[0];
    let evidence = (row.times_watched, row.matches_watched, row.confidence);
    assert!(row.basis.as_ref().unwrap().question.is_some());
    assert!(row.role_fit < 1.0);
    fx.intake();
    let row = &fx.home.clubs[0].transfer_plan.scout_monitoring[0];
    assert_eq!(
        evidence,
        (row.times_watched, row.matches_watched, row.confidence)
    );
    let p = fx.home.clubs[1]
        .teams
        .main_mut()
        .unwrap()
        .players
        .find_mut(81)
        .unwrap();
    for days in [5, 3, 1] {
        TestDisplay::record(p, date - Duration::days(days), pos, 8.2);
    }
    fx.intake();
    let basis = fx.home.clubs[0].transfer_plan.shortlists[0].candidates[0]
        .basis
        .as_ref()
        .unwrap();
    assert_eq!(basis.observer, Some(501));
    assert!(basis.confidence > evidence.2);
    assert!(basis.question.is_none());
}

#[test]
fn alternatives_share_the_last_slot_and_budget_independently_of_intake_order() {
    let run = |reverse: bool| {
        let mut fx = Window::market(false, false);
        let plan = &mut fx.home.clubs[0].transfer_plan;
        for id in 1..8 {
            plan.transfer_requests.push(TransferRequest::new(
                id,
                PlayerPositionType::Striker,
                TransferNeedPriority::Important,
                TransferNeedReason::Replacement,
                100,
                120,
                8_000_000.0,
            ));
        }
        let first = reverse.then(|| plan.staff_recommendations.remove(0));
        fx.intake();
        fx.home.clubs[0]
            .transfer_plan
            .staff_recommendations
            .extend(first);
        fx.intake();
        fx.intake();
        let plan = &fx.home.clubs[0].transfer_plan;
        assert_eq!(plan.transfer_requests.len(), 8);
        assert!(
            plan.transfer_requests
                .iter()
                .map(|r| r.budget_allocation)
                .sum::<f64>()
                <= plan.total_budget
        );
        assert_eq!(plan.shortlists.len(), 1);
        assert_eq!(plan.scout_monitoring.len(), 2);
        plan.shortlists[0]
            .candidates
            .iter()
            .map(|c| c.player_id)
            .collect::<Vec<_>>()
    };
    assert_eq!(run(false), vec![81, 82]);
    assert_eq!(run(true), run(false));
}

#[test]
fn the_board_and_approach_require_the_named_players_supported_role() {
    let date = Window::date();
    for foreign in [false, true] {
        let mut fx = Window::market(false, foreign);
        fx.intake();
        let buyer = &mut fx.home.clubs[0];
        let plan = &mut buyer.transfer_plan;
        let r = &mut plan.transfer_requests[0];
        let id = plan.shortlists[0].candidates[0].player_id;
        r.named_target = Some(999);
        r.board_approved = Some(true);
        assert!(!AdviceReport::approved(
            &fx.home,
            &fx.home.clubs[0],
            &fx.home.clubs[0].transfer_plan.transfer_requests[0],
            id,
            date
        ));
        let plan = &mut fx.home.clubs[0].transfer_plan;
        let candidate = &mut plan.shortlists[0].candidates[0];
        candidate.score = 100.0;
        candidate.basis = None;
        ShortlistPass::evaluate_board_approvals(&mut fx.home, date);
        let plan = &fx.home.clubs[0].transfer_plan;
        let r = &plan.transfer_requests[0];
        assert!(!AdviceReport::approved(
            &fx.home,
            &fx.home.clubs[0],
            r,
            id,
            date
        ));
        assert_ne!(r.board_approved, Some(true));
    }
}

#[test]
fn unsigned_legacy_envelopes_are_replaced_once_and_completed_requests_survive() {
    let mut fx = Window::market(false, false);
    let date = Window::date();
    let observed = fx
        .summaries()
        .into_iter()
        .find(|r| r.player_id == 82)
        .unwrap()
        .experience
        .sample()
        .cloned()
        .unwrap();
    let plan = &mut fx.home.clubs[0].transfer_plan;
    for (id, player) in [(31, 81), (32, 82), (33, 83)] {
        let mut r = TransferRequest::new(
            id,
            PlayerPositionType::Goalkeeper,
            TransferNeedPriority::Optional,
            TransferNeedReason::StaffRecommendation,
            114,
            119,
            1_000_000.0,
        );
        r.named_target = Some(player);
        r.board_approved = Some(true);
        r.status = if id == 33 {
            TransferRequestStatus::Fulfilled
        } else {
            TransferRequestStatus::Shortlisted
        };
        plan.transfer_requests.push(r);
    }
    let old = date - Duration::days(35);
    for rec in &mut plan.staff_recommendations {
        rec.date_recommended = old;
    }
    let expired = plan.staff_recommendations.pop().unwrap();
    let mut file = ScoutPlayerMonitoring::new(
        1,
        expired.recommender_staff_id,
        expired.player_id,
        ScoutMonitoringSource::StaffRecommendation,
        old,
    );
    file.appearance_at_discovery = Some((date, observed));
    file.estimated_value = expired.estimated_fee;
    file.last_observed = date;
    plan.scout_monitoring.push(file);
    plan.reserved = 30_000.0;
    for _ in 0..2 {
        ShortlistPass::evaluate_board_approvals(&mut fx.home, date);
        let plan = &fx.home.clubs[0].transfer_plan;
        assert_eq!(plan.transfer_requests.len(), 4);
        for r in &plan.transfer_requests[..2] {
            assert_eq!(r.status, TransferRequestStatus::Abandoned);
            assert_eq!(r.budget_allocation, 0.0);
            assert_ne!(r.board_approved, Some(true));
        }
        let signed = &plan.transfer_requests[2];
        assert_eq!(
            (signed.named_target, signed.board_approved),
            (Some(83), Some(true))
        );
        assert_eq!(signed.status, TransferRequestStatus::Fulfilled);
        assert_eq!(plan.reserved, 30_000.0);
        assert_eq!(plan.shortlists[0].candidates.len(), 2);
        for c in &plan.shortlists[0].candidates {
            let b = c.basis.as_ref().unwrap();
            assert!(b.evidence.is_some());
            assert_eq!(
                b.advice.as_ref().unwrap().origin.filed,
                if c.player_id == 82 { date } else { old }
            );
        }
    }
}

#[test]
fn a_supervised_youth_shirt_and_senior_cover_can_be_funded_together() {
    use crate::club::player::statistics::TestDisplay;
    use crate::transfers::tests::kit::TestTeam;
    use crate::{StaffClubContract, StaffPosition, StaffStatus, TeamType};
    for prior in [0, 7] {
        let mut fx = Window::market(false, false);
        let date = Window::date();
        let mut youth = TestTeam::new(88)
            .club_id(1)
            .league_id(Some(9))
            .team_type(TeamType::U18)
            .build();
        let mut coach = StaffStub::build();
        coach.id = 510;
        coach.contract = Some(StaffClubContract::new(
            50_000,
            TestDate::on(2029, 6, 30),
            StaffPosition::YouthCoach,
            StaffStatus::Active,
        ));
        youth.staffs.staffs.push(coach);
        fx.home.clubs[0].teams.teams.push(youth);
        let target = fx.home.clubs[1]
            .teams
            .main_mut()
            .unwrap()
            .players
            .find_mut(82)
            .unwrap();
        target.birth_date = TestDate::birth_on(date, 17);
        TestDisplay::growing(target, date, 70, 116);
        let plan = &mut fx.home.clubs[0].transfer_plan;
        for id in 1..=prior {
            plan.transfer_requests.push(TransferRequest::new(
                id,
                PlayerPositionType::Striker,
                TransferNeedPriority::Important,
                TransferNeedReason::Replacement,
                100,
                120,
                8_000_000.0,
            ));
        }
        fx.intake();
        let plan = &fx.home.clubs[0].transfer_plan;
        if prior == 7 {
            assert_eq!(plan.transfer_requests.len(), 8);
            assert_eq!(plan.shortlists.len(), 1);
            assert!(
                plan.transfer_requests
                    .iter()
                    .map(|r| r.budget_allocation)
                    .sum::<f64>()
                    <= plan.total_budget
            );
            continue;
        }
        assert_eq!(plan.transfer_requests.len(), 2);
        assert!(
            plan.transfer_requests
                .iter()
                .any(|r| r.reason == TransferNeedReason::DepthCover)
        );
        assert!(
            plan.transfer_requests
                .iter()
                .any(|r| r.youth_team() == Some(88))
        );
    }
}

#[test]
fn an_overlapping_loan_or_a_changed_promise_requires_fresh_agreement() {
    let _seed = RandomEngine::hold_seed_for_test(17);
    let date = Window::date();
    let mut fx = Window::market(false, false);
    fx.intake();
    ShortlistPass::evaluate_board_approvals(&mut fx.home, date);
    fx.home.transfer_market.transfer_window_open = true;
    ApproachPass::initiate_negotiations(&mut fx.home, &MarketMap::default(), date);
    let (&id, talk) = fx.home.transfer_market.negotiations.iter().next().unwrap();
    let mut loan = talk.clone();
    assert!(AdviceReport::still_agreed(&fx.home, id, date));
    let r = &mut fx.home.clubs[0].transfer_plan.transfer_requests[0];
    let promise = r.promised_status.clone();
    r.promised_status = PlayerSquadStatus::FirstTeamRegular;
    assert!(!AdviceReport::still_agreed(&fx.home, id, date));
    fx.home.clubs[0].transfer_plan.transfer_requests[0].promised_status = promise;
    loan.player_id = 82;
    loan.id = id + 1;
    loan.is_loan = true;
    loan.current_offer.personal_terms.as_mut().unwrap().loan_end = Some(date + Duration::days(180));
    fx.home.transfer_market.negotiations.insert(loan.id, loan);
    assert!(!AdviceReport::still_agreed(&fx.home, id, date));
    fx.home
        .transfer_market
        .negotiations
        .get_mut(&(id + 1))
        .unwrap()
        .reject();
    assert!(AdviceReport::still_agreed(&fx.home, id, date));
    fx.home.clubs[0]
        .teams
        .main_mut()
        .unwrap()
        .players
        .add(Window::player(19, PlayerPositionType::Goalkeeper, 117));
    assert!(!AdviceReport::still_agreed(&fx.home, id, date));
}

#[test]
fn old_interest_and_an_approval_cannot_replace_a_missing_market_reading() {
    let date = Window::date();
    let mut fx = Window::market(false, true);
    let row = fx
        .summaries()
        .into_iter()
        .find(|r| r.player_id == 81)
        .unwrap();
    let plan = &mut fx.home.clubs[0].transfer_plan;
    plan.remember_known_player(KnownPlayerMemory {
        projection: None,
        evidence: row.experience.sample().cloned(),
        player_id: 81,
        last_known_club_id: row.club_id,
        last_known_country_id: row.country_id,
        position: row.position,
        position_group: row.position_group,
        age: row.age,
        assessed_ability: 113,
        assessed_potential: 125,
        confidence: 0.8,
        estimated_fee: 220_000.0,
        last_seen: date,
        official_appearances_seen: 8,
        friendly_appearances_seen: 0,
    });
    let mut legacy = TransferRequest::new(
        31,
        row.position,
        TransferNeedPriority::Optional,
        TransferNeedReason::StaffRecommendation,
        108,
        113,
        1_000_000.0,
    );
    legacy.named_target = Some(81);
    legacy.board_approved = Some(true);
    plan.transfer_requests.push(legacy);
    RecommendationIntake::run(
        &mut fx.home,
        WorldPool::empty(),
        &MarketMap::default(),
        date,
    );
    let plan = &fx.home.clubs[0].transfer_plan;
    assert_eq!(plan.transfer_requests.len(), 1);
    assert_eq!(
        plan.transfer_requests[0].status,
        TransferRequestStatus::Abandoned
    );
    assert!(plan.shortlists.is_empty());
    assert_eq!(plan.known_players.len(), 1);
    fx.intake();
    assert_eq!(
        fx.home.clubs[0].transfer_plan.shortlists[0].candidates[0].player_id,
        81
    );
}
