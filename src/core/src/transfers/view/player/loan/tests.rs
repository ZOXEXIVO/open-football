use super::super::{CountryPlayerLookup, PlayerSummaryBuilder};
use super::*;
use crate::club::player::transfer::LevelFloor;
use crate::competitions::global::GlobalCompetitions;
use crate::continent::Continent;
use crate::shared::{Currency, CurrencyValue};
use crate::transfers::MarketMap;
use crate::transfers::deal::offer::ArrivalTerm;
use crate::transfers::gate::build::Suitor;
use crate::transfers::gate::{
    MoveTerms, TransferMoveAssessment, TransferMovePlausibility, TransferMoveStage as Stage,
    TransferPlausibilityReason as Reason,
};
use crate::transfers::scouting::ScoutingPass;
use crate::transfers::tests::kit::{TestClub, TestCountry, TestDate, TestPlayer, TestTeam};
use crate::transfers::view::club::ArrivalRoom;
use crate::transfers::view::world::{WorldPool, WorldPoolIndex};
use crate::{PlayerClubContract, TeamType};
use chrono::Duration;

struct LoanFile;
impl LoanFile {
    fn player() -> Player {
        let day = TestDate::today();
        let mut player = TestPlayer::new(71)
            .age(20)
            .ability(115)
            .skills_match_ability()
            .contract_until(90_000, day + Duration::days(850))
            .proven()
            .build();
        let mut loan = PlayerClubContract::new_loan(15_000, day + Duration::days(200), 1, 10, 2)
            .starting_on(day);
        loan.loan_future_fee = Some(680_000);
        player.contract_loan = Some(loan);
        player
    }

    fn home() -> Club {
        TestClub::new(1).reputation(6900).build()
    }

    fn host() -> Club {
        TestClub::new(2)
            .reputation(3400)
            .players(vec![Self::player()])
            .build()
    }

    fn local() -> Country {
        TestCountry::new(1)
            .clubs(vec![Self::home(), Self::host(), TestClub::new(3).build()])
            .build()
    }

    fn read(country: &Country) -> PlayerSummary {
        let player = country.player(71).unwrap();
        PlayerSummaryBuilder::one(country, country.club(2).unwrap(), player, TestDate::today())
            .unwrap()
    }
}

#[test]
fn loan_file_v01() {
    let c = LoanFile::local();
    let pool = ScoutingPass::collect_player_pool(&c, TestDate::today(), true);
    assert_eq!(pool.len(), 1);
    let s = &pool[0];
    assert_eq!((s.club_id, s.seller_id(), s.salary), (2, Some(1), 90_000));
    let entry = s.loan.as_ref().unwrap();
    assert_eq!(
        (entry.team, entry.borrower_wage, entry.option_price),
        (20, 15_000, Some(680_000))
    );
    assert!(s.seller().club_reputation_score > s.seller_ctx.club_reputation_score);
    assert!(s.parent_loan.is_none() && !s.is_loan_listed);
}

#[test]
fn loan_file_v02() {
    let countries = vec![
        TestCountry::new(1).clubs(vec![LoanFile::home()]).build(),
        TestCountry::new(2)
            .code("it")
            .clubs(vec![LoanFile::host()])
            .build(),
        TestCountry::new(3)
            .code("fr")
            .clubs(vec![TestClub::new(3).build()])
            .build(),
    ];
    let day = TestDate::today();
    let mut data = SimulatorData::new(
        day.and_hms_opt(9, 0, 0).unwrap(),
        vec![Continent::new(1, "Europe".into(), countries, vec![])],
        GlobalCompetitions::new(vec![]),
    );
    data.snapshot_loan_market(day);
    let c = data.country(2).unwrap();
    let summaries = ScoutingPass::collect_player_pool(c, day, false);
    let lookup = CountryPlayerLookup::build(c);
    let index = WorldPoolIndex::build(&summaries);
    let world = WorldPool::new(&summaries, &index);
    assert_eq!(world.foreign(3).iter().count(), 1);
    let direct = LoanFile::read(c);
    for s in [
        &direct,
        lookup.find_summary(c, 71, day).unwrap(),
        world.find(71).unwrap(),
    ] {
        assert_eq!((s.country_id, s.club_id), (2, 2));
        let seller = s.authority().unwrap();
        assert_eq!((seller.country, seller.club), (1, 1));
        assert_eq!(seller.price, direct.estimated_value);
        assert_eq!(s.salary, 90_000);
        assert_eq!(
            s.loan.as_ref().unwrap().spell,
            direct.loan.as_ref().unwrap().spell
        );
    }
}

#[test]
fn loan_file_v03() {
    let mut c = LoanFile::local();
    let first = LoanFile::read(&c);
    let borrower = c.club_mut(2).unwrap();
    let p = borrower
        .teams
        .main_mut()
        .unwrap()
        .players
        .take_player(&71)
        .unwrap();
    let side = TestTeam::new(23)
        .team_type(TeamType::U20)
        .club_id(2)
        .players(vec![p])
        .build();
    borrower.teams.teams.push(side);
    let second = LoanFile::read(&c);
    let old = first.loan.unwrap();
    let new = second.loan.unwrap();
    assert_eq!(old.spell, new.spell);
    assert_eq!((old.team, new.team), (20, 23));
    assert_eq!(first.appearances, second.appearances);
}

#[test]
fn loan_file_v04() {
    let c = LoanFile::local();
    let summary = LoanFile::read(&c);
    assert_eq!(summary.seller_id(), Some(1));
    let borrower = c.club(2).unwrap();
    let date = summary.loan.unwrap().spell.expires;
    let room = ArrivalRoom::read(&c, borrower, 71, ArrivalTerm::permanent(date, 2));
    assert!(room.admits(1, 0.0, 90_000));
    assert_eq!(borrower.teams.loanees().count(), 1);
}

#[test]
fn loan_file_v05() {
    let c = TestCountry::new(2).clubs(vec![LoanFile::host()]).build();
    let s = LoanFile::read(&c);
    assert_eq!(s.club_id, 2);
    assert!(s.loan.is_some() && s.seller_id().is_none());
    assert_eq!(s.loan.unwrap().spell.owner, Some(1));
}

#[test]
fn loan_file_v06() {
    let mut c = LoanFile::local();
    let snapshot = LoanFile::read(&c).loan.unwrap();
    c.transfer_market.loan_market.insert(71, snapshot.clone());
    let p = c.player_mut(71).unwrap();
    p.contract_loan.as_mut().unwrap().loan_from_club_id = Some(3);
    assert_eq!(LoanFile::read(&c).seller_id(), Some(3));
    c.player_mut(71).unwrap().contract_loan = None;
    let current = LoanFile::read(&c);
    assert!(current.loan.is_none());
    assert_eq!(current.seller_id(), Some(2));
    assert_eq!(snapshot.spell.owner, Some(1));
}

struct Pursuit {
    country: Country,
    file: PlayerSummary,
}
impl Pursuit {
    fn new() -> Self {
        let mut country = LoanFile::local();
        for club in &mut country.clubs {
            club.finance.transfer_budget = Some(CurrencyValue::new(30_000_000.0, Currency::Usd));
            club.finance.wage_budget = Some(CurrencyValue::new(4_000_000.0, Currency::Usd));
        }
        let mut file = LoanFile::read(&country);
        file.is_listed = true;
        let owner = Arc::make_mut(file.loan.as_mut().unwrap())
            .authority
            .as_mut()
            .unwrap();
        // Loaned for playing time behind two established seniors.
        owner.best_in_group = 165;
        owner.seller.position_group_rank = 3;
        file.level_floor = LevelFloor::none();
        file.asking_wage = 90_000.0;
        file.refusal_price = 145_000.0;
        Self { country, file }
    }
    fn loan(&mut self) -> &mut LoanMarket {
        Arc::make_mut(self.file.loan.as_mut().unwrap())
    }
    fn assess(&self, id: u32, terms: MoveTerms) -> TransferMoveAssessment {
        let suitor = Suitor::of(
            &self.country,
            self.country.club(id).unwrap(),
            TestDate::today(),
        );
        let local =
            TransferMovePlausibility::read(&suitor, &self.file, terms, &MarketMap::default());
        let covered = TransferMovePlausibility::read_at(&suitor, &self.file, terms, 1.0);
        assert_eq!(
            (local.stage, local.blocking_reason),
            (covered.stage, covered.blocking_reason)
        );
        assert_eq!(local.blocking_reason, local.diagnostics.blocking_reason);
        local
    }
    fn purchase(&self, id: u32) -> TransferMoveAssessment {
        self.assess(id, MoveTerms::purchase(false).when_available(&self.file))
    }
    fn enquiry(&self) -> TransferMoveAssessment {
        self.assess(3, MoveTerms::loan(true).when_available(&self.file))
    }
}
#[test]
fn gate_g01() {
    let case = Pursuit::new();
    let result = case.purchase(3);
    assert_eq!(result.stage, Stage::CanAgreePersonalTerms, "{result:?}");
    assert!(result.blocking_reason.is_none());
}
#[test]
fn gate_g02() {
    let case = Pursuit::new();
    for terms in [MoveTerms::purchase(true), MoveTerms::loan(true)] {
        let result = case.assess(3, terms);
        assert!(!result.reaches(Stage::CanShortlistInternally));
        assert_eq!(result.blocking_reason, Some(Reason::PlayingOnLoan));
    }
    assert!(case.purchase(3).reaches(Stage::CanStartNegotiation));
}
#[test]
fn gate_g03() {
    let mut case = Pursuit::new();
    case.loan().authority.as_mut().unwrap().protected = true;
    case.file.seller_ctx.is_marketed = true;
    let result = case.purchase(3);
    assert_eq!(result.stage, Stage::CanScoutQuietly);
    assert_eq!(result.blocking_reason, Some(Reason::ProtectedByOwner));
}
#[test]
fn gate_g04() {
    let mut case = Pursuit::new();
    case.loan().option_price = None;
    let result = case.purchase(2);
    assert_eq!(result.stage, Stage::CanAgreePersonalTerms, "{result:?}");
    assert_eq!(case.country.club(2).unwrap().teams.loanees().count(), 1);
}
#[test]
fn gate_g05() {
    let mut case = Pursuit::new();
    case.country.club_mut(3).unwrap().finance.wage_budget =
        Some(CurrencyValue::new(55_000.0, Currency::Usd));
    case.file.parent_subsidy = 0.8;
    let result = case.purchase(3);
    assert_eq!(
        result.blocking_reason,
        Some(Reason::UnaffordableWages),
        "{result:?}"
    );
    assert!(!result.reaches(Stage::CanStartNegotiation));
    assert!(case.enquiry().reaches(Stage::CanShortlistInternally));
}
#[test]
fn gate_g06() {
    let mut case = Pursuit::new();
    case.file.level_floor = LevelFloor {
        standing: 8500.0,
        tolerance: 500.0,
        plays_in: 5000.0,
    };
    case.file.refusal_price = 50_000_000.0;
    assert_eq!(
        case.purchase(2).blocking_reason,
        Some(Reason::BelowHisLevel)
    );
    case.country.leagues.leagues[0].reputation = 9000;
    assert!(case.purchase(3).reaches(Stage::CanStartNegotiation));
}
#[test]
fn gate_g07() {
    let mut case = Pursuit::new();
    case.country.club_mut(3).unwrap().finance.transfer_budget =
        Some(CurrencyValue::new(1000.0, Currency::Usd));
    case.file.estimated_value = 8_000_000.0;
    let result = case.purchase(3);
    assert_eq!(result.blocking_reason, Some(Reason::UnaffordableFee));
    assert!(result.reaches(Stage::CanScoutQuietly) && !result.reaches(Stage::CanStartNegotiation));
}
#[test]
fn gate_g08() {
    let mut case = Pursuit::new();
    assert_eq!(
        case.purchase(1).blocking_reason,
        Some(Reason::OwnRegistration)
    );
    case.loan().employer_until = Some(TestDate::today() + Duration::days(30));
    assert_eq!(case.purchase(3).blocking_reason, Some(Reason::RightsExpire));
    case.loan().authority = None;
    assert_eq!(
        case.purchase(3).blocking_reason,
        Some(Reason::MissingSeller)
    );
}
#[test]
fn gate_g09() {
    let mut case = Pursuit::new();
    let read = case.enquiry();
    assert_eq!(read.stage, Stage::CanShortlistInternally, "{read:?}");
    assert_eq!(read.blocking_reason, Some(Reason::FutureEnquiry));
    assert_eq!(case.country.club(3).unwrap().teams.loanees().count(), 0);
    case.loan().committed = true;
    assert!(!case.enquiry().reaches(Stage::CanShortlistInternally));
}

#[test]
fn a_follow_up_loan_can_start_between_windows_with_a_full_permanent_list() {
    use crate::club::board::SeasonTargets;
    let mut case = Pursuit::new();
    let end = TestDate::on(2027, 10, 4);
    case.loan().spell.expires = end;
    case.loan().employer_until = Some(end + Duration::days(60));
    case.country.club_mut(3).unwrap().board.season_targets = Some(SeasonTargets {
        max_squad_size: 0,
        ..Default::default()
    });
    assert_eq!(case.enquiry().blocking_reason, Some(Reason::FutureEnquiry));
    assert_eq!(case.purchase(3).blocking_reason, Some(Reason::RightsExpire));
    case.loan().employer_until = Some(end);
    assert_eq!(case.enquiry().blocking_reason, Some(Reason::RightsExpire));
}

#[test]
fn control_pool_keeps_the_original_search_population_across_workers() {
    use crate::club::player::mind::observation::CareerComparison;
    let c = LoanFile::local();
    let pool = |control| {
        CareerComparison::fixture(control, None, || {
            ScoutingPass::collect_player_pool(&c, TestDate::today(), false)
        })
    };
    let enabled = pool(false);
    assert_eq!(enabled.len(), 1);
    assert_eq!(enabled[0].player_id, 71);
    assert!(pool(true).is_empty());
    assert_eq!(pool(false).len(), 1);
}

#[test]
fn the_same_u19_run_travels_with_the_borrower_across_squads_and_borders() {
    use crate::club::player::statistics::youth::tests::YouthRun;
    let date = TestDate::today();
    let host = TestClub::new(2)
        .teams(vec![
            TestTeam::new(20).club_id(2).build(),
            TestTeam::new(29)
                .club_id(2)
                .team_type(TeamType::U19)
                .players(vec![YouthRun::player(date)])
                .build(),
        ])
        .build();
    let countries = vec![
        TestCountry::new(1).clubs(vec![LoanFile::home()]).build(),
        TestCountry::new(2).code("it").clubs(vec![host]).build(),
    ];
    let mut data = SimulatorData::new(
        date.and_hms_opt(9, 0, 0).unwrap(),
        vec![Continent::new(1, "Europe".into(), countries, vec![])],
        GlobalCompetitions::new(vec![]),
    );
    data.snapshot_loan_market(date);
    let country = data.country_mut(2).unwrap();
    for team in [29, 20] {
        let summaries = ScoutingPass::collect_player_pool(country, date, false);
        let index = WorldPoolIndex::build(&summaries);
        let world = WorldPool::new(&summaries, &index);
        let lookup = CountryPlayerLookup::build(country);
        assert_eq!(world.foreign(3).iter().count(), 1);
        for s in [
            &LoanFile::read(country),
            lookup.find_summary(country, 71, date).unwrap(),
            world.find(71).unwrap(),
        ] {
            assert_eq!((s.player_id, s.club_id, s.seller_id()), (71, 2, Some(1)));
            assert_eq!(s.loan.as_ref().unwrap().team, team);
            assert_eq!((s.appearances, s.goals, s.assists), (0, 0, 0));
            let y = s.youth.as_ref().unwrap();
            assert_eq!(
                (y.total.appearances, y.total.starts, y.total.minutes),
                (21, Some(19), Some(1750))
            );
            assert_eq!((y.goals, y.assists), (18, 2));
            assert_eq!(y.sample().unwrap().example.context.team_id, Some(29));
        }
        if team == 29 {
            let teams = &mut country.club_mut(2).unwrap().teams.teams;
            let player = teams[1].players.take_player(&71).unwrap();
            teams[0].players.players.push(player);
        }
    }
}
