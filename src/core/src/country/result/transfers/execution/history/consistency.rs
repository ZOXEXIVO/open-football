use super::{LoanHistoryFixtures as Fx, *};
use crate::club::player::statistics::{PlayerLiveStatsInput, PlayerStatisticsProjection};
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
                TransferType::Loan(end) if record.player_id == 500 => Some(*end),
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
    }
}
