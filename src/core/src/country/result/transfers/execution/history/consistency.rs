use super::editor::CrossCalendarFixture;
use super::{LoanHistoryFixtures as Fx, *};
use crate::club::player::statistics::{PlayerLiveStatsInput, PlayerStatisticsProjection};
use crate::country::result::CountryResult;
use crate::league::Season;
use crate::transfers::deal::retention::LoanBack;
use crate::transfers::loan::{LoanLength, LoanTerm};

/// Every loan origin must write one end date into the contract, the
/// completed-transfer record and the career ledger.
struct LoanLifecycleConsistency;

impl LoanLifecycleConsistency {
    /// Inside the Russian window (14 Jun – 7 Sep), inside the borrower's
    /// 2026/27 campaign, so the ledger row's season close and the loan
    /// term name the same day.
    fn date() -> NaiveDate {
        Fx::d(2026, 9, 1)
    }

    fn at_date(data: &mut SimulatorData, date: NaiveDate) {
        data.date = date.and_hms_opt(12, 0, 0).unwrap();
    }

    /// `(contract expiration, completed-transfer loan end, ledger loan
    /// spell end)` for player 500 at the borrowing club.
    fn ends(
        data: &SimulatorData,
        country_id: u32,
        date: NaiveDate,
    ) -> (NaiveDate, NaiveDate, NaiveDate) {
        let player = data.player(500).expect("player must exist");
        let contract = player
            .contract_loan
            .as_ref()
            .expect("player must be on loan")
            .expiration;
        let completed = data
            .country(country_id)
            .expect("buying country must exist")
            .transfer_market
            .transfer_history
            .iter()
            .rev()
            .find_map(|record| match &record.transfer_type {
                TransferType::Loan(end) if record.player_id == 500 => {
                    let spell = player.loan_spell_id(record.to_club_id).unwrap();
                    assert_eq!(record.loan_registration, Some(spell.registration));
                    Some(*end)
                }
                _ => None,
            })
            .expect("a completed loan record must exist");
        let live = PlayerLiveStatsInput {
            league: &player.statistics,
            friendly: &player.friendly_statistics,
            cups: &[],
            friendly_source_slug: "",
        };
        let rows = PlayerStatisticsProjection::player_history_rows(
            &player.statistics_history,
            &live,
            date,
        );
        let ledger = rows
            .iter()
            .find(|row| row.is_loan && row.season.start_year == Season::from_date(date).start_year)
            .and_then(|row| row.spell_end)
            .expect("the active loan row must carry a spell end");
        (contract, completed, ledger)
    }

    fn assert_same_end(data: &SimulatorData, country_id: u32, date: NaiveDate, origin: &str) {
        let (contract, completed, ledger) = Self::ends(data, country_id, date);
        assert_eq!(
            contract, completed,
            "{origin}: the contract and the completed-transfer record must name the same end"
        );
        assert_eq!(
            completed, ledger,
            "{origin}: the completed-transfer record and the ledger spell must name the same end"
        );
    }

    fn editor_loan() -> SimulatorData {
        let date = Self::date();
        let (mut data, _) = Fx::world(false);
        Self::at_date(&mut data, date);
        TransferExecutor::editor_loan(&mut data, 500, 200, 1).unwrap();
        data
    }

    fn domestic_market_loan() -> SimulatorData {
        let date = Self::date();
        let (mut data, mut transfer) = Fx::world(false);
        Self::at_date(&mut data, date);
        Fx::agreed_loan(&mut data, &mut transfer, date);
        assert!(TransferExecutor::one(&mut data, &transfer, date));
        data
    }

    fn foreign_market_loan() -> SimulatorData {
        use crate::transfers::tests::kit::TestCountry;

        let date = Self::date();
        let (mut data, mut transfer) = Fx::world(false);
        let owner = data.continents[0].countries[0].clubs.remove(0);
        let owner_country = TestCountry::new(2)
            .name("Norway")
            .code("no")
            .clubs(vec![owner])
            .build();
        data.continents[0].countries.push(owner_country);
        data.reconcile_indexes();
        transfer.selling_country_id = 2;
        Self::at_date(&mut data, date);
        Fx::agreed_loan(&mut data, &mut transfer, date);
        assert!(TransferExecutor::one(&mut data, &transfer, date));
        data
    }

    fn loan_back() -> SimulatorData {
        let date = Self::date();
        let (mut data, mut sale) = Fx::world(false);
        Self::at_date(&mut data, date);
        sale.is_loan = false;
        sale.personal_terms = Some(PersonalTermsOffer::default());
        let term = LoanTerm::resolve(
            data.country(1).and_then(|country| country.club_league(100)),
            date,
            LoanLength::Seasons(1),
        )
        .expect("the seller's league must resolve the loan-back term");
        let player = data
            .club_mut(100)
            .unwrap()
            .teams
            .main_mut()
            .unwrap()
            .players
            .find_mut(500)
            .unwrap();
        player.statistics.played = 4;
        player.happiness.appearances_tracked = 4;
        player.happiness.starter_ratio = 0.9;
        let role = BorrowerPlayingTime {
            position: player.position(),
            position_slot: 0,
            share: 0.6,
            status: PlayerSquadStatus::FirstTeamRegular,
        };
        let back = LoanBack {
            country: 1,
            borrower: 100,
            until: term.end,
            role,
            borrower_wage: 50_000,
            league_level: 5_500,
            standing: 0.5,
            agreed_on: Some(date),
        };
        assert!(TransferExecutor::register_loan_back(
            &mut data, &sale, &back, date
        ));
        data
    }
}

#[test]
fn loan_lifecycle_consistency_across_editor_market_foreign_and_loan_back() {
    let date = LoanLifecycleConsistency::date();
    for (origin, data) in [
        ("editor", LoanLifecycleConsistency::editor_loan()),
        (
            "domestic market",
            LoanLifecycleConsistency::domestic_market_loan(),
        ),
        (
            "foreign market",
            LoanLifecycleConsistency::foreign_market_loan(),
        ),
        ("loan-back", LoanLifecycleConsistency::loan_back()),
    ] {
        LoanLifecycleConsistency::assert_same_end(&data, 1, date, origin);
        let (p, team) = data.player_with_team(500).unwrap();
        let (id, opening) = p
            .happiness
            .loan_performance
            .as_deref()
            .unwrap()
            .opening
            .unwrap();
        assert_eq!(p.loan_spell_id(team.club_id), Some(id), "{origin}");
        assert_eq!(opening.date, date, "{origin}");
    }
}

type Visit<'a> = (u16, &'a str, bool, u16);

impl LoanLifecycleConsistency {
    fn check_table(data: &SimulatorData, expected: &[Visit<'_>]) {
        let (p, team) = data.player_with_team(500).unwrap();
        let live = PlayerLiveStatsInput {
            league: &p.statistics,
            friendly: &p.friendly_statistics,
            cups: &[],
            friendly_source_slug: "",
        };
        let report = PlayerStatisticsProjection::history_for_player(p, Some(team), data, &live);
        let visits: Vec<_> = report
            .rows
            .iter()
            .map(|s| {
                assert_eq!(s.buyout_fee, None);
                let r = &s.row;
                (
                    r.season.start_year,
                    r.team_slug.as_str(),
                    r.is_loan,
                    r.statistics.total_games(),
                )
            })
            .collect();
        assert_eq!(visits, expected, "on {}", data.date);
        assert_eq!(
            report.totals.total_games(),
            expected.iter().map(|r| r.3).sum::<u16>()
        );
    }

    fn two_seasons(abroad: Option<bool>, editor: bool) -> (SimulatorData, u32, NaiveDate) {
        let (mut data, mut sale) =
            abroad.map_or_else(|| Fx::world(false), CrossCalendarFixture::world);
        let date = Self::date();
        Self::at_date(&mut data, date);
        let end = if abroad == Some(false) {
            Fx::d(2027, 12, 15)
        } else {
            Fx::d(2028, 5, 31)
        };
        if abroad == Some(true) {
            sale.selling_country_id = 2;
            let source = &mut data.player_mut(500).unwrap().statistics_history.current[0];
            source.league_slug = "primera-division".into();
            source.league_name = "Primera Division".into();
        }
        if abroad == Some(false) {
            sale.buying_country_id = 2;
        }
        if editor {
            TransferExecutor::editor_loan(&mut data, 500, 200, 2).unwrap();
        } else {
            Fx::agreed_until(&mut data, &mut sale, date, Some(end));
            assert!(TransferExecutor::one(&mut data, &sale, date));
        }
        let country = sale.buying_country_id;
        let (agreed, registered, _) = Self::ends(&data, country, date);
        assert_eq!((agreed, registered), (end, end));
        (data, country, end)
    }

    fn switch_squad(data: &mut SimulatorData, country: u32) {
        let date = Fx::d(2026, 10, 1);
        Self::at_date(data, date);
        let main = data.team_mut(21).unwrap();
        let mut player = main.players.take_player(&500).unwrap();
        player.statistics.played = 4;
        let mut second = Fx::team(
            22,
            200,
            "Orel 2",
            "orel-2",
            if country == 1 { 11 } else { 111 },
            TeamType::Second,
            Vec::new(),
        );
        player.on_intra_club_move(
            &main.history_info(),
            &second.history_info(),
            true,
            true,
            date,
        );
        player.statistics.played_subs = 2;
        second.players.add(player);
        data.club_mut(200).unwrap().teams.teams.push(second);
        data.reconcile_indexes();
    }
}

#[test]
fn editor_and_market_journeys_keep_the_same_history_across_both_calendars() {
    type Path = LoanLifecycleConsistency;
    for abroad in [None, Some(true), Some(false)] {
        for editor in [true, false] {
            let (mut data, country, end) = Path::two_seasons(abroad, editor);
            let origin = (2026, "arsenal-tula", false, 0);
            let main = (2026, "orel", true, 4);
            let second = (2026, "orel-2", true, 2);
            Path::check_table(&data, &[(2026, "orel", true, 0), origin]);
            Path::switch_squad(&mut data, country);
            Path::check_table(&data, &[main, second, origin]);
            let rollover = if country == 2 {
                Fx::d(2027, 2, 1)
            } else {
                Fx::d(2027, 8, 1)
            };
            Path::at_date(&mut data, rollover);
            data.country_mut(country)
                .unwrap()
                .snapshot_season_statistics(rollover);
            let next = (2027, "orel-2", true, 0);
            Path::check_table(&data, &[next, main, second, origin]);
            data.player_mut(500).unwrap().statistics.played = 5;
            assert_eq!(
                data.player(500)
                    .unwrap()
                    .contract_loan
                    .as_ref()
                    .unwrap()
                    .expiration,
                end
            );
            Path::at_date(&mut data, end);
            CountryResult::process_loan_returns(&mut data, country, end);
            data.reconcile_indexes();
            let player = data.player(500).unwrap();
            assert!(player.contract_loan.is_none());
            assert_eq!(player.statistics_history.completed_loans.len(), 1);
            assert_eq!(player.statistics_history.completed_loans[0].ended, end);
            let (_, squad) = data.player_with_team(500).unwrap();
            assert_eq!(squad.club_id, 100);
            let returned = if abroad == Some(true) { 2028 } else { 2027 };
            Path::check_table(
                &data,
                &[
                    (returned, squad.slug.as_str(), false, 0),
                    (2027, "orel-2", true, 5),
                    main,
                    second,
                    origin,
                ],
            );
        }
    }
}

#[test]
fn immediate_loan_back_preserves_the_sellers_games_on_both_contracts() {
    let mut data = LoanLifecycleConsistency::loan_back();
    data.player_mut(500).unwrap().statistics.played = 8;
    LoanLifecycleConsistency::check_table(
        &data,
        &[
            (2026, "arsenal-tula", true, 8),
            (2026, "arsenal-tula", false, 4),
        ],
    );
}

#[test]
fn extending_the_active_contract_keeps_one_continuous_history() {
    let mut data = LoanLifecycleConsistency::editor_loan();
    let origin = (2026, "arsenal-tula", false, 0);
    data.player_mut(500).unwrap().statistics.played = 14;
    let first = (2026, "orel", true, 14);
    LoanLifecycleConsistency::check_table(&data, &[first, origin]);
    // The extension changes only the term of the existing registration.
    let p = data.player_mut(500).unwrap();
    let contract = p.contract_loan.as_mut().unwrap();
    assert_eq!(contract.expiration, Fx::d(2027, 5, 31));
    contract.expiration = Fx::d(2028, 5, 31);
    LoanLifecycleConsistency::check_table(&data, &[first, origin]);
    let turnover = Fx::d(2027, 8, 1);
    LoanLifecycleConsistency::at_date(&mut data, turnover);
    data.country_mut(1)
        .unwrap()
        .snapshot_season_statistics(turnover);
    data.player_mut(500).unwrap().statistics.played = 7;
    LoanLifecycleConsistency::check_table(&data, &[(2027, "orel", true, 7), first, origin]);
}
