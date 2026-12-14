use super::YouthCampaign;
use crate::club::player::statistics::{
    AppearanceCompetition, AppearanceContext, AppearanceEvidence, MatchPerformance,
    RecruitmentExperience,
};
use crate::r#match::PlayerMatchEndStats;
use crate::transfers::tests::kit::TestDate;
use crate::transfers::tests::kit::TestPlayer;
use crate::{Player, PlayerClubContract, PlayerPositionType, TeamInfo, TeamType};
use chrono::{Duration, NaiveDate};
use std::sync::Arc;

pub(crate) struct YouthRun;

impl YouthRun {
    pub(crate) fn game(date: NaiveDate, n: i64) -> AppearanceEvidence {
        let role = PlayerPositionType::AttackingMidfielderCenter;
        let mut line = PlayerMatchEndStats::neutral(role.position_group(), 90, 0.0);
        line.goals = match n {
            0 => 2,
            1..=16 => 1,
            21 => 3,
            _ => 0,
        };
        line.assists = u16::from(n == 17 || n == 18);
        AppearanceEvidence {
            context: Arc::new(AppearanceContext {
                fixture_id: Some(format!("youth-{n}").into()),
                date: Some(date - Duration::days((22 - n) * 5)),
                season: 2025,
                cup_edition: None,
                club_id: Some(2),
                national_side: None,
                team_id: Some(29),
                team_type: Some(TeamType::U19),
                side: TeamInfo {
                    name: "Borrower U19".into(),
                    slug: "borrower-u19".into(),
                    reputation: 2600,
                    league_name: "U19".into(),
                    league_slug: "u19".into(),
                },
                competition: Some(AppearanceCompetition::Friendly),
                competition_slug: if n == 21 { "exhibition" } else { "u19" }.into(),
                round: None,
                opponent_team_id: Some(44),
                opponent_reputation: Some(3800),
                league_reputation: Some(1200),
                standard: None,
            }),
            position: Some(role),
            performance: Some(MatchPerformance::from_line(&line)),
            appearances: u16::from(n != 22),
            starts: Some(u16::from(n < 19 || n == 21)),
            minutes: Some(match n {
                19 | 20 => 20,
                22 => 0,
                _ => 90,
            }),
            is_loan: true,
        }
    }

    pub(crate) fn player(date: NaiveDate) -> Player {
        let mut p = TestPlayer::new(71)
            .age(18)
            .on(date)
            .position(PlayerPositionType::AttackingMidfielderCenter)
            .contract_until(90_000, date + Duration::days(850))
            .build();
        p.contract_loan = Some(
            PlayerClubContract::new_loan(15_000, date + Duration::days(80), 1, 10, 2)
                .starting_on(date - Duration::days(160)),
        );
        let stats = &mut p.friendly_statistics;
        stats.played = 20;
        stats.played_subs = 2;
        stats.goals = 21;
        stats.assists = 2;
        for n in 0..=22 {
            stats.add_appearance_evidence(Self::game(date, n));
        }
        p
    }
}

#[test]
fn only_played_league_fixtures_count_on_loan() {
    let date = TestDate::today();
    let p = YouthRun::player(date);
    let games: Vec<_> = p
        .public_appearances(date)
        .filter(|r| r.appearances > 0 && r.context.youth_league(&r.context.competition_slug))
        .collect();
    assert_eq!(games.len(), 21);
    assert_eq!(games.iter().filter(|r| r.starts == Some(1)).count(), 19);
    assert_eq!(
        games
            .iter()
            .filter(|r| r.substitute_appearances() == Some(1))
            .count(),
        2
    );
    assert_eq!(
        games
            .iter()
            .map(|r| r.performance.unwrap().goals)
            .sum::<u16>(),
        18
    );
    assert_eq!(
        games
            .iter()
            .map(|r| r.performance.unwrap().assists)
            .sum::<u16>(),
        2
    );
    assert!(p.is_on_loan() && games.iter().all(|r| r.is_loan));
    assert_eq!(RecruitmentExperience::read(&p, date).appearances(), 0);
    assert_eq!(p.statistics.total_games(), 0);
}

#[test]
fn the_guest_fixture_survives_rollover_once_and_keeps_its_date() {
    let date = TestDate::today();
    let mut p = YouthRun::player(date);
    let mut guest = YouthRun::game(date, 22);
    guest.appearances = 1;
    guest.starts = Some(1);
    guest.minutes = Some(90);
    let c = Arc::make_mut(&mut guest.context);
    c.team_type = Some(TeamType::U18);
    c.team_id = Some(28);
    c.competition_slug = "u18".into();
    c.competition = Some(AppearanceCompetition::League);
    p.friendly_statistics.add_appearance_evidence(guest.clone());
    let mut unknown = YouthRun::game(date, 24);
    Arc::make_mut(&mut unknown.context).date = None;
    p.friendly_statistics.add_appearance_evidence(unknown);
    p.friendly_statistics
        .add_appearance_evidence(YouthRun::game(date, 23));
    let mut senior = guest.clone();
    let context = Arc::make_mut(&mut senior.context);
    context.team_type = Some(TeamType::Main);
    context.team_id = Some(20);
    context.date = Some(date + Duration::days(1));
    context.fixture_id = Some("debut".into());
    p.statistics.add_appearance_evidence(senior);
    let check = |p: &Player| {
        let campaign = YouthCampaign::read(p, date).unwrap();
        assert_eq!(campaign.total.appearances, 22);
        assert_eq!(campaign.total.minutes, Some(1840));
        assert_eq!((campaign.goals, campaign.assists), (18, 2));
        assert_eq!(campaign.average_rating, None);
        assert_eq!(campaign.observations.len(), 2);
        let sample = campaign.sample().unwrap();
        assert_eq!(sample.example.context.team_id, Some(28));
        assert_eq!(sample.example.context.date, Some(date));
        assert_eq!(sample.side_total.appearances, 1);
    };
    check(&p);
    p.statistics_history.record_friendly(
        2025,
        &guest.context.side,
        "u19".into(),
        p.friendly_statistics.clone(),
    );
    check(&p);
    p.friendly_statistics = Default::default();
    check(&p);
    assert_eq!(
        RecruitmentExperience::read(&p, date + Duration::days(1)).appearances(),
        1
    );
    assert_eq!(
        YouthCampaign::read(&p, date + Duration::days(1))
            .unwrap()
            .total
            .appearances,
        22
    );
    assert!(YouthCampaign::read(&p, date + Duration::days(186)).is_none());
}
