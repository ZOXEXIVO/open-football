use super::{CountryProcessCtx, LeagueResult};
use crate::club::player::statistics::TestDisplay;
use crate::club::player::statistics::{
    AppearanceCompetition, LoanReturnCause, RecruitmentExperience,
};
use crate::competitions::global::GlobalCompetitions;
use crate::continent::Continent;
use crate::continent::competitions::{CompetitionStage, CompetitionTier};
use crate::country::result::transfers::{DeferredTransfer, TransferExecutor};
use crate::country::result::{CountryResult, LoanReturnChecks};
use crate::league::{LeagueTableResult, Season};
use crate::r#match::{
    CompetitionKind, FixtureContext, MatchResult, MatchResultRaw, PlayerMatchEndStats, Score,
    SubstitutionInfo,
};
use crate::shared::indexes::CountryLookupIndex;
use crate::transfers::deal::offer::PersonalTermsOffer;
use crate::transfers::loan::StartBonus;
use crate::transfers::tests::kit::{TestClub, TestCountry, TestDate, TestPlayer, TestTeam};
use crate::world::SimulatorData;
use crate::{
    HappinessEventType, PlayerClubContract, PlayerFieldPositionGroup, PlayerPositionType,
    SimulationResult, TeamType,
};
use chrono::NaiveDate;

pub(crate) struct Madrid;

impl Madrid {
    const PLAYER: u32 = 70;
    const TEAM: u32 = 11;
    const CASTILLA: u32 = 12;
    const YOUTH: u32 = 13;
    const BORROWER: u32 = 21;
    const OPPONENT: u32 = 31;

    fn date(day: u32) -> NaiveDate {
        TestDate::on(2027, 4, day)
    }

    fn world() -> SimulatorData {
        Self::world_with_borrower(false)
    }

    fn world_with_borrower(cross_border: bool) -> SimulatorData {
        let player = TestPlayer::new(Self::PLAYER)
            .age(18)
            .on(Self::date(1))
            .build();
        let first = TestTeam::new(Self::TEAM)
            .name("Real Madrid")
            .reputation(9500)
            .build();
        let castilla = TestTeam::new(Self::CASTILLA)
            .name("Castilla")
            .team_type(TeamType::B)
            .reputation(2800)
            .build();
        let youth = TestTeam::new(Self::YOUTH)
            .name("Madrid U19")
            .team_type(TeamType::U19)
            .players(vec![player])
            .build();
        let madrid = TestClub::new(100)
            .name("Real Madrid")
            .teams(vec![first, castilla, youth])
            .build();
        let borrower = TestTeam::new(Self::BORROWER)
            .club_id(200)
            .name("Borrower")
            .reputation(5100)
            .build();
        let rival = TestTeam::new(Self::OPPONENT)
            .club_id(300)
            .name("Opponent")
            .reputation(7800)
            .build();
        let mut clubs = vec![
            madrid,
            TestClub::new(200).teams(vec![borrower]).build(),
            TestClub::new(300).teams(vec![rival]).build(),
        ];
        let away_clubs = if cross_border {
            clubs.split_off(1)
        } else {
            Vec::new()
        };
        let mut countries = vec![TestCountry::new(1).name("Spain").clubs(clubs).build()];
        if cross_border {
            countries.push(TestCountry::new(2).name("France").clubs(away_clubs).build());
        }
        SimulatorData::new(
            Self::date(1).and_hms_opt(12, 0, 0).unwrap(),
            vec![Continent::new(1, "Europe".into(), countries, vec![])],
            GlobalCompetitions::new(vec![]),
        )
    }

    fn fixture(
        home: u32,
        day: u32,
        kind: CompetitionKind,
        tournament: Option<(CompetitionTier, CompetitionStage)>,
    ) -> MatchResult {
        let id = format!("fixture-{home}-{day}");
        let mut fixture = FixtureContext::new(&id, Self::date(day), kind, tournament.is_some());
        fixture.continental_round = tournament.as_ref().map(|(_, stage)| *stage);
        let (league_id, slug) = tournament.map_or_else(
            || {
                if kind == CompetitionKind::DomesticCup {
                    (2, "copa-del-rey")
                } else {
                    (1, "spain")
                }
            },
            |(tier, _)| (tier.league_id(), tier.slug()),
        );
        let mut details = MatchResultRaw::with_match_time(90 * 60_000);
        details.fixture = Some(fixture);
        details.standard_of_football = 0.81;
        details.left_team_players.team_id = home;
        details.right_team_players.team_id = Self::OPPONENT;
        let score = Score::new(home, Self::OPPONENT);
        MatchResult {
            id,
            league_id,
            league_slug: slug.to_owned(),
            home_team_id: home,
            away_team_id: Self::OPPONENT,
            details: Some(details),
            score,
            friendly: kind == CompetitionKind::Friendly,
        }
    }

    fn cameo(result: &mut MatchResult, minutes: u16) {
        let raw = result.details.as_mut().unwrap();
        raw.left_team_players.substitutes.push(Self::PLAYER);
        raw.left_team_players
            .substitute_entered(Self::PLAYER, PlayerPositionType::WingbackLeft);
        raw.substitutions.push(SubstitutionInfo {
            team_id: result.home_team_id,
            player_in_id: Self::PLAYER,
            player_out_id: 999,
            match_time_ms: u64::from(90 - minutes) * 60_000,
            reason: Default::default(),
            break_ms: 0,
        });
    }

    fn start(result: &mut MatchResult, minutes: u16) {
        let raw = result.details.as_mut().unwrap();
        raw.left_team_players.main.push(Self::PLAYER);
        raw.left_team_players
            .starter_slots
            .push((Self::PLAYER, PlayerPositionType::ForwardCenter));
        raw.player_stats.insert(
            Self::PLAYER,
            PlayerMatchEndStats::neutral(PlayerFieldPositionGroup::Forward, minutes, 6.5),
        );
    }

    fn play(world: &mut SimulatorData, result: &mut MatchResult) {
        world.date = result
            .details
            .as_ref()
            .unwrap()
            .fixture
            .unwrap()
            .date
            .and_time(world.date.time());
        LeagueResult::process_cup_match(result, world);
    }

    pub(crate) fn recruitment_evidence(
        tournament: Option<(CompetitionTier, CompetitionStage)>,
        minutes: &[u16],
        start: bool,
        as_of: NaiveDate,
    ) -> RecruitmentExperience {
        let player = Self::recruitment_player(tournament, minutes, start);
        RecruitmentExperience::read(&player, as_of)
    }

    pub(crate) fn recruitment_player(
        tournament: Option<(CompetitionTier, CompetitionStage)>,
        minutes: &[u16],
        start: bool,
    ) -> crate::Player {
        Self::recruitment_player_in(tournament, minutes, start, 2027)
    }

    pub(crate) fn recruitment_player_in(
        tournament: Option<(CompetitionTier, CompetitionStage)>,
        minutes: &[u16],
        start: bool,
        year: i32,
    ) -> crate::Player {
        let mut world = Self::world();
        for (i, &minutes) in minutes.iter().enumerate() {
            let kind = if tournament.is_some() {
                CompetitionKind::Continental
            } else {
                CompetitionKind::League
            };
            let day = 2 + i as u32;
            let mut result = Self::fixture(Self::TEAM, day, kind, tournament.clone());
            result
                .details
                .as_mut()
                .unwrap()
                .fixture
                .as_mut()
                .unwrap()
                .date = TestDate::on(year, 4, day);
            if start {
                Self::start(&mut result, minutes);
            } else {
                Self::cameo(&mut result, minutes);
            }
            Self::play(&mut world, &mut result);
        }
        let mut player = world
            .team_mut(Self::YOUTH)
            .unwrap()
            .players
            .take_player(&Self::PLAYER)
            .unwrap();
        TestDisplay::preseason(&mut player, TestDate::on(year, 1, 1), 110);
        player
    }

    pub(crate) fn returned_recruit(
        tournament: Option<(CompetitionTier, CompetitionStage)>,
    ) -> crate::Player {
        let mut world = Self::world();
        let home = world.team(Self::TEAM).unwrap().history_info();
        let away = world.team(Self::BORROWER).unwrap().history_info();
        let mut player = world
            .team_mut(Self::YOUTH)
            .unwrap()
            .players
            .take_player(&Self::PLAYER)
            .unwrap();
        player.on_loan(&home, &away, 0.0, Self::date(1));
        player.contract_loan = Some(PlayerClubContract::new_loan(
            10_000,
            Self::date(6),
            100,
            Self::TEAM,
            200,
        ));
        world.team_mut(Self::BORROWER).unwrap().players.add(player);
        world.reconcile_indexes();
        for (day, minutes) in [(2, 8), (3, 3)] {
            let kind = if tournament.is_some() {
                CompetitionKind::Continental
            } else {
                CompetitionKind::League
            };
            let mut result = Self::fixture(Self::BORROWER, day, kind, tournament.clone());
            Self::cameo(&mut result, minutes);
            Self::play(&mut world, &mut result);
        }
        let mut player = world
            .team_mut(Self::BORROWER)
            .unwrap()
            .players
            .take_player(&Self::PLAYER)
            .unwrap();
        player.close_loan_evidence(200, Self::date(6));
        player.on_loan_return(&away, &home, Self::date(6), LoanReturnCause::EndOfSpell);
        player.contract_loan = None;
        TestDisplay::preseason(&mut player, Self::date(1), 110);
        player
    }

    fn totals(world: &SimulatorData, team: u32) -> (u16, u16, u32) {
        world
            .player(Self::PLAYER)
            .unwrap()
            .career_appearance_evidence()
            .filter(|e| e.context.team_id == Some(team))
            .fold((0, 0, 0), |(apps, starts, mins), e| {
                (
                    apps + e.appearances,
                    starts + e.starts.unwrap(),
                    mins + e.minutes.unwrap(),
                )
            })
    }
}

#[test]
fn loan_fees_settle_from_the_contract_on_starts_and_cameos() {
    for editor in [true, false] {
        let mut world = Madrid::world();
        let date = world.date.date();
        let p = world.player_mut(Madrid::PLAYER).unwrap();
        p.contract = Some(PlayerClubContract::new(77_600, TestDate::on(2029, 6, 30)));
        if editor {
            TransferExecutor::editor_loan(&mut world, Madrid::PLAYER, 200, 1).unwrap();
        } else {
            let mut deal =
                DeferredTransfer::unnegotiated(Madrid::PLAYER, 1, 100, 1, 200, 0.0, 0, None);
            deal.is_loan = true;
            assert!(TransferExecutor::one(&mut world, &deal, date));
            world.reconcile_indexes();
        }
        let contract = world
            .player(Madrid::PLAYER)
            .unwrap()
            .contract_loan
            .as_ref()
            .unwrap();
        let full = i64::from(contract.loan_fee_for_appearance(true));
        let cameo = i64::from(contract.loan_fee_for_appearance(false));
        if editor {
            assert_eq!((full, cameo), (0, 0));
        } else {
            assert!(full > cameo && cameo > 0);
        }
        for (day, expected, starts, subs) in [(2, full, 1, 0), (3, full + cameo, 1, 1)] {
            let mut result = Madrid::fixture(Madrid::BORROWER, day, CompetitionKind::League, None);
            if day == 2 {
                Madrid::start(&mut result, 90);
            } else {
                Madrid::cameo(&mut result, 18);
            }
            Madrid::play(&mut world, &mut result);
            assert_eq!(
                world.club(100).unwrap().finance.balance.expense_loan_fees,
                expected
            );
            assert_eq!(
                world.club(200).unwrap().finance.balance.income_loan_fees,
                expected
            );
            let stats = &world.player(Madrid::PLAYER).unwrap().statistics;
            assert_eq!((stats.played, stats.played_subs), (starts, subs));
        }
    }
}

#[test]
fn a_start_bonus_stays_separate_from_the_contract_fee_and_ends_at_its_limit() {
    let mut world = Madrid::world();
    let date = world.date.date();
    world.player_mut(Madrid::PLAYER).unwrap().contract =
        Some(PlayerClubContract::new(77_600, TestDate::on(2029, 6, 30)));
    let mut deal = DeferredTransfer::unnegotiated(Madrid::PLAYER, 1, 100, 1, 200, 0.0, 0, None);
    deal.is_loan = true;
    deal.personal_terms = Some(PersonalTermsOffer {
        loan_match_fee: Some(1_000),
        loan_start_bonus: Some(StartBonus {
            per_start: 300,
            limit: 600,
        }),
        ..Default::default()
    });
    assert!(TransferExecutor::one(&mut world, &deal, date));
    world.reconcile_indexes();
    for (day, starter, expected) in [
        (2, true, 1300),
        (3, false, 1700),
        (4, true, 3000),
        (5, true, 4000),
    ] {
        let mut result = Madrid::fixture(Madrid::BORROWER, day, CompetitionKind::League, None);
        if starter {
            Madrid::start(&mut result, 90);
        } else {
            Madrid::cameo(&mut result, 18);
        }
        for _ in 0..2 {
            Madrid::play(&mut world, &mut result.clone());
            assert_eq!(
                world.club(100).unwrap().finance.balance.expense_loan_fees,
                expected
            );
            assert_eq!(
                world.club(200).unwrap().finance.balance.income_loan_fees,
                expected
            );
        }
    }
}

#[test]
fn a_domestic_league_appearance_settles_both_sides_of_a_foreign_loan_fee_once() {
    let mut world = Madrid::world_with_borrower(true);
    let p = world.player_mut(Madrid::PLAYER).unwrap();
    p.contract = Some(PlayerClubContract::new(77_600, TestDate::on(2029, 6, 30)));
    let mut deal = DeferredTransfer::unnegotiated(Madrid::PLAYER, 1, 100, 2, 200, 0.0, 0, None);
    deal.is_loan = true;
    deal.personal_terms = Some(PersonalTermsOffer {
        loan_start_bonus: Some(StartBonus {
            per_start: 300,
            limit: 600,
        }),
        ..Default::default()
    });
    let date = world.date.date();
    assert!(TransferExecutor::one(&mut world, &deal, date));
    world.reconcile_indexes();
    let fee = world
        .player(Madrid::PLAYER)
        .unwrap()
        .contract_loan
        .as_ref()
        .unwrap()
        .loan_fee_for_appearance(true);
    assert!(fee > 0);

    for day in 2..=4 {
        let mut result = Madrid::fixture(Madrid::BORROWER, day, CompetitionKind::League, None);
        Madrid::start(&mut result, 90);
        world.date = Madrid::date(day).and_time(world.date.time());
        let starts = i64::from(day - 1);
        let expected = i64::from(fee) * starts + 300 * starts.min(2);
        // Replay on both sides of the world drain.
        for _ in 0..2 {
            let previous = world.club(200).unwrap().finance.balance.income_loan_fees;
            let mut country_result = CountryResult::new(2, Vec::new(), Vec::new());
            let country = &mut world.continents[0].countries[1];
            let lookup = CountryLookupIndex::build(country);
            let mut ctx = CountryProcessCtx {
                country,
                date: world.date,
                country_info_ref: &world.country_info,
                indexes_ref: world.indexes.as_ref(),
                deferred: &mut country_result.deferred_global_ops,
                lookup: Some(&lookup),
            };
            for _ in 0..2 {
                LeagueResult::with_match_result(1, LeagueTableResult {}, vec![result.clone()])
                    .process_local(&mut ctx, &mut Vec::new());
            }
            assert_eq!(
                world.club(200).unwrap().finance.balance.income_loan_fees,
                previous
            );
            country_result.process(
                &mut world,
                &mut SimulationResult::new(),
                &LoanReturnChecks::All,
            );
            assert_eq!(
                world.club(100).unwrap().finance.balance.expense_loan_fees,
                expected
            );
            assert_eq!(
                world.club(200).unwrap().finance.balance.income_loan_fees,
                expected
            );
        }
    }
}

#[test]
fn the_start_bonus_follows_the_borrowing_senior_side_only() {
    let mut world = Madrid::world();
    let date = world.date.date();
    world.player_mut(Madrid::PLAYER).unwrap().contract =
        Some(PlayerClubContract::new(77_600, TestDate::on(2029, 6, 30)));
    let mut deal = DeferredTransfer::unnegotiated(Madrid::PLAYER, 1, 100, 1, 200, 0.0, 0, None);
    deal.is_loan = true;
    deal.personal_terms = Some(PersonalTermsOffer {
        loan_match_fee: Some(1_000),
        loan_start_bonus: Some(StartBonus {
            per_start: 300,
            limit: 600,
        }),
        ..Default::default()
    });
    assert!(TransferExecutor::one(&mut world, &deal, date));
    world.reconcile_indexes();
    for (day, team, kind) in [
        (2, Madrid::YOUTH, CompetitionKind::League),
        (3, Madrid::CASTILLA, CompetitionKind::League),
        (4, Madrid::TEAM, CompetitionKind::DomesticCup),
        (5, Madrid::BORROWER, CompetitionKind::Friendly),
        (6, Madrid::BORROWER, CompetitionKind::International),
        (7, Madrid::BORROWER, CompetitionKind::League),
        (8, Madrid::BORROWER, CompetitionKind::DomesticCup),
    ] {
        let mut result = Madrid::fixture(team, day, kind, None);
        if day == 7 {
            result
                .details
                .as_mut()
                .unwrap()
                .left_team_players
                .substitutes
                .push(Madrid::PLAYER);
        } else {
            Madrid::start(&mut result, 90);
        }
        Madrid::play(&mut world, &mut result);
        let contract = world
            .player(Madrid::PLAYER)
            .unwrap()
            .contract_loan
            .as_ref()
            .unwrap();
        assert_eq!(
            contract.loan_payments.as_ref().unwrap().earned,
            if day == 8 { 300 } else { 0 }
        );
    }
}

#[test]
fn football_audit_returning_loanee_keeps_the_cup_draw_year_across_a_ledger_drain() {
    let mut world = Madrid::world();
    let borrowing = world.team(Madrid::TEAM).unwrap().history_info();
    let parent = world.team(Madrid::BORROWER).unwrap().history_info();
    let mut tie = Madrid::fixture(Madrid::TEAM, 2, CompetitionKind::DomesticCup, None);
    tie.details
        .as_mut()
        .unwrap()
        .fixture
        .as_mut()
        .unwrap()
        .cup_edition = Some(2027);
    Madrid::cameo(&mut tie, 17);
    Madrid::play(&mut world, &mut tie);
    let player = world.player_mut(Madrid::PLAYER).unwrap();
    player.on_loan_return(
        &borrowing,
        &parent,
        Madrid::date(5),
        LoanReturnCause::EndOfSpell,
    );
    assert!(player.cup_statistics_by_competition.is_empty());
    assert!(player.cup_tied_for(
        "copa-del-rey",
        Some(2027),
        Some(200),
        &parent.slug,
        Madrid::date(6)
    ));
    assert!(!player.cup_tied_for(
        "copa-del-rey",
        Some(2028),
        Some(200),
        &parent.slug,
        Madrid::date(6)
    ));
}

#[test]
fn football_audit_called_up_cup_substitute_is_tied_to_the_fielding_club() {
    let mut world = Madrid::world();
    let mut tie = Madrid::fixture(Madrid::TEAM, 2, CompetitionKind::DomesticCup, None);
    tie.details
        .as_mut()
        .unwrap()
        .fixture
        .as_mut()
        .unwrap()
        .cup_edition = Some(2026);
    Madrid::cameo(&mut tie, 17);
    Madrid::play(&mut world, &mut tie);
    let player = world.player(Madrid::PLAYER).unwrap();
    assert!(
        player.cup_tied_for(
            "copa-del-rey",
            Some(2026),
            Some(200),
            "borrower",
            Madrid::date(5)
        ),
        "seventeen minutes for Madrid must bar the new club in the same edition"
    );
    assert!(!player.cup_tied_for(
        "copa-del-rey",
        Some(2026),
        Some(100),
        "castilla",
        Madrid::date(5)
    ));
    assert!(!player.cup_tied_for(
        "copa-del-rey",
        Some(2027),
        Some(200),
        "borrower",
        Madrid::date(5)
    ));
    assert!(!player.cup_tied_for(
        "another-cup",
        Some(2026),
        Some(200),
        "borrower",
        Madrid::date(5)
    ));
}

#[test]
fn madrid_and_castilla_keep_the_football_they_fielded_through_release_and_rollover() {
    let mut world = Madrid::world();
    let parent = world.team(Madrid::TEAM).unwrap().history_info();
    let borrower = world.team(Madrid::BORROWER).unwrap().history_info();
    let new_team = world.team(Madrid::OPPONENT).unwrap().history_info();
    let mut cup_reputation = 0;
    for (day, team, kind, minutes) in [
        (2, Madrid::TEAM, CompetitionKind::League, 8),
        (3, Madrid::TEAM, CompetitionKind::DomesticCup, 3),
        (4, Madrid::CASTILLA, CompetitionKind::League, 44),
        (5, Madrid::TEAM, CompetitionKind::Friendly, 30),
        (6, Madrid::YOUTH, CompetitionKind::League, 25),
        (7, Madrid::TEAM, CompetitionKind::International, 7),
    ] {
        let mut result = Madrid::fixture(team, day, kind, None);
        if kind == CompetitionKind::DomesticCup {
            cup_reputation = world.team(team).unwrap().reputation.world;
        }
        Madrid::cameo(&mut result, minutes);
        Madrid::play(&mut world, &mut result);
        Madrid::play(&mut world, &mut result);
    }
    assert_eq!(Madrid::totals(&world, Madrid::TEAM), (2, 0, 11));
    assert_eq!(Madrid::totals(&world, Madrid::CASTILLA), (1, 0, 44));
    let player = world.player(Madrid::PLAYER).unwrap();
    assert_eq!(player.career_appearance_evidence().count(), 3);
    let cup = player
        .career_appearance_evidence()
        .find(|e| e.context.competition == Some(AppearanceCompetition::DomesticCup))
        .unwrap();
    assert_eq!(
        (
            cup.context.side.name.as_str(),
            cup.context.competition_slug.as_str(),
            cup.context.side.reputation
        ),
        ("Real Madrid", "copa-del-rey", cup_reputation)
    );
    let player = world.player_mut(Madrid::PLAYER).unwrap();
    player.on_loan(&parent, &borrower, 0.0, Madrid::date(8));
    player.contract_loan = Some(PlayerClubContract::new_loan(
        100,
        Madrid::date(21),
        100,
        Madrid::TEAM,
        200,
    ));
    for day in 9..15 {
        let mut fixture = Madrid::fixture(Madrid::BORROWER, day, CompetitionKind::League, None);
        Madrid::start(&mut fixture, 60);
        Madrid::play(&mut world, &mut fixture);
    }
    let player = world.player_mut(Madrid::PLAYER).unwrap();
    player.on_loan_return(
        &borrower,
        &parent,
        Madrid::date(16),
        LoanReturnCause::EndOfSpell,
    );
    player.contract_loan = None;
    player.on_release(&parent, Madrid::date(17));
    player.on_free_agent_signing(&new_team, Madrid::date(20));
    player.on_season_end(Season::new(2026), &new_team, TestDate::on(2027, 7, 1));
    assert_eq!(Madrid::totals(&world, Madrid::TEAM), (2, 0, 11));
    assert_eq!(Madrid::totals(&world, Madrid::CASTILLA), (1, 0, 44));
    assert_eq!(Madrid::totals(&world, Madrid::BORROWER), (6, 6, 360));
    let player = world.player(Madrid::PLAYER).unwrap();
    let public: Vec<_> = player.public_appearances(Madrid::date(10)).collect();
    let loans: Vec<_> = public.iter().filter(|e| e.is_loan).collect();
    assert_eq!(loans.len(), 2);
    assert!(loans.iter().all(|e| e.minutes == Some(60)
        && e.position == Some(PlayerPositionType::ForwardCenter)
        && e.context.team_id == Some(Madrid::BORROWER)
        && e.context.opponent_team_id == Some(Madrid::OPPONENT)
        && e.performance.is_some_and(|p| p.rating.is_some())));
    assert!(
        public
            .iter()
            .any(|e| e.position == Some(PlayerPositionType::WingbackLeft)
                && e.context.team_type == Some(TeamType::U19))
    );
    assert!(
        public
            .iter()
            .any(|e| e.context.competition == Some(AppearanceCompetition::Friendly))
    );
    assert_eq!(
        world
            .player(Madrid::PLAYER)
            .unwrap()
            .career_appearance_evidence()
            .count(),
        9
    );
}

#[test]
fn continental_rounds_follow_entries_and_keep_both_legs_at_the_borrower() {
    let mut world = Madrid::world();
    let borrower = world.team(Madrid::BORROWER).unwrap().history_info();
    let parent = world.team(Madrid::TEAM).unwrap().history_info();
    let player = world.player_mut(Madrid::PLAYER).unwrap();
    player.on_loan(&parent, &borrower, 0.0, Madrid::date(1));
    player.contract_loan = Some(PlayerClubContract::new_loan(
        100,
        Madrid::date(25),
        100,
        Madrid::TEAM,
        200,
    ));
    for (day, tier, round, role) in [
        (
            2,
            CompetitionTier::EuropaLeague,
            CompetitionStage::QuarterFinals,
            Some((false, 10)),
        ),
        (
            3,
            CompetitionTier::EuropaLeague,
            CompetitionStage::QuarterFinals,
            Some((true, 65)),
        ),
        (
            4,
            CompetitionTier::ChampionsLeague,
            CompetitionStage::GroupStage,
            Some((false, 0)),
        ),
        (
            5,
            CompetitionTier::ChampionsLeague,
            CompetitionStage::SemiFinals,
            None,
        ),
        (
            6,
            CompetitionTier::ChampionsLeague,
            CompetitionStage::Final,
            None,
        ),
        (
            7,
            CompetitionTier::CopaLibertadores,
            CompetitionStage::RoundOf16,
            Some((true, 60)),
        ),
    ] {
        let mut result = Madrid::fixture(
            Madrid::BORROWER,
            day,
            CompetitionKind::Continental,
            Some((tier, round)),
        );
        match role {
            Some((true, minutes)) => Madrid::start(&mut result, minutes),
            Some((false, minutes)) => Madrid::cameo(&mut result, minutes),
            None => result
                .details
                .as_mut()
                .unwrap()
                .left_team_players
                .substitutes
                .push(Madrid::PLAYER),
        }
        let opponent_standing = world.team(Madrid::OPPONENT).unwrap().reputation.world;
        Madrid::play(&mut world, &mut result);
        Madrid::play(&mut world, &mut result);
        if role.is_some() {
            let evidence = world
                .player(Madrid::PLAYER)
                .unwrap()
                .career_appearance_evidence()
                .find(|e| e.context.fixture_id.as_deref() == Some(&result.id))
                .unwrap();
            assert_eq!(
                evidence.context.opponent_reputation,
                Some(opponent_standing)
            );
        }
    }
    let player = world.player_mut(Madrid::PLAYER).unwrap();
    player.on_season_end(Season::new(2026), &borrower, TestDate::on(2027, 7, 1));
    let rows: Vec<_> = player.career_appearance_evidence().collect();
    assert_eq!(rows.len(), 4);
    let europa: Vec<_> = rows
        .iter()
        .filter(|e| e.context.competition_slug == CompetitionTier::EuropaLeague.slug())
        .collect();
    assert_eq!(europa.len(), 2);
    assert_eq!(europa.iter().map(|e| e.minutes.unwrap()).sum::<u32>(), 75);
    assert_eq!(europa.iter().map(|e| e.starts.unwrap()).sum::<u16>(), 1);
    assert!(
        europa
            .iter()
            .all(|e| e.context.round == Some(CompetitionStage::QuarterFinals))
    );
    assert_ne!(europa[0].context.fixture_id, europa[1].context.fixture_id);
    assert!(rows.iter().all(|e| e.is_loan
        && e.context.team_id == Some(Madrid::BORROWER)
        && e.context.club_id == Some(200)
        && e.context.opponent_team_id == Some(Madrid::OPPONENT)
        && e.context.standard == Some(0.81)));
    let champions = rows
        .iter()
        .find(|e| e.context.competition_slug == CompetitionTier::ChampionsLeague.slug())
        .unwrap();
    assert_eq!(
        (champions.context.round, champions.minutes),
        (Some(CompetitionStage::GroupStage), Some(0))
    );
    let libertadores = rows
        .iter()
        .find(|e| e.context.competition_slug == CompetitionTier::CopaLibertadores.slug())
        .unwrap();
    assert_eq!(
        (libertadores.context.round, libertadores.minutes),
        (Some(CompetitionStage::RoundOf16), Some(60))
    );
    assert_eq!(
        player
            .happiness
            .recent_events
            .iter()
            .filter(|e| e.event_type == HappinessEventType::SeniorDebut)
            .count(),
        1
    );
}

#[test]
fn an_unrated_entry_with_unknown_time_is_distinct_from_an_unused_place() {
    let mut world = Madrid::world();
    let mut result = Madrid::fixture(Madrid::TEAM, 2, CompetitionKind::League, None);
    result
        .details
        .as_mut()
        .unwrap()
        .left_team_players
        .substitutes
        .push(Madrid::PLAYER);
    Madrid::play(&mut world, &mut result);
    assert_eq!(
        world
            .player(Madrid::PLAYER)
            .unwrap()
            .career_appearance_evidence()
            .count(),
        0
    );
    let mut next = Madrid::fixture(Madrid::TEAM, 3, CompetitionKind::League, None);
    let raw = next.details.as_mut().unwrap();
    raw.left_team_players.substitutes = vec![Madrid::PLAYER];
    raw.left_team_players.substitutes_used = vec![Madrid::PLAYER, Madrid::PLAYER];
    let mut score_only = next.copy_without_data_positions();
    score_only.details = None;
    LeagueResult::process_cup_match(&mut score_only, &mut world);
    Madrid::play(&mut world, &mut next);
    Madrid::play(&mut world, &mut next);
    let player = world.player(Madrid::PLAYER).unwrap();
    let evidence: Vec<_> = player.career_appearance_evidence().collect();
    assert_eq!(evidence.len(), 1);
    assert_eq!((evidence[0].starts, evidence[0].minutes), (Some(0), None));
    assert!(evidence[0].position.is_none() && evidence[0].performance.is_none());
    assert_eq!(player.statistics.rating_matches, 0);
    assert!(
        !player
            .happiness
            .recent_events
            .iter()
            .any(|e| e.event_type == HappinessEventType::FanCriticism)
    );
    assert_eq!(
        world
            .team(Madrid::TEAM)
            .unwrap()
            .match_history
            .items()
            .len(),
        2
    );
}

#[test]
fn a_reissued_match_grade_replaces_its_source_after_a_season_rollover() {
    let mut world = Madrid::world();
    let mut result = Madrid::fixture(Madrid::TEAM, 2, CompetitionKind::League, None);
    Madrid::start(&mut result, 81);
    Madrid::play(&mut world, &mut result);
    let parent = world.team(Madrid::TEAM).unwrap().history_info();
    world.player_mut(Madrid::PLAYER).unwrap().on_season_end(
        Season::new(2026),
        &parent,
        TestDate::on(2027, 7, 1),
    );
    result
        .details
        .as_mut()
        .unwrap()
        .player_stats
        .get_mut(&Madrid::PLAYER)
        .unwrap()
        .match_rating = 8.4;
    Madrid::play(&mut world, &mut result);
    Madrid::play(&mut world, &mut result);
    let player = world.player(Madrid::PLAYER).unwrap();
    let rows: Vec<_> = player.public_appearances(Madrid::date(3)).collect();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].performance.unwrap().rating, Some(8.4));
    assert_eq!(rows[0].minutes, Some(81));
    assert_eq!(
        world
            .team(Madrid::TEAM)
            .unwrap()
            .match_history
            .items()
            .len(),
        1
    );
}

#[test]
fn selection_changes_stored_belief_before_incidents_and_survives_to_the_next_kickoff() {
    let mut world = Madrid::world();
    let read = |world: &SimulatorData| {
        world
            .player(Madrid::PLAYER)
            .unwrap()
            .mind
            .competitive
            .self_belief()
    };
    let initial = read(&world);
    let mut second = initial;
    for day in 1..=2 {
        let before = read(&world);
        let mut fixture = Madrid::fixture(Madrid::TEAM, day, CompetitionKind::League, None);
        Madrid::cameo(&mut fixture, 3);
        Madrid::play(&mut world, &mut fixture);
        second = read(&world);
        assert!(second > before);
        Madrid::play(&mut world, &mut fixture);
        assert_eq!(read(&world), second);
    }
    let mut start = Madrid::fixture(Madrid::TEAM, 3, CompetitionKind::League, None);
    Madrid::start(&mut start, 82);
    start
        .details
        .as_mut()
        .unwrap()
        .player_stats
        .get_mut(&Madrid::PLAYER)
        .unwrap()
        .match_rating = 0.0;
    let mut debut = Madrid::world();
    Madrid::play(&mut debut, &mut start);
    let long_start_lift = read(&debut) - initial;
    assert!(long_start_lift > second - initial);
    for day in 3..22 {
        let mut fixture = Madrid::fixture(Madrid::TEAM, day, CompetitionKind::League, None);
        Madrid::cameo(&mut fixture, 3);
        Madrid::play(&mut world, &mut fixture);
    }
    let regular = read(&world);
    let mut familiar = Madrid::fixture(Madrid::TEAM, 22, CompetitionKind::League, None);
    Madrid::start(&mut familiar, 82);
    familiar
        .details
        .as_mut()
        .unwrap()
        .player_stats
        .get_mut(&Madrid::PLAYER)
        .unwrap()
        .match_rating = 0.0;
    Madrid::play(&mut world, &mut familiar);
    let familiar_lift = read(&world) - regular;
    assert!(familiar_lift < long_start_lift);
    let mut european = Madrid::fixture(
        Madrid::TEAM,
        23,
        CompetitionKind::Continental,
        Some((
            CompetitionTier::EuropaLeague,
            CompetitionStage::QuarterFinals,
        )),
    );
    Madrid::start(&mut european, 82);
    european
        .details
        .as_mut()
        .unwrap()
        .player_stats
        .get_mut(&Madrid::PLAYER)
        .unwrap()
        .match_rating = 0.0;
    let before = read(&world);
    Madrid::play(&mut world, &mut european);
    assert!(read(&world) - before > familiar_lift);
    let mut empty = Madrid::fixture(Madrid::TEAM, 24, CompetitionKind::League, None);
    empty
        .details
        .as_mut()
        .unwrap()
        .left_team_players
        .substitutes
        .push(Madrid::PLAYER);
    let before = read(&world);
    Madrid::play(&mut world, &mut empty);
    assert_eq!(read(&world), before);
    let mut error_world = Madrid::world();
    let mut error = Madrid::fixture(Madrid::TEAM, 2, CompetitionKind::League, None);
    Madrid::cameo(&mut error, 3);
    let mut line = PlayerMatchEndStats::neutral(PlayerFieldPositionGroup::Forward, 3, 0.0);
    line.errors_leading_to_goal = 1;
    error
        .details
        .as_mut()
        .unwrap()
        .player_stats
        .insert(Madrid::PLAYER, line);
    Madrid::play(&mut error_world, &mut error);
    assert!(read(&error_world) < initial);
    let parent = error_world.team(Madrid::TEAM).unwrap().history_info();
    let player = error_world.player_mut(Madrid::PLAYER).unwrap();
    let after_error = player.mind.competitive.self_belief();
    player.on_season_end(Season::new(2026), &parent, TestDate::on(2027, 7, 1));
    assert!(player.seed_assurance_from_career(|_| 0.81));
    player.on_release(&parent, TestDate::on(2027, 7, 2));
    player.on_free_agent_signing(&parent, TestDate::on(2027, 8, 1));
    assert_eq!(
        player
            .kickoff_mind(Some(TestDate::on(2027, 8, 3)))
            .self_belief,
        after_error
    );
}
