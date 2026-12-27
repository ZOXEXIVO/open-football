use super::{Duration, MarketMap, NaiveDate, SimulatorData, TestCountry, TestDate};
use crate::club::board::SeasonTargets;
use crate::club::player::statistics::TestDisplay;
use crate::club::staff::perception::SeniorRole;
use crate::country::result::CountryResult;
use crate::country::result::transfers::{NegotiationPass, types::TransferActivitySummary};
use crate::shared::{Currency, CurrencyValue};
use crate::transfers::gate::build::Suitor;
use crate::transfers::gate::{MoveTerms, PursuitAction, TransferMovePlausibility};
use crate::transfers::loan::LoanValuation;
use crate::transfers::pipeline::PlayerSummary;
use crate::transfers::tests::kit::{TestClub, TestPlayer};
use crate::transfers::view::player::PlayerSummaryBuilder;
use crate::transfers::view::world::{WorldPool, WorldPoolIndex};
use crate::utils::random::engine::RandomEngine;
use crate::{
    ClubFinancialBalance, ClubLevelAnchor, Country, MatchTacticType, Player, PlayerClubContract,
    PlayerPositionType, Tactics, TeamInfo,
};
use std::sync::Arc;

struct Winter;

impl Winter {
    const SHIRT: PlayerPositionType = PlayerPositionType::AttackingMidfielderCenter;
    const PRICE: f64 = 6_700_000.0;

    fn day() -> NaiveDate {
        TestDate::on(2032, 1, 5)
    }

    fn midfielder(id: u32, rating: f32, manual: bool) -> Player {
        let day = Self::day();
        let mut player = TestPlayer::new(id)
            .on(day)
            .age(21)
            .position(Self::SHIRT)
            .fit()
            .contract_until(120_000, TestDate::on(2035, 6, 30))
            .build();
        if matches!(id, 43 | 44) {
            let start = TestDate::on(2031, 7, 12);
            let side = |name: &str| TeamInfo {
                name: name.into(),
                slug: name.into(),
                reputation: 7800,
                league_name: "Ligue 1".into(),
                league_slug: "ligue-1".into(),
            };
            let parent = side("parent");
            let host = side("borrower");
            if manual {
                player.on_manual_loan(&parent, &parent, &host, start);
            } else {
                player.on_loan(&parent, &host, 0.0, start);
            }
            player.contract_loan = Some(
                PlayerClubContract::new_loan(0, TestDate::on(2033, 5, 25), 1, 10, 2)
                    .starting_on(start),
            );
            player.begin_registration();
            player.is_force_match_selection = true;
            player.happiness.eligible_official_matches_since_join = 18;
            player.happiness.starts_since_join = 18;
            player.happiness.official_minutes_since_join = 1620;
        }
        Self::performances(&mut player, day, rating);
        player
    }

    fn performances(player: &mut Player, day: NaiveDate, rating: f32) {
        for week in (1..=18).rev() {
            TestDisplay::record(player, day - Duration::weeks(week), Self::SHIRT, rating);
        }
        for row in Arc::make_mut(player.statistics.appearances.as_mut().unwrap()) {
            let ctx = Arc::make_mut(&mut row.context);
            ctx.club_id = Some(2);
            ctx.team_id = Some(20);
            ctx.opponent_reputation = Some(7800);
            ctx.league_reputation = Some(7800);
            row.is_loan = player.contract_loan.is_some();
        }
    }

    fn level(country: &Country, id: u32) -> f32 {
        let team = country.club(2).unwrap().teams.main().unwrap();
        SeniorRole::read(
            team.players.find(id).unwrap(),
            Self::SHIRT,
            team,
            Self::day(),
        )
        .reading
        .unwrap()
        .level
    }

    fn country(rating: f32) -> Country {
        Self::market(rating, true)
    }

    fn market(rating: f32, manual: bool) -> Country {
        let mut club = TestClub::new(2)
            .reputation(9200)
            .balance(40_000_000)
            .players(vec![
                Self::midfielder(44, rating, manual),
                Self::midfielder(45, 7.8, false),
                Self::midfielder(46, 6.7, false),
            ])
            .build();
        club.teams.main_mut().unwrap().tactics = Some(Tactics::new(MatchTacticType::T4231));
        club.finance.transfer_budget = Some(CurrencyValue::new(15_000_000.0, Currency::Usd));
        club.finance.wage_budget = Some(CurrencyValue::new(8_000_000.0, Currency::Usd));
        for month in 1..=12 {
            let mut month_end = ClubFinancialBalance::new(40_000_000);
            month_end.income = 10_000_000;
            club.finance
                .history
                .add(TestDate::on(2031, month, 1), month_end);
        }
        let mut country = TestCountry::new(1)
            .code("fr")
            .name("France")
            .league_reputation(7800)
            .clubs(vec![TestClub::new(1).reputation(8500).build(), club])
            .build();
        country.transfer_market.transfer_window_open = true;
        country
    }

    fn target(c: &Country, id: u32, price: f64) -> PlayerSummary {
        Self::target_on(c, id, price, Self::day())
    }

    fn target_on(c: &Country, id: u32, price: f64, day: NaiveDate) -> PlayerSummary {
        let mut target =
            PlayerSummaryBuilder::one(c, c.club(2).unwrap(), c.player(id).unwrap(), day).unwrap();
        let owner = Arc::make_mut(target.loan.as_mut().unwrap())
            .authority
            .as_mut()
            .unwrap();
        owner.price = price;
        owner.listed = true;
        target
    }

    fn review(c: &mut Country, targets: &[PlayerSummary]) {
        Self::review_on(c, targets, Self::day());
    }

    fn review_on(c: &mut Country, targets: &[PlayerSummary], day: NaiveDate) {
        let index = WorldPoolIndex::build(targets);
        c.seek_post_loan_signings(WorldPool::new(targets, &index), &MarketMap::default(), day);
    }
}

#[test]
fn winter_starts_alone_cannot_justify_a_permanent_bid() {
    let _seed = RandomEngine::hold_seed_for_test(4);
    let mut c = Winter::country(6.16);
    let target = Winter::target(&c, 44, Winter::PRICE);
    let day = Winter::day();
    let suitor = Suitor::of(&c, c.club(2).unwrap(), day);
    let (arrival, _) = target.loan.as_ref().unwrap().delivery(&c, day).unwrap();
    let role = suitor.post_loan_role(&target, arrival);
    let mut terms = MoveTerms::purchase(false).when_available(&target);
    terms.fee = Some(Winter::PRICE);
    let assessment = TransferMovePlausibility::read(&suitor, &target, terms, &MarketMap::default());
    assert!(
        assessment.reaches(PursuitAction::Negotiate.needs()),
        "{assessment:?} {role:?}"
    );
    assert!(role.unwrap().share > 0.0);
    let team = c.club(2).unwrap().teams.main().unwrap();
    let reading = SeniorRole::read(c.player(44).unwrap(), Winter::SHIRT, team, day)
        .reading
        .unwrap();
    let anchor = ClubLevelAnchor::for_reputation(suitor.standing);
    assert!(
        reading.level < f32::from(anchor.rotation_floor(Winter::SHIRT.position_group())),
        "{reading:?}"
    );
    assert_eq!(c.player(44).unwrap().loan_usage().starts, 18);
    Winter::review(&mut c, &[target]);
    let bids: Vec<_> = c
        .transfer_market
        .negotiations
        .values()
        .map(|n| n.current_offer.base_fee.amount)
        .collect();
    assert!(bids.is_empty(), "unexpected permanent bids {bids:?}");
    let player = c.player(44).unwrap();
    assert!(player.is_on_loan() && player.future_purchase.is_none());
}

#[test]
fn reaching_the_rotation_standard_does_not_displace_better_cover() {
    let _seed = RandomEngine::hold_seed_for_test(4);
    let mut c = Winter::country(6.5);
    let team = c.club(2).unwrap().teams.main().unwrap();
    let level = |id| Winter::level(&c, id);
    let anchor = ClubLevelAnchor::for_reputation(team.reputation.overall_score());
    assert!(level(44) > f32::from(anchor.rotation_floor(Winter::SHIRT.position_group())));
    assert!(level(44) < level(46) && level(46) < level(45));
    let target = Winter::target(&c, 44, 200_000.0);
    Winter::review(&mut c, &[target]);
    assert!(c.transfer_market.negotiations.is_empty());
}

#[test]
fn winter_rotation_compares_the_deputy_and_skips_an_unsuitable_first_choice() {
    let _seed = RandomEngine::hold_seed_for_test(4);
    let mut c = Winter::country(7.5);
    let host = c.club_mut(2).unwrap();
    host.teams
        .main_mut()
        .unwrap()
        .players
        .add(Winter::midfielder(43, 6.16, true));
    let level = |id| Winter::level(&c, id);
    let levels = [level(45), level(44), level(46), level(43)];
    assert!(
        levels.windows(2).all(|pair| pair[0] > pair[1]),
        "{levels:?}"
    );
    let weak = Winter::target(&c, 43, 200_000.0);
    let useful = Winter::target(&c, 44, 200_000.0);
    Winter::review(&mut c, &[weak, useful]);
    let bids = &c.transfer_market.negotiations;
    assert_eq!(bids.len(), 1, "{levels:?}");
    let bid = bids.values().next().unwrap();
    assert_eq!(bid.player_id, 44);
    assert!(bid.shortlist_request_id.is_none());
    let role = bid
        .current_offer
        .personal_terms
        .as_ref()
        .unwrap()
        .playing_time
        .as_ref()
        .unwrap();
    assert_eq!(role.position, Winter::SHIRT);
    assert!(role.share > 0.0 && role.share <= 0.60, "{role:?}");
}

#[test]
fn winter_review_needs_evidence_and_uncommitted_minutes() {
    let _seed = RandomEngine::hold_seed_for_test(4);
    for promised in [false, true] {
        let mut c = Winter::country(7.5);
        if promised {
            let mut target = Winter::target(&c, 44, 200_000.0);
            target.role_levels.retain(|slot| slot == Winter::SHIRT);
            let day = Winter::day();
            let (start, _) = target.loan.as_deref().unwrap().delivery(&c, day).unwrap();
            let mut role = Suitor::of(&c, c.club(2).unwrap(), day)
                .post_loan_role(&target, start)
                .unwrap();
            role.share = 1.0;
            let mut prior = super::January::talk(2);
            prior.player_id = 88;
            prior.current_offer.offered_date = start;
            prior
                .current_offer
                .personal_terms
                .as_mut()
                .unwrap()
                .playing_time = Some(role);
            c.transfer_market.negotiations.insert(prior.id, prior);
        } else {
            c.player_mut(44).unwrap().statistics = Default::default();
        }
        let target = Winter::target(&c, 44, 200_000.0);
        Winter::review(&mut c, &[target]);
        assert_eq!(c.transfer_market.negotiations.len(), usize::from(promised));
        let p = c.player(44).unwrap();
        assert!(p.is_on_loan() && p.future_purchase.is_none());
    }
}

#[test]
fn permanent_terms_price_the_work_and_the_full_wage_once() {
    let _seed = RandomEngine::hold_seed_for_test(4);
    let mut limits = Vec::new();
    for (budget, loan_wage) in [
        (150_000_000.0, 0),
        (300_000_000.0, 0),
        (300_000_000.0, 120_000),
    ] {
        let mut c = Winter::country(7.5);
        let host = c.club_mut(2).unwrap();
        host.finance.transfer_budget = Some(CurrencyValue::new(budget, Currency::Usd));
        let player = c.player_mut(44).unwrap();
        player.contract_loan.as_mut().unwrap().salary = loan_wage;
        let mut target = Winter::target(&c, 44, 200_000.0);
        target.asking_wage = 100_000.0;
        Winter::review(&mut c, &[target]);
        let n = c.transfer_market.negotiations.values().next().unwrap();
        let limit = n.buyer_ceiling_fee.unwrap();
        assert!(limit >= 200_000.0 && limit < budget, "{limit}");
        assert_eq!(n.current_offer.base_fee.amount, 200_000.0);
        let full = (120_000.0_f64 * 1.12).ceil() as u32;
        assert_eq!(n.current_offer.resolved_annual_wage(), Some(full));
        assert_eq!(n.opening_salary, Some(full));
        limits.push(limit);
    }
    assert!(
        limits.windows(2).all(|pair| pair[0] == pair[1]),
        "{limits:?}"
    );

    // The same useful player is still affordable in cash, but the owner
    // will only release him for more than this role is worth.
    let mut c = Winter::country(7.5);
    let host = c.club_mut(2).unwrap();
    host.finance.transfer_budget = Some(CurrencyValue::new(300_000_000.0, Currency::Usd));
    let mut target = Winter::target(&c, 44, 200_000.0);
    target.asking_wage = 100_000.0;
    let loan = Arc::make_mut(target.loan.as_mut().unwrap());
    let owner = loan.authority.as_mut().unwrap();
    owner.protected = true;
    owner.valuation = Some(LoanValuation {
        spell: loan.spell,
        opening: 100_000.0,
        current: limits[0] + 1.0,
    });
    Winter::review(&mut c, &[target]);
    assert!(c.transfer_market.negotiations.is_empty());
}

#[test]
fn a_fully_subsidised_loan_can_be_too_expensive_to_keep() {
    let _seed = RandomEngine::hold_seed_for_test(4);
    let mut c = Winter::country(7.5);
    let host = c.club_mut(2).unwrap();
    host.finance.wage_budget = Some(CurrencyValue::new(300_000_000.0, Currency::Usd));
    host.board.season_targets = Some(SeasonTargets {
        max_squad_size: 30,
        wage_budget: 300_000_000,
        ..Default::default()
    });
    c.player_mut(44).unwrap().contract.as_mut().unwrap().salary = 100_000_000;
    let target = Winter::target(&c, 44, 1.0);
    let loan = target.loan.as_deref().unwrap();
    assert_eq!(loan.borrower_wage, 0);
    assert_eq!(loan.full_wage, Some(100_000_000));
    let suitor = Suitor::of(&c, c.club(2).unwrap(), Winter::day());
    assert!(suitor.can_hold(&target, 112_000_001.0));
    Winter::review(&mut c, &[target]);
    assert!(c.transfer_market.negotiations.is_empty());
}

#[test]
fn force_selected_and_loan_origin_do_not_change_the_decision_or_terms() {
    for (rating, qualifies) in [(6.16, false), (7.5, true)] {
        let mut results = Vec::new();
        for (manual, forced) in [(false, false), (false, true), (true, false), (true, true)] {
            let _seed = RandomEngine::hold_seed_for_test(4);
            let mut c = Winter::market(rating, manual);
            c.player_mut(44).unwrap().is_force_match_selection = forced;
            let target = Winter::target(&c, 44, 200_000.0);
            Winter::review(&mut c, &[target]);
            assert_eq!(c.player(44).unwrap().is_force_match_selection, forced);
            let bids = &c.transfer_market.negotiations;
            assert_eq!(
                bids.len(),
                usize::from(qualifies),
                "manual={manual} forced={forced}"
            );
            results.push(bids.values().next().map(|n| {
                let offer = &n.current_offer;
                (
                    offer
                        .personal_terms
                        .as_ref()
                        .unwrap()
                        .playing_time
                        .clone()
                        .unwrap(),
                    offer.resolved_annual_wage().unwrap(),
                    offer.base_fee.amount,
                    n.buyer_ceiling_fee.unwrap(),
                )
            }));
        }
        assert!(
            results.windows(2).all(|pair| pair[0] == pair[1]),
            "{results:?}"
        );
    }
}

#[test]
fn a_better_second_half_of_the_season_only_counts_at_a_later_review() {
    let _seed = RandomEngine::hold_seed_for_test(4);
    let mut c = Winter::country(6.16);
    let summer = Winter::day() + Duration::weeks(26);
    // Keep both periods in the record so January has to respect the dates.
    Winter::performances(c.player_mut(44).unwrap(), summer, 8.5);
    let january = Winter::target(&c, 44, 200_000.0);
    Winter::review(&mut c, &[january]);
    assert!(c.transfer_market.negotiations.is_empty());
    let player = c.player_mut(44).unwrap();
    player.happiness.eligible_official_matches_since_join = 36;
    player.happiness.starts_since_join = 36;
    player.happiness.official_minutes_since_join = 3240;
    let target = Winter::target_on(&c, 44, 200_000.0, summer);
    Winter::review_on(&mut c, &[target], summer);
    assert_eq!(c.transfer_market.negotiations.len(), 1);
}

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
