use super::*;
use crate::club::player::events::discipline::Appeal;
use crate::competitions::global::GlobalCompetitions;
use crate::competitions::rules::Registration;
use crate::competitions::{AssociationId, EditionId, ParticipantId, RoundId, TeamLevel};
use crate::continent::Continent;
use crate::country::rules::registration::DomesticSheet;
use crate::league::simulation::context::MatchdaySide;
use crate::league::simulation::matchday::{MatchdayCommitments, MatchdayPool};
use crate::r#match::{FixtureContext, Score, SelectionCompetition};
use crate::transfers::tests::kit::{TestClub, TestCountry, TestDate, TestPlayer, TestTeam};
use crate::utils::random::engine::RandomEngine;
use crate::world::SimulatorData;
use crate::{MatchTacticType, Tactics};

const MAIN: u32 = 11;
const YOUTH: u32 = 12;
const PLAYER: u32 = 70;
const LEAGUE: CompetitionId = CompetitionId::DomesticLeague(1);

struct Palermo;

impl Palermo {
    fn world(forced: bool) -> SimulatorData {
        let date = TestDate::on(2027, 5, 1);
        let mut player = TestPlayer::new(PLAYER)
            .age(19)
            .on(date)
            .position(PlayerPositionType::AttackingMidfielderCenter)
            .fit()
            .skills_match_ability()
            .build();
        player.is_force_match_selection = forced;
        let first = TestTeam::new(MAIN).name("Palermo").build();
        let youth = TestTeam::new(YOUTH)
            .team_type(TeamType::U20)
            .players(vec![player])
            .build();
        let club = TestClub::new(100).teams(vec![first, youth]).build();
        let opponent = TestClub::new(200)
            .teams(vec![TestTeam::new(21).club_id(200).build()])
            .build();
        let mut country = TestCountry::new(1)
            .code("it")
            .clubs(vec![club, opponent])
            .build();
        country.leagues.leagues[0]
            .regulations
            .yellow_card_ban_threshold = 1;
        SimulatorData::new(
            date.and_hms_opt(12, 0, 0).unwrap(),
            vec![Continent::new(1, "Europe".into(), vec![country], vec![])],
            GlobalCompetitions::new(vec![]),
        )
    }

    fn fixture(team: u32, competition: CompetitionId, day: u8) -> MatchResult {
        let cup = matches!(competition, CompetitionId::DomesticCup(_));
        let kind = if cup {
            CompetitionKind::DomesticCup
        } else {
            CompetitionKind::League
        };
        let id = format!("game-{team}-{day}");
        let date = TestDate::on(2027, 5, u32::from(day));
        let mut fixture = FixtureContext::new(&id, date, kind, false);
        fixture.identity = Some(FixtureId {
            edition: EditionId {
                competition,
                association: AssociationId::Domestic(1),
                level: TeamLevel::Senior,
                start_year: 2026,
                profile_version: 1,
            },
            round: RoundId::League {
                split: None,
                matchday: day,
            },
            leg: 1,
            home: ParticipantId::Club {
                club_id: 100,
                team_id: team,
            },
            away: ParticipantId::Club {
                club_id: 200,
                team_id: 21,
            },
        });
        let mut details = MatchResultRaw::with_match_time(90 * 60_000);
        details.fixture = Some(fixture);
        details.left_team_players.team_id = team;
        details.right_team_players.team_id = 21;
        MatchResult {
            id,
            league_id: if cup { 2 } else { 1 },
            league_slug: if cup { "cup" } else { "league" }.into(),
            home_team_id: team,
            away_team_id: 21,
            score: Score::new(team, 21),
            friendly: false,
            details: Some(details),
        }
    }

    fn apply(world: &mut SimulatorData, result: &MatchResult) {
        LeagueResult::apply_post_match_discipline(
            result,
            result.details.as_ref().unwrap(),
            CompetitionFamily::Domestic,
            world,
        );
    }

    fn caution() -> MatchResult {
        let mut result = Self::fixture(MAIN, LEAGUE, 1);
        let raw = result.details.as_mut().unwrap();
        raw.left_team_players.main.push(PLAYER);
        let mut stats = PlayerMatchEndStats::neutral(PlayerFieldPositionGroup::Midfielder, 90, 6.5);
        stats.yellow_cards = 1;
        raw.player_stats.insert(PLAYER, stats);
        result
    }

    fn remaining(world: &SimulatorData) -> u8 {
        world.player(PLAYER).unwrap().disciplinary_record.sanctions[0].remaining()
    }
}

#[test]
fn a_palermo_u20_midfielder_starts_across_seasons_and_returns_after_one_league_absence() {
    let _seed = RandomEngine::hold_seed_for_test(17);
    for caution in [true, false] {
        let replay = || {
            RandomEngine::with_country_stream(1, || {
                (Palermo::campaign(caution), RandomEngine::gen_f32())
            })
        };
        let control = replay();
        let (traced, lines) = TransferTrace::capture(PLAYER, replay);
        assert_eq!(control, traced);
        let selections: Vec<_> = lines
            .iter()
            .filter(|line| line.starts_with("selection "))
            .collect();
        assert_eq!(selections.len(), 4, "{lines:?}");
        if caution {
            assert!(
                selections[2].contains("outcome=absent reason=SuspendedInCompetition"),
                "{lines:?}"
            );
            assert!(
                lines
                    .iter()
                    .any(|line| line.contains("fixture=2027-08-03_11_21")
                        && line.contains("before=1 after=0"))
            );
        }
        assert!(selections[3].contains("outcome=start reason=forced_start"));
    }
}

impl Palermo {
    fn campaign(caution: bool) -> Vec<(Vec<u32>, Vec<u32>)> {
        let mut world = Self::world(true);
        let tactics = Tactics::new(MatchTacticType::T442);
        let squad = tactics
            .positions()
            .iter()
            .cycle()
            .take(22)
            .enumerate()
            .map(|(index, &position)| {
                TestPlayer::new(1000 + index as u32)
                    .position(position)
                    .fit()
                    .ability(130)
                    .skills_match_ability()
                    .build()
            })
            .collect();
        let team = world.team_mut(MAIN).unwrap();
        team.players.add_range(squad);
        team.tactics = Some(tactics);
        world.reconcile_indexes();
        let mut sheets = Vec::new();
        for (day, competition) in [
            (1, LEAGUE),
            (2, CompetitionId::DomesticCup(2)),
            (3, LEAGUE),
            (4, LEAGUE),
        ] {
            let date = TestDate::on(2027, if day == 1 { 5 } else { 8 }, u32::from(day));
            world.date = date.and_hms_opt(12, 0, 0).unwrap();
            let mut result = Self::fixture(MAIN, competition, day);
            let raw = result.details.as_mut().unwrap();
            let fixture = raw.fixture.as_mut().unwrap();
            fixture.date = date;
            let year = if day == 1 { 2026 } else { 2027 };
            fixture.identity.as_mut().unwrap().edition.start_year = year;
            let sheet = Self::sheet(&world, date, competition, year);
            let blocked = caution && day == 3;
            assert_eq!(sheet.main.contains(&PLAYER), !blocked, "game {day}");
            assert!(!sheet.substitutes.contains(&PLAYER));
            if blocked {
                assert!(!sheet.overlooked.contains(&PLAYER));
                assert!(
                    sheet
                        .selection_omissions
                        .iter()
                        .all(|o| o.player_id != PLAYER)
                );
            }
            for &(id, slot) in &sheet.starter_slots {
                let mut stats = PlayerMatchEndStats::neutral(slot.position_group(), 90, 6.5);
                if id == PLAYER && day == 1 && caution {
                    stats.yellow_cards = 1;
                }
                raw.player_stats.insert(id, stats);
            }
            sheets.push((sheet.main.clone(), sheet.substitutes.clone()));
            raw.left_team_players = sheet;
            LeagueResult::process_cup_match(&mut result, &mut world);
            let main = world.team(MAIN).unwrap().history_info();
            let youth = world.team(YOUTH).unwrap().history_info();
            let p = world.player_mut(PLAYER).unwrap();
            if day == 1 {
                p.on_non_senior_season_end(
                    Season::new(2026),
                    &main,
                    &youth,
                    TestDate::on(2027, 7, 1),
                );
                p.reset_season_disciplinary_state();
            }
            if blocked {
                let last = p.service.recent.last().unwrap();
                assert!(!last.eligible);
                assert_eq!(
                    last.reason,
                    Some(SelectionOmissionReason::EligibilityRuleBlock)
                );
            }
            assert!(p.is_force_match_selection);
            assert!(world.team(YOUTH).unwrap().players.contains(PLAYER));
        }
        let player = world.player(PLAYER).unwrap();
        let starts = |kind| {
            player
                .career_appearance_evidence()
                .filter(|e| e.context.team_id == Some(MAIN) && e.context.competition == Some(kind))
                .map(|e| e.starts.unwrap())
                .sum::<u16>()
        };
        assert_eq!(
            starts(AppearanceCompetition::League),
            if caution { 2 } else { 3 }
        );
        assert_eq!(starts(AppearanceCompetition::DomesticCup), 1);
        sheets
    }

    fn sheet(
        world: &SimulatorData,
        date: NaiveDate,
        competition: CompetitionId,
        year: u16,
    ) -> FieldSquad {
        let cup = competition != LEAGUE;
        let side = MatchdaySide {
            competition_id: Some(competition),
            team: world.team(MAIN).unwrap(),
            club: world.club(100),
            opponent: world.team(21).unwrap(),
            home: true,
            stakes: 0.7,
            competition: if cup {
                SelectionCompetition::DomesticCup {
                    round: 1,
                    total_rounds: 4,
                    own_reputation: 4000,
                    opponent_reputation: 4000,
                }
            } else {
                SelectionCompetition::League
            },
            derby: false,
            friendly: false,
            date,
            season_matches_played: None,
            cup_slug: cup.then_some(("cup", Some(year))),
            bench_size: 7,
        };
        FieldSquad::from_team(&MatchdayPool::competitive_squad(
            &side,
            &MatchdayCommitments::gather([], date),
        ))
    }
}

#[test]
fn suspension_trace_links_the_cup_and_the_served_league_match() {
    let mut world = Palermo::world(true);
    Palermo::apply(&mut world, &Palermo::caution());
    let (_, lines) = TransferTrace::capture(PLAYER, || {
        Palermo::apply(
            &mut world,
            &Palermo::fixture(MAIN, CompetitionId::DomesticCup(2), 2),
        );
        Palermo::apply(&mut world, &Palermo::fixture(MAIN, LEAGUE, 3));
    });
    let [cup, league] = lines.as_slice() else {
        panic!("{lines:?}");
    };
    assert!(cup.contains(
        "fixture=2027-05-02_11_21 competition=DomesticCup(2) issued_in=DomesticLeague(1)"
    ));
    assert!(cup.ends_with("served=false before=1 after=1"));
    assert!(league.contains("fixture=2027-05-03_11_21 competition=DomesticLeague(1)"));
    assert!(league.ends_with("served=true before=1 after=0"));
}

#[test]
fn a_u20_guest_serves_a_senior_caution_ban_with_or_without_a_pin() {
    for forced in [true, false] {
        let mut world = Palermo::world(forced);
        let issued = Palermo::caution();
        Palermo::apply(&mut world, &issued);
        Palermo::apply(&mut world, &issued);
        assert_eq!(Palermo::remaining(&world), 1);
        assert_eq!(
            world
                .league(1)
                .unwrap()
                .regulations
                .suspended_players
                .get(&PLAYER),
            Some(&1)
        );
        Palermo::apply(
            &mut world,
            &Palermo::fixture(MAIN, CompetitionId::DomesticCup(2), 2),
        );
        Palermo::apply(&mut world, &Palermo::fixture(YOUTH, LEAGUE, 3));
        assert_eq!(
            Palermo::remaining(&world),
            1,
            "only the senior side qualifies"
        );
        let missed = Palermo::fixture(MAIN, LEAGUE, 3);
        Palermo::apply(&mut world, &missed);
        Palermo::apply(&mut world, &missed);
        assert_eq!(Palermo::remaining(&world), 0);
        assert!(
            !world
                .league(1)
                .unwrap()
                .regulations
                .suspended_players
                .contains_key(&PLAYER)
        );
    }
}

#[test]
fn only_a_registered_absence_serves_despite_moves_and_later_assignments() {
    let mut world = Palermo::world(true);
    let issued = Palermo::caution();
    Palermo::apply(&mut world, &issued);
    let date = TestDate::on(2027, 5, 2);
    let game = issued.details.unwrap().fixture.unwrap().identity.unwrap();
    let club = world.club_mut(100).unwrap();
    // The submitted list is empty. Rejoining the same squad does not grant a place.
    let mut player = club
        .teams
        .find_mut(YOUTH)
        .unwrap()
        .players
        .take_player(&PLAYER)
        .unwrap();
    DomesticSheet::submit(
        club,
        game.edition,
        Registration::Passport { limit: 1 },
        date,
        None,
    );
    player.record_registration(100, 1, date);
    player.on_matchday_assigned(TestDate::on(2027, 5, 6), YOUTH);
    club.teams
        .main_mut()
        .unwrap()
        .players
        .add_range(vec![player]);
    world.reconcile_indexes();
    Palermo::apply(&mut world, &Palermo::fixture(MAIN, LEAGUE, 2));
    assert_eq!(Palermo::remaining(&world), 1);
    let club = world.club_mut(100).unwrap();
    DomesticSheet::submit(
        club,
        game.edition,
        Registration::English {
            senior: 0,
            unrestricted: 0,
        },
        date,
        None,
    );
    let player = club
        .teams
        .main_mut()
        .unwrap()
        .players
        .take_player(&PLAYER)
        .unwrap();
    club.teams
        .find_mut(YOUTH)
        .unwrap()
        .players
        .add_range(vec![player]);
    world.reconcile_indexes();
    for (day, ruling) in [(3, Appeal::Stayed), (4, Appeal::Enforced)] {
        world
            .player_mut(PLAYER)
            .unwrap()
            .disciplinary_record
            .ruling(game, ruling);
        Palermo::apply(&mut world, &Palermo::fixture(MAIN, LEAGUE, day));
        assert_eq!(Palermo::remaining(&world), u8::from(day == 3));
    }
}

#[test]
fn service_follows_a_new_playing_spell_even_at_the_previous_opponent() {
    for overturned in [true, false] {
        let mut world = Palermo::world(true);
        Palermo::apply(&mut world, &Palermo::caution());
        let mut player = world
            .team_mut(YOUTH)
            .unwrap()
            .players
            .take_player(&PLAYER)
            .unwrap();
        let issued = player.disciplinary_record.sanctions[0].issued;
        if overturned {
            player
                .disciplinary_record
                .ruling(issued, Appeal::Overturned);
        }
        player.record_registration(200, 1, TestDate::on(2027, 5, 3));
        world.team_mut(21).unwrap().players.add_range(vec![player]);
        world.reconcile_indexes();
        Palermo::apply(&mut world, &Palermo::fixture(MAIN, LEAGUE, 2));
        assert!(
            world.player(PLAYER).unwrap().disciplinary_record.sanctions[0]
                .served
                .is_empty()
        );
        Palermo::apply(&mut world, &Palermo::fixture(MAIN, LEAGUE, 3));
        assert_eq!(
            world.player(PLAYER).unwrap().disciplinary_record.sanctions[0]
                .served
                .len(),
            usize::from(!overturned)
        );
    }
}

#[test]
fn family_counter_uses_the_guest_side_and_never_shares_an_identified_debit() {
    let mut world = Palermo::world(false);
    let mut issued = Palermo::caution();
    issued
        .details
        .as_mut()
        .unwrap()
        .fixture
        .as_mut()
        .unwrap()
        .identity = None;
    Palermo::apply(&mut world, &issued);
    Palermo::apply(&mut world, &Palermo::caution());
    Palermo::apply(&mut world, &Palermo::fixture(MAIN, LEAGUE, 2));
    assert_eq!(Palermo::remaining(&world), 0);
    assert!(
        world
            .player(PLAYER)
            .unwrap()
            .is_suspended_in(CompetitionFamily::Domestic)
    );
    for team in [YOUTH, MAIN] {
        let mut missed = Palermo::fixture(team, LEAGUE, 3);
        missed
            .details
            .as_mut()
            .unwrap()
            .fixture
            .as_mut()
            .unwrap()
            .identity = None;
        let (_, lines) = TransferTrace::capture(PLAYER, || Palermo::apply(&mut world, &missed));
        let [line] = lines.as_slice() else {
            panic!("{lines:?}");
        };
        assert!(line.contains("family=Domestic issued_in=unknown"));
        assert!(line.ends_with(if team == MAIN {
            "served=true before=1 after=0"
        } else {
            "served=false before=1 after=1"
        }));
        assert_eq!(
            world
                .player(PLAYER)
                .unwrap()
                .is_suspended_in(CompetitionFamily::Domestic),
            team == YOUTH
        );
    }
}
