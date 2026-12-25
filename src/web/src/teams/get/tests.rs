mod cards;

use super::*;
use crate::I18nManager;
use crate::shared::performance_fixture::PerformanceFixture;
use crate::teams::newspaper::enriched_tests::PressFixture;
use chrono::{Duration, NaiveDate};
use core::club::player::statistics::{AppearanceCompetition, CompetitionStatistics};
use core::league::Season;
use core::{GlobalCompetitions, PlayerClubContract, PlayerPositionType};
use std::sync::Arc;

struct SquadPage;

impl SquadPage {
    fn render(data: &SimulatorData, team_id: u32) -> String {
        Self::view(data, team_id, "en", SquadView::List)
    }

    fn view(data: &SimulatorData, team_id: u32, lang: &str, view: SquadView) -> String {
        let team = data.team(team_id).unwrap();
        TeamGetPage::template(
            data,
            team,
            I18nManager::new().for_lang(lang),
            &TeamGetRequest {
                lang: lang.into(),
                team_slug: team.slug.clone(),
            },
            view,
        )
        .unwrap()
        .render()
        .unwrap()
    }

    fn mixed_history(player: &mut Player, today: NaiveDate) {
        let mut cup = CompetitionStatistics {
            competition_slug: "europa-league".into(),
            ..Default::default()
        };
        for i in 0..10 {
            let senior = i >= 4;
            let europa = i >= 7;
            let date = today - Duration::days(10 - i);
            let mut sample = PerformanceFixture::player(17, "Guest", PlayerPositionType::Striker);
            PerformanceFixture::played(
                &mut sample,
                date,
                &format!("game-{i}"),
                if senior {
                    6.0 + (i - 4) as f32 * 0.2
                } else {
                    9.0
                },
            );
            let mut row = sample.statistics.appearance_evidence()[0].clone();
            let context = Arc::make_mut(&mut row.context);
            context.season = Season::from_date(date).start_year;
            context.team_id = Some(if senior { 10 } else { 20 });
            context.team_type = Some(if senior {
                TeamType::Main
            } else {
                TeamType::U19
            });
            if europa {
                context.competition_slug = cup.competition_slug.clone();
                context.competition = Some(AppearanceCompetition::ContinentalCup);
            }
            row.starts = Some(u16::from(i < 2));
            row.minutes = Some(if i == 9 {
                0
            } else if i < 2 {
                90
            } else {
                28
            });
            row.performance.as_mut().unwrap().goals = u16::from(i == 1) * 2;
            if europa {
                cup.statistics.add_appearance_evidence(row);
            } else {
                player.statistics.add_appearance_evidence(row);
            }
        }
        player.cup_statistics_by_competition.push(cup);
    }

    fn assert_cells(html: &str, apps: &str, goals: u16, rating: &str) {
        assert!(html.contains(&format!(r#"<td class="sq-games">{apps}</td>"#)));
        assert!(html.contains(&format!(r#"<td class="sq-goals">{goals}</td>"#)));
        assert!(html.contains(&format!(r#"<td class="sq-rating">{rating}</td>"#)));
    }
}

#[test]
fn rendered_squad_counts_the_fielding_side_before_and_after_a_move_and_on_loan() {
    let mut world = PressFixture::world(1);
    let country = &mut world.continents[0].countries[0];
    let mut feeder = country.clubs[1].teams.teams.remove(0);
    feeder.club_id = country.clubs[0].id;
    feeder.team_type = TeamType::U19;
    let mut player = country.clubs[0]
        .teams
        .main_mut()
        .unwrap()
        .players
        .take_player(&PressFixture::PLAYER)
        .unwrap();
    let date = world.date.date();
    SquadPage::mixed_history(&mut player, date);
    feeder.players.add(player);
    country.clubs[0].teams.teams.push(feeder);
    let mut world = SimulatorData::new(
        world.date,
        world.continents,
        GlobalCompetitions::new(Vec::new()),
    );
    SquadPage::assert_cells(&SquadPage::render(&world, 20), "2 (2)", 2, "9.00");
    let from = world.team(20).unwrap().history_info();
    let to = world.team(10).unwrap().history_info();
    let mut player = world
        .team_mut(20)
        .unwrap()
        .players
        .take_player(&PressFixture::PLAYER)
        .unwrap();
    player.on_intra_club_move(&from, &to, false, true, date);
    world.team_mut(10).unwrap().players.add(player);
    SquadPage::assert_cells(&SquadPage::render(&world, 10), "0 (5)", 0, "6.40");
    let mut player = world
        .team_mut(10)
        .unwrap()
        .players
        .take_player(&PressFixture::PLAYER)
        .unwrap();
    player.contract_loan = Some(PlayerClubContract::new_loan(
        30_000,
        date + Duration::days(90),
        1,
        10,
        3,
    ));
    let mut sample = PerformanceFixture::player(17, "Guest", PlayerPositionType::Striker);
    PerformanceFixture::played(&mut sample, date, "loan-start", 7.5);
    let mut record = sample.statistics.appearance_evidence()[0].clone();
    let ctx = Arc::make_mut(&mut record.context);
    ctx.team_id = Some(30);
    ctx.season = Season::from_date(date).start_year;
    player.statistics.add_appearance_evidence(record);
    world.team_mut(30).unwrap().players.add(player);
    SquadPage::assert_cells(&SquadPage::render(&world, 30), "1", 0, "7.50");
    SquadPage::assert_cells(&SquadPage::render(&world, 10), "1", 0, "7.50");
    let player = world
        .team_mut(30)
        .unwrap()
        .players
        .find_mut(PressFixture::PLAYER)
        .unwrap();
    player.statistics.played = 25;
    let html = SquadPage::render(&world, 30);
    assert!(html.contains("1<abbr"));
    assert!(html.contains("Some matches lack"));
}

#[test]
fn legacy_appearances_preserve_the_known_side_and_unknown_start_count() {
    let mut world = PressFixture::world(1);
    let date = world.date.date();
    let player = world.player_mut(PressFixture::PLAYER).unwrap();
    PerformanceFixture::played(player, date, "import", 7.5);
    let mut row = player.statistics.appearance_evidence()[0].clone();
    let ctx = Arc::make_mut(&mut row.context);
    ctx.season = Season::from_date(date).start_year;
    ctx.fixture_id = None;
    ctx.team_id = Some(10);
    ctx.date = None;
    row.appearances = 12;
    row.performance = None;
    row.starts = None;
    row.minutes = None;
    player.statistics = Default::default();
    player.statistics.played = 12;
    player.statistics.goals = 3;
    player.statistics.average_rating = 7.5;
    player.statistics.add_appearance_evidence(row);
    let html = SquadPage::render(&world, 10);
    assert!(html.contains("12<abbr"));
    assert!(html.contains(r#"<td class="sq-goals">3</td>"#));
    assert!(html.contains(r#"<td class="sq-rating">7.50</td>"#));
}
