use super::*;
use crate::club::player::statistics::{RecruitmentObservation, TestDisplay};
use crate::competitions::global::GlobalCompetitions;
use crate::continent::Continent;
use crate::r#match::PlayerMatchEndStats;
use crate::transfers::pipeline::{TransferNeedPriority, TransferNeedReason, TransferRequest};
use crate::transfers::scouting::ScoutingPass;
use crate::transfers::scouting::brief::ScoutingJob;
use crate::transfers::scouting::recruitment::ScoutMonitoringSource;
use crate::transfers::tests::kit::{TestClub, TestCountry, TestDate, TestPlayer, TestTeam};
use crate::{StaffClubContract, StaffCollection, StaffPosition, StaffStatus, StaffStub, TeamType};
use chrono::Duration;

struct Network;
impl Network {
    const ROLE: PlayerPositionType = PlayerPositionType::MidfielderCenter;
    fn day() -> NaiveDate {
        TestDate::on(2026, 11, 16)
    }
    fn player(id: u32, side: TeamType, competition: AppearanceCompetition) -> Player {
        let day = Self::day();
        let mut p = TestPlayer::new(id)
            .position(Self::ROLE)
            .on(day)
            .age(18)
            .contract_until(24_000, TestDate::on(2029, 6, 30))
            .build();
        for n in 0..4 {
            let at = day - Duration::days(2 + 7 * n);
            let mut line = PlayerMatchEndStats::neutral(Self::ROLE.position_group(), 90, 8.0);
            line.passes_attempted = 50;
            line.passes_completed = 47;
            TestDisplay::fixture(
                &mut p,
                at,
                Self::ROLE,
                &line,
                side,
                &at.to_string(),
                10,
                true,
            );
            let mut row = p.statistics.appearance_evidence().last().unwrap().clone();
            let ctx = Arc::make_mut(&mut row.context);
            ctx.club_id = Some(1);
            ctx.league_reputation = Some(if side.is_youth() { 7500 } else { 3200 });
            ctx.competition = Some(competition);
            p.statistics.add_appearance_evidence(row);
        }
        p
    }
    fn club(id: u32) -> Club {
        let mut scout = StaffStub::build();
        scout.id = id * 100;
        scout.contract = Some(StaffClubContract::new(
            30_000,
            TestDate::on(2030, 7, 1),
            StaffPosition::Scout,
            StaffStatus::Active,
        ));
        let mut club = TestClub::new(id).reputation(5500).build();
        club.teams.main_mut().unwrap().staffs = StaffCollection::new(vec![scout]);
        club.transfer_plan
            .transfer_requests
            .push(TransferRequest::new(
                1,
                Self::ROLE,
                TransferNeedPriority::Important,
                TransferNeedReason::DevelopmentSigning,
                50,
                80,
                2_000_000.0,
            ));
        club
    }
    fn world(side: TeamType, competition: AppearanceCompetition) -> SimulatorData {
        let squad = TestTeam::new(10)
            .team_type(side)
            .club_id(1)
            .players(
                (81..=84)
                    .map(|id| Self::player(id, side, competition))
                    .collect(),
            )
            .build();
        let host = TestClub::new(1).teams(vec![squad]).build();
        let country = TestCountry::new(1)
            .league_reputation(5800)
            .clubs(vec![
                host,
                Self::club(2),
                Self::club(3),
                Self::club(4),
                Self::club(5),
                Self::club(6),
            ])
            .build();
        let distant = TestCountry::new(2).clubs(vec![Self::club(9)]).build();
        SimulatorData::new(
            Self::day().and_hms_opt(9, 0, 0).unwrap(),
            vec![Continent::new(
                1,
                "Europe".into(),
                vec![country, distant],
                vec![],
            )],
            GlobalCompetitions::new(vec![]),
        )
    }
    fn league() -> SimulatorData {
        Self::world(TeamType::Main, AppearanceCompetition::League)
    }
    fn report(data: &mut SimulatorData, club: u32, id: u32, age: i64) {
        let at = Self::day() - Duration::days(age);
        let p = data.player(id).unwrap();
        let evidence = RecruitmentObservation::from_fixture(p, &at.to_string(), 10, at).unwrap();
        let plan = &mut data.club_mut(club).unwrap().transfer_plan;
        let mut file = ScoutPlayerMonitoring::new(
            plan.scout_monitoring.len() as u32 + 1,
            club * 100,
            id,
            ScoutMonitoringSource::MatchStandout,
            at,
        );
        file.record_observation(124, 130, 0.5, 0.8, 50_000.0, vec![], at, true);
        file.appearance_at_discovery = Some((at, evidence));
        plan.scout_monitoring.push(file);
    }
    fn tips(data: &SimulatorData) -> &[ScoutTip] {
        &data.club(6).unwrap().transfer_plan.scout_tips
    }
    fn shortlist(data: &SimulatorData) -> (Option<u32>, u8, f32) {
        let day = Self::day();
        let plan = &data.club(6).unwrap().transfer_plan;
        let pool = ScoutingPass::collect_player_pool(data.country(1).unwrap(), day, false);
        let job = ScoutingJob::requested(&plan.transfer_requests[0]);
        let one = pool.iter().find(|p| p.player_id == 81).unwrap();
        let rating = one.role(job.position, job.duty).for_shirt().unwrap();
        let preferred = job.priority(plan, &pool.iter().collect::<Vec<_>>(), day);
        (
            preferred.map(|p| p.player_id),
            one.skill_ability,
            rating.confidence,
        )
    }
}
#[test]
fn scout_rumour_s21() {
    let mut data = Network::league();
    let day = Network::day();
    Network::report(&mut data, 2, 81, 2);
    assert_eq!(Network::shortlist(&data).0, None);
    data.share_scout_tips(day);
    let tip = &Network::tips(&data)[0];
    assert_eq!(
        (tip.player, tip.recipient, tip.accounts[0].scout),
        (81, 600, 200)
    );
    assert_eq!(tip.accounts[0].played, day - Duration::days(2));
    assert_eq!(Network::shortlist(&data).0, Some(81));
}
#[test]
fn scout_rumour_s22() {
    for (competition, expected) in [
        (AppearanceCompetition::League, 1),
        (AppearanceCompetition::Friendly, 0),
    ] {
        let mut data = Network::world(TeamType::U20, competition);
        Network::report(&mut data, 2, 81, 2);
        data.share_scout_tips(Network::day());
        assert_eq!(Network::tips(&data).len(), expected);
        if expected > 0 {
            let tip = &Network::tips(&data)[0];
            assert_eq!((tip.fielding_club, tip.position), (1, Network::ROLE));
        }
    }
}
#[test]
fn scout_rumour_s23() {
    let mut data = Network::league();
    let day = Network::day();
    Network::report(&mut data, 2, 81, 2);
    data.share_scout_tips(day);
    let initial = Network::tips(&data)[0].weight(day);
    let before = Network::shortlist(&data);
    for (club, age) in [(3, 9), (4, 16), (5, 23)] {
        Network::report(&mut data, club, 81, age);
    }
    data.share_scout_tips(day);
    let tip = &Network::tips(&data)[0];
    assert_eq!(tip.accounts.len(), 3);
    assert!(tip.weight(day) > initial && tip.weight(day) <= 17.5);
    assert_eq!(Network::shortlist(&data), before);
}
#[test]
fn scout_rumour_s24() {
    let mut data = Network::league();
    let day = Network::day();
    for club in [2, 3, 2] {
        Network::report(&mut data, club, 81, 2);
    }
    for _ in 0..2 {
        data.share_scout_tips(day);
    }
    assert_eq!(Network::tips(&data)[0].accounts.len(), 1);
    assert!(data.club(2).unwrap().transfer_plan.scout_tips.is_empty());
    assert_eq!(
        Network::tips(&data)[0].accounts[0].played,
        day - Duration::days(2)
    );
}
#[test]
fn scout_rumour_s25() {
    let mut data = Network::league();
    let day = Network::day();
    Network::report(&mut data, 2, 81, 2);
    data.share_scout_tips(day);
    let tip = &Network::tips(&data)[0];
    assert!(tip.weight(day) > tip.weight(day + Duration::weeks(3)));
    assert_eq!(tip.weight(day + Duration::weeks(7)), 0.0);
    let p = data.team_mut(10).unwrap().players.take_player(&81).unwrap();
    data.team_mut(40).unwrap().players.add(p);
    data.share_scout_tips(day + Duration::weeks(1));
    assert!(Network::tips(&data).is_empty());
    assert_eq!(
        data.club(2).unwrap().transfer_plan.scout_monitoring.len(),
        1
    );
}
#[test]
fn scout_rumour_s26() {
    let mut data = Network::league();
    data.club_mut(5)
        .unwrap()
        .transfer_plan
        .transfer_requests
        .clear();
    for id in 81..=84 {
        Network::report(&mut data, 2, id, 2);
    }
    data.share_scout_tips(Network::day());
    assert_eq!(Network::tips(&data).len(), 2);
    for id in [5, 9] {
        assert!(data.club(id).unwrap().transfer_plan.scout_tips.is_empty());
    }
    let plan = &data.club(6).unwrap().transfer_plan;
    assert!(plan.scout_monitoring.is_empty() && plan.appearance_interest.is_empty());
    assert!(plan.shortlists.is_empty() && plan.scout_match_assignments.is_empty());
    let p = data.player(81).unwrap();
    assert!(p.happiness.recent_events.is_empty() && !p.move_is_agreed());
}

#[test]
fn one_report_only_reaches_a_small_stable_circle() {
    let mut data = Network::league();
    let day = Network::day();
    Network::report(&mut data, 2, 81, 2);
    let home = data.country_mut(1).unwrap();
    home.clubs.extend((100..200).map(Network::club));
    let heard = |data: &SimulatorData| {
        let home = data.country(1).unwrap();
        let mut ids: Vec<_> = home
            .clubs
            .iter()
            .filter(|c| !c.transfer_plan.scout_tips.is_empty())
            .map(|c| c.id)
            .collect();
        ids.sort_unstable();
        ids
    };
    data.share_scout_tips(day);
    let before = heard(&data);
    assert_eq!(before.len(), 4);
    data.country_mut(1).unwrap().clubs[2..].reverse();
    data.share_scout_tips(day);
    assert_eq!(before, heard(&data));
    data.share_scout_tips(day + Duration::days(7));
    assert_eq!(before, heard(&data));
}
