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
