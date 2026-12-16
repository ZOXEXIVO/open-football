use super::{ListingPass, LoanOutReason, LoanPipeline, TransferActivitySummary};
use crate::SimulatorData;
use crate::club::player::statistics::TestDisplay;
use crate::transfers::loan::PlacementRequest;
use crate::transfers::squad::development::DevelopmentMarket;
use chrono::{Duration, NaiveDate};

struct Outreach;

impl Outreach {
    fn publish(data: &mut SimulatorData, day: NaiveDate) {
        let c = data.country_mut(1).unwrap();
        ListingPass::list_players_from_pipeline(c, day, &mut TransferActivitySummary::new());
        LoanPipeline::process_loan_out_listings(c, day);
    }

    fn review(data: &mut SimulatorData, day: NaiveDate) {
        let market = DevelopmentMarket::world(data);
        LoanPipeline::review_placements(data, &market, day);
    }
}

#[test]
fn a_formal_request_preserves_an_approved_loan() {
    use crate::PlayerStatusType;
    use crate::club::player::model::player::TransferRequestReason;
    use crate::transfers::TransferListingType;
    let (mut data, day) = LoanPipeline::blocked_keepers();
    Outreach::publish(&mut data, day);
    let c = data.country_mut(1).unwrap();
    let p = c.club_mut(1).unwrap().teams.teams[1]
        .players
        .find_mut(200)
        .unwrap();
    assert!(!p.statuses.has(PlayerStatusType::Req));
    p.statuses.add(day, PlayerStatusType::Req);
    p.transfer_request_reasons
        .push(TransferRequestReason::WantsFirstTeamFootball);
    Outreach::publish(&mut data, day + Duration::days(1));
    let c = data.country(1).unwrap();
    let club = c.club(1).unwrap();
    let p = club.teams.teams[1].players.find(200).unwrap();
    assert_eq!(
        c.transfer_market
            .get_listing_by_player(200)
            .unwrap()
            .listing_type,
        TransferListingType::Loan
    );
    assert_eq!(
        c.transfer_market
            .listings
            .iter()
            .filter(|l| l.player_id == 200)
            .count(),
        1
    );
    assert!(p.statuses.has(PlayerStatusType::Loa));
    assert!(!p.statuses.has(PlayerStatusType::Lst));
    assert!(PlacementRequest::of(club, 200).is_some());
}

#[test]
fn reserve_publication_preserves_both_requests_and_commits_one_shirt() {
    let (mut data, day) = LoanPipeline::blocked_keepers();
    for _ in 0..2 {
        Outreach::publish(&mut data, day);
        Outreach::review(&mut data, day);
    }
    let c = data.country(1).unwrap();
    let club = c.club(1).unwrap();
    for id in [200, 201] {
        let p = club.teams.teams[1].players.find(id).unwrap();
        assert_eq!(p.loan_purpose(), Some(LoanOutReason::NeedsGameTime));
        assert_eq!(p.loan_subsidy(), 0.85);
        let request = PlacementRequest::of(club, id).unwrap();
        assert_eq!(request.minimum, 0.5);
        let row = c.transfer_market.get_listing_by_player(id).unwrap();
        assert_eq!((row.listed_date, row.asking_price.amount), (day, 0.0));
        assert_eq!(
            c.transfer_market
                .listings
                .iter()
                .filter(|l| l.player_id == id)
                .count(),
            1
        );
    }
    assert!(c.transfer_market.has_active_negotiation_for(200, 2));
    assert!(!c.transfer_market.has_active_negotiation_for(201, 2));
    let terms = c
        .transfer_market
        .negotiations
        .values()
        .find(|n| n.player_id == 200)
        .unwrap()
        .current_offer
        .personal_terms
        .as_ref()
        .unwrap();
    use crate::WageCalculator;
    let (wage, fee) = WageCalculator::loan_wage_split_v2(20_000, 0.54, 0.85);
    assert_eq!(
        (terms.borrower_wage, terms.loan_match_fee),
        (Some(wage), Some(fee))
    );
}

#[test]
fn renewed_request_uses_the_surviving_free_listing_only_after_approval() {
    let (mut data, day) = LoanPipeline::blocked_keepers();
    Outreach::publish(&mut data, day);
    let country = data.country_mut(1).unwrap();
    country.transfer_market.check_transfer_window(false);
    country
        .club_mut(1)
        .unwrap()
        .on_window_closed(day + Duration::days(27));
    let next = NaiveDate::from_ymd_opt(2026, 7, 6).unwrap();
    country.transfer_market.check_transfer_window(true);
    data.date = next.and_hms_opt(12, 0, 0).unwrap();
    Outreach::review(&mut data, next);
    assert!(
        data.country(1)
            .unwrap()
            .transfer_market
            .negotiations
            .is_empty()
    );
    let country = data.country_mut(1).unwrap();
    let club = country.club_mut(1).unwrap();
    TestDisplay::at_level(club.teams.teams[1].players.find_mut(200).unwrap(), next, 80);
    club.on_pathway_loan_staged(200, LoanOutReason::NeedsGameTime, next);
    LoanPipeline::process_loan_out_listings(country, next);
    Outreach::review(&mut data, next);
    let c = data.country(1).unwrap();
    let row = c.transfer_market.get_listing_by_player(200).unwrap();
    assert_eq!((row.listed_date, row.asking_price.amount), (day, 0.0));
    assert!(c.transfer_market.has_active_negotiation_for(200, 2));
    assert!(!c.transfer_market.has_active_negotiation_for(201, 2));
}

#[test]
fn first_team_republication_preserves_supported_terms() {
    let (mut data, day) = LoanPipeline::blocked_keepers();
    let club = data.country_mut(1).unwrap().club_mut(1).unwrap();
    let player = club.teams.teams[1].players.take_player(&200).unwrap();
    club.teams.teams[0].players.add(player);
    let original = PlacementRequest::of(club, 200);
    Outreach::publish(&mut data, day);
    let quote = data
        .country(1)
        .unwrap()
        .transfer_market
        .get_listing_by_player(200)
        .unwrap()
        .asking_price
        .amount;
    Outreach::publish(&mut data, day + Duration::days(1));
    let c = data.country(1).unwrap();
    let club = c.club(1).unwrap();
    assert_eq!(PlacementRequest::of(club, 200), original);
    assert_eq!(
        club.teams.teams[0]
            .players
            .find(200)
            .unwrap()
            .loan_subsidy(),
        0.85
    );
    let rows: Vec<_> = c
        .transfer_market
        .listings
        .iter()
        .filter(|l| l.player_id == 200)
        .collect();
    assert_eq!(rows.len(), 1);
    assert_eq!(
        (rows[0].listed_date, rows[0].asking_price.amount),
        (day, quote)
    );
}

#[test]
fn age_and_a_squad_change_do_not_convert_or_reset_an_approved_search() {
    use crate::transfers::TransferListingType;
    for senior in [true, false] {
        let (mut data, day) = LoanPipeline::blocked_keepers();
        Outreach::publish(&mut data, day);
        let club = data.club_mut(1).unwrap();
        let mut p = club.teams.teams[1].players.take_player(&200).unwrap();
        p.consider_sale(day);
        let index = usize::from(!senior);
        club.teams.teams[index].players.add(p);
        for days in [179, 180, 181, 365] {
            let at = day + Duration::days(days);
            data.country_mut(1).unwrap().transfer_market.update(at);
            Outreach::publish(&mut data, at);
            let market = &data.country(1).unwrap().transfer_market;
            let loan = market
                .public_listing(1, 200, TransferListingType::Loan)
                .unwrap();
            assert_eq!(
                (
                    loan.listed_date,
                    loan.asking_price.amount,
                    loan.exposure_days
                ),
                (day, 0.0, 0)
            );
            assert_eq!(loan.team_id, data.club(1).unwrap().teams.teams[index].id);
            assert!(
                market
                    .public_listing(1, 200, TransferListingType::Transfer)
                    .is_none()
            );
        }
    }
}

#[test]
fn a_named_sale_keeps_the_loan_quote_and_the_borrowers_vacancy_in_both_orders() {
    use crate::PlayerStatusType;
    use crate::club::board::sale::ForcedSaleTarget;
    use crate::transfers::TransferListingType;
    for loan_first in [true, false] {
        let (mut data, day) = LoanPipeline::blocked_keepers();
        if loan_first {
            Outreach::publish(&mut data, day);
        }
        let now = day + Duration::days(1);
        let club = data.club_mut(1).unwrap();
        club.board.open_sale_mandate(
            ForcedSaleTarget {
                player_id: 200,
                asking_price: 8_000_000.0,
            },
            0.0,
            now,
        );
        club.teams.teams[1]
            .players
            .find_mut(200)
            .unwrap()
            .statuses
            .add(now, PlayerStatusType::Bid);
        for _ in 0..2 {
            Outreach::publish(&mut data, now);
        }
        let club = data.club(1).unwrap();
        let team = &club.teams.teams[1];
        assert_eq!(
            team.transfer_list
                .items()
                .iter()
                .find(|r| r.player_id == 200)
                .unwrap()
                .amount
                .amount,
            8_000_000.0
        );
        let m = &data.country(1).unwrap().transfer_market;
        assert_eq!(m.listings.iter().filter(|l| l.player_id == 200).count(), 2);
        let loan = m.public_listing(1, 200, TransferListingType::Loan).unwrap();
        assert_eq!(loan.asking_price.amount, 0.0);
        assert_eq!(loan.listed_date, if loan_first { day } else { now });
        assert_eq!(
            m.public_listing(1, 200, TransferListingType::Transfer)
                .unwrap()
                .listed_date,
            now
        );
        Outreach::review(&mut data, now);
        let c = data.country_mut(1).unwrap();
        let n = c
            .transfer_market
            .negotiations
            .values()
            .find(|n| n.player_id == 200)
            .unwrap();
        let row = n.listing_id as usize;
        assert!(n.is_loan);
        c.club_mut(1).unwrap().board.sale_mandate = None;
        ListingPass::withdraw_what_he_stopped_asking_for(c, now);
        assert_eq!(
            c.transfer_market.listings[row].listing_type,
            TransferListingType::Loan
        );
        assert!(c.transfer_market.listings[row].status.is_open());
        assert!(
            c.transfer_market
                .public_listing(1, 200, TransferListingType::Transfer)
                .is_none()
        );
        let team = &c.club(1).unwrap().teams.teams[1];
        assert_eq!(
            team.transfer_list
                .items()
                .iter()
                .find(|r| r.player_id == 200)
                .unwrap()
                .amount
                .amount,
            0.0
        );
    }
}
