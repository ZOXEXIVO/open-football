use super::{LoanHistoryFixtures as Fx, *};
use crate::club::player::statistics::TestDisplay;
use crate::club::staff::coach::{PlanFloor, ShareClimate};
use crate::country::result::CountryResult;
use crate::r#match::squad::selection::SelectionContext;
use crate::transfers::tests::kit::TestCountry;
use crate::utils::random::engine::RandomEngine;
use crate::{MatchTacticType, Tactics};

#[test]
fn editor_loan_registers_once_at_home_and_abroad() {
    for foreign in [false, true] {
        let (mut data, _) = Fx::world(true);
        let date = data.date.date();
        let owner_country = if foreign { 2 } else { 1 };
        if foreign {
            let owner = data.continents[0].countries[0].clubs.remove(0);
            data.continents[0]
                .countries
                .push(TestCountry::new(2).clubs(vec![owner]).build());
            data.reconcile_indexes();
        }
        let player = data.player_mut(500).unwrap();
        player.statistics.played = 4;
        player.contract = Some(PlayerClubContract::new(77_600, date));
        assert_eq!(
            TransferExecutor::editor_loan(&mut data, 500, 200, 1),
            Err(LoanEditError::InvalidLoan)
        );
        let player = data.player_mut(500).unwrap();
        assert_eq!(player.contract.as_ref().unwrap().expiration, date);
        let renewed = Fx::d(2027, 12, 31);
        player.contract = Some(PlayerClubContract::new(77_600, renewed));
        TransferExecutor::editor_loan(&mut data, 500, 200, 1).unwrap();
        let borrower = data.club(200).unwrap();
        let player = borrower.teams.main().unwrap().players.find(500).unwrap();
        let loan = player.contract_loan.as_ref().unwrap();
        assert_eq!(
            (
                loan.loan_from_club_id,
                loan.loan_from_team_id,
                loan.loan_to_club_id
            ),
            (Some(100), Some(12), Some(200))
        );
        assert_eq!(loan.loan_match_fee, None);
        assert_eq!(loan.loan_min_appearances, None);
        assert!(loan.loan_playing_time.is_none());
        assert!(loan.loan_wage_contribution_pct.is_some());
        assert_eq!(
            loan.loan_recall_available_after,
            Some(loan.expiration - Duration::days(90))
        );
        let parent = player.contract.as_ref().unwrap();
        assert_eq!(parent.loan_to_club_id, Some(200));
        assert_eq!(parent.expiration, renewed);
        assert!(!data.club(100).unwrap().teams.contains_player(500));
        let market = &data.country(owner_country).unwrap().transfer_market;
        assert!(market.loan_changes[&100][&500].is_some());
        let rows = &data.country(1).unwrap().transfer_market.transfer_history;
        assert_eq!(rows.len(), 1);
        assert_eq!(
            (rows[0].origin_country_id, rows[0].from_team_id),
            (owner_country, 12)
        );
        assert!(
            player
                .statistics_history
                .current
                .iter()
                .any(|e| e.team_slug == "arsenal-tula-2"
                    && e.departed_date == Some(date)
                    && e.statistics.played == 4)
        );
        assert_eq!(
            TransferExecutor::editor_loan(&mut data, 500, 100, 1),
            Err(LoanEditError::InvalidLoan)
        );
        assert_eq!(
            data.country(1)
                .unwrap()
                .transfer_market
                .transfer_history
                .len(),
            1
        );

        let main = data.team_mut(21).unwrap();
        let mut player = main.players.take_player(&500).unwrap();
        player.statistics.played = 1;
        let mut second = Fx::team(
            22,
            200,
            "Orel 2",
            "orel-2",
            11,
            TeamType::Second,
            Vec::new(),
        );
        player.on_intra_club_move(
            &main.history_info(),
            &second.history_info(),
            true,
            true,
            date + Duration::days(7),
        );
        player.statistics.played_subs = 2;
        second.players.add(player);
        data.club_mut(200).unwrap().teams.teams.push(second);
        data.reconcile_indexes();
        if foreign {
            let expiry = data
                .player(500)
                .unwrap()
                .contract_loan
                .as_ref()
                .unwrap()
                .expiration;
            data.date = expiry.and_hms_opt(12, 0, 0).unwrap();
            CountryResult::process_loan_returns(&mut data, 1, expiry);
            data.reconcile_indexes();
        } else {
            data.date += Duration::days(21);
            assert!(data.cancel_player_loan(500));
        }
        assert!(!data.cancel_player_loan(500));
        let (returned, team) = data.player_with_team(500).unwrap();
        assert_eq!(team.club_id, 100);
        assert!(returned.contract_loan.is_none());
        assert_eq!(returned.statistics_history.completed_loans.len(), 1);
        let rows = &returned.statistics_history.current;
        for (slug, starts, subs) in [("arsenal-tula-2", 4, 0), ("orel", 1, 0), ("orel-2", 0, 2)] {
            assert!(
                rows.iter().any(|e| e.team_slug == slug
                    && e.statistics.played == starts
                    && e.statistics.played_subs == subs),
                "missing appearances for {slug}"
            );
        }
        assert!(
            data.country(owner_country)
                .unwrap()
                .transfer_market
                .loan_changes[&100][&500]
                .is_none()
        );
    }
}

/// A cross-calendar pair: one club stays in the May-closing country and
/// the other moves to a December-closing Argentina. `owner_in_argentina`
/// selects the reported Sokolić/Bari direction or the reverse one.
pub(super) struct CrossCalendarFixture;

impl CrossCalendarFixture {
    pub(super) fn world(owner_in_argentina: bool) -> (SimulatorData, DeferredTransfer) {
        let (mut data, transfer) = Fx::world(false);
        let moved_club_id = if owner_in_argentina { 100 } else { 200 };
        let clubs = &mut data.continents[0].countries[0].clubs;
        let position = clubs
            .iter()
            .position(|club| club.id == moved_club_id)
            .unwrap();
        let mut moved = clubs.remove(position);
        // League ids are global in the world indexes.
        for team in &mut moved.teams.teams {
            team.league_id = team.league_id.map(|id| id + 100);
        }
        let calendar_league = |id: u32, name: &str, slug: &str| {
            League::new(
                id,
                name.to_string(),
                slug.to_string(),
                2,
                5_500,
                LeagueSettings {
                    season_starting_half: DayMonthPeriod::new(1, 2, 31, 12),
                    season_ending_half: DayMonthPeriod::new(1, 1, 15, 12),
                    tier: 1,
                    promotion_spots: 0,
                    relegation_spots: 0,
                    league_group: None,
                    split_season: false,
                },
                false,
            )
        };
        let argentina = Country::builder()
            .id(2)
            .code("ar".to_string())
            .slug("argentina".to_string())
            .name("Argentina".to_string())
            .continent_id(1)
            .reputation(5_500)
            .leagues(LeagueCollection::new(vec![
                calendar_league(110, "Primera Division", "primera-division"),
                calendar_league(111, "Primera B", "primera-b"),
            ]))
            .clubs(vec![moved])
            .build()
            .unwrap();
        data.continents[0].countries.push(argentina);
        data.reconcile_indexes();
        // Cover all five requested borrower seasons independently of the loan.
        data.player_mut(500).unwrap().contract =
            Some(PlayerClubContract::new(100_000, Fx::d(2031, 6, 30)));
        (data, transfer)
    }
}

#[test]
fn editor_loan_ends_with_the_borrowers_season_not_the_owners_calendar() {
    // A loan from River Plate to Bari must run to the end of Bari's last
    // requested season. Anchoring it to the owner's calendar ended a
    // two-season deal on 15 Dec 2027 — halfway through Bari's 2027/28 —
    // and the return to River left a 0-app parent row between the two Bari
    // loan rows on the History page. The same year-by-year anchor keeps
    // 3, 4 and 5-season loans ending on Bari's May close.
    for (seasons, close_year) in [(1, 2027), (2, 2028), (3, 2029), (4, 2030), (5, 2031)] {
        let (mut data, _) = CrossCalendarFixture::world(true);

        TransferExecutor::editor_loan(&mut data, 500, 200, seasons).unwrap();

        let loan = data.player(500).unwrap().contract_loan.as_ref().unwrap();
        assert_eq!(
            loan.expiration,
            Fx::d(close_year, 5, 31),
            "{seasons} season(s) at Bari must run to the borrower's close \
             on 31 May {close_year}, not River's December turnover"
        );
        let completed = data
            .country(1)
            .unwrap()
            .transfer_market
            .transfer_history
            .iter()
            .rev()
            .find_map(|record| match &record.transfer_type {
                TransferType::Loan(end) if record.player_id == 500 => Some(*end),
                _ => None,
            })
            .expect("the editor loan must write a completed-transfer record");
        assert_eq!(
            completed, loan.expiration,
            "the contract and the record must name the same borrower close"
        );
    }
}

#[test]
fn editor_loan_ending_in_argentina_uses_the_argentine_close() {
    // The reverse direction: a Bari player borrowed by River Plate must
    // come home at the end of River's December campaign, not sit in
    // Argentina until Bari's May close. Every requested season adds one
    // Argentine close.
    for (seasons, close_year) in [(1, 2026), (2, 2027), (3, 2028), (4, 2029), (5, 2030)] {
        let (mut data, _) = CrossCalendarFixture::world(false);

        TransferExecutor::editor_loan(&mut data, 500, 200, seasons).unwrap();

        let loan = data.player(500).unwrap().contract_loan.as_ref().unwrap();
        assert_eq!(
            loan.expiration,
            Fx::d(close_year, 12, 15),
            "{seasons} season(s) at River Plate must run to the borrower's \
             December close on 15 Dec {close_year}, not Bari's May close"
        );
    }
}

#[test]
fn loan_end_fallback_uses_the_borrowers_calendar() {
    // An accepted loan without an explicit end date must still follow the
    // borrower's season, never the owner's December turnover.
    let (data, transfer) = CrossCalendarFixture::world(true);
    let league = TransferExecutor::borrower_league(&data, &transfer);
    let fallback = LoanTerm::resolve(league, data.date.date(), LoanLength::Seasons(1));

    assert_eq!(fallback.map(|term| term.end), Some(Fx::d(2027, 5, 31)));
}

#[test]
fn a_loan_term_that_does_not_end_after_its_start_is_refused() {
    // The editor resolves the next season from tomorrow, so asking one
    // day before the borrower's close gives a term that ends on its own
    // start. Refusing it must leave the player where he was and write no
    // completed-transfer record.
    let (mut data, _) = CrossCalendarFixture::world(true);
    data.date = Fx::d(2027, 5, 30).and_hms_opt(12, 0, 0).unwrap();
    let history_before = data
        .country(1)
        .unwrap()
        .transfer_market
        .transfer_history
        .len();

    assert_eq!(
        TransferExecutor::editor_loan(&mut data, 500, 200, 1),
        Err(LoanEditError::InvalidLoan)
    );
    assert_eq!(
        data.player_with_team(500).map(|(_, team)| team.club_id),
        Some(100)
    );
    assert_eq!(
        data.country(1)
            .unwrap()
            .transfer_market
            .transfer_history
            .len(),
        history_before
    );
}

#[test]
fn editor_loan_young_striker_competes_on_the_same_terms_as_a_fee_free_market_loan() {
    let (mut world, mut transfer) = Fx::world(true);
    let date = world.date.date();
    let player = world.player_mut(500).unwrap();
    player.birth_date = Fx::d(2009, 1, 1);
    player.contract = Some(PlayerClubContract::new(77_600, Fx::d(2028, 6, 30)));
    player.player_attributes.condition = 10_000;
    player.player_attributes.fitness = 10_000;
    let club = world.club_mut(200).unwrap();
    let main = club.teams.main_mut().unwrap();
    let tactics = Tactics::new(MatchTacticType::T442);
    for (i, &shirt) in tactics.positions().iter().cycle().take(22).enumerate() {
        let mut senior = Fx::player(600 + i as u32);
        senior.birth_date = Fx::d(1998, 1, 1);
        senior.positions.positions[0].position = shirt;
        senior.player_attributes.condition = 10_000;
        senior.player_attributes.fitness = 10_000;
        TestDisplay::at_level(&mut senior, date, 135);
        main.players.add(senior);
    }
    main.tactics = Some(tactics);
    club.teams.teams.push(Fx::team(
        22,
        200,
        "Orel U19",
        "orel-u19",
        11,
        TeamType::U19,
        Vec::new(),
    ));
    world.reconcile_indexes();
    transfer.agreed_annual_wage = None;
    transfer.personal_terms = Some(PersonalTermsOffer {
        loan_match_fee: Some(0),
        loan_end: Some(Fx::d(2027, 5, 31)),
        ..Default::default()
    });
    let mut sheets = Vec::new();
    for editor in [false, true] {
        let _seed = RandomEngine::hold_seed_for_test(3517);
        let mut data = world.clone();
        if editor {
            TransferExecutor::editor_loan(&mut data, 500, 200, 1).unwrap();
        } else {
            assert!(TransferExecutor::one(&mut data, &transfer, date));
            data.reconcile_indexes();
        }
        let club = data.club_mut(200).unwrap();
        let main = club.teams.main().unwrap();
        let player = main.players.find(500).unwrap();
        assert!(
            PlanFloor::of(
                player,
                main.staffs.head_coach().id,
                &ShareClimate::ONE_COMPETITION,
                date
            )
            .is_empty()
        );
        let ctx = SelectionContext {
            date,
            ..Default::default()
        };
        let sheet = main.get_enhanced_match_squad(&[], &ctx);
        let xi: Vec<_> = sheet.main_squad.iter().map(|p| p.id).collect();
        let bench: Vec<_> = sheet.substitutes.iter().map(|p| p.id).collect();
        assert_eq!((xi.len(), bench.len()), (11, ctx.bench_size));
        assert!(!xi.contains(&500) && !bench.contains(&500));
        sheets.push((xi, bench));
        club.rebalance_squads(date + Duration::days(6));
        assert_eq!(
            club.teams.find_team_with_player(500).unwrap().team_type,
            TeamType::U19
        );
    }
    assert_eq!(sheets[0], sheets[1]);
}
