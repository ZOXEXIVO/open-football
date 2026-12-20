use super::*;
use crate::PlayerSquadStatus;
use crate::club::staff::coach::projection::BorrowerPlayingTime;
use crate::transfers::deal::{PersonalTermsOffer, TransferOffer};
use crate::transfers::tests::kit::{TestClub, TestCountry, TestDate, TestPlayer};
use chrono::Duration;

struct Fixture;

impl Fixture {
    fn offer(buyer: u32, day: NaiveDate) -> TransferNegotiation {
        let terms = PersonalTermsOffer {
            playing_time: Some(BorrowerPlayingTime {
                position: PlayerPositionType::MidfielderLeft,
                position_slot: 0,
                share: 0.6,
                status: PlayerSquadStatus::FirstTeamRegular,
            }),
            annual_wage: Some(100_000),
            contract_years: Some(2),
            ..Default::default()
        };
        let offer = TransferOffer {
            offered_date: day,
            personal_terms: Some(terms),
            ..Default::default()
        };
        let mut n = TransferNegotiation::new(buyer, 1, 0, 9, buyer, offer, day, 0.7, 0.4, 22, 0.6);
        n.advance_to_personal_terms(day);
        n
    }

    fn read(country: &Country, day: NaiveDate) -> PlayerOptions {
        let p = TestPlayer::new(1)
            .position(PlayerPositionType::MidfielderLeft)
            .contract_until(100_000, day + Duration::days(730))
            .build();
        PlayerOptions::read(country, &TestClub::new(9).build(), &p, day, true)
    }
}

#[test]
fn the_next_windows_offer_cannot_rewrite_the_earlier_stance() {
    let day = TestDate::today();
    let later = day + Duration::days(150);
    let mut country = TestCountry::new(1).build();
    country
        .transfer_market
        .negotiations
        .insert(3, Fixture::offer(3, day));
    let before = Fixture::read(&country, day);
    country
        .transfer_market
        .negotiations
        .insert(4, Fixture::offer(4, later));
    assert!(before.other(3).is_none());
    assert!(Fixture::read(&country, day).other(3).is_none());
    assert_eq!(Fixture::read(&country, later).other(3).unwrap().buyer, 4);
    assert!(before.other(3).is_none());
}

use crate::club::player::mind::access::{Blockage, CareerAccess};
use crate::transfers::gate::{
    Appraisal, AppraisalConfig, OfferKind, OfferView, PlayerOfferAppraisal, PlayerStance,
    PlayerStanceBuilder, StanceInputs,
};

impl Fixture {
    const DISPOSITION: f32 = -0.10;

    fn player(age: u8, role: PlayerPositionType, regular: bool, days: u16) -> Player {
        let date = TestDate::today();
        let mut player = TestPlayer::new(1)
            .position(role)
            .age(age)
            .contract_until(100_000, date + Duration::days(730))
            .build();
        let history = &mut player.mind.career.history;
        history.owner = 9;
        history.home = CareerAccess {
            club: 9,
            team: 90,
            available: true,
            settled: true,
            fixtures: Some(12),
            eligible: 15,
            starts: if regular { 12 } else { 0 },
            minutes: if regular { 1080 } else { 0 },
            cause: (!regular).then_some(Blockage::SeniorOmissions),
            ..Default::default()
        };
        history.unresolved = Some(date - Duration::days(i64::from(days)));
        history.waiting_days = days;
        player.happiness.appearances_tracked = 15;
        player.happiness.starter_ratio = if regular { 0.8 } else { 0.0 };
        player
    }

    fn stance(player: &Player) -> PlayerStance {
        let country = TestCountry::new(1)
            .league_reputation(8000)
            .clubs(vec![TestClub::new(9).players(vec![player.clone()]).build()])
            .build();
        PlayerStanceBuilder::build(&StanceInputs {
            player,
            seller_country: &country,
            seller_club: &country.clubs[0],
            buyer_club_id: 3,
            rep_diff: -0.32,
            importance: 0.2,
            listed_by_club: false,
            available: false,
            months_to_tournament: u8::MAX,
            date: TestDate::today(),
        })
    }

    fn job(role: PlayerPositionType, home: f32, share: f32) -> OfferView {
        OfferView {
            buyer_club_id: 3,
            kind: OfferKind::Loan,
            offered_wage: 100_000.0,
            projected_role: Some(role),
            projected_shares: Some((share, home)),
            available_from: Some(TestDate::today()),
            sporting_drop: 0.32,
            league_level: 5500,
            ..OfferView::neutral()
        }
    }

    fn weigh(stance: &PlayerStance, offer: &OfferView) -> Appraisal {
        PlayerOfferAppraisal::appraise(
            stance,
            offer,
            Self::DISPOSITION,
            &AppraisalConfig::default(),
        )
    }
}

#[test]
fn paired_reviews_hold_the_same_job_and_disposition_fixed() {
    use PlayerPositionType::{Goalkeeper, MidfielderLeft};
    for (age, regular, role) in [
        (21, false, MidfielderLeft),
        (33, false, MidfielderLeft),
        (25, true, MidfielderLeft),
        (17, false, MidfielderLeft),
        (25, false, Goalkeeper),
    ] {
        let early = Fixture::stance(&Fixture::player(age, role, regular, 28));
        let late = Fixture::stance(&Fixture::player(age, role, regular, 365));
        let offer = Fixture::job(role, early.starter_ratio, 0.42);
        let before = Fixture::weigh(&early, &offer);
        let after = Fixture::weigh(&late, &offer);
        let different = Fixture::weigh(&late, &Fixture::job(role, early.starter_ratio, 0.75));
        println!(
            "paired {age} {role:?} {regular} {} {} {} {} {}",
            before.utility,
            after.utility,
            before.accepts(),
            after.accepts(),
            different.accepts()
        );
        assert_eq!(before.disposition, after.disposition);
        assert_eq!(early.starter_ratio, late.starter_ratio);
        assert_ne!(after.role, different.role);
        if regular || age == 17 {
            assert_eq!(before.utility, after.utility);
        } else {
            assert!(after.utility > before.utility);
        }
    }
}

#[test]
fn duplicates_unplayable_roles_and_dead_talks_supply_no_other_job() {
    let day = TestDate::today();
    let mut country = TestCountry::new(1).build();
    let talks = &mut country.transfer_market.negotiations;
    talks.insert(1, Fixture::offer(3, day));
    talks.insert(2, Fixture::offer(3, day));
    let mut rejected = Fixture::offer(4, day);
    rejected.reject();
    talks.insert(3, rejected);
    let mut expired = Fixture::offer(5, day);
    expired.expiry_date = day;
    talks.insert(4, expired);
    let mut wrong = Fixture::offer(6, day);
    wrong
        .current_offer
        .personal_terms
        .as_mut()
        .unwrap()
        .playing_time
        .as_mut()
        .unwrap()
        .position = PlayerPositionType::Goalkeeper;
    talks.insert(5, wrong);
    let mut short = Fixture::offer(7, day);
    short.terms_reservation_wage = Some(150_000);
    talks.insert(6, short);
    let mut late = Fixture::offer(8, day);
    late.is_loan = true;
    let terms = late.current_offer.personal_terms.as_mut().unwrap();
    terms.loan_end = Some(day + Duration::days(120));
    terms.loan_expected_fixtures = Some(12);
    use crate::club::player::mind::objective::loans::LoanDuty;
    use crate::transfers::loan::LoanTerm;
    use crate::transfers::squad::arrival::LoanJob;
    terms.loan_job = Some(LoanJob {
        duty: LoanDuty::Rotation,
        forecast: 0.6,
        term: LoanTerm {
            start: day + Duration::days(90),
            end: terms.loan_end.unwrap(),
        },
    });
    talks.insert(7, late);
    let view = Fixture::read(&country, day);
    assert_eq!(view.pressure(0.7, 3), 0.7);
    assert!(view.other(3).is_none());
    assert_eq!(view.other(8).unwrap().buyer, 3);
    country
        .transfer_market
        .negotiations
        .get_mut(&7)
        .unwrap()
        .current_offer
        .personal_terms
        .as_mut()
        .unwrap()
        .loan_job
        .as_mut()
        .unwrap()
        .term
        .start = day;
    assert!(Fixture::read(&country, day).other(3).unwrap().loan);
}

#[test]
fn a_foreign_medical_is_visible_at_staging_and_an_inferior_offer_has_less_weight() {
    use crate::transfers::loan::LoanPipeline;
    use crate::transfers::view::player::PlayerSummaryBuilder;
    let (mut data, _) = LoanPipeline::blocked_keepers();
    let day = TestDate::today();
    let p = Fixture::player(22, PlayerPositionType::MidfielderLeft, false, 280);
    let country = TestCountry::new(71)
        .league_reputation(8000)
        .clubs(vec![TestClub::new(9).players(vec![p.clone()]).build()])
        .build();
    let mut bid = Fixture::offer(4, day);
    bid.selling_country_id = Some(71);
    let weaker = Bid::read(&bid, day).unwrap().job;
    bid.advance_to_medical(day);
    data.continents[0].countries[0]
        .transfer_market
        .negotiations
        .insert(72, bid);
    data.continents[0].countries.push(country);
    JobBoard::stage(&mut data, day);
    let country = data.continents[0].countries.last().unwrap();
    let club = &country.clubs[0];
    let summary = PlayerSummaryBuilder::one(country, club, &p, day).unwrap();
    let staged = PlayerStanceBuilder::for_buyer(&summary, 0.2, summary.region, 3);
    let live = PlayerStanceBuilder::build(&StanceInputs {
        player: &p,
        seller_country: country,
        seller_club: club,
        buyer_club_id: 3,
        rep_diff: -0.32,
        importance: 0.2,
        listed_by_club: false,
        available: false,
        months_to_tournament: u8::MAX,
        date: day,
    });
    let job = staged.options.other(3).unwrap();
    assert_eq!(job.buyer, 4);
    assert!(!job.loan);
    assert!(job.expected() > weaker.expected());
    assert_eq!(live.market_resignation, staged.market_resignation);
    let mut view = live.options;
    let pressure = view.pressure(0.9, 3);
    view.best[0] = Some(weaker);
    assert!(pressure < view.pressure(0.9, 3));
    assert!(view.pressure(0.9, 3) < view.pressure(0.9, 4));
    assert!(
        PlayerOptions::read(country, club, &p, day + Duration::days(1), false)
            .other(3)
            .is_none()
    );
}

impl Fixture {
    fn blocked(age: u8, days: u16) -> PlayerStance {
        let mut player = Self::player(age, PlayerPositionType::MidfielderLeft, false, days);
        // No rolling senior sample. The only history is the eligible wait.
        player.happiness.appearances_tracked = 0;
        player.attributes.loyalty = 10.;
        let mut stance = Self::stance(&player);
        // Neutralise the salary premium to isolate football and the right to return.
        stance.fair_wage_at_current = stance.current_wage;
        stance
    }

    fn protected(share: f32, games: u16) -> OfferView {
        let day = TestDate::today();
        OfferView {
            loan: Some(LoanProspect {
                end: Some(day + Duration::days(180)),
                fixtures: Some(games),
                ..Default::default()
            }),
            ..Self::job(PlayerPositionType::MidfielderLeft, 0., share)
        }
    }

    fn decide(s: &PlayerStance, o: &OfferView, disposition: f32) -> Appraisal {
        PlayerOfferAppraisal::appraise(s, o, disposition, &AppraisalConfig::default())
    }
}

#[test]
fn an_opening_projection_alone_cannot_talk_a_content_player_into_a_step_down() {
    let mut young = Fixture::blocked(22, 0);
    let offer = Fixture::protected(0.87, 45);
    let ordinary = OfferView {
        loan: None,
        ..offer
    };
    assert_eq!(young.market_resignation, 0.);
    assert_eq!(young.options.demand, 0.);
    let content = Fixture::weigh(&young, &offer);
    assert_eq!(content.utility, Fixture::weigh(&young, &ordinary).utility);
    young.options.demand = 0.5;
    let seeking = Fixture::weigh(&young, &offer);
    assert!(seeking.utility > content.utility);
    young.options.demand = 1.;
    assert!(Fixture::weigh(&young, &offer).utility > seeking.utility);
    assert_eq!(Fixture::weigh(&young, &ordinary).utility, content.utility);
}

#[test]
fn the_same_rotation_job_can_be_worth_taking_after_another_window() {
    let offer = Fixture::protected(0.42, 18);
    let mut previous = None;
    for days in [28, 180, 365, 730, 1_460] {
        let young = Fixture::blocked(21, days);
        let older = Fixture::blocked(33, days);
        let outcome = Fixture::decide(&young, &offer, -0.10);
        let sale = Fixture::weigh(
            &young,
            &OfferView {
                kind: OfferKind::Permanent,
                ..offer
            },
        );
        let unprotected = Fixture::weigh(
            &young,
            &OfferView {
                loan: None,
                ..offer
            },
        );
        println!(
            "wait {days} pressure {} older {} utility {} sale {} no-return {}",
            young.market_resignation,
            older.market_resignation,
            outcome.utility,
            sale.utility,
            unprotected.utility
        );
        assert!(outcome.utility > unprotected.utility);
        assert!(outcome.utility > sale.utility);
        if days == 28 {
            assert!(!outcome.accepts());
        } else if days >= 730 {
            assert!(outcome.accepts() && !sale.accepts() && !unprotected.accepts());
        }
        if days < 365 {
            assert!(older.market_resignation > young.market_resignation);
        }
        if let Some(last) = previous {
            if days > 730 {
                assert_eq!(outcome.utility, last);
            } else {
                assert!(outcome.utility > last);
            }
        }
        previous = Some(outcome.utility);
    }
}

#[test]
fn an_option_preserves_a_return_and_a_compulsory_purchase_does_not() {
    let mut stance = Fixture::blocked(25, 300);
    let mut offer = Fixture::protected(0.62, 18);
    let secured = Fixture::weigh(&stance, &offer);
    let unprotected = Fixture::weigh(
        &stance,
        &OfferView {
            loan: None,
            ..offer
        },
    );
    let terms = PersonalTermsOffer {
        loan_end: offer.loan.unwrap().end,
        loan_expected_fixtures: Some(18),
        ..Default::default()
    };
    let country = TestCountry::new(1).build();
    for paid_by_borrower in [0, 50_000, 100_000] {
        let change = PersonalTermsOffer {
            borrower_wage: Some(paid_by_borrower),
            ..terms.clone()
        };
        for binding in [false, true] {
            offer.loan = Some(LoanProspect::read(
                &country,
                3,
                TestDate::today(),
                &change,
                binding,
            ));
            let result = Fixture::weigh(&stance, &offer);
            assert_eq!(
                result.utility,
                if binding {
                    unprotected.utility
                } else {
                    secured.utility
                }
            );
            assert_eq!(result.money, 0.);
        }
    }
    assert!(secured.sport > unprotected.sport);
    assert!(secured.attachment < unprotected.attachment);
    offer.loan.as_mut().unwrap().binding = false;
    stance.options.paid = false;
    assert_eq!(Fixture::weigh(&stance, &offer).utility, unprotected.utility);
    stance.options.paid = true;
    for expiry in [None, terms.loan_end] {
        stance.options.expires = expiry;
        assert_eq!(Fixture::weigh(&stance, &offer).utility, unprotected.utility);
    }
}

#[test]
fn paid_work_varies_continuously_with_starts_and_the_fixtures_left() {
    let mut stance = Fixture::blocked(32, 260);
    let assess = |share, games| Fixture::weigh(&stance, &Fixture::protected(share, games));
    let regular = LevelFloor::REGULAR_SHARE;
    let small = assess(0.14, 4);
    let rotation = assess(regular - 0.001, 18);
    let starter = assess(regular + 0.001, 18);
    let full = assess(0.72, 18);
    assert!(small.utility < rotation.utility && rotation.utility < starter.utility);
    assert!(starter.utility - rotation.utility < 0.01 && starter.utility < full.utility);
    assert!(assess(0.72, 0).utility < assess(0.72, 4).utility);
    assert!(assess(0.72, 4).utility < full.utility);
    let empty = assess(0., 18);
    assert_eq!(empty.sport, assess(0.72, 0).sport);
    let wrong = OfferView {
        projected_role: Some(PlayerPositionType::Goalkeeper),
        ..Fixture::protected(0.72, 18)
    };
    assert_eq!(Fixture::weigh(&stance, &wrong).sport, empty.sport);
    let bench = Fixture::protected(0.05, 18);
    stance.starter_ratio = 0.8;
    let losing_home = Fixture::weigh(
        &stance,
        &OfferView {
            projected_shares: Some((0.05, 0.8)),
            ..bench
        },
    );
    assert!(losing_home.role < 0. && losing_home.sport == empty.sport);
}

#[test]
fn private_attributes_cannot_change_the_search_or_the_contract_decision() {
    use crate::transfers::gate::build::Suitor;
    use crate::transfers::gate::{MoveTerms, TransferMovePlausibility};
    use crate::transfers::view::player::PlayerSummaryBuilder;
    let day = TestDate::today();
    let mut p = Fixture::player(22, PlayerPositionType::MidfielderLeft, false, 420);
    let mut previous = None;
    for (ability, potential) in [(25, 40), (25, 190), (110, 120), (110, 190), (185, 195)] {
        p.player_attributes.current_ability = ability;
        p.player_attributes.potential_ability = potential;
        let country = TestCountry::new(1)
            .league_reputation(8000)
            .clubs(vec![
                TestClub::new(9).players(vec![p.clone()]).build(),
                TestClub::new(3).build(),
            ])
            .build();
        let summary = PlayerSummaryBuilder::one(&country, &country.clubs[0], &p, day).unwrap();
        let suitor = Suitor::of(&country, &country.clubs[1], day);
        let placement =
            TransferMovePlausibility::read_at(&suitor, &summary, MoveTerms::loan(true), 1.);
        let sale =
            TransferMovePlausibility::read_at(&suitor, &summary, MoveTerms::purchase(true), 1.);
        let domestic = Fixture::stance(&p);
        let staged = PlayerStanceBuilder::for_buyer(&summary, 0.2, summary.region, 3);
        assert_eq!(domestic.market_resignation, staged.market_resignation);
        assert_eq!(domestic.options.home, staged.options.home);
        let loan = Fixture::protected(0.55, 16);
        let a = Fixture::weigh(&domestic, &loan);
        let b = Fixture::weigh(&staged, &loan);
        assert_eq!(a.sport, b.sport);
        assert_eq!(a.role, b.role);
        assert_eq!(a.accepts(), b.accepts());
        let purchase = Fixture::weigh(
            &domestic,
            &OfferView {
                kind: OfferKind::Permanent,
                ..loan
            },
        );
        let read = (
            (
                placement.stage,
                placement.blocking_reason,
                sale.stage,
                sale.blocking_reason,
            ),
            (
                summary.asking_wage,
                summary.refusal_price,
                summary.level_floor,
                summary.placement,
            ),
            (
                domestic.level_floor,
                domestic.market_resignation,
                a.utility,
                a.accepts(),
                b.utility,
            ),
            (
                purchase.reservation_wage,
                purchase.utility,
                purchase.accepts(),
            ),
        );
        if let Some(first) = previous {
            assert_eq!(first, read);
        }
        previous = Some(read);
    }
}

#[test]
fn an_approved_job_keeps_its_terms_for_a_late_reply_but_a_new_job_needs_permission() {
    use crate::club::player::mind::objective::loans::{LoanDuty, LoanPreference};
    use crate::r#match::squad::selection::TacticalDuty;
    use crate::transfers::loan::LoanTerm;
    let day = TestDate::today();
    let term = LoanTerm {
        start: day,
        end: day + Duration::days(70),
    };
    let preference = LoanPreference {
        preferred: LoanDuty::Starter,
        alternative: None,
        short_cover: false,
        lower_division: Some(4000),
        offered: day,
        expires: day + Duration::days(14),
        through: term.end,
    };
    let request = PlacementRequest {
        support: Default::default(),
        preference: Some(preference),
        owner_allows_alternatives: true,
        coach: 7,
        position: PlayerPositionType::Goalkeeper,
        duty: TacticalDuty::Defend,
        level: 92,
        minimum: 0.65,
        review_on: preference.expires,
    };
    let stance = Fixture::stance(&Fixture::player(
        27,
        PlayerPositionType::Goalkeeper,
        false,
        290,
    ));
    let floor = LevelFloor {
        standing: 8000.,
        tolerance: 1800.,
        plays_in: 8000.,
    };
    let deputy = LoanJob {
        duty: LoanDuty::Deputy,
        term,
        forecast: 0.18,
    };
    let starter = LoanJob {
        duty: LoanDuty::Starter,
        term,
        forecast: 0.75,
    };
    let mut proposal = LoanProspect {
        job: Some(deputy),
        request: Some(request),
        end: Some(term.end),
        fixtures: Some(8),
        binding: false,
    };
    assert!(!proposal.authorised(day));
    assert_eq!(proposal.work(day), 0.);
    assert_eq!(
        stance.options.loan_floor(floor, deputy, Some(request)),
        floor
    );
    proposal.job = Some(starter);
    assert!(!proposal.expired(preference.expires));
    let reply = preference.expires + Duration::days(1);
    assert!(!proposal.expired(reply));
    assert!(proposal.authorised(reply));
    assert!(proposal.expired(term.end));
    assert!(!proposal.authorised(term.end));
    assert!(proposal.secure(stance.options, day));
    assert_eq!(
        stance
            .options
            .loan_floor(floor, starter, Some(request))
            .floor(),
        4000.
    );
    assert!(proposal.work(reply) > 0.);
    let mut late = starter;
    late.term.start = reply;
    proposal.job = Some(late);
    assert!(!proposal.authorised(reply));
    assert_eq!(proposal.work(reply), 0.);
    assert_eq!(stance.options.loan_floor(floor, late, Some(request)), floor);
    let mut unpaid = stance.options;
    unpaid.paid = false;
    assert_eq!(unpaid.loan_floor(floor, starter, Some(request)), floor);
}

#[test]
fn the_same_wage_round_reaches_the_permanent_reservation_without_borrowing_return_rights() {
    let mut stance = Fixture::blocked(22, 380);
    let loan = Fixture::protected(0.42, 18);
    let mut purchase = OfferView {
        offered_wage: 30_000.,
        kind: OfferKind::Permanent,
        contract_years: Some(3),
        ..loan
    };
    let initial = Fixture::weigh(&stance, &purchase);
    assert!(!initial.accepts());
    purchase.loan = None;
    assert_eq!(initial.utility, Fixture::weigh(&stance, &purchase).utility);
    let frozen = stance;
    stance.options.waiting = 0;
    stance.market_resignation = 0.;
    let next = Fixture::weigh(&stance, &purchase);
    assert!(next.reservation_wage > initial.reservation_wage);
    purchase.offered_wage = f64::from(initial.reservation_wage + 1);
    let raised = Fixture::weigh(&frozen, &purchase);
    assert!(raised.accepts());
    assert_eq!(raised.disposition, initial.disposition);
    assert!(raised.reservation_wage.abs_diff(initial.reservation_wage) <= 1);
}

#[test]
fn the_player_can_wait_for_a_timely_permanent_place_instead() {
    let mut stance = Fixture::blocked(21, 730);
    let loan = Fixture::protected(0.42, 18);
    let sole = Fixture::weigh(&stance, &loan);
    assert!(sole.accepts());
    let mut buyer = Fixture::offer(4, TestDate::today());
    buyer.advance_to_medical(TestDate::today());
    stance.options.rank(
        vec![Bid::read(&buyer, TestDate::today()).unwrap()],
        9,
        100_000,
    );
    stance.market_resignation = stance.options.pressure(stance.market_resignation, 3);
    let alternative = Fixture::weigh(&stance, &loan);
    assert!(alternative.role < sole.role);
    assert!(!alternative.accepts());
    assert_eq!(alternative.disposition, sole.disposition);
}

#[test]
fn the_coach_and_the_player_agree_on_the_left_shirt_in_a_central_pair() {
    use PlayerPositionType::{DefenderCenter, DefenderCenterLeft, Goalkeeper};
    let mut player = Fixture::player(22, DefenderCenter, false, 300);
    player.positions.positions[0].level = 20;
    let stance = Fixture::stance(&player);
    let centre = OfferView {
        projected_role: Some(DefenderCenter),
        ..Fixture::protected(0.65, 22)
    };
    let left = OfferView {
        projected_role: Some(DefenderCenterLeft),
        ..centre
    };
    let keeper = OfferView {
        projected_role: Some(Goalkeeper),
        ..centre
    };
    assert_eq!(
        Fixture::weigh(&stance, &centre).role,
        Fixture::weigh(&stance, &left).role
    );
    assert!(Fixture::weigh(&stance, &left).role > Fixture::weigh(&stance, &keeper).role);
}
