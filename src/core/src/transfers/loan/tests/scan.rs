//! End-to-end tests for the loan-market scan: a parent club, a borrowing
//! club, and one country wrapping both.
//!
//! Worlds come from [`crate::transfers::tests::kit`]; what stays here is what
//! this module is about — a keeper who is fully fit and whose skills match
//! his ability, because the scan reads both.

use super::super::*;
use crate::club::player::statistics::TestDisplay;
use crate::shared::{Currency, CurrencyValue};
use crate::transfers::loan::LoanPipeline;
use crate::transfers::market::{TransferListing, TransferListingOrigin, TransferListingType};
use crate::transfers::tests::kit::{TestClub, TestCountry, TestPlayer, TestTeam};
use crate::transfers::{LoanOutCandidate, LoanOutReason, LoanOutStatus};
use crate::utils::random::engine::RandomEngine;
use crate::{Club, Country, Player, PlayerPositionType, PlayerSquadStatus, Team, TeamType};
use chrono::{Datelike, Duration, NaiveDate, Weekday};

/// Fixtures for the scan, on a unit struct per the project's
/// no-free-helpers convention.
struct Fx;

impl Fx {
    /// A Monday inside a window-agnostic part of the calendar — the
    /// unsolicited pool only builds on Mondays.
    fn monday() -> NaiveDate {
        let d = NaiveDate::from_ymd_opt(2026, 1, 5).unwrap();
        assert_eq!(d.weekday(), Weekday::Mon, "fixture date must be a Monday");
        d
    }

    fn keeper(id: u32, ca: u8, pa: u8, age: u8, youth: bool) -> Player {
        let expiration = NaiveDate::from_ymd_opt(2030, 6, 30).unwrap();
        let player = TestPlayer::new(id)
            .position(PlayerPositionType::Goalkeeper)
            .position_level(18)
            .ability(ca)
            .potential(pa)
            .age(age)
            .on(NaiveDate::from_ymd_opt(2026, 1, 1).unwrap())
            .skills_match_ability()
            .fit()
            .squad_status(PlayerSquadStatus::NotYetSet);
        let mut player = if youth {
            player.youth_contract_until(10_000, expiration).build()
        } else {
            player.contract_until(20_000, expiration).build()
        };
        TestDisplay::at_level(&mut player, Self::monday(), ca);
        player
    }

    fn team(id: u32, club_id: u32, tt: TeamType, world: u16, players: Vec<Player>) -> Team {
        TestTeam::new(id)
            .club_id(club_id)
            .name(&format!("t{id}"))
            .team_type(tt)
            .reputation(world)
            .players(players)
            .build()
    }

    fn club(id: u32, teams: Vec<Team>, balance: i64) -> Club {
        TestClub::new(id)
            .name(&format!("Club{id}"))
            .balance(balance)
            .teams(teams)
            .build()
    }

    fn country(clubs: Vec<Club>) -> Country {
        TestCountry::new(1)
            .code("EN")
            .league_reputation(500)
            .clubs(clubs)
            .build()
    }

    /// Put an Available loan listing on the market for `player_id`,
    /// advertised free (a development loan). This is what the seller-
    /// side broadcast reads — the equivalent of the parent club having
    /// loan-listed the player.
    fn loan_list(country: &mut Country, player_id: u32, club_id: u32, team_id: u32) {
        country
            .transfer_market
            .add_listing(TransferListing::new_with_origin(
                player_id,
                club_id,
                team_id,
                CurrencyValue {
                    amount: 0.0,
                    currency: Currency::Usd,
                },
                Self::monday(),
                TransferListingType::Loan,
                TransferListingOrigin::SellerListed,
            ));
    }
}

/// The headline case: an Elite club's young, unlisted reserve keeper is
/// approached on loan by a Regional club that has a keeper vacancy. This
/// is exactly "no club has interest in my U18/U20 keeper" — and the only
/// way interest registers is an actual negotiation, so the scan must
/// create one.
#[test]
fn regional_club_makes_unsolicited_loan_approach_for_elite_youth_keeper() {
    let date = Fx::monday();

    // Elite parent (world 9000): three senior keepers on the main roster
    // plus one young, unlisted keeper in the reserves.
    let parent_main = Fx::team(
        10,
        1,
        TeamType::Main,
        9000,
        vec![
            Fx::keeper(101, 120, 120, 28, false),
            Fx::keeper(102, 118, 118, 26, false),
            Fx::keeper(103, 115, 115, 30, false),
        ],
    );
    let parent_reserve = Fx::team(
        11,
        1,
        TeamType::Reserve,
        6000,
        vec![Fx::keeper(200, 70, 150, 18, true)],
    );
    let parent = Fx::club(1, vec![parent_main, parent_reserve], 50_000_000);

    // Regional borrower (world 4000) with two weak keepers and budget.
    let borrower_main = Fx::team(
        20,
        2,
        TeamType::Main,
        4000,
        vec![
            Fx::keeper(301, 55, 55, 27, false),
            Fx::keeper(302, 50, 50, 29, false),
        ],
    );
    let mut borrower = Fx::club(2, vec![borrower_main], 5_000_000);
    borrower.transfer_plan.initialized = true;

    let mut country = Fx::country(vec![parent, borrower]);

    LoanPipeline::scan_loan_market(&mut country, date);

    assert!(
        country.transfer_market.has_active_negotiation_for(200, 2),
        "a Regional club should make an unsolicited loan approach for the Elite club's \
         young reserve keeper — this is the interest that was never registering"
    );
}

/// The production-realistic case: the borrowing club is broke. The old
/// `value * 0.10` asking made the loan fee exceed a poor club's tiny
/// `max_loan_fee`, silently filtering the prospect out. A development
/// loan now goes out free, so a cash-strapped club can still take him.
#[test]
fn cash_strapped_borrower_still_approaches_on_a_free_development_loan() {
    let date = Fx::monday();

    let parent_main = Fx::team(
        10,
        1,
        TeamType::Main,
        9000,
        vec![
            Fx::keeper(101, 120, 120, 28, false),
            Fx::keeper(102, 118, 118, 26, false),
            Fx::keeper(103, 115, 115, 30, false),
        ],
    );
    let parent_reserve = Fx::team(
        11,
        1,
        TeamType::Reserve,
        6000,
        vec![Fx::keeper(200, 70, 150, 18, true)],
    );
    let parent = Fx::club(1, vec![parent_main, parent_reserve], 50_000_000);

    // Negative balance → `max_loan_fee` is just 50k. A value-based fee
    // would have blocked the prospect; a free development loan must not.
    let borrower_main = Fx::team(
        20,
        2,
        TeamType::Main,
        4000,
        vec![
            Fx::keeper(301, 55, 55, 27, false),
            Fx::keeper(302, 50, 50, 29, false),
        ],
    );
    let mut borrower = Fx::club(2, vec![borrower_main], -2_000_000);
    borrower.transfer_plan.initialized = true;

    let mut country = Fx::country(vec![parent, borrower]);

    LoanPipeline::scan_loan_market(&mut country, date);

    assert!(
        country.transfer_market.has_active_negotiation_for(200, 2),
        "a cash-strapped club must still take a youngster on a free development loan"
    );
    let listing = country
        .transfer_market
        .listings
        .iter()
        .find(|l| l.player_id == 200)
        .expect("the approach must back itself with a synthetic loan listing");
    assert_eq!(
        listing.asking_price.amount, 0.0,
        "a development loan must be advertised free so a poor club's loan-fee cap can't filter it"
    );
}

/// Fix A end-to-end through the seller push: a full-but-weak GK line no
/// longer blocks a development keeper. The borrower already fields THREE
/// keepers (78 / 75 / 72), so a cover loan would need an impossible 88 to
/// clear best + 10 — but an 85-CA loan-listed prospect is a clear upgrade
/// on the fringe keeper he displaces, so the broadcast now places him
/// where before no club could take him.
#[test]
fn broadcast_places_development_keeper_into_full_but_weak_line() {
    let date = Fx::monday();

    let parent_main = Fx::team(
        10,
        1,
        TeamType::Main,
        9000,
        vec![
            Fx::keeper(101, 120, 120, 28, false),
            Fx::keeper(102, 118, 118, 26, false),
            Fx::keeper(103, 115, 115, 30, false),
        ],
    );
    let parent_reserve = Fx::team(
        11,
        1,
        TeamType::Reserve,
        6000,
        vec![Fx::keeper(200, 85, 150, 19, true)],
    );
    let parent = Fx::club(1, vec![parent_main, parent_reserve], 50_000_000);

    // A FULL three-deep GK line — but weak enough that the prospect
    // clearly beats the fringe keeper.
    let borrower_main = Fx::team(
        20,
        2,
        TeamType::Main,
        4000,
        vec![
            Fx::keeper(301, 78, 78, 27, false),
            Fx::keeper(302, 75, 75, 29, false),
            Fx::keeper(303, 72, 72, 31, false),
        ],
    );
    let mut borrower = Fx::club(2, vec![borrower_main], 5_000_000);
    borrower.transfer_plan.initialized = true;

    let mut country = Fx::country(vec![parent, borrower]);
    Fx::loan_list(&mut country, 200, 1, 11);

    LoanPipeline::broadcast_listed_loans(&mut country, date);

    assert!(
        country.transfer_market.has_active_negotiation_for(200, 2),
        "the broadcast should place a clearly-better development keeper into a full-but-weak \
         GK line — the case Fix A unblocks"
    );
}

/// Seller-side push: a National+ club broadcasts its loan-listed
/// youngster and a same-tier club with a keeper vacancy responds on the
/// first cycle — no waiting for that club to happen to scan.
#[test]
fn broadcast_places_listed_youth_at_a_same_tier_taker() {
    Fx::broadcast(None);
}

impl Fx {
    fn broadcast(hidden: Option<u8>) -> String {
        let date = Fx::monday();

        // National parent (world 5500): a blocked young keeper in the
        // reserves, loan-listed.
        let parent_main = Fx::team(
            10,
            1,
            TeamType::Main,
            5500,
            vec![
                Fx::keeper(101, 120, 120, 28, false),
                Fx::keeper(102, 118, 118, 26, false),
                Fx::keeper(103, 115, 115, 30, false),
            ],
        );
        let parent_reserve = Fx::team(
            11,
            1,
            TeamType::Reserve,
            4000,
            vec![Fx::keeper(200, 70, 150, 18, true)],
        );
        let parent = Fx::club(1, vec![parent_main, parent_reserve], 50_000_000);

        // National taker at the same tier (world 5500) with a keeper vacancy.
        let borrower_main = Fx::team(
            20,
            2,
            TeamType::Main,
            5500,
            vec![
                Fx::keeper(301, 55, 55, 27, false),
                Fx::keeper(302, 50, 50, 29, false),
            ],
        );
        let borrower = Fx::club(2, vec![borrower_main], 5_000_000);

        let mut country = Fx::country(vec![parent, borrower]);
        for club in &mut country.clubs {
            Self::change_hidden(club, hidden);
        }
        Fx::loan_list(&mut country, 200, 1, 11);

        LoanPipeline::broadcast_listed_loans(&mut country, date);

        assert!(
            country.transfer_market.has_active_negotiation_for(200, 2),
            "a National+ club should broadcast its loan-listed youngster and a same-tier club \
         with a vacancy responds"
        );
        format!(
            "{:?}",
            country
                .transfer_market
                .negotiations
                .values()
                .next()
                .unwrap()
                .current_offer
        )
    }
}

/// Non-development (surplus) loan: an Elite parent, the only realistic taker
/// a Regional club. A surplus player still cascades — the broadcast opens at
/// the parent's own (Elite) tier and widens one rung per unanswered window,
/// Elite → Continental → National → Regional, before the Regional club is
/// offered him. High reputation first, cascading down. (Development loanees
/// instead skip the cascade and are placed at the best taker immediately —
/// see `broadcast_places_development_loanee_at_best_taker_immediately`.)
#[test]
fn a_listed_35_year_old_can_reach_talks_through_the_seller_broadcast() {
    let d0 = Fx::monday(); // 2026-01-05, a Monday

    let parent_main = Fx::team(
        10,
        1,
        TeamType::Main,
        9000,
        vec![
            Fx::keeper(101, 120, 120, 28, false),
            Fx::keeper(102, 118, 118, 26, false),
            Fx::keeper(103, 115, 115, 30, false),
        ],
    );
    // A 35-year-old reserve is available for senior cover.
    let parent_reserve = Fx::team(
        11,
        1,
        TeamType::Reserve,
        6000,
        vec![Fx::keeper(200, 70, 70, 35, false)],
    );
    let parent = Fx::club(1, vec![parent_main, parent_reserve], 50_000_000);

    let borrower_main = Fx::team(
        20,
        2,
        TeamType::Main,
        4000,
        vec![
            Fx::keeper(301, 55, 55, 27, false),
            Fx::keeper(302, 50, 50, 29, false),
        ],
    );
    let borrower = Fx::club(2, vec![borrower_main], 5_000_000);

    let mut country = Fx::country(vec![parent, borrower]);
    Fx::loan_list(&mut country, 200, 1, 11);

    // The cascade opens at Elite. The Regional taker is outside it, so
    // the parent prefers anywhere inside it — but a tier the club has
    // not reached is a discount now, not a veto: a club one rung outside
    // it that would actually play him is a better home than one inside
    // it that would not, and the old filter is what walked a boy down a
    // division a fortnight at a time with nobody else in the country.
    LoanPipeline::broadcast_listed_loans(&mut country, d0);
    let placed_at_once = country.transfer_market.has_active_negotiation_for(200, 2);

    // Widening reaches Regional, where the taker actually is.
    for window in 1..=3 {
        LoanPipeline::broadcast_listed_loans(&mut country, d0 + Duration::days(14 * window));
    }
    assert!(
        placed_at_once || country.transfer_market.has_active_negotiation_for(200, 2),
        "the cascade places him at the only club in the country that would play him"
    );
}

#[test]
fn development_and_senior_cover_are_distinct_in_both_loan_searches() {
    for foreign in [false, true] {
        for first in [false, true] {
            for (age, growth) in [(36, false), (19, false), (22, true)] {
                Fx::request_loan(foreign, age, growth, first, None);
            }
        }
    }
}

impl Fx {
    fn change_hidden(club: &mut Club, hidden: Option<u8>) {
        if let Some(level) = hidden {
            for team in &mut club.teams.teams {
                for p in &mut team.players.players {
                    p.player_attributes.current_ability = level;
                    p.player_attributes.potential_ability = level.saturating_add(5);
                }
            }
        }
    }

    fn request_loan(
        foreign: bool,
        age: u8,
        growth: bool,
        development_first: bool,
        hidden: Option<u8>,
    ) -> String {
        use crate::club::player::CompletedLoanSpell;
        use crate::club::staff::perception::PotentialEstimator;
        use crate::transfers::market::knowledge::PlacementReachIndex;
        use crate::transfers::pipeline::approach::ApproachPass;
        use crate::transfers::pipeline::{
            TransferNeedPriority, TransferNeedReason, TransferRequest, TransferRequestStatus,
        };
        use crate::transfers::scouting::ScoutingPass;
        use crate::transfers::view::world::{WorldPool, WorldPoolIndex};
        use crate::transfers::{MarketMap, ScoutingRegion};
        use crate::{
            LoanSpellRecord, LoanSpellVerdict, PlayerStatusType, StaffCollection, StaffStub,
        };

        let date = Fx::monday();
        let mut veteran = Fx::keeper(200, 88, if age <= 22 { 150 } else { 88 }, age, false);
        if age < 22 {
            TestDisplay::growing(&mut veteran, date, 70, 88);
            veteran.attributes.professionalism = 18.0;
            veteran.attributes.ambition = 18.0;
            veteran.skills.mental.determination = 16.0;
            veteran.skills.mental.work_rate = 16.0;
            veteran.skills.mental.anticipation = 15.0;
        }
        if growth {
            use crate::club::player::development::{SessionWork, SkillKey};
            let mut work = SessionWork::default();
            for &skill in SkillKey::ALL.iter() {
                work.practise(skill, 5.0);
            }
            for days_back in [380, 330, 180, 90, 30, 7] {
                veteran.on_training_session(&work, date - Duration::days(days_back));
            }
            TestDisplay::growing(&mut veteran, date, 48, 96);
            assert!(PotentialEstimator::recent_growth(&veteran, date) >= 1.0);
        }
        veteran.contract.as_mut().unwrap().squad_status = PlayerSquadStatus::NotNeeded;
        veteran.statuses.add(date, PlayerStatusType::Loa);
        for (borrower, days_back) in [(30, 470), (40, 110)] {
            let end = date - Duration::days(days_back);
            veteran
                .statistics_history
                .completed_loans
                .push(CompletedLoanSpell {
                    scheduled_end: None,
                    returned: None,
                    parent_seq: None,
                    assessment: None,
                    registration: 0,
                    parent_club_id: 10,
                    borrower_club_id: borrower,
                    started: Some(end - Duration::days(160)),
                    ended: end,
                    promised_share: Some(0.6),
                    role_trust: Some(0.8),
                    settling: None,
                    spell: LoanSpellRecord {
                        verdict: LoanSpellVerdict::Successful,
                        eligible_fixtures: 20,
                        starts: 15,
                        appearances: 15,
                        minutes: 1350,
                        average_rating: Some(7.0),
                        playing_standard: Some(90.0),
                        days: 160,
                        goals: 0,
                        assists: 0,
                        clean_sheets: 5,
                        conceded: 18,
                        is_goalkeeper: true,
                    },
                });
        }
        assert_eq!(
            veteran.statistics_history.loan_spells_at_current_club(10),
            2
        );
        let parent = Fx::club(
            10,
            vec![
                Fx::team(
                    110,
                    10,
                    TeamType::Main,
                    5200,
                    vec![
                        Fx::keeper(101, 117, 117, 27, false),
                        Fx::keeper(102, 109, 109, 26, false),
                        Fx::keeper(103, 104, 104, 30, false),
                    ],
                ),
                Fx::team(111, 10, TeamType::Reserve, 4200, vec![veteran]),
            ],
            12_000_000,
        );
        let mut source = TestCountry::new(1)
            .code("en")
            .league_reputation(4100)
            .clubs(vec![parent])
            .build();
        Self::change_hidden(&mut source.clubs[0], hidden);
        let world = ScoutingPass::collect_player_pool(&source, date, true);
        let offered = world.iter().find(|p| p.player_id == 200).unwrap();
        assert_eq!(offered.age, age);
        assert!(offered.parent_loan.is_some());
        let mut buyer = Fx::club(
            20,
            vec![Fx::team(
                210,
                20,
                TeamType::Main,
                5400,
                vec![Fx::keeper(301, 63, 63, 27, false)],
            )],
            10_000_000,
        );
        let mut scout = StaffStub::build();
        scout
            .staff_attributes
            .knowledge
            .known_regions
            .push(ScoutingRegion::from_country(1, "en"));
        buyer.teams.main_mut().unwrap().staffs = StaffCollection::new(vec![scout]);
        buyer.transfer_plan.initialized = true;
        buyer.transfer_plan.max_concurrent_negotiations = 2;
        buyer
            .transfer_plan
            .transfer_requests
            .push(TransferRequest::new(
                1,
                PlayerPositionType::Goalkeeper,
                TransferNeedPriority::Critical,
                TransferNeedReason::DepthCover,
                68,
                90,
                180_000.0,
            ));
        let mut development = buyer.transfer_plan.transfer_requests[0].clone();
        development.id = 2;
        development.reason = TransferNeedReason::DevelopmentSigning;
        development.preferred_age_min = 16;
        development.preferred_age_max = 21;
        buyer
            .transfer_plan
            .transfer_requests
            .insert(usize::from(!development_first), development);
        Self::change_hidden(&mut buyer, hidden);
        let mut destination = TestCountry::new(2)
            .code("be")
            .league_reputation(4500)
            .clubs(vec![buyer])
            .build();
        if foreign {
            let index = WorldPoolIndex::build(&world);
            LoanPipeline::scan_foreign_loan_market(
                &mut destination,
                WorldPool::new(&world, &index).foreign(2),
                date,
                &MarketMap::default(),
                &PlacementReachIndex::default(),
            );
        } else {
            destination.clubs.append(&mut source.clubs);
            Fx::loan_list(&mut destination, 200, 10, 111);
            LoanPipeline::scan_loan_market(&mut destination, date);
        }
        let talk = destination
            .transfer_market
            .negotiations
            .values()
            .find(|n| n.player_id == 200)
            .expect("a fit, spare veteran fits the borrower's funded vacancy");
        assert_eq!(
            (
                talk.selling_country_id,
                talk.buying_club_id,
                talk.player_age
            ),
            (foreign.then_some(1), 20, age)
        );
        let expected = if development_first && age <= 22 { 2 } else { 1 };
        assert_eq!(
            talk.shortlist_request_id,
            Some(expected),
            "age={age} foreign={foreign} growth={growth}"
        );
        assert_eq!(
            talk.reason.key,
            destination.clubs[0]
                .transfer_plan
                .transfer_requests
                .iter()
                .find(|r| r.id == expected)
                .unwrap()
                .reason
                .as_signing_reason_key()
        );
        assert!(talk.is_loan && !talk.is_unsolicited);
        let terms = talk.current_offer.personal_terms.as_ref().unwrap();
        assert!(terms.playing_time.as_ref().unwrap().share > 0.0);
        assert!(terms.borrower_wage.is_some_and(|w| w > 0));
        assert!(terms.loan_end.is_some_and(|end| end > date));
        let pending = LoanPipeline::pending_incoming_loans_by_club(&destination, date);
        let facts = format!(
            "{:?} {:?} {:?}",
            talk.current_offer,
            talk.loan_target_profile,
            pending.get(&20)
        );
        ApproachPass::on_negotiation_resolved(&mut destination, 20, 200, true);
        for r in &destination.clubs[0].transfer_plan.transfer_requests {
            assert_eq!(
                r.status == TransferRequestStatus::Fulfilled,
                r.id == expected
            );
        }
        facts
    }
}

#[test]
fn loan_evidence_survives_hidden_changes() {
    let _seed = RandomEngine::hold_seed_for_test(17);
    let run = |level| RandomEngine::with_country_stream(171, || Fx::broadcast(Some(level)));
    assert_eq!(run(20), run(190));
    for foreign in [false, true] {
        let run = |level| {
            RandomEngine::with_country_stream(171, || {
                Fx::request_loan(foreign, 36, false, false, Some(level))
            })
        };
        let lower = run(20);
        let higher = run(190);
        assert_eq!(lower, higher, "foreign={foreign}");
    }
}

/// A DEVELOPMENT loanee is shopped to the whole market at once: the parent
/// evaluates every club that would actually play him and places him at the
/// best — here the only realistic — taker on the FIRST broadcast, with no
/// slow tier cascade. Same Elite-parent / Regional-taker shape as the
/// non-development cascade above, but the youngster lands immediately
/// instead of after four unanswered windows.
#[test]
fn broadcast_places_development_loanee_at_best_taker_immediately() {
    let d0 = Fx::monday();

    let parent_main = Fx::team(
        10,
        1,
        TeamType::Main,
        9000,
        vec![
            Fx::keeper(101, 120, 120, 28, false),
            Fx::keeper(102, 118, 118, 26, false),
            Fx::keeper(103, 115, 115, 30, false),
        ],
    );
    // An 18-year-old development keeper: a prospect who needs minutes.
    let parent_reserve = Fx::team(
        11,
        1,
        TeamType::Reserve,
        6000,
        vec![Fx::keeper(200, 70, 150, 18, true)],
    );
    let parent = Fx::club(1, vec![parent_main, parent_reserve], 50_000_000);

    let borrower_main = Fx::team(
        20,
        2,
        TeamType::Main,
        4000,
        vec![
            Fx::keeper(301, 55, 55, 27, false),
            Fx::keeper(302, 50, 50, 29, false),
        ],
    );
    let borrower = Fx::club(2, vec![borrower_main], 5_000_000);

    let mut country = Fx::country(vec![parent, borrower]);
    Fx::loan_list(&mut country, 200, 1, 11);

    LoanPipeline::broadcast_listed_loans(&mut country, d0);
    assert!(
        country.transfer_market.has_active_negotiation_for(200, 2),
        "a development loanee is placed at the best (only) taker on the first \
         broadcast, not after a tier cascade"
    );
}

/// Every club that lists a man for loan pushes him. Gate the push on a
/// resource tier and the half of the market that lends most players out
/// is left waiting to be scanned — and the borrower-side scan defers to
/// the broadcast, so nobody moves at all.
#[test]
fn a_small_parent_pushes_its_listed_loanee_too() {
    let date = Fx::monday();

    // Regional parent (world 4000) — below the resource threshold.
    let parent_main = Fx::team(
        10,
        1,
        TeamType::Main,
        4000,
        vec![
            Fx::keeper(101, 90, 90, 28, false),
            Fx::keeper(102, 88, 88, 26, false),
        ],
    );
    let parent_reserve = Fx::team(
        11,
        1,
        TeamType::Reserve,
        3000,
        vec![Fx::keeper(200, 60, 120, 18, true)],
    );
    let parent = Fx::club(1, vec![parent_main, parent_reserve], 5_000_000);

    let borrower_main = Fx::team(
        20,
        2,
        TeamType::Main,
        3500,
        vec![Fx::keeper(301, 40, 40, 27, false)],
    );
    let borrower = Fx::club(2, vec![borrower_main], 1_000_000);

    let mut country = Fx::country(vec![parent, borrower]);
    Fx::loan_list(&mut country, 200, 1, 11);

    LoanPipeline::broadcast_listed_loans(&mut country, date);

    assert!(
        country.transfer_market.has_active_negotiation_for(200, 2),
        "a Regional parent places its own loanee rather than waiting"
    );
}

/// B3 — the home-first hold has to release.
///
/// A `HomeCountry` candidate is kept off the domestic push for a
/// fortnight so his own league gets first refusal. But Pass 2 reset
/// the broadcast's `since` on every widen, the widen cadence IS that
/// fortnight, and the hold read `since` — so "posted for" ran 0 → 7 →
/// 0 for ever and the domestic market never once offered him.
/// The hold now reads `posted_since`, stamped when the entry is
/// created and never touched again.
#[test]
fn a_home_first_hold_releases_although_the_tier_widened_on_the_same_day() {
    let d0 = Fx::monday();

    let parent_main = Fx::team(
        10,
        1,
        TeamType::Main,
        5500,
        vec![
            Fx::keeper(101, 120, 120, 28, false),
            Fx::keeper(102, 118, 118, 26, false),
            Fx::keeper(103, 115, 115, 30, false),
        ],
    );
    // A foreign teenager his parent has decided should go HOME.
    let mut prospect = Fx::keeper(200, 70, 150, 18, true);
    prospect.country_id = 55;
    let parent_reserve = Fx::team(11, 1, TeamType::Reserve, 4000, vec![prospect]);
    let mut parent = Fx::club(1, vec![parent_main, parent_reserve], 50_000_000);
    parent
        .transfer_plan
        .loan_out_candidates
        .push(LoanOutCandidate {
            placement: None,
            player_id: 200,
            reason: LoanOutReason::UnsettledAbroad,
            status: LoanOutStatus::Identified,
            loan_fee: None,
            preferred_destination: LoanDestinationPreference::HomeCountry,
            from_pathway: false,
            band_target: None,
        });

    // A domestic club at the same tier with a keeper vacancy — it
    // would take him the moment the hold lets go.
    let borrower_main = Fx::team(
        20,
        2,
        TeamType::Main,
        5500,
        vec![
            Fx::keeper(301, 55, 55, 27, false),
            Fx::keeper(302, 50, 50, 29, false),
        ],
    );
    let borrower = Fx::club(2, vec![borrower_main], 5_000_000);

    let mut country = Fx::country(vec![parent, borrower]);
    Fx::loan_list(&mut country, 200, 1, 11);

    // Day 0: posted, and held — his own league gets first refusal.
    LoanPipeline::broadcast_listed_loans(&mut country, d0);
    assert!(
        !country.transfer_market.has_active_negotiation_for(200, 2),
        "a HomeCountry candidate is not shopped domestically on the day he is posted"
    );

    // Day 14: the tier widens on this very tick, and that must not reset
    // the clock the hold reads or it can never elapse.
    LoanPipeline::broadcast_listed_loans(&mut country, d0 + Duration::days(14));
    assert!(
        country.transfer_market.has_active_negotiation_for(200, 2),
        "a fortnight is a head start, not a veto: the domestic push must open"
    );
}

#[test]
fn a_borrower_without_wage_room_cannot_claim_a_funded_clubs_target() {
    let date = Fx::monday();
    let forward = |id, ability, potential, age, salary| {
        TestPlayer::new(id)
            .position(PlayerPositionType::Striker)
            .position_level(18)
            .ability(ability)
            .potential(potential)
            .age(age)
            .on(date)
            .skills_match_ability()
            .proven()
            .fit()
            .squad_status(PlayerSquadStatus::NotYetSet)
            .contract_until(salary, NaiveDate::from_ymd_opt(2030, 6, 30).unwrap())
            .build()
    };
    let borrower = |id, wage_room| {
        let team = Fx::team(
            id * 10,
            id,
            TeamType::Main,
            4000,
            vec![
                forward(id * 100 + 1, 45, 45, 27, 20_000),
                forward(id * 100 + 2, 45, 45, 29, 20_000),
            ],
        );
        let payroll = f64::from(team.get_annual_salary());
        let mut club = Fx::club(id, vec![team], 2_000_000);
        club.transfer_plan.initialized = true;
        club.finance.wage_budget = Some(CurrencyValue::new(payroll + wage_room, Currency::Usd));
        club
    };
    let world = |rival_room| {
        let first_team = Fx::team(
            10,
            1,
            TeamType::Main,
            9000,
            vec![
                forward(101, 120, 120, 28, 20_000),
                forward(102, 118, 118, 26, 20_000),
                forward(103, 115, 115, 30, 20_000),
                forward(104, 114, 114, 25, 20_000),
            ],
        );
        let reserves = Fx::team(
            11,
            1,
            TeamType::Reserve,
            6000,
            vec![forward(200, 75, 150, 18, 10_000)],
        );
        let parent = Fx::club(1, vec![first_team, reserves], 50_000_000);
        let mut country = Fx::country(vec![
            parent,
            borrower(2, 100_000.0),
            borrower(3, rival_room),
        ]);
        Fx::loan_list(&mut country, 200, 1, 11);
        country
    };
    let _seed = RandomEngine::hold_seed_for_test(1);
    let mut funded_wins = [0, 0];
    for seed in 1..=64 {
        RandomEngine::set_seed(seed);
        let mut country = world(2_400.0); // Covers the absolute minimum, but not this player's wage.
        LoanPipeline::scan_loan_market(&mut country, date);
        assert!(
            country.transfer_market.has_active_negotiation_for(200, 2),
            "seed {seed}"
        );
        assert!(!country.transfer_market.has_active_negotiation_for(200, 3));

        RandomEngine::set_seed(seed);
        let mut country = world(100_000.0);
        LoanPipeline::scan_loan_market(&mut country, date);
        for (index, wins) in funded_wins.iter_mut().enumerate() {
            *wins += usize::from(
                country
                    .transfer_market
                    .has_active_negotiation_for(200, 2 + index as u32),
            );
        }
    }
    assert_eq!(funded_wins.iter().sum::<usize>(), 64);
    assert!(funded_wins.iter().all(|&wins| wins > 0));
}

#[test]
fn an_invited_borrower_can_counter_for_an_option_or_give_the_shirt_to_its_own_keeper() {
    use crate::competitions::global::GlobalCompetitions;
    use crate::continent::Continent;
    use crate::{PlayerStatusType, SimulatorData};
    let day = Fx::monday();
    let setup = |promote: bool| {
        let mut prospect = Fx::keeper(200, 80, 145, 18, false);
        prospect.statuses.add(day, PlayerStatusType::Loa);
        let mut next = Fx::keeper(201, 78, 145, 18, false);
        next.statuses.add(day, PlayerStatusType::Loa);
        let parent = Fx::club(
            1,
            vec![
                Fx::team(
                    10,
                    1,
                    TeamType::Main,
                    5500,
                    vec![
                        Fx::keeper(101, 122, 122, 27, false),
                        Fx::keeper(102, 115, 115, 26, false),
                    ],
                ),
                Fx::team(11, 1, TeamType::Reserve, 4100, vec![prospect, next]),
            ],
            12_000_000,
        );
        let mut borrower = Fx::club(
            2,
            vec![Fx::team(
                20,
                2,
                TeamType::Main,
                5400,
                vec![Fx::keeper(231, 60, 61, 23, false)],
            )],
            6_000_000,
        );
        borrower.transfer_plan.initialized = true;
        if promote {
            let young = Fx::keeper(222, 115, 150, 17, true);
            assert!(borrower.academy.pathway_readiness_score(&young, day) >= 50);
            borrower.academy.players.add(young);
        }
        let mut country = TestCountry::new(1)
            .code("GB-ENG")
            .league_reputation(5000)
            .clubs(vec![parent, borrower])
            .build();
        for player in [200, 201] {
            country
                .transfer_market
                .add_listing(TransferListing::new_with_origin(
                    player,
                    1,
                    11,
                    CurrencyValue::new(40_000.0, Currency::Usd),
                    day,
                    TransferListingType::Loan,
                    TransferListingOrigin::SellerListed,
                ));
        }
        let continent = Continent::new(1, "Europe".into(), vec![country], vec![]);
        SimulatorData::new(
            day.and_hms_opt(12, 0, 0).unwrap(),
            vec![continent],
            GlobalCompetitions::new(vec![]),
        )
    };
    use crate::transfers::squad::development::DevelopmentMarket;
    let mut graduate = setup(false);
    let country = graduate.country_mut(1).unwrap();
    country
        .club_mut(1)
        .unwrap()
        .transfer_plan
        .loan_out_candidates
        .push(LoanOutCandidate {
            player_id: 200,
            status: LoanOutStatus::Listed,
            reason: LoanOutReason::NeedsGameTime,
            preferred_destination: LoanDestinationPreference::Any,
            loan_fee: None,
            from_pathway: true,
            placement: None,
            band_target: None,
        });
    let shirt = &mut country.club_mut(2).unwrap().teams.teams[0];
    shirt.league_id = Some(1);
    shirt.players.add(Fx::keeper(232, 122, 122, 27, false));
    let review = |data: &mut SimulatorData, date| {
        let market = DevelopmentMarket::world(data);
        LoanPipeline::review_placements(data, &market, date);
    };
    review(&mut graduate, day);
    let country = graduate.country_mut(1).unwrap();
    let request = PlacementRequest::of(country.club(1).unwrap(), 200).unwrap();
    assert_eq!(request.position, PlayerPositionType::Goalkeeper);
    assert_eq!(request.minimum, 0.5);
    assert!(country.transfer_market.negotiations.is_empty());
    country.club_mut(2).unwrap().teams.teams[0]
        .players
        .take_player(&232);
    for _ in 0..2 {
        review(&mut graduate, day + Duration::days(1));
    }
    let country = graduate.country(1).unwrap();
    assert!(country.transfer_market.has_active_negotiation_for(200, 2));
    assert_eq!(country.transfer_market.negotiations.len(), 1);
    assert_eq!(
        country
            .transfer_market
            .get_listing_by_player(200)
            .unwrap()
            .listed_date,
        day
    );
    assert_eq!(country.transfer_market.listings.len(), 2);

    let mut promotes = setup(true);
    assert!(!LoanPipeline::contact_borrower(
        &mut promotes,
        1,
        200,
        1,
        2,
        None,
        day
    ));
    let mut buys_minutes = setup(false);
    buys_minutes
        .country_mut(1)
        .unwrap()
        .transfer_market
        .listings
        .iter_mut()
        .find(|l| l.player_id == 200)
        .unwrap()
        .asking_price
        .amount = 2_000_000.0;
    assert!(!LoanPipeline::contact_borrower(
        &mut buys_minutes,
        1,
        200,
        1,
        2,
        None,
        day
    ));
    assert!(LoanPipeline::contact_borrower(
        &mut buys_minutes,
        1,
        200,
        1,
        2,
        Some(24_000),
        day
    ));
    let country = buys_minutes.country_mut(1).unwrap();
    let offer = country
        .transfer_market
        .negotiations
        .values_mut()
        .find(|n| n.player_id == 200)
        .unwrap();
    assert!(
        offer.current_offer.base_fee.amount > 0.0
            && offer.current_offer.base_fee.amount <= 24_000.0
    );
    assert!(
        offer
            .current_offer
            .loan_future_fee()
            .is_some_and(|(fee, mandatory)| fee.amount > 0.0 && !mandatory)
    );
    let role = offer
        .current_offer
        .personal_terms
        .as_ref()
        .unwrap()
        .playing_time
        .as_ref()
        .unwrap();
    assert!(role.share >= 0.5);
    offer.advance_to_medical(day);
    assert!(!LoanPipeline::contact_borrower(
        &mut buys_minutes,
        1,
        201,
        1,
        2,
        None,
        day
    ));
}

impl LoanPipeline {
    pub(crate) fn matched_borrower_markets(
        cup: bool,
        solvent: bool,
    ) -> (Vec<u32>, Country, Country, u32, NaiveDate) {
        use crate::continent::competitions::{CompetitionStage, CompetitionTier};
        use crate::league::result::appearances::Madrid;
        use crate::transfers::market::knowledge::PlacementReachIndex;
        use crate::transfers::scouting::ScoutingPass;
        use crate::transfers::view::world::{WorldPool, WorldPoolIndex};
        use crate::transfers::{
            MarketMap, TransferNeedPriority, TransferNeedReason, TransferRequest,
        };
        use crate::{
            PlayerStatusType, StaffClubContract, StaffCollection, StaffPosition, StaffStatus,
            StaffStub,
        };
        let day = NaiveDate::from_ymd_opt(2027, 7, 5).unwrap();
        let mut target = Madrid::returned_recruit(cup.then_some((
            CompetitionTier::EuropaLeague,
            CompetitionStage::QuarterFinals,
        )));
        let player_id = target.id;
        let owner = target
            .statistics_history
            .completed_loans
            .last()
            .unwrap()
            .parent_club_id;
        let model = Fx::keeper(player_id, 88, 130, 18, false);
        target.player_attributes = model.player_attributes;
        target.skills = model.skills;
        target.positions = model.positions;
        TestDisplay::preseason(&mut target, day - Duration::days(120), 88);
        target.contract = model.contract;
        target.statuses.add(day, PlayerStatusType::Loa);
        let senior = vec![
            Fx::keeper(191, 117, 117, 27, false),
            Fx::keeper(192, 109, 109, 26, false),
        ];
        let parent = Fx::club(
            owner,
            vec![
                Fx::team(110, owner, TeamType::Main, 5200, senior),
                Fx::team(111, owner, TeamType::Reserve, 4200, vec![target]),
            ],
            12_000_000,
        );
        let mut source = TestCountry::new(1)
            .code("az")
            .league_reputation(4100)
            .clubs(vec![parent])
            .build();
        let pool = ScoutingPass::collect_player_pool(&source, day, true);
        let prospect = pool.iter().find(|s| s.player_id == player_id).unwrap();
        let evidence = prospect.experience.sample().unwrap();
        assert_eq!(evidence.example.context.side.name, "Borrower");
        assert_eq!(evidence.side_total.minutes, Some(11));
        let index = WorldPoolIndex::build(&pool);
        let mut clubs = Vec::new();
        for id in [20, 30] {
            let mut club = Fx::club(
                id,
                vec![Fx::team(
                    id * 10,
                    id,
                    TeamType::Main,
                    5400,
                    vec![Fx::keeper(id * 10 + 1, 60, 60, 26, false)],
                )],
                10_000_000,
            );
            club.transfer_plan.initialized = true;
            if id == 20 {
                let mut scout = StaffStub::build();
                scout.id = 520;
                scout.contract = Some(StaffClubContract::new(
                    35_000,
                    day + Duration::days(730),
                    StaffPosition::Scout,
                    StaffStatus::Active,
                ));
                club.teams.main_mut().unwrap().staffs = StaffCollection::new(vec![scout]);
            }
            if !solvent {
                club.finance.wage_budget = Some(CurrencyValue::new(1.0, Currency::Usd));
            }
            club.transfer_plan
                .transfer_requests
                .push(TransferRequest::new(
                    1,
                    PlayerPositionType::Goalkeeper,
                    TransferNeedPriority::Critical,
                    TransferNeedReason::FormationGap,
                    60,
                    90,
                    850_000.0,
                ));
            clubs.push(club);
        }
        let mut destination = TestCountry::new(2)
            .continent_id(1)
            .code("it")
            .league_reputation(4500)
            .clubs(clubs)
            .build();
        LoanPipeline::scan_foreign_loan_market(
            &mut destination,
            WorldPool::new(&pool, &index).foreign(2),
            day,
            &MarketMap::default(),
            &PlacementReachIndex::default(),
        );
        let talks: Vec<_> = destination
            .transfer_market
            .negotiations
            .values()
            .filter(|n| n.is_loan && n.player_id == player_id)
            .map(|n| n.buying_club_id)
            .collect();
        // A borrower at home gets the same vacancy and wage limit on both team sheets.
        let mut home = Fx::club(
            40,
            vec![Fx::team(
                400,
                40,
                TeamType::Main,
                5400,
                vec![Fx::keeper(401, 60, 60, 26, false)],
            )],
            10_000_000,
        );
        home.transfer_plan.initialized = true;
        if !solvent {
            home.finance.wage_budget = Some(CurrencyValue::new(1.0, Currency::Usd));
        }
        home.transfer_plan
            .transfer_requests
            .push(TransferRequest::new(
                1,
                PlayerPositionType::Goalkeeper,
                TransferNeedPriority::Critical,
                TransferNeedReason::FormationGap,
                60,
                90,
                850_000.0,
            ));
        source.clubs.push(home);
        Fx::loan_list(&mut source, player_id, owner, 111);
        LoanPipeline::scan_loan_market(&mut source, day);
        (talks, destination, source, player_id, day)
    }
}

#[test]
fn observing_repeated_loan_scans_preserves_the_offer_registration_and_next_draws() {
    use crate::transfers::loan::observation::LoanLook;
    use std::sync::atomic::{AtomicUsize, Ordering};
    static EVENTS: AtomicUsize = AtomicUsize::new(0);
    let _seed = RandomEngine::hold_seed_for_test(17);
    let run = || {
        RandomEngine::with_country_stream(42, || {
            let (away, _, mut country, player, date) =
                LoanPipeline::matched_borrower_markets(true, true);
            for offset in 0..3 {
                LoanPipeline::scan_loan_market(&mut country, date + Duration::days(offset));
            }
            let market = &mut country.transfer_market;
            assert_eq!(market.negotiations.len(), 1);
            let talk = market.negotiations.values_mut().next().unwrap();
            assert_eq!(talk.player_id, player);
            let offer = format!("{:?}", talk.current_offer);
            talk.accept();
            let id = talk.id;
            let receipt = market
                .complete_transfer(
                    id,
                    date + Duration::days(3),
                    String::new(),
                    String::new(),
                    String::new(),
                    Some(date + Duration::days(150)),
                )
                .unwrap();
            assert_eq!(market.transfer_history.len(), 1);
            (
                away,
                offer,
                format!("{receipt:?}"),
                [RandomEngine::gen_f64(), RandomEngine::gen_f64()],
            )
        })
    };
    let off = run();
    #[cfg(feature = "career-census")]
    {
        use crate::transfers::gate::Decision;
        assert!(Decision::install(|_| {
            EVENTS.fetch_add(1, Ordering::Relaxed);
        }));
    }
    assert!(LoanLook::install(|_, _| {
        EVENTS.fetch_add(1, Ordering::Relaxed);
    }));
    assert_eq!(off, run());
    assert!(EVENTS.load(Ordering::Relaxed) > 0);
}

impl LoanPipeline {
    pub(crate) fn right_back_market(youth: bool) -> (Country, NaiveDate) {
        use crate::transfers::{TransferNeedPriority, TransferNeedReason, TransferRequest};
        use crate::{MatchTacticType, PlayerStatusType, Tactics};
        let date = Fx::monday();
        let right = PlayerPositionType::DefenderRight;
        let build = |id, position, level, age| {
            let builder = TestPlayer::new(id)
                .on(date)
                .position(position)
                .position_level(20)
                .age(age)
                .ability(level)
                .skills_match_ability()
                .fit()
                .country_id(1);
            let until = date + Duration::days(900);
            let mut player = if age < 18 {
                builder.youth_contract_until(10_000, until).build()
            } else {
                builder.contract_until(20_000, until).build()
            };
            TestDisplay::at_level(&mut player, date, level);
            player
        };
        let mut player = build(200, right, 100, if youth { 17 } else { 28 });
        player.statuses.add(date, PlayerStatusType::Loa);
        player.happiness.starter_ratio = 1.0;
        player.happiness.appearances_tracked = 20;
        let side = if youth {
            TeamType::U18
        } else {
            TeamType::Reserve
        };
        let mut main = Fx::team(
            10,
            1,
            TeamType::Main,
            5300,
            (101..110).map(|id| build(id, right, 130, 26)).collect(),
        );
        main.tactics = Some(Tactics::new(MatchTacticType::T442));
        let parent = Fx::club(
            1,
            vec![main, Fx::team(11, 1, side, 3500, vec![player])],
            20_000_000,
        );
        let mut team = Fx::team(
            20,
            2,
            TeamType::Main,
            4200,
            (301..311)
                .map(|id| build(id, PlayerPositionType::DefenderCenter, 115, 27))
                .collect(),
        );
        team.tactics = Some(Tactics::new(MatchTacticType::T442));
        team.league_id = Some(2);
        let mut borrower = Fx::club(2, vec![team], 8_000_000);
        borrower.transfer_plan.initialized = true;
        borrower.transfer_plan.max_concurrent_negotiations = 2;
        borrower
            .transfer_plan
            .transfer_requests
            .push(TransferRequest::new(
                1,
                right,
                TransferNeedPriority::Critical,
                TransferNeedReason::DepthCover,
                76,
                108,
                500_000.0,
            ));
        let mut country = TestCountry::new(1)
            .code("gb")
            .league_reputation(5700)
            .clubs(vec![parent, borrower])
            .build();
        let mut lower = country.leagues.leagues[0].clone();
        lower.id = 2;
        lower.settings.tier = 2;
        lower.reputation = 4400;
        country.leagues.leagues.push(lower);
        Fx::loan_list(&mut country, 200, 1, 11);
        (country, date)
    }
}

#[test]
fn a_full_defensive_group_can_borrow_an_u18_right_back_for_the_lower_division() {
    use crate::club::board::SeasonTargets;
    let _seed = RandomEngine::hold_seed_for_test(102);
    let (mut country, date) = LoanPipeline::right_back_market(true);
    let buyer = &country.clubs[1];
    let group = PlayerFieldPositionGroup::Defender;
    let depth = BorrowerPositionDepth::on(buyer.teams.main().unwrap(), date);
    assert!(!depth.has_room_for(group, 76, false));
    assert_eq!(country.club_league(2).unwrap().settings.tier, 2);
    country.clubs[1].board.season_targets = Some(SeasonTargets {
        max_squad_size: 10,
        wage_budget: 2_000_000,
        ..Default::default()
    });
    LoanPipeline::scan_loan_market(&mut country, date);
    assert!(!country.transfer_market.has_active_negotiation_for(200, 2));
    country.clubs[1]
        .board
        .season_targets
        .as_mut()
        .unwrap()
        .max_squad_size = 15;
    LoanPipeline::scan_loan_market(&mut country, date);
    let talk = country
        .transfer_market
        .negotiations
        .values_mut()
        .find(|n| n.player_id == 200)
        .expect("a 17-year-old can move down to fill the missing shirt");
    assert_eq!(talk.shortlist_request_id, Some(1));
    let terms = talk.current_offer.personal_terms.as_mut().unwrap();
    let role = terms.playing_time.as_mut().unwrap();
    assert_eq!(role.position, PlayerPositionType::DefenderRight);
    assert_eq!(terms.home_share, Some(0.0));
    assert!(terms.development_loan && role.share >= 0.25);
    // Another recruit takes the vacancy before this approach can be repeated.
    talk.player_id = 201;
    role.share = 0.90;
    LoanPipeline::scan_loan_market(&mut country, date);
    assert!(!country.transfer_market.has_active_negotiation_for(200, 2));
}

#[test]
fn same_window_signing_is_protected_before_the_owner_or_borrower_calls() {
    let _seed = RandomEngine::hold_seed_for_test(102);
    for broadcast in [true, false] {
        let (mut country, day) = LoanPipeline::right_back_market(true);
        let player = country.clubs[0].teams.teams[1]
            .players
            .find_mut(200)
            .unwrap();
        player.last_transfer_date = Some(day);
        if broadcast {
            LoanPipeline::broadcast_listed_loans(&mut country, day);
        } else {
            LoanPipeline::scan_loan_market(&mut country, day);
        }
        assert!(!country.transfer_market.has_active_negotiation_for(200, 2));
    }
}

#[test]
fn returning_to_the_parent_does_not_make_an_u18_a_new_purchase() {
    use crate::league::result::appearances::Madrid;
    let _seed = RandomEngine::hold_seed_for_test(102);
    let (mut country, day) = LoanPipeline::right_back_market(true);
    let mut spell = *Madrid::returned_recruit(None)
        .statistics_history
        .completed_loans
        .last()
        .unwrap();
    spell.parent_club_id = 1;
    spell.ended = day;
    let player = country.clubs[0].teams.teams[1]
        .players
        .find_mut(200)
        .unwrap();
    player.last_transfer_date = Some(day);
    player.statistics_history.completed_loans.push(spell);
    LoanPipeline::scan_loan_market(&mut country, day);
    assert!(country.transfer_market.has_active_negotiation_for(200, 2));
}

mod outreach;
