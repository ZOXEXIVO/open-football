use super::*;
use core::transfers::{TransferListingOrigin, TransferOffer};

struct Listings;

impl Listings {
    fn day() -> NaiveDate {
        NaiveDate::from_ymd_opt(2031, 11, 1).unwrap()
    }

    fn view(data: &SimulatorData, i18n: &I18n) -> TransfersView {
        let team = data.club(11).unwrap().teams.main().unwrap();
        TransfersView::build(&data.free_agents[0], Some(team), data, i18n, Self::day())
    }

    fn loan() -> TransferListing {
        TransferListing::new(
            1,
            11,
            110,
            CurrencyValue::new(0.0, Currency::Usd),
            Self::day(),
            TransferListingType::Loan,
        )
    }

    fn sale() -> TransferListing {
        let mut row = TransferListing::new(
            1,
            11,
            110,
            CurrencyValue::new(375_000.0, Currency::Usd),
            Self::day().pred_opt().unwrap(),
            TransferListingType::Transfer,
        );
        row.status = TransferListingStatus::InNegotiation;
        row.reason = Some("dec_reason_wage_relief".into());
        row
    }
}

#[test]
fn public_terms_and_reasons_survive_either_publication_order_and_independent_withdrawal() {
    let i18n = I18n::for_test(en_map());
    for loan_first in [true, false] {
        let mut data = monitoring_world();
        let mut rows = [Listings::loan(), Listings::sale()];
        if !loan_first {
            rows.reverse();
        }
        let market = &mut data.country_mut(1).unwrap().transfer_market;
        for row in rows {
            market.add_listing(row.clone());
            market.add_listing(row);
        }
        let view = Listings::view(&data, &i18n);
        assert_eq!(view.listings.len(), 2);
        let sale = &view.listings[0];
        let loan = &view.listings[1];
        assert_eq!(sale.listing_type_key, "listing_type_transfer");
        assert_eq!(sale.asking_price, "375.0K");
        assert_eq!(view.transfer_status.asking_price, sale.asking_price);
        assert_eq!(sale.status_key, "listing_status_negotiating");
        assert_eq!(sale.listed_date, "31.10.2031");
        assert_eq!(sale.reason, i18n.t("dec_reason_wage_relief"));
        assert_eq!(loan.listing_type_key, "listing_type_loan");
        assert_eq!(loan.asking_price, "0.00");
        assert_eq!(loan.status_key, "listing_status_available");
        assert_eq!(loan.listed_date, "01.11.2031");
        // The later pathway change does not replace the board's reason.
        assert_eq!(loan.reason, i18n.t("dec_reason_development_pathway"));
        let market = &mut data.country_mut(1).unwrap().transfer_market;
        market.listings[0].status = TransferListingStatus::Cancelled;
        let remaining = Listings::view(&data, &i18n);
        assert_eq!(remaining.listings.len(), 1);
        let survivor = if loan_first { sale } else { loan };
        assert_eq!(remaining.listings[0].reason, survivor.reason);
        assert_eq!(remaining.listings[0].asking_price, survivor.asking_price);
        assert_eq!(
            remaining.transfer_status.asking_price.is_empty(),
            !loan_first
        );
    }
}

#[test]
fn neither_an_old_decision_nor_a_private_bid_is_a_sale_advertisement() {
    let mut data = monitoring_world();
    let day = Listings::day();
    let i18n = I18n::for_test(en_map());
    data.free_agents[0].statuses.add(day, PlayerStatusType::Lst);
    data.free_agents[0].statuses.add(day, PlayerStatusType::Req);
    let mut private = Listings::sale();
    private.origin = TransferListingOrigin::SyntheticUnsolicited;
    let market = &mut data.country_mut(1).unwrap().transfer_market;
    market.add_listing(private);
    let offer = TransferOffer::new(CurrencyValue::new(360_000.0, Currency::Usd), 12, day);
    market
        .start_negotiation(1, 12, offer, day, 0.5, 0.5, 23, 0.5)
        .unwrap();
    let view = Listings::view(&data, &i18n);
    assert!(view.listings.is_empty());
    assert_eq!(
        view.transfer_status.status_keys,
        ["player_status_requested"]
    );
    assert!(view.transfer_status.asking_price.is_empty());
    assert_eq!(view.negotiations.len(), 1);
    assert_eq!(view.negotiations[0].offer_amount, "360.0K");
    let market = &mut data.country_mut(1).unwrap().transfer_market;
    market.add_listing(Listings::loan());
    let view = Listings::view(&data, &i18n);
    assert_eq!(view.listings.len(), 1);
    assert_eq!(
        view.listings[0].reason,
        i18n.t("dec_reason_development_pathway")
    );
    assert_eq!(
        view.transfer_status.status_keys,
        ["player_status_loan_listed", "player_status_requested"]
    );
    assert_eq!(view.negotiations.len(), 1);
}

#[test]
fn an_unknown_reason_never_comes_from_the_other_route_or_an_earlier_listing() {
    let mut data = monitoring_world();
    let market = &mut data.country_mut(1).unwrap().transfer_market;
    let mut sale = Listings::sale();
    sale.reason = None;
    sale.listed_date = Listings::day();
    market.add_listing(sale);
    let mut loan = Listings::loan();
    loan.listed_date = Listings::day().succ_opt().unwrap();
    market.add_listing(loan);
    let mut other_owner = Listings::sale();
    other_owner.club_id = 12;
    market.add_listing(other_owner);
    let view = Listings::view(&data, &I18n::for_test(en_map()));
    assert_eq!(view.listings.len(), 2);
    assert!(view.listings.iter().all(|l| l.reason.is_empty()));
}
