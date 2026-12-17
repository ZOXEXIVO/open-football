use super::*;
use crate::transfers::deal::PersonalTermsOffer;
use crate::transfers::tests::kit::{TestClub, TestCountry, TestDate};
use chrono::Duration;

struct Rebuff;
impl Rebuff {
    fn offer(date: NaiveDate) -> TransferOffer {
        let mut offer = TransferOffer::default().with_personal_terms(PersonalTermsOffer {
            loan_end: Some(date + Duration::days(140)),
            borrower_wage: Some(50_000),
            loan_match_fee: Some(200),
            ..Default::default()
        });
        offer.base_fee.amount = 75_000.;
        offer.offering_club_id = 2;
        offer.offered_date = date;
        offer
    }

    fn market(walked: bool, rejection: NegotiationRejectionReason) -> Country {
        let date = TestDate::today();
        let mut market = TestCountry::new(1)
            .clubs(vec![TestClub::new(1).build(), TestClub::new(2).build()])
            .build();
        let mut n =
            TransferNegotiation::new(7, 42, 0, 1, 2, Self::offer(date), date, 0.7, 0.5, 20, 0.5);
        n.is_loan = true;
        n.phase = NegotiationPhase::ClubNegotiation {
            started: date,
            round: 2,
        };
        n.borrower_walked = walked;
        n.reject_with_reason(rejection);
        market.transfer_market.negotiations.insert(7, n);
        LoanRefusal::remember(&mut market, 7, date);
        market
    }
}

#[test]
fn the_same_clubs_have_to_resolve_the_actual_objection_whichever_route_they_use() {
    let date = TestDate::today();
    let borrower = Rebuff::market(true, NegotiationRejectionReason::AskingPriceTooHigh);
    let seller = Rebuff::market(false, NegotiationRejectionReason::AskingPriceTooHigh);
    let final_reply = Rebuff::market(
        false,
        NegotiationRejectionReason::PlayerRejectedPersonalTerms,
    );
    let mut offer = Rebuff::offer(date);
    let allowed = |c: &Country, o: &TransferOffer| {
        LoanRefusal::permits(c, 1, 42, o, date + Duration::days(1))
    };
    for market in [&borrower, &seller, &final_reply] {
        assert!(!allowed(market, &offer));
    }
    offer.personal_terms.as_mut().unwrap().loan_min_appearances = Some(15);
    assert!(!allowed(&borrower, &offer));
    offer.base_fee.amount = 0.;
    assert!(allowed(&borrower, &offer));
    assert!(!allowed(&seller, &offer));
    assert!(!allowed(&final_reply, &offer));
    offer.base_fee.amount = 95_000.;
    assert!(!allowed(&borrower, &offer));
    assert!(allowed(&seller, &offer));
    assert!(!allowed(&final_reply, &offer));
    assert!(LoanRefusal::permits(&final_reply, 3, 42, &offer, date));
}

#[test]
fn ending_a_home_hold_does_not_change_a_players_refusal() {
    let date = TestDate::today();
    let mut market = Rebuff::market(
        false,
        NegotiationRejectionReason::PlayerRejectedPersonalTerms,
    );
    let offer = Rebuff::offer(date);
    let plan = &mut market.club_mut(1).unwrap().transfer_plan;
    plan.hold_placement(42);
    plan.loan_withdrawals.retain(|&id| id != 42);
    assert!(!LoanRefusal::permits(
        &market,
        1,
        42,
        &offer,
        date + Duration::days(2)
    ));
}
