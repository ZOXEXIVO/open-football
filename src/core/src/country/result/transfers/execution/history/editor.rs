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
        assert!(parent.expiration >= loan.expiration);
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
