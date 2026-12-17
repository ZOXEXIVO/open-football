use super::*;
use crate::PlayerPositionType;
use crate::club::player::statistics::{
    PlayerHistoryTable, PlayerLiveStatsInput, PlayerStatisticsHistory, PlayerStatisticsProjection,
};
use crate::country::result::CountryResult;
use crate::league::DayMonthPeriod;
use crate::transfers::deal::TransferClause;
use crate::transfers::deal::pitch::{PitchClaim, PitchGround, RecruitmentPitch};

struct Delivery;
impl Delivery {
    fn july() -> NaiveDate {
        TestDate::on(2027, 7, 22)
    }
    fn arranged(buyer: u32, expiry: NaiveDate, option: Option<u32>) -> SimulatorData {
        let mut c = January::country();
        // This buyer's registration period starts in late July.
        c.code = "jp".into();
        let contract = c.player_mut(44).unwrap().contract_loan.as_mut().unwrap();
        contract.expiration = expiry;
        contract.loan_future_fee = option;
        let mut n = January::ready(&c, buyer, &January::loan(&c));
        n.current_offer
            .clauses
            .push(TransferClause::SellOnClause(0.10));
        n.current_offer.personal_terms.as_mut().unwrap().pitch = Some(RecruitmentPitch {
            manager_id: 889,
            club_id: buyer,
            team_id: c.club(buyer).unwrap().teams.main().unwrap().id,
            player_id: 44,
            opening_id: 25,
            proposed_on: January::today(),
            until: January::today() + Duration::days(120),
            ground: PitchGround::SportingProject,
            claim: PitchClaim::Compete(PlayerPositionType::MidfielderCenter),
            importance: 0.6,
            credibility: 0.8,
            affinity: 0.4,
            coaching: None,
        });
        n.after_loan.as_mut().unwrap().speaker = Some(889);
        c.transfer_market.negotiations.insert(n.id, n);
        let mut data = January::world(vec![c]);
        data.confirm_future_purchases(January::today());
        assert_eq!(
            data.player(44).unwrap().future_purchase.unwrap().buyer,
            buyer
        );
        assert!(
            data.player(44)
                .unwrap()
                .decision_history
                .recruitment_pledges
                .is_empty()
        );
        data
    }
    fn settle(data: &mut SimulatorData, date: NaiveDate) {
        CountryResult::process_loan_returns(data, 1, date);
        data.settle_future_purchases(date);
        data.reconcile_indexes();
    }
    fn state(data: &SimulatorData) -> PurchaseState {
        data.country(1).unwrap().transfer_market.negotiations[&77]
            .after_loan
            .as_ref()
            .unwrap()
            .state
    }
    fn check(data: &SimulatorData, buyer: u32, date: NaiveDate) {
        let (p, team) = data.player_with_team(44).unwrap();
        assert_eq!(team.club_id, buyer, "{:?}", Self::state(data));
        assert!(p.contract_loan.is_none());
        assert!(p.future_purchase.is_none());
        assert_eq!(p.contract.as_ref().unwrap().salary, 110_000);
        assert_eq!(p.statistics_history.completed_loans.len(), 1);
        assert_eq!(Self::state(data), PurchaseState::Completed(date));
        let market = &data.country(1).unwrap().transfer_market;
        assert_eq!(market.transfer_history.len(), 1);
        let moved = market.transfer_history.first().unwrap();
        assert_eq!(
            (moved.from_club_id, moved.to_club_id, moved.transfer_date),
            (1, buyer, date)
        );
        assert_eq!(moved.fee.amount, 900_000.0);
        let pledges = &p.decision_history.recruitment_pledges;
        assert_eq!(pledges.len(), 1);
        let pledge = pledges.first().unwrap();
        assert_eq!((pledge.pitch.manager_id, pledge.signed_on), (889, date));
        assert_eq!(pledge.pitch.until, date + Duration::days(120));
        assert_eq!(pledge.eligible, 0);
        assert_eq!(p.sell_on_obligations.len(), 1);
    }
}

#[test]
fn settlement_r01() {
    let date = Delivery::july();
    let mut data = Delivery::arranged(2, date, None);
    let before = data.player_with_team(44).unwrap().1.id;
    Delivery::settle(&mut data, date);
    Delivery::check(&data, 2, date);
    let (p, team) = data.player_with_team(44).unwrap();
    assert_eq!(before, team.id);
    assert_eq!(p.registered_in_place, Some(date));
    assert!(p.statistics_history.loan_returns.is_empty());
}
#[test]
fn settlement_r02() {
    let date = Delivery::july();
    let mut data = Delivery::arranged(3, date, None);
    Delivery::settle(&mut data, date);
    Delivery::check(&data, 3, date);
    assert!(
        data.player(44)
            .unwrap()
            .statistics_history
            .loan_returns
            .is_empty()
    );
}
#[test]
fn settlement_r03() {
    let date = Delivery::july();
    let mut data = Delivery::arranged(3, date, Some(90_000_000));
    assert_eq!(Delivery::state(&data), PurchaseState::Conditional);
    Delivery::settle(&mut data, date);
    Delivery::check(&data, 3, date);
}
#[test]
fn settlement_r04() {
    let date = TestDate::on(2027, 5, 14);
    let mut data = Delivery::arranged(3, date, None);
    Delivery::settle(&mut data, date);
    let (p, team) = data.player_with_team(44).unwrap();
    assert_eq!(team.club_id, 1);
    assert!(!p.is_on_loan());
    assert_eq!(p.contract.as_ref().unwrap().salary, 45000);
    assert!(p.future_purchase.is_some());
    Delivery::settle(&mut data, January::end());
    assert_eq!(data.player_with_team(44).unwrap().1.club_id, 1);
    Delivery::settle(&mut data, Delivery::july());
    Delivery::check(&data, 3, Delivery::july());
}
#[test]
fn settlement_r05() {
    let mut data = Delivery::arranged(3, January::end(), None);
    let player = data.player_mut(44).unwrap();
    player
        .contract_loan
        .as_mut()
        .unwrap()
        .loan_recall_available_after = Some(January::today());
    let date = TestDate::on(2027, 1, 15);
    use crate::transfers::loan::returning::ReturnPlan;
    ReturnPlan::lost_starter(&mut data, 1, 44, date);
    CountryResult::process_loan_recalls(&mut data, 1, date);
    Delivery::settle(&mut data, date);
    let (p, team) = data.player_with_team(44).unwrap();
    assert_eq!(team.club_id, 1);
    assert_eq!(p.future_purchase.unwrap().arrival, Delivery::july());
    Delivery::settle(&mut data, Delivery::july());
    Delivery::check(&data, 3, Delivery::july());
}
#[test]
fn settlement_r06() {
    for incompatible in [true, false] {
        let mut data = Delivery::arranged(3, January::end(), None);
        assert!(data.cancel_player_loan(44));
        assert_eq!(data.player_with_team(44).unwrap().1.club_id, 1);
        if incompatible {
            data.player_mut(44).unwrap().begin_registration();
        }
        Delivery::settle(&mut data, January::today());
        if incompatible {
            assert_eq!(
                Delivery::state(&data),
                PurchaseState::Cancelled(January::today(), PurchaseEnd::LoanChanged)
            );
            assert!(data.player(44).unwrap().future_purchase.is_none());
            assert_eq!(
                ClubView::available_upfront(data.country(1).unwrap(), 3, 0),
                Some(12_000_000.0)
            );
        } else {
            assert_eq!(
                data.player(44).unwrap().future_purchase.unwrap().arrival,
                Delivery::july()
            );
            Delivery::settle(&mut data, Delivery::july());
            Delivery::check(&data, 3, Delivery::july());
        }
    }
}

#[test]
fn settlement_r07() {
    for late in [true, false] {
        let mut data = Delivery::arranged(3, January::end(), None);
        Delivery::settle(&mut data, January::end());
        data.club_mut(3)
            .unwrap()
            .finance
            .transfer_budget
            .as_mut()
            .unwrap()
            .amount = 0.0;
        Delivery::settle(&mut data, Delivery::july());
        let deadline = data.country(1).unwrap().transfer_market.negotiations[&77]
            .after_loan
            .as_ref()
            .unwrap()
            .deadline;
        assert!(Delivery::state(&data).pending());
        if !late {
            data.club_mut(3)
                .unwrap()
                .finance
                .transfer_budget
                .as_mut()
                .unwrap()
                .amount = 1_000_000.0;
        }
        Delivery::settle(&mut data, deadline);
        let after = deadline.succ_opt().unwrap();
        Delivery::settle(&mut data, after);
        if late {
            assert_eq!(
                Delivery::state(&data),
                PurchaseState::Cancelled(after, PurchaseEnd::Deadline)
            );
            let (p, team) = data.player_with_team(44).unwrap();
            assert!(p.future_purchase.is_none());
            assert_eq!(
                (team.club_id, p.contract.as_ref().unwrap().salary),
                (1, 45000)
            );
            assert!(p.decision_history.recruitment_pledges.is_empty());
            assert!(
                data.country(1)
                    .unwrap()
                    .transfer_market
                    .transfer_history
                    .is_empty()
            );
        } else {
            Delivery::check(&data, 3, deadline);
        }
    }
}

#[test]
fn settlement_r08() {
    for retired in [true, false] {
        let mut data = Delivery::arranged(3, January::end(), None);
        Delivery::settle(&mut data, January::end());
        let p = data.player_mut(44).unwrap();
        let cause = if retired {
            p.retired = true;
            PurchaseEnd::Retired
        } else {
            p.contract = None;
            data.sweep_released_to_free_agents();
            PurchaseEnd::OwnerLostRights
        };
        for _ in 0..2 {
            Delivery::settle(&mut data, Delivery::july());
        }
        assert_eq!(
            Delivery::state(&data),
            PurchaseState::Cancelled(Delivery::july(), cause)
        );
        assert_eq!(
            ClubView::available_upfront(data.country(1).unwrap(), 3, 0),
            Some(12_000_000.0)
        );
        if !retired {
            assert_eq!(data.free_agents.len(), 1);
            assert!(data.free_agents[0].future_purchase.is_none());
        }
    }
}
use crate::TeamType;
use crate::transfers::tests::kit::TestTeam;

#[test]
fn settlement_r09() {
    let date = Delivery::july();
    let mut parent = January::country();
    let mut borrower = parent.clubs.remove(1);
    let buyer = parent.clubs.remove(1);
    let mut p = borrower
        .teams
        .main_mut()
        .unwrap()
        .players
        .take_player(&44)
        .unwrap();
    p.contract_loan.as_mut().unwrap().expiration = date;
    p.statistics.played = 3;
    p.statistics_history
        .secondary_team_statistics_mut(2026, "team-21", "Team 21", 3000, "u20", "Youth Division")
        .played = 9;
    borrower.teams.teams.push(
        TestTeam::new(21)
            .club_id(2)
            .team_type(TeamType::U20)
            .players(vec![p])
            .build(),
    );
    let source = TestCountry::new(2).code("fr").clubs(vec![borrower]).build();
    let sink = TestCountry::new(3).code("it").clubs(vec![buyer]).build();
    let mut data = January::world(vec![parent, source, sink]);
    data.snapshot_loan_market(January::today());
    let loan = January::loan(data.country(2).unwrap());
    assert_eq!(loan.authority.as_ref().unwrap().country, 1);
    let mut n = January::ready(data.country(3).unwrap(), 3, &loan);
    n.selling_country_id = Some(1);
    data.country_mut(3)
        .unwrap()
        .transfer_market
        .negotiations
        .insert(n.id, n);
    data.confirm_future_purchases(January::today());
    let balance = |data: &SimulatorData, id| data.club(id).unwrap().finance.balance.balance;
    let owner = balance(&data, 1);
    let borrowed = balance(&data, 2);
    for _ in 0..2 {
        CountryResult::process_loan_returns(&mut data, 2, date);
        data.settle_future_purchases(date);
        data.reconcile_indexes();
    }
    let (p, team) = data.player_with_team(44).unwrap();
    assert_eq!(team.club_id, 3);
    assert_eq!(p.statistics_history.completed_loans.len(), 1);
    assert!(
        p.statistics_history
            .season_ledger
            .iter()
            .any(|entry| entry.team_slug == "team-21" && entry.statistics.played == 9)
    );
    assert_eq!(balance(&data, 1) - owner, 900_000);
    assert_eq!(balance(&data, 2), borrowed);
    assert_eq!(
        data.country(3)
            .unwrap()
            .transfer_market
            .transfer_history
            .len(),
        1
    );
}
#[test]
fn settlement_r10() {
    for buyer in [2, 3] {
        let date = Delivery::july();
        let mut data = Delivery::arranged(buyer, date, None);
        let balances = |data: &SimulatorData| {
            [1, 2, 3].map(|id| {
                let f = &data.club(id).unwrap().finance;
                (
                    f.balance.balance,
                    f.transfer_budget.as_ref().unwrap().amount,
                    f.transfer_obligations.len(),
                )
            })
        };
        let initial = balances(&data);
        Delivery::settle(&mut data, date);
        let settled = balances(&data);
        assert_eq!(settled[0].0 - initial[0].0, 900_000);
        assert_eq!(
            settled[buyer as usize - 1].0 - initial[buyer as usize - 1].0,
            -900_000
        );
        for _ in 0..2 {
            Delivery::settle(&mut data, date);
            Delivery::check(&data, buyer, date);
            assert_eq!(balances(&data), settled);
        }
    }
}

use crate::r#match::squad::selection::model::{
    EligibilityDecision, EligibilityEvaluator, FixtureEligibility,
};

#[test]
fn future_bid_is_selectable() {
    let mut data = Delivery::arranged(3, January::end(), None);
    let against = |data: &SimulatorData, opponent, date| {
        EligibilityEvaluator::evaluate(
            data.player(44).unwrap(),
            &FixtureEligibility {
                opponent_club_id: Some(opponent),
                ..Default::default()
            },
            date,
            false,
        )
    };
    assert!(matches!(
        against(&data, 1, January::today()),
        EligibilityDecision::HardBlocked { .. }
    ));
    assert!(matches!(
        against(&data, 3, January::today()),
        EligibilityDecision::Eligible
    ));
    Delivery::settle(&mut data, January::end());
    assert!(matches!(
        against(&data, 3, January::end()),
        EligibilityDecision::Eligible
    ));
    data.player_mut(44)
        .unwrap()
        .player_attributes
        .recovery_days_remaining = 3;
    assert!(matches!(
        against(&data, 3, January::end()),
        EligibilityDecision::SoftLimited { .. }
    ));
}

impl Delivery {
    fn history(data: &SimulatorData) -> PlayerHistoryTable {
        let (p, team) = data.player_with_team(44).unwrap();
        let live = PlayerLiveStatsInput {
            league: &p.statistics,
            friendly: &p.friendly_statistics,
            cups: &[],
            friendly_source_slug: "",
        };
        PlayerStatisticsProjection::history_for_player(p, Some(team), data, &live)
    }

    fn with_appearances(buyer: u32) -> SimulatorData {
        let mut data = Self::arranged(buyer, Self::july(), None);
        // Keep the July handover in the same campaign as the spring games.
        let settings = &mut data.country_mut(1).unwrap().leagues.leagues[0].settings;
        settings.season_starting_half = DayMonthPeriod::new(1, 2, 31, 12);
        settings.season_ending_half = DayMonthPeriod::new(1, 1, 15, 12);
        let calendar = settings.season_calendar();
        let side = |id| {
            let mut info = data.team(id).unwrap().history_info();
            info.league_slug = "italy".into();
            info.league_name = "League".into();
            info
        };
        let (owner, borrower) = (side(10), side(20));
        let p = data.player_mut(44).unwrap();
        p.statistics_history = PlayerStatisticsHistory::new();
        p.statistics_history.remember_calendar("italy", calendar);
        p.statistics_history.record_loan(
            Default::default(),
            &owner,
            &borrower,
            0.0,
            TestDate::on(2026, 7, 1),
        );
        p.statistics.played = 4;
        data.country_mut(1)
            .unwrap()
            .snapshot_season_statistics(TestDate::on(2027, 2, 1));
        data.player_mut(44).unwrap().statistics.played = 8;
        data.date = Self::july().and_hms_opt(12, 0, 0).unwrap();
        data
    }

    fn check_appearances(data: &SimulatorData, buyer: u32, games: u16) {
        let history = Self::history(data);
        let campaign: Vec<_> = history
            .rows
            .iter()
            .filter(|s| s.row.season.start_year == 2027)
            .map(|s| {
                (
                    s.row.team_slug.as_str(),
                    s.row.is_loan,
                    s.row.statistics.total_games(),
                    s.row.transfer_fee,
                    s.buyout_fee,
                )
            })
            .collect();
        let loan = ("club-2", true, 8, Some(0.0), None);
        let fee = Some(900_000.0);
        if buyer == 2 && games == 0 {
            assert_eq!(campaign, [("club-2", true, 8, Some(0.0), fee)]);
        } else {
            assert_eq!(
                campaign,
                [
                    (
                        if buyer == 2 { "club-2" } else { "club-3" },
                        false,
                        games,
                        fee,
                        None
                    ),
                    loan
                ]
            );
        }
        assert_eq!(history.totals.total_games(), 12 + games);
        assert!(history.rows.iter().any(|s| s.row.season.start_year == 2026
            && s.row.is_loan
            && s.row.statistics.total_games() == 4
            && s.buyout_fee.is_none()));
    }
}

#[test]
fn settlement_history_keeps_the_loan_separate_from_either_buyers_games() {
    for buyer in [2, 3] {
        let mut data = Delivery::with_appearances(buyer);
        let before = Delivery::history(&data);
        assert_eq!(before.totals.total_games(), 12);
        assert!(before.rows.iter().all(|s| s.buyout_fee.is_none()));
        Delivery::settle(&mut data, Delivery::july());
        Delivery::check(&data, buyer, Delivery::july());
        Delivery::check_appearances(&data, buyer, 0);
        data.player_mut(44).unwrap().statistics.played = 5;
        Delivery::check_appearances(&data, buyer, 5);
        let rollover = TestDate::on(2028, 2, 1);
        data.date = rollover.and_hms_opt(12, 0, 0).unwrap();
        data.country_mut(1)
            .unwrap()
            .snapshot_season_statistics(rollover);
        Delivery::check_appearances(&data, buyer, 5);
        Delivery::check(&data, buyer, Delivery::july());
    }
}
