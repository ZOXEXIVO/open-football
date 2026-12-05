use super::*;
use crate::Tactics;
use crate::club::player::statistics::TestDisplay;
use crate::club::staff::{CoachSquadPlan, PlanReading};
use crate::r#match::PlayerMatchEndStats;
use crate::r#match::squad::selection::TacticalDuty;
use crate::transfers::pipeline::{RecruitmentHorizon, TransferNeedReason};
use crate::transfers::tests::kit::{TestClub, TestCountry, TestDate, TestPlayer};
use crate::{
    MatchTacticType, PlayerPositionType, PlayerSkills, StaffClubContract, StaffStatus, StaffStub,
};

struct LeftBacks;

impl LeftBacks {
    const SHIRT: PlayerPositionType = PlayerPositionType::DefenderLeft;

    fn country() -> Country {
        let date = TestDate::today();
        let shape = Tactics::new(MatchTacticType::T442);
        let mut players: Vec<_> = shape
            .positions()
            .iter()
            .enumerate()
            .filter(|(_, s)| **s != Self::SHIRT)
            .map(|(i, slot)| {
                TestPlayer::new(100 + i as u32)
                    .position(*slot)
                    .ability(122)
                    .proven()
                    .build()
            })
            .collect();
        for id in [21, 22] {
            players.push(
                TestPlayer::new(id)
                    .position(Self::SHIRT)
                    .ability(115)
                    .age(20)
                    .contract_until(30_000, TestDate::on(2030, 6, 30))
                    .build(),
            );
        }
        let mut club = TestClub::new(1).players(players).build();
        let team = &mut club.teams.teams[0];
        team.tactics = Some(shape);
        let mut coach = StaffStub::build();
        coach.id = 50;
        coach.contract = Some(StaffClubContract::new(
            50_000,
            date + chrono::Duration::days(700),
            StaffPosition::Manager,
            StaffStatus::Active,
        ));
        team.staffs.staffs.push(coach);
        club.transfer_plan.initialized = true;
        let mut immediate = TransferRequest::new(
            1,
            Self::SHIRT,
            TransferNeedPriority::Important,
            TransferNeedReason::QualityUpgrade,
            91,
            111,
            800_000.0,
        );
        immediate.internal_cover = Some(21);
        immediate.duty = TacticalDuty::Defend;
        immediate.urgency = 0.8;
        let mut succession = TransferRequest::new(
            2,
            Self::SHIRT,
            TransferNeedPriority::Optional,
            TransferNeedReason::SuccessionPlanning,
            75,
            110,
            200_000.0,
        );
        succession.duty = TacticalDuty::Attack;
        succession.internal_cover = Some(21);
        club.transfer_plan
            .transfer_requests
            .extend([immediate, succession]);
        TestCountry::new(1).clubs(vec![club]).build()
    }

    fn play(country: &mut Country) {
        let date = TestDate::today();
        let team = &mut country.clubs[0].teams.teams[0];
        for week in 1..=12 {
            for id in [21, 22] {
                let mut line = PlayerMatchEndStats::neutral(Self::SHIRT.position_group(), 90, 7.0);
                if id == 21 {
                    line.tackles = 8;
                    line.interceptions = 5;
                } else {
                    line.crosses_attempted = 9;
                    line.crosses_completed = 8;
                    line.key_passes = 4;
                }
                TestDisplay::record_line(
                    team.players.find_mut(id).unwrap(),
                    date - chrono::Duration::weeks(week),
                    Self::SHIRT,
                    &line,
                );
            }
        }
    }

    fn ranking(country: &Country) -> [[u32; 2]; 2] {
        let date = TestDate::today();
        let pool = ScoutingPass::collect_player_pool(country, date, false);
        let club = &country.clubs[0];
        [TacticalDuty::Defend, TacticalDuty::Attack].map(|duty| {
            let score = |id| {
                let player = club.teams.teams[0].players.find(id).unwrap();
                let direct = PlayerSummaryBuilder::one(country, club, player, date).unwrap();
                let pooled = pool.iter().find(|p| p.player_id == id).unwrap();
                assert_eq!(
                    direct.role(Self::SHIRT, duty),
                    pooled.role(Self::SHIRT, duty)
                );
                assert_eq!(
                    (direct.estimated_value, direct.asking_wage),
                    (pooled.estimated_value, pooled.asking_wage)
                );
                direct.role(Self::SHIRT, duty).for_shirt().unwrap().level
            };
            if score(21) > score(22) {
                [21, 22]
            } else {
                [22, 21]
            }
        })
    }
}

#[test]
fn two_left_back_jobs_keep_their_own_budget_and_close_when_the_cover_earns_the_shirt() {
    let mut country = LeftBacks::country();
    let date = TestDate::today();
    let map = MarketMap::default();
    ScoutingPass::assign_scouts(&mut country, WorldPool::empty(), &map, date);
    let plan = &country.clubs[0].transfer_plan;
    let first = plan
        .scouting_assignments
        .iter()
        .find(|a| a.transfer_request_id == 1)
        .unwrap();
    assert_eq!(
        (first.duty, first.horizon, first.internal_cover),
        (
            TacticalDuty::Defend,
            RecruitmentHorizon::Immediate,
            Some(21)
        )
    );
    assert_eq!((first.max_budget, first.urgency), (800_000.0, 0.8));
    let other = plan
        .scouting_assignments
        .iter()
        .find(|a| a.transfer_request_id == 2)
        .unwrap();
    assert_eq!(
        (other.duty, other.horizon, other.max_budget),
        (
            TacticalDuty::Attack,
            RecruitmentHorizon::Development,
            200_000.0
        )
    );
    assert_eq!(other.reason, Some(TransferNeedReason::SuccessionPlanning));
    LeftBacks::play(&mut country);
    let team = &mut country.clubs[0].teams.teams[0];
    let player = team.players.find_mut(21).unwrap();
    TestDisplay::at_level(player, date, 155);
    let mut plan = CoachSquadPlan::new();
    plan.revise(&PlanReading::of(
        &team.players,
        team.tactics.as_ref().unwrap(),
        date,
    ));
    assert_eq!(plan.entry(21).unwrap().place, 0);
    team.staffs.head_coach_mut().unwrap().squad_plan = plan;
    ScoutingPass::assign_scouts(&mut country, WorldPool::empty(), &map, date);
    let plan = &country.clubs[0].transfer_plan;
    assert_eq!(
        plan.transfer_requests[0].status,
        TransferRequestStatus::Fulfilled
    );
    assert_ne!(
        plan.transfer_requests[1].status,
        TransferRequestStatus::Fulfilled
    );
    assert!(
        plan.scouting_assignments
            .iter()
            .find(|a| a.transfer_request_id == 1)
            .unwrap()
            .completed
    );
    assert!(
        !plan
            .scouting_assignments
            .iter()
            .find(|a| a.transfer_request_id == 2)
            .unwrap()
            .completed
    );
}

#[test]
fn the_two_public_left_backs_exchange_places_with_the_duty_and_survive_each_hidden_swap() {
    let mut country = LeftBacks::country();
    LeftBacks::play(&mut country);
    let expected = [[21, 22], [22, 21]];
    assert_eq!(LeftBacks::ranking(&country), expected);
    for edit in 0..3 {
        let mut alternate = country.clone();
        for id in [21, 22] {
            let player = alternate.clubs[0].teams.teams[0]
                .players
                .find_mut(id)
                .unwrap();
            let value = if id == 21 { 199 } else { 6 };
            match edit {
                0 => player.skills = PlayerSkills::flat_for_ability(value),
                1 => player.player_attributes.current_ability = value,
                _ => player.player_attributes.potential_ability = value,
            }
        }
        assert_eq!(LeftBacks::ranking(&alternate), expected);
    }
}
