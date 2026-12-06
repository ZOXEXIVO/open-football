use database::{DatabaseGenerator, DatabaseLoader, WorldStart};
use simulator_core::context::NaiveDate;
use simulator_core::continent::competitions::{CompetitionStage, ContinentalMatch};
use simulator_core::r#match::squad::selection::observation::{
    SelectionObservation, SelectionObserver, SelectionPool,
};
use simulator_core::utils::random::engine::RandomEngine;
use simulator_core::{FootballSimulator, MatchRuntime, MatchTacticType, Tactics};
use std::sync::Arc;

struct OpeningObserver;

impl OpeningObserver {
    const PLAYER: u32 = 2_000_372_596;
    const CLUB: u32 = 1529;
}

impl SelectionObserver for OpeningObserver {
    fn selected(&self, pool: SelectionPool<'_>) -> u64 {
        if pool.team.club_id != Self::CLUB {
            return 0;
        }
        let origin = pool
            .context
            .origins
            .iter()
            .find(|r| r.player == Self::PLAYER)
            .and_then(|r| r.team);
        let offered = pool.offered.iter().any(|p| p.id == Self::PLAYER);
        let available = pool.available.iter().any(|p| p.id == Self::PLAYER);
        println!(
            "pool date={} team={} competition={:?} origin={origin:?} offered={offered} available={available}",
            pool.context.date, pool.team.name, pool.context.competition
        );
        if pool.team.id == Self::CLUB {
            let forwards: Vec<_> = pool
                .available
                .iter()
                .filter(|p| {
                    p.positions
                        .positions
                        .iter()
                        .any(|slot| slot.level >= 14 && slot.position.is_forward())
                })
                .map(|p| (p.id, p.full_name.display_last_name()))
                .collect();
            println!("available forward options {forwards:?}");
        }
        1
    }
}

#[tokio::test]
#[ignore = "shipped Spartak opening-window replay with the match stub"]
async fn spartak_opening_window() {
    let date = NaiveDate::from_ymd_opt(2026, 8, 1).unwrap();
    WorldStart::pin_generation_date(date).unwrap();
    RandomEngine::set_seed(17);
    MatchRuntime::set_recordings_mode(false);
    MatchRuntime::init_engine_pool(2);
    assert!(SelectionObservation::install(Arc::new(OpeningObserver)));
    let mut db = DatabaseLoader::load();
    let country = db.club_by_id(OpeningObserver::CLUB).unwrap().country_id;
    db.countries.retain(|c| c.id == country);
    let mut world = DatabaseGenerator::generate(&db);
    let (_, roster) = world
        .player_with_team(OpeningObserver::PLAYER)
        .expect("shipped Rykov");
    println!("seed=17 opening roster={}", roster.name);
    let club = world.club_mut(OpeningObserver::CLUB).unwrap();
    club.teams.main_mut().unwrap().tactics = Some(Tactics::new(MatchTacticType::T442));
    // Give the same roster a midweek continental tie regardless of the generated draw.
    let continent = world
        .continents
        .iter_mut()
        .find(|c| !c.countries.is_empty())
        .unwrap();
    continent
        .continental_competitions
        .europa_league
        .matches
        .push(ContinentalMatch {
            home_team: OpeningObserver::CLUB,
            away_team: 1520,
            date: NaiveDate::from_ymd_opt(2026, 8, 5).unwrap(),
            stage: CompetitionStage::GroupStage,
            match_id: String::new(),
            result: None,
        });
    let mut league = false;
    let mut continental = false;
    for _ in 0..15 {
        let day = world.date.date();
        let results = FootballSimulator::simulate(&mut world).await;
        assert_eq!(results.panicked_continents, 0);
        for game in &results.match_results {
            let Some(raw) = &game.details else { continue };
            for sheet in [&raw.left_team_players, &raw.right_team_players] {
                if sheet.selection.observation != 1 {
                    continue;
                }
                let id = OpeningObserver::PLAYER;
                let minutes = raw.player_stats.get(&id).map_or(0, |p| p.minutes_played);
                println!(
                    "sheet date={day} game={} team={} started={} bench={} used={} minutes={minutes}",
                    game.id,
                    sheet.team_id,
                    sheet.starter_slots.iter().any(|s| s.0 == id),
                    sheet.substitutes.contains(&id),
                    sheet.substitutes_used.contains(&id)
                );
                if sheet.team_id == OpeningObserver::CLUB
                    && let Some(fixture) = raw.fixture
                {
                    use simulator_core::r#match::CompetitionKind;
                    assert!(!sheet.starter_slots.iter().any(|s| s.0 == id));
                    assert!(
                        !sheet.substitutes.contains(&id),
                        "unexpected senior bench on {day}"
                    );
                    assert_eq!(minutes, 0);
                    league |= fixture.competition == CompetitionKind::League;
                    continental |= fixture.competition == CompetitionKind::Continental;
                }
            }
        }
        let (_, roster) = world.player_with_team(OpeningObserver::PLAYER).unwrap();
        println!("review day={day} roster={}", roster.name);
        assert_ne!(
            roster.team_type,
            simulator_core::TeamType::Main,
            "permanent promotion on {day}"
        );
    }
    assert!(
        league && continental,
        "league={league} continental={continental}"
    );
}
