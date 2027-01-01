//! Integration tests for the world-aware national pipeline.
//!
//! Each test asserts a property that the previous continent-local
//! implementation could not satisfy: foreign-based selection, foreign
//! stat propagation, global tournament side effects, world-aware
//! emergency call-up, and the friendly fixture auto-scheduling
//! removal.

use super::*;
use chrono::NaiveDate;
use rustc_hash::FxHashMap;

use crate::academy::ClubAcademy;
use crate::club::player::builder::PlayerBuilder;
use crate::club::player::statistics::LoanReturnCause;
use crate::competitions::global::GlobalCompetitionFixture;
use crate::competitions::rules::FootballRules;
use crate::continent::Continent;
use crate::continent::national::{NationalCompetitionPhase, NationalTeamCompetitions};
use crate::league::LeagueCollection;
use crate::r#match::{
    FieldSquad, MatchResultRaw, PlayerMatchEndStats, ResultMatchPositionData, Score, TeamScore,
};
use crate::shared::Location;
use crate::shared::fullname::FullName;
use crate::{
    Club, ClubColors, ClubFinances, ClubStatus, Country, NationalSquadPlayer, PersonAttributes,
    PlayerAttributes, PlayerCollection, PlayerFieldPositionGroup, PlayerPosition,
    PlayerPositionType, PlayerPositions, PlayerSkills, PlayerStatusType, StaffCollection,
    TeamBuilder, TeamCollection, TeamReputation, TeamType, TrainingSchedule,
};

use super::lookups::WorldCountryLookup;
use crate::CallUpReason;
use crate::ClubFacilities;
use crate::CountryGeneratorData;
use crate::NationalSelectionPolicy;
use crate::NationalTeam;
use crate::NationalTeamLevel;
use crate::Player;
use crate::Team;
use crate::TeamInfo;

// ============================================================
// Test fixtures
// ============================================================

fn d(y: i32, m: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, day).unwrap()
}

fn make_player(id: u32, country_id: u32, position: PlayerPositionType) -> Player {
    let mut p = PlayerBuilder::new()
        .id(id)
        .full_name(FullName::new("Test".to_string(), format!("Player{}", id)))
        .birth_date(d(1996, 5, 1))
        .country_id(country_id)
        .attributes(PersonAttributes::default())
        .skills(PlayerSkills::default())
        .positions(PlayerPositions {
            positions: vec![PlayerPosition {
                position,
                level: 18,
            }],
        })
        .player_attributes(PlayerAttributes {
            current_ability: 150,
            potential_ability: 160,
            condition: 10000,
            world_reputation: 4000,
            home_reputation: 5000,
            current_reputation: 5000,
            ..Default::default()
        })
        .build()
        .unwrap();
    p.statistics.played = 25;
    p.statistics.average_rating = 7.2;
    p
}

fn make_training_schedule() -> TrainingSchedule {
    use chrono::NaiveTime;
    TrainingSchedule::new(
        NaiveTime::from_hms_opt(9, 0, 0).unwrap(),
        NaiveTime::from_hms_opt(15, 0, 0).unwrap(),
    )
}

fn make_team(team_id: u32, club_id: u32, players: Vec<Player>) -> Team {
    TeamBuilder::new()
        .id(team_id)
        .league_id(Some(1))
        .club_id(club_id)
        .name(format!("Team{}", team_id))
        .slug(format!("team{}", team_id))
        .team_type(TeamType::Main)
        .players(PlayerCollection::new(players))
        .staffs(StaffCollection::new(Vec::new()))
        .reputation(TeamReputation::new(3000, 3000, 3000))
        .training_schedule(make_training_schedule())
        .build()
        .unwrap()
}

fn make_club(id: u32, players: Vec<Player>) -> Club {
    let team = make_team(id * 10, id, players);
    make_club_from_teams(id, vec![team])
}

/// Build a club from a pre-built set of teams (used to mix Main/youth
/// team types in one club for U21 candidate-collection tests).
fn make_club_from_teams(id: u32, teams: Vec<Team>) -> Club {
    Club::new(
        id,
        format!("Club{}", id),
        Location::new(1),
        ClubFinances::new(1_000_000, Vec::new()),
        ClubAcademy::new(3),
        ClubStatus::Professional,
        ClubColors::default(),
        TeamCollection::new(teams),
        ClubFacilities::default(),
    )
}

/// A team of a specific `TeamType` (the default `make_team` is always Main).
fn make_team_typed(team_id: u32, club_id: u32, players: Vec<Player>, team_type: TeamType) -> Team {
    TeamBuilder::new()
        .id(team_id)
        .league_id(Some(1))
        .club_id(club_id)
        .name(format!("Team{}", team_id))
        .slug(format!("team{}", team_id))
        .team_type(team_type)
        .players(PlayerCollection::new(players))
        .staffs(StaffCollection::new(Vec::new()))
        .reputation(TeamReputation::new(3000, 3000, 3000))
        .training_schedule(make_training_schedule())
        .build()
        .unwrap()
}

/// A player with an explicit birth year and potential — for age-cap and
/// prospect-preference assertions in the U21 tests.
fn make_player_aged(
    id: u32,
    country_id: u32,
    position: PlayerPositionType,
    birth_year: i32,
    potential: u8,
) -> Player {
    let mut p = PlayerBuilder::new()
        .id(id)
        .full_name(FullName::new("Test".to_string(), format!("Player{}", id)))
        .birth_date(d(birth_year, 5, 1))
        .country_id(country_id)
        .attributes(PersonAttributes::default())
        .skills(PlayerSkills::default())
        .positions(PlayerPositions {
            positions: vec![PlayerPosition {
                position,
                level: 16,
            }],
        })
        .player_attributes(PlayerAttributes {
            current_ability: 120,
            potential_ability: potential,
            condition: 10000,
            world_reputation: 2000,
            home_reputation: 3000,
            current_reputation: 3000,
            ..Default::default()
        })
        .build()
        .unwrap();
    p.statistics.played = 10;
    p.statistics.average_rating = 7.0;
    p
}

fn make_country(
    id: u32,
    continent_id: u32,
    name: &str,
    clubs: Vec<Club>,
    reputation: u16,
) -> Country {
    Country::builder()
        .id(id)
        .code(name[..2].to_uppercase())
        .slug(name.to_lowercase())
        .name(name.to_string())
        .continent_id(continent_id)
        .leagues(LeagueCollection::new(Vec::new()))
        .clubs(clubs)
        .reputation(reputation)
        .build()
        .unwrap()
}

fn make_continent(id: u32, countries: Vec<Country>) -> Continent {
    let mut continent = Continent::new(id, format!("Continent{}", id), countries, Vec::new());
    continent.national_team_competitions = NationalTeamCompetitions::new(Vec::new());
    continent
}

fn synth_score(home: u8, away: u8) -> Score {
    Score {
        home_team: TeamScore::new_with_score(0, home),
        away_team: TeamScore::new_with_score(0, away),
        details: Vec::new(),
        home_shootout: 0,
        away_shootout: 0,
    }
}

/// A 90-minute stat line with nothing on it — the base every fixture
/// helper below builds from.
fn empty_end_stats() -> PlayerMatchEndStats {
    PlayerMatchEndStats {
        shots_on_target: 0,
        shots_total: 0,
        passes_attempted: 0,
        passes_completed: 0,
        tackles: 0,
        interceptions: 0,
        saves: 0,
        shots_faced: 0,
        goals: 0,
        assists: 0,
        match_rating: 6.5,
        raw_match_rating: 6.5,
        xg: 0.0,
        position_group: PlayerFieldPositionGroup::Forward,
        fouls: 0,
        yellow_cards: 0,
        red_cards: 0,
        minutes_played: 90,
        key_passes: 0,
        progressive_passes: 0,
        progressive_carries: 0,
        successful_dribbles: 0,
        attempted_dribbles: 0,
        successful_pressures: 0,
        pressures: 0,
        blocks: 0,
        clearances: 0,
        passes_into_box: 0,
        crosses_attempted: 0,
        crosses_completed: 0,
        aerial_duels: None,
        xg_chain: 0.0,
        xg_buildup: 0.0,
        miscontrols: 0,
        heavy_touches: 0,
        carry_distance: 0,
        errors_leading_to_shot: 0,
        errors_leading_to_goal: 0,
        xg_prevented: 0.0,
        xg_faced: 0.0,
        offsides: 0,
        own_goals: 0,
        zone_stats: Default::default(),
    }
}

fn synth_match_result(home_score: u8, away_score: u8, scorer_id: Option<u32>) -> MatchResultRaw {
    let mut player_stats: FxHashMap<u32, PlayerMatchEndStats> = FxHashMap::default();
    if let Some(id) = scorer_id {
        player_stats.insert(
            id,
            PlayerMatchEndStats {
                shots_on_target: 1,
                shots_total: 1,
                goals: 1,
                match_rating: 8.0,
                raw_match_rating: 8.0,
                xg: 0.5,
                ..empty_end_stats()
            },
        );
    }
    // The scorer starts for the home side — `InternationalAppearances::collect`
    // reads the side and the starter flag off these squads, so a fixture
    // that names nobody would book every appearance as an away substitute.
    let mut left_team_players = FieldSquad::new();
    left_team_players.main.extend(scorer_id);

    MatchResultRaw {
        fixture: None,
        score: Some(synth_score(home_score, away_score)),
        position_data: ResultMatchPositionData::new(),
        recording_artifacts: None,
        left_team_players,
        right_team_players: FieldSquad::new(),
        match_time_ms: 5_400_000,
        additional_time_ms: 0,
        player_stats: player_stats.into_iter().collect(),
        substitutions: Vec::new(),
        chances: Vec::new(),
        physical_snapshots: FxHashMap::default(),
        penalty_shootout: Vec::new(),
        player_of_the_match_id: None,
        starting_home_tactic: None,
        starting_away_tactic: None,
        final_home_tactic: None,
        final_away_tactic: None,
        coach_home: Default::default(),
        coach_away: Default::default(),
        tally: Default::default(),
        weather: Default::default(),
        pitch: Default::default(),
        standard_of_football: 0.6630,
        penalty_saves: Vec::new(),
        penalty_misses: Vec::new(),
        participation: Default::default(),
    }
}

// ============================================================
// Tests
// ============================================================

/// Country A on continent 1 selects player whose physical club lives
/// in country B on continent 2. The squad must include them in the
/// MatchSquad — proves world-wide club visibility during squad
/// construction.
#[test]
fn build_world_squad_includes_foreign_based_player() {
    let foreigner = make_player(101, 1, PlayerPositionType::Striker);
    let foreign_club = make_club(200, vec![foreigner]);
    let country_b = make_country(2, 2, "Spain", vec![foreign_club], 7000);
    let country_a = make_country(1, 1, "Brazil", Vec::new(), 8000);

    let mut continents = vec![
        make_continent(1, vec![country_a]),
        make_continent(2, vec![country_b]),
    ];

    if let Some(brazil) = WorldCountryLookup::find_mut(&mut continents, 1) {
        brazil.national_team.country_name = "Brazil".to_string();
        brazil.national_team.reputation = 8000;
        brazil.national_team.squad.push(NationalSquadPlayer {
            player_id: 101,
            club_id: 200,
            team_id: 2000,
            primary_reason: CallUpReason::KeyPlayer,
            secondary_reasons: Vec::new(),
        });
    }

    let date = d(2026, 9, 6);
    let squad = NationalSquadBuilder::build(&mut continents, 1, date)
        .expect("squad should build for Brazil");

    let in_main = squad.main_squad.iter().any(|p| p.id == 101);
    let in_subs = squad.substitutes.iter().any(|p| p.id == 101);
    assert!(
        in_main || in_subs,
        "foreign-based striker must appear in the world-built MatchSquad"
    );
}

/// World-wide stats update reaches a player at a club on a different
/// continent than the country they represent.
#[test]
fn world_stats_update_reaches_foreign_based_player() {
    let foreigner = make_player(101, 1, PlayerPositionType::Striker);
    let foreign_club = make_club(200, vec![foreigner]);
    let country_b = make_country(2, 2, "Spain", vec![foreign_club], 7000);
    let country_a = make_country(1, 1, "Brazil", Vec::new(), 8000);

    let mut continents = vec![
        make_continent(1, vec![country_a]),
        make_continent(2, vec![country_b]),
    ];

    if let Some(brazil) = WorldCountryLookup::find_mut(&mut continents, 1) {
        brazil.national_team.squad.push(NationalSquadPlayer {
            player_id: 101,
            club_id: 200,
            team_id: 2000,
            primary_reason: CallUpReason::KeyPlayer,
            secondary_reasons: Vec::new(),
        });
    }

    let mut raw = synth_match_result(2, 0, Some(101));
    raw.player_stats
        .get_mut(&101)
        .expect("scorer stat line")
        .goals = 2;
    let appearances = InternationalAppearances::collect(&raw, 1, 99, 2, 0);
    WorldInternationalStats::apply(
        &mut continents,
        1,
        99,
        &appearances,
        &InternationalMatchContext::new(d(2026, 6, 20), NationalTeamLevel::Senior, "World Cup"),
    );

    let player_attrs = continents
        .iter()
        .flat_map(|c| c.countries.iter())
        .flat_map(|c| c.clubs.iter())
        .flat_map(|c| c.teams.teams.iter())
        .flat_map(|t| t.players.players.iter())
        .find(|p| p.id == 101)
        .map(|p| p.player_attributes)
        .expect("player should still exist");

    assert_eq!(player_attrs.international_apps, 1);
    assert_eq!(player_attrs.international_goals, 2);
    assert!(
        player_attrs.world_reputation >= 4000,
        "world reputation must be bumped by an international cap"
    );

    // The cap also leaves a readable stat line, filed under the season
    // and competition it was earned in.
    let slice = continents
        .iter()
        .flat_map(|c| c.countries.iter())
        .flat_map(|c| c.clubs.iter())
        .flat_map(|c| c.teams.teams.iter())
        .flat_map(|t| t.players.players.iter())
        .find(|p| p.id == 101)
        .and_then(|p| p.international_statistics.first().cloned())
        .expect("the appearance must be recorded on the player");
    assert_eq!(
        slice.season_start_year, 2025,
        "June 2026 is the 2025/26 season"
    );
    assert_eq!(slice.level, NationalTeamLevel::Senior);
    assert_eq!(slice.country_id, 1, "he played for the home side");
    assert_eq!(slice.competition_name, "World Cup");
    assert_eq!(slice.statistics.played, 1);
    assert_eq!(slice.statistics.played_subs, 0);
    assert_eq!(slice.statistics.goals, 2);
}

/// World Cup / global tournament processing must update apps/goals,
/// record schedule entries on both countries, and produce a
/// MatchResult tagged with the international slug so the match-detail
/// page can find it.
#[test]
fn global_tournament_result_updates_caps_schedule_and_match_result() {
    let scorer = make_player(101, 1, PlayerPositionType::Striker);
    let club_a = make_club(1, vec![scorer]);
    let country_a = make_country(1, 1, "Brazil", vec![club_a], 8000);

    let opponent_player = make_player(202, 2, PlayerPositionType::Striker);
    let club_b = make_club(2, vec![opponent_player]);
    let country_b = make_country(2, 1, "Spain", vec![club_b], 7000);

    let mut continents = vec![make_continent(1, vec![country_a, country_b])];

    if let Some(brazil) = WorldCountryLookup::find_mut(&mut continents, 1) {
        brazil.national_team.squad.push(NationalSquadPlayer {
            player_id: 101,
            club_id: 1,
            team_id: 10,
            primary_reason: CallUpReason::KeyPlayer,
            secondary_reasons: Vec::new(),
        });
    }
    if let Some(spain) = WorldCountryLookup::find_mut(&mut continents, 2) {
        spain.national_team.squad.push(NationalSquadPlayer {
            player_id: 202,
            club_id: 2,
            team_id: 20,
            primary_reason: CallUpReason::KeyPlayer,
            secondary_reasons: Vec::new(),
        });
    }

    let fixture = GlobalCompetitionFixture {
        home_entitled: false,
        level: NationalTeamLevel::Senior,
        home_country_id: 1,
        away_country_id: 2,
        tournament_idx: 0,
        phase: NationalCompetitionPhase::Knockout,
        group_idx: 0,
        fixture_idx: 0,
    };
    let mut raw = synth_match_result(2, 1, Some(101));
    raw.right_team_players.main.push(202);
    // Inject the opposing player as a non-scoring appearance so the
    // appearance-only cap pipeline still credits him with a cap. Squad
    // selection alone no longer triggers caps — only on-pitch
    // appearances do (mirrors `apply_friendly_result`).
    raw.player_stats.insert(
        202,
        PlayerMatchEndStats {
            shots_on_target: 0,
            shots_total: 0,
            passes_attempted: 0,
            passes_completed: 0,
            tackles: 0,
            interceptions: 0,
            saves: 0,
            shots_faced: 0,
            goals: 0,
            assists: 0,
            match_rating: 6.5,
            raw_match_rating: 6.5,
            xg: 0.0,
            position_group: PlayerFieldPositionGroup::Forward,
            fouls: 0,
            yellow_cards: 0,
            red_cards: 0,
            minutes_played: 90,
            key_passes: 0,
            progressive_passes: 0,
            progressive_carries: 0,
            successful_dribbles: 0,
            attempted_dribbles: 0,
            successful_pressures: 0,
            pressures: 0,
            blocks: 0,
            clearances: 0,
            passes_into_box: 0,
            crosses_attempted: 0,
            crosses_completed: 0,
            aerial_duels: None,
            xg_chain: 0.0,
            xg_buildup: 0.0,
            miscontrols: 0,
            heavy_touches: 0,
            carry_distance: 0,
            errors_leading_to_shot: 0,
            errors_leading_to_goal: 0,
            xg_prevented: 0.0,
            xg_faced: 0.0,
            offsides: 0,
            own_goals: 0,
            zone_stats: Default::default(),
        },
    );
    let date = d(2026, 6, 20);

    let match_result =
        GlobalTournamentMatch::apply(&mut continents, &fixture, &raw, date, "WC", "World Cup");

    assert_eq!(match_result.league_slug, "international");
    assert_eq!(match_result.home_team_id, 1);
    assert_eq!(match_result.away_team_id, 2);
    assert!(match_result.id.starts_with("int-"));

    let scorer_attrs = continents[0].countries[0].clubs[0].teams.teams[0]
        .players
        .players
        .iter()
        .find(|p| p.id == 101)
        .map(|p| p.player_attributes)
        .unwrap();
    assert_eq!(scorer_attrs.international_apps, 1);
    assert_eq!(scorer_attrs.international_goals, 1);

    let opp_attrs = continents[0].countries[1].clubs[0].teams.teams[0]
        .players
        .players
        .iter()
        .find(|p| p.id == 202)
        .map(|p| p.player_attributes)
        .unwrap();
    assert_eq!(
        opp_attrs.international_apps, 1,
        "opponent's squad member must also receive an international cap"
    );
    assert_eq!(opp_attrs.international_goals, 0);

    let brazil_schedule = &continents[0].countries[0].national_team.schedule;
    assert!(
        brazil_schedule
            .iter()
            .any(|f| f.opponent_country_id == 2 && f.is_home && f.result.is_some()),
        "Brazil's schedule must record the home win against Spain"
    );
    let spain_schedule = &continents[0].countries[1].national_team.schedule;
    assert!(
        spain_schedule
            .iter()
            .any(|f| f.opponent_country_id == 1 && !f.is_home && f.result.is_some()),
        "Spain's schedule must record the away loss to Brazil"
    );
}

#[test]
fn match_history_keeps_only_the_stand_ins_named_on_each_team_sheet() {
    let date = d(2028, 9, 10);
    for level in [NationalTeamLevel::Senior, NationalTeamLevel::Under21] {
        let countries = vec![
            make_country(121, 1, "Kyrgyzstan", vec![], 4000),
            make_country(126, 1, "Maldives", vec![], 2000),
        ];
        let mut continents = vec![make_continent(1, countries)];
        let fixture = GlobalCompetitionFixture {
            home_entitled: false,
            level,
            home_country_id: 121,
            away_country_id: 126,
            tournament_idx: 0,
            phase: NationalCompetitionPhase::Knockout,
            group_idx: 0,
            fixture_idx: 0,
        };
        let mut raw = synth_match_result(1, 0, None);
        for (id, sheet) in [
            (121, &mut raw.left_team_players),
            (126, &mut raw.right_team_players),
        ] {
            let squad =
                NationalSquadBuilder::build_for_level(&mut continents, id, date, level).unwrap();
            *sheet = FieldSquad::from_team(&squad);
        }
        let result =
            GlobalTournamentMatch::apply(&mut continents, &fixture, &raw, date, "WC", "World Cup");
        let history = result.copy_without_data_positions().details.unwrap();
        for sheet in [&history.left_team_players, &history.right_team_players] {
            let country = WorldCountryLookup::find_mut(&mut continents, sheet.team_id).unwrap();
            let pool = match level {
                NationalTeamLevel::Senior => &mut country.national_team.generated_squad,
                NationalTeamLevel::Under21 => &mut country.u21_national_team.generated_squad,
            };
            assert_eq!(sheet.stand_ins.len(), 18);
            assert!(pool.len() > sheet.stand_ins.len());
            for (id, saved) in sheet.dressing_room().zip(&sheet.stand_ins) {
                let player = pool.find(id).unwrap();
                assert_eq!(saved.id, id);
                assert_eq!(saved.name.first_name, player.full_name.first_name);
                assert_eq!(saved.name.last_name, player.full_name.last_name);
                assert_eq!(saved.position, player.position());
            }
            pool.clear();
            assert_eq!(sheet.stand_ins[0].position, PlayerPositionType::Goalkeeper);
        }
    }
}

/// Emergency call-up must use the world-wide candidate pool and bump
/// the EmergencyCallupMetrics counter so operators can detect when the
/// regular break-start path was missed.
#[test]
fn emergency_callup_uses_world_candidates_and_bumps_metric() {
    let foreigner = make_player(101, 1, PlayerPositionType::Striker);
    let club_b = make_club(200, vec![foreigner]);
    let country_b = make_country(2, 2, "Spain", vec![club_b], 7000);
    let country_a = make_country(1, 1, "Brazil", Vec::new(), 8000);

    let mut continents = vec![
        make_continent(1, vec![country_a]),
        make_continent(2, vec![country_b]),
    ];

    let before = EmergencyCallupMetrics::total();
    let date = d(2026, 9, 6);
    let squad = NationalSquadBuilder::build(&mut continents, 1, date)
        .expect("squad should build via emergency");

    assert!(
        !squad.main_squad.is_empty(),
        "emergency squad must be populated, not empty"
    );
    assert!(
        EmergencyCallupMetrics::total() > before,
        "EmergencyCallupMetrics::total must increment for visibility"
    );

    let brazil = WorldCountryLookup::find(&continents, 1).unwrap();
    let squad_has_foreigner = brazil
        .national_team
        .squad
        .iter()
        .any(|p| p.player_id == 101);
    let synth_used = !brazil.national_team.generated_squad.is_empty();
    assert!(
        squad_has_foreigner || synth_used,
        "either the world-pool foreigner is selected, or a synthetic squad fills in — squad must not be empty"
    );

    if squad_has_foreigner {
        let foreign_player_status = continents
            .iter()
            .flat_map(|c| c.countries.iter())
            .flat_map(|c| c.clubs.iter())
            .flat_map(|c| c.teams.teams.iter())
            .flat_map(|t| t.players.players.iter())
            .find(|p| p.id == 101)
            .map(|p| p.statuses.has(PlayerStatusType::Int))
            .unwrap_or(false);
        assert!(
            foreign_player_status,
            "Int flag must reach the foreign-based player on the other continent"
        );
    }
}

/// `call_up_squad` must NOT push pending friendly fixtures.
/// Friendly simulation isn't wired up; auto-scheduling them would
/// leave forever-`result: None` rows in each country's schedule.
#[test]
fn call_up_squad_does_not_add_pending_friendlies() {
    let mut nt = NationalTeam::new(1, &CountryGeneratorData::empty().people_names);
    nt.country_name = "TestLand".to_string();
    nt.reputation = 9000;
    nt.country_id = 1;

    let date = d(2026, 9, 4);
    nt.call_up_squad(Vec::new(), date, 1, &[]);

    let pending_friendlies = nt
        .schedule
        .iter()
        .filter(|f| f.competition_name == "Friendly" && f.result.is_none())
        .count();
    assert_eq!(
        pending_friendlies, 0,
        "no pending friendly fixtures may be auto-scheduled"
    );
}

/// World-aware orchestrator: when there are no fixtures today, it
/// returns an empty result without panicking, and check_phase_transitions
/// runs without falling over on an empty competition set.
#[test]
fn simulate_world_national_competitions_empty_day_is_noop() {
    let country_a = make_country(1, 1, "Brazil", Vec::new(), 8000);
    let mut continents = vec![make_continent(1, vec![country_a])];

    let results = WorldNationalCompetitions::simulate(
        &mut continents,
        d(2026, 4, 1),
        &[],
        &FootballRules::default(),
    );
    assert!(results.is_empty());
}

/// World-wide reputation lookup resolves a country regardless of
/// which continent it sits on.
#[test]
fn world_country_reputation_lookup_works_across_continents() {
    let country_a = make_country(1, 1, "Brazil", Vec::new(), 8000);
    let country_b = make_country(2, 2, "Andorra", Vec::new(), 500);
    let continents = vec![
        make_continent(1, vec![country_a]),
        make_continent(2, vec![country_b]),
    ];
    assert_eq!(WorldCountryLookup::reputation(&continents, 1), 8000);
    assert_eq!(WorldCountryLookup::reputation(&continents, 2), 500);
    assert_eq!(WorldCountryLookup::reputation(&continents, 999), 0);
}

// ============================================================
// U21 national-team layer
// ============================================================

/// U21 candidate collection reaches into youth team types and applies
/// the 21-and-under age cap: a 20yo from the Main team and an 18yo from
/// the U19 team are included; a 28yo from the Main team is excluded.
#[test]
fn u21_candidate_collection_includes_youth_teams_and_excludes_overage() {
    // Ages on 2026-09-06: 2006 -> 20, 2008 -> 18, 1998 -> 28.
    let young_main = make_player_aged(301, 1, PlayerPositionType::Striker, 2006, 160);
    let overage_main = make_player_aged(302, 1, PlayerPositionType::DefenderCenter, 1998, 150);
    let young_u19 = make_player_aged(303, 1, PlayerPositionType::MidfielderCenter, 2008, 155);

    let main_team = make_team_typed(10, 1, vec![young_main, overage_main], TeamType::Main);
    let u19_team = make_team_typed(11, 1, vec![young_u19], TeamType::U19);
    let club = make_club_from_teams(1, vec![main_team, u19_team]);
    let country = make_country(1, 1, "Brazil", vec![club], 8000);
    let continents = [make_continent(1, vec![country])];

    let policy = NationalSelectionPolicy::under21();
    let map = NationalTeam::collect_all_candidates_by_country_with_policy(
        &continents,
        d(2026, 9, 6),
        &policy,
    );
    let ids: Vec<u32> = map
        .get(&1)
        .map(|v| v.iter().map(|c| c.player_id).collect())
        .unwrap_or_default();

    assert!(
        ids.contains(&301),
        "U21 pool must include the 20yo from the main team"
    );
    assert!(
        ids.contains(&303),
        "U21 pool must include the 18yo from the U19 team"
    );
    assert!(
        !ids.contains(&302),
        "U21 pool must exclude the 28yo (over the age cap)"
    );
}

/// A player already taken by the senior squad must not be selected for
/// the U21 squad in the same window (verified through the U21 emergency
/// call-up path, which applies the senior-exclusion rule).
#[test]
fn u21_squad_excludes_senior_selected_player() {
    let young = make_player_aged(301, 1, PlayerPositionType::Striker, 2006, 170);
    let club = make_club(1, vec![young]); // Main team, id 10
    let country = make_country(1, 1, "Brazil", vec![club], 8000);
    let mut continents = vec![make_continent(1, vec![country])];

    if let Some(brazil) = WorldCountryLookup::find_mut(&mut continents, 1) {
        brazil.national_team.squad.push(NationalSquadPlayer {
            player_id: 301,
            club_id: 1,
            team_id: 10,
            primary_reason: CallUpReason::KeyPlayer,
            secondary_reasons: Vec::new(),
        });
    }

    let _ = NationalSquadBuilder::build_for_level(
        &mut continents,
        1,
        d(2026, 9, 6),
        NationalTeamLevel::Under21,
    );

    let brazil = WorldCountryLookup::find(&continents, 1).unwrap();
    assert!(
        !brazil
            .u21_national_team
            .squad
            .iter()
            .any(|p| p.player_id == 301),
        "senior-selected player must not appear in the U21 squad"
    );
}

/// A U21 international match bumps only the U21 caps/goals ledger — the
/// senior caps/goals must stay untouched.
#[test]
fn u21_match_stats_increment_only_u21_caps() {
    let player = make_player_aged(301, 1, PlayerPositionType::Striker, 2006, 160);
    let club = make_club(1, vec![player]);
    let country = make_country(1, 1, "Brazil", vec![club], 8000);
    let mut continents = vec![make_continent(1, vec![country])];

    let mut raw = synth_match_result(2, 0, Some(301));
    raw.player_stats
        .get_mut(&301)
        .expect("scorer stat line")
        .goals = 2;

    WorldInternationalStats::apply_for_level(
        &mut continents,
        1,
        99,
        &InternationalAppearances::collect(&raw, 1, 99, 2, 0),
        &InternationalMatchContext::new(
            d(2026, 11, 18),
            NationalTeamLevel::Under21,
            "UEFA U21 Championship",
        ),
    );

    let player = continents[0].countries[0].clubs[0].teams.teams[0]
        .players
        .players
        .iter()
        .find(|p| p.id == 301)
        .unwrap();
    let attrs = player.player_attributes;

    assert_eq!(attrs.under_21_international_apps, 1);
    assert_eq!(attrs.under_21_international_goals, 2);
    assert_eq!(
        attrs.international_apps, 0,
        "U21 match must not bump senior caps"
    );
    assert_eq!(
        attrs.international_goals, 0,
        "U21 match must not bump senior goals"
    );

    let slice = player
        .international_statistics
        .first()
        .expect("the U21 appearance must be recorded on the player");
    assert_eq!(slice.level, NationalTeamLevel::Under21);
    assert_eq!(slice.season_start_year, 2026);
    assert_eq!(slice.competition_name, "UEFA U21 Championship");
    let record = slice.statistics.appearance_evidence().first().unwrap();
    let side = record.context.national_side.unwrap();
    assert_eq!(side.level, NationalTeamLevel::Under21);
    assert_eq!(side.country, slice.country_id);
    assert_eq!(record.minutes, Some(90));
    assert_eq!(record.performance.unwrap().goals, 2);
    assert_eq!(slice.statistics.played, 1);
    assert_eq!(slice.statistics.goals, 2);
}

/// The appearance map is what tells the world sweep which side a player
/// turned out for, whether he started, and how many his team conceded.
/// All three come from the match squads rather than from the player's
/// passport or his club — a Russian on loan in Slovakia turning out for
/// Russia must still be booked as a HOME STARTER for Russia.
#[test]
fn appearance_map_reads_side_and_starter_from_the_match_squads() {
    // Home 1-2 away. Two players: a home starter and an away substitute.
    let mut raw = synth_match_result(1, 2, Some(101));
    raw.player_stats.insert(202, empty_end_stats());
    raw.right_team_players.substitutes.push(202);
    raw.right_team_players.substitutes.push(203);
    raw.player_stats.insert(
        203,
        PlayerMatchEndStats::neutral(PlayerFieldPositionGroup::Defender, 0, 0.0),
    );
    raw.player_stats.insert(404, empty_end_stats());
    raw.player_of_the_match_id = Some(202);

    let appearances = InternationalAppearances::collect(&raw, 791, 799, 1, 2);
    assert!(!appearances.contains_key(&203));
    assert!(!appearances.contains_key(&404));

    let home = appearances.get(&101).expect("home scorer must appear");
    assert!(home.is_starter, "he is named in the home starting eleven");
    assert_eq!(home.country_id, 791, "he played for the home country");
    assert_eq!(home.team_goals_against, 2, "his side conceded the two");
    assert!(!home.is_motm);

    let away = appearances.get(&202).expect("away substitute must appear");
    assert!(!away.is_starter, "he came off the bench");
    assert_eq!(away.country_id, 799, "he played for the away country");
    assert_eq!(away.team_goals_against, 1, "his side conceded the one");
    assert!(away.is_motm);
}

#[test]
fn senior_and_u21_callups_and_next_xi_follow_international_performances() {
    use crate::club::player::statistics::TestDisplay;
    use crate::{MatchTacticType, Tactics};

    let today = d(2026, 9, 6);
    for level in [NationalTeamLevel::Senior, NationalTeamLevel::Under21] {
        let selection = |change: u8| {
            let mut players = Vec::new();
            for (slot, &pos) in Tactics::new(MatchTacticType::T442)
                .positions()
                .iter()
                .enumerate()
            {
                for rank in 0..3 {
                    let id = (slot * 3 + rank + 100) as u32;
                    let mut player = make_player_aged(id, 1, pos, 2007, 150);
                    TestDisplay::record(&mut player, d(2026, 9, 2), pos, 7.3 - rank as f32 * 0.15);
                    match change {
                        1 => {
                            player.skills =
                                PlayerSkills::flat_for_ability(if rank == 0 { 5 } else { 190 })
                        }
                        2 => {
                            player.player_attributes.current_ability =
                                if rank == 0 { 5 } else { 190 }
                        }
                        3 => {
                            player.player_attributes.potential_ability =
                                if rank == 0 { 5 } else { 190 }
                        }
                        4 => {
                            player.training.training_performance =
                                if rank == 0 { 2.0 } else { 20.0 }
                        }
                        _ => {}
                    }
                    players.push(player);
                }
            }
            let nation = make_country(1, 1, "Brazil", vec![make_club(10, players)], 8000);
            let mut world = vec![make_continent(1, vec![nation])];
            let kickoff =
                NationalSquadBuilder::build_for_level(&mut world, 1, today, level).unwrap();
            let country = &world[0].countries[0];
            let side = if level.is_under21() {
                &country.u21_national_team
            } else {
                &country.national_team
            };
            let callup: Vec<_> = side
                .squad
                .iter()
                .map(|p| (p.player_id, p.primary_reason))
                .collect();
            let eleven: Vec<_> = kickoff.main_squad.iter().map(|p| p.id).collect();
            assert_eq!(eleven[0], 100);
            let mut played = synth_match_result(1, 0, Some(101));
            let pos = PlayerPositionType::Goalkeeper;
            played.left_team_players.starter_slots.push((101, pos));
            let line = PlayerMatchEndStats::neutral(pos.position_group(), 90, 9.5);
            played.player_stats.insert(101, line);
            let appearances = InternationalAppearances::collect(&played, 1, 2, 1, 0);
            WorldInternationalStats::apply(
                &mut world,
                1,
                2,
                &appearances,
                &InternationalMatchContext::new(today, level, "Qualifier")
                    .fixture("national-display"),
            );
            let next = NationalSquadBuilder::build_for_level(&mut world, 1, d(2026, 9, 10), level)
                .unwrap();
            assert_eq!(next.main_squad[0].id, 101);
            (
                callup,
                eleven,
                next.main_squad.iter().map(|p| p.id).collect::<Vec<_>>(),
            )
        };
        let baseline = selection(0);
        for change in 1..=4 {
            assert_eq!(baseline, selection(change), "{level:?}, swap {change}");
        }
    }
}

/// A cap belongs to the player, not to whichever club employs him this
/// month. The live-repro shape: a Russia U21 keeper loaned abroad, whose
/// two caps must survive the loan out and the return — every club-side
/// bucket is drained by those handlers, and this one must not be.
#[test]
fn international_record_survives_a_loan_and_the_return() {
    let mut player = make_player(101, 1, PlayerPositionType::Goalkeeper);
    let parent = TeamInfo {
        name: "Dinamo Moscow".to_string(),
        slug: "dinamo-moscow".to_string(),
        reputation: 100,
        league_name: "Premier League".to_string(),
        league_slug: "russian-premier-league".to_string(),
    };
    let borrower = TeamInfo {
        name: "Spartak Trnava".to_string(),
        slug: "spartak-trnava".to_string(),
        reputation: 80,
        league_name: "Super Liga".to_string(),
        league_slug: "slovak-super-liga".to_string(),
    };
    player
        .statistics_history
        .seed_initial_team(&parent, d(2026, 8, 1), false);

    player
        .international_statistics_mut(2026, NationalTeamLevel::Under21, 1, "UEFA U21 Championship")
        .record_match_line(&empty_end_stats(), 6.7, true, false, true, 2);

    player.on_loan(&parent, &borrower, 0.0, d(2027, 1, 15));
    assert_eq!(
        player.international_statistics.len(),
        1,
        "the loan out must not drain the international record"
    );

    player.on_loan_return(
        &borrower,
        &parent,
        d(2027, 6, 30),
        LoanReturnCause::EndOfSpell,
    );
    let slice = player
        .international_statistics
        .first()
        .expect("the cap must still be on the player after the return");
    assert_eq!(slice.level, NationalTeamLevel::Under21);
    assert_eq!(slice.statistics.played, 1);
    assert_eq!(
        slice.statistics.conceded, 2,
        "a starting keeper carries the goals his side conceded"
    );
}

/// Releasing U21 statuses clears `IntU21` for U21-selected players but
/// leaves a co-existing senior `Int` flag intact.
#[test]
fn u21_release_clears_only_u21_status() {
    let mut player = make_player_aged(301, 1, PlayerPositionType::Striker, 2006, 160);
    player.statuses.add(d(2026, 9, 6), PlayerStatusType::Int);
    player.statuses.add(d(2026, 9, 6), PlayerStatusType::IntU21);
    let club = make_club(1, vec![player]);
    let country = make_country(1, 1, "Brazil", vec![club], 8000);
    let mut continents = vec![make_continent(1, vec![country])];

    if let Some(brazil) = WorldCountryLookup::find_mut(&mut continents, 1) {
        brazil.u21_national_team.squad.push(NationalSquadPlayer {
            player_id: 301,
            club_id: 1,
            team_id: 10,
            primary_reason: CallUpReason::U21DevelopmentPick,
            secondary_reasons: Vec::new(),
        });
    }

    NationalTeam::release_u21_callup_statuses_across_world(&mut continents);

    let statuses = continents[0].countries[0].clubs[0].teams.teams[0]
        .players
        .players
        .iter()
        .find(|p| p.id == 301)
        .map(|p| p.statuses.get())
        .unwrap();

    assert!(
        statuses.contains(&PlayerStatusType::Int),
        "senior Int must remain after a U21 release"
    );
    assert!(
        !statuses.contains(&PlayerStatusType::IntU21),
        "U21 status must be cleared by the U21 release"
    );
}

/// The window's call-up keeps a player away from the opening Monday
/// through the closing Tuesday, and the club has him back the day after.
#[test]
fn a_called_up_player_is_away_for_the_whole_window() {
    use crate::competitions::global::GlobalCompetitions;
    use crate::{InternationalCalendar, SimulatorData};
    use chrono::Duration;

    let player = make_player(401, 1, PlayerPositionType::Striker);
    let club = make_club(1, vec![player]);
    let country = make_country(1, 1, "Brazil", vec![club], 8000);
    let window = InternationalCalendar::window_on(d(2027, 10, 4)).unwrap();
    let mut data = SimulatorData::new(
        window.opens.and_hms_opt(0, 0, 0).unwrap(),
        vec![make_continent(1, vec![country])],
        GlobalCompetitions::new(Vec::new()),
    );
    let away = |data: &SimulatorData| {
        data.continents[0].countries[0].clubs[0].teams.teams[0]
            .players
            .players[0]
            .statuses
            .has(PlayerStatusType::Int)
    };

    let mut day = window.opens;
    while day <= window.closes + Duration::days(1) {
        data.date = day.and_hms_opt(0, 0, 0).unwrap();
        data.process_world_national_team_callups();
        assert_eq!(
            away(&data),
            day <= window.closes,
            "{day} before the release pass"
        );
        data.process_world_national_team_release();
        assert_eq!(
            away(&data),
            day < window.closes,
            "{day} after the release pass"
        );
        day += Duration::days(1);
    }
}

mod campaigns {
    use super::*;
    use crate::club::player::events::match_exertion::MatchWork;
    use crate::competitions::GlobalCompetitions;
    use crate::competitions::rules::{NationalRules, ProfileSource};
    use crate::continent::national::finals_tests::{finals, play_groups};
    use crate::continent::national::schedule::NationalBookings;
    use crate::league::SeasonPhase;
    use crate::r#match::engine::player::injury::InjuryGrade;
    use crate::r#match::engine::result::participation::RoleStint;
    use crate::r#match::engine::result::{ExitReason, PlayerMatchPhysicalSnapshot};
    use crate::{HappinessEventType, SimulatorData};
    use std::sync::Arc;

    fn world(players: Vec<Player>) -> SimulatorData {
        let home = make_country(1, 1, "Home", vec![], 5000);
        let abroad = make_country(2, 2, "Away", vec![make_club(2, players)], 8500);
        SimulatorData::new(
            d(2026, 6, 10).and_hms_opt(0, 0, 0).unwrap(),
            vec![
                make_continent(1, vec![home]),
                make_continent(2, vec![abroad]),
            ],
            GlobalCompetitions::new(Vec::new()),
        )
    }

    fn squad(data: &SimulatorData) -> &[Player] {
        &data.continents[1].countries[0].clubs[0].teams.teams[0]
            .players
            .players
    }

    fn fixture(level: NationalTeamLevel) -> GlobalCompetitionFixture {
        GlobalCompetitionFixture {
            home_entitled: false,
            level,
            home_country_id: 1,
            away_country_id: 2,
            tournament_idx: 0,
            phase: NationalCompetitionPhase::Knockout,
            group_idx: 0,
            fixture_idx: 0,
        }
    }

    #[test]
    fn finals_duty_follows_the_cohort_and_the_actual_qualified_side() {
        let player = |id, country, year| {
            make_player_aged(id, country, PlayerPositionType::Goalkeeper, year, 160)
        };
        let mut eligible = player(101, 1, 2004);
        eligible.player_attributes.is_banned = true;
        let mut older = player(102, 1, 2002);
        older.birth_date = d(2002, 12, 31);
        let mut retired = player(103, 1, 2006);
        retired.international_retired = true;
        let outsider = player(104, 2, 2006);
        let mut data = world(vec![eligible, older, retired, outsider]);
        data.process_world_national_team_callups();
        assert!(
            squad(&data)
                .iter()
                .all(|p| !p.statuses.is_on_international_duty())
        );
        let mut edition = finals(NationalTeamLevel::Under21, 4, 0);
        edition.qualified_teams[1] = 50;
        edition.advance_finals(&NationalBookings::default());
        Arc::make_mut(&mut data.football_rules)
            .national_profiles
            .push(NationalRules {
                config: edition.config.clone(),
                source: ProfileSource::Generated,
                from_year: 2020,
                hosts_by_year: Default::default(),
                guests: Vec::new(),
                intercontinental: Vec::new(),
                playoff_places: 0,
            });
        data.continents[0]
            .national_team_competitions
            .competitions
            .push(edition);
        data.process_world_national_team_callups();
        data.process_world_national_team_callups();
        assert!(squad(&data)[0].statuses.has(PlayerStatusType::IntU21));
        assert!(squad(&data)[0].player_attributes.is_banned);
        assert!(
            squad(&data)
                .iter()
                .all(|p| !p.statuses.has(PlayerStatusType::Int))
        );
        assert!(
            squad(&data)[1..]
                .iter()
                .all(|p| !p.statuses.is_on_international_duty())
        );
        assert!(
            data.continents[1].countries[0]
                .u21_national_team
                .squad
                .is_empty()
        );
    }

    #[test]
    fn eligibility_outside_a_cohort_follows_the_birthday() {
        let player = make_player_aged(101, 1, PlayerPositionType::Goalkeeper, 2004, 160);
        let data = world(vec![player]);
        let eligible = |day| {
            NationalTeam::collect_all_candidates_by_country_with_policy(
                &data.continents,
                day,
                &NationalSelectionPolicy::under21(),
            )
            .contains_key(&1)
        };
        assert!(eligible(d(2026, 4, 30)));
        assert!(!eligible(d(2026, 5, 1)));
    }

    #[test]
    fn elimination_releases_losers_and_awards_follow_the_registered_finalists_once() {
        let home = make_player(101, 1, PlayerPositionType::Striker);
        let away = make_player(202, 2, PlayerPositionType::Striker);
        let eliminated = make_player(303, 32, PlayerPositionType::Striker);
        let mut data = world(vec![home, away, eliminated]);
        data.continents[0]
            .countries
            .push(make_country(32, 1, "Group Exit", vec![], 5000));
        let mut edition = finals(NationalTeamLevel::Senior, 8, 0);
        edition.advance_finals(&NationalBookings::default());
        data.global_competitions.tournaments.push(edition);
        data.process_world_national_team_callups();
        assert!(
            squad(&data)
                .iter()
                .all(|p| p.statuses.has(PlayerStatusType::Int))
        );
        play_groups(&mut data.global_competitions.tournaments[0]);
        data.process_world_national_team_release();
        assert!(!squad(&data)[2].statuses.is_on_international_duty());
        assert!(
            squad(&data)[..2]
                .iter()
                .all(|p| p.statuses.has(PlayerStatusType::Int))
        );
        for round in 0..4 {
            let tournament = &mut data.global_competitions.tournaments[0];
            for index in 0..tournament.knockout[round].fixtures.len() {
                let game = &tournament.knockout[round].fixtures[index];
                let home_wins = game.home_country_id < game.away_country_id;
                tournament.record_knockout_result(
                    round,
                    index,
                    u8::from(home_wins),
                    u8::from(!home_wins),
                    None,
                );
            }
            tournament.advance_finals(&NationalBookings::default());
            if round < 3 {
                data.process_world_national_team_release();
            }
        }
        let tournament = &data.global_competitions.tournaments[0];
        let (winner, loser) = tournament.finalists().unwrap();
        assert_eq!((winner, loser), (1, 2));
        let date = tournament.knockout.last().unwrap().fixtures[0].date;
        let fixture = fixture(NationalTeamLevel::Senior);
        let raw = synth_match_result(1, 0, Some(101));
        GlobalTournamentMatch::apply(
            &mut data.continents,
            &fixture,
            &raw,
            date,
            "WC",
            "World Cup",
        );
        let winner_rating = data.continents[0].countries[0].national_team.elo_rating;
        // Replacement call-ups and a late delivery do not change who won the final.
        data.continents[0].countries[0].national_team.squad.clear();
        data.continents[1].countries[0].national_team.squad.clear();
        data.process_world_national_team_release();
        GlobalTournamentMatch::apply(
            &mut data.continents,
            &fixture,
            &raw,
            date,
            "WC",
            "World Cup",
        );
        data.process_world_national_team_release();
        assert_eq!(squad(&data)[0].player_attributes.international_apps, 1);
        assert!(squad(&data)[0].mind.career.international.champion.is_some());
        assert!(
            squad(&data)[0]
                .mind
                .career
                .international
                .eliminated
                .is_none()
        );
        assert!(
            squad(&data)[1]
                .mind
                .career
                .international
                .eliminated
                .is_some()
        );
        assert_eq!(
            data.continents[0].countries[0].national_team.elo_rating,
            winner_rating
        );
        assert_eq!(
            data.continents[0].countries[0].national_team.schedule.len(),
            1
        );
        assert!(
            squad(&data)
                .iter()
                .all(|p| !p.statuses.is_on_international_duty())
        );
        let count = |player: &Player, event| {
            player
                .happiness
                .recent_events
                .iter()
                .filter(|e| e.event_type == event)
                .count()
        };
        assert_eq!(
            count(&squad(&data)[0], HappinessEventType::NationalTeamTriumph),
            1
        );
        assert_eq!(
            count(&squad(&data)[1], HappinessEventType::NationalTeamHeartbreak),
            1
        );
        assert_eq!(
            count(&squad(&data)[2], HappinessEventType::NationalTeamTriumph),
            0
        );
    }

    #[test]
    fn replayed_u21_upset_keeps_the_senior_record_untouched() {
        let mut data = world(vec![make_player(101, 1, PlayerPositionType::Striker)]);
        let level = NationalTeamLevel::Under21;
        let fixture = fixture(level);
        let raw = synth_match_result(1, 0, Some(101));
        data.continents[0].countries[0].u21_national_team.elo_rating = 1200;
        data.continents[1].countries[0].u21_national_team.elo_rating = 1800;
        let mut home = data.continents[0].countries[0].u21_national_team.clone();
        let mut away = data.continents[1].countries[0].u21_national_team.clone();
        home.update_elo(1, 0, 1800);
        away.update_elo(0, 1, 1200);
        let senior = data.continents[0].countries[0].national_team.elo_rating;
        for _ in 0..2 {
            let result = GlobalTournamentMatch::apply(
                &mut data.continents,
                &fixture,
                &raw,
                d(2026, 6, 23),
                "U21",
                "U21 Finals",
            );
            assert_eq!(NationalTeamLevel::of_match_id(&result.id), level);
        }
        for (continent, expected) in data.continents.iter().zip([home, away]) {
            let country = &continent.countries[0];
            assert_eq!(country.u21_national_team.elo_rating, expected.elo_rating);
            assert_eq!(country.u21_national_team.schedule.len(), 1);
            assert!(country.national_team.schedule.is_empty());
        }
        assert_eq!(
            data.continents[0].countries[0].national_team.elo_rating,
            senior
        );
        let p = &squad(&data)[0];
        assert_eq!(p.player_attributes.international_apps, 0);
        assert_eq!(p.player_attributes.under_21_international_apps, 1);
        assert_eq!(p.player_attributes.under_21_international_goals, 1);
        assert_eq!(p.load.minutes_last_30, 0.0);
        assert_eq!(p.load.development_minutes_last_30, 90.0);
    }

    #[test]
    fn international_extra_time_and_injury_follow_the_player_across_clubs_and_release() {
        let mut player = make_player(101, 1, PlayerPositionType::Striker);
        player.skills.physical.match_readiness = 3.0;
        let unused = make_player(102, 1, PlayerPositionType::Goalkeeper);
        let mut data = world(vec![player, unused]);
        let fixture = fixture(NationalTeamLevel::Senior);
        let mut raw = synth_match_result(1, 0, Some(101));
        raw.left_team_players.substitutes.push(102);
        raw.player_stats.get_mut(&101).unwrap().minutes_played = 120;
        raw.physical_snapshots.insert(
            101,
            PlayerMatchPhysicalSnapshot {
                player_id: 101,
                minutes_played: 120.0,
                starting_condition: 10000,
                final_match_energy: 1900,
                high_intensity_load_hint: 0.4,
                injury: Some(InjuryGrade::Serious),
            },
        );
        let date = d(2026, 7, 1);
        for _ in 0..2 {
            GlobalTournamentMatch::apply(
                &mut data.continents,
                &fixture,
                &raw,
                date,
                "WC",
                "World Cup",
            );
        }
        assert_eq!(squad(&data)[1].load.physical_load_7, 0.0);
        assert_eq!(squad(&data)[1].player_attributes.international_apps, 0);
        let mut player = data.continents[1].countries[0].clubs[0].teams.teams[0]
            .players
            .players
            .remove(0);
        let before = player.load;
        player.apply_match_exposure(
            &raw,
            1,
            true,
            date,
            "int-20260701-1-2",
            MatchWork::Competitive,
        );
        assert_eq!(player.load, before);
        assert_eq!(player.load.minutes_last_7, 120.0);
        assert_eq!(player.load.last_match_date, Some(date));
        assert!(player.player_attributes.is_injured);
        assert!(player.skills.physical.match_readiness > 3.0);
        assert_eq!(player.player_attributes.injury_count, 1);
        assert_eq!(player.player_attributes.international_apps, 1);
        assert_eq!(player.player_attributes.international_goals, 1);
        assert_eq!(player.statistics.played, 25);
        assert_eq!(
            player
                .happiness
                .recent_events
                .iter()
                .filter(|e| e.event_type == HappinessEventType::NationalTeamDebut)
                .count(),
            1
        );
        let injury = player.player_attributes.injury_days_remaining;
        player.recover_unattached(date);
        assert_eq!(player.player_attributes.injury_days_remaining, injury);
        let tomorrow = date.succ_opt().unwrap();
        player.statuses.add(date, PlayerStatusType::Int);
        player.recover_unattached(tomorrow);
        let condition = player.player_attributes.condition;
        let readiness = player.skills.physical.match_readiness;
        player.recover_for_phase(tomorrow, SeasonPhase::PreSeason);
        player.process_match_readiness_decay(tomorrow);
        player.on_offseason_camp_day(1.0);
        player.recover_unattached(tomorrow);
        assert_eq!(player.player_attributes.injury_days_remaining, injury - 1);
        assert_eq!(player.player_attributes.condition, condition);
        assert_eq!(player.player_attributes.days_since_last_match, 1);
        assert_eq!(player.skills.physical.match_readiness, readiness);
        assert!(player.statuses.has(PlayerStatusType::Int));
        assert_eq!(player.load.last_match_date, Some(date));
    }

    #[test]
    fn preseason_requires_attendance_and_signing_does_not_repeat_recovery() {
        use crate::club::player::training::result::PlayerTrainingResult;
        for status in [PlayerStatusType::Int, PlayerStatusType::IntU21] {
            let today = d(2026, 7, 2);
            let yesterday = today.pred_opt().unwrap();
            let mut player = make_player(101, 1, PlayerPositionType::Goalkeeper);
            player.player_attributes.condition = 6000;
            player.load.last_match_date = Some(yesterday);
            player.statuses.add(yesterday, status);
            player.skills.physical.match_readiness = 4.0;
            let mut training = PlayerTrainingResult::empty(101);
            training.effects.readiness_change = 4.0;
            training.effects.physical_load_units = 10.0;
            training.apply_to_player(&mut player, today);
            player.on_offseason_camp_day(1.0);
            assert_eq!(player.skills.physical.match_readiness, 4.0);
            assert_eq!(player.load.physical_load_7, 0.0);
            player.recover_unattached(today);
            let recovered = player.player_attributes.condition;
            player.reset_on_club_change();
            player.recover_for_phase(today, SeasonPhase::PreSeason);
            assert!(player.statuses.has(status));
            assert_eq!(player.load.last_match_date, Some(yesterday));
            assert_eq!(player.player_attributes.days_since_last_match, 1);
            assert_eq!(player.player_attributes.condition, recovered);
            player.statuses.remove(status);
            player.on_offseason_camp_day(1.0);
            assert!(player.skills.physical.match_readiness > 4.0);
        }
    }

    #[test]
    fn a_dismissed_youth_uses_the_stint_clock_and_a_friendly_its_own_window() {
        let mut p = make_player(101, 1, PlayerPositionType::Striker);
        let day = d(2026, 7, 2);
        let mut raw = synth_match_result(1, 0, Some(101));
        raw.participation.stints.push(RoleStint {
            player_id: 101,
            team_id: 10,
            position: PlayerPositionType::Striker,
            from_ms: 0,
            to_ms: 37 * 60_000 + 30_000,
            exit: ExitReason::Dismissal,
        });
        for _ in 0..2 {
            p.apply_match_exposure(&raw, 10, true, day, "league-u21", MatchWork::Development);
        }
        assert!(p.load.physical_load_7 > 0.0);
        assert_eq!(p.load.development_minutes_last_30, 37.5);
        assert_eq!(p.load.minutes_last_30, 0.0);
        assert_eq!(p.load.friendly_minutes_last_30, 0.0);
        p.apply_match_exposure(
            &raw,
            10,
            true,
            day.succ_opt().unwrap(),
            "friendly",
            MatchWork::Friendly,
        );
        assert_eq!(p.load.friendly_minutes_last_30, 37.5);
        assert_eq!(p.load.minutes_last_30, 0.0);
    }
}

mod objectives {
    use super::*;
    use crate::HappinessEventType;
    use crate::club::player::mind::objective::{Action, Measure};
    use crate::club::player::mind::{EpisodeKind, MindClock, MindSituation};
    use crate::transfers::gate::{
        AppraisalConfig, OfferKind, OfferView, PlayerOfferAppraisal, PlayerStance,
    };
    use chrono::Duration;

    struct Selection {
        world: Vec<Continent>,
    }

    impl Selection {
        fn new() -> Self {
            let p = make_player_aged(101, 1, PlayerPositionType::Striker, 2007, 160);
            let club = make_club(1, vec![p]);
            let nation = make_country(1, 1, "Brazil", vec![club], 8000);
            Self {
                world: vec![make_continent(1, vec![nation])],
            }
        }

        fn player(&mut self) -> &mut Player {
            let club = &mut self.world[0].countries[0].clubs[0];
            club.teams.players_mut().next().unwrap()
        }

        fn select(&mut self, date: NaiveDate, id: u32) {
            self.world[0].countries[0].national_team.squad = vec![NationalSquadPlayer {
                player_id: id,
                club_id: 1,
                team_id: 10,
                primary_reason: CallUpReason::KeyPlayer,
                secondary_reasons: Vec::new(),
            }];
            NationalTeam::apply_callup_statuses_across_world(&mut self.world, date);
        }

        fn cap(&mut self, date: NaiveDate, level: NationalTeamLevel) {
            let mut raw = synth_match_result(1, 0, Some(101));
            raw.left_team_players
                .starter_slots
                .push((101, PlayerPositionType::DefenderLeft));
            let appearances = InternationalAppearances::collect(&raw, 1, 99, 1, 0);
            let context = InternationalMatchContext::new(date, level, "Qualifier");
            WorldInternationalStats::apply(&mut self.world, 1, 99, &appearances, &context);
        }

        fn review(&mut self, date: NaiveDate) -> PlayerStance {
            let p = self.player();
            let situation = MindSituation {
                age: 20,
                ambition: 16.0,
                starter_ratio: 0.1,
                in_first_team: true,
                appearances_tracked: 12,
                ..MindSituation::neutral()
            };
            p.review_objective(&situation, date, 1);
            PlayerStance::neutral().with_mind(&p.mind, 0.0, MindClock::day(date))
        }

        fn value(stance: &PlayerStance, on: NaiveDate, role: PlayerPositionType) -> f32 {
            let offer = OfferView {
                kind: OfferKind::Loan,
                available_from: Some(on),
                projected_role: Some(role),
                projected_shares: Some((0.75, 0.1)),
                ..OfferView::neutral()
            };
            PlayerOfferAppraisal::appraise(stance, &offer, 0.0, &AppraisalConfig::default()).utility
        }

        fn first_caps(&mut self) -> usize {
            let memories = &self.player().mind.memory().episodes;
            memories
                .iter()
                .filter(|e| e.kind == EpisodeKind::FirstCap)
                .count()
        }
    }

    #[test]
    fn national_opportunity_m08() {
        let mut world = Selection::new();
        let today = d(2027, 9, 10);
        let role = PlayerPositionType::Striker;
        let selection = d(2027, 10, 4);
        let without = world.review(today);
        assert_eq!(
            Selection::value(&without, today, role),
            Selection::value(&without, selection, role)
        );
        world.cap(today - Duration::days(4), NationalTeamLevel::Under21);
        let recent = world.review(today);
        let aim = world.player().mind.career.objective.unwrap();
        assert_eq!(aim.measure, Measure::CallUp);
        assert_eq!(aim.review, selection);
        assert!(
            Selection::value(&recent, today, role) > Selection::value(&recent, selection, role)
        );
        assert_eq!(world.first_caps(), 0);
    }

    #[test]
    fn a_loan_recall_as_an_unused_player_does_not_create_a_tournament_cap() {
        use crate::PlayerClubContract;
        let mut world = Selection::new();
        let today = d(2027, 10, 4);
        world.select(d(2027, 8, 30), 101);
        world.cap(d(2027, 9, 3), NationalTeamLevel::Senior);
        NationalTeam::release_callup_statuses_across_world(&mut world.world);
        world.player().contract_loan =
            Some(PlayerClubContract::new_loan(9000, d(2028, 6, 30), 2, 22, 1));
        world.select(today, 202);
        world.review(today);
        assert_eq!(
            world.player().mind.career.objective.unwrap().measure,
            Measure::CallUp
        );
        let recall = today + Duration::days(35);
        world.select(recall, 101);
        let p = world.player();
        assert_eq!(p.mind.career.international.recall, Some(recall));
        assert_eq!(p.mind.career.objective.unwrap().progress, 1);
        assert_eq!(p.player_attributes.international_apps, 1);
        assert!(p.mind.career.international.tournament_appearance.is_none());
    }

    #[test]
    fn national_opportunity_m09() {
        let mut world = Selection::new();
        let today = d(2027, 10, 4);
        let role = PlayerPositionType::DefenderLeft;
        world.select(d(2027, 8, 30), 101);
        world.cap(d(2027, 9, 3), NationalTeamLevel::Senior);
        NationalTeam::release_callup_statuses_across_world(&mut world.world);
        let before = world.review(today);
        world.select(today, 202);
        let after = world.review(today);
        let aim = world.player().mind.career.objective.unwrap();
        assert_eq!(aim.action, Action::PlayForSelection(Some(role)));
        assert!(Selection::value(&after, today, role) > Selection::value(&before, today, role));
        assert_eq!(
            Selection::value(&after, today, PlayerPositionType::Striker),
            Selection::value(&before, today, role)
        );
        assert_eq!(
            Selection::value(&after, aim.review, role),
            Selection::value(&before, today, role)
        );
        assert!(
            world
                .player()
                .happiness
                .has_recent_event(&HappinessEventType::NationalTeamDropped, 1)
        );
    }

    #[test]
    fn national_opportunity_m10() {
        let mut world = Selection::new();
        let today = d(2027, 10, 4);
        world.cap(d(2027, 9, 3), NationalTeamLevel::Under21);
        world.review(today - Duration::days(7));
        world.select(today, 101);
        let mut raw = synth_match_result(0, 0, None);
        raw.left_team_players.substitutes.push(101);
        let context = InternationalMatchContext::new(today, NationalTeamLevel::Senior, "Qualifier");
        let appearances = InternationalAppearances::collect(&raw, 1, 99, 0, 0);
        WorldInternationalStats::apply(&mut world.world, 1, 99, &appearances, &context);
        world.review(today);
        let p = world.player();
        assert!(
            p.happiness
                .has_recent_event(&HappinessEventType::NationalTeamCallup, 1)
        );
        assert_eq!(p.player_attributes.international_apps, 0);
        let aim = p.mind.career.objective.unwrap();
        assert_eq!((aim.measure, aim.progress), (Measure::Caps, 0));
        assert_eq!(world.first_caps(), 0);
        let debut = today + Duration::days(4);
        world.cap(debut, NationalTeamLevel::Senior);
        world.cap(debut, NationalTeamLevel::Senior);
        assert_eq!(world.player().player_attributes.international_apps, 1);
        assert_eq!(world.first_caps(), 1);
        assert_eq!(world.player().mind.career.objective.unwrap().progress, 1);
    }
}
