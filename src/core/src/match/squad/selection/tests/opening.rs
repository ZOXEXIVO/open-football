use super::*;
use crate::Club;
use crate::club::staff::perception::AbilityEstimator;
use crate::league::simulation::context::MatchdaySide;
use crate::league::simulation::matchday::{MatchdayCommitments, MatchdayPool};
use crate::r#match::{CompetitionKind, FixtureContext, Match};
use crate::transfers::tests::kit::{TestClub, TestDate, TestPlayer, TestTeam};
use crate::utils::random::engine::RandomEngine;

struct Opening {
    club: Club,
    visitor: Team,
    date: NaiveDate,
}

#[derive(Debug, PartialEq)]
struct Sheet {
    roster: TeamType,
    forwards: Vec<(u32, u8)>,
    starters: Vec<u32>,
    bench: Vec<u32>,
    minutes: u16,
}

impl Opening {
    const PROSPECT: u32 = 901;
    const LOAN: u32 = 902;

    fn new() -> Self {
        let date = TestDate::on(2026, 8, 1);
        let tactics = Tactics::new(MatchTacticType::T442);
        let lineup = |first: u32| -> Vec<Player> {
            tactics
                .positions()
                .iter()
                .enumerate()
                .map(|(i, &shirt)| {
                    TestPlayer::new(first + i as u32)
                        .on(date)
                        .position(shirt)
                        .fit()
                        .contract_until(30000, TestDate::on(2029, 6, 30))
                        .ability(138)
                        .proven()
                        .build()
                })
                .collect()
        };
        let mut main = lineup(100);
        for (i, &shirt) in tactics.positions()[..9].iter().enumerate() {
            main.push(
                TestPlayer::new(200 + i as u32)
                    .on(date)
                    .position(shirt)
                    .fit()
                    .ability(124)
                    .proven()
                    .build(),
            );
        }
        // A genuine alternative up front who also plays wide midfield.
        main[19].positions.positions.push(PlayerPosition {
            position: PlayerPositionType::ForwardRight,
            level: 17,
        });
        let mut main = TestTeam::new(20).club_id(2).players(main).build();
        main.tactics = Some(tactics.clone());
        main.staffs = StaffCollection::new(vec![TestCoach::good_youth()]);
        main.revise_coach_squad_plan(date, None);
        let shirt = PlayerPositionType::ForwardRight;
        let mut prospect = TestPlayer::new(Self::PROSPECT)
            .on(date)
            .age(18)
            .position(shirt)
            .fit()
            .ability(165)
            .build();
        TestDisplay::record_for_team(
            &mut prospect,
            date - Duration::days(5),
            shirt,
            &PlayerMatchEndStats::neutral(shirt.position_group(), 28, 7.3),
            TeamType::U19,
        );
        let feeder = TestTeam::new(21)
            .club_id(2)
            .team_type(TeamType::Second)
            .players(vec![prospect])
            .build();
        let club = TestClub::new(2).teams(vec![main, feeder]).build();
        let mut away = lineup(300);
        let mut loanee = TestPlayer::new(Self::LOAN)
            .on(date)
            .position(shirt)
            .proven()
            .fit()
            .build();
        loanee.contract_loan = Some(PlayerClubContract::new_loan(
            30000,
            TestDate::on(2027, 6, 30),
            2,
            20,
            3,
        ));
        away.push(loanee);
        let mut visitor = TestTeam::new(30).club_id(3).players(away).build();
        visitor.tactics = Some(tactics);
        Self {
            club,
            visitor,
            date,
        }
    }

    fn listed(sheet: &Sheet) -> bool {
        sheet.starters.contains(&Self::PROSPECT) || sheet.bench.contains(&Self::PROSPECT)
    }

    fn set_shortage(&mut self, shortage: bool) {
        for id in [109, 208] {
            self.club
                .teams
                .main_mut()
                .unwrap()
                .players
                .find_mut(id)
                .unwrap()
                .player_attributes
                .is_injured = shortage;
        }
    }

    fn promote_manually(&mut self) {
        let player = self.club.teams.teams[1]
            .players
            .take_player(&Self::PROSPECT)
            .unwrap();
        self.club.teams.main_mut().unwrap().players.add(player);
    }

    fn play(&self, competition: SelectionCompetition) -> Sheet {
        let team = self.club.teams.main().unwrap();
        let side = MatchdaySide {
            competition_id: None,
            team,
            club: Some(&self.club),
            opponent: &self.visitor,
            home: true,
            stakes: 0.6,
            competition,
            derby: false,
            friendly: false,
            date: self.date,
            season_matches_played: Some(0.0),
            cup_slug: None,
            bench_size: 7,
        };
        let home =
            MatchdayPool::competitive_squad(&side, &MatchdayCommitments::gather([], self.date));
        let away = self
            .visitor
            .get_enhanced_match_squad(&[], &side.selection_context());
        let starters: Vec<_> = home.main_squad.iter().map(|p| p.id).collect();
        let bench: Vec<_> = home.substitutes.iter().map(|p| p.id).collect();
        assert_eq!((starters.len(), bench.len()), (11, 7));
        assert!(!starters.contains(&Self::LOAN) && !bench.contains(&Self::LOAN));
        let kind = if competition == SelectionCompetition::League {
            CompetitionKind::League
        } else {
            CompetitionKind::Continental
        };
        let mut fixture = FixtureContext::new("opening", self.date, kind, false);
        fixture.seed = 1701;
        let result = Match::make("opening".into(), 1, "opening", home, away, fixture).play();
        let raw = result.details.unwrap();
        Sheet {
            roster: self
                .club
                .teams
                .iter()
                .find(|t| t.players.find(Self::PROSPECT).is_some())
                .unwrap()
                .team_type,
            forwards: team
                .players
                .iter()
                .filter(|p| p.position().is_forward())
                .map(|p| (p.id, AbilityEstimator::observable_level(p)))
                .collect(),
            starters,
            bench,
            minutes: raw
                .player_stats
                .get(&Self::PROSPECT)
                .map_or(0, |p| p.minutes_played),
        }
    }
}

#[test]
#[cfg_attr(not(feature = "match-stub"), ignore = "opening-window engine replay")]
fn opening_window_selection_replay() {
    let _seed = RandomEngine::hold_seed_for_test(17);
    let run = |change_hidden| {
        RandomEngine::with_country_stream(1701, || {
            let mut opening = Opening::new();
            if change_hidden {
                let prospect = opening.club.teams.teams[1]
                    .players
                    .find_mut(Opening::PROSPECT)
                    .unwrap();
                prospect.player_attributes.current_ability = 1;
                prospect.player_attributes.potential_ability = 200;
            }
            let before = opening.play(SelectionCompetition::League);
            opening.club.rebalance_squads(opening.date);
            let after = opening.play(SelectionCompetition::ContinentalCup);
            (before, after)
        })
    };
    let sheets = run(false);
    println!("seed=1701 date=2026-08-01 {sheets:?}");
    assert_eq!(sheets, run(false));
    assert_eq!(sheets, run(true));
    assert_eq!(sheets.1.roster, TeamType::Second);
    assert!(!Opening::listed(&sheets.0) && !Opening::listed(&sheets.1));
}

#[test]
#[cfg_attr(not(feature = "match-stub"), ignore = "opening-window engine replay")]
fn opening_window_calls_only_for_a_shortage_from_each_feeder() {
    let _seed = RandomEngine::hold_seed_for_test(17);
    for tier in [
        TeamType::B,
        TeamType::Second,
        TeamType::Reserve,
        TeamType::U18,
        TeamType::U19,
        TeamType::U20,
        TeamType::U21,
        TeamType::U23,
    ] {
        RandomEngine::with_country_stream(1701, || {
            let mut opening = Opening::new();
            opening.club.teams.teams[1].team_type = tier;
            assert!(
                !Opening::listed(&opening.play(SelectionCompetition::League)),
                "{tier:?}"
            );
            opening.set_shortage(true);
            let short = opening.play(SelectionCompetition::ContinentalCup);
            if tier == TeamType::Second {
                println!("shortage {short:?}");
            }
            assert!(Opening::listed(&short), "{tier:?}: {short:?}");
            assert_eq!(short.roster, tier);
            let prospect = opening.club.teams.teams[1]
                .players
                .find_mut(Opening::PROSPECT)
                .unwrap();
            prospect.is_force_match_selection = true;
            prospect.player_attributes.is_banned = true;
            let blocked = opening.play(SelectionCompetition::League);
            assert!(
                !Opening::listed(&blocked),
                "a pin cannot override suspension"
            );
            let prospect = opening.club.teams.teams[1]
                .players
                .find_mut(Opening::PROSPECT)
                .unwrap();
            prospect.player_attributes.is_banned = false;
            prospect.is_force_match_selection = false;
            opening.set_shortage(false);
            assert!(!Opening::listed(
                &opening.play(SelectionCompetition::League)
            ));
        });
    }
}

#[test]
#[cfg_attr(not(feature = "match-stub"), ignore = "opening-window engine replay")]
fn opening_window_main_fringe_returns_to_development_and_evidence_earns_a_role() {
    let _seed = RandomEngine::hold_seed_for_test(17);
    RandomEngine::with_country_stream(1701, || {
        let mut opening = Opening::new();
        opening.promote_manually();
        let p = opening
            .club
            .teams
            .main_mut()
            .unwrap()
            .players
            .find_mut(Opening::PROSPECT)
            .unwrap();
        p.plan = Some(crate::PlayerPlan::from_graduation(
            p.position().position_group(),
            opening.date,
        ));

        assert!(!Opening::listed(
            &opening.play(SelectionCompetition::ContinentalCup)
        ));
        opening.club.rebalance_squads(opening.date);
        assert!(
            opening.club.teams.teams[1]
                .players
                .contains(Opening::PROSPECT)
        );
        let p = opening.club.teams.teams[1]
            .players
            .find_mut(Opening::PROSPECT)
            .unwrap();
        TestDisplay::at_level(p, opening.date, 175);
        p.statistics.played = 8;
        opening.club.rebalance_squads(opening.date);
        let qualified = opening.play(SelectionCompetition::League);
        println!("qualified {qualified:?}");
        assert_eq!(qualified.roster, TeamType::Main);
        assert!(Opening::listed(&qualified));
    });
}

#[test]
fn opening_window_unknown_peers_exposure_and_hidden_ability() {
    use crate::club::staff::perception::{SeniorRole, SeniorStandard};
    use std::sync::Arc;
    let mut opening = Opening::new();
    let main = opening.club.teams.main_mut().unwrap();
    let date = opening.date;
    let shirt = main.players.find(109).unwrap().position();
    let known = SeniorStandard::of(main, date).at(shirt);
    for id in [109, 110] {
        main.players.find_mut(id).unwrap().statistics = Default::default();
    }
    let unknown = SeniorStandard::of(main, date);
    for id in [109, 110] {
        let p = main.players.find(id).unwrap();
        assert!(
            SeniorRole::read(p, shirt, main, date)
                .level(main, shirt)
                .is_none()
        );
    }
    let (seniors, feeders) = opening.club.teams.teams.split_at_mut(1);
    let prospect = &mut feeders[0].players.players[0];
    let mut imported = prospect.statistics.appearance_evidence()[0].clone();
    let main = &seniors[0];
    let weak = |p: &Player| unknown.admits(main, p, SeniorRole::read(p, shirt, main, date), 15);
    assert!(!weak(prospect));
    prospect.player_attributes.current_ability = 200;
    prospect.player_attributes.potential_ability = 200;
    assert!(!weak(prospect));
    let context = Arc::make_mut(&mut imported.context);
    context.team_type = Some(TeamType::Main);
    context.club_id = Some(main.club_id);
    context.team_id = Some(main.id);
    context.fixture_id = None;
    context.season = 2025;
    context.date = None;
    imported.appearances = 36;
    imported.position = None;
    imported.performance = None;
    imported.starts = None;
    imported.minutes = None;
    let main = opening.club.teams.main_mut().unwrap();
    main.players
        .find_mut(109)
        .unwrap()
        .statistics
        .add_appearance_evidence(imported);
    let p = main.players.find(109).unwrap();
    let role = SeniorRole::read(p, shirt, main, date);
    assert!(role.reading.is_none());
    let level = role.level(main, shirt).unwrap();
    assert_eq!(
        SeniorStandard::of(main, date).at(shirt),
        level,
        "the unknown fringe player cannot lower the reference"
    );
    assert!(known > 0 && level > 0);
    let unchanged = main.players.find(109).unwrap().statistics.clone();
    main.players
        .find_mut(109)
        .unwrap()
        .player_attributes
        .current_ability = 1;
    main.players
        .find_mut(109)
        .unwrap()
        .player_attributes
        .potential_ability = 1;
    assert_eq!(SeniorStandard::of(main, date).at(shirt), level);
    assert_eq!(unchanged.appearance_evidence().len(), 1);
}
