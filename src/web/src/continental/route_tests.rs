use super::*;
use crate::champions_league::ChampionsLeagueRoutes;
use crate::conference_league::ConferenceLeagueRoutes;
use crate::europa_league::EuropaLeagueRoutes;
use crate::player::get::tests::ProfileFixture;
use core::continent::competitions::{ContinentalArchive, ContinentalMatch};

struct Standings;

impl Standings {
    fn draw<P: ContinentalProfile>(cup: &mut ContinentalLeague<P>, goals: u8) {
        cup.season_year = 2026;
        cup.current_stage = CompetitionStage::GroupStage;
        let mut table = GroupTable::new(&(1..=36).collect::<Vec<_>>());
        table.update(1, 2, goals, 0);
        cup.groups.push(table);
    }
}

#[test]
fn each_european_route_shows_its_own_standings_and_qualification_lines() {
    for (slug, router, goals) in [
        ("champions-league", ChampionsLeagueRoutes::router(), 1),
        ("europa-league", EuropaLeagueRoutes::router(), 2),
        ("conference-league", ConferenceLeagueRoutes::router(), 3),
    ] {
        let mut data = ProfileFixture::world(false);
        let cups = &mut data.continents[0].continental_competitions;
        Standings::draw(&mut cups.champions_league, 1);
        Standings::draw(&mut cups.europa_league, 2);
        Standings::draw(&mut cups.conference_league, 3);
        let html = ProfileFixture::get(data, router, format!("/en/{slug}"));
        assert_eq!(html.matches("<h3>League phase</h3>").count(), 1);
        assert_eq!(html.matches(r#"<td class="st-pos">"#).count(), 36);
        assert_eq!(html.matches(r#"class="zone-ucl""#).count(), 8);
        assert_eq!(html.matches(r#"class="zone-uel""#).count(), 16);
        assert!(html.contains("1–8 · Round of 16") && html.contains("9–24 · Playoffs"));
        assert!(html.contains(r#"href="/en/teams/spartak-moscow">Spartak Moscow</a>"#));
        assert!(!html.contains(r#"href="/en/teams/""#));
        assert!(html.contains(r#"title="Goals for">GF</th>"#));
        assert!(html.contains(r#"title="Goals against">GA</th>"#));
        assert!(html.contains(&format!(r#"<td class="st-gd">+{goals}</td>"#)));
        assert!(html.contains(&format!(r#"<td class="st-gd">-{goals}</td>"#)));
        assert!(html.contains(r#"<td class="st-pts">3</td>"#));
    }
}

#[test]
fn qualifying_combines_results_and_pending_matches_without_return_legs() {
    let mut data = ProfileFixture::world(false);
    let cup = &mut data.continents[0]
        .continental_competitions
        .conference_league;
    cup.start_qualifying(2026);
    let mut played = KnockoutTie::new(1, 2);
    played.record_leg1(2, 1);
    played.winner = Some(1);
    cup.previous_rounds
        .push((CompetitionStage::Qualifying, vec![played]));
    cup.matches.push(ContinentalMatch {
        home_team: 3,
        away_team: 4,
        date: data.date.date(),
        stage: CompetitionStage::Qualifying,
        match_id: String::new(),
        result: None,
    });
    let html = ProfileFixture::get(
        data,
        ConferenceLeagueRoutes::router(),
        "/ru/conference-league".into(),
    );
    assert_eq!(html.matches("<h3>Квалификация</h3>").count(), 1);
    assert!(html.contains(r#"href="/ru/teams/spartak-moscow""#));
    assert!(html.contains("2–1"));
    assert_eq!(html.matches(r#"<td class="ct-result">"#).count(), 2);
    assert_eq!(html.matches(r#"class="ct-winner""#).count(), 1);
    assert!(!html.contains("ct-leg") && !html.contains("Сумма"));
}

#[test]
fn archive_selects_the_requested_year_and_keeps_each_round_in_display_order() {
    let mut data = ProfileFixture::world(false);
    let cup = &mut data.continents[0].continental_competitions.champions_league;
    Standings::draw(cup, 3);
    let mut semi = KnockoutTie::new(1, 2);
    semi.record_leg1(2, 0);
    semi.record_leg2_with_shootout(3, 1, Some((4, 5)));
    let mut final_tie = KnockoutTie::new(1, 3);
    final_tie.record_leg1(1, 0);
    final_tie.winner = Some(1);
    cup.archive.push(ContinentalArchive {
        year: 2022,
        profile_version: 1,
        settled: true,
        final_date: data.date.date(),
        champion: 1,
        runner_up: 3,
        contributions: Default::default(),
        groups: vec![
            GroupTable::new(&[1, 2, 3, 4]),
            GroupTable::new(&[5, 6, 7, 8]),
        ],
        rounds: vec![
            (CompetitionStage::SemiFinals, vec![semi]),
            (CompetitionStage::Final, vec![final_tie]),
        ],
        matches: vec![],
    });
    let html = ProfileFixture::get(
        data,
        ChampionsLeagueRoutes::router(),
        "/en/champions-league?year=2022".into(),
    );
    assert!(html.contains(r#"class="fm-tab active" href="/en/champions-league?year=2022""#));
    assert!(html.contains("Group A") && html.contains("Group B"));
    assert!(!html.contains("League phase"));
    assert!(html.contains("href=\"#rounds\"") && html.contains(r#"id="rounds""#));
    let (finals, semis) = html.split_once(r#"<th class="ct-leg">1</th>"#).unwrap();
    assert!(finals.contains("<h3>Final</h3>") && finals.contains("1–0"));
    assert!(semis.contains("2–0") && semis.contains("1–3") && semis.contains("3–3"));
    assert!(semis.contains("Penalties 5–4"));
}
