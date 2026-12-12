use super::{NaiveDate, PurchaseEnd, PurchaseState};
use crate::Country;
use crate::PlayerClubContract;
use crate::shared::{Currency, CurrencyValue};
use crate::transfers::deal::future::LoanPurchase;
use crate::transfers::deal::{NegotiationStatus, TransferNegotiation};
use crate::transfers::deal::{
    PersonalTermsOffer, PromisedSquadStatus, SellerAgreement, TransferOffer,
};
use crate::transfers::gate::TransferPlausibilityReason;
use crate::transfers::tests::kit::{TestClub, TestCountry, TestDate, TestPlayer};
use crate::transfers::view::player::LoanMarket;
use crate::transfers::view::player::PlayerSummaryBuilder;
use chrono::Duration;
use std::sync::Arc;

struct January;
impl January {
    fn today() -> NaiveDate {
        TestDate::on(2027, 1, 6)
    }
    fn end() -> NaiveDate {
        TestDate::on(2027, 6, 30)
    }
    fn country() -> Country {
        let date = Self::today();
        let mut p = TestPlayer::new(44)
            .on(date)
            .age(19)
            .ability(115)
            .skills_match_ability()
            .contract_until(45_000, TestDate::on(2029, 6, 30))
            .proven()
            .build();
        p.contract_loan = Some(
            PlayerClubContract::new_loan(15_000, Self::end(), 1, 10, 2)
                .starting_on(TestDate::on(2026, 7, 1)),
        );
        let mut country = TestCountry::new(1)
            .name("Italy")
            .code("it")
            .clubs(vec![
                TestClub::new(1).reputation(4300).build(),
                TestClub::new(2).reputation(5700).players(vec![p]).build(),
                TestClub::new(3).reputation(6600).build(),
            ])
            .build();
        for club in &mut country.clubs {
            club.finance.transfer_budget = Some(CurrencyValue::new(12_000_000.0, Currency::Usd));
            club.finance.wage_budget = Some(CurrencyValue::new(3_000_000.0, Currency::Usd));
        }
        country.transfer_market.transfer_window_open = true;
        country
    }
    fn loan(country: &Country) -> Arc<LoanMarket> {
        PlayerSummaryBuilder::one(
            country,
            country.club(2).unwrap(),
            country.player(44).unwrap(),
            Self::today(),
        )
        .unwrap()
        .loan
        .unwrap()
    }
    fn offer(buyer: u32, price: f64) -> TransferOffer {
        TransferOffer::new(
            CurrencyValue::new(price, Currency::Usd),
            buyer,
            Self::today(),
        )
        .with_personal_terms(PersonalTermsOffer {
            annual_wage: Some(110_000),
            contract_years: Some(3),
            squad_status_promise: Some(PromisedSquadStatus::FirstTeamRegular),
            ..Default::default()
        })
    }
    fn talk(buyer: u32) -> TransferNegotiation {
        TransferNegotiation::new(
            77,
            44,
            u32::MAX,
            1,
            buyer,
            Self::offer(buyer, 900_000.0),
            Self::today(),
            0.45,
            0.65,
            19,
            12.0,
        )
    }
    fn ready(country: &Country, buyer: u32, loan: &LoanMarket) -> TransferNegotiation {
        let mut n = Self::talk(buyer);
        let mut timing = LoanPurchase::propose(&n, country, loan, Self::end()).unwrap();
        timing.state = PurchaseState::Cleared;
        timing.preference = Some(0.7);
        n.after_loan = Some(Box::new(timing));
        n.seller_agreement = Some(SellerAgreement::Covered);
        n.advance_to_medical(Self::today());
        n
    }
}
#[test]
fn purchase_d07() {
    let mut c = January::country();
    let mut n = January::ready(&c, 3, &January::loan(&c));
    let mut pending = n.clone();
    pending.id = 78;
    assert!(n.sign_after_loan(January::today() + Duration::days(7)));
    let m = &mut c.transfer_market;
    m.negotiations.insert(n.id, n);
    m.negotiations.insert(pending.id, pending);
    assert_eq!(m.update(January::today() + Duration::days(46)).len(), 1);
    m.update(January::end());
    assert!(m.negotiations[&77].delivery_pending());
    assert!(!m.negotiations.contains_key(&78));
    assert!(m.transfer_history.is_empty());
}
#[test]
fn purchase_d08() {
    let c = January::country();
    let mut n = January::ready(&c, 3, &January::loan(&c));
    assert!(n.sign_after_loan(January::today()));
    n.counter_offer(January::offer(2, 2_000_000.0));
    assert_eq!(n.current_offer.base_fee.amount, 900_000.0);
    assert_eq!(n.current_offer.offering_club_id, 3);
    assert!(!n.sign_after_loan(January::today()));
    assert_eq!(n.after_loan.unwrap().id.spell.borrower, 2);
}
#[test]
fn purchase_d09() {
    let c = January::country();
    let mut loan = January::loan(&c);
    Arc::make_mut(&mut loan).obligation = true;
    for buyer in [2, 3] {
        let talk = January::talk(buyer);
        let refused = LoanPurchase::propose(&talk, &c, &loan, January::end()).unwrap_err();
        assert_eq!(refused, TransferPlausibilityReason::ExistingCommitment);
    }
}
#[test]
fn purchase_d10() {
    let c = January::country();
    let mut loan = January::loan(&c);
    Arc::make_mut(&mut loan).option_price = Some(460_000);
    assert!(LoanPurchase::propose(&January::talk(2), &c, &loan, January::end()).is_err());
    let mut n = January::ready(&c, 3, &loan);
    assert!(n.sign_after_loan(January::today()));
    let purchase = n.after_loan.as_deref().unwrap();
    assert_eq!(purchase.state, PurchaseState::Conditional);
    assert_eq!(purchase.prior_option, Some(460_000));
    assert!(!purchase.due(January::today()));
    assert!(n.cancel_purchase(January::end(), PurchaseEnd::OptionExercised));
    assert!(!n.cancel_purchase(January::end(), PurchaseEnd::Deadline));
}

use crate::club::player::transfer::PreContractAgreement;
use crate::competitions::global::GlobalCompetitions;
use crate::continent::Continent;
use crate::transfers::MarketMap;
use crate::transfers::deal::TransferReason;
use crate::transfers::gate::{
    Appraisal, AppraisalConfig, OfferView, PlayerOfferAppraisal, PlayerStance,
};
use crate::transfers::view::club::ClubView;
use crate::{SimulatorData, StaffCollection};
impl January {
    fn world(countries: Vec<Country>) -> SimulatorData {
        SimulatorData::new(
            Self::today().and_hms_opt(9, 0, 0).unwrap(),
            vec![Continent::new(1, "Europe".into(), countries, vec![])],
            GlobalCompetitions::new(vec![]),
        )
    }
    fn bid(buyer: u32) -> Country {
        let mut c = Self::country();
        let target =
            PlayerSummaryBuilder::one(&c, c.club(2).unwrap(), c.player(44).unwrap(), Self::today())
                .unwrap();
        let offer = Self::offer(buyer, 900_000.0);
        let id = c
            .bid_after_loan(
                &target,
                offer,
                TransferReason::default(),
                &MarketMap::default(),
                Self::today(),
            )
            .unwrap();
        let n = &c.transfer_market.negotiations[&id];
        assert_eq!((n.selling_club_id, n.buying_club_id), (1, buyer));
        assert!(
            n.after_loan
                .as_deref()
                .is_some_and(|p| p.earliest >= Self::end())
        );
        assert!(
            n.current_offer
                .personal_terms
                .as_ref()
                .unwrap()
                .playing_time
                .is_some()
        );
        assert_eq!(n.status, NegotiationStatus::Pending);
        let p = c.player(44).unwrap();
        assert!(p.is_on_loan() && p.future_purchase.is_none() && !p.move_is_agreed());
        c
    }
    fn appraisal() -> Appraisal {
        let mut offer = OfferView::neutral();
        offer.offered_wage = 90_000.0;
        PlayerOfferAppraisal::appraise(
            &PlayerStance::from_terms(19, 12.0, 45_000.0, 60_000.0),
            &offer,
            0.0,
            &AppraisalConfig::default(),
        )
    }
    fn signed(buyer: u32) -> SimulatorData {
        let mut c = Self::country();
        let n = Self::ready(&c, buyer, &Self::loan(&c));
        c.transfer_market.negotiations.insert(n.id, n);
        let mut data = Self::world(vec![c]);
        data.confirm_future_purchases(Self::today());
        data
    }
}
#[test]
fn purchase_d01() {
    let c = January::bid(2);
    assert_eq!(c.transfer_market.negotiations.len(), 1);
    assert!(c.transfer_market.transfer_history.is_empty());
}
#[test]
fn purchase_d02() {
    let c = January::bid(3);
    let talk = &c.transfer_market.negotiations[&1];
    assert_eq!(talk.after_loan.as_ref().unwrap().id.spell.borrower, 2);
    assert_eq!(talk.current_offer.base_fee.amount, 900_000.0);
}
#[test]
fn purchase_d03() {
    let mut c = January::country();
    let loan = January::loan(&c);
    let mut borrower = January::ready(&c, 2, &loan);
    borrower.after_loan.as_mut().unwrap().preference = Some(0.35);
    borrower.current_offer.base_fee.amount = 1_000_000.0;
    let mut rival = January::ready(&c, 3, &loan);
    rival.id = 78;
    rival.after_loan.as_mut().unwrap().id.negotiation = 78;
    c.transfer_market.negotiations.insert(77, borrower);
    c.transfer_market.negotiations.insert(78, rival);
    let mut data = January::world(vec![c]);
    data.confirm_future_purchases(January::today());
    assert_eq!(data.player(44).unwrap().future_purchase.unwrap().buyer, 3);
    let m = &data.country(1).unwrap().transfer_market;
    assert!(!m.negotiations[&77].reserves_arrival());
    assert!(m.negotiations[&78].delivery_pending());
}
#[test]
fn purchase_d04() {
    let c = January::country();
    let mut n = January::ready(&c, 3, &January::loan(&c));
    let deal = n.after_loan.as_mut().unwrap();
    let mut appraisal = January::appraisal();
    appraisal.utility = 0.25;
    assert!(appraisal.accepts());
    deal.parent_opening = Some(0.8);
    deal.appraise(&mut appraisal, 0.25);
    assert!(!appraisal.accepts());
    assert!(c.player(44).unwrap().is_on_loan());
}
#[test]
fn purchase_d05() {
    let c = January::country();
    let mut loan = January::loan(&c);
    Arc::make_mut(&mut loan).borrower_shortfall = 0.8;
    let score = |buyer| {
        let mut deal = January::ready(&c, buyer, &loan).after_loan.unwrap();
        let mut appraisal = January::appraisal();
        deal.appraise(&mut appraisal, 0.75);
        appraisal.utility
    };
    assert!(score(2) < score(3));
    assert_eq!(score(3), January::appraisal().utility);
}
#[test]
fn purchase_d06() {
    let c = January::country();
    let mut loan = January::loan(&c);
    Arc::make_mut(&mut loan)
        .authority
        .as_mut()
        .unwrap()
        .protected = true;
    let result = LoanPurchase::propose(&January::talk(2), &c, &loan, January::end());
    assert_eq!(
        result.unwrap_err(),
        TransferPlausibilityReason::ProtectedByOwner
    );
}
#[test]
fn purchase_d11() {
    let mut c = January::country();
    let mut loan = January::loan(&c);
    Arc::make_mut(&mut loan).option_price = Some(450_000);
    let mut n = January::ready(&c, 3, &loan);
    n.sign_after_loan(January::today());
    c.transfer_market.negotiations.insert(77, n);
    assert_eq!(ClubView::available_upfront(&c, 3, 0), Some(11_100_000.0));
    c.transfer_market
        .negotiations
        .get_mut(&77)
        .unwrap()
        .cancel_purchase(January::end(), PurchaseEnd::OptionExercised);
    assert_eq!(ClubView::available_upfront(&c, 3, 0), Some(12_000_000.0));
    assert!(c.transfer_market.transfer_history.is_empty());
}
#[test]
fn purchase_d12() {
    for reversed in [false, true] {
        let mut c = January::country();
        let mut other = TestCountry::new(2)
            .code("fr")
            .clubs(vec![TestClub::new(5).build()])
            .build();
        let loan = January::loan(&c);
        let home = January::ready(&c, 3, &loan);
        let away = January::ready(&other, 5, &loan);
        c.transfer_market.negotiations.insert(77, home);
        other.transfer_market.negotiations.insert(77, away);
        let mut countries = vec![c, other];
        if reversed {
            countries.reverse();
        }
        let mut data = January::world(countries);
        for _ in 0..2 {
            data.confirm_future_purchases(January::today());
        }
        assert_eq!(data.player(44).unwrap().future_purchase.unwrap().buyer, 3);
        assert!(data.country(1).unwrap().transfer_market.negotiations[&77].delivery_pending());
        assert!(!data.country(2).unwrap().transfer_market.negotiations[&77].reserves_arrival());
    }
}
#[test]
fn purchase_d13() {
    let mut data = January::signed(3);
    let c = data.country_mut(1).unwrap();
    let mut next = c.transfer_market.negotiations[&77].clone();
    next.player_id = 45;
    c.club_mut(3).unwrap().finance.wage_budget = Some(CurrencyValue::new(130_000.0, Currency::Usd));
    assert!(!next.funded_at_delivery(c));
    assert_eq!(ClubView::incoming_payroll(c, 3, 0), 110_000.0);
}
#[test]
fn purchase_d14() {
    let mut data = January::signed(2);
    let c = data.country_mut(1).unwrap();
    assert_eq!(c.player(44).unwrap().roster_wage(), 15_000);
    let n = &c.transfer_market.negotiations[&77];
    let term = n.shirt_term();
    assert!(term.start >= January::end());
    c.club_mut(2).unwrap().finance.wage_budget = Some(CurrencyValue::new(110_000.0, Currency::Usd));
    assert!(ClubView::can_reserve_offer_during(
        c, 2, 99, None, 0.0, 0, term, None
    ));
    assert!(!ClubView::can_reserve_offer_during(
        c, 2, 99, None, 0.0, 1, term, None
    ));
}
#[test]
fn purchase_d15() {
    let data = January::signed(3);
    let c = data.country(1).unwrap();
    assert_eq!(ClubView::available_upfront(c, 1, 0), Some(12_000_000.0));
    assert_eq!(ClubView::available_upfront(c, 3, 0), Some(11_100_000.0));
    assert!(
        c.transfer_market.transfer_history.is_empty()
            && c.transfer_market.pending_clauses.is_empty()
    );
}
#[test]
fn purchase_d16() {
    let mut data = January::signed(3);
    let p = data.player_mut(44).unwrap();
    let day = January::today();
    p.stage_pre_contract(
        PreContractAgreement {
            mandate: None,
            signing_reason: None,
            request_id: None,
            pitch: None,
            pitch_eligible: None,
            playing_time: None,
            to_club_id: 5,
            to_country_id: 2,
            annual_wage: 340_000,
            contract_years: 2,
            promised_status: None,
            agreed_on: day,
        },
        day,
    );
    assert!(p.pending_pre_contract().is_none());
    assert!(p.is_transfer_protected(day, None));
    assert!(!p.move_is_agreed());
    assert_eq!(p.future_purchase.unwrap().buyer, 3);
}
#[test]
fn purchase_d17() {
    let mut c = January::country();
    let mut n = January::ready(&c, 3, &January::loan(&c));
    n.after_loan.as_mut().unwrap().speaker = Some(889);
    c.transfer_market.negotiations.insert(77, n);
    let mut data = January::world(vec![c]);
    data.confirm_future_purchases(January::today());
    let c = data.country_mut(1).unwrap();
    c.club_mut(3).unwrap().teams.main_mut().unwrap().staffs = StaffCollection::new(vec![]);
    let n = &c.transfer_market.negotiations[&77];
    assert_eq!(n.after_loan.as_ref().unwrap().speaker, Some(889));
    assert_eq!(n.current_offer.resolved_annual_wage(), Some(110_000));
}

mod handover;
mod recruitment;
