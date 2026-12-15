use super::{Duration, MarketMap, NaiveDate, SimulatorData, TestCountry, TestDate};
use crate::country::result::CountryResult;
use crate::country::result::transfers::{NegotiationPass, types::TransferActivitySummary};
use crate::utils::random::engine::RandomEngine;

struct Bids;
impl Bids {
    fn resolve(data: &mut SimulatorData, first: NaiveDate, target: u32) {
        for i in 1..=26 {
            let day = first + Duration::days(i);
            NegotiationPass::decide_seller_fees(data, day);
            let c = data.country_mut(1).unwrap();
            let outcomes = NegotiationPass::resolve_pending_negotiations(
                c,
                day,
                &MarketMap::default(),
                &[],
                &mut TransferActivitySummary::new(),
            );
            assert!(outcomes.deferred.is_empty());
            c.transfer_market.update(day);
            data.confirm_future_purchases(day);
            let p = data.player(target).unwrap();
            assert!(p.is_on_loan() && !p.move_is_agreed());
        }
    }
}

#[test]
fn senior_buyers_need_watched_games_full_wages_and_time_to_wait() {
    use crate::shared::{Currency, CurrencyValue};
    use crate::transfers::pipeline::TransferNeedPriority;
    let _seed = RandomEngine::hold_seed_for_test(4);
    let day = TestDate::on(2027, 6, 7);
    for rejection in ["no_view", "wrong_role", "critical", "wages", "fee", "none"] {
        let mut country = TestCountry::senior_loan_market(day);
        let buyer = country.club_mut(4).unwrap();
        let request = &mut buyer.transfer_plan.transfer_requests[1];
        let report = &mut buyer.transfer_plan.scouting_assignments[1].observations[0];
        match rejection {
            "no_view" => report.fixtures.truncate(1),
            "wrong_role" => {
                for view in &mut report.fixtures {
                    view.evidence.example.position = None;
                }
            }
            "critical" => request.priority = TransferNeedPriority::Critical,
            "wages" => {
                buyer.finance.wage_budget = Some(CurrencyValue::new(12_000.0, Currency::Usd))
            }
            "fee" => request.budget_allocation = 1.0,
            _ => {}
        }
        TestCountry::senior_loan_bids(&mut country, day);
        let talk = country
            .transfer_market
            .negotiations
            .values()
            .find(|n| n.buying_club_id == 4);
        assert_eq!(talk.is_some(), rejection == "none", "{rejection}");
        if let Some(talk) = talk {
            assert_eq!(talk.shortlist_request_id, Some(2));
            assert!(talk.current_offer.resolved_annual_wage().unwrap() >= 24_000);
            assert!(talk.after_loan.as_ref().unwrap().earliest >= TestDate::on(2027, 6, 30));
        }
    }
}

#[test]
fn two_useful_spells_can_lead_to_one_permanent_senior_job_on_return() {
    use super::January;
    let day = TestDate::on(2027, 6, 7);
    let mut delivered = false;
    for seed in [3, 4, 10, 11, 12, 14, 17, 19, 21, 29] {
        let _seed = RandomEngine::hold_seed_for_test(seed);
        let mut country = TestCountry::senior_loan_market(day);
        TestCountry::senior_loan_bids(&mut country, day);
        let mut data = January::world(vec![country]);
        RandomEngine::with_country_stream(42, || Bids::resolve(&mut data, day, 81));
        let Some(deal) = data.player(81).unwrap().future_purchase else {
            continue;
        };
        assert!(
            data.country(1)
                .unwrap()
                .transfer_market
                .transfer_history
                .is_empty()
        );
        CountryResult::process_loan_returns(&mut data, 1, deal.arrival);
        data.settle_future_purchases(deal.arrival);
        data.settle_future_purchases(deal.arrival);
        let (p, team) = data.player_with_team(81).unwrap();
        assert_eq!(team.club_id, deal.buyer);
        assert!(!p.is_on_loan());
        let loans = &p.statistics_history.completed_loans;
        assert_eq!(loans.len(), 2);
        assert!(loans.iter().all(|l| l.spell.starts >= 8));
        assert_eq!(
            data.country(1)
                .unwrap()
                .transfer_market
                .transfer_history
                .len(),
            1
        );
        delivered = true;
        break;
    }
    assert!(delivered);
}

#[test]
fn post_loan_approach() {
    let first = TestDate::on(2027, 1, 4);
    for (seed, expected) in [(3, None), (4, Some(2)), (10, Some(4))] {
        let _seed = RandomEngine::hold_seed_for_test(seed);
        let (mut data, target) =
            RandomEngine::with_country_stream(42, || TestCountry::rival_loan_bids(first));
        RandomEngine::with_country_stream(42, || Bids::resolve(&mut data, first, target));
        let p = data.player(target).unwrap();
        assert_eq!(p.future_purchase.map(|p| p.buyer), expected);
        let market = &data.country(1).unwrap().transfer_market;
        assert!(market.transfer_history.is_empty());
        let Some(signed) = p.future_purchase else {
            assert!(market.negotiations.values().all(|n| !n.reserves_arrival()));
            assert!(p.decision_history.recruitment_pledges.is_empty());
            continue;
        };
        let n = &market.negotiations[&signed.id.negotiation];
        assert_eq!(n.selling_club_id, 1);
        assert!(n.seller_agreement.is_some() && n.current_offer.resolved_annual_wage().is_some());
        assert_eq!(
            market
                .negotiations
                .values()
                .filter(|n| n.delivery_pending())
                .count(),
            1
        );
        CountryResult::process_loan_returns(&mut data, 1, signed.arrival);
        data.settle_future_purchases(signed.arrival);
        assert_eq!(
            data.player_with_team(target).unwrap().1.club_id,
            signed.buyer
        );
        assert_eq!(
            data.country(1)
                .unwrap()
                .transfer_market
                .transfer_history
                .len(),
            1
        );
    }
}
